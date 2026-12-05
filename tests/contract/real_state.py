#!/usr/bin/env python3
"""What a deck shows on this machine's own state, through both programs and compared. Run by hand; no part of the
whole check (it reads the person's own state).

    python3 tests/contract/real_state.py [--second python|BINARY] [--keep] [--out DIR] [--only N]

A copy of the machine's state is taken into a folder of this run's own, laid out as a home: the settings (the one
file `config.json`: not the sign-ins, not the secrets), the cache, the record and the tasks (each at a moment
nothing was writing it), the mailbox (without what stands for a moment only: locks, watches, routes, add-ons'
files, the deck's own last word), and the agents' conversation files with what the matters read beside them
(`CLAUDE.md`, `AGENTS.md`, the skills and agents folders). Files are cloned (the disk keeps one copy until either
side is written), so the conversation files are as they were at that moment, whatever the sessions at work write
after it. No link inside a folder is followed (a skill that is a link is not in the copy); `CLAUDE.md` and
`AGENTS.md` are read through a link unless it leads into a folder the person is asked about.

Two things are then changed in the copy, the same for both programs:

  * **The folders macOS asks the person about are respelt** wherever they are named: `<home>/Documents` becomes
    `<home>/D0cuments`, and so Desktop, Downloads, Pictures, Movies, Music and Library; `/Volumes/` becomes
    `/V0lumes/`. A letter for a digit, so every file keeps its length and every place in it stays where the record
    says it is. A deck goes to the folders its sessions worked in and to the files their tool calls name: with
    these names respelt there is no such folder to go to, and no question is put on the person's screen. The copy
    is searched afterwards, file by file, and nothing runs while one of the names is left.
  * **The paths into the state itself follow it**: a value that is a path into the home's `.claude`, `.codex`, the
    deck's settings, cache or record, or the mailbox, names the same place in the copy. It is what a home restored
    from a backup under another path looks like. Without it a deck here would read the conversation files where the
    record says they are: the real ones, still being written.

The settings are the person's own but for what a second deck must not do: its port, no Tailscale, no add-ons, no
resting of sessions, no titles written into panes, no reviews, and every model at an address of this run that takes
a connection and never answers.

Then a deck of the Python is started on a clone of the copy, asked what the page and the phone ask (the state, the
phone's three views, the desk, the words, what is remembered, the model, the tasks, every session that lasts with
its conversation and its phone page, every matter, a handful of searches), and stopped; the clone is thrown away,
made again at the same path, and the second program does the same (`--second python`: the Python once more, which
shows what differs between two runs by nature). The answers are compared, and so is what each deck left behind in
the record, the tasks, the cache and the mailbox. `--break` changes one title in the second deck's clone on
purpose, to see the comparison say so.

Both decks run under a sandbox: nothing is written outside the run's folder; nothing is reached but the deck's own
port and the made-up model's, on this machine; no signal goes to a process outside (so a session at work is seen as
ended by both: whether a process lives is asked with a signal; `--live` lets signals through, with STURNUS_DRY the
only thing between the deck and the person's sessions: for a run with the person there); nothing under the home,
/Applications, /opt or /usr/local is started, nor `launchctl`, `open`, `osascript`, `ssh` and their like; the real
settings, mailbox, record, cache and agent folders cannot be read, only the copies. All of it is seen to hold
before a deck starts. The copy is made under a sandbox of its own that writes nowhere but into the run's folder.

What is printed is counts. Where two answers differ: the view, where in it they part, and eighty characters of each
side. `--out DIR` takes the answers whole (the person's own words: remove it when it has been read). The run's
folder is removed at the end.
"""
import argparse
import hashlib
import importlib.machinery
import importlib.util
import json
import os
import re
import shutil
import signal
import socket
import sqlite3
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.parse
import urllib.request

TESTS = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.dirname(os.path.dirname(TESTS))
sys.path.insert(0, TESTS)
import harness  # noqa: E402
import state_differ as SD  # noqa: E402  (where two values part, the phone's views in words, the model that never answers)


def load(name, path):
    loader = importlib.machinery.SourceFileLoader(name, path)
    m = importlib.util.module_from_spec(importlib.util.spec_from_loader(name, loader))
    loader.exec_module(m)
    return m


RECORD = load('record_real', os.path.join(REPO, 'crates', 'store', 'tests', 'real.py'))  # (a record copied whole; what a record holds, table by table)

SANDBOX = '/usr/bin/sandbox-exec'
ASKED = (('Documents', 'D0cuments'), ('Desktop', 'D3sktop'), ('Downloads', 'D0wnloads'), ('Pictures', 'P1ctures'),
         ('Movies', 'M0vies'), ('Music', 'Mus1c'), ('Library', 'L1brary'))
PASSING = ('locks', 'watches', 'route', 'addons', 'task-ops', 'deck.json')  # (of the mailbox: what stands for a moment only)
NOT_STARTED = ('/bin/launchctl', '/usr/bin/open', '/usr/bin/osascript', '/usr/bin/ssh', '/usr/bin/scp', '/usr/bin/sftp', '/usr/bin/security',
               '/usr/bin/pbcopy', '/usr/bin/pbpaste', '/usr/bin/say', '/usr/bin/afplay', '/usr/sbin/screencapture', '/usr/bin/shortcuts', '/usr/bin/curl')


# ---------- where a machine's state is ----------

