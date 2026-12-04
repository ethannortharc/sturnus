"""The agents Sturnus can hand a piece of work to, behind one way of asking.

A piece of work (a Job) is a prompt, the tools the agent may use for it, a model and a time limit. A runner is one way
of getting an agent to do it: Claude Code's command line, Codex's, or a model behind an OpenAI-compatible address
driven here. Every runner is given the deck's tools and none of its own: no shell, no files, no web, none of the
person's settings, hooks, skills or MCP servers. Tools are the deck's to define and to carry out (a Tool: name, what it
is for, what it takes, and the function that answers it); a runner only hands them over, by MCP to an agent's command
line (`python3 agents.py mcp`, a small server that asks the deck for each call) or as functions to a model it drives.

Another agent is added as another runner: a class with `run(job)`, put in RUNNERS. Nothing here knows what the deck's
tools are for, or what the work is; nothing here needs more than Python's own library."""

import json
import os
import subprocess
import sys
import threading
import time
import urllib.request

OUT_MAX = 12000  # (characters of one tool's answer)


class Tool:
    """One thing an agent may ask the deck: NAME, what it is for (ABOUT, as the agent is told), what it takes (PARAMS: a
    JSON Schema's properties; REQUIRED: the names it cannot do without), and RUN(args) -> text."""

    def __init__(self, name, about, params=None, required=(), run=None):
        self.name, self.about, self.params, self.required, self.run = name, about, params or {}, list(required), run

    def schema(self):
        return {'type': 'object', 'properties': self.params, 'additionalProperties': False, **({'required': self.required} if self.required else {})}

    def spec(self):
        return {'name': self.name, 'description': self.about, 'inputSchema': self.schema()}


class Job:
    """A piece of work for an agent: PROMPT; TOOLS (a list of Tool); MODEL (the runner's own name for it, or '' for its
    default); TIMEOUT in seconds; STEPS, the most tool calls it may make; KEY and URL for a model behind an address."""

    def __init__(self, prompt, tools=(), model='', timeout=150, steps=10, key='', url=''):
        self.prompt, self.tools, self.model, self.timeout, self.steps, self.key, self.url = prompt, list(tools), model, timeout, steps, key, url


class Runs:
    """The jobs under way: a token each, which lets that job's tools, and no others, be asked of the deck while it runs;
    and every call made, with what it was asked and what it answered. A token is good for one job and a few minutes."""

    def __init__(self, life=300):
        self.life, self.runs, self.lock = life, {}, threading.Lock()

    def open(self, job):
        tok = os.urandom(18).hex()
        with self.lock:
            now = time.time()
            for k in [k for k, v in self.runs.items() if now - v['at'] > self.life]:
                self.runs.pop(k, None)
            self.runs[tok] = {'at': now, 'tools': {t.name: t for t in job.tools}, 'most': job.steps, 'steps': []}
        return tok

    def tools(self, tok):
        with self.lock:
            r = self.runs.get(str(tok or ''))
            return list(r['tools'].values()) if r and time.time() - r['at'] <= self.life else None

    def call(self, tok, name, args):
        """A call of a job's tool: (whether it was its to make, the answer). Past the job's most, it is refused."""
        with self.lock:
            r = self.runs.get(str(tok or ''))
            if not r or time.time() - r['at'] > self.life:
                return False, 'this job is over'
            t = r['tools'].get(str(name or ''))
            if not t:
                return False, f'no tool {name!r} here'
            if len(r['steps']) >= r['most']:
                return False, 'no more calls: answer with what you have'
            step = {'tool': t.name, 'args': args if isinstance(args, dict) else {}, 'at': time.time(), 'out': ''}
            r['steps'].append(step)
        try:
            out = str(t.run(step['args']) or '')
        except Exception as e:  # (a tool that failed says so to the agent, which may try another way)
            out = f'failed: {type(e).__name__}: {e}'[:300]
        step['out'] = out[:OUT_MAX]
        return True, step['out']

    def close(self, tok):
        with self.lock:
            r = self.runs.pop(str(tok or ''), None)
        return (r or {}).get('steps') or []


def plain_env(more=None):
    """The environment an agent's command line is started with: this one, less what would bill it to a key or let
    amail's hooks take it for a session."""
    env = {k: v for k, v in os.environ.items() if k not in ('ANTHROPIC_API_KEY', 'ANTHROPIC_BASE_URL', 'OPENAI_API_KEY', 'OPENAI_BASE_URL')}
    return {**env, 'AMAIL_SKIP': '1', **(more or {})}


def run_cli(argv, text, env, cwd, timeout):
    """An agent's command line run to its end, the prompt on its input: its output lines. One that takes longer than
    TIMEOUT is stopped, with all it started."""
    p = subprocess.Popen(argv, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, cwd=cwd, env=env, start_new_session=True)
    try:
        out, err = p.communicate(text, timeout=timeout)
    except subprocess.TimeoutExpired:
        try:
            os.killpg(p.pid, 15)
        except OSError:
            pass
        p.communicate()
        raise RuntimeError(f'took longer than {timeout} s')
    if p.returncode != 0 and not out.strip():
        raise RuntimeError(' '.join((err or '').split())[-240:] or f'exit {p.returncode}')
    return out.splitlines()


