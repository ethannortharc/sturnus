//! The agent's terminal in the browser: a client of its group run in a pseudo-terminal, joined to the page both ways.
//! (A port of the Python's `WS_GUID`, `ws_read`, `ws_send` and `term_bridge`, from the deck's web side.)
//!
//! The Python reads and writes the WebSocket's frames on the raw connection. The Rust web side holds the WebSocket
//! itself, so the bridge is given as its parts: `Bridge::start` starts the client in a pseudo-terminal and hands back
//! the bridge (keys in, a resize, the end) and its `Output`; `Bridge::heard` says what one message from the page means,
//! by the Python's rules; `Output::next_chunk` is what goes back. `term_bridge` puts them together on a raw connection,
//! as the Python does, with `ws_read` and `ws_send`.
//!
//! The contract with the page (`web/app.js`, which does not change):
//!
//! | from the page | what it means | what goes back |
//! |---|---|---|
//! | binary message | keys: written to the pseudo-terminal as they are | nothing |
//! | text message `{"cols": c, "rows": r}` | the terminal's size (each read as Python's `int()` reads it; 0 to 65535) | nothing |
//! | a text message that is not that (no JSON, no object, a key missing, a value that is no number or out of range) | the end | as at the end |
//! | ping | | a pong with the same data |
//! | pong, anything else | nothing | nothing |
//! | close, or the connection gone | the end | |
//!
//! | from the terminal | to the page |
//! |---|---|
//! | output (up to 64 KiB at a time) | a binary message |
//! | the end of its output (its client exited, or was ended) | a close with no code and no reason, and the connection shut |
//!
//! At the end the client is sent SIGHUP and its pseudo-terminal closed; it is reaped in the background. Before any of
//! this the web side may refuse a Zellij with no room (`zellij_room`): it answers the upgrade and closes at once with
//! code 4001 and the reason `{"held": …, "limit": …, "need": …}` (`room_close`), which the page explains.

use std::fs::File;
use std::io::{self, Read, Write};
use std::os::fd::FromRawFd;
use std::sync::{Arc, Mutex};

use portable_pty::{CommandBuilder, MasterPty, PtySize, native_pty_system};
use serde_json::{Map, Value, json};

use crate::{Loc, Room, Terms};
use sturnus_base::py;

/// The WebSocket's own constant, joined to the browser's key for the answer to its upgrade.
pub const WS_GUID: &str = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";

/// Seconds a terminal in the browser may stay open with nothing typed (the web side's limit on its reads).
pub const TERM_WAIT: u64 = 14 * 86400;

/// The close code the page reads as "no room in that Zellij".
pub const ROOM_FULL: u16 = 4001;

pub const TEXT: u8 = 1;
pub const BINARY: u8 = 2;
pub const CLOSE: u8 = 8;
pub const PING: u8 = 9;
pub const PONG: u8 = 10;

/// The answer to the browser's `Sec-WebSocket-Key`: `Sec-WebSocket-Accept`.
pub fn accept_key(key: &str) -> String {
    use base64::Engine;
    use sha1::Digest;
    let h = sha1::Sha1::digest(format!("{key}{WS_GUID}").as_bytes());
    base64::engine::general_purpose::STANDARD.encode(h)
}

/// What the close for a Zellij with no room carries: the code 4001, then `{"held": …, "limit": …, "need": …}` as
/// Python's `json.dumps` writes it.
pub fn room_close(room: &Room) -> Vec<u8> {
    let mut m = Map::new();
    m.insert("held".into(), json!(room.held));
    m.insert(
        "limit".into(),
        room.limit.map(Value::from).unwrap_or(Value::Null),
    );
    m.insert("need".into(), json!(room.need));
    let mut out = ROOM_FULL.to_be_bytes().to_vec();
    out.extend(py::dumps(&Value::Object(m), true).as_bytes());
    out
}

