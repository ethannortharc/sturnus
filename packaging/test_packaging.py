"""The two small files a release and an install bring beside the program: `sturnus` at the top of the tree (what the
versions before 0.45 run with Python to upgrade: it becomes the program for this machine) and `packaging/amail` (amail's
stable path, read by sh and by Python alike); and the release archive as `scripts/release.py` makes it. Every run
here is in a temporary folder, with stand-ins in the program's place: nothing of this machine's own install is run
or read, and nothing is built.

    python3 -m unittest packaging/test_packaging.py
"""
import contextlib
import importlib.machinery
import importlib.util
import io
import json
import os
import shutil
import struct
import subprocess
import sys
import tarfile
import tempfile
import unittest
import zipfile

HERE = os.path.dirname(os.path.abspath(__file__))
# (the small file is the tree's own `sturnus`, at its top; amail's is beside this file)
SHIM, LAUNCHER = os.path.join(os.path.dirname(HERE), 'sturnus'), os.path.join(HERE, 'amail')
# (the Python the older versions ran on where it is there: macOS's own 3.9; else the one running this)
OLD_PYTHON = '/usr/bin/python3' if os.path.exists('/usr/bin/python3') else sys.executable

# A stand-in for the program: says how it was started and what it was given, and ends with 7.
STANDIN = '#!/bin/sh\necho "as:$(basename "$0") n:$# 1:$1 2:$2 3:$3 4:$4"\ncat\nexit 7\n'


def module(name, path):
    loader = importlib.machinery.SourceFileLoader(name, path)
    m = importlib.util.module_from_spec(importlib.util.spec_from_loader(name, loader))
    loader.exec_module(m)
    return m


def shim():
    """The small file (`sturnus` at the top of the tree) as a module (it has no .py in its name)."""
    return module('sturnus_shim', SHIM)


R = module('sturnus_release', os.path.join(os.path.dirname(HERE), 'scripts', 'release.py'))


def macho(cpu, filetype=2):
    """The first bytes of a Mach-O file for CPU (arm64: 0x0100000c, x86_64: 0x01000007); 2 is a program."""
    return struct.pack('<IIII', 0xfeedfacf, cpu, 0, filetype) + b'\0' * 64


def elf(machine, interp=False):
    """A 64-bit ELF header for MACHINE (x86_64: 62, aarch64: 183) and its program headers: one that loads, and with
    INTERP one that names the machine's own loader."""
    types = [1] + ([3] if interp else [])
    head = b'\x7fELF' + bytes([2, 1, 1, 0]) + b'\0' * 8 + struct.pack('<HHIQQQIHHHHHH', 3, machine, 1, 0, 64, 0, 0, 64, 56, len(types), 64, 0, 0)
    return head + b''.join(struct.pack('<I', t) + b'\0' * 52 for t in types)


PROGRAMS = {'darwin-arm64': macho(0x0100000c), 'darwin-x86_64': macho(0x01000007), 'linux-x86_64': elf(62), 'linux-aarch64': elf(183)}
FILES = {'sturnus': (b'#!/usr/bin/env python3\n', True), 'VERSION': (b'9.8.7\n', False), 'web/index.html': (b'<html>', False),
         'web/parts/a.js': (b'1', False), 'teams/code/playbook.md': (b'# code', False)}


class Tmp(unittest.TestCase):
    def setUp(self):
        self.dir = os.path.realpath(tempfile.mkdtemp(prefix='sturnus-packaging-'))
        self.addCleanup(shutil.rmtree, self.dir, True)

    def put(self, rel, text, mode=0o755):
        p = os.path.join(self.dir, rel)
        os.makedirs(os.path.dirname(p), exist_ok=True)
        if os.path.exists(p):
            os.remove(p)  # (macOS ends a program that is run after its file was written over in place: a new file each time)
        with open(p, 'w') as f:
            f.write(text)
        os.chmod(p, mode)
        return p


