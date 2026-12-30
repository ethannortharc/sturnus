//! The commands of one step of an agent's: what the tool that runs them was given is a line (Claude Code), an object in
//! JSON (Codex's tools by their several names), or a script in JavaScript that calls the tool (Codex's `exec`). Only
//! the field that is the command is taken: another word of it, or a text the script prints, is none.
//!
//! What was given may be cut off anywhere: the record keeps only the beginning of it. It is then read as far as it goes.
//! In a script, a call is told where it is surely made: not one within an `if`, a loop or a function of the script's,
//! not one behind what may have ended the script, and not a command the script makes up of parts, beyond the parts it
//! writes out. Of the agent's other tools, by name, also those called where the script is meant to come: a loop goes
//! round, and a function of its is called where its name stands, or where it is handed on (`tools`).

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
pub(crate) enum Command {
    Line(String),
    /// a program and its words, started without a shell
    Words(Vec<String>),
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Call {
    pub(crate) command: Command,
    /// the folder it is told to be started in, as that is written (`UNKNOWN`, where it is not written out)
    pub(crate) here: Option<String>,
    /// it is only the beginning
    pub(crate) cut: bool,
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
    let of = |c: Call| {
        // (one that is not whole hangs on where the session stands, which is not known here)
        let here = c.here.as_deref();
        let here = here.filter(|h| h.starts_with('/') && !h.contains(UNKNOWN));
        match &c.command {
            Command::Line(l) => shell::did(l, home, here, c.cut),
            Command::Words(w) => shell::started(w, home, here, c.cut),
        }
    };
    Ran {
        lines: calls.into_iter().map(of).collect(),
        alone,
    }
}

/// The names of the agent's other tools that the script GIVEN calls (CUT: this is only the beginning of it): where it
/// surely does, and in its loops and functions, which are meant to be come to; of a function that has a name, only
/// where that stands in what is come to (in what is missing at the end, where this is only the beginning). Not behind
/// an `if`, a `?`, a `&&`, nor behind the script's end: whether it came to those, it does not say. None of a script
/// that cannot be read to its end.
pub fn tools(by: &str, given: &str, cut: bool) -> Vec<String> {
    if by != "exec" {
        return Vec::new();
    }
    let c: Vec<char> = given.chars().collect();
    let mut s = Script::of(&c, cut);
    s.statements(None, Goes::Surely);
    if s.odd { Vec::new() } else { s.others() }
}

/// The call that C, which the step BY was given, is where it is an object. None within: it is one, and no call; none
/// at all: it is a script.
fn object(by: &str, c: &[char], cut: bool) -> Option<Option<Call>> {
    // (`exec` was once given an object, as the others are; and a script may begin with a `{` as well)
    let first = c.iter().find(|x| !x.is_whitespace());
    if by == "exec" && first != Some(&'{') {
        return None;
    }
    let mut s = Script::of(c, cut);
    let v = s.expression(Goes::Surely, false);
    let one = call(v).filter(|_| !s.odd);
    (by != "exec" || one.is_some()).then_some(one)
}

/// Each command that is written out in what the step BY was given, also those a script comes to only where something
/// holds, or by a function of its; and the other texts of the script in which a patch may stand, each with whether what
/// was given ends within it. Of a script that cannot be read to its end, those before that.
pub(crate) fn every(by: &str, given: &str, cut: bool) -> (Vec<Call>, Vec<(String, bool)>) {
    let c: Vec<char> = given.chars().collect();
    if let Some(one) = object(by, &c, cut) {
        return (one.into_iter().collect(), Vec::new());
    }
    let mut s = Script::of(&c, cut);
    s.statements(None, Goes::Surely);
    (s.every, s.texts)
}

/// The commands the step BY surely ran, and whether there is one, and nothing else that it can have run.
fn calls(by: &str, given: &str, cut: bool) -> (Vec<Call>, bool) {
    let c: Vec<char> = given.chars().collect();
    if let Some(one) = object(by, &c, cut) {
        let alone = one.is_some();
        return (one.into_iter().collect(), alone);
    }
    let mut s = Script::of(&c, cut);
    s.statements(None, Goes::Surely);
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
    let here = of(&["workdir", "working_directory", "cwd"]).map(|v| match v {
        Value::Text(t, false) => t.clone(),
        _ => UNKNOWN.to_string(),
    });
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

/// What a script may have left before what follows in it, each a bit: the loop around; the function around; what a
/// `catch` would keep, by a `throw`; all of it.
type Left = u8;
const LOOP: Left = 1;
const FUNCTION: Left = 2;
const THROWN: Left = 4;
const SCRIPT: Left = 8;

/// Whether the script comes to what is read, where what stands before it has not left the script: GOES in what follows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Goes {
    /// only where something holds: behind an `if`, a `?`, a `&&`; what is caught
    Maybe,
    /// as it is meant to: within a loop; what a function does that is called
    Likely,
    Surely,
}

/// What the script itself does (the first), or a function of its that has a name.
#[derive(Debug, Default)]
struct Body {
    name: String,
    /// the other tools it calls, by name, and the names that stand in it, each where it likely comes to it
    tools: Vec<String>,
    says: Vec<String>,
}

/// JavaScript (or JSON, which is some of it), as far as it is needed to find the calls in it.
struct Script<'a> {
    c: &'a [char],
    i: usize,
    deep: usize,
    /// what is read here is only the beginning
    cut: bool,
    found: Vec<Call>,
    /// it may run more than what was found
    more: bool,
    /// all that are written out, wherever they stand; and the texts of its that may hold a patch
    every: Vec<Call>,
    texts: Vec<(String, bool)>,
    /// what it may have left, and what it has left for all that is known
    left: Left,
    over: Left,
    bodies: Vec<Body>,
    /// the one of them that is being read
    of: usize,
    /// the name that what is being read is given to
    owner: Option<String>,
    /// it is none that is understood here, or none at all
    odd: bool,
}

