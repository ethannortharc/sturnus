//! The commands of one step of an agent's: what the tool that runs them was given is a line (Claude Code), an object in
//! JSON (Codex's tools by their several names), or a script in JavaScript that calls the tool (Codex's `exec`). Only
//! the field that is the command is taken: another word of it, or a text the script prints, is none.
//!
//! What was given may be cut off anywhere: the record keeps only the beginning of it. It is then read as far as it goes.
//! In a script, a call is told where it is surely made: not one within an `if`, a loop or a function of the script's,
//! not one behind what may have ended the script, and not a command the script makes up of parts, beyond the parts it
//! writes out.

use crate::shell::{self, Line, UNKNOWN};

/// The tools that run a command, by Codex's several names (Claude Code's is `Bash`).
const SHELLS: [&str; 6] = [
    "exec",
    "exec_command",
    "shell",
    "shell_command",
    "local_shell",
    "container.exec",
];
/// How deep what stands within a script is gone into.
const DEEP: usize = 60;

pub fn runs(by: &str) -> bool {
    by == "Bash" || SHELLS.contains(&by)
}

/// What a command was, as it was given.
#[derive(Clone, Debug, PartialEq)]
enum Command {
    Line(String),
    /// a program and its words, started without a shell
    Words(Vec<String>),
}

#[derive(Clone, Debug, PartialEq)]
struct Call {
    command: Command,
    /// the folder it was started in, where that is said
    here: Option<String>,
    /// it is only the beginning
    cut: bool,
}

/// What one step ran.
#[derive(Debug, Default)]
pub struct Ran {
    /// what each of its commands did
    pub lines: Vec<Line>,
    /// there is one, and nothing else can have been run by it: that one ended as the step says
    pub alone: bool,
}

/// What the commands of the step BY did, which was given GIVEN (CUT: this is only the beginning of it), for someone
/// whose home is HOME.
pub fn did(by: &str, given: &str, home: &str, cut: bool) -> Ran {
    if by == "Bash" {
        return Ran {
            lines: vec![shell::did(given, home, None, cut)],
            alone: true,
        };
    }
    let (calls, alone) = calls(by, given, cut);
    let of = |c: Call| match &c.command {
        Command::Line(l) => shell::did(l, home, c.here.as_deref(), c.cut),
        Command::Words(w) => shell::started(w, home, c.here.as_deref(), c.cut),
    };
    Ran {
        lines: calls.into_iter().map(of).collect(),
        alone,
    }
}

/// The commands the step BY surely ran, and whether there is one, and nothing else that it can have run.
fn calls(by: &str, given: &str, cut: bool) -> (Vec<Call>, bool) {
    let c: Vec<char> = given.chars().collect();
    // (`exec` was once given an object, as the others are; and a script may begin with a `{` as well)
    if by != "exec" || given.trim_start().starts_with('{') {
        let mut s = Script::of(&c, cut);
        let v = s.expression(true, false);
        let one = call(v).filter(|_| !s.odd);
        if by != "exec" || one.is_some() {
            let alone = one.is_some();
            return (one.into_iter().collect(), alone);
        }
    }
    let mut s = Script::of(&c, cut);
    s.statements(None, true);
    if s.odd {
        // (nothing of it is gone through where it cannot be read to its end)
        return (Vec::new(), false);
    }
    let alone = s.found.len() == 1 && !s.more;
    (s.found, alone)
}

#[derive(Clone, Debug, PartialEq)]
enum Value {
    /// a text, and whether what was given ends within it
    Text(String, bool),
    List(Vec<Value>, bool),
    Object(Vec<(String, Value)>),
    /// what is not known
    Other,
}

/// The call that V, what the tool was given, is.
fn call(v: Value) -> Option<Call> {
    let Value::Object(fields) = v else {
        return None;
    };
    let of = |names: &[&str]| {
        let mut all = fields.iter().rev().filter(|(k, _)| names.contains(&&**k));
        all.next().map(|(_, v)| v)
    };
    let here = match of(&["workdir", "working_directory", "cwd"]) {
        Some(Value::Text(t, false)) if t.starts_with('/') && !t.contains(UNKNOWN) => {
            Some(t.clone())
        }
        _ => None,
    };
    let (command, cut) = match of(&["cmd", "command"])? {
        Value::Text(t, cut) => (Command::Line(t.clone()), *cut),
        Value::List(l, open) => {
            let mut cut = *open;
            let words = l.iter().map(|x| match x {
                Value::Text(t, c) => {
                    cut |= c;
                    t.clone()
                }
                _ => UNKNOWN.to_string(),
            });
            (Command::Words(words.collect()), cut)
        }
        _ => return None,
    };
    Some(Call { command, here, cut })
}

