//! The agents' accounts (`crates/deck/src/accounts.rs`): the class `Accounts` of `tests/test_app.py` (3663 on), ported,
//! and the same made-up account files read by the Python and by this, every answer compared.
//!
//! Every test points HOME, the mailbox, CODEX_HOME and the cache into a folder of its own, and the agents' programs are
//! stand-ins: nothing of the person's own files is read, and no real agent is asked anything.

mod p13;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use p13::{EnvGuard, python, root, same, serial, standins, test_path};
use serde_json::{Value, json};
use sturnus_base::py::{self, Obj};
use sturnus_deck::accounts::*;
use sturnus_deck::api::Accounts as _;
use sturnus_store::Book;

fn obj(v: Value) -> Obj {
    v.as_object().cloned().unwrap()
}

fn write(f: &Path, v: &Value) {
    std::fs::create_dir_all(f.parent().unwrap()).unwrap();
    std::fs::write(f, serde_json::to_string(v).unwrap()).unwrap();
}

/// The file's times set to T (seconds since the epoch), as `os.utime(f, (t, t))`.
fn utime(f: &Path, t: f64) {
    let at = SystemTime::UNIX_EPOCH + Duration::from_secs_f64(t);
    let file = std::fs::File::options()
        .append(true)
        .create(true)
        .open(f)
        .unwrap();
    file.set_times(std::fs::FileTimes::new().set_accessed(at).set_modified(at))
        .unwrap();
}

/// `a == b` as Python says it (1 and 1.0 the same), with both shown when not.
#[track_caller]
fn py_eq(a: &Value, b: &Value) {
    assert!(py::eq(a, b), "\n  got:  {a}\n  want: {b}");
}

/// What `setUp` gives each test: a folder of its own, HOME, the mailbox and CODEX_HOME in it, the agents' programs
/// stand-ins.
struct Case {
    _dir: tempfile::TempDir,
    d: PathBuf,
    _env: EnvGuard,
}

fn case() -> Case {
    let (dir, d) = root("accounts");
    std::fs::create_dir_all(d.join("codex/sessions/2026/11/20")).unwrap();
    std::fs::create_dir_all(d.join("home")).unwrap();
    let bin = standins(&d);
    let mut env = EnvGuard::new();
    env.set("HOME", d.join("home"))
        .set("AMAIL_HOME", d.join("mailbox"))
        .set("CODEX_HOME", d.join("codex"))
        .set("STURNUS_CACHE", d.join("cache"))
        .set("PATH", test_path(&bin))
        .unset("CLAUDE_CONFIG_DIR")
        .unset("STURNUS_DRY");
    costs_forget();
    Case {
        _dir: dir,
        d,
        _env: env,
    }
}

impl Case {
    /// A Claude Code sign-in's folder: its `.claude.json` (the account), `.credentials.json`, `settings.json`.
    fn conf(
        &self,
        name: &str,
        account: Option<Value>,
        cred: Option<Value>,
        settings: Option<Value>,
    ) -> String {
        let c = self.d.join(name);
        std::fs::create_dir_all(&c).unwrap();
        let account = account.map(|a| {
            if py::truthy(&a) {
                json!({"oauthAccount": a, "numStartups": 3})
            } else {
                a
            }
        });
        let cred = cred.map(|c| json!({"claudeAiOauth": c}));
        for (f, v) in [
            (".claude.json", account),
            (".credentials.json", cred),
            ("settings.json", settings),
        ] {
            if let Some(v) = v {
                write(&c.join(f), &v);
            }
        }
        c.to_string_lossy().into_owned()
    }

    fn book(&self) -> Arc<Book> {
        Arc::new(Book::new(Some(&self.d.join("sessions.db"))).unwrap())
    }

    /// The part as the Python's tests make a deck for it: on its own record, the programs as WHICH finds them, the
    /// agents' versions asked at once on the caller's thread.
    fn accounts(&self, which: Which) -> Accounts {
        Accounts::with(self.book(), "", which, Arc::new(|job| job()))
    }
}

fn now() -> f64 {
    sturnus_base::now()
}

fn found_in(bin: PathBuf) -> Which {
    Arc::new(move |name: &str| {
        let f = bin.join(name);
        f.exists().then(|| f.to_string_lossy().into_owned())
    })
}

// ---------- the class Accounts of test_app.py ----------

#[test]
fn test_who_claude_code_is_signed_in_as_and_on_what_plan() {
    let _one = serial();
    let t = case();
    let named = t.conf(
        "a",
        Some(json!({"emailAddress": "a@example.com", "displayName": "Ann", "planDisplayName": "Ultra", "organizationType": "claude_max", "organizationRateLimitTier": "default_claude_max_20x"})),
        None,
        None,
    );
    let team = t.conf(
        "b",
        Some(json!({"emailAddress": "b@example.com", "fullName": "Bo Li", "planDisplayName": null, "organizationType": "claude_team",
                    "organizationRateLimitTier": "default_raven", "userRateLimitTier": "default_claude_max_5x"})),
        None,
        None,
    );
    let byfile = t.conf(
        "c",
        Some(json!({"emailAddress": "c@example.com"})),
        Some(json!({"subscriptionType": "pro", "rateLimitTier": "default_claude_ai", "accessToken": "never shown"})),
        None,
    );
    assert_eq!(
        claude_account(&named).unwrap(),
        obj(json!({"who": "a@example.com", "name": "Ann", "plan": "Ultra"}))
    );
    assert_eq!(
        claude_account(&team).unwrap(),
        obj(json!({"who": "b@example.com", "name": "Bo Li", "plan": "Team 5x"}))
    );
    assert_eq!(
        claude_account(&byfile).unwrap(),
        obj(json!({"who": "c@example.com", "name": "", "plan": "Pro"}))
    );
    let nobody = t.d.join("nowhere").to_string_lossy().into_owned();
    assert_eq!(
        (
            claude_account(&t.conf("d", None, None, None)).unwrap(),
            claude_account(&t.conf("e", Some(json!({})), None, None)).unwrap(),
            claude_account(&nobody).unwrap()
        ),
        (Obj::new(), Obj::new(), Obj::new())
    );
}

