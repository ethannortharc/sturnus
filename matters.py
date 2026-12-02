"""Sturnus — what the work is organised by: matters, and the ties that lead from one thing to the next.

Sessions come and go; what the person thinks in is the matters they are for. This module keeps that structure beside
the record of the sessions (kept.py, the same file) and answers what the desk, a matter's page and its board show.

Fifteen concepts in four layers (see CONCEPTS), each kept in one place only: what shows it elsewhere points there.
Nine ties between them (see TIES), each saying how it is known:

  counted  read off the record by a rule; the same every time, and made again whenever asked
  judged   a model's reading; shown as such, and the person can overturn it
  said     the person's own word; nothing made later overturns it

The originals (what was said, the steps, the commits) are never changed here. Everything this module adds is either an
index that can be made again from them (went), or the person's own (a matter's name, place and merging, where a word
of theirs belongs when they said so, the ideas they threw in).

A matter is, by counting alone: a git repository their words led to work in (kind 'repo'), or a session whose words
led to work in none (kind 'talk': a purchase compared, a question looked into). One the person made is 'hand'.
A word of theirs goes to a matter by the first of these that holds (how):

  said    they put it there
  steps   the steps of its turn touched files of that repository (the one touched most)
  carry   the word before it in the same session went there, and this turn touched no repository
  home    the session was opened inside that repository
  lead    the first repository the session went on to work in
  talk    the session never touched one: the session itself is the matter
"""
import fcntl
import hashlib
import json
import os
import re
import subprocess
import threading
import time
from collections import Counter
from datetime import datetime, time as clock, timedelta

SCHEMA = '''
CREATE TABLE IF NOT EXISTS matters (id TEXT PRIMARY KEY, kind TEXT NOT NULL, key TEXT NOT NULL, title TEXT NOT NULL DEFAULT '',
    titled INTEGER NOT NULL DEFAULT 0, pos INTEGER NOT NULL DEFAULT 0, made REAL NOT NULL, into_ TEXT, hidden REAL);
CREATE UNIQUE INDEX IF NOT EXISTS matters_key ON matters (kind, key);
CREATE TABLE IF NOT EXISTS went (kept TEXT NOT NULL, seg INTEGER NOT NULL, n INTEGER NOT NULL, matter TEXT NOT NULL DEFAULT '', how TEXT NOT NULL,
    why TEXT NOT NULL DEFAULT '', at REAL, PRIMARY KEY (kept, seg, n));
CREATE INDEX IF NOT EXISTS went_matter ON went (matter, at);
CREATE INDEX IF NOT EXISTS went_at ON went (at);
CREATE TABLE IF NOT EXISTS went_seen (kept TEXT PRIMARY KEY, mark TEXT NOT NULL, at REAL NOT NULL);
CREATE TABLE IF NOT EXISTS ideas (id TEXT PRIMARY KEY, text TEXT NOT NULL, at REAL NOT NULL, matter TEXT NOT NULL DEFAULT '', how TEXT NOT NULL DEFAULT '',
    state TEXT NOT NULL DEFAULT 'open', used TEXT NOT NULL DEFAULT '', closed REAL);
'''
COUNTED = ('steps', 'carry', 'home', 'lead', 'talk', 'named')
STAGES = ('idea', 'wait', 'doing', 'done', 'out')  # (not begun, waiting, under way, done and not released, released)
DAY_AT = 4          # (a day begins at 04:00, as the reports have it: work past midnight belongs to the evening before)
ACTIVE = 7 * 86400  # (a matter with nothing said or done for this long is folded away on the desk)
WALK_REST = 25      # (a session whose record grew is gone through again after this many times what the last going-through took, 30 s at most)
# (what a path in a step ends at; the paths looked for begin at the home folder or at a workspace's folder: Roots.paths)
PATH_END = r'''/[^\s'"`()<>|;&,*?\\$]+'''
TEMP = ('/tmp/', '/private/tmp/', '/private/var/', '/var/folders/', '/var/tmp/')
IDEA_MAX = 20000   # (characters of one thing thrown in: a longer one is refused whole, never cut)
# (a step that names a file by a path from where the session works: the file tools, and a patch's file lines)
REL = re.compile(r'''(?:Read|Edit|Write|MultiEdit|NotebookEdit|StrReplace|Glob|LS)\((?![/~])([^\s()'"`<>|;&,*?\\$]+)''')
PATCH = re.compile(r'\*\*\* (?:Update|Add|Delete) File: (?![/~])(\S+)')

# The concepts: (id, layer, where it is kept). The page words them; the counts are read live (model()).
CONCEPTS = [
    ('word', 'yours', 'said (who = user): each word of the person, as said'),
    ('rule', 'yours', 'tasks.decisions: what was decided, by whom, with the task it belongs to'),
    ('idea', 'yours', 'ideas: what was thrown in and is no matter yet'),
    ('check', 'yours', 'meta check:*: where the person\'s picture and the record differed'),
    ('scope', 'shape', 'spaces + places: a workspace and its folders'),
    ('matter', 'shape', 'matters: a piece of work with an aim and a state, at a fixed place'),
    ('part', 'shape', 'tasks, and a repository\'s tags and commits: a step on a matter\'s way, in one of five stages'),
    ('brief', 'shape', 'computed from matters, parts and rules; never kept'),
    ('session', 'raw', 'kept + segs: an agent\'s stretch of work'),
    ('turn', 'raw', 'said: a word of the person up to its answer'),
    ('step', 'raw', 'said (who = tool): each tool used, each command run'),
    ('made', 'raw', 'the repository: commits, tags; a task\'s results'),
    ('review', 'own', 'reviews: the day, the week, the month, the year'),
    ('card', 'own', 'the page\'s templates: one way to show each concept'),
    ('skill', 'own', 'the agents\' skills and tools, where they keep them'),
]
# The nine ties: (from, verb, to, how it is known, where it is kept).
TIES = [
    ('word', 'went', 'matter', 'counted', 'went'),
    ('word', 'became', 'rule', 'judged', 'tasks.decisions (by = user)'),
    ('rule', 'covers', 'scope', 'counted', 'tasks.scope'),
    ('matter', 'has', 'part', 'counted', 'tasks.scope; the repository\'s tags'),
    ('part', 'done_by', 'session', 'counted', 'task_sessions'),
    ('session', 'holds', 'turn', 'counted', 'said.kept'),
    ('turn', 'holds', 'step', 'counted', 'said (seg, n)'),
    ('turn', 'made', 'made', 'counted', 'the repository\'s log'),
    ('session', 'changed', 'scope', 'counted', 'went (steps)'),
]


def day_start(now):
    """When the day NOW is in began: 04:00 by the clock on the wall, also on the day the clocks are put forward or back."""
    d = datetime.fromtimestamp(now)
    day = d.date() if d.hour >= DAY_AT else d.date() - timedelta(days=1)
    return datetime.combine(day, clock(DAY_AT)).timestamp()


