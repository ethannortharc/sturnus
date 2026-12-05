"""A machine on the Python version goes over to the compiled program, by the Python version's own `upgrade`, and can
go back. The whole way, in a home of the test's own:

1. The Python version is installed by its own install (no service) from reference/, and used: a session's hooks as
   Claude Code runs them (the command taken from the settings file, through sh), mail for the person, a task, the
   deck signed in to.
2. `sturnus upgrade --release`, the installed Python's: it is given a release made here from the program under
   test (`scripts/release.py`'s own functions), checks and unpacks it, and becomes `python3 <release>/sturnus
   install …`: the small Python file, which becomes the program, which installs itself.
3. What must hold after: the same token and the same browser still signed in, the mail, the task and the session
   still there; the hooks and the status line written again without the interpreter; **and the commands the open
   sessions still hold (`python3 ~/.local/bin/amail …`) working as before**.
4. Back: the Python version's own install from the folder it left, and everything works again; and its uninstall
   gives the person's status line back as they had it, though the compiled program had rewritten it.

Never with the service, and no `sturnus uninstall`: those reach the service manager and Tailscale. Nothing is
fetched: the release list and the archive are the test's own files (`upgrade_side.py`). The stand-ins' log is read
at the end: nothing asked for the service manager, Tailscale, cargo or an agent.

Runs once, with the compiled program (STURNUS_IMPL=rust): with the Python alone there is nothing to go over to."""
import hashlib
import importlib.machinery
import importlib.util
import json
import os
import re
import shlex
import signal
import subprocess
import sys
import time
import unittest
import urllib.error
import urllib.request

from .harness import HERE, IMPL, REFERENCE, Home

THERE = os.path.dirname(os.path.abspath(__file__))
SEALED, SIDE = os.path.join(THERE, 'sealed.py'), os.path.join(THERE, 'upgrade_side.py')
# (the Python the older versions ran on where it is there: macOS's own 3.9; else the one running this)
OLD_PYTHON = '/usr/bin/python3' if os.path.exists('/usr/bin/python3') else sys.executable
NEVER = ('launchctl', 'systemctl', 'tailscale', 'cargo', 'claude', 'codex', 'cursor-agent', 'pi')
MINE = 'echo mine; cat >/dev/null'  # (the person's own status line)


def release_module():
    loader = importlib.machinery.SourceFileLoader('sturnus_release', os.path.join(HERE, 'scripts', 'release.py'))
    m = importlib.util.module_from_spec(importlib.util.spec_from_loader('sturnus_release', loader))
    loader.exec_module(m)
    return m


