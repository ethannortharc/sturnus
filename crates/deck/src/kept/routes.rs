//! The person's word on a session that lasts, the part's actions and routes, and the part as a plugin. (`kept_act`
//! 6456; in `Deck.act`: `dirs` 4615, `kept`, `resume`, `handover`, `recover`, `terminal`, `new`, `type`; in
//! `Handler.do_GET`: `/api/kept` 8381, `/api/diff`, `/api/search`, `/api/pic?`, `/api/transcript`.)

use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock};

use regex::Regex;
use serde_json::{Value, json};
use sha1::{Digest, Sha1};
use sturnus_base::{paths, py, py_len, tx};
use sturnus_kernel::{Inject, Plugin, plugin_fn};
use sturnus_store::{Book, No};
use sturnus_terms::Terms;
use sturnus_transcripts::{PIC_TYPES, transcript_items};

use super::git::{Merged, changes, repo_of, worktree_done};
use super::launch::not_ended;
use super::setup;
use super::view::{kept_words, obj};
use super::{Keep, With, sigterm};
use crate::api::{self, Done, Kept, Obj};
use crate::config::Config;
use crate::part;
use crate::sessions::{at, has, over, text_at};
use crate::util::{record_trouble, tilde, transcript_of};
use crate::web::{Answer, Asked, Reply, Web};

/// The actions this part answers.
pub const ACTS: [&str; 12] = [
    "dirs", "kept", "resume", "handover", "recover", "terminal", "new", "agents", "rules",
    "material", "move", "type",
];

/// A sub-agent's id (`SUB`).
static SUB: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(?:[0-9a-f]{6,40})$").unwrap());

fn msg(ok: bool, text: impl Into<String>) -> anyhow::Result<Done> {
    Ok((ok, Reply::Msg(text.into())))
}

fn data(ok: bool, v: Value) -> anyhow::Result<Done> {
    Ok((ok, Reply::Data(obj(v))))
}

/// `str(b.get(k) or '')`
fn word(b: &Obj, k: &str) -> String {
    py::py_str(&py::or(at(b, k), ""))
}

/// A route that failed, as the page is told (the Python's handler ends the connection with nothing said).
fn failed(a: &Asked, e: &anyhow::Error) -> Answer {
    Answer::json(
        a.req,
        &json!({"ok": false, "msg": crate::util::repr_of(e)}),
        500,
    )
}

