# A project's package: the format (`sturnus.package/2`)

Sturnus keeps, for every project, a **package**: what the project is, how it is built (down to its modules'
interfaces, never to code), which needs and features it has, how it is run, deployed and opened, which problems are
known, and where it lives (folders, remotes, versions). The person reads it on the project's matter, as diagrams and
short pages: less than a wiki, enough for a developer who has never seen the code to find their way in five minutes.
This file says how a package is written. Whoever changes a project (a person, an agent in a session) keeps its
package current with the change; what they leave behind, Sturnus brings up to date itself from the commits (see
"Keeping it current").

A package is one JSON document. Every text in it that the person reads (`title`, `does`, `intro`, `what`, `why`,
`from`, `say`, `note`, …) is written **in the person's language**, short and plain: say what the thing does for the
one who uses it, in the project's own words. Names of code (`code`, `name`, `sig`, `cmd`) stay as they are in the
code.

```json
{
  "format": "sturnus.package/2",
  "about": { … },
  "parts": [ … ],
  "links": [ … ],
  "features": [ … ],
  "needs": [ … ],
  "flows": [ … ],
  "deploys": [ … ],
  "guides": [ … ],
  "issues": [ … ],
  "choices": [ … ]
}
```

A document that says `sturnus.package/1` is still taken: it is the same without `guides`, `issues`, `choices` and
the fields marked *(2)* below (one that has them all the same is not refused for it).

