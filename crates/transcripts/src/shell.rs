//! What a command line runs, and which instructions it reads, as far as its words say it: the paths of the programs it
//! starts, with the variables it sets itself, its `cd`, and `~` put in. The line is read (`read`) and gone through as a
//! shell would go through it; nothing of it is run.
//!
//! Told is what the line does wherever nothing in it fails. What stands after `||`, behind a question (`test … &&`,
//! `if`, `case`), or after a place where the line may have been left is not told, and nor is what cannot be known from
//! the line alone: a variable set elsewhere, what another command prints, a switch that is not known here. The disk is
//! asked where the words do not say it: what a `..` after a link leads to, and whether a file that is written to opens.
//!
//! And told is what the line's end says of them. A line ends as its last command ends: that a program failed may not
//! show (`a; b`, `a | b`), and one that ended badly may have done so by another's fault (`a && b`).

pub(crate) mod read;

use std::cell::Cell;
use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::rc::Rc;

use read::{Chain, Fault, Join, List, Or, Part, Pipe, Sign, Step, What, Word, named};
use sturnus_base::paths;

/// Stands in a word for what is not known.
pub const UNKNOWN: char = '\0';
/// Characters of a line that are read; commands of it that are gone through (those of a loop each time); commands
/// within commands, and calls within calls; variables that are kept.
const MOST: usize = 200_000;
const STEPS: usize = 4000;
const CALLS: usize = 12;
const VARS: usize = 300;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Did {
    /// the program at this path was started
    Ran(String),
    /// the file at this path was shown (only instructions, `SKILL.md`)
    Read(String),
}

/// What a line does.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Line {
    pub did: Vec<Did>,
    /// where it ended badly: one of these did (by its place in `did`; None: something else)
    blame: Vec<Option<usize>>,
    /// where it ended well: these did too
    proof: Vec<usize>,
}

impl Line {
    /// Whether it was one of those IS says yes to that failed, if the line ended badly.
    pub fn blames(&self, is: impl Fn(&Did) -> bool) -> bool {
        !self.blame.is_empty()
            && self
                .blame
                .iter()
                .all(|b| b.and_then(|i| self.did.get(i)).is_some_and(&is))
    }

    /// Whether every one of those IS says yes to did well, if the line ended well.
    pub fn clears(&self, is: impl Fn(&Did) -> bool) -> bool {
        let mut those = (0..self.did.len()).filter(|i| is(&self.did[*i])).peekable();
        those.peek().is_some() && those.all(|i| self.proof.contains(&i))
    }
}

/// What LINE does, started in the folder HERE where that is known, by someone whose home is HOME. CUT: the line is
/// only the beginning of what was run; a program it names for later (`T=…/tool.py`) is then taken to be run.
pub fn did(line: &str, home: &str, here: Option<&str>, cut: bool) -> Line {
    let mut s = Shell::of(home, cut);
    let mut at = State::at(here);
    // (it is given no other words)
    at.args = Some(Rc::new(vec![UNKNOWN.to_string()]));
    let end = s.script(&mut at, line);
    s.line(at, end)
}

/// The same of WORDS, started without a shell.
pub fn started(words: &[String], home: &str, here: Option<&str>, cut: bool) -> Line {
    let mut s = Shell::of(home, cut);
    let mut at = State::at(here);
    let end = s.start(&mut at, words, None);
    s.line(at, Some(end))
}

/// What it says that a part of a line ended as it did.
#[derive(Clone, Debug, Default)]
struct End {
    /// badly: one of these did (None: what is no program that is told)
    blame: Vec<Option<usize>>,
    /// well: all of these did
    proof: Vec<usize>,
    /// it ends in one way only: well, or badly
    always: Option<bool>,
    /// badly is an answer and no failure (`test`, `grep`)
    asks: bool,
}

impl End {
    fn well() -> End {
        End {
            always: Some(true),
            ..End::default()
        }
    }

    fn badly() -> End {
        End {
            always: Some(false),
            ..End::some()
        }
    }

    /// Of what is not known here.
    fn some() -> End {
        End {
            blame: vec![None],
            ..End::default()
        }
    }

    fn answer() -> End {
        End {
            asks: true,
            ..End::some()
        }
    }

    /// The same where it may end badly by another's fault, too.
    fn or_another(mut self) -> End {
        self.blame.push(None);
        self.always = self.always.filter(|well| !well);
        self
    }

    /// How what may end as this does ends, or in another way.
    fn perhaps(&self) -> End {
        End {
            asks: self.asks || self.always == Some(false),
            ..End::some()
        }
    }

    /// How both end, where well is that both do.
    fn and(mut self, next: End) -> End {
        self.blame.extend(next.blame);
        self.proof.extend(next.proof);
        End {
            always: match (self.always, next.always) {
                (Some(true), a) => a,
                (Some(false), _) | (_, Some(false)) => Some(false),
                _ => None,
            },
            asks: self.asks || next.asks,
            blame: self.blame,
            proof: self.proof,
        }
    }
}

/// What a line has left before its end: nothing, this round of a loop, the loop, the function, the shell.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
enum Left {
    #[default]
    Nothing,
    Round,
    Loop,
    Function,
    Shell,
}

#[derive(Clone, Debug)]
struct Var {
    value: String,
    /// whether anything asked for it since
    used: Rc<Cell<bool>>,
    /// the programs that are started have it too
    out: bool,
}

/// A command the line gives a name to, and whether it was called.
type Named = (Rc<Step>, Rc<Cell<bool>>);

/// What a name stands for that was perhaps given another meaning.
fn any() -> Named {
    let (what, aside) = (What::Unknown, Vec::new());
    (Rc::new(Step { what, aside }), Rc::new(Cell::new(true)))
}

/// A shell, at a point of the line.
#[derive(Clone, Default)]
struct State {
    vars: HashMap<String, Var>,
    does: HashMap<String, Named>,
    /// what `$0`, `$1` … are (there is a first, always)
    args: Option<Rc<Vec<String>>>,
    here: Option<String>,
    /// `set -e`, and the questions within which that does not hold; `set -o pipefail`; `set -u`; `set -C`
    strict: bool,
    asked: usize,
    whole: bool,
    bare: bool,
    keeps: bool,
    /// it is a shell of its own within a question: bash lets `set -e` hold there, zsh does not; and whether `set -e`
    /// was come to is not known
    within: bool,
    wavers: bool,
    /// something of this holds only where nothing before failed (`a && x=1; …`): the folder, or the rest
    loose_here: bool,
    loose: bool,
    /// it is not known whether this is come to
    maybe: bool,
    /// what was left, and what may have been
    left: Left,
    doubt: Left,
    /// who may have ended the shell before its last command, badly; whether it may have ended well then; and who did
    /// well, wherever the shell did
    early: Vec<Option<usize>>,
    early_well: bool,
    sound: Vec<usize>,
    /// what the function's own variables were before it; and whether it set a trap
    own: Vec<(String, Option<Var>)>,
    traps: bool,
}

impl State {
    fn at(here: Option<&str>) -> State {
        State {
            here: here.map(str::to_string),
            ..State::default()
        }
    }

    fn sure(&self) -> bool {
        !self.maybe && self.doubt == Left::Nothing
    }

    /// A shell of its own, from here.
    fn apart(&self) -> State {
        State {
            early: Vec::new(),
            early_well: false,
            sound: Vec::new(),
            within: self.within || self.asked > 0,
            ..self.clone()
        }
    }

    /// From here on it may have ended before its last command, badly, and by none of the programs' fault.
    fn falls(&mut self) {
        if !self.early.contains(&None) {
            self.early.push(None);
        }
    }

    /// The same, in any way.
    fn unsure(&mut self) {
        self.falls();
        self.early_well = true;
    }

    /// After a file, or a text that is not known, that this shell itself went through: what is set, what the names stand
    /// for, where it is and whether it goes on is not known. BY: who did that, if it did not go on.
    fn strange(&mut self, by: &[Option<usize>]) {
        let names: Vec<String> = self.vars.keys().cloned().collect();
        // (that it gives the person another home is not reckoned with)
        for n in names.iter().filter(|n| *n != "HOME") {
            self.forget(n);
        }
        self.does.values_mut().for_each(|d| *d = any());
        (self.here, self.args) = (None, None);
        self.early.extend(by);
        self.early_well = true;
    }

    /// After what may not have been come to, as what it reads from or writes to may not have opened. BEFORE: as it was
    /// before that; END: how it ends where it was.
    fn shut(&mut self, before: &State, end: End) -> End {
        self.after(before);
        if self.left != Left::Nothing {
            // (it goes on, then, and how it ends is said by what is not told)
            self.unsure();
            return End::some();
        }
        end.or_another()
    }

    /// After what was come to only where all before it did well; BEFORE: as it was before that.
    fn after(&mut self, before: &State) {
        self.loose_here |= self.here != before.here;
        let vars = |s: &State| -> Vec<(String, String, bool)> {
            let all = s.vars.iter();
            let mut all: Vec<_> = all
                .map(|(n, v)| (n.clone(), v.value.clone(), v.out))
                .collect();
            all.sort();
            all
        };
        let does = |s: &State| -> Vec<(String, *const Step)> {
            let all = s.does.iter();
            let mut all: Vec<_> = all.map(|(n, (b, _))| (n.clone(), Rc::as_ptr(b))).collect();
            all.sort();
            all
        };
        let args = |s: &State| s.args.as_ref().map(Rc::as_ptr);
        self.loose |=
            vars(self) != vars(before) || does(self) != does(before) || args(self) != args(before);
        self.either(before);
    }

    /// Whether `set -e` and its like hold here as they do in OTHER is not known where they differ.
    fn either(&mut self, other: &State) {
        self.wavers |= self.strict != other.strict || other.wavers;
        self.strict |= other.strict;
        self.bare |= other.bare;
        self.keeps |= other.keeps;
        self.traps |= other.traps;
        if self.whole != other.whole {
            self.whole = false;
            self.unsure();
        }
    }

