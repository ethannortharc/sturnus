//! The Python's side of the cross tests: the classes and the deck's methods of `sturnus`, run on a plan of steps, with
//! `ask_model`, `http_json`, amail's tasks, the clock, the ids and the pauses put in their places by functions that
//! give the plan's answers and keep what they were asked (as the Python's own tests replace module functions).

pub const SIDE: &str = r#"
import builtins, importlib.machinery, importlib.util, json, os, sys, time


def load(name, path):
    loader = importlib.machinery.SourceFileLoader(name, path)
    module = importlib.util.module_from_spec(importlib.util.spec_from_loader(name, loader))
    loader.exec_module(module)
    return module


S = load('sturnus', os.environ['STURNUS_PY'])
plan = json.load(open(sys.argv[2], encoding='utf-8'))

# (the clock, the ids, the pauses: the plan's)
CLOCK = [0.0]
time.time = lambda: CLOCK[0]
_strftime = time.strftime
time.strftime = lambda f, t=None: _strftime(f, time.localtime(CLOCK[0]) if t is None else t)
SLEPT = []
time.sleep = lambda s: SLEPT.append(s)
T = [0]


def token_hex(n=32):
    T[0] += 1
    return f'{T[0]:0{2 * n}x}'


S.secrets.token_hex = token_hex
S.uuid4hex = lambda: 'ab' * 12

# (a model: the plan's answers, and the prompts it was asked)
ANS, ASKED = [], []


def raised(a):
    return getattr(builtins, a[0])(a[1])


def fake_model(prompt, cfg, role='summary', m=None, key=None, timeout=None, search=False):
    ASKED.append([role, prompt])
    a = ANS.pop(0) if ANS else {'raise': ['RuntimeError', 'no answer left']}
    if 'raise' in a:
        raise raised(a['raise'])
    return a['say']


S.ask_model = fake_model

# (a service at an address: the plan's answers, and the calls made)
HTTP, CALLS = [], []


def fake_http(url, data=None, headers=None, method=None, timeout=90):
    CALLS.append([url, data.decode('latin-1') if data is not None else None, [[k, v] for k, v in (headers or {}).items()], method, timeout])
    a = HTTP.pop(0) if HTTP else {'raise': ['ConnectionRefusedError', 'nothing there']}
    if 'raise' in a:
        raise raised(a['raise'])
    if 'status' in a:
        raise RuntimeError(f'{a["status"]}: {a["body"][:240]}')
    if 'raw' in a:
        return json.loads(a['raw'].encode() or b'{}')
    return a['json']


S.http_json = fake_http

# (amail's tasks: the plan's, and what was asked of them)
TASKS, GONE, OPS = [], {}, []


def tasks_query(scope=None, closed=False, q=None, limit=500, wait=5, archived=False):
    OPS.append(['query', closed, archived, limit])
    return [json.loads(json.dumps(t)) for t in TASKS]


def tasks_gone(scope, n=20):
    OPS.append(['gone', scope, n])
    return list(GONE.get(scope, []))


def task_do(op):
    OPS.append(['do', op])


S.A.tasks_query, S.A.tasks_gone, S.A.task_do = tasks_query, tasks_gone, task_do


class D:
    pass


for f in ('assist', 'recommend', 'act', 'model_from', 'models_view', 'voice_view', 'review_cfg', 'ws_group', 'find', 'report'):
    setattr(D, f, getattr(S.Deck, f))


class Talk:
    def __init__(self, items):
        self.items = items

    def all(self):
        return list(self.items)


class P:
    def __init__(self, known):
        self.known = known


def new():
    d = D()
    d.cfg = S.config()
    d.sums, d.reports, d.stories, d.digests = S.Summaries(), S.Reports(), S.Stories(), S.Digests()
    d.all, d.state, d.talk, d.queue, d.projects, d.scopes = [], {'sessions': [], 'groups': {}}, Talk([]), [], P({}), {}
    d.scope_of = lambda s: tuple(d.scopes[s['id']]) if d.scopes.get(s['id']) else None
    d.reviews = S.RV.Reviews(S.K.Book(os.environ['REC']), lambda p: fake_model(p, None, 'report'), None, S.tasks_between, lambda: CLOCK[0])
    return d


def call(f):
    try:
        return f()
    except Exception as e:
        return {'raised': f'{type(e).__name__}: {e}'}


def text_of(p):
    try:
        with open(p, encoding='utf-8') as f:
            return f.read()
    except OSError:
        return None


