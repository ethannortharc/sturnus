//! A command line read into its parts, as a shell (bash or zsh) reads it: its commands and how they hang together, the
//! words of each and what stands within them. Nothing is run and nothing is put in here: that is `shell`'s.

/// How deep what stands within a line is gone into: no line of anybody's makes the reading of it long.
const DEEP: usize = 24;

/// A part of a word.
#[derive(Debug)]
pub enum Part {
    Text(String),
    /// `~`
    Home,
    /// `$NAME`, with what comes of it where it is not set (`${NAME:-…}`), and whether it is between quotes
    Var(String, Option<Or>, bool),
    /// `$(…)`, `` `…` ``, `<(…)`: what it runs
    Run(List),
    /// what only the shell itself would know
    Unknown(Fault),
}

/// What comes of a variable that is not set.
#[derive(Debug)]
pub struct Or {
    /// one that is empty is as good as none (`:-`)
    pub empty: bool,
    /// it is set to that (`=`)
    pub set: bool,
    /// what stands for it; None: the shell is left (`?`)
    pub parts: Option<Vec<Part>>,
}

/// When the shell is left at a word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    Never,
    /// after `set -u`, at a variable that is not set
    Unset,
    /// at a sum that has no answer, and in zsh at the `~` of nobody
    Ever,
}

#[derive(Debug, Default)]
pub struct Word {
    /// NAME, where the word begins `NAME=`
    pub set: Option<String>,
    pub parts: Vec<Part>,
    pub quoted: bool,
    /// it stands for names of files, or for several words
    pub glob: bool,
    /// it is a pattern: zsh leaves the line where no file has such a name
    pub wild: bool,
    /// what NAME is set to is a list
    pub list: bool,
}

/// Commands one after another.
pub type List = Vec<Chain>;

/// Commands that hang together by `&&` and `||`.
#[derive(Debug)]
pub struct Chain {
    pub first: Pipe,
    pub rest: Vec<(Join, Pipe)>,
    /// it is not waited for (`&`)
    pub apart: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Join {
    And,
    Or,
}

#[derive(Debug, Default)]
pub struct Pipe {
    /// `!`: well is badly, and badly is well
    pub not: bool,
    pub steps: Vec<Step>,
}

/// A command, with the files it reads and writes.
#[derive(Debug)]
pub struct Step {
    pub what: What,
    pub aside: Vec<Aside>,
}

/// What a command reads from or writes to, by a sign of its own.
#[derive(Debug)]
pub struct Aside {
    pub sign: Sign,
    /// it is what the command reads when it is told of no file (`<`, `0<`)
    pub input: bool,
    pub word: Word,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sign {
    /// `<`
    In,
    /// `>`, `>>`, `&>` and their like
    Out,
    /// `2>&1`, `<&-`: one that is open already; or `>&x`
    Same,
    /// `<<E`, `<<<`: a text of the line's own
    Text,
}

#[derive(Debug)]
pub enum What {
    Simple {
        sets: Vec<Word>,
        words: Vec<Word>,
    },
    /// `{ … }`
    Group(List),
    /// `( … )`
    Apart(List),
    If {
        arms: Vec<(List, List)>,
        last: Option<List>,
    },
    While {
        until: bool,
        ask: List,
        body: List,
    },
    /// OVER: None where the line does not say it (`for x; do`)
    For {
        name: String,
        over: Option<Vec<Word>>,
        body: List,
    },
    Case {
        word: Word,
        arms: Vec<List>,
    },
    Named(String, std::rc::Rc<Step>),
    /// `[[ … ]]`, and how many of its words are surely asked for: what stands after `&&` or `||` may not be
    Test(Vec<Word>, usize),
    /// `(( … ))`, as it is written
    Sum(String),
    /// what a name stands for that was perhaps given another meaning
    Unknown,
}

/// A line as it was read.
pub struct Read {
    pub list: List,
    /// something in it is not closed
    pub open: bool,
    /// it is no line of a shell's, or none that is known here
    pub odd: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stop {
    Word,
    Quote,
    Brace,
}

struct Reader<'a> {
    c: &'a [char],
    i: usize,
    deep: usize,
    /// the texts that begin with the next line: the word each ends with, and whether tabs before it are let go
    texts: Vec<(String, bool)>,
    open: bool,
    odd: bool,
}

const KEYS: [&str; 27] = [
    "if",
    "then",
    "elif",
    "else",
    "fi",
    "while",
    "until",
    "do",
    "done",
    "for",
    "select",
    "case",
    "esac",
    "function",
    "{",
    "}",
    "!",
    "[[",
    "]]",
    "time",
    "in",
    "coproc",
    "repeat",
    "foreach",
    "end",
    "always",
    "nocorrect",
];

pub fn read(line: &[char]) -> Read {
    let mut r = Reader::of(line, 0);
    let list = r.list(&[]);
    r.odd |= r.i < line.len();
    Read {
        list,
        open: r.open,
        odd: r.odd,
    }
}

/// Whether C may stand in a variable's name, FIRST: as its first letter.
pub fn named(c: char, first: bool) -> bool {
    c == '_' || c.is_ascii_alphabetic() || (!first && c.is_ascii_digit())
}

fn ends_word(c: char) -> bool {
    " \t\r\n;&|()<>".contains(c)
}

impl Word {
    fn text(&mut self, c: char) {
        match self.parts.last_mut() {
            Some(Part::Text(t)) => t.push(c),
            _ => self.parts.push(Part::Text(c.to_string())),
        }
    }

