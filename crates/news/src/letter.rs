//! A newsletter's fields, their bounds, and how what the page sends is judged before anything is kept.
//!
//! What is kept is the newsletter as JSON (`Letter::json`), with any field this version does not know kept as it was
//! (`rest`), so that a newsletter written by a later version loses nothing here. Where its issues are sent (`send`,
//! `Sending`) is changed by its own action, signed in only: a newsletter saved from the page keeps it as it was.
//! What the record holds was judged on its way in; it is read again with the same bounds all the same (`Letter::of`),
//! as any session can write the record.

use serde_json::{Map, Value, json};
use sturnus_base::Lang;

use super::{Why, why};

/// Characters of a newsletter's or a topic's name; of a topic's line of what is wanted; of a line of search words;
/// of the person's words to the writer; of what the ratings taught.
pub const NAME_MOST: usize = 60;
pub const WANT_MOST: usize = 300;
pub const WORD_MOST: usize = 120;
pub const WISH_MOST: usize = 2000;
pub const LEARNED_MOST: usize = 800;
/// Lines of a topic's own search words, and of the deck's.
pub const WORDS_MOST: usize = 3;
pub const DECK_WORDS_MOST: usize = 2;
/// Fixed sources of a topic at most, and characters of the name of one.
pub const FEEDS_MOST: usize = 8;
pub const FEED_NAME_MOST: usize = 60;
/// Topics of a newsletter, at least and at most.
pub const TOPICS_LEAST: usize = 1;
pub const TOPICS_MOST: usize = 12;
/// Items of an issue, at least, at most and to begin with.
pub const SIZE_LEAST: usize = 3;
pub const SIZE_MOST: usize = 20;
pub const SIZE_USUAL: usize = 8;
/// How far a topic's weight goes either way (more / less).
pub const WEIGHT_MOST: i64 = 2;
/// Sites a newsletter blocks, at most, and characters of a site's name.
pub const BLOCKED_MOST: usize = 200;
pub const HOST_MOST: usize = 253;
/// The sources that are an agent's own search: Claude Code's and Codex's (any other source is a search service's id).
pub const CLAUDE: &str = "claude";
pub const CODEX: &str = "codex";
/// Characters of a model's name as the plugin's settings take one (`a_model_name`).
pub const MODEL_NAME_MOST: usize = 80;

/// Whether SOURCE is an agent's own search (`CLAUDE`, `CODEX`), not a search service's: no search file may have
/// either id.
pub fn agent_search(source: &str) -> bool {
    source == CLAUDE || source == CODEX
}

/// Whether S may name a model in the plugin's settings (Codex's, a search service's, a writer's at an address): one
/// line of 1 to `MODEL_NAME_MOST` characters, ASCII letters, digits and `. _ - / :` (`sonnet`, `gpt-5.2`,
/// `openai/gpt-5.2`, `vendor/model:variant`): nothing a command line, a TOML value or a request could take for more
/// than a name; and not beginning with `-`, which a command line reads as a switch.
pub fn a_model_name(s: &str) -> bool {
    !s.is_empty()
        && !s.starts_with('-')
        && s.len() <= MODEL_NAME_MOST
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-/:".contains(&b))
}
/// Recipients of a kind of sending at most; characters of an email address; digits of a number (E.164).
pub const RECIPIENTS_MOST: usize = 5;
pub const ADDRESS_MOST: usize = 254;
pub const DIGITS_LEAST: usize = 8;
pub const DIGITS_MOST: usize = 15;

/// One email address and nothing else: `ADDRESS_MOST` characters at most, exactly one `@` with something before it,
/// a dot after it (not at either end of what follows), and no white space, control character, comma, semicolon,
/// quote, angle bracket, backslash, parenthesis or colon (what would make two addresses of one, or a name and an
/// address). None for anything else.
pub fn an_address(a: &str) -> Option<String> {
    let a = a.trim();
    let (local, domain) = a.split_once('@')?;
    let bad = |c: char| {
        c.is_whitespace()
            || c.is_control()
            || sturnus_base::text::unseen(c)
            || ",;\"'`<>\\():".contains(c)
    };
    (a.len() <= ADDRESS_MOST
        && !local.is_empty()
        && !domain.contains('@')
        && domain.contains('.')
        && !domain.starts_with('.')
        && !domain.ends_with('.')
        && !domain.contains("..")
        && !a.chars().any(bad))
    .then(|| a.to_string())
}

/// One number in E.164: `+`, then `DIGITS_LEAST` to `DIGITS_MOST` digits (spaces and `-` typed between them taken
/// out). None for anything else.
pub fn a_number(n: &str) -> Option<String> {
    let n: String = n
        .trim()
        .chars()
        .filter(|c| *c != ' ' && *c != '-')
        .collect();
    let digits = n.strip_prefix('+')?;
    ((DIGITS_LEAST..=DIGITS_MOST).contains(&digits.len())
        && digits.bytes().all(|b| b.is_ascii_digit()))
    .then_some(n)
}