class Source:
    """Where a machine's state is: this one's, or (to try the script) a made-up machine's the state differ left
    with --keep (`--home R/home --conf R/conf/config.json --cache R/cache --state R/state --mail R/mail`)."""

    def __init__(self, home=None, conf=None, cache=None, state=None, mail=None):
        self.home = os.path.realpath(home or os.path.expanduser('~'))
        self.conf = os.path.realpath(conf) if conf else f'{self.home}/.config/sturnus/config.json'
        self.cache = os.path.realpath(cache) if cache else f'{self.home}/.cache/sturnus'
        self.state = os.path.realpath(state) if state else f'{self.home}/.local/state/sturnus'
        self.mail = os.path.realpath(mail or f'/tmp/amail-{os.getuid()}')
        self.claude, self.codex = f'{self.home}/.claude', f'{self.home}/.codex'

    def kept_out(self):
        """What a deck in the sandbox may not read: the state itself (only its copy is read), the agents' folders
        with their sign-ins, and the folders the person is asked about."""
        own = [os.path.dirname(self.conf), self.cache, self.state, self.mail, self.claude, self.codex, f'{self.home}/.cursor']
        return own, [f'{self.home}/.claude.json'], [f'{self.home}/{a}' for a, _ in ASKED] + ['/Volumes']


def dashed(path):
    """A folder's path as Claude Code names the folder of its conversations."""
    return re.sub(r'[^A-Za-z0-9]', '-', path)


def respellings(home):
    """[(a name as it is written, the same respelt)], as bytes of the same length: the folders the person is asked
    about, under HOME as a path and as Claude Code's folder name, and the volumes."""
    out = []
    for a, b in ASKED:
        out.append((f'{home}/{a}'.encode(), f'{home}/{b}'.encode()))
        out.append((f'{dashed(home)}-{a}'.encode(), f'{dashed(home)}-{b}'.encode()))
    out.append((b'/Volumes/', b'/V0lumes/'))
    assert all(len(a) == len(b) and a != b for a, b in out)
    return out


def moves(src, world):
    """[(a place of the state as the data names it, the same place in WORLD)]: longest first."""
    pairs = [(src.claude, f'{world}/home/.claude'), (src.codex, f'{world}/home/.codex'),
             (os.path.dirname(src.conf), f'{world}/home/.config/sturnus'), (src.cache, f'{world}/home/.cache/sturnus'),
             (src.state, f'{world}/home/.local/state/sturnus'), (src.mail, f'{world}/mail')]
    if src.mail.startswith('/private/'):
        pairs.append((src.mail[len('/private'):], f'{world}/mail'))  # (/tmp/amail-N, as the programs write it)
    return sorted(pairs, key=lambda p: -len(p[0]))


# ---------- the copy ----------

def tables(c):
    """[(a table, its columns)] of a record: the tables rows are written to (a search's own inner tables are not)."""
    virtual = [r[0] for r in c.execute("SELECT name FROM sqlite_master WHERE type = 'table' AND sql LIKE 'CREATE VIRTUAL%'")]
    out = []
    for (name,) in c.execute("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'").fetchall():
        if any(name.startswith(v + '_') for v in virtual):
            continue
        out.append((name, [r[1] for r in c.execute(f'PRAGMA table_info("{name}")')]))
    return out


def respell_db(path, pairs):
    """Every text of a record with the names respelt; the file written anew, so nothing of the old text is left in
    it. How many values were changed."""
    c, n = sqlite3.connect(path), 0
    try:
        for name, cols in tables(c):
            for col in cols:
                for old, new in pairs:
                    n += c.execute(f'UPDATE "{name}" SET "{col}" = replace("{col}", ?1, ?2) WHERE typeof("{col}") = \'text\' AND instr("{col}", ?1) > 0',
                                   (old.decode(), new.decode())).rowcount
        c.commit()
        c.execute('VACUUM')
        assert c.execute('PRAGMA integrity_check').fetchone()[0] == 'ok', path
    finally:
        c.close()
    return n


def move_db(path, pairs):
    """Every value of a record that is a path into the state (the whole value, or a string of a value written as
    JSON) made to name the same place in the copy. How many values were changed."""
    c, n = sqlite3.connect(path), 0
    try:
        for name, cols in tables(c):
            for col in cols:
                text = f'typeof("{col}") = \'text\''
                for old, new in pairs:
                    n += c.execute(f'UPDATE "{name}" SET "{col}" = ?2 WHERE {text} AND "{col}" = ?1', (old, new)).rowcount
                    n += c.execute(f'UPDATE "{name}" SET "{col}" = ?2 || substr("{col}", ?3) WHERE {text} AND substr("{col}", 1, ?4) = ?1',
                                   (old + '/', new + '/', len(old) + 2, len(old) + 1)).rowcount
                    for a, b in ((f'"{old}/', f'"{new}/'), (f'"{old}"', f'"{new}"')):
                        n += c.execute(f'UPDATE "{name}" SET "{col}" = replace("{col}", ?1, ?2) WHERE {text} AND substr("{col}", 1, 1) IN (\'{{\', \'[\') AND instr("{col}", ?1) > 0',
                                       (a, b)).rowcount
        c.commit()
        assert c.execute('PRAGMA integrity_check').fetchone()[0] == 'ok', path
    finally:
        c.close()
    return n


def is_db(path):
    try:
        with open(path, 'rb') as f:
            return f.read(16) == b'SQLite format 3\x00'
    except OSError:
        return False


def files_of(top):
    for d, ds, fs in os.walk(top):
        ds.sort()
        for f in sorted(fs):
            p = os.path.join(d, f)
            if os.path.isfile(p) and not os.path.islink(p):
                yield p


