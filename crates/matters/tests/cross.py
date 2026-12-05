"""The record of matters across the two programs (crates/matters/tests/cross.rs): what the Python makes, reads and
changes, for the Rust to be held against.

    make ROOT          the record, its repositories and the agents' folders, and the inputs both are given (inputs.json)
    read ROOT DB OUT   every read and view, and every reader of a model's answer on its table of replies
    work ROOT DB OUT   a row of changes, what each returned, and the tables after them

It runs on this tree's kept.py and matters.py (KEPT, MATTERS), with HOME and git's own settings pointed into ROOT."""
import importlib.machinery
import importlib.util
import json
import os
import subprocess
import sys
import time


def load(name, path):
    loader = importlib.machinery.SourceFileLoader(name, path)
    module = importlib.util.module_from_spec(importlib.util.spec_from_loader(loader.name, loader))
    loader.exec_module(module)
    return module


K = load('kept', os.environ['KEPT'])
M = load('matters', os.environ['MATTERS'])
B = load('bot', os.environ['BOT'])
mode, root = sys.argv[2], sys.argv[3]  # (run as python3 -I -c '…exec…' this-file MODE ROOT …)
HOME = f'{root}/home'
WS = f'{HOME}/Projects/garden/workspace'
CLAUDE, CODEX = f'{HOME}/.claude', f'{HOME}/.codex'
M.TEMP = ('/nowhere-tmp/', f'{HOME}/scratch/')
M.WALK_REST = 0


def git(cwd, *a, date=None):
    env = dict(os.environ)
    if date:
        env.update(GIT_COMMITTER_DATE=f'{int(date)} +0000', GIT_AUTHOR_DATE=f'{int(date)} +0000')
    return subprocess.run(['git', '-C', cwd, '-c', 'user.name=T', '-c', 'user.email=t@example.com', '-c', 'commit.gpgsign=false', '-c', 'tag.gpgsign=false', *a],
                          check=True, capture_output=True, text=True, env=env).stdout.strip()


def write(path, text):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, 'w', encoding='utf-8') as f:
        f.write(text)


def fetch(book, sql, args=()):
    with book.read() as c:
        return [dict(r) for r in c.execute(sql, args)]