/// A recipient of KIND (`email`: an address, `sms`: a number) as it is kept; None for anything else.
pub fn a_recipient(kind: &str, r: &str) -> Option<String> {
    match kind {
        "email" => an_address(r),
        "sms" => a_number(r),
        _ => None,
    }
}

/// Where one kind of a newsletter's sending goes: the send service's id ('' none) and the recipients.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Way {
    pub service: String,
    pub to: Vec<String>,
}

impl Way {
    fn json(&self) -> Value {
        json!({"service": self.service, "to": self.to})
    }

    /// The way of KIND as the record holds it (V), read with the same bounds as on its way in.
    fn of(v: Option<&Value>, kind: &str) -> Way {
        let o = v.and_then(Value::as_object);
        let service = o
            .and_then(|o| o.get("service"))
            .and_then(Value::as_str)
            .filter(|s| a_service_id(s))
            .unwrap_or("")
            .to_string();
        let mut to: Vec<String> = vec![];
        for r in o
            .and_then(|o| o.get("to"))
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .filter_map(|r| a_recipient(kind, r))
        {
            if !to.contains(&r) && to.len() < RECIPIENTS_MOST {
                to.push(r);
            }
        }
        Way { service, to }
    }

    /// Whether it is set: a service, and a recipient at least.
    pub fn set(&self) -> bool {
        !self.service.is_empty() && !self.to.is_empty()
    }
}

/// Where and when a newsletter's issues are sent: by email and by SMS (a service and up to `RECIPIENTS_MOST`
/// recipients each); when (`off`, to begin with; `clock`, as soon as an issue is made by the clock; `hand`, only by
/// 「发送这一期」); whether the link back to the issue on the deck goes in; and when it was last set (the clock sends
/// only an issue made after it).
#[derive(Clone, Debug, PartialEq)]
pub struct Sending {
    pub email: Way,
    pub sms: Way,
    pub when: String,
    pub link: bool,
    pub at: f64,
}

impl Default for Sending {
    fn default() -> Sending {
        Sending {
            email: Way::default(),
            sms: Way::default(),
            when: "off".into(),
            link: false,
            at: 0.0,
        }
    }
}

impl Sending {
    pub fn json(&self) -> Value {
        json!({"email": self.email.json(), "sms": self.sms.json(), "when": self.when, "link": self.link,
               "at": self.at})
    }

    /// The sending as the record holds it (V), read with the same bounds as on its way in.
    pub fn of(v: &Value) -> Sending {
        let when = v.get("when").and_then(Value::as_str).unwrap_or("off");
        Sending {
            email: Way::of(v.get("email"), "email"),
            sms: Way::of(v.get("sms"), "sms"),
            when: if ["clock", "hand"].contains(&when) {
                when.to_string()
            } else {
                "off".into()
            },
            link: v.get("link") == Some(&Value::Bool(true)),
            at: v
                .get("at")
                .and_then(Value::as_f64)
                .filter(|t| t.is_finite())
                .unwrap_or(0.0),
        }
    }

    /// The kinds set (a service and a recipient at least), email first.
    pub fn kinds(&self) -> Vec<(&'static str, &Way)> {
        [("email", &self.email), ("sms", &self.sms)]
            .into_iter()
            .filter(|(_, w)| w.set())
            .collect()
    }

    /// The way of KIND.
    pub fn way(&self, kind: &str) -> &Way {
        if kind == "sms" {
            &self.sms
        } else {
            &self.email
        }
    }

    /// Whether issues are sent at all: not `off`, and a kind set.
    pub fn on(&self) -> bool {
        self.when != "off" && !self.kinds().is_empty()
    }

    /// The sending as a reader not signed in is given it: that it is set, and how many recipients, nothing more.
    pub fn counted(&self) -> Value {
        json!({"on": self.on(), "when": self.when, "email": if self.email.set() { self.email.to.len() } else { 0 },
               "sms": if self.sms.set() { self.sms.to.len() } else { 0 }})
    }
}

/// When a newsletter is made: every day at a time (minutes of the day, by this machine's clock), every week on some
/// days (1 Monday … 7 Sunday) at a time, or by hand only.
#[derive(Clone, Debug, PartialEq)]
pub enum When {
    Day { at: u32 },
    Week { days: Vec<u32>, at: u32 },
    Hand,
}

