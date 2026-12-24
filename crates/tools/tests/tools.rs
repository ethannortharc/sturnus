//! What the tools of a machine are, by files of the test's own; who used them, by steps in a record of the test's own
//! and conversation files of both agents; and what is shown of it.

use std::path::Path;
use std::sync::Arc;

use serde_json::{Value, json};
use sturnus_store::Book;
use sturnus_tools::ends::{self, Asked, End};
use sturnus_tools::list::{self, Kind, Places, Tool};
use sturnus_tools::uses::Known;
use sturnus_tools::{DAYS, Tools};

fn put(p: &Path, text: &str) {
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

fn link(to: &Path, at: &Path) {
    std::fs::create_dir_all(at.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(to, at).unwrap();
}

fn age(p: &Path, seconds: u64) {
    let t = std::time::SystemTime::now() - std::time::Duration::from_secs(seconds);
    std::fs::File::open(p).unwrap().set_modified(t).unwrap();
}

fn places(home: &Path) -> Places {
    Places {
        home: home.to_path_buf(),
        claude: home.join(".claude"),
        notes: home.join(".claude.json"),
        codex: home.join(".codex"),
        agents: home.join(".agents"),
    }
}

/// A home with every way a tool can come to lie in it.
fn home(h: &Path) -> Vec<Tool> {
    let skill = |p: std::path::PathBuf, text: &str| {
        put(
            &p.join("SKILL.md"),
            &format!("---\ndescription: {text}\n---\nIts words.\n"),
        );
    };
    // (the person's own: a link that leads out of the agents' folders, with a folder of scripts beside)
    let own = h.join("mine/skills/ship");
    put(
        &own.join("SKILL.md"),
        "---\nname: ship\ndescription: Ships an app.\nmetadata:\n  keys: |\n    Upload key | at: ~/keys | can: all\n  acts: |\n    Uploads | ask: every time\n---\n# Ship\n",
    );
    for f in ["ship.py", "_part.py", "test_ship.py", "notes.txt"] {
        put(&own.join(f), "x");
    }
    link(&own, &h.join(".claude/skills/ship"));
    link(&own, &h.join(".codex/skills/ship"));
    put(
        &h.join("mine/scripts/spend.py"),
        "#!/usr/bin/env python3\n\"\"\"What was spent.\"\"\"\n",
    );
    put(&h.join("mine/scripts/setup.sh"), "#!/bin/sh\nset -eu\n");
    // (another folder of the person's own, with a script of the same name)
    skill(h.join("more/skills/plain"), "Of another folder.");
    link(
        &h.join("more/skills/plain"),
        &h.join(".claude/skills/plain"),
    );
    put(
        &h.join("more/scripts/spend.py"),
        "\"\"\"Another spend.\"\"\"\n",
    );
    // (one written here by hand, long ago)
    skill(h.join(".claude/skills/hand"), "Written by hand.");
    age(&h.join(".claude/skills/hand/SKILL.md"), 900_000);
    // (installed by a tool that keeps a list; three that came at once; one of the account's)
    skill(h.join(".agents/skills/listed"), "Installed.");
    link(
        &h.join(".agents/skills/listed"),
        &h.join(".claude/skills/listed"),
    );
    put(
        &h.join(".agents/.skill-lock.json"),
        r#"{"skills": {"listed": {"source": "some/where"}}}"#,
    );
    for n in ["one", "two", "three"] {
        skill(h.join(".claude/skills").join(n), "Came with others.");
    }
    skill(
        h.join(".claude/skills/synced/abc/pages"),
        "Of the account's.",
    );
    // (a plugin with a command and a skill of its own, switched off)
    let p = h.join(".claude/plugins/cache/shop/browser/1.0");
    put(
        &p.join(".claude-plugin/plugin.json"),
        r#"{"name": "browser", "description": "Drives a browser."}"#,
    );
    put(
        &p.join("commands/open.md"),
        "---\ndescription: Opens a page.\n---\n",
    );
    skill(p.join("skills/look"), "Looks at a page.");
    put(&p.join(".mcp.json"), "{}");
    put(
        &h.join(".claude/plugins/installed_plugins.json"),
        &json!({"plugins": {"browser@shop": [{"installPath": p, "version": "1.0"}]}}).to_string(),
    );
    put(
        &h.join(".claude/settings.json"),
        r#"{"enabledPlugins": {"browser@shop": false}}"#,
    );
    put(
        &h.join(".claude.json"),
        r#"{"skillUsage": {"ship": {"usageCount": 4, "lastUsedAt": 5000000}, "browser:look": {"usageCount": 2, "lastUsedAt": 9000000}},
            "pluginUsage": {"browser@shop": {"usageCount": 66000, "lastUsedAt": 1}}}"#,
    );
    list::tools(&places(h))
}

fn of<'a>(tools: &'a [Tool], id: &str) -> &'a Tool {
    tools
        .iter()
        .find(|t| t.id() == id)
        .unwrap_or_else(|| panic!("{id}"))
}

#[test]
fn a_tool_is_the_person_s_own_or_was_installed() {
    let tmp = tempfile::tempdir().unwrap();
    let h = std::fs::canonicalize(tmp.path()).unwrap();
    let tools = home(&h);
    let own = tools.iter().filter(|t| t.own).map(|t| &*t.name);
    assert_eq!(
        own.collect::<Vec<_>>(),
        ["hand", "plain", "ship", "spend.py@more", "spend.py@mine"]
    );
    let mut not: Vec<String> = tools.iter().filter(|t| !t.own).map(Tool::id).collect();
    not.sort();
    assert_eq!(
        not,
        [
            "plugin:browser@shop",
            "skill:listed",
            "skill:one",
            "skill:pages",
            "skill:three",
            "skill:two"
        ]
    );
    let t = of(&tools, "skill:ship");
    assert_eq!(t.agents(), ["claude", "codex"]);
    assert_eq!(t.files, ["ship.py"], "its programs, not their parts");
    assert_eq!(
        (&*t.keys[0].name, &*t.keys[0].at, &*t.keys[0].can),
        ("Upload key", "~/keys", "all")
    );
    assert_eq!(
        (&*t.acts[0].what, &*t.acts[0].ask),
        ("Uploads", "every time")
    );
    assert_eq!(t.count, Some((4, 5000.0)));
    assert!(
        t.places
            .iter()
            .all(|p| p.leads.ends_with("mine/skills/ship"))
    );
    assert_eq!(of(&tools, "skill:listed").from, "some/where");
    let p = of(&tools, "plugin:browser@shop");
    assert!(p.off && p.mcp);
    assert_eq!(p.inside.len(), 2);
    // (what its hooks ran is no use of it: only what was called by name is counted)
    assert_eq!(p.count, Some((2, 9000.0)));
}