    /// How the shell ends, when its last command ended so.
    fn close(self, mut end: End) -> End {
        // (it may have been left by a question's answer)
        end.asks |= self.doubt == Left::Shell;
        if self.early.is_empty() && !self.early_well && self.sound.is_empty() {
            return end;
        }
        let before = End {
            blame: self.early,
            proof: self.sound,
            ..End::default()
        };
        let mut all = before.and(end);
        if self.early_well {
            all.proof.clear();
        }
        // (it may have ended before a last command that surely fails: that one's end is no surprise)
        all.asks |= all.always == Some(false);
        all.always = None;
        all
    }

    fn var(&self, name: &str, home: &str) -> Option<String> {
        if let Some(v) = self.vars.get(name) {
            v.used.set(true);
            return Some(v.value.clone());
        }
        match name {
            "HOME" => Some(home.to_string()),
            "PWD" => self.here.clone(),
            _ => {
                let given = self.given(name.parse().ok()?)?;
                Some(given.cloned().unwrap_or_default())
            }
        }
    }

    /// The K-th word it was given: None where that is not known, Some(None) where it was given no such.
    fn given(&self, k: usize) -> Option<Option<&String>> {
        let args = self.args.as_ref()?;
        // (one that is not known may be several, or none)
        let known = args.iter().take(k + 1).skip(1);
        known
            .into_iter()
            .all(|a| !a.contains(UNKNOWN))
            .then(|| args.get(k))
    }

    /// Whether NAME is surely not set.
    fn gone(&self, name: &str) -> bool {
        !self.vars.contains_key(name) && name.parse().is_ok_and(|k| self.given(k) == Some(None))
    }

    /// NAME is again what it WAS.
    fn back(&mut self, name: String, was: Option<Var>) {
        match was {
            Some(v) => self.vars.insert(name, v),
            None => self.vars.remove(&name),
        };
    }

    fn forget(&mut self, name: &str) {
        let out = self.vars.get(name).is_some_and(|v| v.out);
        self.vars.insert(
            name.to_string(),
            Var {
                value: UNKNOWN.to_string(),
                used: Rc::new(Cell::new(true)),
                out,
            },
        );
    }

    /// What is known when it is not known whether what led to OTHER was gone through.
    fn mix(&mut self, other: State) {
        if self.here != other.here {
            self.here = None;
        }
        let same = |a: Option<&Var>, b: Option<&Var>| {
            a.map(|v| (&v.value, v.out)) == b.map(|v| (&v.value, v.out))
        };
        let names: Vec<String> = self
            .vars
            .keys()
            .chain(other.vars.keys())
            .filter(|n| !same(self.vars.get(*n), other.vars.get(*n)))
            .cloned()
            .collect();
        for n in names {
            self.forget(&n);
        }
        let mut gone: Vec<String> = Vec::new();
        for (n, (body, _)) in self.does.iter().chain(&other.does) {
            let is =
                |d: &HashMap<String, Named>| d.get(n).is_some_and(|(b, _)| Rc::ptr_eq(b, body));
            if !is(&self.does) || !is(&other.does) {
                gone.push(n.clone());
            }
        }
        for n in gone {
            self.does.insert(n, any());
        }
        if self.args.as_ref().map(Rc::as_ptr) != other.args.as_ref().map(Rc::as_ptr) {
            self.args = None;
        }
        self.either(&other);
        self.loose_here |= other.loose_here;
        self.loose |= other.loose;
        if other.early.len() > self.early.len() {
            self.early.push(None);
        }
        self.early_well |= other.early_well;
        self.doubt = self.doubt.max(other.doubt);
    }

    /// The same where OTHER is this shell itself or one of its own: zsh goes through parts of a line itself that bash
    /// starts a shell for. Answers whether this one may have been left there.
    fn itself(&mut self, other: State) -> bool {
        let left = other.left.max(other.doubt);
        let may = left > self.doubt;
        if may {
            self.doubt = left;
            self.unsure();
        }
        // (what may have ended that one has ended this one, then)
        let early = [&self.early[..], &other.early].concat();
        self.mix(State { early, ..other });
        may
    }
}

struct Shell<'a> {
    home: &'a str,
    cut: bool,
    steps: usize,
    calls: usize,
    out: Vec<Did>,
    /// the paths variables were set to, and whether they were used
    named: Vec<(String, Rc<Cell<bool>>)>,
    /// how what stood within the last word ended
    within: Option<End>,
}

/// NAME=VALUE, when WORD is that.
fn set(word: &str) -> Option<(&str, &str)> {
    let (name, value) = word.split_once('=')?;
    let is = !name.is_empty() && name.chars().enumerate().all(|(k, c)| named(c, k == 0));
    is.then_some((name, value))
}

/// WORD from HERE on, as it is written; None where that is not known.
fn joined(here: Option<&str>, word: &str) -> Option<PathBuf> {
    if word.is_empty() || word.contains(UNKNOWN) {
        return None;
    }
    Some(if word.starts_with('/') {
        PathBuf::from(word)
    } else {
        Path::new(here?).join(word)
    })
}

/// The folder a `cd WORD` leads to from HERE: a `..` takes away the name before it, as the shells do it.
fn folder(here: Option<&str>, word: &str) -> Option<String> {
    let mut out = PathBuf::from("/");
    for part in joined(here, word)?.components() {
        match part {
            Component::Normal(n) => out.push(n),
            Component::ParentDir => {
                out.pop();
            }
            _ => {}
        }
    }
    Some(out.to_string_lossy().into_owned())
}

/// The file WORD names from HERE. A `..` leads to where the folder before it lies, which is not what the words say where
/// that is a link: the disk is asked, and nothing is known where it does not say.
fn file(here: Option<&str>, word: &str) -> Option<String> {
    let mut out = PathBuf::from("/");
    for part in joined(here, word)?.components() {
        match part {
            Component::Normal(n) => out.push(n),
            Component::ParentDir => {
                if !seen(out.to_str()?)?.is_dir() {
                    return None;
                }
                if out.is_symlink() {
                    out = out.canonicalize().ok()?;
                }
                out.pop();
            }
            _ => {}
        }
    }
    Some(out.to_string_lossy().into_owned())
}

/// What is at P. None where nothing is; where the person would be asked first; and on another disk, which may not answer.
fn seen(p: &str) -> Option<std::fs::Metadata> {
    let far = ["/Volumes/", "/Network/", "/net/"];
    if far.iter().any(|f| p.starts_with(f)) || paths::is_shut_real(p) {
        return None;
    }
    std::fs::metadata(p).ok()
}

/// Whether the file P surely opens, OUT: to be written to.
fn opens(p: &str, out: bool) -> bool {
    let may = |p: &str, how| {
        let p = std::ffi::CString::new(p);
        p.is_ok_and(|p| unsafe { libc::access(p.as_ptr(), how) } == 0)
    };
    if let Some(own) = p.strip_prefix("/dev/") {
        return matches!(own, "null" | "stdin" | "stdout" | "stderr");
    }
    if let Some(is) = seen(p) {
        return is.is_file() && may(p, if out { libc::W_OK } else { libc::R_OK });
    }
    let folder = p.rsplit_once('/').map_or("", |(f, _)| f);
    out && !Path::new(p).is_symlink()
        && seen(folder).is_some_and(|f| f.is_dir())
        && may(folder, libc::W_OK | libc::X_OK)
}