impl When {
    pub fn kind(&self) -> &'static str {
        match self {
            When::Day { .. } => "day",
            When::Week { .. } => "week",
            When::Hand => "hand",
        }
    }

    pub fn json(&self) -> Value {
        match self {
            When::Day { at } => json!({"kind": "day", "at": clock_text(*at)}),
            When::Week { days, at } => json!({"kind": "week", "days": days, "at": clock_text(*at)}),
            When::Hand => json!({"kind": "hand"}),
        }
    }
}

/// A fixed source of a topic (`feed`): a feed read on every run, by its address, and the name it goes by.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FeedAt {
    pub url: String,
    pub name: String,
}

/// U as the address of a feed: a whole http(s) address the deck's own fetch reads (`fetch::address`). None for anything
/// else.
pub fn feed_address(u: &str) -> Option<String> {
    let u = sturnus_publish::a_link(u.trim())?;
    super::fetch::address(&u).is_some().then_some(u)
}

/// The name a feed at URL goes by: NAME, or the site's where NAME is none or an address itself (some feeds give theirs as
/// the title). Names are told to readers who are not signed in, addresses, which may hold a key, are not.
pub fn feed_name(name: &str, url: &str) -> String {
    let name = name.trim();
    let spaced = name.contains(char::is_whitespace);
    let address = name.contains("://")
        || name.starts_with('/')
        || (!spaced && name.contains('.') && name.contains(['/', '?']));
    if name.is_empty() || address {
        super::make::host_of_url(url).unwrap_or_default()
    } else {
        name.to_string()
    }
}

/// The fixed sources V holds, each once (by its address made comparable), and whether all of it was taken: an address
/// that is none, a name too long, or more than `FEEDS_MOST` is not.
fn feeds_of(v: Option<&Value>) -> (Vec<FeedAt>, bool) {
    let mut out: Vec<FeedAt> = vec![];
    let mut keys: Vec<Option<String>> = vec![];
    let mut whole = true;
    for f in v.and_then(Value::as_array).into_iter().flatten() {
        let url = f.get("url").and_then(Value::as_str).and_then(feed_address);
        let name = line(f.get("name"), FEED_NAME_MOST);
        let (Some(url), Some(name)) = (url, name) else {
            whole = false;
            continue;
        };
        let key = super::make::comparable(&url);
        if keys.contains(&key) {
            continue;
        }
        if out.len() >= FEEDS_MOST {
            whole = false;
            break;
        }
        let name = feed_name(&name, &url);
        keys.push(key);
        out.push(FeedAt { url, name });
    }
    (out, whole)
}

/// One topic a newsletter follows.
#[derive(Clone, Debug, PartialEq)]
pub struct Topic {
    /// `t-` and eight hex digits.
    pub id: String,
    pub name: String,
    /// What is wanted of it, in a line.
    pub want: String,
    /// Search words of the person's own, a line each; none: the deck's are used.
    pub words: Vec<String>,
    /// The search words the deck wrote for it (`make`), and what they were written for (`words_key` of the name and
    /// the line then): kept until either changes.
    pub deck_words: Vec<String>,
    pub deck_for: String,
    /// Its fixed sources, read on every run beside the search.
    pub feeds: Vec<FeedAt>,
    pub on: bool,
    /// More (up to +2) or less (down to −2), as the person moved it.
    pub weight: i64,
}

impl Topic {
    /// The search words a run uses: the person's own, else the deck's while they are of this name and line.
    pub fn search_words(&self) -> Vec<String> {
        if !self.words.is_empty() {
            return self.words.clone();
        }
        if self.deck_for == words_key(&self.name, &self.want) {
            return self.deck_words.clone();
        }
        vec![]
    }

    /// Whether the deck has to write its words for it before a search: none of the person's, and none of the deck's
    /// for what it is now.
    pub fn needs_words(&self) -> bool {
        self.search_words().is_empty()
    }

    pub fn json(&self) -> Value {
        json!({"id": self.id, "name": self.name, "want": self.want, "words": self.words,
               "deck_words": self.deck_words, "deck_for": self.deck_for,
               "feeds": self.feeds.iter().map(|f| json!({"url": f.url, "name": f.name})).collect::<Vec<_>>(),
               "on": self.on, "weight": self.weight})
    }
}

/// What the deck's words for a topic were written for: its name and its line, as one text (they are written anew when
/// either changes).
pub fn words_key(name: &str, want: &str) -> String {
    format!("{name}\n{want}")
}

/// What the ratings taught (`rate`): the text, when it was written, and from how many ratings.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Learned {
    pub text: String,
    pub at: f64,
    pub from: i64,
    /// From when ratings count as new for writing it anew: when it was written, or when the person put it back or
    /// emptied it (`at` stays the moment of writing, which the page shows).
    pub since: f64,
}

impl Learned {
    pub fn json(&self) -> Value {
        json!({"text": self.text, "at": self.at, "from": self.from, "since": self.since})
    }