#[test]
fn a_script_is_told_by_where_it_lies() {
    let tmp = tempfile::tempdir().unwrap();
    let h = std::fs::canonicalize(tmp.path()).unwrap();
    // (two folders of the same name, each with a skill that is linked and a script beside it)
    for (at, skill, says) in [("work", "a", "One."), ("backup", "b", "Another.")] {
        let repo = h.join(at).join("repo");
        put(
            &repo.join("skills").join(skill).join("SKILL.md"),
            "---\ndescription: x\n---\n",
        );
        link(
            &repo.join("skills").join(skill),
            &h.join(".claude/skills").join(skill),
        );
        put(
            &repo.join("scripts/spend.py"),
            &format!("\"\"\"{says}\"\"\"\n"),
        );
    }
    let scripts = || -> Vec<(String, String, String)> {
        list::tools(&places(&h))
            .iter()
            .filter(|t| t.kind == Kind::Script)
            .map(|t| (t.id(), t.name.clone(), t.text.clone()))
            .collect()
    };
    let both = scripts();
    let shown: Vec<_> = both.iter().map(|(_, n, t)| (&**n, &**t)).collect();
    assert_eq!(
        shown,
        [
            ("spend.py@work/repo", "One."),
            ("spend.py@backup/repo", "Another.")
        ]
    );
    assert_ne!(both[0].0, both[1].0);
    // (with one of them away, the other is who it was, and none takes its place)
    for (gone, left) in [("a", &both[1]), ("b", &both[0])] {
        let at = h.join(".claude/skills").join(gone);
        let aside = h.join("aside");
        std::fs::rename(&at, &aside).unwrap();
        let one = scripts();
        assert_eq!((one.len(), &one[0].0, &one[0].2), (1, &left.0, &left.2));
        assert_eq!(one[0].1, "spend.py");
        std::fs::rename(&aside, &at).unwrap();
    }
}

#[test]
fn a_great_many_skills_are_not_all_read() {
    let tmp = tempfile::tempdir().unwrap();
    let h = std::fs::canonicalize(tmp.path()).unwrap();
    let doc = "---\ndescription: x\n---\n";
    let synced = |n: usize, text: &str| {
        let folder = h.join(format!(".claude/skills/synced/account{}/s{n}", n / 400));
        put(&folder.join("SKILL.md"), text);
    };
    for n in 0..1600 {
        synced(n, doc);
    }
    // (the person's own are there, though their names come last, and those of the other agent's folders too)
    let own = [
        ("zz", ".claude/skills/zz"),
        ("zy", ".codex/skills/zy"),
        ("zx", ".agents/skills/zx"),
    ];
    for (_, at) in own {
        put(&h.join(at).join("SKILL.md"), doc);
        age(&h.join(at).join("SKILL.md"), 900_000);
    }
    let tools = list::tools(&places(&h));
    assert_eq!(tools.len(), 1500);
    for (name, _) in own {
        let t = of(&tools, &format!("skill:{name}"));
        assert!(t.own && t.text == "x" && !t.unread, "{t:?}");
    }
    assert!(!of(&tools, "skill:s1").own);
    // (nor all of what they say, where that is much: which were not read is known, and one that is opened is read)
    let long = format!("---\ndescription: x\n---\n{}", "word ".repeat(14_000));
    for n in 0..500 {
        synced(n, &long);
    }
    let t = Tools::new(
        Arc::new(Book::new(Some(&h.join("sessions.db"))).unwrap()),
        Arc::new(|| DAY0),
        places(&h),
    );
    let view = t.view().unwrap();
    let rows = view["tools"].as_array().unwrap();
    let unread = |r: &&Value| r["unread"] == true;
    let not = rows.iter().filter(unread).count();
    assert!((1000..1300).contains(&not), "{not}");
    for r in rows {
        assert_eq!(r["text"], if r["unread"] == true { "" } else { "x" }, "{r}");
    }
    assert!(
        rows.iter()
            .filter(|r| r["own"] == true)
            .all(|r| !unread(&r))
    );
    let one = rows.iter().find(unread).unwrap()["id"].as_str().unwrap();
    let one = t.one(one).unwrap().unwrap();
    assert_eq!(
        (&one["tool"]["unread"], &one["tool"]["text"]),
        (&json!(false), &json!("x"))
    );
    // (nor one that may not be read)
    let shut = h.join(".codex/skills/zy/SKILL.md");
    std::fs::set_permissions(&shut, std::os::unix::fs::PermissionsExt::from_mode(0o000)).unwrap();
    if std::fs::File::open(&shut).is_err() {
        assert!(of(&list::tools(&places(&h)), "skill:zy").unread);
    }
}

#[test]
fn what_was_written_within_two_minutes_came_together() {
    let tmp = tempfile::tempdir().unwrap();
    let h = std::fs::canonicalize(tmp.path()).unwrap();
    let began = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000);
    let own = |after: [f64; 3]| -> Vec<bool> {
        let names = ["one", "two", "three"];
        for (name, s) in names.iter().zip(after) {
            let doc = h.join(".claude/skills").join(name).join("SKILL.md");
            put(&doc, "---\ndescription: x\n---\n");
            let at = began + std::time::Duration::from_secs_f64(s);
            std::fs::File::open(&doc).unwrap().set_modified(at).unwrap();
        }
        let tools = list::tools(&places(&h));
        names
            .map(|n| of(&tools, &format!("skill:{n}")).own)
            .to_vec()
    };
    assert_eq!(own([0.0, 60.0, 120.0]), [false; 3], "both ends of it");
    assert_eq!(own([0.0, 0.0, 120.0]), [false; 3]);
    assert_eq!(own([0.0, 60.0, 121.0]), [true, false, true]);
    assert_eq!(own([0.0, 200.0, 400.0]), [true; 3]);
}