#[test]
fn test_claude_codes_limits_as_its_status_line_was_told() {
    let _one = serial();
    let t = case();
    let (now, conf) = (
        1_800_000_000.0,
        t.d.join("x").to_string_lossy().into_owned(),
    );
    let hash: String = {
        use sha1::Digest;
        sha1::Sha1::digest(conf.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    };
    let f = sturnus_mail::home()
        .join("limits")
        .join(format!("claude-{}.json", &hash[..10]));
    let signed_in = |who: Option<&str>| {
        let of = who.map(|w| json!({"accountUuid": w, "emailAddress": "me@example.com"}));
        write(
            &std::path::Path::new(&conf).join(".claude.json"),
            &of.map_or(json!({}), |o| json!({"oauthAccount": o})),
        )
    };
    signed_in(Some("one"));
    let one = sturnus_mail::statusline::account(&conf).unwrap();
    // (AT: when the file was written; WINDOWS as the status line notes them)
    let note =
        |at: f64, windows: Value| write(&f, &json!({"at": at, "who": one, "windows": windows}));
    let got = |conf: &str, now: f64| {
        let (w, at) = claude_limits(conf, Some(now)).unwrap();
        json!([w, at])
    };
    let week = |seen: f64| json!({"used_percentage": 62, "resets_at": now + 9000.0, "heard": now - 7300.0, "seen": seen});
    note(
        now - 1.0,
        json!({"five_hour": {"used_percentage": 37.26, "resets_at": now + 600.0, "heard": now - 40.0}, "seven_day": week(now - 300.0)}),
    );
    // (when they were heard, not when some session's line was drawn again; one heard of before the other says when)
    py_eq(
        &got(&conf, now),
        &json!([[{"k": "5h", "mins": 300, "pct": 37.3, "resets": now + 600.0}, {"k": "7d", "mins": 10080, "pct": 62.0, "resets": now + 9000.0, "at": now - 300.0}], now - 40.0]),
    );
    // a window whose time has come has started anew (and says nothing of when the other was heard)
    py_eq(
        &got(&conf, now + 700.0),
        &json!([[{"k": "7d", "mins": 10080, "pct": 62.0, "resets": now + 9000.0}], now - 300.0]),
    );
    // (one that cannot be read is none, and the other stays)
    for odd in [
        json!({"used_percentage": true, "resets_at": now + 600.0}),
        json!({"used_percentage": "37", "resets_at": now + 600.0}),
        json!({"used_percentage": 37, "resets_at": "?"}),
        json!([37]),
    ] {
        note(
            now - 1.0,
            json!({"five_hour": odd, "seven_day": week(now - 300.0)}),
        );
        py_eq(
            &got(&conf, now),
            &json!([[{"k": "7d", "mins": 10080, "pct": 62.0, "resets": now + 9000.0}], now - 300.0]),
        );
    }
    for odd in [json!([1]), json!({"who": one, "windows": [1]})] {
        write(&f, &odd);
        py_eq(&got(&conf, now), &json!([[], 0]));
    }
    note(now - 1.0, json!({"seven_day": week(now - 300.0)}));
    // (noted while another account was signed in there, or none that can be told: nothing is known of this one's)
    for who in [Some("two"), None] {
        signed_in(who);
        py_eq(&got(&conf, now), &json!([[], 0]));
    }
    // (… or by a version that did not say which: not even where nobody can say who is signed in)
    write(
        &f,
        &json!({"at": now - 1.0, "windows": {"seven_day": week(now - 300.0)}}),
    );
    py_eq(&got(&conf, now), &json!([[], 0]));
    signed_in(Some("one"));
    py_eq(&got(&conf, now), &json!([[], 0]));
    note(now - 1.0, json!({"seven_day": week(now - 300.0)}));
    py_eq(&got(&conf, now)[1], &json!(now - 300.0));
    let unheard = t.d.join("unheard").to_string_lossy().into_owned();
    py_eq(
        &json!([got(&conf, now + 9001.0), got(&unheard, now)]),
        &json!([[[], 0], [[], 0]]),
    );
}

#[test]
fn test_who_codex_is_signed_in_as_and_its_limits_from_its_files() {
    let _one = serial();
    let t = case();
    use base64::Engine;
    let b64 = |d: Value| {
        base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(serde_json::to_string(&d).unwrap())
    };
    let auth = |v: Value| write(&t.d.join("codex/auth.json"), &v);
    assert_eq!(codex_account().unwrap(), Obj::new());
    auth(json!({"OPENAI_API_KEY": "sk-x", "tokens": null}));
    assert_eq!(codex_account().unwrap()["plan"], "API key");
    let token = [
        b64(json!({"alg": "x"})),
        b64(json!({"email": "c@example.com", "name": "Cy", "https://api.openai.com/auth": {"chatgpt_plan_type": "pro"}})),
        "sig".to_string(),
    ]
    .join(".");
    auth(json!({"tokens": {"id_token": token, "access_token": "never shown"}}));
    assert_eq!(
        codex_account().unwrap(),
        obj(json!({"who": "c@example.com", "name": "Cy", "plan": "Pro"}))
    );
    auth(json!({"tokens": {"id_token": "not.a.token"}}));
    assert_eq!(codex_account().unwrap(), Obj::new());
    // the limits: the newest word among the conversation files; a window by its length; one whose time has come is left out
    let now = py::timegm((2026, 11, 20, 12, 0, 0)) as f64;
    let roll = |name: &str, hhmm: &str, limits: Value, more: &str| {
        let f = t.d.join(format!(
            "codex/sessions/2026/11/20/rollout-2026-11-20T{name}.jsonl"
        ));
        let lines = [
            json!({"type": "session_meta", "payload": {"id": name, "cli_version": "0.169.1"}}),
            json!({"type": "event_msg", "timestamp": format!("2026-11-20T{hhmm}:00.000Z"), "payload": {"type": "token_count", "rate_limits": limits}}),
        ];
        let text = lines
            .map(|l| serde_json::to_string(&l).unwrap() + "\n")
            .concat()
            + more;
        std::fs::write(f, text).unwrap();
    };
    let got = |now: f64| {
        let (w, at) = codex_limits(Some(now)).unwrap();
        json!([w, at])
    };
    py_eq(&got(now), &json!([[], 0]));
    roll(
        "09-00-00-old",
        "09:00",
        json!({"primary": {"used_percent": 80.0, "window_minutes": 300, "resets_at": now + 60.0}, "secondary": null}),
        "",
    );
    roll(
        "11-00-00-new",
        "11:30",
        json!({"primary": {"used_percent": 9.0, "window_minutes": 10080, "resets_at": now + 5000.0}, "secondary": {"used_percent": 31.5, "window_minutes": 300, "resets_in_seconds": 3600},
               "plan_type": "pro"}),
        &(serde_json::to_string(&json!({"type": "response_item", "payload": {"type": "message", "role": "assistant", "content": []}})).unwrap() + "\n"),
    );
    let at = now - 1800.0;
    py_eq(
        &got(now),
        &json!([[{"k": "5h", "mins": 300, "pct": 31.5, "resets": at + 3600.0}, {"k": "7d", "mins": 10080, "pct": 9.0, "resets": now + 5000.0}], at]),
    );
    py_eq(
        &got(now + 1801.0)[0],
        &json!([{"k": "7d", "mins": 10080, "pct": 9.0, "resets": now + 5000.0}]),
    );
    roll(
        "11-45-00-odd",
        "11:45",
        json!({"primary": {"used_percent": 5, "window_minutes": 4320, "resets_at": now + 9.0}, "secondary": {"used_percent": 6, "window_minutes": 90}}),
        "",
    );
    let ws: Vec<Value> = codex_limits(Some(now))
        .unwrap()
        .0
        .iter()
        .map(|w| json!([w["k"], w["pct"]]))
        .collect();
    py_eq(&json!(ws), &json!([["2h", 6.0], ["3d", 5.0]]));
}

#[test]
fn test_the_version_of_the_agent_that_ran_a_conversation() {
    let _one = serial();
    let t = case();
    let cc = t.d.join("cc.jsonl");
    std::fs::write(
        &cc,
        serde_json::to_string(&json!({"type": "assistant", "version": "2.1.326", "effort": "high", "message": {"role": "assistant", "model": "claude-fable-5-2", "usage": {"speed": "standard"}}})).unwrap() + "\n",
    )
    .unwrap();
    assert_eq!(
        sturnus_transcripts::conv_meta(&cc.to_string_lossy(), "claude"),
        obj(
            json!({"model": "claude-fable-5-2", "effort": "high", "speed": "standard", "ver": "2.1.326"})
        )
    );
    let cx = t.d.join("cx.jsonl");
    std::fs::write(
        &cx,
        [
            json!({"type": "session_meta", "payload": {"id": "cx-1", "cli_version": "0.169.1"}}),
            json!({"type": "turn_context", "payload": {"model": "gpt-6.2-sol", "effort": "high"}}),
        ]
        .map(|l| serde_json::to_string(&l).unwrap() + "\n")
        .concat(),
    )
    .unwrap();
    sturnus_transcripts::forget();
    assert_eq!(
        sturnus_transcripts::conv_meta(&cx.to_string_lossy(), "codex"),
        obj(json!({"model": "gpt-6.2-sol", "effort": "high", "ver": "0.169.1"}))
    );
    assert_eq!(
        sturnus_transcripts::conv_meta(&t.d.join("none.jsonl").to_string_lossy(), "codex"),
        Obj::new()
    );
}

/// (no test of its own: amail's status line, in a process of its own, for the test below. It reads what Claude Code
/// would hand it on its stdin, and ends the process)
#[test]
fn amail_statusline_in_a_process_of_its_own() {
    if std::env::var_os("P13_STATUSLINE").is_none() {
        return;
    }
    let code = sturnus_mail::statusline::statusline(&[String::new()]);
    std::process::exit(code);
}

#[test]
fn test_an_idle_session_s_old_figure_does_not_overwrite_a_newer_one() {
    let _one = serial();
    let t = case();
    let (home, now) = (t.d.join("lim"), now());
    std::fs::create_dir_all(&home).unwrap();
    write(
        &t.d.join("home/.claude.json"),
        &json!({"oauthAccount": {"accountUuid": "one"}}),
    );
    // (one session's status line drawn: what it says of the limits, last answered AGE seconds ago, its answers having
    // taken TOOK milliseconds in all)
    let draw = |limits: Value, who: &str, age: f64, took: u64| -> String {
        let path = home.join(format!("{who}.jsonl"));
        utime(&path, now - age);
        let mut told = json!({"rate_limits": limits, "cost": {"total_api_duration_ms": took}, "transcript_path": path.to_string_lossy(), "version": "2.1.332", "model": {"display_name": "M"}});
        if who == "busy" {
            // (one of them is known by its id, as Claude Code names a session; the others by their files alone)
            told["session_id"] = json!("sess-busy-0001");
        }
        let mut child = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "amail_statusline_in_a_process_of_its_own",
                "--nocapture",
                "--test-threads=1",
            ])
            .env("P13_STATUSLINE", "1")
            .env("AMAIL_HOME", &home)
            .env("CLAUDE_CONFIG_DIR", "")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap();
        use std::io::Write;
        child
            .stdin
            .take()
            .unwrap()
            .write_all(serde_json::to_string(&told).unwrap().as_bytes())
            .unwrap();
        let out = child.wait_with_output().unwrap();
        let said = String::from_utf8_lossy(&out.stdout);
        assert_eq!(out.status.code(), Some(0));
        // (after the test harness's own words on the same line)
        let line = said.lines().find_map(|l| l.find("M ·").map(|i| &l[i..]));
        line.unwrap_or("").to_string()
    };
    let took = std::cell::RefCell::new(std::collections::HashMap::new());
    // (… told this with its last answer; HEARD: that is new)
    let tell = |pct: i64, resets: f64, who: &str, age: f64, heard: bool| -> i64 {
        let mut took = took.borrow_mut();
        // (it is drawn as the session begins, before any answer)
        let took = took.entry(who.to_string()).or_insert_with(|| {
            draw(Value::Null, who, age, 0);
            0
        });
        *took += if heard { 500 } else { 0 };
        let week = json!({"seven_day": {"used_percentage": pct, "resets_at": resets}});
        let line = draw(week, who, age, *took);
        let f = sturnus_base::get(home.join("limits/claude-default.json")).unwrap();
        let noted = f["windows"]["seven_day"]["used_percentage"]
            .as_f64()
            .unwrap() as i64;
        // (since 0.60 its line says the account's figure, as every session's does, and not what it was told itself)
        assert_eq!(line, format!("M · 7d {noted}%"));
        noted
    };
    let week = now + 3.0 * 86400.0;
    // (what sessions said long ago and what they said the other day, kept from before)
    let said = home.join("limits/said");
    std::fs::create_dir_all(&said).unwrap();
    utime(&said.join("claude-long-gone.json"), now - 9.0 * 86400.0);
    utime(&said.join("claude-the-other-day.json"), now - 2.0 * 86400.0);
    // (all three redraw; two were told long ago, and their word goes no further)
    assert_eq!(
        [
            tell(21, week, "busy", 5.0, true),
            tell(3, week, "idle-a", 40000.0, false),
            tell(15, week, "idle-b", 9000.0, false)
        ],
        [21, 21, 21]
    );
    // (fixed in 0.45.1: the newest word is the window's, and how new a word is, is when its session's own figure last
    // changed, not how high it is. The Python took a higher figure from whoever had it: after a window was started
    // anew ahead of its time, every idle session's old figure came back at its next redraw, and two sessions at work
    // a point apart took turns every few seconds)
    assert_eq!(tell(22, week, "idle-b", 9000.0, true), 22); // (a session told something new: its figure changed)
    assert_eq!(tell(20, week, "busy", 0.0, true), 20); // (… and so is one told a lower figure: the window began anew)
    assert_eq!(tell(22, week, "idle-b", 9000.0, false), 20); // (one that only says its older, higher figure again does not bring it back)
    assert_eq!(tell(90, now - 60.0, "idle-a", 40000.0, false), 20); // (a window whose time has come)
    assert_eq!(tell(4, week - 86400.0, "busy", 0.0, true), 4); // (told of a window that ends sooner: the newest word all the same)
    assert_eq!(tell(22, week, "idle-b", 9000.0, false), 4);
    assert_eq!(tell(2, week + 7.0 * 86400.0, "busy", 0.0, true), 2); // (a new window begins low)
    assert_eq!(tell(3, week, "idle-a", 40000.0, false), 2); // (… and the window before it, said again, is an idle session's memory)
    // (each session's own word is kept under its id, or with none under its conversation file; what is older than
    // any window lasts was swept as the first was written)
    let mut kept: Vec<String> = std::fs::read_dir(&said)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    kept.sort();
    assert_eq!(kept.len(), 5, "{kept:?}");
    for name in [
        ".swept",
        "claude-sess-busy-0001.json",
        "claude-the-other-day.json",
    ] {
        assert!(kept.iter().any(|n| n == name), "{name} among {kept:?}");
    }
    let by_file = kept
        .iter()
        .filter(|n| n.starts_with("claude-t") && n.len() == "claude-t.json".len() + 16)
        .count();
    assert_eq!(by_file, 2, "{kept:?}");
    let own = sturnus_base::get(said.join("claude-sess-busy-0001.json")).unwrap();
    py_eq(&own["windows"]["seven_day"]["used_percentage"], &json!(2.0));
    // (the deck reads the same file, by its own mailbox: here that one, so what it reads is said too)
    let mut env = EnvGuard::new();
    env.set("AMAIL_HOME", &home);
    let (lim, _) = claude_limits("", Some(now)).unwrap();
    py_eq(
        &json!(lim),
        &json!([{"k": "7d", "mins": 10080, "pct": 2.0, "resets": week + 7.0 * 86400.0}]),
    );
    let f = sturnus_base::get(home.join("limits/claude-default.json")).unwrap();
    py_eq(
        &f["windows"]["seven_day"]["resets_at"],
        &json!(week + 7.0 * 86400.0),
    );
}

