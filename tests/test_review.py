"""Looking back (review.py): the spans, what a report is written from, which is due, and a week's look outside.

    python3 -m unittest discover -s tests

Everything runs on a temporary record with a clock of its own; the models are functions here, none is called."""
import contextlib
import importlib.machinery
import importlib.util
import json
import os
import subprocess
import sys
import tempfile
import unittest
from datetime import date, datetime
import os as _os, sys as _sys
_sys.path.insert(0, _os.path.dirname(_os.path.abspath(__file__)))
import standin  # noqa: E402,F401  (no test starts the real Zellij: see standin.py)

HERE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
TMP = os.path.realpath(tempfile.mkdtemp(prefix='sturnus-review-'))
ENV = dict(STURNUS_CONF=f'{TMP}/conf/config.json', STURNUS_CACHE=f'{TMP}/cache', AMAIL_HOME=f'{TMP}/mail', STURNUS_TASKS=f'{TMP}/tasks.db',
           AMAIL_CLAUDE_SESSIONS=f'{TMP}/none', CLAUDE_CONFIG_DIR=f'{TMP}/claude')


@contextlib.contextmanager
def environ():
    """This file's own folders, for as long as the program is loaded or called: the other tests' decks and hooks go by
    the environment as they left it."""
    keep = dict(os.environ)
    os.environ.update(ENV)
    try:
        yield
    finally:
        os.environ.clear()
        os.environ.update(keep)


def load(name):
    loader = importlib.machinery.SourceFileLoader(name.split('.')[0], os.path.join(HERE, name))
    module = importlib.util.module_from_spec(importlib.util.spec_from_loader(loader.name, loader))
    loader.exec_module(module)
    return module


K, R = load('kept.py'), load('review.py')
N = [0]
at = lambda y, m, d, h=12, mi=0: datetime(y, m, d, h, mi).timestamp()
REPORT = {'headline': '发布了 0.9', 'work': [{'thing': '发布', 'project': 'app', 'did': ['发了 0.9'], 'state': 'done', 's': ['S1']}],
          'open': [{'what': '手机没验', 'next': '装上试', 'who': 'me', 's': ['S1']}], 'problems': [], 'lessons': ['先在副本上试'],
          'ideas': [{'what': '加用量页', 'by': 'user', 's': ['S9']}], 'projects': [], 'dig': []}


class Fake:
    """A record with two sessions, a clock, and models that note what they were asked."""

    def __init__(self, now, answer=None, found=None):
        N[0] += 1
        self.book, self.now, self.asked, self.searched = K.Book(os.path.join(TMP, f'r{N[0]}.db')), now, [], []
        self.answer, self.found, self.fail = answer or (lambda p: json.dumps(REPORT, ensure_ascii=False)), found, False
        self.space = self.book.space_add('garden', ['/r/garden'])
        self.a = self.book.add('发布 0.9', '/r/garden/app', 'claude', self.space)
        self.b = self.book.add('', '/r/else', 'codex')
        self.n = {}
        self.rv = R.Reviews(self.book, self.ask, self.search if found else None, lambda a, b: [], lambda: self.now)

    def ask(self, prompt):
        self.asked.append(prompt)
        if self.fail:
            raise RuntimeError('exit 1')
        return self.answer(prompt)

    def search(self, prompt):
        self.searched.append(prompt)
        return self.found(prompt)

    def say(self, kid, who, text, when):
        self.n[kid] = self.n.get(kid, 0) + 1
        self.book.say(kid, 1, f'/t/{kid}.jsonl', self.n[kid], [{'who': who, 'text': text, 'at': when}])
        self.rv.seen = (0, set())  # (the days that have anything are looked up anew)


