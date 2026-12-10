//! Questions with answers, between `amail` and the deck, through the mail home.
//!
//! A session's `amail` reaches the deck over no network: the session may sit in a sandbox that has none and cannot
//! open the record. What it asks is left as a small file in the mail home's `asked/`. The part of the deck whose
//! kind of question it is takes it away and writes the answer into `answers/`, under the question's id, where the
//! asker waits for it and takes it away in turn. (`amail app call`, `amail find`: what is to be answered while the
//! command waits. What needs no answer but a note by mail is handed in as before, each part in its own folder.)
//!
//! What is held, and what is not. The mail home is the person's alone (`own_home`), so another user of the machine
//! neither asks nor reads an answer. Nothing is read through a link, or beyond its size; an id is 32 hex digits
//! before it is part of a path; a question and an answer appear whole or not at all (written beside, then renamed).
//! Who asks is not proved: a question says a session's name on its word, as all of `amail` does, and every program
//! of this user can leave one.

use std::io::{Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use serde_json::{Value, json};

/// The most a question may be, as JSON.
pub const ASK_BYTES: u64 = 256 << 10;
/// The most an answer may be, as JSON.
pub const ANSWER_BYTES: u64 = 1 << 20;
/// A question that lay this long (seconds) is not carried out, and an answer nobody took in that time is dropped:
/// whoever asked has stopped waiting.
pub const OLD: f64 = 120.0;
/// How long an asker waits for a deck to take its question, before it says that none is there.
pub const TAKEN_WITHIN: Duration = Duration::from_secs(10);

/// A question as the deck takes it.
#[derive(Debug, Clone, PartialEq)]
pub struct Asked {
    /// 32 hex digits: where the answer goes.
    pub id: String,
    pub kind: String,
    /// The session's name, as it said it.
    pub from: String,
    /// The folder the command was run in.
    pub cwd: String,
    pub body: Value,
}

/// Why an asker has no answer.
#[derive(Debug, PartialEq)]
pub enum Failed {
    /// No deck took the question (none runs, or the part is switched off).
    NoDeck,
    /// A deck took it and did not answer in the time given.
    Late,
    /// The question is more than a question may be.
    Large,
    /// The mail home could not be used, with why.
    Home(String),
}

impl std::fmt::Display for Failed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Failed::NoDeck => write!(
                f,
                "no answer: sturnus does not run here, or this part of it is switched off"
            ),
            Failed::Late => write!(
                f,
                "no answer in time: sturnus took the question and is still at it"
            ),
            Failed::Large => write!(f, "more than can be asked at once"),
            Failed::Home(why) => write!(f, "the mail home cannot be used: {why}"),
        }
    }
}

/// A kind of question: a lower-case word, with `-` (it is part of a file's name).
pub fn a_kind(kind: &str) -> bool {
    let b = kind.as_bytes();
    !b.is_empty()
        && b.len() <= 32
        && b[0].is_ascii_lowercase()
        && b.iter()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'-')
}

/// An id: 32 hex digits, lower case.
pub fn an_id(id: &str) -> bool {
    id.len() == 32
        && id
            .bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}

fn new_id() -> std::io::Result<String> {
    let mut b = [0u8; 16];
    getrandom::fill(&mut b).map_err(|e| std::io::Error::other(e.to_string()))?;
    Ok(b.iter().map(|x| format!("{x:02x}")).collect())
}

/// A plain file read whole when it is at most CAP bytes: opened once, without following a link and without waiting
/// (a pipe would hold the reader), judged by what was opened. None for anything else.
fn read_plain(path: &Path, cap: u64) -> Option<Vec<u8>> {
    let f = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC)
        .open(path)
        .ok()?;
    let m = f.metadata().ok()?;
    if !m.is_file() || m.len() > cap {
        return None;
    }
    let mut b = Vec::new();
    f.take(cap + 1).read_to_end(&mut b).ok()?;
    (b.len() as u64 <= cap).then_some(b)
}

/// TEXT written to DIR/NAME whole or not at all, for this user alone: to a new file of its own beside it (never
/// through a link, never over what is there), then renamed into place.
fn put_whole(dir: &Path, name: &str, text: &str) -> std::io::Result<()> {
    let part = dir.join(format!(".{name}.part"));
    let _ = std::fs::remove_file(&part);
    let wrote = (|| {
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
            .open(&part)?;
        f.write_all(text.as_bytes())?;
        f.flush()?;
        std::fs::rename(&part, dir.join(name))
    })();
    if wrote.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    wrote
}

