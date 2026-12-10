# Workflows: how a team works, in one file

A team (see "A team on a matter" in the README) follows a **workflow**. A workflow is one JSON file that puts in one place what would otherwise be said again each time: the instructions of each step (its skills), the model and tools of each step's agent, the rules every agent is told, the limits, and what the workflow asks you for when you use it. It is used by its name: on the matter's team page under **Workflow**, or by a session that reads and writes the files with `amail workflow`.

## Where the files are

| Layer | Folder | Whose |
|---|---|---|
| A project's | `<repository>/.sturnus/teams/` (in its main checkout) | for teams on that repository only; can be committed with the code |
| Your own | `~/.config/sturnus/teams/` | for every project on this machine |
| Shipped | `teams/` beside the program | `build` (the standard way) and `lean` (the same steps, Opus plans and accepts, Sonnet does the pieces) |

Each has `workflows/NAME.json` and `skills/*.md`. Of your own and the shipped ones a name is used once, yours first. Skill files are looked for in your own folder, then in the shipped one; a project's skill files are read only for a workflow that is the project's own.

A project's workflow is the project's word, as its `.claude/settings.json` is: it can tell agents what to do and which tools they may use without asking. So it is used only when it is picked as the project's:

- The team form lists a project's workflows with **this project's** after their names, beside yours and the shipped ones, also where two have the same name. It never picks one of the project's for you.
- A team asked for by a name alone (the bot's draft, a call to the deck that says no layer) gets yours or the shipped one. A `build.json` in a repository does not become the standard way.
- A project's files are read from the repository itself: a file that is a link, or lies under a folder that is one, is not taken. Each folder is opened by its name in the one above, from the repository's folder down, never through a link, so a link put in a folder's place while it is being read leads nowhere either; the page and the team form read them the same way. (Your own folder may be a link, as settings often are.)

Put a team only on a repository you trust.

## The file

```json
{
  "name": "写代码：小步",
  "name_en": "Build: small steps",
  "about": "一句话：这个流程怎么做事",
  "about_en": "One sentence on how it works",

  "skills": {"plan": "plan.md", "piece": "piece.md", "back": "back.md", "accept": "accept.md"},
  "max_pieces": 8,
  "tries": 2,
  "rounds": 1,

  "agent": {"mode": "acceptEdits", "deny": ["WebSearch"]},
  "steps": {
    "plan":   {"model": "opus", "effort": "high"},
    "piece":  {"model": "sonnet", "allow": ["Bash(cargo test:*)"]},
    "accept": {"model": "opus"}
  },

  "rules": [
    "Tests are written before the code they test.",
    "No new dependency without saying why in the commit message."
  ],

  "inputs": [
    {"name": "ticket", "label": "工单", "label_en": "Ticket", "about_en": "Its number or link", "required": true},
    {"name": "style", "label_en": "Style notes", "default": "as the code around it"}
  ],

  "defaults": {"n": 2, "check": "sh scripts/check.sh"},
  "n_max": 4
}
```

| Field | What it says | When it is left out |
|---|---|---|
| `skills` | the instruction file of each step: `plan` (split the goal into pieces), `piece` (do one), `back` (said to a piece's session when its merge or check failed), `accept` (try the result against the goal) | needed |
| `max_pieces`, `tries`, `rounds` | how many pieces a plan may have (1 to 50), how often a piece may come back (1 to 5), how many rounds of fixes after acceptance (0 to 5); whole numbers | 12, 2, 1 |
| `agent` | how the agent of every step is started: `model` (an alias such as `opus`, `sonnet`, or a full name), `effort` (`low`, `medium`, `high`, `xhigh`, `max`), `mode` (`acceptEdits`, `auto`, `dontAsk`, `manual`), `allow` and `deny` (tool rules as Claude Code writes them, such as `Bash(cargo test:*)`) | started as any session is, with the launch words of your settings |
| `steps` | the same keys for one step (`plan`, `piece`, `accept`), over what `agent` says | as `agent` |
| `rules` | lines every agent that begins a step is told, as rules that come before anything else in its instructions that they contradict; at most 30, one line each | none |
| `inputs` | what you are asked for beside the goal, at most 8: `name` (small letters, digits, `_`) is a blank `{{name}}` in the skill files; `label`, `about`, `default`, `required` | none |
| `defaults` | what the form offers for the head count (`n`) and the check command (`check`) | 3, and the check found in the repository |
| `n_max` | the most agents a team on it may have (1 to 8) | 8 |

A skill file is plain text with blanks. The engine fills `{{goal}}`, `{{branch}}`, `{{base}}`, `{{check}}`, `{{jobdir}}`, `{{max_pieces}}`, `{{note}}`, the piece's `{{id}}`, `{{title}}`, `{{brief}}`, `{{piece_branch}}`, and for the later steps `{{pieces}}`, `{{why}}`, `{{output}}`; an input cannot be called by one of these names. The rules go where a skill has `{{rules}}`, or at its end.

Three things a workflow file cannot do: start agents with `bypassPermissions` (who wants that for every session has it in the settings' own launch words); start them in `plan` mode (every step ends by writing its result, which an agent that only plans does not do); and change the steps themselves. Plan, pieces in worktrees of their own, the check before each merge, acceptance: that order and what the deck checks at each step are the engine's and hold for every workflow.

`model`, `effort`, `mode`, `allow` and `deny` are for Claude Code sessions, which a team's agents are for now.

### A workflow's words and your own launch words

A team's agent is started with the launch words of your settings, then the workflow's.

- Where the workflow names a `model`, an `effort` or a `mode`, yours of the same kind is left out for that session. `--dangerously-skip-permissions` is a way of asking: a workflow that gives a `mode` takes its place.
- Where it gives no `mode`, yours stands. A workflow's `deny` rules hold in every mode, Claude Code's bypass included; its `allow` rules do nothing under bypass, where nothing asks anyway.
- A workflow with a `mode`, `allow` or `deny` gives its agents the team's own folder as one more working folder. A step writes its result there (`PLAN.json`, `ACCEPT.json`), outside the worktree it works in; under `acceptEdits` that would otherwise ask.
- Under `dontAsk` whatever is not allowed is refused without a question. Allow what the steps need: `Edit`, `Write`, the commands of your check, `Bash(git add:*)`, `Bash(git commit:*)`.
- The tool rules go to Claude Code as `--settings`. If your launch words carry a `--settings` of their own, a session of such a workflow is not started and the team says so: put yours into a Claude Code settings file.

## Using one

- **On the page.** A matter's team form begins with **Workflow**: one line on what the chosen one settles, pulled open for its rules and how each step's agent is started. Its inputs appear as fields; the head count stops at its `n_max`. A file that is not right is listed with what is wrong with it and cannot be chosen.
- **Through the deck.** `POST /api/matter` with `do: team` takes `workflow` (its name; `build` when left out), `inputs` (an object of name and text), `from` (its layer: `project`, `own` or `shipped`; left out, yours before the shipped one) and `sum`. `GET /api/team?matter=ID` lists what can be chosen for that matter under `flows`, each with its `from` and its `sum`. A team asked for with a `sum` is made only if the file and its skills are still what that sum was given for. The form sends the sum of the workflow as it was when you picked it: if the file is changed while you fill the form in, the page shows the new words when it next reads the files, and the team is not started until you have been told and send again.
- **All of them, to look at.** 情报 → **工作流** (`#/flows`, between 「记住的」 and 「学到的」; the team form has a link 「全部工作流」 beside its choice) lists every workflow of every layer: the shipped ones, yours, and each project's own under the project's title. Each is one line, pulled open for its steps (the agent of each, its model, effort, mode and tools, the skill it is told and what that skill says it is), its rules, its limits, what it asks for, its file and what is wrong with it. `GET /api/flows` gives the same, read and never written, and bounded: at most 100 files of a folder, each read only if it is at most 1 MiB (a larger one is listed as too large to be shown there, which is no fault: the team form reads it whole); a file of a repository is never read through a link. A file with a fault is given by its names, file and faults only; each text at most 2,000 characters (more is cut, with `…`), at most 50 rules and 30 inputs a workflow; the whole answer at most 4 MB, past which the workflows left are listed by their file's name only, unread, saying so; and at most 64 MB of files read for one answer (a workflow's skill files no further than they are found too long together), past which the workflows left are listed by their file's name, unread, saying so. A file whose name holds a line break or another control character, or a character that turns the reading order or shows nothing, is listed with a fault that says its name cannot be shown, unread and without its path; the page shows such characters in any name, id, title or path as �, and copies only a path that has none. A project whose folder of workflows is a link (or lies under one), or cannot be read, is listed with a line that says so. Under 「记住的」 each agent's skill names the workflows that call on it: `/NAME` in a step's skill (after a space, a quote, a bracket or a CJK character; not a path such as `/tmp/x` or `/README.md`), or `Skill(NAME)` among a step's tools. A rule that names a skill does not call it.
- **From a session.** `amail workflow` lists them (`--repo DIR` for another repository than the one you are in), `amail workflow show NAME` says what one settles and asks for, `amail workflow new NAME [--from NAME] [--project]` copies one to change, and `amail workflow check NAME|FILE` says whether a file is right. A session does not start a team: a team spends your allowance on several agents at once, and starting one is yours.

## A team runs as it was begun

A team keeps the workflow's name and what you gave for its inputs; the team's card shows both. From the moment you put it on it also keeps all its file said and the text of each step's instructions as they then were. It runs to its end on that alone: with the models, the tools, the rules, the limits and the instructions it was begun with.

- Whoever changes the file or a skill meanwhile (a project's lie where the team's own agents can write) changes nothing of a team at work. Nor does a file that appears in the repository, or one that is deleted.
- A session of the team that is gone on with later (after the machine restarted, by a word you say to the matter, moved to another group) is started with the workflow's words again: the same model, the same way of asking, the same tools denied.
- If what a team kept can no longer be read, the team fails and says so. It is not started without it.

A team made before 0.45.2 kept nothing: it goes on with its file as it is now, started as any session is. The Python program kept for going back (`reference/`) reads the same record and knows none of this: a team it takes over runs without the workflow's models, tools and rules.

© 2026 Ethan H.B. Zhou