fn named(c: char) -> bool {
    c == '_' || c == '$' || c.is_alphanumeric()
}

/// What stands within an expression.
enum Part {
    Value(Value),
    /// a value by its name
    Name(String),
    /// `const`, `let`, `var`: a name comes next
    New,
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
            every: Vec::new(),
            texts: Vec::new(),
            left: 0,
            over: 0,
            bodies: vec![Body::default()],
            of: 0,
            owner: None,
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

    /// WHAT is left here. (Behind what surely left it, nothing is come to that could leave it.)
    fn leaves(&mut self, what: Left, goes: Goes) {
        if self.over != 0 {
            return;
        }
        self.left |= what;
        if goes > Goes::Maybe {
            self.over |= what;
        }
    }

    /// Behind what is left by WHAT and no further, with what had been left BEFORE it.
    fn past(&mut self, before: (Left, Left), what: Left) {
        self.left = (self.left & !what) | (before.0 & what);
        self.over = (self.over & !what) | (before.1 & what);
    }

    /// Where the function (or the script) being read comes to what stands here: what is kept of it.
    fn here(&mut self, goes: Goes) -> Option<&mut Body> {
        let on = goes > Goes::Maybe && self.over == 0;
        self.bodies.get_mut(self.of).filter(|_| on)
    }

