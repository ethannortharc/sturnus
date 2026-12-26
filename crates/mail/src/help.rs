//! What amail says of itself, and when.
//!
//! **At a session's start** a session is told when to reach for what, a clause each, and the how only when it asks:
//! the mailbox's own paragraph (`hooks::INTRO`), the tasks' sentence (`tasks::task_intro`), what the program adds
//! (`More::intro`: the record's clause), then one sentence of triggers (`start`): a clause of each part that has one,
//! by the name `amail help NAME` takes.
//!
//! **`amail help`** (also `amail`, `-h`, `--help`) is an index: what amail is, the commands most sessions use, the
//! topics, who I am. `amail help TOPIC` (or a command's word: `amail help send`, `amail send --help`) gives one topic
//! in full, in the words of the help; `amail help all` everything, as one text.
//!
//! The mailbox's own topics are cut out of its help (`help.txt`) by the first word of each entry, and a line added
//! there lands in its topic by itself. An entry of a word no topic names, or a paragraph no line of `PARAGRAPHS`
//! begins, goes to `mail`, and the unit test of the cut fails for it: a new line of help lands in no topic unnoticed. The other parts' topics,
//! clauses and their part of `amail help all` are told by the program that holds the mailbox (`set_more`), from where
//! their texts live; with none told (the mailbox alone) the mailbox's own are all there is.

use std::sync::OnceLock;

use crate::cli::HELP;
use crate::place::Place;

/// A topic of `amail help`.
pub struct Topic {
    /// Its name: what `amail help NAME` asks for.
    pub name: &'static str,
    /// What it is for: its line of the index.
    pub about: String,
    /// The other words that lead to it: the commands it holds (`amail help find`, `amail find --help` where the
    /// command has no help of its own).
    pub words: &'static [&'static str],
    /// The topic in full: the words of the help.
    pub text: String,
    /// Its line among the index's commands most sessions use ('' for none).
    pub command: &'static str,
}

/// What the program that holds the mailbox says beside it.
pub struct More {
    /// Told to a session as it begins, after the tasks' sentence and before the triggers: given the session's name
    /// and the folder it begins in.
    pub intro: fn(&str, Option<&str>) -> String,
    /// The person's own rules for their agents, from their settings, as a session is told them after all else: given
    /// its kind and where it is. '' where there are none.
    pub rules: fn(&str, &Place) -> String,
    /// The clauses of the start's sentence of triggers that hold now, each with the name `amail help` takes for it,
    /// in order. Asked as a session begins: what is not there (no deck runs here, a plugin is off) is left out.
    pub triggers: fn() -> Vec<(&'static str, &'static str)>,
    /// Its topics of `amail help`, in order.
    pub topics: fn() -> Vec<Topic>,
    /// What `amail help all` prints after the mailbox's own help.
    pub all: fn() -> String,
}

static MORE: OnceLock<More> = OnceLock::new();

/// What the program says beside the mailbox: set once, before anything is asked. Its words come from the program
/// (and, last, from the person's settings), never from a file of the mailbox, which sessions write.
pub fn set_more(more: More) {
    let _ = MORE.set(more);
}

/// A topic of the mailbox's own, cut out of `help.txt`.
struct Own {
    name: &'static str,
    about: &'static str,
    words: &'static [&'static str],
    /// The first words of the entries it holds (`  amail WORD …`).
    entries: &'static [&'static str],
}

