//! A pane's program begun anew where it stands: the tab keeps its place, its name and its neighbours, and the person's
//! terminal stays on what it shows (brief 61; a session brought over to another model is ended and gone on with in the
//! pane it had).
//!
//! What stood under the agent decides how (`stands`): a pane whose only program was the agent (the deck's own way, or
//! `zellij run`) is given another program; where the person started the agent from a shell of theirs, the shell stays:
//! in Zellij the new program is laid over it and the shell comes back when that ends, in tmux nothing of that kind
//! exists and the caller opens a terminal of its own.
//!
//! Measured on Zellij 0.44.3, in one of its own: `new-pane --in-place --near-current-pane` goes by ZELLIJ_PANE_ID;
//! named a pane that is no longer there it answers 0, prints the number of a pane, and has opened none. So what was
//! opened is looked for in its list. The list also says of each pane whether its program has `exited`: a pane is only
//! ever closed for another program when it has, for another may have been started there meanwhile.
//!
//! One conversation must never have two agents on it. So "it was not begun" is only said where that is certain: the
//! list was read and it is not in it, and no process carries its mark. What is not certain counts as begun.

use crate::{Loc, PANE_TERM, Terms, sleep};
use sturnus_base::py;

/// What a session's agent stands on in its pane.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stands {
    /// Nothing: the pane is the agent's.
    Alone,
    /// A shell, which is the person's, or anything else that is not known to be the agent's own.
    Shell,
}

/// Seconds a pane begun anew is looked for before it is said not to have come.
const SEEN_IN: f64 = 4.0;
/// Seconds a pane is given to say that its program has exited, once that is gone.
const FREE_IN: f64 = 2.0;
/// Seconds between two looks.
const LOOK: f64 = 0.2;

/// Whether a program of this name only brings an agent up and ends with it: the agent's own launcher, what it is
/// written in. (A name that is not known is taken for the person's: a pane closed over a shell of theirs, one not
/// thought of here, is lost to them.)
fn brings_up(name: &str) -> bool {
    matches!(
        name,
        "env"
            | "node"
            | "bun"
            | "MainThread"
            | "claude"
            | "codex"
            | "cursor-agent"
            | "agent"
            | "pi"
            | "sturnus"
            | "amail"
    )
}

impl Terms {
    /// What the process PID stands on: a shell (or what may be one) between it and the multiplexer, or nothing. None: no multiplexer is
    /// found over it.
    pub fn stands(&self, pid: i64) -> Option<Stands> {
        let mut theirs = false;
        for (_, name) in self.a.ancestors(Some(pid)).iter().skip(1) {
            let name = py::basename(name);
            if name == "zellij" || name == "tmux" || name.starts_with("tmux:") {
                return Some(if theirs { Stands::Shell } else { Stands::Alone });
            }
            theirs |= !brings_up(&name);
        }
        None
    }

    /// The pane at LOC stays when its program ends (ON), or as it was set to (not ON). Zellij keeps the pane of a
    /// program it was given by itself; tmux closes it, and the window with it, unless told so before.
    pub fn hold(&self, loc: &Loc, on: bool) -> bool {
        if loc.mux != "tmux" {
            return true;
        }
        let args: &[&str] = if on {
            &["set-option", "-p", "-t", &loc.pane, "remain-on-exit", "on"]
        } else {
            &["set-option", "-p", "-u", "-t", &loc.pane, "remain-on-exit"]
        };
        self.tmux().tm(loc.sock(), args, 5, None).returncode == 0
    }

    /// The agents that run in the pane at LOC: (process, when it began).
    pub fn agents_in(&self, loc: &Loc) -> Vec<(i64, f64)> {
        self.procs()
            .into_iter()
            .filter(|p| sturnus_base::procs::agent_line(&p.comm, &p.args))
            .filter(|p| self.place_of(p.pid).as_ref() == Some(loc))
            .map(|p| (p.pid, p.start))
            .collect()
    }

