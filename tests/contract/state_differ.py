"""The state the page polls (GET /api/state) and the file amail reads (deck.json), compared from outside: two
made-up machines are built alike, a deck looks at each, and what the two decks say is compared key by key.

    python3 tests/contract/state_differ.py                    the Python deck on both: must be the same
    python3 tests/contract/state_differ.py --rust BIN         the Python deck on one, the Rust one (BIN) on the other
    python3 tests/contract/state_differ.py --keys sessions,groups,locks,deck.json    only these (deck.json: amail's file)
    --keep: leave the homes and the decks' logs (their folders are printed); --show: print the Python's state as compared
    --break stale|window|lock|rename: make the second machine unlike the first in one way, to see the differ say so

It prints which situations the Python deck's answer shows reached, then, for each key of the state (and deck.json),
"same" or where the two first differ (the path into the value, both sides, cut short), then `state differ: the same`
or `state differ: DIFFERENT`, and ends with 0 or 1. A situation not reached, a deck that does not hold still or logs a
failure of its own, counts as DIFFERENT. A run takes about a minute.

A machine is a home of its own (tests/contract/harness.py's Home: settings, cache, mailbox, record, Claude Code's list
of sessions, HOME, a tmux server of its own under TMUX_TMPDIR) and processes of the test's own: stand-ins under the
names the deck looks for (claude, codex), a small C program built here that sleeps until it is ended by
its pid. Each is started in a pane of that tmux server, or apart from any (under launchd, as a run put in the
background is). The deck takes for its own only the processes whose environment names its mailbox, so the machine's
processes are its windows and nothing else on this machine is. What an agent says, it says through its stand-in: the
hook events are run by the stand-in as its own child (`amail hook`), so amail finds the agent, its parent and its pane
by the process tree as it does for a real one. Times in the past are set in the files amail and the agents keep; only
what the deck reads off a process's own start time is waited for (a Codex window the hooks never named is "silent"
after thirty seconds).

Each situation is checked on the Python's answer (the mark that shows its branch was taken, REACHED below): a differ
that compares two empty states proves nothing. Before comparing, what differs between two homes by nature is put in
words (see `Norm`): the homes' folders, the stand-ins' pids, the ports, the terminals' names, ids made at random,
times (as how long before the state's own time they are), and the order of lists that follow a folder's listing.

Nothing real is reached: no real agent (the homes' stand-ins come first on the PATH, zellij's too), no Zellij at all,
no tmux of the person's (the test's own server, by its socket), no mailbox, record or home folder of his. Every
process is stopped by its pid. Addresses and names are made up.
"""
import argparse
import hashlib
import json
import os
import re
import shlex
import shutil
import signal
import sqlite3
import subprocess
import sys
import tempfile
import threading
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from harness import REFERENCE, Deck, Home  # noqa: E402

HERE = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
AMAIL = os.path.join(REFERENCE, 'amail')
PY = sys.executable
UID = os.getuid()
# (each program's own folder, which the state names (`about.app`): the Python's is reference/, the Rust's this tree)
APPS = (os.path.realpath(HERE), os.path.realpath(REFERENCE))


def apart():
    """A pause after a stand-in begins, where the machine tells a process's beginning only to the clock's tick (Linux:
    a hundredth of a second; a Mac tells it to the microsecond). The deck takes windows the newest first, and two
    begun within one tick stand as the list of processes has them: in one order on one of the two machines compared
    and in another on the other, by nothing but the moment. Two ticks apart, each has a beginning of its own."""
    if sys.platform != 'darwin':
        time.sleep(2 / os.sysconf('SC_CLK_TCK'))


# ---------- the stand-in: a process under an agent's name that starts nothing ----------

STANDIN_C = r'''
/* A stand-in for an agent's process: the name it is run by is its command name (claude, codex). It
   starts nothing real and waits until it is ended. STANDIN_DETACH: it leaves its starter at once (says its pid on
   stdout and goes on under launchd, as a run put in the background does). STANDIN_CTL: a FIFO it reads lines from, each a shell command it runs as a child of its
   own, as an agent runs its hooks and its commands: waited for, or, after a leading '&', left running beside it (its
   pid noted in STANDIN_CTL.pids, its stdin a pipe that ends when this process does). Whatever happens to the test,
   it ends by itself after STANDIN_LIFE seconds (15 minutes). */
#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/wait.h>
#include <unistd.h>

static char line[65536];

int main(void) {
    alarm(getenv("STANDIN_LIFE") ? (unsigned)atoi(getenv("STANDIN_LIFE")) : 900);
    if (getenv("STANDIN_DETACH")) {
        unsetenv("STANDIN_DETACH");
        pid_t c = fork();
        if (c < 0) return 1;
        if (c > 0) { printf("%d\n", (int)c); fflush(stdout); _exit(0); }
        setsid();
        int dn = open("/dev/null", O_RDWR);
        if (dn >= 0) { dup2(dn, 0); dup2(dn, 1); dup2(dn, 2); if (dn > 2) close(dn); }
    }
    char ctl[4096] = "", pids[4200];
    if (getenv("STANDIN_CTL")) snprintf(ctl, sizeof ctl, "%s", getenv("STANDIN_CTL"));
    unsetenv("STANDIN_CTL");
    int fd = *ctl ? open(ctl, O_RDWR) : -1;
    if (fd < 0) for (;;) pause();
    fcntl(fd, F_SETFD, FD_CLOEXEC);
    snprintf(pids, sizeof pids, "%s.pids", ctl);
    FILE *in = fdopen(fd, "r");
    while (fgets(line, sizeof line, in)) {
        size_t n = strlen(line);
        while (n && (line[n - 1] == '\n' || line[n - 1] == '\r')) line[--n] = 0;
        if (!n) continue;
        int bg = line[0] == '&', p[2] = {-1, -1};
        if (bg && pipe(p) != 0) continue;
        pid_t c = fork();
        if (c == 0) {
            if (bg) { dup2(p[0], 0); close(p[0]); close(p[1]); }
            execl("/bin/sh", "sh", "-c", bg ? line + 1 : line, (char *)0);
            _exit(127);
        }
        if (bg) {
            close(p[0]);
            fcntl(p[1], F_SETFD, FD_CLOEXEC);  /* (kept open: the child's stdin ends when this process does) */
            FILE *o = fopen(pids, "a");
            if (o) { fprintf(o, "%d\n", (int)c); fclose(o); }
        } else if (c > 0) {
            while (waitpid(c, 0, 0) < 0 && errno == EINTR) {}
        }
        while (waitpid(-1, 0, WNOHANG) > 0) {}
    }
    for (;;) pause();
}
'''
NAMES = ('claude', 'codex', 'hookrun')  # (hookrun: no agent's name, so the deck passes it over)


def build_standins(d):
    src = os.path.join(d, 'standin.c')
    with open(src, 'w') as f:
        f.write(STANDIN_C)
    subprocess.run(['cc', '-O', '-o', os.path.join(d, 'standin'), src], check=True, capture_output=True)
    for n in NAMES:  # (copies, not links: the command name is the file's own)
        shutil.copy2(os.path.join(d, 'standin'), os.path.join(d, n))
    return d


# ---------- ids, names, times ----------

def sid(n):
    """A Claude Code conversation's id: its first six characters name it on the board when nothing else does."""
    return f'c{n:02d}aaaaa-1111-4111-8111-{n:012d}'


def tid(n):
    """A Codex thread's id: its last six name it."""
    return f'019ae000-1111-7222-8333-aaaaaa{n:06d}'


def iso(t):
    return time.strftime('%Y-%m-%dT%H:%M:%S', time.gmtime(t)) + '.000Z'


HOUR, DAY = 3600, 86400
FIXED = time.mktime((2026, 1, 2, 3, 4, 5, 0, 0, -1))  # (when the made-up repositories' commits and the rollouts' names say they were made)
GIT_DATE = '2026-01-02T03:04:05+00:00'


# ---------- a model that never answers ----------

class Silent:
    """A made-up model address (127.0.0.1) that takes a connection and never answers: the summaries' thread asks it
    about the first session due and waits there (90 seconds, longer than a run), so it does not walk through the
    sessions one every four seconds, each failing at its own moment. What the state says of it holds still."""

    def __init__(self):
        import socket
        self.sock = socket.socket()
        self.sock.bind(('127.0.0.1', 0))
        self.sock.listen(64)
        self.port, self.held = self.sock.getsockname()[1], []
        threading.Thread(target=self.take, daemon=True).start()

    def take(self):
        while True:
            try:
                self.held.append(self.sock.accept()[0])
            except OSError:
                return

    def close(self):
        for c in self.held + [self.sock]:
            try:
                c.close()
            except OSError:
                pass


# ---------- a machine ----------

