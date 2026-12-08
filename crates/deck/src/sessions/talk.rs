//! What the sessions said to each other: amail's mail, and Claude Code's own cross-session messages. (`sturnus`:
//! `class Talk`, 2886.)

use std::collections::{HashMap, HashSet, VecDeque};
use std::io::{Read, Seek, SeekFrom};
use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Value, json};
use sturnus_base::{now, py, py_len, py_slice};

use crate::util::Obj;

static RX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?s)<cross-session-message[^>]*?from-name="([^"]+)"[^>]*>(.*?)</cross-session-message>"#,
    )
    .unwrap()
});

/// (the messages of Claude Code's own that are kept: `deque(maxlen=400)`)
const NATIVE_MOST: usize = 400;

#[derive(Default)]
pub struct Talk {
    native: VecDeque<Obj>,
    /// A conversation file -> how far it was read.
    offsets: HashMap<String, u64>,
    /// (from, to, the first 80 characters): a message taken once.
    seen: HashSet<(String, String, String)>,
}

impl Talk {
    pub fn new() -> Talk {
        Talk::default()
    }

    /// What a Claude Code session's conversation file has gained since it was last read, looked through for the
    /// messages other sessions sent it (the last megabyte and a half of a file not read before).
    pub fn scan_claude(&mut self, name: &str, path: &str) -> std::io::Result<()> {
        let Ok(size) = std::fs::metadata(path).map(|m| m.len()) else {
            return Ok(());
        };
        let start = self
            .offsets
            .get(path)
            .copied()
            .unwrap_or_else(|| size.saturating_sub(1_500_000));
        if size <= start {
            self.offsets.insert(path.into(), size);
            return Ok(());
        }
        let mut bytes = Vec::new();
        let mut f = std::fs::File::open(path)?;
        f.seek(SeekFrom::Start(start))?;
        f.take(size - start).read_to_end(&mut bytes)?;
        let data = String::from_utf8_lossy(&bytes);
        // (`cut = data.rfind('\n') + 1`, counted in characters as the Python counts it, and added to a count of bytes:
        // after a line with other than ASCII in it the next reading begins a little early, and what is read twice is
        // known by `seen`)
        let whole = data.rfind('\n').map_or("", |i| &data[..=i]);
        self.offsets
            .insert(path.into(), start + py_len(whole) as u64);
        // (a line is what ends with '\n'. Fixed in 0.45.1: the Python cut with `splitlines()`, which breaks a line at
        // U+2028, U+2029 and U+0085 too, characters JSON allows raw in a string: a message holding one was lost)
        for line in whole.split('\n') {
            if !line.contains("cross-session-message") {
                continue;
            }
            let Ok(Value::Object(d)) = py::loads(line) else {
                continue;
            };
            let at = |o: &Obj, k: &str| o.get(k).cloned().unwrap_or(Value::Null);
            let content = match d.get("message") {
                Some(Value::Object(m)) => at(m, "content"),
                _ => Value::Null,
            };
            let (t, _) = sturnus_transcripts::text_of(&content);
            for m in RX.captures_iter(&t) {
                let (frm, body) = (&m[1], &m[2]);
                let key = (
                    frm.to_string(),
                    name.to_string(),
                    py_slice(body, 0, 80).to_string(),
                );
                if !self.seen.insert(key) {
                    continue;
                }
                // (the line's time, which is UTC; what is no time, now. Fixed in 0.45.1: the Python read it as local
                // time less `time.timezone`, an hour early while summer time is in force)
                let said = match d.get("timestamp") {
                    Some(Value::String(s)) if !s.is_empty() => {
                        py::strptime(py_slice(s, 0, 19), ':').map(|t| py::timegm(t) as f64)
                    }
                    _ => None,
                }
                .unwrap_or_else(now);
                if self.native.len() == NATIVE_MOST {
                    self.native.pop_front();
                }
                let Value::Object(row) = json!({
                    "key": format!("c:{frm}:{name}:{said:.0}:{}", py_len(body)),
                    "from": frm, "to": name, "text": py_slice(py::strip(body), 0, 1200), "at": said, "via": "claude",
                }) else {
                    unreachable!()
                };
                self.native.push_back(row);
            }
        }
        Ok(())
    }

    /// amail's letters, read or not.
    pub fn mail(&self) -> Vec<Obj> {
        let root = sturnus_mail::home().join("mail");
        let pattern = format!("{}/*/*/*.json", root.to_string_lossy());
        let mut out = Vec::new();
        for f in py::glob(&pattern) {
            let Some(Value::Object(m)) = sturnus_base::get(&f).filter(py::truthy) else {
                continue;
            };
            let at = |k: &str| m.get(k).cloned().unwrap_or(Value::Null);
            let id = if py::truthy(&at("id")) {
                py::py_str(&at("id"))
            } else {
                py::basename(&f)
            };
            let Value::Object(row) = json!({
                "key": format!("a:{id}"),
                "from": at("from"), "to": at("to"),
                "text": py_slice(&py::text(&at("text")), 0, 1200),
                "at": py::or(&at("at"), 0),
                "via": "amail",
                "unread": py::basename(&py::dirname(&f)) == "new",
            }) else {
                unreachable!()
            };
            out.push(row);
        }
        out
    }

    /// Both, the newest first, 300 at most.
    pub fn all(&self) -> Vec<Obj> {
        let mut items = self.mail();
        items.extend(self.native.iter().cloned());
        let at = |m: &Obj| py::num0(m.get("at").unwrap_or(&Value::Null));
        items.sort_by(|a, b| at(b).total_cmp(&at(a)));
        items.truncate(300);
        items
    }
}
