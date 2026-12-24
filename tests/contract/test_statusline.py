"""Claude Code's status line, run through amail's: `amail statusline CMD` runs the person's own command on the same
input and shows what it shows. Asked of amail as an install has it (for the compiled program: `sturnus` started by
the name `amail`), which is the program every redraw of every session starts."""
import json
import os
import shutil
import threading
import time
import unittest

from .harness import IMPL, Home

# (the Python hands the person's command what the session said, to the letter)
RUST = unittest.skipIf(IMPL == 'python', 'since 0.60.0: the account\'s limits in place of the session\'s own')


class TheStatusLine(unittest.TestCase):
    def test_the_person_s_own_line_is_run_and_what_it_shows_is_shown(self):
        h = Home()
        self.addCleanup(h.remove)
        pay = json.dumps({'version': '2.1.330', 'model': {'display_name': 'a model'}})
        r = h.amail('statusline', 'echo mine; cat >/dev/null', stdin=pay)
        self.assertEqual((r.returncode, r.stdout, r.stderr), (0, 'mine\n', ''))
        # (its input is the person's command's input, and its exit code theirs)
        r = h.amail('statusline', 'cat; exit 3', stdin=pay)
        self.assertEqual((r.returncode, r.stdout, r.stderr), (3, pay, ''))
        # (amail's alone: nothing of the person's to run, and nothing said of who is asking)
        r = h.amail('statusline', stdin=pay)
        self.assertEqual((r.returncode, r.stderr), (0, ''))

    def home(self, who='one'):
        """A home with WHO signed in to Claude Code there."""
        h = Home()
        self.addCleanup(h.remove)
        self.took = {}
        if who:
            self.sign_in(h, who)
        return h

    def draw(self, h, sid, written, took, windows, env=None):
        """What the person's own command is given of the limits, when the session SID (last answered at WRITTEN, None:
        its conversation is gone from the disk; its answers took TOOK milliseconds in all) says WINDOWS of them:
        {window: (used, when it starts anew or None)}."""
        talk = os.path.join(h.dir, sid + '.jsonl')
        if written is not None:
            open(talk, 'w').close()
            os.utime(talk, (written, written))
        pay = {'version': '2.1.330', 'session_id': sid, 'transcript_path': talk, 'model': {'display_name': 'a model'}}
        if windows:
            pay['rate_limits'] = {k: {'used_percentage': u, **({'resets_at': r} if r else {})} for k, (u, r) in windows.items()}
        if took is not None:
            pay['cost'] = {'total_cost_usd': 0.0, 'total_api_duration_ms': took}
        r = h.amail('statusline', 'cat', stdin=json.dumps(pay), env=env)
        self.assertEqual((r.returncode, r.stderr), (0, ''))
        got = json.loads(r.stdout).get('rate_limits')
        return got and {k: (w['used_percentage'], w.get('resets_at')) for k, w in got.items()}

    def says(self, h, sid, written, env=None, **windows):
        """The same of a session's line drawn again: with nothing answered since."""
        if sid not in self.took:
            # (Claude Code draws it as a session begins, before any answer)
            self.took[sid] = 0
            self.draw(h, sid, written, 0, {}, env)
        return self.draw(h, sid, written, self.took[sid], windows, env)

    def hears(self, h, sid, written, env=None, **windows):
        """The same of a session that was just answered, and told WINDOWS with that."""
        self.says(h, sid, written, env)
        self.took[sid] += 500
        return self.says(h, sid, written, env, **windows)

    def sign_in(self, h, who):
        with open(os.path.join(h.env['HOME'], '.claude.json'), 'w') as f:
            f.write(json.dumps({'note': 'the "oauthAccount": {"accountUuid": "none"} of a text', **({'oauthAccount': {'accountUuid': who}} if who else {})}))

    def noted(self, h, *of):
        return os.path.join(h.env['AMAIL_HOME'], 'limits', *of)

    @RUST
    def test_a_session_long_idle_is_given_the_account_s_newest_limits(self):
        h = self.home()
        now = int(time.time())
        week = now + 200000
        self.assertEqual(self.hears(h, 'busy-session', now - 5, seven_day=(44, week)), {'seven_day': (44, week)})
        # (its five hours are over, and its week's figure is two days old)
        self.assertEqual(self.says(h, 'idle-session', now - 170000, five_hour=(91, now - 150000), seven_day=(12, week)), {'seven_day': (44, week)})
        # (one just opened has had no answer, and knows none)
        self.assertEqual(self.says(h, 'new-session', now), {'seven_day': (44, week)})
        # (the busy one goes on, and the idle one with it)
        self.hears(h, 'busy-session', now, seven_day=(45, week))
        self.assertEqual(self.says(h, 'idle-session', now - 170000, seven_day=(12, week)), {'seven_day': (45, week)})
        # (a session that runs by a key or by another service neither tells of the account's limits nor is told)
        for k in ('ANTHROPIC_API_KEY', 'ANTHROPIC_BASE_URL'):
            env = {k: 'made-up'}
            self.assertIsNone(self.says(h, 'other-new', now, env=env))
            self.assertEqual(self.hears(h, 'other-one', now, env=env, seven_day=(99, week)), {'seven_day': (99, week)})
        self.assertEqual(self.says(h, 'new-session', now), {'seven_day': (45, week)})
        # (what cannot be read as Claude Code's is passed on to the letter, and so is nothing at all)
        for raw in ('{"session_id": "cut-sho', '[1]', ''):
            self.assertEqual(h.amail('statusline', 'cat', stdin=raw).stdout, raw)

    @RUST
    def test_what_was_heard_of_one_account_is_not_told_of_another(self):
        h = self.home()
        now = int(time.time())
        week = now + 200000
        self.hears(h, 'a-session', now - 50, seven_day=(80, week))
        self.assertEqual(self.says(h, 'new-session', now), {'seven_day': (80, week)})
        self.sign_in(h, 'two')
        self.assertIsNone(self.says(h, 'new-session', now), 'nothing is known of this one yet')
        self.assertIsNone(self.says(h, 'a-session', now - 50, seven_day=(80, week)), 'and what a session still says is of the other')
        # (one of its windows heard: the other is not made up from the first account's)
        self.assertEqual(self.hears(h, 'b-session', now, five_hour=(3, now + 9000)), {'five_hour': (3, now + 9000)})
        self.assertEqual(self.says(h, 'a-session', now - 50, seven_day=(80, week)), {'five_hour': (3, now + 9000)})
        # (answered again, by the account signed in now)
        self.assertEqual(self.hears(h, 'a-session', now, seven_day=(6, week)), {'five_hour': (3, now + 9000), 'seven_day': (6, week)})
        # (signed out: nothing of it is told, and nothing is lost)
        self.sign_in(h, '')
        self.assertIsNone(self.says(h, 'new-session', now))
        self.sign_in(h, 'two')
        self.assertEqual(self.says(h, 'new-session', now), {'five_hour': (3, now + 9000), 'seven_day': (6, week)})

    @RUST
    def test_a_session_whose_note_is_lost_brings_no_other_account_s_figures(self):
        # (each way in which what was noted of the session does not say what its figures are, before another signs in)
        now = int(time.time())
        week, five = now + 200000, now + 9000
        told = {'five_hour': (3, five), 'seven_day': (80, week)}

        def cut(f):
            with open(f, 'w') as x:
                x.write('{"windows":')

        def less(f):
            with open(f) as x:
                d = json.load(x)
            del d['windows']['seven_day']
            with open(f, 'w') as x:
                json.dump(d, x)

        for harm in (cut, less, os.remove, lambda f: None):
            h = self.home()
            self.hears(h, 'a-session', now - 60, **told)
            harm(self.noted(h, 'said', 'claude-a-session.json'))
            self.sign_in(h, 'two')
            self.says(h, 'a-session', now - 60, **told)
            self.assertIsNone(self.says(h, 'b-session', now))
            # (nor by leaving out when its window ends)
            self.says(h, 'a-session', now - 60, **{**told, 'seven_day': (80, None)})
            self.assertIsNone(self.says(h, 'b-session', now))
            self.hears(h, 'a-session', now, five_hour=(4, five))
            self.assertEqual(self.says(h, 'b-session', now), {'five_hour': (4, five)})

    @RUST
    def test_where_nobody_can_say_who_is_signed_in_nothing_is_shared(self):
        h = self.home(who=None)
        now = int(time.time())
        week = now + 200000
        with open(os.path.join(h.env['HOME'], '.claude.json'), 'w') as f:
            f.write('{"oauthAcc')
        os.makedirs(self.noted(h, 'said'))
        with open(self.noted(h, 'claude-default.json'), 'w') as f:
            json.dump({'at': now - 20, 'windows': {'seven_day': {'used_percentage': 80, 'resets_at': week}}}, f)
        self.assertIsNone(self.says(h, 'new-session', now))
        self.assertEqual(self.hears(h, 'a-session', now, five_hour=(3, now + 9000)), {'five_hour': (3, now + 9000)})
        self.assertIsNone(self.says(h, 'new-session', now))

    @RUST
    def test_who_signs_in_while_a_line_waits_keeps_what_was_heard(self):
        import fcntl
        h = self.home()
        now = int(time.time())
        week = now + 200000
        self.hears(h, 'a-session', now - 60, seven_day=(80, week))
        # (as it is once the other account has signed in and heard of its own)
        self.sign_in(h, 'two')
        self.hears(h, 'b-session', now, five_hour=(3, now + 9000))
        with open(self.noted(h, 'claude-default.json')) as f:
            theirs = f.read()
        h = self.home()
        self.hears(h, 'a-session', now - 60, seven_day=(80, week))
        fd = os.open(self.noted(h), os.O_RDONLY)
        self.addCleanup(os.close, fd)
        fcntl.flock(fd, fcntl.LOCK_EX)
        late = threading.Thread(target=self.draw, args=(h, 'a-session', now, 9000, {'seven_day': (81, week)}))
        late.start()
        time.sleep(0.08)
        # (which happens before the first one's line has its turn)
        self.sign_in(h, 'two')
        with open(self.noted(h, 'claude-default.json'), 'w') as f:
            f.write(theirs)
        fcntl.flock(fd, fcntl.LOCK_UN)
        late.join()
        self.assertEqual(self.says(h, 'new-session', now), {'five_hour': (3, now + 9000)})

    @RUST
    def test_what_an_older_version_noted_is_nobody_s_until_it_is_heard_again(self):
        # (it did not note whose account it was: another may have signed in since)
        h = self.home('two')
        now = int(time.time())
        week, five = now + 200000, now + 9000
        noted = {'used_percentage': 80.0, 'resets_at': float(week)}
        os.makedirs(self.noted(h, 'said'))
        with open(self.noted(h, 'claude-default.json'), 'w') as f:
            json.dump({'at': now - 5, 'config': '', 'version': '2.1.330', 'windows': {'seven_day': {**noted, 'heard': now - 50}}}, f)
        with open(self.noted(h, 'said', 'claude-a-session.json'), 'w') as f:
            json.dump({'at': now - 50, 'windows': {'seven_day': {**noted, 'since': now - 50}}}, f)
        self.assertIsNone(self.says(h, 'new-session', now))
        self.assertEqual(self.hears(h, 'b-session', now, five_hour=(3, five)), {'five_hour': (3, five)})
        # (the session that says so still says so, and no other is told)
        for took in (500, 500):
            self.assertEqual(self.draw(h, 'a-session', now, took, {'seven_day': (80, week)}), {'five_hour': (3, five), 'seven_day': (80, week)})
            self.assertEqual(self.says(h, 'new-session', now), {'five_hour': (3, five)})
        # (it is answered, and says the same: the word is the account's that is signed in now)
        self.draw(h, 'a-session', now, 900, {'seven_day': (80, week)})
        self.assertEqual(self.says(h, 'new-session', now), {'five_hour': (3, five), 'seven_day': (80, week)})

    @RUST
    def test_a_window_left_out_once_is_still_whose_it_was(self):
        h = self.home()
        now = int(time.time())
        week, five = now + 200000, now + 9000
        self.hears(h, 'a-session', now - 50, five_hour=(10, five), seven_day=(80, week))
        self.hears(h, 'a-session', now - 40, five_hour=(11, five))
        # (nor is an older word new because its conversation was written to since)
        self.hears(h, 'b-session', now - 30, seven_day=(81, week))
        self.assertEqual(self.says(h, 'a-session', now, five_hour=(11, five), seven_day=(80, week)), {'five_hour': (11, five), 'seven_day': (81, week)})
        self.sign_in(h, 'two')
        self.assertIsNone(self.says(h, 'a-session', now, five_hour=(11, five), seven_day=(80, week)))
        self.assertIsNone(self.says(h, 'new-session', now))

    @RUST
    def test_a_conversation_begun_anew_does_not_bring_the_old_figure_with_it(self):
        # (/clear: another name, no answer yet, and the program still says what it was told days ago)
        h = self.home()
        now = int(time.time())
        week = now + 200000
        self.hears(h, 'busy-session', now - 5, seven_day=(44, week))
        self.assertEqual(self.draw(h, 'cleared-session', now, 0, {'seven_day': (12, week)}), {'seven_day': (44, week)})
        self.assertEqual(self.says(h, 'new-session', now), {'seven_day': (44, week)})

    @RUST
    def test_idle_sessions_do_not_take_turns(self):
        # (two whose conversations are gone from the disk: when each was answered cannot be asked of them)
        h = self.home()
        now = int(time.time())
        week = now + 200000
        self.hears(h, 'a-session', None, seven_day=(8, week))
        self.hears(h, 'b-session', None, seven_day=(42, week))
        for sid, used in (('a-session', 8), ('b-session', 42), ('a-session', 8)):
            self.assertEqual(self.says(h, sid, None, seven_day=(used, week)), {'seven_day': (42, week)})
        # (nor do two that are met for the first time: neither's word goes further)
        h = self.home()
        for sid, used in (('c-session', 8), ('d-session', 42), ('c-session', 8)):
            self.assertEqual(self.draw(h, sid, None, 700, {'seven_day': (used, week)}), {'seven_day': (used, week)})
            self.assertIsNone(self.says(h, 'new-session', now))

    @RUST
    def test_a_window_is_told_with_its_own_end(self):
        h = self.home()
        now = int(time.time())
        soon = now + 3
        # (two sessions say the same figure of a window that is over in three seconds)
        self.hears(h, 'a-session', now - 60, five_hour=(12, soon))
        self.hears(h, 'b-session', now - 30, five_hour=(12, soon))
        time.sleep(max(0, soon + 0.2 - time.time()))
        # (the first is told the same figure of the next one, that ends a minute later: not the window that is over)
        self.assertEqual(self.hears(h, 'a-session', now + 2, five_hour=(12, soon + 60)), {'five_hour': (12, soon + 60)})
        # (a figure that came with no end is not given another's)
        self.hears(h, 'busy-session', now, seven_day=(35, None))
        self.assertEqual(self.says(h, 'idle-session', now - 9000, seven_day=(12, now - 5)), {'five_hour': (12, soon + 60), 'seven_day': (35, None)})

    @RUST
    def test_a_window_that_is_over_does_not_bring_an_older_word_back(self):
        h = self.home()
        now = int(time.time())
        tomorrow, soon = now + 80000, now + 3
        self.hears(h, 'idle-session', now - 5000, five_hour=(90, tomorrow))
        # (started anew ahead of its time, and that one is over in three seconds)
        self.assertEqual(self.hears(h, 'busy-session', now, five_hour=(4, soon)), {'five_hour': (4, soon)})
        self.assertEqual(self.says(h, 'idle-session', now - 5000, five_hour=(90, tomorrow)), {'five_hour': (4, soon)})
        time.sleep(max(0, soon + 0.2 - time.time()))
        self.assertIsNone(self.says(h, 'idle-session', now - 5000, five_hour=(90, tomorrow)))
        self.assertIsNone(self.says(h, 'idle-session', now - 5000, five_hour=(90, tomorrow)))
        self.assertEqual(self.hears(h, 'busy-session', now + 2, five_hour=(1, now + 18000)), {'five_hour': (1, now + 18000)})
        self.assertEqual(self.says(h, 'idle-session', now - 5000, five_hour=(90, tomorrow)), {'five_hour': (1, now + 18000)})

    @RUST
    def test_a_note_that_was_damaged_is_made_good_and_what_it_cost_is_noted_all_the_same(self):
        now = int(time.time())
        week, five = now + 200000, now + 9000
        for harm in ({'resets_at': '?'}, {'used_percentage': True}, {'used_percentage': None}, None):
            h = self.home()
            self.hears(h, 'a-session', now - 60, five_hour=(14, five), seven_day=(8, week))
            f = self.noted(h, 'claude-default.json')
            with open(f) as x:
                d = json.load(x)
            if harm:
                d['windows']['seven_day'].update(harm)
            else:
                d['windows'] = [1]
            with open(f, 'w') as x:
                json.dump(d, x)
            self.assertEqual(self.says(h, 'new-session', now), {'five_hour': (14, five)} if harm else None)
            self.hears(h, 'b-session', now, five_hour=(43, five), seven_day=(61, week))
            self.assertEqual(self.says(h, 'new-session', now), {'five_hour': (43, five), 'seven_day': (61, week)})
            self.assertTrue(os.path.isfile(os.path.join(h.env['AMAIL_HOME'], 'costs', 'claude-b-session.json')))
        # (nor is what Claude Code hands over taken for a figure where it is none: the window beside it is)
        h = self.home()
        self.hears(h, 'a-session', now, five_hour=(14, five), seven_day=(True, week))
        self.assertEqual(self.says(h, 'new-session', now), {'five_hour': (14, five)})

    @RUST
    def test_a_word_that_cannot_be_noted_is_told_all_the_same(self):
        h = self.home()
        now = int(time.time())
        week = now + 200000
        self.hears(h, 'old-session', now - 500, seven_day=(20, week))
        shutil.rmtree(self.noted(h, 'said'))
        open(self.noted(h, 'said'), 'w').close()
        self.assertEqual(self.hears(h, 'a-session', now, seven_day=(40, week)), {'seven_day': (40, week)})
        os.chmod(self.noted(h), 0o500)
        try:
            self.assertEqual(self.hears(h, 'a-session', now + 1, seven_day=(41, week)), {'seven_day': (41, week)})
        finally:
            os.chmod(self.noted(h), 0o700)

    @RUST
    def test_sessions_drawn_at_once_lose_nothing_of_one_another(self):
        h = self.home()
        now = int(time.time())
        week, five = now + 200000, now + 9000

        def heard(sid, i, window, resets):
            # (a redraw waits a fifth of a second for its turn. Where the machine is too busy for that, it goes on
            # without noting its word, and the next one brings it: noted, it must be there whole)
            for _ in range(50):
                self.hears(h, sid, now + i, **{window: (i, resets)})
                try:
                    with open(self.noted(h, 'said', 'claude-%s.json' % sid)) as f:
                        if json.load(f)['windows'][window]['used_percentage'] == i:
                            return
                except (OSError, KeyError):
                    pass

        for i in range(1, 13):
            both = [threading.Thread(target=heard, args=('one-session', i, 'seven_day', week)),
                    threading.Thread(target=heard, args=('two-session', i, 'five_hour', five))]
            for t in both:
                t.start()
            for t in both:
                t.join()
            self.assertEqual(self.says(h, 'new-session', now), {'seven_day': (i, week), 'five_hour': (i, five)})


if __name__ == '__main__':
    unittest.main()