impl Keep {
    /// The person's word on a session that lasts: its title, pinned, its workspace, stopped, archived (a running one
    /// is stopped first), deleted (an archived one only).
    pub fn kept_act(&self, b: &Obj) -> anyhow::Result<Done> {
        let (kid, what) = (word(b, "id"), text_at(b, "do"));
        if what == "seen_all" {
            // (all that is unread, read: not one by one)
            self.book.seen_all()?;
            self.kept_refresh()?;
            return data(true, json!({}));
        }
        if self.book.get(&kid)?.is_none_or(|k| k.is_empty()) {
            return msg(false, tx("找不到这条会话", "Session not found"));
        }
        let s = self.kept_live(&kid);
        let on = b.get("on").is_none_or(py::truthy);
        // (None: done, and the list is put together anew; Some: what to answer as it is)
        let did = || -> anyhow::Result<Option<Done>> {
            match what {
                "title" => self.book.set(&kid, &json!({"title": word(b, "title")}))?,
                "pin" => self.book.set(&kid, &json!({"pinned": on}))?,
                // (it is in front of the person: what it said up to now is read)
                "seen" => self.book.set(&kid, &json!({"seen": true}))?,
                "space" => self.book.set(&kid, &json!({"space": word(b, "space")}))?,
                // (which matter the whole session belongs to, by the person's word; '': what counting says again)
                "place" => {
                    let placed = match self.matters.get() {
                        Some(m) => m.record().place(&kid, &word(b, "to"), "said", None)?,
                        None => false,
                    };
                    if !placed {
                        return Ok(Some((
                            false,
                            Reply::Msg(tx("没有这个项目", "No such project").into()),
                        )));
                    }
                }
                // (out of where the page cannot reach it, into a terminal of the deck's own)
                "take" => {
                    let group = word(b, "group");
                    return Ok(Some(match &s {
                        Some(s) => self.take(&kid, s, &group)?,
                        None => self.launch(&kid, "", &group, "", false)?,
                    }));
                }
                "stop" => {
                    if !self.stop_kept(&kid, s.as_ref(), "stopped")? {
                        let runs = s.is_some() || !self.preparing(&kid).is_empty();
                        let why = if runs && paths::dry() {
                            not_ended()
                        } else if self.coming_up(&kid) {
                            tx(
                                "它的终端还在打开，过几秒再停",
                                "Its terminal is just being opened: stop it in a few seconds",
                            )
                        } else {
                            tx(
                                "它没有在这台机器的终端里跑，这里停不了",
                                "It is not running in a terminal on this machine, so it cannot be stopped from here",
                            )
                        };
                        return Ok(Some((false, Reply::Msg(why.into()))));
                    }
                }
                "archive" => {
                    if on && !self.stop_kept(&kid, s.as_ref(), "stopped")? && self.coming_up(&kid) {
                        // (it would come up all the same, put away)
                        return Ok(Some((
                            false,
                            Reply::Msg(
                                tx(
                                    "它的终端还在打开，过几秒再归档",
                                    "Its terminal is just being opened: archive it in a few seconds",
                                )
                                .into(),
                            ),
                        )));
                    }
                    self.book.set(&kid, &json!({"archived": on}))?;
                }
                "delete" => Book::drop(&self.book, &kid)?,
                // (its own worktree merged into the main branch and taken away)
                "merge" => {
                    let running = s.is_some() || !self.preparing(&kid).is_empty();
                    return self.merge(&kid, running, has(b, "drop")).map(Some);
                }
                _ => {
                    let what = py::py_str(at(b, "do"));
                    return Ok(Some((
                        false,
                        Reply::Msg(
                            tx(
                                &format!("不认识的操作 {what}"),
                                &format!("Unknown action {what}"),
                            )
                            .into(),
                        ),
                    )));
                }
            }
            Ok(None)
        };
        match did() {
            Ok(Some(done)) => return Ok(done),
            Ok(None) => {}
            Err(e) => match e.downcast_ref::<No>() {
                Some(no) => return msg(false, kept_words(&no.args)),
                None => return Err(e),
            },
        }
        self.kept_refresh()?;
        data(true, json!({}))
    }

    /// A session's own worktree merged into the main branch and taken away (`kept_act`'s `merge`).
    fn merge(&self, kid: &str, running: bool, drop: bool) -> anyhow::Result<Done> {
        if running {
            return msg(
                false,
                tx(
                    "它还在跑：先停止，再合并",
                    "It is still running: stop it first, then merge",
                ),
            );
        }
        let k = self.book.get(kid)?.unwrap_or_default();
        let wt = text_at(&k, "wt");
        if wt.is_empty() || !py::isdir(wt) {
            return msg(
                false,
                tx(
                    "这条会话没有 Sturnus 给它开的 worktree",
                    "This session has no worktree that Sturnus made for it",
                ),
            );
        }
        let top = py::realpath(wt);
        let inside = |f: &Value| {
            f.as_str().is_some_and(|f| {
                !f.is_empty() && format!("{}/", py::realpath(f)).starts_with(&format!("{top}/"))
            })
        };
        let rows = self.sessions.everyone();
        let other = rows.iter().find(|x| {
            at(x, "kept").as_str() != Some(kid)
                && !over(x)
                && ["cwd", "home", "work"].iter().any(|f| inside(at(x, f)))
        });
        if let Some(other) = other {
            let who = py::py_str(py::or_ref(
                py::or_ref(at(other, "title"), at(other, "name")),
                at(other, "id"),
            ));
            return msg(
                false,
                tx(
                    &format!("「{who}」还在这个 worktree 里跑：先停掉它，再合并"),
                    &format!(
                        "“{who}” is still running in this worktree: stop it first, then merge"
                    ),
                ),
            );
        }
        let (ok, words) = worktree_done(&top, text_at(&k, "wt_branch"), drop);
        if ok {
            self.book.set(kid, &json!({"wt": ""}))?;
            self.sessions.projects().places_clear();
            self.kept_refresh()?;
        }
        Ok((
            ok,
            match words {
                Merged::Words(w) => Reply::Msg(w),
                Merged::Ask(ask) => Reply::Data(ask),
            },
        ))
    }

