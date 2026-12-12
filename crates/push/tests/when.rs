//! When a push is sent: a session that waits on the person and still does twenty seconds later (and nothing wider: not
//! a turn that ended, not mail, not an error, not one answered in time); once for a prompt, also once the deck has
//! started anew, a later prompt being another; at most one push a minute, what comes due within it going together;
//! never in the quiet hours, nor later for what came due in them; not for a question of an earlier turn that the
//! person turned down, and never counted from before the turn under way began. Every push goes to a stand-in on
//! 127.0.0.1.

mod w;

use serde_json::{Value, json};
use sturnus_push::{EVERY, LATE, WAIT};
use w::{Mode, Stand, W, pass, waiting};

fn bodies(s: &Stand) -> Vec<String> {
    s.got()
        .iter()
        .map(|g| String::from_utf8_lossy(&g.body).into_owned())
        .collect()
}

fn set_up(w: &W, s: &Stand, more: Value) -> Value {
    let mut body = json!({"url": s.url("/deck"), "form": "ntfy"});
    for (k, v) in more.as_object().unwrap() {
        body[k] = v.clone();
    }
    let j = w.settle(body, "en");
    assert_eq!(j["ok"], json!(true), "{j}");
    j
}

#[test]
fn a_prompt_still_waiting_twenty_seconds_on_is_pushed_once() {
    let w = W::new();
    let s = Stand::new(Mode::Status(200));
    set_up(&w, &s, json!({}));
    let p = w.push();
    let t0 = w.now();
    w.rows
        .set(vec![waiting("claude:a1", "fix-login", t0)], vec![]);
    pass(&p);
    w.later(WAIT - 1.0);
    pass(&p);
    assert!(s.got().is_empty(), "sent before twenty seconds");
    w.later(1.0);
    pass(&p);
    assert_eq!(bodies(&s), ["“fix-login” is waiting for your answer"]);
    // (still the same prompt, minutes later: nothing more)
    for _ in 0..5 {
        w.later(EVERY);
        pass(&p);
    }
    assert_eq!(s.got().len(), 1);
}

#[test]
fn a_prompt_answered_within_twenty_seconds_sends_nothing() {
    let w = W::new();
    let s = Stand::new(Mode::Status(200));
    set_up(&w, &s, json!({}));
    let p = w.push();
    let t0 = w.now();
    w.rows
        .set(vec![waiting("claude:a1", "fix-login", t0)], vec![]);
    pass(&p);
    w.later(15.0);
    // (answered at the terminal: it works on)
    let mut answered = waiting("claude:a1", "fix-login", t0);
    answered["state"] = json!("working");
    answered["prompting"] = json!(false);
    answered["since"] = json!(t0 + 15.0);
    w.rows.set(vec![answered], vec![]);
    for _ in 0..5 {
        w.later(10.0);
        pass(&p);
    }
    assert!(s.got().is_empty(), "{:?}", bodies(&s));
}

#[test]
fn a_turn_that_ended_mail_an_error_an_exit_send_nothing() {
    let w = W::new();
    let s = Stand::new(Mode::Status(200));
    set_up(&w, &s, json!({}));
    let p = w.push();
    let t0 = w.now();
    w.rows.set(
        vec![
            // (a turn that ended, its last words reading like a request)
            json!({"id": "claude:t1", "name": "turn", "state": "idle", "since": t0, "at": t0, "replied": t0,
                   "status": "waiting_user", "needs_you": "Shall I go on?"}),
            // (mail it has not read)
            json!({"id": "claude:m1", "name": "mail", "state": "idle", "since": t0, "at": t0, "unread": 3}),
            json!({"id": "claude:m2", "name": "mail2", "state": "working", "since": t0, "at": t0, "unread": 1}),
            // (an error, however a session's state says it)
            json!({"id": "claude:e1", "name": "error", "state": "error", "since": t0, "at": t0, "error": "API Error 529"}),
            json!({"id": "claude:e2", "name": "failed", "state": "failed", "since": t0, "at": t0}),
            json!({"id": "codex:e3", "name": "stopped", "state": "idle", "since": t0, "at": t0, "status": "error"}),
            // (exited, and gone)
            json!({"id": "claude:x1", "name": "ended", "state": "ended", "since": t0, "at": t0, "prompting": true}),
            json!({"id": "claude:x2", "name": "gone", "state": "gone", "since": t0, "at": t0}),
            // (a question tool that was answered)
            json!({"id": "claude:q1", "name": "asked", "state": "working", "since": t0, "at": t0,
                   "tool": "AskUserQuestion", "tool_at": t0, "tool_end": t0 + 1.0}),
        ],
        vec![],
    );
    for _ in 0..4 {
        w.later(EVERY);
        pass(&p);
    }
    assert!(s.got().is_empty(), "{:?}", bodies(&s));
}