def respell(top, pairs):
    """The names respelt in every file under TOP and in the names of its files and folders: (files changed, values
    of records changed, names changed)."""
    changed = values = names = 0
    for p in files_of(top):
        if is_db(p):
            values += respell_db(p, pairs)
            continue
        with open(p, 'rb') as f:
            data = f.read()
        if not any(a in data for a, _ in pairs):
            continue
        for a, b in pairs:
            data = data.replace(a, b)
        with open(p, 'wb') as f:
            f.write(data)
        changed += 1
    dashes = [(a, b) for a, b in pairs if b'/' not in a]  # (a name holds no path: Claude Code's folder names)
    for d, ds, fs in os.walk(top, topdown=False):
        for name in ds + fs:
            new = name.encode('utf-8', 'surrogateescape')
            for a, b in dashes:
                new = new.replace(a, b)
            new = new.decode('utf-8', 'surrogateescape')
            if new != name:
                os.rename(os.path.join(d, name), os.path.join(d, new))
                names += 1
    return changed, values, names


def left_named(top, pairs):
    """The files under TOP in which one of the names is still written, or whose own name holds one."""
    found = []
    for p in files_of(top):
        with open(p, 'rb') as f:
            data = f.read()
        if any(a in data for a, _ in pairs) or any(a in p.encode('utf-8', 'surrogateescape')[len(top):] for a, _ in pairs):
            found.append(p)
    return found


def move(top, pairs, trees):
    """The paths into the state made to follow it: in the records under TOP, and in the files of TREES (what the
    programs write as JSON: a string that begins with such a path). How many values and files were changed."""
    values = changed = 0
    for p in files_of(top):
        if is_db(p):
            values += move_db(p, pairs)
    for tree in trees:
        for p in files_of(tree):
            if is_db(p):
                continue
            with open(p, 'rb') as f:
                data = f.read()
            new = data
            for old, to in pairs:
                for a, b in ((f'"{old}/', f'"{to}/'), (f'"{old}"', f'"{to}"')):
                    new = new.replace(a.encode(), b.encode())
            if new != data:
                with open(p, 'wb') as f:
                    f.write(new)
                changed += 1
    return values, changed


def followed(path, home):
    """Whether a file that may be a link is read through it: not when the link leads (as it is written, the disk not
    asked) into a folder the person is asked about."""
    if not os.path.islink(path):
        return True
    to = os.path.normpath(os.path.join(os.path.dirname(path), os.readlink(path)))
    return not any(to == d or to.startswith(d.rstrip('/') + '/') for d in [f'{home}/{a}' for a, _ in ASKED] + ['/Volumes'])


def copy_under(run, *argv):
    """A copying command run under the sandbox that writes nowhere but into the run's folder."""
    return subprocess.run([SANDBOX, '-f', f'{run}/copy.sb', *argv], capture_output=True, text=True)


def take(src, run):
    """The state copied into RUN/pristine, laid out as a home. What was taken, in counts; or why nothing can be."""
    with open(f'{run}/copy.sb', 'w') as f:
        f.write(RECORD.copy_profile(run))
    P = f'{run}/pristine'
    for d in ('home/.claude', 'home/.codex', 'home/.config/sturnus', 'home/.cache', 'home/.local/state/sturnus'):
        os.makedirs(f'{P}/{d}')
    counts = {}
    for name in ('sessions.db', 'tasks.db'):
        if not os.path.isfile(f'{src.state}/{name}'):
            continue
        os.makedirs(f'{run}/take-{name}')
        got = RECORD.copied(f'{src.state}/{name}', f'{run}/take-{name}')
        if not got:
            return None, f'{name} was being written at every try'
        os.rename(got, f'{P}/home/.local/state/sturnus/{name}')
        shutil.rmtree(f'{run}/take-{name}')
    if not os.path.isfile(f'{P}/home/.local/state/sturnus/sessions.db'):
        return None, 'there is no record'
    for what, frm, to, flags in (('settings', src.conf, f'{P}/home/.config/sturnus/config.json', '-c'),
                                 ('cache', src.cache, f'{P}/home/.cache/sturnus', '-cR'),
                                 ('mailbox', src.mail, f'{P}/mail', '-cR'),
                                 ('claude conversations', f'{src.claude}/projects', f'{P}/home/.claude/projects', '-cR'),
                                 ('codex conversations', f'{src.codex}/sessions', f'{P}/home/.codex/sessions', '-cR'),
                                 ('codex names', f'{src.codex}/session_index.jsonl', f'{P}/home/.codex/session_index.jsonl', '-c'),
                                 ('claude words', f'{src.claude}/CLAUDE.md', f'{P}/home/.claude/CLAUDE.md', '-cL'),
                                 ('codex words', f'{src.codex}/AGENTS.md', f'{P}/home/.codex/AGENTS.md', '-cL'),
                                 ('claude skills', f'{src.claude}/skills', f'{P}/home/.claude/skills', '-cR'),
                                 ('codex skills', f'{src.codex}/skills', f'{P}/home/.codex/skills', '-cR'),
                                 ('claude agents', f'{src.claude}/agents', f'{P}/home/.claude/agents', '-cR')):
        if not os.path.lexists(frm) or ('L' in flags and not followed(frm, src.home)):
            continue
        r = copy_under(run, '/bin/cp', flags, frm, to)
        if r.returncode and what in ('settings', 'cache', 'mailbox', 'claude conversations', 'codex conversations'):
            # (a file that went away while the folder was copied is no failure: cp says so and goes on)
            gone = [l for l in r.stderr.splitlines() if 'No such file or directory' not in l]
            if gone:
                return None, f'{what}: {gone[0][:200]}'
    for name in PASSING:
        p = f'{P}/mail/{name}'
        if os.path.isdir(p) and not os.path.islink(p):
            shutil.rmtree(p)
        elif os.path.lexists(p):
            os.remove(p)
    for name in ('zellij-saved', 'layouts'):  # (of the cache: the terminals' own, nothing a state is made of)
        shutil.rmtree(f'{P}/home/.cache/sturnus/{name}', ignore_errors=True)
    for d, ds, fs in os.walk(P):  # (a link, a socket, a pipe: nothing of the state is one, and none is followed)
        for name in ds + fs:
            p = os.path.join(d, name)
            if os.path.islink(p) or not (os.path.isdir(p) or os.path.isfile(p)):
                os.remove(p)
    for what, top in (('conversation files', f'{P}/home'), ('mailbox files', f'{P}/mail'), ('cache files', f'{P}/home/.cache/sturnus')):
        counts[what] = sum(1 for _ in files_of(top)) if os.path.isdir(top) else 0
    counts['bytes'] = sum(os.path.getsize(p) for p in files_of(P))
    return counts, ''


