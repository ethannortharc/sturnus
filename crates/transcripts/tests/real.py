#!/usr/bin/env python3
"""The conversation files this machine really holds, read through the Python and through the Rust, and the two
compared: Claude Code's (~/.claude/projects, the sub-agents' files with them) and Codex's (~/.codex/sessions).

    python3 crates/transcripts/tests/real.py                    every file, newest first (many minutes: gigabytes)
    python3 crates/transcripts/tests/real.py --newest 300       only the 300 written last
    --whole-mb N   the files up to N MB are also read from end to end, every item (default 4)
    --pass files|lines|all   only the first reading, only the second, or both (default)
    --lang en      the language the words are in (default zh)
    --out FILE     every difference in full, a line of JSON each (the file is the person's conversations: keep it
                   where the run's other files are, and remove it)
    --keep         leave the run's folder (its path is printed)

`differ.py` beside this is the test: files made up to hold every shape we know of, part of the whole check. This is
the other half, run by hand before the Python version is left behind: the shapes nobody thought of are in the files
the agents really wrote. It is no part of the whole check (it reads the person's own conversations, and takes long).

Two readings. The first asks of each file what the deck asks of a conversation: when it began, where, its title, its
model, its last items, what was said last (most of these read a file's beginning or its end). The second gives every
whole line of every file to `said_of`, as the record takes a conversation in: the bytes are read once, here, and the
same bytes handed to both sides (pictures in them are named and measured, none is kept).

It only reads. Each side is run by macOS's `sandbox-exec` under a profile written here: nothing may be written
outside the run's own folder, no network, no signal to a process that is not its own child, no program of the
person's started, and the deck's own settings, mailbox and the agents' sign-ins may not even be read. Before anything
is compared the profile is seen to hold (a write outside is tried, and must fail).

A file written to in the last ten minutes is a session at work: left out, and counted. A call that differs is made
again at the end, both sides: only what differs twice is a difference (a file that grew between the two readings, a
time that passed a mark, is not).

The lists of conversations (`claude_convs`, `codex_convs`) ask the disk whether each conversation's folder is still
there. So that neither side asks about a folder macOS guards (Documents, Desktop, Downloads and the like: the
question would be put to the person, on their screen), the lists are made in a home of the run's own that holds
links to the conversation files, without those whose folder is anywhere but under ~/Projects, a folder of the home
whose name begins with a dot, or the temporary folders. Those left out are counted; each file's own reading (which
asks nothing about its folder) covers them all the same.

What is printed of a difference: the function, a mark for the file (its kind, eight characters of a hash of its
path, its size), where in the value the two part, and eighty characters of each side.
"""
import argparse
import collections
import glob
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import threading
import time

TESTS = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.dirname(os.path.dirname(os.path.dirname(TESTS)))
sys.path.insert(0, TESTS)
import differ  # noqa: E402  (the Python side's entry, and what is known to differ by decision)

HOME = os.path.expanduser('~')
AT_WORK = 600          # (seconds since the last write under which a file is a session's at work)
BATCH_BYTES = 48 << 20  # (the files of one run of the two sides: what they answer is held in memory, twice)
BATCH_FILES = 120
CHUNK = 8 << 20         # (the second reading: a file is handed over in pieces of whole lines about this long)
BATCH_LINES = 24 << 20  # (and the pieces of one run of the two sides come to about this)
HEAD = 256 << 10


def conversation_files():
    """[(kind, path, size, mtime)], newest first. A file that goes away while they are listed is passed over."""
    found = []
    for kind, pattern in (('claude', '.claude/projects/*/*.jsonl'), ('claude-sub', '.claude/projects/*/*/subagents/*.jsonl'),
                          ('codex', '.codex/sessions/*/*/*/rollout-*.jsonl')):
        for p in glob.glob(os.path.join(HOME, pattern)):
            try:
                st = os.stat(p)
            except OSError:
                continue
            found.append((kind, p, st.st_size, st.st_mtime))
    return sorted(found, key=lambda f: -f[3])