class Machine:
    """One made-up machine: a home (harness.Home), a tmux server of its own, stand-in processes, and a deck of IMPL."""

    def __init__(self, label, impl, bins, model):
        self.label, self.impl, self.bins = label, impl, bins
        models = {r: {'source': 'api', 'url': f'http://127.0.0.1:{model if r == "summary" else 9}/v1', 'model': 'none'} for r in ('summary', 'assist', 'report', 'bot')}
        self.home = Home({'terminal': 'tmux-window', 'models': models}, short=True, impl=impl)
        self.R = self.home.dir
        self.H = f'{self.R}/home'
        self.W = f'{self.H}/code/workspace'
        os.makedirs(f'{self.R}/ctl')
        os.makedirs(f'{self.R}/tm/tmux-{UID}', mode=0o700)
        self.sock = f'{self.R}/tm/tmux-{UID}/default'
        self.pids, self.panes, self.started = {}, {}, {}  # (role -> its pid; its tmux pane; when it was started)
        self.extra = []  # (pids of what the stand-ins started, ended with them)
        self.groups, self.tmux_pid, self.client, self.drain = set(), None, None, None
        self.deck, self.n = None, 0
        self.last_post = 0

    # ----- settings, files -----

    def config(self, **kw):
        self.home.config.update(kw)
        with open(f'{self.R}/conf/config.json', 'w') as f:
            json.dump(self.home.config, f)

    def write(self, path, text, mtime=None):
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, 'w', encoding='utf-8') as f:
            f.write(text)
        if mtime:
            os.utime(path, (mtime, mtime))
        return path

    def jsonl(self, path, lines, mtime=None):
        return self.write(path, ''.join(json.dumps(x, ensure_ascii=False) + '\n' for x in lines), mtime)

    def git(self, cwd, *args):
        env = {**self.home.env, 'GIT_CONFIG_GLOBAL': '/dev/null', 'GIT_CONFIG_NOSYSTEM': '1', 'GIT_AUTHOR_DATE': GIT_DATE,
               'GIT_COMMITTER_DATE': GIT_DATE, 'GIT_AUTHOR_NAME': 'Test', 'GIT_AUTHOR_EMAIL': 'test@example.invalid',
               'GIT_COMMITTER_NAME': 'Test', 'GIT_COMMITTER_EMAIL': 'test@example.invalid'}
        return subprocess.run(['git', '-C', cwd, *args], env=env, check=True, capture_output=True, text=True).stdout.strip()

    def repo(self, path, commits=1):
        os.makedirs(path, exist_ok=True)
        self.git(path, 'init', '-q', '-b', 'main')
        for i in range(commits):
            self.write(f'{path}/README.md', f'# {os.path.basename(path)}\n' + 'more\n' * i)
            self.git(path, 'add', '-A')
            self.git(path, 'commit', '-q', '-m', f'step {i + 1}')
        return path

    # ----- processes -----

    def tm(self, *args):
        r = subprocess.run(['tmux', '-S', self.sock, '-f', '/dev/null', *args], env=self.home.env, capture_output=True, text=True, timeout=20)
        if r.returncode != 0:
            raise RuntimeError(f'tmux {" ".join(args[:3])}: {r.stderr.strip()}')
        return r.stdout

    def fifo(self, role):
        p = f'{self.R}/ctl/{role}.fifo'
        os.mkfifo(p, 0o600)
        return p

    def pane(self, role, group, prog, args, cwd, ctl=True, env=None):
        """A stand-in in a pane of its own in tmux session GROUP (made when new). Its orders are named for each pane,
        empty when it takes none: what new-session is given is the session's, and every later window would have it."""
        e = []
        for k, v in {'STANDIN_CTL': self.fifo(role) if ctl else '', **(env or {})}.items():
            e += ['-e', f'{k}={v}']
        how = ['new-window', '-t', f'={group}:'] if group in self.groups else ['new-session', '-d', '-s', group, '-x', '160', '-y', '48']
        out = self.tm(*how, '-n', role, '-c', cwd, *e, '-P', '-F', '#{pane_id} #{pane_pid}', '--', f'{self.bins}/{prog}', *args)
        self.groups.add(group)
        pane, pid = out.split()
        if not self.tmux_pid:
            self.tmux_pid = int(self.tm('display-message', '-p', '#{pid}').strip())
        self.panes[role], self.pids[role], self.started[role] = pane, int(pid), time.time()
        apart()
        return int(pid)

    def detached(self, role, prog, args, cwd, ctl=True, env=None):
        """A stand-in under no pane: started apart from this test's own process tree (its parent is launchd)."""
        e = {**self.home.env, 'STANDIN_DETACH': '1', **(env or {})}
        if ctl:
            e['STANDIN_CTL'] = self.fifo(role)
        r = subprocess.run([f'{self.bins}/{prog}', *args], env=e, cwd=cwd, capture_output=True, text=True, timeout=10)
        self.pids[role], self.started[role] = int(r.stdout.split()[0]), time.time()
        apart()
        return self.pids[role]

    def tell(self, role, line):
        """One line into a stand-in's FIFO (it is read once the stand-in has opened it)."""
        end = time.time() + 10
        while True:
            try:
                fd = os.open(f'{self.R}/ctl/{role}.fifo', os.O_WRONLY | os.O_NONBLOCK)
                break
            except OSError:  # (ENXIO: not opened by its reader yet)
                if time.time() > end:
                    raise RuntimeError(f'{self.label}: the stand-in {role} does not read its orders')
                time.sleep(.05)
        try:
            os.write(fd, (line + '\n').encode())
        finally:
            os.close(fd)

    def via(self, role, cmd):
        """A command run by stand-in ROLE as its own child, waited for: its exit code."""
        self.n += 1
        done = f'{self.R}/ctl/{role}.{self.n}.done'
        self.tell(role, f'{cmd}; echo $? > {shlex.quote(done)}')
        end = time.time() + 30
        while time.time() < end:
            try:
                with open(done) as f:
                    t = f.read().strip()
                if t:
                    return int(t)
            except OSError:
                pass
            time.sleep(.02)
        raise RuntimeError(f'{self.label}: {role} did not finish {cmd[:80]}')

    def spawn(self, role, cmd, as_=None):
        """A command stand-in ROLE leaves running beside it, as its child: its pid."""
        pf = f'{self.R}/ctl/{role}.fifo.pids'
        have = len(open(pf).read().split()) if os.path.exists(pf) else 0
        self.tell(role, '&' + cmd)
        end = time.time() + 10
        while time.time() < end:
            got = open(pf).read().split() if os.path.exists(pf) else []
            if len(got) > have:
                pid = int(got[have])
                if as_:
                    self.pids[as_], self.started[as_] = pid, time.time()
                else:
                    self.extra.append(pid)
                return pid
            time.sleep(.02)
        raise RuntimeError(f'{self.label}: {role} started nothing')

    def child(self, parent, role, prog, args, cwd):
        """A stand-in started by another stand-in as its child (a run one session starts), with orders of its own."""
        fifo = self.fifo(role)
        cmd = f'cd {shlex.quote(cwd)} && exec env STANDIN_CTL={shlex.quote(fifo)} {shlex.quote(self.bins + "/" + prog)} ' + ' '.join(map(shlex.quote, args))
        return self.spawn(parent, cmd, as_=role)

    def hook(self, role, kind, event, **p):
        """One hook event as the agent's program sends it: run by its stand-in, as its child."""
        self.n += 1
        f = f'{self.R}/ctl/hook-{self.n}.json'
        with open(f, 'w') as w:
            json.dump({'hook_event_name': event, **p}, w)
        q = shlex.quote
        code = self.via(role, f'{q(PY)} {q(AMAIL)} hook {kind} < {q(f)} > {q(f + ".out")} 2> {q(f + ".err")}')
        if code != 0:
            raise RuntimeError(f'{self.label}: amail hook {kind} {event} failed: {open(f + ".err").read()[-400:]}')

    def stop_one(self, role):
        pid = self.pids.get(role)
        if pid:
            kill(pid)

    # ----- amail -----

    def amail(self, *args, cwd=None):
        r = subprocess.run([PY, AMAIL, *args], cwd=cwd or self.R, env=self.home.env, capture_output=True, text=True, timeout=30)
        if r.returncode != 0:
            raise RuntimeError(f'{self.label}: amail {" ".join(args)}: {r.stderr.strip()[-300:]}')
        if 'post' in args[:3] or 'topic' in args[:3]:
            self.last_post = time.time()
        return r.stdout

    def board_set(self, name, **kv):
        """A board entry's fields set as amail keeps them (times in the past)."""
        f = f'{self.R}/mail/board/{name}.json'
        with open(f) as r:
            e = json.load(r)
        e.update(kv)
        with open(f + '.tmp', 'w') as w:
            json.dump(e, w, ensure_ascii=False)
        os.replace(f + '.tmp', f)

    def reg(self, role, name, n, status, cwd, at=None, entry='cli'):
        """Claude Code's own record of a live session (its registry: one file per process)."""
        ms = int((at or time.time()) * 1000)
        pid = self.pids[role]
        # (`startedAt` is when its process began, as Claude Code writes it: the stand-in's, a moment ago. The Rust program
        # takes a line whose process began long after that for one left behind, its number given to another since)
        with open(f'{self.R}/reg/{pid}.json', 'w') as f:
            json.dump({'pid': pid, 'sessionId': sid(n), 'cwd': cwd, 'startedAt': int(time.time() * 1000), 'kind': 'interactive', 'entrypoint': entry,
                       'name': name, 'status': status, 'updatedAt': ms, 'statusUpdatedAt': ms}, f)

    # ----- the deck -----

    def start_deck(self):
        self.deck = Deck(self.home)

    def state(self):
        return self.deck.get('/api/state')

    def deck_json(self):
        try:
            with open(f'{self.R}/mail/deck.json') as f:
                return json.load(f)
        except (OSError, ValueError):
            return None

    def stop(self, keep=False):
        """The deck, every process of the machine's and its tmux server, each by its pid; the home removed unless KEEP."""
        if self.deck:
            self.deck.stop()
        mine = list(self.pids.values()) + self.extra + ([self.client.pid] if self.client else []) + ([self.tmux_pid] if self.tmux_pid else [])
        for pid in mine:
            kill(pid)
        left = [pid for pid in mine if alive(pid)]
        if left:
            print(f'{self.label}: still running after being ended: {left}', file=sys.stderr)
        if self.drain:
            try:
                os.close(self.drain)
            except OSError:
                pass
        if not keep:
            self.home.remove()


def alive(pid):
    try:
        os.kill(pid, 0)
        return True
    except OSError:
        return False


def kill(pid):
    """A process of this test's, ended by its pid (SIGTERM, then SIGKILL if it is still there after two seconds)."""
    try:
        os.kill(pid, signal.SIGTERM)
    except OSError:
        return
    end = time.time() + 2
    while time.time() < end:
        try:
            os.kill(pid, 0)
        except OSError:
            return
        try:  # (a child of this process: reaped, or it stays a zombie)
            if os.waitpid(pid, os.WNOHANG)[0]:
                return
        except ChildProcessError:
            pass
        time.sleep(.05)
    try:
        os.kill(pid, signal.SIGKILL)
    except OSError:
        pass


def attach_client(m, group):
    """A terminal attached to a tmux session: a tmux client on a pty of its own."""
    master, slave = os.openpty()
    m.client = subprocess.Popen(['tmux', '-S', m.sock, 'attach', '-t', f'={group}'], stdin=slave, stdout=slave, stderr=slave,
                                env={**m.home.env, 'TERM': 'xterm-256color'}, start_new_session=True)
    os.close(slave)
    m.drain = master

    def drain():  # (what the client draws is read and dropped: a full pty would hold it up)
        while True:
            try:
                if not os.read(master, 65536):
                    return
            except OSError:
                return
    threading.Thread(target=drain, daemon=True).start()
    end = time.time() + 10
    while time.time() < end:
        if m.tm('list-clients', '-F', '#{client_pid}').split():
            return
        time.sleep(.05)
    raise RuntimeError(f'{m.label}: the tmux client did not attach')


# ---------- the made-up machine ----------

