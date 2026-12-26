//! Mail: between two sessions (or to all of them, or to the person), in maildir-like folders: mail/NAME/new for what
//! is unread, mail/NAME/cur for what was handed over. And a web page put in front of the person (shows/).

use crate::{Fields, Obj, dir, get, guard, hhmm, listdir, now, path, put, py, uid, value_error};
use serde_json::{Value, json};
use std::collections::HashSet;

/// What mail can be: all but a note (fyi) do not wait for the reader's next turn.
pub const KINDS: [&str; 4] = ["fyi", "question", "block", "wake"];

/// The kind asked for, else a question when TEXT asks one (a question mark at its end or before a space), else a note.
pub fn kind_of(text: &str, kind: Option<&str>) -> String {
    if let Some(k) = kind.filter(|k| KINDS.contains(k)) {
        return k.to_string();
    }
    let cs: Vec<char> = text.chars().collect();
    let asks = cs
        .iter()
        .enumerate()
        .any(|(i, &c)| (c == '?' || c == '？') && (i + 1 == cs.len() || py::isspace(cs[i + 1])));
    if asks { "question" } else { "fyi" }.to_string()
}

/// sturnus's view of the sessions (what each is doing and how it stands), when it runs: else None.
pub fn deck() -> Option<Obj> {
    deck_last().filter(deck_runs)
}

/// Whether the one that wrote the view D runs.
pub fn deck_runs(d: &Obj) -> bool {
    let t = d.get("at").map(py::num).unwrap_or(Some(0.0));
    t.is_some_and(|t| now() - t < 30.0)
}

/// The last view it wrote, however long ago that was.
pub fn deck_last() -> Option<Obj> {
    let d = get(&path(&["deck.json"]).ok()?)?;
    d.as_object().filter(|d| !d.is_empty()).cloned()
}

/// `((deck() or {}).get('sessions') or {}).get(me) or {}`: sturnus's view of one session.
pub fn deck_session(d: Option<&Obj>, me: &str) -> Obj {
    d.and_then(|d| d.get("sessions"))
        .and_then(Value::as_object)
        .and_then(|s| s.get(me))
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default()
}

/// Mail TEXT from FRM to TO (a name, "user" for the person, or "all": sturnus passes it on to the sessions it concerns
/// when it runs). The names it went to. Through the guards (`send_guarded`), without what one of them said: where a
/// session sends (`amail send`, `ask`, a channel's calls) that is `send_guarded`'s, which tells it.
pub fn send(
    frm: &str,
    to: &str,
    text: &str,
    kind: Option<&str>,
    routed: bool,
) -> std::io::Result<Vec<String>> {
    Ok(send_guarded(frm, to, text, kind, routed, now(), &guard::limits())?.names)
}

/// What a mail came to: the names it went to, and what a guard said of it, if anything (not sent: no names; or held
/// for its reader).
#[derive(Debug, Default)]
pub struct Sent {
    pub names: Vec<String>,
    pub said: Option<guard::Said>,
}

/// `send` through the guards against mail that runs on (`guard`): NOW is their clock (the mail is stamped with the
/// system's), LIM their numbers. Mail to or from the person, the deck or the mailbox itself, and mail the deck routes
/// (ROUTED: it was judged when it was written to all), is not counted. To all it is one mail for guards 1 and 2, and
/// one of the sender's broadcasts for 3 and 4 (held for every reader, or in the note the deck passes on). Mail from the
/// person to a session is the person speaking to it (`guard::person_spoke`). Mail held for its reader and not read yet
/// holds the same sender's later mail to it behind it (to all as well, reader by reader where the copies are written).
pub fn send_guarded(
    frm: &str,
    to: &str,
    text: &str,
    kind: Option<&str>,
    routed: bool,
    now: f64,
    lim: &guard::Limits,
) -> std::io::Result<Sent> {
    deliver(frm, to, text, kind, routed, now, lim, None)
}

/// A note to all that the deck passes on to TO, one of the sessions it concerns (FRM's, TEXT, KIND as amail left it in
/// `route/`, MARKS: its held marks): as `send` with ROUTED, held as the note was, or behind mail of FRM's held there.
pub fn pass_on(
    frm: &str,
    to: &str,
    text: &str,
    kind: Option<&str>,
    marks: Option<&guard::Marks>,
) -> std::io::Result<Vec<String>> {
    Ok(deliver(
        frm,
        to,
        text,
        kind,
        true,
        now(),
        &guard::Limits::default(),
        marks.cloned(),
    )?
    .names)
}

