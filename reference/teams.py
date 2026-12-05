"""Sturnus — a team on a matter: one goal, a head count, and the agents that do it between them.

What Quelea does with processes of its own is done here with the deck's own sessions, so that every agent of a team is
a session the person can read, answer and take over like any other. A job goes the way a workflow file says
(teams/workflows/*.json), and each of its steps is done as a skill file says (teams/skills/*.md): both are text the
person can change, and what they keep beside their config (…/sturnus/teams/) comes before what is shipped.

The way of the standard workflow:

  plan     one session reads the repository and writes PLAN.json: the pieces, and which piece needs which
  work     as many sessions as the head count, each on one piece whose needs are merged, in a worktree and on a
           branch of its own made from the team's branch
  check    when a piece's session has said its turn is over, the commit it stands on is merged into the team's branch
           without a commit, the check command is run on the merged tree, and that tree — the one the check saw,
           and only if the check left it as it was — is committed. What does not pass (no commit, a conflict, a
           failing check) goes back to its session with the reason, so many times
  accept   when every piece is merged, one session tries the result against the goal and writes ACCEPT.json; what
           it finds missing becomes new pieces, for one more round
  done     the commit the team's branch was brought to stands, every merge on it checked. Bringing it into the
           branch the job began from is the person's, and only ever moves that branch forward.

What an agent writes is not believed further than it can be checked. A plan is taken only as ids, titles and briefs.
The team's branch is moved by this module alone, from the commit it last put there to the next (anything else that
moved it ends the job), and no session works on it: the planner and the one that accepts have worktrees of their own.
A folder is used as a worktree only when it is one this job made: its own top, of this repository, on the branch made
for it. One that merely stands at the expected path is never taken over, written in, or removed.

Nothing here talks to a model. The deck hands in how a session is started, told something, and how it stands; this
module keeps the job (tables jobs, pieces, job_log beside the sessions) and moves it on at each tick.
"""
import json
import os
import re
import signal
import stat
import subprocess
import threading
import time

SCHEMA = '''
CREATE TABLE IF NOT EXISTS jobs (id TEXT PRIMARY KEY, matter TEXT NOT NULL DEFAULT '', repo TEXT NOT NULL, goal TEXT NOT NULL, n INTEGER NOT NULL, kind TEXT NOT NULL,
    check_ TEXT NOT NULL, workflow TEXT NOT NULL, state TEXT NOT NULL, base TEXT NOT NULL DEFAULT '', onto TEXT NOT NULL DEFAULT '', tip TEXT NOT NULL DEFAULT '', branch TEXT NOT NULL DEFAULT '',
    made REAL NOT NULL, at REAL NOT NULL, note TEXT NOT NULL DEFAULT '', lead TEXT NOT NULL DEFAULT '', lead_at REAL, round INTEGER NOT NULL DEFAULT 0, asked INTEGER NOT NULL DEFAULT 0,
    merged TEXT NOT NULL DEFAULT '');
CREATE TABLE IF NOT EXISTS pieces (job TEXT NOT NULL, id TEXT NOT NULL, title TEXT NOT NULL, brief TEXT NOT NULL, deps TEXT NOT NULL DEFAULT '[]', state TEXT NOT NULL DEFAULT 'todo',
    by TEXT NOT NULL DEFAULT '', wt TEXT NOT NULL DEFAULT '', branch TEXT NOT NULL DEFAULT '', head TEXT NOT NULL DEFAULT '', tries INTEGER NOT NULL DEFAULT 0, note TEXT NOT NULL DEFAULT '', at REAL,
    round INTEGER NOT NULL DEFAULT 0, PRIMARY KEY (job, id));
CREATE TABLE IF NOT EXISTS job_log (job TEXT NOT NULL, at REAL NOT NULL, what TEXT NOT NULL, text TEXT NOT NULL DEFAULT '');
'''
# job: planning -> working -> accepting -> done | failed | stopped.  piece: todo -> doing -> checking -> (merging ->) merged | failed
# jobs.onto: the branch the job began from (the only one its work is ever brought into); jobs.tip: the commit this
# module last brought the team's branch to. pieces.head: the commit of a piece that is being checked.
LIVE = ('planning', 'working', 'accepting')
HERE = os.path.dirname(os.path.realpath(__file__))
CHECK_SECONDS = 1800
SETTLE = 8          # (seconds a session must have been at rest since it said its turn was over: a stop that is taken back comes sooner)
START_SECONDS = 180  # (how long a step may be without its session before it has failed to start)
IDLE_SECONDS = 900   # (how long a session may sit at rest, told something and saying nothing, before it is taken for gone)
GOAL_MAX, CHECK_MAX = 8000, 1000
ID = re.compile(r'p\d{1,3}')
SHA = re.compile(r'[0-9a-f]{40,64}')
# (the branches of a job, and so the folders of its worktrees: nothing else is ever made, written in or removed)
NAME = re.compile(r'team-[0-9a-f]{8}(?:-(?:p\d{1,4}|plan|accept\d{1,2}))?')
WHO = ('-c', 'user.name=Sturnus', '-c', 'user.email=sturnus@localhost')
CTRL = re.compile(r'[\x00-\x08\x0b-\x1f\x7f]')


def clip(s, n):
    s = ' '.join(re.sub(r'[\x00-\x1f\x7f]', ' ', str(s or '')).split())
    return s if len(s) <= n else s[:n - 1] + '…'


def git(cwd, *args, timeout=60):
    """(exit code, what it printed) of git in a folder."""
    try:
        r = subprocess.run(['git', '-C', cwd, *args], capture_output=True, timeout=timeout, env={**os.environ, 'GIT_TERMINAL_PROMPT': '0', 'LC_ALL': 'C'})
    except (OSError, ValueError, subprocess.SubprocessError) as e:
        return 1, str(e)
    return r.returncode, (r.stdout + r.stderr).decode('utf-8', 'replace').strip()


