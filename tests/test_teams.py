"""A team on a matter (teams.py): a goal split into pieces, each done in a worktree of its own by a session, merged into
the team's branch only when the check passes on the merged tree, accepted, and brought into the branch the job began
from at the person's word.

    python3 -m unittest tests.test_teams

No agent is started: the sessions here are stand-ins, and the test does what an agent would (writes the plan, commits
in the worktree it was given) before saying its turn has ended. The repositories are small real ones in a temporary
folder."""
import importlib.machinery
import importlib.util
import json
import os
import shutil
import subprocess
import tempfile
import time
import unittest
import os as _os, sys as _sys
_sys.path.insert(0, _os.path.dirname(_os.path.abspath(__file__)))
import standin  # noqa: E402,F401  (no test starts the real Zellij: see standin.py)

HERE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


def load(name):
    loader = importlib.machinery.SourceFileLoader(name.split('.')[0], os.path.join(HERE, name))
    module = importlib.util.module_from_spec(importlib.util.spec_from_loader(loader.name, loader))
    loader.exec_module(module)
    return module


K, T = load('kept.py'), load('teams.py')
T.SETTLE = 0  # (a test does not wait to see that a stop is not taken back)


def read(path):
    with open(path) as f:
        return f.read()


def git(cwd, *a):
    return subprocess.run(['git', '-C', cwd, '-c', 'user.name=T', '-c', 'user.email=t@example.invalid', *a], check=True, capture_output=True, text=True).stdout.strip()


class Stand:
    """Sessions that are stand-ins: each start is kept (where, what it was told), and its turn ends when the test says."""

    def __init__(self):
        self.made, self.told, self.state, self.stopped, self.refuse, self.during = [], [], {}, [], False, None

    def start(self, kind, cwd, prompt, title):
        if self.during:
            self.during()
        if self.refuse:
            return None
        sid = f's{len(self.made) + 1}'
        self.made.append({'id': sid, 'kind': kind, 'cwd': cwd, 'prompt': prompt, 'title': title})
        self.state[sid] = ('working', 0)
        return sid

    def say(self, sid, text):
        self.told.append((sid, text))
        self.state[sid] = ('working', 0)
        return True

    def standing(self, sid):
        return self.state.get(sid, ('gone', 0))

    def stop(self, sid):
        self.stopped.append(sid)
        self.state[sid] = ('stopped', self.state[sid][1])

    def end(self, sid):
        self.state[sid] = ('idle', time.time())  # (it said its turn was over, now)

    def lose(self, sid):
        self.state[sid] = ('stopped', 0)  # (gone, and it never said its turn was over)

    def of(self, what):
        """The session started last whose title has this in it (a piece's id and title, or the step's name)."""
        return next(s for s in reversed(self.made) if what in s['title'])


class Base(unittest.TestCase):
    CHECK = 'test ! -e broken && test -e base.txt'

    def setUp(self):
        self.dir = os.path.realpath(tempfile.mkdtemp(prefix='sturnus-teams-'))
        self.repo = f'{self.dir}/app'
        os.makedirs(self.repo)
        git(self.repo, 'init', '-q', '-b', 'main')
        with open(f'{self.repo}/base.txt', 'w') as f:
            f.write('base\n')
        git(self.repo, 'add', '-A')
        git(self.repo, 'commit', '-q', '-m', 'base')
        self.book = K.Book(f'{self.dir}/sessions.db')
        self.s = Stand()
        self.t = self.teams()

    def teams(self, **kw):
        return T.Teams(self.book, self.s.start, self.s.say, self.s.standing, self.s.stop, home=f'{self.dir}/jobs', own=f'{self.dir}/own', **kw)

    def tearDown(self):
        shutil.rmtree(self.dir, ignore_errors=True)

    def new(self, goal='add two things', n=2, **kw):
        jid, why = self.t.new(self.repo, goal, n, 'claude', kw.pop('check', self.CHECK), **kw)
        self.assertEqual(why, '', why)
        return jid

    def write(self, jid, name, v):
        with open(f'{self.t.dir(jid)}/{name}', 'w') as f:
            json.dump(v, f)

    def plan(self, jid, pieces):
        self.write(jid, 'PLAN.json', {'pieces': pieces})
        self.s.end(self.t.job(jid)['lead'])
        self.t.tick(wait=True)

    def accept(self, jid, v=None):
        if v is not None:
            self.write(jid, 'ACCEPT.json', v)
        self.s.end(self.s.of('验收')['id'])
        self.t.tick(wait=True)

    def work(self, sid, files, message='done', end=True):
        """What an agent does in the worktree it was given: writes files, commits, says its turn is over."""
        cwd = next(s['cwd'] for s in self.s.made if s['id'] == sid)
        for name, text in files.items():
            with open(f'{cwd}/{name}', 'w') as f:
                f.write(text)
        git(cwd, 'add', '-A')
        git(cwd, 'commit', '-q', '-m', message)
        if end:
            self.s.end(sid)

    def states(self, jid):
        j = self.t.job(jid)
        return j['state'], {p['id']: p['state'] for p in j['pieces']}

    def wt(self, jid, name=''):
        return f"{self.repo}/.claude/worktrees/{self.t.job(jid)['branch']}{name}"

    def one(self, jid, files=None, title='one'):
        """A plan of one piece, taken, and its session's work handed in."""
        self.plan(jid, [{'id': 'p1', 'title': title, 'brief': 'b'}])
        self.work(self.s.of('p1')['id'], files or {'one.txt': '1\n'})
        self.t.tick(wait=True)

    def done(self, jid, files=None):
        self.one(jid, files)
        self.accept(jid, {'ok': True, 'notes': [], 'pieces': []})
        self.assertEqual(self.t.job(jid)['state'], 'done')