#[test]
fn a_question_s_tool_and_the_wait_that_follows_are_one_prompt() {
    let w = W::new();
    let s = Stand::new(Mode::Status(200));
    set_up(&w, &s, json!({}));
    let p = w.push();
    let t0 = w.now();
    // (at a choice its own tool put: waiting on the person, as the page says)
    let asking = json!({"id": "claude:q1", "name": "plan", "kind": "claude", "state": "working", "since": t0 - 30.0,
                        "at": t0, "tool": "AskUserQuestion", "tool_at": t0, "tool_end": t0 - 5.0});
    w.rows.set(vec![asking.clone()], vec![]);
    w.later(WAIT);
    pass(&p);
    assert_eq!(s.got().len(), 1);
    // (a moment later its program says it waits: the same prompt)
    let mut waits = asking;
    waits["state"] = json!("waiting");
    waits["since"] = json!(t0 + 25.0);
    waits["prompting"] = json!(true);
    w.rows.set(vec![waits], vec![]);
    w.later(EVERY * 2.0);
    pass(&p);
    assert_eq!(s.got().len(), 1, "{:?}", bodies(&s));
}

#[test]
fn the_same_prompt_is_not_pushed_again_after_a_restart_and_a_later_one_is() {
    let w = W::new();
    let s = Stand::new(Mode::Status(200));
    set_up(&w, &s, json!({}));
    let t0 = w.now();
    w.rows
        .set(vec![waiting("claude:a1", "fix-login", t0)], vec![]);
    let p = w.push();
    w.later(WAIT);
    pass(&p);
    assert_eq!(s.got().len(), 1);
    drop(p);
    // (the deck started anew, the prompt still there)
    let p = w.push();
    for _ in 0..3 {
        w.later(EVERY);
        pass(&p);
    }
    assert_eq!(s.got().len(), 1, "pushed again after a restart");
    // (answered; the same session stops at another prompt)
    let t1 = w.now();
    w.rows
        .set(vec![waiting("claude:a1", "fix-login", t1)], vec![]);
    w.later(WAIT);
    pass(&p);
    assert_eq!(s.got().len(), 2);
}

#[test]
fn a_restart_does_not_shorten_the_minute_between_two() {
    let w = W::new();
    let s = Stand::new(Mode::Status(200));
    set_up(&w, &s, json!({}));
    let t0 = w.now();
    w.rows.set(vec![waiting("claude:a1", "one", t0)], vec![]);
    let p = w.push();
    w.later(WAIT);
    pass(&p);
    drop(p);
    let p = w.push();
    w.rows.set(
        vec![
            waiting("claude:a1", "one", t0),
            waiting("claude:b2", "two", w.now()),
        ],
        vec![],
    );
    w.later(WAIT + 1.0);
    pass(&p);
    assert_eq!(s.got().len(), 1, "a second push within the minute");
    w.later(EVERY);
    pass(&p);
    assert_eq!(bodies(&s)[1], "“two” is waiting for your answer");
}

