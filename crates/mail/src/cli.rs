//! amail's command line, parsed by hand as the Python parses it: the forms it takes are the contract.

use crate::channels::{TOPIC_MAX, chan_name};
use crate::{
    Closed, Exit, Fields, Held, KINDS, Obj, channels, deck, deck_session, exit, get, guard, hhmm,
    is_value_error, kind_of, listdir, member_of, news, news_text, now, path, posts, project_of,
    put, py, rows, send_guarded, sent_text, show, status_text, take, task_do, task_get, task_me,
    task_text, task_who, tasks_query, topic_close, topic_find, topic_n, topic_new, topic_posts,
    topics, value_error, wake_mail, watch, whoami,
};
use serde_json::{Value, json};

pub const HELP: &str = include_str!("help.txt");

/// What is printed, as `print` prints it.
struct Out(String);

impl Out {
    fn print(&mut self, s: &str) {
        self.0.push_str(s);
        self.0.push('\n');
    }
}

/// `opt(a, flag, default)`: the word after FLAG.
pub fn opt<'a>(a: &'a [String], flag: &str) -> Option<&'a str> {
    let i = a.iter().position(|x| x == flag)?;
    a.get(i + 1).map(String::as_str)
}

/// The words of A that are not options (VALUED take the word after them).
pub fn words(a: &[String], valued: &[&str], bare: &[&str]) -> Vec<String> {
    let mut out = Vec::new();
    let mut skip = false;
    for x in a {
        if skip {
            skip = false;
        } else if valued.contains(&x.as_str()) {
            skip = true;
        } else if !bare.contains(&x.as_str()) {
            out.push(x.clone());
        }
    }
    out
}

/// `os.path.expanduser` of `~` and `~/…`.
fn expanduser(p: &str) -> String {
    let home = sturnus_base::paths::home().to_string_lossy().into_owned();
    if p == "~" {
        home
    } else if let Some(rest) = p.strip_prefix("~/") {
        format!("{}/{rest}", home.trim_end_matches('/'))
    } else {
        p.to_string()
    }
}

fn cwd() -> anyhow::Result<String> {
    Ok(std::env::current_dir()?.to_string_lossy().into_owned())
}

/// A channel's key: TO (a key, a project's name, "workspace", a folder), else my project's (sturnus's view, else the
/// git repository this runs in), else my workspace's.
pub fn resolve(me: Option<&str>, to: Option<&str>) -> anyhow::Result<String> {
    let mine = deck_session(deck().as_ref(), me.unwrap_or_default());
    let chs = channels()?;
    if let Some(to) = to.filter(|t| !t.is_empty()) {
        if chs.contains_key(to) {
            return Ok(to.to_string());
        }
        if to == "workspace" {
            if let Some(Value::Object(w)) = mine.get("workspace").filter(|w| py::truthy(w)) {
                return Ok(crate::chan_ensure(w)?);
            }
            return Err(value_error(
                "sturnus knows no workspace of yours (it has to run): post to a project instead",
            ));
        }
        let hit: Vec<&String> = chs
            .iter()
            .filter(|(_, m)| m.get("name").and_then(Value::as_str) == Some(to))
            .map(|(k, _)| k)
            .collect();
        if hit.len() == 1 {
            return Ok(hit[0].clone());
        }
        if let Some(p) = project_of(&expanduser(to)) {
            return Ok(crate::chan_ensure(&p)?);
        }
        let mut names: Vec<String> = chs.keys().map(|k| chan_name(&chs, k)).collect();
        names.sort();
        let there = if chs.is_empty() {
            String::new()
        } else {
            format!(" (there are: {})", names.join(", "))
        };
        return Err(value_error(format!("no channel called {to}{there}")));
    }
    let here = project_of(&cwd()?);
    for c in [
        mine.get("project").and_then(Value::as_object).cloned(),
        here,
        mine.get("workspace").and_then(Value::as_object).cloned(),
    ]
    .into_iter()
    .flatten()
    {
        if !c.is_empty() {
            return Ok(crate::chan_ensure(&c)?);
        }
    }
    Err(value_error(
        "you are in no project: amail post --to NAME (a project, or \"workspace\")",
    ))
}

const TASK_CMDS: [&str; 10] = [
    "list", "all", "search", "show", "add", "start", "update", "done", "drop", "leave",
];
const TASK_VALUED: [&str; 7] = [
    "--to",
    "--now",
    "--next",
    "--title",
    "--status",
    "--decided",
    "--result",
];

