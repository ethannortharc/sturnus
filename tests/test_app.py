"""The Sturnus phone app's side of the deck: pairing a phone, its key, and the small view it merges across machines.

    python3 -m unittest discover -s tests

The pairing and view tests run on a temporary folder. The HTTP tests start one trial deck of this checkout on a spare
port with its own config, cache, mailbox and an empty Claude registry; it is stopped by its PID."""
import base64
import errno
import http.server
import importlib.machinery
import importlib.util
import glob
import json
import os
import re
import shutil
import select
import socket
import ssl
import struct
import subprocess
import sys
import tempfile
import threading
import time
import types
import unittest
import unittest.mock
import urllib.error
import urllib.request
import os as _os, sys as _sys
_sys.path.insert(0, _os.path.dirname(_os.path.abspath(__file__)))
import standin  # noqa: E402,F401  (no test starts the real Zellij: see standin.py)

HERE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
TMP = tempfile.mkdtemp(prefix='sturnus-app-')
ENV = dict(STURNUS_CONF=f'{TMP}/conf/config.json', STURNUS_CACHE=f'{TMP}/cache', AMAIL_HOME=f'{TMP}/mail',
           STURNUS_TASKS=f'{TMP}/tasks.db', AMAIL_CLAUDE_SESSIONS=f'{TMP}/none', AMAIL_NAME='app-test')
os.environ.update(ENV)


def load(name):
    loader = importlib.machinery.SourceFileLoader(name, os.path.join(HERE, name))
    module = importlib.util.module_from_spec(importlib.util.spec_from_loader(name, loader))
    loader.exec_module(module)
    return module


S = load('sturnus')
ONCE = {'models': {'bot': {'source': 'none'}}}  # (the bot judging once, as before it looked things up: the tests of what comes of a judging)
PANE = {'mux': 'zellij', 'session': 'work', 'pane': '3'}


def session(**kw):
    s = {'id': 'claude:abc', 'name': 'work-1', 'kind': 'claude', 'state': 'idle', 'since': 50, 'at': 60, 'loc': PANE,
         'title': '', 'summary': '', 'needs_you': '', 'asks': [], 'tool': None, 'tool_at': None, 'tool_end': None, 'born': 10}
    s.update(kw)
    return s


class FakeDeck:
    def __init__(self, sessions):
        self.lock, self.changed = threading.Lock(), threading.Condition()
        self.state = {'sessions': sessions, 'groups': {'work': {'clients': 1}}, 'workspaces': [{'key': 'w1', 'name': 'software'}]}
        self.projects = type('P', (), {'known': {'p1': {'name': 'sturnus'}}})()

    def find(self, sid):
        return next((s for s in self.state['sessions'] if s['id'] == sid), None)


def places(**kw):
    """A deck's state beyond its sessions, as a collect leaves it: workspace w1 with projects p1 and p2, a channel, tasks."""
    works = [{'path': '/r/sturnus', 'branch': 'main', 'main': True, 'dirty': 0, 'at': 100, 'subject': 'Release 0.22'},
             {'path': '/r/wt/old', 'branch': 'old', 'main': False, 'dirty': 0, 'ahead': 1, 'behind': 9, 'at': 50, 'subject': 'Old'},
             {'path': '/r/wt/app', 'branch': 'app-workspaces', 'main': False, 'dirty': 2, 'ahead': 3, 'behind': 0, 'at': 200, 'subject': 'A view'}]
    st = {'workspaces': [{'key': 'w1', 'name': 'software', 'live': 1, 'at': 300, 'projects': ['p2', 'p1']}],
          'projects': {'p1': {'key': 'p1', 'name': 'sturnus', 'git': True, 'live': 1, 'at': 300, 'facts': {'main': 'main', 'tag': 'v0.21.1', 'works': works}},
                       'p2': {'key': 'p2', 'name': 'columba', 'git': True, 'live': 0, 'at': 10, 'facts': None}},
          'digests': {'w1': {'at': 290, 'headline': 'One thing moves', 'items': [{'thing': 'Phone app', 'now': 'a view', 'sessions': ['claude:abc', 'gone:1']},
                                                                                 {'thing': 'Old', 'now': '', 'sessions': ['gone:2']}]}},
          'boards': {'p1': {'key': 'p1', 'name': 'sturnus', 'kind': 'project', 'unread': 2, 'calls': 1, 'last': {'from': 'x', 'text': 'hi', 'at': 280},
                            'topics': [{'id': 't1', 'title': 'Pairing', 'closed': False, 'n': 4, 'at': 270}, {'id': 't2', 'title': 'Done', 'closed': True}]}},
          'tasks': [{'id': 't-1', 'scope': 'p1', 'scope_name': 'sturnus', 'title': 'Phone app', 'status': 'doing', 'shown': 'working', 'now': 'n', 'next': 'x',
                     'at': 300, 'sessions': [{'name': 'work-1', 'sid': 'claude:abc', 'live': True, 'st': 'working', 'title': 'T'}]},
                    {'id': 't-2', 'scope': 'p1', 'scope_name': 'sturnus', 'title': 'Shipped', 'status': 'done', 'at': 10, 'closed': 20, 'sessions': []}],
          'inbox': [{'id': 'abcdef123456', 'from': 'work-1', 'to': 'ethan', 'text': 'Look at this', 'at': 250}],
          'lock_issues': [{'key': '0123456789ab', 'holder': 'gone-1', 'branch': 'main', 'repo': '/r/sturnus', 'since': 100, 'why': 'gone-1 已经退出'}]}
    st.update(kw)
    return st


def lasting(**kw):
    """A deck's sessions that last, as kept_view leaves them in its state: k1 running in the row claude:abc, k2 stopped by
    a restart; workspace s1 over /r (s2 archived); one thing by the clock."""
    st = {'kept': [{'id': 'k2', 'title': 'Old work', 'space': 's1', 'spaced': 0, 'show': '/r/sturnus', 'kind': 'codex', 'name': '', 'branch': 'old',
                    'made': 50, 'at': 200, 'pinned': None, 'archived': None, 'state': 'stopped', 'note': 'It had stopped here', 'nsegs': 1, 'nterms': 1,
                    'live': None, 'conv': 'c2', 'wt': '', 'model': {}, 'term': None, 'ended': {'at': 190, 'why': 'restart'}},
                   {'id': 'k1', 'title': '', 'space': 's1', 'spaced': 0, 'show': '/r/sturnus', 'kind': 'claude', 'name': 'work-1', 'branch': 'main',
                    'made': 100, 'at': 300, 'pinned': None, 'archived': None, 'state': 'running', 'note': '', 'nsegs': 1, 'nterms': 1,
                    'live': 'claude:abc', 'conv': 'c1', 'wt': '/r/sturnus/.claude/worktrees/x', 'model': {'model': 'claude-opus-5-5', 'effort': 'high'},
                    'term': {'n': 1, 'mux': 'zellij', 'grp': 'work', 'pane': '3', 'origin': '', 'began': 40}, 'ended': None}],
          'spaces': [{'id': 's1', 'name': 'Software', 'grp': '', 'archived': None, 'made': 1, 'group': 'work', 'n': 2, 'live': 1,
                      'places': [{'path': '/r', 'show': '/r', 'main': 1, 'there': True}]},
                     {'id': 's2', 'name': 'Put away', 'grp': '', 'archived': 9, 'made': 2, 'group': '', 'n': 0, 'live': 0, 'places': []}],
          'plans': [{'id': 'p-1', 'title': 'Morning build', 'prompt': 'Look at the build', 'kind': 'codex', 'folder': '/r', 'space': 's1',
                     'every': 'daily 09:00', 'live': 1, 'made': 1, 'last': None, 'next': 400, 'runs': [{'kept': 'k2', 'at': 100}]}],
          'recover': ['k2'], 'launch': {'claude': ['claude'], 'codex': ['codex'], 'cursor': ['cursor-agent']}, 'terminal': {'way': 'zellij-tab'},
          'projects': {'p1': {'key': 'p1', 'name': 'sturnus', 'path': '/r/sturnus', 'git': True, 'live': 1, 'at': 300, 'facts': None},
                       'p2': {'key': 'p2', 'name': 'columba', 'path': '/x/columba', 'git': True, 'live': 0, 'at': 10, 'facts': None}},
          'workspaces': [{'key': 'w1', 'name': 'software', 'path': '/r', 'live': 1, 'at': 300, 'projects': ['p1']}]}
    st.update(kw)
    return st


class Pairing(unittest.TestCase):
    def setUp(self):
        if os.path.exists(S.ACCESS):
            os.remove(S.ACCESS)
        self.a = S.Access()

    def test_a_code_pairs_one_phone_once(self):
        code = self.a.pair_code()
        self.assertRegex(code, r'^[A-HJKMNP-Z2-9]{8}$')
        key, msg = self.a.pair(code[:4] + '-' + code[4:].lower(), 'Ethan’s iPhone', 'tailnet')  # (as typed: a dash, any case)
        self.assertTrue(key, msg)
        self.assertEqual(self.a.device(key)['name'], 'Ethan’s iPhone')
        again, msg = self.a.pair(code, 'another', 'tailnet')
        self.assertIsNone(again)
        self.assertIn('配对码', msg)

    def test_a_code_that_ran_out_pairs_nothing(self):
        code = self.a.pair_code()
        self.a.d['codes'][S.Access.key(code)] = time.time() - 1
        self.a.save()
        self.assertIsNone(self.a.pair(code, 'x', 'tailnet')[0])

    def test_wrong_codes_are_counted_with_wrong_tokens(self):
        for _ in range(8):
            self.assertIsNone(self.a.pair('AAAAAAAA', 'x', 'tailnet')[0])
        code = self.a.pair_code()
        key, msg = self.a.pair(code, 'x', 'tailnet')
        self.assertIsNone(key)
        self.assertIn('10', msg)

    def test_the_file_keeps_only_hashes(self):
        code = self.a.pair_code()
        key, _ = self.a.pair(code, 'phone', 'tailnet')
        with open(S.ACCESS) as f:
            raw = f.read()
        self.assertNotIn(key, raw)
        self.assertNotIn(code, raw)

    def test_taking_a_phone_out_ends_its_key(self):
        key, _ = self.a.pair(self.a.pair_code(), 'phone', 'tailnet')
        [d] = self.a.devices()
        self.a.drop(d['key'])
        self.assertIsNone(self.a.device(key))

    def test_a_new_token_signs_out_phones_too(self):
        key, _ = self.a.pair(self.a.pair_code(), 'phone', 'tailnet')
        S.access_data(rotate=True)
        self.assertIsNone(S.Access().device(key))

    def test_no_key_and_a_wrong_key_are_nobody(self):
        self.a.pair(self.a.pair_code(), 'phone', 'tailnet')
        self.assertIsNone(self.a.device(''))
        self.assertIsNone(self.a.device('not-a-key'))


class View(unittest.TestCase):
    def view(self, sessions):
        return S.app_view(FakeDeck(sessions))

    def test_standing_follows_the_page(self):
        rows = {r['id']: r['standing'] for r in self.view([
            session(id='a', state='waiting', prompting=True),
            session(id='b', state='working', needs_you='Which colour?'),
            session(id='c', state='working', tool='AskUserQuestion', tool_at=5, tool_end=1),
            session(id='d', state='working'),
            session(id='e', state='idle', status='review'),
            session(id='f', state='idle'),
            session(id='g', state='idle', status='waiting_user', needs_you='Pick a name', asks=[{'id': 'k', 'what': 'Pick a name'}]),
            session(id='h', state='idle', status='blocked'),
        ])['sessions']}
        # (it waits on the person only when stopped at a prompt of its own: what a summary reads into its last words is no standing)
        self.assertEqual(rows, {'a': 'waiting', 'b': 'working', 'c': 'waiting', 'd': 'working', 'e': 'idle', 'f': 'idle', 'g': 'idle', 'h': 'idle'})

    def test_a_row_says_the_prompt_the_summarys_words_and_whether_it_is_read(self):
        rows = {r['id']: r for r in self.view([
            session(id='a', state='waiting', prompting=True, waiting_for='Bash', needs_you='Allow the command'),
            session(id='g', state='idle', needs_you='Pick a name', unseen=True),
        ])['sessions']}
        self.assertEqual((rows['a']['need'], rows['a']['asked'], rows['a']['unseen']), ('Bash', 'Allow the command', False))
        self.assertEqual((rows['g']['need'], rows['g']['asked'], rows['g']['unseen']), ('', 'Pick a name', True))

    def test_most_pressing_first_and_otherwise_in_the_order_they_began(self):
        ids = [r['id'] for r in self.view([
            session(id='late-idle', born=30), session(id='early-idle', born=1),
            session(id='working', state='working', born=20), session(id='waits', state='waiting', prompting=True, born=40),
        ])['sessions']]
        self.assertEqual(ids, ['waits', 'working', 'early-idle', 'late-idle'])

    def test_ended_gone_and_hidden_are_left_out_and_a_sub_agent_names_its_parent(self):
        rows = self.view([session(id='a'), session(id='b', state='ended'), session(id='c', state='gone'), session(id='d', hidden=True),
                          session(id='e', parent_id='a', born=20), session(id='f', stale=True)])['sessions']
        self.assertEqual([(r['id'], r['parent'], r['kids']) for r in rows], [('a', '', 1), ('e', 'a', 0)])

    def test_a_sub_agent_at_a_prompt_is_in_the_list_its_card_opens(self):
        v = self.view([session(id='a'), session(id='e', parent_id='a', state='waiting', prompting=True)])
        self.assertIn('e', {r['id'] for r in v['sessions']})
        self.assertEqual({i['session'] for i in v['inbox']}, {'e'})

    def test_names_of_project_and_workspace_and_how_words_get_there(self):
        [r] = self.view([session(project='p1', workspace='w1', state='working')])['sessions']
        self.assertEqual((r['project'], r['workspace'], r['say'], r['pane']), ('sturnus', 'software', 'type', True))  # (at work: typed into its terminal all the same, where its own command line takes it mid-turn)

    def test_groups_are_named_as_a_new_session_takes_them(self):
        deck = FakeDeck([session(loc={'mux': 'tmux', 'session': 'tmux:t', 'pane': '%0'})])
        deck.state['groups'] = {'work': {'mux': 'zellij'}, 'tmux:t': {'mux': 'tmux', 'name': 't'}}
        v = S.app_view(deck)
        self.assertEqual((v['groups'], v['sessions'][0]['group']), (['tmux:t', 'work'], 'tmux:t'))

    def test_a_prompt_comes_with_its_answers_and_its_session(self):
        bash = {'tool': 'Bash', 'input': {'command': 'touch x'}, 'use': 'toolu_1', 'at': 100}
        v = self.view([session(state='waiting', prompting=True, asking=bash, cc_status='waiting', loc_live=True)])
        [it] = v['inbox']
        self.assertEqual((it['kind'], it['session'], [a['id'] for a in it['actions']]), ('permission', 'claude:abc', ['allow', 'deny']))
        self.assertNotIn('asks', it)

    def test_rev_changes_with_what_is_shown_and_only_then(self):
        a = self.view([session(at=60)])['rev']
        self.assertEqual(a, self.view([session(at=61)])['rev'])  # (its last stir alone is no news)
        self.assertEqual(a, self.view([session(at=9999)])['rev'])
        self.assertNotEqual(a, self.view([session(state='working')])['rev'])
        self.assertNotEqual(a, self.view([session(title='Fix the build')])['rev'])
        # (a window no hook saw has its file's time as `since`, moving while it works; the recent folders reorder)
        self.assertEqual(a, self.view([session(since=51)])['rev'])
        deck = FakeDeck([session()])
        deck.state['dirs'] = ['~/b', '~/a']
        self.assertEqual(a, S.app_view(deck)['rev'])

    def test_a_wait_ends_at_news_or_at_its_time(self):
        deck = FakeDeck([session()])
        rev = S.app_view(deck)['rev']
        t = time.time()
        self.assertEqual(S.app_state(deck, rev, 1)['rev'], rev)
        self.assertGreaterEqual(time.time() - t, 0.9)

        def change():
            time.sleep(.3)
            with deck.lock:
                deck.state['sessions'] = [session(state='working')]
            with deck.changed:
                deck.changed.notify_all()
        threading.Thread(target=change).start()
        t = time.time()
        v = S.app_state(deck, rev, 20)
        self.assertNotEqual(v['rev'], rev)
        self.assertLess(time.time() - t, 3)
        self.assertEqual(S.app_state(deck, 'old', 20)['rev'], v['rev'])  # (a phone behind gets it at once)

    def placed(self, sessions, **kw):
        deck = FakeDeck(sessions)
        deck.state.update(places(**kw))
        deck.tasks_current = {'work-1': 't-1'}
        return S.app_view(deck)

    def test_a_workspace_comes_with_its_projects_their_work_items_and_its_overview(self):
        v = self.placed([session(project='p1', workspace='w1', state='working', branch='app-workspaces')])
        [w] = v['workspaces']
        self.assertEqual((w['key'], w['name'], w['headline']), ('w1', 'software', 'One thing moves'))
        self.assertEqual([x['thing'] for x in w['things']], ['Phone app'], 'an overview names only sessions the phone is shown')
        self.assertEqual(w['things'][0]['sessions'], ['claude:abc'])
        self.assertEqual([p['name'] for p in w['projects']], ['sturnus', 'columba'], 'the one with sessions on it first')
        p = w['projects'][0]
        self.assertEqual([x['branch'] for x in p['works']], ['main', 'app-workspaces', 'old'], 'main, then the newest worktrees')
        self.assertEqual((p['tag'], p['works'][1]['ahead'], p['works'][1]['dirty']), ('v0.21.1', 3, 2))
        self.assertEqual(p['board'], {'unread': 2, 'calls': 1, 'open': 1})
        self.assertEqual(w['projects'][1]['works'], [])
        [r] = v['sessions']
        self.assertEqual((r['pkey'], r['wkey'], r['task'], r['branch']), ('p1', 'w1', 't-1', 'app-workspaces'))

    def test_tasks_channels_mail_and_locks(self):
        v = self.placed([session()])
        self.assertEqual([(t['id'], t['shown']) for t in v['tasks']], [('t-1', 'working'), ('t-2', 'done')], 'open first, then the closed')
        self.assertEqual(v['tasks'][0]['sessions'], [{'name': 'work-1', 'sid': 'claude:abc', 'live': True, 'st': 'working'}])
        [b] = v['boards']
        self.assertEqual((b['key'], b['unread'], [t['title'] for t in b['topics']]), ('p1', 2, ['Pairing']), 'open discussions only')
        self.assertEqual([(m['id'], m['from']) for m in v['mail']], [('abcdef123456', 'work-1')])
        self.assertEqual([(l['key'], l['repo']) for l in v['locks']], [('0123456789ab', 'sturnus')])

    def test_the_newest_letters_when_there_are_many(self):
        v = self.placed([session()], inbox=[{'id': f'{i:012x}', 'from': 'x', 'text': str(i), 'at': i} for i in range(40)])
        self.assertEqual([m['text'] for m in v['mail']][-1], '39')
        self.assertEqual(len(v['mail']), 30)

    def test_a_lock_that_changed_hands_is_not_let_go(self):
        os.makedirs(S.A.path('locks'), exist_ok=True)
        f = S.A.path('locks', 'abcdefabcdef.json')
        S.A.put(f, {'holder': 'new-1', 'branch': 'main', 'repo': '/r', 'since': 1})
        ok, msg = S.Deck.act(FakeDeck([]), 'unlock', {'key': 'abcdefabcdef', 'holder': 'gone-1'})
        self.assertFalse(ok)
        self.assertIn('new-1', msg)
        self.assertTrue(os.path.exists(f))
        ok, _ = S.Deck.act(FakeDeck([]), 'unlock', {'key': 'abcdefabcdef', 'holder': 'new-1'})
        self.assertTrue(ok)
        self.assertFalse(os.path.exists(f))

    def test_a_project_stirring_is_no_news_but_a_new_commit_is(self):
        a = self.placed([session()])['rev']
        self.assertEqual(a, self.placed([session()], projects={**places()['projects'], 'p1': {**places()['projects']['p1'], 'at': 301}})['rev'])
        moved = places()['projects']['p1']
        moved = {**moved, 'facts': {**moved['facts'], 'works': moved['facts']['works'][:2] + [{**moved['facts']['works'][2], 'ahead': 4, 'subject': 'More'}]}}
        self.assertNotEqual(a, self.placed([session()], projects={**places()['projects'], 'p1': moved})['rev'])
        self.assertNotEqual(a, self.placed([session()], inbox=[])['rev'])

    def test_a_state_without_places_still_makes_a_view(self):
        v = self.view([session()])
        self.assertEqual((v['tasks'], v['boards'], v['mail'], v['locks']), ([], [], [], []))
        self.assertEqual([(w['key'], w['projects']) for w in v['workspaces']], [('w1', [])])

    def kept_view(self, sessions, **kw):
        deck = FakeDeck(sessions)
        deck.state.update(lasting(**kw))
        return S.app_view(deck)

    def test_sessions_that_last_come_with_how_they_stand_and_the_workspaces_they_are_in(self):
        v = self.kept_view([session(kept='k1', title='Phone app', state='working')])
        self.assertEqual([k['id'] for k in v['kept']], ['k1', 'k2'], 'the newest made first')
        k1, k2 = v['kept']
        self.assertEqual((k1['title'], k1['live'], k1['standing'], k1['wt'], k1['term']['grp']), ('Phone app', 'claude:abc', 'working', True, 'work'))
        self.assertEqual((k2['title'], k2['live'], k2['standing'], k2['ended']['why'], k2['term']), ('Old work', '', 'stopped', 'restart', None))
        self.assertEqual(v['sessions'][0]['kept'], 'k1')
        [sp] = v['spaces']
        self.assertEqual((sp['id'], sp['name'], sp['places'][0]['main'], sp['dash']), ('s1', 'Software', True, False), 'the archived one is left out')
        self.assertEqual(sp['scopes'], ['s1', 'p1', 'w1'], 'its own key, and those of the project and the old workspace in its folder')
        self.assertEqual([(p['id'], p['live'], p['next'], p['runs'][0]['kept']) for p in v['plans']], [('p-1', True, 400, 'k2')])
        self.assertEqual((v['recover'], v['kinds'], v['terminal']), (['k2'], ['claude', 'codex', 'cursor'], 'zellij-tab'))

    def test_a_sub_agent_names_no_lasting_session_and_a_quiet_lasting_one_keeps_its_row(self):
        v = self.kept_view([session(kept='k1', stale=True), session(id='e', parent_id='claude:abc', kept='k1'), session(id='f', stale=True)])
        self.assertEqual([(r['id'], r['kept']) for r in v['sessions']], [('claude:abc', 'k1'), ('e', '')])

    def test_a_lasting_session_moving_up_the_record_is_no_news(self):
        a = self.kept_view([session(kept='k1')])['rev']
        st = lasting()
        moved = [dict(st['kept'][1], at=999), st['kept'][0]]
        self.assertEqual(a, self.kept_view([session(kept='k1')], kept=moved)['rev'])
        self.assertNotEqual(a, self.kept_view([session(kept='k1')], kept=[dict(st['kept'][0], pinned=5), st['kept'][1]])['rev'])
        self.assertNotEqual(a, self.kept_view([session(kept='k1')], recover=[])['rev'])

    def test_what_was_put_aside_comes_after_what_is_still_to_do(self):
        t = lambda i, status, **kw: {'id': i, 'scope': 'p1', 'scope_name': 'sturnus', 'title': i, 'status': status, 'shown': kw.pop('shown', status), 'at': 1, 'sessions': [], **kw}
        v = self.placed([session()], tasks=[t('a', 'backlog'), t('b', 'done', closed=5), t('c', 'waiting', shown='needs', orphan=True), t('d', 'todo')])
        self.assertEqual([(x['id'], x['orphan']) for x in v['tasks']], [('c', True), ('d', False), ('a', False), ('b', False)])

    def test_a_lasting_session_s_page_running_or_stopped(self):
        deck = FakeDeck([session(kept='k1', asks=[{'id': 'a1', 'what': 'Pick', 'at': 5}], summary='Doing it', subs=[{'id': 'ag1', 'task': 'Look', 'state': 'working', 'at': 7}])])
        deck.state.update(lasting(reports={'codex:c2': {'at': 9, 'r': {'goal': 'Old goal'}}, 'claude:abc': {'at': 8, 'r': {'goal': 'Now'}}}, reporting=['claude:abc']))
        rec = {k['id']: k for k in lasting()['kept']}
        rec['k1'].update(segs=[{'n': 1, 'kind': 'claude', 'conv': 'c1', 'how': ''}], terms=[{'n': 1, 'mux': 'zellij', 'grp': 'work', 'pane': '3', 'began': 40, 'ended': None, 'why': '', 'words': 'zellij attach work'}])
        rec['k2'].update(live=None, segs=[{'n': 1, 'kind': 'codex', 'conv': 'c2', 'how': ''}], terms=[{'n': 1, 'mux': 'tmux', 'grp': 'tmux:t', 'pane': '%1', 'began': 10, 'ended': 190, 'why': 'restart'}])
        deck.kept_page = lambda kid: {'ok': True, 'kept': rec[kid]} if kid in rec else None
        deck.kept = {'k1': {'model': {'model': 'claude-opus-5-5'}}}
        deck.stories = type('St', (), {'data': {'codex:c2': {}}, 'asked': set(), 'view': lambda self, sid: {'turns': [], 'topics': [], 'for': sid}})()
        v = S.app_kept_page(deck, 'k2')
        self.assertEqual((v['rid'], v['report']['goal'], v['reporting'], v['asks'], v['summary']), ('codex:c2', 'Old goal', False, [], 'It had stopped here'))
        self.assertEqual((v['kept']['live'], v['kept']['conv'], v['kept']['terms'][0]['grp'], v['kept']['terms'][0]['why']), ('', 'c2', 't', 'restart'))
        self.assertEqual(v['story']['for'], 'codex:c2')
        self.assertEqual(deck.stories.asked, set(), 'a stopped one\'s story is not made anew')
        v = S.app_kept_page(deck, 'k1')
        self.assertEqual((v['rid'], v['report']['goal'], v['reporting'], [a['id'] for a in v['asks']], v['summary']), ('claude:abc', 'Now', True, ['a1'], 'Doing it'))
        self.assertEqual((v['kept']['model']['model'], v['kept']['terms'][0]['words'], v['subs'][0]['what']), ('claude-opus-5-5', 'zellij attach work', 'Look'))
        self.assertEqual(deck.stories.asked, {'claude:abc'}, 'a running one without a story gets one')
        self.assertIsNone(S.app_kept_page(deck, 'nobody'))

    def test_a_session_page_has_its_asks_report_tasks_kids_and_messages(self):
        deck = FakeDeck([session(asks=[{'id': 'a1', 'what': 'Pick a colour', 'quote': 'red or blue?', 'at': 5}], home=os.path.expanduser('~/x')),
                         session(id='claude:kid', name='kid-1', parent_id='claude:abc', pid=42, state='working', title='Review')])
        deck.state.update(places(reports={'claude:abc': {'at': 9, 'r': {'goal': 'Ship it', 'next': ['test']}}}, reporting=[],
                                 talk=[{'from': 'work-1', 'to': 'other', 'text': 'later', 'at': 3}, {'from': 'x', 'to': 'y', 'text': 'no', 'at': 2},
                                       {'from': 'other', 'to': 'work-1', 'text': 'first', 'at': 1}]))
        v = S.app_session(deck, 'claude:abc')
        self.assertEqual([a['id'] for a in v['asks']], ['a1'])
        self.assertEqual((v['report']['goal'], v['reporting'], v['cwd']), ('Ship it', False, '~/x'))
        self.assertEqual([t['id'] for t in v['tasks']], ['t-1'])
        self.assertEqual([(k['name'], k['running'], k['standing']) for k in v['kids']], [('kid-1', True, 'working')])
        self.assertEqual([m['text'] for m in v['msgs']], ['first', 'later'], 'its own, oldest first')
        self.assertEqual([m['id'] for m in v['mail']], ['abcdef123456'])
        self.assertIsNone(S.app_session(deck, 'nobody'))


class Keys(unittest.TestCase):
    """A phone's keys reach only the prompt it was shown, or a session at none when it was shown none."""
    BASH = {'tool': 'Bash', 'input': {'command': 'touch x'}, 'use': 'toolu_1', 'at': 100}

    def setUp(self):
        self.was = S.phone_now

    def tearDown(self):
        S.phone_now = self.was

    def now(self, reg, raw):
        S.phone_now = lambda s: (reg, raw)

    def at_prompt(self, asking=None):
        return session(state='waiting', prompting=True, asking=asking or self.BASH, cc_status='waiting', loc_live=True)

    def test_the_prompt_it_saw(self):
        s, deck = self.at_prompt(), None
        deck = FakeDeck([s])
        self.now({'status': 'waiting'}, {'state': 'waiting', 'asking': self.BASH})
        [it] = S.app_view(deck)['inbox']
        self.assertEqual(S.phone_prompt(deck, s), it['id'])

    def test_another_prompt_since_is_not_the_one_it_saw(self):
        s = self.at_prompt()
        deck = FakeDeck([s])
        [it] = S.app_view(deck)['inbox']
        other = {**self.BASH, 'input': {'command': 'rm -rf build'}, 'use': 'toolu_2', 'at': 200}
        self.now({'status': 'waiting'}, {'state': 'waiting', 'asking': other})  # (the records moved on before the look round)
        self.assertEqual(S.phone_prompt(deck, s), '?')
        s2 = self.at_prompt(other)
        deck2 = FakeDeck([s2])
        self.now({'status': 'waiting'}, {'state': 'waiting', 'asking': other})
        self.assertNotEqual(S.phone_prompt(deck2, s2), it['id'])

    def test_no_prompt_and_none_coming(self):
        s = session(state='idle')
        self.now({'status': 'idle'}, {'state': 'idle'})
        self.assertEqual(S.phone_prompt(FakeDeck([s]), s), '')

    def test_a_prompt_that_came_up_after_the_look_round(self):
        s = session(state='idle')
        self.now({'status': 'waiting'}, {'state': 'waiting', 'asking': self.BASH})
        self.assertEqual(S.phone_prompt(FakeDeck([s]), s), '?')


class AccessFile(unittest.TestCase):
    def setUp(self):
        if os.path.exists(S.ACCESS):
            os.remove(S.ACCESS)
        self.a = S.Access()

    def test_a_file_read_half_written_signs_nobody_out(self):
        key, _ = self.a.pair(self.a.pair_code(), 'phone', 'tailnet')
        token = self.a.d['token']
        with open(S.ACCESS, 'w'):
            pass  # (empty, as a reader could once catch it mid-write)
        os.utime(S.ACCESS, ns=(1, 1))
        self.assertIsNone(self.a.device('x'))
        self.assertEqual(self.a.d['token'], token)
        self.assertTrue(self.a.device(key))
        with self.assertRaises(SystemExit):
            S.access_data()
        self.assertNotEqual(S.access_data(rotate=True)['token'], token)  # (and the way out is the one the message names)

    def test_writes_from_two_processes_both_stay(self):
        code = self.a.pair_code()  # (as `sturnus pair` would, in its own process: another Access over the same file)
        other = S.Access()
        key, _ = other.pair(code, 'phone', 'tailnet')
        sid, _ = self.a.login(self.a.d['token'], 'browser')
        fresh = S.Access()
        self.assertTrue(fresh.device(key))
        self.assertTrue(fresh.check(sid))

    def test_a_new_code_ends_the_one_before(self):
        old = self.a.pair_code()
        new = self.a.pair_code()
        self.assertIsNone(self.a.pair(old, 'x', 'tailnet')[0])
        self.assertTrue(self.a.pair(new, 'x', 'tailnet')[0])

    def test_wrong_tries_are_counted_per_caller(self):
        for _ in range(8):
            self.a.pair('AAAAAAAA', 'x', '本机')
        self.assertIn('10', self.a.pair(self.a.pair_code(), 'x', '本机')[1])
        self.assertTrue(self.a.pair(self.a.pair_code(), 'x', 'my-iphone (100.1.2.3)')[0])


class Sending(unittest.TestCase):
    """Words for a matter go to one session, the right one (Deck.matter_say), the deck's other parts stood in for."""

    def deck(self, sessions, folder='', kept=None, live=None, launch=(True, {'msg': 'started'}), now='m-1'):
        d = types.SimpleNamespace(matter_lock=threading.Lock(), cfg={}, kept=kept or {}, calls=[])
        d.matters_live = lambda: live or {}
        def view(mid, lv, tasks, fresh=False):
            d.calls.append(('view', fresh, d.matter_lock.locked()))
            return {'id': now, 'sessions': sessions, 'folder': folder} if mid == 'm-1' else None
        d.matters = types.SimpleNamespace(view=view)
        d.act = lambda what, body: (d.calls.append((what, body['id'], body['text'])), (True, {'how': 'type'}))[1]
        d.launch = lambda kid, prompt='': (d.calls.append(('launch', kid, prompt)), launch)[1]
        d.new_session = lambda b: (d.calls.append(('new', b['cwd'], b['prompt'])), (True, {'msg': 'new'}))[1]
        return d

    def test_the_session_at_work_on_it_gets_the_words_and_none_other(self):
        row = lambda kid, st, **f: {'kept': kid, 'title': kid, 'st': st, 'archived': False, **f}
        d = self.deck([row('s-old', 'stopped'), row('s-arch', 'idle', archived=True), row('s-run', 'idle')], live={'s-run': {'live': 'claude:1'}, 's-arch': {'live': 'claude:9'}})
        ok, r = S.Deck.matter_say(d, 'm-1', ' go on ')
        self.assertEqual((ok, r['kept'], r['session'], d.calls), (True, 's-run', 's-run', [('view', True, True), ('say', 'claude:1', 'go on')]))  # (looked up afresh, one sending at a time)
        d = self.deck([row('s-ask', 'prompt')], live={'s-ask': {'live': 'claude:2'}})
        ok, r = S.Deck.matter_say(d, 'm-1', 'x')
        self.assertEqual((ok, r['kept'], len(d.calls)), (False, 's-ask', 1))  # (one stopped at a prompt would take the words for its answer)
        self.assertEqual([S.Deck.matter_say(self.deck([]), m, t)[0] for m, t in (('m-none', 'x'), ('m-1', '  '))], [False, False])
        # (words meant for this very matter, and it was merged into another a moment ago: not typed into that one's session)
        d = self.deck([row('s-run', 'idle')], live={'s-run': {'live': 'claude:1'}}, now='m-2')
        self.assertEqual((S.Deck.matter_say(d, 'm-1', 'for the first only', exact=True)[0], [c[0] for c in d.calls], S.Deck.matter_say(d, 'm-1', 'wherever it now is')[0]), (False, ['view'], True))

    def test_the_session_shown_for_a_matter_is_the_one_its_words_would_go_to(self):
        row = lambda kid, st, **f: {'kept': kid, 'title': kid, 'st': st, 'archived': False, **f}
        pick = lambda rows, live=None: S.Deck.matter_session(self.deck(rows, live=live), 'm-1')
        # (one running, in a terminal or not; else one stopped at a prompt; else the one that worked on it last; never one put away)
        self.assertEqual(pick([row('s-old', 'stopped'), row('s-arch', 'idle', archived=True), row('s-run', 'idle'), row('s-ask', 'prompt')], {'s-run': {'live': 'claude:1'}, 's-arch': {'live': 'claude:9'}}), 's-run')
        self.assertEqual(pick([row('s-old', 'stopped'), row('s-ask', 'prompt'), row('s-idle', 'idle')]), 's-ask')  # (said to be idle, but not running any more)
        self.assertEqual(pick([row('s-new', 'stopped'), row('s-old', 'stopped')]), 's-new')
        self.assertEqual((pick([row('s-arch', 'idle', archived=True)]), pick([]), S.Deck.matter_session(self.deck([]), 'm-none')), ('', '', ''))
        d = self.deck([row('s-run', 'working')], live={'s-run': {'live': 'codex:7'}})
        d.matter_session = types.MethodType(S.Deck.matter_session, d)
        self.assertEqual(S.Deck.shown(d, 'sessions', 'day', 'm-1'), {'kind': 'show', 'card': 'sessions', 'span': 'day', 'matter': 'm-1', 'why': '', 'kept': 's-run'})
        self.assertEqual((S.Deck.shown(d, 'sessions'), S.Deck.shown(d, 'board', 'day', 'm-1'), S.Deck.shown(d, 'product', 'day', 'm-1', 'console', 'asked')),  # (the list, and any other card: as they were)
                         ({'kind': 'show', 'card': 'sessions', 'span': 'day', 'matter': '', 'why': ''}, {'kind': 'show', 'card': 'board', 'span': 'day', 'matter': 'm-1', 'why': ''},
                          {'kind': 'show', 'card': 'product', 'span': 'day', 'matter': 'm-1', 'page': 'console', 'why': 'asked'}))

    def test_with_none_running_the_last_one_that_can_goes_on_else_a_new_one_begins(self):
        row = lambda kid, st='stopped': {'kept': kid, 'title': kid, 'st': st, 'archived': False}
        here = tempfile.mkdtemp(prefix='sturnus-send-')
        kept = {'s-new': {'folder': f'{here}/gone', 'wt': f'{here}/gone-worktree'}, 's-old': {'folder': here, 'wt': ''}}
        d = self.deck([row('s-new'), row('s-old')], folder=here, kept=kept)
        ok, r = S.Deck.matter_say(d, 'm-1', 'go on')
        self.assertEqual((ok, r['kept'], r['how'], d.calls[1:]), (True, 's-old', 'start', [('launch', 's-old', 'go on')]))  # (the newest one's worktree was cleared: the one before it)
        d = self.deck([row('s-new')], folder=here, kept=kept)
        ok, r = S.Deck.matter_say(d, 'm-1', 'go on')
        self.assertEqual((ok, r['how'], d.calls[1:]), (True, 'start', [('new', here, 'go on')]))  # (none can go on: a new one in the matter's folder)
        d = self.deck([row('s-old')], folder=here, kept=kept, launch=(False, 'already running'))
        self.assertEqual((S.Deck.matter_say(d, 'm-1', 'go on'), d.calls[1:]), ((False, 'already running'), [('launch', 's-old', 'go on')]))  # (refused: said so, and nothing else is started in its place)
        self.assertEqual(S.Deck.matter_say(self.deck([row('s-new')], folder=f'{here}/gone', kept=kept), 'm-1', 'x')[0], False)


class TeamOnAMatter(unittest.TestCase):
    """The deck's side of a team (Deck.team_*): what a session of a team is to the deck, and what the person can do with
    one. No session is started: the deck's own ways of starting, telling and ending one are stand-ins here."""

    def setUp(self):
        self.dir = os.path.realpath(tempfile.mkdtemp(prefix='sturnus-team-'))
        self.repo = f'{self.dir}/app'
        os.makedirs(self.repo)
        for a in (['init', '-q', '-b', 'main'], ['-c', 'user.name=T', '-c', 'user.email=t@example.invalid', 'commit', '-q', '--allow-empty', '-m', 'base']):
            subprocess.run(['git', '-C', self.repo, *a], check=True, capture_output=True)
        self.book = S.K.Book(f'{self.dir}/sessions.db')
        self.M = S.MT.Matters(self.book, roots=S.MT.Roots(self.dir))
        self.mid, self.talk = self.M.mid('repo', self.repo), self.M.add('Moving house')
        with self.book.tx() as c:
            c.execute("INSERT INTO matters (id, kind, key, title, made) VALUES (?, 'repo', ?, 'App', ?)", (self.mid, self.repo, time.time()))
        self.live, self.started, self.said, self.stopped = {}, [], [], []
        d = self.d = types.SimpleNamespace(matters=self.M, cfg=ONCE, kept={}, team_began={}, team_seen=set(), matters_live=lambda: self.live, find=lambda i: {'id': i})
        d.new_session = lambda b: (self.started.append(b), d.kept.setdefault(f'k{len(self.started)}', {}), (True, {'kept': f'k{len(self.started)}'}))[2]
        d.act = lambda what, b: (self.said.append((what, b)), (True, ''))[1]
        d.stop = lambda s, kid: self.stopped.append((s['id'], kid))
        for name in ('team_start', 'team_say', 'team_standing', 'team_stop', 'team_act'):
            setattr(d, name, types.MethodType(getattr(S.Deck, name), d))
        d.teams = S.TM.Teams(self.book, d.team_start, d.team_say, d.team_standing, d.team_stop, home=f'{self.dir}/jobs')

    def tearDown(self):
        shutil.rmtree(self.dir, ignore_errors=True)

    def test_a_team_is_put_on_a_matter_that_has_a_repository_and_its_agents_are_sessions_of_the_deck(self):
        act = self.d.team_act
        self.assertEqual([act({'do': 'team', 'id': i, **f})[0] for i, f in ((self.talk, {'goal': 'g', 'n': 2, 'check': 'true'}), ('m-none', {'goal': 'g', 'n': 2, 'check': 'true'}),
                                                                        (self.mid, {'goal': 'g', 'n': 2}), (self.mid, {'goal': '', 'n': 2, 'check': 'true'}), (self.mid, {'goal': 'g', 'n': '2', 'check': 'true'}))], [False] * 5)
        self.assertEqual(self.started, [])  # (nothing was started for what could not be a team)
        ok, r = act({'do': 'team', 'id': self.mid, 'goal': 'add a thing', 'n': 2, 'kind': 'bash', 'check': 'true'})
        j = self.d.teams.job(r['team'])
        self.assertEqual((ok, j['state'], j['matter'], j['kind'], self.started[0]['kind'], self.started[0]['cwd'], 'add a thing' in self.started[0]['prompt']),
                         (True, 'planning', self.mid, 'claude', 'claude', f"{self.repo}/.claude/worktrees/{j['branch']}-plan", True))  # (Claude Code, whatever agent is asked for: the one whose turns and windows the deck knows for certain)
        self.assertEqual(act({'do': 'team', 'id': self.mid, 'goal': 'another', 'n': 1, 'check': 'true'})[0], False)  # (one team at a time on a repository)
        self.assertEqual((act({'do': 'team_merge', 'team': r['team']})[0], act({'do': 'team_clear', 'team': r['team']})[0], act({'do': 'team_stop', 'team': 't-none'})[0], act({'do': 'team_x'})[0]), (False, False, False, False))
        self.live['k1'] = {'st': 'working', 'live': 'claude:1'}
        self.d.kept['k1']['live'] = 'claude:1'
        self.assertEqual((act({'do': 'team_stop', 'team': r['team']})[0], self.stopped, self.d.teams.job(r['team'])['state']), (True, [('claude:1', 'k1')], 'stopped'))

    def test_remarks_on_a_product_become_one_message_to_its_session_or_tasks_of_its_repository(self):
        d, M = self.d, self.M
        d.card_called = lambda text, only='': None
        d.matter_act, d.is_deck = types.MethodType(S.Deck.matter_act, d), types.MethodType(S.Deck.is_deck, d)
        d.cfg = {'host': '127.0.0.1', 'port': 7788}
        said, tasks = [], []
        sends = {'ok': True}
        d.matter_say = lambda mid, text, exact=False: (said.append((mid, text, exact)), (sends['ok'], {'session': 's', 'kept': 'k1'} if sends['ok'] else 'nobody there'))[1]
        d.scope_at = lambda folder: ('p-app', 'app')
        d.matters_tasks_at = 9
        was, S.A.task_do = S.A.task_do, lambda op: (tasks.append(op), f"t-{len(tasks)}")[1]
        try:
            act = lambda **b: d.matter_act({'id': self.mid, **b})
            self.assertEqual([act(do='product', url=u)[0] for u in ('http://127.0.0.1:7788/', 'http://localhost:7788/#/desk', 'javascript:x', 'http://localhost:3000/')], [False, False, False, True])  # (never this deck's own address)
            a, b = (act(do='note', text=t, url='http://localhost:3000/', x=.5, y=.5, w=900, h=600)[1]['note'] for t in ('first remark', 'second remark'))
            self.assertEqual((act(do='note', text=' ')[0], act(do='note', text='x' * 2001)[0], act(do='note_send', notes=[], how='say')[0], act(do='note_send', notes=[a])[0], act(do='note_send', notes=[a], how='sya')[0], said), (False, False, False, False, False, []))  # (how they go is said outright)
            sends['ok'] = False  # (nobody there to tell: they did not go, and are open again)
            self.assertEqual((act(do='note_send', notes=[a, b], how='say')[0], [n['state'] for n in M.product(self.mid)['notes']]), (False, ['open', 'open']))
            sends['ok'] = True
            ok, r = act(do='note_send', notes=[a, b], how='say')
            self.assertEqual((ok, r['n'], said[-1][0], said[-1][2], said[-1][1].count('remark'), [n['state'] for n in M.product(self.mid)['notes']]), (True, 2, self.mid, True, 2, ['sent', 'sent']))  # (for this very matter)
            self.assertEqual((act(do='note_send', notes=[a], how='say')[0], len(said)), (False, 2))  # (told once: not told again)
            c1 = act(do='note', text='a third')[1]['note']
            long = 'the same beginning ' * 8
            c2, c3 = (act(do='note', text=long + t)[1]['note'] for t in ('and one end', 'and another end'))
            ok, r = act(do='note_send', notes=[c1, c2, c3], how='task')
            self.assertEqual((ok, r['n'], len({t['title'] for t in tasks}), tasks[0]['title'], tasks[1]['now'].endswith('and one end'), d.matters_tasks_at, {n['state'] for n in M.product(self.mid)['notes'][:3]}), (True, 3, 3, 'a third', True, 0, {'task'}))  # (two that only begin alike are two tasks, each with all of its words)
            e = d.matter_act({'id': self.talk, 'do': 'note', 'text': 'on a matter with no repository'})[1]['note']
            self.assertEqual((d.matter_act({'id': self.talk, 'do': 'note_send', 'notes': [e], 'how': 'task'})[0], M.product(self.talk)['notes'][0]['state']), (False, 'open'))  # (no repository to keep tasks for: it stays open)
            self.assertEqual((act(do='note_set', note=a, state='dropped')[0], act(do='note_set', note=a, state='open')[0], act(do='note_set', note=e, state='dropped')[0], d.matter_act({'id': self.talk, 'do': 'note_set', 'note': e, 'state': 'dropped'})[0], M.product(self.talk)['notes']), (False, False, False, True, []))
        finally:
            S.A.task_do = was

    def test_how_a_team_s_session_stands_is_what_the_agent_itself_said(self):
        d, now = self.d, time.time()
        self.assertEqual(d.team_standing('k-none'), ('gone', 0))
        kid = d.team_start('claude', self.repo, 'do it', 'a step')
        self.assertEqual(d.team_standing(kid), ('working', 0))  # (started a moment ago, not yet seen in its terminal: at work, not stopped)
        self.live[kid] = {'st': 'idle', 'live': 'claude:1', 'replied': None}
        self.assertEqual(d.team_standing(kid), ('idle', 0))  # (seen at rest before it has said anything: no turn of its has ended)
        self.live[kid] = {'st': 'unseen', 'live': 'claude:1', 'replied': now}
        self.assertEqual(d.team_standing(kid), ('idle', now))  # (its turn ended when it said so)
        self.assertEqual((d.team_say(kid, 'again'), self.said), (True, [('say', {'id': 'claude:1', 'text': 'again'})]))
        self.live[kid] = {'st': 'unseen', 'replied': now}  # (its window is gone, and its last reply was never read: stopped, not at rest)
        self.assertEqual((d.team_standing(kid), d.team_say(kid, 'more'), len(self.said)), (('stopped', now), False, 1))  # (seen once and gone since: stopped, and nothing can be said to it)
        late = d.team_start('claude', self.repo, 'do it', 'another')
        d.team_began[late] = now - 300
        self.assertEqual(d.team_standing(late)[0], 'stopped')  # (never came up in two minutes)


class TeamAtTheLine(unittest.TestCase):
    """「派一队…」said at the line: drafted as a team for the person to send, never judged into a session's input
    (2026-12-03: 「继续派一队agent去优化flexyproxy」 was typed into one session). A real record, a real repository, a model
    that is a function here, agents that are noted and not started."""

    def setUp(self):
        self.dir = os.path.realpath(tempfile.mkdtemp(prefix='sturnus-tline-'))
        self.addCleanup(shutil.rmtree, self.dir, True)
        self.repo = f'{self.dir}/app'
        os.makedirs(f'{self.repo}/scripts')
        with open(f'{self.repo}/scripts/check.sh', 'w') as f:
            f.write('true\n')
        for a in (['init', '-q', '-b', 'main'], ['add', '-A'], ['-c', 'user.name=T', '-c', 'user.email=t@example.invalid', 'commit', '-q', '-m', 'base']):
            subprocess.run(['git', '-C', self.repo, *a], check=True, capture_output=True)
        self.book = S.K.Book(f'{self.dir}/sessions.db')
        self.M = S.MT.Matters(self.book, roots=S.MT.Roots(self.dir))
        self.mid, self.talk = self.M.mid('repo', self.repo), self.M.add('Moving house')
        with self.book.tx() as c:
            c.execute("INSERT INTO matters (id, kind, key, title, made) VALUES (?, 'repo', ?, 'App', ?)", (self.mid, self.repo, time.time()))
        self.said, self.started, self.asked, self.model = [], [], [], None
        d = self.d = types.SimpleNamespace(matters=self.M, cfg=ONCE, kept={}, team_began={}, team_seen=set(), matters_live=lambda: {}, matters_tasks=lambda: [], find=lambda i: {'id': i}, book=self.book, state={'spaces': []})
        d.matter_say = lambda mid, text, exact=False: (self.said.append((mid, text)), (True, {'how': 'type', 'session': 's'}))[1]
        d.new_session = lambda b: (self.started.append(b), d.kept.setdefault(f'k{len(self.started)}', {}), (True, {'kept': f'k{len(self.started)}'}))[2]
        d.act = lambda what, b: (True, '')
        d.stop = lambda s, kid: None
        for name in ('secretary_tell', 'secretary_team', 'team_step', 'secretary_answer', 'secretary_work', 'next_go', 'card_called', 'matter_act', 'reads', 'shown', 'matter_session',
                     'team_start', 'team_say', 'team_standing', 'team_stop', 'team_act'):
            setattr(d, name, types.MethodType(getattr(S.Deck, name), d))
        d.teams = S.TM.Teams(self.book, d.team_start, d.team_say, d.team_standing, d.team_stop, home=f'{self.dir}/jobs')
        self.was, S.ask_model = S.ask_model, lambda prompt, cfg, role='summary', **kw: (self.asked.append((role, prompt)), self.model(role, prompt))[1]
        self.addCleanup(setattr, S, 'ask_model', self.was)

    def wait(self, aid):
        for _ in range(100):
            v = self.M.ask(aid)
            if v['state'] != 'answering':
                return v
            time.sleep(.05)
        self.fail('the answer never came')

    def drafted(self, nx):
        return lambda role, prompt: json.dumps({'answer': 'it bears on the app [S1]', 'used': [], 'blocks': [], 'next': nx})

    def test_a_team_asked_for_at_the_line_is_drafted_with_the_repository_s_check_and_the_head_count_said(self):
        self.model = self.drafted({'do': 'team', 'matter': self.mid, 'prompt': 'The goal, written out', 'n': 6, 'check': ''})
        ok, r = self.d.matter_act({'do': 'tell', 'text': '派 4 个 agent 把 App 的测试补齐'})
        v = self.wait(r['ask'])
        self.assertEqual((ok, r['kind'], [x[0] for x in self.asked], self.said, self.started), (True, 'work', ['assist'], [], []))  # (not judged, nothing typed, nobody started)
        self.assertIn(S.MT.TEAM_HINT.strip(), self.asked[0][1])
        self.assertEqual({k: v['next'][k] for k in ('do', 'matter', 'prompt', 'n', 'check', 'state')},
                         {'do': 'team', 'matter': self.mid, 'prompt': 'The goal, written out', 'n': 4, 'check': 'sh scripts/check.sh', 'state': 'open'})  # (the number said wins; the repository's own check)
        # (sent as the person left it: a team on the repository, its planner told the goal; once, and only once)
        ok, r2 = self.d.matter_act({'do': 'next', 'ask': r['ask'], 'how': 'go', 'matter': self.mid, 'text': 'Add the tests', 'n': 2, 'check': 'true'})
        j = self.d.teams.job(r2['team'])
        self.assertEqual((ok, j['state'], j['n'], j['check'], j['goal'], 'Add the tests' in self.started[0]['prompt']), (True, 'planning', 2, 'true', 'Add the tests', True))
        nx = self.M.ask(r['ask'])['next']
        self.assertEqual((nx['state'], nx['do'], nx['team'], nx['matter'], nx['n']), ('done', 'team', r2['team'], self.mid, 2))
        self.assertEqual(self.d.matter_act({'do': 'next', 'ask': r['ask'], 'how': 'go', 'matter': self.mid, 'text': 'again', 'n': 2, 'check': 'true'})[0], False)

    def test_a_team_is_a_team_whatever_the_model_names_and_one_with_no_repository_is_not_sent(self):
        self.model = self.drafted({'do': 'start', 'matter': self.talk, 'prompt': 'Do it alone'})
        ok, r = self.d.matter_act({'do': 'tell', 'text': '组一个团队重做首页'})
        nx = self.wait(r['ask'])['next']
        self.assertEqual((nx['do'], nx['matter'], nx['prompt'], nx['n'], nx['check']), ('team', '', 'Do it alone', 3, ''))  # (a matter with no repository is not offered: the person picks one)
        ok, msg = self.d.matter_act({'do': 'next', 'ask': r['ask'], 'how': 'go', 'matter': self.talk, 'text': 'g', 'n': 2, 'check': 'true'})
        self.assertEqual((ok, self.started, self.M.ask(r['ask'])['next']['state']), (False, [], 'open'))  # (not sent; the step is theirs again)
        self.assertIn('仓库', msg)
        self.model = lambda role, prompt: 1 / 0  # (a reading that failed: the step is still a team, as said)
        ok, r = self.d.matter_act({'do': 'tell', 'text': '派一队，8个agent，把 App 做成安全终端'})
        v = self.wait(r['ask'])
        self.assertEqual((v['state'], v['next']['do'], v['next']['n'], v['next']['prompt']), ('failed', 'team', 8, '派一队，8个agent，把 App 做成安全终端'))

    def test_words_sent_to_a_matter_by_its_name_that_ask_for_a_team_are_drafted_for_it_and_its_own_line_types_them(self):
        self.model = self.drafted({'do': 'team', 'matter': '', 'prompt': 'Make it a security terminal', 'n': 3})
        ok, r = self.d.matter_act({'do': 'say', 'id': self.mid, 'named': True, 'text': '继续派一队agent去优化 App'})
        nx = self.wait(r['ask'])['next']
        self.assertEqual((r['kind'], r['matter'], nx['do'], nx['matter'], nx['check'], self.said), ('work', self.mid, 'team', self.mid, 'sh scripts/check.sh', []))
        ok, r = self.d.matter_act({'do': 'say', 'id': self.mid, 'text': '派一队吧'})  # (on the matter's own line: words for its session, whatever they are)
        self.assertEqual((ok, self.said), (True, [(self.mid, '派一队吧')]))

    def test_which_words_ask_for_a_team_and_how_many(self):
        got = [S.MT.team_asked(t) for t in ('继续派一队agent去优化flexyproxy', '派 5 个 agent 去重做首页', '让三个agent一起把测试补齐', '组一个团队做 iOS 版', 'send a team of 4 agents to port it',
                                            '用两个agent并行重构', '派十二个 agent 做', '现在有几个 agent 在跑？', '开一个 agent 去查一下', '派个人去看看', '这个 team 的配置在哪')]
        self.assertEqual(got, [(True, None), (True, 5), (True, 3), (True, None), (True, 4), (True, 2), (True, 12), (False, None), (False, None), (False, None), (False, None)])
        nx = self.M.next_of({'do': 'team', 'matter': '', 'prompt': 'g', 'n': 12, 'check': 'a\nb'}, 't', '', None)
        self.assertEqual((nx['n'], nx['check']), (8, ''))  # (at most eight; a check is one line)
        self.assertEqual(self.M.next_of({'do': 'team', 'n': True}, 't', '', None)['n'], 3)

    def test_a_repository_s_own_check_is_found_from_its_files(self):
        def repo(files):
            d = tempfile.mkdtemp(dir=self.dir)
            for name, text in files.items():
                os.makedirs(os.path.dirname(os.path.join(d, name)) or d, exist_ok=True)
                with open(os.path.join(d, name), 'w') as f:
                    f.write(text)
            return S.TM.guess_check(d)
        self.assertEqual([repo(f) for f in ({'scripts/check.js': ''}, {'Makefile': 'build:\n\tx\ntest:\n\ty\n'}, {'package.json': '{"scripts": {"test": "echo \\"Error: no test specified\\" && exit 1"}}'},
                                            {'package.json': '{"scripts": {"test": "vitest"}}'}, {'Cargo.toml': ''}, {'tests/test_a.py': ''}, {'README.md': ''})],
                         ['node scripts/check.js', 'make test', '', 'npm test', 'cargo test', 'python3 -m unittest discover -s tests', ''])


class Secretary(unittest.TestCase):
    """What is said at the line and names no matter (Deck.secretary_tell and what the page then sends), with a real
    record and a model that is a function here."""

    def setUp(self):
        self.dir = os.path.realpath(tempfile.mkdtemp(prefix='sturnus-sec-'))
        self.book = S.K.Book(f'{self.dir}/sessions.db')
        self.M = S.MT.Matters(self.book, roots=S.MT.Roots(self.dir))
        self.mid = self.M.add('The App')
        self.other = self.M.add('The Library')
        self.said, self.model, self.asked = [], None, []
        d = self.d = types.SimpleNamespace(matters=self.M, cfg=ONCE, matters_live=lambda: {}, matters_tasks=lambda: [])
        d.matter_say = lambda mid, text: (self.said.append((mid, text)), (True, {'how': 'type', 'session': 's'}))[1]
        self.live = lambda mid, text: (self.said.append((mid, text)), (True, {'how': 'type', 'session': 's', 'kept': 'k-live'}))[1]  # (as the deck answers: with the session they went to)
        self.space = self.book.space_add('Work', [self.dir, f'{self.dir}/gone', f'{self.dir}/spaced '])  # (a workspace of three folders: one there, one gone, one whose name ends in a space)
        os.makedirs(f'{self.dir}/spaced '), os.makedirs(f'{self.dir}/spaced')
        # (what the page was last told of the workspaces may be old: it is not what a folder is checked against)
        d.book, d.state, self.begun = self.book, {'spaces': [{'id': 'w1', 'archived': 0, 'places': [{'path': '/etc', 'there': True}, {'path': self.dir, 'there': True}]}]}, []
        d.new_session = lambda b: (self.begun.append((b['cwd'], b['prompt'])), (True, {'msg': 'opened', 'kept': 'k-new', 'marker': 'm'}))[1]
        for name in ('secretary_tell', 'secretary_answer', 'secretary_work', 'next_go', 'card_called', 'matter_act', 'reads', 'shown', 'matter_session'):
            setattr(d, name, types.MethodType(getattr(S.Deck, name), d))
        self.was, S.ask_model = S.ask_model, lambda prompt, cfg, role='summary', **kw: (self.asked.append((role, prompt)), self.model(role, prompt))[1]

    def tearDown(self):
        S.ask_model = self.was

    def wait(self, aid):
        for _ in range(100):
            v = self.M.ask(aid)
            if v['state'] != 'answering':
                return v
            time.sleep(.05)
        self.fail('the answer never came')

    def test_asked_for_the_session_of_a_matter_the_bot_names_that_session_not_the_list(self):
        self.d.matter_session = lambda mid: {self.mid: 'k-app'}.get(mid, '')
        self.model = lambda role, prompt: json.dumps({'kind': 'show', 'card': 'sessions', 'matter': self.mid, 'why': 'its session'})
        ok, r = self.d.matter_act({'do': 'tell', 'text': 'the proxy 的会话还在吗？在的话打开，我想在那里接着做'})
        self.assertEqual((ok, r['kind'], r['card'], r['matter'], r['kept'], self.said), (True, 'show', 'sessions', self.mid, 'k-app', []))
        self.assertIn('When they ask for the session of ONE matter', self.asked[0][1])
        self.model = lambda role, prompt: json.dumps({'kind': 'show', 'card': 'sessions', 'matter': ''})
        ok, r = self.d.matter_act({'do': 'tell', 'text': '看看有哪些会话在跑，都列出来给我'})
        self.assertEqual((r['card'], r['matter'], 'kept' in r), ('sessions', '', False))  # (no matter meant: the sessions, as before)
        n = len(self.asked)
        ok, r = self.d.matter_act({'do': 'tell', 'text': '打开 The App 的会话'})   # (by the matter's name outright: with no model asked)
        self.assertEqual((r['kind'], r['card'], r['matter'], r['kept'], len(self.asked)), ('show', 'sessions', self.mid, 'k-app', n))

    def test_words_judged_to_be_for_a_matter_are_shown_first_and_go_only_when_the_page_sends_them(self):
        self.model = lambda role, prompt: json.dumps({'kind': 'say', 'matter': self.mid, 'why': 'a go-ahead for it'})
        ok, r = self.d.matter_act({'do': 'tell', 'text': ' ship it '})
        self.assertEqual((ok, r['kind'], r['matter'], r['why'], self.said, self.asked[0][0]), (True, 'say', self.mid, 'a go-ahead for it', [], 'summary'))  # (read by the small model; nothing sent)
        self.assertIn(f'{self.mid} | The App | idle', self.asked[0][1])
        self.assertEqual(self.d.matter_act({'do': 'say', 'id': self.mid, 'text': 'ship it', 'judged': r['judged']})[0], True)
        self.assertEqual((self.said, self.M.ask(r['judged'])['state'], self.M.ask(r['judged'])['final']), ([(self.mid, 'ship it')], 'sent', self.mid))
        ok, r = self.d.matter_act({'do': 'tell', 'text': 'the helper is wrong'})
        self.d.matter_act({'do': 'say', 'id': self.other, 'text': 'the helper is wrong', 'judged': r['judged']})  # (the person sent it elsewhere)
        self.assertEqual((self.M.ask(r['judged'])['state'], self.M.ask(r['judged'])['final']), ('changed', self.other))
        ok, r = self.d.matter_act({'do': 'tell', 'text': 'maybe a dark mode'})
        ok2, r2 = self.d.matter_act({'do': 'idea', 'text': 'maybe a dark mode', 'judged': r['judged']})  # (… or had it kept instead)
        self.assertEqual((ok2, self.M.ask(r['judged'])['state'], [i['text'] for i in self.M.ideas()]), (True, 'kept', ['maybe a dark mode']))
        ok, r = self.d.matter_act({'do': 'tell', 'text': 'not this one'})
        self.assertEqual((self.d.matter_act({'do': 'unsay', 'judged': r['judged']})[0], self.M.ask(r['judged'])['state'], len(self.said)), (True, 'dropped', 2))  # (… or stopped it: it went nowhere)
        self.assertIn(f'<<<the helper is wrong>>> -> matter {self.other} (The Library) (the person changed it to this)', self.asked[-1][1])  # (the next reading is told)

    def test_judged_words_are_acted_on_once_and_only_as_they_were_read(self):
        self.model = lambda role, prompt: json.dumps({'kind': 'say', 'matter': self.mid, 'why': 'x'})
        tell = lambda t: self.d.matter_act({'do': 'tell', 'text': t})[1]['judged']
        a = tell('ship it')
        say = lambda jid, text='ship it', mid=None: self.d.matter_act({'do': 'say', 'id': mid or self.mid, 'text': text, 'judged': jid})[0]
        self.assertEqual((say(a), say(a), self.said), (True, False, [(self.mid, 'ship it')]))  # (the same sending again: refused, nothing typed twice)
        b = tell('stop that')
        self.assertEqual((self.d.matter_act({'do': 'unsay', 'judged': b})[0], say(b, 'stop that'), self.d.matter_act({'do': 'unsay', 'judged': b})[0], len(self.said)), (True, False, False, 1))  # (cancelled, and a sending that came late)
        c = tell('the words that were read')
        self.assertEqual((say(c, 'other words'), say('a-none', 'the words that were read'), len(self.said), self.M.ask(c)['state']), (False, False, 1, 'judged'))  # (other words under its name, or no such judging: not sent)
        keep = lambda jid, text: self.d.matter_act({'do': 'idea', 'text': text, 'judged': jid})[0]
        self.assertEqual((keep(c, 'the words that were read'), keep(c, 'the words that were read'), [i['text'] for i in self.M.ideas()]), (True, False, ['the words that were read']))  # (kept once)
        d = tell('it will not go')
        self.d.matter_say = lambda mid, text: (False, 'its terminal is gone')
        self.assertEqual((say(d, 'it will not go'), self.M.ask(d)['state']), (False, 'judged'))  # (it did not go: judged words again, to be sent or kept)
        self.d.matter_say = lambda mid, text: (self.said.append((mid, text)), (True, {}))[1]
        self.assertEqual((say(d, 'it will not go'), self.M.ask(d)['state']), (True, 'sent'))
        q = self.M.ask_add('a question being answered', 'ask', '', '', 'answering')
        self.assertEqual((self.d.matter_act({'do': 'unsay', 'judged': q})[0], say(q, 'a question being answered'), self.M.ask(q)['state']), (False, False, 'answering'))  # (a question's id stops and sends nothing)

    def test_a_task_changed_is_read_anew_by_the_matters_at_once(self):
        d = types.SimpleNamespace(matters_tasks_at=time.time(), matters_tasks_got=['as it was'], find=lambda i: None, task_act=lambda b: (True, 'done'), tasks_tick=lambda e: [], everyone=[], lock=threading.Lock(), state={})
        d.matters_tasks = types.MethodType(S.Deck.matters_tasks, d)
        was, S.A.tasks_query = S.A.tasks_query, lambda **kw: ['as it is now']
        try:
            self.assertEqual(d.matters_tasks(), ['as it was'])  # (read a moment ago: not read again so soon)
            self.assertEqual(S.Deck.act(d, 'task', {'do': 'set', 'id': 't-1', 'status': 'done'}), (True, 'done'))
            self.assertEqual(d.matters_tasks(), ['as it is now'])  # (a page that marks a part done sees it done on its next reading)
        finally:
            S.A.tasks_query = was

    def test_a_page_s_own_name_brings_it_up_with_no_model_asked(self):
        self.model = lambda role, prompt: self.fail('a model was asked')
        for text, want in (('看板', ('board', '', 'day')), ('show me the board of The App', ('board', self.mid, 'day')), ('The App 的简报', ('brief', self.mid, 'day')), ('周报', ('review', '', 'week')),
                           ('给我看看记住的', ('mem', '', 'day')), ('对齐 The Library', ('sync', self.other, 'day')), ('Bot', ('desk', '', 'day'))):
            ok, r = self.d.matter_act({'do': 'tell', 'text': text})
            self.assertEqual((ok, r['kind'], (r['card'], r['matter'], r['span'])), (True, 'show', want), text)
        # (words the page sends to a matter only because they name it, and that are a page's name and no more: that page)
        ok, r = self.d.matter_act({'do': 'say', 'id': self.mid, 'text': 'The App 的看板', 'named': True})
        self.assertEqual((r['kind'], r['card'], r['matter'], self.said, self.asked), ('show', 'board', self.mid, [], []))
        self.assertEqual((len(self.M.asks(0, 'show')), self.M.asks(0, 'show')[0]['why']), (8, 'board'))
        # (on a matter's own page, or sent to the one picked, words are for its session whatever they are: 「同步」 answers an agent's question too)
        went = {'how': 'type', 'session': 's'}
        self.assertEqual([self.d.matter_act({'do': 'say', 'id': self.mid, 'text': t, **f}) for t, f in (('看板', {}), ('同步', {}), ('同步', {'named': 'yes'}), ('the board looks wrong, fix it', {'named': True}),
                                                                                                 ('The Library 的看板', {'named': True}), ('Go sync The App', {'named': True}))], [(True, went)] * 6)
        self.assertEqual([t for _, t in self.said], ['看板', '同步', '同步', 'the board looks wrong, fix it', 'The Library 的看板', 'Go sync The App'])

    def test_a_page_of_a_matter_is_called_up_by_the_name_it_was_given(self):
        self.model = lambda role, prompt: self.fail('a model was asked')
        act = lambda **b: self.d.matter_act(b)
        # (the pages of a matter: given by name, renamed by the name they had, never the deck itself, never a name that is none)
        self.d.cfg, self.d.is_deck = {'port': 7788, **ONCE}, types.MethodType(S.Deck.is_deck, self.d)
        self.assertEqual([act(do='product', id=self.mid, url=u, **k)[0] for u, k in (('http://127.0.0.1:8790/', {'name': 'console'}), ('http://127.0.0.1:22090/', {'name': 'flexproxy'}), ('http://127.0.0.1:22091/', {'name': 'proxy', 'was': 'flexproxy'}),
                                                                                    ('http://127.0.0.1:7788/', {'name': 'deck'}), ('http://localhost:7788/#/desk', {}), ('http://127.0.0.9:7788/', {}), ('http://x.example/', {'name': 'n' * 41}), ('http://x.example/', {'name': 7}),
                                                                                    (False, {'name': 'console'}), (None, {'name': 'console'}), ('', {'name': 'console', 'was': 7}), ('http://127.0.0.1:8790/', {'name': 'proxy', 'was': 'console'}), ('http://x.example/', {'name': 'x', 'was': 'gone'}))],
                         [True, True, True] + [False] * 10)  # (never the deck itself; only text is a name, an address, or "none"; not into another page's name; not a page that is gone)
        self.assertEqual([(p['name'], p['url']) for p in self.M.product(self.mid)['pages']], [('console', 'http://127.0.0.1:8790/'), ('proxy', 'http://127.0.0.1:22091/')])
        self.assertIn('40', act(do='product', id=self.mid, url='http://x.example/', name='n' * 41)[1])
        # (a page a session put there, out on the web: opened on any page only after the person's word, which is kept here)
        self.M.product_set(self.mid, 'https://docs.example/', 'docs', by='agent-1', ask=True)
        asks = lambda: [p['ask'] for p in self.M.product(self.mid)['pages'] if p['name'] == 'docs']
        self.assertEqual((asks(), act(do='product_ok', id=self.mid, name=7)[0], act(do='product_ok', id=self.mid, name='nope')[0], act(do='product_ok', id='m-none', name='docs')[0], asks(), act(do='product_ok', id=self.mid, name='docs')[0], asks()),
                         ([True], False, False, False, [True], True, [False]))
        self.assertTrue(act(do='product', id=self.mid, url='', name='docs', was='docs')[0])
        # (words that are nothing but a page's name, at the bot's line: that page of that matter, with no model asked and nothing typed)
        for text, b in (('打开 proxy', {'do': 'tell'}), ('the app proxy', {'do': 'say', 'id': self.mid, 'named': True}), ('打开 The App 的 console', {'do': 'say', 'id': self.mid, 'named': True}), ('把 console 调出来，需要在这里打开', {'do': 'tell'})):
            ok, r = act(text=text, **b)
            self.assertEqual((ok, r['kind'], r['card'], r['matter'], r['page'], self.said), (True, 'show', 'product', self.mid, 'console' if 'console' in text else 'proxy', []), text)
        # (the thing that was built by another of its names, with a matter named: its product, the page last given or shown)
        ok, r = act(do='say', id=self.mid, text='打开 The App 的控制台', named=True)
        self.assertEqual((r['kind'], r['card'], r['matter'], r.get('page'), self.said), ('show', 'product', self.mid, None, []))
        # (said to the matter itself, on its page or picked: with a verb, its page; the bare name is for its agent. A page of another matter is not what words said to this one name)
        self.assertEqual((act(do='say', id=self.mid, text='打开 proxy')[1]['page'], act(do='say', id=self.mid, text='proxy')[1], act(do='say', id=self.other, text='打开 proxy')[1], [t for _, t in self.said]),
                         ('proxy', {'how': 'type', 'session': 's'}, {'how': 'type', 'session': 's'}, ['proxy', '打开 proxy']))
        self.assertEqual([a['why'] for a in self.M.asks(0, 'show')], ['product'] * 6)  # (each is in the record of what was said, as shown)
        # (a model that reads the words is told the pages, and may name one of them)
        seen = []
        self.model = lambda role, prompt: (seen.append(prompt), json.dumps({'kind': 'show', 'card': 'product', 'matter': self.mid, 'page': 'Proxy', 'why': 'the proxy they built'}))[1]
        ok, r = act(do='tell', text='那个代理做得怎么样了，打开我看一眼')
        self.assertEqual((r['kind'], r['matter'], r['page'], f'{self.mid} | The App | idle |  | console, proxy' in seen[0]), ('show', self.mid, 'proxy', True))

    def test_a_page_a_session_shows_is_kept_with_its_matter_and_told_to_the_desk(self):
        d, M = self.d, self.M
        d.cfg, d.kept, d.shows = {'port': 7788}, {'k-1': {'live': 'claude:agent-1'}}, []
        for name in ('show_page', 'is_deck', 'is_near'):
            setattr(d, name, types.MethodType(getattr(S.Deck, name), d))
        ss = {'agent-1': {'id': 'claude:agent-1', 'name': 'agent-1', 'title': 'Building the app', 'cwd': '/nowhere'}}
        show = lambda now, frm='agent-1', **r: d.show_page({'from': frm, **r}, ss, now)
        pages = lambda mid: [(p['name'], p['url'], p['by']) for p in M.product(mid)['pages']]
        # (the matter named: kept as its page, by the session that showed it, and noted for the desk)
        ev = show(100, url=' http://127.0.0.1:8790/ ', name=' the  console ', **{'for': 'the app'})
        self.assertEqual((ev['matter'], ev['name'], ev['url'], ev['from'], ev['title'], ev['near'], ev['at'], pages(self.mid)),
                         (self.mid, 'the console', 'http://127.0.0.1:8790/', 'agent-1', 'Building the app', True, 100, [('the console', 'http://127.0.0.1:8790/', 'agent-1')]))
        # (shown again with no name and no matter: the page it is, by the name it has; another page at the same host and port: the same matter's)
        self.assertEqual([(e['matter'], e['name']) for e in (show(101, url='http://127.0.0.1:8790/'), show(102, url='http://127.0.0.1:8790/admin', name='admin'))], [(self.mid, 'the console'), (self.mid, 'admin')])
        # (the repository of the folder the session stood in comes before an address seen before: a port is used by one thing, then by another)
        repo = f'{self.dir}/lib'
        os.makedirs(f'{repo}/src'), subprocess.run(['git', 'init', '-q', '-b', 'main', repo], check=True)
        temp, S.MT.TEMP = S.MT.TEMP, ()  # (the module's notion of a temporary folder, set aside: this test lives in one)
        self.addCleanup(setattr, S.MT, 'TEMP', temp)
        M.roots.cache, M.roots.at = {}, time.time()
        with self.book.tx() as c:
            lib = M._matter(c, 'repo', M.roots.of(repo), 'lib', 1)
        self.assertEqual(M.roots.of(f'{repo}/src'), M.roots.of(repo))
        self.assertEqual([(e['matter'], e['name']) for e in (show(103, url='http://127.0.0.1:8790/', name='lib docs', cwd=f'{repo}/src'), show(104, url='http://localhost:5173/', cwd=repo))], [(lib, 'lib docs'), (lib, '')])
        # (… then where the session's last words went; and with nothing to say whose it is, it is shown all the same, kept nowhere)
        with self.book.tx() as c:
            c.execute("INSERT INTO went (kept, seg, n, matter, how, at) VALUES ('k-1', 1, 1, ?, 'steps', 5)", (self.other,))
        before = sum(len(M.product(m)['pages']) for m in (self.mid, self.other, lib))
        ev, far, lone = show(105, url='http://10.0.0.7:9000/x', name='staging'), show(106, url='https://docs.example/guide', name='guide'), show(107, frm='agent-9', url='https://elsewhere.example/x')
        self.assertEqual(((ev['matter'], ev['near']), (far['matter'], far['near']), (lone['matter'], lone['near'], lone['title']), sum(len(M.product(m)['pages']) for m in (self.mid, self.other, lib)) - before),
                         ((self.other, True), (self.other, False), ('', False, ''), 2))
        # (out on the web: kept as a page that waits for the person's word; near: not)
        self.assertEqual([(p['name'], p['ask']) for p in M.product(self.other)['pages']], [('staging', False), ('guide', True)])
        # (what the person gave a matter, a session does not change: their page keeps its address and its name, and a page shown under their name lies beside it)
        mine = M.add('Mine')
        M.product_set(mine, 'http://127.0.0.1:6001/', 'home', now=1), M.product_set(mine, 'http://127.0.0.1:6002/', now=2)
        evs = [show(110 + i, url=u, name=n, **{'for': 'mine'}) for i, (u, n) in enumerate((('http://127.0.0.1:6009/', 'home'), ('http://127.0.0.1:6001/', 'renamed'), ('http://127.0.0.1:6002/', 'second')))]
        self.assertEqual(([(e['matter'], e['name']) for e in evs], pages(mine)), ([(mine, 'home 2'), (mine, 'home'), (mine, 'second')], [('home', 'http://127.0.0.1:6001/', ''), ('second', 'http://127.0.0.1:6002/', ''), ('home 2', 'http://127.0.0.1:6009/', 'agent-1')]))
        # (a matter the person put away is nobody's to show a page in: not by its name, not by an address it has)
        M.set(mine, hidden=True)
        self.assertEqual([show(120 + i, frm='agent-9', url=u, **k)['matter'] for i, (u, k) in enumerate((('http://127.0.0.1:6001/x', {}), ('http://127.0.0.1:6050/', {'for': 'mine'})))], ['', ''])
        self.assertEqual(len(pages(mine)), 3)
        M.set(mine, hidden=False)
        # (two at one moment: each at a moment of its own, by which the page tells the seen from the new)
        a, b = show(130, url='http://127.0.0.1:6100/'), show(130, url='http://127.0.0.1:6101/')
        self.assertEqual((a['at'], b['at'] > a['at'], b['at'] - a['at'] < 1), (130, True, True))
        # (what cannot be written is left out of what is noted: the desk is told of it in text that can always be sent)
        ss['bad\x00'] = {'id': 'x', 'title': 'ti\ud800tle\x07', 'cwd': 7}
        ev = d.show_page({'from': 'bad\x00\udfff', 'url': 'http://127.0.0.1:6200/', 'name': 'ok', 'for': 9, 'cwd': ['x']}, ss, 140)
        self.assertEqual((ev['from'], ev['title'], ev['matter'], json.loads(json.dumps(d.shows, ensure_ascii=False).encode('utf-8'))[-1]['id']), ('bad', '', '', ev['id']))
        ss['bad'] = {'id': 'x', 'title': 'ti\ud800tle\x07', 'cwd': 7}
        self.assertEqual(d.show_page({'from': 'bad', 'url': 'http://127.0.0.1:6201/'}, ss, 141)['title'], 'title')
        del d.shows[:]
        for i, u in enumerate(('http://127.0.0.1:8790/admin', 'http://127.0.0.1:8790/', 'http://localhost:5173/', 'http://10.0.0.7:9000/x', 'https://docs.example/guide', 'https://elsewhere.example/x')):
            show(150 + i, frm='agent-9' if 'elsewhere' in u else 'agent-1', url=u)
        # (what is no address to show: not of the web, with a name and password in it, this deck itself by any name of it, a name that is none, what is not text)
        self.assertEqual([show(160, url=u, **k) for u, k in (('javascript:alert(1)', {}), ('file:///etc/passwd', {}), ('http://u:p@x.example/', {}), ('http://127.0.0.1:7788/#/desk', {}), ('http://localhost:7788', {}), ('http://localhost.:7788/', {}),
                                                              ('http://127.0.0.2:7788/', {}), ('http://[::1]:7788/', {}), ('http://x.example:99999/', {}), ('HTTP://x.example/', {}), ('http://x.example/\ud800', {}), (7, {}), (None, {}),
                                                              ('http://x.example/', {'name': 'n' * 41}), ('http://x.example/', {'name': 7}), ('', {}), ('http://x.example/' + 'a' * 2000, {}))], [None] * 17)
        # (what the desk is told: each address once, the latest last, no more than a dozen)
        self.assertEqual(([e['url'] for e in d.shows], [e['at'] for e in d.shows]), (['http://127.0.0.1:8790/admin', 'http://127.0.0.1:8790/', 'http://localhost:5173/', 'http://10.0.0.7:9000/x', 'https://docs.example/guide', 'https://elsewhere.example/x'], [150, 151, 152, 153, 154, 155]))
        for i in range(20):
            show(200 + i, url=f'http://127.0.0.1:{4000 + i}/')
        self.assertEqual((len(d.shows), d.shows[-1]['url'], len({e['id'] for e in d.shows})), (12, 'http://127.0.0.1:4019/', 12))
        self.assertEqual(len(show(50000, url='http://127.0.0.1:4019/') and d.shows), 1)  # (those of half a day ago are let go)
        # (which addresses are near: this machine and the network it stands in. Not what is out on the web, in whatever way it is written, nor a name that only looks near)
        self.assertEqual([d.is_near(u) for u in ('http://localhost:3000', 'http://app.localhost/', 'http://127.0.0.1:1', 'http://[::1]:8080/', 'http://192.168.1.4/', 'http://100.64.3.2:8790/', 'http://169.254.1.1/', 'http://[::ffff:127.0.0.1]/', 'http://[fd00::1]/',
                                                 'https://example.com/', 'http://8.8.8.8/', 'http://[::ffff:8.8.8.8]/', 'http://[2001:4860:4860::8888]/', 'http://192.0.2.1/', 'http://localhost.example.com/', 'http://2130706433/', 'http://[::1', 'nonsense')], [True] * 9 + [False] * 9)

    def test_what_was_built_is_put_in_front_of_the_person_when_they_ask_to_see_it(self):
        self.model = lambda role, prompt: self.fail('a model was asked')
        say = lambda text, **f: self.d.matter_act({'do': 'say', 'id': self.mid, 'text': text, **f})
        # (asked for as people ask: at the bot's line, with the matter named)
        for text in ('那就打开The App界面吧', '打开the app页面，需要在这里打开', '打开 The App 界面'):
            ok, r = say(text, named=True)
            self.assertEqual((ok, r['kind'], r['card'], r['matter'], self.said), (True, 'show', 'product', self.mid, []), text)
        # (… and said to the matter itself, on its page or picked: with a verb, its own page; a bare word is still for its agent)
        ok, r = say('把界面打开')
        self.assertEqual((r['kind'], r['card'], r['matter'], self.said), ('show', 'product', self.mid, []))
        self.assertEqual((say('界面')[1], say('打开界面看看报错')[1], [t for _, t in self.said]), ({'how': 'type', 'session': 's'}, {'how': 'type', 'session': 's'}, ['界面', '打开界面看看报错']))
        del self.said[:]
        # (asked to open something that is no page's name by the rule: read by the bot before it is typed into a session.
        # It may be the product by another word; it may be words for the agent after all, shown first; and when the reading
        # fails or says neither, they go on to the matter named, as they always did, and nothing is left lying)
        seen = []
        def model(role, prompt):
            seen.append(role)
            return self.reply
        self.model = model
        self.reply = json.dumps({'kind': 'show', 'card': 'product', 'matter': self.mid, 'why': 'its admin side is what was built'})
        ok, r = say('打开 The App 的管理端', named=True)
        self.assertEqual((r['kind'], r['card'], r['matter'], r['page'], self.said, seen), ('show', 'product', self.mid, '', [], ['summary']))
        self.reply = json.dumps({'kind': 'say', 'matter': self.mid, 'why': 'an order'})
        ok, r = say('打开 The App 的调试开关', named=True)
        self.assertEqual((r['kind'], r['matter'], bool(r['judged']), self.said), ('say', self.mid, True, []))
        self.assertEqual((say('打开 The App 的调试开关', judged=r['judged'])[1], self.said), ({'how': 'type', 'session': 's'}, [(self.mid, '打开 The App 的调试开关')]))
        del self.said[:]
        ideas, work = len(self.M.ideas(state=None)), len(self.M.asks(0, 'work'))
        self.reply = json.dumps({'kind': 'idea', 'matter': '', 'why': 'unclear'})
        self.assertEqual((say('打开 The App 的那个东西', named=True)[1], self.said), ({'how': 'type', 'session': 's'}, [(self.mid, '打开 The App 的那个东西')]))
        self.reply = 'not json at all'
        self.assertEqual((say('open The App thing', named=True)[1], len(self.said)), ({'how': 'type', 'session': 's'}, 2))
        def broken(role, prompt):
            raise RuntimeError('exit 1')
        self.model = broken
        self.assertEqual((say('显示 The App 的状态', named=True)[1], len(self.said), len(self.M.ideas(state=None)) - ideas, len(self.M.asks(0, 'work')) - work), ({'how': 'type', 'session': 's'}, 3, 0, 0))
        # (words that do not begin by asking to see anything are never read first: as fast as before)
        self.model = lambda role, prompt: self.fail('a model was asked')
        self.assertEqual((say('The App 的测试挂了，看看', named=True)[1], say('x' * 90 + ' 打开 The App', named=True)[1]), ({'how': 'type', 'session': 's'},) * 2)

    def test_a_card_called_up_costs_one_reading_and_sends_nothing(self):
        self.model = lambda role, prompt: json.dumps({'kind': 'show', 'card': 'board', 'matter': self.mid, 'why': 'wants to look'})
        ok, r = self.d.matter_act({'do': 'tell', 'text': 'how do the parts of the app stand, as a picture'})
        self.assertEqual((ok, r['kind'], r['card'], r['matter'], len(self.asked), self.said), (True, 'show', 'board', self.mid, 1, []))
        self.assertIn('"board" (the parts by stage', self.asked[0][1])  # (the reading is told which cards there are)
        self.assertEqual([(a['kind'], a['state'], a['why']) for a in self.M.asks(0, 'show')], [('show', 'shown', 'board')])
        self.model = lambda role, prompt: json.dumps({'kind': 'show', 'card': 'review', 'span': 'week'})
        ok, r = self.d.matter_act({'do': 'tell', 'text': 'what did last week come to'})
        self.assertEqual((r['kind'], r['card'], r['span'], self.M.asks(0, 'show')[0]['why']), ('show', 'review', 'week', 'review:week'))
        self.model = lambda role, prompt: json.dumps({'kind': 'show', 'card': 'brief'}) if role == 'summary' else json.dumps({'answer': 'x', 'used': []})
        ok, r = self.d.matter_act({'do': 'tell', 'text': 'how does it stand'})  # (which matter's? none named: answered from the record instead)
        self.assertEqual(r['kind'], 'ask')
        self.wait(r['ask'])

    def test_what_a_model_is_not_given_to_read(self):
        self.model = lambda role, prompt: json.dumps({'kind': 'say', 'matter': self.mid, 'why': 'x'})
        long = 'do this. ' * 500 + 'No: only keep it as a note.'
        ok, r = self.d.matter_act({'do': 'tell', 'text': long})
        self.assertEqual((ok, r['kind'], self.asked, self.M.ideas()[0]['text'] == long), (True, 'idea', [], True))  # (too long to be judged by its beginning: kept whole, no model asked)
        self.assertEqual(self.d.matter_act({'do': 'ask', 'text': 'x' * 4001})[0], False)
        self.d.cfg = {'models': {'summary': {'source': 'pi'}, 'assist': {'source': 'codex'}, 'bot': {'source': 'none'}}}
        ok, r = self.d.matter_act({'do': 'tell', 'text': 'ship it'})
        self.assertEqual((ok, r['kind'], 'Pi' in r['msg'], self.asked), (True, 'idea', True, []))  # (a model that comes with a shell is not given the person's words)
        ok, r = self.d.matter_act({'do': 'ask', 'text': 'what happened'})
        v = self.wait(r['ask'])
        self.assertEqual((v['state'], 'Pi' in v['answer'], self.asked), ('failed', True, []))  # (… nor the record)

    def test_a_question_is_answered_in_the_background_and_anything_else_or_a_failed_reading_is_kept(self):
        def model(role, prompt):
            if role == 'summary':
                return json.dumps({'kind': 'ask', 'matter': '', 'why': 'about the record', 'terms': ['nothing in here'], 'days': 3})
            return json.dumps({'answer': 'It is done [S1].', 'used': ['S1']})
        self.model = model
        ok, r = self.d.matter_act({'do': 'tell', 'text': 'what was done yesterday'})
        self.assertEqual((ok, r['kind']), (True, 'ask'))
        v = self.wait(r['ask'])
        self.assertEqual((v['state'], '记录' in v['answer'] or 'record' in v['answer'], v['sources'], len(self.asked)), ('answered', True, [], 1))  # (nothing in the record bears on it: said so, and no second call made)
        self.assertEqual((v['next']['do'], v['next']['state'], v['next']['prompt'], self.said), ('start', 'open', 'what was done yesterday', []))
        self.assertEqual([(w.get('ask'), w['st']) for w in self.M.desk({}, [])['today']], [(r['ask'], 'next')])  # (… and it is listed as waiting on the person, not as answered)  # (… and that is not where it ends: a session can be put to finding out, by the person's word)
        self.assertEqual((self.d.matter_act({'do': 'next', 'ask': r['ask'], 'how': 'go', 'place': self.dir})[0], self.begun), (True, [(self.dir, 'what was done yesterday')]))
        self.d.matters_tasks = lambda: [{'id': 't-1', 'scope': 'p-x', 'title': 'Reports', 'status': 'done', 'now': 'merged yesterday', 'at': time.time(), 'decisions': [], 'sessions': []}]
        ok, r = self.d.matter_act({'do': 'ask', 'text': 'what was done yesterday'})
        v = self.wait(r['ask'])
        self.assertEqual((v['state'], v['answer'], [x['kind'] for x in v['sources']], self.asked[-1][0]), ('answered', 'It is done [S1].', ['task'], 'assist'))
        self.assertIn('merged yesterday', self.asked[-1][1])
        def broken(role, prompt):
            raise RuntimeError('exit 1')
        self.model = broken
        ok, r = self.d.matter_act({'do': 'tell', 'text': 'said while the model was down'})
        self.assertEqual((ok, r['kind'], 'exit 1' in r['msg'], self.M.ideas()[0]['text']), (True, 'idea', True, 'said while the model was down'))  # (never lost)
        ok, r = self.d.matter_act({'do': 'ask', 'text': 'and now'})
        self.assertEqual(self.wait(r['ask'])['state'], 'failed')
        self.assertEqual([self.d.matter_act({'do': 'tell', 'text': t})[0] for t in ('', 'x' * 20001)], [False, False])

    def test_words_that_fit_no_matter_are_worked_out_and_end_in_a_step_the_person_takes(self):
        self.d.matters_tasks = lambda: [{'id': 't-1', 'scope': 'p-x', 'title': 'Reports', 'status': 'doing', 'now': 'a page of what was said', 'at': time.time(), 'decisions': [], 'sessions': []}]
        nx = {'do': 'start', 'matter': self.mid, 'prompt': 'Add a first page of everything said, as the reports do.', 'why': 'new work'}
        def model(role, prompt):
            if role == 'summary':
                return json.dumps({'kind': 'idea', 'matter': '', 'why': 'fits none', 'terms': ['Reports']})
            return json.dumps({'answer': 'It bears on the reports [S1].', 'used': ['S1'], 'next': nx})
        self.model, self.d.matter_say = model, self.live
        ok, r = self.d.matter_act({'do': 'tell', 'text': 'a first page of everything said'})
        self.assertEqual((ok, r['kind'], self.M.ideas()), (True, 'work', []))  # (not put away as a thought and left)
        v = self.wait(r['ask'])
        self.assertEqual((v['state'], v['answer'], [x['kind'] for x in v['sources']], v['next']), ('answered', 'It bears on the reports [S1].', ['task'], {**nx, 'state': 'open', 'idea': ''}))
        self.assertEqual((self.asked[-1][0], 'a page of what was said' in self.asked[-1][1], f'{self.mid} | The App' in self.asked[-1][1], self.said, self.begun), ('assist', True, True, [], []))  # (worked out from the record and the matters; nothing begun by a model's word)
        today = lambda: [(w.get('work') or w.get('idea'), w['st']) for w in self.M.desk({}, [])['today']]
        self.assertEqual(today(), [(r['ask'], 'next')])
        # (the step taken: the words, made whole, go to the matter's session; once)
        took = [self.d.matter_act({'do': 'next', 'ask': r['ask'], 'how': 'go'}) for _ in range(2)]
        self.assertEqual(([t[0] for t in took], self.said, took[0][1]['kept']), ([True, False], [(self.mid, nx['prompt'])], 'k-live'))
        got = self.M.ask(r['ask'])['next']
        self.assertEqual((got['state'], got['do'], got['kept'], got['session'], got['how'], today()), ('done', 'say', 'k-live', 's', 'type', [(r['ask'], 'handed')]))
        self.assertEqual([self.d.matter_act({'do': 'next', 'ask': r['ask'], 'how': h})[0] for h in ('keep', 'drop', 'go', 'what')], [False] * 4)  # (handed on: not kept or dropped after that, nor sent again)

    def test_what_was_found_is_seen_while_it_is_read_and_a_page_is_named_only_from_the_record(self):
        self.d.matters_tasks = lambda: [{'id': 't-1', 'scope': 'p-x', 'title': 'Proxy', 'status': 'doing', 'now': 'the demo runs at http://127.0.0.1:22090/ once started', 'at': time.time(), 'decisions': [], 'sessions': []},
                                        {'id': 't-2', 'scope': 'p-x', 'title': 'Proxy docs', 'status': 'done', 'now': 'written', 'at': time.time(), 'decisions': [], 'sessions': []}]
        seen = []
        def model(role, prompt):
            if role == 'summary':
                return json.dumps({'kind': 'idea', 'matter': '', 'why': '', 'terms': ['Proxy']})
            seen.append(self.M.ask(self.M.asks(0, 'work')[0]['id']))  # (as the page would read it while the model is still reading)
            return json.dumps({'answer': 'It runs there [S1].', 'used': ['S1'], 'next': {'do': 'start', 'matter': self.mid, 'prompt': 'Start it.'},
                               'blocks': [{'kind': 'page', 'title': 'its interface', 'url': 'http://127.0.0.1:22090/'}, {'kind': 'page', 'url': 'http://127.0.0.1:1/'}, {'kind': 'page', 'url': 'https://made.up.example/'}]})
        self.model = model
        ok, r = self.d.matter_act({'do': 'tell', 'text': 'start the proxy and show me its interface'})
        v = self.wait(r['ask'])
        self.assertEqual(([x['id'] for x in seen[0]['found']], seen[0]['state'], seen[0]['sources']), (['S1', 'S2'], 'answering', []))
        self.assertEqual(([x['id'] for x in v['found']], [x['id'] for x in v['sources']], v['blocks']), (['S1', 'S2'], ['S1'], [{'kind': 'page', 'title': 'its interface', 'url': 'http://127.0.0.1:22090/'}]))  # (what was read stays beside what was used; an address the record does not hold is not a page to open)
        self.assertEqual(self.M.ask_found(r['ask'], [{'id': 'S9'}]), False)  # (once answered, what was found is what it was)
        read = lambda bs, text=None: [b.get('url') for b in S.MT.Matters.blocks_read(bs, (), text)]
        self.assertEqual((read([{'kind': 'page', 'url': u} for u in ('javascript:alert(1)', 'http://a.example/x y', 'ftp://a.example/', 7, 'http://' + 'a' * 2100, 'http://a.example/x')]), read([{'kind': 'page', 'url': 'http://a.example/x'}], 'see http://b.example/')), (['http://a.example/x'], []))
        text = 'It runs at http://127.0.0.1:1234/app. See (http://b.example/docs), or https://c.example/go?to=http://d.example/x，还有 http://e.example/页。'
        self.assertEqual([read([{'kind': 'page', 'url': u}], text) for u in ('http://127.0.0.1:1234/app', 'http://127.0.0.1:1234/', 'http://127.0.0.1:1234/app.', 'http://b.example/docs', 'http://b.example/docs)', 'http://d.example/x', 'https://c.example/go?to=http://d.example/x', 'http://e.example/页')],
                         [['http://127.0.0.1:1234/app'], [], [], ['http://b.example/docs'], [], [], ['https://c.example/go?to=http://d.example/x'], ['http://e.example/页']])  # (not a part of a longer one, not one named inside another, not with the sentence's full stop)

    def test_the_step_can_be_kept_dropped_changed_or_begun_in_a_folder(self):
        def model(role, prompt):
            if role == 'summary':
                return json.dumps({'kind': 'idea', 'matter': '', 'why': ''})
            return json.dumps({'answer': 'Nothing in the record bears on it.', 'next': self.nx})
        self.model, self.d.matter_say = model, self.live
        tell = lambda text: self.wait(self.d.matter_act({'do': 'tell', 'text': text})[1]['ask'])
        today = lambda: sorted((w.get('work') or w.get('idea'), w['st']) for w in self.M.desk({}, [])['today'])
        # (a thought, by the model's reading: among the ideas at once, with the matter it bears on, and one line for it, not two)
        self.nx = {'do': 'keep', 'matter': self.other, 'why': 'a preference'}
        a = tell('I like the quiet look better')
        self.assertEqual((a['next']['state'], a['next']['prompt'], [(i['id'] == a['next']['idea'], i['matter'], i['text']) for i in self.M.ideas()], today()), ('kept', '', [(True, self.other, 'I like the quiet look better')], [(a['id'], 'idea')]))
        # (… and still theirs to have done after all: in a folder of a workspace, with their own words when none were written for it)
        self.assertEqual(self.d.matter_act({'do': 'next', 'ask': a['id'], 'how': 'go', 'place': f'{self.dir}/gone'})[0], False)  # (a folder that is not there, or none of a workspace's)
        self.assertEqual((self.d.matter_act({'do': 'next', 'ask': a['id'], 'how': 'go', 'place': '/etc'})[0], self.M.ask(a['id'])['next']['state'], self.begun), (False, 'kept', []))
        ok, r = self.d.matter_act({'do': 'next', 'ask': a['id'], 'how': 'go', 'place': self.dir})
        got = self.M.ask(a['id'])['next']
        self.assertEqual((ok, self.begun, got['state'], got['do'], got['kept'], got['how'], self.M.ideas(state=None)[0]['state']), (True, [(self.dir, 'I like the quiet look better')], 'done', 'start', 'k-new', 'start', 'used'))
        # (a step to begin, with no matter named: not gone until a place is; then to another matter, in other words, by the person's say)
        self.nx = {'do': 'start', 'matter': 'm-nowhere', 'prompt': 'Look into the cache.'}
        b = tell('the cache again')
        self.assertEqual((b['next']['matter'], self.d.matter_act({'do': 'next', 'ask': b['id'], 'how': 'go'})[0], self.M.ask(b['id'])['next']['state'], self.said), ('', False, 'open', []))
        ok, r = self.d.matter_act({'do': 'next', 'ask': b['id'], 'how': 'go', 'matter': self.other, 'text': 'Look into the cache of the library.'})
        self.assertEqual((ok, self.said, self.M.ask(b['id'])['next']['matter']), (True, [(self.other, 'Look into the cache of the library.')], self.other))
        # (kept by the person: a thought from then on; dropped: gone from what is open)
        self.nx = {'do': 'start', 'matter': '', 'prompt': 'x'}
        c, e = tell('maybe a dark look'), tell('never mind this')
        self.assertEqual((self.d.matter_act({'do': 'next', 'ask': c['id'], 'how': 'keep'})[0], self.d.matter_act({'do': 'next', 'ask': e['id'], 'how': 'drop'})[0]), (True, True))
        self.assertEqual((self.M.ask(c['id'])['next']['state'], self.M.ask(e['id'])['next']['state'], [i['text'] for i in self.M.ideas()], dict(today())[c['id']], dict(today())[e['id']]),
                         ('kept', 'dropped', ['maybe a dark look'], 'idea', 'dropped'))
        # (sending that fails leaves the step open, to be taken again)
        self.d.matter_say = lambda mid, text: (False, {'msg': 'stopped at a prompt', 'kept': 'k-live'})
        f = tell('and this one')
        self.assertEqual((self.d.matter_act({'do': 'next', 'ask': f['id'], 'how': 'go', 'matter': self.mid})[0], self.M.ask(f['id'])['next']['state']), (False, 'open'))

    def test_words_go_once_whatever_fails_after_and_only_into_a_folder_that_is_a_workspace_s(self):
        def model(role, prompt):
            if role == 'summary':
                return json.dumps({'kind': 'idea', 'matter': '', 'why': ''})
            return json.dumps({'answer': 'x', 'next': {'do': 'start', 'matter': self.mid, 'prompt': 'Do it.'}})
        self.model, self.d.matter_say = model, self.live
        tell = lambda text: self.wait(self.d.matter_act({'do': 'tell', 'text': text})[1]['ask'])
        nx = lambda a: self.M.ask(a['id'])['next']
        go = lambda a, **kw: self.d.matter_act({'do': 'next', 'ask': a['id'], 'how': 'go', **kw})
        # (the session's title cannot be read after it began: the words have gone all the same, and the step says so)
        a = tell('one')
        self.d.book = types.SimpleNamespace(get=lambda kid: 1 / 0, spaces=self.book.spaces)
        self.assertEqual((go(a, place=self.dir)[0], nx(a)['state'], nx(a)['kept'], self.begun, go(a)[0]), (True, 'done', 'k-new', [(self.dir, 'Do it.')], False))
        self.d.book = self.book
        # (the sending itself failed in the middle: whether they went is not known. The step is theirs again and says so)
        b = tell('two')
        def broke(mid, text):
            self.said.append((mid, text))
            raise OSError('the terminal went away')
        self.d.matter_say = broke
        with self.assertRaises(OSError):
            go(b)
        self.assertEqual((nx(b)['state'], nx(b)['maybe'] > 0, len(self.said)), ('open', True, 1))
        # (what became of a step could not be written: it is not in hand for ever, and when taken again it says the words may have gone)
        self.d.matter_say = self.live
        c = tell('three')
        self.assertEqual((self.M.next_take(c['id'], now=1000)['state'], self.M.next_take(c['id'], now=1500), nx(c)['state']), ('open', None, 'going'))
        again = self.M.next_take(c['id'], now=1700)
        self.assertEqual((again['state'], again['maybe'], self.M.next_set(c['id'], again, state='open', maybe=again['maybe'])), ('open', 1000, True))
        # (words the person emptied are not replaced by the ones they took out; words of their own are the ones that go)
        e = tell('four')
        self.assertEqual((go(e, text='   ')[0], go(e, text='')[0], nx(e)['state'], go(e, text=' My own words. ')[0], self.said[-1]), (False, False, 'open', True, (self.mid, 'My own words.')))
        # (a folder: one of a workspace's as the record has it now, named exactly, and there)
        f, begun = tell('five'), len(self.begun)
        for place in ('/etc', f'{self.dir}/', f'{self.dir}/../{os.path.basename(self.dir)}', f'{self.dir}/gone', f'{self.dir}/spaced ', f'{self.dir}/spaced', ' ' + self.dir, ['x'], 7):
            self.assertEqual((go(f, place=place)[0], nx(f)['state'], len(self.begun)), (False, 'open', begun), place)  # ('/etc' is in what the page was last told, and in no workspace)
        self.book.space_set(self.space, archived=True)
        self.assertEqual((go(f, place=self.dir)[0], len(self.begun)), (False, begun))  # (a workspace put away a moment ago: its folders are not offered any more, whatever the page still shows)
        self.book.space_set(self.space, archived=False)
        self.assertEqual((go(f, place=self.dir)[0], self.begun[-1]), (True, (self.dir, 'Do it.')))
        # (the thought a step is kept as is one thought: dropped, then kept again, it is open again; used elsewhere, the sentence stands as used)
        self.model = lambda role, prompt: json.dumps({'kind': 'idea', 'matter': '', 'why': ''}) if role == 'summary' else json.dumps({'answer': 'x', 'next': {'do': 'keep', 'matter': self.mid}})
        g = tell('a thought')
        iid = nx(g)['idea']
        state = lambda: next(i['state'] for i in self.M.ideas(state=None) if i['id'] == iid)
        st = lambda: next(w['st'] for w in self.M.desk({}, [])['today'] if w.get('work') == g['id'])
        self.d.matter_act({'do': 'next', 'ask': g['id'], 'how': 'drop'})
        dropped = (state(), st())
        self.d.matter_act({'do': 'next', 'ask': g['id'], 'how': 'keep'})
        self.assertEqual((dropped, state(), st(), nx(g)['idea'] == iid, len(self.M.ideas(state=None))), (('dropped', 'dropped'), 'open', 'idea', True, 1))
        self.M.idea_set(iid, state='used', used='became a part')
        self.assertEqual(st(), 'used')
        # (the word a sentence became: said in the session it went to, the same words, at the handing on or after; and a sentence stands as that word stands)
        step = {'state': 'done', 'kept': 'k1', 'prompt': 'go  on\nwith it', 'at': 1000}
        words = [{'kept': 'k1', 'text': 'go on with it', 'at': 400, 'st': 'cut'}, {'kept': 'k2', 'text': 'go on with it', 'at': 1001, 'st': 'cut'}, {'kept': 'k1', 'text': 'go on with it', 'at': 1300, 'st': 'done'}, {'kept': 'k1', 'text': 'go on with it', 'at': 990, 'st': 'go'}]
        self.assertEqual((self.M.became(step, words)['at'], self.M.became(step, words[:2]), self.M.became({**step, 'state': 'open'}, words), self.M.work_st({'state': 'answered', 'kind': 'work', 'next': step}, words[3]), self.M.work_st({'state': 'answered', 'kind': 'work', 'next': step})),
                         (990, None, None, 'go', 'handed'))

    def test_what_is_not_worked_out_still_has_its_step_and_sent_words_say_where_they_went(self):
        def model(role, prompt):
            if role == 'summary':
                return json.dumps({'kind': 'idea', 'matter': self.mid, 'why': ''})
            raise RuntimeError('exit 1')
        self.model = model
        ok, r = self.d.matter_act({'do': 'tell', 'text': 'tidy the settings page'})
        v = self.wait(r['ask'])
        self.assertEqual((v['state'], 'exit 1' in v['answer'], v['next']), ('failed', True, {'do': 'start', 'matter': self.mid, 'prompt': 'tidy the settings page', 'why': '', 'state': 'open', 'idea': ''}))
        self.assertEqual((self.d.matter_act({'do': 'next', 'ask': r['ask'], 'how': 'go'})[0], self.said), (True, [(self.mid, 'tidy the settings page')]))
        # (the deck stopped while words were being worked out, or with a step in hand: neither is where they end)
        a, b = self.M.ask_add('worked on when it stopped', 'work', self.mid, '', 'answering', now=10), self.M.ask_add('in hand when it stopped', 'work', '', '', 'answering', now=11)
        self.M.ask_set(b, 'answered', answer='x', sources=[], next=self.M.next_of({'do': 'start', 'prompt': 'p'}, 't'), frm=('answering',))
        self.assertEqual(self.M.next_take(b)['state'], 'open')
        self.M.settle()
        self.assertEqual((self.M.ask(a)['state'], self.M.ask(a)['next']['do'], self.M.ask(a)['next']['matter'], self.M.ask(a)['next']['prompt'], self.M.ask(b)['next']['state']), ('failed', 'start', self.mid, 'worked on when it stopped', 'open'))
        # (… and whether the words in hand went before it stopped is not known: the step says so, and they do not go again unknown to the person)
        self.assertEqual((self.M.ask(b)['next']['maybe'] > 0, 'maybe' in self.M.ask(a)['next']), (True, False))
        # (words read as being for a matter, once sent: the session they went to is kept with them)
        self.model = lambda role, prompt: json.dumps({'kind': 'say', 'matter': self.mid, 'why': 'x'})
        self.d.matter_say = lambda mid, text: (True, {'how': 'start', 'session': 'The App · 2', 'kept': 'k-7'})
        ok, r = self.d.matter_act({'do': 'tell', 'text': 'go on with it'})
        self.assertEqual(self.M.ask(r['judged'])['went'], {})
        self.d.matter_act({'do': 'say', 'id': self.mid, 'text': 'go on with it', 'judged': r['judged']})
        w = self.M.ask(r['judged'])['went']
        self.assertEqual((w['kept'], w['session'], w['how'], w['at'] > 0, self.M.asks(0, 'say')[0]['went']['kept']), ('k-7', 'The App · 2', 'start', True, 'k-7'))


def free_port():
    with socket.socket() as s:
        s.bind(('127.0.0.1', 0))
        return s.getsockname()[1]


class BotLooksFirst(unittest.TestCase):
    """The bot reads what was said at the line on the agent it is set to, after looking things up with the deck's tools
    (2026-12-04: 「在控制台打开新做的一壶千年的游戏」 went to the game workbench: the bot saw only the matters at work, by
    their folders' names, and the game had no page anywhere). The agent here is a stand-in that plays its part by a
    script: the tools it calls and what it answers are what the test says; the tools are the deck's own."""

    def setUp(self):
        self.dir = os.path.realpath(tempfile.mkdtemp(prefix='sturnus-bot-'))
        self.addCleanup(shutil.rmtree, self.dir, True)
        self.game, self.bench = f'{self.dir}/touhu', f'{self.dir}/game-workbench'
        for repo, readme in ((self.game, '# 一壶千年（工作标题）\n\n![shot](a.png)\n\n投壶：把箭投进壶里。HTML + Three.js 的网页游戏。\n\n## 怎么玩\n'),
                             (self.bench, '# Game workbench\n\nA place to try games and publish them. Runs at http://localhost:5180 when started.\n')):
            os.makedirs(f'{repo}/dist')
            with open(f'{repo}/README.md', 'w') as f:
                f.write(readme)
            with open(f'{repo}/package.json', 'w') as f:
                f.write('{"name": "x"}')
        with open(f'{self.game}/dist/index.html', 'w') as f:
            f.write('<!doctype html><title>一壶千年</title><canvas></canvas>')
        with open(f'{self.dir}/secret.txt', 'w') as f:
            f.write('not to be served')
        os.symlink(f'{self.dir}/secret.txt', f'{self.game}/dist/leak.txt')
        self.book = S.K.Book(f'{self.dir}/sessions.db')
        self.M = S.MT.Matters(self.book, roots=S.MT.Roots(self.dir))
        self.gid, self.bid = self.M.mid('repo', self.game), self.M.mid('repo', self.bench)
        with self.book.tx() as c:
            for mid, repo, pos in ((self.gid, self.game, 1), (self.bid, self.bench, 2)):
                c.execute("INSERT INTO matters (id, kind, key, title, made, pos) VALUES (?, 'repo', ?, ?, ?, ?)", (mid, repo, os.path.basename(repo), time.time() - 86400, pos))
        self.notes, self.script, self.asked = [], None, []
        d = self.d = types.SimpleNamespace(matters=self.M, cfg={'models': {'bot': {'source': 'scripted'}, 'summary': {'source': 'claude'}, 'assist': {'source': 'pi'}}}, kept={}, book=self.book,
                                           matters_live=lambda: {}, matters_tasks=lambda: [], state={'sessions': [], 'spaces': []}, agent_runs=S.AG.Runs(),
                                           shelf=S.Shelf(self.book), remembered=S.MT.Remembered(claude=f'{self.dir}/none', codex=f'{self.dir}/none'))
        d.note = lambda text, ok=True: self.notes.append((text, ok))
        self.addCleanup(d.shelf.stop)
        for name in ('secretary_tell', 'secretary_team', 'secretary_answer', 'secretary_work', 'card_called', 'matter_act', 'reads', 'shown', 'matter_session', 'tools', 'run_job',
                     'look_matters', 'look_matter', 'look_pages', 'look_sessions', 'look_search', 'look_remembered', 'bot_read', 'steps_said', 'product_found', 'found_pages', 'is_deck'):
            setattr(d, name, types.MethodType(getattr(S.Deck, name), d))
        d.is_deck = lambda url: False

        class Scripted(S.AG.Runner):  # (an agent that does what the test says, with the deck's tools as functions)
            id, name, via = 'scripted', 'scripted', 'functions'

            def run(me, job, call):
                return self.script(job, call)
        S.AG.RUNNERS['scripted'] = Scripted()
        self.addCleanup(S.AG.RUNNERS.pop, 'scripted', None)
        self.was, S.ask_model = S.ask_model, lambda prompt, cfg, role='summary', **kw: (self.asked.append(role), '{"kind": "idea"}')[1]
        self.addCleanup(setattr, S, 'ask_model', self.was)

    def test_the_game_is_found_by_its_working_title_and_its_built_page_opens_in_a_card(self):
        seen = {}

        def script(job, call):
            seen['tools'] = [t.name for t in job.tools]
            seen['matters'] = call('matters', {})
            seen['pages'] = call('pages', {'id': self.gid})
            return 'Looked.\n' + json.dumps({'kind': 'show', 'card': 'product', 'matter': self.gid, 'url': 'file:dist/index.html', 'why': '一壶千年就是 touhu',
                                             'note': 'touhu 打包好的页面，在桌面的卡片里打开了'})
        self.script = script
        ok, r = self.d.matter_act({'do': 'tell', 'text': '在控制台打开新做的一壶千年的游戏'})
        self.assertTrue(ok)
        self.assertEqual(seen['tools'], ['matters', 'matter', 'pages', 'sessions', 'search', 'remembered'])
        line = next(l for l in seen['matters'].splitlines() if l.startswith(self.gid))
        self.assertIn('一壶千年（工作标题）: 投壶：把箭投进壶里。', line)  # (what it is, from its README: the name the person used)
        self.assertIn('quiet', line)  # (a matter not at work is there too)
        self.assertIn('- file:dist/index.html', seen['pages'])
        self.assertEqual((r['kind'], r['card'], r['matter'], r['note']), ('show', 'product', self.gid, 'touhu 打包好的页面，在桌面的卡片里打开了'))
        page = next(p for p in self.M.product(self.gid)['pages'] if p['name'] == r['page'])
        self.assertEqual(page['by'], 'bot')
        self.assertRegex(page['url'], r'^http://127\.0\.0\.1:\d+/index\.html$')
        port = urllib.parse.urlsplit(page['url']).port
        with urllib.request.urlopen(page['url'], timeout=5) as res:
            self.assertIn('一壶千年', res.read().decode())
        # (what it looked at, kept with the words it read)
        a = self.M.asks(0, 'show')[0]
        self.assertEqual(a['looked'], {'steps': [{'tool': 'matters', 'arg': ''}, {'tool': 'pages', 'arg': 'touhu'}], 'note': 'touhu 打包好的页面，在桌面的卡片里打开了'})
        self.assertEqual(self.asked, [])  # (no judging once: the bot read it)
        # (the page served: by this machine's own name for it, nothing out of its folder, no list of its files)
        def get(path, host=None):
            req = urllib.request.Request(f'http://127.0.0.1:{port}{path}', headers={'Host': host} if host else {})
            try:
                with urllib.request.urlopen(req, timeout=5) as res:
                    return res.status
            except urllib.error.HTTPError as e:
                return e.code
        self.assertEqual(get('/index.html'), 200)
        self.assertEqual(get('/index.html', 'rebound.example:80'), 403)
        self.assertEqual(get('/leak.txt'), 404)
        self.assertEqual(get('/../secret.txt'), 404)
        self.assertEqual(get('/%2e%2e/secret.txt'), 404)
        os.makedirs(f'{self.game}/dist/assets')
        self.assertEqual(get('/assets/'), 404)
        # (served on the same port again after a restart)
        self.d.shelf.stop()
        again = S.Shelf(self.book)
        self.addCleanup(again.stop)
        again.restore()
        self.assertEqual(again.on[os.path.realpath(f'{self.game}/dist')][0], port)

    def test_an_address_it_was_not_given_is_not_taken(self):
        for url in ('http://evil.example/', 'file:../secret.txt', 'file:dist/leak.txt'):
            self.script = lambda job, call, url=url: (call('pages', {'id': self.gid}), json.dumps({'kind': 'show', 'card': 'product', 'matter': self.gid, 'url': url}))[1]
            ok, r = self.d.matter_act({'do': 'tell', 'text': '打开一壶千年'})
            self.assertTrue(ok)
            self.assertEqual((r['card'], r['matter'], r['page']), ('product', self.gid, ''), url)
            self.assertEqual(self.M.product(self.gid)['pages'], [], url)

    def test_when_the_agent_fails_it_is_judged_once_as_before(self):
        def script(job, call):
            raise RuntimeError('Not logged in')
        self.script = script
        ok, r = self.d.matter_act({'do': 'tell', 'text': 'maybe a dark mode'})
        self.assertTrue(ok)
        self.assertEqual(self.asked, ['summary'])
        self.assertIn('Not logged in', self.notes[0][0])
        self.assertFalse(self.notes[0][1])

    def test_where_a_product_can_be_seen_is_found_with_no_model(self):
        listening = [(5180, 4242), (5999, 4343)]
        cwd = {4242: self.bench, 4343: self.dir}
        probe = {'http://127.0.0.1:5180/': {'ok': False, 'why': 'framing', 'status': 200}}
        with unittest.mock.patch.object(S, 'listening', lambda: listening), unittest.mock.patch.object(S.T, 'cwd_of', lambda pid: cwd.get(pid)), \
                unittest.mock.patch.object(S.A, 'proc_args', lambda pid: ['node', 'server/index.ts']), \
                unittest.mock.patch.object(S, 'web_probe', lambda url, *a, **k: probe.get(url, {'ok': True, 'why': '', 'status': 200})):
            # (a server of the folder that will not be shown inside a card is said to be so; one with nothing at its top, or down, is not listed)
            self.assertEqual(self.d.found_pages(self.bid), [{'url': 'http://127.0.0.1:5180/', 'what': 'node server/index.ts', 'kind': 'running', 'bar': 'framing'}])
            probe['http://127.0.0.1:5180/'] = {'ok': True, 'why': '', 'status': 404}
            self.assertEqual(self.d.found_pages(self.bid), [])
            probe['http://127.0.0.1:5180/'] = {'ok': False, 'why': 'down'}
            self.assertEqual(self.d.found_pages(self.bid), [])
            probe.clear()
            self.assertEqual(self.d.found_pages(self.gid), [{'url': 'file:dist/index.html', 'what': '1 KB', 'kind': 'built'}])
            # (a game built into one file named after itself, with no index beside it: that page)
            os.rename(f'{self.game}/dist/index.html', f'{self.game}/dist/一壶千年.html')
            os.remove(f'{self.game}/dist/leak.txt')
            self.assertEqual(self.d.found_pages(self.gid), [{'url': 'file:dist/一壶千年.html', 'what': '1 KB', 'kind': 'built'}])
            ok, r = self.d.matter_act({'do': 'product_take', 'id': self.gid, 'url': 'file:dist/一壶千年.html'})
            self.assertTrue(ok, r)
            named = self.M.product(self.gid)['pages'][0]
            with urllib.request.urlopen(named['url'], timeout=5) as res:
                self.assertIn('一壶千年', res.read().decode())
            self.assertTrue(self.M.product_set(self.gid, '', named['name']))  # (taken away again: the rest of the test starts with none)
            os.rename(f'{self.game}/dist/一壶千年.html', f'{self.game}/dist/index.html')
            ok, r = self.d.matter_act({'do': 'product_take', 'id': self.gid, 'url': 'file:dist/leak.txt'})
            self.assertFalse(ok)
            ok, r = self.d.matter_act({'do': 'product_take', 'id': self.gid, 'url': 'file:dist/index.html'})
            self.assertTrue(ok, r)
            self.assertEqual([p['by'] for p in self.M.product(self.gid)['pages']], ['bot'])
            text = self.d.look_pages({'id': self.bid})
            self.assertIn('- http://127.0.0.1:5180/ · node server/index.ts · answers', text)
            self.assertIn('- http://localhost:5180 · in README.md · something listens there now', text)

    def test_a_reading_names_a_matter_only_by_its_id_and_keeps_a_note(self):
        j = self.M.judge_read('{"kind": "show", "card": "product", "matter": "m-none", "url": "http://127.0.0.1:1/"}', {self.gid}, {}, offered='http://127.0.0.1:1/')
        self.assertEqual((j['kind'], j['matter']), ('ask', ''))  # (a card that needs a matter, with none: answered instead)
        j = self.M.judge_read('{"kind": "say", "matter": "%s", "note": "给 touhu 的"}' % self.gid, {self.gid}, {}, offered='')
        self.assertEqual((j['kind'], j['matter'], j['note']), ('say', self.gid, '给 touhu 的'))
        self.assertNotIn('note', self.M.judge_read('{"kind": "idea", "note": "x"}', set(), {}))  # (a judging once has nothing to say to the person)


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


class OverHttp(unittest.TestCase):
    """The real deck's gate: a paired phone's key reaches the app's calls, not the browsers' settings."""

    @classmethod
    def setUpClass(cls):
        cls.dir = tempfile.mkdtemp(prefix='sturnus-app-http-')
        for d in ('conf', 'cache', 'mail', 'none', 'home'):
            os.makedirs(f'{cls.dir}/{d}')
        cls.port = free_port()
        with open(f'{cls.dir}/conf/config.json', 'w') as f:
            json.dump({'port': cls.port, 'host': '127.0.0.1', 'tailnet': False, 'pane_titles': False,
                       'models': {**{r: {'source': 'api', 'url': 'http://127.0.0.1:9/v1', 'model': 'none'} for r in ('summary', 'assist', 'report')}, 'bot': {'source': 'claude', 'model': 'haiku'}},
                       'review': {'on': False}}, f)
        # (the bot's agent: a stand-in named `claude`, first on this deck's PATH, that speaks MCP as Claude Code does. It
        # starts the server it is given, lists the tools, calls `matters`, and answers with what it saw: no model is asked)
        os.makedirs(f'{cls.dir}/bin')
        with open(f'{cls.dir}/bin/claude', 'w') as f:
            f.write('#!' + sys.executable + BOT_STANDIN)
        os.chmod(f'{cls.dir}/bin/claude', 0o755)
        cls.env = {**os.environ, 'STURNUS_CONF': f'{cls.dir}/conf/config.json', 'STURNUS_CACHE': f'{cls.dir}/cache',
                   'AMAIL_HOME': f'{cls.dir}/mail', 'STURNUS_TASKS': f'{cls.dir}/tasks.db', 'AMAIL_CLAUDE_SESSIONS': f'{cls.dir}/none',
                   'STURNUS_DRY': '1', 'PATH': f'{cls.dir}/bin' + os.pathsep + os.environ['PATH'],
                   # (a home of its own: the deck reads the agents' records under ~ (.claude, .codex), and with the person's it
                   # learnt his sessions and walked their folders: ones the system guards, ~/Documents, made a request wait
                   # for his leave, and put the question on his screen)
                   'HOME': f'{cls.dir}/home'}
        # (a session in the record before the deck starts, with a picture a step showed its agent)
        cls.shot = png(320, 200)
        with open(f'{cls.dir}/pic.jsonl', 'w') as f:
            f.write(json.dumps({'type': 'user', 'timestamp': '2026-11-19T10:00:00.000Z', 'message': {'role': 'user', 'content': [{'type': 'tool_result', 'content': [CC_PIC(cls.shot)]}]}}) + '\n')
        book = S.K.Book(f'{cls.dir}/sessions.db')
        book.learn([{'kind': 'claude', 'conv': 'pic-1', 'path': f'{cls.dir}/pic.jsonl', 'folder': cls.dir, 'began': 1_700_000_000, 'at': 1_700_000_400, 'title': 'pic'}])
        cls.kid = book.all()[0]['id']
        with open(f'{cls.dir}/pic.jsonl', 'rb') as f:
            data = f.read()
        book.say(cls.kid, 1, f'{cls.dir}/pic.jsonl', len(data), S.said_of(data[:-1], f'{cls.dir}/pic.jsonl'))
        cls.log = open(f'{cls.dir}/deck.log', 'w')
        cls.deck = subprocess.Popen([sys.executable, os.path.join(HERE, 'sturnus'), 'serve'], env=cls.env, stdout=cls.log, stderr=cls.log)
        for _ in range(120):
            try:
                urllib.request.urlopen(f'http://127.0.0.1:{cls.port}/login.html', timeout=1)
                break
            except OSError:
                time.sleep(.25)
        else:
            cls.tearDownClass()
            raise RuntimeError('the trial deck did not come up: ' + open(f'{cls.dir}/deck.log').read()[-2000:])

    @classmethod
    def tearDownClass(cls):
        cls.deck.terminate()  # (by its PID)
        try:
            cls.deck.wait(10)
        except subprocess.TimeoutExpired:
            cls.deck.kill()
        cls.log.close()

    def call(self, path, body=None, key=None, deck_header=True, site=None):
        h = {'Content-Type': 'application/json', **({'X-Deck': '1'} if deck_header else {}), **({'Authorization': f'Bearer {key}'} if key else {}), **({'Sec-Fetch-Site': site} if site else {})}
        req = urllib.request.Request(f'http://127.0.0.1:{self.port}{path}', json.dumps(body).encode() if body is not None else None, h)
        try:
            with urllib.request.urlopen(req, timeout=40) as r:
                return r.status, json.load(r)
        except urllib.error.HTTPError as e:
            return e.code, json.load(e)

    def code(self):
        out = subprocess.run([sys.executable, os.path.join(HERE, 'sturnus'), 'pair'], env=self.env, capture_output=True, text=True).stdout
        return next(l.split()[1] for l in out.splitlines() if l.startswith('code:'))

    def test_an_agents_calls_need_a_job_of_the_decks(self):
        """The tools an agent at a job of the deck's may ask for are let in by that job's token alone: none, or one that is
        no job's, is refused, whatever else the request carries (a paired phone's key included)."""
        for tok in (None, 'not-a-job', ''):
            for path in ('/api/agent/tools', '/api/agent/call'):
                h = {'Content-Type': 'application/json', 'X-Deck': '1', **({'X-Sturnus-Agent': tok} if tok is not None else {})}
                req = urllib.request.Request(f'http://127.0.0.1:{self.port}{path}', json.dumps({'name': 'matters', 'args': {}}).encode(), h)
                with self.assertRaises(urllib.error.HTTPError) as e:
                    urllib.request.urlopen(req, timeout=20)
                self.assertEqual(e.exception.code, 403, (path, tok))

    def test_the_bot_s_agent_is_given_the_deck_s_tools_through_the_deck_s_own_gate(self):
        """The whole way, in the real deck: words at the line, the agent started with the MCP server of this job, that
        server let in by the job's token from this machine, the tools answered, the judging acted on, what it looked at kept."""
        me = f'http://127.0.0.1:{self.port}'
        with open(f'{self.dir}/conf/access.json') as f:
            token = json.load(f)['token']  # (this test deck's own)
        with urllib.request.urlopen(urllib.request.Request(f'{me}/api/login', json.dumps({'token': token}).encode(), {'Content-Type': 'application/json', 'X-Deck': '1'}), timeout=10) as r:
            sid = re.search(r'deck=([^;]+)', r.headers.get('Set-Cookie')).group(1)
        req = urllib.request.Request(f'{me}/api/matter', json.dumps({'do': 'tell', 'text': 'what did I say this week'}).encode(), {'Content-Type': 'application/json', 'X-Deck': '1', 'Cookie': f'deck={sid}'})
        with urllib.request.urlopen(req, timeout=60) as r:
            j = json.load(r)
        self.assertTrue(j['ok'], j)
        self.assertEqual((j['kind'], j['card']), ('show', 'said'))
        self.assertEqual(j['note'], 'tools: matters,matter,pages,sessions,search,remembered | id | name | folder | how it stands | las | err: False')
        with urllib.request.urlopen(urllib.request.Request(f'{me}/api/desk', headers={'Cookie': f'deck={sid}'}), timeout=20) as r:
            today = json.load(r)['today']
        shown = next(w for w in today if w.get('show'))
        self.assertEqual(shown['looked']['steps'], [{'tool': 'matters', 'arg': ''}])

    def test_a_connection_that_has_not_said_its_request_yet_is_kept(self):
        c = socket.create_connection(('127.0.0.1', self.port), timeout=10)
        self.addCleanup(c.close)
        self.assertEqual(select.select([c], [], [], 1.2)[0], [])                  # (still open, and nothing said to it)
        c.sendall(b'GET /login.html HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n')
        self.assertEqual(c.recv(200).split(b'\r\n')[0].split(b' ')[1], b'200')

    def test_pair_then_read_and_answer_with_the_key(self):
        st, j = self.call('/api/app/pair', {'code': self.code(), 'device': 'Test iPhone'})
        self.assertEqual(st, 200, j)
        key = j['key']
        self.assertTrue(j['machine']['version'])
        st, v = self.call('/api/app/state', key=key)
        self.assertEqual(st, 200)
        self.assertEqual(set(v), {'machine', 'sessions', 'inbox', 'rev', 'groups', 'dirs', 'workspaces', 'tasks', 'boards', 'mail', 'locks', 'accounts',
                                  'kept', 'spaces', 'plans', 'recover', 'kinds', 'terminal'})
        st, j = self.call('/api/app/session?id=claude:none', key=key)  # (a session's page: none by that id)
        self.assertEqual((st, j['ok']), (404, False))
        st, j = self.call('/api/app/session?kept=k-none', key=key)  # (nor a session that lasts by that id)
        self.assertEqual((st, j['ok']), (404, False))
        st, _ = self.call('/api/app/session?id=claude:none')  # (and nothing without a key)
        self.assertEqual(st, 401)
        t = time.time()
        st, w = self.call(f'/api/app/state?after={v["rev"]}&wait=2', key=key)
        self.assertEqual((st, w['rev']), (200, v['rev']))
        self.assertGreaterEqual(time.time() - t, 1.5)
        st, j = self.call('/api/say', {'id': 'claude:none', 'text': 'hi'}, key=key)  # (an action goes through, and finds no session)
        self.assertEqual(st, 200)
        self.assertFalse(j['ok'])
        st, _ = self.call('/api/access', {}, key=key)  # (a phone manages no access)
        self.assertEqual(st, 403)

    def test_a_picture_of_a_conversation_comes_as_it_is_and_only_to_one_signed_in(self):
        st, j = self.call('/api/app/pair', {'code': self.code(), 'device': 'x'})
        key = j['key']
        st, t = self.call(f'/api/transcript?kept={self.kid}', key=key)
        it = t['items'][0]
        self.assertEqual((st, it['who'], it['text'], it['n'], [(p['t'], p['w'], p['ht']) for p in it['pics']]), (200, 'tool', '', 1, [('png', 320, 200)]))
        url = f'/api/pic?kept={self.kid}&seg={it["seg"]}&n={it["n"]}&i=0&h={it["pics"][0]["h"]}'
        with urllib.request.urlopen(urllib.request.Request(f'http://127.0.0.1:{self.port}{url}', headers={'Authorization': f'Bearer {key}'}), timeout=20) as r:
            self.assertEqual((r.status, r.headers['Content-Type'], r.headers['X-Content-Type-Options'], 'immutable' in r.headers['Cache-Control'], r.read()), (200, 'image/png', 'nosniff', True, self.shot))
        self.assertEqual([self.call(u, key=k)[0] for u, k in ((url, None), (url[:-4] + 'beef', key), (url.replace('&i=0', '&i=1'), key), ('/api/pic?kept=' + self.kid, key), ('/api/pic?kept=s-none&seg=1&n=1', key))],
                         [401, 404, 404, 404, 404])

    def test_a_report_of_a_span_is_read_by_its_address_and_how_they_are_made_is_kept(self):
        key = self.call('/api/app/pair', {'code': self.code(), 'device': 'x'})[1]['key']
        st, v = self.call('/api/review?span=day&key=2026-11-18', key=key)
        self.assertEqual((st, v['span'], v['key'], v['has'], v['body'], v['asked']), (200, 'day', '2026-11-18', False, None, False))
        st, v = self.call('/api/review?span=week&key=nonsense', key=key)  # (a key that names no week: the one that runs now)
        self.assertEqual((st, v['running'], v['can_look']), (200, True, False))
        self.assertEqual(self.call('/api/review?span=hour', key=key)[0], 400)
        self.assertEqual(self.call('/api/review?span=day&key=2026-11-18')[0], 401)
        self.assertEqual(self.call('/api/review', {'span': 'day', 'key': '2026-11-18'}, key=key)[1]['ok'], False)  # (nothing was said that day)
        self.assertEqual(self.call('/api/review', {'span': 'day', 'key': '2999-01-01'}, key=key)[1]['ok'], False)
        self.assertEqual(self.call('/api/review', {'span': 'week', 'key': '2026-W47', 'how': 'look'}, key=key)[1]['ok'], False)  # (this deck's model cannot search)
        st, j = self.call('/api/review', {'set': {'look': False, 'flows': [{'name': 'n', 'ask': 'what to find', 'on': False}, {'name': 'no ask'}, 7]}}, key=key)
        self.assertEqual((st, j['ok']), (200, True))
        with open(f'{self.dir}/conf/config.json') as f:
            r = json.load(f)['review']
        self.assertEqual((r['on'], r['look'], [(x['name'], x['ask'], x['on']) for x in r['flows']]), (False, False, [('n', 'what to find', False)]))
        self.assertEqual(self.call('/api/review', {'set': {'flows': None}}, key=key)[1]['ok'], True)
        with open(f'{self.dir}/conf/config.json') as f:
            self.assertNotIn('flows', json.load(f)['review'])

    def test_the_matters_are_read_by_their_addresses_and_only_by_one_signed_in(self):
        key = self.call('/api/app/pair', {'code': self.code(), 'device': 'x'})[1]['key']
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
        st, v = self.call(f'/api/matter?id={m["matter"]}', key=key)
        self.assertEqual((st, v['title'], v['kind'], v['parts'], v['sessions']), (200, 'Moving house', 'hand', [], []))
        self.assertTrue(self.call('/api/matter', {'do': 'idea_set', 'idea': j['idea'], 'matter': m['matter']}, key=key)[1]['ok'])
        self.assertEqual([i['id'] for i in self.call(f'/api/matter?id={m["matter"]}', key=key)[1]['ideas']], [j['idea']])
        st, w = self.call('/api/words?since=0', key=key)
        self.assertEqual((st, set(w), [x['title'] for x in w['matters']]), (200, {'words', 'ideas', 'asks', 'work', 'unsaid', 'shown', 'matters'}, ['Moving house']))
        st, j = self.call('/api/matter', {'do': 'say', 'id': m['matter'], 'text': 'pack the books'}, key=key)  # (no session works on it and it has no folder: nothing to send to)
        self.assertEqual((st, j['ok']), (200, False))
        st, j = self.call('/api/matter', {'do': 'tell', 'text': 'said with no model to read it'}, key=key)  # (this deck's model cannot be reached: kept, and said so)
        self.assertEqual((j['ok'], j['kind'], '先收着' in j['msg'] or 'kept' in j['msg']), (True, 'idea', True))
        st, j = self.call('/api/matter', {'do': 'ask', 'text': 'what happened'}, key=key)
        self.assertEqual((self.call(f'/api/ask?id={j["ask"]}', key=key)[0], self.call(f'/api/ask?id={j["ask"]}')[0], self.call('/api/ask?id=a-none', key=key)[0]), (200, 401, 404))
        st, sy = self.call(f'/api/sync?id={m["matter"]}', key=key)  # (a sync on it: nothing happened, nothing to check)
        self.assertEqual((st, sy['title'], sy['said_n'], sy['checks'], self.call(f'/api/sync?id={m["matter"]}')[0], self.call('/api/sync?id=m-none', key=key)[0]), (200, 'Moving house', 0, [], 401, 404))
        self.assertEqual((sy['check'], sy['result'], sy['tags_n'], sy['commits_n']), ('', None, 0, 0))
        with urllib.request.urlopen(f'http://127.0.0.1:{self.port}/login.html', timeout=20) as r:  # (the deck is never shown inside a frame, its own included)
            self.assertEqual((r.headers['X-Frame-Options'], r.headers['Content-Security-Policy']), ('DENY', "frame-ancestors 'none'"))
        self.assertEqual((self.call('/api/web?url=javascript:alert(1)', key=key), self.call('/api/web?url=http://127.0.0.1:1/')[0]), ((200, {'ok': False, 'why': 'address'}), 401))  # (whether an address can be shown inside: asked only by one signed in)
        # (a page of this machine, for a browser that cannot reach it by its own address: asked for by an address the deck does not listen under, nothing is begun)
        down = self.call('/api/web?url=http://127.0.0.1:1/', key=key)[1]
        self.assertEqual(((down['ok'], down['why'], down['relay']), [self.call('/api/matter', {'do': 'relay', **b}, key=key)[1]['ok'] for b in ({'url': 'http://127.0.0.1:1/'}, {'url': 'http://127.0.0.1:1/', 'from': 'https://elsewhere.example'}, {'url': 7}, {})]),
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
        local, me = f'http://127.0.0.1:{page.server_address[1]}/app?x=1', f'http://127.0.0.1:{self.port}'
        with open(f'{self.dir}/conf/access.json') as f:
            token = json.load(f)['token']  # (this test deck's own)
        req = urllib.request.Request(f'{me}/api/login', json.dumps({'token': token}).encode(), {'Content-Type': 'application/json', 'X-Deck': '1'})
        with urllib.request.urlopen(req, timeout=10) as r:
            sid = re.search(r'deck=([^;]+)', r.headers.get('Set-Cookie')).group(1)
        # (the deck's own API and its terminal are asked from the deck's own page and no other: a browser sends the sign-in with what any page of this machine's name asks, by whatever port that page is, and says where the asking comes from)
        def api(path, headers, body=None):
            req = urllib.request.Request(f'{me}{path}', json.dumps(body).encode() if body is not None else None, {'Content-Type': 'application/json', **headers})
            try:
                with urllib.request.urlopen(req, timeout=10) as r:
                    return r.status
            except urllib.error.HTTPError as e:
                return e.code
        mine, elsewhere = {'Cookie': f'deck={sid}'}, f'http://127.0.0.1:{page.server_address[1]}'
        self.assertEqual([api('/api/desk', {**mine, **h}) for h in ({}, {'Origin': me}, {'Origin': f'HTTP://127.0.0.1:{self.port}'}, {'Origin': elsewhere}, {'Origin': f'http://localhost:{self.port}'}, {'Origin': 'null'}, {'Origin': 'https://evil.example'}, {'Origin': ''},
                                                                 {'Origin': 'http://[::1'})], [200, 200, 200] + [403] * 6)
        self.assertEqual([api('/api/matter', {**mine, 'X-Deck': '1', **h}, {'do': 'idea', 'text': ''}) for h in ({'Origin': me}, {'Origin': elsewhere})], [200, 403])
        # (a sign-in that does not hold, put before the one that does by another page of this name: passed over, not taken for "not signed in")
        self.assertEqual([api('/api/desk', {'Cookie': c}) for c in (f'deck=bogus; deck={sid}', f'deck=a; deck=b; deck={sid}; x=1', 'deck=bogus', f'notdeck={sid}', '; '.join(['deck=x'] * 9 + [f'deck={sid}']))], [200, 200, 401, 401, 401])
        def term(origin):
            c = socket.create_connection(('127.0.0.1', self.port), timeout=10)
            c.sendall((f'GET /api/term?group=0 HTTP/1.1\r\nHost: 127.0.0.1:{self.port}\r\nCookie: deck={sid}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n'
                       + (f'Origin: {origin}\r\n' if origin is not None else '') + '\r\n').encode())
            head = c.recv(4096).split(b'\r\n')[0]
            c.close()
            return int(head.split(b' ')[1])
        self.assertEqual([term(o) for o in (me, elsewhere, f'http://127.0.0.1:{self.port + 1}', 'null', None)], [404, 403, 403, 403, 403])  # (its own page: let in, to find no such terminal here; any other, or one that does not say: not let in)
        self.assertEqual(self.call(f'/api/web?url={urllib.parse.quote(local, safe="")}&from={urllib.parse.quote(me, safe="")}', key=key)[1], {'ok': True, 'why': '', 'status': 200, 'relay': 'can'})
        st, j = self.call('/api/matter', {'do': 'relay', 'url': local, 'from': me}, key=key)
        through = j.get('through') or ''
        self.assertEqual((j['ok'], j['mine'], bool(re.fullmatch(r'http://127\.0\.0\.1:\d{5}/app\?x=1', through)), self.call(f'/api/web?url={urllib.parse.quote(local, safe="")}&from={urllib.parse.quote(me, safe="")}', key=key)[1].get('through')), (True, True, True, through))
        def get(cookie):
            try:
                with urllib.request.urlopen(urllib.request.Request(through, headers={'Cookie': cookie} if cookie else {}), timeout=10) as r:
                    return r.status, json.loads(r.read())
            except urllib.error.HTTPError as e:
                return e.code, None
            except OSError:
                return 0, None
        self.assertEqual((get(f'deck={sid}; app=1'), get(f'deck=shadow; deck={sid}; app=1'), get('')[0], get('deck=nobody')[0], get(f'deck={key}')[0]),
                         ((200, {'path': '/app?x=1', 'cookie': 'app=1', 'host': f'127.0.0.1:{page.server_address[1]}'}), (200, {'path': '/app?x=1', 'cookie': 'app=1', 'host': f'127.0.0.1:{page.server_address[1]}'}), 401, 401, 401))
        self.assertEqual(self.call('/api/matter', {'do': 'relay', 'url': local, 'on': False, 'from': me}, key=key)[1]['ok'], True)
        for _ in range(40):
            if get(f'deck={sid}')[0] == 0:
                break
            time.sleep(.1)
        self.assertEqual((get(f'deck={sid}')[0], self.call(f'/api/web?url={urllib.parse.quote(local, safe="")}&from={urllib.parse.quote(me, safe="")}', key=key)[1].get('relay')), (0, 'can'))
        # (a request another page made, of this site (another port of this machine, as a page shown in a card is) or of another: not the deck's own page asking, whatever sign-in the browser sends with it)
        self.assertEqual([self.call('/api/desk', key=key, site=x)[0] for x in ('same-origin', 'none', 'same-site', 'cross-site')] + [self.call('/api/matter', {'do': 'ask', 'text': 'x'}, key=key, site='same-site')[0], self.call('/api/web?url=http://127.0.0.1:1/', key=key, site='same-site')[0]],
                         [200, 200, 403, 403, 403, 403])
        st, pr = self.call(f'/api/product?id={m["matter"]}', key=key)  # (a matter's product and what was remarked on it)
        self.assertEqual((st, pr['url'], pr['notes'], pr['repo'], self.call(f'/api/product?id={m["matter"]}')[0], self.call('/api/product?id=m-none', key=key)[0]), (200, '', [], False, 401, 404))
        # (its pages, each by a name; what a session shows is taken up at the deck's next look and told to the desk)
        self.assertEqual([self.call('/api/matter', {'do': 'product', 'id': m['matter'], 'url': u, 'name': n}, key=key)[1]['ok'] for u, n in (('http://127.0.0.1:3000/', 'app'), ('http://127.0.0.1:3001/', 'admin'), (f'http://127.0.0.1:{self.port}/', 'deck'))], [True, True, False])
        pr = self.call(f'/api/product?id={m["matter"]}', key=key)[1]
        self.assertEqual(([(p['name'], p['url']) for p in pr['pages']], pr['page'], pr['url']), ([('app', 'http://127.0.0.1:3000/'), ('admin', 'http://127.0.0.1:3001/')], 'admin', 'http://127.0.0.1:3001/'))
        os.makedirs(f'{self.dir}/mail/shows', exist_ok=True)  # (as `amail show` leaves it)
        with open(f'{self.dir}/mail/shows/1.json.tmp', 'w') as f:
            json.dump({'from': 'agent-x', 'url': 'http://127.0.0.1:3000/', 'name': '', 'for': '', 'cwd': '/nowhere', 'at': time.time()}, f)
        os.replace(f'{self.dir}/mail/shows/1.json.tmp', f'{self.dir}/mail/shows/1.json')
        shows = []
        for _ in range(60):
            shows = self.call('/api/desk', key=key)[1]['shows']
            if shows:
                break
            time.sleep(.25)
        self.assertEqual(([(e['matter'], e['name'], e['url'], e['near'], e['from']) for e in shows], self.call(f'/api/product?id={m["matter"]}', key=key)[1]['page'], os.listdir(f'{self.dir}/mail/shows')),
                         ([(m['matter'], 'app', 'http://127.0.0.1:3000/', True, 'agent-x')], 'app', []))
        self.assertEqual([self.call('/api/matter', {'do': 'product', 'id': m['matter'], 'url': '', 'name': n, 'was': n}, key=key)[1]['ok'] for n in ('app', 'admin', 'admin')], [True, True, False])
        self.assertEqual(self.call(f'/api/product?id={m["matter"]}', key=key)[1]['pages'], [])
        st, tm = self.call(f'/api/team?matter={m["matter"]}', key=key)  # (the teams of a matter, and what a team can be made by)
        self.assertEqual((st, tm['teams'], sorted(tm['workflows']), self.call(f'/api/team?matter={m["matter"]}')[0], self.call('/api/team?id=t-none', key=key)[0], self.call('/api/team?matter=m-none', key=key)[0]), (200, [], ['build'], 401, 404, 404))
        self.assertEqual(self.call('/api/matter', {'do': 'team', 'id': m['matter'], 'goal': 'g', 'n': 2, 'check': 'true'}, key=key)[1]['ok'], False)  # (a matter with no repository)
        self.assertEqual([self.call('/api/matter', b, key=key)[1]['ok'] for b in ({'do': 'check', 'id': m['matter'], 'check': 'abcdefabcdef', 'answers': {'q0': 'no'}}, {'do': 'check', 'id': m['matter']}, {'do': 'synced', 'id': m['matter'], 'at': sy['now']},
                                                                                   {'do': 'synced', 'id': m['matter'], 'at': 'x'}, {'do': 'check', 'id': 'm-none', 'answers': {}}, {'do': 'synced', 'id': 'm-none'})],
                         [False, False, True, True, False, False])  # (no such check; the time a page was read, or none; no such matter)
        last = self.call(f'/api/sync?id={m["matter"]}&check=..%2Fx', key=key)[1]['last']
        self.assertTrue(sy['now'] <= last <= sy['now'] + 30, (sy['now'], last))  # (gone through: at the page's reading, then at the click that named no time)
        st, mem = self.call('/api/mem', key=key)
        self.assertEqual((st, set(mem), self.call('/api/mem')[0]), (200, {'rules', 'decided', 'decided_n', 'decided_you', 'learned', 'skills', 'tools'}, 401))
        self.assertEqual([self.call('/api/matter', b, key=key)[1]['ok'] for b in ({'do': 'rule', 'rule': 'f:../x/y.md', 'on': False}, {'do': 'rule', 'rule': 'f:x/y.md'}, {'do': 'forget', 'judged': 'a-none'})], [False, False, False])
        st, j = self.call('/api/matter', {'do': 'idea', 'text': 'x' * 20001}, key=key)  # (too long to keep whole: refused, with why)
        self.assertEqual((j['ok'], '20,000' in j['msg']), (False, True))
        self.assertEqual([self.call('/api/matter', b, key=key)[1]['ok'] for b in ({'do': 'say', 'id': 'm-none', 'text': 'x'}, {'do': 'say', 'id': m['matter'], 'text': ' '}, {'do': 'idea', 'text': ''},
                                                                              {'do': 'move', 'kept': 'x', 'seg': 'a', 'n': 1, 'to': ''}, {'do': 'set', 'id': 'm-none', 'title': 'x'}, {'do': 'nonsense'})], [False] * 6)
        self.assertTrue(self.call('/api/matter', {'do': 'set', 'id': m['matter'], 'hidden': True}, key=key)[1]['ok'])
        self.assertEqual([c['title'] for c in self.call('/api/desk', key=key)[1]['cards']], [])

    def test_answers_go_packed_and_what_the_browser_has_is_not_sent_again(self):
        """The page's files were sent whole and unpacked at every loading (no mark for the browser to ask by), and the
        deck's state, a third of a megabyte, every two seconds, changed or not."""
        import gzip, io
        def get(path, **headers):
            try:
                with urllib.request.urlopen(urllib.request.Request(f'http://127.0.0.1:{self.port}{path}', headers=headers), timeout=20) as r:
                    return r.status, dict(r.headers), r.read()
            except urllib.error.HTTPError as e:
                return e.code, dict(e.headers), e.read()
        with open(os.path.join(HERE, 'web', 'login.html'), 'rb') as f:
            page = f.read()
        st, h, body = get('/login.html')
        self.assertEqual((st, body, h.get('Content-Encoding'), h['Cache-Control'], h['Content-Length'], h['Vary']), (200, page, None, 'no-cache', str(len(page)), 'Accept-Encoding'))  # (to one that does not ask for it: as it is)
        mark = h['ETag']
        st, h2, packed = get('/login.html', **{'Accept-Encoding': 'gzip, deflate, br'})
        self.assertEqual((st, h2['Content-Encoding'], h2['ETag'], h2['Content-Length'], gzip.decompress(packed)), (200, 'gzip', mark, str(len(packed)), page))
        self.assertLess(len(packed), len(page) / 2)
        self.assertEqual([get('/login.html', **{'If-None-Match': m})[::2] for m in (mark, 'W/' + mark, f'"other", {mark}')], [(304, b'')] * 3)  # (the browser has it: not sent again)
        self.assertEqual(get('/login.html', **{'If-None-Match': '"other"'})[::2], (200, page))
        self.assertEqual(get('/login.html', **{'Accept-Encoding': 'gzip;q=0, identity'})[2], page)  # (one that refuses it)

        # (an answer as JSON, by the same function every answer goes through)
        class Asked:
            command = 'GET'
            takes_gzip, has_it, send_json = S.Handler.takes_gzip, S.Handler.has_it, S.Handler.send_json
            def __init__(self, **headers):
                self.headers, self.head, self.wfile = headers, {}, io.BytesIO()
            def send_response(self, code):
                self.code = code
            def send_header(self, k, v):
                self.head[k] = v
            def end_headers(self):
                pass
        def ask(obj, apart=None, code=200, **headers):
            a = Asked(**headers)
            a.send_json(obj, code, apart=apart)
            return a.code, a.head, a.wfile.getvalue()
        state = {'sessions': [{'name': f'work-{i}', 'summary': '写到一半 ' * 20} for i in range(40)], 'version': '1', 'at': 12.5}
        st, h, body = ask(state, 'at', **{'Accept-Encoding': 'gzip'})
        self.assertEqual((st, h['Content-Encoding'], h['Content-Length'], h['Cache-Control'], json.loads(gzip.decompress(body))), (200, 'gzip', str(len(body)), 'no-store', state))
        self.assertLess(len(body), len(json.dumps(state, ensure_ascii=False).encode()) / 4)
        mark = h['ETag']
        later = {**state, 'at': 99.25}
        st, h, body = ask(later, 'at', **{'Accept-Encoding': 'gzip', 'If-None-Match': mark})
        self.assertEqual((st, body, h['ETag'], h['X-Apart']), (304, b'', mark, '99.25'))  # (nothing but its time is new: not changed, and the time is told)
        moved = {**later, 'sessions': state['sessions'][:-1]}
        st, h, body = ask(moved, 'at', **{'Accept-Encoding': 'gzip', 'If-None-Match': mark})
        self.assertEqual((st, json.loads(gzip.decompress(body)), h['ETag'] != mark), (200, moved, True))  # (changed: sent whole)
        st, h, body = ask(state, 'at')
        self.assertEqual((st, h.get('Content-Encoding'), json.loads(body), list(json.loads(body))[-1], h['ETag']), (200, None, state, 'at', mark))  # (unpacked, the same mark)
        self.assertEqual([json.loads(ask(o, 'at')[2]) for o in ({'at': 1}, {'at': None, 'a': '}'}, {})], [{'at': 1}, {'at': None, 'a': '}'}, {'at': None}])
        st, h, body = ask({'ok': True, 'msg': 'short'}, **{'Accept-Encoding': 'gzip'})
        self.assertEqual((st, h.get('Content-Encoding'), h.get('ETag'), json.loads(body)), (200, None, None, {'ok': True, 'msg': 'short'}))  # (too little to pack; and no mark where none was asked for)
        st, h, body = ask(state, 'at', 503, **{'If-None-Match': mark})
        self.assertEqual((st, json.loads(body)), (503, state))  # (an answer that is not a good one is never "not changed")
        takes = lambda v: Asked(**({'Accept-Encoding': v} if v is not None else {})).takes_gzip()
        self.assertEqual([takes(v) for v in ('gzip', 'br, gzip;q=0.8', 'GZIP', 'deflate, gzip', None, '', 'br', 'gzip;q=0', 'gzip; q=0.0', 'x-gzip', 'identity')], [True] * 4 + [False] * 7)

    def test_a_query_reaches_no_other_action_than_the_one_let_in(self):
        for path in ('/api/login?/say', '/api/login?x=/api/say', '/api/app/pair?/say', '/api/login#/say'):
            st, j = self.call(path, {'id': 'claude:none', 'text': 'hi'})
            self.assertEqual(st, 401, (path, j))
            self.assertNotIn('先写', j.get('msg', ''), path)
        st, j = self.call('/api/login?/access', {})
        self.assertEqual(st, 401)
        self.assertNotIn('sessions', j)

    def test_only_one_word_after_api(self):
        st, j = self.call('/api/app/pair', {'code': self.code(), 'device': 'x'})
        self.assertEqual(self.call('/api/x/say', {'id': 'x', 'text': 'hi'}, key=j['key'])[0], 404)

    def test_no_key_or_a_wrong_one_is_turned_away(self):
        self.assertEqual(self.call('/api/app/state')[0], 401)
        self.assertEqual(self.call('/api/app/state', key='wrong')[0], 401)
        self.assertEqual(self.call('/api/app/pair', {'code': 'ZZZZZZZZ', 'device': 'x'})[0], 401)

    def test_a_post_without_the_page_header_is_refused_even_with_a_key(self):
        st, j = self.call('/api/app/pair', {'code': self.code(), 'device': 'x'})
        self.assertEqual(self.call('/api/say', {'id': 'x', 'text': 'hi'}, key=j['key'], deck_header=False)[0], 403)


class Family(unittest.TestCase):
    """Codex's sub-agent threads fire a session's hooks; each goes with the thread that started it, and is no session of its own."""

    def test_codex_sub_agent_threads_go_with_the_thread_that_started_them(self):
        spawn = lambda parent, nick, path: {'source': {'subagent': {'thread_spawn': {'parent_thread_id': parent, 'depth': 1, 'agent_path': path, 'agent_nickname': nick, 'agent_role': None}}},
                                            'thread_source': 'subagent', 'cwd': '/r/a'}
        metas = {'main': {'source': 'vscode', 'thread_source': 'user', 'originator': 'Codex Desktop', 'cwd': '/r/a'},
                 'other': {'source': 'vscode', 'thread_source': 'user', 'originator': 'codex-tui', 'cwd': '/r/b'},
                 'kid': spawn('T-main', 'Goodall', '/root/platform_ui'), 'grandkid': spawn('T-kid', 'Darwin', '/root/platform_ui/api'),
                 'review': {'source': {'subagent': 'review'}, 'thread_source': 'subagent', 'cwd': '/r/a'},
                 'guard': {'source': {'subagent': {'other': 'guardian'}}, 'thread_source': 'guardian_review', 'parent_thread_id': 'T-main', 'cwd': '/r/zzz'},
                 'orphan': spawn('T-gone', 'Curie', '/root/x'), 'lone': {'source': {'subagent': 'review'}, 'cwd': '/r/nobody'}}
        rows = [session(id=f'codex:T-{k}', kind='codex', session=f'T-{k}', name=k, cwd='/elsewhere', at=60 + i) for i, k in enumerate(metas)]
        subs = S.codex_family(rows, lambda s: metas[s['name']])
        got = {s['name']: (s.get('sub'), s.get('parent')) for s in rows}
        self.assertEqual(got, {'main': (None, None), 'other': (None, None), 'kid': ('Goodall · platform_ui', 'main'), 'grandkid': ('Darwin · api', 'main'),
                               'review': (S.tx('审查', 'review'), 'main'), 'guard': (S.tx('守护检查', 'guardian check'), 'main'),
                               'orphan': ('Curie · x', None), 'lone': (S.tx('审查', 'review'), None)})
        self.assertEqual(sorted(s['name'] for s in subs), ['grandkid', 'guard', 'kid', 'lone', 'orphan', 'review'])
        self.assertEqual(sorted(s['name'] for s in rows if S.K.bindable(s)), ['main', 'other'])  # (only the person's own threads are sessions)
        self.assertIsNone(S.codex_sub({'source': 'exec', 'originator': 'codex_exec', 'thread_source': 'user'}))

    def test_a_codex_thread_that_keeps_no_conversation_is_no_session(self):
        none, on_disk = (lambda s: None), (lambda s: '/x/rollout-T-1.jsonl')
        self.assertTrue(S.codex_fileless({'kind': 'codex', 'session': 'T-1'}, none))  # (the desktop app's own run: no file named, none there)
        self.assertFalse(S.codex_fileless({'kind': 'codex', 'session': 'T-1', 'transcript': '/x/named-not-written-yet.jsonl'}, none))  # (its hooks named one)
        self.assertFalse(S.codex_fileless({'kind': 'codex', 'session': 'T-1'}, on_disk))  # (hooks older than the file's naming: found by its id)
        self.assertFalse(S.codex_fileless({'kind': 'claude', 'session': 'c-1'}, none))
        # marked before the family is worked out: under no one, taking no one's review, and no session
        metas = {'main': {'source': 'vscode', 'thread_source': 'user', 'originator': 'Codex Desktop', 'cwd': '/r/a'}, 'brief': {},
                 'review': {'source': {'subagent': 'review'}, 'thread_source': 'subagent', 'cwd': '/r/a'}}
        rows = [session(id=f'codex:T-{k}', kind='codex', session=f'T-{k}', name=k, cwd='/r/a', at=at) for k, at in (('main', 60), ('brief', 90), ('review', 70))]
        rows[1]['sub'] = 'short-lived thread'
        S.codex_family(rows, lambda s: metas[s['name']])
        self.assertEqual({s['name']: (s.get('sub'), s.get('parent')) for s in rows},
                         {'main': (None, None), 'brief': ('short-lived thread', None), 'review': (S.tx('审查', 'review'), 'main')})
        self.assertEqual([s['name'] for s in rows if S.K.bindable(s)], ['main'])

    def test_records_made_of_such_threads_are_taken_out_and_no_other(self):
        d = tempfile.mkdtemp(dir=TMP)
        def first(name, payload):  # (a thread's file, as far as its first line)
            with open(f'{d}/{name}.jsonl', 'w') as f:
                f.write(json.dumps({'type': 'session_meta', 'payload': payload}) + '\n')
            return f'{d}/{name}.jsonl'
        own = first('own', {'id': 'T-own', 'source': 'vscode', 'thread_source': 'user', 'cwd': d})
        spawned = first('spawned', {'id': 'T-spawned', 'source': {'subagent': {'thread_spawn': {'parent_thread_id': 'T-own'}}}, 'thread_source': 'subagent', 'cwd': d})
        late = first('late', {'id': 'T-late', 'source': 'vscode', 'thread_source': 'user', 'cwd': d})
        deck = type('D', (), {'subs_out': S.Deck.subs_out, 'kept_refresh': lambda self: None, 'note': lambda self, text, ok=True: self.notes.append(text)})()
        deck.book, deck.notes = S.K.Book(f'{d}/sessions.db'), []
        conv = lambda name, path='': {'kind': 'codex', 'conv': f'T-{name}', 'path': path, 'folder': d, 'began': 1_700_000_000, 'at': 1_700_000_400, 'title': '', 'name': f'codex-{name}'}
        deck.book.learn([conv('own', own), conv('spawned', spawned), conv('late'), conv('brief'), conv('brief2'), conv('named'), conv('renamed'), conv('pinned'), conv('said'), conv('open')])
        ids = {k['name'].removeprefix('codex-'): k['id'] for k in deck.book.all()}
        deck.book.set(ids['named'], title='the one I called so')  # (the person's word on it: kept)
        deck.book.set(ids['renamed'], title='codex-renamed')  # (called what it was called: no word of the person's)
        deck.book.set(ids['pinned'], pinned=True)
        deck.book.say(ids['said'], 1, f'{d}/gone.jsonl', 10, [{'who': 'user', 'text': 'hello', 'at': '2026-11-19T10:00:00.000Z'}])  # (a copy of what was said, its file gone since)
        with deck.book.tx() as c:  # (one running now: a terminal of its own is open)
            c.execute("INSERT INTO terms (kept, n, mux, grp, pane, sock, origin, pid, pid_at, began) VALUES (?, 1, '', '', '', '', 'Codex', 1, 1, 1)", (ids['open'],))
        was = S.transcript_of
        S.transcript_of = lambda s: late if s.get('session') == 'T-late' else None  # (a file found on disk by the thread's id)
        try:
            self.assertEqual(deck.subs_out(), 4)
            self.assertEqual(deck.subs_out(), 0)
        finally:
            S.transcript_of = was
        self.assertEqual(sorted(k['name'].removeprefix('codex-') for k in deck.book.all()), ['late', 'named', 'open', 'own', 'pinned', 'said'])
        self.assertEqual(len(deck.notes), 1)
        deck.book.learn([conv('brief'), conv('spawned', spawned)])  # (taken out for good: not learned from disk again)
        self.assertEqual(len(deck.book.all()), 6)

    def test_a_session_whose_entry_names_a_sub_agents_file_is_still_a_session(self):
        """Codex's threads that work together are one session: a sub-agent's hooks name that session and the
        sub-agent's own file. Left in the session's entry, that file made the session read as a sub-agent's thread:
        it went from the list while it worked, its terminal was marked over, and the next words sent to it started it
        again in a window Codex kept locked ("open in another app")."""
        d = tempfile.mkdtemp(dir=TMP)
        root, child = '11111111-2222-7333-8444-555555555555', '11111111-2222-7333-8444-666666666666'
        day = f'{d}/.codex/sessions/2026/01/01'
        os.makedirs(day)
        rfile, cfile = f'{day}/rollout-2026-01-01T00-00-00-{root}.jsonl', f'{day}/rollout-2026-01-01T00-05-00-{child}.jsonl'
        for path, meta in ((rfile, {'id': root, 'session_id': root, 'source': 'vscode', 'thread_source': 'user', 'originator': 'Codex Desktop', 'cwd': d}),
                           (cfile, {'id': child, 'session_id': root, 'parent_thread_id': root, 'thread_source': 'subagent', 'cwd': d,
                                    'source': {'subagent': {'thread_spawn': {'parent_thread_id': root, 'agent_path': '/root/look_it_up'}}}})):
            with open(path, 'w') as f:
                f.write(json.dumps({'type': 'session_meta', 'payload': meta}) + '\n')
        home, cached, others = os.environ.get('HOME'), dict(S._transcripts), dict(S._others)
        os.environ['HOME'] = d
        S._transcripts.clear()
        S._others.clear()
        try:
            row = session(id=f'codex:{root}', kind='codex', session=root, name='codex-555555', transcript=cfile, cwd=d, at=100)  # (as its entry stood: the sub-agent's hook spoke last)
            self.assertTrue(S.codex_others_file(row))
            self.assertEqual(S.transcript_of(row), rfile)  # (its own, found by its id)
            S.codex_family([row], lambda x: S.codex_meta(S.transcript_of(x) or ''))
            self.assertEqual((row.get('sub'), row.get('parent')), (None, None))
            own = session(id=f'codex:{root}', kind='codex', session=root, name='codex-555555', transcript=rfile, cwd=d, at=100)
            self.assertEqual((S.codex_others_file(own), S.transcript_of(own)), (False, rfile))
            # (a thread just begun, its file not written yet: not the session's own, and asked about again once it is there)
            soon = session(id=f'codex:{root}', kind='codex', session=root, name='codex-555555', transcript=f'{day}/rollout-2026-01-01T00-09-00-11111111-2222-7333-8444-777777777777.jsonl', cwd=d, at=100)
            self.assertTrue(S.codex_others_file(soon))
            with open(soon['transcript'], 'w') as f:  # (and it turns out a thread of the person's own, under the same session)
                f.write(json.dumps({'type': 'session_meta', 'payload': {'id': 'x', 'session_id': root, 'source': 'cli', 'thread_source': 'user'}}) + '\n')
            self.assertFalse(S.codex_others_file(soon))
            self.assertFalse(S.codex_others_file(session(kind='claude', session=root, transcript=cfile)))
        finally:
            os.environ.pop('HOME') if home is None else os.environ.update(HOME=home)
            for now, was in ((S._transcripts, cached), (S._others, others)):
                now.clear()
                now.update(was)

    def test_the_record_follows_a_session_out_of_a_pane_whose_window_only_looks_at_it(self):
        d = tempfile.mkdtemp(dir=TMP)
        book = S.K.Book(f'{d}/sessions.db')
        row = lambda **kw: session(**{'id': 'codex:T-1', 'kind': 'codex', 'name': 'codex-1', 'session': 'T-1', 'transcript': '', 'home': d, 'cwd': d, 'proc': None, 'pid_at': 0, **kw})
        kid = book.bind([row(proc=45, pid_at=70)], now=100)['codex:T-1']  # (started again in a window, as the deck then took it)
        terms = lambda: [(t['mux'], t['grp'], t['pane'], t['origin'], t['ended'] is None, t['why']) for t in book.get(kid)['terms']]
        self.assertEqual(terms(), [('zellij', 'work', '3', '', True, '')])
        book.bind([row(loc=None)], now=110)                              # (its place not found for a pass: it is where it was)
        self.assertEqual(terms(), [('zellij', 'work', '3', '', True, '')])
        looks = {'pid': 45, 'loc': PANE}
        book.bind([row(loc=None, looks=looks, origin='Codex 桌面应用')], now=120)  # (the window there only looks at it: another app runs it)
        self.assertEqual(terms(), [('zellij', 'work', '3', '', False, 'moved'), ('', '', '', 'Codex 桌面应用', True, '')])
        book.bind([row(loc=None, looks=looks, origin='Codex 桌面应用')], now=130)  # (and it stays so: no row for every pass)
        self.assertEqual(len(terms()), 2)
        book.bind([row(loc=None, looks={'pid': 46, 'loc': {**PANE, 'pane': '9'}}, origin='Codex 桌面应用')], now=140)  # (a window elsewhere: nothing of this terminal's)
        self.assertEqual(len(terms()), 2)

    def test_a_window_on_a_thread_an_app_of_its_own_runs_is_not_its_terminal(self):
        """Codex lets one app run a thread at a time. A window opened on one the desktop app is running is locked and
        sends nothing: typed into it, the person's words went nowhere."""
        app = {'pid': 81, 'comm': 'codex', 'args': ['/Applications/X.app/codex', '-c', 'features.code_mode_host=true', 'app-server', '--analytics-default-enabled'], 'start': 10}
        shared = {'pid': 82, 'comm': 'codex', 'args': ['codex', 'app-server', '--listen', 'unix://', '--analytics-default-enabled'], 'start': 10}
        window = {'pid': 45, 'thread': 'T-1', 'start': 1000, 'loc': PANE}
        s = lambda **kw: session(**{'kind': 'codex', 'session': 'T-1', 'pid': 81, 'at': 1500, **kw})
        self.assertTrue(S.codex_run_elsewhere(s(), window, [app, shared]))                 # (run by the app, and at work since the window opened)
        self.assertFalse(S.codex_run_elsewhere(s(at=900), window, [app, shared]))          # (not stirred since: the window may well have taken it over)
        self.assertFalse(S.codex_run_elsewhere(s(pid=82), window, [app, shared]))          # (run by the service the windows share: this window's)
        self.assertFalse(S.codex_run_elsewhere(s(), window, [shared]))                     # (the app is gone)
        self.assertFalse(S.codex_run_elsewhere(s(pid=45), {**window, 'pid': 45}, [{**app, 'pid': 45}]))  # (the window itself)
        self.assertFalse(S.codex_run_elsewhere(s(pid=None), window, [app, shared]))

    def test_a_helper_of_the_desktop_app_is_no_window(self):
        asked = lambda *a: S.codex_asked(['codex', *a])
        self.assertEqual(asked('-c', 'forced_login_method="chatgpt"', 'exec-server', '--concurrent-requests', '32'), 'exec-server')  # (the app's helper: no window)
        self.assertIn(asked('-c', 'forced_login_method="chatgpt"', 'exec-server'), S.CODEX_NOT_TUI)
        self.assertEqual((asked(), asked('--model', 'gpt-x'), asked('resume', 'abc'), asked('-C', '/r', 'fix the bug')), (None, None, 'resume', 'fix the bug'))
        self.assertNotIn(asked('-C', '/r', 'fix the bug'), S.CODEX_NOT_TUI)
        self.assertEqual(S.codex_sub({'thread_source': 'guardian_review'}), {'parent': None, 'role': S.tx('子 agent', 'sub-agent')})


class ListenerMarked(unittest.TestCase):
    """The deck goes on answering when its listening socket is in the state macOS calls draining. A descriptor of the
    socket closed while a thread waits in accept() on it puts it there: that accept fails with "connection aborted"
    (what ended a Zellij server on 2026-12-03), the socket stays open, and every connection it takes from then on fails
    a read that sleeps in it with "bad file descriptor". The deck was in that state the same evening: a connection
    that had not said its request yet was dropped, and a terminal in the browser the moment it opened. No read of the
    deck's sleeps in a socket now: each has a time limit, so each waits with poll() first."""

    def serve(self, **more):
        errs = []
        hello = lambda h: (h.send_response(200), h.send_header('Content-Length', '2'), h.end_headers(), h.wfile.write(b'ok'))
        H = type('H', (S.Handler,), {'do_GET': hello, **more})
        srv = S.ThreadingHTTPServer(('127.0.0.1', 0), H)
        srv.daemon_threads = True
        srv.handle_error = lambda request, client_address: errs.append(sys.exc_info()[1])
        threading.Thread(target=srv.serve_forever, daemon=True).start()
        self.addCleanup(lambda: (srv.shutdown(), srv.server_close()))
        return srv, H, errs

    def silent(self, srv, wait=1.0):
        """Whether a connection that says nothing is still open after a while."""
        c = socket.create_connection(srv.server_address, timeout=5)
        try:
            return select.select([c], [], [], wait)[0] == []
        finally:
            c.close()

    def quick(self, srv, n):
        got = []
        for _ in range(n):
            c = http.client.HTTPConnection(*srv.server_address, timeout=5)
            try:
                c.request('GET', '/')
                got.append(c.getresponse().read())
            except OSError as e:
                got.append(e)
            finally:
                c.close()
        return got

    def mark(self, srv):
        """Put a server's listening socket into that state, the way it comes about; what the waiting accept said."""
        twin, said = os.dup(srv.socket.fileno()), []

        def wait():
            s = socket.socket(fileno=twin)
            try:
                s.setblocking(True)
                s.accept()
                said.append('took a connection')
            except OSError as e:
                said.append(e.errno)
            finally:
                s.detach()  # (the descriptor is closed below, by its number: never a second time by this object)
        t = threading.Thread(target=wait, daemon=True)
        t.start()
        time.sleep(.3)
        os.close(twin)
        t.join(5)
        return said

    def test_every_read_of_the_deck_has_a_time_limit(self):
        self.assertTrue(0 < S.NEXT_WAIT <= 300 and S.Handler.timeout == S.NEXT_WAIT)
        self.assertTrue(S.NEXT_WAIT < S.ANSWER_WAIT < S.TERM_WAIT < 2_147_483)   # (a limit poll() can be given: milliseconds in an int)
        self.assertTrue(0 < S.Through.timeout <= 60)
        srv, H, errs = self.serve()
        self.assertTrue(self.silent(srv))
        c = socket.create_connection(srv.server_address, timeout=5)
        self.addCleanup(c.close)
        time.sleep(.6)
        c.sendall(b'GET / HTTP/1.1\r\nHost: x\r\n\r\n')                         # (said late: answered all the same)
        self.assertIn(b' 200 ', c.recv(500).split(b'\r\n')[0])
        self.assertEqual((set(self.quick(srv, 20)), errs), ({b'ok'}, []))
        # (one that says nothing for longer than it may is closed, quietly: no error of the server's)
        srv2, _, errs2 = self.serve(timeout=.4)
        self.assertFalse(self.silent(srv2, 2))
        self.assertEqual(errs2, [])

    @unittest.skipUnless(sys.platform == 'darwin', 'the state is one of macOS')
    def test_a_listening_socket_marked_as_draining_still_serves(self):
        srv, H, errs = self.serve()
        self.assertEqual(self.mark(srv), [errno.ECONNABORTED])                    # (the accept that waited: the error a Zellij server ends on)
        # (the state is there: a handler whose first read sleeps in the socket, as the deck's did, loses the connection at once)
        H.timeout = None
        bitten = not self.silent(srv)
        time.sleep(.2)
        if not bitten:
            self.skipTest('this system does not mark the connections of such a socket')
        self.assertEqual([getattr(e, 'errno', e) for e in errs], [errno.EBADF])
        del errs[:]
        del H.timeout                                                              # (and the deck's own way, as its handler has it: nothing of it shows)
        self.assertTrue(self.silent(srv))
        c = socket.create_connection(srv.server_address, timeout=5)
        self.addCleanup(c.close)
        time.sleep(.6)
        c.sendall(b'GET / HTTP/1.1\r\nHost: x\r\n\r\n')
        self.assertIn(b' 200 ', c.recv(500).split(b'\r\n')[0])
        self.assertEqual((set(self.quick(srv, 60)), errs), ({b'ok'}, []))

    def test_a_terminal_in_the_browser_outlives_the_wait_for_a_request(self):
        was = (S.term_argv, getattr(S, 'DECK', None))
        S.term_argv = lambda loc: ['/bin/cat']                                     # (what the terminal runs, for the test: it says back what it is sent)
        S.DECK = types.SimpleNamespace(state={'groups': {'tmux:t': {'mux': 'tmux', 'sock': '/nowhere'}}})
        bridge, limits = S.term_bridge, []
        S.term_bridge = lambda rfile, conn, *a: (limits.append(conn.gettimeout()), bridge(rfile, conn, *a))[1]
        self.addCleanup(lambda: (setattr(S, 'term_argv', was[0]), setattr(S, 'DECK', was[1]), setattr(S, 'term_bridge', bridge)))
        srv, H, errs = self.serve(gate=lambda h: True, timeout=.5, do_GET=S.Handler.do_GET)
        port = srv.server_address[1]
        c = socket.create_connection(srv.server_address, timeout=8)
        self.addCleanup(c.close)
        c.sendall((f'GET /api/term?group=tmux:t&cols=80&rows=24 HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nOrigin: http://127.0.0.1:{port}\r\nUpgrade: websocket\r\n'
                   'Connection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n').encode())
        head = b''
        while b'\r\n\r\n' not in head:
            head += c.recv(4096)
        self.assertEqual(head.split(b' ')[1], b'101')
        time.sleep(1.6)                                                            # (nothing typed for three times the wait for a request)
        mask, word = os.urandom(4), b'sturnus-here\n'
        c.sendall(bytes([0x82, 0x80 | len(word)]) + mask + bytes(x ^ mask[i % 4] for i, x in enumerate(word)))
        got, end = head.split(b'\r\n\r\n', 1)[1], time.time() + 6
        while b'sturnus-here' not in got and time.time() < end:
            if select.select([c], [], [], .3)[0]:
                more = c.recv(4096)
                if not more:
                    break
                got += more
        self.assertIn(b'sturnus-here', got)                                        # (the terminal was still there, and answered)
        self.assertEqual(limits, [S.TERM_WAIT])                                    # (it waits for keys for days, and still with a limit: the wait is poll's)
        self.assertEqual(errs, [])


class ZellijMade(unittest.TestCase):
    """What a group the deck makes is given. On 2026-12-03 the deck made `software` again after its Zellij crashed: made
    from the deck's own environment (a background service: no TERM, COLORTERM or LANG), every program in it drew without
    colours, and Zellij brought back the layout it had saved, nine tabs whose commands waited for Enter: empty."""

    def setUp(self):
        self.d = tempfile.mkdtemp(prefix='sturnus-zjmade-')
        names = ('run', 'zj', 'zellij_sessions', 'zellij_marked', 'zellij_room', 'zellij_cache_roots', 'CACHE', 'default_lang')
        was = {n: getattr(S.T, n) for n in names}
        self.addCleanup(lambda: [setattr(S.T, n, v) for n, v in was.items()])
        self.addCleanup(shutil.rmtree, self.d, True)
        self.ran, self.up = [], set()

        def run(argv, timeout=10, **kw):
            self.ran.append((list(argv), kw.get('env')))
            if argv[1:3] == ['attach', '--create-background']:
                self.up.add(argv[3])
            return subprocess.CompletedProcess(argv, 0, '', '')
        S.T.run = run
        S.T.zj = lambda session, *a, timeout=5: (self.ran.append((['zellij', '--session', session, *a], None)), subprocess.CompletedProcess(a, 0, '', ''))[1]
        S.T.zellij_sessions = lambda ps=None: sorted(self.up)
        S.T.zellij_marked = lambda session, marker: {'mux': 'zellij', 'session': session, 'pane': '7'}
        S.T.zellij_room = lambda session, what='client': None
        S.T.zellij_cache_roots = lambda: [f'{self.d}/zc']
        S.T.CACHE = f'{self.d}/cache'
        S.T.default_lang = lambda: 'xx_XX.UTF-8'

    def saved(self, group):
        d = f'{self.d}/zc/contract_version_1/session_info/{group}'
        os.makedirs(d)
        for f in ('session-layout.kdl', 'session-metadata.kdl'):
            with open(f'{d}/{f}', 'w') as w:
                w.write(f'{f} of {group}')
        return d

    def calls(self, *head):
        return [(argv, env) for argv, env in self.ran if argv[1:1 + len(head)] == list(head)]

    def test_a_terminal_s_environment_is_a_terminal_window_s(self):
        here = {'ZELLIJ_SOCKET_DIR': '/x/zj', 'TMUX_TMPDIR': '/x/tm', 'ZELLIJ': '0', 'ZELLIJ_SESSION_NAME': 'here', 'ZELLIJ_PANE_ID': '3', 'TMUX': '/x/s,1,0', 'TMUX_PANE': '%1'}
        with unittest.mock.patch.dict(os.environ, here):
            for k in ('LANG', 'LC_ALL', 'TERM', 'COLORTERM'):
                os.environ.pop(k, None)
            e = S.T.term_env(STURNUS_TERM='1')
            self.assertEqual({k: e.get(k) for k in ('TERM', 'COLORTERM', 'LANG', 'STURNUS_TERM', 'ZELLIJ_SOCKET_DIR', 'TMUX_TMPDIR')},
                             {'TERM': 'xterm-256color', 'COLORTERM': 'truecolor', 'LANG': 'xx_XX.UTF-8', 'STURNUS_TERM': '1', 'ZELLIJ_SOCKET_DIR': '/x/zj', 'TMUX_TMPDIR': '/x/tm'})
            self.assertEqual([k for k in S.T.HERE_ONLY if k in e], [])  # (where the deck itself runs is not where the new terminal is)
            os.environ['LANG'] = 'zh_CN.UTF-8'
            self.assertEqual(S.T.term_env()['LANG'], 'zh_CN.UTF-8')  # (a locale the deck has is kept)

    def test_a_group_made_in_the_background_has_a_terminal_s_environment_and_starts_empty(self):
        d = self.saved('grp')
        with unittest.mock.patch.dict(os.environ):
            for k in ('LANG', 'LC_ALL'):  # (as the deck runs, a service with no locale: whatever the shell running the tests has)
                os.environ.pop(k, None)
            ok, made, loc = S.T.ZellijTab().start('grp', 'tab', self.d, ['AMAIL_NAME=x'], ['claude'], 'mk1')
        self.assertEqual((ok, loc['session']), (True, 'grp'), made)
        order = [argv[1] for argv, _ in self.ran]
        self.assertEqual(order[:2], ['delete-session', 'attach'])  # (what Zellij saved is forgotten before the group is made: not brought back)
        self.assertEqual(self.calls('delete-session')[0][0], ['zellij', 'delete-session', 'grp'])  # (no --force: Zellij refuses one that runs)
        env = self.calls('attach', '--create-background')[0][1]
        self.assertEqual((env['TERM'], env['COLORTERM'], env['LANG']), ('xterm-256color', 'truecolor', 'xx_XX.UTF-8'))
        kept = glob.glob(f'{self.d}/cache/zellij-saved/grp-*')
        self.assertEqual(len(kept), 1)
        with open(f'{kept[0]}/session-layout.kdl') as f:
            self.assertEqual(f.read(), 'session-layout.kdl of grp')  # (copied first, and said where)
        self.assertIn(kept[0], made)
        with open(f'{self.d}/cache/layouts/mk1.kdl') as f:
            layout = f.read()
        self.assertIn('args "TERM=xterm-256color" "COLORTERM=truecolor" "AMAIL_NAME=x" "claude"', layout)  # (the agent is told what a pane is, whatever its session was made with)
        self.assertTrue(os.path.isdir(d))

    def test_nothing_saved_is_forgotten_when_there_is_none_when_it_runs_or_on_a_deck_to_try_things_on(self):
        S.T.ZellijTab().start('fresh', 'tab', self.d, [], ['claude'], 'mk2')
        self.assertEqual((len(self.calls('delete-session')), len(self.calls('attach', '--create-background'))), (0, 1))
        self.saved('fresh')  # (it runs now: a new tab in it, nothing made, nothing forgotten)
        S.T.ZellijTab().start('fresh', 'tab2', self.d, [], ['claude'], 'mk3')
        self.assertEqual((len(self.calls('delete-session')), len(self.calls('attach', '--create-background'))), (0, 1))
        self.saved('tried')
        with unittest.mock.patch.dict(os.environ, {'STURNUS_DRY': '1'}):
            S.T.ZellijTab().start('tried', 'tab', self.d, [], ['claude'], 'mk4')
        self.assertEqual((len(self.calls('delete-session')), glob.glob(f'{self.d}/cache/zellij-saved/*')), (0, []))
        S.T.run = lambda argv, timeout=10, **kw: (self.ran.append((list(argv), kw.get('env'))), subprocess.CompletedProcess(argv, 0, '', ''))[1]
        S.T.CACHE = '/dev/null/cannot'  # (what cannot be copied is not forgotten)
        self.saved('nocopy')
        self.assertEqual(S.T.set_aside_saved('nocopy'), '')
        self.assertEqual(len(self.calls('delete-session')), 0)

    def test_a_new_tmux_server_has_a_terminal_s_environment(self):
        tm, seen = S.T.TMUX, []
        tm.tm = lambda sock, *a, timeout=5, env=None: (seen.append((a, env)), subprocess.CompletedProcess(a, 0, '%5\n', ''))[1]
        tm.sessions = lambda: []
        tm.place = lambda sock, pane: {'mux': 'tmux', 'session': 'tmux:g', 'pane': pane, 'sock': sock}
        self.addCleanup(lambda: [tm.__dict__.pop(k, None) for k in ('tm', 'sessions', 'place')])
        with unittest.mock.patch.dict(os.environ, {'TMUX_TMPDIR': f'{self.d}/tm'}):
            ok, made, loc = tm.new('g', 'tab', self.d, ['AMAIL_NAME=x'], ['claude'])
        a, env = seen[0]
        self.assertEqual((ok, a[0], env['COLORTERM'], env['TERM']), (True, 'new-session', 'truecolor', 'xterm-256color'))
        self.assertEqual(a[a.index('-e'):a.index('--')], ('-e', 'COLORTERM=truecolor', '-e', 'AMAIL_NAME=x'))  # (tmux gives its panes their TERM itself)


class NoNameTwice(unittest.TestCase):
    """Nothing a deck keeps (`self.x = …`) has the name of one of its methods: the value would stand in the method's way
    on every deck that had set it. From 0.41.1 to 0.43.1 `self.shown`, the set of projects in view, stood in the way of
    `Deck.shown`, and every card a model's reading called up failed with "'set' object is not callable" on a real deck,
    while the tests, which bind the methods to a stand-in, passed (2026-12-04: 「在控制台打开新做的一壶千年的游戏」 opened nothing)."""

    def test_no_attribute_of_a_class_has_the_name_of_one_of_its_methods(self):
        import ast
        for name in ('sturnus', 'amail', 'matters.py', 'teams.py', 'terms.py', 'kept.py', 'review.py', 'addons.py', 'agents.py'):
            with open(os.path.join(HERE, name), encoding='utf-8') as f:
                tree = ast.parse(f.read())
            for cls in (n for n in ast.walk(tree) if isinstance(n, ast.ClassDef)):
                methods = {n.name for n in cls.body if isinstance(n, (ast.FunctionDef, ast.AsyncFunctionDef))}
                kept = {t.attr for n in ast.walk(cls) if isinstance(n, (ast.Assign, ast.AugAssign, ast.AnnAssign))
                        for t in ast.walk(n) if isinstance(t, ast.Attribute) and isinstance(t.ctx, ast.Store) and isinstance(t.value, ast.Name) and t.value.id == 'self'}
                self.assertEqual(methods & kept, set(), f'{name}: class {cls.name}')


class LeftRunning(unittest.TestCase):
    """A Claude Code session whose turn is over and that left a command or a Monitor running in the background is idle,
    not at work: Claude Code says 'shell' for it, and its own word for work is 'busy' (2026-12-04: a session that had
    started a server seven hours before was listed as working all that time)."""

    def setUp(self):
        self.reg = tempfile.mkdtemp(dir=TMP)
        was = S.A.CLAUDE_SESSIONS
        S.A.CLAUDE_SESSIONS = self.reg
        self.addCleanup(lambda: setattr(S.A, 'CLAUDE_SESSIONS', was))

    def put(self, status):
        ms = int(time.time() * 1000)
        with open(os.path.join(self.reg, f'{os.getpid()}.json'), 'w') as f:
            json.dump({'pid': os.getpid(), 'sessionId': 'c-left', 'cwd': TMP, 'name': 'left-running', 'status': status, 'kind': 'interactive',
                       'entrypoint': 'cli', 'updatedAt': ms, 'statusUpdatedAt': ms}, f)

    def test_shell_is_idle_with_something_left_running(self):
        for status, state, bg in (('busy', 'working', False), ('shell', 'idle', True), ('idle', 'idle', False), ('waiting', 'waiting', False)):
            self.put(status)
            e = S.A.rows()['left-running']
            self.assertEqual((e['state'], bool(e.get('bg'))), (state, bg), status)

    def test_what_was_left_running_is_named(self):
        sh = '/bin/zsh -c source /u/.claude/shell-snapshots/snapshot-zsh-1-a.sh 2>/dev/null || true && eval {} < /dev/null && pwd -P >| /tmp/claude-1-cwd'
        quoted = "'tail -f log | grep --line-buffered '\\''ERR'\\'''"  # (a quote inside, as the shell is given it)
        procs = {11: ('zsh', 500, 0, sh.format("'cd ~/p/wb && pnpm start > /tmp/wb.log 2>&1'").split()),
                 12: ('zsh', 500, 0, sh.format(quoted).split()),
                 13: ('node', 500, 0, ['npm', 'exec', '@playwright/mcp@latest']),  # (an MCP server it runs: not left by a turn)
                 14: ('zsh', 501, 0, sh.format("'sleep 60'").split()),  # (another's)
                 15: ('zsh', 500, 0, ['/bin/zsh', '-l'])}  # (a shell that is no command of its)
        with unittest.mock.patch.object(S.T.A, 'pids', lambda: list(procs)), unittest.mock.patch.object(S.T.A, 'proc', lambda p: procs[p][:3]), \
                unittest.mock.patch.object(S.T.A, 'proc_args', lambda p: procs[p][3]):
            self.assertEqual(S.T.bg_shells([500]), {500: ['cd ~/p/wb && pnpm start > /tmp/wb.log 2>&1', "tail -f log | grep --line-buffered 'ERR'"]})
            self.assertEqual(S.T.bg_shells([]), {})


class ZellijTyped(unittest.TestCase):
    """Words for a session go into its Zellij pane by the command line, by the pane's id: no terminal needs to be attached
    and nothing needs the person's leave (the plugin needed both; 2026-12-03, a group the deck had made in the background)."""

    def setUp(self):
        was = {n: getattr(S.T, n) for n in ('zj', 'plugin', 'ask_grant')}
        self.addCleanup(lambda: [setattr(S.T, n, v) for n, v in was.items()])
        self.ran, self.old = [], False

        def zj(session, *a, timeout=5):
            self.ran.append(('zj', session, *a))
            if self.old and '--pane-id' in a:  # (an older Zellij: its actions take no --pane-id)
                return subprocess.CompletedProcess(a, 2, '', "error: Found argument '--pane-id' which wasn't expected")
            return subprocess.CompletedProcess(a, 0, '', '')
        S.T.zj = zj
        S.T.plugin = lambda session, text, client=None: (self.ran.append(('plugin', session, text)), subprocess.CompletedProcess([], 0, 'ok', ''))[1]
        S.T.ask_grant = lambda session: self.ran.append(('grant', session))
        self.loc = {'mux': 'zellij', 'session': 'grp', 'pane': '7'}

    def test_words_go_in_by_the_command_line_with_nobody_attached(self):
        self.assertEqual(S.T.type_in(self.loc, '-h 你好', True, attached=False), (True, ''))
        self.assertEqual(self.ran, [('zj', 'grp', 'action', 'write-chars', '--pane-id', '7', '--', '-h 你好'),   # (after --: words that begin with a dash are words)
                                    ('zj', 'grp', 'action', 'write', '--pane-id', '7', '--', '13')])
        self.ran.clear()
        self.assertTrue(S.T.rename_pane(self.loc, '○ a · b'))
        self.assertEqual(self.ran, [('zj', 'grp', 'action', 'rename-pane', '--pane-id', '7', '--', '○ a · b')])

    def test_an_older_zellij_is_asked_through_the_plugin_as_before(self):
        self.old = True
        self.assertEqual(S.T.type_in(self.loc, 'hi', True), (True, ''))
        self.assertEqual([r for r in self.ran if r[0] == 'plugin'], [('plugin', 'grp', 'type 7 hi'), ('plugin', 'grp', 'enter 7')])
        self.ran.clear()
        self.assertTrue(S.T.rename_pane(self.loc, 't'))
        self.assertEqual(self.ran[-1], ('plugin', 'grp', 'rename 7 t'))
        S.T.plugin = lambda session, text, client=None: subprocess.CompletedProcess([], 1, '', '')
        self.assertEqual((S.T.type_in(self.loc, 'hi', False, attached=False), S.T.type_in(self.loc, 'hi', False, attached=True)), ((False, 'detached'), (False, 'grant')))

    def test_a_terminal_opened_as_the_person_opens_one_counts_as_attached(self):
        said = {('zellij', 'a', 'g'): 'g', ('zellij', 'attach', 'g'): 'g', ('zellij', 'attach', '-c', 'g'): 'g', ('zellij', 'a', 'g', 'options', '--x', 'y'): 'g',
                ('zellij', '-s', 'software'): 'software', ('zellij', '--session', 'g', '-l', 'compact'): 'g', ('zellij', '-l', 'x', '-s', 'g'): 'g',
                ('zellij', '-s', 'web'): 'web', ('zellij', 'attach', 'ls'): 'ls',                      # (a session may be named like a command)
                ('zellij', 'attach', '--create-background', 'g'): None, ('zellij', 'attach', '-b', 'g'): None,   # (made with nobody attached)
                ('zellij', '--session', 'g', 'action', 'write-chars', 'x'): None, ('zellij', '-s', 'g', 'kill-session'): None,  # (commands: done and gone)
                ('zellij', 'pipe', '-s', 'g'): None, ('zellij',): None, ('zellij', 'ls'): None, ('zellij', 'attach'): None}
        self.assertEqual({k: S.T.client_session(list(k)) for k in said}, said)
        envs = {11: {}, 12: {'STURNUS_TERM': '1'}}
        was = S.T.environ, S.T.A
        S.T.environ = lambda pid: envs.get(pid, {})
        S.T.A = types.SimpleNamespace(ancestors=lambda pid: [])
        self.addCleanup(lambda: (setattr(S.T, 'environ', was[0]), setattr(S.T, 'A', was[1])))
        ps = [{'pid': 11, 'comm': 'zellij', 'args': ['zellij', '-s', 'software'], 'start': 5},
              {'pid': 12, 'comm': 'zellij', 'args': ['zellij', 'attach', 'software'], 'start': 6},     # (the browser's, which the deck runs itself)
              {'pid': 13, 'comm': 'zellij', 'args': ['zellij', '--session', 'software', 'action', 'list-panes'], 'start': 7}]
        self.assertEqual([(c['pid'], c['session'], c['via']) for c in S.T.zellij_clients(ps)], [(11, 'software', 'local')])

    def test_a_failed_action_is_not_said_to_have_gone(self):
        S.T.zj = lambda session, *a, timeout=5: subprocess.CompletedProcess(a, 1, '', 'There is no active session!')
        self.assertEqual(S.T.type_in(self.loc, 'hi', True), (False, 'failed'))
        self.assertFalse(S.T.rename_pane(self.loc, 't'))


class ZellijAsked(unittest.TestCase):
    """The deck asks which Zellij sessions run every two seconds. It reads that from the processes, and starts no
    client of Zellij for it."""

    def setUp(self):
        self.was = (S.T.environ, S.T.run, S.T.procs, os.environ.get('ZELLIJ_SOCKET_DIR'), dict(S.T._zj_ours))
        S.T._zj_ours.clear()
        self.ran = []
        S.T.run = lambda argv, **kw: (self.ran.append(argv), subprocess.CompletedProcess(argv, 1, '', ''))[1]

    def tearDown(self):
        S.T.environ, S.T.run, S.T.procs = self.was[:3]
        os.environ.pop('ZELLIJ_SOCKET_DIR', None) if self.was[3] is None else os.environ.__setitem__('ZELLIJ_SOCKET_DIR', self.was[3])
        S.T._zj_ours.clear()
        S.T._zj_ours.update(self.was[4])

    def test_the_sessions_are_read_from_the_servers_among_the_processes_and_no_client_is_started(self):
        srv = lambda pid, path, start: {'pid': pid, 'comm': 'zellij', 'args': ['/opt/bin/zellij', '--server', path], 'start': start}
        ps = [srv(30, '/tmp/zellij-501/contract_version_1/software', 300), srv(10, '/tmp/zellij-501/contract_version_1/game', 100), srv(20, '/trial/zj/contract_version_1/trial-one', 200),
              {'pid': 40, 'comm': 'zellij', 'args': ['zellij', 'attach', 'software'], 'start': 400},      # (a terminal attached to one: no server)
              {'pid': 41, 'comm': 'zellij', 'args': ['zellij', '--session', 'game', 'action', 'list-panes'], 'start': 401},
              {'pid': 42, 'comm': 'zellij', 'args': ['zellij'], 'start': 402}, {'pid': 43, 'comm': 'zellij', 'args': ['zellij', '--server'], 'start': 403},
              {'pid': 50, 'comm': 'claude', 'args': ['claude', '--server', '/tmp/zellij-501/contract_version_1/not-one'], 'start': 500}]
        envs = {20: {'ZELLIJ_SOCKET_DIR': '/trial/zj'}}
        asked = []
        S.T.environ = lambda pid: (asked.append(pid), envs.get(pid, {}))[1]
        os.environ.pop('ZELLIJ_SOCKET_DIR', None)
        self.assertEqual(S.T.zellij_sessions(ps), ['game', 'software'])          # (the oldest first; a server of another Zellij, started under a socket folder of its own, is not this deck's)
        self.assertEqual((S.T.zellij_sessions(ps), sorted(asked)), (['game', 'software'], [10, 20, 30]))  # (whose it is, is asked of a server once)
        S.T.procs = lambda: ps[:2]
        self.assertEqual(S.T.zellij_sessions(), ['game', 'software'])            # (asked with no list of processes: it reads them)
        self.assertEqual(S.T.zellij_sessions(ps[:1] + [srv(31, '/tmp/zellij-501/contract_version_1/software', 900)]), ['software'])  # (one session, however many servers bear its name)
        self.assertEqual((S.T.zellij_sessions([]), self.ran), ([], []))          # (and nothing of Zellij was run for any of it)
        # (a deck that names a socket folder of its own, as one tried out beside the installed one does: only what is under it)
        S.T._zj_ours.clear()
        os.environ['ZELLIJ_SOCKET_DIR'] = '/trial/zj'
        self.assertEqual(S.T.zellij_sessions(ps), ['trial-one'])
        os.environ['ZELLIJ_SOCKET_DIR'] = '/trial/z'                              # (a folder whose name only begins the same is another)
        S.T._zj_ours.clear()
        self.assertEqual(S.T.zellij_sessions(ps), [])
        with open(os.path.join(HERE, 'terms.py')) as f:
            terms = f.read()
        self.assertNotIn("'list-sessions', '-n'", terms)                         # (the query that connected to every server is gone)
        with open(os.path.join(HERE, 'sturnus')) as f:
            self.assertIn('for n in zellij_sessions(ps):', f.read())

    def test_no_test_starts_the_real_zellij(self):
        exe = shutil.which('zellij')
        self.assertTrue(exe and 'sturnus-standin-' in exe, exe)                  # (the stand-in is the one found, by the tests and by what they start)
        self.assertEqual((subprocess.run(['zellij', 'list-sessions'], capture_output=True).returncode, os.environ.get('ZELLIJ_SESSION_NAME')), (1, None))


class Unreported(unittest.TestCase):
    """A Codex window whose hooks have said nothing here is the session it was started for all the same."""

    def setUp(self):
        self.old = (S.env_of, dict(S._elsewhere), dict(S._reports))
        S._elsewhere.clear()
        S._reports.clear()

    def tearDown(self):
        S.env_of = self.old[0]
        for now, was in ((S._elsewhere, self.old[1]), (S._reports, self.old[2])):
            now.clear()
            now.update(was)

    def test_a_reply_is_unread_until_looked_at_and_not_while_it_works_or_stops_at_a_prompt(self):
        d = tempfile.mkdtemp(dir=TMP)
        deck = type('D', (), {'kept_view': S.Deck.kept_view, 'meta_of': lambda self, k, l, now: None})()
        deck.book = S.K.Book(f'{d}/sessions.db')
        row = lambda **kw: session(session='c1', pid=500, pid_at=70, transcript=f'{d}/c1.jsonl', home=d, cwd=d, **kw)
        kid = deck.book.bind([row(replied=120)], now=121)['claude:abc']
        view = lambda s: next(k for k in deck.kept_view([{**s, 'kept': kid}])[0] if k['id'] == kid)
        self.assertTrue(view(row(replied=120))['unseen'], 'its turn ended and the person has not looked')
        live = {**row(replied=120), 'kept': kid}
        deck.kept_view([live])
        self.assertTrue(live['unseen'], 'its row says so too: the phone lists it')
        self.assertFalse(view(row(replied=120, state='working'))['unseen'], 'at work again: the next words are on their way')
        self.assertFalse(view(row(replied=120, state='waiting', prompting=True))['unseen'], 'at a prompt: that says more')
        deck.book.set(kid, seen=True)
        self.assertFalse(view(row(replied=120))['unseen'], 'looked at')
        deck.book.bind([row(replied=time.time() + 5)], now=time.time() + 6)
        self.assertTrue(view(row())['unseen'], 'and its next reply is unread again')

    def test_a_window_this_page_started_is_its_session_by_its_own_process(self):
        d = tempfile.mkdtemp(dir=TMP)
        thread = f'{d}/rollout-T-1.jsonl'
        with open(thread, 'w') as f:
            f.write(json.dumps({'type': 'session_meta', 'payload': {'id': 'T-1', 'cwd': d, 'source': 'vscode'}}) + '\n')
        deck = type('D', (), {'bind': S.Deck.bind})()
        deck.book, deck.wants, deck.confs, deck.acct_confs, deck.kept = S.K.Book(f'{d}/sessions.db'), {}, {}, {}, {}
        kid = deck.book.add(title='Which page statistics to use', folder=d, kind='codex')
        other = deck.book.add(title='Another one', folder=d, kind='codex')
        deck.book.start('m1', kid)
        deck.book.start('m0', other)
        # (the window carries what it was started for; Codex's shared service, pid 900, carries what its first window was started for)
        envs = {4242: {'STURNUS_SESSION': kid, 'STURNUS_NEW': 'm1'}, 900: {'STURNUS_SESSION': other, 'STURNUS_NEW': 'm0'}}
        S.env_of = lambda pid, key: envs.get(pid, {}).get(key)
        now = time.time()
        window = S.Deck.window('codex', 4242, PANE, now - 60, d, thread, 'T-1')  # (as a collect makes it: no hook has named its thread)
        self.assertTrue(window['unknown'] and window['session'] == 'T-1')
        deck.bind([window], {4242: now - 60}, now)
        k = deck.book.get(kid)
        self.assertEqual((window['kept'], [(x['conv'], x['path'], x['how']) for x in k['segs']]), (kid, [('T-1', thread, 'new')]))
        self.assertEqual([(t['mux'], t['grp'], t['pane'], t['pid'], t['ended']) for t in k['terms']], [('zellij', 'work', '3', 4242, None)])
        self.assertNotEqual(k['state'], 'stopped')
        # its hooks report after all, from the shared service: the same session, the same terminal, and no other thread
        # of that service is taken for the session the service's own environment names
        named = session(id='codex:T-1', kind='codex', session='T-1', name='codex-1', pid=900, window_pid=4242, transcript=thread)
        stray = session(id='codex:T-2', kind='codex', session='T-2', name='codex-2', pid=900, loc=None)
        deck.bind([named, stray], {4242: now - 60, 900: now - 9000}, now + 5)
        k = deck.book.get(kid)
        self.assertEqual((named['kept'], len(k['segs']), len(k['terms'])), (kid, 1, 1))
        self.assertNotIn(stray['kept'], (kid, other))
        self.assertEqual(deck.book.get(other)['terms'], [])

    def test_a_window_with_no_conversation_yet_is_still_starting_and_one_with_a_conversation_is_up(self):
        card = {'id': 'new:m1', 'loc': PANE, 'unknown': True, 'starting': True}
        bare = S.Deck.window('codex', 4242, PANE, 10, '/r', None, None)
        self.assertFalse(S.came_up(PANE, [card, bare]))  # (before its first word: the card stays)
        self.assertTrue(S.came_up(PANE, [S.Deck.window('codex', 4242, PANE, 10, '/r', '/r/none.jsonl', 'T-1')]))  # (it shows a conversation: a session)
        self.assertTrue(S.came_up(PANE, [session(loc=PANE)]))  # (its hooks named it)
        self.assertFalse(S.came_up({**PANE, 'pane': '9'}, [session(loc=PANE)]))
        self.assertFalse(S.came_up(None, [session(loc=None)]))

    def test_a_shared_service_that_reports_to_another_mailbox_is_noticed(self):
        proc = lambda pid, *args: {'pid': pid, 'comm': 'codex', 'args': ['codex', *args], 'start': 100}
        ps = [proc(1, 'look into the app-server'), proc(2, 'resume', 'T-1'), proc(3, '-c', 'x=1', 'app-server', '--listen', 'unix://'), proc(4, 'app-server', 'daemon')]
        homes = {1: '/tmp/a-window', 2: '/tmp/a-window', 3: S.A.HOME, 4: S.A.HOME}
        S.env_of = lambda pid, key: homes.get(pid) if key == 'AMAIL_HOME' else None
        self.assertEqual(S.codex_elsewhere(ps), '')  # (windows are not asked; the service reports here)
        # each deck shows the windows of its own world: one whose environment names another mailbox is another instance's
        self.assertEqual([S.reports_here(p) for p in ps], [False, False, True, True])
        self.assertEqual(S.reports_here({'pid': 9, 'start': 100}), S.A.HOME == S.A.USUAL_HOME)  # (none named: the usual one)
        self.assertEqual(S.codex_silent(ps), {'why': 'hooks'})
        S._elsewhere.clear()
        homes[4] = '/tmp/st-trial/mail'
        self.assertEqual(S.codex_elsewhere(ps), '')  # (the desktop app's own service is not the one the windows share)
        homes[3] = '/tmp/st-trial/mail'
        S._elsewhere.clear()
        self.assertEqual(S.codex_elsewhere(ps), '/tmp/st-trial/mail')
        self.assertEqual(S.codex_silent(ps), {'why': 'elsewhere', 'home': '/tmp/st-trial/mail'})


class OwnSessions(unittest.TestCase):
    """What another program runs is no session of the person's; a folder of projects they begin to work in is a workspace."""

    def test_a_run_with_no_window_is_not_among_the_live_sessions(self):
        d = tempfile.mkdtemp(dir=TMP)
        entries = [('own-1', {'kind': 'interactive', 'entrypoint': 'cli'}), ('own-2', {'kind': 'interactive', 'entrypoint': 'claude-desktop'}),
                   ('own-3', {}),  # (an older Claude Code: it says neither)
                   ('run-1', {'kind': 'interactive', 'entrypoint': 'sdk-cli'}),  # (`claude -p`, written down as interactive)
                   ('run-2', {'kind': 'interactive', 'entrypoint': 'sdk-ts'}), ('run-3', {'kind': 'bg', 'entrypoint': 'cli'})]
        for i, (name, how) in enumerate(entries):
            with open(f'{d}/{i + 1}.json', 'w') as f:
                json.dump({'pid': os.getpid(), 'sessionId': f'c-{name}', 'cwd': d, 'name': name, 'status': 'busy', **how}, f)
        was, S.A.CLAUDE_SESSIONS = S.A.CLAUDE_SESSIONS, d
        try:
            self.assertEqual(sorted(x['name'] for x in S.A.claude_sessions()), ['own-1', 'own-2', 'own-3'])
            self.assertIsNone(S.A.name_of_session('claude', 'c-run-1'))  # (a run's hooks get no session's name for it)
        finally:
            S.A.CLAUDE_SESSIONS = was

    def test_records_made_of_such_runs_are_taken_out_and_no_other(self):
        d = tempfile.mkdtemp(dir=TMP)
        def first(name, entry):  # (a conversation's file, as far as its first line)
            with open(f'{d}/{name}.jsonl', 'w') as f:
                f.write(json.dumps({'type': 'user', 'entrypoint': entry, 'cwd': d, 'sessionId': f'c-{name}', 'timestamp': '2026-11-28T10:00:00.000Z',
                                    'message': {'role': 'user', 'content': 'hello'}}) + '\n')
            return f'{d}/{name}.jsonl'
        files = {'own': first('own', 'cli'), 'run': first('run', 'sdk-cli'), 'run-late': first('run-late', 'sdk-cli'), 'own-late': first('own-late', 'cli'),
                 'run-named': first('run-named', 'sdk-cli'), 'run-taken-up': first('run-taken-up', 'sdk-cli')}
        with open(files['run-taken-up'], 'a') as f:  # (a run the person went on with at a terminal later: theirs now)
            f.write(json.dumps({'type': 'user', 'entrypoint': 'cli', 'cwd': d, 'message': {'role': 'user', 'content': 'and now by hand'}}) + '\n')
        deck = type('D', (), {'subs_out': S.Deck.subs_out, 'kept_refresh': lambda self: None, 'note': lambda self, text, ok=True: self.notes.append(text)})()
        deck.book, deck.notes = S.K.Book(f'{d}/sessions.db'), []
        conv = lambda name, path='': {'kind': 'claude', 'conv': f'c-{name}', 'path': path, 'folder': d, 'began': 1_700_000_000, 'at': 1_700_000_400, 'title': '', 'name': f'work-{name}'}
        names = ['own', 'run', 'run-late', 'own-late', 'run-named', 'run-taken-up', 'bare', 'bare2', 'named', 'placed', 'pinned', 'said', 'open', 'started']
        deck.book.learn([conv(n, files[n] if n in ('own', 'run', 'run-named', 'run-taken-up') else '') for n in names])
        # (a window opened and shut with nothing said: Claude Code named its conversation's file and never wrote it. And
        # four that look like it but are not: one a summary gave a title, one that left a line of what it said, one
        # with words copied here, one the person started from the page: their files have gone since, or are to come)
        silent = ['silent', 'silent-titled', 'silent-noted', 'silent-said', 'silent-started']
        deck.book.learn([{**conv(n, f'{d}/never-written-{n}.jsonl'), 'title': 'Fixing the build' if n == 'silent-titled' else '',
                          'note': 'Done: the build is green' if n == 'silent-noted' else ''} for n in silent])
        ids = {k['name'].removeprefix('work-'): k['id'] for k in deck.book.all()}
        deck.book.say(ids['silent-said'], 1, f'{d}/never-written-silent-said.jsonl', 10, [{'who': 'user', 'text': 'hello', 'at': '2026-11-28T10:00:00.000Z'}])
        with deck.book.tx() as c:
            c.execute("UPDATE segs SET how = 'new' WHERE kept = ?", (ids['silent-started'],))
        deck.book.set(ids['named'], title='the one I called so')  # (the person's word on it: kept)
        deck.book.set(ids['run-named'], title='a run I gave a name')  # (even a run, once they named it)
        deck.book.set(ids['placed'], space=deck.book.space_add('elsewhere', [f'{d}/elsewhere']))  # (put in a workspace by hand: their word too)
        deck.book.set(ids['pinned'], pinned=True)
        deck.book.say(ids['said'], 1, f'{d}/gone.jsonl', 10, [{'who': 'user', 'text': 'hello', 'at': '2026-11-28T10:00:00.000Z'}])  # (a copy of what was said, its file gone since)
        with deck.book.tx() as c:
            c.execute("INSERT INTO terms (kept, n, mux, grp, pane, sock, origin, pid, pid_at, began) VALUES (?, 1, '', '', '', '', 'Python', 1, 1, 1)", (ids['open'],))  # (running now)
            c.execute("UPDATE segs SET how = 'new' WHERE kept = ?", (ids['started'],))  # (started for a session the person made, not yet spoken in)
            c.execute("INSERT INTO segs (kept, n, kind, conv, path, began, how) VALUES (?, 2, 'claude', 'c-bare2-again', '', 2, 'clear')", (ids['bare2'],))  # (the same run went on under a new id)
        was = S.transcript_of
        S.transcript_of = lambda s: files.get(str(s.get('session') or '').removeprefix('c-')) if str(s.get('session')).endswith('-late') else None  # (a file found on disk by its id)
        try:
            self.assertEqual(deck.subs_out(), 5)
            self.assertEqual(deck.subs_out(), 0)
        finally:
            S.transcript_of = was
        self.assertEqual(sorted(k['name'].removeprefix('work-') for k in deck.book.all()),
                         ['named', 'open', 'own', 'own-late', 'pinned', 'placed', 'run-named', 'run-taken-up', 'said',
                          'silent-noted', 'silent-said', 'silent-started', 'silent-titled', 'started'])
        self.assertEqual(len(deck.notes), 1)
        deck.book.learn([conv('bare'), conv('run', files['run']), conv('silent', f'{d}/never-written-silent.jsonl')])  # (taken out for good: not learned from disk again)
        self.assertEqual(len(deck.book.all()), 14)

    def test_a_folder_of_projects_a_session_begins_work_in_becomes_a_workspace(self):
        d = os.path.realpath(tempfile.mkdtemp(dir=TMP))
        for sub in ('learning/workspace/athene', 'plain/one', 'many/a/.git', 'many/b/.git', 'old/workspace/x', 'kids/workspace/y', 'solo/workspace/z', 'taken/workspace/t'):
            os.makedirs(f'{d}/{sub}')
        deck = type('D', (), {f: getattr(S.Deck, f) for f in ('new_spaces', 'space_off', 'space_act')})()
        deck.kept_refresh, deck.kept_words = (lambda: None), (lambda e: str(e))
        deck.note = lambda text, ok=True: deck.notes.append(text)
        deck.book, deck.projects, deck.notes, deck.unplaced = S.K.Book(f'{d}/sessions.db'), S.Projects({}), [], {}
        old = deck.book.space_add('old', [f'{d}/old/workspace'])
        deck.book.space_set(old, archived=True)
        row = lambda name, cwd, **kw: session(id=f'claude:{name}', name=name, cwd=f'{d}/{cwd}', **kw)
        rows = [row('a', 'learning/workspace/athene'), row('b', 'plain/one'), row('c', 'many/a'), row('d', 'old/workspace/x'),
                row('e', 'kids/workspace/y', parent='a'), row('f', 'solo/workspace/z', state='gone'), row('g', 'learning/workspace')]
        was, S.lasting = S.lasting, os.path.isdir  # (these folders are under a temporary one)
        try:
            self.assertFalse(was(f'{d}/learning/workspace'))  # (by itself, nothing under a temporary folder is a workspace)
            deck.new_spaces(rows, 1000)
            made = {sp['name']: sp for sp in deck.book.spaces() if sp['id'] != old}
            # (a folder called "workspace" under its own folder's name, and one holding two repositories; not a plain folder,
            # not one an archived workspace has, not for a session another started, nor for one that is gone)
            self.assertEqual({n: [p['path'] for p in sp['places']] for n, sp in made.items()}, {'learning': [f'{d}/learning/workspace'], 'many': [f'{d}/many']})
            self.assertEqual(made['learning']['id'], S.A.key_of('w', f'{d}/learning/workspace'))  # (the key the deck knows the folder by: its channel and tasks)
            self.assertEqual(len(deck.notes), 2)
            self.assertEqual(S.K.nearest(deck.book.spaces(), f'{d}/learning/workspace/athene'), made['learning']['id'])
            deck.new_spaces(rows, 1001)  # (looked at a moment ago: not again yet)
            deck.new_spaces(rows, 5000)
            self.assertEqual(len(deck.book.spaces()), 3)
            # the person deletes one: it is not made again while sessions still run there
            self.assertEqual(deck.space_act({'do': 'delete', 'id': made['learning']['id']}), (True, {'id': made['learning']['id']}))
            deck.new_spaces(rows, 9000)
            self.assertEqual(sorted(sp['name'] for sp in deck.book.spaces()), ['many', 'old'])
            # nor is a folder they took out of a workspace
            mine = deck.book.space_add('mine', [f'{d}/taken/workspace'])
            deck.space_act({'do': 'place_drop', 'id': mine, 'path': f'{d}/taken/workspace'})
            deck.new_spaces(rows + [row('h', 'taken/workspace/t')], 13000)
            self.assertEqual(sorted(sp['name'] for sp in deck.book.spaces()), ['many', 'mine', 'old'])
            self.assertEqual(len(deck.notes), 2)
        finally:
            S.lasting = was


class Voice(unittest.TestCase):
    """Speech to text by an OpenAI-compatible service of one's own. The stand-in answers as omlx 0.4.5 was measured to:
    its API under /v1, a plain 404 anywhere else, a key wanted, a 404 that names the models when the model is not one of its."""

    def serve(self, root='/v1'):
        seen = []

        class H(http.server.BaseHTTPRequestHandler):
            def log_message(self, *a):
                pass

            def say(self, code, obj):
                b = json.dumps(obj).encode()
                self.send_response(code)
                self.send_header('Content-Type', 'application/json')
                self.send_header('Content-Length', str(len(b)))
                self.end_headers()
                self.wfile.write(b)

            def answer(self):
                body = self.rfile.read(int(self.headers.get('Content-Length') or 0))
                seen.append(self.path)
                if not self.path.startswith(root + '/') or self.path not in (root + '/models', root + '/audio/transcriptions'):
                    return self.say(404, {'detail': 'Not Found'})
                if self.headers.get('Authorization') != 'Bearer good':
                    return self.say(401, {'error': {'message': 'API key required', 'type': 'authentication_error'}})
                if self.path.endswith('/models'):
                    return self.say(200, {'data': [{'id': 'Kokoro-82M-bf16'}, {'id': 'Qwen3-ASR-1.7B-bf16'}, {'id': 'whisper-large-v3-turbo'}]})
                model = re.search(rb'name="model"\r\n\r\n([^\r]*)', body).group(1).decode()
                if model != 'Qwen3-ASR-1.7B-bf16':
                    return self.say(404, {'error': {'message': f"Model '{model}' not found. Available: Qwen3-ASR-1.7B-bf16"}})
                self.say(200, {'text': 'heard ' + re.search(rb'filename="([^"]*)"', body).group(1).decode(), 'language': None})
            do_GET = do_POST = answer

        srv = http.server.ThreadingHTTPServer(('127.0.0.1', 0), H)
        threading.Thread(target=srv.serve_forever, daemon=True).start()
        self.addCleanup(lambda: (srv.shutdown(), srv.server_close()))
        S.VOICE_BASE.clear()
        return f'http://127.0.0.1:{srv.server_address[1]}', seen

    def test_the_server_s_own_address_works_as_well_as_the_api_s(self):
        at, seen = self.serve()
        v = lambda url, model='Qwen3-ASR-1.7B-bf16': {'provider': 'openai', 'model': model, 'url': url, 'lang': ''}
        # (the address as omlx shows it, with no /v1: found there, and the next call goes straight to it)
        self.assertEqual((S.transcribe(b'RIFF....', 'audio/wav', v(at), 'good'), seen), ('heard voice.wav', ['/audio/transcriptions', '/v1/audio/transcriptions']))
        self.assertEqual((S.transcribe(b'x', 'audio/webm;codecs=opus', v(at), 'good'), seen[2:]), ('heard voice.webm', ['/v1/audio/transcriptions']))
        self.assertEqual((S.voice_models(v(at), 'good'), seen[3:]), (['Qwen3-ASR-1.7B-bf16', 'whisper-large-v3-turbo'], ['/v1/models']))
        del seen[:]
        # (the API's own address, with or without a slash at its end: asked once, as before)
        self.assertEqual(([S.transcribe(b'x', 'audio/mp4', v(u), 'good') for u in (at + '/v1', at + '/v1/')], seen), (['heard voice.mp4'] * 2, ['/v1/audio/transcriptions'] * 2))
        # (what the service says is said as it said it: a model it has not, a key it wants)
        for model, key, want in (('whisper-1', 'good', "404: .*Model 'whisper-1' not found"), ('Qwen3-ASR-1.7B-bf16', 'wrong', '401: .*API key required')):
            S.VOICE_BASE.clear()
            with self.assertRaisesRegex(RuntimeError, want):
                S.transcribe(b'x', 'audio/wav', v(at, model), key)
        # (an address with nothing at it: both places that were asked are named, not a bare "Not Found")
        S.VOICE_BASE.clear()
        with self.assertRaises(RuntimeError) as e:
            S.transcribe(b'x', 'audio/wav', v(at + '/nowhere'), 'good')
        self.assertEqual((f'{at}/nowhere/audio/transcriptions' in str(e.exception), f'{at}/nowhere/v1/audio/transcriptions' in str(e.exception), S.VOICE_BASE), (True, True, {}))
        with self.assertRaisesRegex(RuntimeError, '^404: .*Not Found'):  # (an address that names its version is asked there only)
            S.transcribe(b'x', 'audio/wav', v(at + '/v2'), 'good')

    def test_a_service_at_the_address_itself_is_not_asked_elsewhere_and_one_that_moved_is_found_again(self):
        at, seen = self.serve(root='')
        v = {'provider': 'openai', 'model': 'Qwen3-ASR-1.7B-bf16', 'url': at, 'lang': 'zh'}
        self.assertEqual((S.transcribe(b'x', 'audio/ogg', v, 'good'), seen), ('heard voice.ogg', ['/audio/transcriptions']))
        S.VOICE_BASE[at] = at + '/v1'  # (remembered from before, and no longer so)
        self.assertEqual((S.transcribe(b'x', 'audio/ogg', v, 'good'), seen[1:], S.VOICE_BASE[at]), ('heard voice.ogg', ['/v1/audio/transcriptions', '/audio/transcriptions'], at))

    def test_the_test_in_settings_says_where_the_api_was_found(self):
        at, seen = self.serve()
        d = types.SimpleNamespace(cfg={'voice': {'on': True, 'provider': 'openai', 'model': 'Qwen3-ASR-1.7B-bf16', 'url': at, 'lang': ''}})
        body = lambda **kw: dict({'provider': 'openai', 'model': 'Qwen3-ASR-1.7B-bf16', 'url': at, 'on': True, 'key': 'good'}, **kw)
        ok, msg = S.Deck.act(d, 'voice_test', body())
        self.assertEqual((ok, f'接口在 {at}/v1' in msg, '调通了' in msg), (True, True, True), msg)
        ok, msg = S.Deck.act(d, 'voice_test', body(url=at + '/v1'))
        self.assertEqual((ok, '接口在' in msg), (True, False), msg)
        ok, msg = S.Deck.act(d, 'voice_test', body(model='whisper-1'))  # (a model it has not: the ones it has, though the address had no /v1)
        self.assertEqual((ok, msg['models']), (False, ['Qwen3-ASR-1.7B-bf16', 'whisper-large-v3-turbo']))
        self.assertEqual(d.cfg['voice']['url'], at)  # (a test keeps nothing: the address stays as the person typed it)


class Relay(unittest.TestCase):
    """A page of this machine or its network passed on by the deck to a browser on another device. Tailscale is a
    stand-in here: what would be asked of it is written down, and nothing of it is run. Everything else is real, on
    this machine's own loopback."""

    HOST = 'box.example-net.ts.net'

    def setUp(self):
        self.dir = tempfile.mkdtemp(prefix='sturnus-relay-')
        self.addCleanup(shutil.rmtree, self.dir, True)
        self.old = (S.run, S.tailscale, S.tailnet_self, S.RELAYS, S.DRY, dict(S._serve), S._tailnet.get('ips'), S.THROUGH_WAIT, getattr(S, 'ACCESS_', None))
        self.asked, self.refuse, self.dumb = [], '', False
        # (as Tailscale says it: three ways the person set up themselves, and a forward that is no page)
        self.cfg = {'TCP': {'3080': {'HTTPS': True}, '443': {'HTTPS': True}, '5197': {'TCPForward': '127.0.0.1:5197'}, '7443': {'HTTPS': True}},
                    'Web': {f'{self.HOST}:3080': {'Handlers': {'/': {'Proxy': 'http://127.0.0.1:3080'}}}, f'{self.HOST}:443': {'Handlers': {'/': {'Proxy': 'http://127.0.0.1:8000'}}},
                            f'{self.HOST}:7443': {'Handlers': {'/': {'Proxy': 'http://127.0.0.1:7788'}}}}}

        def run(argv, timeout=10, **kw):
            self.assertEqual(argv[:2], ['ts', 'serve'])
            if argv[2:] == ['status', '--json']:
                return subprocess.CompletedProcess(argv, 1, '', 'no answer') if self.dumb else subprocess.CompletedProcess(argv, 0, json.dumps(self.cfg), '')
            self.asked.append(argv[2:])
            if self.refuse:
                return subprocess.CompletedProcess(argv, 1, '', self.refuse)
            q = argv[-2].split('=')[1]
            if argv[-1] == 'off':
                self.cfg['TCP'].pop(q, None), self.cfg['Web'].pop(f'{self.HOST}:{q}', None)
            else:
                self.cfg['TCP'][q] = {'HTTPS': True}
                self.cfg['Web'][f'{self.HOST}:{q}'] = {'Handlers': {'/': {'Proxy': argv[-1]}}}
            return subprocess.CompletedProcess(argv, 0, '', '')
        S.run, S.tailscale, S.tailnet_self, S.RELAYS, S.DRY = run, (lambda: ['ts']), (lambda: (self.HOST, 'me@example.invalid')), f'{self.dir}/relays.json', False
        S._serve.update(at=0, cfg=None), S._near.clear()
        S._tailnet['ips'] = []
        S.ACCESS_ = types.SimpleNamespace(check=lambda sid: sid == 'good')

    def tearDown(self):
        S.run, S.tailscale, S.tailnet_self, S.RELAYS, S.DRY, serve, S._tailnet['ips'], S.THROUGH_WAIT, S.ACCESS_ = self.old
        S._serve.clear(), S._serve.update(serve), S._near.clear()

    def deck(self, **cfg):
        d = types.SimpleNamespace(cfg={'port': 7788, 'tailnet': True, **cfg}, relay_lock=threading.RLock(), throughs={})
        for name in ('web_way', 'web_relay', 'through_keep', 'through_open', 'through_close', 'origin_of', 'is_deck', 'ports_taken'):
            setattr(d, name, types.MethodType(getattr(S.Deck, name), d))
        self.addCleanup(lambda: [d.through_close(k) for k in list(d.throughs)])
        return d

    def test_which_pages_are_of_here_and_what_tailscale_hands_on_is_read_as_it_says_it(self):
        ways, used = S.serve_ways(self.cfg)
        self.assertEqual((ways, used), ({3080: 3080, 8000: 443, 7788: 7443}, {3080, 443, 5197, 7443}))
        # (only the whole of a plain http service on the loopback, over https, is a way to it; whatever else is said is no way, and breaks nothing)
        odd = {'TCP': {'1': {'HTTPS': True}, '2': {'HTTPS': True}, '3': {}, '4': {'HTTPS': True}, '5': {'HTTPS': True}, 'x': {'HTTPS': True}, '6': 7, '٣': {'HTTPS': True}},
               'Web': {'h:1': {'Handlers': {'/api': {'Proxy': 'http://127.0.0.1:1001'}}}, 'h:2': {'Handlers': {'/': {'Proxy': 'https+insecure://127.0.0.1:1002'}}}, 'h:3': {'Handlers': {'/': {'Proxy': 'http://127.0.0.1:1003'}}},
                       'h:4': {'Handlers': {'/': {'Proxy': 'http://10.0.0.5:1004'}}}, 'h:5': {'Handlers': {'/': {'Proxy': 'http://localhost:1005/'}}}, 'h:x': {'Handlers': {'/': {'Proxy': 'http://127.0.0.1:1006'}}}, 'h:6': 'no', 'none': None, 'h:7': {'Handlers': ['/']},
                       'h:٣': {'Handlers': {'/': {'Proxy': 'http://127.0.0.1:1007'}}}}}
        self.assertEqual(S.serve_ways(odd), ({1005: 5}, {1, 2, 3, 4, 5, 6}))
        self.assertEqual([S.serve_ways(x) for x in ({}, None, {'TCP': 7, 'Web': []}, {'Web': {'h:9': {'Handlers': {'/': {'Proxy': 'http://[::1]:9000'}}}}, 'TCP': {'9': {'HTTPS': True}}})], [({}, set()), ({}, set()), ({}, set()), ({9000: 9}, {9})])
        # (Tailscale not there, not answering, or answering what is no answer: nothing is known, which is not "nothing is handed on")
        self.assertEqual(S.serve_config(True), self.cfg)
        self.dumb = True
        self.assertIsNone(S.serve_config(True))
        self.dumb, S.tailscale = False, (lambda: None)
        self.assertIsNone(S.serve_config(True))
        # (a page of here: http or https, of this machine's loopback or of the network it stands in; what is out on the web is not)
        self.assertEqual([S.way_to(u) for u in ('http://127.0.0.1:8790/x?y=1', 'http://localhost:3000', 'http://LOCALHOST/', 'https://127.0.0.1:8443/', 'http://[::1]:5173/', 'https://app.localhost/', 'http://192.168.1.5:3000/', 'https://10.2.3.4/', 'http://100.64.3.2:8790/',
                                               'http://169.254.7.7/', 'http://[fd00::7]:81/')],
                         [('http', '127.0.0.1', 8790), ('http', 'localhost', 3000), ('http', 'localhost', 80), ('https', '127.0.0.1', 8443), ('http', '[::1]', 5173), ('https', 'app.localhost', 443), ('http', '192.168.1.5', 3000), ('https', '10.2.3.4', 443),
                          ('http', '100.64.3.2', 8790), ('http', '169.254.7.7', 80), ('http', '[fd00::7]', 81)])
        self.assertEqual([S.way_to(u) for u in ('http://8.8.8.8/', 'https://[2001:4860:4860::8888]/', 'http://[::ffff:8.8.8.8]/', 'http://u:p@127.0.0.1:1/', 'ftp://127.0.0.1/', 'javascript:alert(1)', 'http://2130706433/', 'http://127.1/', 'http://0x7f.1/', '', None, 7)], [None] * 12)
        # (a name: where it is at is looked up, and it is of here only when all of that is)
        looked = []
        at = {'nas.home.example': ['192.168.1.9'], 'both.example': ['192.168.1.9', '93.184.216.34'], 'www.example.com': ['93.184.216.34'], 'six.home.example': ['fd00::9']}
        def lookup(host, port, **kw):
            looked.append(host)
            if host not in at:
                raise socket.gaierror('no such name')
            return [(socket.AF_INET6 if ':' in a else socket.AF_INET, socket.SOCK_STREAM, 6, '', (a, port)) for a in at[host]]
        with unittest.mock.patch.object(S.socket, 'getaddrinfo', lookup):
            self.assertEqual([S.way_to(f'http://{h}:8080/') for h in ('nas.home.example', 'both.example', 'www.example.com', 'six.home.example', 'nowhere.example', 'nas.home.example')],
                             [('http', 'nas.home.example', 8080), None, None, ('http', 'six.home.example', 8080), None, ('http', 'nas.home.example', 8080)])
            self.assertEqual((looked.count('nas.home.example'), S.near_addrs('both.example', 80), S.near_addrs('nas.home.example', 80), S.near_addrs('localhost', 80), S.near_addrs('8.8.8.8', 80), S.near_addrs('[::1]', 80)),
                             (1, [], [(socket.AF_INET, '192.168.1.9')], [(socket.AF_INET, '127.0.0.1'), (socket.AF_INET6, '::1')], [], [(socket.AF_INET6, '::1')]))
        # (what was kept of the pages passed on is anybody's to write who runs as this user: only what is such a page, by a port that can be one, a dozen at most)
        good = {'http://127.0.0.1:8790': {'q': 28790, 'front': 8790, 'made': 5.0}, 'https://nas.home.example:8443': {'q': 28443, 'front': 0, 'made': 6}}
        bad = {'ftp://127.0.0.1:21': {'q': 20021}, 'http://127.0.0.1': {'q': 20080}, 'http://127.0.0.1:99999': {'q': 29999}, 'http://127.0.0.1:0': {'q': 20000}, 'http://127.0.0.1:81': {'q': 81}, 'http://127.0.0.1:82': {'q': '20082'}, 'http://127.0.0.1:83': {'q': True},
               'http://127.0.0.1:84': 'x', 'http://127.0.0.1:٣': {'q': 20003}, 'http://EVIL host:85': {'q': 20085}, 'http://127.0.0.1:86': {'q': 20086, 'front': -1}, 'http://127.0.0.1:87/x': {'q': 20087}, '8790': {'q': 28790}}
        with open(S.RELAYS, 'w') as f:
            json.dump({**bad, **good}, f)
        self.assertEqual(S.relays_read(), {'http://127.0.0.1:8790': {'q': 28790, 'front': 8790, 'made': 5.0, 'to': ('http', '127.0.0.1', 8790)}, 'https://nas.home.example:8443': {'q': 28443, 'front': 0, 'made': 6, 'to': ('https', 'nas.home.example', 8443)}})
        with open(S.RELAYS, 'w') as f:
            json.dump({f'http://127.0.0.1:{3000 + i}': {'q': 23000 + i} for i in range(40)}, f)
        self.assertEqual(len(S.relays_read()), S.RELAYS_MAX)
        for junk in ('[1, 2]', '"x"', 'not json', '[' * 100000, json.dumps({'http://127.0.0.1:1': {'q': 20001}, 'pad': 'x' * 70000})):
            with open(S.RELAYS, 'w') as f:
                f.write(junk)
            self.assertEqual(S.relays_read(), {}, junk[:20])
        os.remove(S.RELAYS)
        self.assertEqual(S.relays_read(), {})

    def test_a_page_is_passed_on_by_the_deck_itself_and_tailscale_is_asked_only_for_https(self):
        d, box, name, key = self.deck(), 'http://box:7788', f'https://{self.HOST}:7443', 'http://127.0.0.1:8790'
        way, relay = d.web_way, d.web_relay
        S._tailnet['ips'] = ['127.0.0.1']  # (the tailnet address, for the test: one this machine can listen on)
        # (no page of here, or the deck itself: nothing to say, whoever asks)
        self.assertEqual([way(u, box) for u in ('https://example.com/', 'http://8.8.8.8:3000/', 'http://127.0.0.1:7788/', f'https://{self.HOST}:7443/x', 'nonsense', '')], [{}] * 6)
        S._tailnet['name'] = self.HOST
        self.addCleanup(S._tailnet.pop, 'name', None)
        self.assertEqual([d.is_deck(u) for u in (f'https://{self.HOST}:7443/', f'https://{self.HOST}/', 'http://box:7788/', 'http://127.0.0.9:7788/', 'http://localhost:7443/', 'http://127.0.0.1:8790/', 'http://192.168.1.5:7788/', f'https://{self.HOST}:8790/')], [True] * 5 + [False] * 3)
        # (reached by a name the deck listens under, by plain http: it can be passed on. By https, a way the person set up themselves straight to a page of the loopback is used as it is)
        self.assertEqual((way('http://127.0.0.1:8790/', box), way('https://192.168.1.5:8443/', box), way('http://127.0.0.1:3080/a/b?c=1#d', name), way('http://127.0.0.1:8790/', name), way('http://192.168.1.5:3080/', name)),
                         ({'relay': 'can'}, {'relay': 'can'}, {'through': f'https://{self.HOST}:3080/a/b?c=1#d', 'mine': False}, {'relay': 'can'}, {'relay': 'can'}))
        # (the deck's address as the browser has it is taken only as what it is: by a name the deck is reached by, and nothing more to it)
        self.assertEqual([way('http://127.0.0.1:8790/', o) for o in ('http://elsewhere.example:7788', 'https://elsewhere.example', 'https://box:7443', f'https://{self.HOST}.:7443', f'https://x@{self.HOST}:7443', f'https://{self.HOST}:bad', f'https://{self.HOST}:7443/path',
                                                                    f'https://{self.HOST}:7443/?q=1', 'ftp://127.0.0.1', 'http://[::1]:7788', 'http://100.64.0.9:7788', '', 'nonsense', 'http://[::1', None, 7)] + [relay('http://127.0.0.1:8790/', True, 'https://elsewhere.example')[0], d.throughs, self.asked],
                         [{'relay': 'no'}] * 16 + [False, {}, []])
        self.assertEqual([way('http://127.0.0.1:8790/', o) for o in (f'HTTPS://{self.HOST.upper()}:7443', 'HTTP://BOX:7788', f'http://{self.HOST}:7788', 'http://127.0.0.1:7788', 'http://localhost:7788')], [{'relay': 'can'}] * 5)
        # (passed on: one port more of the deck's own, listened on; nothing is asked of Tailscale for a browser that came by http)
        ok, r = relay('http://127.0.0.1:8790/console?x=1', True, box)
        q = d.throughs[key]['q']
        self.assertEqual((ok, r, q >= 20000, q % 10000, list(d.throughs[key]['servers']), self.asked, S.relays_read()[key]['q']), (True, {'msg': '', 'through': f'http://box:{q}/console?x=1', 'mine': True}, True, 8790, ['127.0.0.1'], [], q))
        self.assertEqual((relay('http://127.0.0.1:8790/other', True, box)[1]['through'], len(d.throughs), way('http://127.0.0.1:8790/', 'http://127.0.0.1:7788')), (f'http://box:{q}/other', 1, {'through': f'http://127.0.0.1:{q}/', 'mine': True}))
        with socket.create_connection(('127.0.0.1', q), timeout=2):  # (it listens)
            pass
        # (the same port by another name of the machine is another page: `localhost` may be where 127.0.0.1 is not)
        self.assertEqual((relay('http://localhost:8790/', True, box)[0], sorted(d.throughs), d.throughs['http://localhost:8790']['q'] != q), (True, ['http://127.0.0.1:8790', 'http://localhost:8790'], True))
        d.through_close('http://localhost:8790')
        # (where the deck could not listen on the address the browser came by, it says so, and gives no address that leads nowhere)
        S._tailnet['ips'] = ['127.0.0.1', '100.64.0.9']
        self.assertEqual((way('http://127.0.0.1:8790/', 'http://100.64.0.9:7788'), relay('http://127.0.0.1:8790/', True, 'http://100.64.0.9:7788')[0], key in d.throughs, relay('http://127.0.0.1:4100/', True, 'http://100.64.0.9:7788')[0], 'http://127.0.0.1:4100' in d.throughs),
                         ({'relay': 'can'}, False, True, False, False))
        S._tailnet['ips'] = ['127.0.0.1']
        # (the same page for a browser that came by https: Tailscale is asked to stand in front of that one port, by the page's own number where it is free)
        self.assertEqual(way('http://127.0.0.1:8790/', name), {'relay': 'can'})
        ok, r = relay('http://127.0.0.1:8790/console', True, f'HTTPS://{self.HOST.upper()}:7443')
        self.assertEqual((ok, r, self.asked, d.throughs[key]['front'], S.relays_read()[key]['front']), (True, {'msg': '', 'through': f'https://{self.HOST}:8790/console', 'mine': True}, [['--bg', '--https=8790', f'http://127.0.0.1:{q}']], 8790, 8790))
        self.assertEqual((relay('http://127.0.0.1:8790/', True, name)[0], len(self.asked), way('http://127.0.0.1:8790/', box)['through']), (True, 1, f'http://box:{q}/'))  # (there already: nothing asked again; and still there by http)
        # (a page whose own number Tailscale has in use, or a small one: another number in front. A page of the network, by https: the same)
        self.cfg['TCP']['22090'] = {'TCPForward': '127.0.0.1:1'}
        self.assertEqual([relay(u, True, name)[1]['through'] for u in ('http://localhost:22090/', 'http://127.0.0.1:80/', 'https://192.168.1.5:8443/admin')], [f'https://{self.HOST}:52090/', f'https://{self.HOST}:50080/', f'https://{self.HOST}:8443/admin'])
        self.assertEqual([a[-1] for a in self.asked[1:]], [f"http://127.0.0.1:{d.throughs[k]['q']}" for k in ('http://localhost:22090', 'http://127.0.0.1:80', 'https://192.168.1.5:8443')])
        # (… and never a number that is the deck's own, or one a page is passed on by: a page elsewhere may well have the deck's)
        other = d.throughs['http://127.0.0.1:80']['q']
        self.assertEqual([relay(u, True, name)[1]['through'] for u in ('http://192.168.1.5:7788/', 'http://192.168.1.5:7443/', f'http://192.168.1.6:{other}/')], [f'https://{self.HOST}:57788/', f'https://{self.HOST}:57443/', f'https://{self.HOST}:{40000 + other % 10000}/'])  # (the last: its own number is a page's passing-on port, and the next is that page's front)
        for u in ('http://192.168.1.5:7788/', 'http://192.168.1.5:7443/', f'http://192.168.1.6:{other}/', 'https://192.168.1.5:8443/'):
            self.assertEqual(relay(u, False, name), (True, ''))
        # (two at once ask for the same page: one front, not two)
        del self.asked[:]
        got = []
        ts = [threading.Thread(target=lambda: got.append(relay('http://127.0.0.1:8723/', True, name))) for _ in range(2)]
        [t.start() for t in ts], [t.join(10) for t in ts]
        self.assertEqual(([g[0] for g in got], len({g[1]['through'] for g in got}), self.asked), ([True, True], 1, [['--bg', '--https=8723', f"http://127.0.0.1:{d.throughs['http://127.0.0.1:8723']['q']}"]]))
        # (Tailscale says no: said as it says it, with what to do about it; what was begun for it is undone)
        self.refuse = 'Access denied: serve config denied'
        ok, why = relay('http://127.0.0.1:4000/', True, name)
        self.assertEqual((ok, 'denied' in why, '--operator' in why, 'http://127.0.0.1:4000' in d.throughs, 'http://127.0.0.1:4000' in S.relays_read()), (False, True, True, False, False))
        self.refuse = ''
        # (Tailscale cannot be asked what it hands on: nothing of its is taken for free, and nothing is asked of it)
        del self.asked[:]
        self.dumb = True
        self.assertEqual((relay('http://127.0.0.1:5197/', True, name)[0], self.asked, 'http://127.0.0.1:5197' in d.throughs), (False, [], False))
        # (… and nothing is said to be stopped that may still be there)
        self.assertEqual((relay('http://127.0.0.1:8790/', False, name)[0], key in d.throughs, d.throughs[key]['front']), (False, True, 8790))
        self.dumb, self.refuse = False, 'cannot'
        self.assertEqual((relay('http://127.0.0.1:8790/', False, name)[0], key in d.throughs, self.asked), (False, True, [['--https=8790', 'off']]))
        self.refuse = ''
        # (no longer passed on: the deck stops listening, and takes away what it asked of Tailscale; what the person set up, or made their own since, is theirs)
        del self.asked[:]
        self.cfg['Web'][f'{self.HOST}:50080']['Handlers']['/']['Proxy'] = 'http://127.0.0.1:9999'  # (the person pointed this one elsewhere)
        self.assertEqual((relay('http://127.0.0.1:8790/', False, name), relay('http://127.0.0.1:80/', False, name), relay('http://127.0.0.1:3080/', False, name), relay('http://127.0.0.1:9999/', False, box), self.asked, key in d.throughs, 'http://127.0.0.1:80' in d.throughs,
                          '50080' in self.cfg['TCP'], way('http://127.0.0.1:3080/', name)['mine']), ((True, ''), (True, ''), (True, ''), (True, ''), [['--https=8790', 'off']], False, False, True, False))
        for _ in range(50):
            try:
                socket.create_connection(('127.0.0.1', q), timeout=.2).close()
                time.sleep(.05)
            except OSError:
                break
        else:
            self.fail('it still listens')
        # (it cannot be kept: passed on all the same while the deck runs, and stopped all the same)
        with unittest.mock.patch.object(S, 'relays_write', side_effect=OSError('disk')):
            self.assertEqual((relay('http://127.0.0.1:4200/', True, box)[0], relay('http://127.0.0.1:4200/', False, box), 'http://127.0.0.1:4200' in d.throughs), (True, (True, ''), False))
        # (a dozen at most: one more, and the one longest unused makes way, with what Tailscale stood in front of it; when Tailscale cannot be asked to take that away, nothing makes way)
        for i in range(S.RELAYS_MAX - len(d.throughs)):
            self.assertTrue(relay(f'http://127.0.0.1:{5000 + i}/', True, box)[0])
        for i, t in enumerate(d.throughs.values()):
            t['at'] = 1000 + i
        fronted = [k for k, t in d.throughs.items() if t['front']]
        d.throughs[fronted[0]]['at'] = 1  # (the longest unused: one with a front)
        del self.asked[:]
        self.dumb = True
        self.assertEqual((relay('http://127.0.0.1:6000/', True, box)[0], len(d.throughs), fronted[0] in d.throughs, self.asked), (False, S.RELAYS_MAX, True, []))
        self.dumb = False
        gone = d.throughs[fronted[0]]['front']
        self.assertEqual((relay('http://127.0.0.1:6000/', True, box)[0], len(d.throughs), fronted[0] in d.throughs, 'http://127.0.0.1:6000' in d.throughs, self.asked), (True, S.RELAYS_MAX, False, True, [[f'--https={gone}', 'off']]))
        # (kept: a deck started again passes the same pages on by the same ports; the deck removed: what it asked of Tailscale is taken away, none of the person's)
        self.assertEqual({k: v['q'] for k, v in S.relays_read().items()}, {k: v['q'] for k, v in d.throughs.items()})
        fronts = sorted(v['front'] for v in d.throughs.values() if v['front'])
        del self.asked[:]
        S.relays_off()
        self.assertEqual((sorted(int(a[0].split('=')[1]) for a in self.asked), all(a[1] == 'off' for a in self.asked), S.relays_read(), sorted(self.cfg['TCP'])), (fronts, True, {}, ['22090', '3080', '443', '50080', '5197', '7443']))
        # (a port another program has by now is not taken from under it, by whatever name of the machine it listens)
        theirs = socket.socket()
        theirs.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
        theirs.bind(('0.0.0.0', 0)), theirs.listen(4)
        self.addCleanup(theirs.close)
        late = self.deck()
        late.throughs = {'http://127.0.0.1:8790': {'q': theirs.getsockname()[1], 'to': ('http', '127.0.0.1', 8790), 'front': 0, 'made': 1, 'at': 1, 'servers': {}, 'slots': threading.BoundedSemaphore(2), 'live': set()}}
        late.through_keep()
        self.assertEqual((late.throughs['http://127.0.0.1:8790']['servers'], late.web_way('http://127.0.0.1:8790/', 'http://127.0.0.1:7788')), ({}, {'relay': 'can'}))

    def test_a_page_that_lets_the_deck_show_it_lets_this_deck_by_whichever_address_a_browser_has_for_it(self):
        S._tailnet['name'], S._tailnet['ips'] = self.HOST, ['100.64.0.9']
        self.addCleanup(S._tailnet.pop, 'name', None)
        owns = S.deck_origins(7788, 7443)
        self.assertEqual(owns, ['http://127.0.0.1:7788', 'http://localhost:7788', f'http://{self.HOST}:7788', 'http://box:7788', 'http://100.64.0.9:7788', f'https://{self.HOST}:7443'])
        now, page = f'https://{self.HOST}:7443', 'http://127.0.0.1:22090'
        passed = lambda v: S.frame_passed(v, owns, page, now)
        # (it names the deck by an address of the deck's own, and not by the one this browser has: that one is added. Nothing else of what it says is touched)
        mine = 'frame-ancestors http://127.0.0.1:7788 http://localhost:7788'
        self.assertEqual((passed(mine), passed(f"default-src 'self'; {mine}; img-src *"), passed(f"script-src 'none', {mine} ;report-uri /r")),
                         (f'{mine} {now}', f"default-src 'self'; {mine} {now}; img-src *", f"script-src 'none', {mine} {now};report-uri /r"))
        # (it lets this browser's address in already, lets nobody in, only itself, or somebody who is not the deck: as it says)
        for v in (f'frame-ancestors {now}', 'frame-ancestors *', "frame-ancestors 'none'", "frame-ancestors 'self'", 'frame-ancestors https://other.example http://127.0.0.1:9999', "default-src 'self'", 'frame-ancestors', '',
                  f"frame-ancestors 'none', {mine}".split(',')[0]):
            self.assertEqual(passed(v), v, v)
        self.assertEqual(passed(f"frame-ancestors 'none', {mine}"), f"frame-ancestors 'none', {mine} {now}")  # (two policies: each is its own, and the one that lets nobody in still does)
        self.assertEqual(S.frame_passed(mine, owns, page, 'https://evil.example'), f'{mine} https://evil.example')  # (NOW is the deck's own word for itself, never what a browser says: see deck_now)
        # (the probe says both: whether it lets the address asked from in, and, for a page the deck may pass on, whether it lets the deck in by any of its addresses)
        port, got, go = self.page()
        q = lambda v: urllib.parse.quote(v, safe='')
        url = lambda v: f'http://127.0.0.1:{port}/framed/{q(v)}'
        self.assertEqual([(lambda r: (r['ok'], r.get('why'), r.get('own')))(S.web_probe(url(v), o, owns=w)) for v, o, w in ((mine, now, owns), (mine, 'http://127.0.0.1:7788', owns), (mine, now, ()), ("frame-ancestors 'none'", now, owns),
                                                                                                                         ('frame-ancestors https://other.example', now, owns), (f'frame-ancestors {now}', now, owns))],
                         [(False, 'framing', True), (True, '', None), (False, 'framing', None), (False, 'framing', None), (False, 'framing', None), (True, '', None)])
        # (… and what is passed on says it in the address the browser has for the deck: by https through tailscale serve, by plain http to a name of the machine; with what else the page says left as it is)
        t = self.through(('http', '127.0.0.1', port), deck=(7788, 7443))
        via = {'Cookie': 'deck=good', 'X-Forwarded-For': '100.64.0.7', 'X-Forwarded-Host': f'{self.HOST}:22090', 'X-Forwarded-Proto': 'https', 'Tailscale-User-Login': 'me@example.invalid'}
        def csp(path, headers, host):
            c = http.client.HTTPConnection('127.0.0.1', t, timeout=5)
            c.request('GET', path, headers={'Host': host, **headers})
            r = c.getresponse()
            r.read()
            c.close()
            return r.msg.get_all('Content-Security-Policy'), r.getheader('X-Frame-Options')
        self.assertEqual(csp(f'/framed/{q(mine)}', via, f'{self.HOST}:22090'), ([f'{mine} {now}', "default-src 'self'"], 'DENY'))
        self.assertEqual(csp(f'/framed/{q(mine)}', {'Cookie': 'deck=good'}, f'127.0.0.1:{t}')[0], [mine, "default-src 'self'"])  # (asked by the address it names already)
        self.assertEqual(csp(f'/framed/{q(mine)}', {'Cookie': 'deck=good'}, f'localhost:{t}')[0], [mine, "default-src 'self'"])
        only = 'frame-ancestors http://127.0.0.1:7788'
        self.assertEqual(csp(f'/framed/{q(only)}', {'Cookie': 'deck=good'}, f'localhost:{t}')[0], [f'{only} http://localhost:7788', "default-src 'self'"])
        self.assertEqual(csp(f"/framed/{q('frame-ancestors https://other.example')}", via, f'{self.HOST}:22090')[0], ['frame-ancestors https://other.example', "default-src 'self'"])  # (it does not let the deck in: it is not made to)

    def test_what_is_under_way_ends_with_the_passing_on(self):
        port, got, go = self.page()
        self.addCleanup(go.set)
        d, me, url = self.deck(), 'http://127.0.0.1:7788', f'http://127.0.0.1:{port}/stream'
        ok, r = d.web_relay(url, True, me)
        key = f'http://127.0.0.1:{port}'
        q = d.throughs[key]['q']
        d.throughs[key]['at'] = 0
        c = socket.create_connection(('127.0.0.1', q), timeout=5)
        c.sendall(f'GET /stream HTTP/1.1\r\nHost: 127.0.0.1:{q}\r\nCookie: deck=good\r\n\r\n'.encode())
        first = b''
        while b'data: one' not in first:
            first += c.recv(4096)
        self.assertEqual((ok, len(d.throughs[key]['live']), time.time() - d.throughs[key]['at'] < 5), (True, 2, True))  # (… and its use is noted: the one longest unused is the one that makes way)
        began = time.time()
        self.assertEqual(d.web_relay(url, False, me), (True, ''))
        rest = b''
        try:
            while True:
                piece = c.recv(4096)
                if not piece:
                    break
                rest += piece
        except OSError:
            pass
        c.close()
        self.assertEqual((rest, time.time() - began < 3), (b'', True))  # (ended at once: the page was not waited for)

    def test_a_deck_to_try_things_on_passes_on_only_on_its_own_machine_and_asks_nothing_of_tailscale(self):
        S.DRY = True
        d, name, key = self.deck(port=7821, tailnet=False), f'https://{self.HOST}:7443', 'http://127.0.0.1:8790'
        self.assertEqual([d.web_way('http://127.0.0.1:3080/', o) for o in (name, 'http://box:7821', 'http://127.0.0.1:7821')] + [d.web_relay('http://127.0.0.1:8790/', True, name)[0], d.web_relay('http://127.0.0.1:8790/', True, 'http://box:7821')[0], d.throughs],
                         [{'relay': 'no'}, {'relay': 'no'}, {'relay': 'can'}, False, False, {}])
        ok, r = d.web_relay('http://127.0.0.1:8790/', True, 'http://127.0.0.1:7821')
        q = d.throughs[key]['q']
        self.assertEqual((ok, r['through'], list(d.throughs[key]['servers']), d.web_relay('http://127.0.0.1:8790/', False, 'http://127.0.0.1:7821'), self.asked), (True, f'http://127.0.0.1:{q}/', ['127.0.0.1'], (True, ''), []))

    def page(self, tls=None):
        """What a page of this machine does, standing in for one: it says what it was asked, keeps an answer open, sends
        elsewhere, and talks over a socket of its own. (Its port, what it got, the word to go on.)"""
        got, go = [], threading.Event()
        srv = socket.socket()
        srv.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
        srv.bind(('127.0.0.1', 0)), srv.listen(16)
        port = srv.getsockname()[1]

        def one(c):
            try:
                if tls:
                    c = tls.wrap_socket(c, server_side=True)
                f, head = c.makefile('rb'), []
                while True:
                    line = f.readline().decode('latin-1').rstrip('\r\n')
                    if not line:
                        break
                    head.append(line)
                if not head or len(head[0].split(' ')) < 3:
                    return
                hs = {}
                for k, _, v in (h.partition(':') for h in head[1:]):
                    hs.setdefault(k.strip().lower(), []).append(v.strip())
                hs = {k: v[0] if len(v) == 1 else v for k, v in hs.items()}
                body = f.read(int(hs['content-length'])) if hs.get('content-length') else b''
                if hs.get('transfer-encoding') == 'chunked':
                    while True:
                        size = int(f.readline().strip(), 16)
                        body += f.read(size)
                        f.readline()
                        if not size:
                            break
                got.append((head[0], hs, body))
                path = head[0].split(' ')[1]
                say = lambda status, more, data=b'': c.sendall((f'HTTP/1.1 {status}\r\n' + ''.join(f'{h}\r\n' for h in more) + '\r\n').encode() + data)
                if path.startswith('/stream'):
                    say('200 OK', ['Content-Type: text/event-stream', 'Connection: keep-alive'], b'data: one\n\n')
                    go.wait(5)
                    c.sendall(b'data: two\n\n')
                elif path == '/away':
                    say('302 Found', [f'Location: http{"s" if tls else ""}://127.0.0.1:{port}/next?a=1', 'Content-Length: 0'])
                elif path == '/out':
                    say('302 Found', ['Location: https://example.com/x', 'Set-Cookie: deck=stolen; Path=/', 'Set-Cookie: DECK = also; Path=/', 'Set-Cookie: app=1; Path=/', 'Content-Length: 0'])
                elif path == '/early':
                    say('103 Early Hints', ['Link: </app.js>; rel=preload'])
                    say('200 OK', ['Content-Length: 2', 'Connection: keep-alive', 'Set-Cookie: deck=late'], b'ok')
                    time.sleep(.5)
                elif path == '/big':
                    say('200 OK', ['X-Pad: ' + 'p' * 70000, 'Content-Length: 3', 'Set-Cookie: deck=behind'], b'big')
                elif path == '/huge':
                    say('200 OK', ['X-Pad: ' + 'p' * 300000, 'Set-Cookie: deck=huge', 'Content-Length: 4'], b'huge')
                elif path == '/lf':
                    c.sendall(b'HTTP/1.1 302 Found\nSet-Cookie: deck=lf; Path=/\nSet-Cookie: =deck=nameless\nSet-Cookie: Deck; Path=/\nSet-Cookie: app=2\nLocation: http://127.0.0.1:%d/lf2\nContent-Length: 0\n\n' % port)
                elif path == '/trunc':
                    c.sendall(b'HTTP/1.1 200 OK\r\nSet-Cookie: deck=cut; Path=/\r\n')
                elif path.startswith('/framed'):
                    say('200 OK', [f'Content-Security-Policy: {urllib.parse.unquote(path[8:])}', "Content-Security-Policy: default-src 'self'", 'X-Frame-Options: DENY', 'Content-Length: 2'], b'ok')
                elif path == '/silent':
                    go.wait(5)
                elif path == '/ws':
                    say('101 Switching Protocols', ['Upgrade: websocket', 'Connection: Upgrade'])
                    while True:
                        piece = c.recv(1024)
                        if not piece:
                            break
                        c.sendall(piece.upper())
                else:
                    data = json.dumps({'line': head[0], 'headers': hs, 'body': body.decode('latin-1')}).encode()
                    say('200 OK', ['Content-Type: application/json', f'Content-Length: {len(data)}', 'Connection: keep-alive'], data)
            except (OSError, ValueError):
                pass
            finally:
                c.close()

        def loop():
            while True:
                try:
                    c, _ = srv.accept()
                except OSError:
                    return
                threading.Thread(target=one, args=(c,), daemon=True).start()
        threading.Thread(target=loop, daemon=True).start()
        self.addCleanup(srv.close)
        return port, got, go

    def through(self, to, **more):
        srv = S.ThreadingHTTPServer(('127.0.0.1', 0), type('T', (S.Through,), {'to': to, 'slots': threading.BoundedSemaphore(more.pop('at_once', 8)), **more}))
        srv.daemon_threads = True
        threading.Thread(target=srv.serve_forever, daemon=True).start()
        self.addCleanup(lambda: (srv.shutdown(), srv.server_close()))
        return srv.server_address[1]

    def ask(self, q, method, path, headers=None, body=None, host=None, wait=5):
        c = http.client.HTTPConnection('127.0.0.1', q, timeout=wait)
        c.request(method, path, body, {'Host': host or f'127.0.0.1:{q}', **(headers or {})})
        r = c.getresponse()
        data = r.read()
        c.close()
        return r.status, {k.lower(): v for k, v in r.getheaders()}, data

    def raw(self, q, text, more=b''):
        c = socket.create_connection(('127.0.0.1', q), timeout=5)
        c.sendall(text.replace('\n', '\r\n').encode() + more)
        data = b''
        try:
            while True:
                piece = c.recv(65536)
                if not piece:
                    break
                data += piece
        except OSError:
            pass
        c.close()
        return data

    def test_what_is_passed_on_goes_to_the_one_signed_in_as_the_page_gives_it_and_to_nobody_else(self):
        port, got, go = self.page()
        q = self.through(('http', '127.0.0.1', port))
        ask = lambda *a, **k: self.ask(q, *a, **k)
        # (not signed in to the deck, or signed in elsewhere; or asking by a name that is not this machine's: nothing of the page, and the page is not even asked)
        self.assertEqual([ask('GET', '/hello', h, host=host)[0] for h, host in (({}, None), ({'Cookie': 'deck=bad'}, None), ({'Cookie': 'app=1'}, None), ({'Cookie': 'deck=good'}, f'evil.example:{q}'), ({'Cookie': 'deck=good', 'X-Forwarded-For': '203.0.113.9'}, None))] + [got], [401] * 5 + [[]])
        # (signed in: the request as it stands, under the page's own address; the deck's sign-in stays with the deck, however it is written, and what else the browser keeps for the page goes with it)
        st, hs, data = ask('GET', '/hello?x=1&y=%E4%B8%AD', {'Cookie': 'theme=dark; deck=bogus; deck=good; DECK = other; app=7', 'Origin': f'http://127.0.0.1:{q}', 'Referer': f'https://127.0.0.1:{q}/page?z=1', 'Accept': 'text/html', 'X-Folded': 'a\r\n b'})
        said = json.loads(data)
        self.assertEqual((st, said['line'], said['headers']['host'], said['headers']['cookie'], said['headers']['origin'], said['headers']['referer'], said['headers']['connection'], said['headers']['accept'], hs['connection'], said['headers'].get('x-folded')),
                         (200, 'GET /hello?x=1&y=%E4%B8%AD HTTP/1.1', f'127.0.0.1:{port}', 'theme=dark; app=7', f'http://127.0.0.1:{port}', f'http://127.0.0.1:{port}/page?z=1', 'close', 'text/html', 'close', 'a b'))
        self.assertNotIn('cookie', json.loads(ask('GET', '/hello', {'Cookie': 'deck=good'})[2])['headers'])
        two = json.loads(self.raw(q, f'GET /hello HTTP/1.1\nHost: 127.0.0.1:{q}\nCookie: deck=good\nCookie: app=2; deck=good\n\n').split(b'\r\n\r\n', 1)[1])
        self.assertEqual(two['headers']['cookie'], 'app=2')  # (said in two lines: taken out of each)
        # (come by way of tailscale serve: who the tailnet says is asking is the deck's to know, and is not handed on to the page; nor is a sign-in that does not hold taken for the one that does)
        st, _, data = ask('GET', '/hello', {'Cookie': 'deck=x; deck=good', 'X-Forwarded-For': '100.64.0.7', 'X-Forwarded-Host': f'{self.HOST}:8790', 'X-Forwarded-Proto': 'https', 'Tailscale-User-Login': 'me@example.invalid', 'Tailscale-User-Name': 'Me',
                                           'Tailscale-User-Profile-Pic': 'https://pic.example/x', 'Forwarded': 'for=100.64.0.7', 'X-Real-IP': '100.64.0.7', 'Origin': f'https://{self.HOST}:8790', 'X-Mine': 'kept'}, host=f'{self.HOST}:8790')
        via = json.loads(data)['headers']
        self.assertEqual((st, sorted(k for k in via if k.startswith(('tailscale', 'x-forwarded', 'forwarded', 'x-real'))), via['origin'], via['x-mine'], 'cookie' in via), (200, [], f'http://127.0.0.1:{port}', 'kept', False))
        # (what is sent with a request: whole, by its length or piece by piece; said to be of two lengths, or of both kinds: not passed on as said)
        st, _, data = ask('POST', '/save', {'Cookie': 'deck=good', 'Content-Type': 'application/json'}, b'{"a": "' + b'x' * 200000 + b'"}')
        self.assertEqual((st, len(json.loads(data)['body'])), (200, 200009))
        st, _, data = ask('PUT', '/save', {'Cookie': 'deck=good', 'Transfer-Encoding': 'chunked'}, b'5\r\nhello\r\n6\r\n world\r\n0\r\n\r\n')
        self.assertEqual((st, json.loads(data)['body']), (200, 'hello world'))
        both = json.loads(self.raw(q, f'POST /save HTTP/1.1\nHost: 127.0.0.1:{q}\nCookie: deck=good\nContent-Length: 3\nTransfer-Encoding: chunked\n\n', b'5\r\nhello\r\n0\r\n\r\nGET /smuggled HTTP/1.1\r\n\r\n').split(b'\r\n\r\n', 1)[1])
        self.assertEqual((both['body'], 'content-length' in both['headers'], both['headers']['transfer-encoding']), ('hello', False, 'chunked'))
        tail = json.loads(self.raw(q, f'POST /save HTTP/1.1\nHost: 127.0.0.1:{q}\nCookie: deck=good\nTransfer-Encoding: chunked\nTrailer: X-After\n\n', b'5;ext=1\r\nhello\r\n0\r\nX-After: smuggled\r\n\r\n').split(b'\r\n\r\n', 1)[1])
        self.assertEqual((tail['body'], 'x-after' in tail['headers'], 'trailer' in tail['headers']), ('hello', False, False))  # (what is said after the last piece is not handed on)
        del got[:]
        self.assertEqual([self.raw(q, f'POST /save HTTP/1.1\nHost: 127.0.0.1:{q}\nCookie: deck=good\n{h}\n\n', b'abc').split(b'\r\n')[0][9:12] for h in ('Content-Length: 3\nContent-Length: 30', 'Content-Length: -3', 'Content-Length: 3x', 'Transfer-Encoding: gzip, chunked',
                                                                                                                                                             'Transfer-Encoding: chunked\nTransfer-Encoding: identity', 'Transfer-Encoding: xchunked')], [b'400'] * 6)
        self.assertEqual(([self.raw(q, f'POST /save HTTP/1.1\nHost: 127.0.0.1:{q}\nCookie: deck=good\nTransfer-Encoding: chunked\n\n', bad) for bad in (b'zz\r\nhello\r\n0\r\n\r\n', b'-5\r\nhello\r\n0\r\n\r\n', b'5 \r\nhello\r\n0\r\n\r\n', b'5\nhello\n0\n\n',
                                                                                                                                                              b'5\r\nhelloXX0\r\n\r\n')], [g[0] for g in got]),
                         ([b''] * 5, []))  # (a piece whose length is no length, or that is not as long as it says: nothing of it is passed on as a request)
        self.assertEqual((ask('HEAD', '/hello', {'Cookie': 'deck=good'})[0], ask('DELETE', '/x', {'Cookie': 'deck=good'})[0], ask('OPTIONS', '/x', {'Cookie': 'deck=good'})[0]), (200, 200, 200))
        # (an address of its own the page sends the browser to is one the browser can reach; one elsewhere is as it is; nothing passes for the deck's sign-in)
        st, hs, _ = ask('GET', '/away', {'Cookie': 'deck=good'})
        self.assertEqual((st, hs['location']), (302, '/next?a=1'))
        c = http.client.HTTPConnection('127.0.0.1', q, timeout=5)
        c.request('GET', '/out', headers={'Cookie': 'deck=good'})
        r = c.getresponse()
        self.assertEqual((r.status, r.getheader('Location'), r.msg.get_all('Set-Cookie')), (302, 'https://example.com/x', ['app=1; Path=/']))
        c.close()
        # (an answer before the answer is handed on, and the answer after it is read as closely; a head longer than is read at once goes as it came)
        early = self.raw(q, f'GET /early HTTP/1.1\nHost: 127.0.0.1:{q}\nCookie: deck=good\n\n')
        self.assertEqual((early.startswith(b'HTTP/1.1 103 Early Hints\r\nLink: </app.js>; rel=preload\r\n\r\nHTTP/1.1 200 OK\r\n'), early.endswith(b'\r\n\r\nok'), early.count(b'Connection: close'), b'keep-alive' in early, b'deck=late' in early), (True, True, 1, False, False))
        big = self.raw(q, f'GET /big HTTP/1.1\nHost: 127.0.0.1:{q}\nCookie: deck=good\n\n')
        self.assertEqual((len(big) > 70000, big.endswith(b'\r\n\r\nbig'), b'deck=behind' in big, big.count(b'Connection: close')), (True, True, False, 1))  # (a long head: read whole all the same)
        # (a head that is longer than a head is, or does not end: nothing of it reaches the browser, which would act on what it says)
        self.assertEqual([(x.split(b'\r\n')[0][9:12], b'deck=' in x) for x in (self.raw(q, f'GET /{p} HTTP/1.1\nHost: 127.0.0.1:{q}\nCookie: deck=good\n\n') for p in ('huge', 'trunc'))], [(b'502', False)] * 2)
        # (written with other line ends, or with no name before it: the deck's sign-in is the deck's to set, however a page writes it)
        lf = self.raw(q, f'GET /lf HTTP/1.1\nHost: 127.0.0.1:{q}\nCookie: deck=good\n\n')
        self.assertEqual((lf.split(b'\r\n')[0], [x for x in lf.split(b'\r\n') if x.lower().startswith((b'set-cookie', b'location'))], b'\n\n' in lf.replace(b'\r\n', b'')), (b'HTTP/1.1 302 Found', [b'Set-Cookie: app=2', b'Location: /lf2'], False))
        # (an answer kept open comes as it is given: the first of it is here before the rest is said)
        c = socket.create_connection(('127.0.0.1', q), timeout=5)
        c.sendall(f'GET /stream HTTP/1.1\r\nHost: 127.0.0.1:{q}\r\nCookie: deck=good\r\n\r\n'.encode())
        first = b''
        while b'data: one' not in first:
            first += c.recv(4096)
        self.assertNotIn(b'data: two', first)
        go.set()
        rest = b''
        while True:
            piece = c.recv(4096)
            if not piece:
                break
            rest += piece
        c.close()
        self.assertEqual((b'text/event-stream' in first, b'Connection: close' in first, b'keep-alive' in first, rest), (True, True, False, b'data: two\n\n'))
        # (a socket of the page's own: both ways, for as long as both stay, with what the browser said right behind its asking)
        c = socket.create_connection(('127.0.0.1', q), timeout=5)
        c.sendall(f'GET /ws HTTP/1.1\r\nHost: 127.0.0.1:{q}\r\nCookie: deck=good\r\nConnection: Upgrade\r\nUpgrade: websocket\r\nOrigin: http://127.0.0.1:{q}\r\n\r\nhello'.encode())
        head = b''
        while b'\r\n\r\n' not in head:
            head += c.recv(4096)
        tail = head.split(b'\r\n\r\n', 1)[1] or c.recv(64)
        self.assertEqual((head.split(b'\r\n')[0], b'Connection: Upgrade' in head, tail), (b'HTTP/1.1 101 Switching Protocols', True, b'HELLO'))
        c.sendall(b'again')
        self.assertEqual(c.recv(64), b'AGAIN')
        c.close()
        ws = next(g for g in got if g[0].startswith('GET /ws'))[1]
        self.assertEqual((ws['connection'], ws['upgrade'], ws['origin'], 'cookie' in ws), ('Upgrade', 'websocket', f'http://127.0.0.1:{port}', False))
        # (more said on a connection that was for one request is not passed on unread: the deck's sign-in in it would go with it)
        del got[:]
        c = socket.create_connection(('127.0.0.1', q), timeout=5)
        c.sendall(f'GET /hello HTTP/1.1\r\nHost: 127.0.0.1:{q}\r\nCookie: deck=good\r\n\r\n'.encode())
        time.sleep(.3)
        try:
            c.sendall(f'GET /second HTTP/1.1\r\nHost: 127.0.0.1:{q}\r\nCookie: deck=good\r\n\r\n'.encode())
            while c.recv(4096):
                pass
        except OSError:
            pass
        c.close()
        time.sleep(.2)
        self.assertEqual([g[0] for g in got], ['GET /hello HTTP/1.1'])
        # (a request that is none, by its address or by what is to be switched to)
        self.assertEqual([self.raw(q, t).split(b'\r\n')[0][9:12] for t in (f'GET /a\x01b HTTP/1.1\nHost: 127.0.0.1:{q}\nCookie: deck=good\n\n', f'GET http://example.com/ HTTP/1.1\nHost: 127.0.0.1:{q}\nCookie: deck=good\n\n',
                                                                            f'GET /ws HTTP/1.1\nHost: 127.0.0.1:{q}\nCookie: deck=good\nConnection: Upgrade\nUpgrade: web socket\n\n')], [b'400'] * 3)

    def test_a_page_that_is_down_slow_crowded_or_not_of_here_and_one_that_speaks_https(self):
        port, got, go = self.page()
        self.addCleanup(go.set)
        good = {'Cookie': 'deck=good'}
        # (what serves the page is not up; the page is not of this machine or its network, whatever was kept of it: not connected to)
        self.assertEqual([self.ask(self.through(to), 'GET', '/', good)[0] for to in (('http', '127.0.0.1', 9), ('http', '203.0.113.5', 80), ('http', '2130706433', 80), ('http', '127.1', 80), ('http', '[::ffff:8.8.8.8]', 80))], [502] * 5)  # (down; not of here; a number that is no address as an address is written)
        # (a name that led here when it was kept and leads out on the web now: looked up again at every connection, and not followed there)
        real = socket.getaddrinfo
        named = lambda at: (lambda h, p, *a, **k: [(socket.AF_INET, socket.SOCK_STREAM, 6, '', (at[h], p))] if h in at else real(h, p, *a, **k))  # (only the names of the test are looked up otherwise)
        with unittest.mock.patch.object(S.socket, 'getaddrinfo', named({'moved.home.example': '93.184.216.34'})):
            self.assertEqual(self.ask(self.through(('http', 'moved.home.example', 80)), 'GET', '/', good)[0], 502)
        with unittest.mock.patch.object(S.socket, 'getaddrinfo', named({'app.home.example': '127.0.0.1'})):
            st, _, data = self.ask(self.through(('http', 'app.home.example', port)), 'GET', '/hello', good)
        self.assertEqual((st, json.loads(data)['headers']['host']), (200, f'app.home.example:{port}'))
        # (it does not begin its answer in time: said so, and the connection is not kept)
        S.THROUGH_WAIT = .4
        q = self.through(('http', '127.0.0.1', port))
        self.assertEqual(self.ask(q, 'GET', '/silent', good)[0], 504)
        # (a connection that says nothing is closed; so many at a time, and the next is told to come back)
        idle = self.through(('http', '127.0.0.1', port), timeout=.3)
        c = socket.create_connection(('127.0.0.1', idle), timeout=5)
        began = time.time()
        self.assertEqual((c.recv(64), time.time() - began < 3), (b'', True))
        c.close()
        S.THROUGH_WAIT = 30
        one = self.through(('http', '127.0.0.1', port), at_once=1)
        c = socket.create_connection(('127.0.0.1', one), timeout=5)
        c.sendall(f'GET /stream HTTP/1.1\r\nHost: 127.0.0.1:{one}\r\nCookie: deck=good\r\n\r\n'.encode())
        first = b''
        while b'data: one' not in first:
            first += c.recv(4096)
        self.assertEqual((self.ask(one, 'GET', '/hello', good)[0], self.ask(one, 'GET', '/hello')[0]), (503, 401))
        go.set()
        while c.recv(4096):
            pass
        c.close()
        for _ in range(40):
            if self.ask(one, 'GET', '/hello', good)[0] == 200:
                break
            time.sleep(.05)
        else:
            self.fail('its place was not given back')
        # (a page that speaks https with a certificate of its own making, as a page of here does: passed on all the same, under its own address)
        if not shutil.which('openssl'):
            self.skipTest('no openssl to make a certificate with')
        made = subprocess.run(['openssl', 'req', '-x509', '-newkey', 'rsa:2048', '-nodes', '-keyout', f'{self.dir}/k.pem', '-out', f'{self.dir}/c.pem', '-days', '2', '-subj', '/CN=localhost'], capture_output=True)
        if made.returncode != 0:
            self.skipTest('openssl made no certificate')
        ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        ctx.load_cert_chain(f'{self.dir}/c.pem', f'{self.dir}/k.pem')
        sport, sgot, _ = self.page(ctx)
        sq = self.through(('https', '127.0.0.1', sport))
        st, hs, data = self.ask(sq, 'POST', '/hello', {**good, 'Origin': f'http://127.0.0.1:{sq}'}, b'x' * 40000)
        said = json.loads(data)
        self.assertEqual((st, said['headers']['host'], said['headers']['origin'], len(said['body']), self.ask(sq, 'GET', '/away', good)[1]['location'], self.ask(sq, 'GET', '/hello')[0]), (200, f'127.0.0.1:{sport}', f'https://127.0.0.1:{sport}', 40000, '/next?a=1', 401))
        self.assertEqual((S.web_probe(f'https://127.0.0.1:{sport}/hello')['why'], S.web_probe(f'https://127.0.0.1:{sport}/hello', verify=False)['ok']), ('cert', True))  # (asked as a browser asks: its certificate is not taken; asked as the deck passes it on: it answers)
        self.assertEqual(self.ask(self.through(('https', '127.0.0.1', port)), 'GET', '/', good, wait=15)[0], 502)  # (said to speak https, and does not: given up on after a few seconds)


class Web(unittest.TestCase):
    """Whether a web page can be shown inside the deck's page (web_probe): it answers, and does not refuse to be framed."""

    def serve(self, headers, code=200):
        class H(http.server.BaseHTTPRequestHandler):
            def log_message(self, *a):
                pass

            def do_GET(self):
                self.send_response(code)
                for k, v in headers:
                    self.send_header(k, v)
                self.send_header('Content-Length', '2')
                self.end_headers()
                self.wfile.write(b'ok')
        srv = http.server.ThreadingHTTPServer(('127.0.0.1', 0), H)
        threading.Thread(target=srv.serve_forever, daemon=True).start()
        self.addCleanup(lambda: (srv.shutdown(), srv.server_close()))
        return f'http://127.0.0.1:{srv.server_address[1]}/'

    def test_a_page_that_answers_and_lets_itself_be_framed_can_be_shown(self):
        deck = 'http://127.0.0.1:7788'
        why = lambda headers, code=200, origin=deck: (lambda r: (r['ok'], r['why']))(S.web_probe(self.serve(headers, code), origin))
        self.assertEqual([why(h) for h in ([], [('X-Frame-Options', 'DENY')], [('X-Frame-Options', 'sameorigin')], [('Content-Security-Policy', "default-src 'self'; frame-ancestors 'none'")],
                                           [('Content-Security-Policy', "frame-ancestors 'self'")], [('Content-Security-Policy', f'frame-ancestors {deck} https://x.example')],
                                           [('Content-Security-Policy', 'frame-ancestors *')], [('Content-Security-Policy', 'frame-ancestors http:')], [('Content-Security-Policy', "default-src 'self'")])],
                         [(True, ''), (False, 'framing'), (False, 'framing'), (False, 'framing'), (False, 'framing'), (True, ''), (True, ''), (True, ''), (True, '')])
        self.assertEqual((why([], 404), why([('X-Frame-Options', 'DENY')], 500)), ((True, ''), (False, 'framing')))  # (a page of its own for the trouble can be shown as well)
        # (every policy that names who may frame it must let the deck in; one that does stands over X-Frame-Options; the words in another directive's value are not a directive)
        self.assertEqual([why(h) for h in ([('Content-Security-Policy', 'frame-ancestors *'), ('Content-Security-Policy', "frame-ancestors 'none'")], [('Content-Security-Policy', "frame-ancestors *, frame-ancestors 'none'")],
                                           [('Content-Security-Policy', 'frame-ancestors http://127.0.0.1:*')], [('Content-Security-Policy', 'frame-ancestors 127.0.0.1:7788')], [('Content-Security-Policy', 'frame-ancestors 127.0.0.1:9')],
                                           [('Content-Security-Policy', 'frame-ancestors http://127.0.0.1')], [('Content-Security-Policy', 'frame-ancestors *.0.0.1:7788 https://x.example')],
                                           [('X-Frame-Options', 'DENY'), ('Content-Security-Policy', f'frame-ancestors {deck}')], [('Content-Security-Policy', "default-src 'self'; report-uri /frame-ancestors 'none'")],
                                           [('Content-Security-Policy', 'frame-ancestors')], [('Content-Security-Policy', "FRAME-ANCESTORS 'NONE'")])],
                         [(False, 'framing'), (False, 'framing'), (True, ''), (True, ''), (False, 'framing'), (False, 'framing'), (False, 'framing'), (True, ''), (True, ''), (False, 'framing'), (False, 'framing')])
        own = self.serve([('X-Frame-Options', 'SAMEORIGIN'), ('Content-Security-Policy', "frame-ancestors 'self'")])
        self.assertEqual((S.web_probe(own, own.rstrip('/'))['ok'], S.web_probe(own, deck)['ok']), (True, False))  # (a page of its own origin may show it)
        gone = self.serve([])
        port = int(gone.rsplit(':', 1)[1].strip('/'))
        self.doCleanups()
        self.assertEqual((S.web_probe(gone, deck)['why'], [S.web_probe(u, deck)['why'] for u in ('', 'javascript:alert(1)', 'file:///etc/passwd', 'http://x y/', 'http://' + 'a' * 700, None, 7)]), ('down', ['address'] * 7))


    def test_an_address_is_given_its_time_and_no_more_and_is_followed_only_to_a_page(self):
        seen, deck = [], 'http://127.0.0.1:7788'
        test = self

        class H(http.server.BaseHTTPRequestHandler):
            def log_message(self, *a):
                pass

            def do_GET(self):
                seen.append(self.path)
                if self.path == '/slow':  # (its headers come a little at a time, for ever)
                    self.wfile.write(b'HTTP/1.1 200 OK\r\n')
                    try:
                        for i in range(200):
                            self.wfile.write(f'X-{i}: y\r\n'.encode())
                            self.wfile.flush()
                            time.sleep(.25)
                    except OSError:
                        test.shut.append(1)
                    return
                to = {'/loop': '/loop', '/on': '/page', '/away': 'ftp://x.example/file', '/far': '/far2', '/far2': '/far3', '/far3': '/far4', '/far4': '/far5', '/body': '/page'}.get(self.path)
                self.send_response(302 if to else 200)
                if to:
                    self.send_header('Location', to)
                if self.path == '/page':
                    self.send_header('X-Frame-Options', 'DENY')
                self.end_headers()
                if self.path == '/body':  # (a reply that sends on, with a body that never ends: none of it is waited for)
                    try:
                        for _ in range(4000):
                            self.wfile.write(b'x' * 65536)
                            time.sleep(.01)
                    except OSError:
                        pass
        self.shut = []
        srv = http.server.ThreadingHTTPServer(('127.0.0.1', 0), H)
        srv.daemon_threads = True
        threading.Thread(target=srv.serve_forever, daemon=True).start()
        self.addCleanup(lambda: (srv.shutdown(), srv.server_close()))
        at = f'http://127.0.0.1:{srv.server_address[1]}'
        probe = lambda path: (lambda r: (r['ok'], r['why'], r.get('msg', '')))(S.web_probe(at + path, deck))
        self.assertEqual((probe('/loop'), probe('/far'), probe('/on'), probe('/away')), ((False, 'down', 'redirects'), (False, 'down', 'redirects'), (False, 'framing', ''), (False, 'address', '')))  # (sent on for ever is no page; sent on to a page, it is that page's word that counts; not sent on to what is no web page)
        self.assertEqual(seen.count('/loop'), 4)
        t = time.time()
        self.assertEqual((probe('/body'), time.time() - t < 3), ((False, 'framing', ''), True))
        del seen[:]
        self.assertEqual((probe('/应用/页?q=中文&x=1%20y'), seen), ((True, '', ''), ['/%E5%BA%94%E7%94%A8/%E9%A1%B5?q=%E4%B8%AD%E6%96%87&x=1%20y']))  # (asked for as a browser asks for it)
        was, S.WEB_SECONDS = S.WEB_SECONDS, 1
        try:
            t = time.time()
            self.assertEqual((probe('/slow'), time.time() - t < 2.5), ((False, 'down', 'slow'), True))
        finally:
            S.WEB_SECONDS = was
        for _ in range(40):  # (and what was waited on is let go of: the other end sees it shut)
            if self.shut:
                break
            time.sleep(.1)
        self.assertEqual(self.shut, [1])


class Models(unittest.TestCase):
    """The model a session runs on, read from the end of its conversation file."""

    def test_claude_code_s_last_answer_and_codex_s_last_settings_say_it(self):
        d = tempfile.mkdtemp(dir=TMP)
        cc, cx = f'{d}/c.jsonl', f'{d}/x.jsonl'
        ans = lambda model, effort, speed, **more: json.dumps({'type': 'assistant', 'effort': effort, 'message': {'role': 'assistant', 'model': model, 'content': [], 'usage': {'speed': speed}}, **more})
        with open(cc, 'w') as f:
            f.write('\n'.join([ans('claude-opus-5-5', 'high', 'standard'), json.dumps({'type': 'user', 'message': {'role': 'user', 'content': 'x' * 400_000}}),
                               ans('claude-fable-5-2', 'xhigh', 'fast'), ans('claude-haiku-5-5', 'low', 'standard', isSidechain=True),
                               ans('<synthetic>', None, None), json.dumps({'type': 'user', 'message': {'role': 'user', 'content': 'thanks'}})]) + '\n')
        self.assertEqual(S.conv_meta(cc, 'claude'), {'model': 'claude-fable-5-2', 'effort': 'xhigh', 'speed': 'fast'})  # (not a sub-agent's, not a made-up line's)
        with open(cx, 'w') as f:
            f.write('\n'.join([json.dumps({'type': 'turn_context', 'payload': {'model': 'gpt-6.1-sol', 'effort': 'high'}}),
                               json.dumps({'type': 'event_msg', 'payload': {'type': 'thread_settings_applied', 'thread_settings': {'model': 'gpt-6.2-sol', 'reasoning_effort': 'xhigh', 'service_tier': 'fast'}}}),
                               json.dumps({'type': 'response_item', 'payload': {'type': 'message', 'role': 'assistant', 'content': []}})]) + '\n')
        self.assertEqual(S.conv_meta(cx, 'codex'), {'model': 'gpt-6.2-sol', 'effort': 'xhigh', 'speed': 'fast'})
        open(f'{d}/empty.jsonl', 'w').close()
        self.assertEqual((S.conv_meta(f'{d}/empty.jsonl', 'claude'), S.conv_meta(f'{d}/none.jsonl', 'codex'), S.conv_meta(cc, 'cursor')), ({}, {}, {}))


def png(w, h, more=600):
    return b'\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR' + struct.pack('>II', w, h) + bytes(range(256)) * (more // 256 + 1)


def jpeg(w, h, more=600):
    return (b'\xff\xd8\xff\xe0\x00\x10JFIF\x00' + bytes(9) + b'\xff\xe1\x00\x22' + bytes(32)  # (two segments before the frame's)
            + b'\xff\xc0\x00\x11\x08' + struct.pack('>HH', h, w) + bytes(range(256)) * (more // 256 + 1))


B64 = lambda b: base64.b64encode(b).decode()
CC_PIC = lambda b, kind='png': {'type': 'image', 'source': {'type': 'base64', 'media_type': f'image/{kind}', 'data': B64(b)}}


class Talk(unittest.TestCase):
    """What was said in a session, as the record keeps it: the words sent mid-turn too, the earlier part of a long file
    on asking, and a copy an older reading made, made again."""

    line = staticmethod(lambda who, text, at: json.dumps({'type': who, 'message': {'role': who, 'content': text}, 'timestamp': at}))
    mid = staticmethod(lambda text, at, **more: json.dumps({'type': 'attachment', 'timestamp': at, 'attachment': {'type': 'queued_command', 'prompt': text, 'commandMode': 'prompt',
                                                                                                                 'origin': {'kind': 'human'}, 'humanTurn': True, **more}}))

    def test_words_sent_mid_turn_are_the_person_s_words(self):
        at = '2026-11-18T10:00:00.000Z'
        self.assertEqual(S.line_items(json.loads(self.mid('and one more thing', at))), [{'who': 'user', 'text': 'and one more thing', 'at': at}])
        note = self.mid('<task-notification>\n<task-id>b1</task-id>\n<summary>Background command "x" completed</summary>\n</task-notification>', at,
                        commandMode='task-notification', origin={'kind': 'task-notification'}, humanTurn=None)
        self.assertEqual([(i['who'], i['text'][-21:]) for i in S.line_items(json.loads(note))], [('tool', 'command "x" completed')])
        peer = self.mid('<cross-session-message from="uds:/tmp/x">hello</cross-session-message>', at, origin={'kind': 'peer'}, isMeta=True, humanTurn=None)
        self.assertEqual(S.line_items(json.loads(peer)), [])  # (another session's message is not the person's)
        self.assertEqual(S.line_items({'type': 'queue-operation', 'operation': 'enqueue', 'timestamp': at, 'content': 'and one more thing'}), [])  # (said once, where it took effect)

    def test_what_the_harness_wrote_in_the_persons_place_is_not_their_words(self):
        at = '2026-11-28T10:00:00.000Z'
        said = lambda text, **kw: S.line_items({'type': 'user', 'timestamp': at, 'message': {'role': 'user', 'content': text}, **kw})
        self.assertEqual(said('fix the list'), [{'who': 'user', 'text': 'fix the list', 'at': at}])
        # the summary made for the agent once the conversation has grown long: one line where it was done, none of its text
        summary = said('<artifact-content-authored-by-others/>\nThe summarized conversation included …\nThis session is being continued from a previous conversation that ran out of context. ' + 'x' * 9000,
                       isCompactSummary=True, isVisibleInTranscriptOnly=True)
        self.assertEqual([(i['who'], len(i['text']) < 80) for i in summary], [('tool', True)])
        self.assertNotIn('artifact-content', summary[0]['text'])
        # its notes to the agent: nothing (a picture that came with one stays, as what a step showed)
        self.assertEqual(said('[Image: original 2880x2000, displayed at 2000x1389. Multiply coordinates by 1.44 to map to original image.]', isMeta=True), [])
        self.assertEqual(said([{'type': 'text', 'text': 'a skill says …'}, {'type': 'image', 'source': {'type': 'base64', 'data': '@pic0'}}], isMeta=True),
                         [{'who': 'tool', 'text': '', 'at': at, 'pics': [0]}])
        # where the person stopped a step: a line saying so, not words of theirs in another language
        self.assertEqual([i['who'] for i in said('[Request interrupted by user for tool use]')], ['tool'])
        self.assertEqual([i['who'] for i in said('[Request interrupted by user]')], ['tool'])
        self.assertEqual(said('I saw "[Request interrupted by user]" in the list')[0]['who'], 'user')
        # what they pasted is theirs; the marks around it are not
        self.assertEqual(said('read this:\n<pasted_content id="9f22">\nline one\nline two\n</pasted_content>\nthen answer')[0]['text'], 'read this:\nline one\nline two\nthen answer')
        mid = {'type': 'attachment', 'timestamp': at, 'attachment': {'type': 'queued_command', 'commandMode': 'prompt', 'origin': {'kind': 'human'},
                                                                      'prompt': '<pasted_content id="a1">\npasted mid-turn\n</pasted_content>'}}
        self.assertEqual(S.line_items(mid), [{'who': 'user', 'text': 'pasted mid-turn', 'at': at}])
        # a mark the person typed themselves stays as they typed it
        self.assertEqual(said('what is <artifact-content-authored-by-others/> doing here?')[0]['text'], 'what is <artifact-content-authored-by-others/> doing here?')
        # Codex: their answers to its questions read as answers; what it tells the agent in their place is left out
        codex = lambda text, role='user': S.line_items({'type': 'response_item', 'timestamp': at, 'payload': {'type': 'message', 'role': role, 'content': [{'type': 'input_text', 'text': text}]}})
        reply = '<send_user_message_question_reply>\n' + json.dumps([{'questionItemId': 'q0', 'question': 'Which carrier?', 'answer': 'T-Mobile'},
                                                                      {'questionItemId': 'q1', 'question': 'What budget?', 'answer': 'under 6000'}]) + '\n</send_user_message_question_reply>'
        self.assertEqual(codex(reply), [{'who': 'user', 'text': 'Which carrier?\n→ T-Mobile\n\nWhat budget?\n→ under 6000', 'at': at}])
        self.assertEqual(codex('<recommended_plugins>\nHere is a list of plugins …\n</recommended_plugins>'), [])
        self.assertEqual(codex('<send_user_message_question_reply>\nnot a list\n</send_user_message_question_reply>')[0]['who'], 'user')  # (not understood: left as it is)
        self.assertEqual(codex('<recommended_plugins> is what I asked about', 'assistant')[0]['who'], 'assistant')  # (the agent's own words are its words)

    def test_pictures_are_read_with_the_words_and_with_what_a_step_showed(self):
        at, mine, shot, shot2 = '2026-11-19T10:00:00.000Z', png(640, 480), jpeg(1280, 800), png(30, 20)
        self.assertEqual((S.pic_kind(mine[:64]), S.pic_kind(shot[:200]), S.pic_kind(b'GIF89a\x10\x00\x08\x00' + bytes(20)), S.pic_kind(b'%PDF-1.7' + bytes(40))),
                         (('png', 640, 480), ('jpeg', 1280, 800), ('gif', 16, 8), None))
        self.assertEqual((S.pic_kind(b'RIFF\x00\x00\x00\x00WEBPVP8X' + bytes(8) + b'\x1f\x03\x00\x57\x02\x00'), S.pic_kind(b'RIFF\x00\x00\x00\x00WEBPVP8L' + bytes(4) + b'\x2f' + struct.pack('<I', 799 | 599 << 14))),
                         (('webp', 800, 600), ('webp', 800, 600)))
        lines = [
            json.dumps({'type': 'user', 'timestamp': at, 'message': {'role': 'user', 'content': [{'type': 'text', 'text': '[Image #1] what is wrong here'}, CC_PIC(mine)]}}),
            json.dumps({'type': 'assistant', 'timestamp': at, 'message': {'role': 'assistant', 'content': [{'type': 'text', 'text': 'Let me look.'}, {'type': 'tool_use', 'name': 'Read', 'input': {'file_path': '/t/shot.jpg'}}]}}),
            json.dumps({'type': 'user', 'timestamp': at, 'message': {'role': 'user', 'content': [{'type': 'tool_result', 'content': [{'type': 'text', 'text': 'a picture'}, CC_PIC(shot, 'jpeg'), CC_PIC(shot2)]}]}}),
            json.dumps({'type': 'user', 'timestamp': at, 'message': {'role': 'user', 'content': [{'type': 'tool_result', 'content': 'plain words'}]}}),  # (a result with no picture: nothing)
            json.dumps({'type': 'user', 'timestamp': at, 'message': {'role': 'user', 'content': [CC_PIC(mine)]}}),  # (a picture and no words)
            json.dumps({'type': 'user', 'timestamp': at, 'message': {'role': 'user', 'content': [{'type': 'text', 'text': 'and a file'}, {'type': 'document', 'source': {'type': 'base64', 'media_type': 'application/pdf', 'data': B64(b'%PDF-1.7' + bytes(900))}},
                                                                                         CC_PIC(b'not a picture at all, whatever it says' * 9)]}}),
            # Codex: a picture between two parts that say only that it is one; and one a step showed
            json.dumps({'type': 'response_item', 'timestamp': at, 'payload': {'type': 'message', 'role': 'user', 'content': [
                {'type': 'input_text', 'text': '<image name=[Image #1] path="/t/a.png">'}, {'type': 'input_image', 'image_url': 'data:image/png;base64,' + B64(mine), 'detail': 'high'},
                {'type': 'input_text', 'text': '</image>'}, {'type': 'input_text', 'text': '[Image #1] make it wider'}]}}),
            json.dumps({'type': 'response_item', 'timestamp': at, 'payload': {'type': 'function_call_output', 'call_id': 'c1', 'output': [{'type': 'input_text', 'text': 'Wall time: 1s'}, {'type': 'input_image', 'image_url': 'data:image/jpeg;base64,' + B64(shot)}]}}),
            json.dumps({'type': 'response_item', 'timestamp': at, 'payload': {'type': 'function_call_output', 'call_id': 'c2', 'output': 'only words'}}),
        ]
        data, kept = ('\n'.join(lines) + '\n').encode(), []
        items = S.said_of(b'lead-in\n' + data, '/t/c.jsonl', 1000, lambda name, b: kept.append((name, b)) or True)
        self.assertEqual([(i['who'], i['text'], [(p['t'], p['w'], p['ht']) for p in i.get('pics') or []]) for i in items], [
            ('user', '[Image #1] what is wrong here', [('png', 640, 480)]), ('assistant', 'Let me look.', []), ('tool', 'Read(/t/shot.jpg)', []),
            ('tool', '', [('jpeg', 1280, 800), ('png', 30, 20)]), ('user', '', [('png', 640, 480)]), ('user', 'and a file', []),
            ('user', '[Image #1] make it wider', [('png', 640, 480)]), ('tool', '', [('jpeg', 1280, 800)])])
        # each says where its data lies in the file (what was read began 1000 into it), and that is the picture
        whole = bytes(1000) + b'lead-in\n' + data
        for it in items:
            for p in it.get('pics') or []:
                self.assertEqual((p['p'], base64.b64decode(whole[p['o']:p['o'] + p['l']])), ('/t/c.jsonl', {(640, 480): mine, (1280, 800): shot, (30, 20): shot2}[p['w'], p['ht']]))
        # the person's own are handed over to be kept, what a step showed is not
        self.assertEqual(([(n.rsplit('.')[-1], b == mine) for n, b in kept], [[p.get('k') for p in i.get('pics') or []] for i in items if i.get('pics')]),
                         ([('png', True)] * 3, [[1], [None, None], [1], [1], [None]]))
        # the page's own quick reading of a file's end (no record yet) shows the words, without the pictures, and loses no line to their weight
        d = tempfile.mkdtemp(dir=TMP)
        with open(f'{d}/c.jsonl', 'w') as f:
            f.write(json.dumps({'type': 'response_item', 'timestamp': at, 'payload': {'type': 'message', 'role': 'user', 'content': [
                {'type': 'input_text', 'text': '<image name=[Image #1]>'}, {'type': 'input_image', 'image_url': 'data:image/png;base64,' + B64(png(9, 9, 400_000))}, {'type': 'input_text', 'text': '</image>'},
                {'type': 'input_text', 'text': 'a heavy one'}]}}) + '\n')
        self.assertEqual([(i['who'], i['text'], 'pics' in i) for i in S.transcript_items(f'{d}/c.jsonl')], [('user', 'a heavy one', False)])

    def test_a_session_s_pictures_on_its_page_kept_or_read_from_the_file(self):
        d = tempfile.mkdtemp(dir=TMP)
        path, at, mine, shot = f'{d}/pics.jsonl', '2026-11-19T10:00:00.000Z', png(640, 480), jpeg(1280, 800, 400_000)  # (the screenshot's line is longer than a line read whole)
        lines = [json.dumps({'type': 'user', 'timestamp': at, 'message': {'role': 'user', 'content': [{'type': 'text', 'text': 'look at this'}, CC_PIC(mine)]}}),
                 json.dumps({'type': 'assistant', 'timestamp': at, 'message': {'role': 'assistant', 'content': [{'type': 'tool_use', 'name': 'Read', 'input': {'file_path': '/t/shot.jpg'}}]}}),
                 json.dumps({'type': 'user', 'timestamp': at, 'message': {'role': 'user', 'content': [{'type': 'tool_result', 'content': [CC_PIC(shot, 'jpeg')]}]}}),
                 self.line('assistant', 'I see it.', at)]
        with open(path, 'w') as f:
            f.write('\n'.join(lines) + '\n')
        deck = type('D', (), {n: getattr(S.Deck, n) for n in ('keep_talk', 'keep_whole', 'keep_again', 'kept_items', 'kept_said', 'kept_pic')})()
        deck.book, deck.keep_lock, deck.items = S.K.Book(f'{d}/sessions.db'), threading.RLock(), {}
        deck.book.learn([{'kind': 'claude', 'conv': 'pics-1', 'path': path, 'folder': d, 'began': 1_700_000_000, 'at': 1_700_000_400, 'title': 'pics'}])
        kid = deck.book.all()[0]['id']
        items, _ = deck.kept_said(kid, 200)
        self.assertEqual([(i['who'], i['text'], i.get('n'), [sorted(p) for p in i.get('pics') or []]) for i in items],
                         [('user', 'look at this', 1, [['h', 'ht', 't', 'w']]), ('tool', 'Read(/t/shot.jpg)', None, []), ('tool', '', 3, [['h', 'ht', 't', 'w']]), ('assistant', 'I see it.', None, [])])
        h1, h3 = items[0]['pics'][0]['h'], items[2]['pics'][0]['h']
        self.assertEqual((deck.kept_pic(kid, 1, 1, 0, h1), deck.kept_pic(kid, 1, 3, 0, h3), deck.kept_pic(kid, 1, 3, 0)), (('png', mine), ('jpeg', shot), ('jpeg', shot)))
        # not another picture's digest, not one past the last, not an item with none, not another session
        self.assertEqual([deck.kept_pic(kid, 1, 1, 0, h3), deck.kept_pic(kid, 1, 1, 1, h1), deck.kept_pic(kid, 1, 2, 0), deck.kept_pic(kid, 1, 9, 0), deck.kept_pic('s-none', 1, 1, 0), deck.kept_pic(kid, 1, 1, -1)], [None] * 6)
        self.assertEqual(os.listdir(f'{d}/pics/{kid}'), [f'{h1}.png'])  # (the person's own is kept with the record)
        # a copy made before pictures were kept is made again from the file, pictures and all
        with deck.book.tx() as c:
            c.execute("DELETE FROM said WHERE text = ''")
            c.execute("UPDATE said SET pics = ''")
            c.execute('UPDATE reads SET v = 2')
        self.assertEqual(([i.get('pics') for i in deck.book.said(kid)], len(deck.book.stale())), ([None] * 3, 1))
        deck.keep_again()
        self.assertEqual((deck.book.stale(), [len(i.get('pics') or []) for i in deck.book.said(kid)], deck.kept_pic(kid, 1, 3, 0, h3)), ([], [1, 0, 1, 0], ('jpeg', shot)))
        # the file written anew: what a step showed is gone with it (never another file's bytes); the person's own is still there
        with open(path, 'w') as f:
            f.write(self.line('user', 'x' * (len(lines[0]) + len(lines[1]) + len(lines[2]) + 99), at) + '\n')
        self.assertEqual((deck.kept_pic(kid, 1, 3, 0, h3), deck.kept_pic(kid, 1, 1, 0, h1)), (None, ('png', mine)))
        os.remove(path)
        self.assertEqual((deck.kept_pic(kid, 1, 3, 0, h3), deck.kept_pic(kid, 1, 1, 0, h1)), (None, ('png', mine)))
        # deleted for good, its pictures go with it
        deck.book.set(kid, archived=True)
        deck.book.drop(kid)
        self.assertEqual((os.path.exists(f'{d}/pics/{kid}'), deck.kept_pic(kid, 1, 1, 0, h1)), (False, None))

    def test_the_whole_of_a_long_conversation_on_asking_and_an_old_copy_made_again(self):
        d = tempfile.mkdtemp(dir=TMP)
        path, t = f'{d}/long.jsonl', lambda i: time.strftime('%Y-%m-%dT%H:%M:%S.000Z', time.gmtime(1_700_000_000 + i))
        early = [x for i in range(60) for x in (self.line('user', f'early ask {i}', t(2 * i)), self.line('assistant', f'early answer {i}', t(2 * i + 1)))]
        fill = [json.dumps({'type': 'user', 'message': {'role': 'user', 'content': [{'type': 'tool_result', 'content': 'x' * 250_000}]}, 'timestamp': t(200)})] * 28  # (7 MB of tool output: no words)
        late = [x for i in range(20) for x in (self.line('user', f'late ask {i}', t(300 + 3 * i)), self.mid(f'late aside {i}', t(301 + 3 * i)), self.line('assistant', f'late answer {i}', t(302 + 3 * i)))]
        with open(path, 'w') as f:
            f.write('\n'.join(early + fill + late) + '\n')
        deck = type('D', (), {n: getattr(S.Deck, n) for n in ('keep_talk', 'keep_whole', 'keep_again', 'kept_items', 'kept_said')})()
        deck.book, deck.keep_lock, deck.items = S.K.Book(f'{d}/sessions.db'), threading.RLock(), {}
        self.assertEqual(deck.book.learn([{'kind': 'claude', 'conv': 'long-1', 'path': path, 'folder': d, 'began': 1_700_000_000, 'at': 1_700_000_400, 'title': 'long'}]), 1)
        kid = deck.book.all()[0]['id']

        # first met, a long file is read from near its end: the page has the last of it, and is told there is more
        items, more = deck.kept_said(kid, 200)
        self.assertEqual(([i['text'] for i in items[:3]], len(items), more), (['late ask 0', 'late aside 0', 'late answer 0'], 60, True))
        self.assertEqual((items[1]['who'], deck.book.said_n(kid)), ('user', (60, [path])))
        self.assertEqual(deck.kept_said(kid, 50)[1], True)
        # asked for more than the record holds: the file is read whole, once, and its words are in order
        items, more = deck.kept_said(kid, 600)
        self.assertEqual(([i['text'] for i in items[:2]], [i['text'] for i in items[118:122]], len(items), more), (['early ask 0', 'early answer 0'], ['early ask 59', 'early answer 59', 'late ask 0', 'late aside 0'], 180, False))
        self.assertEqual((deck.book.said_n(kid), deck.book.reading(path)['off'], len(deck.book.find('late aside 7'))), ((180, []), os.path.getsize(path), 1))
        items, more = deck.kept_said(kid, 50)  # (the last fifty, and more before them)
        self.assertEqual((len(items), items[-1]['text'], more), (50, 'late answer 19', True))
        # what is written after that goes after it, as before
        with open(path, 'a') as f:
            f.write(self.line('user', 'one more', t(400)) + '\n')
        self.assertEqual([i['text'] for i in deck.kept_said(kid, 600)[0][-2:]], ['late answer 19', 'one more'])

        # a copy an older reading made (here: one that passed over the words sent mid-turn) is made again from the file
        with deck.book.tx() as c:
            c.execute("DELETE FROM said WHERE text LIKE 'late aside%'")
            c.execute('UPDATE reads SET v = 0')
        self.assertEqual((deck.book.said_n(kid)[0], len(deck.book.stale())), (161, 1))
        deck.keep_again()
        self.assertEqual((deck.book.said_n(kid)[0], deck.book.stale(), [i['text'] for i in deck.kept_said(kid, 600)[0][-3:]]), (181, [], ['late aside 19', 'late answer 19', 'one more']))
        # so is one that kept more than this reading does (what the harness wrote in the person's place): fewer items is not a file cut short
        with deck.book.tx() as c:
            c.executemany("INSERT INTO said (kept, seg, n, who, text, at) VALUES (?, 1, ?, 'user', 'This session is being continued from a previous conversation …', 1)", [(kid, 5000 + i) for i in range(9)])
            c.execute('UPDATE reads SET v = 0')
        self.assertEqual(deck.book.said_n(kid)[0], 190)
        deck.keep_again()
        self.assertEqual((deck.book.said_n(kid)[0], deck.book.stale(), len(deck.book.find('being continued'))), (181, [], 0))
        # a file cut short since it was read has less than the copy: the copy stays as it is
        with open(path, 'w') as f:
            f.write(self.line('user', 'written anew', t(500)) + '\n')
        with deck.book.tx() as c:
            c.execute('UPDATE reads SET v = 0')
        deck.keep_again()
        self.assertEqual((deck.book.stale(), deck.book.said_n(kid)[0], deck.kept_said(kid, 600)[0][0]['text']), ([], 181, 'early ask 0'))
        # a file that is gone keeps the copy it has, and is not tried again
        with deck.book.tx() as c:
            c.execute('UPDATE reads SET v = 0, clipped = 1')
        os.remove(path)
        deck.keep_again()
        self.assertEqual((deck.book.stale(), deck.book.said_n(kid), deck.kept_said(kid, 600)[1]), ([], (181, []), False))


class Tidying(unittest.TestCase):
    """Tasks nobody has touched for long: put aside, then archived; what the person set, and what a session is on, stay."""

    def test_long_untouched_tasks_are_put_aside_and_archived(self):
        A, day, now = S.A, 86400, time.time()
        sc = {'scope': 'p-tidy', 'scope_name': 'tidy'}
        mk = lambda title, status, age, who='summary', session=None: (lambda tid: (A.task_do({'do': 'set', 'who': who, 'id': tid, 'status': status, 'at': now - age * day,
                                                                                               **({'session': session} if session else {})}), tid)[1])(
            A.task_do({'do': 'add', 'who': 'summary', **sc, 'title': title, 'at': now - age * day}))
        old_wait, new_wait = mk('waited long', 'waiting', 9), mk('waited a little', 'waiting', 2)
        held = mk('the person says it waits', 'waiting', 9, who='person')
        on_it = mk('someone is on it', 'waiting', 9, session={'name': 'work-1', 'sid': 'claude:abc', 'kind': 'claude'})
        old_doing, done_long, done_now = mk('left half done', 'doing', 20), mk('finished long ago', 'done', 10), mk('finished today', 'done', 0)
        deck = type('D', (), {'cfg': {}, 'said': [], 'note': lambda self, text, ok=True: self.said.append(text)})()
        got = S.Deck.tasks_sweep(deck, [session()], now)
        st = lambda tid: (A.task_get(tid)['status'], bool(A.task_get(tid)['archived']))
        self.assertEqual([st(x) for x in (old_wait, new_wait, held, on_it, old_doing, done_long, done_now)],
                         [('backlog', False), ('waiting', False), ('waiting', False), ('waiting', False), ('backlog', False), ('done', True), ('done', False)])
        self.assertEqual((got, len(deck.said)), ((2, 1), 1))
        self.assertEqual(S.Deck.tasks_sweep(deck, [session()], now), (0, 0))  # (once tidied, nothing more to do)
        self.assertEqual(S.Deck.tasks_sweep(deck, [session()], now + 31 * day)[1], 3)  # (put aside for a month, ended for a week: put away)
        self.assertEqual(st(old_wait), ('backlog', True))
        self.assertEqual(S.Deck.task_shown({'status': 'backlog'}, []), 'backlog')
        self.assertEqual(S.Deck.task_shown({'status': 'backlog'}, [session(state='working')]), 'working')  # (a session at work on it: that shows)
        shown = [x['id'] for x in A.tasks_query(closed=True)]
        self.assertTrue(new_wait in shown and old_wait not in shown and old_wait in [x['id'] for x in A.tasks_query(closed=True, archived=True)])



class Waking(unittest.TestCase):
    """Mail that should not wait wakes an idle reader, is tried again while it stays unread, and is the person's to ask for."""

    def setUp(self):
        self.old = (S.DRY, S.in_view, S.A.wake_codex)
        S.DRY, self.seen, self.queued, self.queue_ok = False, False, [], True
        S.in_view = lambda loc: self.seen
        S.A.wake_codex = lambda e, text: (self.queued.append((e['session'], text)) or self.queue_ok, '')

    def tearDown(self):
        S.DRY, S.in_view, S.A.wake_codex = self.old

    def deck(self, *rows):
        d = type('D', (), {n: getattr(S.Deck, n) for n in ('wake', 'wake_how', 'wake_for', 'mind', 'act', 'WAKE_GAP', 'WAKE_REST', 'WAKE_MAX')})()
        d.all, d.typed, d.notes, d.can_type = list(rows), [], [], True
        d.type_in = lambda s, text, enter: (d.typed.append(s['name']) or d.can_type, '')
        d.note = lambda text, ok=True: d.notes.append(text)
        d.find = lambda sid: next((x for x in d.all if x['id'] == sid), None)
        d.prev, d.stopped, d.waking, d.checked, d.lock_seen = {}, {}, {}, {}, None
        d.call_in, d.watch, d.route = (lambda: None), (lambda *a: None), (lambda r, ss: [])
        return d

    @staticmethod
    def row(name, state='idle', kind='claude', loc=PANE, **more):
        return {'id': f'{kind}:{name}', 'name': name, 'kind': kind, 'state': state, 'session': f'conv-{name}', 'loc': loc, 'prompting': state == 'waiting', **more}

    def test_what_sessions_leave_to_be_shown_is_read_with_care_and_never_stops_the_look(self):
        d, shown, routed = self.deck(self.row('wk-idle')), [], []
        d.show_page = lambda r, ss: (shown.append(r.get('url')), {}['boom'] if str(r.get('url')).endswith('/boom') else None)[1]
        d.route = lambda r, ss: (routed.append(r['text']), [])[1]
        home = os.path.dirname(S.A.path('shows', 'x'))
        shutil.rmtree(home, ignore_errors=True), os.makedirs(home)
        self.addCleanup(shutil.rmtree, home, True)
        def put(name, data):
            with open(os.path.join(home, name), 'wb') as f:
                f.write(data)
        ok = lambda u: json.dumps({'from': 'a', 'url': u}).encode()
        put('01.json', ok('http://127.0.0.1:1/'))
        put('02.json', b'[' * 100000 + b']' * 100000)  # (nested without end)
        for i, junk in enumerate((b'[1, 2]', b'"text"', b'7', b'true', b'null', b'not json', b'\xff\xfe\x00', b'')):
            put(f'03-{i}.json', junk)
        put('04.json', ok('http://127.0.0.1:1/' + 'a' * 9000))  # (more than a request to show a page is: not read)
        os.mkdir(os.path.join(home, '05.json'))                 # (not a file)
        with open(os.path.join(home, 'elsewhere.txt'), 'wb') as f:
            f.write(ok('http://127.0.0.1:1/linked'))
        os.symlink(os.path.join(home, 'elsewhere.txt'), os.path.join(home, '06.json'))  # (a file by way of another name: not opened)
        put('07.json', ok('http://127.0.0.1:1/boom'))           # (one that taking up fails on)
        put('08.json', ok('http://127.0.0.1:2/'))
        S.A.put(S.A.path('route', 'r1.json'), {'from': 'x', 'text': 'to all'})
        d.mind()
        self.assertEqual((shown, routed, sorted(os.listdir(home)), len(d.notes)), (['http://127.0.0.1:1/', 'http://127.0.0.1:1/boom', 'http://127.0.0.1:2/'], ['to all'], ['05.json', 'elsewhere.txt'], 1))
        d.mind()  # (the next look: nothing of it again, and nothing in its way)
        self.assertEqual((len(shown), len(d.notes)), (3, 1))
        del shown[:]
        for i in range(45):  # (a great many at once: so many at a look, the rest at the next)
            put(f'm{i:02}.json', ok(f'http://127.0.0.1:{3000 + i}/'))
        d.mind()
        self.assertEqual((len(shown), shown[0], len(os.listdir(home)) - 2), (S.SHOWS_A_LOOK, 'http://127.0.0.1:3000/', 45 - S.SHOWS_A_LOOK))
        d.mind(), d.mind()
        self.assertEqual((len(shown), len(os.listdir(home)) - 2), (45, 0))

    def test_who_is_woken_and_why_not(self):
        d = self.deck(self.row('wk-idle'), self.row('wk-busy', 'working'), self.row('wk-menu', 'waiting'), self.row('wk-far', loc=None), self.row('wk-left', 'ended'))
        why = lambda n, **k: d.wake_how(n, **k)
        self.assertEqual([why(n) for n in ('wk-none', 'wk-left', 'wk-busy', 'wk-menu', 'wk-far')],
                         [(False, 'gone'), (False, 'gone'), (False, 'working'), (False, 'prompt'), (False, 'unreachable')])
        self.assertEqual(d.typed, [], 'none of those was typed into')
        self.seen = True  # (its pane is on a screen: someone there may be typing)
        self.assertEqual((why('wk-idle'), d.typed), ((False, 'in view'), []))
        self.assertEqual((why('wk-idle', asked=True), d.typed), ((True, ''), ['wk-idle']), 'the person asked for it: typed all the same')
        self.seen, d.can_type = False, False
        self.assertEqual(why('wk-idle'), (False, 'failed'))
        d.can_type = True
        self.assertEqual((d.wake('wk-idle'), d.wake('wk-busy')), (True, False))

    def test_a_codex_thread_keeps_its_mail_when_the_queue_fails(self):
        A, d = S.A, self.deck(self.row('wk-cx', kind='codex', loc=None))
        A.send('lead', 'wk-cx', 'a note, by the way', 'fyi')
        A.send('lead', 'wk-cx', 'which branch?')
        self.queue_ok = False
        self.assertEqual((d.wake_how('wk-cx'), len(A.take('wk-cx', peek=True))), ((False, 'failed'), 2), 'not handed over: it still waits')
        self.queue_ok = True
        self.assertEqual((d.wake_how('wk-cx'), A.take('wk-cx', peek=True)), ((True, ''), []))
        self.assertTrue(self.queued[-1][0] == 'conv-wk-cx' and 'which branch?' in self.queued[-1][1] and 'a note, by the way' in self.queued[-1][1])
        n = len(self.queued)
        self.assertEqual((d.wake_how('wk-cx'), len(self.queued)), ((True, ''), n), 'nothing waits: nothing queued')

    def test_waking_is_tried_again_while_the_mail_waits(self):
        d = self.deck(self.row('wk-again'))
        self.seen = True
        self.assertEqual((d.wake_for('wk-again', 1000), d.typed), (False, []))  # (on a screen: not this time)
        self.seen = False
        self.assertEqual((d.wake_for('wk-again', 1010), d.typed), (False, []), 'not sooner than the gap')
        self.assertEqual((d.wake_for('wk-again', 1021), d.typed), (True, ['wk-again']))
        self.assertEqual((d.wake_for('wk-again', 1100), len(d.typed)), (False, 1), 'it has two minutes to take its mail')
        self.assertEqual((d.wake_for('wk-again', 1142), len(d.typed)), (True, 2), 'still unread: once more')
        t = 1142
        for _ in range(d.WAKE_MAX - 2):
            t += d.WAKE_REST + 1
            self.assertTrue(d.wake_for('wk-again', t))
        t += d.WAKE_REST + 1
        self.assertEqual((d.wake_for('wk-again', t), d.wake_for('wk-again', t + 60), len(d.typed), len(d.notes)), (False, False, d.WAKE_MAX, 1), 'no more this hour, said once')
        self.assertEqual((d.wake_for('wk-again', t + 3700), len(d.typed)), (True, d.WAKE_MAX + 1), 'an hour on, it may be woken again')

    def test_a_note_wakes_nobody_until_it_is_made_one_to_act_on(self):
        A, d = S.A, self.deck(self.row('wk-note'), self.row('wk-ask'))
        A.send('lead', 'wk-note', 'merged, by the way')
        d.mind()
        self.assertEqual(d.typed, [], 'a note waits for its next turn')
        A.send('lead', 'wk-ask', 'please take the release over', 'wake')
        d.mind()
        self.assertEqual(d.typed, ['wk-ask'])
        self.assertEqual(A.wake_mail('lead', 'wk-note'), 1)
        d.mind()
        self.assertEqual(d.typed, ['wk-ask', 'wk-note'], 'the one just woken rests; the note made urgent wakes its reader')
        for n in ('wk-note', 'wk-ask'):
            A.take(n)

    def test_the_person_wakes_one_from_its_page(self):
        d = self.deck(self.row('wk-page'), self.row('wk-work', 'working'))
        self.seen = True
        ok, msg = d.act('wake', {'id': 'claude:wk-page'})
        self.assertTrue(ok and msg and d.typed == ['wk-page'], (ok, msg, d.typed))
        self.assertEqual(d.wake_for('wk-page', time.time() + 5), False, 'the deck does not wake it again right after')
        ok, msg = d.act('wake', {'id': 'claude:wk-work'})
        self.assertTrue(not ok and msg and d.typed == ['wk-page'])
        self.assertEqual(d.act('wake', {'id': 'claude:nobody'})[0], False)



class Accounts(unittest.TestCase):
    """The account a session runs on — who, the plan, how much of each window is used, the agent's version — read from
    the agents' own files."""

    def setUp(self):
        self.d = tempfile.mkdtemp(dir=TMP)
        self.env = os.environ.get('CODEX_HOME')
        os.environ['CODEX_HOME'] = f'{self.d}/codex'
        os.makedirs(f'{self.d}/codex/sessions/2026/11/20')

    def tearDown(self):
        os.environ.pop('CODEX_HOME', None) if self.env is None else os.environ.__setitem__('CODEX_HOME', self.env)

    def conf(self, name, account, cred=None, settings=None):
        c = f'{self.d}/{name}'
        os.makedirs(c)
        for f, v in (('.claude.json', account and {'oauthAccount': account, 'numStartups': 3}), ('.credentials.json', cred and {'claudeAiOauth': cred}), ('settings.json', settings)):
            if v is not None:
                with open(f'{c}/{f}', 'w') as o:
                    json.dump(v, o)
        return c

    def test_who_claude_code_is_signed_in_as_and_on_what_plan(self):
        named = self.conf('a', {'emailAddress': 'a@example.com', 'displayName': 'Ann', 'planDisplayName': 'Ultra', 'organizationType': 'claude_max', 'organizationRateLimitTier': 'default_claude_max_20x'})
        team = self.conf('b', {'emailAddress': 'b@example.com', 'fullName': 'Bo Li', 'planDisplayName': None, 'organizationType': 'claude_team',
                               'organizationRateLimitTier': 'default_raven', 'userRateLimitTier': 'default_claude_max_5x'})
        byfile = self.conf('c', {'emailAddress': 'c@example.com'}, cred={'subscriptionType': 'pro', 'rateLimitTier': 'default_claude_ai', 'accessToken': 'never shown'})
        self.assertEqual(S.claude_account(named), {'who': 'a@example.com', 'name': 'Ann', 'plan': 'Ultra'})
        self.assertEqual(S.claude_account(team), {'who': 'b@example.com', 'name': 'Bo Li', 'plan': 'Team 5x'})
        self.assertEqual(S.claude_account(byfile), {'who': 'c@example.com', 'name': '', 'plan': 'Pro'})
        self.assertEqual((S.claude_account(self.conf('d', None)), S.claude_account(self.conf('e', {})), S.claude_account(f'{self.d}/nowhere')), ({}, {}, {}))

    def test_claude_codes_limits_as_its_status_line_was_told(self):
        A, now, conf = S.A, 1_800_000_000, f'{self.d}/x'
        f = os.path.join(A.HOME, 'limits', f'claude-{S.hashlib.sha1(conf.encode()).hexdigest()[:10]}.json')
        os.makedirs(os.path.dirname(f), exist_ok=True)
        with open(f, 'w') as o:
            json.dump({'at': now - 40, 'windows': {'five_hour': {'used_percentage': 37.26, 'resets_at': now + 600}, 'seven_day': {'used_percentage': 62, 'resets_at': now + 9000}}}, o)
        self.assertEqual(S.claude_limits(conf, now), ([{'k': '5h', 'mins': 300, 'pct': 37.3, 'resets': now + 600}, {'k': '7d', 'mins': 10080, 'pct': 62.0, 'resets': now + 9000}], now - 40))
        self.assertEqual(S.claude_limits(conf, now + 700)[0], [{'k': '7d', 'mins': 10080, 'pct': 62.0, 'resets': now + 9000}], 'a window whose time has come has started anew')
        self.assertEqual((S.claude_limits(conf, now + 9001), S.claude_limits(f'{self.d}/unheard', now)), (([], 0), ([], 0)))

    def test_who_codex_is_signed_in_as_and_its_limits_from_its_files(self):
        b64 = lambda d: base64.urlsafe_b64encode(json.dumps(d).encode()).decode().rstrip('=')
        def auth(v):
            with open(f'{self.d}/codex/auth.json', 'w') as o:
                json.dump(v, o)
        self.assertEqual(S.codex_account(), {})
        auth({'OPENAI_API_KEY': 'sk-x', 'tokens': None})
        self.assertEqual(S.codex_account()['plan'], 'API key')
        auth({'tokens': {'id_token': '.'.join([b64({'alg': 'x'}), b64({'email': 'c@example.com', 'name': 'Cy', 'https://api.openai.com/auth': {'chatgpt_plan_type': 'pro'}}), 'sig']), 'access_token': 'never shown'}})
        self.assertEqual(S.codex_account(), {'who': 'c@example.com', 'name': 'Cy', 'plan': 'Pro'})
        auth({'tokens': {'id_token': 'not.a.token'}})
        self.assertEqual(S.codex_account(), {})
        # the limits: the newest word among the conversation files; a window by its length; one whose time has come is left out
        now = S.calendar.timegm((2026, 11, 20, 12, 0, 0))
        def roll(name, hhmm, limits, more=''):
            with open(f'{self.d}/codex/sessions/2026/11/20/rollout-2026-11-20T{name}.jsonl', 'w') as o:
                o.write(json.dumps({'type': 'session_meta', 'payload': {'id': name, 'cli_version': '0.169.1'}}) + '\n'
                        + json.dumps({'type': 'event_msg', 'timestamp': f'2026-11-20T{hhmm}:00.000Z', 'payload': {'type': 'token_count', 'rate_limits': limits}}) + '\n' + more)
        self.assertEqual(S.codex_limits(now), ([], 0))
        roll('09-00-00-old', '09:00', {'primary': {'used_percent': 80.0, 'window_minutes': 300, 'resets_at': now + 60}, 'secondary': None})
        roll('11-00-00-new', '11:30', {'primary': {'used_percent': 9.0, 'window_minutes': 10080, 'resets_at': now + 5000}, 'secondary': {'used_percent': 31.5, 'window_minutes': 300, 'resets_in_seconds': 3600},
                                       'plan_type': 'pro'}, more=json.dumps({'type': 'response_item', 'payload': {'type': 'message', 'role': 'assistant', 'content': []}}) + '\n')
        at = now - 1800
        self.assertEqual(S.codex_limits(now), ([{'k': '5h', 'mins': 300, 'pct': 31.5, 'resets': at + 3600}, {'k': '7d', 'mins': 10080, 'pct': 9.0, 'resets': now + 5000}], at))
        self.assertEqual(S.codex_limits(now + 1801)[0], [{'k': '7d', 'mins': 10080, 'pct': 9.0, 'resets': now + 5000}])
        roll('11-45-00-odd', '11:45', {'primary': {'used_percent': 5, 'window_minutes': 4320, 'resets_at': now + 9}, 'secondary': {'used_percent': 6, 'window_minutes': 90}})
        self.assertEqual([(w['k'], w['pct']) for w in S.codex_limits(now)[0]], [('2h', 6.0), ('3d', 5.0)])

    def test_the_version_of_the_agent_that_ran_a_conversation(self):
        cc = f'{self.d}/cc.jsonl'
        with open(cc, 'w') as o:
            o.write(json.dumps({'type': 'assistant', 'version': '2.1.326', 'effort': 'high', 'message': {'role': 'assistant', 'model': 'claude-fable-5-2', 'usage': {'speed': 'standard'}}}) + '\n')
        self.assertEqual(S.conv_meta(cc, 'claude'), {'model': 'claude-fable-5-2', 'effort': 'high', 'speed': 'standard', 'ver': '2.1.326'})
        cx = f'{self.d}/cx.jsonl'
        with open(cx, 'w') as o:
            o.write(json.dumps({'type': 'session_meta', 'payload': {'id': 'cx-1', 'cli_version': '0.169.1'}}) + '\n'
                    + json.dumps({'type': 'turn_context', 'payload': {'model': 'gpt-6.2-sol', 'effort': 'high'}}) + '\n')
        self.assertEqual(S.conv_meta(cx, 'codex'), {'model': 'gpt-6.2-sol', 'effort': 'high', 'ver': '0.169.1'})
        self.assertEqual(S.conv_meta(f'{self.d}/none.jsonl', 'codex'), {})

    def test_an_idle_session_s_old_figure_does_not_overwrite_a_newer_one(self):
        home, now = tempfile.mkdtemp(prefix='sturnus-lim-'), time.time()
        def tell(pct, resets, who, age):  # (one session's status line, told this at its last answer, AGE seconds ago)
            path = f'{home}/{who}.jsonl'
            with open(path, 'a'):
                os.utime(path, (now - age, now - age))
            told = {'rate_limits': {'seven_day': {'used_percentage': pct, 'resets_at': resets}}, 'transcript_path': path, 'version': '2.1.332', 'model': {'display_name': 'M'}}
            r = subprocess.run([sys.executable, os.path.join(HERE, 'amail'), 'statusline', ''], input=json.dumps(told), capture_output=True, text=True, timeout=20,
                               env={**os.environ, 'AMAIL_HOME': home, 'CLAUDE_CONFIG_DIR': ''})
            self.assertEqual((r.returncode, r.stdout.strip()), (0, f'M · 7d {pct}%'))  # (its own line says what it was told, as before)
            with open(f'{home}/limits/claude-default.json') as f:
                return json.load(f)['windows']['seven_day']['used_percentage']
        week = now + 3 * 86400
        self.assertEqual([tell(21, week, 'busy', 5), tell(3, week, 'idle-a', 40000), tell(15, week, 'idle-b', 9000)], [21, 21, 21])  # (all three redraw; two were told long ago)
        self.assertEqual(tell(22, week, 'idle-b', 9000), 22)  # (a higher figure in the same window is the truer one, whoever has it)
        self.assertEqual(tell(20, week, 'busy', 0), 20)  # (a lower one only from the session heard from most lately)
        self.assertEqual(tell(90, now - 60, 'idle-a', 40000), 20)  # (a window whose time has come)
        self.assertEqual(tell(2, week + 7 * 86400, 'busy', 0), 2)  # (a new window begins low)
        self.assertEqual(tell(60, week, 'idle-a', 40000), 2)  # (… and the window before it is an idle session's memory)
        lim, at = S.claude_limits(now=now)  # (the deck reads the same file, by its own mailbox: here another one)
        self.assertEqual(S.A.get(f'{home}/limits/claude-default.json')['windows']['seven_day']['resets_at'], week + 7 * 86400)

    def test_the_accounts_as_the_page_is_given_them(self):
        conf = self.conf('z', {'emailAddress': 'z@example.com', 'displayName': 'Zed', 'planDisplayName': 'Max'},
                         settings={'statusLine': {'type': 'command', 'command': 'python3 ~/.claude/statusline.py'}})
        d = type('D', (), {'accounts_view': S.Deck.accounts_view})()
        d.accts, d.accts_at, d.acct_confs, d.latest, d.latest_at = {}, 0, {'claude:zz': conf}, {'claude': '2.1.330'}, time.time()
        v = d.accounts_view(time.time())
        self.assertEqual({k: v['claude:zz'][k] for k in ('kind', 'who', 'name', 'plan', 'limits', 'at', 'src', 'tap', 'latest')},
                         {'kind': 'claude', 'who': 'z@example.com', 'name': 'Zed', 'plan': 'Max', 'limits': [], 'at': 0, 'src': 'statusline', 'tap': 'off', 'latest': '2.1.330'})
        self.assertNotIn('codex', v, 'nobody signed in to Codex here')
        d.acct_confs = {}
        self.assertIs(d.accounts_view(time.time() + 5), v, 'not read again within 15 seconds')
        self.assertNotIn('claude:zz', d.accounts_view(time.time() + 16))


    def test_what_claude_code_cost_is_added_up_by_sign_in_and_the_agents_here_are_listed(self):
        home, was, which = S.A.HOME, dict(S._costs), S.shutil.which
        S.A.HOME = f'{self.d}/mail'
        os.makedirs(f'{S.A.HOME}/costs')
        S._costs.update(at=0.0, swept=0.0, got={})
        try:
            now = time.time()
            day = lambda back: time.strftime('%Y-%m-%d', time.localtime(now - back * 86400))
            def note(sid, conf, days, age=0):
                f = f'{S.A.HOME}/costs/claude-{sid}.json'
                with open(f, 'w') as o:
                    json.dump({'at': now - age, 'config': conf, 'total': 1.0, 'days': days}, o)
                os.utime(f, (now - age, now - age))
                return f
            note('sess-a', '', {day(0): 1.5, day(3): 2.0, day(20): 4.0, day(40): 9.0})
            note('sess-b', '', {day(0): 0.25, 'junk': 'x', day(1): -3, day(2): True, day(4): 1e9})  # (what is no sum of money is passed over)
            note('sess-c', '/x/other', {day(6): 7.0}, age=3600)
            old = note('sess-old', '', {day(50): 99.0}, age=50 * 86400)
            with open(f'{S.A.HOME}/costs/claude-bad.json', 'w') as o:
                o.write('not json')
            got = S.claude_costs(now)
            self.assertEqual({k: (v['today'], v['week'], v['month']) for k, v in got.items()}, {'': (1.75, 3.75, 7.75), '/x/other': (0.0, 7.0, 7.0)})
            self.assertEqual((abs(got['']['at'] - now) < 2, abs(got['/x/other']['at'] - (now - 3600)) < 2, os.path.exists(old)), (True, True, False))  # (a note not written to for 45 days is taken away)
            note('sess-new', '', {day(0): 5.0})
            self.assertIs(S.claude_costs(now + 5), got, 'not read again within 15 seconds')
            self.assertEqual(S.claude_costs(now + 16)['']['today'], 6.75)
            # ---- with the accounts: a sign-in has what its sessions cost; a Claude Code that runs by a key, with no sign-in to read, is there by what it cost
            conf = self.conf('k', {'emailAddress': 'k@example.com', 'displayName': 'Kay', 'planDisplayName': 'Max'})
            note('sess-k', conf, {day(0): 3.0})
            S._costs['at'] = 0.0
            d = type('D', (), {'accounts_view': S.Deck.accounts_view, 'agents_view': S.Deck.agents_view})()
            d.accts, d.accts_at, d.latest, d.latest_at = {}, 0, {'claude': '2.1.330', 'pi': '0.9.2'}, time.time()
            d.acct_confs = {'claude:kk': conf, 'claude:key': '/x/other', 'claude:none': f'{self.d}/nobody'}
            v = d.accounts_view(time.time())
            self.assertEqual((v['claude:kk']['signed'], v['claude:kk']['who'], v['claude:kk']['cost']['today'], v['claude:kk']['cost']['month']), (True, 'k@example.com', 3.0, 3.0))
            self.assertEqual({k: v['claude:key'][k] for k in ('kind', 'signed', 'who', 'plan', 'limits')}, {'kind': 'claude', 'signed': False, 'who': '', 'plan': '', 'limits': []})
            self.assertEqual((v['claude:key']['cost']['week'], 'claude:none' in v), (7.0, False))  # (no sign-in and nothing spent: no account to show)
            # ---- the agents on this machine: those whose program is found, with the version each gives
            S.shutil.which = lambda exe, **kw: f'/bin/{exe}' if exe in ('claude', 'pi') else None
            self.assertEqual(d.agents_view(), [{'kind': 'claude', 'name': 'Claude Code', 'here': True, 'version': '2.1.330'}, {'kind': 'codex', 'name': 'Codex', 'here': False, 'version': ''},
                                               {'kind': 'cursor', 'name': 'Cursor', 'here': False, 'version': ''}, {'kind': 'pi', 'name': 'pi', 'here': True, 'version': '0.9.2'}])
        finally:
            S.A.HOME, S.shutil.which = home, which
            S._costs.clear()
            S._costs.update(was)


class Trial(unittest.TestCase):
    """A deck to try things on (STURNUS_DRY) ends no process: the sessions it shows may be the person's real ones (one
    given a copy of the real mailbox lists them), and a session at rest long enough is stopped with nobody asking."""

    def test_a_deck_to_try_things_on_ends_no_process(self):
        child = subprocess.Popen([sys.executable, '-c', 'import time; time.sleep(60)'])
        self.addCleanup(lambda: (child.poll() is None and child.kill(), child.wait()))
        d, closed = type('D', (), {'stop': S.Deck.stop})(), []
        d.notes = []
        d.note = lambda text, ok=True: d.notes.append(text)
        d.book = type('B', (), {'close': lambda self, kid, why: closed.append((kid, why))})()
        row = {'id': 'claude:tr', 'name': 'tr', 'kind': 'claude', 'pid': child.pid, 'pid_at': (S.A.proc(child.pid) or (0, 0, 0))[2]}
        old, S.DRY = S.DRY, True
        try:
            self.assertFalse(d.stop(row, 'k1'))
            time.sleep(.3)
            self.assertIsNone(child.poll(), 'its process is still there')
            self.assertEqual((closed, len(d.notes)), ([], 1), 'its terminal is not marked over, and the page is told nothing was ended')
            S.DRY = False  # (the deck in use does end it)
            self.assertTrue(d.stop(row, 'k1'))
            child.wait(5)
            self.assertEqual(closed, [('k1', 'stopped')])
        finally:
            S.DRY = old


@unittest.skipUnless(shutil.which('node'), 'needs node')
class Page(unittest.TestCase):
    """What the page's own script makes of an agent's Markdown and of what a search finds (web/*.js, run by node)."""

    @classmethod
    def setUpClass(cls):
        with open(os.path.join(HERE, 'web', 'app.js')) as f:
            app = f.read()
        with open(os.path.join(HERE, 'web', 'kept.js')) as f:
            kept = f.read()
        esc = app[app.index('const esc ='):].split('\n', 1)[0]
        md = app[app.index('// Markdown, as agents write it'):app.index('const clock = ts')]
        hits = kept[kept.index('function kHitRows('):kept.index('// (search: the workspaces and the sessions that last')]
        cls.js = (esc + '\n' + md + '\nconst tt = (zh, en) => zh;\n' + hits +
                  '\nconst a = JSON.parse(require("fs").readFileSync(0, "utf8"));'
                  '\nconsole.log(JSON.stringify(a.md ? a.md.map(x => md(x)) : kHitRows(a.hits, a.q)));')

    def run_js(self, arg):
        r = subprocess.run(['node', '-e', self.js], input=json.dumps(arg), capture_output=True, text=True, timeout=30)
        self.assertEqual(r.returncode, 0, r.stderr[-600:])
        return json.loads(r.stdout)

    def md(self, *texts):
        return [h[len('<div class="md">'):-len('</div>')] for h in self.run_js({'md': list(texts)})]

    def test_only_a_prompt_of_its_own_waits_on_the_person(self):
        with open(os.path.join(HERE, 'web', 'app.js')) as f:
            app = f.read()
        rule = app[app.index('function attention(s) {'):app.index('const titleOf =')]
        asking = next(l for l in app.split('\n') if l.startswith('const asking ='))
        js = ('const t = x => x;\n' + asking + '\n' + rule + '\nconst a = JSON.parse(require("fs").readFileSync(0, "utf8"));'
              '\nconsole.log(JSON.stringify(a.map(s => standing(s)[0])));')
        rows = [{'state': 'waiting'}, {'state': 'working', 'tool': 'AskUserQuestion', 'tool_at': 5, 'tool_end': 1},
                {'state': 'idle', 'status': 'waiting_user', 'needs_you': 'Pick a name', 'asks': [{'id': 'k'}]}, {'state': 'idle', 'status': 'review'},
                {'state': 'idle', 'status': 'blocked'}, {'state': 'working', 'needs_you': 'Look at it'}, {'state': 'waiting', 'stale': True}, {'state': 'ended'}]
        r = subprocess.run(['node', '-e', js], input=json.dumps(rows), capture_output=True, text=True, timeout=30)
        self.assertEqual(r.returncode, 0, r.stderr[-600:])
        self.assertEqual(json.loads(r.stdout), ['waiting', 'waiting', 'idle', 'idle', 'idle', 'working', 'idle', 'ended'],
                         'a summary\'s reading of its last words is no standing; a prompt of its own is')

    def test_the_desk_s_addresses_and_a_way_drawn_as_one_bar(self):
        with open(os.path.join(HERE, 'web', 'desk.js')) as f:
            desk = f.read()
        route = desk[desk.index('window.parseRoute = function () {'):desk.index('// ---------- what the deck knows of the matters')]
        bar = desk[desk.index('function dkBar('):desk.index('const dkStageName =')]
        js = ('const window = {}, location = { hash: "" }, K2 = { parseRoute: () => ({ name: "inside" }) };\nlet narrow = false; const phone = () => narrow;\n' + route + bar +
              '\nconst a = JSON.parse(require("fs").readFileSync(0, "utf8"));'
              '\nconst at = (h, n) => { location.hash = h; narrow = !!n; return window.parseRoute(); };'
              '\nconsole.log(JSON.stringify({ routes: a.routes.map(h => at(h)), phone: [at("#/desk", true), at("#/m/m-1/team", true), at("#/align", true), at("#/model", true)], bars: a.bars.map(([b, ships]) => dkBar(b, ships)) }));')
        r = subprocess.run(['node', '-e', js], input=json.dumps({'routes': ['#/desk', '#/m/m-1', '#/m/m-1/board', '#/m/m-1/w/s-9.1.42', '#/m/m-1/p/t%3At-5', '#/m/m-1/c/a58577c', '#/board', '#/said', '#/model', '#/', '#/k/s-9', '#/m/m-1/x/y'],
                                                                'bars': [[[], True], [[['wait', 1], ['done', 1], ['out', 30]], True], [[['done', 3]], False]]}), capture_output=True, text=True, timeout=30)
        self.assertEqual(r.returncode, 0, r.stderr[-600:])
        out = json.loads(r.stdout)
        self.assertEqual([(x['name'], x.get('id'), x.get('tab'), x.get('sel')) for x in out['routes']],
                         [('desk', None, None, None), ('matter', 'm-1', 'tree', None), ('matter', 'm-1', 'board', None), ('matter', 'm-1', 'tree', ['w', 's-9.1.42']), ('matter', 'm-1', 'tree', ['p', 't:t-5']),
                          ('matter', 'm-1', 'tree', ['c', 'a58577c']), ('matter', '', 'board', None), ('said', None, None, None), ('model', None, None, None), ('inside', None, None, None), ('inside', None, None, None), ('inside', None, None, None)])
        # (a phone has this frame's pages too)
        self.assertEqual([x['name'] for x in out['phone']], ['desk', 'team', 'sync', 'model'])
        self.assertEqual(out['bars'][0], '')
        stops = re.findall(r'var\(--dk-g-(\w+)\) (\d+)% (\d+)%', out['bars'][1])
        self.assertEqual(([s[0] for s in stops], stops[0][1], stops[-1][2]), (['wait', 'done', 'out'], '0', '100'))
        self.assertGreaterEqual(int(stops[0][2]), 15, 'one part among many is still seen')
        self.assertIn('var(--dk-g-out) 0% 100%', out['bars'][2], 'with no release, what is done is only done')

    def test_a_sync_s_answers_are_the_ones_handed_in_and_its_page_says_only_what_is_so(self):
        with open(os.path.join(HERE, 'web', 'desk.js')) as f:
            desk = f.read()
        page = desk[desk.index('function dkSyncState(id) {'):desk.index('function dkDrawSync() {')]
        js = r'''
const sent = [], toasts = []; let reply = async b => ({ ok: true }), got = async () => null, drawn = 0;
const document = { hidden: false }, DK = { sync: {} }, $ = () => ({ innerHTML: '' });
const esc = x => String(x).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;'), tt = (zh, en) => zh, toast = t => toasts.push(t), render = () => { drawn++; }, dkOn = () => true, dkFrame = x => x;
const dkHref = id => '#/m/' + id, dkDate = () => 'D', dkStageName = s => s, route = { id: 'm-1' }, I = { chev: '>' };
const dkAct = async b => { sent.push(JSON.parse(JSON.stringify(b))); return reply(b); }, dkGet = async path => got(path);
''' + page + r'''
const base = { id: 'm-1', title: 'App', now: 500, last: 0, check: 'aaaaaaaaaaaa', result: null, said: [], said_n: 0, commits: [], commits_n: 0, commits_more: false, tags: [], tags_n: 0, moved: [], moved_n: 0,
  decided: [], decided_n: 0, ideas: [], ideas_n: 0, open: [], ships: true, checks: [{ id: 'q0', kind: 'waiting', options: ['yes', 'no'] }, { id: 'q1', kind: 'release', tag: 'v1', options: ['released', 'unreleased', 'unsure'] }] };
(async () => {
  const out = {}, c = dkSyncState('m-1');
  dkSyncTake(c, base);
  // picked, and handed in: from then on the buttons change nothing, and what is shown is what the record was handed
  dkSyncAnswer(c, 'q0', 'yes');
  let done; reply = b => new Promise(r => { done = r; });
  const going = dkSyncCheck(c, 'm-1');
  dkSyncAnswer(c, 'q0', 'no'); dkSyncAnswer(c, 'q1', 'released'); dkSyncCheck(c, 'm-1');
  out.while = [c.answers, sent.length, /data-dk-ans="q0" data-o="yes" disabled/.test(dkSyncHtml(c.v, c)), /data-dk-check disabled/.test(dkSyncHtml(c.v, c))];
  done({ ok: true, check: 'aaaaaaaaaaaa', asked: 1, wrong: 0, moved: 0, results: [{ id: 'q0', kind: 'waiting', options: ['yes', 'no'], yours: 'yes', truth: 'yes', right: true, moved: false }] });
  await going;
  out.sent = sent.map(b => [b.do, b.check, b.answers]);
  dkSyncAnswer(c, 'q0', 'no');
  let html = dkSyncHtml(c.v, c);
  out.after = [c.answers, /class="dk-o on" data-dk-ans="q0" data-o="yes" disabled/.test(html), /class="dk-o on" data-dk-ans="q0" data-o="no"/.test(html), html.includes('1 题都和记录一样')];
  // a reading begun before the answers went in knows no result: it takes none away. Other questions: the answers were for nothing
  dkSyncTake(c, { ...base, now: 501 }); out.stale = !!c.result;
  dkSyncTake(c, { ...base, check: 'bbbbbbbbbbbb' }); out.other = [c.cid, c.answers, c.result];
  dkSyncTake(c, { ...base, check: 'bbbbbbbbbbbb', result: { asked: 0, wrong: 0, moved: 1, results: [{ id: 'q1', kind: 'release', tag: 'v1', options: ['released', 'unreleased', 'unsure'], yours: 'released', right: false, moved: true }] } });
  html = dkSyncHtml(c.v, c);
  out.moved = [html.includes('dk-q moved'), html.includes('这次没有可比的'), html.includes('记录里是')];
  // handed in and refused (the questions are gone): said so, and read anew
  const d = dkSyncState('m-2'); dkSyncTake(d, { ...base, id: 'm-2' }); dkSyncAnswer(d, 'q0', 'no');
  let reads = 0; got = async () => { reads++; return { ...base, id: 'm-2', check: 'cccccccccccc' }; };
  reply = async () => ({ ok: false, msg: 'changed' }); await dkSyncCheck(d, 'm-2'); await new Promise(r => setTimeout(r, 5));
  out.refused = [d.result, toasts.includes('changed'), reads, d.cid, d.answers];
  // asked to read anew while a reading is out (one from before the change): read once more after it
  const e = dkSyncState('m-3'); let n = 0, free; got = () => new Promise(r => { n++; free = () => r({ ...base, id: 'm-3', now: 500 + n }); });
  const first = dkLoadSync('m-3', true); dkLoadSync('m-3', true); free(); await new Promise(r => setTimeout(r, 5)); free(); await first; await new Promise(r => setTimeout(r, 5));
  out.again = [n, e.v.now];
  // what the page says: a number is how many there are; nothing is said to be still that the same page lists; an unknown decider is nobody's
  const v = { ...base, checks: [], check: '', tags: [{ name: 'v2', text: 'two', at: 1 }], tags_n: 1, open: [{ id: 't:a', title: 'still <open>', stage: 'doing' }] };
  dkSyncState('m-4').open = new Set(['open', 'tags']);  // (a list is a line with its number until it is pulled)
  out.folded = [dkSyncHtml(v, dkSyncState('m-x')).includes('still &lt;open&gt;'), dkSyncHtml(v, dkSyncState('m-x')).includes('data-dk-fold="open" aria-expanded="false"><b>开着的事</b><span class="n">1</span>')];
  html = dkSyncHtml(v, dkSyncState('m-4'));
  out.says = [html.includes('没有动静'), html.includes('没有开着的部分'), html.includes('这件事现在没有可对的题'), html.includes('still &lt;open&gt;'), html.includes('<open>')];
  const many = { ...base, moved: Array.from({ length: 30 }, (x, i) => ({ id: 't:' + i, title: 'p' + i, stage: 'doing', now: '', at: 1 })), moved_n: 31, commits_n: 3000, commits_more: true,
    decided: [{ what: 'x', by: '', task: 't1', in: 'T', at: 1 }, { what: 'y', by: 'agent', task: 't1', in: 'T', at: 1 }], decided_n: 2 };
  dkSyncState('m-5').open = new Set(['moved', 'decided']);
  html = dkSyncHtml(many, dkSyncState('m-5'));
  out.many = [html.includes('<b>31</b>'), html.includes('只列了最近 30 条，一共 31 条'), html.includes('<b>3,000+</b>'), (html.match(/替你定的/g) || []).length, html.includes('<span class="by ">定下来的</span>'), html.includes('没有动静')];
  console.log(JSON.stringify(out));
})();
'''
        r = subprocess.run(['node', '-e', js], capture_output=True, text=True, timeout=60)
        self.assertEqual(r.returncode, 0, r.stderr[-900:])
        out = json.loads(r.stdout)
        self.assertEqual(out['while'], [{'q0': 'yes'}, 1, True, True])
        self.assertEqual((out['sent'], out['after']), ([['check', 'aaaaaaaaaaaa', {'q0': 'yes'}]], [{'q0': 'yes'}, True, False, True]))
        self.assertEqual((out['stale'], out['other'], out['moved']), (True, ['bbbbbbbbbbbb', {}, None], [True, True, False]))
        self.assertEqual(out['refused'], [None, True, 1, 'cccccccccccc', {}])
        self.assertEqual(out['again'], [2, 502])
        self.assertEqual((out['says'], out['folded']), ([False, False, True, True, False], [False, True]))
        self.assertEqual(out['many'], [True, True, True, 1, True, False])
    def test_three_ways_in_and_a_thread_to_pull_for_the_rest(self):
        with open(os.path.join(HERE, 'web', 'desk.js')) as f:
            desk = f.read()
        tabs = desk[desk.index('function dkCrumb() {'):desk.index('function dkFrame(body) {')]
        due = desk[desk.index('function dkDues() {'):desk.index('// (the line: what is said goes to the matter')]
        nxt = desk[desk.index('function dkNextOf(v) {'):desk.index('function dkBriefHtml(v) {')]
        thread = desk[desk.index('function dkThread(key, head, body'):desk.index('function dkThreadHtml(c) {')]
        pick = desk[desk.index('function dkSyncId() {'):desk.index('function dkBuildSync() {')]
        js = r'''
const esc = x => String(x).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;'), tt = (zh, en) => zh, I = { chev: '>' };
let route = { name: 'desk' }, inside = '#/k/s-1/chat';
const S = { kept: [{ live: 's1' }, { live: null }, { live: 's2', archived: true }], sessions: [{ id: 's1', state: 'waiting' }, { id: 's2', state: 'working' }] }, attention = s => s.state === 'waiting', store = { get: (k, d) => (k === 'deck.inside' ? inside : d) };
const card = (id, f) => ({ id, title: id.toUpperCase(), active: true, words: 0, synced: 0, said_at: 0, ...f });
const els = { '#dkSync': { dataset: { mid: 'm-shown' } } }, $ = q => els[q] || null, kHref = k => '#/k/' + k.id, dkHref = id => '#/m/' + id;
const DK = { th: new Set(), align: '', aligned: new Set(), m: {}, d: { now: 1000000, cards: [card('m-a', { said_at: 500 }), card('m-b', { said_at: 900 }), card('m-c', { active: false, said_at: 950 })] } };
const dkMatter = id => DK.d.cards.find(c => c.id === id), dkK = id => '#/k/' + id;
''' + tabs + due + thread + pick + nxt + r'''
const out = {}, names = h => [...h.matchAll(/<a href="([^"]+)" class="(on)?"[^>]*>([^<]+)/g)].map(m => [m[1], m[3], !!m[2]]);
out.three = names(dkTabs());
route = { name: 'sync', id: '' }; out.align = names(dkTabs()).filter(x => x[2]).map(x => x[1]);
route = { name: 'matter', id: 'm-a', tab: 'board' }; out.crumb = [names(dkTabs()).some(x => x[2]), /class="dk-here">([^<]*)/.exec(dkTabs())[1]];
route = { name: 'mem' }; out.mem = [names(dkTabs()).filter(x => x[2]).map(x => x[1]), dkTabs().includes('dk-here'), names(dkIntelNav())];
route = { name: 'answer' }; out.ans = /class="dk-here">([^<]*)/.exec(dkTabs())[1];
// the way across to the sessions: where the person last was there, with how many run and how many wait; what is kept of it is read strictly
route = { name: 'desk' }; const tab = () => /<a href="([^"]*)" class="in"[^>]*>([^<]*)<b>(\d+)<\/b>(?:<i class="st-you">(\d+)<\/i>)?/.exec(dkTabs()).slice(1);
out.inside = [tab(), ...['#/desk', '#/m/m-1', '#/said', '#/review/day', 'javascript:alert(1)', '#/"><img>', 7, '#/' + 'x'.repeat(500), '#/tasks', '#/w/w-1', '#/s/claude%3Aabc/term'].map(h => { inside = h; return dkInside(); })];
route = { name: 'review' }; out.review = [names(dkTabs()).filter(x => x[2]).map(x => x[1]), dkTabs().includes('dk-here'), dkTabs().includes('dk-due')];
// the matter aligned on: the one the address names; else the one most due; else the one last said in among those that move
route = { name: 'sync', id: '' }; out.last = dkSyncId();
DK.align = ''; DK.d.cards[0] = card('m-a', { said_at: 800, words: 12 }); out.due = [dkSyncId(), dkTabs().includes('dk-due')];
DK.d.cards[1] = card('m-b', { said_at: 990, words: 30 }); out.kept = dkSyncId();  // (the page stays on the one it picked while that one is there)
DK.d.cards = [card('m-z', {})]; out.gone = dkSyncId();
DK.aligned.add('m-z'); DK.align = ''; out.left = dkSyncId();  // (gone through on this visit, and nothing else due: nothing is picked again)
route = { name: 'sync', id: 'm-b' }; out.named = [dkSyncId(), dkSyncShown()];  // (and a button acts on the matter the page shows, whatever is picked meanwhile)
// the next step of a matter is never a session that was put away
const v = { id: 'm-a', ships: false, ahead: [], open: [{ id: 't:1', title: 'still to do' }], sessions: [{ st: 'unseen', archived: true, kept: 'k-old', title: 'old' }, { st: 'working', archived: true, kept: 'k-old2' }] };
out.next = dkNextOf(v)[3]; v.sessions.push({ st: 'unseen', archived: false, kept: 'k-new', line: 'done' }); out.next2 = dkNextOf(v)[3];
// a thread: one line; pulled, it gives what is on it, and only then
let made = 0; const body = () => { made++; return '<i>inside</i>'; };
out.shut = [dkThread('m:x <b>', 'head', body), made];
DK.th.add('m:x <b>'); const html = dkThread('m:x <b>', 'head', body);
out.open = [html.includes('<div class="dk-pullb"><i>inside</i></div>'), made, html.includes('data-dk-th="m:x &lt;b&gt;" aria-expanded="true"')];
console.log(JSON.stringify(out));
'''
        r = subprocess.run(['node', '-e', js], capture_output=True, text=True, timeout=30)
        self.assertEqual(r.returncode, 0, r.stderr[-900:])
        out = json.loads(r.stdout)
        self.assertEqual(out['three'], [['#/desk', '桌面', True], ['#/review', '简报', False], ['#/said', '情报', False]])
        self.assertEqual(out['inside'], [['#/k/s-1/chat', '会话', '1', '1'], '#/', '#/', '#/', '#/', '#/', '#/"&gt;&lt;img&gt;'.replace('&gt;', '>').replace('&lt;', '<') if False else '#/"><img>', '#/', '#/', '#/tasks', '#/w/w-1', '#/s/claude%3Aabc/term'])
        self.assertEqual((out['align'], out['crumb'], out['ans'], out['review']), (['情报'], [False, 'M-A · 看板'], '一句话的去向', [['简报'], False, False]))  # (a page that is none of the three says where it is)
        # (the third way in is what the deck knows, in four pages: what became of what was said, aligning, what is remembered, the back)
        self.assertEqual(out['mem'], [['情报'], False, [['#/said', '落实', False], ['#/align', '对齐', False], ['#/mem', '记住的', True], ['#/model', '后台', False]]])
        self.assertEqual((out['last'], out['due'], out['kept'], out['gone'], out['left'], out['named']), ('m-b', ['m-a', True], 'm-a', 'm-z', '', ['m-b', 'm-shown']))
        self.assertEqual((out['next'], out['next2']), ('#/m/m-a/p/t%3A1', '#/k/k-new'))
        self.assertEqual((out['shut'][1], out['shut'][0].count('dk-pullb'), out['open']), (0, 0, [True, 1, True]))

    def test_a_matter_s_pages_are_tabs_and_what_a_session_shows_is_put_on_the_desk(self):
        with open(os.path.join(HERE, 'web', 'desk.js')) as f:
            desk = f.read()
        part = (desk[desk.index('// (ASK: this address is not to be loaded yet'):desk.index('// ---------- the surface:')] + desk[desk.index('const DKS_KEY = '):desk.index('const dkSurfOn = ')]
                + desk[desk.index('function dkProdState(id)'):desk.index('async function dkLoadProd(id, force)')])
        js = r"""
const out = {}, kept = {}, toasts = [], pushed = [], loads = [], probes = [], onDesk = new Set();
const esc = s => String(s ?? '').replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
let keeps = true;
const store = { get: (k, d) => (k in kept ? JSON.parse(kept[k]) : d), set: (k, v) => { if (keeps) kept[k] = JSON.stringify(v); } };
let LANG = 'en', desk = true, bar = '';
const tt = (zh, en) => en, DK = { prod: {}, web: {} }, toast = t => toasts.push(t), dkPush = k => { pushed.push(k); onDesk.add(k); }, dkLoadProd = (id, force) => loads.push([id, force]), dkSurfHas = k => onDesk.has(k);
const dkSurfOn = () => desk, dkMatter = id => (id === 'm-1' ? { id, title: 'App' } : null), dkProdBar = () => bar, dkWebState = url => DK.web[url] || (DK.web[url] = { v: null }), dkWebProbe = url => probes.push(url);
const dkFar = () => false, dkWebSrc = url => url, dkRelayHtml = () => '', dkWebOut = url => url;
const DI = new Proxy({}, { get: (_, k) => `<svg data-i="${String(k)}"></svg>` });
""" + part + r"""
// ---- which page of a matter is in view
const c = dkProdState('m-1');
c.v = { id: 'm-1', pages: [{ name: 'console', url: 'http://127.0.0.1:8790/', by: '' }, { name: '', url: 'http://127.0.0.1:3000/x' }, { name: 'Flex <b>', url: 'http://127.0.0.1:22090/' }, { name: 'docs', url: 'https://docs.example/', by: 'agent-1', ask: true }], page: '', url: 'http://127.0.0.1:3000/x' };
dkProdPick(c); out.first = [c.v.page, c.v.url, c.v.ask];                          // (none picked here: the one the server says, the last given or shown)
dkProdPick(c, 'CONSOLE '); out.picked = [c.v.page, c.v.url, c.page];               // (picked by name, in whatever letters)
dkProdPick(c, 'docs'); out.waits = [c.v.page, c.v.url, c.v.ask, c.v.by];            // (one that waits for the person's word: said so, with who put it there)
dkProdPick(c, 'console'); c.v = { id: 'm-1', pages: c.v.pages, page: 'Flex <b>', url: 'http://127.0.0.1:22090/' }; dkProdPick(c); out.stays = [c.v.page, c.v.url];  // (read anew, another shown since: what was picked here stays in view)
c.v = { id: 'm-1', pages: c.v.pages.slice(1), page: 'Flex <b>', url: 'http://127.0.0.1:22090/' }; dkProdPick(c); out.gone = [c.v.page, c.v.url];  // (the one picked is no more: the server's)
c.v = { id: 'm-1', pages: [], page: '', url: '' }; dkProdPick(c); out.none = [c.v.page, c.v.url, c.v.ask];
c.adding = true; dkProdPick(c, ''); out.added = [c.page, c.adding];
dkProdPick(dkProdState('m-9'), 'x'); out.unread = dkProdState('m-9').page;          // (not read yet: picked all the same, for when it is)
const v3 = { id: 'm-1', pages: [{ name: 'console', url: 'http://127.0.0.1:8790/' }, { name: '', url: 'http://127.0.0.1:3000/x' }, { name: 'Flex <b>', url: 'http://127.0.0.1:22090/"' }], page: '' };
const tabs = dkProdTabs(v3);
out.tabs = [(tabs.match(/data-dk-pg="[^"]*"/g) || []), (tabs.match(/class="dk-pgt[^"]*"/g) || []), tabs.includes('>127.0.0.1:3000<'), tabs.includes('Flex &lt;b&gt;'), /<b>|22090\/""/.test(tabs), tabs.includes('data-dk-pgadd')];
out.one = [dkProdTabs({ id: 'm-1', pages: v3.pages.slice(0, 1), page: 'console' }), dkProdTabs({ id: 'm-1', pages: [], page: '' }), dkProdTabs({ id: 'm-1', pages: v3.pages.slice(0, 1), page: 'console' }, true).includes('data-dk-pgadd')];
// ---- what sessions show: on the desk as cards, each once, told apart by the deck's own clock
const now = 5000000, ev = (id, at, more) => ({ id, at, url: 'http://127.0.0.1:8790/', name: 'console', matter: 'm-1', from: 'agent-1', title: 'Building the app', near: true, ...more });
dkShows(undefined, now); dkShows([], now); dkShows('x', now); dkShows([ev('w-0', now - 5)], undefined); dkShows([ev('w-0', now - 5)], NaN); out.nothing = [pushed.length, toasts.length];
dkShows([ev('w-old', now - 3600), ev('w-ahead', now + 500), { id: 'w-x', at: 'soon', url: 'http://x.example/' }, null], now); out.old = [pushed.length, toasts.length, 'deck.dkShowAt' in kept];  // (from long before this browser first looked, or from no moment the deck has had: not put there)
dkShows([ev('w-2', now - 20, { url: 'https://docs.example/guide', name: 'guide', matter: '', near: false }), ev('w-1', now - 30), ev('w-3', now - 10, { url: 'http://127.0.0.1:9000/', name: '', matter: '' }),
         ev('w-4', now - 8, { url: 'https://far.example/', name: 'far', near: false }), ev('w-5', now - 6, { url: 'https://odd.example/', name: '', matter: '', near: 'yes' })], now);
out.shown = [pushed.slice(), toasts.slice(0, 2), dkProdState('m-1').page, loads.slice(), { ...DK.askFrom }, JSON.parse(kept['deck.dkShowAt']) === now - 6];
dkShows([ev('w-1', now - 30), ev('w-2', now - 20)], now + 4); out.again = [pushed.length, toasts.length];  // (seen: told again at the next look, not put there again)
// (the browser's own clock is nobody's measure, and what it kept may be anything: a mark that cannot be is as none)
pushed.length = 0; kept['deck.dkShowAt'] = '"Infinity"'; DK.showSeen = 0; dkShows([ev('w-6', now)], now + 4); kept['deck.dkShowAt'] = JSON.stringify(now + 99999); DK.showSeen = 0; dkShows([ev('w-7', now + 1)], now + 5);
out.marks = [pushed.slice(), JSON.parse(kept['deck.dkShowAt']) === now + 1];
// (a browser that keeps nothing: still each once, while the page is open)
pushed.length = 0; keeps = false; delete kept['deck.dkShowAt']; DK.showSeen = 0; dkShows([ev('w-8', now + 2)], now + 6); dkShows([ev('w-8', now + 2)], now + 10); out.unkept = pushed.slice(); keeps = true;
desk = false; pushed.length = 0; toasts.length = 0;
dkShows([ev('w-9', now + 7, { name: '', title: '' })], now + 8); dkShows([ev('w-9', now + 7, { name: '', title: '' })], now + 12);
out.away = [pushed.slice(), toasts.slice(), DK.showSeen === now + 2];  // (the desk not open: said once, and still to be put there)
desk = true; onDesk.add('web:https://seen.example/');
dkShows([ev('w-9', now + 7, { name: '', title: '' }), ev('w-10', now + 8, { url: 'javascript:alert(1)', matter: '' }), ev('w-11', now + 9, { url: 7 }), ev('w-12', now + 9.5, { url: 'https://seen.example/', matter: '', near: false })], now + 12);
out.back = [pushed.slice(), toasts.length, dkProdState('m-1').page, DK.showSeen === now + 9.5];
// ---- an address out on the web, put there by a session: nothing is asked of it until the person says
const body = { innerHTML: '' }, ask = dkAskHtml('https://docs.example/guide?a=1&b="2"', 'Build <b>ing', 'data-dk-askgo="x"');
out.askHtml = [ask.includes('Build &lt;b&gt;ing'), /<b>ing|b="2"/.test(ask), ask.includes('data-dk-askgo="x"'), ask.includes('href="https://docs.example/guide?a=1&amp;b=&quot;2&quot;"'), dkAskHtml('http://x.example/', '', '').includes('A session wants')];
probes.length = 0; dkWebMount(body, 'https://docs.example/guide', '<a>more</a>', '<i>lead</i>', ask);
out.asked = [body.innerHTML.includes('<iframe'), body.innerHTML.includes('data-dk-askgo'), body.innerHTML.includes('<i>lead</i>'), probes.length];
dkWebState('https://docs.example/guide').v = { ok: true }; dkWebMount(body, 'https://docs.example/guide', '', '<i>lead</i>', ask); out.still = [body.innerHTML.includes('<iframe'), probes.length];  // (known to answer: still not loaded while it waits)
dkWebMount(body, 'https://docs.example/guide', '', '<i>lead</i>');
out.opened = [body.innerHTML.includes('<iframe'), body.innerHTML.includes('data-dk-askgo'), body.innerHTML.indexOf('<i>lead</i>') < body.innerHTML.indexOf('docs.example'), probes.slice()];
out.keys = ['ask:https://docs.example/a', 'web:https://docs.example/a', 'ask:javascript:x', 'ask:https://a b', 'ask:'].map(k => DKS_KEY.test(k));
console.log(JSON.stringify(out));
"""
        r = subprocess.run(['node', '-e', js], capture_output=True, text=True, timeout=60)
        self.assertEqual(r.returncode, 0, r.stderr[-1500:])
        out = json.loads(r.stdout)
        self.assertEqual((out['first'], out['picked'], out['waits'], out['stays'], out['gone'], out['none'], out['added'], out['unread']),
                         (['', 'http://127.0.0.1:3000/x', False], ['console', 'http://127.0.0.1:8790/', 'CONSOLE '], ['docs', 'https://docs.example/', True, 'agent-1'], ['console', 'http://127.0.0.1:8790/'], ['Flex <b>', 'http://127.0.0.1:22090/'], ['', '', False], ['', False], 'x'))
        self.assertEqual(out['tabs'], [['data-dk-pg="console"', 'data-dk-pg=""', 'data-dk-pg="Flex &lt;b&gt;"'], ['class="dk-pgt"', 'class="dk-pgt on"', 'class="dk-pgt"'], True, True, False, False])
        self.assertEqual(out['one'], ['', '', True])  # (one page, or none: no tabs in a card; on the product's own page there is the one to add another by)
        self.assertEqual((out['nothing'], out['old']), ([0, 0], [0, 0, False]))
        # (a matter's page: its product card, whatever the address, as the deck keeps whether it may be opened. Of no matter: a page's card when near, or one the person opened before; else a card that only asks. Near is only what the deck says outright)
        self.assertEqual(out['shown'], [['prod:m-1', 'ask:https://docs.example/guide', 'web:http://127.0.0.1:9000/', 'prod:m-1', 'ask:https://odd.example/'], ['“Building the app” put a page on the desk: App · console', '“Building the app” put a page on the desk: guide'],
                                        'far', [['m-1', True], ['m-1', True]], {'https://docs.example/guide': 'Building the app', 'https://odd.example/': 'Building the app'}, True])
        self.assertEqual((out['again'], out['marks'], out['unkept']), ([5, 5], [['prod:m-1', 'prod:m-1'], True], ['prod:m-1']))
        self.assertEqual((out['away'], out['back']), ([[], ['“agent-1” put a page on the desk: App'], True], [['prod:m-1', 'web:https://seen.example/'], 2, '', True]))
        self.assertEqual((out['askHtml'], out['asked'], out['still'], out['opened']), ([True, False, True, True, True], [False, True, True, 0], [False, 0], [True, False, True, ['https://docs.example/guide']]))
        self.assertEqual(out['keys'], [True, True, False, False, False])

    def test_a_page_of_the_deck_s_machine_seen_from_another_device_is_passed_on_by_itself(self):
        with open(os.path.join(HERE, 'web', 'desk.js')) as f:
            desk = f.read()
        part = desk[desk.index("// (a page this browser cannot show by its own address"):desk.index('function dkBuildProd() {')] + desk[desk.index('// ---------- a web page in a card:'):desk.index('// ---------- the surface:')]
        js = r"""
const out = {}, acts = [], kept = {}, asked = [];
const esc = s => String(s ?? '').replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
let LANG = 'en', location = { hostname: 'box.example-net.ts.net', origin: 'https://box.example-net.ts.net:7443', protocol: 'https:' };
let answer = {}, act = () => ({ ok: true });
const tt = (zh, en) => en, DK = {}, document = { hidden: false }, dkOn = () => false, render = () => {};
const DI = new Proxy({}, { get: (_, k) => `<svg data-i="${String(k)}"></svg>` });
const store = { get: (k, d) => (k in kept ? JSON.parse(kept[k]) : d), set: (k, v) => { kept[k] = JSON.stringify(v); } };
const dkGet = async u => { asked.push(decodeURIComponent(u)); return answer; }, dkAct = async b => { acts.push(b); return act(b); };
""" + part + r"""
(async () => {
const local = 'http://127.0.0.1:8790/console?x=1', through = 'https://box.example-net.ts.net:8790/console?x=1', body = { innerHTML: '' };
const settle = async () => { for (let i = 0; i < 8; i++) await new Promise(r => setTimeout(r, 0)); };
const draw = (url, ...more) => { body._sig = ''; dkWebMount(body, url, ...more); const h = body.innerHTML; return [(/<iframe[^>]* src="([^"]*)"/.exec(h) || [])[1] || '', /data-dk-relay="/.test(h), /data-dk-relayoff="/.test(h), (/target="_blank"/.test(h) && /href="([^"]*)"/.exec(h)[1]) || '']; };
out.far = ['http://127.0.0.1:1/', 'http://localhost:3000/a', 'http://127.9.9.9/', 'http://[::1]:5173/', 'http://192.168.1.5:3000/', 'https://example.com/', 'http://localhost.example.com/', 'nonsense'].map(dkFar);
// ---- seen from another device: asked about, and what can be passed on is, by itself and once
out.wait = [dkWebSrc(local), /Seeing whether/.test(dkProdBar(local)), dkRelayHtml(local)];
answer = { ok: true, relay: 'can' }; act = b => { answer = { ok: true, through, mine: true }; return { ok: true, through }; };
out.first = draw(local);                                                                                                       // (put on the desk: nothing loaded yet, nothing to press; the deck is asked)
await settle();
out.passed = [acts.slice(), asked.length, asked[0], dkWebSrc(local), dkProdBar(local), draw(local), body.innerHTML.includes('passed on by Sturnus'), body.innerHTML.includes('>http://127.0.0.1:8790/console?x=1<')];
await dkWebProbe(local, true); await settle(); out.once = acts.length;                                                      // (there: not asked for again)
// ---- the person says to stop: no longer passed on, and not again by itself, in this browser, until they say so
acts.length = 0; act = b => { answer = b.on ? { ok: true, through, mine: true } : { ok: true, relay: 'can' }; return { ok: true }; };
await dkRelay(local, false); await settle();
out.stopped = [acts.map(b => [b.do, b.on, b.from]), JSON.parse(kept['deck.dkNoRelay']), dkWebSrc(local), /Sturnus can pass it on/.test(dkProdBar(local)), draw(local)];
kept['deck.dkNoRelay'] = '{"x": 1}'; out.oddKept = [dkRelayStopped(local), dkRelayStopped('nonsense')]; kept['deck.dkNoRelay'] = JSON.stringify(['http://127.0.0.1:8790']);  // (whatever the browser kept instead of a list: as nothing kept)
await dkWebProbe(local, true); await settle(); out.stays = acts.length;
await dkRelay(local, true); await settle(); out.again = [acts.length, JSON.parse(kept['deck.dkNoRelay']), dkWebSrc(local)];
// ---- it could not be passed on: said as the deck says it, offered once more, and not tried again by itself
const other = 'http://localhost:22090/';
acts.length = 0; answer = { ok: true, relay: 'can' }; act = () => ({ ok: false, msg: 'no <b>port</b>' });
dkWebMount(body, other); await settle(); await settle();
out.failed = [acts.length, dkWebSrc(other), dkProdBar(other).startsWith('no <b>port</b> '), draw(other), body.innerHTML.includes('no &lt;b&gt;port&lt;/b&gt;'), /<b>port/.test(body.innerHTML)];
await dkWebProbe(other, true); await settle(); out.failedOnce = acts.length;
// ---- the deck cannot pass it on at all: said, nothing asked; a way the person set up with Tailscale: used, and not offered to be taken away
acts.length = 0; answer = { ok: true, relay: 'no' };
const third = 'http://127.0.0.1:5173/'; dkWebMount(body, third); await settle();
out.no = [acts.length, dkWebSrc(third), /Open it on that machine/.test(dkProdBar(third)), draw(third)];
dkWebState(third).v = { ok: true, through: 'https://box.example-net.ts.net:5173/', mine: false }; out.theirs = [draw(third), body.innerHTML.includes('by way of Tailscale')];
dkWebState(third).v = { ok: false, why: 'down', through: 'https://box.example-net.ts.net:5173/', mine: true }; out.down = [draw(third).slice(0, 2), /Nothing answers/.test(body.innerHTML)];
// (a deck reached by https takes only an https address as a way through, whatever is said)
out.odd = ['http://box.example-net.ts.net:8790/', 'javascript:alert(1)', 'https://x.example/"><img>', 'https://other.invalid:8790/', 'https://box.example-net.ts.net:7443/app', 'https://box.example-net.ts.net.evil.example:8790/', 7, null, ''].map(t => { dkWebState(third).v = { ok: true, through: t }; return dkWebSrc(third); });
dkWebState(local).v = { ok: true, through, mine: true };
asked.length = 0; out.ask = [draw(local, '', '', '<p>asks first</p>'), asked.length];                                           // (one that waits for the person's word: nothing loaded or asked)
// ---- a page made for this deck says who may show it inside by the deck's address as it knows it: by the deck's passing on, that is this deck
const fp = 'http://127.0.0.1:22090/';
dkWebState(fp).v = { ok: false, why: 'framing', own: true, through: 'https://box.example-net.ts.net:22090/', mine: true };
out.own = [dkWebOk(fp), draw(fp)[0], /does not let itself be shown/.test(body.innerHTML)];
dkWebState(fp).v = { ok: false, why: 'framing', through: 'https://box.example-net.ts.net:22090/', mine: true }; out.notOwn = [dkWebOk(fp), draw(fp)[0], /does not let itself be shown/.test(body.innerHTML)];
dkWebState(fp).v = { ok: false, why: 'framing', own: true, relay: 'no' }; out.ownNoWay = dkWebOk(fp);
// ---- the bar: the address, and what can be done as buttons that say what they are to one who points at them or cannot see them
dkWebState(fp).v = { ok: true, through: 'https://box.example-net.ts.net:22090/', mine: true };
draw(fp, '<a class="dk-ib" title="more">m</a>', '<div class="dk-pgs">tabs</div>');
const bar = /<div class="u">([\s\S]*?)<\/div>\s*<iframe/.exec(body.innerHTML)[1];
out.bar = [bar.indexOf('dk-pgs') < bar.indexOf('class="a"') && bar.indexOf('class="a"') < bar.indexOf('class="acts"'), (bar.match(/<(?:button|a)[^>]*>/g) || []).map(t => [/title="([^"]*)"/.exec(t)[1], (/aria-label="([^"]*)"/.exec(t) || [])[1] || '']),
           (bar.match(/data-i="[a-z]+"/g) || []), /class="thru"/.test(bar), />passed on by Sturnus</.test(bar)];
// ---- an address that is no page of the deck's machine: as it was
dkWebState('https://docs.example/').v = { ok: true }; out.plain = [dkWebSrc('https://docs.example/'), dkProdBar('https://docs.example/'), draw('https://docs.example/')];
out.mixed = [/itself cannot be shown/.test(dkProdBar('https://box.example-net.ts.net:7443/#/desk')), /not a whole address/.test(dkProdBar('nonsense'))];
// ---- a plain http page, inside a deck opened by https: of the network there, passed on by itself as well; out on the web, said as before, and opened in a window of its own
const lan = 'http://192.168.1.5:3000/app', web = 'http://old.example/';
acts.length = 0; answer = { ok: true, relay: 'can' }; act = b => { answer = { ok: true, through: 'https://box.example-net.ts.net:3000/app', mine: true }; return { ok: true }; };
dkWebMount(body, lan); await settle(); await settle();
out.lan = [acts.map(b => b.url), dkWebSrc(lan), draw(lan)];
acts.length = 0; answer = { ok: true }; dkWebMount(body, web); await settle();
out.web = [acts.length, dkWebSrc(web), /does not let an https page/.test(dkProdBar(web)), draw(web), dkWebOut(web), dkWebOut('http://127.0.0.1:9/')];
// ---- a page of there with a certificate of its own making: said by the deck, and passed on
const own = 'https://10.0.0.5:8443/';
out.cert0 = dkFar(own);
acts.length = 0; answer = { ok: true, cert: 'own', relay: 'can' }; act = b => { answer = { ok: true, cert: 'own', through: 'https://box.example-net.ts.net:8443/', mine: true }; return { ok: true }; };
dkWebMount(body, own); await settle(); await settle();
out.cert = [dkFar(own), acts.map(b => b.url), dkWebSrc(own)];
dkWebState('https://10.0.0.6/').v = { ok: true, cert: 'own', relay: 'no' }; out.certNo = /certificate of its own making/.test(dkProdBar('https://10.0.0.6/'));
dkWebState('https://bad.example/').v = { ok: false, why: 'cert' }; draw('https://bad.example/'); out.certWeb = [dkFar('https://bad.example/'), /does not take this site/.test(body.innerHTML), /not a whole address/.test(body.innerHTML)];
// ---- a deck reached by plain http from elsewhere: the way through is by http, one port more of the same machine
location = { hostname: 'box', origin: 'http://box:7788', protocol: 'http:' };
dkWebState(local).v = { ok: true, through: 'http://box:28790/console?x=1', mine: true };
out.http = [dkFar(local), dkWebSrc(local), dkProdBar(local), draw(local)];
out.httpOdd = ['javascript:alert(1)', 'ftp://box/', '//box:28790/', 'http://box:28790/ x', 'http://other:28790/', 'http://box:7788/x'].map(t => { dkWebState(local).v = { ok: true, through: t }; return dkWebSrc(local); });
out.httpLan = [dkFar(lan), dkFar(web)];  // (a deck opened by plain http: a plain http page elsewhere is the browser's own to open)
// ---- on the deck's own machine: its own address, by no other way, and nothing asked to be passed on
location = { hostname: '127.0.0.1', origin: 'http://127.0.0.1:7788', protocol: 'http:' };
acts.length = 0; answer = { ok: true, relay: 'can' }; delete DK.web[local]; dkWebMount(body, local); await settle();
out.home = [dkFar(local), dkWebSrc(local), dkProdBar(local), dkRelayHtml(local), draw(local), acts.length];
console.log(JSON.stringify(out));
})();
"""
        r = subprocess.run(['node', '-e', js], capture_output=True, text=True, timeout=60)
        self.assertEqual(r.returncode, 0, r.stderr[-1500:])
        out = json.loads(r.stdout)
        local, through, origin = 'http://127.0.0.1:8790/console?x=1', 'https://box.example-net.ts.net:8790/console?x=1', 'https://box.example-net.ts.net:7443'
        amp = through.replace('&', '&amp;')
        self.assertEqual(out['far'], [True, True, True, True, True, False, True, False])  # (of the deck's machine; and, the deck being opened by https, whatever is plain http)
        self.assertEqual((out['wait'], out['first']), (['', True, ''], ['', False, False, '']))
        self.assertEqual(out['passed'], [[{'do': 'relay', 'url': local, 'on': True, 'from': origin}], 2, f'/api/web?url={local}&from={origin}', through, '', [amp, False, True, amp], True, True])
        self.assertEqual((out['once'], out['stopped'], out['oddKept'], out['stays'], out['again']), (1, [[['relay', False, origin]], ['http://127.0.0.1:8790'], '', True, ['', True, False, '']], [False, False], 1, [2, [], through]))
        self.assertEqual((out['failed'], out['failedOnce']), ([1, '', True, ['', True, False, ''], True, False], 1))
        self.assertEqual((out['no'], out['theirs'], out['down']), ([0, '', True, ['', False, False, '']], [['https://box.example-net.ts.net:5173/', False, False, 'https://box.example-net.ts.net:5173/'], True], [['', False], True]))
        self.assertEqual((out['odd'], out['ask']), ([''] * 9, [['', False, False, ''], 0]))  # (a way through is one more port of the very name the deck was reached by, by https where the deck was: nothing else)
        self.assertEqual((out['plain'], out['mixed']), (['https://docs.example/', '', ['https://docs.example/', False, False, 'https://docs.example/']], [True, True]))
        self.assertEqual(out['lan'], [['http://192.168.1.5:3000/app'], 'https://box.example-net.ts.net:3000/app', ['https://box.example-net.ts.net:3000/app', False, True, 'https://box.example-net.ts.net:3000/app']])
        self.assertEqual(out['web'], [0, '', True, ['', False, False, 'http://old.example/'], 'http://old.example/', ''])
        self.assertEqual((out['cert0'], out['cert'], out['certNo'], out['certWeb']), (False, [True, ['https://10.0.0.5:8443/'], 'https://box.example-net.ts.net:8443/'], True, [False, True, False]))
        self.assertEqual((out['own'], out['notOwn'], out['ownNoWay']), ([True, 'https://box.example-net.ts.net:22090/', False], [False, '', True], False))
        self.assertEqual(out['bar'], [True, [['Stop passing it on', 'Stop passing it on'], ['Reload', 'Reload'], ['Open in a new window', 'Open in a new window'], ['more', '']], ['data-i="way"', 'data-i="x"', 'data-i="again"', 'data-i="win"'], True, True])
        self.assertEqual((out['http'], out['httpOdd'], out['httpLan']), ([True, 'http://box:28790/console?x=1', '', ['http://box:28790/console?x=1', False, True, 'http://box:28790/console?x=1']], [''] * 6, [False, False]))
        self.assertEqual(out['home'], [False, local, '', '', [local, False, False, local], 0])

    def test_in_the_look_of_blocks_a_layer_is_told_from_what_it_lies_on_by_its_tone(self):
        """Blocks have no shade and no line round a panel: only the tone holds a layer apart from the one under it.
        (The ground was once two steps of lightness from a panel: bar, panels, cards and the line could not be told
        from the page they lay on, on every page.)"""
        with open(os.path.join(HERE, 'web', 'desk.css')) as f:
            css = f.read()

        def tokens(selector):
            body = css[css.index(selector + ' {') + len(selector) + 2:]
            return dict(re.findall(r'(--[a-z0-9-]+):\s*([^;]+);', body[:body.index('}')]))

        def light(colour):  # (CIE L*: how light a colour is to the eye, 0 to 100)
            colour = colour.strip()
            colour = '#' + ''.join(c * 2 for c in colour[1:]) if len(colour) == 4 else colour  # (#fff is #ffffff)
            v = [int(colour[i:i + 2], 16) / 255 for i in (1, 3, 5)]
            y = sum(k * (c / 12.92 if c <= .04045 else ((c + .055) / 1.055) ** 2.4) for k, c in zip((.2126, .7152, .0722), v))
            return 116 * y ** (1 / 3) - 16 if y > .008856 else 903.3 * y

        day, night = tokens(':root[data-look="block"]'), tokens(':root[data-look="block"][data-theme="dark"]')
        night = {**day, **night}
        for name, t in (('light', day), ('dark', night)):
            L = {k: light(t['--dk-' + k]) for k in ('field', 'bar', 'panel', 'card', 'still', 'track', 'on')}
            line = light(re.search(r'#[0-9a-f]{6}', t['--dk-card-line']).group())
            self.assertEqual(t['--dk-panel-shade'].strip(), '0 0 0 0 transparent', name)  # (nothing but the tone: so the tone must do it)
            self.assertGreaterEqual(L['panel'] - L['field'], 7, name)                    # (a panel on the ground)
            self.assertGreaterEqual(L['bar'] - L['field'], 7, name)                      # (the bar and the line on the ground)
            self.assertGreaterEqual(L['card'] - L['panel'], 3.5, name)                   # (a card on a panel: lighter, and a hairline round it that is seen)
            self.assertGreaterEqual(abs(line - L['panel']), 8, name)
            self.assertGreaterEqual(abs(L['still'] - L['panel']), 3, name)               # (what is quiet on a panel is still a block of its own)
            self.assertGreaterEqual(abs(L['track'] - L['panel']), 5, name)               # (a track of tabs on a panel, and what is chosen in it)
            self.assertGreaterEqual(abs(L['on'] - L['track']), 4, name)
        # (the session pages in the same look: their frame is the ground, their sheet a panel on it)
        for name, t, own in (('light', day, tokens('html[data-look="block"]:not(.phone)')), ('dark', night, tokens('html[data-look="block"][data-theme="dark"]:not(.phone)'))):
            self.assertEqual((own['--chrome'], own['--canvas']), (t['--dk-field'], t['--dk-panel']), name)
            self.assertGreaterEqual(light(own['--panel']) - light(own['--canvas']), 3.5, name)
        # (the key colour and what is chosen are a slate, of the ground's own faint blue: a blue of full strength stood
        # out of these greys as too blue. How far a colour is from grey: its widest channel less its narrowest)
        def strength(colour):
            colour = colour.strip()
            colour = '#' + ''.join(c * 2 for c in colour[1:]) if len(colour) == 4 else colour
            v = [int(colour[i:i + 2], 16) for i in (1, 3, 5)]
            return (max(v) - min(v)) / 255
        for name, t, own in (('light', day, tokens('html[data-look="block"]:not(.phone)')), ('dark', night, tokens('html[data-look="block"][data-theme="dark"]:not(.phone)'))):
            for k, colour in (('key', t['--dk-key']), ('on', t['--dk-on']), ('hero', t['--dk-hero']), ('accent', own['--accent']), ('accent-soft', own['--accent-soft'])):
                self.assertLessEqual(strength(colour), .15, (name, k, colour))
            self.assertEqual(own['--accent'], t['--dk-key'], name)  # (one key colour, on the desk and on the session pages)
        self.assertGreater(strength('#415f91'), .3)                 # (what it was)
        # (what lies on the ground itself: a hairline made for a panel is not seen there)
        self.assertIn(':root[data-look="block"] .dk-call:not(.on) { border-color: color-mix(in srgb, var(--dk-mut) 22%, transparent); }', css)
        self.assertIn(':root[data-look="block"] .dk-intel { background: var(--dk-panel); }', css)

    def test_the_flock_behind_the_desk_flies_only_while_it_is_seen_and_answers_to_what_goes_on(self):
        with open(os.path.join(HERE, 'web', 'desk.js')) as f:
            desk = f.read()
        part = desk[desk.index('// ---------- the flock: starlings in flight behind the desk'):desk.index('// (while a step is looking through the record, a bird comes down')]
        js = r"""
const out = {}, frames = [], heard = {};
// (the flock draws its ways and its birds' places by chance: here chance is one fixed run of numbers, so that what is
// asserted of it is the same every time. Another run of numbers: FLOCK_SEED in the environment)
Math.random = (() => { let s = (Number(process.env.FLOCK_SEED) || 7) >>> 0; return () => (s = (Math.imul(s, 1664525) + 1013904223) >>> 0) / 4294967296; })();
let now = 1000, onDesk = true, still = false, kept = true;
const performance = { now: () => now }, requestAnimationFrame = f => { frames.push(f); return frames.length; };
const calls = { clear: 0, fill: 0, image: 0, stroke: 0, arc: 0, styles: new Set() };
const ctx = () => ({ setTransform() {}, clearRect() { calls.clear++; }, beginPath() {}, rect() {}, fill() { calls.fill++; }, moveTo() {}, lineTo() {}, stroke() { calls.stroke++; }, arc() { calls.arc++; }, drawImage() { calls.image++; },
  set strokeStyle(v) { calls.styles.add(v); }, set fillStyle(v) { calls.styles.add(v); }, set globalAlpha(v) { if (!(v >= 0 && v <= 1)) throw new Error('alpha ' + v); } });
const canvas = (w, h, g) => ({ clientWidth: w, clientHeight: h, width: 0, height: 0, hidden: false, isConnected: true, getContext: () => g, getBoundingClientRect: () => ({ left: 0, top: 0, right: w, bottom: h, width: w, height: h }) });
let cv = canvas(1500, 900, ctx()), top = canvas(1500, 900, ctx());
const els = { '#dkFlock': cv, '#dkFlockTop': top, '#dkLine': { getBoundingClientRect: () => ({ left: 400, top: 860, width: 700, height: 50 }) } };
const $ = s => els[s] || null, window = { devicePixelRatio: 2 }, store = { get: (k, d) => (k === 'deck.flock' ? kept : d) }, dkStill = () => still, dkSurfOn = () => onDesk;
const getComputedStyle = () => ({ color: 'rgb(20, 20, 30)' });
let bar = true;
const document = { hidden: false, addEventListener: (n, f) => { heard[n] = f; }, querySelector: s => (s === '.dk-sky' ? { getBoundingClientRect: () => ({ top: 72, bottom: 158, height: 86 }) } : s === '#dkTop h1' ? { getBoundingClientRect: () => ({ left: 20, top: 110, right: 460, width: 440, height: 30 }) } : s === '.dk-bar' && bar ? { getBoundingClientRect: () => ({ top: 12, bottom: 60, height: 48 }) } : null) };
""" + part + r"""
const run = n => { for (let i = 0; i < n; i++) { const f = frames.shift(); if (!f) return i; now += 16; f(); } return n; };
const sane = () => FL.P.every(o => Number.isFinite(o.x) && Number.isFinite(o.y) && Number.isFinite(o.vx) && Number.isFinite(o.vy) && o.tail.every(Number.isFinite)) && FL.D.every(o => Number.isFinite(o.x) && Number.isFinite(o.y));
const speed = () => FL.P.reduce((s, o) => s + Math.hypot(o.vx, o.vy), 0) / FL.P.length;
dkFlockStart(); dkFlockStart();
out.started = [frames.length, cv.hidden, top.hidden];                                    // (begun once, however often it is asked for)
run(500);
out.idle = [FL.P.length >= 240 && FL.P.length <= 700, cv.width, sane(), frames.length, calls.stroke > 0, calls.image, Math.round(FL.sky), !!FL.calm, [...calls.styles]];
// (how fast it flies is taken over a whole sweep and its turn, not at one moment: a flock is slow where it turns and
// fast between, at whatever pace)
const mean = n => { let sum = 0; for (let i = 0; i < n; i++) { run(1); sum += speed(); } return sum / n; };
const idle = FL.P.length, cruise = mean(1400);
out.flying = cruise > .8;                                                                // (in flight, not hanging in the air)
// (the more goes on, the more of them, and the faster)
FL.energy = 6; run(300);
out.busy = [FL.P.length > idle, mean(1400) > cruise * 1.15, sane()];
// (they stay about the desk: out past its edge to turn, and back)
out.kept = FL.P.filter(o => o.x < -1500 || o.x > 3000 || o.y < -600 || o.y > 1500).length;
// (the pointer moving through the sky: the flock swerves round it)
FL.energy = 0; run(200);
for (let i = 0; i < 6000 && !(FL.L[0].x > FL.w * .35 && FL.L[0].x < FL.w * .65 && Math.abs(FL.L[0].vx) > 1); i++) run(1);  // (in mid-sweep, the flock about its leader: not at a turn beyond the edge)
const l = FL.L[0], close = () => FL.P.filter(o => (o.x - FL.px) ** 2 + (o.y - FL.py) ** 2 < 70 * 70).length;
heard.mousemove({ clientX: l.x, clientY: l.y }); const before = close();
for (let i = 0; i < 45; i++) { heard.mousemove({ clientX: FL.L[0].x, clientY: FL.L[0].y }); run(1); }
out.swerved = [before > 6, close() < before * .7];
// (let go at the line: a few rise above the cards and are of the flock soon, which quickens for a moment; come down to a step: there, a ring, and gone)
dkFlockRelease(); out.released = [FL.D.length, FL.D.every(o => o.vy < 0), FL.kick];
run(260); out.joined = [FL.D.length, FL.kick < .1, sane()];
const step = { isConnected: true, getBoundingClientRect: () => ({ left: 700, top: 500, width: 10, height: 10 }) };
for (let i = 0; i < 40; i++) dkFlockDive(step);
out.diving = [FL.D.length, FL.D.every(o => o.to && o.to.x === 705 && o.to.y === 505)];
run(8); out.heads = calls.arc > 0;
run(500); out.landed = [FL.D.length, FL.rings.length, sane()];
dkFlockDive({ isConnected: false, getBoundingClientRect: () => ({}) }); dkFlockDive(null); out.noStep = FL.D.length;
// (its sheet is the whole window: the open sky it keeps to begins under the bar and ends where the cards do; the birds of
// it are about the window's whole width and out past both its edges, not held in a box in the middle)
out.sky = [FL.roof, FL.w, FL.h];
{ let lo = 1e9, inSky = 0, n = 0, left = 1e9, right = -1e9; for (let i = 0; i < 4000; i++) { run(1); for (const l of FL.L) { n++; lo = Math.min(lo, l.y); if (l.y <= FL.sky) inSky++; left = Math.min(left, l.x); right = Math.max(right, l.x); } }
  out.ways = [lo >= FL.roof, inSky / n > .7, inSky < n, left < 0, right > FL.w]; }  // (never above the bar's foot; in the open sky most of the time, and now and then down behind the cards)
// (the window moved to a screen of another density: the sheets are made again for it, once)
window.devicePixelRatio = 1; run(2); out.density = [cv.width, top.width]; window.devicePixelRatio = 2; run(2); out.density.push(cv.width);
// (a page with no bar: the sky begins at the sheet's top)
bar = false; dkFlockInk(); out.noBar = [FL.roof, Math.round(FL.sky)]; bar = true; dkFlockInk();
// (not seen: nothing is drawn; not on the desk, switched off, or one who asked for less motion: it stops, and starts again when asked)
calls.clear = 0; document.hidden = true; run(30); out.hidden = [calls.clear, frames.length]; document.hidden = false;
onDesk = false; run(3); out.off = [frames.length, FL.cv]; onDesk = true;
heard.mousemove({ clientX: 5, clientY: 5 });                                             // (the pointer moves while there is no flock: nothing)
dkFlockStart(); out.again = frames.length; run(5);
kept = false; dkFlockStart(); out.switchedOff = [cv.hidden, top.hidden]; run(3); out.stopped = frames.length; kept = true;
still = true; dkFlockStart(); out.less = cv.hidden; still = false;
// (a browser that gives no surface to draw on; one with no second sheet: no error, and no frames asked for without end)
frames.length = 0; FL.cv = null; FL.raf = 0;
els['#dkFlock'] = canvas(800, 600, null); dkFlockStart(); out.noSurface = [frames.length, els['#dkFlock'].hidden];
els['#dkFlock'] = canvas(800, 600, ctx()); delete els['#dkFlockTop']; dkFlockStart(); run(120); dkFlockRelease(); run(200); out.oneSheet = [FL.P.length > 0, FL.D.length, sane()];
console.log(JSON.stringify(out));
"""
        r = subprocess.run(['node', '-e', js], capture_output=True, text=True, timeout=120)
        self.assertEqual(r.returncode, 0, r.stderr[-1500:])
        out = json.loads(r.stdout)
        # (drawn as strokes, in the page's own ink and no other colour, with no picture laid under it)
        self.assertEqual((out['started'], out['idle'], out['flying']), ([1, False, False], [True, 3000, True, 1, True, 0, 158, True, ['rgb(20, 20, 30)']], True))
        self.assertEqual((out['sky'], out['ways'], out['density'], out['noBar']), ([60, 1500, 900], [True, True, True, True, True], [1500, 1500, 3000], [0, 158]))
        # (what lies behind the desk lies over the whole window, under the bar: laid over the desk's own box it showed as a
        # darker rectangle, and the flock was cut off at that rectangle's edges)
        with open(os.path.join(HERE, 'web', 'desk.css')) as f:
            css = f.read()
        self.assertIn(".dk-cmd::before { content: ''; position: fixed; inset: 0; z-index: -1;", css)
        self.assertIn('.dk-flock { position: fixed; inset: 0; z-index: -1; width: 100%; height: 100%;', css)
        self.assertRegex(css, r'\n\.dk-bar \{ flex: none; z-index: 5;')
        self.assertEqual((out['busy'], out['kept'], out['swerved']), ([True, True, True], 0, [True, True]))
        self.assertEqual((out['released'], out['joined'], out['diving'], out['heads'], out['landed'], out['noStep']), ([7, True, 1], [0, True, True], [25, True], True, [0, 0, True], 0))
        self.assertEqual((out['hidden'], out['off'], out['again'], out['switchedOff'], out['stopped'], out['less']), ([0, 1], [0, None], 1, [True, True], 0, True))
        self.assertEqual((out['noSurface'], out['oneSheet']), ([0, True], [True, 0, True]))

    def test_the_page_names_what_it_has_and_keeps_it_when_told_it_is_not_changed(self):
        with open(os.path.join(HERE, 'web', 'app.js')) as f:
            app = f.read()
        with open(os.path.join(HERE, 'web', 'desk.js')) as f:
            desk = f.read()
        part = app[app.index('let stateMark = '):app.index('function conn() {')] + desk[desk.index('DK.early = '):desk.index('async function dkLoadM(')]
        js = r"""
const out = {}, asked = [];
let S = null, loaded = null, lastOk = 0, drawn = 0, shows = [], reloads = 0, answers = [];
const render = () => { drawn++; }, conn = () => {}, dkOn = () => true, dkShows = (s, now) => { shows.push(now); };
const location = { hash: '#/desk', reload: () => { reloads++; } }, document = { hidden: false };
const answer = (status, body, head = {}) => ({ status, ok: status >= 200 && status < 300, headers: { get: k => head[k] || null }, json: async () => JSON.parse(JSON.stringify(body)) });
const fetch = async (path, opts) => { asked.push([path, (opts.headers || {})['If-None-Match'] || '']); const a = answers.shift(); if (a instanceof Error) throw a; return a; };
const DK = { d: null, at: 0, busy: false, err: '', mark: '' };
answers.push(answer(200, { cards: ['early'], shows: [], now: 5 }, { ETag: '"d1"' }));    // (asked for as the page starts)
""" + part + r"""
(async () => {
  // ---- the deck's state
  answers.push(answer(200, { version: '1', sessions: ['a'] }, { ETag: '"s1"' }));
  await load(); out.first = [S.sessions, stateMark, drawn, lastOk > 0];
  const was = S; lastOk = 0;
  answers.push(answer(304, null, { ETag: '"s1"' }));
  await load(); out.same = [S === was, drawn, lastOk > 0, asked[asked.length - 1]];       // (kept as it is, drawn all the same: what tells the time moves on)
  answers.push(answer(200, { version: '1', sessions: ['a', 'b'] }, { ETag: '"s2"' }));
  await load(); out.changed = [S.sessions, stateMark, asked[asked.length - 1]];
  answers.push(new Error('down'));
  await load(); out.down = [S.sessions, stateMark];                                      // (no answer: what it has stays, and so does its mark)
  answers.push(answer(200, { version: '2', sessions: [] }, { ETag: '"s3"' }));
  await load(); out.upgraded = reloads;                                                  // (the deck was upgraded: this page too)
  answers.push(answer(401, null));
  await load(); out.out = reloads;
  // ---- the desk's data
  asked.length = 0; drawn = 0;
  await dkLoad(true); out.early = [DK.d.cards, DK.mark, asked.length, DK.early, drawn];   // (the answer asked for at the start is taken: nothing is asked twice)
  answers.push(answer(304, null, { 'X-Apart': '9.5' }));
  await dkLoad(true); out.deskSame = [DK.d.cards, DK.d.now, asked[0], shows[shows.length - 1], DK.err];  // (not changed: kept, and the deck's clock taken anew)
  answers.push(answer(200, { cards: ['new'], shows: [], now: 12 }, { ETag: '"d2"' }));
  await dkLoad(true); out.deskNew = [DK.d.cards, DK.mark, asked[1]];
  answers.push(answer(503, null));
  await dkLoad(true); out.deskBad = [DK.d.cards, DK.err];
  answers.push(new Error('down'));
  await dkLoad(true); out.deskDown = [DK.d.cards, DK.err, DK.busy];
  console.log(JSON.stringify(out));
})();
"""
        r = subprocess.run(['node', '-e', js], capture_output=True, text=True, timeout=30)
        self.assertEqual(r.returncode, 0, r.stderr[-1500:])
        out = json.loads(r.stdout)
        self.assertEqual((out['first'], out['same'], out['changed'], out['down']), ([['a'], '"s1"', 1, True], [True, 2, True, ['/api/state', '"s1"']], [['a', 'b'], '"s2"', ['/api/state', '"s1"']], [['a', 'b'], '"s2"']))
        self.assertEqual((out['upgraded'], out['out']), (1, 2))
        self.assertEqual((out['early'], out['deskSame'], out['deskNew']), ([['early'], '"d1"', 0, None, 1], [['early'], 9.5, ['/api/desk', '"d1"'], 9.5, ''], [['new'], '"d2"', ['/api/desk', '"d1"']]))
        self.assertEqual((out['deskBad'], out['deskDown']), ([['new'], 'x'], [['new'], 'down', False]))
        # (only a page of the Bot's asks for the desk as it starts)
        early = re.search(r"DK\.early = (/.+?/)\.test\(location\.hash\)", desk).group(1)
        rule = re.compile(early[1:-1])
        self.assertEqual([bool(rule.search(h)) for h in ('#/desk', '#/m/m-1', '#/review/week', '#/said', '#/', '', '#/k/s-1', '#/term/work', '#/tasks')], [True] * 4 + [False] * 5)

    def test_the_bot_s_bar_switches_between_light_and_dark_at_one_press(self):
        with open(os.path.join(HERE, 'web', 'desk.js')) as f:
            desk = f.read()
        line = next(l for l in desk.splitlines() if l.strip().startswith("if (q('[data-dk-theme]'))"))
        js = r"""
const out = [], kept = {}, document = { documentElement: { dataset: { theme: 'light' } } };
let system = 'light', drawn = 0;
const store = { get: (k, d) => (k in kept ? kept[k] : d), set: (k, v) => { kept[k] = v; } }, render = () => { drawn++; }, q = s => s === '[data-dk-theme]';
const applyTheme = () => { const th = store.get('deck.theme', 'auto'); document.documentElement.dataset.theme = th === 'auto' ? system : th; };
const press = () => { """ + line.strip() + r""" };
press(); out.push([kept['deck.theme'], document.documentElement.dataset.theme]);
press(); out.push([kept['deck.theme'], document.documentElement.dataset.theme]);
// (following the system, which is dark: one press gives the other of what is showing, not the next of three choices)
kept['deck.theme'] = 'auto'; system = 'dark'; applyTheme();
press(); out.push([kept['deck.theme'], document.documentElement.dataset.theme, drawn]);
console.log(JSON.stringify(out));
"""
        r = subprocess.run(['node', '-e', js], capture_output=True, text=True, timeout=30)
        self.assertEqual(r.returncode, 0, r.stderr[-800:])
        self.assertEqual(json.loads(r.stdout), [['dark', 'dark'], ['light', 'light'], ['light', 'light', 3]])
        # (in the bar of every page of the frame, saying what a press will do, with the mark of what shows now)
        self.assertIn('data-dk-theme title="${dark ? tt(' + "'换成浅色', 'Switch to light') : tt('换成深色', 'Switch to dark')}" + '"', desk)
        self.assertIn("draw('dk-barr', [live, need, run, dark, LANG]", desk)

    def test_the_agents_on_this_machine_with_their_accounts_limits_and_cost(self):
        with open(os.path.join(HERE, 'web', 'kept.js')) as f:
            kept = f.read()
        with open(os.path.join(HERE, 'web', 'desk.js')) as f:
            desk = f.read()
        part = kept[kept.index('const acctLv = '):kept.index('const verNewer = ')] + kept[kept.index('// ---------- the agents on this machine'):kept.index('function acctChip(k) {')]
        now = time.time()
        # (as the deck gives them: S.agents from agents_view, S.accounts from accounts_view, a live session with the account it runs on)
        agents = [{'kind': 'claude', 'name': 'Claude Code', 'here': True, 'version': '2.1.340'}, {'kind': 'codex', 'name': 'Codex', 'here': True, 'version': ''},
                  {'kind': 'cursor', 'name': 'Cursor', 'here': False, 'version': ''}, {'kind': 'pi', 'name': 'pi', 'here': True, 'version': '0.9.2'}]
        accounts = {'claude': {'kind': 'claude', 'signed': True, 'who': 'dev@example.invalid', 'name': 'A <b>Dev</b>', 'plan': 'Max 20x', 'at': now - 120, 'src': 'statusline', 'latest': '2.1.340', 'tap': 'on',
                               'limits': [{'k': '5h', 'mins': 300, 'pct': 23.4, 'resets': now + 7800}, {'k': '7d', 'mins': 10080, 'pct': 81.6, 'resets': now + 250000}, {'k': '1d', 'mins': 1440, 'pct': 99, 'resets': now - 5}],
                               'cost': {'today': 12.3, 'week': 80.1, 'month': 310.456, 'at': now - 60}},
                    'claude:ab12': {'kind': 'claude', 'signed': False, 'who': '', 'name': '', 'plan': '', 'limits': [], 'at': 0, 'src': 'statusline', 'latest': '', 'tap': 'on', 'cost': {'today': 0.42, 'week': 3.1, 'month': 3.1, 'at': now}},
                    'codex': {'kind': 'codex', 'signed': True, 'who': 'c@example.invalid', 'name': '', 'plan': 'Pro', 'limits': [{'k': '7d', 'mins': 10080, 'pct': 37, 'resets': now + 400000}], 'at': now - 30, 'src': 'file', 'latest': ''}}
        ses = [session(id='claude:a1', kind='claude', acct='claude', state='working'), session(id='claude:a2', kind='claude', acct='claude:ab12', state='idle'), session(id='claude:a3', kind='claude', acct='claude', state='gone'),
               session(id='codex:c1', kind='codex', acct='codex', state='working', loc=None), session(id='codex:c2', kind='codex', acct='codex', state='working', sub='helper', parent='x', loc=None),
               session(id='codex-window:9', kind='codex', state='idle', unknown=True)]
        js = r"""
const IN = JSON.parse(require("fs").readFileSync(0, "utf8")), out = {};
let LANG = 'zh', S = { agents: IN.agents, accounts: IN.accounts, sessions: IN.sessions }, drawn = {};
const esc = s => String(s ?? '').replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
const tt = (zh, en) => (LANG === 'en' ? en : zh), FULL = { claude: 'Claude Code', codex: 'Codex', cursor: 'Cursor' }, mark = k => '<i class="mark ' + k + '"></i>', agoT = () => 'a while ago';
const els = {}, $ = id => (els[id] = els[id] || { innerHTML: '' }), draw = (key, sig, fn) => { const k = JSON.stringify(sig); if (drawn[key] !== k) { drawn[key] = k; fn(); return true; } return false; };
""" + part + r"""
const a = kAgents();
out.agents = a.map(g => [g.kind, g.here, g.running, g.working, g.accts.map(x => [x.key, x.running, x.wins.map(w => w.k)])]);
out.top = (t => [t.k, t.kind, Math.round(t.pct)])(kAgentsTop());
const html = kAgentsHtml();
out.blocks = [(html.match(/<section class="ag"/g) || []).length, (html.match(/<section class="ag off"/g) || []).length, (html.match(/class="ag-a"/g) || []).length, (html.match(/class="acct-lim"/g) || []).length];
out.says = ['2 条会话在跑，1 条在干活', '1 条会话在跑，1 条在干活', '这台机器上没有装', 'Max 20x', '今天 $12.30', '近 7 天 $80.10', '近 30 天 $310.46', '按 API 标价折算', '订阅不按这个收费', 'API 费用（按标价估算）', '今天 $0.42',
            '没有登录账号', '没有订阅额度可读', 'Codex 自己不给出费用数字', 'Sturnus 不跟踪它的会话', '82%', '37%'].map(t => html.includes(t));
out.safe = [html.includes('<b>Dev</b>'), html.includes('A &lt;b&gt;Dev&lt;/b&gt; · dev@example.invalid'), html.includes('99%')];
kBuildAgents(); kDrawAgents(); out.page = [els['#view'].innerHTML.includes('id="agList"'), els['#agList'].innerHTML === html, kDrawAgents() === undefined && drawn.agents !== undefined];
LANG = 'en';
const en = kAgentsHtml(); out.en = ['2 sessions running, 1 at work', '1 session running, 1 at work', 'not installed on this machine', 'At API list price', 'today $12.30', 'No account signed in'].map(t => en.includes(t));
S = { agents: [], accounts: {}, sessions: [] };
out.none = [kAgents().length, kAgentsTop(), kAgentsHtml().includes('have not been read yet')];
S = { agents: IN.agents, accounts: {}, sessions: [] };
out.bare = [kAgentsTop(), kAgentsHtml().includes('no account signed in'), kAgentsHtml().includes('no session running')];
console.log(JSON.stringify(out));
"""
        r = subprocess.run(['node', '-e', js], input=json.dumps({'agents': agents, 'accounts': accounts, 'sessions': ses}), capture_output=True, text=True, timeout=60)
        self.assertEqual(r.returncode, 0, r.stderr[-1500:])
        out = json.loads(r.stdout)
        # (a session is counted with the account it runs on; one that is gone, a sub-agent's thread and a window not yet a session are none. A window whose time has come is not shown)
        self.assertEqual(out['agents'], [['claude', True, 2, 1, [['claude', 1, ['5h', '7d']], ['claude:ab12', 1, []]]], ['codex', True, 1, 1, [['codex', 1, ['7d']]]], ['cursor', False, 0, 0, []], ['pi', True, 0, 0, []]])
        self.assertEqual((out['top'], out['blocks'], out['says'], out['safe']), (['7d', 'claude', 82], [3, 1, 3, 3], [True] * 17, [False, True, False]))
        self.assertEqual((out['page'], out['en'], out['none'], out['bare']), ([True, True, True], [True] * 6, [0, None, True], [None, True, True]))
        # (on the desk: a card of the same list, called up from the dock; on the sessions' side: a page of its own, and a ring among the places of the sidebar)
        self.assertIn("return { title: 'Agent', n: here || '', href: '#/agents', sig: () => kAgentsSig(), html: () => `<div class=\"ag-list\">${kAgentsHtml()}</div>` };", desk)
        self.assertIn("call('agents', 'Agent', (t => (t ? Math.round(t.pct) + '%' : ''))(kAgentsTop()))", desk)
        self.assertRegex(desk, r'const DKS_KEY = /\^\(matters\|today\|bot\|you\|done\|clock\|terms\|agents\|')
        self.assertIn("if (h === '/agents') return { name: 'agents' };", kept)
        self.assertIn('id="ksAgents" href="#/agents"', kept)
        # (the tab is the desk; what is asked and answered there is still the bot)
        self.assertIn("return [['desk', '#/desk', tt('桌面', 'Desk'), ''],", desk)
        self.assertIn("`<b>${reads ? 'Bot' : tt('先收着', 'Keep it')}</b>`", desk)

    def test_the_terminals_and_processes_card_lists_every_backend_with_its_sessions(self):
        """Where the sessions run: every Zellij and tmux group with what is in its panes, and the sessions in no
        terminal with what runs them. A window that only looks at a session another app runs is told of as that."""
        with open(os.path.join(HERE, 'web', 'desk.js')) as f:
            desk = f.read()
        part = desk[desk.index('// (the backends as they are now'):desk.index('function dkCard(key) {')] + 'const DKC = {\n' + desk[desk.index('  terms() {'):desk.index("  // (pages that draw themselves: the card's inside")] + '};'
        # (the rows as the deck's own collect makes them: a session's place is loc {mux, session, pane}; one in no pane has
        # its origin and its process; a sub-agent's thread is marked sub and names its parent; a group has its clients)
        pane = lambda g, n, mux='zellij': {'mux': mux, 'session': g, 'pane': n}
        ses = [session(id='claude:a1', name='workspace-11', title='Build the importer', state='working', loc=pane('work', '4'), pid=111),
               session(id='claude:a2', name='workspace-12', title='Tidy <b>docs</b>', state='idle', loc=pane('work', '7'), pid=112),
               session(id='codex:c1', kind='codex', name='codex-aaa111', title='Market research', state='working', loc=None, origin='Codex 桌面应用', pid=81661,
                       looks={'pid': 45303, 'loc': pane('marketing', '1')}),
               session(id='codex:c2', kind='codex', name='codex-bbb222', state='working', sub='network', parent='codex-aaa111', loc=None),
               session(id='codex:c3', kind='codex', name='codex-ccc333', state='ended', sub='recovery', parent='codex-aaa111', loc=None),
               session(id='cursor:u1', kind='cursor', name='cursor-1', title='Fix the build', state='waiting', loc=pane('tmux:st-demo', '%3', 'tmux'), pid=113),
               session(id='claude:h1', name='night-1', title='Nightly summary', state='working', loc=None, origin='后台服务（launchd）', pid=222),
               session(id='claude:g1', name='gone-1', title='Left long ago', state='gone', loc=pane('work', '9'))]
        groups = {'work': {'name': 'work', 'mux': 'zellij', 'clients': [{'session': 'work'}], 'agents': 2}, 'marketing': {'name': 'marketing', 'mux': 'zellij', 'clients': [], 'agents': 0},
                  'tmux:st-demo': {'name': 'st-demo', 'mux': 'tmux', 'sock': '/x', 'clients': [], 'agents': 1}, 'spare': {'name': 'spare', 'mux': 'zellij', 'clients': [], 'agents': 0}}
        js = r"""
const IN = JSON.parse(require("fs").readFileSync(0, "utf8")), out = {};
let LANG = 'zh';
const esc = s => String(s ?? '').replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
const tt = (zh, en) => (LANG === 'en' ? en : zh), S = { sessions: IN.sessions, groups: IN.groups, kept: [{ id: 's-1', live: 'claude:a1', title: 'The importer, as the person called it' }] };
const titleOf = s => s.title || s.name, originT = o => o, groupName = k => k.replace(/^tmux:/, ''), muxOf = k => (k.startsWith('tmux:') ? 'tmux' : 'zellij');
const attachCmd = k => (muxOf(k) === 'tmux' ? 'tmux attach -t ' + groupName(k) : 'zellij attach ' + k), dkK = id => '#/k/' + id, dkDot = st => '<i class="dk-dot st-' + st + '"></i>';
""" + part + r"""
const t = dkTerms(), card = DKC.terms(), html = card.html();
out.groups = t.groups.map(g => [g.g, g.name, g.mux, g.clients, g.term, g.cmd, g.rows.map(r => [r.title, r.st, r.kind, r.pane, r.href, r.term]), g.looks.map(r => [r.title, r.pane, r.where, r.term])]);
out.bare = t.bare.map(r => [r.title, r.st, r.kind, r.where, r.pid, r.subs, r.term]);
out.card = [card.title, card.n, (html.match(/class="dk-bkg"/g) || []).length, (html.match(/class="dk-bk"/g) || []).length, (html.match(/class="dk-bk look"/g) || []).length, (html.match(/class="dk-bk none"/g) || []).length];
out.safe = [html.includes('<b>docs</b>'), html.includes('Tidy &lt;b&gt;docs&lt;/b&gt;')];
out.says = [html.includes('没有终端连着'), html.includes('1 个终端连着'), html.includes('只读的窗口：开着「Market research」'), html.includes('开在「Codex 桌面应用」里'), html.includes('进程 81661'), html.includes('1 个子 agent'), html.includes('Left long ago')];
S.sessions = []; S.groups = {};
const none = DKC.terms(); out.none = [none.n, none.html().includes('现在没有终端')];
LANG = 'en'; S.sessions = IN.sessions; S.groups = IN.groups;
const en = DKC.terms().html(); out.en = [en.includes('no terminal attached'), en.includes('1 terminal attached'), en.includes('Open terminal'), en.includes('1 sub-agent') && !en.includes('1 sub-agents'), en.includes('In no terminal')];
console.log(JSON.stringify(out));
"""
        r = subprocess.run(['node', '-e', js], input=json.dumps({'sessions': ses, 'groups': groups}), capture_output=True, text=True, timeout=60)
        self.assertEqual(r.returncode, 0, r.stderr[-1500:])
        out = json.loads(r.stdout)
        # (the groups that hold something first; a window that only looks is told of in its group, and is not the session's place)
        self.assertEqual(out['groups'], [
            ['marketing', 'marketing', 'zellij', 0, '#/term/marketing', 'zellij attach marketing', [], [['Market research', '1', 'Codex 桌面应用', '#/term/marketing/1']]],
            ['tmux:st-demo', 'st-demo', 'tmux', 0, '#/term/tmux%3Ast-demo', 'tmux attach -t st-demo', [['Fix the build', 'you', 'Cursor', '%3', '', '#/term/tmux%3Ast-demo/%253']], []],
            ['work', 'work', 'zellij', 1, '#/term/work', 'zellij attach work',
             [['The importer, as the person called it', 'go', 'Claude Code', '4', '#/k/s-1', '#/term/work/4'], ['Tidy <b>docs</b>', 'idle', 'Claude Code', '7', '', '#/term/work/7']], []],
            ['spare', 'spare', 'zellij', 0, '#/term/spare', 'zellij attach spare', [], []]])
        # (in no terminal: what runs each, its process, and how many sub-agents it has at work; a sub-agent's thread is no row)
        self.assertEqual(out['bare'], [['Market research', 'go', 'Codex', 'Codex 桌面应用', 81661, 1, ''], ['Nightly summary', 'go', 'Claude Code', '后台服务（launchd）', 222, 0, '']])
        self.assertEqual(out['card'], ['终端和进程', 6, 5, 5, 1, 1])
        self.assertEqual((out['safe'], out['says'], out['none'], out['en']), ([False, True], [True, True, True, True, True, True, False], ['', True], [True] * 5))
        # (the desk keeps the card, the dock calls it up)
        self.assertRegex(desk, r'const DKS_KEY = /\^\(matters\|today\|bot\|you\|done\|clock\|terms\|')
        self.assertIn("call('terms', tt('终端', 'Terminals'), Object.keys(S.groups || {}).length)", desk)

    def test_the_desk_s_piles_and_the_line_drawn_for_each_thing_said(self):
        with open(os.path.join(HERE, 'web', 'desk.js')) as f:
            desk = f.read()
        part = desk[desk.index('// ---------- what became of words said to the bot'):desk.index('// (the piles as they lie.')] + desk[desk.index('const DLEDGER = {'):desk.index('function dkBuildSaid() {')]
        part += desk[desk.index('const DJOB = {'):desk.index('function dkTeamState(id)')] + desk[desk.index('// ---------- a team at work, as it is seen'):desk.index('function dkDrawTeam() {')]
        part += desk[desk.index('// (what the bot looked at before it decided'):desk.index('function dkWordRow(')] + desk[desk.index('// (a matter with no page yet: where its product can be seen'):desk.index('function dkRelayHtml(url) {')]
        js = r'''
const IN = JSON.parse(require("fs").readFileSync(0, "utf8")), out = {};
const esc = s => String(s ?? '').replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
let saved = null, innerWidth = 900, LANG = 'zh', drawn = 0;
const tt = (zh, en) => zh, store = { get: (k, d) => (k === 'deck.dkSurf' ? saved : d), set: (k, v) => { if (k === 'deck.dkSurf') saved = JSON.parse(JSON.stringify(v)); } };
const DK = { d: IN.d, asks: {}, sent: [], rest: new Set(), m: {}, was: 0, came: 0 }, S = IN.S, route = { name: 'desk' }, sig = {}, I = { chev: '' }, DI = { x: '', out: '', split: '' };
const dkWide = () => true, dkOn = () => true, render = () => { drawn++; }, $ = () => null, toast = () => {}, dkMatter = id => DK.d.cards.find(c => c.id === id), dkK = id => '#/k/' + id, dkHref = id => '#/m/' + encodeURIComponent(id);
const attention = s => s.state === 'waiting', DWST = { done: ['做完了', 'Done', 'done'], go: ['在做', 'Under way', 'go'], none: ['没有回音', 'No answer', 'idle'], next: ['下一步等你定', 'Next step is yours', 'you'], asked: ['答了', 'Answered', 'idle'], idea: ['收着了', 'Kept', 'idea'] }, dkCardSay = c => 'card ' + c, dkCardHref = c => '#/' + c, dkSrcHref = x => '#/src/' + x.id, dkSrcSay = x => 'said ' + x.id;
const dkAnsMd = t => '<p>' + esc(t) + '</p>', dkBlocksHtml = () => '', dkTicks = () => '0s', dkClock = () => '12:00', dkDot = st => '<i class="dk-dot st-' + st + '"></i>', dkDur = () => '1h', dkThreadHtml = c => (c.last ? '<div class="dk-thq">last</div>' : '') + '<div class="dk-acts"></div>', dkBoardHtml = () => '', dkWordRow = () => 'WORD', dkChip = (st, t) => '<span class="dk-chip st-' + st + '">' + t + '</span>', dkStill = () => true, setInterval = () => 0;
const document = { addEventListener() {}, activeElement: null }, PST = {}, dkProdState = id => (PST[id] = PST[id] || {}), dkProdBar = () => '', dkLoadM = () => {}, dkLoadProd = () => {}, dkAskLoad = () => {}, dkLoadSaid = () => {}, dkLoadMem = () => {}, dkDrawSaid = () => {}, dkDrawMem = () => {}, dkDrawModel = () => {}, dkGet = async () => null, dkAct = async () => ({}), dkAdTask = () => '', dkWhen = () => '';
''' + part + r'''
const piles = () => JSON.parse(JSON.stringify([DK.surf.piles, DK.surf.on])), card0 = (id, st) => ({ id, title: id, st, active: true, at: 1 });
out.first = piles();
// what a browser kept, whatever it is: only cards that can be, each once, and the words of the lines that are there
saved = IN.kept; DK.surf = dkSurfRead(); out.read = piles();
saved = { piles: 'x', on: 'y' }; DK.surf = dkSurfRead(); out.odd = piles();
saved = { piles: [] }; DK.surf = dkSurfRead(); out.cleared = piles();
// put on, pulled to the right, stacked where there is no room, brought to the top
saved = { piles: [['matters'], ['today']], on: 1 }; DK.surf = dkSurfRead();
dkPush('m:app', 'matters'); out.pulled = piles();
dkPush('board:app', 'm:app'); out.stacked = piles();
innerWidth = 1400; dkPush('prod:app', 'm:app'); out.room = piles();
dkPush('today'); out.front = piles();
dkPush('nope'); dkPush('m:a b'); out.bad = piles();
DK.surf.on = 0; dkPush('clock'); out.onPile = piles();
dkShut('today'); dkShut('prod:app'); out.shut = piles();
dkMove('board:app', 'new'); out.alone = piles();
dkMove('m:app', 2); out.moved = piles();
dkMove('clock', 0); out.same = piles();
out.keptAs = [saved.piles, saved.on, drawn > 8];
{ const was = JSON.stringify(DK.surf);
  DK.surf = { piles: [['m:a1', 'm:a2'], ...[3, 4, 5, 6, 7, 8, 9].map(i => ['m:b' + i])], on: 0, pins: [] }; dkMove('m:a2', 'new'); out.eight = [dkSurfHas('m:a2'), DK.surf.piles.length, DK.surf.piles[0].length];
  DK.surf = { piles: [['m:x'], Array.from({ length: 24 }, (_, i) => 'm:c' + i)], on: 0, pins: [] }; dkMove('m:x', 1); out.full = [dkSurfHas('m:x'), DK.surf.piles[1].length];
  DK.surf.on = 1; dkPush('m:new'); out.fed = [DK.surf.piles[1].length, dkSurfHas('m:c0'), dkSurfHas('m:c1'), dkSurfHas('m:new')];
  saved = { piles: [['matters'], ['today']], on: 0.5 }; DK.surf = dkSurfRead(); out.half = piles(); dkPush('clock'); out.halfPush = DK.surf.piles;
  DK.surf = JSON.parse(was); dkSurfKeep(); }
// a web page is a card by its address, and only an http(s) address with nothing odd in it is one
for (const k of ['web:http://127.0.0.1:22090/', 'web:https://x.example/a?b=1&c=2', 'web:javascript:alert(1)', 'web:https://x.example/a b', 'web:https://x.example/"><img>', 'web:ftp://x.example/', 's:7']) dkPush(k);
out.web = DK.surf.piles.flat().filter(k => /^(web|s):/.test(k)); for (const k of out.web) dkShut(k);
out.webCard = (c => [c.title, c.wide, c.full, typeof c.mount])(dkCard('web:http://127.0.0.1:22090/'));
DK.web['http://127.0.0.1:22090/'] = { v: { ok: true, why: '' } }; out.webShown = (c => [c.wide, c.full])(dkCard('web:http://127.0.0.1:22090/'));
out.keys = ['#/a/a-12ab34cd', '#/m/app', '#/m/a%20b/board', '#/m/app/product', '#/m/app/team', '#/m/app/p/t%3A1', '#/said', '#/mem', '#/model', '#/board', '#/k/k1', '#/review', 'https://x.example/#/m/app'].map(dkCardKey);
// the line drawn for words, and how they stand in a word
const rows = IN.rows, line = v => dkTraceSteps(v).map(x => [x.st, x.label]);
out.fates = rows.map(dkFate);
out.lines = rows.map(line);
const html = rows.map(v => dkTraceHtml('a:' + v.id, dkTraceSteps(v)));
out.safe = html.every(h => !/<img|<script/.test(h)) && html.join('').includes('&lt;img src=x onerror=alert(1)&gt;');
out.form = [/<textarea[^>]*data-dk-nexttext[^>]*>Do the &lt;thing&gt;<\/textarea>/.test(html[3]), /<option value="m:app" selected>/.test(html[3]), /<option value="p:\/w\/code">Work · ~\/code<\/option>/.test(html[3]), html[3].includes('/w/gone'), (html[3].match(/data-dk-next="/g) || []).length];
out.again = [/data-dk-nextopen="a-kept"/.test(html[5]), (DK.nextOpen.add('a-kept'), dkTraceSteps(rows[5]).map(x => x.st).join()), /data-dk-next="keep"/.test(dkTraceHtml('k', dkTraceSteps(rows[5])))];
DK.traceN = {}; dkTraceHtml('t', [1, 2].map(i => ({ st: 'idle', label: 'l', text: '', more: '' })));
out.grown = (dkTraceHtml('t', [1, 2, 3].map(i => ({ st: 'idle', label: 'l', text: '', more: '' }))).match(/ new/g) || []).length;
DK.asks['a-work'] = { v: rows[3] };
out.ledger = IN.said.map(w => dkRowFate(w, IN.words, IN.ideas));
// which word a sentence became: by when it was handed on, not by its words alone
out.word = [dkWordIn(IN.alike, 'k1', 'same  words', 1000).n, dkWordIn(IN.alike, 'k1', 'same words', 0).n, dkWordIn(IN.alike, 'k1', 'same words', 5000), dkWordIn(IN.alike, 'k9', 'same words', 0)];
out.step = [dkStepFate({ state: 'done', kept: 'k1', prompt: 'same words', at: 1000 }, 'answered', IN.alike, []), dkStepFate({ state: 'done', kept: 'k1', prompt: 'same words', at: 1500 }, 'answered', IN.alike, [])];
out.cards = ['a:a-work', 'm:gone', 'clock', 'matters'].map(k => { const c = dkCard(k); return [c.title, c.dot, String(c.n), c.href, c.wide]; });
// what was found for words: leaves while they are read (each with something running along its branch), the ones used once the answer is there
const seek = { id: 'a-seek', kind: 'work', state: 'answering', text: 't', at: 1, found: Array.from({ length: 12 }, (_, i) => ({ id: 'S' + (i + 1), kind: 'review', key: i ? 'd' + i : IN.bad })), sources: [] };
const l1 = dkLeaves(seek, true), l2 = dkLeaves(seek, true), l3 = dkLeaves({ ...seek, state: 'answered', sources: seek.found.slice(2, 5) }, false);
out.leaves = [(l1.match(/class="dk-leaf new"/g) || []).length, (l1.match(/<animateMotion/g) || []).length, l1.includes('还有 4 条'), (l2.match(/ new"/g) || []).length, (l3.match(/class="dk-leaf"/g) || []).length, l3.includes('<animateMotion'), l3.includes('另外读了 9 条，没用上'), /<img|<script/.test(l1), dkLeaves({ id: 'x', found: [], sources: [] }, true)];
out.seek = dkTraceSteps(seek).map(x => [x.st, !!x.seek, x.label]).pop();
// a team the bot drafted: the goal as written (escaped), the repository picked, the head count and the check in the form; once sent, the way to the team
const dkDate = () => 'D';
DK.d.cards.find(c => c.id === 'app').kind = 'repo';  // (a team is offered only matters with a repository)
const teamRow = { id: 'a-team', kind: 'work', state: 'answered', text: '派 4 个 agent 补测试', at: 1, sources: [], answer: '', next: { do: 'team', matter: 'app', prompt: 'Goal <b>bold</b>', n: 4, check: 'npm test', state: 'open', why: '' } };
const th = dkTraceHtml('a:a-team', dkTraceSteps(teamRow));
out.team = [dkTraceSteps(teamRow).pop().label, /data-dk-nextn/.test(th), /<option value="4" selected>4<\/option>/.test(th), /data-dk-nextcheck value="npm test"/.test(th), th.includes('Goal &lt;b&gt;bold&lt;/b&gt;'), /<option value="m:app" selected>/.test(th), /data-dk-next="go" data-ask="a-team"/.test(th)];
const sentRow = { ...teamRow, next: { ...teamRow.next, state: 'done', team: 't-12345678', at: 2 } };
out.teamSent = [...dkTraceSteps(sentRow).map(x => [x.st, x.label]).pop(), dkTraceHtml('a:x', dkTraceSteps(sentRow)).includes('href="#/m/app/team/t-12345678"')];
// a team at work: the way it goes, every piece placed right of what it waits for, a line from each of those, the agents with what each is at, what happened
const job = { id: 't-12345678', state: 'working', n: 3, goal: 'Add <tests>\nmore', branch: 'team-12345678', check: 'npm test', made: 1, round: 0, note: '', lead: 'k0', merged: '',
  pieces: [{ id: 'p1', title: 'base', brief: '', deps: [], state: 'merged', by: 'k1', tries: 0, note: '' }, { id: 'p2', title: 'api <x>', brief: '', deps: ['p1'], state: 'doing', by: 'k2', tries: 1, note: '' },
    { id: 'p3', title: 'ui', brief: '', deps: ['p1', 'p2'], state: 'todo', by: '', tries: 0, note: '' }, { id: 'p4', title: 'loop', brief: '', deps: ['p4', 'p9'], state: 'todo', by: '', tries: 0, note: '' }],
  log: [{ at: 3, what: 'sent back', text: 'p2: the check failed' }, { at: 2, what: 'merged', text: 'p1 base' }, { at: 1, what: 'made', text: 'Add tests' }],
  sessions: { k1: { for: 'p1', st: 'idle', line: '' }, k2: { for: 'p2', st: 'working', line: 'writing the api' } } };
const jv = dkJobView(job, 'app', true);
const left = id => Number((new RegExp('left:(\\d+)px;top:\\d+px;width:\\d+px;height:\\d+px" title="[^"]*">\\s*<div class="h"><b>' + id + '<').exec(jv) || [])[1]);
out.job = [(jv.match(/class="dk-jn /g) || []).length, (jv.match(/<path /g) || []).length, (jv.match(/<li class="past">/g) || []).length, /<li class="now">/.test(jv), jv.includes('没过检查，退回给它'),
  jv.includes('writing the api'), !/<tests>|<x>/.test(jv), jv.includes('退回 1 次'), /class="dk-jg"/.test(jv), (jv.match(/path class="st-done live"/g) || []).length, ['p1', 'p2', 'p3', 'p4'].map(left)];
out.jobDone = (j => [(j.match(/<li class="past">/g) || []).length, /data-dk-team="team_merge"/.test(j), /data-dk-team="team_stop"/.test(j)])(dkJobView({ ...job, state: 'done', pieces: job.pieces.map(p => ({ ...p, state: 'merged' })) }, 'app', false));
out.jobStopped = (j => [(j.match(/<li class="past">/g) || []).length, /<li class="stop">/.test(j)])(dkJobView({ ...job, state: 'stopped' }, 'app', false));
// what the bot looked at, and said, under words it read; a matter with no page: the places found for it
const lk = dkLooked({ steps: [{ tool: 'matters', arg: '' }, { tool: 'pages', arg: 'touhu <x>' }, { tool: 'pages', arg: 'touhu <x>' }, { tool: 'odd', arg: '' }], note: '打开了 <b>' });
out.looked = [(lk.match(/<i>/g) || []).length, lk.includes('所有事情'), lk.includes('「touhu &lt;x&gt;」的网页'), lk.includes('打开了 &lt;b&gt;'), dkLooked(null), dkLooked({ steps: [], note: '' })];
dkProdState('app').found = [{ url: 'http://127.0.0.1:5180/', what: 'node <s>', kind: 'running' }, { url: 'file:dist/index.html', what: '1 KB', kind: 'built' }];
const fh = dkFoundHtml('app');
dkProdState('app').found = []; const fn = dkFoundHtml('app'); dkProdState('app').found = null; const fw = dkFoundHtml('app');
out.found = [(fh.match(/data-dk-ptake=/g) || []).length, fh.includes('data-dk-ptake="file:dist/index.html"'), fh.includes('>dist/index.html<'), fh.includes('node &lt;s&gt;'), fh.includes('在跑的服务'), fn.includes('没有在跑的服务'), fw.includes('在找')];
// the card of what was said to the bot: a line for each, the latest question open with its line; a matter's card holds what was said to it today
DK.d.today = [{ work: 'a-work', text: IN.bad, st: 'next', at: 300 }, { show: 'a-s', text: 'the board', st: 'shown', card: 'board', matter: 'app', at: 200 }, { ask: 'a-ask', text: 'why', st: 'asked', at: 100 }, { idea: 'i-1', text: 'a thought', st: 'idea', matter: '', at: 90 },
  { kept: 'k1', seg: 1, n: 1, text: 'go on <b>', st: 'on', matter: 'app', at: 80 }, { held: 'a-h', text: 'held words', st: 'held', matter: 'app', at: 70 }, { idea: 'i-2', text: 'for the app', st: 'idea', matter: 'app', at: 60 }];
const bot = () => dkCard('bot').html(), opened = h => (h.match(/class="dk-be on"/g) || []).length;
DK.botOpen = ''; const b1 = bot();
out.bot = [dkCard('bot').n, (b1.match(/class="dk-be/g) || []).length, opened(b1), /data-dk-bot="a-work" aria-expanded="true"/.test(b1), b1.includes('下一步，等你定'), /<img/.test(b1), b1.includes('data-dk-nexttext')];
DK.botOpen = 'a-ask'; out.botPick = [/data-dk-bot="a-ask" aria-expanded="true"/.test(bot()), /data-dk-bot="a-work" aria-expanded="false"/.test(bot())];
DK.botOpen = '-'; out.botShut = opened(bot());
{ const was = DK.d.today;  // (the eighth sentence picked: it is the one open, and the list runs as far as it)
  DK.d.today = Array.from({ length: 9 }, (_, i) => ({ ask: 'a-q' + i, text: 'q' + i, st: 'asked', at: 900 - i }));
  DK.botOpen = 'a-q7'; const b = bot(); out.botFar = [(b.match(/class="dk-be/g) || []).length, /data-dk-bot="a-q7" aria-expanded="true"/.test(b), opened(b), b.includes('更早的 1 句')];
  DK.botOpen = ''; out.botNear = [(bot().match(/class="dk-be/g) || []).length, /data-dk-bot="a-q0" aria-expanded="true"/.test(bot())];
  DK.d.today = was; }
// an answer's leaves are the sources it names, also one beyond what was kept as found
const cut = dkLeaves({ id: 'a-cut', found: seek.found.slice(0, 3), sources: [{ id: 'S42', kind: 'review', key: 'late' }, seek.found[1]] }, false);
out.cut = [(cut.match(/class="dk-leaf"/g) || []).length, cut.includes('另外读了 2 条，没用上')];
// cards that pass take themselves off once used up and left alone; a pinned one, or one moved by hand, stays; the others stand
const before = JSON.stringify(DK.d);
DK.surf = { piles: [['matters', 'bot', 'm:app', 'm:idle', 'a:a-done', 'a:a-work', 'you', 'done', 'web:http://x.example/'], ['m:pinned']], on: 0, pins: ['m:pinned'] };
DK.d.cards = [card0('app', 'go'), card0('idle', 'idle'), card0('pinned', 'idle')]; DK.d.asks = []; DK.d.fresh = [{}]; DK.d.fresh_n = 1; DK.d.today = [];
DK.asks['a-done'] = { v: rows[9] }; DK.asks['a-work'] = { v: rows[3] };
out.done = DK.surf.piles.flat().filter(dkCardDone);
out.tidy = [dkTidy(1000), dkTidy(1000 + 179999), dkTidy(1000 + 180000)];
DK.touch['m:idle'] = 1000 + 170000; out.touched = dkTidy(1000 + 180000);
DK.d.today = [{ matter: 'idle', held: 'a-h', st: 'held' }]; out.busy = [dkCardDone('m:idle'), dkTidy(1000 + 400000)]; DK.d.today = [];
out.anew = [dkTidy(2000000), dkTidy(2000000 + 180000)];   // (used up anew: its three minutes begin anew)
dkMove('you', 1); out.movedPin = [DK.surf.pins, dkTidy(9000000)];
DK.d = JSON.parse(before);
DK.d.cards[0].last = 'x'; const mc = dkCard('m:app').html();
out.thread = [mc.includes('今天说给它的<span>3</span>'), (mc.match(/WORD/g) || []).length, mc.includes('dk-thq')];
console.log(JSON.stringify(out));'''
        row = lambda **kw: dict({'id': 'a-x', 'text': 'words', 'at': 100, 'kind': 'work', 'matter': '', 'why': '', 'state': 'answered', 'final': '', 'answer': '', 'sources': [], 'blocks': [], 'next': None, 'went': {}}, **kw)
        bad = '<img src=x onerror=alert(1)>'
        rows = [row(id='a-show', kind='show', why='board', matter='app', state='shown'),
                row(id='a-held', kind='say', matter='app', why=bad, state='judged', text=bad),
                row(id='a-sent', kind='say', matter='app', state='sent', final='app', went={'kept': 'k1', 'session': 'App · 1', 'how': 'type', 'at': 120}),
                row(id='a-work', text=bad, answer='It bears on ' + bad + ' [S1]', sources=[{'id': 'S1', 'kind': 'task'}], next={'do': 'start', 'matter': 'app', 'prompt': 'Do the <thing>', 'why': bad, 'state': 'open', 'idea': ''}),
                row(id='a-ask', kind='ask', state='answering'),
                row(id='a-kept', next={'do': 'keep', 'matter': 'app', 'prompt': '', 'why': 'a preference', 'state': 'kept', 'idea': 'i-1'}),
                row(id='a-done', next={'do': 'start', 'matter': 'app', 'prompt': 'go on', 'why': '', 'state': 'done', 'idea': '', 'kept': 'k2', 'session': 'New', 'how': 'start', 'at': 130}),
                row(id='a-fail', state='failed', answer='RuntimeError: exit 1', next={'do': 'start', 'matter': '', 'prompt': 'words', 'why': '', 'state': 'open', 'idea': ''}),
                row(id='a-none', kind='ask', answer='Nothing in the record.'), row(id='a-drop', kind='say', matter='app', state='dropped')]
        r = subprocess.run(['node', '-e', js], input=json.dumps({
            'd': {'now': 1000, 'cards': [{'id': 'app', 'title': 'The App', 'st': 'go', 'active': True, 'at': 990}], 'today': [{'kept': 'k2', 'text': 'go on', 'st': 'cut', 'steps': 0, 'matter': 'app', 'seg': 1, 'n': 1, 'at': 50}, {'kept': 'k2', 'text': 'go on', 'st': 'done', 'steps': 3, 'matter': 'app', 'seg': 1, 'n': 2, 'at': 131}], 'asks': [], 'fresh': []},
            'S': {'kept': [{'id': 'k1', 'live': 's1'}, {'id': 'k2', 'live': None}], 'sessions': [{'id': 's1', 'state': 'working', 'summary': 'reading the code', 'since': 900}],
                  'spaces': [{'name': 'Work', 'archived': 0, 'places': [{'path': '/w/code', 'show': '~/code', 'there': True}, {'path': '/w/gone', 'show': '~/gone', 'there': False}]}], 'plans': [], 'addons': []},
            'kept': {'piles': [['matters', 'matters', 'nope', 7, 'm:x y', 'a:a-1'], 'x', [], ['s:1', 's:9']], 'on': 99, 'says': {'1': {'text': 't'}}, 'n': 9}, 'bad': bad,
            'rows': rows, 'ideas': [{'id': 'i-used', 'state': 'used'}, {'id': 'i-gone', 'state': 'dropped'}, {'id': 'i-open', 'state': 'open'}],
            'alike': [{'kept': 'k1', 'text': 'same words', 'at': 500, 'st': 'cut', 'n': 1}, {'kept': 'k1', 'text': 'same words', 'at': 1010, 'st': 'go', 'n': 2}, {'kept': 'k1', 'text': 'same words', 'at': 1600, 'st': 'done', 'n': 3}, {'kept': 'k1', 'idea': 'i', 'text': 'same words', 'at': 1005, 'n': 4}],
            'words': [{'kept': 'k2', 'text': 'go  on', 'st': 'done'}, {'kept': 'k3', 'text': 'still at it', 'st': 'go'}, {'kept': 'k4', 'text': 'broke', 'st': 'cut'}],
            'said': [{'kept': 'k', 'st': 'done'}, {'kept': 'k', 'st': 'go'}, {'kept': 'k', 'st': 'cut'}, {'kept': 'k', 'st': 'none'}, {'kept': 'k', 'st': 'on'}, {'held': 'a-1', 'st': 'held'}, {'show': 'a-2', 'st': 'shown'},
                     {'ask': 'a-3', 'st': 'asking'}, {'ask': 'a-4', 'st': 'failed'}, {'ask': 'a-5', 'st': 'asked'}, {'idea': 'i-1', 'st': 'idea'}, {'idea': 'i-2', 'st': 'used'}, {'idea': 'i-3', 'st': 'dropped'},
                     {'work': 'a-6', 'state': 'answering'}, {'work': 'a-7', 'state': 'answered', 'next': {'state': 'open'}}, {'work': 'a-8', 'state': 'answered', 'next': {'state': 'kept'}}, {'work': 'a-9', 'state': 'failed', 'next': None},
                     {'work': 'a-10', 'state': 'answered', 'next': {'state': 'done', 'kept': 'k2', 'prompt': 'go on'}}, {'work': 'a-11', 'state': 'answered', 'next': {'state': 'done', 'kept': 'k3', 'prompt': 'still at it'}},
                     {'work': 'a-12', 'state': 'answered', 'next': {'state': 'done', 'kept': 'k4', 'prompt': 'broke'}}, {'work': 'a-13', 'state': 'answered', 'next': {'state': 'done', 'kept': 'k9', 'prompt': 'not seen yet'}}, {'work': 'a-14', 'state': 'answered', 'next': {'state': 'dropped'}},
                     {'ask': 'a-15', 'st': 'asked', 'state': 'answered', 'next': {'state': 'open'}}, {'ask': 'a-16', 'st': 'asked', 'state': 'answered', 'next': {'state': 'kept', 'idea': 'i-used'}}, {'gone': 'a-17', 'st': 'dropped'},
                     {'work': 'a-18', 'state': 'answered', 'next': {'state': 'kept', 'idea': 'i-gone'}}, {'work': 'a-19', 'state': 'answered', 'next': {'state': 'dropped', 'idea': 'i-open'}}]}),
            capture_output=True, text=True, timeout=30)
        self.assertEqual(r.returncode, 0, r.stderr[-900:])
        out = json.loads(r.stdout)
        self.assertEqual((out['first'], out['read'], out['odd'], out['cleared']), ([[['matters'], ['bot'], ['today']], 1], [[['matters', 'a:a-1']], 0], [[['matters'], ['bot'], ['today']], 1], [[], 0]))  # (a card for each sentence, as a browser may still hold from before, is none now; a desk the person cleared stays cleared)
        self.assertEqual((out['pulled'], out['stacked'], out['room']), ([[['matters'], ['today', 'm:app']], 1], [[['matters'], ['today', 'm:app', 'board:app']], 1], [[['matters'], ['today', 'm:app', 'board:app'], ['prod:app']], 2]))
        self.assertEqual((out['front'], out['bad'] == out['front'], out['onPile']), ([[['matters'], ['m:app', 'board:app', 'today'], ['prod:app']], 1], True, [[['matters', 'clock'], ['m:app', 'board:app', 'today'], ['prod:app']], 0]))
        self.assertEqual((out['shut'], out['alone'], out['moved'], out['same']), ([[['matters', 'clock'], ['m:app', 'board:app']], 0], [[['matters', 'clock'], ['m:app'], ['board:app']], 2], [[['matters', 'clock'], ['board:app', 'm:app']], 1], [[['matters', 'clock'], ['board:app', 'm:app']], 1]))
        # (nothing falls off the desk by a move: no ninth pile is made out of a card of a pile, a full pile takes no more by hand; a pile fed a twenty-fifth card lets its bottom one go, as a reload would)
        self.assertEqual((out['eight'], out['full'], out['fed']), ([True, 8, 2], [True, 24], [24, False, True, True]))
        self.assertEqual((out['half'], out['halfPush']), ([[['matters'], ['today']], 0], [['matters', 'clock'], ['today']]))  # (what the browser kept is read as a whole number)
        self.assertEqual((out['keptAs'], out['web'], out['webCard'], out['webShown']), ([[['matters', 'clock'], ['board:app', 'm:app']], 1, True], ['web:http://127.0.0.1:22090/', 'web:https://x.example/a?b=1&c=2'], ['127.0.0.1:22090', False, False, 'function'], [True, True]))
        self.assertEqual(out['keys'], ['a:a-12ab34cd', 'm:app', 'board:a b', 'prod:app', 'team:app', '', 'said', 'mem', 'model', 'board:app', '', '', 'm:app'])  # (a team's page: its card)
        self.assertEqual(out['team'], ['下一步：派一队，等你定', True, True, True, True, True, True])
        self.assertEqual(out['teamSent'], ['done', '派出去了', True])
        # (four pieces; three lines (p4 waits on itself and on one that is not there: neither is drawn); p1 merged; p2 at work, its line from p1 running; p3 two columns in, p4 in the first)
        self.assertEqual(out['job'], [4, 3, 1, True, True, True, True, True, True, 1, [6, 250, 494, 6]])
        self.assertEqual((out['jobDone'], out['jobStopped']), ([4, True, False], [1, True]))
        self.assertEqual(out['looked'], [3, True, True, True, '', ''])  # (each thing it looked at once; nothing of it read as markup)
        self.assertEqual(out['found'], [2, True, True, True, True, True, True])
        self.assertEqual(out['fates'], ['found', 'you', 'done', 'you', 'go', 'kept', 'done', 'you', 'found', 'off'])
        self.assertEqual([[s for s, _ in l] for l in out['lines']], [['said', 'done'], ['said', 'idle', 'you'], ['said', 'idle', 'done', 'go'], ['said', 'idle', 'done', 'you'], ['said', 'idle', 'go'], ['said', 'idle', 'idle', 'idea'],
                                                                     ['said', 'idle', 'idle', 'done', 'done'], ['said', 'idle', 'you', 'you'], ['said', 'idle', 'idle'], ['said', 'idle', 'idle']])
        self.assertEqual((out['lines'][2][3][1], out['lines'][6][4][1], out['lines'][3][2][1]), ('会话在干活', '做完了', '连到了 1 条记录'))  # (the line goes on into the session the words went to, and ends where its turn ended)
        self.assertEqual((out['safe'], out['form'], out['again'], out['grown']), (True, [True, True, True, False, 3], [True, 'said,idle,idle,you', False], 1))
        # (whether each thing said was carried out: a sentence handed on stands as the words it became stand in their session)
        self.assertEqual(out['ledger'], ['done', 'go', 'failed', 'failed', 'done', 'you', 'done', 'go', 'failed', 'done', 'kept', 'done', 'off', 'go', 'you', 'kept', 'failed', 'done', 'go', 'failed', 'done', 'off',
                                         'you', 'done', 'off', 'off', 'kept'])  # (a question the record had nothing on waits on the person; words cancelled are dropped; a thought stands as it stands now)
        self.assertEqual((out['word'], out['step']), ([2, 1, None, None], ['go', 'done']))  # (words alike said in the session before the handing on are other words)
        self.assertEqual(out['cards'], [[bad, 'you', '等你定', '#/a/a-work', False], ['一件事', '', '', '', False], ['定时', '', '', '#/plans', False], ['事', '', '1', '', False]])
        self.assertEqual((out['leaves'], out['seek']), ([8, 8, True, 0, 3, False, True, False, ''], ['go', True, '找到 12 条可能相关的，在读']))  # (leaves come in once, not again at each drawing)
        self.assertEqual((out['bot'], out['botPick'], out['botShut'], out['thread']), ([4, 4, 1, True, True, False, True], [True, True], 0, [True, 3, False]))
        self.assertEqual((out['botFar'], out['botNear'], out['cut']), ([8, True, 1, True], [6, True], [2, True]))
        # (used up: an idle matter, a sentence that has its end, an empty list. Not: a matter under way, a sentence whose step waits on the person, a list with something on it, and any card that stands)
        self.assertEqual(out['done'], ['m:idle', 'a:a-done', 'you', 'm:pinned'])
        self.assertEqual((out['tidy'], out['touched'], out['busy'], out['anew']), ([[], [], ['m:idle', 'a:a-done', 'you']], ['a:a-done', 'you'], [False, ['a:a-done', 'you']], [['a:a-done', 'you'], ['m:idle', 'a:a-done', 'you']]))  # (the matter that had something under way meanwhile begins its three minutes anew)
        self.assertEqual(out['movedPin'], [['m:pinned', 'you'], ['m:idle', 'a:a-done']])  # (put somewhere by hand: it stays)

    def test_an_answer_s_text_is_drawn_whatever_it_is_and_its_own_links_are_not_links(self):
        with open(os.path.join(HERE, 'web', 'app.js')) as f:
            app = f.read()
        with open(os.path.join(HERE, 'web', 'desk.js')) as f:
            desk = f.read()
        js = (app[app.index('const esc ='):].split('\n', 1)[0] + '\n' + app[app.index('// Markdown, as agents write it'):app.index('const clock = ts')] + '\nconst dkSrcHref = x => "#/src/" + x.id, dkSrcSay = x => "said " + x.id;\n'
              + desk[desk.index('function dkAnsMd(text, by) {'):desk.index('// ---------- an answer\'s blocks')]
              + '\nconst a = JSON.parse(require("fs").readFileSync(0, "utf8")); console.log(JSON.stringify(a.map(t => dkAnsMd(t, { S1: { id: "S1" } }))));'
              # (an answer is read again and again while its card lies there: what cannot be made into markup must not throw each time)
              + desk[desk.index('async function dkAskLoad(id, force) {'):desk.index('function dkAnsHtml(id, closable) {')]
              + '''
const DK = { asks: {} }, document = { hidden: false }, dkOn = () => false, waits = [];
let n = 0; const dkGet = () => new Promise(done => waits.push(() => done({ id: 'a-1', state: 'answered', next: { state: ++n > 1 ? 'done' : 'open' } })));
(async () => {
  dkAskLoad('a-1');                           // (a reading under way …)
  dkAskLoad('a-1', true);                     // (… when the step is taken: asked for again, at once)
  waits.shift()(); await new Promise(r => setTimeout(r, 5));
  const mid = [waits.length, DK.asks['a-1'].v.next.state];
  waits.shift()(); await new Promise(r => setTimeout(r, 5));
  console.log(JSON.stringify([mid, DK.asks['a-1'].v.next.state, n]));
})();''')
        r = subprocess.run(['node', '-e', js], input=json.dumps(['>' * 11500 + 'a', 'See [the page](https://x.example/a?b=1&c=2) and [mail](mailto:a@x.example) and <https://y.example> [S1] [S9].', '[one\ntwo](https://z.example)', 'plain [S1]',
                                                                  '漏洞已修 [S1]。下一句 [S1] [S1]，a&b [S1] c <y>[S1]', '- **一项**：说明 [S1]\n- 第二项']), capture_output=True, text=True, timeout=30)
        self.assertEqual(r.returncode, 0, r.stderr[-900:])
        md, again = [json.loads(l) for l in r.stdout.strip().split('\n')]
        self.assertTrue(all('<a ' not in h.replace('<a class="dk-srcm"', '') for h in md), md[1:])  # (no link of the answer's own is a link; a source's mark is)
        self.assertEqual((md[0].count('&gt;') > 11000, 'https://x.example/a?b=1&amp;c=2' in md[1], md[1].count('class="dk-srcm"'), md[3].count('class="dk-srcm"')), (True, True, 1, 1))
        self.assertEqual(again, [[1, 'open'], 'done', 2])  # (what was read before the step was taken is not what stays for half a minute)
        # (a mark keeps to the word before it and the stop after it; the 「&」 before one is not cut out of its entity)
        self.assertIn('<span class="dk-srcg">修 <a class="dk-srcm"', md[4])
        self.assertIn('</a>。</span>', md[4])
        self.assertEqual((md[4].count('class="dk-srcm"'), md[4].count('class="dk-srcg"'), 'a&amp;<span class="dk-srcg">b <a' in md[4], '&lt;y&gt;<span class="dk-srcg"><a' in md[4]), (5, 4, True, True))
        self.assertTrue(md[5].startswith('<div class="md"><ul><li><b>一项</b>：说<span class="dk-srcg">明 <a class="dk-srcm"'), md[5])  # (a list of an answer is a list: what the line of steps draws is not drawn on it, see the next test)

    def test_the_line_of_steps_styles_only_its_own_steps(self):
        # (an answer is drawn inside a step of the line, and its lists are lists of <li>: a rule for `.dk-trace li` laid each item
        # out as a row of columns, with the line's own spacing, and the text ran out of the card — 0.42.2, Ethan's bot cards)
        with open(os.path.join(HERE, 'web', 'desk.css')) as f:
            css = f.read()
        self.assertEqual(re.findall(r'\.dk-trace\s+li\b[^{]*', css), [])
        self.assertGreater(len(re.findall(r'\.dk-trace > li\b', css)), 10)

    def test_an_answer_s_blocks_are_drawn_by_the_page_s_own_templates(self):
        with open(os.path.join(HERE, 'web', 'desk.js')) as f:
            desk = f.read()
        blocks = desk[desk.index('function dkBlocksHtml(blocks, by) {'):desk.index('async function dkAskLoad(id, force) {')]
        js = ('const esc = x => String(x).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;"), dkSrcHref = x => "#/src/" + x.id, dkSrcSay = x => "said " + x.id;\n' + blocks +
              '\nconst a = JSON.parse(require("fs").readFileSync(0, "utf8")); console.log(JSON.stringify(a.map(b => dkBlocksHtml([b], { S1: { id: "S1" } }))));')
        bad = '<img src=x onerror=alert(1)>"'
        r = subprocess.run(['node', '-e', js], input=json.dumps([{'kind': 'numbers', 'items': [{'label': bad, 'value': bad, 'note': bad}]}, {'kind': 'table', 'title': bad, 'columns': [bad, 'b'], 'rows': [[bad, '2']]},
                                                                 {'kind': 'timeline', 'title': '', 'items': [{'when': bad, 'text': bad, 'note': '', 's': 'S1'}, {'when': 'w', 'text': 't', 'note': '', 's': 'S9'}]},
                                                                 {'kind': 'list', 'title': 'T', 'items': [{'text': bad, 'note': bad, 's': ''}]}, {'kind': 'choices', 'question': bad, 'options': [bad, 'next?']}, {'kind': 'html', 'html': bad}]), capture_output=True, text=True, timeout=30)
        self.assertEqual(r.returncode, 0, r.stderr[-600:])
        out = json.loads(r.stdout)
        self.assertTrue(all('<img' not in h and 'onerror=alert(1)&gt;&quot;' in h for h in out[:5]), out)  # (what a model gave is text wherever it stands: in a cell, a title, a button's own text and its attribute)
        self.assertEqual((out[5], out[2].count('class="dk-srcm"'), 'data-dk-askmore="next?"' in out[4], out[1].count('<td>')), ('', 1, True, 2))
        odd = subprocess.run(['node', '-e', js.replace('a.map(b => dkBlocksHtml([b], { S1: { id: "S1" } }))', '[dkBlocksHtml(a, {}), dkBlocksHtml(null, {}), dkBlocksHtml("x", {})]')],
                             input=json.dumps([None, 7, {'kind': 'table'}, {'kind': 'list', 'items': None}, {'kind': 'timeline', 'items': [None]}, {'kind': 'list', 'title': 'T', 'items': [{'text': 'still drawn'}]}]), capture_output=True, text=True, timeout=30)
        self.assertEqual(odd.returncode, 0, odd.stderr[-600:])  # (a block that cannot be drawn is left out: it does not take the answer with it)
        self.assertEqual((('still drawn' in json.loads(odd.stdout)[0]), json.loads(odd.stdout)[1:]), (True, ['', '']))

    def test_a_card_called_up_leads_to_a_page_that_is_there(self):
        with open(os.path.join(HERE, 'web', 'desk.js')) as f:
            desk = f.read()
        cards = desk[desk.index('const DCARD = {'):desk.index('// ---------- words the bot took to be for a matter')]
        js = ('const tt = (zh, en) => zh, dkMatter = id => (id === "m-1" ? { title: "应用 <b>" } : null);\n' + cards +
              '\nconst a = JSON.parse(require("fs").readFileSync(0, "utf8")); console.log(JSON.stringify(a.map(x => [dkCardHref(...x), dkCardSay(...x)])));')
        r = subprocess.run(['node', '-e', js], input=json.dumps([['board', 'm-1', ''], ['brief', 'm/1 ?', ''], ['sync', 'm-1', ''], ['review', '', 'week'], ['review', '', 'javascript:x'], ['said', '', ''],
                                                                 ['mem', '', ''], ['sessions', '', ''], ['nonsense', 'm-1', ''], ['board', '', ''], ['sync', '', ''], ['review', 'm-1', 'week'], ['sessions', 'm-1', '']]), capture_output=True, text=True, timeout=30)
        self.assertEqual(r.returncode, 0, r.stderr[-600:])
        self.assertEqual(json.loads(r.stdout), [['#/m/m-1/board', '应用 <b> 的看板'], ['#/m/m%2F1%20%3F', '简报'], ['#/sync/m-1', '应用 <b> 的对齐'], ['#/review/week', '简报（周报）'], ['#/review/day', '简报'],
                                                ['#/said', '说过的'], ['#/mem', '记住的'], ['#/', '会话'], ['#/desk', '桌面'], ['#/board', '看板'], ['#/align', '对齐'], ['#/review/week', '简报（周报）'],
                                                ['#/m/m-1', '应用 <b> 的会话']])  # (an address of this page, whatever was named; names are text, escaped where they are shown. The session of a matter, called up earlier: the matter, where its sessions are)
        # (asked for now, it is the session's own page that opens: the one the deck named, else the matter)
        self.assertIn("const own = j.card === 'sessions' && j.matter, to = own ? (j.kept ? dkK(j.kept) : dkHref(j.matter)) : dkCardHref(j.card, j.matter, j.span), key = desk && !own ? dkCardKey(to) : '';", desk)

    def test_a_window_made_narrow_on_a_page_of_the_desk_is_built_as_a_phone_reads_its_address(self):
        with open(os.path.join(HERE, 'web', 'desk.js')) as f:
            desk = f.read()
        build = desk[desk.index('window.build = function () {'):desk.index('function dkSidePatch()')]
        on = next(l for l in desk.split('\n') if l.startswith('const DKP = ')) + '\n' + next(l for l in desk.split('\n') if l.startswith('const dkOn = '))
        js = ('const window = {}, built = [], document = { documentElement: { classList: { toggle: () => {} } } }, sig = {}, DK = {}, closeOverlays = () => {};\nlet narrow = true, route = { name: "desk" };\n'
              'const phone = () => narrow, parseRoute = () => ({ name: "home" }), K2 = { build: () => built.push(route.name) }, dkBuildDesk = () => built.push("desk as this frame has it"), dkBuildMatter = () => built.push("matter as this frame has it");\n'
              + on + '\n' + build + '\nwindow.build(); route = { name: "session", id: "x" }; window.build(); route = { name: "review" }; window.build(); route = { name: "matter", id: "m-1" }; window.build();'
              'const ph = ["desk", "matter", "said", "answer", "mem", "sync", "team", "model", "review"].map(n => { route = { name: n }; return dkOn(); }); narrow = false; const wide = ["model", "review"].map(n => { route = { name: n }; return dkOn(); });'
              'console.log(JSON.stringify([built, ph, wide]));')
        r = subprocess.run(['node', '-e', js], capture_output=True, text=True, timeout=30)
        self.assertEqual(r.returncode, 0, r.stderr[-600:])
        # (a phone has this frame's pages, built by it; a session's page and the reports are the phone's own, built as they were)
        self.assertEqual(json.loads(r.stdout), [['desk as this frame has it', 'session', 'review', 'matter as this frame has it'], [True] * 8 + [False], [True, True]])

    def test_judged_words_go_only_in_front_of_the_person_and_only_the_words_a_control_was_drawn_for(self):
        with open(os.path.join(HERE, 'web', 'desk.js')) as f:
            desk = f.read()
        strip = desk[desk.index('// ---------- words the bot took to be for a matter'):desk.index('// ---------- a question answered from the record')]
        send = desk[desk.index('async function dkSend() {'):desk.index('// ---------- the desk ----------')]
        js = r'''
let now = 100000; Date.now = () => now;
let tick = null; const setInterval = fn => { tick = fn; };
const sent = [], toasts = []; let reply = b => ({ ok: true });
const els = { '#dkLine': { insertAdjacentHTML(pos, html) { els['#dkPend'] = { dataset: { pid: /data-pid="([^"]*)"/.exec(html)[1] }, n: { textContent: '' }, remove() { delete els['#dkPend']; }, querySelector() { return this.n; }, contains: () => false }; } }, '#dkSay': { value: '' } };
const $ = s => els[s] || null;
const document = { hidden: false, focus: true, hasFocus() { return this.focus; } };
const route = { name: 'said' }, kHref = k => '#/k/' + k.id, dkK = id => '#/k/' + id, dkDrawLive = () => {};
const DK = { pend: null, draft: '', picked: false, to: null, sending: false, sent: [], d: { cards: [{ id: 'm-1', title: 'App', active: true }, { id: 'm-2', title: 'Lib', active: true }] }, m: {} };
const esc = x => String(x), tt = (zh, en) => en, toast = (t, ok) => toasts.push(t), dkMatter = id => DK.d.cards.find(c => c.id === id), dkDrawLine = () => {}, dkAnsOpen = () => {}, dkPush = (...a) => pushed.push(a.slice(0, 2)), dkCardKey = h => (/product$/.test(h) ? 'prod:m-1' : ''), dkCardHref = (c, m) => '#/m/' + m + '/' + c, dkCardSay = c => c, dkOwn = () => '', dkFlockRelease = () => {}, pushed = [];
let desk = false; const dkSurfOn = () => desk, DKS_KEY = /^(bot|m:\S+|web:https?:\/\/[^\s<>"'`\\]{1,1992})$/;
const store = { get: (k, d) => d }, dkLineTo = () => (DK.picked ? DK.to : null);
const picks = [], dkProdState = id => id, dkProdPick = (c, name) => picks.push([c, name]), dkLoadProd = (id, force) => picks.push(['load', id, force]);
const dkAct = async b => { sent.push(b); return reply(b); };
''' + strip + send + r'''
const wait = () => new Promise(r => setTimeout(r, 0));
const run = async ms => { for (let t = 0; t < ms; t += 250) { now += 250; tick(); await wait(); } };
(async () => {
  const out = {};
  // out of sight: the clock does not run down, however long; in sight again, it starts anew and then they go
  dkPendSet({ id: 'a-1', text: 'ship it', matter: 'm-1', why: 'x' });
  document.hidden = true; await run(20000); out.hidden = sent.length;
  document.hidden = false; document.focus = false; await run(20000); out.unfocused = sent.length;
  document.focus = true; await run(3000); out.soon = sent.length; await run(4000); out.gone = sent.map(b => [b.do, b.id, b.judged]);
  // a hand on it holds it, pointer and keyboard each for itself
  sent.length = 0; dkPendSet({ id: 'a-2', text: 'second', matter: 'm-1', why: '' });
  DK.pend.over = true; DK.pend.focus = true; await run(15000);
  DK.pend.focus = false; await run(15000); out.held = sent.length;
  DK.pend.over = false; await run(8000); out.released = sent.length;
  // a control drawn for other words does nothing; one for these does, once
  sent.length = 0; dkPendSet({ id: 'a-3', text: 'third', matter: 'm-1', why: '' });
  await dkPendDo('now', 'm-2', 'a-2'); out.stale = sent.length;
  const twice = [dkPendDo('now', 'm-2', 'a-3'), dkPendDo('now', 'm-2', 'a-3')]; await Promise.all(twice);
  out.once = sent.map(b => [b.do, b.id, b.judged]);
  // keeping that fails, and a sending that fails: the words are back in the line
  sent.length = 0; reply = () => ({ ok: false }); els['#dkSay'].value = ''; DK.draft = '';
  dkPendSet({ id: 'a-4', text: 'fourth', matter: 'm-1', why: '' }); await dkPendDo('keep', null, 'a-4'); out.keepFailed = [els['#dkSay'].value, DK.pend];
  els['#dkSay'].value = ''; DK.draft = '';
  dkPendSet({ id: 'a-5', text: 'fifth', matter: 'm-1', why: '' }); await run(8000); out.sendFailed = [els['#dkSay'].value, DK.pend];
  // at the line: "keep it" picked is kept whatever a model would say; with a strip up nothing new is read
  sent.length = 0; reply = b => (b.do === 'tell' ? { ok: true, kind: 'say', judged: 'a-6', matter: 'm-1', why: '' } : { ok: true });
  els['#dkSay'].value = 'keep this'; DK.draft = 'keep this'; DK.picked = true; DK.to = null; await dkSend(); out.picked = sent.map(b => b.do);
  sent.length = 0; els['#dkSay'].value = 'read this'; DK.picked = false; await dkSend(); out.read = [sent.map(b => b.do), DK.pend && DK.pend.id];
  els['#dkSay'].value = 'and this meanwhile'; await dkSend(); out.blocked = [sent.length, els['#dkSay'].value, toasts.length > 0];
  // the line written over while the first words were out, and they did not go: they come back
  DK.pend = null; sent.length = 0; reply = async b => { els['#dkSay'].value = 'written meanwhile'; DK.draft = 'written meanwhile'; return { ok: false }; };
  els['#dkSay'].value = 'first words'; await dkSend(); out.back = els['#dkSay'].value;
  // on the desk: words that are nothing but an address are that page, in a card, and nothing is sent; which card other words bring
  desk = true; els['#dkLine'].getBoundingClientRect = () => ({}); DK.pend = null; DK.picked = false; DK.to = null; DK.surf = { n: 0, says: {} };
  const say = async (text, ans) => { sent.length = 0; pushed.length = 0; reply = () => ans || { ok: true }; els['#dkSay'].value = text; DK.draft = text; await dkSend(); return [sent.map(b => b.do), pushed.map(a => a[0]), els['#dkSay'].value]; };
  out.addr = [await say('http://127.0.0.1:17302/m-1'), await say('打开 HTTP://x.example/A?b=1'), await say('open https://x.example/a b'), await say('http://x.example/"><img>', { ok: true, kind: 'work', ask: 'a-9' })];
  DK.picked = true; DK.to = null; out.addrKept = await say('http://127.0.0.1:17302/', { ok: true, idea: 'i-1', matter: '' }); DK.picked = false;
  DK.pend = null; out.cards = [await say('a question', { ok: true, kind: 'ask', ask: 'a-7' }), await say('fits none', { ok: true, kind: 'work', ask: 'a-8' }), await say('for it', { ok: true, kind: 'say', judged: 'a-6', matter: 'm-1', why: '' })];
  DK.pend = null; out.cards.push(await say('a thought', { ok: true, kind: 'idea', idea: 'i-2', matter: '' }), DK.botOpen);
  // words that name a matter, read by the bot before they go: a page comes up, or they are shown first. Neither is "typed into its session"
  DK.pend = null; DK.picked = true; DK.to = 'm-1'; DK.sent.length = 0;
  out.namedShow = [await say('open the m-1 page', { ok: true, kind: 'show', card: 'product', matter: 'm-1', span: 'day' }), DK.sent.length];
  // … a page of it by the name it was given: that one is picked before the card comes up, and the pages are read anew
  picks.length = 0; toasts.length = 0; DK.picked = false;
  out.pageShow = [await say('open the console', { ok: true, kind: 'show', card: 'product', matter: 'm-1', span: 'day', page: 'console' }), picks.slice(), toasts.slice()];
  picks.length = 0; out.plainShow = [await say('the product', { ok: true, kind: 'show', card: 'product', matter: 'm-1', span: 'day', page: '' }), picks.slice()];
  DK.picked = true; DK.to = 'm-1'; out.namedSay = [await say('open the m-1 switch', { ok: true, kind: 'say', judged: 'a-10', matter: 'm-1', why: '' }), DK.sent.length, DK.pend && DK.pend.id];
  DK.pend = null; DK.picked = true; DK.to = 'm-1'; out.namedSent = [await say('do it', { ok: true, how: 'type', kept: 'k1', session: 'S' }), DK.sent.length];
  console.log(JSON.stringify(out));
})();
'''
        r = subprocess.run(['node', '-e', js], capture_output=True, text=True, timeout=60)
        self.assertEqual(r.returncode, 0, r.stderr[-900:])
        out = json.loads(r.stdout)
        self.assertEqual((out['hidden'], out['unfocused'], out['soon'], out['gone']), (0, 0, 0, [['say', 'm-1', 'a-1']]))
        self.assertEqual((out['held'], out['released']), (0, 1))
        # (an address that holds a matter's name is still an address; its scheme is read whatever its case; one that is no address is words like any other)
        self.assertEqual(out['addr'], [[[], ['web:http://127.0.0.1:17302/m-1'], ''], [[], ['web:http://x.example/A?b=1'], ''], [['tell'], [], ''], [['tell'], ['bot'], '']])
        self.assertEqual(out['addrKept'], [['idea'], ['bot'], ''])  # (kept by the person's own pick: kept, and not opened as a page)
        self.assertEqual(out['cards'], [[['tell'], ['bot'], ''], [['tell'], ['bot'], ''], [['tell'], ['m:m-1'], ''], [['tell'], ['bot'], ''], 'a-8'])
        self.assertEqual((out['namedShow'], out['namedSay'], out['namedSent']), ([[['say'], ['prod:m-1'], ''], 0], [[['say'], ['m:m-1'], ''], 0, 'a-10'], [[['say'], ['m:m-1'], ''], 1]))
        self.assertEqual(out['pageShow'], [[['tell'], ['prod:m-1'], ''], [['m-1', 'console'], ['load', 'm-1', True]], ['Called up: product · console']])
        self.assertEqual(out['plainShow'][1], [['load', 'm-1', True]])  # (no page named: the one in view stays)
        self.assertEqual((out['stale'], out['once']), (0, [['say', 'm-2', 'a-3']]))
        self.assertEqual((out['keepFailed'], out['sendFailed']), (['fourth', None], ['fifth', None]))
        self.assertEqual((out['picked'], out['read'], out['blocked']), (['idea'], [['tell'], 'a-6'], [1, 'and this meanwhile', True]))
        self.assertEqual(out['back'], 'first words written meanwhile')

    def test_a_turns_way_to_its_answer_folds_into_one_line(self):
        with open(os.path.join(HERE, 'web', 'kept.js')) as f:
            kept = f.read()
        turns = kept[kept.index('const KTURN_REST ='):kept.index('function kChatHtml(')]
        span = next(l for l in kept.split('\n') if l.startswith('const kSpan ='))
        js = ('const tt = (zh, en) => zh, esc = x => String(x), chev = () => "";\n' + span + '\n' + turns +
              '\nconst a = JSON.parse(require("fs").readFileSync(0, "utf8"));'
              '\nconsole.log(JSON.stringify(a.map(([nodes, working, open]) => kTurns(nodes, working, new Map(open || [])))));')
        U = lambda at, t='ask': {'type': 'user', 'html': f'[{t}]', 'at': at}
        A = lambda at, t: {'type': 'assistant', 'html': f'<{t}>', 'at': at}
        T = lambda at, steps, pics=0, since=0: {'type': 'steps', 'html': f'(steps{steps})', 'from': since or at, 'at': at, 'steps': steps, 'pics': pics}
        L = {'type': 'line', 'html': '|line|'}
        long = [U(100), A(110, 'looking'), T(130, 40, 3, 111), A(140, 'nearly'), T(700, 21, 1, 142), A(712, 'answer'), U(800, 'next'), T(810, 5), A(820, 'short')]  # (its steps begin seconds after its words, and run long)
        run = lambda *cases: (lambda r: (self.assertEqual(r.returncode, 0, r.stderr[-600:]), json.loads(r.stdout))[1])(
            subprocess.run(['node', '-e', js], input=json.dumps(list(cases)), capture_output=True, text=True, timeout=30))
        # (woken with no word from the person five minutes after its answer; twenty seconds between its words and a step is the same turn going on;
        # and once more, its next words coming forty seconds after an answer)
        woken = [U(100), A(110, 'on it'), T(130, 5, 0, 112), A(140, 'first answer'), T(460, 3, 0, 440), A(470, 'reading'), T(480, 2), A(500, 'nearly'), T(530, 1, 0, 520), A(540, 'second answer'), A(580, 'on the next'), T(590, 4), A(600, 'third answer')]
        done, working, held, edge, woke, woke_on = run([long, False], [long + [U(900, 'more'), A(905, 'on it'), T(910, 2)], True],
                                                       [long, False, [['t100', True]]], [[A(5, 'p'), T(6, 1), L, A(9, 'p2'), T(0, 2), A(0, 'end')], False],
                                                       [woken, False], [woken, True])
        fold = '<details class="kturn" data-k="t100" data-def="0"><summary><span>做了 61 步 · 2 句进度 · 4 张图 · 用时 10 分 12 秒</span></summary><div class="kturn-b"><looking>(steps40)<nearly>(steps21)</div></details>'
        self.assertEqual(done, '[ask]' + fold + '<answer>[next](steps5)<short>',
                         'the way is one line that says how much it was and how long; the answer stands in full; one run of steps is a line already')
        self.assertTrue(working.endswith('[more]<details class="kturn" data-k="t900" data-def="1" open><summary><span>做了 2 步 · 1 句进度</span></summary><div class="kturn-b"><on it>(steps2)</div></details>'),
                        'the turn it is still at stays open, all of it: it has no answer yet')
        self.assertIn('<details class="kturn" data-k="t100" data-def="0" open>', held, 'one the person opened stays open')
        self.assertEqual(edge, '<p>(steps1)|line|<details class="kturn" data-k="t9" data-def="0"><summary><span>做了 2 步 · 1 句进度</span></summary><div class="kturn-b"><p2>(steps2)</div></details><end>',
                         'a line across the conversation ends a turn; with no time to its answer, no duration is said')
        first = '[ask]<details class="kturn" data-k="t100" data-def="0"><summary><span>做了 5 步 · 1 句进度 · 用时 40 秒</span></summary><div class="kturn-b"><on it>(steps5)</div></details><first answer>'
        second = '<details class="kturn" data-k="t440" data-def="0"><summary><span>做了 6 步 · 2 句进度 · 用时 1 分 40 秒</span></summary><div class="kturn-b">(steps3)<reading>(steps2)<nearly>(steps1)</div></details><second answer>'
        third = '<details class="kturn" data-k="t580" data-def="0"><summary><span>做了 4 步 · 1 句进度 · 用时 20 秒</span></summary><div class="kturn-b"><on the next>(steps4)</div></details><third answer>'
        self.assertEqual(woke, first + second + third,
                         'where it said something and then rested a turn ended: that answer stays in sight; seconds before a step are the same turn going on')
        self.assertEqual(woke_on, first + second + '<details class="kturn" data-k="t580" data-def="1" open><summary><span>做了 4 步 · 2 句进度</span></summary>'
                                                   '<div class="kturn-b"><on the next>(steps4)<third answer></div></details>',
                        'at work, only the turn it is still at is open: the ones before it have their answers')

    def test_the_sidebars_list_stays_where_the_person_left_it(self):
        with open(os.path.join(HERE, 'web', 'kept.js')) as f:
            kept = f.read()
        place = kept[kept.index('const kSideList ='):kept.index('function kDrawSide() {')]
        # (a list as the page writes one: new, at its top; a row's place on the screen is its place in the list less how far the list is pulled.
        # one drawing: what is held of the list there was, then the list there is now put)
        js = ('const $ = () => null, KV = { view: "space", sort: "at" }, kHref = k => `#/k/${k.id}`;\nlet route = {}, list = null;\n' + place + '''
const make = (kind, rows) => { const l = { className: kind, scrollTop: 0, shown: 0 }; l.rows = Object.entries(rows).map(([id, at]) => ({ id, getAttribute: () => `#/k/${id}`,
  getBoundingClientRect: () => ({ top: at - l.scrollTop }), scrollIntoView: () => { l.shown++; } })); l.querySelectorAll = () => l.rows; return l; };
const again = (kind, rows, written = true) => { const held = written ? kSideHold(list) : null; if (written) list = make(kind, rows);
  kSidePut(list, list.rows.find(r => r.id === route.kept), written, held); return [list.scrollTop, list.shown]; };
const out = {}, rows = { a: 0, b: 400, c: 800 };
out.first = again('ks-list', rows);
list.scrollTop = 600; out.drawn = again('ks-list', rows); out.same = again('ks-list', rows, false);
route = { kept: 'c' }; out.opened = again('ks-list', { a: 0, c: 764 });
list.scrollTop = 300; out.all = again('ks-list', { a: 0, c: 764 });
out.strip = again('kr-list', {}); list.scrollTop = 50; out.strip2 = again('kr-list', {});
out.full = again('ks-list', { a: 0, c: 764 }); out.strip3 = again('kr-list', {});
KV.sort = 'name'; out.order = again('kr-list', {}); out.orderFull = again('ks-list', { a: 0, c: 764 });
list.scrollTop = 120; route = { kept: 'z' }; out.fresh = again('ks-list', { a: 0, c: 764, z: 900 });
console.log(JSON.stringify(out));''')
        r = subprocess.run(['node', '-e', js], capture_output=True, text=True, timeout=30)
        self.assertEqual(r.returncode, 0, r.stderr[-600:])
        o = json.loads(r.stdout)
        self.assertEqual(o['first'], [0, 0])
        self.assertEqual(o['drawn'], [600, 0], 'written again, the list is where the person pulled it to')
        self.assertEqual(o['same'], [600, 0])
        self.assertEqual(o['opened'], [564, 1], 'a row above it went: the row just opened is where it was clicked, and it is seen to be in sight, once')
        self.assertEqual(o['all'], [300, 0], 'everything drawn again: the list does not go back to the open session\'s row')
        self.assertEqual([o['strip'], o['strip2'], o['full'], o['strip3']], [[0, 0], [50, 0], [300, 0], [50, 0]],
                         'the full list and the strip each keep their own place across folding the sidebar')
        self.assertEqual([o['order'], o['orderFull']], [[0, 0], [0, 0]], 'ordered another way it is another list: from its top')
        self.assertEqual(o['fresh'], [120, 1], 'a session opened that had no row: the list stays, and its row is brought into sight')

    def test_lists_nest_and_keep_their_numbers(self):
        nested, mixed, later, code, loose, boxes = self.md(
            '1. **One**（a）\n   - under one\n   - wrapped\n     onto a second line\n\n2. **Two**\n   - under two\n\n3. Three',
            '- a\n  - a1\n    - a11\n  - a2\n- b\n1. one\n2. two',
            'Before.\n\n3. third\n4. fourth',
            '- step\n  ```sh\n  ls -la\n  ```\n- next',
            '1. first\n\n   more of the first\n\n2. second',
            '- [ ] to do\n- [x] done')
        self.assertEqual(nested, '<ol><li><b>One</b>（a）<ul><li>under one</li><li>wrapped onto a second line</li></ul></li>'
                                 '<li><b>Two</b><ul><li>under two</li></ul></li><li>Three</li></ol>',
                         'what is under an item stays under it, and an empty line does not begin the numbers again')
        self.assertEqual(mixed, '<ul><li>a<ul><li>a1<ul><li>a11</li></ul></li><li>a2</li></ul></li><li>b</li></ul><ol><li>one</li><li>two</li></ol>')
        self.assertEqual(later, '<p>Before.</p><ol start="3"><li>third</li><li>fourth</li></ol>', 'a list that begins at 3 says 3')
        self.assertEqual(code, '<ul><li>step<pre><code>ls -la</code></pre></li><li>next</li></ul>')
        self.assertEqual(loose, '<ol><li><p>first</p><p>more of the first</p></li><li>second</li></ol>')
        self.assertEqual(boxes, '<ul><li class="tk"><span class="tkb">☐</span>to do</li><li class="tk"><span class="tkb">☑</span>done</li></ul>')

    def test_headings_keep_their_level_and_a_short_cell_its_line(self):
        heads, rule, table, plain = self.md(
            '# A\n## B\n### C\n##### E\nwords', 'above\n\n---\n\nbelow',
            '| 工具 | 最大的不同 |\n|---|---|\n| herdr | 一个替代 tmux 和 Zellij 位置的终端多路复用器 |',
            'one\ntwo\n- item\nafter')
        self.assertEqual(heads, '<h6 class="h1">A</h6><h6 class="h2">B</h6><h6 class="h3">C</h6><h6 class="h4">E</h6><p>words</p>')
        self.assertEqual(rule, '<p>above</p><hr><p>below</p>')
        self.assertEqual(table, '<table><thead><tr><th class="nw">工具</th><th class="nw">最大的不同</th></tr></thead><tbody>'
                                '<tr><td class="nw">herdr</td><td>一个替代 tmux 和 Zellij 位置的终端多路复用器</td></tr></tbody></table>',
                         'a name is not broken in two; a sentence may wrap')
        self.assertEqual(plain, '<p>one<br>two</p><ul><li>item</li></ul><p>after</p>')

    def test_what_a_search_finds_in_conversations_is_one_row_a_session(self):
        hit = lambda kept, line, who='assistant', **k: {'kept': kept, 'title': f'T {kept}', 'who': who, 'at': 0, 'archived': False, 'line': line, **k}
        rows = self.run_js({'q': 'sturnus', 'hits': [hit('s-1', '…**用量页**：`Sturnus` 已经在读 <b>'), hit('s-1', 'again sturnus'), hit('s-1', 'sturnus thrice'),
                                                     hit('s-2', '## Sturnus | 表格 | --- | :---: | *斜', 'user', archived=True)]})
        self.assertEqual([(r['href'], r['label'], r['loc'], r['said']) for r in rows], [('#/k/s-1', 'T s-1', '3 处', True), ('#/k/s-2', 'T s-2', '', True)])
        self.assertEqual(rows[0]['subHtml'], '它说过：…用量页：<mark>Sturnus</mark> 已经在读 &lt;b&gt;', 'its marks for bold and code are not shown; what it wrote is not run as HTML')
        self.assertEqual(rows[1]['subHtml'], '已归档 · 你说过：<mark>Sturnus</mark> 表格 斜', 'nor a table\'s bars and rules')


if __name__ == '__main__':
    unittest.main()
