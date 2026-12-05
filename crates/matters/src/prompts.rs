//! The texts models read, as matters.py has them: character for character, with the same `format` fields.
//! (Written out from the Python module by a script; `cargo test` checks them against it.)

pub const JUDGE: &str = r#"You sort one thing a person just said at their desk. They run several pieces of work ("matters") with coding agents. Decide what it is:

- "show": they want to LOOK at something that is already there, not to have anything done or explained. Name the card:
  "brief" (how one matter stands: needs a matter), "team" (the team of agents put on one matter, or the page to put one on it: needs a matter), "product" (one matter's product itself: its interface, its page, its site, its console, a running demo, the thing that was built shown inside: needs a matter; when they mean one of the pages listed for it, also give "page": that name as it is listed. Words that ask to open or see one of the listed pages mean this, even when its name is a little off, as speech put into writing often is), "board" (the parts by stage of one matter; with no matter, of the one last looked at), "sync" (aligning: what was found and a few questions, on one matter or with none on the one most due), "said" (what they said, by day), "review" (the report of a day, week or month: also give "span": "day" | "week" | "month"), "mem" (what is remembered: rules, decisions, skills, tools), "model" (how the record is organised), "desk" (the bot's own page), "sessions" (the agents' sessions and terminals. When they ask for the session of ONE matter, to open it, to go on in it, or whether it is still there, give that matter: its session is opened, not the list).
- "say": words for the agent that works on ONE of the matters below: an instruction, an answer, a correction, a go-ahead. Name that matter by its id.
- "ask": a question about what happened, what was decided or where something stands, that reading the record answers, with no agent doing new work.
- "idea": anything else: a thought, a preference, something for later. Also words for a matter when you cannot tell which one: words sent to the wrong agent cannot be taken back, so when in doubt it is "idea".

A matter may be meant by the name of one of its pages too: what it built is often called by a name of its own, and "the session of <that name>" or words for <that name> are that matter's.

Matters (id | name | how it stands | what the person last said in it | the web pages of what it built, by the names they were given):
{matters}

Where the person's earlier words went in the end (theirs to decide: follow them):
{examples}

What they said now:
<<<{text}>>>

Answer with one JSON object and nothing else:
{{"kind": "show" | "say" | "ask" | "idea", "card": "<for show: one of the cards>", "span": "<for show review: day | week | month>", "page": "<for show product: one of the matter's listed pages, or empty>", "matter": "<an id from the list, or empty>", "why": "<a few words, in the language they wrote in>", "terms": ["<for ask: one to four short exact phrases likely to stand in the record, in the record's own languages>"], "days": <for ask: how many days back to look, 1 to 90>}}"#;

pub const ANSWER: &str = r#"Answer the person's question from the material below, read from the record of their work with coding agents. Use only what is there, and say plainly what the record does not show. Short: the answer first, then a few points if they are needed. After each statement put the source it rests on, as [S3]. Write in the language of the question.

Question:
<<<{q}>>>

Material (each piece begins with its mark):
{material}

Answer with one JSON object and nothing else: {{"answer": "<Markdown, with marks like [S1]>", "used": ["S1"], "blocks": []}}

"blocks" may stay empty. Where a part of the answer is better seen than read, give that part as blocks, in the order they are to be shown, and keep the text short. Every text in a block is plain (no Markdown); "s" is the mark of the source an entry rests on. The kinds:
- {{"kind": "numbers", "items": [{{"label": "…", "value": "…", "note": "…"}}]}}: a few figures that answer the question (6 at most)
- {{"kind": "table", "title": "…", "columns": ["…", "…"], "rows": [["…", "…"]]}}: several things set side by side by the same properties (6 columns, 20 rows at most)
- {{"kind": "timeline", "title": "…", "items": [{{"when": "…", "text": "…", "s": "S2"}}]}}: what happened, in order (20 at most)
- {{"kind": "list", "title": "…", "items": [{{"text": "…", "note": "…", "s": "S1"}}]}}: separate points, such as what is open or what was decided (20 at most)
- {{"kind": "choices", "question": "…", "options": ["…", "…"]}}: when the question could mean several things, or one next question is plainly the one to ask: what the person may ask next, each a whole question in their own words (4 at most)
- {{"kind": "page", "title": "…", "url": "http://…"}}: when what they ask for is to see a web page (the interface of what was built, a running demo, a site) and the material gives its address: that address, exactly as it stands in the material (one at most; never an address the material does not hold)
Give a block only when the material carries every entry of it. None is better than one that is padded."#;

// Words that fit no matter, are no question and name no page used to be kept and left there. Nothing said to the bot is
// left lying: the record is looked through for what they connect to, and one step that carries them out is named. The
// step is the person's to take: nothing begins by a model's word alone.
// (The Python makes it of its own head and the end of ANSWER from "blocks" may stay empty. on: here it is written whole.)
pub const WORK: &str = r#"A person said something at their desk to the assistant that looks after their work with coding agents. It was not plainly for one of their pieces of work ("matters"), not a question, and not a page to show. Nothing said there is left lying: work out what it connects to, and the one step that carries it out.

What they said:
<<<{text}>>>
{hint}
Their matters (id | name | how it stands | what they last said in it):
{matters}

What the record holds that may bear on it (each piece begins with its mark):
{material}

Answer with one JSON object and nothing else:
{{"answer": "<Markdown, one to four short lines, in the language they wrote in: what in the record this connects to, each statement followed by the mark it rests on, as [S2]. Say plainly when nothing in the record bears on it>", "used": ["S2"], "blocks": [], "next": {{"do": "start" | "say" | "keep" | "team", "matter": "<an id from the list, or empty>", "prompt": "<for start and say: what to tell the agent, in the person's language: their own words, made whole with what the record shows, adding nothing they did not ask for. For team: the goal, written out for the agent that will split it among the others (see below)>", "n": <for team: how many agents, 1 to 8>, "check": "<for team: the command every merge must pass, when the record shows it; else empty>", "why": "<a few words, in their language>"}}}}

"next" is the one step that carries it out:
- "say": the record makes plain which matter's agent it is for after all: name that matter.
- "start": it is work to be done, or something to find out, that no running work covers: an agent is to begin on it. Name the matter whose folder it belongs in; leave the matter empty when it belongs in none of them.
- "keep": it asks for nothing to be done: a thought, a preference, a remark. It stays kept as said.
- "team": they ask for several agents, a team, to do it between them. Name the matter whose repository the team works in (a team works only in one). "prompt" is the goal for the agent that plans the work and splits it among the others: what is to be made or changed, in the person's language; what the record shows that the planner must know (where it stands, decisions already taken, constraints the person set, what went wrong before); and how the result will be known to be right. Put in it nothing the person did not ask for. "n" is the number they said, else 3.
Between doing and keeping, when in doubt it is "start": the person decides before anything begins.

"blocks" may stay empty. Where a part of the answer is better seen than read, give that part as blocks, in the order they are to be shown, and keep the text short. Every text in a block is plain (no Markdown); "s" is the mark of the source an entry rests on. The kinds:
- {{"kind": "numbers", "items": [{{"label": "…", "value": "…", "note": "…"}}]}}: a few figures that answer the question (6 at most)
- {{"kind": "table", "title": "…", "columns": ["…", "…"], "rows": [["…", "…"]]}}: several things set side by side by the same properties (6 columns, 20 rows at most)
- {{"kind": "timeline", "title": "…", "items": [{{"when": "…", "text": "…", "s": "S2"}}]}}: what happened, in order (20 at most)
- {{"kind": "list", "title": "…", "items": [{{"text": "…", "note": "…", "s": "S1"}}]}}: separate points, such as what is open or what was decided (20 at most)
- {{"kind": "choices", "question": "…", "options": ["…", "…"]}}: when the question could mean several things, or one next question is plainly the one to ask: what the person may ask next, each a whole question in their own words (4 at most)
- {{"kind": "page", "title": "…", "url": "http://…"}}: when what they ask for is to see a web page (the interface of what was built, a running demo, a site) and the material gives its address: that address, exactly as it stands in the material (one at most; never an address the material does not hold)
Give a block only when the material carries every entry of it. None is better than one that is padded."#;

pub const TEAM_HINT: &str = r#"They asked for a team: several agents to do it between them. The step is "team".
"#;

pub const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS matters (id TEXT PRIMARY KEY, kind TEXT NOT NULL, key TEXT NOT NULL, title TEXT NOT NULL DEFAULT '',
    titled INTEGER NOT NULL DEFAULT 0, pos INTEGER NOT NULL DEFAULT 0, made REAL NOT NULL, into_ TEXT, hidden REAL);
CREATE UNIQUE INDEX IF NOT EXISTS matters_key ON matters (kind, key);
CREATE TABLE IF NOT EXISTS went (kept TEXT NOT NULL, seg INTEGER NOT NULL, n INTEGER NOT NULL, matter TEXT NOT NULL DEFAULT '', how TEXT NOT NULL,
    why TEXT NOT NULL DEFAULT '', at REAL, PRIMARY KEY (kept, seg, n));
CREATE INDEX IF NOT EXISTS went_matter ON went (matter, at);
CREATE INDEX IF NOT EXISTS went_at ON went (at);
CREATE TABLE IF NOT EXISTS went_seen (kept TEXT PRIMARY KEY, mark TEXT NOT NULL, at REAL NOT NULL);
CREATE TABLE IF NOT EXISTS ideas (id TEXT PRIMARY KEY, text TEXT NOT NULL, at REAL NOT NULL, matter TEXT NOT NULL DEFAULT '', how TEXT NOT NULL DEFAULT '',
    state TEXT NOT NULL DEFAULT 'open', used TEXT NOT NULL DEFAULT '', closed REAL);
CREATE TABLE IF NOT EXISTS asks (id TEXT PRIMARY KEY, text TEXT NOT NULL, at REAL NOT NULL, kind TEXT NOT NULL, matter TEXT NOT NULL DEFAULT '',
    why TEXT NOT NULL DEFAULT '', state TEXT NOT NULL, final TEXT NOT NULL DEFAULT '', answer TEXT NOT NULL DEFAULT '', sources TEXT NOT NULL DEFAULT '', done REAL);
CREATE TABLE IF NOT EXISTS checks (id TEXT PRIMARY KEY, matter TEXT NOT NULL, at REAL NOT NULL, qs TEXT NOT NULL, done REAL, result TEXT);
CREATE TABLE IF NOT EXISTS products (matter TEXT PRIMARY KEY, url TEXT NOT NULL, at REAL NOT NULL);
CREATE TABLE IF NOT EXISTS pages (matter TEXT NOT NULL, name TEXT NOT NULL DEFAULT '', url TEXT NOT NULL, made REAL NOT NULL, at REAL NOT NULL, by TEXT NOT NULL DEFAULT '',
    ask INTEGER NOT NULL DEFAULT 0, PRIMARY KEY (matter, name));
CREATE TABLE IF NOT EXISTS notes (id TEXT PRIMARY KEY, matter TEXT NOT NULL, url TEXT NOT NULL DEFAULT '', x REAL, y REAL, w INTEGER, h INTEGER, text TEXT NOT NULL, at REAL NOT NULL,
    state TEXT NOT NULL DEFAULT 'open', done REAL);
"#;
