//! The rules that read words without a model: a card's name as people say it, the lead-in that only asks, a page's
//! name, a team asked for and how many agents, the words a question is looked up by. Counted, not read: the same
//! words always give the same answer, as in the Python.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use regex::Regex;

use crate::py::{S, W};

/// A Python pattern as the regex crates read it: Python's `\s` (which also takes 0x1c-0x1f), `\S` and `\w` (letters
/// and numbers of every script, and `_`) written out as classes that hold what Python's hold.
pub fn pyre(p: &str) -> String {
    let mut out = String::with_capacity(p.len() + 16);
    let (mut class, mut it) = (false, p.chars().peekable());
    while let Some(c) = it.next() {
        match c {
            '\\' => match it.next() {
                Some('s') if class => out.push_str(S),
                Some('s') => out.push_str(&format!("[{S}]")),
                Some('S') if !class => out.push_str(&format!("[^{S}]")),
                Some('w') if class => out.push_str(W),
                Some('w') => out.push_str(&format!("[{W}]")),
                Some(n) => {
                    out.push('\\');
                    out.push(n);
                }
                None => out.push('\\'),
            },
            '[' if !class => {
                class = true;
                out.push('[');
                if it.peek() == Some(&'^') {
                    out.push(it.next().unwrap_or('^'));
                }
            }
            ']' if class => {
                class = false;
                out.push(']');
            }
            c => out.push(c),
        }
    }
    out
}

/// A pattern for the `regex` crate.
pub fn re(p: &str) -> Regex {
    Regex::new(&pyre(p)).unwrap_or_else(|e| panic!("a pattern of matters.py: {e}"))
}

/// A pattern for `fancy-regex` (one with look-behind or look-ahead).
pub fn fre(p: &str) -> fancy_regex::Regex {
    fancy_regex::Regex::new(&pyre(p)).unwrap_or_else(|e| panic!("a pattern of matters.py: {e}"))
}

/// `re.escape(w)`, for a pattern of either crate.
pub fn esc(w: &str) -> String {
    fancy_regex::escape(w).into_owned()
}

/// `sorted(words, key=len, reverse=True)`: the longest first, those as long in the order given.
pub fn longest_first<'a>(words: impl IntoIterator<Item = &'a str>) -> Vec<&'a str> {
    let mut v: Vec<&str> = words.into_iter().collect();
    v.sort_by_key(|w| std::cmp::Reverse(w.chars().count()));
    v
}

// The cards the bot can call up by name: (card, whether it is a matter's). Each is a page or a view that is
// there already and fills itself from the record: calling one up costs the one reading and nothing more.
// A card's own names, as a person says them. Words that are such a name and nothing else (with a lead-in that only
// asks, and at most one matter's name) are that card, and no model is asked what they mean. The whole of the words must
// be the name: nothing is cut out of the middle of them, and a word more makes them words like any other.
pub const CARD_WORDS: &[(&str, &[&str])] = &[
    ("board", &["看板", "board"]),
    (
        "sync",
        &["对齐", "同步", "对一下", "align", "alignment", "sync"],
    ),
    (
        "said",
        &[
            "说过的",
            "我说过的",
            "我说过什么",
            "说过什么",
            "said",
            "what i said",
        ],
    ),
    (
        "review",
        &[
            "简报",
            "回顾",
            "日报",
            "周报",
            "月报",
            "briefing",
            "briefings",
            "brief",
            "report",
            "reports",
        ],
    ),
    (
        "mem",
        &["记住的", "记忆", "记住了什么", "remembered", "memory"],
    ),
    ("model", &["后台", "后台怎么组织", "the back"]),
    ("desk", &["桌面", "bot", "desk"]),
    ("sessions", &["会话", "终端", "sessions", "terminals"]),
    ("team", &["派一队", "队伍", "team"]),
    // (what a person calls the thing that was built when they want it in front of them: its page, its interface)
    (
        "product",
        &[
            "产品",
            "产品页",
            "界面",
            "页面",
            "网页",
            "网站",
            "控制台",
            "前端",
            "演示",
            "product",
            "page",
            "web page",
            "site",
            "website",
            "interface",
            "ui",
            "console",
            "dashboard",
            "demo",
            "frontend",
        ],
    ),
];
pub const CARD_SPANS: &[(&str, &str)] = &[("周报", "week"), ("月报", "month")];