/// The mailbox's own topics, in the order the index lists them. The first takes an entry of any word none names.
const OWN: &[Own] = &[
    Own {
        name: "mail",
        about: "mail between two sessions, and who is doing what: send, wake, ask, wait, inbox, status, whoami, rename",
        words: &[
            "send", "wake", "ask", "wait", "inbox", "status", "whoami", "rename",
        ],
        entries: &["send", "wake", "ask", "wait", "inbox", "status", "whoami"],
    },
    Own {
        name: "channels",
        about: "your project's channel, which every session on it reads, and its discussions: post, read, topic, topics",
        words: &["post", "read", "topic", "topics"],
        entries: &["post", "read", "topic"],
    },
    Own {
        name: "tasks",
        about: "your project's tasks, which outlast sessions: amail task and its words",
        words: &["task"],
        entries: &["task"],
    },
    Own {
        name: "show",
        about: "a web page put before the person (show), a file handed in for them to read (file)",
        words: &["file"],
        entries: &["show", "file"],
    },
    Own {
        name: "pack",
        about: "a project's package handed to sturnus: what it is, how it is built, where it runs",
        words: &[],
        entries: &["pack"],
    },
    Own {
        name: "locks",
        about: "a push lock on a repository's branch: lock, unlock, locks, install-git",
        words: &["lock", "unlock", "install-git", "uninstall-git"],
        entries: &["lock", "install-git"],
    },
    Own {
        name: "setup",
        about: "the agents' hooks, where mail lives: install, uninstall, statusline, hook, selftest",
        words: &["install", "uninstall", "statusline", "hook", "selftest"],
        entries: &["install", "statusline", "hook", "selftest"],
    },
];

/// The paragraphs after the entries, by their first words: the topic each goes to ('' the index's).
const PARAGRAPHS: &[(&str, &str)] = &[
    ("Who I am:", ""),
    ("Mail lives in ", "setup"),
    ("Mail is between two", "mail"),
];

/// The mailbox's own clauses of the start's sentence of triggers: those said before the program's, and those after.
pub const TRIGGERS_FIRST: &[(&str, &str)] = &[
    (
        "channels",
        "amail post \"...\" tells every session of your project",
    ),
    ("wait", "be told when another session stops"),
];
pub const TRIGGERS_LAST: &[(&str, &str)] =
    &[("pack", "the project's package"), ("locks", "a push lock")];

/// The index's commands most sessions use, of the mailbox's own (the program's come after, `Topic::command`).
const COMMANDS: &str = "  amail send TO TEXT... [--wake]    mail TO (a name, \"user\" for the person, or \"all\"); --wake: for TO to act on now
  amail status [NAME]         who is doing what: state, task, progress (sturnus's view when it runs); NAME: its report
  amail inbox [--peek]        my unread mail (--peek leaves it unread)
  amail wait NAME [--until TEXT]   be told when NAME stops, or once TEXT holds by its progress
  amail post TEXT... [--topic ID] [--to CH]   tell every session on your project's channel
  amail task [all] / add TITLE... / start ID / update ID / done ID   your project's tasks, kept across sessions
  amail show URL / amail file PATH   a web page put on the person's desk / a file handed in for them to read";

/// What a block of `help.txt` is.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Head,
    Entry,
    Paragraph,
}

/// `help.txt` cut into its blocks, in its order: (the topic it goes to, '' for the index's; what it is; its lines). An
/// entry is a line that begins `  amail WORD` and the lines under it up to a blank line or the next block; a paragraph
/// a line that begins as one of `PARAGRAPHS` does, and the same. The first line, what amail is, is the index's head.
fn blocks() -> Vec<(&'static str, Kind, String)> {
    let mut out: Vec<(&'static str, Kind, String)> = Vec::new();
    let mut open = false;
    for (i, line) in HELP.lines().enumerate() {
        if i == 0 {
            out.push(("", Kind::Head, line.to_string()));
            continue;
        }
        if line.trim().is_empty() {
            open = false;
            continue;
        }
        if let Some(rest) = line.strip_prefix("  amail ") {
            let word = rest.split_whitespace().next().unwrap_or("");
            let topic = OWN
                .iter()
                .find(|o| o.entries.contains(&word))
                .unwrap_or(&OWN[0])
                .name;
            out.push((topic, Kind::Entry, line.to_string()));
        } else if let Some((_, topic)) = PARAGRAPHS.iter().find(|(p, _)| line.starts_with(p)) {
            out.push((topic, Kind::Paragraph, line.to_string()));
        } else if open && let Some(last) = out.last_mut() {
            last.2.push('\n');
            last.2.push_str(line);
        } else {
            out.push((OWN[0].name, Kind::Paragraph, line.to_string()));
        }
        open = true;
    }
    out
}

/// The text of the mailbox's own topic NAME: its entries as `help.txt` has them, then its paragraphs after a blank
/// line.
fn own_text(name: &str) -> String {
    let mut out = String::new();
    let mut last = None;
    for (topic, kind, text) in blocks() {
        if topic != name {
            continue;
        }
        if let Some(before) = last {
            out.push_str(if before != kind { "\n\n" } else { "\n" });
        }
        out.push_str(&text);
        last = Some(kind);
    }
    out
}

/// Every topic: the mailbox's own, then the program's.
pub fn topics() -> Vec<Topic> {
    let mut out: Vec<Topic> = OWN
        .iter()
        .map(|o| Topic {
            name: o.name,
            about: o.about.to_string(),
            words: o.words,
            text: own_text(o.name),
            command: "",
        })
        .collect();
    if let Some(more) = MORE.get() {
        out.extend((more.topics)());
    }
    out
}

/// The name of the topic WORD asks for: a topic's name, or a word that leads to one; `all` for everything. None for
/// any other word.
pub fn topic_of(word: &str) -> Option<&'static str> {
    if word == "all" {
        return Some("all");
    }
    topics()
        .iter()
        .find(|t| t.name == word || t.words.contains(&word))
        .map(|t| t.name)
}