/// `send_guarded`, with MARKS for every copy (a note to all passed on held).
#[allow(clippy::too_many_arguments)]
fn deliver(
    frm: &str,
    to: &str,
    text: &str,
    kind: Option<&str>,
    routed: bool,
    now: f64,
    lim: &guard::Limits,
    marks: Option<guard::Marks>,
) -> std::io::Result<Sent> {
    let kind = kind_of(text, kind);
    if frm == "user" && !guard::exempt(to) && !routed {
        // (the person spoke to it: noted before the mail is there to be taken, so that the hook that hands it over
        // hands over what was held too)
        guard::person_spoke(to, now);
    }
    let gate = if routed || guard::exempt(to) {
        None
    } else {
        guard::Gate::open(frm, now, lim)
    };
    let to_key = if to == "all" {
        "all".to_string()
    } else {
        guard::key(to)
    };
    if let Some(no) = gate.as_ref().and_then(|g| g.refused(&to_key, to, text)) {
        return Ok(Sent {
            names: vec![],
            said: Some(no),
        });
    }
    let noted = |g: &Option<guard::Gate>| {
        if let Some(g) = g {
            g.sent(&[(guard::Kind::Mail, to_key.clone())], text);
        }
    };
    let mut sent = Sent::default();
    // (one of the sender's broadcasts over the limit: held for every reader, and the person told once)
    let all_hold = match &gate {
        Some(g) if to == "all" => g.hold_all(),
        _ => None,
    };
    if let (Some(h), Some(g)) = (&all_hold, &gate) {
        g.told(h);
        sent.said = Some(guard::Said::Held(h.clone()));
    }
    let marks = all_hold.as_ref().map(guard::Marks::of).or(marks);
    if to == "all" && !routed && deck().is_some() {
        // (sturnus passes it on to the sessions it concerns, held if it is)
        let f = path(&["route", &format!("{:.6}-{}.json", crate::now(), uid(8))])?;
        let mut r = json!({"from": frm, "text": text, "kind": kind, "at": crate::now()});
        if let Some(m) = &marks {
            m.put(&mut r);
        }
        put(&f, &r, None)?;
        noted(&gate);
        sent.names = vec!["(the sessions it concerns, by sturnus)".into()];
        return Ok(sent);
    }
    let names = if to == "all" {
        everyone()?
    } else {
        vec![to.to_string()]
    };
    let mut behind = Vec::new();
    for n in names {
        if n == frm {
            continue;
        }
        let (copy, hold) = match &marks {
            Some(m) => (Some(m.clone()), None),
            None => match held_behind(frm, &n) {
                // (behind mail of the sender's held there: it carries that one's marks, its why among them)
                Some(m) => {
                    behind.push(n.clone());
                    (Some(m), None)
                }
                None => match &gate {
                    Some(g) if to != "all" => match g.hold(&n) {
                        Some(h) => (Some(guard::Marks::of(&h)), Some(h)),
                        None => (None, None),
                    },
                    _ => (None, None),
                },
            },
        };
        write_one(frm, &n, text, &kind, to == "all" || routed, copy.as_ref())?;
        if let (Some(h), Some(g)) = (hold, &gate) {
            g.told(&h);
            sent.said = Some(guard::Said::Held(h));
        }
        sent.names.push(n);
    }
    if !behind.is_empty() && sent.said.is_none() {
        sent.said = Some(guard::Said::Behind {
            with: behind.join(", "),
        });
    }
    if !sent.names.is_empty() {
        noted(&gate);
    }
    Ok(sent)
}

/// One mail written into TO's mailbox, held with MARKS when there are any.
fn write_one(
    frm: &str,
    to: &str,
    text: &str,
    kind: &str,
    all: bool,
    marks: Option<&guard::Marks>,
) -> std::io::Result<()> {
    let id = uid(12);
    let mut m = json!({"id": id, "from": frm, "to": to, "text": text, "at": crate::now(), "all": all, "kind": kind});
    if let Some(h) = marks {
        h.put(&mut m);
    }
    put(
        &path(&["mail", to, "new", &format!("{:.6}-{id}.json", crate::now())])?,
        &m,
        None,
    )
}

/// The marks of the newest mail held for TO and not read yet that counts as from FRM (`guard::counted_from`): while
/// there is one, FRM's later mail to TO is held behind it. None between the person, the deck or the mailbox and
/// another, and when TO has no mailbox (nothing made).
fn held_behind(frm: &str, to: &str) -> Option<guard::Marks> {
    if guard::exempt(frm) || guard::exempt(to) || frm == to || to == "all" {
        return None;
    }
    let d = crate::at(&["mail", to, "new"]);
    let mut names = listdir(&d).ok()?;
    names.sort();
    // (one the person released by speaking to FRM since it was written holds nothing behind it)
    let mut release = Release::new(guard::person_at);
    names
        .iter()
        .rev()
        .filter(|f| f.ends_with(".json"))
        .filter_map(|f| crate::get_obj(&d.join(f)))
        .filter(|m| m.t("held") && guard::counted_from(m) == frm && release.held(m))
        .find_map(|m| guard::Marks::read(&m))
}

