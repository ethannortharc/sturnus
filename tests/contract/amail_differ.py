"""amail, the Python program and its Rust port, run on the same steps and compared: what each prints (stdout, the
exit code, and stderr where the Python's is a message of its own rather than a traceback) and what each leaves (every
file and folder of its mailbox, and the rows of its task store). Times, generated ids and the temporary folders are
put in words first: a time is T, a task's id is its title, a discussion's its title, a channel's key its name.

The steps run four ways, each on a home of its own: the Python alone, the Rust alone, and the two taking turns on one
home (the Python first, then the Rust first). All four must leave the same.

    python3 tests/contract/amail_differ.py --rust target/debug/amail [--keep]

Nothing real is reached: HOME, the mailbox, the task store, the settings file and Claude Code's list of sessions are
in a temporary folder; stand-ins named claude, codex, cursor-agent, pi, zellij and tmux come first on PATH; no pane
is in the environment. Addresses and names are made up.
"""
import argparse
import hashlib
import json
import os
import re
import shutil
import sqlite3
import subprocess
import sys
import tempfile
import time

# A time in a text: seconds since the epoch within two days of this run. Not every number of ten digits: an id is
# random hexadecimal, now and then all digits, and was then taken for a time on one side and not on the other.
NEAR_NOW = re.compile(r'\b(?:%s)\d{5}(\.\d+)?\b' % '|'.join(sorted({str(int(time.time() + d))[:5] for d in range(-200000, 200001, 50000)})))

HERE = os.path.dirname(os.path.abspath(__file__))
AMAIL = os.path.join(os.path.dirname(os.path.dirname(HERE)), 'reference', 'amail')  # (the Python's)

CLAUDE_SID = 'aaaaaaaa-1111-2222-3333-444444444444'
CODEX_ROOT = 'aaaa1111-2222-7333-8444-555555555555'
CODEX_CHILD = 'aaaa1111-2222-7333-8444-666666666666'
CODEX_OTHER = 'aaaa1111-2222-7333-8444-777777cccccc'  # (a second session of Codex's)


def hook(kind, event, **p):
    """A hook step: `amail hook KIND`, the event on stdin."""
    p['hook_event_name'] = event
    return {'argv': ['hook', kind], 'stdin': json.dumps(p)}


def cmd(*argv, **kw):
    return {'argv': list(argv), **kw}


