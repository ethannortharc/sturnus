//! HTTP as Python's own library reads it off a socket, kept so that what the proxy and the probe read, and leave unread,
//! is the Python's to the byte: a socket with a time limit (each wait done by poll(), as Python's are: see
//! `Handler`'s comment on sockets macOS calls draining), the buffered reader `makefile('rb')` gives (8 KiB, its reads
//! and read-aheads as CPython's `BufferedReader` makes them), and the head of a request or an answer as
//! `http.client.parse_headers` reads it (lines of at most 64 KiB, a hundred of them) and the `email` package parses it
//! (`compat32`: lines broken at `\r\n`, `\r` and `\n`; a line that is no header ends the head; a folded value keeps
//! its line ends).

use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::os::fd::{AsRawFd, RawFd};
use std::time::{Duration, Instant};

/// (`io.DEFAULT_BUFFER_SIZE`: what `makefile('rb')` buffers)
pub const BUFFER: usize = 8192;
/// (`http.client._MAXLINE`, `_MAXHEADERS`)
pub const MAXLINE: usize = 65536;
pub const MAXHEADERS: usize = 100;

/// Python's words for a socket's time limit passed (`socket.timeout`).
pub fn timed_out() -> io::Error {
    io::Error::new(io::ErrorKind::TimedOut, "timed out")
}

/// Wait for FD to be ready for reading (or writing), at most SECS (none: for ever). Whether it is.
pub fn wait_fd(fd: RawFd, write: bool, secs: Option<f64>) -> io::Result<bool> {
    let end = secs.map(|s| Instant::now() + Duration::from_secs_f64(s.max(0.0)));
    loop {
        let ms = match end {
            None => -1,
            Some(end) => {
                let left = end.saturating_duration_since(Instant::now());
                left.as_micros().div_ceil(1000).min(i32::MAX as u128) as i32
            }
        };
        let mut p = libc::pollfd {
            fd,
            events: if write { libc::POLLOUT } else { libc::POLLIN },
            revents: 0,
        };
        // SAFETY: one pollfd, owned here, for the length given.
        let n = unsafe { libc::poll(&mut p, 1, ms) };
        if n < 0 {
            let e = io::Error::last_os_error();
            if e.kind() == io::ErrorKind::Interrupted {
                continue;
            }
            return Err(e);
        }
        if n > 0 {
            return Ok(true);
        }
        if end.is_some_and(|end| Instant::now() >= end) {
            return Ok(false);
        }
    }
}

/// A connection as the proxy and the probe speak over it: one read at a time, everything sent, a time limit on each
/// wait, the descriptor to wait on, and whether something is already read and waiting (a TLS layer's).
pub trait Wire: Send {
    /// One read of at most BUF's length (`recv`): 0 at the end. TimedOut when nothing came in time.
    fn recv_into(&mut self, buf: &mut [u8]) -> io::Result<usize>;
    /// All of DATA (`sendall`).
    fn sendall(&mut self, data: &[u8]) -> io::Result<()>;
    /// `settimeout`: none for no limit.
    fn settimeout(&mut self, secs: Option<f64>);
    /// What is to be waited on for reading.
    fn fd(&self) -> RawFd;
    /// Something read already and not yet taken (`SSLSocket.pending()`).
    fn pending(&self) -> bool {
        false
    }
    /// The TCP connection beneath, to be shut from another thread.
    fn tcp(&self) -> io::Result<TcpStream>;
}

/// A TCP socket with a time limit as Python's: non-blocking beneath, each wait a poll() with the time left.
pub struct Sock {
    pub stream: TcpStream,
    timeout: Option<f64>,
    blocking: bool,
}

impl Sock {
    pub fn new(stream: TcpStream) -> io::Result<Sock> {
        stream.set_nonblocking(true)?;
        Ok(Sock {
            stream,
            timeout: None,
            blocking: true,
        })
    }

    /// `setblocking(False)`: a read with nothing there fails at once (WouldBlock).
    pub fn setblocking(&mut self, on: bool) {
        self.blocking = on;
    }

    pub fn shutdown(&self, how: Shutdown) {
        let _ = self.stream.shutdown(how);
    }
}

