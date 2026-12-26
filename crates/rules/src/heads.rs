//! Where the headings of a Markdown text are. By them a file of instructions is parted into sections, and a section taken
//! out goes to the next heading: so what CommonMark (with GitHub's tables) takes for one is one here, and nothing else.
//! Gone through line by line, as its own rules say: what is open, a line goes on with or ends; what it begins, opens.

use std::borrow::Cow;
use std::sync::LazyLock;

use regex::Regex;

use crate::speak::plain;

/// Quotes and points of lists within each other, at most: what stands further in is words.
const DEEP: usize = 60;

/// A heading of a text: how deep it is, where it begins, where its lines end, and its words.
struct Head {
    deep: usize,
    from: usize,
    to: usize,
    words: String,
}

/// The headings of TEXT that stand in no quote and in no list: a line that begins with `#`, or a paragraph with a line of
/// nothing but `=` or `-` under it.
fn heads(text: &str) -> Vec<Head> {
    let (mut out, mut at) = (vec![], 0);
    let mut open = Open {
        text,
        ..Open::default()
    };
    for line in text.split_inclusive('\n') {
        let here = at;
        at += line.len();
        let l = spaced(line.trim_end_matches(['\n', '\r']));
        let Some((deep, from)) = open.line(&l, here) else {
            continue;
        };
        let words = match from == here {
            true => title_of(l.trim()),
            false => &text[from + leads(&text[from..here])..here],
        };
        out.push(Head {
            deep,
            from,
            to: at,
            words: plain(words),
        });
    }
    out
}

/// The headings of TEXT: how deep each is, where it begins, and its words.
pub fn headings(text: &str) -> Vec<(usize, usize, String)> {
    let all = heads(text).into_iter();
    all.map(|h| (h.deep, h.from, h.words)).collect()
}

/// How much of TEXT the heading it begins with takes, with the empty lines under it: 0 where it begins with none.
pub fn titled(text: &str) -> usize {
    let first = heads(text).into_iter().next().filter(|h| h.from == 0);
    let Some(to) = first.map(|h| h.to) else {
        return 0;
    };
    let under = text[to..].split_inclusive('\n');
    let empty = under.take_while(|l| l.trim().is_empty());
    to + empty.map(str::len).sum::<usize>()
}

/// How deep a heading LINE is, which begins with `#`; None: it is none.
pub fn heading(line: &str) -> Option<usize> {
    let deep = line.len() - line.trim_start_matches('#').len();
    let rest = &line[deep..];
    ((1..=6).contains(&deep) && (rest.is_empty() || rest.starts_with([' ', '\t']))).then_some(deep)
}

/// What the heading L says, which begins with `#`: without those, and without the ones after it that stand apart.
fn title_of(l: &str) -> &str {
    let l = l.trim_start_matches('#').trim();
    let bare = l.trim_end_matches('#');
    if bare.is_empty() || bare.ends_with([' ', '\t']) {
        bare
    } else {
        l
    }
}

/// L with spaces for its tabs, each as far as the next column of four.
fn spaced(l: &str) -> Cow<'_, str> {
    if !l.contains('\t') {
        return l.into();
    }
    let mut out = String::new();
    let mut n = 0;
    for c in l.chars() {
        let wide = if c == '\t' { 4 - n % 4 } else { 1 };
        match c {
            '\t' => out.extend(std::iter::repeat_n(' ', wide)),
            c => out.push(c),
        }
        n += wide;
    }
    out.into()
}

/// What a line may stand in.
enum Within {
    Quote,
    /// A point of a list: how far in what belongs to it stands, and whether there is anything of it yet.
    Point(usize, bool),
}

/// What the next line may go on with.
#[derive(Clone, Copy, Default)]
enum Leaf {
    #[default]
    Nothing,
    /// Words: where they begin, and how many cells their last line would have as a row of a table.
    Words(usize, usize),
    Table,
    /// The mark of the fence it began with, and how many of them.
    Code(char, usize),
    /// Whatever has one of these in it ends it; an empty line, where there are none.
    Html(&'static [&'static str]),
}