#[test]
fn test_codex_s_newest_word_is_found_under_the_day_its_thread_began() {
    // (fixed in 0.45.1: a thread is filed under the day it began. The Python read the files of the last three days
    // that have any, so with a thread begun weeks ago and still in use, the page went on showing what a later, shorter
    // thread had said hours before: a window started anew, or filling up, was not seen)
    let _one = serial();
    let t = case();
    let now = py::timegm((2026, 11, 20, 12, 0, 0)) as f64;
    let roll = |day: &str, name: &str, stamp: &str, pct: f64, resets: f64, age: f64| {
        let f = t.d.join(format!(
            "codex/sessions/2026/11/{day}/rollout-2026-11-{day}T{name}.jsonl"
        ));
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        let lines = [
            json!({"type": "session_meta", "payload": {"id": name, "cli_version": "0.169.1"}}),
            json!({"type": "event_msg", "timestamp": stamp, "payload": {"type": "token_count", "rate_limits": {"primary": {"used_percent": pct, "window_minutes": 10080, "resets_at": resets}, "secondary": null}}}),
        ];
        std::fs::write(
            &f,
            lines
                .map(|l| serde_json::to_string(&l).unwrap() + "\n")
                .concat(),
        )
        .unwrap();
        utime(&f, now - age);
    };
    // (three later days, each with a thread that ended: the window as it was before it was started anew)
    roll(
        "17",
        "a",
        "2026-11-17T09:00:00.000Z",
        31.0,
        now + 2.0 * 86400.0,
        3.0 * 86400.0,
    );
    roll(
        "18",
        "b",
        "2026-11-18T09:00:00.000Z",
        44.0,
        now + 2.0 * 86400.0,
        2.0 * 86400.0,
    );
    roll(
        "20",
        "c",
        "2026-11-20T03:00:00.000Z",
        7.0,
        now + 6.0 * 86400.0,
        9.0 * 3600.0,
    );
    // (… and the thread begun ten days ago, written to a quarter of an hour ago)
    roll(
        "10",
        "long",
        "2026-11-20T11:45:00.000Z",
        30.0,
        now + 6.0 * 86400.0,
        900.0,
    );
    let (w, at) = codex_limits(Some(now)).unwrap();
    py_eq(
        &json!([w, at]),
        &json!([[{"k": "7d", "mins": 10080, "pct": 30.0, "resets": now + 6.0 * 86400.0}], now - 900.0]),
    );
    // (the six files last written to are read, wherever they are filed: seven newer ones with nothing newer to say)
    for i in 0..7 {
        roll(
            "19",
            &format!("s{i}"),
            "2026-11-19T10:00:00.000Z",
            50.0,
            now + 2.0 * 86400.0,
            60.0 + i as f64,
        );
    }
    py_eq(
        &json!(codex_limits(Some(now)).unwrap().0[0]["pct"]),
        &json!(50.0),
    );
}

#[test]
fn test_the_accounts_as_the_page_is_given_them() {
    let _one = serial();
    let t = case();
    let conf = t.conf(
        "z",
        Some(json!({"emailAddress": "z@example.com", "displayName": "Zed", "planDisplayName": "Max"})),
        None,
        Some(json!({"statusLine": {"type": "command", "command": "python3 ~/.claude/statusline.py"}})),
    );
    let d = t.accounts(Arc::new(|_: &str| None));
    {
        let mut st = d.st();
        st.acct_confs = obj(json!({"claude:zz": conf}));
        st.latest = obj(json!({"claude": "2.1.330"}));
        st.latest_at = now();
    }
    let v = d.accounts_view(now());
    let zz: Obj = [
        "kind", "who", "name", "plan", "limits", "at", "src", "tap", "latest",
    ]
    .iter()
    .map(|k| (k.to_string(), v["claude:zz"][*k].clone()))
    .collect();
    assert_eq!(
        zz,
        obj(
            json!({"kind": "claude", "who": "z@example.com", "name": "Zed", "plan": "Max", "limits": [], "at": 0, "src": "statusline", "tap": "off", "latest": "2.1.330"})
        )
    );
    assert!(!v.contains_key("codex"), "nobody signed in to Codex here");
    d.st().acct_confs = Obj::new();
    assert_eq!(
        d.accounts_view(now() + 5.0),
        v,
        "not read again within 15 seconds"
    );
    assert!(!d.accounts_view(now() + 16.0).contains_key("claude:zz"));
}

#[test]
fn test_what_claude_code_cost_is_added_up_by_sign_in_and_the_agents_here_are_listed() {
    let _one = serial();
    let t = case();
    let mut env = EnvGuard::new();
    let mail = t.d.join("mail");
    env.set("AMAIL_HOME", &mail);
    std::fs::create_dir_all(mail.join("costs")).unwrap();
    costs_forget();
    let now = now();
    let day = |back: f64| py::day_text(now - back * 86400.0, false);
    let note = |sid: &str, conf: &str, days: Value, age: f64| {
        let f = mail.join(format!("costs/claude-{sid}.json"));
        write(
            &f,
            &json!({"at": now - age, "config": conf, "total": 1.0, "days": days}),
        );
        utime(&f, now - age);
        f
    };
    let days = |pairs: &[(String, Value)]| Value::Object(pairs.iter().cloned().collect());
    note(
        "sess-a",
        "",
        days(&[
            (day(0.0), json!(1.5)),
            (day(3.0), json!(2.0)),
            (day(20.0), json!(4.0)),
            (day(40.0), json!(9.0)),
        ]),
        0.0,
    );
    // (what is no sum of money is passed over)
    note(
        "sess-b",
        "",
        days(&[
            (day(0.0), json!(0.25)),
            ("junk".into(), json!("x")),
            (day(1.0), json!(-3)),
            (day(2.0), json!(true)),
            (day(4.0), json!(1e9)),
        ]),
        0.0,
    );
    note(
        "sess-c",
        "/x/other",
        days(&[(day(6.0), json!(7.0))]),
        3600.0,
    );
    let old = note(
        "sess-old",
        "",
        days(&[(day(50.0), json!(99.0))]),
        50.0 * 86400.0,
    );
    std::fs::write(mail.join("costs/claude-bad.json"), "not json").unwrap();
    let got = claude_costs(Some(now)).unwrap();
    let sums: Obj = got
        .iter()
        .map(|(k, v)| (k.clone(), json!([v["today"], v["week"], v["month"]])))
        .collect();
    py_eq(
        &Value::Object(sums),
        &json!({"": [1.75, 3.75, 7.75], "/x/other": [0.0, 7.0, 7.0]}),
    );
    // (a note not written to for 45 days is taken away)
    assert_eq!(
        (
            (got[""]["at"].as_f64().unwrap() - now).abs() < 2.0,
            (got["/x/other"]["at"].as_f64().unwrap() - (now - 3600.0)).abs() < 2.0,
            old.exists()
        ),
        (true, true, false)
    );
    note("sess-new", "", days(&[(day(0.0), json!(5.0))]), 0.0);
    assert_eq!(
        claude_costs(Some(now + 5.0)).unwrap(),
        got,
        "not read again within 15 seconds"
    );
    py_eq(
        &claude_costs(Some(now + 16.0)).unwrap()[""]["today"],
        &json!(6.75),
    );
    // ---- with the accounts: a sign-in has what its sessions cost; a Claude Code that runs by a key, with no sign-in to read, is there by what it cost
    let conf = t.conf(
        "k",
        Some(json!({"emailAddress": "k@example.com", "displayName": "Kay", "planDisplayName": "Max"})),
        None,
        None,
    );
    note("sess-k", &conf, days(&[(day(0.0), json!(3.0))]), 0.0);
    costs_forget();
    // ---- the agents on this machine: those whose program is found, with the version each gives
    let d = t.accounts(Arc::new(|exe: &str| {
        ["claude", "pi"]
            .contains(&exe)
            .then(|| format!("/bin/{exe}"))
    }));
    {
        let mut st = d.st();
        st.latest = obj(json!({"claude": "2.1.330", "pi": "0.9.2"}));
        st.latest_at = sturnus_base::now();
        let nobody = t.d.join("nobody").to_string_lossy().into_owned();
        st.acct_confs =
            obj(json!({"claude:kk": conf, "claude:key": "/x/other", "claude:none": nobody}));
    }
    let v = d.accounts_view(sturnus_base::now());
    py_eq(
        &json!([
            v["claude:kk"]["signed"],
            v["claude:kk"]["who"],
            v["claude:kk"]["cost"]["today"],
            v["claude:kk"]["cost"]["month"]
        ]),
        &json!([true, "k@example.com", 3.0, 3.0]),
    );
    let key: Obj = ["kind", "signed", "who", "plan", "limits"]
        .iter()
        .map(|k| (k.to_string(), v["claude:key"][*k].clone()))
        .collect();
    assert_eq!(
        key,
        obj(json!({"kind": "claude", "signed": false, "who": "", "plan": "", "limits": []}))
    );
    // (no sign-in and nothing spent: no account to show)
    py_eq(&v["claude:key"]["cost"]["week"], &json!(7.0));
    assert!(!v.contains_key("claude:none"));
    assert_eq!(
        d.agents_view(),
        vec![
            obj(
                json!({"kind": "claude", "name": "Claude Code", "here": true, "version": "2.1.330"})
            ),
            obj(json!({"kind": "codex", "name": "Codex", "here": false, "version": ""})),
            obj(json!({"kind": "pi", "name": "pi", "here": true, "version": "0.9.2"})),
        ]
    );
    costs_forget();
}