impl<'a> Shell<'a> {
    fn of(home: &'a str, cut: bool) -> Shell<'a> {
        Shell {
            home,
            cut,
            steps: STEPS,
            calls: 0,
            out: Vec::new(),
            named: Vec::new(),
            within: None,
        }
    }

    fn line(mut self, at: State, end: Option<End>) -> Line {
        let Some(end) = end else {
            return Line::default();
        };
        if self.cut {
            // (what it names, and has not come to in the part that is known, it comes to later)
            let mut later: Vec<(&String, &Named)> =
                at.does.iter().filter(|(_, (_, c))| !c.get()).collect();
            later.sort_by_key(|(n, _)| *n);
            for (name, (body, _)) in later {
                self.call(&mut at.clone(), body, std::slice::from_ref(name));
            }
            let named = std::mem::take(&mut self.named).into_iter();
            self.out.extend(
                named
                    .filter(|(_, used)| !used.get())
                    .map(|(p, _)| Did::Ran(p)),
            );
            return Line {
                did: self.out,
                ..Line::default()
            };
        }
        let mut end = at.close(end);
        match end.always {
            // (it does not end so by itself: something else came between)
            Some(true) => end.blame.clear(),
            Some(false) => end.proof.clear(),
            None => {}
        }
        Line {
            did: self.out,
            blame: end.blame,
            proof: end.proof,
        }
    }

    /// TEXT gone through as commands; None where it is no line of a shell's (which then runs nothing).
    fn script(&mut self, at: &mut State, text: &str) -> Option<End> {
        let mut c: Vec<char> = text.chars().take(MOST + 1).collect();
        if c.len() > MOST {
            c.truncate(MOST);
            self.cut = true;
        }
        let r = read::read(&c);
        (!r.odd && (!r.open || self.cut)).then(|| self.list(at, &r.list))
    }

    fn list(&mut self, at: &mut State, l: &List) -> End {
        let mut end = End::well();
        for one in l {
            if at.left != Left::Nothing {
                break;
            }
            end = self.chain(at, one);
            if !at.strict || at.left != Left::Nothing || end.always == Some(true) {
                continue;
            }
            // (it may end here, where that holds)
            if if at.asked > 0 { at.within } else { at.wavers } {
                at.unsure();
                if end.asks || end.always == Some(false) {
                    at.doubt = Left::Shell;
                }
            } else if at.asked == 0 {
                if end.asks {
                    at.doubt = Left::Shell;
                }
                at.early.extend(&end.blame);
                // (a failure in the middle of `a && b` does not end it)
                if one.rest.is_empty() {
                    at.sound.extend(&end.proof);
                    if end.always == Some(false) {
                        at.left = Left::Shell;
                    }
                } else if end.always == Some(false) {
                    at.doubt = Left::Shell;
                }
            }
        }
        end
    }

    fn chain(&mut self, at: &mut State, c: &Chain) -> End {
        if c.apart {
            // (the line does not wait for how it ends; of `a && b &` zsh goes through a itself)
            let mut other = at.apart();
            let mut first = None;
            self.joined(&mut other, c, &mut first);
            if !c.rest.is_empty() {
                at.itself(first.unwrap_or(other));
            }
            return End::well();
        }
        self.joined(at, c, &mut None)
    }

    /// FIRST: what it is before the last of them.
    fn joined(&mut self, at: &mut State, c: &Chain, first: &mut Option<State>) -> End {
        if c.rest.is_empty() {
            return self.pipe(at, &c.first);
        }
        // (that one of them fails is asked for, but for the last)
        let asked = at.asked;
        at.asked += 1;
        let mut end = self.pipe(at, &c.first);
        let mut before: Option<State> = None;
        for (k, (join, p)) in c.rest.iter().enumerate() {
            if at.left != Left::Nothing {
                break;
            }
            if k + 1 == c.rest.len() {
                at.asked = asked;
                if c.apart {
                    *first = Some(at.clone());
                }
            }
            end = match join {
                Join::And => {
                    if end.always.is_none() && before.is_none() {
                        before = Some(at.clone());
                    }
                    self.and(at, end, p)
                }
                Join::Or => self.or(at, end, p),
            };
        }
        at.asked = asked;
        if let Some(b) = before {
            at.after(&b);
        }
        end
    }

    fn and(&mut self, at: &mut State, end: End, p: &Pipe) -> End {
        if end.always == Some(false) {
            return end;
        }
        if end.asks {
            let (_, left) = self.maybe(at, |s, at| s.pipe(at, p));
            at.doubt = at.doubt.max(left);
            return End::answer();
        }
        let next = self.pipe(at, p);
        if at.left != Left::Nothing && end.always.is_none() {
            // (`a && exit`: where the first failed, the line goes on)
            at.doubt = at.doubt.max(at.left);
            at.left = Left::Nothing;
            at.unsure();
            return End::some();
        }
        end.and(next)
    }

    fn or(&mut self, at: &mut State, end: End, p: &Pipe) -> End {
        match end.always {
            Some(true) => return end,
            Some(false) => return self.pipe(at, p),
            None => {}
        }
        let (next, left) = self.maybe(at, |s, at| s.pipe(at, p));
        if left == Left::Nothing {
            return End {
                always: (next.always == Some(true)).then_some(true),
                // (`a || false`: well is that the first did)
                proof: if next.always == Some(false) {
                    end.proof
                } else {
                    Vec::new()
                },
                blame: end.blame,
                asks: end.asks || next.asks,
            };
        }
        // (`a || exit 1`: what follows is come to where the first did well, and that it did not is a failure, of a
        // question too)
        if left == Left::Shell && next.always == Some(false) {
            at.early.extend(end.blame);
            at.sound.extend(end.proof);
        } else {
            if end.asks {
                at.doubt = at.doubt.max(left);
            }
            at.unsure();
        }
        End::well()
    }

    /// F gone through where it is not known whether it is come to: how it ends, and what it leaves.
    fn maybe(
        &mut self,
        at: &mut State,
        f: impl FnOnce(&mut Self, &mut State) -> End,
    ) -> (End, Left) {
        let mut other = at.clone();
        other.maybe = true;
        let end = f(self, &mut other);
        let left = other.left;
        at.mix(other);
        (end, left)
    }

    fn pipe(&mut self, at: &mut State, p: &Pipe) -> End {
        at.asked += usize::from(p.not);
        let mut end = End::well();
        if let [one] = &p.steps[..] {
            end = self.step(at, one);
        } else {
            let (was, mut all) = (at.whole, End::well());
            let mut turned = false;
            for (k, one) in p.steps.iter().enumerate() {
                let mut other = at.apart();
                let mut of = self.step(&mut other, one);
                // (zsh goes through the last of them itself)
                if k + 1 == p.steps.len() {
                    turned = other.whole != was || other.early_well;
                    if at.itself(other.clone()) {
                        of = End::some();
                    }
                }
                end = other.close(of);
                all = all.and(end.clone());
            }
            // (`a | { b; set -o pipefail; }`: to zsh that holds of this very pipe; and it may have been come to)
            if turned {
                end = End {
                    asks: all.perhaps().asks,
                    always: all.always.filter(|a| end.always == Some(*a)),
                    blame: all.blame,
                    proof: end.proof,
                };
            } else if was {
                end = all;
            }
        }
        at.asked -= usize::from(p.not);
        // (`! exit 1` ends as the `exit` says)
        if p.not && at.left == Left::Nothing {
            return End {
                always: end.always.map(|a| !a),
                ..End::answer()
            };
        }
        end
    }

    fn step(&mut self, at: &mut State, s: &Step) -> End {
        if self.steps == 0 {
            return End::some();
        }
        self.steps -= 1;
        let (input, clear) = self.asides(at, s);
        let before = (!clear).then(|| at.clone());
        let end = match &s.what {
            What::Simple { sets, words } => self.simple(at, input.as_deref(), sets, words),
            What::Unknown => {
                at.doubt = Left::Shell;
                at.unsure();
                End::some()
            }
            What::Group(l) => self.list(at, l),
            What::Apart(l) => self.own(at, l),
            What::Named(name, body) => {
                at.does
                    .insert(name.clone(), (body.clone(), Rc::new(Cell::new(false))));
                End::well()
            }
            What::Test(words, sure) => {
                let (first, rest) = words.split_at(*sure);
                first.iter().for_each(|w| _ = self.text(at, w));
                self.maybe(at, |s, at| {
                    rest.iter().for_each(|w| _ = s.text(at, w));
                    End::well()
                });
                End::answer()
            }
            What::Sum(text) => {
                self.sum(at, text);
                End::answer()
            }
            What::If { arms, last } => self.when(at, arms, last.as_ref()),
            What::While { until, ask, body } => self.again(at, *until, ask, body),
            What::For { name, over, body } => self.each(at, name, over.as_deref(), body),
            What::Case { word, arms } => {
                self.text(at, word);
                let from = at.clone();
                let mut end = End::some();
                for l in arms {
                    let mut other = from.clone();
                    let (of, left) = self.maybe(&mut other, |s, at| s.list(at, l));
                    end.asks |= of.perhaps().asks;
                    at.mix(other);
                    at.doubt = at.doubt.max(left);
                }
                end
            }
        };
        match before {
            Some(b) => at.shut(&b, end),
            None => end,
        }
    }

    /// L gone through by a shell of its own.
    fn own(&mut self, at: &State, l: &List) -> End {
        let mut other = at.apart();
        let end = self.list(&mut other, l);
        other.close(end)
    }

    /// What is counted in TEXT is something else afterwards.
    fn sum(&mut self, at: &mut State, text: &str) {
        let names: Vec<String> = at.vars.keys().cloned().collect();
        for word in text.split(|c| !named(c, false)) {
            if names.iter().any(|n| n == word) {
                at.forget(word);
            }
        }
    }

    fn ask(&mut self, at: &mut State, l: &List) -> End {
        at.asked += 1;
        let end = self.list(at, l);
        at.asked -= 1;
        end
    }

    fn when(&mut self, at: &mut State, arms: &[(List, List)], last: Option<&List>) -> End {
        let Some(((ask, body), rest)) = arms.split_first() else {
            return last.map_or(End::well(), |l| self.list(at, l));
        };
        let asked = self.ask(at, ask);
        if at.left != Left::Nothing {
            return asked;
        }
        match asked.always {
            Some(true) => self.list(at, body),
            Some(false) => self.when(at, rest, last),
            None => {
                let mut other = at.clone();
                let (a, a_left) = self.maybe(at, |s, at| s.list(at, body));
                let (b, b_left) = self.maybe(&mut other, |s, at| s.when(at, rest, last));
                at.mix(other);
                at.doubt = at.doubt.max(a_left).max(b_left);
                match (a.always, b.always) {
                    (Some(true), Some(true)) => End::well(),
                    _ => End {
                        asks: a.perhaps().asks || b.perhaps().asks,
                        ..End::some()
                    },
                }
            }
        }
    }

    fn again(&mut self, at: &mut State, until: bool, ask: &List, body: &List) -> End {
        let before = at.doubt;
        let asked = self.ask(at, ask);
        if at.left != Left::Nothing {
            return asked;
        }
        let end = match asked.always.map(|a| a != until) {
            Some(false) => return End::well(),
            Some(true) => {
                let of = self.list(at, body);
                // (it goes round until it is left from within)
                if at.left < Left::Loop {
                    at.doubt = Left::Shell;
                }
                of
            }
            None => {
                let (of, left) = self.maybe(at, |s, at| s.list(at, body));
                at.doubt = at.doubt.max(left);
                of
            }
        };
        at.round(before, Left::Loop);
        end.perhaps()
    }

    fn each(&mut self, at: &mut State, name: &str, over: Option<&[Word]>, body: &List) -> End {
        let before = at.doubt;
        let (mut items, mut some, mut known) = (Vec::new(), false, true);
        for w in over.unwrap_or_default() {
            let t = self.text(at, w);
            if w.wild {
                at.falls();
            }
            // (names of files, or what a variable or a command gives: how many, and which, is not known)
            if w.glob || t.contains(UNKNOWN) {
                known = false;
                some |= w.glob || w.quoted || t.chars().any(|c| c != UNKNOWN);
                items.push(UNKNOWN.to_string());
            } else {
                some = true;
                items.push(t);
            }
        }
        let mut end = End::well();
        if some {
            for item in items {
                self.put(at, name, item, false);
                end = self.list(at, body);
                at.round(before, Left::Round);
                if at.left != Left::Nothing || self.steps == 0 {
                    break;
                }
            }
            if at.doubt != before || !known {
                end.proof.clear();
            }
            if at.doubt != before {
                end.blame.push(None);
            }
        } else if over.is_none_or(|o| !o.is_empty()) {
            let (of, left) = self.maybe(at, |s, at| {
                at.forget(name);
                s.list(at, body)
            });
            at.doubt = at.doubt.max(left);
            end = of.perhaps();
        }
        at.round(before, Left::Loop);
        end
    }

    /// WORDS call what the line itself gave the name, BODY.
    fn call(&mut self, at: &mut State, body: &Rc<Step>, words: &[String]) -> End {
        if self.calls == CALLS {
            return End::some();
        }
        self.calls += 1;
        let mut args = words.to_vec();
        args[0] = UNKNOWN.to_string();
        let (args, own) = (at.args.replace(Rc::new(args)), std::mem::take(&mut at.own));
        let (before, traps) = (at.doubt, std::mem::take(&mut at.traps));
        let mut end = self.step(at, body);
        self.calls -= 1;
        at.args = args;
        // (to zsh the trap is the function's own, and gone through as that ends: it may end the shell)
        if std::mem::replace(&mut at.traps, traps) {
            at.doubt = Left::Shell;
            at.unsure();
        }
        for (name, was) in std::mem::replace(&mut at.own, own).into_iter().rev() {
            at.back(name, was);
        }
        if at.doubt != before {
            end = End::some();
        }
        at.round(before, Left::Function);
        end
    }

    /// NAME is VALUE from here on. LATER: it may be what the line is to run.
    fn put(&mut self, at: &mut State, name: &str, value: String, later: bool) {
        if at.vars.len() >= VARS && !at.vars.contains_key(name) {
            self.steps = 0;
            return;
        }
        let used = Rc::new(Cell::new(false));
        if later
            && at.sure()
            && let Some(p) = file(at.here.as_deref(), &value)
        {
            self.named.push((p, used.clone()));
        }
        // (what is started has the person's home from elsewhere)
        let out = at.vars.get(name).map_or(name == "HOME", |v| v.out);
        at.vars.insert(name.to_string(), Var { value, used, out });
    }

    fn text(&mut self, at: &mut State, w: &Word) -> String {
        let mut out = String::new();
        if let Some(name) = &w.set {
            out += name;
            out.push('=');
        }
        self.parts(at, &w.parts, &mut out);
        out
    }

    fn parts(&mut self, at: &mut State, parts: &[Part], out: &mut String) {
        for p in parts {
            match p {
                Part::Text(t) => out.push_str(t),
                Part::Home => out.push_str(&at.var("HOME", self.home).unwrap_or_default()),
                Part::Unknown(fault) => {
                    if *fault == Fault::Ever || (at.bare && *fault == Fault::Unset) {
                        at.falls();
                    }
                    out.push(UNKNOWN);
                }
                Part::Run(l) => {
                    // (`set -e` goes on within it in zsh, in bash it does not)
                    let mut own = at.clone();
                    own.wavers |= own.strict;
                    let end = self.own(&own, l);
                    self.within = Some(end);
                    out.push(UNKNOWN);
                }
                Part::Var(name, or, quoted) => {
                    let mut value = String::new();
                    self.value(at, name, or.as_ref(), &mut value);
                    // (bash makes several words of it, zsh one)
                    if !quoted && value.contains(char::is_whitespace) {
                        out.push(UNKNOWN);
                    } else {
                        out.push_str(&value);
                    }
                }
            }
        }
    }

    /// What `$NAME` is, or what OR says of one that is not set.
    fn value(&mut self, at: &mut State, name: &str, or: Option<&Or>, out: &mut String) {
        let (value, gone) = (at.var(name, self.home), at.gone(name));
        let known = value.as_ref().is_some_and(|v| !v.contains(UNKNOWN));
        let none = gone || (known && or.is_some_and(|or| or.empty) && value.as_deref() == Some(""));
        match or {
            None => {
                if at.bare && (gone || value.is_none()) && !matches!(name, "@" | "*") {
                    at.falls();
                }
                out.push_str(&value.unwrap_or(UNKNOWN.to_string()));
            }
            Some(or) if none => match &or.parts {
                Some(parts) => {
                    self.parts(at, parts, out);
                    if or.set {
                        self.put(at, name, out.clone(), true);
                    }
                }
                None => {
                    at.falls();
                    out.push(UNKNOWN);
                }
            },
            Some(_) if known => out.push_str(&value.unwrap_or_default()),
            // (whether it is set elsewhere, or empty, is not known)
            Some(or) => {
                if or.parts.is_none() {
                    at.falls();
                }
                out.push(UNKNOWN);
            }
        }
    }

    /// The file S reads when it is told of none, where there is such; and whether all that it reads from and writes to by
    /// a sign of its own surely opens. Where one does not, S is not come to.
    fn asides(&mut self, at: &mut State, s: &Step) -> (Option<String>, bool) {
        let (mut input, mut clear) = (None, true);
        for a in &s.aside {
            let t = self.text(at, &a.word);
            if a.word.wild {
                at.falls();
            }
            let p = file(at.here.as_deref(), &t).filter(|_| !a.word.glob);
            let open = |out| p.as_deref().is_some_and(|p| opens(p, out));
            clear &= match a.sign {
                Sign::Text => true,
                Sign::In => open(false),
                // (those three are open wherever something is started; another may not be)
                Sign::Same if t == "-" || number(&t) => matches!(&*t, "-" | "0" | "1" | "2"),
                Sign::Same | Sign::Out => !at.keeps && open(true),
            };
            if a.input {
                input = (a.sign == Sign::In).then_some(t);
            }
        }
        (input, clear)
    }

    fn simple(
        &mut self,
        at: &mut State,
        input: Option<&str>,
        sets: &[Word],
        words: &[Word],
    ) -> End {
        let mut given = Vec::new();
        for w in words {
            let t = self.text(at, w);
            let names = w.glob && t != "[";
            if names && w.wild {
                at.falls();
            }
            // (which files it names is not known)
            given.push(if names { UNKNOWN.to_string() } else { t });
        }
        self.within = None;
        let (mut its, mut was) = (Vec::new(), Vec::new());
        for w in sets {
            let mut value = String::new();
            self.parts(at, &w.parts, &mut value);
            if w.list && w.wild {
                at.falls();
            }
            let name = w.set.clone().unwrap_or_default();
            if given.is_empty() {
                self.put(at, &name, value, true);
                continue;
            }
            // (what is set after it, and says its name: bash means what it was, zsh what it is now)
            was.push((name.clone(), at.vars.get(&name).cloned()));
            at.forget(&name);
            its.push((name, value));
        }
        let within = self.within.take();
        // (what is set for a command alone is so for a function and the shell's own, too, and handed on by them)
        for (name, value) in &its {
            self.put(at, name, value.clone(), false);
            at.vars.entry(name.clone()).and_modify(|v| v.out = true);
        }
        let end = match given.first() {
            // (`x=$(…)` ends as what stands within it)
            None => within.unwrap_or_else(End::well),
            Some(_) => self.start(at, &given, input),
        };
        for (name, was) in was.into_iter().rev() {
            at.back(name, was);
        }
        if !its.is_empty() && DECLARES.contains(&&*given[0]) {
            // (`D=a export E=$D`: the two do not agree here either)
            let names = given[1..].iter().filter_map(|x| set(x));
            names.for_each(|(n, _)| at.forget(n));
        }
        end
    }

    /// That DID was done to the path WORD says, where that is known.
    fn note(&mut self, at: &State, did: fn(String) -> Did, word: &str) -> End {
        let known = || file(at.here.as_deref(), word);
        let Some(p) = at.sure().then(known).flatten() else {
            return End::some();
        };
        self.out.push(did(p));
        let i = self.out.len() - 1;
        if at.loose || (at.loose_here && !word.starts_with('/')) {
            // (where something failed before it, it was another, or none)
            return End {
                blame: vec![Some(i), None],
                ..End::default()
            };
        }
        End {
            blame: vec![Some(i)],
            proof: vec![i],
            ..End::default()
        }
    }

    fn ran(&mut self, at: &State, word: &str) -> End {
        self.note(at, Did::Ran, word)
    }

    /// What it does that WORDS are started.
    fn start(&mut self, at: &mut State, words: &[String], input: Option<&str>) -> End {
        let Some((first, rest)) = words.split_first() else {
            return End::well();
        };
        if first.contains(UNKNOWN) || first.is_empty() {
            return End::some();
        }
        if let Some((body, called)) = at.does.get(first).cloned() {
            called.set(true);
            return self.call(at, &body, words);
        }
        let by = first.rsplit('/').next().unwrap_or(first);
        match by {
            ":" | "true" | "echo" | "printf" | "sleep" | "pwd" | "date" | "umask" | "alias"
            | "unalias" | "shopt" | "clear" => {
                if let [v, name, ..] = rest
                    && by == "printf"
                    && v == "-v"
                {
                    at.forget(name);
                }
                End::well()
            }
            "false" => End::badly(),
            "trap" => {
                // (what is done as the shell ends may make another end of it)
                if rest
                    .first()
                    .is_some_and(|x| !x.is_empty() && !x.starts_with('-'))
                {
                    at.unsure();
                    at.traps = true;
                }
                End::well()
            }
            "break" | "continue" => {
                at.left = match (by, rest.first().map(|n| &**n)) {
                    ("break", None | Some("1")) => Left::Loop,
                    (_, None | Some("1")) => Left::Round,
                    // (more loops than one: this one, and how many of those around it is not gone into)
                    _ => {
                        at.doubt = at.doubt.max(Left::Function);
                        Left::Loop
                    }
                };
                End::some()
            }
            "exit" | "logout" | "return" => {
                at.left = if by == "return" {
                    Left::Function
                } else {
                    Left::Shell
                };
                match rest.first().map(|c| c.parse::<i64>()) {
                    Some(Ok(0)) => End::well(),
                    Some(Ok(_)) => End::badly(),
                    _ => End::some(),
                }
            }
            "cd" | "chdir" | "pushd" | "popd" => self.go(at, by, rest),
            "set" | "setopt" | "unsetopt" => {
                options(at, by, rest);
                End::well()
            }
            _ if DECLARES.contains(&by) => {
                self.declare(at, by, rest);
                End::well()
            }
            "unset" => {
                // (bash means a function too where there is no such variable)
                for name in rest {
                    at.forget(name);
                    at.does.remove(name);
                }
                End::well()
            }
            "shift" => {
                let n = rest.first().map_or(Some(1), |n| n.parse::<usize>().ok());
                match n.and_then(|n| Some((n, at.given(n)?.is_some()))) {
                    Some((n, true)) => {
                        let mut args = at.args.as_deref().cloned().unwrap_or_default();
                        args.drain(1..=n);
                        at.args = Some(Rc::new(args));
                        End::well()
                    }
                    // (more than there are: none is taken away)
                    Some((_, false)) => End::badly(),
                    // (`while shift; do`: that there are no more is an answer)
                    None => {
                        at.args = None;
                        End::answer()
                    }
                }
            }
            "read" | "let" | "mapfile" | "readarray" | "getopts" => {
                self.sum(at, &rest.join(" "));
                rest.iter()
                    .filter(|n| !n.starts_with('-') && set(&format!("{n}=")).is_some())
                    .for_each(|n| at.forget(n));
                End::answer()
            }
            "eval" => {
                let text = rest.join(" ");
                let end = self.deeper(|s| s.script(at, &text));
                if text.contains(UNKNOWN) {
                    at.strange(&[None]);
                }
                end
            }
            "source" | "." => {
                let Some(file) = rest.first() else {
                    return End::some();
                };
                let end = self.ran(at, file);
                // (what this one does is known, wherever it lies)
                if file.rsplit('/').next() != Some("activate") {
                    at.strange(&end.blame);
                }
                end
            }
            "bash" | "sh" | "zsh" | "dash" | "ksh" => self.shell(at, rest),
            "command" if matches!(rest.first(), Some(x) if x == "-v" || x == "-V") => End::answer(),
            "command" | "builtin" => {
                let Some(n) = own_words(by, rest) else {
                    return End::some();
                };
                let does = std::mem::take(&mut at.does);
                let end = self.start(at, &rest[n..], input);
                at.does = does;
                end
            }
            "uv" => self.uv(at, rest, input).or_another(),
            "cat" | "sed" | "head" | "tail" | "nl" | "less" | "more" | "bat" | "awk" => {
                self.shows(at, by, rest, input)
            }
            "tr" => End::well(),
            "wc" | "sort" | "uniq" | "column" | "rev" | "fold" | "cut"
                if rest.iter().all(|x| x.starts_with('-') || number(x)) =>
            {
                End::well()
            }
            _ if answers(by, rest) => End::answer(),
            _ => {
                if let Some(n) = own_words(by, rest) {
                    let end = self.outside(at, &rest[n..], input, by, &rest[..n]);
                    if by == "exec" && n < rest.len() {
                        at.left = Left::Shell;
                    }
                    match by {
                        // (its time was over, or it was not let to begin)
                        "timeout" | "gtimeout" | "sudo" | "doas" => end.or_another(),
                        _ => end,
                    }
                } else if let Some(n) = program(by, rest) {
                    self.ran(at, &rest[n])
                } else if first.contains('/') && runs(by).is_none() && !WRAPS.contains(&by) {
                    self.ran(at, first)
                } else {
                    End::some()
                }
            }
        }
    }

    /// WORDS started by BY, another program, which knows nothing of what the shell alone has. TOLD: BY's own words, in
    /// which it may be given variables.
    fn outside(
        &mut self,
        at: &State,
        words: &[String],
        input: Option<&str>,
        by: &str,
        told: &[String],
    ) -> End {
        let mut other = at.apart();
        other.does.clear();
        let bare = |x: &String| x.starts_with('-') && x.contains('i');
        if matches!(by, "sudo" | "doas") || (by == "env" && told.iter().any(bare)) {
            // (which it hands on is not known; and there would be a home)
            other.vars.clear();
            self.put(&mut other, "HOME", UNKNOWN.to_string(), false);
        }
        for (name, value) in told.iter().filter_map(|x| set(x)) {
            self.put(&mut other, name, value.to_string(), false);
            let given = other.vars.entry(name.to_string());
            given.and_modify(|v| v.out = true);
        }
        self.deeper(|s| Some(s.start(&mut other, words, input)))
    }

    /// F, unless too much stands within one another already.
    fn deeper(&mut self, f: impl FnOnce(&mut Self) -> Option<End>) -> End {
        if self.calls == CALLS {
            return End::some();
        }
        self.calls += 1;
        let end = f(self);
        self.calls -= 1;
        end.unwrap_or_else(End::some)
    }

    fn go(&mut self, at: &mut State, by: &str, rest: &[String]) -> End {
        let to: Vec<&String> = rest
            .iter()
            .filter(|x| !matches!(&***x, "-P" | "-L" | "-q" | "--"))
            .collect();
        let to = match to[..] {
            [] if by == "cd" || by == "chdir" => at.var("HOME", self.home),
            [one] if by != "popd" && !one.starts_with(['-', '+']) => {
                folder(at.here.as_deref(), one)
            }
            _ => None,
        };
        // (one that is there is not what failed; `-P`: where that really is, and not by which name)
        let there = to
            .as_deref()
            .is_some_and(|p| seen(p).is_some_and(|m| m.is_dir()));
        let to = to.filter(|_| rest.iter().all(|x| x != "-P"));
        at.here = to;
        at.loose_here |= !there;
        if there { End::well() } else { End::some() }
    }

    fn declare(&mut self, at: &mut State, by: &str, rest: &[String]) {
        // (whether what is started has it too; whether it is the function's own)
        let mut out = (by == "export").then_some(true);
        let mut own = by == "local" || (self.calls > 0 && matches!(by, "declare" | "typeset"));
        for x in rest {
            if let Some(s) = x.strip_prefix(['-', '+']) {
                if s.contains('x') || (by == "export" && s.contains('n')) {
                    out = Some(x.starts_with('-') && s.contains('x'));
                }
                own &= !s.contains('g');
                continue;
            }
            let (name, value) = match set(x) {
                Some((n, v)) => (n, Some(v)),
                None => (&**x, None),
            };
            if own {
                // (where it was handed on before, bash hands this one on, and zsh does not)
                at.own.push((name.to_string(), at.vars.remove(name)));
            }
            match value {
                Some(v) => self.put(at, name, v.to_string(), true),
                None if own => at.forget(name),
                None => {}
            }
            if let (Some(out), Some(v)) = (out, at.vars.get_mut(name)) {
                v.out = out;
            }
        }
    }

    fn shell(&mut self, at: &State, rest: &[String]) -> End {
        let mut other = State {
            maybe: at.maybe,
            doubt: at.doubt,
            loose: at.loose,
            loose_here: at.loose_here,
            ..State::at(at.here.as_deref())
        };
        let had = at.vars.iter().filter(|(_, v)| v.out);
        other.vars = had.map(|(n, v)| (n.clone(), v.clone())).collect();
        let (mut i, mut line) = (0, false);
        while let Some(x) = rest.get(i) {
            if x == "--" || x == "-" {
                i += 1;
                break;
            }
            let (on, Some(s)) = (x.starts_with('-'), x.strip_prefix(['-', '+'])) else {
                break;
            };
            i += 1;
            if let Some(long) = s.strip_prefix('-') {
                match long {
                    "login" | "noprofile" | "norc" | "posix" => {}
                    "rcfile" | "init-file" => i += 1,
                    _ => return End::some(),
                }
                continue;
            }
            for (k, c) in s.char_indices() {
                match c {
                    'c' if on => line = true,
                    'e' => other.strict = on,
                    'u' => other.bare = on,
                    'C' => other.keeps = on,
                    'o' if k + 1 == s.len() => {
                        option(&mut other, rest.get(i).map_or("noexec", |n| n), on);
                        if other.left != Left::Nothing {
                            return End::some();
                        }
                        i += 1;
                    }
                    'a' | 'b' | 'f' | 'h' | 'i' | 'k' | 'l' | 'm' | 'p' | 'v' | 'x' | 'B' | 'E'
                    | 'H' | 'P' | 'T' => {}
                    // (`-n` only looks it over, `-s` runs what it is given on its input)
                    _ => return End::some(),
                }
            }
        }
        let Some(x) = rest.get(i) else {
            return End::some();
        };
        if !line {
            return self.ran(at, x);
        }
        let mut args = rest[i + 1..].to_vec();
        if args.is_empty() {
            args.push(UNKNOWN.to_string());
        }
        other.args = Some(Rc::new(args));
        self.deeper(|s| {
            let end = s.script(&mut other, x)?;
            Some(other.close(end))
        })
    }

    fn uv(&mut self, at: &State, rest: &[String], input: Option<&str>) -> End {
        const ALONE: [&str; 17] = [
            "-q",
            "--quiet",
            "-v",
            "--verbose",
            "--isolated",
            "--active",
            "--no-sync",
            "--locked",
            "--frozen",
            "--script",
            "-s",
            "--no-project",
            "--no-cache",
            "-n",
            "--offline",
            "--no-dev",
            "--no-config",
        ];
        const WITH: [&str; 12] = [
            "--with",
            "--with-editable",
            "--with-requirements",
            "--python",
            "-p",
            "--extra",
            "--group",
            "--index",
            "--index-url",
            "--env-file",
            "--project",
            "--package",
        ];
        if rest.first().is_none_or(|x| x != "run") {
            return End::some();
        }
        let mut i = 1;
        while let Some(x) = rest.get(i).filter(|x| x.starts_with('-')) {
            i += 1;
            let (name, given) = x.split_once('=').map_or((&**x, false), |(n, _)| (n, true));
            if x == "--" {
                break;
            } else if WITH.contains(&name) {
                i += usize::from(!given);
            } else if !ALONE.contains(&name) {
                return End::some();
            }
        }
        match rest.get(i) {
            Some(x) if x.ends_with(".py") => self.ran(at, x),
            Some(_) => self.outside(at, &rest[i..], input, "uv", &[]),
            None => End::some(),
        }
    }

    /// BY shows files, or lets through what it is given.
    fn shows(&mut self, at: &State, by: &str, rest: &[String], input: Option<&str>) -> End {
        let switch = |x: &str| x.starts_with('-') && x.len() > 1;
        let mut rest = rest.iter().map(|x| &**x);
        if by == "sed" && rest.clone().any(|x| switch(x) && x.contains('i')) {
            return End::some();
        }
        let files = rest.clone().filter(|x| !switch(x) && !number(x));
        let mut files: Vec<&str> = files.collect();
        // (what it is to do is no file)
        let told = matches!(by, "sed" | "awk");
        if told && !files.is_empty() && !rest.any(|x| x.starts_with("-e") || x == "-f") {
            files.remove(0);
        }
        if files.is_empty() {
            match input {
                Some(i) => files.push(i),
                // (`head` leaves off, and the one before it may fail by that)
                None if told || by == "head" => return End::some(),
                None => return End::well(),
            }
        }
        files.into_iter().fold(End::well(), |end, f| {
            end.and(if f.rsplit('/').next() == Some("SKILL.md") {
                self.note(at, Did::Read, f)
            } else {
                End::some()
            })
        })
    }
}

impl State {
    /// After what is left no further than MOST: what was in doubt BEFORE it is again all that is.
    fn round(&mut self, before: Left, most: Left) {
        if self.left <= most {
            self.left = Left::Nothing;
        }
        if self.doubt <= most {
            self.doubt = before;
        }
    }
}

fn number(x: &str) -> bool {
    !x.is_empty() && x.chars().all(|c| c.is_ascii_digit() || c == '+')
}

/// The switch X of a shell (`errexit`, and `noerrexit` for the contrary) is ON from here on.
fn option(at: &mut State, x: &str, on: bool) {
    let name = x.replace('_', "").to_lowercase();
    let (name, on) = match name.strip_prefix("no") {
        Some(n) => (n, !on),
        None => (&*name, on),
    };
    match name {
        "errexit" => (at.strict, at.wavers) = (on, false),
        "pipefail" => at.whole = on,
        "unset" => at.bare = !on,
        "clobber" => at.keeps = !on,
        // (it reads on, and does nothing any more)
        "exec" if !on => at.left = Left::Shell,
        _ => {}
    }
}

/// `set -euo pipefail` and its like, which may give the shell other words too (`set -- a b`), and zsh's `setopt`.
fn options(at: &mut State, by: &str, rest: &[String]) {
    if by != "set" {
        return rest.iter().for_each(|x| option(at, x, by == "setopt"));
    }
    let (mut i, mut given) = (0, false);
    while let Some(x) = rest.get(i) {
        let (on, Some(s)) = (x.starts_with('-'), x.strip_prefix(['-', '+'])) else {
            break;
        };
        i += 1;
        if s == "-" {
            given = true;
            break;
        }
        for c in s.chars() {
            match c {
                'e' => option(at, "errexit", on),
                'u' => option(at, "nounset", on),
                'C' => option(at, "noclobber", on),
                'n' => option(at, "noexec", on),
                'o' => {
                    option(at, rest.get(i).map_or("", |x| x), on);
                    i += 1;
                }
                _ => {}
            }
        }
    }
    let words = rest.get(i..).unwrap_or_default();
    if given || !words.is_empty() {
        let mut args = vec![UNKNOWN.to_string()];
        args.extend_from_slice(words);
        at.args = Some(Rc::new(args));
    }
}

/// What gives a variable a value, or a place, by a command.
const DECLARES: [&str; 5] = ["export", "declare", "typeset", "local", "readonly"];

/// Whether BY, told REST, answers a question by how it ends.
fn answers(by: &str, rest: &[String]) -> bool {
    let told = |words: &[&str]| rest.iter().any(|x| words.contains(&&**x));
    match by {
        "test" | "[" | "grep" | "egrep" | "fgrep" | "zgrep" | "rg" | "ag" | "which" | "type"
        | "whence" | "where" | "hash" | "diff" | "cmp" | "pgrep" | "pidof" | "expr" | "lsof"
        | "nc" => true,
        "git" => {
            told(&[
                "show-ref",
                "check-ignore",
                "--is-ancestor",
                "--error-unmatch",
                "--verify",
            ]) || (told(&["diff", "diff-index", "diff-files"])
                && told(&["-q", "--quiet", "--exit-code"]))
        }
        "kill" => told(&["-0"]),
        _ => false,
    }
}

/// Programs that start the one named after them.
const WRAPS: [&str; 13] = [
    "exec",
    "env",
    "sudo",
    "doas",
    "nohup",
    "setsid",
    "nice",
    "caffeinate",
    "timeout",
    "gtimeout",
    "time",
    "arch",
    "stdbuf",
];

/// How many of REST are BY's own words, which starts the program that comes after them; None where it is none that
/// does, or is told something that is not known here.
pub(crate) fn own_words(by: &str, rest: &[String]) -> Option<usize> {
    // (switches that stand alone, those that take the next word, and the words that come before the program)
    let (alone, with, before) = match by {
        "builtin" | "nohup" | "setsid" => ("", "", 0),
        "command" => ("p", "", 0),
        "exec" => ("cl", "a", 0),
        "env" => ("i0v", "u", 0),
        "sudo" | "doas" => ("nEHSkbAP", "ughpCrtT", 0),
        "nice" => ("", "n", 0),
        "caffeinate" => ("dimsu", "tw", 0),
        "timeout" | "gtimeout" => ("v", "ks", 1),
        "time" => ("plahv", "of", 0),
        "arch" => ("", "", 0),
        "stdbuf" => ("", "ioe", 0),
        _ => return None,
    };
    let mut i = 0;
    while let Some(x) = rest.get(i) {
        if by == "env" && set(x).is_some() {
            i += 1;
            continue;
        }
        let Some(s) = x.strip_prefix('-').filter(|s| !s.is_empty()) else {
            break;
        };
        i += 1;
        if s == "-" {
            break;
        }
        let known = match by {
            "nice" => number(s),
            "arch" => matches!(s, "arm64" | "arm64e" | "x86_64"),
            "timeout" | "gtimeout" => {
                matches!(s, "-preserve-status" | "-foreground")
                    || s.starts_with("-kill-after=")
                    || s.starts_with("-signal=")
            }
            _ => false,
        };
        if known {
            continue;
        }
        for (k, c) in s.char_indices() {
            if with.contains(c) {
                i += usize::from(k + 1 == s.len());
                break;
            }
            if !alone.contains(c) {
                return None;
            }
        }
    }
    (i + before <= rest.len()).then_some(i + before)
}

/// The kind of BY, when it is one that runs the program it is given.
fn runs(by: &str) -> Option<&'static str> {
    Some(match by {
        "node" | "nodejs" => "node",
        "deno" => "deno",
        "bun" => "bun",
        "ruby" => "ruby",
        "perl" => "perl",
        "swift" => "swift",
        "bash" | "sh" | "zsh" | "dash" | "ksh" => "shell",
        _ if by.starts_with("python") || by.starts_with("pypy") => "python",
        _ => return None,
    })
}

