//! Sturnus — what the work is organised by: matters, and the ties that lead from one thing to the next.
//!
//! Sessions come and go; what the person thinks in is the matters they are for. This module keeps that structure beside
//! the record of the sessions (kept.py, the same file) and answers what the desk, a matter's page and its board show.
//!
//! Fifteen concepts in four layers (see CONCEPTS), each kept in one place only: what shows it elsewhere points there.
//! Nine ties between them (see TIES), each saying how it is known:
//!
//! ```text
//!   counted  read off the record by a rule; the same every time, and made again whenever asked
//!   judged   a model's reading; shown as such, and the person can overturn it
//!   said     the person's own word; nothing made later overturns it
//! ```
//!
//! The originals (what was said, the steps, the commits) are never changed here. Everything this module adds is either an
//! index that can be made again from them (went), or the person's own (a matter's name, place and merging, where a word
//! of theirs belongs when they said so, the ideas they threw in).
//!
//! A matter is, by counting alone: a git repository their words led to work in (kind 'repo'), or a session whose words
//! led to work in none (kind 'talk': a purchase compared, a question looked into). One the person made is 'hand'.
//! A word of theirs goes to a matter by the first of these that holds (how):
//!
//! ```text
//!   said    they put it there
//!   steps   the steps of its turn touched files of that repository (the one touched most)
//!   carry   the word before it in the same session went there, and this turn touched no repository
//!   home    the session was opened inside that repository
//!   lead    the first repository the session went on to work in
//!   talk    the session never touched one: the session itself is the matter
//! ```
//!
//! (A port of matters.py, and of bot.py as `bot`. What the Python takes as it comes — a matter's row, a task, a view —
//! is a `serde_json::Value` here, its keys in the Python's order, so that what is sent to the page is what it was.)

pub mod bot;
mod matters;
pub mod prompts;
pub mod py;
mod remembered;
mod repo;
mod roots;
pub mod words;

use std::sync::{LazyLock, RwLock};

pub use matters::{
    ASK_FROM, Gathered, MERGES_KEY, Matters, Pages, Rows, Stand, TRACED_BY, TRACED_KEY, TooLong,
    Unread,
};
pub use prompts::{ANSWER, JUDGE, SCHEMA, TEAM_HINT, WORK};
pub use remembered::{MEM_NAME, Remembered, plain_file, tools_used};
pub use repo::{REF, Repo, git};
pub use roots::{PATCH, PATH_END, REL, Roots};
pub use words::{
    ASK_WORDS, CARD_ANY, CARD_HERE, CARD_OF, CARD_RE, CARD_SEE, CARD_SPANS, CARD_VERB, CARD_WORDS,
    CARDS, CardMatch, LOOK_VERB, MATTER_CARDS, PAGE_NAME_MAX, PAGES_MAX, TEAM_RE, card_leads,
    card_match, card_re, look_asked, team_asked, terms_of,
};

pub use py::clip;

pub const NEXT_DO: &[&str] = &["start", "say", "keep", "team"];
pub const TEAM_N: (i64, i64, i64) = (1, 8, 3); // (a team's head count: at least, at most, when none is said)

pub const FOUND_MAX: usize = 40; // (pieces of the record kept as found for one sentence)
pub const NEXT_STATES: &[&str] = &["open", "going", "done", "kept", "dropped"];

// The blocks an answer may carry, and how much of each is taken: an interface put together on demand out of fixed
// templates. The model gives what goes into them, as text; how they look is the page's, and none of it is markup.
pub const BLOCK_MAX: usize = 6;

