#!/usr/bin/env python3
"""The record this machine really holds, read through both programs and compared. Run by hand; no part of the whole
check (it reads the person's own record).

    python3 crates/store/tests/real.py [--record PATH] [--out FILE] [--keep]

The record (`~/.local/state/sturnus/sessions.db` unless another is named) is copied into a folder of this run's own:
one copy that nothing opens (read as it is), one for the Python (`kept.py`), one for the Rust (`sturnus-store`). Each
side opens its copy as a deck starting on it does, and answers the same calls: every reading method of the record, on
every session, space, plan, report and conversation file the record names (the calls are made from what the record
holds: its sessions' ids, their folders, the pictures its items came with, the words its titles begin with). Each
answer is compared as the text of the JSON the Python writes of it, byte for byte. Then the three files are
compared: opening a record must have changed nothing in it, with either program.

Both sides run under the sandbox of `crates/transcripts/tests/real.py` (no write outside this run's folder, no
network, no signal to another process, the person's deck, mailbox and record not readable: only the copies are).
The copy is made under a sandbox of its own that can write nowhere but into the run's folder.

What is printed is counts. Where two answers differ, the call and the first place they part are printed, cut to 80
characters; `--out FILE` takes the two answers whole (the person's own words: remove it when it has been read).
"""
import argparse
import hashlib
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

TESTS = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.dirname(os.path.dirname(os.path.dirname(TESTS)))
# (the Python the Rust is held to: under reference/ once the tree is the Rust program's)
KEPT = next(p for p in (os.path.join(REPO, 'reference', 'kept.py'), os.path.join(REPO, 'kept.py')) if os.path.exists(p))
HOME = os.path.expanduser('~')
EVERYTHING = 10 ** 9
FINDS = ('error', 'test', 'the', 'TODO', 'a b', '"x"', '100%', 'a_b', '的', '改成', '  ', 'zz', 'rust', 'done_ok', '🙂')


def module(name, path):
    loader = importlib.machinery.SourceFileLoader(name, path)
    m = importlib.util.module_from_spec(importlib.util.spec_from_loader(name, loader))
    loader.exec_module(m)
    return m


# ---------- the Python side: `real.py --python-side`, the calls on its input ----------

def python_side():
    K = module('kept', os.environ['KEPT'])
    req = json.load(sys.stdin)
    b = K.Book(req['db'])

    def one(f, a):
        if f == 'fts':
            return b.fts
        if f == 'said_n':
            return list(b.said_n(a['k']))
        if f in ('said_quarters', 'plan_kept'):
            return sorted(getattr(b, f)(**a))
        if f == 'nearest':
            return K.nearest(b.spaces(), a['folder'])
        if f == 'norm':
            return K.norm(a['p'])
        if f == 'get':
            return b.get(a['k'])
        if f in ('said', 'asks', 'said_in', 'pic', 'pic_dir'):
            return getattr(b, f)(a.pop('k'), **a)
        if f == 'find':
            return b.find(a['q'], a['limit'])
        return getattr(b, f)(**a)
    out = sys.stdout.buffer
    for c in req['calls']:
        try:
            got = one(c['f'], dict(c['a']))
        except Exception as e:  # (said by its name, as the Rust names the same failure)
            got = {'raised': type(e).__name__}
        out.write((json.dumps(got, ensure_ascii=False) + '\n').encode('utf-8', 'surrogatepass'))
    out.flush()


# ---------- the copies ----------

def copy_profile(run):
    """The sandbox the record is copied under: it writes nowhere but into the run's folder, and reaches nothing."""
    return '\n'.join(['(version 1)', '(allow default)', '(deny file-write*)', f'(allow file-write* (subpath {json.dumps(run)}))', '(deny network*)',
                      '(deny signal)', '(allow signal (target same-sandbox))']) + '\n'


def whole(path):
    """Whether a record file is whole, asked of SQLite without opening it for writing."""
    c = sqlite3.connect(f'file:{path}?mode=ro&immutable=1', uri=True)
    try:
        return c.execute('PRAGMA integrity_check').fetchone()[0] == 'ok'
    except sqlite3.DatabaseError:
        return False
    finally:
        c.close()


