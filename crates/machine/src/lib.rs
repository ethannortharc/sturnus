//! Machine (`docs/design/briefs/65-machine.md`): what the machine the deck runs on is doing. The person's words: a tab
//! with "some statistics of this machine, such as memory and disk", which "must not take many resources itself", and
//! on the desk "a transparent animation in the background".
//!
//! **What is read.** Memory, the processor, the disk the person's home is on (`sys::reading`: a few system calls, no
//! program started, no folder walked), and, only when the page 「统计」 asks, the processes (`sys::procs`), counted to
//! the session each was started from (`who`).
//!
//! **What it costs.** The one loop takes a reading every `EVERY` seconds, for the lines over the last day; they are
//! kept in memory only and begin anew with the deck. Whoever asks is given a reading no older than `FRESH`, and the
//! processes no older than `WHO_FRESH`, however many pages ask.
//!
//! This crate is a **built-in plugin** of the deck (`sturnus_deck::builtins`): its route (`GET /api/machine`), its
//! loop, its page (`web/machine.js`, `web/machine.css`). It keeps no table, takes no action and brings no command to
//! `amail`.

pub mod routes;
pub mod sys;
pub mod who;

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};

use serde_json::{Value, json};

pub use routes::{Parts, builtin, plugin};
use sys::{Disk, Mem, Proc, Reading, Ticks};

/// The name the plugin is loaded under, and its id among the built-in plugins.
pub const MACHINE: &str = "machine";

/// Seconds between the loop's readings.
pub const EVERY: f64 = 30.0;
/// Seconds the lines go back.
pub const DAY: f64 = 86400.0;
/// Points a line is given to the page with, at most; one more for each break in it.
pub const POINTS: usize = 288;
/// Seconds within which a reading, or a look at the processes, is given again rather than taken anew.
pub const FRESH: f64 = 2.0;
pub const WHO_FRESH: f64 = 3.0;
/// The same after a look that had none before it to count the processor's time from: the next one comes sooner.
pub const WHO_SOON: f64 = 0.9;
/// Seconds after which a look at the processes is too old for the time since it to be shown as "now".
pub const WHO_OLD: f64 = 45.0;

/// The deck's clock, and what is looked at (a test gives its own).
pub type Clock = Arc<dyn Fn() -> f64 + Send + Sync>;
pub type Read = Arc<dyn Fn() -> Reading + Send + Sync>;
pub type Procs = Arc<dyn Fn() -> Vec<Proc> + Send + Sync>;
/// The sessions the deck shows: (id, a process of its own), one that has two twice.
pub type Sessions = Arc<dyn Fn() -> Vec<(String, i64)> + Send + Sync>;

/// A moment on the lines: when; the processor's share at work since the moment before (0 to 1; None where that is not
/// known); memory used and the disk's room left, in bytes; the processor's ticks by then.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub at: f64,
    pub cpu: Option<f64>,
    pub mem: u64,
    pub left: u64,
    pub ticks: Ticks,
}

#[derive(Default)]
struct Kept {
    /// the last reading, when it was taken, and the processor's share between it and the one before
    now: Option<(f64, Reading, Option<f64>)>,
    line: VecDeque<Point>,
}

/// The last look at the processes, and what the page was given of it.
type Seen = Option<(who::Look, Value)>;

/// The part.
#[derive(Clone)]
pub struct Machine {
    pub clock: Clock,
    pub read: Read,
    pub procs: Procs,
    pub sessions: Sessions,
    pub cores: usize,
    kept: Arc<Mutex<Kept>>,
    /// (a lock of its own: whoever asks for the figures alone does not wait for the processes to be gone through)
    seen: Arc<Mutex<Seen>>,
}

/// The processor's share at work between two looks (0 to 1). None where its time did not go forward: the same moment,
/// or a counter that began again.
pub fn share(before: Ticks, now: Ticks) -> Option<f64> {
    let all = now.all.checked_sub(before.all).filter(|a| *a > 0)?;
    let work = now.work.checked_sub(before.work)?;
    Some((work as f64 / all as f64).min(1.0))
}