/// What is open in a text gone through line by line.
#[derive(Default)]
struct Open<'a> {
    text: &'a str,
    within: Vec<Within>,
    leaf: Leaf,
}

impl Open<'_> {
    /// L is the next line (without its end, `spaced`), and begins at AT: the heading it makes, how deep that is and where
    /// it begins, if it stands in nothing.
    fn line(&mut self, l: &str, at: usize) -> Option<(usize, usize)> {
        let (mut l, mut n) = (l, 0);
        for w in &self.within {
            let bare = l.trim_start_matches(' ');
            let far = l.len() - bare.len();
            l = match w {
                Within::Quote if far < 4 && bare.starts_with('>') => quoted(bare),
                Within::Point(_, true) if bare.is_empty() => "",
                Within::Point(wide, _) if !bare.is_empty() && far >= *wide => &l[*wide..],
                _ => break,
            };
            n += 1;
        }
        if n < self.within.len() {
            // (words that go on may do so without the marks of what they stand in)
            if matches!(self.leaf, Leaf::Words(..)) && !l.trim().is_empty() && !begins(l) {
                return None;
            }
            self.within.truncate(n);
            self.leaf = Leaf::Nothing;
        }
        match self.leaf {
            Leaf::Code(mark, many) => {
                let bare = l.trim_start_matches(' ');
                let ends = fence(bare)
                    .is_some_and(|(m, n, rest)| m == mark && n >= many && rest.is_empty());
                if ends && l.len() - bare.len() < 4 {
                    self.leaf = Leaf::Nothing;
                }
                return None;
            }
            Leaf::Html(ends) => {
                if ended(l, ends) {
                    self.leaf = Leaf::Nothing;
                }
                return None;
            }
            _ => {}
        }
        loop {
            let bare = l.trim_start_matches(' ');
            let far = l.len() - bare.len();
            if bare.is_empty() {
                self.leaf = Leaf::Nothing;
                return None;
            }
            for w in &mut self.within {
                if let Within::Point(_, any) = w {
                    *any = true;
                }
            }
            // (so far in it is code, or goes on with the words before it)
            if far > 3 {
                return None;
            }
            let words = match self.leaf {
                Leaf::Words(from, cells) => Some((from, cells)),
                _ => None,
            };
            let (top, more) = (self.within.is_empty(), self.within.len() < DEEP);
            if bare.starts_with('>') && more {
                self.leaf = Leaf::Nothing;
                self.within.push(Within::Quote);
                l = quoted(bare);
                continue;
            }
            if let Some(deep) = heading(bare) {
                self.leaf = Leaf::Nothing;
                return top.then_some((deep, at));
            }
            if let Some((mark, many, _)) = fence(bare) {
                self.leaf = Leaf::Code(mark, many);
                return None;
            }
            if let Some(ends) = html(bare, words.is_some()) {
                let done = !ends.is_empty() && ended(bare, ends);
                self.leaf = if done {
                    Leaf::Nothing
                } else {
                    Leaf::Html(ends)
                };
                return None;
            }
            if let (Some((from, _)), Some(deep)) = (words, underline(bare)) {
                // (one with words over it, that is)
                if from + leads(&self.text[from..at]) < at {
                    self.leaf = Leaf::Nothing;
                    return top.then_some((deep, from));
                }
            }
            if rule(bare) {
                self.leaf = Leaf::Nothing;
                return None;
            }
            if let Some(wide) = point(bare, words.is_some()).filter(|_| more) {
                self.leaf = Leaf::Nothing;
                self.within.push(Within::Point(far + wide, false));
                l = bare.get(wide..).unwrap_or("");
                continue;
            }
            self.leaf = match (self.leaf, words) {
                (Leaf::Table, _) => Leaf::Table,
                (_, Some((_, cells))) if parted(bare) == Some(cells) => Leaf::Table,
                (_, words) => Leaf::Words(words.map_or(at, |w| w.0), row(bare).len()),
            };
            return None;
        }
    }
}

