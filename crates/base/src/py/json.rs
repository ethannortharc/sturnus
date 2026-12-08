//! JSON as Python's `json` module writes and reads it.
//!
//! Written as `json.dumps` writes it: ", " and ": " between items (or what is asked for), an indent of lines when
//! asked, floats as Python's `repr` gives them, and text as it is or, with `ensure_ascii`, everything past ASCII as
//! \uXXXX (surrogate pairs above the first plane). Files both implementations leave and the answers agents read are
//! written to the character as the Python wrote them.
//!
//! Read as `json.loads` reads it (Python 3.9's C scanner), with its words when it cannot: JSONDecodeError with the
//! line, column and character it stopped at. A key given twice keeps its first place and its last value, as a dict
//! does; arrays and objects may lie some thousand deep. What a JSON value here cannot hold is read as near as it can
//! be: NaN and the infinities as None, an int too large for 64 bits as the float nearest it, and a `\ud800` that
//! stands alone (a character of Python's strings, not of Rust's) as U+FFFD or as nothing, as the caller says.

use anyhow::Result;
use serde_json::{Map, Number, Value};

use super::errors::{decode_error, raise};
use super::repr::float_repr;

// ---------- json.dumps ----------

/// How `json.dumps` is asked to write: `ensure_ascii`, `indent`, and the `separators` (between items, after a key).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Style {
    pub ascii: bool,
    pub indent: Option<usize>,
    pub item: &'static str,
    pub key: &'static str,
}

/// `json.dumps(v)`: ASCII only.
pub const ASCII: Style = Style {
    ascii: true,
    indent: None,
    item: ", ",
    key: ": ",
};
/// `json.dumps(v, ensure_ascii=False)`.
pub const TEXT: Style = Style {
    ascii: false,
    indent: None,
    item: ", ",
    key: ": ",
};
/// `json.dumps(v, ensure_ascii=False, indent=1)`.
pub const INDENT1: Style = Style {
    ascii: false,
    indent: Some(1),
    item: ",",
    key: ": ",
};
/// `json.dumps(v, ensure_ascii=False, indent=2)`: the agents' settings files.
pub const INDENT2: Style = Style {
    ascii: false,
    indent: Some(2),
    item: ",",
    key: ": ",
};
/// `json.dumps(v, separators=(',', ':'))`.
pub const COMPACT_ASCII: Style = Style {
    ascii: true,
    indent: None,
    item: ",",
    key: ":",
};

/// `ensure_ascii` alone: `json.dumps(v)` (true) or `json.dumps(v, ensure_ascii=False)` (false).
impl From<bool> for Style {
    fn from(ensure_ascii: bool) -> Style {
        if ensure_ascii { ASCII } else { TEXT }
    }
}

/// `json.dumps(v, …)`: STYLE is a `Style`, or `ensure_ascii` alone.
pub fn dumps(v: &Value, style: impl Into<Style>) -> String {
    let mut out = String::new();
    write(&mut out, v, style.into(), 0);
    out
}

/// What `json.dumps(v, sort_keys=True, …)` writes, as a value for `dumps`: every dict's keys in the order `sorted()`
/// puts them (by code point: the order of Rust's `str`), at every depth; lists keep theirs.
pub fn sort_keys(v: &Value) -> Value {
    match v {
        Value::Object(o) => {
            let mut keys: Vec<&String> = o.keys().collect();
            keys.sort();
            Value::Object(
                keys.into_iter()
                    .map(|k| (k.clone(), sort_keys(&o[k])))
                    .collect(),
            )
        }
        Value::Array(a) => Value::Array(a.iter().map(sort_keys).collect()),
        v => v.clone(),
    }
}

fn newline(out: &mut String, style: Style, level: usize) {
    if let Some(n) = style.indent {
        out.push('\n');
        out.push_str(&" ".repeat(n * level));
    }
}