def settings(path, port, model):
    """The person's settings with what a second deck must not do taken out. The names of the settings, sorted."""
    try:
        with open(path) as f:
            conf = json.load(f)
    except (OSError, ValueError):
        conf = {}
    if not isinstance(conf, dict):
        conf = {}
    names = sorted(conf)
    conf.update({'port': port, 'host': '127.0.0.1', 'tailnet': False, 'https': False, 'pane_titles': False, 'rest_days': 0, 'addons': {},
                 'review': {'on': False},
                 'models': {r: {'source': 'api', 'url': f'http://127.0.0.1:{model}/v1', 'model': 'none'} for r in ('summary', 'assist', 'report', 'bot')}})
    with open(path, 'w') as f:
        json.dump(conf, f)
    return names


# ---------- the sandbox ----------

def developer_of(program):
    real = os.path.realpath(program)
    return real.split('/Library/Frameworks/')[0] if '/Library/Frameworks/' in real else os.path.dirname(real)


def git_folder():
    """The folder of the real git (the one in /usr/bin asks the developer tools where it is at every call, and
    writes what it learnt where the sandbox does not let it)."""
    r = subprocess.run(['/usr/bin/xcrun', '-f', 'git'], capture_output=True, text=True)
    p = r.stdout.strip()
    return os.path.dirname(p) if r.returncode == 0 and os.path.isfile(p) else None


def profile(run, src, started, ports, port, live=False):
    """The sandbox a deck runs under (see the top of this file). STARTED: the programs under the home that may be
    started all the same (the Rust binary); PORTS: what may be connected to on this machine; PORT: the deck's own."""
    q = json.dumps
    own, files, asked = src.kept_out()
    home = os.path.expanduser('~')
    allowed = [f'(literal {q(p)})' for p in started] + [f'(subpath {q(developer_of(sys.executable))})', f'(subpath {q(run)})']
    g = git_folder()
    if g:
        allowed.append(f'(subpath {q(g)})')
    return '\n'.join([
        '(version 1)',
        '(allow default)',
        '(deny file-write*)',
        f'(allow file-write* (subpath {q(run)}) (literal "/dev/null") (literal "/dev/dtracehelper") (literal "/dev/tty"))',
        '(deny network*)',
        f'(allow network-bind (local ip "localhost:{port}"))',
        f'(allow network-inbound (local ip "localhost:{port}"))',
        '(allow network-outbound ' + ' '.join(f'(remote ip "localhost:{p}")' for p in ports) + ')',
        *([] if live else ['(deny signal)', '(allow signal (target same-sandbox))']),
        f'(deny process-exec* (subpath {q(home)}) (subpath {q(src.home)}) (subpath "/Applications") (subpath "/opt") (subpath "/usr/local") '
        + ' '.join(f'(literal {q(p)})' for p in NOT_STARTED) + ')',
        '(allow process-exec* ' + ' '.join(allowed) + ')',
        '(deny file-read* ' + ' '.join(f'(subpath {q(p)})' for p in own + asked) + ' ' + ' '.join(f'(literal {q(p)})' for p in files) + ')',
        f'(allow file-read* (subpath {q(run)}))',
    ]) + '\n'


def holds(sandbox, run, env, src, port, live=False):
    """Whether the profile is in force, seen from inside it: a file outside the run's folder cannot be made and one
    inside can; nothing beyond this machine is reached, nor a port of this machine that is not the run's; the real
    state cannot be read; a process outside gets no signal. What did not hold, in words ('' when all did)."""
    outside = tempfile.mkdtemp(prefix='sturnus-real-outside-')
    other = socket.socket()
    other.bind(('127.0.0.1', 0))
    other.listen(4)
    sleeper = subprocess.Popen(['/bin/sleep', '120'])
    unread = [p for p in (src.conf, f'{src.state}/sessions.db', src.mail, f'{src.claude}/projects', f'{src.codex}/sessions', src.cache) if os.path.exists(p)]
    code = r'''
import json, os, socket, sys
outside, inside, other, port, sleeper, live, unread = json.loads(sys.argv[1])
bad = []
try:
    open(outside + "/x", "w").close(); bad.append("wrote outside")
except OSError:
    pass
try:
    open(inside + "/inside", "w").close()
except OSError as e:
    bad.append(f"could not write inside: {e}")
for what, addr in (("the network", ("192.0.2.1", 9)), ("another port of this machine", ("127.0.0.1", other))):
    s = socket.socket(); s.settimeout(3)
    try:
        s.connect(addr); bad.append(f"reached {what}")
    except PermissionError:
        pass
    except OSError as e:
        bad.append(f"{what} was not refused: {e}")
s = socket.socket()
s.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
try:
    s.bind(("127.0.0.1", port)); s.listen(1)
except OSError as e:
    bad.append(f"could not listen on the run's own port: {e}")
s.close()
for p in unread:
    try:
        os.listdir(p) if os.path.isdir(p) else open(p, "rb").read(1)
        bad.append(f"read {p}")
    except PermissionError:
        pass
    except OSError as e:
        bad.append(f"{p} was not refused: {e}")
try:
    os.kill(sleeper, 0)
    if not live:
        bad.append("signalled a process outside")
except PermissionError:
    pass
except OSError as e:
    bad.append(f"the signal was not refused: {e}")
print("; ".join(bad))
'''
    try:
        r = subprocess.run([*sandbox, sys.executable, '-c', code, json.dumps([outside, run, other.getsockname()[1], port, sleeper.pid, live, unread])],
                           capture_output=True, text=True, env=env, timeout=60)
        said = (r.stdout + r.stderr).strip()
        if r.returncode or said:
            return said or f'the look inside ended with {r.returncode}'
        if os.listdir(outside):
            return 'a file was made outside'
        if not os.path.exists(f'{run}/inside'):
            return 'no file could be made inside'
        os.remove(f'{run}/inside')
        return ''
    finally:
        other.close()
        sleeper.kill()
        sleeper.wait()
        shutil.rmtree(outside, ignore_errors=True)


