"""The Python's side of the command line's cross tests (crates/sturnus/tests/commands_cross.rs): this tree's sturnus
loaded as its tests load it, and `main` called with what a person types, every program it would run, the terminal it
would enter, the session it would launch, the model it would ask, amail's tasks and Tailscale replaced by recorders
that answer as the plan says. Nothing real is reached: no terminal, no agent, no browser, no model, no Tailscale.

    python3 -I commands_side.py <sturnus> make <record.db> <folder>    the record the cases are run on
    python3 -I commands_side.py <sturnus> run <plan.json> <out.json>    one command, as `python3 sturnus ...` runs it
    python3 -I commands_side.py <sturnus> cells <cases.json> <out.json> `cell(text, n)` of each case

Run with HOME, STURNUS_CONF, STURNUS_CACHE, STURNUS_TASKS, AMAIL_HOME, ZELLIJ_SOCKET_DIR and TMUX_TMPDIR in a
temporary folder.
"""
import contextlib
import importlib.machinery
import importlib.util
import io
import json
import os
import subprocess
import sys
import time
from datetime import datetime

loader = importlib.machinery.SourceFileLoader('sturnus', sys.argv[1])
S = importlib.util.module_from_spec(importlib.util.spec_from_loader('sturnus', loader))
loader.exec_module(S)
MODE = sys.argv[2]

# (this machine's tailnet is never asked: replaced before anything could ask it)
S.tailscale = lambda: None
S.tailnet_self = lambda: (None, None)


def T(y, m, d, h=12, mi=0):
    return datetime(y, m, d, h, mi).timestamp()