class Way(Base):
    def test_a_goal_is_planned_worked_in_pieces_checked_merged_and_accepted(self):
        jid = self.new()
        j, lead = self.t.job(jid), self.s.made[0]
        self.assertEqual((j['state'], j['n'], j['onto'], lead['kind'], lead['cwd'], j['branch'].startswith('team-')), ('planning', 2, 'main', 'claude', self.wt(jid, '-plan'), True))
        self.assertTrue(all(x in lead['prompt'] for x in ('add two things', self.t.dir(jid), self.CHECK, j['branch'])) and '{{' not in lead['prompt'])  # (every blank of the skill is filled)
        self.t.tick(wait=True)
        self.assertEqual(self.states(jid), ('planning', {}))  # (the planner has not said its turn is over: nothing moves)
        self.plan(jid, [{'id': 'p1', 'title': 'the first', 'brief': 'write one.txt', 'deps': []}, {'id': 'p2', 'title': 'the second', 'brief': 'write two.txt', 'deps': ['p1']},
                        {'id': 'p3', 'title': 'the third', 'brief': 'write three.txt'}])
        self.assertEqual(self.states(jid), ('working', {'p1': 'doing', 'p2': 'todo', 'p3': 'doing'}))  # (two hands; the second piece waits for the first)
        self.assertEqual((self.s.stopped, os.path.exists(self.wt(jid, '-plan'))), (['s1'], False))  # (the planner's step is over: it is ended, and its worktree with it)
        one, three = self.s.of('p1'), self.s.of('p3')
        self.assertEqual((one['cwd'], git(one['cwd'], 'rev-parse', '--abbrev-ref', 'HEAD'), 'write one.txt' in one['prompt'], '{{' in one['prompt']), (self.wt(jid, '-p1'), f"{j['branch']}-p1", True, False))
        self.work(one['id'], {'one.txt': '1\n'})
        self.t.tick(wait=True)
        self.assertEqual(self.states(jid), ('working', {'p1': 'merged', 'p2': 'doing', 'p3': 'doing'}))  # (merged; the piece that needed it starts, from a branch that holds it)
        two = self.s.of('p2')
        self.assertTrue(os.path.exists(f"{two['cwd']}/one.txt") and not os.path.exists(one['cwd']))  # (a merged piece's worktree is done with)
        self.work(three['id'], {'three.txt': '3\n'})
        self.work(two['id'], {'two.txt': '2\n'})
        self.t.tick(wait=True)
        self.assertEqual(self.states(jid)[0], 'accepting')
        trunk, j = self.wt(jid), self.t.job(jid)
        self.assertEqual((sorted(f for f in os.listdir(trunk) if f.endswith('.txt')), git(trunk, 'rev-parse', 'HEAD')), (['base.txt', 'one.txt', 'three.txt', 'two.txt'], j['tip']))
        self.assertIn(f'Merged by Sturnus for the team {jid}', git(trunk, 'log', '-1', '--format=%B'))
        acc = self.s.of('验收')
        self.assertTrue('p1: the first' in acc['prompt'] and 'ACCEPT.json' in acc['prompt'] and acc['cwd'] == self.wt(jid, '-accept0') and os.path.exists(f"{acc['cwd']}/two.txt"))
        self.accept(jid, {'ok': True, 'notes': ['all three files are there'], 'pieces': []})
        j = self.t.job(jid)
        self.assertEqual((j['state'], j['note']), ('done', 'accepted: all three files are there'))
        self.assertEqual(git(self.repo, 'log', '--format=%s', 'main'), 'base')  # (nothing is written to the main branch by the job)
        # (brought into the branch it began from at the person's word; then tidied away)
        self.assertEqual(self.t.merge(jid), (True, ''))
        self.assertEqual((os.path.exists(f'{self.repo}/two.txt'), git(self.repo, 'rev-parse', 'main'), self.t.merge(jid)), (True, j['tip'], (False, 'state')))
        self.assertTrue(self.t.clear(jid))
        self.assertEqual((os.path.exists(trunk), git(self.repo, 'branch', '--list', 'team-*'), git(self.repo, 'worktree', 'list').count('\n')), (False, '', 0))
        self.assertEqual([x['what'] for x in reversed(self.t.job(jid)['log'])][:4], ['made', 'plan', 'planned', 'started'])

    def test_what_does_not_pass_goes_back_to_its_session_and_never_onto_the_team_s_branch(self):
        jid = self.new(n=1)
        self.plan(jid, [{'id': 'p1', 'title': 'one', 'brief': 'b'}])
        j, p = self.t.job(jid), self.s.of('p1')
        self.s.end(p['id'])  # (its turn is over and nothing was committed)
        self.t.tick(wait=True)
        self.assertEqual((self.states(jid)[1], 'nothing was committed' in self.s.told[-1][1], self.t.job(jid)['pieces'][0]['tries']), ({'p1': 'doing'}, True, 1))
        with open(f"{p['cwd']}/left.txt", 'w') as f:
            f.write('written, staged, not committed')
        git(p['cwd'], 'add', '-A')
        git(p['cwd'], 'commit', '-q', '--allow-empty', '-m', 'a commit, with what is staged left out', '--only')
        self.s.end(p['id'])  # (something of the piece is not committed: not taken as it stands)
        self.t.tick(wait=True)
        self.assertEqual(('not committed' in self.s.told[-1][1], self.t.job(jid)['pieces'][0]['tries']), (True, 2))
        self.work(p['id'], {'broken': 'x'})  # (committed, and the check fails on the merged tree: out of tries, the piece has failed and with it the job)
        self.t.tick(wait=True)
        trunk, j = self.wt(jid), self.t.job(jid)
        self.assertEqual((j['state'], j['pieces'][0]['state'], 'p1' in j['note'], os.path.exists(f'{trunk}/broken'), git(trunk, 'status', '--porcelain'), git(trunk, 'log', '--format=%s'), j['tip'] == j['base']),
                         ('failed', 'failed', True, False, '', 'base', True))
        self.assertIn(p['id'], self.s.stopped)  # (a job that is over leaves no session of its open)

    def test_a_piece_that_does_not_merge_is_told_so_and_merges_once_it_brought_the_branch_in(self):
        jid = self.new(n=2)
        self.plan(jid, [{'id': 'p1', 'title': 'one', 'brief': 'b'}, {'id': 'p2', 'title': 'two', 'brief': 'b'}])
        a, b, j = self.s.of('p1'), self.s.of('p2'), self.t.job(jid)
        self.work(a['id'], {'base.txt': 'as the first has it\n'})
        self.work(b['id'], {'base.txt': 'as the second has it\n'})
        self.t.tick(wait=True)
        self.assertEqual((self.states(jid)[1], 'does not merge' in self.s.told[-1][1], self.s.told[-1][0]), ({'p1': 'merged', 'p2': 'doing'}, True, b['id']))
        git(b['cwd'], 'merge', '-q', '-X', 'ours', j['branch'])  # (what its session is told to do: bring the team's branch in, resolve)
        self.s.end(b['id'])
        self.t.tick(wait=True)
        self.assertEqual(self.states(jid), ('accepting', {'p1': 'merged', 'p2': 'merged'}))

    def plan_why(self, pieces):
        os.makedirs(f'{self.dir}/jobs/x', exist_ok=True)
        with open(f'{self.dir}/jobs/x/PLAN.json', 'w') as f:
            json.dump({'pieces': pieces}, f)
        return self.t._plan({'id': 'x'}, {'max_pieces': 12})[1]

    def test_a_plan_that_cannot_be_taken_is_asked_for_once_more_and_then_the_job_has_failed(self):
        ring = [{'id': 'p1', 'title': 'a', 'brief': 'b', 'deps': ['p2']}, {'id': 'p2', 'title': 'b', 'brief': 'b', 'deps': ['p1']}]
        for bad, why in ((ring, 'ring'), ([{'id': 'one', 'title': 'a', 'brief': 'b'}], 'an id like p1'), ([{'id': 'p1', 'title': 'a', 'brief': 'b', 'deps': ['p9']}], 'not in the plan'),
                         ([{'id': 'p1', 'title': 'a', 'brief': 'b'}] * 2, 'ids must differ'), ([], 'at least one piece'), ([{'id': 'p1', 'title': '\x00\x07', 'brief': 'b'}], 'an id like p1')):
            self.assertIn(why, self.plan_why(bad))
        jid = self.new()
        self.plan(jid, ring)
        self.assertEqual((self.states(jid)[0], 'ring' in self.s.told[-1][1]), ('planning', True))
        self.plan(jid, [{'id': 'p1', 'title': 'a\x00 title\x1bwith what a terminal would act on', 'brief': 'b'}])  # (written again, well: taken, as plain text)
        self.assertEqual((self.states(jid), self.t.job(jid)['pieces'][0]['title']), (('working', {'p1': 'doing'}), 'a title with what a terminal would act on'))
        self.t.stop(jid)
        other = self.new(goal='another')
        self.plan(other, ring)
        self.plan(other, ring)
        self.assertEqual((self.t.job(other)['state'], 'no plan' in self.t.job(other)['note']), ('failed', True))

    def test_what_the_acceptance_finds_missing_is_one_more_round_and_no_more(self):
        jid = self.new(n=1)
        self.plan(jid, [{'id': 'p2', 'title': 'one', 'brief': 'b'}])  # (a plan may number its pieces as it likes)
        self.work(self.s.of('p2')['id'], {'one.txt': '1'})
        self.t.tick(wait=True)
        self.accept(jid, {'ok': False, 'notes': ['the second file is missing'], 'pieces': [{'title': 'the missing file', 'brief': 'write two.txt'}]})
        self.assertEqual((self.states(jid), self.t.job(jid)['round']), (('working', {'p2': 'merged', 'p3': 'doing'}), 1))  # (numbered on from the highest there is, at work at once)
        self.work(self.s.of('p3')['id'], {'two.txt': '2'})
        self.t.tick(wait=True)
        self.assertEqual((self.states(jid)[0], self.s.of('验收')['cwd']), ('accepting', self.wt(jid, '-accept1')))
        self.accept(jid)  # (it says it is done and wrote nothing: what the round before left is not read as this round's)
        self.assertEqual((self.states(jid)[0], 'ACCEPT.json is not there' in self.s.told[-1][1]), ('accepting', True))
        self.accept(jid, {'ok': False, 'notes': ['still not all'], 'pieces': [{'title': 'more', 'brief': 'more'}]})
        j = self.t.job(jid)
        self.assertEqual((j['state'], j['note'], len(j['pieces'])), ('done', 'not all of the goal is met: still not all', 2))  # (one round of fixes: what is merged stands, and it is said plainly)

    def test_what_a_job_may_be_made_for_and_what_the_person_can_do_with_it(self):
        new = lambda **kw: self.t.new(**{'repo': self.repo, 'goal': 'g', 'n': 2, 'kind': 'claude', 'check': 'true', **kw})[1]
        self.assertEqual([new(goal=' '), new(check=''), new(n=0), new(n=9), new(n=True), new(n='2'), new(workflow='../x'), new(workflow='none'), new(repo=self.dir), new(check='true ' * 300 + '&& false'), new(goal='g' * 8001)],
                         ['goal', 'check', 'n', 'n', 'n', 'n', 'workflow', 'workflow', 'repo', 'check_long', 'goal_long'])  # (a command too long is refused, not cut short: its end may be what makes it fail)
        git(self.repo, 'checkout', '-q', '--detach')
        self.assertEqual(new(), 'detached')  # (on no branch: there is none to bring the work into)
        git(self.repo, 'checkout', '-q', 'main')
        self.assertEqual((self.s.made, git(self.repo, 'branch', '--list', 'team-*')), ([], ''))  # (nothing was started or made for what could not be a job)
        jid = self.new()
        self.assertEqual(new(), 'busy')  # (one team at a time on a repository)
        self.assertEqual((self.t.merge(jid), self.t.clear(jid)), ((False, 'state'), False))  # (not while it is under way)
        self.plan(jid, [{'id': 'p1', 'title': 'one', 'brief': 'b'}, {'id': 'p2', 'title': 'two', 'brief': 'b'}])
        self.assertTrue(self.t.stop(jid))
        self.assertEqual((self.t.job(jid)['state'], sorted(self.s.stopped), self.t.stop(jid)), ('stopped', ['s1', 's2', 's3'], False))  # (every session of it is ended: the planner when its plan was taken, the two at work now)
        self.t.tick(wait=True)
        self.assertEqual((self.t.job(jid)['state'], self.t.merge(jid)), ('stopped', (False, 'state')))
        self.assertEqual(new(), '')  # (the repository is free again)
        self.assertEqual(sorted(self.t.workflows()), ['build'])
        self.assertEqual([j['id'] for j in self.t.jobs(repo=self.repo)][1], jid)

    def test_a_workflow_and_its_skills_are_files_and_the_person_s_own_come_first(self):
        os.makedirs(f'{self.dir}/own/skills')
        with open(f'{self.dir}/own/skills/plan.md', 'w') as f:
            f.write('My own way to plan {{goal}} with {{unknown}}')
        self.new(goal='the goal')
        self.assertEqual(self.s.made[0]['prompt'], 'My own way to plan the goal with {{unknown}}')
        self.assertIsNone(self.t._file('skills', '../../etc/passwd'))

    def test_a_session_that_cannot_be_started_fails_the_job_rather_than_leaving_it_waiting(self):
        self.s.refuse = True
        jid, why = self.t.new(self.repo, 'g', 1, 'claude', 'true')
        self.assertEqual((why, self.t.job(jid)['state']), ('', 'failed'))
        self.assertEqual(self.t.new(self.repo, 'g', 1, 'claude', 'true')[1], '')  # (and the repository is not held by it)
        self.s.refuse = False
        jid = self.new(n=1)
        self.plan(jid, [{'id': 'p1', 'title': 'one', 'brief': 'b'}])
        self.assertEqual(self.states(jid), ('working', {'p1': 'doing'}))


