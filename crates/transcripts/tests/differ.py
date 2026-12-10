#!/usr/bin/env python3
"""The differential test of crates/transcripts: made-up conversation files of each agent (Claude Code with its
sub-agents, a Codex thread family, a Cursor transcript and chat stores; half-written lines, pictures, tool calls, text
that is no UTF-8, a file of megabytes), read through the Python (`sturnus` loaded as a module, its environment pointed
at a temporary folder, as tests/test_app.py does) and through the Rust (the `probe` example), and the results compared
as JSON: values, their types, the order of keys.

    python3 crates/transcripts/tests/differ.py [--keep]

Every call is made under several time zones and in both languages. Exit status 0 when the two agree on all of them.
--keep leaves the temporary folder (its path is printed)."""
import base64
import calendar
import datetime
import hashlib
import importlib.machinery
import importlib.util
import json
import os
import shutil
import sqlite3
import subprocess
import sys
import tempfile
import time
import zoneinfo

TESTS = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.dirname(os.path.dirname(os.path.dirname(TESTS)))
REFERENCE = os.path.join(REPO, 'reference')  # (the Python program and its tests)
ZONES = ('America/Los_Angeles', 'Asia/Shanghai', 'Australia/Sydney', 'Europe/Dublin', 'UTC')

J = json.dumps
C = lambda d: json.dumps(d, separators=(',', ':'))  # (as Claude Code writes its lines: no spaces)
U = lambda d: json.dumps(d, ensure_ascii=False)
L1 = lambda b: b.decode('latin1')  # (bytes travel as text, one character per byte)


# ---------- the Python side ----------

def fixed(S):
    """fixed in 0.45.1: where the Rust now does what the Python did wrong (each held by the Rust's own tests,
    crates/transcripts/tests/fixed_in_0451.rs), the Python's function is replaced by one that does what the Rust does,
    and what calls it follows (first_ask and the lists of conversations call opening, subagents_of calls first_time,
    last_said calls transcript_items): the rest is compared as strictly as before."""
    was_opening, was_items = S.opening, S.transcript_items

    def opening(path, budget=2500):
        # (fixed in 0.45.1: a line is what ends with '\n', and only a last one not ended is left out; the Python cut
        # with splitlines()[:-1])
        if path.endswith('/store.db'):
            return was_opening(path, budget)
        try:
            with open(path, 'rb') as f:
                lines = f.read(600000).decode('utf-8', 'replace').split('\n')[:-1]
        except OSError:
            return []
        if '/.cursor/projects/' in path:
            lines = S.cursor_lines(lines)
        out, n = [], 0
        for who, t in S.items_of(lines):
            if who != '用户' or t.lstrip().startswith('<'):
                continue
            line = f'用户: {t[:900]}'
            if n + len(line) > budget or len(out) == 6:
                break
            out.append(line)
            n += len(line)
        return out

    def first_time(path):
        # (fixed in 0.45.1: the timestamp read as UTC, as stamp reads it; the Python read it as local time and took off
        # time.timezone)
        try:
            with open(path, 'rb') as f:
                for _ in range(20):
                    line = f.readline(400000)
                    if not line:
                        return None
                    try:
                        ts = json.loads(line).get('timestamp')
                        if ts:
                            return float(calendar.timegm(time.strptime(ts[:19], '%Y-%m-%dT%H:%M:%S')))
                    except Exception:
                        continue
        except Exception:
            return None

    S.opening, S.first_time = opening, first_time
    S.transcript_items = lambda path, limit=120: was_items(path, limit) if limit else []  # (fixed in 0.45.1: a count of 0 is none)
    # (put right after 0.48.0: a message's words are kept whole; the Python kept their first 4,000 characters. Its own
    # line_items, made again without the four cuts, in the module's place: transcript_items and said_of call it there)
    import inspect
    src = inspect.getsource(S.line_items)
    assert src.count('[:4000]') == 4, 'the Python\'s line_items is not the one this levels'
    exec(compile(src.replace('[:4000]', ''), S.__file__, 'exec'), S.__dict__)


def python_side():
    sys.path.insert(0, os.path.join(REFERENCE, 'tests'))
    import standin  # noqa: F401  (no test starts the real Zellij, nor an agent)
    loader = importlib.machinery.SourceFileLoader('sturnus', os.path.join(REFERENCE, 'sturnus'))
    S = importlib.util.module_from_spec(importlib.util.spec_from_loader('sturnus', loader))
    loader.exec_module(S)
    fixed(S)
    req = json.load(sys.stdin)
    S._REQ.lang = req['lang']

    def keeper(how, kept):
        if how is None:
            return None

        def keep(name, b):
            kept.append([name, len(b), L1(b[:16])])
            if how == 'err':
                raise OSError('full')
            return how == 'yes'
        return keep

    def one(f, a):
        if f == 'subagents_of':
            return S.subagents_of(a['s'])
        if f == 'transcript_cwd':
            return S.transcript_cwd(a['path'])
        if f == 'codex_fileless':
            return S.codex_fileless(a['s'], lambda s: a['file'])
        if f == 'codex_family':
            rows = a['rows']
            subs = S.codex_family(rows, lambda r: a['metas'][r['name']])
            return {'rows': rows, 'subs': [next(i for i, r in enumerate(rows) if r is s) for s in subs]}
        if f == 'codex_launch_thread':
            r = S.codex_launch_thread(a['start'], a['cwd'])
            return list(r) if r else None
        if f == 'cursor_chat':
            was = S.A.proc_files
            S.A.proc_files = lambda pid: a['files']
            try:
                return S.cursor_chat(a['pid'])
            finally:
                S.A.proc_files = was
        if f == 'pics_out':
            line, spots = S.pics_out(a['line'].encode('latin1'), a['base'])
            return [L1(line), [[o, l, L1(d)] for o, l, d in spots]]
        if f == 'pic_kind':
            return S.pic_kind(a['head'].encode('latin1'))
        if f == 'pic_seen':
            kept = []
            o, l, d = a['spot']
            return {'pic': S.pic_seen((o, l, d.encode('latin1')), a['path'], keeper(a['keep'], kept)), 'kept': kept}
        if f == 'said_of':
            kept = []
            return {'items': S.said_of(a['data'].encode('latin1'), a['path'], a['at'], keeper(a['keep'], kept)), 'kept': kept}
        if f == 'claude_head':
            try:
                return S.claude_head(a['path'])
            except OSError:
                return {'error': 'OSError'}
        if f in ('claude_convs', 'codex_convs'):
            known = {tuple(k) for k in a['known']}
            try:
                return getattr(S, f)(known)
            except Exception:
                if a.get('healed') is None:
                    return {'error': 'raised'}
            # fixed in 0.45.1: the Python raises out of the whole list of Codex threads on one odd line of its index; it
            # is asked again with that line taken away (HEALED: the index without it), and the Rust's answer must be
            # what it gives then. The index is put back before the Rust is asked
            index = os.path.expanduser('~/.codex/session_index.jsonl')
            with open(index, 'rb') as h:
                was = h.read()
            try:
                with open(index, 'wb') as h:
                    h.write(a['healed'].encode('latin1'))
                return getattr(S, f)(known)
            except Exception:
                return {'error': 'raised'}
            finally:
                with open(index, 'wb') as h:
                    h.write(was)
        if f == 'dumps':
            return json.dumps(a['v'])
        if f == 'py_str':
            return str(a['v'])
        if f == 'pics_of':
            return S.pics_of(a['content'], a['results'])
        return getattr(S, f)(*a.values())

    out = []
    for c in req['calls']:
        home = os.environ['HOME']
        if c.get('home'):
            os.environ['HOME'] = c['home']
        try:
            out.append(one(c['f'], c['a']))
        finally:
            os.environ['HOME'] = home
    print(json.dumps(out))


