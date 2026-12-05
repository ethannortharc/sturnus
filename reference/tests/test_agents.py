"""The agents a piece of work is handed to (agents.py): a job's tools and no others, by MCP to an agent's command line or
as functions to a model driven here; the agents' own tools always off. No real agent or model is started: a stand-in
`claude` that speaks MCP as Claude Code does, and a stand-in model address."""
import importlib.machinery
import importlib.util
import io
import json
import os
import stat
import sys
import tempfile
import threading
import unittest
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

HERE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


def load(name):
    loader = importlib.machinery.SourceFileLoader(name, os.path.join(HERE, name))
    m = importlib.util.module_from_spec(importlib.util.spec_from_loader(name, loader))
    loader.exec_module(m)
    return m


AG = load('agents.py')


def serve(handler):
    srv = ThreadingHTTPServer(('127.0.0.1', 0), handler)
    threading.Thread(target=srv.serve_forever, daemon=True).start()
    return srv


def deck_for(runs):
    """A deck that answers the two calls an agent's MCP server makes, for the jobs of RUNS, by their token."""
    class Deck(BaseHTTPRequestHandler):
        def do_POST(self):
            body = json.loads(self.rfile.read(int(self.headers.get('Content-Length') or 0)) or b'{}')
            tok = self.headers.get('X-Sturnus-Agent')
            if runs.tools(tok) is None or self.headers.get('X-Deck') != '1':
                self.send_response(403)
                self.end_headers()
                return
            out = {'ok': True, 'tools': [t.spec() for t in runs.tools(tok)]} if self.path == '/api/agent/tools' else dict(zip(('ok', 'text'), runs.call(tok, body.get('name'), body.get('args'))))
            data = json.dumps(out).encode()
            self.send_response(200)
            self.send_header('Content-Type', 'application/json')
            self.send_header('Content-Length', str(len(data)))
            self.end_headers()
            self.wfile.write(data)

        def log_message(self, *a):
            pass
    return serve(Deck)


def tools(seen):
    return [AG.Tool('matters', 'every matter', {}, (), lambda a: (seen.append(('matters', a)), 'm-1 | touhu | 一壶千年')[1]),
            AG.Tool('pages', 'where it can be seen', {'id': {'type': 'string'}}, ('id',), lambda a: (seen.append(('pages', a)), f"file:dist/index.html for {a.get('id')}")[1]),
            AG.Tool('broken', 'fails', {}, (), lambda a: 1 / 0)]


# (Claude Code as the bot's runner meets it: the arguments it is given, then an MCP client of the server named in them,
# which lists the tools, calls two, and answers with what it was told. Anything it was not given, it reports)
STANDIN_CLAUDE = r'''#!/usr/bin/env python3
import json, subprocess, sys
a = sys.argv[1:]
cfg = json.loads(a[a.index('--mcp-config') + 1])['mcpServers']['sturnus']
ok = ('--strict-mcp-config' in a and a[a.index('--setting-sources') + 1] == '' and '--tools=' in a
      and all(x.startswith('mcp__sturnus__') for x in a[a.index('--allowedTools') + 1].split(',')))
prompt = sys.stdin.read()
p = subprocess.Popen([cfg['command'], *cfg['args']], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, env={**__import__('os').environ, **cfg['env']})
def ask(i, method, params=None):
    p.stdin.write(json.dumps({'jsonrpc': '2.0', 'id': i, 'method': method, 'params': params or {}}) + '\n'); p.stdin.flush()
    return json.loads(p.stdout.readline())
ask(0, 'initialize', {'protocolVersion': '2025-11-25'})
p.stdin.write(json.dumps({'jsonrpc': '2.0', 'method': 'notifications/initialized'}) + '\n'); p.stdin.flush()
names = [t['name'] for t in ask(1, 'tools/list')['result']['tools']]
got = ask(2, 'tools/call', {'name': 'matters', 'arguments': {}})['result']
nope = ask(3, 'tools/call', {'name': 'shell', 'arguments': {'cmd': 'ls'}})['result']
p.stdin.close(); p.wait()
for e in [{'type': 'system', 'subtype': 'init', 'tools': ['mcp__sturnus__' + n for n in names]},
          {'type': 'assistant', 'message': {'content': [{'type': 'tool_use', 'name': 'mcp__sturnus__matters', 'input': {}}]}},
          {'type': 'result', 'subtype': 'success', 'result': json.dumps({'ok': ok, 'names': names, 'got': got['content'][0]['text'], 'nope': nope['isError'], 'asked': prompt})}]:
    print(json.dumps(e, ensure_ascii=False))
'''


