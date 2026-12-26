//! What the page does with a session: the actions of `Deck.act` (4540) that are this part's (`say`, `attribute`, the
//! channel's four, `jump`, `send`, `rename`, `stop`, `unlock`, `titles`), with `board_act` (4842), `_ask` (6860),
//! `rename` (6867) and `codex_set_name` (6904).

use std::io::{Read, Write};
use std::sync::{Arc, LazyLock};
use std::time::Duration;

use regex::Regex;
use serde_json::{Value, json};
use sturnus_base::{now, paths, py, py_slice, tx};

use super::collect::obj;
use super::world::{end_all, loc_of, shared_service};
use super::{Hub, ME_NAME, at, has, over, pid_at, text_at};
use crate::api::{Done, Obj, Sessions};
use crate::util::{Run, repr_of, say_how};
use crate::web::Reply;

/// `NAME` (terms.py): a name a session or a group may have.
static NAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\A[A-Za-z0-9][A-Za-z0-9_.-]{0,40}\z").unwrap());
static LOCK_KEY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\A[0-9a-f]{12}\z").unwrap());

fn msg(ok: bool, text: impl Into<String>) -> anyhow::Result<Done> {
    Ok((ok, Reply::Msg(text.into())))
}

/// `(body.get(k) or '').strip()`
fn stripped(b: &Obj, k: &str) -> String {
    py::strip(&py::text(at(b, k))).to_string()
}

/// `except ValueError as e`: what amail refuses in words (and `int()` of what is no number).
fn value_error(e: &anyhow::Error) -> bool {
    sturnus_mail::is_value_error(e)
        || e.downcast_ref::<py::Raised>()
            .is_some_and(|r| r.kind == "ValueError")
}

impl Hub {
    /// The session an action is about (`self.find(body.get('id')) if body.get('id') else None`).
    fn about(&self, b: &Obj) -> Option<Obj> {
        at(b, "id")
            .as_str()
            .filter(|id| !id.is_empty())
            .and_then(|id| self.find(id))
    }

    /// (words for a session, as the person's: how they get there follows how it stands)
    pub(crate) fn act_say(&self, b: &Obj) -> anyhow::Result<Done> {
        self.act_say_as(b, None)
    }