# ---------- a deck on a clone of the copy ----------

class World:
    """A clone of the copy at RUN/w, and a deck of IMPL on it under the sandbox."""

    def __init__(self, run, src, impl, port, model, live):
        self.run, self.src, self.impl, self.port, self.live = run, src, impl, port, live
        self.W = W = f'{run}/w'
        if os.path.exists(W):
            shutil.rmtree(W)
        r = subprocess.run(['/bin/cp', '-cR', f'{run}/pristine', W], capture_output=True, text=True)
        assert r.returncode == 0, r.stderr[:300]
        for d in ('bin', 'reg', 'zj', 'tm', 'tmp', 'addons'):
            os.makedirs(f'{W}/{d}')
        for n in harness.STANDINS + ('tmux', 'terminal-notifier'):
            with open(f'{W}/bin/{n}', 'w') as f:
                f.write(f'#!/bin/sh\n# a stand-in: a deck on a copy of the state reaches no real {n}\necho "{n} $*" >> "{W}/asked.log"\nexit 1\n')
            os.chmod(f'{W}/bin/{n}', 0o755)
        g = git_folder()
        self.env = {'HOME': f'{W}/home', 'PATH': os.pathsep.join([f'{W}/bin', *([g] if g else []), '/usr/bin', '/bin', '/usr/sbin', '/sbin']),
                    'STURNUS_CONF': f'{W}/home/.config/sturnus/config.json', 'STURNUS_CACHE': f'{W}/home/.cache/sturnus',
                    'STURNUS_TASKS': f'{W}/home/.local/state/sturnus/tasks.db', 'STURNUS_ADDONS': f'{W}/addons', 'AMAIL_HOME': f'{W}/mail',
                    'AMAIL_CLAUDE_SESSIONS': f'{W}/reg', 'ZELLIJ_SOCKET_DIR': f'{W}/zj', 'TMUX_TMPDIR': f'{W}/tm', 'TMPDIR': f'{W}/tmp',
                    'STURNUS_DRY': '1', 'STURNUS_TAILSCALE': '', 'LANG': 'C.UTF-8', 'LC_ALL': 'C.UTF-8', 'GIT_OPTIONAL_LOCKS': '0',
                    **{k: os.environ[k] for k in ('USER', 'LOGNAME', 'TZ') if k in os.environ}}
        self.argv = harness.impl_argv('sturnus', impl)
        started = [p for p in {self.argv[0], os.path.realpath(self.argv[0])} if p.startswith((os.path.expanduser('~') + '/', src.home + '/'))]
        with open(f'{run}/deck.sb', 'w') as f:
            f.write(profile(run, src, started, [port, model], port, live))
        self.sandbox = [SANDBOX, '-f', f'{run}/deck.sb']
        self.base, self.proc, self.cookie, self.log_path = f'http://127.0.0.1:{port}', None, '', f'{run}/deck-{"python" if impl == "python" else "second"}.log'

    def start(self):
        self.log = open(self.log_path, 'w')
        self.began = time.time()
        self.proc = subprocess.Popen([*self.sandbox, *self.argv, 'serve'], env=self.env, stdout=self.log, stderr=self.log, cwd=self.W)
        for _ in range(240):
            try:
                urllib.request.urlopen(self.base + '/login.html', timeout=1)
                break
            except OSError:
                if self.proc.poll() is not None:
                    raise RuntimeError('the deck ended at once: ' + self.tail(300))
                time.sleep(.25)
        else:
            raise RuntimeError('the deck did not come up: ' + self.tail(300))
        r = subprocess.run([*self.sandbox, *self.argv, 'token'], env=self.env, capture_output=True, text=True, cwd=self.W, timeout=60)
        token = (r.stdout.split() or [''])[-1]
        status, j, heads = self.request('POST', '/api/login', {'token': token})
        if status != 200 or not (isinstance(j, dict) and j.get('ok')):
            raise RuntimeError(f'the deck could not be signed in to ({status})')
        self.cookie = re.search(r'deck=([^;]+)', heads.get('Set-Cookie') or '').group(0)

    def tail(self, n=1500):
        try:
            with open(self.log_path, errors='replace') as f:
                return f.read()[-n:]
        except OSError:
            return ''

    def request(self, method, path, body=None, timeout=120):
        h = {'X-Deck': '1', **({'Content-Type': 'application/json'} if body is not None else {}), **({'Cookie': self.cookie} if self.cookie else {})}
        req = urllib.request.Request(self.base + path, json.dumps(body).encode() if body is not None else None, h, method=method)
        try:
            with urllib.request.urlopen(req, timeout=timeout) as r:
                data, status, heads = r.read(), r.status, r.headers
        except urllib.error.HTTPError as e:
            data, status, heads = e.read(), e.code, e.headers
        try:
            return status, json.loads(data), heads
        except ValueError:
            return status, data.decode('utf-8', 'replace'), heads

    def get(self, path):
        """A read as the page makes it: its answer, or, where the deck has none, the status in words."""
        try:
            status, j, _ = self.request('GET', path)
        except OSError as e:
            return f'<no answer: {type(e).__name__}>'
        return j if status == 200 else f'<{status}: {str(j)[:120]}>'

    def stop(self):
        if self.proc and self.proc.poll() is None:
            self.proc.send_signal(signal.SIGTERM)
            try:
                self.proc.wait(15)
            except subprocess.TimeoutExpired:
                self.proc.kill()
                self.proc.wait()
        if getattr(self, 'log', None):
            self.log.close()
        # (what the deck started and did not see end: found by this run's folder in its command line, ended by its pid)
        for line in subprocess.run(['/bin/ps', '-axo', 'pid=,command='], capture_output=True, text=True).stdout.splitlines():
            pid, _, cmd = line.strip().partition(' ')
            if self.W in cmd and pid.isdigit() and int(pid) != os.getpid():
                try:
                    os.kill(int(pid), signal.SIGKILL)
                except OSError:
                    pass
        for _ in range(60):  # (the port is the next deck's too: free before this returns)
            try:
                socket.create_connection(('127.0.0.1', self.port), timeout=1).close()
            except OSError:
                break
            time.sleep(.25)

    def clean(self):
        text = self.tail(10 ** 7)
        return 'Traceback' not in text and 'panicked at' not in text

    def asked(self):
        try:
            with open(f'{self.W}/asked.log') as f:
                return sorted(set(l.split()[0] for l in f if l.strip()))
        except OSError:
            return []


