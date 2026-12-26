//! A session stopped: its agent's process told to end, with what that one started, however far the session has come (at
//! work, at its setup command, its terminal only being opened). A start is told by its mark (`STURNUS_NEW`), never by
//! the session alone, which may have been started again since; a process by its number and when it began, which its
//! number alone, soon another's, does not tell. (`stop` 6378; the rest new after 0.62.0.)

use std::time::{Duration, Instant};

use serde_json::json;
use sturnus_base::{paths, py, tx};

use super::Keep;
use super::launch::own_pid;
use super::setup::is_wrapper;
use super::view::obj;
use crate::api::Obj;
use crate::sessions::world::{One, begun, end_all, there};
use crate::sessions::{at, has, text_at};

/// How many seconds a terminal that is only being opened is waited for, to be ended; and an agent told to end, before
/// another goes on with its conversation.
const COMES_IN: f64 = 2.0;
const GOES_IN: f64 = 5.0;

/// What came of telling a session's process to end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Ended {
    /// It was not told: it is not the deck's to end.
    Not,
    /// It had ended already, by itself or by the person.
    Gone,
    Told,
}

/// Whether DONE says so within SECS seconds: asked at once, and then five times a second.
fn within(secs: f64, mut done: impl FnMut() -> bool) -> bool {
    let until = Instant::now() + Duration::from_secs_f64(secs);
    loop {
        if done() {
            return true;
        }
        if Instant::now() >= until {
            return false;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

impl Keep {
    /// The session KID, which runs as S as far as the deck's last look saw, stopped for WHY, whatever of it runs. One
    /// whose setup command runs has no agent yet: that command is ended, and no agent starts after it; its card
    /// (`starting`) stood for that. An agent that runs is stopped as any other, whatever was found of a setup. One whose
    /// start no look has seen yet is waited for a moment and ended as it comes up; one that is being changed to another
    /// model is not started again. Whether anything was ended.
    pub fn stop_kept(&self, kid: &str, s: Option<&Obj>, why: &str) -> anyhow::Result<bool> {
        self.called_off(kid)?;
        // (nothing starts it meanwhile, and a start that is just being made is seen once it is made)
        let mut held = None;
        within(COMES_IN, || {
            held = self.launching.reserve(kid);
            held.is_some()
        });
        if held.is_none() {
            return Ok(false);
        }
        let setup = self.stop_setup(kid, why)?;
        let agent = match s.filter(|s| setup.is_none() || !has(s, "starting")) {
            Some(s) => self.stop(s, Some(kid), why)?,
            None => false,
        };
        if setup.is_some() || agent {
            return Ok(setup == Some(true) || agent);
        }
        self.stop_begun(kid, why)
    }

    /// The start of the session KID whose process no look of the deck has seen yet ended as soon as it is there: its
    /// terminal is only being opened. Whether it was.
    fn stop_begun(&self, kid: &str, why: &str) -> anyhow::Result<bool> {
        if paths::dry() {
            return Ok(false);
        }
        let mut out = Ok(false);
        within(COMES_IN, || {
            let awaited = self.sessions.launched_of(kid);
            for (mark, l) in &awaited {
                let kind = text_at(l, "kind");
                let Some((pid, _)) = begun(&self.terms, mark, kind) else {
                    continue;
                };
                out = if is_wrapper(&*self.terms.a, pid) {
                    self.stop_setup(kid, why).map(|x| x == Some(true))
                } else {
                    let born = self.terms.a.proc(pid).map_or(0.0, |p| p.2);
                    let card = json!({"id": format!("new:{mark}"), "name": at(l, "name"), "kind": kind, "kept": kid,
                                      "starting": true, "unknown": true, "pid": pid, "pid_at": born});
                    self.stop(&obj(card), Some(kid), why)
                };
                if !matches!(out, Ok(false)) {
                    return true;
                }
            }
            awaited.is_empty()
        });
        out
    }

    /// Whether the session KID is only being started: something of it is there soon, and nothing of it could be ended.
    pub(super) fn coming_up(&self, kid: &str) -> bool {
        self.launching.contains(kid) || self.sessions.launched_kept(kid)
    }

    /// A session's agent ended, with what it started: its window's process (a Codex thread with no window of its own,
    /// the desktop app's, has none to end). Its terminal is marked over at once, for the reason given. A deck to try
    /// things on ends nothing: the sessions it shows may not be its own (one given a copy of the real mailbox lists
    /// the real sessions, and what rests long enough is stopped with nobody asking).
    pub fn stop(&self, s: &Obj, kid: Option<&str>, why: &str) -> anyhow::Result<bool> {
        if self.end(s) == Ended::Not {
            return Ok(false);
        }
        if let Some(kid) = kid.filter(|k| !k.is_empty()) {
            let proc = own_pid(s).map(|p| (p, py::num0(at(s, "pid_at"))));
            self.book.close_of(kid, why, None, proc)?;
        }
        let id = text_at(s, "id");
        if has(s, "starting") {
            self.sessions
                .launched_over(id.strip_prefix("new:").unwrap_or(id));
        } else if has(s, "window_pid") {
            self.sessions.window_ended(id);
        }
        Ok(true)
    }

    /// The process of `stop` and what it started told to end; what the record says of the session is left as it is.
    pub(super) fn end(&self, s: &Obj) -> Ended {
        let Some(pid) = own_pid(s) else {
            return Ended::Not;
        };
        if paths::dry() {
            let name = py::py_str(at(s, "name"));
            self.sessions.note(
                tx(
                    &format!("（试用，没有真的结束）{name}"),
                    &format!("(trial, nothing was really ended) {name}"),
                ),
                true,
            );
            return Ended::Not;
        }
        let a = &self.terms.a;
        let born = a.proc(pid).map_or(0.0, |p| p.2);
        if born == 0.0 {
            return Ended::Gone;
        }
        if has(s, "pid_at") && !there(&**a, (pid, py::num0(at(s, "pid_at")))) {
            return Ended::Not; // (that number is another process's by now: not this session's to end)
        }
        let told = end_all(&**a, &*self.kill, &[(pid, born)], &|_| true);
        if told.is_empty() {
            return Ended::Not;
        }
        self.goes(text_at(s, "kept"), &told);
        Ended::Told
    }

    /// The processes TOLD of the session KID were told to end just now.
    pub(super) fn goes(&self, kid: &str, told: &[One]) {
        let mut ending = self.ending.lock().unwrap_or_else(|e| e.into_inner());
        for all in ending.values_mut() {
            all.retain(|p| there(&*self.terms.a, *p));
        }
        ending.retain(|_, all| !all.is_empty());
        ending.entry(kid.into()).or_default().extend(told);
    }

    /// Whether S is the session KID as the deck's last look saw it before its process was told to end.
    pub(super) fn ends(&self, kid: &str, s: &Obj) -> bool {
        let ending = self.ending.lock().unwrap_or_else(|e| e.into_inner());
        let born = py::num0(at(s, "pid_at"));
        let its = |p: &One| own_pid(s) == Some(p.0) && (born == 0.0 || (born - p.1).abs() <= 2.0);
        ending.get(kid).is_some_and(|all| all.iter().any(its))
    }

    /// Whether what was told to end of the session KID has gone, waited for a while: two agents on one conversation
    /// would both write it.
    pub(super) fn has_gone(&self, kid: &str) -> bool {
        let ending = || self.ending.lock().unwrap_or_else(|e| e.into_inner());
        let told = ending().get(kid).cloned().unwrap_or_default();
        let gone = within(GOES_IN, || !told.iter().any(|p| there(&*self.terms.a, *p)));
        if gone && let Some(all) = ending().get_mut(kid) {
            all.retain(|p| !told.contains(p));
        }
        gone
    }
}
