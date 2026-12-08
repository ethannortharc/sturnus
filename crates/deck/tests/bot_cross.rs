//! The bot's part against the Python, step by step (brief 22's main measure): the same folders (READMEs of every
//! shape, a package.json, pages built where builds go, files that name local addresses, a git repository with a
//! release behind it), the same record (matters with and without a repository, hidden, merged into another, with
//! pages kept, a session that lasts and what was said in it), the same made-up processes, ports, probes, agent and
//! model on both sides. Every look-up's text for many arguments, `found_pages`, `product_found` (a kept address, a
//! page of this machine, one out on the web, a `file:` page served on the shelf, one outside the folder), the
//! record's pages and the shelf's ports after, `steps_said`, `bot_read` (the prompt as the runner is given it, byte for
//! byte, and the judging), `run_job` (each source, its key and sign-in), the action `models_test`, `folder_about`,
//! `built_pages`, `mentioned_addresses`, `servers_in`, `listens`: each step's result, what the agent was handed and
//! what the model was asked, the same to the byte. Named alike: the moment each call of a tool was made.

mod p22;

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use sturnus_base::{Lang, py, with_lang};
use sturnus_deck::api;
use sturnus_deck::bot::{self, Bot};
use sturnus_deck::config::Config;
use sturnus_matters::{Matters, Remembered, Roots};
use sturnus_store::Book;

use p22::stand::{Looked, Machine, Model, Sessions, Summaries, lock, obj};
use p22::{EnvGuard, python, same, serial};

const CLOCK: f64 = 1_800_000_000.0;

fn write(root: &Path, rel: &str, text: impl AsRef<[u8]>) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

fn git(dir: &Path, args: &[&str]) {
    let ok = std::process::Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.name=T", "-c", "user.email=t@example.invalid"])
        .args(args)
        .env("GIT_AUTHOR_DATE", "2026-11-01T10:00:00+0000")
        .env("GIT_COMMITTER_DATE", "2026-11-01T10:00:00+0000")
        .output()
        .unwrap()
        .status
        .success();
    assert!(ok, "git {args:?}");
}

/// The folders both sides read.
fn folders(root: &Path) {
    let r = root.to_string_lossy().into_owned();
    write(root, "conf/config.json", json!({"port": 7799, "models": {"bot": {"source": "claude", "model": "opus"}, "summary": {"source": "claude"}}}).to_string());
    write(
        root,
        "conf/secrets.json",
        json!({"bot": "k-kept", "other": "k-other"}).to_string(),
    );
    write(root, "secret.txt", "not to be served");
    std::fs::create_dir_all(root.join("look")).unwrap();
    // (a game: a repository with a release behind it, a README with a title and a picture, a page built in dist and a
    // link out of the folder beside it)
    write(
        root,
        "game/README.md",
        "# 一壶千年（工作标题）\n\n![shot](a.png)\n\n投壶：把箭投进壶里。HTML + Three.js 的网页游戏。\n\n## 怎么玩\n",
    );
    write(
        root,
        "game/package.json",
        r#"{"name": "x", "description": "not read: the README says it"}"#,
    );
    write(
        root,
        "game/dist/index.html",
        "<!doctype html><title>一壶千年</title>".repeat(60),
    );
    std::os::unix::fs::symlink(root.join("secret.txt"), root.join("game/dist/leak.txt")).unwrap();
    let game = root.join("game");
    std::process::Command::new("git")
        .args(["init", "-q", "-b", "main"])
        .arg(&game)
        .output()
        .unwrap();
    git(&game, &["add", "-A"]);
    git(&game, &["commit", "-q", "-m", "the first page"]);
    git(&game, &["tag", "-a", "v0.1", "-m", "the first release"]);
    write(root, "game/src/more.js", "let more = 1;");
    git(&game, &["add", "-A"]);
    git(&game, &["commit", "-q", "-m", "more after the release"]);
    // (a workbench: addresses named by its README and settings, the ones not read left aside; two pages by their own
    // names and no index; a build folder whose index is a link out)
    write(
        root,
        "bench/README.md",
        "# Game workbench\n\nRuns at http://localhost:5180 when started; the API at http://127.0.0.1:6001/x. And (http://[::1]:7002/a).\n\nAlso http://localhost:6002/z; and http://localhost:6003/w: and http://localhost:6004/v,\n",
    );
    write(
        root,
        "bench/config.yaml",
        "url: http://localhost:5180/api\nother: http://localhost:5180\n",
    );
    write(root, "bench/package-lock.json", "\"http://localhost:9999\"");
    write(root, "bench/notes.txt", "http://localhost:7777");
    write(
        root,
        "bench/big.json",
        format!("\"http://localhost:8888\" {}", " ".repeat(200_001)),
    );
    write(
        root,
        "bench/package.json",
        r#"{"description": "  A   bench\tfor games "}"#,
    );
    write(root, "bench/dist/b.html", "<title>b</title>");
    // (2,040 bytes: one KB by 1024, two by 1000)
    write(root, "bench/dist/a.html", "x".repeat(2040));
    write(root, "outside.html", "<title>out</title>");
    std::fs::create_dir_all(root.join("bench/build")).unwrap();
    std::os::unix::fs::symlink(
        root.join("outside.html"),
        root.join("bench/build/index.html"),
    )
    .unwrap();
    // (a plain one: its own index.html, nothing to build it; four pages in a folder are none; a hidden one is none)
    write(root, "plain/index.html", "<title>plain</title>");
    for n in ["x.htm", "y.html", "z.HTML", "w.html"] {
        write(root, &format!("plain/out/{n}"), "<p>");
    }
    write(root, "plain/www/.hidden.html", "<p>");
    for n in ["p1.html", "p2.html", "p3.HTM"] {
        write(root, &format!("plain/www/{n}"), "<p>");
    }
    write(root, "plain/site/one.HTM", "<p>");
    write(root, "plain/README", "# Plain\n");
    // (one in the home folder, written with a ~; its README in Chinese only)
    write(
        root,
        "home/code/inhome/README.zh-CN.md",
        "# 在家里\n\n家里的项目。\n",
    );
    // (READMEs of every shape)
    write(
        root,
        "readmes/fence/README.md",
        "```\n# not a title\n```\n<p align=center>\n[![b](x)](y)\n| a | b |\n---\n# The Title ##\n\nline one\n  line two  \n\nnext paragraph\n",
    );
    write(
        root,
        "readmes/notitle/README.md",
        "just words\nmore words\n\nnext para\n",
    );
    write(
        root,
        "readmes/pkg/package.json",
        r#"{"description": "  A   described	thing "}"#,
    );
    write(root, "readmes/pkgbad/package.json", "[1, 2]");
    write(
        root,
        "readmes/pkgnone/package.json",
        r#"{"description": null}"#,
    );
    write(root, "readmes/emptythenpkg/README.md", "");
    write(
        root,
        "readmes/emptythenpkg/package.json",
        r#"{"description": "from the package"}"#,
    );
    write(root, "readmes/lower/readme.md", "# lower\n");
    write(
        root,
        "readmes/long/README.md",
        format!("# Long\n\n{}\n", "word ".repeat(300)),
    );
    write(
        root,
        "readmes/badutf8/README.md",
        b"# T\xff\xfe\n\npara \xe4\xb8".as_slice(),
    );
    write(
        root,
        "readmes/onlytitle/README.md",
        "### Only a title ###\n\n## And another\n",
    );
    write(
        root,
        "readmes/crlf/README.md",
        "# Windows\r\n\r\nline\r\nnext\r\n",
    );
    std::fs::create_dir_all(root.join("readmes/adir/README.md")).unwrap();
    write(root, "readmes/adir/README", "# The plain one\n");
    // (what is remembered: the standing instructions of both agents, a memory file and one put aside)
    write(
        root,
        "claude/CLAUDE.md",
        "intro\n## Copyright\nUse one line.\n| a | table |\n## Git remote\nPush to the forge first.\n```\ncode\n```\n",
    );
    write(root, "codex/AGENTS.md", "## Agents rule\nBe brief.\n");
    write(
        root,
        "claude/projects/-made-up-proj/memory/fact.md",
        "---\nname: A fact\ndescription: something remembered about git\ntype: project\n---\nbody\n",
    );
    write(
        root,
        "claude/projects/-made-up-proj/memory/old.md.off",
        "---\nname: Put aside\ndescription: not on\ntype: user\n---\n",
    );
    let _ = r;
}