def steps():
    """The steps, in order. {ROOT}, {REPO}, {REPO2}, {TR} are put in by the driver; {X} is what a step before caught as X."""
    claude = lambda ev, **p: hook('claude', ev, session_id=CLAUDE_SID, cwd='{REPO}', transcript_path='{TR}/claude.jsonl', **p)
    codex = lambda ev, **p: hook('codex', ev, session_id=CODEX_ROOT, transcript_path=f'{{TR}}/rollout-2026-01-01T00-00-00-{CODEX_ROOT}.jsonl', **p)
    sub = lambda ev, **p: hook('codex', ev, session_id=CODEX_ROOT, transcript_path=f'{{TR}}/rollout-2026-01-01T00-00-01-{CODEX_CHILD}.jsonl', **p)
    other = lambda ev, **p: hook('codex', ev, session_id=CODEX_OTHER, **p)
    return [
        # who I am, and the words of help
        # (`amail help` is an index since brief 50, which the Python has not: the Rust is asked for everything, `help all`,
        # which is the help as both printed it before)
        cmd('help', rust=['help', 'all']), cmd(rust=['help', 'all']), cmd('--as', 'lead', 'nonsense'), cmd('whoami'), cmd('--as', 'x', 'whoami'), cmd('whoami', env={'AMAIL_NAME': 'y'}),
        cmd('status'),
        # a Claude Code session's turn: start, prompt, a tool, a prompt of the person's, its end, the turn's end, the session's end
        claude('SessionStart', source='startup'),
        claude('UserPromptSubmit', prompt='fix the build'),
        claude('PreToolUse', tool_name='Bash', tool_use_id='toolu_1', tool_input={'command': 'make'}),
        cmd('--as', 'lead', 'send', 'claude-main', '请看一下 the build?'),
        claude('PostToolUse', tool_name='Bash', tool_use_id='toolu_1', tool_input={'command': 'make'}),
        claude('PreToolUse', tool_name='Bash', tool_use_id='toolu_2', tool_input={'command': 'rm -r build'}),
        claude('PermissionRequest', tool_name='Bash', tool_input={'command': 'rm -r build', 'long': 'x' * 2000}),
        claude('Notification', message='Claude needs your permission to use Bash'),
        cmd('status'), cmd('status', 'claude-main'),
        claude('PostToolUse', tool_name='Bash', tool_use_id='toolu_2', tool_input={'command': 'rm -r build'}),
        cmd('--as', 'lead', 'send', 'claude-main', 'fyi: main moved'),
        claude('Notification', message='Claude is waiting for your input'),
        claude('Stop'),
        claude('Stop', last_assistant_message='All done.\n\n  - built\n  - tested'),
        hook('claude', 'PreToolUse', session_id=CLAUDE_SID, cursor_version='1.2'),
        {**claude('PreToolUse', tool_name='Read', tool_use_id='toolu_3'), 'env': {'AMAIL_DEBUG': '1'}},
        # a Codex session's turn, with a sub-agent's thread under it
        codex('SessionStart', cwd='{REPO}'),
        codex('UserPromptSubmit', cwd='{REPO}'),
        sub('PreToolUse', tool_name='Bash', tool_use_id='call-1', cwd='{ROOT}/elsewhere'),
        cmd('--as', 'lead', 'send', 'codex-555555', 'are you done?'),
        sub('PostToolUse', tool_name='Bash', tool_use_id='call-1'),
        sub('PermissionRequest', tool_name='Bash', tool_input={'command': 'rm -r out'}, tool_use_id='call-2'),
        cmd('status', 'codex-555555'),
        sub('PostToolUse', tool_name='Read', tool_use_id='call-9'),
        sub('PostToolUse', tool_name='Bash', tool_input={'command': 'rm -r out'}, tool_use_id='call-2'),
        sub('Stop', last_assistant_message='the sub-agent is done'),
        codex('PreToolUse', tool_name='apply_patch', tool_use_id='call-3'),
        codex('PostToolUse', tool_name='apply_patch', tool_use_id='call-3'),
        sub('SessionEnd'),
        codex('Stop', last_assistant_message='Merged abc123.'),
        # another Codex session's turn, in another project
        other('SessionStart', cwd='{REPO2}'),
        cmd('--as', 'lead', 'send', 'codex-cccccc', 'hi there'),
        other('UserPromptSubmit', prompt='go'),
        other('PreToolUse', tool_name='Bash', tool_input={'command': 'ls'}),
        other('PostToolUse', tool_name='Bash', tool_input={'command': 'ls'}),
        other('Stop', last_assistant_message='Listed the folder.'),
        {'argv': ['hook', 'codex'], 'stdin': 'not json'},
        {'argv': ['hook', 'codex'], 'stdin': ''},
        {**other('Stop'), 'env': {'AMAIL_SKIP': '1'}},
        # mail: send, read, wake, wait, ask
        cmd('--as', 'lead', 'send', 'nobody-yet', 'hello'),
        cmd('--as', 'lead', 'send', 'codex-555555', 'a note', '--fyi'),
        cmd('--as', 'lead', 'send', 'codex-555555', 'another note'),
        cmd('--as', 'lead', 'wake', 'codex-555555'), cmd('--as', 'lead', 'wake', 'codex-555555'),
        cmd('--as', 'lead', 'send', 'codex-cccccc', 'stop that', '--block'),
        cmd('--as', 'lead', 'send', 'all', 'hold main'),
        cmd('--as', 'lead', 'send', 'user', 'a word for the person'),
        cmd('--as', 'codex-555555', 'inbox', '--peek'), cmd('--as', 'codex-555555', 'inbox'), cmd('--as', 'codex-555555', 'inbox'),
        cmd('--as', 'lead', 'send', 'x'),
        cmd('--as', 'lead', 'wait', 'codex-555555', '--until', 'it merged'), cmd('--as', 'lead', 'wait', 'ghost'),
        cmd('--as', 'lead', 'wait', '--timeout', '0'),
        cmd('--as', 'lead', 'ask', 'claude-main', 'what is left?'),
        cmd('--as', 'lead', 'ask', 'codex-cccccc', 'what did you list?'),
        cmd('--as', 'lead', 'ask', 'codex-555555', 'can you rebase?', env={'STANDIN_FAIL': '1'}),
        cmd('--as', 'lead', 'send', 'codex-555555', 'one for the queue'),
        cmd('--as', 'lead', 'ask', 'codex-555555', 'and now?'),
        cmd('--as', 'lead', 'ask', 'ghost', 'anyone?'),
        cmd('status'),
        # channels: a project's room, a discussion, calls
        cmd('--as', 'lead', 'post', 'heads up @codex-555555, @ghost and @dataclass: main moves', cwd='{REPO}'),
        codex('UserPromptSubmit', cwd='{REPO}'),
        cmd('--as', 'lead', 'topic', 'Tabs or spaces', '--invite', 'codex-555555,codex-cccccc', '--max', '3', 'Argue', 'it.', cwd='{REPO}',
            catch=('TOPIC', r'discussion ([0-9a-f]{6})')),
        cmd('--as', 'lead', 'topics'), cmd('--as', 'codex-555555', 'topics', '--all'),
        other('Stop'),
        cmd('--as', 'codex-555555', 'post', '--topic', '{TOPIC}', 'tabs, @codex-cccccc'),
        codex('Stop'),
        cmd('--as', 'codex-cccccc', 'post', '--topic', '{TOPIC}', 'spaces'),
        cmd('--as', 'lead', 'post', '--topic', '{TOPIC}', 'too late'),
        cmd('--as', 'lead', 'read', '--topic', '{TOPIC}'),
        cmd('--as', 'lead', 'topics', '--all'),
        cmd('--as', 'lead', 'topic', 'Second one', '--max', 'many', cwd='{REPO}'),
        cmd('--as', 'lead', 'topic', 'Second one', cwd='{REPO}', catch=('TOPIC2', r'discussion ([0-9a-f]{6})')),
        cmd('--as', 'lead', 'topic', 'close', '{TOPIC2}'), cmd('--as', 'lead', 'topic', 'close', 'zzzzzz'),
        cmd('--as', 'codex-555555', 'read'), cmd('--as', 'codex-555555', 'read', '--all'),
        cmd('--as', 'lead', 'read', '--all', '--to', 'repo'), cmd('--as', 'lead', 'read', '--to', 'nowhere'),
        cmd('--as', 'lead', 'read', '--wait', '0'),
        cmd('--as', 'newbie', 'read', cwd='{REPO2}'),
        cmd('--as', 'lead', 'post', '--to', 'repo2', 'in the other one'),
        cmd('--as', 'lead', 'post'),
        other('PostToolUse', tool_name='Bash'),
        claude('UserPromptSubmit', prompt='next'),
        # tasks
        cmd('--as', 'lead', 'task', 'add', 'Ship', 'the', 'release', '--now', 'building', '--next', 'tag it', cwd='{REPO}',
            catch=('TASK', r'task (t-[0-9a-f]{6})')),
        cmd('--as', 'lead', 'task', 'add', 'Write the notes', '--status', 'doing', cwd='{REPO}', catch=('TASK2', r'task (t-[0-9a-f]{6})')),
        cmd('--as', 'lead', 'task', cwd='{REPO}'), cmd('--as', 'lead', 'task', 'all', '--to', 'repo'),
        cmd('--as', 'lead', 'task', 'show', '{TASK}'),
        cmd('--as', 'codex-555555', 'task', 'start', '{TASK}'),
        cmd('--as', 'codex-555555', 'task', 'update', '{TASK}', '--now', 'tests pass', '--decided', 'db: sqlite', '--result', 'built'),
        cmd('--as', 'codex-555555', 'task', 'update', '{TASK}'),
        cmd('--as', 'lead', 'task', 'search', 'sqlite'), cmd('--as', 'lead', 'task', 'search'),
        codex('SessionStart', cwd='{REPO}', source='resume'),
        cmd('--as', 'codex-555555', 'task', 'leave', '{TASK}'),
        cmd('--as', 'codex-555555', 'task', 'done', '{TASK}', '--result', 'shipped'),
        cmd('--as', 'lead', 'task', 'drop', '{TASK2}', '--now', 'not needed'),
        cmd('--as', 'lead', 'task', 'update', '{TASK2}', '--status', 'nonsense'),
        cmd('--as', 'lead', 'task', 'show', 't-nosuch'), cmd('--as', 'lead', 'task', 'show', '{TASK}'),
        cmd('--as', 'lead', 'task', 'all', cwd='{REPO}'), cmd('--as', 'lead', 'task', cwd='{REPO}'),
        cmd('task', 'add', 'From the shell', cwd='{REPO}', env={'AMAIL_CLAUDE_SESSIONS': '{ROOT}/none'}),
        # the push lock
        cmd('--as', 'lead', 'lock', '{REPO}', '--note', 'releasing'),
        cmd('--as', 'other', 'lock', '{REPO}', '--branch', 'main'),
        cmd('locks'),
        {'argv': ['prepush'], 'stdin': 'refs/heads/main 1111 refs/heads/main 2222\n', 'cwd': '{REPO}', 'env': {'AMAIL_NAME': 'other'}},
        {'argv': ['prepush'], 'stdin': 'refs/heads/x 1111 refs/heads/feature 2222\n', 'cwd': '{REPO}', 'env': {'AMAIL_NAME': 'other'}},
        {'argv': ['prepush'], 'stdin': 'refs/heads/main 1111 refs/heads/main 2222\n', 'cwd': '{REPO}', 'env': {'AMAIL_NAME': 'lead'}},
        cmd('--as', 'other', 'unlock', '{REPO}'), cmd('--as', 'lead', 'unlock', '{REPO}'), cmd('--as', 'lead', 'unlock', '{REPO}'),
        cmd('locks'), cmd('--as', 'lead', 'lock', '{ROOT}/elsewhere'),
        # a page shown
        cmd('--as', 'lead', 'show', 'http://127.0.0.1:3000/app', '--name', 'console', '--for', 'The App', cwd='{REPO}'),
        cmd('--as', 'lead', 'show', 'https://u:p@x.example/'), cmd('--as', 'lead', 'show'),
        # sturnus running: its view, its routing, its watches
        {'deck': {'sessions': {
            'codex-555555': {'name': 'codex-555555', 'kind': 'codex', 'label': 'working', 'state': 'working', 'since': 'NOW', 'at': 'NOW',
                             'title': 'the release', 'summary': 'rebasing', 'where': 'repo'},
            'claude-main': {'name': 'claude-main', 'kind': 'claude', 'label': 'needs you', 'state': 'waiting', 'since': 'NOW'},
            'kid': {'name': 'kid', 'kind': 'codex', 'label': 'working', 'state': 'working', 'parent': 'codex-555555', 'since': 'NOW'},
            'old': {'name': 'old', 'state': 'quiet'}},
            'reports': {'codex-555555': {'at': 'NOW', 'goal': 'ship', 'done': ['built'], 'decisions': [{'by': 'user', 'what': 'sqlite'}],
                                         'now': 'tagging', 'next': ['push'], 'refs': ['PR 7']}}}},
        cmd('status'), cmd('status', 'codex-555555'), cmd('status', 'codex-cccccc'),
        cmd('--as', 'lead', 'send', 'all', 'routed by sturnus'),
        cmd('--as', 'lead', 'send', 'codex-cccccc', 'wake up?'),
        cmd('--as', 'lead', 'wait', 'kid'),
        cmd('--as', 'lead', 'ask', 'claude-main', 'are you there?'),
        cmd('--as', 'lead', 'show', 'http://127.0.0.1:3000/', cwd='{REPO}'),
        cmd('--as', 'lead', 'wake', 'codex-555555'),
        cmd('--as', 'codex-555555', 'task', cwd='{REPO}'),
        # (sturnus places a session: its project another than its folder's, and a workspace; it moves off the old one)
        {'deck': {'sessions': {'codex-555555': {'name': 'codex-555555', 'kind': 'codex', 'label': 'working', 'state': 'working', 'since': 'NOW',
                                                'project': {'key': '{KEY_REPO2}', 'name': 'repo2', 'path': '{REPO2}', 'kind': 'project'},
                                                'workspace': {'key': '{KEY_WS}', 'name': 'the-room', 'path': '{ROOT}', 'kind': 'workspace'}}}}},
        codex('UserPromptSubmit', cwd='{REPO}'),
        cmd('--as', 'codex-555555', 'post', '--to', 'workspace', 'for the whole room'),
        cmd('--as', 'lead', 'post', '--to', 'workspace', 'not placed'),
        cmd('--as', 'lead', 'post', '--to', 'the-room', 'by its name'),
        cmd('--as', 'lead', 'task', 'add', 'Room work', '--to', 'the-room'),
        cmd('--as', 'lead', 'post', '--to', 'repo2', 'in repo2 again'),
        codex('SessionStart', cwd='{REPO}', source='clear'),
        cmd('--as', 'codex-555555', 'read', '--all'),
        cmd('--as', 'codex-555555', 'task'),
        cmd('--as', 'codex-555555', 'topics', '--all'),
        {'deck': None},
        # a session renamed, and its end
        cmd('--as', 'codex-cccccc', 'rename', 'codex-renamed'), cmd('--as', 'codex-renamed', 'rename', 'codex-555555'),
        cmd('--as', 'codex-renamed', 'rename', 'bad name'), cmd('--as', 'nobody', 'rename', 'somebody'),
        cmd('--as', 'codex-renamed', 'inbox'),
        other('SessionEnd'), codex('SessionEnd'), claude('SessionEnd', reason='exit'),
        cmd('status'),
        # installing: the hooks in (twice: once), the person's status line run through amail's, all of it out again
        cmd('install'), cmd('install'), cmd('uninstall'), cmd('uninstall'), cmd('install'),
        cmd('install-git', '{REPO}'), cmd('install-git', '{REPO}'), cmd('uninstall-git', '{REPO}'), cmd('uninstall-git', '{REPO}'),
        cmd('install-git', '{ROOT}/elsewhere'),
        # Claude Code's status line: the limits and the cost noted, then the command it stands in front of
        # (one session, answered between any two of these: the Rust takes its word for the account's from the second
        # time it sees it on, and of two that take turns each sees it twice in four)
        {'argv': ['statusline', 'cat; exit 3'], 'stdin': 'PAY'},
        {'argv': ['statusline'], 'stdin': 'PAY'},
        {'argv': ['statusline', 'cat'], 'stdin': 'PAY'},
        {'argv': ['statusline'], 'stdin': 'PAY'},
        {'argv': ['statusline', 'echo mine'], 'stdin': '{"version": "2.1.330"}'},
        {'argv': ['statusline', 'echo still; cat >/dev/null'], 'stdin': 'not json'},
        *[{'argv': ['statusline'], 'stdin': 'PAY', 'env': {'CLAUDE_CONFIG_DIR': '{ROOT}/other-sign-in'}}] * 4,
        {'argv': ['statusline', 'echo mine'], 'stdin': json.dumps({'session_id': 'sess-cost-0001', 'cost': {'total_cost_usd': 1.25}})},
        {'argv': ['statusline', 'echo mine'], 'stdin': json.dumps({'session_id': 'sess-cost-0001', 'cost': {'total_cost_usd': 2.0}})},
        {'argv': ['statusline', 'echo mine'], 'stdin': json.dumps({'session_id': 'sess-cost-0001', 'cost': {'total_cost_usd': 0.5}})},
        {'argv': ['statusline', 'echo mine'], 'stdin': json.dumps({'session_id': '../../x', 'cost': {'total_cost_usd': 1.0}})},
        # (by a key: the Rust gives a session of the account's the account's limits, which the Python does not)
        {'argv': ['statusline', 'wc -c; exit 4'], 'stdin': 'BIG', 'env': {'ANTHROPIC_API_KEY': 'made-up'}},
    ]