/// `CARD_OF`: each name of a card, in the order they are given, with (card, span).
pub static CARD_OF: LazyLock<Vec<(&'static str, (&'static str, &'static str))>> =
    LazyLock::new(|| {
        let mut out: Vec<(&str, (&str, &str))> = Vec::new();
        for (card, ws) in CARD_WORDS {
            for w in *ws {
                let span = CARD_SPANS
                    .iter()
                    .find(|(k, _)| k == w)
                    .map_or("day", |(_, s)| *s);
                match out.iter_mut().find(|(k, _)| k == w) {
                    Some(x) => x.1 = (card, span),
                    None => out.push((w, (card, span))),
                }
            }
        }
        out
    });

/// `CARD_OF[w]`.
pub fn card_of(w: &str) -> Option<(&'static str, &'static str)> {
    CARD_OF.iter().find(|(k, _)| *k == w).map(|(_, v)| *v)
}

// A card's name as people say it out loud: a few words before that only ask (「那就」「帮我」, then perhaps a verb that
// asks to see: 「打开」 "show me"), the name (with 「页面」 or 「界面」 after it, as in 「看板页面」), and after it at most a
// particle (「吧」) and where it is to be shown (「，需要在这里打开」 "here"). Nothing else: one word more, and these are words
// like any other.
// The lead-in is taken off word by word, not by a pattern: a pattern of these words, any of them any number of times,
// takes a time that doubles with every word when the rest does not fit.
pub static ASK_WORDS: LazyLock<Vec<&'static str>> = LazyLock::new(|| {
    longest_first([
        "那就",
        "那么",
        "那",
        "就",
        "好的",
        "好",
        "现在",
        "直接",
        "麻烦",
        "请",
        "帮我",
        "给我",
        "让我",
        "我想",
        "我要",
        "再",
        "在这里",
        "在这儿",
        "在这边",
        "这里",
        "这儿",
        "把",
        "同时",
        "顺便",
        "另外",
        "也",
        "还有",
        "please",
    ])
});
// (a verb of Latin letters stands by itself: "open api", never "openapi")
pub const CARD_VERB: &str =
    r"看看|看一下|看下|看|打开|调出来|调出|显示|展示|(?:show\s+me|show|open)(?=\s)";
pub const CARD_HERE: &str = concat!(
    r"(?:[，,]?\s*(?:需要|想要|要|就|想)?\s*(?:直接)?\s*(?:放?[在到])?\s*(?:这里|这儿|这边|这|桌面|台面|卡片|bot|here|on\s+the\s+desk)\s*(?:上面|里面|上|里)?",
    r"\s*(?:打开|显示|展示|呈现|看|开)?\s*(?:吧|就行|就好)?)?"
);
// (… and that they want to see it, said once more: 「我看看效果怎么样」 "let me see")
pub const CARD_SEE: &str = r"(?:[，,]?\s*(?:让我|给我|我)?\s*(?:看看|看一下|看下|瞧瞧)\s*(?:运行)?(?:效果|样子)?\s*(?:怎么样|如何)?|[，,]?\s*(?:and\s+)?let\s+me\s+(?:see|look))?";

/// What is left of (lowered, single-spaced) words as the lead-in that only asks is taken off them, word by word:
/// every text left on the way, the shortest first. All of them, as a name may begin with such a word (「好的」 is a
/// lead-in, and the beginning of 「好的例子」). Counted in a time that grows with the length of the words, no faster.
pub fn card_leads(low: &str) -> Vec<&str> {
    let n = low.len();
    let gap = |j: usize| {
        low[j..]
            .chars()
            .next()
            .is_some_and(|c| matches!(c, ' ' | ',' | '，'))
    };
    let mut seen = vec![0usize];
    let mut todo = vec![0usize];
    while let Some(i) = todo.pop() {
        for w in ASK_WORDS.iter() {
            if low[i..].starts_with(w) && (!w.is_ascii() || i + w.len() == n || gap(i + w.len())) {
                let mut j = i + w.len();
                while j < n && gap(j) {
                    j += low[j..].chars().next().map_or(1, char::len_utf8);
                }
                if !seen.contains(&j) {
                    seen.push(j);
                    todo.push(j);
                }
            }
        }
    }
    seen.sort_unstable_by(|a, b| b.cmp(a));
    seen.into_iter().map(|i| &low[i..]).collect()
}

