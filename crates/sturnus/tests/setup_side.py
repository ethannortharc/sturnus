"""The Python's side of installing's cross tests (crates/sturnus/tests/setup_cross.rs): this tree's sturnus loaded as its
tests load it, and its installing functions called directly, each case in a root folder of its own.

Installing is what stops, replaces and deletes the person's own deck, so before anything of the program is called this
script puts recorders in the place of everything that reaches the machine: `S.run` (every program the installing code
starts: launchctl, systemctl, tailscale, git, the check, amail), `S.tailscale` (none, or a made-up path inside the
case's root), `S.http_json`, `urllib.request.urlopen`, `os.execv` and `time.sleep`; and `subprocess.Popen` itself is
guarded, so that nothing but `git -C <a folder inside the case's root>` (git_source, on checkouts the test made) can be
started at all. Every place the program keeps things (SHARE, BIN, UNIT, LOG, GRANTS, WASM, CONF, CACHE, RELAYS,
ACCESS, A.HOME, A.TASKS, K.PATH, HOME) is pointed into the case's root. All of it is checked before each step, and
the script stops with an error if one is not so.

    python3 -I setup_side.py <sturnus> run <cases.json> <out.json>   the cases, step by step
    python3 -I setup_side.py - archives <dir> <version> <platform>     the release archives the cases fetch
    python3 -I setup_side.py - readplist <file>                       a property list, as plistlib reads it
    python3 -I setup_side.py <sturnus> places                         the places the constants name, as loading makes them
    python3 -I setup_side.py - members <file>...                      raw tar archives read by tarfile

Run with HOME, STURNUS_CONF, STURNUS_CACHE, STURNUS_TASKS, AMAIL_HOME and the rest in a temporary folder.
"""
import contextlib
import hashlib
import http.client
import importlib.machinery
import importlib.util
import io
import json
import os
import plistlib
import stat
import subprocess
import sys
import tarfile
import time
import urllib.error
import urllib.request

MODE = sys.argv[2]


# ---------- the release archives ----------