/// What stands after the mark of the quote L.
fn quoted(l: &str) -> &str {
    let l = &l[1..];
    l.strip_prefix(' ').unwrap_or(l)
}

/// Whether L begins something of its own, so that no words go on with it.
fn begins(l: &str) -> bool {
    let bare = l.trim_start_matches(' ');
    l.len() - bare.len() < 4
        && (bare.starts_with('>')
            || heading(bare).is_some()
            || fence(bare).is_some()
            || html(bare, false).is_some()
            || rule(bare)
            || point(bare, false).is_some())
}

/// The fence L is: its mark, how many of them, and what stands after them.
fn fence(l: &str) -> Option<(char, usize, &str)> {
    let mark = l.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let rest = l.trim_start_matches(mark);
    let many = l.len() - rest.len();
    (many >= 3 && !(mark == '`' && rest.contains('`'))).then_some((mark, many, rest.trim()))
}

/// How deep a heading the words over L are, a line of nothing but `=` or `-`.
fn underline(l: &str) -> Option<usize> {
    let l = l.trim_end();
    [('=', 1), ('-', 2)]
        .iter()
        .find(|(m, _)| l.trim_matches(*m).is_empty())
        .map(|(_, deep)| *deep)
}

/// How much of a paragraph, the WORDS, says only where links lead to (`[a]: https://…`): that stands at its beginning, and
/// is no words of it.
fn leads(words: &str) -> usize {
    static ONE: LazyLock<Regex> = LazyLock::new(|| {
        // (the name of a link, its address, and what it is called: each may stand on a line of its own)
        let name = r"\[\s*(?:[^\[\]\\\s]|\\.)(?:[^\[\]\\]|\\.)*\]:[ \t]*(?:\r?\n)?[ \t]*";
        let bit = r"\\\S|\((?:[^\s()\\]|\\\S)*\)";
        let to = format!(r"(?:<(?:[^<>\n\\]|\\.)*>|(?:[^\s<()\\]|{bit})(?:[^\s()\\]|{bit})*)");
        let called = r#""(?:[^"\\]|\\(?s:.))*"|'(?:[^'\\]|\\(?s:.))*'|\((?:[^()\\]|\\(?s:.))*\)"#;
        let called = format!(r"(?:(?:[ \t]+(?:\r?\n)?|\r?\n)[ \t]*(?:{called}))?");
        Regex::new(&format!(r"^[ \t]*{name}{to}{called}[ \t]*(?:\r?\n|$)"))
            .expect("a pattern of ours")
    });
    let mut at = 0;
    while let Some(one) = ONE.find(&words[at..]).filter(|m| !m.is_empty()) {
        at += one.end();
    }
    at
}

/// Whether L is a line across the page: three of a mark or more, apart or not.
fn rule(l: &str) -> bool {
    let bare: Vec<char> = l.chars().filter(|c| *c != ' ').collect();
    bare.len() > 2 && matches!(bare[0], '-' | '*' | '_') && bare.iter().all(|c| *c == bare[0])
}

/// How far in the words of the point L stand, where it is one. Of a paragraph that GOES ON only one that has words and,
/// if it has a number, is the first makes a list.
fn point(l: &str, goes_on: bool) -> Option<usize> {
    let digits = l.len() - l.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let marks: &[char] = if digits == 0 {
        &['-', '+', '*']
    } else {
        &['.', ')']
    };
    if digits > 9 || !l[digits..].starts_with(marks) {
        return None;
    }
    let rest = &l[digits + 1..];
    let bare = rest.trim_start_matches(' ');
    let far = rest.len() - bare.len();
    if bare.is_empty() {
        return (!goes_on).then_some(digits + 2);
    }
    if far == 0 || goes_on && digits > 0 && l[..digits].parse() != Ok(1) {
        return None;
    }
    Some(digits + 1 + if far > 4 { 1 } else { far })
}

