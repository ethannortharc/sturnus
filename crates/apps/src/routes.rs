//! What the apps' plugin answers and does: the page's list and an app's own view, the person's actions, what sessions
//! and programs hand in through the mail home, the pass that keeps the apps running, and the part as a plugin.

use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{Map, Value, json};
use sturnus_base::{py, tx};
use sturnus_kernel::{Inject, Plugin, plugin_fn};
use sturnus_store::Book;

use super::run::{self, No, Run, no};
use super::store::{self, App};
use super::{
    APPS_MOST, Apps, CMD_MOST, EVENTS_SHOWN, HANDED_A_PASS, HANDED_ASKS, HANDED_BYTES, HANDED_OLD,
    HANDED_WAITING, LOG_SHOWN, TELL_EVERY, TEXT_MOST, Times, a_command, a_name, a_path, an_address,
    is_id, name_key, new_id,
};
use sturnus_deck::api::{self, Done, Obj};
use sturnus_deck::know::learn;
use sturnus_deck::part;
use sturnus_deck::web::{Answer, Asked, Reply, Web};

/// Where the part's route stands among the routes (after the files').
const ORDER: u32 = 210;

/// The levels of what an app says.
const LEVELS: [&str; 4] = ["info", "ok", "warn", "alert"];

fn refused(n: No) -> anyhow::Result<Done> {
    Ok((false, Reply::Msg(n.said())))
}

fn done(zh: String, en: String) -> anyhow::Result<Done> {
    Ok((true, Reply::Msg(tx(&zh, &en).to_string())))
}

fn data(v: Value) -> anyhow::Result<Done> {
    Ok((
        true,
        Reply::Data(v.as_object().cloned().unwrap_or_default()),
    ))
}

fn of_record(e: anyhow::Error) -> No {
    no(
        format!("记录读写不了：{e}"),
        format!("The record could not be read or written: {e}"),
    )
}

fn none() -> No {
    no("没有这个应用", "No such app")
}

fn at_work() -> No {
    no(
        "它正在部署或重启，等这一步做完",
        "A deploy or a restart of it is under way: wait for it to end",
    )
}

/// Refused, with WHY, unless BY may change APP: the person ('') may change any app, a session only one it added (one
/// the person made or changed is the person's).
pub(crate) fn adders_only(app: &App, by: &str, zh: &str, en: &str) -> Result<(), No> {
    if by.is_empty() || app.by == by {
        return Ok(());
    }
    Err(no(
        format!("这个应用不是这条会话加的：{zh}"),
        format!("This app was not added by this session: {en}"),
    ))
}

/// A session's name as mail takes it, without the blanks around it: one word of letters and digits (of any script),
/// `_`, `.` and `-`, 1 to `learn::NAME_MOST` characters, by the one rule of the deck's parts (`learn::a_name`).
/// Some("") for a blank one (no session: the person's, where a name is asked for), None for what is no name.
pub(crate) fn a_session(name: &str) -> Option<String> {
    let name = name.trim();
    (name.is_empty() || learn::a_name(name)).then(|| name.to_string())
}

/// What a session's name is (`a_session`), as a refusal says it: (in Chinese, in English).
pub(crate) fn session_rule() -> (String, String) {
    let most = learn::NAME_MOST;
    (
        format!("一个词，由任何文字的字母、数字和 _ . - 组成，最多 {most} 个字"),
        format!(
            "one word of letters and digits (of any script), _, . and -, {most} characters at most"
        ),
    )
}

/// Whether mail from the deck may go to TO: a session's name as it is (`a_session`), not the person's word or
/// everyone's, and not of dots alone. (A mailbox is a folder by its name, and `.` or `..`, which the rule of a name
/// lets by, would be the folder it is in or the one above.)
fn a_mailbox(to: &str) -> bool {
    a_session(to).is_some_and(|n| !n.is_empty() && n == to)
        && to != "user"
        && to != "all"
        && !to.chars().all(|c| c == '.')
}

/// A folder as it is kept: `~` put out, no slash at its end.
fn a_folder(text: &str) -> String {
    let text = text.trim();
    let home = std::env::var("HOME").unwrap_or_default();
    let full = match text.strip_prefix('~') {
        Some("") => home,
        Some(rest) if rest.starts_with('/') => format!("{home}{rest}"),
        _ => text.to_string(),
    };
    match full.trim_end_matches('/') {
        "" if full.starts_with('/') => "/".into(),
        f => f.to_string(),
    }
}

impl Apps {
    fn app(&self, id: &str) -> Result<App, No> {
        if !is_id(id) {
            return Err(none());
        }
        store::get(&self.book, id)
            .map_err(of_record)?
            .ok_or_else(none)
    }

    // ---------- what the page is given ----------

    /// An app as the page is given it.
    pub fn view(&self, a: &App, unseen: i64) -> Value {
        let (busy, up, host, looked, stop_at, why, rev_now, next) = self.with(&a.id, |l| {
            (
                l.busy,
                l.up,
                if l.host.is_empty() {
                    "127.0.0.1"
                } else {
                    l.host
                },
                l.looked,
                l.stop_at,
                l.why.clone(),
                l.rev_now.clone(),
                l.next,
            )
        });
        let alive = a.pid != 0;
        let state = if !a.runs() && super::agent::away(a) && !a.away_open {
            "closed"
        } else if !a.runs() {
            match (looked > 0.0, up) {
                (false, _) => "starting",
                (true, true) => "up",
                (true, false) => "down",
            }
        } else if alive {
            if stop_at > 0.0 {
                "stopping"
            } else if up || a.port == 0 {
                "up"
            } else {
                "starting"
            }
        } else if a.failing {
            "failing"
        } else if a.wanted {
            "down"
        } else {
            "off"
        };
        let url = match (a.runs(), a.port) {
            (false, _) => a.url.clone(),
            (true, 0) => String::new(),
            (true, port) => format!("http://{host}:{port}{}", a.path),
        };
        json!({
            "id": a.id, "name": a.name, "kind": if a.runs() { "run" } else { "address" },
            "folder": a.folder, "run": a.run, "build": a.build, "test": a.test, "port": a.port, "path": a.path,
            "url": url, "wanted": a.wanted, "by": a.by, "tell": a.tell, "made": a.made, "at": a.at,
            "state": state, "busy": busy, "pid": a.pid, "started": if alive { a.started } else { 0.0 },
            "rev": if alive { a.rev.as_str() } else { "" }, "rev_now": rev_now,
            "stale": alive && a.ran != a.ran_of(),
            "why": match why { Some(n) if !(alive && stop_at == 0.0) => n.said(), _ => String::new() },
            "say": a.say, "level": a.level, "said_at": a.said_at, "unseen": unseen,
            "dep": if a.dep_at > 0.0 {
                json!({"at": a.dep_at, "ok": a.dep_ok, "what": tx(&a.dep_what, &a.dep_en)})
            } else {
                Value::Null
            },
            "next": if !alive && a.wanted && !a.failing { next } else { 0.0 },
            "log": self.log_file(&a.id, "run").to_string_lossy(),
            "agent": a.tools_path().unwrap_or(""), "only_read": a.only_read,
            "away": super::agent::away(a), "away_open": a.away_open, "seen": super::agent::seen_of(a),
        })
    }

    /// Every app, for the page.
    pub fn list(&self) -> anyhow::Result<Value> {
        *self.asked.lock().unwrap_or_else(|e| e.into_inner()) = self.now();
        let unseen = store::unseen(&self.book)?;
        let tools = store::tools_listed(&self.book).unwrap_or_default();
        let apps: Vec<Value> = store::all(&self.book)?
            .iter()
            .map(|a| {
                let mut v = self.view(a, unseen.get(&a.id).copied().unwrap_or(0));
                // (how many tools it offers to agents, as it last said)
                v["tools"] = json!(tools.get(&a.id).copied().unwrap_or(0));
                v
            })
            .collect();
        Ok(
            json!({"ok": true, "apps": apps, "most": APPS_MOST, "alerts": unseen.values().sum::<i64>()}),
        )
    }

    /// One app with its newest events; none when there is no such app.
    pub fn one(&self, id: &str) -> anyhow::Result<Option<Value>> {
        if !is_id(id) {
            return Ok(None);
        }
        let Some(a) = store::get(&self.book, id)? else {
            return Ok(None);
        };
        *self.asked.lock().unwrap_or_else(|e| e.into_inner()) = self.now();
        let unseen = store::unseen(&self.book)?.get(id).copied().unwrap_or(0);
        let events: Vec<Value> = store::events(&self.book, id, EVENTS_SHOWN)?
            .into_iter()
            .map(|e| json!({"at": e.at, "level": e.level, "text": e.said(), "by": e.by}))
            .collect();
        let mut app = self.view(&a, unseen);
        // (whether there is a key, never the key; why the tools were not had at the last look, when they were not)
        app["key"] = json!(super::keys::has(id));
        let (listed_at, why) = self.with(id, |l| (l.listed_at, l.list_why.clone()));
        // (the person looks: what the app offers is asked for again, on a thread of its own, at most once a minute)
        if !a.agent.is_empty() && (self.now() - listed_at).abs() >= 60.0 {
            self.with(id, |l| l.listed_at = self.now());
            self.list_soon(id);
        }
        app["tools_at"] = json!(listed_at);
        app["tools_why"] = json!(why.map(|n| n.said()).unwrap_or_default());
        // (a list on its way, or due at the next pass since the app answers: the page asks again soon, and says so.
        // An app that does not answer is not waited for)
        app["tools_busy"] =
            json!(!a.agent.is_empty() && self.with(id, |l| l.lists > 0 || (l.list_due && l.up)));
        Ok(Some(json!({"ok": true, "app": app, "events": events,
                       "tools": self.tools_view(id), "calls": self.calls_view(id),
                       "mine": self.mine_view(id)})))
    }