def archives(outdir, v, plat):
    """Archives made with tarfile, each with its checksum: what fetch_release is given."""
    top = f'sturnus-{v}'
    T = 1700000000

    def ti(name, kind=tarfile.REGTYPE, data=b'', mode=0o644, link=''):
        t = tarfile.TarInfo(name)
        t.type, t.mode, t.mtime, t.linkname = kind, mode, T, link
        t.size = len(data) if kind == tarfile.REGTYPE else 0
        return t, (data if kind == tarfile.REGTYPE else None)

    long = f'{top}/web/' + 'a-rather-long-folder-name/' * 5 + 'and-a-file-at-its-end.txt'
    good = [ti(top, tarfile.DIRTYPE, mode=0o755), ti(f'{top}/web', tarfile.DIRTYPE, mode=0o755),
            ti(f'{top}/web/index.html', data=b'<!doctype html><title>Sturnus</title>\n'),
            ti(f'{top}/VERSION', data=f'{v}\n'.encode()), ti(f'{top}/sturnus', data=b'#!/usr/bin/env python3\n', mode=0o755),
            ti(f'{top}/teams', tarfile.DIRTYPE, mode=0o700), ti(f'{top}/teams/skill.md', data='# 技能\n'.encode(), mode=0o600),
            ti(f'{top}/native', tarfile.DIRTYPE, mode=0o755), ti(f'{top}/native/{plat}', tarfile.DIRTYPE, mode=0o755),
            ti(f'{top}/native/{plat}/sturnus', data=b'\x7fELF not really\n', mode=0o644),
            ti(f'{top}/native/linux-other/sturnus', data=b'another one\n', mode=0o755),
            ti(long, data=b'long\n'), ti(f'{top}/web/页面.html', data='页面\n'.encode())]
    sets = {
        'good': (good, tarfile.PAX_FORMAT, {}),
        'gnu': (good, tarfile.GNU_FORMAT, {}),
        'ustar': ([m for m in good if m[0].name != long] + [ti(f'{top}/web/' + 'b' * 60 + '/' + 'c' * 70 + '.txt', data=b'ustar\n')],
                  tarfile.USTAR_FORMAT, {}),
        'global': (good, tarfile.PAX_FORMAT, {'comment': 'a global header'}),
        'nonative': ([m for m in good if '/native' not in m[0].name], tarfile.PAX_FORMAT, {}),
        'outside': (good[:3] + [ti('elsewhere/x', data=b'x')], tarfile.PAX_FORMAT, {}),
        'dotdot': (good[:3] + [ti(f'{top}/../x', data=b'x')], tarfile.PAX_FORMAT, {}),
        'absolute': (good[:3] + [ti(f'/{top}/x', data=b'x')], tarfile.PAX_FORMAT, {}),
        'symlink': (good[:3] + [ti(f'{top}/web/link', tarfile.SYMTYPE, link='/etc/passwd')], tarfile.PAX_FORMAT, {}),
        'hardlink': (good[:3] + [ti(f'{top}/web/hard', tarfile.LNKTYPE, link=f'{top}/web/index.html')], tarfile.PAX_FORMAT, {}),
        'device': (good[:3] + [ti(f'{top}/web/dev', tarfile.CHRTYPE)], tarfile.PAX_FORMAT, {}),
        'fifo': (good[:3] + [ti(f'{top}/web/fifo', tarfile.FIFOTYPE)], tarfile.PAX_FORMAT, {}),
        'empty': ([], tarfile.PAX_FORMAT, {}),
    }
    made = {}

    def keep(name, data):
        path = os.path.join(outdir, f'{name}.tar.gz')
        with open(path, 'wb') as f:
            f.write(data)
        made[name] = {'path': path, 'sha256': hashlib.sha256(data).hexdigest()}

    for name, (ms, fmt, pax) in sets.items():
        bio = io.BytesIO()
        with tarfile.open(fileobj=bio, mode='w:gz', format=fmt, pax_headers=pax) as t:
            for info, data in ms:
                t.addfile(info, None if data is None else io.BytesIO(data))
        keep(name, bio.getvalue())
    plain = io.BytesIO()
    with tarfile.open(fileobj=plain, mode='w', format=tarfile.PAX_FORMAT) as t:
        for info, data in good[:3]:
            t.addfile(info, None if data is None else io.BytesIO(data))
    keep('notgzip', plain.getvalue())
    keep('garbage', b'\x1f\x8b' + bytes(range(256)) * 3)
    import gzip
    keep('notar', gzip.compress(b'this is no tar archive at all' * 40, mtime=0))
    return made


# ---------- the program, sealed ----------

def load(path):
    loader = importlib.machinery.SourceFileLoader('sturnus', path)
    m = importlib.util.module_from_spec(importlib.util.spec_from_loader('sturnus', loader))
    loader.exec_module(m)
    return m


class Sealed(Exception):
    pass


CASE = {}          # (the case being run: its root, its plan)
BASE_PATH = os.environ.get('PATH', '')
RAN, SLEPT, BECAME, FETCHED = [], [], [], []
COUNTS = {}
_Popen = subprocess.Popen


def inside(p):
    root = CASE.get('root')
    return bool(root) and (os.path.realpath(p) + '/').startswith(root + '/')


def let_through(argv):
    """The one thing the run recorder hands on to a real program: git, on a checkout inside the case's root."""
    return (isinstance(argv, (list, tuple)) and len(argv) > 2 and argv[0] == 'git' and argv[1] == '-C'
            and inside(str(argv[2])) and not CASE.get('no_git'))


class Guarded(_Popen):
    """subprocess.Popen, guarded: nothing is started but what let_through allows."""

    def __init__(self, args, *a, **k):
        if not let_through(args):
            raise Sealed(f'sealed: {args!r} would have been started')
        super().__init__(args, *a, **k)


def norm(argv):
    """An argv as the two sides are compared: the Python's interpreter in front taken off, the case's root named."""
    argv = [str(a) for a in argv]
    if argv and argv[0] in (sys.executable, S.A.PYTHON):
        argv = argv[1:]
    return [a.replace(CASE['root'], '<root>') for a in argv]


