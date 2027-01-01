//! The command line across the two programs. One record the Python makes (sessions in each state, archived ones, long
//! and wide titles, terminals in tmux, in Zellij and in no multiplexer, more than forty of them, what was said on some
//! days) is copied to two homes; in each, one command is run as a person types it: `python3 sturnus <command>` (its
//! `main`, in `commands_side.py`) and `commands::main` here, with the same settings and the same recorders in the
//! place of every program, terminal, launch, model, amail's tasks and the tailnet. What each printed, on either
//! stream, what it exited with, what it asked of the world and the files it left (the list `ls` keeps, the reports
//! written, the access file) are compared byte for byte, with the two homes, the moment of the run and a pairing code
//! named alike.
//!
//! It runs /usr/bin/python3 (3.9, the person's) on this tree's `sturnus`, with HOME and every folder the program
//! keeps things in pointed into a temporary folder. Nothing real is reached on either side.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::LazyLock;

use common::home;
use regex::Regex;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const PLAN_HEAD: &str = "一位开发者想在每周的回顾里";

fn python3() -> &'static str {
    if Path::new("/usr/bin/python3").exists() {
        "/usr/bin/python3"
    } else {
        "python3"
    }
}

/// The Python's side, run to its end in the home under ROOT: what it printed on stdout.
fn python(root: &Path, args: &[&str]) -> String {
    let mut cmd = Command::new(python3());
    cmd.arg("-I")
        .arg(common::here().join("tests/commands_side.py"))
        .arg(common::reference().join("sturnus"))
        .args(args)
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
        .env("HOME", root.join("home"))
        .env("STURNUS_CONF", root.join("conf/config.json"))
        .env("STURNUS_CACHE", root.join("cache"))
        .env("STURNUS_TASKS", root.join("state/tasks.db"))
        .env("AMAIL_HOME", root.join("mail"))
        .env("AMAIL_CLAUDE_SESSIONS", root.join("reg"))
        .env("ZELLIJ_SOCKET_DIR", root.join("zj"))
        .env("TMUX_TMPDIR", root.join("tm"))
        .env(
            "LOGNAME",
            sturnus_base::py::getuser().unwrap_or_else(|_| "user".into()),
        )
        .env("LANG", "en_US.UTF-8");
    if let Some(tz) = std::env::var_os("TZ") {
        cmd.env("TZ", tz);
    }
    // (under a heavy load macOS now and then ends a program as it is started, with nothing written: the kernel's log
    // says "killed, exiting with signal 9". That is the machine, not the measure: it is started again, twice at most)
    let mut tries = 0;
    loop {
        let got = cmd
            .output()
            .expect("python3 is needed: the Python program is the measure");
        use std::os::unix::process::ExitStatusExt;
        let ended_at_start =
            got.status.signal() == Some(9) && got.stdout.is_empty() && got.stderr.is_empty();
        if ended_at_start && tries < 2 {
            tries += 1;
            eprintln!("python3 was ended by the system as it started (signal 9): started again");
            continue;
        }
        assert!(
            got.status.success(),
            "python3 failed ({:?}):\n{}\n{}",
            got.status,
            String::from_utf8_lossy(&got.stderr),
            String::from_utf8_lossy(&got.stdout)
        );
        return String::from_utf8(got.stdout).unwrap();
    }
}

/// The record both sides are given, made once by the Python: (its folder, the ids of its sessions by their keys).
struct Made {
    _dir: tempfile::TempDir,
    base: PathBuf,
    ids: Value,
    /// (amail's tasks, as the reports are given them)
    tasks: Value,
}

static MADE: LazyLock<Made> = LazyLock::new(|| {
    let dir = tempfile::Builder::new()
        .prefix("sturnus-cli-")
        .tempdir()
        .unwrap();
    let base = dir.path().canonicalize().unwrap();
    let maker = base.join("maker");
    home(&maker);
    let said = python(
        &maker,
        &[
            "make",
            base.join("record.db").to_str().unwrap(),
            base.to_str().unwrap(),
        ],
    );
    let said: Value = serde_json::from_str(said.trim()).unwrap();
    Made {
        ids: said["ids"].clone(),
        tasks: said["tasks"].clone(),
        base,
        _dir: dir,
    }
});

