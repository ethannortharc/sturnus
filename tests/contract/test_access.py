"""Who may come in, as the page's settings show and change it: the browsers signed in, one of them taken out, this
one signed out, a pairing code for a phone. (The phone's own side, which takes the code, has a file of its own.)"""
import re
import unittest

from .harness import DeckCase


class WhoMayComeIn(DeckCase):
    def sign_in(self):
        """One more browser signed in: its cookie."""
        token = self.home.sturnus('token').stdout.split()[-1]
        status, j, headers = self.deck.request('POST', '/api/login', {'token': token}, cookie='')
        self.assertEqual((status, j), (200, {'ok': True}))
        return re.search(r'deck=([^;]+)', headers.get('Set-Cookie') or '').group(0)

    def test_the_browsers_signed_in_are_listed_with_this_one_marked(self):
        j = self.deck.post('/api/access', {})
        self.assertEqual([k for k in j], ['ok', 'sessions', 'devices', 'local', 'tailnet'])
        self.assertEqual((j['ok'], j['devices'], j['local'], j['tailnet']), (True, [], f'http://127.0.0.1:{self.home.port}', ''))
        mine = [s for s in j['sessions'] if s['me']]
        self.assertEqual(len(mine), 1, j['sessions'])
        self.assertEqual([k for k in mine[0]], ['key', 'who', 'at', 'me'])
        self.assertEqual(mine[0]['who'], '本机')
        self.assertIsInstance(mine[0]['at'], float)
        self.assertRegex(mine[0]['key'], r'^[0-9a-f]{16,64}$')
        # (the latest first)
        self.assertEqual([s['at'] for s in j['sessions']], sorted((s['at'] for s in j['sessions']), reverse=True))

    def test_it_is_not_given_without_a_sign_in(self):
        status, j, _ = self.deck.request('POST', '/api/access', {}, cookie='')
        self.assertEqual((status, j.get('ok'), j.get('login')), (401, False, True))
        status, j, _ = self.deck.request('POST', '/api/access', {}, cookie='deck=not-a-sign-in')
        self.assertEqual((status, 'sessions' in j), (401, False))

    def test_another_browser_is_taken_out_and_this_one_stays(self):
        other = self.sign_in()
        self.assertEqual(self.deck.request('GET', '/api/state', cookie=other)[0], 200)
        rows = self.deck.post('/api/access', {})['sessions']
        theirs = [s['key'] for s in self.deck.post('/api/access', {}, cookie=other)['sessions'] if s['me']]
        self.assertEqual(len(theirs), 1)
        self.assertNotIn(theirs[0], [s['key'] for s in rows if s['me']])
        status, j, headers = self.deck.request('POST', '/api/access', {'do': 'drop', 'key': theirs[0]})
        self.assertEqual((status, j['ok']), (200, True))
        self.assertIsNone(headers.get('Set-Cookie'))  # (this browser keeps its own)
        self.assertEqual([s['key'] for s in j['sessions']], [s['key'] for s in rows if s['key'] != theirs[0]])
        self.assertEqual(self.deck.request('GET', '/api/state', cookie=other)[0], 401)
        self.assertEqual(self.deck.request('GET', '/api/state')[0], 200)
        # (a key that is nobody's changes nothing)
        again = self.deck.post('/api/access', {'do': 'drop', 'key': 'f' * 32})
        self.assertEqual([s['key'] for s in again['sessions']], [s['key'] for s in j['sessions']])
        self.assertEqual([s['key'] for s in self.deck.post('/api/access', {'do': 'drop'})['sessions']], [s['key'] for s in j['sessions']])

    def test_signing_this_browser_out_takes_its_cookie_back(self):
        mine = self.sign_in()
        # (since 0.72.0 the page says which sign-in it is of, by the first twelve of its key; the Python looks at none of it)
        key = next(s['key'] for s in self.deck.post('/api/access', {}, cookie=mine)['sessions'] if s['me'])
        status, j, headers = self.deck.request('POST', '/api/access', {'do': 'drop', 'key': 'me', 'as': key[:12]}, cookie=mine)
        self.assertEqual((status, j), (200, {'ok': True}))
        self.assertEqual(headers.get('Set-Cookie'), 'deck=; HttpOnly; SameSite=Strict; Path=/; Max-Age=0')
        self.assertEqual(self.deck.request('GET', '/api/state', cookie=mine)[0], 401)
        self.assertEqual(self.deck.request('GET', '/api/state')[0], 200)  # (the test's own sign-in was not touched)

    def test_a_pairing_code_is_given_and_a_machine_on_no_tailnet_says_so(self):
        j = self.deck.post('/api/access', {'do': 'pair'}, headers={'X-Lang': 'en'})
        self.assertEqual([k for k in j], ['ok', 'code', 'url', 'link', 'life', 'msg'])
        self.assertRegex(j['code'], r'^[ABCDEFGHJKMNPQRSTUVWXYZ23456789]{8}$')
        self.assertEqual((j['ok'], j['url'], j['link'], j['life']), (True, '', '', 600))
        self.assertEqual(j['msg'], 'This machine is not on Tailscale, so a phone cannot reach it')
        zh = self.deck.post('/api/access', {'do': 'pair'}, headers={'X-Lang': 'zh'})
        self.assertEqual(zh['msg'], '这台机器没连 Tailscale，手机够不着它')
        self.assertNotEqual(zh['code'], j['code'])  # (a new code each time; the earlier one stops working)
        # (the answer's bytes: `life` a whole number, as the page counts it down)
        raw = self.deck.request('POST', '/api/access', {'do': 'pair'}, raw=True)[1].decode()
        self.assertIn('"life": 600,', raw)


if __name__ == '__main__':
    unittest.main()