fn task_cmd(me: Option<&str>, a: &[String], out: &mut Out) -> anyhow::Result<i32> {
    let (cmd, a) = match a.first() {
        Some(c) if TASK_CMDS.contains(&c.as_str()) => (c.as_str(), &a[1..]),
        _ => ("list", a),
    };
    let who = task_who(me);
    if cmd == "search" {
        let ws = words(a, &TASK_VALUED, &[]).join(" ");
        if ws.is_empty() {
            return Err(exit("usage: amail task search WORDS"));
        }
        let ts = tasks_query(None, Closed::All, Some(&ws), 40, 5.0, None)?;
        let text: Vec<String> = ts.iter().map(|t| task_text(t, false)).collect();
        out.print(&if text.is_empty() {
            format!("no task mentions {ws}")
        } else {
            text.join("\n")
        });
        return Ok(0);
    }
    if cmd == "list" || cmd == "all" {
        let key = resolve(me, opt(a, "--to"))?;
        let all = cmd == "all";
        let ts = tasks_query(
            Some(&key),
            if all { Closed::All } else { Closed::No },
            None,
            500,
            5.0,
            if all { None } else { Some(false) },
        )?;
        let text: Vec<String> = ts.iter().map(|t| task_text(t, false)).collect();
        out.print(&if text.is_empty() {
            format!(
                "no {}tasks on {} (amail task add \"what\")",
                if all { "" } else { "open " },
                chan_name(&channels()?, &key)
            )
        } else {
            text.join("\n")
        });
        return Ok(0);
    }
    let mut fields = Obj::new();
    for k in ["now", "next", "title", "status"] {
        if let Some(v) = opt(a, &format!("--{k}")) {
            fields.insert(k.into(), json!(v));
        }
    }
    if let Some(decided) = opt(a, "--decided").filter(|d| !d.is_empty()) {
        let (topic, what) = decided.split_once(':').unwrap_or(("", decided));
        fields.insert(
            "decisions".into(),
            json!([{"topic": topic, "what": what, "by": "agent"}]),
        );
    }
    if let Some(r) = opt(a, "--result").filter(|r| !r.is_empty()) {
        fields.insert("results".into(), json!([r]));
    }
    let rest = words(a, &TASK_VALUED, &[]);
    if cmd == "add" {
        if rest.is_empty() {
            return Err(exit(
                "usage: amail task add TITLE... [--now T] [--next T] [--status S] [--to CH]",
            ));
        }
        let key = resolve(me, opt(a, "--to"))?;
        if fields.s("status") == Some("doing") {
            fields.insert("session".into(), task_me(me)?);
        }
        let chs = channels()?;
        let name = crate::chan(&chs, &key)
            .and_then(|m| m.get("name"))
            .cloned()
            .unwrap_or(Value::Null);
        let mut op = Obj::new();
        op.insert("do".into(), json!("add"));
        op.insert("who".into(), json!(who));
        op.insert("scope".into(), json!(key));
        op.insert("scope_name".into(), name);
        op.insert("title".into(), json!(rest.join(" ")));
        op.extend(fields);
        let tid = task_do(Value::Object(op))?.unwrap_or_else(|| "None".into());
        out.print(&format!(
            "task {tid} on {}. When you take it up: amail task start {tid}",
            chan_name(&channels()?, &key)
        ));
        return Ok(0);
    }
    if rest.is_empty() {
        return Err(exit(format!("usage: amail task {cmd} ID")));
    }
    let t = task_get(&rest[0])?;
    let (id, title) = (t.str_or("id", ""), t.str_or("title", ""));
    if cmd == "show" {
        out.print(&task_text(&t, true));
        return Ok(0);
    }
    if cmd == "leave" {
        task_do(json!({"do": "unlink", "who": who, "id": id, "session": {"name": me}}))?;
        out.print(&format!("{id} «{title}»: no longer linked to you"));
        return Ok(0);
    }
    match cmd {
        "start" => {
            fields.insert("status".into(), json!("doing"));
            fields.insert("session".into(), task_me(me)?);
        }
        "done" => {
            fields.insert("status".into(), json!("done"));
            fields.insert("session".into(), task_me(me)?);
        }
        "drop" => {
            fields.insert("status".into(), json!("dropped"));
        }
        _ if fields.is_empty() => {
            return Err(exit(
                "usage: amail task update ID [--now T] [--next T] [--title T] [--status todo|doing|waiting|backlog] [--decided \"topic: what\"] [--result T]",
            ));
        }
        _ => {
            fields.insert("session".into(), task_me(me)?);
        }
    }
    let mut op = Obj::new();
    op.insert("do".into(), json!("set"));
    op.insert("who".into(), json!(who));
    op.insert("id".into(), json!(id));
    op.extend(fields);
    task_do(Value::Object(op))?;
    let said = match cmd {
        "start" => "under way, linked to you",
        "done" => "done",
        "drop" => "dropped",
        _ => "updated",
    };
    out.print(&format!("{id} «{title}»: {said}"));
    Ok(0)
}

