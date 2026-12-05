"""The rules `real.py` keeps (it is run by hand, on the person's own conversations): which folders the disk may be
asked about, how a conversation's folder is read off its head, and what the sandbox's profile says. Nothing of the
person's is read here: the files are made up.

    python3 -m unittest crates/transcripts/tests/test_real.py"""
import json
import os
import shutil
import sys
import tempfile
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import real  # noqa: E402

H = '/Users/someone'


class TheFoldersTheDiskMayBeAskedAbout(unittest.TestCase):
    def test_only_where_macos_asks_the_person_nothing(self):
        ok = lambda f: real.may_be_asked_about(f, home=H)
        for f in (H, f'{H}/', f'{H}/Projects/a', f'{H}/Projects', f'{H}/.claude/x', f'{H}/.config', '/tmp/a', '/private/tmp/a/b', '/var/folders/zz/T/x',
                  '/private/var/folders/zz', None, '', 'relative/path', f'{H}/Projects/../Projects/a'):
            self.assertTrue(ok(f), f)
        for f in (f'{H}/Documents', f'{H}/Documents/a', f'{H}/Desktop/x', f'{H}/Downloads', f'{H}/Library/Mobile Documents/x', f'{H}/Pictures', f'{H}/work',
                  f'{H}/Projects/../Documents/a', f'{H}/.x/../Desktop', '/Volumes/disk/a', '/Users/another/Projects/a', '/', '/etc', '/tmpx', f'{H}x/Projects'):
            self.assertFalse(ok(f), f)