    fn unknown(&mut self, fault: Fault) {
        self.parts.push(Part::Unknown(fault));
    }

    /// The word, when it is no more than letters that stand as they are.
    fn bare(&self) -> Option<&str> {
        match (&self.set, self.quoted, &self.parts[..]) {
            (None, false, [Part::Text(t)]) => Some(t),
            _ => None,
        }
    }
}

impl<'a> Reader<'a> {
    fn of(c: &'a [char], deep: usize) -> Reader<'a> {
        Reader {
            c,
            i: 0,
            deep,
            texts: Vec::new(),
            open: false,
            odd: deep > DEEP,
        }
    }

    fn at(&self, k: usize) -> Option<char> {
        self.c.get(self.i + k).copied()
    }

    /// F, one step deeper.
    fn deeper<T: Default>(&mut self, f: impl FnOnce(&mut Self) -> T) -> T {
        if self.deep >= DEEP {
            self.odd = true;
            return T::default();
        }
        self.deep += 1;
        let out = f(self);
        self.deep -= 1;
        out
    }

    /// Past the sign C, which must stand here.
    fn shut(&mut self, c: char) {
        match self.at(0) {
            Some(x) if x == c => self.i += 1,
            None => self.open = true,
            _ => self.odd = true,
        }
    }

    /// Past blanks, a line's end that is none (`\` before it), and what is only a remark.
    fn blank(&mut self) {
        loop {
            match self.at(0) {
                Some(' ' | '\t' | '\r') => self.i += 1,
                Some('\\') if self.at(1) == Some('\n') => self.i += 2,
                Some('#') => {
                    while self.at(0).is_some_and(|x| x != '\n') {
                        self.i += 1;
                    }
                }
                _ => return,
            }
        }
    }

    /// Past blanks and the ends of lines, and the texts that stand after such an end.
    fn lines(&mut self) {
        loop {
            self.blank();
            if self.at(0) != Some('\n') {
                return;
            }
            self.i += 1;
            for (mark, tabs) in std::mem::take(&mut self.texts) {
                while self.i < self.c.len() {
                    let rest = &self.c[self.i..];
                    let n = rest.iter().position(|x| *x == '\n').unwrap_or(rest.len());
                    let l: String = rest[..n].iter().collect();
                    self.i = (self.i + n + 1).min(self.c.len());
                    let l = if tabs { l.trim_start_matches('\t') } else { &l };
                    if l == mark {
                        break;
                    }
                }
            }
        }
    }

    /// The shell's own word that stands here ('' where none does).
    fn key(&self) -> &'static str {
        KEYS.into_iter()
            .find(|k| {
                let n = k.len();
                self.c[self.i..].iter().take(n).copied().eq(k.chars())
                    && self.at(n).is_none_or(ends_word)
            })
            .unwrap_or("")
    }