fn write(out: &mut String, v: &Value, style: Style, level: usize) {
    match v {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Number(n) if n.is_f64() => {
            // (json writes float.__repr__, but its own words for what is no number)
            let f = n.as_f64().unwrap_or(0.0);
            out.push_str(&if f.is_nan() {
                "NaN".into()
            } else if f.is_infinite() {
                if f > 0.0 { "Infinity" } else { "-Infinity" }.into()
            } else {
                float_repr(f)
            });
        }
        Value::Number(n) => out.push_str(&n.to_string()),
        Value::String(s) => string(out, s, style.ascii),
        Value::Array(a) => {
            if a.is_empty() {
                out.push_str("[]");
                return;
            }
            out.push('[');
            newline(out, style, level + 1);
            for (i, x) in a.iter().enumerate() {
                if i > 0 {
                    out.push_str(style.item);
                    newline(out, style, level + 1);
                }
                write(out, x, style, level + 1);
            }
            newline(out, style, level);
            out.push(']');
        }
        Value::Object(o) => {
            if o.is_empty() {
                out.push_str("{}");
                return;
            }
            out.push('{');
            newline(out, style, level + 1);
            for (i, (k, x)) in o.iter().enumerate() {
                if i > 0 {
                    out.push_str(style.item);
                    newline(out, style, level + 1);
                }
                string(out, k, style.ascii);
                out.push_str(style.key);
                write(out, x, style, level + 1);
            }
            newline(out, style, level);
            out.push('}');
        }
    }
}

fn string(out: &mut String, s: &str, ascii: bool) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\x08' => out.push_str("\\b"),
            '\x0c' => out.push_str("\\f"),
            c if (c as u32) < 0x20 || (ascii && (c as u32) > 0x7e) => {
                let mut units = [0u16; 2];
                for u in c.encode_utf16(&mut units) {
                    out.push_str(&format!("\\u{u:04x}"));
                }
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

// ---------- json.loads, as Python 3.9's C scanner reads and refuses ----------

/// How deep arrays and objects may lie in one another before Python gives up (its recursion limit, 1000, less the
/// frames already in use when a report is read; the exact count depends on the caller's depth).
pub const JSON_DEPTH: usize = 985;

/// What a `\uXXXX` escape of a surrogate that stands alone (no pair) is read as: Python keeps it in its string; a
/// Rust string cannot hold it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lone {
    /// U+FFFD, the character put for one that cannot be had.
    Replace,
    /// Nothing, as the Python's `.encode('utf-8', 'ignore')` of the string leaves it.
    Drop,
}

enum Stop {
    /// (StopIteration: no value begins here)
    At(usize),
    Err(anyhow::Error),
}

/// JSONDecodeError: MSG at POS (a byte of DOC; Python counts characters), with its line and column.
fn json_error(msg: &str, doc: &str, pos: usize) -> anyhow::Error {
    let before = &doc.as_bytes()[..pos.min(doc.len())];
    let chars = |b: &[u8]| b.iter().filter(|c| (**c & 0xC0) != 0x80).count();
    let at = chars(before);
    let lineno = before.iter().filter(|c| **c == b'\n').count() + 1;
    let colno = match before.iter().rposition(|c| *c == b'\n') {
        Some(i) => at - chars(&before[..i]),
        None => at + 1,
    };
    raise(
        "JSONDecodeError",
        format!("{msg}: line {lineno} column {colno} (char {at})"),
    )
}

/// The text being read, as bytes: every byte that ends a run or a token is ASCII, so what lies between two of them is
/// whole characters, and a place is a byte that `json_error` counts back into characters.
struct Scanner<'a> {
    t: &'a str,
    s: &'a [u8],
    lone: Lone,
}

fn ws(c: u8) -> bool {
    matches!(c, b' ' | b'\t' | b'\n' | b'\r')
}

fn ascii_digit(c: Option<&u8>) -> bool {
    c.is_some_and(u8::is_ascii_digit)
}

/// Four hex digits at I, the value they make; None where there are not four.
fn hex4(s: &[u8], i: usize) -> Option<u32> {
    let h = s.get(i..i + 4)?;
    h.iter()
        .try_fold(0u32, |u, c| (*c as char).to_digit(16).map(|d| (u << 4) | d))
}

/// An array or an object being read: its items so far (and, of an object, the key of the value being read).
enum Open {
    Array(Vec<Value>),
    Object(Map<String, Value>, String),
}