    /// Which ports of what was found answer a browser with a page: each asked (`page`) no more than once a minute,
    /// `PAGES_ASKED` of a program and `PAGES_ASKED_ALL` in all at one look, all at once. One not asked is no page.
    fn pages_of(&self, all: &[run::Found]) -> std::collections::HashSet<(i64, u16)> {
        let now = self.now();
        let mut ask: Vec<(i64, u16)> = Vec::new();
        {
            let mut known = self.pages.lock().unwrap_or_else(|e| e.into_inner());
            known.retain(|_, (at, _)| (now - *at).abs() < super::PAGE_HOLDS);
            for f in all {
                for port in f.ports.iter().take(super::PAGES_ASKED) {
                    if ask.len() < super::PAGES_ASKED_ALL && !known.contains_key(&(f.pid, *port)) {
                        ask.push((f.pid, *port));
                    }
                }
            }
        }
        let said: Vec<bool> = std::thread::scope(|s| {
            let asked: Vec<_> = ask
                .iter()
                .map(|(_, port)| {
                    let (page, port) = (self.page.clone(), *port);
                    s.spawn(move || page(port))
                })
                .collect();
            asked
                .into_iter()
                .map(|t| t.join().unwrap_or(false))
                .collect()
        });
        let mut known = self.pages.lock().unwrap_or_else(|e| e.into_inner());
        for (k, is) in ask.into_iter().zip(said) {
            known.insert(k, (now, is));
        }
        known
            .iter()
            .filter(|(_, (_, is))| *is)
            .map(|(k, _)| *k)
            .collect()
    }

    /// What listens on this machine from a folder of the person's and is no app: `found`, the programs that answer
    /// a browser with a page (their ports that do, the first as the address an app would have), which can be made
    /// apps; `others`, the programs that listen and show no page (a tool's or an agent's own port, a debugger's),
    /// which are only named.
    pub fn found_view(&self) -> anyhow::Result<Value> {
        let apps = store::all(&self.book)?;
        // (as the system names the folder: a program's folder is given so, whatever links lead to the home)
        let named = std::env::var("HOME").unwrap_or_default();
        let home = std::fs::canonicalize(&named)
            .map_or(named.clone(), |h| h.to_string_lossy().into_owned());
        let all = if home.len() > 1 {
            run::found(&(self.listening)(), &apps, &home, &named)
        } else {
            vec![]
        };
        let pages = self.pages_of(&all);
        let (mut found, mut others): (Vec<Value>, Vec<Value>) = (vec![], vec![]);
        for f in all {
            let shown: Vec<u16> = f
                .ports
                .iter()
                .copied()
                .filter(|p| pages.contains(&(f.pid, *p)))
                .collect();
            match shown.first() {
                Some(first) => found.push(
                    json!({"pid": f.pid, "ports": shown, "port": first, "folder": f.folder,
                    "cmd": f.cmd, "url": format!("http://127.0.0.1:{first}/")}),
                ),
                None => others.push(
                    json!({"pid": f.pid, "ports": f.ports, "folder": f.folder, "cmd": f.cmd}),
                ),
            }
        }
        Ok(json!({"ok": true, "found": found, "others": others}))
    }

    /// `GET /api/apps`: the list; `?id=` one app; `?log=ID[&which=deploy]` the end of what it printed; `?found=1`
    /// what runs here and is no app.
    pub fn answer(&self, a: &Asked) -> Answer {
        let req = a.req;
        let said = |r: anyhow::Result<Option<Value>>| match r {
            Ok(Some(v)) => Answer::json(req, &v, 200),
            Ok(None) => Answer::json(req, &json!({"ok": false, "msg": none().said()}), 404),
            Err(e) => Answer::json(
                req,
                &json!({"ok": false, "error": py::head(&format!("{e:#}"), 200)}),
                503,
            ),
        };
        if let Some(id) = req.query("log") {
            let which = req.query("which").unwrap_or_default();
            return said(self.app(&id).map_or(Ok(None), |app| {
                let (text, size) = self.log_tail(&app.id, &which, LOG_SHOWN);
                Ok(Some(json!({"ok": true, "text": text, "size": size})))
            }));
        }
        if req.query("found").is_some() {
            return said(self.found_view().map(Some));
        }
        match req.query("id") {
            Some(id) => said(self.one(&id)),
            None => said(self.list().map(Some)),
        }
    }

    // ---------- an app made and changed ----------

    /// The app F describes, over OLD when one is changed: every field as it may be, or why not. A port is given by
    /// the deck when F asks for none (`auto`, or nothing for a new app).
    fn shaped(&self, f: &Obj, old: Option<&App>, others: &[App], now: f64) -> Result<App, No> {
        let mut a = old.cloned().unwrap_or_else(|| App {
            id: new_id(),
            path: "/".into(),
            made: now,
            // (nobody said where its tools are: /mcp is tried once it is up)
            agent: "?".into(),
            ..App::default()
        });
        let given = |k: &str| f.get(k).and_then(Value::as_str);
        match given("name") {
            Some(n) => {
                a.name = a_name(n).ok_or_else(|| {
                    no(
                        "名字是一行字，最多 40 个字符",
                        "A name is one line of at most 40 characters",
                    )
                })?
            }
            None if old.is_none() => return Err(no("要有一个名字", "A name is needed")),
            None => {}
        }
        for (k, slot) in [
            ("run", &mut a.run),
            ("build", &mut a.build),
            ("test", &mut a.test),
        ] {
            if let Some(c) = given(k) {
                *slot = a_command(c).ok_or_else(|| {
                    no(
                        "命令是一行字，最多 2000 个字符",
                        "A command is one line of at most 2000 characters",
                    )
                })?;
            }
        }
        if let Some(u) = given("url") {
            a.url = match u.trim() {
                "" => String::new(),
                u => {
                    an_address(u)
                        .ok_or_else(|| {
                            no(
                                "地址要是完整的 http 或 https 地址，里面不带用户名和密码",
                                "An address is a whole http or https one with no name and password in it",
                            )
                        })?
                        .0
                }
            };
        }
        if let Some(p) = given("path") {
            a.path = a_path(p).ok_or_else(|| {
                no(
                    "打开的路径以 / 开头，不带空格",
                    "The path to open begins with / and has no space in it",
                )
            })?;
        }
        if let Some(d) = given("folder") {
            a.folder = a_folder(d);
        }
        if let Some(p) = given("agent") {
            a.agent = super::tools::a_tools_given(p)?;
        }
        if let Some(t) = given("tell") {
            a.tell = a_session(t).ok_or_else(|| {
                let (zh, en) = session_rule();
                no(
                    format!("要告诉的会话写它的名字：{zh}"),
                    format!("The session to tell is given by its name: {en}"),
                )
            })?;
        }
        let bad_port = || {
            no(
                "端口是 0 到 65535 的数",
                "A port is a number from 0 to 65535",
            )
        };
        let auto = match f.get("port") {
            None => old.is_none(),
            Some(Value::Null) => true,
            Some(Value::String(s)) if matches!(s.trim(), "" | "auto") => true,
            Some(Value::String(s)) => {
                a.port = s.trim().parse().map_err(|_| bad_port())?;
                false
            }
            Some(v) => {
                a.port = v
                    .as_u64()
                    .and_then(|n| u16::try_from(n).ok())
                    .ok_or_else(bad_port)?;
                false
            }
        };
        a.at = now;
        if a.runs() {
            a.url.clear();
            if a.folder.is_empty() {
                return Err(no(
                    "要有代码所在的目录",
                    "The folder its code is in is needed",
                ));
            }
            if !a.folder.starts_with('/')
                || a.folder == "/"
                || a.folder.chars().count() > CMD_MOST
                || a.folder.chars().any(|c| (c as u32) < 0x20)
            {
                return Err(no(
                    "目录要写完整的路径",
                    "The folder is given by its whole path",
                ));
            }
            if !py::isdir(&a.folder) {
                return Err(no(
                    format!("没有这个目录：{}", a.folder),
                    format!("There is no such folder: {}", a.folder),
                ));
            }
            if auto {
                let taken: Vec<u16> = others.iter().map(|x| x.port).collect();
                a.port = run::free_port(&taken);
                if a.port == 0 {
                    return Err(no(
                        "面板自己的那段端口用完了：写一个端口",
                        "The deck's own ports are all taken: name a port",
                    ));
                }
            }
        } else if !a.url.is_empty() {
            a.folder.clear();
            a.build.clear();
            a.test.clear();
            a.port = 0;
            a.path = "/".into();
        } else {
            return Err(no(
                "要有启动命令（由面板运行），或者一个地址（已经在别处运行）",
                "A command is needed (the deck runs it), or an address (it runs elsewhere already)",
            ));
        }
        if let Some(x) = others
            .iter()
            .find(|x| name_key(&x.name) == name_key(&a.name))
        {
            return Err(no(
                format!("已经有一个应用叫「{}」", x.name),
                format!("There is an app called “{}” already", x.name),
            ));
        }
        if let Some(x) = others.iter().find(|x| a.port > 0 && x.port == a.port) {
            return Err(no(
                format!("端口 {} 已经是「{}」的", a.port, x.name),
                format!("Port {} is “{}”'s already", a.port, x.name),
            ));
        }
        Ok(a)
    }