    /// Past the shell's word KEY, which must stand here.
    fn close(&mut self, key: &str) {
        self.lines();
        if self.key() == key {
            self.i += key.len();
        } else if self.at(0).is_none() {
            self.open = true;
        } else {
            self.odd = true;
        }
    }

    /// Past what stands between OPEN, which stands here, and the SHUT that belongs to it.
    fn skip(&mut self, open: char, shut: char) {
        let mut deep = 0;
        while let Some(x) = self.at(0) {
            self.i += 1;
            match x {
                '\\' => self.i += 1,
                '\'' | '"' => {
                    while let Some(n) = self.at(0)
                        && n != x
                    {
                        self.i += if n == '\\' && x == '"' { 2 } else { 1 };
                    }
                    self.i += 1;
                }
                x if x == open => deep += 1,
                x if x == shut => {
                    deep -= 1;
                    if deep == 0 {
                        return;
                    }
                }
                _ => {}
            }
        }
        self.i = self.c.len();
        self.open = true;
    }

    /// The commands up to one of the shell's words ENDS, or to a sign that ends what they stand in.
    fn list(&mut self, ends: &[&str]) -> List {
        self.deeper(|r| {
            let mut out = Vec::new();
            loop {
                r.lines();
                match (r.at(0), r.at(1)) {
                    _ if r.odd => break,
                    (None | Some(')'), _) | (Some(';'), Some(';' | '&' | '|')) => break,
                    _ if ends.contains(&r.key()) => break,
                    _ => {}
                }
                let from = r.i;
                out.push(r.chain());
                r.blank();
                match r.at(0) {
                    Some(';') if !matches!(r.at(1), Some(';' | '&' | '|')) => r.i += 1,
                    Some('&') => r.i += 1,
                    _ => {}
                }
                if r.i == from {
                    r.odd = true;
                }
            }
            out
        })
    }

    fn chain(&mut self) -> Chain {
        let first = self.pipe();
        let mut rest = Vec::new();
        loop {
            self.blank();
            let join = match (self.at(0), self.at(1)) {
                _ if self.odd => break,
                (Some('&'), Some('&')) => Join::And,
                (Some('|'), Some('|')) => Join::Or,
                _ => break,
            };
            self.i += 2;
            self.lines();
            if self.at(0).is_none() {
                self.open = true;
                break;
            }
            rest.push((join, self.pipe()));
        }
        let apart = self.at(0) == Some('&');
        // (`X=1 &`: zsh does not take it)
        let last = rest.last().map_or(&first, |(_, p)| p);
        if let (
            true,
            [
                Step {
                    what: What::Simple { words, .. },
                    ..
                },
            ],
        ) = (apart, &last.steps[..])
        {
            self.odd |= words.is_empty();
        }
        Chain { first, rest, apart }
    }

    fn pipe(&mut self) -> Pipe {
        let mut out = Pipe::default();
        loop {
            self.blank();
            while let k @ ("!" | "time" | "nocorrect") = self.key() {
                // (only the first of them can have it)
                self.odd |= !out.steps.is_empty();
                self.i += k.len();
                out.not ^= k == "!";
                self.blank();
                if k == "time" && self.at(0) == Some('-') && self.at(1) == Some('p') {
                    self.i += 2;
                    self.blank();
                }
            }
            out.steps.push(self.step());
            self.blank();
            if self.odd || self.at(0) != Some('|') || self.at(1) == Some('|') {
                return out;
            }
            self.i += 1;
            if self.at(0) == Some('&') {
                self.i += 1;
            }
            self.lines();
            if self.at(0).is_none() {
                self.open = true;
                return out;
            }
        }
    }

