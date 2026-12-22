"""Installing as a person runs it, in a home of the test's own: `sturnus install --no-service` and `sturnus upgrade
--no-service` as programs. Never with the service, and never `uninstall`: those reach the service manager and Tailscale
(run for real they stop the person's own deck and cut it off from their phone); their tests call the functions with
recorders (crates/sturnus/tests/setup*.rs).

With `--no-service` neither program reaches the service manager or Tailscale; the stand-ins first on the PATH (and the
Tailscale app put out of reach: STURNUS_TAILSCALE for the Rust, sealed.py for the Python) write down whatever would have
been asked, and that log is read after every run. `upgrade` is given a checkout this test made, holding nothing newer,
with a bare repository beside it as its remote: it pulls that and ends at "is current".

Run on each program (STURNUS_IMPL); with the Rust one, both programs are also run side by side and what their homes
hold afterwards is compared."""
import json
import os
import subprocess
import sys
import unittest

from .harness import HERE, IMPL, REFERENCE, Home

# (what a home of the test's own must hold of its own, before anything is installed in it)
SEALED = ('HOME', 'STURNUS_CONF', 'STURNUS_CACHE', 'STURNUS_TASKS', 'AMAIL_HOME', 'AMAIL_CLAUDE_SESSIONS', 'ZELLIJ_SOCKET_DIR', 'TMUX_TMPDIR')
NEVER = ('launchctl', 'systemctl', 'tailscale', 'codex', 'claude', 'cursor-agent', 'pi', 'cargo', 'zellij')
_printed = []


def home(impl=None):
    """A home for installing: the harness's, a stand-in for cargo besides its own, and Claude Code's folder (so
    its hooks are written; no Codex: its service is never started)."""
    h = Home(impl=impl)
    with open(f'{h.dir}/bin/cargo', 'w') as f:
        f.write(f'#!/bin/sh\n# a stand-in: a contract test builds nothing\necho "cargo $*" >> "{h.dir}/asked.log"\nexit 1\n')
    os.chmod(f'{h.dir}/bin/cargo', 0o755)
    os.makedirs(f'{h.dir}/home/.claude')
    return h


def sealed(h, env=None):
    """Every place the program would keep things inside the home's folder, the trial switch on, no Tailscale, the
    stand-ins first: checked (and printed, the first time) before a program is run in it."""
    env = {**h.env, **(env or {})}
    for name in SEALED:
        assert (env[name] + '/').startswith(h.dir + '/'), f'{name}={env[name]} is outside {h.dir}'
    assert env['STURNUS_DRY'] == '1' and env['STURNUS_TAILSCALE'] == '', 'not a trial with no Tailscale'
    first = env['PATH'].split(os.pathsep)[0]
    assert first == f'{h.dir}/bin', f'the stand-ins are not first on the PATH: {first}'
    for n in NEVER:
        assert open(f'{first}/{n}').read().startswith('#!/bin/sh\n# a stand-in'), f'{n} is no stand-in'
    if not _printed:
        _printed.append(1)
        shown = {k: env[k] for k in (*SEALED, 'STURNUS_DRY', 'STURNUS_TAILSCALE')}
        print(f'\n[test_install] the environment a program is given: {json.dumps(shown)}; PATH begins {first}', file=sys.stderr)


def run(h, *args, env=None, timeout=240):
    sealed(h, env)
    r = h.sturnus(*args, env=env, timeout=timeout)
    asked = [l for l in h.asked() if l.split()[0] in NEVER]
    assert not asked, f'sturnus {" ".join(args)} asked for {asked}'
    return r


def version(h):
    """The version the program under test installs: the Python's VERSION file, the Rust's own."""
    if (h.impl or IMPL) == 'python':
        return open(os.path.join(REFERENCE, 'VERSION')).read().strip()
    return h.sturnus('version').stdout.strip()


def installed_from(h):
    """The folder an install with no --from takes the files from: the program's own (the Python's is reference/, the
    Rust's this tree, where its page is)."""
    return os.path.realpath(REFERENCE if (h.impl or IMPL) == 'python' else HERE)


def grants_file(h):
    return f'{h.dir}/home/' + ('Library/Caches/org.Zellij-Contributors.Zellij/permissions.kdl' if sys.platform == 'darwin' else '.cache/zellij/permissions.kdl')


def leads(h, name):
    """Where what stands at ~/.local/bin/NAME leads: a link's target; or, for the Rust's `amail` (one small file that
    sh and Python both read, not a link: see packaging/amail), the program it becomes, once the file is seen to be
    that one, whole and runnable. None: nothing there, or something else."""
    p = f'{h.dir}/home/.local/bin/{name}'
    if os.path.islink(p):
        return os.readlink(p)
    if name == 'amail' and os.path.isfile(p) and os.access(p, os.X_OK) and open(p).read() == open(os.path.join(HERE, 'packaging', 'amail')).read():
        return f'{h.dir}/home/.local/share/sturnus/current/amail'
    return None


