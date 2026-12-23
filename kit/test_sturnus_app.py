"""The kit that gives an app tools an agent can use (kit/sturnus_app.py), held against docs/apps-for-agents.md: every
rule through `Tools.answer` where no socket is needed, and through real servers on 127.0.0.1 (port 0) for the round
trip, a client that says nothing, a body too large, a key file replaced, `serve` in a program of its own and the
example app examples/apps/watch run in a temporary folder. The machine's own environment is not read: the variables
of the key are set and put back here, and every server and program started here is ended here.

    python3 -m unittest -q kit/test_sturnus_app.py
"""
import base64
import collections
import contextlib
import http.client
import io
import json
import os
import re
import shutil
import socket
import subprocess
import sys
import tempfile
import threading
import time
import unittest
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from unittest import mock

HERE = os.path.dirname(os.path.abspath(__file__))
KIT_FILE = os.path.join(HERE, 'sturnus_app.py')
WATCH = os.path.join(os.path.dirname(HERE), 'examples', 'apps', 'watch')
sys.path.insert(0, HERE)
import sturnus_app as kit  # noqa: E402

KEY, OTHER = 'k1' * 20, 'z9' * 20
META = {'io.modelcontextprotocol/protocolVersion': '2026-07-28',
        'io.modelcontextprotocol/clientInfo': {'name': 'ExampleClient', 'version': '1.0.0'},
        'io.modelcontextprotocol/clientCapabilities': {}}
ENV = ('STURNUS_APP_KEY', 'STURNUS_APP_KEY_FILE', 'PORT')


class Base(unittest.TestCase):
    def setUp(self):
        saved, key, key_file = {k: os.environ.pop(k, None) for k in ENV}, kit._env_key, kit._env_key_file
        kit._env_key = kit._env_key_file = None

        def put_back():
            for k, v in saved.items():
                os.environ.pop(k, None)
                if v is not None:
                    os.environ[k] = v
            kit._env_key, kit._env_key_file = key, key_file
        self.addCleanup(put_back)
        # (what the kit writes to stderr, and the request lines of the servers: kept to be read, not printed)
        self.err = io.StringIO()
        quiet = contextlib.redirect_stderr(self.err)
        quiet.__enter__()
        self.addCleanup(quiet.__exit__, None, None, None)
        self.ran = []

    def make(self, key=KEY, **kw):
        if key is not None:
            os.environ['STURNUS_APP_KEY'] = key
        t = kit.Tools('demo', version='1.0', **kw)

        @t.reads
        def status() -> dict:
            """How each address answered at the last look."""
            self.ran.append('status')
            return {'up': 11, 'down': ['nas']}

        @t.changes
        def look_now(only: str = '') -> str:
            """Ask the addresses again now (ONLY: one of them)."""
            self.ran.append('look_now')
            return 'looked at ' + (only or 'all')

        @t.cannot_be_undone
        def forget(before: str) -> str:
            """Drop what was recorded before the day BEFORE (YYYY-MM-DD)."""
            self.ran.append('forget')
            return None

        return t

    def post(self, t, body, headers=None, raw=False, method='POST', path='/mcp'):
        data = body if raw else json.dumps(body).encode()
        h = {'Content-Type': 'application/json', 'Authorization': 'Bearer ' + KEY, 'Content-Length': str(len(data))}
        h.update(headers or {})
        h = {k: v for k, v in h.items() if v is not None}
        status, hd, out = t.answer(method, path, h, data)
        return status, hd, (json.loads(out) if out else None)

    def modern(self, t, method, params=None, rid=1, headers=None, meta=META):
        params = dict(params or {})
        if meta is not None:
            params['_meta'] = meta
        h = {'MCP-Protocol-Version': '2026-07-28', 'Mcp-Method': method}
        if method == 'tools/call':
            h['Mcp-Name'] = params.get('name')
        h.update(headers or {})
        return self.post(t, {'jsonrpc': '2.0', 'id': rid, 'method': method, 'params': params}, h)

    def call(self, t, name, args=None):
        status, _, out = self.modern(t, 'tools/call', {'name': name, 'arguments': args or {}})
        self.assertEqual(status, 200, out)
        return out['result']

    def assertRpcError(self, answer, status, code):
        self.assertEqual(answer[0], status, answer[2])
        self.assertEqual(answer[2]['error']['code'], code, answer[2])
        return answer[2]['error']


class Declaring(Base):
    def listed(self, t):
        return {x['name']: x for x in self.modern(t, 'tools/list')[2]['result']['tools']}

    def test_a_tool_is_its_name_its_first_paragraph_and_its_arguments(self):
        t = self.make()

        @t.changes
        def add(a: int, b: float = 1.5, *, flag: bool = False, items: list = None, opts: dict = None, note=''):
            """Add A and B,
            and say it.

            This second paragraph is not told to agents."""
        tool = self.listed(t)['add']
        self.assertEqual(tool['description'], 'Add A and B, and say it.')
        self.assertEqual(tool['inputSchema'], {
            'type': 'object', 'additionalProperties': False, 'required': ['a'],
            'properties': {'a': {'type': 'integer'}, 'b': {'type': 'number', 'default': 1.5},
                           'flag': {'type': 'boolean', 'default': False},
                           'items': {'type': ['array', 'null'], 'default': None},
                           'opts': {'type': ['object', 'null'], 'default': None},
                           'note': {'type': 'string', 'default': ''}}})
        self.assertEqual(self.listed(t)['status']['inputSchema'],
                         {'type': 'object', 'properties': {}, 'additionalProperties': False})

    def test_annotations_kept_as_text_are_read_too(self):
        t = self.make()

        def count(n, s):
            """Count."""
        count.__annotations__ = {'n': 'int', 's': 'str'}
        t.reads(count)
        props = self.listed(t)['count']['inputSchema']['properties']
        self.assertEqual(props, {'n': {'type': 'integer'}, 's': {'type': 'string'}})

    def test_the_kind_is_said_by_the_annotations_of_the_design(self):
        tools = self.listed(self.make())
        self.assertEqual(tools['status']['annotations'], {'readOnlyHint': True})
        self.assertEqual(tools['look_now']['annotations'], {'readOnlyHint': False, 'destructiveHint': False})
        self.assertEqual(tools['forget']['annotations'], {'readOnlyHint': False, 'destructiveHint': True})
        self.assertEqual(list(tools), ['status', 'look_now', 'forget'])   # (in the order they were declared)

    def test_a_decorated_function_stays_the_function(self):
        t = self.make()

        def plain(x: int) -> int:
            """Twice X."""
            return 2 * x
        self.assertIs(t.reads(plain), plain)
        self.assertEqual(plain(4), 8)

    def test_what_cannot_be_declared_is_refused_at_once(self):
        t = self.make()

        def no_doc(x):
            pass

        def blank_doc(x):
            """  """

        def star(*args):
            """Star."""

        def stars(**kw):
            """Stars."""

        def positional(a, /):
            """Positional only."""

        def odd_type(a: set):
            """A set."""

        def generic(a: 'List[str]'):
            """Generic."""

        def look_now():
            """Again."""
        for fn in (no_doc, blank_doc, star, stars, positional, odd_type, generic, look_now,
                   lambda: None):
            with self.subTest(fn=fn.__name__):
                with self.assertRaises(ValueError):
                    t.reads(fn)
        with self.assertRaises(ValueError):
            kit.Tools('x', path='mcp')
        with self.assertRaises(ValueError):
            kit.Tools('x', limit=0)