def copied(record, run):
    """RECORD copied into RUN as pristine.db, at a moment nothing was writing it (no journal beside it, the same size
    and time before and after, and whole): the path, or None after five tries."""
    with open(f'{run}/copy.sb', 'w') as f:
        f.write(copy_profile(run))
    to = f'{run}/pristine.db'
    for _ in range(5):
        before = os.stat(record)
        if not os.path.exists(record + '-journal') and not os.path.exists(record + '-wal'):
            r = subprocess.run(['/usr/bin/sandbox-exec', '-f', f'{run}/copy.sb', '/bin/cp', record, to], capture_output=True, text=True)
            after = os.stat(record)
            if (r.returncode == 0 and not os.path.exists(record + '-journal') and (before.st_size, before.st_mtime_ns) == (after.st_size, after.st_mtime_ns)
                    and whole(to)):
                return to
        time.sleep(2)
    return None


def held(path):
    """What a record file holds, table by table: {name: (rows, a hash of them in order)}, and how each table, index and
    trigger was made. The search's own tables (the trigram index's innards) are told apart by their name."""
    c = sqlite3.connect(f'file:{path}?mode=ro&immutable=1', uri=True)
    try:
        made = sorted((r[0], r[1], r[2] or '') for r in c.execute('SELECT type, name, sql FROM sqlite_master'))
        out = {}
        for kind, name, _ in made:
            if kind != 'table':
                continue
            h, n = hashlib.sha256(), 0
            try:
                for row in c.execute(f'SELECT * FROM "{name}" ORDER BY rowid'):
                    h.update(repr(row).encode('utf-8', 'surrogatepass'))
                    n += 1
            except sqlite3.DatabaseError as e:
                out[name] = (-1, type(e).__name__)
                continue
            out[name] = (n, h.hexdigest()[:16])
        return out, made, c.execute('PRAGMA user_version').fetchone()[0]
    finally:
        c.close()


# ---------- the calls, made from what the record holds ----------

def first_calls():
    return [{'f': f, 'a': {}} for f in ('fts', 'all', 'spaces', 'plans', 'reviews', 'readings', 'stale', 'said_quarters')]


def calls_of(first, meta_keys):
    """Every reading on what the first answers name. FIRST: the Python's answers to first_calls(), by call."""
    out = []
    add = lambda f, **a: out.append({'f': f, 'a': a})
    ids = [k['id'] for k in first['all']]
    for k in ids + ['s-none', '']:
        add('get', k=k)
        add('said', k=k, limit=EVERYTHING, talk=False)
        add('said', k=k, limit=3, talk=True)
        add('said', k=k, limit=200, talk=False)
        add('said_n', k=k)
        add('asks', k=k)
        for seg in (0, 1, 2, 3):
            add('said_in', k=k, seg=seg)
        add('pic_dir', k=k)
    for q in FINDS:
        add('find', q=q, limit=40)
    for k in first['all'][:60]:  # (the words the sessions' own titles begin with: found in what was really said, or not)
        title = str(k.get('title') or '').strip()
        if title:
            add('find', q=title[:3], limit=40)
            add('find', q=title.split()[0], limit=5)
    for path in list(first['readings'])[:600] + ['/nowhere/none.jsonl']:
        add('reading', path=path)
    for r in first['reviews']:
        add('review', span=r['span'], key=r['key'])
    add('review', span='year', key='1999')
    for key in meta_keys + ['none']:
        add('meta', key=key)
    folders = []
    for k in first['all']:
        for f in (k.get('folder'), k.get('wt')):
            if f and f not in folders:
                folders.append(f)
    for sp in first['spaces']:
        for p in sp.get('paths') or []:
            f = p.get('path') if isinstance(p, dict) else p
            if f and f not in folders:
                folders.append(f)
    for f in folders[:400] + ['', '/x', '~root/x', 'rel/../x', '//r//a']:
        add('nearest', folder=f)
        add('norm', p=f)
    add('said_between', since=0, until=10 ** 10)
    add('said_tally', since=0, until=10 ** 10)
    add('said_last', since=0, until=10 ** 10)
    add('said_last', since=0, until=1)
    add('plan_kept', since=0)
    quarters = first['said_quarters']
    if quarters:
        end = quarters[-1] + 900
        for days in (1, 7, 30, 365):
            add('said_between', since=end - days * 86400, until=end)
            add('said_tally', since=end - days * 86400, until=end)
            add('said_last', since=end - days * 86400, until=end)
            add('plan_kept', since=end - days * 86400)
    return out


def pic_calls(calls, answers, most=400):
    """The pictures the record really keeps: each one of the items that came with any, and one past the last."""
    out = []
    for c, got in zip(calls, answers):
        if c['f'] == 'said' and c['a']['limit'] == EVERYTHING and isinstance(got, list):
            for it in got:
                if it.get('pics') and len(out) < most:
                    for i in range(len(it['pics']) + 1):
                        out.append({'f': 'pic', 'a': {'k': c['a']['k'], 'seg': it['seg'], 'n': it['n'], 'i': i}})
                    out.append({'f': 'pic', 'a': {'k': c['a']['k'], 'seg': it['seg'], 'n': it['n'], 'i': -1}})
    return out