impl Wire for Sock {
    fn recv_into(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        loop {
            match self.stream.read(buf) {
                Ok(n) => return Ok(n),
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    if !self.blocking {
                        return Err(e);
                    }
                    if !wait_fd(self.stream.as_raw_fd(), false, self.timeout)? {
                        return Err(timed_out());
                    }
                }
                Err(e) => return Err(e),
            }
        }
    }

    fn sendall(&mut self, mut data: &[u8]) -> io::Result<()> {
        // (the time limit is for the whole of it, as Python's sendall has it)
        let end = self
            .timeout
            .map(|s| Instant::now() + Duration::from_secs_f64(s.max(0.0)));
        while !data.is_empty() {
            match self.stream.write(data) {
                Ok(n) => data = &data[n..],
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    let left =
                        end.map(|end| end.saturating_duration_since(Instant::now()).as_secs_f64());
                    if !wait_fd(self.stream.as_raw_fd(), true, left)? {
                        return Err(timed_out());
                    }
                }
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }

    fn settimeout(&mut self, secs: Option<f64>) {
        self.timeout = secs;
        self.blocking = true;
    }

    fn fd(&self) -> RawFd {
        self.stream.as_raw_fd()
    }

    fn tcp(&self) -> io::Result<TcpStream> {
        self.stream.try_clone()
    }
}

/// `sock.makefile('rb')`: CPython's `BufferedReader` of 8 KiB over a connection, its reads made as that one makes
/// them (so what is read ahead and left in the socket is the same).
pub struct PyReader {
    buf: Vec<u8>,
    pos: usize,
}

impl Default for PyReader {
    fn default() -> Self {
        Self::new()
    }
}

impl PyReader {
    pub fn new() -> PyReader {
        PyReader {
            buf: Vec::with_capacity(BUFFER),
            pos: 0,
        }
    }

    /// What is read ahead and not yet taken.
    pub fn ahead(&self) -> usize {
        self.buf.len() - self.pos
    }

    fn take(&mut self, n: usize) -> Vec<u8> {
        let out = self.buf[self.pos..self.pos + n].to_vec();
        self.pos += n;
        out
    }

    /// (`_bufferedreader_fill_buffer`: one read into the room the buffer has left)
    fn fill(&mut self, w: &mut dyn Wire) -> io::Result<usize> {
        let start = self.buf.len();
        self.buf.resize(BUFFER, 0);
        let n = match w.recv_into(&mut self.buf[start..]) {
            Ok(n) => n,
            Err(e) => {
                self.buf.truncate(start);
                return Err(e);
            }
        };
        self.buf.truncate(start + n);
        Ok(n)
    }

    fn reset(&mut self) {
        self.buf.clear();
        self.pos = 0;
    }

    /// `readline(limit)`: up to and with the next `\n`, at most LIMIT bytes; less at the end.
    pub fn readline(&mut self, w: &mut dyn Wire, limit: usize) -> io::Result<Vec<u8>> {
        let n = self.ahead().min(limit);
        if let Some(i) = self.buf[self.pos..self.pos + n]
            .iter()
            .position(|b| *b == b'\n')
        {
            return Ok(self.take(i + 1));
        }
        if n == limit {
            return Ok(self.take(n));
        }
        let mut out = self.take(n);
        let mut limit = limit - n;
        loop {
            self.reset();
            let got = self.fill(w)?;
            if got == 0 {
                return Ok(out);
            }
            let n = got.min(limit);
            if let Some(i) = self.buf[..n].iter().position(|b| *b == b'\n') {
                out.extend_from_slice(&self.buf[..=i]);
                self.pos = i + 1;
                return Ok(out);
            }
            out.extend_from_slice(&self.buf[..n]);
            if n == limit {
                self.pos = n;
                return Ok(out);
            }
            self.pos = n;
            limit -= n;
        }
    }

    /// `read(n)`: N bytes, fewer only at the end.
    pub fn read(&mut self, w: &mut dyn Wire, n: usize) -> io::Result<Vec<u8>> {
        if n <= self.ahead() {
            return Ok(self.take(n));
        }
        let have = self.ahead();
        let mut out = self.take(have);
        let mut remaining = n - have;
        self.reset();
        // (whole blocks straight into what is returned, as many reads as they take)
        while remaining > 0 {
            let r = remaining & !(BUFFER - 1);
            if r == 0 {
                break;
            }
            let mut piece = vec![0u8; r];
            let got = w.recv_into(&mut piece)?;
            if got == 0 {
                return Ok(out);
            }
            out.extend_from_slice(&piece[..got]);
            remaining -= got;
        }
        // (the rest through the buffer: what comes with it beyond the rest stays read ahead)
        while remaining > 0 && self.buf.len() < BUFFER {
            let got = self.fill(w)?;
            if got == 0 {
                return Ok(out);
            }
            let k = got.min(remaining);
            let k = k.min(self.ahead());
            out.extend(self.take(k));
            remaining -= k;
        }
        Ok(out)
    }

