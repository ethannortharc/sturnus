//! The Python's side of the cross test: the deck's methods of the matters' part (`S.Deck`'s, bound to a plain object as
//! the Python's tests bind them) on a real record of matters and real teams, run on a plan of steps. `ask_model`,
//! `act`, `launch`, `new_session`, `stop`, `web_probe`, `web_way`, `web_relay`, amail's tasks, the bot's look-ups and the
//! clock are put in their places by functions that give the plan's answers and keep what they were asked. No agent is
//! started, no model asked, no address reached: `S.DRY` is asserted, and the teams start their sessions through the
//! recorder of `new_session`.

pub const SIDE: &str = r#"
import builtins, importlib.machinery, importlib.util, json, os, subprocess, sys, threading, time


def load(name, path):
    loader = importlib.machinery.SourceFileLoader(name, path)
    module = importlib.util.module_from_spec(importlib.util.spec_from_loader(name, loader))
    loader.exec_module(module)
    return module


S = load('sturnus', os.environ['STURNUS_PY'])
assert S.DRY, 'a deck to try things on: it types into no pane and ends no process'
plan = json.load(open(sys.argv[2], encoding='utf-8'))
ROOT = os.environ['ROOT']

# (the clock: the plan's)
CLOCK = [0.0]
_sleep = time.sleep
time.time = lambda: CLOCK[0]

ANS, ASKED, SAID, LAUNCHED, STARTED, STOPPED, NOTES, DONE, PROBED, RELAYED, BOTCALLS = ([] for _ in range(11))
QUERIES, TASKS = [0], []
SAY, LAUNCH, NEW, SCOPE, PROBE, WAY = [{'ok': True, 'r': ''}], [{'ok': True, 'r': {'msg': 'started'}}], [{'mode': 'kept'}], [None], [{'ok': True, 'why': '', 'status': 200}], [{}]
BOT = {'read': None, 'found': [], 'take': None}


def raised(a):
    return getattr(builtins, a[0])(a[1])


def fake_model(prompt, cfg, role='summary', m=None, key=None, timeout=None, search=False):
    ASKED.append([role, prompt, timeout])
    a = ANS.pop(0) if ANS else {'raise': ['RuntimeError', 'no answer left']}
    if 'raise' in a:
        raise raised(a['raise'])
    return a['say']


S.ask_model = fake_model


def tasks_query(scope=None, closed=False, q=None, limit=500, wait=5, archived=False):
    assert (closed, limit, archived) == (True, 20000, None)
    QUERIES[0] += 1
    return json.loads(json.dumps(TASKS))


def task_do(op):
    DONE.append(op)
    return f't-{len(DONE)}'


S.A.tasks_query, S.A.task_do = tasks_query, task_do
S.web_probe = lambda url, origin='', verify=True, owns=(): (PROBED.append([url, origin, verify, list(owns)]), dict(PROBE[0]))[1]


class D:
    pass


for f in ('matters_live', 'matters_tasks', 'show_page', 'matter_say', 'matter_session', 'shown', 'reads', 'card_called', 'secretary_tell', 'secretary_team',
          'team_step', 'secretary_work', 'next_go', 'secretary_answer', 'matter_act', 'team_start', 'team_say', 'team_standing', 'team_stop', 'team_act',
          'is_deck', 'is_near'):
    setattr(D, f, getattr(S.Deck, f))

d = D()
d.cfg = S.config()
d.book = S.K.Book(os.path.join(ROOT, 'state', 'sessions.db'))
d.matters = S.MT.Matters(d.book, roots=S.MT.Roots(ROOT), key_of=lambda root: S.A.key_of('p', os.path.join(root, '.git')))
d.matters.settle()
d.matters_tasks_at, d.matters_tasks_got = 0, []
d.matter_lock = threading.Lock()
d.shows = []
d.remembered = S.MT.Remembered(claude=os.path.join(ROOT, 'none'), codex=os.path.join(ROOT, 'none'))
d.team_began, d.team_seen = {}, set()
d.teams = S.TM.Teams(d.book, d.team_start, d.team_say, d.team_standing, d.team_stop, home=os.path.join(ROOT, 'state', 'teams'), own='')
d.kept, d.everyone = {}, []
d.find = lambda sid: {'id': sid}
d.note = lambda text, ok=True: NOTES.append([text, ok])


def act(what, b):
    assert what == 'say'
    SAID.append(json.loads(json.dumps(b)))
    a = SAY[0]
    if 'raise' in a:
        raise raised(a['raise'])
    return a['ok'], json.loads(json.dumps(a['r']))