/// HOME's folder NAME, made if need be, for this user alone. Not one a link leads to.
fn folder(home: &Path, usual: bool, name: &str) -> std::io::Result<PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    crate::own_home(home, usual)?;
    let d = home.join(name);
    match std::fs::symlink_metadata(&d) {
        Ok(m) if m.is_dir() => {
            if m.permissions().mode() & 0o077 != 0 {
                std::fs::set_permissions(&d, std::fs::Permissions::from_mode(0o700))?;
            }
        }
        Ok(_) => {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!("{} is not a folder of its own", d.display()),
            ));
        }
        Err(_) => crate::makedirs(&d, 0o700)?,
    }
    Ok(d)
}

fn older_than(path: &Path, seconds: f64) -> bool {
    std::fs::symlink_metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| SystemTime::now().duration_since(t).ok())
        .is_some_and(|d| d.as_secs_f64() > seconds)
}

// ---------- who asks ----------

/// A question of KIND left for the deck by FROM (run in CWD), and its answer waited for: TAKEN for a deck to take
/// it, then ANSWERED for the answer. What the deck answered, as it wrote it.
pub fn ask(
    kind: &str,
    from: &str,
    cwd: &str,
    body: &Value,
    taken: Duration,
    answered: Duration,
) -> Result<Value, Failed> {
    let home = crate::home();
    let usual = home == crate::usual_home();
    ask_at(&home, usual, kind, from, cwd, body, taken, answered)
}

#[allow(clippy::too_many_arguments)]
pub fn ask_at(
    home: &Path,
    usual: bool,
    kind: &str,
    from: &str,
    cwd: &str,
    body: &Value,
    taken: Duration,
    answered: Duration,
) -> Result<Value, Failed> {
    assert!(a_kind(kind), "a kind of question is a lower-case word");
    let io = |e: std::io::Error| Failed::Home(e.to_string());
    let asked = folder(home, usual, "asked").map_err(io)?;
    let answers = folder(home, usual, "answers").map_err(io)?;
    let id = new_id().map_err(io)?;
    let text = json!({"from": from, "cwd": cwd, "at": crate::now(), "body": body}).to_string();
    if text.len() as u64 > ASK_BYTES {
        return Err(Failed::Large);
    }
    let name = format!("{kind}.{id}.json");
    put_whole(&asked, &name, &text).map_err(io)?;
    let (question, answer) = (asked.join(&name), answers.join(format!("{id}.json")));
    let begun = Instant::now();
    let mut was_taken = false;
    loop {
        if let Some(b) = read_plain(&answer, ANSWER_BYTES) {
            let _ = std::fs::remove_file(&answer);
            let _ = std::fs::remove_file(&question);
            return serde_json::from_slice(&b).map_err(|_| Failed::Late);
        }
        was_taken = was_taken || std::fs::symlink_metadata(&question).is_err();
        let waited = begun.elapsed();
        if !was_taken && waited >= taken {
            // (nobody is to carry it out once the asker has gone)
            let _ = std::fs::remove_file(&question);
            return Err(Failed::NoDeck);
        }
        if was_taken && waited >= taken + answered {
            return Err(Failed::Late);
        }
        std::thread::sleep(Duration::from_millis(if waited < Duration::from_secs(2) {
            20
        } else {
            60
        }));
    }
}

// ---------- the deck ----------

/// The questions of KINDS waiting in the mail home, MOST at a look, each taken away as it is read. One that is no
/// plain file, is more than a question may be, lay too long or is no JSON of the form is taken away unanswered.
///
/// They are taken in the order they came (the file's time, then its name), and while questions of another kind wait,
/// at most MOST / (the number of KINDS) of one kind at a look (one at least): so a flood of one kind holds the others
/// back by a look at most. When no other kind waits, the room left goes to the oldest of what is left.
pub fn take(kinds: &[&str], most: usize) -> Vec<Asked> {
    take_at(&crate::home(), kinds, most)
}