/// What a script may have left before what follows in it: the loop around, the function around, all of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Left {
    Nothing,
    Loop,
    Function,
    Script,
}

/// JavaScript (or JSON, which is some of it), as far as it is needed to find the calls in it. SURE, in what follows:
/// what is read there is gone through, where what stands before it has not left the script.
struct Script<'a> {
    c: &'a [char],
    i: usize,
    deep: usize,
    /// what is read here is only the beginning
    cut: bool,
    found: Vec<Call>,
    /// it may run more than what was found
    more: bool,
    left: Left,
    /// it is none that is understood here, or none at all
    odd: bool,
}

fn named(c: char) -> bool {
    c == '_' || c == '$' || c.is_alphanumeric()
}

/// What stands within an expression.
enum Part {
    Value(Value),
    /// what is done with the value before it: `(…)`, `[…]`, `.name`
    On,
    /// what stands before a value, or between two
    Sign(char),
}

impl<'a> Script<'a> {
    fn of(c: &'a [char], cut: bool) -> Script<'a> {
        Script {
            c,
            i: 0,
            deep: 0,
            cut,
            found: Vec::new(),
            more: false,
            left: Left::Nothing,
            odd: false,
        }
    }

    fn at(&self, k: usize) -> Option<char> {
        self.c.get(self.i + k).copied()
    }

    /// It does not go on as a script does.
    fn odd(&mut self) {
        self.odd |= !(self.cut && self.i >= self.c.len());
        self.i = self.c.len();
    }

    fn leaves(&mut self, what: Left) {
        self.left = self.left.max(what);
    }

    /// After what is left no further than WHAT, and what had been left BEFORE it.
    fn past(&mut self, before: Left, what: Left) {
        if self.left <= what {
            self.left = before;
        }
    }

    /// Past blanks and remarks; whether a line ended there.
    fn blank(&mut self) -> bool {
        let mut line = false;
        loop {
            match (self.at(0), self.at(1)) {
                (Some('/'), Some('/')) => {
                    while self.at(0).is_some_and(|x| x != '\n') {
                        self.i += 1;
                    }
                }
                (Some('/'), Some('*')) => {
                    self.i += 2;
                    while self.at(0).is_some() && (self.at(0), self.at(1)) != (Some('*'), Some('/'))
                    {
                        line |= self.at(0) == Some('\n');
                        self.i += 1;
                    }
                    self.i = (self.i + 2).min(self.c.len());
                }
                (Some(x), _) if x.is_whitespace() => {
                    line |= x == '\n';
                    self.i += 1;
                }
                _ => return line,
            }
        }
    }

    fn name(&mut self) -> String {
        let from = self.i;
        while self.at(0).is_some_and(named) {
            self.i += 1;
        }
        self.c[from..self.i].iter().collect()
    }

    /// Whether the word NAME comes next, which is then passed.
    fn comes(&mut self, name: &str) -> bool {
        let from = self.i;
        self.blank();
        let word = self.c[self.i..].iter().copied().take_while(|x| named(*x));
        if word.eq(name.chars()) {
            self.i += name.chars().count();
            return true;
        }
        self.i = from;
        false
    }

    /// Whether what stands here is called: a `(` comes next, which is then passed.
    fn called(&mut self) -> bool {
        let from = self.i;
        self.blank();
        if self.at(0) == Some('(') {
            self.i += 1;
            return true;
        }
        self.i = from;
        false
    }

    /// The text that begins with the quote here. RAW: its `\` are letters as others.
    fn text(&mut self, raw: bool, sure: bool) -> Value {
        let Some(quote) = self.at(0) else {
            return Value::Other;
        };
        let mut out = String::new();
        self.i += 1;
        while let Some(x) = self.at(0) {
            self.i += 1;
            match x {
                x if x == quote => return Value::Text(out, false),
                '$' if quote == '`' && self.at(0) == Some('{') => {
                    self.i += 1;
                    self.list('}', sure);
                    out.push(UNKNOWN);
                }
                '\\' if raw => {
                    out.push('\\');
                    out.extend(self.at(0));
                    self.i += 1;
                }
                '\\' => self.escaped(&mut out),
                x => out.push(x),
            }
        }
        self.odd();
        Value::Text(out, true)
    }

    /// What stands after a `\`.
    fn escaped(&mut self, out: &mut String) {
        let Some(x) = self.at(0) else { return };
        self.i += 1;
        match x {
            'n' => out.push('\n'),
            't' => out.push('\t'),
            'r' => out.push('\r'),
            'b' | 'f' | 'v' | '0' => out.push(' '),
            '\n' => {}
            'x' => {
                let c = self.hex(2);
                out.push(c.and_then(char::from_u32).unwrap_or(UNKNOWN));
            }
            'u' if self.at(0) == Some('{') => {
                self.i += 1;
                let n = (0..)
                    .take_while(|k| self.at(*k).is_some_and(|x| x.is_ascii_hexdigit()))
                    .count();
                let c = self.hex(n);
                self.i += 1;
                out.push(c.and_then(char::from_u32).unwrap_or(UNKNOWN));
            }
            'u' => {
                let one = self.hex(4);
                // (a letter beyond the first 65,536 is written as two)
                let two = one.filter(|c| (0xd800..0xdc00).contains(c)).and_then(|a| {
                    ((self.at(0), self.at(1)) == (Some('\\'), Some('u'))).then(|| self.i += 2)?;
                    let b = self.hex(4).filter(|b| (0xdc00..0xe000).contains(b))?;
                    Some(0x10000 + ((a - 0xd800) << 10) + (b - 0xdc00))
                });
                out.push(two.or(one).and_then(char::from_u32).unwrap_or(UNKNOWN));
            }
            x => out.push(x),
        }
    }

    fn hex(&mut self, n: usize) -> Option<u32> {
        let to = (self.i + n).min(self.c.len());
        let t: String = self.c[self.i..to].iter().collect();
        self.i = to;
        (t.chars().count() == n).then(|| u32::from_str_radix(&t, 16).ok())?
    }

    /// Past the pattern that begins here, with its flags.
    fn pattern(&mut self) {
        let mut set = false;
        self.i += 1;
        while let Some(x) = self.at(0).filter(|x| *x != '\n' && (*x != '/' || set)) {
            set = x == '[' || (set && x != ']');
            self.i += if x == '\\' { 2 } else { 1 };
        }
        if self.at(0) != Some('/') {
            return self.odd();
        }
        self.i += 1;
        self.name();
    }

    /// The statements up to END, which is passed (None: up to the script's own end).
    fn statements(&mut self, end: Option<char>, sure: bool) {
        loop {
            self.blank();
            match self.at(0) {
                None if end.is_none() => return,
                None | Some(')' | ']') => return self.odd(),
                Some('}') if end.is_none() => return self.odd(),
                x if x == end => {
                    self.i += 1;
                    return;
                }
                _ => self.statement(sure),
            }
        }
    }

    fn statement(&mut self, sure: bool) {
        if self.deep >= DEEP {
            return self.odd();
        }
        self.deep += 1;
        self.does(sure);
        self.deep -= 1;
    }

    fn does(&mut self, sure: bool) {
        self.blank();
        let (from, before) = (self.i, self.left);
        match self.at(0) {
            Some(';') => {
                self.i += 1;
                return;
            }
            Some('{') => {
                self.i += 1;
                return self.statements(Some('}'), sure);
            }
            Some(x) if named(x) => {}
            _ => return self.rest(sure),
        }
        match &*self.name() {
            "if" => loop {
                self.asked(sure);
                self.statement(false);
                if !self.comes("else") {
                    return;
                }
                if !self.comes("if") {
                    return self.statement(false);
                }
            },
            "for" => {
                self.comes("await");
                self.asked(sure);
                self.statement(false);
                self.past(before, Left::Loop);
            }
            "while" | "switch" | "with" => {
                self.asked(sure);
                self.statement(false);
                self.past(before, Left::Loop);
            }
            "do" => {
                self.statement(sure);
                if !self.comes("while") {
                    return self.odd();
                }
                self.asked(sure);
                self.past(before, Left::Loop);
            }
            "try" => {
                self.statement(sure);
                if self.comes("catch") {
                    if self.called() {
                        self.list(')', false);
                    }
                    self.statement(false);
                }
                if self.comes("finally") {
                    self.statement(sure);
                }
            }
            "case" => {
                self.expression(false, false);
                if self.at(0) != Some(':') {
                    return self.odd();
                }
                self.i += 1;
            }
            "break" | "continue" => {
                // (to a name, on the same line: whatever that stands before)
                let named = !self.blank() && self.at(0).is_some_and(named);
                self.name();
                self.leaves(if named { Left::Script } else { Left::Loop });
            }
            word @ ("return" | "throw") => {
                let at = self.i;
                if self.blank() {
                    self.i = at;
                } else {
                    self.rest(sure);
                }
                self.leaves(if word == "return" {
                    Left::Function
                } else {
                    Left::Script
                });
            }
            "function" => self.function(),
            "class" => self.class(),
            _ => {
                // (`name: …`)
                self.blank();
                if self.at(0) == Some(':') {
                    self.i += 1;
                    return self.statement(sure);
                }
                self.i = from;
                self.rest(sure);
            }
        }
    }

    /// The question in `(…)`, or what a `for` goes over.
    fn asked(&mut self, sure: bool) {
        if self.called() {
            self.list(')', sure);
        } else {
            self.odd();
        }
    }

    /// The expressions of a statement, up to its end.
    fn rest(&mut self, sure: bool) {
        loop {
            self.expression(sure, true);
            let line = self.blank();
            match self.at(0) {
                Some(',') => self.i += 1,
                Some(';') => {
                    self.i += 1;
                    return;
                }
                None | Some('}') => return,
                Some(')' | ']' | ':') => return self.odd(),
                Some(_) if line => return,
                Some(_) => return self.odd(),
            }
        }
    }

    /// The expressions up to END, which is passed. Of what a `for` has in its `(…;…;…)`, the first is come to.
    fn list(&mut self, end: char, mut sure: bool) {
        loop {
            self.blank();
            match self.at(0) {
                Some(x) if x == end => {
                    self.i += 1;
                    return;
                }
                Some(',') => self.i += 1,
                Some(';') if end == ')' => {
                    self.i += 1;
                    sure = false;
                }
                _ => {
                    let from = self.i;
                    self.expression(sure, false);
                    if self.i == from {
                        return self.odd();
                    }
                }
            }
        }
    }

    /// An expression, up to the `,`, `;`, `:` or bracket that ends it. LINE: or up to the line's end, where that ends it.
    /// What it is, where it is written out.
    fn expression(&mut self, sure: bool, line: bool) -> Value {
        if self.deep >= DEEP {
            self.odd();
            return Value::Other;
        }
        self.deep += 1;
        let v = self.parts(sure, line);
        self.deep -= 1;
        v
    }

    fn parts(&mut self, sure: bool, line: bool) -> Value {
        // (whether a value just ended; whether what comes next is gone through; how many `… ? …` wait for their `:`)
        let (mut value, mut sure, mut asks) = (false, sure, 0usize);
        // (`"…" + x`)
        let (mut out, mut joined) = (None, false);
        loop {
            let from = self.i;
            let over = self.blank();
            let Some(x) = self.at(0) else { break };
            if matches!(x, ',' | ';' | ')' | ']' | '}') || (x == ':' && asks == 0) {
                break;
            }
            if line && over && value && self.anew(x) {
                self.i = from;
                break;
            }
            let part = match (x, self.at(1)) {
                ('"' | '\'', _) => Part::Value(self.text(false, sure)),
                ('`', _) => match self.text(false, sure) {
                    _ if value => Part::On,
                    v => Part::Value(v),
                },
                ('/', _) if !value => {
                    self.pattern();
                    Part::Value(Value::Other)
                }
                ('(', _) => {
                    let (found, left) = (self.found.len(), self.left);
                    self.i += 1;
                    self.list(')', sure);
                    let at = self.i;
                    self.blank();
                    if (self.at(0), self.at(1)) == (Some('='), Some('>')) {
                        // (those were a function's words, then)
                        self.more |= self.found.len() > found;
                        self.found.truncate(found);
                        self.left = left;
                    }
                    self.i = at;
                    if value {
                        Part::On
                    } else {
                        Part::Value(Value::Other)
                    }
                }
                ('[', _) => {
                    self.i += 1;
                    if value {
                        self.list(']', sure);
                        Part::On
                    } else {
                        Part::Value(self.items(sure))
                    }
                }
                ('{', _) if !value => {
                    self.i += 1;
                    Part::Value(self.fields(sure))
                }
                ('=', Some('>')) if value => {
                    self.i += 2;
                    self.body(line);
                    Part::On
                }
                ('.', Some('.')) if self.at(2) == Some('.') => {
                    self.i += 3;
                    Part::Sign(x)
                }
                ('?', Some('.')) if !self.at(2).is_some_and(|x| x.is_ascii_digit()) => {
                    self.i += 2;
                    sure = false;
                    self.member(sure);
                    Part::On
                }
                ('.', _) => {
                    self.i += 1;
                    self.member(sure);
                    Part::On
                }
                ('?', next) => {
                    let two = next == Some('?');
                    self.i += if two { 2 } else { 1 };
                    asks += usize::from(!two);
                    sure = false;
                    Part::Sign(x)
                }
                (':', _) => {
                    self.i += 1;
                    asks -= 1;
                    Part::Sign(x)
                }
                ('&' | '|', Some(next)) if next == x => {
                    self.i += 2;
                    sure = false;
                    Part::Sign(x)
                }
                ('+' | '-', Some(next)) if next == x => {
                    self.i += 2;
                    if value { Part::On } else { Part::Sign('-') }
                }
                (
                    '+' | '-' | '*' | '/' | '%' | '<' | '>' | '=' | '!' | '~' | '^' | '&' | '|',
                    _,
                ) => {
                    self.i += 1;
                    Part::Sign(x)
                }
                (x, _) if named(x) => match self.word(value, sure) {
                    Some(p) => p,
                    None => break,
                },
                _ => {
                    self.odd();
                    break;
                }
            };
            match part {
                Part::Value(_) if value => {
                    self.odd();
                    break;
                }
                Part::Value(v) => {
                    value = true;
                    if !joined {
                        out = Some(if out.is_none() { v } else { Value::Other });
                    }
                }
                Part::On => {
                    value = true;
                    if !joined {
                        out = Some(Value::Other);
                    }
                }
                Part::Sign(x) => {
                    match &mut out {
                        Some(Value::Text(t, _)) if x == '+' && value => {
                            if !joined {
                                t.push(UNKNOWN);
                            }
                            joined = true;
                        }
                        _ => (out, joined) = (Some(Value::Other), false),
                    }
                    value = false;
                }
            }
        }
        out.unwrap_or(Value::Other)
    }

    /// Whether X, the first of a line behind a value, begins another statement.
    fn anew(&self, x: char) -> bool {
        match x {
            '"' | '\'' | '{' | '#' => true,
            '+' | '-' => self.at(1) == Some(x),
            x if named(x) => {
                let word = self.c[self.i..].iter().take_while(|x| named(**x));
                let word: String = word.take(11).collect();
                word != "in" && word != "instanceof"
            }
            _ => false,
        }
    }

    /// The word here, behind a VALUE or not. None: it cannot stand there.
    fn word(&mut self, value: bool, sure: bool) -> Option<Part> {
        let name = self.name();
        if value {
            if matches!(&*name, "in" | "instanceof" | "of" | "as" | "from") {
                return Some(Part::Sign(' '));
            }
            self.odd();
            return None;
        }
        Some(match &*name {
            "await" | "typeof" | "new" | "void" | "delete" | "yield" | "const" | "let" | "var"
            | "import" | "export" => Part::Sign(' '),
            "async" => {
                let from = self.i;
                let over = self.blank();
                if !over && self.at(0).is_some_and(|x| x == '(' || named(x)) {
                    Part::Sign(' ')
                } else {
                    self.i = from;
                    Part::Value(Value::Other)
                }
            }
            "function" => {
                self.function();
                Part::Value(Value::Other)
            }
            "class" => {
                self.class();
                Part::Value(Value::Other)
            }
            "if" | "else" | "for" | "while" | "do" | "switch" | "case" | "try" | "catch"
            | "finally" | "return" | "throw" | "break" | "continue" => {
                self.odd();
                return None;
            }
            "String" if self.c[self.i..].starts_with(&['.', 'r', 'a', 'w', '`']) => {
                self.i += 4;
                Part::Value(self.text(true, sure))
            }
            "tools" => {
                self.tool(sure);
                Part::Value(Value::Other)
            }
            _ => {
                self.ends(&name, sure);
                Part::Value(Value::Other)
            }
        })
    }

    /// Behind the word NAME: where that is what ends a script, and is called, what follows may not be come to.
    fn ends(&mut self, name: &str, sure: bool) {
        if matches!(name, "exit" | "quit" | "abort") && self.called() {
            self.list(')', sure);
            self.leaves(Left::Script);
        }
    }

    /// The name behind a `.`.
    fn member(&mut self, sure: bool) {
        self.blank();
        if self.at(0) == Some('#') {
            self.i += 1;
        }
        let name = self.name();
        self.ends(&name, sure);
    }

    /// Behind `tools`: whether it is the one that runs a command, and is called.
    fn tool(&mut self, sure: bool) {
        let from = self.i;
        self.blank();
        if self.at(0) == Some('.') {
            self.i += 1;
            if self.comes("exec_command") && self.called() {
                self.blank();
                let v = match self.at(0) {
                    Some(')') => Value::Other,
                    _ => self.expression(sure, false),
                };
                self.list(')', sure);
                let one = call(v).filter(|_| sure && self.left == Left::Nothing);
                self.more |= one.is_none();
                self.found.extend(one);
                return;
            }
        }
        // (another of them, or handed on: what comes of that is not known)
        self.i = from;
        self.more = true;
    }

    /// What a function does, behind its `=>`: it is not done here.
    fn body(&mut self, line: bool) {
        let before = self.left;
        self.blank();
        if self.at(0) == Some('{') {
            self.i += 1;
            self.statements(Some('}'), false);
        } else {
            self.expression(false, line);
        }
        self.past(before, Left::Function);
    }

    /// The same behind `function`, or behind a name in a class or an object: its words, and what it does.
    fn function(&mut self) {
        self.blank();
        if self.at(0) == Some('*') {
            self.i += 1;
            self.blank();
        }
        self.name();
        let before = self.left;
        self.asked(false);
        self.blank();
        if self.at(0) != Some('{') {
            return self.odd();
        }
        self.i += 1;
        self.statements(Some('}'), false);
        self.past(before, Left::Function);
    }

    fn class(&mut self) {
        while let Some(x) = self.at(0).filter(|x| *x != '{') {
            self.i += 1;
            if x == '(' {
                self.list(')', false);
            }
        }
        if self.at(0).is_none() {
            return self.odd();
        }
        self.i += 1;
        self.fields(false);
    }

    /// What stands in a list, up to its `]`.
    fn items(&mut self, sure: bool) -> Value {
        let (mut out, mut known) = (Vec::new(), true);
        loop {
            self.blank();
            match self.at(0) {
                None => {
                    self.odd();
                    break;
                }
                Some(']') => {
                    self.i += 1;
                    return if known {
                        Value::List(out, false)
                    } else {
                        Value::Other
                    };
                }
                Some(',') => self.i += 1,
                Some(x) => {
                    // (`...rest`: how many those are is not known)
                    known &= x != '.';
                    let from = self.i;
                    out.push(self.expression(sure, false));
                    if self.i == from {
                        self.odd();
                        return Value::Other;
                    }
                }
            }
        }
        if known {
            Value::List(out, true)
        } else {
            Value::Other
        }
    }

    /// What stands in an object, or a class, up to its `}`.
    fn fields(&mut self, sure: bool) -> Value {
        let mut out = Vec::new();
        loop {
            self.blank();
            let mut name = String::new();
            match self.at(0) {
                None => {
                    self.odd();
                    return Value::Object(out);
                }
                Some('}') => {
                    self.i += 1;
                    return Value::Object(out);
                }
                Some(',' | ';' | '*' | '#') => {
                    self.i += 1;
                    continue;
                }
                Some('"' | '\'') => {
                    if let Value::Text(t, false) = self.text(false, sure) {
                        name = t;
                    }
                }
                Some(x) if named(x) => name = self.name(),
                // (`...rest`, `[name]: …`: what comes of it is not known, nor what it stands in place of)
                Some('.') => {
                    self.expression(sure, false);
                    out.clear();
                    continue;
                }
                Some('[') => {
                    self.i += 1;
                    self.list(']', sure);
                    out.clear();
                }
                Some(_) => {
                    self.odd();
                    return Value::Other;
                }
            }
            let over = self.blank();
            let mut value = Value::Other;
            match self.at(0) {
                Some(':') => {
                    self.i += 1;
                    value = self.expression(sure, false);
                }
                // (a name given a value where there is none; or a class's own, for each that is made)
                Some('=') => {
                    self.i += 1;
                    self.expression(false, true);
                }
                Some('(') => self.function(),
                // (`static { … }`)
                Some('{') => {
                    self.i += 1;
                    self.statements(Some('}'), false);
                }
                None | Some(',' | ';' | '}') => {}
                Some(_) if over => {}
                // (`async go() { … }`)
                Some(x)
                    if (named(x) || matches!(x, '[' | '*' | '"' | '\'' | '#'))
                        && matches!(&*name, "async" | "get" | "set" | "static") =>
                {
                    continue;
                }
                Some(_) => {
                    self.odd();
                    return Value::Other;
                }
            }
            out.push((name, value));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(by: &str, given: &str, cut: bool) -> Vec<Call> {
        calls(by, given, cut).0
    }

    fn lines(given: &str, cut: bool) -> Vec<(String, Option<String>, bool)> {
        found("exec", given, cut)
            .into_iter()
            .map(|c| match c.command {
                Command::Line(l) => (l, c.here, c.cut),
                Command::Words(w) => (w.join(" "), c.here, c.cut),
            })
            .collect()
    }

    #[test]
    fn the_command_is_the_field_that_is_it() {
        let words = |w: &[&str]| Command::Words(w.iter().map(|x| x.to_string()).collect());
        for (by, given, want) in [
            (
                "exec_command",
                r#"{"cmd":"go \"on\"\n./x","workdir":"/w","yield_time_ms":1000}"#,
                Some((Command::Line("go \"on\"\n./x".into()), Some("/w"))),
            ),
            (
                "shell",
                r#"{"command":["bash","-lc","go"],"workdir":"/w","justification":"python3 /x.py"}"#,
                Some((words(&["bash", "-lc", "go"]), Some("/w"))),
            ),
            (
                "shell_command",
                r#"{"timeout_ms":1,"command":"go","workdir":"w"}"#,
                Some((Command::Line("go".into()), None)),
            ),
            ("shell", r#"{"note":"go"}"#, None),
            ("shell", "go", None),
            ("shell", "", None),
        ] {
            let got = found(by, given, false);
            let want = want.map(|(command, here)| Call {
                command,
                here: here.map(str::to_string),
                cut: false,
            });
            assert_eq!(got, want.into_iter().collect::<Vec<_>>(), "{given}");
        }
        // (cut off)
        let cut = found("shell", r#"{"command":["bash","-lc","go ./x"#, true);
        assert_eq!(cut[0].command, words(&["bash", "-lc", "go ./x"]));
        assert!(cut[0].cut);
        assert!(!found("exec_command", r#"{"cmd":"go","work"#, true)[0].cut);
        assert_eq!(found("exec_command", r#"{"cm"#, true), []);
    }

    #[test]
    fn a_script_s_calls_are_those_it_surely_makes() {
        for (given, want) in [
            (
                "text(await tools.exec_command({cmd:`go ${x} on`,workdir:\"/w\"}))",
                vec!["go \0 on"],
            ),
            (
                "const r = await tools.exec_command({\n  cmd: \"a\\u4f60\\n\" ,\n});text(r.output)",
                vec!["a你\n"],
            ),
            (
                "const [a,b]=await Promise.all([tools.exec_command({cmd:'a'}),tools.exec_command({cmd:'b'})]);",
                vec!["a", "b"],
            ),
            (
                "tools.exec_command({cmd:String.raw`a\\d \\` b`})",
                vec!["a\\d \\` b"],
            ),
            ("tools.exec_command({cmd:\"a \"+b})", vec!["a \0"]),
            (
                "try { await tools.exec_command({cmd:'a'}) } catch (e) { tools.exec_command({cmd:'b'}) }",
                vec!["a"],
            ),
            // (none that is only spoken of)
            ("text('tools.exec_command({cmd:\"a\"})')", vec![]),
            (
                "// tools.exec_command({cmd:'a'})\n/* tools.exec_command({cmd:'b'}) */",
                vec![],
            ),
            ("text(\"/h/skills/ship/ship.py\")", vec![]),
            (
                "const re=/['\"`]/g; tools.exec_command({cmd:'a'})",
                vec!["a"],
            ),
            ("const n=4/2; tools.exec_command({cmd:'a/b'})", vec!["a/b"]),
            // (nor one that may not be come to, or whose command is not written out)
            (
                "if (x) { tools.exec_command({cmd:'a'}) } tools.exec_command({cmd:'b'})",
                vec!["b"],
            ),
            (
                "if (x) tools.exec_command({cmd:'a'}); tools.exec_command({cmd:'b'})",
                vec!["b"],
            ),
            (
                "if (x) {} else tools.exec_command({cmd:'a'})\ntools.exec_command({cmd:'b'})",
                vec!["b"],
            ),
            (
                "x && tools.exec_command({cmd:'a'}); x ? tools.exec_command({cmd:'b'}) : 0",
                vec![],
            ),
            (
                "const run = (cmd) => tools.exec_command({cmd}); const go = async c => { return tools.exec_command({cmd:'a'}) }",
                vec![],
            ),
            (
                "async function go(a) { return tools.exec_command({cmd:'a'}) }\ntools.exec_command({cmd:'b'})",
                vec!["b"],
            ),
            (
                "for (const x of l) { tools.exec_command({cmd:'a'}) }",
                vec![],
            ),
            (
                "const go = (c) => tools.exec_command({cmd:'a'})\ntools.exec_command({cmd:'b'})",
                vec!["b"],
            ),
            ("const go = (c) =>\n  tools.exec_command({cmd:'a'})", vec![]),
            ("tools.exec_command({cmd:['a','b'].join(' && ')})", vec![]),
            ("tools.exec_command({cmd:'a'.replace('a', 'b')})", vec![]),
            ("tools.exec_command({...o, cmd:'a'})", vec!["a"]),
            ("tools.exec_command({cmd:'a', ...o})", vec![]),
            ("eval(load('go'))(`python3 /h/x.py`)", vec![]),
            (
                "const r = c ? {output:''} : await tools.exec_command({cmd:'a'}); tools.exec_command({cmd:'b'})",
                vec!["b"],
            ),
            (
                "a = c || {}\ntools.exec_command({cmd:'a'})\nb?.go(tools.exec_command({cmd:'b'}))",
                vec!["a"],
            ),
            (
                "const o = {async go() { return tools.exec_command({cmd:'a'}) }, x: tools.exec_command({cmd:'b'})}",
                vec!["b"],
            ),
            (
                "class A { x = tools.exec_command({cmd:'a'})\n go() { tools.exec_command({cmd:'a'}) } }\ntools.exec_command({cmd:'b'})",
                vec!["b"],
            ),
            (
                "for (let i = tools.exec_command({cmd:'a'}); i < 1; tools.exec_command({cmd:'b'})) {}",
                vec!["a"],
            ),
            (
                "const go = (a = tools.exec_command({cmd:'a'})) => 1; function f(a = tools.exec_command({cmd:'a'})) {}",
                vec![],
            ),
            (
                "do { tools.exec_command({cmd:'a'}); if (x) break; tools.exec_command({cmd:'b'}) } while (y)\ntools.exec_command({cmd:'c'})",
                vec!["a", "c"],
            ),
            // (nor one that stands behind what may have ended the script)
            (
                "if (!x) exit(); text(await tools.exec_command({cmd:'a'}))",
                vec![],
            ),
            (
                "tools.exec_command({cmd:'a'}); if (x) return\ntools.exec_command({cmd:'b'})",
                vec!["a"],
            ),
            (
                "if (x) { throw new Error('no') } tools.exec_command({cmd:'a'})",
                vec![],
            ),
            (
                "const f = () => { return 1 }; for (const x of l) { if (x) break }\ntools.exec_command({cmd:'a'})",
                vec!["a"],
            ),
            (
                "const go = async () => text(`${(await tools.exec_command({cmd:'a'})).output}`)",
                vec![],
            ),
            (
                "text(`${(await tools.exec_command({cmd:'a'})).output}`)",
                vec!["a"],
            ),
            // (another's, by the same name)
            (
                "mine.exec_command({cmd:'a'}); exec_command({cmd:'b'})",
                vec![],
            ),
            // (and one that is not closed, or does not read on, does nothing)
            ("tools.exec_command({cmd:'a'}); if (x) {", vec![]),
            ("tools.exec_command({cmd:'a'}); a b", vec![]),
        ] {
            let got: Vec<String> = lines(given, false).into_iter().map(|(l, _, _)| l).collect();
            assert_eq!(got, want, "{given}");
        }
        let cut = lines(
            "text(await tools.exec_command({workdir:`/w`,cmd:`python3 /h/x",
            true,
        );
        assert_eq!(
            cut,
            [("python3 /h/x".to_string(), Some("/w".to_string()), true)]
        );
        // (whether that is all it can have run)
        for (given, want) in [
            ("text(await tools.exec_command({cmd:'a'}))", true),
            (
                "tools.exec_command({cmd:'a'}); tools.exec_command({cmd:'b'})",
                false,
            ),
            (
                "const r = await tools.exec_command({cmd:'a'}); if (r.exit_code) text(await tools.exec_command({cmd:'b'}))",
                false,
            ),
            (
                "const r = await tools.exec_command({cmd:'a'}); text(await tools.write_stdin({session_id: 1}))",
                false,
            ),
            (
                "const t = tools; tools.exec_command({cmd:'a'}); t.exec_command({cmd:'b'})",
                false,
            ),
            (
                "const go = (a = tools.exec_command({cmd:'a'})) => 1; go(tools.exec_command({cmd:'b'}))",
                false,
            ),
            ("tools.exec_command({cmd}); text('no')", false),
        ] {
            assert_eq!(calls("exec", given, false).1, want, "{given}");
        }
        // (nothing makes it long, or go on for ever)
        for odd in [
            "(",
            "{",
            "[",
            "tools.exec_command(",
            "tools.exec_command({",
            "`${",
            "a?b:",
            "/",
            "if(a)",
            "else ",
            "a=>",
            "x\n",
            "class ",
            "a: ",
            "({a(",
        ] {
            lines(&odd.repeat(20_000), true);
            lines(&odd.repeat(20_000), false);
        }
    }
}
