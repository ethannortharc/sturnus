//! The record of sessions: the `Book` (one SQLite file, `STURNUS_SESSIONS`), its tables, and everything the deck asks
//! of it. A port of `kept.py` (in `kept`), with the Python's own ways of reading and writing values that the port
//! keeps (in `py`).
//!
//! Rows come back as the Python returns them: a dict is a `Row` (`serde_json::Map`, the columns by name in the query's
//! order) and a list of dicts a `Vec<Row>`, so what the deck adds to them and sends to the page stays as it was; a
//! number, a tuple or a set is a Rust one.
//!
//! The file is the Python's: the same tables, columns, indexes and pragmas, so either program opens what the other
//! left. Other modules keep their own tables in it, through `Book::tx` and `Book::read`.

pub mod kept;
pub mod py;

pub use kept::{
    AGENTS, Book, No, PATH, QUIET, SAID_V, SCHEMA, There, WORDS, bindable, line, nearest, next_at,
    norm, pics_in, worth,
};
pub use py::{Arg, Row, dict, dicts, one};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_book_is_shared_among_threads() {
        fn shared<T: Send + Sync>() {}
        shared::<Book>();
    }

    #[test]
    fn changes_from_many_threads_and_from_another_book_on_the_file_all_land() {
        // (the deck's threads share one Book; the command line has a Book of its own on the same file)
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("s.db");
        let deck = std::sync::Arc::new(Book::new(Some(&path)).unwrap());
        let line = std::sync::Arc::new(Book::new(Some(&path)).unwrap());
        let kid = deck.add("t", "", "claude", None, "", Some(1.0)).unwrap();
        let workers: Vec<_> = (0..8i64)
            .map(|i| {
                let b = if i % 2 == 0 { deck.clone() } else { line.clone() };
                let kid = kid.clone();
                std::thread::spawn(move || {
                    for j in 0..25i64 {
                        let item = serde_json::json!({"who": "user", "text": format!("word {i}-{j}"), "at": j});
                        b.say(&kid, i, &format!("/t/{i}.jsonl"), j, &[item], 0, false).unwrap();
                    }
                })
            })
            .collect();
        for w in workers {
            w.join().unwrap();
        }
        assert_eq!(deck.said_n(&kid).unwrap().0, 200);
        assert_eq!(line.readings().unwrap().len(), 8);
        assert_eq!(deck.find("word 3-24", 40).unwrap().len(), 1);
    }

    #[test]
    fn a_look_inside_a_change_does_not_wait_for_it() {
        let dir = tempfile::tempdir().unwrap();
        let b = Book::new(Some(&dir.path().join("s.db"))).unwrap();
        let got = b
            .tx(|c| {
                c.execute("INSERT INTO meta (key, value) VALUES ('k', 'v')", [])?;
                b.read(|r| Ok(one(r, "SELECT value FROM meta WHERE key = 'k'", [])?.is_none()))
            })
            .unwrap();
        assert!(
            got,
            "what a change has not committed is not seen from outside it"
        );
        assert_eq!(b.meta("k", None).unwrap().as_deref(), Some("v"));
    }

    #[test]
    fn this_sqlite_searches_by_three_characters() {
        let dir = tempfile::tempdir().unwrap();
        assert!(Book::new(Some(&dir.path().join("s.db"))).unwrap().fts);
    }
}
