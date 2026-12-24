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


if __name__ == '__main__':
    unittest.main()