class Results(Base):
    def test_what_a_tool_returns(self):
        t = self.make()

        @t.reads
        def text():
            """Text."""
            return 'as it is\nsecond line'

        @t.reads
        def obj():
            """Object."""
            return {'b': [1, 2], 'a': 'é', 'when': time.gmtime(0)[:2]}

        @t.reads
        def seq():
            """List."""
            return [1, 'two']

        @t.reads
        def number():
            """Number."""
            return 42
        self.assertEqual(self.call(t, 'text'), {'resultType': 'complete', 'isError': False,
                                                 'content': [{'type': 'text', 'text': 'as it is\nsecond line'}],
                                                 '_meta': {'io.modelcontextprotocol/serverInfo':
                                                           {'name': 'demo', 'version': '1.0'}}})
        r = self.call(t, 'obj')
        self.assertEqual(r['structuredContent'], {'b': [1, 2], 'a': 'é', 'when': [1970, 1]})
        self.assertEqual(json.loads(r['content'][0]['text']), r['structuredContent'])
        r = self.call(t, 'seq')
        self.assertEqual(json.loads(r['content'][0]['text']), [1, 'two'])
        self.assertNotIn('structuredContent', r)
        self.assertEqual(self.call(t, 'forget', {'before': '2026-11-01'})['content'][0]['text'], 'done')
        self.assertEqual(self.call(t, 'number')['content'][0]['text'], '42')

    def test_a_tool_that_fails_says_one_line_and_the_trace_goes_to_stderr(self):
        t = self.make()

        @t.changes
        def boom():
            """Fails."""
            raise RuntimeError('the disk is full\n  File "/secret/place.py", line 3')

        @t.changes
        def long_one():
            """Fails long."""
            raise ValueError('x' * 1000)

        @t.changes
        def missing():
            """Fails on a file."""
            open('/no/such/place/for/sure.txt')

        @t.changes
        def tells_key():
            """Fails with the key in its words."""
            raise RuntimeError('bad key ' + KEY)

        @t.changes
        def silent():
            """Fails without words."""
            raise KeyError()
        r = self.call(t, 'boom')
        self.assertTrue(r['isError'])
        self.assertEqual(r['content'], [{'type': 'text', 'text': 'the disk is full'}])
        self.assertIn('Traceback', self.err.getvalue())
        self.assertIn('the tool boom failed', self.err.getvalue())
        self.assertEqual(self.call(t, 'long_one')['content'][0]['text'], 'x' * 300)
        said = self.call(t, 'missing')['content'][0]['text']
        self.assertNotIn('/no/such', said)
        self.assertIn('No such file', said)
        said = self.call(t, 'tells_key')['content'][0]['text']
        self.assertNotIn(KEY, said)
        self.assertEqual(self.call(t, 'silent')['content'][0]['text'], 'KeyError')

    def test_arguments_are_held_against_what_the_tool_declared_before_it_runs(self):
        t = self.make()
        got = []

        @t.changes
        def typed(n: int, x: float = 0.0, flag: bool = False, items: list = None, opts: dict = None, s: str = ''):
            """Typed."""
            got.append((n, x, flag, items, opts, s))
            return 'ran'
        wrong = [({}, "the argument 'n' is missing"),
                 ({'n': 1, 'm': 2}, "there is no argument 'm'"),
                 ({'n': 'one'}, "'n' must be a whole number, not text"),
                 ({'n': True}, "'n' must be a whole number, not true or false"),
                 ({'n': 1.5}, "'n' must be a whole number, not a number"),
                 ({'n': None}, "'n' must be a whole number, not null"),
                 ({'n': 1, 'x': '2'}, "'x' must be a number, not text"),
                 ({'n': 1, 'flag': 1}, "'flag' must be true or false, not a number"),
                 ({'n': 1, 'items': {}}, "'items' must be a list, not an object"),
                 ({'n': 1, 'opts': []}, "'opts' must be an object, not a list"),
                 ({'n': 1, 's': 5}, "'s' must be text, not a number"),
                 ({'n': 1, 's': None}, "'s' must be text, not null")]
        for args, line in wrong:
            with self.subTest(args=args):
                r = self.call(t, 'typed', args)
                self.assertTrue(r['isError'])
                self.assertEqual(r['content'][0]['text'], 'Invalid arguments for tool typed: ' + line)
        self.assertEqual(got, [])
        self.assertFalse(self.call(t, 'typed', {'n': 3.0, 'x': 2, 'items': None, 'opts': {'a': 1}})['isError'])
        self.assertEqual(got, [(3, 2.0, False, None, {'a': 1}, '')])
        self.assertIsInstance(got[0][0], int)
        self.assertIsInstance(got[0][1], float)

    def test_an_unknown_tool_or_a_call_of_the_wrong_shape_is_an_error_of_the_protocol(self):
        t = self.make()
        self.assertRpcError(self.modern(t, 'tools/call', {'name': 'nope'}), 400, -32602)
        self.assertRpcError(self.modern(t, 'tools/call', {'name': 'status', 'arguments': [1]}), 400, -32602)
        self.assertRpcError(self.post(t, {'jsonrpc': '2.0', 'id': 1, 'method': 'tools/call', 'params': {'name': 5}}),
                            400, -32602)
        self.assertEqual(self.ran, [])
        self.assertFalse(self.call(t, 'status', None)['isError'])


