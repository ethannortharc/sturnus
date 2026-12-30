//! What a step of an agent's changed, as far as what its tool was given says it: the files a file tool or a patch
//! changes, and the folders its commands put work into a repository in (`git commit`, `git push` and their like).
//! Nothing is run, and the disk is not asked.
//!
//! The record keeps only the beginning of a step, and what puts the work in often stands at a command's end. So this is
//! read of the whole of it, when the conversation's line is met (`said_of`), and kept beside the step; of a step the
//! record has from before that, it is read of the beginning that was kept (`made_in`).
//!
//! A command is gone through as a shell goes through it (`shell::read`): what stands in quotes, in a text it hands to a
//! program (`<<E`) or behind a `#` is no command, and a `cd` holds until the shell it was given to ends. Told is what it
//! is meant to do: also what stands behind `&&`, `||` or an `if`, each branch by itself, and what a loop does with each
//! word it goes over. Not told is a folder that cannot be known from the command alone (`$dir`), what only looks
//! (`git push --dry-run`), and what is done on another machine or by a program of its own.

use std::collections::HashMap;
use std::rc::Rc;

use crate::calls::{self, Command};
use crate::items::KEPT;
use crate::py::{Obj, at, get, or_ref, py_str, str_or};
use crate::shell::read::{Chain, Join, List, Part, Pipe, Step, What, Word, read};
use crate::shell::{UNKNOWN, own_words};

/// The agent's tools that change the file they are given.
const FILES: [&str; 5] = ["Write", "Edit", "MultiEdit", "NotebookEdit", "StrReplace"];
/// Commands of a line that are gone through (those of a loop each time), rounds of a loop, and commands within commands.
const STEPS: usize = 2000;
const ROUNDS: usize = 50;
const DEEP: usize = 12;

/// What the step BY changed, which was given GIVEN (CUT: this is only the beginning of it), each once: a path, whole or
/// from the home folder (`~/…`), or from the folder the step was begun in (`.`: that folder itself).
pub fn made(by: &str, given: &str, cut: bool) -> Vec<String> {
    let mut out = Vec::new();
    if FILES.contains(&by) {
        out.extend(way(Some(""), whole(given, cut)));
    } else if by == "apply_patch" {
        patched(given, Some(""), cut, &mut out);
    } else if calls::runs(by) && (given.contains("git") || given.contains("*** ")) {
        if by == "Bash" {
            Goes::of(cut, &mut out).script(&mut At::of(Some("")), given);
        } else {
            let (every, texts) = calls::every(by, given, cut);
            for c in every {
                let here = match &c.here {
                    Some(h) => way(Some(""), h),
                    None => Some(String::new()),
                };
                let (mut at, mut goes) = (At::of(here.as_deref()), Goes::of(c.cut, &mut out));
                match &c.command {
                    Command::Line(l) => goes.script(&mut at, l),
                    Command::Words(w) => goes.start(&mut at, w),
                }
            }
            for (text, cut) in texts {
                patched(&text, Some(""), cut, &mut out);
            }
        }
    }
    let mut once = Vec::new();
    for p in out {
        let p = if p.is_empty() { ".".to_string() } else { p };
        if !once.contains(&p) {
            once.push(p);
        }
    }
    once
}

/// The same of a step as the record writes it: `NAME(the beginning of what it was given)`.
pub fn made_in(step: &str) -> Vec<String> {
    let Some((by, given)) = step.split_once('(') else {
        return Vec::new();
    };
    let given = given.strip_suffix(')').unwrap_or(given);
    let codex = by == "apply_patch" || (by != "Bash" && calls::runs(by));
    let most = if codex { KEPT.1 } else { KEPT.0 };
    made(by, given, given.chars().count() >= most)
}

/// What each step of one line of a conversation changed: a list for each tool call the line has, in their order (that of
/// the items `line_items` makes of them). Claude Code says in every line where its shell stands: a path from there is
/// told whole.
pub(crate) fn of_line(line: &Obj) -> Vec<Vec<String>> {
    let typ = at(line, "type").as_str();
    if typ == Some("response_item") {
        let p = at(line, "payload");
        return match get(p, "type").as_str() {
            Some("function_call" | "custom_tool_call") => {
                let given = str_or(&[get(p, "arguments"), get(p, "input")]);
                vec![made(&py_str(get(p, "name")), &given, false)]
            }
            _ => Vec::new(),
        };
    }
    let content = if matches!(typ, Some("user" | "assistant")) {
        get(at(line, "message"), "content")
    } else {
        or_ref(at(line, "content"), at(line, "message"))
    };
    let here = at(line, "cwd").as_str();
    let calls = content.as_array().map_or(&[][..], Vec::as_slice).iter();
    calls
        .filter(|x| get(x, "type").as_str() == Some("tool_use"))
        .map(|x| {
            let of = |k| get(get(x, "input"), k);
            let given = ["command", "file_path", "notebook_path", "path"].map(of);
            let made = made(&py_str(get(x, "name")), &str_or(&given), false);
            let whole = |p: String| here.and_then(|h| way(Some(h), &p)).unwrap_or(p);
            made.into_iter().map(whole).collect()
        })
        .collect()
}