def events(lines):
    for line in lines:
        try:
            e = json.loads(line)
        except ValueError:
            continue
        if isinstance(e, dict):
            yield e


class Runner:
    """One way of getting an agent to do a job. ID is what the settings keep; NAME is shown; VIA says how it is given
    tools ('mcp' or 'functions')."""
    id, name, via = '', '', 'mcp'

    def run(self, job, mcp, env, cwd):
        """The agent's last answer, as text. MCP: the server that hands it the job's tools ({command, args, env}); ENV and
        CWD: what its command line is started with. Raises when it did not answer, or did something it was not given."""
        raise NotImplementedError


class ClaudeCode(Runner):
    id, name = 'claude', 'Claude Code'

    def argv(self, job, mcp):
        return ['claude', '-p', '--model', job.model or 'sonnet', '--no-session-persistence', '--mcp-config', json.dumps({'mcpServers': {'sturnus': mcp}}),
                '--strict-mcp-config', '--setting-sources', '', '--disable-slash-commands', '--tools=',
                '--allowedTools', ','.join(f'mcp__sturnus__{t.name}' for t in job.tools) or 'none', '--max-turns', str(job.steps + 2),
                '--output-format', 'stream-json', '--verbose']

    @staticmethod
    def result(lines):
        """The answer at the end of its stream, and the first tool it used that was not the deck's: (text, that or None)."""
        text, strayed = '', None
        for e in events(lines):
            if e.get('type') == 'assistant':
                for c in (e.get('message') or {}).get('content') or []:
                    if isinstance(c, dict) and c.get('type') == 'tool_use' and not str(c.get('name') or '').startswith('mcp__sturnus__'):
                        strayed = strayed or str(c.get('name'))
            if e.get('type') == 'result':
                text = e.get('result') if isinstance(e.get('result'), str) else ''
        return text, strayed

    def run(self, job, mcp, env, cwd):
        text, strayed = self.result(run_cli(self.argv(job, mcp), job.prompt, env, cwd, job.timeout))
        if strayed:
            raise RuntimeError(f'it used a tool of its own ({strayed}): its answer was not taken')
        if not text.strip():
            raise RuntimeError('no answer')
        return text


class Codex(Runner):
    id, name = 'codex', 'Codex'
    OFF = ('shell_tool', 'apps', 'plugins', 'hooks', 'browser_use', 'computer_use', 'skill_search')  # (its own tools, as `codex features list` names them)

    def argv(self, job, mcp, out):
        toml = lambda v: json.dumps(v, ensure_ascii=False)  # (a JSON string, or list of strings, is a TOML one too)
        env = '{' + ', '.join(f'{k} = {toml(v)}' for k, v in (mcp.get('env') or {}).items()) + '}'
        argv = ['codex', 'exec', '--ephemeral', '--skip-git-repo-check', '-s', 'read-only', '--ignore-user-config', '--ignore-rules', '--color', 'never']
        for f in self.OFF:
            argv += ['--disable', f]
        argv += ['-c', f'mcp_servers.sturnus.command={toml(mcp["command"])}', '-c', f'mcp_servers.sturnus.args={toml(mcp["args"])}',
                 '-c', f'mcp_servers.sturnus.env={env}', '--json', '-o', out]
        return argv + (['-m', job.model] if job.model else []) + ['-']

    @staticmethod
    def strayed(lines):
        """The first thing it did that was not thinking, talking or calling the deck's tools, or None."""
        for e in events(lines):
            item = e.get('item')
            if not isinstance(item, dict):
                continue
            if item.get('type') not in (None, 'agent_message', 'reasoning', 'error', 'mcp_tool_call', 'todo_list'):
                return str(item.get('type'))
            if item.get('type') == 'mcp_tool_call' and item.get('server') not in (None, 'sturnus'):
                return 'mcp:' + str(item.get('server'))
        return None

    def run(self, job, mcp, env, cwd):
        out = os.path.join(cwd, f'codex-{os.getpid()}-{threading.get_ident()}.txt')
        try:
            lines = run_cli(self.argv(job, mcp, out), job.prompt, env, cwd, job.timeout)
            strayed = self.strayed(lines)
            if strayed:
                raise RuntimeError(f'it did something of its own ({strayed}): its answer was not taken')
            try:
                with open(out, encoding='utf-8') as f:
                    text = f.read()
            except OSError:
                text = ''
        finally:
            try:
                os.remove(out)
            except OSError:
                pass
        if not text.strip():
            raise RuntimeError('no answer')
        return text