def launch(kid, prompt='', group='', kind='', force=False):
    LAUNCHED.append([kid, prompt])
    return LAUNCH[0]['ok'], json.loads(json.dumps(LAUNCH[0]['r']))


def new_session(b):
    STARTED.append(json.loads(json.dumps(b)))
    if NEW[0]['mode'] == 'kept':  # (as the deck makes one: a session that lasts, listed at once)
        kid = f'k{len(STARTED)}'
        d.kept.setdefault(kid, {})
        return True, {'kept': kid}
    return NEW[0]['ok'], json.loads(json.dumps(NEW[0]['r']))


d.act, d.launch, d.new_session = act, launch, new_session
d.stop = lambda s, kid=None, why='stopped': STOPPED.append([s['id'], kid])
d.scope_at = lambda folder: tuple(SCOPE[0]) if SCOPE[0] else None
d.web_way = lambda url, origin='': dict(WAY[0])
d.web_relay = lambda url, on=True, origin='': (RELAYED.append([url, on, origin]), (True, ''))[1]


def bot_read(text, m=None, key=None):
    BOTCALLS.append(['read', text])
    a = BOT['read']
    if a is None:
        raise RuntimeError('no script')
    if 'raise' in a:
        raise raised(a['raise'])
    return json.loads(json.dumps(a['j'])), json.loads(json.dumps(a['steps']))


d.bot_read = bot_read
d.steps_said = lambda steps: [{'tool': s['tool'], 'arg': str((s.get('args') or {}).get('id') or '')} for s in steps]
d.found_pages = lambda mid: (BOTCALLS.append(['found', mid]), json.loads(json.dumps(BOT['found'])))[1]
d.product_found = lambda mid, url: (BOTCALLS.append(['take', mid, url]), BOT['take'])[1]
S.DECK = d

NAMES = {}


def sub(v):
    """The plan's names put in: '$x' is what was saved as x (inside a text too, the longest names first); '$R' the
    test's folder."""
    if isinstance(v, str):
        if v.startswith('$') and v[1:] in NAMES:
            return NAMES[v[1:]]
        for k in sorted(NAMES, key=len, reverse=True):
            if isinstance(NAMES[k], str):
                v = v.replace('$' + k, NAMES[k])
        return v.replace('$R', ROOT)
    if isinstance(v, list):
        return [sub(x) for x in v]
    if isinstance(v, dict):
        return {k: sub(x) for k, x in v.items()}
    return v


def call(f):
    try:
        return f()
    except Exception as e:
        return {'raised': f'{type(e).__name__}: {e}'}


def tup(t):
    return None if t is None else list(t)


def route(path):
    h = S.Handler.__new__(S.Handler)
    h.path, h.headers, got = path, {}, []

    def send_json(obj, code=200, cookie=None, apart=None):
        if apart and code == 200 and isinstance(obj, dict):  # (as the answer is written: the key apart last)
            obj = {**{k: v for k, v in obj.items() if k != apart}, apart: obj.get(apart)}
        got.append([code, obj])
    h.send_json, h.gate = send_json, (lambda: True)
    h.do_GET()
    return got[0]


def wait(aid):
    for _ in range(400):
        v = d.matters.ask(aid)
        if v['state'] != 'answering':
            return v
        _sleep(.025)
    raise SystemExit('the answer never came')


GIT = {**os.environ, 'GIT_AUTHOR_DATE': '2026-01-01T00:00:00Z', 'GIT_COMMITTER_DATE': '2026-01-01T00:00:00Z'}