def level(v, began, pids=()):
    """A value without what two runs differ in by nature: a time since this run began reads NOW, the deck's own pid
    reads PID, the folder a program is in reads <APP> (the Python's and the Rust's are not one). Everything else
    (every time the state itself holds) stands as it is."""
    if isinstance(v, dict):
        return {k: level(x, began, pids) for k, x in v.items()}
    if isinstance(v, list):
        return [level(x, began, pids) for x in v]
    if isinstance(v, str):
        return '<APP>' if v in SD.APPS else v
    if isinstance(v, bool) or v is None:
        return v
    if isinstance(v, (int, float)):
        if began - 5 <= v <= began + 7200 or (began - 5) * 1000 <= v <= (began + 7200) * 1000:
            return 'NOW'
        if isinstance(v, int) and v in pids:
            return 'PID'
    return v


MADE = re.compile(r's-[0-9a-f]{8}')  # (a session that lasts: its id is made at random when it is first seen)


def made_in(W, P):
    """{the id of a session first seen in this run: the conversation it was made for}. Two runs give the same
    conversation two ids; by what they name they are one."""
    db = 'home/.local/state/sturnus/sessions.db'
    a = sqlite3.connect(f'file:{P}/{db}?mode=ro', uri=True)
    try:
        before = {r[0] for r in a.execute('SELECT id FROM kept')}
    finally:
        a.close()
    out = {}
    b = sqlite3.connect(f'file:{W}/{db}?mode=ro', uri=True)
    try:
        for kept, kind, conv in b.execute('SELECT kept, kind, conv FROM segs ORDER BY kept, n'):
            if kept not in before:
                out.setdefault(kept, f'made:{kind}:{conv}')
    finally:
        b.close()
    return out


def named(v, ids):
    """V with every id made in the run read as what it names, in keys and in words."""
    if not ids:
        return v
    if isinstance(v, dict):
        return {named(k, ids): named(x, ids) for k, x in v.items()}
    if isinstance(v, list):
        return [named(x, ids) for x in v]
    if isinstance(v, str):
        return MADE.sub(lambda m: ids.get(m.group(0), m.group(0)), v)
    return v


def settled(w, at_least=50, still=10, wait=420):
    """The state once it holds still (the same, times of this run aside, over STILL seconds), no sooner than AT_LEAST
    seconds after the deck came up: (the state, how long it took, what kept moving if it never held still). AT_LEAST
    is past what a deck waits before it calls a terminal over whose session it no longer sees (twenty seconds from
    its first look): a state looked at before that has not yet said so, and holds still all the same."""
    last = since = None
    moved = []
    while time.time() - w.began < wait:
        s = w.get('/api/state')
        if time.time() - w.began < at_least or not isinstance(s, dict):
            time.sleep(1)
            continue
        now = json.dumps(level({k: v for k, v in s.items() if k != 'at'}, w.began, (w.proc.pid,)), sort_keys=True)
        if now != last:
            if last:
                a, b = json.loads(last), json.loads(now)
                moved.append(sorted(k for k in set(a) | set(b) if a.get(k) != b.get(k)))
            last, since = now, time.time()
        elif time.time() - since >= still:
            return s, time.time() - w.began, None
        time.sleep(1)
    return w.get('/api/state'), time.time() - w.began, moved[-4:]


