"""The bot's agent over HTTP: the tools an agent at a job of the deck's may ask for, let in by that job's token alone,
and the whole way in the real deck, from words at the line to what the agent looked at kept. (The Python's own
`OverHttp.test_an_agents_calls_need_a_job_of_the_decks` and
`OverHttp.test_the_bot_s_agent_is_given_the_deck_s_tools_through_the_deck_s_own_gate`, held to both programs.)

The bot's agent is a stand-in named `claude`, first on the deck's PATH, that speaks MCP as Claude Code does: it starts
the server it is given (the Python's `agents.py mcp`, or this program's `sturnus agent-mcp`), lists the tools, calls
`matters`, and answers with what it saw. No model is asked: every other role's model is an address nothing listens on."""
import os
import sys
import urllib.error
import urllib.request

from .harness import DeckCase

# (the Python's BOT_STANDIN, tests/test_app.py, as it is)
BOT_STANDIN = r'''
import json, os, subprocess, sys
a = sys.argv[1:]
cfg = json.loads(a[a.index('--mcp-config') + 1])['mcpServers']['sturnus']
said = sys.stdin.read()
if 'what did I say this week' not in said:  # (any other words: an agent that cannot be reached, so they are judged once as before)
    sys.stderr.write('Not logged in'); sys.exit(1)
p = subprocess.Popen([cfg['command'], *cfg['args']], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, env={**os.environ, **cfg['env']})
def ask(i, method, params=None):
    p.stdin.write(json.dumps({'jsonrpc': '2.0', 'id': i, 'method': method, 'params': params or {}}) + '\n'); p.stdin.flush()
    return json.loads(p.stdout.readline())
ask(0, 'initialize', {'protocolVersion': '2025-11-25'})
names = [t['name'] for t in ask(1, 'tools/list')['result']['tools']]
got = ask(2, 'tools/call', {'name': 'matters', 'arguments': {}})['result']
p.stdin.close(); p.wait()
note = 'tools: ' + ','.join(names) + ' | ' + got['content'][0]['text'].splitlines()[0][:40] + ' | err: ' + str(got['isError'])
print(json.dumps({'type': 'assistant', 'message': {'content': [{'type': 'tool_use', 'name': 'mcp__sturnus__matters', 'input': {}}]}}))
print(json.dumps({'type': 'result', 'subtype': 'success', 'result': json.dumps({'kind': 'show', 'card': 'said', 'why': 'w', 'note': note})}))
'''


class TheBotOverHttp(DeckCase):
    CONFIG = {'models': {**{r: {'source': 'api', 'url': 'http://127.0.0.1:9/v1', 'model': 'none'} for r in ('summary', 'assist', 'report')},
                         'bot': {'source': 'claude', 'model': 'haiku'}}}

    @classmethod
    def seed(cls, home):
        # (the bot's agent, over the home's stand-in that only notes it was asked)
        with open(f'{home.dir}/bin/claude', 'w') as f:
            f.write('#!' + sys.executable + BOT_STANDIN)
        os.chmod(f'{home.dir}/bin/claude', 0o755)

    def test_an_agents_calls_need_a_job_of_the_decks(self):
        """The tools an agent at a job of the deck's may ask for are let in by that job's token alone: none, or one that
        is no job's, is refused, whatever else the request carries (a paired phone's key included)."""
        out = self.home.sturnus('pair').stdout
        code = next(l.split()[1] for l in out.splitlines() if l.startswith('code:'))
        status, j, _ = self.deck.request('POST', '/api/app/pair', {'code': code, 'device': 'x'}, cookie='')
        self.assertEqual((status, j.get('ok')), (200, True), j)
        key = j['key']
        for tok in (None, 'not-a-job', ''):
            for path in ('/api/agent/tools', '/api/agent/call'):
                for more in ({}, {'Authorization': f'Bearer {key}'}):
                    h = {**({'X-Sturnus-Agent': tok} if tok is not None else {}), **more}
                    status, j, _ = self.deck.request('POST', path, {'name': 'matters', 'args': {}}, cookie='', headers=h)
                    self.assertEqual(status, 403, (path, tok, more, j))
                # (signed in as the page is: still not a job's)
                status, _, _ = self.deck.request('POST', path, {'name': 'matters', 'args': {}}, headers={'X-Sturnus-Agent': tok} if tok is not None else {})
                self.assertEqual(status, 403, (path, tok))

    def test_the_bot_s_agent_is_given_the_deck_s_tools_through_the_deck_s_own_gate(self):
        """The whole way, in the real deck: words at the line, the agent started with the MCP server of this job, that
        server let in by the job's token from this machine, the tools answered, the judging acted on, what it looked at
        kept."""
        j = self.deck.post('/api/matter', {'do': 'tell', 'text': 'what did I say this week'}, timeout=60)
        self.assertTrue(j['ok'], j)
        self.assertEqual((j['kind'], j['card']), ('show', 'said'))
        self.assertEqual(j['note'], 'tools: matters,matter,pages,sessions,search,remembered | id | name | folder | how it stands | las | err: False')
        today = self.deck.get('/api/desk')['today']
        shown = next(w for w in today if w.get('show'))
        self.assertEqual(shown['looked']['steps'], [{'tool': 'matters', 'arg': ''}])
        # (words the agent cannot be reached for: judged once, as before there was a bot, and the person told why)
        j = self.deck.post('/api/matter', {'do': 'tell', 'text': 'maybe a dark mode'}, timeout=60)
        self.assertTrue(j['ok'], j)
        self.deck.until(lambda: any('Not logged in' in str(e) for e in self.deck.get('/api/state').get('events') or []),
                        'the person was not told the bot could not look first')

    def test_a_model_is_tried_from_the_settings_page(self):
        """The action models_test: for the bot's role an agent is run with the deck's tools (here the stand-in, which
        answers no such words: the reason is said); a source whose own tools cannot be taken away, and a role that is
        none, are refused by what the page sent."""
        j = self.deck.post('/api/models_test', {'role': 'bot', 'source': 'claude', 'model': 'haiku'}, timeout=60)
        self.assertEqual(j, {'ok': False, 'msg': '没调通：Not logged in'})
        j = self.deck.post('/api/models_test', {'role': 'bot', 'source': 'claude', 'model': 'haiku'}, headers={'X-Lang': 'en'}, timeout=60)
        self.assertEqual(j, {'ok': False, 'msg': 'Did not work: Not logged in'})
        j = self.deck.post('/api/models_test', {'role': 'bot', 'source': 'pi'})
        self.assertEqual(j, {'ok': False, 'msg': 'pi 自带的工具关不掉，不能给它只用 Sturnus 的工具：选 Claude Code、Codex、OpenAI 兼容接口'})
        j = self.deck.post('/api/models_test', {'role': 'nonsense'})
        self.assertEqual(j, {'ok': False, 'msg': '不认识的模型用途'})