    /// A new app, as F describes it, added by BY (''. the person).
    pub fn add(&self, f: &Obj, by: &str) -> Result<App, No> {
        let _one = self.gate.lock().unwrap_or_else(|e| e.into_inner());
        let apps = store::all(&self.book).map_err(of_record)?;
        if apps.len() >= APPS_MOST {
            return Err(no(
                format!("已经有 {APPS_MOST} 个应用了：先移除一些"),
                format!("There are {APPS_MOST} apps already: remove some first"),
            ));
        }
        let mut a = self.shaped(f, None, &apps, self.now())?;
        a.by = by.to_string();
        a.bound = super::agent::bound_of(&a);
        // (an address elsewhere the person adds on the page is opened by that: they typed it and see it)
        a.away_open = by.is_empty() && super::agent::away(&a);
        self.book
            .tx(|c| {
                store::add_in(c, &a)?;
                if a.away_open {
                    store::away_open_in(c, &a.id, true)?;
                }
                Ok(())
            })
            .map_err(of_record)?;
        if a.runs() {
            // (its key, made as it is added; one that cannot be made now is made at its start)
            if let Err(e) = super::keys::ensure(&a.id) {
                tracing::warn!("apps: no key could be made for {}: {e}", a.id);
            }
        }
        self.with(&a.id, |l| l.list_due = true);
        Ok(a)
    }

    /// The app ID changed as F says, by BY: a session changes only what it added, and what the person changes is
    /// the person's from then on.
    pub fn set(&self, id: &str, f: &Obj, by: &str) -> Result<App, No> {
        let _one = self.gate.lock().unwrap_or_else(|e| e.into_inner());
        let old = self.app(id)?;
        // (what the page showed when the person began to change it: another address put in meanwhile is not theirs,
        // and must not be opened by their saving a new name)
        if let Some(seen) = f.get("seen").and_then(Value::as_str)
            && seen != super::agent::seen_of(&old)
        {
            return Err(no(
                format!(
                    "应用「{}」的地址或工具路径在你打开设置之后变了：重新打开设置，看清再改",
                    old.name
                ),
                format!(
                    "The address or the tools' path of the app “{}” changed since you opened its settings: open them again and look first",
                    old.name
                ),
            ));
        }
        adders_only(
            &old,
            by,
            "它的设置由开发者或加它的会话来改",
            "its settings are the person's to change, or its adder's",
        )?;
        let others: Vec<App> = store::all(&self.book)
            .map_err(of_record)?
            .into_iter()
            .filter(|x| x.id != old.id)
            .collect();
        let mut a = self.shaped(f, Some(&old), &others, self.now())?;
        a.by = by.to_string();
        // (another address is another app as far as trust goes. The key the old address had is never sent to the
        // one that takes its place: it goes before the row says the new address. What was kept of the old one's
        // tools and what the person opened go with the row's change. Compared with where they belong, not with the
        // address the row says now: one changed by 0.45.2 is not made this app's by being said again)
        a.bound = super::agent::bound_of(&a);
        let was = if old.bound.is_empty() {
            super::agent::bound_of(&old)
        } else {
            old.bound.clone()
        };
        let moved = a.bound != was;
        // (the same server, another tools' path: what answers there may be another app of it)
        let other_tools = !moved && a.agent != old.agent;
        if moved {
            super::keys::drop(&a.id);
            if super::keys::has(&a.id) {
                return Err(no(
                    "原来地址的钥匙删不掉，所以地址没有改",
                    "The key of the address it had could not be taken away, so its address is not changed",
                ));
            }
            // (the person who typed the new address on the page opens it by that, as when they add one)
            a.away_open = by.is_empty() && super::agent::away(&a);
        }
        self.book
            .tx(|c| {
                store::set_in(c, &a)?;
                if moved {
                    store::anew_in(c, &a.id)?;
                    if a.away_open {
                        store::away_open_in(c, &a.id, true)?;
                    }
                } else if other_tools {
                    store::tools_anew_in(c, &a.id)?;
                }
                Ok(())
            })
            .map_err(of_record)?;
        if moved {
            if a.runs()
                && let Err(e) = super::keys::ensure(&a.id)
            {
                tracing::warn!("apps: no key could be made for {}: {e}", a.id);
            }
            let _ = store::event(
                &self.book,
                &a.id,
                self.now(),
                "info",
                "地址换了：原来的钥匙、记下的工具和为会话打开的开关都不再沿用",
                "Its address changed: the key, the tools kept and what was opened to sessions do not carry over",
                by,
                false,
            );
        }
        if (&a.url, &a.agent, a.port, a.runs()) != (&old.url, &old.agent, old.port, old.runs()) {
            // (where its tools are changed: they are asked for again)
            self.with(&a.id, |l| l.list_due = true);
        }
        Ok(a)
    }

    /// The app taken away by BY (''. the person; a session takes away only what it added, as it changes only that):
    /// its program ended, its row, its events and what it printed gone. The page's **Remove** and `amail app remove`.
    pub fn drop(&self, id: &str, by: &str) -> Result<App, No> {
        const WHY: (&str, &str) = (
            "它由开发者或加它的会话来移除",
            "it is the person's to remove, or its adder's",
        );
        adders_only(&self.app(id)?, by, WHY.0, WHY.1)?;
        self.busy_take(id, "restart")?;
        let r = (|| -> Result<App, No> {
            // (no start goes while this has the gate, and the pass leaves an app alone that something is under way
            // for: what is ended is what the record holds now, not what it held when this was asked)
            let _one = self.gate.lock().unwrap_or_else(|e| e.into_inner());
            // (switched off meanwhile: what is in the record is the next loading's to look after)
            if self.is_off() {
                return Err(no("「应用」已经关掉了", "Apps are switched off"));
            }
            let app = self.app(id)?;
            // (the person may have changed it meanwhile, which makes it theirs)
            adders_only(&app, by, WHY.0, WHY.1)?;
            // (not wanted from here on: nothing starts it between its end and the row's)
            store::want(&self.book, id, false).map_err(of_record)?;
            self.stop_wait(&app)?;
            // (its key before its row: nothing ends with the key of an app that is gone lying on the disk; an app
            // left without one is given a new one at its next start)
            super::keys::drop(id);
            self.book.tx(|c| store::drop_in(c, id)).map_err(of_record)?;
            Ok(app)
        })();
        let app = match r {
            Ok(app) => app,
            Err(n) => {
                // (it stays: what is known of its program stays with it)
                self.busy_set(id, "");
                return Err(n);
            }
        };
        self.live
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(id);
        self.logs_drop(id);
        Ok(app)
    }

    // ---------- an app started and stopped ----------

    /// One piece of work an app at a time: WHAT is under way from here, or it is refused while another is.
    fn busy_take(&self, id: &str, what: &'static str) -> Result<(), No> {
        self.with(id, |l| {
            if l.busy.is_empty() {
                l.busy = what;
                // (what is begun here was not yet given up: in the same breath, so that a cancel is not lost between)
                l.cancel = false;
                Ok(())
            } else {
                Err(at_work())
            }
        })
    }

    fn busy_set(&self, id: &str, what: &'static str) {
        self.with(id, |l| l.busy = what);
    }

    /// The app wanted running and, where it does not run, started now.
    pub fn start_now(&self, id: &str) -> Result<App, No> {
        let app = self.app(id)?;
        if !app.runs() {
            return Err(no(
                "这个应用只是一个地址，不由面板启动",
                "This app is only an address: the deck does not start it",
            ));
        }
        if !self.with(id, |l| l.busy.is_empty()) {
            return Err(at_work());
        }
        store::want(&self.book, id, true).map_err(of_record)?;
        self.with(id, |l| {
            l.quick = 0;
            l.next = 0.0;
            l.known = true;
        });
        let _one = self.gate.lock().unwrap_or_else(|e| e.into_inner());
        let app = self.app(id)?;
        match self.look(&app) {
            Run::Alive => {
                // (asked to end a moment ago and wanted running again: it is not ended when its time is up)
                self.with(id, |l| l.stop_at = 0.0);
                return Ok(app);
            }
            Run::Ended(_) => {
                store::ended(&self.book, id, app.pid, false).map_err(of_record)?;
            }
            Run::None => {}
        }
        let app = self.app(id)?;
        self.start(&app).inspect_err(|n| {
            let now = self.now();
            self.with(id, |l| {
                l.why = Some(n.clone());
                l.quick = 1;
                l.next = now + self.times.again[0];
            });
        })
    }

    /// The app no longer wanted running, and its program asked to end.
    pub fn stop_now(&self, id: &str) -> Result<App, No> {
        let app = self.app(id)?;
        if !self.with(id, |l| l.busy.is_empty()) {
            return Err(at_work());
        }
        store::want(&self.book, id, false).map_err(of_record)?;
        self.stop_begin(&app);
        Ok(app)
    }

    /// The app's program ended and started anew, on a thread of its own.
    pub fn restart(&self, id: &str) -> Result<App, No> {
        let app = self.app(id)?;
        if !app.runs() {
            return Err(no(
                "这个应用只是一个地址，不由面板启动",
                "This app is only an address: the deck does not start it",
            ));
        }
        self.busy_take(id, "restart")?;
        let (me, a) = (self.clone(), app.clone());
        std::thread::spawn(move || {
            let r = me.anew(&a);
            me.busy_set(&a.id, "");
            if let Err(n) = r {
                me.with(&a.id, |l| l.why = Some(n.clone()));
                (me.note)(
                    tx(
                        &format!("应用「{}」没有重启成：{}", a.name, n.zh),
                        &format!("The app “{}” was not restarted: {}", a.name, n.en),
                    ),
                    false,
                );
            }
        });
        Ok(app)
    }