    /// One of this part's actions (`Deck.act`, by the lines `api::ACTIONS` gives).
    pub fn act(&self, what: &str, b: &Obj) -> anyhow::Result<Done> {
        match what {
            // (the folders of this machine, for picking where a new session runs)
            "dirs" => {
                let d = py::realpath(&py::expanduser(&py::py_str(&py::or(at(b, "path"), "~"))));
                if !py::isdir(&d) {
                    return msg(
                        false,
                        tx(
                            &format!("没有这个目录：{d}"),
                            &format!("No such folder: {d}"),
                        ),
                    );
                }
                let listed = std::fs::read_dir(&d).and_then(|it| {
                    let mut names = vec![];
                    for e in it {
                        let e = e?;
                        let name = e.file_name().to_string_lossy().into_owned();
                        // (`e.is_dir()`: a link to a folder too)
                        if !name.starts_with('.') && e.path().is_dir() {
                            names.push(name);
                        }
                    }
                    Ok(names)
                });
                let mut names = match listed {
                    Ok(names) => names,
                    Err(e) => {
                        let why = py::strerror(e.raw_os_error().unwrap_or(0));
                        return msg(
                            false,
                            tx(
                                &format!("读不了 {d}：{why}"),
                                &format!("Can’t read {d}: {why}"),
                            ),
                        );
                    }
                };
                names.sort_by_cached_key(|n| py::lower(n).chars().collect::<Vec<char>>());
                let h = py::expanduser("~");
                let show = if d == h || d.starts_with(&format!("{h}/")) {
                    d.replacen(&h, "~", 1)
                } else {
                    d.clone()
                };
                let more = names.len().saturating_sub(500);
                names.truncate(500);
                data(
                    true,
                    json!({"path": d, "show": show, "dirs": names, "more": more}),
                )
            }
            // (the person's word on a session that lasts)
            "kept" => self.kept_act(b),
            // (a stopped session goes on, in a new terminal; with words, they are its next ask. A handover note sent
            // as it was written for the person is Sturnus's, and one they changed but that still begins as it began
            // is Sturnus's changed by them (`deck_said::Offer::judge`): written down as such once it has gone)
            "resume" => {
                let (kid, text) = (word(b, "id"), py::text(at(b, "text")));
                let text = py::strip(&text);
                let sent_at = sturnus_base::now();
                let done = self.launch(&kid, text, &word(b, "group"), &word(b, "kind"), false)?;
                if done.0
                    && let Some(kind) =
                        crate::deck_said::offered(&format!("kept:{kid}"), text, sent_at)
                {
                    crate::deck_said::record(&self.book, kind, &kid, text, sent_at);
                }
                Ok(done)
            }
            // (what another agent would be told on taking a session on: shown to the person first, to change)
            "handover" => {
                let (kid, kind) = (word(b, "id"), word(b, "kind"));
                if !sturnus_store::AGENTS.contains(&kind.as_str())
                    || self.book.get(&kid)?.is_none_or(|k| k.is_empty())
                {
                    return msg(false, tx("选一个 agent", "Pick an agent"));
                }
                // (beside: for a new session that goes on beside this one, which stays as it is)
                let beside = has(b, "beside");
                let (note, f) = self.handover_how(&kid, &word(b, "text"), beside)?;
                // (held, so that the note sent back is said to be Sturnus's, as it was written or changed by the person:
                // what it says of the tasks and of what agents said is no word of the person's)
                crate::deck_said::offer(
                    &format!("kept:{kid}"),
                    crate::deck_said::Kind::Handover,
                    &note,
                    sturnus_base::now(),
                );
                let mut out = json!({"note": note, "file": f});
                // (the project the note is about: the form that asks for it stands at one)
                if beside {
                    out["project"] = self.project_now(&kid).into();
                }
                data(true, out)
            }
            // (the sessions a restart ended: all of them on again, or the offer put away)
            "recover" => self.recover(b),
            // (how many days a session may rest before its terminal is closed; 0: never)
            // (the setup command kept for the repository a folder is in, for the form that starts a session to show
            // when a worktree is asked for: {repo, show, setup})
            "terminal" if b.contains_key("setup_of") => {
                let folder = py::realpath(&py::expanduser(&word(b, "setup_of")));
                match repo_of(&folder) {
                    Some((root, _, _)) => data(
                        true,
                        json!({"repo": root, "show": tilde(&root), "setup": setup::setup_for(&self.cfg.all(), &root)}),
                    ),
                    None => msg(
                        false,
                        tx(
                            "这个目录不在 git 仓库里",
                            "This folder is in no git repository",
                        ),
                    ),
                }
            }
            // (the setup command for a repository's new worktrees set, or taken away with '')
            "terminal" if b.contains_key("setup_for") => {
                let cmd = match setup::checked(&py::text(at(b, "setup"))) {
                    Ok(cmd) => cmd,
                    Err(why) => return msg(false, why),
                };
                let named = word(b, "setup_for");
                let root = match repo_of(&py::realpath(&py::expanduser(&named))) {
                    Some((root, _, _)) => root,
                    // (one kept for a checkout that is gone is still taken away by the name it was kept under)
                    None if cmd.is_empty()
                        && !setup::setup_for(&self.cfg.all(), &named).is_empty() =>
                    {
                        named
                    }
                    None => {
                        return msg(
                            false,
                            tx(
                                "这个目录不在 git 仓库里",
                                "This folder is in no git repository",
                            ),
                        );
                    }
                };
                setup::remember(&self.cfg, &root, &cmd)?;
                let show = tilde(&root);
                msg(
                    true,
                    if cmd.is_empty() {
                        tx(
                            &format!("{show} 的新 worktree 不再先跑准备命令"),
                            &format!("New worktrees of {show} no longer run a setup command first"),
                        )
                        .to_string()
                    } else {
                        tx(
                            &format!("{show} 的新 worktree 里，agent 开始前会先跑：{cmd}"),
                            &format!("In new worktrees of {show}, this runs before the agent starts: {cmd}"),
                        )
                        .to_string()
                    },
                )
            }
            "terminal" if b.contains_key("rest_days") => {
                let days = py::float(at(b, "rest_days")).unwrap_or(-1.0);
                if !(0.0..=365.0).contains(&days) {
                    return msg(
                        false,
                        tx(
                            "天数要在 0 到 365 之间",
                            "The days must be between 0 and 365",
                        ),
                    );
                }
                self.cfg
                    .switch(obj(json!({"rest_days": days})), days > 0.0)?;
                let d = py::format_g(days);
                if days == 0.0 {
                    return msg(
                        true,
                        tx(
                            "不再自动关掉空闲会话的终端",
                            "Idle sessions keep their terminals",
                        ),
                    );
                }
                msg(
                    true,
                    tx(
                        &format!("空闲 {d} 天的会话会自动关掉终端"),
                        &format!("A session idle for {d} days has its terminal closed"),
                    ),
                )
            }
            // (the way new terminals are opened)
            "terminal" => {
                let way = at(b, "way")
                    .as_str()
                    .and_then(sturnus_terms::way_named)
                    .filter(|w| w.usable());
                let Some(way) = way else {
                    return msg(
                        false,
                        tx(
                            "这台机器上用不了这种打开方式",
                            "That way of opening a terminal cannot be used on this machine",
                        ),
                    );
                };
                self.cfg.set_saved(obj(json!({"terminal": way.key()})))?;
                let label = way.label();
                msg(
                    true,
                    tx(
                        &format!("新终端的打开方式：{label}。已经开着的不动，下一个终端起按这个来"),
                        &format!(
                            "New terminals now open as: {label}. Those already open stay; the next one opens this way"
                        ),
                    ),
                )
            }
            "new" => self.new_session(b),
            // (what the agents are given for new work, and their programs)
            "agents" => self.agents_act(b),
            // (the files the agents read by themselves)
            "rules" => self.rules_act(b),
            // (the documents a project's agents are told of)
            "material" => self.material_act(b),
            // (sessions brought over to another model)
            "move" => self.move_act(b),
            "type" => {
                let s = Some(at(b, "id"))
                    .filter(|id| py::truthy(id))
                    .and_then(|id| self.sessions.find(&py::py_str(id)));
                if let Some(s) = s.as_ref().filter(|_| b.contains_key("seen")) {
                    // (a phone's keys, sent for the prompt it showed, or for none: a prompt that came or went since
                    // would take them as its answer. With the phone's part not loaded there is nobody to say which
                    // prompt it is at: they go nowhere)
                    let same = self
                        .phone
                        .get()
                        .is_some_and(|p| p.phone_prompt(s) == word(b, "seen"));
                    if !same {
                        return msg(
                            false,
                            tx(
                                "它的提示刚变了：看一眼屏幕再按",
                                "Its prompt has just changed: look at the screen, then press",
                            ),
                        );
                    }
                }
                // (a command, which the person's own unsent words would be sent with)
                if has(b, "clear")
                    && let Some(why) = s.as_ref().and_then(|s| self.not_clear(s))
                {
                    return Ok((false, Reply::Msg(why)));
                }
                let text = py::py_str(&py::or(at(b, "text"), ""));
                let (ok, words) =
                    self.type_in(s.as_ref(), &text, b.get("enter").is_none_or(py::truthy));
                msg(ok, words)
            }
            other => Err(py::raise("KeyError", py::repr_str(other))),
        }
    }