/// The deck's notice to WATCHER that WATCHED stopped, or what else a watch on it comes to (`amail wait`, `amail ask`):
/// mail from `sturnus`, KIND, as before, but for guards 3 and 4 a mail from WATCHED to WATCHER, a line of its own
/// kind in WATCHED's log (guards 1 and 2 do not apply to it). Over the limit, or behind mail of WATCHED's held there,
/// it is written held, marked as from WATCHED (`held_from`), and the person is told once, as for mail; the deck wakes
/// nobody for it. Between the person, the deck or the mailbox and another it is the deck's plain mail.
pub fn send_notice(
    watched: &str,
    watcher: &str,
    text: &str,
    kind: Option<&str>,
    now: f64,
    lim: &guard::Limits,
) -> std::io::Result<Sent> {
    if guard::exempt(watched) || guard::exempt(watcher) || watched == watcher || watcher == "all" {
        return send_guarded("sturnus", watcher, text, kind, false, now, lim);
    }
    let gate = guard::Gate::open(watched, now, lim);
    let (marks, said, hold) = match held_behind(watched, watcher) {
        Some(m) => (
            Some(m),
            Some(guard::Said::Behind {
                with: watcher.to_string(),
            }),
            None,
        ),
        None => match gate.as_ref().and_then(|g| g.hold(watcher)) {
            Some(h) => (
                Some(guard::Marks::of(&h)),
                Some(guard::Said::Held(h.clone())),
                Some(h),
            ),
            None => (None, None, None),
        },
    };
    let marks = marks.map(|mut m| {
        m.from = Some(watched.to_string());
        m
    });
    write_one(
        "sturnus",
        watcher,
        text,
        &kind_of(text, kind),
        false,
        marks.as_ref(),
    )?;
    if let Some(g) = &gate {
        g.sent(&[(guard::Kind::Watch, guard::key(watcher))], text);
        if let Some(h) = &hold {
            g.told(h);
        }
    }
    Ok(Sent {
        names: vec![watcher.to_string()],
        said,
    })
}

/// Everyone on the board, and every live Claude session.
pub fn everyone() -> std::io::Result<Vec<String>> {
    let mut all: Vec<String> = crate::board()?.keys().cloned().collect();
    all.extend(
        crate::claude_sessions()
            .iter()
            .map(|s| crate::name_str(s.get("name"))),
    );
    all.sort();
    all.dedup();
    Ok(all)
}

/// What a sender is told: who it went to, and when that reader gets it — a note to an idle session waits until the
/// person next talks to it, which its sender should know (and can change: amail wake).
pub fn sent_text(to: &str, sent: &[String], kind: &str) -> std::io::Result<String> {
    if sent.is_empty() {
        return Ok("nobody to send to".into());
    }
    if to == "all" || to == "user" || sent != [to] {
        return Ok(format!("sent to {}", sent.join(", ")));
    }
    let rows = crate::rows()?;
    let Some(e) = rows
        .get(to)
        .and_then(Value::as_object)
        .filter(|e| !e.is_empty())
    else {
        return Ok(format!(
            "sent to {to} (not on the board yet: it reads mail when its hooks first run)"
        ));
    };
    let st = e.get("state").filter(|v| py::truthy(v)).map(py::py_str);
    let shown = st.clone().unwrap_or_else(|| "idle".into());
    let note = kind == "fyi";
    let st = st.as_deref();
    Ok(if st == Some("ended") || st == Some("gone") {
        format!("sent to {to}, which has exited: it reads this only if it is started again")
    } else if st == Some("working") {
        if note {
            format!(
                "sent to {to} (at work): a note, handed over when its turn ends; `amail wake {to}` hands it over at its next step"
            )
        } else {
            format!("sent to {to} (at work): handed over at its next step")
        }
    } else if st == Some("waiting") {
        format!(
            "sent to {to} (stopped at a prompt of the person's): it reads this once it works again"
        )
    } else if note {
        format!(
            "sent to {to} ({shown}): a note waits for its next turn, and it starts none by itself. If it should act on this now: amail wake {to}"
        )
    } else if deck().is_none() {
        format!(
            "sent to {to} ({shown}): it reads this at its next turn (sturnus is not running, so nobody wakes it)"
        )
    } else if e.s("kind") != Some("codex") && !(e.t("tmux") || e.t("zellij")) {
        format!(
            "sent to {to} ({shown}): sturnus wakes it if it can type into its terminal (it is in no Zellij or tmux pane amail knows of); else it reads this at its next turn"
        )
    } else {
        format!("sent to {to} ({shown}): sturnus wakes it now")
    })
}

