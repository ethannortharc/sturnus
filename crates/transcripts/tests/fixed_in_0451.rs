//! Faults the port kept from the Python (porting.md, "The conversation files"), put right in 0.45.1: each test shows
//! the fault as it was and holds what is done now. Made-up files in temporary folders only.
//!
//! A test binary of its own: its tests run in a time zone with summer time (set once, before anything else asks the
//! clock), and none of them empties the crate's caches (`forget`), which some of these look at.

use std::collections::HashSet;
use std::fs;
use std::path::Path;
use std::sync::Once;

use serde_json::{Value, json};
use sturnus_transcripts::*;

/// Sydney's rules, written out so that no zone file is needed: ten hours east, eleven in summer (October to April).
const ZONE: &str = "AEST-10AEDT,M10.1.0,M4.1.0/3";

fn zone() {
    static SET: Once = Once::new();
    // SAFETY: every test of this binary calls this first, and the others wait for it: no thread reads the
    // environment while it is set.
    SET.call_once(|| unsafe { std::env::set_var("TZ", ZONE) });
}

fn obj(v: Value) -> Obj {
    v.as_object().expect("an object").clone()
}

fn text(p: &Path) -> String {
    p.to_str().unwrap().to_owned()
}

fn lines(rows: &[Value]) -> String {
    rows.iter().map(|l| dumps(l) + "\n").collect()
}

fn none() -> HashSet<(String, String)> {
    HashSet::new()
}

/// A home with a folder to work in: (the temporary folder, home, work).
fn world() -> (tempfile::TempDir, String, String) {
    zone();
    let tmp = tempfile::tempdir().unwrap();
    let root = fs::canonicalize(tmp.path()).unwrap();
    let (home, work) = (root.join("home"), root.join("work"));
    fs::create_dir_all(&home).unwrap();
    fs::create_dir_all(&work).unwrap();
    (tmp, text(&home), text(&work))
}

const DAY: &str = ".codex/sessions/2026/07/04";

fn rollout(home: &str, id: &str) -> String {
    let d = format!("{home}/{DAY}");
    fs::create_dir_all(&d).unwrap();
    format!("{d}/rollout-2026-07-04T10-00-00-{id}.jsonl")
}

fn codex_first(id: Value, work: &str) -> Value {
    json!({"type": "session_meta", "timestamp": "2026-07-04T10:00:00.000Z",
           "payload": {"id": id, "cwd": work, "source": "cli", "originator": "codex-tui", "timestamp": "2026-07-04T10:00:00.000Z"}})
}

fn codex_says(role: &str, text: &str) -> Value {
    let part = if role == "user" {
        "input_text"
    } else {
        "output_text"
    };
    json!({"type": "response_item", "timestamp": "2026-07-04T10:00:05.000Z",
           "payload": {"type": "message", "role": role, "content": [{"type": part, "text": text}]}})
}

/// A Codex thread on disk: its first line, an ask, an answer after it (so that the ask is no last line).
fn thread(home: &str, work: &str, id: Value, ask: &str) -> String {
    let f = rollout(home, id.as_str().unwrap_or("odd"));
    let rows = [
        codex_first(id, work),
        codex_says("user", ask),
        codex_says("assistant", "On it."),
    ];
    fs::write(&f, lines(&rows)).unwrap();
    f
}

fn listed(got: &[Obj]) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = got
        .iter()
        .map(|c| {
            (
                py_str(&c["conv"]),
                c["title"].as_str().unwrap_or("").to_owned(),
            )
        })
        .collect();
    out.sort();
    out
}