def build(m):
    """Every situation of the brief, on machine M. The roles: C* Claude Code sessions, X* Codex windows, K* runs
    one session started, APP the Codex desktop app's own service."""
    R, H, W = m.R, m.H, m.W
    now0 = time.time()
    m.config(workspaces=[f'{H}/play'])

    # (folders and repositories: a workspace "code" with two projects, a worktree and a plain folder; a folder of two
    # repositories ("lab"); folders outside any; a configured workspace no session works in)
    alpha = m.repo(f'{W}/alpha', commits=2)
    first = m.git(alpha, 'rev-list', '--max-parents=0', 'HEAD')
    m.git(alpha, 'tag', 'v0.1', first)
    m.git(alpha, 'remote', 'add', 'origin', 'https://example.invalid/team/alpha.git')
    m.git(alpha, 'update-ref', 'refs/remotes/origin/main', first)
    m.git(alpha, 'config', 'branch.main.remote', 'origin')
    m.git(alpha, 'config', 'branch.main.merge', 'refs/heads/main')
    m.git(alpha, 'worktree', 'add', '-q', '-b', 'feature', f'{W}/alpha-feature')
    m.write(f'{W}/alpha-feature/feature.txt', 'on the branch\n')
    m.git(f'{W}/alpha-feature', 'add', '-A')
    m.git(f'{W}/alpha-feature', 'commit', '-q', '-m', 'a feature')
    beta = m.repo(f'{W}/beta')
    m.write(f'{beta}/scratch.txt', 'not committed\n')
    os.makedirs(f'{W}/notes')
    one, two = m.repo(f'{H}/lab/one'), m.repo(f'{H}/lab/two')
    for d in ('scratch', 'scratch2', 'play/sketch', 'projects/demo'):
        os.makedirs(f'{H}/{d}')
    os.makedirs(f'{R}/cache/sum-1')

    # (the processes first: the deck reads their start times, and a Codex window the hooks never named is "silent"
    # only thirty seconds after it opened)
    m.pane('X1', 'beta', 'codex', ['resume', tid(1)], beta)
    m.pane('X2', 'beta', 'codex', ['-C', '../alpha'], beta)
    m.pane('X4', 'beta', 'codex', ['resume', tid(4)], f'{H}/projects/demo', ctl=False)
    m.pane('X5', 'beta', 'codex', [], two, ctl=False)
    m.pane('X7', 'beta', 'codex', ['resume', tid(7)], beta, ctl=False)
    m.pane('X8', 'beta', 'codex', [], one, ctl=False)
    m.detached('APP', 'codex', ['app-server', '--analytics-default-enabled'], H)  # (the desktop app's own service: not the windows' shared one)
    m.pane('C1', 'alpha', 'claude', [], alpha)
    m.pane('C2', 'alpha', 'claude', [], f'{W}/alpha-feature')
    m.pane('C3', 'alpha', 'claude', [], alpha)
    m.pane('C4', 'alpha', 'claude', [], alpha)
    m.pane('C7', 'alpha', 'claude', [], f'{H}/scratch2')
    m.pane('C11', 'alpha', 'claude', [], alpha)
    m.pane('C5', 'misc', 'claude', [], beta)
    m.pane('C10', 'misc', 'claude', [], one)
    m.pane('C12', 'misc', 'claude', [], one)
    m.pane('C13', 'misc', 'claude', [], W)
    m.pane('WEB', 'deck-web-1', 'hookrun', [], H, ctl=False)  # (the browser's own tmux session: no group of its own)
    m.detached('C6', 'claude', [], beta)
    m.detached('C8', 'claude', [], alpha)
    m.detached('C9', 'claude', ['-p', '--model', 'haiku'], f'{R}/cache/sum-1')  # (the deck's own model run)
    m.detached('X3', 'codex', [], one)  # (a window that is closed again before the deck looks)
    attach_client(m, 'alpha')
    # fixed in 0.45.1: a window resumed on a thread no hook named, in a folder where another window's thread stirs
    # after it opened, took that thread by folder and time, lost it to the thread's own window and was left with no
    # row (the Python's); it keeps a row of its own now. That case (window X6, its thread 17) is taken out of what is
    # compared: crates/deck/tests/sessions.rs holds it (a_new_codex_window_takes_no_thread_a_window_holds_by_its_id)

    # (Claude Code's registry, its conversations and sub-agents; the snapshot its background shells start from)
    # (a conversation began five hours ago: the deck reads a timestamp as local time and takes off time.timezone, an
    # hour off in summer time, so its distance is kept well inside one of the buckets times are put in)
    before = now0 - 5 * HOUR
    m.write(f'{H}/.claude/agents/reviewer.md', '---\nname: reviewer\nmodel: sonnet\n---\nReviews.\n')
    m.write(f'{H}/.claude/shell-snapshots/snapshot-zsh-1.sh', 'npm() { read -r x; }\n')
    convs = {}
    for n, cwd, ask, extra in ((1, alpha, 'ship the release', []), (2, f'{W}/alpha-feature', 'write the feature', [
            {'type': 'user', 'message': {'role': 'user', 'content': '<cross-session-message from-name="c1-busy">main moved: rebase</cross-session-message>'},
             'timestamp': iso(before + 600)}]),
            (3, alpha, 'clean the build', []), (4, alpha, 'run the server', []), (5, beta, 'an old task', []), (6, beta, 'done already', []),
            (7, f'{H}/scratch2', 'try something', [{'type': 'assistant', 'message': {'role': 'assistant', 'content': [
                {'type': 'tool_use', 'name': 'Edit', 'input': {'file_path': f'{beta}/README.md'}}]}}]),
            (8, alpha, 'gone soon', []), (9, f'{R}/cache/sum-1', 'summarize this', []), (10, one, 'to be renamed', []), (11, alpha, 'nothing left', []), (12, one, 'quiet a while', []),
            (13, W, 'tidy the workspace', [{'type': 'assistant', 'message': {'role': 'assistant', 'content': [
                {'type': 'tool_use', 'name': 'Edit', 'input': {'file_path': f'{beta}/README.md'}}]}, 'timestamp': iso(before + 60)}]),
            (21, alpha, 'summarize the diff', [])):
        convs[n] = m.jsonl(f'{H}/.claude/projects/{cwd.replace("/", "-")}/{sid(n)}.jsonl', [
            {'type': 'user', 'message': {'role': 'user', 'content': ask}, 'timestamp': iso(before), 'cwd': cwd, 'sessionId': sid(n)},
            {'type': 'assistant', 'message': {'role': 'assistant', 'content': [{'type': 'text', 'text': f'On it: {ask}.'}]},
             'timestamp': iso(before + 30), 'cwd': cwd, 'sessionId': sid(n)}, *extra])
    subs = convs[1][:-6] + '/subagents'
    for aid, typ, meta, last, ago in (('a1a1a1', 'reviewer', {}, 'tool', 0), ('b2b2b2', 'Explore', {}, 'tool', 600),
                                      ('c3c3c3', 'Explore', {'finished': True}, 'tool', 900), ('d4d4d4', 'general-purpose', {}, 'said', 900),
                                      ('e5e5e5', 'Explore', {}, 'user', 2400)):
        t = now0 - ago
        m.write(f'{subs}/agent-{aid}.meta.json', json.dumps({'agentType': typ, 'description': f'look at {aid}', **meta}), mtime=t)
        msg = {'tool': {'type': 'assistant', 'message': {'role': 'assistant', 'content': [{'type': 'tool_use', 'name': 'Grep'}]}},
               'said': {'type': 'assistant', 'message': {'role': 'assistant', 'stop_reason': 'end_turn', 'content': [{'type': 'text', 'text': 'found it'}]}},
               'user': {'type': 'user', 'message': {'role': 'user', 'content': 'go on'}}}[last]
        m.jsonl(f'{subs}/agent-{aid}.jsonl', [{'type': 'user', 'message': {'role': 'user', 'content': 'look'}, 'timestamp': iso(before)}, msg], mtime=t)
    m.working_sub = [f'{subs}/agent-a1a1a1.meta.json', f'{subs}/agent-a1a1a1.jsonl']  # (touched again as the deck starts: at work)

    # (Codex's conversations: a thread's first line says where it began and who runs it; sub-agents name their parent)
    def rollout(n, cwd, originator='codex-tui', source='cli', at=None, name_at=FIXED, mtime=None, **more):
        stamp = time.strftime('%Y-%m-%dT%H-%M-%S', time.localtime(name_at))
        day = time.strftime('%Y/%m/%d', time.localtime(name_at))
        return m.jsonl(f'{H}/.codex/sessions/{day}/rollout-{stamp}-{tid(n)}.jsonl', [
            {'timestamp': iso(at or before), 'type': 'session_meta', 'payload': {'id': tid(n), 'timestamp': iso(at or before), 'cwd': cwd,
                                                                                  'originator': originator, 'cli_version': '0.99.0', 'source': source, **more}},
            {'timestamp': iso((at or before) + 5), 'type': 'response_item', 'payload': {'type': 'message', 'role': 'user', 'content': [{'type': 'input_text', 'text': f'thread {n}'}]}},
            {'timestamp': iso((at or before) + 9), 'type': 'response_item', 'payload': {'type': 'message', 'role': 'assistant', 'content': [{'type': 'output_text', 'text': f'Thread {n} at work.'}]}}],
            mtime)
    rx = {n: rollout(n, cwd) for n, cwd in ((1, beta), (2, alpha), (3, one), (7, beta))}
    rx[4] = rollout(4, beta, mtime=now0 - 600)  # (no hook ever named it: only a window shows it)
    rx[5] = rollout(5, beta, source={'subagent': {'thread_spawn': {'parent_thread_id': tid(1), 'depth': 1, 'agent_nickname': 'Ada', 'agent_role': 'explorer'}}})
    rx[9] = rollout(9, beta, source={'subagent': {'thread_spawn': {'parent_thread_id': tid(5), 'depth': 2, 'agent_nickname': 'Bo', 'agent_role': 'worker'}}})
    rx[8] = rollout(8, alpha, source={'subagent': 'guardian'})  # (a guardian check: no parent named, given to the thread in its folder)
    for n, cwd in ((11, f'{H}/scratch'), (13, alpha), (14, alpha), (15, f'{W}/notes'), (16, f'{H}/scratch')):
        rx[n] = rollout(n, cwd, originator='codex_exec', source='exec')
    rx[12] = rollout(12, two, name_at=m.started['X5'] + 3, mtime=now0 - 600)  # (begun as window X5 opened, never named by a hook)

    # (Claude Code's registry: a live session's process, its name, how it stands)
    m.reg('C1', 'c1-busy', 1, 'busy', alpha)
    m.reg('C2', 'c2-idle', 2, 'idle', f'{W}/alpha-feature')
    m.reg('C3', 'c3-waiting', 3, 'waiting', alpha)  # (opened in alpha; its hooks say it works in beta now)
    m.reg('C4', 'c4-shell', 4, 'shell', alpha)
    m.reg('C11', 'c11-shell', 11, 'shell', alpha)
    m.reg('C7', 'c7-scratch', 7, 'idle', f'{H}/scratch2')
    m.reg('C5', 'c5-stale', 5, 'idle', beta, at=now0 - 25 * HOUR)
    m.reg('C10', 'c10-before', 10, 'idle', one)
    m.reg('C12', 'c12-quiet', 12, 'idle', one, at=now0 - 4.5 * HOUR)
    m.reg('C13', 'c13-top', 13, 'idle', W)
    m.reg('C6', 'c6-ended', 6, 'idle', beta)
    m.reg('C8', 'c8-gone', 8, 'idle', alpha)

    # (what the agents said: each through its own process)
    def claude(role, n, cwd, *events, **kw):
        for ev in events:
            p = {'session_id': sid(n), 'cwd': cwd, 'transcript_path': convs[n]}
            if ev == 'SessionStart':
                p['source'] = 'startup'
            elif ev == 'UserPromptSubmit':
                p['prompt'] = 'go on'
            elif ev in ('PreToolUse', 'PostToolUse'):
                p.update(tool_name=kw.get('tool', 'Bash'), tool_use_id=f'toolu_{n}', tool_input=kw.get('input', {'command': 'make'}))
            elif ev == 'PermissionRequest':
                p.update(tool_name='Bash', tool_input={'command': 'rm -r build'})
            elif ev == 'Stop':
                p['last_assistant_message'] = f'Done with {n}.'
            elif ev == 'SessionEnd':
                p['reason'] = 'exit'
            m.hook(role, 'claude', ev, **p)

    claude('C1', 1, alpha, 'SessionStart', 'UserPromptSubmit', 'PreToolUse', tool='AskUserQuestion', input={'questions': [{'question': 'Tag it now?'}]})
    claude('C2', 2, f'{W}/alpha-feature', 'SessionStart', 'UserPromptSubmit', 'Stop')
    claude('C3', 3, beta, 'SessionStart', 'UserPromptSubmit', 'PreToolUse', 'PermissionRequest')
    claude('C4', 4, alpha, 'SessionStart', 'UserPromptSubmit', 'Stop')
    claude('C11', 11, alpha, 'SessionStart', 'UserPromptSubmit', 'Stop')
    claude('C7', 7, f'{H}/scratch2', 'SessionStart', 'UserPromptSubmit', 'Stop')
    claude('C5', 5, beta, 'SessionStart', 'Stop')
    claude('C10', 10, one, 'SessionStart', 'UserPromptSubmit', 'Stop')
    claude('C12', 12, one, 'SessionStart', 'UserPromptSubmit', 'Stop')
    claude('C13', 13, W, 'SessionStart', 'UserPromptSubmit', 'Stop')
    claude('C6', 6, beta, 'SessionStart', 'UserPromptSubmit', 'Stop', 'SessionEnd')
    claude('C8', 8, alpha, 'SessionStart', 'UserPromptSubmit', 'Stop')
    claude('C9', 9, f'{R}/cache/sum-1', 'SessionStart', 'UserPromptSubmit')
    # (a command C4 left running when its turn ended: a shell of its own, from Claude Code's snapshot)
    snap = f'{H}/.claude/shell-snapshots/snapshot-zsh-1.sh'
    shell = '/bin/zsh' if os.path.exists('/bin/zsh') else '/bin/bash'
    m.spawn('C4', f'exec {shell} -f -c ' + shlex.quote(f"source {snap} && eval 'npm run dev'"))

    # (runs C1 started: a review, a `claude -p` at a permission prompt, two that ended; one put in the background
    # from its pane, its process tree broken; one with no pane and no starter)
    m.child('C1', 'K1', 'codex', ['exec', 'review the diff'], f'{H}/scratch')
    m.child('C1', 'K2', 'claude', ['-p', 'summarize the diff'], alpha)
    m.reg('K2', 'k2-script', 21, 'busy', alpha, entry='sdk-cli')  # (Claude Code lists a `claude -p` run too: not a person's)
    m.child('C1', 'K3', 'codex', ['exec', 'check the tests'], alpha)
    m.child('C1', 'K4', 'codex', ['exec', 'lint'], alpha)
    pidfile = f'{R}/ctl/K5.pid'
    m.via('C1', f'cd {shlex.quote(W + "/notes")} && STANDIN_DETACH=1 STANDIN_CTL={shlex.quote(m.fifo("K5"))} {shlex.quote(m.bins + "/codex")} exec "nightly check" > {shlex.quote(pidfile)}')
    m.pids['K5'], m.started['K5'] = int(open(pidfile).read().split()[0]), time.time()
    m.detached('K6', 'codex', ['exec', 'a cron job'], f'{H}/scratch')

    def codex(role, n, cwd, *events, transcript=True):
        for ev in events:
            p = {'session_id': tid(n), 'cwd': cwd, 'transcript_path': rx[n] if transcript else None, 'model': 'gpt-made-up'}
            if ev == 'SessionStart':
                p['source'] = 'startup'
            elif ev == 'UserPromptSubmit':
                p['prompt'] = 'go'
            elif ev in ('PreToolUse', 'PostToolUse'):
                p.update(tool_name='Bash', tool_use_id=f'call-{n}', tool_input={'command': 'cargo test'})
            elif ev == 'Stop':
                p['last_assistant_message'] = f'Thread {n} done.'
            m.hook(role, 'codex', ev, **p)

    codex('APP', 7, beta, 'SessionStart', 'UserPromptSubmit', 'Stop')  # (run by the desktop app, after window X7 opened on it)
    codex('APP', 6, f'{H}/scratch', 'SessionStart', 'UserPromptSubmit', transcript=False)  # (a thread that keeps no file)
    codex('X1', 1, beta, 'SessionStart', 'UserPromptSubmit', 'PreToolUse', 'PostToolUse', 'Stop')
    codex('X1', 5, beta, 'SessionStart', 'UserPromptSubmit', 'PreToolUse')
    codex('X1', 9, beta, 'SessionStart', 'UserPromptSubmit')
    codex('X2', 2, alpha, 'SessionStart', 'UserPromptSubmit', 'PreToolUse')
    codex('X2', 8, alpha, 'SessionStart', 'UserPromptSubmit')
    codex('X3', 3, one, 'SessionStart', 'UserPromptSubmit', 'Stop')
    codex('K1', 11, f'{H}/scratch', 'SessionStart', 'UserPromptSubmit', 'PreToolUse')
    codex('K3', 13, alpha, 'SessionStart', 'UserPromptSubmit', 'Stop', 'SessionEnd')
    codex('K4', 14, alpha, 'SessionStart', 'UserPromptSubmit', 'Stop', 'SessionEnd')
    codex('K5', 15, f'{W}/notes', 'SessionStart', 'UserPromptSubmit', 'PreToolUse')
    codex('K6', 16, f'{H}/scratch', 'SessionStart', 'UserPromptSubmit', 'PreToolUse')
    claude('K2', 21, alpha, 'SessionStart', 'UserPromptSubmit', 'PreToolUse', 'PermissionRequest')

    # (the processes of what has ended: gone, as they would be)
    for role in ('C6', 'C8', 'C9', 'X3', 'K3', 'K4'):
        m.stop_one(role)

    # (times in the past, in the files amail and Claude Code keep)
    now = time.time()
    names = {e['session']: n for n, e in m.home.board().items()}
    m.board_set(names[tid(3)], at=now - 300, since=now - 300)  # (no window shows it, and it has not stirred for five minutes)
    m.board_set(names[tid(7)], at=m.started['X7'] + 2.5)  # (it stirred after X7 opened on it)
    m.board_set(names[tid(13)], at=now - 600, since=now - 600, turn_end=now - 600)  # (ended ten minutes ago: still shown)
    m.board_set(names[tid(14)], at=now - 2400, since=now - 2400, turn_end=now - 2400)  # (forty minutes ago: hidden)
    m.board_set('c5-stale', at=now - 25 * HOUR, since=now - 25 * HOUR, turn_end=now - 25 * HOUR)
    m.board_set('c12-quiet', at=now - 4.5 * HOUR, since=now - 4.5 * HOUR, turn_end=now - 4.5 * HOUR)
    m.board_set('c6-ended', at=now - 2 * HOUR, since=now - 2 * HOUR)

    # (channels, discussions, mail, push locks, tasks)
    m.amail('--as', 'c1-busy', 'post', 'heads up @c2-idle: main moves', cwd=alpha)
    m.amail('--as', 'user', 'read', '--to', 'alpha')
    m.amail('--as', 'lead', 'post', 'please look at the release notes @user', cwd=alpha)
    out = m.amail('--as', 'c1-busy', 'topic', 'Tabs or spaces', '--invite', 'c2-idle,c3-waiting', 'Argue', 'it.', cwd=alpha)
    old = re.search(r'discussion ([0-9a-f]{6})', m.amail('--as', 'c1-busy', 'topic', 'Old question', 'settled', cwd=alpha)).group(1)
    m.amail('--as', 'c1-busy', 'topic', 'close', old)
    m.amail('--as', 'c2-idle', 'post', '--topic', re.search(r'discussion ([0-9a-f]{6})', out).group(1), 'spaces, plainly')
    m.amail('--as', 'c3-waiting', 'post', 'beta is red', cwd=beta)
    m.amail('--as', 'lead', 'topic', 'Rename me', '--invite', 'c10-before', '--to', 'one', 'Who', 'takes', 'it?')
    m.amail('--as', 'lead', 'send', 'user', 'a word for the person')
    m.amail('--as', 'c1-busy', 'send', 'c2-idle', 'fyi: main moved', '--fyi')
    m.amail('--as', 'lead', 'send', 'c12-quiet', 'are you there?')
    m.amail('--as', 'c1-busy', 'lock', alpha, '--note', 'releasing')
    m.amail('--as', 'c6-ended', 'lock', beta)
    m.amail('--as', 'c12-quiet', 'lock', one)
    m.amail('--as', 'ghost', 'lock', two)
    m.amail('--as', 'c1-busy', 'task', 'add', 'Ship the release', '--now', 'building', '--next', 'tag it', cwd=alpha)
    m.amail('--as', 'c2-idle', 'task', 'add', 'Write the notes', '--status', 'doing', cwd=alpha)
    # (an older amail wrote a sub-agent's file into its session's entry: the deck finds the session's own by its id)
    m.board_set(names[tid(1)], transcript=rx[5])

    # (what a deck before this one left in its cache: summaries, what they asked of the person, a decision. The
    # summaries' own thread finds these up to date: each was made on the conversation as it is)
    basis = lambda n: f'{os.path.getmtime(convs[n]):.0f}'
    cid_ = lambda n: f'claude:{sid(n)}'
    summ = lambda n, title, summary, status, need, ago: {'title': title, 'summary': summary, 'status': status, 'needs_you': need, 'at': now - ago, 'basis': basis(n)}
    m.write(f'{R}/cache/summaries.json', json.dumps({
        cid_(1): summ(1, 'release', 'Building the release.', 'working', 'none', 300),  # (a need that says there is none: none)
        cid_(2): summ(2, 'feature work', 'Wrote the feature; the tests pass.', 'idle', '\u65e0\u9700\u64cd\u4f5c', 300),
        cid_(3): summ(3, 'build cleanup', 'Asked to remove the build folder.', 'waiting_user', '', 300),  # (waiting on the person for nothing it names)
        cid_(4): summ(4, 'dev server', 'Started the dev server.', 'waiting_user', 'approve the deploy', 300),  # (an ask still open)
        cid_(11): summ(11, 'naming', 'Asked for a name.', 'waiting_user', 'pick a name', 900)}, ensure_ascii=False))  # (ticked off since)
    m.write(f'{R}/cache/asks.json', json.dumps([
        {'id': 'a4a4a4a4a4a4', 'sid': cid_(4), 'name': 'c4-shell', 'what': 'approve the deploy', 'quote': 'May I deploy?', 'at': now - 300},
        {'id': 'b5b5b5b5b5b5', 'sid': cid_(11), 'name': 'c11-shell', 'what': 'pick a name', 'quote': 'What should it be called?', 'at': now - 900,
         'done': now - 120, 'by': 'user'}]))
    m.write(f'{R}/cache/decisions.json', json.dumps([{'sid': cid_(1), 'name': 'c1-busy', 'what': 'ship on Friday', 'by': 'user', 'why': 'the release train', 'at': now - 900}]))


