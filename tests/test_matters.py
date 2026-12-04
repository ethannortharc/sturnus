"""What the work is organised by (matters.py): which repository a path is in, where each word of the person went and
why, the matters and how they stand, a matter's way by stage, and the threads that can be pulled from each.

    python3 -m unittest tests.test_matters

Everything runs on a temporary folder: a record of its own, and small git repositories made here."""
import importlib.machinery
import importlib.util
import json
import os
import shutil
import sqlite3
import subprocess
import sys
import tempfile
import threading
import time
import unittest
import os as _os, sys as _sys
_sys.path.insert(0, _os.path.dirname(_os.path.abspath(__file__)))
import standin  # noqa: E402,F401  (no test starts the real Zellij: see standin.py)

HERE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
TMP = os.path.realpath(tempfile.mkdtemp(prefix='sturnus-matters-'))


def load(name):
    loader = importlib.machinery.SourceFileLoader(name.split('.')[0], os.path.join(HERE, name))
    module = importlib.util.module_from_spec(importlib.util.spec_from_loader(loader.name, loader))
    loader.exec_module(module)
    return module


K, M = load('kept.py'), load('matters.py')
N = [0]


def git(cwd, *a):
    return subprocess.run(['git', '-C', cwd, '-c', 'user.name=T', '-c', 'user.email=t@example.com', '-c', 'commit.gpgsign=false', '-c', 'tag.gpgsign=false', *a],
                          check=True, capture_output=True, text=True, env={**os.environ, 'GIT_COMMITTER_DATE': os.environ.get('T_DATE', ''), 'GIT_AUTHOR_DATE': os.environ.get('T_DATE', '')} if os.environ.get('T_DATE') else None).stdout.strip()


def repo(path, commits=1):
    os.makedirs(path)
    subprocess.run(['git', 'init', '-q', '-b', 'main', path], check=True)
    for i in range(commits):
        with open(f'{path}/f{i}.txt', 'w') as f:
            f.write(str(i))
        git(path, 'add', '-A')
        git(path, 'commit', '-q', '-m', f'change {i}')
    return path


class Home:
    """A home folder of its own with a workspace of two repositories, a record, and the matters over it. The module's
    notion of a temporary folder is set aside for it: the tests themselves live in one."""

    def __init__(self, repos=('app', 'lib')):
        N[0] += 1
        self.home = f'{TMP}/h{N[0]}'
        self.ws = f'{self.home}/Projects/garden/workspace'
        os.makedirs(self.ws)
        self.repos = {r: repo(f'{self.ws}/{r}') for r in repos}
        self.book = K.Book(f'{self.home}/sessions.db')
        self.space = self.book.space_add('garden', [self.ws])
        self.roots = M.Roots(self.home)
        self.m = M.Matters(self.book, roots=self.roots)
        M.WALK_REST = 0  # (every look goes through what changed: a test does not wait)
        self.n = {}

    def session(self, title='', folder=None, at=1000.0):
        return self.book.add(title, folder or self.ws, 'claude', at=at)

    def say(self, kid, who, text, at):
        self.book.say(kid, 1, f'{self.home}/{kid}.jsonl', 0, [{'who': who, 'text': text, 'at': at}])

    def went(self, kid):
        with self.book.read() as c:
            names = {r['id']: (r['title'] or r['kind']) for r in c.execute('SELECT * FROM matters')}
            return [(names.get(r['matter'], r['matter']), r['how']) for r in c.execute('SELECT matter, how FROM went WHERE kept = ? ORDER BY seg, n', (kid,))]

    def mid(self, name):
        return self.m.mid('repo', self.repos[name])


class Temp:
    """While this is open the tests' own folder does not count as a temporary one."""

    def __enter__(self):
        self.was, M.TEMP = M.TEMP, ('/nowhere-tmp/',)

    def __exit__(self, *a):
        M.TEMP = self.was


class Where(unittest.TestCase):
    def setUp(self):
        self.t = Temp()
        self.t.__enter__()
        self.h = Home()

    def tearDown(self):
        self.t.__exit__()

    def test_a_path_leads_to_the_repository_it_is_in(self):
        r, app = self.h.roots, self.h.repos['app']
        self.assertEqual(r.of(f'{app}/src/deep/file.py'), app)  # (a file that is not there: the walk goes up from it)
        self.assertEqual(r.of(app), app)
        self.assertIsNone(r.of(f'{self.h.ws}/notes.txt'))  # (the workspace's own folder is no repository)
        self.assertEqual(r.in_text(f'Bash(cd {app} && ls; cat {self.h.repos["lib"]}/a.py)'), [app, self.h.repos['lib']])
        self.assertEqual(r.in_text('Read(~/Projects/garden/workspace/app/x.py)'), [app])

    def test_a_worktree_leads_to_the_checkout_it_belongs_to(self):
        app = self.h.repos['app']
        git(app, 'worktree', 'add', '-q', f'{app}/.claude/worktrees/topic', '-b', 'topic')
        self.assertEqual(self.h.roots.of(f'{app}/.claude/worktrees/topic/f0.txt'), app)
        self.assertEqual(self.h.roots.of(f'{app}/.claude/worktrees/gone/f0.txt'), app)  # (one removed since: still inside the checkout)

    def test_a_git_file_that_names_no_checkout_is_not_believed_and_nothing_is_waited_for(self):
        h = self.h
        odd = f'{h.ws}/odd'
        os.makedirs(odd)
        os.mkfifo(f'{h.home}/pipe')
        with open(f'{odd}/.git', 'w') as f:
            f.write(f'gitdir: {h.home}/pipe/.git/worktrees/x\n')  # (it names a pipe: opening that would wait for ever)
        done = []
        t = threading.Thread(target=lambda: done.append((h.roots.of(f'{odd}/a.py'), M.Roots.true(f'{h.home}/pipe'))), daemon=True)
        t.start()
        t.join(5)
        self.assertEqual(done, [(odd, f'{h.home}/pipe')])
        with open(f'{odd}/.git', 'w') as f:
            f.write(f'gitdir: {h.repos["lib"]}/src/.git\n')  # (it names a folder that is no checkout)
        self.assertEqual(M.Roots(h.home).of(f'{odd}/a.py'), odd)

    def test_a_git_file_left_behind_or_copied_claims_no_other_repository(self):
        h, lib = self.h, self.h.repos['lib']
        git(lib, 'worktree', 'add', '-q', f'{h.ws}/lib-topic', '-b', 'topic')
        self.assertEqual(h.roots.of(f'{h.ws}/lib-topic/a.py'), lib)  # (a worktree as git made it)
        copy = f'{h.ws}/copy'
        os.makedirs(copy)
        shutil.copy(f'{h.ws}/lib-topic/.git', f'{copy}/.git')  # (the same file in another folder: the worktree's own record names the first)
        self.assertEqual(M.Roots(h.home).of(f'{copy}/a.py'), copy)
        shutil.rmtree(f'{lib}/.git/worktrees/lib-topic')  # (the worktree's record is gone: its file names nothing any more)
        self.assertEqual(M.Roots(h.home).of(f'{h.ws}/lib-topic/a.py'), f'{h.ws}/lib-topic')

    def test_a_repository_inside_another_s_tree_is_the_outer_one_s(self):
        inner = repo(f'{self.h.repos["app"]}/data/jobs/j1/product')
        self.assertEqual(self.h.roots.of(f'{inner}/src/main.rs'), self.h.repos['app'])

    def test_a_workspace_that_is_a_repository_itself_does_not_take_its_projects(self):
        subprocess.run(['git', 'init', '-q', self.h.ws], check=True)
        r = M.Roots(self.h.home, [self.h.ws])
        self.assertEqual(r.of(f'{self.h.repos["app"]}/x'), self.h.repos['app'])
        self.assertEqual(M.Roots(self.h.home).of(f'{self.h.repos["app"]}/x'), self.h.ws)  # (no workspace there: the outer repository)

    def test_what_is_no_project_of_the_person(self):
        r = self.h.roots
        hidden = repo(f'{self.h.home}/.local/share/tool/src')
        self.assertIsNone(r.of(f'{hidden}/x.py'))  # (under a dot folder of the home: an agent's own, an installed copy)
        subprocess.run(['git', 'init', '-q', self.h.home], check=True)
        self.assertIsNone(M.Roots(self.h.home).of(f'{self.h.home}/notes.txt'))  # (the home folder itself)
        out = repo(f'{TMP}/outside{N[0]}/proj')
        self.assertIsNone(r.of(f'{out}/x'))  # (outside the home folder, in no workspace)
        self.assertEqual(M.Roots(self.h.home, [os.path.dirname(out)]).of(f'{out}/x'), out)  # (… unless a workspace is there)
        self.t.__exit__()
        self.assertIsNone(M.Roots(self.h.home).of(f'{self.h.repos["app"]}/x'))  # (a temporary folder, as the tests' own is)
        self.t.__enter__()


class Went(unittest.TestCase):
    def setUp(self):
        self.t = Temp()
        self.t.__enter__()
        self.h = Home()

    def tearDown(self):
        self.t.__exit__()

    def test_a_word_goes_where_its_turn_worked(self):
        h, app, lib = self.h, self.h.repos['app'], self.h.repos['lib']
        k = h.session('one long session')
        h.say(k, 'user', 'think about it first', 10)          # (no step yet: the first repository the session goes on to)
        h.say(k, 'assistant', 'thinking', 11)
        h.say(k, 'user', 'now change the parser', 20)
        h.say(k, 'tool', f'Read({app}/parser.py)', 21)
        h.say(k, 'tool', f'Bash(cd {app} && make test)', 22)
        h.say(k, 'tool', f'Read({lib}/util.py)', 23)
        h.say(k, 'assistant', 'done', 24)
        h.say(k, 'user', 'and what did that change', 30)       # (no step: it follows the word before it)
        h.say(k, 'assistant', 'this', 31)
        h.say(k, 'user', 'fix the helper too', 40)
        h.say(k, 'tool', f'Edit({lib}/util.py)', 41)
        self.assertEqual(h.m.index(), 1)
        self.assertEqual(h.went(k), [('app', 'lead'), ('app', 'steps'), ('app', 'carry'), ('lib', 'steps')])
        with h.book.read() as c:
            self.assertEqual(json.loads(c.execute("SELECT why FROM went WHERE kept = ? AND n = 3", (k,)).fetchone()['why']), {'app': 2, 'lib': 1})
        self.assertEqual(h.m.index(), 0)  # (nothing new said: nothing gone through again)

    def test_a_session_opened_in_a_repository_and_one_that_touches_none(self):
        h = self.h
        a = h.session('in the app', folder=h.repos['app'])
        h.say(a, 'user', 'what is this project', 10)
        b = h.session('a purchase compared', folder=h.home)
        h.say(b, 'user', 'which projector is better', 20)
        h.say(b, 'tool', 'WebSearch()', 21)
        h.m.index()
        self.assertEqual(h.went(a), [('app', 'home')])
        self.assertEqual(h.went(b), [('talk', 'talk')])
        g = h.m.gather()
        talk = next(m for m in g['rows'].values() if m['kind'] == 'talk')
        self.assertEqual((talk['title'], talk['key'], g['of'][b]), ('a purchase compared', b, talk['id']))  # (named after its session, as long as nobody names it)

    def test_the_person_s_own_placing_stands_and_what_followed_follows(self):
        h, app, lib = self.h, self.h.repos['app'], self.h.repos['lib']
        k = h.session()
        h.say(k, 'user', 'look at the app', 10)
        h.say(k, 'tool', f'Read({app}/a.py)', 11)
        h.say(k, 'user', 'this is really about the library', 20)
        h.say(k, 'user', 'go on', 30)
        h.say(k, 'user', 'back to the app', 40)
        h.say(k, 'tool', f'Read({app}/b.py)', 41)
        h.m.index()
        h.say(k, 'user', 'x', 5)  # (lib needs to be a matter before a word can be put there)
        h.say(k, 'tool', f'Read({lib}/c.py)', 6)
        h.m.index(force=True)
        self.assertTrue(h.m.move(k, 1, 3, h.mid('lib')))
        self.assertEqual(h.went(k)[:4], [('app', 'steps'), ('lib', 'said'), ('lib', 'carry'), ('app', 'steps')])
        h.say(k, 'tool', f'Read({app}/d.py)', 42)
        h.m.index(force=True)
        self.assertEqual(h.went(k)[1], ('lib', 'said'))  # (gone through again: still where they put it)
        self.assertTrue(h.m.move(k, 1, 3, ''))  # (taken back: what counting says)
        self.assertEqual(h.went(k)[1], ('app', 'carry'))
        self.assertFalse(h.m.move(k, 1, 2, h.mid('lib')))  # (a step is no word of theirs)
        self.assertFalse(h.m.move(k, 1, 3, 'm-none'))

    def test_a_placing_taken_back_while_the_words_are_gone_through_is_not_written_back(self):
        h, app, lib = self.h, self.h.repos['app'], self.h.repos['lib']
        k = h.session()
        for who, text, at in (('user', 'the library first', 5), ('tool', f'Read({lib}/c.py)', 6), ('user', 'look at the app', 10), ('tool', f'Read({app}/a.py)', 11),
                              ('user', 'this is really about the library', 20), ('user', 'go on', 30)):
            h.say(k, who, text, at)
        h.m.index()
        self.assertTrue(h.m.move(k, 1, 5, h.mid('lib')))
        self.assertEqual(h.went(k), [('lib', 'steps'), ('app', 'steps'), ('lib', 'said'), ('lib', 'carry')])
        trace, started, go = h.m._trace, threading.Event(), threading.Event()
        def slow(kept):  # (a going-through that has read the placing, and is then held up)
            out = trace(kept)
            started.set()
            go.wait(5)
            return out
        h.m._trace = slow
        t1 = threading.Thread(target=lambda: h.m.index(force=True), daemon=True)
        t1.start()
        self.assertTrue(started.wait(5))
        h.m._trace = trace
        t2 = threading.Thread(target=lambda: h.m.move(k, 1, 5, ''), daemon=True)  # (the person takes it back meanwhile)
        t2.start()
        time.sleep(.2)
        go.set()
        t1.join(5), t2.join(5)
        self.assertEqual(h.went(k), [('lib', 'steps'), ('app', 'steps'), ('app', 'carry'), ('app', 'carry')])
        h.m.index()
        self.assertEqual(h.went(k)[2:], [('app', 'carry'), ('app', 'carry')])

    def test_nothing_of_the_record_is_held_while_the_paths_are_worked_out(self):
        h = self.h
        k = h.session()
        h.say(k, 'user', f'look at {h.repos["app"]}/a.py', 10)
        h.say(k, 'tool', f'Read({h.repos["app"]}/a.py)', 11)
        in_text, wrote = h.roots.in_text, []
        def writing(text, folder=''):  # (the deck writes to the same file meanwhile: it must not have to wait)
            if not wrote:
                c = sqlite3.connect(h.book.path, timeout=.3, isolation_level=None)
                try:
                    c.execute('BEGIN IMMEDIATE')
                    c.execute("INSERT INTO meta (key, value) VALUES ('probe', '1')")
                    c.execute('COMMIT')
                    wrote.append(True)
                except sqlite3.OperationalError as e:
                    wrote.append(str(e))
                finally:
                    c.close()
            return in_text(text, folder)
        h.roots.in_text = writing
        h.m.index()
        self.assertEqual(wrote, [True])
        self.assertEqual(h.went(k), [('app', 'steps')])

    def test_a_placing_stays_with_its_word_when_the_conversation_is_read_again_from_further_back(self):
        h, app, lib = self.h, self.h.repos['app'], self.h.repos['lib']
        other = h.session('the library')
        h.say(other, 'user', 'tidy', 1)
        h.say(other, 'tool', f'Read({lib}/c.py)', 2)
        k = h.session()
        tail = [{'who': 'user', 'text': 'tidy the parser', 'at': 30}, {'who': 'tool', 'text': f'Read({app}/p.py)', 'at': 31},
                {'who': 'user', 'text': 'this one is for the library', 'at': 40}, {'who': 'user', 'text': 'go on', 'at': 50}]
        h.book.say(k, 1, f'{h.home}/{k}.jsonl', 0, tail)  # (a long conversation: only its end was copied at first)
        h.m.index()
        self.assertTrue(h.m.move(k, 1, 3, h.mid('lib')))
        self.assertEqual(h.went(k), [('app', 'steps'), ('lib', 'said'), ('lib', 'carry')])
        head = [{'who': 'user', 'text': 'first of all', 'at': 10}, {'who': 'assistant', 'text': 'yes', 'at': 11}, {'who': 'user', 'text': 'and then', 'at': 20}]
        h.book.say(k, 1, f'{h.home}/{k}.jsonl', 0, head + tail, whole=True)  # (read again from its start: every number in it moves)
        h.m.index()
        self.assertEqual(h.went(k), [('app', 'lead'), ('app', 'carry'), ('app', 'steps'), ('lib', 'said'), ('lib', 'carry')])
        self.assertEqual([w['text'] for w in h.m.words(matter=h.mid('lib')) if w['how'] == 'said'], ['this one is for the library'])
        h.book.say(k, 1, f'{h.home}/{k}.jsonl', 0, head + tail[:2], whole=True)  # (and when the word itself is gone, its placing goes with it)
        h.m.index()
        self.assertEqual(h.went(k), [('app', 'lead'), ('app', 'carry'), ('app', 'steps')])

    def test_before_words_are_sent_everything_said_is_gone_through(self):
        h, app, lib = self.h, self.h.repos['app'], self.h.repos['lib']
        k = h.session()
        h.say(k, 'user', 'the app first', 10)
        h.say(k, 'tool', f'Read({app}/a.py)', 11)
        h.m.index()
        try:
            M.WALK_REST = 10 ** 6  # (a session just gone through rests a while)
            h.say(k, 'user', 'now the library', 20)
            h.say(k, 'tool', f'Edit({lib}/c.py)', 21)
            self.assertEqual(h.m.gather()['of'][k], h.mid('app'))  # (a look does not hurry it: the session still counts for the app)
            self.assertEqual(h.m.gather(fresh=True)['of'][k], h.m.mid('repo', lib))  # (words about to be sent do)
        finally:
            M.WALK_REST = 0

    def test_steps_that_name_files_from_where_the_session_works(self):
        h, app, lib = self.h, self.h.repos['app'], self.h.repos['lib']
        k = h.session('in the app', folder=app)
        h.say(k, 'user', 'change two files', 10)
        h.say(k, 'tool', 'Edit(src/a.py)', 11)
        h.say(k, 'tool', 'apply_patch(*** Begin Patch\n*** Update File: src/b.py\n@@)', 12)
        h.say(k, 'tool', f'Read({lib}/x.py)', 13)
        h.say(k, 'tool', 'Bash(make test)', 14)  # (a command names no file)
        h.m.index()
        self.assertEqual(h.went(k), [('app', 'steps')])
        with h.book.read() as c:
            self.assertEqual(json.loads(c.execute('SELECT why FROM went WHERE kept = ?', (k,)).fetchone()['why']), {'app': 2, 'lib': 1})

    def test_a_word_with_no_time_of_its_own_takes_that_of_the_word_before(self):
        h, app, now = self.h, self.h.repos['app'], time.time()
        k = h.session('a cursor session', folder=app)
        h.say(k, 'user', 'with a time', now - 100)
        h.say(k, 'user', 'with none', None)
        h.say(k, 'user', 'same second, first', now - 50)
        h.say(k, 'user', 'same second, second', now - 50)
        h.m.index()
        self.assertEqual([w['text'] for w in h.m.words(since=now - 200)], ['same second, second', 'same second, first', 'with none', 'with a time'])
        self.assertEqual(h.m.gather()['tally'][h.mid('app')]['last'], 'same second, second')

    def test_a_trial_in_a_worktree_of_a_real_repository_works_on_no_matter(self):
        h, app = self.h, self.h.repos['app']
        k = h.session('the app', folder=app)
        h.say(k, 'user', 'real work', 10)
        git(app, 'worktree', 'add', '-q', f'{h.home}/scratch/wt', '-b', 'trial')
        try:
            M.TEMP = (f'{h.home}/scratch/',)
            t = h.session('a trial', folder=f'{h.home}/scratch/wt')
            h.say(t, 'user', 'reply with one word', 20)
            quiet = h.session('a trial with nothing said', folder=f'{h.home}/scratch/wt')
            h.m.index()
            self.assertEqual(h.went(t), [('', 'none')])
            g = h.m.gather()
            self.assertEqual((g['of'].get(k), t in g['of'], quiet in g['of']), (h.mid('app'), False, False))
            self.assertEqual([s['title'] for s in h.m.view(h.mid('app'), {}, [])['sessions']], ['the app'])  # (so words for the app can never reach a trial)
        finally:
            M.TEMP = ('/nowhere-tmp/',)

    def test_a_trial_s_words_lead_nowhere_and_a_dropped_session_leaves_nothing(self):
        h = self.h
        self.t.__exit__()
        k = h.session('a trial', folder=h.ws)  # (the tests' own folder is a temporary one again)
        h.say(k, 'user', 'reply with one word', 10)
        h.m.index()
        self.assertEqual(h.went(k), [('', 'none')])
        self.assertEqual(h.m.gather()['of'], {})
        self.t.__enter__()
        h.book.set(k, archived=time.time())
        h.book.drop(k)
        h.m.index()
        self.assertEqual(h.went(k), [])