/// (1) `codex_meta` read a thread's first line once for the life of the deck: met before that line was written, a
/// thread was `{}` for good.
#[test]
fn fixed_in_0451_a_codex_thread_met_before_its_first_line_is_read_again() {
    let (_tmp, home, work) = world();
    let id = "11111111-2222-7333-8444-0000000000a1";
    let f = rollout(&home, id);
    let first = dumps(&codex_first(json!(id), &work));
    let rest = lines(&[
        codex_says("user", "tidy the docs"),
        codex_says("assistant", "On it."),
    ]);
    with_home(Path::new(&home), || {
        // (the file is there before anything is written in it, then with half its first line)
        fs::write(&f, "").unwrap();
        assert_eq!(codex_meta(&f), Obj::new());
        assert_eq!(listed(&codex_convs(&none()).unwrap()), vec![]);
        fs::write(&f, &first[..40]).unwrap();
        assert_eq!(codex_meta(&f), Obj::new());
        // its first line whole: what the thread is is read now, and it is listed
        fs::write(&f, format!("{first}\n{rest}")).unwrap();
        assert_eq!(codex_meta(&f)["id"], json!(id));
        assert_eq!(codex_meta(&f)["cwd"], json!(work));
        assert_eq!(
            listed(&codex_convs(&none()).unwrap()),
            vec![(id.to_owned(), "tidy the docs".to_owned())]
        );
        // what was read of a whole first line is kept: the file is not read again for it
        fs::write(&f, format!("{}\n{rest}", first.replace(id, "another"))).unwrap();
        assert_eq!(codex_meta(&f)["id"], json!(id));
    });
}

/// (2) `opening` dropped the last line even when the file ended with a newline: a conversation of one whole line had
/// no opening, no `first_ask`, and was not listed.
#[test]
fn fixed_in_0451_a_conversation_of_one_whole_line_has_its_opening() {
    let (_tmp, home, work) = world();
    let a = "aaaaaaaa-0000-4000-8000-0000000000a2";
    let proj = format!("{home}/.claude/projects/-work");
    fs::create_dir_all(&proj).unwrap();
    let f = format!("{proj}/{a}.jsonl");
    let ask = json!({"type": "user", "message": {"role": "user", "content": "fix the login page"}, "cwd": work,
                     "entrypoint": "cli", "sessionId": a, "timestamp": "2026-07-04T10:00:00.000Z"});
    fs::write(&f, lines(std::slice::from_ref(&ask))).unwrap();
    assert_eq!(opening(&f, 2500), ["用户: fix the login page"]);
    assert_eq!(first_ask(&f), "fix the login page");
    with_home(Path::new(&home), || {
        assert_eq!(
            listed(&claude_convs(&none())),
            vec![(a.to_owned(), "fix the login page".to_owned())]
        );
    });
    // a last line not ended yet is still left out: it may be cut short
    let more =
        json!({"type": "user", "message": {"role": "user", "content": "and the sign-up page"}});
    fs::write(&f, format!("{}{}", lines(&[ask]), dumps(&more))).unwrap();
    assert_eq!(opening(&f, 2500), ["用户: fix the login page"]);
    // Codex's: a thread of its first line and one ask, both ended
    let id = "11111111-2222-7333-8444-0000000000a2";
    let c = rollout(&home, id);
    fs::write(
        &c,
        lines(&[
            codex_first(json!(id), &work),
            codex_says("user", "count the rows"),
        ]),
    )
    .unwrap();
    assert_eq!(first_ask(&c), "count the rows");
    with_home(Path::new(&home), || {
        assert_eq!(
            listed(&codex_convs(&none()).unwrap()),
            vec![(id.to_owned(), "count the rows".to_owned())]
        );
    });
}

