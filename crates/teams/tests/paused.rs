//! A team's session whose turn ended on a usage limit, and that goes on once the limit starts anew, is paused
//! (the deck's `team_standing` says so: `sessions::go_on`): its piece waits for it, no try is used up and no `back`
//! words are said; its step's lead waits too. What is found today with it at rest instead: the piece goes back with
//! its reason and a try is used.
//!
//!     cargo test -p sturnus-teams --test paused

mod common;

use common::*;
use serde_json::json;
use sturnus_base::now;
use sturnus_teams::IDLE_SECONDS;

#[test]
fn a_piece_whose_session_waits_for_a_usage_limit_uses_no_try_and_is_told_nothing() {
    let b = Base::setup();
    let jid = b.new(1);
    b.plan(
        &jid,
        json!([{"id": "p1", "title": "the first", "brief": "write one.txt"}]),
    );
    let one = b.s.of("p1");
    let told = b.s.told().len();
    // (its turn ended on a usage limit, nothing committed yet: paused, for as long as it waits)
    let t = now();
    b.s.set(&one.id, "paused", t);
    for later in [0.0, 60.0, IDLE_SECONDS + 60.0] {
        b.tick_at(t + later);
        assert_eq!(b.states(&jid), ("working".into(), m(&[("p1", "doing")])));
        assert_eq!((b.tries(&jid, 0), b.s.told().len()), (0, told), "{later}");
    }
    // (it goes on after the reset, and ends its turn with the work committed: merged as any other)
    b.s.set(&one.id, "working", t);
    b.tick();
    b.work(&one.id, &[("one.txt", "1\n")], true);
    b.tick();
    assert_eq!(b.states(&jid), ("accepting".into(), m(&[("p1", "merged")])));
    assert_eq!(b.tries(&jid, 0), 0);
}

#[test]
fn a_piece_whose_session_s_wait_ended_is_judged_as_any_stopped_one() {
    // (paused while its session waited for a usage limit; once that wait is over — it did not go on by itself, no
    // time came to be known, the time it said could be none — the deck says it is at rest, its turn over: the piece
    // goes back with its reason, and one of its tries is used, as for any turn that ended without the result)
    let b = Base::setup();
    let jid = b.new(1);
    b.plan(
        &jid,
        json!([{"id": "p1", "title": "the first", "brief": "write one.txt"}]),
    );
    let one = b.s.of("p1");
    let told = b.s.told().len();
    let t = now();
    b.s.set(&one.id, "paused", t);
    b.tick_at(t + 60.0);
    assert_eq!((b.tries(&jid, 0), b.s.told().len()), (0, told));
    b.s.set(&one.id, "idle", t);
    b.tick_at(t + 120.0);
    assert_eq!(b.tries(&jid, 0), 1);
    assert_eq!(b.s.told().len(), told + 1);
    assert!(b.s.told_last().1.contains("nothing was committed"));
}

#[test]
fn a_piece_whose_session_is_at_rest_after_its_turn_goes_back_with_a_try_used() {
    // (what the engine does with a turn that ended without the piece's result: as before)
    let b = Base::setup();
    let jid = b.new(1);
    b.plan(
        &jid,
        json!([{"id": "p1", "title": "the first", "brief": "write one.txt"}]),
    );
    let one = b.s.of("p1");
    let told = b.s.told().len();
    b.s.end(&one.id);
    b.tick();
    assert_eq!(b.tries(&jid, 0), 1);
    assert_eq!(b.s.told().len(), told + 1);
    assert!(b.s.told_last().1.contains("nothing was committed"));
}

#[test]
fn a_step_s_lead_that_waits_for_a_usage_limit_is_waited_for() {
    let b = Base::setup();
    let jid = b.new(1);
    let lead = b.s.made()[0].id.clone();
    let t = now();
    b.s.set(&lead, "paused", t);
    b.tick_at(t + IDLE_SECONDS + 60.0);
    assert_eq!(b.states(&jid), ("planning".into(), m(&[])));
    assert!(b.s.told().is_empty());
}