#[test]
fn a_step_is_told_by_what_it_ran() {
    let tmp = tempfile::tempdir().unwrap();
    let h = std::fs::canonicalize(tmp.path()).unwrap();
    let tools = home(&h);
    let home = h.to_str().unwrap();
    let known = Known::of(&tools, home);
    // (what is looked for is always worth the closer look)
    let used = |step: &str| -> Vec<(String, String)> {
        let all = known.used(step);
        assert!(all.is_empty() || known.may(step), "{step}");
        all.into_iter()
            .map(|(i, w)| (tools[i].name.clone(), w.join("+")))
            .collect()
    };
    let one = |name: &str, what: &str| vec![(name.to_string(), what.to_string())];
    let ship = || one("ship", "ship.py");
    assert_eq!(used("Skill(ship)"), one("ship", ""));
    assert_eq!(used("Skill(browser:look)"), one("browser@shop", "look"));
    assert_eq!(used("Skill(anthropic-skills:pages)"), one("pages", ""));
    assert_eq!(
        used("mcp__plugin_browser_main__open_page({\"url\": \"x\"})"),
        one("browser@shop", "open_page")
    );
    for run in [
        "Bash(python3 ~/.claude/skills/ship/ship.py up)",
        "Bash(cd /x && \"$HOME/.claude/skills/ship/ship.py\" up)",
        "Bash(S=~/.claude/skills/ship/ship.py; python3 $S up)",
        "Bash(S=~/.claude/skills/ship; python3 $S/ship.py up; cat $S/SKILL.md)",
        "Bash(cd ~/.claude/skills/ship && ./ship.py up)",
        "Bash(python3 ~/mine/skills/ship/ship.py up)",
        "Bash(python3 \"$HOME/.claude/skills/ship/\\\nship.py\" up)",
        "Bash(command -v python3 >/dev/null || exit 1; ~/.claude/skills/ship/ship.py up)",
        "exec_command({\"cmd\": \"python3 ~/.codex/skills/ship/ship.py up\"})",
        "exec_command({\"cmd\": \"~/.codex/skills/ship/ship.py up\"})",
        "exec(text(await tools.exec_command({cmd:`python3 ~/.codex/skills/ship/ship.py up`,workdir:\"/w\"})))",
        "shell({\"command\":[\"bash\",\"-lc\",\"python3 ~/.codex/skills/ship/ship.py\"]})",
        "shell({\"command\":[\"python3\",\"/dev/null/../H/.codex/skills/ship/ship.py\",\"up\"]})",
    ] {
        let run = &run.replace("/dev/null/../H", home);
        assert_eq!(used(run), ship(), "{run}");
    }
    assert_eq!(
        used(&format!(
            "exec_command({{\"cmd\":\"python3 ship.py\",\"workdir\":\"{home}/.codex/skills/ship\"}})"
        )),
        ship()
    );
    // (a line the record has only the beginning of)
    let begins = format!(
        "{{\"cmd\": \"~/.codex/skills/ship/ship.py up && {}",
        "x".repeat(160)
    );
    let begins: String = begins.chars().take(160).collect();
    assert_eq!(used(&format!("exec_command({begins})")), ship());
    // (named for later in such a line)
    let begins = format!("S=~/.claude/skills/ship/ship.py; O=/{}", "x".repeat(120));
    let begins: String = begins.chars().take(120).collect();
    assert_eq!(used(&format!("Bash({begins})")), ship());
    let begins = format!(
        "S=~/.claude/skills/ship; O={}; python3 $S/shi",
        "x".repeat(120)
    );
    let begins = begins.replace(&"x".repeat(120), &"x".repeat(120 - (begins.len() - 120)));
    assert_eq!(begins.len(), 120);
    assert_eq!(used(&format!("Bash({begins})")), ship());
    assert_eq!(
        used("Bash(S=~/.claude/skills/ship; python3 $S/shi)"),
        vec![]
    );
    let begins = format!("S=~/.claude/skills/ship; O={}", "x".repeat(120));
    let begins: String = begins.chars().take(120).collect();
    assert_eq!(used(&format!("Bash({begins})")), one("ship", ""));
    // (each script by where it lies)
    let spend = |id: &str| one(id, "spend.py");
    assert_eq!(
        used("Bash(python3 ~/more/scripts/spend.py)"),
        spend("spend.py@more")
    );
    assert_eq!(
        used("Bash(cd ~/mine; python3 scripts/spend.py)"),
        spend("spend.py@mine")
    );
    for read in ["sed -n 1,99p", "cat <"] {
        assert_eq!(
            used(&format!(
                "exec_command({{\"cmd\": \"{read} ~/.codex/skills/ship/SKILL.md\"}})"
            )),
            one("ship", "read")
        );
    }
    // (one step is one use, whatever of the tool it used)
    assert_eq!(
        used(
            "exec_command({\"cmd\": \"cat ~/.codex/skills/ship/SKILL.md && python3 ~/.codex/skills/ship/ship.py\"})"
        ),
        one("ship", "read+ship.py")
    );
    // (a file that is looked at, or worked on, is no use of the tool; nor is one named in what is written, nor one of
    // the same name that lies elsewhere)
    for none in [
        "Bash(cat ~/.claude/skills/ship/ship.py)",
        "Bash(cat ~/.claude/skills/ship/SKILL.md)",
        "Bash(python3 ~/mine/skills/ship/test_ship.py)",
        "Read(/h/.claude/skills/ship/SKILL.md)",
        "Bash(python3 ~/.claude/skills/other/scripts/spend.py)",
        "Bash(python3 /work/other/scripts/spend.py)",
        "Bash(python3 scripts/spend.py)",
        "Bash(python3 /work/other/.claude/skills/ship/ship.py)",
        "Bash(echo 'python3 ~/.claude/skills/ship/ship.py')",
        "Bash(S=~/.claude/skills/ship/ship.py)",
        "exec_command({\"cmd\": \"echo ~/.codex/skills/ship/SKILL.md\"})",
        "exec(await tools.apply_patch(`*** Begin Patch\n+python3 ~/.codex/skills/ship/ship.py`))",
        "exec(text(\"/dev/null/../H/.codex/skills/ship/ship.py\"))",
        "shell({\"command\":[\"echo\",\"/dev/null/../H/.codex/skills/ship/ship.py\"]})",
        "Bash((cd ~/.claude/skills/ship && pwd); python3 ship.py)",
        "Bash(command -v ~/.claude/skills/ship/ship.py)",
        "Bash(bash -n ~/.claude/skills/ship/check.sh)",
        "Bash(node --check ~/.claude/skills/ship/check.js)",
        "Bash(test -f ship.py || python3 ~/.claude/skills/ship/ship.py)",
        "Skill()",
        "Skill(nobody)",
        "mcp__plugin_browsers_x__y()",
        "a line without a call",
    ] {
        assert_eq!(
            used(&none.replace("/dev/null/../H", home)),
            vec![],
            "{none}"
        );
    }
}

