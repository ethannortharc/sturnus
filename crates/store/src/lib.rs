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

/// A copy of the SQLite file FROM at TO, whole as of one moment, FROM opened to read and left as it is, with what
/// lies beside it (`VACUUM INTO`: a deck may be writing to it meanwhile). Where that cannot be had, the file is
/// copied as it lies with the journal or the log beside it, and who opens the copy brings it to a whole state as
/// SQLite does: so for a file whose writer was ended in the middle (a connection that only reads may not roll its
/// journal back), and for a file kept with a write-ahead log, which is not opened at all: a connection that only
/// reads still makes and writes the log's index beside the file (`-shm`). Neither program keeps the record or the
/// tasks so. What a check works on in place of the record (`sturnus_deck::check::aside`).
pub fn snapshot(from: &std::path::Path, to: &std::path::Path) -> anyhow::Result<()> {
    use rusqlite::{Connection, OpenFlags};
    use std::io::Read;
    // (the file's first bytes say how it is kept: 2 at the 18th or the 19th is a write-ahead log)
    let mut head = [0u8; 20];
    let logged = std::fs::File::open(from)
        .and_then(|mut f| f.read_exact(&mut head))
        .is_ok()
        && head.starts_with(b"SQLite format 3\0")
        && (head[18] == 2 || head[19] == 2);
    let whole = !logged
        && (|| -> rusqlite::Result<()> {
            let c = Connection::open_with_flags(
                from,
                OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
            )?;
            c.busy_timeout(std::time::Duration::from_secs(10))?;
            c.execute("VACUUM INTO ?1", [to.to_string_lossy().as_ref()])?;
            Ok(())
        })()
        .is_ok();
    if whole {
        return Ok(());
    }
    let beside =
        |p: &std::path::Path, end: &str| std::path::PathBuf::from(format!("{}{end}", p.display()));
    let _ = std::fs::remove_file(to);
    std::fs::copy(from, to)?;
    for end in ["-wal", "-journal"] {
        if beside(from, end).exists() {
            std::fs::copy(beside(from, end), beside(to, end))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    fn names(dir: &std::path::Path) -> Vec<String> {
        let mut all: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        all.sort();
        all
    }

    /// `snapshot` of a file kept with a write-ahead log: it is not opened (a connection that only reads would make
    /// the log's index beside it), and the copy, with the log, holds what was written. The file here is as one
    /// brought back with its log and without the index.
    #[test]
    fn a_file_kept_with_a_log_is_copied_and_nothing_is_made_beside_it() {
        let dir = tempfile::tempdir().unwrap();
        let live = rusqlite::Connection::open(dir.path().join("live.db")).unwrap();
        live.execute_batch(
            "PRAGMA journal_mode=WAL; PRAGMA wal_autocheckpoint=0; CREATE TABLE t (n INTEGER); INSERT INTO t VALUES (1), (2);",
        )
        .unwrap();
        let kept = dir.path().join("kept");
        std::fs::create_dir(&kept).unwrap();
        for end in ["", "-wal"] {
            std::fs::copy(
                dir.path().join(format!("live.db{end}")),
                kept.join(format!("k.db{end}")),
            )
            .unwrap();
        }
        let before = (
            names(&kept),
            std::fs::read(kept.join("k.db")).unwrap(),
            std::fs::read(kept.join("k.db-wal")).unwrap(),
        );
        assert_eq!(before.0, ["k.db", "k.db-wal"]);
        let to = dir.path().join("copy.db");
        super::snapshot(&kept.join("k.db"), &to).unwrap();
        assert_eq!(
            (
                names(&kept),
                std::fs::read(kept.join("k.db")).unwrap(),
                std::fs::read(kept.join("k.db-wal")).unwrap()
            ),
            before
        );
        let copy = rusqlite::Connection::open(&to).unwrap();
        let n: i64 = copy
            .query_row("SELECT sum(n) FROM t", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 3);
    }

    /// `snapshot` of a file whose writer was ended in the middle: what it had begun lies half in the file, and the
    /// journal beside it says how to take it out again. A connection that only reads may not do that, so the file
    /// is copied with its journal, both left as they lie, and the copy, opened, is the file as it was before that
    /// writer began.
    #[test]
    fn a_file_left_in_the_middle_of_a_change_is_copied_with_its_journal() {
        let dir = tempfile::tempdir().unwrap();
        let live = rusqlite::Connection::open(dir.path().join("live.db")).unwrap();
        live.execute_batch(
            "PRAGMA journal_mode=DELETE; CREATE TABLE t (n INTEGER, x TEXT); CREATE TABLE u (x TEXT);
             INSERT INTO t VALUES (1, ''), (2, ''); PRAGMA cache_size=2; BEGIN;",
        )
        .unwrap();
        // (much written to one table and then to another, with room for two pages in memory: the first table's
        // pages, its topmost too, are in the file before the change is ended)
        for table in ["t VALUES (100, ", "u VALUES ("] {
            for _ in 0..400 {
                live.execute(&format!("INSERT INTO {table}hex(randomblob(2000)))"), [])
                    .unwrap();
            }
        }
        // (the file and its journal as they lie now, the change not ended: what a writer that was ended leaves)
        let kept = dir.path().join("kept");
        std::fs::create_dir(&kept).unwrap();
        for end in ["", "-journal"] {
            std::fs::copy(
                dir.path().join(format!("live.db{end}")),
                kept.join(format!("k.db{end}")),
            )
            .unwrap();
        }
        let before = (
            names(&kept),
            std::fs::read(kept.join("k.db")).unwrap(),
            std::fs::read(kept.join("k.db-journal")).unwrap(),
        );
        assert_eq!(before.0, ["k.db", "k.db-journal"]);
        // (the change had reached the file)
        assert!(before.1.len() > 100_000, "{}", before.1.len());
        let to = dir.path().join("copy.db");
        super::snapshot(&kept.join("k.db"), &to).unwrap();
        assert_eq!(
            (
                names(&kept),
                std::fs::read(kept.join("k.db")).unwrap(),
                std::fs::read(kept.join("k.db-journal")).unwrap()
            ),
            before
        );
        let copy = rusqlite::Connection::open(&to).unwrap();
        let (rows, sum): (i64, i64) = copy
            .query_row("SELECT count(*), sum(n) FROM t", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .unwrap();
        assert_eq!((rows, sum), (2, 3));
        let others: i64 = copy
            .query_row("SELECT count(*) FROM u", [], |r| r.get(0))
            .unwrap();
        assert_eq!(others, 0);
        let sound: String = copy
            .query_row("PRAGMA integrity_check", [], |r| r.get(0))
            .unwrap();
        assert_eq!(sound, "ok");
    }

    /// `snapshot`: the copy holds what the file held at that moment, what was written and not yet folded into the
    /// file too; the file is left byte for byte as it was, with another connection writing to it open beside.
    #[test]
    fn a_snapshot_is_whole_and_leaves_the_file_as_it_was() {
        let dir = tempfile::tempdir().unwrap();
        let (from, to) = (dir.path().join("live.db"), dir.path().join("copy.db"));
        let live = rusqlite::Connection::open(&from).unwrap();
        live.execute_batch(
            "PRAGMA journal_mode=WAL; PRAGMA wal_autocheckpoint=0; CREATE TABLE t (n INTEGER); INSERT INTO t VALUES (1), (2);",
        )
        .unwrap();
        let before = std::fs::read(&from).unwrap();
        super::snapshot(&from, &to).unwrap();
        assert_eq!(std::fs::read(&from).unwrap(), before);
        let copy = rusqlite::Connection::open(&to).unwrap();
        let n: i64 = copy
            .query_row("SELECT sum(n) FROM t", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 3);
        // (what is written to the copy stays in the copy)
        copy.execute_batch("INSERT INTO t VALUES (10)").unwrap();
        let n: i64 = live
            .query_row("SELECT sum(n) FROM t", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 3);
        // (a file that is no database is still copied, as it lies)
        let (odd, odd_to) = (dir.path().join("odd.db"), dir.path().join("odd-copy.db"));
        std::fs::write(&odd, "not a database").unwrap();
        super::snapshot(&odd, &odd_to).unwrap();
        assert_eq!(std::fs::read(&odd_to).unwrap(), b"not a database");
    }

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

    #[test]
    fn fixed_in_0451_only_an_sqlite_that_cannot_have_the_index_goes_without_it() {
        // (what SQLite says where the index cannot be made, made to happen: a module and a tokenizer it has not)
        let c = rusqlite::Connection::open_in_memory().unwrap();
        for sql in [
            "CREATE VIRTUAL TABLE w1 USING fts9(text)",
            "CREATE VIRTUAL TABLE w2 USING fts5(text, tokenize='nonesuch')",
        ] {
            let e = c.execute_batch(sql).unwrap_err();
            assert!(kept::no_index(&e), "{sql}: {e}");
        }
        // (a lock waited for in vain, and the like, are errors of their own, as they are of any other statement)
        use rusqlite::ffi;
        for code in [
            ffi::SQLITE_BUSY,
            ffi::SQLITE_LOCKED,
            ffi::SQLITE_READONLY,
            ffi::SQLITE_IOERR,
            ffi::SQLITE_FULL,
            ffi::SQLITE_CANTOPEN,
            ffi::SQLITE_CORRUPT,
        ] {
            let e = rusqlite::Error::SqliteFailure(ffi::Error::new(code), None);
            assert!(!kept::no_index(&e), "{e}");
        }
    }
}