/// The terminal's size asked for in the address (`cols`, `rows`): a number of digits, kept within 10 to 1000, else
/// the default.
pub fn size(q: Option<&str>, d: u16) -> u16 {
    let v = match q {
        Some(s) if !s.is_empty() && s.chars().all(|c| c.is_ascii_digit()) => {
            s.parse::<u64>().unwrap_or(u64::MAX)
        }
        _ => d as u64,
    };
    v.clamp(10, 1000) as u16
}

/// `rfile.read(n)`: up to N bytes, fewer only at the end of the stream.
fn read_n<R: Read>(r: &mut R, n: u64) -> io::Result<Vec<u8>> {
    let mut b = Vec::new();
    r.by_ref().take(n).read_to_end(&mut b)?;
    Ok(b)
}

fn short() -> io::Error {
    io::Error::new(
        io::ErrorKind::UnexpectedEof,
        "unpack requires a buffer of more bytes",
    )
}

/// One message from the browser as (opcode, bytes); None once it has gone.
pub fn ws_read<R: Read>(rfile: &mut R) -> io::Result<Option<(u8, Vec<u8>)>> {
    let (mut data, mut op) = (Vec::new(), 0u8);
    loop {
        let h = read_n(rfile, 2)?;
        if h.len() < 2 {
            return Ok(None);
        }
        let mut n = (h[1] & 0x7F) as u64;
        if n == 126 {
            let b = read_n(rfile, 2)?;
            n = u16::from_be_bytes(b.try_into().map_err(|_| short())?) as u64;
        } else if n == 127 {
            let b = read_n(rfile, 8)?;
            n = u64::from_be_bytes(b.try_into().map_err(|_| short())?);
        }
        let mask = if h[1] & 0x80 != 0 {
            read_n(rfile, 4)?
        } else {
            Vec::new()
        };
        let mut b = read_n(rfile, n)?;
        if !mask.is_empty() && n > 0 {
            // (a browser masks what it sends)
            b = unmask(&b, &mask, n)?;
        }
        let code = h[0] & 0x0F;
        if code == 8 {
            return Ok(None);
        }
        if code >= 8 {
            // (ping, pong: answered or let go, between the pieces of a message)
            return Ok(Some((code, b)));
        }
        if op == 0 {
            op = code;
        }
        data.extend_from_slice(&b);
        if h[0] & 0x80 != 0 {
            return Ok(Some((op, data)));
        }
    }
}

/// The Python's unmasking, `(int.from_bytes(b) ^ int.from_bytes((mask * (n // 4 + 1))[:n])).to_bytes(n)`: the same
/// bytes when the frame is whole; what a frame cut short (or a mask cut short) comes to, the same as there too.
fn unmask(b: &[u8], mask: &[u8], n: u64) -> io::Result<Vec<u8>> {
    let n = usize::try_from(n).map_err(|_| io::Error::from(io::ErrorKind::OutOfMemory))?;
    let mut out = Vec::new();
    out.try_reserve_exact(n)
        .map_err(|_| io::Error::from(io::ErrorKind::OutOfMemory))?;
    out.resize(n, 0);
    let m: Vec<u8> = mask
        .iter()
        .copied()
        .cycle()
        .take(n.min(mask.len() * (n / 4 + 1)))
        .collect();
    let (bo, mo) = (n - b.len(), n - m.len());
    for (i, x) in b.iter().enumerate() {
        out[bo + i] = *x;
    }
    for (i, x) in m.iter().enumerate() {
        out[mo + i] ^= *x;
    }
    Ok(out)
}

/// One frame to the browser, whole (FIN set), unmasked.
pub fn ws_send<W: Write + ?Sized>(sock: &mut W, op: u8, data: &[u8]) -> io::Result<()> {
    let n = data.len();
    let mut out = vec![0x80 | op];
    if n < 126 {
        out.push(n as u8);
    } else if n < 65536 {
        out.push(126);
        out.extend((n as u16).to_be_bytes());
    } else {
        out.push(127);
        out.extend((n as u64).to_be_bytes());
    }
    out.extend_from_slice(data);
    sock.write_all(&out)
}