def rec_run(argv, timeout=10, **kw):
    shown = norm(argv)
    RAN.append([shown, float(timeout), kw.get('cwd')])
    if let_through([str(a) for a in argv]):
        return ORIG_RUN([str(a) for a in argv], timeout, **kw)
    if CASE.get('no_git') and argv and argv[0] == 'git':
        return subprocess.CompletedProcess(argv, 1, '', "[Errno 2] No such file or directory: 'git'")
    for i, rule in enumerate(CASE.get('said') or []):
        if shown[:len(rule['argv'])] == rule['argv']:
            n = COUNTS[i] = COUNTS.get(i, 0) + 1
            a = rule['answers'][min(n, len(rule['answers'])) - 1]
            return subprocess.CompletedProcess(argv, a[0], a[1].replace('<root>', CASE['root']), a[2].replace('<root>', CASE['root']))
    return subprocess.CompletedProcess(argv, 0, '', '')


def rec_tailscale():
    return [os.path.join(CASE['root'], 'no-such', 'tailscale')] if CASE.get('tailscale') else None


class Reply:
    def __init__(self, body):
        self.body = body

    def read(self):
        return self.body

    def __enter__(self):
        return self

    def __exit__(self, *a):
        return False


def rec_urlopen(req, timeout=None, **kw):
    url = req.full_url if isinstance(req, urllib.request.Request) else str(req)
    heads = {k.lower(): v for k, v in (req.header_items() if isinstance(req, urllib.request.Request) else [])}
    FETCHED.append([url, heads, float(timeout) if timeout is not None else None])
    a = (CASE.get('fetch') or {}).get(url)
    if a is None:
        raise urllib.error.URLError('no such address in this plan')
    if 'error' in a:
        raise urllib.error.URLError(a['error'])
    body = open(a['file'], 'rb').read() if 'file' in a else a.get('body', '').encode()
    code = a.get('status', 200)
    if not 200 <= code < 300:
        raise urllib.error.HTTPError(url, code, http.client.responses.get(code, ''), {}, io.BytesIO(body))
    return Reply(body)


def rec_execv(path, args):
    BECAME.append(norm(list(args)))  # (args[0] is the interpreter, as path is: taken off)


_sleep = time.sleep


def rec_sleep(s):
    # (the standard library's own waiting is no sleep of the program's: `Popen.wait` with a time limit asks, sleeps
    # 1 ms, 2 ms, … 50 ms and asks again, until a git that was let through — it has closed what it writes to and has
    # not yet ended — is gone; on a busy machine that showed up as sleeps the Rust never made. Slept, not recorded.)
    if sys._getframe(1).f_code.co_filename == subprocess.__file__:
        return _sleep(s)
    SLEPT.append(float(s))


def point(case):
    """Every place of the program pointed into the case's root, the caches emptied, the case's machine set."""
    root = case['root']
    os.environ['HOME'] = f'{root}/home'
    os.environ['PATH'] = (case['path'] if 'path' in case else BASE_PATH).replace('<root>', root)
    u = os.path.expanduser
    S.MAC = case['mac']
    S.SHARE = u('~/.local/share/sturnus')
    S.BIN = u('~/.local/bin')
    S.UNIT = u(f'~/Library/LaunchAgents/{S.LABEL}.plist' if S.MAC else '~/.config/systemd/user/sturnus.service')
    S.LOG = u('~/Library/Logs/sturnus.log')
    S.GRANTS = u('~/Library/Caches/org.Zellij-Contributors.Zellij/permissions.kdl' if S.MAC else '~/.cache/zellij/permissions.kdl')
    S.WASM = os.path.join(S.SHARE, 'zellij-jump.wasm')
    S.ungrant_zellij.__defaults__ = (S.WASM,)  # (its default was bound at import, to the import's WASM)
    S.CONF = f'{root}/conf/config.json'
    S.CACHE = f'{root}/cache'
    S.RELAYS = os.path.join(os.path.dirname(S.CONF), 'relays.json')
    S.ACCESS = os.path.join(os.path.dirname(S.CONF), 'access.json')
    S.A.HOME = f'{root}/mail'
    S.A.TASKS = f'{root}/state/tasks.db'
    S.K.PATH = f'{root}/state/sessions.db'
    S.VERSION, S.APP = case['version'], case['app'].replace('<root>', root)
    S._tailnet.clear()
    S._tailnet['at'] = 0
    S._serve.update(at=0, cfg=None)
    COUNTS.clear()