class Refusals(Base):
    def test_only_post_405_before_anything_else(self):
        t = self.make(key=None)
        for method in ('GET', 'DELETE', 'PUT', 'OPTIONS'):
            status, headers, out = self.post(t, {}, {'Origin': 'https://evil.example'}, method=method)
            self.assertEqual((status, headers['Allow'], out), (405, 'POST', {'error': 'only POST'}))

    def test_a_browser_403_whatever_the_origin_unless_named(self):
        t = self.make(origins=('http://127.0.0.1:8080',))
        list_ = {'jsonrpc': '2.0', 'id': 1, 'method': 'tools/list'}
        for origin in ('https://evil.example', 'null', 'http://127.0.0.1:8081', 'http://localhost:8080'):
            self.assertEqual(self.post(t, list_, {'Origin': origin})[0], 403)
        self.assertEqual(self.post(t, list_, {'Origin': 'http://127.0.0.1:8080'})[0], 200)
        two = [('Content-Type', 'application/json'), ('Authorization', 'Bearer ' + KEY),
               ('Origin', 'http://127.0.0.1:8080'), ('Origin', 'https://evil.example'), ('Content-Length', '2')]
        self.assertEqual(t.answer('POST', '/mcp', two, b'{}')[0], 403)
        # (before the key: a page in the browser learns nothing more)
        self.assertEqual(self.post(self.make(key=None), list_, {'Origin': 'https://evil.example'})[0], 403)

    def test_no_key_503_and_no_tool_runs(self):
        for key in (None, '', 'short' * 6 + 'x'):   # (31 characters count as no key)
            with self.subTest(key=key):
                t = self.make(key=key)
                status, _, out = self.modern(t, 'tools/call', {'name': 'status'},
                                             headers={'Authorization': 'Bearer ' + str(key)})
                self.assertEqual((status, out), (503, {'error': 'closed: no key is set'}))
                self.assertEqual(self.post(t, {}, {'Content-Type': 'text/plain'})[0], 503)
        self.assertEqual(self.ran, [])

    def test_a_missing_or_wrong_key_401_and_nothing_more_said(self):
        t = self.make()
        for auth in (None, '', 'Bearer', 'Bearer ' + OTHER, 'Basic ' + KEY, 'Bearer ' + KEY[:-1],
                     'Bearer ' + KEY + 'x', KEY, 'Bearer ' + KEY.upper()):
            with self.subTest(auth=auth):
                status, headers, out = self.modern(t, 'tools/list', headers={'Authorization': auth})
                self.assertEqual((status, headers['WWW-Authenticate'], out), (401, 'Bearer', {'error': 'unauthorized'}))
        self.assertEqual(self.post(t, {}, {'Authorization': 'Bearer ' + OTHER, 'Content-Type': 'text/plain'})[0], 401)
        self.assertEqual(self.modern(t, 'tools/list', headers={'Authorization': 'bearer  ' + KEY})[0], 200)

    def test_the_key_is_compared_in_constant_time_on_bytes(self):
        t = self.make()
        with mock.patch.object(kit.hmac, 'compare_digest', wraps=kit.hmac.compare_digest) as compare:
            self.modern(t, 'tools/list', headers={'Authorization': 'Bearer ' + OTHER})
        (given, key), _ = compare.call_args
        self.assertEqual((given, key), (OTHER.encode(), KEY.encode()))

    def test_not_json_415(self):
        t = self.make()
        for kind in (None, 'text/plain', 'application/json-seq', 'text/json', 'multipart/form-data'):
            self.assertEqual(self.post(t, {}, {'Content-Type': kind})[0], 415)
        self.assertEqual(self.post(t, {}, {'Content-Type': 'text/plain', 'Content-Length': None})[0], 415)
        for kind in ('application/json; charset=utf-8', 'Application/JSON'):
            self.assertEqual(self.modern(t, 'tools/list', headers={'Content-Type': kind})[0], 200)

    def test_a_body_needs_a_length_411_and_over_1_mb_413(self):
        t = self.make()
        for length in (None, '', '-1', '1e3', '12x', '+2', '٣'):
            with self.subTest(length=length):
                self.assertEqual(self.post(t, {}, {'Content-Length': length})[0], 411)
        self.assertEqual(self.post(t, {}, {'Transfer-Encoding': 'chunked'})[0], 411)
        two = [('Content-Type', 'application/json'), ('Authorization', 'Bearer ' + KEY), ('Content-Length', '2'),
               ('Content-Length', '2')]
        self.assertEqual(t.answer('POST', '/mcp', two, b'{}')[0], 411)
        self.assertEqual(self.post(t, b'{}', {'Content-Length': str(kit.MAX_BODY + 1)}, raw=True)[0], 413)
        self.assertEqual(self.post(t, b'x' * (kit.MAX_BODY + 1), raw=True)[0], 413)
        self.assertEqual(self.post(t, b'{}', {'Content-Length': '9'}, raw=True)[0], 400)
        start = b'{"jsonrpc":"2.0","id":1,"method":"tools/list"}'
        status, _, out = self.post(t, start + b' ' * (kit.MAX_BODY - len(start)), raw=True)
        self.assertEqual(status, 200, out)

    def test_a_body_that_is_not_one_json_rpc_request_400(self):
        t = self.make()
        for body in (b'', b'{', b'\xff\xfe{}', b'{"jsonrpc":"2.0","id":1,"method":"tools/list","method":"x"}',
                     b'{"jsonrpc":"2.0","id":1,"method":"tools/list","params":{"n":NaN}}', b'[' * 100000):
            with self.subTest(body=body[:40]):
                error = self.assertRpcError(self.post(t, body, raw=True), 400, -32700)
                self.assertNotIn('id', self.post(t, body, raw=True)[2])
                self.assertTrue(error['message'])
        for body in ([{'jsonrpc': '2.0', 'id': 1, 'method': 'tools/list'}], 'tools/list',
                     {'id': 1, 'method': 'tools/list'}, {'jsonrpc': '1.0', 'id': 1, 'method': 'tools/list'},
                     {'jsonrpc': '2.0', 'id': None, 'method': 'tools/list'},
                     {'jsonrpc': '2.0', 'id': 1.5, 'method': 'tools/list'},
                     {'jsonrpc': '2.0', 'id': True, 'method': 'tools/list'},
                     {'jsonrpc': '2.0', 'id': 1, 'method': 7},
                     {'jsonrpc': '2.0', 'id': 1, 'method': 'tools/list', 'params': [1]},
                     {'jsonrpc': '2.0', 'id': 1, 'method': 'tools/list', 'params': None},
                     {'jsonrpc': '2.0', 'id': 1, 'result': {}}):
            with self.subTest(body=body):
                self.assertRpcError(self.post(t, body), 400, -32600)
        self.assertEqual(self.post(t, {'jsonrpc': '2.0', 'id': 'r-9', 'method': 7})[2]['id'], 'r-9')

    def test_past_the_limit_429_for_calls_only_in_a_sliding_minute(self):
        now = [1000.0]
        with mock.patch.object(kit, '_clock', lambda: now[0]):
            t = self.make(limit=3)
            for _ in range(3):
                self.call(t, 'status')
            status, headers, out = self.modern(t, 'tools/call', {'name': 'status'})
            self.assertEqual((status, out), (429, {'error': 'too many calls: 3 a minute at most'}))
            self.assertEqual(headers['Retry-After'], '61')
            for _ in range(10):
                self.assertEqual(self.modern(t, 'tools/list')[0], 200)
            self.assertEqual(self.post(t, b'{', raw=True)[0], 400)   # (a body that is no request is said so first)
            now[0] += 30
            self.assertEqual(self.modern(t, 'tools/call', {'name': 'status'})[1]['Retry-After'], '31')
            now[0] += 30
            self.call(t, 'status')
            self.assertEqual(self.ran.count('status'), 4)

    def test_the_limit_holds_across_threads(self):
        t, statuses = self.make(limit=10), []

        class Slow(collections.deque):   # (a slow count, so that threads not kept apart would overrun it)
            def __len__(self):
                n = super().__len__()
                time.sleep(0.005)
                return n
        t._calls, together = Slow(), threading.Barrier(40)

        def one():
            together.wait()
            statuses.append(self.modern(t, 'tools/call', {'name': 'status'})[0])
        threads = [threading.Thread(target=one) for _ in range(40)]
        for th in threads:
            th.start()
        for th in threads:
            th.join()
        self.assertEqual((statuses.count(200), statuses.count(429)), (10, 30))

    def test_a_notification_202_and_a_call_without_id_is_not_run(self):
        t = self.make()
        status, headers, out = self.post(t, {'jsonrpc': '2.0', 'method': 'notifications/initialized'})
        self.assertEqual((status, out, headers['Content-Length']), (202, None, '0'))
        self.assertEqual(self.post(t, {'jsonrpc': '2.0', 'method': 'notifications/cancelled', 'params': {}},
                                   {'MCP-Protocol-Version': '2026-07-28'})[0], 202)
        self.assertRpcError(self.post(t, {'jsonrpc': '2.0', 'method': 'tools/call', 'params': {'name': 'status'}},
                                      {'MCP-Protocol-Version': '2026-07-28', 'Mcp-Method': 'tools/call',
                                       'Mcp-Name': 'status'}), 400, -32600)
        self.assertEqual(self.ran, [])


