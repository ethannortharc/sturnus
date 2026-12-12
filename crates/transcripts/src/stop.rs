//! Whether a Codex thread's last turn ended on an error, as its conversation file says: the deck learns there why a
//! Codex turn ended when its service failed it (amail's `stops` says the error by our kinds).

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};

use crate::convs::stamp;
use crate::py::{Obj, at, loads_bytes};

/// How much of a conversation file's end is read for it.
pub const ERROR_TAIL: u64 = 256 * 1024;
/// The most lines looked at from the end.
const LINES_MOST: usize = 400;

/// The `event_msg` lines Codex writes after a turn's end that begin no turn (its tokens counted, the turn said to be
/// complete, a passing warning).
const AFTER: [&str; 6] = [
    "token_count",
    "task_complete",
    "turn_complete",
    "stream_error",
    "warning",
    "background_event",
];

/// The error a Codex thread's file at PATH says its last turn ended on: when (the line's time, else 0) and the
/// error's payload (`{"type": "error", "message", "codex_error_info"}`), when no turn began after it. Read from the
/// end of the file (`ERROR_TAIL`): the lines a turn's end leaves after it (`AFTER`), one cut short, one that is no
/// JSON or no object, are passed over; any other line (a turn's context, what was said or done) ends the look with
/// none. None when the file cannot be read.
pub fn codex_error(path: &str) -> Option<(f64, Obj)> {
    let mut f = File::open(path).ok()?;
    let size = f.metadata().ok()?.len();
    f.seek(SeekFrom::Start(size.saturating_sub(ERROR_TAIL)))
        .ok()?;
    let mut data = Vec::new();
    f.take(ERROR_TAIL).read_to_end(&mut data).ok()?;
    let lines: Vec<&[u8]> = data.split(|b| *b == b'\n').collect();
    // (a first line cut by where the reading began is no line)
    let whole = if size > ERROR_TAIL {
        &lines[1..]
    } else {
        &lines[..]
    };
    for l in whole.iter().rev().take(LINES_MOST) {
        if l.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        let Some(serde_json::Value::Object(d)) = loads_bytes(l) else {
            continue;
        };
        if at(&d, "type").as_str() != Some("event_msg") {
            return None;
        }
        let p = at(&d, "payload").as_object()?;
        match at(p, "type").as_str() {
            Some("error") => {
                let when = stamp(at(&d, "timestamp")).map_or(0.0, |t| t as f64);
                return Some((when, p.clone()));
            }
            Some(t) if AFTER.contains(&t) => continue,
            _ => return None,
        }
    }
    None
}
