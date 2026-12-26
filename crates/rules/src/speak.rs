//! What a piece of instructions is about, and which models it names where it speaks of reviews or of sub-agents: told
//! by its words. No model is asked.

use std::sync::LazyLock;

use regex::Regex;

use crate::heads::heading;

/// What a piece can be about, in the order the page lists them; `other`: none of them.
pub const SUBJECTS: [&str; 9] = [
    "review", "subs", "model", "ship", "test", "look", "say", "safe", "other",
];

/// (a word of Latin letters begins and ends where another letter of theirs does not follow: Chinese beside it is no
/// letter of it, `用opus` names a model)
static WORDS: LazyLock<Vec<(&str, Regex)>> = LazyLock::new(|| {
    let re = |han: &str, latin: &str| {
        Regex::new(&format!(r"(?i)(?:{han})|(?-u:\b)(?:{latin})")).expect("a pattern of ours")
    };
    vec![
        (
            "review",
            re(
                "复查|审查|评审|复核|审阅",
                r"reviews?(?-u:\b)|review(?:ed|ers?|ing)(?-u:\b)|second (?:look|opinion)",
            ),
        ),
        (
            "subs",
            re(
                r"子\s*(?:agent|代理|智能体)|执行工",
                r"sub-?agents?(?-u:\b)|worker-[a-z]|delegat",
            ),
        ),
        (
            "model",
            re(
                "模型|思考强度",
                r"models?(?-u:\b)|effort(?-u:\b)|(?:opus|sonnet|haiku|fable)(?-u:\b)|gpt-?\d",
            ),
        ),
        (
            "ship",
            re(
                "合并|合入|发版|发布|推送|部署|提交|分支|远端",
                r"merg|releas|publish|deploy|push|commit|branch|worktree|testflight",
            ),
        ),
        (
            "test",
            re(
                "测试|检查|验证",
                r"tests?(?-u:\b)|testing(?-u:\b)|checks?(?-u:\b)|verif|lint",
            ),
        ),
        (
            "look",
            re(
                "界面|页面|样式|排版|配色|布局|字体|设计|图标",
                r"ui(?-u:\b)|ux(?-u:\b)|design|layout|css(?-u:\b)|screens?(?-u:\b)|icons?(?-u:\b)",
            ),
        ),
        (
            "say",
            re(
                "中文|英文|语言|回复|文案|措辞|用词",
                r"repl(?:y|ies)(?-u:\b)|language|chinese|english|wording|tone(?-u:\b)|terms?(?-u:\b)",
            ),
        ),
        (
            "safe",
            re(
                "密钥|密码|权限|删除|隐私|安全|凭据",
                r"secrets?(?-u:\b)|keys?(?-u:\b)|passwords?(?-u:\b)|permissions?(?-u:\b)|delet|privacy|credential",
            ),
        ),
    ]
});

/// Whether TEXT speaks of the subject OF.
pub fn speaks(of: &str, text: &str) -> bool {
    WORDS.iter().any(|(s, re)| *s == of && re.is_match(text))
}

/// A model as a text names it: whose it is (`claude`, `codex`), its family (`opus`; `sol`), and its version (`5.6`),
/// '' for what the text does not say.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Named {
    pub maker: &'static str,
    pub family: String,
    pub version: String,
}

impl Named {
    /// Whether this and OTHER can be one model: what both of them say is the same.
    pub fn is(&self, other: &Named) -> bool {
        let same = |a: &str, b: &str| a.is_empty() || b.is_empty() || a == b;
        self.maker == other.maker
            && same(&self.family, &other.family)
            && same(&self.version, &other.version)
    }

    /// In the words its maker uses: `Opus 5.6`, `gpt-6.2-sol`.
    pub fn said(&self) -> String {
        if self.maker == "codex" {
            let tail = Some(&self.family).filter(|f| !f.is_empty());
            return format!(
                "gpt-{}{}",
                self.version,
                tail.map_or(String::new(), |f| format!("-{f}"))
            );
        }
        let mut f = self.family.chars();
        let name: String = f
            .next()
            .map(|c| c.to_uppercase().chain(f).collect())
            .unwrap_or_default();
        format!("{name} {}", self.version).trim().to_string()
    }
}