fn step(do_: &str, more: Value) -> Value {
    let mut o = obj(more);
    o.insert("do".into(), json!(do_));
    Value::Object(o)
}

fn set(v: Value) -> Value {
    json!({"set": v})
}

fn plan() -> Vec<Value> {
    let t = CLOCK;
    let game = "$ROOT/game";
    let gid = format!("m-{}", "GAME");
    let _ = gid;
    let mut p = vec![
        set(
            json!({"live": {}, "tasks": [], "state": {}, "listening": [], "cwd": {}, "args": {}, "probe": {}}),
        ),
        step("look", json!({"tool": "matters"})),
        step("look", json!({"tool": "matters", "lang": "en"})),
        set(json!({
            "live": {"k1": {"st": "working", "line": "building the page", "at": t - 60.0, "ask": "", "replied": 0, "live": "claude-k1"}},
            "tasks": [
                {"id": "t1", "scope": "$KEY:game", "title": "Load the page faster", "status": "doing", "now": "measuring the first paint", "at": t - 300.0, "made": t - 4000.0,
                 "decisions": [{"what": "keep Three.js", "by": "user", "at": t - 200.0}, {"what": "no new engine", "by": "agent", "at": t - 100.0}]},
                {"id": "t2", "scope": "$KEY:game", "title": "Sound", "status": "todo", "at": t - 900.0, "made": t - 5000.0},
                {"id": "t3", "scope": "$KEY:game", "title": "Done thing", "status": "done", "closed": t - 50.0, "made": t - 9000.0},
            ],
        })),
        step("look", json!({"tool": "matters"})),
        step(
            "look",
            json!({"tool": "matter", "args": {"id": "$MID:game"}}),
        ),
        step(
            "look",
            json!({"tool": "matter", "args": {"id": "m-merged"}}),
        ),
        step("look", json!({"tool": "matter", "args": {"id": "m-hand"}})),
        step("look", json!({"tool": "matter", "args": {"id": "m-none"}})),
        step("look", json!({"tool": "matter", "args": {}})),
        step("look", json!({"tool": "matter", "args": {"id": 5}})),
        step(
            "look",
            json!({"tool": "matter", "args": {"id": "$MID:bench"}}),
        ),
        step(
            "look",
            json!({"tool": "matter", "args": {"id": "$MID:home/code/inhome"}}),
        ),
        step(
            "look",
            json!({"tool": "matter", "args": {"id": "$MID:gone"}}),
        ),
        set(json!({
            "listening": [[5180, 4242], [5999, 4343], [6001, 4444], [7002, 4545], [5173, 4646]],
            "cwd": {"4242": "$ROOT/bench", "4343": "$ROOT", "4444": "$ROOT/bench/server", "4545": "$ROOT/benchmark", "4646": game},
            "args": {"4242": ["node", "server/index.ts", "--port", "5180"], "4444": ["python3", "-m", "http.server", "6001"], "4646": ["vite"]},
            "probe": {"http://127.0.0.1:5180/": {"ok": false, "why": "framing", "status": 200}, "http://127.0.0.1:6001/": {"ok": true, "why": "", "status": 404},
                      "http://127.0.0.1:5173/": {"ok": false, "why": "down"}, "http://127.0.0.1:6001/x": {"ok": false, "why": "cert", "status": 0}},
        })),
        step(
            "look",
            json!({"tool": "pages", "args": {"id": "$MID:game"}}),
        ),
        step(
            "look",
            json!({"tool": "pages", "args": {"id": "$MID:bench"}}),
        ),
        step(
            "look",
            json!({"tool": "pages", "args": {"id": "$MID:plain"}}),
        ),
        step("look", json!({"tool": "pages", "args": {"id": "m-hand"}})),
        step("look", json!({"tool": "pages", "args": {"id": "m-merged"}})),
        step(
            "look",
            json!({"tool": "pages", "args": {"id": "$MID:gone"}}),
        ),
        step("look", json!({"tool": "pages", "args": {"id": "m-none"}})),
        step("look", json!({"tool": "pages", "args": {"id": ["a"]}})),
        step("look", json!({"tool": "sessions"})),
        set(json!({"state": {"sessions": [
            {"name": "claude-k1", "kind": "claude", "state": "working", "home": game, "title": "Building   the game", "summary": "s"},
            {"name": "codex-2", "kind": "codex", "state": "idle", "cwd": "$ROOT/home/code/inhome", "summary": "a summary only", "bg": true},
            {"name": "cursor-3", "kind": "cursor", "state": "waiting", "cwd": "/somewhere/else"},
            {"name": "gone-4", "kind": "claude", "state": "gone"},
            {"name": "ended-5", "kind": "claude", "state": "ended"},
            {"name": "idle-6", "kind": "pi", "state": "idle", "title": "x".repeat(200)},
        ]}})),
        step("look", json!({"tool": "sessions"})),
        step(
            "look",
            json!({"tool": "search", "args": {"terms": ["page load", "x", 7, "  y "]}}),
        ),
        step(
            "look",
            json!({"tool": "search", "args": {"terms": ["make the page"]}}),
        ),
        step(
            "look",
            json!({"tool": "search", "args": {"terms": [" a ", "\u{1c}b\u{1c}"]}}),
        ),
        step("look", json!({"tool": "search", "args": {"terms": []}})),
        step(
            "look",
            json!({"tool": "search", "args": {"terms": "make the page"}}),
        ),
        step(
            "look",
            json!({"tool": "search", "args": {"terms": ["投壶"], "days": 0}}),
        ),
        step(
            "look",
            json!({"tool": "search", "args": {"terms": ["投壶"], "days": 500}}),
        ),
        step(
            "look",
            json!({"tool": "search", "args": {"terms": ["投壶"], "days": true}}),
        ),
        step(
            "look",
            json!({"tool": "search", "args": {"terms": ["投壶"], "days": 2.5}}),
        ),
        step(
            "look",
            json!({"tool": "search", "args": {"terms": ["page"], "matter": "$MID:game"}}),
        ),
        step(
            "look",
            json!({"tool": "search", "args": {"terms": ["page"], "matter": "m-none"}}),
        ),
        step(
            "look",
            json!({"tool": "search", "args": {"terms": ["zzz nothing at all"]}}),
        ),
        step(
            "look",
            json!({"tool": "search", "args": {"terms": ["p".repeat(60), "a", "b", "c", "d", "e"]}}),
        ),
        step("look", json!({"tool": "remembered"})),
        step(
            "look",
            json!({"tool": "remembered", "args": {"q": "  GIT "}}),
        ),
        step(
            "look",
            json!({"tool": "remembered", "args": {"q": "three.js"}}),
        ),
        step(
            "look",
            json!({"tool": "remembered", "args": {"q": "nothing like it"}}),
        ),
        step("tool", json!({"tool": "matters"})),
        step(
            "tool",
            json!({"tool": "pages", "args": {"id": "$MID:plain"}}),
        ),
        step("tools", json!({})),
        step("tools", json!({"names": ["matters"]})),
        step("tools", json!({"names": ["nope"]})),
        step("found", json!({"mid": "$MID:game"})),
        step("found", json!({"mid": "$MID:bench"})),
        step("found", json!({"mid": "$MID:plain"})),
        step("found", json!({"mid": "m-hand"})),
        step("found", json!({"mid": "m-merged"})),
        step("found", json!({"mid": "m-none"})),
        step("found", json!({"mid": "$MID:gone"})),
        step(
            "take",
            json!({"mid": "$MID:game", "url": "http://127.0.0.1:5173/"}),
        ),
        step(
            "take",
            json!({"mid": "$MID:game", "url": "http://localhost:5180/x", "lang": "en"}),
        ),
        step(
            "take",
            json!({"mid": "$MID:game", "url": "http://LOCALHOST:5180/x"}),
        ),
        step("take", json!({"mid": "$MID:game", "url": "http://[::1]/"})),
        step(
            "take",
            json!({"mid": "$MID:game", "url": "https://example.invalid/a"}),
        ),
        step(
            "take",
            json!({"mid": "m-merged", "url": "http://192.0.2.1:8080/"}),
        ),
        step(
            "take",
            json!({"mid": "$MID:game", "url": "file:dist/index.html"}),
        ),
        step(
            "take",
            json!({"mid": "$MID:game", "url": "file:/dist/index.html/", "lang": "en"}),
        ),
        step(
            "take",
            json!({"mid": "$MID:game", "url": "file:dist/leak.txt"}),
        ),
        step(
            "take",
            json!({"mid": "$MID:game", "url": "file:../secret.txt"}),
        ),
        step("take", json!({"mid": "$MID:game", "url": "file:README.md"})),
        step("take", json!({"mid": "m-hand", "url": "file:x"})),
        step(
            "take",
            json!({"mid": "m-none", "url": "http://127.0.0.1:1/"}),
        ),
        step("take", json!({"mid": "$MID:game", "url": "http://[::1"})),
        step(
            "take",
            json!({"mid": "$MID:game", "url": "http://127.0.0.1:99999/"}),
        ),
        step(
            "take",
            json!({"mid": "$MID:bench", "url": "file:dist/a.html"}),
        ),
        step(
            "take",
            json!({"mid": "$MID:bench", "url": "file:dist/b.html", "lang": "en"}),
        ),
        step(
            "take",
            json!({"mid": "$MID:plain", "url": "file:index.html"}),
        ),
        step("product", json!({"mid": "$MID:game"})),
        step("product", json!({"mid": "$MID:bench"})),
        step("meta", json!({})),
        step(
            "steps",
            json!({"steps": [
                {"tool": "matters", "args": {}},
                {"tool": "matter", "args": {"id": "$MID:game"}},
                {"tool": "pages", "args": {"id": "m-unknown"}},
                {"tool": "pages", "args": {"id": 5}},
                {"tool": "search", "args": {"terms": ["a", "b"]}},
                {"tool": "search", "args": {"terms": "ab"}},
                {"tool": "remembered", "args": {"q": "  git "}},
                {"tool": "remembered", "args": {"q": "q".repeat(100)}},
                {"tool": "x"},
                {"tool": "y", "args": null},
            ]}),
        ),
        step(
            "steps",
            json!({"steps": [{"tool": "pages", "args": {"id": ["unhashable"]}}]}),
        ),
        step("steps", json!({"steps": [{"args": {}}]})),
        // (fixed in 0.45.1: a number among the terms searched for is read as its text, where the Python raised
        // TypeError; that step is no longer compared: held by tests/bot.rs,
        // fixed_a_number_among_the_terms_searched_for_is_read_as_its_text)
    ];
    // (the bot's reading: the agent looks and answers; fails; runs on each source)
    let show = json!({"kind": "show", "card": "product", "matter": "$MID:game", "url": "file:dist/index.html", "why": "一壶千年就是 touhu", "note": "在桌面的卡片里打开了"});
    p.extend([
        set(json!({"script": {"calls": [["matters", {}], ["pages", {"id": "$MID:game"}], ["nope", {}]], "answer": format!("Looked.\n{show}")}})),
        step("read", json!({"text": "在控制台打开新做的一壶千年的游戏"})),
        set(json!({"script": {"calls": [["pages", {"id": "$MID:game"}]], "answer": json!({"kind": "show", "card": "product", "matter": "$MID:game", "url": "http://evil.example/"}).to_string()}})),
        step("read", json!({"text": "打开一壶千年"})),
        set(json!({"script": {"calls": [], "answer": json!({"kind": "say", "matter": "m-hidden", "note": "x"}).to_string()}})),
        step("read", json!({"text": "tell the hidden one"})),
        set(json!({"script": {"calls": [["matters", {}]], "raise": ["RuntimeError", "Not logged in"]}})),
        step("read", json!({"text": "maybe a dark mode"})),
        set(json!({"script": {"calls": [], "answer": "no json at all"}})),
        step("read", json!({"text": "x".repeat(4100)})),
        step("read", json!({"text": "via an address", "m": {"source": "api", "url": "http://127.0.0.1:9/v1", "model": "m-1"}})),
        step("read", json!({"text": "by another's key", "m": {"source": "api", "url": "http://127.0.0.1:9/v1/", "key_of": "other", "key_env": "MADE_UP_KEY"}})),
        step("read", json!({"text": "by the environment's", "m": {"source": "api", "key_of": "nokey", "key_env": "MADE_UP_KEY"}})),
        step("read", json!({"text": "a key given", "m": {"source": "api"}, "key": "k-given"})),
        step("read", json!({"text": "an empty key given", "m": {"source": "api"}, "key": ""})),
        step("read", json!({"text": "on pi", "m": {"source": "pi"}})),
        step("read", json!({"text": "on pi", "m": {"source": "pi"}, "lang": "en"})),
        step("read", json!({"text": "on nothing", "m": {"source": "made-up"}})),
        step("read", json!({"text": "on a number", "m": {"source": 5}})),
        step("read", json!({"text": "on codex", "m": {"source": "codex", "model": "gpt-x"}})),
        set(json!({"login": "made-up-token"})),
        step("read", json!({"text": "signed in"})),
        step("read", json!({"text": "codex, no sign-in handed", "m": {"source": "codex"}})),
        set(json!({"login": null, "cfg": {"work_lang": "en", "port": "7801"}})),
        step("read", json!({"text": "in English"})),
        set(json!({"cfg": {"work_lang": "fr", "port": null}})),
        step("read", json!({"text": "a language there is none of"})),
        set(json!({"cfg": {"work_lang": "zh", "port": 7799}})),
        step("job", json!({"role": "bot", "prompt": "p", "names": ["matters"], "steps": 3, "timeout": 20, "m": {}})),
        step("job", json!({"role": "bot", "prompt": "p", "m": {"model": "no source"}})),
        step("job", json!({"role": "summary", "prompt": "p"})),
        step("job", json!({"role": "report", "prompt": "p"})),
        // (the action models_test)
        set(json!({"script": {"calls": [["matters", {}]], "answer": "  3 matters, listed in a line much longer than forty characters  "}})),
        step("test", json!({"body": {"role": "bot", "source": "claude", "model": "haiku"}})),
        step("test", json!({"body": {"role": "bot", "source": "claude", "model": "haiku"}, "lang": "en"})),
        set(json!({"script": {"calls": [], "answer": " I did not look "}})),
        step("test", json!({"body": {"role": "bot", "source": "codex"}})),
        step("test", json!({"body": {"role": "bot", "source": "codex"}, "lang": "en"})),
        set(json!({"script": {"calls": [], "raise": ["RuntimeError", "y".repeat(400)]}})),
        step("test", json!({"body": {"role": "bot", "source": "api", "url": "http://127.0.0.1:9/v1", "model": "m", "key": "k-typed"}})),
        step("test", json!({"body": {"role": "bot", "source": "pi"}})),
        step("test", json!({"body": {"role": "bot", "source": "api", "url": "ftp://x", "model": "m"}, "lang": "en"})),
        set(json!({"answer": {"say": "  好的，这是一段比四十个字还要长很多很多很多很多很多很多很多很多的回答  "}})),
        step("test", json!({"body": {"role": "summary", "source": "api", "url": "http://127.0.0.1:9/v1", "model": "m", "key": "k-typed", "key_env": " ENV "}})),
        step("test", json!({"body": {"role": "assist", "source": "claude", "model": "sonnet", "key": "已设置"}})),
        set(json!({"answer": {"raise": ["TimeoutError", "timed out"]}})),
        step("test", json!({"body": {"role": "report", "source": "codex"}, "lang": "en"})),
        step("test", json!({"body": {"role": "nonsense"}})),
        step("test", json!({"body": {"role": "summary"}, "lang": "en"})),
        // (what a folder is, and where what it makes can be seen)
        step("about", json!({"folder": game})),
        step("about", json!({"folder": game, "most": 10})),
        step("about", json!({"folder": "$ROOT/bench"})),
        step("about", json!({"folder": "$ROOT/plain"})),
        step("about", json!({"folder": "$ROOT/home/code/inhome"})),
        step("about", json!({"folder": "$ROOT/nothing"})),
    ]);
    for d in [
        "fence",
        "notitle",
        "pkg",
        "pkgbad",
        "pkgnone",
        "emptythenpkg",
        "lower",
        "long",
        "badutf8",
        "onlytitle",
        "crlf",
        "adir",
    ] {
        p.push(step(
            "about",
            json!({"folder": format!("$ROOT/readmes/{d}")}),
        ));
    }
    p.extend([
        step(
            "about",
            json!({"folder": "$ROOT/readmes/long", "most": 900}),
        ),
        step("about", json!({"folder": "$ROOT/readmes/long", "most": 1})),
        step("about", json!({"folder": "$ROOT/readmes/long", "most": 0})),
    ]);
    for f in ["game", "bench", "plain", "readmes", "nothing", "game/dist"] {
        p.push(step("built", json!({"folder": format!("$ROOT/{f}")})));
        p.push(step("mentioned", json!({"folder": format!("$ROOT/{f}")})));
        p.push(step("servers", json!({"folder": format!("$ROOT/{f}")})));
    }
    for u in [
        "http://localhost:5180",
        "http://localhost",
        "http://127.0.0.1:6001/x",
        "http://[::1]:7002/a",
        "http://[::1",
        "http://x:99999",
        "http://x:0",
        "http://localhost:1",
    ] {
        p.push(step("listens", json!({"url": u})));
    }
    p
}

