"""The rules of crates/store/tests/real.py (the person's real record read through both programs), on made-up
records: which calls are made from what a record holds, where two answers part, what a record file is seen to hold.
Nothing real is read here.

    python3 -m unittest crates/store/tests/test_real.py
"""
import importlib.machinery
import importlib.util
import os
import shutil
import sqlite3
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
loader = importlib.machinery.SourceFileLoader('store_real', os.path.join(HERE, 'real.py'))
real = importlib.util.module_from_spec(importlib.util.spec_from_loader('store_real', loader))
loader.exec_module(real)


class TheCalls(unittest.TestCase):
    def test_every_session_folder_report_and_file_the_record_names_is_asked_about(self):
        first = {'all': [{'id': 's-1', 'title': 'Fix the gate', 'folder': '/r/one', 'wt': ''}, {'id': 's-2', 'title': '', 'folder': '/r/two', 'wt': '/r/two/.wt/a'}],
                 'spaces': [{'paths': [{'path': '/r/one'}, {'path': '/r/three'}]}], 'plans': [], 'reviews': [{'span': 'day', 'key': '2026-11-16'}],
                 'readings': {'/t/c1.jsonl': {}}, 'said_quarters': [900, 86400 * 400]}
        calls = real.calls_of(first, ['lang', 'v'])
        of = lambda f: [c['a'] for c in calls if c['f'] == f]
        self.assertEqual([a['k'] for a in of('get')], ['s-1', 's-2', 's-none', ''])
        self.assertEqual([(a['limit'], a['talk']) for a in of('said') if a['k'] == 's-1'], [(real.EVERYTHING, False), (3, True), (200, False)])
        self.assertEqual([a['seg'] for a in of('said_in') if a['k'] == 's-2'], [0, 1, 2, 3])
        self.assertEqual([a['q'] for a in of('find')][-2:], ['Fix', 'Fix'])  # (the title's first three characters, and its first word)
        self.assertEqual([a['path'] for a in of('reading')], ['/t/c1.jsonl', '/nowhere/none.jsonl'])
        self.assertEqual(of('review'), [{'span': 'day', 'key': '2026-11-16'}, {'span': 'year', 'key': '1999'}])
        self.assertEqual([a['key'] for a in of('meta')], ['lang', 'v', 'none'])
        self.assertEqual([a['folder'] for a in of('nearest')][:4], ['/r/one', '/r/two', '/r/two/.wt/a', '/r/three'])
        end = 86400 * 400 + 900
        self.assertEqual([(a['since'], a['until']) for a in of('said_between')], [(0, 10 ** 10)] + [(end - d * 86400, end) for d in (1, 7, 30, 365)])

    def test_the_pictures_asked_for_are_the_ones_the_items_came_with(self):
        calls = [{'f': 'said', 'a': {'k': 's-1', 'limit': real.EVERYTHING, 'talk': False}}, {'f': 'said', 'a': {'k': 's-1', 'limit': 3, 'talk': True}}]
        answers = [[{'who': 'user', 'seg': 1}, {'who': 'user', 'seg': 2, 'n': 7, 'pics': [{}, {}]}], None]
        self.assertEqual([c['a'] for c in real.pic_calls(calls, answers)],
                         [{'k': 's-1', 'seg': 2, 'n': 7, 'i': i} for i in (0, 1, 2, -1)])

    def test_where_two_answers_part(self):
        self.assertEqual(real.parted('abc', 'abd'), (2, 'abc', 'abd'))
        self.assertEqual(real.parted('abc', 'abcd')[0], 3)
        self.assertEqual(real.cut('x' * 100), 'x' * 80 + '…')


class ARecordFile(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.mkdtemp(prefix='sturnus-real-record-test-')
        self.addCleanup(shutil.rmtree, self.dir, True)

    def test_what_a_file_holds_is_told_row_for_row_and_a_change_is_seen(self):
        a, b = f'{self.dir}/a.db', f'{self.dir}/b.db'
        c = sqlite3.connect(a)
        c.executescript("CREATE TABLE kept (id TEXT, at REAL); INSERT INTO kept VALUES ('s-1', 1.5), ('s-2', 2); CREATE INDEX kept_at ON kept (at); PRAGMA user_version = 3;")
        c.close()
        shutil.copyfile(a, b)
        self.assertTrue(real.whole(a))
        self.assertEqual(real.held(a), real.held(b))
        self.assertEqual((real.held(a)[0]['kept'][0], real.held(a)[2]), (2, 3))
        c = sqlite3.connect(b)
        c.execute("UPDATE kept SET at = 2.5 WHERE id = 's-2'")
        c.commit()
        c.close()
        self.assertNotEqual(real.held(a)[0], real.held(b)[0])
        self.assertEqual(real.held(a)[1], real.held(b)[1])
        with open(a, 'rb') as f:
            head = f.read()[:5000]
        with open(f'{self.dir}/torn.db', 'wb') as f:  # (a file cut off in the middle is not whole)
            f.write(head)
        self.assertFalse(real.whole(f'{self.dir}/torn.db'))

    def test_the_copy_is_made_where_nothing_but_the_run_s_folder_can_be_written(self):
        p = real.copy_profile('/tmp/run')
        self.assertIn('(deny file-write*)\n(allow file-write* (subpath "/tmp/run"))', p)
        self.assertIn('(deny network*)', p)


if __name__ == '__main__':
    unittest.main()
