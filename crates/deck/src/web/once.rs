//! What is posted is done once, though the line was cut.
//!
//! A page cannot tell a request that never came from one whose answer was lost: told "not sent", the person sends the
//! same words again, and they are said twice. So the page gives what it posts an id (`X-Once`), and when it had no
//! answer it sends the same again under the same id (`X-Again: 1`). Here an id is known for ten minutes from its
//! answer: what is at work is waited for, what was done gets its answer again, and what never came is done now.
//!
//! Unless the page did something after it (`X-Again: look`): an old title saved late would stand over the new one. What
//! never came is then left undone for good, and the page is told so.
//!
//! An id begins with the run of the service it was made for (the page has it from the state, `X-Run`). What an earlier
//! run did is not known to this one: something sent again from then is not done, and the page is told that nobody
//! knows.

use std::collections::{HashMap, VecDeque};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::{Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use serde_json::json;
use sturnus_base::tx;

use super::answer::Answer;
use super::req::Req;

/// How long an id is known, from its answer on. (The page stops asking after a minute at most.)
const KNOWN: Duration = Duration::from_secs(600);
/// How long the second of two waits for the first to be done.
const WAIT: Duration = Duration::from_secs(100);
/// How much of answers is kept, all together: beyond it the oldest are known as done, without their answer.
const ROOM: usize = 8 << 20;

enum Slot {
    /// Being done now.
    At,
    Done(Answer),
    /// Done, or broken off in the middle: what it answered is not here.
    Unsaid,
    /// It never came, and is not to be done any more.
    Left,
}

/// What is known of an id: what was asked under it (its query and body, as a number), and what became of it.
struct Known {
    asked: u64,
    slot: Slot,
}

#[derive(Default)]
struct Kept {
    by: HashMap<String, Known>,
    /// The ids that are no longer at work, by when that ended.
    order: VecDeque<(Instant, String)>,
    size: usize,
}

pub struct Once {
    run: String,
    kept: Mutex<Kept>,
    done: Condvar,
}

impl Default for Once {
    fn default() -> Once {
        Once {
            run: crate::access::token_urlsafe(9),
            kept: Mutex::default(),
            done: Condvar::new(),
        }
    }
}

/// What is at work under an id: marked as broken off when it ends with no answer (a panic).
struct Working<'a> {
    once: &'a Once,
    key: &'a str,
}

impl Drop for Working<'_> {
    fn drop(&mut self) {
        let mut k = self.once.lock();
        if k.by
            .get(self.key)
            .is_some_and(|x| matches!(x.slot, Slot::At))
        {
            k.end(self.key, Slot::Unsaid);
        }
        drop(k);
        self.once.done.notify_all();
    }
}

impl Once {
    /// The name of this run of the service.
    pub fn run(&self) -> &str {
        &self.run
    }

    fn lock(&self) -> MutexGuard<'_, Kept> {
        self.kept.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// WORK done under the id SAID by OF (who asks, and for what), unless it was: then the answer it had. AGAIN is what
    /// the page says of one it sends another time (`X-Again`).
    pub fn by_id(
        &self,
        req: &Req,
        of: &str,
        said: &str,
        again: Option<&str>,
        work: impl FnOnce() -> Answer,
    ) -> Answer {
        let key = format!("{of} {said}");
        let mut h = DefaultHasher::new();
        (&req.path, &req.body).hash(&mut h);
        let asked = h.finish();
        let mine = said.strip_prefix(&self.run).is_some_and(|r| {
            r.starts_with('.')
                && (17..=65).contains(&r.len())
                && r[1..].bytes().all(|b| b.is_ascii_alphanumeric())
        });
        {
            let mut k = self.lock();
            k.forget_old();
            let until = Instant::now() + WAIT;
            loop {
                match k.by.get(&key) {
                    // (of an earlier run, sent again: whether it was done then, nobody here knows)
                    None if again.is_some() && !mine => return unsure(req),
                    // (nor is it done when it does arrive after all, from wherever it was held up)
                    None if again == Some("look") => {
                        let slot = Slot::At;
                        k.by.insert(key.clone(), Known { asked, slot });
                        k.end(&key, Slot::Left);
                        return left(req);
                    }
                    None => break,
                    // (something else under the id of another: neither done nor answered with the other's answer)
                    Some(x) if x.asked != asked => return left(req),
                    Some(Known {
                        slot: Slot::Done(a),
                        ..
                    }) => return a.clone(),
                    Some(Known {
                        slot: Slot::Unsaid, ..
                    }) => return unsure(req),
                    Some(Known {
                        slot: Slot::Left, ..
                    }) => return left(req),
                    Some(Known { slot: Slot::At, .. }) => {
                        let left = until.saturating_duration_since(Instant::now());
                        if left.is_zero() {
                            return unsure(req);
                        }
                        k = self
                            .done
                            .wait_timeout(k, left)
                            .unwrap_or_else(|e| e.into_inner())
                            .0;
                    }
                }
            }
            let slot = Slot::At;
            k.by.insert(key.clone(), Known { asked, slot });
        }
        let working = Working {
            once: self,
            key: &key,
        };
        let answer = work();
        self.lock().keep(&key, &answer);
        drop(working);
        answer
    }
}

impl Kept {
    fn forget_old(&mut self) {
        while self.order.front().is_some_and(|(t, _)| t.elapsed() > KNOWN) {
            let Some((_, key)) = self.order.pop_front() else {
                return;
            };
            if let Some(Known {
                slot: Slot::Done(a),
                ..
            }) = self.by.remove(&key)
            {
                self.size -= a.body.len();
            }
        }
    }

    /// What was at work under KEY is over: SLOT is what became of it, known for ten minutes from now.
    fn end(&mut self, key: &str, slot: Slot) {
        if let Some(x) = self.by.get_mut(key) {
            x.slot = slot;
            self.order.push_back((Instant::now(), key.to_string()));
        }
    }

    fn keep(&mut self, key: &str, answer: &Answer) {
        // (an answer larger than all the room is done and unsaid; a connection handed over has none)
        if answer.takeover.is_some() || answer.body.len() > ROOM {
            self.end(key, Slot::Unsaid);
            return;
        }
        self.size += answer.body.len();
        for (_, old) in &self.order {
            if self.size <= ROOM {
                break;
            }
            if let Some(Known {
                slot: slot @ Slot::Done(_),
                ..
            }) = self.by.get_mut(old)
                && let Slot::Done(a) = std::mem::replace(slot, Slot::Unsaid)
            {
                self.size -= a.body.len();
            }
        }
        self.end(key, Slot::Done(answer.clone()));
    }
}

/// It never got here, and is not done any more: the page gives the words back.
fn left(req: &Req) -> Answer {
    let msg = tx(
        "刚才断线了，这一下没有送到。之后你又做了别的，所以没有补做：要的话再来一次",
        "The line was cut and this did not get there. You did something else since, so it was not done late: do it again if you still want it",
    );
    Answer::json(req, &json!({"ok": false, "left": true, "msg": msg}), 200)
}

/// Nobody can say whether it was done: the page gives the words back, and the person looks first.
fn unsure(req: &Req) -> Answer {
    let msg = tx(
        "刚才断线了，不确定上一次有没有送到：先看一下结果，再决定要不要重发",
        "The line was cut and it is not known whether this got there: have a look before you send it again",
    );
    Answer::json(req, &json!({"ok": false, "unsure": true, "msg": msg}), 200)
}