def check_sealed():
    """Stop with an error unless every place is inside the case's root and every hand is a recorder."""
    root = CASE['root']
    places = {n: getattr(S, n) for n in ('SHARE', 'BIN', 'UNIT', 'LOG', 'GRANTS', 'WASM', 'CONF', 'CACHE', 'RELAYS', 'ACCESS')}
    places.update({'A.HOME': S.A.HOME, 'A.TASKS': S.A.TASKS, 'K.PATH': S.K.PATH, 'HOME': os.environ.get('HOME', ''),
                   '~': os.path.expanduser('~'), 'ungrant_zellij()': S.ungrant_zellij.__defaults__[0]})
    for name, p in places.items():
        if not (str(p) + '/').startswith(root + '/'):
            sys.exit(f'setup_side: not sealed: {name} = {p!r} is outside {root}')
    hands = [('S.run', S.run, rec_run), ('S.tailscale', S.tailscale, rec_tailscale), ('S.http_json', S.http_json, rec_http_json),
             ('urllib.request.urlopen', urllib.request.urlopen, rec_urlopen), ('S.urllib.request.urlopen', S.urllib.request.urlopen, rec_urlopen),
             ('os.execv', os.execv, rec_execv), ('S.os.execv', S.os.execv, rec_execv), ('S.time.sleep', S.time.sleep, rec_sleep),
             ('subprocess.Popen', subprocess.Popen, Guarded), ('S.subprocess.Popen', S.subprocess.Popen, Guarded)]
    for name, have, want in hands:
        if have is not want:
            sys.exit(f'setup_side: not sealed: {name} is not the recorder')
    ts = S.tailscale()
    if ts is not None and not all((str(p) + '/').startswith(root + '/') for p in ts):
        sys.exit(f'setup_side: not sealed: tailscale() names {ts!r}')


# ---------- what is left in a root ----------

def tree(root):
    """Everything under ROOT: [path, 'd', mode] / [path, 'f', mode, sha256 of the bytes with ROOT named, size] /
    [path, 'l', where it leads, ROOT named]."""
    out = []
    for d, dirs, files in os.walk(root):
        for n in dirs + files:
            p = os.path.join(d, n)
            rel = os.path.relpath(p, root)
            st = os.lstat(p)
            if stat.S_ISLNK(st.st_mode):
                out.append([rel, 'l', os.readlink(p).replace(root, '<root>')])
            elif stat.S_ISDIR(st.st_mode):
                out.append([rel, 'd', st.st_mode & 0o777])
            else:
                with open(p, 'rb') as f:
                    data = f.read().replace(root.encode(), b'<root>')
                out.append([rel, 'f', st.st_mode & 0o777, hashlib.sha256(data).hexdigest()[:16], len(data)])
    return sorted(out)


# ---------- the steps ----------

def done_of(v):
    """A step's value, as JSON: what a program run said as {code, out, err}."""
    if isinstance(v, subprocess.CompletedProcess):
        return {'code': v.returncode, 'out': v.stdout, 'err': v.stderr}
    if isinstance(v, tuple):
        return [done_of(x) for x in v]
    if isinstance(v, str):
        return v.replace(CASE['root'], '<root>')
    return v


def at(p):
    return p.replace('<root>', CASE['root']) if isinstance(p, str) else p


def step(st):
    do = st['do']
    if do == 'grant_zellij':
        return S.grant_zellij()
    if do == 'ungrant_zellij':
        return S.ungrant_zellij(at(st['wasm'])) if 'wasm' in st else S.ungrant_zellij()
    if do == 'write_unit':
        return S.write_unit(at(st['cur']))
    if do == 'service':
        return S.service(st['what'])
    if do == 'move_into':
        return S.move_into(at(st['old']), at(st['new']))
    if do == 'adopt':
        return S.adopt(st['with_service'])
    if do == 'install':
        return S.install(at(st['src']), st['with_service'])
    if do == 'uninstall':
        return S.uninstall(st['purge'], st['with_service'])
    if do == 'newer':
        return S.newer(st['a'], st['b'])
    if do == 'git_source':
        return S.git_source(at(st['src']))
    if do == 'latest_release':
        return list(S.latest_release(st['cfg']))
    if do == 'fetch_release':
        return S.fetch_release(st['v'], st['tar'], st['sha'])
    if do == 'upgrade':
        return S.upgrade(st['argv'])
    if do == 'main':
        return S.main([at(a) for a in st['argv']])
    raise Sealed(f'no such step: {do}')