def folder_of(kind, path):
    """The folder a conversation says it was held in, read off its first lines without the reader under test (a
    Claude Code file: the first "cwd" of its head; a Codex one: its first line's). None: it names none."""
    try:
        with open(path, 'rb') as f:
            head = f.read(HEAD)
    except OSError:
        return None
    if kind == 'codex':
        try:
            cwd = (json.loads(head.split(b'\n', 1)[0]).get('payload') or {}).get('cwd')
            return cwd if isinstance(cwd, str) else None
        except (ValueError, AttributeError):
            pass
    m = re.search(rb'"cwd"\s*:\s*("(?:[^"\\]|\\.)*")', head)
    if not m:
        return None
    try:
        return json.loads(m.group(1).decode('utf-8', 'replace'))
    except ValueError:
        return None


def may_be_asked_about(folder, home=None):
    """Whether the disk may be asked if FOLDER is there, with no question put to the person: the home itself, what
    is under ~/Projects, under a folder of the home whose name begins with a dot, or under the temporary folders."""
    home = home or HOME
    if not folder or not folder.startswith('/'):
        return True  # (no folder, or no path from the root: nothing of the person's is asked about)
    f = os.path.normpath(folder)
    if f == home:
        return True
    if f.startswith(home + '/'):
        first = f[len(home) + 1:].split('/')[0]
        return first == 'Projects' or first.startswith('.')
    return any(f == r or f.startswith(r + '/') for r in ('/tmp', '/private/tmp', '/var/folders', '/private/var/folders'))


def links_home(run, files):
    """A home of the run's own holding links to the conversation files whose folders may be asked about, laid out as
    the agents lay theirs out; Codex's index of names with them. (how many were linked, how many left out)"""
    home = f'{run}/home'
    linked = out = 0
    for kind, path, _size, _at in files:
        if kind == 'claude-sub':
            continue  # (they come with their session's folder, linked below)
        if not may_be_asked_about(folder_of(kind, path)):
            out += 1
            continue
        to = os.path.join(home, os.path.relpath(path, HOME))
        os.makedirs(os.path.dirname(to), exist_ok=True)
        os.symlink(path, to)
        linked += 1
        if kind == 'claude' and os.path.isdir(path[:-6]):  # (the session's own folder: its sub-agents' files)
            os.symlink(path[:-6], to[:-6])
    for d in ('.claude/projects', '.codex/sessions'):
        os.makedirs(f'{home}/{d}', exist_ok=True)
    index = f'{HOME}/.codex/session_index.jsonl'
    if os.path.isfile(index):
        os.symlink(index, f'{home}/.codex/session_index.jsonl')
    return home, linked, out


def profile(run, probe):
    """The sandbox both sides run under (see the top of this file)."""
    q = json.dumps  # (a path as the profile's language writes a string)
    python = os.path.realpath(sys.executable)
    developer = python.split('/Library/Frameworks/')[0] if '/Library/Frameworks/' in python else os.path.dirname(python)
    uid = os.getuid()
    no_read = [f'{HOME}/.config/sturnus', f'/private/tmp/amail-{uid}', f'{HOME}/.local/state/sturnus', f'{HOME}/.claude/.credentials.json', f'{HOME}/.codex/auth.json']
    guarded = [f'{HOME}/{n}' for n in ('Documents', 'Desktop', 'Downloads', 'Pictures', 'Movies', 'Music', 'Library/Mobile Documents', 'Library/CloudStorage')]
    return '\n'.join([
        '(version 1)',
        '(allow default)',
        '(deny file-write*)',
        f'(allow file-write* (subpath {q(run)}) (literal "/dev/null") (literal "/dev/dtracehelper") (literal "/dev/tty"))',
        '(deny network*)',
        '(deny signal)',
        '(allow signal (target same-sandbox))',
        f'(deny process-exec* (subpath {q(HOME)}) (subpath "/Applications") (subpath "/opt") (subpath "/usr/local"))',
        f'(allow process-exec* (literal {q(probe)}) (subpath {q(developer)}) (subpath {q(run)}))',
        '(deny file-read* ' + ' '.join(f'(subpath {q(p)})' for p in no_read[:3]) + ' ' + ' '.join(f'(literal {q(p)})' for p in no_read[3:]) + ')',
        '(deny file-read* ' + ' '.join(f'(subpath {q(p)})' for p in guarded) + ')',
    ]) + '\n'