def break_stale(m):
    """(a break) The stale session stirred a moment ago."""
    now = time.time()
    m.board_set('c5-stale', at=now, since=now, turn_end=now)
    m.reg('C5', 'c5-stale', 5, 'idle', f'{m.W}/beta', at=now)


def break_window(m):
    """(a break) The window the hooks never named is closed before the deck looks."""
    m.stop_one('X4')


def break_lock(m):
    """(a break) The lock held by no session is let go."""
    m.amail('--as', 'ghost', 'unlock', f'{m.H}/lab/two')


BREAKS = {'stale': break_stale, 'window': break_window, 'lock': break_lock, 'rename': None}  # (rename: the second look does not rename)


def second_look(m):
    """While the deck runs: a Claude Code session renamed in its own program (its registry says the new name)."""
    pid = m.pids['C10']
    f = f'{m.R}/reg/{pid}.json'
    with open(f) as r:
        e = json.load(r)
    e['name'] = 'c10-after'
    with open(f + '.tmp', 'w') as w:
        json.dump(e, w)
    os.replace(f + '.tmp', f)


# ---------- what is compared, put in words ----------

def key_of(kind, p):
    return f'{kind}-{hashlib.sha1(os.path.realpath(p).encode()).hexdigest()[:12]}'


class Norm:
    """What differs between two homes by nature, put in words: the home's folder (<ROOT>), the stand-ins' folder
    (<BIN>), the program's own folder (<APP>: the Python's and the Rust's are not one since brief 25), the deck's
    port, the terminals' names, the pids of the test's processes (PID:<role>), the keys made of a folder's path
    (p:/d:/w: and the path), ids made at random (by what they name: a discussion by its title, a task by its title,
    a session that lasts by its conversation, a mail and a post by their words), the rollout file of a window as it
    opened (its time in its name), and times: as how far before the state's own time they are (T0: within three
    minutes; T-m: within the hour; T-h: within the day; T-d: longer; T+: later)."""

    def __init__(self, m, bins):
        self.m, self.root, self.bins = m, m.R, bins
        self.pids = {pid: role for role, pid in m.pids.items()}
        self.pids.update({pid: 'child' for pid in m.extra})
        if m.client:
            self.pids[m.client.pid] = 'tmux-client'
        if m.tmux_pid:
            self.pids[m.tmux_pid] = 'tmux-server'
        self.map = {}
        for d, ds, _ in os.walk(m.H):
            rel = os.path.relpath(d, m.R)
            self.map[key_of('p', os.path.join(d, '.git'))] = f'p:{rel}'  # (of a plain folder: the key it would have as a repository)
            if '.git' in ds:
                self.map[key_of('p', os.path.join(d, '.git'))[2:]] = f'lock:{rel}'  # (a push lock's file: the repository's hash alone)
                ds.remove('.git')
            self.map[key_of('d', d)] = f'd:{rel}'
            self.map[key_of('w', d)] = f'w:{rel}'
        base = f'{m.R}/mail/channels'
        for ch in os.listdir(base) if os.path.isdir(base) else []:
            for sub, label in (('topics', 'topic'), ('posts', 'post')):
                for f in os.listdir(f'{base}/{ch}/{sub}') if os.path.isdir(f'{base}/{ch}/{sub}') else []:
                    x = load(f'{base}/{ch}/{sub}/{f}')
                    if isinstance(x, dict) and x.get('id'):
                        self.map[x['id']] = f'{label}:' + str(x.get('title') or x.get('text') or '')[:24]
        for box in os.listdir(f'{m.R}/mail/mail') if os.path.isdir(f'{m.R}/mail/mail') else []:
            for sub in ('new', 'cur'):
                d = f'{m.R}/mail/mail/{box}/{sub}'
                for f in os.listdir(d) if os.path.isdir(d) else []:
                    x = load(f'{d}/{f}')
                    if isinstance(x, dict) and x.get('id'):
                        self.map[str(x['id'])] = f'mail:{x.get("from")}>{x.get("to")}:{str(x.get("text") or "")[:16]}'
        for db, sql, label in ((m.home.tasks_db, 'SELECT id, title FROM tasks', 'task'),
                               (m.home.sessions_db, "SELECT kept, kind || ':' || conv FROM segs", 'kept'),
                               (m.home.sessions_db, 'SELECT id, name FROM kept', 'kept')):
            try:
                with sqlite3.connect(f'file:{db}?mode=ro', uri=True) as c:
                    for a, b in c.execute(sql):
                        self.map.setdefault(a, f'{label}:{b}')
            except sqlite3.Error:
                pass
        self.port = str(m.home.port)

    def text(self, s):
        s = s.replace(self.root, '<ROOT>').replace(self.root.replace('/private/', '/', 1), '<ROOT>').replace(self.bins, '<BIN>')
        s = s.replace(self.root.replace('/', '-'), '-<ROOT>')  # (Claude Code's folder for a project's conversations: its path, dashed)
        s = s.replace(f'127.0.0.1:{self.port}', '127.0.0.1:PORT')
        s = re.sub(r'rollout-\d{4}-\d\d-\d\dT\d\d-\d\d-\d\d-', 'rollout-TIME-', s)
        s = re.sub(r'/sessions/\d{4}/\d\d/\d\d/', '/sessions/DATE/', s)
        s = re.sub(r'/dev/(?:ttys?\d+|pts/\d+)', '/dev/TTY', s)  # (a terminal's device: a Mac's ttys012, a Linux's pts/12)
        s = re.sub(r'[pdw]-[0-9a-f]{12}|t-[0-9a-f]{6}|[sw]-[0-9a-f]{8}|(?<![0-9a-f-])[0-9a-f]{6,12}(?![0-9a-f-])',
                   lambda x: self.map.get(x.group(0), x.group(0)), s)
        # (not in a word of hex with a letter in it, a commit's short hash or an id made at random: its digits are a process
        # number of one of the two homes by chance, which a machine that has begun its numbers anew has of three digits)
        s = re.sub(r'(?<![0-9a-f])(?=\d*[a-f])[0-9a-f]{6,40}(?![0-9a-f])|(?<![\d.])\d{3,7}(?![\d.])',
                   lambda x: f'PID:{self.pids[int(x.group(0))]}' if x.group(0).isdigit() and int(x.group(0)) in self.pids else x.group(0), s)
        s = re.sub(r'(?<![\d.])1[5-9]\d{8}(\.\d+)?(?![\d.])', 'T', s)
        return s

    def time(self, v, ref):
        d = v - ref
        return 'T+' if d >= 180 else 'T0' if d > -180 else 'T-m' if d > -HOUR else 'T-h' if d > -DAY else 'T-d'

    def value(self, v, ref, key=None):
        if isinstance(v, dict):
            return {self.text(k): self.value(x, ref, k) for k, x in v.items()}
        if isinstance(v, list):
            return [self.value(x, ref) for x in v]
        if isinstance(v, bool) or v is None:
            return v
        if isinstance(v, (int, float)):
            if 1.5e9 <= v <= 2.5e9:
                return self.time(v, ref)
            if 1.5e12 <= v <= 2.5e12:
                return self.time(v / 1000, ref)
            if isinstance(v, int) and (key in ('pid', 'window_pid', 'parent_pid', 'proc') or v in self.pids):
                return f'PID:{self.pids[v]}' if v in self.pids else 'PID?'
            return v
        if isinstance(v, str):
            if v in APPS:
                return '<APP>'
            s = self.text(v)
            return 'ID' if re.fullmatch(r'[0-9a-f]{8,12}', s) else s
        return v


