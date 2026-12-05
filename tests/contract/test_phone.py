"""The phone's side, from a pairing code to what the phone app is shown: a code made on the page, taken by the phone
for a key of its own, and what that key reads. (What the phone answers into a session is tested where a session can
be had: the part's own tests.)"""
import unittest

from .harness import DeckCase


class APhoneIsPaired(DeckCase):
    def pair(self, name='Test iPhone'):
        """A phone paired as the app does it: (its key, the answer)."""
        code = self.deck.post('/api/access', {'do': 'pair'})['code']
        status, j, _ = self.deck.request('POST', '/api/app/pair', {'code': code, 'device': name}, cookie='')
        self.assertEqual((status, j.get('ok')), (200, True), j)
        return j['key'], j

    def as_phone(self, key, method, path, body=None, **kw):
        return self.deck.request(method, path, body, cookie='', headers={'Authorization': f'Bearer {key}', **kw.pop('headers', {})}, **kw)

    def test_a_code_buys_a_phone_a_key_and_the_key_reads_the_machine(self):
        key, j = self.pair()
        self.assertEqual([k for k in j], ['ok', 'key', 'machine'])
        self.assertRegex(key, r'^[A-Za-z0-9_-]{40,}$')
        status, v, _ = self.as_phone(key, 'GET', '/api/app/state')
        self.assertEqual(status, 200, v)
        self.assertEqual(v['machine'], j['machine'])
        self.assertEqual([k for k in v], ['machine', 'sessions', 'inbox', 'groups', 'dirs', 'workspaces', 'tasks', 'boards', 'mail', 'locks', 'kept',
                                          'spaces', 'plans', 'recover', 'accounts', 'kinds', 'terminal', 'rev'])
        self.assertEqual(v['machine'].get('version'), self.deck.get('/api/state')['version'], v['machine'])
        self.assertEqual((v['sessions'], v['inbox']), ([], []))
        self.assertRegex(v['rev'], r'^[0-9a-f]{8,40}$')
        # (the same again while nothing has changed: the phone is kept waiting as long as it says, and no longer)
        status, again, _ = self.as_phone(key, 'GET', f'/api/app/state?after={v["rev"]}&wait=1')
        self.assertEqual((status, again['rev']), (200, v['rev']))
        # (the page lists the phone, by the name it gave)
        phones = self.deck.post('/api/access', {})['devices']
        self.assertIn('Test iPhone', [d['name'] for d in phones])

    def test_a_wrong_code_buys_nothing_and_a_code_works_once(self):
        status, j, _ = self.deck.request('POST', '/api/app/pair', {'code': 'AAAA2222', 'device': 'x'}, cookie='')
        self.assertEqual((status, j.get('ok'), 'key' in j), (401, False, False))
        code = self.deck.post('/api/access', {'do': 'pair'})['code']
        first = self.deck.request('POST', '/api/app/pair', {'code': code.lower()[:4] + '-' + code[4:], 'device': 'a'}, cookie='')
        self.assertEqual(first[0], 200, first[1])  # (as a person types it: any case, with the dash the page shows)
        second = self.deck.request('POST', '/api/app/pair', {'code': code, 'device': 'b'}, cookie='')
        self.assertEqual(second[0], 401)

    def test_a_key_reads_the_phone_s_pages_and_nothing_of_the_browser_s(self):
        key, _ = self.pair('Second phone')
        for path in ('/api/phone/summary', '/api/phone/inbox'):
            status, v, _ = self.as_phone(key, 'GET', path, headers={'X-Lang': 'en'})
            self.assertEqual(status, 200, (path, v))
        status, v, _ = self.as_phone(key, 'GET', '/api/phone/inbox')
        self.assertEqual(v.get('items'), [])
        status, v, _ = self.as_phone(key, 'GET', '/api/app/session?id=no-such-session')
        self.assertEqual((status, v.get('ok')), (404, False))
        # (a phone's key manages no access)
        status, v, _ = self.as_phone(key, 'POST', '/api/access', {'do': 'pair'})
        self.assertEqual((status, v), (403, {'ok': False, 'msg': 'forbidden'}))
        # (an item that is not there: nothing is typed anywhere)
        status, v, _ = self.as_phone(key, 'POST', '/api/phone/actions/no-such-item', {'choice': 'allow'})
        self.assertEqual((status, v.get('ok')), (409, False))
        # (with no key at all: not let in)
        self.assertEqual(self.deck.request('GET', '/api/app/state', cookie='')[0], 401)
        self.assertEqual(self.deck.request('GET', '/api/app/state', cookie='', headers={'Authorization': 'Bearer not-a-key'})[0], 401)

    def test_a_phone_taken_out_on_the_page_is_let_in_no_more(self):
        key, _ = self.pair('Phone to go')
        mine = [d for d in self.deck.post('/api/access', {})['devices'] if d['name'] == 'Phone to go']
        self.assertEqual(len(mine), 1)
        left = self.deck.post('/api/access', {'do': 'drop', 'key': mine[0]['key']})['devices']
        self.assertNotIn('Phone to go', [d['name'] for d in left])
        self.assertEqual(self.as_phone(key, 'GET', '/api/app/state')[0], 401)


if __name__ == '__main__':
    unittest.main()