    /// (one session that lasts, with its conversations and terminals; or all of them, the archived too)
    fn kept_route(&self, a: &Asked) -> Answer {
        let kid = a.req.query("id").unwrap_or_default();
        if kid.is_empty() {
            let all: Vec<Value> = self
                .kept_now()
                .values()
                .filter(|k| !py::truthy(py::get(k, "unsaid")))
                .cloned()
                .collect();
            return Answer::json(a.req, &json!({"ok": true, "kept": all}), 200);
        }
        match self.kept_page(&kid) {
            Ok(Some(v)) => Answer::json(a.req, &Value::Object(v), 200),
            Ok(None) => Answer::json(
                a.req,
                &json!({"ok": false, "msg": tx("找不到这条会话", "Session not found")}),
                404,
            ),
            Err(e) => failed(a, &e),
        }
    }

    /// (what a session has changed in its folder; with a file, that file's diff)
    fn diff(&self, a: &Asked) -> anyhow::Result<Value> {
        let k = self
            .book
            .get(&a.req.query("kept").unwrap_or_default())?
            .filter(|k| !k.is_empty());
        let there = |k: &Obj, f: &str| {
            Some(text_at(k, f).to_string()).filter(|p| !p.is_empty() && py::isdir(p))
        };
        let v = k.as_ref().and_then(|k| {
            let folder = there(k, "wt")
                .or_else(|| there(k, "work"))
                .unwrap_or_else(|| text_at(k, "folder").to_string());
            let mut v = changes(&folder, &a.req.query("file").unwrap_or_default())?;
            if v.contains_key("top") {
                // (its to merge and clear away: only the worktree sturnus made for it)
                let own =
                    has(k, "wt") && at(&v, "top").as_str() == Some(&py::realpath(text_at(k, "wt")));
                v.insert("own".into(), own.into());
            }
            Some(v).filter(|v| !v.is_empty())
        });
        let mut out = obj(json!({"ok": v.is_some()}));
        match v {
            Some(v) => out.extend(v),
            None => {
                let why = if k.is_some() {
                    tx(
                        "它的目录不在 git 仓库里",
                        "Its folder is in no git repository",
                    )
                } else {
                    tx("找不到这条会话", "Session not found")
                };
                out.insert("msg".into(), why.into());
            }
        }
        Ok(Value::Object(out))
    }