Ids are yours to choose: lowercase letters, digits, `.`, `-`, `_`, at most 48 characters, unique within their list
(a part's interface ids are unique within the whole package). Keep an id the same when the thing is the same: the
record of what changed goes by ids.

## Keeping it with Sturnus

Keep the file in the project's repository (for instance `docs/package.json`), so that the next change starts from it.

- `amail pack format` prints this file.
- `amail pack check FILE` says what a file holds and each of its faults, one a line; with any fault it exits 1.
- `amail pack FILE [--for FOLDER]` hands the file to Sturnus for the repository FOLDER is in (none given: the folder
  you are in). A file with a fault is not handed in. Sturnus keeps it item by item beside the project's matter and
  sends you a note saying what changed (`parts +2 ~1; links -1; flows reordered`: two parts added, one changed, a
  link removed, the flows put in another order), or why it was not kept. Hand in the whole file each time: an item it
  no longer has is taken away, one that reads as before is left as it was. The order of a list is part of the
  package: the page draws by it.
- `amail pack patch FILE [--for FOLDER]` hands in only what changed (see "A patch"), for a change too small to be
  worth the whole file.

A project has a matter once the person has spoken to a session in its repository. Before that there is nowhere to
keep its package, and the note says so.

## `about`: what it is

| field | |
|---|---|
| `title` | the project's name |
| `aka` | other names the person calls it by (list; may be empty) |
| `intro` | two or three sentences: what it is, who uses it, what it replaces or joins |
| `langs` | list of `{name, share, for}`: a language, its share of the code from 0 to 1 (by lines, roughly), and what is written in it |
| `stack` | the few things one must know it stands on (a database, a runtime, a protocol): list of short texts, at most 8 |
| `runs` | one sentence: what runs where when it is in use (one program? a server and a page? a container?) |
| `rev` | the commit (short hash) the package was last checked against |

`title`, `intro`, `langs`, `runs` and `rev` must be there; `aka` and `stack` may be left out. `rev` is what Sturnus
measures the package by: the commits after it are what the package may be behind in.

## `parts`: the architecture's nodes

A part is something the diagram draws as a box. Three kinds:

- `module`: a piece of the project itself (a crate, a package, a plugin, a page's script).
- `store`: something the project keeps (a database file, a folder of files, a cache), when it is worth a box: more
  than one module reads or writes it.
- `outside`: what is not the project and it deals with: the person, a program it starts or is called by, a service
  it calls.

| field | |
|---|---|
| `id` | |
| `kind` | `module`, `store` or `outside` |
| `title` | its name as the person would say it (the code's name goes in `code`) |
| `does` | one sentence: what it is there for |
| `layer` | modules only, top-level only: the band it is drawn in. The layers are yours to name (3 to 6 of them), written **from the outside in**: what the person touches first, what everything stands on last. The order of first use in `parts` is the order of the bands |
| `in` | the id of the module this one is a piece of (one level of nesting, two at most); absent for a top-level part |
| `code` | where it is in the repository (a folder or a file), when it is one place |
| `also` | *(2)* its other places in the repository, when it is more than one (list, at most 6) |
| `owns` | what it alone is responsible for (data, a file, a decision): list of short texts, at most 6 |
| `gives` | its **interfaces**: what others use of it. List of `{id, name, form, sig, does, eg}` |

`code` and `also` are how Sturnus tells which part a changed file belongs to (the longest of them the file's path
begins with): write them as paths from the repository's top, and give every module one (the check does not ask
for it: a module without one is never said to be touched by a change).

An interface (`gives`) is the deepest the package goes:

| field | |
|---|---|
| `id` | |
| `name` | as in the code or on the wire: `Sessions::state`, `GET /api/desk`, `amail send`, `queue.json` |
| `form` | `call` (a function, a trait's method), `http` (a route), `cli` (a command), `file` (a file or format others read), `event` (something announced) |
| `sig` | what goes in and what comes out, in one line, in words or in the code's own types; no bodies |
| `does` | one sentence |
| `eg` | *(2)* optional: one use of it as one would type or send it (`curl -s localhost:7788/api/desk`, `amail send all "…"`) |

Write the interfaces that carry the design, not every public function: for a module, three to ten. A trait with
twenty methods is one interface per group of methods that belong together. Every route and every command a
developer would call from outside is worth its entry: the page lists them all in one table.

## `links`: the architecture's lines

`{from, to, kind, what}`: part `from` uses part `to`.

- `kind`: `call` (asks it to do something), `read` (reads what it keeps), `write` (changes what it keeps), `event`
  (is told by it when something happens).
- `what`: a few words on what for ("问这件事的会话"), shown on the line when it is picked.
- `via`: optional, the id of the interface of `to` that is used.

Between two top-level parts write one link per kind, the important ones: a diagram of thirty boxes with two hundred
lines says nothing. A link to or from a nested part is drawn on the map as a line of the top-level part it is in, and
listed as its own beside the map when that part is picked.

## `features`: what it can do

`{id, title, does, by, state, since}`: something a user of the project can do with it.

- `by`: the ids of the parts that carry it (one to four, the main ones).
- `state`: `done`, `doing`, `todo` or `shelved`.
- `since`: the version it came with, when known.
- `group`: optional, a heading the list is shown under.

## `needs`: what was asked of it

`{id, title, from, state, met_by}`: a requirement, in the words of the one who asked.

- `from`: where it comes from, short ("他的话，2026-12-02", "README", "任务 t-42ce0a").
- `state`: as for features.
- `met_by`: the ids of the features that answer it (may be empty for `todo`).

Ten to forty needs: the ones that shaped the project, not every wish.

## `flows`: how something travels through it

`{id, title, steps}`: one thing followed from its start to its end, as a path over the parts. `steps` is a list of
`{at, does, via}`: the part where it is now, what happens there in one sentence, and *(2)*, optional, the id of the
interface it came in by: an interface of any part of the package (the page then draws the flow as calls between the
parts, each named by its interface).
Three to eight flows, each of three to nine steps, for the things that explain the design best (the main thing a
user does; how the data gets in; what happens at a start).

## `deploys`: where it runs or is published

What cannot be read from the repository. (Folders, branches, worktrees, remotes, tags and how far each is behind
are read by Sturnus itself from git, live: do not write them.)

`{id, title, kind, host, where, url, open, version, at, how, steps, check, data, logs}`:

- `kind`: `service` (runs on a machine as a service), `stack` (containers on a server), `release` (published for
  others to fetch: a release page, a store, a registry), `app` (installed on a device), `site` (a static site).
- `host`: *(2)* the machine or place it is on, as the person names it, two or three words ("这台 Mac", "NAS",
  "GitHub", "iPhone"). Deployments with the same `host` are drawn together.
- `where`: the name it runs under there ("launchd `com.example.thing`", "stack `thing`，容器 `thing`，8114 → 7820").
- `url`: its address, if it has one.
- `open`: *(2)* how to open it when that is something other than following `url`: a command, or where to tap.
- `version` and `at`: what is there now and since when (`YYYY-MM-DD`), as far as known.
- `how`: one sentence on how it gets there (a script, a command), with the script's path.
- `steps`: *(2)* how a new version gets there, in order: list of `{say, cmd}`, at most 8; `say` is what the step
  does, `cmd` (optional) the command as one would type it.
- `check`: *(2)* how to see that it is running: a command or an address.
- `data`: *(2)* where what it keeps is on that host. `logs`: *(2)* where its log is.

## `guides`: how to work on it *(2)*

`{id, title, when, steps, note}`: one thing a developer does with the project, as steps one can follow.

- `when`: one sentence: when one needs this.
- `steps`: list of `{say, cmd}`, one to ten: what the step does, and (optional) the command as one would type it.
- `note`: optional, what goes wrong most often, one sentence.

Eight guides at most (the check holds that), and two at least are worth writing, the ones a newcomer needs first: getting it to run on one's own machine, running its checks,
making the usual kind of change, releasing. Take them from the repository's own scripts and documents: a command
that is in no script and no document is not written.

## `issues`: what is known to be wrong or open *(2)*

`{id, title, kind, state, at, from, since, note}`:

- `kind`: `bug` (it does something wrong), `limit` (it cannot do something one would expect), `debt` (it works and
  should be redone), `risk` (it may go wrong), `question` (not decided).
- `state`: `open`, `doing` or `closed`.
- `at`: the ids of the parts it is in (none to four).
- `from`: optional, where it is on record, short ("docs/design/porting.md", "任务 t-42ce0a", "复查第三轮").
- `since`: optional, when it was found (`YYYY-MM-DD`) or the version it is in.
- `note`: optional, one sentence: what it costs, or what would settle it.

The ones a developer must know before touching the part, eighty at most: not every remark in a comment. One that is
settled is set `closed` (and may be dropped once nobody would look for it).

## `choices`: the decisions that shaped it *(2)*

`{id, title, why, instead, at}`: a decision one has to know to understand why the project is built as it is.

- `title`: the decision, as a statement ("一个程序，不是服务加客户端").
- `why`: one or two sentences.
- `instead`: optional, what was not done.
- `at`: the ids of the parts it shows in (none to four).

Twelve at most.

## A patch

A change to a package can be handed in as a patch: only what is different.

```json
{
  "format": "sturnus.package.patch/1",
  "rev": "7ca207b",
  "about": { "runs": "…" },
  "parts": { "set": [ { "id": "deck", "does": "…" }, { "id": "new-part", "kind": "module", … } ], "drop": ["gone"] },
  "links": { "set": [ { "from": "a", "to": "b", "kind": "call", "what": "…" } ], "drop": ["a>c:read"] },
  "issues": { "set": [ { "id": "i7", "state": "closed" } ] }
}
```

- `rev`: the commit the package now answers to (sets `about.rev`).
- `about`: the fields of `about` to set.
- For each list, `set` and `drop`. An entry of `set` with an id the list has is laid over that item, field by field
  (a field given as `null` is taken off; a list inside it, `gives` or `steps`, is replaced whole); one with a new id
  must be a whole item and is put at the list's end. `drop` names ids to take away. A link's id is
  `from>to:kind`: `drop` names a link by it, and an entry of `set` names its link by `from`, `to` and `kind` or by
  an `id` written so (a link itself keeps no `id`).
- `order`: optional, beside `set` and `drop`: the list's ids in their new order (the ones not named keep theirs,
  after the named).
- A patch is a change, not a package: one list's `set` or `drop` holds 400 entries at most.

The package that results is checked whole, as a file handed in is: with any fault nothing is kept.

## Keeping it current

Sturnus reads the repository's main folder itself and says how far a package is behind: how many commits came after
`rev`, and which parts they touched (by `code` and `also`). When the commits have stood for a while, it makes an
outline of the change (the commits' messages, the files with their lines added and removed, the declarations and the
comments that document that came and went: never the whole diff), asks a model once for a patch of the parts that
stretch of commits touched, checks the patch, lays it over the package and moves `rev`. A stretch is as many of the
oldest commits as fit in one outline; a package far behind catches up a stretch at a time. Commits that touched only
documents, tests or lock files ask no model: `rev` moves and nothing else. A file moved out of a part still touches
that part. A change of more than 4,000 files is not read at all (the commits before it are): the package stays as it
is from there until a session of the project hands it in anew.

Of what the model answers, only `parts`, `links`, `features` and `issues` are taken, and an interface's `eg` stays
as it was: a model never writes a command or an address a person might run or open. So `deploys`, `guides`,
`choices`, `flows`, `needs` and `about` are kept current by the sessions that work on the project (`amail pack patch`),
not by this. And the model may change only what it was shown: of a part the commits did not touch, only its `title`;
of a link, a feature or an issue, only one that names a part the commits touched (or an issue at no part), and
of it only a link's `what` and `via`, a feature's `state` and `by`, an issue's `state` and `at`. It takes away only a
part the commits touched and it is sure of (and links to or from one), never a feature or an issue (an issue is
closed, a feature marked done), puts no list in another order, writes no field this format does not give and no value
of another kind than its field's, and adds no item whose id is not as this format writes one. What it wrote past that
is not kept, and named in the package's record. A step never undoes a change handed in while it was under way: when
the package changed meanwhile, what the step made is not laid over it, and the step does not keep Sturnus from looking
again.

Where the model cannot tell from the outline, it leaves the part as it is and names it not sure (what it writes of a
part it names so is not kept); where the outline had to be cut, the model may still change what it could see of the
part. Either way the part is marked for a closer reading; the mark goes when someone hands in a change of that part. An item
of the model's answer that is not as this format says is left out, said in the package's record, and its part marked
the same way; the rest of the answer is kept (a patch a session hands in is held to the rule above: any fault and
nothing is kept).

An agent that hands the package in with its own change (`amail pack` or `amail pack patch`, with `rev` at its commit)
leaves Sturnus nothing to do.

## Lengths

The page draws these texts in boxes and on lines, so they are short (counted in characters, a Chinese character as
one): a `title` 40 (a need's and an issue's 80, the project's and a choice's 60); `does` 160 (a flow step's 120); a
link's `what` 60; `sig` 200; an interface's `name` 80 and `eg` 200; `intro` 400; `runs` 240; `where`, `code` and an
entry of `also` 120; `from` 60; a feature's `group` 24 and `since` 20; `rev` 40; a deployment's `url`, `open`,
`version`, `how`, `check`, `data` and `logs` 200 and `host` 40; a step's `say` 160 and `cmd` 200; a guide's `when`
120 and `note` 200; an issue's `note` 240 and `since` 20; a choice's `why` 240 and `instead` 120. `owns` and `also`
at most 6 entries, `gives` at most 10, `aka` and `stack` at most 8, a deployment's `steps` at most 8, a guide's at
most 10, `at` at most 4. Top-level modules stand in 3 to 6 layers. Every top-level part is touched by at least one
link, or has a nested part (whose own links are then the ones drawn).

## What a good package looks like

- A reader who has never seen the code can say, after five minutes with it, what the project is made of and which
  part to open for a given question; where it runs and how to open it; how to get it running and how a new version
  gets out; and what is known to be wrong.
- Every part's `does` is checked against the code, not taken from a name. Where you are not sure, read; where it
  cannot be told, leave it out. Nothing is invented: no command that is in no script, no address that is in no
  document.
- It is short. A module that only passes things on gets one sentence and no interfaces.
