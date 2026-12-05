"""A deck that is starting lets no request in before it is whole. The Python's `serve` makes the deck, looks at the
sessions once, starts its loops and only then listens: the first answer a page ever gets is a whole deck's, with
what the first look saw in it. Asked here without a pause from the moment the program starts."""
import json
import signal
import subprocess
import time
import unittest
import urllib.error
import urllib.request

from .harness import Home, impl_argv


class FromItsFirstAnswer(unittest.TestCase):
    def setUp(self):
        self.home = Home()
        self.addCleanup(self.home.remove)
        self.home.git_project()
        # (something only a look at this machine puts in the state: mail waiting for the person)
        r = self.home.amail('--as', 'lead', 'send', 'user', 'a word for the person')
        self.assertEqual(r.returncode, 0, r.stderr)
        self.token = self.home.sturnus('token').stdout.split()[-1]
        self.base = f'http://127.0.0.1:{self.home.port}'

    def ask(self, method, path, body=None, cookie=''):
        """One request: (status, the JSON answer, its Set-Cookie), or None when nothing answered (refused, or no
        answer within a second: a deck still starting)."""
        h = {'X-Deck': '1', **({'Content-Type': 'application/json'} if body is not None else {}), **({'Cookie': cookie} if cookie else {})}
        req = urllib.request.Request(self.base + path, json.dumps(body).encode() if body is not None else None, h, method=method)
        try:
            with urllib.request.urlopen(req, timeout=1) as r:
                data, status, heads = r.read(), r.status, r.headers
        except urllib.error.HTTPError as e:
            data, status, heads = e.read(), e.code, e.headers
        except OSError:
            return None
        try:
            return status, json.loads(data), heads.get('Set-Cookie') or ''
        except ValueError:
            return status, data.decode('utf-8', 'replace'), heads.get('Set-Cookie') or ''

    def test_the_first_answers_are_a_whole_deck_s(self):
        log = open(f'{self.home.dir}/deck.log', 'w')
        self.addCleanup(log.close)
        proc = subprocess.Popen([*impl_argv('sturnus', self.home.impl), 'serve'], env=self.home.env, stdout=log, stderr=log, cwd=self.home.dir)

        def stop():  # (this test's own deck, by its pid)
            if proc.poll() is None:
                proc.send_signal(signal.SIGTERM)
                try:
                    proc.wait(10)
                except subprocess.TimeoutExpired:
                    proc.kill()
        self.addCleanup(stop)
        # (signing in, tried again and again from the start: the first request that is answered at all)
        first, end = None, time.time() + 60
        while first is None and time.time() < end:
            self.assertIsNone(proc.poll(), 'the deck ended at once')
            first = self.ask('POST', '/api/login', {'token': self.token})
            if first is None:
                time.sleep(.005)
        self.assertIsNotNone(first, 'the deck did not come up')
        status, j, set_cookie = first
        self.assertEqual((status, j.get('ok') if isinstance(j, dict) else j), (200, True))
        cookie = set_cookie.split(';')[0]
        self.assertTrue(cookie.startswith('deck='), set_cookie)
        # (and at once, with no wait: the state, with what the first look saw; the part that loads last; the matters)
        state = self.ask('GET', '/api/state', cookie=cookie)
        app = self.ask('GET', '/api/app/state', cookie=cookie)
        desk = self.ask('GET', '/api/desk', cookie=cookie)
        self.assertIsNotNone(state, 'the state was not answered')
        self.assertEqual(state[0], 200, state[1])
        self.assertIn('a word for the person', [x.get('text') for x in state[1].get('inbox') or []],
                      'the first state a page got was made before the deck had looked at the machine')
        self.assertEqual((app or ('nothing',))[0], 200, app)
        self.assertEqual((desk or ('nothing',))[0], 200, desk)
        # (later the state has the same keys: nothing was still to come)
        time.sleep(5)
        later = self.ask('GET', '/api/state', cookie=cookie)
        self.assertEqual(later[0], 200)
        self.assertEqual(sorted(state[1]), sorted(later[1]))


if __name__ == '__main__':
    unittest.main()