/// Whether `urllib.parse.urlsplit` (Python 3.9) takes URL as an http or https address with a host, no name and
/// password, and a port it can read.
fn url_ok(url: &str) -> bool {
    let Some(rest) = url
        .strip_prefix("http://")
        .or_else(|| url.strip_prefix("https://"))
    else {
        return false;
    };
    // (the host part runs to the first / ? #)
    let netloc = &rest[..rest.find(['/', '?', '#']).unwrap_or(rest.len())];
    if netloc.contains('[') != netloc.contains(']') {
        return false; // ("Invalid IPv6 URL")
    }
    if !netloc.is_ascii() {
        // (characters like ℀ that expand to 'a/c' under NFKC, which IDNA uses)
        use unicode_normalization::UnicodeNormalization;
        let n: String = netloc.chars().filter(|c| !"@:#?".contains(*c)).collect();
        let n2: String = n.nfkc().collect();
        if n != n2 && n2.contains(['/', '?', '#', '@', ':']) {
            return false;
        }
    }
    let (userinfo, hostinfo) = match netloc.rfind('@') {
        Some(i) => (Some(&netloc[..i]), &netloc[i + 1..]),
        None => (None, netloc),
    };
    let (hostname, port) = match hostinfo.split_once('[') {
        Some((_, br)) => {
            let (h, p) = br.split_once(']').unwrap_or((br, ""));
            (h, p.split_once(':').map(|x| x.1).unwrap_or(""))
        }
        None => hostinfo.split_once(':').unwrap_or((hostinfo, "")),
    };
    if !port.is_empty() && !py::py_int(port).is_some_and(|p| (0..=65535).contains(&p)) {
        return false;
    }
    if hostname.is_empty() {
        return false;
    }
    if let Some(u) = userinfo {
        let (name, pass) = u
            .split_once(':')
            .map(|(a, b)| (a, Some(b)))
            .unwrap_or((u, None));
        if !name.is_empty() || pass.is_some_and(|p| !p.is_empty()) {
            return false;
        }
    }
    true
}

/// The most a package may be to be handed in, as JSON written tight (sturnus reads no file over twice this).
pub const PACK_BYTES: usize = 2 << 20;

/// A project's package (`amail pack format` says what one is) handed to sturnus, which puts it on the matter of the
/// repository FOLDER is in (none given: the folder this is run in; one not whole: from that folder) and sends a note
/// back saying what changed, or why it was not kept. The caller has checked DOC against the format. The text to
/// print. ValueError: more than a package may be.
pub fn pack(me: &str, doc: &Value, folder: &str, cwd: Option<&str>) -> anyhow::Result<String> {
    let title = match doc["about"]["title"].as_str() {
        Some(t) if !t.is_empty() => format!("the package of {t}"),
        _ => "the package".into(),
    };
    hand(me, "doc", doc, &title, folder, cwd)
}

/// A patch of a project's package (only what changed: `amail pack format`, "A patch") handed to sturnus, as `pack`
/// hands a whole one: sturnus lays it over the package it keeps for the repository FOLDER is in, and sends a note back
/// saying what changed, or why it was not kept. The caller has checked PATCH's form. The text to print. ValueError:
/// more than a package may be.
pub fn pack_patch(
    me: &str,
    patch: &Value,
    folder: &str,
    cwd: Option<&str>,
) -> anyhow::Result<String> {
    hand(me, "patch", patch, "a patch of the package", folder, cwd)
}

/// A package (KEY `doc`) or a patch of one (`patch`) left in the mail home for sturnus to take in, and what to print.
fn hand(
    me: &str,
    key: &str,
    what: &Value,
    title: &str,
    folder: &str,
    cwd: Option<&str>,
) -> anyhow::Result<String> {
    let cwd = match cwd.filter(|c| !c.is_empty()) {
        Some(c) => c.to_string(),
        None => crate::path_str(&std::env::current_dir()?),
    };
    let folder = match py::strip(folder) {
        "" => cwd.clone(),
        f => crate::path_str(&std::path::Path::new(&cwd).join(f)),
    };
    if serde_json::to_string(what)?.len() > PACK_BYTES {
        return Err(value_error(
            "pack: more than a package may be (2 MiB of JSON): not handed in",
        ));
    }
    let f = path(&[
        "packs",
        &format!("{:.3}-{}.json", now(), std::process::id()),
    ])?;
    let mut r = json!({"from": me, "for": folder, "cwd": cwd, "at": now()});
    r[key] = what.clone();
    put(&f, &r, None)?;
    if deck().is_none() {
        return Ok(format!(
            "noted, but sturnus is not running, so nothing takes it in until it does: {title}"
        ));
    }
    Ok(format!(
        "handed to sturnus: {title} goes on the matter of the repository {folder} is in (within a few seconds); a note comes back to you saying what changed, or why it was not kept"
    ))
}

