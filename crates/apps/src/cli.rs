//! `amail app …`: what a session, a program or the person at a terminal asks of the apps.
//!
//! Nothing here reaches the deck over the network: what is asked is left as a small file in the mail home's `apps/`,
//! which the plugin takes in at its next pass (within a few seconds), and what is read comes from `apps.json`, which
//! the plugin writes there when something changes, and from the apps' logs, which are plain files. A session that
//! asks is told by mail what came of it.

use serde_json::{Map, Value, json};

use super::{a_command, a_name, a_path, an_address};

/// What a session is told of the apps as it begins (while the plugin is on).
pub const BLURB: &str = "Programs this machine keeps running (\"apps\": a monitor, a console, a small web tool) are \
sturnus's to run, not a background shell's: in the program's folder `amail app add --name NAME --run \"COMMAND\"` \
(its port comes as $PORT; --build and --test where it has them), then `amail app deploy NAME` builds, tests and \
starts it anew and mails you how it went; the person opens it from the desk. `amail app list` shows what runs, \
`amail app log NAME` what one printed; a program says how it is with `amail app tell --level ok|warn|alert \"text\"`.";

const USAGE: &str = "usage: amail app list | show NAME | url NAME | log NAME [-n LINES] [--deploy]
       amail app add --name NAME (--run COMMAND | --url ADDRESS) [--port PORT|auto] [--path /PATH]
                     [--build COMMAND] [--test COMMAND] [--folder DIR] [--tell SESSION] [--start]
       amail app deploy NAME | test NAME | cancel NAME | start NAME | stop NAME | restart NAME
       amail app tell [--app NAME] [--level info|ok|warn|alert] TEXT
An app is a program sturnus keeps running here (started in its folder with PORT set, started again when it ends),
or only an address it looks at. `add` in the program's folder hands it over; `deploy` builds, tests and starts it
anew, and mail tells you how it went. A program of an app says how it is with `tell` (it is known by the
STURNUS_APP_ID it was started with).";

/// The plugin's commands as `amail help` has its own.
pub const HELP: &str = "  amail app list | show NAME | url NAME | log NAME [-n LINES] [--deploy]
                              the apps: programs sturnus keeps running on this machine (a monitor, a console, a small
                              web tool) and addresses it looks at; how each stands, its address, what it printed
  amail app add --name NAME (--run COMMAND | --url ADDRESS) [--port PORT|auto] [--path /PATH]
                [--build COMMAND] [--test COMMAND] [--folder DIR] [--tell SESSION] [--start]
                              hand a program over, from its folder: sturnus starts it there with PORT set, starts it
                              again when it ends, and the person opens it from the desk. Said again under the same
                              NAME, it changes that app. SESSION: who is woken when the app raises an alert
  amail app deploy NAME | test NAME | cancel NAME | start NAME | stop NAME | restart NAME
                              deploy: build, test, then start anew (a test that fails leaves what runs alone); mail
                              tells you how it went. cancel: give up the deploy or test under way
  amail app tell [--app NAME] [--level info|ok|warn|alert] TEXT
                              a program says how it is (known by the STURNUS_APP_ID it runs with): shown with the app;
                              an alert also reaches the session named for it";

/// The value after the flag K, when it is there.
fn opt<'a>(a: &'a [String], k: &str) -> Option<&'a str> {
    a.iter()
        .position(|x| x == k)
        .and_then(|i| a.get(i + 1))
        .map(String::as_str)
}

/// The words of A that are neither one of the flags WITH a value, nor that value, nor one of the flags ALONE.
fn words<'a>(a: &'a [String], with: &[&str], alone: &[&str]) -> Vec<&'a str> {
    let mut out = vec![];
    let mut skip = false;
    for x in a {
        if skip {
            skip = false;
        } else if with.contains(&x.as_str()) {
            skip = true;
        } else if !alone.contains(&x.as_str()) {
            out.push(x.as_str());
        }
    }
    out
}