/// Where TO leads from HERE (None: not known): both a whole path, one from the home folder, or one from the folder the
/// step was begun in. A `..` takes away the name before it, as the shells do it. Of a path whose end is not known
/// (`/w/app/$name`), the folder before that: what is changed there is changed in it.
fn way(here: Option<&str>, to: &str) -> Option<String> {
    let to = match to.find([UNKNOWN, '\n']) {
        Some(i) => &to[..=to[..i].rfind('/')?],
        None => to,
    };
    if to.is_empty() {
        return None;
    }
    let own = to.starts_with('/') || to == "~" || to.starts_with("~/");
    let path = if own {
        to.to_string()
    } else {
        format!(
            "{}/{to}",
            Some(here?).filter(|h| !h.is_empty()).unwrap_or(".")
        )
    };
    let (root, rest) = match path.strip_prefix('/') {
        Some(rest) => ("/", rest),
        None if path.starts_with('~') => ("~", &path[1..]),
        None => ("", &*path),
    };
    let mut names: Vec<&str> = Vec::new();
    for n in rest.split('/') {
        match n {
            "" | "." => {}
            ".." if names.last().is_some_and(|l| *l != "..") => {
                names.pop();
            }
            ".." if root == "/" => {}
            n => names.push(n),
        }
    }
    let rest = names.join("/");
    Some(match root {
        "~" if rest.is_empty() => "~".to_string(),
        "~" => format!("~/{rest}"),
        root => format!("{root}{rest}"),
    })
}

/// NAME, as far as it is whole where it may be cut off at its end: the folder it lies in.
fn whole(name: &str, cut: bool) -> &str {
    match name.rfind('/') {
        Some(i) if cut => &name[..i],
        None if cut => "",
        _ => name,
    }
}

/// The files that the patches in TEXT change, which are named from HERE on (Codex's form: a line for each file). What a
/// patch puts into a file begins with a sign of its own, and names none.
fn patched(text: &str, here: Option<&str>, cut: bool, out: &mut Vec<String>) {
    const FILE: [&str; 4] = ["Update File: ", "Add File: ", "Delete File: ", "Move to: "];
    let mut lines = text.split('\n').peekable();
    while let Some(l) = lines.next() {
        let name = l.strip_prefix("*** ");
        let name = name.and_then(|l| FILE.iter().find_map(|f| l.strip_prefix(f)));
        if let Some(name) = name {
            out.extend(way(here, whole(name.trim(), cut && lines.peek().is_none())));
        }
    }
}

/// Whether `git VERB` with ARGS puts work into the repository, and does not only look, try, or take it back.
fn puts(verb: &str, args: &[String]) -> bool {
    let told = |words: &[&str]| {
        let mut args = args.iter().take_while(|x| *x != "--");
        args.any(|x| words.contains(&x.split('=').next().unwrap_or(x)))
    };
    let looks = match verb {
        "push" => args.iter().any(|x| {
            let letters = x.strip_prefix('-').filter(|s| !s.starts_with(['-', 'o']));
            letters.is_some_and(|s| s.contains('n'))
        }),
        "apply" => told(&["--check", "--stat", "--numstat", "--summary"]) && !told(&["--apply"]),
        "commit" | "merge" | "rebase" | "cherry-pick" | "revert" | "am" => false,
        _ => return false,
    };
    const NOT: [&str; 6] = [
        "--dry-run",
        "--abort",
        "--quit",
        "--show-current-patch",
        "--help",
        "-h",
    ];
    !looks && !told(&NOT)
}

/// The line that a shell is handed among its own words REST (`-c`), and what stands behind that.
fn handed(rest: &[String]) -> Option<(&String, &[String])> {
    let (mut i, mut line) = (0, false);
    while let Some(s) = rest.get(i).and_then(|x| x.strip_prefix(['-', '+'])) {
        i += 1;
        match s.strip_prefix('-') {
            // (`--`, and a `-` alone: no more of its own words)
            Some("") => break,
            None if s.is_empty() => break,
            Some(long) => i += usize::from(matches!(long, "rcfile" | "init-file")),
            None => {
                line |= s.contains('c');
                // (`-o NAME`)
                i += usize::from(s.ends_with('o'));
            }
        }
    }
    let (first, args) = rest.get(i..)?.split_first()?;
    line.then_some((first, args))
}

/// A shell, at a point of a line.
#[derive(Clone, Default)]
struct At {
    /// where it stands, from where the step was begun ('': there; None: not known), and where it stood before
    here: Option<String>,
    was: Option<String>,
    /// the folders `pushd` left
    left: Vec<Option<String>>,
    vars: HashMap<String, String>,
    /// what a function of the line's was called with
    args: Vec<String>,
    /// what the names stand for that the line gives to commands of its own
    does: HashMap<String, Rc<Step>>,
}