    /// The other tools it calls, by name.
    fn others(self) -> Vec<String> {
        let mut on = vec![false; self.bodies.len()];
        let mut next = vec![0];
        while let Some(n) = next.pop() {
            if std::mem::replace(&mut on[n], true) {
                continue;
            }
            for (k, b) in self.bodies.iter().enumerate() {
                if self.cut || self.bodies[n].says.contains(&b.name) {
                    next.push(k);
                }
            }
        }
        let called = self.bodies.into_iter().zip(on).filter(|(_, on)| *on);
        called.flat_map(|(b, _)| b.tools).collect()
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
    fn text(&mut self, raw: bool, goes: Goes) -> Value {
        let Some(quote) = self.at(0) else {
            return Value::Other;
        };
        let (mut out, mut open) = (String::new(), true);
        self.i += 1;
        while let Some(x) = self.at(0) {
            self.i += 1;
            match x {
                x if x == quote => {
                    open = false;
                    break;
                }
                '$' if quote == '`' && self.at(0) == Some('{') => {
                    self.i += 1;
                    self.list('}', goes);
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
        if open {
            self.odd();
        }
        if out.contains("*** ") {
            self.texts.push((out.clone(), open));
        }
        Value::Text(out, open)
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
    fn statements(&mut self, end: Option<char>, goes: Goes) {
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
                _ => self.statement(goes),
            }
        }
    }

    fn statement(&mut self, goes: Goes) {
        if self.deep >= DEEP {
            return self.odd();
        }
        self.deep += 1;
        self.does(goes);
        self.deep -= 1;
    }

    fn does(&mut self, goes: Goes) {
        self.blank();
        let (from, before) = (self.i, (self.left, self.over));
        match self.at(0) {
            Some(';') => {
                self.i += 1;
                return;
            }
            Some('{') => {
                self.i += 1;
                return self.statements(Some('}'), goes);
            }
            Some(x) if named(x) => {}
            _ => return self.rest(goes),
        }
        match &*self.name() {
            "if" => {
                self.asked(goes);
                self.statement(Goes::Maybe);
                while self.comes("else") {
                    if !self.comes("if") {
                        return self.statement(Goes::Maybe);
                    }
                    // (asked only where what was asked before does not hold)
                    self.asked(Goes::Maybe);
                    self.statement(Goes::Maybe);
                }
            }
            word @ ("for" | "while") => {
                if word == "for" {
                    self.comes("await");
                }
                self.asked(goes);
                self.statement(goes.min(Goes::Likely));
                self.past(before, LOOP);
            }
            "switch" | "with" => {
                self.asked(goes);
                self.statement(Goes::Maybe);
                self.past(before, LOOP);
            }
            "do" => {
                self.statement(goes);
                if !self.comes("while") {
                    return self.odd();
                }
                self.asked(goes);
                self.past(before, LOOP);
            }
            "try" => {
                self.statement(goes);
                if self.comes("catch") {
                    // (come to where something was thrown, and then no more of that is left)
                    let thrown = self.over & !before.1 & THROWN != 0;
                    self.past(before, THROWN);
                    if self.called() {
                        self.list(')', Goes::Maybe);
                    }
                    self.statement(if thrown { goes } else { Goes::Maybe });
                }
                if self.comes("finally") {
                    // (come to however the others were left, but for the script's end; what they left is left behind it)
                    let (left, over) = (self.left, self.over);
                    self.past(before, LOOP | FUNCTION | THROWN);
                    self.statement(goes);
                    self.left |= left;
                    self.over |= over;
                }
            }
            "case" => {
                self.expression(Goes::Maybe, false);
                if self.at(0) != Some(':') {
                    return self.odd();
                }
                self.i += 1;
            }
            "break" | "continue" => {
                // (to a name, on the same line: whatever that stands before)
                let named = !self.blank() && self.at(0).is_some_and(named);
                self.name();
                self.leaves(if named { SCRIPT } else { LOOP }, goes);
            }
            word @ ("return" | "throw") => {
                let at = self.i;
                if self.blank() {
                    self.i = at;
                } else {
                    self.rest(goes);
                }
                self.leaves(if word == "return" { FUNCTION } else { THROWN }, goes);
            }
            "function" => self.function(true, goes),
            "async" if self.declares() => self.function(true, goes),
            "class" => self.class(true, goes),
            _ => {
                // (`name: …`)
                self.blank();
                if self.at(0) == Some(':') {
                    self.i += 1;
                    return self.statement(goes);
                }
                self.i = from;
                self.rest(goes);
            }
        }
    }

    /// Whether an `async` here is that of a `function` with a name, and not the first word of an expression.
    fn declares(&mut self) -> bool {
        let from = self.i;
        let there = !self.blank() && self.comes("function");
        if !there {
            self.i = from;
        }
        there
    }

    /// The question in `(…)`, or what a `for` goes over.
    fn asked(&mut self, goes: Goes) {
        if self.called() {
            self.list(')', goes);
        } else {
            self.odd();
        }
    }

    /// The expressions of a statement, up to its end.
    fn rest(&mut self, goes: Goes) {
        loop {
            self.expression(goes, true);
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
    fn list(&mut self, end: char, goes: Goes) {
        self.listed(end, goes, goes);
    }

    /// The same, where what stands behind a first `,` is gone through by REST.
    fn listed(&mut self, end: char, mut goes: Goes, rest: Goes) {
        loop {
            self.blank();
            match self.at(0) {
                Some(x) if x == end => {
                    self.i += 1;
                    return;
                }
                Some(',') => {
                    self.i += 1;
                    goes = goes.min(rest);
                }
                Some(';') if end == ')' => {
                    self.i += 1;
                    goes = goes.min(Goes::Likely);
                }
                _ => {
                    let from = self.i;
                    self.expression(goes, false);
                    if self.i == from {
                        return self.odd();
                    }
                }
            }
        }
    }

    /// An expression, up to the `,`, `;`, `:` or bracket that ends it. LINE: or up to the line's end, where that ends it.
    /// What it is, where it is written out.
    fn expression(&mut self, goes: Goes, line: bool) -> Value {
        if self.deep >= DEEP {
            self.odd();
            return Value::Other;
        }
        self.deep += 1;
        let owner = self.owner.clone();
        let v = self.parts(goes, line);
        self.owner = owner;
        self.deep -= 1;
        v
    }

    fn parts(&mut self, goes: Goes, line: bool) -> Value {
        // (whether a value just ended; whether what comes next is gone through; how many `… ? …` wait for their `:`)
        let (mut value, mut goes, mut asks) = (false, goes, 0usize);
        // (`"…" + x`)
        let (mut out, mut joined) = (None, false);
        // (the name that just stood here, and whether it is kept as one that is come to; whether one is being declared;
        // the name behind a `.` that just stood here)
        let (mut last, mut new, mut member) = (None::<(String, bool)>, false, String::new());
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
            let to = std::mem::take(&mut member);
            let part = match (x, self.at(1)) {
                ('"' | '\'', _) => Part::Value(self.text(false, goes)),
                ('`', _) => match self.text(false, goes) {
                    _ if value => Part::On,
                    v => Part::Value(v),
                },
                ('/', _) if !value => {
                    self.pattern();
                    Part::Value(Value::Other)
                }
                ('(', _) => {
                    let (found, left, over) = (self.found.len(), self.left, self.over);
                    let bodies = self.bodies.len();
                    self.i += 1;
                    // (a function among what is called with is handed on: it goes by no name)
                    let owner = if value { self.owner.take() } else { None };
                    // (what is done once something was thrown: all a `.catch` is given, and the second of a `.then`)
                    match &*to {
                        "catch" => self.list(')', Goes::Maybe),
                        "then" => self.listed(')', goes, Goes::Maybe),
                        _ => self.list(')', goes),
                    }
                    self.owner = owner.or(self.owner.take());
                    let at = self.i;
                    self.blank();
                    if (self.at(0), self.at(1)) == (Some('='), Some('>')) {
                        // (those were a function's words, then)
                        self.more |= self.found.len() > found;
                        self.found.truncate(found);
                        (self.left, self.over) = (left, over);
                    } else if !value && self.at(0) == Some('(') {
                        self.at_once(bodies, goes);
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
                        self.list(']', goes);
                        Part::On
                    } else {
                        Part::Value(self.items(goes))
                    }
                }
                ('{', _) if !value => {
                    self.i += 1;
                    Part::Value(self.fields(goes))
                }
                ('=', Some('>')) if value => {
                    self.i += 2;
                    self.body(line, goes);
                    Part::On
                }
                // (given something: that is no coming to it, and a function in what it is given goes by its name)
                ('=', next) if value && next != Some('=') => {
                    self.i += 1;
                    if let Some((name, kept)) = last.take() {
                        if kept {
                            self.bodies[self.of].says.pop();
                        }
                        self.owner = Some(name);
                    }
                    Part::Sign(x)
                }
                ('.', Some('.')) if self.at(2) == Some('.') => {
                    self.i += 3;
                    Part::Sign(x)
                }
                ('?', Some('.')) if !self.at(2).is_some_and(|x| x.is_ascii_digit()) => {
                    self.i += 2;
                    goes = goes.min(Goes::Likely);
                    member = self.member(goes);
                    Part::On
                }
                ('.', _) => {
                    self.i += 1;
                    member = self.member(goes);
                    Part::On
                }
                ('?', next) => {
                    let two = next == Some('?');
                    self.i += if two { 2 } else { 1 };
                    asks += usize::from(!two);
                    goes = Goes::Maybe;
                    Part::Sign(x)
                }
                (':', _) => {
                    self.i += 1;
                    asks -= 1;
                    Part::Sign(x)
                }
                ('&' | '|', Some(next)) if next == x => {
                    self.i += 2;
                    goes = Goes::Maybe;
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
                (x, _) if named(x) => match self.word(value, goes) {
                    Some(p) => p,
                    None => break,
                },
                _ => {
                    self.odd();
                    break;
                }
            };
            let declared = std::mem::replace(&mut new, matches!(part, Part::New));
            last = None;
            let part = match part {
                Part::Name(name) => {
                    let kept = self.here(goes).filter(|_| !declared);
                    let kept = kept.map(|b| b.says.push(name.clone())).is_some();
                    last = Some((name, kept));
                    Part::Value(Value::Other)
                }
                Part::New => Part::Sign(' '),
                part => part,
            };
            match part {
                Part::Name(_) | Part::New => {}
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
    fn word(&mut self, value: bool, goes: Goes) -> Option<Part> {
        let name = self.name();
        if value {
            if matches!(&*name, "in" | "instanceof" | "of" | "as" | "from") {
                return Some(Part::Sign(' '));
            }
            self.odd();
            return None;
        }
        Some(match &*name {
            "const" | "let" | "var" => Part::New,
            "await" | "typeof" | "new" | "void" | "delete" | "yield" | "import" | "export" => {
                Part::Sign(' ')
            }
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
                self.function(false, goes);
                Part::Value(Value::Other)
            }
            "class" => {
                self.class(false, goes);
                Part::Value(Value::Other)
            }
            "if" | "else" | "for" | "while" | "do" | "switch" | "case" | "try" | "catch"
            | "finally" | "return" | "throw" | "break" | "continue" => {
                self.odd();
                return None;
            }
            "String" if self.c[self.i..].starts_with(&['.', 'r', 'a', 'w', '`']) => {
                self.i += 4;
                Part::Value(self.text(true, goes))
            }
            "tools" => {
                self.tool(goes);
                Part::Value(Value::Other)
            }
            _ => {
                self.ends(&name, goes);
                Part::Name(name)
            }
        })
    }

    /// Behind the word NAME: where that is what ends a script, and is called, what follows may not be come to.
    fn ends(&mut self, name: &str, goes: Goes) {
        if matches!(name, "exit" | "quit" | "abort") && self.called() {
            self.list(')', goes);
            self.leaves(SCRIPT, goes);
        }
    }

    /// The name behind a `.`.
    fn member(&mut self, goes: Goes) -> String {
        self.blank();
        if self.at(0) == Some('#') {
            self.i += 1;
        }
        let name = self.name();
        self.ends(&name, goes);
        name
    }

    /// Behind `tools`: whether it is the one that runs a command, and is called.
    fn tool(&mut self, goes: Goes) {
        let from = self.i;
        self.blank();
        if self.at(0) == Some('.') {
            self.i += 1;
            if self.comes("exec_command") && self.called() {
                self.blank();
                let texts = self.texts.len();
                let v = match self.at(0) {
                    Some(')') => Value::Other,
                    _ => self.expression(goes, false),
                };
                self.list(')', goes);
                let one = call(v);
                if one.is_some() {
                    // (what stands in a command is the command's)
                    self.texts.truncate(texts);
                }
                self.every.extend(one.clone());
                let one = one.filter(|_| goes == Goes::Surely && self.left == 0);
                self.more |= one.is_none();
                self.found.extend(one);
                return;
            }
            self.blank();
            let name = self.name();
            if !name.is_empty()
                && self.called()
                && let Some(b) = self.here(goes)
            {
                b.tools.push(name);
            }
        }
        // (another of them, or handed on: what comes of that is not known)
        self.i = from;
        self.more = true;
    }

    /// What a function does, which GO goes through, by the name it is called by. One that has none is handed on, or
    /// called where it is written: what it does counts as done here, as far as the script comes to here (GOES).
    fn done(&mut self, name: Option<String>, goes: Goes, go: impl FnOnce(&mut Self, Goes)) {
        let before = (self.left, self.over);
        if let Some(name) = name {
            let body = Body {
                name,
                ..Body::default()
            };
            let (of, owner) = (self.of, self.owner.take());
            self.of = self.bodies.len();
            self.bodies.push(body);
            self.over = 0;
            go(self, Goes::Likely);
            (self.of, self.owner) = (of, owner);
        } else {
            go(self, goes.min(Goes::Likely));
        }
        self.over = before.1;
        self.past(before, LOOP | FUNCTION);
    }

    /// Of the functions read since there were BODIES of them, the one that is called where it is written, though what
    /// comes of it is given a name.
    fn at_once(&mut self, bodies: usize, goes: Goes) {
        let once = format!("(…) {bodies}");
        let mut any = false;
        for b in self.bodies.iter_mut().skip(bodies) {
            if self.owner.as_ref() == Some(&b.name) {
                (b.name, any) = (once.clone(), true);
            }
        }
        if let Some(b) = self.here(goes).filter(|_| any) {
            b.says.push(once);
        }
    }

    /// What a function does, behind its `=>`.
    fn body(&mut self, line: bool, goes: Goes) {
        self.blank();
        let block = self.at(0) == Some('{');
        self.done(self.owner.clone(), goes, |s, goes| {
            if block {
                s.i += 1;
                s.statements(Some('}'), goes);
            } else {
                s.expression(goes, line);
            }
        });
    }

    /// The same behind `function`, or behind a name in a class or an object: its words, and what it does. DECLARED: it
    /// is called by the name it has itself.
    fn function(&mut self, declared: bool, goes: Goes) {
        self.blank();
        if self.at(0) == Some('*') {
            self.i += 1;
            self.blank();
        }
        let name = Some(self.name()).filter(|_| declared);
        self.asked(Goes::Maybe);
        self.blank();
        if self.at(0) != Some('{') {
            return self.odd();
        }
        self.i += 1;
        self.done(name.or(self.owner.clone()), goes, |s, goes| {
            s.statements(Some('}'), goes);
        });
    }

    /// A class: what it does is done where its name stands (`new Name()`).
    fn class(&mut self, declared: bool, goes: Goes) {
        self.blank();
        let name = Some(self.name()).filter(|_| declared);
        while let Some(x) = self.at(0).filter(|x| *x != '{') {
            self.i += 1;
            if x == '(' {
                self.list(')', Goes::Maybe);
            }
        }
        if self.at(0).is_none() {
            return self.odd();
        }
        self.i += 1;
        self.done(name.or(self.owner.clone()), goes, |s, goes| {
            s.fields(goes);
        });
    }

    /// What stands in a list, up to its `]`.
    fn items(&mut self, goes: Goes) -> Value {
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
                    out.push(self.expression(goes, false));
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
    fn fields(&mut self, goes: Goes) -> Value {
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
                    if let Value::Text(t, false) = self.text(false, goes) {
                        name = t;
                    }
                }
                Some(x) if named(x) => name = self.name(),
                // (`...rest`, `[name]: …`: what comes of it is not known, nor what it stands in place of)
                Some('.') => {
                    self.expression(goes, false);
                    out.clear();
                    continue;
                }
                Some('[') => {
                    self.i += 1;
                    self.list(']', goes);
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
                    value = self.expression(goes, false);
                }
                // (a name given a value where there is none; or a class's own, for each that is made)
                Some('=') => {
                    self.i += 1;
                    self.expression(goes.min(Goes::Likely), true);
                }
                Some('(') => self.function(false, goes),
                // (`static { … }`)
                Some('{') => {
                    self.i += 1;
                    self.statements(Some('}'), goes.min(Goes::Likely));
                }
                // (`{ name }`: what goes by that name)
                None | Some(',' | ';' | '}') => {
                    if let Some(b) = self.here(goes) {
                        b.says.push(name.clone());
                    }
                }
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
                Some((Command::Line("go".into()), Some("w"))),
            ),
            (
                "shell_command",
                r#"{"timeout_ms":1,"command":"go"}"#,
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
    fn the_other_tools_of_a_script_are_those_it_is_meant_to_come_to() {
        for (given, what) in [
            ("text(await tools.a({}))", "a"),
            (
                "const r = await tools.a({q: `${await tools.b({})}`}); text(r)",
                "a b",
            ),
            ("await Promise.all([tools.a({}), tools.b({})])", "a b"),
            // a loop goes round
            (
                "for (const id of ids) { if (!id) continue; await tools.a({id}) }",
                "a",
            ),
            ("for (let i = 0; i < 3; i++) await tools.a({i})", "a"),
            (
                "let r; do { r = await tools.a({}); if (r.done) break } while (await tools.b({}))",
                "a b",
            ),
            (
                "while (more) { r = await tools.a({}) } await tools.b({})",
                "a b",
            ),
            ("for (const x of l) { break; tools.a({}) } tools.b({})", "b"),
            // behind what need not hold
            ("if (false) { await tools.a({}) } else { tools.b({}) }", ""),
            ("if (await tools.a({})) tools.b({})", "a"),
            (
                "ok ? tools.a({}) : tools.b({}); ok && tools.c({}); ok || tools.d({}); ok ?? tools.e({})",
                "",
            ),
            ("switch (await tools.a({})) { case 1: tools.b({}) }", "a"),
            (
                "try { await tools.a({}) } catch (e) { tools.b({}) } finally { tools.c({}) }",
                "a c",
            ),
            (
                "await tools.a({}).catch(e => tools.b({e})); await tools.c({}).catch(e => { throw e }); tools.d({})",
                "a c d",
            ),
            (
                "if (ok) { text(1) } else if (await tools.a({})) { text(2) }",
                "",
            ),
            (
                "await p.then(r => tools.a({r}), e => tools.b({e})); p?.then(null, () => tools.c({}))",
                "a",
            ),
            // what is thrown goes no further than to its `catch`, which is then come to
            (
                "try { throw Error('x'); tools.a({}) } catch (e) { tools.b({}) } tools.c({})",
                "b c",
            ),
            (
                "try { throw 1 } catch (e) { return } finally { tools.a({}) } tools.b({})",
                "a",
            ),
            ("try { throw 1 } finally { tools.a({}) } tools.b({})", "a"),
            (
                "try { return tools.a({}) } catch (e) { tools.b({}) } finally { tools.c({}) } tools.d({})",
                "a c",
            ),
            ("try { exit() } finally { tools.a({}) }", ""),
            (
                "for (const x of l) { try { throw x } catch { continue } finally { tools.a({x}) } tools.b({}) } tools.c({})",
                "a c",
            ),
            // behind the script's end
            ("await tools.a({}); return 1; tools.b({})", "a"),
            ("await tools.a({}); exit(); tools.b({})", "a"),
            ("if (!q) return; await tools.a({})", "a"),
            // a function by its name: where that stands
            ("const go = q => tools.a({q}); text(42)", ""),
            ("const go = q => tools.a({q}); text(await go('x'))", "a"),
            (
                "const go = async (q) => { return await tools.a({q}) }; await Promise.all(l.map(go))",
                "a",
            ),
            ("async function go(q) { return tools.a({q}) } text(1)", ""),
            (
                "async function go(q) { return tools.a({q}) }\ntext(1)\nasync /* one */ function no() { tools.b({}) }",
                "",
            ),
            (
                "async function go(q) { return tools.a({q}) } await go(2)",
                "a",
            ),
            ("const async = 1\nasync\nfunction go() { tools.a({}) }", ""),
            ("async () => { await tools.a({}) }", "a"),
            (
                "text(await go(1)); async function go(q) { return tools.a({q}) }",
                "a",
            ),
            (
                "const go = async function run(q) { return tools.a({q}) }; text(1)",
                "",
            ),
            (
                "const go = async function run(q) { return tools.a({q}) }; go(1)",
                "a",
            ),
            ("let go; go = q => tools.a({q}); text(1)", ""),
            ("const a = 1, go = q => tools.a({q}); text(a)", ""),
            ("const go = () => { go(); tools.a({}) }; text(1)", ""),
            (
                "const one = () => tools.a({}), two = () => one(); text(1)",
                "",
            ),
            (
                "const one = () => tools.a({}), two = () => one(); two()",
                "a",
            ),
            ("const go = () => tools.a({}); if (ok) go()", ""),
            ("const go = () => { throw 1 }; tools.a({})", "a"),
            (
                "const api = { get: id => tools.a({id}), async put(id) { return tools.b({id}) } }; text(1)",
                "",
            ),
            (
                "const api = { get: id => tools.a({id}), async put(id) { return tools.b({id}) } }; api.put(1)",
                "a b",
            ),
            ("const go = q => tools.a({q}); run({ go })", "a"),
            (
                "class Box { static get() { return tools.a({}) } } text(1)",
                "",
            ),
            (
                "class Box { static get() { return tools.a({}) } } Box.get()",
                "a",
            ),
            // one that is handed on, or called where it is written
            ("const all = l.map(id => tools.a({id})); text(1)", "a"),
            (
                "const r = await Promise.all(l.map(async id => { const x = await tools.a({id}); return x })); text(r)",
                "a",
            ),
            ("(async () => { await tools.a({}) })()", "a"),
            (
                "const r = await (async () => { return tools.a({}) })(); text(1)",
                "a",
            ),
            (
                "const r = (async () => { return tools.a({}) }); text(1)",
                "",
            ),
            // not read to its end; none of these
            ("await tools.a({}); )", ""),
            (
                "text('tools.a({})'); const f = tools.a; tools[name]({})",
                "",
            ),
        ] {
            assert_eq!(tools("exec", given, false).join(" "), what, "{given}");
        }
        // (what is missing at the end may come to it)
        assert_eq!(
            tools("exec", "const go = q => tools.a({q}); const l", true),
            ["a"]
        );
        assert_eq!(
            tools("exec", "if (ok) { tools.a({}); const l", true),
            [""; 0]
        );
        assert_eq!(tools("Bash", "tools.a({})", false), [""; 0]);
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