out = []
for st in plan:
    st = sub(st)
    do, r = st['do'], None
    S._REQ.lang = st.get('lang')
    if do == 'clock':
        CLOCK[0] = st['t']
    elif do == 'cfg':
        d.cfg.update(st['set'])
    elif do == 'answers':
        ANS[:] = st['list']
    elif do == 'tasks':
        TASKS[:] = st['list']
        d.matters_tasks_at = 0
    elif do == 'live':
        d.kept, d.everyone = st['kept'], st['everyone']
    elif do == 'say_answer':
        SAY[0] = st['a']
    elif do == 'launch_answer':
        LAUNCH[0] = st['a']
    elif do == 'new_answer':
        NEW[0] = st['a']
    elif do == 'scope':
        SCOPE[0] = st['v']
    elif do == 'probe':
        PROBE[0] = st['a']
    elif do == 'way':
        WAY[0] = st['v']
    elif do == 'runner':
        S.AG.RUNNERS[st['source']] = object()
    elif do == 'bot':
        BOT.update(st['set'])
    elif do == 'sql':
        with d.book.tx() as c:
            c.execute(st['q'], st.get('args') or [])
    elif do == 'repo':
        repo = os.path.join(ROOT, st['path'])
        os.makedirs(repo, exist_ok=True)
        for name, text in (st.get('files') or {}).items():
            os.makedirs(os.path.dirname(os.path.join(repo, name)), exist_ok=True)
            with open(os.path.join(repo, name), 'w') as f:
                f.write(text)
        for a in (['init', '-q', '-b', 'main'], ['add', '-A'], ['-c', 'user.name=T', '-c', 'user.email=t@example.invalid', 'commit', '-q', '--allow-empty', '-m', 'base']):
            subprocess.run(['git', '-C', repo, *a], check=True, capture_output=True, env=GIT)
        mid = S.MT.Matters.mid('repo', repo)
        with d.book.tx() as c:
            c.execute("INSERT INTO matters (id, kind, key, title, made) VALUES (?, 'repo', ?, ?, ?)", (mid, repo, st['title'], time.time()))
        NAMES[st['save']] = mid
        r = mid
    elif do == 'add':
        r = d.matters.add(st['title'])
        NAMES[st['save']] = r
    elif do == 'space':
        r = d.book.space_add(st['name'], st['paths'])
        NAMES[st['save']] = r
    elif do == 'space_set':
        d.book.space_set(st['id'], archived=st['archived'])
    elif do == 'mkdir':
        os.makedirs(st['path'], exist_ok=True)
    elif do == 'live?':
        r = d.matters_live()
    elif do == 'tasks?':
        r = d.matters_tasks()
    elif do == 'act':
        r = call(lambda: list(d.matter_act(st['b'])))
    elif do == 'say':
        r = call(lambda: list(d.matter_say(st['mid'], st['text'], exact=st.get('exact', False))))
    elif do == 'session':
        r = call(lambda: d.matter_session(st['mid']))
    elif do == 'shown':
        r = d.shown(st['card'], st['span'], st['matter'], st.get('page'), st['why'])
    elif do == 'reads':
        r = d.reads(st['role'])
    elif do == 'card':
        r = call(lambda: (lambda x: x and list(x))(d.card_called(st['text'], st['only'], own=st['own'])))
    elif do == 'tell':
        r = call(lambda: (lambda x: x and list(x))(d.secretary_tell(st['text'], keep=st['keep'])))
    elif do == 'show':
        r = call(lambda: d.show_page(st['r'], st.get('ss'), st['now']))
    elif do == 'shows':
        r = d.shows
    elif do == 'team':
        r = call(lambda: list(d.team_act(st['b'])))
    elif do == 'team_start':
        r = d.team_start(st['kind'], st['cwd'], st['prompt'], st['title'])
    elif do == 'team_say':
        r = d.team_say(st['kid'], st['text'])
    elif do == 'standing':
        r = list(d.team_standing(st['kid']))
    elif do == 'team_stop':
        r = d.team_stop(st['kid'])
    elif do == 'job':
        j = d.teams.job(st['id'])
        r = j and {k: j[k] for k in st['keys']}
    elif do == 'wait':
        r = wait(st['ask'])
    elif do == 'ask':
        r = d.matters.ask(st['id'])
    elif do == 'get':
        r = call(lambda: route(st['path']))
    elif do == 'record':
        with d.book.read() as c:
            r = {t: [dict(x) for x in c.execute(f'SELECT * FROM {t} ORDER BY rowid')] for t in st['tables']}
    elif do == 'save':
        v = out[-1]['r']
        try:
            for k in st['path']:
                v = v[k]
        except (KeyError, IndexError, TypeError):
            raise SystemExit(f"step {len(out)}: no {st['path']} in {json.dumps(out[-1]['r'], ensure_ascii=False)[:600]}")
        NAMES[st['name']] = v
    elif do == 'calls':
        r = {'said': SAID[:], 'launched': LAUNCHED[:], 'started': STARTED[:], 'stopped': STOPPED[:], 'notes': NOTES[:], 'done': DONE[:], 'queries': QUERIES[0],
             'probed': PROBED[:], 'relayed': RELAYED[:], 'asked': ASKED[:], 'bot': BOTCALLS[:]}
        for x in (SAID, LAUNCHED, STARTED, STOPPED, NOTES, DONE, PROBED, RELAYED, ASKED, BOTCALLS):
            x.clear()
        QUERIES[0] = 0
    else:
        raise SystemExit(f'no such step: {do}')
    # (as it is now: what a step gave may be changed in place by a later one)
    out.append(json.loads(json.dumps({'r': r}, ensure_ascii=False)))
sys.stdout.write(json.dumps(out, ensure_ascii=False))
"#;