/// `opus`, `Opus 5.6`, `claude-opus-5-6`; `gpt-6.2-sol`, `GPT-6.2`, `6.3-astra`.
static MODELS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"(?i)(?-u:\b)(?P<claude>fable|opus|sonnet|haiku)(?-u:\b)(?:[ -]?(?P<major>[0-9]{1,8})(?:[.-](?P<minor>[0-9]{1,8}))?)?",
        r"|(?-u:\b)gpt[ -]?(?P<gpt>[0-9]{1,2}(?:\.[0-9]{1,2})?)(?P<tail>(?:-[a-z][a-z0-9]*)*)",
        r"|(?-u:\b)(?P<bare>[0-9]{1,2}\.[0-9]{1,2})-(?P<kind>astra|sol|terra|luna|codex|mini)(?-u:\b)",
    ))
    .expect("a pattern of ours")
});

/// The models TEXT names, each once, in the order they come.
pub fn named(text: &str) -> Vec<Named> {
    let mut out: Vec<Named> = vec![];
    for c in MODELS.captures_iter(text) {
        let part = |k: &str| c.name(k).map_or("", |m| m.as_str());
        // (a version has one or two digits: `2025` after a name is a year, `20251001` a day)
        let short = |k: &str| Some(part(k)).filter(|v| matches!(v.len(), 1 | 2));
        let one = if !part("claude").is_empty() {
            let version = match (short("major"), short("minor")) {
                (Some(a), Some(b)) => format!("{a}.{b}"),
                (Some(a), None) => a.to_string(),
                _ => String::new(),
            };
            Named {
                maker: "claude",
                family: part("claude").to_lowercase(),
                version,
            }
        } else {
            let (version, tail) = match part("gpt") {
                "" => (part("bare"), part("kind")),
                v => (v, part("tail").trim_start_matches('-')),
            };
            Named {
                maker: "codex",
                family: tail.to_lowercase(),
                version: version.to_string(),
            }
        };
        if !out.contains(&one) {
            out.push(one);
        }
    }
    out
}

/// What a piece says: what it is about (`SUBJECTS`: two at most by its title, and reviews and sub-agents wherever it
/// names a model for them; by its first words where neither says anything), and the models it names for each of those
/// two.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Says {
    pub about: Vec<&'static str>,
    pub review: Vec<Named>,
    pub subs: Vec<Named>,
}

/// TITLE and TEXT (a piece of Markdown) gone through; FIRST: its first words, for one whose title says nothing.
pub fn says(title: &str, first: &str, text: &str) -> Says {
    let of = |t: &str| -> Vec<&'static str> {
        let all = SUBJECTS.iter().filter(|s| speaks(s, t));
        all.copied().take(2).collect()
    };
    let (mut about, by_first) = (of(title), of(first));
    let of = |what: &str| {
        let mut out: Vec<Named> = vec![];
        for m in under(what, title, text) {
            if !out.contains(&m) {
                out.push(m);
            }
        }
        out
    };
    let (review, subs) = (of("review"), of("subs"));
    for (what, models) in [("subs", &subs), ("review", &review)] {
        if !models.is_empty() && !about.contains(&what) {
            about.push(what);
        }
    }
    if about.is_empty() {
        about = by_first;
    }
    if about.is_empty() {
        about.push("other");
    }
    about.sort_by_key(|a| SUBJECTS.iter().position(|s| s == a));
    Says {
        about,
        review,
        subs,
    }
}

/// The models TEXT names where it speaks of WHAT: in a paragraph, a point of a list or a row of a table that speaks of
/// it itself, or that stands under a heading (or a TITLE) that does. One that is to review is no word on sub-agents,
/// whoever it is: "if Codex cannot, `worker-opus`" under "Reviews", a table's row "Review | Codex" under "Sub-agents".
fn under(what: &str, title: &str, text: &str) -> Vec<Named> {
    let of = |t: &str| (speaks("review", t), speaks("subs", t));
    // (what stands over a block, the widest first: how deep it is, and which of the two it speaks of)
    let mut heads: Vec<(usize, (bool, bool))> = vec![(0, of(title))];
    let mut out = vec![];
    for b in blocks(text) {
        if let Some(deep) = heading(&b) {
            heads.retain(|(d, _)| *d < deep);
            heads.push((deep, of(&b)));
        }
        let (review, subs) = of(&b);
        let near = heads.iter().rev().map(|(_, s)| *s).find(|s| s.0 || s.1);
        let speaks = match what {
            "review" => review || heads.iter().any(|(_, s)| s.0),
            _ if review => false,
            _ => match near {
                Some((true, over)) => subs && over,
                Some(_) => true,
                None => subs,
            },
        };
        if speaks {
            out.extend(named(&b));
        }
    }
    out
}