/// '$ROOT' is the folder both sides stand in; '$KEY:<folder>' amail's key of a repository's tasks; '$MID:<folder>'
/// the matter of a repository (put in by this side for both: the Python makes the same id).
fn sub(v: &Value, root: &str) -> Value {
    match v {
        Value::String(s) => {
            if let Some(f) = s.strip_prefix("$KEY:") {
                json!(sturnus_mail::key_of(
                    "p",
                    &py::pjoin(&format!("{root}/{f}"), ".git")
                ))
            } else if let Some(f) = s.strip_prefix("$MID:") {
                json!(Matters::mid("repo", &format!("{root}/{f}")))
            } else {
                json!(s.replace("$ROOT", root))
            }
        }
        Value::Array(a) => Value::Array(a.iter().map(|x| sub(x, root)).collect()),
        Value::Object(o) => Value::Object(
            o.iter()
                .map(|(k, x)| {
                    (
                        sub(&json!(k), root).as_str().unwrap().to_string(),
                        sub(x, root),
                    )
                })
                .collect(),
        ),
        v => v.clone(),
    }
}

/// The moment each call of a tool was made, named alike (the agents' layer takes it from the machine's clock).
fn alike(mut v: Value) -> Value {
    fn walk(v: &mut Value) {
        match v {
            Value::Object(o) => {
                if o.contains_key("tool") && o.contains_key("out") && o.contains_key("at") {
                    o.insert("at".into(), json!(0));
                }
                for x in o.values_mut() {
                    walk(x);
                }
            }
            Value::Array(a) => a.iter_mut().for_each(walk),
            _ => {}
        }
    }
    walk(&mut v);
    v
}

