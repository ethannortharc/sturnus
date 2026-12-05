//! `sturnus agent-mcp`, the program itself: the tools of a job handed to an agent over its standard input and
//! output, each asked of the deck with the job's token. (The server's every answer is held to the Python's in
//! `crates/agents`; here only that the program gives that server under this name.)
//!
//! The deck is a listener of the test's own on this machine; the program runs with nothing of the person's in its
//! environment.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

/// A deck of one answer per request: what was asked of it is sent to the test.
fn deck(answers: Vec<&'static str>) -> (u16, mpsc::Receiver<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for answer in answers {
            let Ok((mut conn, _)) = listener.accept() else {
                return;
            };
            conn.set_read_timeout(Some(Duration::from_secs(10)))
                .unwrap();
            let mut rd = BufReader::new(conn.try_clone().unwrap());
            let (mut head, mut length) = (String::new(), 0usize);
            loop {
                let mut line = String::new();
                if rd.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                    break;
                }
                if let Some(n) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    length = n.trim().parse().unwrap();
                }
                head.push_str(&line);
            }
            let mut body = vec![0u8; length];
            rd.read_exact(&mut body).unwrap();
            let _ = tx.send(format!("{head}\n{}", String::from_utf8_lossy(&body)));
            let _ = write!(
                conn,
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}",
                answer.len()
            );
        }
    });
    (port, rx)
}

#[test]
fn the_program_serves_a_job_s_tools_to_an_agent() {
    let home = tempfile::tempdir().unwrap();
    let (port, asked) = deck(vec![
        r#"{"ok": true, "tools": [{"name": "look_matters", "description": "the matters", "inputSchema": {"type": "object"}}]}"#,
        r#"{"ok": true, "text": "two matters"}"#,
    ]);
    let mut child = Command::new(env!("CARGO_BIN_EXE_sturnus"))
        .arg("agent-mcp")
        .env_clear()
        .env("HOME", home.path())
        .env("STURNUS_AGENT_URL", format!("http://127.0.0.1:{port}/"))
        .env("STURNUS_AGENT_TOKEN", "job-token-1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let mut out = BufReader::new(child.stdout.take().unwrap());
    let mut say = |line: &str| -> String {
        writeln!(stdin, "{line}").unwrap();
        stdin.flush().unwrap();
        let mut got = String::new();
        out.read_line(&mut got).unwrap();
        got.trim_end().to_string()
    };
    assert_eq!(
        say(
            r#"{"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-03-26"}}"#
        ),
        r#"{"jsonrpc": "2.0", "id": 1, "result": {"protocolVersion": "2025-03-26", "capabilities": {"tools": {}}, "serverInfo": {"name": "sturnus", "version": "1"}}}"#
    );
    assert_eq!(
        say(r#"{"jsonrpc": "2.0", "id": 2, "method": "tools/list"}"#),
        r#"{"jsonrpc": "2.0", "id": 2, "result": {"tools": [{"name": "look_matters", "description": "the matters", "inputSchema": {"type": "object"}}]}}"#
    );
    let first = asked.recv_timeout(Duration::from_secs(10)).unwrap();
    assert!(
        first.starts_with("POST /api/agent/tools HTTP/1.1\r\n"),
        "{first}"
    );
    assert!(
        first
            .to_ascii_lowercase()
            .contains("x-sturnus-agent: job-token-1\r\n"),
        "{first}"
    );
    assert!(
        first.to_ascii_lowercase().contains("x-deck: 1\r\n"),
        "{first}"
    );
    assert_eq!(
        say(
            r#"{"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {"name": "look_matters", "arguments": {"q": "x"}}}"#
        ),
        r#"{"jsonrpc": "2.0", "id": 3, "result": {"content": [{"type": "text", "text": "two matters"}], "isError": false}}"#
    );
    let second = asked.recv_timeout(Duration::from_secs(10)).unwrap();
    assert!(
        second.starts_with("POST /api/agent/call HTTP/1.1\r\n"),
        "{second}"
    );
    assert!(
        second.ends_with(r#"{"name": "look_matters", "args": {"q": "x"}}"#),
        "{second}"
    );
    // (its input ended: the program ends, with nothing said of a failure)
    drop(stdin);
    let status = child.wait().unwrap();
    let mut err = String::new();
    child
        .stderr
        .take()
        .unwrap()
        .read_to_string(&mut err)
        .unwrap();
    assert!(status.success() && err.is_empty(), "{status:?} {err}");
}

/// The deck's way of handing the token over: the program is told a file, and asks with what the file holds. (A
/// command line is read by every account of the machine, and an agent's carries what this program is started with.)
#[test]
fn the_job_s_token_is_read_from_the_file_the_program_is_told() {
    let home = tempfile::tempdir().unwrap();
    let file = home.path().join("job-1.token");
    std::fs::write(&file, "job-token-2").unwrap();
    let (port, asked) = deck(vec![
        r#"{"ok": true, "tools": []}"#,
        r#"{"ok": true, "tools": []}"#,
    ]);
    for (told, sent) in [
        (file.clone(), "job-token-2"),
        (home.path().join("gone"), ""),
    ] {
        let mut child = Command::new(env!("CARGO_BIN_EXE_sturnus"))
            .arg("agent-mcp")
            .env_clear()
            .env("HOME", home.path())
            .env("STURNUS_AGENT_URL", format!("http://127.0.0.1:{port}/"))
            .env("STURNUS_AGENT_TOKEN_FILE", &told)
            .env("STURNUS_AGENT_TOKEN", "not-this-one") // (the file is what counts where both are given)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut stdin = child.stdin.take().unwrap();
        writeln!(
            stdin,
            r#"{{"jsonrpc": "2.0", "id": 1, "method": "tools/list"}}"#
        )
        .unwrap();
        drop(stdin);
        let mut got = String::new();
        BufReader::new(child.stdout.take().unwrap())
            .read_line(&mut got)
            .unwrap();
        assert_eq!(
            got.trim_end(),
            r#"{"jsonrpc": "2.0", "id": 1, "result": {"tools": []}}"#
        );
        let first = asked.recv_timeout(Duration::from_secs(10)).unwrap();
        // (a file that is gone: the job is over, and the deck is asked with no token, which it turns away)
        assert!(
            first
                .to_ascii_lowercase()
                .contains(&format!("x-sturnus-agent: {sent}\r\n")),
            "{first}"
        );
        assert!(child.wait().unwrap().success());
    }
}
