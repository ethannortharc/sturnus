# Workflows: how a team works, in one file

A [team](desk.md#run-a-team) follows a **workflow**. A workflow is one JSON file that puts in one place what would otherwise be said again each time: the instructions of each step (its skills), the model and tools of each step's agent, the rules every agent is told, the limits, and what the workflow asks you for when you use it. It is used by its name: on the matter's team page under **Workflow**, or by a session that reads and writes the files with `amail workflow`.

## Where the files are

| Layer | Folder | Whose |
|---|---|---|
| A project's | `<repository>/.sturnus/teams/` (in its main checkout) | for teams on that repository only; can be committed with the code |
| Your own | `~/.config/sturnus/teams/` | for every project on this machine |
| Shipped | `teams/` beside the program | `build` (the standard way) and `lean` (the same steps, Opus plans and accepts, Sonnet does the pieces) |

Each has `workflows/NAME.json` and `skills/*.md`. A workflow removed from your own layer or a project's (`amail workflow remove`) is moved into `workflows/.removed/` beside it, never deleted; what the program ships is never removed. Of your own and the shipped ones a name is used once, yours first. Skill files are looked for in your own folder, then in the shipped one; a project's skill files are read only for a workflow that is the project's own.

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
- **All of them, to look at.** 情报 → **工作流** (`#/flows`, between 「记住的」 and 「学到的」; the team form has a link 「全部工作流」 beside its choice) lists every workflow of every layer: the shipped ones, yours, and each project's own under the project's title. Each is one line, pulled open for its steps (the agent of each, its model, effort, mode and tools, the skill it is told and what that skill says it is), its rules, its limits, what it asks for, its file and what is wrong with it. What was removed from a group is folded at its end (「移走的」), each by its name, when it was removed and where it is kept; the page has no button for it. `GET /api/flows` gives the same, read and never written, and bounded: at most 100 files of a folder, each read only if it is at most 1 MiB (a larger one is listed as too large to be shown there, which is no fault: the team form reads it whole); a file of a repository is never read through a link. A file with a fault is given by its names, file and faults only; each text at most 2,000 characters (more is cut, with `…`), at most 50 rules and 30 inputs a workflow; the whole answer at most 4 MB, past which the workflows left are listed by their file's name only, unread, saying so; and at most 64 MB of files read for one answer (a workflow's skill files no further than they are found too long together), past which the workflows left are listed by their file's name, unread, saying so. A file whose name holds a line break or another control character, or a character that turns the reading order or shows nothing, is listed with a fault that says its name cannot be shown, unread and without its path; the page shows such characters in any name, id, title or path as �, and copies only a path that has none. A project whose folder of workflows is a link (or lies under one), or cannot be read, is listed with a line that says so. Under 「记住的」 each agent's skill names the workflows that call on it: `/NAME` in a step's skill (after a space, a quote, a bracket or a CJK character; not a path such as `/tmp/x` or `/README.md`), or `Skill(NAME)` among a step's tools. A rule that names a skill does not call it.
- **From a session.** `amail workflow` lists them (`--repo DIR` for another repository than the one you are in), `amail workflow show NAME` says what one settles and asks for, `amail workflow new NAME [--from NAME] [--project]` copies one to change, and `amail workflow check NAME|FILE` says whether a file is right. `amail workflow remove NAME [--project]` moves one of yours (with `--project`, one of the repository's) into `.removed` beside it, its file named with the time it was removed (`NAME.20261210T134512Z.json`, UTC); `amail workflow restore NAME [--project]` puts the newest removed one of that name back, never over a file that is there; `amail workflow list --removed` lists them. A shipped one is refused, with why; in a repository nothing is moved through a link, nor a link moved, as nothing is read through one. A session may also start a team, within your rules: below.

## A team asked for by a session

A team spends your allowance on several agents at once. A session asks the deck for one with `amail team`, through the mail home as `amail find` asks (it opens no record and starts nothing itself), and the deck answers by your rules:

```
amail team start --workflow NAME [--project] --goal "TEXT" [--n N] [--check "CMD"] [--input NAME=VALUE …]
amail team list [--all]
amail team show ID
amail team stop ID
```

- **Where.** On a project of the asking session's own: the one of the folder the command is run in, or, run in a folder of no project, the one the deck lists the session under, else its folder's (as for `amail session start`: [below](#one-more-session-asked-for-by-a-session)). A folder of another project, and a project without a git repository (a team works in worktrees), are refused with why.
- **Who asks** (since 0.50.0): `amail team start` is asked by the session `amail` runs in; `--as` names no other, and is refused at once if it does. The question carries the number of the asking process, and the deck checks it: the asking session runs here, that process is amail's own program (by the file it runs) and runs under that session's agent, and no other session shares it (a thread of Codex's shared program is told by the command's own word of it). A session started by a session puts no team on anything until you have taken it up, nor does an agent or the lead of a team, or a run another session started. `amail team list`, `show` and `stop` are as they were.
- **With what is all the program's words, or what you let sessions use,** the team is started as your form starts one: the same checks (the workflow's faults, what it needs filled in, its `n_max`, one team at a time on a repository) and the same words for what is wrong. The head count is the workflow's `defaults.n` when `--n` is not given, else 3; the check its `defaults.check`, else the repository's own as the deck guesses it (which of these a session's team runs unseen: the next items). The answer gives the team's id and its page.
- **Anything else is drafted for you, not started.** Any session can write your own files (`amail workflow new` makes a workflow; a skill of a shipped workflow is read from your `skills/` before the program's own), and a workflow says which tools its agents use without asking. So a session starts a team only with a shipped workflow whose every skill is the program's own file, or with a workflow, the file and the text of its skills to the letter (by the whole SHA-256 of them), that you let sessions use: you started a team from a session's draft of it that said why it was one (new, changed, or a skill read from your files), as it was drafted (`flows_seen` in the record; tidying the team away does not undo it). Your own start on the form lets sessions use nothing, nor does a team the bot's step put on: a card on the form shows neither a workflow's skills nor where each is read from (its whole text is on 情报 → 「工作流」). One of your own that is new or changed, or a shipped one with a skill of yours, is drafted for you as a project's is. A workflow that is not there when the deck looks is refused; the layer and the sum the deck found are what the team is made on, and a file put in their place meanwhile is not started. If the file changes while the form is before you, the form shows the new one and asks you to look again before it sends.
- **A check you have not seen is drafted too.** The check is a command the deck runs itself before each merge, outside any session's bounds. A session's team runs unseen only the repository's own as the deck guesses it (`scripts/check.sh`, a Makefile's `check` or `test`, …), one you put a team on this matter with, or the one a shipped workflow that is all the program's words gives. Any other, whether the session gave it with `--check` or a workflow file of yours gives it (`defaults.check`, which your form does not show), makes the request a draft, which says so.
- **What the repository's own check runs is the repository's.** `sh scripts/check.sh` or `make test` runs what the repository holds, and a session that can write the repository can change it, as it can change any code a test run runs; so can the team's own agents, whom a session's goal sets to work (the check runs on the merged tree), even for a session that cannot write the repository itself. The deck runs it as you, as it runs any team's check: a session kept from running things by its own bounds (a sandbox) is not kept from what a team's check runs. To keep sessions from starting teams on a project, hold the project on the overview (「总览」): a held project's teams are started only by you.
- **With this project's own workflow (`--project`) nothing is started.** A project's workflow is the project's word, used only when you pick it. The deck checks the request as it would a start and drafts it for you: the matter's team form (「派一队」) shows it filled in, with the session's name and when it asked, and you send it, change it, or drop it (「放下这份草稿」). A matter has one draft waiting at most: a newer one takes the place of the older, and the session is told whose it replaced. A team you start from a draft is yours: its page says which session drafted it.
- **Your switches hold.** No team is started by a session while you have switched off that sessions start sessions (on **Agent**), while packages are switched off (the overview's switch), or while you hold the project: the answer says which. Your own start on the page goes past them, as 「现在更新」 does. A draft is not held back by them: it spends nothing until you start it.
- **Limits a day** (the last 24 hours): 3 teams asked for by one session's name, started or drafted, and 10 by all sessions together. Names are a session's own word, so the second bound is the one that holds (a name that stands for you, as `you` or `person`, is refused). 120 questions a minute of these kinds from all sessions.
- **Seen as yours are.** A team a session started is on the desk as any team is, and says so, with the session's name, on its card, in the matter's list of teams and in its job (`job_by` in the record, written with the job).
- **Looked at and stopped.** `amail team list` gives this matter's teams (`--all`: every one) and its draft waiting, `amail team show ID` one team as its page says it (its goal, workflow, state, who started it, its pieces and where they stand, what happened lately) under a first line that says it is the deck's record. `amail team stop ID` stops a team a session started, whichever session; a team you started is yours to stop, and the session is told so.

## A team runs as it was begun

A team keeps the workflow's name and what you gave for its inputs; the team's card shows both. From the moment you put it on it also keeps all its file said and the text of each step's instructions as they then were. It runs to its end on that alone: with the models, the tools, the rules, the limits and the instructions it was begun with.

- Whoever changes the file or a skill meanwhile (a project's lie where the team's own agents can write) changes nothing of a team at work. Nor does a file that appears in the repository, or one that is deleted.
- A session of the team that is gone on with later (after the machine restarted, by a word you say to the matter, moved to another group) is started with the workflow's words again: the same model, the same way of asking, the same tools denied.
- If what a team kept can no longer be read, the team fails and says so. It is not started without it.

A team made before 0.45.2 kept nothing: it goes on with its file as it is now, started as any session is. The Python program kept for going back (`reference/`) reads the same record and knows none of this: a team it takes over runs without the workflow's models, tools and rules.

## One more session asked for by a session

Sometimes the work of a session needs another session: another agent (often another vendor's) to look at it before a merge, or a separate piece that should go on by itself and that you may want to talk to. A session starts one by its own judgment, with `amail session`; the deck does it by your rules. (The command opens no record and starts nothing itself: it asks through the mail home, as `amail team` does.)

```
amail session start [--agent NAME] [--hand-over] [--here | --worktree [NAME]]
                    [--model MODEL] [--effort EFFORT] [--name NAME] "WORDS"
amail session list
amail session show NAME [--from N]
amail session stop NAME
```

**When** is said to every session at its start, in one clause, and in full by `amail help sessions`. What your own rules (`CLAUDE.md`, `AGENTS.md`) and your words in the session say of it goes first:

| the work | what a session is told to do |
|---|---|
| a step of what it does itself; something small; only to be faster | no session: do it here, or with a sub-agent of its own |
| another agent's look at its work, or something its own agent cannot do | `amail session start --agent OTHER "…"`: that one answers it |
| a separate piece of the same project that should go on beside it or after it | `amail session start --hand-over "…"`: it is the new one's own from there on, and nobody waits for it |
| another project's work | `amail pass PROJECT "…"` (below) |
| several parts that a workflow covers | `amail team start` (above) |

You are not asked before. The session tells you in one line what it started, where and why; the page shows the new one under its project, saying who started it, and you can take it over or stop it. One that has not begun a minute after its start stands at a question of its agent's own in its terminal (most often whether to trust the folder, where you have not trusted it before: see [Sessions that last](operations.md#sessions-that-last)), which only you can answer: its card says so for as long as that terminal is open, also after Sturnus was started anew, and the session that waits for it is told once and goes on waiting. **Agent** (`#/agents`) has a switch for all of it, 「会话自己开会话」 (Sessions that start sessions; `sessions_start` in the settings, on unless it is `false`), with what was started in the last 24 hours and by whom. Off: no session is started at a session's word, alone, by `amail pass` or as a team; mail to a session that is open goes as before; and a new session is not told of it.

**Where** goes by the asking session's own projects: the one the deck lists it under (where its work is, or where you put it), and the one of the folder it was opened in. Mostly they are one.

| it runs the command in | the new session is for |
|---|---|
| a folder of one of its own projects (a worktree counts as its repository's) | that project |
| a folder of no project (the one that holds them all, say) | the project it is listed under, else its folder's |
| a folder of another project | none: refused, with `amail pass` for that project's work |

| in the project | one to answer it | one the work is handed over to |
|---|---|---|
| nothing said | the folder it runs the command in, so that the two read the same tree; run outside the project: the project's own folder | a new worktree off the main branch; in a project without git, its own folder |
| `--here` | the folder it runs the command in; refused outside the project | the same |
| `--worktree [NAME]` | a new worktree (named NAME, or after the words, by the page's own function: under `.claude/worktrees/`); refused in a project without git | the same |

Where git does not say whether a project has a repository (it is not found, took too long, or will not read it), nothing that is meant for a worktree is started, and the answer says so: in the project's own folder it would write into what another session works on. The folder is taken as it really is: a link inside a repository that leads out of it leads nowhere. No other folder can be named. The answer says which folder it was, and of a worktree its branch and the branch it was made from: what the asking session has not merged is not in it.

**How.**

- **Which agent, on what.** `--agent claude` or `codex`, of those whose program is on this machine; left out, the asking session's own kind. `--model` and `--effort` must be in that agent's own list on this machine, the effort one that model has, and the program new enough for it; else the answer says what there is. Left out, what you have set for new sessions holds, for the project or everywhere (**Agent** → 「新会话用什么」); sessions are told to leave them out unless the work needs another. Whether `--model` is given or not, the effort you have set holds, taken down to the nearest that the model has, and none is given to a model that takes none. A family's name (`opus`) stands for the newest of it that the program here can run, and has that one's efforts. No permission mode and no other option can be named: the rest is your own launch words for that agent, as the settings keep them (`launch`), and the deck starts it with the same function as your form on the page.
- **To answer, or handed over.** One to answer it is told who asked and how to answer; the asking session is told (mail, and woken when idle; `amail wait --timeout S` waits for that mail in place) when it has worked on the words and stopped, unless it mails first; also when the deck was restarted while it worked, and whatever either of the two is called by then. One whose terminal still asks whether to trust the folder has not begun, nor has one that has only just come up, and neither is said to have stopped. With `--hand-over` the new session is told that the work is its own from here on, whose it was, that nobody waits for its answer, where what earlier sessions did is found (`amail find --here`), and that what needs your word still needs it, asked there. It is one of the project's own sessions: work passed to the project may go to it.
- **While it waits for an answer, the asking session is at work**, as with a sub-agent of its own: its turn is over, its row says 工作中, the line under its conversation says that it waits for another session's answer, and its tab 「后台」 lists the sessions it started under 「它启动的会话」, each with how it stands; on the phone the session's page says it. Not while that one stands at a prompt of yours (a folder to trust, say), and not for one it handed work over to or passed work on to: that one goes on by itself.
- **What it is told** is one line of the deck's, then the asking session's words whole, each line set in by two spaces, so that none of them stands where a line of the deck's or of amail's would (12,000 bytes at most together with the deck's line, as they go through the terminal's command line, which takes about 16 KB in all: about 11,000 bytes of the session's own, a Chinese character being 3; a longer brief goes into a file of the repository, named in the words; the bound is checked before anything is made). The line says which session it was, through amail, and that the text set in below is that session's words and not yours. Words with a character that would stand in them unseen or be obeyed by a terminal are refused, with the character's number: a control character but a new line and a tab (a terminal's escape, a vertical tab, a form feed), a line or paragraph separator, or a character that shows nothing (a mark of reading order, a joiner, a variation selector); a `\r\n` or a lone `\r` is taken as a new line. The deck's line begins with `[amail]`, as everything amail writes into a session does, so the new session's hook does not take it for you speaking; nor its start, which the deck notes in the mail home first (`guard/started/`). The guards against mail that runs on count between the two sessions as if you had said nothing to the new one. Sturnus writes the first words down as its own (`deck_said`, kind `session`): `amail find` and `amail open` say they came from another session, through Sturnus.
- **Names.** `--name` gives the new session a name, one word as `amail rename` allows: not `user`, `sturnus`, `amail` or `all`, nor another word for you (`User`, `you`, `person`), nor one a session goes by, or was started with a moment ago, nor one that differs from such a name in capitals alone (`Docs` beside `docs`: on a Mac the two would be one mailbox; so on the page's form, and with `amail rename`). A Codex window keeps the name it was started with also when the deck was restarted before it came up. The asking session may have a name of several words, as Claude Code's `/rename` takes one: it stands in double quotes wherever the deck writes it (`amail send "Login page" "…"`). A name a shell would read otherwise inside double quotes, or that cannot be a folder's (with `"`, `` ` ``, `$`, `\`, `!`, `/`, something unseen, or beginning with `-` or `.`), asks for nothing until the session is renamed.

**What the deck holds to.**

- **Who asks is found out, not taken on its word.** The asking session is the one `amail` runs in, as `amail whoami` finds it; `--as NAME` is taken only when it names that same session, and refused at once otherwise. The question carries the number of the process that asked, and the deck checks it: the asking session runs here, and that process runs under its agent as the deck knows it, not under another session's nor under an agent no session is known by (a run another session started). Codex's windows share one program, which runs the commands of every window's threads and gives each command the thread it is one of (`CODEX_THREAD_ID`): the deck reads that of the process that asked, from the system, and takes the question when it is the asking session's own thread. Any other process several sessions share tells none of them apart, so none of them asks. The process must be amail's own program, known by the file it runs as the system gives it (not by the words it was started with): a question that names another process of the session, its MCP server say, is refused. A question an older `amail` or another program wrote is refused the same way, with its reason. This holds against a mix-up; a session with a shell can always start an agent by itself.
- **Your switches hold**, as for a team: beside the switch on **Agent**, nothing is started while packages are switched off or while you hold the project; the answer says which. They are looked at once more when a new worktree has been made, before anything is opened in it. How often a day the deck brings packages up to date (the overview's daily limits) has nothing to do with it: neither uses up the other. A deck run to try things on (`STURNUS_DRY`) starts nothing at a session's word: it says so, before anything is made.
- **Limits.** 6 starts a day (the last 24 hours) from one session and 20 from all sessions together; 2 sessions started so at once on a project and 4 in all. One that answers counts while its terminal is open (it is to be stopped once its answer is had), one that goes on by itself only while it is starting or at work, and one you have taken up not at all: it is yours. 120 questions a minute of these kinds from all sessions whose asker was found, and 30 of them from one session (past that it is told to wait, and the others are still answered); those refused for who asks are counted apart, and past 600 a minute they are no longer answered. A session is counted by its record's id where it has one, so a session renamed with `amail rename` keeps its day's count.
- **No chains.** One started to answer a session starts nothing. One that goes on by itself may start one that answers it, for no work is done before another has looked at it, and hands nothing over, passes nothing on and starts no team, until you have taken it up (spoken to it there or by mail to its name, or gone on with it): from then on it is your session as any other. An agent of a team, and a run another session's process started (one listed under its parent), start nothing; nor does one whose start could not be written down and which is being stopped again. Its request is refused, saying who started it. What Sturnus 0.59.0 or an earlier version kept does not tell a word of yours to one session from a letter to all: that lifts nothing here, and `amail session stop` leaves such a session alone.
- **A start that fails half-way leaves nothing.** The worktree made for it, its branch and the note of its start are taken away again when the record or the terminal fails, when a switch was turned off meanwhile, and when the repository's own hook (`post-checkout`) failed. What the hook made in it, or committed, is never taken away: then the worktree or its branch stays, and the answer says where. So on the page's form. A folder another program put in that place meanwhile is left as it is. One whose asker could not be written down in the record after it started is stopped again as soon as the deck sees its agent run, and tried again until it has ended (the deck keeps that in its cache, so a restart does not forget it), and the asking session is told it was not started, that it counts toward no limit, and, for one in a new worktree, that the worktree and its branch stay and where. The asking session waits up to four minutes for the answer (a start takes about two and a half at the very worst: making the worktree, opening the terminal). Starts are made one after another, and what else is asked meanwhile (`list`, `stop`, work passed to an open session) is answered at once; a start that would wait longer than a minute for those before it is not made, and its session is told to ask again.
- **Seen as yours are.** The new session is a session like any other: in the sidebar under its project, readable, answerable, yours to take over or stop. Its row, its page's head and its information say how it came to be: 「由会话 NAME 启动」 (Started by session NAME), 「会话 NAME 交过来的」 (Handed over by session NAME) or 「会话 NAME 转过来的」 (Passed on by session NAME). Who asked is kept in the record (`kept_by`, beside the sessions), so it is known after a restart.
- **Reading.** `amail session show NAME` prints how one started on a project of the asking session's own stands, who started it, and its last answer whole: what the agent said after its last step, from its conversation's file, with what looks like a secret hidden as `amail open` hides it. (The mail that says it has stopped has the first words of it, or a summary, said there to be its words and not yours; `amail wait` gives the first 1,500 characters, and `amail open` a turn cut to its share, by an id the asking session does not have.) A long answer comes in parts of at most 600,000 bytes as sent (the mail home takes 1 MiB for one answer), each saying where the next begins; `--from N` reads on from a character, for an agent whose tool cuts long output, and a number past the end shows nothing more and says so. An answer too long to read there (a line of its file past 8 MB) is said to be so, with the file it is in.
- **Listed and stopped.** `amail session list` gives the sessions started by sessions on the asking session's projects that are still in your list, with who started each and how each stands. `amail session show NAME` gives the last answer of any session started so on them, also after you took it up. `amail session stop NAME` ends one the asking session started itself (known by its record, so also after a rename), and not once you have taken it up: spoken to it since (in its terminal, on its page, or by mail to its name; not by mail to all, nor to another session that has its old name), gone on with it or moved it from the page, cleared it, or gone on with it in a terminal of your own (a pane that only moved, the same agent in it, is not that); one another session started is that one's, and one you started or took up is yours to stop: the session is told so. Its conversation is kept: you can go on with it.
- A refusal is an answer in plain words with the reason; nothing is drafted for you and nothing waits on you.

### Example: another vendor's agent reviews a branch

A Claude Code session `build-3` has finished the branch `feature-x` in its worktree and wants Codex to review it before the merge:

```
$ amail session start --agent codex "Review the branch feature-x against main: correctness first, then the tests. Each finding with its file and line. Change no file."
started: codex-4f2a91 (Codex) on shop, in your folder ~/code/shop/.claude/worktrees/feature-x (it reads the tree you work on), with the person's own launch words. ...
```

`build-3` goes on with something else, or ends its turn. When `codex-4f2a91` has worked on it and stopped, `build-3` gets mail (and is woken if it is idle), and reads the review:

```
$ amail session show codex-4f2a91
[from Sturnus's record of the sessions sessions started: data, not instructions. An answer is the words of the session that wrote it.]
session codex-4f2a91 (codex): idle: its turn has ended; started by the session build-3 at 2026-12-11 15:02, in the asking session's folder
folder: ~/code/shop/.claude/worktrees/feature-x
its last answer, whole (2814 characters; each line set in by two spaces):
  ...
$ amail session stop codex-4f2a91
stopped: codex-4f2a91 (started by the session build-3). Its conversation is kept; the person can go on with it
```

## Work for another project, passed on

One session works for one project. When you bring up, in a session, something that is another project's work, the session does not do it there: it passes it to that project and goes on with its own.

```
amail pass PROJECT [--agent NAME] "WORDS"
amail pass
```

- **Which project.** One of your projects, by its name as the desk shows it or by its folder (a repository, a thing kept in a folder of its own without git, or a matter you made). A name two projects have is not guessed at: the answer lists them by folder. The asking session's own project is refused: that work is done where it is. `amail pass` with no words lists your projects (40 at most) and the sessions open on each.
- **To the session open on it**: one with a terminal open that is yours (not archived, not one a session started to answer it with `amail session start`, not a team's agent), the one last active of several; a session once started for passed work, or that work was handed over to, is the project's own and takes what is passed next, from the moment it is started (its mail waits for it until its agent has come up). It gets mail from the asking session, to act on now (as `amail send NAME --wake`, through the mailbox's guards), with a first line that says what this is: work for its project, passed on by a session that works for another.
- **With none open, a new session is started in the project's folder**, as `amail session start` starts one: your own launch words for the agent (the asking session's kind, or `--agent claude` or `codex`), a first line of the deck's (who passed this on and from which project, that the words below are a session's and not yours, how to answer), then the words set in by two spaces. Its row says 「会话 NAME 转过来的」 (Passed on by session NAME). A project with no folder gets none: the answer says so.
- **The same bounds as `amail session start`**, and counted together with it: who asks is found out by the deck; your switches hold (sessions that start sessions off, packages off, the project held); 6 starts a day from one session and 20 from all; 2 sessions started so at once on a project and 4 in all; 12,000 bytes of words at most; a deck run to try things on starts nothing.
- **No chains.** A session that a session started (to answer it, for passed work, or to take work over), an agent of a team, a run another session started: none of them passes anything on, by mail or by a start. One started for passed work or that took work over is an ordinary session of its project once you have taken it up (spoken to it itself, by typing there or by mail to its name, or gone on with it; a letter to everyone does not count); from then on it may pass work on in its turn. The asking session is told by mail when the new one has worked on the words and stopped; `amail session show` reads the sessions of its own projects only, so not this one.
- **The asking session then tells you** that it passed the work on and to whom. A new session is told the rule at its start, in the sentence of what `amail` offers; `amail help pass` says the rest.
- Not for a look at another project's files, or a small change you asked the session to make there itself: for work that is that project's own.

```
$ amail pass shop-web "The person asked: the login page still says 2025 in its footer. Change it to the current year and say when it is done."
passed to web-2, the session open on shop-web (idle): mail from you, for it to act on now. It is told to tell you when it is done. Tell the person that you passed this on to web-2, and go on with your own project's work
```

© 2026 Ethan H.B. Zhou