class Jobs(unittest.TestCase):
    def test_a_token_is_for_its_jobs_tools_alone_and_runs_out(self):
        runs, seen = AG.Runs(), []
        tok = runs.open(AG.Job('p', tools(seen)[:2], steps=2))
        self.assertEqual([t.name for t in runs.tools(tok)], ['matters', 'pages'])
        self.assertIsNone(runs.tools('nope'))
        self.assertEqual(runs.call(tok, 'broken', {}), (False, "no tool 'broken' here"))
        self.assertEqual(runs.call(tok, 'pages', {'id': 'm-1'}), (True, 'file:dist/index.html for m-1'))
        self.assertEqual(runs.call(tok, 'matters', 'not args'), (True, 'm-1 | touhu | 一壶千年'))
        self.assertEqual(runs.call(tok, 'matters', {})[0], False)  # (its most calls made)
        steps = runs.close(tok)
        self.assertEqual([(s['tool'], s['args']) for s in steps], [('pages', {'id': 'm-1'}), ('matters', {})])
        self.assertIsNone(runs.tools(tok))  # (over: the token is good for nothing)

    def test_a_tool_that_fails_says_so(self):
        runs = AG.Runs()
        tok = runs.open(AG.Job('p', tools([])))
        ok, text = runs.call(tok, 'broken', {})
        self.assertTrue(ok)
        self.assertTrue(text.startswith('failed: ZeroDivisionError'))

    def test_the_agents_own_tools_are_off(self):
        job = AG.Job('p', tools([]), model='sonnet', steps=4)
        mcp = {'command': '/usr/bin/python3', 'args': ['agents.py', 'mcp'], 'env': {'STURNUS_AGENT_URL': 'http://127.0.0.1:1', 'STURNUS_AGENT_TOKEN': 't'}}
        a = AG.RUNNERS['claude'].argv(job, mcp)
        self.assertIn('--tools=', a)
        self.assertEqual(a[a.index('--setting-sources') + 1], '')
        self.assertIn('--strict-mcp-config', a)
        self.assertEqual(a[a.index('--allowedTools') + 1], 'mcp__sturnus__matters,mcp__sturnus__pages,mcp__sturnus__broken')
        self.assertEqual(json.loads(a[a.index('--mcp-config') + 1]), {'mcpServers': {'sturnus': mcp}})
        c = AG.RUNNERS['codex'].argv(job, mcp, '/tmp/out')
        for f in AG.Codex.OFF:
            self.assertIn(f, c[c.index('--disable'):])
        self.assertIn('--ignore-user-config', c)
        self.assertIn('--ignore-rules', c)
        self.assertIn('mcp_servers.sturnus.env={STURNUS_AGENT_URL = "http://127.0.0.1:1", STURNUS_AGENT_TOKEN = "t"}', c)
        self.assertEqual(c[-1], '-')  # (the prompt on its input, not among its arguments)

    def test_an_answer_is_not_taken_from_one_that_used_its_own_tools(self):
        line = lambda e: json.dumps(e)
        good = [line({'type': 'assistant', 'message': {'content': [{'type': 'tool_use', 'name': 'mcp__sturnus__matters'}]}}), line({'type': 'result', 'result': '{"kind": "idea"}'})]
        self.assertEqual(AG.ClaudeCode.result(good), ('{"kind": "idea"}', None))
        bad = [line({'type': 'assistant', 'message': {'content': [{'type': 'tool_use', 'name': 'Bash'}]}}), line({'type': 'result', 'result': 'x'})]
        self.assertEqual(AG.ClaudeCode.result(bad), ('x', 'Bash'))
        self.assertIsNone(AG.Codex.strayed([line({'item': {'type': 'mcp_tool_call', 'server': 'sturnus'}}), line({'item': {'type': 'agent_message'}}), 'not json']))
        self.assertEqual(AG.Codex.strayed([line({'item': {'type': 'command_execution', 'command': 'cat x'}})]), 'command_execution')
        self.assertEqual(AG.Codex.strayed([line({'item': {'type': 'mcp_tool_call', 'server': 'github'}})]), 'mcp:github')