d, CUTS = new(), S.Cuts()
out = []
for st in plan:
    do, r = st['do'], None
    S._REQ.lang = st.get('lang')
    if do == 'clock':
        CLOCK[0] = st['t']
    elif do == 'answers':
        ANS[:] = st['list']
    elif do == 'http':
        HTTP[:] = st['list']
    elif do == 'tasks':
        TASKS[:] = st['open']
        GONE.clear()
        GONE.update(st.get('gone') or {})
    elif do in ('write', 'append'):
        os.makedirs(os.path.dirname(st['path']), exist_ok=True)
        with open(st['path'], 'w' if do == 'write' else 'a', encoding='utf-8') as f:
            f.write(st['text'])
        if st.get('mtime') is not None:
            os.utime(st['path'], (st['mtime'], st['mtime']))
    elif do == 'remove':
        os.remove(st['path'])
    elif do == 'new':
        d = new()
    elif do == 'deck':
        d.all, d.talk, d.queue = st.get('all', d.all), Talk(st.get('talk', d.talk.items)), st.get('queue', d.queue)
        d.state = st.get('state', d.state)
        d.projects = P(st.get('known', d.projects.known))
        d.scopes = st.get('scopes', d.scopes)
    elif do == 'files':
        r = {n: text_of(n) for n in st['names']}
    elif do == 'sums.due':
        r = d.sums.due(st['s'], st['cfg'])
    elif do == 'sums.make':
        d.sums.make(st['s'], st['basis'], d.cfg)
        r = {'error': d.sums.error, 'busy': d.sums.busy, 'row': d.sums.data.get(st['s']['id'])}
    elif do == 'sums.open_asks':
        r = d.sums.open_asks(st['sid'])
    elif do == 'sums.ticked':
        r = d.sums.ticked(st['sid'], st['since'])
    elif do == 'sums.ask_done':
        r = list(d.sums.ask_done(st['aid']))
    elif do == 'sums.state':
        r = {'data': d.sums.data, 'asks': d.sums.asks, 'decisions': d.sums.decisions}
    elif do == 'reports.due':
        r = d.reports.due(st['s'])
    elif do == 'reports.last_due':
        r = d.reports.last_due(st['s'])
    elif do == 'reports.offered':
        r = call(lambda: S.Reports.offered(st['s'], st['key']))
    elif do == 'reports.make':
        got = call(lambda: d.reports.make(st['s'], d.cfg, st['decisions'], st.get('story'), tuple(st['scope']) if st.get('scope') else None))
        r = {'ret': got, 'error': d.reports.error, 'busy': d.reports.busy, 'row': d.reports.data.get(st['s']['id']), 'asked': sorted(d.reports.asked)}
    elif do == 'reports.ask':
        d.reports.asked.add(st['sid'])
    elif do == 'ops':
        r = list(OPS)
        OPS.clear()
    elif do == 'cuts':
        r = call(lambda: [dict(x) for x in CUTS.of(st['path'])])
    elif do == 'stories.todo':
        t = call(lambda: d.stories.todo(st['s']))
        r = t if t is None or isinstance(t, dict) else [t[0], t[1]]
    elif do == 'stories.due':
        r = call(lambda: d.stories.due(st['s']))
    elif do == 'stories.make':
        got = call(lambda: d.stories.make(st['s'], d.cfg))
        r = {'ret': got, 'error': d.stories.error, 'busy': d.stories.busy, 'row': d.stories.data.get(st['s']['id']), 'asked': sorted(d.stories.asked)}
    elif do == 'stories.view':
        r = d.stories.view(st['sid'])
    elif do == 'stories.latest':
        r = d.stories.latest(st['n'])
    elif do == 'stories.ask':
        d.stories.asked.add(st['sid'])
    elif do == 'digests.sessions':
        r = S.Digests.sessions(st['wkey'], st['sessions'])
    elif do == 'digests.basis':
        r = S.Digests.basis(st['ss'])
    elif do == 'digests.want':
        d.digests.wanted[st['wkey']] = time.time()
    elif do == 'digests.due':
        r = d.digests.due(st['wkey'], st['ss'])
    elif do == 'digests.make':
        known = st['known']
        d.digests.make(st['w'], st['ss'], d.cfg, lambda s: (known.get(s.get('project')) or {}).get('name'))
        k = st['w']['key']
        r = {'error': d.digests.errors.get(k), 'busy': d.digests.busy, 'next': d.digests.next.get(k), 'row': d.digests.data.get(k)}
    elif do == 'digests.view':
        r = d.digests.view()
    elif do == 'assist':
        r = list(d.assist(st['q'], st['history']))
    elif do == 'recommend':
        r = list(d.recommend(st['text'], st['group'], st['project']))
    elif do == 'act':
        r = call(lambda: list(d.act(st['what'], st['body'])))
    elif do == 'model_from':
        r = call(lambda: list(d.model_from(st['b'])))
    elif do == 'models_view':
        r = d.models_view()
    elif do == 'voice_view':
        r = d.voice_view()
    elif do == 'review_cfg':
        r = d.review_cfg()
    elif do == 'report':
        got = call(lambda: d.report(st['s']))
        r = {'ret': got, 'row': d.reports.data.get(st['s']['id'])}
    elif do == 'cfg':
        r = d.cfg
    elif do == 'state':
        r = d.state
    elif do == 'transcribe':
        r = call(lambda: S.transcribe(bytes.fromhex(st['audio']), st['ctype'], st['v'], st['key']))
    elif do == 'voice_models':
        r = call(lambda: S.voice_models(st['v'], st['key']))
    elif do == 'voice_bases':
        r = list(S.voice_bases(st['v']))
    elif do == 'voice_base':
        if st.get('clear'):
            S.VOICE_BASE.clear()
        for k, v in (st.get('set') or {}).items():
            S.VOICE_BASE[k] = v
        r = dict(S.VOICE_BASE)
    elif do == 'multipart':
        body, ct = S.multipart(st['fields'], bytes.fromhex(st['audio']), st['ctype'])
        r = [body.decode('latin-1'), ct]
    elif do == 'calls':
        r = {'calls': list(CALLS), 'slept': list(SLEPT)}
        CALLS.clear()
        SLEPT.clear()
    elif do == 'own_names':
        b = d.reviews.book
        for t, f, k in st['add']:
            b.add(t, f, k)
        for n, ps in st['spaces']:
            b.space_add(n, ps)
        r = S.own_names(b, st['more'])
    elif do == 'voice_key':
        r = S.voice_key(st['p'])
    else:
        raise SystemExit(f'no such step: {do}')
    # (as it is now: what a step gave may be changed in place by a later one)
    out.append(json.loads(json.dumps({'r': r, 'asked': list(ASKED)}, ensure_ascii=False)))
    ASKED.clear()
sys.stdout.write(json.dumps(out, ensure_ascii=False))
"#;