/// What one message from the page comes to.
#[derive(Debug, PartialEq, Eq)]
pub enum Heard {
    /// Done, nothing to answer.
    On,
    /// Answer with this message (a pong).
    Answer(u8, Vec<u8>),
    /// The bridge ends.
    End,
}

/// The client of a group, running in a pseudo-terminal of its own.
pub struct Bridge {
    master: Mutex<Option<Box<dyn MasterPty + Send>>>,
    keys: Mutex<Option<File>>,
    child: Mutex<Option<Box<dyn portable_pty::Child + Send + Sync>>>,
    pid: Option<u32>,
}

/// What the terminal shows, as it comes.
pub struct Output(Box<dyn Read + Send>);

impl Output {
    /// The next piece of output (up to 64 KiB), or None at its end (the client gone, or its terminal closed).
    pub fn next_chunk(&mut self) -> Option<Vec<u8>> {
        let mut b = vec![0u8; 65536];
        loop {
            match self.0.read(&mut b) {
                Ok(0) => return None,
                Ok(n) => {
                    b.truncate(n);
                    return Some(b);
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(_) => return None,
            }
        }
    }
}

impl Bridge {
    /// The client of the place's group (`term_argv`) started in a pseudo-terminal of COLS by ROWS, with a terminal's
    /// environment and STURNUS_TERM=1 (and the deck's own socket folders: a deck tried on its own reaches only them);
    /// a Zellij client is then brought, alone, onto the pane.
    pub fn start(
        t: &Arc<Terms>,
        loc: &Loc,
        cols: u16,
        rows: u16,
    ) -> anyhow::Result<(Bridge, Output)> {
        Bridge::start_with(t, loc, cols, rows, |t, loc| t.term_argv(loc))
    }

    /// `start`, with what runs in the terminal given by ARGV_OF (a test's own program).
    pub fn start_with(
        t: &Arc<Terms>,
        loc: &Loc,
        cols: u16,
        rows: u16,
        argv_of: impl FnOnce(&Terms, &Loc) -> Vec<String>,
    ) -> anyhow::Result<(Bridge, Output)> {
        let before =
            (loc.mux == "zellij" && !loc.pane.is_empty()).then(|| t.clients_of(&loc.session));
        let env = t.term_env(&[("STURNUS_TERM", "1")]); // (and the deck's own socket folders: a deck tried on its own reaches only them)
        let argv = argv_of(t, loc);
        anyhow::ensure!(!argv.is_empty(), "nothing to run");
        let pair = native_pty_system().openpty(PtySize {
            rows,
            cols,
            pixel_width: 0,
            pixel_height: 0,
        })?;
        let mut cmd = CommandBuilder::new(&argv[0]);
        cmd.args(&argv[1..]);
        cmd.env_clear();
        for (k, v) in &env {
            cmd.env(k, v);
        }
        if let Ok(here) = std::env::current_dir() {
            cmd.cwd(here); // (where the deck runs, as a forked child would be)
        }
        let child = pair.slave.spawn_command(cmd)?;
        drop(pair.slave);
        let output = Output(pair.master.try_clone_reader()?);
        let fd = pair
            .master
            .as_raw_fd()
            .ok_or_else(|| anyhow::anyhow!("no descriptor for the terminal"))?;
        // SAFETY: dup gives a descriptor of our own, which the File owns and closes. (Not portable-pty's writer: when
        // dropped it types a newline and an end of file into the terminal, which would reach the agent's pane.)
        let keys = unsafe {
            let d = libc::dup(fd);
            if d < 0 {
                return Err(io::Error::last_os_error().into());
            }
            libc::fcntl(d, libc::F_SETFD, libc::FD_CLOEXEC);
            File::from_raw_fd(d)
        };
        let pid = child.process_id();
        if let Some(before) = before {
            // (Zellij puts a new client where its first client stands: this one, alone, onto the pane)
            let (t, loc) = (t.clone(), loc.clone());
            std::thread::spawn(move || t.zellij_bring(&loc, &before));
        }
        Ok((
            Bridge {
                master: Mutex::new(Some(pair.master)),
                keys: Mutex::new(Some(keys)),
                child: Mutex::new(Some(child)),
                pid,
            },
            output,
        ))
    }