class OpenAICompatible(Runner):
    """A model behind an OpenAI-compatible address, driven here: given the job's tools as functions, each call it makes
    is answered by the deck, until it answers in words or its calls run out."""
    id, name, via = 'api', 'API', 'functions'

    def run(self, job, call, env=None, cwd=None):
        url = str(job.url or '').rstrip('/') + '/chat/completions'
        fns = [{'type': 'function', 'function': {'name': t.name, 'description': t.about, 'parameters': t.schema()}} for t in job.tools]
        msgs, end = [{'role': 'user', 'content': job.prompt}], time.time() + job.timeout
        for i in range(job.steps + 1):
            body = {'model': job.model, 'messages': msgs, 'temperature': 0.2, **({'tools': fns, 'tool_choice': 'auto'} if fns and i < job.steps else {})}
            req = urllib.request.Request(url, method='POST', data=json.dumps(body).encode(),
                                         headers={'Content-Type': 'application/json', **({'Authorization': f'Bearer {job.key}'} if job.key else {})})
            with urllib.request.urlopen(req, timeout=max(5, end - time.time())) as r:
                msg = json.loads(r.read())['choices'][0]['message']
            calls = msg.get('tool_calls') or []
            if not calls:
                return msg.get('content') or ''
            msgs.append({'role': 'assistant', 'content': msg.get('content') or '', 'tool_calls': calls})
            for c in calls:
                f = c.get('function') or {}
                try:
                    args = json.loads(f.get('arguments') or '{}')
                except ValueError:
                    args = {}
                msgs.append({'role': 'tool', 'tool_call_id': c.get('id'), 'content': call(str(f.get('name') or ''), args if isinstance(args, dict) else {})})
            if time.time() > end:
                break
        raise RuntimeError('no answer after its calls')


RUNNERS = {r.id: r for r in (ClaudeCode(), Codex(), OpenAICompatible())}


def run(runner, job, runs, url, here, cwd, env_more=None):
    """JOB done by the agent RUNNER ('claude', 'codex', 'api'): (its answer, the calls it made). Its tools are asked of
    the deck at URL (an agent's command line) or of RUNS directly (a model driven here); HERE is this file's path, for
    the MCP server an agent's command line starts."""
    r = RUNNERS.get(runner)
    if not r:
        raise RuntimeError(f'no agent {runner!r}')
    tok = runs.open(job)
    try:
        if r.via == 'functions':
            text = r.run(job, lambda name, args: runs.call(tok, name, args)[1])
        else:
            mcp = {'command': sys.executable, 'args': [here, 'mcp'], 'env': {'STURNUS_AGENT_URL': url, 'STURNUS_AGENT_TOKEN': tok}}
            text = r.run(job, mcp, plain_env(env_more), cwd)
    finally:
        steps = runs.close(tok)
    return text, steps


# ---------- the MCP server an agent's command line starts: the job's tools, each call asked of the deck ----------

def ask_deck(url, token, what, body):
    req = urllib.request.Request(url.rstrip('/') + '/api/agent/' + what, method='POST', data=json.dumps(body).encode(),
                                 headers={'Content-Type': 'application/json', 'X-Deck': '1', 'X-Sturnus-Agent': token})
    with urllib.request.urlopen(req, timeout=90) as r:
        return json.loads(r.read())


def mcp_serve(url, token, rd=None, wr=None):
    """A job's tools, to an agent that speaks MCP over its standard input and output: which they are and each call are
    asked of the deck at URL with the job's TOKEN. Ends with its input."""
    rd, wr = rd or sys.stdin, wr or sys.stdout

    def send(o):
        wr.write(json.dumps(o, ensure_ascii=False) + '\n')
        wr.flush()

    for line in rd:
        try:
            m = json.loads(line)
        except ValueError:
            continue
        if not isinstance(m, dict) or 'id' not in m:
            continue  # (a notice: nothing to answer)
        mid, method, params = m['id'], m.get('method'), m.get('params') if isinstance(m.get('params'), dict) else {}
        if method == 'initialize':
            send({'jsonrpc': '2.0', 'id': mid, 'result': {'protocolVersion': params.get('protocolVersion') or '2025-06-18', 'capabilities': {'tools': {}},
                                                           'serverInfo': {'name': 'sturnus', 'version': '1'}}})
        elif method == 'ping':
            send({'jsonrpc': '2.0', 'id': mid, 'result': {}})
        elif method == 'tools/list':
            try:
                tools = ask_deck(url, token, 'tools', {}).get('tools') or []
            except Exception:
                tools = []
            send({'jsonrpc': '2.0', 'id': mid, 'result': {'tools': tools}})
        elif method == 'tools/call':
            name, args = str(params.get('name') or ''), params.get('arguments') if isinstance(params.get('arguments'), dict) else {}
            try:
                j = ask_deck(url, token, 'call', {'name': name, 'args': args})
                text, bad = str(j.get('text') or ''), not j.get('ok')
            except Exception as e:
                text, bad = f'the deck did not answer: {type(e).__name__}', True
            send({'jsonrpc': '2.0', 'id': mid, 'result': {'content': [{'type': 'text', 'text': text[:OUT_MAX]}], 'isError': bad}})
        else:
            send({'jsonrpc': '2.0', 'id': mid, 'error': {'code': -32601, 'message': 'no such method'}})


if __name__ == '__main__' and sys.argv[1:2] == ['mcp']:
    mcp_serve(os.environ.get('STURNUS_AGENT_URL') or '', os.environ.get('STURNUS_AGENT_TOKEN') or '')