#[test]
fn a_tool_is_known_by_every_place_it_lies_at() {
    let tmp = tempfile::tempdir().unwrap();
    let h = std::fs::canonicalize(tmp.path()).unwrap();
    // (a skill whose own folder says nothing of skills)
    put(&h.join("bin/ship/SKILL.md"), "---\ndescription: x\n---\n");
    put(&h.join("bin/ship/ship.py"), "");
    link(&h.join("bin/ship"), &h.join(".claude/skills/ship"));
    let tools = list::tools(&places(&h));
    let known = Known::of(&tools, h.to_str().unwrap());
    let step = "Bash(python3 ~/bin/ship/ship.py)";
    assert!(known.may(step));
    assert_eq!(known.used(step).len(), 1);
    assert!(!known.may("Bash(ls -l)"));
}

#[test]
fn a_tool_failed_where_the_end_of_the_line_says_so() {
    let tmp = tempfile::tempdir().unwrap();
    let h = std::fs::canonicalize(tmp.path()).unwrap();
    let tools = home(&h);
    let known = Known::of(&tools, h.to_str().unwrap());
    let i = tools.iter().position(|t| t.name == "ship").unwrap();
    let ship = "~/.claude/skills/ship/ship.py";
    for (line, bad, well) in [
        (format!("{ship} up"), Some(true), Some(false)),
        (format!("{ship} up | tail -5"), None, None),
        (format!("{ship} up; ls"), None, None),
        (format!("ls && {ship} up"), None, Some(false)),
        (format!("{ship} up && ls"), None, Some(false)),
        ("ls".to_string(), None, None),
    ] {
        assert_eq!(known.failed(i, "Bash", &line, true), bad, "{line}");
        assert_eq!(known.failed(i, "Bash", &line, false), well, "{line}");
    }
    let reads = r#"{"cmd":"cat ~/.codex/skills/ship/SKILL.md"}"#;
    assert_eq!(known.failed(i, "exec_command", reads, true), None);
    // (what a script ran is the script's end only where that is all it can have run)
    let run = |c: &str| format!("await tools.exec_command({{cmd:\"{c}\"}})");
    let (up, other) = (run(&format!("{ship} up")), run("false"));
    for (script, bad, well) in [
        (format!("text({up})"), Some(true), Some(false)),
        (format!("{up}; text({other})"), None, None),
        (format!("text({up}); if (x) text({other})"), None, None),
        (
            format!("text({up}); text(await tools.write_stdin({{session_id: 1}}))"),
            None,
            None,
        ),
    ] {
        assert_eq!(known.failed(i, "exec", &script, true), bad, "{script}");
        assert_eq!(known.failed(i, "exec", &script, false), well, "{script}");
    }
    // (that its instructions were loaded says nothing of the work done by them)
    assert_eq!(known.failed(i, "Skill", "ship", true), Some(true));
    assert_eq!(known.failed(i, "Skill", "ship", false), None);
    assert_eq!(known.failed(i, "Skill", "hand", true), None);
}

fn iso(at: i64) -> String {
    format!(
        "2026-01-01T{:02}:{:02}:{:02}.250Z",
        at / 3600,
        at / 60 % 60,
        at % 60
    )
}

const DAY0: f64 = 1_767_225_600.0; // 2026-01-01T00:00:00Z