/// The cells of L as a row of a table.
fn row(l: &str) -> Vec<&str> {
    let l = l.trim();
    let l = l.strip_prefix('|').unwrap_or(l);
    let (mut out, mut from) = (vec![], 0);
    for (i, _) in l.match_indices('|') {
        if !l[..i].ends_with('\\') {
            out.push(&l[from..i]);
            from = i + 1;
        }
    }
    if from < l.len() || out.is_empty() {
        out.push(&l[from..]);
    }
    out
}

/// How many cells the line L parts the head of a table from its rows by; None: it is no such line.
fn parted(l: &str) -> Option<usize> {
    let all = row(l);
    let drawn = |c: &str| {
        let c = c.trim();
        let c = c.strip_prefix(':').unwrap_or(c);
        let c = c.strip_suffix(':').unwrap_or(c);
        !c.is_empty() && c.trim_matches('-').is_empty()
    };
    (l.contains('|') && all.iter().all(|c| drawn(c))).then_some(all.len())
}

/// The tags that begin HTML wherever they begin a line.
const BLOCKS: &str = " address article aside base basefont blockquote body caption center col colgroup dd details dialog \
    dir div dl dt fieldset figcaption figure footer form frame frameset h1 h2 h3 h4 h5 h6 head header hr html iframe \
    legend li link main menu menuitem nav noframes ol optgroup option p param search section summary table tbody td tfoot \
    th thead title tr track ul ";

/// What ends the HTML that L begins (`Leaf::Html`); None: it begins none. A tag that is not a block's does so only where
/// nothing else stands in its line, and no paragraph GOES ON.
fn html(l: &str, goes_on: bool) -> Option<&'static [&'static str]> {
    static TAG: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            r#"^<(?:/[a-z][a-z0-9-]*\s*|[a-z][a-z0-9-]*(?:\s+[a-z_:][a-z0-9_.:-]*"#,
            r#"(?:\s*=\s*(?:[^\s"'=<>`]+|'[^']*'|"[^"]*"))?)*\s*/?)>\s*$"#,
        ))
        .expect("a pattern of ours")
    });
    let low = l.strip_prefix('<')?.to_ascii_lowercase();
    let word = low.trim_start_matches('/');
    let (name, rest) = word.split_at(
        word.find(|c: char| !c.is_ascii_alphanumeric())
            .unwrap_or(word.len()),
    );
    let whole = rest.is_empty() || rest.starts_with([' ', '>']);
    match name {
        "script" | "pre" | "style" | "textarea" if whole && !low.starts_with('/') => {
            return Some(&["</script>", "</pre>", "</style>", "</textarea>"]);
        }
        _ if low.starts_with("!--") => return Some(&["-->"]),
        _ if low.starts_with('?') => return Some(&["?>"]),
        _ if l.starts_with("<![CDATA[") => return Some(&["]]>"]),
        _ if low.starts_with('!') && low[1..].starts_with(|c: char| c.is_ascii_lowercase()) => {
            return Some(&[">"]);
        }
        _ => {}
    }
    let block =
        !name.is_empty() && low.len() - word.len() < 2 && BLOCKS.contains(&format!(" {name} "));
    let begins = block && (whole || rest.starts_with("/>"));
    (begins || !goes_on && TAG.is_match(&format!("<{low}"))).then_some(&[])
}

