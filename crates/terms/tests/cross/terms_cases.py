"""The Python's side of the cross test (crates/terms/tests/cross.rs): terms.py run on the table of cases given, with a
stand-in for amail's process helpers (a table of processes) and for run() (it records and answers by rules, and runs
nothing). Writes, for every case, what each call returned and every command line built, with its time limit and its
environment (as what differs from this process's own).

    python3 terms_cases.py <terms.py> <cases.json> <cache folder> <wasm> <out.json>
"""
import importlib.machinery
import importlib.util
import json
import os
import subprocess
import sys
import time


def load(path):
    loader = importlib.machinery.SourceFileLoader('terms', path)
    m = importlib.util.module_from_spec(importlib.util.spec_from_loader('terms', loader))
    loader.exec_module(m)
    return m


T = load(sys.argv[1])
with open(sys.argv[2]) as f:
    CASES = json.load(f)
CACHE, WASM, OUT = sys.argv[3], sys.argv[4], sys.argv[5]
time.sleep = lambda s: None  # (what waits, waits for nothing here: the stand-ins answer at once)


class A:
    def __init__(self, table, mac):
        self.table, self.order, self.MAC = {}, [], mac
        self.add(table)

    def add(self, ps):
        for p in ps or []:
            self.table[p['pid']] = p
            self.order.append(p['pid'])

    def find(self, pid):
        try:
            return self.table.get(int(pid))
        except (TypeError, ValueError):
            return None

    def pids(self):
        return list(self.order)

    def proc(self, pid):
        p = self.find(pid)
        return (p['comm'], p.get('ppid', 0), p.get('start', 0)) if p else None

    def proc_args(self, pid):
        p = self.find(pid)
        return list(p['args']) if p and p.get('args') is not None else None

    def proc_env(self, pid):
        p = self.find(pid)
        return dict(p.get('env') or {}) if p else {}

    def proc_cwd(self, pid):
        p = self.find(pid)
        return p.get('cwd') if p else None

    def proc_exe(self, pid):
        p = self.find(pid)
        return p.get('exe', '') if p else ''

    def proc_nfiles(self, pid):
        p = self.find(pid)
        return p.get('nfiles') if p else None

    def proc_nofile(self, pid):
        p = self.find(pid)
        return p.get('nofile') if p else None

    def ancestors(self, pid=None):
        pid, out = pid or 0, []
        while pid and pid > 1 and len(out) < 30:
            p = self.proc(pid)
            if not p:
                break
            out.append((pid, p[0]))
            pid = p[1]
        return out


def envdiff(env):
    if env is None:
        return None
    return {'set': {k: env[k] for k in sorted(env) if os.environ.get(k) != env[k]}, 'unset': sorted(k for k in os.environ if k not in env)}


def norm(v):
    if isinstance(v, subprocess.CompletedProcess):
        return [v.returncode, v.stdout, v.stderr]
    if isinstance(v, (tuple, list)):
        return [norm(x) for x in v]
    if isinstance(v, (set, frozenset)):
        return sorted(norm(x) for x in v)
    if isinstance(v, dict):
        return {str(k): norm(x) for k, x in v.items()}
    return v


def tree(path):
    out = []
    for root, dirs, files in os.walk(path):
        dirs.sort()
        for f in sorted(files):
            p = os.path.join(root, f)
            with open(p) as h:
                out.append([os.path.relpath(p, path), h.read()])
    return out


def room(session, what='client'):
    with T.ROOM:
        return T.zellij_room(session, what)


