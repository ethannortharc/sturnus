//! The rules files hold, found in a made-up home and a made-up project, and changed there.

use std::path::{Path, PathBuf};

use sturnus_rules::edit::{self, Change, Kept, Why};
use sturnus_rules::found::{self, Found, Homes, Piece, What};

struct Here {
    dir: tempfile::TempDir,
}

impl Here {
    fn new() -> Here {
        Here {
            dir: tempfile::tempdir().unwrap(),
        }
    }

    fn at(&self, p: &str) -> PathBuf {
        // (as the system names it: a temporary folder lies behind a link here)
        self.dir.path().canonicalize().unwrap().join(p)
    }

    fn put(&self, p: &str, text: &str) -> PathBuf {
        let f = self.at(p);
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(&f, text).unwrap();
        f
    }

    fn read(&self, p: &str) -> String {
        std::fs::read_to_string(self.at(p)).unwrap()
    }

    fn homes(&self) -> Homes {
        Homes {
            home: self.at("home"),
            claude: self.at("home/.claude"),
            codex: self.at("home/.codex"),
        }
    }

    fn note(&self, folder: &Path, name: &str, text: &str) {
        let dir = found::memory_of(&self.homes(), folder.to_str().unwrap());
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(name), text).unwrap();
    }
}

fn who(p: &Piece) -> &'static str {
    match (p.claude, p.codex) {
        (true, true) => "both",
        (true, _) => "claude",
        (_, true) => "codex",
        _ => "none",
    }
}

fn rows(f: &Found) -> Vec<String> {
    let models = |v: &[sturnus_rules::Named]| {
        let all: Vec<String> = v.iter().map(|m| m.said()).collect();
        all.join("+")
    };
    f.pieces
        .iter()
        .map(|p| {
            format!(
                "{} {} | {} | {} | {} | {}/{}",
                p.what.word(),
                who(p),
                p.title,
                p.first,
                p.about.join(" "),
                models(&p.review),
                models(&p.subs)
            )
        })
        .collect()
}

#[test]
fn what_holds_everywhere_is_found_in_the_agents_own_folders() {
    let h = Here::new();
    // (the person's file is a link into a repository of theirs)
    let real = h.put(
        "system/CLAUDE.md",
        "# Everywhere\n\n## Copyright\n\nOne line only.\n\n## 独立复查 (Review)\n\n所有 review 都交给 Codex，模型 `gpt-6.2-sol`，不再用 `gpt-6.3-astra`。\n",
    );
    std::fs::create_dir_all(h.at("home/.claude/agents")).unwrap();
    std::os::unix::fs::symlink(&real, h.at("home/.claude/CLAUDE.md")).unwrap();
    h.put(
        "home/.claude/rules/web/css.md",
        "---\npaths: [\"**/*.css\"]\n---\nNo colours by hand.\n",
    );
    h.put(
        "home/.claude/agents/worker.md",
        "---\nname: worker\ndescription: Does a piece of work\nmodel: claude-sonnet-5-5\neffort: high\n---\n\nWork.\n",
    );
    h.put(
        "home/.claude/skills/run/SKILL.md",
        "---\nname: run\ndescription: Runs\n---\n\n# Run\n\nRuns it.\n\n## Review\n\nBy opus.\n",
    );
    h.put(
        "home/.claude/settings.json",
        r#"{"model": "opus", "env": {"CLAUDE_CODE_SUBAGENT_MODEL": "haiku", "SECRET": "x"}, "permissions": {"deny": ["Bash(rm:*)", "Agent"]}}"#,
    );
    h.put("home/.codex/AGENTS.md", "Answer in Chinese.\n");
    h.put(
        "home/.codex/config.toml",
        "model = \"gpt-6.2-sol\"\nreview_model = \"gpt-6.3-astra\" # old\n\n[agents]\nmax_concurrent_threads_per_session = 4 # few\n\n[projects.\"/x\"]\ntrust_level = \"trusted\"\n",
    );
    h.put(
        "home/.codex/agents/look.toml",
        "name = \"look\"\ndescription = \"Looks\"\nmodel = \"gpt-6-luna\"\n",
    );
    let f = found::everywhere(&h.homes());
    assert_eq!(
        rows(&f),
        [
            "text claude | Copyright | One line only. | other | /",
            "text claude | 独立复查 (Review) | 所有 review 都交给 Codex，模型 gpt-6.2-sol，不再用 gpt-6.3-astra。 | review | gpt-6.2-sol+gpt-6.3-astra/",
            "text codex | AGENTS.md | Answer in Chinese. | say | /",
            "text claude | css.md | No colours by hand. | look | /",
            "agent claude | worker | Does a piece of work | subs | /",
            "skill claude | Review | By opus. | review | Opus/",
            "agent codex | look | Looks | subs | /",
            "setting claude | model | opus | model | /",
            "setting claude | env.CLAUDE_CODE_SUBAGENT_MODEL | haiku | subs | /Haiku",
            "setting claude | permissions.deny | Agent | subs | /",
            "setting codex | model | gpt-6.2-sol | model | /",
            "setting codex | review_model | gpt-6.3-astra | review | gpt-6.3-astra/",
            "setting codex | agents.max_concurrent_threads_per_session | 4 | subs | /",
        ]
    );
    let p = &f.pieces;
    assert_eq!(p[0].leads, real.to_str().unwrap());
    assert_eq!((p[0].line, p[1].line), (3, 7));
    assert!(p[3].wanted && !p[2].wanted);
    assert_eq!(
        (p[4].model.as_str(), p[4].effort.as_str()),
        ("claude-sonnet-5-5", "high")
    );
    assert_eq!((p[4].text.as_str(), p[4].what), ("Work.\n", What::Agent));
    assert_eq!((p[11].line, p[11].open), (2, false));
}

