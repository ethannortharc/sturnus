//! The prices the agents' tokens are reckoned at (`docs/design/briefs/49-spend.md`): the API's list prices, in US
//! dollars per million tokens, a row per model id prefix (the longest that matches wins), in a file that ships with the
//! program (`prices.json`, `sturnus.prices/1`). The person may lay a file of the same shape over it, `prices.json`
//! beside Sturnus's settings: its rows replace those with the same `match` and add the others, its `web_search` the
//! file's. A file of theirs that is not right is ignored as a whole, and said so (`Own::Wrong`).
//!
//! A row is for a model whose id is its `match`, or begins with it and goes on with one of `-`, `.`, `_`, `:`, `@`,
//! `[` (`claude-opus-5` is for `claude-opus-5-20261001`, not for `claude-opus-50`); the longest such row wins.
//!
//! A cost is reckoned when it is asked for, from the tokens kept and the prices of that moment: a corrected price
//! corrects the past too. Only which tier a request was in (`long`: its prompt over the row's `over`) is told as it is
//! counted, by the prices of that moment.
//!
//! Tokens are added saturating: no sum ever passes `MOST`.

use std::io::Read;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

/// The shape a price file says it has.
pub const FORMAT: &str = "sturnus.prices/1";
/// The prices that ship with the program.
pub const BUILT_IN: &str = include_str!("../prices.json");
/// The person's own file, beside the settings.
pub const OWN_FILE: &str = "prices.json";
/// Bytes of the person's file read, at most: past them it is not right.
pub const OWN_MOST: u64 = 1 << 20;
/// Characters of a row's `match`, at most.
pub const MATCH_MOST: usize = 80;
/// The most any count of tokens or requests is: a sum saturates there (in the record too), and never wraps.
pub const MOST: i64 = 1 << 62;

/// A + B, never past `MOST` (and never below 0).
pub fn plus(a: i64, b: i64) -> i64 {
    a.clamp(0, MOST).saturating_add(b.clamp(0, MOST)).min(MOST)
}

/// What the tokens of one tier are priced at (USD per million): input not from the cache, output, cache read, cache
/// write for 5 minutes and for an hour.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rates {
    pub input: f64,
    pub output: f64,
    pub read: f64,
    pub write: f64,
    pub write_1h: f64,
}

/// A row: the model id it is for (and the ids that go on from it at a boundary), its prices, the factor on a request
/// that ran fast, and the prices of a request whose prompt is over a number of tokens (at most `MOST`).
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub matches: String,
    pub base: Rates,
    pub fast: Option<f64>,
    pub long: Option<(u64, Rates)>,
}

/// What became of the person's own file.
#[derive(Clone, Debug, PartialEq)]
pub enum Own {
    /// There is none.
    None,
    /// Laid over the program's: when it says its prices are from, and how many rows it has.
    Laid { as_of: String, rows: usize },
    /// Not right, so ignored: why.
    Wrong(String),
}

/// The prices in force.
#[derive(Clone, Debug)]
pub struct Prices {
    pub as_of: String,
    pub sources: Vec<String>,
    pub web_search: f64,
    pub rows: Vec<Row>,
    pub own: Own,
}

/// Tokens of some requests: how many requests, input not from the cache, cache writes (5 minutes, 1 hour), cache read,
/// output, and web searches.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tokens {
    pub requests: i64,
    pub input: i64,
    pub write_5m: i64,
    pub write_1h: i64,
    pub read: i64,
    pub output: i64,
    pub searches: i64,
}

impl Tokens {
    /// O added, each count saturating at `MOST`.
    pub fn add(&mut self, o: &Tokens) {
        self.requests = plus(self.requests, o.requests);
        self.input = plus(self.input, o.input);
        self.write_5m = plus(self.write_5m, o.write_5m);
        self.write_1h = plus(self.write_1h, o.write_1h);
        self.read = plus(self.read, o.read);
        self.output = plus(self.output, o.output);
        self.searches = plus(self.searches, o.searches);
    }

    /// What was sent as prompt: input, cache writes and cache read (at most `MOST`).
    pub fn prompt(&self) -> i64 {
        plus(
            plus(plus(self.input, self.write_5m), self.write_1h),
            self.read,
        )
    }

    /// Prompt and output together (at most `MOST`): what lists are ordered by after their cost.
    pub fn all(&self) -> i64 {
        plus(self.prompt(), self.output)
    }