def holds(sandbox, run, env):
    """Whether the profile is in force: under it, a file outside the run's folder cannot be made, one inside can, and
    nothing beyond this machine is reached (an address that is nobody's: refused at once, not after a wait)."""
    outside = tempfile.mkdtemp(prefix='sturnus-real-outside-')
    try:
        code = ('import os, socket, sys\n'
                'bad = []\n'
                'try:\n    open(sys.argv[1] + "/x", "w").close(); bad.append("wrote outside")\nexcept OSError:\n    pass\n'
                'try:\n    open(sys.argv[2] + "/inside", "w").close()\nexcept OSError as e:\n    bad.append(f"could not write inside: {e}")\n'
                's = socket.socket(); s.settimeout(3)\n'
                'try:\n    s.connect(("192.0.2.1", 9)); bad.append("reached the network")\nexcept PermissionError:\n    pass\nexcept OSError as e:\n    bad.append(f"the network was not refused: {e}")\n'
                'print("; ".join(bad))\n')
        r = subprocess.run([*sandbox, sys.executable, '-c', code, outside, run], capture_output=True, text=True, env=env, timeout=60)
        said = (r.stdout + r.stderr).strip()
        return (r.returncode == 0 and not said and not os.listdir(outside) and os.path.exists(f'{run}/inside')), said
    finally:
        shutil.rmtree(outside, ignore_errors=True)


def calls_for(kind, path, size, whole):
    out = []
    add = lambda f, **a: out.append({'f': f, 'a': a})
    add('first_time', path=path)
    add('began_in', path=path)
    add('sub_end', path=path)
    add('transcript_cwd', path=path)
    add('codex_meta', path=path)
    add('lines_of', path=path, size=400_000)
    add('transcript_items', path=path, limit=120)
    add('transcript_items', path=path, limit=1000)
    if size <= whole:
        add('transcript_items', path=path, limit=0)
        add('recent', path=path, budget=10_000_000)
    add('recent', path=path, budget=7000)
    add('opening', path=path, budget=2500)
    add('first_ask', path=path)
    add('conv_title', path=path)
    add('claude_head', path=path)
    add('claude_run', path=path)
    agent = 'codex' if kind == 'codex' else 'claude'
    add('conv_meta', path=path, kind=agent)
    add('conv_model', path=path, kind=agent)
    add('last_said', path=path, at=1)
    return out


def pieces(path):
    """A file in pieces of whole lines: (where the piece begins in the file, its bytes without the last line's end),
    each about CHUNK long, a longer line whole. A last line that has no end yet is no whole line: left, as the record
    leaves it for the next time."""
    with open(path, 'rb') as f:
        at, rest = 0, b''
        while True:
            block = f.read(CHUNK)
            if not block:
                return
            data = rest + block
            end = data.rfind(b'\n')
            if end < 0:
                rest = data
                continue
            yield at, data[:end]
            at, rest = at + end + 1, data[end + 1:]


def batches(files):
    one, size = [], 0
    for f in files:
        if one and (size + f[2] > BATCH_BYTES or len(one) >= BATCH_FILES):
            yield one
            one, size = [], 0
        one.append(f)
        size += f[2]
    if one:
        yield one


def cut(v, n=80):
    s = json.dumps(v, ensure_ascii=False) if not isinstance(v, str) else repr(v)
    return s if len(s) <= n else s[:n] + f'… ({len(s)})'