#[test]
fn a_folder_s_rules_say_who_reads_them() {
    let h = Here::new();
    let (over, app) = (h.at("work"), h.at("work/app"));
    h.put("work/CLAUDE.md", "Said over it.\n");
    h.put(
        "work/app/CLAUDE.md",
        "# App\n\nWhat it is. See @docs/more.md, `@not/this.md` and @AGENTS.md\n\n```\n@nor/this.md\n```\n",
    );
    h.put("work/app/docs/more.md", "More: @deeper.md\n");
    h.put("work/app/docs/deeper.md", "Deeper.\n");
    h.put("work/app/AGENTS.md", "## Tests\n\nRun them.\n");
    h.put(
        "work/app/.claude/settings.local.json",
        r#"{"model": "haiku"}"#,
    );
    let all = |f: &Found| -> Vec<String> {
        let row = |p: &Piece| {
            let via = p.via.rsplit('/').next().unwrap_or("").to_string();
            format!("{} {} {via}", who(p), p.title)
        };
        f.pieces.iter().map(row).collect()
    };
    let f = found::folder(&h.homes(), app.to_str().unwrap(), &[]);
    assert_eq!(
        all(&f),
        [
            "claude App ",
            "claude more.md CLAUDE.md",
            "claude deeper.md more.md",
            "both Tests CLAUDE.md",
            "claude CLAUDE.md ",
            "claude model ",
        ]
    );
    // (a folder whose own the one above is has it there)
    let own = [over.to_str().unwrap().to_string()];
    let f = found::folder(&h.homes(), app.to_str().unwrap(), &own);
    assert!(!all(&f).contains(&"claude CLAUDE.md ".to_string()));
    // (AGENTS.md is Claude Code's too where no CLAUDE.md is, there or above)
    let lone = h.put("lone/AGENTS.md", "Alone.\n");
    let of = |dir: &Path| all(&found::folder(&h.homes(), dir.to_str().unwrap(), &[]));
    assert_eq!(of(lone.parent().unwrap()), ["both AGENTS.md "]);
    let under = h.put("work/lib/AGENTS.md", "Not alone.\n");
    assert_eq!(
        of(under.parent().unwrap()),
        ["codex AGENTS.md ", "claude CLAUDE.md "]
    );
    assert!(of(&h.at("none")).is_empty());
}