    fn step(&mut self) -> Step {
        let mut s = Step {
            what: What::Sum(String::new()),
            aside: Vec::new(),
        };
        let key = self.key();
        s.what = match key {
            "" | "in" => match (self.at(0), self.at(1)) {
                (Some('('), Some('(')) => {
                    let from = self.i;
                    self.skip('(', ')');
                    What::Sum(self.c[from..self.i].iter().collect())
                }
                (Some('('), _) => {
                    self.i += 1;
                    let l = self.list(&[]);
                    self.shut(')');
                    What::Apart(l)
                }
                _ => {
                    self.simple(&mut s);
                    return s;
                }
            },
            "{" => {
                self.i += 1;
                let l = self.list(&["}"]);
                self.close("}");
                What::Group(l)
            }
            "[[" => {
                self.i += 2;
                self.test()
            }
            "if" => self.when(),
            "while" | "until" => {
                self.i += key.len();
                let ask = self.list(&["do"]);
                self.close("do");
                let body = self.list(&["done"]);
                self.close("done");
                What::While {
                    until: key == "until",
                    ask,
                    body,
                }
            }
            "for" | "select" => {
                self.i += key.len();
                self.each()
            }
            "case" => {
                self.i += key.len();
                self.case()
            }
            "function" => {
                self.i += key.len();
                self.blank();
                let name = self.word();
                self.blank();
                if self.at(0) == Some('(') {
                    self.skip('(', ')');
                }
                self.function(name)
            }
            _ => {
                self.odd = true;
                return s;
            }
        };
        loop {
            self.blank();
            let digits = (0..)
                .take_while(|k| self.at(*k).is_some_and(|x| x.is_ascii_digit()))
                .count();
            match (self.at(digits), self.at(digits + 1)) {
                _ if self.odd => return s,
                (Some('<' | '>'), _) => {
                    let own = digits == 0 || (digits == 1 && self.at(0) == Some('0'));
                    self.i += digits;
                    self.aside(&mut s, own);
                }
                (Some('&'), Some('>')) if digits == 0 => self.aside(&mut s, true),
                _ => return s,
            }
        }
    }

    fn function(&mut self, name: Word) -> What {
        let Some(name) = name.bare().map(str::to_string) else {
            self.odd = true;
            return What::Sum(String::new());
        };
        self.lines();
        if self.at(0).is_none() {
            self.open = true;
            return What::Sum(String::new());
        }
        let mut body = None;
        self.deeper(|r| body = Some(r.step()));
        match body {
            Some(b) => What::Named(name, std::rc::Rc::new(b)),
            None => What::Sum(String::new()),
        }
    }

    fn when(&mut self) -> What {
        let (mut arms, mut last) = (Vec::new(), None);
        loop {
            self.i += self.key().len();
            let ask = self.list(&["then"]);
            self.close("then");
            arms.push((ask, self.list(&["elif", "else", "fi"])));
            if self.odd || self.key() != "elif" {
                break;
            }
        }
        if !self.odd && self.key() == "else" {
            self.i += 4;
            last = Some(self.list(&["fi"]));
        }
        self.close("fi");
        What::If { arms, last }
    }

    fn each(&mut self) -> What {
        self.blank();
        let (mut name, mut over) = (String::new(), None);
        if self.at(0) == Some('(') && self.at(1) == Some('(') {
            self.skip('(', ')');
        } else {
            match self.word().bare() {
                Some(n) if n.chars().enumerate().all(|(k, x)| named(x, k == 0)) => {
                    name = n.to_string();
                }
                _ => self.odd = true,
            }
            self.lines();
            if self.key() == "in" {
                self.i += 2;
                let mut words = Vec::new();
                loop {
                    self.blank();
                    if self.odd || self.at(0).is_none_or(|x| x == '\n' || x == ';') {
                        break;
                    }
                    let from = self.i;
                    words.push(self.word());
                    self.odd |= self.i == from;
                }
                over = Some(words);
            }
        }
        self.blank();
        if self.at(0) == Some(';') {
            self.i += 1;
        }
        self.lines();
        let end = if self.key() == "{" { "}" } else { "done" };
        self.close(if end == "}" { "{" } else { "do" });
        let body = self.list(&[end]);
        self.close(end);
        What::For { name, over, body }
    }

