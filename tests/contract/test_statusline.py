"""Claude Code's status line, run through amail's: `amail statusline CMD` runs the person's own command on the same
input and shows what it shows. Asked of amail as an install has it (for the compiled program: `sturnus` started by
the name `amail`), which is the program every redraw of every session starts."""
import json
import unittest

from .harness import Home


class TheStatusLine(unittest.TestCase):
    def test_the_person_s_own_line_is_run_and_what_it_shows_is_shown(self):
        h = Home()
        self.addCleanup(h.remove)
        pay = json.dumps({'version': '2.1.330', 'model': {'display_name': 'a model'}})
        r = h.amail('statusline', 'echo mine; cat >/dev/null', stdin=pay)
        self.assertEqual((r.returncode, r.stdout, r.stderr), (0, 'mine\n', ''))
        # (its input is the person's command's input, and its exit code theirs)
        r = h.amail('statusline', 'cat; exit 3', stdin=pay)
        self.assertEqual((r.returncode, r.stdout, r.stderr), (3, pay, ''))
        # (amail's alone: nothing of the person's to run, and nothing said of who is asking)
        r = h.amail('statusline', stdin=pay)
        self.assertEqual((r.returncode, r.stderr), (0, ''))


if __name__ == '__main__':
    unittest.main()