# ---------- the two sides ----------

def cut(s, n=80):
    s = s if isinstance(s, str) else json.dumps(s, ensure_ascii=False)
    return s if len(s) <= n else s[:n] + '…'


def parted(a, b):
    """Where two texts part: the place, and what each has there."""
    i = next((i for i, (x, y) in enumerate(zip(a, b)) if x != y), min(len(a), len(b)))
    return i, a[max(0, i - 20):i + 60], b[max(0, i - 20):i + 60]


class Sides:
    def __init__(self, sandbox, probe, env, run, nice):
        self.sandbox, self.probe, self.env, self.run = sandbox, probe, env, run
        self.nice = ['/usr/bin/nice', '-n', str(nice)] if nice else []

    def ask(self, calls):
        """What the two sides answer to CALLS, as the lines they wrote: (the Python's, the Rust's). Both run at once,
        each on its own copy; where a copy lies is written the same in both (`<record>`)."""
        got = {}

        def run(name, argv):
            req = json.dumps({'db': f'{self.run}/{name}/sessions.db', 'calls': calls}).encode()
            got[name] = subprocess.run([*self.nice, *self.sandbox, *argv], input=req, capture_output=True, env={**self.env, 'KEPT': KEPT}, timeout=3600)
        threads = [threading.Thread(target=run, args=('python', [sys.executable, os.path.abspath(__file__), '--python-side'])),
                   threading.Thread(target=run, args=('rust', [self.probe]))]
        for t in threads:
            t.start()
        for t in threads:
            t.join()
        lines = {}
        for name in ('python', 'rust'):
            r = got.get(name)
            if r is None or r.returncode:
                raise RuntimeError(f'the {name} side did not answer (exit {r.returncode if r else "none"}): {r.stderr.decode("utf-8", "replace")[-1500:] if r else ""}')
            lines[name] = r.stdout.decode('utf-8', 'surrogateescape').replace(f'{self.run}/{name}/', '<record>/').split('\n')[:-1]
            if len(lines[name]) != len(calls):
                raise RuntimeError(f'{len(calls)} calls, {len(lines[name])} answers from the {name} side')
        return lines['python'], lines['rust']


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.split('\n\n')[0])
    ap.add_argument('--record', default=os.path.join(HOME, '.local', 'state', 'sturnus', 'sessions.db'))
    ap.add_argument('--out')
    ap.add_argument('--nice', type=int, default=10)
    ap.add_argument('--keep', action='store_true')
    args = ap.parse_args(argv)
    if sys.platform != 'darwin' or not os.path.exists('/usr/bin/sandbox-exec'):
        print('real.py: this is run under macOS\'s sandbox-exec, and there is none here: nothing was read')
        return 2
    if not os.path.isfile(args.record):
        print(f'real.py: no record at {args.record}')
        return 2
    t0 = time.time()
    real = module('transcripts_real', os.path.join(REPO, 'crates', 'transcripts', 'tests', 'real.py'))
    target = os.environ.get('CARGO_TARGET_DIR') or os.path.join(REPO, 'target')
    subprocess.run(['cargo', 'build', '-q', '-p', 'sturnus-store', '--example', 'record_probe'], cwd=REPO, check=True)
    probe = os.path.realpath(os.path.join(target, 'debug', 'examples', 'record_probe'))
    run = os.path.realpath(tempfile.mkdtemp(prefix='sturnus-real-record-'))
    os.chmod(run, 0o700)
    try:
        for d in ('tmp', 'home', 'python', 'rust'):
            os.makedirs(f'{run}/{d}')
        pristine = copied(args.record, run)
        if not pristine:
            print('real.py: the record was being written each time it was copied: nothing was compared')
            return 2
        for name in ('python', 'rust'):
            shutil.copyfile(pristine, f'{run}/{name}/sessions.db')
        with open(f'{run}/profile.sb', 'w') as f:
            f.write(real.profile(run, probe))
        sandbox = ['/usr/bin/sandbox-exec', '-f', f'{run}/profile.sb']
        env = {k: v for k, v in os.environ.items() if k not in ('CLAUDE_CONFIG_DIR', 'CODEX_HOME', 'STURNUS_DRY', 'TZ', 'STURNUS_SESSIONS')}
        env.update(HOME=f'{run}/home', STURNUS_CONF=f'{run}/conf/config.json', STURNUS_CACHE=f'{run}/cache', AMAIL_HOME=f'{run}/mail', STURNUS_TASKS=f'{run}/tasks.db',
                   TMPDIR=f'{run}/tmp', PYTHONDONTWRITEBYTECODE='1')
        ok, said = real.holds(sandbox, run, env)
        if not ok:
            print(f'real.py: the sandbox does not hold ({said}): nothing was read')
            return 2
        # (and the real record is shut to both sides: only the copies are read)
        r = subprocess.run([*sandbox, '/bin/cat', args.record], capture_output=True, env=env)
        if r.returncode == 0 and os.path.realpath(args.record).startswith(os.path.join(HOME, '.local', 'state', 'sturnus')):
            print('real.py: the sandbox lets the real record be read: nothing was compared')
            return 2
        before, made, version = held(pristine)
        c = sqlite3.connect(f'file:{pristine}?mode=ro&immutable=1', uri=True)
        try:
            meta_keys = [r[0] for r in c.execute('SELECT key FROM meta ORDER BY key')]
        finally:
            c.close()
        print(f'the record: {os.path.getsize(pristine) / 1e6:.1f} MB, {len(before)} tables, ' + ', '.join(f'{n} {t}' for t, (n, _) in sorted(before.items())
              if t in ('kept', 'segs', 'said', 'reads', 'spaces', 'plans', 'reviews', 'meta')))
        sides = Sides(sandbox, probe, env, run, args.nice)
        same = different = 0
        diffs = []

        def compare(calls):
            nonlocal same, different
            py, rs = sides.ask(calls)
            for c, a, b in zip(calls, py, rs):
                if a == b:
                    same += 1
                else:
                    different += 1
                    i, x, y = parted(a, b)
                    name = c['f'] + ('' if 'k' not in c['a'] else ':' + hashlib.sha1(str(c['a']['k']).encode()).hexdigest()[:8])
                    print(f'  DIFFERENT {name} at character {i}: python {cut(x)!r} | rust {cut(y)!r}')
                    diffs.append({'call': c, 'python': a, 'rust': b})
            return py
        first = first_calls()
        answers = [json.loads(x) for x in compare(first)]
        first = dict(zip((c['f'] for c in first), answers))
        calls = calls_of(first, meta_keys)
        py = compare(calls)
        said_chars = sum(len(a) for c, a in zip(calls, py) if c['f'] == 'said' and c['a']['limit'] == EVERYTHING)
        pics = pic_calls(calls, [json.loads(a) if c['f'] == 'said' and c['a']['limit'] == EVERYTHING else None for c, a in zip(calls, py)])
        if pics:
            compare(pics)
        print(f'{same + different} readings on {len(first["all"])} sessions, {len(first["spaces"])} spaces, {len(first["plans"])} plans, {len(first["reviews"])} reports, '
              f'{len(first["readings"])} conversation files ({said_chars / 1e6:.1f} million characters of what was said, {len(pics)} readings of pictures): '
              f'{same} the same, {different} different')
        # (opening changed nothing: each side's copy holds what the copy nothing opened holds, made the same way)
        changed = 0
        for name in ('python', 'rust'):
            after, made_after, version_after = held(f'{run}/{name}/sessions.db')
            tables = sorted(t for t in set(before) | set(after) if before.get(t) != after.get(t))
            how = [m for m in made_after if m not in made] + [m for m in made if m not in made_after]
            if tables or how or version != version_after:
                changed += 1
                print(f'  CHANGED by the {name} side opening it: tables {tables}, made otherwise: {[(m[0], m[1]) for m in how]}, user_version {version} -> {version_after}')
        if not changed:
            print('opening it changed nothing in it, with either program (every table row for row, every table, index and trigger as it was made)')
        if args.out and diffs:
            with open(args.out, 'w', encoding='utf-8') as f:
                for d in diffs:
                    f.write(json.dumps(d, ensure_ascii=False) + '\n')
            print(f'the answers that differ, whole: {args.out} (the person\'s own words: remove it when read)')
        print(f'{time.time() - t0:.0f}s')
        return 1 if different or changed else 0
    finally:
        if args.keep:
            print(f'kept: {run} (copies of the record: remove it)')
        else:
            shutil.rmtree(run, ignore_errors=True)


if __name__ == '__main__':
    if '--python-side' in sys.argv:
        python_side()
    else:
        sys.exit(main())
