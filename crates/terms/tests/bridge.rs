//! The browser's terminal: a program of the test's own (`/bin/cat`, `/bin/sh` asking `stty size`) run in the
//! pseudo-terminal, its keys, output, size and end; then the same through `term_bridge` on a connection, frame by
//! frame, as the page sees it.
//!
//!     cargo test -p sturnus-terms --test bridge

mod common;

use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::sync::Arc;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use common::{Fake, Runs, frame, fresh, lock, read_frame, sv};
use sturnus_terms::Loc;
use sturnus_terms::bridge::{
    BINARY, Bridge, CLOSE, Heard, Output, PING, PONG, TEXT, term_bridge_with,
};

fn loc() -> Loc {
    Loc {
        mux: "tmux".into(),
        session: "tmux:t".into(),
        pane: String::new(),
        sock: Some("/nowhere".into()),
    }
}

fn terms(name: &str) -> (common::Tmp_, Arc<sturnus_terms::Terms>) {
    let tmp = lock();
    let d = fresh(&tmp, name);
    let t = Arc::new(common::terms(
        &d,
        Fake::new(vec![]),
        &Runs::new(vec![], None),
    ));
    (tmp, t)
}

/// The output, a piece at a time, from a thread of its own (it blocks while the terminal says nothing).
fn pump(mut out: Output) -> Receiver<Vec<u8>> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        while let Some(b) = out.next_chunk() {
            if tx.send(b).is_err() {
                break;
            }
        }
    });
    rx
}

/// The output read on until WANT shows (or a few seconds pass): all of it.
fn until(rx: &Receiver<Vec<u8>>, want: &str) -> String {
    let mut got = String::new();
    let end = Instant::now() + Duration::from_secs(8);
    while !got.contains(want) && Instant::now() < end {
        if let Ok(b) = rx.recv_timeout(Duration::from_millis(100)) {
            got.push_str(&String::from_utf8_lossy(&b));
        }
    }
    got
}

/// Whether the process is gone within a moment (it should not be).
fn gone_soon(pid: u32) -> bool {
    std::thread::sleep(Duration::from_millis(200));
    // SAFETY: only asks whether the process is there.
    unsafe { libc::kill(pid as i32, 0) != 0 }
}