class Desk(unittest.TestCase):
    def setUp(self):
        self.t = Temp()
        self.t.__enter__()
        self.h = h = Home()
        self.now = time.time()
        self.a = h.session('the app, at work', at=self.now - 3000)
        h.say(self.a, 'user', 'ship the parser', self.now - 600)
        h.say(self.a, 'tool', f'Edit({h.repos["app"]}/parser.py)', self.now - 590)
        h.say(self.a, 'assistant', 'shipped', self.now - 580)
        h.say(self.a, 'user', 'and the docs', self.now - 300)
        self.b = h.session('the library', at=self.now - 9 * 86400)
        h.say(self.b, 'user', 'tidy the library', self.now - 9 * 86400)
        h.say(self.b, 'tool', f'Edit({h.repos["lib"]}/util.py)', self.now - 9 * 86400 + 5)
        h.say(self.b, 'assistant', 'tidied', self.now - 9 * 86400 + 9)

    def tearDown(self):
        self.t.__exit__()

    def test_every_matter_at_its_place_with_how_it_stands(self):
        h = self.h
        live = {self.a: {'st': 'working', 'line': 'writing the docs', 'at': self.now - 5}, self.b: {'st': 'stopped', 'at': self.now - 9 * 86400}}
        d = h.m.desk(live, [], self.now)
        cards = {c['title']: c for c in d['cards']}
        self.assertEqual([c['title'] for c in d['cards']], ['lib', 'app'])  # (in the order they began; it does not change with what moves)
        self.assertEqual((cards['app']['st'], cards['app']['active'], cards['app']['text'], cards['app']['words'], cards['app']['space']), ('go', True, 'writing the docs', 2, h.space))
        self.assertEqual((cards['lib']['st'], cards['lib']['active']), ('idle', False))  # (nothing for more than a week: folded away)
        for st, want in (('prompt', 'you'), ('unseen', 'done'), ('idle', 'idle')):
            self.assertEqual({c['title']: c for c in h.m.desk({self.a: {'st': st, 'at': self.now}}, [], self.now)['cards']}['app']['st'], want)
        d = h.m.desk({self.b: {'st': 'prompt', 'ask': 'Bash: rm -rf build', 'at': self.now}, self.a: {'st': 'unseen', 'replied': self.now - 60, 'line': 'docs done'}}, [], self.now)
        self.assertEqual([(x['title'], x['ask'], x['matter']) for x in d['asks']], [('the library', 'Bash: rm -rf build', h.mid('lib'))])
        self.assertEqual([(x['title'], x['line']) for x in d['fresh']], [('the app, at work', 'docs done')])
        self.assertAlmostEqual(d['spoke'], self.now - 300, delta=1)

    def test_today_s_words_each_with_what_became_of_it(self):
        h = self.h
        d = h.m.desk({self.a: {'st': 'working', 'at': self.now}}, [], self.now)
        self.assertEqual([(w['text'], w['st'], w['how'], w['steps']) for w in d['today']], [('and the docs', 'go', 'carry', 0), ('ship the parser', 'done', 'steps', 1)])
        self.assertEqual(d['today'][0]['session'], 'the app, at work')
        d = h.m.desk({self.a: {'st': 'stopped'}}, [], self.now)
        self.assertEqual(d['today'][0]['st'], 'none')  # (nothing came, and nothing is working on it)
        h.say(self.a, 'user', 'also the changelog', self.now - 200)
        h.say(self.a, 'assistant', 'both done', self.now - 100)
        d = h.m.desk({}, [], self.now)
        self.assertEqual([w['st'] for w in d['today']], ['done', 'with', 'done'])  # (said before an answer came: taken with the next)

    def test_work_that_began_and_was_broken_off_is_not_done(self):
        h = self.h
        k = h.session('broken off', at=self.now - 500)
        h.say(k, 'user', 'read the file and tell me', self.now - 400)
        h.say(k, 'assistant', 'I will read it first', self.now - 399)
        h.say(k, 'tool', f'Read({h.repos["app"]}/a.py)', self.now - 398)  # (and then it was stopped: no answer ended the turn)
        st = lambda live: {w['text']: w['st'] for w in h.m.desk(live, [], self.now)['today']}['read the file and tell me']
        self.assertEqual((st({k: {'st': 'working'}}), st({k: {'st': 'stopped'}})), ('go', 'cut'))
        h.say(k, 'user', 'never mind', self.now - 300)
        h.say(k, 'assistant', 'all right', self.now - 299)
        today = {w['text']: w['st'] for w in h.m.desk({}, [], self.now)['today']}
        self.assertEqual((today['read the file and tell me'], today['never mind']), ('on', 'done'))  # (work was under way on it when the next word came: the record does not say whether that stopped it)

    def test_a_day_begins_at_four_by_the_clock_on_the_wall_also_when_the_clocks_change(self):
        was = os.environ.get('TZ')
        try:
            os.environ['TZ'] = 'America/Los_Angeles'
            time.tzset()
            at = lambda *a: time.mktime((*a, 0, 0, 0, -1))
            self.assertEqual(M.day_start(at(2026, 3, 8, 4, 30)), at(2026, 3, 8, 4, 0))    # (the clocks went forward that night)
            self.assertEqual(M.day_start(at(2026, 3, 8, 1, 30)), at(2026, 3, 7, 4, 0))
            self.assertEqual(M.day_start(at(2026, 11, 1, 3, 30)), at(2026, 10, 31, 4, 0))  # (… and back that night)
            self.assertEqual(M.day_start(at(2026, 11, 1, 4, 0)), at(2026, 11, 1, 4, 0))
            self.assertEqual(M.day_start(at(2026, 6, 15, 23, 59)), at(2026, 6, 15, 4, 0))
        finally:
            os.environ.pop('TZ', None) if was is None else os.environ.__setitem__('TZ', was)
            time.tzset()

    def test_what_was_decided_without_the_person_since_yesterday(self):
        h = self.h
        scope = h.m.key_of(h.repos['app'])
        tasks = [{'id': 't-1', 'scope': scope, 'title': 'Parser', 'status': 'doing', 'sessions': [],
                  'decisions': [{'what': 'keep the old flag', 'by': 'agent', 'at': self.now - 3600, 'topic': 'flags'}, {'what': 'ship on friday', 'by': 'user', 'at': self.now - 3000},
                                {'what': 'an old one', 'by': 'agent', 'at': self.now - 3 * 86400}]},
                 {'id': 't-2', 'scope': 'w-elsewhere', 'title': 'Other', 'status': 'todo', 'sessions': [], 'decisions': [{'what': 'use tabs', 'by': 'agent', 'at': self.now - 60}]}]
        d = h.m.desk({}, tasks, self.now)
        self.assertEqual([(x['what'], x['matter'], x['in']) for x in d['decided']], [('use tabs', '', 'Other'), ('keep the old flag', h.mid('app'), 'Parser')])

    def test_an_idea_thrown_in_is_kept_with_the_matter_it_names(self):
        h = self.h
        h.m.index()
        self.assertEqual(h.m.named('could APP get a dark mode?'), h.mid('app'))
        self.assertIsNone(h.m.named('move it from app to lib'))  # (two named: none)
        self.assertIsNone(h.m.named('an application of it'))  # (inside another word: not named)
        i = h.m.idea_add('a home page of everything said', now=self.now - 50)
        j = h.m.idea_add('app: dark mode', h.mid('app'), 'named', now=self.now - 40)
        self.assertIsNone(h.m.idea_add('  '))
        long = h.m.idea_add('x' * M.IDEA_MAX, now=self.now - 90)  # (as long as one may be: kept whole)
        self.assertEqual(len(next(x for x in h.m.ideas() if x['id'] == long)['text']), M.IDEA_MAX)
        with self.assertRaises(ValueError):
            h.m.idea_add('x' * (M.IDEA_MAX + 1))  # (longer: refused whole, never cut)
        self.assertTrue(h.m.idea_set(long, state='dropped'))
        d = h.m.desk({}, [], self.now)
        self.assertEqual([(w.get('idea'), w['st'], w['matter']) for w in d['today'][:2]], [(j, 'idea', h.mid('app')), (i, 'idea', '')])
        self.assertEqual(d['ideas'], 2)
        self.assertTrue(h.m.idea_set(i, state='used', used='became the desk'))
        self.assertEqual([(x['id'], x['used']) for x in h.m.ideas(state='used')], [(i, 'became the desk')])
        self.assertEqual([x['id'] for x in h.m.ideas()], [j])
        self.assertFalse(h.m.idea_set('i-none', state='dropped'))

    def test_renaming_putting_away_merging_and_moving(self):
        h = self.h
        h.m.index()
        app, lib = h.mid('app'), h.mid('lib')
        self.assertTrue(h.m.set(app, title='The App'))
        self.assertTrue(h.m.set(lib, into=app))
        self.assertFalse(h.m.set(app, into=lib))  # (not round in a ring)
        self.assertFalse(h.m.set(app, into=app))  # (nor into itself)
        self.assertFalse(h.m.set(app, title='Another name', hidden=True, into='m-none'))  # (asked three things, one of them not possible: none is done)
        self.assertEqual([(c['title'], c['words']) for c in h.m.desk({}, [], self.now)['cards']], [('The App', 3)])
        third = h.m.add('Third')
        self.assertTrue(h.m.set(third, into=lib))  # (third → lib → app)
        self.assertFalse(h.m.set(app, into=third))  # (… so app into third would close the ring, two steps round)
        self.assertFalse(h.m.set(lib, into=lib))  # (one already merged away, into itself)
        self.assertTrue(h.m.set(third, hidden=True))
        self.assertTrue(h.m.set(third, into=''))
        d = h.m.desk({}, [], self.now)
        self.assertEqual([(c['title'], c['words'], c['sessions']) for c in d['cards']], [('The App', 3, 2)])  # (the library's words and session are the app's now)
        self.assertEqual([m['title'] for m in h.m.view(app, {}, [])['merged']], ['lib'])
        self.assertEqual(h.m.view(lib, {}, [])['id'], app)  # (its old address leads to where it went)
        self.assertTrue(h.m.set(lib, into=''))
        self.assertEqual([c['title'] for c in h.m.desk({}, [], self.now)['cards']], ['lib', 'The App'])
        self.assertTrue(h.m.set(app, before=lib))
        self.assertEqual([c['title'] for c in h.m.desk({}, [], self.now)['cards']], ['The App', 'lib'])
        self.assertTrue(h.m.set(lib, before=app))
        self.assertEqual([c['title'] for c in h.m.desk({}, [], self.now)['cards']], ['lib', 'The App'])
        self.assertTrue(h.m.set(lib, hidden=True))
        self.assertEqual([c['title'] for c in h.m.desk({}, [], self.now)['cards']], ['The App'])
        own = h.m.add('Moving house')
        self.assertNotEqual(h.m.add('Another, made in the same moment', now=1.0), h.m.add('And a third', now=1.0))
        for x in h.m.rows().values():
            if x['kind'] == 'hand' and x['id'] != own:
                h.m.set(x['id'], hidden=True)
        self.assertEqual([(c['title'], c['kind'], c['active']) for c in h.m.desk({}, [], self.now)['cards']][-1], ('Moving house', 'hand', True))
        self.assertIsNone(h.m.add(' '))
        self.assertFalse(h.m.set('m-none', title='x'))
        self.assertTrue(own.startswith('m-'))