# (lists that follow a folder's listing, where the two homes' files are named apart: compared in a sorted order)
LISTED = ('locks', 'lock_issues')


def own_order(rows):
    """Whether the sessions that last stand as the page lists them: the pinned and the running ones, then the rest,
    each newest first by the home's own clock (`at`).

    That is what their order says, and it is all two homes can be held to: sessions that stirred a tenth of a second
    apart — as C10's and the Codex thread window X7 looks at do, started one after the other by this script — stand
    in one order in one home and in the other order in the other, by which was a moment sooner there. So each home's
    list is checked against its own times, and the two lists are compared as sorted ones (as the phone's are)."""
    key = [(not (r.get('pinned') or r.get('live')), -(r.get('at') or 0)) for r in rows if isinstance(r, dict)]
    return len(key) == len(rows) and key == sorted(key)
# (what the phone is shown, made of the same state: read once that holds still, and compared as keys of their own)
PHONE = (('app', '/api/app/state'), ('phone.inbox', '/api/phone/inbox'), ('phone.summary', '/api/phone/summary'))
# (what the matters' page is shown of the same sessions and the same record: the desk, the words said, what is
# remembered, the model of the whole)
DESK = (('desk', '/api/desk'), ('words', '/api/words'), ('mem', '/api/mem'), ('model', '/api/model'))


