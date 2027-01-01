//! What the agents' work costs (`docs/design/briefs/49-spend.md`): the second thing the plugin counts, **tokens**, read
//! from the agents' own conversation files (Claude Code's and Codex's), by day, agent, folder, session, model and
//! sub-agent; priced when asked for at the API's list price (`prices`), with the cache's hit rate. Of a line only its
//! usage figures, model, time, session and folder are taken; nothing it says. Kept on this machine, sent nowhere; with
//! the plugin switched off nothing is read. A day is one of the calendar here (`clock_day`), as the agents' hours have
//! it; what was counted before 0.72.0 is by days that began at four, as the deck's other counts do.
//!
//! **The pass.** A loop of its own (`Usage::spend_loop`, off the deck's loop as every loop of a part is) reads every
//! `PASS_EVERY` seconds, and when the page or a session asks and the last pass is more than `ASKED_AFTER` seconds old:
//! the files written within the days kept, newest first, each from where it was left up to its last whole line, no
//! more than `READ_MOST` bytes a pass. While more is left (the first pass on a machine with gigabytes of them) the
//! passes follow each other `BEHIND_REST` seconds apart, and what is answered says how far it has got. What a pass read
//! is written in one step under the plugin's lock, and dropped when the plugin was switched off or its counts cleared
//! while it read.
//!
//! **Where the files are.** Only these folders, each a folder of this user: Claude Code's `~/.claude`, the folder
//! `CLAUDE_CONFIG_DIR` names, and those the person lists in the settings (`plugins.usage.claude_dirs`); Codex's
//! `CODEX_HOME`, else `~/.codex`, and those listed in `plugins.usage.codex_dirs`. Never one that the record, a
//! session's path or a note of the status line names. `~` is the `HOME` the deck runs with: a trial deck with a home
//! of its own reads its own. (The deck makes no sign-in folders of its own: another sign-in's folder is one the person
//! made, and is read once it is listed.)

pub mod read;
pub mod report;
pub mod store;

use std::collections::{HashMap, HashSet};
use std::os::unix::fs::MetadataExt;
use std::path::PathBuf;
use std::sync::atomic::Ordering;

use serde_json::Value;

use read::{Answer, Found, Place, Reader, Sources};

use crate::prices::{Prices, Tokens};
use crate::{KEEP_DAYS, Usage, clock_day, days_before};

/// Seconds between passes.
pub const PASS_EVERY: f64 = 300.0;
/// Seconds a pass must be old for a question to bring the next one on.
pub const ASKED_AFTER: f64 = 60.0;
/// Bytes read in one pass, at most.
pub const READ_MOST: u64 = 512 << 20;
/// Seconds between passes while more is left to read.
pub const BEHIND_REST: f64 = 5.0;
/// Seconds between the loop's looks at whether a pass is due.
pub const LOOK: f64 = 2.0;

/// How the reading stands: when the last pass ended (the deck's clock; 0 none yet), when the page or a session last
/// asked, whether there was more to read than a pass reads, the bytes read of the files of the days kept and their
/// size, and the day before which the last drop dropped.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Status {
    pub at: f64,
    pub asked: f64,
    pub behind: bool,
    pub bytes: u64,
    pub of: u64,
    pub dropped: String,
}

impl Status {
    /// Whether a pass is due at NOW.
    pub fn due(&self, now: f64) -> bool {
        let since = now - self.at;
        self.at == 0.0
            || !(0.0..PASS_EVERY).contains(&since)
            || (self.behind && since >= BEHIND_REST)
            || (self.asked > self.at && since >= ASKED_AFTER)
    }

    /// Whether a session's question at NOW should have a pass first: the last one is old, and none has more to read (the
    /// loop goes on with that).
    pub fn old(&self, now: f64) -> bool {
        !self.behind && (self.at == 0.0 || now - self.at >= ASKED_AFTER)
    }
}