    /// `read1(n)`: what is read ahead (at most N); else one read of at most N, nothing when it would wait.
    pub fn read1(&mut self, w: &mut dyn Wire, n: usize) -> io::Result<Vec<u8>> {
        if n == 0 {
            return Ok(Vec::new());
        }
        let have = self.ahead();
        if have > 0 {
            return Ok(self.take(have.min(n)));
        }
        self.reset();
        let mut piece = vec![0u8; n];
        match w.recv_into(&mut piece) {
            Ok(got) => {
                piece.truncate(got);
                Ok(piece)
            }
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => Ok(Vec::new()),
            Err(e) => Err(e),
        }
    }
}

/// Why a head could not be read (`http.client.LineTooLong`, `HTTPException`).
#[derive(Debug)]
pub enum HeadError {
    /// A line of more than 64 KiB: its `str()`.
    LineTooLong(String),
    /// More than a hundred lines: its `str()`.
    TooMany(String),
    Io(io::Error),
}

impl From<io::Error> for HeadError {
    fn from(e: io::Error) -> Self {
        HeadError::Io(e)
    }
}

/// `http.client._read_headers`: the lines of a head, to the blank one (or the end), as they came.
pub fn read_headers(r: &mut PyReader, w: &mut dyn Wire) -> Result<Vec<u8>, HeadError> {
    read_headers_with(r, w, &|_| true).map(Option::unwrap_or_default)
}

/// `read_headers`, each line but the last looked at by OK as soon as it has come: one it does not take ends the
/// reading there, whatever would follow (None).
pub fn read_headers_with(
    r: &mut PyReader,
    w: &mut dyn Wire,
    ok: &dyn Fn(&[u8]) -> bool,
) -> Result<Option<Vec<u8>>, HeadError> {
    let mut all = Vec::new();
    let mut count = 0;
    loop {
        let line = r.readline(w, MAXLINE + 1)?;
        if line.len() > MAXLINE {
            return Err(HeadError::LineTooLong(format!(
                "got more than {MAXLINE} bytes when reading header line"
            )));
        }
        let last = line == b"\r\n" || line == b"\n" || line.is_empty();
        if !last && !ok(&line) {
            return Ok(None);
        }
        all.extend_from_slice(&line);
        count += 1;
        if count > MAXHEADERS {
            return Err(HeadError::TooMany(format!(
                "got more than {MAXHEADERS} headers"
            )));
        }
        if last {
            return Ok(Some(all));
        }
    }
}

/// Whether a line of a request's head, as it was read (to its `\n`), is one a head may hold, read the same by
/// whoever reads it: a header (a name of the characters the `email` package takes in one, then a colon), a line
/// folded onto the one before, or one the `email` package passes over (an envelope's `From `), and no CR in it but
/// the one before its LF. Anything else is no header: the `email` package would end the head at it and drop every
/// header after it unseen (a `Cookie`, a `Content-Length`), and a bare CR ends a line for it, and for a browser,
/// where it does not end one for `http.client`. (Fixed in 0.45.1: such a head is refused, where the Python read up to
/// that line and dropped the rest.)
pub fn header_line(line: &[u8]) -> bool {
    let bare_cr = line
        .iter()
        .enumerate()
        .any(|(i, &b)| b == b'\r' && line.get(i + 1) != Some(&b'\n'));
    let text = latin1(line);
    let text = text
        .strip_suffix("\r\n")
        .or_else(|| text.strip_suffix('\n'))
        .unwrap_or(&text);
    !bare_cr && header_like(text)
}

/// Bytes as text, one character for each (`decode('iso-8859-1')`).
pub fn latin1(b: &[u8]) -> String {
    b.iter().map(|&c| c as char).collect()
}

/// Text of such characters as bytes again (`encode('latin-1')`): what is past them, `?` (`'replace'`).
pub fn latin1_bytes(s: &str) -> Vec<u8> {
    s.chars()
        .map(|c| if (c as u32) < 256 { c as u8 } else { b'?' })
        .collect()
}

/// The lines of text as `StringIO(newline='')` reads them: each with its end, `\r\n`, `\r` or `\n`.
fn lines_kept(text: &str) -> Vec<&str> {
    let b = text.as_bytes();
    let (mut out, mut start, mut i) = (Vec::new(), 0, 0);
    while i < b.len() {
        match b[i] {
            b'\n' => {
                out.push(&text[start..=i]);
                start = i + 1;
            }
            b'\r' => {
                let end = if b.get(i + 1) == Some(&b'\n') {
                    i + 2
                } else {
                    i + 1
                };
                out.push(&text[start..end]);
                start = end;
                i = end - 1;
            }
            _ => {}
        }
        i += 1;
    }
    if start < b.len() {
        out.push(&text[start..]);
    }
    out
}

