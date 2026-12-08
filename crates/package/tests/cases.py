#!/usr/bin/env python3
"""Writes cases.json beside it: each case the sample (sample.json) changed in one thing, and the faults and counts the
Python checker (docs/design/package-examples/check.py, private: not in the published tree) gives for it. Run by hand
when a case is added: `python3 crates/package/tests/cases.py .` from the top of the tree. No test runs it."""
import copy, importlib.util, json, sys
wt = sys.argv[1]
spec = importlib.util.spec_from_file_location('chk', wt + '/docs/design/package-examples/check.py')
chk = importlib.util.module_from_spec(spec); spec.loader.exec_module(chk)
sample = json.load(open(wt + '/crates/package/tests/sample.json', encoding='utf-8'))

def apply(d, ops):
    for op in ops:
        kind, path = op[0], op[1]
        if kind == 'set' and not path:
            d = copy.deepcopy(op[2]); continue
        o = d
        for k in path[:-1]:
            o = o[k]
        if kind == 'set':
            o[path[-1]] = copy.deepcopy(op[2])
        elif kind == 'del':
            del o[path[-1]]
        elif kind == 'push':
            o[path[-1]].append(copy.deepcopy(op[2]))
    return d

P = {'web': 1, 'core': 2, 'rules': 3, 'base': 4, 'db': 5, 'you': 0}
def need(i, **kw):
    n = {'id': f'n{i}', 'title': f'要求{i}', 'from': '他的话', 'state': 'done', 'met_by': ['f.see']}
    n.update(kw); return n
def flow(i, steps=None, **kw):
    f = {'id': f'fl{i}', 'title': f'流程{i}', 'steps': steps or [{'at': 'you', 'does': '说'}, {'at': 'web', 'does': '画'}, {'at': 'core', 'does': '答'}]}
    f.update(kw); return f
def gives(i, **kw):
    g = {'id': f'g{i}', 'name': f'g{i}', 'form': 'call', 'sig': 'x', 'does': 'y'}
    g.update(kw); return g

DEPLOY = {'id': 'mac', 'title': '这台 Mac', 'kind': 'service', 'host': '这台 Mac', 'where': 'launchd `com.example.thing`',
          'url': 'http://127.0.0.1:7000', 'open': '点菜单栏的图标', 'version': '0.1.0', 'at': '2026-12-01', 'how': 'scripts/install.sh',
          'steps': [{'say': '构建', 'cmd': 'cargo build --release'}, {'say': '装上', 'cmd': 'scripts/install.sh'}, {'say': '看一眼'}],
          'check': 'curl -s 127.0.0.1:7000/api/state', 'data': '~/.local/state/thing', 'logs': '~/Library/Logs/thing.log'}
GUIDE = {'id': 'run', 'title': '在自己的机器上跑起来', 'when': '第一次拿到代码时。', 'steps': [{'say': '构建', 'cmd': 'cargo build'}, {'say': '打开页面'}],
         'note': '端口被占时换一个。'}
ISSUE = {'id': 'i.slow', 'title': '大仓库第一次打开很慢', 'kind': 'limit', 'state': 'open', 'at': ['core', 'db'], 'from': 'docs/notes.md',
         'since': '0.1.0', 'note': '要加缓存。'}
CHOICE = {'id': 'c.one', 'title': '一个程序，不是服务加客户端', 'why': '装和升级都只有一件事。', 'instead': '服务加命令行', 'at': ['core']}