/// The rule above, after the lead-in, for a set of names: a card's own names, or the names the pages of the matters
/// were given (WORDS: those names, longest first, or a pattern). KIND: what may stand right after a name, saying what
/// kind of thing it is.
pub fn card_re(words: &str, kind: &str) -> fancy_regex::Regex {
    fre(&format!(
        r"^\s*(?P<verb>{CARD_VERB})?\s*(?:一下)?\s*(?:['’]s\s+|的\s*)?(?:the\s+)?(?P<word>{words})\s*{kind}\s*(?:of)?\s*(?P<after>打开|调出来|调出|显示出来|显示|展示出来|展示)?\s*(?:吧|一下|看看|看一下|呗|啊|嘛|呢)?\s*{CARD_HERE}{CARD_SEE}\s*[。.!！]?$"
    ))
}

/// The default KIND of `card_re`.
pub const CARD_KIND: &str = r"(?:页面|界面|页)?";

/// `'|'.join(re.escape(w) for w in sorted(words, key=len, reverse=True))`.
pub fn alternatives<'a>(words: impl IntoIterator<Item = &'a str>) -> String {
    longest_first(words)
        .iter()
        .map(|w| esc(w))
        .collect::<Vec<_>>()
        .join("|")
}

/// A match of a card's rule: what the named groups took.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardMatch {
    pub verb: Option<String>,
    pub word: String,
    pub after: Option<String>,
}

impl CardMatch {
    /// `m.group('verb') or m.group('after')`: whether the words ask to see it with a verb.
    pub fn asked(&self) -> bool {
        self.verb.as_deref().is_some_and(|v| !v.is_empty())
            || self.after.as_deref().is_some_and(|v| !v.is_empty())
    }
}

/// The words as a name by a rule, with whatever lead-in they have: the match, or None.
pub fn card_match(rule: &fancy_regex::Regex, low: &str) -> Option<CardMatch> {
    for rest in card_leads(low) {
        // (a match that would take longer than the engine allows is none, as no name is that long)
        if let Ok(Some(c)) = rule.captures(rest) {
            let g = |n: &str| c.name(n).map(|m| m.as_str().to_string());
            return Some(CardMatch {
                verb: g("verb"),
                word: g("word").unwrap_or_default(),
                after: g("after"),
            });
        }
    }
    None
}

pub static CARD_RE: LazyLock<fancy_regex::Regex> =
    LazyLock::new(|| card_re(&alternatives(CARD_OF.iter().map(|(w, _)| *w)), CARD_KIND));
// (a name that is none of those known, where a name would stand: what a page's name is taken from when it was heard a little wrong)
pub static CARD_ANY: LazyLock<fancy_regex::Regex> =
    LazyLock::new(|| card_re(r"[a-z0-9][a-z0-9._-]{3,38}[a-z0-9]", CARD_KIND));
pub const PAGE_NAME_MAX: usize = 40; // (a page's name)
pub const PAGES_MAX: usize = 12; // (the pages one matter may have)

/// (the names a rule was made for, and the rule)
type Made = Vec<(Vec<String>, fancy_regex::Regex)>;
static PAGES_RE: LazyLock<Mutex<Made>> = LazyLock::new(|| Mutex::new(Vec::new()));

/// The rule for the names the pages were given (`_pages_re`): a page's name, and after it perhaps what kind of thing it
/// is (「flexproxy 控制台」「flexproxy 的界面」 "flexproxy console"). The last eight made are kept.
pub fn pages_re(names: &[String]) -> fancy_regex::Regex {
    let mut cache = PAGES_RE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(i) = cache.iter().position(|(k, _)| k == names) {
        let hit = cache.remove(i);
        let rule = hit.1.clone();
        cache.push(hit);
        return rule;
    }
    let product = CARD_WORDS
        .iter()
        .find(|(c, _)| *c == "product")
        .map_or(&[][..], |(_, ws)| *ws);
    let kind = format!(
        r"(?:\s*的)?\s*(?:{}|页)?",
        alternatives(product.iter().copied())
    );
    let rule = card_re(&alternatives(names.iter().map(String::as_str)), &kind);
    if cache.len() >= 8 {
        cache.remove(0);
    }
    cache.push((names.to_vec(), rule.clone()));
    rule
}