def parts(a, b, where, out, most=4):
    """Where two answers part: (the place in the value, the Python's there, the Rust's there), the first few."""
    if len(out) >= most:
        return
    if type(a) is not type(b):
        out.append((where, f'{type(a).__name__} {cut(a)}', f'{type(b).__name__} {cut(b)}'))
    elif isinstance(a, dict):
        if list(a) != list(b):
            out.append((where, f'keys {cut(list(a))}', f'keys {cut(list(b))}'))
        for k in a:
            if k in b:
                parts(a[k], b[k], f'{where}.{k}', out, most)
    elif isinstance(a, list):
        if len(a) != len(b):
            out.append((where, f'{len(a)} items', f'{len(b)} items'))
        for i, (x, y) in enumerate(zip(a, b)):
            parts(x, y, f'{where}[{i}]', out, most)
    elif a != b:
        if isinstance(a, str) and isinstance(b, str):  # (two long texts: from where they part)
            i = next((i for i, (x, y) in enumerate(zip(a, b)) if x != y), min(len(a), len(b)))
            out.append((f'{where} @{i}', cut(a[max(0, i - 30):i + 50]), cut(b[max(0, i - 30):i + 50])))
        else:
            out.append((where, cut(a), cut(b)))


class Sides:
    def __init__(self, sandbox, probe, env, lang, nice):
        self.sandbox, self.probe, self.env, self.lang = sandbox, probe, env, lang
        self.nice = ['/usr/bin/nice', '-n', str(nice)] if nice else []

    def ask(self, calls, home=None):
        """What the two sides answer to CALLS: (the Python's, the Rust's). Both run at once."""
        req = json.dumps({'lang': self.lang, 'calls': calls}).encode()
        env = {**self.env, **({'HOME': home} if home else {})}
        got = {}

        def run(name, argv):
            got[name] = subprocess.run([*self.nice, *self.sandbox, *argv], input=req, capture_output=True, env=env, timeout=3600)
        threads = [threading.Thread(target=run, args=('python', [sys.executable, differ.__file__, '--python-side'])),
                   threading.Thread(target=run, args=('rust', [self.probe]))]
        for t in threads:
            t.start()
        for t in threads:
            t.join()
        for name in ('python', 'rust'):
            if name not in got or got[name].returncode:
                r = got.get(name)
                raise RuntimeError(f'the {name} side did not answer (exit {r.returncode if r else "none"}): {r.stderr.decode("utf-8", "replace")[-1500:] if r else ""}')
        py = json.loads(got['python'].stdout.strip().splitlines()[-1])
        rs = json.loads(got['rust'].stdout)
        if len(py) != len(calls) or len(rs) != len(calls):
            raise RuntimeError(f'{len(calls)} calls, {len(py)} answers from the Python and {len(rs)} from the Rust')
        return py, rs