class Mcp(unittest.TestCase):
    def test_the_mcp_server_hands_over_the_jobs_tools_and_each_call(self):
        runs, seen = AG.Runs(), []
        tok = runs.open(AG.Job('p', tools(seen)[:2]))
        srv = deck_for(runs)
        self.addCleanup(lambda: (srv.shutdown(), srv.server_close()))
        url = f'http://127.0.0.1:{srv.server_address[1]}'
        msgs = [{'jsonrpc': '2.0', 'id': 1, 'method': 'initialize', 'params': {'protocolVersion': '2025-11-25'}},
                {'jsonrpc': '2.0', 'method': 'notifications/initialized'}, 'not json',
                {'jsonrpc': '2.0', 'id': 'server-discover-probe-1', 'method': 'server/discover'},
                {'jsonrpc': '2.0', 'id': 2, 'method': 'tools/list'},
                {'jsonrpc': '2.0', 'id': 3, 'method': 'tools/call', 'params': {'name': 'pages', 'arguments': {'id': 'm-1'}}},
                {'jsonrpc': '2.0', 'id': 4, 'method': 'ping'}]
        out = io.StringIO()
        AG.mcp_serve(url, tok, io.StringIO('\n'.join(m if isinstance(m, str) else json.dumps(m) for m in msgs) + '\n'), out)
        got = {r['id']: r for r in map(json.loads, out.getvalue().splitlines())}
        self.assertEqual(got[1]['result']['protocolVersion'], '2025-11-25')
        self.assertEqual(got['server-discover-probe-1']['error']['code'], -32601)
        self.assertEqual([t['name'] for t in got[2]['result']['tools']], ['matters', 'pages'])
        self.assertEqual(got[2]['result']['tools'][1]['inputSchema'], {'type': 'object', 'properties': {'id': {'type': 'string'}}, 'additionalProperties': False, 'required': ['id']})
        self.assertEqual(got[3]['result'], {'content': [{'type': 'text', 'text': 'file:dist/index.html for m-1'}], 'isError': False})
        self.assertEqual(got[4]['result'], {})
        self.assertEqual(seen, [('pages', {'id': 'm-1'})])
        # (with a token that is no job's, nothing is listed and every call is refused)
        out = io.StringIO()
        AG.mcp_serve(url, 'nope', io.StringIO(json.dumps({'jsonrpc': '2.0', 'id': 5, 'method': 'tools/call', 'params': {'name': 'matters'}}) + '\n'), out)
        self.assertTrue(json.loads(out.getvalue())['result']['isError'])

    def test_claude_code_is_given_the_tools_by_mcp_and_nothing_else(self):
        bin_ = tempfile.mkdtemp(prefix='sturnus-standin-')
        with open(f'{bin_}/claude', 'w') as f:
            f.write(STANDIN_CLAUDE.replace('#!/usr/bin/env python3', '#!' + sys.executable))
        os.chmod(f'{bin_}/claude', stat.S_IRWXU)
        was = os.environ['PATH']
        os.environ['PATH'] = bin_ + os.pathsep + was
        self.addCleanup(os.environ.__setitem__, 'PATH', was)
        runs, seen = AG.Runs(), []
        srv = deck_for(runs)
        self.addCleanup(lambda: (srv.shutdown(), srv.server_close()))
        text, steps = AG.run('claude', AG.Job('find the game', tools(seen)[:2], timeout=60), runs, f'http://127.0.0.1:{srv.server_address[1]}',
                             os.path.join(HERE, 'agents.py'), tempfile.mkdtemp(prefix='sturnus-cwd-'))
        got = json.loads(text)
        self.assertTrue(got['ok'], 'Claude Code was given its own tools, settings or MCP servers')
        self.assertEqual(got['names'], ['matters', 'pages'])
        self.assertEqual(got['got'], 'm-1 | touhu | 一壶千年')
        self.assertTrue(got['nope'])  # (a tool the job does not have: refused)
        self.assertEqual(got['asked'], 'find the game')
        self.assertEqual([s['tool'] for s in steps], ['matters'])
        self.assertIsNone(runs.tools(next(iter(runs.runs), None)))  # (the job's token is gone with it)


class ModelHere(unittest.TestCase):
    def test_a_model_behind_an_address_is_driven_with_the_tools_as_functions(self):
        asked = []

        class Model(BaseHTTPRequestHandler):
            def do_POST(self):
                body = json.loads(self.rfile.read(int(self.headers.get('Content-Length') or 0)))
                asked.append(body)
                msg = ({'role': 'assistant', 'content': '', 'tool_calls': [{'id': 'c1', 'type': 'function', 'function': {'name': 'pages', 'arguments': '{"id": "m-1"}'}}]}
                       if len(asked) == 1 else {'role': 'assistant', 'content': '{"kind": "show"}'})
                data = json.dumps({'choices': [{'message': msg}]}).encode()
                self.send_response(200)
                self.send_header('Content-Length', str(len(data)))
                self.end_headers()
                self.wfile.write(data)

            def log_message(self, *a):
                pass
        srv = serve(Model)
        self.addCleanup(lambda: (srv.shutdown(), srv.server_close()))
        runs, seen = AG.Runs(), []
        text, steps = AG.run('api', AG.Job('p', tools(seen)[:2], model='m', key='k', url=f'http://127.0.0.1:{srv.server_address[1]}/v1'), runs, '', '', '')
        self.assertEqual(text, '{"kind": "show"}')
        self.assertEqual([t['function']['name'] for t in asked[0]['tools']], ['matters', 'pages'])
        self.assertEqual(asked[1]['messages'][-1], {'role': 'tool', 'tool_call_id': 'c1', 'content': 'file:dist/index.html for m-1'})
        self.assertEqual([(s['tool'], s['args']) for s in steps], [('pages', {'id': 'm-1'})])


if __name__ == '__main__':
    unittest.main()
