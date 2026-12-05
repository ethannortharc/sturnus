"""The rules of real_state.py, on made-up data: how the folders the person is asked about are respelt and what is
found if one is left, how the paths into the state follow it, what two runs differ in by nature, and what the
sandbox shuts (seen from inside it, on macOS). Nothing real is read. Part of the whole check:

    python3 -m unittest -q tests/contract/real_state_rules.py
"""
import json
import os
import shutil
import socket
import sqlite3
import sys
import tempfile
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import real_state as R  # noqa: E402


class Made(unittest.TestCase):
    def setUp(self):
        self.d = os.path.realpath(tempfile.mkdtemp(prefix='sturnus-rules-'))
        self.home = f'{self.d}/src/home'
        os.makedirs(self.home)
        self.addCleanup(shutil.rmtree, self.d, True)

    def write(self, path, data):
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, 'wb' if isinstance(data, bytes) else 'w') as f:
            f.write(data)
        return path

    def record(self, path, rows):
        os.makedirs(os.path.dirname(path), exist_ok=True)
        c = sqlite3.connect(path)
        c.execute('CREATE TABLE kept (id TEXT PRIMARY KEY, folder TEXT, extra TEXT, n INTEGER, pic BLOB)')
        c.execute('CREATE TABLE segs (kept TEXT, n INTEGER, kind TEXT, conv TEXT, path TEXT)')
        c.execute("CREATE VIRTUAL TABLE words USING fts5(text, kept UNINDEXED, tokenize='trigram')")
        c.executemany('INSERT INTO kept VALUES (?, ?, ?, ?, ?)', rows)
        c.commit()
        c.close()
        return path

    def all_of(self, path, sql):
        c = sqlite3.connect(path)
        try:
            return c.execute(sql).fetchall()
        finally:
            c.close()


