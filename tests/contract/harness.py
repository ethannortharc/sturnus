"""Contract tests: Sturnus looked at only from outside, so that the same tests hold for the Python program and for
the Rust one that takes its place.

    STURNUS_IMPL=python python3 -m unittest discover -s tests/contract -t .     (the default)
    STURNUS_IMPL=rust   python3 -m unittest discover -s tests/contract -t .     (needs `cargo build`; STURNUS_BIN names another binary)

A test here starts a deck (or runs `sturnus` / `amail` as commands) in a temporary folder of its own and looks at what
comes out: HTTP answers, command output and exit codes, files and database rows left behind. It never imports the
program. What a test starts from is made by public means only: the commands themselves, hook events on stdin, HTTP
calls, conversation files in the agents' own formats (reference/tests/fake_agent.py writes Claude Code's), rows written to the
SQLite files with plain SQL.

Nothing real is reached: no real agent (stand-ins named claude, codex, cursor-agent, pi are first on the PATH and note
what they were asked), no Tailscale (a stand-in too), no Zellij or tmux of the person's (sockets in the temporary
folder), no mailbox, record or home folder of his. A deck is stopped by its PID."""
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
import unittest
import urllib.error
import urllib.request

HERE = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
# (the Python version, kept as what the Rust is held to: its `sturnus`, `amail` and modules, and its tests)
REFERENCE = os.path.join(HERE, 'reference')
IMPL = os.environ.get('STURNUS_IMPL') or 'python'
FAKE_AGENT = os.path.join(REFERENCE, 'tests', 'fake_agent.py')
# (the agents, Tailscale and Zellij; and what the command line would ask of the machine itself: how the service stands
# (`status`), a browser opened (`open`). None of the person's is reached: each writes down that it was asked, and fails)
STANDINS = ('claude', 'codex', 'cursor-agent', 'pi', 'tailscale', 'zellij', 'launchctl', 'systemctl', 'open', 'xdg-open')


def impl_argv(program, impl=None):
    """How `sturnus` or `amail` of the implementation under test is started. IMPL: 'python', 'rust', or the path of a
    Rust binary (a differential run names one per home); none: STURNUS_IMPL's."""
    impl = impl or IMPL
    if impl == 'python':
        # (the deck through sealed.py, which keeps the machine's own Tailscale out of its reach: see there)
        sealed = [os.path.join(os.path.dirname(os.path.abspath(__file__)), 'sealed.py')] if program == 'sturnus' else []
        return [sys.executable, *sealed, os.path.join(REFERENCE, program)]
    binary = os.path.abspath(impl) if impl != 'rust' else os.environ.get('STURNUS_BIN') or os.path.join(HERE, 'target', 'debug', 'sturnus')
    if program == 'sturnus':
        return [binary]
    # (the same program, started by the name amail, as an install has it: a link to `sturnus`. In a folder of its
    # own: beside the binary cargo puts the mail crate's own `amail`, which is not what a release holds)
    link = os.path.join(os.path.dirname(binary), 'as-installed', 'amail')
    if not os.path.islink(link) or os.path.realpath(link) != os.path.realpath(binary):
        os.makedirs(os.path.dirname(link), exist_ok=True)
        tmp = f'{link}.{os.getpid()}'
        os.symlink(binary, tmp)
        os.replace(tmp, link)
    return [link]


def free_port():
    with socket.socket() as s:
        s.bind(('127.0.0.1', 0))
        return s.getsockname()[1]