impl Scanner<'_> {
    fn skip(&self, mut i: usize) -> usize {
        while i < self.s.len() && ws(self.s[i]) {
            i += 1;
        }
        i
    }

    fn at(&self, i: usize, word: &[u8]) -> bool {
        self.s.get(i..i + word.len()) == Some(word)
    }

    fn err(&self, msg: &str, pos: usize) -> Stop {
        Stop::Err(json_error(msg, self.t, pos))
    }

    /// An object's key from IDX (where its quote should be), and where its value begins.
    fn key(&self, idx: usize) -> Result<(String, usize), Stop> {
        if self.s.get(idx) != Some(&b'"') {
            return Err(self.err("Expecting property name enclosed in double quotes", idx));
        }
        let (key, next) = self.string(idx + 1)?;
        let idx = self.skip(next);
        if self.s.get(idx) != Some(&b':') {
            return Err(self.err("Expecting ':' delimiter", idx));
        }
        Ok((key, self.skip(idx + 1)))
    }

    /// `scan_once(s, idx)`: the value that begins at IDX and where it ends. (Gone through with a stack of its own,
    /// not by recursion: arrays in arrays a thousand deep must not run a thread out of its stack.)
    fn scan(&self, mut idx: usize) -> Result<(Value, usize), Stop> {
        let mut open: Vec<Open> = Vec::new();
        loop {
            let Some(&c) = self.s.get(idx) else {
                return Err(Stop::At(idx));
            };
            let (mut v, mut end) = match c {
                b'"' => self.string(idx + 1).map(|(s, e)| (Value::String(s), e))?,
                b'{' | b'[' => {
                    if open.len() >= JSON_DEPTH {
                        let what = if c == b'{' { "object" } else { "array" };
                        return Err(Stop::Err(raise(
                            "RecursionError",
                            format!(
                                "maximum recursion depth exceeded while decoding a JSON {what} from a unicode string"
                            ),
                        )));
                    }
                    let i = self.skip(idx + 1);
                    let close = if c == b'{' { b'}' } else { b']' };
                    if self.s.get(i) == Some(&close) {
                        let empty = if c == b'{' {
                            Value::Object(Map::new())
                        } else {
                            Value::Array(vec![])
                        };
                        (empty, i + 1)
                    } else if c == b'{' {
                        let (key, next) = self.key(i)?;
                        open.push(Open::Object(Map::new(), key));
                        idx = next;
                        continue;
                    } else {
                        open.push(Open::Array(vec![]));
                        idx = i;
                        continue;
                    }
                }
                b'n' if self.at(idx, b"null") => (Value::Null, idx + 4),
                b't' if self.at(idx, b"true") => (Value::Bool(true), idx + 4),
                b'f' if self.at(idx, b"false") => (Value::Bool(false), idx + 5),
                // (NaN and the infinities are floats to Python; a JSON value has no place for them: None)
                b'N' if self.at(idx, b"NaN") => (Value::Null, idx + 3),
                b'I' if self.at(idx, b"Infinity") => (Value::Null, idx + 8),
                b'-' if self.at(idx, b"-Infinity") => (Value::Null, idx + 9),
                _ => self.number(idx)?,
            };
            // (a value is read: it goes into what holds it, which may close in turn)
            loop {
                let i = self.skip(end);
                match open.last_mut() {
                    None => return Ok((v, end)),
                    Some(Open::Array(a)) => {
                        a.push(v);
                        if self.s.get(i) == Some(&b']') {
                            let Some(Open::Array(a)) = open.pop() else {
                                unreachable!()
                            };
                            (v, end) = (Value::Array(a), i + 1);
                            continue;
                        }
                        if self.s.get(i) != Some(&b',') {
                            return Err(self.err("Expecting ',' delimiter", i));
                        }
                        idx = self.skip(i + 1);
                    }
                    Some(Open::Object(m, key)) => {
                        m.insert(std::mem::take(key), v);
                        if self.s.get(i) == Some(&b'}') {
                            let Some(Open::Object(m, _)) = open.pop() else {
                                unreachable!()
                            };
                            (v, end) = (Value::Object(m), i + 1);
                            continue;
                        }
                        if self.s.get(i) != Some(&b',') {
                            return Err(self.err("Expecting ',' delimiter", i));
                        }
                        let (k, next) = self.key(self.skip(i + 1))?;
                        *key = k;
                        idx = next;
                    }
                }
                break;
            }
        }
    }

    fn number(&self, start: usize) -> Result<(Value, usize), Stop> {
        let s = self.s;
        let mut idx = start;
        if s[idx] == b'-' {
            idx += 1;
            if idx >= s.len() {
                return Err(Stop::At(start));
            }
        }
        if (b'1'..=b'9').contains(&s[idx]) {
            idx += 1;
            while ascii_digit(s.get(idx)) {
                idx += 1;
            }
        } else if s[idx] == b'0' {
            idx += 1;
        } else {
            return Err(Stop::At(start));
        }
        let mut float = false;
        if idx + 1 < s.len() && s[idx] == b'.' && ascii_digit(s.get(idx + 1)) {
            float = true;
            idx += 2;
            while ascii_digit(s.get(idx)) {
                idx += 1;
            }
        }
        if idx + 1 < s.len() && (s[idx] == b'e' || s[idx] == b'E') {
            let e = idx;
            idx += 1;
            if idx + 1 < s.len() && (s[idx] == b'-' || s[idx] == b'+') {
                idx += 1;
            }
            while ascii_digit(s.get(idx)) {
                idx += 1;
            }
            if ascii_digit(s.get(idx - 1)) {
                float = true;
            } else {
                idx = e;
            }
        }
        let text = &self.t[start..idx];
        let v = if float {
            text.parse::<f64>()
                .ok()
                .and_then(Number::from_f64)
                .map_or(Value::Null, Value::Number)
        } else if let Ok(i) = text.parse::<i64>() {
            Value::from(i)
        } else if let Ok(u) = text.parse::<u64>() {
            Value::from(u)
        } else {
            // (an int past what JSON's numbers hold here: as the float nearest it)
            text.parse::<f64>()
                .ok()
                .and_then(Number::from_f64)
                .map_or(Value::Null, Value::Number)
        };
        Ok((v, idx))
    }

    fn string(&self, mut end: usize) -> Result<(String, usize), Stop> {
        let s = self.s;
        let len = s.len();
        let begin = end - 1;
        let mut out = String::new();
        loop {
            // (the run up to the next quote or backslash: no control character in it)
            let mut next = end;
            while next < len && s[next] != b'"' && s[next] != b'\\' {
                if s[next] <= 0x1f {
                    return Err(self.err("Invalid control character at", next));
                }
                next += 1;
            }
            if next == len {
                return Err(self.err("Unterminated string starting at", begin));
            }
            out.push_str(&self.t[end..next]);
            let c = s[next];
            next += 1;
            if c == b'"' {
                end = next;
                break;
            }
            if next == len {
                return Err(self.err("Unterminated string starting at", begin));
            }
            let c = s[next];
            if c != b'u' {
                end = next + 1;
                out.push(match c {
                    b'"' => '"',
                    b'\\' => '\\',
                    b'/' => '/',
                    b'b' => '\x08',
                    b'f' => '\x0c',
                    b'n' => '\n',
                    b'r' => '\r',
                    b't' => '\t',
                    _ => return Err(self.err("Invalid \\escape", end - 2)),
                });
                continue;
            }
            // (four hex digits and something after them, or Python says this, at the 'u', whatever it found)
            next += 1;
            end = next + 4;
            let Some(mut u) = hex4(s, next).filter(|_| end < len) else {
                return Err(self.err("Invalid \\uXXXX escape", next - 1));
            };
            if (0xd800..=0xdbff).contains(&u) && self.at(end, b"\\u") {
                let Some(u2) = hex4(s, end + 2).filter(|_| end + 6 < len) else {
                    return Err(self.err("Invalid \\uXXXX escape", end + 1));
                };
                if (0xdc00..=0xdfff).contains(&u2) {
                    u = 0x10000 + (((u - 0xd800) << 10) | (u2 - 0xdc00));
                    end += 6;
                }
            }
            match (char::from_u32(u), self.lone) {
                (Some(c), _) => out.push(c),
                (None, Lone::Replace) => out.push('\u{fffd}'),
                (None, Lone::Drop) => {}
            }
        }
        Ok((out, end))
    }
}