    fn case(&mut self) -> What {
        self.blank();
        let word = self.word();
        self.close("in");
        let mut arms = Vec::new();
        loop {
            self.lines();
            if self.odd || self.at(0).is_none() || self.key() == "esac" {
                break;
            }
            // (what it is held against, up to the `)`)
            if self.at(0) == Some('(') {
                self.i += 1;
            }
            while let Some(x) = self.at(0)
                && x != ')'
            {
                let from = self.i;
                if matches!(x, ' ' | '\t' | '\n' | '|' | '(') {
                    self.i += 1;
                } else {
                    self.word();
                    self.odd |= self.i == from;
                }
                if self.odd {
                    break;
                }
            }
            self.shut(')');
            arms.push(self.list(&["esac"]));
            if self.at(0) == Some(';') {
                self.i += 2;
                if matches!(self.at(0), Some('&' | '|')) {
                    self.i += 1;
                }
            }
        }
        self.close("esac");
        What::Case { word, arms }
    }

    fn test(&mut self) -> What {
        let (mut out, mut sure) = (Vec::new(), None);
        loop {
            self.lines();
            if self.odd {
                break;
            }
            if self.key() == "]]" {
                self.i += 2;
                break;
            }
            match (self.at(0), self.at(1)) {
                (None, _) => {
                    self.open = true;
                    break;
                }
                (Some('&'), Some('&')) | (Some('|'), Some('|')) => {
                    sure.get_or_insert(out.len());
                    self.i += 2;
                }
                (Some('(' | ')' | '&' | '|' | '<' | '>' | ';'), _) => self.i += 1,
                _ => {
                    let from = self.i;
                    out.push(self.word());
                    self.odd |= self.i == from;
                }
            }
        }
        let sure = sure.unwrap_or(out.len());
        What::Test(out, sure)
    }

    fn simple(&mut self, s: &mut Step) {
        let (mut sets, mut words): (Vec<Word>, Vec<Word>) = Default::default();
        loop {
            self.blank();
            let from = self.i;
            match (self.at(0), self.at(1)) {
                _ if self.odd => break,
                (Some('<' | '>'), Some('(')) => words.push(self.word()),
                (Some('<' | '>'), _) | (Some('&'), Some('>')) => self.aside(s, true),
                (None | Some('\n' | ';' | '&' | '|' | ')'), _) => break,
                (Some('('), _) => {
                    // (`name ()`: what follows is what the name stands for)
                    let mut k = 1;
                    while self.at(k).is_some_and(|x| x == ' ' || x == '\t') {
                        k += 1;
                    }
                    if self.at(k) == Some(')') && words.len() == 1 && sets.is_empty() {
                        self.i += k + 1;
                        let name = words.remove(0);
                        s.what = self.function(name);
                        return;
                    }
                    self.odd = true;
                }
                _ => {
                    let w = self.word();
                    let sign = matches!(self.at(0), Some('<' | '>'));
                    let number = w.bare().filter(|t| t.chars().all(|x| x.is_ascii_digit()));
                    if sign && let Some(n) = number {
                        // (`2>`: the number is the sign's)
                        self.aside(s, n == "0");
                    } else if w.set.is_some() && words.is_empty() {
                        sets.push(w);
                    } else {
                        words.push(w);
                    }
                }
            }
            if self.i == from {
                self.odd = true;
            }
        }
        if sets.is_empty() && words.is_empty() && s.aside.is_empty() {
            // (a sign with no command before it)
            if self.at(0).is_none() {
                self.open = true;
            } else {
                self.odd = true;
            }
        }
        s.what = What::Simple { sets, words };
    }

