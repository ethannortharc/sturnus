//! A machine that came from the Python version: the hooks and the status line it wrote name its interpreter in front
//! of the stable path. This program's `install` writes them again in its own way, once, and leaves everything else
//! in those files as it found it.

mod common;

use serde_json::{Value, json};
use std::path::Path;

fn read(f: &Path) -> Value {
    serde_json::from_str(&std::fs::read_to_string(f).unwrap()).unwrap()
}

fn write(f: &Path, v: &Value) {
    std::fs::create_dir_all(f.parent().unwrap()).unwrap();
    std::fs::write(f, serde_json::to_string_pretty(v).unwrap()).unwrap();
}

/// Every command in a value, in the order they stand.
fn commands(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::Object(o) => {
            for (k, x) in o {
                match x {
                    Value::String(s) if k == "command" => out.push(s.clone()),
                    _ => commands(x, out),
                }
            }
        }
        Value::Array(a) => a.iter().for_each(|x| commands(x, out)),
        _ => {}
    }
}

fn commands_of(f: &Path) -> Vec<String> {
    let mut out = Vec::new();
    commands(&read(f), &mut out);
    out
}

#[test]
fn what_the_python_wrote_is_written_again_in_this_program_s_way() {
    let s = common::Sealed::new();
    let home = s.path().join("home");
    let me = home.join(".local/bin/amail").display().to_string();
    let py = |rest: &str| format!("/usr/bin/python3 {me} {rest}");
    let (claude, codex, cursor) = (
        home.join(".claude/settings.json"),
        home.join(".codex/hooks.json"),
        home.join(".cursor/hooks.json"),
    );
    // (as the Python's install left the three files: its hooks, the person's own beside them, their status line run
    // through amail's)
    let group = |c: String| json!({"hooks": [{"type": "command", "command": c, "timeout": 10}]});
    let mut hooks = serde_json::Map::new();
    for ev in [
        "SessionStart",
        "UserPromptSubmit",
        "PreToolUse",
        "PostToolUse",
        "PermissionRequest",
        "Notification",
        "Stop",
        "SessionEnd",
    ] {
        hooks.insert(ev.into(), json!([group(py("hook claude"))]));
    }
    hooks["Stop"] = json!([
        group("/usr/bin/python3 /somewhere/of/mine/notify.py hook claude".into()),
        group(py("hook claude")),
        // (another amail, not the one at the stable path: theirs)
        group("/usr/bin/python3 /somewhere/else/amail hook claude".into()),
    ]);
    write(
        &claude,
        &json!({"model": "opus", "hooks": hooks,
            "statusLine": {"type": "command", "command": py("statusline '/usr/bin/python3 $HOME/sl.py --wide'"), "padding": 0}}),
    );
    write(
        &codex,
        &json!({"hooks": {"Stop": [group(py("hook codex"))], "SessionStart": [group(py("hook codex"))]}}),
    );
    write(
        &cursor,
        &json!({"version": 1, "hooks": {"stop": [{"command": py("hook cursor"), "timeout": 10}, {"command": "python3 mine.py"}]}}),
    );

    let run = || {
        let out = s
            .command(env!("CARGO_BIN_EXE_amail"))
            .arg("install")
            .current_dir(s.path())
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    };
    run();

    let got = commands_of(&claude);
    // (the eight events once each, the person's two hooks at Stop as they were, the status line last)
    assert_eq!(got.len(), 11, "{got:#?}");
    assert_eq!(
        got.iter()
            .filter(|c| **c == format!("{me} hook claude"))
            .count(),
        8,
        "{got:#?}"
    );
    assert!(got.contains(&"/usr/bin/python3 /somewhere/of/mine/notify.py hook claude".to_string()));
    assert!(got.contains(&"/usr/bin/python3 /somewhere/else/amail hook claude".to_string()));
    assert!(
        got.contains(&format!(
            "exec {me} statusline '/usr/bin/python3 $HOME/sl.py --wide'"
        )),
        "{got:#?}"
    );
    let after = read(&claude);
    assert_eq!(
        (&after["model"], &after["statusLine"]["padding"]),
        (&json!("opus"), &json!(0))
    );
    // (Codex and Cursor: theirs written again too, the events the Python had not known added in this program's way)
    let got = commands_of(&codex);
    assert_eq!(got.len(), 7, "{got:#?}");
    assert!(
        got.iter().all(|c| *c == format!("{me} hook codex")),
        "{got:#?}"
    );
    let got = commands_of(&cursor);
    assert_eq!(
        got.iter()
            .filter(|c| **c == format!("{me} hook cursor"))
            .count(),
        8,
        "{got:#?}"
    );
    assert_eq!(got.iter().filter(|c| *c == "python3 mine.py").count(), 1);
    assert!(
        !got.iter().any(|c| c.starts_with("/usr/bin/python3 ")),
        "{got:#?}"
    );

    // (a second install changes nothing)
    let before: Vec<String> = [&claude, &codex, &cursor]
        .iter()
        .map(|f| std::fs::read_to_string(f).unwrap())
        .collect();
    run();
    let again: Vec<String> = [&claude, &codex, &cursor]
        .iter()
        .map(|f| std::fs::read_to_string(f).unwrap())
        .collect();
    assert_eq!(before, again);

    // (and taking amail out again gives the person's status line back as they had it)
    let out = s
        .command(env!("CARGO_BIN_EXE_amail"))
        .arg("uninstall")
        .current_dir(s.path())
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let got = commands_of(&claude);
    assert!(
        got.contains(&"/usr/bin/python3 $HOME/sl.py --wide".to_string()),
        "{got:#?}"
    );
    assert!(got.contains(&"/usr/bin/python3 /somewhere/of/mine/notify.py hook claude".to_string()));
}