#[test]
fn prompts_that_come_due_within_the_minute_go_together_in_the_next_push() {
    let w = W::new();
    let s = Stand::new(Mode::Status(200));
    set_up(&w, &s, json!({}));
    let p = w.push();
    let t0 = w.now();
    w.rows.set(vec![waiting("claude:a1", "one", t0)], vec![]);
    w.later(WAIT);
    pass(&p);
    // (three more come due within the minute; one of them is answered before it is over)
    let t1 = w.now();
    let more = |answered: bool| {
        let mut v = vec![
            waiting("claude:a1", "one", t0),
            waiting("claude:b2", "two", t1 + 1.0),
            waiting("codex:c3", "three", t1 + 5.0),
        ];
        if !answered {
            v.push(waiting("claude:d4", "four", t1 + 2.0));
        }
        v
    };
    w.rows.set(more(false), vec![]);
    w.later(30.0);
    pass(&p);
    assert_eq!(s.got().len(), 1);
    w.rows.set(more(true), vec![]);
    w.later(EVERY - 30.0);
    pass(&p);
    assert_eq!(
        bodies(&s),
        [
            "“one” is waiting for your answer",
            "2 sessions are waiting for your answer"
        ]
    );
}

#[test]
fn prompts_that_come_due_at_once_go_in_one_push() {
    let w = W::new();
    let s = Stand::new(Mode::Status(200));
    set_up(&w, &s, json!({}));
    let p = w.push();
    let t = w.now();
    w.rows.set(
        vec![
            waiting("claude:x1", "x", t),
            waiting("claude:y2", "y", t + 1.0),
        ],
        vec![],
    );
    w.later(WAIT + 1.0);
    pass(&p);
    assert_eq!(bodies(&s), ["2 sessions are waiting for your answer"]);
}

#[test]
fn quiet_hours_send_nothing_then_or_later() {
    let w = W::new();
    let s = Stand::new(Mode::Status(200));
    // (noon on the machine's clock: quiet from 11:30 to 12:30)
    set_up(&w, &s, json!({"quiet_from": "11:30", "quiet_to": "12:30"}));
    let p = w.push();
    let t0 = w.now();
    w.rows.set(vec![waiting("claude:a1", "one", t0)], vec![]);
    w.later(WAIT);
    pass(&p);
    // (the quiet hours over, still waiting: not sent later either)
    w.later(3600.0);
    pass(&p);
    assert!(s.got().is_empty(), "{:?}", bodies(&s));
    assert_eq!(
        sturnus_push::store::how(&w.book, &format!("claude:a1@{t0:.3}"))
            .unwrap()
            .as_deref(),
        Some("quiet")
    );
    // (a new prompt after them is)
    w.rows.set(
        vec![
            waiting("claude:a1", "one", t0),
            waiting("claude:b2", "two", w.now()),
        ],
        vec![],
    );
    w.later(WAIT);
    pass(&p);
    assert_eq!(bodies(&s), ["“two” is waiting for your answer"]);
    // (hours across midnight: 23:00 to 07:00 holds at three in the morning)
    set_up(&w, &s, json!({"quiet_from": "23:00", "quiet_to": "07:00"}));
    let night = sturnus_base::py::mktime(2026, 3, 11, 3, 0, 0).unwrap();
    w.set_now(night);
    w.rows
        .set(vec![waiting("claude:c3", "three", night)], vec![]);
    w.later(WAIT);
    pass(&p);
    w.set_now(sturnus_base::py::mktime(2026, 3, 11, 8, 0, 0).unwrap());
    pass(&p);
    assert_eq!(s.got().len(), 1, "{:?}", bodies(&s));
}