class Spans(unittest.TestCase):
    def test_a_day_begins_at_four_in_the_morning(self):
        self.assertEqual(R.key_at('day', at(2026, 11, 29, 3, 59)), '2026-11-28')
        self.assertEqual(R.key_at('day', at(2026, 11, 29, 4, 0)), '2026-11-29')
        since, until = R.bounds('day', '2026-11-28')
        self.assertEqual((since, until), (at(2026, 11, 28, 4), at(2026, 11, 29, 4)))

    def test_weeks_months_and_years_are_made_of_days(self):
        self.assertEqual(R.days('week', '2026-W48'), (date(2026, 11, 23), date(2026, 11, 29)))
        self.assertEqual(R.days('month', '2026-02'), (date(2026, 2, 1), date(2026, 2, 28)))
        self.assertEqual(R.days('month', '2028-02')[1], date(2028, 2, 29))
        self.assertEqual(R.days('year', '2026'), (date(2026, 1, 1), date(2026, 12, 31)))
        self.assertEqual(R.key_at('week', at(2026, 11, 30, 3)), '2026-W48')  # (Monday before four: still Sunday's week)
        self.assertEqual(R.key_at('month', at(2026, 12, 1, 2)), '2026-11')
        self.assertEqual(R.key_at('year', at(2027, 1, 1, 1)), '2026')
        self.assertEqual([k for _, k in R.parts('week', '2026-W48')], [f'2026-11-{d}' for d in range(23, 30)])
        self.assertEqual(len(R.parts('month', '2026-11')), 30)
        self.assertEqual(R.parts('year', '2026')[0], ('month', '2026-01'))
        self.assertEqual(R.parts('day', '2026-11-28'), [])

    def test_the_span_before_and_after(self):
        self.assertEqual(R.step('day', '2026-12-01', -1), '2026-11-30')
        self.assertEqual(R.step('week', '2026-W53', 1), '2027-W01')
        self.assertEqual(R.step('month', '2026-12', 1), '2027-01')
        self.assertEqual(R.step('year', '2026', -1), '2025')

    def test_a_key_that_names_no_span(self):
        for span, key in (('day', '2026-13-01'), ('day', '2026-11'), ('week', '2026-W60'), ('month', '2026-00'), ('year', '26'), ('hour', '2026'), ('day', '../etc'),
                          ('day', '9999-12-31'), ('year', '9999'), ('day', '0001-01-01'), ('month', '1969-12'), ('week', '3000-W01')):
            self.assertIsNone(R.days(span, key), (span, key))

    def test_the_days_anything_was_said_on_agree_with_the_clock_when_it_is_put_forward_and_back(self):
        code = '''import importlib.machinery, importlib.util, sys, time
from datetime import datetime
def load(n):
    l = importlib.machinery.SourceFileLoader(n.split('.')[0], sys.argv[1] + '/' + n); m = importlib.util.module_from_spec(importlib.util.spec_from_loader(l.name, l)); l.exec_module(m); return m
K, R = load('kept.py'), load('review.py')
b = K.Book(sys.argv[2]); kid = b.add('t', '/x', 'claude'); out = []
for i, when in enumerate((datetime(2026, 3, 8, 4, 30), datetime(2026, 3, 8, 3, 59), datetime(2026, 11, 1, 3, 30), datetime(2026, 11, 1, 4, 0), datetime(2026, 7, 1, 3, 59, 59))):
    b.say(kid, 1, '/t', i + 1, [{'who': 'user', 'text': 'x', 'at': when.timestamp()}]); out.append(R.key_at('day', when.timestamp()))
rv = R.Reviews(b, None)
print(sorted(set(out)) == sorted(rv.active()), sorted(rv.active()))'''
        r = subprocess.run([sys.executable, '-c', code, HERE, os.path.join(TMP, 'dst.db')], env={**os.environ, 'TZ': 'America/Los_Angeles'}, capture_output=True, text=True, timeout=30)
        self.assertEqual(r.stdout.strip(), "True ['2026-03-07', '2026-03-08', '2026-06-30', '2026-10-31', '2026-11-01']", r.stderr[-400:])