def make():
    NOW = time.time()
    os.makedirs(WS)
    repos = {}
    for name, commits in (('app', 1), ('lib', 2), ('tool', 1)):
        p = repos[name] = f'{WS}/{name}'
        os.makedirs(p)
        subprocess.run(['git', 'init', '-q', '-b', 'main', p], check=True)
        for i in range(commits):
            write(f'{p}/f{i}.txt', str(i))
            git(p, 'add', '-A')
            git(p, 'commit', '-q', '-m', f'change {i} 改', date=NOW - 10 * 86400 + i)
    app, lib, tool = repos['app'], repos['lib'], repos['tool']
    git(app, 'tag', '-a', 'v1.0', '-m', 'Release 1.0', date=NOW - 5 * 86400)
    for i in (7, 8):
        write(f'{app}/f{i}.txt', 'x')
        git(app, 'add', '-A')
        git(app, 'commit', '-q', '-m', f'after the release {i}', date=NOW - 86400 + i)
    git(tool, 'tag', 'v0.1')
    book = K.Book(f'{HOME}/sessions.db')
    book.space_add('garden', [WS], at=NOW - 30 * 86400)
    m = M.Matters(book, roots=M.Roots(HOME))

    def say(k, items, seg=1):
        book.say(k, seg, f'{HOME}/{k}-{seg}.jsonl', 0, [{'who': w, 'text': t, 'at': a} for w, t, a in items])

    d = 86400
    k1 = book.add('the app 应用', WS, 'claude', at=NOW - 6 * d)
    say(k1, [('user', 'think about it first 先想想', NOW - 5 * d), ('assistant', 'thinking', NOW - 5 * d + 1),
             ('user', 'now change the parser', NOW - 4 * d), ('tool', f'Read({app}/parser.py)', NOW - 4 * d + 1), ('tool', f'Bash(cd {app} && make test)', NOW - 4 * d + 2),
             ('tool', f'Read({lib}/util.py)', NOW - 4 * d + 3), ('assistant', 'done', NOW - 4 * d + 4),
             ('user', 'and what did that change', NOW - 3 * d), ('assistant', 'this', NOW - 3 * d + 1),
             ('user', 'fix the helper too', NOW - 2 * d), ('tool', f'Edit({lib}/util.py)', NOW - 2 * d + 1), ('assistant', 'fixed the helper', NOW - 2 * d + 2),
             ('user', 'the yearly report gets rewritten again', NOW - 3600), ('tool', f'Read({app}/review.py)', NOW - 3590),
             ('assistant', 'The yearly report asked for its months, and each month for its days: each part is now written once per asking.', NOW - 3500)])
    k2 = book.add('in the app', app, 'claude', at=NOW - 3 * d)
    say(k2, [('user', 'what is this project', NOW - 3 * d + 10), ('user', 'with none', None), ('user', 'same second, first', NOW - 2 * d), ('user', 'same second, second', NOW - 2 * d)])
    k3 = book.add('a purchase compared 投影仪', HOME, 'codex', at=NOW - 2 * d)
    say(k3, [('user', 'which projector is better', NOW - 2 * d + 100), ('tool', 'WebSearch()', NOW - 2 * d + 101), ('assistant', 'the second one', NOW - 2 * d + 102)])
    os.makedirs(f'{HOME}/scratch/wt')
    k4 = book.add('a trial', f'{HOME}/scratch/wt', 'claude', at=NOW - d)
    say(k4, [('user', 'reply with one word', NOW - d + 5)])
    k5 = book.add('relative steps', app, 'claude', at=NOW - d)
    say(k5, [('user', 'change two files', NOW - 7200), ('tool', 'Edit(src/a.py)', NOW - 7199), ('tool', 'apply_patch(*** Begin Patch\n*** Update File: src/b.py\n@@)', NOW - 7198),
             ('tool', f'Read({lib}/x.py)', NOW - 7197), ('tool', 'Bash(make test)', NOW - 7196)])
    k6 = book.add('quiet in the library', lib, 'claude', at=NOW - 600)
    k7 = book.add('archived one', WS, 'claude', at=NOW - 10 * d)
    say(k7, [('user', f'look at {tool}/x', NOW - 10 * d + 5), ('tool', f'Read({tool}/x)', NOW - 10 * d + 6)])
    book.set(k7, archived=NOW - 9 * d)
    k8 = book.add('broken off', WS, 'claude', at=NOW - 500)
    say(k8, [('user', 'read the file and tell me', NOW - 400), ('assistant', 'I will read it first', NOW - 399), ('tool', f'Read({app}/a.py)', NOW - 398)])
    with book.tx() as c:
        c.execute("UPDATE kept SET name = 'app-1' WHERE id = ?", (k1,))
        c.execute("INSERT INTO segs (kept, n, kind, conv, path, began, how) VALUES (?, 1, 'claude', 'conv-5', '', ?, 'new')", (k5, NOW))
        c.execute("INSERT INTO segs (kept, n, kind, conv, path, began, how) VALUES (?, 1, 'claude', 'conv-9', '', ?, 'new')", (k1, NOW))
    m.index(force=True, now=NOW - 1000)
    mids = {name: m.mid('repo', p) for name, p in repos.items()}
    n_of = lambda k, text: fetch(book, "SELECT n FROM said WHERE kept = ? AND text = ?", (k, text))[0]['n']
    m.set(mids['app'], title='The App 应用')
    m.move(k1, 1, n_of(k1, 'and what did that change'), mids['lib'])
    hand = m.add('Moving house 搬家', now=NOW - 7200)
    portal = m.add('Portal', now=NOW - 7100)
    m.set(portal, into=mids['app'])
    gone = m.add('Put away', now=NOW - 7000)
    m.set(gone, hidden=True)
    m.set(mids['tool'], before=mids['app'])
    i1 = m.idea_add('a home page of everything said', now=NOW - 50)
    i2 = m.idea_add('app: dark mode 暗色', mids['app'], 'named', now=NOW - 40)
    i3 = m.idea_add('used one', now=NOW - 30)
    m.idea_set(i3, state='used', used='became the desk')
    i4 = m.idea_add('dropped one', mids['lib'], 'named', now=NOW - 20)
    m.idea_set(i4, state='dropped')
    a1 = m.ask_add('ship it', 'say', mids['app'], 'a go-ahead', now=NOW - 300)
    m.ask_set(a1, 'sent', final=mids['app'])
    m.ask_went(a1, {'kept': k1, 'session': 'the app', 'how': 'type'}, now=NOW - 299)
    a2 = m.ask_add('the helper is wrong', 'say', mids['app'], 'a correction', now=NOW - 290)
    m.ask_set(a2, 'changed', final=mids['lib'])
    a3 = m.ask_add('maybe a dark mode', 'say', mids['app'], 'for the app', now=NOW - 280)
    m.ask_set(a3, 'kept')
    a4 = m.ask_add('never sent', 'say', mids['app'], '', now=NOW - 270)
    m.ask_set(a4, 'dropped')
    a5 = m.ask_add('change the navigation 导航', 'say', mids['app'], "about the app's page", now=NOW - 3 * d)
    a6 = m.ask_add('once only', 'say', mids['lib'], '', now=NOW - 260)
    m.ask_claim(a6)
    q1 = m.ask_add('what was fixed today', 'ask', '', '', 'answering', now=NOW - 250)
    m.ask_found(q1, [{'id': 'S1', 'kind': 'turn', 'label': 'x', 'kept': k1}, {'id': 'S2'}, 'junk'])
    m.ask_set(q1, 'answered', answer='The yearly report [S1].', sources=[{'id': 'S1', 'kind': 'review', 'span': 'day', 'key': '2026-12-01', 'label': 'the report'}],
              blocks=[{'kind': 'list', 'title': '', 'items': [{'when': '', 'text': 'one', 'note': '', 's': 'S1'}]}])
    q2 = m.ask_add('and yesterday', 'ask', '', '', 'answering', now=NOW - 240)
    m.ask_set(q2, 'failed', answer='TimeoutExpired', sources=[], next=m.next_of({'do': 'start', 'matter': mids['app'], 'why': 'not in the record'}, 'and yesterday', ''))
    s1 = m.ask_add('show me the board of the app', 'show', mids['app'], 'board', 'shown', now=NOW - 230,
                   looked={'steps': [{'tool': 'matters', 'arg': ''}, {'tool': 'pages', 'arg': mids['app']}], 'note': '在桌面打开了'})
    w = []
    for i, (text, nx) in enumerate((('make a release script', {'do': 'start', 'matter': mids['app'], 'prompt': 'make a release script', 'why': 'new work'}),
                                     ('a thought to keep', {'do': 'keep', 'why': 'a thought'}),
                                     ('split the parser between a few agents', {'do': 'team', 'matter': mids['app'], 'prompt': 'split the parser', 'n': 12, 'check': 'make test', 'team': 't-0123abcd'}),
                                     ('the yearly report gets rewritten again', {'do': 'say', 'matter': mids['app'], 'prompt': 'the yearly report gets rewritten again'}),
                                     ('in hand when the deck stopped', {'do': 'start', 'matter': mids['lib']}))):
        a = m.ask_add(text, 'work', '', '', 'answering', now=NOW - 220 + i)
        m.ask_set(a, 'answered', answer=f'answer {i}', sources=[], blocks=[], next=m.next_of(nx, text, '', None))
        w.append(a)
    nx = m.next_take(w[1], now=NOW - 200)
    m.next_set(w[1], nx, state='kept', idea=i1)
    nx = m.next_take(w[3], now=NOW - 3700)
    m.next_set(w[3], nx, state='done', kept=k1, session='the app', how='type', at=NOW - 3610)
    m.next_take(w[4], now=NOW - 190)
    w.append(m.ask_add('being worked out', 'work', '', '', 'answering', now=NOW - 180))
    m.product_set(mids['app'], 'http://127.0.0.1:8790/', now=NOW - 100)
    m.product_set(mids['app'], 'http://127.0.0.1:22090/', 'flexproxy', now=NOW - 90)
    m.product_set(mids['app'], 'https://docs.example/a', 'docs', by='agent-1', ask=True, now=NOW - 80)
    m.product_set(hand, 'http://127.0.0.1:9000/', 'Reading Room', now=NOW - 70)
    m.product_set(hand, 'http://127.0.0.1:9002/', 'flexproxi', now=NOW - 60)
    n1 = m.note_add(mids['app'], 'the button is too small', 'http://127.0.0.1:8790/', .344, .12, 1200, 800, now=NOW - 30)
    n2 = m.note_add(mids['app'], 'on the whole: too busy', now=NOW - 20)
    n3 = m.note_add(mids['app'], 'dropped remark', now=NOW - 10)
    m.note_set(mids['app'], n3, 'dropped')
    n4 = m.note_add(mids['app'], 'sent remark', 'http://127.0.0.1:22090/', now=NOW - 5)
    m.notes_take(mids['app'], [n4])
    m.notes_went([n4], 'sent')
    key = m.key_of(app)
    t = lambda i, status, **f: {'id': i, 'scope': key, 'title': i, 'status': status, 'now': '', 'next': '', 'decisions': [], 'results': [], 'sessions': [], 'at': NOW, 'made': NOW - 3 * d, **f}
    tasks = [t('later', 'backlog'), t('queued', 'todo'), t('asked', 'waiting', next='which colour'), t('at work', 'doing', now='writing it'),
             t('reports', 'done', closed=NOW - d, results=['reports.py', 'v0.3.1'], sessions=[{'name': 'app-1', 'sid': 'claude:conv-9'}],
               decisions=[{'what': 'a day begins at four', 'by': 'user', 'at': NOW - 2 * d, 'topic': 'days'}, {'what': 'sixty a day at most', 'by': 'agent', 'at': NOW - d, 'why': 'a cap'}]),
             t('first cut', 'done', closed=NOW - 6 * d), t('older', 'done', closed=NOW - 9 * d, at=NOW - 9 * d), t('given up', 'dropped'),
             {**t('elsewhere', 'doing'), 'scope': 'p-other', 'scope_name': 'other', 'decisions': [{'what': 'use tabs', 'by': 'agent', 'at': NOW - 60}]},
             {'id': 'odd', 'scope': key, 'title': 'odd one', 'status': 'done', 'closed': NOW - 3 * d, 'decisions': [], 'results': 'abc', 'sessions': [{'name': 'nobody'}]}]
    live = {k1: {'st': 'working', 'line': 'writing the docs', 'at': NOW - 5}, k2: {'st': 'prompt', 'ask': 'Bash: rm -rf build', 'at': NOW - 4},
            k3: {'st': 'unseen', 'replied': NOW - 60, 'line': 'docs done'}, k8: {'st': 'stopped'}, k6: {'st': 'idle', 'at': NOW - 3}}
    v = m.sync(mids['app'], live, tasks, NOW - 60)
    answers = {}
    for q in v['checks']:
        answers[q['id']] = q['options'][-1] if q['kind'] != 'open' else q['options'][0]
    m.check(mids['app'], v['check'], answers, live, tasks, NOW - 59)
    m.synced(mids['lib'], at=NOW - 120, now=NOW - 120)
    day = time.strftime('%Y-%m-%d', time.localtime(M.day_start(NOW) + 3600))
    book.review_put('day', day, made=NOW, whole=1, head='Fixed the yearly report',
                    body=json.dumps({'headline': 'Fixed the yearly report 年报', 'work': [{'thing': 'reports', 'project': 'app', 'did': ['each part once per asking', 7], 'state': 'done'}, {'did': 'abc'}],
                                     'open': [{'what': 'the phone page', 'next': 'try it'}], 'problems': [{'what': 'endless rewriting', 'cause': 'parts asked for parts', 'fixed': True}, {'what': 'x'}],
                                     'lessons': [{'what': 'ask once'}, 'junk']}))
    mem = f'{CLAUDE}/projects/{M.Remembered.enc(WS)}/memory'
    write(f'{mem}/reply-in-chinese.md', '---\nname: reply-in-chinese\ndescription: "Every reply in Chinese"\nmetadata:\n  type: feedback\n  originSessionId: conv-9\n---\n\nThe fact.\n')
    write(f'{mem}/the-app.md', '---\nname: the-app\ndescription: What the app is\ntype: project\n---\nBody\n')
    write(f'{mem}/two words.md', '---\nname: two words\ndescription: >-\n  A description\n  over two lines\n---\n')
    write(f'{mem}/aside.md.off', '---\nname: put aside\ntype: user\n---\n')
    write(f'{mem}/MEMORY.md', '- [Reply in Chinese](reply-in-chinese.md) — every reply\r\n- [The app](the-app.md) — what it is\r\n')
    write(f'{CLAUDE}/projects/-nowhere-tmp-a-trial/memory/x.md', '---\nname: x\n---\n')
    write(f'{CLAUDE}/CLAUDE.md', '# Mine\n\n## Copyright\n\nOne line, my name.\n\n| a | b |\n\n## Remotes\n\nFirst my own host.\n```\ncode\n```\n')
    write(f'{CODEX}/AGENTS.md', 'Before\n## 规则\n  中文的规则\n## Empty\n')
    write(f'{CLAUDE}/skills/git-home/SKILL.md', '---\nname: git-home\ndescription: Where code is pushed\n---\n# x\n')
    write(f'{CODEX}/skills/wrangler/SKILL.md', '---\nname: wrangler\ndescription: A CLI\n---\n')
    write(f'{app}/.claude/skills/deploy/SKILL.md', 'No front matter: how to deploy.\n')
    # (more words after the index was brought up: each program goes through them on its own copy)
    say(k1, [('user', 'and the docs', NOW - 300), ('tool', f'Edit({app}/docs.md)', NOW - 290)])
    say(k2, [('user', 'also look at lib 也看看', NOW - 200), ('tool', f'Read({lib}/y.py)', NOW - 199), ('assistant', 'looked', NOW - 198)])
    say(k3, [('user', 'which one is cheaper', NOW - 100)], seg=2)
    with book.read() as c:
        cid = c.execute('SELECT id FROM checks').fetchone()[0]
        words = [list(r) for r in c.execute("SELECT kept, seg, n FROM said WHERE who = 'user' ORDER BY kept, seg, n")]
        commit = c.execute('SELECT 1').fetchone() and git(app, 'rev-parse', 'HEAD~1')
    ids = {'k': [k1, k2, k3, k4, k5, k6, k7, k8], 'mids': mids, 'hand': hand, 'portal': portal, 'gone': gone, 'ideas': [i1, i2, i3, i4],
           'asks': [a1, a2, a3, a4, a5, a6, q1, q2, s1, *w], 'notes': [n1, n2, n3, n4], 'cid': cid, 'words': words, 'commit': commit, 'repos': repos}
    app_m, lib_m = mids['app'], mids['lib']
    page = lambda **j: json.dumps({'kind': 'show', 'card': 'product', 'matter': app_m, **j})
    offered = 'pages of the app:\nhttp://127.0.0.1:8790/ (running: npm run dev)\nfile:dist/index.html\nfile:../etc/passwd\nhttps://docs.example/a'
    I = {
        'now': NOW, 'ids': ids, 'tasks': tasks, 'live': live, 'day': day,
        'named': ['could THE APP 应用 get a dark mode?', 'move it from the app 应用 to lib', 'an application', 'lib', 'tool and lib', 'portal stuff', 'MOVING HOUSE 搬家 soon', ''],
        'card_named': [[t, '', False] for t in ('看板', ' 打开 看板。', '给我看看记住的', 'Show me the board.', '周报', 'the back', '简报', 'the app 应用 的看板', 'show me the board of tool',
                                                 '对齐 lib', '同步的', '打开 the app 应用 界面', 'flexproxy 的会话', '打开 flexproxy', 'flexyproxy 的会话', 'reading room 的看板', '打开 portal 的看板',
                                                 '那就打开app界面吧', 'x' * 61, '', '好的那就帮我把 tool 的看板打开吧', '会话', 'lib sessions')]
                      + [[t, app_m, True] for t in ('打开产品页面', '把界面打开', '打开看板', '打开说过的', '会话', '打开会话', 'page')]
                      + [['打开看板', lib_m, False], ['看板', lib_m, False]],
        'page_named': [[t, '', False] for t in ('打开 flexproxy', '把 flexproxy 调出来', '打开flexyproxy我看看效果怎么样', 'open the reading room', '打开 flexproxi', 'flexproxy', '打开 the app 应用 的 docs',
                                                 'open docs', '打开 moving house 搬家 的 reading room', 'open flex-proxy here', '打开 flexproxy 控制台然后改一下', '')]
                      + [[t, app_m, True] for t in ('打开 docs', 'docs', 'open flexyproxy', '打开 flexproxy')] + [['打开 reading room', hand, False]],
        'judge': [[r, use_pages, off] for r, use_pages, off in (
            (json.dumps({'kind': 'say', 'matter': app_m, 'why': 'a go-ahead 好'}), False, None),
            ('Here you go:\n```json\n{"kind": "say", "matter": "m-9", "why": "x"}\n```', False, None),
            ('{"kind": "say", "matter": "", "why": "x"}', False, None), ('no idea what this is', False, None), (json.dumps({'kind': 'launch', 'matter': app_m}), False, None),
            ('{"kind": "ask", "matter": "%s", "why": "a question {with braces}", "terms": ["yearly report", "x", 7, " ab ", "%s"], "days": 4000}' % (lib_m, 'y' * 80), False, None),
            ('{"kind": "ask", "days": true}', False, None), ('{"kind": "ask", "days": 4.7}', False, None), ('{"kind": "ask", "days": -3}', False, None),
            (json.dumps({'kind': 'show', 'card': 'board', 'matter': app_m}), False, None), (json.dumps({'kind': 'show', 'card': 'review', 'span': 'week'}), False, None),
            (json.dumps({'kind': 'show', 'card': 'review', 'span': 'century', 'matter': app_m}), False, None), (json.dumps({'kind': 'show', 'card': 'brief'}), False, None),
            (page(page='FlexProxy'), True, None), (page(page=' docs '), True, None), (page(page='nope'), True, None), (page(page=7), True, None),
            (page(url='http://127.0.0.1:8790/', note='在桌面的卡片里打开了'), True, offered), (page(url=' file:dist/index.html '), True, offered), (page(url='file:../etc/passwd'), True, offered),
            (page(url='http://127.0.0.1:9999/'), True, offered), (page(url='http://127.0.0.1:8790/', page='flexproxy'), True, offered), (page(url='https://docs.example/a', note=7), True, offered),
            (page(url='http://127.0.0.1:8790/'), True, None), (json.dumps({'kind': 'show', 'card': 'sessions', 'matter': app_m}), True, None),
            (json.dumps({'kind': 'show', 'card': 'said', 'matter': app_m}), True, None), ('{' * 300, False, None), (json.dumps({'kind': 'say', 'matter': app_m, 'card': 'board'}), False, None),
            ('prefix {"a": 1} then {"kind": "ask", "terms": ["好的"]}', False, None), ('{"kind": "ask", "why": "half \\ud800 a char", "terms": ["ab\\udfff", "cd"]}', False, offered),
            ('{"kind": "ask", "why": 7, "note": "only with offered"}', False, None), ('{"kind": "idea", "note": "  a   note  "}', False, offered))],
        'answer': [
            [json.dumps({'answer': 'Two things [S1].', 'used': ['S2', 'S9', 7], 'blocks': [{'kind': 'list', 'items': [{'text': 'one', 's': 'S3'}, {'text': 'two', 's': 'S7'}]},
                                                                                            {'kind': 'page', 'title': 'the app', 'url': 'http://127.0.0.1:8790/'}]}), None],
            [json.dumps({'answer': 'With a page.', 'blocks': [{'kind': 'page', 'url': 'http://127.0.0.1:8790/'}, {'kind': 'page', 'url': 'http://127.0.0.1:8791/'}]}), 'see http://127.0.0.1:8790/。然后'],
            [json.dumps({'answer': 'A page not in the text.', 'blocks': [{'kind': 'page', 'url': 'http://127.0.0.1:9999/'}]}), 'see http://127.0.0.1:8790/ and (http://127.0.0.1:8791/x).'],
            ['{"answer": "cut off in the mid', None], ['Plain words [S3]. And [S12] and [S1000].', None], ['  {"answer": 7}', None], ['{}', None], ['', None],
            ['{"answer": "With \\ud800 half a character.", "blocks": [{"kind": "list", "items": [{"text": "kept \\udfff too", "s": "S1"}]}]}', None],
            [json.dumps({'answer': 'x' * 13000}), None]],
        'blocks': [
            [[{'kind': 'numbers', 'items': [{'label': 'Commits', 'value': 18, 'note': 'since v1'}, {'label': '', 'value': 'x'}, {'label': 'no value'}, 'x', {'label': 'Ratio', 'value': 0.0}, {'label': 'Flag', 'value': True}]}], ['S1', 'S2'], None],
            [[{'kind': 'table', 'title': 'T', 'columns': ['a', 'b'], 'rows': [['1'], ['2', '3', '4'], 'x', [], ['', ''], [0, 4.5]]}], ['S1'], None],
            [[{'kind': 'timeline', 'items': [{'when': 'Mon', 'text': 'did <b>x</b>', 's': 'S1'}, {'text': 'no when'}, {'when': 'Tue', 'text': ''}]}], ['S1'], None],
            [[{'kind': 'list', 'title': 'Open', 'items': [{'text': 'p', 'note': 'n', 's': 'S9'}]}, {'kind': 'choices', 'question': 'q', 'options': ['a', 'a', 'b', '', 7, 'c', 'd', 'e']}], ['S1'], None],
            [['nope', {'kind': 'html', 'html': '<script>'}, {'kind': 'numbers', 'items': []}, {'kind': 'table', 'columns': ['a'], 'rows': [['1']]}, {'kind': 'choices', 'options': ['', None]}, {'kind': 'list', 'items': 'x'}], [], None],
            [[{'kind': 'list', 'items': [{'text': str(i)}]} for i in range(20)], [], None], [[{'kind': 'list', 'items': [{'text': 'x' * 900 + ' 中'}]}], [], None], ['x', [], None], [None, [], None],
            [[{'kind': 'page', 'title': 'T', 'url': 'http://127.0.0.1:8790/'}, {'kind': 'page', 'url': 'http://127.0.0.1:8790/'}], [], 'at http://127.0.0.1:8790/，在这里'],
            [[{'kind': 'page', 'url': 'http://127.0.0.1:8790/x'}], [], 'at http://127.0.0.1:8790/xy'], [[{'kind': 'page', 'url': 'ftp://x.example/'}], [], None],
            [[{'kind': 'table', 'columns': list('abcdefgh'), 'rows': [list('12345678')] * 30}], [], None]],
        'next_of': [[None, 'make it 做吧', app_m, None], [{'do': 'say', 'matter': ''}, 'x', '', None], [{'do': 'say', 'matter': app_m, 'prompt': '  tell it  ', 'why': 7}, 'x', '', [app_m]],
                    [{'do': 'keep', 'why': 'a thought', 'prompt': 'p'}, 'x', '', None], [{'do': 'team', 'matter': app_m, 'n': 12, 'check': 'make test', 'team': 't-0123abcd'}, 'x', '', None],
                    [{'do': 'team', 'n': 0, 'check': 'a\nb'}, 'x', app_m, None], [{'do': 'team', 'n': True, 'check': 'x' * 1001, 'team': 't-xyz'}, 'x', '', None], [{'do': 'team', 'n': 3.0}, 'x', '', None],
                    [{'do': 'team', 'n': 5, 'check': '  ok  '}, 'x', '', None], [{'do': 'launch', 'matter': app_m}, 'go', lib_m, [app_m]], ['not a dict', ' go ', 'm-none', [app_m]],
                    [{'do': 'start', 'matter': 7, 'prompt': 'x' * 9000}, 'y', '', None], [{'do': 'say', 'matter': 'm-none'}, 'z', app_m, [app_m]]],
        'next_read': [None, '', 'not json', '[]', '{"do": "start"}',
                      json.dumps({'do': 'start', 'state': 'open', 'matter': 7, 'prompt': 'p', 'why': 'w', 'idea': 'i-1', 'kept': 's-1', 'session': 'S', 'how': 'start', 'at': 5, 'taken': 3, 'maybe': -1}),
                      json.dumps({'do': 'team', 'state': 'going', 'n': 20, 'taken': 2.5, 'maybe': True}), json.dumps({'do': 'x', 'state': 'open'}), json.dumps({'do': 'start', 'state': 'weird'}),
                      json.dumps({'do': 'say', 'state': 'done', 'at': True, 'kept': '', 'prompt': 7})],
        'went_read': [None, '', 'x', '{"kept": "s-1", "at": 5}', {'kept': 's-1', 'how': 'start', 'session': 'S', 'at': True}, {'kept': ''}, {'kept': 7}, [1], {'kept': 'k' * 100, 'session': 12, 'at': 2.5}],
        'looked_read': [None, '', 'null', '[]', json.dumps({'steps': [{'tool': 'matters', 'arg': {'a': 1}}, {'tool': 7}, 'x', {'tool': 'search', 'arg': ['a', None]}], 'note': 'hi'}),
                        '{"steps": "abc", "note": 5}', '{"steps": {"k": 1}}', json.dumps({'steps': [{'tool': 't', 'arg': i} for i in range(20)]})],
        'json': [['{' * 50, 40000], ['{"a": "a brace } in words", "b": {"c": 1}} and more', 40000], ['[1, {"a": 1}]', 40000], ['"{\\"x\\": 1}" {"y": 2}', 40000],
                 ['xxxxxxxxxx{"a": 1', 40000], ['{"a": 1}', 3], ['中文的前面 {"答": "好"}', 40000], ['{"a": 1} {"b": 2}', 40000], ['{"a" 1} {"b": 2}', 40000], ['}{"a":{}}', 40000]],
        'team_of': [{'n': 8}, {'n': 9}, {'n': 0}, {'n': -2}, {'n': '3'}, {'n': 2.0}, {'n': False}, {'check': ' a '}, {'check': 7}, {'team': 't-01234567'}, {'team': 't-0123456'}, {}],
        'plain': [['abc', 2], [7, 5], [2.5, 5], [True, 5], [None, 5], [[1], 5], ['  a   b  ', 10], [0, 5]],
        'work_st': [[{'state': 'answering', 'kind': 'work'}, None, None], [{'state': 'answered', 'kind': 'work', 'next': {'state': 'done'}}, {'st': 'cut'}, None],
                    [{'state': 'answered', 'kind': 'work', 'next': {'state': 'done'}}, {'st': 'with'}, None], [{'state': 'answered', 'kind': 'work', 'next': {'state': 'kept'}}, None, {'state': 'used'}],
                    [{'state': 'answered', 'kind': 'work', 'next': {'state': 'dropped'}}, None, {'state': 'odd'}], [{'state': 'failed', 'kind': 'work', 'next': None}, None, None],
                    [{'state': 'answered', 'kind': 'ask', 'next': {}}, None, None], [{'state': 'answered', 'kind': 'work'}, None, None], [{'state': 'answered', 'kind': 'work', 'next': {'state': 'going'}}, None, None]],
        'became': [[{'state': 'done', 'kept': 'k1', 'prompt': '  the   words ', 'at': 100}, [{'kept': 'k1', 'text': 'the words', 'at': 80}, {'kept': 'k1', 'text': 'the words', 'at': 75}, {'kept': 'k2', 'text': 'the words', 'at': 90}, {'kept': 'k1', 'text': 'the  words', 'at': 72}]],
                   [{'state': 'open', 'kept': 'k1'}, [{'kept': 'k1', 'text': '', 'at': 0}]], [None, []], [{'state': 'done', 'kept': 'k1', 'prompt': 'z'}, [{'kept': 'k1', 'text': 'z'}]]],
        'page_name': ['  the   console ', None, 7, 'x' * 40, 'x' * 41, 'a<b', 'tab\there', 'two\x00', '控制台', ['a']],
        'name_key': ['ＦlexProxy', 'Straße', '  the   CONSOLE ', 'ﬁle', 'ΣΑΣ', 'Ꭰ', '①'],
        'web_address': ['https://app.example/x?y=1#z', ' http://127.0.0.1:8080/a ', 'javascript:alert(1)', 'https://', 'https://a b', 'https://u:p@app.example/', '//app.example', 'HTTP://x.example/',
                        'https://app.example:99999/x', 'http://[::1', 'https://[::1]:80/', 'https://x.example:+80/', 'https://x.example:８０/', 'https://x℀y.example/', 'https://x.example/' + 'a' * 2001,
                        'https://@x.example/', 'https://:p@x.example/', 7, None, 'https://x.example:8_0/', 'https://x.example:_80/', 'http://例子.example/'],
        'terms_of': ['What did we decide about RocksDB snapshots?', '上周 garrulus 定了什么？', '没发的 7 个提交是哪些？', 'how is v0.25.0 going', 'what', '', 'A_B-c.d e2 f… 「年报」的问题，为什么',
                     'x1 y2 z3 aa bb cc dd ee ff', '_init_ --flag v2..'],
        'team_asked': ['继续派一队agent去优化flexyproxy', '派三个agent一起做', '让 5 个 agents 并行', '用十二个agent', '用十个agent', 'send a team of 4 to fix it', 'Spin up a TEAM to do it',
                       'put 3 agents on it', 'a team player', '组两个小队', '派 ١٢ 个 agent', 'team of agents', '几个 agent 一起看看', '安排 2 个 agent'],
        'card_leads': ['那就把看板', 'please open x', 'pleaseopen x', '好的例子', '那 就 , 好 ', '', '那就' * 5],
        'look_asked': ['打开 app 的控制台看看', '那就调出 app 的日志', 'open the app console', 'app 的测试挂了，看看', '看看 app 为什么挂了', '重新打开一下 app', 'pleaseopen x', '  打开', 'show'],
        'fp': ['', 'ship it', '中文'], 'clip': [['  a   b ', 10], ['一二三四五', 4], ['abc', 3], ['', 3], ['a\x1cb', 5]], 'day_start': [NOW, NOW - 3 * 3600, 1767225600.5],
        'material': [[['yearly report'], 7, mids['app'], 14000], [['yearly report'], 90, '', 14000], [['yearly report'], 7, mids['app'], 150], [['nothing like it'], 1, 'm-none', 14000],
                     [['the docs', 'parser', '中文'], 30, mids['lib'], 3000], [['help'], 0, mids['tool'], 14000]],
        'roots': [f'{app}/src/deep/file.py', app, f'{WS}/notes.txt', f'{HOME}/.local/x', '~/Projects/garden/workspace/lib/a', '~', '', 'relative/path', '/', f'{HOME}/scratch/wt/x'],
        'in_text': [[f'Bash(cd {app} && ls; cat {lib}/a.py)', ''], ['Read(~/Projects/garden/workspace/app/x.py)', ''], ['Edit(src/a.py)', app], ['*** Update File: lib.py\n*** Add File: /abs/x', lib],
                    [f'x{app}/y and "{lib}/z".', ''], ['', app]],
        'offered': offered, 'answers': answers,
    }
    with open(f'{root}/inputs.json', 'w', encoding='utf-8') as f:
        json.dump(I, f, ensure_ascii=False)