APP_SERVER = '''# a made-up Codex app-server: amail's hook untrusted in its list; trusting it notes it in config.toml
import json, os, sys
toml = os.path.expanduser('~/.codex/config.toml')
hooks = [{'hooks': [{'key': 'amail:1', 'command': os.path.expanduser('~/.local/bin/amail hook codex'), 'trustStatus': 'untrusted', 'currentHash': 'h-1'},
                    {'key': 'other:1', 'command': 'say hi', 'trustStatus': 'trusted', 'currentHash': 'h-other'}]}]
for line in sys.stdin:
    m = json.loads(line)
    if m.get('id') == 2:
        print(json.dumps({'id': 2, 'result': {'data': hooks}}), flush=True)
    elif m.get('id') == 3:
        with open(toml, 'a') as t:
            for k, v in m['params']['edits'][0]['value'].items():
                t.write(f'\\n[hooks.state."{k}"]\\ntrusted_hash = "{v["trusted_hash"]}"\\n')
        print(json.dumps({'id': 3, 'result': {}}), flush=True)
'''


def pay(root, conf, took):
    """What Claude Code hands its status line, of the session of the sign-in in CONF whose answers took TOOK ms in all."""
    t = time.time()
    return json.dumps({'version': '2.1.326', 'model': {'display_name': 'Fable 5.2'}, 'session_id': 'sess-other-0001' if conf else 'sess-usual-0001',
                       'transcript_path': os.path.join(root, 'transcripts', 'claude.jsonl'), 'cost': {'total_api_duration_ms': took}, 'rate_limits': {
        'five_hour': {'used_percentage': 23.5, 'resets_at': t + 600}, 'seven_day': {'used_percentage': 41.2, 'resets_at': t + 6000}}})


