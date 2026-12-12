//! `amail file`: a file made for the person to read, handed to sturnus. Run as a session runs it: the program, in a
//! home of the test's own. What it leaves is what the deck's look takes in (crates/deck/tests/files.rs).

mod common;

use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use serde_json::{Value, json};

const USAGE: &str = "usage: amail file PATH [--name NAME] [--note TEXT] [--for MATTER]";

struct Ran {
    code: Option<i32>,
    out: String,
    err: String,
}

fn amail(s: &common::Sealed, args: &[&str]) -> Ran {
    let o = s
        .command(env!("CARGO_BIN_EXE_amail"))
        .args(args)
        .current_dir(s.path())
        .output()
        .unwrap();
    Ran {
        code: o.status.code(),
        out: String::from_utf8_lossy(&o.stdout).into_owned(),
        err: String::from_utf8_lossy(&o.stderr).into_owned(),
    }
}

/// What is in the mail home's `files/`, by name.
fn left(s: &common::Sealed) -> Vec<String> {
    let mut l: Vec<String> = std::fs::read_dir(s.path().join("mail/files"))
        .map(|rd| {
            rd.flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    l.sort();
    l
}

fn mode(p: &Path) -> u32 {
    std::fs::metadata(p).unwrap().permissions().mode() & 0o777
}

/// The hand-ins in the mail home: each its JSON and the bytes of its copy.
fn handed(s: &common::Sealed) -> Vec<(Value, Vec<u8>)> {
    let home = s.path().join("mail/files");
    left(s)
        .iter()
        .filter(|n| n.ends_with(".json"))
        .map(|n| {
            let j: Value =
                serde_json::from_str(&std::fs::read_to_string(home.join(n)).unwrap()).unwrap();
            let data = std::fs::read(home.join(j["data"].as_str().unwrap())).unwrap();
            (j, data)
        })
        .collect()
}

#[test]
fn a_file_handed_in_leaves_its_copy_and_what_it_is_in_the_mail_home() {
    let s = common::Sealed::new();
    let real = std::fs::canonicalize(s.path()).unwrap();
    std::fs::write(s.path().join("week.md"), "# the week\n").unwrap();
    // (sturnus not running: said, and kept for when it does)
    let r = amail(&s, &["--as", "lead", "file", "week.md"]);
    assert_eq!(
        (r.code, r.out.as_str(), r.err.as_str()),
        (
            Some(0),
            "noted, but sturnus is not running, so nothing keeps it until it does: week.md\n",
            ""
        )
    );
    let got = handed(&s);
    assert_eq!(got.len(), 1);
    let (j, data) = &got[0];
    assert_eq!(data, b"# the week\n");
    let stem = j["data"].as_str().unwrap().strip_suffix(".data").unwrap();
    assert_eq!(left(&s), [format!("{stem}.data"), format!("{stem}.json")]);
    let at = j["at"].as_f64().unwrap();
    assert_eq!(
        j,
        &json!({"from": "lead", "name": "week", "named": false, "note": "", "for": "", "cwd": real.to_string_lossy(),
                "at": at, "file": "week.md", "path": real.join("week.md").to_string_lossy(), "size": 11,
                "data": format!("{stem}.data")})
    );
    // (the folder and every file of it the user's alone, and the mail home it made on the way no less)
    let home = s.path().join("mail/files");
    assert_eq!(mode(&home), 0o700);
    assert_eq!(mode(&s.path().join("mail")), 0o700);
    for n in left(&s) {
        assert_eq!(mode(&home.join(&n)), 0o600, "{n}");
    }

    // (sturnus running: what happens next; a name, a line, a matter; a link followed to the file it leads to)
    std::fs::write(
        s.path().join("mail/deck.json"),
        json!({"at": sturnus_base::now(), "sessions": {}}).to_string(),
    )
    .unwrap();
    std::fs::create_dir_all(s.path().join("out")).unwrap();
    std::fs::write(s.path().join("out/chart-0412.png"), b"\x89PNG\r\n").unwrap();
    std::os::unix::fs::symlink("out/chart-0412.png", s.path().join("chart.png")).unwrap();
    let r = amail(
        &s,
        &[
            "--as",
            "lead",
            "file",
            "chart.png",
            "--name",
            " 进度   图 ",
            "--note",
            "每周  的进度",
            "--for",
            "The App",
        ],
    );
    assert_eq!(
        (r.code, r.out.as_str(), r.err.as_str()),
        (
            Some(0),
            "handed to sturnus: chart.png as “进度 图” is kept with its matter (within a few seconds); the person finds it among the matter's pages and files\n",
            ""
        )
    );
    let got = handed(&s);
    let (j, data) = got.iter().find(|(j, _)| j["file"] == "chart.png").unwrap();
    assert_eq!(data, b"\x89PNG\r\n");
    assert_eq!(
        (
            &j["name"],
            &j["named"],
            &j["note"],
            &j["for"],
            &j["path"],
            &j["size"]
        ),
        (
            &json!("进度 图"),
            &json!(true),
            &json!("每周 的进度"),
            &json!("The App"),
            &json!(real.join("out/chart-0412.png").to_string_lossy()),
            &json!(6)
        )
    );
    // (a name of nothing but its ending is the whole of it; one too long is cut, as the deck cuts it)
    std::fs::write(s.path().join(".env"), "x").unwrap();
    let long = format!("{}.md", "长".repeat(45));
    std::fs::write(s.path().join(&long), "x").unwrap();
    assert_eq!(amail(&s, &["--as", "lead", "file", ".env"]).code, Some(0));
    assert_eq!(amail(&s, &["--as", "lead", "file", &long]).code, Some(0));
    let names: Vec<Value> = handed(&s).iter().map(|(j, _)| j["name"].clone()).collect();
    assert!(names.contains(&json!(".env")), "{names:?}");
    assert!(names.contains(&json!("长".repeat(40))), "{names:?}");
}

#[test]
fn what_cannot_be_handed_in_is_refused_in_words_and_nothing_is_written() {
    let s = common::Sealed::new();
    std::fs::write(s.path().join("week.md"), "w").unwrap();
    std::fs::create_dir_all(s.path().join("a folder")).unwrap();
    // (more than 32 MiB: refused before anything is copied; a sparse file, so nothing that large is written)
    std::fs::File::create(s.path().join("big.bin"))
        .unwrap()
        .set_len((32 << 20) + 1)
        .unwrap();
    let fifo = std::ffi::CString::new(s.path().join("pipe").to_string_lossy().as_bytes()).unwrap();
    assert_eq!(unsafe { libc::mkfifo(fifo.as_ptr(), 0o600) }, 0);
    let long_name = "n".repeat(41);
    let long_note = "n".repeat(121);
    for (args, want) in [
        (&["--as", "lead", "file"][..], USAGE.to_string()),
        (
            &["--as", "lead", "file", "week.md", "more.md"],
            USAGE.into(),
        ),
        (&["--as", "lead", "file", "--name", "x"], USAGE.into()),
        (
            &["--as", "lead", "file", "none.md"],
            "amail: file: none.md: cannot be read (".into(),
        ),
        (
            &["--as", "lead", "file", "a folder"],
            "amail: file: a folder: not a file".into(),
        ),
        (
            &["--as", "lead", "file", "pipe"],
            "amail: file: pipe: not a file".into(),
        ),
        (
            &["--as", "lead", "file", "big.bin"],
            "amail: file: big.bin: more than 32 MiB: not handed in".into(),
        ),
        (
            &["--as", "lead", "file", "week.md", "--name", &long_name],
            "amail: file: a name is one line of at most 40 characters".into(),
        ),
        (
            &["--as", "lead", "file", "week.md", "--name", "a\u{1}b"],
            "amail: file: a name is one line of at most 40 characters".into(),
        ),
        (
            &["--as", "lead", "file", "week.md", "--name", "<b>"],
            "amail: file: a name is one line of at most 40 characters".into(),
        ),
        (
            &["--as", "lead", "file", "week.md", "--note", &long_note],
            "amail: file: a note is one line of at most 120 characters".into(),
        ),
        (
            &["--as", "lead", "file", "week.md", "--note", "a\u{1}b"],
            "amail: file: a note is one line of at most 120 characters".into(),
        ),
        (
            &["file", "week.md"],
            "amail: who are you? pass --as NAME".into(),
        ),
    ] {
        let r = amail(&s, args);
        assert!(
            r.code == Some(1) && r.out.is_empty() && r.err.starts_with(&want),
            "{args:?}: {:?} {:?} {:?}",
            r.code,
            r.out,
            r.err
        );
    }
    assert!(left(&s).is_empty(), "{:?}", left(&s));
    // (a line break in a name or a line is white space, as it is for `amail show`: one line, the spaces run together)
    let r = amail(
        &s,
        &[
            "--as", "lead", "file", "week.md", "--name", "a\nb", "--note", "c\n\nd",
        ],
    );
    assert_eq!(r.code, Some(0), "{}", r.err);
    let home = s.path().join("mail/files");
    let j = left(&s).into_iter().find(|n| n.ends_with(".json")).unwrap();
    let j: Value = serde_json::from_str(&std::fs::read_to_string(home.join(&j)).unwrap()).unwrap();
    assert_eq!((&j["name"], &j["note"]), (&json!("a b"), &json!("c d")));
    std::fs::remove_dir_all(&home).unwrap();
    // (the mail home's folder for files a link to elsewhere: nothing is written there)
    let theirs = s.path().join("theirs");
    std::fs::create_dir_all(&theirs).unwrap();
    std::fs::create_dir_all(s.path().join("mail")).unwrap();
    std::os::unix::fs::symlink(&theirs, s.path().join("mail/files")).unwrap();
    let r = amail(&s, &["--as", "lead", "file", "week.md"]);
    assert_eq!(
        (r.code, r.err.as_str()),
        (
            Some(1),
            "amail: file: the mail home's files/ is not a folder of its own: not handed in\n"
        )
    );
    assert_eq!(std::fs::read_dir(&theirs).unwrap().count(), 0);
}

#[test]
fn the_help_and_a_session_s_start_say_how_a_file_is_handed_in() {
    let s = common::Sealed::new();
    let r = amail(&s, &["help", "all"]);
    let entry = "  amail file PATH [--name NAME] [--note TEXT] [--for MATTER]\n";
    assert!(r.out.contains(entry), "{}", r.out);
    let show = r.out.find("  amail show URL").unwrap();
    let file = r.out.find(entry).unwrap();
    let pack = r.out.find("  amail pack FILE").unwrap();
    assert!(show < file && file < pack);
    // (no `amail files`: amail has no way to ask the running deck what a matter holds)
    assert!(!r.out.contains("amail files"));
    // (its topic, the same as show's, holds the entry; the index names the command)
    let topic = amail(&s, &["help", "file"]);
    assert!(
        topic.code == Some(0)
            && topic.out.starts_with("  amail show URL")
            && topic.out.contains(entry),
        "{}",
        topic.out
    );
    assert!(
        amail(&s, &["help"])
            .out
            .contains("  amail show URL / amail file PATH")
    );
    // (the text a session is given at its start: one sentence of it)
    let o = s
        .command(env!("CARGO_BIN_EXE_amail"))
        .args(["hook", "claude"])
        .current_dir(s.path())
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .and_then(|mut c| {
            use std::io::Write;
            c.stdin.take().unwrap().write_all(
                json!({"hook_event_name": "SessionStart", "session_id": "sess-file-start-01", "source": "startup",
                       "cwd": s.path()})
                .to_string()
                .as_bytes(),
            )?;
            c.wait_with_output()
        })
        .unwrap();
    let said: Value = serde_json::from_slice(&o.stdout).unwrap();
    let ctx = said["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap();
    assert!(
        ctx.contains("a file made for them to read is handed in with amail file PATH."),
        "{ctx}"
    );
}