// (words that begin by asking to have something opened or shown: when they are no card's name by the rule above, they
// are still worth a reading before they are typed into a session)
pub static LOOK_VERB: LazyLock<fancy_regex::Regex> =
    LazyLock::new(|| fre(r"^\s*(?:打开|调出来|调出|显示|展示|(?:show\s+me|show|open)(?=\s))"));

pub fn look_asked(low: &str) -> bool {
    card_leads(low)
        .iter()
        .any(|rest| LOOK_VERB.is_match(rest).unwrap_or(false))
}

// (the cards that can be one matter's: 'sessions' with a matter is the session that works on it)
pub const MATTER_CARDS: &[&str] = &["brief", "board", "sync", "team", "product", "sessions"];
pub const CARDS: &[(&str, bool)] = &[
    ("product", true),
    ("team", true),
    ("brief", true),
    ("board", false),
    ("sync", false),
    ("said", false),
    ("review", false),
    ("mem", false),
    ("model", false),
    ("desk", false),
    ("sessions", false),
];

/// `CARDS.get(card)`: None for what is no card.
pub fn card_needs_matter(card: &str) -> Option<bool> {
    CARDS.iter().find(|(c, _)| *c == card).map(|(_, m)| *m)
}

// Words that ask for a team (a goal for several agents), not for one session: read before any model, since a model asked
// only "which matter is it for" sends them to that matter's session, and one agent begins alone on what was meant for
// eight (2026-12-03: 「继续派一队agent去优化flexyproxy」 typed into a session). A number of agents is read from them.
const CN_NUM: &[(&str, i64)] = &[
    ("一", 1),
    ("两", 2),
    ("俩", 2),
    ("二", 2),
    ("三", 3),
    ("四", 4),
    ("五", 5),
    ("六", 6),
    ("七", 7),
    ("八", 8),
    ("九", 9),
    ("十", 10),
];
const NUM: &str = r"(?:\d{1,2}|十[一二三四五六七八九]?|[一两俩二三四五六七八九])";
pub static TEAM_RE: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"(?i)(?:派|组|安排|拉)\s*出?\s*(?:[一几两三四五六七八]|\d{1,2})?\s*(?:个|支|组)?\s*(?:小队|团队|队)",
        r"|(?:派|安排|让|叫|用|找|拉|开)\s*出?\s*(?:几|多|两|俩|十[一二三四五六七八九]?|[三四五六七八九]|[2-9]|\d{2})\s*(?:个|位|名)\s*agents?",
        r"|(?:几|多|两|俩|十[一二三四五六七八九]?|[三四五六七八九]|[2-9]|\d{2})\s*(?:个|位|名)\s*agents?\s*(?:一起|协作|分工|并行|合作)",
        r"|\b(?:send|put|start|spin\s+up|assemble)\s+(?:a\s+)?team\b|\bteam\s+of\s+(?:agents|\d+)\b"
    ))
});
static TEAM_N_RE: LazyLock<Regex> = LazyLock::new(|| {
    re(&format!(
        r"(?i){NUM}\s*(?:个|位|名)\s*agents?|\b(\d{{1,2}})\s+agents\b|team\s+of\s+(\d{{1,2}})"
    ))
});
static NUM_AT: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"\A{NUM}")));
static DIGIT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\A\d\z").expect("a digit"));

/// `int(w)` of digits as Python's `\d` takes them, other scripts' too: the ten of each script are in a row, 0 first.
pub fn digits(s: &str) -> Option<i64> {
    let mut n: i64 = 0;
    for c in s.chars() {
        let d = match c.to_digit(10) {
            Some(d) => d,
            None if DIGIT.is_match(c.encode_utf8(&mut [0; 4])) => {
                let mut z = c as u32;
                while char::from_u32(z.wrapping_sub(1))
                    .is_some_and(|p| DIGIT.is_match(p.encode_utf8(&mut [0; 4])))
                {
                    z -= 1;
                }
                c as u32 - z
            }
            None => return None,
        };
        n = n.checked_mul(10)?.checked_add(i64::from(d))?;
    }
    if s.is_empty() { None } else { Some(n) }
}