    /// `act_say`, of words GIVEN says Sturnus composed (a task's brief, a team's instruction, the bot's draft: the
    /// parts' `say`), else of words that may be the assistant's draft offered for the session (`deck_said::offer`).
    /// What Sturnus composed of them is written down (`deck_said`) when they are typed in; queued, the queue writes it
    /// down when it types them in; mailed, never: mail is no turn of the person's.
    pub(crate) fn act_say_as(
        &self,
        b: &Obj,
        given: Option<crate::deck_said::Offer>,
    ) -> anyhow::Result<Done> {
        let text = stripped(b, "text");
        let Some(s) = self.about(b).filter(|_| !text.is_empty()) else {
            return msg(false, tx("先写要说的话", "Write what to say first"));
        };
        let name = py::py_str(at(&s, "name"));
        let how = say_how(&s);
        if how == "gone" {
            return msg(
                false,
                tx(&format!("{name} 已经退出了"), &format!("{name} has exited")),
            );
        }
        if how == "menu" {
            return msg(
                false,
                tx(
                    &format!(
                        "{name} 停在一个授权或选择提示上，打进去的字会被当成对它的回答：先进终端处理它"
                    ),
                    &format!(
                        "{name} is stopped at a permission or choice prompt, and typed text would answer it: handle it in the terminal first"
                    ),
                ),
            );
        }
        // (what Sturnus composed of these words: as the part that sends them says, else the assistant's draft of a
        // reply held for the session, sent as it was drafted or changed but still holding it, and marked sent then.
        // Rewritten, they are the person's)
        let sent_at = now();
        let composed = || {
            given
                .clone()
                .filter(|o| o.judge(&text).is_some())
                .or_else(|| {
                    crate::deck_said::offered_as(
                        &format!("session:{}", py::py_str(at(&s, "id"))),
                        &text,
                        sent_at,
                    )
                    .map(|x| x.1)
                })
        };
        if how == "type" || how == "queue" {
            // (a part not loaded has nothing to say: the words were not taken)
            let (ok, r) = if how == "type" {
                let (ok, said) = self
                    .kept
                    .get()
                    .map_or((false, String::new()), |k| k.type_in(Some(&s), &text, true));
                if ok && let Some(o) = composed() {
                    crate::deck_said::record_offered(
                        &self.book,
                        &o,
                        &crate::deck_said::kept_of(&s),
                        &text,
                        sent_at,
                    );
                }
                (ok, Reply::Msg(said))
            } else {
                // (written down when the queue types them in: one the person deletes from the queue is never sent)
                let mut add = obj(json!({"do": "add", "text": text, "to": name, "mode": "plain"}));
                if let Some(o) = composed() {
                    add.insert(crate::queue::OFFER_KEY.into(), o.to_json());
                }
                match self.queue.get() {
                    Some(q) => q.queue_act(&add)?,
                    None => (false, Reply::Msg(String::new())),
                }
            };
            if !ok {
                return Ok((false, r));
            }
            let mut data = match r {
                Reply::Data(d) => d,
                Reply::Msg(m) => obj(json!({"msg": m})),
            };
            data.insert("how".into(), how.into());
            return Ok((true, Reply::Data(data)));
        }
        // (mail: no turn of the person's, nothing written down)
        if sturnus_mail::send(ME_NAME, &name, &text, Some("question"), false)?.is_empty() {
            return msg(false, tx("发不出去", "Could not send"));
        }
        if let Some(mind) = self.mind.get() {
            mind.wake(&name, false)?;
        }
        let said = tx(
            &format!("放进了 {name} 的信箱：它不在 Zellij 或 tmux 里，下一步就会看到"),
            &format!("Put in the mailbox of {name}: it is not in Zellij or tmux, and sees it next"),
        )
        .to_string();
        Ok((true, Reply::Data(obj(json!({"msg": said, "how": "mail"})))))
    }

    /// (the person's word on which project a session works on; '' goes back to what was found)
    pub(crate) fn act_attribute(&self, b: &Obj) -> anyhow::Result<Done> {
        let v = py::text(at(b, "project"));
        let Some(s) = self.about(b) else {
            return msg(false, tx("找不到这个会话", "Session not found"));
        };
        let p = self.projects.known_of(&v);
        if !v.is_empty()
            && p.is_none()
            && v.strip_prefix("w:")
                .is_none_or(|w| self.projects.ws_channel(w).is_none())
        {
            return msg(false, tx("没有这个项目", "No such project"));
        }
        // (the next collect places it so: only that thread changes what is known)
        self.projects.set_manual(&py::py_str(at(&s, "id")), &v);
        let name = py::py_str(at(&s, "name"));
        let p_name = p
            .as_ref()
            .filter(|p| !p.is_empty())
            .map(|p| py::py_str(at(p, "name")));
        let zh = match &p_name {
            Some(p) => format!("项目 {p} 的"),
            None if !v.is_empty() => "工作区本身的".into(),
            None => "按它的目录和改的文件找到的项目的".into(),
        };
        let en = match &p_name {
            Some(p) => format!("project {p}"),
            None if !v.is_empty() => "the workspace itself".into(),
            None => "the project found from its folder and the files it changes".into(),
        };
        msg(
            true,
            tx(
                &format!("{name} 算作{zh}会话"),
                &format!("{name} now counts as a session of {en}"),
            ),
        )
    }