def phone_words(v):
    """A view of the phone's without what differs between two homes by nature: `rev` (a hash of the whole view), an
    item's id (a hash that takes in the moment its prompt came: named here by the session it opens), the order of
    the locks (a folder's listing) and of the sessions that last (by moments the two homes made apart); and without
    the program's version (the state's own is not compared either)."""
    if not isinstance(v, dict):
        return v
    v = {k: x for k, x in v.items() if k != 'rev'}
    if isinstance(v.get('machine'), dict):
        v['machine'] = {k: x for k, x in v['machine'].items() if k != 'version'}
    for name in ('inbox', 'items'):
        if isinstance(v.get(name), list):
            v[name] = [{**i, 'id': f'item:{i.get("open_url")}'} if isinstance(i, dict) else i for i in v[name]]
    for name in ('locks', 'kept'):
        if isinstance(v.get(name), list):
            v[name] = sorted(v[name], key=lambda x: json.dumps(x, sort_keys=True))
    return v


def settled(m, why, at_least=8, still=4.5, wait=45):
    """The state and deck.json once they hold still: the same, put in words, over STILL seconds (two looks of the
    deck at least), and no sooner than AT_LEAST seconds after the deck started. After WAIT: what it has, and why not
    (with the keys that kept changing)."""
    begin, last, since, n, moved = time.time(), None, None, Norm(m, m.bins), []
    while time.time() - begin < wait:
        try:
            s, d = m.state(), m.deck_json()
        except Exception as e:  # (a deck that answers no more: said by the caller)
            return None, None, f'{why}: {e!r}'
        if time.time() - m.deck_started < at_least:
            time.sleep(.5)
            continue
        n = Norm(m, m.bins)  # (the record's rows are made as the deck goes: read again)
        now = (json.dumps(n.value({k: v for k, v in s.items() if k != 'at'}, s.get('at') or time.time()), sort_keys=True),
               json.dumps(n.value({k: v for k, v in (d or {}).items() if k != 'at'}, (d or {}).get('at') or time.time()), sort_keys=True))
        if now != last:
            if last:
                a, b = json.loads(last[0]), json.loads(now[0])
                moved.append(sorted(k for k in set(a) | set(b) if a.get(k) != b.get(k)) + (['deck.json'] if last[1] != now[1] else []))
            last, since = now, time.time()
        elif time.time() - since >= still:
            return s, d, ''
        time.sleep(.5)
    return s, d, f'{why}: not still after {wait}s (what moved, look by look: {moved[-6:]})'


def put_in_words(m, state, dj, keys):
    n = Norm(m, m.bins)
    out = {}
    for k in keys:
        if k == 'deck.json':
            v = n.value(dj, (dj or {}).get('at') or 0) if dj is not None else None
            if isinstance(v, dict):
                v.pop('at', None)
        elif k not in state:
            v = '<missing>'
        else:
            v = n.value(state[k], state.get('at') or time.time(), k)
            if k in LISTED and isinstance(v, list):
                v = sorted(v, key=lambda x: json.dumps(x, sort_keys=True))
            if k == 'kept' and isinstance(v, list) and isinstance(state[k], list):
                # (in its own order: compared as a sorted list. Not: left as it is, and said, so that it differs)
                v = (sorted(v, key=lambda x: json.dumps(x, sort_keys=True)) if own_order(state[k])
                     else [f'<{m.R}: the sessions that last are not newest first by their own times>'] + v)
            if k in dict(PHONE):
                v = phone_words(v)
        out[k] = v
    return out


def going_on(m, s, d, other):
    """New in 0.56.0: a session whose turn is over while something it started goes on is at work (`busy_back`), and what
    runs is listed (`jobs`); a sub-agent is over once its session's process is not the one it ran under. The Python
    knows neither. Its answer (S, D: its state and deck.json, of the machine M) is brought to that here by what it says
    itself: idle and either a command left running (`bg`) or a run of its own at work. So the Rust deck is held to
    exactly those rows and no others, wherever they are shown; of the commands it lists (OTHER: its state) only the
    words are compared, the Python having no more of them (`bg`)."""
    rows = [x for x in s.get('sessions') or [] if isinstance(x, dict)]
    runs = {x.get('parent_id') for x in rows if (x.get('sub') or x.get('from')) and x.get('state') == 'working'}
    on = [x for x in rows if x.get('state') == 'idle' and ((x.get('bg') and not x.get('stale')) or x['id'] in runs)]
    ids = {x['id'] for x in on}
    for x in on:
        x['busy_back'] = True
        v = ((d or {}).get('sessions') or {}).get(x.get('name'))
        if v:
            v.update(state='working', label='working', back=True)
    for x in rows:
        if x.get('bg'):
            x['jobs'] = list(x['bg'])
    for x in other.get('sessions') or []:
        if isinstance(x, dict) and x.get('jobs'):
            x['jobs'] = [' '.join((j.get('cmd') or j.get('what') or '').split())[:200] for j in x['jobs']]
    began = {m.pids[role]: at for role, at in m.started.items()}
    for x in rows:
        for a in x.get('subs') or []:
            if a.get('state') != 'done' and (a.get('at') or 0) < began.get(x.get('pid'), 0):
                a.update(state='done', stopped=True)
    app = s.get('app')
    if isinstance(app, dict):
        # (as the page has them: by how they stand, within that by when they began, and those that began at one moment
        # as the state lists them)
        rank, place = {'waiting': 0, 'working': 1, 'idle': 2}, {x['id']: i for i, x in enumerate(rows)}  # (`app_rank`)

        def by(x):
            return rank.get(x.get('standing'), 3), x.get('born') or 0, place.get(x.get('id'), len(place))
        listed = app.get('sessions') or []
        orderly = listed == sorted(listed, key=by)  # (else left as it is, and so different)
        kept = {k['id'] for k in s.get('kept') or [] if k.get('live') in ids}
        for x in app.get('sessions') or []:
            if x.get('id') in ids:
                x['standing'] = 'working'
        for k in app.get('kept') or []:
            if k.get('id') in kept:
                k['standing'] = 'working'
        if orderly:
            app['sessions'] = sorted(listed, key=by)
    summary = s.get('phone.summary')
    if isinstance(summary, dict):
        more = sum(1 for x in on if not (x.get('hidden') or x.get('unknown')))
        n = summary['metrics'][1]['value']
        summary['metrics'][1]['value'] = str(int(n) + more)
        summary['headline'] = summary['headline'].replace(f'{n} 个会话在工作', f'{int(n) + more} 个会话在工作')


def goes_by(s, d, other, homes=('', '')):
    """New with the person's rules for their agents (brief 71): amail's file says by which project's and which
    workspace's rules a session goes (`matter`, `space`, and the `folder` it was opened in; `session`, the conversation
    this is said of), and where each workspace is (`spaces`). The Python's has none of it. It is said here by what its own
    state (S; D: its deck.json) has of them, its list of the sessions that last and its workspaces, so that the Rust deck
    is held to exactly that. Of a session the page does not list (one that ended, a name given up) no state says which of
    those that last it is: what the Rust deck's file (OTHER) says of it is taken, in the words of this home (HOMES: the
    Rust deck's folder, and this one's)."""
    if not isinstance(d, dict):
        return
    kept = {k.get('id'): k for k in s.get('kept') or [] if isinstance(k, dict)}
    listed = {x.get('name'): kept.get(x.get('kept')) for x in s.get('sessions') or []}
    talks = {x.get('name'): x.get('session') for x in s.get('sessions') or []}
    for name, v in (d.get('sessions') or {}).items():
        k = listed.get(name)
        if k:
            v.update(space=k.get('space') or '', folder=k.get('folder') or '',
                     matter=(k.get('matter') or {}).get('id') or '', session=talks.get(name))
        elif name not in listed:
            said = ((other or {}).get('sessions') or {}).get(name) or {}
            v.update({w: said[w].replace(*homes) for w in ('space', 'folder', 'matter') if w in said})
            if 'session' in said:
                v['session'] = said['session']
    d['spaces'] = {sp['id']: [p.get('path') for p in sp['places']] for sp in s.get('spaces') or []
                   if not sp.get('archived') and isinstance(sp.get('places'), list)}


def was_called(s):
    """New in 0.66.0: a project says by which other keys what was noted in it may be found (`was`): a repository, by the one
    its folder has while it is none; a plain folder, by the one it would have as a repository. The Python's has none of
    it. It is said here of each project of its own state (S), so that the Rust deck is held to exactly that."""
    for p in (s.get('projects') or {}).values():
        if isinstance(p, dict) and p.get('path'):
            other = ('d', p['path']) if str(p.get('key')).startswith('p-') else ('p', os.path.join(p['path'], '.git'))
            p['was'] = [key_of(*other)]


def differences(a, b, path='', but=()):
    """Every place A and B differ, in order: (path, a's side, b's side). Lists of rows with ids are paired by id. BUT:
    keys of dicts passed over wherever they are (what a part not yet ported would have set)."""
    if isinstance(a, dict) and isinstance(b, dict):
        for k in list(a) + [k for k in b if k not in a]:
            if k in but:
                continue
            if k not in b:
                yield f'{path}.{k}', a[k], '<missing>'
            elif k not in a:
                yield f'{path}.{k}', '<missing>', b[k]
            else:
                yield from differences(a[k], b[k], f'{path}.{k}', but)
        return
    if isinstance(a, list) and isinstance(b, list):
        rows = a and b and all(isinstance(x, dict) and 'id' in x for x in a + b)
        if rows:
            ia, ib = [x['id'] for x in a], [x['id'] for x in b]
            if set(ia) != set(ib):
                yield f'{path}[ids]', sorted(set(ia) - set(ib), key=str), sorted(set(ib) - set(ia), key=str)
            elif ia != ib:
                yield f'{path}[order]', ia, ib
            bb = {x['id']: x for x in b}
            for x in a:
                if x['id'] in bb:
                    yield from differences(x, bb[x['id']], f'{path}[{x["id"]}]', but)
            return
        for i in range(max(len(a), len(b))):
            if i >= len(a):
                yield f'{path}[{i}]', '<missing>', b[i]
            elif i >= len(b):
                yield f'{path}[{i}]', a[i], '<missing>'
            else:
                yield from differences(a[i], b[i], f'{path}[{i}]', but)
        return
    if a != b or type(a) is not type(b):
        yield path, a, b