/// The first value of S and where what follows it begins (past the white space after the value): the reading
/// `json.loads` does before it looks at what is left.
fn first(s: &str, lone: Lone) -> Result<(Value, usize)> {
    if s.starts_with('\u{feff}') {
        return Err(json_error(
            "Unexpected UTF-8 BOM (decode using utf-8-sig)",
            s,
            0,
        ));
    }
    let sc = Scanner {
        t: s,
        s: s.as_bytes(),
        lone,
    };
    let start = sc.skip(0);
    let (v, end) = match sc.scan(start) {
        Ok(got) => got,
        Err(Stop::At(i)) => return Err(json_error("Expecting value", s, i)),
        Err(Stop::Err(e)) => return Err(e),
    };
    Ok((v, sc.skip(end)))
}

/// `json.loads(s)`, a surrogate that stands alone read as LONE says.
pub fn loads_as(s: &str, lone: Lone) -> Result<Value> {
    let (v, end) = first(s, lone)?;
    if end != s.len() {
        return Err(json_error("Extra data", s, end));
    }
    Ok(v)
}

/// The first whole value of S, what follows it let go: `json.loads(s)` wherever that reads S or refuses it before
/// a value's end (in the same words), and where it would say "Extra data", the value before the extra
/// (`json.JSONDecoder().raw_decode(s.lstrip())[0]`). For a model's answer, which may go on after its JSON.
pub fn loads_first(s: &str) -> Result<Value> {
    first(s, Lone::Replace).map(|(v, _)| v)
}