/// The effort TEXT names beside the model M (the first in the paragraph, the point or the row that names M; '' for
/// none), and whether it says there that Fast is on or off.
pub fn beside(text: &str, m: &Named) -> (String, Option<bool>) {
    static EFFORT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)(?-u:\b)(low|medium|high|xhigh|max)(?-u:\b)").expect("a pattern of ours")
    });
    static FAST: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?i)(不开|不用|不要|没有|关掉|(?-u:\b)(?:without|no|not))?\s*(?-u:\b)fast(?-u:\b)",
        )
        .expect("a pattern of ours")
    });
    let all = blocks(text);
    let Some(b) = all.iter().find(|b| named(b).contains(m)) else {
        return Default::default();
    };
    let effort = EFFORT
        .captures(b)
        .map_or(String::new(), |c| c[1].to_lowercase());
    (effort, FAST.captures(b).map(|c| c.get(1).is_none()))
}

/// How many rounds TEXT says there are to be at most; 0 where it says none.
pub fn rounds(text: &str) -> u64 {
    const HAN: &str = "一二三四五六七八九";
    const LATIN: [&str; 5] = ["one", "two", "three", "four", "five"];
    static MOST: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            r"(?i)(?:最多|至多|不超过)\s*([1-9一二两三四五六七八九])\s*轮",
            r"|(?-u:\b)(?:at most|up to|no more than)\s+([1-9]|one|two|three|four|five)\s+rounds?(?-u:\b)",
        ))
        .expect("a pattern of ours")
    });
    let Some(c) = MOST.captures(text) else {
        return 0;
    };
    let n = c
        .get(1)
        .or(c.get(2))
        .map_or("", |m| m.as_str())
        .to_lowercase();
    let at = |i: Option<usize>| i.map(|i| i as u64 + 1);
    n.parse()
        .ok()
        .or_else(|| (n == "两").then_some(2))
        .or_else(|| at(LATIN.iter().position(|w| *w == n)))
        .or_else(|| at(HAN.chars().position(|h| n.starts_with(h))))
        .unwrap_or(0)
}

/// What a line of Markdown is, by those before it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Line {
    Words,
    /// One that opens or closes code.
    Fence,
    Code,
    /// Of a comment (`<!-- … -->`), which Claude Code hands to no session.
    Aside,
}

/// What is open in a text gone through line by line: code, by the mark of its fence and how many of them, or a comment.
#[derive(Default)]
pub struct Fences {
    code: Option<(char, usize)>,
    aside: bool,
}

impl Fences {
    /// What LINE is, the next of the text. (As Markdown has it: code ends at a fence of the mark it began with, as long
    /// at least, and nothing after it; marks that close again on the line they open on are code within a line. A comment
    /// that begins a line goes on to the line that ends it.)
    pub fn of(&mut self, line: &str) -> Line {
        let l = line.trim();
        if self.aside || self.code.is_none() && l.starts_with("<!--") {
            let after = l.rfind("-->").map(|n| l[n + 3..].trim());
            self.aside = after.is_none();
            return match after {
                Some(words) if !words.is_empty() => Line::Words,
                _ => Line::Aside,
            };
        }
        let mark = l.chars().next().filter(|c| matches!(c, '`' | '~'));
        let rest = l.trim_start_matches(|c| Some(c) == mark);
        let many = l.len() - rest.len();
        match (self.code, mark) {
            (None, Some(m)) if many >= 3 && !(m == '`' && rest.contains('`')) => {
                self.code = Some((m, many));
                Line::Fence
            }
            (None, _) => Line::Words,
            (Some((o, n)), Some(m)) if m == o && many >= n && rest.is_empty() => {
                self.code = None;
                Line::Fence
            }
            _ => Line::Code,
        }
    }
}

/// Whether L begins something by itself: a heading, a point of a list, a quote, a row of a table.
fn begins(l: &str) -> bool {
    let point =
        l.starts_with(['-', '*', '+', '>', '|']) && l[1..].starts_with([' ', '\t', '|', '-', ':']);
    let digits = l.trim_start_matches(|c: char| c.is_ascii_digit());
    point || heading(l).is_some() || (digits.len() < l.len() && digits.starts_with(['.', ')']))
}