def run_case(case):
    CASE.clear()
    CASE.update(case)
    point(case)
    out = []
    for st in case['steps']:
        for l in (RAN, SLEPT, BECAME, FETCHED):
            l.clear()
        check_sealed()  # (before every step: each calls install, uninstall, service, serve_https or relays_off, or may)
        o, e = io.StringIO(), io.StringIO()
        value, raised, code = None, None, 0
        with contextlib.redirect_stdout(o), contextlib.redirect_stderr(e):
            try:
                value = done_of(step(st))
            except SystemExit as x:  # (as the interpreter ends with it: words go to stderr, and the code is 1)
                if isinstance(x.code, int):
                    code = x.code
                elif x.code is not None:
                    print(x.code, file=sys.stderr)
                    code = 1
            except Sealed:
                raise
            except Exception as x:
                raised = [type(x).__name__, str(x).replace(CASE['root'], '<root>')]
        check_sealed()
        root = CASE['root']
        out.append({'value': value, 'out': o.getvalue().replace(root, '<root>'), 'err': e.getvalue().replace(root, '<root>'),
                    'code': code, 'raised': raised, 'ran': list(RAN), 'slept': list(SLEPT), 'became': list(BECAME),
                    'fetched': [[u.replace(root, '<root>'), h, t] for u, h, t in FETCHED], 'tree': tree(root)})
    return out


if MODE == 'places':
    # (the constants as loading the program makes them from its environment: nothing of it is called)
    S = load(sys.argv[1])
    print(json.dumps({'share': S.SHARE, 'bin': S.BIN, 'unit': S.UNIT, 'log': S.LOG, 'grants': S.GRANTS, 'wasm': S.WASM,
                      'conf': S.CONF, 'cache': S.CACHE, 'relays': S.RELAYS, 'access': S.ACCESS, 'mail': S.A.HOME,
                      'tasks': S.A.TASKS, 'record': S.K.PATH, 'mac': S.MAC, 'path': os.environ.get('PATH', '/usr/bin:/bin')}))
elif MODE == 'members':
    # (raw tar bytes read by tarfile, a file each: its members, or what it raised)
    got = []
    for path in sys.argv[3:]:
        with open(path, 'rb') as f:
            data = f.read()
        try:
            with tarfile.open(fileobj=io.BytesIO(data), mode='r:') as t:
                got.append([[m.name, m.type[0] if m.type else 0, m.size, m.mode, float(m.mtime)] for m in t.getmembers()])
        except Exception as e:
            got.append([type(e).__name__, str(e)])
    print(json.dumps(got))
elif MODE == 'archives':
    print(json.dumps(archives(sys.argv[3], sys.argv[4], sys.argv[5])))
elif MODE == 'readplist':
    with open(sys.argv[3], 'rb') as f:
        print(json.dumps(plistlib.load(f)))
elif MODE == 'run':
    # (the recorders go in before anything of the program is called: loading it runs its module's code only)
    S = load(sys.argv[1])
    ORIG_RUN = S.run
    _orig_http_json = S.http_json

    def rec_http_json(*a, **k):
        return _orig_http_json(*a, **k)  # (the Python's own, whose one way out, urlopen, is the recorder)

    S.run = rec_run
    S.tailscale = rec_tailscale
    S.http_json = rec_http_json
    urllib.request.urlopen = rec_urlopen
    os.execv = rec_execv
    time.sleep = rec_sleep
    subprocess.Popen = Guarded
    with open(sys.argv[3], encoding='utf-8') as f:
        cases = json.load(f)
    got = {}
    for case in cases:
        got[case['name']] = run_case(case)
    with open(sys.argv[4], 'w', encoding='utf-8') as f:
        json.dump(got, f, ensure_ascii=False)
