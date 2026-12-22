//! A message is read to its end. The Python kept the first 4,000 characters of each message's words
//! (`t.strip()[:4000]`, in `line_items`), and the port with it: a longer answer of an agent's, or a longer message of
//! the person's, was shown on the session's page, kept in the record and handed over without its end, and nothing
//! said that there was more. Put right after 0.48.0: the words are kept whole (a line too long to be read at all,
//! `LONGEST`, is still left out, as before). Made-up files in temporary folders only.

use std::fs;

use serde_json::{Value, json};
use sturnus_transcripts::*;

fn lines(rows: &[Value]) -> String {
    rows.iter().map(|l| dumps(l) + "\n").collect()
}

/// Each item that is someone's (not a tool's), in order, as (who, how many characters, its last 24).
fn words(items: &[Obj]) -> Vec<(String, usize, String)> {
    items
        .iter()
        .filter(|i| i["who"] != "tool")
        .map(|i| said(i["who"].as_str().unwrap(), i["text"].as_str().unwrap()))
        .collect()
}

fn said(who: &str, t: &str) -> (String, usize, String) {
    let n = t.chars().count();
    (
        who.to_owned(),
        n,
        t.chars().skip(n.saturating_sub(24)).collect(),
    )
}

/// Longer than 4,000 characters (6,000 and more), ending with END so that its end can be told.
fn long(piece: &str, end: &str) -> String {
    let mut t = String::new();
    while t.chars().count() < 6000 {
        t += piece;
    }
    t + end
}

#[test]
fn a_long_message_is_read_to_its_end() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = fs::canonicalize(tmp.path()).unwrap();
    let at = "2026-12-10T10:00:00.000Z";
    let ask = long(
        "Please read the whole plan, step by step. ",
        "THE END OF THE ASK",
    );
    let report = long("这一步做完了，测试也跑过了。", "报告到这里结束");
    let queued = long(
        "one more thing while you work. ",
        "THE END OF THE QUEUED WORDS",
    );
    let pasted = long("pasted words ", "THE END OF THE PASTE");

    // Claude Code: the person's words, words sent while it worked, what was pasted, and the agent's report
    let claude = dir.join("claude.jsonl");
    fs::write(
        &claude,
        lines(&[
            json!({"type": "user", "timestamp": at, "message": {"role": "user", "content": ask}}),
            json!({"type": "attachment", "timestamp": at, "attachment": {"type": "queued_command", "commandMode": "prompt", "prompt": queued}}),
            json!({"type": "user", "timestamp": at, "message": {"role": "user", "content": format!("<pasted_content>{pasted}</pasted_content>")}}),
            json!({"type": "assistant", "timestamp": at, "message": {"role": "assistant", "content": [{"type": "text", "text": report}]}}),
        ]),
    )
    .unwrap();
    let want = vec![
        said("user", &ask),
        said("user", &queued),
        said("user", &pasted),
        said("assistant", &report),
    ];
    let path = claude.to_str().unwrap();
    // (as the page reads a session that is not kept, and as the record copies one that is)
    assert_eq!(words(&transcript_items(path, 120)), want);
    assert_eq!(
        words(&said_of(&fs::read(&claude).unwrap(), path, 0, None)),
        want
    );
    // (and what the agent said last, for its card, is still its head)
    assert_eq!(
        last_said(Some(path), &json!(1)).map(|s| s.chars().count()),
        Some(1500)
    );

    // Codex: the person's words and the agent's answer
    let codex = dir.join("rollout.jsonl");
    fs::write(
        &codex,
        lines(&[
            json!({"type": "response_item", "timestamp": at, "payload": {"type": "message", "role": "user", "content": [{"type": "input_text", "text": ask}]}}),
            json!({"type": "response_item", "timestamp": at, "payload": {"type": "message", "role": "assistant", "content": [{"type": "output_text", "text": report}]}}),
        ]),
    )
    .unwrap();
    let path = codex.to_str().unwrap();
    assert_eq!(
        words(&transcript_items(path, 120)),
        vec![said("user", &ask), said("assistant", &report)]
    );

    // another agent's lines in that shape ({role, content})
    let other = dir.join("other.jsonl");
    fs::write(
        &other,
        lines(&[json!({"role": "assistant", "content": report, "timestamp": at})]),
    )
    .unwrap();
    assert_eq!(
        words(&transcript_items(other.to_str().unwrap(), 120)),
        vec![said("assistant", &report)]
    );

    // the person's words as the record keeps them, and as what Sturnus sends is written down by
    assert_eq!(kept_words(&format!("  {ask}\n")), ask);
}

/// A conversation's first request names it, however long it is: the Python looked for it within 400 characters, found
/// none in a longer one, and the conversation was not listed. Put right after 0.54.0.
#[test]
fn the_first_request_is_found_however_long_it_is() {
    let tmp = tempfile::tempdir().unwrap();
    let f = tmp.path().join("c.jsonl");
    let path = f.to_str().unwrap();
    for (n, end) in [(10, ""), (500, ""), (5000, " and then stop")] {
        let ask = "word ".repeat(n) + end;
        let row = json!({"type": "user", "message": {"role": "user", "content": ask}});
        fs::write(&f, lines(&[row])).unwrap();
        let want: String = ask.trim().chars().take(60).collect();
        assert_eq!(first_ask(path), want, "{n} words");
    }
}

/// Claude Code writes what a command answered in a line of its own. Where words follow it in the same message the
/// person pasted it: the message is theirs, all of it, and is called after their words.
#[test]
fn words_under_pasted_command_output_are_the_persons() {
    let out = "<local-command-stdout>Set model to Opus</local-command-stdout>";
    let err = "<local-command-stderr>no such folder</local-command-stderr>";
    let tmp = tempfile::tempdir().unwrap();
    let f = tmp.path().join("c.jsonl");
    let path = f.to_str().unwrap();
    let read = |text: &str| {
        let row = json!({"type": "user", "message": {"role": "user", "content": text}});
        fs::write(&f, lines(&[row])).unwrap();
        (words(&transcript_items(path, 120)), first_ask(path))
    };
    for pasted in [
        format!("{out}\nWhy did it change?"),
        format!("{out}\n{err}\n\nWhy did it change?"),
    ] {
        assert_eq!(
            read(&pasted),
            (vec![said("user", &pasted)], "Why did it change?".to_owned())
        );
    }
    // (its own: the output alone, both kinds of it, or with another of its marks after it)
    for own in [
        out.to_owned(),
        format!("{out}\n{err}\n"),
        format!("{out}\n<system-reminder>be brief</system-reminder>"),
    ] {
        assert_eq!(read(&own), (vec![], String::new()), "{own}");
    }
}