def guess_check(repo):
    """The command a repository's own checks are run by, as far as its files tell: what a team's every merge is to pass,
    offered for the person to change. '' when nothing says. Only names of files and what they declare are read; nothing
    is run."""
    has = lambda *p: os.path.exists(os.path.join(repo, *p))
    for f, cmd in (('scripts/check.js', 'node scripts/check.js'), ('scripts/check.mjs', 'node scripts/check.mjs'), ('scripts/check.py', 'python3 scripts/check.py'),
                   ('scripts/check.sh', 'sh scripts/check.sh'), ('scripts/check-all.sh', 'sh scripts/check-all.sh'), ('check.sh', 'sh check.sh')):
        if has(f):
            return cmd
    try:
        with open(os.path.join(repo, 'Makefile'), encoding='utf-8', errors='replace') as f:
            targets = set(re.findall(r'^([A-Za-z][\w-]*)\s*:(?!=)', f.read(200000), re.M))
        for t in ('check', 'test'):
            if t in targets:
                return f'make {t}'
    except OSError:
        pass
    try:
        with open(os.path.join(repo, 'package.json'), encoding='utf-8') as f:
            scripts = (json.load(f) or {}).get('scripts') or {}
        if isinstance(scripts, dict):
            if isinstance(scripts.get('check'), str):
                return 'npm run check'
            if isinstance(scripts.get('test'), str) and 'no test specified' not in scripts['test']:
                return 'npm test'
    except (OSError, ValueError):
        pass
    if has('Cargo.toml'):
        return 'cargo test'
    if has('go.mod'):
        return 'go test ./...'
    if has('Package.swift'):
        return 'swift test'
    if has('pytest.ini') or has('conftest.py'):
        return 'python3 -m pytest -q'
    if os.path.isdir(os.path.join(repo, 'tests')) and any(n.startswith('test') and n.endswith('.py') for n in os.listdir(os.path.join(repo, 'tests'))):
        return 'python3 -m unittest discover -s tests'
    return ''


def run_check(cwd, command, timeout=CHECK_SECONDS):
    """The check command run in a folder: (whether it passed, the end of what it printed). The command is the person's
    own, written when the job was made: it is run as written, by a shell, as a command of theirs would be; in a
    group of its own, which is ended as a whole when it takes too long."""
    try:
        p = subprocess.Popen(command, shell=True, cwd=cwd, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, stdin=subprocess.DEVNULL, start_new_session=True, env={**os.environ, 'AMAIL_SKIP': '1'})
    except (OSError, ValueError) as e:
        return False, str(e)
    try:
        out, _ = p.communicate(timeout=timeout)
    except subprocess.TimeoutExpired:
        try:
            os.killpg(p.pid, signal.SIGKILL)
        except OSError:
            pass
        try:
            p.communicate(timeout=5)
        except subprocess.TimeoutExpired:
            pass
        return False, f'no end after {timeout} seconds'
    try:  # (what it left running behind it is ended with it: nothing of one check is at work during the next)
        os.killpg(p.pid, signal.SIGKILL)
    except OSError:
        pass
    return p.returncode == 0, (out or b'').decode('utf-8', 'replace').strip()[-3000:]