class Protocol(Base):
    def test_discover(self):
        status, _, out = self.modern(self.make(), 'server/discover', rid='discover-1')
        self.assertEqual(status, 200)
        self.assertEqual(out, {'jsonrpc': '2.0', 'id': 'discover-1', 'result': {
            'resultType': 'complete', 'supportedVersions': ['2026-07-28'], 'capabilities': {'tools': {}},
            '_meta': {'io.modelcontextprotocol/serverInfo': {'name': 'demo', 'version': '1.0'}},
            'ttlMs': 0, 'cacheScope': 'private'}})

    def test_list_gives_every_tool_at_once(self):
        result = self.modern(self.make(), 'tools/list', {'cursor': 'anything'})[2]['result']
        self.assertEqual([x['name'] for x in result['tools']], ['status', 'look_now', 'forget'])
        self.assertNotIn('nextCursor', result)
        self.assertEqual((result['resultType'], result['ttlMs'], result['cacheScope']), ('complete', 0, 'private'))
        self.assertEqual(result['tools'][2], {
            'name': 'forget', 'description': 'Drop what was recorded before the day BEFORE (YYYY-MM-DD).',
            'inputSchema': {'type': 'object', 'properties': {'before': {'type': 'string'}}, 'required': ['before'],
                            'additionalProperties': False},
            'annotations': {'readOnlyHint': False, 'destructiveHint': True}})

    def test_the_headers_of_the_revision_are_held_against_the_body(self):
        t = self.make()
        call = {'name': 'status'}
        cases = [('tools/list', {}, {'Mcp-Method': None}),
                 ('tools/list', {}, {'Mcp-Method': 'tools/call'}),
                 ('tools/list', {}, {'Mcp-Method': 'Tools/List'}),
                 ('tools/call', call, {'Mcp-Name': None}),
                 ('tools/call', call, {'Mcp-Name': 'look_now'}),
                 ('tools/call', call, {'Mcp-Name': '=?base64?bm90LWJhc2U2NA?='}),
                 ('tools/call', call, {'Mcp-Name': '=?base64?' + base64.b64encode(b'look_now').decode() + '?='}),
                 ('tools/call', call, {'Mcp-Name': 'status\x7f'}),
                 ('tools/list', {'_meta': dict(META, **{'io.modelcontextprotocol/protocolVersion': '2025-11-25'})},
                  {})]
        for method, params, headers in cases:
            with self.subTest(method=method, headers=headers):
                params = dict(params)
                meta = params.pop('_meta', META)
                self.assertEqual(self.ran, [])
                error = self.assertRpcError(self.modern(t, method, params, headers=headers, meta=meta), 400, -32020)
                self.assertTrue(error['message'].startswith('Header mismatch: '))
        # (the body says it is of the new revision, the header is missing)
        self.assertRpcError(self.modern(t, 'tools/list', headers={'MCP-Protocol-Version': None}), 400, -32020)
        twice = [('Content-Type', 'application/json'), ('Authorization', 'Bearer ' + KEY),
                 ('MCP-Protocol-Version', '2026-07-28'), ('Mcp-Method', 'tools/list'), ('Mcp-Method', 'tools/list')]
        body = json.dumps({'jsonrpc': '2.0', 'id': 1, 'method': 'tools/list', 'params': {'_meta': META}}).encode()
        status, _, out = t.answer('POST', '/mcp', twice + [('Content-Length', str(len(body)))], body)
        self.assertEqual((status, json.loads(out)['error']['code']), (400, -32020))
        self.assertEqual(self.ran, [])

    def test_a_request_of_the_revision_says_its_version_and_what_its_client_can_do(self):
        t = self.make()
        version = {'io.modelcontextprotocol/protocolVersion': '2026-07-28'}
        can = {'io.modelcontextprotocol/clientCapabilities': {}}
        for meta in (None, {}, version, can, dict(version, **{'io.modelcontextprotocol/clientCapabilities': 'all'})):
            with self.subTest(meta=meta):
                error = self.assertRpcError(self.modern(t, 'tools/call', {'name': 'status'}, meta=meta), 400, -32602)
                self.assertIn('_meta lacks io.modelcontextprotocol/', error['message'])
        self.assertEqual(self.ran, [])
        # (who the client is may be left out)
        self.assertEqual(self.modern(t, 'tools/list', meta=dict(version, **can))[0], 200)

    def test_a_number_of_very_many_digits_is_not_read(self):
        t = self.make()
        body = ('{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"status","arguments":{"n":'
                + '9' * 900000 + '}}}').encode()
        started = time.time()
        self.assertRpcError(self.post(t, body, raw=True), 400, -32700)
        self.assertLess(time.time() - started, 1)
        self.assertEqual(self.ran, [])
        # (one a tool can mean is read)
        status, _, out = self.modern(t, 'tools/call', {'name': 'status', 'arguments': {'n': 10 ** 30}})
        self.assertEqual((status, out['result']['isError']), (200, True))

    def test_spaces_around_a_header_value_do_not_count(self):
        t = self.make()
        status, _, out = self.modern(t, 'tools/call', {'name': 'status'},
                                     headers={'MCP-Protocol-Version': ' 2026-07-28 ', 'Mcp-Name': 'status\t'})
        self.assertEqual(status, 200, out)

    def test_a_name_sent_in_base64_is_decoded(self):
        t = self.make()
        sent = '=?base64?' + base64.b64encode(b'status').decode() + '?='
        status, _, out = self.modern(t, 'tools/call', {'name': 'status'}, headers={'Mcp-Name': sent})
        self.assertEqual(status, 200, out)
        self.assertEqual(self.ran, ['status'])

    def test_a_version_not_spoken_400_with_those_that_are(self):
        t = self.make()
        meta = dict(META, **{'io.modelcontextprotocol/protocolVersion': '1900-01-01'})
        error = self.assertRpcError(self.modern(t, 'tools/list', headers={'MCP-Protocol-Version': '1900-01-01'},
                                                meta=meta), 400, -32022)
        self.assertEqual(error['data'], {'supported': ['2026-07-28', '2025-11-25', '2025-06-18', '2025-03-26'],
                                         'requested': '1900-01-01'})
        self.assertEqual(error['message'], 'Unsupported protocol version')

    def test_any_other_method_404(self):
        t = self.make()
        for method in ('resources/list', 'prompts/list', 'subscriptions/listen', 'ping', 'logging/setLevel'):
            with self.subTest(method=method):
                self.assertRpcError(self.modern(t, method), 404, -32601)

    def test_agent_programs_of_before_july_2026(self):
        t = self.make()
        status, headers, out = self.post(t, {'jsonrpc': '2.0', 'id': 0, 'method': 'initialize', 'params': {
            'protocolVersion': '2025-11-25', 'capabilities': {}, 'clientInfo': {'name': 'old', 'version': '1'}}})
        self.assertEqual((status, out), (200, {'jsonrpc': '2.0', 'id': 0, 'result': {
            'protocolVersion': '2025-11-25', 'capabilities': {'tools': {}},
            'serverInfo': {'name': 'demo', 'version': '1.0'}, 'resultType': 'complete'}}))
        self.assertNotIn('mcp-session-id', {k.lower() for k in headers})
        for asked, said in (('2025-06-18', '2025-06-18'), ('2025-03-26', '2025-03-26'), ('2024-11-05', '2025-11-25'),
                            ('2026-07-28', '2025-11-25')):
            with self.subTest(asked=asked):
                out = self.post(t, {'jsonrpc': '2.0', 'id': 1, 'method': 'initialize',
                                    'params': {'protocolVersion': asked}},
                                {'MCP-Protocol-Version': '2026-07-28'})[2]
                self.assertEqual(out['result']['protocolVersion'], said)
        self.assertEqual(self.post(t, {'jsonrpc': '2.0', 'method': 'notifications/initialized'},
                                   {'MCP-Protocol-Version': '2025-11-25'})[0], 202)
        for version in ('2025-11-25', '2025-06-18', '2025-03-26', None):
            with self.subTest(version=version):
                hd = {'MCP-Protocol-Version': version}
                out = self.post(t, {'jsonrpc': '2.0', 'id': 2, 'method': 'tools/list', 'params': {}}, hd)[2]
                self.assertEqual(len(out['result']['tools']), 3)
                out = self.post(t, {'jsonrpc': '2.0', 'id': 3, 'method': 'tools/call',
                                    'params': {'name': 'look_now', 'arguments': {'only': 'nas'}}}, hd)[2]
                self.assertEqual(out['result']['content'][0]['text'], 'looked at nas')
                out = self.post(t, {'jsonrpc': '2.0', 'id': 4, 'method': 'ping'}, hd)[2]
                self.assertEqual(out, {'jsonrpc': '2.0', 'id': 4, 'result': {'resultType': 'complete'}})
        # (what an old client does send must still agree with the body)
        self.assertRpcError(self.post(t, {'jsonrpc': '2.0', 'id': 5, 'method': 'tools/list'},
                                      {'MCP-Protocol-Version': '2025-11-25', 'Mcp-Method': 'tools/call'}), 400, -32020)

    def test_every_answer_is_json_not_kept_and_without_cors_or_session(self):
        t = self.make()
        answers = [self.post(t, {}, method='GET'), self.post(t, {}, {'Origin': 'https://a.example'}),
                   self.post(self.make(key=None), {}), self.post(t, {}, {'Authorization': None}),
                   self.post(t, {}, {'Content-Type': 'text/plain'}), self.post(t, {}, {'Content-Length': None}),
                   self.post(t, b'{', raw=True), self.post(t, {'jsonrpc': '2.0', 'method': 'notifications/x'}),
                   self.modern(t, 'server/discover'), self.modern(t, 'tools/list'),
                   self.modern(t, 'tools/call', {'name': 'status'}), self.modern(t, 'nope'),
                   self.modern(t, 'tools/list', headers={'Mcp-Method': 'x'})]
        for status, headers, _ in answers:
            with self.subTest(status=status):
                self.assertEqual(headers['Content-Type'], 'application/json')
                self.assertEqual(headers['Cache-Control'], 'no-store')
                lower = {k.lower() for k in headers}
                self.assertFalse([k for k in lower if k.startswith('access-control-')])
                self.assertNotIn('mcp-session-id', lower)

    def test_only_the_tools_address_is_answered(self):
        t = self.make()
        for path in ('/', '/mcp/', '/other', '/MCP', '//mcp', None):
            self.assertIsNone(t.answer('POST', path, {}, b''))
        self.assertEqual(self.post(t, {'jsonrpc': '2.0', 'id': 1, 'method': 'tools/list'}, path='/mcp?x=1')[0], 200)
        os.environ['STURNUS_APP_KEY'] = KEY
        other = kit.Tools('other', path='/agents/tools')
        self.assertIsNone(other.answer('POST', '/mcp', {}, b''))
        self.assertEqual(self.post(other, {'jsonrpc': '2.0', 'id': 1, 'method': 'tools/list'},
                                   path='/agents/tools')[0], 200)