    /// The client's process.
    pub fn pid(&self) -> Option<u32> {
        self.pid
    }

    /// Keys from the page, written to the terminal.
    pub fn keys(&self, data: &[u8]) -> io::Result<()> {
        match self.keys.lock().unwrap().as_mut() {
            Some(f) => f.write_all(data),
            None => Err(io::Error::from_raw_os_error(libc::EBADF)),
        }
    }

    /// The terminal's size.
    pub fn resize(&self, cols: u16, rows: u16) -> io::Result<()> {
        let m = self.master.lock().unwrap();
        let m = m
            .as_ref()
            .ok_or_else(|| io::Error::from_raw_os_error(libc::EBADF))?;
        m.resize(PtySize {
            rows,
            cols,
            pixel_width: 0,
            pixel_height: 0,
        })
        .map_err(io::Error::other)
    }

    /// What one message from the page means (OP its opcode), done: keys written, a size set, a ping answered. See the
    /// table at the top.
    pub fn heard(&self, op: u8, data: &[u8]) -> Heard {
        match op {
            BINARY => match self.keys(data) {
                Ok(()) => Heard::On,
                Err(_) => Heard::End,
            },
            TEXT => {
                let Some((cols, rows)) = size_of(data) else {
                    return Heard::End;
                };
                match self.resize(cols, rows) {
                    Ok(()) => Heard::On,
                    Err(_) => Heard::End,
                }
            }
            PING => Heard::Answer(PONG, data.to_vec()),
            _ => Heard::On,
        }
    }

    /// The end: the client is sent SIGHUP, its terminal closed, and it is reaped in the background.
    pub fn end(self) {
        drop(self)
    }
}

/// `c = json.loads(data); (int(c['cols']), int(c['rows']))`, each within what the terminal's size can hold.
fn size_of(data: &[u8]) -> Option<(u16, u16)> {
    let text = std::str::from_utf8(data).ok()?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let c: Value = serde_json::from_str(text).ok()?;
    let c = c.as_object()?;
    let cols = py::int_of(c.get("cols")?)?;
    let rows = py::int_of(c.get("rows")?)?;
    Some((u16::try_from(cols).ok()?, u16::try_from(rows).ok()?))
}

impl Drop for Bridge {
    fn drop(&mut self) {
        if let Some(pid) = self.pid {
            // SAFETY: a signal to the client this bridge started.
            unsafe {
                libc::kill(pid as libc::pid_t, libc::SIGHUP);
            }
        }
        self.keys.lock().unwrap().take();
        self.master.lock().unwrap().take();
        if let Some(mut child) = self.child.lock().unwrap().take() {
            std::thread::spawn(move || {
                let _ = child.wait();
            });
        }
    }
}

/// A connection the bridge writes to and shuts.
pub trait Socket: Write + Send + 'static {
    fn shut(&self);
}

impl Socket for std::net::TcpStream {
    fn shut(&self) {
        let _ = self.shutdown(std::net::Shutdown::Both);
    }
}

impl Socket for std::os::unix::net::UnixStream {
    fn shut(&self) {
        let _ = self.shutdown(std::net::Shutdown::Both);
    }
}