fn gone(pid: u32) -> bool {
    let end = Instant::now() + Duration::from_secs(5);
    while Instant::now() < end {
        // SAFETY: only asks whether the process is there.
        if unsafe { libc::kill(pid as i32, 0) } != 0 {
            return true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    false
}

#[test]
fn keys_go_in_and_what_the_program_says_comes_out() {
    let (_tmp, t) = terms("bridge-cat");
    let (b, out) = Bridge::start_with(&t, &loc(), 80, 24, |_, _| sv(&["/bin/cat"])).unwrap();
    let out = pump(out);
    assert_eq!(b.heard(BINARY, b"sturnus-here\n"), Heard::On);
    let got = until(&out, "sturnus-here\r\nsturnus-here");
    assert!(got.contains("sturnus-here\r\nsturnus-here"), "{got:?}"); // (the terminal's echo, then cat's own)
    let pid = b.pid().unwrap();
    b.end();
    assert!(gone(pid)); // (sent SIGHUP, and reaped)
}

#[test]
fn the_size_is_the_page_s_and_changes_with_it() {
    let (_tmp, t) = terms("bridge-size");
    let script = "stty size; read x; stty size; read y";
    let (b, out) =
        Bridge::start_with(&t, &loc(), 80, 24, |_, _| sv(&["/bin/sh", "-c", script])).unwrap();
    let out = pump(out);
    assert!(until(&out, "24 80").contains("24 80"));
    assert_eq!(b.heard(TEXT, br#"{"cols": 100, "rows": 30}"#), Heard::On);
    assert_eq!(b.heard(BINARY, b"\n"), Heard::On);
    assert!(until(&out, "30 100").contains("30 100"));
    assert_eq!(
        b.heard(TEXT, br#"{"cols": "120", "rows": 40.9}"#),
        Heard::On
    ); // (as Python's int() reads them)
    assert_eq!(b.heard(BINARY, b"\n"), Heard::On);
    let pid = b.pid().unwrap();
    assert!(!gone_soon(pid));
    b.end();
    assert!(gone(pid));
}

#[test]
fn what_the_page_says_is_taken_as_the_python_took_it() {
    let (_tmp, t) = terms("bridge-rules");
    let (b, _out) = Bridge::start_with(&t, &loc(), 80, 24, |_, _| sv(&["/bin/cat"])).unwrap();
    assert_eq!(b.heard(PING, b"hi"), Heard::Answer(PONG, b"hi".to_vec()));
    assert_eq!(b.heard(PONG, b"x"), Heard::On);
    assert_eq!(b.heard(0, b"x"), Heard::On); // (the rest of a message whose start was lost to a ping)
    assert_eq!(b.heard(TEXT, b"not json"), Heard::End);
    assert_eq!(b.heard(TEXT, br#"{"cols": 80}"#), Heard::End);
    assert_eq!(b.heard(TEXT, br#"{"cols": -1, "rows": 24}"#), Heard::End);
    assert_eq!(b.heard(TEXT, br#"{"cols": 65536, "rows": 24}"#), Heard::End);
    b.end();
}

#[test]
fn a_program_that_cannot_be_started_is_an_error() {
    let (_tmp, t) = terms("bridge-none");
    assert!(
        Bridge::start_with(&t, &loc(), 80, 24, |_, _| sv(&["/nowhere/not-a-program"])).is_err()
    );
}

/// The page's side of a connection: frames written masked, as a browser writes them.
fn send(c: &mut UnixStream, op: u8, data: &[u8]) {
    c.write_all(&frame(op, true, data, Some([3, 1, 4, 1])))
        .unwrap();
}

/// Frames from the bridge until one of OP comes (or the connection ends): all of them.
fn frames_until(c: &mut UnixStream, op: u8) -> Vec<(u8, Vec<u8>)> {
    let mut out = Vec::new();
    while let Some((o, d)) = read_frame(c) {
        out.push((o, d));
        if o == op {
            break;
        }
    }
    out
}

fn bridge(
    argv: &'static [&'static str],
) -> (UnixStream, std::thread::JoinHandle<()>, common::Tmp_) {
    let (tmp, t) = terms("bridge-conn");
    let (page, deck) = UnixStream::pair().unwrap();
    page.set_read_timeout(Some(Duration::from_secs(8))).unwrap();
    let rfile = deck.try_clone().unwrap();
    let h = std::thread::spawn(move || {
        term_bridge_with(&t, rfile, deck, &loc(), 80, 24, move |_, _| sv(argv))
    });
    (page, h, tmp)
}

#[test]
fn on_a_connection_keys_go_in_output_comes_back_and_a_ping_is_answered() {
    let (mut page, h, _tmp) = bridge(&["/bin/cat"]);
    send(&mut page, BINARY, b"abc\n");
    send(&mut page, PING, b"p1");
    let mut seen = Vec::new();
    let end = Instant::now() + Duration::from_secs(8);
    while Instant::now() < end
        && !(seen
            .iter()
            .any(|(o, d): &(u8, Vec<u8>)| *o == PONG && d == b"p1")
            && String::from_utf8_lossy(
                &seen
                    .iter()
                    .filter(|(o, _)| *o == BINARY)
                    .flat_map(|(_, d)| d.clone())
                    .collect::<Vec<u8>>(),
            )
            .contains("abc\r\nabc"))
    {
        match read_frame(&mut page) {
            Some(f) => seen.push(f),
            _ => break,
        }
    }
    assert!(
        seen.iter().any(|(o, d)| *o == PONG && d == b"p1"),
        "{seen:?}"
    );
    let text: Vec<u8> = seen
        .iter()
        .filter(|(o, _)| *o == BINARY)
        .flat_map(|(_, d)| d.clone())
        .collect();
    assert!(String::from_utf8_lossy(&text).contains("abc\r\nabc"));
    send(&mut page, CLOSE, b""); // (the page goes)
    h.join().unwrap();
    let rest = frames_until(&mut page, CLOSE);
    assert_eq!(rest.last().map(|f| f.0), Some(CLOSE)); // (the client ended: a close with nothing in it, and the connection shut)
    assert_eq!(rest.last().map(|f| f.1.len()), Some(0));
    let mut b = [0u8; 16];
    assert_eq!(page.read(&mut b).unwrap_or(0), 0);
}

#[test]
fn a_program_that_ends_ends_the_page_s_terminal() {
    let (mut page, h, _tmp) = bridge(&["/bin/sh", "-c", "echo bye"]);
    let got = frames_until(&mut page, CLOSE);
    let text: Vec<u8> = got
        .iter()
        .filter(|(o, _)| *o == BINARY)
        .flat_map(|(_, d)| d.clone())
        .collect();
    assert!(String::from_utf8_lossy(&text).contains("bye"), "{got:?}");
    assert_eq!(got.last(), Some(&(CLOSE, vec![])));
    h.join().unwrap(); // (the connection shut: the bridge's reading ended with it)
}

#[test]
fn a_size_that_is_no_size_ends_it() {
    let (mut page, h, _tmp) = bridge(&["/bin/cat"]);
    send(&mut page, TEXT, b"{\"cols\": \"wide\"}");
    h.join().unwrap(); // (the bridge ended without the page closing)
    let got = frames_until(&mut page, CLOSE);
    assert_eq!(got.last(), Some(&(CLOSE, vec![])));
}

#[test]
fn a_client_that_cannot_be_started_is_a_terminal_that_ends_at_once() {
    let (mut page, h, _tmp) = bridge(&["/nowhere/not-a-program"]);
    h.join().unwrap();
    assert_eq!(frames_until(&mut page, CLOSE), vec![(CLOSE, vec![])]);
}
