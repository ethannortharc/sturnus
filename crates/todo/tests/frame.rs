//! The whole page with this plugin's script (`frame_page.js`): what goes through more than one script. Its two addresses,
//! on a phone and wide, whichever comes first, its script or the deck's first word, and with the plugin off; the agents'
//! list beside it; and a task given to a new session by either form. Each in a process of its own, all at once.

use std::io::Write;
use std::process::{Child, Command, Stdio};

use serde_json::{Value, json};

fn begin(scene: &str, told: Value) -> Child {
    let here = env!("CARGO_MANIFEST_DIR");
    let mut p = Command::new("node")
        .arg(format!("{here}/tests/frame_page.js"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("node");
    let mut input = told;
    input["scene"] = json!(scene);
    input["root"] = json!(format!("{here}/../.."));
    p.stdin
        .take()
        .unwrap()
        .write_all(input.to_string().as_bytes())
        .unwrap();
    p
}

#[test]
fn the_page_holds_together_with_the_rest() {
    if Command::new("node").arg("--version").output().is_err() {
        eprintln!("no node here: the page is not run");
        return;
    }
    let mut all = vec![];
    for phone in [true, false] {
        for when in ["off", "before", "after"] {
            for at in ["#/tasks", "#/tasks/agents"] {
                all.push(begin(
                    "places",
                    json!({"phone": phone, "when": when, "at": at}),
                ));
            }
        }
    }
    for (scene, told) in [
        ("stays", json!({"phone": false})),
        ("stays", json!({"phone": true})),
        ("agents", json!({})),
        ("archived", json!({"phone": true})),
        ("archived", json!({"phone": false})),
        ("phone_form", json!({})),
        ("phone_twice", json!({})),
        ("phone_late", json!({"project": true})),
        ("phone_late", json!({"project": false})),
        ("phone_order", json!({"first": "folders"})),
        ("phone_order", json!({"first": "words"})),
        ("phone_order", json!({"first": ""})),
        ("phone_next", json!({})),
        ("wide_form", json!({"same": true})),
        ("wide_form", json!({"same": false})),
    ] {
        all.push(begin(scene, told));
    }
    let mut bad = vec![];
    for p in all {
        let out = p.wait_with_output().unwrap();
        if !out.status.success() || out.stdout != b"ok\n" {
            bad.push(String::from_utf8_lossy(&out.stderr).into_owned());
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