/// The files of FOUND that hold something new: what has changed since it was last read to its end, or is another file
/// under the same name, by the place PLACE_OF gives each. Newest first.
pub fn fresh<'f, 'p>(
    found: &'f [Found],
    place_of: impl Fn(&str) -> Option<&'p Place>,
) -> Vec<&'f Found> {
    let mut todo: Vec<&Found> = found
        .iter()
        .filter(|f| {
            place_of(&f.path).is_none_or(|p| {
                p.size != f.size
                    || p.mtime != f.mtime
                    || ((p.dev, p.ino) != (0, 0) && (p.dev, p.ino) != (f.dev, f.ino))
            })
        })
        .collect();
    todo.sort_by(|a, b| b.mtime.total_cmp(&a.mtime));
    todo
}

/// Those of the files KEPT whose files are gone, FOUND being the files there are of the days kept.
pub fn gone<'k>(found: &[Found], kept: impl Iterator<Item = &'k String>) -> Vec<String> {
    let paths: HashSet<&str> = found.iter().map(|f| f.path.as_str()).collect();
    kept.filter(|p| !paths.contains(p.as_str()))
        .filter(|p| {
            std::fs::symlink_metadata(p).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
        })
        .cloned()
        .collect()
}

/// How much of FOUND is read, by the PLACES they are read to: the bytes read, and the bytes there are.
pub fn so_far<'p>(found: &[Found], places: impl Iterator<Item = &'p Place>) -> (u64, u64) {
    let at: HashMap<&str, u64> = places.map(|p| (p.path.as_str(), p.at)).collect();
    let read = found
        .iter()
        .map(|f| at.get(f.path.as_str()).copied().unwrap_or(0).min(f.size))
        .sum();
    (read, found.iter().map(|f| f.size).sum())
}

/// What one pass did: the files read, the bytes read, the answers and requests counted, and whether more is left.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Passed {
    pub files: usize,
    pub bytes: u64,
    pub counted: usize,
    pub behind: bool,
    /// Dropped: the plugin was switched off, or its counts cleared, while it read.
    pub dropped: bool,
}

/// Folders listed in the settings for one agent, at most.
pub const LISTED_MOST: usize = 32;