    /// Where the command S reads from or writes to, by the sign that stands here. OWN: no number stands before it, or 0.
    fn aside(&mut self, s: &mut Step, own: bool) {
        if self.at(0) == Some('&') {
            self.i += 1;
        }
        let input = own && self.at(0) == Some('<');
        let sign = match (self.at(0), self.at(1), self.at(2)) {
            (Some('<'), Some('<'), Some('<')) => {
                self.i += 3;
                Sign::Text
            }
            (Some('<'), Some('<'), _) => {
                self.i += 2;
                let tabs = self.at(0) == Some('-');
                if tabs {
                    self.i += 1;
                }
                self.blank();
                let mut mark = String::new();
                while let Some(x) = self.at(0).filter(|x| !ends_word(*x)) {
                    self.i += 1;
                    match x {
                        '\\' => {}
                        '\'' | '"' => {
                            while let Some(n) = self.at(0).filter(|n| *n != x) {
                                mark.push(n);
                                self.i += 1;
                            }
                            self.shut(x);
                        }
                        x => mark.push(x),
                    }
                }
                self.texts.push((mark, tabs));
                let (sign, word) = (Sign::Text, Word::default());
                return s.aside.push(Aside { sign, input, word });
            }
            (first, ..) => {
                self.i += 1;
                let mut sign = if first == Some('<') {
                    Sign::In
                } else {
                    Sign::Out
                };
                while let Some(x @ ('<' | '>' | '|' | '&' | '!')) = self.at(0)
                    && self.at(1) != Some('(')
                {
                    self.i += 1;
                    sign = if x == '&' { Sign::Same } else { Sign::Out };
                }
                sign
            }
        };
        self.blank();
        let from = self.i;
        let word = self.word();
        if self.at(0).is_none() && self.i == from {
            self.open = true;
        } else if self.i == from {
            self.odd = true;
        }
        s.aside.push(Aside { sign, input, word });
    }

    fn word(&mut self) -> Word {
        let mut w = Word::default();
        self.set(&mut w);
        self.tilde(&mut w);
        self.parts(Stop::Word, &mut w);
        w
    }

    /// The NAME of a word that begins `NAME=`. What a list, an element of one, or a text that is added to (`+=`) comes
    /// to is not known.
    fn set(&mut self, w: &mut Word) {
        let mut k = 0;
        while self.at(k).is_some_and(|x| named(x, k == 0)) {
            k += 1;
        }
        if k == 0 {
            return;
        }
        let name: String = self.c[self.i..self.i + k].iter().collect();
        let mut known = true;
        if self.at(k) == Some('[') {
            while self.at(k).is_some_and(|x| x != ']' && !ends_word(x)) {
                k += 1;
            }
            if self.at(k) != Some(']') {
                return;
            }
            (k, known) = (k + 1, false);
        }
        if self.at(k) == Some('+') && self.at(k + 1) == Some('=') {
            (k, known) = (k + 1, false);
        }
        if self.at(k) != Some('=') {
            return;
        }
        self.i += k + 1;
        w.set = Some(name);
        if self.at(0) == Some('(') {
            (known, w.list) = (false, true);
            self.i += 1;
            let (mut within, mut wild) = (Vec::new(), false);
            self.deeper(|r| {
                loop {
                    r.lines();
                    match r.at(0) {
                        _ if r.odd => return,
                        Some(')') | None => return r.shut(')'),
                        _ => {
                            let (from, one) = (r.i, r.word());
                            wild |= one.wild;
                            within.extend(one.parts);
                            r.odd |= r.i == from;
                        }
                    }
                }
            });
            // (what runs within it runs, and what the shell is left at it is left at)
            w.wild = wild;
            let known = |p: &Part| matches!(p, Part::Text(_) | Part::Home);
            w.parts.extend(within.into_iter().filter(|p| !known(p)));
        }
        if !known {
            w.unknown(Fault::Never);
        }
    }