fn id(key: &str) -> String {
    MADE.ids[key].as_str().unwrap().to_string()
}

fn sock(n: &str) -> String {
    MADE.base
        .join("socks")
        .join(n)
        .to_string_lossy()
        .into_owned()
}

/// What every plan has unless it says otherwise: the panes of the two tmux servers that run, a model's usual answer.
fn plan(more: Value) -> Value {
    let mut p = json!({
        "panes": {sock("a"): "%1\n%5\n", sock("b"): "%2\n%3\n"},
        "plan_head": PLAN_HEAD,
        "default": {"headline": "@label：发布了 0.9", "work": [{"thing": "发布", "project": "app", "did": ["发了 0.9"], "state": "done", "s": ["S1"]}],
                    "open": [{"what": "手机没验", "next": "装上试", "who": "me", "s": ["S1"]}], "lessons": ["先在副本上试"],
                    "ideas": [{"what": "加用量页", "by": "user", "s": ["S1"]}], "projects": [{"name": "工具 @label", "why": "反复手工做", "s": ["S1"]}]},
        "version": sturnus_deck::VERSION,
        "app": common::app(),
    });
    for (k, v) in more.as_object().unwrap() {
        p[k] = v.clone();
    }
    p
}

/// One case: the words typed, the settings, the plan, and the list `ls` left (none: no file).
struct Case {
    name: String,
    argv: Vec<String>,
    cfg: Value,
    plan: Value,
    ls: Option<Value>,
    /// (another record in place of the one made)
    record: Option<PathBuf>,
}

fn case(name: &str, argv: &[&str], cfg: Value, more: Value) -> Case {
    Case {
        name: name.into(),
        argv: argv.iter().map(|s| s.to_string()).collect(),
        cfg,
        plan: plan(more),
        ls: None,
        record: None,
    }
}

static NEAR_NOW: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b1[0-9]{9}\.[0-9]+").unwrap());
static CODE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"code:    [A-Z0-9]{4}-[A-Z0-9]{4}").unwrap());

/// What a side wrote, its home and the moment of the run named alike.
fn named(s: &str, root: &Path, now: f64) -> String {
    let s = s.replace(root.to_str().unwrap(), "<root>");
    let s = NEAR_NOW.replace_all(&s, |m: &regex::Captures| {
        let t: f64 = m[0].parse().unwrap();
        if (t - now).abs() < 7200.0 {
            "<now>".to_string()
        } else {
            m[0].to_string()
        }
    });
    CODE.replace_all(&s, "code:    XXXX-XXXX").into_owned()
}

/// The reports the record holds, as rows (`made`, `looked`: the moment named).
fn reviews(db: &Path, root: &Path, now: f64) -> String {
    let rows = sturnus_store::Book::new(Some(db))
        .unwrap()
        .reviews()
        .unwrap();
    named(&serde_json::to_string(&rows).unwrap(), root, now)
}

