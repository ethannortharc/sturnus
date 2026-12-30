//! A test of a page's script (a `*_page.js` beside this folder), run by node.

use std::io::Write;
use std::process::{Command, Stdio};

use serde_json::{Value, json};

/// Where node is; none where there is no node, and that is said. (Asked before a test puts a `PATH` of its own in the
/// place of this one, by which node would not be found and its page never run. Another test of the same program may have
/// done so just now, beside this one: node is looked for where it usually is, too.)
pub fn node() -> Option<String> {
    let usual = ["node", "/opt/homebrew/bin/node", "/usr/local/bin/node"];
    let found = usual.iter().find_map(|node| {
        let asked = Command::new(node)
            .args(["-e", "process.stdout.write(process.execPath)"])
            .output()
            .ok()?;
        let at = String::from_utf8(asked.stdout).ok()?;
        (asked.status.success() && !at.is_empty()).then_some(at)
    });
    if found.is_none() {
        eprintln!("no node here: the page is not run");
    }
    found
}

/// What SCRIPT prints, given INPUT with `root`, the repository, in it; none where there is no node.
#[allow(dead_code)]
pub fn page(script: &str, input: Value) -> Option<Value> {
    Some(run(&node()?, script, input))
}

/// The same, by the node that was found before.
pub fn run(node: &str, script: &str, mut input: Value) -> Value {
    let here = env!("CARGO_MANIFEST_DIR");
    input["root"] = json!(format!("{here}/../.."));
    let mut p = Command::new(node)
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
    serde_json::from_slice(&out.stdout).unwrap()
}