/// This side: the bot's part on its own copy of the record, the same made-up world.
fn rust_side(root: &Path, plan: &[Value]) -> Vec<Value> {
    let r = root.to_string_lossy().into_owned();
    let cfg = Arc::new(Config::load_at(&root.join("conf/config.json")));
    let book = Arc::new(Book::new(Some(&root.join("state/rs.db"))).unwrap());
    let roots = Arc::new(Roots::new(Some(&r), &[]));
    let record = Arc::new(
        Matters::new(
            book.clone(),
            Some(roots),
            None,
            Some(Box::new(|root: &str| {
                sturnus_mail::key_of("p", &py::pjoin(root, ".git"))
            })),
        )
        .unwrap(),
    );
    record.settle().unwrap();
    let machine = Machine::new(root.join("look"));
    *lock(&machine.clock) = Some(CLOCK);
    *lock(&machine.environ) = [("MADE_UP_KEY".to_string(), "k-from-env".to_string())].into();
    let looked = Arc::new(Looked {
        record: record.clone(),
        live: Mutex::default(),
        tasks: Mutex::default(),
        remembered: Remembered::new(Some(&format!("{r}/claude")), Some(&format!("{r}/codex"))),
        clock: machine.clock.clone(),
    });
    let (sessions, model) = (Arc::new(Sessions::default()), Arc::new(Model::default()));
    // (the agent: the plan's script calls the tools it was given, then answers, or fails)
    let script: Arc<Mutex<Value>> = Arc::default();
    let sc = script.clone();
    machine.script(move |job, call| {
        let s = lock(&sc).clone();
        let _ = job;
        for c in s["calls"].as_array().into_iter().flatten() {
            call(c[0].as_str().unwrap(), c[1].clone());
        }
        if let Some(e) = s.get("raise") {
            return Err(py::raise(e[0].as_str().unwrap(), e[1].as_str().unwrap()));
        }
        Ok(py::text(&s["answer"]))
    });
    let mut world = machine.world();
    // (the job as the Python's recorder writes it: no `here`, which differs by design)
    let jobs: Arc<Mutex<Vec<Value>>> = Arc::default();
    let (inner, j) = (world.run.clone(), jobs.clone());
    world.run = Arc::new(move |source, job, runs, deck, here, cwd, env| {
        lock(&j).push(json!({
            "source": source, "prompt": job.prompt, "tools": job.tools.iter().map(|t| t.spec()).collect::<Vec<_>>(),
            "model": job.model, "timeout": job.timeout, "steps": job.steps, "key": job.key, "url": job.url, "deck": deck,
            "cwd": cwd.to_string_lossy(),
            "env": env.map(|e| e.iter().map(|(k, v)| json!([k, v])).collect::<Vec<_>>()),
        }));
        inner(source, job, runs, deck, here, cwd, env)
    });
    let bot = Bot::new(bot::With {
        cfg: cfg.clone(),
        model: model.clone(),
        book: book.clone(),
        sessions: sessions.clone(),
        summaries: Arc::new(Summaries),
        matters: looked.clone() as Arc<dyn api::Matters>,
        world: world.clone(),
        here: vec!["/made/up/sturnus".into(), "agent-mcp".into()],
    });
    let raised =
        |e: anyhow::Error| json!({"raise": [sturnus_store::py::name_of(&e), py::str_of(&e)]});
    let objs = |v: Vec<api::Obj>| Value::Array(v.into_iter().map(Value::Object).collect());
    let mut out = Vec::new();
    for step in plan {
        let step = sub(step, &r);
        if let Some(s) = step.get("set") {
            if let Some(v) = s.get("live") {
                *lock(&looked.live) = obj(v.clone());
            }
            if let Some(v) = s.get("tasks") {
                *lock(&looked.tasks) = v.as_array().unwrap().clone();
            }
            if let Some(v) = s.get("state") {
                *lock(&sessions.state) = obj(v.clone());
            }
            if let Some(v) = s.get("listening") {
                *lock(&machine.listening) = v
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|x| (x[0].as_i64().unwrap(), x[1].as_i64().unwrap()))
                    .collect();
            }
            if let Some(v) = s.get("cwd") {
                *lock(&machine.cwd) = v
                    .as_object()
                    .unwrap()
                    .iter()
                    .map(|(k, x)| (k.parse().unwrap(), py::text(x)))
                    .collect();
            }
            if let Some(v) = s.get("args") {
                *lock(&machine.args) = v
                    .as_object()
                    .unwrap()
                    .iter()
                    .map(|(k, x)| {
                        (
                            k.parse().unwrap(),
                            x.as_array().unwrap().iter().map(py::text).collect(),
                        )
                    })
                    .collect::<HashMap<i64, Vec<String>>>();
            }
            if let Some(v) = s.get("probe") {
                *lock(&machine.probe) = v
                    .as_object()
                    .unwrap()
                    .iter()
                    .map(|(k, x)| (k.clone(), obj(x.clone())))
                    .collect();
            }
            if let Some(v) = s.get("login") {
                *lock(&machine.login) = v.as_str().map(str::to_string);
            }
            if let Some(v) = s.get("script") {
                *lock(&script) = v.clone();
            }
            if let Some(v) = s.get("answer") {
                let a = v.clone();
                model.set(move |_, _| match a.get("raise") {
                    Some(e) => Err(py::raise(e[0].as_str().unwrap(), e[1].as_str().unwrap())),
                    None => Ok(py::text(&a["say"])),
                });
            }
            if let Some(v) = s.get("cfg") {
                cfg.hold(obj(v.clone()));
            }
            out.push(Value::Null);
            continue;
        }
        let lang = if step.get("lang") == Some(&json!("en")) {
            Lang::En
        } else {
            Lang::Zh
        };
        let (jobs_before, asked_before) = (lock(&jobs).len(), lock(&model.asked).len());
        let args = obj(step.get("args").cloned().unwrap_or(json!({})));
        let s = |k: &str| py::text(&step[k]);
        let got: Value = with_lang(Some(lang), || {
            let r: anyhow::Result<Value> = (|| {
                Ok(match step["do"].as_str().unwrap() {
                    "look" => match s("tool").as_str() {
                        "sessions" => json!(bot.look_sessions(&args)),
                        tool => json!(bot.look(tool, &args)?),
                    },
                    "tool" => {
                        let tools = bot.tools(None);
                        let t = tools.iter().find(|t| t.name == s("tool")).unwrap();
                        json!((t.run.as_ref().unwrap())(&args)?)
                    }
                    "tools" => {
                        let names: Option<Vec<String>> = step
                            .get("names")
                            .and_then(Value::as_array)
                            .map(|a| a.iter().map(py::text).collect());
                        let names: Option<Vec<&str>> = names
                            .as_ref()
                            .map(|n| n.iter().map(String::as_str).collect());
                        json!(
                            bot.tools(names.as_deref())
                                .iter()
                                .map(|t| t.spec())
                                .collect::<Vec<_>>()
                        )
                    }
                    "found" => objs(bot.found_pages(&s("mid"))?),
                    "take" => json!(bot.product_found(&s("mid"), &s("url"))?),
                    "steps" => objs(bot.steps_said(step["steps"].as_array().unwrap())?),
                    "read" => {
                        let m = step.get("m").and_then(Value::as_object);
                        let key = step.get("key").and_then(Value::as_str);
                        let (j, steps) = bot.bot_read(&s("text"), m, key)?;
                        json!([j, steps])
                    }
                    "job" => {
                        let names: Option<Vec<String>> = step
                            .get("names")
                            .and_then(Value::as_array)
                            .map(|a| a.iter().map(py::text).collect());
                        let names: Option<Vec<&str>> = names
                            .as_ref()
                            .map(|n| n.iter().map(String::as_str).collect());
                        let m = step.get("m").and_then(Value::as_object);
                        let (text, steps) = bot.run_job(
                            &s("role"),
                            &s("prompt"),
                            bot.tools(names.as_deref()),
                            step.get("steps").and_then(Value::as_i64).unwrap_or(10),
                            step.get("timeout").and_then(Value::as_f64).unwrap_or(150.0),
                            m,
                            step.get("key").and_then(Value::as_str),
                        )?;
                        json!([text, steps.iter().map(|x| x.to_value()).collect::<Vec<_>>()])
                    }
                    "test" => {
                        let d = bot.models_test(&obj(step["body"].clone()))?;
                        p22::stand::said(&d)
                    }
                    "about" => json!(bot.folder_about(
                        &s("folder"),
                        step.get("most").and_then(Value::as_u64).unwrap_or(200) as usize
                    )),
                    "built" => json!(bot::built_pages(&s("folder"))),
                    "mentioned" => json!(bot::mentioned_addresses(&s("folder"))),
                    "servers" => json!(bot::servers_in(&world, &s("folder"))),
                    "listens" => json!(bot::listens(&world, &s("url"))),
                    "product" => record.product(&s("mid"))?.unwrap_or(Value::Null),
                    "meta" => book
                        .meta("shelf", None)?
                        .map_or(Value::Null, |m| py::loads(&m).unwrap()),
                    other => panic!("no step {other}"),
                })
            })();
            r.unwrap_or_else(raised)
        });
        let jobs_now = lock(&jobs)[jobs_before..].to_vec();
        let asked_now: Vec<Value> = lock(&model.asked)[asked_before..]
            .iter()
            .map(|(role, prompt, m, key)| json!([role, prompt, m, key]))
            .collect();
        out.push(alike(
            json!({"r": got, "jobs": jobs_now, "asked": asked_now}),
        ));
    }
    bot.shelf.close();
    out
}