// ---------- beside the Python's tests ----------

#[test]
fn the_versions_are_asked_of_the_programs_every_half_hour_and_off_the_caller_s_thread() {
    let _one = serial();
    let t = case();
    let bin = standins(&t.d);
    let asked = Arc::new(std::sync::Mutex::new(0));
    let n = asked.clone();
    let d = Accounts::with(
        t.book(),
        "",
        found_in(bin),
        Arc::new(move |job| {
            *n.lock().unwrap() += 1;
            job()
        }),
    );
    let at = now();
    d.accounts_view(at);
    assert_eq!(*asked.lock().unwrap(), 1);
    assert_eq!(
        d.agents_view()
            .iter()
            .map(|a| json!([a["kind"], a["here"], a["version"]]))
            .collect::<Vec<_>>(),
        vec![
            json!(["claude", true, "2.1.330"]),
            json!(["codex", true, "0.169.1"]),
            json!(["pi", true, "0.9.2"])
        ]
    );
    // (not again within half an hour; read anew after 15 seconds all the same)
    d.accounts_view(at + 20.0);
    d.accounts_view(at + 1700.0);
    assert_eq!(*asked.lock().unwrap(), 1);
    d.accounts_view(at + 1801.0);
    assert_eq!(*asked.lock().unwrap(), 2);
    // (a deck to try things on asks no program)
    let mut env = EnvGuard::new();
    env.set("STURNUS_DRY", "1");
    assert_eq!(tool_version("claude"), "");
    env.unset("STURNUS_DRY");
    assert_eq!(
        (
            tool_version("claude"),
            tool_version("pi"),
            tool_version("no-such-agent")
        ),
        ("2.1.330".into(), "0.9.2".into(), String::new())
    );
}

#[test]
fn the_model_a_session_runs_on_is_read_when_its_file_has_grown_and_kept_in_the_record() {
    let _one = serial();
    let t = case();
    let book = t.book();
    let kid = book.add("x", "/r/app", "claude", None, "", None).unwrap();
    let d = Accounts::with(
        book.clone(),
        "",
        Arc::new(|_: &str| None),
        Arc::new(|job| job()),
    );
    let conv = t.d.join("c.jsonl");
    let line = |model: &str| {
        serde_json::to_string(&json!({"type": "assistant", "version": "2.1.326", "message": {"role": "assistant", "model": model}})).unwrap() + "\n"
    };
    std::fs::write(&conv, line("claude-opus-5-5")).unwrap();
    let k = obj(
        json!({"id": kid, "meta": "", "seg": {"kind": "claude", "path": conv.to_string_lossy()}}),
    );
    let l = obj(json!({"id": "claude:abc"}));
    let at = now();
    // (with no session running it: what the record kept)
    assert_eq!(d.meta_of(&k, None, at), json!({}));
    let got = d.meta_of(&k, Some(&l), at);
    assert_eq!(got, json!({"model": "claude-opus-5-5", "ver": "2.1.326"}));
    let row = book.get(&kid).unwrap().unwrap();
    assert_eq!(
        py::loads(row["meta"].as_str().unwrap()).unwrap(),
        got,
        "kept in the record"
    );
    // (the file grown: not read again within six seconds; after, the newer model)
    std::fs::write(&conv, line("claude-opus-5-5") + &line("claude-fable-5-2")).unwrap();
    assert_eq!(d.meta_of(&k, Some(&l), at + 2.0), got);
    let newer = d.meta_of(&k, Some(&l), at + 7.0);
    assert_eq!(newer["model"], "claude-fable-5-2");
    // (a stopped session says what the record kept)
    let k2 = obj(
        json!({"id": kid, "meta": py::dumps(&newer, false), "seg": {"kind": "claude", "path": conv.to_string_lossy()}}),
    );
    assert_eq!(d.meta_of(&k2, None, at + 8.0), newer);
    // (a kind that says no model, a file not there: what was kept)
    let k3 = obj(
        json!({"id": kid, "meta": "{\"model\": \"m\"}", "seg": {"kind": "pi", "path": conv.to_string_lossy()}}),
    );
    assert_eq!(d.meta_of(&k3, Some(&l), at + 9.0), json!({"model": "m"}));
    let k4 = obj(
        json!({"id": kid, "meta": "not json", "seg": {"kind": "codex", "path": t.d.join("gone.jsonl").to_string_lossy()}}),
    );
    assert_eq!(d.meta_of(&k4, Some(&l), at + 9.0), json!({}));
}

#[test]
fn files_not_as_expected_leave_their_account_out_and_say_so_in_python_s_words() {
    let _one = serial();
    let t = case();
    let listed = t.d.join("listed");
    write(&listed.join(".claude.json"), &json!([1]));
    let e = claude_account(&listed.to_string_lossy()).unwrap_err();
    assert_eq!(
        (
            e.downcast_ref::<py::Raised>().unwrap().kind.as_str(),
            e.to_string()
        ),
        (
            "AttributeError",
            "'list' object has no attribute 'get'".into()
        )
    );
    let ok = t.conf(
        "ok",
        Some(json!({"emailAddress": "o@example.com"})),
        None,
        Some(json!(["not", "settings"])),
    );
    let d = t.accounts(Arc::new(|_: &str| None));
    {
        let mut st = d.st();
        st.acct_confs = obj(json!({"claude:l": listed.to_string_lossy(), "claude:ok": ok}));
        st.latest_at = now();
    }
    let v = d.accounts_view(now());
    assert!(
        !v.contains_key("claude:l") && !v.contains_key("claude:ok"),
        "{v:?}"
    );
}

#[test]
fn a_note_of_costs_that_is_no_dict_is_passed_over_and_the_others_are_added_up() {
    // `claude_costs` passed over a note it could not read (no JSON, a day's figure it cannot take) but raised at one
    // that is JSON and no dict: then no sign-in showed any cost on the page, and the folder was read again at every
    // call for as long as that file was there.
    let _one = serial();
    let t = case();
    let now = now();
    let costs = t.d.join("mailbox/costs");
    write(
        &costs.join("claude-s1.json"),
        &json!({"config": "", "days": {py::day_text(now, false): 1.5}, "at": now - 10.0}),
    );
    std::fs::write(costs.join("claude-list.json"), "[1]").unwrap();
    std::fs::write(costs.join("claude-words.json"), "\"words\"").unwrap();
    let got = claude_costs(Some(now)).unwrap();
    py_eq(&json!(got.keys().collect::<Vec<_>>()), &json!([""]));
    py_eq(
        &got[""],
        &json!({"today": 1.5, "week": 1.5, "month": 1.5, "at": now - 10.0}),
    );
    // (kept a moment, as any reading is)
    std::fs::remove_file(costs.join("claude-s1.json")).unwrap();
    py_eq(
        &claude_costs(Some(now + 5.0)).unwrap()[""]["today"],
        &json!(1.5),
    );
    // (and on the page, the sign-in's cost)
    write(
        &costs.join("claude-s1.json"),
        &json!({"config": "", "days": {py::day_text(now, false): 2.0}}),
    );
    costs_forget();
    let v = t.accounts(Arc::new(|_: &str| None)).accounts_view(now);
    py_eq(&v["claude"]["cost"]["today"], &json!(2.0));
}

