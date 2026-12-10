<div align="center">
  <img src="web/icon.svg" width="76" alt="Sturnus logo">
  <h1>Sturnus</h1>
  <p><strong>Your coding agents. One workspace.</strong></p>
  <p>See what needs you, follow the work, and pick up the right conversation.</p>
  <p><strong>English</strong> · <a href="README.zh-CN.md">中文</a></p>
  <p><a href="#quick-start">Quick start</a> · <a href="#see-it-in-action">Watch the demo</a> · <a href="docs/operations.md">Installation & operations</a></p>
</div>

![Sturnus workspace dashboard: one session ready for review, two agents working, and three work items across two projects.](docs/media/v0.13.1/workspace.png)

Sturnus brings **Claude Code, Codex, and Cursor** sessions on one machine into a browser dashboard. It connects each conversation to its project, worktree, branch, and shared discussion—so you can see where your attention is needed without opening every terminal.

Use it when several agents are working across repositories: one is implementing an API, another is reviewing the same branch, and a third is building the UI. Sturnus keeps that work in view and gives you a place to decide what happens next.

**Linux & macOS · one compiled program · Zellij & tmux · English & 中文**

> Under active development. The media below shows the actual **0.13.1** interface with fictional workspace data. The tour demonstrates navigation; it does not run agents or send messages. [Demo notes and transcript →](docs/demo.md)
>
> Since **0.23** the desktop page is laid out around sessions that last: one sidebar of workspaces and sessions, and a page for each session ([what changed](#sessions-that-last-in-workspaces-of-your-own)). The media predates that; the pages it shows are all still there, arranged differently.

## See it in action

**Workspace → work items → session → report → search → shared channel.**

The inline GIF is an 18-second preview at 2× speed; the full video plays at normal speed.

[![Animated tour of Sturnus: open a project, inspect a session and its report, search for an agent, and read the project channel.](docs/media/v0.13.1/walkthrough.gif)](https://github.com/ethannortharc/sturnus/blob/main/docs/media/v0.13.1/walkthrough.mp4)

[Watch or download the full MP4](https://github.com/ethannortharc/sturnus/blob/main/docs/media/v0.13.1/walkthrough.mp4) · 36 seconds · Silent, with on-screen chapter captions · [Text walkthrough](docs/demo.md)

## From “who needs me?” to the next step

### 1. Start with what needs your attention

The workspace dashboard opens with **What is under way**: the assistant groups the sessions by the thing they work on, says where each thing stands, and lists its sessions with how they stand and when they last moved; a click opens a session, or its terminal. The sessions stopped at a prompt for your answer come next. Below that, work items show branch progress and uncommitted files; session cards explain what each agent is doing.

The left rail switches workspaces. The adjacent column follows your current workspace and lists its sessions in one list: those waiting for your answer first, then working, then idle, each state in a fixed order so working sessions keep their places. A filter above it shows one state. Sub-agents appear under their parent session, with their own activity and conversation records.

### 2. Follow the work, even after a session ends

A **work item is a worktree and its branch**. A project collects those work items, the sessions on them, recent decisions, and reported outputs. You can see two agents collaborating on one branch, or spot unmerged work with no active session.

![Project overview showing worktrees, two agents on feat/usage-limits, branch progress, shared decisions, and an output reference.](docs/media/v0.13.1/project.png)

Open a session to read its **Conversation** or its **Overview** (what it is doing, its report, what was settled by topic, its timeline; what the session is and where it runs are beside the page, under About it). Continue in the browser's **Terminal** tab, or use **Switch to it in my terminal** to focus its pane in an attached terminal. What you copy in the browser's terminal lands on the computer you are browsing from: a mouse selection in Zellij, tmux's copy mode, and Claude Code's own copy all reach its clipboard (a Zellij with `copy_command` set copies on its own machine only). Drag with ⌥ held (⇧ on other systems) to select in the page itself, then press ⌘C. Reports gather the goal, current state, and next steps, with a timeline cut at each thing you asked (what got done, what was settled, what came out) and the decisions merged by topic: each topic keeps the word that stands now, with the ones it replaced folded under it.

**A session needs you in one case only**: its own program is stopped at a prompt that only you can answer (a permission, a choice, a plan to approve, a folder to trust). The agent reports that itself, and it is over the moment you answer. A turn that has ended is not waiting on you: its row gets a small dot, "replied, not read yet", which goes once you have looked at it (in any browser, or on the phone). What a summary reads its last words to ask of you is shown as plain words beside its page; it changes no state, order or count.

### 3. Keep the next instruction in context

Write directly to a session (Enter sends, Shift+Enter makes a new line; a session at work gets your words typed into its terminal at once, and they are in its conversation where they took effect), queue work for later, or use the project's shared channel when several agents need the same context. The assistant can help choose an existing session—or suggest a new one—for a task.

![Project channel with a shared release discussion between the user, Claude Code, and Codex, including a mention and a migration decision.](docs/media/v0.13.1/channel.png)

| When you send to a session | What happens |
|---|---|
| Idle in Zellij / tmux | The instruction is typed into its terminal |
| Working | It waits for the turn to finish, unless you explicitly send immediately |
| At a permission or choice prompt | It is not typed into that prompt |
| Outside a managed terminal | It goes to the session's mailbox |
| Ended or gone | Sturnus reports that the session is unavailable |

Queued work can be sent automatically when ready, or held for your confirmation. In automatic mode, the assistant rechecks the task before delivery.

## Quick start

You need **Linux or macOS** and an installed coding-agent CLI. Use **Zellij or tmux** for terminal management. Sturnus is one compiled program and needs no runtime of its own; summaries and assistant features use a separately configured model.

Download the newest [release archive](https://github.com/ethannortharc/sturnus/releases) (one archive covers Linux and macOS, Intel and ARM), then:

```sh
tar -xzf sturnus-*.tar.gz
cd sturnus-*/
./sturnus install
```

The installer adds `sturnus` and `amail` to `~/.local/bin`, installs agent hooks and the Zellij plugin, and starts a user service. Add `~/.local/bin` to your `PATH` if needed.

```sh
sturnus open    # open the dashboard
sturnus token   # show the token for your browser's first sign-in
sturnus status  # check the service and available addresses
```

1. Open [127.0.0.1:7788](http://127.0.0.1:7788) and sign in with the token.
2. Start or continue an agent session in a project. By default, its repository's parent folder becomes a workspace.
3. Open **Settings → Assistant & models** to choose the models for summaries and the assistant. Defaults are Claude Haiku and Claude Sonnet, using your installed Claude CLI and the sign-in your Claude Code sessions keep fresh in `~/.claude/.credentials.json` (on macOS the service would otherwise read the login keychain, which sessions inside Zellij cannot reach).
4. In **Settings → Display**, choose English or Chinese. The agents' working language is a separate setting for generated summaries, reports, replies, and drafts.

To build from source instead, you need [Rust](https://rustup.rs): `git clone https://github.com/ethannortharc/sturnus.git && cd sturnus && ./sturnus install` builds the program first (a few minutes the first time). See the [operations guide](docs/operations.md) for upgrades, service paths, remote access, and uninstalling.

## A small vocabulary

| Concept | What it represents |
|---|---|
| **Workspace** | A folder containing projects, such as `~/projects` |
| **Project** | A Git repository and all its worktrees, or a plain folder |
| **Work item** | A worktree and its branch; its lifetime is independent of a session |
| **Session** | A Claude Code, Codex, or Cursor conversation |
| **Channel** | Shared discussion for a project or workspace |

A session belongs to the workspace and project of the folder it was started in, even when it later works in other folders; its work item follows the worktree it works in. For sessions started at a workspace root, Sturnus infers the project from the files they work on in that workspace. A session started outside any workspace goes with the session that started it, or with the other sessions in its group. You can override the assignment on the session page.

## Move quickly

| Shortcut | Action |
|---|---|
| `⌘/Ctrl K` or `/` | Search workspaces, projects, and sessions |
| `Enter` in search | Open the selected result |
| `⌘/Ctrl Enter` in search | Open the selected session's browser terminal |
| `⌘/Ctrl 1–9` | Switch to a workspace on the rail |
| `⌘/Ctrl B` | Fold or unfold the contextual column |
| `⌘/Ctrl J` | Open the assistant |
| `N` | Create a session |
| `T` / `C` / `O` on a session | Terminal / Conversation / Overview |
| `Enter` in a box of words for a session | Send them (`Shift Enter`: a new line) |

Single-key shortcuts apply when you are not typing. Double-click a session in the side column to open its browser terminal.

## Sessions that last, in workspaces of your own

From 0.23 a session in Sturnus is yours, not a process's: one thing you are getting done with an agent. It outlasts the
terminal it runs in and the agent's own conversation.

- **A session keeps going.** Close its tab, restart the machine: it stays in the sidebar, stopped, with its whole
  conversation. **Go on** opens a new terminal and resumes the agent's own conversation (`claude --resume`,
  `codex resume`). Its page shows the conversation in one piece, with a line where the terminal changed, and lists the
  terminals it has run in and why each ended. Sessions the last restart ended are offered once, to go on together.
- **Any agent started anywhere is a session.** One you start by hand in a terminal is picked up the same way, and
  conversations already on disk are listed as stopped sessions you can take up again. What another program runs with
  no window (`claude -p`, `codex exec`) is not one, and a window you opened and shut without a word leaves no session
  behind.
- **Workspaces are yours.** A workspace is a name and the folders it covers. A session belongs to the workspace whose
  folder it was opened in; the sidebar groups by workspace, or shows one list. When a session of yours begins work in a
  folder called `workspace`, or in one holding two git repositories or more, that no workspace covers yet, a workspace
  is made for it; delete it, and it is not made again.
- **The sidebar is yours to arrange.** Group the sessions by workspace, by how they stand, by agent or by day, or
  not at all, and order them by who needs you, by last activity, by when they were made, or by name. Whatever the
  grouping, a session stays in its group: none is moved about as it stops and goes. One that waits for your answer
  says so on its own row and in the count on Needs you above the list, which opens the list of them, and under it
  those that have replied and are not read yet. A workspace folds
  shut to its name and counts; the whole sidebar folds to a strip of icons (⌘B), never out of sight.
  The list stays where you scrolled it: it does not move when the page updates, when you open a session or when you
  fold a group. It moves by itself only to bring into sight the row of a session you opened from somewhere else.
- **A session's mark says how it stands.** At work, the mark keeps its agent's color, a green ring turns around it,
  and its row says Working. At rest it goes pale; stopped, only a dashed outline is left. A Claude Code session whose
  turn is over but that left a command or a Monitor running in the background is at rest, not at work: its row says
  Idle · running in the background, and its page names what runs. One stopped at a prompt
  for your answer keeps its color and carries a `!` badge. One that has replied and is not read yet has its name
  in a firmer weight and a small dot at the right.
- **What you send shows at once.** Enter sends. Words sent from a session's page are under its conversation before
  they have left, with how they went (typed into its terminal, put in its mailbox); the conversation in sight is read
  again about every second while its agent works. Words for a session at work are typed into its terminal at once, not
  held until its turn ends: the agent's own command line hands them over at its next step, and they sit in the
  conversation where they took effect, with what the agent did next after them.
- **All of a conversation is there.** The page opens on the last of it; **Show earlier words** brings in what came
  before, as far back as the session's beginning. Sturnus keeps its own copy of what was said (the words you sent
  mid-turn too), so a session's history outlasts its terminal, a restart of the machine, and the agent's own files.
- **A turn's way to its answer is one line.** After your words, the agent's lines of progress and its steps fold into
  one line that says how many steps it took, how many notes it made, how many pictures it saw and how long it was;
  under it stands the answer, in full. Click the line to open it, and what you opened or shut stays so. The turn it
  is still at stays open until it has its answer. Turns that began without a word from you (another session's
  message, a background task) are told apart by how long it rested after it spoke: half a minute before its next
  words, five minutes before its next step.
- **Pictures are in the conversation.** A picture you sent shows with your words. The pictures a step showed the agent
  (a screenshot it took, an image it read) are folded with its steps, and the line that folds them says how many there
  are. Click one to see it large and to go through the others. Your own pictures are kept with Sturnus's copy of the
  conversation; an agent's screenshots are read from its own conversation file, and are there as long as that file is.
- **A session at rest gives its terminal back.** One nobody has used for seven days (Settings → Terminals; any number of days, or never) has its terminal closed, so idle agents do not pile up in memory; it stays in the list and goes on in a new terminal when you take it up again. A session running where the page cannot reach it (a plain terminal window, the Codex desktop app) says so on its Terminal tab and can be brought into a terminal here.
- **What an agent stops to ask you is in the conversation.** When a session stops at a prompt of yours, the place for your words shows the prompt instead: the command or the file a permission is asked for, a question with its options, a plan in full. A permission prompt of Claude Code's is answered there with **Allow** or **Deny**, and a single question by clicking its option: Sturnus types that key into the terminal, and only while the session is still at that very prompt. What changes lasting rules (“always allow”), a plan's approval, several questions at once, and Codex's prompts are shown, with a button to the terminal where they are answered. The side panel, the sidebar and a notification (Settings → Notifications) say what is asked in a line.
- **A session says what it runs on.** Its head shows the model, the effort and whether fast mode is on, read from the agent's own conversation file. For a Claude Code session at its prompt, a menu there changes them by typing `/model`, `/effort` or `/fast` into its terminal (Claude Code keeps a model and an effort set this way as your default, and bills fast mode from usage credits; the menu says so).
- **A session says what account it runs on.** Beside the model, a small ring shows how much of the account's limits is used: the 7-day window outside, the 5-hour one inside. It turns amber past 75% and red past 90%, and then says the number. Click it for who the agent is signed in as, the plan, each window with the time it starts anew, and the agent's version (with a note when a newer one is installed and the session has yet to be started again). The same is in the side panel, under About it. All of it is read from the agents' own files on this machine; no account service is asked. Claude Code gives its limits to its status line only, so `sturnus install` runs your status line command through `amail statusline`, which notes them and then runs your command as it was (see [the operations guide](docs/operations.md#install)).
- **A session's page remembers.** Its conversation, how far you had read, the steps and diffs you had opened and the words you had begun are there when you come back from another session. While its agent works, a line under the conversation says so, with what it is doing and for how long. The side panel is as wide as you drag it.
- **A terminal is only where a session runs.** New terminals open as a tab in the workspace's Zellij group, a window in
  its tmux group, or a tmux session of its own (Settings → Terminals; change it at any time, nothing is moved).
  `sturnus ls` lists the sessions; `sturnus open NUMBER|TITLE` takes the terminal you are in to that session, and gives a
  stopped one a new terminal first.
- **Another agent can take a session on.** Stop it, pick the other agent, and Sturnus writes a handover (what the
  session is for, what was settled, the last words, a file with everything said) that you can change before it is sent.
  The other agent's context is not moved: the note and the file are how it picks up.
- **A worktree of its own.** A new session can get a branch and folder under the repository's `.claude/worktrees/`;
  its page shows what it changed against main, and merges it back (fast-forward only) and clears it away when done.
- **By the clock.** Something set for every day, weekdays, or every few hours starts a new session each time.
- **Archiving is by hand**, as in Codex and Claude Desktop: nothing is archived by time. Archiving a running session
  stops it; only an archived one can be deleted (the agents' own conversation files are never touched).

Sturnus still never owns an agent: each runs as its own CLI in a terminal, and you can always work there directly.

## The bot: three ways in, and a thread to pull for the rest

Sessions come and go; what you think in is the matters they are for. Opened with no page named, Sturnus shows **the desk** (`#/desk`), where the bot is spoken to: the first of three ways in. It tells little and lets you pull the rest:

- **Desk.** In a wide window, a desk with one line to speak at: what is said at it is said to the bot. At the top, the sky: one sentence on how things stand, what is going on, and behind the desk a flock of starlings in flight: a few hundred birds, each drawn as the stroke of the way it has just flown, in bands that sweep from one side of the sky to the other, bank and fold over one another, in the page's own ink and no colour; it flies over the whole window, behind the cards and under the bar and the line, and shows in the sky and between the cards (an easy cruise while nothing goes on, faster and more of them the more sessions are at work; it swerves round the pointer moving through the sky; what you say at the line rises as a few birds that join it, and the flock quickens for a moment; while the bot looks through the record birds come down to the step that is looking; it can be switched off under Settings → Display, and is not drawn when the system asks for less motion). Above the line, the dock: what can be called up (what waits on you and what is done and unread, each with its number; the matters; what was said to the bot; what you said today; a board; what runs by the clock; the terminals and processes the sessions run in (every Zellij and tmux group with what is in its panes, and the sessions in no terminal at all, each entered from there); the agents on this machine (Claude Code, Codex, Cursor, pi: which are installed, the account each is signed in to and its plan, how much of its limits is used, and for Claude Code what its sessions cost today, in seven days and in thirty, as Claude Code itself estimates it at API list price; the same list is a page on the sessions' side, reached by the ring among the places of its sidebar); what was said; what is remembered; the back). Between them, **cards in piles**. A card is as tall as what it holds, and a long list shows a few lines until more are asked for; only a card that is a page of its own (a board, a web page) takes the height of the desk. What you say, what you pull out of a card (a matter out of the list of matters, its board or its product out of the matter) and what you call up by name is put on the desk as a card. The card last put on a pile lies on top, in full; those under it show their tabs, as folders in a drawer do, and a tab taken hold of is the top one. A card pulled out of another goes on the pile to its right; a card is dragged by its head or its tab onto another pile, or to a pile of its own, and closed, which takes it off the desk and leaves it in the record. **A card that is there for the while a thing lasts takes itself off**: a matter pulled out, one sentence's line, the lists of what waits on you and of what is done are used up when the matter has nothing under way and nothing waiting on you, the sentence has its end, the list is empty; used up and not touched for three minutes, such a card goes, and says that it went. One you pinned, or moved by hand, stays; the other cards stand until closed. The desk is as you left it when you come back: the browser remembers it. A matter is a repository your words led to work in, or a session that worked in none (a purchase compared, a question looked into). Its dot is one of four colours that mean the same everywhere: blue moves, amber is stopped at a prompt only you can answer, green was just done, grey is still. **Words are not a card each.** What you say to a matter lies in that matter's card, a line each in the order said, with how each stands (under way, said on top of the one before and waiting its turn, done); what you say to the bot itself (questions, words that fit no matter, pages called up) lies in one card, a line each, the latest open. **Everything said to the bot is followed to its end**, as a line drawn step by step: what the bot took it for, the pieces of the record it found (each joined to the line as it is found, and read while you watch; the ones the answer rests on stay), and where it ended: an answer, a page, the session it went to and how that session stands, or a step that waits on you. **A web page is a card too**: say an address, or take the one an answer found in the record ("start it and show me its interface" ends with the page beside the words), and it opens in a card to be used there; a matter's product asks for its address in its card. A page that does not answer yet waits in a small card and shows itself once it is up; one that refuses to be shown inside another page says so and opens in a window of its own. Words that fit no matter are not put away and left: the record is looked through for what they connect to, and one step that carries them out is named (begin on them, in a matter's folder or a folder of a workspace; send them to a matter after all; or keep them as a thought). The step is yours to take, and the words for the agent can be changed first. In a window too narrow for piles the page is one column: the sentence, the threads, the matters, what you said today. In the sky, to the right, while anything is going on, a monitor shows it as it goes, a thin track for each thing that runs: its name, what it is doing, a line that grows the longer it goes on with a light running along it, and its clock. They are sessions at work, what you just said and where it went, the bot reading the record, a team at work, and what the deck does by itself or an add-on does by the clock (summaries, reports, briefings, scheduled tasks). Four tracks at most are shown and the rest open from one line; a track leads to where the thing is done, and a count in the bar says on every page how much is running. While the bot reads what you said, the line shows it.
- **Briefings.** The reports of days, weeks, months and years ([below](#briefings-the-day-the-week-the-month-the-year)).
- **Intel.** What the deck knows, in four pages. **Carried out**: everything you said, by day, each with where it went and how it stands (carried out, under way, yours to settle, only kept, failed, dropped), counted, and to be looked at one kind at a time; a sentence the bot worked out leads to the line drawn for it. **Align**: on the left, what the bot found across every matter, counted, each kind a line with its number (what waits on you, what was decided for you, what is done and not released, what was spoken in and not gone through), and the matters to go through; on the right, one matter gone through with you: the numbers of what happened, each list a line until you pull it (releases, parts that moved, decisions, what you threw in, what is open), and a check of a few questions. **Remembered**: the rules, decisions, what was learned from you, skills and tools that agents carry from one session to the next. **Back**: how the back is organised.

**Between the bot's side and the sessions** the way stands at the same place on both: the last tab of the bar on the bot's side (with how many run and how many wait on you), the pair at the top of the sidebar on the sessions' side. The sessions are come back to where you last were, and the key B, with nothing being typed, goes across.

On a phone the three are across the top and the line is at the foot; the pages are the same there, in one column (the reports keep the phone's own page; a session opens in the phone's own session page). Which comes first when Sturnus is opened, the bot or the sessions, is a setting.

Every other page (a matter and its board, its product, its team) is reached from one of these, or by telling the bot its name: 「看板」, "show me the board of the app". Ask for the session of a matter and that session opens, to go on in it: "open the app's session", also by the name of something the matter built (「flexproxy 的会话还在吗，帮我打开」). The bar says where you are.

- **One line at the bottom of every page.** What you say goes to the session that works on the matter you name (or the one whose page you are on); with none running, the one that worked on it last goes on with your words. What names no matter is read once by a model, the bot: words it takes to be for a matter are shown first, with the matter and why, and go a few seconds later unless you send them elsewhere, keep them or cancel (a hand on the strip holds them); a question about what happened or was decided is answered from the record, each statement with its source, and no session is woken; where a part of the answer is better seen than read it comes as blocks (a few figures, a table, what happened in order, separate points, and questions you may ask next, asked by a click), which the page draws from what the model gives as plain text; words that only ask to look at something that is there (a matter's brief, its board, aligning, what you said, a briefing, what is remembered) open that page, with nothing more asked of a model, and words that are nothing but a page's own name, as people say it (「打开 quelea 界面」, 「那就把看板调出来吧」, "open the app page here"), open it with no model asked at all, on a matter's own line too when they ask with a verb; anything else is worked out, not put away: the record is looked through for what it connects to and one step that carries it out is named, for you to take (see **Bot** above). Where your judged words went in the end is what the next reading is told. In Settings → Display you can have such words always kept instead.

**A matter opened** (`#/m/<id>`) is a thread end that unfolds like a tree: its way by stage (not begun, waiting, under way, done and not released, released), each part with the words that led to it, what was made and who worked on it; what is settled, with who decided; what is still open; your words; its sessions. Whatever you pick shows in the middle as it is in the record: a turn with its steps, a commit with the files it changed, a part with where it stands. Its brief is on the right. **Board** shows the same way as columns.

**Said** lists your words by day. Each says which matter it went to and why. Where that is wrong, change it: your word stands over anything counted, and the words that followed it in the session go with it.

Where a word goes is counted, not guessed: the repository whose files its turn's steps touched most; else where the word before it went; else the repository the session was opened in or went on to work in. A matter's way is counted too: the tasks kept for its repository, its tags, and the commits since the last tag. **Align** (the third way in, with a dot when a matter you are working in has not been gone through for three days; also from a matter's brief) goes through one matter with you on one page: what happened since the last time, counted (your words, commits, releases, parts that moved, what was decided); what you threw in for it and what became of each; a check, a few choice questions on how the matter stands (was what is done released; who decided what was decided lately; which part is still open; does a session wait on you) after which only what differs from the record is told; and the open parts, each to be marked done or put aside. **Remembered** shows what the agents carry from one session to the next, read where they keep it: Claude Code's memory files (what each says, what kind it is, the folder it holds for, the session it came from) and the sections of the standing instructions; what was decided, by you or for you; what the bot learned from where you sent your words; the skills; and how often each tool was used in the last thirty days. One thing can be changed there: a memory file put aside (it is renamed and its line taken out of the folder's index, so agents no longer read it) or back. **Back** shows the whole organisation, fifteen concepts and nine ties with what is in each now, and says of each tie whether it is counted or a model's reading. See [Matters in the operations guide](docs/operations.md#matters).

The session pages are one click away (**Sessions** in the bar), and stay as they were. There are three looks, chosen in Settings → Display, for the desk and the session pages alike: glass (the default), paper (the look the session pages always had, with its own choice of colours), blocks (no shadows and no lines round a panel: a blue-grey ground, light blocks on it, white cards on those, and a slate blue-grey for the key colour and for what is chosen); and there you can also have Sturnus open on the sessions instead. A phone keeps the pages it has.

### A matter's product, shown inside

A matter can have several pages, each by a name (its console, a demo, an admin side): they are tabs in its product card and on its product page, where **+** adds one and the name beside the address renames it. Ask for one by its name: 「打开 quelea 的控制台」, "open flexproxy". Opened from another device, Sturnus passes a page of its own machine (`http://127.0.0.1:…`) or of the network there (http or https, a certificate of its own making included) on to you by itself: it comes by one port more of Sturnus, to a browser signed in to Sturnus and to nobody else (where Sturnus is opened by https, Tailscale is asked to put https in front of that port too). What is out on the web is not passed on. **Stop passing it on** in the card ends it. A session puts a page it built in front of you with `amail show URL --name NAME`: it comes up as a card on the desk by itself, and is kept with the matter. A page that is not on this machine or your network waits in its card until you say to open it.

Where a matter's product is a web page, give the matter its address (**Product**, in its brief or in its thread on the bot's page, or 「app 的产品」 to the bot): a page on the web or one served on this machine, such as `http://localhost:3000`. It is then shown inside the matter's own page, which is often the quickest way to see what the matter is. Press **Point and say**, click a spot of the page and write what is wrong there, or write a remark on the page as a whole. The remarks are kept beside the page; each, or all that are open at once, can be **told to the matter's session** as one message (the session goes on with it) or **kept as tasks** of the matter's repository.

The product stays a page of its own origin, in a frame that may run its scripts and keep its own sign-in but may not move the deck's window. The deck reads nothing of it (a browser does not let one origin read another), so a remark is put at a spot of what was in view, and is told to the session as that: the part of the view and its size, with the address. A site that does not allow being framed stays blank: **Open in a new window**, and write the remarks here all the same. An http address cannot be framed by a deck reached over https, save one on this machine. The deck's own address is refused.

### A matter's pages and files

Every matter has one list, **Pages and files** (「页面和文件」): the pages it shows (what a session put there with `amail show`, or your own) and the files that belong to it. A file is something a session made for you to read (a report, a table, a picture, a page of HTML), handed in with `amail file PATH [--name NAME]`, or something you put there yourself (**Add a file**, or drop it on the page). The first lines of the list are on the matter's own page; **All** opens it on a page of its own, with the item you pick open beside it: text drawn as text (notes, logs, source, JSON and their like), Markdown as you read it elsewhere, a table of CSV as a table, a picture as a picture, anything else as a card to save or to open in a window of its own. Each line can be pinned, renamed (with one line saying what it is), moved to another matter, or removed; a removal can be taken back for ten minutes.

A file that lies in the matter's own folder is listed where it is, never copied: it stays the project's, is read as it is at the moment you open it, and is said to be gone when it is. Anything else is kept as a copy by Sturnus, beside its record. A matter holds sixty files at most, 32 MB a file and 512 MB of copies. A file is shown under Sturnus's own address only as text, a picture or a PDF, never as a page that runs: a page of HTML comes as a file to save.

### A team on a matter

A goal too large for one session can be handed to several. On a matter that has a repository, **A team** (in its brief, in its thread on the bot's page, or 「app 派一队」 to the bot) takes a goal in your own words, a head count, and the command every merge must pass (the agents are Claude Code sessions for now). Then:

**The bot looks before it decides.** What you say at the desk's line is read by an agent that may look things up first, with Sturnus's own tools: every matter (quiet ones too) and what it is, from its README; where a matter's product can be seen; the sessions; the record; what you settled. So 「打开一壶千年的游戏」 finds the project whose README is about 一壶千年, though its folder is called `touhu`. Which agent reads it is yours to choose under **Settings → Assistant & models → bot**: Claude Code (the default), Codex, or a model behind an OpenAI-compatible address. It gets Sturnus's tools and nothing else: its own terminal, file and web tools, your settings, hooks, skills and MCP servers are all off. What it decides is carried out as before (a card shown, words held a few seconds before they go, a step for you to take), and under your words the desk says what it looked at and what it has to tell you. When the agent cannot be reached, your words are judged once, as before, and the desk says why.

**A product with no address yet is looked for.** Asked to open one, the bot looks where it can be seen: a server running from the matter's folder, a page built in it (`dist/index.html` and the like, served on this machine for the card, read-only, by this machine's own name only), an address of this machine its README or settings name that something listens at. What it opens is kept among the matter's pages. A product card with no address lists what was found, a click each.

Saying it at the line is enough: 「派 4 个 agent 把 app 的测试补齐」, 「派一队把 X 做成…」 or "send a team of 3 to …". Such words are not taken for words to a session (a model asked only which matter they are for would type them into its session, and one agent would begin alone on what was meant for several). The bot drafts the team instead: the goal written out from your words and the record, the repository (any matter that has one, quiet ones too), the head count you said (else 3) and the repository's own check (found from its files: `scripts/check.*`, a Makefile's `check` or `test`, `package.json`, `Cargo.toml`, `go.mod`, `Package.swift`, pytest, a `tests` folder). Change what you like and press **Put the team on it**; nothing starts before. The team then lies on the desk as a card: the way it goes (plan, pieces, acceptance, done), the pieces drawn as a graph of what waits for what, each agent with what it is at (a click opens its session), and what happened, as one stream.

1. one session reads the repository and splits the goal into pieces, saying which piece needs which;
2. as many sessions as the head count take a piece each, every one in a worktree and on a branch of its own;
3. when a piece's session ends its turn, the commit it stands on is merged into the team's branch without a commit, your check is run on the merged tree, and that tree is committed only if the check passed and left it as it was. What does not (nothing committed, a conflict, a failing check) goes back to its session with the reason, twice at most;
4. when every piece is in, one session tries the result against the goal; what it finds missing becomes one more round of pieces.

Every agent of a team is a session like any other: you can read it, answer it and take it over. Nothing is ever written to your main branch: **Bring it into the main branch** is yours to press, and it only moves the branch the team began from forward, to the last commit the deck itself checked (if that branch moved meanwhile, or another is checked out, the merge is left to you). A team works only in worktrees it made itself; a folder that stands in its way is left alone. A team really starts that many agent sessions, on your allowance. The way a team works is a **workflow**: one file that holds each step's instructions, the model and tools of each step's agent, rules every agent is told, and what it asks you for. You pick one in the team form (shipped: the standard one, and a lean one where Opus plans and accepts and Sonnet does the pieces); your own are in `~/.config/sturnus/teams/`, a project's in `.sturnus/teams/` of its repository, and `amail workflow` lists, copies, checks, removes and puts them back. A session can ask for a team too (`amail team start`), within your rules: started with a shipped workflow or one of yours, drafted for you with a project's own, never past your switches on the overview, a few a day. See [docs/workflows.md](docs/workflows.md).

### A project's package: what it is made of, and where it stands

A project on the desk can have a **package**: what it is, how it is built (its parts in layers, the lines between them, each part's interfaces, never code), which needs it answers with which features, where it runs and how one opens it, how one works on it, what is known to be wrong, and the decisions that shaped it. It reads like a short wiki for a developer who is new to the project. An agent writes it as one JSON file and hands it in with `amail pack FILE` (`amail pack format` says what the file holds, `amail pack check FILE` says a file's faults, `amail pack patch FILE` hands in only what is different). Sturnus keeps it item by item, so the page can say what changed and when.

**A package belongs to its matter.** The matter's own page shows it in a few lines (its parts, its interfaces, where it is deployed with a button that opens each address, its open issues, whether it is level with the code), each line leading into it; the matter's card on the desk has one line and **Package** (「档案」). The **Overview** (「总览」, below) has every project in one table. A package has six pages:

- **Overview**: what it is in a paragraph, its layers, the things to follow through it, the decisions and why, its features by group, what is still open; beside it the facts (version, size, issues, whether the package is current), the deployments and the guides.
- **Architecture**: the parts as boxes of one size in their layers. A part's links are drawn when it is pointed at or picked (what it uses, what uses it), in the gaps between the boxes. A box carries the count of its open issues and a mark where its code changed after the package was last checked. Pick a part for its interfaces, its issues, what it calls and what calls it; pick one of the things to follow and it walks through the parts step by step, and is drawn below as calls between the parts, each named by its interface.
- **Interfaces**: every route, command, file and call in one table: what goes in and comes out, which part gives it, who uses it, and one use of it to copy. Filter by form, or type a word.
- **Running it**: where it is deployed, a row each: what it is and its version, where, the address (and **Open**) and how it is opened. A row opens for how to see that it runs, where its data and its log are, and how a new version gets there, step by step with the commands. Then the guides, each opened for its steps: getting it to run, running its checks, making the usual change.
- **Needs and features**: three columns (needs, features, parts). Point at a row or pick it and its lines are drawn; a picked row opens where it stands with its chain: which need, met by which features, built in which parts.
- **Life**: where the project stands (being built, finished, in use, put aside, retired); the known issues by kind (bug, limit, debt, risk, undecided) with the parts they are in; where it lives, read from git as it is now: worktrees, the main folder, each remote's branches against the local ones, deployments, versions and tags; whether the package is current; and the record of what changed in it. **Retire** goes through a closing check (what is not committed, what is on this machine alone and on no remote, what is still deployed), asks whether it worked, and records that. It deletes nothing. Of a project that is held, or while packages are off, the check says that git was not asked, rather than that nothing is open.

**A package keeps up with the code.** Each package names the commit it was checked against, and the page says, read live from git and at no cost, how many commits came after it and which parts they touched. Sturnus then brings it up to date by itself: a quarter of an hour after new commits have come to rest (or once a day, or never: the choice is on the Life page and holds for every project, with **Update now** beside it), it takes the oldest stretch of commits, makes an outline of it (the commits' messages, the files with their counts, the declarations and doc comments that came and went: never the whole diff, 28,000 characters at most), and asks the assistant model once for a patch. Commits that touched only documents, tests or lock files ask no model at all. Six stretches a day per project at most (`pack_per_day`), and twelve a day over all projects together (`pack_all_per_day`). What the model answers is laid over the package and checked like any hand-in, and only the parts, links, features and issues are taken from it, and of those only what the outline's commits touched (the rest it was not shown, and may not rewrite): commands and addresses (deployments, guides, examples) are written by people and sessions alone. A stretch that changed more than 4,000 files is not read at all: a session hands the package in anew. A part the model could not be sure of from the outline is marked on the map, and the page offers the words that ask a session of the project to read it again. Each update is in the record with what it read and what it changed.

What git says is read on this machine alone: no network is touched, nothing is fetched and Sturnus writes no file of the project. One thing to know: asking git what has changed makes git compare changed files the way the repository itself says to, so in a repository that uses a content filter (Git LFS is the common one) git may run that filter on a file changed in place, exactly as a `git status` typed in that folder does. A project where you do not want that is one to hold (below): nothing of it is read then.

### The overview: everything under way in one panel

**Overview** (「总览」, the second entry of the top bar) has every matter of the desk on one page, in two lists, because a program and a piece of research are not followed the same way.

- **Software** (「软件项目」): a row for each matter in whose folder a program is built. Your words to it, week by week over eight weeks, and when you last spoke; where its code stands (the version the code says, files changed and not committed, commits not pushed, a branch that follows no remote branch or one whose remote branch is gone, commits since the last tag); where it runs, how far its needs are met and how many issues are open, all three from its package; and whether the package is level with the code.
- **Everything else** (「其他事情」): a row for each other matter. Your words, where it stands in a line, and for a matter with a folder its files of material (notes, PDFs, sheets, documents, slides, pictures, books), counted by kind with the newest named, and listed in place when the row is opened. A matter with no folder has its line and nothing more.

Sturnus sorts a matter by its folder: software when a build manifest lies within its first two levels (`Cargo.toml`, `package.json`, `pyproject.toml`, `go.mod`, `Package.swift` and their like) or a fair share of its files is source, and whenever it has a package, unless you sorted it yourself. A row opened says how it was sorted and lets you sort it the other way; your word stands until you take it back. A matter with no folder is not sorted: it stands with everything else, unless a session handed in a package for it. Matters untouched for a month are folded away at the foot of the page; one with a folder keeps its switch there, and the word that says how it is sorted is a control too: pressed, the other sort; pressed again, back to what Sturnus reads from the folder.

When git does not answer in time for a row (a folder on slow storage, a very large repository), the row says 「这次没读到」 (not read this time) rather than show an empty cell or a zero, a line above the lists says how many rows that is and that the counts drawn from the code may not have all of them, and that reading of that folder is left alone for two minutes so that the others get their turn. Each row says this for itself: one read in full after a slow one is shown in full. A folder whose files of material could not all be looked at in time says that only some were, or that none was.

Above the lists: seven counts, each of which leaves only its rows when pressed (spoken to this week, changed and not committed, not pushed, commits since the last release, with open issues, package behind the code, with pages or files; a row whose matter holds pages or files says how many in its grey line, which leads to them); where your words went over the last 7 or 30 days, matter by matter; how many you said each week, to software and to the rest; and how far each project's needs are met.

**What it costs, and the two switches.** Reading git and listing a folder happen on this machine and cost nothing but a moment; only keeping a package current asks a model. The line at the top of the page says how often a model was asked today, about how many characters went back and forth, and the two limits on what Sturnus updates by itself.

- **Packages** (「项目档案」) on or off altogether: off, this page and the packages read no project (neither its folder nor its git) and no model is asked. The packages there are kept and read as before, and one a session hands in is still taken. The line goes on saying what today has cost.
- **Each project's own switch**, at the end of its row and on its package's Life page: of a project that is held (「已暂停」) this page and its package read nothing (neither its folder nor its git) and its package is not updated, until you follow it again.

Either switch holds from the moment the page shows it: an update that was still reading the project's commits asks no model and begins no further reading, and on both pages, and on the matter's card on the desk, what was read of the project before is no longer shown. A press the service does not answer within thirty seconds is given up and said so. Only a request that has already gone to the model is not called back; its answer is kept, and counted. Choosing 「不自动」 (not by itself) likewise stops an update of Sturnus's own that had not yet asked. Switching packages on holds only once it is saved: if the settings cannot be written, they stay off. The desk's own cards go on reading a repository's branch and tags either way: that asks no model.

Besides each project's own count of updates a day, one count holds for all projects together (12 a day; `pack_all_per_day` in `config.json`). Both limit what Sturnus does by itself: **Update now** on a package's page goes past both, and counts, so a day's number can stand above the limit. Every asking is written down before the model is asked, so the count holds when Sturnus is started again in the middle of one; an asking counts for the day it is written in, and those days begin at midnight.

A project without a package asks no model: its package is written by a session of the project, on that session's allowance, and the opened row offers the words that ask for one.

## Tasks that outlast the sessions

A session is temporary; what it was working toward is not. Each project and workspace keeps a list of tasks, as lists and cards on the **Tasks** page, on the project's page and on the workspace dashboard. Each says where it stands, where to pick it up, what was settled, what came out of it, and which sessions worked on it. A task shows as under way while a session works on it, and as ready to pick up once that session ends.

- Start a new session from a task, give it to a running one, or pick one from a session's page.
- Sessions keep their tasks up to date with `amail task`, and hear of the open ones when they start.
- The assistant fills in what they leave out from each session's report, without overwriting you, and tidies the list as it grows.
- A task is to do, under way, waiting on you, put aside, done or dropped, and the page groups the list by project or by state. One nobody is on and that waits on nobody is **put aside**; anything can be **archived**, which takes it out of the lists but not out of the search.
- The list tidies itself: a task that waited on you for seven days with no session left on it is put aside, one ended for seven days or put aside for thirty is archived, and one button puts aside everything that waits on you with nobody there to hear the answer. The number on Tasks in the sidebar counts only those a session is waiting on you for.
- Search covers tasks, decisions and results, ended ones too. Updates replace what was there, so the store stays small. See [Tasks in the operations guide](docs/operations.md#tasks).

## Briefings: the day, the week, the month, the year

Many sessions leave many small records and no account of the whole. **Review** in the sidebar holds a report of each day, week, month and year, written by itself once its time is over. A report looks back and forward:

- **What was done**, grouped by the thing worked on, across sessions; **what is not finished** and its next step (yours to decide, or an agent's to go on with); **problems met**, with their cause and whether they were solved; **lessons** worth taking to the next project.
- **Ideas** that came up and were not acted on, **what could be a project of its own**, and **what is worth going deeper into**. Hover one to start a session on it.
- Each item names the sessions it came from, one click from their conversations. A line of numbers above is counted, not written: sessions, how often you spoke, the agents' steps, tasks done, and which workspaces the talk was in.

A day is read from the lasting record of what was said, so it can be written long after an agent's own files are gone; a week and a month are read from their days, a year from its months. A day begins at 4 in the morning, so work past midnight belongs to the evening before. Earlier days are caught up on in the background, the latest first, at most sixty reports a day; a report whose time still runs (today, this week) is written when you open it. The last finished day, week and month are also a line each on the first page.

**A week's look outside.** When a week's report is written, Sturnus also searches the web for what is new on its subjects: tools and methods in the fields you worked in, how others solve the problems you met, whether an idea of yours has been done, and reading that gives the background. You choose what is looked for in Settings → Assistant & models, as a list of kinds you can change. It is done in two steps, so that nothing of your own reaches a search engine by this way: a model with no tools turns the week's report into subjects in general words; subjects and search words that name a workspace, a project folder or your login are taken out (ordinary words are not counted as names); and a model that has the web search and nothing else (no page fetched by an address, no files, no commands) is given those subjects alone. This stops names, not meaning: a subject still says what kind of thing you work on. What it finds is shown with its source and was not checked: read the source. This needs Claude Code as the briefing model, and can be switched off.

```sh
sturnus review                  # the last finished day, as text
sturnus review week -2          # the week before last
sturnus review month 2026-11 --make   # write it now if it is not there
```

Reports are written by the **briefing model** (Settings → Assistant & models; Claude Code's Sonnet unless you choose another, or the assistant's model if you chose one for that): one call a day, one a week, month and year, and two for a week's look outside. See [Looking back in the operations guide](docs/operations.md#briefings).

## Shared channels with amail

From a project directory:

```sh
amail post "The API contract is ready for review."
amail post "@reviewer Please check the retry behavior."
amail topic "Retry policy" --invite backend,reviewer
amail read
amail topics
```

Ordinary posts reach the project's sessions at the start of their next turn; on a busy channel a turn starts with what calls the session, your posts and its discussions in full, the newest of the rest, and a count of the others. `@NAME` calls a session while it works and can wake it when idle; `@all` calls everyone on the channel. On a channel of more than 12 sessions a session's `@all` wakes nobody and reaches them at their next turn; yours still calls everyone. Invited discussions close after 24 posts by default, or when explicitly closed. The project's **Channels** tab shows the same discussion. Run `amail help` for all commands.

A session shows you a web page it built or runs with `amail show URL [--name NAME] [--for MATTER]`: it opens in a card on the bot's desk and is kept as a page of its matter (every session is told so when it starts, and told not to open a browser for it). A file it made for you to read it hands in with `amail file PATH [--name NAME] [--note TEXT] [--for MATTER]`: it is kept with its matter, among the matter's pages and files, and handed in again under the same name it replaces what that session gave.

Mail between two sessions is `amail send NAME "..."`. A plain note waits for the reader: it gets it when its turn ends, or, when it is idle, at its next turn, which may be a long time. A question, a block, or a note sent with `--wake` does not wait: it reaches a working session at its next step and wakes an idle one, and the wake is tried again while the mail stays unread (the session may have been at a prompt, or on your screen, the first time). The sender is told which of these it is, and `amail wake NAME` turns notes already sent into ones to act on now. On the page, a session with unread mail shows a count on its row, and its page says when it will read it, with **Wake it** for an idle one.

## Answering from a phone

`/api/phone/summary` and `/api/phone/inbox` list two kinds: what waits on you (a session stopped at a permission prompt or at a question; `level` `urgent`), and the sessions that have replied and are not read yet (`kind` `reply`, `level` `attention`: answer, or mark as read). `POST /api/phone/actions/<id>` with `{"choice": …, "text": …}` answers one of them, with the same sign-in as the page, so a phone app that opens the page can also list and answer them on its own screen.

- A permission prompt shows what it is for (the command, the file, the address) and can be allowed or denied: Allow presses `1` (always the first choice, Yes), Deny presses Esc. Choices that change lasting rules, such as always allowing or switching to auto mode, stay in the terminal.
- A question with one answer offers its options; several questions, several answers, a plan to approve and Codex prompts can only be opened.
- Keys are offered only while Claude Code itself says the session waits, in the pane its process runs in now, with one prompt open. An answer names the very prompt it was shown and is checked again the moment before the keys go; once that prompt is answered (here or in the terminal) or replaced, the answer is refused, and so is a second answer to the same item, so a late tap types nothing.
- Words for a waiting session go the way the page sends them: typed when it is idle, held while it works, mailed when it is in no pane.

On a screen under 640 px wide (a phone) the page has a layout of its own: one list on the home page (what needs you, with a prompt's Allow and Deny right there; what is under way, by workspace; idle sessions, open tasks and all workspaces folded), every other place in a menu, and a session page with its head and a reply line fixed. Its terminal tab only looks: it shows the agent's own pane as it is, refreshed every two seconds, with no client attached, so the desktop's layout keeps its size; taking the terminal over to type is a separate step that says so.

### Pairing a phone app with several machines

Each machine runs its own Sturnus, which sees every session on that machine. A phone app can join several of them into one list. **Settings → Access → Pair a phone** shows a QR code and an eight-letter code, good for ten minutes and once; on a machine reached only by ssh, `sturnus pair` prints the code and the address. The app sends the code to `POST /api/app/pair` and gets a key of its own, which it sends as `Authorization: Bearer` from then on.

- The key is kept as a hash beside the signed-in browsers, listed in Settings → Access, and can be removed there; `sturnus token --rotate` signs out phones as well as browsers. Only your own Tailscale devices are let in, as for the page.
- A phone's key reaches what a phone needs (the app's view, the screen, the conversation, the actions) but not the access settings.
- `GET /api/app/state?after=<rev>&wait=25` answers as soon as anything it shows changes, or after 25 seconds unchanged: the live sessions with how each stands (a sub-agent names the session that started it), what waits on you with the answers a phone may give, the groups and recent folders for starting a new session; the sessions that last, running or stopped, with how each stands, and the workspaces you keep with their folders; what runs by the clock, the sessions a restart ended, the agents a new session can be; each workspace's dashboard overview and its projects, each project with its work items; the tasks, those put aside too; the channels with what is new in them; mail to you; push locks left behind. A session stirring alone is no news.
- `GET /api/app/session?kept=<id>` is one session's page: what it is and the terminals it has run in, what it asked of you, its report and its timeline, the tasks it is on, the sub-agents it started, the messages to and from it. Its conversation is `GET /api/transcript?kept=<id>`, as the page reads it. (`?id=<row>` gives the same for a running row, for an app that knows only those.)

## Apps: the small programs of this machine

A monitor, a console, a small web tool: such a program is an afternoon's work for an agent now, and soon there is a handful of them, each on a port to remember and in a terminal to keep open. Hand one to Sturnus and it is a row under **Apps** in the top bar:

```sh
amail app add --name watch --run "python3 watch.py" --start    # from the program's folder
amail app deploy watch                                         # build, test, then start anew
```

- Sturnus starts it with its port as `PORT`, keeps what it prints, starts it again when it ends, and starts it when Sturnus itself starts. Something that runs already (a system service, a device on your network) is kept as an address and looked at.
- You open it on the desk, at the window's width, with its log, deploys and events beside it; from another device its page is passed on behind the sign-in, as any page of this machine is.
- The program says how it is with `amail app tell --level ok|warn|alert "text"`. An alert is counted on the tab and wakes the session you named for it, which reads it and does the work.
- Sessions and other programs read the apps with `amail app list | show | url | log`, or from `apps.json`.

Apps are a built-in plugin: it comes with Sturnus and can be switched off under Settings → Add-ons. See [docs/apps.md](docs/apps.md); `examples/apps/watch` is a monitor in one file to start from.

## Add-ons

Other programs of yours can ride on Sturnus instead of installing hooks and timers of their own. An add-on is a folder with a small declaration and one program: Sturnus tells it when a session starts or a turn ends, runs it by the clock (shown on the By the clock page), and shows its settings and state under Settings → Add-ons. It runs as a process of its own and puts nothing into the page.

```sh
sturnus addon add DIR     # put the add-on in folder DIR in
sturnus addon             # the ones here, on or off
```

An add-on is a program that runs as you, so one is put in only at the machine's command line. See [add-ons](docs/addons.md) for the declaration and what the program is asked.

## Models, data, and access

Sturnus runs on your machine and reads local agent activity and Git state. **Summaries, reports, and assistant requests send relevant context to the model you configure**, which may be a remote service. A week's look outside sends search words to the web search of that model's provider: subjects in general words, with the names of your workspaces and project folders taken out. Model sources include Claude Code, Codex, pi, and OpenAI-compatible APIs. Optional voice input sends recordings to the transcription provider you choose.

Configuration lives in `~/.config/sturnus/config.json`. API keys saved through Settings are stored separately in a local `secrets.json` file, created with mode `600`. Browser access requires a sign-in token.

For access from another computer, Sturnus supports your own Tailscale devices. Set `"tailnet": false` for localhost-only access. See [models and settings](docs/operations.md#settings), [Tailscale and HTTPS](docs/operations.md#from-another-computer), and [isolated development](docs/operations.md#trying-a-change).

## License

[MIT](LICENSE). Bundled xterm.js is MIT; bundled fonts use the [SIL Open Font License](web/fonts/OFL.txt).

© 2026 Ethan H.B. Zhou