#[test]
fn notes_are_those_of_the_person_and_are_listed_or_not() {
    let h = Here::new();
    let dir = h.put("用 it/x", "").parent().unwrap().to_path_buf();
    let folder = found::memory_of(&h.homes(), dir.to_str().unwrap());
    assert!(folder.to_str().unwrap().ends_with("---it/memory"));
    let secret = concat!("sk-", "ant-api03-", "AbCdEfGhIjKlMnOpQrStUvWx0123456789");
    h.note(
        &dir,
        "MEMORY.md",
        "- [Chinese, always](say.md) — in every reply\n- [Gone](gone.md)\n",
    );
    h.note(
        &dir,
        "say.md",
        "---\nname: say\ndescription: Replies in Chinese\nmetadata:\n  type: feedback\n---\n\nReply in Chinese.\n",
    );
    h.note(
        &dir,
        "app.md",
        "---\nname: app\nmetadata:\n  type: project\n---\nWhere it stands.\n",
    );
    h.note(&dir, "user_who.md", &format!("Works on {secret}\n"));
    let f = found::folder(&h.homes(), dir.to_str().unwrap(), &[]);
    assert_eq!(
        f.index.as_ref().map(|i| (i.lines, i.bytes > 60)),
        Some((2, true))
    );
    let p = &f.pieces;
    assert_eq!(p.len(), 2);
    assert_eq!(
        (p[0].title.as_str(), p[0].first.as_str(), p[0].text.as_str()),
        (
            "Chinese, always",
            "Replies in Chinese",
            "Reply in Chinese.\n"
        )
    );
    assert!(p[0].open && !p[0].index.is_empty() && p[0].head.starts_with("---\nname: say"));
    // (what looks like a secret is not shown, and such a note is not written over with what is)
    assert!(p[1].index.is_empty() && !p[1].open && !p[1].text.contains(secret));
    // (nor where it stands in a name, a heading, a model or the index)
    h.note(
        &dir,
        "MEMORY.md",
        &format!("- [Say](say.md) — so · [Who {secret}](user_who.md) — or {secret}\n"),
    );
    h.put("用 it/CLAUDE.md", &format!("## Use {secret}\n\nx\n"));
    h.put(
        "用 it/.claude/agents/a.md",
        &format!("---\nname: a {secret}\nmodel: {secret}\neffort: high # {secret}\n---\nWork.\n"),
    );
    let f = found::folder(&h.homes(), dir.to_str().unwrap(), &[]);
    assert_eq!(f.pieces.iter().filter(|p| !p.index.is_empty()).count(), 2);
    assert!(!format!("{f:?}").contains(secret), "{f:?}");
}

/// A folder of rules is gone through once, whatever leads back to it, and what is no rule in it takes no rule's place.
#[test]
fn the_rules_of_a_folder_are_found_among_whatever_else_lies_there() {
    let h = Here::new();
    for n in 0..600 {
        h.put(&format!("app/.claude/rules/a-{n:03}.txt"), "");
    }
    h.put("app/.claude/rules/z.md", "Last.\n");
    h.put("app/.claude/rules/in/b.md", "Within.\n");
    let rules = h.at("app/.claude/rules");
    std::os::unix::fs::symlink(&rules, rules.join("in/again")).unwrap();
    let f = found::folder(&h.homes(), h.at("app").to_str().unwrap(), &[]);
    let all: Vec<&str> = f.pieces.iter().map(|p| p.title.as_str()).collect();
    assert_eq!(all, ["b.md", "z.md"]);
}