#[test]
fn the_bot_s_part_is_the_python_s_step_by_step() {
    let _one = serial();
    let (_tmp, root) = p22::root("cross");
    folders(&root);
    let r = root.to_string_lossy().into_owned();
    let mut env = EnvGuard::new();
    let vars = [
        ("HOME", format!("{r}/home")),
        ("STURNUS_CONF", format!("{r}/conf/config.json")),
        ("STURNUS_CACHE", format!("{r}/cache")),
        ("AMAIL_HOME", format!("{r}/mail")),
        ("STURNUS_TASKS", format!("{r}/tasks.db")),
        ("AMAIL_CLAUDE_SESSIONS", format!("{r}/none")),
        ("CLAUDE_CONFIG_DIR", format!("{r}/claude")),
        ("CODEX_HOME", format!("{r}/codex")),
    ];
    for (k, v) in &vars {
        env.set(k, v);
    }
    let mut py_env: Vec<(&str, String)> = vars.iter().map(|(k, v)| (*k, v.clone())).collect();
    py_env.extend([
        ("ROOT", r.clone()),
        ("CLOCK", format!("{CLOCK}")),
        ("STURNUS_DRY", "1".into()),
        ("MADE_UP_KEY", "k-from-env".into()),
        ("PATH", "/usr/bin:/bin".into()),
    ]);
    std::fs::create_dir_all(root.join("state")).unwrap();
    // (the record both sides start from, made by the Python)
    let seed = root.join("state/seed.db");
    python(
        &root,
        p22::side::SIDE,
        &["seed", &seed.to_string_lossy()],
        &py_env,
    );
    for x in ["", "-wal", "-shm"] {
        let from = root.join(format!("state/seed.db{x}"));
        if from.exists() {
            std::fs::copy(&from, root.join(format!("state/py.db{x}"))).unwrap();
            std::fs::copy(&from, root.join(format!("state/rs.db{x}"))).unwrap();
        }
    }
    // (the plan, with each repository's matter named by its id, inside any text too)
    let re = regex::Regex::new(r"\$MID:([A-Za-z0-9_/.-]+)").unwrap();
    fn mids(v: &Value, re: &regex::Regex, r: &str) -> Value {
        match v {
            Value::String(s) => json!(re.replace_all(s, |c: &regex::Captures| {
                Matters::mid("repo", &format!("{r}/{}", &c[1]))
            })),
            Value::Array(a) => Value::Array(a.iter().map(|x| mids(x, re, r)).collect()),
            Value::Object(o) => {
                Value::Object(o.iter().map(|(k, x)| (k.clone(), mids(x, re, r))).collect())
            }
            v => v.clone(),
        }
    }
    let plan: Vec<Value> = plan().iter().map(|s| mids(s, &re, &r)).collect();
    let plan_file = root.join("plan.json");
    std::fs::write(&plan_file, py::dumps(&json!(plan), false)).unwrap();
    let py_file = root.join("python.json");
    python(
        &root,
        p22::side::SIDE,
        &[
            "run",
            &plan_file.to_string_lossy(),
            &py_file.to_string_lossy(),
        ],
        &py_env,
    );
    let py_side: Value = alike(py::loads(&std::fs::read_to_string(&py_file).unwrap()).unwrap());
    let rust = rust_side(&root, &plan);
    same(&plan, &py::dumps(&py_side, false), &rust);
    // (the measure reaches what it is meant to: a page served on the shelf, a judging read, a job on each source)
    let all = py::dumps(&py_side, false);
    for want in [
        "打包的页面（dist/index.html）",
        "Built page (dist/b.html)",
        "\"kind\": \"show\"",
        "Not logged in",
        "made-up-token",
        "k-from-env",
        "k-other",
        "k-kept",
        "一壶千年（工作标题）: 投壶",
        "Commits since the last release (v0.1):",
        "- more after the release",
        "~/code/inhome",
        "- rule (claude): Copyright: Use one line.",
        "- rule (claude, proj): A fact: something remembered about git",
        "- decided by the person in touhu: keep Three.js",
        "Port 5180 here",
        "本机 80 端口",
        "Invalid IPv6 URL",
        "Works (0.0 s, 1 tool call(s)): 3 matters",
    ] {
        assert!(all.contains(want), "the plan does not reach {want:?}");
    }
}