class Teams:
    def __init__(self, book, start, say, standing, stop, home, own='', git_=git, check=run_check):
        """START(kind, cwd, prompt, title) -> a session's id or None; SAY(session, text) -> whether it got there;
        STANDING(session) -> ('working' | 'prompt' | 'idle' | 'stopped' | 'gone', when it last said its turn was over,
        or 0); STOP(session). HOME: where each job keeps its files (PLAN.json, ACCEPT.json). OWN: the person's own
        folder of workflows and skills, looked in first."""
        self.book, self.start, self.say, self.standing, self.stop_, self.home, self.own = book, start, say, standing, stop, home, own
        self.git, self.check = git_, check
        self.busy = {}  # (job -> the thread that merges and checks for it: one merge at a time for a job)
        self.worked = {}  # (session -> when it was last seen at work: a turn said to be over and then taken up again is not over)
        self.alive = set()  # (sessions seen up since this deck began: one never seen, a moment after its step began, is still coming)
        self.lock, self.making = threading.Lock(), threading.Lock()
        with book.tx() as c:
            for s in SCHEMA.split(';'):
                if s.strip():
                    c.execute(s)

    # ---------- workflows and skills: files ----------

    def _file(self, kind, name):
        if not re.fullmatch(r'[\w.-]+', name or ''):
            return None
        for base in (self.own, os.path.join(HERE, 'teams')):
            p = os.path.join(base, kind, name) if base else ''
            if p and os.path.isfile(p):
                return p
        return None

    def workflow(self, name):
        p = self._file('workflows', f'{name}.json')
        try:
            with open(p) as f:
                w = json.load(f)
        except (OSError, ValueError, TypeError):
            return None
        return w if isinstance(w, dict) and isinstance(w.get('skills'), dict) else None

    def workflows(self):
        out = {}
        for base in (os.path.join(HERE, 'teams'), self.own):
            d = os.path.join(base, 'workflows') if base else ''
            for f in sorted(os.listdir(d)) if d and os.path.isdir(d) else []:
                if f.endswith('.json') and self.workflow(f[:-5]):
                    out[f[:-5]] = {k: self.workflow(f[:-5]).get(k) for k in ('name', 'name_en', 'about', 'about_en')}
        return out

    def skill(self, w, step, **fill):
        """A step's skill with its blanks filled: what the session for that step is told."""
        p = self._file('skills', str((w.get('skills') or {}).get(step) or ''))
        if not p:
            raise OSError(f'no skill file for the step {step}')
        with open(p, encoding='utf-8') as f:
            text = f.read()
        return re.sub(r'\{\{(\w+)\}\}', lambda m: str(fill.get(m.group(1), m.group(0))), text)

    # ---------- the record of a job ----------

    def log(self, c, job, what, text=''):
        c.execute('INSERT INTO job_log (job, at, what, text) VALUES (?, ?, ?, ?)', (job, time.time(), what, clip(text, 2000)))
        c.execute('DELETE FROM job_log WHERE job = ? AND rowid NOT IN (SELECT rowid FROM job_log WHERE job = ? ORDER BY at DESC, rowid DESC LIMIT 400)', (job, job))

    def job(self, jid):
        with self.book.read() as c:
            j = c.execute('SELECT * FROM jobs WHERE id = ?', (jid,)).fetchone()
            if not j:
                return None
            ps = [dict(r) for r in c.execute('SELECT * FROM pieces WHERE job = ? ORDER BY round, CAST(SUBSTR(id, 2) AS INTEGER)', (jid,))]
            log = [dict(r) for r in c.execute('SELECT at, what, text FROM job_log WHERE job = ? ORDER BY at DESC, rowid DESC LIMIT 60', (jid,))]
        for p in ps:
            p['deps'] = json.loads(p['deps'] or '[]')
        return {**dict(j), 'check': j['check_'], 'pieces': ps, 'log': log, 'dir': self.dir(jid)}

    def jobs(self, matter=None, repo=None):
        with self.book.read() as c:
            rows = [dict(r) for r in c.execute('SELECT j.*, (SELECT COUNT(*) FROM pieces p WHERE p.job = j.id) np, (SELECT COUNT(*) FROM pieces p WHERE p.job = j.id AND p.state = ?) nm FROM jobs j ORDER BY made DESC', ('merged',))]
        return [r for r in rows if (matter is None or r['matter'] == matter) and (repo is None or r['repo'] == repo)]

    def dir(self, jid):
        return os.path.join(self.home, jid)

    def sessions(self, jid):
        """Every session that works or worked for a job: {session: what for}."""
        j = self.job(jid)
        if not j:
            return {}
        out = {p['by']: p['id'] for p in j['pieces'] if p['by']}
        if j['lead']:
            out[j['lead']] = 'plan' if j['state'] in ('planning', 'working') else 'accept'
        return out

    # ---------- the folders of a job: only ever its own ----------

    def _path(self, j, name):
        return os.path.join(j['repo'], '.claude', 'worktrees', name)

    def _mine(self, j, path, branch):
        """Whether a folder is the worktree this job made for a branch: a worktree's own top (not some folder inside
        the person's checkout, which git would answer for from above), of this repository, on that branch."""
        if not NAME.fullmatch(branch or '') or not branch.startswith(j['branch']) or not path or os.path.islink(path) or not os.path.isdir(path):
            return False
        c1, top = self.git(path, 'rev-parse', '--show-toplevel')
        c2, head = self.git(path, 'symbolic-ref', '--short', '-q', 'HEAD')
        c3, common = self.git(path, 'rev-parse', '--path-format=absolute', '--git-common-dir')
        return not (c1 or c2 or c3) and os.path.realpath(top) == os.path.realpath(path) and head == branch \
            and os.path.realpath(common) == os.path.realpath(os.path.join(j['repo'], '.git'))

    def _make(self, j, branch, at):
        """A worktree of the job on a branch of the given name (made at a commit when it is new): (its folder, '') or
        (None, why not). A folder that is already there and is not that worktree is in the way: it is left alone."""
        path = self._path(j, branch)
        if os.path.lexists(path):
            return (path, '') if self._mine(j, path, branch) else (None, f'{path} is in the way')
        if not NAME.fullmatch(branch) or not SHA.fullmatch(at or ''):
            return None, 'not a name or a commit of the job'
        code, out = self.git(j['repo'], 'worktree', 'add', '-q', '-b', branch, path, at)
        if code:  # (the branch is there from before: a worktree on it)
            code, out = self.git(j['repo'], 'worktree', 'add', '-q', path, branch)
        return (path, '') if not code and self._mine(j, path, branch) else (None, clip(out, 200) or 'the worktree could not be made')

    def _drop(self, j, path, branch, with_branch=False):
        """A worktree of the job removed, and its branch when asked: only one that is this job's own."""
        if self._mine(j, path, branch):
            self.git(j['repo'], 'worktree', 'remove', '--force', path)
        if with_branch and NAME.fullmatch(branch or '') and branch.startswith(j['branch'] + '-') and not os.path.lexists(self._path(j, branch)):
            self.git(j['repo'], 'branch', '-D', branch)

    def _doc(self, jid, name, since):
        """A file a session wrote into the job's folder, as it is: from the folder made for the job (not a link put in
        its place), a plain file, written since the step began (what an earlier step left is not this one's)."""
        d = self.dir(jid)
        if os.path.islink(d) or not os.path.isdir(d):
            return None
        try:
            fd = os.open(os.path.join(d, name), os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK)
        except OSError:
            return None
        try:
            st = os.fstat(fd)
            if not stat.S_ISREG(st.st_mode) or st.st_size > 400000 or st.st_mtime < (since or 0):
                return None
            v = json.loads(os.read(fd, 400001).decode('utf-8', 'replace'))
        except (OSError, ValueError):
            return None
        finally:
            os.close(fd)
        return v if isinstance(v, dict) else None

    # ---------- a job made ----------

    def new(self, repo, goal, n, kind, check, matter='', workflow='build', now=None):
        """A job for a repository: (its id, '') or (None, why not). The repository's checkout must be on a branch with a
        commit: the team's branch is made from it, the job remembers which branch that was, and nothing is ever
        written to it by the job."""
        now = now or time.time()
        goal, check = str(goal or '').strip(), str(check or '').strip()
        if not goal:
            return None, 'goal'
        if not check:
            return None, 'check'
        if len(goal) > GOAL_MAX or len(check) > CHECK_MAX:  # (not cut short: the end of a command may be what makes it fail)
            return None, 'goal_long' if len(goal) > GOAL_MAX else 'check_long'
        if not isinstance(n, int) or isinstance(n, bool) or not 1 <= n <= 8:
            return None, 'n'
        if not self.workflow(workflow):
            return None, 'workflow'
        if not os.path.isdir(os.path.join(repo, '.git')):
            return None, 'repo'
        with self.making:  # (one at a time: two askings at once do not both find the repository free)
            code, base = self.git(repo, 'rev-parse', '--verify', '-q', 'HEAD^{commit}')
            if code or not SHA.fullmatch(base):
                return None, 'repo'
            code, onto = self.git(repo, 'symbolic-ref', '--short', '-q', 'HEAD')
            if code or not onto:
                return None, 'detached'
            if self.git(repo, 'ls-tree', '--name-only', base, '.gitmodules')[1].strip():  # (their content would be neither there for the check nor checked)
                return None, 'submodules'
            if any(j['state'] in LIVE for j in self.jobs(repo=repo)):
                return None, 'busy'
            jid = 't-' + os.urandom(4).hex()
            branch = f'team-{jid[2:]}'
            if os.path.lexists(os.path.join(repo, '.claude', 'worktrees', branch)) or self.git(repo, 'branch', branch, base)[0]:
                return None, 'branch'
            os.makedirs(self.dir(jid), mode=0o700, exist_ok=True)
            with self.book.tx() as c:
                c.execute('INSERT INTO jobs (id, matter, repo, goal, n, kind, check_, workflow, state, base, onto, tip, branch, made, at, lead_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)',
                          (jid, matter, repo, goal, n, kind, check, workflow, 'planning', base, onto, base, branch, now, now, now))
                self.log(c, jid, 'made', goal)
        self._lead(jid, 'plan')
        return jid, ''

    def _fill(self, j, **more):
        w = self.workflow(j['workflow']) or {}
        return {'goal': j['goal'], 'branch': j['branch'], 'base': j['base'][:12], 'check': j['check'], 'jobdir': self.dir(j['id']), 'max_pieces': int(w.get('max_pieces') or 12), 'note': '', **more}

    @staticmethod
    def _lead_name(j, step):
        return f"{j['branch']}-{'plan' if step == 'plan' else 'accept' + str(j['round'])}"

    def _lead(self, jid, step):
        """The one session of a step that is not a piece: the planner, or the one that accepts. In a worktree of its own
        at the commit the team's branch stands on: what it may commit there is never brought in."""
        j = self.job(jid)
        w = self.workflow(j['workflow'])
        path, why = self._make(j, self._lead_name(j, step), j['tip']) if w else (None, 'its workflow file is gone')
        if not path:
            return self._end(jid, 'failed', f'no worktree for the step {step}: {why}')
        began = time.time()
        with self.book.tx() as c:  # (the step has begun: what is written from here on is this step's, and a session that ends before its id is known ended after it)
            c.execute("UPDATE jobs SET lead = '', lead_at = ?, asked = 0, at = ? WHERE id = ?", (began, began, jid))
        pieces = '\n'.join(f"- {p['id']}: {p['title']}" for p in j['pieces'])
        sid = self.start(j['kind'], path, self.skill(w, step, **self._fill(j, pieces=pieces)), f"{clip(j['goal'], 40)} · {'规划' if step == 'plan' else '验收'}")
        if not sid:
            return self._end(jid, 'failed', f'the session for the step {step} could not be started')
        with self.book.tx() as c:
            c.execute('UPDATE jobs SET lead = ? WHERE id = ?', (sid, jid))
            self.log(c, jid, step, sid)

    def _rest(self, sid):
        """A session whose step is over is ended: an agent with nothing more to do is not left open."""
        if sid and self.standing(sid)[0] in ('working', 'idle', 'prompt'):
            self.stop_(sid)

    def _end(self, jid, state, note=''):
        """A job over: done, failed or stopped. Every session of it is ended, whichever way it went."""
        with self.book.tx() as c:
            c.execute('UPDATE jobs SET state = ?, note = ?, at = ? WHERE id = ? AND state IN (?, ?, ?)', (state, clip(note, 600), time.time(), jid, *LIVE))
            self.log(c, jid, state, note)
        for sid in self.sessions(jid):
            self._rest(sid)

    # ---------- a job moved on ----------

    def _plan(self, j, w):
        """The pieces a plan file names, as they may be taken: (pieces, '') or (None, what is wrong with it)."""
        v = self._doc(j['id'], 'PLAN.json', j.get('lead_at'))
        if not v or not isinstance(v.get('pieces'), list) or not v['pieces']:
            return None, 'PLAN.json is not there, or is not {"pieces": [...]} with at least one piece'
        out, cap = [], int(w.get('max_pieces') or 12)
        for p in v['pieces']:
            if not isinstance(p, dict) or not ID.fullmatch(str(p.get('id') or '')) or not clip(p.get('title'), 120) or not clip(p.get('brief'), 6000):
                return None, 'every piece needs an id like p1, a title and a brief'
            deps = p.get('deps') if isinstance(p.get('deps'), list) else []
            out.append({'id': p['id'], 'title': clip(p['title'], 120), 'brief': CTRL.sub(' ', str(p['brief'])).strip()[:6000], 'deps': [d for d in deps if isinstance(d, str)]})
        ids = [p['id'] for p in out]
        if len(set(ids)) != len(ids) or len(ids) > cap:
            return None, f'piece ids must differ, and there may be {cap} pieces at most'
        if any(d not in ids or d == p['id'] for p in out for d in p['deps']):
            return None, 'a piece needs a piece that is not in the plan, or itself'
        done, left = set(), list(out)
        while left:  # (no ring of needs: some piece can always start)
            ready = [p for p in left if set(p['deps']) <= done]
            if not ready:
                return None, 'the pieces need each other in a ring'
            done |= {p['id'] for p in ready}
            left = [p for p in left if p['id'] not in done]
        return out, ''

    def tick(self, now=None, wait=False):
        """Every job that is under way moved on by what has happened since. WAIT: merges and checks are done before this
        returns (a test), else by a thread of the job's own."""
        now = now or time.time()
        for row in self.jobs():
            if row['state'] in LIVE:
                try:
                    self._tick(row['id'], now, wait)
                except Exception as e:  # (one job's trouble is its own)
                    self._end(row['id'], 'failed', f'{type(e).__name__}: {e}')

    def _ended(self, sid, since, now):
        """How a session's turn stands against the time its step began: 'over' (it said its turn was over since, and has
        been at rest a while: a stop that is taken back comes within moments), 'lost' (it is gone and never said so),
        '' (not yet); and how it stands."""
        st, at = self.standing(sid)
        said = (at or 0) > (since or 0)
        if st == 'working':
            self.worked[sid] = now
        if st in ('working', 'idle', 'prompt'):
            self.alive.add(sid)
        again = self.worked.get(sid, 0) > (at or 0)  # (seen at work after it said its turn was over: it was pulled back to it)
        if st in ('stopped', 'gone'):
            if sid not in self.alive and not said and now - (since or 0) < START_SECONDS:
                return '', st  # (its step began a moment ago and it was never seen up: still coming, as far as can be told)
            return ('over' if said and not again else 'lost'), st
        if st == 'idle' and not said and now - (since or 0) > IDLE_SECONDS:
            return 'lost', st  # (at rest for a long while and it never said so: nothing more will come of it)
        return ('over' if st == 'idle' and said and now - at >= SETTLE else ''), st

    def _waits(self, j, now):
        """Whether a step's session is still to come: started a moment ago and not yet known by its id."""
        if j['lead']:
            return False
        if now - (j['lead_at'] or 0) > START_SECONDS:
            self._end(j['id'], 'failed', 'the session of this step never came up')
        return True

    def _tick(self, jid, now, wait):
        j = self.job(jid)
        w = self.workflow(j['workflow'])
        if not w:
            return self._end(jid, 'failed', 'its workflow file is gone')
        tries = int(w.get('tries') or 2)
        if j['state'] == 'planning':
            if self._waits(j, now):
                return
            how, st = self._ended(j['lead'], j['lead_at'], now)
            if not how:
                return
            pieces, why = self._plan(j, w)
            if pieces is None:
                if j['asked'] or how != 'over' or st != 'idle' or not self.say(j['lead'], f'{why}. Write it again as the first instructions say, then stop.'):
                    return self._end(jid, 'failed', f'no plan: {why}')
                with self.book.tx() as c:
                    c.execute('UPDATE jobs SET asked = 1, lead_at = ? WHERE id = ?', (time.time(), jid))
                    self.log(c, jid, 'asked again', why)
                return
            with self.book.tx() as c:
                for p in pieces:
                    c.execute('INSERT OR REPLACE INTO pieces (job, id, title, brief, deps, at, round) VALUES (?, ?, ?, ?, ?, ?, ?)', (jid, p['id'], p['title'], p['brief'], json.dumps(p['deps']), now, j['round']))
                c.execute("UPDATE jobs SET state = 'working', at = ? WHERE id = ?", (now, jid))
                self.log(c, jid, 'planned', ', '.join(f"{p['id']} {p['title']}" for p in pieces))
            self._rest(j['lead'])
            self._drop(j, self._path(j, self._lead_name(j, 'plan')), self._lead_name(j, 'plan'), with_branch=True)
            j = self.job(jid)
        if j['state'] == 'working':
            self._work(j, w, tries, now, wait)
            j = self.job(jid)
            if j['state'] == 'working' and j['pieces'] and all(p['state'] == 'merged' for p in j['pieces']):
                with self.book.tx() as c:
                    c.execute("UPDATE jobs SET state = 'accepting', at = ? WHERE id = ?", (now, jid))
                self._lead(jid, 'accept')
            return
        if j['state'] == 'accepting':
            if self._waits(j, now):
                return
            how, st = self._ended(j['lead'], j['lead_at'], now)
            if not how:
                return
            v = self._doc(jid, 'ACCEPT.json', j['lead_at'])
            if not v or not isinstance(v.get('ok'), bool):
                if not j['asked'] and how == 'over' and st == 'idle' and self.say(j['lead'], 'ACCEPT.json is not there, or is not {"ok": true|false, "notes": [...], "pieces": [...]}. Write it as the first instructions say, then stop.'):
                    with self.book.tx() as c:
                        c.execute('UPDATE jobs SET asked = 1, lead_at = ? WHERE id = ?', (time.time(), jid))
                    return
                v = {'ok': None}
            self._rest(j['lead'])
            self._drop(j, self._path(j, self._lead_name(j, 'accept')), self._lead_name(j, 'accept'), with_branch=True)
            if v['ok'] is None:
                return self._end(jid, 'done', 'all pieces are merged and checked; the acceptance gave no finding')
            notes = '; '.join(clip(x, 200) for x in (v.get('notes') if isinstance(v.get('notes'), list) else []) if isinstance(x, str))[:1500]
            more = [p for p in (v.get('pieces') if isinstance(v.get('pieces'), list) else []) if isinstance(p, dict) and clip(p.get('title'), 120) and clip(p.get('brief'), 6000)]
            if v['ok'] or not more or j['round'] >= int(w.get('rounds') or 1):
                return self._end(jid, 'done', ('accepted: ' if v['ok'] else 'not all of the goal is met: ') + notes)
            with self.book.tx() as c:  # (what is missing becomes pieces of one more round, numbered on from the highest there is)
                top = max(int(p['id'][1:]) for p in j['pieces'])
                for i, p in enumerate(more[:6], 1):
                    c.execute('INSERT INTO pieces (job, id, title, brief, deps, at, round) VALUES (?, ?, ?, ?, ?, ?, ?)',
                              (jid, f'p{top + i}', clip(p['title'], 120), CTRL.sub(' ', str(p['brief'])).strip()[:6000], '[]', now, j['round'] + 1))
                c.execute("UPDATE jobs SET state = 'working', round = round + 1, at = ? WHERE id = ?", (now, jid))
                self.log(c, jid, 'another round', notes)
            self._work(self.job(jid), w, tries, now, wait)

    def _work(self, j, w, tries, now, wait):
        jid = j['id']
        for p in j['pieces']:
            if p['state'] != 'doing':
                continue
            how, st = self._ended(p['by'], p['at'], now)
            if not how:
                continue
            if how == 'lost':  # (gone without saying it was done: what it left is not taken for the piece)
                self._again(j, p, 'its session ended before it said it was done', tries)
                continue
            if not self._mine(j, p['wt'], p['branch']):
                self._back(j, w, p, f"your worktree is not on its branch {p['branch']} any more: switch back to it", '', tries, st)
                continue
            code, head = self.git(p['wt'], 'rev-parse', '--verify', '-q', 'HEAD^{commit}')
            if code or not SHA.fullmatch(head) or not self.git(j['repo'], 'merge-base', '--is-ancestor', head, j['tip'])[0]:
                if not code and p['tries']:  # (told once, and still nothing: there was nothing for it to do. What is missing the acceptance will say)
                    with self.book.tx() as c:
                        c.execute("UPDATE pieces SET state = 'merged', note = 'nothing was committed: taken as nothing to do', at = ? WHERE job = ? AND id = ? AND state = 'doing'", (now, jid, p['id']))
                        self.log(c, jid, 'nothing to do', p['id'])
                    self._rest(p['by'])
                    self._drop(j, p['wt'], p['branch'])
                else:
                    self._back(j, w, p, 'nothing was committed on your branch', '', tries, st)
            elif self.git(p['wt'], 'status', '--porcelain', '--untracked-files=no')[1].strip():
                self._back(j, w, p, 'there are changes in your worktree that are not committed: commit everything', '', tries, st)
            else:  # (the commit it stands on now is the piece: what it commits after is not)
                with self.book.tx() as c:
                    c.execute("UPDATE pieces SET state = 'checking', head = ?, at = ? WHERE job = ? AND id = ? AND state = 'doing'", (head, now, jid, p['id']))
        j = self.job(jid)
        if any(p['state'] in ('checking', 'merging') for p in j['pieces']):
            if wait:
                self._verify(jid)
            else:
                with self.lock:
                    t = self.busy.get(jid)
                    if not t or not t.is_alive():
                        self.busy[jid] = threading.Thread(target=self._verify, args=(jid,), daemon=True)
                        self.busy[jid].start()
            j = self.job(jid)
        if j['state'] != 'working':
            return
        if any(p['state'] == 'failed' for p in j['pieces']):
            bad = next(p for p in j['pieces'] if p['state'] == 'failed')
            return self._end(jid, 'failed', f"piece {bad['id']} ({bad['title']}) could not be brought in: {bad['note']}")
        by = {p['id']: p for p in j['pieces']}  # (as they stand now: what was just merged frees what needed it)
        at_work = sum(1 for p in j['pieces'] if p['state'] in ('doing', 'checking', 'merging'))
        for p in j['pieces']:  # (a free hand takes a piece whose needs are merged)
            if at_work >= j['n']:
                break
            if p['state'] != 'todo' or not all(by.get(d, {}).get('state') == 'merged' for d in p['deps']):
                continue
            branch = f"{j['branch']}-{p['id']}"
            wt, why = self._make(j, branch, j['tip'])
            if not wt:
                with self.book.tx() as c:
                    c.execute("UPDATE pieces SET state = 'failed', note = ? WHERE job = ? AND id = ?", (clip(f'no worktree: {why}', 300), jid, p['id']))
                continue
            began = time.time()
            with self.book.tx() as c:  # (its folder and branch are known before anything is started in them)
                c.execute("UPDATE pieces SET wt = ?, branch = ?, by = '', at = ? WHERE job = ? AND id = ?", (wt, branch, began, jid, p['id']))
            note = 'An earlier session worked on this piece and ended before it was done: look first at what is committed on this branch.' if p['tries'] else ''
            sid = self.start(j['kind'], wt, self.skill(w, 'piece', **self._fill(j, id=p['id'], title=p['title'], brief=p['brief'], piece_branch=branch, note=note)), f"{clip(j['goal'], 30)} · {p['id']} {clip(p['title'], 30)}")
            if not sid:  # (no session came of it: tried again at the next look, so many times)
                self._again(j, p, 'no session could be started for it', tries + 2)
                continue
            at_work += 1
            with self.book.tx() as c:
                c.execute("UPDATE pieces SET state = 'doing', by = ? WHERE job = ? AND id = ?", (sid, jid, p['id']))
                self.log(c, jid, 'started', f"{p['id']} {p['title']}")
        bad = next((p for p in self.job(jid)['pieces'] if p['state'] == 'failed'), None)  # (one that could not even be begun: the job ends here, not at the next look)
        if bad:
            self._end(jid, 'failed', f"piece {bad['id']} ({bad['title']}) could not be brought in: {bad['note']}")

    def _again(self, j, p, why, tries):
        """A piece with nobody on it any more waits for a new session, so many times; then it has failed."""
        n = p['tries'] + 1
        self._rest(p['by'])  # (should the one that was on it still be there, it is ended: two do not work in one folder)
        with self.book.tx() as c:
            c.execute("UPDATE pieces SET state = ?, by = '', tries = ?, note = ?, at = ? WHERE job = ? AND id = ?", ('todo' if n <= tries else 'failed', n, clip(why, 600), time.time(), j['id'], p['id']))
            self.log(c, j['id'], 'to be taken up again' if n <= tries else 'piece failed', f"{p['id']}: {why}")

    def _back(self, j, w, p, why, output, tries, st):
        """A piece not brought in goes back to its session with the reason; out of tries, or with nobody there to tell,
        it has failed."""
        if st != 'idle':  # (nobody is there to tell: the piece waits for a new session, which is told what is committed already)
            return self._again(j, p, clip(why + (': ' + output[-300:] if output else ''), 600), tries)
        n = p['tries'] + 1
        began = time.time()
        told = n <= tries and st == 'idle' and self.say(p['by'], self.skill(w, 'back', **self._fill(j, id=p['id'], why=why, output=output[-2500:])))
        with self.book.tx() as c:
            c.execute('UPDATE pieces SET state = ?, tries = ?, note = ?, at = ? WHERE job = ? AND id = ?', ('doing' if told else 'failed', n, clip(why + (': ' + output[-300:] if output else ''), 600), began, j['id'], p['id']))
            self.log(c, j['id'], 'sent back' if told else 'piece failed', f"{p['id']}: {why}")

    def _clean(self, j, trunk, tip):
        """The team's worktree put back to a commit, with nothing left over in it: whether it could be. It is looked at
        again first (what a check ran may have switched its branch or turned its `.git` elsewhere: then nothing is
        touched), and it is put back by reading the commit's tree into the index and the folder, which moves no
        branch, whatever HEAD has become."""
        if not self._mine(j, trunk, j['branch']):
            return False
        code, lock = self.git(trunk, 'rev-parse', '--path-format=absolute', '--git-path', 'index.lock')
        if not code and os.path.realpath(lock).startswith(os.path.realpath(os.path.join(j['repo'], '.git', 'worktrees')) + os.sep) and os.path.lexists(lock):
            try:  # (left by a check that was ended while git ran in it: nothing of the job's is at work here now)
                os.remove(lock)
            except OSError:
                pass
        self.git(trunk, 'merge', '--abort')
        return not self.git(trunk, 'read-tree', '-u', '--reset', tip)[0] and not self.git(trunk, 'clean', '-qfdx')[0]

    def _heal(self, j):
        """The team's branch and what is kept of it brought to agree, where they can be: a merge this module made and
        did not get to write down (the deck ended between the two) is written down now. Whether they agree."""
        ref = self.git(j['repo'], 'rev-parse', '--verify', '-q', f"refs/heads/{j['branch']}")[1]
        if ref == j['tip']:
            with self.book.tx() as c:  # (taken in hand and the branch never moved: looked at again)
                c.execute("UPDATE pieces SET state = 'checking' WHERE job = ? AND state = 'merging'", (j['id'],))
            return True
        row = self.git(j['repo'], 'rev-list', '--parents', '-n', '1', ref)[1].split()
        p = next((p for p in j['pieces'] if p['state'] in ('checking', 'merging') and row[1:] == [j['tip'], p['head']]), None) if len(row) == 3 else None
        if not p:
            return False
        with self.book.tx() as c:
            c.execute("UPDATE pieces SET state = 'merged', note = '', at = ? WHERE job = ? AND id = ?", (time.time(), j['id'], p['id']))
            c.execute('UPDATE jobs SET tip = ? WHERE id = ?', (ref, j['id']))
            self.log(c, j['id'], 'merged', f"{p['id']} {p['title']} (written down after the fact)")
        return True

    def _verify(self, jid):
        """Each piece that waits to be brought in, one after another. Its commit is merged into the team's branch
        without a commit; the tree that makes is written down; the check is run on it; and that very tree is committed,
        if the check passed and left it as it was. The team's branch goes from the commit this module last put there
        to the new one, or not at all."""
        moved = lambda j: self._end(jid, 'failed', f"the branch {j['branch']} was moved by something other than this team: nothing more is brought in")
        while True:
            j = self.job(jid)
            if not j or j['state'] != 'working':
                return
            if not self._heal(j):
                return moved(j)
            j = self.job(jid)
            p = next((p for p in j['pieces'] if p['state'] == 'checking'), None)
            if not p:
                return
            w = self.workflow(j['workflow']) or {}
            tries, st, tip = int(w.get('tries') or 2), self.standing(p['by'])[0], j['tip']
            lost = lambda: self._end(jid, 'failed', "the team's worktree is no longer its own (what the check ran switched its branch or its repository), or could not be put back: nothing is touched there")
            try:
                trunk, why = self._make(j, j['branch'], tip)
                if not trunk:
                    return self._end(jid, 'failed', f"the team's worktree could not be used: {why}")
                if not self._clean(j, trunk, tip):
                    return lost()
                if not self.git(j['repo'], 'merge-base', '--is-ancestor', p['head'], tip)[0]:
                    self._back(j, w, p, 'nothing was committed on your branch', '', tries, st)
                    continue
                code, out = self.git(trunk, *WHO, 'merge', '--no-ff', '--no-commit', p['head'])
                tree = self.git(trunk, 'write-tree') if not code else (1, '')
                if code or tree[0] or not SHA.fullmatch(tree[1]):
                    if not self._clean(j, trunk, tip):
                        return lost()
                    self._back(j, w, p, f"it does not merge into {j['branch']} as it is", out, tries, st)
                    continue
                ok, said = self.check(trunk, j['check'])
                if not self._mine(j, trunk, j['branch']):  # (looked at again: what the check ran is the pieces' own code)
                    return lost()
                # (what is committed is what the check saw: a check that passes only after changing the files, or that adds to what is staged, did not pass on this tree)
                same = self.git(trunk, 'write-tree')[1] == tree[1] and not self.git(trunk, 'diff', '--quiet')[0]
                if not ok or not same:
                    if not self._clean(j, trunk, tip):
                        return lost()
                    self._back(j, w, p, f"the check failed on the merged tree ({j['check']})" if not ok else f"the check ({j['check']}) changed the files it checks, so it did not pass on the tree as it is", said, tries, st)
                    continue
                code, new = self.git(j['repo'], *WHO, 'commit-tree', tree[1], '-p', tip, '-p', p['head'], '-m',
                                     f"{p['id']}: {p['title']}\n\nMerged by Sturnus for the team {jid} after `{clip(j['check'], 200)}` passed on the merged tree.")
                if code or not SHA.fullmatch(new):
                    if not self._clean(j, trunk, tip):
                        return lost()
                    self._back(j, w, p, 'the merge could not be committed', new, tries, st)
                    continue
                with self.book.tx() as c:  # (taken in hand only while the job is under way: stopped meanwhile, nothing more goes onto its branch)
                    took = c.execute("UPDATE pieces SET state = 'merging' WHERE job = ? AND id = ? AND state = 'checking' AND (SELECT state FROM jobs WHERE id = ?) = 'working'", (jid, p['id'], jid)).rowcount
                if not took:
                    self._clean(j, trunk, tip)
                    return
                if self.git(j['repo'], 'update-ref', f"refs/heads/{j['branch']}", new, tip)[0]:  # (only from the commit the tree was merged on)
                    with self.book.tx() as c:
                        c.execute("UPDATE pieces SET state = 'checking' WHERE job = ? AND id = ? AND state = 'merging'", (jid, p['id']))
                    self._clean(j, trunk, tip)
                    return moved(j)
                tip = new  # (from here on the branch stands on the new commit, whatever goes wrong after)
                with self.book.tx() as c:
                    c.execute("UPDATE pieces SET state = 'merged', note = '', at = ? WHERE job = ? AND id = ?", (time.time(), jid, p['id']))
                    c.execute('UPDATE jobs SET tip = ? WHERE id = ?', (new, jid))
                    self.log(c, jid, 'merged', f"{p['id']} {p['title']}")
                self._rest(p['by'])
                self._drop(j, p['wt'], p['branch'])  # (its worktree is done with; its branch stays until the job is cleared)
                if not self._clean(j, trunk, tip):
                    return lost()
            except Exception as e:  # (a piece that cannot be looked at has failed: it is not looked at again and again)
                with self.book.tx() as c:
                    c.execute("UPDATE pieces SET state = 'failed', note = ? WHERE job = ? AND id = ? AND state IN ('checking', 'merging')", (clip(f'{type(e).__name__}: {e}', 300), jid, p['id']))
                    self.log(c, jid, 'piece failed', f"{p['id']}: {type(e).__name__}")
                trunk = self._path(j, j['branch'])
                if os.path.lexists(trunk):
                    self._clean(j, trunk, tip)

    # ---------- the person's word on a job ----------

    def stop(self, jid):
        """A job ended by the person: its sessions are stopped, what is merged stays on the team's branch."""
        j = self.job(jid)
        if not j or j['state'] not in LIVE:
            return False
        self._end(jid, 'stopped', 'stopped by the person')
        return True

    def merge(self, jid):
        """What a team did, brought into the branch the job began from, at the person's word: (True, '') or (False, why
        not). Only the commit this module brought the team's branch to (what was committed there afterwards is not
        checked work); only forward; only while the main checkout is on that branch, with nothing uncommitted; and
        never over a file of the person's that git ignores."""
        j = self.job(jid)
        if not j or j['state'] != 'done' or j['merged']:
            return False, 'state'
        repo = j['repo']
        code, cur = self.git(repo, 'symbolic-ref', '--short', '-q', 'HEAD')
        if code or cur != j['onto']:
            return False, 'branch'
        if self.git(repo, 'status', '--porcelain', '--untracked-files=no')[1].strip():
            return False, 'dirty'
        if self.git(repo, 'merge-base', '--is-ancestor', 'HEAD', j['tip'])[0]:
            return False, 'moved'
        code, out = self.git(repo, 'merge', '--ff-only', '--no-overwrite-ignore', j['tip'])
        if code:
            return False, clip(out, 300)
        with self.book.tx() as c:
            c.execute('UPDATE jobs SET merged = ?, at = ? WHERE id = ?', (cur, time.time(), jid))
            self.log(c, jid, 'merged into ' + cur)
        return True, ''

    def clear(self, jid):
        """A job that is over tidied away: its sessions ended, its own worktrees removed, its pieces' branches deleted
        (the team's branch too once its work is in the branch it began from). Its record stays."""
        j = self.job(jid)
        if not j or j['state'] in LIVE:
            return False
        for sid in self.sessions(jid):
            self._rest(sid)
        for p in j['pieces']:
            if p['branch']:
                self._drop(j, p['wt'], p['branch'], with_branch=True)
        for name in [f"{j['branch']}-plan"] + [f"{j['branch']}-accept{r}" for r in range(j['round'] + 1)]:
            self._drop(j, self._path(j, name), name, with_branch=True)
        self._drop(j, self._path(j, j['branch']), j['branch'])
        if j['merged'] and not os.path.lexists(self._path(j, j['branch'])):
            self.git(j['repo'], 'branch', '-d', j['branch'])
        return True