#[test]
fn what_came_due_long_before_the_plugin_watched_is_no_news() {
    let w = W::new();
    let s = Stand::new(Mode::Status(200));
    let t0 = w.now();
    // (waiting long before a destination was set; one that came due a moment ago)
    w.rows.set(
        vec![
            waiting("claude:old", "old", t0 - LATE - 3600.0),
            waiting("claude:new", "new", t0 - WAIT - 30.0),
        ],
        vec![],
    );
    let p = w.push();
    pass(&p);
    set_up(&w, &s, json!({}));
    pass(&p);
    assert_eq!(bodies(&s), ["“new” is waiting for your answer"]);
    w.later(EVERY * 3.0);
    pass(&p);
    assert_eq!(s.got().len(), 1);
}

#[test]
fn a_session_a_team_or_another_session_started_counts_as_any_other() {
    let w = W::new();
    let s = Stand::new(Mode::Status(200));
    set_up(&w, &s, json!({}));
    let p = w.push();
    let t0 = w.now();
    let mut sub = waiting("claude:sub1", "reviewer", t0);
    sub["parent"] = json!("lead");
    sub["parent_id"] = json!("claude:lead");
    sub["team"] = json!("t-0123abcd");
    w.rows.set(vec![sub], vec![]);
    w.later(WAIT);
    pass(&p);
    assert_eq!(bodies(&s), ["“reviewer” is waiting for your answer"]);
}

#[test]
fn with_no_destination_nothing_is_watched_or_sent() {
    let w = W::new();
    let s = Stand::new(Mode::Status(200));
    let p = w.push();
    let t0 = w.now();
    w.rows.set(vec![waiting("claude:a1", "one", t0)], vec![]);
    w.later(WAIT);
    p.pass_once().unwrap();
    assert!(p.watching.lock().unwrap().is_none());
    // (the address taken away again after it was set: nothing more)
    set_up(&w, &s, json!({}));
    w.settle(json!({"url": ""}), "en");
    w.rows
        .set(vec![waiting("claude:b2", "two", w.now())], vec![]);
    w.later(WAIT);
    pass(&p);
    assert!(s.got().is_empty(), "{:?}", bodies(&s));
}

/// A question turned down, and minutes later Claude Code begins a turn by itself (a command it left running ended, a
/// wake-up it set): no hook says so, and the board stands at work since the first turn with the question still open
/// (`crates/deck/tests/turned_down.rs` holds the row the real hooks and the registry leave). Claude Code's own word
/// says since when it is at work now, later than the question: no prompt, nothing pushed. A question of that turn is
/// one, pushed after its own twenty seconds.
#[test]
fn a_question_turned_down_then_a_turn_claude_code_begins_itself_is_no_prompt() {
    let w = W::new();
    let s = Stand::new(Mode::Status(200));
    set_up(&w, &s, json!({}));
    let p = w.push();
    let t0 = w.now();
    let turn1 = t0 - 30.0;
    let row = |state: &str, since: f64, asked: f64, cc: (&str, f64)| {
        let mut r = asked_row(state, since, asked);
        r["tool_end"] = Value::Null;
        r["cc_status"] = json!(cc.0);
        r["cc_since"] = json!(cc.1);
        r
    };
    // (the question: Claude Code says it waits)
    w.rows
        .set(vec![row("waiting", t0, t0, ("waiting", t0))], vec![]);
    pass(&p);
    w.later(5.0);
    // (turned down at the terminal: idle)
    w.rows
        .set(vec![row("idle", t0 + 5.0, t0, ("idle", t0 + 5.0))], vec![]);
    for _ in 0..18 {
        w.later(10.0);
        pass(&p);
    }
    assert!(s.got().is_empty(), "{:?}", bodies(&s));
    // (three minutes on it begins a turn by itself: busy since now, the board at work since the first turn)
    let woke = w.now();
    w.rows
        .set(vec![row("working", turn1, t0, ("busy", woke))], vec![]);
    for _ in 0..6 {
        w.later(5.0);
        pass(&p);
    }
    assert!(
        s.got().is_empty(),
        "pushed for a question turned down minutes ago: {:?}",
        bodies(&s)
    );
    // (a question of that turn)
    let tq = w.now();
    w.rows
        .set(vec![row("working", turn1, tq, ("busy", woke))], vec![]);
    pass(&p);
    w.later(WAIT - 1.0);
    pass(&p);
    assert!(s.got().is_empty(), "sent before twenty seconds");
    w.later(1.0);
    pass(&p);
    assert_eq!(bodies(&s), ["“fix-login” is waiting for your answer"]);
}