class Home:
    """A machine of its own in a temporary folder: home, settings, cache, mailbox, record, stand-ins. `env` is the
    environment everything of a test runs in."""

    def __init__(self, config=None, short=False, impl=None):
        # (short: a tmux or Zellij socket's path has a limit; impl: whose deck and commands, see impl_argv)
        self.impl = impl
        self.dir = os.path.realpath(tempfile.mkdtemp(prefix='st-' if short else 'sturnus-contract-', dir='/tmp' if short else None))
        for d in ('home', 'conf', 'cache', 'mail', 'state', 'reg', 'tm', 'zj', 'bin', 'proj'):
            os.makedirs(f'{self.dir}/{d}')
        for n in STANDINS:
            with open(f'{self.dir}/bin/{n}', 'w') as f:
                f.write(f'#!/bin/sh\n# a stand-in: a contract test reaches no real {n}\necho "{n} $*" >> "{self.dir}/asked.log"\nexit 1\n')
            os.chmod(f'{self.dir}/bin/{n}', 0o755)
        self.port = free_port()
        self.config = {'port': self.port, 'host': '127.0.0.1', 'tailnet': False, 'https': False, 'pane_titles': False, 'rest_days': 0, 'addons': {},
                       'models': {r: {'source': 'api', 'url': 'http://127.0.0.1:9/v1', 'model': 'none'} for r in ('summary', 'assist', 'report', 'bot')},
                       'review': {'on': False}, **(config or {})}
        with open(f'{self.dir}/conf/config.json', 'w') as f:
            json.dump(self.config, f)
        keep = {k: v for k, v in os.environ.items() if not k.startswith(('TMUX', 'ZELLIJ', 'STURNUS', 'AMAIL', 'CLAUDE', 'CODEX', 'CURSOR', 'ANTHROPIC', 'OPENAI'))}
        self.env = {**keep, 'HOME': f'{self.dir}/home', 'PATH': f'{self.dir}/bin' + os.pathsep + keep.get('PATH', ''),
                    'STURNUS_CONF': f'{self.dir}/conf/config.json', 'STURNUS_CACHE': f'{self.dir}/cache', 'STURNUS_TASKS': f'{self.dir}/state/tasks.db',
                    'STURNUS_ADDONS': f'{self.dir}/conf/addons', 'AMAIL_HOME': f'{self.dir}/mail', 'AMAIL_CLAUDE_SESSIONS': f'{self.dir}/reg',
                    'ZELLIJ_SOCKET_DIR': f'{self.dir}/zj', 'TMUX_TMPDIR': f'{self.dir}/tm', 'STURNUS_DRY': '1', 'LANG': 'C.UTF-8', 'LC_ALL': 'C.UTF-8',
                    # (no Tailscale at all: on macOS both programs look for the app at its fixed place before the PATH, so
                    # the stand-in there would be passed by. The Rust reads this; the Python is started through sealed.py)
                    'STURNUS_TAILSCALE': '',
                    'FAKE_HOME': f'{self.dir}/home/.claude/projects', 'FAKE_AMAIL': os.path.join(REFERENCE, 'amail') if (impl or IMPL) == 'python' else impl_argv('amail', impl)[0]}
        self.proj = f'{self.dir}/proj'
        self.sessions_db = f'{self.dir}/state/sessions.db'
        self.tasks_db = f'{self.dir}/state/tasks.db'

    # ---------- commands ----------

    def run(self, program, *args, stdin=None, cwd=None, env=None, timeout=60):
        """`sturnus …` or `amail …` run to its end: the finished process (returncode, stdout, stderr)."""
        return subprocess.run([*impl_argv(program, self.impl), *args], input=stdin, capture_output=True, text=True, cwd=cwd or self.proj, timeout=timeout,
                              env={**self.env, **(env or {})})

    def amail(self, *args, **kw):
        return self.run('amail', *args, **kw)

    def sturnus(self, *args, **kw):
        return self.run('sturnus', *args, **kw)

    def hook(self, agent, event, **payload):
        """One hook event as the agent's own program sends it: what amail answered, as JSON, or None for nothing."""
        r = self.run('amail', 'hook', agent, stdin=json.dumps({'hook_event_name': event, 'cwd': self.proj, **payload}), timeout=30)
        if r.returncode != 0:
            raise AssertionError(f'amail hook {agent} {event} failed: {r.stderr[-400:]}')
        return json.loads(r.stdout) if r.stdout.strip() else None

    def git_project(self, path=None):
        """A git repository with one commit, in `proj` unless another place is named."""
        path = path or self.proj
        os.makedirs(path, exist_ok=True)
        git = lambda *a: subprocess.run(['git', '-C', path, '-c', 'user.name=Test', '-c', 'user.email=test@example.invalid', *a], check=True, capture_output=True, env=self.env)
        subprocess.run(['git', 'init', '-q', '-b', 'main', path], check=True, env=self.env)
        with open(f'{path}/README.md', 'w') as f:
            f.write('# a project\n')
        git('add', '-A')
        git('commit', '-q', '-m', 'first')
        return path

    # ---------- files and rows ----------

    def board(self):
        """Every session on the board, by name."""
        out, d = {}, f'{self.dir}/mail/board'
        for n in sorted(os.listdir(d)) if os.path.isdir(d) else []:
            if n.endswith('.json'):
                with open(os.path.join(d, n)) as f:
                    e = json.load(f)
                out[e.get('name') or n[:-5]] = e
        return out

    def rows(self, db, sql, *args):
        """Rows of one of the SQLite files (`sessions` or `tasks`), read without touching it, as dicts."""
        path = {'sessions': self.sessions_db, 'tasks': self.tasks_db}.get(db, db)
        c = sqlite3.connect(f'file:{path}?mode=ro', uri=True)
        c.row_factory = sqlite3.Row
        try:
            return [dict(r) for r in c.execute(sql, args)]
        finally:
            c.close()

    def asked(self):
        """What the stand-ins were asked, a line each: tests say which of these they expect."""
        try:
            with open(f'{self.dir}/asked.log') as f:
                return f.read().splitlines()
        except OSError:
            return []

    def remove(self):
        shutil.rmtree(self.dir, ignore_errors=True)