/// TEXT by what belongs together: a heading, a point of a list, a row of a table, a paragraph, each on one line
/// however it is wrapped; of code, each line.
fn blocks(text: &str) -> Vec<String> {
    let (mut out, mut fences, mut open): (Vec<String>, _, bool) =
        (vec![], Fences::default(), false);
    for line in text.lines() {
        let (l, what) = (line.trim(), fences.of(line));
        if matches!(what, Line::Fence | Line::Aside) || l.is_empty() {
            open = false;
            continue;
        }
        let code = what == Line::Code;
        match out.last_mut().filter(|_| open && !code && !begins(l)) {
            Some(last) => {
                last.push(' ');
                last.push_str(l);
            }
            None => out.push(l.to_string()),
        }
        open = !code && heading(l).is_none();
    }
    out
}

/// The first words of TEXT (Markdown), without its marks, MOST characters of them.
pub fn first(text: &str, most: usize) -> String {
    let mut fences = Fences::default();
    for line in text.lines() {
        let code = fences.of(line) != Line::Words;
        let l = line.trim();
        let rule = l
            .chars()
            .all(|c| matches!(c, '-' | '=' | '*' | '_' | '|' | ':' | ' '));
        if code || rule || heading(l).is_some() {
            continue;
        }
        let l = l.trim_start_matches(['>', '|', ' ']);
        let l = ["- [ ] ", "- [x] ", "- ", "* ", "+ "]
            .iter()
            .find_map(|m| l.strip_prefix(m))
            .unwrap_or(l);
        let said = plain(l);
        if !said.is_empty() {
            return cut(&said, most);
        }
    }
    String::new()
}