impl Sources {
    /// Where the agents keep their conversations on this machine, as the deck runs (its `HOME`, `CLAUDE_CONFIG_DIR`,
    /// `CODEX_HOME`), with the folders the person lists in SETTINGS (`plugins.usage.claude_dirs`, `.codex_dirs`: each
    /// an absolute path, or one beginning with `~/`). Each once, as it really lies; none that is not there, not a
    /// folder of this user, or that this process may not look into.
    pub fn here(settings: &Value) -> Sources {
        let env = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
        let listed = |key: &str| -> Vec<PathBuf> {
            settings
                .get("plugins")
                .and_then(|p| p.get(crate::USAGE))
                .and_then(|u| u.get(key))
                .and_then(Value::as_array)
                .map(|l| {
                    l.iter()
                        .filter_map(Value::as_str)
                        .take(LISTED_MOST)
                        .filter_map(|d| match d.strip_prefix("~/") {
                            Some(rest) => Some(sturnus_base::paths::user(rest)),
                            None => d.starts_with('/').then(|| PathBuf::from(d)),
                        })
                        .collect()
                })
                .unwrap_or_default()
        };
        let mut claude = vec![sturnus_base::paths::user(".claude")];
        if let Some(d) = env("CLAUDE_CONFIG_DIR") {
            claude.push(PathBuf::from(d));
        }
        claude.extend(listed("claude_dirs"));
        let mut codex = vec![
            env("CODEX_HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| sturnus_base::paths::user(".codex")),
        ];
        codex.extend(listed("codex_dirs"));
        Sources {
            claude: real_folders(claude),
            codex: real_folders(codex),
        }
    }
}

fn me_uid() -> u32 {
    // SAFETY: geteuid cannot fail.
    unsafe { libc::geteuid() }
}

/// FOLDERS as they really lie (a root may be a link: that is the person's arrangement), each once: none that is not
/// absolute, not there, not a folder of this user, or shut to this process.
fn real_folders(folders: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    for f in folders {
        let s = f.to_string_lossy();
        if !f.is_absolute() || sturnus_base::paths::is_shut_real(&s) {
            continue;
        }
        if let Ok(r) = std::fs::canonicalize(&f)
            && std::fs::metadata(&r).is_ok_and(|m| m.is_dir() && m.uid() == me_uid())
            && !out.contains(&r)
        {
            out.push(r);
        }
    }
    out
}

impl Usage {
    /// How the reading stands.
    pub fn spend_status(&self) -> Status {
        self.work
            .spend
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    fn spend_set(&self, f: impl FnOnce(&mut Status)) {
        f(&mut self.work.spend.lock().unwrap_or_else(|e| e.into_inner()));
    }

    /// The page or a session asked for the figures now: the next pass comes on when the last one is more than
    /// `ASKED_AFTER` seconds old.
    pub fn spend_asked(&self) {
        let now = self.now();
        self.spend_set(|s| s.asked = now);
    }

    /// Where the files are read from: the test's, or this machine's (by the settings as they are saved).
    pub fn spend_sources(&self) -> Sources {
        match &self.sources {
            Some(s) => (**s).clone(),
            None => Sources::here(&sturnus_deck::config::config()),
        }
    }

    /// The loop's step: a pass when one is due, for the tokens and for when the agents were at work (`active`), each as
    /// its own last one stands. Nothing at all while the plugin is switched off. The seconds to rest.
    pub fn spend_loop(&self) -> f64 {
        if self.is_off() {
            return 30.0;
        }
        if self.spend_status().due(self.now())
            && let Err(e) = self.spend_pass()
        {
            tracing::warn!("usage: the agents' files could not be read: {e:#}");
        }
        if self.active_status().due(self.now())
            && let Err(e) = self.active_pass()
        {
            tracing::warn!("usage: the agents' files could not be read for their hours: {e:#}");
        }
        LOOK
    }

    /// The first moment counted: the days kept, and not before the counts were last cleared. And the first day kept.
    pub(crate) fn spend_from(&self, now: f64) -> anyhow::Result<(f64, String, String)> {
        let cleared = crate::store::meta(&self.book, "cleared")?.unwrap_or_default();
        let at = cleared
            .parse::<f64>()
            .ok()
            .filter(|c| c.is_finite())
            .unwrap_or(0.0);
        let first = days_before(&clock_day(now), KEEP_DAYS);
        Ok((
            (now - (KEEP_DAYS + 1) as f64 * 86400.0).max(at),
            first,
            cleared,
        ))
    }

    /// One pass: what is new in the agents' files read and counted. One at a time over a mail home; nothing while the
    /// plugin is switched off (looked at again before anything is written).
    pub fn spend_pass(&self) -> anyhow::Result<Passed> {
        let _one = self.work.reading.lock().unwrap_or_else(|e| e.into_inner());
        let waits = || self.is_off() || self.work.resting.load(Ordering::SeqCst) > 0;
        if waits() {
            return Ok(Passed::default());
        }
        let now = self.now();
        let (from, first_day, cleared) = self.spend_from(now)?;
        let prices = Prices::here();
        let sources = self.spend_sources();
        let found = read::walk(
            &sources,
            now - (KEEP_DAYS + 1) as f64 * 86400.0,
            read::FILES_MOST,
        );
        let mut places = store::places(&self.book)?;
        let todo = fresh(&found, |path| places.get(path));
        let mut reader = Reader::new(&prices, from, now + 86400.0);
        let (mut left, mut answers, mut changed) =
            (self.read_most, Vec::<Answer>::new(), Vec::new());
        let mut passed = Passed::default();
        for f in todo {
            // (switched off meanwhile: no more is read, and nothing of it is written)
            if waits() {
                passed.dropped = true;
                return Ok(passed);
            }
            if left == 0 {
                passed.behind = true;
                break;
            }
            let mut p = places.remove(&f.path).unwrap_or_else(|| Place::new(f));
            if let Some(meta) = f.meta()
                && p.sub == "sub"
            {
                p.sub = read::sub_kind(&meta);
            }
            let (got, n, end) = reader.read(&mut p, f, left);
            left = left.saturating_sub(n);
            passed.bytes += n;
            passed.files += 1;
            if end {
                (p.size, p.mtime) = (f.size, f.mtime);
            } else {
                // (stopped before its end: read on from there at the next pass)
                (p.size, p.mtime) = (0, 0.0);
                passed.behind = true;
            }
            answers.extend(got);
            changed.push(p);
        }
        // (an answer counted once, by its id, in whatever file it is seen again)
        let ids: Vec<i64> = answers.iter().filter_map(|a| a.id).collect();
        let known = store::known_ids(&self.book, &ids)?;
        let mut seen: HashSet<i64> = HashSet::new();
        let (mut rows, mut new_ids): (HashMap<read::Key, Tokens>, Vec<(i64, i64)>) =
            Default::default();
        for a in answers {
            // (a day before the days kept is not counted)
            if a.key.day < first_day {
                continue;
            }
            if let Some(h) = a.id {
                if known.contains(&h) || !seen.insert(h) {
                    continue;
                }
                new_ids.push((h, store::day_number(&a.key.day)));
            }
            passed.counted += 1;
            rows.entry(a.key).or_default().add(&a.t);
        }
        // (what is kept of a file that is gone, and of none of the days kept, goes)
        let gone = gone(&found, places.keys());
        let (bytes, of) = so_far(&found, changed.iter().chain(places.values()));
        let drop_now = self.spend_status().dropped != first_day;
        let _work = self.working();
        // (switched off, or cleared, while this pass read: what it read is dropped)
        let still = crate::store::meta(&self.book, "cleared")?.unwrap_or_default() == cleared;
        if waits() || !still {
            passed.dropped = true;
            return Ok(passed);
        }
        let files_before = now - (KEEP_DAYS + 1) as f64 * 86400.0;
        store::write(
            &self.book,
            &rows,
            &new_ids,
            &changed,
            &gone,
            drop_now.then_some((first_day.as_str(), files_before)),
        )?;
        let end = self.now();
        self.spend_set(|s| {
            s.at = end;
            s.behind = passed.behind;
            (s.bytes, s.of) = (bytes, of);
            if drop_now {
                s.dropped = first_day.clone();
            }
        });
        Ok(passed)
    }

    /// Every file's place at its end, for the counts of tokens to be cleared at NOW (`clear`): counting starts from
    /// there, and what was there is not read again.
    pub(crate) fn spend_ends(&self, now: f64) -> Vec<Place> {
        let found = read::walk(
            &self.spend_sources(),
            now - (KEEP_DAYS + 1) as f64 * 86400.0,
            read::FILES_MOST,
        );
        let mut was = store::places(&self.book).unwrap_or_default();
        found
            .iter()
            .map(|f| {
                // (another file under the same name is begun as one never seen)
                let mut p = was
                    .remove(&f.path)
                    .filter(|p| (p.dev, p.ino) == (0, 0) || (p.dev, p.ino) == (f.dev, f.ino))
                    .unwrap_or_else(|| Place::new(f));
                read::begin(&mut p, f);
                if let Some(meta) = f.meta()
                    && p.sub == "sub"
                {
                    p.sub = read::sub_kind(&meta);
                }
                // (a Codex thread's next request counts as itself, from no running total)
                (p.at, p.size, p.mtime, p.total) = (f.size, f.size, f.mtime, None);
                (p.dev, p.ino) = (f.dev, f.ino);
                p
            })
            .collect()
    }

    /// The counts of tokens were cleared, the files' places standing at PLACES.
    pub(crate) fn spend_cleared(&self, places: &[Place]) {
        let of = places.iter().map(|p| p.size).sum();
        self.spend_set(|s| (s.bytes, s.of, s.behind) = (of, of, false));
    }
}