def mark(kind, path, size):
    return f'{kind}:{hashlib.sha1(path.encode()).hexdigest()[:8]}:{size / 1e6:.1f}MB'


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.split('\n\n')[0])
    ap.add_argument('--newest', type=int, default=0)
    ap.add_argument('--whole-mb', type=float, default=4)
    ap.add_argument('--lang', default='zh')
    ap.add_argument('--nice', type=int, default=10)
    ap.add_argument('--pass', dest='which', choices=('files', 'lines', 'all'), default='all')
    ap.add_argument('--out')
    ap.add_argument('--keep', action='store_true')
    args = ap.parse_args(argv)
    if sys.platform != 'darwin' or not os.path.exists('/usr/bin/sandbox-exec'):
        print('real.py: this is run under macOS\'s sandbox-exec, and there is none here: nothing was read')
        return 2
    t0 = time.time()
    files = conversation_files()
    at_work = [f for f in files if t0 - f[3] < AT_WORK]
    files = [f for f in files if t0 - f[3] >= AT_WORK]
    everything = files
    if args.newest:
        files = files[:args.newest]
    target = os.environ.get('CARGO_TARGET_DIR') or os.path.join(REPO, 'target')
    subprocess.run(['cargo', 'build', '-q', '-p', 'sturnus-transcripts', '--example', 'probe'], cwd=REPO, check=True)
    probe = os.path.realpath(os.path.join(target, 'debug', 'examples', 'probe'))
    run = os.path.realpath(tempfile.mkdtemp(prefix='sturnus-real-'))
    os.chmod(run, 0o700)
    try:
        os.makedirs(f'{run}/tmp')
        with open(f'{run}/profile.sb', 'w') as f:
            f.write(profile(run, probe))
        sandbox = ['/usr/bin/sandbox-exec', '-f', f'{run}/profile.sb']
        home, linked, left_out = links_home(run, everything)
        env = {k: v for k, v in os.environ.items() if k not in ('CLAUDE_CONFIG_DIR', 'CODEX_HOME', 'STURNUS_DRY', 'TZ')}
        env.update(HOME=home, STURNUS_CONF=f'{run}/conf/config.json', STURNUS_CACHE=f'{run}/cache', AMAIL_HOME=f'{run}/mail', STURNUS_TASKS=f'{run}/tasks.db',
                   AMAIL_CLAUDE_SESSIONS=f'{run}/none', AMAIL_NAME='differ', TMPDIR=f'{run}/tmp', PYTHONDONTWRITEBYTECODE='1')
        ok, said = holds(sandbox, run, env)
        if not ok:
            print(f'real.py: the sandbox does not hold ({said or "a file was made outside"}): nothing was read')
            return 2
        sides = Sides(sandbox, probe, env, args.lang, args.nice)
        whole = int(args.whole_mb * (1 << 20))
        kinds = collections.Counter(f[0] for f in files)
        print(f'{len(files)} files, {sum(f[2] for f in files) / 1e9:.2f} GB (' + ', '.join(f'{n} {k}' for k, n in sorted(kinds.items())) + ')'
              + (f', the newest of {len(everything)}' if args.newest else '') + f'; {len(at_work)} left out as written to in the last ten minutes', flush=True)

        total = 0
        suspects = []  # (kind, path, size, call): a call the two sides answered differently, to be made again
        meant = collections.Counter()
        todo = list(batches(files)) if args.which != 'lines' else []
        for n, batch in enumerate(todo, 1):
            calls, whose = [], []
            for kind, path, size, _at in batch:
                for c in calls_for(kind, path, size, whole):
                    calls.append(c)
                    whose.append((kind, path, size))
            py, rs = sides.ask(calls)
            for c, w, a, b in zip(calls, whose, py, rs):
                total += 1
                if a != b or json.dumps(a) != json.dumps(b):
                    why = differ.known(c, a, b)
                    if why:
                        meant[why] += 1
                    else:
                        suspects.append((*w, c))
            print(f'  {n}/{len(todo)}: {len(batch)} files, {sum(f[2] for f in batch) / 1e6:.0f} MB; {total} calls, {len(suspects)} to make again; {time.time() - t0:.0f}s', flush=True)

        # the calls that differed, once more
        found, gone = [], 0
        for i in range(0, len(suspects), 60):
            some = suspects[i:i + 60]
            py, rs = sides.ask([s[3] for s in some])
            for (kind, path, size, c), a, b in zip(some, py, rs):
                where = []
                parts(a, b, c['f'], where)
                if where:
                    found.append((kind, path, size, c, a, b, where))
                else:
                    gone += 1

        # every whole line of every file, as the record takes it in (the same bytes to both: nothing to make again)
        read = lines = pics = 0

        def hand_over(calls, whose):
            nonlocal total, lines, pics
            py, rs = sides.ask(calls)
            for c, w, a, b in zip(calls, whose, py, rs):
                total += 1
                lines += len(a.get('items') or []) if isinstance(a, dict) else 0
                pics += len(a.get('kept') or []) if isinstance(a, dict) else 0
                where = []
                parts(a, b, 'said_of', where)
                if where:
                    less = {'f': 'said_of', 'a': {k: v for k, v in c['a'].items() if k != 'data'}}
                    found.append((*w, less, a, b, where))

        if args.which != 'files':
            calls, whose, held, n = [], [], 0, 0
            for kind, path, size, _at in files:
                try:
                    for at, data in pieces(path):
                        calls.append({'f': 'said_of', 'a': {'data': data.decode('latin1'), 'path': path, 'at': at, 'keep': 'yes'}})
                        whose.append((kind, path, size))
                        held += len(data)
                        read += len(data)
                        if held >= BATCH_LINES:
                            n += 1
                            hand_over(calls, whose)
                            print(f'  lines {n}: {read / 1e9:.2f} GB read, {lines} items, {pics} pictures; {len(found)} different; {time.time() - t0:.0f}s', flush=True)
                            calls, whose, held = [], [], 0
                except OSError:
                    continue  # (a file gone since it was listed)
            if calls:
                hand_over(calls, whose)
            print(f'every line: {read / 1e9:.2f} GB in whole lines, {lines} items and {pics} pictures the record would keep of them', flush=True)

        # the lists, in the home of links
        lists = [{'f': 'claude_convs', 'a': {'known': []}}, {'f': 'codex_convs', 'a': {'known': []}}]
        py, rs = sides.ask(lists)
        for c, a, b in zip(lists, py, rs):
            total += 1
            where = []
            parts(a, b, c['f'], where)
            why = where and differ.known(c, a, b)
            if why:  # (fixed in 0.45.1: the Python's list raising on one odd line or thread of Codex's)
                meant[why] += 1
                where = []
            n = len(a) if isinstance(a, list) else a
            print(f'{c["f"]}: {n} conversations in the Python\'s list' + (': the same' if not where else ': DIFFERENT'), flush=True)
            if where:
                found.append(('list', c['f'], 0, c, a, b, where))
        print(f'(the lists were made from {linked} files; {left_out} were left out of them, their folders being where macOS would ask the person)')

        groups = collections.defaultdict(list)
        for kind, path, size, c, a, b, where in found:
            groups[(c['f'], re.sub(r'\[\d+\]', '[]', where[0][0]).split(' @')[0])].append((kind, path, size, c, where))
        for (f, place), rows in sorted(groups.items(), key=lambda g: -len(g[1])):
            print(f'{f}: {len(rows)} at {place}')
            for kind, path, size, c, where in rows[:3]:
                more = {k: v for k, v in c['a'].items() if k != 'path'}
                print(f'    {mark(kind, path, size)} {json.dumps(more) if more else ""}')
                for w, a, b in where[:2]:
                    print(f'        {w}\n          python: {a}\n          rust:   {b}')
        if args.out:
            with open(args.out, 'w') as f:
                for kind, path, size, c, a, b, where in found:
                    f.write(json.dumps({'kind': kind, 'path': path, 'size': size, 'call': c, 'where': where, 'python': a, 'rust': b}, ensure_ascii=False) + '\n')
            os.chmod(args.out, 0o600)
        files_differing = len({path for _k, path, *_ in found})
        print(f'{total} calls compared on {len(files)} files in {time.time() - t0:.0f}s: {total - len(found) - sum(meant.values()) } the same, '
              f'{len(found)} different (in {files_differing} files)' + (f'; {gone} differed once and not again' if gone else ''))
        for why, n in meant.items():
            print(f'  and {n} different as meant: {why}')
        return 1 if found else 0
    finally:
        if args.keep:
            print(f'the run\'s folder is kept: {run}')
        else:
            shutil.rmtree(run, ignore_errors=True)


if __name__ == '__main__':
    sys.exit(main())