def held(h):
    """What a home holds after an install, with its folder and its version named alike."""
    share = f'{h.dir}/home/.local/share/sturnus'
    v = version(h)
    named = lambda s: s.replace(h.dir, '<home>').replace(v, '<v>')
    cur = f'{share}/current'
    cfg = json.load(open(f'{h.dir}/conf/config.json'))
    hooks = {}
    for f in ('.claude/settings.json', '.codex/hooks.json'):
        p = f'{h.dir}/home/{f}'
        hooks[f] = os.path.exists(p) and 'amail' in open(p).read() and ' hook ' in open(p).read()
    return {
        'current': named(os.readlink(cur)) if os.path.islink(cur) else None,
        'versions': sorted(named(v) for v in os.listdir(f'{share}/versions')) if os.path.isdir(f'{share}/versions') else [],
        'bin': {n: named(leads(h, n)) for n in ('sturnus', 'amail') if leads(h, n)},
        'wasm': os.path.getsize(f'{share}/zellij-jump.wasm') if os.path.exists(f'{share}/zellij-jump.wasm') else None,
        'grants': named(open(grants_file(h)).read()) if os.path.exists(grants_file(h)) else None,
        'settings': {k: named(str(cfg.get(k))) for k in ('source', 'host', 'port')},
        'hooks': hooks,
    }


# (a line the Python says of Cursor, which the Rust supports no more after 0.54.0)
PY_CURSOR = 'Cursor: not here\n'


def installed_words(v):
    return (f'sturnus {v} installed (no service)\n'
            'Claude Code: ~/.claude/settings.json (no status line set, so its 5-hour and 7-day limits are not read: set statusLine, or use `amail statusline` as one)\n'
            'Codex: not here\n' + (PY_CURSOR if IMPL == 'python' else ''))


class InstallAsAProgram(unittest.TestCase):
    """The program under test installed in a home of its own, three times: afresh, over itself, with a check that
    fails."""

    @classmethod
    def setUpClass(cls):
        cls.h = home()

    @classmethod
    def tearDownClass(cls):
        cls.h.remove()

    def test_an_install_over_an_install_and_one_whose_check_fails(self):
        h = self.h
        v = version(h)
        r = run(h, 'install', '--no-service')
        self.assertEqual((r.returncode, r.stdout, r.stderr), (0, installed_words(v), ''), r.stderr[-1500:])
        first = held(h)
        self.assertEqual(first['current'], '<home>/home/.local/share/sturnus/versions/<v>')
        self.assertEqual(first['versions'], ['<v>'])
        self.assertEqual(first['bin'], {'sturnus': '<home>/home/.local/share/sturnus/current/sturnus', 'amail': '<home>/home/.local/share/sturnus/current/amail'})
        self.assertEqual(first['wasm'], os.path.getsize(os.path.join(HERE, 'zellij-jump.wasm')))
        self.assertEqual(first['grants'], '"<home>/home/.local/share/sturnus/zellij-jump.wasm" {\n    ChangeApplicationState\n    ReadApplicationState\n'
                                          '    ReadCliPipes\n    WriteToStdin\n    StartWebServer\n}\n')
        # (the settings there were the harness's: host and port kept, where it came from added)
        self.assertEqual(first['settings'], {'source': installed_from(h), 'host': '127.0.0.1', 'port': str(h.port)})
        self.assertEqual(first['hooks'], {'.claude/settings.json': True, '.codex/hooks.json': False})
        # (again, over the first: the same)
        r = run(h, 'install', '--no-service')
        self.assertEqual((r.returncode, r.stdout, r.stderr), (0, installed_words(v), ''), r.stderr[-1500:])
        self.assertEqual(held(h), first)
        # (a record that cannot be opened: the new version fails its check and the one in use stays)
        open(f'{h.dir}/state/plain', 'w').close()
        r = run(h, 'install', '--no-service', env={'STURNUS_TASKS': f'{h.dir}/state/plain/x/tasks.db'})
        self.assertEqual(r.returncode, 1)
        self.assertEqual(r.stdout, '')
        self.assertEqual(r.stderr.split('\n')[0], f'sturnus {v} failed its check, the current version stays:')
        self.assertEqual(held(h), first)


def checkout(h, version):
    """A checkout in the home's folder holding VERSION, with a bare repository beside it as its remote, up to date."""
    co, remote = f'{h.dir}/proj/co', f'{h.dir}/proj/co.git'
    env = {**h.env, 'GIT_CONFIG_NOSYSTEM': '1'}
    git = lambda *a, at=co: subprocess.run(['git', '-C', at, '-c', 'user.name=Test', '-c', 'user.email=test@example.invalid', *a],
                                           check=True, capture_output=True, env=env)
    os.makedirs(co)
    git('init', '-q', '-b', 'main')
    with open(f'{co}/VERSION', 'w') as f:
        f.write(f'{version}\n')
    git('add', '-A')
    git('commit', '-q', '-m', 'first')
    git('clone', '-q', '--bare', co, remote, at=h.dir)
    git('remote', 'add', 'origin', remote)
    git('fetch', '-q', 'origin')
    git('branch', '-q', '--set-upstream-to=origin/main', 'main')
    return co