def setof(x):
    return sorted(x) if isinstance(x, (set, frozenset)) else x


def read(db, path):
    with open(f'{root}/inputs.json', encoding='utf-8') as f:
        I = json.load(f)
    NOW, T, L, ids = I['now'], I['tasks'], I['live'], I['ids']
    mids, app = ids['mids'], ids['mids']['app']
    book = K.Book(db)
    roots = M.Roots(HOME)
    m = M.Matters(book, roots=roots)
    rem = M.Remembered(CLAUDE, CODEX)
    out = {}
    q = lambda sql: fetch(book, sql)
    out['index'] = m.index(now=NOW)
    out['went'] = q('SELECT * FROM went ORDER BY kept, seg, n')
    out['went_seen'] = q('SELECT kept, mark, at FROM went_seen ORDER BY kept')
    out['matters'] = q('SELECT * FROM matters ORDER BY id')
    rows = m.rows()
    every = sorted(rows) + ['m-none']
    out['rows'] = rows
    g = m.gather(NOW)
    out['gather'] = {k: g[k] for k in ('rows', 'kept', 'of', 'tally', 'spaces', 'now')}
    out['gather fresh'] = m.gather(NOW, fresh=True)['of']
    out['parts'] = {mid: m.parts(rows[mid], T, NOW) for mid in sorted(rows)}
    out['desk'] = m.desk(L, T, NOW)
    out['desk bare'] = m.desk({}, [], NOW + 8 * 86400)
    out['words'] = [m.words(), m.words(since=NOW - 86400, live=L), m.words(since=NOW - 5 * 86400, until=NOW - 86400, limit=5)] + [m.words(matter=mid, limit=40, live=L) for mid in every]
    out['turn'] = [m.turn(k, seg, n, limit=3) for k, seg, n in ids['words']] + [m.turn(ids['k'][0], 1, 2), m.turn('s-none', 1, 1)]
    out['view'] = {}
    out['part'] = []
    out['commit'] = []
    for mid in every:
        v = out['view'][mid] = m.view(mid, L, T, NOW)
        for p in (v or {}).get('parts') or []:
            out['part'].append(m.part(mid, p['id'], T, NOW))
        for c in (v or {}).get('ahead') or []:
            out['commit'].append(m.commit(mid, c['id']))
    out['part'] += [m.part(app, pid, T, NOW) for pid in ('t:none', 'g:v9', 'x', 'a:', 't:odd')]
    out['commit'] += [m.commit(app, h) for h in (ids['commit'], ids['commit'][:10], '--all', 'main')] + [m.commit(mids['lib'], ids['commit'])]
    out['view fresh'] = m.view(app, L, T, NOW, fresh=True)
    out['ideas'] = [m.ideas(state=st) for st in ('open', 'used', 'dropped', None, 'odd')] + [m.ideas(state=None, limit=2)]
    out['named'] = [m.named(t) for t in I['named']]
    out['card_named'] = [m.card_named(t, own=o, verb=v) for t, o, v in I['card_named']]
    out['page_named'] = [m.page_named(t, own=o, verb=v) for t, o, v in I['page_named']]
    out['pages_of'] = m.pages_of()
    out['of_kept'] = [m.of_kept(k) for k in ids['k'] + ['k-none', None]]
    out['asks'] = [m.asks(0, kind) for kind in ('say', 'ask', 'show', 'work', None)] + [m.asks(NOW - 225, None, limit=3)]
    out['ask'] = [m.ask(a) for a in ids['asks'] + ['a-none']]
    out['learned'] = m.learned(rows)
    out['learned_text'] = m.learned_text()
    out['judge_prompt'] = m.judge_prompt('打开那个代理的页面 {text}', out['desk']['cards'])
    out['product'] = [m.product(mid) for mid in every]
    out['material'] = [m.material(terms, days, matter, T, NOW, room=room) for terms, days, matter, room in I['material']]
    out['sync'] = m.sync(app, L, T, NOW, check=ids['cid'])
    out['check'] = [m.check(app, ids['cid'], {}, L, T, NOW), m.check(app, 'no-such', {}, L, T, NOW), m.check('m-none', ids['cid'], {}, L, T, NOW)]
    stood, kept_qs = [], json.loads(q("SELECT qs FROM checks WHERE id = '%s'" % ids['cid'])[0]['qs'])
    for mid in every:
        got = m._stand(mid, L, T, NOW)
        stood.append(None if not got else {'mid': got[1], 'checks': m._checks(got[2], got[3], got[4], got[5], got[6], NOW),
                                           'still': [m._still(qq, got[3], got[4], got[5], got[6]) for qq in kept_qs]})
    out['stand'] = stood
    out['remembered'] = m.remembered(T, rem, NOW)
    out['model'] = m.model(T)
    out['rules'] = rem.rules({WS: 'garden', f'{WS}/': 'twice'})
    out['skills'] = rem.skills([ids['repos']['app'], ids['repos']['lib']])
    out['memory_dirs'] = rem.memory_dirs()
    out['front'] = [rem.front(p) for p in (f'{CLAUDE}/CLAUDE.md', f'{CODEX}/AGENTS.md', f'{CLAUDE}/skills/git-home/SKILL.md', f'{HOME}/none.md')]
    out['tools_used'] = M.tools_used(book, NOW - 30 * 86400)
    out['repo'] = {name: m.repo.of(p, NOW, fresh=True) for name, p in ids['repos'].items()}
    out['repo since'] = [m.repo.since(ids['repos']['app'], 0, int(NOW) + 100), m.repo.since(ids['repos']['app'], int(NOW) - 2 * 86400, int(NOW), 1)]
    out['repo release'] = [m.repo.release(ids['repos']['app'], 'v1.0'), m.repo.release(ids['repos']['tool'], 'v0.1')]
    out['repo tags'] = [m.repo.tags(p, 6) for p in ids['repos'].values()]
    out['roots'] = [roots.of(p) for p in I['roots']]
    out['in_text'] = [roots.in_text(t, f) for t, f in I['in_text']]
    pages = m.pages_of()
    visible = {mid for mid, r in rows.items() if not r['hidden']}
    out['judge_read'] = [m.judge_read(r, visible, pages if p else None, offered=o) for r, p, o in I['judge']]
    src = [{'id': 'S1', 'kind': 'turn'}, {'id': 'S2', 'kind': 'task'}, {'id': 'S3', 'kind': 'day'}]

    def answer(r, material):
        try:
            return list(m.answer_read(r, src, material))
        except ValueError as e:
            return f'ValueError: {e}'

    def work(r, material):
        try:
            return list(m.work_read(r, src, 'the words 的', app, visible, material))
        except ValueError as e:
            return f'ValueError: {e}'
    out['answer_read'] = [answer(r, mat) for r, mat in I['answer']]
    out['work_read'] = [work(r, mat) for r, mat in I['answer']] + [work(json.dumps({'answer': 'x', 'next': nx}), None) for nx, _, _, _ in I['next_of']]
    out['blocks_read'] = [M.Matters.blocks_read(b, set(i), t) for b, i, t in I['blocks']]
    out['next_of'] = [m.next_of(nx, t, mt, set(i) if i is not None else None) for nx, t, mt, i in I['next_of']]
    out['next_read'] = [m.next_read(r) for r in I['next_read']]
    out['went_read'] = [m.went_read(r) for r in I['went_read']]
    out['looked_read'] = [M.Matters.looked_read(r) for r in I['looked_read']]
    out['json'] = [M.Matters._json(r, most) for r, most in I['json']]
    out['team_of'] = [M.Matters._team_of(nx) for nx in I['team_of']]
    out['plain'] = [M.Matters._plain(v, n) for v, n in I['plain']]
    out['work_st'] = [M.Matters.work_st(a, w, i) for a, w, i in I['work_st']]
    out['became'] = [M.Matters.became(nx, ws) for nx, ws in I['became']]
    out['page_name'] = [M.Matters.page_name(x) for x in I['page_name']]
    out['name_key'] = [M.Matters._name_key(x) for x in I['name_key']]
    out['web_address'] = [M.Matters.web_address(x) for x in I['web_address']]
    out['terms_of'] = [M.terms_of(t) for t in I['terms_of']]
    out['team_asked'] = [M.team_asked(t) for t in I['team_asked']]
    out['card_leads'] = [M.card_leads(t) for t in I['card_leads']]
    out['look_asked'] = [M.look_asked(t) for t in I['look_asked']]
    out['fp'] = [M.fp(t) for t in I['fp']]
    out['clip'] = [M.clip(s, n) for s, n in I['clip']]
    out['day_start'] = [M.day_start(t) for t in I['day_start']]
    out['texts'] = {'JUDGE': M.JUDGE, 'ANSWER': M.ANSWER, 'WORK': M.WORK, 'TEAM_HINT': M.TEAM_HINT, 'SCHEMA': M.SCHEMA,
                    'WORK formatted': M.WORK.format(text='the words {x}', hint=M.TEAM_HINT, matters='m-1 | app', material='[S1] a'),
                    'ANSWER formatted': M.ANSWER.format(q='a question', material='[S1] a'),
                    'PROMPT': B.PROMPT, 'prompt': [B.prompt('the words {text}', ''), B.prompt('w', '- <<<x>>> -> kept as an idea')], 'STEPS': B.STEPS,
                    'LOOKUPS': B.LOOKUPS, 'CONCEPTS': M.CONCEPTS, 'TIES': M.TIES, 'CARD_WORDS': M.CARD_WORDS, 'CARD_SPANS': M.CARD_SPANS, 'CARD_OF': M.CARD_OF,
                    'ASK_WORDS': M.ASK_WORDS, 'CARDS': M.CARDS, 'MATTER_CARDS': M.MATTER_CARDS, 'ASK_NOISE': sorted(M.ASK_NOISE), 'CJK_NOISE': M.CJK_NOISE,
                    'patterns': [M.CARD_VERB, M.CARD_HERE, M.CARD_SEE, M.PATH_END],
                    'limits': [M.IDEA_MAX, M.READ_MAX, M.NOTE_MAX, M.FOUND_MAX, M.BLOCK_MAX, M.PAGE_NAME_MAX, M.PAGES_MAX, M.DAY_AT, M.ACTIVE, M.TEAM_N, M.NEXT_DO,
                               M.NEXT_STATES, M.COUNTED, M.STAGES]}
    with open(path, 'w', encoding='utf-8') as f:
        json.dump(out, f)  # (ensure_ascii: a half character the Python keeps from a reply is written as its escape)