class Way(unittest.TestCase):
    def setUp(self):
        self.t = Temp()
        self.t.__enter__()
        self.h = h = Home(repos=('app',))
        self.app, self.now = h.repos['app'], time.time()
        os.environ['T_DATE'] = f'{int(self.now) - 5 * 86400} +0000'
        git(self.app, 'tag', '-a', 'v1.0', '-m', 'Release 1.0')
        os.environ['T_DATE'] = f'{int(self.now) - 86400} +0000'
        for i in (7, 8):
            with open(f'{self.app}/f{i}.txt', 'w') as f:
                f.write('x')
            git(self.app, 'add', '-A')
            git(self.app, 'commit', '-q', '-m', f'after the release {i}')
        del os.environ['T_DATE']
        self.k = h.session('the app', at=self.now - 6 * 86400)
        h.say(self.k, 'user', 'make the reports', self.now - 2 * 86400)
        h.say(self.k, 'tool', f'Edit({self.app}/reports.py)', self.now - 2 * 86400 + 5)
        h.say(self.k, 'assistant', 'made', self.now - 2 * 86400 + 9)
        with h.book.tx() as c:
            c.execute("UPDATE kept SET name = 'app-1' WHERE id = ?", (self.k,))
        scope = h.m.key_of(self.app)
        t = lambda i, status, **f: {'id': i, 'scope': scope, 'title': i, 'status': status, 'now': '', 'next': '', 'decisions': [], 'results': [], 'sessions': [], 'at': self.now, 'made': self.now - 3 * 86400, **f}
        self.tasks = [t('later', 'backlog'), t('queued', 'todo'), t('asked', 'waiting', next='which colour'), t('at work', 'doing'),
                      t('reports', 'done', closed=self.now - 86400, results=['reports.py'], sessions=[{'name': 'app-1'}],
                        decisions=[{'what': 'a day begins at four', 'by': 'user', 'at': self.now - 2 * 86400, 'topic': 'days'}, {'what': 'sixty a day at most', 'by': 'agent', 'at': self.now - 86400}]),
                      t('first cut', 'done', closed=self.now - 6 * 86400), t('given up', 'dropped'), {**t('elsewhere', 'doing'), 'scope': 'p-other'}]

    def tearDown(self):
        self.t.__exit__()
        os.environ.pop('T_DATE', None)

    def test_the_parts_stand_in_five_stages_by_counting(self):
        h = self.h
        h.m.index()
        m = h.m.rows()[h.mid('app')]
        parts, repo = h.m.parts(m, self.tasks, self.now)
        by = {(p['title'] or p['kind']): p['stage'] for p in parts}
        self.assertEqual(by, {'later': 'idea', 'queued': 'wait', 'asked': 'wait', 'at work': 'doing', 'reports': 'done', 'first cut': 'out', 'v1.0': 'out', 'ahead': 'done'})
        ahead = next(p for p in parts if p['kind'] == 'ahead')
        self.assertEqual((ahead['n'], ahead['since'], ahead['now']), (2, 'v1.0', 'after the release 8'))
        card = h.m.desk({}, self.tasks, self.now)['cards'][0]
        self.assertEqual((card['bar'], card['ships'], card['ahead']), ([['idea', 1], ['wait', 2], ['doing', 1], ['done', 2], ['out', 1]], True, 2))
        git(self.app, 'tag', '-a', 'v1.1', '-m', 'Release 1.1')  # (released: what was done went out with it, the task closed before or after)
        h.m.repo.cache.clear()
        parts, repo = h.m.parts(m, self.tasks + [{**self.tasks[4], 'id': 'closed after', 'title': 'closed after', 'closed': self.now + 60}], self.now + 120)
        by = {(p['title'] or p['kind']): p['stage'] for p in parts}
        self.assertEqual((by['reports'], by['closed after'], by['v1.1'], 'ahead' in by, repo['ahead']), ('out', 'out', 'out', False, []))
        bare = Home(repos=('plain',))  # (a repository that never had a release: what is done is only done)
        bare.say(bare.session(), 'user', f'look at {bare.repos["plain"]}/x', self.now)
        bare.m.index()
        parts, _ = bare.m.parts(bare.m.rows()[bare.mid('plain')], [{'id': 'x', 'scope': bare.m.key_of(bare.repos['plain']), 'title': 'x', 'status': 'done', 'closed': self.now}], self.now)
        self.assertEqual([(p['title'], p['stage']) for p in parts], [('x', 'done')])

    def test_a_matter_opened_and_its_threads_pulled(self):
        h = self.h
        v = h.m.view(h.mid('app'), {self.k: {'st': 'idle', 'at': self.now}}, self.tasks, self.now)
        self.assertEqual((v['title'], v['folder'], v['st'], v['words'], v['ships'], v['since_tag'], [c['text'] for c in v['ahead']]),
                         ('app', self.app, 'idle', 1, True, 'v1.0', ['after the release 8', 'after the release 7']))
        self.assertEqual([(d['what'], d['by'], d['in']) for d in v['settled']], [('sixty a day at most', 'agent', 'reports'), ('a day begins at four', 'you', 'reports')])
        self.assertEqual(sorted(p['title'] for p in v['open']), ['asked', 'at work', 'queued'])
        self.assertEqual([(s['title'], s['st']) for s in v['sessions']], [('the app', 'idle')])
        w = v['said'][0]
        t = h.m.turn(w['kept'], w['seg'], w['n'])  # (a word pulled: its turn as it is in the record)
        self.assertEqual((t['text'], [(i['who'], i['text']) for i in t['items']], t['went']['how']), ('make the reports', [('tool', f'Edit({self.app}/reports.py)'), ('assistant', 'made')], 'steps'))
        self.assertIsNone(h.m.turn(w['kept'], w['seg'], w['n'] + 1))  # (a step is no word)
        p = h.m.part(h.mid('app'), 't:reports', self.tasks, self.now)  # (a task pulled: the words that led to it, what was made, who did it)
        self.assertEqual(([x['text'] for x in p['said']], p['results'], [s['title'] for s in p['sessions']], len(p['decisions'])), (['make the reports'], ['reports.py'], ['the app'], 2))
        p = h.m.part(h.mid('app'), 'a:v1.0', self.tasks, self.now)
        self.assertEqual([c['text'] for c in p['commits']], ['after the release 8', 'after the release 7'])
        p = h.m.part(h.mid('app'), 'g:v1.0', self.tasks, self.now)
        self.assertEqual([c['text'] for c in p['commits']], ['change 0'])
        self.assertIsNone(h.m.part(h.mid('app'), 'g:v9', self.tasks, self.now))
        self.assertIsNone(h.m.part(h.mid('app'), 't:none', self.tasks, self.now))
        c = h.m.commit(h.mid('app'), p['commits'][0]['id'])  # (a commit pulled, by its whole hash: what it changed)
        self.assertEqual((c['text'], c['h'], [(f['path'], f['add']) for f in c['files']]), ('change 0', p['commits'][0]['h'], [('f0.txt', 1)]))
        git(self.app, 'tag', p['commits'][0]['h'], 'HEAD')  # (a tag named like that commit's short hash, on another commit)
        self.assertIsNone(h.m.commit(h.mid('app'), p['commits'][0]['h']))  # (… which is why a short hash is no name for a commit)
        self.assertEqual(h.m.commit(h.mid('app'), p['commits'][0]['id'])['text'], 'change 0')
        git(self.app, 'tag', '-d', p['commits'][0]['h'])
        self.assertIsNone(h.m.commit(h.mid('app'), '--all'))
        self.assertIsNone(h.m.commit(h.mid('app'), 'deadbeef00'))
        self.assertIsNone(h.m.commit(h.mid('app'), 'main'))  # (a commit is named by its hash: not a branch,
        self.assertIsNone(h.m.commit(h.mid('app'), f'{p["commits"][0]["id"]}..main'))  # … and not a span of them)
        self.assertIsNone(h.m.view('m-none', {}, []))

    def test_a_tag_named_like_an_option_is_never_handed_to_git(self):
        h = self.h
        victim = f'{h.home}/Projects/victim.txt'
        with open(victim, 'w') as f:
            f.write('precious')
        bad = f'--output={victim}'
        git(self.app, 'update-ref', f'refs/tags/{bad}', 'HEAD')  # (a clone brings such a tag as it is)
        h.m.index()
        h.m.repo.cache.clear()
        m = h.m.rows()[h.mid('app')]
        parts, repo = h.m.parts(m, self.tasks, self.now)
        self.assertEqual([t['name'] for t in repo['tags']], ['v1.0'])  # (left out: it is no plain name)
        self.assertEqual((repo['since'], len(repo['ahead'])), ('v1.0', 2))
        self.assertIsNone(h.m.part(h.mid('app'), f'g:{bad}', self.tasks, self.now))
        prev, commits = h.m.repo.release(self.app, bad)  # (and even asked for by that name, git takes it for a name, not for an option)
        self.assertEqual((prev, [c['text'] for c in commits]), ('v1.0', ['after the release 8', 'after the release 7']))
        with open(victim) as f:
            self.assertEqual(f.read(), 'precious')
        git(self.app, 'update-ref', '-d', 'refs/tags/v1.0')
        git(self.app, 'update-ref', f'refs/tags/{bad}', 'HEAD~1')
        os.environ['T_DATE'] = f'{int(self.now)} +0000'
        git(self.app, 'tag', '-a', 'v2.0', '-m', 'Release 2.0')  # (the release before this one is the one named like an option)
        del os.environ['T_DATE']
        h.m.repo.cache.clear()
        self.assertEqual([c['text'] for c in h.m.part(h.mid('app'), 'g:v2.0', self.tasks, self.now)['commits']][:1], ['after the release 8'])
        with open(victim) as f:
            self.assertEqual(f.read(), 'precious')

    def test_the_release_that_counts_is_the_one_the_main_branch_stands_on(self):
        h = self.h
        git(self.app, 'checkout', '-q', '-b', 'side', 'v1.0')
        with open(f'{self.app}/side.txt', 'w') as f:
            f.write('s')
        git(self.app, 'add', '-A')
        git(self.app, 'commit', '-q', '-m', 'on the side')
        os.environ['T_DATE'] = f'{int(self.now) - 3600} +0000'
        git(self.app, 'tag', '-a', 'v9-side', '-m', 'a newer tag, not on main')
        del os.environ['T_DATE']
        git(self.app, 'checkout', '-q', 'main')
        h.m.index()
        parts, repo = h.m.parts(h.m.rows()[h.mid('app')], self.tasks, self.now)
        by = {(p['title'] or p['kind']): p['stage'] for p in parts}
        self.assertEqual((repo['since'], [t['name'] for t in repo['tags']][0], by['reports'], by['first cut'], by['ahead']), ('v1.0', 'v9-side', 'done', 'out', 'done'))

    def test_tags_made_elsewhere_and_a_branch_of_a_tag_s_name_do_not_hide_the_release(self):
        h = self.h
        git(self.app, 'branch', 'v1.0', 'main')  # (a branch called as the tag is: git then spells the tag's short name another way)
        git(self.app, 'checkout', '-q', '-b', 'side', 'refs/tags/v1.0')
        for i in range(7):  # (more tags than the page shows, all newer, none on the main branch)
            os.environ['T_DATE'] = f'{int(self.now) - 3000 + i} +0000'
            git(self.app, 'commit', '-q', '--allow-empty', '-m', f'side {i}')
            git(self.app, 'tag', '-a', f'side-{i}', '-m', f'side {i}')
        del os.environ['T_DATE']
        git(self.app, 'checkout', '-q', 'main')
        h.m.index()
        parts, repo = h.m.parts(h.m.rows()[h.mid('app')], self.tasks, self.now)
        by = {(p['title'] or p['kind']): p['stage'] for p in parts}
        self.assertEqual((repo['since'], len(repo['ahead']), 'v1.0' in [t['name'] for t in repo['tags']], by['reports'], by['ahead']), ('v1.0', 2, False, 'done', 'done'))

    def test_a_task_s_sessions_are_those_whose_conversations_it_names(self):
        h = self.h
        other = h.session('another session, with the old name', at=self.now - 100)
        h.say(other, 'user', 'nothing to do with it', self.now - 2 * 86400 + 60)
        with h.book.tx() as c:
            c.execute("UPDATE kept SET name = 'app-1' WHERE id = ?", (other,))
            c.execute("UPDATE kept SET name = 'app-renamed' WHERE id = ?", (self.k,))
            c.execute("INSERT INTO segs (kept, n, kind, conv, path, began, how) VALUES (?, 1, 'claude', 'conv-1', '', ?, 'new')", (self.k, self.now))
        tasks = [{**self.tasks[4], 'sessions': [{'name': 'app-1', 'sid': 'claude:conv-1'}]}]
        p = h.m.part(h.mid('app'), 't:reports', tasks, self.now)
        self.assertEqual(([s['title'] for s in p['sessions']], [w['text'] for w in p['said']]), (['the app'], ['make the reports']))
        tasks = [{**self.tasks[4], 'sessions': [{'name': 'app-1', 'sid': 'claude:conv-gone'}]}]  # (its conversation is not in the record: no session, rather than another's)
        self.assertEqual(h.m.part(h.mid('app'), 't:reports', tasks, self.now)['sessions'], [])
        tasks = [{**self.tasks[4], 'sessions': [{'name': 'app-renamed'}]}]  # (it knows no conversation: then by the name)
        self.assertEqual([s['title'] for s in h.m.part(h.mid('app'), 't:reports', tasks, self.now)['sessions']], ['the app'])

    def synced_at(self, at):
        self.assertTrue(self.h.m.synced(self.h.mid('app'), at=at, now=at))

    def sync_set(self):
        """The matter, its tasks (with a part done long ago beside them), its session at rest, and a moment after now
        (the repository's first commit was made within this very second)."""
        self.h.m.index()
        older = {**self.tasks[4], 'id': 'older', 'title': 'older', 'closed': self.now - 9 * 86400, 'at': self.now - 9 * 86400, 'decisions': []}
        return self.h.mid('app'), self.tasks + [older], {self.k: {'st': 'idle', 'at': self.now}}, self.now + 2

    def test_a_sync_tells_what_happened_asks_a_few_things_and_tells_only_what_differs(self):
        h = self.h
        app, tasks, live, now = self.sync_set()
        v = h.m.sync(app, live, tasks, now)
        self.assertEqual((v['title'], v['last'], v['said_n'], [c['text'] for c in v['commits']], v['commits_n'], v['ships']),
                         ('app', 0, 1, ['after the release 8', 'after the release 7', 'change 0'], 3, True))  # (never gone through: the last seven days)
        self.assertEqual((sorted(p['title'] for p in v['moved']), v['moved_n']), (['asked', 'at work', 'first cut', 'later', 'queued', 'reports'], 6))
        self.assertEqual(([(d['what'], d['by']) for d in v['decided']], v['decided_n']), ([('sixty a day at most', 'agent'), ('a day begins at four', 'you')], 2))
        self.assertEqual(([q['id'] for q in v['checks']], sorted(q['kind'] for q in v['checks'])), (['q0', 'q1', 'q2', 'q3', 'q4'], ['decided', 'decided', 'open', 'release', 'waiting']))
        # (the page is asked, not told: no answer, and nothing an answer can be read off: not how many commits wait, not a name that is the open part's)
        self.assertTrue(all(not {'truth', 'n', 'fp'} & set(q) for q in v['checks']))
        qs = {q['kind']: q for q in v['checks']}
        self.assertEqual((qs['release']['tag'], sorted(qs['open']['titles'].values())), ('v1.0', ['first cut', 'queued', 'reports']))  # (one of the open parts, beside the two done last)
        agent, you = (next(q for q in v['checks'] if q.get('what') == w) for w in ('sixty a day at most', 'a day begins at four'))
        answers = {qs['release']['id']: 'released', agent['id']: 'you', qs['open']['id']: next(k for k, t in qs['open']['titles'].items() if t == 'queued'), qs['waiting']['id']: 'no', 'nonsense': 'x', you['id']: 'perhaps'}
        r = h.m.check(app, v['check'], answers, live, tasks, now)
        got = {x['id']: (x['yours'], x['truth'], x['right'], x['moved']) for x in r['results']}
        self.assertEqual((r['asked'], r['wrong'], r['moved'], got[qs['release']['id']], got[agent['id']], got[qs['waiting']['id']], got[qs['open']['id']][2:]),
                         (4, 2, 0, ('released', 'unreleased', False, False), ('you', 'agent', False, False), ('no', 'no', True, False), (True, False)))  # (two pictures that differ: it is not released, and that one was decided for them)
        self.assertEqual(next(x['n'] for x in r['results'] if x['kind'] == 'release'), 2)  # (how many commits wait is told with the answer)
        # (answered once: handed in again with other answers, or by another page a moment later, it gives what it gave)
        self.assertEqual(h.m.check(app, v['check'], {qs['release']['id']: 'unreleased'}, live, tasks, now + 1)['results'], r['results'])
        again = h.m.sync(app, live, tasks, now + 3)  # (and the page opened again shows how it went, not the questions anew)
        self.assertEqual((again['check'], again['result']['wrong'], h.m.sync(app, live, tasks, now + 3, check=v['check'])['check']), (v['check'], 2, v['check']))
        self.assertEqual(h.m.model(tasks)['concepts'][3]['n'], 1)  # (a check is kept)
        self.assertEqual([h.m.check(*a) for a in (('m-none', v['check'], answers, live, tasks), (app, 'no-such-one', answers, live, tasks), (app, None, answers, live, tasks), (app, v['check'], 'yes', live, tasks))], [None] * 4)
        self.synced_at(now)
        self.assertFalse(h.m.synced('m-none'))
        later = h.m.sync(app, live, tasks, now + 60)
        self.assertEqual((later['said_n'], later['moved'], later['decided'], later['commits_n'], later['tags_n'], later['result']), (0, [], [], 0, 0, None))  # (from here on: nothing yet)
        self.assertNotEqual(later['check'], v['check'])  # (and a check of its own)
        self.assertIsNone(h.m.check(app, later['check'], {'q9': 'yes', 'q0': 7}, live, tasks, now + 60))  # (nothing answered: nothing kept, and it can still be answered)
        self.assertAlmostEqual(later['last'], now, delta=.01)
        self.assertAlmostEqual(h.m.view(app, live, tasks, now + 60)['synced'], now, delta=.01)
        self.assertAlmostEqual(h.m.desk(live, tasks, now + 60)['cards'][0]['synced'], now, delta=.01)
        r2 = h.m.check(app, later['check'], {later['checks'][0]['id']: later['checks'][0]['options'][0]}, live, tasks, now)  # (in the same second as the first was: both are kept)
        self.assertEqual((len(r2['results']), h.m.model(tasks)['concepts'][3]['n']), (1, 2))
        self.assertIsNone(h.m.sync('m-none', {}, []))

    def test_two_pages_on_one_sync_come_to_share_its_questions(self):
        h = self.h
        app, tasks, live, now = self.sync_set()
        a = h.m.sync(app, live, tasks, now)['check']
        b = h.m.sync(app, live, tasks, now)['check']  # (opened anew: questions made anew, in place of those nobody answered)
        self.assertNotEqual(a, b)
        self.assertEqual((h.m.sync(app, live, tasks, now, check=a)['check'], h.m.sync(app, live, tasks, now, check=b)['check']), (b, b))  # (the first page, its own gone, takes the one that is there)
        with h.book.read() as c:
            self.assertEqual(c.execute('SELECT COUNT(*) FROM checks').fetchone()[0], 1)
        self.assertNotIn(h.m.sync(app, live, tasks, now, check='../x')['check'], (a, b))  # (what is no id is none: a page opened anew)
        none = h.m.sync(h.m.add('A matter with nothing in it yet'), {}, [], now + 1)  # (nothing to ask of: no check is made)
        self.assertEqual((none['check'], none['checks'], none['result']), ('', [], None))

    def test_a_sync_passes_over_nothing_that_came_while_the_page_was_open(self):
        h = self.h
        app, tasks, live, now = self.sync_set()
        v = h.m.sync(app, live, tasks, now)  # (what the page was shown)
        h.say(self.k, 'user', 'and one more thing', now + 5)  # (said after that reading, before the click)
        h.say(self.k, 'tool', f'Edit({self.app}/more.py)', now + 6)
        h.m.index()
        self.assertTrue(h.m.synced(app, at=v['now'], now=now + 30))
        nxt = h.m.sync(app, live, tasks, now + 60)
        self.assertEqual((nxt['said_n'], [w['text'] for w in nxt['said']]), (1, ['and one more thing']))
        self.assertTrue(h.m.synced(app, at=now + 9999, now=now + 40))  # (a time from ahead is the click's own)
        self.assertAlmostEqual(h.m.sync(app, live, tasks, now + 60)['last'], now + 40, delta=.01)
        for odd in (now - 500, True, 'yesterday', None, -1):  # (and it never goes back, whatever is handed in)
            self.assertTrue(h.m.synced(app, at=odd, now=now + 40))
        self.assertAlmostEqual(h.m.sync(app, live, tasks, now + 60)['last'], now + 40, delta=.01)

    def test_the_release_question_is_asked_of_the_release_the_main_branch_stands_on_as_it_is_now(self):
        h = self.h
        app, tasks, live, now = self.sync_set()
        rel = lambda v: next(q for q in v['checks'] if q['kind'] == 'release')
        res = lambda v, answer, at: h.m.check(app, v['check'], {rel(v)['id']: answer}, live, tasks, at)
        # (a tag on the head of main, and one made later on an older commit: the head stands on its own)
        git(self.app, 'tag', 'v1.1')
        os.environ['T_DATE'] = f'{int(self.now) + 50} +0000'
        git(self.app, 'tag', '-a', 'v1.0.1', '-m', 'made late, on an older commit', 'HEAD~1')
        del os.environ['T_DATE']
        v = h.m.sync(app, live, tasks, now)
        r = res(v, 'released', now)
        self.assertEqual((rel(v)['tag'], r['wrong'], r['results'][0]['truth']), ('v1.1', 0, 'released'))
        # (read as released a moment ago, and a commit made since: what is told is of now, not of that reading)
        self.synced_at(now)
        h.m.desk(live, tasks, now)
        git(self.app, 'commit', '-q', '--allow-empty', '-m', 'one more')
        v = h.m.sync(app, live, tasks, now + 1)
        r = res(v, 'released', now + 1)
        self.assertEqual((r['wrong'], r['results'][0]['truth'], r['results'][0]['n']), (1, 'unreleased', 1))
        # (asked while it was released; a commit lands before the answer: the question has moved, and nothing is told of it)
        self.synced_at(now + 1)
        git(self.app, 'tag', 'v1.2')
        v = h.m.sync(app, live, tasks, now + 2)
        git(self.app, 'commit', '-q', '--allow-empty', '-m', 'landed while they were answering')
        r = res(v, 'released', now + 2)
        self.assertEqual((r['asked'], r['wrong'], r['moved'], r['results'][0]['moved'], r['results'][0]['right'], {'truth', 'n'} & set(r['results'][0])), (0, 0, 1, True, False, set()))

    def test_no_release_question_where_the_main_branch_stands_on_no_release(self):
        h = self.h
        app, tasks, live, now = self.sync_set()
        git(self.app, 'update-ref', '-d', 'refs/tags/v1.0')
        git(self.app, 'checkout', '-q', '-b', 'topic')
        git(self.app, 'commit', '-q', '--allow-empty', '-m', 'on the topic')
        git(self.app, 'tag', '-a', 'v9-topic', '-m', 'a release made on a branch')
        git(self.app, 'checkout', '-q', 'main')
        git(self.app, 'commit', '-q', '--allow-empty', '-m', 'on main, never released')
        v = h.m.sync(app, live, tasks, now)
        self.assertEqual(([q['kind'] for q in v['checks'] if q['kind'] == 'release'], v['ships']), ([], True))  # (tags there are; none says what of main is out)

    def test_who_decided_is_asked_only_where_the_record_names_one_side(self):
        h = self.h
        app, _, live, now = self.sync_set()
        mk = lambda *ds: [{**self.tasks[4], 'decisions': [{'what': w, 'at': self.now - 100 - i, **f} for i, (w, f) in enumerate(ds)]}]
        look = lambda tasks: (lambda v: ([q['what'] for q in v['checks'] if q['kind'] == 'decided'], [(d['what'], d['by']) for d in v['decided']]))(h.m.sync(app, live, tasks, now))
        # (neither side named: listed as decided, put down to nobody, and not asked about)
        self.assertEqual(look(mk(('use sqlite', {'by': 'other'}), ('keep it small', {}))), ([], [('use sqlite', ''), ('keep it small', '')]))
        # (one thing the record has as decided by both, under two topics: either answer would be told wrong)
        self.assertEqual(look(mk(('one thing', {'by': 'user', 'topic': 'a'}), ('one thing', {'by': 'agent', 'topic': 'b'}), ('another', {'by': 'agent'})))[0], ['another'])
        self.assertEqual(look([{**self.tasks[4], 'decisions': [{'what': 'with no time', 'by': 'user'}, {'what': 'from ahead', 'by': 'user', 'at': now + 500}, 'not a decision']}]), ([], []))
        # (asked, and then the record names the other side for it: moved, not told)
        v = h.m.sync(app, live, mk(('use sqlite', {'by': 'agent'})), now)
        q = next(q for q in v['checks'] if q['kind'] == 'decided')
        r = h.m.check(app, v['check'], {q['id']: 'agent'}, live, mk(('use sqlite', {'by': 'user'})), now)
        self.assertEqual((r['asked'], r['moved']), (0, 1))

    def test_the_open_question_offers_three_that_read_differently_and_is_answered_as_it_was_shown(self):
        h = self.h
        app, _, live, now = self.sync_set()
        t = lambda i, status, title=None, **f: {**self.tasks[1], 'id': i, 'title': title or i, 'status': status, **f}
        twin = [t('queued', 'todo'), t('twin', 'done', 'Queued ', closed=self.now - 60), t('reports', 'done', closed=self.now - 86400)]
        op = lambda tasks: next((q for q in h.m.sync(app, {}, tasks, now)['checks'] if q['kind'] == 'open'), None)
        self.assertIsNone(op(twin))  # (a done part that reads as the open one does is no choice, and two are not enough)
        self.assertIsNone(op(twin + [t('other open', 'doing', 'reports')]))  # (nor is a done part that reads as another open one does)
        tasks = twin + [t('first cut', 'done', closed=self.now - 6 * 86400)]
        self.assertEqual(sorted(op(tasks)['titles'].values()), ['first cut', 'queued', 'reports'])
        v = h.m.sync(app, {}, tasks, now)
        q = next(q for q in v['checks'] if q['kind'] == 'open')
        more = tasks + [t('newer', 'done', closed=self.now)]  # (another part done meanwhile: the three shown are as they were, and the answer is to them)
        self.assertEqual((lambda r: (r['asked'], r['wrong']))(h.m.check(app, v['check'], {q['id']: 't:queued'}, {}, more, now + 1)), (1, 0))
        self.synced_at(now)
        v = h.m.sync(app, {}, tasks, now + 2)
        q = next(q for q in v['checks'] if q['kind'] == 'open')
        closed = [dict(x, status='done', closed=now) if x['id'] == 'queued' else x for x in tasks]  # (the open one closed before the answer: moved)
        r = h.m.check(app, v['check'], {q['id']: 't:reports'}, {}, closed, now + 3)
        self.assertEqual((r['asked'], r['wrong'], r['moved']), (0, 0, 1))

    def test_a_sync_s_numbers_are_how_many_there_are_not_how_many_are_listed(self):
        h = self.h
        app, _, live, now = self.sync_set()
        t = lambda i: {**self.tasks[1], 'id': f'n{i}', 'title': f'part {i}', 'at': self.now - i}
        tasks = [t(i) for i in range(31)] + [{**self.tasks[4], 'decisions': [{'what': f'decided {i}', 'by': 'agent', 'at': self.now - 100 - i} for i in range(31)]}]
        os.environ['T_DATE'] = f'{int(self.now) - 3600} +0000'
        for i in range(43):
            git(self.app, 'commit', '-q', '--allow-empty', '-m', f'more {i}')
        os.environ['T_DATE'] = f'{int(self.now) - 30 * 86400} +0000'
        git(self.app, 'commit', '-q', '--allow-empty', '-m', 'made with a clock set back')  # (git's own --since stops here and sees none of those under it)
        del os.environ['T_DATE']
        v = h.m.sync(app, live, tasks, now)
        self.assertEqual((v['moved_n'], len(v['moved']), v['decided_n'], len(v['decided']), v['commits_n'], len(v['commits']), v['commits_more']), (32, 30, 31, 30, 46, 40, False))
        rel = next(q for q in v['checks'] if q['kind'] == 'release')
        self.assertEqual(h.m.check(app, v['check'], {rel['id']: 'unsure'}, live, tasks, now)['results'][0]['n'], 46)  # (forty-six wait, not the forty that are listed)
        self.assertEqual(h.m.desk(live, tasks, now)['cards'][0]['ahead'], 46)
        for i in range(8):  # (more releases than a matter's page lists)
            git(self.app, 'tag', f'r{i}', f'HEAD~{i + 1}')
        self.assertEqual(h.m.sync(app, live, tasks, now)['tags_n'], 9)

    def test_a_commit_is_in_one_sync_and_only_one(self):
        h = self.h
        app, tasks, live, _ = self.sync_set()
        at = int(self.now) + 100
        self.synced_at(at - 50)
        os.environ['T_DATE'] = f'{at} +0000'
        git(self.app, 'commit', '-q', '--allow-empty', '-m', 'made in the second of the sync')
        del os.environ['T_DATE']
        got = lambda now: [c['text'] for c in h.m.sync(app, live, tasks, now)['commits']]
        self.assertEqual(got(at + .8), [])  # (its second is not over: for the next reading)
        self.synced_at(at + .8)
        self.assertEqual(got(at + 5), ['made in the second of the sync'])
        self.synced_at(at + 5)
        self.assertEqual(got(at + 9), [])

    def test_the_main_branch_is_the_one_the_origin_calls_its_head_not_the_one_checked_out(self):
        h = self.h
        git(self.app, 'branch', '-m', 'main', 'trunk')
        git(self.app, 'update-ref', 'refs/remotes/origin/trunk', 'refs/heads/trunk')
        git(self.app, 'symbolic-ref', 'refs/remotes/origin/HEAD', 'refs/remotes/origin/trunk')
        git(self.app, 'checkout', '-q', '-b', 'topic')
        git(self.app, 'commit', '-q', '--allow-empty', '-m', 'on the topic')
        repo = h.m.repo.of(self.app, fresh=True)
        self.assertEqual((repo['branch'], repo['since'], repo['ahead_n']), ('trunk', 'v1.0', 2))
        self.assertNotIn('on the topic', [c['text'] for c in h.m.repo.since(self.app, 0, int(self.now) + 100)[0]])

    def test_what_was_thrown_in_for_a_matter_is_not_pushed_out_by_what_was_thrown_in_elsewhere(self):
        h = self.h
        app, tasks, live, now = self.sync_set()
        other = h.m.add('Another matter')
        mine = h.m.idea_add('for the app', matter=app, now=self.now - 3600)
        old = h.m.idea_add('thrown in long ago, still kept', matter=app, now=self.now - 90 * 86400)
        gone = h.m.idea_add('thrown in long ago, used long ago', matter=app, now=self.now - 90 * 86400)
        loose = h.m.idea_add('of no matter yet', now=self.now - 60)
        with h.book.tx() as c:
            c.execute("UPDATE ideas SET state = 'used', closed = ? WHERE id = ?", (self.now - 80 * 86400, gone))
            c.executemany('INSERT INTO ideas (id, text, at, matter) VALUES (?, ?, ?, ?)', [(f'i-x{i}', f'elsewhere {i}', self.now - i, other) for i in range(501)])
        v = h.m.sync(app, live, tasks, now)
        self.assertEqual((sorted(i['id'] for i in v['ideas']), v['ideas_n']), (sorted([mine, old, loose]), 3))

    def test_a_page_s_name_is_only_ever_the_whole_of_what_was_said(self):
        h = self.h
        h.m.index()
        app, rows = h.mid('app'), h.m.rows()
        named = lambda text: h.m.card_named(text, rows)
        self.assertEqual([named(t) for t in ('看板', ' 打开 看板。', '给我看看记住的', 'Show me the board.', '周报', 'the back', '简报')],
                         [('board', '', 'day'), ('board', '', 'day'), ('mem', '', 'day'), ('board', '', 'day'), ('review', '', 'week'), ('model', '', 'day'), ('review', '', 'day')])
        self.assertEqual([named(t) for t in ('app 的看板', 'show me the board of app', "Show me app’s board", 'app 简报', '对齐 app')],
                         [('board', app, 'day'), ('board', app, 'day'), ('board', app, 'day'), ('brief', app, 'day'), ('sync', app, 'day')])
        # (words for an agent, however short: an answer to its question, an order, a name that only begins as the matter's does)
        for words in ('同步的', '去同步一下', 'Go sync app', 'Report to me', 'app: open appBoard', '帮我把看板重做一下', '看板上那个按钮坏了', 'back', 'app 周报', 'the board is broken', 'app', '', 'x' * 61):
            self.assertIsNone(named(words), words)
        # (the thing that was built, as it is asked for out loud: its page, its interface, with the small words people put around a wish)
        for words in ('那就打开app界面吧', '打开app页面，需要在这里打开', '打开 app 界面', '好，那就把 app 页面打开', '把app的界面调出来吧', 'open the app page here', '在这里打开 app 的网页', 'app 的产品页面', 'show me the app site'):
            self.assertEqual(named(words), ('product', app, 'day'), words)
        self.assertEqual([named(t) for t in ('打开app的看板页面吧', '那就看看简报吧', '把记住的调出来')], [('board', app, 'day'), ('review', '', 'day'), ('mem', '', 'day')])
        for words in ('app 的界面有点丑，改一下', '打开app页面，然后把按钮改成蓝色', '把 app 页面打开的按钮改一下', 'app 页面打不开', '打开app页面看看报错', '把 app 的页面打开速度优化一下', '界面', '打开页面', 'the app page is slow'):
            self.assertIsNone(named(words), words)  # (anything more than the wish to see it: words for its agent. And a page that only a matter has, with no matter named, is no page's name)
        # (said to a matter itself, on its page or picked: its own pages, and only when asked for with a verb; a bare word may be an answer to its agent)
        own = lambda text: h.m.card_named(text, rows, own=app, verb=True)
        self.assertEqual([own(t) for t in ('打开产品页面', '把界面打开', '就在这里打开界面吧', '打开看板', '打开简报', 'open the page', '打开说过的')],
                         [('product', app, 'day'), ('product', app, 'day'), ('product', app, 'day'), ('board', app, 'day'), ('brief', app, 'day'), ('product', app, 'day'), ('said', '', 'day')])
        for words in ('产品', '界面', '看板', '同步', '页面', 'page', '打开产品页面看看报错', '打开文件'):
            self.assertIsNone(own(words), words)
        self.assertEqual([M.look_asked(t) for t in ('打开 app 的控制台看看', '那就调出 app 的日志', 'open the app console', 'app 的测试挂了，看看', '看看 app 为什么挂了', '重新打开一下 app')], [True, True, True, False, False, False])
        lib = h.m.add('Portal')  # (a matter merged into another is still named by the title it had, and its card is the other's)
        h.m.set(lib, into=app)
        rows = h.m.rows()
        self.assertEqual(h.m.card_named('show me the board of Portal', rows), ('board', app, 'day'))
        self.assertEqual(h.m.judge_read(json.dumps({'kind': 'show', 'card': 'review', 'span': 'week', 'matter': app}), {app})['matter'], '')  # (a page that is no matter's is not said to be one's)

    def test_the_desk_s_numbers_are_how_many_there_are(self):
        h = self.h
        ks = [h.session(f'done {i}', at=self.now - 50) for i in range(13)]
        tasks = [{**self.tasks[4], 'decisions': [{'what': f'decided {i}', 'by': 'agent', 'at': self.now - 100 - i} for i in range(9)]}]
        d = h.m.desk({k: {'st': 'unseen', 'replied': self.now - i} for i, k in enumerate(ks)}, tasks, self.now)
        self.assertEqual((len(d['fresh']), d['fresh_n'], len(d['decided']), d['decided_n']), (12, 13, 8, 9))

    def test_a_matter_s_product_is_a_whole_web_address_and_what_is_remarked_on_it_is_kept(self):
        h = self.h
        h.m.index()
        app = h.mid('app')
        ok = lambda u: h.m.product_set(app, u)
        self.assertEqual([ok(u) for u in ('https://app.example/x?y=1#z', 'http://localhost:3000', ' http://127.0.0.1:8080/a ')], [True] * 3)
        self.assertEqual(h.m.product(app)['url'], 'http://127.0.0.1:8080/a')
        # (not an address of the web, not whole, or with a name and password in it: left as it was)
        self.assertEqual([ok(u) for u in ('javascript:alert(1)', 'data:text/html,x', 'file:///etc/passwd', 'ftp://x.example', 'https://', 'https://a b', 'https://u:p@app.example/', '//app.example', 'app.example', 'https://x.example/' + 'a' * 2001)], [False] * 10)
        self.assertEqual((h.m.product(app)['url'], h.m.product_set('m-none', 'https://app.example'), h.m.product('m-none')), ('http://127.0.0.1:8080/a', False, None))
        a = h.m.note_add(app, ' the button is too small ', 'http://127.0.0.1:8080/a', .344, .12, 1200, 800, now=self.now - 30)
        b = h.m.note_add(app, 'on the whole: too busy', 'javascript:x', 2, .5, -1, 'wide', now=self.now - 20)  # (a spot that is none, an address that is none: a remark on the whole)
        self.assertEqual([h.m.note_add(app, ''), h.m.note_add('m-none', 'x')], [None, None])
        with self.assertRaises(ValueError):
            h.m.note_add(app, 'x' * (M.NOTE_MAX + 1))  # (too long: refused, not cut short)
        notes = {n['id']: n for n in h.m.product(app)['notes']}
        self.assertEqual(((notes[a]['text'], notes[a]['x'], notes[a]['w']), (notes[b]['url'], notes[b]['x'], notes[b]['y'], notes[b]['w'])), (('the button is too small', .344, 1200), ('', None, None, None)))
        self.assertEqual([ok(u) for u in ('https://app.example:99999/x', 'http://[::1')], [False, False])  # (an address a browser would not take)
        long = 'https://app.example/?q=' + 'a' * 1970
        self.assertEqual((ok(long), h.m.product(h.m.real(h.m.rows(), app))['url'] == long, h.m.note_add(app, 'on a long address', long) is not None, h.m.product(app)['notes'][0]['url'] == long), (True, True, True, True))  # (kept whole, in the remark too)
        other = h.m.add('Another')
        real, said, text = h.m.notes_take(app, [b, a, 'n-none', 7, a])
        self.assertEqual((real, [n['id'] for n in said], text), (app, [a, b], 'Remarks on the product as it is shown at http://127.0.0.1:8080/a:\n1. [at 34% from the left, 12% from the top of a view 1200x800] the button is too small\n2. on the whole: too busy'))
        # (taken once: another page asking for the same, or the same asked again, gets nothing; to the page they are still open meanwhile)
        self.assertEqual((h.m.notes_take(app, [a, b])[1], [n['state'] for n in h.m.product(app)['notes'] if n['id'] in (a, b)], h.m.note_set(app, a, 'dropped')), ([], ['open', 'open'], False))
        self.assertEqual((h.m.notes_went([a], 'sent'), h.m.notes_went([b], 'open'), h.m.notes_went([a], 'open'), h.m.notes_went([a], 'gone')), (1, 1, 0, 0))  # (one went, one did not and is open again)
        self.assertEqual((h.m.notes_take(app, [a])[1], h.m.notes_take(other, [b])[1], h.m.notes_take(app, [])[1], h.m.notes_take(app, 'x')[1]), ([], [], [], []))  # (what went is not told again; a remark is told only for its own matter)
        self.assertEqual(h.m.notes_take(app, [b])[2], 'Remarks on the product: on the whole: too busy')
        h.m.settle()  # (the deck started again with remarks in hand: open again)
        # (dropped and taken up again, by its own matter only; one that went stays what it is)
        self.assertEqual((h.m.note_set(other, b, 'dropped'), h.m.note_set(app, b, 'dropped'), h.m.note_set(app, b, 'dropped'), h.m.note_set(app, b, 'open'), h.m.note_set(app, a, 'open'), h.m.note_set(app, a, 'dropped'), h.m.note_set(app, b, 'sent')),
                         (False, True, False, True, False, False, False))
        with h.book.tx() as c:  # (three hundred dealt with since: the one still open is on the page all the same)
            c.executemany("INSERT INTO notes (id, matter, text, at, state) VALUES (?, ?, 'older and done', ?, 'sent')", [(f'n-x{i}', app, self.now + i) for i in range(300)])
        self.assertEqual((h.m.product(app)['notes'][0]['state'], b in [n['id'] for n in h.m.product(app)['notes']], h.m.product_set(app, ''), h.m.product(app)['url']), ('open', True, True, ''))
        self.assertEqual(h.m.card_named('app 的产品', h.m.rows()), ('product', app, 'day'))

    def test_a_matter_has_several_pages_each_by_its_name_and_words_call_one_up_by_it(self):
        h = self.h
        h.m.index()
        app, lib = h.mid('app'), h.m.add('Library')
        pages = lambda mid=app: [(p['name'], p['url']) for p in h.m.product(mid)['pages']]
        by = lambda mid=app: [(p['name'], p['by'], p['ask']) for p in h.m.product(mid)['pages']]
        put = lambda url, name='', **k: h.m.product_set(app, url, name, **k)
        # ---- the person's own: the first has no name; a page added by a name; the one last given or shown is the one in view
        self.assertEqual((put('http://127.0.0.1:8790/', now=1), put('http://127.0.0.1:22090/', 'flexproxy', now=2), h.m.product(app)['page'], put('http://127.0.0.1:8790/', now=3), h.m.product(app)['page'], h.m.product(app)['url'], pages()),
                         (True, True, 'flexproxy', True, '', 'http://127.0.0.1:8790/', [('', 'http://127.0.0.1:8790/'), ('flexproxy', 'http://127.0.0.1:22090/')]))
        self.assertEqual((put('http://127.0.0.1:1/', 'a', now=5), put('http://127.0.0.1:2/', 'b', now=5), h.m.product(app)['page']), (True, True, 'b'))  # (two given at one moment: the later made)
        put('', 'a'), put('', 'b')
        # (a name said again, in other letters or of another width, with another address: the page is now there; an address given again by another name: that page has the name now)
        self.assertEqual((put('http://127.0.0.1:22091/', 'ＦlexProxy'), pages()[1], put('http://127.0.0.1:22091/', 'proxy'), pages()[1], put('http://127.0.0.1:8790/', 'proxy'), pages()),
                         (True, ('ＦlexProxy', 'http://127.0.0.1:22091/'), True, ('proxy', 'http://127.0.0.1:22091/'), False, [('', 'http://127.0.0.1:8790/'), ('proxy', 'http://127.0.0.1:22091/')]))
        # (an address with and without the stroke after its host is one address: said again that way, it is the page it is)
        self.assertEqual((put('http://127.0.0.1:8790', '控制台台'), pages()[0], put('http://127.0.0.1:8790/', ''), put('http://127.0.0.1:8790', by='agent-1'), len(pages()), put('http://127.0.0.1:8790/', '', was='控制台台')), (True, ('控制台台', 'http://127.0.0.1:8790/'), True, True, 2, True))
        # (changed by the name it had: its name, its address, or both, in its place. Not when it is gone, and not into the name or the address of another page: nothing else is touched in its stead)
        self.assertEqual((put('http://127.0.0.1:8790/', '控制台', was=''), put('http://127.0.0.1:8791/', '控制台', was='控制台'), pages()), (True, True, [('控制台', 'http://127.0.0.1:8791/'), ('proxy', 'http://127.0.0.1:22091/')]))
        self.assertEqual([put('http://127.0.0.1:8791/', 'proxy', was='控制台'), put('http://127.0.0.1:22091/', '控制台', was='控制台'), put('http://x.example/', 'x', was='gone'), put('', was='gone'), put('', '控制台', was='gone'), put('http://x.example/', '控制台', was=7)], [False] * 6)
        self.assertEqual(pages(), [('控制台', 'http://127.0.0.1:8791/'), ('proxy', 'http://127.0.0.1:22091/')])
        # (taken away: by the name it has; one that is not there: nothing to do)
        self.assertEqual((put('', 'nope'), put('', was='proxy'), pages(), put('', '控制台'), pages(), h.m.product(app)['url'], h.m.product(app)['page']), (True, True, [('控制台', 'http://127.0.0.1:8791/')], True, [], '', ''))
        # (only text is an address or a name: nothing else is read as one, or as "none")
        put('http://127.0.0.1:8790/')
        self.assertEqual([h.m.product_set(app, u, n) for u, n in ((False, ''), (None, ''), (0, ''), ([], ''), ('http://x.example/', 7), ('http://x.example/', ['a']), ('http://x.example/\ud800', ''), ('http://x.example/', 'a\ud800'),
                                                                 ('http://x.example/', 'n' * 41), ('http://x.example/', 'a<b'), ('http://x.example/', 'a"b'), ('http://x.example/', 'two\x00lines'), ('ftp://x.example/', 'x'), ('HTTP://x.example/', 'x'))]
                         + [h.m.product_set('m-none', 'http://x.example/', 'x'), pages() == [('', 'http://127.0.0.1:8790/')]], [False] * 15 + [True])
        self.assertEqual((h.m.page_name('  the   console '), h.m.page_name(None), h.m.page_name(7), h.m.page_name('x' * 40) == 'x' * 40), ('the console', '', None, True))
        # (no more pages than a matter has)
        self.assertEqual(([put(f'http://127.0.0.1:{3000 + i}/', f'p{i}') for i in range(12)], len(pages())), ([True] * 11 + [False], 12))
        for i in range(11):
            self.assertTrue(put('', f'p{i}'))
        self.assertEqual(pages(), [('', 'http://127.0.0.1:8790/')])
        # ---- a session's: it adds pages and moves its own; what the person gave it does not change
        show = lambda url, name='', ask=False, who='agent-1', **k: h.m.product_set(app, url, name, by=who, ask=ask, **k)
        # (the person's page with no name may be given one; the name they gave is theirs, and so is the address)
        self.assertEqual((show('http://127.0.0.1:8790/', '控制台'), pages(), by()), (True, [('控制台', 'http://127.0.0.1:8790/')], [('控制台', '', False)]))
        self.assertEqual((show('http://127.0.0.1:8790/', 'other name'), show('http://127.0.0.1:9999/', '控制台'), pages(), by()),
                         (True, True, [('控制台', 'http://127.0.0.1:8790/'), ('控制台 2', 'http://127.0.0.1:9999/')], [('控制台', '', False), ('控制台 2', 'agent-1', False)]))  # (shown under a name of theirs: kept beside it, under a name of its own)
        # (its own, and another session's: moved to another address, given a name where it had none; out on the web: not to be opened until the person says)
        self.assertEqual((show('https://docs.example/a', 'docs', ask=True), show('https://docs.example/b', 'docs', ask=True, who='agent-2'), show('http://127.0.0.1:5173/'), show('http://127.0.0.1:5173/', 'dev'), by()[2:]),
                         (True, True, True, True, [('docs', 'agent-2', True), ('dev', 'agent-1', False)]))
        # (shown again: the page it is, as it stands; the person's word that it may be opened stays theirs, and what they give themselves needs none)
        self.assertEqual((h.m.product_ok(app, 'DOCS'), h.m.product_ok(app, 'nope'), h.m.product_ok('m-none', 'docs'), h.m.product_ok(app, 7), show('https://docs.example/b', 'docs', ask=True), by()[2]), (True, False, False, False, True, ('docs', 'agent-2', False)))
        self.assertEqual((show('https://far.example/', 'far', ask=True), by()[-1], put('https://far.example/'), by()[-1]), (True, ('far', 'agent-1', True), True, ('far', '', False)))
        self.assertEqual((show('https://far.example/', 'far', who='\ud800bad\x00 name' * 20), len(by()), h.m.product_set(app, 'http://x.example/', 'p', by='a'), h.m.product_set(app, '', 'p', by='a')), (True, 5, True, True))
        for n in ('控制台 2', 'docs', 'dev', 'far', '控制台'):
            put('', n)
        self.assertEqual(pages(), [])
        # (the one page a matter had before it could have several is the first of its pages, taken over once)
        with h.book.tx() as c:
            c.execute("INSERT INTO products (matter, url, at) VALUES (?, 'http://localhost:3000', 9)", (lib,))
        again = M.Matters(h.book, roots=h.m.roots)
        self.assertEqual((pages(lib), again.product(lib)['url'], M.Matters(h.book, roots=h.m.roots).product_set(lib, ''), M.Matters(h.book, roots=h.m.roots).product(lib)['pages']), ([('', 'http://localhost:3000')], 'http://localhost:3000', True, []))
        # (a matter merged into another: its pages are that one's, to see, to change and to call up; one of a name the other has already stays behind it)
        old = h.m.add('Old App')
        h.m.product_set(old, 'http://127.0.0.1:7001/', 'legacy'), h.m.product_set(old, 'http://127.0.0.1:7002/', 'shared'), put('http://127.0.0.1:7003/', 'shared'), h.m.set(old, into=app)
        self.assertEqual((pages(), pages(old), h.m.page_named('打开 legacy'), put('http://127.0.0.1:7009/', 'legacy 2', was='legacy'), pages(), put('', 'legacy 2'), put('', 'shared'), pages()),
                         ([('legacy', 'http://127.0.0.1:7001/'), ('shared', 'http://127.0.0.1:7003/')], [('legacy', 'http://127.0.0.1:7001/'), ('shared', 'http://127.0.0.1:7003/')], (app, 'legacy'), True,
                          [('legacy 2', 'http://127.0.0.1:7009/'), ('shared', 'http://127.0.0.1:7003/')], True, True, [('shared', 'http://127.0.0.1:7002/')]))
        put('', 'shared'), h.m.set(old, hidden=True)
        # ---- called up by name
        put('http://127.0.0.1:8790/', '控制台'), put('http://127.0.0.1:22090/', 'flexproxy'), h.m.product_set(lib, 'http://127.0.0.1:9000/', 'Reading Room'), h.m.product_set(lib, 'http://127.0.0.1:9001/')
        self.assertEqual(h.m.pages_of(), {app: ['控制台', 'flexproxy'], lib: ['Reading Room']})
        named = lambda t, **k: h.m.page_named(t, **k)
        for t in ('打开 app 的控制台', '打开app的控制台', '把 app 的控制台调出来吧', 'app 控制台', '打开控制台，需要在这里打开', 'open the 控制台 of app'):
            self.assertEqual(named(t), (app, '控制台'), t)
        for t in ('app flexproxy', '打开 flexproxy', '把 flexproxy 调出来', '打开flexproxy我看看效果怎么样', 'show me flexproxy', '打开 app 的 flexproxy 页面'):
            self.assertEqual(named(t), (app, 'flexproxy'), t)
        # (… with what kind of thing it is said after its name, and the small words people put before and after a wish)
        for t in ('打开flexproxy控制台', '打开 flexproxy 的界面', 'open flexproxy console', '把 flexproxy 页面调出来', '同时打开flexproxy控制台呢', '打开 app 的 flexproxy 控制台', '顺便把 flexproxy 的页面打开吧'):
            self.assertEqual(named(t), (app, 'flexproxy'), t)
        self.assertEqual([named(t) for t in ('打开 flexproxy 控制台然后改一下', 'flexproxy 控制台报错了', '打开 flexproxy 控制台的日志')], [None] * 3)
        # (the bare name with no matter beside it is no request: a page has the name a session gave it, which may be any word)
        self.assertEqual([named(t) for t in ('flexproxy', '控制台', 'reading room', 'flexproxy 页面')], [None] * 4)
        self.assertEqual((named('open the reading room'), named('Library 的 reading room'), named('打开 app 的 reading room')), ((lib, 'Reading Room'), (lib, 'Reading Room'), None))  # (a page of another matter than the one named is not what the words name)
        # (heard a little wrong, as speech put into writing is: still that page when the words ask to see it, and it is near no other)
        self.assertEqual((named('打开flexyproxy我看看效果怎么样'), named('open flex-proxy'), named('open flex-proxy here'), named('flexyproxy'), named('打开 proxy')), ((app, 'flexproxy'), (app, 'flexproxy'), (app, 'flexproxy'), None, None))
        h.m.product_set(lib, 'http://127.0.0.1:9002/', 'flexproxi')
        self.assertEqual((named('打开 flexyproxy'), named('打开 flexproxy'), named('打开 flexproxi')), (None, (app, 'flexproxy'), (lib, 'flexproxi')))  # (near two: neither)
        self.assertEqual((named('打开 app 的 flexyproxy'), named('打开 library 的 flexyproxy')), ((app, 'flexproxy'), (lib, 'flexproxi')))  # (… unless the matter is named: only its pages count)
        # (said to a matter itself, words are its agent's unless they are plainly a page: no name is guessed there; and a verb of Latin letters stands by itself)
        h.m.product_set(app, 'http://127.0.0.1:9100/', 'api'), h.m.product_set(app, 'http://127.0.0.1:9101/', 'configs')
        self.assertEqual([named(t, own=app, verb=True) for t in ('open config', 'openapi', 'open api', 'open configs', '打开flexyproxy')], [None, None, (app, 'api'), (app, 'configs'), None])
        self.assertEqual([named(t) for t in ('openapi', 'open config', 'showapi')], [None, (app, 'configs'), None])
        h.m.product_set(app, '', 'api'), h.m.product_set(app, '', 'configs')
        # (anything more in the words, and they are words like any other)
        for t in ('打开 flexproxy 然后把按钮改成蓝色', 'flexproxy 的界面太丑了改一下', 'open flexproxy and fix the bug', '控制台报错了', 'app 的控制台报错了', '打开 app', 'x' * 61, ''):
            self.assertIsNone(named(t), t)
        # (a name two matters' pages have is neither's by itself, and each one's with its matter named or said to it)
        h.m.product_set(lib, 'http://127.0.0.1:9003/', '控制台')
        self.assertEqual((named('打开控制台'), named('打开 app 的控制台'), named('打开 library 的控制台'), named('打开控制台', own=lib), named('打开控制台', own=app, verb=True)), (None, (app, '控制台'), (lib, '控制台'), (lib, '控制台'), (app, '控制台')))
        # (said to a matter itself: only with a verb, as an answer to its agent may be the name alone)
        self.assertEqual((named('flexproxy', own=app, verb=True), named('打开 flexproxy', own=app, verb=True), named('把flexproxy调出来', own=app, verb=True), named('打开 app 的 flexproxy', own=app, verb=True)), (None, (app, 'flexproxy'), (app, 'flexproxy'), (app, 'flexproxy')))
        # (the thing that was built, by more of the words people have for it; with no page of that name, the matter's product)
        h.m.product_set(app, '', '控制台'), h.m.product_set(lib, '', '控制台')
        self.assertEqual([h.m.card_named(t) for t in ('打开 app 的控制台', 'app console', '把 app 的演示调出来', 'open the app dashboard', '打开 app 前端我看看', '控制台', 'openthe app console', 'showme the app board')],
                         [('product', app, 'day')] * 5 + [None] * 3)
        # (the lead-in is taken off word by word: words made of nothing but such words, or a great many of them before something else, cost no time)
        began = time.time()
        for t in ('那就' * 30, ('那就好的' * 15), ('好的好' * 20), ('在这里这里' * 12), ('那 就 好 ' * 15)[:60], '打开' + '看' * 58, '把' * 59 + 'x', ('那就那么那就好的好现在直接麻烦请帮我给我让我我想我要再在这里' * 2)[:59] + 'x', '吧' * 60, 'please ' * 8 + 'x'):
            self.assertEqual((h.m.card_named(t[:60]), h.m.page_named(t[:60]), M.look_asked(t[:60])), (None, None, t.startswith('打开')), t)
        self.assertLess(time.time() - began, 1)
        self.assertEqual((M.card_leads('那就把看板'), h.m.card_named('好的那就帮我把 app 的看板打开吧'), M.look_asked('那就请直接打开 app 的日志'), M.look_asked('pleaseopen x')), (['看板', '把看板', '就把看板', '那就把看板'], ('board', app, 'day'), True, False))
        # (the judge is told each matter's pages, and may name one of them: by a name the matter has, in whatever letters)
        prompt = h.m.judge_prompt('打开那个代理的页面', [{'id': app, 'title': 'app', 'st': 'idle', 'last': 'x'}, {'id': lib, 'title': 'Library', 'st': 'idle', 'last': ''}])
        self.assertIn(f'{app} | app | idle | x | flexproxy\n{lib} | Library | idle |  | Reading Room, flexproxi', prompt)
        read = lambda page, mid=app, card='product': h.m.judge_read(json.dumps({'kind': 'show', 'card': card, 'matter': mid, 'page': page}), {app, lib}, h.m.pages_of()).get('page')
        self.assertEqual([read('FlexProxy'), read(' flexproxy '), read('reading room'), read('nope'), read(7), read('flexproxy', card='board'), read('Reading Room', lib)], ['flexproxy', 'flexproxy', '', '', '', '', 'Reading Room'])
        self.assertNotIn('page', h.m.judge_read(json.dumps({'kind': 'say', 'matter': app, 'page': 'flexproxy'}), {app}, h.m.pages_of()))
        # (the matter a session's words go to now: where the last of them went)
        k = h.session('talk', at=self.now - 500)
        with h.book.tx() as c:
            c.executemany("INSERT OR REPLACE INTO went (kept, seg, n, matter, how, at) VALUES (?, 1, ?, ?, 'steps', ?)", [(k, 1, lib, 10), (k, 2, app, 20), (k, 3, '', 30)])
        self.assertEqual((h.m.of_kept(k), h.m.of_kept('k-none'), h.m.of_kept(None)), (app, '', ''))

    def test_an_answer_s_blocks_are_taken_only_as_what_there_are_templates_for(self):
        m = self.h.m
        read = lambda *bs: M.Matters.blocks_read(list(bs), {'S1', 'S2'})
        self.assertEqual(read({'kind': 'numbers', 'items': [{'label': 'Commits', 'value': 18, 'note': 'since v1'}, {'label': '', 'value': 'x'}, {'label': 'no value'}, 'x']}), [{'kind': 'numbers', 'items': [{'label': 'Commits', 'value': '18', 'note': 'since v1'}]}])
        self.assertEqual(read({'kind': 'table', 'title': 'T', 'columns': ['a', 'b'], 'rows': [['1'], ['2', '3', '4'], 'x', [], ['', '']]}), [{'kind': 'table', 'title': 'T', 'columns': ['a', 'b'], 'rows': [['1', ''], ['2', '3']]}])
        self.assertEqual(read({'kind': 'timeline', 'items': [{'when': 'Mon', 'text': 'did <b>x</b>', 's': 'S1'}, {'text': 'no when'}, {'when': 'Tue', 'text': ''}]})[0]['items'], [{'when': 'Mon', 'text': 'did <b>x</b>', 'note': '', 's': 'S1'}])
        self.assertEqual(read({'kind': 'list', 'title': 'Open', 'items': [{'text': 'p', 'note': 'n', 's': 'S9'}]})[0]['items'], [{'when': '', 'text': 'p', 'note': 'n', 's': ''}])  # (a mark that was not handed in is none)
        self.assertEqual(read({'kind': 'choices', 'question': 'q', 'options': ['a', 'a', 'b', '', 7, 'c', 'd', 'e']}), [{'kind': 'choices', 'question': 'q', 'options': ['a', 'b', '7', 'c']}])
        # (what is no block, a kind there is no template for, one with nothing in it, a table of one column, a choice of one: left out)
        self.assertEqual(read('nope', {'kind': 'html', 'html': '<script>'}, {'kind': 'numbers', 'items': []}, {'kind': 'table', 'columns': ['a'], 'rows': [['1']]}, {'kind': 'choices', 'options': ['', None]}, {'kind': 'list', 'items': 'x'}), [])
        self.assertEqual((len(read(*[{'kind': 'list', 'items': [{'text': str(i)}]} for i in range(20)])), len(read({'kind': 'list', 'items': [{'text': 'x' * 900}]})[0]['items'][0]['text']), M.Matters.blocks_read('x'), M.Matters.blocks_read(None)), (M.BLOCK_MAX, 300, [], []))
        src = [{'id': 'S1', 'kind': 'turn'}, {'id': 'S2', 'kind': 'task'}, {'id': 'S3', 'kind': 'day'}]
        text, used, blocks = m.answer_read(json.dumps({'answer': 'Two things.', 'used': [], 'blocks': [{'kind': 'list', 'items': [{'text': 'one', 's': 'S2'}, {'text': 'two', 's': 'S7'}]}]}), src)
        self.assertEqual((text, used, [x['s'] for x in blocks[0]['items']]), ('Two things.', [src[1]], ['S2', '']))  # (a source a block rests on is among those shown)
        a = m.ask_add('what is open', 'ask', '', '', 'answering', now=self.now)
        m.ask_set(a, 'answered', answer=text, sources=used, blocks=blocks)
        self.assertEqual((m.ask(a)['blocks'], m.ask(m.ask_add('plain', 'ask', '', '', 'answering', now=self.now))['blocks']), (blocks, []))
        try:  # (a record from before answers carried blocks is given the place for them)
            with self.h.book.tx() as c:
                c.execute('ALTER TABLE asks DROP COLUMN blocks')
        except sqlite3.OperationalError:
            return  # (an SQLite that cannot take a column away: nothing to try this on)
        again = M.Matters(self.h.book, roots=self.h.roots)
        self.assertEqual((again.ask(a)['blocks'], again.ask(a)['answer']), ([], 'Two things.'))

    def test_what_a_reply_brings_is_kept_and_read_whatever_it_is(self):
        m, read = self.h.m, lambda *bs: M.Matters.blocks_read(list(bs), {'S1'})
        # (nought is a figure; a truth value is none; half a character is no character)
        self.assertEqual(read({'kind': 'numbers', 'items': [{'label': 'Serious defects', 'value': 0}, {'label': 'Ratio', 'value': 0.0}, {'label': 'Flag', 'value': True}]})[0]['items'], [{'label': 'Serious defects', 'value': '0', 'note': ''}, {'label': 'Ratio', 'value': '0.0', 'note': ''}])
        self.assertEqual(read({'kind': 'table', 'columns': ['a', 'b'], 'rows': [[0, 4], [0, 0]]})[0]['rows'], [['0', '4'], ['0', '0']])
        self.assertEqual(read({'kind': 'list', 'items': [{'text': 'half \ud800 a character'}]})[0]['items'][0]['text'], 'half a character')
        # (one next question is a choice; the same one given many times is one, and what comes after it is still seen)
        self.assertEqual([read({'kind': 'choices', 'options': o})[0]['options'] for o in (['only this?'], ['same?'] * 9 + ['another?'])], [['only this?'], ['same?', 'another?']])
        src = [{'id': 'S1', 'kind': 'turn'}]
        text, used, blocks = m.answer_read(json.dumps({'answer': 'With \ud800 half a character.', 'blocks': [{'kind': 'list', 'items': [{'text': 'kept \udfff too', 's': 'S1'}]}]}), src)
        a = m.ask_add('q', 'ask', '', '', 'answering', now=self.now)
        self.assertTrue(m.ask_set(a, 'answered', answer=text, sources=used, blocks=blocks))  # (it can be kept: the whole answer is not lost for one bad character)
        self.assertEqual((m.ask(a)['answer'], m.ask(a)['blocks'][0]['items'][0]['text']), ('With  half a character.', 'kept too'))
        # (a long answer with full blocks is read whole; one that cannot be read is not shown as it came)
        big = {'answer': 'Two tables.', 'blocks': [{'kind': 'table', 'columns': list('abcdef'), 'rows': [['x' * 170] * 6] * 20}] * 2}
        self.assertEqual((len(json.dumps(big)) > 40000, m.answer_read(json.dumps(big), src)[0], len(m.answer_read(json.dumps(big), src)[2])), (True, 'Two tables.', 2))
        with self.assertRaises(ValueError):
            m.answer_read('{"answer": "cut off in the mid', src)
        self.assertEqual(m.answer_read('Plain words, no braces.', src)[0], 'Plain words, no braces.')
        # (what is kept is read as a reply is: a row another version wrote does not stop the page; and blocks given as none are none)
        with self.h.book.tx() as c:
            c.execute("UPDATE asks SET blocks = ?, sources = ? WHERE id = ?", ('[null, {"kind": "list", "items": [{"text": "still here", "s": "S9"}]}, 7]', '[{"id": "S1"}, null, "x"]', a))
        self.assertEqual((m.ask(a)['blocks'], m.ask(a)['sources']), ([{'kind': 'list', 'title': '', 'items': [{'when': '', 'text': 'still here', 'note': '', 's': ''}]}], [{'id': 'S1'}]))
        with self.h.book.tx() as c:
            c.execute("UPDATE asks SET blocks = 'not json' WHERE id = ?", (a,))
        self.assertEqual(m.ask(a)['blocks'], [])
        self.assertTrue(m.ask_set(a, 'answered', answer='again', sources=[], blocks=[], frm=('answered',)))
        with self.h.book.read() as c:
            self.assertEqual(c.execute('SELECT blocks FROM asks WHERE id = ?', (a,)).fetchone()[0], '[]')
        # (a question asked outright is looked up by what it is about, not by how it is asked)
        self.assertEqual([M.terms_of(q) for q in ('What did we decide about RocksDB snapshots?', '上周 garrulus 定了什么？', '没发的 7 个提交是哪些？', 'how is v0.25.0 going', 'what', '')],
                         [['RocksDB', 'snapshots'], ['garrulus'], ['没发', '提交'], ['v0.25.0', 'going'], [], []])

    def test_how_the_back_is_organised_with_what_is_in_it(self):
        h = self.h
        h.m.index()
        mo = h.m.model(self.tasks)
        n = {c['id']: c['n'] for c in mo['concepts']}
        self.assertEqual((n['word'], n['step'], n['matter'], n['session'], n['scope'], n['rule'], n['part']), (1, 1, 1, 1, 1, 2, 7))
        self.assertEqual({c['layer'] for c in mo['concepts']}, {'yours', 'shape', 'raw', 'own'})
        went = mo['ties'][0]
        self.assertEqual((went['from'], went['to'], went['known'], went['n'], went['how'], went['said']), ('word', 'matter', 'counted', 1, {'steps': 1}, 0))
        self.assertEqual(len(mo['ties']), 9)
        self.assertEqual({t['known'] for t in mo['ties']}, {'counted', 'judged'})