pub fn take_at(home: &Path, kinds: &[&str], most: usize) -> Vec<Asked> {
    let dir = home.join("asked");
    if !std::fs::symlink_metadata(&dir).is_ok_and(|m| m.is_dir()) {
        return vec![];
    }
    let Ok(rd) = std::fs::read_dir(&dir) else {
        return vec![];
    };
    // (`kind.id.json`, of the kinds asked for, with when it came)
    let mut waiting: Vec<(SystemTime, String, String, String)> = rd
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|n| n.ends_with(".json") && !n.starts_with('.'))
        .filter_map(|name| {
            let (kind, id) = name.strip_suffix(".json")?.rsplit_once('.')?;
            if !kinds.contains(&kind) {
                return None;
            }
            let (kind, id) = (kind.to_string(), id.to_string());
            let came = std::fs::symlink_metadata(dir.join(&name))
                .and_then(|m| m.modified())
                .unwrap_or(SystemTime::UNIX_EPOCH);
            Some((came, name, kind, id))
        })
        .collect();
    waiting.sort();
    let each = (most / kinds.len().max(1)).max(1);
    let mut taken: Vec<(SystemTime, String, Asked)> = vec![];
    let mut of_kind: std::collections::HashMap<String, usize> = Default::default();
    let mut later = vec![];
    for w in waiting {
        if taken.len() >= most {
            break;
        }
        if of_kind.get(&w.2).copied().unwrap_or(0) >= each {
            later.push(w);
            continue;
        }
        if let Some(q) = take_one(&dir, &w.1, &w.2, &w.3) {
            *of_kind.entry(w.2.clone()).or_default() += 1;
            taken.push((w.0, w.1, q));
        }
    }
    for w in later {
        if taken.len() >= most {
            break;
        }
        if let Some(q) = take_one(&dir, &w.1, &w.2, &w.3) {
            taken.push((w.0, w.1, q));
        }
    }
    taken.sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));
    taken.into_iter().map(|(_, _, q)| q).collect()
}

/// The question in DIR/NAME taken away, and read when it is one: of KIND, to be answered under ID.
fn take_one(dir: &Path, name: &str, kind: &str, id: &str) -> Option<Asked> {
    let path = dir.join(name);
    let old = older_than(&path, OLD);
    let read = (!old && an_id(id))
        .then(|| read_plain(&path, ASK_BYTES))
        .flatten();
    let _ = std::fs::remove_file(&path);
    let Some(Value::Object(q)) = read.and_then(|b| serde_json::from_slice(&b).ok()) else {
        return None;
    };
    let word = |k: &str| q.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    Some(Asked {
        id: id.to_string(),
        kind: kind.to_string(),
        from: word("from"),
        cwd: word("cwd"),
        body: q.get("body").cloned().unwrap_or(Value::Null),
    })
}

/// The answer to the question ID, where its asker waits for it.
pub fn answer(id: &str, value: &Value) -> std::io::Result<()> {
    let home = crate::home();
    let usual = home == crate::usual_home();
    answer_at(&home, usual, id, value)
}

pub fn answer_at(home: &Path, usual: bool, id: &str, value: &Value) -> std::io::Result<()> {
    let bad = |why: &str| std::io::Error::new(std::io::ErrorKind::InvalidInput, why.to_string());
    if !an_id(id) {
        return Err(bad("an answer goes to an id of 32 hex digits"));
    }
    let text = value.to_string();
    if text.len() as u64 > ANSWER_BYTES {
        return Err(bad("more than an answer may be"));
    }
    put_whole(
        &folder(home, usual, "answers")?,
        &format!("{id}.json"),
        &text,
    )
}

/// What nobody came for, taken away: answers and questions that lay too long, and what a write that was broken off
/// left beside them.
pub fn sweep() {
    sweep_at(&crate::home())
}

