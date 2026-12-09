"""The matters, over HTTP, as the page and a paired phone ask for them: the desk, a matter opened, the words said,
what is remembered, a matter's product and its pages, a page of this machine passed on, a page a session asks to
have shown. (The Python's own `OverHttp.test_the_matters_are_read_by_their_addresses_and_only_by_one_signed_in`,
held to both programs. No model is reached: every role's model is an address nothing listens on.)"""
import http.server
import json
import os
import re
import socket
import threading
import time
import unittest
import urllib.error
import urllib.parse
import urllib.request

from .harness import DeckCase


class TheMattersOverHttp(DeckCase):
    @classmethod
    def seed(cls, home):
        pass  # (no project, no session: the only matter is the one the person names)

    def call(self, path, body=None, key=None, site=None):
        """One request with no sign-in but a phone's key, when one is given: (status, the JSON answer)."""
        h = {**({'Authorization': f'Bearer {key}'} if key else {}), **({'Sec-Fetch-Site': site} if site else {})}
        status, j, _ = self.deck.request('POST' if body is not None else 'GET', path, body, cookie='', headers=h)
        return status, j

    def key(self):
        """A phone paired by a code from the terminal: its key."""
        out = self.home.sturnus('pair').stdout
        code = next(l.split()[1] for l in out.splitlines() if l.startswith('code:'))
        status, j = self.call('/api/app/pair', {'code': code, 'device': 'x'})
        self.assertEqual((status, j.get('ok')), (200, True), j)
        return j['key']

    def test_the_matters_are_read_by_their_addresses_and_only_by_one_signed_in(self):
        key, port, me = self.key(), self.home.port, f'http://127.0.0.1:{self.home.port}'
        st, d = self.call('/api/desk', key=key)
        self.assertEqual(st, 200, d)
        self.assertEqual(set(d), {'now', 'spoke', 'cards', 'today', 'decided', 'decided_n', 'asks', 'fresh', 'fresh_n', 'spaces', 'ideas', 'teams', 'shows', 'repos'})
        self.assertEqual((d['teams'], d['shows']), ([], []))  # (the teams under way, the pages sessions put in front of the person: none)
        self.assertEqual([self.call(u)[0] for u in ('/api/desk', '/api/matter?id=m-none', '/api/model', '/api/words', '/api/matter/turn?kept=x&seg=1&n=1')], [401] * 5)
        self.assertEqual([self.call(u, key=key)[0] for u in ('/api/matter?id=m-none', '/api/matter/turn?kept=x&seg=1&n=1', '/api/matter/turn?kept=x&seg=a&n=1',
                                                             '/api/matter/part?id=m-none&p=t:x', '/api/matter/commit?id=m-none&h=abc1234', '/api/matter/nothing')], [404] * 6)
        st, mo = self.call('/api/model', key=key)
        self.assertEqual((st, len(mo['concepts']), len(mo['ties'])), (200, 15, 9))
        st, j = self.call('/api/matter', {'do': 'idea', 'text': 'a first page of everything said'}, key=key)  # (thrown in: kept, and on the desk at once)
        self.assertEqual((st, j['ok'], j['matter']), (200, True, ''))
        d = self.call('/api/desk', key=key)[1]
        self.assertEqual((d['today'][0]['idea'], d['today'][0]['st'], d['ideas']), (j['idea'], 'idea', 1))
        st, m = self.call('/api/matter', {'do': 'add', 'title': 'Moving house'}, key=key)  # (a matter the person names themselves)
        self.assertTrue(m['ok'] and m['matter'].startswith('m-'), m)
        mid = m['matter']
        st, v = self.call(f'/api/matter?id={mid}', key=key)
        self.assertEqual((st, v['title'], v['kind'], v['parts'], v['sessions']), (200, 'Moving house', 'hand', [], []))
        self.assertTrue(self.call('/api/matter', {'do': 'idea_set', 'idea': j['idea'], 'matter': mid}, key=key)[1]['ok'])
        self.assertEqual([i['id'] for i in self.call(f'/api/matter?id={mid}', key=key)[1]['ideas']], [j['idea']])
        st, w = self.call('/api/words?since=0', key=key)
        self.assertEqual((st, set(w), [x['title'] for x in w['matters']]), (200, {'words', 'ideas', 'asks', 'work', 'unsaid', 'shown', 'matters'}, ['Moving house']))
        st, j = self.call('/api/matter', {'do': 'say', 'id': mid, 'text': 'pack the books'}, key=key)  # (no session works on it and it has no folder: nothing to send to)
        self.assertEqual((st, j['ok']), (200, False))
        st, j = self.call('/api/matter', {'do': 'tell', 'text': 'said with no model to read it'}, key=key)  # (this deck's model cannot be reached: kept, and said so)
        self.assertEqual((j['ok'], j['kind'], '先收着' in j['msg'] or 'kept' in j['msg']), (True, 'idea', True), j)
        st, j = self.call('/api/matter', {'do': 'ask', 'text': 'what happened'}, key=key)
        self.assertEqual((self.call(f'/api/ask?id={j["ask"]}', key=key)[0], self.call(f'/api/ask?id={j["ask"]}')[0], self.call('/api/ask?id=a-none', key=key)[0]), (200, 401, 404))
        st, sy = self.call(f'/api/sync?id={mid}', key=key)  # (a sync on it: nothing happened, nothing to check)
        self.assertEqual((st, sy['title'], sy['said_n'], sy['checks'], self.call(f'/api/sync?id={mid}')[0], self.call('/api/sync?id=m-none', key=key)[0]), (200, 'Moving house', 0, [], 401, 404))
        self.assertEqual((sy['check'], sy['result'], sy['tags_n'], sy['commits_n']), ('', None, 0, 0))
        with urllib.request.urlopen(f'{me}/login.html', timeout=20) as r:  # (the deck is never shown inside a frame, its own included)
            self.assertEqual((r.headers['X-Frame-Options'], r.headers['Content-Security-Policy']), ('DENY', "frame-ancestors 'none'"))
        # (whether an address can be shown inside: asked only by one signed in)
        self.assertEqual((self.call('/api/web?url=javascript:alert(1)', key=key), self.call('/api/web?url=http://127.0.0.1:1/')[0]), ((200, {'ok': False, 'why': 'address'}), 401))
        # (a page of this machine, for a browser that cannot reach it by its own address: asked for by an address the deck does not listen under, nothing is begun)
        down = self.call('/api/web?url=http://127.0.0.1:1/', key=key)[1]
        self.assertEqual(((down['ok'], down['why'], down['relay']),
                          [self.call('/api/matter', {'do': 'relay', **b}, key=key)[1]['ok'] for b in ({'url': 'http://127.0.0.1:1/'}, {'url': 'http://127.0.0.1:1/', 'from': 'https://elsewhere.example'}, {'url': 7}, {})]),
                         ((False, 'down', 'no'), [False] * 4))

        # (… and by one it does: passed on by one port more, to the one signed in to this deck in that browser and to nobody else; then no longer)
        class Page(http.server.BaseHTTPRequestHandler):
            def log_message(self, *a):
                pass

            def do_GET(self):
                data = json.dumps({'path': self.path, 'cookie': self.headers.get('Cookie') or '', 'host': self.headers.get('Host')}).encode()
                self.send_response(200), self.send_header('Content-Type', 'application/json'), self.send_header('Content-Length', str(len(data))), self.end_headers()
                self.wfile.write(data)
        page = http.server.ThreadingHTTPServer(('127.0.0.1', 0), Page)
        threading.Thread(target=page.serve_forever, daemon=True).start()
        self.addCleanup(lambda: (page.shutdown(), page.server_close()))
        local = f'http://127.0.0.1:{page.server_address[1]}/app?x=1'
        sid = re.search(r'deck=([^;]+)', self.deck.cookie).group(1)  # (this test deck's own sign-in)

        # (the deck's own API and its terminal are asked from the deck's own page and no other: a browser sends the sign-in with what any page of this machine's name asks, by whatever port that page is, and says where the asking comes from)
        def api(path, headers, body=None):
            req = urllib.request.Request(f'{me}{path}', json.dumps(body).encode() if body is not None else None, {'Content-Type': 'application/json', **headers})
            try:
                with urllib.request.urlopen(req, timeout=10) as r:
                    return r.status
            except urllib.error.HTTPError as e:
                return e.code
        mine, elsewhere = {'Cookie': f'deck={sid}'}, f'http://127.0.0.1:{page.server_address[1]}'
        self.assertEqual([api('/api/desk', {**mine, **h}) for h in ({}, {'Origin': me}, {'Origin': f'HTTP://127.0.0.1:{port}'}, {'Origin': elsewhere}, {'Origin': f'http://localhost:{port}'}, {'Origin': 'null'},
                                                                 {'Origin': 'https://evil.example'}, {'Origin': ''}, {'Origin': 'http://[::1'})], [200, 200, 200] + [403] * 6)
        self.assertEqual([api('/api/matter', {**mine, 'X-Deck': '1', **h}, {'do': 'idea', 'text': ''}) for h in ({'Origin': me}, {'Origin': elsewhere})], [200, 403])
        # (a sign-in that does not hold, put before the one that does by another page of this name: passed over, not taken for "not signed in")
        self.assertEqual([api('/api/desk', {'Cookie': c}) for c in (f'deck=bogus; deck={sid}', f'deck=a; deck=b; deck={sid}; x=1', 'deck=bogus', f'notdeck={sid}', '; '.join(['deck=x'] * 9 + [f'deck={sid}']))],
                         [200, 200, 401, 401, 401])

        def term(origin):
            c = socket.create_connection(('127.0.0.1', port), timeout=10)
            c.sendall((f'GET /api/term?group=0 HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nCookie: deck={sid}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n'
                       + (f'Origin: {origin}\r\n' if origin is not None else '') + '\r\n').encode())
            head = c.recv(4096).split(b'\r\n')[0]
            c.close()
            return int(head.split(b' ')[1])
        # (its own page: let in, to find no such terminal here; any other, or one that does not say: not let in)
        self.assertEqual([term(o) for o in (me, elsewhere, f'http://127.0.0.1:{port + 1}', 'null', None)], [404, 403, 403, 403, 403])
        asked = f'/api/web?url={urllib.parse.quote(local, safe="")}&from={urllib.parse.quote(me, safe="")}'
        self.assertEqual(self.call(asked, key=key)[1], {'ok': True, 'why': '', 'status': 200, 'relay': 'can'})
        st, j = self.call('/api/matter', {'do': 'relay', 'url': local, 'from': me}, key=key)
        through = j.get('through') or ''
        self.assertEqual((j['ok'], j['mine'], bool(re.fullmatch(r'http://127\.0\.0\.1:\d{5}/app\?x=1', through)), self.call(asked, key=key)[1].get('through')), (True, True, True, through), j)

        def get(cookie):
            try:
                with urllib.request.urlopen(urllib.request.Request(through, headers={'Cookie': cookie} if cookie else {}), timeout=10) as r:
                    return r.status, json.loads(r.read())
            except urllib.error.HTTPError as e:
                return e.code, None
            except OSError:
                return 0, None
        seen = {'path': '/app?x=1', 'cookie': 'app=1', 'host': f'127.0.0.1:{page.server_address[1]}'}
        self.assertEqual((get(f'deck={sid}; app=1'), get(f'deck=shadow; deck={sid}; app=1'), get('')[0], get('deck=nobody')[0], get(f'deck={key}')[0]),
                         ((200, seen), (200, seen), 401, 401, 401))
        self.assertEqual(self.call('/api/matter', {'do': 'relay', 'url': local, 'on': False, 'from': me}, key=key)[1]['ok'], True)
        for _ in range(40):
            if get(f'deck={sid}')[0] == 0:
                break
            time.sleep(.1)
        self.assertEqual((get(f'deck={sid}')[0], self.call(asked, key=key)[1].get('relay')), (0, 'can'))
        # (a request another page made, of this site (another port of this machine, as a page shown in a card is) or of another: not the deck's own page asking, whatever sign-in the browser sends with it)
        self.assertEqual([self.call('/api/desk', key=key, site=x)[0] for x in ('same-origin', 'none', 'same-site', 'cross-site')]
                         + [self.call('/api/matter', {'do': 'ask', 'text': 'x'}, key=key, site='same-site')[0], self.call('/api/web?url=http://127.0.0.1:1/', key=key, site='same-site')[0]],
                         [200, 200, 403, 403, 403, 403])
        st, pr = self.call(f'/api/product?id={mid}', key=key)  # (a matter's product and what was remarked on it)
        self.assertEqual((st, pr['url'], pr['notes'], pr['repo'], self.call(f'/api/product?id={mid}')[0], self.call('/api/product?id=m-none', key=key)[0]), (200, '', [], False, 401, 404))
        # (its pages, each by a name; what a session shows is taken up at the deck's next look and told to the desk)
        self.assertEqual([self.call('/api/matter', {'do': 'product', 'id': mid, 'url': u, 'name': n}, key=key)[1]['ok']
                          for u, n in (('http://127.0.0.1:3000/', 'app'), ('http://127.0.0.1:3001/', 'admin'), (f'http://127.0.0.1:{port}/', 'deck'))], [True, True, False])
        pr = self.call(f'/api/product?id={mid}', key=key)[1]
        self.assertEqual(([(p['name'], p['url']) for p in pr['pages']], pr['page'], pr['url']), ([('app', 'http://127.0.0.1:3000/'), ('admin', 'http://127.0.0.1:3001/')], 'admin', 'http://127.0.0.1:3001/'))
        shows_dir = f'{self.home.dir}/mail/shows'
        os.makedirs(shows_dir, exist_ok=True)  # (as `amail show` leaves it)
        with open(f'{shows_dir}/1.json.tmp', 'w') as f:
            json.dump({'from': 'agent-x', 'url': 'http://127.0.0.1:3000/', 'name': '', 'for': '', 'cwd': '/nowhere', 'at': time.time()}, f)
        os.replace(f'{shows_dir}/1.json.tmp', f'{shows_dir}/1.json')
        shows = []
        for _ in range(60):
            shows = self.call('/api/desk', key=key)[1]['shows']
            if shows:
                break
            time.sleep(.25)
        self.assertEqual(([(e['matter'], e['name'], e['url'], e['near'], e['from']) for e in shows], self.call(f'/api/product?id={mid}', key=key)[1]['page'], os.listdir(shows_dir)),
                         ([(mid, 'app', 'http://127.0.0.1:3000/', True, 'agent-x')], 'app', []))
        self.assertEqual([self.call('/api/matter', {'do': 'product', 'id': mid, 'url': '', 'name': n, 'was': n}, key=key)[1]['ok'] for n in ('app', 'admin', 'admin')], [True, True, False])
        self.assertEqual(self.call(f'/api/product?id={mid}', key=key)[1]['pages'], [])
        st, tm = self.call(f'/api/team?matter={mid}', key=key)  # (the teams of a matter, and what a team can be made by)
        self.assertEqual((st, tm['teams'], sorted(tm['workflows']), self.call(f'/api/team?matter={mid}')[0], self.call('/api/team?id=t-none', key=key)[0], self.call('/api/team?matter=m-none', key=key)[0]),
                         (200, [], ['build', 'lean'], 401, 404, 404))
        self.assertEqual(self.call('/api/matter', {'do': 'team', 'id': mid, 'goal': 'g', 'n': 2, 'check': 'true'}, key=key)[1]['ok'], False)  # (a matter with no repository)
        # (no such check; the time a page was read, or none; no such matter)
        self.assertEqual([self.call('/api/matter', b, key=key)[1]['ok'] for b in ({'do': 'check', 'id': mid, 'check': 'abcdefabcdef', 'answers': {'q0': 'no'}}, {'do': 'check', 'id': mid}, {'do': 'synced', 'id': mid, 'at': sy['now']},
                                                                                   {'do': 'synced', 'id': mid, 'at': 'x'}, {'do': 'check', 'id': 'm-none', 'answers': {}}, {'do': 'synced', 'id': 'm-none'})],
                         [False, False, True, True, False, False])
        last = self.call(f'/api/sync?id={mid}&check=..%2Fx', key=key)[1]['last']
        self.assertTrue(sy['now'] <= last <= sy['now'] + 60, (sy['now'], last))  # (gone through: at the page's reading, then at the click that named no time)
        st, mem = self.call('/api/mem', key=key)
        self.assertEqual((st, set(mem), self.call('/api/mem')[0]), (200, {'rules', 'decided', 'decided_n', 'decided_you', 'learned', 'skills', 'tools'}, 401))
        self.assertEqual([self.call('/api/matter', b, key=key)[1]['ok'] for b in ({'do': 'rule', 'rule': 'f:../x/y.md', 'on': False}, {'do': 'rule', 'rule': 'f:x/y.md'}, {'do': 'forget', 'judged': 'a-none'})], [False, False, False])
        st, j = self.call('/api/matter', {'do': 'idea', 'text': 'x' * 20001}, key=key)  # (too long to keep whole: refused, with why)
        self.assertEqual((j['ok'], '20,000' in j['msg']), (False, True))


if __name__ == '__main__':
    unittest.main()
