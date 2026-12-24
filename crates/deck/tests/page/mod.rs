//! A test of a page's script (a `*_page.js` beside this folder), run by node.

use std::io::Write;
use std::process::{Command, Stdio};

use serde_json::{Value, json};

/// What SCRIPT prints, given INPUT with `root`, the repository, in it; none where there is no node, and that is said.
pub fn page(script: &str, mut input: Value) -> Option<Value> {
    if Command::new("node").arg("--version").output().is_err() {
        eprintln!("no node here: the page is not run");
        return None;
    }
    let here = env!("CARGO_MANIFEST_DIR");
    input["root"] = json!(format!("{here}/../.."));
    let mut p = Command::new("node")
        .arg(format!("{here}/tests/{script}"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("node");
    let mut to = p.stdin.take().unwrap();
    to.write_all(input.to_string().as_bytes()).unwrap();
    drop(to);
    let out = p.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "{script}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    Some(serde_json::from_slice(&out.stdout).unwrap())
}