class Material(unittest.TestCase):
    def test_a_conversation_is_cut_at_the_persons_words(self):
        rows = [{'who': 'assistant', 'text': '昨晚的活做完了', 'at': 1}, {'who': 'user', 'text': '发 0.9', 'at': 2}, {'who': 'user', 'text': '再推到远端', 'at': 3},
                {'who': 'assistant', 'text': '我先看看', 'at': 4}, {'who': 'assistant', 'text': '0.9 已发布', 'at': 5},
                {'who': 'user', 'text': '<task-notification>done</task-notification>', 'at': 6}, {'who': 'user', 'text': '[amail] mail for you', 'at': 7},
                {'who': 'user', 'text': '下一步呢', 'at': 8}]
        self.assertEqual(R.turns(rows), [{'at': 1, 'ask': [], 'reply': '昨晚的活做完了'}, {'at': 2, 'ask': ['发 0.9', '再推到远端'], 'reply': '0.9 已发布'},
                                         {'at': 8, 'ask': ['下一步呢'], 'reply': ''}])

    def test_a_long_day_is_told_in_the_room_there_is(self):
        one = {'title': 't', 'kind': 'Claude Code', 'where': 'w', 'turns': [{'at': i, 'ask': ['问' * 1200], 'reply': '答' * 5000} for i in range(400)]}
        text = R.fit([('S1', one), ('S2', {**one, 'turns': one['turns'][:3]})], room=20000)
        self.assertLessEqual(len(text), 20000)
        self.assertIn('【S1】', text)
        self.assertIn('【S2】', text)  # (the short session is not pushed out by the long one)
        self.assertIn('轮略去', text)
        self.assertEqual(R.ends('abcdefghij' * 10, 20)[:14], 'abcdefghijabcd')
        self.assertTrue(R.ends('abcdefghij' * 10, 20).endswith('efghij'))

    def test_a_models_answer_is_kept_within_bounds(self):
        b = R.tidy({'headline': 'h' * 900, 'work': [{'thing': 'x', 'did': 'one thing', 'state': 'flying', 's': ['s1', 'S7', '【S1】', 5]}, {'did': ['no name']}, 'text'],
                    'open': 'not a list', 'lessons': ['a lesson', {'what': 'another', 's': 'S1'}], 'ideas': [{'what': 'i', 'by': 'him'}], 'problems': [{'what': 'p', 'fixed': 'yes'}],
                    'projects': [{'name': 'n' * 200, 'why': None}], 'dig': None}, {'S1': 'k1'})
        self.assertEqual(len(b['headline']), 240)
        self.assertEqual(b['work'], [{'thing': 'x', 'project': '', 'did': ['one thing'], 'state': 'going', 's': ['k1']}])
        self.assertEqual(b['open'], [])
        self.assertEqual(b['lessons'], [{'what': 'a lesson', 's': []}, {'what': 'another', 's': ['k1']}])
        self.assertEqual(b['ideas'], [{'what': 'i', 'by': 'agent', 's': []}])
        self.assertEqual(b['problems'][0]['fixed'], False)
        self.assertEqual(len(b['projects'][0]['name']), 60)
        self.assertEqual(R.tidy('nothing', {})['work'], [])
        self.assertEqual(R.one('a\x1b[31mb\x07\u2028c\n d', 40), 'a [31mb c d')  # (nothing that moves a terminal's cursor, or breaks a line of a page's script)
        with self.assertRaises(ValueError):
            R.answer('I could not do that.')