class TheLauncher(Tmp):
    """`~/.local/bin/amail`: one file that sh and Python both read, and that becomes the installed program."""

    def run_it(self, *front, args=('hook', 'two words', "it's"), home=None):
        env = {'HOME': home or self.dir, 'PATH': os.environ.get('PATH', '/usr/bin:/bin')}
        return subprocess.run([*front, LAUNCHER, *args], input='what came in\n', capture_output=True, text=True, env=env, timeout=30)

    def test_it_becomes_the_installed_program_however_it_is_started(self):
        self.put('.local/share/sturnus/current/amail', STANDIN)
        # (by its own path, as the hooks written since 0.45 name it; by sh; by Python, as the hooks before 0.45 name it)
        for front in ((), ('/bin/sh',), (OLD_PYTHON,), (sys.executable,)):
            r = self.run_it(*front)
            self.assertEqual((r.returncode, r.stdout, r.stderr), (7, "as:amail n:3 1:hook 2:two words 3:it's 4:\nwhat came in\n", ''), front)

    def test_with_nothing_installed_it_fails_and_says_nothing_on_stdout(self):
        for front in ((), (OLD_PYTHON,)):
            r = self.run_it(*front, home=os.path.join(self.dir, 'nobody'))
            self.assertNotEqual(r.returncode, 0, front)
            self.assertEqual(r.stdout, '', front)
            # (said in the words of whatever read the launcher: "No such file or directory" from a Mac's sh and from
            # Python, "not found" where sh is dash)
            self.assertRegex(r.stderr, 'No such file|not found', front)

    def test_it_holds_no_path_of_one_machine(self):
        with open(LAUNCHER) as f:
            text = f.read()
        self.assertTrue(text.startswith('#!/bin/sh\n'))
        self.assertNotIn('/Users/', text)
        self.assertNotIn('/home/', text)