    pub fn of(v: &Value) -> Learned {
        Learned {
            text: sturnus_publish::kept(v["text"].as_str().unwrap_or(""), LEARNED_MOST),
            at: v["at"].as_f64().filter(|t| t.is_finite()).unwrap_or(0.0),
            from: v["from"].as_i64().unwrap_or(0).max(0),
            since: v["since"].as_f64().filter(|t| t.is_finite()).unwrap_or(0.0),
        }
    }
}

/// A newsletter.
#[derive(Clone, Debug, PartialEq)]
pub struct Letter {
    /// `l-` and eight hex digits.
    pub id: String,
    pub name: String,
    /// The language it is written in: `zh` or `en`.
    pub lang: String,
    pub when: When,
    /// Kept, and not made by the clock.
    pub paused: bool,
    pub size: usize,
    /// `claude` or `codex` (that agent's own search), or a search service's id.
    pub source: String,
    pub topics: Vec<Topic>,
    /// The person's own standing words to the writer: never rewritten by a model.
    pub wish: String,
    /// Hosts the person blocked (「不看这个来源」).
    pub blocked: Vec<String>,
    /// What the ratings taught, and the text before it (to be put back).
    pub learned: Learned,
    pub learned_before: Option<Learned>,
    /// When it was made.
    pub made: f64,
    /// Where and when its issues are sent.
    pub send: Sending,
    /// Fields this version does not know, kept as they were.
    pub rest: Map<String, Value>,
}

/// The fields this version knows (any other is kept in `rest`).
const KNOWN: [&str; 15] = [
    "id",
    "name",
    "lang",
    "when",
    "paused",
    "size",
    "source",
    "topics",
    "wish",
    "blocked",
    "learned",
    "learned_before",
    "made",
    "format",
    "send",
];

/// `HH:MM` as minutes of the day; None for anything else.
pub fn minutes(t: &str) -> Option<u32> {
    let (h, m) = t.trim().split_once(':')?;
    let two = |x: &str| x.len() == 2 && x.bytes().all(|b| b.is_ascii_digit());
    if !two(h) || !two(m) {
        return None;
    }
    let (h, m): (u32, u32) = (h.parse().ok()?, m.parse().ok()?);
    (h < 24 && m < 60).then_some(h * 60 + m)
}

/// Minutes of the day as `HH:MM`.
pub fn clock_text(m: u32) -> String {
    format!("{:02}:{:02}", m / 60, m % 60)
}

/// A new id: HEAD and eight hex digits of the system's random source.
pub fn new_id(head: &str) -> String {
    format!("{head}{}", &sturnus_publish::fill::frame_word()[..8])
}