    /// ARGV (with ENV, a list of K=V, MARKER's among them) run at CWD in the pane at LOC, whose agent has ended. Ok:
    /// where it runs now; None where that could not be read, though it was begun or may have been. Err: why it does
    /// not run, and nothing of ARGV does then: the pane is gone, another program was started in it, it was refused.
    #[allow(clippy::too_many_arguments)]
    pub fn begin_in(
        &self,
        loc: &Loc,
        on: Stands,
        tab: &str,
        cwd: &str,
        env: &[String],
        argv: &[String],
        marker: &str,
    ) -> Result<Option<Loc>, String> {
        if loc.mux == "tmux" {
            if on == Stands::Shell {
                return Err("tmux: a shell stands there".into());
            }
            return self.tmux().anew(loc, cwd, env, argv);
        }
        let there = self.free(loc, on)?;
        let mut a: Vec<String> = ["zellij", "--session", &loc.session, "action", "new-pane"]
            .map(String::from)
            .to_vec();
        a.extend(["--in-place", "--near-current-pane"].map(String::from));
        a.push(
            match on {
                Stands::Alone => "--close-replaced-pane",
                Stands::Shell => "--close-on-exit",
            }
            .into(),
        );
        a.extend(["--name", tab, "--cwd", cwd, "--", "env"].map(String::from));
        a.extend(PANE_TERM.map(String::from));
        a.extend(env.iter().cloned());
        a.extend(argv.iter().cloned());
        let at = self.term_env(&[
            ("ZELLIJ", "0"),
            ("ZELLIJ_SESSION_NAME", &loc.session),
            ("ZELLIJ_PANE_ID", &loc.pane),
        ]);
        let r = self.run(&a, 10, Some(&at));
        // (the number it printed, when it is a new one: a pane may be listed without the command it was given)
        let new = r
            .stdout
            .trim()
            .strip_prefix("terminal_")
            .filter(|id| !there.contains(&id.to_string()));
        let steps = if r.returncode == 0 {
            (SEEN_IN / LOOK) as usize
        } else {
            1
        };
        let (mut read, mark) = (false, format!("STURNUS_NEW={marker}"));
        for i in 0..steps {
            let panes = self.zellij_panes(&loc.session);
            read = panes.is_some();
            let ours = |p: &serde_json::Value| {
                let cmd = py::get(p, "terminal_command").as_str().unwrap_or("");
                let id = py::py_str(py::get(p, "id"));
                (cmd.contains(&mark) || cmd.is_empty() && new == Some(id.as_str())).then_some(id)
            };
            if let Some(id) = panes.iter().flatten().find_map(ours) {
                return Ok(Some(Loc::zellij(&loc.session, &id)));
            }
            if i + 1 < steps {
                sleep(LOOK);
            }
        }
        // (one that gave no answer in time may open it yet)
        let late = r.returncode != 0 && r.stderr.contains("timed out after");
        match self.marked(marker) {
            Some(there) => Ok(Some(there)),
            None if !read || late => Ok(None),
            None if r.returncode != 0 => Err(crate::cut(r.said(), 200)),
            None => Err("no such pane any more".into()),
        }
    }

    /// Ok: the pane at LOC of a Zellij session can be given another program, with the ids of the panes there are: its
    /// own has exited (one that is the agent's ALONE: it is closed for the new one), and no other agent runs in it.
    fn free(&self, loc: &Loc, on: Stands) -> Result<Vec<String>, String> {
        let steps = (FREE_IN / LOOK) as usize;
        let mut why = String::new();
        for i in 0..steps {
            let Some(panes) = self.zellij_panes(&loc.session) else {
                return Err("its panes cannot be listed".into());
            };
            let id = |p: &serde_json::Value| py::py_str(py::get(p, "id"));
            let Some(own) = panes.iter().find(|p| id(p) == loc.pane) else {
                return Err("no such pane any more".into());
            };
            why = if on == Stands::Alone && !py::truthy(py::get(own, "exited")) {
                "another program runs there".into()
            } else if !self.agents_in(loc).is_empty() {
                "another agent runs there".into()
            } else {
                return Ok(panes.iter().map(id).collect());
            };
            if i + 1 < steps {
                sleep(LOOK);
            }
        }
        Err(why)
    }
}

