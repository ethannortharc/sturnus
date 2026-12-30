//! How much of the day the agents work (`docs/design/briefs/70-activity.md`): the third thing the plugin counts,
//! **time**, read from the same conversation files as the tokens (`spend`): when a turn began and ended, of each session
//! and each of its sub-agents. Of a line only its kind, its time, its session and its folder are taken; nothing it says.
//! Kept on this machine, sent nowhere; with the plugin switched off nothing is read.
//!
//! **The pass** goes with the tokens' (`Usage::spend_loop`): the same files, found and read the same way (`fresh`,
//! `read_lines`), no more than `spend::READ_MOST` bytes at a time, from places of its own (`store::marks`): on a machine
//! that has counted tokens for a while, theirs already stand at the files' ends.

pub mod person;
pub mod read;
pub mod report;
pub mod store;

use std::sync::atomic::Ordering;

use read::{Mark, Reader, Span};

use crate::spend::{Passed, Status, fresh, gone, read as files, so_far};
use crate::{KEEP_DAYS, Usage};

/// Bytes of a file that a clearing reads on to its end, at most.
const CLEAR_READS: u64 = 16 << 20;

/// A moment in milliseconds.
fn ms(secs: f64) -> i64 {
    (secs * 1000.0).round() as i64
}

impl Usage {
    /// How the reading stands.
    pub fn active_status(&self) -> Status {
        self.work
            .active
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    fn active_set(&self, f: impl FnOnce(&mut Status)) {
        f(&mut self.work.active.lock().unwrap_or_else(|e| e.into_inner()));
    }

    /// The page or a session asked for the figures now: the next pass comes on when the last one is more than
    /// `spend::ASKED_AFTER` seconds old.
    pub fn active_asked(&self) {
        let now = self.now();
        self.active_set(|s| s.asked = now);
    }

    /// One pass: what is new in the agents' files read for when they were at work. One at a time over a mail home,
    /// the tokens' among them; nothing while the plugin is switched off (looked at again before anything is written).
    pub fn active_pass(&self) -> anyhow::Result<Passed> {
        let _one = self.work.reading.lock().unwrap_or_else(|e| e.into_inner());
        let waits = || self.is_off() || self.work.resting.load(Ordering::SeqCst) > 0;
        if waits() {
            return Ok(Passed::default());
        }
        let now = self.now();
        let (from, first_day, cleared) = self.spend_from(now)?;
        let files_before = now - (KEEP_DAYS + 1) as f64 * 86400.0;
        let found = files::walk(&self.spend_sources(), files_before, files::FILES_MOST);
        let mut marks = store::marks(&self.book)?;
        let todo = fresh(&found, |path| marks.get(path).map(|m| &m.place));
        let mut reader = Reader::new(ms(from), ms(now + 86400.0));
        let (mut left, mut spans, mut changed) =
            (self.read_most, Vec::<Span>::new(), Vec::<Mark>::new());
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
            let mut m = marks.remove(&f.path).unwrap_or_else(|| Mark::new(f));
            let (got, n, end) = reader.read(&mut m, f, left);
            left = left.saturating_sub(n);
            passed.bytes += n;
            passed.files += 1;
            if end {
                (m.place.size, m.place.mtime) = (f.size, f.mtime);
            } else {
                // (stopped before its end: read on from there at the next pass)
                (m.place.size, m.place.mtime) = (0, 0.0);
                passed.behind = true;
            }
            passed.counted += got.len();
            spans.extend(got);
            changed.push(m);
        }
        let gone = gone(&found, marks.keys());
        let (bytes, of) = so_far(
            &found,
            changed.iter().chain(marks.values()).map(|m| &m.place),
        );
        let drop_now = self.active_status().dropped != first_day;
        let _work = self.working();
        // (switched off, or cleared, while this pass read: what it read is dropped)
        let still = crate::store::meta(&self.book, "cleared")?.unwrap_or_default() == cleared;
        if waits() || !still {
            passed.dropped = true;
            return Ok(passed);
        }
        store::write(
            &self.book,
            &store::Pass {
                spans: &spans,
                marks: &changed,
                gone: &gone,
                drop: drop_now.then_some((ms(files_before), files_before)),
                from,
                // (what the files hold is of the moment they were looked for)
                at: now,
                behind: passed.behind,
            },
        )?;
        self.active_set(|s| {
            s.at = now;
            s.behind = passed.behind;
            (s.bytes, s.of) = (bytes, of);
            if drop_now {
                s.dropped = first_day.clone();
            }
        });
        Ok(passed)
    }

    /// Every file as it stands at its end, for the hours to be cleared at NOW (`clear`): counting starts from there, and
    /// what was there is not read again. A turn known to go on goes on, and what is known to run in the background runs.
    pub(crate) fn active_ends(&self, now: f64) -> Vec<Mark> {
        let found = files::walk(
            &self.spend_sources(),
            now - (KEEP_DAYS + 1) as f64 * 86400.0,
            files::FILES_MOST,
        );
        let mut was = store::marks(&self.book).unwrap_or_default();
        let mut reader = Reader::new(ms(now), ms(now + 86400.0));
        found
            .iter()
            .map(|f| {
                // (what is known of its turn holds only when it was read to its end: what was written since the last
                // pass is read for that alone, and so is a file no pass has come to, where something of it may go on;
                // another file under the same name is begun as one never seen)
                let mut m = was
                    .remove(&f.path)
                    .filter(|m| (m.place.dev, m.place.ino) == (f.dev, f.ino))
                    .unwrap_or_else(|| Mark::new(f));
                let known = m.place.at > 0 || ms(now - f.mtime) <= read::RUN_MOST;
                if known && m.place.at < f.size && f.size - m.place.at <= CLEAR_READS {
                    reader.read(&mut m, f, CLEAR_READS);
                }
                if m.place.at != f.size {
                    (m.last, m.turn) = (0, read::Turn::Off);
                    m.runs.clear();
                }
                m.start = 0;
                m.idle.clear();
                files::begin(&mut m.place, f);
                let p = &mut m.place;
                (p.at, p.size, p.mtime) = (f.size, f.size, f.mtime);
                (p.dev, p.ino) = (f.dev, f.ino);
                m
            })
            .collect()
    }

    /// The hours were cleared at NOW, the files standing as MARKS say.
    pub(crate) fn active_cleared(&self, marks: &[Mark], now: f64) {
        let of = marks.iter().map(|m| m.place.size).sum();
        self.active_set(|s| (s.bytes, s.of, s.behind, s.at) = (of, of, false, now));
    }
}