/// Whether S is of the shape of an id that begins HEAD (`l-`, `t-`).
pub fn an_id(s: &str, head: &str) -> bool {
    s.len() == head.len() + 8
        && s.starts_with(head)
        && s[head.len()..]
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// A host as a site is named by (`blocked`, the ratings): lower case, no `www.`, ASCII letters, digits, `-` and `.`.
/// None for anything else.
pub fn host_of(h: &str) -> Option<String> {
    let h = h.trim().trim_end_matches('.').to_ascii_lowercase();
    let h = h.strip_prefix("www.").unwrap_or(&h).to_string();
    (!h.is_empty()
        && h.len() <= HOST_MOST
        && h.contains('.')
        && h.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.'))
    .then_some(h)
}

/// One line of at most MOST characters, as it is kept; None when it is longer.
fn line(v: Option<&Value>, most: usize) -> Option<String> {
    sturnus_publish::one_line(v.and_then(Value::as_str).unwrap_or(""), most)
}

/// Lines of search words: a list of texts, or one text of lines; each one line, empty ones left out.
fn word_lines(v: Option<&Value>) -> Vec<String> {
    let raw: Vec<String> = match v {
        Some(Value::Array(a)) => a
            .iter()
            .filter_map(Value::as_str)
            .map(String::from)
            .collect(),
        Some(Value::String(s)) => s.lines().map(String::from).collect(),
        _ => vec![],
    };
    raw.iter()
        .filter_map(|l| sturnus_publish::one_line(l, usize::MAX))
        .filter(|l| !l.is_empty())
        .collect()
}

fn num(v: Option<&Value>) -> Option<i64> {
    match v? {
        Value::Number(n) => n.as_i64().or_else(|| {
            n.as_f64()
                .filter(|f| f.fract() == 0.0 && f.is_finite())
                .map(|f| f as i64)
        }),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

/// A switch as the page sends it: on only when it is JSON's `true`; USUAL when nothing stands there.
fn switch(v: Option<&Value>, usual: bool) -> bool {
    match v {
        None | Some(Value::Null) => usual,
        Some(v) => *v == Value::Bool(true),
    }
}

/// When, as the page sends it (`{kind, at, days}`). Why not.
fn when_of(v: Option<&Value>) -> Result<When, Why> {
    let o = v.and_then(Value::as_object);
    let kind = o
        .and_then(|o| o.get("kind"))
        .and_then(Value::as_str)
        .unwrap_or("hand");
    let at = || {
        let t = o
            .and_then(|o| o.get("at"))
            .and_then(Value::as_str)
            .unwrap_or("");
        minutes(t).ok_or_else(|| {
            why(
                "时间写成 07:30 这样：两位小时、冒号、两位分钟",
                "A time is written as 07:30: two digits of the hour, a colon, two of the minute",
            )
        })
    };
    match kind {
        "day" => Ok(When::Day { at: at()? }),
        "week" => {
            let mut days: Vec<u32> = o
                .and_then(|o| o.get("days"))
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(|d| num(Some(d))).collect::<Vec<i64>>())
                .unwrap_or_default()
                .into_iter()
                .filter(|d| (1..=7).contains(d))
                .map(|d| d as u32)
                .collect();
            days.sort_unstable();
            days.dedup();
            if days.is_empty() {
                return Err(why(
                    "每周的资讯至少选一天",
                    "A weekly newsletter needs one day of the week at least",
                ));
            }
            Ok(When::Week { days, at: at()? })
        }
        "hand" => Ok(When::Hand),
        _ => Err(why(
            "什么时候：每天、每周或只手动",
            "When is every day, every week, or by hand only",
        )),
    }
}

/// A newsletter from what the page sent (BODY), WAS the one it changes (None: a new one), at NOW, LANG the page's
/// language (a new one is written in it unless the page says otherwise). Every field judged before anything is kept;
/// what the page does not send of a newsletter that is there stays as it was (its blocked sites, what the ratings
/// taught, its fields unknown here), and a topic keeps the deck's search words while its name and line stay. Why not.
pub fn judged(
    body: &Map<String, Value>,
    was: Option<&Letter>,
    now: f64,
    lang: Lang,
) -> Result<Letter, Why> {
    let name = line(body.get("name"), NAME_MOST).ok_or_else(|| {
        why(
            format!("名字最多 {NAME_MOST} 个字，一行"),
            format!("The name is one line of {NAME_MOST} characters at most"),
        )
    })?;
    if name.is_empty() {
        return Err(why("给这份资讯起个名字", "Give the newsletter a name"));
    }
    let lang = match body.get("lang").and_then(Value::as_str) {
        Some("zh") => "zh".to_string(),
        Some("en") => "en".to_string(),
        None | Some("") => match was {
            Some(w) => w.lang.clone(),
            None if lang == Lang::En => "en".into(),
            None => "zh".into(),
        },
        Some(_) => {
            return Err(why(
                "语言是中文或英文",
                "The language is Chinese or English",
            ));
        }
    };
    let when = match body.get("when") {
        None => was.map_or(When::Hand, |w| w.when.clone()),
        v => when_of(v)?,
    };
    let size = match body.get("size") {
        None => was.map_or(SIZE_USUAL, |w| w.size),
        v => match num(v) {
            Some(n) if (SIZE_LEAST as i64..=SIZE_MOST as i64).contains(&n) => n as usize,
            _ => {
                return Err(why(
                    format!("一期 {SIZE_LEAST} 到 {SIZE_MOST} 条"),
                    format!("An issue holds {SIZE_LEAST} to {SIZE_MOST} items"),
                ));
            }
        },
    };
    let source = match body.get("source").and_then(Value::as_str) {
        None | Some("") => was.map_or(CLAUDE.to_string(), |w| w.source.clone()),
        // (`codex` whether or not Codex is on this machine: an issue then fails with the model layer's own words)
        Some(s) if agent_search(s) || a_service_id(s) => s.to_string(),
        Some(_) => {
            return Err(why(
                "来源是 Claude Code 或 Codex 自带的搜索，或者一个搜索服务",
                "The source is Claude Code's or Codex's own search, or a search service",
            ));
        }
    };
    let wish = match body.get("wish") {
        None => was.map_or(String::new(), |w| w.wish.clone()),
        Some(v) => {
            let t = v.as_str().unwrap_or("");
            if sturnus_publish::count(t) > WISH_MOST {
                return Err(why(
                    format!("「写法和取舍」最多 {WISH_MOST} 个字"),
                    format!("“How to write and choose” is {WISH_MOST} characters at most"),
                ));
            }
            sturnus_publish::kept(t, WISH_MOST)
        }
    };
    let topics = match body.get("topics") {
        None => was.map(|w| w.topics.clone()).unwrap_or_default(),
        Some(Value::Array(list)) => {
            if list.len() > TOPICS_MOST {
                return Err(why(
                    format!("最多 {TOPICS_MOST} 个主题"),
                    format!("{TOPICS_MOST} topics at most"),
                ));
            }
            let mut out: Vec<Topic> = vec![];
            for (i, t) in list.iter().enumerate() {
                let t = t.as_object().ok_or_else(|| {
                    why(
                        format!("第 {} 个主题不对", i + 1),
                        format!("Topic {} is not one", i + 1),
                    )
                })?;
                out.push(topic_judged(t, was, i)?);
            }
            let mut ids = std::collections::HashSet::new();
            for t in &mut out {
                if !ids.insert(t.id.clone()) {
                    t.id = new_id("t-");
                    ids.insert(t.id.clone());
                }
            }
            out
        }
        Some(_) => return Err(why("主题是一个列表", "The topics are a list")),
    };
    if topics.len() < TOPICS_LEAST {
        return Err(why(
            "至少要有一个主题",
            "A newsletter follows one topic at least",
        ));
    }
    let paused = match body.get("paused") {
        None => was.is_some_and(|w| w.paused),
        v => switch(v, false),
    };
    let id = was.map_or_else(|| new_id("l-"), |w| w.id.clone());
    let mut rest = was.map(|w| w.rest.clone()).unwrap_or_default();
    // (a field the page sent that this version does not know is not taken: only what was kept stays)
    rest.retain(|k, _| !KNOWN.contains(&k.as_str()));
    Ok(Letter {
        id,
        name,
        lang,
        when,
        paused,
        size,
        source,
        topics,
        wish,
        blocked: was.map(|w| w.blocked.clone()).unwrap_or_default(),
        learned: was.map(|w| w.learned.clone()).unwrap_or_default(),
        learned_before: was.and_then(|w| w.learned_before.clone()),
        made: was.map_or(now, |w| w.made),
        // (where its issues are sent is changed only by its own action, signed in)
        send: was.map(|w| w.send.clone()).unwrap_or_default(),
        rest,
    })
}

/// Whether S may be a search service's id (`search::an_id`, repeated here so that a newsletter can be judged without
/// the files): a small letter or digit, then small letters, digits and `-`, 28 at most.
pub fn a_service_id(s: &str) -> bool {
    let b = s.as_bytes();
    !b.is_empty()
        && b.len() <= 28
        && (b[0].is_ascii_lowercase() || b[0].is_ascii_digit())
        && b.iter()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'-')
}

/// The topic T (the I-th) as the page sent it, WAS the newsletter it is of.
fn topic_judged(t: &Map<String, Value>, was: Option<&Letter>, i: usize) -> Result<Topic, Why> {
    let n = i + 1;
    let name = line(t.get("name"), NAME_MOST).ok_or_else(|| {
        why(
            format!("第 {n} 个主题的名字最多 {NAME_MOST} 个字"),
            format!("Topic {n}: its name is {NAME_MOST} characters at most"),
        )
    })?;
    if name.is_empty() {
        return Err(why(
            format!("第 {n} 个主题还没有名字"),
            format!("Topic {n} has no name yet"),
        ));
    }
    let want = line(t.get("want"), WANT_MOST).ok_or_else(|| {
        why(
            format!("第 {n} 个主题「想看什么」最多 {WANT_MOST} 个字，一行"),
            format!("Topic {n}: what is wanted is one line of {WANT_MOST} characters at most"),
        )
    })?;
    let words = word_lines(t.get("words"));
    if words.len() > WORDS_MOST || words.iter().any(|w| sturnus_publish::count(w) > WORD_MOST) {
        return Err(why(
            format!("第 {n} 个主题的搜索词最多 {WORDS_MOST} 行，每行 {WORD_MOST} 个字"),
            format!(
                "Topic {n}: search words are {WORDS_MOST} lines at most, {WORD_MOST} characters each"
            ),
        ));
    }
    let weight = match t.get("weight") {
        None | Some(Value::Null) => 0,
        v => match num(v) {
            Some(w) if (-WEIGHT_MOST..=WEIGHT_MOST).contains(&w) => w,
            _ => {
                return Err(why(
                    format!("第 {n} 个主题的多少在 -{WEIGHT_MOST} 到 +{WEIGHT_MOST} 之间"),
                    format!("Topic {n}: more or less goes from -{WEIGHT_MOST} to +{WEIGHT_MOST}"),
                ));
            }
        },
    };
    let id = t.get("id").and_then(Value::as_str).unwrap_or("");
    let before = was.and_then(|w| w.topics.iter().find(|x| x.id == id && an_id(id, "t-")));
    let (deck_words, deck_for) = match before {
        Some(b) if b.deck_for == words_key(&name, &want) => {
            (b.deck_words.clone(), b.deck_for.clone())
        }
        _ => (vec![], String::new()),
    };
    // (a page of an earlier version, open still, sends none of them: those kept stay)
    let feeds = match t.get("feeds") {
        None => before.map(|b| b.feeds.clone()).unwrap_or_default(),
        v => match feeds_of(v) {
            (feeds, true) => feeds,
            _ => {
                return Err(why(
                    format!(
                        "第 {n} 个主题的固定来源最多 {FEEDS_MOST} 个，每个是一个网址，名字最多 {FEED_NAME_MOST} 个字"
                    ),
                    format!(
                        "Topic {n}: fixed sources are {FEEDS_MOST} at most, each an address with a name of {FEED_NAME_MOST} characters at most"
                    ),
                ));
            }
        },
    };
    Ok(Topic {
        id: before.map_or_else(|| new_id("t-"), |b| b.id.clone()),
        name,
        want,
        words,
        deck_words,
        deck_for,
        feeds,
        on: switch(t.get("on"), true),
        weight,
    })
}

impl Letter {
    /// The newsletter as the record holds it (V), read with the same bounds as on its way in; None for what is no
    /// newsletter (no id or no name).
    pub fn of(v: &Value) -> Option<Letter> {
        let o = v.as_object()?;
        let id = o
            .get("id")?
            .as_str()
            .filter(|id| an_id(id, "l-"))?
            .to_string();
        let name = line(o.get("name"), NAME_MOST).filter(|n| !n.is_empty())?;
        let topics: Vec<Topic> = o
            .get("topics")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_object)
                    .take(TOPICS_MOST)
                    .filter_map(|t| {
                        let id = t.get("id")?.as_str().filter(|id| an_id(id, "t-"))?;
                        let name = line(t.get("name"), NAME_MOST).filter(|n| !n.is_empty())?;
                        let mut words = word_lines(t.get("words"));
                        words.truncate(WORDS_MOST);
                        words.retain(|w| sturnus_publish::count(w) <= WORD_MOST);
                        let mut deck_words = word_lines(t.get("deck_words"));
                        deck_words.truncate(DECK_WORDS_MOST);
                        deck_words.retain(|w| sturnus_publish::count(w) <= WORD_MOST);
                        Some(Topic {
                            id: id.to_string(),
                            name,
                            want: line(t.get("want"), WANT_MOST).unwrap_or_default(),
                            words,
                            deck_words,
                            deck_for: t
                                .get("deck_for")
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .to_string(),
                            feeds: feeds_of(t.get("feeds")).0,
                            on: switch(t.get("on"), true),
                            weight: num(t.get("weight"))
                                .unwrap_or(0)
                                .clamp(-WEIGHT_MOST, WEIGHT_MOST),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        let blocked: Vec<String> = o
            .get("blocked")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .filter_map(host_of)
                    .collect()
            })
            .unwrap_or_default();
        let mut blocked_once: Vec<String> = vec![];
        for b in blocked {
            if !blocked_once.contains(&b) && blocked_once.len() < BLOCKED_MOST {
                blocked_once.push(b);
            }
        }
        Some(Letter {
            id,
            name,
            lang: if o.get("lang").and_then(Value::as_str) == Some("en") {
                "en".into()
            } else {
                "zh".into()
            },
            when: when_of(o.get("when")).unwrap_or(When::Hand),
            paused: switch(o.get("paused"), false),
            size: num(o.get("size")).map_or(SIZE_USUAL, |n| {
                n.clamp(SIZE_LEAST as i64, SIZE_MOST as i64) as usize
            }),
            source: o
                .get("source")
                .and_then(Value::as_str)
                .filter(|s| agent_search(s) || a_service_id(s))
                .unwrap_or(CLAUDE)
                .to_string(),
            topics,
            wish: sturnus_publish::kept(
                o.get("wish").and_then(Value::as_str).unwrap_or(""),
                WISH_MOST,
            ),
            blocked: blocked_once,
            learned: o.get("learned").map(Learned::of).unwrap_or_default(),
            learned_before: o
                .get("learned_before")
                .filter(|v| v.is_object())
                .map(Learned::of),
            made: o.get("made").and_then(Value::as_f64).unwrap_or(0.0),
            send: o.get("send").map(Sending::of).unwrap_or_default(),
            rest: o
                .iter()
                .filter(|(k, _)| !KNOWN.contains(&k.as_str()))
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect(),
        })
    }

    /// The newsletter as it is kept: every field, and those this version does not know as they were.
    pub fn json(&self) -> Value {
        let mut o = self.rest.clone();
        let mine = json!({
            "id": self.id, "name": self.name, "lang": self.lang, "when": self.when.json(), "paused": self.paused,
            "size": self.size, "source": self.source,
            "topics": self.topics.iter().map(Topic::json).collect::<Vec<_>>(),
            "wish": self.wish, "blocked": self.blocked, "learned": self.learned.json(),
            "learned_before": self.learned_before.as_ref().map(Learned::json), "made": self.made,
            "send": self.send.json(),
        });
        if let Value::Object(m) = mine {
            o.extend(m);
        }
        Value::Object(o)
    }

    /// The topics that are on.
    pub fn topics_on(&self) -> Vec<&Topic> {
        self.topics.iter().filter(|t| t.on).collect()
    }

    /// Whether the host H (as `host_of` gives it) is blocked: it, or a site it is under.
    pub fn blocks(&self, h: &str) -> bool {
        self.blocked
            .iter()
            .any(|b| h == b || h.ends_with(&format!(".{b}")))
    }
}

/// About how many items each topic of TOPICS gets of SIZE, by their weights (−2 … +2 as 1 … 5 shares), in the order
/// given: whole numbers that add up to SIZE, the largest remainders first.
pub fn shares(size: usize, topics: &[&Topic]) -> Vec<usize> {
    if topics.is_empty() {
        return vec![];
    }
    let w: Vec<f64> = topics.iter().map(|t| (3 + t.weight) as f64).collect();
    let all: f64 = w.iter().sum();
    let exact: Vec<f64> = w.iter().map(|x| size as f64 * x / all).collect();
    let mut out: Vec<usize> = exact.iter().map(|x| x.floor() as usize).collect();
    let mut left = size - out.iter().sum::<usize>();
    let mut order: Vec<usize> = (0..topics.len()).collect();
    order.sort_by(|a, b| {
        let (ra, rb) = (exact[*a] - exact[*a].floor(), exact[*b] - exact[*b].floor());
        rb.total_cmp(&ra).then(a.cmp(b))
    });
    for i in order {
        if left == 0 {
            break;
        }
        out[i] += 1;
        left -= 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_time_of_day_is_two_digits_a_colon_and_two_digits() {
        assert_eq!(minutes("07:30"), Some(450));
        for bad in ["7:30", "24:00", "07:60", "0730", ""] {
            assert_eq!(minutes(bad), None, "{bad}");
        }
        assert_eq!(clock_text(450), "07:30");
    }

    #[test]
    fn a_site_is_a_plain_host() {
        assert_eq!(
            host_of("WWW.News.Example.").as_deref(),
            Some("news.example")
        );
        for bad in [
            "",
            "localhost",
            "a b.example",
            "x.example/path",
            "ünï.example",
        ] {
            assert_eq!(host_of(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_recipient_is_one_address_or_one_number() {
        assert_eq!(
            an_address(" reader@mail.example ").as_deref(),
            Some("reader@mail.example")
        );
        assert!(an_address("o.brien+news@sub.mail.example").is_some());
        for bad in [
            "",
            "reader",
            "@mail.example",
            "reader@mail",
            "reader@.example",
            "reader@mail.example.",
            "reader@mail..example",
            "a@b.example,c@d.example",
            "a@b.example;c@d.example",
            "a@b.example c@d.example",
            "a@b.example\nBcc: c@d.example",
            "Reader <a@b.example>",
            "\"a b\"@b.example",
            "a'b@b.example",
            "a\\b@b.example",
            "a@b@c.example",
            "a(x)@b.example",
            "a\u{200B}@b.example",
        ] {
            assert_eq!(an_address(bad), None, "{bad:?}");
        }
        assert_eq!(an_address(&format!("{}@b.example", "a".repeat(250))), None);
        assert_eq!(a_number("+1 202-555-0142").as_deref(), Some("+12025550142"));
        for bad in [
            "12025550142",
            "+1202",
            "+1234567890123456",
            "+1 (202) 555 0142",
            "+1202555014x",
            "++12025550142",
            "+1202555\n0142",
        ] {
            assert_eq!(a_number(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn the_items_are_shared_by_the_weights_and_add_up() {
        let t = |w: i64| Topic {
            id: "t-00000000".into(),
            name: "x".into(),
            want: String::new(),
            words: vec![],
            deck_words: vec![],
            deck_for: String::new(),
            feeds: vec![],
            on: true,
            weight: w,
        };
        let (a, b, c) = (t(0), t(2), t(-2));
        assert_eq!(shares(8, &[&a, &a]), vec![4, 4]);
        let s = shares(9, &[&a, &b, &c]);
        assert_eq!(s.iter().sum::<usize>(), 9);
        assert!(s[1] > s[0] && s[0] > s[2], "{s:?}");
        assert_eq!(shares(3, &[]), Vec::<usize>::new());
    }
}