class Respelt(Made):
    def test_every_name_keeps_its_length(self):
        pairs = R.respellings('/Users/someone')
        self.assertIn((b'/Users/someone/Documents', b'/Users/someone/D0cuments'), pairs)
        self.assertIn((b'-Users-someone-Downloads', b'-Users-someone-D0wnloads'), pairs)
        self.assertIn((b'/Volumes/', b'/V0lumes/'), pairs)
        self.assertEqual({a for a, _ in R.ASKED}, {'Documents', 'Desktop', 'Downloads', 'Pictures', 'Movies', 'Music', 'Library'})
        for a, b in pairs:
            self.assertEqual(len(a), len(b))
            self.assertNotEqual(a, b)
        # (a home whose path holds what Claude Code writes as a dash)
        self.assertEqual(R.dashed('/private/tmp/st-x1/home'), '-private-tmp-st-x1-home')

    def test_files_records_and_names(self):
        h, pairs = self.home, R.respellings(self.home)
        top = f'{self.d}/pristine'
        line = json.dumps({'cwd': f'{h}/Documents/proj', 'text': f'look at {h}/Downloads/a.png and /Volumes/disk/x and ~/Documents/y'}) + '\n'
        f = self.write(f'{top}/home/.claude/projects/{R.dashed(h)}-Documents-proj/one.jsonl', line * 3)
        other = self.write(f'{top}/home/.claude/projects/{R.dashed(h)}-code/two.jsonl', json.dumps({'cwd': f'{h}/code'}) + '\n')
        size = os.path.getsize(f)
        db = self.record(f'{top}/home/.local/state/sturnus/sessions.db',
                         [('s-1', f'{h}/Documents/proj', json.dumps({'work': f'{h}/Desktop/w'}), 7, b'\x00\x01'),
                          ('s-2', f'{h}/code', None, 8, None)])
        c = sqlite3.connect(db)
        c.execute('INSERT INTO words (text, kept) VALUES (?, ?)', (f'see {h}/Music/a.mp3', 's-1'))
        c.commit()
        c.close()
        changed, values, names = R.respell(top, pairs)
        self.assertEqual((changed, values, names), (1, 3, 1))
        moved = f'{top}/home/.claude/projects/{R.dashed(h)}-D0cuments-proj/one.jsonl'
        self.assertTrue(os.path.isfile(moved))
        self.assertEqual(os.path.getsize(moved), size)  # (every place in the file stays where the record says it is)
        with open(moved) as o:
            first = json.loads(o.readline())
        self.assertEqual(first['cwd'], f'{h}/D0cuments/proj')
        # (a name under the home as `~` writes it is left: with the copy's home it leads into the copy)
        self.assertEqual(first['text'], f'look at {h}/D0wnloads/a.png and /V0lumes/disk/x and ~/Documents/y')
        with open(other) as o:
            self.assertEqual(json.loads(o.read())['cwd'], f'{h}/code')
        self.assertEqual(self.all_of(db, 'SELECT id, folder, extra, n, pic FROM kept ORDER BY id'),
                         [('s-1', f'{h}/D0cuments/proj', json.dumps({'work': f'{h}/D3sktop/w'}), 7, b'\x00\x01'), ('s-2', f'{h}/code', None, 8, None)])
        self.assertEqual(self.all_of(db, "SELECT kept FROM words WHERE words MATCH 'Mus1c'"), [('s-1',)])
        self.assertEqual(self.all_of(db, "SELECT kept FROM words WHERE words MATCH 'Music'"), [])
        self.assertEqual(R.left_named(top, pairs), [])

    def test_a_name_left_is_found(self):
        h, pairs = self.home, R.respellings(self.home)
        top = f'{self.d}/pristine'
        self.write(f'{top}/a/clean.json', json.dumps({'cwd': f'{h}/code'}))
        left = self.write(f'{top}/a/left.bin', b'\x00\x01' + f'{h}/Pictures/x'.encode() + b'\xff')
        named = self.write(f'{top}/b/{R.dashed(h)}-Desktop-x/f.txt', 'nothing')
        self.assertEqual(sorted(R.left_named(top, pairs)), sorted([left, named]))
        # (a record keeps a text it no longer holds until it is written anew: respelling writes it anew)
        db = self.record(f'{top}/c/r.db', [('s-1', f'{h}/Movies/' + 'x' * 5000, None, 1, None)])
        self.assertIn(db, R.left_named(top, pairs))
        R.respell(f'{top}/c', pairs)
        self.assertNotIn(db, R.left_named(top, pairs))

    def test_a_link_into_an_asked_folder_is_not_read_through(self):
        h = self.home
        self.write(f'{h}/code/words.md', 'x')
        os.makedirs(f'{h}/.claude')
        os.symlink(f'{h}/code/words.md', f'{h}/.claude/CLAUDE.md')
        os.symlink('../Documents/words.md', f'{h}/.claude/OTHER.md')  # (the folder need not be there: the disk is not asked)
        os.symlink('/Volumes/disk/words.md', f'{h}/.claude/THIRD.md')
        self.assertTrue(R.followed(f'{h}/.claude/CLAUDE.md', h))
        self.assertTrue(R.followed(f'{h}/code/words.md', h))
        self.assertFalse(R.followed(f'{h}/.claude/OTHER.md', h))
        self.assertFalse(R.followed(f'{h}/.claude/THIRD.md', h))


