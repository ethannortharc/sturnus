# Apps

An app is a small program of this machine that Sturnus looks after: a monitor, a console, a small web tool an agent wrote for you in an afternoon. You hand it over once. From then on it has a row under **Apps** in the top bar, Sturnus keeps it running, and you open, deploy, test and stop it from one place instead of remembering a list of ports and terminals.

There are two kinds.

| Kind | What you give | What Sturnus does |
|---|---|---|
| **Run by Sturnus** | a folder with the code, a command, a port | starts the command in the folder, keeps what it prints, sees that it lives and that its port answers, starts it again when it ends, starts it when Sturnus itself starts |
| **Only an address** | a name and an address | looks every 30 seconds whether it answers. For what runs already and is not Sturnus's to start: a system service, a container, a device on your network |

An app that runs with port `0` has no page: a program kept running, with its words and its log.

Apps are a built-in plugin. It is on unless you switch it off (see [Switching it off](#switching-it-off)).

## Handing one over

From the program's folder, you or a session:

```sh
amail app add --name watch --run "python3 watch.py" --start
```

| Flag | |
|---|---|
| `--name NAME` | One line, up to 40 characters, without `<` `>` `"` `` ` `` `\` `$`. One app a name, whatever its case and spaces. Said again under the same name, `add` changes that app |
| `--run COMMAND` | How it is started, run with `/bin/sh -c` in the folder. `{port}` in it is replaced by the port |
| `--url ADDRESS` | Instead of `--run`: an app that is only an address |
| `--port PORT` | The port it listens on. Left out or `auto`: Sturnus gives it one of its own (14100 to 14899). `0`: it has no page |
| `--path /PATH` | The path of its page, when that is not `/` |
| `--build COMMAND`, `--test COMMAND` | What a deploy runs before it starts the program anew |
| `--folder DIR` | The folder, when it is not the one you are in (a path from where you are will do) |
| `--tell SESSION` | The session that is woken when the app raises an alert |
| `--start` | Start it now |

On the page, **Add an app** asks for the same fields. Under the list, the page shows what already runs on this machine from a folder of yours, shows a page and is no app yet; **Make it an app** fills the form from it. A program is looked at when it listens on a port from a folder under your home that is yours (not a program's own: nothing under `~/Library` on macOS, or under a folder whose name begins with a dot, such as `~/.cache`); its ports (the first sixteen) are each asked `GET /`, at most once a minute, by plain http on this machine's own address, with a second and a half for the answer; a port counts as a page when the answer is HTML, a redirect, or a sign-in a browser gives itself (`401` with `WWW-Authenticate: Basic`, `Digest`, `Negotiate` or `NTLM`; one that wants a `Bearer` key is an interface for programs). Programs that listen and show no page (a tool's, a debugger's or an agent's own port; `adb`, an agent's command line) are one line below, pulled open for their names, and are not offered as apps. A page that speaks only https is not recognised this way: add it by its address.

**An app is a program that runs as you.** Its command can do whatever you can do on this machine. A session can add one because it could run the same command itself; the row says who added it. The page can add one because the page already gives whoever is signed in a terminal.

## What a running app gets

- Its working directory is its folder. The code runs where it lies: no copy is made.
- `PORT` (the port to listen on), `STURNUS_APP_NAME` and `STURNUS_APP_ID` in its environment.
- A session and process group of its own. The app is that whole group: it counts as running while anything of the group runs (a command like `cd src && python3 serve.py` leaves the shell as the group's leader and the server as its child, and a script may start a server and end itself), and stopping it ends the whole group. A process that leaves the group (one that starts a session of its own, as `tmux`, `nohup setsid …` or a daemon that detaches does) is no longer the app's: it is neither watched nor ended. When Sturnus itself stops or is upgraded, the program runs on and the next Sturnus finds it again.
- What it prints goes to a log Sturnus keeps (8 MB at most; past that, the last 1 MB is kept).

When it ends by itself, it is started again after 1, 2, 5, 15, 30 and then 60 seconds. Six ends in a row, each within 20 seconds of its start, and Sturnus stops trying and says so on the row, with the reason (the exit status, and the log beside it). **Deploy** or **Start** tries again.

Each start notes the commit the folder was at and whether it had changes not committed, so the page can say when the folder has moved on from what runs.

## Deploying

```sh
amail app deploy watch
```

or **Deploy** on the page. In order:

1. the build command, when there is one (15 minutes at most);
2. the test command, when there is one (10 minutes at most);
3. the running program is stopped and started anew, and its port is waited for (30 seconds).

A build or a test that fails leaves what runs as it is. What the steps printed is kept as the deploy log, the outcome is on the app's row and in its events, and a session that asked for the deploy is mailed how it went. `amail app test NAME` runs the test command alone.

A build or a test under way is given up with `amail app cancel NAME`, or **Cancel** on the page: the step is ended with everything it started, and what runs is left as it is. Once the program is being started anew there is nothing left to give up.

```sh
amail app start NAME | stop NAME | restart NAME
```

## What an app says

A program, or anything acting for it, tells Sturnus how it is:

```sh
amail app tell --level ok "all 12 answer"
amail app tell --level alert "disk 94% on /volume1"
```

Run by the app itself, it is known by `STURNUS_APP_ID` (so it stays the same app when you give it another name) and `STURNUS_APP_NAME`; from elsewhere add `--app NAME`. The levels are `info`, `ok`, `warn` and `alert`; the text is cut at 400 characters.

The last line is the app's status on its row. Every line is an event; the last 200 of an app are kept. An `alert` is also counted on the **Apps** tab until you look at it, noted in Sturnus's own line of events, and, when the app names a session to tell, mailed to that session as a question that wakes it (at most once every ten minutes for one app). Nothing is sent to a model by itself: an alert tells a session, and the session judges what to do.

## Using what apps know

This is how a session, a script, or another app builds on an app:

```sh
amail app list              # every app: state, address, what it last said
amail app show NAME         # one app: its folder, the commit it runs, who added it, its logs, the last deploy
amail app url NAME          # its address, for a program on this machine to ask
amail app log NAME -n 200   # the last lines it printed (40 without -n; --deploy: of the last deploy)
```

The same is in `apps.json` in the mail home, which Sturnus rewrites whenever something changes, for a program that would rather read a file:

```json
{"at": 1796760000.0, "apps": [
  {"id": "a-1f3c9a02d7", "name": "watch", "kind": "run", "state": "up", "busy": "",
   "url": "http://127.0.0.1:14100/", "port": 14100, "folder": "/home/me/code/watch", "by": "claude-garden",
   "rev": "4be21c0", "say": "all 12 answer", "level": "ok", "said_at": 1796759900.0, "why": "",
   "log": "…/apps/a-1f3c9a02d7/run.log", "deploy_log": "…/apps/a-1f3c9a02d7/deploy.log",
   "dep": {"at": 1796750000.0, "ok": true, "what": "deployed and running (4be21c0)"}}
]}
```

`state` is `off`, `starting`, `up`, `down`, `failing` or `stopping`; `busy` is `build`, `test` or `restart` while a deploy is under way.

Apps on the same machine reach each other at their addresses. To act on what a monitor sees, have it `tell --level alert` and name a session with `--tell`: the session reads the alert, looks at the app's page or log, and does the work.

A new session is told in a few lines that apps exist and how to use `amail app`, while the plugin is on. `amail help` lists the commands.

## On the page

- **Apps** in the top bar: one row an app (state, name, what it last said, address, folder and commit, since when), with open, start or stop, and deploy on each.
- An app's own page: the app in use at the window's width, and beside it the log, the deploys, the events and the settings. A deploy is drawn as its steps (build, test, restart) while it runs.
- **Put it on the desk** makes it a card on the desk, like any page there.
- From another device, Sturnus passes the app's page on as it does any page of this machine: on a port of its own, behind the sign-in. The app itself can stay bound to `127.0.0.1`.

## Who may change what

You may change everything. A session may add an app and change one it added. An app you made or changed is yours from then on: a session can deploy, test, start and stop it, and cannot change its command, folder or port. An app added with `amail app add` from a terminal that is no session's is kept as added by `app`.

This keeps one session from changing another's app by a slip. It is no wall: `amail` takes a session's name on its word, and every session runs as you.

## Switching it off

**Settings → Add-ons**, under *Built in*: **Apps**. Switched off:

- the programs Sturnus started are stopped (which were running is remembered);
- the tab, the pages, the desk cards and the address `/api/apps` are gone;
- `amail app …` says nothing takes it in and leaves nothing behind (`tell` stays silent, so a program that reports its state does not fail);
- a new session is told nothing of apps.

Switched on again, the apps that were running are started again. Nothing of the record is lost either way.

## Limits

| | |
|---|---|
| Apps | 40 |
| A name | 40 characters |
| A command, a folder, an address | 2,000 characters |
| What an app says at a time | 400 characters |
| Events kept of an app | 200 (the page shows the newest 60) |
| A log | 8 MB, then the last 1 MB; the page shows the last 64 KB |
| A request left by `amail app` | carried out within seconds, eight a pass, what was asked for (add, deploy, start, …) before what programs say; one older than ten minutes is dropped, not carried out |
| What programs say that may wait (`amail app tell`) | 64; past that the oldest go unread |

## An example

`examples/apps/watch` is a monitor in one file. It asks the addresses in `targets.txt` every 15 seconds whether they answer, shows them on a page of its own, and tells Sturnus `ok` or `alert` when that changes.

```sh
cd examples/apps/watch
amail app add --name watch --run "python3 watch.py" --tell SESSION --start
```

After a change to `watch.py`: `amail app deploy watch`.

## What Sturnus keeps

- The apps and their events, in its record.
- `apps/ID/run.log` and `deploy.log` beside the record: what the app and its deploys printed.
- `apps.json` in the mail home: the list for sessions and programs. `apps/` there: requests from `amail app` on their way in.
- `plugins.apps.on` in `config.json`, once you have switched it.

Not in it: an address of its own under a path of Sturnus (an app keeps an origin of its own; its pages are not rewritten), containers and images, machines other than this one, and rules that act on alerts by themselves.

© 2026 Ethan H.B. Zhou
