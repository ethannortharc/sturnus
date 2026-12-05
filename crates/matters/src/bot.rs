//! The bot at the desk, as an agent that looks before it decides.
//!
//! What the person says at the desk's line used to be read once, by a model given the matters at work by their names: one
//! that had been quiet for a few hours, or that was called by another name than its folder's, could not be meant
//! (2026-12-04: 「在控制台打开新做的一壶千年的游戏」 went to the game workbench; the game was `touhu`, and nobody had put its
//! page anywhere). Now an agent reads it, on the runner the person picked (agents.py), and may look things up first with
//! the deck's look-up tools: every matter and what it is, where a matter's product can be seen, the sessions, the record,
//! what the person settled. What it decides is carried out by the deck as a judging always was: a card is shown, words
//! are held a few seconds before they go, a step is the person's to take.
//!
//! The look-up tools are the deck's (it answers them); what each is for, and what it takes, is said here, so that any job
//! that wants them can be given the same ones.

use std::sync::LazyLock;

use serde_json::Value;

pub const STEPS: usize = 10; // (tool calls in one reading: enough to look a thing up from two sides, not to wander)

/// A look-up tool: its name, what it is for as the agent is told it, what it takes, what it cannot do without.
#[derive(Debug, Clone)]
pub struct Lookup {
    pub name: &'static str,
    pub what: &'static str,
    pub takes: Value,
    pub needs: &'static [&'static str],
}

// (name, what it is for as the agent is told it, what it takes, what it cannot do without)
pub static LOOKUPS: LazyLock<Vec<Lookup>> = LazyLock::new(|| {
    vec![
        Lookup {
            name: "matters",
            what: r#"Every piece of work ("matter") the person has, the quiet ones too, one line each: id | name | how it stands | when it last moved | what it is (from its README) | the web pages kept for it, by name. Look here first: what the person calls a thing is often not its folder's name."#,
            takes: serde_json::from_str(r#"{}"#).expect("JSON"),
            needs: &[],
        },
        Lookup {
            name: "matter",
            what: r#"One matter in full: its folder, what it is, its sessions (state and what each last said), its open tasks, its recent commits, what the person last said in it, the web pages kept for it."#,
            takes: serde_json::from_str(r#"{"id": {"type": "string", "description": "the matter's id, as `matters` gives it"}}"#).expect("JSON"),
            needs: &["id"],
        },
        Lookup {
            name: "pages",
            what: r#"Where one matter's product can be seen: the pages kept for it; servers running now from its folder (with the command that started them); a page built in its folder that the deck can serve (an address that begins with "file:"); local addresses its README or settings files mention."#,
            takes: serde_json::from_str(r#"{"id": {"type": "string", "description": "the matter's id"}}"#).expect("JSON"),
            needs: &["id"],
        },
        Lookup {
            name: "sessions",
            what: r#"The agent sessions on this machine now: name | agent | state (working; idle; idle with a command it left running; waiting for the person) | matter | what it is doing."#,
            takes: serde_json::from_str(r#"{}"#).expect("JSON"),
            needs: &[],
        },
        Lookup {
            name: "search",
            what: r#"Look through the record (what was said in the sessions, the reports, the tasks) for a few exact phrases: the pieces found, each with its mark and date."#,
            takes: serde_json::from_str(r#"{"terms": {"type": "array", "items": {"type": "string"}, "description": "one to four short phrases likely to stand in the record, in its own languages"}, "days": {"type": "integer", "description": "how many days back, 1 to 90"}, "matter": {"type": "string", "description": "a matter's id to look in, or empty"}}"#).expect("JSON"),
            needs: &["terms"],
        },
        Lookup {
            name: "remembered",
            what: r#"What the person settled: rules they gave the agents, decisions taken by them or for them. Optionally only those holding some words."#,
            takes: serde_json::from_str(r#"{"q": {"type": "string", "description": "words to look for, or empty for the latest"}}"#).expect("JSON"),
            needs: &[],
        },
    ]
});

pub const PROMPT: &str = r#"You are the bot at a person's desk. They run several pieces of work ("matters") with coding agents on this machine, and they just said something at the desk. Work out what they mean before you decide: look it up with your tools. You are not given the matters here; `matters` lists them all, quiet ones too, with what each is. A name the person uses may be a project's working title, a page's name, or a word from its README, not the folder's name. Look at no more than you need; a few calls are usually enough.

Decide what it is:

- "show": they want to LOOK at something that is already there, not to have anything done or explained. Name the card:
  "brief" (how one matter stands: needs a matter), "team" (the team of agents put on one matter, or the page to put one on it: needs a matter), "product" (one matter's product itself: its interface, its page, its site, its console, a game, a running demo, the thing that was built, shown inside a card at the desk: needs a matter), "board" (the parts by stage of one matter; with no matter, of the one last looked at), "sync" (aligning: what was found and a few questions, on one matter or with none on the one most due), "said" (what they said, by day), "review" (the report of a day, week or month: also give "span": "day" | "week" | "month"), "mem" (what is remembered: rules, decisions, skills, tools), "model" (how the record is organised), "desk" (the bot's own page), "sessions" (the agents' sessions and terminals. When they ask for the session of ONE matter, to open it, to go on in it, or whether it is still there, give that matter: its session is opened, not the list).
  For "product": call `pages` for the matter. When what they want is one of the pages kept for it, give "page": its name as listed. Otherwise, when `pages` found where it can be seen, give "url": that address exactly as `pages` gave it (a "file:" one too): what runs now before a page built in the folder, and that before an address only mentioned in a file. Give no address that `pages` did not give.
- "say": words for the agent that works on ONE matter: an instruction, an answer, a correction, a go-ahead. Name that matter.
- "ask": a question about what happened, what was decided or where something stands, that reading the record answers, with no agent doing new work. Give "terms" and "days" for the record to be searched with.
- "idea": anything else: work to begin, something to find out, a thought, something for later. Also words for a matter when you cannot tell which one: words sent to the wrong agent cannot be taken back, so when in doubt it is "idea".

"note" is what you tell the person, one or two short sentences in their language, or empty when there is nothing to add: where what they asked for is opened (in a card at the desk) and what it is ("touhu 打包好的页面 dist/index.html，在桌面的卡片里打开了"); what you could not find and where else it can be seen; which of two things you took them to mean.

Where the person's earlier words went in the end (theirs to decide: follow them):
{examples}

What they said now:
<<<{text}>>>

When you have decided, answer with one JSON object and nothing else:
{{"kind": "show" | "say" | "ask" | "idea", "card": "<for show>", "span": "<for show review: day | week | month>", "page": "<for show product: a kept page's name, or empty>", "url": "<for show product: an address `pages` gave, or empty>", "matter": "<a matter's id, or empty>", "why": "<a few words, in their language>", "note": "<to the person, or empty>", "terms": ["<for ask>"], "days": <for ask: 1 to 90>}}"#;

/// The prompt for the words TEXT, with where the person's earlier words went (EXAMPLES).
pub fn prompt(text: &str, examples: &str) -> String {
    crate::py::format(
        PROMPT,
        &[
            ("text", text),
            (
                "examples",
                if examples.is_empty() {
                    "(none yet)"
                } else {
                    examples
                },
            ),
        ],
    )
}