/// What `amail help WORD` prints (WORD None, or help itself: the index), or why it cannot (WORD is no topic), with the
/// topics named.
pub fn said(word: Option<&str>) -> Result<String, String> {
    let topics = topics();
    let Some(word) = word.filter(|w| !matches!(*w, "help" | "-h" | "--help")) else {
        return Ok(index(&topics));
    };
    if word == "all" {
        return Ok(all());
    }
    match topics
        .iter()
        .find(|t| t.name == word || t.words.contains(&word))
    {
        Some(t) => Ok(t.text.clone()),
        None => Err(format!(
            "amail: no such topic: {word}\ntopics: {}; all: everything",
            topics.iter().map(|t| t.name).collect::<Vec<_>>().join(", ")
        )),
    }
}

/// The topic WORD (a command's word) leads to, in full, for `amail WORD --help`: None for a word that leads to none.
pub fn topic_text(word: &str) -> Option<String> {
    topics()
        .into_iter()
        .find(|t| t.name == word || t.words.contains(&word))
        .map(|t| t.text)
}

/// The index: what amail is, the commands most sessions use, the topics, who I am.
fn index(topics: &[Topic]) -> String {
    let blocks = blocks();
    let line_of = |kind: Kind, starts: &str| {
        blocks
            .iter()
            .find(|(_, k, t)| *k == kind && t.starts_with(starts))
            .map(|(_, _, t)| t.as_str())
            .unwrap_or("")
    };
    let mut out = format!("{}\n\n{COMMANDS}\n", line_of(Kind::Head, ""));
    for t in topics.iter().filter(|t| !t.command.is_empty()) {
        out.push_str(t.command);
        out.push('\n');
    }
    out.push_str(
        "\nTopics, each in full by amail help TOPIC (or by a command's word: amail help send, amail send --help):\n",
    );
    let wide = topics.iter().map(|t| t.name.len()).max().unwrap_or(0) + 2;
    for t in topics {
        out.push_str(&format!("  {:<wide$}{}\n", t.name, t.about));
    }
    out.push('\n');
    out.push_str(line_of(Kind::Paragraph, "Who I am:"));
    out.push_str("\nEverything at once: amail help all.");
    out
}

/// `amail help all`: the mailbox's help, then what the program has beside it, as one text (as `print` prints it).
fn all() -> String {
    let more = MORE.get().map(|m| (m.all)()).unwrap_or_default();
    if more.is_empty() {
        return HELP.to_string();
    }
    format!("{HELP}\n{}", more.strip_suffix('\n').unwrap_or(&more))
}

/// What a session is told as it begins after the mailbox's paragraph and the tasks': what the program says there
/// (the record's clause), then the sentence of triggers, the mailbox's own clauses round the program's.
pub fn start(me: &str, cwd: Option<&str>) -> String {
    let more = MORE.get();
    let mut out = more.map(|m| (m.intro)(me, cwd)).unwrap_or_default();
    let theirs = more.map(|m| (m.triggers)()).unwrap_or_default();
    let clauses: Vec<String> = TRIGGERS_FIRST
        .iter()
        .copied()
        .chain(theirs)
        .chain(TRIGGERS_LAST.iter().copied())
        .map(|(name, clause)| format!("{name} ({clause})"))
        .collect();
    out.push_str(&format!(
        " Also here (amail help NAME): {}.",
        clauses.join(", ")
    ));
    out
}