CALLS = {
    'client_session': lambda a: T.client_session(a),
    'zellij_clients': lambda ps: T.zellij_clients(ps),
    'zellij_sessions': lambda ps=None: T.zellij_sessions(ps),
    'procs': lambda: T.procs(),
    'bg_shells': lambda parents: T.bg_shells(parents),
    'environ': lambda pid: T.environ(pid),
    'place_of': lambda pid: T.place_of(pid),
    'place_from': lambda e: T.place_from(e),
    'term_env': lambda more: envdiff(T.term_env(**more)),
    'default_lang': lambda: T.default_lang(),
    'zellij_cache_roots': lambda: T.zellij_cache_roots(),
    'zellij_saved': lambda g: T.zellij_saved(g),
    'set_aside_saved': lambda g: T.set_aside_saved(g),
    'tmux.sockets': lambda: T.TMUX.sockets(),
    'tmux.names': lambda sock: T.TMUX.names(sock),
    'tmux.place': lambda sock, pane: T.TMUX.place(sock, pane),
    'tmux.sessions': lambda: T.TMUX.sessions(),
    'tmux.clients': lambda: T.TMUX.clients(),
    'tmux.focus': lambda loc, via=None: T.TMUX.focus(loc, via),
    'tmux.title': lambda loc, text: T.TMUX.title(loc, text),
    'tmux.type': lambda loc, text, enter: T.TMUX.type(loc, text, enter),
    'tmux.new': lambda name, tab, cwd, env, argv: T.TMUX.new(name, tab, cwd, env, argv),
    'env_of': lambda pid, key: T.env_of(pid, key),
    'cwd_of': lambda pid: T.cwd_of(pid),
    'zj': lambda s, args, timeout=5: T.zj(s, *args, timeout=timeout),
    'zellij_server': lambda s: T.zellij_server(s),
    'zellij_room': room,
    'zellij_marked': lambda s, m: T.zellij_marked(s, m),
    'focused': lambda s: T.focused(s),
    'focus_in': lambda s, p: T.focus_in(s, p),
    'marked': lambda m: T.marked(m),
    'plugin_v': lambda: T.plugin_v(),
    'clients_of': lambda s: T.clients_of(s),
    'plugin': lambda s, text, client=None: T.plugin(s, text, client),
    'ask_grant': lambda s: T.ask_grant(s),
    'in_view': lambda loc: T.in_view(loc),
    'origin_of': lambda pid: T.origin_of(pid),
    'go_to': lambda loc, via=None: T.go_to(loc, via),
    'jump': lambda loc, via=None: T.jump(loc, via),
    'term_argv': lambda loc: T.term_argv(loc),
    'pane_screen': lambda loc: T.pane_screen(loc),
    'zellij_bring': lambda loc, before: T.zellij_bring(loc, before),
    'loc_of': lambda t: T.loc_of(t),
    'there': lambda loc: T.there(loc),
    'pane_action': lambda loc, verb, args: T.pane_action(loc, verb, *args),
    'type_in': lambda loc, text, enter, attached=True: T.type_in(loc, text, enter, attached),
    'rename_pane': lambda loc, title: T.rename_pane(loc, title),
    'attach_words': lambda loc: T.attach_words(loc),
    'enter': lambda loc: T.enter(loc),
    'slug': lambda name, fallback='sturnus': T.slug(name, fallback),
    'kdl': lambda s: T.kdl(s),
    'way.label': lambda key: T.WAYS[key].label(),
    'way.group': lambda key, space, kept, prefer=None: T.WAYS[key].group(space, kept, prefer),
    'way.start': lambda key, *a: T.WAYS[key].start(*a),
    'way.usable': lambda key: T.WAYS[key].usable(),
    'way': lambda cfg, group='': T.way(cfg, group).key,
    'WAYS': lambda: list(T.WAYS),
    'file': lambda path: open(path).read(),
    'tree': tree,
}


def put(v):
    """The case's own cache in place of @CACHE, in what a call is given."""
    if isinstance(v, str):
        return v.replace('@CACHE', CACHE_NOW)
    if isinstance(v, list):
        return [put(x) for x in v]
    if isinstance(v, dict):
        return {k: put(x) for k, x in v.items()}
    return v


out = []
for i, case in enumerate(CASES):
    CACHE_NOW = os.path.join(CACHE, str(i))
    was = {k: os.environ.get(k) for k in list((case.get('env') or {}).get('set', {})) + list((case.get('env') or {}).get('unset', []))}
    os.environ.update((case.get('env') or {}).get('set', {}))
    for k in (case.get('env') or {}).get('unset', []):
        os.environ.pop(k, None)
    a = A(case.get('procs') or [], case.get('mac', sys.platform == 'darwin'))
    lang = case.get('lang', 'zh')
    config = case.get('config') or {}
    T.setup(a, lambda zh, en: en if lang == 'en' else zh, lambda: config, CACHE_NOW, WASM, '0.0.0-test')
    T.TMUX = T.Tmux()
    T._zj_ours.clear()
    T.ROOM_TAKEN.clear()
    T.plugin_v.cache_clear()
    T.default_lang.cache_clear()
    calls, rules = [], case.get('rules') or []

    def run(argv, timeout=10, **kw):
        calls.append({'argv': list(argv), 'timeout': timeout, 'env': envdiff(kw.get('env'))})
        for r in rules:
            p = r['prefix']
            if len(p) <= len(argv) and all(x == '*' or x == y for x, y in zip(p, argv)):
                a.add(r.get('adds'))
                return subprocess.CompletedProcess(argv, r.get('rc', 0), r.get('out', ''), r.get('err', ''))
        return subprocess.CompletedProcess(argv, 1, '', '')
    T.run = run
    results = []
    for call in case['calls']:
        try:
            results.append(norm(CALLS[call[0]](*put(call[1:]))))
        except Exception as e:  # (what the Python raises is said, not hidden)
            results.append({'raised': type(e).__name__, 'why': str(e)})
    text = json.dumps({'name': case['name'], 'results': results, 'calls': calls}, ensure_ascii=False)
    out.append(json.loads(text.replace(CACHE_NOW, '@CACHE')))
    for k, v in was.items():
        if v is None:
            os.environ.pop(k, None)
        else:
            os.environ[k] = v

with open(OUT, 'w') as f:
    json.dump(out, f, ensure_ascii=False, indent=1)
