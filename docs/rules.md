# The rules your agents work by

Whether a change is reviewed, by which agent and model and how many times. Whether an agent may use sub-agents, and what
those run on. Which model a new session starts with. The things you find yourself telling every session again.

**Agent → Rules** (`#/rules`) is where they are set, and where you see what is written already in the files your agents
read by themselves, wherever that is. Other ways in: **Settings → Rules for agents**, ⌘K, a project's own menu, and the
link at the head of a workspace.

## Where a rule holds

A rule is set for **everywhere**, for **a workspace** or for **a project**. The nearest place that says something holds: the
project's, else the workspace's, else everywhere's. Each part goes by itself: a project that sets only "at most 1 round"
keeps the reviewer you set for everywhere. A choice left alone says what stands in its place, and where that comes from
("As everywhere: at most 3 rounds").

Two things are taken over whole, because their parts only make sense together: who reviews, and who does it when that one
cannot be run.

## What can be set

| Rule | Choices |
|---|---|
| **Reviews** | *When*: every change before it is merged; only a large or risky one; none unless you ask. *By whom*: Claude Code or Codex, its model and effort, and for Codex with or without Fast. *For one change*: at most 1 to 9 rounds; it is merged as soon as a round finds nothing serious. *If it cannot run*: another agent, or stop and tell you. |
| **Sub-agents** | *When*: as the agent sees fit; only where one does the piece better or for less; none unless you ask. *What they run on*: a model and an effort, for Claude Code's and for Codex's. |
| **New sessions use** | A model and an effort for Claude Code and for Codex. |
| **Other rules** | Your own words, one a line, up to 2,000 characters for each place. The lines of all three places are read together. |
| **Starting sessions** | Whether a session may start another by itself (for everywhere only). |

What you do not set is not said: the agent goes by its own judgment and by its files, as before.

**As agents read it**, the last row, shows the very words a session of that place is told, for Claude Code and for Codex.

## How a rule reaches a session

- **As it begins**, every session is told the rules that hold for it, after everything else Sturnus tells it. They say how
  they stand: what you say in the session goes before them, and they go before what files of instructions, skills and notes
  say of the same thing.
- **While it runs**, a session is told again when they change, or when you put it on another project or in another
  workspace: with its next turn, or after its next tool once the settings have rested for 20 seconds. No session is woken
  for it.
- **By the agent's own settings**, in sessions started from Sturnus: a sub-agent whose definition names no model runs on
  the one you set even if nobody thinks of it, and Codex's own `/review` runs on the reviewer's model. This needs Claude
  Code 2.1.251 for the model and 2.1.315 for the effort, and Codex 0.173. An older one is told in words alone. So is a
  session you open by hand in a terminal, and one for which `launch` in the settings starts a program of your own.
- **The model of new sessions** is given on the command line of what Sturnus starts. What is set for everywhere is also
  written into Claude Code's and Codex's own settings, so that a session you open by hand has it too (Claude Code's effort
  cannot be written there).

A sub-agent whose definition names a model of its own keeps that one: change the definition, on the same page.

A session goes by the project and the workspace Sturnus lists it under, wherever it moves with `cd` meanwhile. One that is
not listed yet goes by where it was started for, else by the folder it was opened in.

At the command line, `amail rules` says what holds for the session that asks (run by hand, for the folder it is run in),
and `amail rules --json` gives it to a script. Sessions can read the rules this way; they cannot set them.

## What is written already

The other half of the page lists what the agents read by themselves:

- the sections of `CLAUDE.md`, `CLAUDE.local.md`, `.claude/rules/*.md`, `AGENTS.md` and `AGENTS.override.md`, in your home
  and in the folders of your workspaces and projects, with the files they import;
- Claude Code's memory of those folders: the notes about you and about how you want things done;
- the definitions of sub-agents (`.claude/agents/*.md`, `.codex/agents/*.toml`), with the model each names;
- skills that name a model for reviews or sub-agents;
- the agents' own settings of these things, such as Codex's `review_model`.

Each is one line, with the place it stands in and who reads it. Pull it open to read it whole. Filter by subject (reviews,
sub-agents, models, tests, …) or search in all of them. For a workspace or a project, what is written further out and
holds there too is folded below.

**Says otherwise** marks what names another model than your rule, for reviews or for sub-agents. A text that names the
right one beside others is not marked ("by X, no longer by Y" is no contradiction). Sessions go by the rule either way, but
an agent that reads two things may ask, or waste a turn; so bring them in line when you have a moment:

- **Change it on the page.** Edit a section or a note, take one out, or choose another model for a sub-agent's definition.
  Sturnus writes only if the file is still what you were shown, follows a link to the real file, and keeps the file as it
  was. Escape leaves the text you are changing without losing what you typed; **Cancel** gives it up. If something else
  changes the file meanwhile, what you typed stays with its section; where Sturnus cannot tell which one that is now, it
  keeps your words, says so, and saves nothing until it can again. **Undo** takes back your last change, and then the one
  before it (the last 30 are kept). A file that lies in a repository says so: the change is yours to commit.
- **Have a session change them.** The button opens the form for a new session with the words for it: your rule, and the
  places that say otherwise, by file and line. You read it and send it.

If nothing is set yet and a file says who reviews, the page offers that as the rule: **Make it the rule**.

A memory whose index is nearly full, or longer than what a session reads of it (200 lines or 25 KB), says so here: what
lies beyond that is known to no session.

The files are read when you open the page, and only on this machine. Text that looks like a password or a key is hidden,
and a piece that holds one can only be changed in its file. Where one of your projects lies in a folder macOS guards
(Documents, Desktop, Downloads, a cloud drive's), macOS asks you once, on the Mac's own screen, whether Sturnus may read
there, as it does for everything else Sturnus shows of that project.

## In the settings

`prefs` in `config.json`, for everywhere (`all`), a workspace (`spaces.<id>`) or a project (`projects.<id>`):

```json
{
  "prefs": {
    "all": {
      "claude": {"model": "opus", "effort": "high"},
      "codex": {"model": "gpt-6.2-sol", "effort": "xhigh"},
      "review": {
        "when": "each",
        "rounds": 3,
        "by": {"kind": "codex", "model": "gpt-6.2-sol", "effort": "xhigh", "fast": false},
        "other": {"kind": "claude", "model": "opus"}
      },
      "subs": {"when": "spare", "claude": {"model": "opus"}},
      "words": "Run the tests before you call it done."
    }
  }
}
```

`review.when` is `each`, `big` or `never`; `review.other` may be `{"kind": "ask"}`: stop and tell me. `subs.when` is `free`,
`spare` or `never`.

`GET /api/rules?of=` answers everything the page shows for one place (`''`, `w:ID`, `p:ID`), `&piece=ID` one piece whole. The
actions are `agents` (`do`: `set`, `review`, `subs`, `words`, with `space` or `project` for a place) and `rules` (`do`: `write`,
`drop`, `field`, `undo`), which answers when the change was made (`at`) and what the file is now (`mark`).