/// (the most braces `loads_answer` tries a value at)
const ANSWER_STARTS: usize = 64;

/// A model's answer, which may have braces in the words before its JSON (`Use {branch} for the label. {…}`, `Here {}
/// is it: {…}`): the first whole object with at least one key that begins at a `{` of the text.
///
/// The braces are gone through from the first, at most 64 of them:
/// - one that no key follows (after it comes no `"`: `{branch}`, `{ x`) belongs to the words, and is passed over;
/// - an empty object (`{}`) is passed over too, and remembered: when nothing else is found, the answer is that (an
///   answer that is just `{}` is `{}`);
/// - **one that a key follows and that cannot be read is the answer, broken**: it is refused with its own error. No
///   object inside it or after it is taken for the answer (a list's item, in an answer cut short, would be).
///
/// When nothing was read, the error is the first try's, which is what `loads_first` says of a text that begins at its
/// first `{`. A text with no `{` is read as `loads_first` reads it. (Fixed in 0.45.1: the readers took the first
/// whole value from the first `{`, and so refused the first example and read the second as `{}`.)
pub fn loads_answer(s: &str) -> Result<Value> {
    answer_tried(s).0
}

/// `loads_answer`, and how many braces it tried.
fn answer_tried(s: &str) -> (Result<Value>, usize) {
    let (mut kept, mut tried, mut from): (Option<Result<Value>>, usize, usize) = (None, 0, 0);
    while tried < ANSWER_STARTS {
        let Some(i) = s[from..].find('{').map(|j| from + j) else {
            break;
        };
        tried += 1;
        match first(&s[i..], Lone::Replace) {
            Ok((Value::Object(o), _)) if !o.is_empty() => return (Ok(Value::Object(o)), tried),
            Ok((v, end)) => {
                if !matches!(kept, Some(Ok(_))) {
                    kept = Some(Ok(v));
                }
                from = i + end.max(1);
            }
            Err(e) => {
                let key_follows = s[i + 1..]
                    .trim_start_matches([' ', '\t', '\n', '\r'])
                    .starts_with('"');
                if key_follows {
                    return (Err(e), tried);
                }
                if kept.is_none() {
                    kept = Some(Err(e));
                }
                from = i + 1;
            }
        }
    }
    (kept.unwrap_or_else(|| loads_first(s)), tried)
}

/// `json.loads(s)`: Python's reading of JSON and its words when it cannot (a surrogate that stands alone read as
/// U+FFFD).
pub fn loads(s: &str) -> Result<Value> {
    loads_as(s, Lone::Replace)
}