    /// (one picture of a session's conversation, by where it is in the record)
    fn pic(&self, a: &Asked) -> Answer {
        let q = |k: &str| a.req.query(k);
        let int = |v: Option<String>| v.as_deref().and_then(py::py_int);
        // (`except (KeyError, ValueError, sqlite3.Error): got = None`)
        let got = (|| {
            let (kid, seg, n) = (q("kept")?, int(q("seg"))?, int(q("n"))?);
            let i = int(Some(q("i").unwrap_or_else(|| "0".into())))?;
            self.kept_pic(&kid, seg, n, i, &q("h").unwrap_or_default())
                .ok()
                .flatten()
        })();
        let Some((t, body)) = got else {
            let gone = tx("这张图片已经不在了", "This picture is no longer there");
            return Answer::json(a.req, &json!({"ok": false, "msg": gone}), 404);
        };
        let kind = PIC_TYPES
            .iter()
            .find(|(x, _)| *x == t)
            .map_or("application/octet-stream", |(_, k)| k);
        let head = |k: &str, v: &str| (k.to_string(), v.to_string());
        Answer {
            status: 200,
            headers: vec![
                head("Content-Type", kind),
                head("Content-Length", &body.len().to_string()),
                // (its address carries its digest: it never changes. All the same it is not to lie on the disk of
                // whatever computer the page is opened on)
                head("Cache-Control", "no-store"),
                head("X-Content-Type-Options", "nosniff"),
                head("Content-Security-Policy", "default-src 'none'"),
            ],
            body,
            takeover: None,
        }
    }