class Due(unittest.TestCase):
    def setUp(self):
        self.f = Fake(at(2026, 12, 1, 12))  # (a Tuesday noon)
        f = self.f
        f.say(f.a, 'user', '发 0.9', at(2026, 11, 28, 10))
        f.say(f.a, 'assistant', '0.9 已发布', at(2026, 11, 28, 11))
        f.say(f.b, 'user', '半夜接着改', at(2026, 11, 29, 2))  # (past midnight: the 28th's)
        f.say(f.a, 'user', '看看日志', at(2026, 11, 30, 9))
        f.say(f.a, 'user', '今天的事', at(2026, 12, 1, 9))

    def test_what_is_over_is_written_the_latest_first_and_today_is_not(self):
        f, done = self.f, []
        self.assertEqual(f.rv.due(), ('day', '2026-11-30'))
        for _ in range(12):
            what = f.rv.due()
            if not what:
                break
            done.append(what)
            f.rv.next = 0
            self.assertTrue(f.rv.step())
        self.assertEqual(done, [('day', '2026-11-30'), ('day', '2026-11-28'), ('week', '2026-W48'), ('month', '2026-11')])
        self.assertEqual(f.rv.left, 0)
        self.assertIsNone(f.book.review('day', '2026-12-01'))
        self.assertIsNone(f.book.review('year', '2026'))  # (still running)
        self.assertEqual(len(f.asked), 4)

    def test_a_days_report_is_read_from_what_was_said(self):
        f = self.f
        self.assertTrue(f.rv.write('day', '2026-11-28'))
        p = f.asked[0]
        self.assertIn('【S1】发布 0.9（Claude Code；garden · garden/app）', p)
        self.assertIn('他：发 0.9', p)
        self.assertIn('agent：0.9 已发布', p)
        self.assertIn('【S2】半夜接着改（Codex；未归入工作区 · r/else）', p)  # (no title: its first words)
        self.assertNotIn('看看日志', p)
        r = f.book.review('day', '2026-11-28')
        b = json.loads(r['body'])
        self.assertEqual((r['whole'], r['head']), (1, '发布了 0.9'))
        self.assertEqual(b['work'][0]['s'], [f.a])
        self.assertEqual(b['ideas'][0]['s'], [])  # (a mark the day has no session for)
        self.assertEqual(b['sessions'], {f.a: '发布 0.9'})
        self.assertEqual(b['stats']['sessions'], 2)
        self.assertEqual(b['stats']['asks'], 2)
        self.assertEqual(b['stats']['spaces'][0], ['garden', 2])

    def test_nothing_new_said_no_model_asked_again(self):
        f = self.f
        f.rv.write('day', '2026-11-28')
        f.rv.write('day', '2026-11-28')
        self.assertEqual(len(f.asked), 1)
        f.rv.write('day', '2026-11-28', anew=True)
        self.assertEqual(len(f.asked), 2)

    def test_a_week_asked_for_gets_its_days_first(self):
        f = self.f
        f.rv.want('week', '2026-W49')  # (the running week: Monday's day, then today's as far as it goes)
        for _ in range(6):
            if not f.rv.step(on=False):
                break
        self.assertEqual(f.rv.asked, [])
        self.assertEqual([p.split('（')[1].split('）')[0] for p in f.asked], ['2026-11-30 周一', '2026-12-01 周二', '2026-11-30 到 2026-12-06'])
        self.assertIn('## 2026-11-30 周一\n发布了 0.9', f.asked[2])
        self.assertIn('[S1]', f.asked[2])
        self.assertEqual(f.book.review('week', '2026-W49')['whole'], 0)
        self.assertEqual(f.book.review('day', '2026-12-01')['whole'], 0)
        # (asked for again at once: nothing was said since, so no model is asked)
        f.rv.want('week', '2026-W49')
        while f.rv.step(on=False):
            pass
        self.assertEqual(len(f.asked), 3)

    def test_a_running_day_is_not_written_over_and_over(self):
        f = self.f
        f.rv.want('week', '2026-W49')
        while f.rv.step(on=False):
            pass
        n = len(f.asked)
        f.say(f.a, 'user', '又说了一句', f.now + 5)  # (a session goes on talking)
        f.now += 60
        self.assertIsNone(f.rv.need('week', '2026-W49'))  # (written a minute ago: fresh enough)
        f.rv.open('week', '2026-W49')
        self.assertEqual(f.rv.asked, [])
        f.now += R.AGAIN
        f.rv.open('week', '2026-W49')
        self.assertEqual(f.rv.asked, [('week', '2026-W49', '')])
        while f.rv.step(on=False):
            pass
        self.assertEqual(len(f.asked), n + 1)  # (today's again; it came out the same, so the week's stands)
        made = f.book.review('week', '2026-W49')['made']
        self.assertEqual(made, f.now)  # (and stands as of now: opening it does not ask again)
        f.rv.open('week', '2026-W49')
        self.assertEqual(f.rv.asked, [])

    def test_opening_asks_only_for_what_is_missing(self):
        f = self.f
        f.rv.open('day', '2026-11-27')  # (nothing was said that day)
        f.rv.open('day', '2026-12-05')  # (not begun)
        self.assertEqual(f.rv.asked, [])
        f.rv.open('day', '2026-11-28')
        f.rv.open('day', '2026-11-28')
        self.assertEqual(f.rv.asked, [('day', '2026-11-28', '')])
        f.rv.step(on=False)
        f.rv.open('day', '2026-11-28')
        self.assertEqual(f.rv.asked, [])

    def test_a_model_that_fails_is_not_hammered(self):
        f = self.f
        f.fail = True
        for _ in range(8):
            f.rv.next = 0
            f.rv.step()
        self.assertEqual(len(f.asked), 2)  # (each day that is over, once)
        self.assertIsNone(f.rv.due())  # (the week waits for its days: it is not read without them)
        self.assertIn('exit 1', f.rv.errors[('day', '2026-11-30')])
        f.now += 601
        self.assertEqual(f.rv.due(), ('day', '2026-11-30'))
        # (asked for by the person: tried once, then left with its error, not asked on and on)
        f.rv.want('week', '2026-W48')
        for _ in range(5):
            f.rv.step(on=False)
        self.assertEqual(f.rv.asked, [])
        self.assertIn('exit 1', f.rv.view('week', '2026-W48')['error'])
        n = len(f.asked)
        f.rv.open('week', '2026-W48')
        self.assertEqual(f.rv.asked, [])  # (opening it again does not ask again: the person does)
        self.assertEqual(len(f.asked), n)
        # (four times in all, then it is given up on, and the week is read without it)
        f.fail, f.rv.tried[('day', '2026-11-30')] = False, (4, f.now)
        f.rv.tried.pop(('day', '2026-11-28'), None)
        self.assertEqual(f.rv.due(), ('day', '2026-11-28'))
        f.rv.step()
        f.rv.next = 0
        self.assertEqual(f.rv.due(), ('week', '2026-W48'))

    def test_what_failed_is_remembered_when_the_deck_starts_again(self):
        f = self.f
        f.fail = True
        f.rv.step()
        again = R.Reviews(f.book, f.ask, None, lambda a, b: [], lambda: f.now)
        self.assertEqual(again.tried[('day', '2026-11-30')][0], 1)
        self.assertEqual(again.due(), ('day', '2026-11-28'))  # (not the one that has just failed)
        f.fail = False
        f.now += 601
        again.step()
        self.assertNotIn(('day', '2026-11-30'), R.Reviews(f.book, f.ask, None, lambda a, b: [], lambda: f.now).tried)
        later = R.Reviews(f.book, f.ask, None, lambda a, b: [], lambda: f.now + 8 * 86400)
        self.assertEqual(later.tried, {})

    def test_no_more_are_written_unasked_in_a_day_than_allowed(self):
        f = self.f
        for _ in range(6):
            f.rv.next = 0
            f.rv.step(per_day=2)
        self.assertEqual(len(f.asked), 2)
        f.rv.want('month', '2026-11')  # (what the person asks for is written all the same)
        while f.rv.step(on=False, per_day=2):
            pass
        self.assertEqual(len(f.asked), 3)
        f.now += 86400 + 1
        f.rv.next = 0
        self.assertTrue(f.rv.step(per_day=2))

    def test_a_year_asked_for_is_written_though_everything_is_slow_and_the_talk_goes_on(self):
        f = self.f

        def slow(prompt):  # (each call takes a quarter of an hour, and a session says something meanwhile)
            f.now += 900
            f.say(f.a, 'user', f'又一句 {len(f.asked)}', f.now - 60)
            return json.dumps({**REPORT, 'headline': f'第 {len(f.asked)} 份'}, ensure_ascii=False)
        f.answer = slow
        f.rv.want('year', '2026')
        for _ in range(40):
            if not f.rv.step(on=False):
                break
        self.assertEqual(f.rv.asked, [])
        self.assertEqual(f.rv.wrote, {})
        # (the three days that have anything, the two months, the year: each once)
        self.assertEqual([p.split('（')[1].split('）')[0] for p in f.asked],
                         ['2026-11-28 周六', '2026-11-30 周一', '2026 年 11 月', '2026-12-01 周二', '2026 年 12 月', '2026 年'])
        self.assertTrue(f.book.review('year', '2026')['head'])

    def test_a_day_of_nothing_but_the_harness_is_noted_once(self):
        f = Fake(at(2026, 12, 1, 12))
        f.say(f.a, 'user', '<command-name>/clear</command-name>', at(2026, 11, 28, 10))
        f.rv.step()
        self.assertEqual(f.asked, [])
        self.assertEqual(f.book.review('day', '2026-11-28')['body'], '')
        self.assertTrue(f.rv.view('day', '2026-11-28')['empty'])
        f.rv.next = 0
        self.assertEqual(f.rv.due(), ('week', '2026-W48'))

    def test_the_page_is_given_the_spans_beside_it(self):
        f = self.f
        f.rv.write('day', '2026-11-28')
        v = f.rv.view('day', '2026-11-30')
        self.assertEqual((v['before'], v['after'], v['has'], v['body'], v['running']), ('2026-11-28', '2026-12-01', True, None, False))
        self.assertEqual([(k['key'], k['made']) for k in v['keys']], [('2026-11-28', True), ('2026-11-30', False), ('2026-12-01', False)])
        self.assertTrue(f.rv.view('day', '2026-12-01')['running'])
        self.assertEqual(f.rv.brief()['day']['key'], '2026-11-28')
        self.assertNotIn('week', f.rv.brief())
        self.assertIn('发布了 0.9', R.text_of(f.rv.view('day', '2026-11-28')))