/// (`email.feedparser.headerRE`: a header line's beginning, or a folded line's)
fn header_like(line: &str) -> bool {
    if line.starts_with("From ") || line.starts_with([' ', '\t']) {
        return true;
    }
    let name = line.split(':').next().unwrap_or("");
    name.len() < line.len()
        && name
            .bytes()
            .all(|c| (0x21..=0x7e).contains(&c) && c != b':')
}

/// The headers of a head as the `email` package (`compat32`) keeps them: (name as written, value), in order; a value
/// folded over lines keeps their ends, and its own end is cut off. What follows a line that is no header is not head.
pub fn parse_headers(raw: &[u8]) -> Vec<(String, String)> {
    let text = latin1(raw);
    let mut head: Vec<&str> = Vec::new();
    for line in lines_kept(&text) {
        if !header_like(line) {
            break; // (a blank line ends it; any other line, and the rest, is the body)
        }
        head.push(line);
    }
    let mut out = Vec::new();
    let mut last: Vec<&str> = Vec::new();
    let flush = |last: &mut Vec<&str>, out: &mut Vec<(String, String)>| {
        if let Some(first) = last.first() {
            let (name, value) = first.split_once(':').unwrap_or((first, ""));
            let mut value = value.trim_start_matches([' ', '\t']).to_string();
            value.extend(last[1..].iter().copied());
            out.push((
                name.to_string(),
                value.trim_end_matches(['\r', '\n']).to_string(),
            ));
        }
        last.clear();
    };
    for (n, line) in head.iter().enumerate() {
        if line.starts_with([' ', '\t']) {
            if !last.is_empty() {
                last.push(line);
            }
            continue; // (a first line that is folded is no header's)
        }
        flush(&mut last, &mut out);
        if line.starts_with("From ") {
            if n + 1 == head.len() && n > 0 {
                break; // (a unix-from at the end: the body's first line)
            }
            continue; // (the envelope's line, or one out of place: no header)
        }
        if line.starts_with(':') {
            continue; // (no name)
        }
        last.push(line);
    }
    flush(&mut last, &mut out);
    out
}

/// `headers.get(name)`: the first of that name.
pub fn get<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.as_str())
}

/// `headers.get_all(name)`: every one of that name.
pub fn get_all<'a>(headers: &'a [(String, String)], name: &str) -> Vec<&'a str> {
    headers
        .iter()
        .filter(|(k, _)| k.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.as_str())
        .collect()
}

/// `email.utils.formatdate(t, usegmt=True)`: `Thu, 04 Dec 2026 10:00:00 GMT`.
pub fn http_date(t: f64) -> String {
    let secs = t.floor() as i64;
    let (days, rest) = (secs.div_euclid(86400), secs.rem_euclid(86400));
    // (days to the civil date: Howard Hinnant's)
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    let wd = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"][days.rem_euclid(7) as usize];
    let mon = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ][(m - 1) as usize];
    format!(
        "{wd}, {d:02} {mon} {y:04} {:02}:{:02}:{:02} GMT",
        rest / 3600,
        rest / 60 % 60,
        rest % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_head_is_parsed_as_the_email_package_parses_it() {
        let h =
            parse_headers(b"Host: a\r\nX-Folded: a\r\n b\r\nCR: one\rTwo: 2\r\n\r\nBody: no\r\n");
        assert_eq!(
            h,
            vec![
                ("Host".into(), "a".into()),
                ("X-Folded".into(), "a\r\n b".into()),
                ("CR".into(), "one".into()),
                ("Two".into(), "2".into()),
            ]
        );
        // (a line that is no header ends the head: what follows is not read as one)
        let h = parse_headers(b"A: 1\r\nNo colon here\r\nB: 2\r\n\r\n");
        assert_eq!(h, vec![("A".into(), "1".into())]);
        let h = parse_headers(b" folded first\r\n: no name\r\nFrom x\r\nC:3\r\n\r\n");
        assert_eq!(h, vec![("C".into(), "3".into())]);
        assert_eq!(http_date(0.0), "Thu, 01 Jan 1970 00:00:00 GMT");
        assert_eq!(http_date(1796385600.5), "Fri, 04 Dec 2026 12:00:00 GMT");
    }
}