def work(db, path, claude):
    with open(f'{root}/inputs.json', encoding='utf-8') as f:
        I = json.load(f)
    NOW, T, L, ids = I['now'], I['tasks'], I['live'], I['ids']
    mids, k = ids['mids'], ids['k']
    app, lib, tool = mids['app'], mids['lib'], mids['tool']
    a, n, i = ids['asks'], ids['notes'], ids['ideas']
    book = K.Book(db)
    m = M.Matters(book, roots=M.Roots(HOME))
    rem = M.Remembered(claude, CODEX)
    m.index(now=NOW)
    n_of = lambda kid, text: fetch(book, "SELECT n FROM said WHERE kept = ? AND text = ?", (kid, text))[0]['n']
    did = [m.set(app, title='  Renamed   改名 '), m.set(lib, into=app), m.set(app, into=lib), m.set(tool, before=ids['hand']), m.set(lib, into=''), m.set('m-none', title='x'),
           m.set(ids['gone'], hidden=False), m.set(ids['portal'], into=ids['hand']),
           m.move(k[0], 1, n_of(k[0], 'fix the helper too'), tool), m.move(k[0], 1, n_of(k[0], 'and what did that change'), ''), m.move(k[1], 1, 1, 'm-none'),
           m.idea_add('a new idea 新', lib, 'named', now=NOW + 2), m.idea_add('of a matter that is none', 'm-none', 'named', now=NOW + 3), m.idea_set(i[0], matter=lib), m.idea_set(i[1], used='a use'),
           m.idea_set(i[3], matter='m-none'), m.idea_set('i-none', state='open'),
           m.product_set(app, 'http://127.0.0.1:8791/', '控制台', now=NOW + 3), m.product_set(app, 'http://127.0.0.1:22090', 'FlexProxy', now=NOW + 4),
           m.product_set(app, 'http://127.0.0.1:5173/', 'dev', by='agent-2', ask=True, now=NOW + 5), m.product_set(app, 'http://127.0.0.1:5174/', 'dev 2', was='dev', now=NOW + 6),
           m.product_set(app, 'http://127.0.0.1:8791/', '控制台', by='agent-1', now=NOW + 7), m.product_set(app, 'http://127.0.0.1:9999/', '控制台', by='agent-1', now=NOW + 8),
           m.product_ok(app, 'DOCS'), m.product_set(app, '', 'docs', now=NOW + 9), m.product_set(app, '', was='gone'), m.product_set(ids['hand'], 'http://127.0.0.1:9000', 'Room', by='a', now=NOW + 10),
           m.note_set(app, n[1], 'dropped'), m.note_set(app, n[2], 'open'), m.note_set(app, n[3], 'dropped'), list(m.notes_take(app, [n[0], n[1], n[2]])[::2]),
           m.notes_went([n[0]], 'task'), m.notes_went([n[2]], 'open'),
           m.ask_set(a[4], 'sent', final=app), m.ask_claim(a[5]), m.ask_set(a[5], 'dropped', frm=('judged',), kind='say'), m.ask_went(a[4], {'kept': k[0], 'session': 'S', 'how': 'start'}, now=NOW + 11),
           m.next_take(a[9], now=NOW + 12), m.next_take(a[9], now=NOW + 13), m.next_set(a[9], m.next_read(json.dumps({'do': 'start', 'state': 'open'})), state='done', kept=k[0], at=NOW + 12),
           m.next_take(a[13], now=NOW + 1000), m.forget(a[2]), m.forget(a[2]), m.synced(app, at=NOW + 8, now=NOW + 9), m.synced(app, at='odd', now=NOW + 7),
           rem.rule_set(f'f:{M.Remembered.enc(WS)}/the-app.md', False), rem.rule_set(f'f:{M.Remembered.enc(WS)}/aside.md.off', True)]
    m.settle()
    m.index(now=NOW + 20)
    q = lambda sql: fetch(book, sql)
    out = {'did': did, 'matters': q("SELECT id, kind, key, title, titled, pos, made, into_, hidden IS NOT NULL hidden FROM matters ORDER BY id"),
           'went': q('SELECT * FROM went ORDER BY kept, seg, n'), 'ideas': q("SELECT id, text, at, matter, how, state, used, closed IS NOT NULL closed FROM ideas ORDER BY id"),
           'asks': q("SELECT id, text, at, kind, matter, why, state, final, answer, sources, done IS NOT NULL done, blocks, next, went, found, looked FROM asks ORDER BY id"),
           'pages': q('SELECT * FROM pages ORDER BY matter, name'), 'notes': q('SELECT id, matter, url, x, y, w, h, text, at, state, done IS NOT NULL done FROM notes ORDER BY id'),
           'meta': q("SELECT key, value FROM meta WHERE key LIKE 'sync:%' ORDER BY key"),
           'memory': sorted(os.listdir(f'{claude}/projects/{M.Remembered.enc(WS)}/memory'))}
    with open(f'{claude}/projects/{M.Remembered.enc(WS)}/memory/MEMORY.md', 'rb') as f:
        out['index'] = f.read().decode('utf-8', 'replace')
    with open(f'{claude}/projects/{M.Remembered.enc(WS)}/memory/.aside.json', 'rb') as f:
        out['aside'] = f.read().decode('utf-8', 'replace')
    with open(path, 'w', encoding='utf-8') as f:
        json.dump(out, f)  # (ensure_ascii: a half character the Python keeps from a reply is written as its escape)


if mode == 'make':
    make()
elif mode == 'read':
    read(sys.argv[4], sys.argv[5])
else:
    work(sys.argv[4], sys.argv[5], sys.argv[6])