/// (2) … and it cut lines as `str.splitlines` does, at U+2028, U+2029 and U+0085 too, which JSON allows raw inside a
/// string: such a line's words were lost.
#[test]
fn fixed_in_0451_a_line_ends_only_at_its_newline() {
    let (_tmp, _home, _work) = world();
    let tmp = tempfile::tempdir().unwrap();
    let f = format!("{}/c.jsonl", text(tmp.path()));
    let words = "first\u{2028}second\u{2029}third\u{85}fourth";
    // (written raw, as Claude Code writes them, not as \u escapes)
    let raw = format!(r#"{{"type":"user","message":{{"role":"user","content":"{words}"}}}}"#);
    let answer = json!({"type": "assistant", "message": {"role": "assistant", "content": "Done."}});
    fs::write(&f, format!("{raw}\n{}", lines(&[answer]))).unwrap();
    assert!(
        fs::read(&f)
            .unwrap()
            .windows(3)
            .any(|w| w == "\u{2028}".as_bytes())
    );
    assert_eq!(opening(&f, 2500), [format!("用户: {words}")]);
    assert_eq!(first_ask(&f), "first second third fourth");
}

/// (3) `first_time` read a UTC timestamp as local time and took off `time.timezone`: an hour off while summer time was
/// in force. (This binary runs in Sydney's zone: summer time in January, none in July.)
#[test]
fn fixed_in_0451_when_a_conversation_began_is_exact_in_summer_time_too() {
    let (_tmp, home, work) = world();
    let f = format!("{work}/c.jsonl");
    for (ts, exact) in [
        ("2026-01-15T10:00:00.000Z", 1_768_471_200.0),
        ("2026-07-04T10:00:00.000Z", 1_783_159_200.0),
    ] {
        let rows = [
            json!({"type": "permission-mode", "permissionMode": "default"}),
            json!({"type": "user", "message": {"role": "user", "content": "go"}, "timestamp": ts}),
        ];
        fs::write(&f, lines(&rows)).unwrap();
        assert_eq!(first_time(&f), Some(exact), "{ts}");
    }
    // and so is a sub-agent's start, which is read with it
    let a = "aaaaaaaa-0000-4000-8000-0000000000a3";
    let proj = format!("{home}/.claude/projects/-work");
    let subs = format!("{proj}/{a}/subagents");
    fs::create_dir_all(&subs).unwrap();
    let main = format!("{proj}/{a}.jsonl");
    fs::write(
        &main,
        lines(&[json!({"type": "user", "message": {"role": "user", "content": "go"}})]),
    )
    .unwrap();
    fs::write(
        format!("{subs}/agent-abcdef12.meta.json"),
        dumps(&json!({"agentType": "explorer", "description": "look it up"})),
    )
    .unwrap();
    fs::write(
        format!("{subs}/agent-abcdef12.jsonl"),
        lines(&[
            json!({"type": "user", "message": {"role": "user", "content": "look"}, "timestamp": "2026-01-15T10:00:00.000Z"}),
        ]),
    )
    .unwrap();
    let s = obj(json!({"kind": "claude", "session": a, "transcript": main}));
    with_home(Path::new(&home), || {
        let got = subagents_of(&s, &|_: &str, _: &str| false);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0]["start"], json!(1_768_471_200.0));
    });
}

/// (4) `transcript_items(path, 0)` gave every item (`out[-0:]`).
#[test]
fn fixed_in_0451_a_count_of_none_gives_no_items() {
    let (_tmp, _home, work) = world();
    let f = format!("{work}/c.jsonl");
    let rows: Vec<Value> = ["one", "two", "three"]
        .iter()
        .map(|t| json!({"type": "user", "message": {"role": "user", "content": t}}))
        .collect();
    fs::write(&f, lines(&rows)).unwrap();
    assert_eq!(transcript_items(&f, 120).len(), 3);
    assert_eq!(transcript_items(&f, 2).len(), 2);
    assert_eq!(transcript_items(&f, 0), Vec::<Obj>::new());
}

/// (7) `codex_convs` failed whole (and with it the deck's look through the disk, Claude Code's conversations too) on
/// one line of Codex's index that is JSON and no object.
#[test]
fn fixed_in_0451_a_line_of_codex_s_index_that_is_no_object_costs_that_line() {
    let (_tmp, home, work) = world();
    let (a, b) = (
        "11111111-2222-7333-8444-0000000000b1",
        "11111111-2222-7333-8444-0000000000b2",
    );
    thread(&home, &work, json!(a), "ask a");
    thread(&home, &work, json!(b), "ask b");
    let index = format!(
        "{}\n[1]\n\"words\"\n5\nnull\n{}\n",
        dumps(&json!({"id": a, "thread_name": "Named a"})),
        dumps(&json!({"id": b, "thread_name": "Named b"}))
    );
    fs::write(format!("{home}/.codex/session_index.jsonl"), index).unwrap();
    with_home(Path::new(&home), || {
        assert_eq!(
            listed(&codex_convs(&none()).unwrap()),
            vec![(a.into(), "Named a".into()), (b.into(), "Named b".into())]
        );
    });
}