class Sessions(Base):
    """When a session's turn is over, and what becomes of a piece whose session is gone."""

    def test_a_step_whose_session_is_not_yet_known_is_starting_not_failed(self):
        seen = []
        self.s.during = lambda: (self.t.tick(wait=True), seen.append(self.t.jobs()[0]['state']))  # (the deck looks at the jobs while the session is still being started)
        jid = self.new()
        self.s.during = None
        self.assertEqual((seen, self.t.job(jid)['state'], self.t.job(jid)['lead']), (['planning'], 'planning', 's1'))
        with self.book.tx() as c:  # (and one that never came up has failed, after a while)
            c.execute("UPDATE jobs SET lead = '', lead_at = ? WHERE id = ?", (time.time() - T.START_SECONDS - 5, jid))
        self.t.tick(wait=True)
        self.assertEqual((self.t.job(jid)['state'], 'never came up' in self.t.job(jid)['note']), ('failed', True))

    def test_a_turn_is_over_when_the_session_said_so_and_stayed_at_rest(self):
        jid = self.new(n=1)
        self.write(jid, 'PLAN.json', {'pieces': [{'id': 'p1', 'title': 'one', 'brief': 'b'}]})
        lead = self.t.job(jid)['lead']
        self.s.state[lead] = ('idle', 0)  # (seen at rest, and it never said its turn was over: the plan may be half written)
        self.t.tick(wait=True)
        self.assertEqual(self.states(jid)[0], 'planning')
        T.SETTLE = 8
        try:
            self.s.end(lead)  # (it said so this moment: a stop that is taken back comes within moments, so not yet)
            self.t.tick(wait=True)
            self.assertEqual(self.states(jid)[0], 'planning')
            self.t.tick(now=time.time() + 9, wait=True)
            self.assertEqual(self.states(jid), ('working', {'p1': 'doing'}))
        finally:
            T.SETTLE = 0

    def test_a_session_gone_without_saying_it_was_done_leaves_its_piece_to_be_taken_up_again(self):
        jid = self.new(n=1)
        self.plan(jid, [{'id': 'p1', 'title': 'one', 'brief': 'b'}])
        first = self.s.of('p1')
        self.work(first['id'], {'half.txt': 'a first half'}, end=False)
        self.t.tick(wait=True)  # (seen at work)
        self.s.lose(first['id'])  # (its terminal was closed mid-work: what it committed is not taken for the piece)
        self.t.tick(wait=True)
        again = self.s.of('p1')
        j = self.t.job(jid)
        self.assertEqual((self.states(jid)[1], again['id'] != first['id'], again['cwd'], os.path.exists(f"{again['cwd']}/half.txt"), 'An earlier session worked on this piece' in again['prompt'], j['pieces'][0]['tries'], j['tip'] == j['base']),
                         ({'p1': 'doing'}, True, first['cwd'], True, True, 1, True))
        self.work(again['id'], {'whole.txt': 'the rest'})
        self.t.tick(wait=True)
        self.assertEqual(self.states(jid), ('accepting', {'p1': 'merged'}))
        self.t.tick(wait=True)
        self.s.lose(self.s.of('验收')['id'])  # (the one that accepts gone without a finding: what is merged and checked stands)
        self.t.tick(wait=True)
        self.assertEqual((self.t.job(jid)['state'], 'gave no finding' in self.t.job(jid)['note']), ('done', True))


