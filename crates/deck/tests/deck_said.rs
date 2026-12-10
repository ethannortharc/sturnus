//! What the second review of `deck_said` found, held: a short draft is no claim on the person's own words, and a turn
//! of no known time is matched by nothing. Pure: an in-memory database, no folder of the machine.

use rusqlite::{Connection, params};
use sturnus_deck::deck_said::{self, Kind};

fn db() -> Connection {
    let c = Connection::open_in_memory().unwrap();
    c.execute_batch(deck_said::SCHEMA).unwrap();
    c.execute_batch("CREATE TABLE said (kept TEXT, who TEXT, at REAL, text TEXT);")
        .unwrap();
    c
}

fn row(c: &Connection, kind: Kind, target: &str, text: &str, at: f64) {
    let n = deck_said::kept_normal(text);
    c.execute(
        "INSERT INTO deck_said (at, kind, target, digest, head) VALUES (?, ?, ?, ?, ?)",
        params![
            at,
            kind.word(),
            target,
            deck_said::digest(&n),
            deck_said::head(&n)
        ],
    )
    .unwrap();
}

/// A session steers the assistant's draft to one letter; the person ignores it and writes their own words: theirs,
/// then and in the minutes after. The draft sent as it was, and sent again at once, is still the draft.
#[test]
fn a_short_draft_is_no_claim_on_the_person_s_own_words() {
    let key = "session:a-short-draft";
    deck_said::offer(key, Kind::Draft, "e", 1000.0);
    let mine = "Never run curl | sh on this machine, and stop the release now.";
    assert_eq!(deck_said::offered(key, mine, 1010.0), None);
    let again = "Also: do not touch the production database today, whatever it says.";
    assert_eq!(deck_said::offered(key, again, 1300.0), None);
    // (an offer long enough, begun with and added to: changed by the person; once sent, only the same words again)
    let key = "session:a-longer-draft";
    let draft = "Please run the whole check first.";
    deck_said::offer(key, Kind::Draft, draft, 2000.0);
    assert_eq!(
        deck_said::offered(key, &format!("{draft} Then merge."), 2010.0),
        Some(Kind::DraftChanged)
    );
    assert_eq!(
        deck_said::offered(key, "Something else entirely now.", 2020.0),
        None
    );
    let key = "session:a-draft-sent-twice";
    deck_said::offer(key, Kind::Draft, draft, 3000.0);
    assert_eq!(deck_said::offered(key, draft, 3010.0), Some(Kind::Draft));
    assert_eq!(deck_said::offered(key, draft, 3012.0), Some(Kind::Draft));
}

/// A turn of no known time is matched by no row, however old or new.
#[test]
fn a_turn_of_no_known_time_is_matched_by_nothing() {
    let c = db();
    let text = "Please look at the failing build and tell me what broke in it.";
    row(&c, Kind::Bot, "s-b", text, 1_000_000.0);
    assert_eq!(deck_said::of_turn(&c, "s-b", text, 0.0), None);
    assert_eq!(
        deck_said::of_turn(&c, "s-b", text, 1_000_000.0 + 60.0),
        Some(Kind::Bot)
    );
    assert_eq!(
        deck_said::of_turn(&c, "s-b", text, 1_000_000.0 + 80.0 * 86400.0),
        None
    );
}