/// (whether the words ask for a team, the number of agents they name or None).
pub fn team_asked(text: &str) -> (bool, Option<i64>) {
    if !TEAM_RE.is_match(text) {
        return (false, None);
    }
    let Some(m) = TEAM_N_RE.captures(text) else {
        return (true, None);
    };
    let w = m
        .iter()
        .skip(1)
        .flatten()
        .map(|g| g.as_str())
        .find(|g| !g.is_empty())
        .map(str::to_string)
        .or_else(|| {
            NUM_AT
                .find(m.get(0).map_or("", |x| x.as_str()))
                .map(|x| x.as_str().to_string())
        });
    let Some(w) = w else { return (true, None) };
    let cn = |k: &str| CN_NUM.iter().find(|(c, _)| *c == k).map(|(_, n)| *n);
    let n = if w
        .chars()
        .all(|c| DIGIT.is_match(c.encode_utf8(&mut [0; 4])))
    {
        digits(&w)
    } else if let Some(rest) = w.strip_prefix('十') {
        Some(10 + cn(rest).unwrap_or(0))
    } else {
        cn(&w)
    };
    (true, n)
}

// Words that say nothing of what a question is about: left out when the words to look the record up by are picked.
pub const ASK_NOISE: &str = concat!(
    "what when where which who whom whose why how did does do done was were is are be been have has had the a an of to in on at for with about from by and or but not ",
    "we you i they it this that these those our your my their there here any all some much many so then than just also can could should would will shall may might ",
    "decide decided decision say said tell told know think thought make made want wanted need needed get got last next week day month year today yesterday"
);
pub static CJK_NOISE: LazyLock<Vec<&'static str>> = LazyLock::new(|| {
    longest_first(
        concat!(
            "什么 哪些 哪个 哪里 怎么 怎样 为什么 多少 是不是 有没有 上周 这周 本周 上个月 这个月 昨天 今天 最近 之前 以前 现在 我们 你们 他们 一下 一些 ",
            "的 了 是 吗 呢 吧 啊 我 你 他 它 个 有 在 和 跟 把 被 都 也 就 还 要 会 能 让 给 对 这 那 哪 几 过 着 得"
        )
        .split_whitespace(),
    )
});
static LATIN: LazyLock<Regex> = LazyLock::new(|| re(r"[A-Za-z0-9][A-Za-z0-9_.-]+"));
static ASCII_RUN: LazyLock<Regex> = LazyLock::new(|| re(r"[\x00-\x7f]+"));
static CJK_SPLIT: LazyLock<Regex> = LazyLock::new(|| re(r"[\s，。？！、：；（）「」《》“”‘’…·]+"));
static NAMED: LazyLock<Regex> = LazyLock::new(|| re(r"[A-Z0-9_.-]"));

/// `list(dict.fromkeys(xs))`: each once, where it first stood.
pub fn unique<T: Eq + std::hash::Hash + Clone>(xs: impl IntoIterator<Item = T>) -> Vec<T> {
    let mut seen = std::collections::HashSet::new();
    xs.into_iter().filter(|x| seen.insert(x.clone())).collect()
}

/// The words to look the record up by for a question asked outright: what it is about, not how it is asked. Names
/// first (Latin words with a capital, a digit or a mark in them), then what is left of the rest once the words that only
/// ask are taken out, the longest first. Text without spaces is cut where such words stand.
pub fn terms_of(text: &str, most: usize) -> Vec<String> {
    let noise: std::collections::HashSet<&str> = ASK_NOISE.split_whitespace().collect();
    let latin = LATIN
        .find_iter(text)
        .map(|m| m.as_str().trim_matches(['.', '-', '_']).to_string());
    let mut latin = unique(
        latin.filter(|w| w.chars().count() >= 2 && !noise.contains(w.to_lowercase().as_str())),
    );
    let mut rest = ASCII_RUN.replace_all(text, " ").into_owned();
    for w in CJK_NOISE.iter() {
        rest = rest.replace(w, " ");
    }
    let mut other = unique(
        CJK_SPLIT
            .split(&rest)
            .filter(|w| w.chars().count() >= 2)
            .map(String::from),
    );
    let named = |w: &str| NAMED.is_match(&w.chars().skip(1).collect::<String>());
    latin.sort_by_key(|w| (!named(w), std::cmp::Reverse(w.chars().count())));
    other.sort_by_key(|w| std::cmp::Reverse(w.chars().count()));
    latin.into_iter().chain(other).take(most).collect()
}