def make(db, base):
    """Sessions in each state, archived ones, titles long and wide, terminals in tmux (a server that has the pane, one
    that has lost it, a socket that is gone), in Zellij (none of whose servers runs here) and in no multiplexer; more
    than the forty `ls` shows; what was said on some days of November, for the reports."""
    b = S.K.Book(db)
    socks = {n: os.path.join(base, 'socks', n) for n in ('a', 'b', 'c')}
    os.makedirs(os.path.join(base, 'socks'), exist_ok=True)
    for n in ('a', 'b'):  # (c's socket is gone)
        open(socks[n], 'w').close()
    w1 = b.space_add('garden 园', ['/r/garden'], at=1000)
    w2 = b.space_add('A workspace with a very long name 很长的名字', ['/r/long'], at=1001)
    ids = {}

    def add(key, title, folder, kind, space=None, name='', at=0, state='stopped', term=None, archived=None):
        kid = b.add(title, folder, kind, space, name=name, at=at)
        with b.tx() as c:
            c.execute('UPDATE kept SET state = ?, archived = ?, at = ? WHERE id = ?', (state, archived, at, kid))
            for n, t in enumerate(term or [], 1):
                c.execute('INSERT INTO terms (kept, n, mux, grp, pane, sock, origin, began, ended) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)',
                          (kid, n, t.get('mux', ''), t.get('grp', ''), t.get('pane', ''), t.get('sock', ''), t.get('origin', ''),
                           at - 100 + n, t.get('ended')))
        ids[key] = kid

    tm = lambda sock, grp, pane, **k: {'mux': 'tmux', 'grp': f'tmux:{grp}', 'pane': pane, 'sock': socks[sock], **k}
    add('wide', '发布 0.9 版本：把手机上的配对和新的报告页一起做完', '/r/garden/app', 'claude', w1, at=T(2026, 12, 1, 10), state='working',
        term=[tm('a', 'garden', '%1')])
    add('long', 'Tidy the notes and write the README for the orchard project, all of it', '/r/long/notes', 'codex', w2,
        at=T(2026, 12, 1, 9), state='waiting', term=[tm('a', 'long', '%9')])
    add('named', '', '/r/else', 'codex', name='quiet-one', at=T(2026, 12, 1, 8), state='idle',
        term=[{'mux': 'zellij', 'grp': 'garden', 'pane': '3'}])
    add('bare', '', '/r/bare', 'claude', at=T(2026, 12, 1, 7))
    add('gone', 'Gone 不在', '/r/gone', 'claude', at=T(2026, 12, 1, 6), archived=T(2026, 12, 2))
    add('elsewhere', '在别处跑的', '/r/garden/x', 'claude', w1, at=T(2026, 11, 30, 9), state='working',
        term=[{'origin': 'Terminal.app'}])
    add('nowhere', 'no origin', '/r/garden/y', 'claude', w1, at=T(2026, 11, 30, 8), state='working', term=[{}])
    add('idle', 'tmux idle', '/r/garden/z', 'codex', w1, at=T(2026, 11, 30, 7), state='idle',
        term=[tm('b', 'st-b', '%3', ended=T(2026, 11, 29)), tm('b', 'st-b', '%2')])
    add('lost', 'tmux missing sock', '/r/garden/w', 'claude', at=T(2026, 11, 30, 6), state='working', term=[tm('c', 'gone', '%4')])
    add('same', '一模一样', '/r/same', 'claude', at=T(2026, 11, 29, 9))
    add('same2', '一模一样 too', '/r/same2', 'claude', at=T(2026, 11, 29, 9))  # (the same time as the one before)
    # (a session of Cursor's, no agent of the Rust's any more: one an earlier version kept is listed as any other)
    add('notes', 'More notes', '/r/notes', 'cursor', at=T(2026, 11, 28, 9), state='stopped',
        term=[tm('b', 'st-n', '%7', ended=T(2026, 11, 28, 10))])
    add('kept', 'Archived but running', '/r/kept', 'claude', at=T(2026, 12, 2, 9), state='working', term=[tm('b', 'st-k', '%3')],
        archived=T(2026, 12, 2, 10))
    add('edge', 'x' * 33 + '界', '/r/edge', 'claude', at=T(2026, 11, 27, 9))
    add('edge2', 'é' * 34, '/r/edge2', 'claude', at=T(2026, 11, 27, 8))
    add('odd', 'An odd state', '/r/odd', 'claude', at=T(2026, 11, 27, 7), state='starting', term=[tm('b', 'st-o', '%8')])  # (its pane is gone: shown stopped; were it there, the Python would stop at its state)
    for i in range(30):
        add(f'f{i}', f'filler {i} 填充', f'/r/fill/{i}', ['claude', 'codex', 'pi'][i % 3], w2 if i % 2 else None,
            at=T(2026, 10, 1) + i * 3600)
    n = {}

    def say(key, who, text, when, seg=1):
        kid = ids[key]
        n[(kid, seg)] = n.get((kid, seg), 0) + 1
        b.say(kid, seg, f'/t/{kid}-{seg}.jsonl', n[(kid, seg)], [{'who': who, 'text': text, 'at': when}])
    say('wide', 'user', '发 0.9', T(2026, 11, 24, 10))
    say('wide', 'tool', 'Bash(ls)', T(2026, 11, 24, 10, 1))
    say('wide', 'assistant', '0.9 已发布。', T(2026, 11, 24, 10, 5))
    say('long', 'user', 'tidy the notes', T(2026, 11, 25, 9))
    say('long', 'assistant', 'done', T(2026, 11, 25, 9, 30))
    say('named', 'user', '看看日志', T(2026, 11, 26, 9))
    say('idle', 'user', '十月的事', T(2026, 10, 5, 9))
    say('same', 'user', '去年的事', T(2025, 12, 30, 9))
    # (amail's tasks, as the reports are given them: ended, under way, waiting, put aside, across the days said on)
    tasks = [{'status': 'done', 'closed': T(2026, 11, 24, 15), 'at': T(2026, 11, 24, 15), 'scope_name': 'garden', 'title': '发布 0.9', 'now': '发了'},
             {'status': 'done', 'closed': None, 'at': T(2026, 11, 24, 16), 'title': '没有关上的时间'},
             {'status': 'doing', 'at': T(2026, 11, 25, 17), 'scope_name': 'garden 园', 'title': '在做', 'now': '现在\n这样', 'next': ''},
             {'status': 'waiting', 'at': T(2026, 11, 26, 10), 'title': '等他', 'next': '定'},
             {'status': 'backlog', 'at': T(2026, 11, 26, 11), 'title': '放着'},
             {'status': 'done', 'closed': T(2026, 10, 5, 12), 'at': T(2026, 10, 5, 12), 'title': '十月做完的'}]
    return {'ids': ids, 'tasks': tasks}