#[test]
fn how_a_step_ended_is_read_from_the_conversation() {
    let tmp = tempfile::tempdir().unwrap();
    let h = std::fs::canonicalize(tmp.path()).unwrap();
    // (Claude Code's: nine megabytes of other lines around the steps, one of them quoting a time of its own)
    let mut text = String::new();
    let filler = "x".repeat(1500);
    for i in 0..6000i64 {
        text += &format!(
            "{}\n",
            json!({"type": "user", "message": {"content": format!("{filler} \"timestamp\":\"2020-01-01T00:00:00.000Z\"")}, "timestamp": iso(i)})
        );
        if i % 1000 == 500 {
            let (id, bad) = (format!("toolu_{i}"), i == 2500);
            text += &format!(
                "{}\n{}\n",
                json!({"type": "assistant", "message": {"content": [{"type": "tool_use", "id": id, "name": "Bash", "input": {"command": format!("run {}", i / 2000)}}]}, "timestamp": iso(i)}),
                json!({"type": "user", "message": {"content": [{"type": "tool_result", "tool_use_id": id, "content": "Exit code 1", "is_error": bad}]}, "timestamp": iso(i + 1)}),
            );
        }
    }
    let f = h.join("claude.jsonl");
    std::fs::write(&f, &text).unwrap();
    assert!(text.len() > 8 << 20);
    let f = f.to_str().unwrap();
    let look = |at: i64, step: &str, left: &mut u64| {
        let one = Asked {
            at: DAY0 + at as f64,
            step,
            nth: (0, 1),
        };
        ended(f, &[one], left)[0]
    };
    let ended = |at: i64, step: &str| look(at, step, &mut (64 << 20));
    for (at, step, want) in [
        (500, "Bash(run 0)", End::Well),
        (2500, "Bash(run 1)", End::Badly),
        (3500, "Bash(run 1)", End::Well),
        (5500, "Bash(run 2)", End::Well),
        (2500, "Bash(run 2)", End::Lost),
        (2600, "Bash(run 1)", End::Lost),
    ] {
        assert_eq!(ended(at, step), want, "{at} {step}");
    }
    // (nine megabytes, and little of them read; with less to read than it takes, nothing is said)
    let mut left = 64 << 20;
    assert_eq!(look(2500, "Bash(run 1)", &mut left), End::Badly);
    assert!((64 << 20) - left < 2 << 20, "{left}");
    assert_eq!(look(2500, "Bash(run 1)", &mut 100_000), End::Unread);
    // (several of one file at once, in any order, each its own answer)
    let asked = |list: &[(i64, &'static str)]| -> Vec<Asked<'static>> {
        list.iter()
            .map(|(at, step)| Asked {
                at: DAY0 + *at as f64,
                step,
                nth: (0, 1),
            })
            .collect()
    };
    let several = asked(&[
        (5500, "Bash(run 2)"),
        (2500, "Bash(run 1)"),
        (4000, "Bash(run 1)"),
        (500, "Bash(run 0)"),
    ]);
    assert_eq!(
        self::ended(f, &several, &mut (64 << 20)),
        [End::Well, End::Badly, End::Lost, End::Well]
    );
    // (Codex's: by the code the program ended with; none said, none told)
    let mut text = String::new();
    for (i, out) in [
        "Process exited with code 0\nOutput:\nExit code: 3",
        "Exit code: 2\nx",
        "running",
    ]
    .iter()
    .enumerate()
    {
        let (id, at) = (format!("call_{i}"), i as i64 * 10);
        text += &format!(
            "{}\n{}\n",
            json!({"timestamp": iso(at), "type": "response_item", "payload": {"type": "function_call", "name": "exec_command", "arguments": json!({"cmd": format!("go {i}")}).to_string(), "call_id": id}}),
            json!({"timestamp": iso(at + 1), "type": "response_item", "payload": {"type": "function_call_output", "call_id": id, "output": out}}),
        );
    }
    let f = h.join("codex.jsonl");
    std::fs::write(&f, &text).unwrap();
    for (i, want) in [End::Well, End::Badly, End::Silent].into_iter().enumerate() {
        let line: Value = serde_json::from_str(text.lines().nth(i * 2).unwrap()).unwrap();
        let step = sturnus_transcripts::line_items(&line)[0]["text"]
            .as_str()
            .unwrap()
            .to_string();
        let one = Asked {
            at: DAY0 + i as f64 * 10.0,
            step: &step,
            nth: (0, 1),
        };
        let got = ends::ends(f.to_str().unwrap(), &[one], &mut (64 << 20));
        assert_eq!(got[0].end, want, "{step}");
        assert_eq!(got[0].given, format!("{{\"cmd\":\"go {i}\"}}"));
    }
    let any = &asked(&[(1, "x")]);
    for none in ["", "/no/such/file", h.to_str().unwrap()] {
        assert_eq!(self::ended(none, any, &mut (64 << 20)), [End::Lost]);
    }
}

fn ended(f: &str, asked: &[Asked], left: &mut u64) -> Vec<End> {
    let all = ends::ends(f, asked, left);
    all.into_iter().map(|t| t.end).collect()
}

/// A step of Claude Code's and its end, as two lines.
fn call(id: &str, at: i64, command: &str, bad: bool) -> String {
    let end = if bad {
        json!({"content": "Exit code 1", "is_error": true})
    } else {
        json!({"content": "", "is_error": false})
    };
    begun(id, at, command) + &over(id, at, end, Value::Null)
}

fn begun(id: &str, at: i64, command: &str) -> String {
    format!(
        "{}\n",
        json!({"type": "assistant", "message": {"content": [{"type": "tool_use", "id": id, "name": "Bash", "input": {"command": command}}]}, "timestamp": iso(at)})
    )
}

fn over(id: &str, at: i64, mut end: Value, more: Value) -> String {
    end["type"] = json!("tool_result");
    end["tool_use_id"] = json!(id);
    format!(
        "{}\n",
        json!({"type": "user", "message": {"content": [end]}, "toolUseResult": more, "timestamp": iso(at)})
    )
}

#[test]
fn steps_alike_in_one_second_are_told_apart_by_their_order() {
    let tmp = tempfile::tempdir().unwrap();
    let f = tmp.path().join("c.jsonl");
    let look = |text: &str, of: usize| -> Vec<End> {
        std::fs::write(&f, text).unwrap();
        let asked: Vec<Asked> = (0..of)
            .rev()
            .map(|n| Asked {
                at: DAY0 + 9.0,
                step: "Bash(go)",
                nth: (n, of),
            })
            .collect();
        let mut got = ended(f.to_str().unwrap(), &asked, &mut (2 << 20));
        got.reverse();
        got
    };
    let (go1, go2) = (
        |bad| call("t2", 9, "go", bad),
        |bad| call("t3", 9, "go", bad),
    );
    let first = call("t1", 8, "go", true);
    let both = |a: bool, b: bool| first.clone() + &go1(a) + &go2(b);
    assert_eq!(look(&both(false, true), 2), [End::Well, End::Badly]);
    assert_eq!(look(&both(true, false), 2), [End::Badly, End::Well]);
    // (the file has fewer of them than the record: none is told by another's end)
    assert_eq!(look(&both(true, true), 3), [End::Lost; 3]);
    assert_eq!(look(&go1(true), 2), [End::Lost; 2]);
    // (an end so far behind its own call is none of the other's either)
    let long = format!(
        "{}\n",
        json!({"type": "note", "note": "n".repeat(7 << 20), "timestamp": iso(9)})
    );
    let bad = |id: &str| {
        over(
            id,
            9,
            json!({"content": "Exit code 1", "is_error": true}),
            Value::Null,
        )
    };
    let apart = begun("t2", 9, "go") + &long + &bad("t2");
    std::fs::write(&f, &apart).unwrap();
    let one = |nth| Asked {
        at: DAY0 + 9.0,
        step: "Bash(go)",
        nth,
    };
    let look_long = |asked: &[Asked]| ended(f.to_str().unwrap(), asked, &mut (32 << 20));
    assert_eq!(look_long(&[one((0, 1))]), [End::Lost]);
    std::fs::write(&f, apart + &go2(true)).unwrap();
    assert_eq!(
        look_long(&[one((0, 2)), one((1, 2))]),
        [End::Lost, End::Badly]
    );
    // (nor where the second stands too far behind to be found)
    let far = format!(
        "{}\n",
        json!({"type": "note", "note": "n".repeat(270 << 10), "timestamp": iso(18)})
    );
    assert_eq!(look(&(go1(true) + &far + &go2(false)), 2), [End::Lost; 2]);
}

#[test]
fn an_end_is_what_the_agent_s_program_says_it_is() {
    let tmp = tempfile::tempdir().unwrap();
    let f = tmp.path().join("c.jsonl");
    let look = |end: Value, more: Value| {
        std::fs::write(&f, begun("t1", 9, "go") + &over("t1", 10, end, more)).unwrap();
        let one = Asked {
            at: DAY0 + 9.0,
            step: "Bash(go)",
            nth: (0, 1),
        };
        ended(f.to_str().unwrap(), &[one], &mut (2 << 20))[0]
    };
    let (bad, well) = (
        |text: &str| json!({"content": text, "is_error": true}),
        |text: &str| json!({"content": text}),
    );
    for (end, more, want) in [
        (bad("Exit code 2\nx"), json!("x"), End::Badly),
        (
            json!({"content": [{"type": "text", "text": "Exit code 2"}], "is_error": true}),
            json!(null),
            End::Badly,
        ),
        (
            well("Exit code 2"),
            json!({"stdout": "Exit code 2", "interrupted": false}),
            End::Well,
        ),
        // (it was not allowed, or never begun; or it goes on by itself)
        (
            bad("Permission for this command was denied"),
            json!("x"),
            End::Silent,
        ),
        (
            bad("<tool_use_error>No such tool</tool_use_error>"),
            json!("x"),
            End::Silent,
        ),
        (
            well("Command running in background with ID: b1"),
            json!(null),
            End::Silent,
        ),
        (
            well("x"),
            json!({"stdout": "", "backgroundTaskId": "b1"}),
            End::Silent,
        ),
        (
            well("Command did not complete within 2m 0s and goes on"),
            json!(null),
            End::Silent,
        ),
        // (a part of it failed behind another, as the agent's program saw)
        (
            well("x"),
            json!({"stdout": "x", "hiddenRunFailure": "other"}),
            End::Silent,
        ),
        // (all of it was stopped after a while: whose fault that was is not known)
        (
            bad("Exit code 143\nCommand timed out after 2m 0s"),
            json!("x"),
            End::Silent,
        ),
        // (an error without a word is one)
        (bad(""), json!(null), End::Badly),
    ] {
        assert_eq!(look(end.clone(), more), want, "{end}");
    }
}

#[test]
fn what_a_look_reads_is_bounded_from_the_step_on() {
    let tmp = tempfile::tempdir().unwrap();
    let f = tmp.path().join("c.jsonl");
    let long = |at: i64, mib: usize| {
        format!(
            "{}\n",
            json!({"type": "user", "message": {"content": "p".repeat(mib << 20)}, "timestamp": iso(at)})
        )
    };
    let look = |text: &str, steps: &[String]| {
        std::fs::write(&f, text).unwrap();
        let asked: Vec<Asked> = steps
            .iter()
            .map(|step| Asked {
                at: DAY0 + 9.0,
                step,
                nth: (0, 1),
            })
            .collect();
        let mut left = 64 << 20;
        let got = ended(f.to_str().unwrap(), &asked, &mut left);
        (got, (64 << 20) - left)
    };
    // (five steps in one second, each ended at once, before a line of sixteen megabytes)
    let steps: Vec<String> = (0..5).map(|i| format!("Bash(go{i})")).collect();
    let text: String = (0..5)
        .map(|i| call(&format!("t{i}"), 9, &format!("go{i}"), i == 4))
        .collect();
    let (got, read) = look(&(text + &long(10, 16) + &long(20, 0)), &steps);
    assert_eq!(
        got,
        [End::Well, End::Well, End::Well, End::Well, End::Badly]
    );
    assert!(read < 18 << 20, "{read}");
    // (an end so far behind its step is not looked for)
    let one = &steps[..1];
    let far = begun("t0", 9, "go0") + &long(10, 12) + &over("t0", 11, json!({}), Value::Null);
    let (got, read) = look(&far, one);
    assert_eq!(got, [End::Lost]);
    assert!(read < 19 << 20, "{read}");
    let near = begun("t0", 9, "go0") + &long(10, 3) + &over("t0", 11, json!({}), Value::Null);
    assert_eq!(look(&near, one).0, [End::Well]);
    // (it goes on still)
    assert_eq!(look(&begun("t0", 9, "go0"), one).0, [End::Open]);
    assert_eq!(
        look(&(begun("t0", 9, "go0") + &long(10, 3)), one).0,
        [End::Open]
    );
}

#[test]
fn a_step_is_found_among_lines_out_of_their_order() {
    let tmp = tempfile::tempdir().unwrap();
    let f = tmp.path().join("c.jsonl");
    // (around each step: that a later call began, before it; and a file's state with the time the file had, after it)
    let mut text = String::new();
    for i in 0..300i64 {
        let at = i * 30;
        text += &format!(
            "{}\n",
            json!({"type": "call-started", "note": "n".repeat(20_000), "timestamp": iso(at + 9)})
        );
        text += &call(&format!("t{i}"), at, &format!("go {i}"), i % 7 == 0);
        text += &format!(
            "{}\n",
            json!({"type": "file-history-snapshot", "note": "n".repeat(20_000), "timestamp": iso((at - 600).max(0))})
        );
    }
    std::fs::write(&f, &text).unwrap();
    let steps: Vec<String> = (0..300).map(|i| format!("Bash(go {i})")).collect();
    for (i, step) in steps.iter().enumerate() {
        let one = Asked {
            at: DAY0 + i as f64 * 30.0,
            step,
            nth: (0, 1),
        };
        let want = if i % 7 == 0 { End::Badly } else { End::Well };
        let got = ended(f.to_str().unwrap(), &[one], &mut (64 << 20));
        assert_eq!(got, [want], "{i}");
    }
}

#[test]
fn long_lines_are_passed_over_without_reading_them_again_and_again() {
    let tmp = tempfile::tempdir().unwrap();
    let f = tmp.path().join("c.jsonl");
    // (twelve megabytes in one line right before the step, in the same second, and as much after it)
    let long = |at: i64| {
        format!(
            "{}\n",
            json!({"type": "user", "message": {"content": "p".repeat(12 << 20)}, "timestamp": iso(at)})
        )
    };
    let text = call("t0", 1, "first", false)
        + &long(20)
        + &call("t1", 20, "go", true)
        + &long(21)
        + &call("t2", 90, "last", false);
    std::fs::write(&f, &text).unwrap();
    let asked =
        [(1, "Bash(first)"), (20, "Bash(go)"), (90, "Bash(last)")].map(|(at, step)| Asked {
            at: DAY0 + at as f64,
            step,
            nth: (0, 1),
        });
    let (mut left, began) = (120 << 20, std::time::Instant::now());
    let got = ended(f.to_str().unwrap(), &asked, &mut left);
    assert_eq!(got, [End::Well, End::Badly, End::Well]);
    assert!((120 << 20) - left < 26 << 20, "each once: {left}");
    assert!(began.elapsed().as_secs() < 5, "{:?}", began.elapsed());
}

#[test]
fn what_is_asked_of_a_file_is_looked_for_in_one_way_through_it() {
    let tmp = tempfile::tempdir().unwrap();
    let f = tmp.path().join("c.jsonl");
    let long = |at: i64, bytes: usize| {
        format!(
            "{}\n",
            json!({"type": "user", "message": {"content": "p".repeat(bytes)}, "timestamp": iso(at)})
        )
    };
    let look = |asked: &[Asked], most: u64| {
        let mut left = most;
        let got = ended(f.to_str().unwrap(), asked, &mut left);
        (got, most - left)
    };
    // (so many pictures in one second, and five steps behind them)
    let steps: Vec<String> = (0..5).map(|i| format!("Bash(go{i})")).collect();
    let five: Vec<Asked> = steps
        .iter()
        .map(|step| Asked {
            at: DAY0 + 9.0,
            step,
            nth: (0, 1),
        })
        .collect();
    for pictures in [7, 12, 20] {
        let mut text: String = (0..pictures).map(|_| long(9, 1 << 20)).collect();
        for i in 0..5 {
            text += &call(&format!("t{i}"), 9, &format!("go{i}"), i % 2 == 0);
        }
        std::fs::write(&f, &text).unwrap();
        let (got, read) = look(&five, 32 << 20);
        let of = |i: usize| [End::Badly, End::Well][i % 2];
        assert_eq!(got, (0..5).map(of).collect::<Vec<_>>(), "{pictures}");
        // (what was read to find the place may be read once more)
        let size = text.len() as u64;
        assert!(read <= size + (7 << 20), "{pictures}: {read} of {size}");
    }
    // (steps whose ends stand among one another's, near and far: all at once as each alone)
    let mut n = 7u64;
    let mut roll = |of: u64| {
        n = n
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (n >> 33) % of
    };
    for round in 0..4 {
        let (mut text, mut at, mut open) = (String::new(), 0i64, Vec::<String>::new());
        let mut called: Vec<(i64, String)> = Vec::new();
        for i in 0..60 {
            at += roll(4) as i64;
            match roll(8) {
                0 => text += &long(at, 1 << (16 + roll(6))),
                1 => {
                    let older = json!({"type": "file-history-snapshot", "note": "n".repeat(3000), "timestamp": iso((at - 50).max(0))});
                    text += &format!("{older}\n");
                }
                2 | 3 if !open.is_empty() => {
                    let id = open.remove(roll(open.len() as u64) as usize);
                    let bad = roll(2) == 0;
                    text += &over(
                        &id,
                        at,
                        json!({"content": "Exit code 1", "is_error": bad}),
                        Value::Null,
                    );
                }
                _ => {
                    let command = format!("go{}", roll(3));
                    text += &begun(&format!("id{i}-"), at, &command);
                    called.push((at, format!("Bash({command})")));
                    open.push(format!("id{i}-"));
                }
            }
        }
        std::fs::write(&f, &text).unwrap();
        let asked: Vec<Asked> = called
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let alike = |l: &[(i64, String)]| l.iter().filter(|x| *x == c).count();
                Asked {
                    at: DAY0 + c.0 as f64,
                    step: &c.1,
                    nth: (alike(&called[..i]), alike(&called)),
                }
            })
            .collect();
        let (all, _) = look(&asked, 1 << 30);
        for (i, a) in asked.iter().enumerate() {
            // (alike ones are asked for together, always)
            let same: Vec<Asked> = asked
                .iter()
                .filter(|b| (b.at, b.step) == (a.at, a.step))
                .copied()
                .collect();
            let (one, _) = look(&same, 1 << 30);
            assert_eq!(one[a.nth.0], all[i], "{round}: {a:?}");
        }
        assert!(
            all.contains(&End::Badly) && all.contains(&End::Well),
            "{all:?}"
        );
    }
}