/// A count of things in the order they were first counted (`collections.Counter`, as `most_common` reads it).
#[derive(Debug, Default, Clone)]
pub struct Counter {
    keys: Vec<String>,
    n: HashMap<String, i64>,
}

impl Counter {
    pub fn add(&mut self, k: &str, by: i64) {
        match self.n.get_mut(k) {
            Some(v) => *v += by,
            None => {
                self.keys.push(k.to_string());
                self.n.insert(k.to_string(), by);
            }
        }
    }

    pub fn get(&self, k: &str) -> i64 {
        self.n.get(k).copied().unwrap_or(0)
    }

    pub fn is_empty(&self) -> bool {
        self.keys.is_empty()
    }

    /// Only what STAYS is counted.
    pub fn retain(&mut self, stays: impl Fn(&str) -> bool) {
        self.keys.retain(|k| stays(k));
        self.n.retain(|k, _| stays(k));
    }

    /// `most_common(n)`: the most first, those counted as often in the order they were first counted.
    pub fn most_common(&self, n: usize) -> Vec<(String, i64)> {
        let mut v: Vec<(String, i64)> = self.keys.iter().map(|k| (k.clone(), self.n[k])).collect();
        v.sort_by_key(|(_, c)| std::cmp::Reverse(*c));
        v.truncate(n);
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_python_pattern_s_classes_are_python_s() {
        assert_eq!(
            pyre(r"a\sb[^\s'x]\w[\w.]\S\\s\d"),
            r"a[\s\x1c-\x1f]b[^\s\x1c-\x1f'x][\p{L}\p{N}_][\p{L}\p{N}_.][^\s\x1c-\x1f]\\s\d"
        );
        assert!(re(r"^a\sb$").is_match("a\x1cb"));
    }

    #[test]
    fn the_lead_in_is_taken_off_word_by_word() {
        assert_eq!(
            card_leads("那就把看板"),
            vec!["看板", "把看板", "就把看板", "那就把看板"]
        );
        assert_eq!(card_leads("please open x"), vec!["open x", "please open x"]);
        assert_eq!(card_leads("pleaseopen x"), vec!["pleaseopen x"]);
        assert_eq!(card_leads("好的例子"), vec!["例子", "的例子", "好的例子"]);
    }

    #[test]
    fn a_team_and_its_head_count_are_read_from_the_words() {
        for (t, want) in [
            ("继续派一队agent去优化flexyproxy", (true, None)),
            ("派三个agent一起做", (true, Some(3))),
            ("让 5 个 agents 并行", (true, Some(5))),
            ("用十二个agent", (true, Some(12))),
            ("用十个agent", (true, Some(10))),
            ("send a team of 4 to fix it", (true, Some(4))),
            ("Spin up a TEAM to do it", (true, None)),
            ("put 3 agents on it", (false, None)),
            ("a team player", (false, None)),
            ("组两个小队", (true, None)),
            ("派 ٣ 个 agent", (false, None)),
            ("派 ١٢ 个 agent", (true, Some(12))),
        ] {
            assert_eq!(team_asked(t), want, "{t}");
        }
    }

    #[test]
    fn a_question_is_looked_up_by_what_it_is_about() {
        let t = |q: &str| terms_of(q, 6);
        assert_eq!(
            t("What did we decide about RocksDB snapshots?"),
            vec!["RocksDB", "snapshots"]
        );
        assert_eq!(t("上周 garrulus 定了什么？"), vec!["garrulus"]);
        assert_eq!(t("没发的 7 个提交是哪些？"), vec!["没发", "提交"]);
        assert_eq!(t("how is v0.25.0 going"), vec!["v0.25.0", "going"]);
        assert!(t("what").is_empty() && t("").is_empty());
    }

    #[test]
    fn a_count_gives_the_first_counted_of_those_counted_as_often() {
        let mut c = Counter::default();
        for (k, n) in [("b", 1), ("a", 3), ("c", 3), ("b", 2)] {
            c.add(k, n);
        }
        // (as Python's Counter gives it: b reached three first)
        assert_eq!(
            c.most_common(2),
            vec![("b".to_string(), 3), ("a".to_string(), 3)]
        );
    }
}