    pub fn transcript(&self, a: &Asked) -> anyhow::Result<Value> {
        let q = |k: &str| a.req.query(k).unwrap_or_default();
        let (sid, sub, kid) = (q("id"), q("sub"), q("kept"));
        if !kid.is_empty() {
            // (a session that lasts: all its conversations, one after another; N of them, the last 200 unless more
            // are asked for)
            let n = a
                .req
                .query("n")
                .map_or(Some(200), |n| py::py_int(&n))
                .unwrap_or(200);
            if q("page") == "1" {
                let before = q("before");
                let cursor = before
                    .split_once(':')
                    .and_then(|(seg, n)| Some((seg.parse().ok()?, n.parse().ok()?)));
                if !before.is_empty() && cursor.is_none() {
                    return Ok(json!({"ok":false,"msg":"Invalid cursor"}));
                }
                let (items, more, reset) = self.history_page(&kid, cursor)?;
                let sig = format!("{:x}", Sha1::digest(serde_json::to_vec(&items)?));
                if cursor.is_none() && q("have") == sig {
                    return Ok(json!({"same":true,"sig":sig,"more":more}));
                }
                return Ok(json!({"items":items,"sig":sig,"more":more,"reset":reset}));
            }
            let (items, more) = self.kept_said(&kid, n)?;
            // (the page that shows it asks every second or so while it works: what it already has is not sent again)
            let mut mark = vec![json!(items.len())];
            for i in &items[items.len().saturating_sub(4)..] {
                let pics = at(i, "pics").as_array().map_or(0, Vec::len);
                mark.push(json!([
                    at(i, "seg"),
                    at(i, "at"),
                    at(i, "who"),
                    py_len(text_at(i, "text")),
                    pics
                ]));
            }
            let sig: String = Sha1::digest(py::dumps(&Value::Array(mark), true).as_bytes())
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect();
            let sig = &sig[..16];
            if q("have") == sig {
                return Ok(json!({"same": true, "sig": sig, "more": more}));
            }
            return Ok(json!({"items": items, "sig": sig, "more": more}));
        }
        let s = self.sessions.find(&sid);
        let mut path = s.as_ref().and_then(transcript_of).filter(|p| !p.is_empty());
        if let Some(p) = path.as_ref().filter(|_| !sub.is_empty()) {
            // (one of its sub-agents' conversations, from beside its own)
            let f = p
                .strip_suffix(".jsonl")
                .filter(|_| SUB.is_match(&sub))
                .map(|stem| format!("{stem}/subagents/agent-{sub}.jsonl"));
            path = f.filter(|f| py::exists(f));
        }
        // (a session that lasts is read from its record, as its own page reads it: the pictures are there)
        let live = s.as_ref().filter(|_| sub.is_empty()).map(|s| at(s, "id"));
        let kept = self.kept_now();
        let kid = live.and_then(|id| {
            kept.iter()
                .find(|(_, v)| v.get("live") == Some(id))
                .map(|(k, _)| k.clone())
        });
        if let Some(kid) = kid {
            match self.kept_items(&kid, 120) {
                Ok(items) => return Ok(json!({"items": items, "kept": kid})),
                Err(e) if record_trouble(&e) => {}
                Err(e) => return Err(e),
            }
        }
        Ok(json!({"items": path.map_or(vec![], |p| transcript_items(&p, 120))}))
    }
}