/// A web page put in front of the person: handed to sturnus, which opens it in a card on their desk and keeps it
/// as a page of the matter it belongs to (the one named; else the repository of the folder this is run in, the one
/// that has the address already, or where my last words went). The text to print. ValueError: no address a browser
/// takes, or no name.
pub fn show(
    me: &str,
    url: &str,
    name: &str,
    matter: &str,
    cwd: Option<&str>,
) -> anyhow::Result<String> {
    let url = py::strip(url);
    let name = py::squash(name);
    if !url_ok(url)
        || sturnus_base::py_len(url) > 1992
        || url
            .chars()
            .any(|c| py::isspace(c) || "<>\"'`\\".contains(c))
    {
        return Err(value_error(
            "show: a whole http or https address is needed, with no name and password in it (amail show http://127.0.0.1:3000/ --name console)",
        ));
    }
    if sturnus_base::py_len(&name) > 40
        || name
            .chars()
            .any(|c| "<>\"`\\".contains(c) || (c as u32) < 0x20)
    {
        return Err(value_error(
            "show: a name is one line of at most 40 characters",
        ));
    }
    let cwd = match cwd.filter(|c| !c.is_empty()) {
        Some(c) => c.to_string(),
        None => crate::path_str(&std::env::current_dir()?),
    };
    let f = path(&[
        "shows",
        &format!("{:.3}-{}.json", now(), std::process::id()),
    ])?;
    let matter = py::head(&py::squash(matter), 80).to_string();
    put(
        &f,
        &json!({"from": me, "url": url, "name": name, "for": matter, "cwd": cwd, "at": now()}),
        None,
    )?;
    if deck().is_none() {
        return Ok(format!(
            "noted, but sturnus is not running, so nothing shows it: {url}"
        ));
    }
    let named = if name.is_empty() {
        String::new()
    } else {
        format!(" as “{name}”")
    };
    Ok(format!(
        "handed to sturnus: {url}{named} opens in a card on the person's desk (within a few seconds, once the address answers and lets itself be shown inside another page) and is kept as a page of its matter. They ask for it again by its name."
    ))
}

/// The most a file handed in with `amail file` may be (sturnus keeps none larger).
pub const FILE_BYTES: u64 = 32 << 20;

