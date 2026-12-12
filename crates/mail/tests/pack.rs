//! `amail pack`: what a project's package is, a file checked against it, and one handed to sturnus. Run as a
//! session runs it: the program, in a home of the test's own.

mod common;

use serde_json::{Value, json};

const SAMPLE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../package/tests/sample.json");

const USAGE: &str = "usage: amail pack FILE [--for FOLDER] / amail pack patch FILE [--for FOLDER] / amail pack check FILE / amail pack format";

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

/// What was handed in: the files of `packs` in the mail home, read.
fn handed(s: &common::Sealed) -> Vec<Value> {
    let d = s.path().join("mail/packs");
    let mut names: Vec<_> = match std::fs::read_dir(&d) {
        Ok(l) => l.flatten().map(|e| e.path()).collect(),
        Err(_) => vec![],
    };
    names.sort();
    names
        .iter()
        .map(|f| serde_json::from_str(&std::fs::read_to_string(f).unwrap()).unwrap())
        .collect()
}

fn sample() -> Value {
    serde_json::from_str(&std::fs::read_to_string(SAMPLE).unwrap()).unwrap()
}

#[test]
fn what_a_package_is_and_a_file_s_faults_are_anyone_s_to_ask() {
    let s = common::Sealed::new();
    // (the format's own document, whole, with no name asked for)
    let r = amail(&s, &["pack", "format"]);
    assert_eq!(
        (r.code, r.out.as_str(), r.err.as_str()),
        (
            Some(0),
            format!("{}\n", sturnus_package::DOC.trim_end()).as_str(),
            ""
        )
    );
    assert!(r.out.contains(sturnus_package::FORMAT));

    // (a file as the format says: what it holds, and no fault)
    let r = amail(&s, &["pack", "check", SAMPLE]);
    let (faults, counts) = sturnus_package::check(&sample());
    assert!(faults.is_empty());
    assert_eq!(
        (r.code, r.out.as_str(), r.err.as_str()),
        (
            Some(0),
            sturnus_package::said(&faults, &counts).as_str(),
            ""
        )
    );
    assert!(r.out.ends_with("faults: 0\n"), "{}", r.out);

    // (one that is not: each fault on a line, and the command fails)
    let mut bad = sample();
    bad["deploys"][0]["at"] = json!("yesterday");
    bad["parts"][0]["kind"] = json!("thing");
    let file = s.path().join("bad.json");
    std::fs::write(&file, format!("\u{feff}{bad}")).unwrap();
    let r = amail(&s, &["pack", "check", "bad.json"]);
    assert_eq!((r.code, r.err.as_str()), (Some(1), ""));
    let lines: Vec<&str> = r.out.lines().collect();
    assert!(
        lines.len() >= 4
            && lines[..lines.len() - 2].iter().all(|l| l.starts_with("- "))
            && lines.iter().any(|l| l.contains("`at` is no YYYY-MM-DD"))
            && r.out.ends_with(&format!("faults: {}\n", lines.len() - 2)),
        "{}",
        r.out
    );

    // (no file, no JSON, too much said: the reason, and nothing printed)
    std::fs::write(s.path().join("notes.txt"), "not json").unwrap();
    for (args, want) in [
        (
            &["pack", "check", "none.json"][..],
            "amail: pack: none.json: cannot be read (",
        ),
        (
            &["pack", "check", "notes.txt"],
            "amail: pack: notes.txt: not JSON (",
        ),
        (&["pack", "check"], USAGE),
        (&["pack", "check", "bad.json", "more"], USAGE),
    ] {
        let r = amail(&s, args);
        assert!(
            r.code == Some(1) && r.out.is_empty() && r.err.starts_with(want),
            "{args:?}: {:?} {:?} {:?}",
            r.code,
            r.out,
            r.err
        );
    }
    assert!(handed(&s).is_empty(), "asking hands nothing in");
}

#[test]
fn a_package_is_handed_in_only_whole_and_by_a_session_with_a_name() {
    let s = common::Sealed::new();
    let here = std::fs::canonicalize(s.path()).unwrap();
    let here = here.to_string_lossy();

    // (the file as it is, for the folder the session stands in; no deck runs in this home, and it says so)
    let r = amail(&s, &["--as", "wk-one", "pack", SAMPLE]);
    assert_eq!(
        (r.code, r.out.as_str(), r.err.as_str()),
        (
            Some(0),
            "noted, but sturnus is not running, so nothing takes it in until it does: the package of 示例\n",
            ""
        )
    );
    let got = handed(&s);
    assert_eq!(got.len(), 1);
    let at = got[0]["at"].as_f64().unwrap();
    assert_eq!(
        got[0],
        json!({"from": "wk-one", "for": here, "cwd": here, "at": at, "doc": sample()})
    );
    assert!(at > 1.7e9);

    // (for another folder: a whole path as it is, one that is not from where the session stands)
    for (folder, want) in [
        ("/made/up/repo", "/made/up/repo".to_string()),
        ("sub/dir", format!("{here}/sub/dir")),
    ] {
        let r = amail(&s, &["--as", "wk-one", "pack", "--for", folder, SAMPLE]);
        assert_eq!((r.code, r.err.as_str()), (Some(0), ""), "{}", r.out);
        let got = handed(&s);
        let last = got.last().unwrap();
        assert_eq!((&last["for"], &last["cwd"]), (&json!(want), &json!(here)));
    }
    assert_eq!(handed(&s).len(), 3);

    // (a file with a fault: its faults said, and nothing handed in)
    let mut bad = sample();
    bad["deploys"][0]["at"] = json!("yesterday");
    std::fs::write(s.path().join("bad.json"), bad.to_string()).unwrap();
    let r = amail(&s, &["--as", "wk-one", "pack", "bad.json"]);
    assert_eq!(
        (r.code, r.err.as_str()),
        (
            Some(1),
            "amail: pack: not handed in: the file is not as the format says (amail pack format)\n"
        )
    );
    assert!(
        r.out.contains("`at` is no YYYY-MM-DD") && r.out.ends_with("faults: 1\n"),
        "{}",
        r.out
    );

    // (nobody's, no file named, two named, a file that is not there)
    for (args, want) in [
        (&["pack", SAMPLE][..], "amail: who are you?"),
        (&["--as", "wk-one", "pack"], USAGE),
        (&["--as", "wk-one", "pack", SAMPLE, "bad.json"], USAGE),
        (
            &["--as", "wk-one", "pack", "none.json"],
            "amail: pack: none.json: cannot be read (",
        ),
    ] {
        let r = amail(&s, args);
        assert!(
            r.code == Some(1) && r.err.starts_with(want),
            "{args:?}: {:?} {:?} {:?}",
            r.code,
            r.out,
            r.err
        );
    }
    assert_eq!(handed(&s).len(), 3);
}