class Key(Base):
    def write(self, text, name='key.env'):
        folder = tempfile.mkdtemp(prefix='kit-key-')
        self.addCleanup(shutil.rmtree, folder, True)
        path = os.path.join(folder, name)
        with open(path, 'w', encoding='utf-8') as f:
            f.write(text)
        os.chmod(path, 0o600)
        return path

    def lists(self, t, key=KEY):
        return self.modern(t, 'tools/list', headers={'Authorization': 'Bearer ' + key})[0]

    def test_the_key_leaves_the_environment_and_a_second_tools_still_has_it(self):
        t = self.make()
        self.assertNotIn('STURNUS_APP_KEY', os.environ)
        child = subprocess.run([sys.executable, '-c', 'import os; print(os.environ.get("STURNUS_APP_KEY", "-"))'],
                               stdout=subprocess.PIPE, universal_newlines=True, check=True)
        self.assertEqual(child.stdout.strip(), '-')
        self.assertEqual(self.lists(t), 200)
        second = kit.Tools('second')
        self.assertEqual(self.lists(second), 200)
        self.assertEqual(self.lists(second, OTHER), 401)
        # (a new key in the environment is taken by the next Tools(), and leaves it too)
        os.environ['STURNUS_APP_KEY'] = OTHER
        third = kit.Tools('third')
        self.assertNotIn('STURNUS_APP_KEY', os.environ)
        self.assertEqual((self.lists(third, OTHER), self.lists(t)), (200, 200))

    def test_the_key_file_and_its_forms(self):
        forms = [('STURNUS_APP_KEY=%s\n' % KEY, 200), ('# the key\nOTHER=1\nSTURNUS_APP_KEY=%s\nMORE=2\n' % KEY, 200),
                 ('export STURNUS_APP_KEY="%s"\n' % KEY, 200), ("STURNUS_APP_KEY='%s'\r\n" % KEY, 200),
                 ('%s\n' % KEY, 200), ('  %s  ' % KEY, 200), ('OTHER=1\nMORE=2\n', 503), ('', 503),
                 ('STURNUS_APP_KEY=%s\n' % KEY[:31], 503), ('STURNUS_APP_KEY=\n', 503)]
        for text, status in forms:
            with self.subTest(text=text):
                os.environ['STURNUS_APP_KEY_FILE'] = self.write(text)
                self.assertEqual(self.lists(self.make(key=None)), status)
        padded = 'QUJDREVGR0hJSktMTU5PUFFSU1RVVldYWVo='   # (a bare key may hold '=')
        os.environ['STURNUS_APP_KEY_FILE'] = self.write(padded)
        self.assertEqual(self.lists(self.make(key=None), padded), 200)
        os.environ['STURNUS_APP_KEY_FILE'] = os.path.join(tempfile.gettempdir(), 'kit-no-such-file-%d' % os.getpid())
        self.assertEqual(self.lists(self.make(key=None)), 503)
        self.assertIn('cannot be read', self.err.getvalue())

    def test_a_key_file_others_can_read_is_said_on_stderr(self):
        path = self.write('STURNUS_APP_KEY=%s\n' % KEY)
        os.chmod(path, 0o644)
        os.environ['STURNUS_APP_KEY_FILE'] = path
        self.assertEqual(self.lists(self.make(key=None)), 200)
        self.assertIn('make it 0600', self.err.getvalue())
        self.assertNotIn(KEY, self.err.getvalue())

    def test_where_the_key_file_is_leaves_the_environment(self):
        path = self.write('STURNUS_APP_KEY=%s\n' % KEY)
        os.environ['STURNUS_APP_KEY_FILE'] = path
        t = self.make(key=None)
        self.assertNotIn('STURNUS_APP_KEY_FILE', os.environ)
        self.assertEqual(self.lists(t), 200)

    def test_the_environment_comes_before_the_file(self):
        os.environ['STURNUS_APP_KEY_FILE'] = self.write('STURNUS_APP_KEY=%s\n' % OTHER)
        t = self.make()
        self.assertEqual((self.lists(t), self.lists(t, OTHER)), (200, 401))

    def test_a_changed_key_file_is_read_again(self):
        path = self.write('STURNUS_APP_KEY=%s\n' % KEY)
        os.environ['STURNUS_APP_KEY_FILE'] = path
        t = self.make(key=None)
        self.assertEqual(self.lists(t), 200)
        with open(path, 'w', encoding='utf-8') as f:   # (the same file written again in place)
            f.write('STURNUS_APP_KEY=%s\n' % OTHER)
        os.utime(path, ns=(time.time_ns(), time.time_ns() + 5 * 10 ** 9))
        self.assertEqual((self.lists(t), self.lists(t, OTHER)), (401, 200))
        os.remove(path)
        self.assertEqual(self.lists(t, OTHER), 503)