/// Where among REST the program stands that BY runs. None where BY is none that runs one, or runs what is given in the
/// line itself, on its input or by a module's name, only looks the program over, or is told something that is not known
/// here.
fn program(by: &str, rest: &[String]) -> Option<usize> {
    let kind = runs(by).filter(|k| *k != "shell")?;
    let mut i = 0;
    if matches!(kind, "deno" | "bun") && rest.first().is_some_and(|x| x == "run") {
        i = 1;
    }
    loop {
        let x = rest.get(i)?;
        if x == "--" {
            return rest.get(i + 1).map(|_| i + 1);
        }
        let Some(s) = x.strip_prefix('-') else {
            return Some(i);
        };
        i += 1 + usize::from(takes_next(kind, s)?);
    }
}

/// Whether the switch S (without its first `-`) takes the next word, for a program of the KIND that goes on to run
/// what it is given; None where it does not, or that is not known here.
fn takes_next(kind: &str, s: &str) -> Option<bool> {
    // (letters that stand alone, and those that take what follows, in the same word or the next)
    let letters = |alone: &str, with: &str| {
        for (k, c) in s.char_indices() {
            if with.contains(c) {
                return Some(k + 1 == s.len());
            }
            if !alone.contains(c) {
                return None;
            }
        }
        (!s.is_empty()).then_some(false)
    };
    let long = s.strip_prefix('-');
    let (name, given) = long.map_or(("", false), |l| {
        l.split_once('=').map_or((l, false), |(n, _)| (n, true))
    });
    match (kind, long.is_some()) {
        ("python", false) => letters("bBdEiIOPqRsSuvx", "WX"),
        ("node", false) => matches!(s, "r" | "C").then_some(true),
        ("node", true) => {
            const NEXT: [&str; 4] = ["require", "import", "loader", "env-file"];
            const ALONE: [&str; 14] = [
                "no-warnings",
                "no-deprecation",
                "enable-source-maps",
                "expose-gc",
                "inspect",
                "inspect-brk",
                "trace-warnings",
                "trace-deprecation",
                "trace-uncaught",
                "preserve-symlinks",
                "use-system-ca",
                "experimental-strip-types",
                "experimental-transform-types",
                "watch",
            ];
            if NEXT.contains(&name) {
                Some(!given)
            } else {
                let size = given && name.starts_with("max-");
                (size || ALONE.contains(&name)).then_some(false)
            }
        }
        ("ruby", false) => letters("wdvU", "IrE"),
        ("perl", false) => letters("wWTt", "I"),
        ("deno", _) => {
            let alone = matches!(
                s,
                "A" | "q" | "-quiet" | "-no-check" | "-no-lock" | "-no-prompt"
            );
            (alone || name.starts_with("allow-") || name.starts_with("unstable")).then_some(false)
        }
        ("bun", true) => matches!(name, "watch" | "hot" | "silent" | "bun").then_some(false),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(line: &str, here: Option<&str>, cut: bool) -> Vec<String> {
        let mut out: Vec<String> = did(line, "/h", here, cut)
            .did
            .into_iter()
            .map(|d| match d {
                Did::Ran(p) => p,
                Did::Read(p) => format!("read {p}"),
            })
            .collect();
        out.dedup();
        out
    }

    #[test]
    fn what_a_line_runs() {
        for (line, want) in [
            ("python3 ~/t/a.py up", "/h/t/a.py"),
            ("python3 -u -W ignore ~/t/a.py up", "/h/t/a.py"),
            ("\"$HOME/t/a.py\" up", "/h/t/a.py"),
            ("cd ~/t && ./a.sh x", "/h/t/a.sh"),
            // (a `..` is where the folder before it lies: of one that is not there nobody can say)
            ("cd /usr/bin\nsh ../a.sh", "/usr/a.sh"),
            ("/usr/bin/../../t/a.sh", "/t/a.sh"),
            ("cd /t/deep/../x && ./a.sh", "/t/x/a.sh"),
            ("S=~/t; python3 $S/a.py up", "/h/t/a.py"),
            ("export S=\"$HOME/t\"\npython3 \"${S}/a.py\"", "/h/t/a.py"),
            ("X=; python3 ${X:-$HOME/t}/a.py", "/h/t/a.py"),
            ("X=; ${X:=/t}/b.sh; $X/b.sh", "/t/b.sh"),
            ("X=/t; ${X:?no}/a.sh ${Y:-no}", "/t/a.sh"),
            ("go() { local d=${1:-/t}; $d/a.sh; }; go", "/t/a.sh"),
            ("bash -c '${1-/t}/a.sh' x", "/t/a.sh"),
            ("X=1 env Y=2 timeout -k 5 60 python3 /t/a.py", "/t/a.py"),
            ("sudo -u me nice -n 5 /t/a.sh", "/t/a.sh"),
            ("bash -lc 'cd /t; python3 a.py'", "/t/a.py"),
            ("export T=/t; bash -c '$T/a.sh; ls' /x", "/t/a.sh"),
            ("bash -c '$0/a.sh; ls $0/b.sh' /t", "/t/a.sh"),
            ("bash -c '\"$1\"/a.sh' x /t", "/t/a.sh"),
            ("x=$(python3 /t/a.py ls | head -3)", "/t/a.py"),
            ("echo \"now: $(python3 /t/a.py)\"", "/t/a.py"),
            ("diff <(python3 /t/a.py) /x", "/t/a.py"),
            ("for i in 1 2; do python3 /t/a.py $i; done", "/t/a.py"),
            (
                "for f in a b; do echo; done; for d in /t; do $d/a.sh; done",
                "/t/a.sh",
            ),
            ("if ! /t/a.sh; then echo no; fi", "/t/a.sh"),
            ("while true; do /t/a.sh && break; sleep 5; done", "/t/a.sh"),
            ("(cd /t && uv run --quiet a.py) 2>&1 | tail -5", "/t/a.py"),
            (
                "cat > /x/b.py <<'P'\npython3 /t/no.py\nP\npython3 /t/a.py",
                "/t/a.py",
            ),
            ("# python3 /t/no.py\n/t/a.sh >/dev/null", "/t/a.sh"),
            (". /t/a.sh", "/t/a.sh"),
            (
                ". /x/bin/activate && D=/t; $D/a.sh | cat",
                "/x/bin/activate /t/a.sh",
            ),
            ("go() { /t/a.sh \"$@\"; }; go up", "/t/a.sh"),
            ("go() { shift; \"$1\"/a.sh; }; go /x /t", "/t/a.sh"),
            (
                "set -e -- /x /t; shift; $1/a.sh; set --; ${1-/t}/a.sh",
                "/t/a.sh",
            ),
            // (what is set for a function is set within it, and no longer)
            ("D=/w; go() { $D/a.sh; }; D=/t go", "/t/a.sh"),
            ("D=/t; go() { :; }; D=/w go; $D/a.sh", "/t/a.sh"),
            ("D=/w; D=/t eval '$D/a.sh'", "/t/a.sh"),
            ("HOME=/t cd; ./a.sh", "/t/a.sh"),
            ("export D=/w; D=/t bash -c '$D/a.sh'", "/t/a.sh"),
            ("export HOME=/t; bash -c '~/a.sh'", "/t/a.sh"),
            ("function go { \"$1\"/a.sh; }\ngo /t", "/t/a.sh"),
            (
                "set -euo pipefail; command -v python3 >/dev/null || exit 1\n/t/a.sh",
                "/t/a.sh",
            ),
            // (what stands within brackets of its own stays there)
            ("(cd /t && ls); python3 a.py", "/w/a.py"),
            ("D=/w; x=$(D=/t; pwd); python3 $D/a.py", "/w/a.py"),
            ("D=/w; bash -c 'D=/t'; $D/a.sh", "/w/a.sh"),
            // (a line that goes on, within quotes too)
            ("python3 \"$HOME/t/\\\na.py\"", "/h/t/a.py"),
            ("python3 \\\n  /t/a.py", "/t/a.py"),
            ("python3 $'/t/a.py'", "/t/a.py"),
            ("test -f x || true; /t/a.sh", "/t/a.sh"),
            ("false || /t/a.sh", "/t/a.sh"),
            ("[ -d x ] && cd x\n/t/a.sh", "/t/a.sh"),
            ("case x in x) echo;; esac; /t/a.sh", "/t/a.sh"),
            ("/t/a.sh & wait", "/t/a.sh"),
            ("ps | while read l; do echo $l; done; /t/a.sh", "/t/a.sh"),
        ] {
            let want: Vec<&str> = want.split(' ').collect();
            assert_eq!(said(line, Some("/w"), false), want, "{line}");
        }
    }

    #[test]
    fn what_a_line_does_not_run_or_may_not() {
        for none in [
            "",
            "echo 'python3 /t/a.py'",
            "echo \"python3 /t/a.py\"",
            "printf %s /t/a.py > /t/b.py",
            "T=/t/a.py",
            "cat /t/a.py",
            "ls -l /t/a.py",
            "python3 a.py",
            "python3 $S/a.py",
            "python3 -c 'print(1)' /t/a.py",
            "python3 -m pytest /t/a.py",
            "python3 - /t/a.py <<'P'\nimport x\nP",
            "for f in /t/a.py; do cat $f; done",
            "for f in /t/*.py; do python3 $f; done",
            "for f in $(ls); do /t/a.sh; done",
            "for f; do /t/a.sh; done",
            "git commit -m \"python3 /t/a.py\"",
            "ssh there 'python3 /t/a.py'",
            // (asked after, or only looked over)
            "command -v /t/a.sh",
            "which /t/a.sh",
            "bash -n /t/a.sh",
            "sh -nv /t/a.sh",
            "bash -o noexec /t/a.sh",
            "node --check /t/a.js",
            "node -c /t/a.js",
            "ruby -c /t/a.rb",
            "perl -wc /t/a.pl",
            "bash --help /t/a.sh",
            "python3 --what /t/a.py",
            // (where it is not known whether it is come to)
            "true || /t/a.sh",
            "false && /t/a.sh",
            "( if ls; then set -o pipefail; fi; x=$(exit 1) ) && /t/a.sh",
            "test -f x | { cat; set -o pipefail; } && /t/a.sh",
            "test -f x | { cat; if ls; then set -o pipefail; fi; } && /t/a.sh",
            "set -o pipefail; test -f x | { cat; set +o pipefail; } && /t/a.sh",
            "ls x || /t/a.sh",
            "[[ -f x && -n $(/t/a.sh) ]]",
            "[[ -f x || $(/t/a.sh) == y ]] || echo",
            "set -n; /t/a.sh",
            "set -o noexec\n/t/a.sh",
            "setopt no_exec; /t/a.sh",
            "for i in 1 2; do while x; do break 2; done; /t/a.sh; done",
            "go() { for i in 1 2; do for j in 1 2; do break 2; done; done; exit 0; }; go; /t/a.sh",
            "go() { trap 'exit 3' EXIT; }; go; /t/a.sh",
            "false || exit 1 && true & /t/a.sh",
            "test -f x && /t/a.sh",
            "test -f x || /t/a.sh",
            "[[ -f x ]] && /t/a.sh",
            "grep -q x y && /t/a.sh",
            "if test -f x; then /t/a.sh; else /t/a.sh; fi",
            "case $x in a) /t/a.sh;; esac",
            "while read l; do /t/a.sh; done < x",
            "test -f x || exit 0; /t/a.sh",
            "x=$(test -f x || exit; ls) && /t/a.sh",
            "if [ -z \"$X\" ]; then exit; fi; /t/a.sh",
            "exit; /t/a.sh",
            "exec ls; /t/a.sh",
            "set -e; false; /t/a.sh",
            "ls || ! exit 0; test -f x || ! exit 0; /t/a.sh",
            "go() { /t/a.sh; }",
            "go() { return; /t/a.sh; }; go",
            // (nor what stands for a name)
            "cd $X; ./a.sh",
            "D=/t; read D; $D/a.sh",
            "D=/t; if x; then D=/u; fi; $D/a.sh",
            "D=/t; bash -c '$D/a.sh'",
            "D=/t bash -c true; $D/a.sh",
            "D=/t $D/a.sh",
            "D='/t/a.sh /x'; $D",
            "unset HOME; D=${X%/*}; $D/a.sh",
            "unset HOME; ~/a.sh",
            "D=/t; unset D; $D/a.sh; ${D:-/t}/a.sh",
            // (it may be set elsewhere)
            "python3 ${NONE:-$HOME/t}/a.py",
            "${NONE-/t}/a.sh; ${NONE:=/t}/a.sh; $NONE/a.sh",
            "X=$(ls); ${X:-/t}/a.sh",
            "D=/t; . /x/e.sh; $D/a.sh; ./a.sh",
            "D=/t; eval \"$(cat x)\"; $D/a.sh; ./a.sh",
            "go() { /t/a.sh; }; source /x/e.sh; go",
            "go() { /t/a.sh; }; unset -f go; go",
            "D=/t; go() { local D; $D/a.sh; }; go",
            "D=/t; sudo bash -c '$D/a.sh; ~/a.sh'",
            "export D=/t; env -i bash -c '$D/a.sh; ~/a.sh'",
            "A=/w; A=/t B=$A bash -c '$B/a.sh'",
            // (nor how many words it is, or which)
            "go() { $2/a.sh; }; go $X /t",
            "go() { shift; $1/a.sh; }; go *.x /t",
            "eval $X; shift && /t/a.sh",
            "set -e; true && shift 3; /t/a.sh",
            "set -- $X /t; $2/a.sh; shift; $1/a.sh",
            // (nor where a link leads that nobody can look at)
            "cd /no/such && ../t/a.sh",
            "/no/such/../t/a.sh",
            // (none that a shell would take)
            "python3 \"/t/a.py",
            "x=$(python3 /t/a.py",
            "/t/a.sh )",
            "if /t/a.sh; then",
            "/t/a.sh;; ls",
            "ls | ! /t/a.sh",
            "ls | go() { exit; }; go; /t/a.sh",
            "cd /x && ls & ./a.sh",
            "{ ls; exit; } && ls & /t/a.sh",
            "if ls; then false; fi && /t/a.sh",
            "case $1 in x) ls;; *) test -f y;; esac && /t/a.sh",
            "for i in $(ls); do test -f $i; done && /t/a.sh",
            "/t/a.sh\n; ls",
            "X=1 & /t/a.sh",
        ] {
            let mut got = said(none, None, false);
            got.retain(|p| p != "/x/e.sh");
            assert_eq!(got, Vec::<String>::new(), "{none}");
        }
    }

    #[test]
    fn what_it_reads_and_what_a_cut_line_named() {
        for (line, want) in [
            (
                "sed -n '1,99p' ~/s/a/SKILL.md",
                vec!["read /h/s/a/SKILL.md"],
            ),
            ("cat < ~/s/a/SKILL.md", vec!["read /h/s/a/SKILL.md"]),
            ("head -50 <a/SKILL.md | grep x", vec!["read /s/a/SKILL.md"]),
            (
                "cat a/SKILL.md b/SKILL.md | head",
                vec!["read /s/a/SKILL.md", "read /s/b/SKILL.md"],
            ),
            ("echo ~/s/a/SKILL.md", vec![]),
            ("cat > ~/s/a/SKILL.md <<E\nx\nE", vec![]),
            ("wc -l < ~/s/a/SKILL.md", vec![]),
            ("cat 3< ~/s/a/SKILL.md", vec![]),
            ("cat < ~/s/a/SKILL.md <<E\nx\nE", vec![]),
            (
                "cat <<E 0< ~/s/a/SKILL.md\nx\nE",
                vec!["read /h/s/a/SKILL.md"],
            ),
            ("cat ~/s/a/OLD-SKILL.md", vec![]),
            ("sed -i '' s/a/b/ ~/s/a/SKILL.md", vec![]),
            ("ls ~/s/a/SKILL.md", vec![]),
        ] {
            assert_eq!(said(line, Some("/s"), false), want, "{line}");
        }
        assert_eq!(said("T=/t/a.py; O=/x/ou", None, true).len(), 2);
        assert_eq!(
            said("T=/t/a.py; ls $T; O=", None, true),
            Vec::<String>::new()
        );
        assert_eq!(said("go() { /t/a.sh; }; ls", None, true), ["/t/a.sh"]);
        // (whatever is left open ends with the line)
        for open in [
            "python3 \"/t/a.py",
            "x=$(python3 /t/a.py",
            "x=`python3 /t/a.py",
            "if /t/a.py; then",
            "for i in 1 2; do /t/a.py",
            "/t/a.py && cat <<E\nx",
        ] {
            assert_eq!(said(open, None, true), ["/t/a.py"], "{open}");
        }
        // (nothing makes it long, or go on for ever)
        for odd in [
            "$",
            "${",
            "$(",
            "\\",
            "'",
            "\"$",
            "<<",
            "<(",
            ">",
            "&",
            "~",
            "a=~",
            "$((1",
            "\"`",
            "(",
            "{ ",
            "if ",
            "a=(",
            "`",
            "f() { f; f; }; f; ",
            "for i in a b c d; do ",
            "$'\\",
            "[[ ",
            "!",
            "case x in ",
        ] {
            for n in [1, 3, 40, 20_000] {
                did(&odd.repeat(n), "/h", None, true);
                did(&odd.repeat(n), "/h", None, false);
            }
        }
    }

    #[test]
    fn whose_end_a_line_s_end_is() {
        let is = |d: &Did| matches!(d, Did::Ran(p) if p == "/t/a.sh");
        // (whether it was the program that failed, where the line did; whether it did well, where the line did)
        for (line, blamed, cleared) in [
            ("/t/a.sh", true, true),
            ("cd /x && /t/a.sh", false, true),
            ("cd / && /t/a.sh", true, true),
            ("ls && cd /t; ./a.sh", false, false),
            ("ls && cd /x; /t/a.sh", true, true),
            ("ls && T=/t; $T/a.sh", false, false),
            ("cd / && T=/t; $T/a.sh", true, true),
            ("ls && set -e; /t/a.sh; echo", false, false),
            ("set -e; x=$(/t/a.sh; ls)", false, false),
            ("echo x; /t/a.sh 2>&1", true, true),
            ("/t/a.sh; ls", false, false),
            ("/t/a.sh && echo done", true, true),
            ("/t/a.sh && ls", false, true),
            ("ls && /t/a.sh", false, true),
            ("cat x/SKILL.md && /t/a.sh", false, true),
            ("/t/a.sh | tail -5", false, false),
            ("set -o pipefail; /t/a.sh | cat", true, true),
            ("set -e; /t/a.sh; ls", false, true),
            ("/t/a.sh || true", false, false),
            ("/t/a.sh || exit 1; ls", false, true),
            ("/t/a.sh || { echo no; exit 1; }", true, true),
            ("/t/a.sh || /t/b.sh", true, false),
            ("! /t/a.sh", false, false),
            ("x=$(/t/a.sh)", true, true),
            ("export x=$(/t/a.sh)", false, false),
            ("echo $(/t/a.sh)", false, false),
            ("for i in 1; do /t/a.sh; done", true, true),
            ("for i in 1 2; do /t/a.sh; done", true, false),
            ("test -f x || exit 1; /t/a.sh", false, true),
            ("if /t/a.sh; then echo; fi", false, false),
            ("/t/a.sh &", false, false),
            ("bash -c '/t/a.sh'", true, true),
            ("timeout 5 /t/a.sh", false, true),
            ("sudo -n /t/a.sh", false, true),
            // (a file that may not open, and the command is not run)
            ("/t/a.sh > /dev/null 2>&1 < /dev/null", true, true),
            ("/t/a.sh > /tmp/a.log", true, true),
            ("/t/a.sh <<< x", true, true),
            ("/t/a.sh > /no/such/x", false, true),
            ("/t/a.sh > \"$X\"", false, true),
            ("/t/a.sh > /usr", false, true),
            ("/t/a.sh < /no/such", false, true),
            ("/t/a.sh 2>&3", false, true),
            ("set -C; /t/a.sh > /tmp/a.log", false, true),
            ("{ echo; /t/a.sh; } > /no/such/x", false, true),
            ("go() { /t/a.sh; } > /no/such/x; go", false, true),
            ("cd / > /no/such/x; t/a.sh", false, false),
            ("T=/t > /no/such/x; $T/a.sh", false, false),
            ("echo > /no/such/x && /t/a.sh", false, true),
            ("echo > /no/such/x; /t/a.sh", true, true),
            // (where the shell is left before it)
            ("/t/a.sh *.x", false, true),
            ("ls *.x; /t/a.sh", false, true),
            ("ls {a,b}; /t/a.sh", true, true),
            ("for i in *.x; do echo; done; /t/a.sh", false, true),
            ("a=(*.x); /t/a.sh", false, true),
            ("a=*.x; /t/a.sh", true, true),
            ("ls ~you; /t/a.sh", false, true),
            ("/t/a.sh ${X:?}", false, true),
            ("/t/a.sh $((a/b))", false, true),
            ("/t/a.sh $((a+b)) $X", true, true),
            ("set -u; /t/a.sh $((a+b))", false, true),
            ("set -u; /t/a.sh $X", false, true),
            ("set -u; X=1; /t/a.sh $X ${Y:-} ${Z+z}", true, true),
            ("bash -uc '/t/a.sh $X'", false, true),
            ("set -u; go() { /t/a.sh $1; }; go", false, true),
            // (what else may make an end of it)
            ("trap 'exit 3' EXIT; /t/a.sh", false, false),
            ("trap - EXIT; /t/a.sh", true, true),
            ("source /x/e.sh; /t/a.sh", false, false),
            ("eval \"$(ls)\"; /t/a.sh", false, false),
            (". /x/activate; /t/a.sh", true, true),
            (". /t/a.sh", true, false),
            ("break 2; /t/a.sh", false, false),
            ("x || exit 1 && true & /t/a.sh", false, true),
            ("x | { cat; . /x/e.sh; }; /t/a.sh", false, false),
            ("/t/a.sh; shift 3", false, false),
            ("set -- a; shift 3 && /t/a.sh", false, false),
            ("(/t/a.sh)", true, true),
            ("{ /t/a.sh; }", true, true),
            ("/t/a.sh | grep -q x", false, false),
            ("test -f x; /t/a.sh", true, true),
            ("/t/a.sh; exit 0", false, false),
        ] {
            let l = did(line, "/h", None, false);
            assert_eq!(
                (l.blames(is), l.clears(is)),
                (blamed, cleared),
                "{line} {l:?}"
            );
        }
    }
}