/// How memory stands: 0 at ease, 1 tight, 2 very. As the system says where it does (macOS: much used is no trouble by
/// itself); else by what is left of it: under a tenth, under a twenty-fifth.
pub fn mem_level(m: &Mem) -> u8 {
    m.tight.unwrap_or_else(|| {
        let left = m.total.saturating_sub(m.used);
        match m.total {
            0 => 0,
            t if left * 25 < t => 2,
            t if left * 10 < t => 1,
            _ => 0,
        }
    })
}

/// How the disk stands: 0 enough, 1 little left (under 25 GB, or a tenth of a small one), 2 nearly none (under 8 GB,
/// or three hundredths of a small one).
pub fn disk_level(d: &Disk) -> u8 {
    const GB: u64 = 1_000_000_000;
    match d.total {
        0 => 0,
        t if d.left < (8 * GB).min(t / 100 * 3) => 2,
        t if d.left < (25 * GB).min(t / 10) => 1,
        _ => 0,
    }
}

impl Machine {
    pub fn new(clock: Clock, read: Read, procs: Procs, sessions: Sessions, cores: usize) -> Self {
        Machine {
            clock,
            read,
            procs,
            sessions,
            cores: cores.max(1),
            kept: Arc::default(),
            seen: Arc::default(),
        }
    }

    /// This machine, its disk the one HOME is on.
    pub fn real(home: PathBuf, clock: Clock, sessions: Sessions) -> Self {
        Self::new(
            clock,
            Arc::new(move || sys::reading(&home)),
            Arc::new(sys::procs),
            sessions,
            sys::cores(),
        )
    }

    fn kept(&self) -> MutexGuard<'_, Kept> {
        self.kept.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// A reading no older than `FRESH`, with the processor's share since the one before it.
    fn now(&self, k: &mut Kept) -> (f64, Reading, Option<f64>) {
        let at = (self.clock)();
        if let Some(n) = &k.now
            && (0.0..FRESH).contains(&(at - n.0))
        {
            return *n;
        }
        let r = (self.read)();
        let cpu = k
            .now
            .as_ref()
            .and_then(|(_, before, _)| share(before.ticks, r.ticks));
        k.now = Some((at, r, cpu));
        (at, r, cpu)
    }

    /// The loop's step: a point put to the line. Gives the seconds to rest.
    pub fn pass(&self) -> f64 {
        let mut k = self.kept();
        let (at, r, _) = self.now(&mut k);
        // (the machine's clock set back: what stands later than now is of no use)
        while k.line.back().is_some_and(|p| p.at >= at) {
            k.line.pop_back();
        }
        while k.line.front().is_some_and(|p| at - p.at > DAY) {
            k.line.pop_front();
        }
        // (a moment is the mean since the one before it: none where there is no such one near, as after a sleep)
        let cpu = k
            .line
            .back()
            .filter(|p| near(p, at))
            .and_then(|p| share(p.ticks, r.ticks));
        k.line.push_back(Point {
            at,
            cpu,
            mem: r.mem.used,
            left: r.disk.left,
            ticks: r.ticks,
        });
        EVERY
    }

    /// The machine as it stands, for the page. WHO: with the processes counted; LINE: with the lines over the day.
    pub fn view(&self, who: bool, line: bool) -> Value {
        let (now, lines) = {
            let mut k = self.kept();
            let now = self.now(&mut k);
            (now, line.then(|| points(&k.line, now.0)))
        };
        let (at, r, cpu) = now;
        let mut out = json!({
            "ok": true, "at": at,
            "cpu": {"share": cpu, "cores": self.cores, "load": r.load},
            "mem": {"total": r.mem.total, "used": r.mem.used, "level": mem_level(&r.mem),
                    "swap_used": r.mem.swap_used, "swap_total": r.mem.swap_total},
            "disk": {"total": r.disk.total, "left": r.disk.left, "level": disk_level(&r.disk)},
        });
        if let Some(points) = lines {
            out["line"] = json!({"points": points});
        }
        if who {
            out["who"] = self.who();
        }
        out
    }

