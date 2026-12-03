# Sturnus installation and operations

[← README](../README.md) · [中文 README](../README.zh-CN.md)

Commands below run from the repository root.

## Install

Either clone it:

```sh
git clone https://github.com/ethannortharc/sturnus && cd sturnus && ./sturnus install
```

or take the newest release ([Releases](https://github.com/ethannortharc/sturnus/releases)), unpack it and run `./sturnus install` in its folder.

- `./sturnus install` — installs into `~/.local/share/sturnus`. It adds:
  - `~/.local/bin/sturnus` and `~/.local/bin/amail`,
  - amail's hooks for Claude Code, Codex and Cursor,
  - `amail statusline` in front of Claude Code's status line command, when you have one (see [The account a session runs on](#the-account-a-session-runs-on)),
  - the Zellij plugin,
  - a user service on http://127.0.0.1:7788 that starts at login: systemd on Linux (`systemctl --user status sturnus`), launchd on macOS (`~/Library/LaunchAgents/com.giomni.sturnus.plist`, log in `~/Library/Logs/sturnus.log`),
  - with Tailscale, https://\<machine\>.\<tailnet\>.ts.net:7443 (see below).
- `sturnus token [--rotate]` — the sign-in token. Every browser needs it once, then stays signed in for 30 days. `--rotate` makes a new token and signs every browser out.
- `sturnus status` — the version, the service, and every address it is on.
- `sturnus upgrade` — the newest version, on Linux and macOS alike. Installed from a clone, it pulls the clone (fast-forward only) and installs it when its VERSION is newer; installed from a release, it takes the newest release on GitHub (checked against its sha256). Three versions are kept, and a new one must pass its own check before it takes over. `--force` installs again, `--release` takes the release even with a clone.
- `sturnus uninstall [--purge]` — takes all of it out again (`--purge`: its settings, caches and mail too).
- `amail help` — the mailbox the sessions use.

An agentdeck install (this app's name before) is taken over by the first `./sturnus install`: its settings, sign-in token, keys and caches move over, and its service and folder are removed.

## From another computer

With Tailscale, the deck is also on this machine's tailnet, for your own Tailscale devices only (each peer is checked with `tailscale whois`; devices shared into your tailnet are turned away), and still asks for the token:

- **https://\<machine\>.\<tailnet\>.ts.net:7443** — through `tailscale serve`, with Tailscale's certificate for the machine's name. It needs HTTPS turned on for the tailnet (admin console → DNS → HTTPS certificates). On Linux, `tailscale serve` also needs `sudo tailscale set --operator=$USER` once. A certificate is only issued for the name, so a bare 100.x address cannot have HTTPS.
- http://\<machine\>:7788 and http://\<100.x address\>:7788 — the deck listening on the Tailscale address itself (the traffic is WireGuard-encrypted all the same).

Set `"tailnet": false` in the config to stay on 127.0.0.1. Its terminal in the page (xterm.js in `web/vendor`, MIT) is a Zellij or tmux client run by the deck in a pseudo-terminal, behind the same sign-in; a tmux one is a session grouped with the agent's, gone when the page closes.

## Zellij's open files

Every client of a Zellij session (each terminal attached to it, the page's terminal too) loads its own copy of each tab's tab bar and status bar, and each copy holds a few files open: about 58 more files per client for a session of 7 tabs. A Zellij server that runs out of files dies, and every pane in it ends. macOS lets a server started from a terminal or an ssh login hold 256 (Linux usually 1024), which 7 tabs reach at the fourth client.

So the page does not open its terminal, or a new tab in a Zellij session, when that would take the server past its limit, and says why. macOS does not tell one process another's limit, so there the deck takes it as 256 unless the server already holds more.

To give Zellij more room, raise the limit in the shell it is started from, e.g. `ulimit -n 10240` in `~/.zshenv`, then start the Zellij session again: a running server keeps the limit it started with. On macOS, also set `zellij_max_files` to that number in the config, so the deck knows. A service does not read `~/.zshenv`, so the deck raises its own limit to that number before it starts a new Zellij session from the page, and that session has the same room.

## Sessions that last

A session is kept apart from the terminal it runs in and from the agent's own conversation: `~/.local/state/sturnus/sessions.db` (SQLite; `STURNUS_SESSIONS` points elsewhere, and without it the file sits beside the tasks') holds the workspaces and their folders, each session with the conversations and terminals it has had, a copy of what was said (what search reads), and what is set by the clock. Upgrades and a plain `sturnus uninstall` leave it alone; only `--purge` removes it. The agents' own conversation files are never written or deleted. A record that cannot be read as a database is set aside as `sessions.db.broken-<time>` and a new one begun.

- `sturnus ls [--all]` lists the sessions (`--all`: the archived too); `sturnus open NUMBER|TITLE` takes the terminal it is run in to that session: it switches inside the same Zellij or tmux, attaches from a plain terminal, and gives a stopped session a new terminal first.
- How a new terminal is opened is one setting, `terminal` in the config (Settings → Terminals): `zellij-tab` (a tab in the workspace's Zellij session), `tmux-window` (a window in the workspace's tmux session) or `tmux-own` (a tmux session of its own for each). Changing it moves nothing: it is used the next time a session is given a terminal.
- A terminal sturnus opens carries `STURNUS_SESSION` (the session it is for) and `STURNUS_NEW` (a mark for that one start). Both are inherited by whatever runs there, so only the first process seen with a mark is taken for its session; an agent started by hand in the same terminal later is a session of its own.
- Codex's sub-agent threads (one that another thread spawned, a review, its guardian check) each fire a session's hooks. They are told apart by the first line of their conversation file (`source.subagent`, `parent_thread_id`) and shown with the thread that started them, never as sessions of their own; one whose file names no parent goes with the person's thread in the same folder that stirred last, and one with no such thread is not shown. Records made of such threads by an earlier version are taken out of the session record (Codex's files are not touched). The desktop app's helper processes (`codex … exec-server`, `app-server`) are not windows.
- A run of Claude Code's with no window (`claude -p`: a script's, another program's call) is no session. Claude Code lists such a run among its live sessions (`~/.claude/sessions/<pid>.json`) as `interactive`, like a window; what tells them apart is how it was entered (`entrypoint`: `cli` at a terminal, `claude-desktop`, and `sdk-cli` and the other `sdk-…` for a run a program made). Only a person's own are sessions; a run is shown only under the session that started it. Records an earlier version made of such runs (stopped sessions called after their folder, like `organizer-work-3f`, in no workspace) are taken out when the service starts and every ten minutes after: one whose conversation file says it was a run, or one that kept no conversation at all, with no title you gave it, not put in a workspace by you, not pinned and not running. The same pass takes out a window that was opened and shut with nothing said in it: Claude Code names a conversation's file when it starts and writes it at the first word, so such a record has a file named and none on disk. It is told from a conversation whose file has gone since by having left nothing at all (no title, no line of what it did, nothing copied into the record); one you started from the page is kept.
- A workspace is made by itself in one case: a session of yours runs in a folder no workspace covers, and the folder of projects it is in is called `workspace` or holds two git repositories or more (not a temporary folder, and not one that lies in or around a folder some workspace has, an archived one too). It gets that one folder and the folder's name (the name of the folder above for one called `workspace`). A workspace you delete, or a folder you take out of one, is remembered in the record (`meta`, `space-off:<key>`) and not made again; add it by hand to have it back.
- The copy of a conversation leaves out what the harness wrote in your place: the summary Claude Code makes for the agent when the conversation has grown long is one line where it was done, its notes to the agent (a picture's size, a skill's text) are left out, a step you stopped is one line, and what you pasted is kept without the marks around it; your answers to Codex's questions read as answers. Copies made before are made again from the agents' files after an upgrade, a few each pass; one whose file is gone, or is now shorter than it was when the copy was made, stays as it was.
- The Codex desktop app also starts short threads of its own beside your conversations (through its `app-server`); they keep no conversation file, so their hooks name none (`transcript_path` is null) and there is none under `~/.codex/sessions`. Such a thread is no session: it is not listed and no record is made of it. Records an earlier version made of them (shown as stopped sessions called `codex-xxxxxx`, with no conversation) are taken out once the service starts on 0.23.10: only one with no file ever named, none on disk, nothing copied into the record, no title you gave it, not pinned and not running.
- Newer Codex versions run every window's threads in one shared service on the machine (`codex app-server`, started by the first window and kept running). Its hooks and the commands its threads run have that service's environment, which is the one of whoever started it first, not the window's. So for Codex, amail takes no name from `AMAIL_NAME` there (a thread is known by its id), and the page knows a window by its own process: a window it started is that session's by the `STURNUS_NEW` mark the window carries, and its conversation is the file Codex began as it opened, whether or not a hook has named the thread.
- A Codex window whose hooks say nothing here is still shown, with its conversation and its terminal; the page then goes by the conversation file alone, so it is not told when the window stops at a prompt, and mail does not reach it. The session's page says so above the place for your words, with the reason it can tell. One reason it can tell: the shared service was started where `AMAIL_HOME` named another mailbox (a second instance tried out, a test), so every thread reports there. `sturnus status` says so too. `codex app-server daemon restart`, run in a plain terminal, starts the service anew with that terminal's environment; Codex sessions at work are interrupted, and go on with `codex resume` or **Go on**.
- A session's own worktree is `<repository>/.claude/worktrees/<name>` on a branch of the same name, off the main branch. Merging it back from the page is a fast-forward only, from a clean worktree of a stopped session, while the main checkout is on the main branch; files git ignores in it are listed and need a second yes.
- A session nobody has used for `rest_days` days (config; 7 unless set, 0 for never; Settings → Terminals) has its terminal closed: its agent quits and frees its memory and pane, the session stays, stopped, and goes on in a new terminal when taken up again. Only one that is idle with no prompt open, not pinned, with nobody looking at its pane, whose process is the deck's to end and whose conversation is on disk to resume. The look happens every `STURNUS_REST_EVERY` seconds (600).
- A session that runs outside Zellij and tmux (a plain terminal window, the Codex desktop app) has no pane for the page to open. Its Terminal tab says so and offers to bring it here: its process is ended first when the deck can end it, then a terminal of the deck's own resumes the same conversation (`kept` action, `do: take`).
- A session the clock started is stopped once it has rested half an hour (`STURNUS_PLAN_REST`, seconds), unless someone has spoken in it or pinned it.
- What was said in a session is copied into `sessions.db` from the agents' conversation files as they grow, so it outlasts them. The page reads the last 200 items of that copy and more on asking (`/api/transcript?kept=ID&n=COUNT`, which also says whether there is `more` before them). A long file first met is read from its last six megabytes; when the page is asked for what came before, the file is read whole, once. Each copy says which reading made it; after an upgrade that reads more out of the files (0.23.6: the words sent to a Claude Code session while it worked, which it keeps as lines of their own kind), the service makes the older copies again from the files in the background, a few each quarter minute, and a file that is gone or holds less than its copy leaves the copy as it is.
- Pictures in a conversation are not copied wholesale. Each kept item says where its pictures lie in the agent's conversation file (path, offset and length of the base64, a digest, the type and size read from its first bytes), and the page asks for one by `/api/pic?kept=ID&seg=N&n=N&i=N&h=DIGEST`; the service reads it from the file, checks the digest, and answers only PNG, JPEG, GIF or WebP. A picture the person sent is also written to `pics/<session id>/` beside `sessions.db`, so it outlasts the agent's file; it goes when the session is deleted for good. What a step showed the agent stays only in the agent's file: once that file is gone or written anew, the page says the picture is no longer there. After the upgrade to 0.23.9 the service makes its copies of earlier conversations again in the background, to find the pictures in them.
- Words for a session go into its terminal whether it is at work or not: Claude Code, Codex and Cursor take words in the middle of a turn. They are refused only while it sits at a permission or choice prompt (they would answer it), and go to its mailbox when it is in no pane.

## The account a session runs on

A session's head shows a ring beside the model, and its side panel a section **Account and limits**: who the agent is signed in as, the plan, how much of each window of the account's limits is used and when it starts anew, and the agent's version. Nothing is asked of any account service; it is read on this machine:

| | Claude Code | Codex |
|---|---|---|
| Who, and the plan | `~/.claude.json` (`oauthAccount`), the tier also from `~/.claude/.credentials.json`; with `CLAUDE_CONFIG_DIR`, the same files in that folder | the id token in `~/.codex/auth.json` (`$CODEX_HOME`) |
| The limits | what its status line was last told (`rate_limits`: `five_hour`, `seven_day`), noted in `$AMAIL_HOME/limits/claude-<sign-in>.json`. Every session of a sign-in notes there, and an idle one was told long ago: within one window a lower figure is taken only from the session heard from most lately, and a window that has ended or began before the noted one is not taken | the newest `rate_limits` in the conversation files last written to: Codex writes it with every answer |
| The version | each answer in the conversation file says it | the first line of the conversation file |

- **Claude Code gives its limits to its status line only**, and writes them nowhere. So `./sturnus install` (through `amail install`) puts `amail statusline` in front of the `statusLine` command in `~/.claude/settings.json`: at each redraw it notes the limits, then becomes your command, with the same input, so your status line shows what it showed, with its own exit code. `sturnus uninstall` puts the command back as it was. With no status line set, nothing is added, and the page says the limits cannot be read; to have them, set the `statusLine` command to `amail statusline`, which then is a small status line of its own (the model and the limits).
- The limits are the account's, not a session's: any Claude Code session that redraws its status line brings them up to date. With none running, the last word stays, with its age. A window whose time has come has started anew and is left out until it is heard of again. Codex's are as fresh as its last answer on this machine.
- An account shows the windows it has: a Codex plan may have only the weekly one.
- The version installed is asked of `claude --version` and `codex --version` every half hour. A session keeps the version it was started with until it is started again, and the page says so when a newer one is installed.
- Each machine shows its own sign-ins. A Claude Code session started with another `CLAUDE_CONFIG_DIR` shows that folder's account.

## Tasks

Sessions come and go; a project's tasks stay. They are kept in `~/.local/state/sturnus/tasks.db` (SQLite; `STURNUS_TASKS` points elsewhere), which upgrades and a plain `sturnus uninstall` leave alone; only `--purge` removes it.

A task is `todo`, `doing`, `waiting` (on the person), `backlog` (put aside: nobody is on it and it waits on nobody), `done` or `dropped`, and may be archived whatever its state: an archived task is in no list but the archive's own and the search, and comes out again when a session or the person takes it up. Once an hour the service tidies (config `task_days`, days; 0 switches a rule off): `needs` 7 — a task waiting on the person with no session left on it is put aside; `doing` 14 — so is one under way with no session; `closed` 7 — an ended one is archived; `backlog` 30 — one put aside is archived. A state the person set is never changed by this, and a summary never touches an archived task.

Three write to them, through one set of rules:

- **The sessions**, as they work: `amail task add`, `start`, `update`, `done`, `drop`, `leave`. A sandbox that cannot write to the store (Codex's, Cursor's) leaves its change in amail's folder, and the service applies it.
- **The assistant**, from each session's report, and once more when a session ends. It updates a task by its id or adds a new one. When a list has changed and holds six or more, it also merges what was written twice and closes what says it is finished, at most every six hours per list.
- **You**, on the page: add, edit, change state, link a session, delete.

So they do not undo each other: the assistant leaves any field you wrote, until a session updates that field; it changes no field, and replaces no decision, that a session or you have written since the conversation it read; it does not reopen an ended task, make again one that was ended or deleted, or link back a session you unlinked. Only you delete: a session drops a task, which stays findable. If the store cannot be written when you make a change, the page says so and nothing is saved; a session's change waits in amail's folder instead.

A session on several tasks counts as being on the one it touched last, so the others do not show as under way with it.

The store stays small. What is said again replaces what was there: one decision per topic, at most 12 decisions, 8 results and 20 log lines per task. A task ended over 30 days ago shrinks to its title, its last word and 3 results. A list keeps its newest 500 ended tasks. Deleted ones are gone for good after 60 days.

A new session is told how to use `amail task` and, when its project has open ones, up to five of them.

## Matters

What the desk, a matter's page and its board show is kept and counted by `matters.py`, in the same file as the sessions (`sessions.db`). It adds five tables and changes none of the others:

- `matters`: one row a matter: `kind` `repo` (its `key` is the repository's folder), `talk` (a session's id) or `hand` (one you named); its name if you gave it one, its place (`pos`, taken when it is first met and kept), `into_` when you merged it into another, `hidden` when you took it off the desk.
- `went`: where each word of yours went: `(kept, seg, n)` points at the word in `said`, `matter`, and `how` it is known. This is an index: all of it but the rows with `how = said` (your own placing) is made again from the record whenever a session's record has grown.
- `went_seen`: how far each session was gone through.
- `ideas`: what you threw in at the line and named no matter.
- `asks`: what the bot made of such words: a judging with where the words went in the end, or a question with its answer and sources.

**Where a word goes** is the first of these that holds: you put it there (`said`); the steps of its turn touched files of a repository, the one touched most (`steps`; a path of yours in the word itself counts three times); the word before it in the session went there and this turn touched none (`carry`); the session was opened inside a repository (`home`); the first repository the session went on to work in (`lead`); none ever: the session itself is the matter (`talk`). A file a step names by a path from where the session works (the file tools, a patch's file lines) counts for the repository that folder is in. A repository is found by walking up from a path to a `.git`; a worktree leads to the checkout it belongs to (its `.git` file is believed only when the record it names is there and names that folder back), a repository inside another one's tree (a build's own) to the outer one unless that is a workspace's folder. Only paths under your home folder or a workspace's folder are looked at, and none under a dot folder of your home or in a temporary folder: a session opened in a temporary folder is a trial: its words lead nowhere and it works on no matter. Your own placing is kept by what the word says and when, not by its number, so it stays with its word when a conversation is read again from further back. A word with no time of its own (Cursor's) takes that of the word before it.

**A matter's way** has five stages. A task kept for its repository stands where its status says (backlog: not begun; to do, waiting: waiting; doing: under way; done: done). The repository's last three tags are releases. What is done is *not released* only while the main branch has commits since the last tag on it (tags made on other branches do not count): those commits are one part, and a task closed after that tag is another. Tags and branches are handed to git by their full names after `--end-of-options`, and one whose name is not plain (a clone can bring a tag called `--output=…`) is left out; a commit is opened by its whole hash only. A repository that never had a tag has no released stage. Its state is read from git at most once in two minutes.

**How a matter stands** comes from its sessions, those whose last word went to it: at a prompt of its own (waits on you), working (moves), replied and not read (just done), else still. Nothing here is a model's reading. A word of yours is *done* when its turn ended on an answer, *broken off* when work began and no answer ended it.

**Words for a matter** (the line, `do: say`) go to one session: the one running for it, typed as on its own page (never one stopped at a prompt, an archived one, or a trial); with none running, the last one whose folder is still there goes on with them; with none, a new one begins in the matter's folder. Before choosing, everything said up to that moment is gone through, and one sending runs at a time. Something thrown in is kept whole, up to 20,000 characters; a longer one is refused, not cut.

**The bot** reads what is said at the line and names no matter (`do: tell`). One call to the summary model with the matters (name, how each stands, what you last said in it) and where your earlier judged words went in the end; its answer is taken only as far as it is safe: a matter must be one of those listed, and without one the words are never sent. Words longer than 4,000 characters are not read (a model would judge them by their beginning) and are kept; so are all such words when the summary model's source is one that runs with tools (Pi, Codex): only Claude Code as called here, or a plain model address, is given your words or the record. Words that are nothing but a page's own name open that page with no model asked (`CARD_RE`: the whole of the words must be a lead-in that only asks, such as "show me" or 「打开」, and a name out of `CARD_WORDS`; with one matter's name beside it, taken out whole, for a card a matter has). Nothing is cut out of the middle of the words, and one word more makes them words like any other. This is looked for only at the bot's line: words said on a matter's own page, or sent to a matter the person picked, are typed into its session whatever they are (「同步」 answers an agent's question too); words the page sends to a matter only because they name it say so (`named`), and are that matter's page when they are its name and no more. Other words that ask to look at something are answered by the model with a card's name out of a fixed list (`CARDS`: a matter's brief, board or sync; what was said; a report by span; what is remembered; the back's organisation; the desk; the sessions), with the matter when one is named (a brief needs one; the board with none is that of the matter last looked at, aligning with none is on the matter most due; a page that is no matter's is given none): the page opens that page, which fills itself from the record, and no second call is made. A card that is none of the list, or a matter's card with no matter, becomes a question. Words for a matter are *not* sent by the deck: the page is told the matter and the reason, shows them, and sends them itself after six seconds (`do: say` with `judged`), unless you change the matter, keep them (`do: idea`) or cancel (`do: unsay`). The strip's clock runs only while it is in front of you: on a page that has the line, in a window that is shown and has the focus, with neither the pointer nor the keyboard on it; one strip at a time, and "keep it" picked at the line is kept without any reading. A judging is acted on once: the deck takes it in hand before anything is sent or kept, refuses a second try, another's words under its id, or one already cancelled, and gives it back when the sending fails. Judged words that never went (the page was closed) stay listed on the desk and under Said until you settle them. Each outcome is noted in the table `asks`, and the last eight (those you changed first) go into the next reading. A question is answered by the assistant's model from material the deck gathers, about 14,000 characters at most: the turns in which the reading's search words occur (within the days it named), the day reports of those days, and the tasks of the matter in question or those that moved last; every piece carries a mark, the answer names the marks it rests on, and only those that were handed to it are kept as its sources (`GET /api/ask?id=`). The page links an answer to its sources only: an address the model wrote out is shown as text. A question being answered when the deck stops is marked as having no answer at the next start. A reading that fails keeps the words as an idea and says so. Both calls send what they are given to the model's provider, as summaries do.

**A sync** (`GET /api/sync?id=`) is counted throughout. It tells what happened in a matter since it was last gone through (`meta` `sync:<matter>`; the first time, the last seven days): every number is how many there are, each list the latest of them. Commits and tags, whose times are whole seconds, are taken up to the second before the reading, and the next sync begins at this one's reading, so that none is missed and none told twice; commits are looked at one by one (git's `--since` stops at the first older commit, and one made with a clock set back would hide the newer ones under it). The main branch is `main` or `master`, else the branch the origin calls its head, else the one checked out; the release it stands on is the tag nearest to its head, not the tag made last.

It asks up to five questions, each only where the record has one answer: whether what is done is released (asked where the main branch stands on a release; read from git at that moment, not from the two-minute reading the desk keeps); who made the latest decision made for you and the latest you made yourself (within fourteen days; not one the record puts down to neither side, nor one it has as decided by both: who decided is what the summary read from the session, and amail keeps a side that was not named as not known); which of three parts is still open (one open, two done lately, three that read differently); and whether a session of it is stopped at a prompt. The questions are kept as they were shown (table `checks`, with what the record answered then) and the page is sent them without the answers and without anything an answer could be read off. `do: check` takes the check's id and your answers: each is set against what was kept, after a look whether the record still gives that answer; one it no longer gives has *moved*, is said to have, and is not counted. A check is answered once: handed in again, it gives what it gave. A page opened again within the same sync shows that outcome; a page opened anew before any answer gets questions made anew. `do: synced` takes the time of the reading the page shows (`at`) and sets it as the time the next sync counts from, so that what came between that reading and the click is not passed over; it never moves back.

**Remembered** (`GET /api/mem`) reads, and writes nothing but for one action: memory files under `~/.claude/projects/<folder>/memory/*.md` (their front matter: `name`, `description`, `type`, `originSessionId`; records of temporary folders are left out), the `## ` sections of `~/.claude/CLAUDE.md` and `~/.codex/AGENTS.md`, `SKILL.md` files under `~/.claude/skills`, `~/.codex/skills` and each matter's `.claude/skills`, the tasks' decisions, the outcomes in `asks`, and the steps of the last thirty days counted by tool. Putting a memory aside (`do: rule`, with `on` false) keeps the lines of that folder's `MEMORY.md` that are this file's in `.aside.json` beside it, takes them out of the index, and renames `x.md` to `x.md.off`; putting it back renames it and adds the lines to the index as it then is. It is done one at a time and only to a plain file in a real folder under Claude Code's `projects` (no link is followed, the index itself cannot be named, nothing that stands under the other name is written over, and every other line of the index stays as it was, to the byte). `do: forget` deletes one learned outcome.

The pages read `GET /api/desk`, `/api/matter?id=`, `/api/matter/part?id=&p=`, `/api/matter/turn?kept=&seg=&n=`, `/api/matter/commit?id=&h=`, `/api/words?since=` and `/api/model`; what you change goes through `POST /api/matter` (`do`: `say`, `idea`, `idea_set`, `add`, `move`, `set`).

## Briefings

The reports of days, weeks, months and years are kept in the lasting record beside the sessions (`sessions.db`, table `reviews`), one row a span: `2026-11-28`, `2026-W48` (ISO weeks, Monday first), `2026-11`, `2026`.

**What a report is read from.** A day: what you said and each turn's last answer, by session, from the record's copy of the conversations (`said`), with the tasks ended or touched that day. That text is kept under 60,000 characters: long answers are cut to their beginning and end first, then the long sessions to their first and last turns. A week and a month: the reports of their days. A year: the reports of its months. The numbers above a report are counted from the record.

**When one is written.** A day begins at 04:00 local time. Ten minutes after a span is over its report is written, the days first and the latest first, then the weeks, months and years, at most one every thirty seconds and only when no session waits for its summary (or when ten minutes passed without a report getting its turn). Days from before this version are caught up on the same way, one call each, and no more than `review.per_day` reports (60) are written unasked in a day and a night. A report that is opened and not there is written at once, the parts it is read from first, each of them once; one whose time still runs is written again when it is opened two hours later and more was said. A call that fails is tried again after ten minutes, forty, then some hours, four times in all, and that count is kept for a week across restarts; **Write again** on the page asks once more. With `review.on` false nothing is written unasked: only what you open.

**The look outside.** Made once for the week that has just ended, after its report; for another week, **Look now** on its page. Two calls. First the briefing model, with no tools, lists up to six subjects, each of a kind from your list, with one to three search words. Then what names something of yours is taken out: a search word is dropped, a subject is not asked. The names are your workspaces, every folder on the way to where a session ran and the git repositories right in those folders (the projects), your login and the machine's name; names shorter than four letters, and ordinary words (a short list, and the system's word list where there is one), are not counted, so a workspace called `software` stops nothing. This is a guard on names, not on meaning: a subject still says what kind of thing you work on. Last the same model is run with `--tools WebSearch --allowedTools WebSearch --setting-sources ''` in a temporary folder, given the subjects and nothing of the report; the words it then searches for are its own. Only Claude Code can be run with the web search alone; with another source as the briefing model there is no look outside. What is found is kept with the week's report; links that are not web addresses are dropped.

`sturnus review [day|week|month|year] [KEY | -N] [--make] [--look] [--json]` prints a report: the last finished one, the one named, or the one N back. `--make` writes it now, `--look` adds a week's look outside.

## Settings

`~/.config/sturnus/config.json`:

- `port`, `host`;
- `tailnet` (false: not on the Tailscale address);
- `https_port` (7443);
- `pane_titles`;
- `zellij_max_files` (macOS: the open-file limit your Zellij sessions start with, once you have raised it);
- `workspaces`: the folders of projects. Without it, a workspace is found on its own: a folder called `workspace` as soon as an agent runs in it or below it, the folder above each git repository a session works in, or a folder holding two git repositories or more;
- `releases`: the GitHub repository `sturnus upgrade` takes releases from (default `ethannortharc/sturnus`);
- `work_lang`: `"zh"` (default) or `"en"` for generated summaries, reports, assistant replies, and drafts;
- `models.summary`, `models.assist` and `models.report`: separate model configurations for background summaries, interactive assistance, and the reports of days, weeks, months and years (without one of its own, `report` is the assistant's when you chose one, else Claude Sonnet);
- `review`: `on` (false: reports are written only when opened), `look` (false: no look outside for a week), `per_day` (how many reports are written unasked in a day and a night at most: 60), `flows` (what the look outside looks for: a list of `{id, name, ask, on}` in place of the usual four);
- `voice`: optional speech-to-text provider settings.

The easiest way to configure models is **Settings → Assistant & models**. Each role supports `claude`, `codex`, `pi`, or an OpenAI-compatible `api`. Defaults are Claude Haiku for summaries and Claude Sonnet for the assistant and the reports, using the installed CLI and its authentication.

For example, to use a compatible API for summaries while keeping Claude for the assistant:

```json
{
  "workspaces": ["~/projects"],
  "work_lang": "en",
  "models": {
    "summary": {
      "source": "api",
      "url": "https://your-model-service.example/v1",
      "model": "your-model-name",
      "key_env": "STURNUS_MODEL_KEY"
    },
    "assist": { "source": "claude", "model": "sonnet" }
  }
}
```

Replace the example endpoint and model. If using `key_env`, make that variable available to the user service; a variable exported only in an interactive shell may not reach launchd or systemd. Alternatively, save the key through Settings. Keys are stored separately in `secrets.json` beside the config; Sturnus creates this file with mode `600`. Legacy `summarizer.api` is used only when `models.summary` is absent. Use the model-role settings for new configurations.

**Settings → Display** controls the browser's English/Chinese interface, theme, page colors (warm grey by default, cool grey, or a frame that stays dark), workspace marks, and pane titles. Interface language is saved in the browser; `work_lang` controls future model-generated content separately.

### Data sent to providers

The dashboard and its state live on this machine. Model features send relevant session excerpts and context to the selected CLI or API provider. A day's report sends up to 60,000 characters of that day's conversations to the briefing model. A week's look outside sends search words to the web search of that model's provider (see [Looking back](#looking-back)). A local dashboard does not imply local model processing. Optional voice input sends recordings to the selected transcription provider (Soniox, ElevenLabs, AssemblyAI, or an OpenAI-compatible service). Voice capture needs browser microphone permission and HTTPS, except on localhost.

## Trying a change

A second instance can run beside the installed one: `STURNUS_CONF`, `STURNUS_CACHE`, `STURNUS_TASKS` and `AMAIL_HOME` point it at its own settings (with another `port`), caches, tasks (and, beside them, its record of sessions) and mail. `STURNUS_ADDONS` gives it its own [add-ons](addons.md). One that opens Zellij terminals also needs its own `ZELLIJ_SOCKET_DIR`, and one that opens tmux terminals its own `TMUX_TMPDIR`, set before it starts: otherwise its test sessions land among the real ones. `STURNUS_DRY=1` suppresses typing into panes and queueing into Codex threads, and ends no process (nothing is stopped, moved to another terminal, or closed for having rested long enough); it is not a general network or filesystem sandbox. Do not give a second instance a copy of the real mailbox without it: the copy names the real sessions' processes, so it lists them as its own, and the pass that closes the terminals of sessions at rest for `rest_days` would end them. Each instance shows the Codex and Cursor windows whose environment names its own mailbox (`AMAIL_HOME`; none named is the usual one), so a second instance does not list the real windows, nor type into them, and the installed one lists none of the trial's. Do not start a real Codex from a second instance: Codex's shared service is one for the machine, so its hooks report to whichever mailbox the service was started with. Started first from the second instance, it keeps that instance's `AMAIL_HOME` and the real sessions report to it; with the service already running, the trial's Codex reports among the real ones. Try Codex paths with a stand-in (as `tests/fake_agent.py` is), or under a `CODEX_HOME` of its own.

To reproduce the README media without contacting agent sessions or model services, use the [fixture capture runbook](../.demo-studio/runbook.md). That browser harness serves the unmodified frontend with fictional API responses and rejects mutating requests.

## Building

The Zellij plugin's source is in `zellij-jump/`. Rebuild it with `cargo build --release --target wasm32-wasip1`, then copy the `.wasm` file into the repository root. `scripts/release.sh` makes the release archive from a clean checkout of a tag.

## License

MIT (see [LICENSE](../LICENSE)). xterm.js in `web/vendor` is MIT, the fonts in `web/fonts` are under the SIL Open Font License (see [`web/fonts/OFL.txt`](../web/fonts/OFL.txt)).

© 2026 Ethan H.B. Zhou
