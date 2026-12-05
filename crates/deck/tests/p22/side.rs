//! The Python's side of the cross test: the bot's methods of `S.Deck` (`tools`, `run_job`, `look_*`, `bot_read`,
//! `found_pages`, `steps_said`, `product_found`, and `act` for `models_test`, with `model_from`) bound to a plain
//! object as the Python's `BotLooksFirst` binds them, on a real record of matters and a real `Shelf`, run on a plan of
//! steps; and the module functions `folder_about`, `built_pages`, `mentioned_addresses`, `servers_in`, `listens`. In
//! the places of `listening`, `T.cwd_of`, `A.proc_args`, `web_probe`, `claude_login`, `plain_dir`, `AG.run`,
//! `ask_model` and the clock are functions that give the plan's answers and keep what they were asked: no agent is
//! started, no model asked, no address reached. `S.DRY` is asserted.
//!
//! `seed` makes the record both sides start from: the matters, their pages, a session that lasts and what was said in
//! it, all at times by the plan's clock.

pub const SIDE: &str = r#"
import builtins, importlib.machinery, importlib.util, json, os, sys, time


def load(name, path):
    loader = importlib.machinery.SourceFileLoader(name, path)
    module = importlib.util.module_from_spec(importlib.util.spec_from_loader(name, loader))
    loader.exec_module(module)
    return module


S = load('sturnus', os.environ['STURNUS_PY'])
assert S.DRY, 'a deck to try things on: it types into no pane and ends no process'
ROOT = os.environ['ROOT']
T = float(os.environ['CLOCK'])
key_of = lambda root: S.A.key_of('p', os.path.join(root, '.git'))
mode = sys.argv[2]  # (sys.argv[1] is this file: see `python`)

if mode == 'seed':
    book = S.K.Book(sys.argv[3])
    M = S.MT.Matters(book, roots=S.MT.Roots(ROOT), key_of=key_of)
    M.settle()
    mid = lambda p: M.mid('repo', os.path.join(ROOT, p))
    with book.tx() as c:
        for i, (m, kind, key, title, made, into, hidden) in enumerate([
                (mid('game'), 'repo', f'{ROOT}/game', 'touhu', T - 86400, None, None),
                (mid('bench'), 'repo', f'{ROOT}/bench', '', T - 7200, None, None),
                (mid('plain'), 'repo', f'{ROOT}/plain', 'plain', T - 100, None, None),
                ('m-hand', 'hand', 'x', 'Moving house', T - 5000, None, None),
                ('m-hidden', 'hand', 'y', 'Hidden one', T - 50, None, T - 10),
                ('m-merged', 'hand', 'z', 'Merged one', T - 60, mid('game'), None),
                (mid('gone'), 'repo', f'{ROOT}/gone', 'gone', T - 70, None, None),
                (mid('home/code/inhome'), 'repo', f'{ROOT}/home/code/inhome', '', 0, None, None)]):
            c.execute('INSERT INTO matters (id, kind, key, title, pos, made, into_, hidden) VALUES (?, ?, ?, ?, ?, ?, ?, ?)', (m, kind, key, title, i + 1, made, into, hidden))
        for m, name, url, made, by in [(mid('game'), '控制台', 'http://127.0.0.1:5173/', T - 500, 'claude-x'), (mid('game'), '', 'http://127.0.0.1:5175/', T - 480, ''),
                                       ('m-merged', '看板', 'http://127.0.0.1:5174/board', T - 450, ''), ('m-hidden', 'gone page', 'http://127.0.0.1:5176/', T - 440, '')]:
            c.execute('INSERT INTO pages (matter, name, url, made, at, by) VALUES (?, ?, ?, ?, ?, ?)', (m, name, url, made, made, by))
        for kid, title, archived, at in [('k1', 'Building the game', None, T - 600), ('k2', 'Old one', T - 100, T - 90000)]:
            c.execute("INSERT INTO kept (id, title, folder, kind, name, made, at, archived) VALUES (?, ?, ?, 'claude', ?, ?, ?, ?)", (kid, title, f'{ROOT}/game', f'claude-{kid}', at - 100, at, archived))
            c.execute("INSERT INTO went (kept, seg, n, matter, how, at) VALUES (?, 1, 1, ?, 'steps', ?)", (kid, mid('game'), at))
        for kid, text, at in [('k1', 'make the page load faster', T - 600), ('k2', 'an older word about 投壶 and the board', T - 90000)]:
            c.execute("INSERT INTO said (kept, seg, n, who, text, at) VALUES (?, 1, 1, 'user', ?, ?)", (kid, text, at))
    sys.exit(0)