class Moved(Made):
    def test_paths_into_the_state_follow_it(self):
        h = self.home
        src = R.Source(home=h, mail=f'{self.d}/src/mail')
        world = f'{self.d}/run/w'
        pairs = R.moves(src, world)
        self.assertEqual(dict(pairs)[f'{h}/.claude'], f'{world}/home/.claude')
        self.assertEqual(dict(pairs)[f'{self.d}/src/mail'], f'{world}/mail')
        self.assertEqual([len(a) for a, _ in pairs], sorted((len(a) for a, _ in pairs), reverse=True))
        top = f'{self.d}/pristine'
        db = self.record(f'{top}/home/.local/state/sturnus/sessions.db',
                         [('s-1', f'{h}/.claude/projects/-p/one.jsonl', json.dumps({'transcript': f'{h}/.codex/sessions/2026/r.jsonl', 'said': f'see {h}/.claude/x'}), 1, None),
                          ('s-2', f'{h}/.claude.json', f'read {h}/.claude/projects/-p/one.jsonl', 2, None),
                          ('s-3', f'{h}/.claude', f'{h}/code', 3, None)])
        board = self.write(f'{top}/mail/board/a.json', json.dumps({'transcript': f'{h}/.claude/projects/-p/one.jsonl', 'cwd': f'{h}/code', 'home': f'{self.d}/src/mail'}, indent=1))
        conv = self.write(f'{top}/home/.claude/projects/-p/one.jsonl', json.dumps({'file_path': f'{h}/.claude/projects/-p/memory/m.md'}) + '\n')
        values, changed = R.move(top, pairs, [f'{top}/mail'])
        self.assertEqual((values, changed), (3, 1))  # (a path that is the whole value, one that begins it, one that is a string of a value written as JSON; the mailbox file)
        w = f'{world}/home'
        self.assertEqual(self.all_of(db, 'SELECT id, folder, extra FROM kept ORDER BY id'),
                         [('s-1', f'{w}/.claude/projects/-p/one.jsonl', json.dumps({'transcript': f'{w}/.codex/sessions/2026/r.jsonl', 'said': f'see {h}/.claude/x'})),
                          # (a path that only begins as the folder's name does is not in it; nor is one in the middle of words)
                          ('s-2', f'{h}/.claude.json', f'read {h}/.claude/projects/-p/one.jsonl'),
                          ('s-3', f'{w}/.claude', f'{h}/code')])
        with open(board) as f:
            text = f.read()
        self.assertEqual(json.loads(text), {'transcript': f'{w}/.claude/projects/-p/one.jsonl', 'cwd': f'{h}/code', 'home': f'{world}/mail'})
        self.assertIn('\n "cwd"', text)  # (the file is written as it was: only the paths are other)
        with open(conv) as f:  # (a conversation file is left as it is: what a tool call names is the real place)
            self.assertEqual(json.loads(f.read())['file_path'], f'{h}/.claude/projects/-p/memory/m.md')

    def test_the_mailbox_as_the_programs_write_it(self):
        src = R.Source(home=self.home, mail='/private/tmp/amail-99999')
        pairs = dict(R.moves(src, '/w'))
        self.assertEqual(pairs['/private/tmp/amail-99999'], '/w/mail')
        self.assertEqual(pairs['/tmp/amail-99999'], '/w/mail')