/// What the plugin last wrote of the apps (`apps.json`): none when it never did.
fn listed() -> Option<Vec<Value>> {
    let j = sturnus_mail::get(&sturnus_mail::at(&["apps.json"]))?;
    Some(j.get("apps")?.as_array()?.clone())
}

/// Whether the plugin is at work: the deck runs, and the settings have the plugin on.
fn at_work() -> bool {
    sturnus_mail::deck().is_some()
        && sturnus_deck::builtins::is_on(&sturnus_deck::config::Config::load(), super::APPS)
}

fn one<'a>(apps: &'a [Value], name: &str) -> Option<&'a Value> {
    let key = super::name_key(name);
    apps.iter().find(|a| {
        a["name"]
            .as_str()
            .is_some_and(|n| super::name_key(n) == key)
    })
}

fn text(v: &Value, k: &str) -> String {
    v[k].as_str().unwrap_or("").to_string()
}

/// A line on an app: its name, how it stands, where it is, and what it last said.
fn line(a: &Value) -> String {
    let mut s = format!("{}: {}", text(a, "name"), text(a, "state"));
    if !text(a, "busy").is_empty() {
        s += &format!(" ({} under way)", text(a, "busy"));
    }
    if !text(a, "url").is_empty() {
        s += &format!("  {}", text(a, "url"));
    }
    if !text(a, "say").is_empty() {
        s += &format!("  [{}] {}", text(a, "level"), text(a, "say"));
    }
    if !text(a, "why").is_empty() {
        s += &format!("  ({})", text(a, "why"));
    }
    s
}

/// The last N lines of the file at PATH, as text.
fn tail(path: &str, n: usize) -> String {
    let Ok(bytes) = std::fs::read(path) else {
        return String::new();
    };
    let all = String::from_utf8_lossy(&bytes[bytes.len().saturating_sub(1 << 20)..]).into_owned();
    let lines: Vec<&str> = all.lines().collect();
    lines[lines.len().saturating_sub(n)..].join("\n")
}