/// A file made for the person to read (a report, a table, a picture, a page of HTML) handed to sturnus, which keeps
/// it with the matter it belongs to (the one named; else the repository of the folder this is run in, or where my
/// last words went): listed where it is when it lies in that matter's folder, else kept as a copy. This reads the
/// file itself (a link is followed), as the session that runs it: a plain file of 32 MiB at most. It leaves in
/// `files/` of the mail home a copy of the bytes and, last and under another name renamed into place, a small JSON
/// that says what it is (`NAME.data`, `NAME.json`); the folder is the user's alone (0700), and so is each file
/// (0600). NAME: what the person will see it as (none: the file's own name without its ending). The text to print.
/// ValueError: a name or a line that cannot be, a file that cannot be read, is no plain file, or is too large.
pub fn hand_file(
    me: &str,
    file_path: &str,
    name: Option<&str>,
    note: &str,
    matter: &str,
    cwd: Option<&str>,
) -> anyhow::Result<String> {
    use std::io::{Read, Write};
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    let name = name.map(py::squash).filter(|n| !n.is_empty());
    if let Some(n) = &name
        && (sturnus_base::py_len(n) > 40
            || n.chars()
                .any(|c| "<>\"`\\".contains(c) || (c as u32) < 0x20 || c as u32 == 0x7f))
    {
        return Err(value_error(
            "file: a name is one line of at most 40 characters",
        ));
    }
    let note = py::squash(note);
    if sturnus_base::py_len(&note) > 120 || note.chars().any(char::is_control) {
        return Err(value_error(
            "file: a note is one line of at most 120 characters",
        ));
    }
    let cwd = match cwd.filter(|c| !c.is_empty()) {
        Some(c) => c.to_string(),
        None => crate::path_str(&std::env::current_dir()?),
    };
    let matter = py::head(&py::squash(matter), 80).to_string();
    let no = |why: String| value_error(format!("file: {file_path}: {why}"));
    // (opened as it is, a link followed, and never waited on: then what was opened asked what it is)
    let f = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK | libc::O_CLOEXEC)
        .open(file_path)
        .map_err(|e| no(format!("cannot be read ({e})")))?;
    let m = f
        .metadata()
        .map_err(|e| no(format!("cannot be read ({e})")))?;
    if !m.is_file() {
        return Err(no("not a file".into()));
    }
    if m.len() > FILE_BYTES {
        return Err(no("more than 32 MiB: not handed in".into()));
    }
    let real = std::fs::canonicalize(file_path).map_err(|e| no(format!("cannot be read ({e})")))?;
    let own = std::path::Path::new(file_path)
        .file_name()
        .or_else(|| real.file_name())
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_string();
    if own.is_empty() || own.len() > 255 || own.chars().any(char::is_control) {
        return Err(no(
            "its name cannot be kept (255 bytes at most, no control character)".into(),
        ));
    }
    // (the mail home's folder for files: a folder of its own, never one a link leads to; the home itself the
    // person's alone before anything is put into it)
    let whole = crate::home();
    crate::own_home(&whole, whole == crate::usual_home())?;
    let home = whole.join("files");
    match std::fs::symlink_metadata(&home) {
        Ok(md) if !md.is_dir() => {
            return Err(value_error(
                "file: the mail home's files/ is not a folder of its own: not handed in",
            ));
        }
        Ok(_) => {}
        Err(_) => {
            crate::makedirs(&home, 0o700)?;
            std::fs::set_permissions(&home, std::fs::Permissions::from_mode(0o700))?;
        }
    }
    let mut r = [0u8; 4];
    getrandom::fill(&mut r).map_err(|e| anyhow::anyhow!("{e}"))?;
    let stem = format!(
        "{:.3}-{}-{}",
        now(),
        std::process::id(),
        r.iter().map(|b| format!("{b:02x}")).collect::<String>()
    );
    let data = format!("{stem}.data");
    let create = |p: &std::path::Path| {
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(p)
    };
    // (the bytes as they are now, no more than may be: one that grew past them is not handed in)
    let copy = home.join(&data);
    let wrote = (|| -> anyhow::Result<u64> {
        let mut out = create(&copy)?;
        let n = std::io::copy(&mut f.take(FILE_BYTES + 1), &mut out)?;
        out.flush()?;
        Ok(n)
    })();
    let size = match wrote {
        Ok(n) if n <= FILE_BYTES => n,
        Ok(_) => {
            let _ = std::fs::remove_file(&copy);
            return Err(no("more than 32 MiB: not handed in".into()));
        }
        Err(e) => {
            let _ = std::fs::remove_file(&copy);
            return Err(e);
        }
    };
    let shown = name.clone().unwrap_or_else(|| {
        let stem = match own.rsplit_once('.') {
            Some((s, _)) if !py::squash(s).is_empty() => s,
            _ => own.as_str(),
        };
        let s: String = py::squash(stem).chars().take(40).collect();
        match py::squash(&s) {
            s if s.is_empty() => "file".to_string(),
            s => s,
        }
    });
    let said = json!({"from": me, "name": shown, "named": name.is_some(), "note": note, "for": matter, "cwd": cwd,
                      "at": now(), "file": own, "path": crate::path_str(&real), "size": size, "data": data});
    let tmp = home.join(format!(".{stem}.json.part"));
    let put_json = (|| -> anyhow::Result<()> {
        let mut out = create(&tmp)?;
        out.write_all(crate::pyjson::dumps(&said, crate::pyjson::TEXT).as_bytes())?;
        out.flush()?;
        std::fs::rename(&tmp, home.join(format!("{stem}.json")))?;
        Ok(())
    })();
    if let Err(e) = put_json {
        let _ = std::fs::remove_file(&tmp);
        let _ = std::fs::remove_file(&copy);
        return Err(e);
    }
    if deck().is_none() {
        return Ok(format!(
            "noted, but sturnus is not running, so nothing keeps it until it does: {own}"
        ));
    }
    let named = match &name {
        Some(n) => format!(" as “{n}”"),
        None => String::new(),
    };
    Ok(format!(
        "handed to sturnus: {own}{named} is kept with its matter (within a few seconds); the person finds it among the matter's pages and files"
    ))
}

/// My notes TO has not read yet become ones for it to act on now (sturnus then wakes it when idle). How many. Held
/// mail stays held: it waits for a turn the person starts with TO, or for the person to speak to me (`Release`).
pub fn wake_mail(me: &str, to: &str) -> std::io::Result<usize> {
    let d = dir(&["mail", to, "new"])?;
    let mut names = listdir(&d)?;
    names.sort();
    let mut release = Release::new(guard::person_at);
    let mut n = 0;
    for f in names {
        if !f.ends_with(".json") {
            continue;
        }
        let Some(Value::Object(mut m)) = get(&d.join(&f)) else {
            continue;
        };
        if m.is_empty()
            || m.s("from") != Some(me)
            || m.get("kind").map(|k| k.as_str() == Some("fyi")) == Some(false)
            || release.held(&m)
        {
            continue;
        }
        m.insert("kind".into(), json!("wake"));
        if d.join(&f).exists() {
            // (not taken a moment ago: then it has it already)
            put(&d.join(&f), &Value::Object(m), None)?;
            n += 1;
        }
    }
    Ok(n)
}