    /// The share of the prompt that came from the cache; None when nothing was sent.
    pub fn hit(&self) -> Option<f64> {
        let p = self.prompt();
        (p > 0).then(|| self.read as f64 / p as f64)
    }

    pub fn is_empty(&self) -> bool {
        *self == Tokens::default()
    }
}

/// A price: a finite number of 0 or more.
fn price(v: Option<&Value>, what: &str) -> Result<Option<f64>, String> {
    match v {
        None | Some(Value::Null) => Ok(None),
        Some(v) => match v.as_f64() {
            Some(n) if (0.0..1e6).contains(&n) => Ok(Some(n)),
            _ => Err(format!("{what} is no price")),
        },
    }
}

/// The rates of O: `in`, `out` and `read` must be there; `write` absent is as `in`, `write_1h` absent as `write`.
fn rates(o: &Map<String, Value>, at: &str) -> Result<Rates, String> {
    let need =
        |k: &str| price(o.get(k), &format!("{at}.{k}"))?.ok_or_else(|| format!("{at} has no {k}"));
    let (input, output, read) = (need("in")?, need("out")?, need("read")?);
    let write = price(o.get("write"), &format!("{at}.write"))?.unwrap_or(input);
    let write_1h = price(o.get("write_1h"), &format!("{at}.write_1h"))?.unwrap_or(write);
    Ok(Rates {
        input,
        output,
        read,
        write,
        write_1h,
    })
}

/// A row of a file, or why it is not one.
fn row(v: &Value, n: usize) -> Result<Row, String> {
    let at = format!("row {}", n + 1);
    let o = v.as_object().ok_or_else(|| format!("{at} is no object"))?;
    let matches = o
        .get("match")
        .and_then(Value::as_str)
        .filter(|m| !m.is_empty() && m.chars().count() <= MATCH_MOST)
        .ok_or_else(|| format!("{at} has no match"))?
        .to_string();
    let base = rates(o, &at)?;
    let fast = match o.get("fast") {
        None | Some(Value::Null) => None,
        Some(f) => match f.as_f64() {
            Some(f) if f.is_finite() && f > 0.0 && f <= 100.0 => Some(f),
            _ => return Err(format!("{at}.fast is no factor")),
        },
    };
    let long = match o.get("long") {
        None | Some(Value::Null) => None,
        Some(Value::Object(l)) => {
            // (a number past any count is taken as the most there is: clamped, never wrapped)
            let over = match l.get("over") {
                Some(v) => match (v.as_u64(), v.as_f64()) {
                    (Some(o), _) => Some(o.min(MOST as u64)),
                    (None, Some(f)) if f.is_finite() && f >= 1.0 => {
                        Some((f.min(MOST as f64)) as u64)
                    }
                    _ => None,
                },
                None => None,
            }
            .filter(|o| *o > 0)
            .ok_or_else(|| format!("{at}.long has no over"))?;
            Some((over, rates(l, &format!("{at}.long"))?))
        }
        Some(_) => return Err(format!("{at}.long is no object")),
    };
    Ok(Row {
        matches,
        base,
        fast,
        long,
    })
}

/// Whether a row whose `match` is M is for MODEL: MODEL is M, or goes on from it with one of `-`, `.`, `_`, `:`, `@`,
/// `[` (so `claude-opus-5` is for `claude-opus-5-20261001` and `claude-opus-5[1m]`, and not for `claude-opus-50`).
pub fn matches_at(model: &str, m: &str) -> bool {
    match model.strip_prefix(m) {
        Some("") => true,
        Some(rest) => matches!(rest.as_bytes()[0], b'-' | b'.' | b'_' | b':' | b'@' | b'['),
        None => false,
    }
}

/// What a price file says: when its prices are from, where from, what a web search costs, and its rows.
pub type Parsed = (String, Vec<String>, Option<f64>, Vec<Row>);

/// A price file read, or why it is not right.
pub fn parse(text: &str) -> Result<Parsed, String> {
    let v: Value = serde_json::from_str(text).map_err(|e| format!("it is no JSON: {e}"))?;
    let o = v.as_object().ok_or("it is no object")?;
    if o.get("format").and_then(Value::as_str) != Some(FORMAT) {
        return Err(format!("its format is not {FORMAT}"));
    }
    let as_of = o
        .get("as_of")
        .and_then(Value::as_str)
        .unwrap_or("")
        .chars()
        .take(40)
        .collect();
    let sources = o
        .get("sources")
        .and_then(Value::as_array)
        .map(|s| {
            s.iter()
                .filter_map(Value::as_str)
                .take(8)
                .map(|s| s.chars().take(200).collect())
                .collect()
        })
        .unwrap_or_default();
    let web = price(o.get("web_search"), "web_search")?;
    let list = o
        .get("rows")
        .and_then(Value::as_array)
        .ok_or("it has no rows")?;
    if list.len() > 1000 {
        return Err("it has more than 1000 rows".into());
    }
    let rows = list
        .iter()
        .enumerate()
        .map(|(n, r)| row(r, n))
        .collect::<Result<Vec<_>, _>>()?;
    Ok((as_of, sources, web, rows))
}