/// Whether L has what ends HTML that goes on to one of ENDS.
fn ended(l: &str, ends: &[&str]) -> bool {
    match ends {
        [] => l.trim().is_empty(),
        ends => {
            let low = l.to_ascii_lowercase();
            ends.iter().any(|e| low.contains(e))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(t: &str) -> Vec<String> {
        let all = headings(t).into_iter();
        all.map(|(deep, at, title)| format!("{deep}:{at}:{title}"))
            .collect()
    }

    #[test]
    fn a_heading_is_one_of_both_kinds() {
        assert_eq!(
            of("## One ##\n\nOver *all*\n===\nwords\n\nTwo\n  -----  \n"),
            ["2:0:One", "1:11:Over *all*", "2:33:Two"]
        );
        // (its words may stand on several lines, set in or not, and begin with what looks like a tag)
        assert_eq!(
            of("a\n\nTests for\r\n     the `helper`\r\n---\nb\n***\nc\nd\n==\n"),
            ["2:3:Tests for the helper", "1:43:c d"]
        );
        assert_eq!(
            of("Run tests for\n<kbd>Enter</kbd> handlers\n-----\n"),
            ["2:0:Run tests for <kbd>Enter</kbd> handlers"]
        );
        // (a mark that belongs to a word stays)
        assert_eq!(
            of("## C#\n## C\n## C# #\n##\n## ##\n"),
            ["2:0:C#", "2:6:C", "2:11:C#", "2:19:", "2:22:"]
        );
        // (where links lead to is no word of it)
        assert_eq!(
            of("[a]: /x (one\ntwo)\n[b]: /y_(z)\nTitle\n---\n"),
            ["2:0:Title"]
        );
        // (a rule under a point, a quote, code, a comment, where links lead to, and after an empty line)
        for t in [
            "- a\n---\n",
            "a\n- b\n---\n",
            "***\n---\n",
            "- a\nb\n---\n",
            "1. a\n---\n",
            "> a\n---\n",
            "    a\n---\n",
            "```\na\n---\n```\n---\n",
            "<!-- a\n## b\n\nc\n---\n-->\n---\n",
            "[a]: /x\n[b]:\n  /y 'z'\n---\n",
            "a\n\n---\n",
        ] {
            assert_eq!(of(t), [""; 0], "{t}");
        }
        // (or under a table, as GitHub has it; one cell and a line parts no table)
        let rows = "| a | b |\n|---|:-:|\n| 1 | 2 |\n---\n";
        assert_eq!(of(rows), [""; 0]);
        assert_eq!(of(&format!("words\n{rows}\nc | d\n--|--\n---\n")), [""; 0]);
        assert_eq!(of("| a |\n---\n"), ["2:0:a ·"]);
        assert_eq!(of("a | b\n|---|\nc\n---\n").len(), 1);
    }

    #[test]
    fn what_stands_under_the_heading_a_text_begins_with() {
        for (t, under) in [
            ("## One\n\n\nwords\n\nmore\n", "words\n\nmore\n"),
            ("One\r\n---\r\n\r\nwords\r\n", "words\r\n"),
            ("One\ntwo\n---\nwords\n", "words\n"),
            ("# One\nTwo\n---\n", "Two\n---\n"),
            ("#", ""),
            ("One\n===", ""),
            ("- a\n---\nwords\n", "- a\n---\nwords\n"),
            ("words\n\n# One\n", "words\n\n# One\n"),
            ("", ""),
        ] {
            assert_eq!(&t[titled(t)..], under, "{t}");
        }
    }

    /// Some hundred texts put together at random, and what another reader of CommonMark says of them (headings.py): how
    /// deep each heading is, its first line and its last. One read from where a heading begins says the same of that.
    #[test]
    fn a_heading_is_what_commonmark_says_is_one() {
        let all: Vec<[String; 2]> =
            serde_json::from_str::<Vec<serde_json::Value>>(include_str!("../tests/headings.json"))
                .unwrap()
                .iter()
                .map(|x| [0, 1].map(|n| x[n].as_str().unwrap().to_string()))
                .collect();
        assert!(all.len() > 400);
        for [t, said] in all {
            let line = |at: usize| t[..at].matches('\n').count() + 1;
            let ours = headings(&t).into_iter().map(|(deep, from, _)| {
                let whole = t[from..][..titled(&t[from..])].trim_end();
                format!("{deep}:{}-{}", line(from), line(from + whole.len()))
            });
            assert_eq!(ours.collect::<Vec<_>>().join(" "), said, "{t}");
        }
    }
}