def run(plan):
    """`main(argv)` with the world the plan gives; what it printed and exited with, and what it asked of the world."""
    ran, entered, launched, marks, slept, asked = [], [], [], [], [], []
    for k, v in (plan.get('env') or {}).items():
        os.environ[k] = v

    def answer(argv):
        ran.append(list(argv))
        if argv[:2] == ['tmux', '-S'] and argv[3:4] == ['list-panes']:
            panes = (plan.get('panes') or {}).get(argv[2])
            return subprocess.CompletedProcess(argv, 0, panes, '') if panes is not None else subprocess.CompletedProcess(argv, 1, '', 'no server')
        said = (plan.get('said') or {}).get(argv[0])
        if said:
            return subprocess.CompletedProcess(argv, said[0], said[1], said[2])
        return subprocess.CompletedProcess(argv, 1, '', '')
    S.T.run = lambda argv, timeout=10, **kw: answer(argv)
    S.run = lambda argv, timeout=10, **kw: answer(argv)
    S.T.procs = lambda: []
    procs = plan.get('procs') or []
    S.procs = lambda: [{k: p[k] for k in ('pid', 'comm', 'args', 'start')} for p in procs]
    S.env_of = lambda pid, k: next((p.get('env') or {} for p in procs if p['pid'] == pid), {}).get(k)
    S.T.enter = lambda loc: (entered.append(loc), tuple(plan.get('enter') or [True, '']))[1]

    def launch(book, cfg, kid, prompt='', group='', prefer='', taken=(), kind=''):
        launched.append([kid, prefer, cfg.get('work_lang')])
        got = plan.get('launch') or {}
        if not got.get('ok'):
            return False, got.get('why', '')
        return True, {'msg': got['msg'], 'loc': got.get('loc'), 'marker': got['marker']}
    S.launch_session = launch
    found = plan.get('marked')  # (the call that finds the terminal: 1, 2, ...; none, never)

    def marked(marker):
        marks.append(marker)
        return found['loc'] if found and len(marks) >= found['after'] else None
    S.marked = marked
    S.time.sleep = lambda s: slept.append(s)
    ts = plan.get('tailnet') or {}
    S.tailnet_self = lambda: (ts.get('name'), ts.get('owner'))
    S._tailnet.update(ips=ts.get('ips') or [])
    S.VERSION, S.APP = plan['version'], plan['app']
    if 'mac' in plan:
        S.MAC = plan['mac']
    answers = plan.get('answers') or {}
    count = {}

    def ask_model(p, cfg, role='summary', m=None, key=None, timeout=None, search=False):
        asked.append([role, timeout, search, p])
        k = 'found' if search else 'plan' if p.startswith(plan.get('plan_head', '\0')) else p.split('（')[1].split('）')[0] if '（' in p else ''
        n = count[k] = count.get(k, 0) + 1
        got = answers.get(k)
        x = got[min(n, len(got)) - 1] if got else None
        if x is None:
            return json.dumps(plan['default'], ensure_ascii=False).replace('@label', k)
        if 'raise' in x:
            raise RuntimeError(x['raise'])
        if 'text' in x:
            return x['text']
        return json.dumps(x['json'], ensure_ascii=False)
    S.ask_model = ask_model
    S.A.tasks_query = lambda *a, **k: [dict(t) for t in plan.get('tasks') or []]
    out, err = io.StringIO(), io.StringIO()
    with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
        try:
            S.main(plan['argv'])
            code = 0
        except SystemExit as e:  # (as the interpreter ends with it: words go to stderr, and the code is 1)
            if e.code is None:
                code = 0
            elif isinstance(e.code, int):
                code = e.code
            else:
                print(e.code, file=sys.stderr)
                code = 1
    return {'out': out.getvalue(), 'err': err.getvalue(), 'code': code, 'ran': ran, 'entered': entered, 'launched': launched,
            'marks': len(marks), 'marked_with': sorted(set(marks)), 'slept': slept, 'asked': asked}


if MODE == 'make':
    got = make(sys.argv[3], sys.argv[4])
    print(json.dumps(got))
elif MODE == 'cells':
    with open(sys.argv[3], encoding='utf-8') as f:
        cases = json.load(f)
    with open(sys.argv[4], 'w', encoding='utf-8') as f:
        json.dump([S.cell(t, n) for t, n in cases], f, ensure_ascii=False)
elif MODE == 'run':
    with open(sys.argv[3], encoding='utf-8') as f:
        plan = json.load(f)
    with open(sys.argv[4], 'w', encoding='utf-8') as f:
        json.dump(run(plan), f, ensure_ascii=False)
