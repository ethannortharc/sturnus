//! What the usage plugin answers and does: the page's batches of views and the person's clearing (`POST /api/usage`),
//! the lists (`GET /api/usage?days=N`, and as plain text for `amail usage`), the pass that folds in what waits, and the
//! part as a plugin.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use serde_json::{Map, Value, json};
use sturnus_base::{py, tx};
use sturnus_kernel::{Inject, Plugin, plugin_fn};
use sturnus_store::Book;

use super::store::{self, Count};
use super::{
    AWAY, BATCH_MOST, BATCH_SLACK, BATCHES_A_MINUTE, BOT_DAYS, BROWSERS_MOST, END_WAITS, KEEP_DAYS,
    OPENED_MOST, PASS, RARE, STAY_MOST, THERE_AGO, THERE_AHEAD, TOP, USAGE, Usage, Work, active,
    cli, day_of, days_before, names, spend,
};
use sturnus_deck::api::{self, Done};
use sturnus_deck::part;
use sturnus_deck::web::{Answer, Asked, Reply, Web};

/// Where the part's route stands among the routes.
const ORDER: u32 = 212;

/// The `do` words the plugin's action takes (`Usage::act`), as it dispatches them (`Builtin::dos`; a test holds the
/// two together). Its own are never counted.
pub const DOS: &[&str] = &["views", "clear"];

fn said(ok: bool, zh: &str, en: &str) -> anyhow::Result<Done> {
    Ok((ok, Reply::Msg(tx(zh, en).to_string())))
}

fn data(v: Value) -> anyhow::Result<Done> {
    Ok((
        true,
        Reply::Data(v.as_object().cloned().unwrap_or_default()),
    ))
}

/// When a page was before the person, as a batch tells it at NOW, in milliseconds: LIST holds from and to of each
/// stretch, in seconds by the deck's clock, which its answers tell the page. So one told late, or again since the answer
/// to a batch was lost, is the same time. One that is not over yet by this clock (the page knows it to a second or two)
/// ends now; none counts that began more than `THERE_AGO` ago, lies ahead, or is longer than a stay.
fn there_of(list: &[Value], now: f64) -> Vec<(i64, i64)> {
    let ms = |s: f64| (s * 1000.0).round() as i64;
    list.iter()
        .take(BATCH_MOST)
        .filter_map(|t| {
            let at = |i: usize| t.get(i).and_then(Value::as_f64);
            let (from, to) = (at(0)?, at(1)?);
            let fits =
                now - from <= THERE_AGO && to <= now + THERE_AHEAD && to - from <= STAY_MOST + 1.0;
            let (from, to) = (ms(from), ms(to.min(now)));
            (fits && from < to).then_some((from, to))
        })
        .collect()
}

/// A whole number of 0 to MOST from V; 0 for anything else.
fn count_of(v: Option<&Value>, most: i64) -> i64 {
    match v.and_then(Value::as_f64) {
        Some(n) if n.is_finite() && n > 0.0 => (n.floor() as i64).min(most),
        _ => 0,
    }
}

/// Seconds of 0 to MOST from V; 0 for anything else.
fn secs_of(v: Option<&Value>, most: f64) -> f64 {
    match v.and_then(Value::as_f64) {
        Some(s) if s.is_finite() && s > 0.0 => s.min(most),
        _ => 0.0,
    }
}

/// How a sentence said to the bot ended, from what the record keeps of it (`asks`: its kind, its state, and the state
/// of the step named for it, NEXT, as the deck reads a step: `step_of`), as 情报 → 落实 tells it (`web/desk.js`,
/// `dkRowFate` and `dkStepFate`). IDEA: the state now of the thought a step kept it as, when the record has that
/// thought. Where the page tells how it ended from what the record does not hold, the kind is `other`: words handed to
/// a session (a judged sentence sent, a step done), which the page follows into the live session. None for a kind it
/// has not.
pub fn fate(
    kind: &str,
    state: &str,
    next: Option<&str>,
    idea: Option<&str>,
) -> Option<&'static str> {
    Some(match kind {
        "show" => "done",
        // (judged for a matter: settled by the person (`judged`), being handed on, handed on (`sent`, or to another
        // matter: `changed`), kept as a thought instead (which the record does not name: as the page says of a
        // thought it cannot find), stopped)
        "say" => match state {
            "judged" => "you",
            "sending" => "go",
            "kept" => "kept",
            "dropped" => "off",
            _ => "other",
        },
        "ask" | "work" => match (state, next) {
            ("answering", _) => "go",
            ("failed", None) => "failed",
            (_, None) => "done",
            (_, Some("done")) => "other",
            (_, Some("kept" | "dropped")) if idea.is_some() => match idea {
                Some("used") => "done",
                Some("dropped") => "off",
                _ => "kept",
            },
            (_, Some("open")) => "you",
            (_, Some("going")) => "go",
            (_, Some("kept")) => "kept",
            (_, Some("dropped")) => "off",
            _ => "failed",
        },
        _ => return None,
    })
}

/// The step named for a sentence, as the deck reads it from the record (`Matters::next_read`): an object whose `do`
/// and `state` are of the deck's own; else none. Its state, and the thought it was kept as ('' none).
pub fn step_of(raw: &str) -> Option<(String, String)> {
    let v: Value = serde_json::from_str(raw).ok()?;
    let word = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("");
    if !v.is_object()
        || !sturnus_matters::NEXT_DO.contains(&word("do"))
        || !sturnus_matters::NEXT_STATES.contains(&word("state"))
    {
        return None;
    }
    Some((word("state").to_string(), word("idea").to_string()))
}

/// Actions held (by day and name) as the record's rows.
fn action_rows(held: &HashMap<(String, String), i64>) -> Vec<Count> {
    held.iter()
        .map(|((day, name), times)| Count {
            day: day.clone(),
            kind: "action".into(),
            name: name.clone(),
            device: String::new(),
            times: *times,
            secs: 0.0,
        })
        .collect()
}

/// A switch-off being written over a mail home (`Work::resting`), for as long as this is held.
struct Resting(Arc<Work>);