class TheShim(Tmp):
    """`sturnus` at the top of a release: run by Python (an older version's upgrade) or by sh (a person's
    `./sturnus install`), it becomes the program for this machine."""

    def test_the_file_tested_here_is_the_one_a_release_takes(self):
        self.assertEqual(SHIM, os.path.join(R.ROOT, R.SHIM))
        with open(SHIM) as f:
            self.assertTrue(f.read().startswith("#!/bin/sh\n"))
        self.assertTrue(os.access(SHIM, os.X_OK))

    def test_this_machine_is_named_as_a_release_names_it(self):
        S = shim()
        self.assertIn(S.this_platform(), tuple(R.TARGETS))
        no, yes = (lambda: False), (lambda: True)
        self.assertEqual([S.this_platform('Darwin', 'arm64', no), S.this_platform('Darwin', 'x86_64', no), S.this_platform('Linux', 'x86_64', yes),
                          S.this_platform('Linux', 'aarch64', no)], list(R.TARGETS))
        # (an Intel Python that Rosetta runs: the machine is an Apple Silicon Mac, and gets its own program)
        self.assertEqual(S.this_platform('Darwin', 'x86_64', yes), 'darwin-arm64')
        self.assertIs(S.translated(run=lambda *a, **k: 1 / 0), False)
        self.assertIs(S.translated(run=lambda *a, **k: subprocess.CompletedProcess(a, 0, stdout='1\n')), True)
        self.assertIs(S.translated(run=lambda *a, **k: subprocess.CompletedProcess(a, 1, stdout='')), False)  # (an Intel Mac: no such name)

    def test_a_release_s_program_for_this_machine_is_taken_and_made_runnable(self):
        S = shim()
        p = self.put('native/linux-x86_64/sturnus', STANDIN, mode=0o644)
        self.assertEqual(S.program(self.dir, 'linux-x86_64', find=lambda n: None), p)
        self.assertTrue(os.access(p, os.X_OK))
        with self.assertRaises(SystemExit) as e:  # (a release with no program for this kind of machine)
            S.program(self.dir, 'linux-riscv64', find=lambda n: None)
        self.assertEqual(str(e.exception), 'sturnus: this release has no program for linux-riscv64')

    def test_the_source_is_built_where_there_is_cargo_and_said_where_there_is_none(self):
        S = shim()
        self.put('Cargo.toml', '[workspace]\n', mode=0o644)
        with self.assertRaises(SystemExit) as e:
            S.program(self.dir, 'darwin-arm64', find=lambda n: None)
        self.assertIn('there is no cargo here to build it', str(e.exception))
        self.assertIn('sturnus upgrade --release', str(e.exception))
        ran = []

        def built(argv, cwd):
            ran.append((argv, cwd))
            self.put('target/release/sturnus', STANDIN)
            return subprocess.CompletedProcess(argv, 0)
        said = io.StringIO()
        with contextlib.redirect_stderr(said):
            out = S.program(self.dir, 'darwin-arm64', find=lambda n: '/somewhere/cargo', run=built)
        self.assertEqual((out, ran), (os.path.join(self.dir, 'target/release/sturnus'), [(['/somewhere/cargo', 'build', '--release', '-p', 'sturnus'], self.dir)]))
        self.assertEqual(said.getvalue(), f'building sturnus in {self.dir} (the first time takes a few minutes)\n')
        os.remove(out)
        with self.assertRaises(SystemExit) as e, contextlib.redirect_stderr(io.StringIO()):  # (a build that fails, or leaves no program)
            S.program(self.dir, 'darwin-arm64', find=lambda n: '/somewhere/cargo', run=lambda argv, cwd: subprocess.CompletedProcess(argv, 101))
        self.assertEqual(str(e.exception), 'sturnus: the build failed: nothing was changed')

    def test_run_as_the_older_versions_run_it_it_becomes_the_program_with_the_same_words(self):
        shutil.copy(SHIM, os.path.join(self.dir, 'sturnus'))
        self.put(f'native/{shim().this_platform()}/sturnus', STANDIN)
        # (the last step of an upgrade from a version before 0.45, word for word; by its own path, which is sh's; and
        # by each of the two by name)
        for front in ((OLD_PYTHON,), (), ('/bin/sh',), (sys.executable,)):
            r = subprocess.run([*front, os.path.join(self.dir, 'sturnus'), 'install', '--from', self.dir, '--no-service'], input='', capture_output=True, text=True,
                               env={'HOME': self.dir, 'PATH': os.environ.get('PATH', '/usr/bin:/bin')}, timeout=30)
            self.assertEqual((r.returncode, r.stdout, r.stderr), (7, f'as:sturnus n:4 1:install 2:--from 3:{self.dir} 4:--no-service\n', ''), front)


    FRONTS = (('/bin/sh',), (), (OLD_PYTHON,), (sys.executable,))

    def both(self, *args, path='/usr/bin:/bin', name='sturnus'):
        """The file in this test's folder run with ARGS, read by sh and read by Python (and by its own path, and by
        the Python running the tests): what it gave, which must be the same from all of them."""
        got = {}
        for front in self.FRONTS:
            r = subprocess.run([*front, os.path.join(self.dir, name), *args], input='', capture_output=True, text=True, env={'HOME': self.dir, 'PATH': path}, timeout=30)
            got[front] = (r.returncode, r.stdout, r.stderr)
        self.assertEqual(len(set(got.values())), 1, got)
        return got[()]

    def test_read_by_sh_or_by_python_it_does_the_same_in_every_case(self):
        shutil.copy(SHIM, os.path.join(self.dir, 'sturnus'))
        which = shim().this_platform()
        # (neither a release's program for this machine nor the source)
        self.assertEqual(self.both('version'), (1, '', f'sturnus: this release has no program for {which}\n'))
        # (the source, and no cargo on the PATH)
        self.put('Cargo.toml', '[workspace]\n', mode=0o644)
        code, out, err = self.both('version')
        self.assertEqual((code, out), (1, ''))
        self.assertEqual(err.split('\n')[0], f'sturnus: {self.dir} is the source, and there is no cargo here to build it.')
        self.assertIn('sturnus upgrade --release', err)
        self.assertIn('https://rustup.rs', err)
        # (a cargo that fails; one that says it built and left nothing; one that builds)
        tools = os.path.join(self.dir, 'tools')
        path = f'{tools}:/usr/bin:/bin'
        said = f'building sturnus in {self.dir} (the first time takes a few minutes)\n'
        log = os.path.join(self.dir, 'asked')
        for cargo, want in (('exit 101', (1, '', said + 'sturnus: the build failed: nothing was changed\n')),
                            ('exit 0', (1, '', said + 'sturnus: the build failed: nothing was changed\n')),
                            (f'mkdir -p target/release && rm -f target/release/sturnus && cp "{self.dir}/standin" target/release/sturnus',  # (a new file, as cargo makes it)
                             (7, 'as:sturnus n:3 1:install 2:--no-service 3:a b 4:\n', said))):
            self.put('standin', STANDIN)
            self.put('tools/cargo', f'#!/bin/sh\necho "$PWD: $*" >> "{log}"\n{cargo}\n')
            open(log, 'w').close()
            shutil.rmtree(os.path.join(self.dir, 'target'), ignore_errors=True)
            self.assertEqual(self.both('install', '--no-service', 'a b', path=path), want, cargo)
            # (asked the same thing each time, in the source's folder)
            with open(log) as f:
                self.assertEqual(set(f.read().splitlines()), {f'{self.dir}: build --release -p sturnus'})
        # (a release's program, when there is one, is taken before anything is built)
        shutil.rmtree(os.path.join(self.dir, 'target'))
        self.put(f'native/{which}/sturnus', STANDIN, mode=0o644)
        open(log, 'w').close()
        self.assertEqual(self.both('status', path=path), (7, 'as:sturnus n:1 1:status 2: 3: 4:\n', ''))
        self.assertEqual(os.path.getsize(log), 0)
        self.assertTrue(os.access(os.path.join(self.dir, 'native', which, 'sturnus'), os.X_OK))

    def test_sh_names_this_machine_as_python_does(self):
        """The four machines a release is made for, as `uname` reports them (a stand-in `uname`): sh finds the program
        under the name Python gives the same machine."""
        S = shim()
        shutil.copy(SHIM, os.path.join(self.dir, 'sturnus'))
        for system, machine in (('Darwin', 'arm64'), ('Darwin', 'x86_64'), ('Linux', 'x86_64'), ('Linux', 'aarch64')):
            if (system, machine) == ('Darwin', 'x86_64') and S.translated():
                continue  # (these tests run by Rosetta: that machine is named darwin-arm64, by both)
            which = S.this_platform(system, machine, lambda: False)
            self.assertIn(which, tuple(R.TARGETS))
            self.put('tools/uname', f'#!/bin/sh\ncase "$1" in -s) echo {system} ;; -m) echo {machine} ;; *) exit 2 ;; esac\n')
            shutil.rmtree(os.path.join(self.dir, 'native'), ignore_errors=True)
            r = subprocess.run(['/bin/sh', os.path.join(self.dir, 'sturnus'), 'version'], capture_output=True, text=True, env={'HOME': self.dir, 'PATH': f'{self.dir}/tools:/usr/bin:/bin'})
            self.assertEqual((r.returncode, r.stderr), (1, f'sturnus: this release has no program for {which}\n'))
            self.put(f'native/{which}/sturnus', STANDIN)
            r = subprocess.run(['/bin/sh', os.path.join(self.dir, 'sturnus'), 'version'], input='', capture_output=True, text=True, env={'HOME': self.dir, 'PATH': f'{self.dir}/tools:/usr/bin:/bin'})
            self.assertEqual((r.returncode, r.stdout), (7, 'as:sturnus n:1 1:version 2: 3: 4:\n'), which)

    def test_found_on_the_path_it_still_knows_its_folder(self):
        shutil.copy(SHIM, os.path.join(self.dir, 'sturnus'))
        self.put(f'native/{shim().this_platform()}/sturnus', STANDIN)
        r = subprocess.run(['/bin/sh', '-c', 'sturnus token'], input='', capture_output=True, text=True, env={'HOME': self.dir, 'PATH': f'{self.dir}:/usr/bin:/bin'}, cwd='/')
        self.assertEqual((r.returncode, r.stdout, r.stderr), (7, 'as:sturnus n:1 1:token 2: 3: 4:\n', ''))