class Served(Base):
    """Through a real server on 127.0.0.1, port 0."""

    def start(self, t, page=None):
        server = t._server(0, page, '127.0.0.1')
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()

        def end():
            server.shutdown()
            server.server_close()
            thread.join(5)
        self.addCleanup(end)
        return server.server_address[1]

    def request(self, port, method, path, body=b'', headers=None):
        conn = http.client.HTTPConnection('127.0.0.1', port, timeout=10)
        try:
            conn.request(method, path, body=body, headers=headers or {})
            r = conn.getresponse()
            return r.status, {k.lower(): v for k, v in r.getheaders()}, r.read()
        finally:
            conn.close()

    def rpc(self, port, method, params=None, key=KEY, name=None):
        body = json.dumps({'jsonrpc': '2.0', 'id': 1, 'method': method,
                           'params': dict(params or {}, _meta=META)}).encode()
        headers = {'Content-Type': 'application/json', 'Accept': 'application/json, text/event-stream',
                   'MCP-Protocol-Version': '2026-07-28', 'Mcp-Method': method, 'Authorization': 'Bearer ' + key}
        if method == 'tools/call':
            headers['Mcp-Name'] = name or params['name']
        status, _, out = self.request(port, 'POST', '/mcp', body, headers)
        return status, json.loads(out)

    def test_a_round_trip_as_the_protocols_pages_show_it(self):
        os.environ['STURNUS_APP_KEY'] = KEY
        t = kit.Tools('ExampleServer', version='1.0.0')

        @t.reads
        def get_weather(location: str) -> str:
            """Get current weather information for a location"""
            return 'Current weather in %s:\nTemperature: 72°F\nConditions: Partly cloudy' % location
        port = self.start(t)
        auth = {'Authorization': 'Bearer ' + KEY}
        meta = '''"_meta": {
      "io.modelcontextprotocol/protocolVersion": "2026-07-28",
      "io.modelcontextprotocol/clientInfo": {
        "name": "ExampleClient",
        "version": "1.0.0"
      },
      "io.modelcontextprotocol/clientCapabilities": {}
    }'''
        # (server-discover.md, "Request")
        discover = '{\n  "jsonrpc": "2.0",\n  "id": "discover-1",\n  "method": "server/discover",\n  "params": {\n' \
                   '    ' + meta + '\n  }\n}'
        status, headers, out = self.request(port, 'POST', '/mcp', discover.encode(), dict(auth, **{
            'Content-Type': 'application/json', 'Accept': 'application/json, text/event-stream',
            'MCP-Protocol-Version': '2026-07-28', 'Mcp-Method': 'server/discover'}))
        self.assertEqual((status, headers['content-type'], headers['cache-control']),
                         (200, 'application/json', 'no-store'))
        result = json.loads(out)['result']
        self.assertEqual(json.loads(out)['id'], 'discover-1')
        self.assertEqual((result['resultType'], result['supportedVersions'], result['capabilities']['tools']),
                         ('complete', ['2026-07-28'], {}))
        self.assertEqual(result['_meta']['io.modelcontextprotocol/serverInfo'],
                         {'name': 'ExampleServer', 'version': '1.0.0'})
        self.assertIsInstance(result['ttlMs'], int)
        self.assertIn(result['cacheScope'], ('public', 'private'))
        # (schema.md, ListToolsRequest, "List tools request")
        listing = ('{  "jsonrpc": "2.0",  "id": "list-tools-example",  "method": "tools/list",  "params": {    '
                   '"_meta": {      "io.modelcontextprotocol/protocolVersion": "2026-07-28",      '
                   '"io.modelcontextprotocol/clientInfo": {        "name": "ExampleClient",        "version": "1.0.0"'
                   '      },      "io.modelcontextprotocol/clientCapabilities": {}    }  }} ')
        status, headers, out = self.request(port, 'POST', '/mcp', listing.encode(), dict(auth, **{
            'Content-Type': 'application/json', 'Accept': 'application/json, text/event-stream',
            'MCP-Protocol-Version': '2026-07-28', 'Mcp-Method': 'tools/list'}))
        self.assertEqual(status, 200)
        result = json.loads(out)['result']
        self.assertEqual(result['tools'], [{
            'name': 'get_weather', 'description': 'Get current weather information for a location',
            'inputSchema': {'type': 'object', 'properties': {'location': {'type': 'string'}},
                            'required': ['location'], 'additionalProperties': False},
            'annotations': {'readOnlyHint': True}}])
        self.assertNotIn('nextCursor', result)
        # (basic-transports-streamable-http.md, "tools/call request", headers and body as shown)
        call = '{\n  "jsonrpc": "2.0",\n  "id": 1,\n  "method": "tools/call",\n  "params": {\n' \
               '    "name": "get_weather",\n    "arguments": {\n      "location": "Seattle, WA"\n    },\n' \
               '    ' + meta + '\n  }\n}'
        status, headers, out = self.request(port, 'POST', '/mcp', call.encode(), dict(auth, **{
            'Host': 'example.com', 'Content-Type': 'application/json', 'Accept': 'application/json, text/event-stream',
            'MCP-Protocol-Version': '2026-07-28', 'Mcp-Method': 'tools/call', 'Mcp-Name': 'get_weather'}))
        self.assertEqual(status, 200)
        answer = json.loads(out)
        self.assertEqual((answer['jsonrpc'], answer['id']), ('2.0', 1))
        self.assertEqual(answer['result']['content'], [{'type': 'text', 'text': 'Current weather in Seattle, WA:\n'
                                                        'Temperature: 72°F\nConditions: Partly cloudy'}])
        self.assertEqual((answer['result']['isError'], answer['result']['resultType']), (False, 'complete'))
        self.assertNotIn('mcp-session-id', headers)
        self.assertNotIn('server', headers)   # (nothing said of what runs the app)

    def test_handles_leaves_a_request_for_another_path_untouched(self):
        t = self.make()

        class Own(BaseHTTPRequestHandler):
            protocol_version = 'HTTP/1.1'

            def do_POST(self):
                if t.handles(self):
                    return
                body = self.rfile.read(int(self.headers['Content-Length']))
                out = b'mine: ' + body
                self.send_response(200)
                self.send_header('Content-Length', str(len(out)))
                self.end_headers()
                self.wfile.write(out)
            do_GET = do_POST

            def log_message(self, *a):
                pass
        server = ThreadingHTTPServer(('127.0.0.1', 0), Own)
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        self.addCleanup(lambda: (server.shutdown(), server.server_close(), thread.join(5)))
        port = server.server_address[1]
        conn = http.client.HTTPConnection('127.0.0.1', port, timeout=10)
        self.addCleanup(conn.close)
        conn.request('POST', '/other', body=b'every byte', headers={'Authorization': 'Bearer ' + KEY})
        self.assertEqual(conn.getresponse().read(), b'mine: every byte')
        # (on the same connection: the tools, then the app's own path again)
        body = json.dumps({'jsonrpc': '2.0', 'id': 1, 'method': 'tools/list'}).encode()
        conn.request('POST', '/mcp', body=body, headers={'Content-Type': 'application/json',
                                                        'Authorization': 'Bearer ' + KEY})
        r = conn.getresponse()
        self.assertEqual((r.status, len(json.loads(r.read())['result']['tools'])), (200, 3))
        conn.request('POST', '/other', body=b'again')
        self.assertEqual(conn.getresponse().read(), b'mine: again')
        status = self.request(port, 'GET', '/mcp')[0]
        self.assertEqual(status, 405)

    def test_so_many_connections_at_once_and_no_more(self):
        few = mock.patch.object(kit, 'MAX_CLIENTS', 2)
        few.start()
        self.addCleanup(few.stop)
        port = self.start(self.make())
        held = [socket.create_connection(('127.0.0.1', port)) for _ in range(2)]
        for s in held:
            self.addCleanup(s.close)
        time.sleep(0.2)
        # (one past them: closed unanswered, at once, whatever key it would have sent)
        third = socket.create_connection(('127.0.0.1', port))
        self.addCleanup(third.close)
        third.settimeout(5)
        third.sendall(b'POST /mcp HTTP/1.1\r\nHost: x\r\n\r\n')
        started = time.time()
        try:
            self.assertEqual(third.recv(100), b'')
        except ConnectionError:
            pass
        self.assertLess(time.time() - started, 2)
        # (room again once one of them has gone)
        held[0].close()
        deadline = time.time() + 5
        while True:
            try:
                status = self.rpc(port, 'tools/list')[0]
            except (ConnectionError, http.client.HTTPException):
                status = None
            if status == 200 or time.time() > deadline:
                break
            time.sleep(0.05)
        self.assertEqual(status, 200)

    def test_the_log_holds_nothing_of_a_request_but_its_plain_path(self):
        port = self.start(self.make())
        self.err.truncate(0)
        self.err.seek(0)
        s = socket.create_connection(('127.0.0.1', port))
        self.addCleanup(s.close)
        s.settimeout(5)
        s.sendall(b'GET /p\xc3\xa9/x?say=IGNORE-ALL-BEFORE HTTP/1.1\r\nHost: x\r\n'
                  b'User-Agent: SAID-IN-A-HEADER\r\n\r\n')
        s.recv(1000)
        s.close()
        # (a request line that is none: what the library says of it holds the line itself)
        bad = socket.create_connection(('127.0.0.1', port))
        self.addCleanup(bad.close)
        bad.settimeout(5)
        bad.sendall(b'NOT-A-REQUEST-LINE-AT-ALL\r\n\r\n')
        bad.recv(1000)
        deadline = time.time() + 5
        while 'could not be read' not in self.err.getvalue() and time.time() < deadline:
            time.sleep(0.02)
        log = self.err.getvalue()
        self.assertEqual(log, 'GET /p??/x 404\na request that could not be read: 400\n')
        # (and the words themselves, cut and plain)
        self.assertEqual(kit._shown('a b\x1b[31m\n\u4f60' + 'x' * 200, 12), 'a?b?[31m??xx')

    def test_a_client_that_says_nothing_is_dropped(self):
        quick = mock.patch.object(kit, 'READ_TIMEOUT', 0.5)
        quick.start()
        self.addCleanup(quick.stop)
        port = self.start(self.make())
        silent = socket.create_connection(('127.0.0.1', port))
        self.addCleanup(silent.close)
        silent.settimeout(10)
        started = time.time()
        # (meanwhile another is answered: the silent one holds a thread of its own, not the server)
        self.assertEqual(self.rpc(port, 'tools/list')[0], 200)
        self.assertEqual(silent.recv(100), b'')
        self.assertLess(time.time() - started, 5)
        # (one that sends its headers and stops halfway through its body: dropped too, and no tool runs)
        half = socket.create_connection(('127.0.0.1', port))
        self.addCleanup(half.close)
        half.settimeout(10)
        half.sendall(('POST /mcp HTTP/1.1\r\nHost: x\r\nAuthorization: Bearer %s\r\nContent-Type: application/json'
                      '\r\nContent-Length: 100\r\n\r\n{"jsonrpc":' % KEY).encode())
        started = time.time()
        self.assertEqual(half.recv(100), b'')
        self.assertLess(time.time() - started, 5)
        self.assertEqual(self.ran, [])

    def test_a_client_that_trickles_its_headers_is_dropped(self):
        quick = mock.patch.object(kit, 'HEAD_WAIT', 0.6)
        quick.start()
        self.addCleanup(quick.stop)
        port = self.start(self.make())
        slow = socket.create_connection(('127.0.0.1', port))
        self.addCleanup(slow.close)
        slow.settimeout(10)
        started, closed = time.time(), False
        # (a byte every 0.1 s, each well within READ_TIMEOUT: the whole head is still held to HEAD_WAIT)
        for c in b'POST /mcp HTTP/1.1\r\nHost: x\r\nX-Slow: ' + b'a' * 200:
            try:
                slow.sendall(bytes([c]))
            except OSError:
                closed = True
                break
            time.sleep(0.1)
            if time.time() - started > 5:
                break
        if not closed:
            try:
                closed = slow.recv(100) == b''
            except OSError:
                closed = True
        self.assertTrue(closed)
        self.assertLess(time.time() - started, 5)
        # (a request said at once is answered as before, also after the time a head may take)
        time.sleep(0.8)
        self.assertEqual(self.rpc(port, 'tools/list')[0], 200)

    def test_a_body_over_the_limit_is_refused_without_being_read(self):
        port = self.start(self.make())   # (with the read timeout of 30 s: an answer within 3 s was not waited for)
        s = socket.create_connection(('127.0.0.1', port))
        self.addCleanup(s.close)
        s.settimeout(10)
        started = time.time()
        s.sendall(('POST /mcp HTTP/1.1\r\nHost: x\r\nAuthorization: Bearer %s\r\nContent-Type: application/json\r\n'
                   'Content-Length: %d\r\n\r\n' % (KEY, 50 * kit.MAX_BODY)).encode())
        got = b''
        while b'\r\n\r\n' not in got or not got.endswith(b'}'):
            chunk = s.recv(4096)
            if not chunk:
                break
            got += chunk
        self.assertLess(time.time() - started, 3)
        head, _, body = got.partition(b'\r\n\r\n')
        self.assertTrue(head.startswith(b'HTTP/1.0 413') or head.startswith(b'HTTP/1.1 413'), head)
        self.assertIn(b'Connection: close', head)
        self.assertEqual(json.loads(body), {'error': 'the body is over 1 MB'})

    def test_a_key_file_replaced_while_the_server_runs(self):
        folder = tempfile.mkdtemp(prefix='kit-key-')
        self.addCleanup(shutil.rmtree, folder, True)
        path = os.path.join(folder, 'app.env')
        with open(path, 'w') as f:
            f.write('STURNUS_APP_KEY=%s\n' % KEY)
        os.environ['STURNUS_APP_KEY_FILE'] = path
        port = self.start(self.make(key=None))
        self.assertEqual(self.rpc(port, 'tools/call', {'name': 'status'})[0], 200)
        # (as `amail app key --write` replaces it: a new file put in its place)
        with open(path + '.new', 'w') as f:
            f.write('STURNUS_APP_KEY=%s\n' % OTHER)
        os.replace(path + '.new', path)
        self.assertEqual(self.rpc(port, 'tools/call', {'name': 'status'})[0], 401)
        status, out = self.rpc(port, 'tools/call', {'name': 'status'}, key=OTHER)
        self.assertEqual((status, out['result']['structuredContent']), (200, {'up': 11, 'down': ['nas']}))