# ---------- the files ----------

def png(w, h, more=600):
    return b'\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR' + w.to_bytes(4, 'big') + h.to_bytes(4, 'big') + bytes(range(256)) * (more // 256 + 1)


def jpeg(w, h, more=600):
    return (b'\xff\xd8\xff\xe0\x00\x10JFIF\x00' + bytes(9) + b'\xff\xe1\x00\x22' + bytes(32)
            + b'\xff\xc0\x00\x11\x08' + h.to_bytes(2, 'big') + w.to_bytes(2, 'big') + bytes(range(256)) * (more // 256 + 1))


B64 = lambda b: base64.b64encode(b).decode()
CC_PIC = lambda b, kind='png': {'type': 'image', 'source': {'type': 'base64', 'media_type': f'image/{kind}', 'data': B64(b)}}
BAD_UTF8 = b'bad: \xe2\x82 | \xf0\x80\x80 | \xed\xa0\x80 | \xff | \xc0\xaf | \xf4\x90\x80\x80 | \xe2\x82\xac ok'


AGES = []  # (the sub-agents' files, and how long ago each was written to: set again before each run)
HEALED_LIST = J({'id': 'a', 'thread_name': 'Thread a'})  # (the whole line of an index that holds one odd line besides)


def freshen():
    now = time.time()
    for p, age in AGES:
        os.utime(p, (now - age, now - age))


def write(path, data):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, 'wb') as f:
        f.write(data if isinstance(data, bytes) else data.encode())
    return path


def lines(*rows, end=b'\n'):
    return b''.join((r if isinstance(r, bytes) else r.encode()) + end for r in rows)


def build(tmp):
    home, work, now = f'{tmp}/home', f'{tmp}/work', time.time()
    os.makedirs(work)
    os.makedirs(f'{tmp}/cache/inner')
    f = {}
    at = lambda i: f'2026-07-04T10:{i // 60:02d}:{i % 60:02d}.000Z'
    proj = f'{home}/.claude/projects/-work'
    A = 'aaaaaaaa-0000-4000-8000-000000000001'
    head = {'cwd': work, 'entrypoint': 'cli', 'sessionId': A, 'version': '2.1.330'}
    say = lambda who, content, i, **more: J({'type': who, 'message': {'role': who, 'content': content}, 'timestamp': at(i), **head, **more})
    ans = lambda content, i, **more: J({'type': 'assistant', 'effort': 'high', 'message': {'role': 'assistant', 'model': 'claude-fable-5-2', 'content': content,
                                                                                            'usage': {'speed': 'standard'}, **more}, 'timestamp': at(i), **head})
    mine, shot = png(640, 480), jpeg(1280, 800)
    f['claude'] = write(f'{proj}/{A}.jsonl', lines(
        C({'type': 'permission-mode', 'permissionMode': 'default', 'sessionId': A}),
        say('user', 'fix the login page', 1),
        ans([{'type': 'text', 'text': 'Looking.'}, {'type': 'tool_use', 'name': 'Bash', 'input': {'command': 'ls -la ' + 'x' * 200, 'description': 'list'}}], 2),
        say('user', [{'type': 'tool_result', 'content': 'a\nb'}], 3),
        say('user', [{'type': 'tool_result', 'content': [{'type': 'text', 'text': 'shot'}, CC_PIC(shot, 'jpeg')]}], 4),
        J({'type': 'attachment', 'timestamp': at(5), 'attachment': {'type': 'queued_command', 'prompt': 'and the logout too', 'commandMode': 'prompt', 'origin': {'kind': 'human'}}}),
        J({'type': 'attachment', 'timestamp': at(6), 'attachment': {'type': 'queued_command', 'prompt': '<task-notification><summary>  Background\n  job   done </summary></task-notification>',
                                                                       'commandMode': 'task-notification', 'origin': {'kind': 'task-notification'}}}),
        say('user', [{'type': 'text', 'text': 'a skill'}, CC_PIC(mine)], 7, isMeta=True),
        say('user', '[Request interrupted by user for tool use]', 8),
        say('user', 'read this:\n<pasted_content id="1">\npasted words\n</pasted_content>\nthen fix', 9),
        say('user', '<system-reminder>x</system-reminder> <summary>a reminder</summary>', 10),
        say('user', 'The summary ' + 'y' * 3000, 11, isCompactSummary=True),
        ans([{'type': 'text', 'text': 'Fixed it. ' * 300}], 12, stop_reason='end_turn'),
        C({'type': 'custom-title', 'customTitle': 'Login fixes', 'sessionId': A}),
        C({'type': 'ai-title', 'aiTitle': 'Fixing login', 'sessionId': A}),
        U({'type': 'user', 'message': {'role': 'user', 'content': 'one two é一 \U0001F600'}, 'timestamp': at(13), **head}),
        b'{"type": "user", "message": {"role": "user", "content": "' + BAD_UTF8 + b'"}, "timestamp": "' + at(14).encode() + b'"}',
        say('user', 'a CRLF line', 15).encode() + b'\r',
        say('user', [{'type': 'text', 'text': 'a big one'}, CC_PIC(png(9, 9, 400_000))], 16),
        say('user', [{'type': 'tool_result', 'content': 'z' * 350_000}], 17),
        '', '   ',
        say('user', [{'type': 'text', 'text': 'see'}, {'type': 'image', 'source': {'type': 'base64', 'data': '@pic3'}}], 18),
        ans([{'type': 'text', 'text': 'the last word'}], 19, stop_reason='end_turn'),
    ) + say('user', 'half-writ', 20).encode()[:60])
    # its sub-agents: finished; its last answer said; words that may go on (working); a tool call pending (quiet);
    # no conversation of its own (long quiet: cut off); a name that is no id; a meta that is no JSON
    sd = f'{proj}/{A}/subagents'
    subs = (('a1b2c3d4', {'agentType': 'reviewer', 'description': 'Review the diff', 'finished': True}, [ans([{'type': 'text', 'text': 'ok'}], 30)], 10),
            ('b2c3d4e5f6', {'agentType': 'explorer', 'description': 'x' * 300}, [ans([{'type': 'text', 'text': 'found'}], 31, stop_reason='end_turn')], 20),
            ('c3d4e5f6a7', {'agentType': 'worker', 'description': 7}, [ans([{'type': 'text', 'text': 'still'}], 32)], 30),
            ('d4e5f6a7b8', {'agentType': '../reviewer', 'description': None},
             [ans([{'type': 'tool_use', 'name': 'Read', 'input': {}}], 33)], 600),
            ('e5f6a7b8c9', {'agentType': 'quiet'}, None, 5000),
            ('zz-bad', {'agentType': 'bad'}, [], 10),
            ('0a1b2c3d4e', None, [say('user', 'hi', 34)], 40))
    for aid, meta, conv, age in subs:
        AGES.append((write(f'{sd}/agent-{aid}.meta.json', J(meta) if meta is not None else '{not json'), age))
        if conv is not None:
            AGES.append((write(f'{sd}/agent-{aid}.jsonl', lines(*conv)), age))
    freshen()
    write(f'{home}/.claude/agents/reviewer.md', b'---\r\nname: reviewer\r\nmodel:   sonnet  \r\n---\r\nbody')
    write(f'{home}/.claude/agents/explorer.md', '---\nmodel: "opus"\n---\n')
    write(f'{home}/.claude/agents/quiet.md', '---\nname: quiet\n---\nmodel: haiku\n')
    # other Claude Code conversations: runs with no window, a sub-agent's, one in the deck's cache, one whose folder is
    # gone, one with nothing asked, one of a single line, ones that begin at a turn of the clock
    conv = lambda name, *rows: write(f'{proj}/{name}.jsonl', lines(*rows))
    f['run'] = conv('bbbbbbbb-0000-4000-8000-000000000002', J({'type': 'user', 'entrypoint': 'sdk-cli', 'cwd': work, 'timestamp': at(1), 'message': {'role': 'user', 'content': 'summarise'}}),
                    J({'type': 'assistant', 'entrypoint': 'sdk-cli', 'message': {'role': 'assistant', 'content': 'ok'}}))
    f['run_taken'] = conv('bbbbbbbb-0000-4000-8000-000000000003', J({'type': 'user', 'entrypoint': 'sdk-cli', 'cwd': work, 'timestamp': at(1), 'message': {'role': 'user', 'content': 'go'}}),
                          J({'type': 'user', 'entrypoint': 'cli', 'message': {'role': 'user', 'content': 'and now me'}}))
    f['side'] = conv('bbbbbbbb-0000-4000-8000-000000000004', J({'isSidechain': True, 'type': 'user', 'cwd': work, 'message': {'role': 'user', 'content': 'x'}}))
    f['cached'] = conv('bbbbbbbb-0000-4000-8000-000000000005', J({'type': 'user', 'entrypoint': 'cli', 'cwd': f'{tmp}/cache/inner', 'timestamp': at(1), 'message': {'role': 'user', 'content': 'hi'}}), '')
    f['gone'] = conv('bbbbbbbb-0000-4000-8000-000000000006', J({'type': 'user', 'entrypoint': 'claude-desktop', 'cwd': f'{tmp}/nowhere', 'timestamp': at(1), 'message': {'role': 'user', 'content': 'hi'}}), '')
    f['mute'] = conv('bbbbbbbb-0000-4000-8000-000000000007', J({'type': 'assistant', 'entrypoint': 'cli', 'cwd': work, 'message': {'role': 'assistant', 'content': 'hello'}}), '')
    f['single'] = conv('bbbbbbbb-0000-4000-8000-000000000008', J({'type': 'user', 'entrypoint': 'cli', 'cwd': work, 'timestamp': 'not a time', 'message': {'role': 'user', 'content': 'only line'}}))
    f['desk'] = conv('bbbbbbbb-0000-4000-8000-000000000009', J({'type': 'user', 'entrypoint': 'claude-desktop', 'cwd': work, 'timestamp': '1970-01-01T00:00:00Z', 'message': {'role': 'user', 'content': '  many   words\n here ' * 20}}),
                     J({'type': 'agent-name', 'agentName': 'Desk'}), '')
    for i, ts in enumerate(('2026-03-08T02:30:00Z', '2026-11-01T01:30:00Z', '2026-10-04T02:30:00Z', '2026-04-05T02:30:00Z', '2026-01-15T08:00:00Z', '2026-1-5T1:2:61Z')):
        f[f'clock{i}'] = conv(f'cccccccc-0000-4000-8000-00000000000{i}', J({'type': 'summary'}), J({'type': 'user', 'timestamp': 5}),
                               J({'type': 'user', 'timestamp': ts, 'cwd': work, 'entrypoint': 'cli', 'message': {'role': 'user', 'content': f'clock {i}'}}), '')
    f['unreadable'] = conv('dddddddd-0000-4000-8000-000000000001', '{"type": "user"', '[1, 2]', '"text"', J({'type': 'user', 'payload': {'cwd': '/from/payload'}}))
    f['nocwd'] = conv('dddddddd-0000-4000-8000-000000000002', *[J({'type': 'x', 'n': i}) for i in range(25)], J({'cwd': '/late'}))
    f['payloadcwd'] = conv('dddddddd-0000-4000-8000-000000000003', J({'type': 'x', 'cwd': '', 'payload': 'no dict'}), J({'type': 'x', 'payload': {'cwd': 5}}), J({'payload': {'cwd': '/p'}}))
    f['empty'] = write(f'{tmp}/empty.jsonl', b'')
    # Codex: a thread of the person's, its sub-agent, a run with no window, a named thread, one that is no JSON, one
    # whose folder is gone; on a summer day
    day = f'{home}/.codex/sessions/2026/07/04'
    R, K, X, N = ('11111111-2222-7333-8444-%012d' % i for i in (1, 2, 3, 4))
    ri = lambda payload, i: J({'timestamp': at(i), 'type': 'response_item', 'payload': payload})
    msg = lambda role, *parts: {'type': 'message', 'role': role, 'content': list(parts)}
    it = lambda t: {'type': 'input_text', 'text': t}
    f['codex'] = write(f'{day}/rollout-2026-07-04T10-00-00-{R}.jsonl', lines(
        J({'timestamp': '2026-07-04T17:00:00.123Z', 'type': 'session_meta', 'payload': {'id': R, 'timestamp': '2026-07-04T17:00:00.123Z', 'cwd': work, 'originator': 'codex-tui',
                                                                                        'cli_version': '0.169.1', 'source': 'cli', 'thread_source': 'user'}}),
        J({'timestamp': at(1), 'type': 'turn_context', 'payload': {'cwd': work, 'model': 'gpt-6.1-sol', 'effort': 'high'}}),
        ri(msg('user', it('<environment_context>\n  <cwd>/w</cwd>\n</environment_context>')), 2),
        ri(msg('user', it('  make the button blue  ')), 3),
        ri(msg('user', it('<image name=[Image #1]>'), {'type': 'input_image', 'image_url': 'data:image/png;base64,' + B64(mine)}, it('</image>'), it('[Image #1] like this')), 4),
        ri(msg('assistant', {'type': 'output_text', 'text': 'On it.'}), 5),
        ri({'type': 'function_call', 'name': 'shell', 'arguments': J({'command': ['bash', '-lc', 'ls ' + 'q' * 300]}), 'call_id': 'c1'}, 6),
        ri({'type': 'function_call_output', 'call_id': 'c1', 'output': [it('Wall time: 1s'), {'type': 'input_image', 'image_url': 'data:image/jpeg;base64,' + B64(shot)}]}, 7),
        ri({'type': 'custom_tool_call', 'name': 'apply_patch', 'input': '*** Begin Patch\n' + 'p' * 200}, 8),
        ri({'type': 'function_call', 'name': None, 'arguments': None, 'input': {'k': [1, 2.5, True, None, 'it\'s']}}, 8),
        ri(msg('user', it('<send_user_message_question_reply>\n' + J([{'question': 'Which?', 'answer': 'That one'}, {'question': 'Skip?', 'answer': '  '}, 'no dict']) + '\n</send_user_message_question_reply>')), 9),
        ri(msg('user', it('<recommended_plugins>x</recommended_plugins>')), 10),
        J({'timestamp': at(11), 'type': 'event_msg', 'payload': {'type': 'thread_settings_applied', 'thread_settings': {'model': 'gpt-6.2-sol', 'reasoning_effort': 'xhigh', 'service_tier': 'fast'}}}),
        ri(msg('assistant', {'type': 'output_text', 'text': 'Blue now.'}), 12),
    ))
    f['codex_sub'] = write(f'{day}/rollout-2026-07-04T10-00-30-{K}.jsonl', lines(
        J({'timestamp': '2026-07-04T17:00:30.000Z', 'type': 'session_meta', 'payload': {'id': K, 'cwd': work, 'parent_thread_id': R, 'thread_source': 'subagent',
                                                                                        'source': {'subagent': {'thread_spawn': {'parent_thread_id': R, 'agent_path': '/root/look/', 'agent_nickname': 'Noether'}}}}})))
    f['codex_exec'] = write(f'{day}/rollout-2026-07-04T11-00-00-{X}.jsonl', lines(
        J({'type': 'session_meta', 'payload': {'id': X, 'cwd': work, 'originator': 'codex_exec', 'source': 'exec'}}), ri(msg('user', it('run')), 1)))
    f['codex_named'] = write(f'{day}/rollout-2026-07-04T12-00-00-{N}.jsonl', lines(
        J({'type': 'session_meta', 'payload': {'id': N, 'cwd': work, 'originator': 'Codex Desktop', 'source': 'vscode', 'timestamp': 'bad'}})))
    f['codex_bad'] = write(f'{day}/rollout-2026-07-04T13-00-00-11111111-2222-7333-8444-000000000005.jsonl', b'{"half":')
    f['codex_gone'] = write(f'{day}/rollout-2026-07-04T14-00-00-11111111-2222-7333-8444-000000000006.jsonl', lines(
        J({'type': 'session_meta', 'payload': {'id': 'gone-1', 'cwd': f'{tmp}/nowhere', 'source': 'cli'}}), ri(msg('user', it('hi')), 1)))
    write(f'{home}/.codex/sessions/2026/07/03/rollout-2026-07-03T23-59-59-11111111-2222-7333-8444-000000000007.jsonl', lines(
        J({'type': 'session_meta', 'payload': {'id': 'prev-day', 'cwd': work, 'source': 'cli'}}), ri(msg('user', it('yesterday')), 1)))
    write(f'{home}/.codex/session_index.jsonl', lines(J({'id': N, 'thread_name': 'Named thread'}), J({'id': R, 'thread_name': ''}), 'not json', J({'thread_name': 'no id'}),
                                                      J({'id': [1], 'thread_name': 'x'})))
    # homes where reading Codex's index raises (a line that is JSON and no object; text that is no UTF-8), each with a
    # healthy thread to list: named by the index's whole line, and asked something (its title where the index is lost)
    for name, data in (('home_list', lines(HEALED_LIST, '[1]')), ('home_bytes', b'{"id": "\xff"}\n')):
        write(f'{tmp}/{name}/.codex/session_index.jsonl', data)
        write(f'{tmp}/{name}/.codex/sessions/2026/07/04/rollout-2026-07-04T10-00-00-x.jsonl', lines(
            J({'type': 'session_meta', 'payload': {'id': 'a', 'cwd': work, 'source': 'cli'}}), ri(msg('user', it('the healthy one')), 1)))
    # Cursor: a transcript file its hooks name, and chat stores
    CID = 'cccccccc-1111-4222-8333-444444444444'
    f['cursor'] = write(f'{home}/.cursor/projects/p/agent-transcripts/{CID}/{CID}.jsonl', lines(
        J({'role': 'user', 'message': {'content': [{'type': 'text', 'text': '<user_info>OS</user_info>\n<user_query>\n  make it blue \n</user_query>'}]}}),
        J({'role': 'assistant', 'message': {'content': [{'type': 'text', 'text': 'Done.'}, {'type': 'tool-call', 'toolName': 'edit', 'args': {'path': '/w/a.css'}}]}}),
        J({'type': 'turn_ended'}),
        J({'role': 'user', 'message': {'content': 'no query here'}}),
    ))
    f['store'] = store(f'{home}/.cursor/chats/h/c1/store.db', [{'role': 'user', 'content': '<user_query>hello there</user_query>'},
                                                              {'role': 'assistant', 'content': [{'type': 'text', 'text': 'Hi.'}, {'type': 'tool-call', 'toolName': 'read', 'args': {'path': '/x'}}]},
                                                              b'not json', 'missing', ('text', '{"role": "user"}')])
    f['store_bad_json'] = store(f'{tmp}/s2/store.db', [{'role': 'user', 'content': 'x'}, b'{broken'])
    f['store_no_meta'] = store(f'{tmp}/s3/store.db', [], meta=None)
    f['store_blob_meta'] = store(f'{tmp}/s4/store.db', [{'role': 'user', 'content': 'x'}], meta='blob')
    # a file of megabytes: lines long and short, blank, the deck's own bookkeeping, one far longer than a line is kept
    rows, n = [], 0
    while n < 2_600_000:
        k = len(rows)
        row = (C({'type': 'last-prompt', 'n': k}) if k % 17 == 0 else '' if k % 23 == 0 else J({'type': 'assistant', 'n': k, 'message': {'role': 'assistant', 'content': [{'type': 'text', 'text': f'line {k} ' + 'w' * (k * 37 % 5000)}]}}))
        rows.append(row)
        n += len(row) + 1
    rows[len(rows) // 2] = J({'type': 'user', 'message': {'role': 'user', 'content': 'v' * 1_200_000}})
    rows[2] = C({'type': 'custom-title', 'customTitle': 'Big head title'})
    rows[len(rows) // 3] = C({'type': 'custom-title', 'customTitle': 'lost in the middle'})
    rows[-3] = C({'type': 'ai-title', 'aiTitle': 'Big tail'})
    f['big'] = write(f'{tmp}/big.jsonl', lines(*rows))
    # a first line longer than one read of a line; a model said only far from the end; a long first ask
    f['longhead'] = write(f'{tmp}/longhead.jsonl', lines(J({'pad': 'x' * 900_000, 'timestamp': '2026-07-04T10:00:00Z', 'cwd': '/in/pad', 'entrypoint': 'cli'}),
                                                         J({'type': 'user', 'timestamp': '2026-01-15T08:00:00Z', 'cwd': '/second', 'entrypoint': 'cli', 'message': {'role': 'user', 'content': 'after the pad'}}),
                                                         C({'type': 'agent-name', 'agentName': 'Long'})))
    f['deep_claude'] = write(f'{tmp}/deep_claude.jsonl', lines(J({'type': 'assistant', 'effort': 'low', 'version': '2.0', 'message': {'role': 'assistant', 'model': 'claude-deep', 'usage': {'speed': 'fast'}}}),
                                                               *[J({'type': 'user', 'message': {'role': 'user', 'content': 'u' * 1000}})] * 400))
    f['deep_codex'] = write(f'{tmp}/deep_codex.jsonl', lines(J({'type': 'session_meta', 'payload': {'id': 'deep', 'cli_version': '9.9'}}), J({'type': 'turn_context', 'payload': {'model': 'gpt-deep', 'reasoning_effort': 'low'}}),
                                                             *[J({'type': 'event_msg', 'payload': {'type': 'note', 'text': 'n' * 1000}})] * 400))
    f['longask'] = write(f'{tmp}/longask.jsonl', lines(*[J({'type': 'user', 'message': {'role': 'user', 'content': f'ask {i} ' + 'a' * (i * 997 % 3000)}}) for i in range(500)]))
    f['bad_utf8'] = write(f'{tmp}/bad.jsonl', lines(b'{"type": "user", "message": {"role": "user", "content": "x"}}', BAD_UTF8, b'\xff\xfe{"a": 1}', b'\xef\xbb\xbf{"type": "user", "cwd": "/bom", "timestamp": "2026-07-04T10:00:00Z"}'))
    f['textmode'] = write(f'{tmp}/textmode.jsonl', b'{"type": "x"}\r{"cwd": "/after-cr"}\r\n{"payload": {"cwd": "/p"}}\n')
    # read as text: a byte that is no UTF-8 in the same 8 KiB as the first line, and one further on
    first = J({'type': 'session_meta', 'payload': {'id': 'near', 'cwd': '/near', 'source': 'cli'}}).encode() + b'\n'
    f['bad_near'] = write(f'{tmp}/bad_near.jsonl', first + b'{"x": "\xff"}\n')
    f['bad_far'] = write(f'{tmp}/bad_far.jsonl', first + b'{"pad": "' + b'p' * 9000 + b'"}\n{"x": "\xff"}\n')
    f['bad_tail'] = write(f'{tmp}/bad_tail.jsonl', first + b'{"x": "\xe4\xb8')  # (a character cut short at the end)
    write(f'{home}/.claude/agents/big.md', b'---\nmodel: big-one\n---\n' + b'z' * 9000 + b'\xff\n')
    return home, work, f


def store(path, msgs, meta='text'):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    db = sqlite3.connect(path)
    db.execute('CREATE TABLE meta (key TEXT, value)')
    db.execute('CREATE TABLE blobs (id TEXT, data)')
    ids = []
    for m in msgs:
        if m == 'missing':
            ids.append(hashlib.sha256(b'missing').digest())
            continue
        if isinstance(m, tuple):  # (a message kept as text, not bytes)
            raw = m[1]
            key = hashlib.sha256(raw.encode()).digest()
        else:
            raw = m if isinstance(m, bytes) else json.dumps(m).encode()
            key = hashlib.sha256(raw).digest()
        db.execute('INSERT INTO blobs VALUES (?, ?)', (key.hex(), raw))
        ids.append(key)
    root = b''.join(b'\x0a\x20' + k + b'\x12\x02xy' for k in ids) + b'\x0a\x20\x01\x02'
    rid = hashlib.sha256(root).hexdigest()
    db.execute('INSERT INTO blobs VALUES (?, ?)', (rid, root))
    if meta == 'text':
        db.execute("INSERT INTO meta VALUES ('0', ?)", (' '.join(f'{b:02x}' for b in json.dumps({'latestRootBlobId': rid}).encode()),))
    elif meta == 'blob':
        db.execute("INSERT INTO meta VALUES ('0', ?)", (json.dumps({'latestRootBlobId': rid}).encode().hex().encode(),))
    db.commit()
    db.close()
    return path


# ---------- the calls ----------

def calls(tmp, home, work, f, zone):
    out = []
    add = lambda name, home=None, **a: out.append({'f': name, 'a': a, **({'home': home} if home else {})})
    files = list(f.values()) + [f'{tmp}/missing.jsonl', '']
    A = 'aaaaaaaa-0000-4000-8000-000000000001'
    R = '11111111-2222-7333-8444-000000000001'
    for p in files:
        add('first_time', path=p)
        add('began_in', path=p)
        add('began_in', path=p)  # (again: from what was kept)
        add('sub_end', path=p)
        add('transcript_cwd', path=p)
        add('codex_meta', path=p)
        add('lines_of', path=p, size=400_000)
        add('lines_of', path=p, size=300)
        add('transcript_items', path=p, limit=120)
        add('transcript_items', path=p, limit=0)
        add('transcript_items', path=p, limit=-3)
        add('recent', path=p, budget=7000)
        add('recent', path=p, budget=120)
        add('recent', path=p, budget=10_000_000)
        add('opening', path=p, budget=2500)
        add('opening', path=p, budget=60)
        add('first_ask', path=p)
        add('conv_title', path=p)
        add('claude_head', path=p)
        add('claude_run', path=p)
        for kind in ('claude', 'codex', 'cursor'):
            add('conv_meta', path=p, kind=kind)
        add('last_said', path=p, at=1)
        add('last_said', path=p, at=1)
        add('cursor_messages', path=p)
    add('transcript_cwd', path=None)
    add('last_said', path=None, at=1)
    for size, furthest, longest in ((400_000, 40_000_000, 300_000), (1000, 40_000_000, 300_000), (2_000_000, 40_000_000, 300_000), (10 ** 9, 40_000_000, 300_000),
                                    (10 ** 9, 1 << 20, 300_000), (10 ** 9, 3 << 20, 100), (5, 10, 300_000)):
        for p in (f['big'], f['claude'], f['bad_utf8']):
            add('tail_lines', path=p, size=size, furthest=furthest, longest=longest)
    # every line of every file, as a line and as the record reads it
    for p in files:
        if not p or not os.path.isfile(p) or p.endswith('.db'):
            continue
        with open(p, 'rb') as h:
            data = h.read()
        if p != f['big']:
            for kept in (None, 'yes', 'no', 'err'):
                add('said_of', data=L1(data[:data.rfind(b'\n')]), path=p, at=1000, keep=kept)
        text = data.decode('utf-8', 'replace')
        add('items_of', lines=text.splitlines()[:400])
        add('cursor_lines', lines=text.splitlines()[:400])
        for line in text.split('\n')[:400]:
            try:
                d = json.loads(line)
            except ValueError:
                continue
            add('line_items', d=d)
            if isinstance(d, dict):
                add('cursor_message', d=d)
                for k in ('content', 'message', 'payload'):
                    for c in (d.get(k), (d.get(k) or {}).get('content') if isinstance(d.get(k), dict) else None):
                        add('text_of', content=c)
                        add('pics_of', content=c, results=False)
                        add('pics_of', content=c, results=True)
        for line in data.split(b'\n')[:50]:
            add('pics_out', line=L1(line), base=77)
    # pictures
    mine = png(640, 480)
    for head in (mine[:64], mine[:23], jpeg(1280, 800)[:200], jpeg(5, 6)[:20], b'\xff\xd8\xff\xda' + bytes(20), b'GIF87a\x10\x00\x08\x00', b'GIF89a\x10',
                 b'RIFF\x00\x00\x00\x00WEBPVP8X' + bytes(8) + b'\x1f\x03\x00\x57\x02\x00', b'RIFF\x00\x00\x00\x00WEBPVP8 ' + bytes(10) + b'\x20\x83\x58\x42',
                 b'RIFF\x00\x00\x00\x00WEBPVP8L' + bytes(4) + b'\x2f' + (799 | 599 << 14).to_bytes(4, 'little'), b'RIFF\x00\x00\x00\x00WEBPVP8Z', b'RIFF', b'%PDF', b''):
        add('pic_kind', head=L1(head))
    for raw in (B64(mine), B64(mine) + '==', B64(mine)[:-2], B64(jpeg(3, 4)), B64(b'not a picture' * 9), B64(png(2, 2, 200_000)), 'A' * 70 + '=', B64(mine)[:-1]):
        for kept in (None, 'yes', 'no', 'err'):
            add('pic_seen', spot=[5, len(raw), raw], path='/t/x.jsonl', keep=kept)
    add('pic_seen', spot=[5, (40 << 20) + 1, B64(mine)], path='/t/x.jsonl', keep='yes')
    # Codex's text and answers
    for t in ('<send_user_message_question_reply>\n[{"question": "Q", "answer": "A"}]\n</send_user_message_question_reply>', ' <send_user_message_question_reply>[]</send_user_message_question_reply> ',
              '<send_user_message_question_reply>{"a": 1}</send_user_message_question_reply>', '<send_user_message_question_reply>[{"answer": 5, "question": null}, {"answer": ""}]</send_user_message_question_reply>',
              '<send_user_message_question_reply>nope</send_user_message_question_reply>', 'plain', '\x1c<send_user_message_question_reply>[{"answer": "x"}]</send_user_message_question_reply>\x1f'):
        add('answers_of', t=t)
    for c in ('words', None, {'type': 'text'}, [{'type': 'text', 'text': ''}, {'type': 'output_text', 'text': 'a'}, 'str', {'type': 'tool_use', 'name': None, 'toolName': None, 'input': []},
                                                      {'type': 'tool-call', 'name': '', 'toolName': 'T', 'args': {'description': {'k': ['v', 1e20, 1e-7, 0.5, -0.0]}}},
                                                      {'type': 'tool_use', 'name': 'N', 'input': {'command': '', 'file_path': 0, 'path': 12345678901234567890, 'description': 'd' * 200}}]):
        add('text_of', content=c)
    for v in ('x', 1, 1.0, 1e16, 1.5e-5, 123456789.125, True, None, [1, 'a\'b', 'c"d', 'e\'f"g', '\t\n\x01\x7f\x85\xa0​ '], {'k': {'n': [None]}}, '一\U0001F600'):
        add('dumps', v=v)
        add('py_str', v=v)
    for ts in ('2026-07-04T10:00:00Z', '2026-07-04T10:00:00', '2026-02-29T00:00:00', '2028-02-29T00:00:00', '0000-01-01T00:00:00', '9999-12-31T23:59:61', '2026-7-4T1:2:3',
               '2026-07-04t10:00:00', '2026-07-04T10:00', '2026-07-04 10:00:00', '2026-11- 5T10:00:00', '1969-12-31T23:59:59', 12, None, ['2026-07-04T10:00:00'], ''):
        add('stamp', ts=ts)
    # Codex's family, its windows and its threads
    spawn = lambda parent, nick, path, role=None: {'source': {'subagent': {'thread_spawn': {'parent_thread_id': parent, 'agent_path': path, 'agent_nickname': nick, 'agent_role': role}}},
                                                   'thread_source': 'subagent', 'cwd': '/r/a'}
    metas = {'main': {'source': 'vscode', 'thread_source': 'user', 'cwd': '/r/a'}, 'other': {'source': 'vscode', 'cwd': '/r/b'},
             'kid': spawn('T-main', 'Goodall', '/root/platform_ui', 'worker'), 'grandkid': spawn('T-kid', 'Darwin', '/root/x/api/'),
             'loop1': spawn('T-loop2', None, ''), 'loop2': spawn('T-loop1', '', None),
             'review': {'source': {'subagent': 'review'}, 'thread_source': 'subagent', 'cwd': '/r/a'}, 'guard': {'source': {'subagent': {'other': 'guardian'}}, 'thread_source': 'guardian_review', 'parent_thread_id': 'T-main'},
             'odd': {'source': {'subagent': 5}}, 'named': {'source': {'subagent': {'other': 'x' * 80}}}, 'parented': {'parent_thread_id': 'T-other'},
             'lone': {'source': {'subagent': 'review'}, 'cwd': '/r/nobody'}, 'later': {'source': 'vscode', 'cwd': '/r/a'}, 'none': {}}
    rows = [{'id': f'codex:T-{k}', 'kind': 'codex', 'session': f'T-{k}', 'name': k, 'cwd': '/elsewhere', 'at': [60, 90, None, 'x'][i % 4] if k != 'later' else 75} for i, k in enumerate(metas)]
    rows.append({'id': 'codex:dup', 'kind': 'codex', 'session': 'T-main', 'name': 'dup', 'at': 1, 'sub': 'marked before'})
    add('codex_family', rows=rows, metas={**metas, 'dup': {}})
    for m in metas.values():
        add('codex_sub', meta=m)
    for s, file in (({'kind': 'codex', 'session': 'T'}, None), ({'kind': 'codex', 'session': 'T'}, ''), ({'kind': 'codex', 'transcript': 'x'}, None), ({'kind': 'codex'}, 'x'), ({'kind': 'claude'}, None)):
        add('codex_fileless', s=s, file=file)
    app = {'pid': 81, 'comm': 'codex', 'args': ['/A/codex', '-c', 'x=1', 'app-server'], 'start': 10}
    shared = {'pid': 82, 'comm': 'codex', 'args': ['codex', 'app-server', '--listen', 'unix://'], 'start': 10}
    window = {'pid': 45, 'start': 1000}
    for s in ({'pid': 81, 'at': 1500}, {'pid': 81, 'at': 1002}, {'pid': 81, 'at': 1001.5}, {'pid': 81.0, 'at': 1500}, {'pid': 81}, {'pid': 82, 'at': 1500}, {'pid': 45, 'at': 1500}, {'at': 1500}):
        add('codex_run_elsewhere', s=s, t=window, ps=[app, shared])
    for args in (['codex'], ['codex', '-m', 'x', 'exec'], ['codex', '--listen'], ['codex', '-x', 'resume', 'id'], ['codex', '-c']):
        add('codex_asked', args=args)
    tz = zoneinfo.ZoneInfo(zone)
    for local, cwd in (((2026, 7, 4, 9, 59, 50), work), ((2026, 7, 4, 10, 0, 3), work), ((2026, 7, 4, 9, 57, 59), work), ((2026, 7, 4, 10, 0, 25), work),
                       ((2026, 7, 4, 9, 59, 50), '/elsewhere'), ((2026, 7, 4, 10, 0, 25), None), ((2026, 7, 3, 23, 59, 58), work)):
        add('codex_launch_thread', start=datetime.datetime(*local, tzinfo=tz).timestamp() + 0.25, cwd=cwd)
    add('cursor_chat', pid=7, files=['/x/a', f'{home}/.cursor/chats/h/c1/store.db', '/y/.cursor/chats/z/store.db'])
    add('cursor_chat', pid=7, files=['/x/store.db'])
    # the sessions' files found, and what they hold
    sessions = [{'kind': 'claude', 'session': A}, {'kind': 'claude', 'session': A, 'transcript': f['claude']}, {'kind': 'claude', 'session': 'nobody'},
                {'kind': 'codex', 'session': R}, {'kind': 'codex', 'session': R, 'transcript': f['codex_sub']}, {'kind': 'codex', 'session': R, 'transcript': f'{tmp}/later-{R}.jsonl'},
                {'kind': 'codex', 'session': R, 'transcript': f['codex']}, {'kind': 'cursor', 'session': 'cccccccc-1111-4222-8333-444444444444'}, {'kind': 'pi', 'session': 'x'},
                {'kind': 'claude'}, {'kind': 'claude', 'session': ''}, {'kind': 'claude', 'session': 'bbbbbbbb-*'}, {'kind': 'claude', 'session': 'bbbbbbbb-0000-4000-8000-00000000000[2-3]'},
                {'kind': 'codex', 'session': '11111111-2222-7333-8444-00000000000?'}]
    for s in sessions:
        add('transcript_of', s=s)
        add('codex_others_file', s=s)
        add('subagents_of', s=s)
    for kind in ('reviewer', 'explorer', 'worker', 'quiet', '../reviewer', '', 'big'):
        add('agent_model', kind=kind)
    for known in ([], [['claude', 'bbbbbbbb-0000-4000-8000-000000000009'], ['codex', '11111111-2222-7333-8444-000000000004']]):
        add('claude_convs', known=known)
        add('codex_convs', known=known)
    # (fixed in 0.45.1: where the Python raises on the index's one odd line, its answer is the one it gives with that line
    # taken away: `healed`, the index without it)
    add('codex_convs', home=f'{tmp}/home_list', known=[], healed=L1(lines(HEALED_LIST)))
    add('codex_convs', home=f'{tmp}/home_bytes', known=[], healed='')
    add('transcript_of', home=f'{tmp}/home_list', s={'kind': 'claude', 'session': A})  # (found before: the file kept in mind)
    return out


# ---------- the comparison ----------

def known(c, py, rs=None):
    """Why a difference is meant, or None. (Each is where the Python would raise at the value's first use: the Rust
    gives a value that cannot fail instead. They are listed in the port's report.) RS: the Rust's answer."""
    if c['f'] == 'codex_meta' and not isinstance(py, dict):
        return 'a first line whose payload is no object: the Python keeps it (and raises at its first .get); the Rust reads {}'
    return None


def same(a, b, where, diffs):
    if type(a) is not type(b):
        diffs.append(f'{where}: {type(a).__name__} {a!r:.200} vs {type(b).__name__} {b!r:.200}')
    elif isinstance(a, dict):
        if list(a) != list(b):
            diffs.append(f'{where}: keys {list(a)} vs {list(b)}')
        for k in a:
            if k in b:
                same(a[k], b[k], f'{where}.{k}', diffs)
    elif isinstance(a, list):
        if len(a) != len(b):
            diffs.append(f'{where}: {len(a)} items vs {len(b)}: {a!r:.300} vs {b!r:.300}')
        for i, (x, y) in enumerate(zip(a, b)):
            same(x, y, f'{where}[{i}]', diffs)
    elif a != b:
        diffs.append(f'{where}: {a!r:.300} vs {b!r:.300}')


def main():
    tmp = os.path.realpath(tempfile.mkdtemp(prefix='sturnus-differ-'))
    home, work, f = build(tmp)
    target = os.environ.get('CARGO_TARGET_DIR') or os.path.join(REPO, 'target')
    subprocess.run(['cargo', 'build', '-q', '-p', 'sturnus-transcripts', '--example', 'probe'], cwd=REPO, check=True)
    probe = os.path.join(target, 'debug', 'examples', 'probe')
    env = {k: v for k, v in os.environ.items() if k not in ('CLAUDE_CONFIG_DIR', 'CODEX_HOME', 'STURNUS_DRY', 'TZ')}
    env.update(HOME=home, STURNUS_CONF=f'{tmp}/conf/config.json', STURNUS_CACHE=f'{tmp}/cache', AMAIL_HOME=f'{tmp}/mail', STURNUS_TASKS=f'{tmp}/tasks.db',
               AMAIL_CLAUDE_SESSIONS=f'{tmp}/none', AMAIL_NAME='differ')
    bad, total, meant = 0, 0, {}
    for zone in ZONES:
        for lang in ('zh', 'en'):
            req = json.dumps({'lang': lang, 'calls': calls(tmp, home, work, f, zone)})
            run = lambda argv: subprocess.run(argv, input=req, capture_output=True, text=True, env={**env, 'TZ': zone}, timeout=600)
            freshen()
            py, rs = run([sys.executable, __file__, '--python-side']), run([probe])
            if py.returncode or rs.returncode:
                print(f'{zone} {lang}: python exit {py.returncode}, rust exit {rs.returncode}\n{py.stderr[-3000:]}\n{rs.stderr[-3000:]}')
                return 1
            py, rs, cs = json.loads(py.stdout.strip().splitlines()[-1]), json.loads(rs.stdout), json.loads(req)['calls']
            for c, a, b in zip(cs, py, rs):
                total += 1
                diffs = []
                same(a, b, c['f'], diffs)
                why = diffs and known(c, a, b)
                if why:
                    meant[why] = meant.get(why, 0) + 1
                elif diffs:
                    bad += 1
                    if bad <= 40:
                        print(f'[{zone} {lang}] {c["f"]}({json.dumps(c["a"])[:300]}):\n    ' + '\n    '.join(diffs[:6]))
    print(f'{total} calls compared over {len(ZONES)} time zones and 2 languages: {total - bad - sum(meant.values())} the same, {bad} different')
    for why, n in meant.items():
        print(f'  and {n} different as meant: {why}')
    if '--keep' in sys.argv:
        print(f'files kept in {tmp}')
    else:
        shutil.rmtree(tmp, ignore_errors=True)
    return 1 if bad else 0


if __name__ == '__main__':
    if '--python-side' in sys.argv:
        python_side()
    else:
        sys.exit(main())