/// What `take` does with held mail (`guard`): every caller says it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Held {
    /// Left unread (but what the person released by speaking to its sender: `Release`): at a tool call, at a stop,
    /// `amail wait`, the deck's waking, a Codex thread queued into.
    Leave,
    /// Handed over too, whatever its kind: at a turn the person starts, at a start, `amail inbox`.
    Hand,
}

/// How many unread mails of mine to TO are held for it still (not released: `Release`).
pub fn held_mail(me: &str, to: &str) -> std::io::Result<usize> {
    let d = dir(&["mail", to, "new"])?;
    let mut release = Release::new(guard::person_at);
    Ok(listdir(&d)?
        .iter()
        .filter(|f| f.ends_with(".json"))
        .filter_map(|f| crate::get_obj(&d.join(f)))
        .filter(|m| m.s("from") == Some(me) && release.held(m))
        .count())
}

/// Which held mails of one reading are held still. A held mail is held until the person next speaks to either of
/// the two: the reader (a turn the person starts with it, the person's mail to it: `take` is then told `Held::Hand`),
/// or whom it counts as from (`guard::counted_from`: its sender, the one a watcher's notice is of). The latter is
/// LOOK's (`guard::person_at`): later than the mail's own time, strictly, and it is released, ordinary mail from then
/// on (still marked, so that it reads as late). LOOK is asked only of held mail, and once for each sender in one
/// reading: a reading with no held mail reads nothing more than it did.
pub struct Release<F: FnMut(&str) -> f64> {
    look: F,
    seen: std::collections::HashMap<String, f64>,
}

impl<F: FnMut(&str) -> f64> Release<F> {
    pub fn new(look: F) -> Release<F> {
        Release {
            look,
            seen: std::collections::HashMap::new(),
        }
    }

    /// Whether M is held still: held, and the person has not spoken to whom it counts as from since it was written (a
    /// mail that says no time of its own is held).
    pub fn held(&mut self, m: &Obj) -> bool {
        if !m.t("held") {
            return false;
        }
        let Some(at) = m.f("at").filter(|t| t.is_finite()) else {
            return true;
        };
        let from = guard::counted_from(m);
        let look = &mut self.look;
        let spoke = *self.seen.entry(from).or_insert_with_key(|from| look(from));
        spoke <= at
    }
}

/// My unread mail, oldest first; taken (marked read) unless peek; urgent: all but notes (those wait for a stop);
/// ids: only these (what was handed over by another way); held mail as HELD says (handed over, it is handed whatever
/// its kind, and every note written before it with it: nothing held comes before an earlier note), and held mail the
/// person released by speaking to its sender (`Release`) as any mail of its kind. Two hooks at once: each takes what
/// it renamed.
pub fn take(
    name: &str,
    peek: bool,
    urgent: bool,
    ids: Option<&HashSet<String>>,
    held: Held,
) -> std::io::Result<Vec<Obj>> {
    let d = dir(&["mail", name, "new"])?;
    let mut names = listdir(&d)?;
    names.sort();
    let mut release = Release::new(guard::person_at);
    // (held mail handed over where notes wait, after a tool: what was written before the newest of it goes with it,
    // the notes too, so that it does not come before an earlier note. The names are the mails' times)
    let wanted = |m: &Obj| ids.is_none_or(|ids| m.s("id").is_some_and(|i| ids.contains(i)));
    let through = (held == Held::Hand && urgent)
        .then(|| {
            names.iter().rev().find(|f| {
                f.ends_with(".json")
                    && crate::get_obj(&d.join(f)).is_some_and(|m| m.t("held") && wanted(&m))
            })
        })
        .flatten()
        .cloned();
    let mut out = Vec::new();
    for f in names {
        if !f.ends_with(".json") {
            continue;
        }
        let src = d.join(&f);
        let Some(Value::Object(m)) = get(&src) else {
            continue;
        };
        let note = m.get("kind").is_none_or(|k| k.as_str() == Some("fyi"));
        let wanted = wanted(&m);
        let waits = match held {
            // (handed over, held mail is handed whatever its kind)
            Held::Hand if m.t("held") => false,
            Held::Leave if release.held(&m) => true,
            // (any other, a released one among them: a note waits for a stop, unless held mail written after it is
            // handed over now)
            _ => urgent && note && through.as_ref().is_none_or(|t| &f > t),
        };
        if m.is_empty() || waits || !wanted {
            continue;
        }
        if !peek
            && path(&["mail", name, "cur", &f])
                .and_then(|cur| std::fs::rename(&src, cur))
                .is_err()
        {
            continue;
        }
        out.push(m);
    }
    Ok(out)
}