#[test]
fn a_codex_limit_whose_window_is_no_number_is_left_out_and_the_account_stays() {
    // A `window_minutes` that is no number made `codex_limits` raise, and the whole Codex account (who is signed in,
    // its other limit) was gone from the page.
    let _one = serial();
    let t = case();
    write(
        &t.d.join("codex/auth.json"),
        &json!({"OPENAI_API_KEY": "sk-x", "tokens": null}),
    );
    let now = py::timegm((2026, 11, 20, 12, 0, 0)) as f64;
    let lines = [
        json!({"type": "session_meta", "payload": {"id": "x", "cli_version": "0.169.1"}}),
        json!({"type": "event_msg", "timestamp": "2026-11-20T11:30:00.000Z", "payload": {"type": "token_count",
               "rate_limits": {"primary": {"used_percent": 4, "window_minutes": "x"},
                               "secondary": {"used_percent": 31.5, "window_minutes": 300, "resets_in_seconds": 3600}}}}),
    ];
    std::fs::write(
        t.d.join("codex/sessions/2026/11/20/rollout-2026-11-20T11-00-00-x.jsonl"),
        lines
            .map(|l| serde_json::to_string(&l).unwrap() + "\n")
            .concat(),
    )
    .unwrap();
    let at = now - 1800.0;
    let (wins, when) = codex_limits(Some(now)).unwrap();
    py_eq(
        &json!([wins, when]),
        &json!([[{"k": "5h", "mins": 300, "pct": 31.5, "resets": at + 3600.0}], at]),
    );
    let v = t.accounts(Arc::new(|_: &str| None)).accounts_view(now);
    py_eq(
        &json!([v["codex"]["plan"], v["codex"]["limits"][0]["k"]]),
        &json!(["API key", "5h"]),
    );
}

#[test]
fn a_codex_limit_that_cannot_be_read_is_left_out_and_the_account_stays() {
    // Two more words Codex's files may hold that made `codex_limits` raise, and the whole Codex account go from the
    // page: a limit whose `resets_at` is no number, and a line that names "rate_limits" and is JSON but no object.
    // (Fixed in 0.45.1: that limit is left out; that file's word is passed over and the others' read.)
    let _one = serial();
    let t = case();
    write(
        &t.d.join("codex/auth.json"),
        &json!({"OPENAI_API_KEY": "sk-x", "tokens": null}),
    );
    let now = py::timegm((2026, 11, 20, 12, 0, 0)) as f64;
    let lines = [
        json!({"type": "session_meta", "payload": {"id": "x", "cli_version": "0.169.1"}}),
        json!({"type": "event_msg", "timestamp": "2026-11-20T11:30:00.000Z", "payload": {"type": "token_count",
               "rate_limits": {"primary": {"used_percent": 4, "window_minutes": 300, "resets_at": "soon"},
                               "secondary": {"used_percent": 31.5, "window_minutes": 10080, "resets_in_seconds": 3600}}}}),
    ];
    let day = t.d.join("codex/sessions/2026/11/20");
    std::fs::write(
        day.join("rollout-2026-11-20T11-00-00-x.jsonl"),
        lines
            .map(|l| serde_json::to_string(&l).unwrap() + "\n")
            .concat(),
    )
    .unwrap();
    // (written to last: the newest file, whose word is no object)
    std::fs::write(
        day.join("rollout-2026-11-20T11-40-00-y.jsonl"),
        "[\"rate_limits\"]\n",
    )
    .unwrap();
    let at = now - 1800.0;
    let (wins, when) = codex_limits(Some(now)).unwrap();
    py_eq(
        &json!([wins, when]),
        &json!([[{"k": "7d", "mins": 10080, "pct": 31.5, "resets": at + 3600.0}], at]),
    );
    let v = t.accounts(Arc::new(|_: &str| None)).accounts_view(now);
    py_eq(
        &json!([v["codex"]["plan"], v["codex"]["limits"][0]["k"]]),
        &json!(["API key", "7d"]),
    );
}

#[test]
fn codex_s_word_is_found_past_the_newest_files_that_have_not_said_it() {
    // (the six files last written to were read, and one with no usable `rate_limits` line — a thread just begun, a
    // run that has not answered yet — took one of the six places: with several threads begun at once, the page showed
    // no Codex limits, or an old word, until one had answered. The six newest that give a word are read now, out of 24
    // files at most)
    let _one = serial();
    let t = case();
    let now = py::timegm((2026, 11, 20, 12, 0, 0)) as f64;
    let day = t.d.join("codex/sessions/2026/11/20");
    let meta =
        |id: &str| json!({"type": "session_meta", "payload": {"id": id, "cli_version": "0.169.1"}});
    let roll = |name: &str, lines: &[Value], age: f64| {
        let f = day.join(format!("rollout-2026-11-20T{name}.jsonl"));
        std::fs::write(
            &f,
            lines
                .iter()
                .map(|l| serde_json::to_string(l).unwrap() + "\n")
                .collect::<String>(),
        )
        .unwrap();
        utime(&f, now - age);
    };
    // (an older thread that has answered)
    roll(
        "10-00-00-old",
        &[
            meta("old"),
            json!({"type": "event_msg", "timestamp": "2026-11-20T11:00:00.000Z", "payload": {"type": "token_count",
                   "rate_limits": {"primary": {"used_percent": 12.0, "window_minutes": 300, "resets_at": now + 3600.0}, "secondary": null}}}),
        ],
        3600.0,
    );
    // (newer ones that have said nothing yet: begun, or counted with no limits)
    let silent = |i: usize| {
        let id = format!("new{i:02}");
        let mut lines = vec![meta(&id)];
        if i % 2 == 1 {
            lines.push(json!({"type": "event_msg", "timestamp": "2026-11-20T11:59:00.000Z", "payload": {"type": "token_count", "rate_limits": null}}));
        }
        roll(&format!("11-59-{i:02}-{id}"), &lines, 60.0 - i as f64);
    };
    let word =
        json!([[{"k": "5h", "mins": 300, "pct": 12.0, "resets": now + 3600.0}], now - 3600.0]);
    for i in 0..8 {
        silent(i);
    }
    let (w, at) = codex_limits(Some(now)).unwrap();
    py_eq(&json!([w, at]), &word);
    // (no more than 24 files are read: past 23 newer ones that say nothing it is found, past 24 no longer)
    for i in 8..23 {
        silent(i);
    }
    let (w, at) = codex_limits(Some(now)).unwrap();
    py_eq(&json!([w, at]), &word);
    silent(23);
    let (w, at) = codex_limits(Some(now)).unwrap();
    py_eq(&json!([w, at]), &json!([[], 0]));
}

#[test]
fn codex_s_word_is_the_last_line_that_says_the_limits_not_the_last_that_names_them() {
    // (found by the second look at the fix round: a file's word was its last line naming `rate_limits`, and one that
    // names them and says nothing, after one that said them, made the whole file silent: an older figure, or none, was
    // shown. The lines are gone through from the file's end back to the last that says them)
    let _one = serial();
    let t = case();
    let now = py::timegm((2026, 11, 20, 12, 0, 0)) as f64;
    let day = t.d.join("codex/sessions/2026/11/20");
    let said = |at: &str, pct: f64| {
        json!({"type": "event_msg", "timestamp": format!("2026-11-20T{at}.000Z"), "payload": {"type": "token_count",
               "rate_limits": {"primary": {"used_percent": pct, "window_minutes": 300, "resets_at": now + 3600.0}, "secondary": null}}})
    };
    let named = |at: &str, v: Value| json!({"type": "event_msg", "timestamp": format!("2026-11-20T{at}.000Z"), "payload": {"type": "token_count", "rate_limits": v}});
    let lines = [
        serde_json::to_string(
            &json!({"type": "session_meta", "payload": {"id": "a", "cli_version": "0.169.1"}}),
        )
        .unwrap(),
        serde_json::to_string(&said("10:00:00", 12.0)).unwrap(),
        serde_json::to_string(&said("11:00:00", 34.0)).unwrap(),
        serde_json::to_string(&named("11:30:00", Value::Null)).unwrap(),
        serde_json::to_string(&named("11:31:00", json!("soon"))).unwrap(),
        "{\"payload\": {\"rate_limits\": cut short".to_string(),
        "[\"rate_limits\"]".to_string(),
    ];
    let f = day.join("rollout-2026-11-20T10-00-00-a.jsonl");
    std::fs::write(&f, lines.join("\n") + "\n").unwrap();
    utime(&f, now - 60.0);
    let (w, at) = codex_limits(Some(now)).unwrap();
    py_eq(
        &json!([w, at]),
        &json!([[{"k": "5h", "mins": 300, "pct": 34.0, "resets": now + 3600.0}], now - 3600.0]),
    );
}

#[test]
fn a_word_found_further_back_in_a_file_takes_none_of_the_six_places() {
    // (found by the third look at the fix round: a word found back past a line that says nothing took one of the six
    // places, as a file's last word does, and the going through the files ended one file sooner than before: a newer
    // word in the seventh file was not reached, and an older figure was shown. Such a word is compared with the
    // others, and takes no place)
    let _one = serial();
    let t = case();
    let now = py::timegm((2026, 11, 20, 12, 0, 0)) as f64;
    let day = t.d.join("codex/sessions/2026/11/20");
    let said = |at: &str, pct: f64| {
        serde_json::to_string(&json!({"type": "event_msg", "timestamp": format!("2026-11-20T{at}.000Z"), "payload": {"type": "token_count",
               "rate_limits": {"primary": {"used_percent": pct, "window_minutes": 300, "resets_at": now + 3600.0}, "secondary": null}}}))
        .unwrap()
    };
    let nothing = serde_json::to_string(
        &json!({"type": "event_msg", "timestamp": "2026-11-20T11:50:00.000Z",
               "payload": {"type": "token_count", "rate_limits": null}}),
    )
    .unwrap();
    let put = |name: &str, lines: &[String], written: f64| {
        let f = day.join(format!("rollout-2026-11-20T09-00-00-{name}.jsonl"));
        std::fs::write(&f, lines.join("\n") + "\n").unwrap();
        utime(&f, written);
    };
    // (the file written to first holds the newest word; five written to after it hold older ones; the one written to
    // last says an older one still, and then names the limits and says nothing)
    put("a", &[said("11:10:00", 75.0)], now - 600.0);
    for (i, pct) in [20.0, 21.0, 22.0, 23.0, 24.0].into_iter().enumerate() {
        put(
            &format!("b{i}"),
            &[said(&format!("10:0{i}:00"), pct)],
            now - 500.0 + i as f64,
        );
    }
    put("c", &[said("10:00:00", 12.0), nothing], now - 60.0);
    let (w, at) = codex_limits(Some(now)).unwrap();
    py_eq(
        &json!([w, at]),
        &json!([[{"k": "5h", "mins": 300, "pct": 75.0, "resets": now + 3600.0}], now - 3000.0]),
    );
}