def first_difference(a, b, path='', but=()):
    """Where A and B first differ: (path, a's side, b's side), or None."""
    return next(differences(a, b, path, but), None)


def short(v, n=150):
    s = json.dumps(v, ensure_ascii=False, sort_keys=True) if not isinstance(v, str) else repr(v)
    return s if len(s) <= n else s[:n] + '…'


# ---------- reached: each situation's mark, looked for in the Python's answer ----------

def reached(m, state, dj):
    """[(situation, reached, the keys it shows in)] on machine M's state and deck.json (the Python's)."""
    ss = state.get('sessions') or []
    by = {s['name']: s for s in ss}
    pid = m.pids
    dk = (dj or {}).get('sessions') or {}
    board = m.home.board()
    ZH = {'shell': '\u540e\u53f0\u8fd8\u6709\u5728\u8dd1\u7684', 'fileless': '\u4e34\u65f6\u7ebf\u7a0b', 'unknown': '\u6765\u6e90\u4e0d\u660e',
          'exited': '\u5df2\u7ecf\u9000\u51fa', 'quiet': '4 \u5c0f\u65f6\u6ca1\u52a8\u9759', 'guard': '\u5b88\u62a4\u68c0\u67e5',
          'woken': '\uff08\u8bd5\u7528\uff0c\u6ca1\u6709\u771f\u7684\u53eb\u9192\uff09c12-quiet'}
    codex = lambda n: next((s for s in ss if s.get('session') == tid(n) and not s.get('unknown')), None)
    window = lambda role: next((s for s in ss if s['id'] == f'codex-window:{pid[role]}'), None)
    g = lambda s, k: (s or {}).get(k)
    sub_states = sorted(a.get('state') + ('/stopped' if a.get('stopped') else '') for a in g(by.get('c1-busy'), 'subs') or [])
    boards = state.get('boards') or {}
    alpha = next((b for b in boards.values() if b.get('name') == 'alpha'), {})
    one = next((b for b in boards.values() if b.get('name') == 'one'), {})
    issues = {i.get('holder'): i.get('why') for i in state.get('lock_issues') or []}
    projects = state.get('projects') or {}
    pa = next((p for p in projects.values() if p.get('name') == 'alpha'), {})
    facts = pa.get('facts') or {}
    groups = state.get('groups') or {}
    k1, k5, k6 = codex(11), codex(15), codex(16)
    return [
        ('claude: busy in the registry (working, its pane found live)', g(by.get('c1-busy'), 'cc_status') == 'busy' and g(by.get('c1-busy'), 'state') == 'working'
         and g(by.get('c1-busy'), 'loc_live') is True, 'sessions'),
        ('claude: at a question of its own tool (AskUserQuestion pending: waits on the person)', g(dk.get('c1-busy'), 'state') == 'waiting', 'deck.json'),
        ('claude: idle in the registry', g(by.get('c2-idle'), 'cc_status') == 'idle' and g(by.get('c2-idle'), 'state') == 'idle', 'sessions'),
        ('claude: waiting in the registry, at a permission prompt by the board (waiting_for, asking)', g(by.get('c3-waiting'), 'state') == 'waiting'
         and bool(g(by.get('c3-waiting'), 'waiting_for')) and bool(g(by.get('c3-waiting'), 'asking')), 'sessions'),
        ("claude: 'shell' with a command left running (bg)", g(by.get('c4-shell'), 'bg') == ['npm run dev'], 'sessions'),
        ("claude: 'shell' with nothing found running (bg: the words for it)", g(by.get('c11-shell'), 'bg') == [ZH['shell']], 'sessions'),
        ('claude: one the registry does not list, at a prompt by the board (a `claude -p` another session started)',
         g(by.get(f'claude-{sid(21)[:6]}'), 'state') == 'waiting' and bool(g(by.get(f'claude-{sid(21)[:6]}'), 'asking'))
         and g(by.get(f'claude-{sid(21)[:6]}'), 'parent') == 'c1-busy' and 'cc_status' not in by.get(f'claude-{sid(21)[:6]}', {'cc_status': 1}), 'sessions'),
        ('claude: one that ended (hidden; exited in deck.json)', 'c6-ended' not in by and g(dk.get('c6-ended'), 'state') == 'ended', 'sessions, deck.json'),
        ('claude: one whose process is gone (hidden; gone in deck.json)', 'c8-gone' not in by and g(dk.get('c8-gone'), 'state') == 'gone', 'sessions, deck.json'),
        ("claude: one in the deck's cache folder (left out everywhere)", f'claude-{sid(9)[:6]}' in board and f'claude-{sid(9)[:6]}' not in by
         and f'claude-{sid(9)[:6]}' not in dk, 'sessions, deck.json'),
        ('claude: sub-agents (working, quiet, done three ways, one cut off)', sub_states == ['done', 'done', 'done/stopped', 'quiet', 'working']
         and any(a.get('model') == 'sonnet' for a in g(by.get('c1-busy'), 'subs') or []), 'sessions'),
        ('claude: renamed in its own program (on the page by its new name; its places on channels and discussions moved)',
         'c10-after' in by and 'c10-after' in (one.get('members') or []) and 'c10-before' not in (one.get('members') or [])
         and any('c10-after' in (t.get('members') or []) for t in one.get('topics') or []), 'sessions, boards'),
        ('claude: a day without a stir (stale)', g(by.get('c5-stale'), 'stale') is True, 'sessions'),
        ('codex: a window showing a thread by its resume id', g(codex(1), 'window_pid') == pid['X1'] and (g(codex(1), 'loc') or {}).get('pane') == m.panes['X1'], 'sessions'),
        ("codex: an entry naming a sub-agent's file (an older amail's): its own file found by its id", g(codex(1), 'transcript') is None
         and (board.get(f'codex-{tid(1)[-6:]}') or {}).get('transcript', '').endswith(f'{tid(5)}.jsonl') and g(codex(1), 'state') == 'idle', 'sessions'),
        ('summaries left by a deck before: a need that says there is none; waiting on the person for nothing named; an ask open; one ticked off',
         g(by.get('c1-busy'), 'needs_you') == '' and g(by.get('c2-idle'), 'needs_you') == '' and g(by.get('c2-idle'), 'title') == 'feature work'
         and g(by.get('c3-waiting'), 'status') == '' and g(by.get('c4-shell'), 'needs_you') == 'approve the deploy' and len(g(by.get('c4-shell'), 'asks') or []) == 1
         and g(by.get('c4-shell'), 'status') == 'waiting_user' and g(by.get('c11-shell'), 'needs_you') == '' and g(by.get('c11-shell'), 'status') == ''
         and g(dk.get('c2-idle'), 'summary') == 'Wrote the feature; the tests pass.', 'sessions, deck.json, decisions'),
        ('codex: a window and a thread that fit by folder and time (codex -C: the folder it names)', g(codex(2), 'window_pid') == pid['X2'], 'sessions'),
        ('codex: a thread no window shows any more (gone after two minutes)', codex(3) is None and g(dk.get(f'codex-{tid(3)[-6:]}'), 'state') == 'gone', 'sessions, deck.json'),
        ('codex: a window the hooks never named, its thread by its resume id; silent after thirty seconds', g(window('X4'), 'session') == tid(4)
         and bool(g(window('X4'), 'silent')), 'sessions'),
        ('codex: a window the hooks never named, its thread begun as it opened (codex_launch_thread)', g(window('X5'), 'session') == tid(12), 'sessions'),
        ('codex: a window with no thread at all', window('X8') is not None and g(window('X8'), 'session') is None, 'sessions'),
        # fixed in 0.45.1: "a window resumed on an unnamed thread, in a folder where another window's thread stirred: no
        # row of its own" is taken out (window X6, above)
        ('codex: a sub-agent thread with its parent (and its own sub-agent, shown with the top)', g(codex(5), 'parent') == f'codex-{tid(1)[-6:]}'
         and g(codex(5), 'sub') == 'Ada \u00b7 explorer' and g(codex(9), 'parent') == f'codex-{tid(1)[-6:]}', 'sessions'),
        ('codex: a guardian check naming no parent, given to the thread in its folder', g(codex(8), 'parent') == f'codex-{tid(2)[-6:]}'
         and g(codex(8), 'sub') == ZH['guard'], 'sessions'),
        ('codex: a thread with no file (a short-lived thread: hidden)', codex(6) is None and g(dk.get(f'codex-{tid(6)[-6:]}'), 'title') == ZH['fileless'], 'sessions, deck.json'),
        ('codex: a thread another program runs while a window looks at it (looks)', g(g(codex(7), 'looks'), 'pid') == pid['X7'], 'sessions'),
        ('runs: started by another session (parent, parent_id, from)', g(k1, 'parent') == 'c1-busy' and bool(g(k1, 'parent_id')) and bool(g(k1, 'from')), 'sessions'),
        ('runs: one ended ten minutes ago, still shown with its starter', g(codex(13), 'parent') == 'c1-busy' and g(codex(13), 'state') == 'ended', 'sessions'),
        ('runs: one ended forty minutes ago, hidden', codex(14) is None and g(dk.get(f'codex-{tid(14)[-6:]}'), 'state') == 'ended', 'sessions, deck.json'),
        ('runs: headless, its process tree broken: its starter found by the pane it came from', g(k5, 'parent') == 'c1-busy'
         and board.get(f'codex-{tid(15)[-6:]}', {}).get('parent') is None and bool(g(k5, 'from')), 'sessions'),
        ('runs: headless with neither a starter nor a pane (origin)', g(k6, 'origin') == ZH['unknown'] and not g(k6, 'parent'), 'sessions'),
        ('where: in a project of a workspace (project, workspace, branch, born from its conversation)', (g(by.get('c1-busy'), 'project') or '').startswith('p-')
         and bool(g(by.get('c1-busy'), 'workspace')) and g(by.get('c1-busy'), 'branch') == 'main' and g(by.get('c1-busy'), 'attrib') == 'cwd', 'sessions'),
        ('where: in a worktree (its branch, its work folder)', g(by.get('c2-idle'), 'branch') == 'feature' and (g(by.get('c2-idle'), 'work') or '').endswith('/alpha-feature'), 'sessions'),
        ('where: opened in one project, working in another (home)', g(by.get('c3-waiting'), 'attrib') == 'home', 'sessions'),
        ("where: at a workspace's top, its project by the files it edits", g(by.get('c13-top'), 'attrib') == 'files', 'sessions'),
        ('where: outside any workspace, placed with its parent', g(k1, 'attrib') == 'parent' and bool(g(k1, 'workspace')), 'sessions'),
        ('where: outside any workspace, placed with its group', g(by.get('c7-scratch'), 'attrib') == 'group', 'sessions'),
        ('where: the workspaces (two with sessions, a configured one) and their projects with git facts', {w.get('name') for w in state.get('workspaces') or []} >= {'code', 'lab', 'play'}
         and facts.get('tag') == 'v0.1' and facts.get('url') == 'https://example.invalid/team/alpha' and facts.get('ahead') == 1
         and any(w.get('branch') == 'feature' and w.get('ahead') == 1 for w in facts.get('works') or []), 'workspaces, projects'),
        ('terminals: a tmux server of the test\'s own, a client attached, the browser\'s own session no group', 'tmux:alpha' in groups and 'tmux:deck-web-1' not in groups
         and len((groups.get('tmux:alpha') or {}).get('clients') or []) == 1 and (state.get('terminal') or {}).get('way') == 'tmux-window', 'groups, muxes, terminal'),
        ('channels: posts read and unread, a call to the person, a discussion open and one closed', alpha.get('unread') == 4 and alpha.get('calls') == 1
         and sorted(bool(t.get('closed')) for t in alpha.get('topics') or []) == [False, True], 'boards'),
        ('mail to the person (inbox)', any(x.get('text') == 'a word for the person' for x in state.get('inbox') or []), 'inbox'),
        ('locks: held by a live session, an ended one, one quiet for hours, one by no session', len(state.get('locks') or []) == 4
         and ZH['exited'] in (issues.get('c6-ended') or '') and ZH['quiet'] in (issues.get('c12-quiet') or '') and 'ghost' in issues
         and 'c1-busy' not in issues, 'locks, lock_issues'),
        ('mail that should not wait wakes an idle reader (a trial deck only says so)', any(e.get('text') == ZH['woken'] for e in state.get('events') or []), 'events'),
        ("what sessions said to each other (Claude Code's cross-session message, amail's mail)", any(t.get('via') == 'claude' for t in state.get('talk') or [])
         and any(t.get('via') == 'amail' for t in state.get('talk') or []), 'talk'),
    ]


