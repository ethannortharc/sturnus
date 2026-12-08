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


if __name__ == '__main__':
    unittest.main()