pub fn sweep_at(home: &Path) {
    for d in ["asked", "answers"] {
        let dir = home.join(d);
        if !std::fs::symlink_metadata(&dir).is_ok_and(|m| m.is_dir()) {
            continue;
        }
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in rd.flatten() {
            if older_than(&e.path(), OLD) {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    const ID: &str = "0123456789abcdef0123456789abcdef";

    fn mode(p: &Path) -> u32 {
        std::fs::metadata(p).unwrap().permissions().mode() & 0o777
    }

    fn aged(p: &Path, seconds: u64) {
        let f = std::fs::OpenOptions::new().write(true).open(p).unwrap();
        f.set_modified(SystemTime::now() - Duration::from_secs(seconds))
            .unwrap();
    }

    fn names(d: &Path) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(d)
            .map(|rd| {
                rd.filter_map(|e| e.ok()?.file_name().into_string().ok())
                    .collect()
            })
            .unwrap_or_default();
        v.sort();
        v
    }

    #[test]
    fn a_question_is_taken_answered_and_both_are_gone() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path().join("home");
        let h = home.clone();
        let asker = std::thread::spawn(move || {
            ask_at(
                &h,
                false,
                "app-call",
                "sess-1",
                "/work",
                &json!({"tool": "status", "args": {"n": 1}}),
                Duration::from_secs(5),
                Duration::from_secs(5),
            )
        });
        let begun = Instant::now();
        let q = loop {
            // (another part's kind is left where it is)
            assert!(take_at(&home, &["know-find"], 8).is_empty());
            if let Some(q) = take_at(&home, &["app-call"], 8).pop() {
                break q;
            }
            assert!(begun.elapsed() < Duration::from_secs(5), "never asked");
            std::thread::sleep(Duration::from_millis(5));
        };
        assert!(an_id(&q.id));
        assert_eq!(
            (q.kind.as_str(), q.from.as_str(), q.cwd.as_str(), &q.body),
            (
                "app-call",
                "sess-1",
                "/work",
                &json!({"tool": "status", "args": {"n": 1}})
            )
        );
        // the folders are the person's alone, and the question is gone once taken
        for f in ["", "asked", "answers"] {
            assert_eq!(mode(&home.join(f)), 0o700, "{f}");
        }
        assert_eq!(names(&home.join("asked")), Vec::<String>::new());
        answer_at(
            &home,
            false,
            &q.id,
            &json!({"ok": true, "text": "all answer"}),
        )
        .unwrap();
        assert_eq!(
            asker.join().unwrap(),
            Ok(json!({"ok": true, "text": "all answer"}))
        );
        assert_eq!(names(&home.join("answers")), Vec::<String>::new());
    }

    #[test]
    fn with_no_deck_the_asker_says_so_and_leaves_nothing() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path().join("home");
        let begun = Instant::now();
        let r = ask_at(
            &home,
            false,
            "know-find",
            "s",
            "/",
            &json!({}),
            Duration::from_millis(150),
            Duration::from_secs(30),
        );
        assert_eq!(r, Err(Failed::NoDeck));
        assert!(begun.elapsed() < Duration::from_secs(3));
        assert_eq!(names(&home.join("asked")), Vec::<String>::new());
        // more than a question may be: not left at all
        let big = json!({"words": "x".repeat(ASK_BYTES as usize)});
        let r = ask_at(
            &home,
            false,
            "know-find",
            "s",
            "/",
            &big,
            Duration::from_millis(50),
            Duration::from_millis(50),
        );
        assert_eq!(r, Err(Failed::Large));
        assert_eq!(names(&home.join("asked")), Vec::<String>::new());
    }

    #[test]
    fn a_deck_that_took_it_and_says_nothing_is_late() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path().join("home");
        let h = home.clone();
        let asker = std::thread::spawn(move || {
            ask_at(
                &h,
                false,
                "app-call",
                "s",
                "/",
                &json!({}),
                Duration::from_millis(400),
                Duration::from_millis(200),
            )
        });
        let begun = Instant::now();
        while take_at(&home, &["app-call"], 1).is_empty() {
            assert!(begun.elapsed() < Duration::from_secs(5), "never asked");
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(asker.join().unwrap(), Err(Failed::Late));
    }

    #[test]
    fn what_is_no_question_is_taken_away_unanswered() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path().join("home");
        let asked = folder(&home, false, "asked").unwrap();
        let q = |name: &str, text: &str| std::fs::write(asked.join(name), text).unwrap();
        let good = r#"{"from": "s", "cwd": "/w", "body": {"n": 1}}"#;
        // a link to a file elsewhere, named as a question is
        let secret = d.path().join("secret.json");
        std::fs::write(&secret, good).unwrap();
        std::os::unix::fs::symlink(&secret, asked.join(format!("app-call.{ID}.json"))).unwrap();
        assert!(take_at(&home, &["app-call"], 8).is_empty());
        assert!(secret.exists() && names(&asked).is_empty());
        // an id that is none (it would be part of the answer's path), no JSON, no object, too large, too old
        q("app-call.ABCDEF.json", good);
        q(
            &format!("app-call.{}.json", ID.replace('0', "5").to_uppercase()),
            good,
        );
        q(
            &format!("app-call.{}.json", ID.replace('0', "1")),
            "not json",
        );
        q(&format!("app-call.{}.json", ID.replace('0', "2")), "[1]");
        q(
            &format!("app-call.{}.json", ID.replace('0', "3")),
            &format!("{{\"body\": \"{}\"}}", "x".repeat(ASK_BYTES as usize)),
        );
        let old = asked.join(format!("app-call.{}.json", ID.replace('0', "4")));
        std::fs::write(&old, good).unwrap();
        aged(&old, 600);
        // another kind's, and one that is good
        q(&format!("know-find.{ID}.json"), good);
        q(&format!("app-call.{ID}.json"), good);
        let got = take_at(&home, &["app-call"], 8);
        assert_eq!(
            got,
            vec![Asked {
                id: ID.into(),
                kind: "app-call".into(),
                from: "s".into(),
                cwd: "/w".into(),
                body: json!({"n": 1})
            }]
        );
        assert_eq!(names(&asked), vec![format!("know-find.{ID}.json")]);
    }

    /// Questions are taken in the order they came, whatever their kind's name; a flood of one kind takes a few at a
    /// look while another kind waits, and the room left when none waits.
    #[test]
    fn questions_are_taken_as_they_came_and_no_kind_starves_another() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path().join("home");
        let asked = folder(&home, false, "asked").unwrap();
        let good = r#"{"from": "s", "cwd": "/w", "body": {}}"#;
        let id = |n: usize| format!("{n:032x}");
        // (ten finds from a minute ago, then an open, then a learn, a little later each)
        let put = |kind: &str, n: usize, ago: u64| {
            let p = asked.join(format!("{kind}.{}.json", id(n)));
            std::fs::write(&p, good).unwrap();
            aged(&p, ago);
        };
        for n in 0..10 {
            put("know-find", n, 60 - n as u64);
        }
        put("know-open", 10, 40);
        put("know-learn", 11, 30);
        let kinds = ["know-find", "know-learn", "know-open"];
        let look = |most: usize| -> Vec<(String, String)> {
            take_at(&home, &kinds, most)
                .into_iter()
                .map(|q| (q.kind, q.id))
                .collect()
        };
        // one of each kind while the others wait, then the oldest find with the room left; oldest first
        assert_eq!(
            look(4),
            vec![
                ("know-find".into(), id(0)),
                ("know-find".into(), id(1)),
                ("know-open".into(), id(10)),
                ("know-learn".into(), id(11)),
            ]
        );
        // nothing else waits: the finds take all the room, in the order they came
        assert_eq!(
            look(4),
            (2..6)
                .map(|n| ("know-find".to_string(), id(n)))
                .collect::<Vec<_>>()
        );
        // a learn that came after the finds is taken at the next look all the same
        put("know-learn", 12, 1);
        let got = look(4);
        assert_eq!(got.len(), 4);
        assert!(got.contains(&("know-learn".into(), id(12))), "{got:?}");
        assert_eq!(look(8).len(), 1);
        assert!(look(8).is_empty());
    }

    #[test]
    fn an_answer_goes_only_to_an_id_and_what_nobody_took_is_swept() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path().join("home");
        for bad in ["", "../x", "0123", &ID.to_uppercase(), &format!("{ID}0")] {
            assert!(answer_at(&home, false, bad, &json!(1)).is_err(), "{bad}");
        }
        let big = json!("x".repeat(ANSWER_BYTES as usize));
        assert!(answer_at(&home, false, ID, &big).is_err());
        answer_at(&home, false, ID, &json!({"n": 1})).unwrap();
        assert_eq!(
            mode(&home.join("answers").join(format!("{ID}.json"))),
            0o600
        );
        let other = ID.replace('0', "9");
        answer_at(&home, false, &other, &json!({"n": 2})).unwrap();
        let answers = home.join("answers");
        // (an answer is not written through a link left where its part would be)
        let third = ID.replace('0', "8");
        std::os::unix::fs::symlink(
            d.path().join("elsewhere"),
            answers.join(format!(".{third}.json.part")),
        )
        .unwrap();
        answer_at(&home, false, &third, &json!({"n": 3})).unwrap();
        assert!(!d.path().join("elsewhere").exists());
        aged(&answers.join(format!("{ID}.json")), 600);
        sweep_at(&home);
        assert_eq!(
            names(&answers),
            vec![format!("{third}.json"), format!("{other}.json")]
        );
    }

    #[test]
    fn kinds_and_ids_are_what_a_file_name_may_hold() {
        assert!(a_kind("app-call") && a_kind("know-find") && a_kind("a1"));
        for k in ["", "App", "a.b", "a/b", "-a", "1a", &"a".repeat(33)] {
            assert!(!a_kind(k), "{k}");
        }
        assert!(an_id(ID) && an_id(&new_id().unwrap()));
        assert_ne!(new_id().unwrap(), new_id().unwrap());
    }
}