/// (7) … on a byte that is no UTF-8 anywhere in that index.
#[test]
fn fixed_in_0451_a_byte_that_is_no_utf8_in_codex_s_index_costs_that_line() {
    let (_tmp, home, work) = world();
    let (a, b) = (
        "11111111-2222-7333-8444-0000000000c1",
        "11111111-2222-7333-8444-0000000000c2",
    );
    thread(&home, &work, json!(a), "ask a");
    thread(&home, &work, json!(b), "ask b");
    let mut index = dumps(&json!({"id": a, "thread_name": "Named a"})).into_bytes();
    index.extend_from_slice(b"\n{\"id\": \"");
    index.extend_from_slice(a.as_bytes());
    index.extend_from_slice(b"\", \"thread_name\": \"caf\xe9\"}\n");
    index.extend_from_slice(dumps(&json!({"id": b, "thread_name": "Named b"})).as_bytes());
    index.push(b'\n');
    fs::write(format!("{home}/.codex/session_index.jsonl"), index).unwrap();
    with_home(Path::new(&home), || {
        assert_eq!(
            listed(&codex_convs(&none()).unwrap()),
            vec![(a.into(), "Named a".into()), (b.into(), "Named b".into())]
        );
    });
}

/// (7) … on a thread whose id is a list (or an object).
#[test]
fn fixed_in_0451_a_thread_whose_id_is_a_list_is_passed_over() {
    let (_tmp, home, work) = world();
    let a = "11111111-2222-7333-8444-0000000000d1";
    thread(&home, &work, json!(a), "ask a");
    for (name, id) in [("list", json!([1, 2])), ("object", json!({"k": 1}))] {
        let f = rollout(&home, name);
        fs::write(
            &f,
            lines(&[
                codex_first(id, &work),
                codex_says("user", "odd"),
                codex_says("assistant", "x"),
            ]),
        )
        .unwrap();
    }
    with_home(Path::new(&home), || {
        assert_eq!(
            listed(&codex_convs(&none()).unwrap()),
            vec![(a.into(), "ask a".into())]
        );
    });
}

/// (7) … on a thread's file gone between being listed and being read. (Made to happen without a race: a link listed
/// whose file is gone, its first line read while it was there.)
#[test]
fn fixed_in_0451_a_thread_s_file_gone_between_listing_and_reading_is_passed_over() {
    let (tmp, home, work) = world();
    let (a, g) = (
        "11111111-2222-7333-8444-0000000000e1",
        "11111111-2222-7333-8444-0000000000e2",
    );
    thread(&home, &work, json!(a), "ask a");
    let real = format!(
        "{}/elsewhere.jsonl",
        text(&fs::canonicalize(tmp.path()).unwrap())
    );
    fs::write(
        &real,
        lines(&[
            codex_first(json!(g), &work),
            codex_says("user", "gone soon"),
        ]),
    )
    .unwrap();
    let link = rollout(&home, g);
    std::os::unix::fs::symlink(&real, &link).unwrap();
    let index = lines(&[json!({"id": g, "thread_name": "Named g"})]);
    fs::write(format!("{home}/.codex/session_index.jsonl"), index).unwrap();
    with_home(Path::new(&home), || {
        assert_eq!(codex_meta(&link)["id"], json!(g));
        fs::remove_file(&real).unwrap();
        assert_eq!(
            listed(&codex_convs(&none()).unwrap()),
            vec![(a.into(), "ask a".into())]
        );
    });
}