    /// The program ended for sure, then started: the app as it runs now.
    fn anew(&self, app: &App) -> Result<App, No> {
        // (with the gate, and by the record as it is now: what is ended is what runs, whenever it was started, and
        // nothing else starts it between its end and its start)
        let _one = self.gate.lock().unwrap_or_else(|e| e.into_inner());
        // (switched off while this waited: what runs by now, if anything, is the next loading's, and is left alone)
        if self.is_off() {
            return Err(no("「应用」已经关掉了", "Apps are switched off"));
        }
        store::want(&self.book, &app.id, true).map_err(of_record)?;
        self.with(&app.id, |l| {
            l.quick = 0;
            l.next = 0.0;
            l.known = true;
        });
        let app = self.app(&app.id)?;
        self.stop_wait(&app)?;
        let app = self.app(&app.id)?;
        self.start(&app)
    }

    /// The deploy or the test under way for the app given up: its step ended with everything it started, what runs
    /// left as it is. Not once the program is being started anew.
    pub fn cancel(&self, id: &str) -> Result<App, No> {
        let app = self.app(id)?;
        let under_way = self.with(id, |l| {
            let yes = matches!(l.busy, "build" | "test");
            if yes {
                l.cancel = true;
            }
            yes
        });
        if !under_way {
            return Err(no(
                "现在没有可以取消的部署或检查",
                "No deploy or test is under way that can be given up",
            ));
        }
        self.step_end(id);
        Ok(app)
    }

    /// A deploy begun, on a thread of its own: build, test, then the program anew. ONLY_TEST: the test alone, the
    /// program left as it is. BY (a session, or '' for the person) is told how it went.
    pub fn deploy(&self, id: &str, by: &str, only_test: bool) -> Result<App, No> {
        let app = self.app(id)?;
        if !app.runs() {
            return Err(no(
                "这个应用只是一个地址，没有可部署的",
                "This app is only an address: there is nothing to deploy",
            ));
        }
        if only_test && app.test.is_empty() {
            return Err(no("它没有检查命令", "It has no test command"));
        }
        self.busy_take(
            id,
            if app.build.is_empty() || only_test {
                "test"
            } else {
                "build"
            },
        )?;
        let (me, a, by) = (self.clone(), app.clone(), by.to_string());
        std::thread::spawn(move || {
            let (ok, how, said) = me.deploy_steps(&a, only_test);
            if me.is_off() {
                // (the plugin was switched off under it: its step was ended with it, and nothing more is this one's
                // to write or to say; the apps as they are loaded next know nothing of it)
                me.busy_set(&a.id, "");
                return;
            }
            let now = me.now();
            if !only_test {
                let _ = store::deployed(&me.book, &a.id, now, ok, &how.zh, &how.en);
            }
            let _ = store::event(
                &me.book,
                &a.id,
                now,
                if ok { "ok" } else { "warn" },
                &how.zh,
                &how.en,
                &by,
                false,
            );
            // (no longer under way only once how it went is in the record: whoever sees it ended sees how)
            me.busy_set(&a.id, "");
            (me.note)(
                tx(
                    &format!("应用「{}」：{}", a.name, how.zh),
                    &format!("The app “{}”: {}", a.name, how.en),
                ),
                ok,
            );
            if !by.is_empty() {
                let last = if ok || said.trim().is_empty() {
                    String::new()
                } else {
                    format!("\nThe last of what it printed:\n{}", said.trim_end())
                };
                (me.send)(&by, &format!("app “{}”: {}{last}", a.name, how.en), false);
            }
        });
        Ok(app)
    }