/// However a file is written: a section put back as it was read leaves it as it was, and one written anew or taken out
/// leaves every other as it was.
#[test]
fn a_section_goes_back_as_it_was_and_none_beside_it_changes() {
    let h = Here::new();
    // (the last two have no empty line, or several, before a heading, and no line's end at theirs)
    for (n, t, titles) in [
        (
            0,
            "# All\n\nBefore.\n\n## One\n\n```sh\n# none\n```\n\n~~~\n```\n## nor this\n~~~\n\n## Two\n\ntwo\n",
            "All/One/Two",
        ),
        (
            1,
            "# All\n\n## One\n\n```npm test```\n\n## Two\n\n````md\n```\n## none\n```\n````\n\n## Three\n\nx\n",
            "One/Two/Three",
        ),
        (
            2,
            "# All\r\n\r\n## One\r\n\r\none\r\n\r\n## Two\r\n\r\ntwo\r\n",
            "One/Two",
        ),
        (
            3,
            "---\ntitle: x\n---\n\n## Same ##\n\na\n\n## Same ##\n\nb\n\n### Below\n\nc\n",
            "Same/Same",
        ),
        (
            4,
            "\u{feff}<!-- kept -->\nOnly words.\n\n- a\n- b\n",
            "CLAUDE.md",
        ),
        (
            5,
            "Words.\n\nOver\n====\n\n# One\n\n<!-- a\n\nb -->\n",
            "CLAUDE.md/Over/One",
        ),
        (
            6,
            "## One\none\n## Two\ntwo\n\n\n\n## Three\nthree\n",
            "One/Two/Three",
        ),
        (7, "## One\n\none\n\n## Two\n\ntwo", "One/Two"),
        // (lines across the page, no front matter)
        (
            8,
            "---\n\n## One\n\none each\n\n---\n\n## Two\n\ntwo\n",
            "One/Two",
        ),
        (
            9,
            "---\n\n## One\n\nOne: each\n\n---\n\n## Two\n\ntwo\n",
            "One/Two",
        ),
        // (a title on two lines, with a line under them)
        (
            10,
            "One\n---\none\n\nTwo,\nthe `second`\n----------\n\ntwo\n\nThree\n-\nthree\n",
            "One/Two, the second/Three",
        ),
    ] {
        let name = format!("t{n}/CLAUDE.md");
        let dir = h.put(&name, t).parent().unwrap().to_path_buf();
        let all = || found::folder(&h.homes(), dir.to_str().unwrap(), &[]).pieces;
        let whole = |p: &Piece| format!("{}{}", p.head, p.text);
        let words = |all: &[Piece]| -> Vec<String> {
            all.iter().map(|p| whole(p).trim().to_string()).collect()
        };
        let was = all();
        let said: Vec<&str> = was.iter().map(|p| p.title.as_str()).collect();
        assert_eq!(said.join("/"), titles, "{n}");
        for (i, p) in was.iter().enumerate() {
            let made = |c: Vec<edit::Change>| {
                std::fs::write(&p.file, c[0].text.as_ref().unwrap()).unwrap();
                let (now, now_text) = (words(&all()), h.read(&name));
                h.put(&name, t);
                (now, now_text)
            };
            let (now, text) = made(edit::write(p, &whole(p)).unwrap());
            assert_eq!(text, t, "{n} {i}");
            assert_eq!(now, words(&was), "{n} {i}");
            // (a heading with a line under it is both, and its words may take several)
            let lines = match p.title.as_str() {
                "Two, the second" => 3,
                "Over" => 2,
                _ if n == 10 => 2,
                _ => 1,
            };
            let all_of = whole(p);
            let head: Vec<&str> = all_of.lines().take(lines).collect();
            // (its heading, where it has one, stands apart from what is said under it)
            let named = p.title != "CLAUDE.md";
            assert_eq!(
                p.head.lines().take(lines).eq(head.clone()),
                named,
                "{n} {i}"
            );
            assert_eq!(p.head.trim().is_empty(), !named, "{n} {i}");
            let new = format!("{}\n\nnew", head.join("\n"));
            let (now, _) = made(edit::write(p, &new).unwrap());
            let mut want = words(&was);
            want[i] = words(&[Piece {
                head: String::new(),
                text: new.replace("\n", if n == 2 { "\r\n" } else { "\n" }),
                ..p.clone()
            }])
            .remove(0);
            assert_eq!(now, want, "{n} {i} written anew");
            let (_, text) = made(edit::drop(p).unwrap());
            let left = |t: &str| t.split_whitespace().map(String::from).collect::<Vec<_>>();
            let gone = format!("{}{}", &t[..p.span.0], &t[p.span.1..]);
            assert_eq!(left(&text), left(&gone), "{n} {i} taken out");
        }
    }
}