class TheArchive(Tmp):
    """`scripts/release.py`: what a release holds, and that every version's upgrade takes it."""

    def test_a_program_is_known_by_its_first_bytes(self):
        self.assertEqual([R.kind(PROGRAMS[w])[0] for w in R.TARGETS], list(R.TARGETS))
        for data, why in ((macho(0x0100000c, filetype=6), 'a Mach-O file that is not a program'), (macho(7), 'a Mach-O program for cpu 0x7'),
                          (elf(62, interp=True), 'an ELF program that needs a C library of the machine it runs on (it is not static)'),
                          (elf(40), 'an ELF program for machine 40'), (b'#!/bin/sh\n', 'not a program'), (b'', 'not a program')):
            self.assertEqual(R.kind(data), (None, why))

    def test_the_members_are_plain_in_order_and_inside_the_one_folder(self):
        rows = R.members('9.8.7', PROGRAMS, FILES)
        self.assertEqual([(n, oct(m), d is None) for n, m, d in rows], [
            ('sturnus-9.8.7', '0o755', True), ('sturnus-9.8.7/VERSION', '0o644', False), ('sturnus-9.8.7/native', '0o755', True),
            ('sturnus-9.8.7/native/darwin-arm64', '0o755', True), ('sturnus-9.8.7/native/darwin-arm64/sturnus', '0o755', False),
            ('sturnus-9.8.7/native/darwin-x86_64', '0o755', True), ('sturnus-9.8.7/native/darwin-x86_64/sturnus', '0o755', False),
            ('sturnus-9.8.7/native/linux-aarch64', '0o755', True), ('sturnus-9.8.7/native/linux-aarch64/sturnus', '0o755', False),
            ('sturnus-9.8.7/native/linux-x86_64', '0o755', True), ('sturnus-9.8.7/native/linux-x86_64/sturnus', '0o755', False),
            ('sturnus-9.8.7/sturnus', '0o755', False), ('sturnus-9.8.7/teams', '0o755', True), ('sturnus-9.8.7/teams/code', '0o755', True),
            ('sturnus-9.8.7/teams/code/playbook.md', '0o644', False), ('sturnus-9.8.7/web', '0o755', True), ('sturnus-9.8.7/web/index.html', '0o644', False),
            ('sturnus-9.8.7/web/parts', '0o755', True), ('sturnus-9.8.7/web/parts/a.js', '0o644', False)])

    def test_what_a_release_refuses_to_hold(self):
        def refused(programs=PROGRAMS, files=FILES, version='9.8.7'):
            with self.assertRaises(R.Refused) as e:
                R.members(version, programs, files)
            return str(e.exception)
        self.assertEqual(refused(programs={**PROGRAMS, 'linux-x86_64': PROGRAMS['linux-aarch64']}), 'native/linux-x86_64/sturnus is for linux-aarch64')
        self.assertEqual(refused(programs={'linux-x86_64': elf(62, interp=True)}),
                         'native/linux-x86_64/sturnus is an ELF program that needs a C library of the machine it runs on (it is not static)')
        self.assertEqual(refused(programs={'windows-amd64': b'MZ'}), 'windows-amd64: not a platform a release holds')
        for name in ('../up', '/etc/x', 'web//x', 'web/./x', 'native/linux-x86_64/other'):
            self.assertEqual(refused(files={**FILES, name: (b'', False)}), f'{name!r}: not a name inside the release')
        for gone in ('sturnus', 'VERSION', 'web/index.html'):
            self.assertEqual(refused(files={k: v for k, v in FILES.items() if k != gone}), 'a release holds sturnus, VERSION and web/index.html at least')
        self.assertEqual(refused(version='9.8.8'), "VERSION says '9.8.7', the release is 9.8.8")

    def test_the_archive_is_the_same_every_time_and_unpacks_as_it_was_packed(self):
        rows = R.members('9.8.7', PROGRAMS, FILES)
        data = R.archive(rows, 1700000000)
        self.assertEqual(data, R.archive(list(rows), 1700000000))
        self.assertIsNone(R.acceptable(data, '9.8.7'))
        self.assertEqual(R.acceptable(data, '9.8.8'), 'sturnus-9.8.7')  # (an archive under another version's name)
        with tarfile.open(fileobj=io.BytesIO(data), mode='r:gz') as t:
            got = t.getmembers()
            self.assertEqual([(m.name, m.uid, m.gid, m.uname, m.gname, m.mtime) for m in got], [(n, 0, 0, '', '', 1700000000) for n, _, _ in rows])
            t.extractall(self.dir, **({'filter': 'data'} if hasattr(tarfile, 'data_filter') else {}))  # (as the older versions unpack it)
        top = os.path.join(self.dir, 'sturnus-9.8.7')
        for which, want in PROGRAMS.items():
            p = os.path.join(top, 'native', which, 'sturnus')
            with open(p, 'rb') as f:
                self.assertEqual(f.read(), want)
            self.assertTrue(os.access(p, os.X_OK), which)
        self.assertTrue(os.access(os.path.join(top, 'sturnus'), os.X_OK))
        self.assertFalse(os.access(os.path.join(top, 'web', 'index.html'), os.X_OK))

    def test_an_archive_with_a_link_or_a_way_out_is_not_one_the_older_versions_take(self):
        def made(*infos):
            raw = io.BytesIO()
            with tarfile.open(fileobj=raw, mode='w:gz') as t:
                for m in infos:
                    t.addfile(m, io.BytesIO(b'') if m.isfile() else None)
            return raw.getvalue()
        link = tarfile.TarInfo('sturnus-9.8.7/amail')
        link.type, link.linkname = tarfile.SYMTYPE, 'sturnus'
        self.assertEqual(R.acceptable(made(tarfile.TarInfo('sturnus-9.8.7/sturnus'), link), '9.8.7'), 'sturnus-9.8.7/amail')
        self.assertEqual(R.acceptable(made(tarfile.TarInfo('sturnus-9.8.7/../x')), '9.8.7'), 'sturnus-9.8.7/../x')
        self.assertEqual(R.acceptable(made(tarfile.TarInfo('elsewhere/x')), '9.8.7'), 'elsewhere/x')

    def test_the_version_is_the_one_the_program_is_compiled_as(self):
        text = '[workspace]\nmembers = ["crates/*"]\n\n[workspace.package]\nedition = "2024"\nversion = "1.2.3"\n\n[workspace.dependencies]\nx = { version = "9" }\n'
        self.assertEqual(R.compiled_version(text), '1.2.3')
        with self.assertRaises(R.Refused):  # (a version that is some dependency's is not the program's)
            R.compiled_version('[workspace]\n[workspace.dependencies]\nversion = "9"\n')
        with open(os.path.join(os.path.dirname(HERE), 'Cargo.toml')) as f:
            self.assertRegex(R.compiled_version(f.read()), r'^\d+\.\d+\.\d+$')

    def test_a_program_is_built_without_this_machine_s_folders_in_it(self):
        flags = R.renamed('/Users/someone/work/sturnus', '/Users/someone', '/Users/someone/.cargo', '-C target-cpu=x86-64-v2')
        self.assertEqual(flags.split(' --remap-path-prefix='), ['-C target-cpu=x86-64-v2', '/Users/someone=/home', '/Users/someone/work/sturnus=/sturnus',
                                                              '/Users/someone/.rustup=/rustup', '/Users/someone/.cargo=/cargo'])
        self.assertTrue(R.renamed('/r', '/h', '/c').startswith('--remap-path-prefix=/h=/home '))
        self.assertTrue(R.names_this_machine(b'\0\0/Users/someone/.cargo/registry/src/x/lib.rs\0', '/Users/someone'))
        self.assertFalse(R.names_this_machine(b'\0\0/cargo/registry/src/x/lib.rs\0crates/deck/src/lib.rs\0', '/Users/someone'))

    def test_only_plain_tracked_files_go_in(self):
        rows = R.tracked('web') + R.tracked('teams')
        self.assertIn(('web/index.html', False), rows)
        self.assertTrue(all(not os.path.islink(os.path.join(R.ROOT, p)) for p, _ in rows))
        # (what goes in is what release.py lists, and no more: the Python version kept under reference/ is none of it)
        taken = [R.SHIM, *R.BESIDE] + [p for d in R.FOLDERS for p, _ in R.tracked(d)]
        self.assertEqual([p for p in taken if p.split('/')[0] == 'reference'], [])
        self.assertTrue(os.path.isdir(os.path.join(R.ROOT, 'reference')))