#[test]
fn how_uses_ended_is_told_once_it_is_known() {
    let tmp = tempfile::tempdir().unwrap();
    let h = std::fs::canonicalize(tmp.path()).unwrap();
    home(&h);
    let (claude, codex) = (h.join("claude.jsonl"), h.join("codex.jsonl"));
    let both = "cat ~/.codex/skills/ship/SKILL.md && python3 ~/.codex/skills/ship/ship.py";
    let up = "python3 ~/.claude/skills/ship/ship.py up";
    let given = json!({"cmd": both}).to_string();
    std::fs::write(&claude, begun("t1", 9, up)).unwrap();
    std::fs::write(
        &codex,
        [
            json!({"timestamp": iso(9), "type": "response_item", "payload": {"type": "function_call", "call_id": "c1", "name": "exec_command", "arguments": given}}),
            json!({"timestamp": iso(10), "type": "response_item", "payload": {"type": "function_call_output", "call_id": "c1", "output": "Process exited with code 1\nOutput:\n"}}),
        ]
        .map(|l| format!("{l}\n"))
        .concat(),
    )
    .unwrap();
    let book = Arc::new(Book::new(Some(&h.join("sessions.db"))).unwrap());
    book.tx(|c| {
        c.execute_batch(&format!(
            "INSERT INTO kept (id, title, made, at) VALUES ('s-1', 'First', 1, 1), ('s-2', 'Second', 1, 1);
             INSERT INTO segs (kept, n, kind, conv, path, began) VALUES ('s-1', 1, 'claude', 'a', '{}', 1), ('s-2', 1, 'codex', 'b', '{}', 1);",
            claude.display(),
            codex.display()
        ))?;
        for (kept, step) in [
            ("s-1", format!("Bash({up})")),
            ("s-2", format!("exec_command({given})")),
        ] {
            c.execute(
                "INSERT INTO said (kept, seg, n, who, text, at) VALUES (?1, 1, 1, 'tool', ?2, ?3)",
                (kept, step, DAY0 + 9.0),
            )?;
        }
        Ok(())
    })
    .unwrap();
    let clock = Arc::new(std::sync::Mutex::new(DAY0 + 20.0));
    let at = clock.clone();
    let t = Tools::new(book, Arc::new(move || *at.lock().unwrap()), places(&h));
    let who = |kept: &str| {
        let v = t.one("skill:ship").unwrap().unwrap();
        let all = v["tool"]["who"].as_array().unwrap();
        let w = all.iter().find(|w| w["kept"] == kept).unwrap();
        [&w["n"], &w["looked"], &w["bad"], &w["what"]].map(Value::clone)
    };
    // (it runs still)
    assert_eq!(
        who("s-1"),
        [json!(1), json!(0), json!(0), json!([["ship.py", 1]])]
    );
    let ends = over(
        "t1",
        12,
        json!({"content": "Exit code 1", "is_error": true}),
        Value::Null,
    );
    std::fs::write(&claude, begun("t1", 9, up) + &ends).unwrap();
    *clock.lock().unwrap() += 30.0;
    assert_eq!(who("s-1")[1..3], [json!(1), json!(1)]);
    // (one call that read it and ran it is one use; which of the two failed the call does not say)
    assert_eq!(
        who("s-2"),
        [
            json!(1),
            json!(0),
            json!(0),
            json!([["read", 1], ["ship.py", 1]])
        ]
    );
}