def git(*a, cwd):
    subprocess.run(['git', *a], cwd=cwd, check=True, capture_output=True,
                   env={**os.environ, 'GIT_CONFIG_GLOBAL': '/dev/null', 'GIT_CONFIG_NOSYSTEM': '1'})


def make_root(root):
    """A home for one run, at ROOT: the same path for every run, so that what is named after a path (a channel's key)
    is named the same, and folders list in the same order."""
    shutil.rmtree(root, ignore_errors=True)
    os.makedirs(root)
    for d in ('home', 'sessions', 'repo', 'repo2', 'transcripts', 'elsewhere'):
        os.makedirs(os.path.join(root, d))
    for r in ('repo', 'repo2'):
        git('init', '-q', cwd=os.path.join(root, r))
    # (the person's own settings: a status line and a hook of their own, which installing leaves as they are)
    os.makedirs(os.path.join(root, 'home', '.claude'))
    os.makedirs(os.path.join(root, 'home', '.codex'))
    with open(os.path.join(root, 'home', '.codex', 'config.toml'), 'w') as f:
        f.write('model = "made-up"\n\n[hooks.state."other:1"]\ntrusted_hash = "h-other"\n')
    with open(os.path.join(root, 'home', '.claude', 'settings.json'), 'w') as f:
        json.dump({'model': 'opus', 'statusLine': {'type': 'command', 'command': "/usr/bin/python3 $HOME/sl.py --wide 'a b'", 'padding': 0},
                   'hooks': {'Stop': [{'hooks': [{'type': 'command', 'command': 'say done'}]}]}}, f, indent=2)
    # (a made-up account signed in to Claude Code, and another at a place of its own)
    os.makedirs(os.path.join(root, 'other-sign-in'))
    for d, who in (('home', 'made-up-one'), ('other-sign-in', 'made-up-two')):
        with open(os.path.join(root, d, '.claude.json'), 'w') as f:
            json.dump({'oauthAccount': {'accountUuid': who}}, f, indent=2)
    with open(os.path.join(root, 'conf.json'), 'w') as f:
        json.dump({'addons': {'recorder': {'on': True, 'events': ['session_start', 'turn_end', 'session_end']}}}, f)
    now_ms = int(time.time() * 1000)
    # (Claude Code's own list: one live session of a person's (this driver's process stands for it), one ended, one a `claude -p`)
    for pid, s in ((os.getpid(), {'name': 'claude-main', 'sessionId': CLAUDE_SID, 'status': 'busy', 'cwd': os.path.join(root, 'repo'),
                                   'kind': 'interactive', 'entrypoint': 'cli', 'updatedAt': now_ms, 'statusUpdatedAt': now_ms}),
                   (4000000, {'name': 'gone-one', 'sessionId': 'gone', 'status': 'idle'}),
                   (os.getppid(), {'name': 'a-script', 'sessionId': 'sdk', 'status': 'busy', 'entrypoint': 'sdk-cli'})):
        with open(os.path.join(root, 'sessions', f'{pid}.json'), 'w') as f:
            json.dump({'pid': pid, **s}, f)
    tr = os.path.join(root, 'transcripts')
    with open(os.path.join(tr, 'claude.jsonl'), 'w') as f:
        f.write(json.dumps({'type': 'user', 'message': {'role': 'user', 'content': 'fix the build'}}) + '\n')
        f.write(json.dumps({'type': 'assistant', 'message': {'role': 'assistant', 'content': [
            {'type': 'tool_use', 'name': 'Bash'}, {'type': 'text', 'text': 'Fixed:   the  build\npasses now.'}]}}) + '\n')
        f.write('not json\n')
    for name, meta in ((f'rollout-2026-01-01T00-00-00-{CODEX_ROOT}.jsonl', {'id': CODEX_ROOT, 'session_id': CODEX_ROOT, 'thread_source': 'user'}),
                       (f'rollout-2026-01-01T00-00-01-{CODEX_CHILD}.jsonl', {'id': CODEX_CHILD, 'parent_thread_id': CODEX_ROOT, 'thread_source': 'subagent'})):
        with open(os.path.join(tr, name), 'w') as f:
            f.write(json.dumps({'type': 'session_meta', 'payload': meta}) + '\n')
    return root