/// The command: ME as `--as` named it (else who this is, by the session it runs in; a program that is no session is
/// `app`), ARGS after the word `app`. What to print and the code to end with.
pub fn run(as_name: Option<&str>, args: &[String]) -> (String, i32) {
    let fail = |msg: &str| (format!("amail: {msg}"), 2);
    let Some(what) = args.first().map(String::as_str) else {
        return (USAGE.to_string(), 0);
    };
    let a = &args[1..];
    if matches!(what, "help" | "-h" | "--help") {
        return (USAGE.to_string(), 0);
    }
    // ---------- reading ----------
    if matches!(what, "list" | "show" | "url" | "log") {
        // (what one printed is a file and can be read whenever; how the apps stand is known only to a deck at work)
        let Some(apps) = listed().filter(|_| what == "log" || at_work()) else {
            return fail(
                "nothing is known of apps now: sturnus is not running, or its apps plugin is off",
            );
        };
        if what == "list" {
            if apps.is_empty() {
                return (
                    "no apps yet (amail app add --name NAME --run \"COMMAND\")".into(),
                    0,
                );
            }
            return (apps.iter().map(line).collect::<Vec<_>>().join("\n"), 0);
        }
        let rest = words(a, &["-n"], &["--deploy"]);
        let [name] = rest[..] else {
            return (USAGE.to_string(), 2);
        };
        let Some(app) = one(&apps, name) else {
            return fail(&format!("there is no app called “{name}” (amail app list)"));
        };
        return match what {
            "url" if text(app, "url").is_empty() => fail(&format!("the app “{name}” has no page")),
            "url" => (text(app, "url"), 0),
            "log" => {
                let n = opt(a, "-n")
                    .and_then(|n| n.parse().ok())
                    .unwrap_or(40usize)
                    .clamp(1, 2000);
                let k = if a.iter().any(|x| x == "--deploy") {
                    "deploy_log"
                } else {
                    "log"
                };
                (tail(&text(app, k), n), 0)
            }
            _ => {
                let mut s = line(app);
                for (k, label) in [
                    ("kind", "kind"),
                    ("folder", "folder"),
                    ("rev", "runs commit"),
                    ("by", "added by"),
                    ("log", "log"),
                    ("deploy_log", "deploy log"),
                ] {
                    if !text(app, k).is_empty() {
                        s += &format!("\n  {label}: {}", text(app, k));
                    }
                }
                if let Some(d) = app["dep"].as_object() {
                    s += &format!(
                        "\n  last deploy: {} ({})",
                        if d.get("ok") == Some(&json!(true)) {
                            "ok"
                        } else {
                            "failed"
                        },
                        d.get("what").and_then(Value::as_str).unwrap_or("")
                    );
                }
                (s, 0)
            }
        };
    }
    // ---------- asking ----------
    let me = match as_name {
        Some(n) => n.to_string(),
        None => sturnus_mail::whoami(None)
            .ok()
            .flatten()
            .unwrap_or_else(|| "app".into()),
    };
    let mut r = Map::new();
    r.insert("do".into(), json!(what));
    r.insert("from".into(), json!(me));
    r.insert("at".into(), json!(sturnus_base::now()));
    let said = match what {
        "add" => {
            let flags = [
                "--name", "--run", "--url", "--port", "--path", "--build", "--test", "--folder",
                "--tell",
            ];
            if !words(a, &flags, &["--start"]).is_empty() {
                return (USAGE.to_string(), 2);
            }
            let Some(name) = opt(a, "--name").and_then(a_name) else {
                return fail("add: --name is needed, one line of at most 40 characters");
            };
            for k in ["--run", "--build", "--test"] {
                if let Some(c) = opt(a, k) {
                    if a_command(c).is_none() {
                        return fail(&format!("add: {k} is one line of at most 2000 characters"));
                    }
                    r.insert(k[2..].into(), json!(c));
                }
            }
            if let Some(u) = opt(a, "--url") {
                if an_address(u).is_none() {
                    return fail(
                        "add: --url is a whole http or https address with no name and password in it",
                    );
                }
                r.insert("url".into(), json!(u));
            }
            if opt(a, "--run").is_none_or(str::is_empty) && opt(a, "--url").is_none() {
                // (neither: only a change of an app there is already, which the deck judges)
                if listed().is_none_or(|apps| one(&apps, &name).is_none()) {
                    return fail(
                        "add: --run COMMAND is needed (sturnus runs it), or --url ADDRESS (it runs elsewhere)",
                    );
                }
            }
            if let Some(p) = opt(a, "--path") {
                if a_path(p).is_none() {
                    return fail("add: --path begins with / and has no space in it");
                }
                r.insert("path".into(), json!(p));
            }
            if let Some(p) = opt(a, "--port") {
                if p != "auto" && p.parse::<u16>().is_err() {
                    return fail("add: --port is a number from 0 to 65535 (0: no page), or auto");
                }
                r.insert("port".into(), json!(p));
            }
            let cwd = std::env::current_dir()
                .map(|d| d.to_string_lossy().into_owned())
                .unwrap_or_default();
            if let Some(v) = opt(a, "--folder") {
                // (the deck takes a whole path: one given from where the command is run is made whole here)
                let whole = if v.starts_with('/') || v.starts_with('~') {
                    sturnus_base::py::expanduser(v)
                } else {
                    sturnus_base::py::pjoin(&cwd, v)
                };
                r.insert("folder".into(), json!(sturnus_base::py::normpath(&whole)));
            }
            if let Some(v) = opt(a, "--tell") {
                r.insert("tell".into(), json!(v));
            }
            if a.iter().any(|x| x == "--start") {
                r.insert("start".into(), json!(true));
            }
            r.insert("cwd".into(), json!(cwd));
            r.insert("name".into(), json!(name));
            format!(
                "handed to sturnus: the app “{name}”; mail tells you what came of it (within a few seconds)"
            )
        }
        "deploy" | "test" | "start" | "stop" | "restart" | "cancel" => {
            let [name] = &words(a, &[], &[])[..] else {
                return (USAGE.to_string(), 2);
            };
            if listed().is_some_and(|apps| one(&apps, name).is_none()) {
                return fail(&format!("there is no app called “{name}” (amail app list)"));
            }
            r.insert("name".into(), json!(name));
            match what {
                "deploy" => format!(
                    "handed to sturnus: “{name}” is built, tested and started anew; mail tells you how it went"
                ),
                "test" => {
                    format!("handed to sturnus: “{name}” is tested; mail tells you how it went")
                }
                "cancel" => format!(
                    "handed to sturnus: the deploy or test of “{name}” under way is given up; what runs is left as it is"
                ),
                _ => format!(
                    "handed to sturnus: {what} “{name}” (amail app show \"{name}\" in a few seconds)"
                ),
            }
        }
        "tell" => {
            let rest = words(a, &["--app", "--level"], &[]);
            let name = opt(a, "--app").map(String::from).or_else(|| {
                std::env::var("STURNUS_APP_NAME")
                    .ok()
                    .filter(|n| !n.is_empty())
            });
            let Some(name) = name else {
                return fail(
                    "tell: which app? --app NAME (a program sturnus runs has it as STURNUS_APP_NAME)",
                );
            };
            let level = opt(a, "--level").unwrap_or("info");
            if !["info", "ok", "warn", "alert"].contains(&level) {
                return fail("tell: --level is info, ok, warn or alert");
            }
            let words = rest.join(" ");
            if words.trim().is_empty() {
                return fail("tell: what does it say?");
            }
            r.insert("name".into(), json!(name));
            // (a program the deck runs is known by the id it was started with, whatever the app is called by now)
            if opt(a, "--app").is_none()
                && let Ok(id) = std::env::var("STURNUS_APP_ID")
            {
                r.insert("id".into(), json!(id));
            }
            r.insert("level".into(), json!(level));
            r.insert(
                "text".into(),
                json!(sturnus_base::py::head(words.trim(), 1000)),
            );
            String::new()
        }
        _ => return (USAGE.to_string(), 2),
    };
    // (nothing is left lying for a deck that is not there, or for a plugin that is off: what was asked would be done
    // whenever that came back, long after it was meant. A program's own words are then not worth a line, nor an
    // error: it goes on with its work.)
    if !at_work() {
        return if what == "tell" {
            (String::new(), 0)
        } else {
            fail("nothing takes it in now: sturnus is not running, or its apps plugin is off")
        };
    }
    // (what a program says of itself is named apart from what is asked for: the deck takes what is asked first, and
    // lets the oldest words of a program that says too much go unread)
    let kind = if what == "tell" { ".tell" } else { "" };
    let put = sturnus_mail::path(&[
        "apps",
        &format!(
            "{:.6}-{}{kind}.json",
            sturnus_base::now(),
            std::process::id()
        ),
    ])
    .and_then(|f| sturnus_mail::put(&f, &Value::Object(r), None));
    if let Err(e) = put {
        return (format!("amail: it could not be handed over: {e}"), 1);
    }
    (said, 0)
}

/// `amail [--as NAME] app …` as a program: prints, and gives the code to end with.
pub fn program(as_name: Option<&str>, args: &[String]) -> i32 {
    use std::io::Write;
    let (said, code) = run(as_name, args);
    if !said.is_empty() {
        let _ = if code == 0 {
            writeln!(std::io::stdout(), "{said}")
        } else {
            writeln!(std::io::stderr(), "{said}")
        };
    }
    code
}