    fn tilde(&mut self, w: &mut Word) {
        if self.at(0) != Some('~') {
            return;
        }
        match self.at(1) {
            None | Some('/' | ':' | '}') => w.parts.push(Part::Home),
            Some(x) if ends_word(x) => w.parts.push(Part::Home),
            // (another person's, or none: `~name`, `~"x"`)
            _ => w.unknown(Fault::Ever),
        }
        self.i += 1;
    }

    fn parts(&mut self, stop: Stop, w: &mut Word) {
        while let Some(x) = self.at(0) {
            if self.odd {
                return;
            }
            match x {
                '"' if stop == Stop::Quote => return,
                '}' if stop == Stop::Brace => return,
                '\\' => match self.at(1) {
                    Some('\n') => self.i += 2,
                    Some(n) if stop != Stop::Quote || "\"\\$`".contains(n) => {
                        w.text(n);
                        w.quoted = true;
                        self.i += 2;
                    }
                    n => {
                        w.text('\\');
                        self.i += 1;
                        self.open |= n.is_none();
                    }
                },
                '\'' if stop != Stop::Quote => {
                    w.quoted = true;
                    self.i += 1;
                    while let Some(n) = self.at(0).filter(|n| *n != '\'') {
                        w.text(n);
                        self.i += 1;
                    }
                    self.shut('\'');
                }
                '"' => {
                    w.quoted = true;
                    self.i += 1;
                    self.parts(Stop::Quote, w);
                    self.shut('"');
                }
                '`' => self.ticks(w),
                '$' => self.dollar(stop, w),
                _ if stop != Stop::Word => {
                    w.text(x);
                    self.i += 1;
                }
                '<' | '>' if self.at(1) == Some('(') => {
                    self.i += 2;
                    let l = self.list(&[]);
                    self.shut(')');
                    w.parts.push(Part::Run(l));
                }
                // (a sign of a name's own, `*.py(N)`, `@(a|b)`; or what makes it the name of a function)
                '(' => {
                    if (w.parts.is_empty() && !w.quoted) || self.at(1) == Some(')') {
                        return;
                    }
                    self.skip('(', ')');
                    w.unknown(Fault::Never);
                    (w.glob, w.wild) = (true, true);
                }
                x if ends_word(x) => return,
                x => {
                    w.wild |= "*?[".contains(x);
                    w.glob |= w.wild || x == '{';
                    w.text(x);
                    self.i += 1;
                }
            }
        }
    }

    fn ticks(&mut self, w: &mut Word) {
        self.i += 1;
        let mut within = Vec::new();
        loop {
            match (self.at(0), self.at(1)) {
                (None, _) => {
                    self.open = true;
                    break;
                }
                (Some('`'), _) => {
                    self.i += 1;
                    break;
                }
                (Some('\\'), Some(n)) if "`\\$".contains(n) => {
                    within.push(n);
                    self.i += 2;
                }
                (Some(x), _) => {
                    within.push(x);
                    self.i += 1;
                }
            }
        }
        let mut r = Reader::of(&within, self.deep + 1);
        let l = r.list(&[]);
        self.odd |= r.odd || r.i < within.len();
        self.open |= r.open;
        w.parts.push(Part::Run(l));
    }