def environ(root, standin, extra):
    env = {k: v for k, v in os.environ.items() if not k.startswith(('ZELLIJ', 'TMUX', 'AMAIL_', 'CODEX_', 'CURSOR_', 'CLAUDE_', 'STURNUS_'))}
    env.update(HOME=os.path.join(root, 'home'), AMAIL_HOME=os.path.join(root, 'mail'), STURNUS_CONF=os.path.join(root, 'conf.json'),
               STURNUS_CACHE=os.path.join(root, 'cache'), STURNUS_TASKS=os.path.join(root, 'state', 'tasks.db'),
               AMAIL_CLAUDE_SESSIONS=os.path.join(root, 'sessions'), ZELLIJ_SOCKET_DIR=os.path.join(root, 'zj'),
               TMUX_TMPDIR=os.path.join(root, 'tmux'), PATH=standin + os.pathsep + os.environ.get('PATH', ''))
    env.update(extra)
    return env


def fill(s, root, caught):
    s = s.replace('{ROOT}', root).replace('{REPO2}', os.path.join(root, 'repo2')).replace('{REPO}', os.path.join(root, 'repo'))
    s = s.replace('{TR}', os.path.join(root, 'transcripts'))
    for k, v in caught.items():
        s = s.replace('{' + k + '}', v)
    return s


def run(impls, root, standin):
    """Run every step, each by the implementation its turn names (IMPLS: a list of commands, used in turn)."""
    caught, out = {}, []
    for i, st in enumerate(steps()):
        if 'deck' in st:
            f = os.path.join(root, 'mail', 'deck.json')
            if st['deck'] is None:
                os.remove(f)
            else:
                now = time.time()
                key = lambda kind, p: f'{kind}-{hashlib.sha1(os.path.realpath(p).encode()).hexdigest()[:12]}'
                text = json.dumps({'at': now, **st['deck']}).replace('"NOW"', repr(now))
                text = fill(text.replace('{KEY_REPO2}', key('p', os.path.join(root, 'repo2', '.git'))).replace('{KEY_WS}', key('w', root)), root, caught)
                os.makedirs(os.path.dirname(f), exist_ok=True)
                with open(f, 'w') as w:
                    w.write(text)
            out.append(None)
            continue
        prog = impls[i % len(impls)]
        # (a step the Rust is asked in its own words: the Rust is the one program run without an interpreter)
        argv = [fill(a, root, caught) for a in (st['rust'] if 'rust' in st and len(prog) == 1 else st['argv'])]
        stdin = pay(root, 'env' in st, i) if st.get('stdin') == 'PAY' else fill(st.get('stdin', ''), root, caught)
        if stdin == 'BIG':  # (more than a pipe holds with nobody reading)
            stdin = json.dumps({'version': '2.1.326', 'pad': 'x' * 70000})
        env = environ(root, standin, {k: fill(v, root, caught) for k, v in st.get('env', {}).items()})
        r = subprocess.run(prog + argv, input=stdin.encode(), capture_output=True, env=env, timeout=120,
                           cwd=fill(st.get('cwd', '{ROOT}'), root, caught))
        stdout, stderr = r.stdout.decode('utf-8', 'replace'), r.stderr.decode('utf-8', 'replace')
        if st.get('catch'):
            m = re.search(st['catch'][1], stdout)
            if m:
                caught[st['catch'][0]] = m.group(1)
        if len(prog) > 1:
            stdout = without_cursor(stdout)
        out.append({'argv': argv, 'code': r.returncode, 'stdout': stdout, 'stderr': stderr})
    return out


# ---------- what is compared, put in words ----------

