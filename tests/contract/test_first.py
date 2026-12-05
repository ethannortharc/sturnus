"""The first contract: the deck comes up, lets in only one signed in, and answers what the page asks at its start.
(Every other family of calls has a file of its own.)"""
import unittest

from .harness import DeckCase, IMPL


class ComesUp(DeckCase):
    def test_the_state_is_refused_without_a_sign_in_and_given_with_one(self):
        status, j, _ = self.deck.request('GET', '/api/state', cookie='')
        self.assertEqual((status, 'sessions' in j), (401, False))
        s = self.deck.get('/api/state')
        self.assertIsInstance(s.get('sessions'), list)
        self.assertIsInstance(s.get('kept'), list)
        self.assertRegex(s.get('version') or '', r'^\d+\.\d+\.\d+$')

    def test_the_page_s_files_are_served(self):
        for path, mark in (('/', '<title>'), ('/app.js', 'const '), ('/desk.js', 'function dkBuildDesk'), ('/style.css', '{')):
            status, data, _ = self.deck.request('GET', path, raw=True)
            self.assertEqual(status, 200, path)
            self.assertIn(mark, data.decode(), path)
        self.assertEqual(self.deck.request('GET', '/../sturnus', raw=True)[0], 404)

    def test_the_command_line_says_its_version(self):
        r = self.home.sturnus('version')
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertEqual(r.stdout.strip(), self.deck.get('/api/state')['version'])

    def test_a_hook_puts_a_session_on_the_board(self):
        self.home.hook('claude', 'SessionStart', session_id='contract-conv-1')
        self.home.hook('claude', 'UserPromptSubmit', session_id='contract-conv-1', prompt='go')
        mine = [e for e in self.home.board().values() if e.get('session') == 'contract-conv-1']
        self.assertEqual([(e['kind'], e['state']) for e in mine], [('claude', 'working')])
        self.home.hook('claude', 'Stop', session_id='contract-conv-1', last_assistant_message='done')
        mine = [e for e in self.home.board().values() if e.get('session') == 'contract-conv-1']
        self.assertEqual((mine[0]['state'], mine[0].get('said')), ('idle', 'done'))


if __name__ == '__main__':
    unittest.main()
