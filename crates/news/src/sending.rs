//! A newsletter's sending (§9 of the brief, with its amendments): where its issues go (one email service and one SMS
//! service at most, up to five recipients each, `letter::Sending`), when (not at all, to begin with; as soon as an
//! issue is made by the clock; or only by 「发送这一期」), whether the link back goes in; the sending itself, what became of
//! it, the bounds and the clock. Every action of it is the person's, in a browser signed in (`routes::SIGNED_ONLY`).
//!
//! - **One request a recipient**, the message made once for the issue (`message`), filled for each (`send::request`).
//! - **One more try, and only where it cannot send the same message twice**: 20 seconds after a failure, when no
//!   connection was made at all (the name did not resolve, the connection was refused), when the service answered 429
//!   or 503 (it took nothing), or, for a service whose file gives each message an id made once (`{{once}}`, the same
//!   on the second try: the service drops a second copy), also after no answer in time, a connection broken, or any
//!   5xx. Never after another 4xx, a redirect, or a 2xx the file does not take as taken (`judged`). Where the
//!   first try may have been taken and the second fails another way, the message stays one that may have been taken
//!   (`try_one`).
//! - **By the clock once** (`send_pass`): an issue made by the clock after the sending was last set, within
//!   `CLOCK_WINDOW`, and not sent by hand meanwhile, is sent on the clock's next pass, once whatever became of it, also
//!   across a restart: the sending is
//!   kept (`nw_sent`) before anything goes out, and what a deck that ended left being sent is kept as maybe handed
//!   over (some of it may have gone), never sent again (`note_interrupted_sendings`). 「发送这一期」 by hand is always there besides, within the hour's bound.
//! - **`AN_HOUR` sendings an hour** a newsletter: each kind of an issue or of a test handed to its service is one.
//! - **What became of each** is kept: when, the service, to whom, taken or why not, every secret taken out (`hidden`).
//!   That a service took a message says nothing of its arriving: the page says it was handed to the service.
//! - **A message that may have been taken is never said to be not handed over** (`Not::maybe`): a connection was made
//!   and no answer came, or it broke, or the service answered a 5xx, a 2xx its file does not take as taken, or a 3xx
//!   other than 307 and 308 (which ask for the same request elsewhere). After two tries, if either may have been
//!   taken: the reason then names both in a few words and never says of the message that nothing was handed over. The
//!   recipient's result, the sending (`maybe` where none is known taken and some may be) and the page say so, since
//!   「没交给」 is what a person sends again on, and that would be a second copy.
//! - In a deck run to try things on (`STURNUS_DRY`) nothing is sent and nothing is kept as sent; the answer says so.

use std::time::Duration;

use serde_json::{Value, json};

use super::files::{self, Fault};
use super::letter::{self, Letter, Sending, Way};
use super::message;
use super::send::{self, Message, Ready};
use super::store::{self, Issue, Sent};
use super::{News, Why, why};

/// Sendings a newsletter an hour, at most.
pub const AN_HOUR: i64 = 4;
/// Seconds before the one more try.
pub const AGAIN_AFTER: Duration = Duration::from_secs(20);
/// How long after it was made an issue by the clock is still sent by the clock.
pub const CLOCK_WINDOW: f64 = 12.0 * 3600.0;

/// What a deck run to try things on says of a sending.
pub const DRY: (&str, &str) = (
    "这是试用的 Sturnus（STURNUS_DRY）：什么都不发出去，也不记成发过",
    "This is a Sturnus to try things on (STURNUS_DRY): nothing is sent, and nothing is kept as sent",
);
/// Why a sending the deck ended in the middle of is not known.
pub const INTERRUPTED: (&str, &str) = (
    "发到一半 Sturnus 停了：有的可能已经交出去了，不会再发",
    "Sturnus stopped in the middle of sending: some may have been handed over; it is not sent again",
);

/// One kind of a sending made ready: the kind, its service ready (or why not), its recipients, and the message
/// before it is filled for each.
#[derive(Clone, Debug)]
pub struct Part {
    pub kind: String,
    pub ready: Result<Ready, Why>,
    pub to: Vec<String>,
    pub message: Message,
}

/// What became of one message to one recipient: taken, the status the service answered (0 none), how many tries,
/// why not, and (not taken) whether the service may have taken it all the same.
#[derive(Clone, Debug, PartialEq)]
pub struct Outcome {
    pub ok: bool,
    pub status: u16,
    pub tries: u8,
    pub why: Option<Why>,
    pub maybe: bool,
}