class Names:
    """What generated names stand for, in one run's home: tasks by their title, discussions by theirs, channels by
    their name."""

    def __init__(self, root):
        self.root, self.map = root, {}
        mail = os.path.join(root, 'mail')
        for k in sorted(os.listdir(os.path.join(mail, 'channels'))) if os.path.isdir(os.path.join(mail, 'channels')) else []:
            meta = load(os.path.join(mail, 'channels', k, 'meta.json')) or {}
            self.map[k] = f'chan:{meta.get("name")}'
            tdir = os.path.join(mail, 'channels', k, 'topics')
            for f in os.listdir(tdir) if os.path.isdir(tdir) else []:
                t = load(os.path.join(tdir, f))
                if f.endswith('.json') and isinstance(t, dict):
                    self.map[t['id']] = f'topic:{t.get("title")}'
        db = os.path.join(root, 'state', 'tasks.db')
        if os.path.exists(db):
            with sqlite3.connect(db) as c:
                for tid, title in c.execute('SELECT id, title FROM tasks'):
                    self.map[tid] = f'task:{title}'

    def text(self, s):
        s = s.replace(self.root, '<ROOT>').replace(self.root.replace('/private/', '/', 1), '<ROOT>')
        s = re.sub(r't-[0-9a-f]{6}|[pdw]-[0-9a-f]{12}|(?<![0-9a-f])[0-9a-f]{6}(?![0-9a-f])', lambda m: self.map.get(m.group(0), m.group(0)), s)
        # (what stands in front of the stable path: the Python's interpreter; the Rust's `exec`, for a status line)
        s = re.sub(r'(?:\S*python[0-9.]*|\bexec) (?=<ROOT>/home/\.local/bin/amail\b)', '', s)
        s = re.sub(r'\b[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}\b', 'UUID4', s)
        s = NEAR_NOW.sub('T', s)
        s = re.sub(r'\b\d{4}-\d{2}-\d{2}\b', 'DATE', s)
        s = re.sub(r'\b\d{2}:\d{2}\b', 'HH:MM', s)
        s = re.sub(r'\b[A-Z][a-z]{2} [A-Z][a-z]{2} [ \d]\d HH:MM:\d\d \d{4}\b', 'CTIME', s)
        s = re.sub(r' *\b(\d+h\d\dm|\d+m|\d+s)\b', ' AGO', s)
        return s

    def value(self, v, key=None):
        if isinstance(v, dict):
            return {self.text(k): self.value(x, k) for k, x in v.items()}
        if isinstance(v, list):
            out = [self.value(x) for x in v]
            return sorted(out, key=json.dumps) if key in ('ids', 'members') else out
        if isinstance(v, bool) or v is None:
            return v
        if isinstance(v, (int, float)):
            return 'T' if 1.5e9 <= v <= 2.5e9 or 1.5e12 <= v <= 2.5e12 else v
        if isinstance(v, str):
            if re.fullmatch(r'[0-9a-f]{8,12}', v):  # (before anything else: an id of digits only is still an id)
                return 'ID'
            s = self.text(v)
            return 'ID' if re.fullmatch(r'[0-9a-f]{8,12}', s) else s
        return v

    def name(self, rel):
        parts, top = [], rel.split(os.sep)[0]
        for p in rel.split(os.sep):
            stem, ext = os.path.splitext(p)
            if stem in self.map:
                p = self.map[stem] + ext
            elif top == 'addons':
                p = re.sub(r'^\d{16,20}-\d+\.json$', 'NS-PID.json', p)
            elif top == 'shows':
                p = re.sub(r'^\d+\.\d{3}-\d+\.json$', 'T-PID.json', p)
            elif top == 'task-ops':
                p = re.sub(r'^\d{16,20}-[0-9a-f]{6}\.json$', 'NS-ID.json', p)
            elif top == 'watches':
                p = re.sub(r'^[0-9a-f]{10}\.json$', 'ID.json', p)
            else:
                p = re.sub(r'^\d+\.\d{6}-[0-9a-z]+\.json$', 'T-ID.json', p)
            parts.append(p)
        return '/'.join(parts)


def load(f):
    try:
        with open(f) as o:
            return json.load(o)
    except (OSError, ValueError):
        return None


def left(root):
    """What a run left: its mailbox's folders, its files (JSON as values; whether each is written to the character as the
    Python writes it), and its task store's rows."""
    names = Names(root)
    mail = os.path.join(root, 'mail')
    dirs, files, form = set(), [], []
    # (the home's Library is Python's own: macOS's python3 keeps its byte code there)
    walk = [(d, ds, fs, mail) for d, ds, fs in os.walk(mail)] + [
        (d, ds, fs, root) for d, ds, fs in os.walk(os.path.join(root, 'home')) if not os.path.relpath(d, root).startswith('home/Library')]
    for d, ds, fs, top in walk:
        rel = os.path.relpath(d, top)
        if top == mail and (rel.split(os.sep)[0] == GUARD or rel == SAID):
            continue
        dirs.add(names.name(rel))
        for f in fs:
            p = os.path.join(d, f)
            if p == os.path.join(mail, CLOSED):
                continue
            r = names.name(os.path.relpath(p, top))
            if f.endswith(('.json', '.json.amail-bak')):
                with open(p, encoding='utf-8') as o:
                    text = o.read()
                try:
                    v = json.loads(text)
                except ValueError:
                    files.append((r, 'TEXT', text))
                    continue
                ascii_ = r.startswith(('limits/', 'costs/'))
                if r.startswith('home/'):
                    if not r.endswith('.amail-bak') and text != json.dumps(v, ensure_ascii=False, indent=2):
                        form.append(r)
                elif text != json.dumps(v, ensure_ascii=ascii_):
                    form.append(r)
                if r.startswith('board/') and isinstance(v, dict):
                    for k in PERSON_AT:
                        v.pop(k, None)
                if r.startswith('limits/') and isinstance(v, dict):
                    v.pop(WHO, None)
                    for w in v.get('windows', {}).values():
                        w.pop(HEARD_LAST, None)
                files.append((r, 'JSON', json.dumps(names.value(v), sort_keys=True, ensure_ascii=False)))
            elif f.endswith('.log'):
                with open(p) as o:
                    files.append((r, 'LOG', len(o.read().splitlines())))
            else:
                try:
                    with open(p, encoding='utf-8') as o:
                        files.append((r, 'TEXT', names.text(o.read())))
                except ValueError:  # (not text: its size)
                    files.append((r, 'FILE', os.path.getsize(p)))
    rows = {}
    db = os.path.join(root, 'state', 'tasks.db')
    if os.path.exists(db):
        with sqlite3.connect(db) as c:
            for table, order in (('tasks', 'title'), ('task_sessions', 'name'), ('task_log', 'rowid'), ('task_meta', 'key')):
                cur = c.execute(f'SELECT * FROM {table} ORDER BY {order}')
                cols = [d[0] for d in cur.description]
                out = []
                for r in cur:
                    row = {}
                    for k, v in zip(cols, r):
                        if k in ('decisions', 'results', 'held') and isinstance(v, str):
                            v = json.loads(v)
                        row[k] = names.value(v, k)
                    out.append(json.dumps(row, sort_keys=True, ensure_ascii=False))
                rows[table] = out if table == 'task_log' else sorted(out)
    return {'dirs': sorted(dirs), 'files': sorted(files, key=lambda x: (x[0], str(x[2]))), 'rows': rows}, sorted(form), names


