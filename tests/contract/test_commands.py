"""The command line beside the deck: what a person types at a terminal, in a home of the test's own. What it prints
and what it exits with; the service manager and the browser are stand-ins that write down what they were asked."""
import ast
import os
import re
import sys
import unittest

from .harness import IMPL, REFERENCE, Deck, Home


def doc():
    """The Python program's own description: what `help` prints (the Rust's without Cursor, which it supports no more
    after 0.54.0: named once, in the first line)."""
    with open(os.path.join(REFERENCE, 'sturnus'), encoding='utf-8') as f:
        said = ast.get_docstring(ast.parse(f.read()), clean=False)
    return said if IMPL == 'python' else said.replace('Claude Code, Codex and Cursor sessions', 'Claude Code and Codex sessions', 1)


class AtATerminal(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.home = Home()

    @classmethod
    def tearDownClass(cls):
        real = [l for l in cls.home.asked() if l.split()[0] in ('codex', 'cursor-agent', 'pi', 'tailscale', 'claude', 'zellij')]
        cls.home.remove()
        if real:
            raise AssertionError(f'a command asked for a real program: {real[:5]}')

    def say(self, *argv):
        r = self.home.sturnus(*argv)
        return r.returncode, r.stdout, r.stderr

    def test_help_for_the_word_no_word_and_any_other_word(self):
        for argv in (['help'], [], ['nonsense'], ['--help']):
            self.assertEqual(self.say(*argv), (0, doc() + '\n', ''), argv)

    def test_no_sessions_to_list_and_none_to_open(self):
        nothing = '还没有会话。在页面上开一个，或者在终端里直接运行 claude / codex。\n'
        self.assertEqual(self.say('ls'), (0, nothing, ''))
        self.assertEqual(self.say('ls', '--all'), (0, nothing, ''))
        self.assertEqual(self.say('open', '1'), (1, '', '列表里没有第 1 条：先 sturnus ls\n'))
        self.assertEqual(self.say('open', 'no such title'), (1, '', '没有叫这个的会话：no such title\n'))

    def test_status_says_the_program_the_service_and_the_address(self):
        code, out, err = self.say('status')
        lines = out.splitlines()
        self.assertEqual((code, err), (0, ''))
        self.assertRegex(lines[0], r'^sturnus \d+\.\d+\.\d+ \(/.+\)$')
        mac = sys.platform == 'darwin'
        self.assertEqual(lines[1], 'service: inactive (log: ' + f'{self.home.dir}/home/Library/Logs/sturnus.log)' if mac else 'service: ')
        self.assertEqual(lines[2], f'http://127.0.0.1:{self.home.port}')
        self.assertNotIn('tailnet:', out)  # (the settings say no tailnet, and there is no Tailscale here)
        # (how the service stands was asked of the stand-in, by the job's own name)
        asked = f'launchctl print gui/{os.getuid()}/com.giomni.sturnus' if mac else 'systemctl --user is-active sturnus.service'
        self.assertIn(asked, self.home.asked())

    def test_the_deck_s_address_is_printed_and_given_to_the_browser(self):
        url = f'http://127.0.0.1:{self.home.port}'
        self.assertEqual(self.say('open'), (0, url + '\n', ''))
        self.assertIn(('open ' if sys.platform == 'darwin' else 'xdg-open ') + url, self.home.asked())

    def test_add_ons_and_reports_with_nothing_there(self):
        self.assertEqual(self.say('addon'), (0, f'no add-ons (they live in {self.home.dir}/conf/addons; add one with: sturnus addon add DIR)\n', ''))
        code, out, _ = self.say('addon', 'on', 'nope')
        self.assertEqual((code, out), (1, '没有这个插件\n'))
        self.assertEqual(self.say('review'), (0, '这段时间没有记录。\n', ''))
        self.assertEqual(self.say('review', 'day'), (0, '这段时间没有记录。\n', ''))

    def test_the_version_and_the_token(self):
        code, out, err = self.say('version')
        self.assertEqual((code, err), (0, ''))
        self.assertRegex(out, r'^\d+\.\d+\.\d+\n$')
        code, token, _ = self.say('token')
        self.assertEqual(code, 0)
        self.assertRegex(token, r'^[A-Za-z0-9_-]{32}\n$')
        self.assertEqual(self.say('token')[1], token)  # (the same until it is rotated)
        code, out, _ = self.say('token', '--rotate')
        said, new = out.split('\n', 1)
        self.assertEqual((code, said), (0, 'new token; every browser and paired phone signed out'))
        self.assertRegex(new, r'^[A-Za-z0-9_-]{32}\n$')
        self.assertNotEqual(new, token)


class ACodeFromTheTerminal(unittest.TestCase):
    def test_a_code_made_at_the_terminal_pairs_a_phone_with_the_running_deck(self):
        """`sturnus pair`, for a machine reached only by ssh: the deck is running, the code is made beside it."""
        h = Home()
        deck = Deck(h)
        try:
            r = h.sturnus('pair')
            self.assertEqual((r.returncode, r.stderr), (0, ''))
            m = re.fullmatch(r'In the Sturnus app: \+ → type it in\n'
                             r'address: \(this machine is not on Tailscale: a phone cannot reach it\)\n'
                             r'code:    ([A-Z0-9]{4})-([A-Z0-9]{4})   \(good for 10 minutes, once\)\n', r.stdout)
            self.assertTrue(m, r.stdout)
            status, j, _ = deck.request('POST', '/api/app/pair', {'code': m.group(1) + m.group(2), 'device': 'From ssh'}, cookie='')
            self.assertEqual((status, j.get('ok')), (200, True), j)
            status, v, _ = deck.request('GET', '/api/app/state', cookie='', headers={'Authorization': f'Bearer {j["key"]}'})
            self.assertEqual(status, 200)
            self.assertIn('From ssh', [d['name'] for d in deck.post('/api/access', {})['devices']])
        finally:
            deck.stop()
            ok, tail = deck.clean()
            h.remove()
        self.assertTrue(ok, tail)


if __name__ == '__main__':
    unittest.main()