    /// The processes counted (`who::who`), looked at no more often than every `WHO_FRESH` seconds (`WHO_SOON` after a
    /// first look). `soon`: nothing can
    /// be said of the processor yet, as there was no look a moment ago to count from: ask again shortly.
    fn who(&self) -> Value {
        let mut seen = self.seen.lock().unwrap_or_else(|e| e.into_inner());
        // (its own time, not that of the reading beside it, which may be `FRESH` old: a share is of the time between)
        let at = (self.clock)();
        if let Some((l, v)) = &*seen
            && (0.0..if v["soon"] == true {
                WHO_SOON
            } else {
                WHO_FRESH
            })
                .contains(&(at - l.at))
        {
            return v.clone();
        }
        let procs = (self.procs)();
        let before = seen
            .as_ref()
            .map(|(l, _)| l)
            .filter(|l| at > l.at && at - l.at <= WHO_OLD);
        let w = who::who(
            &procs,
            &(self.sessions)(),
            i64::from(std::process::id()),
            before,
        );
        let mut v = w.json(before.map(|l| (at - l.at) * self.cores as f64 * 1e9));
        v["soon"] = json!(before.is_none());
        let times = procs.iter().map(|p| (who::key(p), p.cpu)).collect();
        *seen = Some((who::Look { at, times }, v.clone()));
        v
    }
}

/// Whether what comes at AT goes on from P: no reading was missed between them but one or two.
fn near(p: &Point, at: f64) -> bool {
    at - p.at <= 3.0 * EVERY
}

/// The line as the page is given it at NOW, each point `[when, the processor's share, its most, memory used, disk
/// left]`: of the readings that fall to one point the mean, and the processor's most beside it. A sixth, 1, is on a
/// point that does not go on from the one before it: nothing was read between them (the machine asleep), and nothing
/// from before is mixed with what came after. `POINTS` of them for the whole time, and one more for each such break.
pub fn points(line: &VecDeque<Point>, now: f64) -> Vec<Value> {
    let all: Vec<Point> = line
        .iter()
        .filter(|p| p.at <= now && now - p.at <= DAY)
        .copied()
        .collect();
    let (Some(first), Some(last)) = (all.first(), all.last()) else {
        return Vec::new();
    };
    let step = ((last.at - first.at) / POINTS as f64).max(EVERY);
    let of = |p: &Point| (((p.at - first.at) / step) as usize).min(POINTS - 1);
    let mut before: Option<Point> = None;
    all.chunk_by(|a, b| of(a) == of(b) && near(a, b.at))
        .map(|c| {
            let last = c[c.len() - 1];
            let cpu: Vec<f64> = c.iter().filter_map(|p| p.cpu).collect();
            let mean = (!cpu.is_empty()).then(|| cpu.iter().sum::<f64>() / cpu.len() as f64);
            let most = cpu
                .iter()
                .copied()
                .fold(None, |m: Option<f64>, x| Some(m.map_or(x, |m| m.max(x))));
            let mem = c.iter().map(|p| p.mem as f64).sum::<f64>() / c.len() as f64;
            let r = |x: Option<f64>| x.map(|x| (x * 1000.0).round() / 1000.0);
            let anew = before.is_some_and(|b| !near(&b, c[0].at));
            before = Some(last);
            let mut point = json!([
                (last.at * 10.0).round() / 10.0,
                r(mean),
                r(most),
                mem.round() as u64,
                last.left
            ]);
            if anew {
                point.as_array_mut().unwrap().push(json!(1));
            }
            point
        })
        .collect()
}