fn members_text(t: &Obj) -> String {
    t.get("members")
        .and_then(Value::as_array)
        .map(|m| m.iter().map(py::py_str).collect::<Vec<_>>().join(", "))
        .unwrap_or_default()
}

fn max_text(t: &Obj) -> String {
    t.get("max")
        .map(py::py_str)
        .unwrap_or_else(|| TOPIC_MAX.to_string())
}

fn channel_cmd(me: &str, c: &str, a: &[String], out: &mut Out) -> anyhow::Result<i32> {
    if c == "post" {
        let topic = opt(a, "--topic");
        let text = py::strip(&words(a, &["--to", "--topic"], &[]).join(" ")).to_string();
        if text.is_empty() {
            return Err(exit(
                "usage: amail post TEXT... [--topic ID] [--to CHANNEL]",
            ));
        }
        let key = match topic.filter(|t| !t.is_empty()) {
            Some(t) => topic_find(t)?.0,
            None => Some(resolve(Some(me), opt(a, "--to"))?),
        };
        let Some(key) = key else {
            return Err(value_error(format!(
                "no discussion {} (amail topics)",
                topic.unwrap_or("None")
            )));
        };
        let (m, said) = crate::post_guarded(me, &key, &text, topic, None, now(), &guard::limits())?;
        // (one called by mail whose mail a guard did not send is not called: what follows says why)
        let unmailed: Vec<&str> = said
            .iter()
            .filter_map(|s| match s {
                guard::Said::Unmailed { to, .. } => Some(to.as_str()),
                _ => None,
            })
            .collect();
        let to: Vec<String> = m
            .get("to")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .map(py::py_str)
                    .filter(|n| !unmailed.contains(&n.as_str()))
                    .collect()
            })
            .unwrap_or_default();
        let mut line = format!("posted on {}", chan_name(&channels()?, &key));
        if let Some(t) = topic.filter(|t| !t.is_empty()) {
            line += &format!(", in discussion {t}");
        }
        if !to.is_empty() {
            line += &format!("; calls {}", to.join(", "));
            if deck().is_none() {
                line += " (sturnus is not running: they read it at their next turn)";
            }
        }
        if m.t("held") {
            line += &format!(
                ". @all on a channel of {} sessions wakes nobody: they read it at their next turn; call the ones you need by name",
                m.str_or("held", "")
            );
        }
        out.print(&line);
        for s in &said {
            out.print(&s.text(now()));
        }
        return Ok(0);
    }
    if c == "topics" {
        let keys = if a.iter().any(|x| x == "--to") {
            vec![resolve(Some(me), opt(a, "--to"))?]
        } else {
            member_of(me)?
        };
        let all = a.iter().any(|x| x == "--all");
        let mut lines = Vec::new();
        for k in &keys {
            for t in topics(k)? {
                if all || !t.t("closed") {
                    lines.push(format!(
                        "{}  «{}» on {}: {}; {}/{} posts{}",
                        t.str_or("id", ""),
                        t.str_or("title", ""),
                        chan_name(&channels()?, k),
                        members_text(&t),
                        topic_n(k, &t)?,
                        max_text(&t),
                        if t.t("closed") { " (closed)" } else { "" }
                    ));
                }
            }
        }
        out.print(&if lines.is_empty() {
            "no open discussions on your channels (--all: closed ones too)".into()
        } else {
            lines.join("\n")
        });
        return Ok(0);
    }
    if c == "topic" {
        if a.first().map(String::as_str) == Some("close") {
            let (key, t) = topic_find(a.get(1).map(String::as_str).unwrap_or(""))?;
            let (Some(key), Some(t)) = (key, t) else {
                return Err(value_error("usage: amail topic close ID (amail topics)"));
            };
            topic_close(me, &key, t.s("id").unwrap_or(""))?;
            out.print(&format!(
                "closed discussion {} «{}»",
                t.str_or("id", ""),
                t.str_or("title", "")
            ));
            return Ok(0);
        }
        if a.is_empty() || a[0].starts_with("--") {
            return Err(exit(
                "usage: amail topic TITLE [--invite A,B] [--max N] [--to CHANNEL] [TEXT...]",
            ));
        }
        let key = resolve(Some(me), opt(a, "--to"))?;
        let invite: Vec<String> = opt(a, "--invite")
            .unwrap_or("")
            .split(',')
            .map(|x| py::strip(x).to_string())
            .filter(|x| !x.is_empty())
            .collect();
        let maxn = match opt(a, "--max") {
            None | Some("") => None,
            Some(m) => Some(py::py_int(m).ok_or_else(|| {
                value_error(format!(
                    "invalid literal for int() with base 10: {}",
                    py::repr_str(m)
                ))
            })?),
        };
        let text =
            py::strip(&words(&a[1..], &["--invite", "--max", "--to"], &[]).join(" ")).to_string();
        let t = topic_new(me, &key, &a[0], &text, &invite, maxn)?;
        out.print(&format!(
            "discussion {} «{}» on {} with {}; closes after {} posts. Post in it: amail post --topic {} \"...\"{}",
            t.str_or("id", ""),
            t.str_or("title", ""),
            chan_name(&channels()?, &key),
            members_text(&t),
            max_text(&t),
            t.str_or("id", ""),
            if deck().is_some() { "" } else { " (sturnus is not running: the invited read it at their next turn)" }
        ));
        return Ok(0);
    }
    // read
    if let Some(topic) = opt(a, "--topic").filter(|t| !t.is_empty()) {
        let (key, t) = topic_find(topic)?;
        let (Some(key), Some(t)) = (key, t) else {
            return Err(value_error(format!("no discussion {topic} (amail topics)")));
        };
        let n = topic_n(&key, &t)?;
        let chs = channels()?;
        out.print(&format!(
            "Discussion {topic} «{}» on {} ({}; {n}/{} posts{}):",
            t.str_or("title", ""),
            chan_name(&chs, &key),
            members_text(&t),
            max_text(&t),
            if t.t("closed") { ", closed" } else { "" }
        ));
        let meta = crate::chan(&chs, &key).cloned().unwrap_or_default();
        let items: Vec<(Obj, Obj)> = topic_posts(&key, &t)?
            .into_iter()
            .map(|p| (meta.clone(), p))
            .collect();
        out.print(&news_text(me, &items, false, false)?);
        return Ok(0);
    }
    let only = if a.iter().any(|x| x == "--to") {
        Some(resolve(Some(me), opt(a, "--to"))?)
    } else {
        None
    };
    if member_of(me)?.is_empty() {
        let k = match &only {
            Some(o) if !o.is_empty() => o.clone(),
            _ => resolve(Some(me), None)?,
        };
        crate::join(me, &k, None, false)?;
    }
    if a.iter().any(|x| x == "--all") {
        let keys = match &only {
            Some(o) if !o.is_empty() => vec![o.clone()],
            _ => member_of(me)?,
        };
        for key in keys {
            let ps = posts(&key, 0.0, None, Some(30))?;
            let chs = channels()?;
            let name = chan_name(&chs, &key);
            out.print(&if ps.is_empty() {
                format!("Channel {name}: nothing posted yet")
            } else {
                format!("Channel {name}, the last {} posts:", ps.len())
            });
            if !ps.is_empty() {
                let meta = crate::chan(&chs, &key).cloned().unwrap_or_default();
                let items: Vec<(Obj, Obj)> = ps.into_iter().map(|p| (meta.clone(), p)).collect();
                out.print(&news_text(me, &items, false, false)?);
            }
        }
        return Ok(0);
    }
    let wait = a.iter().any(|x| x == "--wait");
    let mut t = 600.0;
    if wait
        && let Some(w) = opt(a, "--wait")
            .filter(|w| !w.is_empty() && w.chars().all(|c| c.is_ascii_digit() || c == '.'))
    {
        t = py::float_of(w).ok_or_else(|| {
            value_error(format!(
                "could not convert string to float: {}",
                py::repr_str(w)
            ))
        })?;
    }
    let end = now() + t;
    loop {
        let items = news(me, false, true, only.as_deref())?;
        if !items.is_empty() {
            out.print(&news_text(me, &items, true, false)?);
            return Ok(0);
        }
        if !wait || now() >= end {
            break;
        }
        std::thread::sleep(std::time::Duration::from_secs(2));
    }
    let chs = channels()?;
    let keys = match &only {
        Some(o) if !o.is_empty() => vec![o.clone()],
        _ => member_of(me)?,
    };
    let names: Vec<String> = keys.iter().map(|k| chan_name(&chs, k)).collect();
    out.print(&format!(
        "no new posts on {}{} (amail read --all: the last ones)",
        names.join(", "),
        if wait {
            format!(" in {}s", t.trunc() as i64)
        } else {
            String::new()
        }
    ));
    Ok(if wait { 2 } else { 0 })
}