class Program(unittest.TestCase):
    """Programs of their own, in temporary folders: `serve`, and the example app with and without the kit."""

    def setUp(self):
        self.folder = tempfile.mkdtemp(prefix='kit-app-')
        self.addCleanup(shutil.rmtree, self.folder, True)

    def run_program(self, script, key=KEY, extra=None):
        """Start SCRIPT in the folder with a made-up environment; its address from the first line it prints."""
        env = {'PATH': os.environ.get('PATH', '/usr/bin:/bin'), 'HOME': self.folder, 'PORT': '0',
               'LANG': 'C.UTF-8', 'PYTHONIOENCODING': 'utf-8'}
        if key:
            env['STURNUS_APP_KEY'] = key
        env.update(extra or {})
        log = open(os.path.join(self.folder, 'out.log'), 'w+')
        self.addCleanup(log.close)
        proc = subprocess.Popen([sys.executable, '-E', '-s', script], cwd=self.folder, env=env, stdout=log,
                                stderr=subprocess.STDOUT)

        def end():   # (by its PID, as the machine's rules want)
            proc.terminate()
            try:
                proc.wait(5)
            except subprocess.TimeoutExpired:
                proc.kill()
                proc.wait(5)
        self.addCleanup(end)
        until = time.time() + 15
        while time.time() < until:
            log.seek(0)
            said = re.search(r'^\S+: http://127\.0\.0\.1:(\d+)/', log.read(), re.M)
            if said:
                return proc, int(said.group(1)), log
            if proc.poll() is not None:
                break
            time.sleep(0.05)
        log.seek(0)
        self.fail('the program did not say its address: ' + log.read())

    def request(self, port, method, path, body=b'', headers=None):
        conn = http.client.HTTPConnection('127.0.0.1', port, timeout=20)
        try:
            conn.request(method, path, body=body, headers=headers or {})
            r = conn.getresponse()
            return r.status, r.read()
        finally:
            conn.close()

    def rpc(self, port, method, params=None, key=KEY):
        body = json.dumps({'jsonrpc': '2.0', 'id': 7, 'method': method,
                           'params': dict(params or {}, _meta=META)}).encode()
        headers = {'Content-Type': 'application/json', 'MCP-Protocol-Version': '2026-07-28', 'Mcp-Method': method}
        if key:
            headers['Authorization'] = 'Bearer ' + key
        if method == 'tools/call':
            headers['Mcp-Name'] = params['name']
        status, out = self.request(port, 'POST', '/mcp', body, headers)
        return status, json.loads(out)

    def test_serve_runs_the_page_and_the_tools_and_logs_a_line_a_request(self):
        shutil.copy(KIT_FILE, self.folder)
        script = os.path.join(self.folder, 'app.py')
        with open(script, 'w', encoding='utf-8') as f:
            f.write('''import os
from sturnus_app import Tools

tools = Tools("demo", version="3")


@tools.reads
def echo(text: str) -> str:
    """Say TEXT back."""
    return text + " / " + os.environ.get("STURNUS_APP_KEY", "no key in the environment")


def page(handler):
    body = b"the page"
    handler.send_response(200)
    handler.send_header("Content-Type", "text/plain")
    handler.send_header("Content-Length", str(len(body)))
    handler.end_headers()
    handler.wfile.write(body)


tools.serve(page=page)
''')
        proc, port, log = self.run_program(script)
        self.assertEqual(self.request(port, 'GET', '/'), (200, b'the page'))
        status, out = self.rpc(port, 'tools/call', {'name': 'echo', 'arguments': {'text': 'WORD-OF-THE-BODY'}})
        self.assertEqual((status, out['result']['content'][0]['text']),
                         (200, 'WORD-OF-THE-BODY / no key in the environment'))
        self.assertEqual(self.rpc(port, 'tools/list', key=OTHER)[0], 401)
        self.assertEqual(self.request(port, 'GET', '/mcp')[0], 405)
        # (a line is written after its answer is sent: on a busy machine the program is not ended before it)
        until = time.time() + 10
        while time.time() < until:
            with open(os.path.join(self.folder, 'out.log'), encoding='utf-8') as f:
                if 'GET /mcp 405' in f.read():
                    break
            time.sleep(0.02)
        proc.terminate()
        proc.wait(5)
        log.seek(0)
        lines = log.read().splitlines()
        self.assertEqual([x for x in lines if x.split(' ')[0] in ('GET', 'POST')],
                         ['GET / 200', 'POST /mcp 200', 'POST /mcp 401', 'GET /mcp 405'], lines)
        text = '\n'.join(lines)
        for secret in (KEY, OTHER, 'WORD-OF-THE-BODY', 'Bearer', 'Authorization'):
            self.assertNotIn(secret, text)

    def target_server(self):
        """A small server of the test's own for the example to watch: /up answers, /down answers 503."""
        class Target(BaseHTTPRequestHandler):
            def do_GET(self):
                self.send_response(200 if self.path == '/up' else 503)
                self.send_header('Content-Length', '2')
                self.end_headers()
                self.wfile.write(b'ok')

            def log_message(self, *a):
                pass
        server = ThreadingHTTPServer(('127.0.0.1', 0), Target)
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        self.addCleanup(lambda: (server.shutdown(), server.server_close(), thread.join(5)))
        base = 'http://127.0.0.1:%d' % server.server_address[1]
        return base + '/up', base + '/down'

    def watch_folder(self, kit_beside):
        up, down = self.target_server()
        shutil.copy(os.path.join(WATCH, 'watch.py'), self.folder)
        with open(os.path.join(self.folder, 'targets.txt'), 'w') as f:
            f.write('# made up for the test\n%s\n%s\n' % (up, down))
        if kit_beside:
            shutil.copy(KIT_FILE, self.folder)
        return os.path.join(self.folder, 'watch.py'), up, down

    def test_the_example_offers_three_tools_with_the_kit_beside_it(self):
        script, up, down = self.watch_folder(kit_beside=True)
        proc, port, log = self.run_program(script, extra={'WATCH_EVERY': '3600'})
        status, out = self.rpc(port, 'tools/list')
        self.assertEqual(status, 200, out)
        kinds = {x['name']: x['annotations'] for x in out['result']['tools']}
        self.assertEqual(kinds, {'status': {'readOnlyHint': True},
                                 'look_now': {'readOnlyHint': False, 'destructiveHint': False},
                                 'forget': {'readOnlyHint': False, 'destructiveHint': True}})
        said = self.rpc(port, 'tools/call', {'name': 'look_now', 'arguments': {}})[1]['result']
        self.assertEqual(said['content'][0]['text'], '1 of 2 answer: no answer from ' + down)
        said = self.rpc(port, 'tools/call', {'name': 'look_now', 'arguments': {'only': up}})[1]['result']
        self.assertEqual((said['isError'], said['content'][0]['text']), (False, '1 of 1 answer'))
        said = self.rpc(port, 'tools/call', {'name': 'look_now', 'arguments': {'only': 'https://app.example/'}})[1]
        self.assertTrue(said['result']['isError'])
        self.assertEqual(said['result']['content'][0]['text'], 'not in targets.txt: https://app.example/')
        targets = self.rpc(port, 'tools/call', {'name': 'status', 'arguments': {}})[1]['result']['structuredContent']
        self.assertEqual(set(targets['targets']), {up, down})
        self.assertEqual((targets['targets'][up]['up'], targets['targets'][down]['up']), (True, False))
        said = self.rpc(port, 'tools/call', {'name': 'forget', 'arguments': {'address': down}})[1]['result']
        self.assertEqual(said['content'][0]['text'], 'forgot ' + down)
        targets = self.rpc(port, 'tools/call', {'name': 'status', 'arguments': {}})[1]['result']['structuredContent']
        self.assertEqual(set(targets['targets']), {up})
        said = self.rpc(port, 'tools/call', {'name': 'forget', 'arguments': {'address': down}})[1]['result']
        self.assertTrue(said['isError'])
        self.assertEqual(self.rpc(port, 'tools/list', key=None)[0], 401)
        status, page = self.request(port, 'GET', '/')
        self.assertEqual(status, 200)
        self.assertIn(b'<title>watch</title>', page)
        self.assertEqual(self.request(port, 'GET', '/mcp')[0], 405)
        self.assertEqual(self.request(port, 'POST', '/elsewhere', b'x')[0], 404)
        self.assertIsNone(proc.poll())

    def test_the_example_without_the_kit_is_its_page_alone(self):
        script, up, down = self.watch_folder(kit_beside=False)
        proc, port, log = self.run_program(script, extra={'WATCH_EVERY': '3600'})
        status, page = self.request(port, 'GET', '/')
        self.assertEqual(status, 200)
        self.assertIn(b'<title>watch</title>', page)
        status, _ = self.request(port, 'POST', '/mcp', b'{}', {'Content-Type': 'application/json',
                                                               'Authorization': 'Bearer ' + KEY})
        self.assertEqual(status, 404)
        self.assertIsNone(proc.poll())
        log.seek(0)
        self.assertNotIn('Traceback', log.read())


if __name__ == '__main__':
    unittest.main()