/// Where the person's own file is: beside the settings.
pub fn own_path() -> PathBuf {
    let conf = sturnus_base::paths::conf();
    conf.parent()
        .map(|d| d.join(OWN_FILE))
        .unwrap_or_else(|| PathBuf::from(OWN_FILE))
}

impl Prices {
    /// The program's own.
    pub fn built_in() -> Prices {
        let (as_of, sources, web, rows) =
            parse(BUILT_IN).expect("the prices that ship with the program are right");
        Prices {
            as_of,
            sources,
            web_search: web.unwrap_or(0.0),
            rows,
            own: Own::None,
        }
    }

    /// The program's own with the person's file at OWN laid over them, when there is one; one that is not right (or
    /// more than `OWN_MOST` bytes, or no plain file) is ignored, and said so. The file is opened once (without waiting
    /// on it), and what it is and how long are told from the file opened; no more than `OWN_MOST` bytes are read.
    pub fn with_own(own: &Path) -> Prices {
        let mut p = Prices::built_in();
        let file = match std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NONBLOCK | libc::O_CLOEXEC)
            .open(own)
        {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return p,
            Err(e) => {
                p.own = Own::Wrong(format!("it cannot be read: {e}"));
                return p;
            }
        };
        let m = match file.metadata() {
            Ok(m) => m,
            Err(e) => {
                p.own = Own::Wrong(format!("it cannot be read: {e}"));
                return p;
            }
        };
        if !m.is_file() {
            p.own = Own::Wrong("it is no file".into());
            return p;
        }
        let too_long = || Own::Wrong(format!("it is more than {} KB", OWN_MOST >> 10));
        if m.len() > OWN_MOST {
            p.own = too_long();
            return p;
        }
        let mut bytes = Vec::new();
        if let Err(e) = file.take(OWN_MOST + 1).read_to_end(&mut bytes) {
            p.own = Own::Wrong(format!("it cannot be read: {e}"));
            return p;
        }
        if bytes.len() as u64 > OWN_MOST {
            p.own = too_long();
            return p;
        }
        let Ok(text) = String::from_utf8(bytes) else {
            p.own = Own::Wrong("it is no text".into());
            return p;
        };
        match parse(&text) {
            Ok((as_of, _, web, rows)) => {
                let n = rows.len();
                for r in rows {
                    match p.rows.iter_mut().find(|x| x.matches == r.matches) {
                        Some(x) => *x = r,
                        None => p.rows.push(r),
                    }
                }
                if let Some(w) = web {
                    p.web_search = w;
                }
                p.own = Own::Laid { as_of, rows: n };
            }
            Err(why) => p.own = Own::Wrong(why),
        }
        p
    }

    /// The prices in force on this machine: the program's, with the person's file laid over them.
    pub fn here() -> Prices {
        Prices::with_own(&own_path())
    }

    /// The row for MODEL: of those whose `match` it is or goes on from at a boundary (`matches_at`), the longest.
    pub fn row(&self, model: &str) -> Option<&Row> {
        self.rows
            .iter()
            .filter(|r| matches_at(model, &r.matches))
            .max_by_key(|r| r.matches.len())
    }

    /// The tier a request of MODEL with a prompt of PROMPT tokens is in: `long` when its row has prices for prompts
    /// over a number of tokens and the prompt is over it, else ''.
    pub fn tier(&self, model: &str, prompt: i64) -> &'static str {
        match self.row(model).and_then(|r| r.long) {
            Some((over, _)) if prompt.max(0) as u64 > over => "long",
            _ => "",
        }
    }

    /// What tokens T of MODEL, in TIER and at SPEED, cost in US dollars; None when no row is for the model. Fast
    /// multiplies the tokens' price by the row's factor; a web search costs the file's `web_search`.
    pub fn cost(&self, model: &str, tier: &str, speed: &str, t: &Tokens) -> Option<f64> {
        let r = self.row(model)?;
        let rates = match (tier, r.long) {
            ("long", Some((_, l))) => l,
            _ => r.base,
        };
        let per = t.input as f64 * rates.input
            + t.write_5m as f64 * rates.write
            + t.write_1h as f64 * rates.write_1h
            + t.read as f64 * rates.read
            + t.output as f64 * rates.output;
        let fast = match (speed, r.fast) {
            ("fast", Some(f)) => f,
            _ => 1.0,
        };
        Some(per / 1e6 * fast + t.searches as f64 * self.web_search)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_program_s_prices_are_right_and_the_longest_prefix_wins() {
        let p = Prices::built_in();
        assert_eq!(p.as_of, "2026-12-11");
        assert_eq!(p.web_search, 0.01);
        assert_eq!(p.row("claude-fable-5-2").unwrap().base.input, 8.0);
        assert_eq!(
            p.row("claude-fable-5-2-20261201").unwrap().matches,
            "claude-fable-5-2"
        );
        assert_eq!(p.row("claude-fable-5").unwrap().base.read, 1.0);
        assert_eq!(p.row("claude-opus-5-5").unwrap().base.input, 4.0);
        assert_eq!(p.row("claude-opus-5-1").unwrap().matches, "claude-opus-5");
        assert!(p.row("gpt-4o").is_none());
        // (write absent: as in; write_1h absent: as write)
        let g = p.row("gpt-6.2-astra").unwrap();
        assert_eq!((g.base.write, g.base.write_1h), (8.0, 8.0));
        assert_eq!(g.long.unwrap().0, 272_000);
        assert_eq!(g.long.unwrap().1.write, 16.0);
    }

    #[test]
    fn a_cost_is_tokens_times_prices_with_fast_long_and_searches() {
        let p = Prices::built_in();
        let t = Tokens {
            requests: 1,
            input: 1_000_000,
            write_5m: 1_000_000,
            write_1h: 1_000_000,
            read: 1_000_000,
            output: 1_000_000,
            searches: 10,
        };
        let c = p.cost("claude-opus-5-5", "", "", &t).unwrap();
        assert!(
            (c - (4.0 + 5.0 + 8.0 + 0.2 + 20.0 + 0.1)).abs() < 1e-9,
            "{c}"
        );
        let f = p.cost("claude-opus-5-5", "", "fast", &t).unwrap();
        assert!((f - (2.0 * 37.2 + 0.1)).abs() < 1e-9, "{f}");
        // (a row with no fast factor: fast costs the same)
        let s = p.cost("claude-sonnet-5-5", "", "fast", &t).unwrap();
        assert_eq!(s, p.cost("claude-sonnet-5-5", "", "", &t).unwrap());
        // (the long tier only where the row has one)
        assert_eq!(p.tier("claude-haiku-5-5", 100_000), "");
        assert_eq!(p.tier("claude-haiku-5-5", 100_001), "long");
        assert_eq!(p.tier("claude-opus-5-5", 900_000), "");
        let l = p.cost("claude-haiku-5-5", "long", "", &t).unwrap();
        assert!(
            (l - (0.5 + 0.625 + 1.0 + 0.05 + 2.5 + 0.1)).abs() < 1e-9,
            "{l}"
        );
        assert_eq!(p.cost("no-such-model", "", "", &t), None);
    }

    #[test]
    fn a_wrong_file_says_why() {
        for (text, why) in [
            ("nope", "no JSON"),
            ("[]", "no object"),
            (r#"{"format": "x/1", "rows": []}"#, "format"),
            (r#"{"format": "sturnus.prices/1"}"#, "no rows"),
            (
                r#"{"format": "sturnus.prices/1", "rows": [{"match": "m", "in": 1, "out": -1, "read": 0}]}"#,
                "row 1.out",
            ),
            (
                r#"{"format": "sturnus.prices/1", "rows": [{"match": "m", "in": 1, "out": 1}]}"#,
                "no read",
            ),
            (
                r#"{"format": "sturnus.prices/1", "rows": [{"match": "", "in": 1, "out": 1, "read": 1}]}"#,
                "no match",
            ),
            (
                r#"{"format": "sturnus.prices/1", "rows": [{"match": "m", "in": 1, "out": 1, "read": 1, "long": {"in": 1}}]}"#,
                "no over",
            ),
        ] {
            let e = parse(text).unwrap_err();
            assert!(e.contains(why), "{text}: {e}");
        }
    }
}
