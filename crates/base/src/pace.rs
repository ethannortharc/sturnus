//! What the running program's own work costs: for each of its loops and each of its routes how often, how long and how
//! much of a processor. Names of the program's own and numbers, nothing else. The service writes them into a small file
//! of its state folder once a minute (`keep`): what a slow page or a warm machine is busy with can be read there.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use serde_json::{Map, Value, json};

#[derive(Clone, Copy, Default)]
struct Sum {
    times: u64,
    wall: f64,
    cpu: f64,
    most: f64,
    slow: [u64; SLOW.len()],
}

/// From how many seconds on one is counted as slow: it is felt, it is waited for, it is too long.
const SLOW: [f64; 3] = [0.05, 0.2, 1.0];

/// The most names that are kept.
const NAMES: usize = 500;

static WORK: Mutex<BTreeMap<String, Sum>> = Mutex::new(BTreeMap::new());
static SINCE: OnceLock<f64> = OnceLock::new();

/// One piece of work, from here until it is dropped, on the thread that does it.
pub struct Piece {
    name: String,
    wall: Instant,
    cpu: f64,
}

pub fn on(name: impl Into<String>) -> Piece {
    SINCE.get_or_init(crate::now);
    Piece {
        name: name.into(),
        wall: Instant::now(),
        cpu: thread_used(),
    }
}

impl Drop for Piece {
    fn drop(&mut self) {
        add(
            &self.name,
            self.wall.elapsed().as_secs_f64(),
            thread_used() - self.cpu,
        );
    }
}

/// The parts of a longer piece of work, one after another: each goes from the end of the one before to its own (`done`).
pub struct Parts {
    of: &'static str,
    wall: Instant,
    cpu: f64,
}

impl Parts {
    pub fn of(of: &'static str) -> Parts {
        SINCE.get_or_init(crate::now);
        Parts {
            of,
            wall: Instant::now(),
            cpu: thread_used(),
        }
    }

    pub fn done(&mut self, part: &str) {
        let cpu = thread_used();
        add(
            &format!("{}: {part}", self.of),
            self.wall.elapsed().as_secs_f64(),
            cpu - self.cpu,
        );
        (self.wall, self.cpu) = (Instant::now(), cpu);
    }
}

fn add(name: &str, wall: f64, cpu: f64) {
    let mut work = WORK.lock().unwrap_or_else(|e| e.into_inner());
    if !work.contains_key(name) {
        if work.len() >= NAMES {
            return;
        }
        work.insert(name.to_string(), Sum::default());
    }
    let Some(s) = work.get_mut(name) else { return };
    s.times += 1;
    s.wall += wall;
    s.cpu += cpu.max(0.0);
    s.most = s.most.max(wall);
    for (n, from) in s.slow.iter_mut().zip(SLOW) {
        *n += u64::from(wall >= from);
    }
}

/// The processor time this thread has used, in seconds.
fn thread_used() -> f64 {
    let mut t = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: clock_gettime writes one timespec, and nothing where it fails.
    unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut t) };
    t.tv_sec as f64 + t.tv_nsec as f64 / 1e9
}

/// The processor time in seconds, (its own, the system's for it), of this program or of those it ran and waited for.
fn used(who: libc::c_int) -> (f64, f64) {
    // SAFETY: a rusage is numbers only, so all zero is one; getrusage writes one of them.
    let r = unsafe {
        let mut r: libc::rusage = std::mem::zeroed();
        libc::getrusage(who, &mut r);
        r
    };
    let s = |t: libc::timeval| t.tv_sec as f64 + t.tv_usec as f64 / 1e6;
    (s(r.ru_utime), s(r.ru_stime))
}

/// All of it: since when, what the program and those it ran have used (seconds), and for each name `times`, `ms` in
/// all, `cpu` milliseconds of a processor, `most` for one, and how many took at least 50, 200 and 1000 ms (`slow`).
pub fn table() -> Value {
    let ms = |s: f64| (s * 1e4).round() / 10.0;
    let work = WORK.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let work: Map<String, Value> = work
        .into_iter()
        .map(|(name, s)| {
            let v = json!({"times": s.times, "ms": ms(s.wall), "cpu": ms(s.cpu), "most": ms(s.most), "slow": s.slow});
            (name, v)
        })
        .collect();
    let of = |who| {
        let (own, system) = used(who);
        json!([ms(own) / 1e3, ms(system) / 1e3])
    };
    json!({
        "since": SINCE.get(),
        "at": crate::now(),
        "used": of(libc::RUSAGE_SELF),
        "used_by_children": of(libc::RUSAGE_CHILDREN),
        "work": work,
    })
}

/// The table written to FILE.
pub fn keep(file: &Path) -> std::io::Result<()> {
    crate::put(file, &table(), false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    /// A processor kept busy for about MS milliseconds of its time.
    fn busy(ms: f64) {
        let from = thread_used();
        let mut n = 0u64;
        while (thread_used() - from) * 1e3 < ms {
            n = std::hint::black_box(n.wrapping_mul(31).wrapping_add(7));
        }
    }

    #[test]
    fn work_is_counted_by_its_name_with_its_time_and_a_wait_uses_no_processor() {
        let mut begun = 0.0;
        for _ in 0..2 {
            let _at = on("test: busy");
            begun = if begun == 0.0 { crate::now() } else { begun };
            busy(12.0);
        }
        {
            let _at = on(String::from("test: waiting"));
            std::thread::sleep(Duration::from_millis(60));
        }
        let mut parts = Parts::of("test: whole");
        busy(5.0);
        parts.done("one");
        parts.done("two");
        let t = table();
        let of = |name: &str, key: &str| t["work"][name][key].as_f64().unwrap();
        assert_eq!(of("test: busy", "times"), 2.0);
        assert!(of("test: busy", "cpu") >= 23.9 && of("test: busy", "ms") >= 23.9);
        assert!(of("test: waiting", "ms") >= 59.0 && of("test: waiting", "cpu") < 20.0);
        assert_eq!(t["work"]["test: waiting"]["slow"], json!([1, 0, 0]));
        assert!(of("test: waiting", "most") >= 59.0);
        assert!(of("test: whole: one", "cpu") >= 4.9 && of("test: whole: two", "cpu") < 4.0);
        assert!(t["since"].as_f64().unwrap() <= begun && begun <= t["at"].as_f64().unwrap());
        assert!(t["used"][0].as_f64().unwrap() > 0.02);
    }

    #[test]
    fn it_is_kept_whole_in_a_file() {
        drop(on("test: kept"));
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("pace.json");
        keep(&file).unwrap();
        let read = crate::get(&file).unwrap();
        assert_eq!(read["work"]["test: kept"]["times"], 1);
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }
}