/// The shelf on the wire: the Python's `Shelf` and this one serve the same folder (each on a record of its own, so on
/// the same port, one after the other), are sent the same raw requests, and answer byte for byte the same; the
/// `Date` header is named alike (it says when).
#[test]
fn the_shelf_answers_as_the_python_s_on_the_wire() {
    use std::io::{Read, Write};
    let _one = serial();
    let (_tmp, root) = p22::root("shelfwire");
    let r = root.to_string_lossy().into_owned();
    let site = root.join("site");
    for (f, text) in [
        ("index.html", "<title>the shelf</title>".to_string()),
        ("sub/index.html", "<title>sub</title>".into()),
        ("app.js", "let x = 1;".into()),
        ("data.json", "{}".into()),
        ("pic.PNG", "png".into()),
        ("font.woff2", "w".into()),
        ("a.tar.gz", "gz".into()),
        ("b.svgz", "z".into()),
        ("noext", "n".into()),
        ("x.made-up", "m".into()),
        ("a b.html", "<p>a b</p>".into()),
        ("一壶.html", "<p>壶</p>".into()),
        ("big.bin", "0123456789abcdef".repeat(20_000)),
        ("index.htm", "<p>htm</p>".into()),
        ("only-htm/index.htm", "<p>htm only</p>".into()),
    ] {
        write(&site, f, text);
    }
    std::fs::create_dir_all(site.join("empty")).unwrap();
    write(&root, "secret.txt", "not to be served");
    std::os::unix::fs::symlink(root.join("secret.txt"), site.join("leak.txt")).unwrap();
    // (the files' time, fixed: what Last-Modified says and If-Modified-Since is held to)
    for e in walk(&site) {
        let t = std::ffi::CString::new(e.to_string_lossy().into_owned()).unwrap();
        let times = [libc::timespec {
            tv_sec: 1_795_000_000,
            tv_nsec: 0,
        }; 2];
        // SAFETY: utimensat reads the path and the two times given.
        unsafe {
            libc::utimensat(
                libc::AT_FDCWD,
                t.as_ptr(),
                times.as_ptr(),
                libc::AT_SYMLINK_NOFOLLOW,
            )
        };
    }
    let h = "Host: 127.0.0.1:{port}\r\n";
    let long = "x".repeat(70_000);
    let many: String = (0..101).map(|i| format!("X-{i}: y\r\n")).collect();
    let mut reqs: Vec<String> = [
        format!("GET /index.html HTTP/1.1\r\n{h}\r\n"),
        "HEAD /index.html HTTP/1.0\r\nHost: localhost:{port}\r\n\r\n".into(),
        "GET / HTTP/1.1\r\nHost: [::1]:{port}\r\n\r\n".into(),
        "GET /index.html HTTP/1.1\r\nHost: LOCALHOST:{port}\r\n\r\n".into(),
        "GET /index.html HTTP/1.1\r\nHost: evil.example\r\n\r\n".into(),
        "GET /index.html HTTP/1.1\r\n\r\n".into(),
        format!("GET /index.html HTTP/1.1\r\n{h}Host: evil.example\r\n\r\n"),
        "GET /index.html HTTP/1.1\r\nHost: evil.example\r\nHost: 127.0.0.1:{port}\r\n\r\n".into(),
        format!("GET /leak.txt HTTP/1.1\r\n{h}\r\n"),
        format!("GET /../secret.txt HTTP/1.1\r\n{h}\r\n"),
        format!("GET /%2e%2e/secret.txt HTTP/1.1\r\n{h}\r\n"),
        format!("GET /sub HTTP/1.1\r\n{h}\r\n"),
        format!("GET /sub?x=1#f HTTP/1.1\r\n{h}\r\n"),
        format!("HEAD /sub HTTP/1.1\r\n{h}\r\n"),
        format!("GET /sub/ HTTP/1.1\r\n{h}\r\n"),
        format!("GET /sub/./../sub/ HTTP/1.1\r\n{h}\r\n"),
        format!("GET /empty/ HTTP/1.1\r\n{h}\r\n"),
        format!("GET /empty HTTP/1.1\r\n{h}\r\n"),
        format!("GET /only-htm/ HTTP/1.1\r\n{h}\r\n"),
        format!("GET /index.html/ HTTP/1.1\r\n{h}\r\n"),
        format!("GET /nothing.html HTTP/1.1\r\n{h}\r\n"),
        format!("HEAD /nothing.html HTTP/1.1\r\n{h}\r\n"),
        format!("GET /index.html?x=1 HTTP/1.1\r\n{h}\r\n"),
        format!("GET //index.html HTTP/1.1\r\n{h}\r\n"),
        format!("GET /%ED%A0%80 HTTP/1.1\r\n{h}\r\n"),
        format!("GET /%ff HTTP/1.1\r\n{h}\r\n"),
        format!("GET /a%20b.html HTTP/1.1\r\n{h}\r\n"),
        format!("GET /%E4%B8%80%E5%A3%B6.html HTTP/1.1\r\n{h}\r\n"),
        format!("GET /big.bin HTTP/1.1\r\n{h}\r\n"),
        format!("POST /index.html HTTP/1.1\r\n{h}Content-Length: 2\r\n\r\nab"),
        format!("PUT /index.html HTTP/1.1\r\n{h}\r\n"),
        format!("GET /index.html HTTP/2.0\r\n{h}\r\n"),
        format!("GET /index.html HTTP/x\r\n{h}\r\n"),
        format!("GET /index.html HTTP/1.1.1\r\n{h}\r\n"),
        "GET /index.html\r\n".into(),
        "POST /index.html\r\n".into(),
        format!("GET a b c HTTP/1.1\r\n{h}\r\n"),
        "\r\n".into(),
        "".into(),
        format!("GET /index.html HTTP/1.1\r\n{h}If-Modified-Since: Thu, 04 Dec 2026 10:00:00 GMT\r\n\r\n"),
        format!("GET /index.html HTTP/1.1\r\n{h}If-Modified-Since: Thu, 01 Jan 2026 10:00:00 GMT\r\n\r\n"),
        format!("GET /index.html HTTP/1.1\r\n{h}If-Modified-Since: Thu, 04 Dec 2026 10:00:00 +0100\r\n\r\n"),
        format!("GET /index.html HTTP/1.1\r\n{h}If-Modified-Since: Thu, 04 Dec 2026 10:00:00\r\n\r\n"),
        format!("GET /index.html HTTP/1.1\r\n{h}If-Modified-Since: Thu, 04 Dec 2026 10:00:00 GMT\r\nIf-None-Match: \"x\"\r\n\r\n"),
        format!("GET /index.html HTTP/1.1\r\n{h}If-Modified-Since: nonsense\r\n\r\n"),
        // (the file's own time, to the second: not modified since)
        format!("GET /index.html HTTP/1.1\r\n{h}If-Modified-Since: Wed, 18 Nov 2026 11:06:40 GMT\r\n\r\n"),
        format!("GET /index.html HTTP/1.1\r\n{h}If-Modified-Since: Wed, 18 Nov 2026 11:06:39 -0000\r\n\r\n"),
        format!("GET /index.html HTTP/1.1\r\n{h}If-Modified-Since: 04 Dec 2026 1.2.3.4 GMT\r\n\r\n"),
        format!("GET /index.html HTTP/1.1\r\n{h}If-Modified-Since: \r\n\r\n"),
        format!("GET /index.html HTTP/1.1\r\n{h}X-Long: {long}\r\n\r\n"),
        format!("GET /index.html HTTP/1.1\r\n{h}{many}\r\n"),
        format!("GET /{long} HTTP/1.1\r\n{h}\r\n"),
        format!("GET /index.html HTTP/1.1\r\n{h}Expect: 100-continue\r\n\r\n"),
        format!("GET /index.html HTTP/1.1\r\n{h}Connection: keep-alive\r\n\r\nGET /app.js HTTP/1.1\r\n{h}\r\n"),
        format!("GET /index.html HTTP/1.1\n{h}\n"),
    ]
    .into_iter()
    .collect();
    for f in [
        "app.js",
        "data.json",
        "pic.PNG",
        "font.woff2",
        "a.tar.gz",
        "b.svgz",
        "noext",
        "x.made-up",
        "index.htm",
    ] {
        reqs.push(format!("GET /{f} HTTP/1.1\r\n{h}\r\n"));
    }
    let reqs_file = root.join("requests.json");
    std::fs::write(&reqs_file, py::dumps(&json!(reqs), false)).unwrap();
    let out_file = root.join("python.json");
    python(
        &root,
        p22::side::SHELF_SIDE,
        &[
            &format!("{r}/py.db"),
            &site.to_string_lossy(),
            &reqs_file.to_string_lossy(),
            &out_file.to_string_lossy(),
        ],
        &[
            ("HOME", format!("{r}/home")),
            ("STURNUS_CONF", format!("{r}/conf/config.json")),
            ("STURNUS_CACHE", format!("{r}/cache")),
            ("AMAIL_HOME", format!("{r}/mail")),
            ("STURNUS_DRY", "1".into()),
            ("PATH", "/usr/bin:/bin".into()),
        ],
    );
    let py_side: Value =
        serde_json::from_str(&std::fs::read_to_string(&out_file).unwrap()).unwrap();
    let book = Arc::new(Book::new(Some(&root.join("rs.db"))).unwrap());
    let shelf = bot::Shelf::new(book);
    let port = shelf.serve(&site.to_string_lossy()).unwrap().unwrap();
    assert_eq!(json!(port), py_side["port"], "both on the same port");
    let mut rust = Vec::new();
    for raw in &reqs {
        let raw = raw.replace("{port}", &port.to_string());
        let mut c = std::net::TcpStream::connect(("127.0.0.1", port as u16)).unwrap();
        c.set_read_timeout(Some(std::time::Duration::from_secs(20)))
            .unwrap();
        c.write_all(&raw.chars().map(|ch| ch as u8).collect::<Vec<u8>>())
            .unwrap();
        c.shutdown(std::net::Shutdown::Write).unwrap();
        let mut data = Vec::new();
        let _ = c.read_to_end(&mut data);
        rust.push(data.iter().map(|&b| b as char).collect::<String>());
    }
    shelf.close();
    let date = regex::Regex::new(r"\r\nDate: [^\r\n]*\r\n").unwrap();
    let alike = |s: &str| date.replace(s, "\r\nDate: (when)\r\n").into_owned();
    // (fixed in 0.45.1: the shelf names itself by this program and its version, where a Python named its library and
    // its own version, and an error page names a code by its words, where Python 3.9 wrote its enum: both levelled in
    // the Python's answers, the rest of them compared. Held by tests/bot.rs,
    // fixed_the_shelf_names_itself_and_its_codes_as_the_proxy_does)
    let server = regex::Regex::new(r"\r\nServer: SimpleHTTP/0\.6 Python/[0-9.]+\r\n").unwrap();
    let named = format!("\r\nServer: {}\r\n", bot::shelf::SERVER);
    let python_s = |s: &str| by_its_words(&server.replace(&alike(s), named.as_str())).into_owned();
    // Where the Pythons part among themselves the Rust does as the better of them, and the Python at hand may be the
    // other one, which says nothing at all: (what marks the request, the request whose answer the Rust's is to be)
    let parted = [
        // (`realpath` of a name no file can have: 3.9.6 goes on to "not found"; a later one, 3.9.25, raises)
        ("GET /%ED%A0%80 ", "GET /nothing.html "),
        // (a time cut by dots into four: 3.9.6's `_parsedate_tz` raises; a later one takes it for no date)
        (
            "1.2.3.4 GMT",
            "GET /index.html HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n",
        ),
    ];
    let at = |mark: &str| {
        let found: Vec<usize> = (0..reqs.len())
            .filter(|&i| reqs[i].contains(mark))
            .collect();
        assert!(!found.is_empty(), "no request holds {mark:?}");
        found[0]
    };
    let mut lone = std::collections::HashSet::new();
    for (mark, as_of) in parted {
        let (i, j) = (at(mark), at(as_of));
        assert!(!rust[i].is_empty(), "{mark:?}: nothing said");
        assert_eq!(
            alike(&rust[i]),
            alike(&rust[j]),
            "{mark:?} is answered as {as_of:?}"
        );
        lone.insert(i);
    }
    // (fixed in 0.45.1: the shelf takes a request of HTTP/1 only, and every refusal has a status line, where the
    // Python's library answers these five with a page and no status line or headers. They are not compared; each is
    // seen to be answered with a status line here and with none by the Python. Held by tests/bot.rs,
    // fixed_the_shelf_takes_only_http_1_and_every_refusal_has_a_status_line)
    let fixed = [
        "GET /index.html HTTP/2.0\r\n",
        "GET /index.html HTTP/x\r\n",
        "GET /index.html HTTP/1.1.1\r\n",
        "GET /index.html\r\n",
        "POST /index.html\r\n",
    ];
    for mark in fixed {
        let n = reqs.iter().filter(|r| r.starts_with(mark)).count();
        assert_eq!(n, 1, "{mark:?} marks {n} requests");
    }
    let mut differ = vec![];
    for (i, (want, got)) in py_side["answers"]
        .as_array()
        .unwrap()
        .iter()
        .zip(&rust)
        .enumerate()
    {
        let (want, got) = (python_s(want.as_str().unwrap()), alike(got));
        if want.is_empty() && lone.contains(&i) {
            continue;
        }
        if fixed.iter().any(|mark| reqs[i].starts_with(mark)) {
            assert!(
                got.starts_with("HTTP/1.0 ") && !want.starts_with("HTTP/1.0 "),
                "request {i} is no longer apart: {want:?} / {got:?}"
            );
            continue;
        }
        if want != got {
            differ.push(format!(
                "request {i} {:?}:\n  python: {:?}\n  rust:   {:?}",
                reqs[i].chars().take(120).collect::<String>(),
                want.chars().take(700).collect::<String>(),
                got.chars().take(700).collect::<String>()
            ));
        }
    }
    assert!(
        differ.is_empty(),
        "{} answers differ:\n{}",
        differ.len(),
        differ.join("\n")
    );
    // (the measure reaches what it is meant to)
    let all: String = rust.join("\n");
    for want in [
        "HTTP/1.0 200 OK\r\n",
        "HTTP/1.0 301 Moved Permanently\r\n",
        "HTTP/1.0 304 Not Modified\r\n",
        "HTTP/1.0 403 Forbidden\r\n",
        "HTTP/1.0 404 File not found\r\n",
        "HTTP/1.0 404 Not Found\r\n",
        "HTTP/1.0 501 Unsupported method ('POST')\r\n",
        // (said before the request's version is taken: as to HTTP/0.9, the page alone)
        "<p>Message: Invalid HTTP version (2.0).</p>",
        "HTTP/1.0 431 Line too long\r\n",
        "HTTP/1.0 414 Request-URI Too Long\r\n",
        "Content-type: text/javascript\r\n",
        "Content-type: application/gzip\r\n",
        "Location: /sub/?x=1#f\r\n",
        "Server: Sturnus/",
        "Error code explanation: 403 - Request forbidden",
        "Error code explanation: Not Found - Nothing matches the given URI.",
    ] {
        assert!(all.contains(want), "no answer holds {want:?}");
    }
    assert_eq!(
        rust.iter().filter(|a| a.is_empty()).count(),
        2,
        "the empty line, and nothing at all"
    );
}