#[test]
fn the_help_says_how_a_package_is_handed_in() {
    let s = common::Sealed::new();
    let line = "  amail pack FILE [--for FOLDER] / amail pack patch FILE [--for FOLDER] / amail pack check FILE / amail pack format\n";
    let r = amail(&s, &["help", "all"]);
    assert!(
        r.code == Some(0) && r.out.contains(&format!("\n{line}")),
        "{}",
        r.out
    );
    for asked in [&["help", "pack"][..], &["pack", "--help"]] {
        let r = amail(&s, asked);
        assert!(r.code == Some(0) && r.out.starts_with(line), "{}", r.out);
    }
}

#[test]
fn a_patch_is_handed_in_when_its_form_is_as_a_patch_s() {
    let s = common::Sealed::new();
    let here = std::fs::canonicalize(s.path()).unwrap();
    let here = here.to_string_lossy();
    let patch = json!({"format": "sturnus.package.patch/1", "rev": "abc1234",
                       "issues": {"set": [{"id": "i.web", "state": "closed"}]}});
    std::fs::write(s.path().join("patch.json"), patch.to_string()).unwrap();

    // (handed in as a package is, with the patch in the place of the document)
    let r = amail(&s, &["--as", "wk-one", "pack", "patch", "patch.json"]);
    assert_eq!(
        (r.code, r.out.as_str(), r.err.as_str()),
        (
            Some(0),
            "noted, but sturnus is not running, so nothing takes it in until it does: a patch of the package\n",
            ""
        )
    );
    let got = handed(&s);
    assert_eq!(got.len(), 1);
    let at = got[0]["at"].as_f64().unwrap();
    assert_eq!(
        got[0],
        json!({"from": "wk-one", "for": here, "cwd": here, "at": at, "patch": patch})
    );
    // (for another folder, the option before or after)
    let r = amail(
        &s,
        &[
            "--as",
            "wk-one",
            "pack",
            "--for",
            "/made/up/repo",
            "patch",
            "patch.json",
        ],
    );
    assert_eq!((r.code, r.err.as_str()), (Some(0), ""), "{}", r.out);
    let r = amail(
        &s,
        &[
            "--as",
            "wk-one",
            "pack",
            "patch",
            "patch.json",
            "--for",
            "sub",
        ],
    );
    assert_eq!((r.code, r.err.as_str()), (Some(0), ""), "{}", r.out);
    let got = handed(&s);
    assert_eq!(
        got.iter()
            .map(|g| g["for"].as_str().unwrap().to_string())
            .collect::<Vec<_>>(),
        [
            here.to_string(),
            "/made/up/repo".into(),
            format!("{here}/sub")
        ]
    );

    // (a patch not as its form says: its faults, and nothing handed in)
    std::fs::write(
        s.path().join("bad.json"),
        json!({"format": "sturnus.package/2", "parts": [], "issues": {"set": [{"title": "x"}]}})
            .to_string(),
    )
    .unwrap();
    let r = amail(&s, &["--as", "wk-one", "pack", "patch", "bad.json"]);
    assert_eq!(
        (r.code, r.out.as_str(), r.err.as_str()),
        (
            Some(1),
            "- `format` is not \"sturnus.package.patch/1\"\n- `parts` is no object of `set`, `drop`, `order`\n\
             - `issues.set[0]` names no item: it has no `id`\n",
            "amail: pack patch: not handed in: the file is not as a patch's form says (amail pack format, \"A patch\")\n"
        )
    );
    // (nobody's, no file, two files, a file that is not there or no JSON)
    std::fs::write(s.path().join("notes.txt"), "not json").unwrap();
    for (args, want) in [
        (&["pack", "patch", "patch.json"][..], "amail: who are you?"),
        (&["--as", "wk-one", "pack", "patch"], USAGE),
        (
            &["--as", "wk-one", "pack", "patch", "patch.json", "bad.json"],
            USAGE,
        ),
        (
            &["--as", "wk-one", "pack", "patch", "none.json"],
            "amail: pack: none.json: cannot be read (",
        ),
        (
            &["--as", "wk-one", "pack", "patch", "notes.txt"],
            "amail: pack: notes.txt: not JSON (",
        ),
    ] {
        let r = amail(&s, args);
        assert!(
            r.code == Some(1) && r.out.is_empty() && r.err.starts_with(want),
            "{args:?}: {:?} {:?} {:?}",
            r.code,
            r.out,
            r.err
        );
    }
    assert_eq!(handed(&s).len(), 3);
}
