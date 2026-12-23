//! Who uses the machine: each process counted to the session it was started from, however many steps back, to Sturnus
//! itself, or else to its program by name.

use std::collections::{HashMap, HashSet};

use serde_json::{Value, json};

use super::sys::Proc;

/// Other programs named, at most; the rest are counted together.
pub const NAMED: usize = 12;
/// Characters of a program's name, at most.
const NAME_MOST: usize = 60;
/// Steps up from a process to the one that started it, at most.
const STEPS: usize = 64;

/// What some processes use together: memory in bytes, the processor's time since the look before in nanoseconds, how
/// many they are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sum {
    pub mem: u64,
    pub cpu: u64,
    pub n: u64,
}

impl Sum {
    fn add(&mut self, mem: u64, cpu: u64) {
        self.mem += mem;
        self.cpu += cpu;
        self.n += 1;
    }

    fn join(&mut self, o: &Sum) {
        self.mem += o.mem;
        self.cpu += o.cpu;
        self.n += o.n;
    }
}

/// The processes counted together.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Who {
    /// (the session's id, what it and all it started use), the one that holds the most memory first; one that is there
    /// only in a process it has in common with others last, with nothing (its `n` is 0)
    pub sessions: Vec<(String, Sum)>,
    pub own: Sum,
    /// (the program's name, …), the one that holds the most memory first, `NAMED` at most
    pub others: Vec<(String, Sum)>,
    pub more: Sum,
    /// whether a process there is at work for several sessions at once
    pub shared: bool,
}

/// A look at the processes: when, and the processor's time each had had by then (by `key`).
#[derive(Clone, Debug, Default)]
pub struct Look {
    pub at: f64,
    pub times: HashMap<(i64, u64), u64>,
}

/// The processes PROCS counted: SESSIONS are (a session's id, a process of its own; a session may have two), ME is the
/// deck's own process. A session started from another session's process counts as itself, and so does what it started.
/// A process several sessions name (the service Codex's sessions have in common) is no one's: it counts by its name
/// with all it started, since whose work it did cannot be told. BEFORE is the look before: a number used again is
/// another process, one begun since counts all the time it has had, and one that is older and was not seen then
/// counts none (on Linux, which tells a start to the second, one begun just after that look may count none either:
/// for this once).
pub fn who(procs: &[Proc], sessions: &[(String, i64)], me: i64, before: Option<&Look>) -> Who {
    let parent: HashMap<i64, i64> = procs.iter().map(|p| (p.pid, p.parent)).collect();
    let mut ids: Vec<&str> = Vec::new();
    let mut session: HashMap<i64, usize> = HashMap::new();
    let mut common: HashSet<i64> = HashSet::new();
    for (id, pid) in sessions {
        let i = ids.iter().position(|x| x == id).unwrap_or_else(|| {
            ids.push(id);
            ids.len() - 1
        });
        if *session.entry(*pid).or_insert(i) != i {
            common.insert(*pid);
        }
    }
    let name: HashMap<i64, &str> = procs
        .iter()
        .filter(|p| common.contains(&p.pid))
        .map(|p| (p.pid, p.name.as_str()))
        .collect();
    // (the sessions such a process, which is there, does the work of)
    let of_common: HashSet<&str> = sessions
        .iter()
        .filter(|(_, pid)| name.contains_key(pid))
        .map(|(id, _)| id.as_str())
        .collect();
    let mut by_session = vec![Sum::default(); ids.len()];
    let mut own = Sum::default();
    let mut by_name: HashMap<&str, Sum> = HashMap::new();
    for p in procs {
        let cpu = before.map_or(0, |b| match b.times.get(&key(p)) {
            Some(had) => p.cpu.saturating_sub(*had),
            None if p.began >= b.at => p.cpu,
            None => 0,
        });
        let mut at = p.pid;
        let (mut to, mut called) = (None, p.name.as_str());
        for _ in 0..STEPS {
            // (what it started is no one's either, also where the process itself was missed by this look)
            if common.contains(&at) {
                called = name.get(&at).copied().unwrap_or(called);
                break;
            }
            if let Some(&i) = session.get(&at) {
                to = Some(&mut by_session[i]);
                break;
            }
            if at == me {
                to = Some(&mut own);
                break;
            }
            match parent.get(&at) {
                Some(&up) if up > 1 && up != at => at = up,
                _ => break,
            }
        }
        to.unwrap_or_else(|| by_name.entry(called).or_default())
            .add(p.mem, cpu);
    }
    let mut sessions: Vec<(String, Sum)> = ids
        .iter()
        .zip(by_session)
        .filter(|(id, s)| s.n > 0 || of_common.contains(**id))
        .map(|(id, s)| (id.to_string(), s))
        .collect();
    let mut others: Vec<(String, Sum)> = by_name
        .into_iter()
        .map(|(n, s)| (n.chars().take(NAME_MOST).collect(), s))
        .collect();
    let most = |a: &(String, Sum), b: &(String, Sum)| b.1.mem.cmp(&a.1.mem).then(a.0.cmp(&b.0));
    sessions.sort_by(most);
    others.sort_by(most);
    let mut more = Sum::default();
    for (_, s) in others.split_off(others.len().min(NAMED)) {
        more.join(&s);
    }
    Who {
        sessions,
        own,
        others,
        more,
        shared: !name.is_empty(),
    }
}

/// What a process is known by from one look to the next: its number, and when it began (to the millisecond).
pub fn key(p: &Proc) -> (i64, u64) {
    (p.pid, (p.began * 1000.0).max(0.0) as u64)
}

impl Who {
    /// As the page is given it. SPAN is the processor's time there was since the look before (all its processors
    /// together, nanoseconds): None at the first look, when nothing can be said of the processor.
    pub fn json(&self, span: Option<f64>) -> Value {
        let one = |s: &Sum| {
            let cpu = span.map(|t| (s.cpu as f64 / t * 1000.0).round().clamp(0.0, 1000.0) / 10.0);
            json!({"mem": s.mem, "cpu": cpu, "n": s.n})
        };
        let named = |key: &str, l: &[(String, Sum)]| -> Vec<Value> {
            l.iter()
                .map(|(k, s)| {
                    let mut v = one(s);
                    v[key] = json!(k);
                    v
                })
                .collect()
        };
        json!({"sessions": named("id", &self.sessions), "self": one(&self.own),
               "others": named("name", &self.others), "more": one(&self.more), "shared": self.shared})
    }
}
