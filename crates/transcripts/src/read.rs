//! A conversation file's end read: its last lines, a long picture's data taken out of them.

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom};
use std::sync::{LazyLock, Mutex};

use regex::bytes::Regex;
use serde_json::Value;

use crate::cursor::{cursor_lines, cursor_messages};
use crate::items::transcript_items;
use crate::py::{self, blank, dumps, eq, head, lock};

/// (path -> (the conversation's time when read, what its agent said last))
type Said = HashMap<String, (Value, Option<String>)>;
static SAID: LazyLock<Mutex<Said>> = LazyLock::new(Default::default);

pub(crate) fn forget() {
    lock(&SAID).clear();
}

/// What a conversation's agent said last (read again only when the conversation moved: AT is when it last did).
pub fn last_said(path: Option<&str>, at: &Value) -> Option<String> {
    let path = path.filter(|p| !p.is_empty())?;
    // (a file that is not there has no time either: read as nothing, not taken as read)
    if let Some((was, said)) = lock(&SAID).get(path)
        && eq(was, at)
    {
        return said.clone();
    }
    let items = transcript_items(path, 60);
    let said = items
        .iter()
        .rev()
        .find(|i| py::at(i, "who").as_str() == Some("assistant"))
        .map(|i| head(py::at(i, "text").as_str().unwrap_or(""), 1500).to_owned());
    lock(&SAID).insert(path.into(), (at.clone(), said.clone()));
    said
}

/// A conversation's last lines, about SIZE bytes of them (Cursor's: its chat's messages, as JSON lines).
pub fn lines_of(path: &str, size: usize) -> Vec<String> {
    if path.ends_with("/store.db") {
        return cursor_messages(path)
            .into_iter()
            .map(|d| dumps(&Value::Object(d)))
            .collect();
    }
    let lines = tail_lines(path, size, FURTHEST, LONGEST);
    if path.contains("/.cursor/projects/") {
        cursor_lines(&lines)
    } else {
        lines
    }
}

/// A picture inside a line: Claude Code's {"type":"image","source":{…,"data":"<base64>"}} and Codex's
/// {"type":"input_image", "image_url":"data:image/png;base64,<base64>"}.
pub(crate) static PIC_DATA: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?-u)("data":[ \t\n\r\x0b\x0c]*"|"image_url":[ \t\n\r\x0b\x0c]*"data:image/[A-Za-z0-9.+-]+;base64,)([A-Za-z0-9+/]{64,}={0,2})""#)
        .unwrap()
});
pub const PIC_TYPES: &[(&str, &str)] = &[
    ("png", "image/png"),
    ("jpeg", "image/jpeg"),
    ("gif", "image/gif"),
    ("webp", "image/webp"),
];
/// (of base64: more than that is not shown)
pub const PIC_MOST: i64 = 40 << 20;
/// (Claude Code's own bookkeeping)
pub(crate) static NOT_TALK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?-u)^\{"type":"(api-request|api-request-blob|session-owner|atis-latch|mode|permission-mode|last-prompt|ai-title|tools-used)""#)
        .unwrap()
});

/// How far back `tail_lines` reads at most, and the longest line it keeps (its defaults).
pub const FURTHEST: usize = 40_000_000;
pub const LONGEST: usize = 300_000;

/// The last lines of a file, about SIZE bytes of them, oldest first. A screenshot in a conversation weighs a megabyte
/// or more: a line that long has its inline data taken out (or is left out), so it neither crowds out the words around
/// it nor counts towards SIZE; for those, reading goes back as far as FURTHEST. (The Python's defaults: 400000,
/// 40000000, 300000.)
pub fn tail_lines(path: &str, size: usize, furthest: usize, longest: usize) -> Vec<String> {
    let mut kept: Vec<Vec<u8>> = vec![];
    let mut got = 0usize;
    let mut read = || -> io::Result<()> {
        let mut f = File::open(path)?;
        let mut pos = fs::metadata(path)?.len() as usize;
        let (mut seen, mut rest) = (0usize, Vec::new());
        while pos > 0 && got < size && seen < furthest {
            let n = (1 << 20).min(pos);
            pos -= n;
            seen += n;
            f.seek(SeekFrom::Start(pos as u64))?;
            let mut buf = Vec::with_capacity(n + rest.len());
            (&mut f).take(n as u64).read_to_end(&mut buf)?;
            buf.extend_from_slice(&rest);
            let mut parts: Vec<&[u8]> = buf.split(|b| *b == b'\n').collect();
            // (its start is in the part before)
            rest = if pos > 0 {
                parts.remove(0).to_vec()
            } else {
                Vec::new()
            };
            for line in parts.into_iter().rev() {
                if NOT_TALK.is_match(line) {
                    continue;
                }
                let line = if line.len() > longest {
                    PIC_DATA.replace_all(line, &b"${1}\""[..])
                } else {
                    line.into()
                };
                if !blank(&line) && line.len() <= longest {
                    got += line.len();
                    kept.push(line.into_owned());
                    if got >= size {
                        break;
                    }
                }
            }
        }
        Ok(())
    };
    if read().is_err() {
        return vec![];
    }
    kept.iter()
        .rev()
        .map(|l| String::from_utf8_lossy(l).into_owned())
        .collect()
}