/// What the part is made with, beside what the kernel gives it.
pub struct Parts {
    pub terms: Arc<Terms>,
    /// A process told to end (`os.kill(pid, signal.SIGTERM)`).
    pub kill: Arc<dyn Fn(i64) + Send + Sync>,
}

impl Parts {
    /// On this machine: the terminals the sessions' part has too, and a real signal.
    pub fn real(terms: Arc<Terms>) -> Parts {
        Parts {
            terms,
            kill: Arc::new(sigterm),
        }
    }
}

/// The sessions that last, provided as `kept` (`Arc<dyn api::Kept>`), with its routes, actions and two loops.
pub fn plugin(parts: Parts) -> Rc<dyn Plugin> {
    plugin_fn(
        api::KEPT,
        Inject::new(api::needs(api::KEPT).iter().copied()),
        move |ctx, _| {
            let cfg = ctx.get::<Config>(api::CONFIG)?;
            let book = ctx.get::<Book>(api::STORE)?;
            let web = ctx.get::<Web>(api::WEB)?;
            let sessions = ctx.get::<Arc<dyn api::Sessions>>(api::SESSIONS)?;
            let accounts = ctx.get::<Arc<dyn api::Accounts>>(api::ACCOUNTS)?;
            let summaries = ctx.get::<Arc<dyn api::Summaries>>(api::SUMMARIES)?;
            let tasks = ctx.get::<Arc<dyn api::Tasks>>(api::TASKS)?;
            let keep = Arc::new(Keep::new(With {
                cfg,
                terms: parts.terms.clone(),
                book,
                sessions: (*sessions).clone(),
                accounts: (*accounts).clone(),
                summaries: (*summaries).clone(),
                tasks: (*tasks).clone(),
                kill: parts.kill.clone(),
            }));
            ctx.provide(api::KEPT, Arc::new(keep.clone() as Arc<dyn Kept>))?;
            // (the phone's side, above this part: taken as it loads)
            api::late(ctx, api::PHONE, &keep.phone)?;
            // (and the matters: the list says which matter each session's work is on)
            api::late(ctx, api::MATTERS, &keep.matters)?;

            let k = keep.clone();
            part::route(
                ctx,
                &web,
                140,
                "GET",
                "/api/kept",
                Arc::new(move |a| k.kept_route(a)),
            )?;
            let k = keep.clone();
            let answer = move |a: &Asked| match k.diff(a) {
                Ok(v) => Answer::json(a.req, &v, 200),
                Err(e) => failed(a, &e),
            };
            part::route(ctx, &web, 150, "GET", "/api/diff", Arc::new(answer))?;
            // (where something was said, in any session's conversations)
            let k = keep.clone();
            let answer =
                move |a: &Asked| match k.search(py::strip(&a.req.query("q").unwrap_or_default())) {
                    Ok(hits) => Answer::json(a.req, &json!({"ok": true, "hits": hits}), 200),
                    Err(e) => failed(a, &e),
                };
            part::route(ctx, &web, 160, "GET", "/api/search", Arc::new(answer))?;
            let k = keep.clone();
            part::route(
                ctx,
                &web,
                170,
                "GET",
                "/api/pic?",
                Arc::new(move |a| k.pic(a)),
            )?;
            for (order, path) in [(172, "/api/shown"), (173, "/api/step")] {
                let k = keep.clone();
                let answer = move |a: &Asked| {
                    let r = if order == 172 { k.shown(a) } else { k.step(a) };
                    r.unwrap_or_else(|e| failed(a, &e))
                };
                part::route_exact(ctx, &web, order, "GET", path, Arc::new(answer))?;
            }
            let k = keep.clone();
            let answer = move |a: &Asked| match k.transcript(a) {
                Ok(v) => Answer::json(a.req, &v, 200),
                Err(e) => failed(a, &e),
            };
            part::route(ctx, &web, 180, "GET", "/api/transcript", Arc::new(answer))?;

            let k = keep.clone();
            let page = move |a: &Asked| {
                let v = match a.req.query("kind") {
                    Some(kind) => {
                        let of = |x: &str| a.req.query(x).unwrap_or_default();
                        k.given_new(&kind, &of("cwd"), &of("matter"), &of("space"))
                    }
                    None => k.agents_page(),
                };
                Answer::json(a.req, &v, 200)
            };
            part::route_exact(ctx, &web, 185, "GET", "/api/agents", Arc::new(page))?;
            let k = keep.clone();
            let page = move |a: &Asked| {
                let of = |x: &str| a.req.query(x).unwrap_or_default();
                match k.rules_page(&of("of"), &of("piece")) {
                    Ok(Some(v)) => Answer::json(a.req, &v, 200),
                    Ok(None) => Answer::json(
                        a.req,
                        &json!({"ok": false, "msg": tx("找不到了", "It is not there any more")}),
                        404,
                    ),
                    Err(e) => failed(a, &e),
                }
            };
            part::route_exact(ctx, &web, 187, "GET", "/api/rules", Arc::new(page))?;
            let k = keep.clone();
            let list = move |a: &Asked| match k.material(&a.req.query("id").unwrap_or_default()) {
                Some(v) => Answer::json(a.req, &v, 200),
                None => Answer::json(
                    a.req,
                    &json!({"ok": false, "msg": tx("没有这个项目", "No such project")}),
                    404,
                ),
            };
            part::route_exact(ctx, &web, 186, "GET", "/api/material", Arc::new(list))?;

            for what in ACTS {
                let k = keep.clone();
                let act =
                    move |a: &Asked| k.act(what, &a.body.as_object().cloned().unwrap_or_default());
                part::action(ctx, &web, what, Arc::new(act))?;
            }

            // (`keep_loop`: twelve seconds after the start, then every fifteen; `index_loop`: eight, then every ten minutes)
            let (k, begun) = (keep.clone(), AtomicBool::new(false));
            part::looping(ctx, "keep", move || {
                if begun.swap(true, Ordering::Relaxed) {
                    k.keep_pass()
                } else {
                    12.0
                }
            })?;
            // (new after 0.53: sessions brought over to another model, one at a time)
            let k = keep.clone();
            part::looping(ctx, "moves", move || k.moves_pass())?;
            let (k, begun) = (keep.clone(), AtomicBool::new(false));
            part::looping(ctx, "index", move || {
                if begun.swap(true, Ordering::Relaxed) {
                    k.index_pass()
                } else {
                    8.0
                }
            })?;
            Ok(())
        },
    )
}