plan = json.load(open(sys.argv[3], encoding='utf-8'))
CLOCK = [T]
time.time = lambda: CLOCK[0]

LIVE, TASKS, STATE, LISTEN, LOGIN, SCRIPT, ANSWER = [{}], [[]], [{}], [[]], [None], [None], [None]
CWD, ARGS, PROBE = {}, {}, {}
JOBS, ASKED, PROBED = [], [], []

S.listening = lambda: [tuple(x) for x in LISTEN[0]]
S.T.cwd_of = lambda pid: CWD.get(str(pid))
S.A.proc_args = lambda pid: ARGS.get(str(pid))
S.web_probe = lambda url, *a, **k: (PROBED.append(url), dict(PROBE.get(url) or {'ok': True, 'why': '', 'status': 200}))[1]
S.claude_login = lambda: LOGIN[0]
S.plain_dir = lambda: os.path.join(ROOT, 'look')


def fake_run(runner, job, runs, url, here, cwd, env_more=None):
    """`AG.run`, as it runs an agent given its tools as functions: the plan's script calls them, then answers."""
    JOBS.append({'source': runner, 'prompt': job.prompt, 'tools': [t.spec() for t in job.tools], 'model': job.model, 'timeout': float(job.timeout),
                 'steps': job.steps, 'key': job.key, 'url': job.url, 'deck': url, 'cwd': cwd, 'env': [[k, v] for k, v in env_more.items()] if env_more else None})
    tok = runs.open(job)
    try:
        sc = SCRIPT[0] or {}
        for name, args in sc.get('calls') or []:
            runs.call(tok, name, args)
        if 'raise' in sc:
            raise getattr(builtins, sc['raise'][0])(sc['raise'][1])
        text = sc.get('answer', '')
    finally:
        steps = runs.close(tok)
    return text, steps


S.AG.run = fake_run


def fake_model(prompt, cfg, role='summary', m=None, key=None, timeout=None, search=False):
    ASKED.append([role, prompt, m, key])
    a = ANSWER[0] or {'raise': ['RuntimeError', 'no answer']}
    if 'raise' in a:
        raise getattr(builtins, a['raise'][0])(a['raise'][1])
    return a['say']


S.ask_model = fake_model


class D:
    pass


for f in ('tools', 'run_job', 'look_matters', 'look_matter', 'look_pages', 'look_sessions', 'look_search', 'look_remembered', 'bot_read', 'found_pages',
          'steps_said', 'product_found', 'model_from', 'act'):
    setattr(D, f, getattr(S.Deck, f))

d = D()
d.cfg = S.config()
d.book = S.K.Book(os.path.join(ROOT, 'state', 'py.db'))
d.matters = S.MT.Matters(d.book, roots=S.MT.Roots(ROOT), key_of=key_of)
d.matters.settle()
d.matters_live = lambda: json.loads(json.dumps(LIVE[0]))
d.matters_tasks = lambda: json.loads(json.dumps(TASKS[0]))
d.remembered = S.MT.Remembered(claude=os.path.join(ROOT, 'claude'), codex=os.path.join(ROOT, 'codex'))
d.agent_runs = S.AG.Runs()
d.shelf = S.Shelf(d.book)
d.find = lambda sid: None
d.state = {}
S.DECK = d


def sub(v):
    """'$ROOT' is the folder both sides stand in; '$KEY:<folder>' amail's key of a repository's tasks."""
    if isinstance(v, str):
        if v.startswith('$KEY:'):
            return key_of(os.path.join(ROOT, v[5:]))
        return v.replace('$ROOT', ROOT)
    if isinstance(v, list):
        return [sub(x) for x in v]
    if isinstance(v, dict):
        return {sub(k): sub(x) for k, x in v.items()}
    return v


def shown(r):
    return json.loads(json.dumps(r))


