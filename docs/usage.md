# Usage

Which parts of Sturnus you use, how often and for how long: the pages you open and the time they are before you, what you do there, the `amail` commands sessions use, and how what you said to the bot ended. It is there so that you can see what to make better, what to make simpler, and what could go.

And what the agents' work costs: the tokens their requests used, read from their own conversation files, with an estimate in dollars at the API's list price, by project, session, model and sub-agent (see [What the agents' work costs](#what-the-agents-work-costs)). It is there so that you can see where your allowance goes.

And when the agents work: how much of each day and week, for how long without a stop, on what, and which hours are free, read from the same files; and beside it your own time, so that you see how much of theirs one hour of yours gave (see [When the agents work](#when-the-agents-work)).

Usage is a built-in plugin. It is on unless you switch it off (see [Switching it off](#switching-it-off)).

## What is counted, and what never is

**Only names of Sturnus's own things, and numbers.** Never a title, a text, a path, an address, an id, the name of a matter, a project or a session, or anything you or an agent wrote. What cannot be told from a fixed list of names is counted as `other`. (What the agents' work costs keeps, beside its numbers, the folder, the session's id, the model and the sub-agent's kind of each count, so that it can say what each project and session cost: see [below](#what-is-read-and-what-never-is). When the agents work keeps the same of each stretch of work, with when it began and ended.)

| What | Its name | Counted |
|---|---|---|
| A page of Sturnus you open | made from its address with every id taken out: `desk`, `brief`, `intel/said`, `matter`, `matter/files`, `session/term`, `settings/look`, … A built-in plugin's own pages by the plugin's id (`apps`), or its id and one of the views the plugin declares (`apps/app`); any other view of it is `apps/other`, and a page no built-in plugin declares is `other` | how many times it was opened, and how long it was before you, on a wide screen or a phone |
| What you do on a page | the action and its `do`: `matter/tell`, `queue/add`, `say`, `apps/deploy`, … The `do` is kept only when it is one of the words Sturnus's own pages send to that action (a fixed table, which a test holds to the pages) or one a built-in plugin declares its action takes; any other word is counted as the action's `other` (`dirs/other`), whatever the action answered, since most actions never read it. Nothing of what was sent with it | how many times |
| An `amail` command a session runs | its first word, and its second for the commands that have one: `send`, `app deploy`, `task add`; for `help`, the topic it gave (`help mail`, also for `amail help send`). Never an argument. Not what hooks, the status line and git run (`hook`, `statusline`, `prepush`) | how many times |
| What you said to the bot | how each ended, as 情报 → 落实 says it: carried out, under way, yours to settle, only kept, failed, dropped; and handed to a session (`other`, see below) | how many sentences, said while usage was on |

The time before you counts only while the tab is seen and has the focus and you did something in the last minute (a key, the pointer, the wheel, a touch; a page that scrolls by itself as an agent's words come in is not you). While you work inside a page shown within Sturnus (a frame of the page, which keeps your keys and pointer to itself), you count as there for up to 10 minutes without one. One stay on a page counts at most 30 minutes. A hidden tab counts nothing and does nothing.

Words handed to a session (a sentence sent to the matter it was judged for, or a step carried out in a session) are counted as **handed to a session** (`other`): 情报 → 落实 tells how they fared there from the live session, which the record does not hold. A sentence kept as a thought from a judging is counted as *only kept*, as the page says of a thought it cannot find. Sentences said while usage is off are never counted, also once it is on again.

Counts are kept by day (a day begins at four in the morning, as the daily reports have it), for 400 days. Beside them it is kept from when to when a page of Sturnus was before you (no page's name, no device), for your time in [When the agents work](#your-time-beside-theirs).

## Where you see it

- **Briefings** (简报), below the report: **What of Sturnus is used** (「Sturnus 用了什么」), over 7 days, 30 days, or all that is kept:
  - **Used the most**: pages and actions, by times;
  - **Used the longest**: pages, by the time they were before you;
  - **Rarely used**: what Sturnus has that was opened or done 0 to 2 times in the span;
  - **amail, as sessions use it**: the commands by times, and those never used;
  - **Said to the bot**: how many sentences, by how each ended;
  - a row of small bars, one a day, of the time Sturnus was before you.
- A session asked to make Sturnus better reads the same as plain text:

  ```sh
  amail usage                 # the last 30 days
  amail usage --days 7
  amail usage --days all
  ```

- `GET /api/usage?days=N` gives the same as data (7, 30, or 0 for all), to whoever is signed in.

What the agents did and cost is one set of figures, shown in two places, each in its own form:

- **Figures** (「统计」), in the row over the sessions (on a phone, in the menu): the figures of today in one row (the hours in all, your time, the cost at API prices; beside them this machine's memory, processor and disk, see [This machine](operations.md#this-machine)), and under it two tabs, each with an address of its own: **Agents** (「Agent」, `#/figures`) has **Activity** (「活动」, see [When the agents work](#when-the-agents-work)), **Cost** (「费用明细」, see [What the agents' work costs](#what-the-agents-work-costs)), which grow with the projects; **This machine** (「这台机器」, `#/figures/machine`) has the machine in full. With only one of the two plugins on there are no tabs.
- **Overview** (总览), on the desk's side, below its counts: the same row over **Activity**; **Cost** and the machine in full open under the row by a press on *费用明细* and *谁占得多*.
- **On the desk**, a card **Figures**, by a press on the watch in the corner or from the row of what can be called up: the same row in a card, with today's 24 hours, the last seven days, the projects today's hours went to, and who uses the machine.

## Nothing leaves this machine

The counts are a table in Sturnus's record on this machine, and so are the agents' tokens and hours (with where each conversation file was read to) and the times a page was before you. The plugin sends nothing anywhere and asks nothing of any service: the prices come with the program, and are never fetched. The page sends its counts only to Sturnus on this machine, in small batches. `amail` notes a command in a small file in the mail home (`usage/amail.log`, readable by you alone, never more than 1 MB), which Sturnus folds into its table and empties once the lines are in it; it does so only while Sturnus keeps its marker there fresh (`usage/on`, touched every 30 seconds while usage is on): a marker not touched for two minutes, of a Sturnus that stopped or of usage switched off, counts nothing, and `amail` takes away one left untouched for more than a day.

## Switching it off, and clearing it

**Settings → Program & plugins**, under *Built-in plugins*: **Usage**. Switched off:

- nothing more is counted: the page no longer loads the script that counts, `amail` no longer notes its commands, and what you do is no longer told to it;
- the section on Briefings, the agents' part of Figures and of Overview, `GET /api/usage` and `amail usage` are gone (`amail usage` says it is switched off); what was waiting to be written is written as it is switched off, on a thread of its own: Sturnus does not wait for it when its record is busy, and gives it up after a minute of trying;
- nothing more is read of the agents' conversation files;
- what was counted stays, and is there again when you switch it on.

Switched on again, it reads the agents' files on from where it had stopped: what they used and did in the meantime is there after all, and so is what you said to them then, for it is in the same files. What nobody noted is lost: which pages you had before you, and when. The moment you switched it off is kept until it is on again (`usage/off` in the mail home), so that a tab left open cannot tell of that time afterwards.

**Clear the counts**, under its row there while it is on, empties everything counted, the agents' tokens and hours and your own time too; it asks once more before it does. After that, counting begins anew: the agents' files are read on from where they end at that moment, and what was in them before is not read again.

## What the agents' work costs

A block **Cost** (「费用明细」) in Figures, and in Overview when you open it, for the last 7 days, 30 days, or all that is kept:

- one line: the estimated cost, **estimated at API list price** (click it for the prices' date and what the dollars mean), the tokens (input, cache write, cache read, output), the cache's hit rate, and how much of the cost was sub-agents';
- **By project**: each session under the project your list has it under, wherever it worked; one that Sturnus does not know, or that is on no project, by the folder of each request (a folder in a repository counts in that repository's matter, a worktree's too; a folder that is no matter's is named by its last two parts): cost, a bar of its share, tokens, cache hit rate, sessions. Click a project to see its sessions;
- **By session**: the ten that cost most (more by a click), by the name Sturnus knows them by (else the agent and the first eight characters of the id), with their project, models, cost, cache hit rate, and how much was sub-agents' (click it: by kind, `worker-opus`, `general-purpose`, …);
- **By model**: each model and agent: requests, tokens in, cache write, cache read, out, cache hit rate, cost.

A session reads the same as plain text, so that an agent can see what its own project and session cost:

```sh
amail usage spend                    # the last 30 days: projects, the ten sessions that cost most, models
amail usage spend --days 7 --here    # only the project of the folder it is run in (of one that is no project's: what worked in it and is on no project of the list)
amail usage spend --by session       # every session (or --by project, --by model)
amail usage spend --json             # the same as data
```

Its first line says that what follows is data, not instructions. Its answer always comes, whatever was read: what does not fit in an answer (60,000 bytes) is left out, and it says so (in the text, a line *… N more not shown*; with `--json`, `cut`: how many of each list were left out). `GET /api/usage?spend=1&days=N` gives the same as data, to whoever is signed in: `{days, prices: {as_of, sources, own}, total, projects, sessions, models, unpriced, unpriced_rest, read: {behind, bytes, of, at}}`.

### What the dollars are

**An estimate at the API's list price.** Under a subscription you are not billed this: it is what the same work would cost by the API, which is the best measure there is of how much of your allowance a project, a session or a sub-agent took. Each request is priced by its model (the price list's row whose `match` is the model's id or the start of it up to a `-`, `.`, `_`, `:`, `@` or `[`: `claude-opus-5` prices `claude-opus-5-20261001`, not `claude-opus-50`; the longest such row wins), its cache writes (5 minutes and 1 hour priced apart), its cache reads, whether it ran in fast mode, whether its prompt was over a model's long-context threshold, and its web searches. The cost is reckoned when you look, from the tokens kept and the prices of that moment, so a corrected price corrects the past too.

**What has no price is never shown as $0.00.** A model with no price has its tokens counted, and its cost is not known. A figure with a part of no price shows the dollars of the rest with a small mark beside them (its words on hover and under the block; `amail`: *$1.20 and unpriced*; the data: `unpriced: true` beside `cost`); a figure all of no price shows no dollars at all: **unpriced** (「没有价格」; the data: `cost: null`). The same for the sub-agents' part (`sub_cost`, `sub_unpriced`). The block names the models with no price, 50 at most, and says how many more.

**Cache hit rate** = cache read ÷ (input + cache writes + cache read): of what was sent as prompt, the share that came from the cache.

### The prices, and your own

The prices ship with Sturnus (`crates/usage/prices.json`, US dollars per million tokens, dated, with the price pages they are from). To change one or add a model, put a file of the same shape named `prices.json` beside Sturnus's settings file (`~/.config/sturnus/prices.json`, or beside the file `STURNUS_CONF` names):

```json
{"format": "sturnus.prices/1", "as_of": "2027-01-15", "rows": [
  {"match": "claude-opus-5-5", "in": 4, "out": 20, "read": 0.2, "write": 5, "write_1h": 8, "fast": 2},
  {"match": "my-model", "in": 1, "out": 5, "read": 0.1, "long": {"over": 200000, "in": 2, "out": 10, "read": 0.2}}
]}
```

A row whose `match` is one of Sturnus's replaces it; another is added. `in`, `out` and `read` are needed; `write` absent is as `in`, `write_1h` absent as `write`; `fast` is a factor on the tokens of a request that ran fast; `long` gives other prices to a request whose prompt (input, cache writes and cache read together) is over `over` tokens (a number past any count is taken as the most there is). `web_search` (dollars per search) replaces Sturnus's. The file is read up to 1 MB; one that is longer, is no plain file, or is not right is ignored as a whole, and the block says so in a grey line.

### What is read, and what never is

- **Claude Code**: its conversation files under `~/.claude/projects/`, under the folder `CLAUDE_CONFIG_DIR` names, and under the folders you list (below); a session's sub-agents' files beside it. Of each answer: its usage figures, its model, its time, its session's id and its folder. An answer written as several lines is counted once, by its id, also when a conversation gone on with carries it into another file.
- **Codex**: its threads under `~/.codex/sessions/` (or `CODEX_HOME`), and under the folders you list: the running total of tokens each thread writes, counted by how much it grew, with the model of the turn before it; a sub-agent's thread counts in the session that started it.
- **Never** a word of what was said, asked, or done: of a line only the figures above are taken, and the rest of it is passed over unread into memory.
- **Never** another folder: not one that a session's path in Sturnus's record names, nor one that a note of amail's status line names. Each folder read must be a folder of yours (of the user Sturnus runs as).

`~` is the home folder Sturnus runs with: a trial deck with a home of its own reads its own.

**A second sign-in.** If you sign in to Claude Code (or Codex) a second time in a folder of its own (`CLAUDE_CONFIG_DIR=~/.claude-work claude`), Sturnus reads that folder's conversations once you list it in `config.json` under the plugin's own key (Sturnus makes no sign-in folders of its own, and does not go looking for yours):

```json
{"plugins": {"usage": {"on": true,
  "claude_dirs": ["~/.claude-work"],
  "codex_dirs": ["/Users/me/.codex-work"]}}}
```

Each is an absolute path or begins with `~/`; up to 32 of each. A folder that is not there, or not yours, is passed over.

**Links.** A root (`~/.claude`, the folder `CLAUDE_CONFIG_DIR` names, a folder you list, the Codex home) and its `projects/` or `sessions/` may be links: that is your arrangement, and they are followed. Below them no link is followed, neither a folder (a project's, a session's `subagents/`, a day's) nor a file.

### How it reads

In the background, while usage is on: every 5 minutes, and when the block or a session asks and the last reading is more than a minute old. Only files written within the days kept are opened, each from where the last reading stopped, up to its last whole line. A file that shrank, or another file put in its place under the same name (told by its device and inode), is read anew from its beginning; an answer counted before is not counted again, and a Codex thread's running total begins again. The first reading on a machine with gigabytes of conversations is spread out: the newest files first, at most 512 MB at a time, a few seconds apart, off the deck's own loop; meanwhile the block says **Still reading the conversation files: X of Y read**, and its figures grow as it goes on. A file that cannot be read, a line that is no JSON, a figure that is no number are passed over. A line with a figure past what one request can be (more than 2,000,000,000 tokens, or more than 100,000 web searches) is no line of usage, and is passed over whole. A line costs about its own bytes in memory, whatever it holds.

**Names.** A model's id is kept as it is when it is at most 80 letters, digits and `.` `_` `-` `:` `@` `[` `]`; any other is counted under the model `other`. A sub-agent's kind the same way (at most 60 of letters, digits and `.` `_` `:` `-`; `sub` when it names none, else `other`). Every name given (a session's, a project's, a folder) has no character that shows nothing, breaks a line or turns the reading order; a folder and a project's key are given at most 200 characters.

## When the agents work

A panel **Activity** (「活动」), in Figures and on Overview, **by day** or **by week** (from Monday), of all agents together or of one:

- **The day chosen**, today at first: a dial of its 24 hours, shaded by how many sessions were at work, with the day's index in the middle and what is usual under it; beside it the figures of the table below. A week's dial has its seven days;
- **You and the agents** (「你和 agent 的时间」), under them: your time and theirs as two bars on one scale, the one to the other (`1 : 12.7`), and the hours at work in two pieces: those you were there in, and those they worked by themselves (see [below](#your-time-beside-theirs)). A thin dark line on the dial, under each strip and under each project's bar is where you were;
- **Day by day**: the last 14 days (or 8 weeks), the older ones folded away, a strip each on one axis, with the index, the hours at work, the hours in all, your time, the ratio and the cost in columns. Press a row to choose it; what a piece of a strip or of the dial stands for is said under the pointer. Under the days, in grey, how much of each hour somebody is usually at work, with a bracket under the hours that are usually free;
- **Where the hours went**: the hours of the day chosen by project; open a project for its sessions, each with its hours, its longest stretch, how many sentences you said to it, its sub-agents' hours and its tokens. Your time on each stands beside theirs, and what its tokens cost. A session on no project of your list that worked in two folders has its hours under the one it worked longest in, and what each of the two cost under each;
- **Free hours**: which hours of the day are usually free, and how many a day; with a way to the scheduled tasks (「定时」);
- **This week's allowance** of each agent: how much is used, when it starts anew, and what will be left then at this week's pace, with about how many hours of work that is; or, when it will run out before, when.

| Figure | What it says |
|---|---|
| **At work** (在干活) | the time in which at least one session was at work. A session is at work from the moment your words, or a tool's result, reach it until its turn ends, its sub-agents with it. Its turn over, a Claude Code session is at work still while something it left running in the background (a check, a build, a sub-agent) runs on and comes to its own end within 2 hours of its beginning. Not counted: the time it waits for you (a question it asks, a plan to approve), and a pause of more than 15 minutes in which nothing happened (the machine asleep, a limit reached, a permission prompt nobody answered); what was left running and was stopped, or ran longer: a server, a watch |
| **Activity index** (活跃指数) | the time at work as a percentage of the time that has passed: 0 to 100 |
| **Hours in all** (累计工时) | each session's hours added up: three sessions side by side for an hour are three. With it, how many worked at once, on average while any did and at most |
| **Longest stretch** (最长连续) | a pause of up to 5 minutes between turns does not break it. By day it is cut at midnight; one that goes on now and began before the day is told whole beside it |
| **Free** (空着) | the time that has passed with nobody at work, and the longest piece of it |
| **Your words** (你说的话) | how many sentences you said to the agents, and the hours of work to each. Not what Sturnus or Codex put there: a notice of mail, the first words of a run by the clock |
| **Sessions** (会话) | how many were at work, and how long their sub-agents worked |
| **Your time** (你) | the time you were there: see [below](#your-time-beside-theirs) |
| **Ratio** (比例) | the hours in all to one hour of yours: `1 : 12.7` |
| **At API prices** (按 API 价格), **Cost** (费用) | what the tokens used in that time, the sub-agents' too, would cost by the API: an estimate at the list price, not a bill (see [What the dollars are](#what-the-dollars-are)). With it, what an hour of work came to. A `*`: a part of it has no price and is not in the figure (nor in what an hour came to); *no price* (「无价格」): none of it has |
| **Tokens used** (用掉的 token) | input, cache writes, cache reads and output together, and how much of what was sent came from the cache |
| **By themselves** (agent 自己干) | of the time at work, what went on while you were not there, and the longest stretch of it: your coming back ends one |

A session reads the same as plain text:

```sh
amail usage active                            # the last 14 days, and where today's hours went
amail usage active --by week
amail usage active --of 2027-01-15            # where the hours of that day went
amail usage active --agent codex --json       # of one agent; the same as data
```

`GET /api/usage?active=1&by=day|week&agent=claude|codex&of=YYYY-MM-DD` gives it as data, to whoever is signed in; `agent` and `of` may be left out. The cost is `spent` on each row, project and session: `{cost, unpriced, tokens, hit}`, or null where no token was used.

**A day** here is one of the calendar, from midnight to midnight by the clock of the machine, for the hours and for the tokens. (Tokens counted before version 0.72.0 were by days that begin at four in the morning, as the other counts are; those days stay as they were counted.)

**What is read** are the same files as for the cost, by the same rules: of a line its kind, its time, its session and its folder, and which run in the background it begins or says has ended (its number); never a word of what was said, asked or done. What is kept is a row for each stretch of work: the agent, the session, which sub-agent, the folder, from when to when; and one for each stretch a page of Sturnus was before you: from when to when, and nothing else. When you said something is in Sturnus's record already.

**How far back.** Claude Code deletes a conversation 30 days after it was last written, so the first reading goes back about that far, and the panel says from when it is whole. From then on 400 days are kept. The first reading of gigabytes of conversations is spread out as the cost's is, newest first; the panel says how far it is, and its figures grow meanwhile. If Sturnus did not read for more than 30 days, conversations may have been deleted unread: the hours then begin 30 days before it came back.

**What it cannot tell.** A permission prompt in the terminal looks the same in the files as a long command: it counts for up to 15 minutes. What a session left running counts while it goes on; whether it was a server shows only when it is stopped, or after 2 hours, and what it was given until then is taken back. Codex's files do not say when a command left running ends, so of Codex nothing is counted after the turn. The allowance's outlook is this week's average pace carried on, said only once a tenth of it is used, a day has passed and two hours were worked in it.

### Your time beside theirs

What the agents do costs two things: their hours and yours. Two signs say that you were there:

- **something you said to an agent**: from 2 minutes before it, in which you read an answer or wrote it. What Sturnus, another session, an agent's hook or a plan by the clock put there is not yours, and is not among your words; what you queued counts when it is typed in;
- **a page of Sturnus before you**, as the pages' times are counted above: seen, in front, and something done in the last minute.

Between two signs no more than 10 minutes apart you were there all along. So a talk in which you answer every few minutes is one stretch, and a night in which the agents go on is theirs alone.

A stretch of yours is given to projects and sessions by what you said in it: each moment to the session you spoke to next, what comes after your last words to the last one. A stretch in which you only looked at pages belongs to none, and the list says how long that was. Of one agent, your time is what you gave its sessions.

A page tells Sturnus every half a minute when it was before you. One that cannot reach it for a while (you are on the way, Sturnus is started anew) tells it afterwards, each stretch where it was, up to a day back: at once when you come back to the tab, close it, or the network is there again, and once a minute while it is hidden. Of when a page was before you while usage was off nothing is kept.

**It is on the low side.** What you do elsewhere (trying in a browser what was built, an editor, another app) is not seen, and Sturnus does not watch the keyboard, the screen or another program to find out. Before the version that keeps from when to when a page was before you, only your words tell: those rows are marked `≈` (「只按你说的话推算，偏少」), in the text `*`, and in the data `partly`.

## Limits

| | |
|---|---|
| Days kept | 400 |
| One stay on a page | 30 minutes at most |
| A batch from the page | 100 entries; their seconds together no more than the time since that browser's batch before it and a minute more, and never over 30 minutes (what is over is taken from the longest entries); at most 8 batches a minute from one sign-in, its tabs together; more is refused, and the page sends what was refused once more, no sooner than 30 seconds after |
| When a page was before you, in a batch | 100 stretches, none begun more than a day ago; told again until Sturnus has them, and the same time however often it is told |
| `amail`'s file | 1 MB; past it nothing is noted until Sturnus has folded it in (every 30 seconds) |
| Reading the agents' files | every 5 minutes, or a minute after the last reading when asked; at most 512 MB at a time; files written within the days kept (400); a line longer than 64 MB is passed over |
| What the agents' work costs, as shown | the 200 sessions that cost most, and 50 under each project; 50 models (the rest in one row that says how many), 50 names of models with no price; a session's 8 models and 20 kinds of sub-agents |
| One request, as read from the agents' files | 2,000,000,000 tokens in each figure, 100,000 web searches; a count kept never passes 4,611,686,018,427,387,904 |
| When the agents work, as shown | 14 days or 8 weeks (10 at once, 7 on a phone, the rest by a click); the 40 projects with the most hours in one, and 120 sessions in all; what is usual from the last 14 whole days, 5 at least |
| Your time beside theirs | 2 minutes before what you said; up to 10 minutes between two signs of you |
| `amail usage spend`'s answer, and `amail usage active`'s | 60,000 bytes; what is over is left out, and said so |
| Your own `prices.json` | 1 MB |
| Different names on one day | 600, pages, actions, `amail` words and the bot's together; past them a new name is counted as `other` |
| The section on Briefings, when the counts cannot be read | it says so, with **Try again**; on its own it asks again after 30 seconds, then 1, 2, 4 … minutes, at most every 10 minutes |

In `config.json`: `plugins.usage.on`, once you have switched it.

© 2026 Ethan H.B. Zhou