@unittest.skipUnless(IMPL == 'rust', 'the way over needs the compiled program')
class FromThePythonVersion(unittest.TestCase):
    def setUp(self):
        self.h = h = Home()
        self.addCleanup(h.remove)
        self.home = f'{h.dir}/home'
        self.share, self.bin = f'{self.home}/.local/share/sturnus', f'{self.home}/.local/bin'
        self.cur = f'{self.share}/current'
        self.settings = f'{self.home}/.claude/settings.json'
        with open(f'{h.dir}/bin/cargo', 'w') as f:
            f.write(f'#!/bin/sh\n# a stand-in: a contract test builds nothing\necho "cargo $*" >> "{h.dir}/asked.log"\nexit 1\n')
        os.chmod(f'{h.dir}/bin/cargo', 0o755)
        for d in ('.claude', '.cursor'):  # (no Codex: installing its hooks would ask its own service)
            os.makedirs(f'{self.home}/{d}')
        with open(self.settings, 'w') as f:
            json.dump({'model': 'opus', 'statusLine': {'type': 'command', 'command': MINE, 'padding': 0}}, f)
        h.git_project()
        self.base = f'http://127.0.0.1:{h.port}'
        self.program = os.environ.get('STURNUS_BIN') or os.path.join(HERE, 'target', 'debug', 'sturnus')

    # ---------- what a step is made of ----------

    def run_(self, argv, stdin=None, timeout=300, cwd=None):
        return subprocess.run(argv, input=stdin, capture_output=True, text=True, env=self.h.env, cwd=cwd or self.h.proj, timeout=timeout)

    def python(self, script, *args, **kw):
        """A Python version's `sturnus`, with Tailscale out of its reach."""
        return self.run_([OLD_PYTHON, SEALED, script, *args], **kw)

    def sh(self, command, stdin=None):
        """A command as an agent's program runs one it holds: through sh, the payload on its input."""
        return self.run_(['/bin/sh', '-c', command], stdin=stdin, timeout=60)

    def hook(self, command, event, **payload):
        r = self.sh(command, json.dumps({'hook_event_name': event, 'cwd': self.h.proj, **payload}))
        self.assertEqual(r.returncode, 0, f'{command}: {r.stderr[-600:]}')
        return json.loads(r.stdout) if r.stdout.strip() else None

    def settings_now(self):
        with open(self.settings) as f:
            return json.load(f)

    def amail_hooks(self):
        """The commands of amail's hooks in Claude Code's settings, each once."""
        s = self.settings_now()
        return sorted({x['command'] for groups in s.get('hooks', {}).values() for g in groups for x in g.get('hooks', []) if 'amail' in x.get('command', '')})

    def deck(self, argv):
        """A deck started, waited for, and ended by its pid when the test is over (or by the stop it gives back)."""
        log = open(f'{self.h.dir}/deck.log', 'a')
        proc = subprocess.Popen(argv, env=self.h.env, stdout=log, stderr=log, cwd=self.h.dir)

        def stop():
            if proc.poll() is None:
                proc.send_signal(signal.SIGTERM)
                try:
                    proc.wait(15)
                except subprocess.TimeoutExpired:
                    proc.kill()
                    proc.wait(15)
            log.close()
        self.addCleanup(stop)
        for _ in range(240):
            try:
                urllib.request.urlopen(self.base + '/login.html', timeout=1)
                return stop
            except OSError:
                self.assertIsNone(proc.poll(), 'the deck ended at once: ' + open(f'{self.h.dir}/deck.log').read()[-1500:])
                time.sleep(.25)
        self.fail('the deck did not come up')

    def ask(self, method, path, body=None, cookie=''):
        h = {'X-Deck': '1', **({'Content-Type': 'application/json'} if body is not None else {}), **({'Cookie': cookie} if cookie else {})}
        req = urllib.request.Request(self.base + path, json.dumps(body).encode() if body is not None else None, h, method=method)
        try:
            with urllib.request.urlopen(req, timeout=40) as r:
                return r.status, json.loads(r.read() or b'{}'), r.headers.get('Set-Cookie') or ''
        except urllib.error.HTTPError as e:
            return e.code, {}, ''

    def seen(self, cookie):
        """What the page is shown of what was there before (the mail for the person, the tasks), and the sessions the
        board holds, each with the prompt it was last given."""
        status, state, _ = self.ask('GET', '/api/state', cookie=cookie)
        self.assertEqual(status, 200, 'the browser that was signed in is not any more')
        return {'inbox': sorted(x.get('text') for x in state.get('inbox') or []),
                'tasks': sorted(t.get('title') for t in state.get('tasks') or []),
                'board': sorted(self.h.board())}

    def lines(self, old_line):
        """The status line, as a session open since before holds it and as the settings have it now: both show the
        person's own."""
        for command in (old_line, self.settings_now()['statusLine']['command']):
            r = self.sh(command, json.dumps({'version': '2.1.330'}))
            self.assertEqual((r.returncode, r.stdout), (0, 'mine\n'), f'{command}: {r.stderr[-600:]}')

    def release(self):
        """A release of the program under test, as `scripts/release.py` makes one, with the one program this machine
        runs: the folder holding its two files, and its version."""
        R = release_module()
        v = subprocess.run([self.program, 'version'], capture_output=True, text=True, timeout=30).stdout.strip()
        with open(self.program, 'rb') as f:
            data = f.read()
        which, why = R.kind(data)
        if which is None and data[:4] == b'\x7fELF' and 'not static' in why:
            # (on Linux `cargo build` links the program to the machine's C library, and a release holds none such:
            # this test is for the program a release holds)
            self.skipTest('a release holds a static program: name one with STURNUS_BIN (scripts/release.py --snapshot makes it, native/<platform>/sturnus)')
        self.assertIsNotNone(which, why)
        files = {'VERSION': (f'{v}\n'.encode(), False)}
        for path, runnable in [(R.SHIM, True)] + [(p, False) for p in R.BESIDE if p != 'VERSION'] + [row for d in R.FOLDERS for row in R.tracked(d)]:
            with open(os.path.join(HERE, path), 'rb') as f:
                files['sturnus' if path == R.SHIM else path] = (f.read(), runnable)
        archive = R.archive(R.members(v, {which: data}, files), int(time.time()))
        self.assertIsNone(R.acceptable(archive, v))
        folder = f'{self.h.dir}/release'
        os.makedirs(folder)
        with open(f'{folder}/sturnus-{v}.tar.gz', 'wb') as f:
            f.write(archive)
        with open(f'{folder}/sturnus-{v}.tar.gz.sha256', 'w') as f:
            f.write(f'{hashlib.sha256(archive).hexdigest()}  sturnus-{v}.tar.gz\n')
        return folder, v

    # ---------- the way over, and back ----------

    def test_the_python_version_goes_over_by_its_own_upgrade_and_can_go_back(self):
        h, cur = self.h, self.cur
        with open(os.path.join(REFERENCE, 'VERSION')) as f:
            old = f.read().strip()

        # 1. the Python version, installed by itself (from where it is kept in this tree) and used
        r = self.python(os.path.join(REFERENCE, 'sturnus'), 'install', '--from', REFERENCE, '--no-service')
        self.assertEqual((r.returncode, r.stdout.splitlines()[:1]), (0, [f'sturnus {old} installed (no service)']), r.stderr[-1500:])
        self.assertEqual(os.readlink(cur), f'{self.share}/versions/{old}')
        me = f'{self.bin}/amail'
        self.assertTrue(os.path.islink(me))
        old_hooks = self.amail_hooks()
        self.assertEqual(len(old_hooks), 1, old_hooks)
        old_hook, old_line = old_hooks[0], self.settings_now()['statusLine']['command']
        self.assertRegex(old_hook, rf'^\S*python\S* {re.escape(me)} hook claude$')
        self.assertRegex(old_line, rf'^\S*python\S* {re.escape(me)} statusline ')
        said = self.hook(old_hook, 'SessionStart', session_id='sess-before-0123456789', source='startup')
        name = re.search(r'You are "([^"]+)"', said['hookSpecificOutput']['additionalContext']).group(1)
        self.hook(old_hook, 'UserPromptSubmit', session_id='sess-before-0123456789', prompt='a first prompt')
        r = self.run_([OLD_PYTHON, me, '--as', name, 'send', 'user', 'kept across the upgrade'])
        self.assertEqual(r.returncode, 0, r.stderr)
        r = self.run_([OLD_PYTHON, me, '--as', name, 'task', 'add', 'a task from before'])
        self.assertEqual(r.returncode, 0, r.stderr)
        self.lines(old_line)
        token = self.python(f'{cur}/sturnus', 'token').stdout.split()[-1]
        stop = self.deck([OLD_PYTHON, SEALED, f'{cur}/sturnus', 'serve'])
        status, j, set_cookie = self.ask('POST', '/api/login', {'token': token})
        self.assertEqual((status, j.get('ok')), (200, True))
        cookie = set_cookie.split(';')[0]
        before = self.seen(cookie)
        self.assertEqual((before['inbox'], before['tasks']), (['kept across the upgrade'], ['a task from before']), before)
        self.assertEqual(before['board'], [name])
        stop()

        # 2. its own upgrade, given a release of the program under test
        folder, new = self.release()
        self.assertNotEqual(new, old)
        r = self.run_([OLD_PYTHON, SIDE, f'{cur}/sturnus', folder, new, 'upgrade', '--release', '--no-service'], cwd=h.dir)
        self.assertEqual((r.returncode, r.stdout.splitlines()[:2]), (0, [f'got release {new}', f'sturnus {new} installed (no service)']), (r.stdout[-800:], r.stderr[-1500:]))
        self.assertEqual(os.readlink(cur), f'{self.share}/versions/{new}')
        self.assertEqual(sorted(os.listdir(f'{self.share}/versions')), sorted([old, new]))  # (the old one is there to go back to)
        with open(f'{cur}/sturnus', 'rb') as f:
            self.assertIn(f.read(4), (b'\xcf\xfa\xed\xfe', b'\x7fELF'))

        # 3. what holds after
        self.assertEqual(self.amail_hooks(), [f'{me} hook claude'])
        self.assertEqual(self.settings_now()['statusLine'], {'type': 'command', 'command': f'exec {me} statusline {shlex.quote(MINE)}', 'padding': 0})
        self.assertEqual(self.settings_now()['model'], 'opus')
        # (a session open since before holds the old command; a new one gets the new)
        for command in (old_hook, f'{me} hook claude'):
            self.hook(command, 'UserPromptSubmit', session_id='sess-before-0123456789', prompt='a prompt after')
        self.lines(old_line)
        r = self.run_([f'{self.bin}/sturnus', 'check'])
        self.assertEqual((r.returncode, r.stdout[:4]), (0, 'ok: '), r.stderr[-1500:])
        self.assertEqual(self.run_([f'{self.bin}/sturnus', 'token']).stdout.split()[-1], token)
        stop = self.deck([f'{self.bin}/sturnus', 'serve'])
        self.assertEqual(self.seen(cookie), before)
        stop()

        # 4. back to the Python version, by its own install from the folder it left
        back = f'{self.share}/versions/{old}'
        r = self.python(f'{back}/sturnus', 'install', '--from', back, '--no-service')
        self.assertEqual((r.returncode, r.stdout.splitlines()[:1]), (0, [f'sturnus {old} installed (no service)']), r.stderr[-1500:])
        self.assertEqual(os.readlink(cur), back)
        for command in (old_hook, f'{me} hook claude'):
            self.hook(command, 'UserPromptSubmit', session_id='sess-before-0123456789', prompt='a prompt back on the Python')
        self.lines(old_line)
        stop = self.deck([OLD_PYTHON, SEALED, f'{cur}/sturnus', 'serve'])
        self.assertEqual(self.seen(cookie), before)
        stop()
        # (and the Python's uninstall of amail takes out what the compiled program wrote)
        r = self.run_([OLD_PYTHON, me, 'uninstall'])
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn('its status line as it was', r.stdout)
        self.assertEqual((self.amail_hooks(), self.settings_now()['statusLine']['command']), ([], MINE))

        asked = [line for line in h.asked() if line.split()[0] in NEVER]
        self.assertEqual(asked, [], 'the way over asked for what a test must never reach')