class AConversationsFolder(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.mkdtemp(prefix='sturnus-test-real-')
        self.addCleanup(shutil.rmtree, self.dir, True)

    def put(self, name, *lines):
        p = os.path.join(self.dir, name)
        with open(p, 'wb') as f:
            f.write(b''.join((l if isinstance(l, bytes) else json.dumps(l).encode()) + b'\n' for l in lines))
        return p

    def test_it_is_read_off_the_head(self):
        self.assertEqual(real.folder_of('claude', self.put('a.jsonl', {'type': 'summary'}, {'type': 'user', 'cwd': '/w/一 "x"\\y', 'sessionId': 's'})), '/w/一 "x"\\y')
        self.assertEqual(real.folder_of('claude', self.put('b.jsonl', b'{"type":"user","cwd":"/first"}', b'{"cwd":"/second"}')), '/first')
        self.assertEqual(real.folder_of('codex', self.put('c.jsonl', {'type': 'session_meta', 'payload': {'id': 'T', 'cwd': '/r/a'}}, {'cwd': '/later'})), '/r/a')
        # (a first line that is no line of Codex's: the first folder the head names, as for the other agent)
        self.assertEqual(real.folder_of('codex', self.put('d.jsonl', b'half a li', {'payload': {'cwd': '/r/b'}})), '/r/b')
        for name, lines in (('e.jsonl', [{'type': 'user'}]), ('f.jsonl', []), ('g.jsonl', [b'\xff\xfe not text'])):
            self.assertIsNone(real.folder_of('claude', self.put(name, *lines)))
        self.assertIsNone(real.folder_of('claude', os.path.join(self.dir, 'missing.jsonl')))

    def test_the_home_of_links_leaves_the_guarded_ones_out(self):
        home = os.path.join(self.dir, 'me')
        was = real.HOME
        real.HOME = home
        self.addCleanup(setattr, real, 'HOME', was)
        files = []
        for rel, kind, cwd in (('.claude/projects/-p-a/s1.jsonl', 'claude', f'{home}/Projects/a'), ('.claude/projects/-p-d/s2.jsonl', 'claude', f'{home}/Documents/d'),
                               ('.codex/sessions/2026/01/02/rollout-x.jsonl', 'codex', '/tmp/x'), ('.codex/sessions/2026/01/02/rollout-y.jsonl', 'codex', f'{home}/Downloads')):
            p = os.path.join(home, rel)
            os.makedirs(os.path.dirname(p), exist_ok=True)
            with open(p, 'w') as f:
                f.write(json.dumps({'payload': {'cwd': cwd}} if kind == 'codex' else {'type': 'user', 'cwd': cwd}) + '\n')
            files.append((kind, p, 1, 0))
        os.makedirs(f'{home}/.claude/projects/-p-a/s1/subagents')
        sub = f'{home}/.claude/projects/-p-a/s1/subagents/agent-a.jsonl'
        open(sub, 'w').close()
        files.append(('claude-sub', sub, 0, 0))
        with open(f'{home}/.codex/session_index.jsonl', 'w') as f:
            f.write('{}\n')
        run = os.path.join(self.dir, 'run')
        made, linked, out = real.links_home(run, files)
        self.assertEqual((made, linked, out), (f'{run}/home', 2, 2))
        seen = sorted(os.path.relpath(os.path.join(d, n), made) for d, _dirs, names in os.walk(made, followlinks=True) for n in names)
        self.assertEqual(seen, ['.claude/projects/-p-a/s1.jsonl', '.claude/projects/-p-a/s1/subagents/agent-a.jsonl', '.codex/session_index.jsonl',
                                '.codex/sessions/2026/01/02/rollout-x.jsonl'])
        self.assertEqual(os.readlink(f'{made}/.claude/projects/-p-a/s1.jsonl'), f'{home}/.claude/projects/-p-a/s1.jsonl')


class AFileInPieces(unittest.TestCase):
    def test_whole_lines_only_and_each_where_it_begins(self):
        d = tempfile.mkdtemp(prefix='sturnus-test-real-')
        self.addCleanup(shutil.rmtree, d, True)
        was = real.CHUNK
        real.CHUNK = 10
        self.addCleanup(setattr, real, 'CHUNK', was)
        for data in (b'', b'no end', b'a\n', b'a\nbb\nccc\n', b'0123456789abcdefghij-a line longer than a piece\nshort\n\n\nlast\nhalf a li',
                     b'\n' * 25, b'x' * 10 + b'\n' + b'y' * 9 + b'\n', bytes(range(256)) * 3 + b'\n'):
            p = os.path.join(d, 'f')
            with open(p, 'wb') as f:
                f.write(data)
            got = list(real.pieces(p))
            whole = data[:data.rfind(b'\n') + 1]  # (what has its line's end)
            self.assertEqual(b''.join(piece + b'\n' for _at, piece in got), whole, data[:30])
            for at, piece in got:
                self.assertEqual(data[at:at + len(piece)], piece)
                self.assertTrue(at == 0 or data[at - 1:at] == b'\n')  # (a piece begins where a line begins)


class TheSandbox(unittest.TestCase):
    def test_the_profile_shuts_what_it_says(self):
        p = real.profile('/run/x', '/repo/target/debug/examples/probe')
        lines = p.splitlines()
        at = lambda start: next(i for i, l in enumerate(lines) if l.startswith(start))
        self.assertEqual(lines[:2], ['(version 1)', '(allow default)'])
        # (the last rule that matches decides: each "allow" comes after the "deny" it opens)
        self.assertLess(at('(deny file-write*)'), at('(allow file-write* (subpath "/run/x")'))
        self.assertLess(at('(deny signal)'), at('(allow signal (target same-sandbox))'))
        self.assertLess(at('(deny process-exec*'), at('(allow process-exec* (literal "/repo/target/debug/examples/probe")'))
        self.assertIn('(deny network*)', lines)
        self.assertNotIn('(allow network', p)
        uid = os.getuid()
        for shut in (f'{real.HOME}/.config/sturnus', f'/private/tmp/amail-{uid}', f'{real.HOME}/.claude/.credentials.json', f'{real.HOME}/.codex/auth.json',
                     f'{real.HOME}/Documents', f'{real.HOME}/Desktop', f'{real.HOME}/Downloads'):
            self.assertTrue(any(l.startswith('(deny file-read*') and json.dumps(shut) in l for l in lines), shut)
        # (nothing after the denials of reading opens them again)
        self.assertFalse([l for l in lines[at('(deny file-read*'):] if l.startswith('(allow')])


if __name__ == '__main__':
    unittest.main()