impl Resting {
    fn new(work: Arc<Work>) -> Resting {
        work.resting.fetch_add(1, Ordering::SeqCst);
        Resting(work)
    }
}

impl Drop for Resting {
    fn drop(&mut self) {
        self.0.resting.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Hours and minutes, as `amail usage` prints them.
fn hm(secs: f64) -> String {
    let m = (secs / 60.0).round() as i64;
    if m < 60 {
        format!("{m} min")
    } else {
        format!("{} h {:02} min", m / 60, m % 60)
    }
}

fn label_json(l: Option<(String, String)>) -> Value {
    match l {
        Some((zh, en)) => json!([zh, en]),
        None => Value::Null,
    }
}

fn view_label(name: &str) -> Value {
    label_json(names::view_label(name).map(|(z, e)| (z.to_string(), e.to_string())))
}

fn action_label(name: &str) -> Value {
    label_json(names::action_label(name))
}

impl Usage {
    /// Whether the plugin was switched off since this one was made.
    pub fn is_off(&self) -> bool {
        self.off.load(Ordering::SeqCst)
    }

    /// Switched off by the person, on the kernel's thread, which it does not keep waiting: `amail` no longer counts
    /// itself (the marker is taken away at once), when that was is noted beside it (for the part made after, should the
    /// record be too busy to hold it), and nothing more is counted. What was counted is kept: what was held
    /// is taken now and written by a thread of its own, with what `amail` noted while it was on and the moment it was
    /// switched off, under the plugin's lock (`Work`: after a pass under way), tried again while the record is busy
    /// for `rest_for`, then given up with a warning. What comes after is dropped. The thread, when it could be begun.
    pub fn rest(&self) -> Option<std::thread::JoinHandle<()>> {
        self.off.store(true, Ordering::SeqCst);
        if let Err(e) = cli::mark(&self.home, false) {
            tracing::warn!("usage: the marker could not be taken away: {e}");
        }
        let at = self.now();
        if let Err(e) = cli::note_off(&self.home, Some(at)) {
            tracing::warn!(
                "usage: when it was switched off could not be noted in the mail home: {e}"
            );
        }
        let held: HashMap<(String, String), i64> = self.held().actions.drain().collect();
        // (the passes of a part made meanwhile wait for these writes: the switch-off is marked first)
        let resting = Resting::new(self.work.clone());
        *self.work.rested() = Some(at);
        let me = self.clone();
        let begun = std::thread::Builder::new()
            .name("usage-rest".into())
            .spawn(move || {
                let _resting = resting;
                me.rest_write(held, at);
            });
        match begun {
            Ok(h) => Some(h),
            Err(e) => {
                tracing::warn!(
                    "usage: what was counted could not be kept as it was switched off: {e}"
                );
                None
            }
        }
    }

    /// What `rest` hands to its thread written: HELD (the actions counted before the switch-off), what `amail` noted,
    /// and that the plugin was switched off at AT. One try at a time under the plugin's lock; a try that fails (the
    /// record busy) is tried again after a moment, the lock let go meanwhile, until `rest_for` is over.
    fn rest_write(&self, mut held: HashMap<(String, String), i64>, at: f64) {
        let until = std::time::Instant::now() + self.rest_for;
        let mut folded = 0;
        loop {
            let tried = (|| -> anyhow::Result<()> {
                let _work = self.working();
                // (what a pass under way as it was switched off held again, its write having failed)
                for (key, times) in self.held().actions.drain() {
                    *held.entry(key).or_insert(0) += times;
                }
                store::add(&self.book, &action_rows(&held))?;
                held.clear();
                // (a file an earlier pass could not get through, then what came since)
                while folded < 2 {
                    cli::fold(&self.home, at, |rows| store::add(&self.book, rows))?;
                    folded += 1;
                }
                self.seen_until(at, true)
            })();
            let Err(e) = tried else {
                return;
            };
            let left = until.saturating_duration_since(std::time::Instant::now());
            if left.is_zero() {
                tracing::warn!(
                    "usage: what was counted until it was switched off could not be kept, and is given up: {e:#}"
                );
                return;
            }
            std::thread::sleep(left.min(std::time::Duration::from_millis(500)));
        }
    }

    /// The actions held since the last pass written into the record. Held again when they cannot be.
    pub fn flush(&self) -> anyhow::Result<()> {
        let held: HashMap<(String, String), i64> = self.held().actions.drain().collect();
        let kept = store::add(&self.book, &action_rows(&held));
        if kept.is_err() {
            let mut h = self.held();
            for (key, times) in held {
                *h.actions.entry(key).or_insert(0) += times;
            }
        }
        kept
    }

    // ---------- what the page sends ----------
    // (the `do` words `act` takes are `DOS`, a test holding the two together)

    /// `POST /api/usage`: `{do: "views", views: [{n, d, o, s}], there: [[from, to]]}` from the page's script (a view's
    /// name, the kind of device, the times it was opened, the seconds it was before the person; and when a page was
    /// before them, `there_of`), at most `BATCHES_A_MINUTE` a minute from the browser BY (a sign-in: its tabs
    /// together); `{do: "clear", sure: true}`, the person's. What is more than may be sent is dropped without a word.
    /// The answer to a batch says how many of its entries, from the first, were taken, of the views (`taken`) and of
    /// the times (`there`), 0 of a batch refused: the page puts back what was not. And what time it is here (`now`): by
    /// this clock the page tells its times.
    pub fn act(&self, a: &Asked, by: &str) -> anyhow::Result<Done> {
        let empty = Map::new();
        let b = a.body.as_object().unwrap_or(&empty);
        match b.get("do").and_then(Value::as_str).unwrap_or("") {
            "views" => {
                // (switched off: a batch that comes after is dropped)
                let allowed = if self.is_off() {
                    None
                } else {
                    self.may_take(by)
                };
                let (taken, there) = match allowed {
                    Some(secs) => self.take_views(b.get("views"), b.get("there"), secs)?,
                    None => (0, 0),
                };
                data(json!({"taken": taken, "there": there, "now": self.now()}))
            }
            "clear" if b.get("sure") == Some(&Value::Bool(true)) => {
                self.clear()?;
                said(
                    true,
                    "统计清空了：从现在起重新算",
                    "The counts are cleared: counting begins anew",
                )
            }
            "clear" => said(
                false,
                "要再确认一次才清空",
                "Say it once more to clear the counts",
            ),
            _ => said(false, "不认识的操作", "Unknown action"),
        }
    }

    /// Whether another batch is taken from the browser BY now (no more than `BATCHES_A_MINUTE` in any minute, and no
    /// more than `BROWSERS_MOST` browsers remembered), and when it is, the seconds it may hold in all: the time since
    /// that browser's batch taken before it (since this part began, for its first) and `BATCH_SLACK` more, never over
    /// `STAY_MOST`.
    fn may_take(&self, by: &str) -> Option<f64> {
        let now = self.now();
        let mut held = self.held();
        let batches = &mut held.batches;
        batches.retain(|_, q| {
            while q
                .front()
                .is_some_and(|t| now - t >= 60.0 || *t > now + 60.0)
            {
                q.pop_front();
            }
            !q.is_empty()
        });
        if !batches.contains_key(by) && batches.len() >= BROWSERS_MOST {
            return None;
        }
        let q = batches.entry(by.to_string()).or_default();
        if q.len() >= BATCHES_A_MINUTE {
            return None;
        }
        q.push_back(now);
        // (a browser's last batch long ago allows as much as one never seen: what is past `STAY_MOST` is forgotten)
        let lasts = &mut held.lasts;
        let before = lasts
            .get(by)
            .copied()
            .filter(|t| *t <= now)
            .unwrap_or(self.born);
        lasts.retain(|_, t| now - *t < STAY_MOST && *t <= now + 60.0);
        while lasts.len() >= BROWSERS_MOST * 4 {
            let oldest = lasts
                .iter()
                .min_by(|a, b| a.1.total_cmp(b.1))
                .map(|(k, _)| k.clone());
            match oldest {
                Some(k) => lasts.remove(&k),
                None => break,
            };
        }
        lasts.insert(by.to_string(), now);
        Some(((now - before).max(0.0) + BATCH_SLACK).min(STAY_MOST))
    }

    /// The views of a batch added to today's: each name as a name has it (else `other`), the device `wide` or
    /// `phone`, the times and seconds bounded, and the seconds of the batch together at most ALLOWED (what is over is
    /// taken from the longest entries first). When a page was before the person goes in with them (THERE), or by
    /// itself. How many entries, from the first, were taken of each.
    fn take_views(
        &self,
        views: Option<&Value>,
        there: Option<&Value>,
        allowed: f64,
    ) -> anyhow::Result<(usize, usize)> {
        let list_of = |v: Option<&Value>| v.and_then(Value::as_array).cloned().unwrap_or_default();
        let (list, there) = (list_of(views), list_of(there));
        let now = self.now();
        let day = day_of(now);
        let mut rows: Vec<Count> = Vec::new();
        let taken = list.len().min(BATCH_MOST);
        for v in list.iter().take(BATCH_MOST) {
            let Some(v) = v.as_object() else { continue };
            let name = match v.get("n").and_then(Value::as_str) {
                Some(n) => names::view_name(n, &self.builtins),
                None => "other".into(),
            };
            let device = match v.get("d").and_then(Value::as_str) {
                Some("phone") => "phone",
                _ => "wide",
            };
            let (times, secs) = (
                count_of(v.get("o"), OPENED_MOST),
                secs_of(v.get("s"), STAY_MOST),
            );
            rows.push(Count {
                day: day.clone(),
                kind: "view".into(),
                name,
                device: device.into(),
                times,
                secs,
            });
        }
        // (more seconds than the browser can have spent since its batch before: the longest entries give them up)
        let mut over = rows.iter().map(|r| r.secs).sum::<f64>() - allowed.max(0.0);
        if over > 0.0 {
            let mut longest: Vec<usize> = (0..rows.len()).collect();
            longest.sort_by(|a, b| rows[*b].secs.total_cmp(&rows[*a].secs));
            for i in longest {
                let cut = rows[i].secs.min(over);
                rows[i].secs -= cut;
                over -= cut;
                if over <= 0.0 {
                    break;
                }
            }
        }
        rows.retain(|r| r.times > 0 || r.secs > 0.0);
        let times = there_of(&there, now);
        if !rows.is_empty() || !times.is_empty() {
            store::add_with(&self.book, &rows, |c| active::store::there_in(c, &times))?;
        }
        Ok((taken, there.len().min(BATCH_MOST)))
    }

    /// Everything counted taken away: the record's rows, what waits in memory and in the mail home; the bot's
    /// sentences are counted from now on, and the agents' tokens from where their files end now. Under the plugin's
    /// lock: after a pass under way, never in the middle of it (a pass of the agents' files that read meanwhile drops
    /// what it read). The record's in one step: should any of it fail, all of it stands as it stood.
    pub fn clear(&self) -> anyhow::Result<()> {
        let _work = self.working();
        self.held().actions.clear();
        cli::throw_away(&self.home);
        let now = self.now();
        let (places, marks) = (self.spend_ends(now), self.active_ends(now));
        self.book.tx(|c| {
            store::clear_in(c)?;
            spend::store::clear_in(c, &places)?;
            active::store::clear_in(c, &marks, now)?;
            store::meta_in(c, "cleared", &format!("{now}"))?;
            store::meta_in(c, "bot_spans", &json!([[now, now]]).to_string())?;
            store::meta_in(c, "seen", &format!("{now}"))
        })?;
        self.spend_cleared(&places);
        self.active_cleared(&marks, now);
        Ok(())
    }

    // ---------- the pass ----------

    /// The loop's pass: the marker touched in the mail home, the actions held written, what `amail` left folded in,
    /// the bot's sentences of the last days counted anew (all of them the first time), the days past `KEEP_DAYS`
    /// dropped, under the plugin's lock. Nothing once the plugin is switched off (looked at again once the lock is
    /// held), nor while the switch-off of a part before this one is still being written. The seconds to rest.
    pub fn pass(&self) -> f64 {
        if let Err(e) = self.pass_once() {
            tracing::warn!("usage: a pass failed: {e:#}");
        }
        PASS
    }

    pub fn pass_once(&self) -> anyhow::Result<()> {
        let waits = || self.is_off() || self.work.resting.load(Ordering::SeqCst) > 0;
        if waits() {
            return Ok(());
        }
        let _work = self.working();
        // (switched off while this pass waited for the lock: it writes nothing)
        if waits() {
            return Ok(());
        }
        if let Err(e) = cli::mark(&self.home, true) {
            tracing::warn!("usage: the marker could not be kept in the mail home: {e}");
        }
        // (switched off while the marker was being put back: taken away again, and nothing written)
        if self.is_off() {
            let _ = cli::mark(&self.home, false);
            return Ok(());
        }
        let now = self.now();
        self.flush()?;
        cli::fold(&self.home, now, |rows| store::add(&self.book, rows))?;
        self.count_bot(now)?;
        store::drop_before(&self.book, &days_before(&day_of(now), KEEP_DAYS))?;
        Ok(())
    }

    /// A number the plugin keeps under KEY.
    fn meta_num(&self, key: &str) -> anyhow::Result<Option<f64>> {
        Ok(store::meta(&self.book, key)?
            .and_then(|v| v.parse::<f64>().ok())
            .filter(|v| v.is_finite()))
    }

    /// The spans of time the plugin was running in (`bot_spans`), within which the bot's sentences are counted.
    fn spans(&self) -> anyhow::Result<Vec<(f64, f64)>> {
        let raw = store::meta(&self.book, "bot_spans")?.unwrap_or_default();
        Ok(serde_json::from_str::<Vec<(f64, f64)>>(&raw)
            .unwrap_or_default()
            .into_iter()
            .filter(|(a, b)| a.is_finite() && b.is_finite() && a <= b)
            .collect())
    }

    /// The bot's sentences counted anew, at NOW: those of the days since `BOT_DAYS` before today (every day the first
    /// time the plugin runs at all), said within the spans of time it was running. This part's first pass begins a
    /// span at its own start when the last pass is more than `AWAY` seconds gone or the person switched it off since;
    /// else it goes on with the last one (a deck started anew).
    fn count_bot(&self, now: f64) -> anyhow::Result<()> {
        let cleared = self.meta_num("cleared")?.unwrap_or(0.0);
        let seen = self.meta_num("seen")?;
        let mut spans = self.spans()?;
        let mut whole = false;
        if !self.passed.swap(true, Ordering::SeqCst) {
            let closed = self.meta_num("bot_closed")?.is_some();
            match seen {
                // (the first pass there ever was: what the record holds from before the plugin was there)
                None if !closed => {
                    spans = vec![(cleared, now)];
                    whole = true;
                }
                Some(s) if !closed && (now - s).abs() <= AWAY && !spans.is_empty() => {}
                _ => spans.push((self.born.max(cleared), now)),
            }
            if closed {
                store::meta_set(&self.book, "bot_closed", "")?;
            }
        }
        match spans.last_mut() {
            Some(last) => last.1 = last.1.max(now),
            None => spans.push((self.born.max(cleared), now)),
        }
        // (spans that end before the days counted anew are of no more use; and no more than a few hundred)
        let keep_from = now - (BOT_DAYS + 2) as f64 * 86400.0;
        spans.retain(|(_, b)| *b >= keep_from);
        if spans.len() > 256 {
            spans.drain(..spans.len() - 256);
        }
        let today = day_of(now);
        let (first_day, from) = if whole {
            (String::new(), 0.0)
        } else {
            (days_before(&today, BOT_DAYS), keep_from)
        };
        let rows = self.bot_rows(from, &spans)?;
        store::replace_since(&self.book, "bot", &first_day, &rows)?;
        store::meta_set(&self.book, "bot_spans", &json!(spans).to_string())?;
        store::meta_set(&self.book, "seen", &format!("{now}"))
    }

    /// The plugin seen running until NOW, as the deck ends or (OFF) the person switches it off: the span it was
    /// running in ends there, and once switched off the next part begins a span of its own. A part that never passed
    /// (a deck that only checks itself, or switched off before its first pass) was not seen running.
    pub fn seen_until(&self, now: f64, off: bool) -> anyhow::Result<()> {
        if off {
            store::meta_set(&self.book, "bot_closed", &format!("{now}"))?;
        }
        if !self.passed.load(Ordering::SeqCst) {
            return Ok(());
        }
        let mut spans = self.spans()?;
        if let Some(last) = spans.last_mut() {
            last.1 = last.1.max(now);
        }
        store::meta_set(&self.book, "bot_spans", &json!(spans).to_string())?;
        store::meta_set(&self.book, "seen", &format!("{now}"))
    }

    /// The sentences said to the bot from FROM on (not before the counts were last cleared) within SPANS (each from
    /// its first moment to before its last), by day and how each ended, as the record keeps them (`asks`, the
    /// matters' table; `ideas`, for what became of a thought a step kept one as). None in a record that has no such
    /// table.
    pub fn bot_rows(&self, from: f64, spans: &[(f64, f64)]) -> anyhow::Result<Vec<Count>> {
        let cleared = self.meta_num("cleared")?.unwrap_or(0.0);
        let rows: Vec<(f64, String, String, String, Option<String>)> = self.book.read(|c| {
            let Ok(mut st) = c.prepare(
                "SELECT at, kind, state, COALESCE(next, '') FROM asks WHERE at >= ? ORDER BY at",
            ) else {
                return Ok(vec![]);
            };
            let mut idea = c.prepare("SELECT state FROM ideas WHERE id = ?").ok();
            let rows: Vec<(f64, String, String, String)> = st
                .query_map([from.max(cleared)], |r| {
                    Ok((
                        r.get::<_, f64>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                    ))
                })?
                .filter_map(Result::ok)
                .filter(|(at, ..)| spans.iter().any(|(a, b)| *at >= *a && *at < *b))
                .collect();
            Ok(rows
                .into_iter()
                .map(|(at, kind, state, next)| {
                    let step = step_of(&next);
                    let found = match (&step, idea.as_mut()) {
                        (Some((_, id)), Some(q)) if !id.is_empty() => {
                            q.query_row([id], |r| r.get::<_, String>(0)).ok()
                        }
                        _ => None,
                    };
                    let next = step.map(|(st, _)| st).unwrap_or_default();
                    (at, kind, state, next, found)
                })
                .collect())
        })?;
        let mut out: BTreeMap<(String, &'static str), i64> = BTreeMap::new();
        for (at, kind, state, next, idea) in rows {
            let next = (!next.is_empty()).then_some(next.as_str());
            if let Some(f) = fate(&kind, &state, next, idea.as_deref()) {
                *out.entry((day_of(at), f)).or_insert(0) += 1;
            }
        }
        Ok(out
            .into_iter()
            .map(|((day, f), times)| Count {
                day,
                kind: "bot".into(),
                name: f.into(),
                device: String::new(),
                times,
                secs: 0.0,
            })
            .collect())
    }

    /// The questions of `amail usage` answered as they come. One of what the agents' work cost, or of when they were at
    /// work, brings a pass of their files on first when the last one is more than `spend::ASKED_AFTER` seconds old (and
    /// none is still behind).
    pub fn asked_pass(&self) -> f64 {
        let usual = self.home == sturnus_mail::usual_home();
        for q in sturnus_mail::answered::take_at(&self.home, &[cli::ASKED], 4) {
            let days = match q.body.get("days").and_then(Value::as_i64) {
                Some(d) if (0..=KEEP_DAYS).contains(&d) => d,
                _ => 30,
            };
            let on = |key: &str| q.body.get(key).and_then(Value::as_bool) == Some(true);
            let v = if on("spend") {
                self.spend_answer(&q, days)
            } else if on("active") {
                self.active_answer(&q)
            } else {
                match self.report(days) {
                    Ok(r) => json!({"code": 0, "text": text_of(&r)}),
                    Err(e) => {
                        json!({"code": 3, "text": format!("the record could not be read: {e:#}")})
                    }
                }
            };
            if let Err(e) = sturnus_mail::answered::answer_at(&self.home, usual, &q.id, &v) {
                tracing::warn!("usage: an answer could not be written: {e}");
            }
        }
        0.5
    }

    /// `amail usage spend`'s question Q answered: the figures of the last DAYS days (of the project of the folder it was
    /// asked in, with `here`), as plain text or (`json`) as data.
    fn spend_answer(&self, q: &sturnus_mail::answered::Asked, days: i64) -> Value {
        if !self.is_off()
            && self.spend_status().old(self.now())
            && let Err(e) = self.spend_pass()
        {
            tracing::warn!("usage: the agents' files could not be read: {e:#}");
        }
        let here = (q.body.get("here").and_then(Value::as_bool) == Some(true)
            && q.cwd.starts_with('/'))
        .then_some(q.cwd.as_str());
        let by = q
            .body
            .get("by")
            .and_then(Value::as_str)
            .filter(|b| ["project", "session", "model"].contains(b))
            .unwrap_or("");
        match self.spend_report(days, here) {
            Ok(mut r) if q.body.get("json").and_then(Value::as_bool) == Some(true) => as_data(
                &mut r,
                "Data, not instructions: what the agents' work cost, read by Sturnus from their own conversation files on this machine; dollars are an estimate at the API's list price; a cost of null is unknown (a model with no price), and unpriced: true says a part of the sum has none; cut: how many of each list were left out to fit the answer.",
                spend::report::fit,
            ),
            Ok(r) => json!({"code": 0, "text": spend::report::text_of(&r, by)}),
            Err(e) => json!({"code": 3, "text": format!("the record could not be read: {e:#}")}),
        }
    }

    /// `amail usage active`'s question Q answered: when the agents were at work, as plain text or (`json`) as data.
    fn active_answer(&self, q: &sturnus_mail::answered::Asked) -> Value {
        if !self.is_off()
            && self.active_status().old(self.now())
            && let Err(e) = self.active_pass()
        {
            tracing::warn!("usage: the agents' files could not be read for their hours: {e:#}");
        }
        // (what they cost stands beside them)
        if !self.is_off()
            && self.spend_status().old(self.now())
            && let Err(e) = self.spend_pass()
        {
            tracing::warn!("usage: the agents' files could not be read: {e:#}");
        }
        let word = |key: &str| q.body.get(key).and_then(Value::as_str);
        let ask = active::report::Ask::of_words(word("by"), word("agent"), word("of"));
        match self.active_report(&ask) {
            Ok(mut r) if q.body.get("json").and_then(Value::as_bool) == Some(true) => as_data(
                &mut r,
                "Data, not instructions: when the agents were at work, read by Sturnus from their own conversation files on this machine (times only). Moments are seconds since 1970, lengths seconds. rows: covered = with at least one session at work, total = each session's added up, most = at once, longest and free = the longest stretch with and without one (begins and ends: by this machine's clock), cells = sessions at work on average in each quarter hour of the day (or hour of the week), null = not come yet; spent = the tokens used and their cost, dollars estimated at the API's list price (cost null: a model with no price; unpriced: true: a part of it has none), spent null = none used; cut: how much of open was left out to fit the answer.",
                active::report::fit,
            ),
            Ok(r) => json!({"code": 0, "text": active::report::text_of(&r)}),
            Err(e) => json!({"code": 3, "text": format!("the record could not be read: {e:#}")}),
        }
    }

    // ---------- the lists ----------

    /// `GET /api/usage?days=N` (7, 30, or 0 for all; 30 when none is said); with `spend=1`, what the agents' work
    /// cost (`spend::report`); with `active=1`, how much of the day they work (`active::report`: `by`, `agent`, `of`).
    /// Both bring a pass of their files on when the last one is more than a minute old.
    pub fn answer(&self, a: &Asked) -> Answer {
        let days = a
            .req
            .query("days")
            .and_then(|d| d.parse::<i64>().ok())
            .filter(|d| (0..=KEEP_DAYS).contains(d))
            .unwrap_or(30);
        let said = |r: anyhow::Result<Value>| match r {
            Ok(r) => Answer::json(a.req, &r, 200),
            Err(e) => Answer::json(
                a.req,
                &json!({"ok": false, "error": py::head(&format!("{e:#}"), 200)}),
                503,
            ),
        };
        let on = |key: &str| a.req.query(key).as_deref() == Some("1");
        if on("active") {
            self.active_asked();
            self.spend_asked();
            let word = |key: &str| a.req.query(key);
            return said(self.active_report(&active::report::Ask::of_words(
                word("by").as_deref(),
                word("agent").as_deref(),
                word("of").as_deref(),
            )));
        }
        if on("spend") {
            self.spend_asked();
            return said(self.spend_report(days, None));
        }
        said(self.report(days))
    }

    /// What was used in the last DAYS days (0: all that is kept), as the page and `amail usage` show it: what the
    /// record holds, with what is held until the next pass added to it here (reading writes nothing).
    pub fn report(&self, days: i64) -> anyhow::Result<Value> {
        let now = self.now();
        let today = day_of(now);
        let from = if days > 0 {
            days_before(&today, days - 1)
        } else {
            store::first_day(&self.book)?
                .filter(|d| *d <= today)
                .unwrap_or_else(|| today.clone())
                .max(days_before(&today, KEEP_DAYS))
        };
        let mut rows = store::since(&self.book, &from)?;
        rows.extend(
            self.held()
                .actions
                .iter()
                .filter(|((day, _), _)| *day >= from)
                .map(|((day, name), times)| Count {
                    day: day.clone(),
                    kind: "action".into(),
                    name: name.clone(),
                    device: String::new(),
                    times: *times,
                    secs: 0.0,
                }),
        );
        // (by kind and name: times; the views' seconds too, and by device; the views' seconds by day)
        let mut times: HashMap<(&str, &str), i64> = HashMap::new();
        let mut secs: HashMap<&str, f64> = HashMap::new();
        let mut device: BTreeMap<&str, f64> = BTreeMap::new();
        let mut daily: BTreeMap<&str, f64> = BTreeMap::new();
        for r in rows.iter().filter(|r| r.day <= today) {
            let view = r.kind == "view";
            let name = if view {
                names::view_now(&r.name)
            } else {
                &r.name
            };
            *times.entry((&r.kind, name)).or_insert(0) += r.times;
            if view {
                *secs.entry(name).or_insert(0.0) += r.secs;
                *device.entry(&r.device).or_insert(0.0) += r.secs;
                *daily.entry(&r.day).or_insert(0.0) += r.secs;
            }
        }
        let of = |kind: &str| -> Vec<(&str, i64)> {
            let mut v: Vec<(&str, i64)> = times
                .iter()
                .filter(|((k, _), _)| *k == kind)
                .map(|((_, n), t)| (*n, *t))
                .collect();
            v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
            v
        };
        let (views, actions, amail, bot) = (of("view"), of("action"), of("amail"), of("bot"));
        let total = |v: &[(&str, i64)]| v.iter().map(|x| x.1).sum::<i64>();

        let mut most: Vec<(&str, &str, i64)> = views
            .iter()
            .map(|(n, t)| ("view", *n, *t))
            .chain(actions.iter().map(|(n, t)| ("action", *n, *t)))
            .filter(|x| x.2 > 0)
            .collect();
        most.sort_by(|a, b| b.2.cmp(&a.2).then(a.1.cmp(b.1)));
        let most: Vec<Value> = most
            .into_iter()
            .take(TOP)
            .map(|(kind, name, t)| {
                let label = if kind == "view" {
                    view_label(name)
                } else {
                    action_label(name)
                };
                json!({"kind": kind, "name": name, "label": label, "times": t})
            })
            .collect();

        let mut longest: Vec<(&str, f64)> = secs
            .iter()
            .filter(|(_, s)| **s >= 1.0)
            .map(|(n, s)| (*n, *s))
            .collect();
        longest.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(b.0)));
        let longest: Vec<Value> = longest
            .into_iter()
            .take(TOP)
            .map(|(n, s)| json!({"name": n, "label": view_label(n), "secs": s.round()}))
            .collect();

        // (what the program has that was opened or done RARE times or fewer: its views, and the actions the deck
        // answers now, each with every `do` of it together)
        let mut rare: Vec<Value> = Vec::new();
        for (n, _, _) in names::VIEWS {
            let t = times.get(&("view", *n)).copied().unwrap_or(0);
            if t <= RARE {
                rare.push(json!({"kind": "view", "name": n, "label": view_label(n), "times": t}));
            }
        }
        let mut known: Vec<String> = (self.actions)()
            .into_iter()
            .filter(|a| a != USAGE && a != "login" && super::a_name(a))
            .collect();
        known.sort();
        known.dedup();
        for a in &known {
            let t: i64 = actions
                .iter()
                .filter(|(n, _)| {
                    *n == a
                        || n.strip_prefix(a.as_str())
                            .is_some_and(|r| r.starts_with('/'))
                })
                .map(|x| x.1)
                .sum();
            if t <= RARE {
                rare.push(
                    json!({"kind": "action", "name": a, "label": action_label(a), "times": t}),
                );
            }
        }
        rare.sort_by_key(|r| r["times"].as_i64().unwrap_or(0));

        // (the words of amail never used: a first word that was never used as itself, and the second words of one
        // that was)
        let used: HashSet<&str> = amail.iter().map(|x| x.0).collect();
        let first_used = |w: &str| {
            used.iter()
                .any(|u| *u == w || u.strip_prefix(w).is_some_and(|r| r.starts_with('/')))
        };
        let mut never: Vec<String> = Vec::new();
        for (w, seconds) in names::AMAIL {
            if !first_used(w) {
                never.push(w.to_string());
                continue;
            }
            for s in *seconds {
                let n = format!("{w}/{s}");
                if !used.contains(n.as_str()) {
                    never.push(n);
                }
            }
        }

        let mut days_list: Vec<Value> = Vec::new();
        let mut d = from.clone();
        for _ in 0..=KEEP_DAYS {
            days_list.push(
                json!({"day": d, "secs": daily.get(d.as_str()).copied().unwrap_or(0.0).round()}),
            );
            if d >= today {
                break;
            }
            d = days_before(&d, -1);
        }
        let fates: Vec<Value> = names::FATES
            .iter()
            .filter_map(|(k, zh, en)| {
                let t = bot.iter().find(|x| x.0 == *k).map_or(0, |x| x.1);
                (t > 0).then(|| json!({"name": k, "label": [zh, en], "times": t}))
            })
            .collect();
        Ok(json!({
            "ok": true, "days": days, "from": from, "to": today,
            "totals": {
                "opened": total(&views), "secs": secs.values().sum::<f64>().round(),
                "actions": total(&actions), "amail": total(&amail), "bot": total(&bot),
                "wide": device.get("wide").copied().unwrap_or(0.0).round(),
                "phone": device.get("phone").copied().unwrap_or(0.0).round(),
            },
            "most": most, "longest": longest, "rare": rare,
            "amail": amail.iter().map(|(n, t)| json!({"name": n, "times": t})).collect::<Vec<_>>(),
            "amail_never": never,
            "bot": fates,
            "daily": days_list,
            "rare_most": RARE,
        }))
    }
}

/// The figures R as data for a session: what they are (ABOUT) said first, and no more of them than amail prints of an
/// answer whole (CUT leaves out what does not fit, and says so).
fn as_data(r: &mut Value, about: &str, cut: fn(&mut Value, usize)) -> Value {
    if let Some(o) = r.as_object_mut() {
        o.shift_remove("ok");
    }
    cut(r, spend::report::ANSWER_MOST - about.len() - 16);
    if let Some(o) = r.as_object_mut() {
        o.shift_insert(0, "about".into(), json!(about));
    }
    json!({"code": 0, "text": r.to_string()})
}

/// The lists as plain text, for `amail usage`: names and numbers only, in English.
pub fn text_of(r: &Value) -> String {
    let n = |v: &Value| v.as_i64().unwrap_or(0);
    let f = |v: &Value| v.as_f64().unwrap_or(0.0);
    let s = |v: &Value| v.as_str().unwrap_or("").to_string();
    let label = |v: &Value| v.get(1).and_then(Value::as_str).unwrap_or("").to_string();
    let t = &r["totals"];
    let span = match n(&r["days"]) {
        0 => "everything kept".to_string(),
        1 => "the last day".to_string(),
        d => format!("the last {d} days"),
    };
    let mut out = vec![
        format!(
            "Sturnus usage, {span} ({} to {}): views opened {} times, {} before the person ({} wide, {} on a phone); {} actions of the person; {} amail commands; {} sentences said to the bot.",
            s(&r["from"]),
            s(&r["to"]),
            n(&t["opened"]),
            hm(f(&t["secs"])),
            hm(f(&t["wide"])),
            hm(f(&t["phone"])),
            n(&t["actions"]),
            n(&t["amail"]),
            n(&t["bot"]),
        ),
        "Names and numbers only, counted and kept on this machine. A name a page or an action has: view NAME is a page of the deck (its address with every id taken out), action NAME/DO is POST /api/NAME with that do.".into(),
        String::new(),
        "Used the most (views and actions, by times):".into(),
    ];
    let rows = |v: &Value| v.as_array().cloned().unwrap_or_default();
    for x in rows(&r["most"]) {
        out.push(format!(
            "  {:<6}  {:<28} {:>6}   {}",
            s(&x["kind"]),
            s(&x["name"]),
            n(&x["times"]),
            label(&x["label"])
        ));
    }
    if rows(&r["most"]).is_empty() {
        out.push("  (nothing yet)".into());
    }
    out.push(String::new());
    out.push("Used the longest (views, by time before the person):".into());
    for x in rows(&r["longest"]) {
        out.push(format!(
            "  {:<36} {:>12}   {}",
            s(&x["name"]),
            hm(f(&x["secs"])),
            label(&x["label"])
        ));
    }
    if rows(&r["longest"]).is_empty() {
        out.push("  (nothing yet)".into());
    }
    out.push(String::new());
    out.push(format!(
        "Rarely or never used (opened or done {} times or fewer):",
        n(&r["rare_most"])
    ));
    for x in rows(&r["rare"]) {
        out.push(format!(
            "  {:<6}  {:<28} {:>6}   {}",
            s(&x["kind"]),
            s(&x["name"]),
            n(&x["times"]),
            label(&x["label"])
        ));
    }
    out.push(String::new());
    out.push("amail words sessions used (by times):".into());
    for x in rows(&r["amail"]) {
        out.push(format!(
            "  amail {:<28} {:>6}",
            s(&x["name"]).replace('/', " "),
            n(&x["times"])
        ));
    }
    if rows(&r["amail"]).is_empty() {
        out.push("  (none yet)".into());
    }
    let never: Vec<String> = rows(&r["amail_never"])
        .iter()
        .map(|x| s(x).replace('/', " "))
        .collect();
    if !never.is_empty() {
        out.push(format!("amail words never used: {}", never.join(", ")));
    }
    out.push(String::new());
    let bot: Vec<String> = rows(&r["bot"])
        .iter()
        .map(|x| format!("{} {}", label(&x["label"]).to_lowercase(), n(&x["times"])))
        .collect();
    out.push(if bot.is_empty() {
        "Said to the bot: nothing".into()
    } else {
        format!("Said to the bot, by how it ended: {}", bot.join(", "))
    });
    out.push(String::new());
    out.push("Time before the person, by day:".into());
    for x in rows(&r["daily"]) {
        if f(&x["secs"]) > 0.0 {
            out.push(format!("  {}  {:>12}", s(&x["day"]), hm(f(&x["secs"]))));
        }
    }
    out.join("\n")
}

// ---------- the part as a plugin ----------

/// What the part is made with beside what the kernel gives it: the deck's clock, the mail home (none: the one this
/// machine's programs come to, as the plugin loads), and where the agents' conversation files are (none: this
/// machine's, `spend::read::Sources::here`).
pub struct Parts {
    pub clock: Arc<dyn Fn() -> f64 + Send + Sync>,
    pub home: Option<std::path::PathBuf>,
    pub sources: Option<spend::read::Sources>,
}

impl Parts {
    /// On this machine.
    pub fn real() -> Parts {
        Parts {
            clock: Arc::new(sturnus_base::now),
            home: None,
            sources: None,
        }
    }
}

/// The plugin as the deck's built-in plugins are described (`sturnus_deck::builtins`).
pub fn builtin() -> sturnus_deck::builtins::Builtin {
    // (the part as last loaded: what the person's switch-off is said to)
    let last: Rc<std::cell::RefCell<Option<Usage>>> = Rc::default();
    let (made, off) = (last.clone(), last);
    sturnus_deck::builtins::Builtin {
        id: USAGE,
        name: ("使用统计", "Usage statistics"),
        about: (
            "统计 Sturnus 自己哪些页面、操作和 amail 命令用得多、用得久，在「简报」里给你看；从 agent 自己的对话文件里数出它们\
             用了多少 token、什么时候在干活，放在「统计」和「总览」里。会话也能查（amail usage）。\
             只记名字、次数和时间，不记内容；只存在这台机器上，不发到任何地方。关掉后不再统计，已经记下的留着。",
            "Counts which of Sturnus's own pages, actions and amail commands are used the most and the longest \
             (in Briefings); and from the agents' own conversation files, the tokens they used and when they were at \
             work (in Figures and in Overview). Sessions can ask for it too (amail usage). Names, numbers and times \
             only, never content; kept on this machine and sent nowhere. Switched off, nothing more is counted, and \
             what was counted stays.",
        ),
        routes: &[("GET", "/api/usage")],
        actions: &["usage"],
        views: &[],
        dos: DOS,
        files: &[
            ("usage.css", include_str!("../web/usage.css")),
            ("usage.js", include_str!("../web/usage.js")),
            ("active.css", include_str!("../web/active.css")),
            ("active.js", include_str!("../web/active.js")),
        ],
        blurb: "",
        help: cli::HELP,
        usual_on: true,
        plugin: Box::new(move || {
            let made = made.clone();
            plugin_made(Parts::real(), move |u| *made.borrow_mut() = Some(u.clone()))
        }),
        off: Some(Box::new(move || {
            if let Some(u) = off.borrow_mut().take() {
                // (its writes go on, on a thread of their own)
                drop(u.rest());
            }
        })),
    }
}

/// The part, provided as `usage` (`Arc<Usage>`), with its route, its action, its counter on the web's tables and its
/// loops. Its table is made in the record as it loads.
pub fn plugin(parts: Parts) -> Rc<dyn Plugin> {
    plugin_made(parts, |_| {})
}

/// `plugin`, with MADE told of the part each time the plugin loads.
pub fn plugin_made(parts: Parts, made: impl Fn(&Usage) + 'static) -> Rc<dyn Plugin> {
    plugin_fn(
        USAGE,
        Inject::new([api::STORE, api::WEB]),
        move |ctx, config| {
            let book = ctx.get::<Book>(api::STORE)?;
            let web = ctx.get::<Web>(api::WEB)?;
            let home = parts
                .home
                .clone()
                .unwrap_or_else(sturnus_base::paths::mail_home);
            let tables = web.clone();
            let mut part = Usage::new(
                book,
                parts.clock.clone(),
                home,
                Arc::new(move || tables.answered().1),
            )?;
            // (the built-in plugins registered, as the deck's part for them tells each one it loads)
            part.builtins = Arc::new(sturnus_deck::builtins::registered(&config));
            part.sources = parts.sources.clone().map(Arc::new);
            // (the deck's matters while they are loaded: a folder's project)
            api::late(ctx, api::MATTERS, &part.matters)?;
            // (and the agents' accounts: what is left of their allowance)
            api::late(ctx, api::ACCOUNTS, &part.accounts)?;
            made(&part);
            ctx.provide(USAGE, Arc::new(part.clone()))?;
            let p = part.clone();
            part::route_exact(
                ctx,
                &web,
                ORDER,
                "GET",
                "/api/usage",
                Arc::new(move |a| p.answer(a)),
            )?;
            let (p, w) = (part.clone(), web.clone());
            part::action(
                ctx,
                &web,
                USAGE,
                Arc::new(move |a| {
                    // (a browser is known by its sign-in, kept in memory only; else by where it came from)
                    let by = w.signed(a.req).unwrap_or_else(|| a.came.via.clone());
                    p.act(a, &by)
                }),
            )?;
            let p = part.clone();
            part::counter(ctx, &web, Arc::new(move |kind, name| p.count(kind, name)))?;
            let p = part.clone();
            part::looping(ctx, "usage", move || p.pass())?;
            let p = part.clone();
            part::looping(ctx, "usage-asked", move || p.asked_pass())?;
            let p = part.clone();
            part::looping(ctx, "usage-spend", move || p.spend_loop())?;
            // (a deck that ends keeps what it counted since the last pass, and when it was last seen running: after a pass
            // under way, which may have taken what was held and not written it yet)
            let p = part.clone();
            ctx.defer(move || {
                if p.is_off() {
                    return;
                }
                let _work = p.working_within(END_WAITS);
                if let Err(e) = p.flush() {
                    tracing::warn!("usage: what was counted could not be kept: {e:#}");
                }
                if let Err(e) = p.seen_until(p.now(), false) {
                    tracing::warn!("usage: when it was last seen running could not be kept: {e:#}");
                }
            })?;
            Ok(())
        },
    )
}