#[test]
fn a_program_s_version_is_read_as_far_as_what_it_says_is_text() {
    // `tool_version` read what a program said as UTF-8, and output that is not ended the thread that asks the versions
    // (none asked for half an hour). What cannot be read is passed over, and the version found in the rest.
    let _one = serial();
    let t = case();
    let bin = t.d.join("odd-bin");
    std::fs::create_dir_all(&bin).unwrap();
    let f = bin.join("claude");
    std::fs::write(
        &f,
        "#!/bin/sh\n# a stand-in\nprintf 'Claude \\377\\376 Code 2.1.400\\n'\n",
    )
    .unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(
        tool_version_with(
            &|n: &str| Some(bin.join(n).to_string_lossy().into_owned()),
            "claude"
        ),
        "2.1.400"
    );
}

#[test]
fn the_part_is_a_plugin_on_the_record_and_goes_with_it() {
    let _one = serial();
    let t = case();
    let book = t.book();
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .unwrap();
    rt.block_on(sturnus_kernel::run(|root| async move {
        use sturnus_deck::api;
        let store = sturnus_kernel::plugin_fn(
            api::STORE,
            sturnus_kernel::Inject::default(),
            move |ctx, _| {
                ctx.provide(api::STORE, book.clone())?;
                Ok(())
            },
        );
        let store = root.plugin(&store, Value::Null).unwrap();
        store.settled().await.unwrap();
        let fiber = root.plugin(&plugin(), Value::Null).unwrap();
        fiber.settled().await.unwrap();
        let accts = root.get::<Arc<dyn api::Accounts>>(api::ACCOUNTS).unwrap();
        assert_eq!(accts.agents_view().len(), 3);
        accts.acct_confs_put("claude:x", "/x/conf");
        drop(accts);
        fiber.dispose().await;
        assert!(!root.has(api::ACCOUNTS));
        // (it goes with the record it stands on, and comes back with it)
        let fiber = root.plugin(&plugin(), Value::Null).unwrap();
        fiber.settled().await.unwrap();
        assert!(root.has(api::ACCOUNTS));
        store.dispose().await;
        assert!(!root.has(api::ACCOUNTS));
    }));
}

// ---------- the same files read by the Python and by this ----------

const SIDE: &str = r#"
import importlib.machinery, importlib.util, json, os, sys


def load(name, path):
    loader = importlib.machinery.SourceFileLoader(name, path)
    module = importlib.util.module_from_spec(importlib.util.spec_from_loader(name, loader))
    loader.exec_module(module)
    return module


S = load('sturnus', os.environ['STURNUS_PY'])
plan = json.load(open(sys.argv[2]))


class D:
    pass


for f in ('accounts_view', 'agents_view', 'meta_of'):
    setattr(D, f, getattr(S.Deck, f))
d = D()
d.accts, d.accts_at, d.acct_confs, d.latest, d.latest_at, d.metas = {}, 0, {}, {}, 0, {}
d.book = S.K.Book(os.environ['REC'])
kids = {}


def call(f):
    try:
        return f()
    except Exception as e:
        return {'raised': f'{type(e).__name__}: {e}'}


out = []
for st in plan:
    do, r = st['do'], None
    if do == 'env':
        if st['v'] is None:
            os.environ.pop(st['k'], None)
        else:
            os.environ[st['k']] = st['v']
    elif do == 'write':
        os.makedirs(os.path.dirname(st['path']), exist_ok=True)
        with open(st['path'], 'w') as f:
            f.write(st['text'])
        if st.get('mtime') is not None:
            os.utime(st['path'], (st['mtime'], st['mtime']))
    elif do == 'remove':
        os.remove(st['path'])
    elif do == 'exists':
        r = os.path.exists(st['path'])
    elif do == 'claude_account':
        r = call(lambda: S.claude_account(st['conf']))
    elif do == 'claude_limits':
        r = call(lambda: S.claude_limits(st['conf'], st['now']))
    elif do == 'codex_account':
        r = call(S.codex_account)
    elif do == 'codex_limits':
        r = call(lambda: S.codex_limits(st['now']))
    elif do == 'claude_costs':
        r = call(lambda: S.claude_costs(st['now']))
    elif do == 'costs_forget':
        S._costs.update(at=0.0, swept=0.0, got={})
    elif do == 'tool_version':
        r = S.tool_version(st['name'])
    elif do == 'deck':
        S.CLAUDE_CONF = st['conf']
        d.accts_at, d.acct_confs, d.latest, d.latest_at = st['accts_at'], st['acct_confs'], st['latest'], st['latest_at']
    elif do == 'accounts_view':
        r = d.accounts_view(st['now'])
    elif do == 'agents_view':
        r = d.agents_view()
    elif do == 'add':
        kids[st['k']] = d.book.add('t', '/r/x', 'claude')
    elif do == 'meta_of':
        k = dict(st['row'], id=kids[st['row']['id']])
        r = [d.meta_of(k, st['l'], st['now']), d.book.get(k['id'])['meta']]
    out.append(r)
sys.stdout.write(json.dumps(out))
"#;