def fp(text):
    """A word by what it says: what a placing of the person's is kept by, since a word's number changes when its
    conversation is read again from further back."""
    return hashlib.sha1(str(text or '').encode()).hexdigest()[:16]


def clip(s, n):
    s = ' '.join(str(s or '').split())
    return s if len(s) <= n else s[:n - 1] + '…'


class Roots:
    """Which repository a path is in: its main checkout's folder, found by walking up (a worktree leads to the checkout
    it belongs to; a repository inside another one's tree, as a build's own, to the outer one, unless that is a
    workspace's folder). None for what is no project of the person's: anything outside the home folder and the
    workspaces' folders, temporary folders, the home folder itself, and anything under a dot folder of it (an agent's
    own files, an installed copy)."""

    def __init__(self, home=None, places=()):
        self.home = os.path.realpath(home or os.path.expanduser('~'))
        self.cache, self.at = {}, time.time()
        self.place(places)

    def place(self, places):
        """The workspaces' folders, as the record has them: with the home folder, where a project of the person's can be."""
        places = sorted({os.path.normpath(p) for p in places})
        if places != getattr(self, 'places', None):
            self.places, self.cache = places, {}
            heads = sorted({self.home, *places}, key=len, reverse=True)
            self.paths = re.compile(r'(?<![\w/~.-])(?:~|' + '|'.join(re.escape(h) for h in heads) + ')' + PATH_END)

    @staticmethod
    def true(p):
        """A folder's path as the disk spells it: on a disk that ignores case, the same folder has one name."""
        if not hasattr(fcntl, 'F_GETPATH'):
            return p
        try:
            fd = os.open(p, os.O_RDONLY | os.O_NONBLOCK | getattr(os, 'O_DIRECTORY', 0))  # (a folder, or nothing: what is named may be anything)
        except OSError:
            return p
        try:
            return fcntl.fcntl(fd, fcntl.F_GETPATH, bytes(1024)).split(b'\0', 1)[0].decode() or p
        except (OSError, UnicodeDecodeError):
            return p
        finally:
            os.close(fd)

    def _top(self, d):
        """The checkout a folder with a .git in it stands for."""
        g = os.path.join(d, '.git')
        if os.path.isdir(g):
            return d
        if os.path.isfile(g):  # (a worktree, or a submodule: the checkout its git folder is in)
            try:
                with open(g) as f:
                    m = re.match(r'gitdir:\s*(.+)', f.read(600))
            except OSError:
                m = None
            if m:
                # (what the file names is believed only when it is there, inside a checkout's own .git, and — a
                # worktree's — names this folder back: a file left behind, or written by anyone, claims nothing)
                meta = os.path.normpath(os.path.join(d, m.group(1).strip()))
                i, ok = meta.find('/.git/'), os.path.isdir(meta)
                back = os.path.join(meta, 'gitdir')
                if ok and os.path.isfile(back):
                    try:
                        with open(back) as f:
                            ok = os.path.realpath(f.read(600).strip()) == os.path.realpath(g)
                    except OSError:
                        ok = False
                if ok and i > 0 and os.path.isdir(meta[:i + 5]):
                    return meta[:i]
            return d
        return None

    def of(self, p):
        if not p:
            return None
        if time.time() - self.at > 600:  # (a repository made since is found at the next look)
            self.cache, self.at = {}, time.time()
        p = os.path.normpath(os.path.join(self.home, p[2:]) if p.startswith('~/') else self.home if p == '~' else p)
        d, seen, r = p, [], None
        while d and d != '/':
            if d in self.cache:
                r = self.cache[d]
                break
            seen.append(d)
            r = self._top(d)
            if r is not None:
                break
            d = os.path.dirname(d)
        if r is not None and seen:  # (found just now, not remembered: is it inside another repository's tree?)
            up = os.path.dirname(r)
            while up and up != '/' and (up + '/').startswith(self.home + '/') and up != self.home:
                out = self._top(up)
                if out is not None and os.path.normpath(up) not in self.places:
                    r = out
                up = os.path.dirname(up)
            r = self.true(r) if self.mine(r) else None
        for x in seen:
            self.cache[x] = r
        return r

    def mine(self, root):
        r = os.path.realpath(root)
        if r == self.home or any((r + '/').startswith(t) for t in TEMP):
            return False
        if (r + '/').startswith(self.home + '/'):
            return not any(x.startswith('.') for x in os.path.relpath(r, self.home).split('/'))
        return any((r + '/').startswith(os.path.realpath(p) + '/') for p in self.places)

    def in_text(self, text, folder=''):
        """The repositories the paths in a text lead to, one for each path. With FOLDER (where the session works): also
        the files a step names by a path from there."""
        out = []
        for m in self.paths.finditer(text or ''):
            r = self.of(m.group(0).rstrip('.:'))
            if r:
                out.append(r)
        if folder and text:
            m = REL.match(text)
            for name in ([m.group(1)] if m else []) + PATCH.findall(text):
                r = self.of(os.path.join(folder, name))
                if r:
                    out.append(r)
        return out


def git(cwd, *args, timeout=6):
    try:
        r = subprocess.run(['git', '-C', cwd, *args], capture_output=True, text=True, timeout=timeout,
                           env={**os.environ, 'GIT_OPTIONAL_LOCKS': '0', 'LC_ALL': 'C'})
    except (OSError, subprocess.SubprocessError):
        return None
    return r.stdout.strip() if r.returncode == 0 else None


# (a tag or a branch as git is handed it: one that begins with a letter or a digit. A name can be anything a clone
# brings — `--output=/some/file` is a valid tag — and git would take that one for an option)
REF = re.compile(r'[A-Za-z0-9][\w.+/@-]{0,119}')