class Outside(unittest.TestCase):
    """A week's look outside: nothing of the person's own reaches the search."""

    PLAN = {'topics': [{'flow': 'tools', 'topic': '管理多个 AI 编码会话的面板', 'why': '对照同类做法', 'queries': ['multi agent session dashboard 2026', 'zorvex dashboard']},
                       {'flow': 'tools', 'topic': 'Zorvex 的竞品', 'why': 'x', 'queries': ['dashboards']},
                       {'flow': 'fixes', 'topic': 'TestFlight 自动上传', 'why': '省手工', 'queries': ['app release automation', '~/zorvex/app upload', '松鸦 上传']},
                       {'flow': 'off', 'topic': '关掉的一类', 'why': 'x', 'queries': ['q']}, {'flow': 'nope', 'topic': 't', 'queries': ['q']}, 'text']}
    FOUND = {'finds': [{'n': 1, 'title': 'A panel', 'url': 'https://example.com/a', 'when': '2026-11', 'what': 'w', 'use': 'u'},
                       {'n': 1, 'title': 'Bad link', 'url': 'javascript:alert(1)'}, {'n': 2, 'title': 'T', 'url': 'http://example.org/t'},
                       {'n': 9, 'title': 'No such subject', 'url': 'https://example.com/x'}, {'n': 2, 'title': '', 'url': 'https://example.com/y'}]}

    def setUp(self):
        self.f = Fake(at(2026, 12, 1, 12), found=lambda p: json.dumps(self.FOUND))
        f = self.f
        f.say(f.a, 'user', '发 0.9', at(2026, 11, 28, 10))
        f.rv.write('day', '2026-11-28')
        f.rv.write('week', '2026-W48')
        f.rv.write('month', '2026-11')
        f.asked.clear()
        f.answer = lambda p: json.dumps(self.PLAN, ensure_ascii=False)
        self.flows = [{'id': 'tools', 'name': '新动向', 'ask': '新工具', 'on': True}, {'id': 'fixes', 'name': '解法', 'ask': '现成解法', 'on': True},
                      {'id': 'off', 'name': '关掉的', 'ask': 'x', 'on': False}]

    def test_the_search_is_given_subjects_alone(self):
        f = self.f
        self.assertEqual(f.rv.due(), ('look', '2026-W48'))
        self.assertTrue(f.rv.step(flows=self.flows, own=['Zorvex', 'app', '松鸦', 'software']))
        self.assertIn('发布了 0.9', f.asked[0])  # (the model without tools reads the week)
        self.assertNotIn('关掉的', f.asked[0])
        s = f.searched[0]
        self.assertNotIn('发布了 0.9', s)  # (the one that searches does not)
        self.assertNotIn('orvex', s)
        self.assertNotIn('松鸦', s)
        self.assertIn('1｜管理多个 AI 编码会话的面板｜对照同类做法｜multi agent session dashboard 2026', s)
        self.assertIn('2｜TestFlight 自动上传｜省手工｜app release automation', s)
        look = json.loads(f.book.review('week', '2026-W48')['look'])
        self.assertEqual([(t['flow'], t['name'], t['queries'], [x['url'] for x in t['finds']]) for t in look['topics']],
                         [('tools', '新动向', ['multi agent session dashboard 2026'], ['https://example.com/a']), ('fixes', '解法', ['app release automation'], ['http://example.org/t'])])
        self.assertIsNone(f.rv.due())  # (looked for once)
        self.assertEqual(f.rv.view('week', '2026-W48')['look']['topics'][0]['topic'], '管理多个 AI 编码会话的面板')

    def test_no_search_no_look(self):
        f = self.f
        f.rv.search = None
        self.assertIsNone(f.rv.due())
        self.assertFalse(f.rv.outside('2026-W48', self.flows))
        self.assertIn('no web search', f.rv.errors[('look', '2026-W48')])
        self.assertEqual(f.asked, [])

    def test_asked_for_by_the_person_and_not_twice_the_same(self):
        f = self.f
        f.rv.step(flows=self.flows)
        f.now += 8 * 86400  # (the week after has ended too, with nothing said: none of its own)
        f.rv.want('week', '2026-W48', 'look')
        self.assertTrue(f.rv.view('week', '2026-W48')['looking'])
        while f.rv.step(on=False, flows=self.flows):
            pass
        self.assertEqual(len(f.searched), 2)
        self.assertEqual(f.rv.asked, [])

    def test_the_kinds_looked_for_are_the_persons_own_list_or_the_usual(self):
        self.assertEqual([x['id'] for x in R.flows_of({})], ['tools', 'fixes', 'ideas', 'learn'])
        self.assertEqual(R.flows_of({}, 'en')[3]['name'], 'Worth reading')
        mine = R.flows_of({'review': {'flows': [{'id': 'a', 'name': 'n', 'ask': '找论文', 'on': False}, {'name': 'no ask'}, 'x', {'ask': 'y' * 900}]}})
        self.assertEqual([(x['id'], x['on'], len(x['ask'])) for x in mine], [('a', False, 3), ('f3', True, 400)])
        self.assertEqual(R.flows_of({'review': {'flows': []}}), [])

    def test_a_name_of_the_persons_own(self):
        self.assertTrue(R.named('the Garden dashboard', ['garden']))
        self.assertFalse(R.named('gardening tools', ['garden']))  # (a word that only begins so)
        self.assertTrue(R.named('看看 garden 的做法', ['garden']))
        own = R.own_words(['Zorvex', 'sturnus-ios', '松鸦', '软件', 'software', 'nas', '2026', '.claude', 'Projects', 'Garden', None, 7])
        for x in ('zorvex', 'sturnus-ios', '松鸦'):
            self.assertIn(x, own)
        for x in ('软件', 'software', 'nas', '2026', '.claude'):  # (an ordinary word, too short to be a name, a number, a hidden folder)
            self.assertNotIn(x, own)
        if os.path.exists(R.WORDS):  # (where the system has a word list: its words are no names either)
            self.assertNotIn('garden', own)
            self.assertNotIn('projects', own)