/// A line without the marks of Markdown: its bold, its code, and of a link its words.
pub fn plain(line: &str) -> String {
    static LINK: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\[([^\[\]]+)\]\([^()\s]*\)").expect("a pattern of ours"));
    let t = LINK.replace_all(line, "$1");
    t.replace("**", "")
        .replace("__", "")
        .replace('`', "")
        .trim_matches([' ', '\t', '|'])
        .replace('|', " · ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// T in MOST characters at most, its cut shown.
pub fn cut(t: &str, most: usize) -> String {
    if t.chars().count() <= most {
        return t.to_string();
    }
    let mut out: String = t.chars().take(most.saturating_sub(1)).collect();
    out.push('…');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_ends_at_a_fence_like_the_one_it_began_with() {
        let mut f = Fences::default();
        let mut of = |t: &str| -> String {
            let all = t.lines().map(|l| match f.of(l) {
                Line::Words => 'w',
                Line::Fence => 'f',
                Line::Code => 'c',
                Line::Aside => 'a',
            });
            all.collect()
        };
        assert_eq!(of("a\n```npm test```\n`x`\n~~ no ~~"), "wwww");
        assert_eq!(of("````md\n```\n# x\n```\n````\nb"), "fcccfw");
        assert_eq!(of("  ~~~ sh `x`\n```\n~~~ no\n~~~~\nb"), "fccfw");
        assert_eq!(
            of("<!-- a -->\n<!--\n```\n# x\n--> b\nc <!-- d\ne"),
            "aaaawww"
        );
    }

    fn names(t: &str) -> Vec<String> {
        named(t).iter().map(Named::said).collect()
    }

    #[test]
    fn a_model_is_known_however_it_is_named() {
        for (text, want) in [
            ("用opus写", vec!["Opus"]),
            ("Opus 5.6（effort high）", vec!["Opus 5.6"]),
            ("model: claude-opus-5-6", vec!["Opus 5.6"]),
            ("claude-haiku-4-5-20251001", vec!["Haiku 4.5"]),
            ("sonnet 2025, haiku", vec!["Sonnet", "Haiku"]),
            ("`worker-opus` or worker-sonnet", vec!["Opus", "Sonnet"]),
            (
                "gpt-6.2-sol, 不再用 6.3-astra；GPT-6.2-Sol again",
                vec!["gpt-6.2-sol", "gpt-6.3-astra"],
            ),
            ("GPT 6 or gpt6.1", vec!["gpt-6", "gpt-6.1"]),
            ("version 0.62.0-beta, opuscule, 6.2-foo", vec![]),
        ] {
            assert_eq!(names(text), want, "{text}");
        }
    }

    #[test]
    fn two_names_are_one_model_where_what_both_say_is_the_same() {
        let one = |t: &str| named(t).remove(0);
        for (a, b, same) in [
            ("opus", "claude-opus-5-6", true),
            ("opus 5.5", "claude-opus-5-6", false),
            ("sonnet", "opus", false),
            ("gpt-6.2", "gpt-6.2-sol", true),
            ("gpt-6.3-astra", "gpt-6.2-sol", false),
        ] {
            assert_eq!(one(a).is(&one(b)), same, "{a} {b}");
        }
    }

    #[test]
    fn a_piece_names_models_for_a_review_only_where_it_speaks_of_one() {
        let said = |title: &str, text: &str| {
            let s = says(title, &first(text, 80), text);
            let of = |v: &[Named]| v.iter().map(Named::said).collect::<Vec<_>>().join(" ");
            (s.about.join(" "), of(&s.review), of(&s.subs))
        };
        // (under a title that says it; wrapped lines are one paragraph; a point of a list is one by itself)
        assert_eq!(
            said("独立复查", "都交给 Codex，\n模型 gpt-6.2-sol。"),
            ("review".into(), "gpt-6.2-sol".into(), "".into())
        );
        assert_eq!(
            said(
                "How we work",
                "- Reviews by another agent:\n  gpt-6.3-astra\n- Writing on opus\n\n### Sub-agents\n\nUse sonnet."
            ),
            (
                "review subs".into(),
                "gpt-6.3-astra".into(),
                "Sonnet".into()
            )
        );
        // (a heading holds for what is under it, until one as deep)
        assert_eq!(
            said(
                "Rules",
                "### Review\n\nBy opus.\n\n#### Rounds\n\nhaiku\n\n### Text\n\nsonnet"
            ),
            ("review".into(), "Opus Haiku".into(), "".into())
        );
        // (a table's row; code; words that only look alike)
        assert_eq!(
            said("分工", "| 独立复查 | Codex `gpt-6.2-sol` |\n| 写 | opus |").1,
            "gpt-6.2-sol"
        );
        // (a sub-agent that is to review is a reviewer, under either title; a title of both leaves it to each line)
        assert_eq!(
            said(
                "独立复查",
                "由 gpt-6.2-sol 做。\n\n- 跑不成时退回 `worker-opus`"
            ),
            ("review".into(), "gpt-6.2-sol Opus".into(), "".into())
        );
        assert_eq!(
            said(
                "派子 agent",
                "| 省 token | `worker-sonnet` |\n| 独立复查 | gpt-6.2-sol |"
            ),
            ("review subs".into(), "gpt-6.2-sol".into(), "Sonnet".into())
        );
        assert_eq!(
            said(
                "复查和子 agent",
                "复查用 opus。\n\n子 agent 用 haiku。\n\n别的用 fable。"
            )
            .2,
            "Haiku"
        );
        assert_eq!(
            said("Layout", "Preview it on opus. A reviewable thing."),
            ("look".into(), "".into(), "".into())
        );
        assert_eq!(said("版权署名", "只写一行。").0, "other");
        assert_eq!(said("", "提交说明用英文").0, "ship say");
        assert_eq!(said("改代码用 worktree", "opus").0, "ship");
    }

    #[test]
    fn what_stands_beside_a_model_is_its_effort_and_fast() {
        let text = "Reviews at high.\n\n- by Codex, `gpt-6.2-sol`, 力度 xhigh，不开 Fast\n- never gpt-6.3-astra\n- opus, max, Fast\n";
        for (n, want) in [
            (0, ("xhigh", Some(false))),
            (1, ("", None)),
            (2, ("max", Some(true))),
        ] {
            let (effort, fast) = beside(text, &named(text)[n]);
            assert_eq!((effort.as_str(), fast), want, "{n}");
        }
        assert_eq!(beside(text, &named("haiku")[0]), Default::default());
    }

    #[test]
    fn how_many_rounds_a_text_allows() {
        for (text, want) in [
            ("复查最多3轮，或者没有严重问题就合入", 3),
            ("最多两轮", 2),
            ("不超过 五 轮", 5),
            ("at most three rounds, merge when", 3),
            ("Up to 2 rounds", 2),
            ("three rounds were run", 0),
            ("第 3 轮", 0),
        ] {
            assert_eq!(rounds(text), want, "{text}");
        }
    }

    #[test]
    fn the_first_words_are_read_without_their_marks() {
        for (text, want) in [
            (
                "\n---\n# Title\n\n- **Only** `one` [line](x.md).\nMore",
                "Only one line.",
            ),
            ("```\ncode\n```\n> Quoted", "Quoted"),
            ("| a | b |", "a · b"),
            ("| --- |\n", ""),
            ("一二三四五六", "一二三…"),
        ] {
            assert_eq!(
                first(text, 14.min(if want.ends_with('…') { 4 } else { 14 })),
                cut(want, 14)
            );
        }
    }
}