    /// The steps of a deploy, one after the other: whether it went, how in a line, and the last of what the step
    /// that failed printed.
    fn deploy_steps(&self, app: &App, only_test: bool) -> (bool, No, String) {
        let mut fresh = true;
        // (given up by the person or a session, or the plugin switched off: said as that, not as a step that failed)
        let given_up = || {
            (self.is_off() || self.with(&app.id, |l| l.cancel)).then(|| {
                (
                    false,
                    no(
                        "取消了，运行中的那个没有动",
                        "given up; what runs was left as it is",
                    ),
                    String::new(),
                )
            })
        };
        if !only_test && !app.build.is_empty() {
            self.busy_set(&app.id, "build");
            let (ok, said) = self.step_run(app, "build", &app.build, self.times.build_wait, fresh);
            fresh = false;
            if let Some(g) = given_up() {
                return g;
            }
            if !ok {
                return (
                    false,
                    no(
                        "构建没有通过，运行中的那个没有动",
                        "the build failed; what runs was left as it is",
                    ),
                    said,
                );
            }
        }
        if !app.test.is_empty() {
            self.busy_set(&app.id, "test");
            let (ok, said) = self.step_run(app, "test", &app.test, self.times.test_wait, fresh);
            if let Some(g) = given_up() {
                return g;
            }
            if !ok {
                return (
                    false,
                    no(
                        "检查没有通过，运行中的那个没有动",
                        "the test failed; what runs was left as it is",
                    ),
                    said,
                );
            }
        }
        if only_test {
            return (true, no("检查通过", "the test passed"), String::new());
        }
        // (given up, or not, and on to the start in one look: a cancel asked for after this is refused, not lost)
        let on = !self.is_off()
            && self.with(&app.id, |l| {
                if !l.cancel {
                    l.busy = "restart";
                }
                !l.cancel
            });
        if !on && let Some(g) = given_up() {
            return g;
        }
        let a = match self.anew(app) {
            Ok(a) => a,
            Err(n) => {
                self.with(&app.id, |l| l.why = Some(n.clone()));
                return (
                    false,
                    no(
                        format!("没有启动成：{}", n.zh),
                        format!("it could not be started: {}", n.en),
                    ),
                    String::new(),
                );
            }
        };
        // (waited for until it answers; one with no page: until it has lived a moment)
        let until = Instant::now() + Duration::from_secs_f64(self.times.up_wait.max(0.0));
        let lived = Instant::now() + Duration::from_millis(600);
        loop {
            if self.look(&a) != Run::Alive {
                return (
                    false,
                    no("启动后就结束了", "it ended right after its start"),
                    self.log_tail(&a.id, "run", 1500).0,
                );
            }
            let up = match a.port {
                0 => Instant::now() >= lived,
                port => match run::answers(port) {
                    Some(host) => {
                        self.with(&a.id, |l| {
                            l.up = true;
                            l.host = host;
                        });
                        true
                    }
                    None => false,
                },
            };
            if up {
                let at = if a.rev.is_empty() {
                    String::new()
                } else {
                    format!(" ({})", a.rev)
                };
                return (
                    true,
                    no(
                        format!("已部署，在运行{at}"),
                        format!("deployed and running{at}"),
                    ),
                    String::new(),
                );
            }
            if Instant::now() >= until {
                return (
                    false,
                    no(
                        format!("启动了，但端口 {} 一直没有应答", a.port),
                        format!("it was started, but port {} did not answer", a.port),
                    ),
                    self.log_tail(&a.id, "run", 1500).0,
                );
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    /// Whether the app ID is as the page showed it to the person (`seen` in B, as `agent::seen_of` wrote it): what
    /// they say yes to holds for what they saw, never for an address a session put in its place meanwhile.
    fn as_seen(&self, id: &str, b: &Map<String, Value>) -> Result<(), No> {
        let app = self.app(id)?;
        if b.get("seen").and_then(Value::as_str) == Some(super::agent::seen_of(&app).as_str()) {
            return Ok(());
        }
        Err(no(
            format!(
                "应用「{}」的地址或工具路径在这一页显示之后变了：再看一眼再决定",
                app.name
            ),
            format!(
                "The address or the tools' path of the app “{}” changed since the page showed it: look again first",
                app.name
            ),
        ))
    }

    /// ACT done for the app ID only as the page showed it (`as_seen`), the look and the act under the gate: no change
    /// of its address (`set` takes the gate) comes between them.
    fn seen_then<T>(
        &self,
        id: &str,
        b: &Map<String, Value>,
        act: impl FnOnce() -> Result<T, No>,
    ) -> Result<T, No> {
        let _one = self.gate.lock().unwrap_or_else(|e| e.into_inner());
        self.as_seen(id, b)?;
        act()
    }

    /// `POST /api/apps`: the person's actions.
    pub fn act(&self, a: &Asked) -> anyhow::Result<Done> {
        let empty = Map::new();
        let b = a.body.as_object().unwrap_or(&empty);
        let id = b.get("id").and_then(Value::as_str).unwrap_or("");
        let what = b.get("do").and_then(Value::as_str).unwrap_or("");
        let named = |zh: &str, en: &str, app: &App| {
            done(
                format!("应用「{}」{zh}", app.name),
                format!("The app “{}” {en}", app.name),
            )
        };
        match what {
            "add" => match self.add(b, "") {
                Ok(app) => {
                    let why = match (
                        py::truthy(b.get("start").unwrap_or(&Value::Null)),
                        app.runs(),
                    ) {
                        (true, true) => self.start_now(&app.id).err().map(|n| n.said()),
                        _ => None,
                    };
                    data(json!({"id": app.id, "why": why.unwrap_or_default()}))
                }
                Err(n) => refused(n),
            },
            // (the person's change holds for the app as the form showed it: `set` compares under its gate)
            "set" if b.get("seen").and_then(Value::as_str).is_none() => refused(no(
                "这一页太旧了：重新打开设置再改",
                "The page is too old: open the settings again first",
            )),
            "set" => match self.set(id, b, "") {
                Ok(app) => data(json!({"id": app.id})),
                Err(n) => refused(n),
            },
            "drop" => match self.drop(id, "") {
                Ok(app) => named("已移除", "is removed", &app),
                Err(n) => refused(n),
            },
            "start" => match self.start_now(id) {
                Ok(app) => named("已启动", "is started", &app),
                Err(n) => refused(n),
            },
            "stop" => match self.stop_now(id) {
                Ok(app) => named("已停止", "is stopped", &app),
                Err(n) => refused(n),
            },
            "restart" => match self.restart(id) {
                Ok(app) => named("在重启", "is being restarted", &app),
                Err(n) => refused(n),
            },
            "deploy" | "test" => match self.deploy(id, "", what == "test") {
                Ok(app) if what == "test" => named("在跑检查", "is being tested", &app),
                Ok(app) => named("在部署", "is being deployed", &app),
                Err(n) => refused(n),
            },
            "cancel" => match self.cancel(id) {
                Ok(app) => named("取消了", "is given up", &app),
                Err(n) => refused(n),
            },
            "seen" => match self.app(id) {
                Ok(app) => {
                    store::seen(&self.book, &app.id)?;
                    data(json!({"id": app.id}))
                }
                Err(n) => refused(n),
            },
            // ---------- the switches of an app's tools: the person's alone (no `amail` command sets them) ----------
            "away_open" => {
                let on = py::truthy(b.get("on").unwrap_or(&Value::Null));
                let r = if on {
                    self.seen_then(id, b, || self.away_open(id, on))
                } else {
                    self.away_open(id, on)
                };
                match r {
                    Ok(app) => data(json!({"id": app.id, "away_open": on})),
                    Err(n) => refused(n),
                }
            }
            "only_read" => {
                let on = py::truthy(b.get("on").unwrap_or(&Value::Null));
                let r = if on {
                    self.only_read(id, on)
                } else {
                    self.seen_then(id, b, || self.only_read(id, on))
                };
                match r {
                    Ok(app) => data(json!({"id": app.id, "only_read": on})),
                    Err(n) => refused(n),
                }
            }
            "tool_open" => {
                let on = py::truthy(b.get("on").unwrap_or(&Value::Null));
                let tool = b.get("tool").and_then(Value::as_str).unwrap_or("");
                let r = if on {
                    self.seen_then(id, b, || self.tool_open(id, tool, on))
                } else {
                    self.tool_open(id, tool, on)
                };
                match r {
                    Ok(app) => data(json!({"id": app.id, "tool": tool, "open": on})),
                    Err(n) => refused(n),
                }
            }
            "kind_taken" => {
                let tool = b.get("tool").and_then(Value::as_str).unwrap_or("");
                match self.seen_then(id, b, || self.kind_taken(id, tool)) {
                    Ok(app) => data(json!({"id": app.id, "tool": tool})),
                    Err(n) => refused(n),
                }
            }
            "key_new" => match self.key_new(id) {
                Ok((app, _, _)) => named("换了一把新钥匙", "has a new key", &app),
                Err(n) => refused(n),
            },
            // ---------- the person uses a tool, from the app's page (no `amail` command reaches this) ----------
            "call" => {
                let tool = b.get("tool").and_then(Value::as_str).unwrap_or("");
                let args = b.get("args").cloned().unwrap_or_else(|| json!({}));
                let sure = py::truthy(b.get("sure").unwrap_or(&Value::Null));
                let seen = b.get("seen").and_then(Value::as_str).unwrap_or("");
                match self.seen_then(id, b, || self.call_mine(id, tool, args, sure, seen)) {
                    Ok(n) => data(json!({"id": id, "n": n})),
                    Err(n) => refused(n),
                }
            }
            "agent" => {
                let path = b.get("path").and_then(Value::as_str).unwrap_or("");
                match self.agent_set(id, path) {
                    Ok(app) => data(json!({"id": app.id})),
                    Err(n) => refused(n),
                }
            }
            _ => refused(no("没有这个动作", "No such action")),
        }
    }

    // ---------- what an app says, and what sessions hand in ----------

    /// What an app says of itself: its status from here on, an event, and for an alert a line in the deck's notes
    /// and (no more often than `TELL_EVERY`) mail to the session its row names.
    pub fn tell(&self, app: &App, level: &str, text: &str, by: &str) -> anyhow::Result<()> {
        let level = if LEVELS.contains(&level) {
            level
        } else {
            "info"
        };
        let text = py::squash(text);
        let text = py::head(&text, TEXT_MOST);
        if text.is_empty() {
            return Ok(());
        }
        let now = self.now();
        store::event(&self.book, &app.id, now, level, text, "", by, true)?;
        if level != "alert" {
            return Ok(());
        }
        (self.note)(
            tx(
                &format!("应用「{}」告警：{text}", app.name),
                &format!("The app “{}” raised an alert: {text}", app.name),
            ),
            false,
        );
        let due = self.with(&app.id, |l| {
            let due = l.told == 0.0 || now - l.told >= TELL_EVERY;
            if due && !app.tell.is_empty() {
                l.told = now;
            }
            due
        });
        if due && !app.tell.is_empty() {
            let at = match self.view(app, 0)["url"].as_str() {
                Some(u) if !u.is_empty() => format!(" Its address on this machine: {u}."),
                _ => String::new(),
            };
            let folder = if app.folder.is_empty() {
                String::new()
            } else {
                format!(" Its code: {}.", app.folder)
            };
            (self.send)(
                &app.tell,
                &format!(
                    "The app “{}” raised an alert: {text}\n(You are told because the app names you as the one to \
                     tell of its alerts.{folder}{at} What it printed: `amail app log \"{}\"`.)",
                    app.name, app.name
                ),
                true,
            );
        }
        Ok(())
    }

    /// What sessions and programs left in the mail home's `apps/` taken in (`amail app …`): so many at a pass, each
    /// a small file of its own or not read, gone once looked at whatever it held.
    pub fn handed(&self) {
        let dir = sturnus_mail::home().join("apps");
        if !std::fs::symlink_metadata(&dir).is_ok_and(|m| m.is_dir()) {
            return;
        }
        let mut all = py::glob(&py::pjoin(&dir.to_string_lossy(), "*.json"));
        all.sort();
        // (what a program says of itself, `…tell.json`, apart from what a person or a session asked for: a program
        // that says more than the deck hears loses the oldest of its own words, so that what is said now is heard
        // now and the folder does not grow, and holds up nothing that was asked: that is taken first, and none of it
        // is let go short of a great many)
        let (mut says, mut asks): (Vec<String>, Vec<String>) =
            all.into_iter().partition(|f| f.ends_with(".tell.json"));
        for (list, most) in [(&mut says, HANDED_WAITING), (&mut asks, HANDED_ASKS)] {
            let over = list.len().saturating_sub(most);
            for f in list.drain(..over) {
                let _ = std::fs::remove_file(&f);
            }
        }
        let mut todo = vec![];
        for f in asks.into_iter().chain(says) {
            let m = std::fs::symlink_metadata(&f);
            let link = m.as_ref().is_ok_and(|m| m.file_type().is_symlink());
            // (one that lay long, while the deck or the plugin was away, is not carried out now: by the file's own
            // time, which the one who wrote it does not say. It does not count against the pass)
            let old = m
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.elapsed().ok())
                .is_some_and(|d| d.as_secs_f64() > HANDED_OLD);
            if link || old || !py::isfile(&f) {
                let _ = std::fs::remove_file(&f);
                continue;
            }
            todo.push(f);
            if todo.len() >= HANDED_A_PASS {
                break;
            }
        }
        for f in todo {
            let r = sturnus_deck::util::read_own(std::path::Path::new(&f), HANDED_BYTES)
                .and_then(|b| String::from_utf8(b).ok())
                .and_then(|text| py::loads(&text).ok());
            let _ = std::fs::remove_file(&f);
            if let Some(Value::Object(r)) = r {
                self.hand_in(&r);
            }
        }
    }

    /// One hand-in: done, and its sender told what came of it where there is something to tell.
    pub fn hand_in(&self, r: &Obj) {
        let word = |k: &str| r.get(k).and_then(Value::as_str).unwrap_or("");
        let what = word("do");
        let Some(from) = a_session(word("from")).filter(|f| !f.is_empty()) else {
            // (nobody to answer: mail goes to no name that is not a session's. The deck's log says so, with the
            // `do` word alone of what was handed in, and that only when it is a plain short word)
            let shown = if (1..=16).contains(&what.len())
                && what.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')
            {
                what
            } else {
                "?"
            };
            tracing::warn!(
                "apps: a hand-in ({shown}) was not carried out: who sent it gave no session's name"
            );
            return;
        };
        let back = |text: String| (self.send)(&from, &text, false);
        if what == "add" {
            let mut f = r.clone();
            if word("folder").is_empty() && !word("run").is_empty() {
                f.insert("folder".into(), json!(word("cwd")));
            }
            let old = store::named(&self.book, word("name")).ok().flatten();
            let made = match &old {
                Some(old) => self.set(&old.id, &f, &from),
                None => self.add(&f, &from),
            };
            match made {
                Ok(app) => {
                    (self.note)(
                        tx(
                            &format!(
                                "会话 {from} {}了应用「{}」{}",
                                if old.is_some() { "改" } else { "加" },
                                app.name,
                                if app.runs() {
                                    format!("：{}", py::head(&app.run, 120))
                                } else {
                                    String::new()
                                }
                            ),
                            &format!(
                                "The session {from} {} the app “{}”{}",
                                if old.is_some() { "changed" } else { "added" },
                                app.name,
                                if app.runs() {
                                    format!(": {}", py::head(&app.run, 120))
                                } else {
                                    String::new()
                                }
                            ),
                        ),
                        true,
                    );
                    let next = if app.runs() {
                        format!(
                            "{}; `amail app deploy \"{}\"` builds, tests and starts it",
                            match app.port {
                                0 => "it has no page (port 0)".to_string(),
                                port =>
                                    format!("its port is {port} (given to the program as PORT)"),
                            },
                            app.name
                        )
                    } else if super::agent::away(&app) && !app.away_open && !app.agent.is_empty() {
                        // (said at once, so that its adder does not wait for tools that are not asked for)
                        "the deck looks whether its address answers; it is not on this machine, so Sturnus sends \
                         its tools' address nothing (no key, no call) until the person opens it on the app's page"
                            .to_string()
                    } else {
                        "the deck looks whether its address answers".to_string()
                    };
                    back(format!(
                        "app “{}” is {}: {next}",
                        app.name,
                        if old.is_some() { "changed" } else { "added" }
                    ));
                    if py::truthy(r.get("start").unwrap_or(&Value::Null))
                        && app.runs()
                        && let Err(n) = self.start_now(&app.id)
                    {
                        back(format!("app “{}” was not started: {}", app.name, n.en));
                    }
                }
                Err(n) => back(format!("app “{}” was not added: {}", word("name"), n.en)),
            }
            return;
        }
        // (by its id where the hand-in has one: a program the deck runs says who it is by the id it was started with,
        // which stays its own when the person gives the app another name)
        let by_id = Some(word("id"))
            .filter(|i| is_id(i))
            .and_then(|i| store::get(&self.book, i).ok().flatten());
        let Some(app) = by_id.or_else(|| store::named(&self.book, word("name")).ok().flatten())
        else {
            if what != "tell" {
                back(format!(
                    "there is no app called “{}”",
                    py::head(word("name"), 60)
                ));
            }
            return;
        };
        let r = match what {
            "tell" => {
                if let Err(e) = self.tell(&app, word("level"), word("text"), &from) {
                    tracing::warn!("apps: what an app said was not kept: {e:#}");
                }
                return;
            }
            "deploy" => self.deploy(&app.id, &from, false),
            "test" => self.deploy(&app.id, &from, true),
            "start" => self.start_now(&app.id),
            "stop" => self.stop_now(&app.id),
            "restart" => self.restart(&app.id),
            "cancel" => self.cancel(&app.id),
            "key" => {
                // (only the path travelled; the session is told where the file is, never the key)
                let (how, path) = (word("how"), word("path"));
                match self.key_hand(&app, &from, how, path) {
                    Ok(said) => {
                        let (zh, en) = match how {
                            "write" => (
                                format!("会话 {from} 给它做了一把新钥匙，写到了 {path}"),
                                format!("The session {from} made it a new key, written to {path}"),
                            ),
                            "read" => (
                                format!("会话 {from} 让 Sturnus 收下了 {path} 里的钥匙"),
                                format!("The session {from} had Sturnus take the key in {path}"),
                            ),
                            _ => (
                                format!("会话 {from} 给它换了一把新钥匙"),
                                format!("The session {from} gave it a new key"),
                            ),
                        };
                        let _ = store::event(
                            &self.book,
                            &app.id,
                            self.now(),
                            "info",
                            &zh,
                            &en,
                            &from,
                            false,
                        );
                        back(said);
                    }
                    Err(n) => back(format!("app “{}”: no key: {}", app.name, n.en)),
                }
                return;
            }
            "remove" => {
                // (on a thread of its own, as a restart is: its program is waited for to end, and the pass goes on
                // with the other apps meanwhile)
                let me = self.clone();
                std::thread::spawn(move || {
                    let said = match me.drop(&app.id, &from) {
                        Ok(_) => {
                            (me.note)(
                                tx(
                                    &format!("会话 {from} 移除了应用「{}」", app.name),
                                    &format!("The session {from} removed the app “{}”", app.name),
                                ),
                                true,
                            );
                            format!(
                                "app “{}” is removed: its program is ended, its row, its events and its logs are gone",
                                app.name
                            )
                        }
                        Err(n) => format!("app “{}”: no remove: {}", app.name, n.en),
                    };
                    (me.send)(&from, &said, false);
                });
                return;
            }
            _ => return,
        };
        match r {
            // (a deploy or a test tells how it went when it has ended)
            Ok(_) if matches!(what, "deploy" | "test") => {}
            Ok(_) => back(format!("app “{}”: {what} asked of the deck", app.name)),
            Err(n) => back(format!("app “{}”: no {what}: {}", app.name, n.en)),
        }
    }

    // ---------- the pass ----------

    /// One pass of the part's loop: hand-ins taken in, each app looked at (ended ones started again, those to end
    /// ended, addresses asked), `apps.json` written when something changed. The seconds to rest.
    pub fn pass(&self) -> f64 {
        if self.is_off() {
            return 60.0;
        }
        // (before anything is handed in or sent: an address changed where this program did not see it)
        if let Ok(apps) = store::all(&self.book) {
            for a in &apps {
                self.rebind(a);
            }
        }
        self.handed();
        let apps = match store::all(&self.book) {
            Ok(apps) => apps,
            Err(e) => {
                tracing::warn!("apps: the record could not be read: {e:#}");
                return 5.0;
            }
        };
        let now = self.now();
        for a in &apps {
            if a.runs() {
                self.mind(a, now);
            } else {
                self.look_address(a, now);
            }
        }
        {
            // (what is known of apps that are no more is let go)
            let mut live = self.live.lock().unwrap_or_else(|e| e.into_inner());
            live.retain(|id, l| !l.busy.is_empty() || apps.iter().any(|a| &a.id == id));
        }
        self.write_json();
        2.0
    }

    /// The key, the tools kept and the person's switches of APP taken away where its address changed where this
    /// program did not see it (by 0.45.2, between two runs of this one), as a change of address here takes them; the
    /// record then says where they belong. A row that does not say it yet (made by 0.45.2) is told.
    fn rebind(&self, app: &App) {
        if app.bound == super::agent::bound_of(app) {
            return;
        }
        let _one = self.gate.lock().unwrap_or_else(|e| e.into_inner());
        // (as the record has it under the gate)
        let Some(a) = store::get(&self.book, &app.id).ok().flatten() else {
            return;
        };
        let now = super::agent::bound_of(&a);
        if a.bound == now {
            return;
        }
        if a.bound.is_empty() {
            let _ = self.book.tx(|c| store::set_bound_in(c, &a.id, &now));
            return;
        }
        super::keys::drop(&a.id);
        if super::keys::has(&a.id) {
            // (nothing is sent to it meanwhile, nor is it looked at: the record still says another place. Closed and
            // its tools forgotten now; begun anew once the key can go)
            let _ = self.book.tx(|c| store::anew_in(c, &a.id));
            if !self.with(&a.id, |l| std::mem::replace(&mut l.unbound_said, true)) {
                tracing::warn!("apps: the key of {} could not be taken away", a.id);
            }
            return;
        }
        self.with(&a.id, |l| l.unbound_said = false);
        let done = self.book.tx(|c| {
            store::anew_in(c, &a.id)?;
            store::set_bound_in(c, &a.id, &now)
        });
        if done.is_err() {
            return;
        }
        if a.runs()
            && let Err(e) = super::keys::ensure(&a.id)
        {
            tracing::warn!("apps: no key could be made for {}: {e}", a.id);
        }
        let _ = store::event(
            &self.book,
            &a.id,
            self.now(),
            "info",
            "地址在 Sturnus 之外被改过：原来的钥匙、记下的工具和为会话打开的开关都不再沿用",
            "Its address was changed outside Sturnus: the key, the tools kept and what was opened to sessions do not carry over",
            "",
            false,
        );
        self.with(&a.id, |l| l.list_due = true);
    }

    /// One app the deck runs, looked at.
    /// One app looked after, as a pass does for each (APP: the row as the pass read it, which may be older than the
    /// record by the time this runs).
    pub fn mind(&self, app: &App, now: f64) {
        let (busy, known) = self.with(&app.id, |l| {
            let known = l.known;
            l.known = true;
            // (a deck that begins finds it: what it offers is asked for once it answers)
            if !known {
                l.list_due = true;
            }
            (l.busy, known)
        });
        if busy == "restart" {
            return; // (the thread that restarts it has it)
        }
        match self.look(app) {
            Run::Alive => {
                let stop_at = self.with(&app.id, |l| l.stop_at);
                if !app.wanted && stop_at == 0.0 {
                    // (as the record has it now: the person may have wanted it running again since this pass read it)
                    let still = store::get(&self.book, &app.id)
                        .ok()
                        .flatten()
                        .is_some_and(|f| !f.wanted && f.pid == app.pid);
                    if still {
                        self.stop_begin(app);
                    }
                } else if stop_at > 0.0 && now - stop_at >= self.times.grace {
                    // (asked to end and still there: ended. `look` saw it to be the app's own a moment ago)
                    self.end_now(app);
                }
                let host = match app.port {
                    0 => Some(""),
                    port => run::answers(port),
                };
                let read_rev = {
                    let asked = *self.asked.lock().unwrap_or_else(|e| e.into_inner());
                    now - asked < 90.0
                };
                let due = self.with(&app.id, |l| {
                    l.up = host.is_some();
                    if let Some(h) = host.filter(|h| !h.is_empty()) {
                        l.host = h;
                    }
                    if l.up && now - app.started >= self.times.quick {
                        l.quick = 0;
                    }
                    let due = read_rev && now - l.rev_at >= self.times.rev;
                    if due {
                        l.rev_at = now;
                    }
                    due
                });
                if due {
                    let rev = run::rev_of(&app.folder);
                    self.with(&app.id, |l| l.rev_now = rev);
                }
                // (its tools asked for once it answers after a start, and every `LIST_EVERY` besides: on a thread of
                // their own)
                self.list_if_due(app, now, app.port > 0 && host.is_some());
                self.log_trim(&app.id);
            }
            Run::Ended(st) => {
                let quick_end = now - app.started < self.times.quick;
                let most = self.times.again.len();
                let (stopping, before) = self.with(&app.id, |l| (l.stop_at > 0.0, l.quick));
                let counted = !stopping && known;
                let tries = match (counted, quick_end) {
                    (false, _) => before,
                    (true, true) => before + 1,
                    (true, false) => 1,
                };
                let failing = counted && app.wanted && quick_end && tries >= most;
                match store::ended(&self.book, &app.id, app.pid, failing) {
                    Ok(true) => {}
                    // (the record has moved on since this pass read it: what runs now is not this one's to judge, and
                    // nothing that is kept of it is touched)
                    Ok(false) => return,
                    Err(e) => tracing::warn!("apps: an end could not be noted: {e:#}"),
                }
                let wait = self.with(&app.id, |l| {
                    l.up = false;
                    l.stop_at = 0.0;
                    if counted {
                        l.quick = tries;
                        l.next = now + self.times.again[tries.clamp(1, most) - 1];
                        l.why = Some(run::ended_how(st));
                    }
                    l.next - now
                });
                if stopping || !known || !app.wanted {
                    return;
                }
                let how = run::ended_how(st);
                let then = if failing {
                    no(
                        format!("连着 {most} 次一启动就结束，不再自动启动"),
                        format!(
                            "it ended right after its start {most} times in a row: not started again by itself"
                        ),
                    )
                } else {
                    no(
                        format!("{wait:.0} 秒后重新启动"),
                        format!("started again in {wait:.0} s"),
                    )
                };
                let _ = store::event(
                    &self.book,
                    &app.id,
                    now,
                    "warn",
                    &format!("{}；{}", how.zh, then.zh),
                    &format!("{}; {}", how.en, then.en),
                    "",
                    false,
                );
                if failing {
                    (self.note)(
                        tx(
                            &format!("应用「{}」{}", app.name, then.zh),
                            &format!("The app “{}”: {}", app.name, then.en),
                        ),
                        false,
                    );
                }
            }
            Run::None => {
                if !app.wanted
                    || app.failing
                    || !busy.is_empty()
                    || now < self.with(&app.id, |l| l.next)
                {
                    return;
                }
                let _one = self.gate.lock().unwrap_or_else(|e| e.into_inner());
                // (as things are now: an action may have started it meanwhile, or have it in hand)
                if !self.with(&app.id, |l| l.busy.is_empty()) {
                    return;
                }
                let Ok(Some(fresh)) = store::get(&self.book, &app.id) else {
                    return;
                };
                if fresh.pid != 0 || !fresh.wanted || fresh.failing {
                    return;
                }
                if let Err(n) = self.start(&fresh) {
                    let most = self.times.again.len();
                    let tries = self.with(&app.id, |l| {
                        l.why = Some(n.clone());
                        l.quick += 1;
                        l.next = now + self.times.again[l.quick.clamp(1, most) - 1];
                        l.quick
                    });
                    if tries >= most {
                        let _ = store::gave_up(&self.book, &app.id);
                        let _ =
                            store::event(&self.book, &app.id, now, "warn", &n.zh, &n.en, "", false);
                    }
                }
            }
        }
    }

    /// The program of an app that was asked to end and did not, ended.
    fn end_now(&self, app: &App) {
        if self.look(app) == Run::Alive && app.pid > 1 {
            // SAFETY: killpg sends a signal to the group the app's program leads, seen to be it a moment ago.
            unsafe {
                libc::killpg(app.pid as libc::pid_t, libc::SIGKILL);
            }
        }
    }

    /// An app that is only an address, asked whether it answers every `Times::look` seconds, on a thread of its
    /// own (a name that takes long to look up holds nothing else up).
    fn look_address(&self, app: &App, now: f64) {
        let Some((_, host, port)) = an_address(&app.url) else {
            return;
        };
        let moved_outside = !app.bound.is_empty() && app.bound != super::agent::bound_of(app);
        if moved_outside || (super::agent::away(app) && !app.away_open) {
            // (not on this machine, and not opened by the person, or moved where this program did not see it and not
            // yet begun anew: not even looked at. A look asks for the name and
            // connects, and a session with no network of its own could ask through it, an address at a time)
            self.with(&app.id, |l| {
                l.up = false;
                l.looked = 0.0;
            });
            return;
        }
        let up = self.with(&app.id, |l| l.up);
        self.list_if_due(app, now, up);
        let due = self.with(&app.id, |l| {
            let due = !l.looking && (l.looked == 0.0 || now - l.looked >= self.times.look);
            if due {
                l.looking = true;
            }
            due
        });
        if !due {
            return;
        }
        let (me, id) = (self.clone(), app.id.clone());
        std::thread::spawn(move || {
            let up = run::host_answers(&host, port);
            let now = me.now();
            me.with(&id, |l| {
                l.up = up;
                l.looked = if now > 0.0 { now } else { 1.0 };
                l.looking = false;
            });
        });
    }

    /// `apps.json` in the mail home: what `amail app list` and its like read. Written when it differs from what
    /// was written last.
    fn write_json(&self) {
        if self.is_off() {
            return;
        }
        let Ok(apps) = store::all(&self.book) else {
            return;
        };
        let tools = store::tools_listed(&self.book).unwrap_or_default();
        let rows: Vec<Value> = apps
            .iter()
            .map(|a| {
                // (for sessions and programs: in English, whatever the page is read in)
                let v = sturnus_base::with_lang(Some(sturnus_base::Lang::En), || self.view(a, 0));
                json!({"id": v["id"], "name": v["name"], "kind": v["kind"], "state": v["state"], "busy": v["busy"],
                       "url": v["url"], "port": v["port"], "folder": v["folder"], "by": v["by"], "rev": v["rev"],
                       "say": v["say"], "level": v["level"], "said_at": v["said_at"], "why": v["why"],
                       "log": v["log"], "deploy_log": self.log_file(&a.id, "deploy").to_string_lossy(),
                       "dep": v["dep"], "agent": v["agent"], "tools": tools.get(&a.id).copied().unwrap_or(0)})
            })
            .collect();
        let text = Value::Array(rows.clone()).to_string();
        let mut written = self.written.lock().unwrap_or_else(|e| e.into_inner());
        if *written == text {
            return;
        }
        let put = sturnus_mail::path(&["apps.json"])
            .and_then(|p| sturnus_mail::put(&p, &json!({"at": self.now(), "apps": rows}), None));
        match put {
            Ok(()) => *written = text,
            Err(e) => tracing::warn!("apps: apps.json could not be written: {e}"),
        }
    }
}

impl Apps {
    /// The plugin is switched off by the person: from now on this one starts nothing, every program it runs is asked
    /// to end and is ended when it has not after `Times::grace`, and what it wrote for sessions (`apps.json`) is
    /// taken away. Which apps are wanted running stays as it is: they are started again when the plugin is switched
    /// on. The waiting is on a thread of its own, which is given back.
    pub fn rest(&self) -> std::thread::JoinHandle<()> {
        self.off.store(true, std::sync::atomic::Ordering::SeqCst);
        // (what sessions wait for is answered now: refused)
        self.refuse_under_way();
        let me = self.clone();
        std::thread::spawn(move || {
            // (a build or a test under way is ended with what it started; its deploy then says nothing more)
            let stepping: Vec<String> = {
                let live = me.live.lock().unwrap_or_else(|e| e.into_inner());
                live.iter()
                    .filter(|(_, l)| l.step > 1)
                    .map(|(id, _)| id.clone())
                    .collect()
            };
            for id in &stepping {
                me.step_end(id);
            }
            // (a start under way has the gate: it is let finish, so that what it started is seen here)
            let _one = me.gate.lock().unwrap_or_else(|e| e.into_inner());
            if let Ok(f) = sturnus_mail::path(&["apps.json"]) {
                let _ = std::fs::remove_file(f);
            }
            let Ok(apps) = store::all(&me.book) else {
                return;
            };
            let running: Vec<App> = apps
                .into_iter()
                .filter(|a| a.runs() && me.look(a) == Run::Alive)
                .collect();
            for a in &running {
                me.stop_begin(a);
            }
            let until = Instant::now() + Duration::from_secs_f64(me.times.grace);
            while Instant::now() < until && running.iter().any(|a| me.look(a) == Run::Alive) {
                std::thread::sleep(Duration::from_millis(40));
            }
            for a in &running {
                me.end_now(a);
            }
            // (each seen to have ended, which takes the ones this process started from the system: none is left
            // behind as a process that has ended and that nobody asks after)
            let until = Instant::now() + Duration::from_secs(3);
            while Instant::now() < until && running.iter().any(|a| me.look(a) == Run::Alive) {
                std::thread::sleep(Duration::from_millis(20));
            }
            for a in &running {
                if me.look(a) == Run::Alive {
                    // (the system has not ended it yet: it stays in the record, for the next loading to find)
                    tracing::warn!("apps: the program of {} (pid {}) did not end", a.id, a.pid);
                    continue;
                }
                let _ = store::ended(&me.book, &a.id, a.pid, false);
                let _ = store::event(
                    &me.book,
                    &a.id,
                    me.now(),
                    "info",
                    "「应用」被关掉了，它跟着停下；再打开时会重新启动",
                    "Apps were switched off and it was stopped with them; it starts again when they are switched on",
                    "",
                    false,
                );
            }
        })
    }
}

// ---------- the part as a plugin ----------

/// What the part is made with, beside what the kernel gives it: the deck's clock, how long things are waited for (a
/// test sets them low), and how the listening ports are read.
pub struct Parts {
    pub clock: Arc<dyn Fn() -> f64 + Send + Sync>,
    pub times: Times,
    pub listening: super::Listening,
    pub page: super::PageAt,
}

impl Parts {
    /// On this machine.
    pub fn real() -> Parts {
        Parts {
            clock: Arc::new(sturnus_base::now),
            times: Times::default(),
            listening: sturnus_deck::bot::listening_here(),
            page: Arc::new(run::page_at),
        }
    }
}

/// Mail from the deck to a session there is, and to no other name (the name is a hand-in's own word, and a mailbox
/// is a folder by that name: `a_mailbox`).
fn mail(to: &str, text: &str, question: bool) {
    let there =
        a_mailbox(to) && sturnus_mail::everyone().is_ok_and(|all| all.iter().any(|n| n == to));
    if there {
        let kind = if question { "question" } else { "fyi" };
        if let Err(e) = sturnus_mail::send("sturnus", to, text, Some(kind), false) {
            tracing::warn!("apps: mail to {to} could not be written: {e}");
        }
    }
}

/// The `do` words the apps' action takes (`Apps::act`), as it dispatches them: what is counted of the person's actions
/// by name (the usage plugin); a test holds the two together.
pub const DOS: &[&str] = &[
    "add",
    "set",
    "drop",
    "start",
    "stop",
    "restart",
    "deploy",
    "test",
    "cancel",
    "seen",
    "away_open",
    "only_read",
    "tool_open",
    "kind_taken",
    "key_new",
    "call",
    "agent",
];

/// The plugin as the deck's built-in plugins are described (`sturnus_deck::builtins`): its id, its name, what of the
/// web's tables is its own, the files of its page, and what sessions are told of it.
pub fn builtin() -> sturnus_deck::builtins::Builtin {
    // (the apps as last loaded: what the person's switch-off is said to)
    let last: Rc<std::cell::RefCell<Option<Apps>>> = Rc::default();
    let (made, off) = (last.clone(), last);
    sturnus_deck::builtins::Builtin {
        id: super::APPS,
        name: ("应用", "Apps"),
        about: (
            "这台机器上的小程序：由 Sturnus 启动、看着、重启和部署，在桌面上打开；程序可以把自己的状态和告警告诉 Sturnus。\
             关掉后，它启动的程序都停下；再打开时，原来在运行的重新启动。",
            "Small programs of this machine: started, watched, restarted and deployed by Sturnus, and opened on the \
             desk; a program can tell Sturnus how it is and raise an alert. Switched off, the programs it started \
             are stopped; switched on again, those that were running are started again.",
        ),
        routes: &[("GET", "/api/apps")],
        actions: &["apps"],
        views: &["app"],
        dos: DOS,
        files: &[
            ("apps.css", include_str!("../web/apps.css")),
            ("apps.js", include_str!("../web/apps.js")),
        ],
        blurb: super::cli::BLURB,
        help: super::cli::HELP,
        usual_on: true,
        plugin: Box::new(move || {
            let made = made.clone();
            plugin_made(Parts::real(), move |a| *made.borrow_mut() = Some(a.clone()))
        }),
        off: Some(Box::new(move || {
            if let Some(a) = off.borrow_mut().take() {
                a.rest();
            }
        })),
    }
}

/// The apps, provided as `apps` (`Arc<Apps>`), with its route, its action and its loop. Its tables are made in the
/// record as it loads. The apps' programs are not ended when it unloads: they run on, and the next deck finds them.
pub fn plugin(parts: Parts) -> Rc<dyn Plugin> {
    plugin_made(parts, |_| {})
}

/// `plugin`, with MADE told of the apps each time the plugin loads.
pub fn plugin_made(parts: Parts, made: impl Fn(&Apps) + 'static) -> Rc<dyn Plugin> {
    plugin_fn(
        super::APPS,
        Inject::new([api::STORE, api::WEB, api::SESSIONS]),
        move |ctx, _| {
            let book = ctx.get::<Book>(api::STORE)?;
            let web = ctx.get::<Web>(api::WEB)?;
            let sessions = ctx.get::<Arc<dyn api::Sessions>>(api::SESSIONS)?;
            let sessions = (*sessions).clone();
            let mut part = Apps::new(
                book,
                parts.clock.clone(),
                parts.times,
                Arc::new(move |text, ok| sessions.note(text, ok)),
                Arc::new(mail),
                parts.listening.clone(),
            )?;
            part.page = parts.page.clone();
            made(&part);
            ctx.provide(super::APPS, Arc::new(part.clone()))?;
            let p = part.clone();
            part::route_exact(
                ctx,
                &web,
                ORDER,
                "GET",
                "/api/apps",
                Arc::new(move |a| p.answer(a)),
            )?;
            let p = part.clone();
            part::action(ctx, &web, "apps", Arc::new(move |a| p.act(a)))?;
            let p = part.clone();
            part::looping(ctx, "apps", move || p.pass())?;
            // (the questions sessions wait on, at once: apart from the pass, which rests seconds)
            let p = part.clone();
            part::looping(ctx, "apps-asked", move || p.asked_pass())?;
            Ok(())
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A session's name is mail's: of any script, as the deck's other parts take one (`learn::a_name`), counted in
    /// characters; a blank one is none.
    #[test]
    fn a_session_s_name_is_one_word_of_any_script() {
        let wide = "评".repeat(learn::NAME_MOST);
        assert_eq!(wide.len(), 3 * learn::NAME_MOST);
        for ok in [
            "claude-a",
            "sess_1.2",
            "评测台",
            "模型-看板_2",
            "claude-评测.v2",
            "Ünïcode",
            "абв-1",
            wide.as_str(),
        ] {
            assert_eq!(a_session(ok).as_deref(), Some(ok), "{ok:?}");
            assert_eq!(
                a_session(&format!("  {ok}\n")).as_deref(),
                Some(ok),
                "{ok:?}"
            );
        }
        for blank in ["", "  ", "\t\n"] {
            assert_eq!(a_session(blank).as_deref(), Some(""), "{blank:?}");
        }
        let over = "评".repeat(learn::NAME_MOST + 1);
        for bad in [
            over.as_str(),
            "评测 台",
            "a b",
            "a/b",
            "评测/..",
            "../x",
            "评测：台",
            "a:b",
            "评测\u{200d}台",
            "a\u{200b}b",
            "评测\u{3000}台",
            "a\u{a0}b",
            "\u{202e}abc",
            "a\tb",
            "评测😀",
            "😀",
            "a\\b",
            "a\"b",
            "a<b",
            "a@b",
        ] {
            assert_eq!(a_session(bad), None, "{bad:?}");
        }
        // (one rule with the deck's: the same answer for every name here, and for those of dots alone)
        for n in [
            "claude-a",
            "评测台",
            "模型-看板_2",
            wide.as_str(),
            over.as_str(),
            "评测 台",
            "评测：台",
            "评测😀",
            "a/b",
            ".",
            "..",
            "...",
        ] {
            assert_eq!(
                a_session(n).is_some_and(|s| !s.is_empty()),
                learn::a_name(n),
                "{n:?}"
            );
        }
    }

    /// Mail goes only to a name that can be a mailbox's folder: a session's as it is, and none of dots alone.
    #[test]
    fn mail_goes_to_a_session_s_name_and_to_no_other_folder() {
        for ok in ["claude-a", "评测台", "模型-看板_2", "a.b", ".hidden-ish"] {
            assert!(a_mailbox(ok), "{ok:?}");
        }
        for bad in [
            "",
            " ",
            ".",
            "..",
            "...",
            "user",
            "all",
            " 评测台",
            "评测台\n",
            "a/b",
            "../x",
            "评测 台",
            "评测：台",
        ] {
            assert!(!a_mailbox(bad), "{bad:?}");
        }
    }

    /// What a refusal says of the rule says no ASCII and the deck's number.
    #[test]
    fn the_rule_said_is_the_rule_kept() {
        let (zh, en) = session_rule();
        let most = learn::NAME_MOST.to_string();
        assert!(zh.contains(&most) && en.contains(&most), "{zh} / {en}");
        assert!(
            en.contains("of any script") && zh.contains("任何文字"),
            "{zh} / {en}"
        );
    }
}