    /// The person on a channel: posts, starts or closes a discussion, has read it.
    pub(crate) fn board_act(&self, what: &str, key: &str, body: &Obj) -> anyhow::Result<Done> {
        let meta = match sturnus_mail::channels()?
            .get(key)
            .and_then(Value::as_object)
            .filter(|m| !m.is_empty())
        {
            Some(m) => m.clone(),
            None => {
                // (a project's or a workspace's that nobody has posted to yet)
                let ch = self
                    .projects
                    .channel(self.projects.known_of(key).as_ref())
                    .or_else(|| self.projects.ws_channel(key));
                let Some(ch) = ch.filter(|c| !c.is_empty()) else {
                    return msg(false, tx("没有这个讨论区", "No such channel"));
                };
                sturnus_mail::chan_ensure(&ch)?;
                ch
            }
        };
        let name = py::py_str(at(&meta, "name"));
        let seen = |at: Value| -> anyhow::Result<()> {
            let mark = json!({"at": at, "ids": [], "auto": false});
            Ok(sturnus_mail::put(
                &sturnus_mail::seen_file(key, ME_NAME)?,
                &mark,
                None,
            )?)
        };
        let done = (|| -> anyhow::Result<Done> {
            if what == "board_seen" {
                seen(now().into())?;
                return Ok((true, Reply::Data(Obj::new())));
            }
            if what == "board_post" {
                let text = stripped(body, "text");
                if text.is_empty() {
                    return msg(false, tx("先写要说的话", "Write what to say first"));
                }
                let topic = Some(py::text(at(body, "topic"))).filter(|t| !t.is_empty());
                let m = sturnus_mail::post(ME_NAME, key, &text, topic.as_deref(), None)?;
                seen(at(&m, "at").clone())?;
                let to: Vec<String> = at(&m, "to")
                    .as_array()
                    .map(|a| a.iter().map(py::py_str).collect())
                    .unwrap_or_default();
                let (zh, en) = if to.is_empty() {
                    (String::new(), String::new())
                } else {
                    (
                        format!("，叫了 {}", to.join("、")),
                        format!(", calling {}", to.join(", ")),
                    )
                };
                return msg(
                    true,
                    tx(
                        &format!("发到了 {name} 的讨论区{zh}"),
                        &format!("Posted to the channel of {name}{en}"),
                    ),
                );
            }
            if what == "topic_new" {
                let title = stripped(body, "title");
                let invite: Vec<String> = at(body, "invite")
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .filter_map(Value::as_str)
                            .filter(|n| NAME.is_match(n))
                            .map(String::from)
                            .collect()
                    })
                    .unwrap_or_default();
                if title.is_empty() {
                    return msg(false, tx("给讨论起个题目", "Give the discussion a topic"));
                }
                let max = py::int_or(Some(at(body, "max")), sturnus_mail::TOPIC_MAX)?;
                let t = sturnus_mail::topic_new(
                    ME_NAME,
                    key,
                    &title,
                    &stripped(body, "text"),
                    &invite,
                    Some(max),
                )?;
                let (zh, en) = if invite.is_empty() {
                    (String::new(), String::new())
                } else {
                    (
                        format!("，叫了 {}", invite.join("、")),
                        format!(", calling {}", invite.join(", ")),
                    )
                };
                let t_title = py::py_str(at(&t, "title"));
                let said = tx(
                    &format!("在 {name} 发起了讨论「{t_title}」{zh}"),
                    &format!("Started the discussion “{t_title}” in {name}{en}"),
                )
                .to_string();
                return Ok((
                    true,
                    Reply::Data(obj(json!({"msg": said, "topic": at(&t, "id")}))),
                ));
            }
            let t = sturnus_mail::topic_close(ME_NAME, key, &py::text(at(body, "topic")))?;
            let t_title = py::py_str(at(&t, "title"));
            msg(
                true,
                tx(
                    &format!("讨论「{t_title}」结束了"),
                    &format!("The discussion “{t_title}” has ended"),
                ),
            )
        })();
        match done {
            Err(e) if value_error(&e) => msg(false, py::str_of(&e)),
            other => other,
        }
    }

    pub(crate) fn act_jump(&self, b: &Obj) -> anyhow::Result<Done> {
        let Some(s) = self.about(b) else {
            return msg(false, tx("找不到这个会话", "Session not found"));
        };
        let (ok, said) = self
            .terms
            .go_to(loc_of(&s).as_ref(), py::as_int(at(b, "via")));
        msg(ok, said)
    }

    pub(crate) fn act_send(self: &Arc<Self>, b: &Obj) -> anyhow::Result<Done> {
        let to = match self.about(b) {
            Some(s) => py::py_str(at(&s, "name")),
            None => py::text(at(b, "to")),
        };
        let text = stripped(b, "text");
        if to.is_empty() || text.is_empty() {
            return msg(false, tx("缺少收件人或内容", "Missing recipient or text"));
        }
        if has(b, "wake") {
            let (hub, lang) = (self.clone(), sturnus_base::lang::lang_now());
            let (to_, text_) = (to.clone(), text.clone());
            std::thread::spawn(move || {
                sturnus_base::lang::with_lang(Some(lang), || hub.ask(&to_, &text_))
            });
            return msg(
                true,
                tx(
                    &format!("已发给 {to}，并在叫醒它"),
                    &format!("Sent to {to}, and waking it"),
                ),
            );
        }
        let sent = sturnus_mail::send(ME_NAME, &to, &text, None, false)?;
        if sent.is_empty() {
            return msg(false, tx("没有发出", "Nothing sent"));
        }
        let all = sent.join(", ");
        msg(
            true,
            tx(&format!("已发给 {all}"), &format!("Sent to {all}")),
        )
    }

    fn ask(&self, to: &str, text: &str) {
        match sturnus_mail::ask(ME_NAME, to, text) {
            Ok(r) => self.note(
                tx(&format!("问 {to}：{r}"), &format!("Asked {to}: {r}")),
                true,
            ),
            Err(e) => {
                let e = repr_of(&e);
                self.note(
                    tx(
                        &format!("问 {to} 失败：{e}"),
                        &format!("Asking {to} failed: {e}"),
                    ),
                    false,
                );
            }
        }
    }

    pub(crate) fn act_rename(&self, b: &Obj) -> anyhow::Result<Done> {
        let new = stripped(b, "name");
        let Some(s) = self.about(b).filter(|_| NAME.is_match(&new)) else {
            return msg(
                false,
                tx(
                    "名字只能用字母、数字和 _ . -",
                    "A name can use only letters, digits and _ . -",
                ),
            );
        };
        let (ok, said) = self.rename(&s, &new, None)?;
        msg(ok, said)
    }

    /// The name the Codex thread of the row S is still to take, shown in the window opened with MARKER, and since when it
    /// was kept for it: the one it was started under, which the service it runs in does not know. As this deck keeps it
    /// (`pending`), else as the record has it, where the thread goes by the name amail gives one with none and the
    /// session it was opened for has had no conversation yet. (After the third review of brief 68: a deck begun again
    /// before the thread showed up knew of no name, and the session went by another than the one its asker was told.)
    pub(crate) fn name_due(&self, marker: &str, s: &Obj) -> Option<(String, Option<f64>)> {
        if marker.is_empty() {
            return None;
        }
        let kept = |m: &str| self.pending.lock().unwrap().get(m).map(py::py_str);
        let here = kept(marker).filter(|n| !n.is_empty());
        let nameless =
            text_at(s, "name") == sturnus_mail::default_name("codex", text_at(s, "session"));
        if here.is_none() && !nameless {
            return None;
        }
        let begun = self.book.read(|c| {
            sturnus_store::one(
                c,
                "SELECT k.name AS name, s.at AS at, (SELECT COUNT(*) FROM segs WHERE kept = k.id) AS convs \
                 FROM starts s JOIN kept k ON k.id = s.kept WHERE s.mark = ?",
                [marker],
            )
        });
        let begun = begun.ok().flatten();
        let since = begun.as_ref().and_then(|b| py::num(at(b, "at")));
        if let Some(name) = here {
            return Some((name, since));
        }
        let b = begun.filter(|b| py::num0(at(b, "convs")) == 0.0 && has(b, "name"))?;
        let name = text_at(&b, "name").to_string();
        // (kept from here on: the record takes the name the thread shows at its next look)
        self.pending
            .lock()
            .unwrap()
            .insert(marker.into(), name.clone().into());
        Some((name, since))
    }

    /// The session of the row S called NEW. SINCE: from when that name is its own, where the deck kept it for the session
    /// before (`guard::NAME_SINCE`); None: from now.
    pub(crate) fn rename(
        &self,
        s: &Obj,
        new: &str,
        since: Option<f64>,
    ) -> anyhow::Result<(bool, String)> {
        let (kind, name) = (py::py_str(at(s, "kind")), py::py_str(at(s, "name")));
        if kind == "claude" {
            return Ok((
                false,
                tx(
                    &format!("Claude 会话的名字由它自己定：在那个会话里输入 /rename {new}，这里和 amail 会跟着变"),
                    &format!("A Claude session names itself: type /rename {new} in that session, and the name changes here and in amail"),
                )
                .into(),
            ));
        }
        if let Some(held) = sturnus_mail::name_held(new)?.filter(|n| *n != name || n == new) {
            return Ok((
                false,
                tx(
                    &format!("{held} 已经有人用了"),
                    &format!("{held} is already taken"),
                )
                .into(),
            ));
        }
        if kind == "codex" && has(s, "session") {
            let (ok, said) = codex_set_name(&py::py_str(at(s, "session")), new);
            if !ok {
                self.note(
                    tx(
                        &format!("Codex 会话名没改成：{said}"),
                        &format!("Codex session name was not changed: {said}"),
                    ),
                    false,
                );
            }
        }
        let mut argv = self.amail.clone();
        argv.extend(["--as", &name, "rename", new].map(String::from));
        let mut run = Run::new(argv);
        if let Some(since) = since {
            let mut env: sturnus_base::run::Env = std::env::vars().collect();
            env.insert(sturnus_mail::guard::NAME_SINCE.into(), since.to_string());
            run = run.env(env);
        }
        let r = run.go();
        if r.returncode != 0 {
            let said = if r.stderr.is_empty() {
                &r.stdout
            } else {
                &r.stderr
            };
            return Ok((false, py_slice(py::strip(said), 0, 200).to_string()));
        }
        self.titles.lock().unwrap().clear();
        let (zh, en) = if kind == "codex" {
            ("、Codex 会话", " and the Codex session")
        } else {
            ("", "")
        };
        Ok((
            true,
            tx(
                &format!("{name} 改名为 {new}（amail、Zellij 窗格{zh}都已同步）"),
                &format!("{name} renamed to {new} (amail, the Zellij pane{en} are in sync)"),
            )
            .into(),
        ))
    }

    /// (a session another one started: it and the processes under it. Not a thread of Codex's own that another thread
    /// started: that one's process is the shared service, or the window of the thread that started it, and ending it
    /// would end those. Fixed after 0.62.0)
    pub(crate) fn act_stop(&self, b: &Obj) -> anyhow::Result<Done> {
        let s = self
            .about(b)
            .filter(|s| has(s, "parent_id") && has(s, "pid") && !over(s));
        let Some((s, pid)) = s.and_then(|s| pid_at(&s, "pid").map(|p| (s, p))) else {
            return msg(
                false,
                tx(
                    "只能停止由别的会话启动、还在跑的子 agent",
                    "Only a running sub-agent started by another session can be stopped",
                ),
            );
        };
        let a = &self.terms.a;
        let (comm, _, born) = a.proc(pid).unwrap_or_default();
        // (what it last said it said while its process ran. One of that number that began later, or is another program,
        // is not its own)
        let kind = text_at(&s, "kind");
        let other = matches!(kind, "claude" | "codex") && comm != kind;
        if born == 0.0 || other || born > py::num0(at(&s, "at")) + 2.0 {
            return msg(
                false,
                tx("它的进程已经结束了", "Its process has ended already"),
            );
        }
        if has(&s, "sub") || shared_service(&**a, pid, &comm) {
            return msg(
                false,
                tx(
                    "它没有单独的进程可以结束：它在 Codex 共用的后台服务里跑。去启动它的那条会话里让它停",
                    "It has no process of its own to end: it runs in Codex's shared service. Have the session that started it stop it",
                ),
            );
        }
        if paths::dry() {
            return msg(
                false,
                tx(
                    "（试用）这里不会真的结束进程",
                    "(trial) no process is really ended here",
                ),
            );
        }
        end_all(&**a, &crate::kept::sigterm, &[(pid, born)], &|_| true);
        let (name, parent) = (py::py_str(at(&s, "name")), py::py_str(at(&s, "parent")));
        msg(
            true,
            tx(
                &format!("停止了 {name}（{parent} 启动的）"),
                &format!("Stopped {name} (started by {parent})"),
            ),
        )
    }

    /// (the person lets go of a push lock whose holder is gone; those it turned away are told)
    pub(crate) fn act_unlock(&self, b: &Obj) -> anyhow::Result<Done> {
        let key = py::text(at(b, "key"));
        let gone = || msg(false, tx("这把锁已经不在了", "This lock is already gone"));
        let f = sturnus_mail::path(&["locks", &format!("{key}.json")])?;
        if !LOCK_KEY.is_match(&key) || !f.exists() {
            return gone();
        }
        let l = sturnus_mail::get_obj(&f).unwrap_or_default();
        let holder = py::py_str(at(&l, "holder"));
        if has(b, "holder") && !py::eq(at(&l, "holder"), at(b, "holder")) {
            // (a phone's view a collect old: someone else holds it now)
            return msg(
                false,
                tx(
                    &format!("这把锁现在是 {holder} 的了：不释放"),
                    &format!("{holder} holds this lock now: not released"),
                ),
            );
        }
        std::fs::remove_file(&f)?;
        let (repo, branch) = (
            py::basename(&py::text(at(&l, "repo"))),
            py::py_str(at(&l, "branch")),
        );
        msg(
            true,
            tx(
                &format!("释放了 {holder} 在 {repo} 上的 {branch} 推送锁"),
                &format!("Released the push lock of {holder} on {branch} in {repo}"),
            ),
        )
    }

    pub(crate) fn act_titles(&self, b: &Obj) -> anyhow::Result<Done> {
        let on = has(b, "on");
        self.cfg.switch(obj(json!({"pane_titles": on})), on)?;
        msg(
            true,
            tx(
                &format!("窗格标题：{}", if on { "开" } else { "关" }),
                &format!("Pane titles: {}", if on { "on" } else { "off" }),
            ),
        )
    }
}

