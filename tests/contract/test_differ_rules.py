"""The state differ's own rules that are logic: checked on made-up rows (no deck is started)."""
import unittest

from tests.contract import state_differ as sd


class OwnOrder(unittest.TestCase):
    def test_the_sessions_that_last_are_held_to_their_own_times(self):
        row = lambda at, **more: {'id': f'k{at}', 'at': at, **more}
        # (newest first; the pinned and the running ones before the rest, each newest first; none at all)
        self.assertTrue(sd.own_order([row(30.5), row(30.4), row(7)]))
        self.assertTrue(sd.own_order([row(5, pinned=1), row(2, live={'pid': 1}), row(30), row(7)]))
        self.assertTrue(sd.own_order([]))
        # (an older one before a newer one; one of the rest before a pinned one; a row that is no row)
        self.assertFalse(sd.own_order([row(30.4), row(30.5), row(7)]))
        self.assertFalse(sd.own_order([row(30), row(5, pinned=1)]))
        self.assertFalse(sd.own_order([row(30), 'what']))


class ProcessNumbers(unittest.TestCase):
    def test_a_process_number_is_put_in_words_and_the_same_digits_in_a_hash_are_not(self):
        n = sd.Norm.__new__(sd.Norm)
        n.root, n.bins, n.port, n.map, n.pids = '/made/up/home', '/made/up/bin', '1', {}, {232: 'C9', 41232: 'child'}
        for said, want in (('claude (232)', 'claude (PID:C9)'), ('pid232, 41232', 'pidPID:C9, PID:child'),
                           ('codex-window:41232', 'codex-window:PID:child'), ('进程232在', '进程PID:C9在'),
                           ('83d232e', '83d232e'), ('at 0a1b2c232d.', 'at 0a1b2c232d.'), ('1.232', '1.232'), ('9232', '9232')):
            self.assertEqual(n.text(said), want)
        # (an id made at random stays one, whatever its digits)
        self.assertEqual(n.value('0a1b232c3d', 0), 'ID')


class GoesBy(unittest.TestCase):
    def test_the_rules_a_session_goes_by_are_said_by_what_the_state_has(self):
        state = {
            'kept': [{'id': 'k1', 'space': 'w1', 'folder': '/a/x', 'matter': {'id': 'm1'}},
                     {'id': 'k2', 'space': '', 'matter': None}],
            'sessions': [{'name': 'one', 'kept': 'k1', 'session': 'c1'}, {'name': 'two', 'kept': 'k2'}, {'name': 'three'},
                         {'name': 'four', 'kept': 'gone'}, {'name': 'hidden', 'kept': 'k1'}],
            'spaces': [{'id': 'w1', 'places': [{'path': '/a'}, {'path': '/b'}]}, {'id': 'w2', 'places': [], 'archived': 1}],
        }
        deck = {'sessions': {n: {} for n in ('one', 'two', 'three', 'four', 'ended', 'old')}}
        # (of one the state lists the other deck is not asked: what it says otherwise there shows)
        other = {'sessions': {'one': {'space': 'w9'}, 'three': {'space': 'w9'}, 'ended': {'space': 'w1', 'folder': '/r/b', 'matter': '', 'session': 'c9', 'at': 1}}}
        sd.goes_by(state, deck, other, ('/r/', '/'))
        self.assertEqual(deck, {
            'sessions': {'one': {'space': 'w1', 'folder': '/a/x', 'matter': 'm1', 'session': 'c1'},
                         'two': {'space': '', 'folder': '', 'matter': '', 'session': None},
                         'three': {}, 'four': {}, 'ended': {'space': 'w1', 'folder': '/b', 'matter': '', 'session': 'c9'}, 'old': {}},
            'spaces': {'w1': ['/a', '/b']}})
        sd.goes_by(state, None, None)


class WasCalled(unittest.TestCase):
    def test_a_project_is_given_the_other_key_of_its_folder(self):
        state = {'projects': {'p-1': {'key': 'p-1', 'path': '/made/up/a'}, 'd-2': {'key': 'd-2', 'path': '/made/up/b'}, 'd-3': {'key': 'd-3'}}}
        sd.was_called(state)
        self.assertEqual([p.get('was') for p in state['projects'].values()],
                         [[sd.key_of('d', '/made/up/a')], [sd.key_of('p', '/made/up/b/.git')], None])
        sd.was_called({})


if __name__ == '__main__':
    unittest.main()