#[test]
fn a_piece_is_changed_where_it_stands_and_put_back() {
    let h = Here::new();
    let dir = h.at("app");
    h.put("app/CLAUDE.md", "# App\n\n## One\n\n1\n\n## Two\n\n2\n");
    h.put(
        "app/.claude/agents/w.md",
        "---\nname: w\nmodel: sonnet\n---\nWork.\n",
    );
    h.note(&dir, "MEMORY.md", "- [A](a.md) — a\n- [B](b.md) — b\n");
    h.note(&dir, "a.md", "---\nmetadata:\n  type: feedback\n---\nA.\n");
    let kept = Kept {
        dir: h.at("state/rules"),
    };
    let look = || found::folder(&h.homes(), dir.to_str().unwrap(), &[]);
    let one = |t: &str| {
        let f = look();
        f.pieces.into_iter().find(|p| p.title == t).unwrap()
    };
    let was = one("One");
    kept.make("one", &edit::write(&was, "## One\n\nnew").unwrap(), 1.0)
        .unwrap();
    assert_eq!(
        h.read("app/CLAUDE.md"),
        "# App\n\n## One\n\nnew\n\n## Two\n\n2\n"
    );
    // (what was read before that is not written over)
    assert!(matches!(edit::write(&was, "x"), Err(Why::Changed(_))));
    assert_eq!(one("One").id, was.id);
    kept.make("two", &edit::drop(&one("Two")).unwrap(), 2.0)
        .unwrap();
    assert_eq!(h.read("app/CLAUDE.md"), "# App\n\n## One\n\nnew\n");
    kept.undo().unwrap();
    kept.undo().unwrap();
    assert_eq!(
        h.read("app/CLAUDE.md"),
        "# App\n\n## One\n\n1\n\n## Two\n\n2\n"
    );
    assert!(matches!(kept.undo(), Err(Why::Nothing)));

    // (a note goes with its line, and comes back with it)
    let memory = found::memory_of(&h.homes(), dir.to_str().unwrap());
    let list = || std::fs::read_to_string(memory.join("MEMORY.md")).unwrap();
    kept.make("a", &edit::drop(&one("A")).unwrap(), 3.0)
        .unwrap();
    assert_eq!(
        (list().as_str(), memory.join("a.md").exists()),
        ("- [B](b.md) — b\n", false)
    );
    kept.undo().unwrap();
    assert_eq!(
        (list().lines().count(), memory.join("a.md").exists()),
        (2, true)
    );

    // (a definition is given another model, or none)
    let set = |m: &str, e: &str| {
        kept.make("w", &edit::set(&one("w"), m, e).unwrap(), 4.0)
            .unwrap();
        h.read("app/.claude/agents/w.md")
    };
    assert_eq!(
        set("opus", "xhigh"),
        "---\nname: w\nmodel: opus\neffort: xhigh\n---\nWork.\n"
    );
    assert_eq!(set("", ""), "---\nname: w\n---\nWork.\n");
    // (what something else wrote since is not undone over)
    h.put("app/.claude/agents/w.md", "mine\n");
    assert!(matches!(kept.undo(), Err(Why::Changed(_))));
    assert_eq!(h.read("app/.claude/agents/w.md"), "mine\n");
}