# ---------- a run ----------

def main():
    ap = argparse.ArgumentParser(description=__doc__.split('\n\n')[0])
    ap.add_argument('--rust', help='the Rust binary for the second machine (else the Python deck on both)')
    ap.add_argument('--keys', help='only these keys of the state (and deck.json, if named), comma-separated')
    ap.add_argument('--keep', action='store_true', help='leave the homes, the decks\' logs and the stand-ins')
    ap.add_argument('--all', action='store_true', help='every difference of a key, not only its first')
    ap.add_argument('--but', help='keys passed over wherever they are, comma-separated (what a part not yet ported sets: proc,acct,…)')
    ap.add_argument('--show', action='store_true', help="print the Python's state as it is compared")
    ap.add_argument('--break', dest='brk', choices=sorted(BREAKS), help='the second machine made unlike the first in one way (to see the differ catch it)')
    a = ap.parse_args()
    t0 = time.time()
    bins = build_standins(os.path.realpath(tempfile.mkdtemp(prefix='st-bin-', dir='/tmp')))
    model, machines, failed = Silent(), [], []
    try:
        ma = Machine('python', 'python', bins, model.port)
        machines.append(ma)
        mb = Machine('rust' if a.rust else 'python, again', os.path.abspath(a.rust) if a.rust else 'python', bins, model.port)
        machines.append(mb)
        return compare(a, t0, ma, mb, machines, failed)
    except Exception as e:  # (a machine that could not be made, a deck that did not come up: no answer to compare)
        print(f'state differ: could not run: {e}', file=sys.stderr)
        print('state differ: DIFFERENT')
        return 1
    finally:
        for m in machines:
            try:
                m.stop(keep=a.keep)
            except Exception as e:
                print(f'{m.label}: stopping: {e!r}', file=sys.stderr)
        model.close()
        if a.keep:
            print('kept:', [m.R for m in machines], bins)
        else:
            shutil.rmtree(bins, ignore_errors=True)


def compare(a, t0, ma, mb, machines, failed):
    """Both machines made, both decks started and looked at twice, and what they say compared: the exit code."""
    errors = {}

    def make(m):
        try:
            build(m)
        except BaseException as e:  # (said below, once both have stopped)
            errors[m.label] = e
    threads = [threading.Thread(target=make, args=(m,)) for m in machines]
    for t in threads:
        t.start()
    for t in threads:
        t.join()
    if errors:
        raise next(iter(errors.values()))
    if a.brk and BREAKS[a.brk]:
        BREAKS[a.brk](mb)
    built = time.time() - t0
    # (the Codex windows the hooks never named are "silent" thirty seconds after they opened; what was posted is
    # more than amail's look back (ten seconds) old, so the decks call nobody in for it as they start)
    first = min(min(m.started.values()) for m in machines)
    wait = max(32 - (time.time() - first), 12 - (time.time() - max(m.last_post for m in machines)), 0)
    time.sleep(wait)
    for m in machines:
        for f in m.working_sub:
            os.utime(f)
        m.start_deck()
        m.deck_started = time.time()
    looks = {}
    for m in machines:
        s, d, why = settled(m, f'{m.label}: the first look')
        if why:
            failed.append(why)
        print(f'{m.label}: the first look held still {time.time() - m.deck_started:.0f}s after the deck started')
    for m in machines:
        if not (a.brk == 'rename' and m is mb):
            second_look(m)
    for m in machines:
        s, d, why = settled(m, f'{m.label}: the second look', at_least=0)
        if why:
            failed.append(why)
        s = s or {}
        for name, path in PHONE + DESK:
            try:
                s[name] = m.deck.get(path)
            except Exception as e:  # (a deck that has no such view says so in the comparison)
                s[name] = f'<{path}: {e!r}>'[:300]
        try:  # (`sturnus check` on the same machine, beside its running deck as an install runs it: its exit code and its line)
            r = m.home.sturnus('check', timeout=120)
            s['check'] = [r.returncode, r.stdout, r.stderr[-300:] if r.returncode else '']
        except Exception as e:
            s['check'] = f'<check: {e!r}>'[:300]
        looks[m.label] = (s, d)
        print(f'{m.label}: the deck held still {time.time() - m.deck_started:.0f}s after it started')
        if a.keep:
            with open(f'{m.R}/state.json', 'w') as f:
                json.dump({'state': s, 'deck.json': d}, f, ensure_ascii=False, indent=1)
    sa, da = looks[ma.label]
    sb, db = looks[mb.label]
    keys = [k.strip() for k in a.keys.split(',')] if a.keys else list(dict.fromkeys(list(sa) + [k for k in sb if k not in sa])) + ['deck.json']
    keys = [k for k in keys if k != 'at']
    # fixed in 0.45.1: a deck on a mailbox other than the usual one (as both here are) does not tell of a Codex service
    # that reports to the usual mailbox, the person's own; the Python's did, when one runs on the machine. That word of
    # a silent window is levelled, on the Python deck's side only, to what is right now; the Rust deck's is compared as
    # it is (crates/deck/tests/sessions.rs holds it: a_trial_deck_does_not_tell_of_the_person_s_own_codex_service)
    usual = (f'/tmp/amail-{UID}', os.path.realpath(f'/tmp/amail-{UID}'))
    for m, s_ in ((ma, sa), (mb, sb)):
        if m.impl != 'python':
            continue
        for row in s_.get('sessions') or []:
            if isinstance(row, dict) and isinstance(row.get('silent'), dict) and row['silent'].get('why') == 'elsewhere' \
                    and row['silent'].get('home') in usual:
                row['silent'] = {'why': 'hooks'}
        # (Cursor, which the Rust deck knows no more after 0.54.0: the Python names it among the agents of the machine,
        # the commands that start one and the kinds the phone may start, whatever runs there)
        if isinstance(s_.get('agents'), list):
            s_['agents'] = [x for x in s_['agents'] if x.get('kind') != 'cursor']
        if isinstance(s_.get('launch'), dict):
            s_['launch'].pop('cursor', None)
        if isinstance(s_.get('app'), dict) and isinstance(s_['app'].get('kinds'), list):
            s_['app']['kinds'] = [x for x in s_['app']['kinds'] if x != 'cursor']
    met = reached(ma, sa, da)
    if ma.impl == 'python' and mb.impl != 'python':
        going_on(ma, sa, da, sb)
        goes_by(sa, da, db, (mb.R, ma.R))
        was_called(sa)
    wa, wb = put_in_words(ma, sa, da, keys), put_in_words(mb, sb, db, keys)
    if a.show:
        print(json.dumps(wa, ensure_ascii=False, indent=1, sort_keys=True))
    # (what was reached: on the Python's answer)
    print(f'situations (on the Python deck\'s answer):')
    missed = 0
    for what, ok, where in met:
        print(f'  {"reached" if ok else "NOT REACHED"}: {what}  [{where}]')
        missed += not ok
    print('compared:')
    same = True
    but = tuple(x.strip() for x in (a.but or '').split(',') if x.strip())
    for k in keys:
        ds = list(differences(wa[k], wb[k], k, but))
        if ds:
            same = False
            for d in ds[:200 if a.all else 1]:
                print(f'  {k}: differs at {d[0]}\n      python: {short(d[1])}\n      other:  {short(d[2])}')
            if len(ds) > 1:
                print(f'  {k}: {len(ds)} differences in all' + ('' if a.all else ' (--all lists them)'))
        else:
            print(f'  {k}: same')
    if list(k for k in sa if k in sb) != list(k for k in sb if k in sa):
        same = False
        print(f'  (the keys of the state in another order: python {list(sa)}; other {list(sb)})')
    for m in machines:
        ok, tail = m.deck.clean()
        if not ok:
            failed.append(f'{m.label}: the deck logged a failure of its own:\n{tail}')
        real = [l for l in m.home.asked() if l.split()[0] in ('codex', 'cursor-agent', 'pi', 'tailscale', 'zellij')]
        if real:
            print(f'  ({m.label}: the stand-ins were asked {sorted(set(real))[:6]})')
    print(f'took {time.time() - t0:.0f}s (built in {built:.0f}s, waited {wait:.0f}s for the windows to be old enough)')
    for f in failed:
        print('  ' + f, file=sys.stderr)
    if missed:
        print(f'state differ: {missed} situation(s) NOT REACHED', file=sys.stderr)
    print('state differ: the same' if same and not missed and not failed else 'state differ: DIFFERENT')
    return 0 if same and not missed and not failed else 1


def load(f):
    try:
        with open(f) as o:
            return json.load(o)
    except (OSError, ValueError):
        return None


if __name__ == '__main__':
    sys.exit(main())