/// Name a Codex thread through the shared app-server daemon (WebSocket on its control socket).
pub fn codex_set_name(thread: &str, name: &str) -> (bool, String) {
    match set_name(thread, name) {
        Ok(r) => (
            !r.contains_key("error"),
            if has(&r, "error") {
                py::py_str(at(&r, "error"))
            } else {
                "ok".into()
            },
        ),
        Err(e) => (false, repr_of(&e)),
    }
}

fn set_name(thread: &str, name: &str) -> anyhow::Result<Obj> {
    use base64::Engine;
    let path = py::expanduser("~/.codex/app-server-control/app-server-control.sock");
    let mut s = std::os::unix::net::UnixStream::connect(path)?;
    s.set_read_timeout(Some(Duration::from_secs(10)))?;
    s.set_write_timeout(Some(Duration::from_secs(10)))?;
    let mut key = [0u8; 16];
    getrandom::fill(&mut key)?;
    let key = base64::engine::general_purpose::STANDARD.encode(key);
    s.write_all(
        format!(
            "GET / HTTP/1.1\r\nHost: localhost\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n\r\n"
        )
        .as_bytes(),
    )?;
    let mut buf: Vec<u8> = Vec::new();
    let head_end = loop {
        if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break i + 4;
        }
        let mut more = [0u8; 4096];
        let n = s.read(&mut more)?;
        if n == 0 {
            anyhow::bail!("the service closed the connection");
        }
        buf.extend_from_slice(&more[..n]);
    };
    let mut rest = buf.split_off(head_end);

    fn send(s: &mut std::os::unix::net::UnixStream, v: &Value) -> anyhow::Result<()> {
        let d = py::dumps(v, true).into_bytes();
        let mut mask = [0u8; 4];
        getrandom::fill(&mut mask)?;
        let n = d.len();
        let mut frame = vec![0x81];
        if n < 126 {
            frame.push(0x80 | n as u8);
        } else {
            frame.push(0xFE);
            frame.extend(u16::try_from(n)?.to_be_bytes());
        }
        frame.extend(mask);
        frame.extend(d.iter().enumerate().map(|(i, b)| b ^ mask[i % 4]));
        Ok(s.write_all(&frame)?)
    }

    fn take(
        s: &mut std::os::unix::net::UnixStream,
        rest: &mut Vec<u8>,
        n: usize,
    ) -> anyhow::Result<Vec<u8>> {
        while rest.len() < n {
            let mut more = vec![0u8; 65536];
            let got = s.read(&mut more)?;
            if got == 0 {
                anyhow::bail!("the service closed the connection");
            }
            rest.extend_from_slice(&more[..got]);
        }
        let tail = rest.split_off(n);
        Ok(std::mem::replace(rest, tail))
    }

    fn recv(s: &mut std::os::unix::net::UnixStream, rest: &mut Vec<u8>) -> anyhow::Result<Value> {
        let mut said = Vec::new();
        loop {
            let head = take(s, rest, 2)?;
            let (b0, b1) = (head[0], head[1]);
            let mut n = usize::from(b1 & 0x7f);
            if n == 126 {
                let l = take(s, rest, 2)?;
                n = usize::from(u16::from_be_bytes([l[0], l[1]]));
            } else if n == 127 {
                let l = take(s, rest, 8)?;
                n = usize::try_from(u64::from_be_bytes(l.try_into().expect("eight bytes")))?;
            }
            let d = take(s, rest, n)?;
            match b0 & 0x0f {
                8 => return Err(py::raise("ConnectionError", "closed")),
                9 | 10 => continue,
                _ => {}
            }
            said.extend(d);
            if b0 & 0x80 != 0 {
                return py::loads_bytes(&said);
            }
        }
    }

    fn call(
        s: &mut std::os::unix::net::UnixStream,
        rest: &mut Vec<u8>,
        i: i64,
        method: &str,
        params: Value,
    ) -> anyhow::Result<Obj> {
        send(
            s,
            &json!({"jsonrpc": "2.0", "id": i, "method": method, "params": params}),
        )?;
        loop {
            if let Value::Object(m) = recv(s, rest)?
                && !m.is_empty()
                && py::eq(at(&m, "id"), &json!(i))
            {
                return Ok(m);
            }
        }
    }
    call(
        &mut s,
        &mut rest,
        1,
        "initialize",
        json!({"clientInfo": {"name": "sturnus", "version": crate::VERSION}}),
    )?;
    send(&mut s, &json!({"jsonrpc": "2.0", "method": "initialized"}))?;
    call(
        &mut s,
        &mut rest,
        2,
        "thread/name/set",
        json!({"threadId": thread, "name": name}),
    )
}