class Own(Base):
    """What a job touches is its own, and what reaches the person's branch is what was checked."""

    def test_a_folder_that_stands_where_a_worktree_of_the_job_would_is_never_taken_over(self):
        jid = self.new(n=1)
        for name in ('', '-p1'):  # (a plain folder inside the person's checkout: git, asked there, would answer for the checkout itself)
            os.makedirs(self.wt(jid, name))
            with open(f'{self.wt(jid, name)}/keep.txt', 'w') as f:
                f.write('the person\'s')
        with open(f'{self.repo}/base.txt', 'a') as f:
            f.write('being edited by the person\n')
        self.plan(jid, [{'id': 'p1', 'title': 'one', 'brief': 'b'}])
        j = self.t.job(jid)
        self.assertEqual((j['state'], 'in the way' in j['note'], [s['title'] for s in self.s.made if 'p1' in s['title']]), ('failed', True, []))  # (no session was started in a folder that is not the job's)
        self.t.clear(jid)
        self.assertEqual((os.path.exists(f'{self.wt(jid)}/keep.txt'), os.path.exists(f"{self.wt(jid, '-p1')}/keep.txt"), git(self.repo, 'log', '--format=%s', 'main'), 'being edited' in read(f'{self.repo}/base.txt')),
                         (True, True, 'base', True))
        # (the team's own worktree path taken by a folder just before a piece is brought in: nothing is merged, reset or cleaned there)
        git(self.repo, 'checkout', '-q', '--', 'base.txt')
        jid = self.new(n=1)
        self.plan(jid, [{'id': 'p1', 'title': 'one', 'brief': 'b'}])
        os.makedirs(self.wt(jid))
        with open(f'{self.wt(jid)}/keep.txt', 'w') as f:
            f.write('kept')
        with open(f'{self.repo}/untracked.txt', 'w') as f:
            f.write('the person\'s, not tracked')
        self.work(self.s.of('p1')['id'], {'one.txt': '1'})
        self.t.tick(wait=True)
        j = self.t.job(jid)
        self.assertEqual((j['state'], 'in the way' in j['note'], git(self.repo, 'log', '--format=%s', 'main'), os.path.exists(f'{self.repo}/untracked.txt'), os.path.exists(f'{self.wt(jid)}/keep.txt'), os.path.exists(f'{self.repo}/one.txt')),
                         ('failed', True, 'base', True, True, False))

    def test_a_worktree_of_the_person_s_at_a_path_of_the_job_is_not_removed(self):
        jid = self.new(n=1)
        other = self.wt(jid, '-p1')
        git(self.repo, 'worktree', 'add', '-q', '-b', 'mine', other)  # (a worktree of another branch, registered, where the piece's would be)
        with open(f'{other}/wip.txt', 'w') as f:
            f.write('uncommitted work')
        self.plan(jid, [{'id': 'p1', 'title': 'one', 'brief': 'b'}])
        self.assertEqual(self.t.job(jid)['state'], 'failed')
        self.assertTrue(self.t.clear(jid))
        self.assertEqual((os.path.exists(f'{other}/wip.txt'), git(other, 'rev-parse', '--abbrev-ref', 'HEAD')), (True, 'mine'))

    def test_what_is_committed_is_the_tree_the_check_passed_on(self):
        for check, files in (("printf 'put right by the check' > piece.txt", {'piece.txt': 'as the piece has it'}),  # (passes only after changing what it checks)
                             ('test ! -e made.txt && echo made > made.txt && git add made.txt', {'piece.txt': 'x'})):  # (adds to what is staged after looking)
            self.t = self.teams()
            jid = self.new(n=1, check=check)
            self.plan(jid, [{'id': 'p1', 'title': 'one', 'brief': 'b'}])
            self.work(self.s.of('p1')['id'], files)
            self.t.tick(wait=True)
            j, trunk = self.t.job(jid), self.wt(jid)
            self.assertEqual((self.states(jid)[1], 'changed the files it checks' in self.s.told[-1][1], j['tip'] == j['base'], git(trunk, 'status', '--porcelain'), os.path.exists(f'{trunk}/piece.txt')), ({'p1': 'doing'}, True, True, '', False), check)
            self.t.stop(jid)
        # (a check that leaves files of its own behind, and the tree as it was: what is committed is the tree it saw, and no more)
        jid = self.new(n=1, check='echo log > check.log && test -e piece.txt')
        self.one(jid, {'piece.txt': 'x'})
        j = self.t.job(jid)
        self.assertEqual((self.states(jid)[1], git(self.repo, 'ls-tree', '-r', '--name-only', j['tip']).split('\n'), git(self.wt(jid), 'status', '--porcelain')), ({'p1': 'merged'}, ['base.txt', 'piece.txt'], ''))

    def test_only_what_this_module_put_on_the_team_s_branch_is_brought_in(self):
        jid = self.new(n=1)
        self.one(jid)
        acc, j = self.s.of('验收'), self.t.job(jid)
        self.work(acc['id'], {'broken': 'committed by the one that accepts'}, end=False)  # (in its own worktree: it is nobody's branch)
        self.accept(jid, {'ok': True, 'notes': [], 'pieces': []})
        git(self.wt(jid), 'commit', '-q', '--allow-empty', '-m', 'put on the team branch by something else, after it was done')
        self.assertEqual((self.t.job(jid)['state'], self.t.merge(jid)), ('done', (True, '')))
        self.assertEqual((git(self.repo, 'rev-parse', 'main'), os.path.exists(f'{self.repo}/broken'), git(self.repo, 'log', '--format=%s', '-1', 'main').startswith('p1: one')), (j['tip'], False, True))
        # (moved by something else while pieces are still to come: nothing more is brought in)
        jid = self.new(n=1)
        self.plan(jid, [{'id': 'p1', 'title': 'one', 'brief': 'b'}])
        j = self.t.job(jid)
        git(self.repo, 'update-ref', f"refs/heads/{j['branch']}", git(self.repo, 'commit-tree', git(self.repo, 'rev-parse', 'HEAD^{tree}'), '-p', j['tip'], '-m', 'not the team\'s'))
        self.work(self.s.of('p1')['id'], {'more.txt': 'm'})
        self.t.tick(wait=True)
        self.assertEqual((self.t.job(jid)['state'], 'moved by something other' in self.t.job(jid)['note']), ('failed', True))

    def test_the_branch_the_job_began_from_is_only_ever_moved_forward_and_only_that_one(self):
        jid = self.new(n=1)
        with open(f'{self.repo}/.git/info/exclude', 'a') as f:
            f.write('local.txt\n')
        with open(f'{self.repo}/local.txt', 'w') as f:
            f.write('the person\'s own, ignored by git')
        self.plan(jid, [{'id': 'p1', 'title': 'one', 'brief': 'b'}])
        p = self.s.of('p1')
        with open(f"{p['cwd']}/local.txt", 'w') as f:
            f.write('a tracked file of the same name')
        git(p['cwd'], 'add', '-f', 'local.txt')  # (the piece tracks a file of that name)
        self.work(p['id'], {'one.txt': '1'})
        self.t.tick(wait=True)
        self.accept(jid, {'ok': True, 'notes': [], 'pieces': []})
        self.assertEqual(self.t.job(jid)['state'], 'done')
        self.assertEqual((self.t.merge(jid)[0], read(f'{self.repo}/local.txt'), git(self.repo, 'log', '--format=%s', 'main')), (False, 'the person\'s own, ignored by git', 'base'))  # (never over a file of theirs)
        os.remove(f'{self.repo}/local.txt')
        git(self.repo, 'checkout', '-q', '-b', 'experiment')
        self.assertEqual((self.t.merge(jid), git(self.repo, 'log', '--format=%s', 'experiment')), ((False, 'branch'), 'base'))  # (another branch is checked out: it is not that one's work)
        git(self.repo, 'checkout', '-q', 'main')
        with open(f'{self.repo}/base.txt', 'a') as f:
            f.write('being edited\n')
        self.assertEqual(self.t.merge(jid), (False, 'dirty'))  # (something uncommitted in the main checkout)
        git(self.repo, 'commit', '-q', '-am', 'main moved on')
        self.assertEqual((self.t.merge(jid), git(self.repo, 'log', '--format=%s', '-1', 'main')), ((False, 'moved'), 'main moved on'))  # (main has what the team's has not: no merge is made for the person)

    def test_a_job_stopped_or_a_check_that_cannot_be_read_ends_there(self):
        jid = []
        self.t = self.teams(check=lambda cwd, cmd: (self.t.stop(jid[0]), (True, ''))[1])  # (stopped by the person while the check runs, and the check then passes)
        jid.append(self.new(n=1))
        self.one(jid[0])
        j = self.t.job(jid[0])
        self.assertEqual((j['state'], j['pieces'][0]['state'], j['tip'] == j['base'], git(self.repo, 'rev-parse', j['branch']) == j['base']), ('stopped', 'checking', True, True))

        def broken(cwd, cmd):
            raise UnicodeDecodeError('utf-8', b'\xff', 0, 1, 'what the check printed could not be read')
        self.t = self.teams(check=broken)
        jid = self.new(n=1)
        self.one(jid)
        self.t.tick(wait=True)
        j = self.t.job(jid)
        self.assertEqual((j['state'], j['pieces'][0]['state'], 'UnicodeDecodeError' in j['pieces'][0]['note'], git(self.wt(jid), 'status', '--porcelain')), ('failed', 'failed', True, ''))

    def test_a_job_s_files_are_read_from_its_own_folder_as_plain_files_of_this_step(self):
        jid = self.new(n=1)
        d, plan = self.t.dir(jid), {'pieces': [{'id': 'p1', 'title': 'one', 'brief': 'b'}]}
        self.write(jid, 'PLAN.json', plan)
        since = self.t.job(jid)['lead_at']
        self.assertEqual((self.t._doc(jid, 'PLAN.json', since), self.t._doc(jid, 'PLAN.json', time.time() + 60)), (plan, None))  # (written before the step began: not this step's)
        os.rename(f'{d}/PLAN.json', f'{self.dir}/elsewhere.json')
        os.symlink(f'{self.dir}/elsewhere.json', f'{d}/PLAN.json')
        self.assertIsNone(self.t._doc(jid, 'PLAN.json', since))  # (a link is not followed)
        os.remove(f'{d}/PLAN.json')
        os.rename(d, f'{d}.real')
        os.symlink(self.repo, d)  # (the job's folder put aside and a link to the repository in its place)
        with open(f'{self.repo}/PLAN.json', 'w') as f:
            json.dump(plan, f)
        self.assertIsNone(self.t._doc(jid, 'PLAN.json', since))

    def test_the_check_is_ended_as_a_whole_when_it_takes_too_long_and_what_it_prints_is_always_read(self):
        began = time.time()
        self.assertEqual(T.run_check(self.dir, f'(sleep 30; echo late > {self.dir}/late.txt) & sleep 30', timeout=1), (False, 'no end after 1 seconds'))
        self.assertLess(time.time() - began, 10)
        self.assertEqual(T.run_check(self.dir, "printf 'not text: \\377'; true")[0], True)
        self.assertEqual(T.run_check(self.dir, 'exit 3')[0], False)
        time.sleep(1.2)
        self.assertFalse(os.path.exists(f'{self.dir}/late.txt'))