/// `json.loads(b)` of bytes: a UTF-8 byte order mark passed over, as Python's reader does; bytes that are no UTF-8
/// raise UnicodeDecodeError. (Python would also read UTF-16 and UTF-32 it can tell by their zero bytes: nothing
/// here writes them.)
pub fn loads_bytes(b: &[u8]) -> Result<Value> {
    let b = b.strip_prefix(b"\xef\xbb\xbf").unwrap_or(b);
    match std::str::from_utf8(b) {
        Ok(s) => loads(s),
        Err(e) => Err(decode_error(b, &e)),
    }
}

#[cfg(test)]
mod tests {
    use super::{ASCII, COMPACT_ASCII, INDENT2, TEXT, answer_tried};
    use crate::py::*;
    use serde_json::json;

    #[test]
    fn the_first_whole_value_is_read_and_what_follows_it_let_go() {
        // (what `loads` reads, the same)
        for t in ["{\"a\": 1}", " [1, 2] \n", "3", "\"x\""] {
            assert_eq!(loads_first(t).unwrap(), loads(t).unwrap(), "{t}");
        }
        // (what `loads` refuses for what follows a value: the value)
        for (t, v) in [
            ("{\"a\": 1} and then {\"b\": 2}", json!({"a": 1})),
            (
                "{\"a\": {\"b\": \"}\"}}\n（格式：{a}）",
                json!({"a": {"b": "}"}}),
            ),
            ("1 2", json!(1)),
        ] {
            assert!(
                loads(t).unwrap_err().to_string().contains("Extra data"),
                "{t}"
            );
            assert_eq!(loads_first(t).unwrap(), v, "{t}");
        }
        // (what is refused before a value's end: in `loads`'s words)
        for t in ["", "{an example} {\"a\": 1}", "{\"a\": ", "\u{feff}{}"] {
            assert_eq!(
                loads_first(t).unwrap_err().to_string(),
                loads(t).unwrap_err().to_string(),
                "{t}"
            );
        }
    }

    #[test]
    fn a_model_s_answer_is_the_first_object_with_a_key_at_one_of_its_braces() {
        // (braces in the words before the JSON: `loads_first` refused the first, and read the second as `{}`)
        for (t, v) in [
            (
                "{branch} for the label. {\"verdict\": \"send\"}",
                json!({"verdict": "send"}),
            ),
            ("{} is it: {\"title\": \"x\"}", json!({"title": "x"})),
            ("{\"a\": {\"b\": 1}} {\"c\": 2}", json!({"a": {"b": 1}})),
            ("{\"a\": 1} and then {\"b\": 2}", json!({"a": 1})),
        ] {
            assert_eq!(loads_answer(t).unwrap(), v, "{t}");
        }
        // (none with a key: the first whole value that was read; an answer that is just `{}` is `{}`)
        for t in ["{}", "{} and {}", "{x} {} {", "{ }"] {
            assert_eq!(loads_answer(t).unwrap(), json!({}), "{t}");
        }
        // (none read: the first try's error, what `loads_first` says of a text that begins at its first brace)
        for t in ["{an example} {word}", "{", "{\"a\": 1", "{ x } and { y"] {
            assert_eq!(
                loads_answer(t).unwrap_err().to_string(),
                loads_first(t).unwrap_err().to_string(),
                "{t}"
            );
        }
    }

    /// What begins as an object (a key's quote after its brace) and cannot be read is the answer, broken: it is
    /// refused with its own error, and no object inside it or after it is taken for the answer.
    #[test]
    fn a_broken_answer_is_refused_and_nothing_inside_it_is_taken_for_it() {
        for (t, broken) in [
            // (cut short, with whole objects inside)
            ("{\"merge\": [{\"keep\": \"t-1\"}, {\"keep\": ", 0),
            // (a word that is no JSON after whole objects inside)
            ("{\"title\": \"x\", \"items\": [{\"k\": 1}], oops}", 0),
            // (a quote not escaped in a text, and a whole object after it)
            (
                "{\"title\": \"he said \"hi\"\", \"parts\": [{\"a\": 1}]}",
                0,
            ),
            ("{ \"a\": } and {\"b\": 1}", 0),
            // (words with braces before it: skipped, and the broken answer's error is its own)
            ("{an example} {\"a\": ", 13),
            ("{} is it: {\"title\": \"x", 10),
            ("{x} {} {\"a\": [{\"b\": 1}], }", 7),
        ] {
            assert_eq!(
                loads_answer(t).unwrap_err().to_string(),
                loads_first(&t[broken..]).unwrap_err().to_string(),
                "{t}"
            );
        }
        // (a brace among the words is passed over only when no key begins after it)
        assert_eq!(loads_answer("{ x } {\"b\": 1}").unwrap(), json!({"b": 1}));
    }