/// The pairing code kept in the access file: whose hash it is (the code printed), and for how long.
fn codes(root: &Path, out: &str) -> Value {
    let Ok(text) = std::fs::read_to_string(root.join("conf/access.json")) else {
        return Value::Null;
    };
    let d: Value = serde_json::from_str(&text).unwrap();
    let printed = Regex::new(r"code:    ([A-Z0-9]{4})-([A-Z0-9]{4})")
        .unwrap()
        .captures(out)
        .map(|m| format!("{}{}", &m[1], &m[2]))
        .unwrap_or_default();
    let key: String = Sha256::digest(printed.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let codes = d["codes"].as_object().cloned().unwrap_or_default();
    let left = codes
        .get(&key)
        .and_then(Value::as_f64)
        .map(|t| (t - sturnus_base::now()).round() as i64);
    json!({"n": codes.len(), "printed": left.is_some(), "life": left.map(|l| (l + 5) / 10 * 10)})
}

/// Both sides through one case; what differs, said.
fn both(c: &Case) -> Vec<String> {
    let root = MADE.base.join(&c.name);
    let (py, rs) = (root.join("py"), root.join("rs"));
    for side in [&py, &rs] {
        home(side);
        let record = c
            .record
            .clone()
            .unwrap_or_else(|| MADE.base.join("record.db"));
        std::fs::copy(record, side.join("state/sessions.db")).unwrap();
        std::fs::write(
            side.join("conf/config.json"),
            serde_json::to_string(&c.cfg).unwrap(),
        )
        .unwrap();
        if let Some(ls) = &c.ls {
            std::fs::create_dir_all(side.join("cache")).unwrap();
            std::fs::write(side.join("cache/ls.json"), ls.to_string()).unwrap();
        }
    }
    for (i, a) in c.plan["addons"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
    {
        for side in [&py, &rs] {
            let d = side.join("home/.local/share/sturnus/addons").join(
                a["dir"]
                    .as_str()
                    .map(String::from)
                    .unwrap_or_else(|| format!("a{i}")),
            );
            std::fs::create_dir_all(&d).unwrap();
            std::fs::write(d.join("addon.json"), a["manifest"].as_str().unwrap()).unwrap();
        }
    }
    let now = sturnus_base::now();
    let mut plan = c.plan.clone();
    plan["argv"] = json!(c.argv);
    std::fs::write(
        root.join("plan.json"),
        serde_json::to_string(&plan).unwrap(),
    )
    .unwrap();
    let out = root.join("py.json");
    python(
        &py,
        &[
            "run",
            root.join("plan.json").to_str().unwrap(),
            out.to_str().unwrap(),
        ],
    );
    let p: Value = serde_json::from_str(&std::fs::read_to_string(&out).unwrap()).unwrap();
    let (w, rec) = common::world(&rs, &plan);
    let (mut o, mut e) = (Vec::new(), Vec::new());
    let code = sturnus::commands::main(&w, &c.argv, &mut o, &mut e);
    let r = rec.json();
    // (CLI_SHOW=1 shows what the Rust printed and asked in each case)
    if std::env::var_os("CLI_SHOW").is_some() {
        eprintln!(
            "== {} {}\n{}{}{}",
            c.name,
            code,
            String::from_utf8_lossy(&o),
            String::from_utf8_lossy(&e),
            r
        );
    }
    let mut differ = Vec::new();
    let mut same = |what: &str, a: String, b: String| {
        if a != b {
            differ.push(format!(
                "{}: {what} differs\n  python: {a:?}\n  rust:   {b:?}",
                c.name
            ));
        }
    };
    let (po, ro) = (p["out"].as_str().unwrap(), String::from_utf8(o).unwrap());
    // (Cursor is no agent of the Rust's any more: its name taken out of the first line of the Python's help, the one
    // place where what this program prints names it)
    let (with, without) = (
        "sturnus - one page for the Claude Code, Codex and Cursor sessions",
        "sturnus - one page for the Claude Code and Codex sessions",
    );
    let said = named(&https_alone(&po.replace(with, without)), &py, now);
    same("stdout", said, named(&ro, &rs, now));
    same(
        "stderr",
        named(p["err"].as_str().unwrap(), &py, now),
        named(&String::from_utf8(e).unwrap(), &rs, now),
    );
    same("exit code", p["code"].to_string(), code.to_string());
    for k in ["ran", "entered", "launched", "marks", "slept", "asked"] {
        same(
            k,
            named(&p[k].to_string(), &py, now),
            named(&r[k].to_string(), &rs, now),
        );
    }
    let file = |side: &Path, f: &str| std::fs::read(side.join(f)).ok();
    same(
        "cache/ls.json",
        format!("{:?}", file(&py, "cache/ls.json")),
        format!("{:?}", file(&rs, "cache/ls.json")),
    );
    same(
        "the settings",
        format!("{:?}", file(&py, "conf/config.json")),
        format!("{:?}", file(&rs, "conf/config.json")),
    );
    same(
        "the reports",
        reviews(&py.join("state/sessions.db"), &py, now),
        reviews(&rs.join("state/sessions.db"), &rs, now),
    );
    same(
        "the access file's code",
        codes(&py, po).to_string(),
        codes(&rs, &ro).to_string(),
    );
    differ
}

fn run(cases: Vec<Case>) {
    let mut differ = Vec::new();
    for c in &cases {
        differ.extend(both(c));
    }
    assert!(
        differ.is_empty(),
        "{} of {} cases differ:\n{}",
        differ.len(),
        cases.len(),
        differ.join("\n")
    );
}

fn zh() -> Value {
    json!({})
}

fn en() -> Value {
    json!({"work_lang": "en"})
}

#[test]
fn help_for_no_word_and_any_other() {
    run(vec![
        case("help", &["help"], zh(), json!({})),
        case("help-none", &[], zh(), json!({})),
        case("help-other", &["nonsense", "--all"], en(), json!({})),
        case("help-install-like", &["service"], zh(), json!({})),
    ]);
}

#[test]
fn ls_in_both_languages_with_and_without_the_archived() {
    let mut cases = Vec::new();
    for (lang, cfg) in [("zh", zh()), ("en", en())] {
        cases.push(case(&format!("ls-{lang}"), &["ls"], cfg.clone(), json!({})));
        cases.push(case(
            &format!("ls-all-{lang}"),
            &["ls", "--all"],
            cfg.clone(),
            json!({}),
        ));
        // (no tmux server answers: every session in tmux is shown stopped)
        cases.push(case(
            &format!("ls-no-servers-{lang}"),
            &["ls", "--all"],
            cfg,
            json!({"panes": {}}),
        ));
    }
    run(cases);
}

#[test]
fn ls_of_a_record_with_no_sessions() {
    let empty = MADE.base.join("empty.db");
    sturnus_store::Book::new(Some(&empty)).unwrap();
    let mut cases = Vec::new();
    for (lang, cfg) in [("zh", zh()), ("en", en())] {
        let mut c = case(&format!("ls-empty-{lang}"), &["ls"], cfg, json!({}));
        c.record = Some(empty.clone());
        cases.push(c);
    }
    run(cases);
    for side in ["py", "rs"] {
        // (nothing listed: no list kept)
        assert!(
            !MADE
                .base
                .join("ls-empty-en")
                .join(side)
                .join("cache/ls.json")
                .exists()
        );
    }
}

/// A launch that opens a tmux window and says where it is.
fn opened_in_tmux() -> Value {
    json!({"ok": true, "msg": "在 garden 里接着开了「tab」", "marker": "m-tmux", "loc": {"mux": "tmux", "session": "tmux:garden", "pane": "%5", "sock": sock("a")}})
}

/// A launch that opens a Zellij tab, whose pane is found only by its mark.
fn opened_in_zellij(after: Option<u64>) -> Value {
    let mut p = json!({"launch": {"ok": true, "msg": "Opened “tab” in garden", "marker": "m-zj", "loc": null}});
    if let Some(after) = after {
        p["marked"] =
            json!({"after": after, "loc": {"mux": "zellij", "session": "garden", "pane": "7"}});
    }
    p
}

#[test]
fn open_by_number_id_title_and_words_and_each_refusal() {
    let mut cases = Vec::new();
    for (lang, cfg) in [("zh", zh()), ("en", en())] {
        let c = |name: &str, argv: &[&str], more: Value| {
            case(&format!("open-{name}-{lang}"), argv, cfg.clone(), more)
        };
        // (by number, no list kept: the list is made as `ls` would; its first runs in tmux and is entered)
        cases.push(c("number", &["open", "1"], json!({})));
        // (the list kept: its second; entering fails without words, then with the terminal's own)
        let mut k = c("number-kept", &["open", "2"], json!({"enter": [false, ""]}));
        k.ls = Some(json!([id("idle"), id("wide")]));
        cases.push(k);
        let mut k = c(
            "number-kept-said",
            &["open", "1"],
            json!({"enter": [false, "can't find pane: %2"]}),
        );
        k.ls = Some(json!([id("idle")]));
        cases.push(k);
        // (a list kept that is a word, not a list, and one that is nothing)
        let mut k = c("number-kept-text", &["open", "2"], json!({}));
        k.ls = Some(json!("ab"));
        cases.push(k);
        let mut k = c("number-kept-null", &["open", "1"], json!({}));
        k.ls = Some(json!(null));
        cases.push(k);
        cases.push(c("number-none", &["open", "99"], json!({})));
        cases.push(c("number-zero", &["open", "0"], json!({})));
        cases.push(c("number-arabic", &["open", "١"], json!({})));
        // (a stopped one by its id: launched, its window known at once, entered)
        cases.push(c(
            "id-stopped",
            &["open", &id("bare")],
            json!({"launch": opened_in_tmux()}),
        ));
        // (a title whole: the launch refused)
        cases.push(c(
            "title-whole-refused",
            &["open", "一模一样"],
            json!({"launch": {"ok": false, "why": "它原来的目录不在了，没法在原地继续：/r/same"}}),
        ));
        // (words in one title only: launched in Zellij, found at the third look)
        cases.push(c(
            "words-found-late",
            &["open", "too"],
            opened_in_zellij(Some(3)),
        ));
        // (found at once)
        cases.push(c(
            "words-found-first",
            &["open", "TOO"],
            opened_in_zellij(Some(1)),
        ));
        // (never found: forty looks, forty pauses)
        cases.push(c(
            "never-shows-up",
            &["open", "tmux", "missing", "sock"],
            opened_in_zellij(None),
        ));
        cases.push(c("several", &["open", "notes"], json!({})));
        cases.push(c("many", &["open", "filler"], json!({})));
        cases.push(c("none", &["open", "nothing", "like", "this"], json!({})));
        cases.push(c("running-elsewhere", &["open", "在别处跑的"], json!({})));
        cases.push(c("running-nowhere", &["open", "no", "origin"], json!({})));
        // (by its name: in a Zellij that does not run here, so launched. Fixed in 0.45.1: with no zellij on the PATH
        // whether its pane is there cannot be told, and the Rust starts nothing where the Python launches; held by
        // `a_session_running_where_it_cannot_be_told_is_not_started_again` in tests/commands.rs, and compared here
        // only where zellij is on the PATH)
        if sturnus_terms::which("zellij").is_some() {
            cases.push(c(
                "name-zellij",
                &["open", "quiet-one"],
                json!({"launch": opened_in_tmux()}),
            ));
        }
        cases.push(c("archived", &["open", "Gone 不在"], json!({})));
        cases.push(c(
            "stripped",
            &["open", "  More notes  "],
            json!({"launch": opened_in_tmux(), "enter": [false, "no"]}),
        ));
        // (no words at all: the one session with no title and no name)
        cases.push(c(
            "empty-words",
            &["open", ""],
            json!({"launch": opened_in_tmux()}),
        ));
        // (running in tmux, its pane there: entered with no launch)
        cases.push(c("running-there", &["open", "tmux idle"], json!({})));
        // (running in tmux, no server answers: launched where it last ran)
        cases.push(c(
            "running-not-there",
            &["open", "tmux idle"],
            json!({"panes": {}, "launch": opened_in_tmux()}),
        ));
    }
    run(cases);
}

#[test]
fn open_with_no_word_prints_the_address_and_opens_it() {
    run(vec![
        case("open-deck", &["open"], zh(), json!({})),
        case(
            "open-deck-set",
            &["open"],
            json!({"host": "0.0.0.0", "port": 7799}),
            json!({"mac": false}),
        ),
        case(
            "open-deck-odd",
            &["open"],
            json!({"host": null, "port": "8000"}),
            json!({}),
        ),
    ]);
}

/// The Python's words with the plain addresses left out after an https one: a deck reached by https says that alone since
/// 0.72.1, as the plain ones only lead to it.
fn https_alone(said: &str) -> String {
    regex::Regex::new(r"(https://\S+)(?:  ·  http://\S+)+")
        .unwrap()
        .replace_all(said, "$1")
        .into_owned()
}

#[test]
fn pair_with_and_without_a_tailnet() {
    let ts = json!({"name": "box.example-net.ts.net", "owner": "me@example.invalid", "ips": ["100.64.0.7"]});
    run(vec![
        case("pair-none", &["pair"], zh(), json!({})),
        case(
            "pair-plain",
            &["pair"],
            json!({"port": 7790}),
            json!({"tailnet": ts}),
        ),
        case(
            "pair-https",
            &["pair"],
            json!({"https": true, "https_port": 8443}),
            json!({"tailnet": ts}),
        ),
        case(
            "pair-off",
            &["pair"],
            json!({"tailnet": false}),
            json!({"tailnet": ts}),
        ),
        case("pair-en", &["pair"], en(), json!({"tailnet": ts})),
    ]);
}

#[test]
fn status_with_the_service_the_tailnet_and_a_codex_service_elsewhere() {
    let ts = json!({"name": "box.example-net.ts.net", "owner": "me@example.invalid", "ips": ["100.64.0.7", "100.64.0.8"]});
    let running = json!({"launchctl": [0, "gui/501/com.giomni.sturnus = {\n\tactive count = 1\n\tstate = running\n", ""]});
    let codex = json!([
        {"pid": 11, "comm": "codex", "args": ["codex", "app-server", "--listen", "unix://"], "start": 100.0,
         "env": {"AMAIL_HOME": MADE.base.join("elsewhere")}},
        {"pid": 12, "comm": "codex", "args": ["codex", "resume", "T-1"], "start": 100.0, "env": {"AMAIL_HOME": "/tmp/a-window"}},
    ]);
    run(vec![
        case("status-none", &["status"], zh(), json!({})),
        case(
            "status-running",
            &["status"],
            json!({"port": 7790}),
            json!({"said": running, "tailnet": ts}),
        ),
        case(
            "status-https",
            &["status"],
            json!({"https": true}),
            json!({"said": {"launchctl": [0, "\n   state = waiting\n", ""]}, "tailnet": ts}),
        ),
        case(
            "status-tailnet-off",
            &["status"],
            json!({"tailnet": false}),
            json!({"tailnet": ts}),
        ),
        case(
            "status-codex-elsewhere",
            &["status"],
            en(),
            json!({"procs": codex}),
        ),
        case(
            "status-linux",
            &["status"],
            zh(),
            json!({"mac": false, "said": {"systemctl": [3, "inactive\n", ""]}}),
        ),
        case(
            "status-linux-quiet",
            &["status"],
            zh(),
            json!({"mac": false, "said": {"systemctl": [1, "", "Failed to connect to bus\n"]}}),
        ),
    ]);
}

#[test]
fn addon_listed_refused_and_taken_out() {
    if std::env::var_os("STURNUS_ADDONS").is_some() {
        // (the add-ons' folder would be the one this environment names, on the Rust's side only)
        eprintln!("STURNUS_ADDONS is set here: the add-ons are not compared");
        return;
    }
    let addons = json!([
        {"dir": "notes", "manifest": r#"{"id": "notes", "name": {"zh": "笔记", "en": "Notes"}, "version": "1.2.0", "run": ["./run"]}"#},
        {"dir": "broken", "manifest": "{not json"},
    ]);
    let mut cases = Vec::new();
    for (lang, cfg) in [("zh", zh()), ("en", en())] {
        cases.push(case(
            &format!("addon-none-{lang}"),
            &["addon"],
            cfg.clone(),
            json!({}),
        ));
        cases.push(case(
            &format!("addon-list-{lang}"),
            &["addon"],
            cfg.clone(),
            json!({"addons": addons}),
        ));
        cases.push(case(
            &format!("addon-word-{lang}"),
            &["addon", "bogus"],
            cfg.clone(),
            json!({}),
        ));
        cases.push(case(
            &format!("addon-on-none-{lang}"),
            &["addon", "on", "nothing"],
            cfg.clone(),
            json!({}),
        ));
        cases.push(case(
            &format!("addon-remove-none-{lang}"),
            &["addon", "remove", "nothing"],
            cfg.clone(),
            json!({}),
        ));
        cases.push(case(
            &format!("addon-add-none-{lang}"),
            &["addon", "add", "/nonexistent/addon"],
            cfg,
            json!({}),
        ));
    }
    run(cases);
}

/// The model's answers for the reports: a look's plan and what its search found; a day that fails.
fn answers() -> Value {
    failing(true)
}

/// The same, with or without the two days the model does not write.
fn failing(fail: bool) -> Value {
    let mut a = json!({
        "tasks": MADE.tasks,
        "answers": {
            "2026-11-26 周四": [{"raise": "exit 1: the model said no"}],
            "2026-11-25 周三": [{"text": "Sorry: {\"headline\": \"x\", \"work\": [}"}],
            "plan": [{"json": {"topics": [
                {"flow": "tools", "topic": "管理多个 AI 编码会话的面板", "why": "对照同类做法", "queries": ["multi agent session dashboard 2026"]},
                {"flow": "fixes", "topic": "TestFlight 自动上传", "why": "省手工", "queries": ["app release automation"]}]}}],
            "found": [{"json": {"finds": [
                {"n": 1, "title": "A panel", "url": "https://example.com/a", "when": "2026-11", "what": "w", "use": "u"},
                {"n": 2, "title": "T", "url": "http://example.org/t", "what": "说明", "use": "用法"}]}}]
        }
    });
    if !fail {
        let answers = a["answers"].as_object_mut().unwrap();
        answers.remove("2026-11-26 周四");
        answers.remove("2026-11-25 周三");
    }
    a
}

#[test]
fn review_of_each_span_shown_as_text_and_as_json() {
    let mut cases = Vec::new();
    for (lang, cfg) in [("zh", zh()), ("en", en())] {
        let c = |name: &str, argv: &[&str]| {
            case(
                &format!("review-{name}-{lang}"),
                argv,
                cfg.clone(),
                answers(),
            )
        };
        cases.push(c("default", &["review"]));
        cases.push(c("day", &["review", "day", "2026-11-24"]));
        cases.push(c("day-json", &["review", "--json", "day", "2026-11-24"]));
        cases.push(c("week", &["review", "week", "2026-W48"]));
        cases.push(c("week-json", &["review", "week", "2026-W48", "--json"]));
        cases.push(c("month", &["review", "month", "2026-11"]));
        cases.push(c("year-json", &["review", "--json", "year", "2026"]));
        cases.push(c("no-span-key", &["review", "2026-11-24"]));
        cases.push(c("no-such-day", &["review", "2026-W48"]));
        cases.push(c("no-such-year", &["review", "year", "1999"]));
        cases.push(c("no-such-month", &["review", "month", "2026-13"]));
        cases.push(c("year-of-four-digits", &["review", "year", "-123"]));
        cases.push(c("back-two-weeks", &["review", "week", "-2"]));
        cases.push(c("this-month", &["review", "--json", "month", "0"]));
        cases.push(c("back-arabic", &["review", "day", "١"]));
    }
    run(cases);
}

#[test]
fn review_made_now_with_the_model_and_its_look_outside() {
    let mut cases = Vec::new();
    let api = json!({"models": {"report": {"source": "api", "url": "http://127.0.0.1:9/v1", "model": "none"}}});
    for (lang, cfg) in [("zh", zh()), ("en", en())] {
        let c = |name: &str, argv: &[&str], cfg: &Value| {
            // (the look's cases have every day written)
            let fail = !name.starts_with("look");
            case(
                &format!("make-{name}-{lang}"),
                argv,
                cfg.clone(),
                failing(fail),
            )
        };
        cases.push(c("day", &["review", "--make", "day", "2026-11-24"], &cfg));
        cases.push(c(
            "day-json",
            &["review", "--make", "--json", "day", "2026-11-24"],
            &cfg,
        ));
        // (a week: its days first, one of which the model cannot write)
        cases.push(c("week", &["review", "week", "2026-W48", "--make"], &cfg));
        cases.push(c(
            "day-unreadable",
            &["review", "--make", "day", "2026-11-25"],
            &cfg,
        ));
        cases.push(c(
            "day-refused",
            &["review", "--make", "day", "2026-11-26"],
            &cfg,
        ));
        cases.push(c(
            "nothing-said",
            &["review", "--make", "day", "2026-12-01"],
            &cfg,
        ));
        cases.push(c("month", &["review", "--make", "month", "2026-10"], &cfg));
        // (the look outside: with Claude Code's model, and with one that cannot search)
        cases.push(c("look", &["review", "--look", "week", "2026-W48"], &cfg));
        cases.push(c(
            "look-json",
            &["review", "--look", "--json", "week", "2026-W48"],
            &cfg,
        ));
        let mut no_search = api.clone();
        no_search["work_lang"] = cfg.get("work_lang").cloned().unwrap_or(Value::Null);
        cases.push(c(
            "look-no-search",
            &["review", "--look", "week", "2026-W48"],
            &no_search,
        ));
        // (--look of a day: written, no look)
        cases.push(c(
            "look-day",
            &["review", "--look", "day", "2026-11-24"],
            &cfg,
        ));
    }
    run(cases);
}

#[test]
fn a_cell_is_cut_and_padded_as_the_python_cuts_it() {
    // (texts of every kind of character at widths around theirs; and a character from every stretch of the code
    // points, each between two letters, cut to three columns: whether it takes one column or two)
    let texts = [
        "",
        "a",
        "ab",
        "abc",
        "会话",
        "工作区",
        "状态，已归档",
        "working, archived",
        "ｆｕｌｌ",
        "e\u{301}e\u{301}",
        "😀x",
        "a\u{200b}b",
        "\u{3000}x",
        "x\u{378}y",
        "한국어",
        "ﾊﾝｶｸ",
        "\u{1100}\u{1161}",
        "x界",
        "界x",
        "\t\n",
    ];
    let mut cases: Vec<Value> = Vec::new();
    for t in texts {
        for n in 0..12 {
            cases.push(json!([t, n]));
        }
    }
    let mut c = 0u32;
    while c <= 0x10ffff {
        if let Some(ch) = char::from_u32(c) {
            cases.push(json!([format!("a{ch}b"), 3]));
        }
        c += 37;
    }
    let root = MADE.base.join("cells");
    home(&root);
    std::fs::write(
        root.join("cases.json"),
        serde_json::to_string(&cases).unwrap(),
    )
    .unwrap();
    let out = root.join("out.json");
    python(
        &root,
        &[
            "cells",
            root.join("cases.json").to_str().unwrap(),
            out.to_str().unwrap(),
        ],
    );
    let py: Vec<String> = serde_json::from_str(&std::fs::read_to_string(&out).unwrap()).unwrap();
    let mut differ = Vec::new();
    for (case, p) in cases.iter().zip(&py) {
        let r = sturnus::commands::cell(
            case[0].as_str().unwrap(),
            case[1].as_u64().unwrap() as usize,
        );
        if &r != p {
            differ.push(format!("{case}: python {p:?}, rust {r:?}"));
        }
    }
    assert!(
        differ.is_empty(),
        "{} of {} differ:\n{}",
        differ.len(),
        cases.len(),
        differ.join("\n")
    );
}