/// The person's rules for their agents as a session of KIND that is AT a place is told them (`More::rules`).
pub fn rules(kind: &str, at: &Place) -> Option<String> {
    Some((MORE.get()?.rules)(kind, at))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every line of the help is in one topic or in the index, once: nothing is lost by the cut, nothing said twice.
    #[test]
    fn the_help_is_cut_into_its_topics_whole() {
        let mut lines: Vec<String> = blocks()
            .iter()
            .flat_map(|(_, _, t)| t.lines().map(str::to_string).collect::<Vec<_>>())
            .collect();
        let mut want: Vec<String> = HELP
            .lines()
            .filter(|l| !l.trim().is_empty())
            .map(str::to_string)
            .collect();
        lines.sort();
        want.sort();
        assert_eq!(lines, want);
        // (each entry in the topic its first word names, and each paragraph one the cut knows by its first words: none
        // fell to the first topic for want of a name)
        for (topic, kind, text) in blocks() {
            if kind == Kind::Entry {
                let word = text["  amail ".len()..].split_whitespace().next().unwrap();
                assert!(
                    OWN.iter()
                        .any(|o| o.name == topic && o.entries.contains(&word)),
                    "{word} in {topic}"
                );
            }
            if kind == Kind::Paragraph {
                assert!(
                    PARAGRAPHS
                        .iter()
                        .any(|(p, t)| text.starts_with(p) && *t == topic),
                    "a paragraph of help.txt no line of PARAGRAPHS names, filed under {topic}: {text}"
                );
            }
        }
        let mail = own_text("mail");
        assert!(mail.starts_with("  amail send TO TEXT..."), "{mail}");
        assert!(
            mail.contains("\n  amail whoami / amail rename NEW")
                && mail.ends_with("also mid-work."),
            "{mail}"
        );
        let setup = own_text("setup");
        assert!(
            setup.contains("  amail hook claude|codex ")
                && setup.ends_with("\n\nMail lives in $AMAIL_HOME (default /tmp/amail-<uid>: writable from Codex's sandbox)."),
            "{setup}"
        );
        assert!(own_text("locks").contains("  amail install-git REPO"));
    }

    /// The mailbox alone: its own topics, its own clauses, and no word that leads to two topics.
    #[test]
    fn the_mailbox_alone_has_its_own_topics_and_clauses() {
        let names: Vec<&str> = topics().iter().map(|t| t.name).collect();
        assert_eq!(
            names,
            [
                "mail", "channels", "tasks", "show", "pack", "locks", "setup"
            ]
        );
        let mut seen = std::collections::HashSet::new();
        for t in topics() {
            assert!(seen.insert(t.name), "{}", t.name);
            for w in t.words {
                assert!(seen.insert(w), "{w} leads to two topics");
            }
        }
        assert_eq!(topic_of("send"), Some("mail"));
        assert_eq!(topic_of("uninstall-git"), Some("locks"));
        assert_eq!(topic_of("all"), Some("all"));
        assert_eq!(topic_of("team"), None);
        let said = start("s-1", None);
        assert_eq!(
            said,
            " Also here (amail help NAME): channels (amail post \"...\" tells every session of your project), wait (be \
             told when another session stops), pack (the project's package), locks (a push lock)."
        );
        for (name, clause) in TRIGGERS_FIRST.iter().chain(TRIGGERS_LAST) {
            assert!(topic_of(name).is_some(), "{name}");
            assert!(
                clause.chars().count() <= 160 && !clause.ends_with('.'),
                "{clause}"
            );
        }
        let e = said_err("nonsense");
        assert!(
            e.starts_with("amail: no such topic: nonsense\ntopics: mail, channels, tasks"),
            "{e}"
        );
    }

    fn said_err(word: &str) -> String {
        said(Some(word)).unwrap_err()
    }
}