/// A link that leads to another file by now is another file, though the two say the same.
#[test]
fn a_link_that_leads_elsewhere_since_is_another_file() {
    let h = Here::new();
    let text = "## One\n\n1\n";
    let (a, b) = (h.put("a.md", text), h.put("b.md", text));
    let link = h.at("app/AGENTS.md");
    std::fs::create_dir_all(h.at("app")).unwrap();
    let to = |f: &Path| {
        let _ = std::fs::remove_file(&link);
        std::os::unix::fs::symlink(f, &link).unwrap();
        let app = h.at("app");
        let mut found = found::folder(&h.homes(), app.to_str().unwrap(), &[]);
        found.pieces.remove(0)
    };
    let (was, now) = (to(&a), to(&b));
    assert_eq!((&was.id, &was.mark), (&now.id, &now.mark));
    assert_ne!(was.seen(), now.seen());
    assert_eq!(was.seen(), to(&a).seen());
    // (a note goes with its line of the index: that one may be a link as well)
    let app = h.at("app");
    h.note(&app, "n.md", "---\nname: n\ntype: feedback\n---\nWords");
    let dir = found::memory_of(&h.homes(), app.to_str().unwrap());
    let note = |f: Option<&Path>| {
        let list = dir.join("MEMORY.md");
        let _ = std::fs::remove_file(&list);
        match f {
            Some(f) => std::os::unix::fs::symlink(f, &list).unwrap(),
            None => std::fs::write(&list, "- [N](n.md)\n").unwrap(),
        }
        let all = found::folder(&h.homes(), app.to_str().unwrap(), &[]).pieces;
        all.into_iter().find(|p| p.what == What::Note).unwrap()
    };
    let lists = ["c.md", "d.md"].map(|f| h.put(f, "- [N](n.md)\n"));
    let (was, now) = (note(Some(&lists[0])), note(Some(&lists[1])));
    assert_eq!((&was.index, &was.mark), (&now.index, &now.mark));
    assert_ne!(was.seen(), now.seen());
    assert_eq!(was.seen(), note(Some(&lists[0])).seen());
    let plain = note(None);
    assert_eq!(plain.seen(), plain.mark);

    let kept = Kept {
        dir: h.at("state/rules"),
    };
    let new = edit::write(&to(&a), "## One\n\nnew").unwrap();
    kept.make("one", &new, 1.0).unwrap();
    std::fs::copy(&a, &b).unwrap();
    to(&b);
    assert!(matches!(kept.undo(), Err(Why::Changed(_))));
    to(&a);
    kept.undo().unwrap();
    assert_eq!(h.read("a.md"), text);
    assert_eq!(h.read("b.md"), "## One\n\nnew\n");
}

/// A change of several files is made whole or not at all, and so is its undoing: what fails half way leaves every file,
/// and what can be undone, as they were.
#[test]
fn a_change_that_fails_half_way_leaves_all_as_it_was() {
    let h = Here::new();
    let kept = Kept {
        dir: h.at("state/rules"),
    };
    let a = h.put("a.md", "a\n");
    let to = |f: &Path, text: Option<&str>| Change {
        file: f.to_str().unwrap().into(),
        was: found::mark(&std::fs::read(f).unwrap()),
        text: text.map(String::from),
    };
    let copies = || std::fs::read_dir(&kept.dir).map_or(0, Iterator::count);
    let last = || kept.last().map_or(0.0, |c| c["at"].as_f64().unwrap());
    // (a name so long that nothing can be written beside it)
    let long = h.put(&format!("{}.md", "n".repeat(245)), "n\n");
    let two = [to(&a, Some("new\n")), to(&long, Some("new\n"))];
    assert!(matches!(kept.make("x", &two, 1.0), Err(Why::Failed(..))));
    assert_eq!((h.read("a.md").as_str(), copies()), ("a\n", 0));
    // (the list of what can be undone cannot be written)
    std::fs::create_dir_all(kept.dir.join("changes.json/x")).unwrap();
    let one = [to(&a, Some("new\n"))];
    assert!(matches!(kept.make("x", &one, 2.0), Err(Why::Failed(..))));
    assert_eq!((h.read("a.md").as_str(), copies()), ("a\n", 1));
    std::fs::remove_dir_all(kept.dir.join("changes.json")).unwrap();

    let b = h.put("in/b.md", "b\n");
    let two = [to(&a, Some("new\n")), to(&b, None)];
    kept.make("x", &two, 3.0).unwrap();
    std::fs::remove_dir(h.at("in")).unwrap();
    assert!(matches!(kept.undo(), Err(Why::Failed(..))));
    assert_eq!((h.read("a.md").as_str(), last()), ("new\n", 3.0));
    std::fs::create_dir(h.at("in")).unwrap();
    kept.undo().unwrap();
    assert_eq!(
        (h.read("a.md").as_str(), h.read("in/b.md").as_str(), last()),
        ("a\n", "b\n", 0.0)
    );

    // (a link that is taken away comes back a link)
    std::os::unix::fs::symlink("../a.md", h.at("in/l.md")).unwrap();
    let link = to(&h.at("in/l.md"), None);
    kept.make("x", &[link], 4.0).unwrap();
    assert!(!h.at("in/l.md").exists() && a.exists());
    kept.undo().unwrap();
    let to = std::fs::read_link(h.at("in/l.md")).unwrap();
    assert_eq!(to, Path::new("../a.md"));
}