class Program(unittest.TestCase):
    """How the program asks a model for a report, and for a search."""

    @classmethod
    def setUpClass(cls):
        with environ():
            cls.S = load('sturnus')

    def test_a_search_is_given_the_web_search_and_nothing_else(self):
        S, seen = self.S, []
        real = S.subprocess.run
        S.subprocess.run = lambda argv, **kw: seen.append((argv, kw)) or subprocess.CompletedProcess(argv, 0, '{}', '')
        try:
            with environ():  # (no sign-in of the person's is read)
                S.ask_model('p', {'work_lang': 'zh'}, 'report', timeout=7, search=True)
                S.ask_model('p', {'work_lang': 'zh'}, 'report')
        finally:
            S.subprocess.run = real
        argv, kw = seen[0]
        self.assertEqual(argv[:4], ['claude', '-p', '--model', 'sonnet'])
        self.assertEqual(argv[argv.index('--tools') + 1], 'WebSearch')
        self.assertEqual(argv[argv.index('--allowedTools') + 1:], ['WebSearch'])
        self.assertEqual(argv[argv.index('--setting-sources') + 1], '')
        self.assertIn('--strict-mcp-config', argv)
        self.assertIn('--no-session-persistence', argv)
        self.assertEqual(kw['timeout'], 7)
        self.assertEqual(kw['env']['AMAIL_SKIP'], '1')
        self.assertNotEqual(kw['cwd'], S.CACHE)  # (a folder of its own, this user's alone: Claude Code tells a model where it runs)
        self.assertEqual(os.stat(kw['cwd']).st_mode & 0o777, 0o700)
        self.assertEqual(seen[1][1]['cwd'], S.CACHE)
        self.assertIn('--tools=', seen[1][0])  # (a report: no tools at all)
        self.assertNotIn('WebSearch', seen[1][0])
        for src in ('codex', 'pi', 'api'):
            with self.assertRaises(RuntimeError):
                S.ask_model('p', {'models': {'report': {'source': src, 'url': 'http://127.0.0.1:9/v1'}}}, 'report', search=True)
            self.assertFalse(S.can_search({'models': {'report': {'source': src}}}))
        self.assertTrue(S.can_search({}))

    def test_the_names_a_search_must_not_carry_are_gathered_from_the_record(self):
        S = self.S
        book = S.K.Book(os.path.join(TMP, 'own.db'))
        home = os.path.expanduser('~')
        ws = book.space_add('Zorvex', [f'{home}/Projects/lab'])
        book.add('t', f'{home}/Projects/lab/quibblet/.claude/worktrees/fix', 'claude', ws)
        book.add('t', '/srv/elsewhere/brindlewort', 'codex')
        os.makedirs(f'{TMP}/many/fennelwick/.git')  # (a session that runs in the folder its projects are in)
        os.makedirs(f'{TMP}/many/not-a-project')
        book.add('t', f'{TMP}/many', 'claude')
        names = S.own_names(book, ['Plumrose', None])
        self.assertNotIn('not-a-project', names)
        for x in ('Zorvex', 'lab', 'quibblet', 'brindlewort', 'Plumrose', 'Projects', 'fennelwick'):
            self.assertIn(x, names)
        self.assertNotIn(os.path.basename(home), names)  # (below the home folder: not the way to it)
        own = R.own_words(names)
        for x in ('zorvex', 'quibblet', 'brindlewort', 'plumrose'):
            self.assertIn(x, own)

    def test_the_review_model_is_the_assistants_until_one_is_chosen(self):
        S = self.S
        self.assertEqual(S.model_for({}, 'report'), {'source': 'claude', 'model': 'sonnet'})
        mine = {'models': {'assist': {'source': 'api', 'url': 'http://x/v1', 'model': 'm'}}}
        self.assertEqual(S.model_for(mine, 'report'), {'source': 'api', 'url': 'http://x/v1', 'model': 'm', 'key_of': 'assist'})
        mine['models']['report'] = {'source': 'codex', 'model': ''}
        self.assertEqual(S.model_for(mine, 'report')['source'], 'codex')
        self.assertIn('review.py', S.FILES)

    def test_the_page_shows_what_a_model_wrote_as_text(self):
        with open(os.path.join(HERE, 'web', 'kept.js')) as f:
            kept = f.read()
        page = kept[kept.index('const RV = {'):kept.index('function kDrawReview() {')]
        js = ('''let LANG = 'zh', S = { review: { look: true } };
const tt = (zh, en) => (LANG === 'zh' ? zh : en), esc = s => String(s ?? '').replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
const I = { plus: '+', chev: '>' }, KI = { find: '?' }, store = { get: (k, d) => d, set: () => {} }, phone = () => false;
const kept = { k1: { id: 'k1', title: 'Now <b>named</b>' } }, kOf = id => kept[id], kTitle = k => k.title, kHref = k => `#/k/${k.id}`, kLive = () => null;
''' + page + '''
const bad = '<img src=x onerror=alert(1)>';
const body = { headline: bad, shape: bad, sessions: { k1: 'old', gone: 'Gone <i>one</i>' }, stats: { sessions: 2, asks: 1234, steps: 5, done: 1, days: 3, spaces: [['a', 99], ['', 60], ['tiny', 1]] },
  work: [{ thing: bad, project: bad, did: [bad], state: 'done', s: ['k1', 'gone', 'none'] }], open: [{ what: bad, next: bad, who: 'me', s: [] }], problems: [{ what: bad, cause: bad, fixed: false, s: [] }],
  lessons: [{ what: bad, s: [] }], ideas: [{ what: bad, by: 'user', s: [] }], projects: [{ name: bad, why: bad, s: [] }], dig: [] };
const doc = rvDoc({ span: 'week', key: '2026-W48', body });
const look = rvLook({ span: 'week', key: '2026-W48', body, can_look: true, look: { topics: [{ name: bad, topic: bad, why: bad, queries: [bad], finds: [
  { title: bad, url: 'https://example.com/a?b="c"', when: bad, what: bad, use: bad }, { title: 'js', url: 'javascript:alert(1)', when: '', what: '', use: '' }] }] } });
const names = [rvName('day', '2026-11-28'), rvName('week', '2026-W48'), rvName('week', '2026-W53'), rvName('week', '2026-W01', true), rvName('month', '2026-11'), rvName('year', '2026'), rvName('day', '2026-11-28', true)];
LANG = 'en';
names.push(rvName('day', '2026-11-28'), rvName('week', '2026-W48'), rvName('month', '2026-11'));
console.log(JSON.stringify({ raw: (doc + look).includes('<img'), n: (doc + look).split('&lt;img').length - 1, links: (doc + look).match(/href="[^"]*"/g), named: doc.includes('Now &lt;b&gt;named'),
  gone: doc.includes('<span class="rv-s" title="Gone &lt;i&gt;one&lt;/i&gt;">'), asks: doc.includes('<b>1,234</b>'), tiny: doc.includes('tiny'), none: rvLook({ span: 'day', body }), names,
  off: rvLook({ span: 'week', key: '2026-W48', body, can_look: false }).includes('Claude Code'), wait: rvLook({ span: 'week', key: '2026-W48', body, can_look: true, looking: true }).includes('spin') }));''')
        r = subprocess.run(['node', '-e', js], capture_output=True, text=True, timeout=30)
        self.assertEqual(r.returncode, 0, r.stderr[-800:])
        out = json.loads(r.stdout)
        self.assertFalse(out['raw'])
        self.assertGreater(out['n'], 15)
        self.assertEqual(out['links'], ['href="#/k/k1"', 'href="https://example.com/a?b=&quot;c&quot;"'])  # (no link that is no web address)
        self.assertTrue(out['named'] and out['gone'] and out['asks'] and out['off'] and out['wait'])
        self.assertFalse(out['tiny'])  # (a share under one in a hundred is not drawn)
        self.assertEqual(out['none'], '')
        self.assertEqual(out['names'], ['11月28日 周六', '11月23日 – 29日', '12月28日 – 1月3日', '12/29–1/4', '2026年11月', '2026年', '11/28',
                                        'Sat, Nov 28', 'Nov 23 – 29', 'Nov 2026'])


if __name__ == '__main__':
    unittest.main()