# Added after the Python: `amail pack` (a project's package handed to sturnus) and `amail file` (a file made for the
# person to read, kept with its matter). The Python has no such commands, so their lines of the help are this
# program's alone: they are taken out of the help as printed (an entry is its line and the indented lines under it),
# and the rest of the help is compared to the character as before. crates/mail/tests/pack.rs and
# crates/mail/tests/file.rs hold the commands and their lines of the help. `reference/` is unchanged.
ADDED = ('  amail pack ', '  amail file ')
# The Rust `amail` keeps the mailbox the person's alone (`own_home`, crates/mail/src/lib.rs: the Python left it open
# to be read by every user of the machine), and leaves an empty file in it that says every folder and file inside
# was closed once. It is not compared; crates/mail/src/lib.rs holds its test.
CLOSED = '.closed'
# The guards against mail that runs on between sessions (crates/mail/src/guard.rs, docs/design/briefs/51-mail-guards.md;
# the Python has none): the Rust keeps each sender's mails and posts of the last day in the mailbox (`guard/`), notes on
# a session's board entry when the person last spoke to it (`person_at`; and `said_at`, when they spoke to it itself, in
# words and not to everyone, briefs 60 and 68; and `named_at`, since when it has the name it has; and `may_at`, what an
# entry of 0.59.0 or before had of that: all of which the Python keeps as it keeps any field it does not know), and has a
# line of help on them under `amail send` and one under `amail inbox` (`ADDED_LINES`). None of them is compared: the folder
# and the fields are left out, the lines taken out of the help as printed. No step here
# comes near a guard's numbers, so what is sent and handed over is compared as before; crates/mail/tests/guard.rs
# holds the guards.
GUARD = 'guard'
PERSON_AT = ('person_at', 'said_at', 'named_at', 'may_at')
# An account's limits, since 0.60.0: the Rust notes whose they are and when a figure was last heard, and beside them,
# by session, what each says and by which answer (`limits/said/`): the Python has none of the three. They are not
# compared, and the rest of an account's file is (tests/contract/test_statusline.py holds whose word is taken when).
WHO, HEARD_LAST, SAID = 'who', 'seen', os.path.join('limits', 'said')
ADDED_LINES = (' ' * 30 + 'The same text again or a burst is not sent; two sessions mailing on are held for the person\n',
               ' ' * 30 + 'held mail too, which otherwise waits until the person speaks to you or to its sender\n')
HELP_HEAD = 'amail - mail and a status board'
# The deck's built-in plugins (crates/deck/src/builtins.rs; the Python has none) bring commands of their own to the
# `amail` of the one program: `amail app ...` of the apps plugin (crates/apps). While a plugin is on, the help ends
# with a block of its commands (`ADDED_TAIL` begins it); crates/apps/tests/apps.rs holds the commands themselves.
ADDED_TAIL = "\nFrom sturnus's built-in plugins"
# `amail workflow ...` (crates/deck/src/matters/flows_cli.rs, new in 0.45.2): the files a team follows, listed after the
# mailbox's own commands and before the plugins'. The Python's help ends before it.
ADDED_TEAMS = '\nTeams (a goal done by several sessions at once'
# What a session is told at its start (brief 50, after 0.49.0): the Rust's paragraph is short and says the rest is
# `amail help TOPIC`'s, where the Python's said each command; the two are each put in the same words here, the
# session's name kept (crates/mail/tests/help.rs holds the Rust's to the letter). After the tasks' sentence, which both
# say alike, the Rust says one sentence of triggers (`ADDED_TRIGGERS`: the mailbox's own clauses, and with the one
# program the teams' and the plugins'), taken out; and, with the one program and a deck running, the record's clause
# before it (`ADDED_KNOW_INTRO`; crates/deck/tests/know.rs holds it). Plain or inside JSON.
PY_INTRO = re.compile(r'\[amail\] You are (\\?"[^"\\]*\\?") on amail, the mailbox shared by .*? in a card they use '
                      r'there\.', re.S)
RUST_INTRO = re.compile(r'\[amail\] You are (\\?"[^"\\]*\\?") on amail, the mailbox of the .*? is said in full by '
                        r'amail help TOPIC, when you need it\.', re.S)
SAME_INTRO = r'[amail] You are \1 on amail: the start (put in the same words).'
ADDED_TRIGGERS = re.compile(r' Also here \(amail help NAME\): .*?\)\.', re.S)
ADDED_KNOW_INTRO = re.compile(r' What earlier sessions did, decided and learned is kept: amail find WORDS .*? leaves a '
                              r'note for the next session\.(?: This project has [0-9a-z ]+: amail find --here\.)?', re.S)


# Cursor is no agent of the Rust's any more (after 0.54.0): the Python's `amail` still names it in its help and in what
# an install says (no home here has a ~/.cursor, so it is that one line). These words are taken out of the Python's
# answers, and of nothing the Rust says; crates/mail/tests/cursor_gone.rs holds what the Rust still does about Cursor.
PY_CURSOR = (
    ('for the Claude Code, Codex and Cursor sessions on this machine.', 'for the Claude Code and Codex sessions on this machine.'),
    ('. An idle Cursor\n' + ' ' * 30 + 'session answers at once from a copy of its chat (its own chat is not touched)', ''),
    ('Claude Code, Codex and Cursor; Claude Code\'s status line', 'Claude Code and Codex; Claude Code\'s status line'),
    ('  amail hook claude|codex|cursor   (run by', '  amail hook claude|codex     (run by'),
    ("own name, codex-..., cursor-...).", "own name, codex-...)."),
    ("writable from Codex's and Cursor's sandboxes).", "writable from Codex's sandbox)."),
    ('Cursor: not here\n', ''),
)