/// An answer of the Python's shelf with an error page's code said by its words, as the Rust says it since 0.45.1
/// (Python 3.9 wrote `str()` of its enum there, `HTTPStatus.NOT_FOUND`), and the length its head gives made the
/// page's again. Anything else as it is.
fn by_its_words(s: &str) -> std::borrow::Cow<'_, str> {
    let said = regex::Regex::new(r"Error code explanation: HTTPStatus\.([A-Z_]+) - ").unwrap();
    let Some(m) = said.captures(s) else {
        return s.into();
    };
    let words = match &m[1] {
        "BAD_REQUEST" => "Bad Request",
        "NOT_FOUND" => "Not Found",
        "REQUEST_URI_TOO_LONG" => "Request-URI Too Long",
        "REQUEST_HEADER_FIELDS_TOO_LARGE" => "Request Header Fields Too Large",
        "NOT_IMPLEMENTED" => "Not Implemented",
        "HTTP_VERSION_NOT_SUPPORTED" => "HTTP Version Not Supported",
        other => panic!("an error page of a code not known here: {other}"),
    };
    let was = format!("HTTPStatus.{}", &m[1]);
    let s = s.replacen(&was, words, 1);
    let length = regex::Regex::new(r"\r\nContent-Length: ([0-9]+)\r\n").unwrap();
    match length.captures(&s) {
        Some(l) => {
            let n: usize = l[1].parse().unwrap();
            let fixed = format!("\r\nContent-Length: {}\r\n", n + words.len() - was.len());
            s.replacen(&l[0], &fixed, 1).into()
        }
        None => s.into(),
    }
}

/// Every path under a folder, the folder's own first.
fn walk(dir: &Path) -> Vec<std::path::PathBuf> {
    let mut out = vec![dir.to_path_buf()];
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if e.file_type().unwrap().is_dir() {
            out.extend(walk(&p));
        } else {
            out.push(p);
        }
    }
    out
}