    #[test]
    fn a_model_s_answer_is_looked_for_at_64_braces_at_most() {
        let braces = "{".repeat(100_000);
        let (got, tried) = answer_tried(&braces);
        assert_eq!(tried, 64);
        assert_eq!(
            got.unwrap_err().to_string(),
            loads_first(&braces).unwrap_err().to_string()
        );
        // (the 64th brace is tried, the 65th is not)
        let at = |n: usize| format!("{}{{\"a\": 1}}", "{x".repeat(n - 1));
        assert_eq!(loads_answer(&at(64)).unwrap(), json!({"a": 1}));
        assert!(loads_answer(&at(65)).is_err());
        assert_eq!(answer_tried(&at(65)).1, 64);
    }

    /// `f'{type(e).__name__}: {e}'` of what was raised (`sturnus_store::py::shown` names SQLite's errors too).
    fn shown(e: &anyhow::Error) -> String {
        let r = e.downcast_ref::<Raised>().expect("raised");
        format!("{}: {}", r.kind, r.text)
    }

    #[test]
    fn json_is_written_as_json_dumps_writes_it() {
        let v = json!({"p": "/t/图.jsonl", "o": 12, "w": 1.0, "s": "a\"b\\c\n\t\u{7f}\u{1}🙂", "l": [], "d": {}, "n": null, "b": true});
        assert_eq!(
            dumps(&v, true),
            r#"{"p": "/t/\u56fe.jsonl", "o": 12, "w": 1.0, "s": "a\"b\\c\n\t\u007f\u0001\ud83d\ude42", "l": [], "d": {}, "n": null, "b": true}"#
        );
        assert_eq!(
            dumps(&v, false),
            "{\"p\": \"/t/图.jsonl\", \"o\": 12, \"w\": 1.0, \"s\": \"a\\\"b\\\\c\\n\\t\u{7f}\\u0001🙂\", \"l\": [], \"d\": {}, \"n\": null, \"b\": true}"
        );
    }

    #[test]
    fn keys_sorted_as_sort_keys_sorts_them() {
        // (python3 -c "import json; print(json.dumps({'b': 1, 'a': {'z': [{'y': 1, 'x': 2}], 'é': 0, 'Z': 0, '10': 0, '9': 0}}, sort_keys=True, ensure_ascii=False))")
        let v = json!({"b": 1, "a": {"z": [{"y": 1, "x": 2}], "é": 0, "Z": 0, "10": 0, "9": 0}});
        assert_eq!(
            dumps(&sort_keys(&v), false),
            r#"{"a": {"10": 0, "9": 0, "Z": 0, "z": [{"x": 2, "y": 1}], "é": 0}, "b": 1}"#
        );
        // (a key above the first plane sorts after one just below it, as code points do: 😀 is U+1F600, ｚ U+FF5A)
        let v = json!({"😀": 1, "ｚ": 2});
        assert_eq!(dumps(&sort_keys(&v), false), r#"{"ｚ": 2, "😀": 1}"#);
    }

    #[test]
    fn it_is_written_as_python_writes_it() {
        let v = json!({"id": "a1", "at": 1764812345.25, "n": 0, "to": ["x", "y"], "e": {}, "l": [], "t": "一\"\n\u{7f}😀", "z": null, "b": true});
        assert_eq!(
            dumps(&v, TEXT),
            "{\"id\": \"a1\", \"at\": 1764812345.25, \"n\": 0, \"to\": [\"x\", \"y\"], \"e\": {}, \"l\": [], \"t\": \"一\\\"\\n\u{7f}😀\", \"z\": null, \"b\": true}"
        );
        assert_eq!(
            dumps(&json!({"t": "一\u{7f}😀"}), ASCII),
            "{\"t\": \"\\u4e00\\u007f\\ud83d\\ude00\"}"
        );
        assert_eq!(
            dumps(&json!({"a": [1, {"b": 2.0}], "c": {}}), COMPACT_ASCII),
            "{\"a\":[1,{\"b\":2.0}],\"c\":{}}"
        );
        assert_eq!(
            dumps(
                &json!({"hooks": {"Stop": [{"hooks": []}]}, "x": 1}),
                INDENT2
            ),
            "{\n  \"hooks\": {\n    \"Stop\": [\n      {\n        \"hooks\": []\n      }\n    ]\n  },\n  \"x\": 1\n}"
        );
    }

    #[test]
    fn python_reads_it_back_the_same() {
        // (and writes it the same: what both implementations leave is one text)
        let v = json!({"a": "é\u{1}\u{2028}", "f": [0.1, 1e-7, 1e22, -3, 12345678901234567u64], "o": {"k": [true, null]}});
        for style in [ASCII, TEXT, INDENT2] {
            let ours = dumps(&v, style);
            let (ascii, indent) = (
                if style.ascii { "True" } else { "False" },
                style.indent.map(|n| n.to_string()).unwrap_or("None".into()),
            );
            let py = std::process::Command::new("python3")
                .args(["-c", &format!("import json,sys; v=json.loads(sys.stdin.read()); sys.stdout.write(json.dumps(v, ensure_ascii={ascii}, indent={indent}))")])
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::piped())
                .spawn();
            let Ok(mut py) = py else { return }; // (no Python here: nothing to compare with)
            use std::io::Write;
            py.stdin.take().unwrap().write_all(ours.as_bytes()).unwrap();
            let out = py.wait_with_output().unwrap();
            assert_eq!(String::from_utf8(out.stdout).unwrap(), ours);
        }
    }