def without_cursor(text):
    for a, b in PY_CURSOR:
        text = text.replace(a, b)
    return text


def without_added(text):
    """The help without the entries of commands the Python does not have; what a hook prints with the start's
    paragraph put in the same words and without the sentences the Python does not say."""
    text = PY_INTRO.sub(SAME_INTRO, text)
    text = RUST_INTRO.sub(SAME_INTRO, text)
    text = ADDED_TRIGGERS.sub('', ADDED_KNOW_INTRO.sub('', text))
    if not text.startswith(HELP_HEAD):
        return text
    for line in ADDED_LINES:
        text = text.replace(line, '')
    for tail in (ADDED_TEAMS, ADDED_TAIL):
        if tail in text:
            text = text[:text.index(tail)]
    out, skip = [], False
    for line in text.split('\n'):
        if line.startswith('  amail '):
            skip = line.startswith(ADDED)
        elif skip and not line.startswith(' ' * 30):
            skip = False
        if not skip:
            out.append(line)
    return '\n'.join(out)


def said(out, names):
    """What each step printed, put in words."""
    res = []
    for s in out:
        if s is None:
            res.append(None)
            continue
        err = s['stderr']
        res.append({'argv': [names.text(a) for a in s['argv']], 'code': s['code'],
                    'stdout': without_added(names.text(s['stdout'])),
                    'stderr': None if 'Traceback' in err else names.text(err)})
    return res


def compare(a, b, label, limit=12):
    bad = []
    for i, (x, y) in enumerate(zip(a['said'], b['said'])):
        if x is None or y is None:
            continue
        for k in ('code', 'stdout', 'stderr'):
            if k == 'stderr' and (x[k] is None or y[k] is None):
                continue
            if x[k] != y[k]:
                bad.append(f'{label}: step {i} {" ".join(x["argv"])[:120]}: {k} differs\n  python: {x[k]!r}\n  other:  {y[k]!r}')
    for k in ('dirs', 'rows'):
        if a['left'][k] != b['left'][k]:
            if k == 'dirs':
                bad.append(f'{label}: folders differ: only python {sorted(set(a["left"][k]) - set(b["left"][k]))}, only other {sorted(set(b["left"][k]) - set(a["left"][k]))}')
            else:
                for t in a['left'][k]:
                    if a['left'][k][t] != b['left'][k].get(t):
                        bad.append(f'{label}: table {t} differs\n  python: {a["left"][k][t]}\n  other:  {b["left"][k].get(t)}')
    fa, fb = a['left']['files'], b['left']['files']
    if fa != fb:
        only_a = [f for f in fa if f not in fb]
        only_b = [f for f in fb if f not in fa]
        bad.append(f'{label}: files differ:\n  only python: {only_a[:8]}\n  only other:  {only_b[:8]}')
    for f in b['form']:
        bad.append(f'{label}: {f} is not written as the Python writes it')
    for line in bad[:limit]:
        print(line, file=sys.stderr)
    if len(bad) > limit:
        print(f'... and {len(bad) - limit} more', file=sys.stderr)
    return not bad


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--rust', required=True)
    ap.add_argument('--keep', action='store_true')
    ap.add_argument('--show', action='store_true', help="print what each step printed (the Python's run, put in words)")
    a = ap.parse_args()
    py, rs = ['/usr/bin/python3' if os.path.exists('/usr/bin/python3') else sys.executable, AMAIL], [os.path.abspath(a.rust)]
    standin = tempfile.mkdtemp(prefix='amail-standin-')
    for n in ('claude', 'codex', 'pi', 'cursor-agent', 'zellij', 'tmux'):
        with open(os.path.join(standin, n), 'w') as f:
            f.write('#!/bin/sh\n')
            if n == 'codex':  # (a thread queued into: it says so, unless told to fail; its app-server: a made-up one)
                f.write('[ "$1" = queue ] && [ -z "$STANDIN_FAIL" ] && { echo "queued"; exit 0; }\n')
                f.write(f'[ "$1" = app-server ] && exec /usr/bin/python3 -I {os.path.join(standin, "app_server.py")}\n')
            f.write(f'echo "a stand-in {n}: no real agent is started" >&2\nexit 1\n')
        os.chmod(os.path.join(standin, n), 0o755)
    with open(os.path.join(standin, 'app_server.py'), 'w') as f:
        f.write(APP_SERVER)
    runs, kept = {}, []
    parent = os.path.realpath(tempfile.mkdtemp(prefix='amail-differ-'))
    root = os.path.join(parent, 'home-of-a-run')
    try:
        for label, impls in (('python', [py]), ('rust', [rs]), ('python, rust in turn', [py, rs]), ('rust, python in turn', [rs, py])):
            make_root(root)
            out = run(impls, root, standin)
            lf, form, names = left(root)
            if a.keep:
                kept.append(os.path.join(parent, label.replace(', ', '-').replace(' ', '-')))
                shutil.copytree(root, kept[-1], symlinks=True)
            runs[label] = {'said': said(out, names), 'left': lf, 'form': form}
            n = sum(1 for s in out if s)
            print(f'{label}: {n} steps run, {len(lf["files"])} files, {sum(len(v) for v in lf["rows"].values())} rows')
        if a.show:
            for i, x in enumerate(runs['python']['said']):
                if x:
                    print(f'--- {i}: amail {" ".join(x["argv"])} -> {x["code"]}\n{x["stdout"]}{x["stderr"] or ""}', end='')
        ok = all([compare(runs['python'], runs[k], k) for k in runs if k != 'python'])
        if runs['python']['form']:
            print(f'python: not as json.dumps writes it: {runs["python"]["form"]}', file=sys.stderr)
        print('amail differ: the same' if ok else 'amail differ: DIFFERENT')
        return 0 if ok else 1
    finally:
        shutil.rmtree(root, ignore_errors=True)
        shutil.rmtree(standin, ignore_errors=True)
        if a.keep:
            print('kept:', kept)
        else:
            shutil.rmtree(parent, ignore_errors=True)


if __name__ == '__main__':
    sys.exit(main())