const FILE_USAGE: &str = "usage: amail file PATH [--name NAME] [--note TEXT] [--for MATTER]";

const PACK_USAGE: &str = "usage: amail pack FILE [--for FOLDER] / amail pack patch FILE [--for FOLDER] / amail pack check FILE / amail pack format";

/// A package's file read: the JSON in it. Exit: a file that cannot be read, is more than a package may be, or is not
/// JSON.
fn pack_file(file: &str) -> anyhow::Result<Value> {
    let no = |why: String| exit(format!("amail: pack: {file}: {why}"));
    let size = std::fs::metadata(file)
        .map_err(|e| no(format!("cannot be read ({e})")))?
        .len();
    if size > 2 * crate::PACK_BYTES as u64 {
        return Err(no("more than a package may be".into()));
    }
    let text = std::fs::read_to_string(file).map_err(|e| no(format!("cannot be read ({e})")))?;
    serde_json::from_str(text.trim_start_matches('\u{feff}'))
        .map_err(|e| no(format!("not JSON ({e})")))
}

fn run(argv: &[String], out: &mut Out) -> anyhow::Result<i32> {
    let mut argv = argv;
    let mut as_: Option<&str> = None;
    if argv.len() >= 2 && argv[0] == "--as" {
        as_ = Some(&argv[1]);
        argv = &argv[2..];
    }
    // (the index, a topic, or everything: `help`; and `WORD --help`, the topic a command's word leads to)
    if argv.is_empty() || matches!(argv[0].as_str(), "-h" | "--help" | "help") {
        return match crate::help::said(argv.get(1).map(String::as_str)) {
            Ok(text) => {
                out.print(&text);
                Ok(0)
            }
            Err(why) => Err(anyhow::Error::new(Exit {
                code: 2,
                msg: Some(why),
            })),
        };
    }
    if matches!(argv.get(1).map(String::as_str), Some("-h" | "--help"))
        && let Some(text) = crate::help::topic_text(&argv[0])
    {
        out.print(&text);
        return Ok(0);
    }
    let (c, a) = (argv[0].as_str(), &argv[1..]);
    match c {
        "hook" => {
            crate::hook(a.first().map(String::as_str).unwrap_or("claude"));
            return Ok(0);
        }
        "prepush" => return Ok(crate::prepush()),
        "selftest" => {
            let me = std::env::current_exe()?;
            out.print(&crate::selftest::selftest(&me)?);
            return Ok(0);
        }
        "status" => {
            out.print(&status_text(a.first().map(String::as_str))?);
            return Ok(0);
        }
        "locks" => {
            let d = crate::dir(&["locks"])?;
            let mut lines = Vec::new();
            for f in listdir(&d)?.into_iter().filter(|f| f.ends_with(".json")) {
                if let Some(Value::Object(l)) = get(&d.join(f)).filter(py::truthy) {
                    let note = l
                        .get("note")
                        .filter(|v| py::truthy(v))
                        .map(py::py_str)
                        .unwrap_or_default();
                    lines.push(format!(
                        "{} {}: {} since {} ({note})",
                        l.str_or("repo", "None"),
                        l.str_or("branch", "None"),
                        l.str_or("holder", "None"),
                        hhmm(l.f("since").unwrap_or(0.0))
                    ));
                }
            }
            out.print(&if lines.is_empty() {
                "no locks".into()
            } else {
                lines.join("\n")
            });
            return Ok(0);
        }
        "install" => {
            out.print(&crate::install()?);
            return Ok(0);
        }
        "install-git" => {
            out.print(&crate::install_git(
                a.first().map(String::as_str).unwrap_or("."),
            )?);
            return Ok(0);
        }
        "uninstall" => {
            out.print(&crate::uninstall()?);
            return Ok(0);
        }
        // (a project's package: what one is, and a file checked against it, are anyone's to ask)
        "pack" if a.first().is_some_and(|x| x == "format") && a.len() == 1 => {
            out.print(sturnus_package::DOC.trim_end());
            return Ok(0);
        }
        "pack" if a.first().is_some_and(|x| x == "check") => {
            if a.len() != 2 {
                return Err(exit(PACK_USAGE));
            }
            let (faults, counts) = sturnus_package::check(&pack_file(&a[1])?);
            out.print(sturnus_package::said(&faults, &counts).trim_end());
            return Ok(if faults.is_empty() { 0 } else { 1 });
        }
        "uninstall-git" => {
            out.print(&crate::uninstall_git(
                a.first().map(String::as_str).unwrap_or("."),
            )?);
            return Ok(0);
        }
        _ => {}
    }
    let me = whoami(as_)?;
    if c == "whoami" {
        out.print(
            me.as_deref()
                .unwrap_or("(unknown: pass --as NAME or set AMAIL_NAME)"),
        );
        return Ok(if me.is_some() { 0 } else { 1 });
    }
    if c == "task" {
        return task_cmd(me.as_deref(), a, out).map_err(|e| {
            if e.downcast_ref::<Exit>().is_some() {
                e
            } else {
                exit(format!("amail: {e}"))
            }
        });
    }
    let Some(me) = me else {
        return Err(exit(
            "amail: who are you? pass --as NAME (your name is in your session start note) or set AMAIL_NAME",
        ));
    };
    let me = me.as_str();
    if c == "rename" {
        // (the one rule of a session's name, `guard::name_refused`: also that of a session another asks the deck for)
        let new = a.first().map(String::as_str).unwrap_or("");
        match crate::guard::name_refused(new) {
            Some(crate::guard::NameRefused::Shape) => {
                return Err(exit("usage: amail rename NEW (letters, digits, _ . -)"));
            }
            // (the person's, the deck's and the mailbox's names, and the word for everyone: a session that took one
            // would be counted by no guard, and its mail be the person's word)
            Some(crate::guard::NameRefused::Reserved) => {
                return Err(exit(format!(
                    "amail: {new} is not a name a session can take"
                )));
            }
            None => {}
        }
        if new == me {
            // (fixed in 0.45.1: the Python wrote board/<name>.json and then removed it, and the entry was gone)
            out.print(&format!("{me} is already called {new}"));
            return Ok(0);
        }
        // (nor one that differs from another's in capitals alone, which is that one's mailbox on a Mac: `folded`)
        if let Some(held) = crate::name_held(new)?.filter(|n| n != me) {
            return Err(exit(format!("amail: {held} is taken")));
        }
        let Some(Value::Object(mut e)) = get(&crate::board_file(me)?).filter(py::truthy) else {
            return Err(exit(format!("amail: {me} is not on the board yet")));
        };
        // (what the person said to it goes along: their mail to the name it leaves too, which is noted by name and may
        // not have been seen by its hook yet. And from when it has the new one: mail to that name before was for the
        // one that had it (`guard::mailed_as`), but where the deck kept the name for it (`guard::name_since`))
        let at = now();
        guard::sort_out(me, &mut e, at);
        let said = guard::said_to(&e).max(guard::mailed_as(me, &e));
        e.insert("said_at".into(), json!(said));
        e.insert("named_at".into(), json!(guard::name_since(at)));
        e.insert("name".into(), json!(new));
        let (was, its) = (crate::board_file(me)?, crate::board_file(new)?);
        put(&its, &Value::Object(e), None)?;
        // (two names that differ in capitals alone are one file on a Mac, and taking the old one away took the entry:
        // there it is given its new spelling)
        if crate::who::one_file(&was, &its) {
            std::fs::rename(&was, &its)?;
        } else {
            std::fs::remove_file(&was)?;
        }
        for box_ in ["new", "cur"] {
            // (its mail moves with it)
            let src = crate::dir(&["mail", me, box_])?;
            for f in listdir(&src)? {
                std::fs::rename(src.join(&f), path(&["mail", new, box_, &f])?)?;
            }
        }
        crate::move_member(me, new)?; // (and its places on channels and in discussions)
        out.print(&format!("{me} is now {new}"));
        return Ok(0);
    }
    if matches!(c, "post" | "read" | "topic" | "topics") {
        return channel_cmd(me, c, a, out).map_err(|e| {
            if is_value_error(&e) {
                exit(format!("amail: {e}"))
            } else {
                e
            }
        });
    }
    if c == "send" || c == "ask" {
        if a.len() < 2 {
            return Err(exit(format!("usage: amail {c} TO TEXT...")));
        }
        let flags: Vec<String> = KINDS.iter().map(|k| format!("--{k}")).collect();
        let kind = KINDS
            .iter()
            .find(|k| a.iter().any(|x| *x == format!("--{k}")))
            .copied();
        let text = a[1..]
            .iter()
            .filter(|x| !flags.contains(x))
            .cloned()
            .collect::<Vec<_>>()
            .join(" ");
        if c == "ask" {
            out.print(&crate::ask(me, &a[0], &text)?);
            return Ok(0);
        }
        let sent = send_guarded(me, &a[0], &text, kind, false, now(), &guard::limits())?;
        match &sent.said {
            // (not sent: the same text again, a burst)
            Some(s) if !s.written() => return Err(exit(format!("amail: {}", s.text(now())))),
            Some(s) => out.print(&s.text(now())),
            None => out.print(&sent_text(&a[0], &sent.names, &kind_of(&text, kind))?),
        }
        return Ok(0);
    }
    if c == "show" {
        let o = |k: &str| opt(a, k).unwrap_or("");
        let rest: Vec<&String> = a
            .iter()
            .enumerate()
            .filter(|(i, x)| {
                !matches!(x.as_str(), "--name" | "--for")
                    && (*i == 0 || !matches!(a[i - 1].as_str(), "--name" | "--for"))
            })
            .map(|(_, x)| x)
            .collect();
        if rest.len() != 1 {
            return Err(exit("usage: amail show URL [--name NAME] [--for MATTER]"));
        }
        match show(me, rest[0], o("--name"), o("--for"), None) {
            Ok(s) => out.print(&s),
            Err(e) if is_value_error(&e) => return Err(exit(format!("amail: {e}"))),
            Err(e) => return Err(e),
        }
        return Ok(0);
    }
    if c == "file" {
        // (a file made for the person to read, kept with its matter)
        let rest = words(a, &["--name", "--note", "--for"], &[]);
        if rest.len() != 1 {
            return Err(exit(FILE_USAGE));
        }
        let o = |k: &str| opt(a, k).unwrap_or("");
        match crate::hand_file(
            me,
            &rest[0],
            opt(a, "--name"),
            o("--note"),
            o("--for"),
            None,
        ) {
            Ok(s) => out.print(&s),
            Err(e) if is_value_error(&e) => return Err(exit(format!("amail: {e}"))),
            Err(e) => return Err(e),
        }
        return Ok(0);
    }
    if c == "pack"
        && words(a, &["--for"], &[])
            .first()
            .is_some_and(|x| x == "patch")
    {
        // (a patch: only what changed. Its form is checked here, as it would be laid over an empty package; whether the
        // package it makes is a good one is sturnus's to say, which has the package)
        let rest = words(a, &["--for"], &[]);
        if rest.len() != 2 {
            return Err(exit(PACK_USAGE));
        }
        let patch = pack_file(&rest[1])?;
        if let Err(faults) = sturnus_package::apply(&json!({}), &patch) {
            for f in &faults {
                out.print(&format!("- {f}"));
            }
            return Err(exit(
                "amail: pack patch: not handed in: the file is not as a patch's form says (amail pack format, \"A patch\")",
            ));
        }
        match crate::pack_patch(me, &patch, opt(a, "--for").unwrap_or(""), None) {
            Ok(s) => out.print(&s),
            Err(e) if is_value_error(&e) => return Err(exit(format!("amail: {e}"))),
            Err(e) => return Err(e),
        }
        return Ok(0);
    }
    if c == "pack" {
        let rest = words(a, &["--for"], &[]);
        if rest.len() != 1 {
            return Err(exit(PACK_USAGE));
        }
        let doc = pack_file(&rest[0])?;
        let (faults, counts) = sturnus_package::check(&doc);
        if !faults.is_empty() {
            out.print(sturnus_package::said(&faults, &counts).trim_end());
            return Err(exit(
                "amail: pack: not handed in: the file is not as the format says (amail pack format)",
            ));
        }
        match crate::pack(me, &doc, opt(a, "--for").unwrap_or(""), None) {
            Ok(s) => out.print(&s),
            Err(e) if is_value_error(&e) => return Err(exit(format!("amail: {e}"))),
            Err(e) => return Err(e),
        }
        return Ok(0);
    }
    if c == "wake" {
        let Some(to) = a.first() else {
            return Err(exit("usage: amail wake NAME"));
        };
        let n = wake_mail(me, to)?;
        let held = crate::held_mail(me, to)?;
        if n == 0 && held > 0 {
            out.print(&format!(
                "your mail to {to} is held ({held}): it reads it at the next turn the person starts with it, or once the person has spoken to you, and `amail wake` does not change that"
            ));
            return Ok(0);
        }
        out.print(&if n > 0 {
            format!(
                "{n} unread note{} of yours to {to}: for it to act on now{}",
                if n > 1 { "s" } else { "" },
                if deck().is_some() {
                    "; sturnus wakes it when idle"
                } else {
                    " (sturnus is not running: it reads them at its next step or turn)"
                }
            )
        } else {
            format!("nothing of yours waits unread for {to}: it has read what you sent")
        });
        return Ok(0);
    }
    if c == "inbox" {
        let mails = take(me, a.iter().any(|x| x == "--peek"), false, None, Held::Hand)?;
        out.print(&if mails.is_empty() {
            "no new mail".into()
        } else {
            crate::mail_text(me, &mails)
        });
        return Ok(0);
    }
    if c == "wait" && a.first().is_some_and(|x| !x.starts_with("--")) {
        let on = a[0].as_str();
        let until = opt(a, "--until");
        let d = deck();
        let known = d
            .as_ref()
            .and_then(|d| d.get("sessions"))
            .and_then(Value::as_object)
            .is_some_and(|s| s.contains_key(on));
        if !rows()?.contains_key(on) && !known {
            return Err(exit(format!(
                "amail: no session called {on} (amail status)"
            )));
        }
        watch(me, on, until, None)?;
        if deck().is_none() {
            out.print("noted, but sturnus is not running, so nobody checks it; `amail wait` (no name) waits here for mail");
            return Ok(0);
        }
        let when = match until.filter(|u| !u.is_empty()) {
            Some(u) => format!("this holds: {u}"),
            None => "it stops".into(),
        };
        out.print(&format!(
            "watching {on}: you get mail (and are woken when idle) when {when}"
        ));
        return Ok(0);
    }
    if c == "wait" {
        let mut t = 900.0;
        if let Some(i) = a.iter().position(|x| x == "--timeout") {
            let Some(w) = a.get(i + 1) else {
                anyhow::bail!("IndexError: list index out of range")
            };
            t = py::float_of(w).ok_or_else(|| {
                anyhow::anyhow!("could not convert string to float: {}", py::repr_str(w))
            })?;
        }
        let end = now() + t;
        while now() < end {
            let mails = take(me, false, false, None, Held::Leave)?;
            if !mails.is_empty() {
                out.print(&crate::mail_text(me, &mails));
                return Ok(0);
            }
            std::thread::sleep(std::time::Duration::from_secs(2));
        }
        out.print(&format!(
            "[amail] no mail for {me} in {}s. The board:\n{}",
            t.trunc() as i64,
            status_text(None)?
        ));
        return Ok(2);
    }
    if c == "lock" || c == "unlock" {
        let repo = a
            .iter()
            .enumerate()
            .find(|(i, x)| {
                !x.starts_with("--")
                    && (*i == 0 || !matches!(a[i - 1].as_str(), "--branch" | "--note"))
            })
            .map(|(_, x)| x.as_str())
            .unwrap_or(".");
        let value = |flag: &str, default: &str| -> anyhow::Result<String> {
            match a.iter().position(|x| x == flag) {
                None => Ok(default.to_string()),
                Some(i) => a
                    .get(i + 1)
                    .cloned()
                    .ok_or_else(|| anyhow::anyhow!("IndexError: list index out of range")),
            }
        };
        let force = a.iter().any(|x| x == "--force");
        let (branch, note) = (value("--branch", "main")?, value("--note", "")?);
        let said = if c == "lock" {
            crate::lock(me, repo, &branch, &note, force)?
        } else {
            crate::unlock(me, repo, force)?
        };
        out.print(&said);
        return Ok(0);
    }
    Err(exit(format!("amail: unknown command {c} (amail help)")))
}