/// Why a message was not taken, as `judged` reads an answer: the reason, whether one more try cannot send the same
/// message twice, the status answered (0 none), and whether the service may have taken the message all the same.
/// SHORT is what happened in a few words, without the service's name and without what it means for the message (no
/// "nothing was handed over", no "not handed to"): what `try_one` says of a try when the other try decides that.
#[derive(Clone, Debug, PartialEq)]
pub struct Not {
    pub why: Why,
    pub again: bool,
    pub status: u16,
    pub maybe: bool,
    pub short: Why,
}

/// What is added to a reason when the service may have taken the message.
const MAYBE: (&str, &str) = (
    "它可能已经收下了；不会再发",
    "it may have taken the message; it is not sent again",
);

fn lock<T>(m: &std::sync::Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// What the answer GOT of the service S means: taken (its status), or why not (`Not`; ONCE: the file gives each
/// message an id made once, so one more try cannot send it twice). An answer whose body did not come through whole is
/// read by its status. What the service said is quoted with the secrets HIDE taken out.
pub fn judged(
    s: &send::Service,
    got: &send::Posted,
    once: bool,
    hide: &[(String, &'static str)],
) -> Result<u16, Not> {
    let name = &s.name;
    let (status, body): (u16, &[u8]) = match got {
        Ok((status, body)) => (*status, body.as_slice()),
        Err(f) if f.status != 0 => (f.status, &[]),
        Err(f) => {
            let (w, again, maybe) = match f.fault {
                Fault::Unreached => (
                    why(
                        format!("{name}：{}，什么都没交出去", f.why_zh),
                        format!("{name}: {}; nothing was handed over", f.why),
                    ),
                    true,
                    false,
                ),
                Fault::Late | Fault::Cut => (
                    why(
                        format!("{name}：{}。{}", f.why_zh, MAYBE.0),
                        format!("{name}: {}; {}", f.why, MAYBE.1),
                    ),
                    once,
                    true,
                ),
                Fault::Other => (
                    why(
                        format!("没交给 {name}：{}", f.why_zh),
                        format!("Not handed to {name}: {}", f.why),
                    ),
                    false,
                    false,
                ),
            };
            return Err(Not {
                why: w,
                again,
                status: 0,
                maybe,
                short: (f.why_zh.clone(), f.why.clone()),
            });
        }
    };
    let taken = if s.ok.is_empty() {
        (200..=299).contains(&status)
    } else {
        s.ok.contains(&status)
    };
    if taken {
        return Ok(status);
    }
    let pairs: Vec<(&str, &str)> = hide.iter().map(|(v, c)| (v.as_str(), *c)).collect();
    let line = files::body_line(body, &pairs);
    let with = |zh: String, en: String| -> Why {
        if line.is_empty() {
            (zh, en)
        } else {
            (format!("{zh}：{line}"), format!("{en}: {line}"))
        }
    };
    let (w, again, maybe) = match status {
        200..=299 => (
            with(
                format!(
                    "{name} 回答 {status}，不是它的文件说的「收下了」（{}）",
                    MAYBE.0
                ),
                format!(
                    "{name} answered {status}, which its file does not take as taken ({})",
                    MAYBE.1
                ),
            ),
            false,
            true,
        ),
        // (307 and 308 say "ask the same again elsewhere": the request was not carried out. Any other 3xx may be
        // the answer to a request that was: 303 is, and 301 and 302 are used so after a form is taken)
        307 | 308 => (
            why(
                format!("{name} 回答 {status}，要转到别处：不跟过去（转过去可能把密钥带走）"),
                format!(
                    "{name} answered {status}, sending elsewhere: not followed (it could carry the key away)"
                ),
            ),
            false,
            false,
        ),
        301..=303 => (
            why(
                format!(
                    "{name} 回答 {status}，要转到别处：不跟过去（转过去可能把密钥带走）。{}",
                    MAYBE.0
                ),
                format!(
                    "{name} answered {status}, sending elsewhere: not followed (it could carry the key away); {}",
                    MAYBE.1
                ),
            ),
            false,
            true,
        ),
        300..=399 => (
            with(
                format!("{name} 回答 {status}（{}）", MAYBE.0),
                format!("{name} answered {status} ({})", MAYBE.1),
            ),
            false,
            true,
        ),
        401 | 403 => (
            with(
                format!("{name} 拒绝了（{status}），看看密钥和账号对不对"),
                format!("{name} refused ({status}): are the key and the account right?"),
            ),
            false,
            false,
        ),
        429 => (
            with(
                format!("{name} 说发得太多（429），暂时不收"),
                format!("{name} says too many for now (429)"),
            ),
            true,
            false,
        ),
        503 => (
            with(
                format!("{name} 暂时不能用（503）"),
                format!("{name} is not available for now (503)"),
            ),
            true,
            false,
        ),
        500..=599 => (
            with(
                format!("{name} 回答 {status}（{}）", MAYBE.0),
                format!("{name} answered {status} ({})", MAYBE.1),
            ),
            once,
            true,
        ),
        _ => (
            with(
                format!("{name} 回答 {status}"),
                format!("{name} answered {status}"),
            ),
            false,
            false,
        ),
    };
    Err(Not {
        why: w,
        again,
        status,
        maybe,
        short: (format!("回答 {status}"), format!("answered {status}")),
    })
}

/// What a sending came to, from what became of each of its messages: `sent` (all taken), `partly` (some), `maybe`
/// (none known taken, and some may have been), `failed` (none); and what is said of it, the reason of a message that
/// may have been taken before that of one that was not.
pub fn summed(all: &[Outcome]) -> (&'static str, Option<Why>) {
    let n = all.len();
    let taken = all.iter().filter(|o| o.ok).count();
    let maybe = all.iter().filter(|o| !o.ok && o.maybe).count();
    if taken == n {
        return ("sent", None);
    }
    let first = all
        .iter()
        .filter(|o| !o.ok && o.maybe == (maybe > 0))
        .find_map(|o| o.why.clone())
        .unwrap_or_default();
    let state = if taken > 0 {
        "partly"
    } else if maybe > 0 {
        "maybe"
    } else {
        "failed"
    };
    let w = match (taken, maybe) {
        (0, 0) => first,
        (0, _) if n == 1 => first,
        (_, 0) => why(
            format!("{n} 个里交出去 {taken} 个；没交出去的：{}", first.0),
            format!("{taken} of {n} handed over; of the rest: {}", first.1),
        ),
        (0, _) => why(
            format!("{n} 个里有 {maybe} 个可能已经交出去：{}", first.0),
            format!("{maybe} of {n} may have been handed over: {}", first.1),
        ),
        (_, _) => why(
            format!(
                "{n} 个里交出去 {taken} 个，另有 {maybe} 个可能已经交出去：{}",
                first.0
            ),
            format!(
                "{taken} of {n} handed over, and {maybe} more may have been: {}",
                first.1
            ),
        ),
    };
    (state, Some(w))
}

/// The secrets of a ready service as a reason hides them: the key, the account, and the two as HTTP Basic sends them.
fn secrets(r: &Ready) -> Vec<(String, &'static str)> {
    let mut out: Vec<(String, &'static str)> = vec![];
    if let Some(k) = &r.key {
        out.push((k.clone(), "[the key]"));
    }
    if let Some(a) = &r.account {
        out.push((a.clone(), "[the account]"));
    }
    if r.service.auth.is_some() {
        let probe = send::request(
            &r.service,
            &Message::default(),
            r.key.as_deref(),
            r.account.as_deref(),
        );
        for (k, v) in &probe.headers {
            if k.eq_ignore_ascii_case("authorization")
                && let Some(b) = v.strip_prefix("Basic ")
            {
                out.push((b.to_string(), "[the key]"));
            }
        }
    }
    out
}

/// TEXT with the secrets S taken out (`files::hidden`).
fn hidden(text: &str, s: &[(String, &'static str)]) -> String {
    let pairs: Vec<(&str, &str)> = s.iter().map(|(v, c)| (v.as_str(), *c)).collect();
    files::hidden(text, &pairs)
}

impl News {
    /// Whether a sending of the newsletter LETTER is under way.
    pub fn sending_now(&self, letter: &str) -> bool {
        lock(&self.live).sending.contains(letter)
    }

    /// What the plugin does as it begins: sendings a deck that ended left under way are said as they are (some of
    /// it may have been handed over: `maybe`) and never sent again. Not in a deck run to try things on. How many.
    pub fn note_interrupted_sendings(&self) -> anyhow::Result<usize> {
        if self.dry {
            return Ok(0);
        }
        store::sent_interrupted(&self.book, &why(INTERRUPTED.0, INTERRUPTED.1), self.now())
    }

    /// Where the newsletter LETTER's issues are sent, set from what the page sent (BODY: `email` and `sms`, each
    /// `{service, to}` with the recipients a list or lines; `when`; `link`), all of it judged before anything is kept.
    /// Why not.
    pub fn send_set(
        &self,
        letter: &str,
        body: &serde_json::Map<String, Value>,
    ) -> anyhow::Result<Result<Sending, Why>> {
        let Some(mut l) = self.letter(letter)? else {
            return Ok(Err(why("没有这份资讯", "No such newsletter")));
        };
        let when = body.get("when").and_then(Value::as_str).unwrap_or("off");
        if !["off", "clock", "hand"].contains(&when) {
            return Ok(Err(why(
                "什么时候发：不发、定时生成后就发，或只在点「发送这一期」时",
                "When to send: not at all, as soon as an issue is made by the clock, or only by “Send this issue”",
            )));
        }
        let mut ways = vec![];
        for kind in ["email", "sms"] {
            match self.way_judged(kind, body.get(kind)) {
                Ok(w) => ways.push(w),
                Err(w) => return Ok(Err(w)),
            }
        }
        let sms = ways.pop().unwrap_or_default();
        let email = ways.pop().unwrap_or_default();
        l.send = Sending {
            email,
            sms,
            when: when.to_string(),
            link: body.get("link") == Some(&Value::Bool(true)),
            at: self.now(),
        };
        // (only the sending is changed, over the newsletter as it is kept now: what another action kept meanwhile
        // stays)
        let send = l.send.clone();
        if !store::letter_change(&self.book, &l.id, |kept| kept.send = send)? {
            return Ok(Err(why("没有这份资讯", "No such newsletter")));
        }
        Ok(Ok(l.send))
    }

    /// One kind of a sending as the page sent it (V: `{service, to}`): the service there and of that kind, each
    /// recipient one of that kind, `RECIPIENTS_MOST` at most. Why not.
    fn way_judged(&self, kind: &str, v: Option<&Value>) -> Result<Way, Why> {
        let (zh_kind, en_kind) = if kind == "sms" {
            ("短信", "SMS")
        } else {
            ("邮件", "email")
        };
        let o = v.and_then(Value::as_object);
        let service = o
            .and_then(|o| o.get("service"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        if !service.is_empty() && send::one(&self.send_own, &service).is_none_or(|s| s.kind != kind)
        {
            return Err(why(
                format!("没有发{zh_kind}的发送服务 {service}"),
                format!("There is no {en_kind} send service {service}"),
            ));
        }
        let raw: Vec<String> = match o.and_then(|o| o.get("to")) {
            Some(Value::Array(a)) => a
                .iter()
                .map(|x| x.as_str().unwrap_or("").to_string())
                .collect(),
            Some(Value::String(t)) => t.lines().map(String::from).collect(),
            _ => vec![],
        };
        let mut to: Vec<String> = vec![];
        for r in raw.iter().filter(|r| !r.trim().is_empty()) {
            let Some(r) = letter::a_recipient(kind, r) else {
                let shown = sturnus_publish::platforms::quoted(r);
                return Err(if kind == "sms" {
                    why(
                        format!("{shown} 不是一个号码：+ 加国家码和号码，8 到 15 位数字"),
                        format!(
                            "{shown} is not one number: + and the country code and number, 8 to 15 digits"
                        ),
                    )
                } else {
                    why(
                        format!("{shown} 不是一个邮件地址：一行一个，不带名字、逗号和分号"),
                        format!(
                            "{shown} is not one email address: one a line, with no name, comma or semicolon"
                        ),
                    )
                });
            };
            // (an address written twice, also in another case, is one recipient: it is one mailbox)
            if !to.iter().any(|x| x.eq_ignore_ascii_case(&r)) {
                to.push(r);
            }
        }
        if to.len() > letter::RECIPIENTS_MOST {
            return Err(why(
                format!("{zh_kind}最多发给 {} 个人", letter::RECIPIENTS_MOST),
                format!(
                    "{} recipients of {en_kind} at most",
                    letter::RECIPIENTS_MOST
                ),
            ));
        }
        Ok(Way { service, to })
    }

    /// The link back to the issue ISSUE of L ('' for the newsletter), when L's sending puts it in and the deck has an
    /// address on the private network.
    fn link_back(&self, l: &Letter, issue: &str) -> Option<String> {
        if !l.send.link {
            return None;
        }
        let url = sturnus_deck::tailnet::phone_url(&self.cfg.all(), self.tailnet.as_ref());
        message::link_back(&url, &l.id, issue)
    }

    /// The parts of a sending of L: each kind set (KINDS), its service made ready (or why not), its recipients, and
    /// the message: of the issue I with its items, or (None) a test.
    fn parts(&self, l: &Letter, i: Option<&Issue>, kinds: &[&str]) -> anyhow::Result<Vec<Part>> {
        let items = match i {
            Some(i) => store::items(&self.book, &i.id)?,
            None => vec![],
        };
        let link = self.link_back(l, i.map_or("", |i| i.id.as_str()));
        let link = link.as_deref();
        let mut out = vec![];
        for kind in kinds {
            let way = l.send.way(kind);
            let ready = self.send_ready(&way.service, kind);
            let from = ready.as_ref().map(|r| r.from.clone()).unwrap_or_default();
            let message = match (i, *kind) {
                (Some(i), "sms") => Message {
                    text: message::sms(l, i, &items, link),
                    from,
                    ..Message::default()
                },
                (Some(i), _) => Message {
                    subject: message::subject(l, i),
                    html: message::html(l, i, &items, link),
                    text: message::text(l, i, &items, link),
                    from,
                    ..Message::default()
                },
                (None, kind) => {
                    let (subject, html, text) = message::test(l, kind, link);
                    Message {
                        subject,
                        html,
                        text,
                        from,
                        ..Message::default()
                    }
                }
            };
            out.push(Part {
                kind: kind.to_string(),
                ready,
                to: way.to.clone(),
                message,
            });
        }
        Ok(out)
    }

    /// 「发送这一期」 as the page asks it: SEEN is when the sending the page showed (to whom, through what) was last
    /// set. If it was set again since (in another tab, say) or the page says no time, nothing is sent: the person said
    /// yes to recipients that are no longer the ones.
    pub fn send_issue_seen(
        &self,
        letter: &str,
        issue: &str,
        seen: Option<f64>,
    ) -> anyhow::Result<Result<(), Why>> {
        self.send_issue_as(letter, issue, Some(seen))
    }

    /// The issue ISSUE of the newsletter LETTER sent by hand (「发送这一期」), after the page showed to whom and the
    /// person said yes: every kind set, at once, on a thread of its own. Why not: a deck to try things on, no such
    /// newsletter or issue, the sending not set or set off, a service not ready, the hour's bound, one under way.
    pub fn send_issue(&self, letter: &str, issue: &str) -> anyhow::Result<Result<(), Why>> {
        self.send_issue_as(letter, issue, None)
    }

    /// `send_issue`, and where SEEN is given (`send_issue_seen`) only if the sending is still the one seen. The
    /// newsletter is read once: what SEEN is compared with is what is sent from.
    fn send_issue_as(
        &self,
        letter: &str,
        issue: &str,
        seen: Option<Option<f64>>,
    ) -> anyhow::Result<Result<(), Why>> {
        if self.dry {
            return Ok(Err(why(DRY.0, DRY.1)));
        }
        let Some(l) = self.letter(letter)? else {
            return Ok(Err(why("没有这份资讯", "No such newsletter")));
        };
        if let Some(seen) = seen
            && seen.is_none_or(|t| (t - l.send.at).abs() > 0.0005)
        {
            return Ok(Err(why(
                "发送设置在这个页面读到之后改过：看一眼现在发给谁，再点一次",
                "The sending was changed since this page read it: look at whom it goes to now, then send again",
            )));
        }
        let Some(i) = store::issue(&self.book, issue)?.filter(|i| i.letter == l.id) else {
            return Ok(Err(why("没有这一期", "No such issue")));
        };
        if i.state != "done" {
            return Ok(Err(why(
                "这一期没有做好，不能发",
                "This issue was not made, so it cannot be sent",
            )));
        }
        if !l.send.on() {
            return Ok(Err(why(
                "这份资讯还没设好发送：在「调整」的「发送」里选服务、填收件人，并且不是「不发」",
                "Sending is not set for this newsletter: under Adjust → Sending, choose a service, add recipients, and choose when other than “Not at all”",
            )));
        }
        let kinds: Vec<&str> = l.send.kinds().iter().map(|(k, _)| *k).collect();
        self.send_by_hand(&l, Some(&i), &kinds, "hand")
    }

    /// A message that says it is a test sent to the recipients of KIND (`email`, `sms`) of LETTER. Why not, as for an
    /// issue (a test needs that kind set, whatever `when` says).
    pub fn send_test(&self, letter: &str, kind: &str) -> anyhow::Result<Result<(), Why>> {
        if self.dry {
            return Ok(Err(why(DRY.0, DRY.1)));
        }
        let Some(l) = self.letter(letter)? else {
            return Ok(Err(why("没有这份资讯", "No such newsletter")));
        };
        if !["email", "sms"].contains(&kind) || !l.send.way(kind).set() {
            return Ok(Err(why(
                "先选好发送服务、填好收件人，再发测试",
                "Choose a send service and add recipients first, then send a test",
            )));
        }
        self.send_by_hand(&l, None, &[kind], "test")
    }

    /// A sending by the person (BY: `hand`, `test`) of L, of the issue I (None: a test), of KINDS: every service
    /// ready, within the hour's bound, none under way; kept, then sent on a thread of its own.
    fn send_by_hand(
        &self,
        l: &Letter,
        i: Option<&Issue>,
        kinds: &[&str],
        by: &str,
    ) -> anyhow::Result<Result<(), Why>> {
        let parts = self.parts(l, i, kinds)?;
        if let Some(Err(w)) = parts
            .iter()
            .map(|p| p.ready.as_ref().map(|_| ()))
            .find(Result::is_err)
        {
            return Ok(Err(w.clone()));
        }
        let now = self.now();
        let had = store::sent_since(&self.book, &l.id, now - 3600.0)?;
        if had + parts.len() as i64 > AN_HOUR {
            return Ok(Err(why(
                format!("一份资讯一小时最多发 {AN_HOUR} 次（邮件和短信各算一次）：过一会儿再发"),
                format!(
                    "{AN_HOUR} sendings an hour a newsletter at most (email and SMS count one each): later again"
                ),
            )));
        }
        {
            let mut live = lock(&self.live);
            if !live.sending.insert(l.id.clone()) {
                return Ok(Err(why(
                    "这份资讯正在发送，等它发完",
                    "This newsletter is being sent: wait until it is done",
                )));
            }
        }
        let rows = self.rows(l, i, &parts, by, now, None);
        if let Err(e) = store::sent_begin(&self.book, &rows, false) {
            lock(&self.live).sending.remove(&l.id);
            return Err(e);
        }
        self.deliver_soon(l.id.clone(), rows, parts);
        Ok(Ok(()))
    }

    /// The rows a sending of L (of the issue I; a test with None) by BY at NOW is kept as, one for each of PARTS:
    /// being sent, or (a part not ready, or all of them when SKIPPED says why) ended at once.
    fn rows(
        &self,
        l: &Letter,
        i: Option<&Issue>,
        parts: &[Part],
        by: &str,
        now: f64,
        skipped: Option<&Why>,
    ) -> Vec<Sent> {
        parts
            .iter()
            .map(|p| {
                let way = l.send.way(&p.kind);
                let name = send::one(&self.send_own, &way.service)
                    .map(|s| s.name)
                    .unwrap_or_else(|| way.service.clone());
                let (state, why, ended) = match (&p.ready, skipped) {
                    (_, Some(w)) => ("skipped", Some(w.clone()), now),
                    (Err(w), None) => ("failed", Some(w.clone()), now),
                    (Ok(_), None) => ("sending", None, 0.0),
                };
                Sent {
                    id: format!("s-{}", &sturnus_publish::fill::frame_word()[..12]),
                    letter: l.id.clone(),
                    issue: i.map(|i| i.id.clone()).unwrap_or_default(),
                    kind: p.kind.clone(),
                    service: way.service.clone(),
                    name,
                    by: by.to_string(),
                    state: state.into(),
                    begun: now,
                    ended,
                    count: p.to.len() as i64,
                    results: json!([]),
                    why,
                }
            })
            .collect()
    }

    /// The parts of a sending kept as ROWS sent on a thread of their own (those being sent); the newsletter LETTER
    /// marked as being sent until it ends.
    fn deliver_soon(&self, letter: String, rows: Vec<Sent>, parts: Vec<Part>) {
        let me = self.clone();
        let l2 = letter.clone();
        let under_way: Vec<String> = rows
            .iter()
            .filter(|r| r.state == "sending")
            .map(|r| r.id.clone())
            .collect();
        let begun = std::thread::Builder::new()
            .name("news-send".into())
            .spawn(move || {
                struct Done<'a>(&'a News, String);
                impl Drop for Done<'_> {
                    fn drop(&mut self) {
                        lock(&self.0.live).sending.remove(&self.1);
                    }
                }
                let _done = Done(&me, l2);
                for (row, part) in rows.iter().zip(&parts) {
                    if row.state == "sending" {
                        me.deliver(row, part);
                    }
                }
            });
        if let Err(e) = begun {
            lock(&self.live).sending.remove(&letter);
            tracing::warn!("news: no thread to send on: {e}");
            // (nothing went out: said so now, or a later start would say some of it may have)
            let w = why(
                "没有发：程序起不了发送用的线程",
                "Not sent: the program could not start a thread to send on",
            );
            for id in &under_way {
                if let Err(e) =
                    store::sent_end(&self.book, id, "failed", self.now(), &json!([]), Some(&w))
                {
                    tracing::warn!("news: what became of a sending could not be kept: {e:#}");
                }
            }
        }
    }

    /// One part of a sending, kept as ROW, delivered: a request to each recipient, one more try where it cannot send
    /// twice, what became of each kept. Each message has an id made for it now, the same on its second try and on no
    /// other: an issue sent again by hand is a new message (the person asked for it, often after setting right what
    /// made the first one fail, and a service must not refuse that as a repeat of the failed one).
    fn deliver(&self, row: &Sent, part: &Part) {
        let Ok(ready) = &part.ready else { return };
        let hide = secrets(ready);
        let mut results: Vec<Value> = vec![];
        let mut all: Vec<Outcome> = vec![];
        for to in &part.to {
            let o = if self.is_off() {
                Outcome {
                    ok: false,
                    status: 0,
                    tries: 0,
                    why: Some(why(
                        "资讯插件关掉了，没有发",
                        "The news plugin was switched off: not sent",
                    )),
                    maybe: false,
                }
            } else {
                let m = Message {
                    to: to.clone(),
                    once: store::once_id(),
                    ..part.message.clone()
                };
                self.try_one(ready, &m, &hide)
            };
            results.push(
                json!({"to": to, "ok": o.ok, "status": o.status, "tries": o.tries, "maybe": o.maybe,
                       "why": o.why.as_ref().map(|w| json!([w.0, w.1]))}),
            );
            all.push(o);
        }
        let (state, w) = summed(&all);
        if let Err(e) = store::sent_end(
            &self.book,
            &row.id,
            state,
            self.now(),
            &json!(results),
            w.as_ref(),
        ) {
            tracing::warn!("news: what became of a sending could not be kept: {e:#}");
        }
        // (the log is told how it went and with what statuses, never the reasons: a service's answer may name a
        // recipient, and to whom a newsletter goes is for a browser signed in only)
        let statuses: Vec<String> = all.iter().map(|o| o.status.to_string()).collect();
        let what = if row.by == "test" { "test" } else { "issue" };
        let (n, taken) = (all.len(), all.iter().filter(|o| o.ok).count());
        if state == "sent" {
            tracing::info!(
                "news: a {} {what} handed to {} for {n} recipient(s)",
                part.kind,
                row.service
            );
        } else {
            tracing::warn!(
                "news: a {} {what} through {}: {state}, {taken} of {n} taken (statuses {}); the News page says why",
                part.kind,
                row.service,
                statuses.join(" ")
            );
        }
    }

    /// One message M sent through the ready service R: tried, and tried once more `post_again` later where that
    /// cannot send it twice (`judged`); the reason with the secrets HIDE taken out. It may have been taken if either
    /// try says so: the first try's "may have" stands when the second fails another way.
    pub fn try_one(&self, r: &Ready, m: &Message, hide: &[(String, &'static str)]) -> Outcome {
        let built = send::request(&r.service, m, r.key.as_deref(), r.account.as_deref());
        let once = r.service.uses("once");
        let mut tries = 0u8;
        // (what the first try came to, where the service may have taken the message then: a second try that fails
        // another way, with no connection or a refusal, does not undo that)
        let mut first: Option<Not> = None;
        loop {
            tries += 1;
            let got = (self.post)(&built, self.post_wait);
            match judged(&r.service, &got, once, hide) {
                Ok(status) => {
                    return Outcome {
                        ok: true,
                        status,
                        tries,
                        why: None,
                        maybe: false,
                    };
                }
                Err(not) => {
                    if tries == 1 && not.again && self.wait_again() {
                        if not.maybe {
                            first = Some(not);
                        }
                        continue;
                    }
                    // (both tries in a few words, and what they come to said once: the second try's own sentence
                    // ends in "nothing was handed over" or begins with "not handed to", which is what a person
                    // sends again on, and it is true of that try only)
                    let (said, maybe) = match first {
                        Some(f) if !not.maybe => {
                            let name = &r.service.name;
                            (
                                why(
                                    format!(
                                        "{name}：{}；又试了一次：{}。第一次{}",
                                        f.short.0, not.short.0, MAYBE.0
                                    ),
                                    format!(
                                        "{name}: {}; tried once more: {}. The first time {}",
                                        f.short.1, not.short.1, MAYBE.1
                                    ),
                                ),
                                true,
                            )
                        }
                        _ => (not.why, not.maybe),
                    };
                    return Outcome {
                        ok: false,
                        status: not.status,
                        tries,
                        why: Some((hidden(&said.0, hide), hidden(&said.1, hide))),
                        maybe,
                    };
                }
            }
        }
    }

    /// The pause before the one more try, ended early when the plugin is switched off: whether to try.
    fn wait_again(&self) -> bool {
        let end = std::time::Instant::now() + self.post_again;
        while std::time::Instant::now() < end {
            if self.is_off() {
                return false;
            }
            std::thread::sleep(Duration::from_millis(50).min(self.post_again));
        }
        !self.is_off()
    }

    /// The clock's sending, at NOW: for each newsletter sent `clock`, its newest issue made by the clock, after the
    /// sending was last set and within `CLOCK_WINDOW`, that was not sent yet (by the clock or by hand), is sent; once,
    /// whatever becomes of it (kept before anything goes out). A kind whose service is not ready is kept as failed, and all of
    /// them as skipped past the hour's bound.
    pub fn send_pass(&self, now: f64) -> anyhow::Result<()> {
        for l in self.letters()? {
            if l.send.when != "clock" || l.send.kinds().is_empty() || self.sending_now(&l.id) {
                continue;
            }
            let Some(i) = store::issues(&self.book, &l.id, 5)?
                .into_iter()
                .find(|i| i.state == "done" && i.by == "clock")
            else {
                continue;
            };
            if i.ended < l.send.at || i.ended < now - CLOCK_WINDOW {
                continue;
            }
            // (sent already: by an earlier pass, or by the person's hand since it was made)
            if store::sent_any(&self.book, &i.id)? {
                continue;
            }
            let kinds: Vec<&str> = l.send.kinds().iter().map(|(k, _)| *k).collect();
            let parts = self.parts(&l, Some(&i), &kinds)?;
            let had = store::sent_since(&self.book, &l.id, now - 3600.0)?;
            let over = (had + parts.len() as i64 > AN_HOUR).then(|| {
                why(
                    format!("这一小时已经发了 {had} 次（最多 {AN_HOUR} 次）：这一期没有按时发，可以点「发送这一期」"),
                    format!(
                        "{had} sendings this hour already ({AN_HOUR} at most): this issue was not sent by the clock; “Send this issue” sends it"
                    ),
                )
            });
            {
                let mut live = lock(&self.live);
                if !live.sending.insert(l.id.clone()) {
                    continue;
                }
            }
            let rows = self.rows(&l, Some(&i), &parts, "clock", now, over.as_ref());
            match store::sent_begin(&self.book, &rows, true) {
                Ok(true) if rows.iter().any(|r| r.state == "sending") => {
                    self.deliver_soon(l.id.clone(), rows, parts);
                }
                Ok(_) => {
                    lock(&self.live).sending.remove(&l.id);
                }
                Err(e) => {
                    lock(&self.live).sending.remove(&l.id);
                    return Err(e);
                }
            }
        }
        Ok(())
    }
}