/// What stands on an agent's input line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Line {
    /// Nothing of the person's (it may show a hint, which is drawn dim).
    Empty,
    /// Words the person has typed and not sent.
    Draft,
    /// No input line was found: a menu, a dialog, something else on the screen.
    None,
}

/// How a character is drawn, as far as it matters here: dim, or with its colours turned round (a cursor drawn by the
/// program itself).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Look {
    dim: bool,
    turned: bool,
}

/// A character of a screen, and how it is drawn.
type Cell = (char, Look);

/// SCREEN (with its colours) as lines of characters, each with how it is drawn.
fn cells(screen: &str) -> Vec<Vec<Cell>> {
    let (mut out, mut line, mut look) = (vec![], vec![], Look::default());
    let mut it = screen.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '\u{1b}' => match it.next() {
                Some('[') => {
                    let mut words = String::new();
                    let last = it.by_ref().find(|x| {
                        let end = ('\u{40}'..='\u{7e}').contains(x);
                        if !end {
                            words.push(*x);
                        }
                        end
                    });
                    if last == Some('m') {
                        look = sgr(&words, look);
                    }
                }
                Some(']' | 'P' | 'X' | '^' | '_') => {
                    while let Some(x) = it.next() {
                        if x == '\u{7}' || (x == '\u{1b}' && it.next_if_eq(&'\\').is_some()) {
                            break;
                        }
                    }
                }
                Some(x) if ('\u{20}'..='\u{2f}').contains(&x) => {
                    it.next();
                }
                _ => {}
            },
            '\n' => out.push(std::mem::take(&mut line)),
            c if c.is_control() => {}
            c => line.push((c, look)),
        }
    }
    out.push(line);
    out
}

/// How text is drawn after the SGR words WORDS, when it was as LOOK before. (A colour's own numbers, `38;2;r;g;b` and
/// `38;5;n`, are no attributes: a 2 in them is no dim.)
fn sgr(words: &str, mut look: Look) -> Look {
    let mut it = words.split(';');
    while let Some(w) = it.next() {
        match w {
            "" | "0" => look = Look::default(),
            "22" => look.dim = false,
            "2" => look.dim = true,
            "27" => look.turned = false,
            "7" => look.turned = true,
            "38" | "48" | "58" => match it.next() {
                Some("2") => {
                    it.by_ref().take(3).for_each(drop);
                }
                Some("5") => {
                    it.next();
                }
                _ => {}
            },
            _ => {}
        }
    }
    look
}

/// The marks a line may begin with that is an agent's own, or a row marked in one of its menus.
const MARKS: [char; 4] = ['❯', '›', '→', '>'];

