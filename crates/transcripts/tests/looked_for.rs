//! A conversation that is looked for and is not there (`transcript_of`): how soon it is looked for again. To look for
//! one goes through a folder for each day, and the rows that have none are asked about at every pass of the deck.

use std::fs;
use std::path::Path;
use std::time::Duration;

use serde_json::json;
use sturnus_transcripts::{Obj, forget, transcript_of, with_home};

/// A row of the board whose hooks named no file; AT: when it stirred last (none: not known).
fn row(kind: &str, id: &str, at: Option<f64>) -> Obj {
    let row = json!({"kind": kind, "session": id, "transcript": null, "at": at});
    row.as_object().unwrap().clone()
}

fn find(home: &Path, row: &Obj) -> Option<String> {
    with_home(home, || transcript_of(row, &|_, _| false))
}

#[test]
fn what_is_not_there_is_looked_for_again_the_sooner_the_later_it_stirred() {
    let (one, other) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    for (kind, id, place) in [
        (
            "codex",
            "11111111-2222-7333-8444-000000000001",
            ".codex/sessions/2026/07/04/rollout-2026-07-04T10-00-00-11111111-2222-7333-8444-000000000001.jsonl",
        ),
        (
            "claude",
            "11111111-2222-4333-8444-000000000002",
            ".claude/projects/-work/11111111-2222-4333-8444-000000000002.jsonl",
        ),
    ] {
        let file = one.path().join(place);
        let there = Some(file.to_string_lossy().into_owned());
        let lay = || {
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(&file, "{}\n").unwrap();
        };
        let ago = |s: f64| row(kind, id, Some(sturnus_base::now() - s));
        let begin = || {
            forget();
            let _ = fs::remove_file(&file);
        };
        // (nothing heard of it for an hour: taken for not there for a while, until it stirs. Then it is known)
        begin();
        assert_eq!(find(one.path(), &ago(3600.0)), None);
        lay();
        assert_eq!(find(one.path(), &ago(3600.0)), None);
        assert_eq!(find(one.path(), &ago(0.0)), there);
        assert_eq!(find(one.path(), &ago(3600.0)), there);
        // (heard of four seconds ago: looked for again after four tenths of one)
        begin();
        assert_eq!(find(one.path(), &ago(4.0)), None);
        lay();
        std::thread::sleep(Duration::from_millis(600));
        assert_eq!(find(one.path(), &ago(4.0)), there);
        // (when it stirred is not known: looked for each time)
        begin();
        assert_eq!(find(one.path(), &row(kind, id, None)), None);
        lay();
        assert_eq!(find(one.path(), &row(kind, id, None)), there);
        // (not there in one home says nothing of another)
        forget();
        assert_eq!(find(other.path(), &ago(3600.0)), None);
        assert_eq!(find(one.path(), &ago(3600.0)), there);
        // (its hooks name a file that is there: the record, which knows the id alone, finds it at its next ask)
        begin();
        assert_eq!(find(one.path(), &ago(3600.0)), None);
        lay();
        let mut heard = ago(3600.0);
        heard.insert("transcript".into(), json!(there));
        assert_eq!(find(one.path(), &heard), there);
        assert_eq!(find(one.path(), &ago(3600.0)), there);
    }
}