class UpgradeAsAProgram(unittest.TestCase):
    def test_a_checkout_holding_nothing_newer_is_pulled_and_is_current(self):
        h = home()
        try:
            co = checkout(h, '0.1.0')
            cfg = json.load(open(f'{h.dir}/conf/config.json'))
            cfg['source'] = co
            with open(f'{h.dir}/conf/config.json', 'w') as f:
                json.dump(cfg, f)
            # (the checkout upgrade will pull is the test's own, never this tree)
            source = json.load(open(f'{h.dir}/conf/config.json'))['source']
            self.assertTrue(source.startswith(h.dir + '/') and os.path.realpath(source) not in (os.path.realpath(HERE), installed_from(h)), source)
            r = run(h, 'upgrade', '--no-service', env={'GIT_CONFIG_NOSYSTEM': '1'})
            v = version(h)
            self.assertEqual((r.returncode, r.stderr), (0, ''), r.stderr)
            self.assertEqual(r.stdout, f'pulled {co}\nsturnus {v} is current ({co} has 0.1.0); --force to install it again\n')
            self.assertFalse(os.path.exists(f'{h.dir}/home/.local/share/sturnus'))
        finally:
            h.remove()


@unittest.skipUnless(IMPL == 'rust', 'both programs side by side: run with the Rust one (it needs the build)')
class TheTwoPrograms(unittest.TestCase):
    def test_install_leaves_the_same_home(self):
        """The Python from this checkout (reference/) and the Rust from target/debug, each in a home of its own: what
        the homes hold afterwards, what was said, the exit code, made alike for the version, the home's folder and the
        folder each was installed from (each program's own: seen to be so first)."""
        homes = {impl: home(impl) for impl in ('python', 'rust')}
        try:
            got = {}
            for impl, h in homes.items():
                r = run(h, 'install', '--no-service')
                v = version(h)
                said = r.stdout.replace(v, '<v>').replace(h.dir, '<home>')
                self.assertEqual(held(h)['settings']['source'], installed_from(h), impl)
                got[impl] = (r.returncode, said, r.stderr, {**held(h), 'settings': {**held(h)['settings'], 'port': 'the home\'s', 'source': 'its own'}})
            code, said, *rest = got['python']
            self.assertTrue(said.endswith(PY_CURSOR), said)
            self.assertEqual((code, said[:-len(PY_CURSOR)], *rest), got['rust'])
            # (by decision the version's folder differs: the program and amail beside it, and no script)
            share = lambda impl: f'{homes[impl].dir}/home/.local/share/sturnus/current'
            self.assertEqual(sorted(os.listdir(share('rust'))), ['LICENSE', 'README.md', 'VERSION', 'amail', 'sturnus', 'teams', 'web', 'zellij-jump.wasm'])
            self.assertEqual(os.readlink(f'{share("rust")}/amail'), 'sturnus')
            self.assertEqual(open(f'{share("rust")}/VERSION').read(), version(homes['rust']) + '\n')
            self.assertTrue(set(os.listdir(share('rust'))) - {'amail', 'sturnus', 'VERSION'} <= set(os.listdir(share('python'))))
            # (and what stands at the stable path: the Python's a link, the Rust's the file both sh and Python read)
            at = lambda impl: f'{homes[impl].dir}/home/.local/bin/amail'
            self.assertEqual((os.path.islink(at('python')), os.path.islink(at('rust')), os.path.isfile(at('rust'))), (True, False, True))
            # (the Rust's hooks call amail with no interpreter in front: brief 01's decision)
            hooks = json.load(open(f'{homes["rust"].dir}/home/.claude/settings.json'))['hooks']['Stop'][0]['hooks'][0]['command']
            self.assertEqual(hooks, f'{homes["rust"].dir}/home/.local/bin/amail hook claude')
        finally:
            for h in homes.values():
                h.remove()


@unittest.skipUnless(IMPL == 'rust', 'the Python has no such check: with it this would reach for the service manager')
class TheServiceIsTheAccounts(unittest.TestCase):
    def test_with_another_home_nothing_touches_the_service(self):
        """The three commands as a person would type them, with no `--no-service`, in a home that is not the
        account's: each refused before anything is done. (This is the run that once went through by mistake, in
        another test's home; the stand-ins caught it then. Now the program itself stops.)"""
        h = home()
        try:
            for args in (('install',), ('upgrade',), ('upgrade', '--release'), ('uninstall',), ('uninstall', '--purge')):
                r = run(h, *args)
                self.assertEqual((r.returncode, r.stdout), (1, ''), args)
                self.assertTrue(r.stderr.startswith(f"sturnus: HOME is {h.dir}/home, not this account's own folder ("), r.stderr)
                self.assertIn('Nothing was changed. With --no-service', r.stderr)
            self.assertEqual(h.asked(), [])  # (no stand-in was asked anything at all)
            self.assertFalse(os.path.exists(f'{h.dir}/home/.local'))
            self.assertEqual(os.listdir(f'{h.dir}/home/.claude'), [])
        finally:
            h.remove()


if __name__ == '__main__':
    unittest.main()