class Ran:
    """What a program said, as `subprocess.run` hands it back."""

    def __init__(self, returncode=0, stdout='', stderr=''):
        self.returncode, self.stdout, self.stderr = returncode, stdout, stderr


class Signing(Tmp):
    """`scripts/release.py --sign … --notary …`: the words given to codesign and to Apple's notary, with recorders in
    their place. No identity of this machine's keychain is used and nothing is sent anywhere; the one real run signs a
    copy of `/usr/bin/true` with no identity."""

    def test_the_words_given_to_codesign(self):
        who = 'Developer ID Application: Some One (TEAM123456)'
        self.assertEqual(R.sign_argv(who, '/x/sturnus'), ['codesign', '--force', '--options', 'runtime', '--timestamp',
                                                           '--identifier', 'com.giomni.sturnus', '--sign', who, '/x/sturnus'])
        # (with no identity there is no time stamp to ask Apple for)
        self.assertEqual(R.sign_argv('-', '/x/sturnus'), ['codesign', '--force', '--timestamp=none', '--identifier', 'com.giomni.sturnus', '--sign', '-', '/x/sturnus'])

    def test_a_program_is_signed_as_a_file_of_its_own_and_read_back(self):
        ran = []

        def run(argv, **kw):
            ran.append(argv[:2])
            if '--sign' in argv:
                self.assertEqual(os.stat(argv[-1]).st_mode & 0o777, 0o755)
                with open(argv[-1], 'ab') as f:
                    f.write(b'+signature')
            return Ran()
        self.assertEqual(R.signed('darwin-arm64', b'program', 'Some One', run), b'program+signature')
        self.assertEqual(ran, [['codesign', '--force'], ['codesign', '--verify']])

    def test_a_program_that_is_not_signed_or_not_whole_after_is_refused(self):
        with self.assertRaises(R.Refused) as e:
            R.signed('darwin-x86_64', b'program', 'Nobody', lambda argv, **kw: Ran(1, '', 'Nobody: no identity found\n'))
        self.assertEqual(str(e.exception), 'the program for darwin-x86_64 was not signed: Nobody: no identity found')
        with self.assertRaises(R.Refused) as e:
            R.signed('darwin-arm64', b'program', 'Some One', lambda argv, **kw: Ran(1 if '--verify' in argv else 0, '', 'invalid signature'))
        self.assertEqual(str(e.exception), 'the program for darwin-arm64 is not whole after signing: invalid signature')

    def test_the_notary_is_given_one_zip_of_the_programs_and_must_accept(self):
        seen = {}

        def run(argv, **kw):
            seen['argv'] = list(argv)
            with zipfile.ZipFile(argv[3]) as z:
                seen['zip'] = {i.filename: (z.read(i), (i.external_attr >> 16) & 0o777) for i in z.infolist()}
            return seen['answer']
        programs = {'darwin-x86_64': b'intel', 'darwin-arm64': b'arm'}
        seen['answer'] = Ran(0, json.dumps({'id': 'abc-1', 'status': 'Accepted', 'message': 'Processing complete'}))
        self.assertEqual(R.notarized(programs, 'a-profile', run), 'abc-1')
        self.assertEqual(seen['argv'][:3] + seen['argv'][4:], ['xcrun', 'notarytool', 'submit', '--keychain-profile', 'a-profile', '--wait', '--output-format', 'json'])
        self.assertEqual(seen['zip'], {'darwin-arm64/sturnus': (b'arm', 0o755), 'darwin-x86_64/sturnus': (b'intel', 0o755)})
        self.assertFalse(os.path.exists(seen['argv'][3]))  # (the zip is gone with its folder)
        # (an answer that is not Accepted, whatever the exit code; and no answer at all)
        seen['answer'] = Ran(0, json.dumps({'id': 'abc-2', 'status': 'Invalid'}))
        with self.assertRaises(R.Refused) as e:
            R.notarized(programs, 'a-profile', run)
        self.assertEqual(str(e.exception), "Apple's notary did not accept the macOS programs (Invalid); `xcrun notarytool log abc-2 --keychain-profile a-profile` says why")
        seen['answer'] = Ran(1, '', 'Error: No Keychain password item found for profile: a-profile\n')
        with self.assertRaises(R.Refused) as e:
            R.notarized(programs, 'a-profile', run)
        self.assertEqual(str(e.exception), "Apple's notary did not accept the macOS programs (Error: No Keychain password item found for profile: a-profile)")
        for out in ('[]', 'null', 'not json'):
            seen['answer'] = Ran(0, out)
            with self.assertRaises(R.Refused):
                R.notarized(programs, 'a-profile', run)

    def test_what_the_command_line_may_ask_of_signing(self):
        self.assertEqual(R.signing(['--snapshot']), (None, None))
        self.assertEqual(R.signing(['--sign', 'Some One']), ('Some One', None))
        self.assertEqual(R.signing(['--sign', 'Some One', '--notary', 'a-profile']), ('Some One', 'a-profile'))
        self.assertEqual(R.signing(['--snapshot', '--sign', '-']), ('-', None))
        for argv, why in ((['--notary', 'a-profile'], '--notary goes with --sign: Apple notarizes what a Developer ID signed'),
                          (['--sign', '-', '--notary', 'a-profile'], '--notary needs an identity: a program signed with none (--sign -) is not one Apple notarizes'),
                          (['--sign'], '--sign takes a value'), (['--sign', '--snapshot'], '--sign takes a value'),
                          (['--sign', 'Some One', '--notary'], '--notary takes a value')):
            with self.assertRaises(R.Refused) as e:
                R.signing(argv)
            self.assertEqual(str(e.exception), why)

    @unittest.skipUnless(sys.platform == 'darwin' and shutil.which('codesign'), "codesign is macOS's own")
    def test_signed_with_no_identity_a_real_program_carries_the_name_and_still_runs(self):
        with open('/usr/bin/true', 'rb') as f:
            data = R.signed('darwin-arm64', f.read(), '-')
        path = os.path.join(self.dir, 'sturnus')
        with open(path, 'wb') as f:
            f.write(data)
        os.chmod(path, 0o755)
        said = subprocess.run(['codesign', '-dv', path], capture_output=True, text=True).stderr
        self.assertIn('Identifier=com.giomni.sturnus\n', said)
        self.assertIn('Signature=adhoc', said)
        self.assertEqual(subprocess.run([path]).returncode, 0)


if __name__ == '__main__':
    unittest.main()