class Deck:
    """A deck of the implementation under test, running in a Home. Signed in as the page is."""

    def __init__(self, home):
        self.home, self.base = home, f'http://127.0.0.1:{home.port}'
        self.log_path = f'{home.dir}/deck.log'
        self.log = open(self.log_path, 'w')
        self.proc = subprocess.Popen([*impl_argv('sturnus', home.impl), 'serve'], env=home.env, stdout=self.log, stderr=self.log, cwd=home.dir)
        for _ in range(160):
            try:
                urllib.request.urlopen(self.base + '/login.html', timeout=1)
                break
            except OSError:
                if self.proc.poll() is not None:
                    raise AssertionError('the deck ended at once:\n' + self.tail())
                time.sleep(.25)
        else:
            self.stop()
            raise AssertionError('the deck did not come up:\n' + self.tail())
        try:
            token = home.sturnus('token').stdout.split()[-1]
            status, j, headers = self.request('POST', '/api/login', {'token': token}, cookie='')
            assert status == 200 and j.get('ok'), (status, j)
            self.cookie = re.search(r'deck=([^;]+)', headers.get('Set-Cookie') or '').group(0)
        except BaseException:
            self.stop()  # (a deck that came up and could not be signed in to is not left running)
            raise

    def tail(self, n=2000):
        self.log.flush()
        with open(self.log_path) as f:
            return f.read()[-n:]

    def request(self, method, path, body=None, cookie=None, headers=None, raw=False, timeout=40):
        """One request as the page makes it: (status, the answer, its headers). The answer is JSON read, or with `raw`
        the bytes as they came. The headers are found by their names whatever case they came in (a browser does the
        same; the two implementations write them differently)."""
        h = {'X-Deck': '1', **({'Content-Type': 'application/json'} if body is not None else {}), **(headers or {})}
        cookie = self.cookie if cookie is None else cookie
        if cookie:
            h['Cookie'] = cookie
        req = urllib.request.Request(self.base + path, json.dumps(body).encode() if body is not None else None, h, method=method)
        try:
            with urllib.request.urlopen(req, timeout=timeout) as r:
                data, status, heads = r.read(), r.status, r.headers
        except urllib.error.HTTPError as e:
            data, status, heads = e.read(), e.code, e.headers
        if raw:
            return status, data, heads
        try:
            return status, json.loads(data), heads
        except ValueError:
            return status, data.decode('utf-8', 'replace'), heads

    def get(self, path, **kw):
        """A read as the page makes it: the JSON answer (the status is asserted to be 200 unless `status` is given)."""
        want = kw.pop('status', 200)
        status, j, _ = self.request('GET', path, **kw)
        assert status == want, (path, status, j)
        return j

    def post(self, path, body=None, **kw):
        """An action as the page sends it: the JSON answer."""
        return self.request('POST', path, body if body is not None else {}, **kw)[1]

    def until(self, what, why, wait=25):
        """What a look returns, once it returns something true; fails with WHY, and the end of the deck's log, after WAIT seconds."""
        end = time.time() + wait
        while time.time() < end:
            v = what()
            if v:
                return v
            time.sleep(.3)
        raise AssertionError(why + '\n' + self.tail(1500))

    def stop(self):
        if self.proc.poll() is None:
            self.proc.send_signal(signal.SIGTERM)
            try:
                self.proc.wait(10)
            except subprocess.TimeoutExpired:
                self.proc.kill()
        self.log.close()

    def clean(self):
        """Whether the deck's log holds no failure of its own: a traceback (Python) or a panic (Rust)."""
        with open(self.log_path) as f:
            text = f.read()
        return 'Traceback' not in text and 'panicked at' not in text, text[-1500:]


class DeckCase(unittest.TestCase):
    """A test class with one deck for all its tests. `CONFIG` is laid over the usual settings; `seed(home)` runs before
    the deck starts."""
    CONFIG = None
    SHORT = False

    @classmethod
    def seed(cls, home):
        home.git_project()

    @classmethod
    def setUpClass(cls):
        cls.home = Home(cls.CONFIG, cls.SHORT)
        try:
            cls.seed(cls.home)
            cls.deck = Deck(cls.home)
        except BaseException:
            cls.home.remove()
            raise

    @classmethod
    def tearDownClass(cls):
        cls.deck.stop()
        ok, tail = cls.deck.clean()
        real = [l for l in cls.home.asked() if l.split()[0] in ('codex', 'cursor-agent', 'pi', 'tailscale')]
        cls.home.remove()
        if not ok:
            raise AssertionError('the deck logged a failure of its own:\n' + tail)
        if real and not getattr(cls, 'ASKS_STANDINS', False):
            raise AssertionError(f'a test asked for a real program: {real[:5]}')