    #[test]
    fn json_is_read_as_python_reads_it_and_refused_in_its_words() {
        let err = |s: &str| shown(&loads(s).unwrap_err());
        assert_eq!(
            err("[1,]"),
            "JSONDecodeError: Expecting value: line 1 column 4 (char 3)"
        );
        assert_eq!(
            err("{\"a\" 1}"),
            "JSONDecodeError: Expecting ':' delimiter: line 1 column 6 (char 5)"
        );
        assert_eq!(
            err("{\"a\":1,}"),
            "JSONDecodeError: Expecting property name enclosed in double quotes: line 1 column 8 (char 7)"
        );
        assert_eq!(
            err("\"\\u1234"),
            "JSONDecodeError: Invalid \\uXXXX escape: line 1 column 3 (char 2)"
        );
        assert_eq!(
            err("\"\\x\""),
            "JSONDecodeError: Invalid \\escape: line 1 column 2 (char 1)"
        );
        assert_eq!(
            err("\"a\u{1}\""),
            "JSONDecodeError: Invalid control character at: line 1 column 3 (char 2)"
        );
        assert_eq!(
            err("\"\\ud800\\u12\""),
            "JSONDecodeError: Invalid \\uXXXX escape: line 1 column 9 (char 8)"
        );
        assert_eq!(
            err("1e"),
            "JSONDecodeError: Extra data: line 1 column 2 (char 1)"
        );
        assert_eq!(
            err("[1e+]"),
            "JSONDecodeError: Expecting ',' delimiter: line 1 column 3 (char 2)"
        );
        assert_eq!(
            err("\"ab\\"),
            "JSONDecodeError: Unterminated string starting at: line 1 column 1 (char 0)"
        );
        assert_eq!(
            err("{\n \"a\":\n x}"),
            "JSONDecodeError: Expecting value: line 3 column 2 (char 9)"
        );
        assert_eq!(loads("\"\\ud800\\udc00\"").unwrap(), json!("\u{10000}"));
        assert_eq!(
            loads(" {\"a\": 1, \"b\": [1.5, -0, true, null], \"a\": 2} ").unwrap(),
            json!({"a": 2, "b": [1.5, 0, true, null]})
        );
        assert_eq!(loads("[NaN, -Infinity]").unwrap(), json!([null, null]));
        assert!(shown(&loads(&"[".repeat(2000)).unwrap_err()).starts_with("RecursionError: "));
    }
}
