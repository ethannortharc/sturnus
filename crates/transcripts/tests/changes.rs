//! What a step changed stands beside it in the record's items (`said_of`), read of the whole of what its tool was given:
//! the step's own words are cut long before the end of many a command.

use serde_json::{Value, json};
use sturnus_transcripts::{KEPT, Obj, dumps, made_in, said_of, transcript_items};

const AT: &str = "2026-10-01T10:00:00Z";

fn read(lines: &[Value]) -> Vec<Obj> {
    let data: String = lines.iter().map(|l| dumps(l) + "\n").collect();
    said_of(data.as_bytes(), "/t/c.jsonl", 0, None)
}

/// Each step's words, and what it changed (none: nothing is said of it).
fn steps(items: &[Obj]) -> Vec<(String, Option<Vec<String>>)> {
    let made = |i: &Obj| Some(serde_json::from_value(i.get("made")?.clone()).unwrap());
    let tools = items.iter().filter(|i| i["who"] == "tool");
    let of = |i: &Obj| (i["text"].as_str().unwrap().to_owned(), made(i));
    tools.map(of).collect()
}

#[test]
fn claude_code_s_steps_beyond_the_words_that_are_kept() {
    let long = format!(
        "git -C ../app tag -a v2.0 -m '{}' && git -C ../app push --tags",
        "what is new in it ".repeat(12)
    );
    let bash = |c: &str| json!({"type": "tool_use", "name": "Bash", "input": {"command": c}});
    let line = |parts: Value| json!({"type": "assistant", "timestamp": AT, "cwd": "/w/pad", "message": {"role": "assistant", "content": parts}});
    let items = read(&[
        json!({"type": "user", "timestamp": AT, "cwd": "/w/pad", "message": {"role": "user", "content": "git push"}}),
        line(
            json!([{"type": "text", "text": "I will git push."}, bash(&long), bash("ls ../app"), bash("git push")]),
        ),
        json!({"type": "user", "timestamp": AT, "cwd": "/w/pad", "message": {"role": "user", "content": "<task-notification><summary>git push</summary></task-notification>"}}),
        line(
            json!([{"type": "tool_use", "name": "Edit", "input": {"file_path": "/w/lib/My notes.md", "new_string": "x"}}]),
        ),
    ]);
    let got = steps(&items);
    let words: Vec<&str> = got.iter().map(|s| &*s.0).collect();
    let kept: String = long.chars().take(KEPT.0).collect();
    assert_eq!(words[0], format!("Bash({kept})"));
    assert_eq!(words[1..3], ["Bash(ls ../app)", "Bash(git push)"]);
    assert_eq!(words[4], "Edit(/w/lib/My notes.md)");
    let some = |l: &[&str]| Some(l.iter().map(|p| p.to_string()).collect::<Vec<_>>());
    let made: Vec<_> = got.iter().map(|s| s.1.clone()).collect();
    assert_eq!(
        made,
        [
            some(&["/w/app"]),
            some(&[]),
            some(&["/w/pad"]),
            // (a notice is no step of the agent's)
            some(&[]),
            some(&["/w/lib/My notes.md"]),
        ]
    );
    // (of the words that are kept alone it cannot be told)
    assert!(made_in(words[0]).is_empty());
    // (what was said has no such thing beside it)
    let said = items.iter().filter(|i| i["who"] != "tool");
    assert!(said.clone().count() == 2 && said.clone().all(|i| !i.contains_key("made")));
}

#[test]
fn codex_s_steps_beyond_the_words_that_are_kept() {
    let call = |name: &str, input: String| json!({"type": "response_item", "timestamp": AT, "payload": {"type": "custom_tool_call", "name": name, "input": input}});
    let cmd = format!("git add -A && git commit -m \"{}\"", "a word ".repeat(30));
    let given = json!({"cmd": cmd, "workdir": "../app"});
    let run = format!("const r = await tools.exec_command({given}); text(r.output);");
    let patch = "*** Begin Patch\n*** Update File: ../lib/a.txt\n@@\n-a\n+b\n*** End Patch";
    let items = read(&[
        call("exec", run),
        call("apply_patch", patch.into()),
        json!({"type": "response_item", "timestamp": AT, "payload": {"type": "function_call", "name": "exec_command", "arguments": json!({"cmd": "cat a.txt"}).to_string()}}),
    ]);
    let got = steps(&items);
    let made: Vec<_> = got.iter().map(|s| s.1.clone().unwrap()).collect();
    assert_eq!(
        made,
        [
            vec!["../app".to_string()],
            vec!["../lib/a.txt".into()],
            vec![]
        ]
    );
    // (where the folder is said behind the words that are kept, they tell the wrong one)
    assert_eq!(made_in(&got[0].0), ["."]);
}

/// The page's own reading of a file that is not kept says nothing of it: nobody there asks.
#[test]
fn what_is_read_for_the_page_says_nothing_of_it() {
    let dir = tempfile::tempdir().unwrap();
    let f = dir.path().join("c.jsonl");
    let line = json!({"type": "assistant", "timestamp": AT, "message": {"role": "assistant", "content": [{"type": "tool_use", "name": "Bash", "input": {"command": "git push"}}]}});
    std::fs::write(&f, dumps(&line) + "\n").unwrap();
    let items = transcript_items(f.to_str().unwrap(), 10);
    assert_eq!(steps(&items), [("Bash(git push)".to_string(), None)]);
}