class Second(Base):
    """What a second look found: what a check runs is the pieces' own code, and a turn said to be over can be taken up again."""

    def test_what_the_check_runs_cannot_turn_the_team_s_worktree_onto_a_branch_of_the_person_s(self):
        git(self.repo, 'branch', 'feature')
        base = git(self.repo, 'rev-parse', 'main')
        jid = self.new(n=1, check='git checkout -q feature')  # (the code under check switches the worktree it is run in to another branch)
        self.one(jid)
        j = self.t.job(jid)
        self.assertEqual((j['state'], 'no longer its own' in j['note'], git(self.repo, 'rev-parse', 'feature'), git(self.repo, 'rev-parse', 'main'), j['tip']), ('failed', True, base, base, base))
        # (… or turns its `.git` to the person's own repository, after an earlier piece went in: the main branch stays where it is, and what is staged there stays staged)
        self.assertEqual(git(self.wt(jid), 'rev-parse', '--abbrev-ref', 'HEAD'), 'feature')  # (the worktree is left as the check left it: nothing is reset there)
        self.t = self.teams()
        jid = self.new(n=1, check=f"if test -e two.txt; then printf 'gitdir: {self.repo}/.git\\n' > .git; exit 1; fi")
        self.plan(jid, [{'id': 'p1', 'title': 'one', 'brief': 'b'}, {'id': 'p2', 'title': 'two', 'brief': 'b', 'deps': ['p1']}])
        self.work(self.s.of('p1')['id'], {'one.txt': '1'})
        self.t.tick(wait=True)
        with open(f'{self.repo}/staged.txt', 'w') as f:
            f.write('staged by the person')
        git(self.repo, 'add', 'staged.txt')
        self.work(self.s.of('p2')['id'], {'two.txt': '2'})
        self.t.tick(wait=True)
        j = self.t.job(jid)
        self.assertEqual((j['state'], 'no longer its own' in j['note'], git(self.repo, 'rev-parse', 'main'), git(self.repo, 'status', '--porcelain', '--untracked-files=no')), ('failed', True, base, 'A  staged.txt'))

    def test_a_turn_said_to_be_over_and_taken_up_again_is_not_over(self):
        T.SETTLE = 8
        try:
            jid = self.new(n=1)
            self.plan(jid, [{'id': 'p1', 'title': 'one', 'brief': 'b'}])
            self.t.tick(now=time.time() + 9, wait=True)
            p = self.s.of('p1')
            self.work(p['id'], {'half.txt': 'half'})  # (it says its turn is over …)
            said = self.s.state[p['id']][1]
            self.s.state[p['id']] = ('working', said)  # (… and is pulled back to work a moment later: seen at work again)
            self.t.tick(wait=True)
            self.s.state[p['id']] = ('stopped', said)  # (then its terminal is closed mid-work)
            self.t.tick(now=time.time() + 60, wait=True)
            j = self.t.job(jid)
            self.assertEqual((j['pieces'][0]['state'], j['pieces'][0]['tries'], j['tip'] == j['base'], self.s.of('p1')['id'] != p['id']), ('doing', 1, True, True))  # (not taken as handed in: a new session takes the piece up)
        finally:
            T.SETTLE = 0

    def test_a_session_that_is_still_coming_is_waited_for_and_one_at_rest_for_ever_is_not(self):
        jid = self.new(n=1)
        self.plan(jid, [{'id': 'p1', 'title': 'one', 'brief': 'b'}])
        p = self.s.of('p1')
        self.s.state[p['id']] = ('gone', 0)  # (a deck just started again knows nothing of it yet, a moment after its step began)
        self.t.tick(wait=True)
        self.assertEqual((self.states(jid)[1], len(self.s.made)), ({'p1': 'doing'}, 2))
        self.t.tick(now=time.time() + T.START_SECONDS + 5, wait=True)  # (still not there after a while: gone)
        self.assertEqual((self.t.job(jid)['pieces'][0]['tries'], len(self.s.made)), (1, 3))
        again = self.s.of('p1')
        self.s.state[again['id']] = ('idle', 0)  # (at rest, and it never says its turn is over)
        self.t.tick(now=time.time() + 60, wait=True)
        self.assertEqual(self.states(jid)[1], {'p1': 'doing'})
        self.t.tick(now=time.time() + T.IDLE_SECONDS + 5, wait=True)
        j = self.t.job(jid)
        self.assertEqual((again['id'] in self.s.stopped, j['pieces'][0]['tries'], len(self.s.made)), (True, 2, 4))  # (ended, and the piece taken up once more)

    def test_a_piece_with_nothing_to_do_and_one_whose_session_cannot_be_told(self):
        jid = self.new(n=2)
        self.plan(jid, [{'id': 'p1', 'title': 'one', 'brief': 'b'}, {'id': 'p2', 'title': 'two', 'brief': 'b'}])
        a, b = self.s.of('p1'), self.s.of('p2')
        self.s.end(a['id'])
        self.t.tick(wait=True)
        self.s.end(a['id'])  # (told once that nothing was committed, and again it commits nothing: there was nothing for it to do)
        self.work(b['id'], {'broken': 'x'})
        self.s.state[b['id']] = ('stopped', self.s.state[b['id']][1])  # (said it was done, then closed; and its work does not pass: nobody is there to tell)
        self.t.tick(wait=True)
        j = self.t.job(jid)
        by = {p['id']: p for p in j['pieces']}
        self.assertEqual((by['p1']['state'], 'nothing to do' in by['p1']['note'], by['p2']['state'], by['p2']['tries'], self.s.of('p2')['id'] != b['id'], 'An earlier session' in self.s.of('p2')['prompt']), ('merged', True, 'doing', 1, True, True))

    def test_a_lock_a_killed_check_left_and_a_merge_not_written_down_are_put_right(self):
        jid = self.new(n=1)
        self.plan(jid, [{'id': 'p1', 'title': 'one', 'brief': 'b'}, {'id': 'p2', 'title': 'two', 'brief': 'b'}])
        self.work(self.s.of('p1')['id'], {'one.txt': '1'})
        self.t.tick(wait=True)
        j = self.t.job(jid)
        with open(f"{self.repo}/.git/worktrees/{j['branch']}/index.lock", 'w') as f:
            f.write('')  # (git was ended in the middle of something there)
        with self.book.tx() as c:  # (and the deck ended after it moved the branch, before it wrote that down)
            c.execute("UPDATE pieces SET state = 'merging' WHERE job = ? AND id = 'p1'", (jid,))
            c.execute('UPDATE jobs SET tip = base WHERE id = ?', (jid,))
        self.work(self.s.of('p2')['id'], {'two.txt': '2'})
        self.t.tick(wait=True)
        self.t.tick(wait=True)
        j2 = self.t.job(jid)
        self.assertEqual((self.states(jid), sorted(f for f in os.listdir(self.wt(jid)) if f.endswith('.txt')), git(self.repo, 'rev-parse', j['branch']) == j2['tip']), (('accepting', {'p1': 'merged', 'p2': 'merged'}), ['base.txt', 'one.txt', 'two.txt'], True))

    def test_a_repository_with_submodules_is_not_given_a_team(self):
        with open(f'{self.repo}/.gitmodules', 'w') as f:
            f.write('[submodule "lib"]\n\tpath = lib\n\turl = ../lib\n')
        git(self.repo, 'add', '.gitmodules')
        git(self.repo, 'commit', '-q', '-m', 'a submodule')
        self.assertEqual(self.t.new(self.repo, 'g', 1, 'claude', 'true'), (None, 'submodules'))


class Shipped(unittest.TestCase):
    def test_the_engine_and_its_files_are_installed_and_every_step_has_its_skill(self):
        with open(os.path.join(HERE, 'sturnus')) as f:
            files = next(l for l in f if l.startswith('FILES = '))
        self.assertTrue("'teams.py'" in files and "'teams'" in files)
        for name in os.listdir(os.path.join(HERE, 'teams', 'workflows')):
            with open(os.path.join(HERE, 'teams', 'workflows', name)) as f:
                w = json.load(f)
            self.assertEqual(sorted(w['skills']), ['accept', 'back', 'piece', 'plan'], name)
            for step, skill in w['skills'].items():
                self.assertTrue(os.path.isfile(os.path.join(HERE, 'teams', 'skills', skill)), (name, step))


if __name__ == '__main__':
    unittest.main()