    fn dollar(&mut self, stop: Stop, w: &mut Word) {
        self.i += 1;
        let (from, quoted) = (self.i, stop == Stop::Quote);
        let var = |name: String| Part::Var(name, None, quoted);
        match self.at(0) {
            Some('(') if self.at(1) == Some('(') && self.sum() => {
                // (one that has no answer is a division by nothing)
                let divides = self.c[from..self.i].iter().any(|x| "/%".contains(*x));
                w.unknown(if divides { Fault::Ever } else { Fault::Unset });
            }
            Some('(') => {
                self.i += 1;
                let l = self.list(&[]);
                self.shut(')');
                w.parts.push(Part::Run(l));
            }
            Some('[') => {
                self.skip('[', ']');
                w.unknown(Fault::Ever);
            }
            Some('{') => self.braced(quoted, w),
            Some('\'') if !quoted => self.escaped(w),
            // (`$"…"`: the quote is read next)
            Some('"') if !quoted => {}
            Some(x) if named(x, true) => {
                while self.at(0).is_some_and(|x| named(x, false)) {
                    self.i += 1;
                }
                // (zsh takes `$x[1]` and `$x:h` for more than the variable)
                match (self.at(0), self.at(1)) {
                    (Some('['), _) => w.unknown(Fault::Unset),
                    (Some(':'), Some(m)) if "aAcehlopPqQrstuxg&".contains(m) => {
                        w.unknown(Fault::Unset);
                    }
                    _ => w.parts.push(var(self.c[from..self.i].iter().collect())),
                }
            }
            Some(x) if x.is_ascii_digit() || x == '@' || x == '*' => {
                self.i += 1;
                w.parts.push(var(x.to_string()));
            }
            Some(x @ ('?' | '#' | '$' | '!' | '-')) => {
                self.i += 1;
                w.unknown(if x == '!' { Fault::Unset } else { Fault::Never });
            }
            _ => w.text('$'),
        }
    }

    /// Past `((…))`, which begins here, if that is what it is, and not a `(` within a `(`.
    fn sum(&mut self) -> bool {
        let (from, open) = (self.i, self.open);
        self.i += 1;
        self.skip('(', ')');
        if self.at(0).is_none_or(|x| x == ')') {
            self.i = (self.i + 1).min(self.c.len());
            return true;
        }
        (self.i, self.open) = (from, open);
        false
    }

    fn braced(&mut self, quoted: bool, w: &mut Word) {
        let from = self.i;
        self.i += 1;
        let begins = self.i;
        if self
            .at(0)
            .is_some_and(|x| x.is_ascii_digit() || x == '@' || x == '*')
        {
            self.i += 1;
        } else {
            while self.at(0).is_some_and(|x| named(x, self.i == begins)) {
                self.i += 1;
            }
        }
        let name: String = self.c[begins..self.i].iter().collect();
        match (self.at(0), self.at(1)) {
            _ if name.is_empty() => {}
            (Some('}'), _) => {
                self.i += 1;
                return w.parts.push(Part::Var(name, None, quoted));
            }
            (Some(':'), Some(x @ ('-' | '=' | '?'))) | (Some(x @ ('-' | '=' | '?')), _) => {
                let empty = self.at(0) == Some(':');
                self.i += 1 + usize::from(empty);
                let mut or = Word::default();
                self.deeper(|r| {
                    r.tilde(&mut or);
                    r.parts(Stop::Brace, &mut or);
                });
                self.shut('}');
                let or = Or {
                    empty,
                    set: x == '=',
                    parts: (x != '?').then_some(or.parts),
                };
                return w.parts.push(Part::Var(name, Some(or), quoted));
            }
            _ => {}
        }
        // (cut, changed, counted: what comes of that is not known; `${NAME:+…}` is no fault where there is none)
        let asks = self.at(usize::from(self.at(0) == Some(':'))) == Some('+');
        self.i = from;
        self.skip('{', '}');
        w.unknown(if asks { Fault::Never } else { Fault::Unset });
    }

    /// `$'…'`
    fn escaped(&mut self, w: &mut Word) {
        w.quoted = true;
        self.i += 1;
        while let Some(x) = self.at(0).filter(|x| *x != '\'') {
            self.i += 1;
            if x != '\\' {
                w.text(x);
                continue;
            }
            match self.at(0) {
                Some('n') => w.text('\n'),
                Some('t') => w.text('\t'),
                Some(n @ ('\\' | '\'' | '"')) => w.text(n),
                _ => w.unknown(Fault::Never),
            }
            self.i += 1;
        }
        self.i = self.i.min(self.c.len());
        self.shut('\'');
    }
}