#[test]
fn only_the_python_s_own_shape_is_taken_for_the_python_s() {
    use sturnus_mail::install::without_python;
    let me = "/home/someone/.local/bin/amail";
    let ours = |c: &str| without_python(c, me);
    assert_eq!(
        ours(&format!("/usr/bin/python3 {me} hook claude")),
        Some(format!("{me} hook claude"))
    );
    assert_eq!(
        ours(&format!("python3.12 {me} statusline 'a b' c")),
        Some(format!("{me} statusline 'a b' c"))
    );
    assert_eq!(
        ours(&format!("/opt/x/bin/python {me}")),
        Some(me.to_string())
    );
    for c in [
        format!("{me} hook claude"),                      // (this program's)
        format!("/usr/bin/python3 {me}-old hook claude"), // (another file)
        "/usr/bin/python3 /elsewhere/amail hook claude".to_string(),
        format!("/usr/bin/env {me} hook claude"), // (no Python in front)
        format!("/usr/bin/python3  {me} hook claude"), // (not as the Python wrote it)
        format!("sh -c '/usr/bin/python3 {me} hook claude'"),
        "/usr/bin/python3".to_string(),
        String::new(),
    ] {
        assert_eq!(ours(&c), None, "{c}");
    }
    assert_eq!(without_python("python3  hook claude", ""), None);
}

#[test]
fn the_status_line_is_written_so_that_either_program_takes_it_back() {
    use sturnus_mail::install::statusline_ours;
    let me = "/home/someone/.local/bin/amail";
    // (the person's own, run through amail's: four words, the second amail, the third `statusline`: what the
    // Python's `statusline_back` asks of a line before it takes amail out of it)
    let through = statusline_ours(
        &format!("/usr/bin/python3 {me} statusline 'echo mine; cat'"),
        me,
    )
    .unwrap();
    assert_eq!(through, format!("exec {me} statusline 'echo mine; cat'"));
    let words: Vec<&str> = through.splitn(4, ' ').collect();
    assert!(words.len() == 4 && words[1].ends_with("amail") && words[2] == "statusline");
    // (amail's alone, as the person set it)
    assert_eq!(
        statusline_ours(&format!("/usr/bin/python3 {me} statusline"), me),
        Some(format!("{me} statusline"))
    );
    assert_eq!(
        statusline_ours(&format!("exec {me} statusline 'x'"), me),
        None
    );
    assert_eq!(statusline_ours("/usr/bin/python3 $HOME/sl.py", me), None);
}