#[test]
fn what_is_shown_of_the_tools() {
    let tmp = tempfile::tempdir().unwrap();
    let h = std::fs::canonicalize(tmp.path()).unwrap();
    home(&h);
    let mut secret = std::fs::read_to_string(h.join("mine/skills/ship/SKILL.md")).unwrap();
    let made_up = concat!(
        "sk-ant-",
        "api03-",
        "abcdefghijklmnopqrstuvwxyz0123456789ABCD"
    );
    secret += &format!("\nA key left in it: {made_up}\n");
    std::fs::write(h.join("mine/skills/ship/SKILL.md"), secret).unwrap();
    let conv = h.join("c.jsonl");
    let now = DAY0 + 40.0 * 86400.0;
    std::fs::write(&conv, "").unwrap();
    let book = Arc::new(Book::new(Some(&h.join("sessions.db"))).unwrap());
    book.tx(|c| {
        c.execute_batch(&format!(
            "INSERT INTO kept (id, title, made, at) VALUES ('s-1', 'First <b>', 1, 1), ('s-2', 'Second', 1, 1);
             INSERT INTO segs (kept, n, kind, conv, path, began) VALUES ('s-1', 1, 'claude', 'a', '{}', 1);",
            conv.display()
        ))?;
        for (kept, ago, step) in [
            ("s-1", 40.0 * 86400.0, "Skill(ship)"),
            ("s-1", 90000.0, "Skill(ship)"),
            ("s-2", 500.0, "Bash(python3 ~/.claude/skills/ship/ship.py up)"),
            ("s-1", 400.0, "Bash(python3 ~/.claude/skills/ship/ship.py up)"),
        ] {
            c.execute(
                "INSERT INTO said (kept, seg, n, who, text, at) SELECT ?1, 1, count(*), 'tool', ?2, ?3 FROM said",
                (kept, step, now - ago),
            )?;
        }
        Ok(())
    })
    .unwrap();
    let t = Tools::new(book, Arc::new(move || now), places(&h));
    let v = t.view().unwrap();
    let row = |v: &Value, id: &str| {
        v["tools"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["id"] == id)
            .unwrap()
            .clone()
    };
    assert_eq!(v["days"], json!(DAYS));
    assert_eq!(
        row(&v, "skill:ship")["uses"],
        json!({"n": 3, "sessions": 2, "day": 2, "last": now - 400.0, "by": "s-1"}),
        "of the last thirty days"
    );
    assert_eq!(v["names"], json!({"s-1": "First <b>"}));
    let one = t.one("skill:ship").unwrap().unwrap();
    let who = one["tool"]["who"].as_array().unwrap();
    assert_eq!(
        (&who[0]["kept"], &who[1]["kept"]),
        (&json!("s-1"), &json!("s-2"))
    );
    assert_eq!(who[0]["what"], json!([["ship.py", 1]]));
    assert_eq!(
        who[0]["looked"],
        json!(0),
        "nothing is said of what cannot be told"
    );
    let doc = one["tool"]["doc"].as_str().unwrap();
    assert!(
        doc.contains("# Ship") && !doc.contains(made_up) && !doc.contains("metadata"),
        "{doc}"
    );
    assert!(t.one("skill:none").unwrap().is_none());
    // (the person's word on whose it is goes before what the files say, and is taken back)
    assert!(t.own("skill:listed", true).unwrap() && !t.own("plugin:browser@shop", true).unwrap());
    assert_eq!(row(&t.view().unwrap(), "skill:listed")["own"], json!(true));
    // (said in two windows at once, neither is lost; nor is a word on a tool that is not there for now)
    let gone = h.join("gone-for-now");
    std::fs::rename(h.join(".claude/skills/one"), &gone).unwrap();
    std::thread::scope(|s| {
        for id in ["skill:two", "skill:three", "skill:pages"] {
            let t = &t;
            s.spawn(move || assert!(t.own(id, true).unwrap()));
        }
    });
    for id in ["skill:listed", "skill:two", "skill:three", "skill:pages"] {
        assert_eq!(row(&t.view().unwrap(), id)["own"], json!(true), "{id}");
    }
    assert!(
        t.own("skill:one", true).unwrap(),
        "seen within the last seconds"
    );
    let later = Tools::new(t.book.clone(), Arc::new(move || now + 60.0), places(&h));
    assert!(later.own("skill:listed", false).unwrap() && !later.own("skill:one", false).unwrap());
    std::fs::rename(&gone, h.join(".claude/skills/one")).unwrap();
    let back = Tools::new(t.book.clone(), Arc::new(move || now + 90.0), places(&h));
    let v = back.view().unwrap();
    assert_eq!(row(&v, "skill:one")["own"], json!(true));
    assert_eq!(row(&v, "skill:listed")["own"], json!(false));
    // (instructions longer than what is shown of them: it says so)
    assert_eq!(one["tool"]["cut"], json!(false));
    let long = format!("---\ndescription: Long.\n---\n{}", "word ".repeat(13_000));
    std::fs::write(h.join(".claude/skills/hand/SKILL.md"), long).unwrap();
    let one = back.one("skill:hand").unwrap().unwrap();
    assert_eq!(one["tool"]["cut"], json!(true));
    assert_eq!(
        of(&list::tools(&places(&h)), "skill:ship").kind,
        Kind::Skill
    );
}