/// The pseudo-terminal and the websocket, joined both ways; the browser sends keys as binary, its size as text.
/// (RFILE reads the connection, CONN writes it; the web side has answered the upgrade.)
pub fn term_bridge<R: Read, S: Socket>(
    t: &Arc<Terms>,
    rfile: R,
    conn: S,
    loc: &Loc,
    cols: u16,
    rows: u16,
) {
    term_bridge_with(t, rfile, conn, loc, cols, rows, |t, loc| t.term_argv(loc))
}

/// `term_bridge`, with what runs in the terminal given by ARGV_OF (a test's own program).
pub fn term_bridge_with<R: Read, S: Socket>(
    t: &Arc<Terms>,
    mut rfile: R,
    conn: S,
    loc: &Loc,
    cols: u16,
    rows: u16,
    argv_of: impl FnOnce(&Terms, &Loc) -> Vec<String>,
) {
    let conn = Arc::new(Mutex::new(conn));
    let (bridge, mut output) = match Bridge::start_with(t, loc, cols, rows, argv_of) {
        Ok(b) => b,
        Err(_) => {
            // (what the page sees of a client that could not be started: the end, as when it exits at once)
            let mut c = conn.lock().unwrap();
            let _ = ws_send(&mut *c, CLOSE, b"");
            c.shut();
            return;
        }
    };
    let out_conn = conn.clone();
    std::thread::spawn(move || {
        while let Some(b) = output.next_chunk() {
            if ws_send(&mut *out_conn.lock().unwrap(), BINARY, &b).is_err() {
                break;
            }
        }
        let mut c = out_conn.lock().unwrap();
        if ws_send(&mut *c, CLOSE, b"").is_ok() {
            c.shut();
        }
    });
    while let Ok(Some((op, data))) = ws_read(&mut rfile) {
        match bridge.heard(op, &data) {
            Heard::On => {}
            Heard::End => break,
            Heard::Answer(op, data) => {
                if ws_send(&mut *conn.lock().unwrap(), op, &data).is_err() {
                    break;
                }
            }
        }
    }
    bridge.end();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(op: u8, fin: bool, data: &[u8], mask: Option<[u8; 4]>) -> Vec<u8> {
        let mut out = vec![(if fin { 0x80 } else { 0 }) | op];
        let m = if mask.is_some() { 0x80 } else { 0 };
        let n = data.len();
        if n < 126 {
            out.push(m | n as u8);
        } else if n < 65536 {
            out.push(m | 126);
            out.extend((n as u16).to_be_bytes());
        } else {
            out.push(m | 127);
            out.extend((n as u64).to_be_bytes());
        }
        match mask {
            Some(k) => {
                out.extend(k);
                out.extend(data.iter().enumerate().map(|(i, x)| x ^ k[i % 4]));
            }
            None => out.extend(data),
        }
        out
    }

    #[test]
    fn frames_are_read_as_the_browser_sends_them() {
        let k = Some([1, 2, 3, 4]);
        let mut s: Vec<u8> = Vec::new();
        s.extend(frame(2, true, b"keys", k));
        s.extend(frame(1, false, b"{\"cols\":", k));
        s.extend(frame(9, true, b"hi", k)); // (a ping between the pieces of a message)
        let long = vec![b'x'; 70000];
        s.extend(frame(2, true, &long, k));
        s.extend(frame(2, true, &vec![b'y'; 300], None));
        s.extend(frame(8, true, b"", k));
        s.extend(frame(2, true, b"after", k));
        let mut r = &s[..];
        assert_eq!(ws_read(&mut r).unwrap(), Some((2, b"keys".to_vec())));
        assert_eq!(ws_read(&mut r).unwrap(), Some((9, b"hi".to_vec()))); // (what was read of the message is lost, as in the Python)
        assert_eq!(ws_read(&mut r).unwrap(), Some((2, long)));
        assert_eq!(ws_read(&mut r).unwrap(), Some((2, vec![b'y'; 300])));
        assert_eq!(ws_read(&mut r).unwrap(), None); // (a close)
        let mut s: Vec<u8> = Vec::new();
        s.extend(frame(1, false, b"ab", k));
        s.extend(frame(0, true, b"cd", k));
        let mut r = &s[..];
        assert_eq!(ws_read(&mut r).unwrap(), Some((1, b"abcd".to_vec())));
        assert_eq!(ws_read(&mut r).unwrap(), None); // (the end of the stream)
        let mut r: &[u8] = &[0x81];
        assert_eq!(ws_read(&mut r).unwrap(), None);
        let mut r: &[u8] = &[0x82, 126, 1];
        assert!(ws_read(&mut r).is_err()); // (a length cut short: struct.error in the Python)
    }

    #[test]
    fn a_frame_cut_short_comes_to_what_it_comes_to_in_the_python() {
        // (b'abc' of 5 with mask 01 02 03 04: int(b'abc') ^ int(01 02 03 04 01), to 5 bytes)
        let mut r: &[u8] = &[0x82, 0x85, 1, 2, 3, 4, b'a', b'b', b'c'];
        assert_eq!(
            ws_read(&mut r).unwrap(),
            Some((2, vec![1, 2, b'a' ^ 3, b'b' ^ 4, b'c' ^ 1]))
        );
    }

    #[test]
    fn frames_are_sent_whole_and_unmasked() {
        let mut out = Vec::new();
        ws_send(&mut out, 2, b"ab").unwrap();
        ws_send(&mut out, 8, b"").unwrap();
        assert_eq!(out, vec![0x82, 2, b'a', b'b', 0x88, 0]);
        let mut out = Vec::new();
        ws_send(&mut out, 2, &[0; 200]).unwrap();
        assert_eq!(&out[..4], &[0x82, 126, 0, 200]);
        let mut out = Vec::new();
        ws_send(&mut out, 2, &vec![0; 70000]).unwrap();
        assert_eq!(&out[..10], &[0x82, 127, 0, 0, 0, 0, 0, 1, 0x11, 0x70]);
    }

    #[test]
    fn the_upgrade_is_answered_and_a_full_zellij_said() {
        assert_eq!(
            accept_key("dGhlIHNhbXBsZSBub25jZQ=="),
            "s3pPLMBiTxaQ9kYGzzhZRbK+xOo="
        );
        let r = room_close(&Room {
            ok: false,
            held: 300,
            limit: Some(256),
            need: 64,
        });
        assert_eq!(&r[..2], &[0x0f, 0xa1]);
        assert_eq!(&r[2..], br#"{"held": 300, "limit": 256, "need": 64}"#);
        let r = room_close(&Room {
            ok: false,
            held: 300,
            limit: None,
            need: 64,
        });
        assert_eq!(&r[2..], br#"{"held": 300, "limit": null, "need": 64}"#);
        assert_eq!(
            (
                size(Some("80"), 120),
                size(Some("5"), 120),
                size(Some("5000"), 36)
            ),
            (80, 10, 1000)
        );
        assert_eq!(
            (
                size(Some("-5"), 120),
                size(Some(""), 36),
                size(None, 36),
                size(Some("8 "), 36)
            ),
            (120, 36, 36, 36)
        );
    }

    #[test]
    fn a_size_is_read_as_python_reads_it() {
        assert_eq!(size_of(br#"{"cols": 100, "rows": 30}"#), Some((100, 30)));
        assert_eq!(
            size_of(br#"{"cols": "100", "rows": 30.7}"#),
            Some((100, 30))
        );
        assert_eq!(size_of(br#"{"cols": 100}"#), None);
        assert_eq!(size_of(br#"[100, 30]"#), None);
        assert_eq!(size_of(br#"{"cols": -1, "rows": 30}"#), None);
        assert_eq!(size_of(br#"{"cols": 70000, "rows": 30}"#), None);
        assert_eq!(size_of(b"not json"), None);
        assert_eq!(size_of(br#"{"cols": null, "rows": 30}"#), None);
    }
}