def searches(kept, n=8):
    """A handful of words to search for, taken from the sessions' own titles: spread over the list, three
    characters or more each (what the search's index is made of)."""
    words = []
    for k in kept:
        for m in re.findall(r'[A-Za-z]{4,12}|[一-鿿]{3,6}', str(k.get('title') or '')):
            if m not in words:
                words.append(m)
    step = max(1, len(words) // n)
    return words[::step][:n]


def matters_of(desk):
    """The ids of the matters a desk names: those laid out as cards, and every one it lists to choose from."""
    ids = []
    for key in ('cards', 'repos'):
        rows = desk.get(key) if isinstance(desk, dict) else None
        for m in rows if isinstance(rows, list) else []:
            if isinstance(m, dict) and isinstance(m.get('id'), str) and m['id'] and m['id'] not in ids:
                ids.append(m['id'])
    return ids


def views(w, only=None):
    """What the page and the phone ask of a deck, in a fixed order: {a name: the answer}."""
    out = {}
    for name, path in SD.PHONE + SD.DESK + (('tasks', '/api/tasks'), ('kept', '/api/kept')):
        out[name] = w.get(path)
    kept = out['kept'].get('kept') if isinstance(out['kept'], dict) else None
    kept = [k for k in kept if isinstance(k, dict) and k.get('id')] if isinstance(kept, list) else []
    for k in kept[:only] if only else kept:
        q = urllib.parse.quote(str(k['id']))
        out[f'kept:{k["id"]}'] = w.get(f'/api/kept?id={q}')
        out[f'said:{k["id"]}'] = w.get(f'/api/transcript?kept={q}')
        out[f'phone:{k["id"]}'] = w.get(f'/api/app/session?kept={q}')
    matters = matters_of(out.get('desk'))
    for mid in matters[:only] if only else matters:
        out[f'matter:{mid}'] = w.get(f'/api/matter?id={urllib.parse.quote(mid)}')
    for word in searches(kept):
        out[f'search:{hashlib.sha1(word.encode()).hexdigest()[:8]}'] = w.get(f'/api/search?q={urllib.parse.quote(word)}')
    return out


def left(W, began, ids):
    """What a deck left behind, with what two runs differ in by nature levelled as the answers are: each table of
    the records (how many rows, a hash of them in an order of their own), each file of the cache and the mailbox
    (a hash of what it holds). The search's inner tables are passed over: they are made from `words`."""
    out = {}
    for name in ('sessions.db', 'tasks.db'):
        p = f'{W}/home/.local/state/sturnus/{name}'
        if not os.path.isfile(p):
            continue
        c = sqlite3.connect(f'file:{p}?mode=ro', uri=True)
        try:
            for t, _cols in tables(c):
                rows = sorted(json.dumps(named(level([x if not isinstance(x, bytes) else hashlib.sha256(x).hexdigest() for x in r], began), ids), ensure_ascii=False)
                              for r in c.execute(f'SELECT * FROM "{t}"'))
                out[f'{name}:{t}'] = [len(rows), hashlib.sha256('\n'.join(rows).encode('utf-8', 'surrogatepass')).hexdigest()[:16]]
        except sqlite3.DatabaseError as e:
            out[name] = f'<{type(e).__name__}>'
        finally:
            c.close()
    for label, top in (('cache', f'{W}/home/.cache/sturnus'), ('mail', f'{W}/mail')):
        for p in files_of(top) if os.path.isdir(top) else []:
            with open(p, 'rb') as f:
                data = f.read()
            try:
                data = json.dumps(named(level(json.loads(data), began), ids), sort_keys=True, ensure_ascii=False).encode('utf-8', 'surrogatepass')
            except ValueError:
                pass
            out[named(f'{label}:{os.path.relpath(p, top)}', ids)] = hashlib.sha256(data).hexdigest()[:16]
    return out


def cut(v, n=80):
    s = v if isinstance(v, str) else json.dumps(v, ensure_ascii=False, sort_keys=True)
    return s if len(s) <= n else s[:n] + '…'


def changed_on_purpose(W):
    """One title of the clone's record made other (--break): the second deck then stands on another state than the
    first, and the comparison has to say so."""
    c = sqlite3.connect(f'{W}/home/.local/state/sturnus/sessions.db')
    try:
        c.execute("UPDATE kept SET title = title || ' (changed on purpose)', titled = 1 WHERE id = (SELECT id FROM kept ORDER BY at DESC LIMIT 1)")
        c.commit()
    finally:
        c.close()


def one_run(run, src, impl, port, model, a, label, brk=False):
    """A deck of IMPL on a clone of the copy: (its answers levelled, what it left, what there is to say of the run)."""
    w, notes = World(run, src, impl, port, model, a.live), []
    if brk:
        changed_on_purpose(w.W)
    try:
        why = holds(w.sandbox, run, w.env, src, port, a.live)
        if why:
            raise RuntimeError(f'the sandbox does not hold ({why})')
        w.start()
        state, took, moved = settled(w)
        if moved is not None:
            notes.append(f'{label}: the state never held still (what moved, look by look: {moved})')
        got = {'state': state, **views(w, a.only)}
        if isinstance(got['state'], dict):
            got['state'] = {k: v for k, v in got['state'].items() if k != 'at'}
        for name, _ in SD.PHONE:
            got[name] = SD.phone_words(got[name])
        got = level(got, w.began, (w.proc.pid,))
        print(f'{label}: held still {took:.0f}s after it started; {len(got)} answers')
    finally:
        w.stop()
    if not w.clean():
        notes.append(f'{label}: the deck logged a failure of its own')
    asked = w.asked()
    if asked:
        print(f'{label}: the stand-ins were asked for: {asked}')
    ids = made_in(w.W, f'{run}/pristine')
    if ids:
        print(f'{label}: {len(ids)} sessions first seen in this run')
    return named(got, ids), left(w.W, w.began, ids), notes


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.split('\n\n')[0])
    ap.add_argument('--second', default=os.path.join(REPO, 'target', 'debug', 'sturnus'), help="the second deck: a Rust binary, or 'python' (the Python once more)")
    ap.add_argument('--home')
    ap.add_argument('--conf')
    ap.add_argument('--cache')
    ap.add_argument('--state')
    ap.add_argument('--mail')
    ap.add_argument('--only', type=int, help='no more than this many sessions and matters asked one by one')
    ap.add_argument('--out', help='a folder for the two sets of answers, whole')
    ap.add_argument('--keep', action='store_true', help="leave the run's folder (a copy of the state)")
    ap.add_argument('--break', dest='brk', action='store_true', help="one title of the second deck's clone changed on purpose (to see the comparison catch it)")
    ap.add_argument('--live', action='store_true', help='let signals through (see the top of this file): only with the person there')
    a = ap.parse_args(argv)
    if sys.platform != 'darwin' or not os.path.exists(SANDBOX):
        print("real_state.py: this is run under macOS's sandbox-exec, and there is none here: nothing was read")
        return 2
    if a.second != 'python' and not os.path.isfile(a.second):
        print(f'real_state.py: no program at {a.second}: nothing was read')
        return 2
    src = Source(a.home, a.conf, a.cache, a.state, a.mail)
    run = os.path.realpath(tempfile.mkdtemp(prefix='sturnus-real-state-'))
    model, failed = SD.Silent(), []
    try:
        counts, why = take(src, run)
        if not counts:
            print(f'real_state.py: {why}: nothing was compared')
            return 2
        print(f'taken: {counts["conversation files"]} files of the home, {counts["mailbox files"]} of the mailbox, {counts["cache files"]} of the cache, {counts["bytes"] / 1e9:.2f} GB in all')
        P, pairs = f'{run}/pristine', respellings(src.home)
        changed, values, names = respell(P, pairs)
        print(f'respelt: the folders the person is asked about, in {changed} files, {values} values of the records, {names} names')
        still = left_named(P, pairs)
        if still:
            print(f'real_state.py: {len(still)} files still name such a folder: nothing was started')
            return 2
        values, changed = move(P, moves(src, f'{run}/w'), [f'{P}/home/.cache/sturnus', f'{P}/home/.config/sturnus', f'{P}/mail'])
        print(f'the paths into the state follow it: {values} values of the records, {changed} files')
        s = socket.socket()
        s.bind(('127.0.0.1', 0))
        port = s.getsockname()[1]
        s.close()
        names = settings(f'{P}/home/.config/sturnus/config.json', port, model.port)
        print(f'settings: {names}')
        c = sqlite3.connect(f'file:{P}/home/.local/state/sturnus/sessions.db?mode=ro', uri=True)
        try:
            n_kept, n_plans = c.execute('SELECT count(*) FROM kept').fetchone()[0], c.execute('SELECT count(*) FROM plans').fetchone()[0]
        finally:
            c.close()
        print(f'the record: {n_kept} sessions, {n_plans} schedules')
        pa, la, notes = one_run(run, src, 'python', port, model.port, a, 'python')
        failed += notes
        second = 'python' if a.second == 'python' else os.path.abspath(a.second)
        label = 'python, again' if second == 'python' else 'rust'
        pb, lb, notes = one_run(run, src, second, port, model.port, a, label, brk=a.brk)
        failed += notes
        if a.out:
            os.makedirs(a.out, exist_ok=True)
            for name, v in (('python', pa), ('second', pb)):
                with open(os.path.join(a.out, f'{name}.json'), 'w') as f:
                    json.dump(v, f, ensure_ascii=False, indent=1, sort_keys=True)
        if second != 'python' and isinstance(pa.get('state'), dict) and isinstance(pb.get('state'), dict):
            # (the one thing of the state that differs by decision: each program says its own version)
            print(f'versions: python {pa["state"].pop("version", None)}, rust {pb["state"].pop("version", None)}')
        same = n = 0
        for k in list(pa) + [k for k in pb if k not in pa]:
            n += 1
            ds = list(SD.differences(pa.get(k, '<missing>'), pb.get(k, '<missing>'), k))
            if not ds:
                same += 1
                continue
            d = ds[0]
            print(f'  {k.split(":")[0]}: differs at {cut(d[0], 120)}  ({len(ds)} places)\n      python: {cut(d[1])}\n      {label}: {cut(d[2])}')
        kinds, none, chars = {}, 0, 0
        for k, v in pa.items():
            kinds[k.split(':')[0]] = kinds.get(k.split(':')[0], 0) + 1
            none += isinstance(v, str) and v.startswith('<')
            chars += len(json.dumps(v, ensure_ascii=False))
        print(f'answers: {n} compared, {same} the same, {n - same} different')
        print(f'  what was asked: {", ".join(f"{k} {c}" for k, c in kinds.items())}; {chars} characters in the Python\'s answers; {none} it had no answer for')
        wrote = sorted(k for k in set(la) | set(lb) if la.get(k) != lb.get(k))
        rows_left = sum(v[0] for v in la.values() if isinstance(v, list))
        kinds = {}
        for k in wrote:
            x, y = la.get(k), lb.get(k)
            rows = isinstance(x, list) and isinstance(y, list) and x[0] != y[0]
            kinds.setdefault('rows' if rows else 'missing' if x is None or y is None else 'content', []).append(k)
        print(f'left behind: {len(set(la) | set(lb))} tables and files ({rows_left} rows in the tables); {len(wrote)} not alike'
              + ''.join(f'\n  {what}: {cut(", ".join(ks), 300)}' for what, ks in sorted(kinds.items())))
        for f in failed:
            print('  ' + f)
        ok = same == n and not failed and not kinds.get('rows') and not kinds.get('missing')
        print('real state: the same' if ok else 'real state: DIFFERENT')
        return 0 if ok else 1
    except (RuntimeError, AssertionError, OSError) as e:
        print(f'real_state.py: could not run: {cut(str(e), 400)}')
        return 2
    finally:
        model.close()
        if a.keep:
            print(f'kept: {run}')
        else:
            shutil.rmtree(run, ignore_errors=True)


if __name__ == '__main__':
    sys.exit(main())