pub const COUNTED: &[&str] = &["steps", "carry", "home", "lead", "talk", "named"];
pub const STAGES: &[&str] = &["idea", "wait", "doing", "done", "out"]; // (not begun, waiting, under way, done and not released, released)
pub const DAY_AT: i32 = 4; // (a day begins at 04:00, as the reports have it: work past midnight belongs to the evening before)
pub const ACTIVE: f64 = 7.0 * 86400.0; // (a matter with nothing said or done for this long is folded away on the desk)
/// (a session whose record grew is gone through again after this many times what the last going-through took, 30 s at
/// most. A setting of the module, as in the Python: a test sets it to 0)
pub static WALK_REST: RwLock<f64> = RwLock::new(25.0);
/// (the folders that are temporary: a session in one is a trial, and a repository in one no project of the person's.
/// A setting of the module, as in the Python: the tests, which live in one, set it aside)
pub static TEMP: LazyLock<RwLock<Vec<String>>> = LazyLock::new(|| {
    RwLock::new(
        [
            "/tmp/",
            "/private/tmp/",
            "/private/var/",
            "/var/folders/",
            "/var/tmp/",
        ]
        .map(String::from)
        .to_vec(),
    )
});
pub const IDEA_MAX: usize = 20000; // (characters of one thing thrown in: a longer one is refused whole, never cut)
pub const READ_MAX: usize = 4000;
pub const NOTE_MAX: usize = 2000;
// (characters a model is given to read of what was said: what is longer is not judged by its beginning)
pub static WEB: LazyLock<regex::Regex> = LazyLock::new(|| {
    regex::RegexBuilder::new(&words::pyre(r#"https?://[^\s<>"'`\\]{1,2000}"#))
        .size_limit(64 << 20)
        .build()
        .expect("WEB")
});

/// `TEMP` as it is now.
pub fn temp_dirs() -> Vec<String> {
    TEMP.read()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone()
}

/// `TEMP = …` (what the Python's tests do to the module).
pub fn set_temp(dirs: &[&str]) {
    *TEMP
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner) =
        dirs.iter().map(|d| d.to_string()).collect();
}

pub fn walk_rest() -> f64 {
    *WALK_REST
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

pub fn set_walk_rest(n: f64) {
    *WALK_REST
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = n;
}

// The concepts: (id, layer, where it is kept). The page words them; the counts are read live (model()).
pub const CONCEPTS: &[(&str, &str, &str)] = &[
    (
        "word",
        "yours",
        "said (who = user): each word of the person, as said",
    ),
    (
        "rule",
        "yours",
        "tasks.decisions: what was decided, by whom, with the task it belongs to",
    ),
    (
        "idea",
        "yours",
        "ideas: what was thrown in and is no matter yet",
    ),
    (
        "check",
        "yours",
        "meta check:*: where the person's picture and the record differed",
    ),
    (
        "scope",
        "shape",
        "spaces + places: a workspace and its folders",
    ),
    (
        "matter",
        "shape",
        "matters: a piece of work with an aim and a state, at a fixed place",
    ),
    (
        "part",
        "shape",
        "tasks, and a repository's tags and commits: a step on a matter's way, in one of five stages",
    ),
    (
        "brief",
        "shape",
        "computed from matters, parts and rules; never kept",
    ),
    ("session", "raw", "kept + segs: an agent's stretch of work"),
    ("turn", "raw", "said: a word of the person up to its answer"),
    (
        "step",
        "raw",
        "said (who = tool): each tool used, each command run",
    ),
    (
        "made",
        "raw",
        "the repository: commits, tags; a task's results",
    ),
    (
        "review",
        "own",
        "reviews: the day, the week, the month, the year",
    ),
    (
        "card",
        "own",
        "the page's templates: one way to show each concept",
    ),
    (
        "skill",
        "own",
        "the agents' skills and tools, where they keep them",
    ),
];
// The nine ties: (from, verb, to, how it is known, where it is kept).
pub const TIES: &[(&str, &str, &str, &str, &str)] = &[
    ("word", "went", "matter", "counted", "went"),
    (
        "word",
        "became",
        "rule",
        "judged",
        "tasks.decisions (by = user)",
    ),
    ("rule", "covers", "scope", "counted", "tasks.scope"),
    (
        "matter",
        "has",
        "part",
        "counted",
        "tasks.scope; the repository's tags",
    ),
    ("part", "done_by", "session", "counted", "task_sessions"),
    ("session", "holds", "turn", "counted", "said.kept"),
    ("turn", "holds", "step", "counted", "said (seg, n)"),
    ("turn", "made", "made", "counted", "the repository's log"),
    ("session", "changed", "scope", "counted", "went (steps)"),
];

/// When the day NOW is in began: 04:00 by the clock on the wall, also on the day the clocks are put forward or back.
pub fn day_start(now: f64) -> f64 {
    let d = py::localtime(now);
    let back = if d.hour >= DAY_AT { 0 } else { 1 };
    py::mktime(d.year, d.mon, d.mday - back, DAY_AT, 0, 0).unwrap_or(now)
}

/// When each of the last N days up to the one NOW is in began, the oldest first. Each day's own beginning: a day is 23
/// or 25 hours long when the clocks are put forward or back, so the days are walked back one by one and not counted
/// off in 24 hours.
pub fn day_starts(now: f64, n: usize) -> Vec<f64> {
    let mut starts = vec![day_start(now)];
    while starts.len() < n.max(1) {
        let s = starts[starts.len() - 1];
        starts.push(day_start(s - 12.0 * 3600.0));
    }
    starts.reverse();
    starts
}

/// A word by what it says: what a placing of the person's is kept by, since a word's number changes when its
/// conversation is read again from further back. By its first 4,000 characters: what the record kept of a word before
/// it kept words whole (reading 6, `sturnus_store::SAID_V`), so that a placing made then holds when it is read again.
pub fn fp(text: &str) -> String {
    let head = text
        .char_indices()
        .nth(4000)
        .map_or(text, |(i, _)| &text[..i]);
    py::sha1_hex(head)[..16].to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_word_is_known_by_its_first_4000_characters() {
        // (what the record kept of a longer word before reading 6: a placing made on it holds on the whole word)
        let whole = format!("{}{}", "字".repeat(4000), " and the end of it");
        assert_eq!(fp(&whole), fp(&"字".repeat(4000)));
        assert_ne!(fp("a"), fp("b"));
        assert_eq!(fp("short"), py::sha1_hex("short")[..16].to_string());
    }

    #[test]
    fn an_address_is_a_whole_one_of_the_web() {
        assert!(WEB.is_match("see https://x.example/a"));
        let long = format!("https://{}", "a".repeat(2100));
        assert_eq!(WEB.find(&long).unwrap().as_str().chars().count(), 2008);
        assert!(!WEB.is_match("https://\x1c"));
    }

    #[test]
    fn a_word_is_known_by_what_it_says() {
        assert_eq!(fp(""), "da39a3ee5e6b4b0d");
        assert_eq!(fp("ship it"), py::sha1_hex("ship it")[..16]);
    }
}
