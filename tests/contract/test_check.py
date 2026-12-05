"""`sturnus check`: the deck made and looked at, not run. What a new version is asked before an install makes it the
current one: 0 and one line when it can read this machine."""
import socket
import unittest

from .harness import Home


class TheCheck(unittest.TestCase):
    def test_a_home_with_nothing_in_it_is_read_and_nothing_is_listened_on(self):
        h = Home()
        try:
            r = h.sturnus('check')
            # (the one session: what the check itself says was just started from the page, a card until it shows up)
            self.assertEqual((r.returncode, r.stdout), (0, 'ok: 1 sessions, 0 groups, 0 messages\n'), r.stderr[-800:])
            # (made, not run: the deck's port is free after it, and was never taken)
            with socket.socket() as s:
                s.bind(('127.0.0.1', h.port))
            self.assertEqual([l for l in h.asked() if l.split()[0] in ('codex', 'cursor-agent', 'pi', 'tailscale')], [])
        finally:
            h.remove()

    def test_the_settings_are_left_as_they_were(self):
        h = Home()
        try:
            before = open(f'{h.dir}/conf/config.json').read()
            self.assertEqual(h.sturnus('check').returncode, 0)
            self.assertEqual(open(f'{h.dir}/conf/config.json').read(), before)  # (a check names no panes, for its own run only)
        finally:
            h.remove()


if __name__ == '__main__':
    unittest.main()