/// A row of the session `claude:a1b2` as the hooks and Claude Code's own word leave it: STATE since SINCE, its last
/// tool a question (`AskUserQuestion`) begun at ASKED and never ended (a question turned down gets no end of its own).
fn asked_row(state: &str, since: f64, asked: f64) -> Value {
    json!({"id": "claude:a1b2", "name": "fix-login", "kind": "claude", "state": state, "since": since, "at": since,
           "tool": "AskUserQuestion", "tool_at": asked, "tool_end": asked - 40.0, "prompting": state == "waiting"})
}

/// The person turns a question down at the terminal and, minutes later, begins a new turn: the page reads the session
/// as waiting until that turn's first tool call, but the person is at the terminal and waits on nothing: no push, at
/// once or after twenty seconds of thinking with no tool call. A question asked in the new turn is a prompt, pushed
/// once after its own twenty seconds, the wait its program then reports being the same prompt.
#[test]
fn a_question_turned_down_then_a_new_turn_is_no_prompt_and_a_new_question_is() {
    let w = W::new();
    let s = Stand::new(Mode::Status(200));
    set_up(&w, &s, json!({}));
    let p = w.push();
    let t0 = w.now();
    // (asked at t0, turned down five seconds on: Claude Code says idle)
    w.rows
        .set(vec![asked_row("working", t0 - 30.0, t0)], vec![]);
    pass(&p);
    w.later(5.0);
    w.rows.set(vec![asked_row("idle", t0 + 5.0, t0)], vec![]);
    pass(&p);
    // (three minutes later the person types a new prompt: at work since then, the old question's tool as it was)
    w.later(180.0);
    let tp = w.now();
    let turn = asked_row("working", tp, t0);
    w.rows.set(vec![turn.clone()], vec![]);
    assert_eq!(
        sturnus_deck::util::standing(turn.as_object().unwrap()).0,
        "waiting",
        "the page's reading, which the plugin does not follow here"
    );
    w.later(1.0);
    pass(&p);
    for _ in 0..4 {
        w.later(10.0);
        pass(&p);
    }
    assert!(
        s.got().is_empty(),
        "pushed while the person was at the terminal: {:?}",
        bodies(&s)
    );
    // (the turn asks a question of its own: pushed once, twenty seconds after it began)
    w.later(3.0);
    let tq = w.now();
    w.rows.set(vec![asked_row("working", tp, tq)], vec![]);
    pass(&p);
    w.later(1.0);
    w.rows.set(vec![asked_row("waiting", tq + 1.0, tq)], vec![]);
    w.later(WAIT - 2.0);
    pass(&p);
    assert!(s.got().is_empty(), "sent before twenty seconds");
    w.later(1.0);
    pass(&p);
    assert_eq!(bodies(&s), ["“fix-login” is waiting for your answer"]);
    for _ in 0..3 {
        w.later(EVERY);
        pass(&p);
    }
    assert_eq!(s.got().len(), 1);
}

