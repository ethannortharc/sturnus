"""The Python's side of the phone's cross test (crates/deck/tests/phone.rs): the phone's functions of this tree's
`sturnus` run step by step over a deck made up of the steps' state, with what they would reach of the world (Claude
Code's registry and amail's board this moment, the tailnet, the pane typed into, the record) given by the steps. What
each step gave is written out as JSON, a list in the plan's order.

    python3 -c '<run the file named first>' side.py <home> <plan.json>   (as p13::python runs it)

Nothing is typed, said, written or asked of a real program: the deck here is made of stand-ins."""
import importlib.machinery
import importlib.util
import json
import os
import sys
import threading
import types


def load(name, path):
    loader = importlib.machinery.SourceFileLoader(name, path)
    module = importlib.util.module_from_spec(importlib.util.spec_from_loader(name, loader))
    loader.exec_module(module)
    return module


S = load('sturnus', os.environ['STURNUS_PY'])
home = sys.argv[2]
assert os.path.expanduser('~') == home, 'the home folder is the test\'s own'
S.VERSION = '0.0.0-test'  # (the version the tests' part is made with)
S.DEFAULTS['launch'].pop('cursor')  # (an agent the Rust knows no more after 0.54.0; taken out here, since `rev` is a digest of the whole view)
tailnet = [None]
S.tailnet_self = lambda: (tailnet[0], None)
now = [None, {}]
S.phone_now = lambda s: (now[0], now[1])
typed, said, read = [], [], []
type_back, say_back = [True, 'typed'], [True, 'said']


class Deck:
    """What the phone's functions use of the deck."""

    def __init__(self):
        self.lock, self.changed = threading.Lock(), threading.Condition()
        self.state = {'sessions': []}
        self.projects = types.SimpleNamespace(known={})
        self.tasks_current = {}
        self.pages, self.kept = {}, {}
        self.stories = types.SimpleNamespace(data={}, asked=set(), view=lambda sid: {'turns': [], 'topics': [], 'for': sid})
        self.book = types.SimpleNamespace(set=lambda kid, **f: read.append([kid, f]))

    def find(self, sid):
        return next((s for s in self.state['sessions'] if s['id'] == sid), None)

    def kept_page(self, kid):
        return self.pages.get(kid)

    def type_in(self, s, text, enter):
        typed.append([s['id'], text, enter])
        return tuple(type_back)

    def act(self, what, body):
        said.append([what, body])
        return tuple(say_back)

    def kept_refresh(self):
        pass


d = Deck()
pname = lambda s: (d.projects.known.get(s.get('project')) or {}).get('name') or ''
groups = lambda: d.state.get('groups') or {}
mark = json.dumps(home)[1:-1]
out = []
for st in json.loads(open(sys.argv[3], encoding='utf-8').read().replace('<H>', mark)):
    S._REQ.lang = st.get('lang') or 'zh'
    do, r = st['do'], None
    if do == 'state':
        d.state = st['state']
    elif do == 'known':
        d.projects.known = st['known']
    elif do == 'current':
        d.tasks_current = st['current']
    elif do == 'pages':
        d.pages, d.kept = st['pages'], st['meta']
    elif do == 'stories':
        d.stories.data, d.stories.asked = st['data'], set()
    elif do == 'tailnet':
        tailnet[0] = st['name']
    elif do == 'now':
        now[:] = [st['reg'], st['raw']]
    elif do == 'backs':
        type_back[:], say_back[:] = st['type'], st['say']
    elif do == 'phone_said':
        r = S.phone_said(st['tool'], st['inp'])
    elif do == 'phone_question':
        r = S.phone_question(st['inp'])
    elif do == 'phone_keys_reach':
        r = S.phone_keys_reach(st['s'], st['groups'])
    elif do == 'phone_items':
        r = S.phone_items(d.state['sessions'], pname, groups())
    elif do == 'phone_summary':
        r = S.phone_summary(d.state['sessions'], S.phone_items(d.state['sessions'], groups=groups()))
    elif do == 'phone_view':
        r = S.phone_view(d, st['what'])
    elif do == 'app_view':
        r = S.app_view(d)
    elif do == 'app_places':
        r = S.app_places(d.state, set(st['on']))
    elif do == 'app_lasting':
        r = S.app_lasting(d.state, st['rows'])
    elif do == 'app_session':
        r = S.app_session(d, st['sid'])
    elif do == 'app_kept_page':
        r = [S.app_kept_page(d, st['kid']), sorted(d.stories.asked)]
    elif do == 'app_state':
        r = S.app_state(d, st['after'], st['wait'])
    elif do == 'phone_prompt':
        r = S.phone_prompt(d, st['s'])
    elif do == 'phone_answer':
        iid = st.get('iid') or next(i['id'] for i in S.phone_items(d.state['sessions'], groups=groups()) if i['session'] == st['session'])
        r = [list(S.phone_answer(d, iid, st['choice'], st.get('text', ''))), typed[:], said[:], read[:]]
        typed.clear(), said.clear(), read.clear()
    else:
        raise SystemExit(f'no such step: {do}')
    out.append(json.loads(json.dumps(r).replace(mark, '<H>')))
sys.stdout.write(json.dumps(out))