/// The made-up files both sides start from: sign-ins, the limits and costs amail noted, Codex's homes. ROOT is the
/// same for both sides (made anew between them).
fn fixture(r: &Path, now: f64) {
    if r.exists() {
        std::fs::remove_dir_all(r).unwrap();
    }
    let j = |p: &str, v: Value| write(&r.join(p), &v);
    // (the usual sign-in, under HOME)
    j(
        "home/.claude.json",
        json!({"oauthAccount": {"emailAddress": "me@example.com", "organizationType": "claude_max", "userRateLimitTier": "default_claude_max_20x"}}),
    );
    j(
        "home/.claude/.credentials.json",
        json!({"claudeAiOauth": {"subscriptionType": "max", "rateLimitTier": "default_claude_max_5x", "accessToken": "never shown"}}),
    );
    j(
        "home/.claude/settings.json",
        json!({"statusLine": {"type": "command", "command": "amail statusline 'x'"}}),
    );
    // (sign-ins in other folders)
    j(
        "c/a/.claude.json",
        json!({"oauthAccount": {"emailAddress": "a@example.com", "displayName": "Ann", "planDisplayName": "Ultra"}}),
    );
    j(
        "c/b/.claude.json",
        json!({"oauthAccount": {"emailAddress": "b@example.com", "fullName": "Bo Li", "planDisplayName": "", "organizationType": "claude_team", "organizationRateLimitTier": "default_raven", "userRateLimitTier": "x_claude_max_５x"}}),
    );
    j(
        "c/c/.claude.json",
        json!({"oauthAccount": {"accountUuid": "cy", "displayName": "Cy", "organizationType": 5}}),
    );
    j(
        "c/c/.credentials.json",
        json!({"claudeAiOauth": {"subscriptionType": "ǆULIA team", "rateLimitTier": "t_7x"}}),
    );
    j(
        "c/c/settings.json",
        json!({"statusLine": {"type": "other", "command": "x"}}),
    );
    j("c/e/.claude.json", json!({}));
    j("c/f/.claude.json", json!([1]));
    std::fs::create_dir_all(r.join("c/g")).unwrap();
    std::fs::write(r.join("c/g/.claude.json"), "{not json").unwrap();
    j(
        "c/h/.claude.json",
        json!({"oauthAccount": {"emailAddress": "h@example.com"}}),
    );
    j("c/h/.credentials.json", json!("a string"));
    j(
        "c/i/.claude.json",
        json!({"oauthAccount": {"emailAddress": 7, "displayName": ["x"]}}),
    );
    j("c/i/.credentials.json", json!({"claudeAiOauth": [1]}));
    j(
        "c/j/.claude.json",
        json!({"oauthAccount": {"emailAddress": "j@example.com"}}),
    );
    j("c/j/settings.json", json!(["no", "dict"]));
    j(
        "c/k/.claude.json",
        json!({"oauthAccount": {"emailAddress": "k@example.com"}}),
    );
    j("c/k/settings.json", json!(0));
    j("c/l/.claude.json", json!({"oauthAccount": "not a dict"}));
    // (the limits amail noted, by sign-in)
    let hash = |conf: &Path| -> String {
        use sha1::Digest;
        sha1::Sha1::digest(conf.to_string_lossy().as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .take(5)
            .collect()
    };
    // (since 0.60 a note says whose account it is, and when each window was heard: without the one it is shown for none,
    // and the other is told in place of when the file was written. A window that cannot be read is none, where the Python
    // gives up the account: that is held to in the test of the limits alone)
    let whose = |c: &Path, mut v: Value| {
        if let (Some(who), Value::Object(o)) = (
            sturnus_mail::statusline::account(&c.to_string_lossy()),
            &mut v,
        ) {
            o.insert("who".into(), json!(who));
        }
        v
    };
    j(
        "mail/limits/claude-default.json",
        whose(
            &r.join("home"),
            json!({"at": now - 30.0, "windows": {"five_hour": {"used_percentage": 12.25, "resets_at": now + 100.0, "heard": now - 30.0}, "seven_day": {"used_percentage": 33, "resets_at": 0}}}),
        ),
    );
    let lim = |name: &str, v: Value| {
        let c = r.join("c").join(name);
        j(
            &format!("mail/limits/claude-{}.json", hash(&c)),
            whose(&c, v),
        );
    };
    lim(
        "a",
        json!({"at": 12.5, "windows": {"five_hour": {"used_percentage": 99.95, "resets_at": now - 1.0}, "seven_day": {"used_percentage": 0.05, "resets_at": now + 50.0, "heard": 12.5}}}),
    );
    lim(
        "b",
        json!({"at": 7, "windows": {"five_hour": {"used_percentage": 1, "heard": 7}}}),
    );
    lim(
        "c",
        json!({"at": 4.5, "windows": {"seven_day": {"used_percentage": 3, "resets_at": null, "seen": 4.5, "heard": 3}}}),
    );
    lim("h", json!({"at": 5, "windows": ["five_hour"]}));
    lim(
        "j",
        json!({"at": 5, "windows": {"five_hour": {"used_percentage": "50"}, "seven_day": {"used_percentage": 1.25, "resets_at": 1e12, "heard": 5}}}),
    );
    // (what the sessions cost, by day)
    let day = |back: f64| py::day_text(now - back * 86400.0, false);
    let cost = |sid: &str, conf: Value, days: Value, at: Value, age: f64| {
        let f = format!("mail/costs/claude-{sid}.json");
        j(
            &f,
            json!({"at": at, "config": conf, "total": 1.0, "days": days}),
        );
        utime(&r.join(&f), now - age);
    };
    let dd = |pairs: &[(String, Value)]| Value::Object(pairs.iter().cloned().collect());
    cost(
        "s1",
        json!(""),
        dd(&[
            (day(0.0), json!(1.5)),
            (day(3.0), json!(2)),
            (day(20.0), json!(4.0)),
            (day(40.0), json!(9.0)),
        ]),
        json!(now),
        0.0,
    );
    cost(
        "s2",
        json!(""),
        dd(&[
            (day(0.0), json!(0.1)),
            (day(0.0), json!(0.2)),
            ("junk".into(), json!("x")),
            (day(1.0), json!(-3)),
            (day(2.0), json!(true)),
            (day(4.0), json!(1e9)),
            (day(5.0), json!(0.33333)),
        ]),
        json!("x"),
        0.0,
    );
    let kconf = r.join("c/a").to_string_lossy().into_owned();
    cost(
        "s3",
        json!(kconf),
        dd(&[(day(6.0), json!(7.0)), (day(29.0), json!(0.005))]),
        json!(now - 3600.0),
        3600.0,
    );
    cost(
        "s4",
        json!(5),
        dd(&[(day(1.0), json!(1.0))]),
        json!([1]),
        0.0,
    );
    cost(
        "s5",
        json!("/x/key"),
        json!(["not", "days"]),
        json!(now - 10.0),
        0.0,
    );
    cost(
        "old",
        json!(""),
        dd(&[(day(50.0), json!(99.0))]),
        json!(now - 50.0 * 86400.0),
        50.0 * 86400.0,
    );
    std::fs::write(r.join("mail/costs/claude-bad.json"), "not json").unwrap();
    // (Codex's homes: none, a key, a sign-in with its windows, tokens that are not)
    std::fs::create_dir_all(r.join("x1")).unwrap();
    j(
        "x2/auth.json",
        json!({"OPENAI_API_KEY": "sk-x", "tokens": null}),
    );
    use base64::Engine;
    let b64 = |d: &Value| {
        base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(serde_json::to_string(d).unwrap())
    };
    let token = |body: &str| format!("{}.{body}.sig", b64(&json!({"alg": "x"})));
    j(
        "x3/auth.json",
        json!({"tokens": {"id_token": token(&b64(&json!({"email": "c@example.com", "name": "Cy", "https://api.openai.com/auth": {"chatgpt_plan_type": "plus_team-ǆx"}})))}}),
    );
    j(
        "x4/auth.json",
        json!({"tokens": {"id_token": "not.a.token"}, "OPENAI_API_KEY": ""}),
    );
    j(
        "x5/auth.json",
        json!({"tokens": {"id_token": token("é-body")}}),
    );
    j(
        "x6/auth.json",
        json!({"tokens": {"id_token": token(&b64(&json!([1, 2])))}}),
    );
    j(
        "x7/auth.json",
        json!({"tokens": {"id_token": token(&b64(&json!({"email": 3})))}}),
    );
    j("x8/auth.json", json!(["a list"]));
    let roll = |home: &str, day: &str, name: &str, stamp: Value, limits: Value, age: f64| {
        let f = format!("{home}/sessions/2026/11/{day}/rollout-2026-11-{day}T{name}.jsonl");
        let text = [
            json!({"type": "session_meta", "payload": {"id": name, "cli_version": "0.169.1"}}),
            json!({"type": "event_msg", "timestamp": stamp, "payload": {"type": "token_count", "rate_limits": limits}}),
        ]
        .map(|l| serde_json::to_string(&l).unwrap() + "\n")
        .concat();
        let f = r.join(f);
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(&f, text).unwrap();
        utime(&f, now - age);
    };
    let t0 = py::timegm((2026, 11, 20, 12, 0, 0)) as f64;
    roll(
        "x3",
        "18",
        "a",
        json!("2026-11-18T09:00:00Z"),
        json!({"primary": {"used_percent": 90.0, "window_minutes": 300, "resets_at": t0 + 99.0}}),
        900.0,
    );
    roll(
        "x3",
        "19",
        "b",
        json!("2026-11-19T09:00:00.5Z"),
        json!({"primary": {"used_percent": 70, "window_minutes": 300, "resets_at": t0 + 99.0}}),
        800.0,
    );
    roll(
        "x3",
        "20",
        "c",
        json!("2026-11-20T11:30:00.000Z"),
        json!({"primary": {"used_percent": 9.0, "window_minutes": 10080, "resets_at": t0 + 5000.0}, "secondary": {"used_percent": 31.55, "window_minutes": 300, "resets_in_seconds": 3600}}),
        700.0,
    );
    roll(
        "x3",
        "20",
        "d",
        json!("2026-11-20T11:45:00Z"),
        json!({"primary": {"used_percent": true, "window_minutes": 4320.9, "resets_at": "1e10"}, "secondary": {"used_percent": 6, "window_minutes": 90}}),
        600.0,
    );
    roll(
        "x3",
        "20",
        "e",
        json!("not a time"),
        json!({"primary": {"used_percent": 1}}),
        500.0,
    );
    roll(
        "x3",
        "20",
        "f",
        json!(null),
        json!({"primary": {"used_percent": 1}}),
        400.0,
    );
    // (fixed in 0.45.1: a file under a day before the last three that have any, written to last and saying the newest
    // word, was here as "g" under the 17th: the Python passes it over, the Rust reads it. Not compared;
    // test_codex_s_newest_word_is_found_under_the_day_its_thread_began holds what the Rust does)
    roll(
        "x9",
        "20",
        "h",
        json!("2026-11-20T11:00:00Z"),
        json!({"primary": {"used_percent": 4, "window_minutes": "x"}}),
        1.0,
    );
    roll(
        "x10",
        "20",
        "i",
        json!("2026-11-20T11:00:00Z"),
        json!({"primary": {"used_percent": 4, "window_minutes": 0, "resets_at": 0}, "secondary": {"used_percent": 2, "window_minutes": 150, "resets_in_seconds": true}}),
        1.0,
    );
    let f = r.join("x11/sessions/2026/11/20/rollout-2026-11-20Tj.jsonl");
    std::fs::create_dir_all(f.parent().unwrap()).unwrap();
    std::fs::write(&f, "[\"rate_limits\"]\n").unwrap();
    // (the conversations a session's model is read from)
    std::fs::write(
        r.join("conv-c.jsonl"),
        serde_json::to_string(&json!({"type": "assistant", "version": "2.1.326", "effort": "high", "message": {"role": "assistant", "model": "claude-fable-5-2"}})).unwrap() + "\n",
    )
    .unwrap();
    std::fs::write(
        r.join("conv-x.jsonl"),
        [
            json!({"type": "session_meta", "payload": {"id": "cx-1", "cli_version": "0.170.0"}}),
            json!({"type": "turn_context", "payload": {"model": "gpt-6.2-sol", "effort": "xhigh"}}),
        ]
        .map(|l| serde_json::to_string(&l).unwrap() + "\n")
        .concat(),
    )
    .unwrap();
    std::fs::write(r.join("conv-none.jsonl"), "{}\n").unwrap();
}

/// The steps both sides go through, in order.
fn plan(r: &Path, now: f64) -> Vec<Value> {
    let p = |x: &str| r.join(x).to_string_lossy().into_owned();
    let t0 = py::timegm((2026, 11, 20, 12, 0, 0)) as f64;
    let mut plan = vec![];
    for conf in [
        "", "c/a", "c/b", "c/c", "c/d", "c/e", "c/f", "c/g", "c/h", "c/i", "c/j", "c/k", "c/l",
    ] {
        let conf = if conf.is_empty() {
            String::new()
        } else {
            p(conf)
        };
        plan.push(json!({"do": "claude_account", "conf": conf}));
        for at in [now, now + 60.0, 0.0] {
            if at != 0.0 || conf.is_empty() {
                plan.push(json!({"do": "claude_limits", "conf": conf, "now": at}));
            }
        }
    }
    for home in [
        "x1", "x2", "x3", "x4", "x5", "x6", "x7", "x8", "x9", "x10", "x11", "nowhere",
    ] {
        plan.push(json!({"do": "env", "k": "CODEX_HOME", "v": p(home)}));
        plan.push(json!({"do": "codex_account"}));
        if home == "x9" {
            // fixed in 0.45.1: a limit whose window is no number is left out, where the Python raises (its account went
            // from the page): not compared (a_codex_limit_whose_window_is_no_number_is_left_out_and_the_account_stays)
            continue;
        }
        if home == "x11" {
            // fixed in 0.45.1: a line that names "rate_limits" and is JSON but no object is passed over, where the
            // Python raises: not compared (a_codex_limit_that_cannot_be_read_is_left_out_and_the_account_stays)
            continue;
        }
        for at in [t0, t0 + 1801.0, t0 + 6000.0] {
            plan.push(json!({"do": "codex_limits", "now": at}));
        }
    }
    plan.push(json!({"do": "env", "k": "CODEX_HOME", "v": null}));
    plan.push(json!({"do": "codex_account"}));
    // (the costs: read, kept a moment, read anew, swept)
    plan.push(json!({"do": "costs_forget"}));
    plan.push(json!({"do": "claude_costs", "now": now}));
    plan.push(json!({"do": "exists", "path": p("mail/costs/claude-old.json")}));
    plan.push(json!({"do": "write", "path": p("mail/costs/claude-s6.json"), "text": "{\"config\": \"\", \"days\": {\"x\": 1}}", "mtime": now}));
    plan.push(json!({"do": "claude_costs", "now": now + 5.0}));
    plan.push(json!({"do": "claude_costs", "now": now + 16.0}));
    // fixed in 0.45.1: a note that is JSON and no dict ("[1]") is passed over, where the Python raises and shows no
    // cost: not compared (a_note_of_costs_that_is_no_dict_is_passed_over_and_the_others_are_added_up)
    plan.push(json!({"do": "claude_costs", "now": now + 4000.0}));
    // (the agents' versions, from the stand-ins; one, `cursor-agent`, that says none)
    for name in ["claude", "codex", "cursor-agent", "pi", "no-such-agent"] {
        plan.push(json!({"do": "tool_version", "name": name}));
    }
    // (the accounts as the page is given them)
    plan.push(json!({"do": "costs_forget"}));
    plan.push(json!({"do": "env", "k": "CODEX_HOME", "v": p("x3")}));
    let confs = json!({"claude:a": p("c/a"), "claude:c": p("c/c"), "claude:f": p("c/f"), "claude:j": p("c/j"), "claude:k": p("c/k"), "claude:key": "/x/key", "claude:none": p("c/d")});
    plan.push(json!({"do": "deck", "conf": "", "accts_at": 0, "acct_confs": confs, "latest": {"claude": "2.1.330", "codex": ""}, "latest_at": now}));
    plan.push(json!({"do": "accounts_view", "now": now}));
    plan.push(json!({"do": "accounts_view", "now": now + 5.0}));
    plan.push(json!({"do": "env", "k": "CODEX_HOME", "v": p("x8")}));
    plan.push(json!({"do": "deck", "conf": p("c/b"), "accts_at": 0, "acct_confs": {"claude": p("c/k"), "claude:e": p("c/e")}, "latest": {"pi": "1.0.0"}, "latest_at": now}));
    plan.push(json!({"do": "accounts_view", "now": t0 + 60.0}));
    plan.push(json!({"do": "agents_view"}));
    // (the model a session runs on)
    plan.push(json!({"do": "add", "k": "k1"}));
    let row = |meta: &str, kind: &str, path: Value| json!({"id": "k1", "meta": meta, "seg": {"kind": kind, "path": path}});
    let l = json!({"id": "claude:abc", "transcript": p("conv-c.jsonl")});
    let steps = [
        (
            row("", "claude", json!(p("conv-c.jsonl"))),
            json!(null),
            now,
        ),
        (row("", "claude", json!(p("conv-c.jsonl"))), l.clone(), now),
        (
            row("", "claude", json!(p("conv-c.jsonl"))),
            l.clone(),
            now + 1.0,
        ),
        (
            row("{\"model\": \"old\"}", "codex", json!(p("conv-x.jsonl"))),
            l.clone(),
            now + 10.0,
        ),
        (row("not json", "codex", json!("")), l.clone(), now + 20.0),
        (
            row("[1]", "codex", json!(p("conv-none.jsonl"))),
            l.clone(),
            now + 30.0,
        ),
        (
            row("", "pi", json!(p("conv-c.jsonl"))),
            l.clone(),
            now + 40.0,
        ),
        (
            row("", "claude", json!(p("gone.jsonl"))),
            json!({}),
            now + 50.0,
        ),
    ];
    for (k, l, at) in steps {
        plan.push(json!({"do": "meta_of", "row": k, "l": l, "now": at}));
    }
    plan
}

/// The steps gone through by this side.
fn rust_side(plan: &[Value], book: Arc<Book>, which: Which) -> Vec<Value> {
    let mut d = Accounts::with(book.clone(), "", which.clone(), Arc::new(|job| job()));
    let mut kids = std::collections::HashMap::new();
    let mut env = EnvGuard::new();
    let said = |r: anyhow::Result<Value>| match r {
        Ok(v) => v,
        Err(e) => {
            let kind = e
                .downcast_ref::<py::Raised>()
                .map_or("?".to_string(), |r| r.kind.clone());
            json!({"raised": format!("{kind}: {e}")})
        }
    };
    let s = |v: &Value| v.as_str().unwrap_or("").to_string();
    let mut out = vec![];
    for st in plan {
        let now = |k: &str| st[k].as_f64().filter(|n| *n != 0.0);
        let r = match st["do"].as_str().unwrap() {
            "env" => {
                match st["v"].as_str() {
                    Some(v) => env.set(&s(&st["k"]), v),
                    None => env.unset(&s(&st["k"])),
                };
                Value::Null
            }
            "write" => {
                let path = s(&st["path"]);
                std::fs::write(&path, s(&st["text"])).unwrap();
                if let Some(t) = st["mtime"].as_f64() {
                    utime(Path::new(&path), t);
                }
                Value::Null
            }
            "remove" => {
                std::fs::remove_file(s(&st["path"])).unwrap();
                Value::Null
            }
            "exists" => json!(Path::new(&s(&st["path"])).exists()),
            "claude_account" => said(claude_account(&s(&st["conf"])).map(Value::Object)),
            "claude_limits" => {
                said(claude_limits(&s(&st["conf"]), now("now")).map(|(w, a)| json!([w, a])))
            }
            "codex_account" => said(codex_account().map(Value::Object)),
            "codex_limits" => said(codex_limits(now("now")).map(|(w, a)| json!([w, a]))),
            "claude_costs" => said(claude_costs(now("now")).map(Value::Object)),
            "costs_forget" => {
                costs_forget();
                Value::Null
            }
            "tool_version" => json!(tool_version(&s(&st["name"]))),
            "deck" => {
                d = Accounts::with(
                    book.clone(),
                    &s(&st["conf"]),
                    which.clone(),
                    Arc::new(|job| job()),
                );
                let mut sv = d.st();
                sv.accts_at = st["accts_at"].as_f64().unwrap();
                sv.acct_confs = st["acct_confs"].as_object().unwrap().clone();
                sv.latest = st["latest"].as_object().unwrap().clone();
                sv.latest_at = st["latest_at"].as_f64().unwrap();
                Value::Null
            }
            "accounts_view" => Value::Object(d.accounts_view(st["now"].as_f64().unwrap())),
            "agents_view" => json!(d.agents_view()),
            "add" => {
                kids.insert(
                    s(&st["k"]),
                    book.add("t", "/r/x", "claude", None, "", None).unwrap(),
                );
                Value::Null
            }
            "meta_of" => {
                let mut k = st["row"].as_object().unwrap().clone();
                let kid = kids[&s(&k["id"])].clone();
                k.insert("id".into(), json!(kid));
                let l = st["l"].as_object();
                let got = d.meta_of(&k, l, st["now"].as_f64().unwrap());
                let row = book.get(&kid).unwrap().unwrap();
                json!([got, row["meta"]])
            }
            other => panic!("no step {other}"),
        };
        out.push(r);
    }
    out
}

#[test]
fn the_same_account_files_read_by_the_python_and_by_this() {
    let _one = serial();
    let (_dir, base) = root("accounts-cross");
    let bin = standins(&base);
    let r = base.join("r");
    let now = (sturnus_base::now() / 60.0).floor() * 60.0;
    let plan = plan(&r, now);
    let plan_file = base.join("plan.json");
    std::fs::write(&plan_file, py::dumps(&json!(plan), true)).unwrap();
    let env = |r: &Path| -> Vec<(&'static str, String)> {
        let p = |x: &str| r.join(x).to_string_lossy().into_owned();
        vec![
            ("HOME", p("home")),
            ("PATH", test_path(&bin)),
            ("AMAIL_HOME", p("mail")),
            ("STURNUS_CACHE", p("cache")),
            ("STURNUS_CONF", p("conf/config.json")),
            ("STURNUS_TASKS", p("state/tasks.db")),
            ("STURNUS_SESSIONS", p("state/sessions.db")),
            ("AMAIL_CLAUDE_SESSIONS", p("none")),
            ("AMAIL_NAME", "cross-test".into()),
            ("REC", p("rec.db")),
        ]
    };
    fixture(&r, now);
    let py_side = python(&base, SIDE, &[&plan_file.to_string_lossy()], &env(&r));
    fixture(&r, now);
    let mut g = EnvGuard::new();
    for (k, v) in env(&r) {
        g.set(k, v);
    }
    g.unset("CODEX_HOME")
        .unset("CLAUDE_CONFIG_DIR")
        .unset("STURNUS_DRY");
    costs_forget();
    let book = Arc::new(Book::new(Some(&r.join("rec.db"))).unwrap());
    let rust = rust_side(
        &plan,
        book,
        Arc::new(|name: &str| sturnus_base::run::which(name)),
    );
    costs_forget();
    // (the Python lists Cursor among the agents, which this does no more after 0.54.0: that one row is taken out of its answer)
    let mut py_side = py::loads(&py_side).unwrap();
    for (step, got) in plan.iter().zip(py_side.as_array_mut().unwrap()) {
        if step["do"] == "agents_view" {
            got.as_array_mut()
                .unwrap()
                .retain(|a| a["kind"] != "cursor");
        }
    }
    same(&plan, &py::dumps(&py_side, true), &rust);
}