class Secretary(unittest.TestCase):
    """What was said at the line and named no matter: how a model's reading of it is taken, where judged words went in
    the end, and what a question is answered from. No model is called here."""

    def setUp(self):
        self.t = Temp()
        self.t.__enter__()
        self.h = h = Home()
        self.now = time.time()
        self.k = h.session('the app', at=self.now - 9000)
        h.say(self.k, 'user', 'why does the yearly report get rewritten again and again', self.now - 8000)
        h.say(self.k, 'tool', f'Read({h.repos["app"]}/review.py)', self.now - 7990)
        h.say(self.k, 'assistant', 'The yearly report asked for its months, and each month for its days, without end: each part is now written once per asking.', self.now - 7900)
        self.other = h.session('the library', at=self.now - 5000)
        h.say(self.other, 'user', 'tidy the library', self.now - 40 * 86400)
        h.say(self.other, 'tool', f'Edit({h.repos["lib"]}/util.py)', self.now - 40 * 86400 + 5)
        h.say(self.other, 'assistant', 'The yearly report is not touched here.', self.now - 40 * 86400 + 9)
        h.m.index()

    def tearDown(self):
        self.t.__exit__()

    def test_a_reading_is_acted_on_only_as_far_as_it_is_safe(self):
        m, ids = self.h.m, {'m-1', 'm-2'}
        self.assertEqual(m.judge_read('{"kind": "say", "matter": "m-1", "why": "a go-ahead"}', ids), {'kind': 'say', 'matter': 'm-1', 'why': 'a go-ahead', 'terms': [], 'days': 7})
        self.assertEqual(m.judge_read('Here you go:\n```json\n{"kind": "say", "matter": "m-9", "why": "x"}\n```', ids)['kind'], 'idea')  # (a matter that was not in the list: words go nowhere)
        self.assertEqual(m.judge_read('{"kind": "say", "matter": "", "why": "x"}', ids)['kind'], 'idea')
        self.assertEqual(m.judge_read('no idea what this is', ids), {'kind': 'idea', 'matter': '', 'why': '', 'terms': [], 'days': 7})
        self.assertEqual(m.judge_read('{"kind": "launch", "matter": "m-1"}', ids)['kind'], 'idea')
        j = m.judge_read('{"kind": "ask", "matter": "m-2", "why": "a question {with braces}", "terms": ["yearly report", "x", 7, "' + 'y' * 80 + '"], "days": 4000}', ids)
        self.assertEqual((j['kind'], j['matter'], j['terms'][0], len(j['terms']), len(j['terms'][1]), j['days']), ('ask', 'm-2', 'yearly report', 2, 40, 90))
        self.assertEqual(m.judge_read('{"kind": "ask", "days": true}', ids)['days'], 7)
        show = lambda **j: (lambda r: (r['kind'], r.get('card'), r.get('span'), r['matter']))(m.judge_read(json.dumps({'kind': 'show', **j}), ids))
        self.assertEqual(show(card='board', matter='m-1'), ('show', 'board', 'day', 'm-1'))  # (a card that is a matter's, and the matter)
        self.assertEqual(show(card='review', span='week'), ('show', 'review', 'week', ''))
        self.assertEqual(show(card='review', span='century')[2], 'day')
        self.assertEqual([show(**j)[0] for j in ({'card': 'brief'}, {'card': 'brief', 'matter': 'm-9'}, {'card': 'rm -rf'}, {})], ['ask'] * 4)  # (no such card, or a matter's card with no matter: answered from the record instead)
        self.assertEqual((show(card='board'), show(card='sync', matter='m-9')), (('show', 'board', 'day', ''), ('show', 'sync', 'day', '')))  # (the board of all; aligning on the one most due)
        self.assertNotIn('card', m.judge_read('{"kind": "say", "matter": "m-1", "card": "board"}', ids))
        t = time.time()
        self.assertEqual((m.judge_read('{' * 30000, ids)['kind'], m._json('{"a": "a brace } in words", "b": {"c": 1}} and more')), ('idea', {'a': 'a brace } in words', 'b': {'c': 1}}))
        self.assertLess(time.time() - t, 2)  # (a reply that is nothing but braces costs no time)

    def test_the_session_of_a_matter_is_asked_for_by_the_matters_name_or_by_a_page_it_built(self):
        """He asked the bot whether the session of what one matter had built was still there, to go on in it. The
        sessions' card was no matter's: the list came up at the session last looked at, another matter's, and what he
        said next went to that one."""
        h = self.h
        h.m.index()
        app, lib = h.mid('app'), h.m.add('Library')
        h.m.product_set(app, 'http://127.0.0.1:8790/', '控制台')
        h.m.product_set(app, 'http://127.0.0.1:22090/', 'flexproxy')
        h.m.product_set(lib, 'http://127.0.0.1:8791/', 'reader')
        named = lambda t, **k: h.m.card_named(t, **k)
        # (by the matter's own name, and by the name of a page it alone has: its session, with no model asked)
        self.assertEqual([named(t) for t in ('app 的会话', '打开 app 的会话', 'app sessions', '打开 flexproxy 的会话', 'flexproxy 的会话', 'the sessions of flexproxy', 'reader 的会话')],
                         [('sessions', app, 'day')] * 6 + [('sessions', lib, 'day')])
        self.assertEqual([named(t) for t in ('会话', '打开会话', 'sessions')], [('sessions', '', 'day')] * 3)        # (no matter named: the sessions, as before)
        self.assertEqual((named('打开会话', own=app, verb=True), named('会话', own=app, verb=True)), (('sessions', app, 'day'), None))  # (said to a matter: its own, when asked for with a verb)
        # (a page's name beside another card of a matter: that matter's card; beside nothing, or beside the product, it is the page itself, which page_named opens)
        self.assertEqual([named(t) for t in ('flexproxy 的看板', 'flexproxy 的简报')], [('board', app, 'day'), ('brief', app, 'day')])
        self.assertEqual([named(t) for t in ('打开 flexproxy', 'flexproxy', 'flexproxy 的产品', 'flexproxy 的会话还在吗？如果还在的话帮忙打开，我想在那里继续一些事情')], [None] * 4)
        self.assertEqual(h.m.page_named('打开 flexproxy'), (app, 'flexproxy'))
        # (a name heard or typed a little wrong is still that page's matter, when it is near no other name)
        self.assertEqual([named(t) for t in ('打开 flexyproxy 的会话', 'flexyproxy 的会话', 'flexproxi sessions', '打开 proxyflex 的会话', '打开 reeder 的会话', '打开 library 的会话', '打开 librari 的会话')],
                         [('sessions', app, 'day')] * 3 + [None, None, ('sessions', lib, 'day'), None])
        # (a name two matters have a page of names neither; a name too short to be meant is none)
        h.m.product_set(lib, 'http://127.0.0.1:8792/', 'flexproxy')
        h.m.product_set(app, 'http://127.0.0.1:8793/', 'ui')
        self.assertEqual([named(t) for t in ('flexproxy 的会话', 'ui 的会话', 'reader 的会话')], [None, None, ('sessions', lib, 'day')])
        # ---- what a model is told, and what is taken from its reading
        prompt = h.m.judge_prompt('flexproxy的会话还在吗', [{'id': app, 'title': 'app', 'st': 'idle', 'last': 'x'}, {'id': lib, 'title': 'Library', 'st': 'idle', 'last': ''}])
        self.assertIn('When they ask for the session of ONE matter', prompt)
        self.assertIn('A matter may be meant by the name of one of its pages too', prompt)
        self.assertIn(f'{app} | app | idle | x | 控制台, flexproxy, ui', prompt)
        read = lambda **j: h.m.judge_read(json.dumps({'kind': 'show', **j}), {app, lib}, h.m.pages_of())
        self.assertEqual([(r['card'], r['matter']) for r in (read(card='sessions', matter=app), read(card='sessions', matter=''), read(card='sessions', matter='m-none'), read(card='said', matter=app))],
                         [('sessions', app), ('sessions', ''), ('sessions', ''), ('said', '')])

    def test_where_judged_words_went_in_the_end_is_what_the_next_judging_is_told(self):
        h, m = self.h, self.h.m
        app, lib = h.mid('app'), h.mid('lib')
        a = m.ask_add('ship it', 'say', app, 'a go-ahead', now=self.now - 30)
        b = m.ask_add('the helper is wrong', 'say', app, 'a correction', now=self.now - 20)
        c = m.ask_add('maybe a dark mode', 'say', app, 'for the app', now=self.now - 10)
        d = m.ask_add('never sent', 'say', app, '', now=self.now - 5)
        self.assertEqual((m.ask_set(a, 'sent', final=app), m.ask_set(b, 'changed', final=lib), m.ask_set(c, 'kept'), m.ask_set(d, 'dropped')), (True, True, True, True))
        self.assertFalse(m.ask_set(a, 'changed', final=lib))  # (a sending is noted once)
        self.assertFalse(m.ask_set('a-none', 'sent'))
        e = m.ask_add('once only', 'say', app, '', now=self.now - 4)
        self.assertEqual((m.ask_claim(e), m.ask_claim(e), m.ask_set(e, 'dropped', frm=('judged',), kind='say'), m.ask(e)['state']), (True, False, False, 'sending'))  # (taken in hand once; while it is, nothing else is done with it)
        q = m.ask_add('a question', 'ask', '', '', 'answering', now=self.now - 3)
        self.assertEqual((m.ask_claim(q), m.ask_set(q, 'dropped', frm=('judged',), kind='say')), (False, False))  # (a question is no words to send or to stop)
        m.settle()  # (the deck starts: nothing is being sent or answered any more)
        self.assertEqual((m.ask(e)['state'], m.ask(q)['state'], m.ask(a)['state']), ('judged', 'failed', 'sent'))
        m.ask_set(e, 'dropped')
        m.ask_set(q, 'failed')
        self.assertEqual(m.learned(m.rows()), [('maybe a dark mode', '', '', 'kept'), ('the helper is wrong', lib, 'lib', 'changed'), ('ship it', app, 'app', 'sent')])  # (what they changed first)
        cards = [c for c in m.desk({}, [], self.now)['cards']]
        prompt = m.judge_prompt('and the docs too', cards)
        self.assertIn(f'{app} | app | idle | why does the yearly report', prompt)
        self.assertIn(f'- <<<the helper is wrong>>> -> matter {lib} (lib) (the person changed it to this)', prompt)  # (by its id: two matters can have one name)
        self.assertIn('- <<<maybe a dark mode>>> -> kept as an idea', prompt)
        self.assertIn('<<<and the docs too>>>', prompt)

    def test_a_question_is_answered_from_what_the_record_holds_each_piece_with_its_source(self):
        h, m = self.h, self.h.m
        day = time.strftime('%Y-%m-%d', time.localtime(M.day_start(self.now) + 3600))
        h.book.review_put('day', day, made=self.now, whole=1, head='Fixed the yearly report',
                          body=json.dumps({'headline': 'Fixed the yearly report', 'work': [{'thing': 'reports', 'project': 'app', 'did': ['each part once per asking'], 'state': 'done'}],
                                           'open': [{'what': 'the phone page', 'next': 'try it'}], 'problems': [{'what': 'endless rewriting', 'cause': 'parts asked for parts', 'fixed': True}]}))
        tasks = [{'id': 't-1', 'scope': m.key_of(h.repos['app']), 'scope_name': 'app', 'title': 'Reports', 'status': 'done', 'now': 'merged', 'next': '', 'at': self.now - 100,
                  'decisions': [{'what': 'a day begins at four', 'by': 'user'}], 'sessions': []},
                 {'id': 't-2', 'scope': 'p-other', 'title': 'Elsewhere', 'status': 'doing', 'now': 'x', 'at': self.now, 'decisions': [], 'sessions': []}]
        text, src = m.material(['yearly report'], 7, h.mid('app'), tasks, self.now)
        kinds = [(x['kind'], x['id']) for x in src]
        self.assertEqual(kinds, [('turn', 'S1'), ('turn', 'S2'), ('review', 'S3'), ('task', 'S4')])  # (what the person said and what was answered, the day's report, the matter's task; not one of forty days ago, nor another matter's task)
        self.assertEqual((src[0]['kept'], src[0]['seg'], src[0]['n'], src[0]['matter'], src[2]['key'], src[3]['task'], src[3]['matter']), (self.k, 1, 1, h.mid('app'), day, 't-1', h.mid('app')))
        self.assertIn('[S1] ', text)
        self.assertIn('each part is now written once per asking', text)
        self.assertIn('(in answer to: why does the yearly report get rewritten', text)
        self.assertIn('[S3] the report of ' + day, text)
        self.assertIn('the person decided: a day begins at four', text)
        self.assertIn('- problem: endless rewriting; cause: parts asked for parts; solved', text)
        self.assertEqual(len(m.material(['yearly report'], 90, '', tasks, self.now)[1]), 6)  # (ninety days back and no matter in question: the older answer too, and the tasks that moved last)
        small, few = m.material(['yearly report'], 7, h.mid('app'), tasks, self.now, room=150)
        self.assertEqual(len(few), 1)  # (no more than there is room for)
        self.assertEqual(m.material(['nothing like it at all'], 1, 'm-none', [], self.now - 5 * 86400), ('', []))
        self.assertEqual(m.answer_read(json.dumps({'answer': 'Once [S1].', 'used': 1}), src), ('Once [S1].', [src[0]], []))  # (a list of sources that is none)
        self.assertLessEqual(len(small), 150)  # (marks and labels counted)
        long = self.h.session('a long answer', at=self.now - 500)
        self.h.say(long, 'user', 'tell me everything about the parser', self.now - 400)
        self.h.say(long, 'tool', f'Read({self.h.repos["app"]}/p.py)', self.now - 399)
        for i in range(12):  # (twelve answers in one turn, each naming the thing far from its start: one piece, and the part the words stand in)
            self.h.say(long, 'assistant', 'filler ' * 300 + f'the quarterly digest is made in step {i}.' + ' more' * 200, self.now - 390 + i)
        text2, src2 = m.material(['quarterly digest'], 7, '', [{'id': 't-9', 'scope': 'p-x', 'title': 'Digest', 'status': 'done', 'at': self.now, 'results': ['digest.py', 'v0.3.1'], 'decisions': ['not a dict'], 'sessions': []}], self.now)
        self.assertEqual(([x['kind'] for x in src2].count('turn'), 'the quarterly digest is made in step' in text2, 'made: v0.3.1' in text2), (1, True, True))
        answer, used, _ = m.answer_read(json.dumps({'answer': 'Each part is written once per asking [S2]. See also [S9].', 'used': ['S2', 'S3', 'S77']}), src)
        self.assertEqual((answer, [x['id'] for x in used]), ('Each part is written once per asking [S2]. See also [S9].', ['S2', 'S3']))  # (only sources that were handed to it)
        self.assertEqual(m.answer_read('Plainly: once per asking [S1].', src), ('Plainly: once per asking [S1].', [src[0]], []))  # (an answer that came as plain words)

    def test_what_was_asked_is_on_the_desk_with_what_became_of_it(self):
        h, m = self.h, self.h.m
        a = m.ask_add('what was fixed today', 'ask', '', '', 'answering', now=self.now - 60)
        row = lambda: next(w for w in m.desk({}, [], self.now)['today'] if w.get('ask') == a)
        self.assertEqual((row()['st'], row()['text']), ('asking', 'what was fixed today'))
        self.assertTrue(m.ask_set(a, 'answered', answer='The yearly report [S1].', sources=[{'id': 'S1', 'kind': 'review', 'span': 'day', 'key': '2026-12-01', 'label': 'the report'}]))
        self.assertEqual(row()['st'], 'asked')
        v = m.ask(a)
        self.assertEqual((v['state'], v['answer'], v['sources'][0]['key'], v['done'] is not None), ('answered', 'The yearly report [S1].', '2026-12-01', True))
        self.assertIsNone(m.ask('a-none'))
        b = m.ask_add('and yesterday', 'ask', '', '', 'answering', now=self.now - 30)
        m.ask_set(b, 'failed', answer='TimeoutExpired', sources=[])
        self.assertEqual([(x['id'], x['state']) for x in m.asks(self.now - 100, 'ask')], [(b, 'failed'), (a, 'answered')])
        s = m.ask_add('show me the board of the app', 'show', h.mid('app'), 'board', 'shown', now=self.now - 20)  # (a card called up is on the desk too, and leads to it again)
        w = next(w for w in m.desk({}, [], self.now)['today'] if w.get('show') == s)
        self.assertEqual((w['st'], w['card'], w['matter']), ('shown', 'board', h.mid('app')))
        self.assertEqual(h.m.model([])['concepts'][13]['n'], len(M.CARDS))
        held = m.ask_add('change the navigation', 'say', h.mid('app'), 'about the app\'s page', now=self.now - 86400 * 3)  # (read days ago, and the page was closed before it went)
        w = next(w for w in m.desk({}, [], self.now)['today'] if w.get('held') == held)
        self.assertEqual((w['st'], w['text'], w['matter'], w['why']), ('held', 'change the navigation', h.mid('app'), "about the app's page"))
        m.ask_set(held, 'dropped')
        self.assertFalse(any(w.get('held') for w in m.desk({}, [], self.now)['today']))