class Levelled(Made):
    def test_what_two_runs_differ_in_by_nature(self):
        began = 1_800_000_000.0
        v = {'at': began + 3, 'ms': int((began + 40) * 1000), 'old': began - 86400, 'pid': 4242, 'n': 4243, 'app': R.SD.APPS[0], 's': 'words', 'no': None, 'yes': True,
             'rows': [{'at': began - 4.5}, {'at': began - 6}]}
        self.assertEqual(R.level(v, began, (4242,)),
                         {'at': 'NOW', 'ms': 'NOW', 'old': began - 86400, 'pid': 'PID', 'n': 4243, 'app': '<APP>', 's': 'words', 'no': None, 'yes': True,
                          'rows': [{'at': 'NOW'}, {'at': began - 6}]})

    def test_a_session_first_seen_in_a_run_is_named_by_its_conversation(self):
        P, W = f'{self.d}/pristine', f'{self.d}/w'
        for top, rows in ((P, [('s-0000000a',)]), (W, [('s-0000000a',), ('s-1234abcd',)])):
            os.makedirs(f'{top}/home/.local/state/sturnus')
            c = sqlite3.connect(f'{top}/home/.local/state/sturnus/sessions.db')
            c.execute('CREATE TABLE kept (id TEXT PRIMARY KEY)')
            c.execute('CREATE TABLE segs (kept TEXT, n INTEGER, kind TEXT, conv TEXT)')
            c.executemany('INSERT INTO kept VALUES (?)', rows)
            c.executemany('INSERT INTO segs VALUES (?, ?, ?, ?)', [(r[0], n, 'codex', f'conv-{r[0][-1]}-{n}') for r in rows for n in (1, 2)])
            c.commit()
            c.close()
        ids = R.made_in(W, P)
        self.assertEqual(ids, {'s-1234abcd': 'made:codex:conv-d-1'})
        self.assertEqual(R.named({'kept:s-1234abcd': [{'id': 's-1234abcd', 'of': 's-0000000a'}, 'see s-1234abcd.', 3]}, ids),
                         {'kept:made:codex:conv-d-1': [{'id': 'made:codex:conv-d-1', 'of': 's-0000000a'}, 'see made:codex:conv-d-1.', 3]})

    def test_what_is_left_is_compared_as_the_answers_are(self):
        began = 1_800_000_000.0
        out = []
        for kid, at, order in (('s-1234abcd', began + 2, (0, 1)), ('s-9999ffff', began + 31, (1, 0))):
            W = f'{self.d}/w-{kid}'
            os.makedirs(f'{W}/home/.local/state/sturnus')
            c = sqlite3.connect(f'{W}/home/.local/state/sturnus/sessions.db')
            c.execute('CREATE TABLE kept (id TEXT PRIMARY KEY, at REAL, pic BLOB)')
            rows = [(kid, at, b'\x01\x02'), ('s-0000000a', began - 500, None)]
            c.executemany('INSERT INTO kept VALUES (?, ?, ?)', [rows[i] for i in order])
            c.commit()
            c.close()
            self.write(f'{W}/mail/board/{kid}.json', json.dumps({'id': kid, 'at': at}))
            self.write(f'{W}/home/.cache/sturnus/note.txt', 'not json')
            out.append(R.left(W, began, {kid: 'made:codex:c'}))
        self.assertEqual(out[0], out[1])
        self.assertEqual(out[0]['sessions.db:kept'][0], 2)
        self.assertIn('mail:board/made:codex:c.json', out[0])
        # (and a row that is other is seen)
        c = sqlite3.connect(f'{self.d}/w-s-9999ffff/home/.local/state/sturnus/sessions.db')
        c.execute("UPDATE kept SET at = at + 1 WHERE id = 's-0000000a'")
        c.commit()
        c.close()
        self.assertNotEqual(R.left(f'{self.d}/w-s-9999ffff', began, {'s-9999ffff': 'made:codex:c'})['sessions.db:kept'], out[0]['sessions.db:kept'])

    def test_the_matters_a_desk_names(self):
        desk = {'cards': [{'id': 'm-1', 'title': 'a'}, {'id': 'm-2'}], 'repos': [{'id': 'm-2'}, {'id': 'm-3'}, {'id': ''}, {'title': 'none'}, 'x'], 'spaces': [{'id': 'w-1'}]}
        self.assertEqual(R.matters_of(desk), ['m-1', 'm-2', 'm-3'])
        self.assertEqual(R.matters_of('<404: nothing>'), [])
        self.assertEqual(R.matters_of({'cards': None}), [])

    def test_the_words_searched_for(self):
        kept = [{'title': '修复 登录页面的问题 fix login'}, {'title': 'ab cd'}, {'title': 'deploy garrulus 重新设计首页'}, {'title': None}]
        self.assertEqual(R.searches(kept, 8), ['登录页面的问', 'login', 'deploy', 'garrulus', '重新设计首页'])
        self.assertEqual(len(R.searches([{'title': f'word{chr(97 + i) * 4}'} for i in range(20)], 8)), 8)


class Settings(Made):
    def test_what_a_second_deck_must_not_do_is_taken_out(self):
        p = self.write(f'{self.d}/config.json', json.dumps({'port': 8787, 'tailnet': True, 'https': True, 'rest_days': 7, 'addons': {'x': {}}, 'lang': 'zh',
                                                         'models': {'summary': {'source': 'claude'}}, 'review': {'on': True}}))
        names = R.settings(p, 4321, 4322)
        self.assertEqual(names, ['addons', 'https', 'lang', 'models', 'port', 'rest_days', 'review', 'tailnet'])
        with open(p) as f:
            conf = json.load(f)
        self.assertEqual(conf['lang'], 'zh')
        self.assertEqual((conf['port'], conf['host'], conf['tailnet'], conf['https'], conf['rest_days'], conf['addons'], conf['review'], conf['pane_titles']),
                         (4321, '127.0.0.1', False, False, 0, {}, {'on': False}, False))
        self.assertEqual({m['url'] for m in conf['models'].values()}, {'http://127.0.0.1:4322/v1'})
        self.assertEqual(sorted(conf['models']), ['assist', 'bot', 'report', 'summary'])
        # (settings that cannot be read are no settings of the person's: the deck's own, with the same taken out)
        q = self.write(f'{self.d}/torn.json', '{"port": ')
        self.assertEqual(R.settings(q, 1, 2), [])