class Repo:
    """What a repository itself says of its way: its releases (tags), and what is done and not released (the commits
    of its main branch since the last tag on it). Read at most once in two minutes for each. Names go to git in full
    (refs/tags/…, refs/heads/…) and after --end-of-options; a tag whose name is not a plain one is left out."""

    def __init__(self, git_=git):
        self.git, self.cache = git_, {}

    def log(self, root, span, count):
        rows = (self.git(root, 'log', f'--max-count={count}', '--format=%H\x1f%h\x1f%ct\x1f%s', '--end-of-options', span) or '').splitlines()
        return [{'id': x[0], 'h': x[1], 'at': int(x[2]), 'text': x[3]} for x in (r.split('\x1f') for r in rows) if len(x) == 4 and x[2].isdigit()]

    def tags(self, root, count, merged=None):
        """A repository's tags, the newest first, by their plain names (those reachable from MERGED, when given)."""
        rows = (self.git(root, 'for-each-ref', '--sort=-creatordate', f'--count={count * 3}', '--format=%(refname)\x1f%(creatordate:unix)\x1f%(subject)',
                         *([f'--merged={merged}'] if merged else []), 'refs/tags') or '').splitlines()
        out = []
        for r in rows:
            x = r.split('\x1f')  # (the name in full: a short one is spelled another way when a branch has the same)
            if len(x) == 3 and x[1].isdigit() and x[0].startswith('refs/tags/') and REF.fullmatch(x[0][10:]) and len(out) < count:
                out.append({'name': x[0][10:], 'at': int(x[1]), 'text': x[2]})
        return out

    def of(self, root, now=None):
        now = now or time.time()
        hit = self.cache.get(root)
        if hit and now - hit[0] < 120:
            return hit[1]
        out = {'tags': [], 'ahead': [], 'branch': '', 'since': '', 'since_at': 0, 'there': os.path.isdir(root)}
        if out['there']:
            main = next((b for b in ('main', 'master') if self.git(root, 'rev-parse', '--verify', '-q', f'refs/heads/{b}')), None) \
                or self.git(root, 'symbolic-ref', '--short', '-q', 'HEAD') or ''
            main = main if REF.fullmatch(main) else ''
            out['branch'], out['tags'] = main, self.tags(root, 6)
            if main and out['tags']:  # (the release the main branch stands on, however many tags were made elsewhere since: what came after it is not released)
                last = next(iter(self.tags(root, 1, f'refs/heads/{main}')), None)
                if last:
                    out['since'], out['since_at'] = last['name'], last['at']
                    out['ahead'] = self.log(root, f'refs/tags/{last["name"]}..refs/heads/{main}', 40)
        self.cache[root] = (now, out)
        return out

    def release(self, root, tag):
        """What a release added: the commits from the tag before it up to it; (the tag before, the commits)."""
        prev = self.git(root, 'describe', '--tags', '--abbrev=0', '--end-of-options', f'refs/tags/{tag}^') or ''
        prev = prev if REF.fullmatch(prev) else ''
        return prev, self.log(root, f'refs/tags/{prev}..refs/tags/{tag}' if prev else f'refs/tags/{tag}', 60)

    def show(self, root, h):
        """A commit as the page shows it: its message and the files it changed. Named by its whole hash and nothing
        else: a shorter one could be the name of a tag."""
        if not re.fullmatch(r'[0-9a-f]{40}|[0-9a-f]{64}', h or ''):
            return None
        head = self.git(root, 'show', '--no-patch', '--format=%h\x1f%ct\x1f%an\x1f%s\x1f%b', '--end-of-options', h + '^{commit}')
        if head is None:
            return None
        x = head.split('\x1f')
        files = []
        for r in (self.git(root, 'show', '--numstat', '--format=', '--end-of-options', h + '^{commit}') or '').splitlines()[:200]:
            f = r.split('\t')
            if len(f) == 3:
                files.append({'add': int(f[0]) if f[0].isdigit() else None, 'del': int(f[1]) if f[1].isdigit() else None, 'path': f[2]})
        return {'id': h, 'h': x[0], 'at': int(x[1]) if x[1].isdigit() else None, 'by': x[2], 'text': x[3], 'body': x[4].strip()[:4000] if len(x) > 4 else '', 'files': files}