out = []
for step in plan:
    step = sub(step)
    if 'set' in step:
        s = step['set']
        if 'live' in s: LIVE[0] = s['live']
        if 'tasks' in s: TASKS[0] = s['tasks']
        if 'state' in s: d.state = s['state']
        if 'listening' in s: LISTEN[0] = s['listening']
        if 'cwd' in s: CWD.clear(); CWD.update(s['cwd'])
        if 'args' in s: ARGS.clear(); ARGS.update(s['args'])
        if 'probe' in s: PROBE.clear(); PROBE.update(s['probe'])
        if 'login' in s: LOGIN[0] = s['login']
        if 'script' in s: SCRIPT[0] = s['script']
        if 'answer' in s: ANSWER[0] = s['answer']
        if 'cfg' in s: d.cfg.update(s['cfg'])
        if 'clock' in s: CLOCK[0] = s['clock']
        out.append(None)
        continue
    S._REQ.lang = step.get('lang') or 'zh'
    do, jobs, asked = step['do'], len(JOBS), len(ASKED)
    try:
        if do == 'look':
            r = getattr(d, 'look_' + step['tool'])(step.get('args') or {})
        elif do == 'tool':
            ts = {t.name: t for t in d.tools()}
            r = ts[step['tool']].run(step.get('args') or {})
        elif do == 'tools':
            r = [t.spec() for t in d.tools(step.get('names'))]
        elif do == 'found':
            r = d.found_pages(step['mid'])
        elif do == 'take':
            r = d.product_found(step['mid'], step['url'])
        elif do == 'steps':
            r = d.steps_said(step['steps'])
        elif do == 'read':
            r = list(d.bot_read(step['text'], step.get('m'), step.get('key')))
        elif do == 'job':
            r = list(d.run_job(step['role'], step['prompt'], d.tools(step.get('names')), step.get('steps', 10), step.get('timeout', 150), m=step.get('m'), key=step.get('key')))
        elif do == 'test':
            r = list(d.act('models_test', step['body']))
        elif do == 'about':
            r = S.folder_about(step['folder'], step.get('most', 200))
        elif do == 'built':
            r = S.built_pages(step['folder'])
        elif do == 'mentioned':
            r = S.mentioned_addresses(step['folder'])
        elif do == 'servers':
            r = S.servers_in(step['folder'])
        elif do == 'listens':
            r = S.listens(step['url'])
        elif do == 'product':
            r = d.matters.product(step['mid'])
        elif do == 'meta':
            r = json.loads(d.book.meta('shelf') or 'null')
        else:
            raise SystemExit(f'no step {do!r}')
        r = shown(r)
    except Exception as e:
        r = {'raise': [type(e).__name__, str(e)]}
    out.append({'r': r, 'jobs': shown(JOBS[jobs:]), 'asked': shown(ASKED[asked:])})
d.shelf.stop()
json.dump(out, open(sys.argv[4], 'w', encoding='utf-8'), ensure_ascii=False)
"#;

/// The Python's `Shelf` serving a folder, sent raw requests one connection each (the client's writing side shut once
/// it is sent): `{port, answers}`, each answer as the bytes came (as latin-1 text).
pub const SHELF_SIDE: &str = r#"
import importlib.machinery, importlib.util, json, os, socket, sys


def load(name, path):
    loader = importlib.machinery.SourceFileLoader(name, path)
    module = importlib.util.module_from_spec(importlib.util.spec_from_loader(name, loader))
    loader.exec_module(module)
    return module


S = load('sturnus', os.environ['STURNUS_PY'])
book = S.K.Book(sys.argv[2])
shelf = S.Shelf(book)
port = shelf.serve(sys.argv[3])
out = []
for raw in json.load(open(sys.argv[4], encoding='utf-8')):
    c = socket.create_connection(('127.0.0.1', port), timeout=20)
    c.sendall(raw.replace('{port}', str(port)).encode('latin-1'))
    c.shutdown(socket.SHUT_WR)
    data = b''
    while True:
        try:
            chunk = c.recv(65536)
        except ConnectionResetError:
            break
        if not chunk:
            break
        data += chunk
    c.close()
    out.append(data.decode('latin-1'))
shelf.stop()
json.dump({'port': port, 'answers': out}, open(sys.argv[5], 'w', encoding='utf-8'))
"#;