class Shut(Made):
    def source(self):
        h = self.home
        for p in ('.config/sturnus/config.json', '.cache/sturnus/titles.json', '.local/state/sturnus/sessions.db', '.claude/projects/-p/a.jsonl', '.codex/sessions/2026/r.jsonl'):
            self.write(f'{h}/{p}', '{}')
        self.write(f'{self.d}/src/mail/board/a.json', '{}')
        return R.Source(home=h, mail=f'{self.d}/src/mail')

    def test_what_the_profile_says(self):
        src = self.source()
        run = f'{self.d}/run'
        text = R.profile(run, src, ['/somewhere/sturnus'], [4321, 4322], 4321)
        for line in ('(deny file-write*)', '(deny network*)', '(deny signal)', '(allow signal (target same-sandbox))',
                     '(allow network-bind (local ip "localhost:4321"))', '(allow network-inbound (local ip "localhost:4321"))',
                     '(allow network-outbound (remote ip "localhost:4321") (remote ip "localhost:4322"))'):
            self.assertIn(line + '\n', text)
        self.assertIn(f'(allow file-write* (subpath "{run}")', text)
        for p in (f'{self.home}/.config/sturnus', f'{self.home}/.cache/sturnus', f'{self.home}/.local/state/sturnus', f'{self.d}/src/mail', f'{self.home}/.claude',
                  f'{self.home}/.codex', f'{self.home}/.cursor', f'{self.home}/Documents', f'{self.home}/Library', '/Volumes'):
            self.assertRegex(text, r'\(deny file-read\* [^\n]*\(subpath "%s"\)' % p.replace('.', r'\.'))
        self.assertRegex(text, r'\(deny file-read\* [^\n]*\(literal "%s/\.claude\.json"\)' % self.home)
        for p in ('/bin/launchctl', '/usr/bin/open', '/usr/bin/osascript', '/usr/bin/ssh'):
            self.assertRegex(text, r'\(deny process-exec\* [^\n]*\(literal "%s"\)' % p)
        self.assertRegex(text, r'\(deny process-exec\* \(subpath "%s"\)' % os.path.expanduser('~'))
        self.assertRegex(text, r'\(allow process-exec\* \(literal "/somewhere/sturnus"\)')
        # (what is refused comes before what is let through: the later line is the one that holds)
        self.assertLess(text.index('(deny process-exec*'), text.index('(allow process-exec*'))
        live = R.profile(run, src, [], [4321], 4321, live=True)
        self.assertNotIn('signal', live)

    @unittest.skipUnless(sys.platform == 'darwin' and os.path.exists(R.SANDBOX), "macOS's sandbox-exec")
    def test_it_holds_seen_from_inside_and_a_hole_is_seen(self):
        src = self.source()
        run = f'{self.d}/run'
        os.makedirs(run)
        s = socket.socket()
        s.bind(('127.0.0.1', 0))
        port = s.getsockname()[1]
        s.close()
        env = {'HOME': f'{run}/home', 'PATH': '/usr/bin:/bin'}

        def said(text, live=False):
            with open(f'{run}/p.sb', 'w') as f:
                f.write(text)
            return R.holds([R.SANDBOX, '-f', f'{run}/p.sb'], run, env, src, port, live)
        whole = R.profile(run, src, [], [port], port)
        self.assertEqual(said(whole), '')
        self.assertFalse(os.path.exists(f'{run}/inside'))
        self.assertIn('signalled a process outside', said(R.profile(run, src, [], [port], port, live=True)))
        self.assertEqual(said(R.profile(run, src, [], [port], port, live=True), live=True), '')
        self.assertIn('reached another port of this machine', said(whole.replace('(deny network*)\n', '')))
        self.assertIn('wrote outside', said(whole.replace('(deny file-write*)\n', '')))
        lines = whole.splitlines()
        no_reads = '\n'.join(l for l in lines if not l.startswith('(deny file-read*')) + '\n'
        self.assertIn(f'read {src.conf}', said(no_reads))


if __name__ == '__main__':
    unittest.main()