class Matters:
    def __init__(self, book, roots=None, repo=None, key_of=None):
        self.book, self.roots, self.repo = book, roots or Roots(), repo or Repo()
        self.key_of = key_of or (lambda root: 'p-' + hashlib.sha1(os.path.realpath(os.path.join(root, '.git')).encode()).hexdigest()[:12])
        self.walked = {}  # (kept id -> (when its words were last gone through, how long that took))
        self.busy = threading.Lock()
        with book.tx() as c:
            for s in SCHEMA.split(';'):
                if s.strip():
                    c.execute(s)

    # ---------- the index: where each word went ----------

    @staticmethod
    def mid(kind, key):
        return 'm-' + hashlib.sha1(f'{kind}\x1f{key}'.encode()).hexdigest()[:10]

    def _matter(self, c, kind, key, title, at):
        """The matter of a repository or of a session, made the first time a word leads to it: at the end of the row,
        where it stays."""
        mid = self.mid(kind, key)
        if not c.execute('SELECT 1 FROM matters WHERE id = ?', (mid,)).fetchone():
            pos = (c.execute('SELECT MAX(pos) m FROM matters').fetchone()['m'] or 0) + 1
            c.execute('INSERT OR IGNORE INTO matters (id, kind, key, title, pos, made) VALUES (?, ?, ?, ?, ?, ?)', (mid, kind, key, title, pos, at or time.time()))
        return mid

    @staticmethod
    def temp(folder):
        return any((os.path.normpath(folder or '') + '/').startswith(t) for t in TEMP)

    def _trace(self, k):
        """Go through one session's words and say where each went: [(seg, n, at, target, how, why)], target ('r', a
        repository) or ('t', the session itself) or ('m', a matter the person named) or None (a trial). Only reads,
        and holds nothing of the record while it works: a long session takes a moment. A placing of the person's is
        kept by what the word says and when (why holds that), so it stays with its word when the conversation is read
        again from further back and every number in it changes; and the words after it follow it as they would follow
        a counted one."""
        kid, folder = k['id'], k['folder'] or ''
        temp = self.temp(folder)
        with self.book.read() as c:  # (read whole and let go of: the deck writes to this file meanwhile, and would wait)
            placed = c.execute("SELECT seg, n, matter, why, at FROM went WHERE kept = ? AND how = 'said' ORDER BY seg, n", (kid,)).fetchall()
            lines = c.execute("SELECT seg, n, who, text, at FROM said WHERE kept = ? AND who IN ('user', 'tool') ORDER BY seg, n", (kid,)).fetchall()
        turns, at = [], k.get('made') or 0
        for r in lines:
            if r['who'] == 'user':
                at = r['at'] or at  # (a word with no time of its own, as Cursor's have: that of the word before it)
                turns.append({'seg': r['seg'], 'n': r['n'], 'at': at, 'said_at': r['at'], 'fp': fp(r['text']), 'hits': Counter()})
                for root in self.roots.in_text(r['text']):
                    turns[-1]['hits'][root] += 3
            elif turns:
                for root in self.roots.in_text(r['text'], '' if temp else folder):
                    turns[-1]['hits'][root] += 1
        said, taken = {}, set()
        for p in placed:  # (each placing finds its word again: at its number if that still says the same, else by what it says and when)
            same = lambda t: t['fp'] == p['why'] and (p['at'] is None or t['said_at'] is None or abs((t['said_at'] or 0) - p['at']) < 1)
            t = next((t for t in turns if (t['seg'], t['n']) == (p['seg'], p['n']) and (not p['why'] or same(t))), None) \
                or (p['why'] and next((t for t in turns if (t['seg'], t['n']) not in taken and same(t)), None)) or None
            if t:
                taken.add((t['seg'], t['n']))
                said[(t['seg'], t['n'])] = p['matter']
        home = None if temp else self.roots.of(folder)
        first = next((t['hits'].most_common(1)[0][0] for t in turns if t['hits']), None)
        last, rows = None, []
        for t in turns:
            seg, n, at, hits = t['seg'], t['n'], t['at'], t['hits']
            if (seg, n) in said:
                last = ('m', said[(seg, n)])
                rows.append((seg, n, at, last, 'said', t['fp']))
                continue
            if temp:  # (a session in a temporary folder is a trial: its words lead nowhere)
                rows.append((seg, n, at, None, 'none', ''))
                continue
            if hits:
                tgt, how, why = ('r', hits.most_common(1)[0][0]), 'steps', json.dumps({os.path.basename(p): v for p, v in hits.most_common(3)}, ensure_ascii=False)
            elif last:
                tgt, how, why = last, 'carry', ''
            elif home:
                tgt, how, why = ('r', home), 'home', ''
            elif first:
                tgt, how, why = ('r', first), 'lead', ''
            else:
                tgt, how, why = ('t', kid), 'talk', ''
            last = tgt
            rows.append((seg, n, at, tgt, how, why))
        return rows

    def _walk(self, c, k, traced):
        """Write down where a session's words went, as traced, in place of what was there: the matters they lead to
        are made here when new."""
        kid, mids, rows = k['id'], {}, []
        for seg, n, at, tgt, how, why in traced:
            if tgt is not None and tgt not in mids:
                mids[tgt] = tgt[1] if tgt[0] == 'm' else self._matter(c, 'repo', tgt[1], os.path.basename(tgt[1]), at) if tgt[0] == 'r' else self._matter(c, 'talk', kid, '', at)
            rows.append((kid, seg, n, mids[tgt] if tgt is not None else '', how, why, at))
        c.execute('DELETE FROM went WHERE kept = ?', (kid,))
        c.executemany('INSERT OR REPLACE INTO went (kept, seg, n, matter, how, why, at) VALUES (?, ?, ?, ?, ?, ?, ?)', rows)

    def index(self, force=False, now=None, wait=False, eager=False):
        """Bring the index up to what was said: the sessions whose record changed since they were last gone through.
        Returns how many were gone through. One at a time: a second caller meanwhile takes what is there, unless it
        WAITs. EAGER: also those gone through a moment ago (before words are sent somewhere by what the index says)."""
        now, n = now or time.time(), 0
        if not self.busy.acquire(blocking=force or wait):
            return 0
        try:
            self.roots.place(p['path'] for sp in self.book.spaces() for p in sp['places'])
            with self.book.read() as c:
                marks = {r['kept']: f"{r['m']}:{r['c']}" for r in c.execute('SELECT kept, MAX(seg * 1000000 + n) m, COUNT(*) c FROM said GROUP BY kept')}
                seen = {r['kept']: r['mark'] for r in c.execute('SELECT kept, mark FROM went_seen')}
                kept = {r['id']: dict(r) for r in c.execute('SELECT id, folder, title, made FROM kept')}
            rested = lambda k: time.time() - self.walked[k][0] >= min(30, self.walked[k][1] * WALK_REST) if k in self.walked else True
            todo = [k for k in marks if k in kept and (force or (seen.get(k) != marks[k] and (eager or rested(k))))]
            for kid in sorted(todo, key=lambda k: kept[k]['made']):  # (the oldest first: matters take their places in the order they began)
                t = time.time()
                traced = self._trace(kept[kid])
                with self.book.tx() as c:
                    self._walk(c, kept[kid], traced)
                    c.execute('INSERT OR REPLACE INTO went_seen (kept, mark, at) VALUES (?, ?, ?)', (kid, marks[kid], now))
                self.walked[kid] = (time.time(), time.time() - t)
                n += 1
            gone = [k for k in seen if k not in kept]
            if gone:
                with self.book.tx() as c:
                    for kid in gone:  # (a session dropped from the record: nothing of it is left to point at)
                        c.execute('DELETE FROM went WHERE kept = ?', (kid,))
                        c.execute('DELETE FROM went_seen WHERE kept = ?', (kid,))
        finally:
            self.busy.release()
        return n

    # ---------- the person's own changes ----------

    def real(self, rows, mid):
        """The matter a matter was merged into, in the end."""
        seen = set()
        while mid in rows and rows[mid]['into_'] and mid not in seen:
            seen.add(mid)
            mid = rows[mid]['into_']
        return mid

    def rows(self, c=None):
        if c is None:
            with self.book.read() as c:
                return self.rows(c)
        return {r['id']: dict(r) for r in c.execute('SELECT * FROM matters')}

    def set(self, mid, title=None, hidden=None, into=None, before=None):
        """Rename a matter, put it away or bring it back, merge it into another (into: '' takes it out again), or move it
        to stand before another. All of what is asked, or none of it."""
        with self.book.tx() as c:
            rows = self.rows(c)
            if mid not in rows:
                return False
            if into:  # (not into itself, and not into one that is, by any number of steps, merged into it)
                at, seen = into, set()
                while at in rows and at not in seen and at != mid:
                    seen.add(at)
                    at = rows[at]['into_']
                if into not in rows or at == mid:
                    return False
            if title is not None:
                t = clip(title, 80)
                c.execute('UPDATE matters SET title = ?, titled = ? WHERE id = ?', (t, 1 if t else 0, mid))
            if hidden is not None:
                c.execute('UPDATE matters SET hidden = ? WHERE id = ?', (time.time() if hidden else None, mid))
            if into is not None:
                c.execute('UPDATE matters SET into_ = ? WHERE id = ?', (into or None, mid))
            if before is not None and before in rows and before != mid:
                at = rows[before]['pos']
                c.execute('UPDATE matters SET pos = pos + 1 WHERE pos >= ?', (at,))
                c.execute('UPDATE matters SET pos = ? WHERE id = ?', (at, mid))
        return True

    def add(self, title, now=None):
        """A matter the person names themselves."""
        now = now or time.time()
        with self.book.tx() as c:
            return self._matter(c, 'hand', f'{now:.3f}', clip(title, 80), now) if clip(title, 80) else None

    def move(self, kept, seg, n, mid):
        """The person says where a word of theirs belongs (mid '': back to what counting says). The words after it in the
        session that only followed it go with it: the session is gone through again here and now, and no other
        going-through runs meanwhile (one that had read the old placing would write it back)."""
        with self.busy:
            with self.book.tx() as c:
                w = c.execute("SELECT at, text FROM said WHERE kept = ? AND seg = ? AND n = ? AND who = 'user'", (kept, seg, n)).fetchone()
                k = c.execute('SELECT id, folder, title, made FROM kept WHERE id = ?', (kept,)).fetchone()
                if not w or not k or (mid and not c.execute('SELECT 1 FROM matters WHERE id = ?', (mid,)).fetchone()):
                    return False
                if mid:  # (kept by what the word says and when: its number is only where it stands now)
                    c.execute("INSERT OR REPLACE INTO went (kept, seg, n, matter, how, why, at) VALUES (?, ?, ?, ?, 'said', ?, ?)", (kept, seg, n, mid, fp(w['text']), w['at']))
                else:
                    c.execute('DELETE FROM went WHERE kept = ? AND seg = ? AND n = ?', (kept, seg, n))
                c.execute('DELETE FROM went_seen WHERE kept = ?', (kept,))
            self.roots.place(p['path'] for sp in self.book.spaces() for p in sp['places'])
            traced = self._trace(dict(k))
            with self.book.tx() as c:
                self._walk(c, dict(k), traced)  # (its mark is left unset: the next look goes through it once more, with whatever was said since)
        self.walked.pop(kept, None)
        return True

    def idea_add(self, text, matter='', how='', now=None):
        """Something thrown in: kept as said, whole (one too long is refused: ValueError), with the matter it names if
        it names one."""
        text = str(text or '').strip()
        if not text:
            return None
        if len(text) > IDEA_MAX:
            raise ValueError('long')
        now = now or time.time()
        iid = 'i-' + hashlib.sha1(f'{now}\x1f{text}'.encode()).hexdigest()[:10]
        with self.book.tx() as c:
            if matter and not c.execute('SELECT 1 FROM matters WHERE id = ?', (matter,)).fetchone():
                matter, how = '', ''
            c.execute('INSERT OR IGNORE INTO ideas (id, text, at, matter, how) VALUES (?, ?, ?, ?, ?)', (iid, text, now, matter, how if matter else ''))
        return iid

    def idea_set(self, iid, state=None, matter=None, used=None):
        """An idea's fate: used (with what it became), dropped, open again; or the matter it belongs to."""
        with self.book.tx() as c:
            if not c.execute('SELECT 1 FROM ideas WHERE id = ?', (iid,)).fetchone():
                return False
            if state in ('open', 'used', 'dropped'):
                c.execute('UPDATE ideas SET state = ?, closed = ? WHERE id = ?', (state, None if state == 'open' else time.time(), iid))
            if used is not None:
                c.execute('UPDATE ideas SET used = ? WHERE id = ?', (clip(used, 200), iid))
            if matter is not None and (not matter or c.execute('SELECT 1 FROM matters WHERE id = ?', (matter,)).fetchone()):
                c.execute("UPDATE ideas SET matter = ?, how = ? WHERE id = ?", (matter, 'said' if matter else '', iid))
        return True

    def ideas(self, state='open', limit=200):
        with self.book.read() as c:
            q = 'SELECT * FROM ideas' + (' WHERE state = ?' if state else '') + ' ORDER BY at DESC LIMIT ?'
            return [dict(r) for r in c.execute(q, (state, limit) if state else (limit,))]

    def named(self, text, rows=None):
        """The one matter a text names by its title, or None: none named, or more than one."""
        rows = rows if rows is not None else self.rows()
        low, hits = str(text or '').lower(), set()
        for m in rows.values():
            t = (m['title'] or '').lower()
            if m['hidden'] or len(t) < 3:
                continue
            if re.search(r'(?<![a-z0-9_-])' + re.escape(t) + r'(?![a-z0-9_-])', low) if t.isascii() else t in low:
                hits.add(self.real(rows, m['id']))
        return hits.pop() if len(hits) == 1 else None

    # ---------- what is read ----------

    def _titles(self, c, rows):
        """Each matter's name: the person's, else its repository's folder, else its session's title."""
        kept = {r['id']: r['title'] for r in c.execute('SELECT id, title FROM kept')}
        for m in rows.values():
            if not m['title'] and m['kind'] == 'talk':
                m['title'] = kept.get(m['key']) or ''
        return rows

    def _titles_now(self):
        with self.book.read() as c:
            return sorted(self._titles(c, self.rows(c)).values(), key=lambda m: m['pos'])

    def _scope(self, spaces, m, kept):
        """The workspace a matter is in: the one whose folder holds its repository, or its session's."""
        if m['kind'] == 'repo':
            best = ('', None)
            for sp in spaces:
                for p in sp['places']:
                    # (a workspace kept in …/game/workspace is what …/game is for: a repository beside it is its too)
                    base = p['path'].rstrip('/')
                    base = os.path.dirname(base) if os.path.basename(base).lower() == 'workspace' and os.path.dirname(base) not in ('/', self.roots.home) else base
                    if (m['key'] + '/').startswith(base + '/') and len(base) > len(best[0]):
                        best = (base, sp['id'])
            return best[1]
        return (kept.get(m['key']) or {}).get('space') if m['kind'] == 'talk' else None

    def gather(self, now=None, fresh=False):
        """Everything counted that the views are made of, in one reading: the matters with their names and workspaces,
        each session's matter (that of its last word), and each matter's words (how many, the last one's time).
        FRESH: with everything said up to now gone through first, whatever that takes."""
        now = now or time.time()
        self.index(now=now, wait=fresh, eager=fresh)
        spaces = self.book.spaces()
        with self.book.read() as c:
            rows = self._titles(c, self.rows(c))
            kept = {r['id']: dict(r) for r in c.execute('SELECT id, title, space, folder, kind, name, made, at, archived, state FROM kept')}
            at_of = {}
            # (one MAX and no other aggregate: SQLite then takes the other columns from the row that holds it)
            for r in c.execute("SELECT kept, matter, MAX(seg * 1000000 + n) m FROM went WHERE matter != '' GROUP BY kept"):
                at_of[r['kept']] = self.real(rows, r['matter'])
            spoke = {r['kept'] for r in c.execute('SELECT DISTINCT kept FROM went')}
            tally = {}
            for r in c.execute("SELECT matter, COUNT(*) n, MAX(at) at, MIN(at) since FROM went WHERE matter != '' GROUP BY matter"):
                t = tally.setdefault(self.real(rows, r['matter']), {'n': 0, 'at': 0, 'since': r['since'] or 0})
                t['n'], t['at'], t['since'] = t['n'] + r['n'], max(t['at'], r['at'] or 0), min(t['since'] or r['since'] or 0, r['since'] or 0)
            # (the last thing the person said in each: in the order said, so that of two in one second the later one is it)
            for r in c.execute("SELECT w.matter, s.text FROM went w JOIN said s ON s.kept = w.kept AND s.seg = w.seg AND s.n = w.n WHERE w.matter != '' ORDER BY w.at, w.kept, w.seg, w.n"):
                t = tally.get(self.real(rows, r['matter']))
                if t:
                    t['last'] = r['text']
        for kid, k in kept.items():
            # (a session nothing was said in yet: the repository it was opened in, when that is a matter. Not one whose
            # words lead nowhere, a trial in a temporary folder: it works on no matter)
            if kid not in at_of and kid not in spoke and not self.temp(k['folder']):
                root = self.roots.of(k['folder'])
                mid = root and self.mid('repo', root)
                if mid in rows:
                    at_of[kid] = self.real(rows, mid)
        for m in rows.values():
            m['space'] = self._scope(spaces, m, kept)
        return {'rows': rows, 'kept': kept, 'of': at_of, 'tally': tally, 'spaces': spaces, 'now': now}

    @staticmethod
    def stand(sts):
        """How a matter stands, from how its sessions stand: stopped at the person, moving, just done, still."""
        return 'you' if 'prompt' in sts else 'go' if 'working' in sts else 'done' if 'unseen' in sts else 'idle'

    def parts(self, m, tasks, now=None):
        """A matter's way: its parts, each in one of five stages. Counted: the tasks kept for its repository (their status),
        its releases (tags) and what is done and not released (commits since the last tag). A task done before the
        last release went out with it; so did one done after it while no commit has been made since (it was closed
        once the release was out). A repository that never had a release only has what is done."""
        out, repo = [], None
        if m['kind'] == 'repo':
            repo = self.repo.of(m['key'], now)
            scope = self.key_of(m['key'])
            mine = [t for t in tasks if t.get('scope') == scope]
        else:
            mine = []
        # (what is done is not released only while the repository has commits since its last release)
        last = (repo['since_at'] or repo['tags'][0]['at']) if repo and repo['tags'] else 0
        unreleased = bool(repo and repo['since'] and repo['ahead'])
        for t in mine:
            st = t.get('status')
            if st == 'dropped' or t.get('archived') and st not in ('done',):
                continue
            stage = {'backlog': 'idea', 'todo': 'wait', 'waiting': 'wait', 'doing': 'doing'}.get(st) or ('done' if not last or (unreleased and (t.get('closed') or 0) > last) else 'out')
            out.append({'id': 't:' + t['id'], 'kind': 'task', 'stage': stage, 'title': t['title'], 'now': t.get('now') or '', 'next': t.get('next') or '',
                        'at': t.get('at'), 'made': t.get('made'), 'closed': t.get('closed'), 'nd': len(t.get('decisions') or []), 'nr': len(t.get('results') or []),
                        'sessions': [x.get('name') for x in t.get('sessions') or []]})
        if repo:
            for g in repo['tags'][:3]:
                out.append({'id': 'g:' + g['name'], 'kind': 'tag', 'stage': 'out', 'title': g['name'], 'now': g['text'], 'at': g['at']})
            if repo['ahead'] and repo['since']:
                out.append({'id': 'a:' + repo['since'], 'kind': 'ahead', 'stage': 'done', 'title': '', 'n': len(repo['ahead']), 'since': repo['since'],
                            'now': repo['ahead'][0]['text'], 'at': repo['ahead'][0]['at']})
        return out, repo

    def desk(self, live, tasks, now=None):
        """The desk: how things stand now, every matter at its place, and what the person said today with what became
        of each word. LIVE: {kept id: {st: working | prompt | unseen | idle | stopped, line, at, ask}} as the deck sees
        the sessions; TASKS: the tasks as amail keeps them."""
        now = now or time.time()
        g = self.gather(now)
        rows, kept, of = g['rows'], g['kept'], g['of']
        by = {}
        for kid, mid in of.items():
            if kid in kept and not kept[kid]['archived']:
                by.setdefault(mid, []).append(kid)
        cards = []
        for m in sorted(rows.values(), key=lambda m: m['pos']):
            if m['into_'] or m['hidden']:
                continue
            ks, t = by.get(m['id'], []), g['tally'].get(m['id']) or {'n': 0, 'at': 0}
            if not ks and not t['n'] and m['kind'] != 'hand':
                continue
            lv = [(kid, live.get(kid) or {}) for kid in ks]
            st = self.stand({x.get('st') for _, x in lv})
            at = max([t['at']] + [x.get('at') or 0 for _, x in lv] + [m['made'] if m['kind'] == 'hand' else 0])
            lead = max(lv, key=lambda p: (p[1].get('st') in ('prompt', 'working', 'unseen'), p[1].get('at') or 0), default=(None, {}))
            ps, repo = self.parts(m, tasks, now) if (st != 'idle' or now - at < ACTIVE) else ([], None)
            bar = Counter(p['stage'] for p in ps if p['kind'] != 'tag')
            cards.append({'id': m['id'], 'kind': m['kind'], 'title': m['title'] or os.path.basename(m['key']), 'space': m['space'], 'st': st, 'at': at,
                          'active': st != 'idle' or now - at < ACTIVE, 'text': clip(lead[1].get('line') or '', 160), 'last': clip(t.get('last'), 160), 'lead': lead[0],
                          'words': t['n'], 'sessions': len(ks), 'bar': [[s, bar[s]] for s in STAGES if bar[s]],
                          'ships': bool(repo and repo['tags']), 'ahead': len(repo['ahead']) if repo else 0})
        since = day_start(now)
        words = self.words(since=since, limit=80, g=g, live=live)
        ideas = [i for i in self.ideas(state=None, limit=60) if i['at'] >= since]
        today = sorted(words + [{'idea': i['id'], 'text': clip(i['text'], 300), 'at': i['at'], 'matter': self.real(rows, i['matter']) if i['matter'] else '',
                                 'how': i['how'], 'st': 'idea' if i['state'] == 'open' else i['state'], 'used': i['used']} for i in ideas], key=lambda w: -(w['at'] or 0))
        # (decided without the person since yesterday: the tasks' own notes of decisions, by an agent)
        decided, scope_of = [], {self.key_of(m['key']): m['id'] for m in rows.values() if m['kind'] == 'repo'}
        for t in tasks:
            mid = scope_of.get(t.get('scope'))
            for d in t.get('decisions') or []:
                if d.get('by') != 'user' and (d.get('at') or 0) >= now - 86400 and d.get('what'):
                    decided.append({'what': clip(d['what'], 200), 'topic': clip(d.get('topic'), 40), 'why': clip(d.get('why'), 200), 'at': d.get('at'), 'task': t['id'],
                                    'matter': self.real(rows, mid) if mid else '', 'in': t.get('title') or ''})
        decided.sort(key=lambda d: -(d['at'] or 0))
        asks = [{'kept': kid, 'matter': of.get(kid, ''), 'title': kept[kid]['title'] or kept[kid]['name'], 'ask': clip((live.get(kid) or {}).get('ask'), 240)}
                for kid in kept if (live.get(kid) or {}).get('st') == 'prompt' and not kept[kid]['archived']]
        fresh = sorted(({'kept': kid, 'matter': of.get(kid, ''), 'title': kept[kid]['title'] or kept[kid]['name'], 'at': (live.get(kid) or {}).get('replied') or 0,
                         'line': clip((live.get(kid) or {}).get('line'), 200)} for kid in kept if (live.get(kid) or {}).get('st') == 'unseen' and not kept[kid]['archived']),
                       key=lambda x: -x['at'])
        with self.book.read() as c:
            spoke = c.execute("SELECT MAX(at) m FROM said WHERE who = 'user'").fetchone()['m'] or 0
        return {'now': now, 'spoke': spoke, 'cards': cards, 'today': today, 'decided': decided[:8], 'asks': asks, 'fresh': fresh[:12],
                'spaces': [{'id': sp['id'], 'name': sp['name']} for sp in g['spaces'] if not sp.get('archived')],
                'ideas': len(self.ideas(limit=500))}

    def words(self, since=0, until=None, matter=None, limit=200, g=None, live=None):
        """The person's words, the newest first, each with where it went and what became of it: st 'go' (being worked on
        now), 'done' (its turn ended on an answer; steps: with how many steps), 'cut' (work began and no answer ended
        it: broken off), 'with' (said before anything came for the word before it: taken together with the next),
        'none' (nothing came)."""
        g, live = g or self.gather(), live or {}
        rows, kept = g['rows'], g['kept']
        mine = [mid for mid in rows if self.real(rows, mid) == matter] if matter else None
        q = "SELECT w.kept, w.seg, w.n, w.matter, w.how, w.why, s.text, w.at FROM went w JOIN said s ON s.kept = w.kept AND s.seg = w.seg AND s.n = w.n WHERE w.matter != ''"
        args = []
        if since:
            q, args = q + ' AND w.at >= ?', args + [since]
        if until:
            q, args = q + ' AND w.at < ?', args + [until]
        if mine is not None:
            q, args = q + f" AND w.matter IN ({','.join('?' * len(mine))})", args + mine
        out = []
        with self.book.read() as c:
            got = c.execute(q + ' ORDER BY w.at DESC, w.kept, w.seg DESC, w.n DESC LIMIT ?', (*args, limit)).fetchall()
            for r in got:
                # (what came after it in its session, up to the next word of the person)
                nxt = c.execute("SELECT seg, n FROM said WHERE kept = ? AND who = 'user' AND (seg > ? OR (seg = ? AND n > ?)) ORDER BY seg, n LIMIT 1", (r['kept'], r['seg'], r['seg'], r['n'])).fetchone()
                end = (nxt['seg'], nxt['n']) if nxt else (10 ** 9, 0)
                span = ('kept = ? AND (seg > ? OR (seg = ? AND n > ?)) AND (seg < ? OR (seg = ? AND n < ?))', (r['kept'], r['seg'], r['seg'], r['n'], end[0], end[0], end[1]))
                t = c.execute(f"SELECT SUM(who = 'assistant') a, SUM(who = 'tool') t FROM said WHERE {span[0]}", span[1]).fetchone()
                tail = c.execute(f"SELECT who FROM said WHERE {span[0]} AND who IN ('assistant', 'tool') ORDER BY seg DESC, n DESC LIMIT 1", span[1]).fetchone()
                lv = live.get(r['kept']) or {}
                st = 'go' if not nxt and lv.get('st') in ('working', 'prompt') else 'done' if tail and tail['who'] == 'assistant' else 'cut' if tail else 'with' if nxt else 'none'
                k = kept.get(r['kept']) or {}
                out.append({'kept': r['kept'], 'seg': r['seg'], 'n': r['n'], 'text': clip(r['text'], 300), 'at': r['at'], 'matter': self.real(rows, r['matter']),
                            'how': r['how'], 'why': r['why'] if r['how'] == 'steps' else '', 'st': st, 'steps': t['t'] or 0, 'says': t['a'] or 0, 'session': k.get('title') or k.get('name') or '',
                            'last': nxt is None})
        return out

    def turn(self, kept, seg, n, limit=400):
        """The original of a turn: the person's word and everything up to their next one, as it is in the record."""
        with self.book.read() as c:
            w = c.execute("SELECT * FROM said WHERE kept = ? AND seg = ? AND n = ? AND who = 'user'", (kept, seg, n)).fetchone()
            if not w:
                return None
            nxt = c.execute("SELECT seg, n FROM said WHERE kept = ? AND who = 'user' AND (seg > ? OR (seg = ? AND n > ?)) ORDER BY seg, n LIMIT 1", (kept, seg, seg, n)).fetchone()
            end = (nxt['seg'], nxt['n']) if nxt else (10 ** 9, 0)
            rows = c.execute('SELECT who, text, at, seg, n FROM said WHERE kept = ? AND (seg > ? OR (seg = ? AND n > ?)) AND (seg < ? OR (seg = ? AND n < ?)) ORDER BY seg, n LIMIT ?',
                             (kept, seg, seg, n, end[0], end[0], end[1], limit + 1)).fetchall()
            k = c.execute('SELECT title, name, kind FROM kept WHERE id = ?', (kept,)).fetchone()
            went = c.execute('SELECT matter, how, why FROM went WHERE kept = ? AND seg = ? AND n = ?', (kept, seg, n)).fetchone()
        return {'kept': kept, 'seg': seg, 'n': n, 'text': w['text'], 'at': w['at'], 'session': (k['title'] or k['name']) if k else '', 'agent': k['kind'] if k else '',
                'went': {'matter': went['matter'], 'how': went['how'], 'why': went['why'] if went['how'] == 'steps' else ''} if went else None, 'more': len(rows) > limit,
                'items': [{'who': r['who'], 'text': r['text'] if r['who'] != 'tool' else clip(r['text'], 400), 'at': r['at']} for r in rows[:limit]]}

    def view(self, mid, live, tasks, now=None, fresh=False):
        """A matter opened: what it is, its way by stage, what is settled and what is open, the person's words in it and
        the sessions that work on it. Every row is a thread end the page can pull further (turn, part, commit)."""
        now = now or time.time()
        g = self.gather(now, fresh)
        rows = g['rows']
        mid = self.real(rows, mid)
        m = rows.get(mid)
        if not m:
            return None
        ks = [kid for kid, x in g['of'].items() if x == mid and kid in g['kept']]
        lv = {kid: live.get(kid) or {} for kid in ks}
        ps, repo = self.parts(m, tasks, now)
        scope = self.key_of(m['key']) if m['kind'] == 'repo' else None
        mine = [t for t in tasks if scope and t.get('scope') == scope]
        settled = sorted(({'what': clip(d.get('what'), 300), 'topic': clip(d.get('topic'), 40), 'why': clip(d.get('why'), 300), 'by': 'you' if d.get('by') == 'user' else 'agent',
                           'at': d.get('at'), 'task': t['id'], 'in': t.get('title') or ''} for t in mine for d in t.get('decisions') or [] if d.get('what')), key=lambda d: -(d['at'] or 0))
        t = g['tally'].get(mid) or {'n': 0, 'at': 0, 'since': 0}
        sessions = sorted(({'kept': kid, 'title': g['kept'][kid]['title'] or g['kept'][kid]['name'], 'agent': g['kept'][kid]['kind'], 'st': lv[kid].get('st') or 'stopped',
                            'at': max(g['kept'][kid]['at'] or 0, lv[kid].get('at') or 0), 'archived': bool(g['kept'][kid]['archived']), 'line': clip(lv[kid].get('line'), 200),
                            'ask': clip(lv[kid].get('ask'), 240)} for kid in ks), key=lambda s: -s['at'])
        st = self.stand({s['st'] for s in sessions if not s['archived']})
        merged = [{'id': x['id'], 'title': x['title'] or os.path.basename(x['key'])} for x in rows.values() if x['into_'] and self.real(rows, x['id']) == mid]
        return {'id': mid, 'kind': m['kind'], 'title': m['title'] or os.path.basename(m['key']), 'titled': bool(m['titled']), 'space': m['space'], 'folder': m['key'] if m['kind'] == 'repo' else '',
                'st': st, 'words': t['n'], 'since': t['since'], 'at': max([t['at']] + [s['at'] for s in sessions]), 'hidden': bool(m['hidden']), 'merged': merged,
                'parts': sorted(ps, key=lambda p: -(p.get('at') or 0)), 'ships': bool(repo and repo['tags']), 'branch': repo['branch'] if repo else '',
                'ahead': repo['ahead'] if repo else [], 'since_tag': (repo or {}).get('since') or '',
                'settled': settled[:80], 'open': [p for p in ps if p['kind'] == 'task' and p['stage'] in ('wait', 'doing')],
                'said': self.words(matter=mid, limit=40, g=g, live=live), 'sessions': sessions,
                'ideas': [i for i in self.ideas() if i['matter'] and self.real(rows, i['matter']) == mid]}

    def part(self, mid, pid, tasks, now=None):
        """A part pulled open: the words that led to it, what was made, and who worked on it. For a task: its sessions
        (those it names), the person's words in them while it was open, its results and decisions. For a release: the
        commits it added. For what is not released: the commits since the last release."""
        g = self.gather(now)
        rows = g['rows']
        m = rows.get(self.real(rows, mid))
        if not m:
            return None
        kind, _, key = pid.partition(':')
        if kind == 't':
            t = next((t for t in tasks if t['id'] == key), None)
            if not t:
                return None
            with self.book.read() as c:
                by_conv = {r['conv']: r['kept'] for r in c.execute('SELECT kept, conv FROM segs')}
                by_name = {r['name']: r['id'] for r in c.execute('SELECT id, name FROM kept ORDER BY at')}
            ks = set()
            for x in t.get('sessions') or []:
                # (a task names a session by its conversation, as 'claude:<id>'; by its name only when it knows no
                # conversation of it: a name is handed on to another session, a conversation is not)
                conv = str(x.get('sid') or '').split(':', 1)[-1]
                kid = by_conv.get(conv) if conv else by_name.get(x.get('name'))
                if kid:
                    ks.add(kid)
            lo, hi = (t.get('made') or 0) - 3600, (t.get('closed') or g['now']) + 600
            said = [w for w in self.words(since=lo, until=hi, limit=400, g=g) if w['kept'] in ks][:60]
            return {'id': pid, 'kind': 'task', 'title': t['title'], 'status': t.get('status'), 'now': t.get('now') or '', 'next': t.get('next') or '',
                    'made': t.get('made'), 'closed': t.get('closed'), 'said': said, 'results': [clip(r, 300) for r in t.get('results') or []],
                    'decisions': [{'what': clip(d.get('what'), 300), 'topic': clip(d.get('topic'), 40), 'by': 'you' if d.get('by') == 'user' else 'agent', 'at': d.get('at')} for d in t.get('decisions') or []],
                    'sessions': [{'kept': kid, 'title': g['kept'][kid]['title'] or g['kept'][kid]['name'], 'agent': g['kept'][kid]['kind']} for kid in ks if kid in g['kept']]}
        if m['kind'] != 'repo':
            return None
        repo = self.repo.of(m['key'], now)
        if kind == 'a':
            return {'id': pid, 'kind': 'ahead', 'since': repo.get('since') or '', 'commits': repo['ahead']}
        if kind == 'g':
            if key not in [t['name'] for t in repo['tags']]:  # (only a tag the repository was found to have, by a plain name)
                return None
            prev, commits = self.repo.release(m['key'], key)
            return {'id': pid, 'kind': 'tag', 'title': key, 'since': prev, 'commits': commits}
        return None

    def commit(self, mid, h):
        rows = self.rows()
        m = rows.get(self.real(rows, mid))
        return self.repo.show(m['key'], h) if m and m['kind'] == 'repo' else None

    def model(self, tasks):
        """How the back is organised, with what is in it now: the concepts and the ties, each with its count; for the
        tie from a word to a matter, how many are counted by each rule and how many the person set."""
        with self.book.read() as c:
            one = lambda q, *a: c.execute(q, a).fetchone()[0] or 0
            how = {r['how']: r['n'] for r in c.execute("SELECT how, COUNT(*) n FROM went WHERE matter != '' GROUP BY how")}
            n = {'word': one("SELECT COUNT(*) FROM said WHERE who = 'user'"), 'idea': one("SELECT COUNT(*) FROM ideas WHERE state = 'open'"),
                 'scope': one('SELECT COUNT(*) FROM spaces WHERE archived IS NULL'), 'matter': one('SELECT COUNT(*) FROM matters WHERE into_ IS NULL AND hidden IS NULL'),
                 'session': one('SELECT COUNT(*) FROM kept'), 'turn': one("SELECT COUNT(*) FROM said WHERE who = 'user'"),
                 'step': one("SELECT COUNT(*) FROM said WHERE who = 'tool'"), 'review': one('SELECT COUNT(*) FROM reviews'),
                 'check': one("SELECT COUNT(*) FROM meta WHERE key LIKE 'check:%'")}
        n['rule'] = sum(len(t.get('decisions') or []) for t in tasks)
        n['part'] = sum(1 for t in tasks if t.get('status') != 'dropped')
        ties = []
        for a, verb, b, known, where in TIES:
            row = {'from': a, 'verb': verb, 'to': b, 'known': known, 'where': where}
            if (a, verb) == ('word', 'went'):
                row['how'] = how
                row['n'] = sum(how.values())
                row['said'] = how.get('said', 0)
            elif (a, verb) == ('word', 'became'):
                row['n'] = sum(1 for t in tasks for d in t.get('decisions') or [] if d.get('by') == 'user')
            elif (a, verb) == ('part', 'done_by'):
                row['n'] = sum(len(t.get('sessions') or []) for t in tasks)
            ties.append(row)
        return {'concepts': [{'id': i, 'layer': layer, 'where': where, 'n': n.get(i)} for i, layer, where in CONCEPTS], 'ties': ties}