cases = [
  ('nothing changed', []),
  ('the document is no object', [['set', [], ['a list']]]),
  ('format', [['set', ['format'], 'sturnus.package/3']]),
  ('a document of /1 with the lists of /2', [['set', ['format'], 'sturnus.package/1'], ['push', ['guides'], 'x']]),
  ('a document of /1 without them', [['set', ['format'], 'sturnus.package/1'], ['del', ['guides']], ['del', ['issues']], ['del', ['choices']]]),
  ('a document of /2 without its new lists', [['del', ['guides']], ['del', ['issues']], ['del', ['choices']]]),
  ('a new list that is no list', [['set', ['issues'], {}]]),
  ('a key the format has not', [['set', ['extra'], 1]]),
  ('a list that is no list', [['set', ['deploys'], 'x']]),
  ('parts no list', [['set', ['parts'], {}]]),
  ('about missing', [['del', ['about']]]),
  ('about title missing', [['set', ['about', 'title'], '']]),
  ('about intro too long', [['set', ['about', 'intro'], '字' * 401]]),
  ('about rev no text', [['set', ['about', 'rev'], 1234567]]),
  ('about runs null', [['set', ['about', 'runs'], None]]),
  ('aka no list of texts', [['set', ['about', 'aka'], ['', 'x']]]),
  ('aka null', [['set', ['about', 'aka'], None]]),
  ('stack nine entries', [['set', ['about', 'stack'], [str(i) for i in range(9)]]]),
  ('langs missing', [['set', ['about', 'langs'], []]]),
  ('a lang with no name', [['set', ['about', 'langs', 0, 'name'], 5]]),
  ('a lang share beyond 1', [['set', ['about', 'langs', 1, 'share'], 1.5]]),
  ('a lang share a bool', [['set', ['about', 'langs', 1, 'share'], True]]),
  ('shares add up beyond', [['set', ['about', 'langs', 1, 'share'], 0.3]]),
  ('a part id not as the format says', [['set', ['parts', P['db'], 'id'], 'DB']]),
  ('a part id that is no text', [['set', ['parts', P['db'], 'id'], 7]]),
  ('a part id used twice', [['set', ['parts', P['db'], 'id'], 'base']]),
  ('a part that is no object', [['push', ['parts'], 'x']]),
  ('a part of no kind', [['set', ['parts', P['db'], 'kind'], 'thing']]),
  ('a part title too long', [['set', ['parts', P['web'], 'title'], '页' * 41]]),
  ('a part does missing', [['del', ['parts', P['web'], 'does']]]),
  ('a part code too long', [['set', ['parts', P['web'], 'code'], 'c' * 121]]),
  ('a part owns too many', [['set', ['parts', P['core'], 'owns'], [str(i) for i in range(7)]]]),
  ('in names no part', [['set', ['parts', P['rules'], 'in'], 'nothing']]),
  ('in names a store', [['set', ['parts', P['rules'], 'in'], 'db']]),
  ('nested three deep', [['push', ['parts'], {'id': 'deep', 'kind': 'module', 'in': 'core.rules', 'title': '深', 'does': '深'}],
                         ['push', ['parts'], {'id': 'deeper', 'kind': 'module', 'in': 'deep', 'title': '更深', 'does': '更深'}]]),
  ('a nested part with a layer', [['set', ['parts', P['rules'], 'layer'], '后端']]),
  ('a top-level module with no layer', [['del', ['parts', P['base'], 'layer']]]),
  ('gives no list', [['set', ['parts', P['core'], 'gives'], {}]]),
  ('eleven interfaces', [['set', ['parts', P['base'], 'gives'], [gives(i) for i in range(11)]]]),
  ('an interface that is no object', [['push', ['parts', P['core'], 'gives'], 'x']]),
  ('an interface id not as the format says', [['set', ['parts', P['core'], 'gives', 0, 'id'], 'Core.State']]),
  ('an interface id used twice', [['set', ['parts', P['core'], 'gives', 0, 'id'], 'web.page']]),
  ('an interface of no form', [['set', ['parts', P['core'], 'gives', 0, 'form'], 'rpc']]),
  ('an interface name too long and no sig', [['set', ['parts', P['core'], 'gives', 0, 'name'], 'n' * 81], ['del', ['parts', P['core'], 'gives', 0, 'sig']]]),
  ('seven layers', [['push', ['parts'], {'id': f'm{i}', 'kind': 'module', 'layer': f'层{i}', 'title': 'm', 'does': 'm'}] for i in range(4)]
                   + [['push', ['links'], {'from': 'core', 'to': f'm{i}', 'kind': 'call', 'what': 'w'}] for i in range(4)]),
  ('a link that is no object', [['push', ['links'], 3]]),
  ('a link from no part', [['set', ['links', 0, 'from'], 'nobody']]),
  ('a link with no ends', [['push', ['links'], {'kind': 'call', 'what': 'w'}]]),
  ('a part linked to itself', [['set', ['links', 2, 'to'], 'core']]),
  ('a link of no kind', [['set', ['links', 0, 'kind'], 'push']]),
  ('a link what too long', [['set', ['links', 0, 'what'], 'w' * 61]]),
  ('a via no interface of its end', [['set', ['links', 1, 'via'], 'web.page']]),
  ('a link written twice', [['push', ['links'], {'from': 'you', 'to': 'web', 'kind': 'call', 'what': 'again'}]]),
  ('a feature title too long, no state', [['set', ['features', 0, 'title'], 't' * 41], ['del', ['features', 0, 'state']]]),
  ('a feature by none', [['set', ['features', 0, 'by'], []]]),
  ('a feature by five', [['set', ['features', 0, 'by'], ['web', 'core', 'base', 'db', 'you']]]),
  ('a feature by no part', [['set', ['features', 0, 'by'], ['web', 'ghost']]]),
  ('a feature since and group too long', [['set', ['features', 0, 'since'], 'v' * 21], ['set', ['features', 0, 'group'], 'g' * 25]]),
  ('a feature id used twice', [['push', ['features'], {'id': 'f.see', 'title': 'x', 'does': 'y', 'by': ['web'], 'state': 'todo'}]]),
  ('ten needs', [['set', ['needs'], [need(i) for i in range(10)]]]),
  ('three needs', [['set', ['needs'], [need(i) for i in range(3)]]]),
  ('needs at fault', [['set', ['needs'], [need(i) for i in range(9)] + [
        need(9, title='t' * 81, state='maybe'), need(10, **{'from': ''}), need(11, met_by='f.see'),
        need(12, met_by=['f.see', 'f.none']), need(13, met_by=[]), need(14, met_by=[], state='todo')]]]),
  ('three flows', [['set', ['flows'], [flow(i) for i in range(3)]]]),
  ('two flows', [['set', ['flows'], [flow(i) for i in range(2)]]]),
  ('flows at fault', [['set', ['flows'], [flow(0), flow(1, steps=[{'at': 'you', 'does': 'x'}]),
        flow(2, steps=[{'at': 'ghost', 'does': 'x'}, 'loose', {'at': 'web', 'does': 'd' * 121}, {'at': 'core'}]),
        flow(3, title='t' * 41)]]]),
  ('a deploy at fault', [['set', ['deploys', 0, 'kind'], 'server'], ['del', ['deploys', 0, 'where']],
        ['set', ['deploys', 0, 'url'], 'u' * 201], ['set', ['deploys', 0, 'at'], '2026-12-1']]),
  ('a deploy at that is a number', [['set', ['deploys', 0, 'at'], 20261201]]),
  ('a deploy at with a newline after it', [['set', ['deploys', 0, 'at'], '2026-12-01\n']]),
  ('an id with a newline after it', [['set', ['deploys', 0, 'id'], 'mac\n']]),
  ('also as the format says', [['set', ['parts', P['core'], 'also'], ['crates/core-macros', 'web/core.js']]]),
  ('also no list of texts', [['set', ['parts', P['core'], 'also'], 'crates/core']]),
  ('also seven entries', [['set', ['parts', P['core'], 'also'], [f'a{i}' for i in range(7)]]]),
  ('an entry of also too long', [['set', ['parts', P['core'], 'also'], ['ok', 'a' * 121]]]),
  ('an interface eg too long', [['set', ['parts', P['core'], 'gives', 0, 'eg'], 'e' * 201]]),
  ('an interface eg no text', [['set', ['parts', P['core'], 'gives', 0, 'eg'], ['curl']]]),
  ('a flow step via an interface', [['set', ['flows'], [flow(0, steps=[{'at': 'you', 'does': '说'}, {'at': 'web', 'does': '画', 'via': 'web.page'}, {'at': 'core', 'does': '答', 'via': 'core.state'}]), flow(1), flow(2)]]]),
  ('a flow step via no interface', [['set', ['flows'], [flow(0, steps=[{'at': 'you', 'does': '说'}, {'at': 'web', 'does': '画', 'via': 'web.nothing'}, {'at': 'core', 'does': '答', 'via': 7}]), flow(1), flow(2)]]]),
  ('a deploy of /2 as the format says', [['set', ['deploys', 0], DEPLOY]]),
  ('a deploy of /2 at fault', [['set', ['deploys', 0], dict(DEPLOY, host='h' * 41, open='o' * 201, check=5, data='d' * 201, logs='l' * 201)]]),
  ('deploy steps no list', [['set', ['deploys', 0, 'steps'], 'make']]),
  ('deploy steps nine', [['set', ['deploys', 0, 'steps'], [{'say': f'第{i}步'} for i in range(9)]]]),
  ('deploy steps at fault', [['set', ['deploys', 0, 'steps'], ['x', {'cmd': 'make'}, {'say': 's' * 161, 'cmd': 'c' * 201}, {'say': '好', 'cmd': ''}]]]),
  ('a guide, an issue, a choice as the format says', [['push', ['guides'], GUIDE], ['push', ['issues'], ISSUE], ['push', ['choices'], CHOICE]]),
  ('a guide at fault', [['push', ['guides'], dict(GUIDE, title='t' * 41, when='', note='n' * 201)]]),
  ('a guide of no steps', [['push', ['guides'], dict(GUIDE, steps=[])]]),
  ('a guide of eleven steps', [['push', ['guides'], dict(GUIDE, steps=[{'say': '做'}] * 11)]]),
  ('a guide whose steps are no list', [['push', ['guides'], {k: v for k, v in GUIDE.items() if k != 'steps'}]]),
  ('a guide step at fault', [['push', ['guides'], dict(GUIDE, steps=[{'say': ''}, 3, {'say': '好', 'cmd': 'c' * 201}])]]),
  ('nine guides', [['set', ['guides'], [dict(GUIDE, id=f'g{i}') for i in range(9)]]]),
  ('a guide id used twice, one not as the format says', [['set', ['guides'], [GUIDE, GUIDE, dict(GUIDE, id='Run')]]]),
  ('an issue at fault', [['push', ['issues'], dict(ISSUE, title='t' * 81, kind='bad', state='done', since='s' * 21, note='n' * 241, **{'from': 'f' * 61})]]),
  ('an issue of no kind and no state', [['push', ['issues'], {k: v for k, v in ISSUE.items() if k not in ('kind', 'state')}]]),
  ('an issue at no list', [['push', ['issues'], dict(ISSUE, at='core')]]),
  ('an issue at five parts, one no part', [['push', ['issues'], dict(ISSUE, at=['web', 'core', 'base', 'db', 'ghost'])]]),
  ('an issue at none, and with nothing optional', [['push', ['issues'], {'id': 'i.bare', 'title': '一个问题', 'kind': 'question', 'state': 'open'}]]),
  ('eighty issues', [['set', ['issues'], [dict(ISSUE, id=f'i{i}') for i in range(80)]]]),
  ('eighty-one issues', [['set', ['issues'], [dict(ISSUE, id=f'i{i}') for i in range(81)]]]),
  ('a choice at fault', [['push', ['choices'], dict(CHOICE, title='t' * 61, why='', instead='i' * 121, at=['ghost'])]]),
  ('a choice why too long', [['push', ['choices'], dict(CHOICE, why='w' * 241)]]),
  ('thirteen choices', [['set', ['choices'], [dict(CHOICE, id=f'c{i}') for i in range(13)]]]),
  ('a part no link touches', [['set', ['links'], [l for l in sample['links'] if l['to'] != 'db']]]),
  ('a nested part no link touches is no fault', [['push', ['parts'], {'id': 'core.more', 'kind': 'module', 'in': 'core', 'title': 'x', 'does': 'y'}]]),
]
out = []
for name, ops in cases:
    d = apply(copy.deepcopy(sample), ops)
    bad, count = chk.check(copy.deepcopy(d))
    out.append({'case': name, 'ops': ops, 'faults': bad, 'counts': count})
with open(wt + '/crates/package/tests/cases.json', 'w', encoding='utf-8') as f:
    f.write('[\n' + ',\n'.join(json.dumps(c, ensure_ascii=False) for c in out) + '\n]\n')
for c in out:
    print(c['case'], '->', c['faults'])