/// What stands on the input line of the agent of KIND whose SCREEN (with its colours) this is. In doubt it is a draft,
/// or not found: what is asked is whether words of the person's could be lost, or keys go where they are not meant to.
///
/// - Claude Code draws it between two rules at the edge of the screen, the last two there are, and nothing under it but
///   its footer. All that stands between them is on it, whatever it looks like.
/// - Codex has no end to it that can be told from what is typed. But it shows a hint, drawn dim, whenever nothing is
///   typed, and only then (`placeholder_text` in its `chat_composer.rs`): so the line is empty where that hint stands
///   behind its last mark, and nowhere else.
pub fn input_line(screen: &str, kind: &str) -> Line {
    let lines = cells(screen);
    let edge = |l: &[Cell], marks: &[char]| {
        l.iter()
            .position(|c| !c.0.is_whitespace())
            .is_some_and(|n| n < 2 && marks.contains(&l[n].0))
    };
    let words = |l: &[Cell]| -> Vec<Cell> {
        l.iter()
            .skip_while(|c| c.0.is_whitespace())
            .copied()
            .collect()
    };
    let seen = |l: &[Cell]| l.iter().any(|(c, look)| !look.dim && !c.is_whitespace());
    match kind {
        "claude" => {
            // (what the person types stands further in. A rule may have a name written into it)
            let rule = |l: &Vec<Cell>| {
                l.len() > 3
                    && l[..3]
                        .iter()
                        .all(|c| ('\u{2500}'..='\u{259f}').contains(&c.0))
            };
            let rules: Vec<usize> = (0..lines.len()).filter(|n| rule(&lines[*n])).collect();
            let [.., over, under] = rules[..] else {
                return Line::None;
            };
            let first = (over + 1..under).find(|n| !words(&lines[*n]).is_empty());
            // (a mark under it is another question, or another program's prompt)
            let Some(first) = first.filter(|n| {
                edge(&lines[*n], &['❯', '>']) && !lines[under..].iter().any(|l| edge(l, &MARKS))
            }) else {
                return Line::None;
            };
            let own = words(&lines[first]);
            let mut own = &words(&own[1..])[..];
            // (the cursor on a hint's first letter, which is not dim then: the rest of it is)
            if let [a, b, ..] = own
                && a.1.turned
                && b.1.dim
            {
                own = &own[1..];
            }
            if seen(own) || lines[first + 1..under].iter().any(|l| seen(l)) {
                Line::Draft
            } else {
                Line::Empty
            }
        }
        "codex" => {
            let Some(own) = lines.iter().rev().find(|l| edge(l, &['›'])) else {
                return Line::None;
            };
            let hint = words(&words(own)[1..]);
            if hint.is_empty() || seen(&hint) {
                Line::Draft
            } else {
                Line::Empty
            }
        }
        _ => Line::None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn claude_code_s_line_is_all_between_its_two_rules() {
        let rule = "\u{1b}[38;5;244m────────────\u{1b}[39m";
        for (screen, want) in [
            // (an empty line, a dim hint, the cursor on the hint's first letter; words, more lines of them)
            (
                format!("said\n{rule}\n❯\u{a0}\n{rule}\n  footer"),
                Line::Empty,
            ),
            (
                format!("{rule}\n❯\u{a0}\u{1b}[2mTry \"fix lint\"\u{1b}[22m\n{rule}\n  footer"),
                Line::Empty,
            ),
            (
                format!(
                    "{rule}\n❯\u{a0}\u{1b}[7mT\u{1b}[27m\u{1b}[2mry \"fix lint\"\u{1b}[22m\n{rule}"
                ),
                Line::Empty,
            ),
            (format!("{rule}\n❯\u{a0}half a sent\n{rule}"), Line::Draft),
            (
                format!("{rule}\n❯\u{a0}\u{1b}[7mf\u{1b}[27mix it\n{rule}"),
                Line::Draft,
            ),
            (
                format!("{rule}\n❯\u{a0}/mo\u{1b}[7md\u{1b}[27m\u{1b}[2mel\u{1b}[22m\n{rule}"),
                Line::Draft,
            ),
            (
                format!("{rule}\n❯\u{a0}\u{1b}[2m \u{1b}[0m\n  second line\n{rule}"),
                Line::Draft,
            ),
            // (a line of an earlier turn above is not the input line)
            (
                format!("❯ what I asked before\n\nanswer\n{rule}\n❯\u{a0}\n{rule}"),
                Line::Empty,
            ),
            // (a name written into the rules)
            (
                "──── fixer ──\n❯\u{a0}\n──── fixer ──\n  footer".into(),
                Line::Empty,
            ),
            (
                "──── fixer ──\n❯\u{a0}\n\n  more\n──── fixer ──\n  footer".into(),
                Line::Draft,
            ),
            // (words after an empty line of theirs, under a mark they typed, a rule they typed; signs that are no words)
            (
                format!("{rule}\n❯\u{a0}\n\n  more\n{rule}\n  footer"),
                Line::Draft,
            ),
            (
                format!("{rule}\n❯\u{a0}as it says:\n\n  >\n{rule}\n  footer"),
                Line::Draft,
            ),
            (
                format!("{rule}\n❯\u{a0}one\n  ─────\n  > \n{rule}\n  footer"),
                Line::Draft,
            ),
            (format!("{rule}\n❯\u{a0}||\n{rule}\n  footer"), Line::Draft),
            (
                format!("{rule}\n❯\u{a0}\n  │\n{rule}\n  footer"),
                Line::Draft,
            ),
            // (a colour given by its numbers is no dim)
            (
                format!("{rule}\n❯\u{a0}\u{1b}[38;2;2;2;2mfix it\u{1b}[0m\n{rule}"),
                Line::Draft,
            ),
            (
                format!("{rule}\n❯\u{a0}\u{1b}[2;38;5;2mfix it\u{1b}[0m\n{rule}"),
                Line::Empty,
            ),
            // (no line to type on; a line shown by a text, over a menu or over another prompt)
            ("Loading\n  Select a model:\n".into(), Line::None),
            ("Resume?\n❯ 1. Yes\n  2. No".into(), Line::None),
            (
                format!("{rule}\n❯\u{a0}\n{rule}\nAllow this?\n ❯ 1. Yes\n   2. No"),
                Line::None,
            ),
            (format!("{rule}\n❯\u{a0}\n{rule}\n\n› not sent"), Line::None),
        ] {
            assert_eq!(input_line(&screen, "claude"), want, "{screen:?}");
        }
    }

    #[test]
    fn codex_s_line_is_empty_only_where_its_hint_stands() {
        let hint = "\u{1b}[1m›\u{1b}[0m \u{1b}[2mAsk Codex to do anything\u{1b}[0m";
        for (screen, want) in [
            // (with its footer after an empty line, right under it, bright or dim, or with none)
            (format!("{hint}\n\n  gpt high · ~/x"), Line::Empty),
            (format!("{hint}\n  gpt high · ~/x\n"), Line::Empty),
            (hint.to_string(), Line::Empty),
            (
                format!("› what I asked before\n\n• answer\n\n{hint}\n\n  gpt"),
                Line::Empty,
            ),
            ("› fix it\n\n  gpt high · ~/x".into(), Line::Draft),
            // (words after an empty line of theirs, with no footer to tell them from; a mark they typed)
            ("› \n\n  more\n\n  gpt high · ~/x".into(), Line::Draft),
            ("› \n  \n  more\n".into(), Line::Draft),
            ("› as it says:\n  >\n\n  gpt high · ~/x".into(), Line::Draft),
            ("› one\n\n  ›\n\n  gpt high · ~/x".into(), Line::Draft),
            // (an empty line shown by a text, over words of theirs)
            (
                "Example:\n─────────\n> \n─────────\n\n› please keep this\n\n  gpt high".into(),
                Line::Draft,
            ),
            (
                format!("{hint}\n\n› please keep this\n\n  gpt high"),
                Line::Draft,
            ),
            ("Loading\n".into(), Line::None),
        ] {
            assert_eq!(input_line(&screen, "codex"), want, "{screen:?}");
        }
        // (one of another agent's is not read at all)
        assert_eq!(input_line(hint, "cursor"), Line::None);
    }

    #[test]
    fn what_is_not_known_to_be_the_agent_s_is_the_person_s() {
        for theirs in ["zsh", "-zsh", "bash", "fish", "elvish", "vim", "login", ""] {
            assert!(!brings_up(theirs), "{theirs}");
        }
        assert!(
            ["node", "claude", "codex", "env"]
                .iter()
                .all(|n| brings_up(n))
        );
    }
}