/// A wait counts from when it began, never from before the turn under way: a session whose program says it waits,
/// the tool of a question of an earlier turn still open in its row, is pushed twenty seconds after it came to wait,
/// not at once.
#[test]
fn a_wait_counts_from_when_it_began_never_from_an_earlier_turn() {
    let w = W::new();
    let s = Stand::new(Mode::Status(200));
    set_up(&w, &s, json!({}));
    let p = w.push();
    let t0 = w.now();
    w.later(300.0);
    let tp = w.now();
    w.rows.set(vec![asked_row("working", tp, t0)], vec![]);
    pass(&p);
    w.later(30.0);
    let tw = w.now();
    w.rows.set(vec![asked_row("waiting", tw, t0)], vec![]);
    pass(&p);
    w.later(WAIT - 1.0);
    pass(&p);
    assert!(
        s.got().is_empty(),
        "counted from an earlier turn: {:?}",
        bodies(&s)
    );
    w.later(1.0);
    pass(&p);
    assert_eq!(bodies(&s), ["“fix-login” is waiting for your answer"]);
}

/// Once for a prompt also when the deck starts anew while a session waits at the question it was pushed for: the wait
/// that followed the question is that question's prompt, though the plugin, beginning, did not see it follow.
#[test]
fn a_question_and_the_wait_after_it_are_one_prompt_across_a_restart() {
    let w = W::new();
    let s = Stand::new(Mode::Status(200));
    set_up(&w, &s, json!({}));
    let p = w.push();
    let t0 = w.now();
    w.rows
        .set(vec![asked_row("working", t0 - 30.0, t0)], vec![]);
    w.later(WAIT);
    pass(&p);
    w.later(5.0);
    w.rows
        .set(vec![asked_row("waiting", t0 + 25.0, t0)], vec![]);
    pass(&p);
    assert_eq!(s.got().len(), 1);
    drop(p);
    let p = w.push();
    for _ in 0..3 {
        w.later(EVERY);
        pass(&p);
    }
    assert_eq!(
        s.got().len(),
        1,
        "pushed again after a restart: {:?}",
        bodies(&s)
    );
}

/// The same, where the session stood at work all through the question and its turning down (no PermissionRequest
/// came with the question, so its program never said it waits): the person's new prompt changes no state, and `since`
/// stays the first turn's. The hook ends the open question at that prompt (`crates/deck/tests/turned_down.rs` holds
/// the rows the real hooks leave): no push in the new turn, and a question of the new turn is pushed once, twenty
/// seconds after it began.
#[test]
fn a_question_turned_down_at_work_all_the_while_then_a_new_turn_is_no_prompt() {
    let w = W::new();
    let s = Stand::new(Mode::Status(200));
    set_up(&w, &s, json!({}));
    let p = w.push();
    let t0 = w.now();
    let turn1 = t0 - 30.0;
    let row = |state: &str, since: f64, asked: f64, ended: Option<f64>| {
        let mut r = asked_row(state, since, asked);
        r["tool_end"] = json!(ended);
        r
    };
    w.rows.set(vec![row("working", turn1, t0, None)], vec![]);
    pass(&p);
    w.later(5.0);
    // (turned down: Claude Code says idle; the board, untouched, says at work since the first turn)
    w.rows.set(vec![row("idle", t0 + 5.0, t0, None)], vec![]);
    for _ in 0..4 {
        w.later(10.0);
        pass(&p);
    }
    // (three minutes on, the person's new prompt: at work, since unchanged, the old question ended by the hook)
    w.later(180.0);
    let tp = w.now();
    let turn = row("working", turn1, t0, Some(tp));
    assert_ne!(
        sturnus_deck::util::standing(turn.as_object().unwrap()).0,
        "waiting"
    );
    w.rows.set(vec![turn], vec![]);
    for _ in 0..4 {
        w.later(10.0);
        pass(&p);
    }
    assert!(
        s.got().is_empty(),
        "pushed while the person was at the terminal: {:?}",
        bodies(&s)
    );
    // (a question of the new turn)
    let tq = w.now();
    w.rows
        .set(vec![row("working", turn1, tq, Some(tp))], vec![]);
    pass(&p);
    w.later(WAIT - 1.0);
    pass(&p);
    assert!(s.got().is_empty(), "sent before twenty seconds");
    w.later(1.0);
    pass(&p);
    assert_eq!(bodies(&s), ["“fix-login” is waiting for your answer"]);
}