/// `amail ARGS…`: what it prints goes to stdout, its errors to stderr; the exit code.
/// The program `amail`, ARGS being what follows its name. Everything that is amail runs this one function: this
/// crate's own `amail`, and `sturnus` started by that name or with that word (the program a release holds).
pub fn program(args: Vec<String>) -> i32 {
    // (Claude Code's status line runs at every redraw: nothing else is done for it; `statusline --help` is its topic)
    if args.first().map(String::as_str) == Some("statusline")
        && !matches!(args.get(1).map(String::as_str), Some("-h" | "--help"))
    {
        return crate::statusline::statusline(&args[1..]);
    }
    main(args)
}

/// Every command but the status line (see `program`, which is what a program calls).
pub fn main(args: Vec<String>) -> i32 {
    use std::io::Write;
    let mut out = Out(String::new());
    let r = run(&args, &mut out);
    let _ = std::io::stdout().write_all(out.0.as_bytes());
    let _ = std::io::stdout().flush();
    match r {
        Ok(code) => code,
        Err(e) => match e.downcast_ref::<Exit>() {
            Some(x) => {
                if let Some(m) = &x.msg {
                    let _ = writeln!(std::io::stderr(), "{m}");
                }
                x.code
            }
            None => {
                let _ = writeln!(std::io::stderr(), "amail: {e}");
                1
            }
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(a: &[&str]) -> Vec<String> {
        a.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn words_and_options_are_read_as_the_python_reads_them() {
        let a = v(&["fix", "it", "--to", "proj", "--now", "half", "--wake"]);
        assert_eq!(opt(&a, "--to"), Some("proj"));
        assert_eq!(opt(&a, "--next"), None);
        assert_eq!(opt(&v(&["x", "--to"]), "--to"), None);
        assert_eq!(words(&a, &["--to", "--now"], &[]), ["fix", "it", "--wake"]);
        assert_eq!(words(&a, &["--to", "--now"], &["--wake"]), ["fix", "it"]);
        assert!(
            HELP.starts_with("amail - mail and a status board")
                && HELP.ends_with("also mid-work.\n")
        );
    }
}