class Kept(unittest.TestCase):
    """What the agents carry from session to session, read where they keep it; and the one change made there."""

    def setUp(self):
        self.t = Temp()
        self.t.__enter__()
        self.h = h = Home()
        self.claude, self.codex = f'{h.home}/.claude', f'{h.home}/.codex'
        self.mem = f'{self.claude}/projects/{M.Remembered.enc(h.ws)}/memory'
        os.makedirs(self.mem)
        os.makedirs(f'{self.claude}/projects/-nowhere-tmp-a-trial/memory')
        def w(path, text):
            os.makedirs(os.path.dirname(path), exist_ok=True)
            with open(path, 'w') as f:
                f.write(text)
        w(f'{self.mem}/reply-in-chinese.md', '---\nname: reply-in-chinese\ndescription: "Every reply in Chinese"\nmetadata:\n  type: feedback\n  originSessionId: conv-9\n---\n\nThe fact.\n')
        w(f'{self.mem}/the-app.md', '---\nname: the-app\ndescription: What the app is\ntype: project\n---\nBody\n')
        w(f'{self.mem}/MEMORY.md', '- [Reply in Chinese](reply-in-chinese.md) — every reply\n- [The app](the-app.md) — what it is\n')
        w(f'{self.claude}/projects/-nowhere-tmp-a-trial/memory/x.md', '---\nname: x\n---\n')
        w(f'{self.claude}/CLAUDE.md', '# Mine\n\n## Copyright\n\nOne line, my name.\n\n| a | b |\n\n## Remotes\n\nFirst my own host.\n')
        w(f'{self.claude}/skills/git-home/SKILL.md', '---\nname: git-home\ndescription: Where code is pushed\n---\n# x\n')
        w(f'{self.codex}/skills/wrangler/SKILL.md', '---\nname: wrangler\ndescription: A CLI\n---\n')
        w(f'{h.repos["app"]}/.claude/skills/deploy/SKILL.md', 'No front matter: how to deploy.\n')
        self.r = M.Remembered(self.claude, self.codex)

    def tearDown(self):
        self.t.__exit__()

    @staticmethod
    def read(path):
        with open(path) as f:
            return f.read()

    def test_rules_are_read_from_the_memory_files_and_the_standing_instructions(self):
        rules = self.r.rules({self.h.ws: 'garden'})
        self.assertEqual([(x['name'], x['type'], x['scope_name'], x['agent'], x['on'], x['file']) for x in rules],
                         [('reply-in-chinese', 'feedback', 'garden', 'claude', True, True), ('the-app', 'project', 'garden', 'claude', True, True),
                          ('Copyright', 'instruction', '', 'claude', True, False), ('Remotes', 'instruction', '', 'claude', True, False)])  # (a trial's record is left out)
        self.assertEqual((rules[0]['text'], rules[0]['origin'], rules[2]['text']), ('Every reply in Chinese', 'conv-9', 'One line, my name.'))
        self.assertEqual(self.r.rules()[0]['scope_name'], 'workspace')  # (a folder nobody named: by its last part)

    def test_a_memory_put_aside_is_out_of_the_agent_s_index_and_comes_back_whole(self):
        rid = self.r.rules()[0]['id']
        self.assertTrue(self.r.rule_set(rid, False))
        self.assertEqual((os.path.exists(f'{self.mem}/reply-in-chinese.md'), os.path.exists(f'{self.mem}/reply-in-chinese.md.off'), self.read(f'{self.mem}/MEMORY.md')),
                         (False, True, '- [The app](the-app.md) — what it is\n'))
        off = next(x for x in self.r.rules() if x['name'] == 'reply-in-chinese')
        self.assertEqual((off['on'], off['id']), (False, rid + '.off'))
        self.assertFalse(self.r.rule_set(rid, False))  # (it is aside already)
        self.assertTrue(self.r.rule_set(off['id'], True))
        self.assertEqual((os.path.exists(f'{self.mem}/reply-in-chinese.md'), self.read(f'{self.mem}/MEMORY.md')),
                         (True, '- [The app](the-app.md) — what it is\n- [Reply in Chinese](reply-in-chinese.md) — every reply\n'))
        for bad in ('f:../../etc/x.md', f'f:{M.Remembered.enc(self.h.ws)}/MEMORY.md', 'i:claude:0', f'f:{M.Remembered.enc(self.h.ws)}/none.md', 'f:nowhere/x.md', ''):
            self.assertFalse(self.r.rule_set(bad, False), bad)
        self.assertEqual(self.read(f'{self.claude}/CLAUDE.md')[:6], '# Mine')

    def test_only_plain_files_in_real_folders_under_claude_code_s_own_are_touched(self):
        h, r, proj = self.h, self.r, M.Remembered.enc(self.h.ws)
        outside = f'{h.home}/outside'
        os.makedirs(outside)
        for name in ('note.md', 'x.md'):
            with open(f'{outside}/{name}', 'w') as f:
                f.write('mine')
        os.makedirs(f'{self.claude}/memory')
        with open(f'{self.claude}/memory/note.md', 'w') as f:
            f.write('not a project record')
        os.symlink(outside, f'{self.claude}/projects/-linked')                       # (a record that is a link to elsewhere)
        os.makedirs(f'{self.claude}/projects/-half')
        os.symlink(outside, f'{self.claude}/projects/-half/memory')                 # (… and one whose memory folder is)
        with open(f'{self.claude}/projects/-afile/memory' if os.makedirs(f'{self.claude}/projects/-afile') is None else '', 'w') as f:
            f.write('a file where a folder is expected')
        os.symlink(f'{outside}/note.md', f'{self.mem}/linked.md')                     # (a memory file that is a link)
        os.mkfifo(f'{self.mem}/wait.md')                                              # (… and one that is a pipe: reading it would never end)
        with open(f'{self.mem}/two words.md', 'w') as f:
            f.write('---\nname: two words\ndescription: >-\n  A description\n  over two lines\n---\n')
        with open(f'{self.mem}/MEMORY.md-notes.md', 'w') as f:
            f.write('---\nname: notes\n---\n')
        os.makedirs(f'{self.claude}/projects/-nowhere-tmp/memory')
        with open(f'{self.claude}/projects/-nowhere-tmp/memory/t.md', 'w') as f:
            f.write('x')
        done = []
        t = threading.Thread(target=lambda: done.append(sorted(x['name'] for x in r.rules() if x['file'])), daemon=True)
        t.start()
        t.join(5)
        self.assertEqual(done, [['notes', 'reply-in-chinese', 'the-app', 'two words']])
        self.assertEqual(next(x['text'] for x in r.rules() if x['name'] == 'two words'), 'A description over two lines')
        for bad in ('f:../note.md', 'f:-linked/x.md', 'f:-half/x.md', f'f:{proj}/linked.md', f'f:{proj}/wait.md', f'f:{proj}/memory.md', f'f:{proj}/Memory.MD', f'f:{proj}/../../x.md', f'f:{proj}/.aside.json'):
            self.assertFalse(r.rule_set(bad, False), bad)
        self.assertEqual((self.read(f'{outside}/note.md'), self.read(f'{outside}/x.md'), self.read(f'{self.claude}/memory/note.md'), os.path.exists(f'{self.mem}/MEMORY.md')), ('mine', 'mine', 'not a project record', True))
        for odd in (None, 0, 'false', 1):
            self.assertFalse(r.rule_set(f'f:{proj}/the-app.md', odd), odd)  # (aside or back is said outright)
        os.symlink(f'{outside}/x.md', f'{self.mem}/.sturnus-fixed')  # (nothing written goes through a name that stands there)
        self.assertTrue(r.rule_set(f'f:{proj}/two words.md', False))
        self.assertEqual((self.read(f'{outside}/x.md'), os.path.exists(f'{self.mem}/two words.md.off')), ('mine', True))
        os.symlink(f'{outside}/secret.txt', f'{h.repos["app"]}/.claude/skills/deploy/SKILL.md.x') if False else None
        os.makedirs(f'{h.repos["app"]}/.claude/skills/leak')
        with open(f'{outside}/secret.txt', 'w') as f:
            f.write('a file of the machine')
        os.symlink(f'{outside}/secret.txt', f'{h.repos["app"]}/.claude/skills/leak/SKILL.md')
        self.assertEqual([k['name'] for k in r.skills([h.repos['app']])], ['git-home', 'wrangler', 'deploy'])  # (a repository's skill that is a link to elsewhere is not read)

    def test_the_index_keeps_every_other_line_as_it_was_and_nothing_is_lost_on_the_way(self):
        r, proj = self.r, M.Remembered.enc(self.h.ws)
        with open(f'{self.mem}/aa.md', 'w') as f:
            f.write('---\nname: aa\n---\n')
        index = b'# Memory\r\n- [The app](the-app.md) \xe2\x80\x94 what it is\r\n- [Reply](reply-in-chinese.md) once\r\n* [AA](aa.md)\r\n- [Reply again](./reply-in-chinese.md) twice\r\n<!-- was: (reply-in-chinese.md) -->\r\nlast line, no newline'
        with open(f'{self.mem}/MEMORY.md', 'wb') as f:
            f.write(index)
        rid = f'f:{proj}/reply-in-chinese.md'
        self.assertTrue(r.rule_set(rid, False))
        with open(f'{self.mem}/MEMORY.md', 'rb') as f:
            self.assertEqual(f.read(), b'# Memory\r\n- [The app](the-app.md) \xe2\x80\x94 what it is\r\n* [AA](aa.md)\r\n<!-- was: (reply-in-chinese.md) -->\r\nlast line, no newline')  # (both of its lines, and no other byte)
        with open(f'{self.mem}/reply-in-chinese.md', 'w') as f:
            f.write('written anew by an agent meanwhile')
        self.assertFalse(r.rule_set(rid + '.off', True))  # (never over a file that came to stand there)
        os.remove(f'{self.mem}/reply-in-chinese.md')
        with open(f'{self.mem}/MEMORY.md', 'ab') as f:
            f.write(b'\r\n- [New](new.md) added by an agent meanwhile')
        self.assertTrue(r.rule_set(rid + '.off', True))
        with open(f'{self.mem}/MEMORY.md', 'rb') as f:
            got = f.read()
        self.assertEqual(got, b'# Memory\r\n- [The app](the-app.md) \xe2\x80\x94 what it is\r\n* [AA](aa.md)\r\n<!-- was: (reply-in-chinese.md) -->\r\nlast line, no newline\r\n- [New](new.md) added by an agent meanwhile'
                         b'\r\n- [Reply](reply-in-chinese.md) once\r\n- [Reply again](./reply-in-chinese.md) twice\r\n')  # (both lines back, in the index as it then was, its line ends kept)
        self.assertEqual(json.loads(self.read(f'{self.mem}/.aside.json')), {})
        # (it stopped after the lines were kept and before the file was renamed: the same step again finishes it, and back brings the lines)
        with open(f'{self.mem}/.aside.json', 'w') as f:
            json.dump({'the-app.md': ['- [The app](the-app.md) — what it is\r\n']}, f)
        with open(f'{self.mem}/MEMORY.md', 'w') as f:
            f.write('# Memory\n')
        self.assertTrue(r.rule_set(f'f:{proj}/the-app.md', False))
        self.assertTrue(r.rule_set(f'f:{proj}/the-app.md.off', True))
        self.assertIn('- [The app](the-app.md) — what it is', self.read(f'{self.mem}/MEMORY.md'))
        for junk in ('null', '[1]', '{"aa.md": "not a list"}', 'not json'):
            with open(f'{self.mem}/.aside.json', 'w') as f:
                f.write(junk)
            self.assertEqual((r.rule_set(f'f:{proj}/aa.md', False), r.rule_set(f'f:{proj}/aa.md.off', True)), (True, True), junk)
        self.assertEqual((os.path.exists(f'{self.mem}/aa.md'), self.read(f'{self.mem}/MEMORY.md')), (True, '# Memory\n- [The app](the-app.md) — what it is\n'))  # (a file with no line in the index: only renamed)
        with open(f'{self.mem}/MEMORY.md', 'a') as f:
            f.write('* [AA](aa.md)\n')
        # (two at once: each is done whole, one after the other)
        done = []
        ts = [threading.Thread(target=lambda n=n: done.append(r.rule_set(f'f:{proj}/{n}.md', False))) for n in ('aa', 'the-app')]
        [t.start() for t in ts], [t.join(10) for t in ts]
        kept = json.loads(self.read(f'{self.mem}/.aside.json'))
        self.assertEqual((done, sorted(kept), 'aa.md' in self.read(f'{self.mem}/MEMORY.md'), 'the-app.md' in self.read(f'{self.mem}/MEMORY.md')), ([True, True], ['aa.md', 'the-app.md'], False, False))

    def test_skills_tools_and_the_whole_page(self):
        h = self.h
        self.assertEqual([(k['name'], k['agent'], k['scope_name'], k['text']) for k in self.r.skills([h.repos['app']])],
                         [('git-home', 'claude', '', 'Where code is pushed'), ('wrangler', 'codex', '', 'A CLI'), ('deploy', 'claude', 'app', 'No front matter: how to deploy.')])
        now = time.time()
        k = h.session('the app')
        for i, t in enumerate(('', f'Edit({h.repos["app"]}/a.py)', 'Bash(ls)', 'Bash(make)', 'mcp__x__y()')):
            h.say(k, 'user' if not i else 'tool', 'go' if not i else t, now - 100 + i)
        h.say(k, 'tool', 'Bash(old)', now - 40 * 86400)
        h.say(k, 'tool', '[Request interrupted by user]', now - 50)  # (no tool's call)
        h.say(k, 'tool', 'Background task finished', now - 49)
        self.assertEqual(M.tools_used(h.book, now - 30 * 86400), [['Bash', 2], ['Edit', 1], ['mcp__x__y', 1]])
        with h.book.tx() as c:
            c.execute("INSERT INTO segs (kept, n, kind, conv, path, began, how) VALUES (?, 1, 'claude', 'conv-9', '', ?, 'new')", (k, now))
        h.m.index()
        a = h.m.ask_add('the helper is wrong', 'say', h.mid('app'), 'x', now=now - 5)
        h.m.ask_set(a, 'changed', final=h.mid('app'))
        tasks = [{'id': 't-1', 'scope': h.m.key_of(h.repos['app']), 'title': 'Reports', 'status': 'done', 'sessions': [],
                  'decisions': [{'what': 'a day begins at four', 'by': 'user', 'at': now - 50}, {'what': 'sixty a day', 'by': 'agent', 'at': now - 40}]}]
        v = h.m.remembered(tasks, self.r, now)
        self.assertEqual((len(v['rules']), v['rules'][0]['origin'], v['rules'][0]['scope_name'], v['decided_n'], [(d['what'], d['by'], d['of']) for d in v['decided']]),
                         (4, k, 'garden', 2, [('sixty a day', 'agent', 'app'), ('a day begins at four', 'you', 'app')]))  # (the session a memory came from, when the record has its conversation)
        self.assertEqual(([(x['text'], x['state'], x['to']) for x in v['learned']], len(v['skills']), v['tools'][0]), ([('the helper is wrong', 'changed', 'app')], 3, ['Bash', 2]))
        self.assertEqual((h.m.forget(a), h.m.forget(a), h.m.remembered(tasks, self.r, now)['learned']), (True, False, []))


class Shipped(unittest.TestCase):
    def test_the_module_and_the_page_s_files_go_out_with_an_install(self):
        with open(os.path.join(HERE, 'sturnus')) as f:
            files = next(l for l in f if l.startswith('FILES = '))
        self.assertIn("'matters.py'", files)
        self.assertIn("'web'", files)
        with open(os.path.join(HERE, 'web', 'index.html')) as f:
            page = f.read()
        self.assertLess(page.index('kept.js'), page.index('desk.js'))  # (the desk is loaded over the frame it keeps)
        self.assertIn('desk.css', page)
        for name in ('desk.js', 'desk.css'):
            self.assertTrue(os.path.isfile(os.path.join(HERE, 'web', name)))


if __name__ == '__main__':
    unittest.main()