impl At {
    fn of(here: Option<&str>) -> At {
        At {
            here: here.map(str::to_string),
            ..At::default()
        }
    }

    /// In another folder from here on.
    fn goes(&mut self, to: Option<String>) {
        self.was = std::mem::replace(&mut self.here, to);
    }
}

/// A line that is gone through.
struct Goes<'a> {
    /// the line as it is written, where a patch may stand in a text that it hands to a program
    text: String,
    cut: bool,
    out: &'a mut Vec<String>,
    steps: usize,
    deep: usize,
}

impl<'a> Goes<'a> {
    fn of(cut: bool, out: &'a mut Vec<String>) -> Goes<'a> {
        Goes {
            text: String::new(),
            cut,
            out,
            steps: STEPS,
            deep: 0,
        }
    }

    /// F, unless too much stands within one another already.
    fn deeper(&mut self, f: impl FnOnce(&mut Self)) {
        if self.deep < DEEP {
            self.deep += 1;
            f(self);
            self.deep -= 1;
        }
    }

    fn script(&mut self, at: &mut At, text: &str) {
        if text.contains("*** ") {
            self.text = text.to_string();
        }
        let c: Vec<char> = text.chars().collect();
        let l = read(&c).list;
        self.deeper(|g| g.list(at, &l));
    }

    fn list(&mut self, at: &mut At, l: &List) {
        for c in l {
            if c.apart {
                self.chain(&mut at.clone(), c);
            } else {
                self.chain(at, c);
            }
        }
    }

    fn chain(&mut self, at: &mut At, c: &Chain) {
        self.pipe(at, &c.first);
        for (join, p) in &c.rest {
            if *join == Join::And {
                self.pipe(at, p);
                continue;
            }
            // (what is done instead: the shell stands where the first led, as far as that is known)
            let mut other = at.clone();
            self.pipe(&mut other, p);
            if at.here.is_none() {
                *at = other;
            }
        }
    }

    fn pipe(&mut self, at: &mut At, p: &Pipe) {
        if let [one] = &p.steps[..] {
            return self.step(at, one);
        }
        for s in &p.steps {
            self.step(&mut at.clone(), s);
        }
    }

    fn step(&mut self, at: &mut At, s: &Step) {
        if self.steps == 0 {
            return;
        }
        self.steps -= 1;
        for a in &s.aside {
            self.word(at, &a.word);
        }
        match &s.what {
            What::Simple { sets, words } => self.simple(at, sets, words),
            What::Group(l) => self.list(at, l),
            What::Apart(l) => self.list(&mut at.clone(), l),
            What::If { arms, last } => {
                // (the first branch is what is meant: from there it goes on)
                let mut went = None;
                for (ask, then) in arms {
                    let mut own = at.clone();
                    self.list(&mut own, ask);
                    self.list(&mut own, then);
                    went.get_or_insert(own);
                }
                if let Some(last) = last {
                    self.list(&mut at.clone(), last);
                }
                *at = went.unwrap_or_default();
            }
            What::While { ask, body, .. } => {
                self.list(at, ask);
                self.list(at, body);
            }
            What::For { name, over, body } => {
                let mut each = match over {
                    Some(words) => self.words(at, words),
                    None => at.args.clone(),
                };
                if each.is_empty() {
                    each.push(UNKNOWN.to_string());
                }
                for t in each.into_iter().take(ROUNDS) {
                    at.vars.insert(name.clone(), t);
                    self.list(at, body);
                }
            }
            What::Case { arms, .. } => {
                for l in arms {
                    self.list(&mut at.clone(), l);
                }
            }
            What::Named(name, body) => {
                at.does.insert(name.clone(), body.clone());
            }
            What::Test(..) | What::Sum(_) | What::Unknown => {}
        }
    }

    fn simple(&mut self, at: &mut At, sets: &[Word], words: &[Word]) {
        let mut own = Vec::new();
        for w in sets {
            let mut value = String::new();
            self.parts(at, &w.parts, &mut value);
            own.extend(w.set.clone().map(|name| (name, value)));
        }
        if words.is_empty() {
            return at.vars.extend(own);
        }
        let words = self.words(at, words);
        self.start(at, &words);
    }

    /// The words WORDS come to: what a variable holds, or a command prints, is several where blanks stand in it.
    fn words(&mut self, at: &At, words: &[Word]) -> Vec<String> {
        let mut out = Vec::new();
        for w in words {
            let made = |p: &Part| matches!(p, Part::Var(..) | Part::Run(_));
            if let [Part::Var(name, None, _)] = &w.parts[..]
                && matches!(&**name, "@" | "*")
                && w.set.is_none()
            {
                out.extend(at.args.iter().cloned());
                continue;
            }
            let t = self.word(at, w);
            if !w.quoted && w.parts.iter().any(made) {
                out.extend(t.split_whitespace().map(str::to_string));
            } else {
                out.push(t);
            }
        }
        out
    }

    /// The word W, with `UNKNOWN` where something of it is not known; and what stands within it is gone through.
    fn word(&mut self, at: &At, w: &Word) -> String {
        let mut out = String::new();
        if let Some(name) = &w.set {
            out = format!("{name}=");
        }
        self.parts(at, &w.parts, &mut out);
        if w.glob && out != "[" {
            out.push(UNKNOWN);
        }
        out
    }

    fn parts(&mut self, at: &At, parts: &[Part], out: &mut String) {
        for p in parts {
            match p {
                Part::Text(t) => out.push_str(t),
                Part::Home => out.push('~'),
                Part::Var(name, or, _) => {
                    let nth = name.parse::<usize>().ok().and_then(|n| n.checked_sub(1));
                    let value = match (nth, &**name) {
                        (Some(n), _) => at.args.get(n).cloned(),
                        (None, "PWD") => Some(stands(at)),
                        (None, "HOME") if !at.vars.contains_key(name) => Some("~".to_string()),
                        (None, _) => at.vars.get(name).cloned(),
                    };
                    let empty = or.as_ref().is_some_and(|or| or.empty);
                    let value = value.filter(|v| !(empty && v.is_empty()));
                    match (value, or.as_ref().and_then(|or| or.parts.as_ref())) {
                        (Some(v), _) => out.push_str(&v),
                        // (`${X:-…}`: what is meant where nothing else was said)
                        (None, Some(parts)) => self.parts(at, parts, out),
                        (None, None) => out.push(UNKNOWN),
                    }
                }
                Part::Run(l) => {
                    self.deeper(|g| g.list(&mut at.clone(), l));
                    let says = self.says(at, l);
                    out.push_str(says.as_deref().unwrap_or("\0"));
                }
                Part::Unknown(_) => out.push(UNKNOWN),
            }
        }
    }

    /// What the commands L print, where that is a folder that is known: `pwd`, and the top of the repository that they
    /// stand in, which is in the same one.
    fn says(&mut self, at: &At, l: &List) -> Option<String> {
        let [Chain { first, rest, .. }] = &l[..] else {
            return None;
        };
        let ([one], []) = (&first.steps[..], &rest[..]) else {
            return None;
        };
        let What::Simple { words, .. } = &one.what else {
            return None;
        };
        let words: Vec<String> = words.iter().map(|w| self.word(at, w)).collect();
        match &words.iter().map(|w| &**w).collect::<Vec<_>>()[..] {
            ["pwd"] | ["pwd", "-P" | "-L"] | ["git", "rev-parse", "--show-toplevel"] => {
                Some(stands(at))
            }
            ["git", "-C", to, "rev-parse", "--show-toplevel"] => way(at.here.as_deref(), to),
            _ => None,
        }
    }

    /// The program that WORDS begin with, started with the rest of them.
    fn start(&mut self, at: &mut At, words: &[String]) {
        let Some((by, rest)) = words.split_first() else {
            return;
        };
        // (within itself a function's name stands for nothing: another round of it would tell the same)
        if let Some(body) = at.does.remove(by) {
            let was = std::mem::replace(&mut at.args, rest.to_vec());
            self.deeper(|g| g.step(at, &body));
            at.args = was;
            at.does.entry(by.clone()).or_insert(body);
            return;
        }
        let name = by.rsplit('/').next().unwrap_or(by);
        if let Some(n) = own_words(name, rest) {
            if matches!(name, "builtin" | "command") {
                return self.start(at, &rest[n..]);
            }
            let mut other = at.clone();
            other.does.clear();
            return self.start(&mut other, &rest[n..]);
        }
        match name {
            "cd" | "chdir" | "pushd" => {
                let own = |x: &&String| matches!(&***x, "-P" | "-L" | "-q" | "--");
                let to: Vec<&String> = rest.iter().filter(|x| !own(x)).collect();
                let to = match to[..] {
                    [] if name != "pushd" => Some("~".to_string()),
                    [one] if one == "-" => at.was.clone(),
                    [one] if !one.starts_with(['-', '+']) => way(at.here.as_deref(), one),
                    _ => None,
                };
                if name == "pushd" {
                    at.left.push(at.here.clone());
                }
                at.goes(to);
            }
            "popd" => {
                let to = at.left.pop().flatten();
                at.goes(to);
            }
            "eval" => {
                let line = rest.join(" ");
                self.script(at, &line);
            }
            "export" | "declare" | "typeset" | "local" | "readonly" => {
                let sets = rest.iter().filter_map(|x| x.split_once('='));
                at.vars
                    .extend(sets.map(|(n, v)| (n.to_string(), v.to_string())));
            }
            "bash" | "sh" | "zsh" | "dash" | "ksh" => {
                if let Some((line, args)) = handed(rest) {
                    let mut own = at.clone();
                    own.does.clear();
                    // (the first behind the line is the name it goes by)
                    own.args = args.get(1..).unwrap_or_default().to_vec();
                    self.script(&mut own, line);
                }
            }
            "git" => self.git(at, rest),
            "apply_patch" | "applypatch" => {
                let (here, had) = (at.here.as_deref(), self.out.len());
                for x in rest {
                    patched(x, here, false, self.out);
                }
                if self.out.len() == had {
                    patched(&std::mem::take(&mut self.text), here, self.cut, self.out);
                }
            }
            _ => {}
        }
    }

    fn git(&mut self, at: &At, rest: &[String]) {
        let (mut here, mut i) = (at.here.clone(), 0);
        while let Some(x) = rest.get(i) {
            let next = rest.get(i + 1);
            i += 1;
            match &**x {
                "-C" => {
                    here = next.and_then(|to| way(here.as_deref(), to));
                    i += 1;
                }
                "-c" | "--config-env" | "--namespace" | "--super-prefix" | "--attr-source" => {
                    i += 1
                }
                // (the repository's own folder lies in it, and is told as it)
                "--git-dir" | "--work-tree" => {
                    here = next.and_then(|to| way(at.here.as_deref(), to));
                    i += 1;
                }
                x if x.starts_with('-') => {
                    if let Some(("--git-dir" | "--work-tree", to)) = x.split_once('=') {
                        here = way(at.here.as_deref(), to);
                    }
                }
                verb => {
                    if puts(verb, &rest[i..]) {
                        self.out.extend(here);
                    }
                    return;
                }
            }
        }
    }
}

/// Where the shell AT stands, as a word of its line.
fn stands(at: &At) -> String {
    match at.here.as_deref() {
        Some("") => ".".to_string(),
        Some(h) => h.to_string(),
        None => UNKNOWN.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn whole_of(by: &str, given: &str) -> Vec<String> {
        made(by, given, false)
    }

    /// Each line of a table: what a shell is given, and the folders it puts work into.
    fn told(by: &str, rows: &[(&str, &[&str])]) {
        for (given, want) in rows {
            assert_eq!(whole_of(by, given), *want, "{by}: {given}");
        }
    }

    #[test]
    fn a_file_tool_s_file_and_a_command_s_repository() {
        told("Write", &[("/w/app/a (1).md", &["/w/app/a (1).md"])]);
        told("Edit", &[("src/a b.rs", &["src/a b.rs"]), ("", &[])]);
        told("Read", &[("/w/app/a.md", &[])]);
        told(
            "Bash",
            &[
                ("git commit -m x", &["."]),
                ("cd /w/app && git add . && git commit -qm 'x'", &["/w/app"]),
                ("cd /w/app; git push", &["/w/app"]),
                ("cd app\ngit push", &["app"]),
                ("cd ../app/web/.. && git push", &["../app"]),
                ("cd ~/w/app && git push", &["~/w/app"]),
                ("cd \"$HOME/w/app\" && git push", &["~/w/app"]),
                ("cd /w/my\\ app && git push", &["/w/my app"]),
                ("git -C /w/app push origin main", &["/w/app"]),
                ("git -C \"/w/my app\" push", &["/w/my app"]),
                ("git -C '/w/app' -c a.b=c push", &["/w/app"]),
                ("git -C /w -C app commit -m x", &["/w/app"]),
                ("git --git-dir=/w/app/.git push", &["/w/app/.git"]),
                ("git --work-tree /w/app commit -am x", &["/w/app"]),
                (
                    "git --no-pager -c user.name=\"Release Bot\" -C /w/app commit -m x",
                    &["/w/app"],
                ),
                ("/usr/bin/git -C /w/app push", &["/w/app"]),
                (
                    "git -C /w/app push && git -C /w/lib push && git -C /w/app push",
                    &["/w/app", "/w/lib"],
                ),
                (
                    "git -C /w/app rebase main; git -C /w/lib merge --ff-only x",
                    &["/w/app", "/w/lib"],
                ),
                (
                    "git -C /w/app cherry-pick a; git -C /w/lib revert b; git -C /w/c am <x",
                    &["/w/app", "/w/lib", "/w/c"],
                ),
                ("git -C /w/app apply x.diff", &["/w/app"]),
            ],
        );
    }

    #[test]
    fn what_only_looks_or_is_only_spoken_of_is_none() {
        told(
            "Bash",
            &[
                ("git -C /w/app status; git -C /w/app log -3 --oneline", &[]),
                ("git -C /w/app push --dry-run", &[]),
                ("git -C /w/app push -n origin", &[]),
                ("git -C /w/app push -o no.ci", &["/w/app"]),
                ("git -C /w/app commit --dry-run -m x", &[]),
                ("git -C /w/app commit -n -m x", &["/w/app"]),
                ("git -C /w/app commit -m '--dry-run is gone'", &["/w/app"]),
                ("git -C /w/app apply --check x.diff", &[]),
                ("git -C /w/app apply --stat --apply x.diff", &["/w/app"]),
                ("git -C /w/app merge --abort", &[]),
                ("git -C /w/app commit --help", &[]),
                ("git -C /w/app stash push", &[]),
                ("git -C /w/app log -- commit", &[]),
                // (words handed to somebody)
                (
                    "amail send app 'then do\ngit -C /w/app push --tags\nand say so'",
                    &[],
                ),
                ("amail send app \"cd /w/app && git push\"", &[]),
                ("echo git -C /w/app push", &[]),
                (
                    "cat > note.md <<'E'\ngit -C /w/app push\ncd /w/app\nE\nls",
                    &[],
                ),
                ("# git -C /w/app push\nls", &[]),
                ("rg 'git push' /w/app", &[]),
                ("git log --grep 'git -C /w/app push'", &[]),
                // (on another machine)
                ("ssh box 'cd /w/app && git push'", &[]),
                // (a folder that is not known)
                ("cd $dir && git push", &[]),
                ("git -C \"$dir\" push", &[]),
                ("cd \"$(mktemp -d)\" && git commit -m x", &[]),
                ("git -C $dir/app push", &[]),
                // (a patch that is only spoken of, or lies in a file's text)
                ("rg '*** Update File: /w/app/a' .", &[]),
                ("cat > x.diff <<'E'\n*** Update File: /w/app/a\nE", &[]),
            ],
        );
    }

    #[test]
    fn a_folder_holds_until_the_shell_ends_that_was_sent_there() {
        told(
            "Bash",
            &[
                ("(cd /w/app && make); git push", &["."]),
                (
                    "(cd /w/app && git push); git -C lib push",
                    &["/w/app", "lib"],
                ),
                ("sh -c 'cd /w/app && make'; git push", &["."]),
                (
                    "bash -lc 'cd /w/app && git push'; git push",
                    &["/w/app", "."],
                ),
                ("cd /w/app & git push", &["."]),
                ("cd /w/app | cat; git push", &["."]),
                (
                    "x=$(cd /w/app && git push); git commit -m y",
                    &["/w/app", "."],
                ),
                ("{ cd /w/app; make; }; git push", &["/w/app"]),
                ("cd /w/app && make && cd - && git push", &["."]),
                ("pushd /w/app; make; popd; git push", &["."]),
                ("pushd /w/app >/dev/null; git push; popd", &["/w/app"]),
                ("cd /w/app || exit 1; git push", &["/w/app"]),
                ("cd /w/app 2>/dev/null || cd /w/lib; git push", &["/w/app"]),
                ("cd \"$x\" || cd /w/lib; git push", &["/w/lib"]),
                ("cd; git push", &["~"]),
                ("cd /w/app; cd $x; git push", &[]),
                ("cd /w/app; cd $x; git -C /w/lib push", &["/w/lib"]),
                ("eval 'cd /w/app'; git push", &["/w/app"]),
                (
                    "cd \"$(git rev-parse --show-toplevel)\" && git push",
                    &["."],
                ),
                (
                    "cd $(git -C /w/app/web rev-parse --show-toplevel) && git push",
                    &["/w/app/web"],
                ),
                ("git -C \"$(pwd)\" push", &["."]),
                ("cd /w/app; git -C $PWD push", &["/w/app"]),
            ],
        );
    }

    #[test]
    fn a_shell_s_own_ways_to_say_it() {
        told(
            "Bash",
            &[
                ("D=/w/app; cd $D && git push", &["/w/app"]),
                ("D=/w/app\ngit -C \"$D/web\" push", &["/w/app/web"]),
                ("export D=/w/app; git -C ${D} push", &["/w/app"]),
                ("git -C ${D:-/w/app} push", &["/w/app"]),
                ("D=/w/app git -C $D push", &[]),
                ("G='git -C /w/app'; $G push", &["/w/app"]),
                (
                    "for r in app lib; do git -C /w/$r push; done",
                    &["/w/app", "/w/lib"],
                ),
                (
                    "for r in app lib; do (cd /w/$r && git commit -m x); done; git push",
                    &["/w/app", "/w/lib", "."],
                ),
                // (of what is not known to its end, the folder that is)
                ("for r in /w/*; do git -C $r push; done", &["/w"]),
                ("git -C /w/app/$x push", &["/w/app"]),
                (
                    "if git -C /w/app diff --quiet; then echo; else git -C /w/app commit -m x; fi",
                    &["/w/app"],
                ),
                ("if a; then cd /w/app; fi; git push", &["/w/app"]),
                (
                    "test -d x && git -C /w/app push || git -C /w/lib push",
                    &["/w/app", "/w/lib"],
                ),
                (
                    "while read r; do git -C /w/app push; done < list",
                    &["/w/app"],
                ),
                (
                    "case $x in a) git -C /w/app push;; *) git -C /w/lib push;; esac",
                    &["/w/app", "/w/lib"],
                ),
                (
                    "up() { git -C \"$1\" push; }; up /w/app; up /w/lib",
                    &["/w/app", "/w/lib"],
                ),
                ("g() { git -C /w/app \"$@\"; }; g push origin", &["/w/app"]),
                ("up() { git -C /w/app push; }; ls", &[]),
                ("time git -C /w/app push", &["/w/app"]),
                (
                    "timeout 60 env X=1 git -C /w/app push 2>&1 | tail -3",
                    &["/w/app"],
                ),
                (
                    "GIT_EDITOR=true git -C /w/app rebase --continue",
                    &["/w/app"],
                ),
                ("sudo -u me git -C /w/app push", &["/w/app"]),
                ("bash -c 'git -C \"$1\" push' x /w/app", &["/w/app"]),
                ("! git -C /w/app push", &["/w/app"]),
                ("(((", &[]),
            ],
        );
        // (nothing makes it long)
        let many = "for a in 1 2 3 4 5 6 7 8 9; do ".repeat(9) + "git push; " + &"done; ".repeat(9);
        assert_eq!(whole_of("Bash", &many), ["."]);
        let deep = "$(".repeat(4000) + "git push" + &")".repeat(4000);
        whole_of("Bash", &deep);
        let own = "f() { f; f; }; f; git -C /w/app push";
        assert_eq!(whole_of("Bash", own), ["/w/app"]);
    }

    #[test]
    fn codex_s_commands_are_read_out_of_what_they_are_given_in() {
        told(
            "exec_command",
            &[
                (r#"{"cmd":"git push","workdir":"/w/app"}"#, &["/w/app"]),
                (
                    r#"{"cmd":"git commit -m \"a b\" && git push","workdir":"/w/app"}"#,
                    &["/w/app"],
                ),
                (r#"{"cmd":"cd \"/w/app\" && git push"}"#, &["/w/app"]),
                (
                    r#"{"cmd":"make\ngit push","workdir":"/w/app"}"#,
                    &["/w/app"],
                ),
                (r#"{"cmd":"git push","workdir":"../lib"}"#, &["../lib"]),
                (r#"{"cmd":"git push"}"#, &["."]),
                (
                    r#"{"cmd":"git -C ../lib push","workdir":"/w/app"}"#,
                    &["/w/lib"],
                ),
                (r#"{"cmd":"echo 'git push'","workdir":"/w/app"}"#, &[]),
                (r#"{"cmd":"ls","justification":"git push"}"#, &[]),
            ],
        );
        told(
            "shell",
            &[
                (
                    r#"{"command":["bash","-lc","cd /w/app && git push"]}"#,
                    &["/w/app"],
                ),
                (
                    r#"{"command":["git","push"],"workdir":"/w/app"}"#,
                    &["/w/app"],
                ),
                (r#"{"command":["echo","git push"],"workdir":"/w/app"}"#, &[]),
                (
                    r#"{"command":["bash","-lc","apply_patch <<'E'\n*** Begin Patch\n*** Update File: ../lib/a\n@@\n-*** Update File: c\n+*** Update File: b\n*** End Patch\nE"],"workdir":"/w/app"}"#,
                    &["/w/lib/a"],
                ),
                (
                    r#"{"command":["apply_patch","*** Begin Patch\n*** Add File: a.txt\n+*** Update File: b\n*** End Patch"],"workdir":"/w/app"}"#,
                    &["/w/app/a.txt"],
                ),
            ],
        );
        told(
            "exec",
            &[
                (
                    "text(await tools.exec_command({cmd:\"git commit -m \\\"x\\\"\",workdir:\"/w/app\"}))",
                    &["/w/app"],
                ),
                (
                    "const r = await tools.exec_command({cmd:`ls`,workdir:\"/w/app\"});\nif (!r.exit_code) { await tools.exec_command({cmd:'git push',workdir:'/w/lib'}) }",
                    &["/w/lib"],
                ),
                (
                    "for (const x of l) { await tools.exec_command({cmd:`git -C /w/app cherry-pick ${x}`}) }",
                    &["/w/app"],
                ),
                (
                    "await tools.apply_patch(`*** Begin Patch\n*** Update File: ../lib/a.txt\n@@\n-x\n+*** Update File: b\n*** Move to: /w/lib/c.txt\n*** End Patch`)",
                    &["../lib/a.txt", "/w/lib/c.txt"],
                ),
                (
                    "await tools.apply_patch(\"*** Begin Patch\\n*** Delete File: a.txt\\n*** End Patch\")",
                    &["a.txt"],
                ),
                ("text('git -C /w/app push')", &[]),
                (
                    "await tools.exec_command({cmd:\"rg '*** Update File: a' /w/app\"})",
                    &[],
                ),
                (
                    "await tools.exec_command({cmd:\"rg '\\n*** Update File: a' /w/app\"})",
                    &[],
                ),
                (
                    "await tools.exec_command({cmd:'git push',workdir:dir})",
                    &[],
                ),
                (
                    "await tools.apply_patch(`*** Begin Patch\n*** Update File: /w/app/${file}\n${hunks}\n*** End Patch`)",
                    &["/w/app"],
                ),
                (
                    "await tools.apply_patch('*** Begin Patch\\n*** Add File: '+path+'\\n+x')",
                    &[],
                ),
                (r#"{"cmd":"git push","workdir":"/w/app"}"#, &["/w/app"]),
            ],
        );
        told(
            "apply_patch",
            &[(
                "*** Begin Patch\n*** Add File: docs/a b.md\n+x\n*** Update File: /w/lib/c\n@@\n x\n*** End Patch",
                &["docs/a b.md", "/w/lib/c"],
            )],
        );
    }

    #[test]
    fn of_a_step_the_record_cut_off_what_stands_in_it() {
        let step = |by: &str, given: &str, most: usize| {
            let given: String = given.chars().take(most).collect();
            made_in(&format!("{by}({given})"))
        };
        assert_eq!(made_in("Write(/w/app/a (1).md)"), ["/w/app/a (1).md"]);
        assert_eq!(made_in("Bash(cd /w/app && (git push))"), ["/w/app"]);
        assert_eq!(made_in("Skill(git)"), [""; 0]);
        assert_eq!(made_in("a note"), [""; 0]);
        // (within the message; within the name of a file, of which the folder is left; before the command)
        let long = format!("git -C /w/app commit -m \"{}\"", "a word ".repeat(40));
        assert_eq!(step("Bash", &long, 120), ["/w/app"]);
        let long = format!("/w/app/{}/name.md", "deep/".repeat(30));
        let cut = step("Write", &long, 120);
        assert!(
            long.starts_with(&cut[0]) && cut[0].ends_with("/deep"),
            "{cut:?}"
        );
        let long = format!("cd /w/app && echo {} && git push", "a".repeat(200));
        assert_eq!(step("Bash", &long, 120), [""; 0]);
        let long = format!(
            "await tools.apply_patch(`*** Begin Patch\n*** Update File: /w/app/a.rs\n{}",
            "+x\n".repeat(90)
        );
        assert_eq!(step("exec", &long, 160), ["/w/app/a.rs"]);
        let long = format!(
            "{{\"cmd\":\"git -C /w/app commit -m \\\"{}\\\"\"}}",
            "a word ".repeat(40)
        );
        assert_eq!(step("exec_command", &long, 160), ["/w/app"]);
    }

    /// What `of_line` says of LINE, a list for each of its tool calls.
    fn of(line: serde_json::Value) -> Vec<Vec<String>> {
        of_line(line.as_object().unwrap())
    }

    #[test]
    fn the_steps_of_one_line_each_with_what_it_changed() {
        let step = |name: &str, input: serde_json::Value| json!({"type": "tool_use", "name": name, "input": input});
        // (Claude Code says beside each line where its shell stands: a path from there is told whole)
        let line = |cwd: &str, parts: Vec<serde_json::Value>| json!({"type": "assistant", "cwd": cwd, "message": {"role": "assistant", "content": parts}});
        assert_eq!(
            of(line(
                "/w/pad",
                vec![
                    json!({"type": "text", "text": "git -C /w/app push"}),
                    step("Bash", json!({"command": "git push", "description": "up"})),
                    step("Read", json!({"file_path": "/w/app/a.md"})),
                    step(
                        "Edit",
                        json!({"file_path": "/w/app/a.md", "new_string": "git push"})
                    ),
                    step("NotebookEdit", json!({"notebook_path": "/w/app/b.ipynb"})),
                    step(
                        "Bash",
                        json!({"command": "cd ../app && git push && cd ~/x && git push"})
                    ),
                ]
            )),
            [
                vec!["/w/pad"],
                vec![],
                vec!["/w/app/a.md"],
                vec!["/w/app/b.ipynb"],
                vec!["/w/app", "~/x"],
            ]
        );
        // (with no such folder beside it, from where the step was begun)
        let bare =
            json!({"role": "assistant", "content": [step("Bash", json!({"command": "git push"}))]});
        assert_eq!(of(bare), [["."]]);
        let codex = |p: serde_json::Value| json!({"type": "response_item", "payload": p});
        let given = json!({"cmd": "git commit -m \"a\\nb\"", "workdir": "../app"}).to_string();
        assert_eq!(
            of(codex(
                json!({"type": "function_call", "name": "exec_command", "arguments": given})
            )),
            [["../app"]]
        );
        let patch = "*** Begin Patch\n*** Update File: ../lib/a.txt\n@@\n-a\n+b\n*** End Patch";
        assert_eq!(
            of(codex(
                json!({"type": "custom_tool_call", "name": "apply_patch", "input": patch})
            )),
            [["../lib/a.txt"]]
        );
        // (what is no call has no steps)
        for p in ["function_call_output", "custom_tool_call_output", "message"] {
            assert!(of(codex(json!({"type": p, "output": "git push"}))).is_empty());
        }
        let said = json!({"type": "user", "cwd": "/w/app", "message": {"role": "user", "content": "git push"}});
        assert!(of(said).is_empty());
        assert!(of(json!({"type": "summary"})).is_empty());
    }
}