/// How many unread mails NAME has (its folder made if need be).
pub fn unread(name: &str) -> std::io::Result<usize> {
    Ok(listdir(&dir(&["mail", name, "new"])?)?
        .iter()
        .filter(|f| f.ends_with(".json"))
        .count())
}

/// Mail as a session reads it (held mail says why it comes late: `guard::held_tag`).
pub fn mail_text(me: &str, mails: &[Obj]) -> String {
    let n = mails.len();
    let mut lines = vec![format!(
        "{} {n} new message{} for you ({me}):",
        guard::MARK,
        if n > 1 { "s" } else { "" }
    )];
    for m in mails {
        let tag = match m.s("kind") {
            Some("question") => " [question]",
            Some("block") => " [blocking you]",
            Some("wake") => " [for you to act on now]",
            _ => "",
        };
        lines.push(format!(
            "- from {} at {}{}{tag}{}: {}",
            m.str_or("from", "None"),
            hhmm(m.f("at").unwrap_or(0.0)),
            if m.t("all") { " (to all)" } else { "" },
            guard::held_tag(m),
            m.str_or("text", "None"),
        ));
    }
    lines.push(format!(
        "Reply with: amail --as {me} send <name> \"...\"  (who is doing what: amail status)"
    ));
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The person's word to whom a held mail counts as from releases it, if later than the mail (strictly), and is
    /// looked up only for held mail, once for each sender in one reading.
    #[test]
    fn a_held_mail_is_released_by_the_persons_word_to_its_sender_looked_up_once() {
        let mail = |v: Value| v.as_object().cloned().unwrap();
        let asked = std::cell::RefCell::new(Vec::<String>::new());
        let mut r = Release::new(|s: &str| {
            asked.borrow_mut().push(s.to_string());
            match s {
                "a" => 100.0,
                "w" => 50.0,
                _ => 0.0,
            }
        });
        // (no held mail: nothing looked up)
        for m in [
            json!({"from": "a", "at": 10.0}),
            json!({"from": "b", "at": 10.0, "held": false}),
        ] {
            assert!(!r.held(&mail(m)));
        }
        assert!(asked.borrow().is_empty());
        // (held: released when the person spoke to its sender later than it was written, not at the same time)
        assert!(!r.held(&mail(json!({"from": "a", "at": 99.5, "held": true}))));
        assert!(r.held(&mail(json!({"from": "a", "at": 100.0, "held": true}))));
        assert!(r.held(&mail(json!({"from": "a", "at": 120.0, "held": true}))));
        // (a notice counts as from the one watched; a mail with no time of its own stays held)
        assert!(!r.held(&mail(
            json!({"from": "sturnus", "held_from": "w", "at": 40.0, "held": true})
        )));
        assert!(r.held(&mail(
            json!({"from": "sturnus", "held_from": "w", "at": 60.0, "held": true})
        )));
        assert!(r.held(&mail(json!({"from": "b", "held": true}))));
        assert!(r.held(&mail(json!({"from": "b", "at": 1.0, "held": true}))));
        assert_eq!(*asked.borrow(), ["a", "w", "b"], "once for each sender");
    }

    #[test]
    fn a_question_is_told_by_its_mark() {
        assert_eq!(kind_of("do it", Some("wake")), "wake");
        assert_eq!(kind_of("do it", None), "fyi");
        assert_eq!(kind_of("ok?", None), "question");
        assert_eq!(kind_of("好吗？", None), "question");
        assert_eq!(kind_of("ok? then go", None), "question");
        assert_eq!(kind_of("ok?then", None), "fyi");
        assert_eq!(kind_of("ok? \n", None), "question");
        assert_eq!(kind_of("x", Some("nonsense")), "fyi");
    }

    #[test]
    fn an_address_is_taken_as_python_s_urlsplit_takes_it() {
        for good in [
            "http://127.0.0.1:3000/app",
            "https://x.example",
            "http://[::1]:8080/",
            "http://@x.example/",
            "http://x.example:/",
            "http://x.example:+80/",
            "http://x.example?q#f",
            "http://例子.example/",
        ] {
            assert!(url_ok(good), "{good}");
        }
        for bad in [
            "javascript:alert(1)",
            "file:///etc/passwd",
            "https://",
            "https://u:p@x.example/",
            "https://u@x.example/",
            "http://:p@x.example/",
            "http://x.example:99999/",
            "http://x.example:8a/",
            "http://[::1/",
            "x.example",
            "",
            "HTTP://x.example/",
            "http://x\u{2100}y.example/",
        ] {
            assert!(!url_ok(bad), "{bad}");
        }
    }
}
