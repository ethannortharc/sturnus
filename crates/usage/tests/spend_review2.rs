//! What the second review of the cost block found, each held by a test (its cases are the reviewer's own): a record
//! made before a file's device and inode were kept, a Codex thread's file put back in its own place, a device that got
//! another number, an inode of all 64 bits, `--here` and rows of no folder, `fit` and its `cut`, a file of NUL bytes,
//! and the marks that show nothing. Every file is made up in the test's own home.

mod w;

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{Value, json};
use sturnus_usage::spend::{read, report, store as sp};
use w::W;

fn civil(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (
        if m <= 2 {
            yoe + era * 400 + 1
        } else {
            yoe + era * 400
        },
        m,
        d,
    )
}

fn iso(t: f64) -> String {
    let secs = t.floor() as i64;
    let (y, m, d) = civil(secs.div_euclid(86_400));
    let r = secs.rem_euclid(86_400);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.000Z",
        r / 3600,
        r % 3600 / 60,
        r % 60
    )
}

fn answer(id: &str, model: &str, t: f64, cwd: &str, session: &str) -> String {
    json!({"type": "assistant", "cwd": cwd, "sessionId": session, "timestamp": iso(t),
        "message": {"id": id, "model": model, "usage": {"input_tokens": 100, "output_tokens": 10}}})
    .to_string()
}

fn codex_meta(t: f64, id: &str, cwd: Option<&str>) -> String {
    let mut p = json!({"id": id, "timestamp": iso(t), "source": "cli"});
    if let Some(c) = cwd {
        p["cwd"] = json!(c);
    }
    json!({"timestamp": iso(t), "type": "session_meta", "payload": p}).to_string()
}

fn codex_turn(t: f64, model: &str) -> String {
    json!({"timestamp": iso(t), "type": "turn_context", "payload": {"model": model}}).to_string()
}

fn figs(f: [i64; 6]) -> Value {
    json!({"input_tokens": f[0], "cached_input_tokens": f[1], "cache_write_input_tokens": f[2],
        "output_tokens": f[3], "reasoning_output_tokens": f[4], "total_tokens": f[5]})
}

fn codex_count(t: f64, total: [i64; 6], last: [i64; 6]) -> String {
    json!({"timestamp": iso(t), "type": "event_msg", "payload": {"type": "token_count",
        "info": {"total_token_usage": figs(total), "last_token_usage": figs(last)}}})
    .to_string()
}

fn put(path: &Path, lines: &[String]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut text = lines.join("\n");
    text.push('\n');
    std::fs::write(path, text).unwrap();
}

fn claude_file(w: &W, folder: &str, session: &str) -> PathBuf {
    w.dir
        .join(format!("home/.claude/projects/{folder}/{session}.jsonl"))
}

fn codex_file(w: &W, id: &str) -> PathBuf {
    w.dir.join(format!(
        "home/.codex/sessions/2026/03/10/rollout-2026-03-10T10-00-00-{id}.jsonl"
    ))
}

fn requests(w: &W, agent: &str) -> i64 {
    sp::since(&w.book, "", "9999")
        .unwrap()
        .iter()
        .filter(|(k, _)| k.agent == agent)
        .map(|(_, t)| t.requests)
        .sum()
}

const S1: &str = "0a1b2c3d-0000-4000-8000-0000000000aa";
const TH: &str = "0198eeee-0000-7000-8000-0000000000d1";
const P1: &str = "/zq/made-up/rev-one";

const OLD: &str = "
CREATE TABLE IF NOT EXISTS us_spend (day TEXT NOT NULL, agent TEXT NOT NULL, folder TEXT NOT NULL,
    session TEXT NOT NULL, model TEXT NOT NULL, sub TEXT NOT NULL DEFAULT '', tier TEXT NOT NULL DEFAULT '',
    speed TEXT NOT NULL DEFAULT '', requests INTEGER NOT NULL DEFAULT 0, uncached INTEGER NOT NULL DEFAULT 0,
    write_5m INTEGER NOT NULL DEFAULT 0, write_1h INTEGER NOT NULL DEFAULT 0, cache_read INTEGER NOT NULL DEFAULT 0,
    output INTEGER NOT NULL DEFAULT 0, searches INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (day, agent, folder, session, model, sub, tier, speed));
CREATE TABLE IF NOT EXISTS us_files (path TEXT PRIMARY KEY, agent TEXT NOT NULL, size INTEGER NOT NULL DEFAULT 0,
    mtime REAL NOT NULL DEFAULT 0, place INTEGER NOT NULL DEFAULT 0, session TEXT NOT NULL DEFAULT '',
    folder TEXT NOT NULL DEFAULT '', sub TEXT NOT NULL DEFAULT '', model TEXT NOT NULL DEFAULT '',
    speed TEXT NOT NULL DEFAULT '', total TEXT NOT NULL DEFAULT '', begun INTEGER NOT NULL DEFAULT 0);
CREATE TABLE IF NOT EXISTS us_ids (h INTEGER PRIMARY KEY, day INTEGER NOT NULL);
";

/// A record made by 99e1ede (us_files without dev, ino), with rows in it: this code opens it, adds the columns, and a
/// pass goes on from the place kept, counting only the new answer.
#[test]
fn a_record_made_before_the_inode_was_kept_is_taken_over() {
    let w = W::new();
    let t = w.now() - 600.0;
    let f = claude_file(&w, "-zq-made-up-rev-one", S1);
    let first = answer("msg_old", "claude-opus-5-5", t, P1, S1);
    put(
        &f,
        &[
            first.clone(),
            answer("msg_new", "claude-opus-5-5", t + 1.0, P1, S1),
        ],
    );
    let day = sturnus_usage::day_of(t);
    let path = f.to_string_lossy().to_string();
    w.book
        .tx(|c| {
            c.execute_batch(OLD)?;
            c.execute(
                "INSERT INTO us_spend (day, agent, folder, session, model, requests, uncached, output)
                 VALUES (?, 'claude', ?, ?, 'claude-opus-5-5', 1, 100, 10)",
                rusqlite::params![day, P1, S1],
            )?;
            c.execute(
                "INSERT INTO us_ids (h, day) VALUES (?, ?)",
                rusqlite::params![read::id_hash("claude", "msg_old"), sp::day_number(&day)],
            )?;
            c.execute(
                "INSERT INTO us_files (path, agent, size, mtime, place, session, folder) VALUES (?, 'claude', ?, 1.0, ?, ?, ?)",
                rusqlite::params![path, (first.len() + 1) as i64, (first.len() + 1) as i64, S1, P1],
            )?;
            Ok(())
        })
        .unwrap();
    let u = w.usage(&[]);
    let cols: Vec<String> = w
        .book
        .read(|c| {
            let mut st = c.prepare("PRAGMA table_info(us_files)")?;
            let v = st
                .query_map([], |r| r.get::<_, String>(1))?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(v)
        })
        .unwrap();
    assert!(
        cols.contains(&"dev".to_string()) && cols.contains(&"ino".to_string()),
        "{cols:?}"
    );
    let passed = u.spend_pass().unwrap();
    assert!(!passed.behind, "{passed:?}");
    assert_eq!(requests(&w, "claude"), 2);
    let place = sp::places(&w.book).unwrap()[&path].clone();
    assert!(place.ino != 0 && place.at == std::fs::metadata(&f).unwrap().len());
    // (opened again, as a deck that starts again: no error, nothing counted twice)
    let u2 = w.usage(&[]);
    w.later(120.0);
    u2.spend_pass().unwrap();
    assert_eq!(requests(&w, "claude"), 2);
}

fn codex_thread(w: &W, cwd: Option<&str>) -> PathBuf {
    let t = w.now() - 600.0;
    let x = codex_file(w, TH);
    put(
        &x,
        &[
            codex_meta(t, TH, cwd),
            codex_turn(t, "gpt-6.2-sol"),
            codex_count(t, [1000, 0, 0, 10, 0, 1010], [1000, 0, 0, 10, 0, 1010]),
            codex_count(
                t + 1.0,
                [2000, 0, 0, 20, 0, 2020],
                [1000, 0, 0, 10, 0, 1010],
            ),
            codex_count(
                t + 2.0,
                [3000, 0, 0, 30, 0, 3030],
                [1000, 0, 0, 10, 0, 1010],
            ),
        ],
    );
    x
}

/// The same Codex thread's file put back in its own place (copied beside it and renamed over it, as a sync or backup
/// tool writes): the same lines, another inode. Counted once, it stays 3 requests; and what the thread writes after
/// that is counted from where the file was, by the total kept.
#[test]
fn a_codex_file_put_back_in_its_own_place_is_not_counted_again() {
    let w = W::new();
    let u = w.usage(&[]);
    let x = codex_thread(&w, Some(P1));
    u.spend_pass().unwrap();
    assert_eq!(requests(&w, "codex"), 3);
    let tmp = x.with_extension("tmp");
    std::fs::copy(&x, &tmp).unwrap();
    std::fs::rename(&tmp, &x).unwrap();
    w.later(1.0);
    u.spend_pass().unwrap();
    assert_eq!(requests(&w, "codex"), 3, "the same thread counted again");
    let ino = |w: &W| sp::places(&w.book).unwrap()[&x.to_string_lossy().to_string()].ino;
    {
        use std::os::unix::fs::MetadataExt;
        assert_eq!(
            ino(&w),
            std::fs::metadata(&x).unwrap().ino(),
            "the new file's inode is the one kept"
        );
    }
    // (put back once more, and longer by one request: only that one is new)
    let t = w.now() - 300.0;
    let mut text = std::fs::read_to_string(&x).unwrap();
    text.push_str(&codex_count(
        t,
        [4000, 0, 0, 40, 0, 4040],
        [1000, 0, 0, 10, 0, 1010],
    ));
    text.push('\n');
    std::fs::write(&tmp, text).unwrap();
    std::fs::rename(&tmp, &x).unwrap();
    w.later(400.0);
    u.spend_pass().unwrap();
    assert_eq!(requests(&w, "codex"), 4);
    let tokens: i64 = sp::since(&w.book, "", "9999")
        .unwrap()
        .iter()
        .filter(|(k, _)| k.agent == "codex")
        .map(|(_, t)| t.input)
        .sum();
    assert_eq!(tokens, 4000, "each request's input counted once");
}

/// Another thread's file in that place (its first line names another thread): read from its beginning, as before.
#[test]
fn another_codex_thread_in_a_files_place_is_read_from_its_beginning() {
    let w = W::new();
    let u = w.usage(&[]);
    let x = codex_thread(&w, Some(P1));
    u.spend_pass().unwrap();
    assert_eq!(requests(&w, "codex"), 3);
    let t = w.now() - 300.0;
    let other = "0198eeee-0000-7000-8000-0000000000d2";
    let tmp = x.with_extension("tmp");
    put(
        &tmp,
        &[
            codex_meta(t, other, Some(P1)),
            codex_turn(t, "gpt-6.2-sol"),
            codex_count(t, [500, 0, 0, 5, 0, 505], [500, 0, 0, 5, 0, 505]),
            codex_count(t + 1.0, [900, 0, 0, 9, 0, 909], [400, 0, 0, 4, 0, 404]),
            // (padding, so that the file is no shorter than the one it takes the place of)
            json!({"timestamp": iso(t + 2.0), "type": "event_msg", "payload": {"type": "note", "pad": "x".repeat(2000)}}).to_string(),
        ],
    );
    assert!(std::fs::metadata(&tmp).unwrap().len() >= std::fs::metadata(&x).unwrap().len());
    std::fs::rename(&tmp, &x).unwrap();
    w.later(400.0);
    u.spend_pass().unwrap();
    let by: std::collections::BTreeMap<String, i64> = sp::since(&w.book, "", "9999")
        .unwrap()
        .iter()
        .filter(|(k, _)| k.agent == "codex")
        .fold(Default::default(), |mut m, (k, t)| {
            *m.entry(k.session.clone()).or_default() += t.requests;
            m
        });
    assert_eq!(by.get(TH), Some(&3), "{by:?}");
    assert_eq!(by.get(other), Some(&2), "{by:?}");
}

/// A device number that is not the one kept (as after a restart that numbered the volume otherwise, a move to another
/// machine, a backup put back): no Codex thread is counted again; Claude's answers are held by their ids.
#[test]
fn a_device_that_got_another_number_counts_nothing_again() {
    let w = W::new();
    let u = w.usage(&[]);
    codex_thread(&w, Some(P1));
    let t = w.now() - 600.0;
    put(
        &claude_file(&w, "-zq-made-up-rev-one", S1),
        &[answer("msg_1", "claude-opus-5-5", t, P1, S1)],
    );
    u.spend_pass().unwrap();
    assert_eq!((requests(&w, "codex"), requests(&w, "claude")), (3, 1));
    w.book
        .tx(|c| {
            c.execute("UPDATE us_files SET dev = dev + 1", [])?;
            Ok(())
        })
        .unwrap();
    w.later(400.0);
    u.spend_pass().unwrap();
    assert_eq!((requests(&w, "codex"), requests(&w, "claude")), (3, 1));
    // (and the numbers kept are the files' own again: the next pass has nothing to read)
    w.later(400.0);
    assert_eq!(u.spend_pass().unwrap().files, 0);
}

/// `--here` in a folder that is no matter's: a row of no folder ('', a thread that named none) is around nothing.
#[test]
fn here_takes_in_no_rows_of_no_folder() {
    let w = W::new();
    let u = w.usage(&[]);
    codex_thread(&w, None);
    let t = w.now() - 600.0;
    put(
        &claude_file(&w, "-zq-made-up-rev-one", S1),
        &[answer("msg_1", "claude-opus-5-5", t, P1, S1)],
    );
    u.spend_pass().unwrap();
    let folders: Vec<String> = sp::since(&w.book, "", "9999")
        .unwrap()
        .iter()
        .map(|(k, _)| k.folder.clone())
        .collect();
    assert!(
        folders.contains(&String::new()) && folders.contains(&P1.to_string()),
        "{folders:?}"
    );
    let r = u
        .spend_report(30, Some("/zq/elsewhere/other-proj"))
        .unwrap();
    assert_eq!(
        r["total"]["sessions"],
        json!(0),
        "a folder with nothing of its own shows another's"
    );
    // (the folders around and inside are still its own)
    assert_eq!(
        u.spend_report(30, Some("/zq/made-up")).unwrap()["total"]["sessions"],
        json!(1)
    );
    assert_eq!(
        u.spend_report(30, Some(&format!("{P1}/src"))).unwrap()["total"]["sessions"],
        json!(1)
    );
}

/// `fit` brings the data under MOST with what says what was cut (`cut`) counted in; data that fits is left whole.
#[test]
fn fit_keeps_the_bound_with_what_it_says_was_cut() {
    let item = json!({"agent": "claude", "id": "x".repeat(200)});
    let mut r = json!({"sessions": vec![item.clone(); 150], "projects": [], "models": []});
    let mut probe = r.clone();
    probe["sessions"].as_array_mut().unwrap().truncate(100);
    let most = probe.to_string().len();
    report::fit(&mut r, most);
    let len = r.to_string().len();
    assert!(len <= most, "{len} > {most}");
    assert!(r["cut"]["sessions"].as_u64().unwrap() >= 50, "{}", r["cut"]);
    let mut whole = probe.clone();
    report::fit(&mut whole, most);
    assert_eq!(whole, probe, "what fits is not cut");
}

/// A file of 24 MB of NUL bytes and no line end: read once to its end, not again, and an answer written after it
/// counted.
#[test]
fn a_file_of_nul_bytes_is_read_once() {
    let w = W::new();
    let u = w.usage(&[]);
    let f = claude_file(&w, "-zq-made-up-rev-one", S1);
    std::fs::create_dir_all(f.parent().unwrap()).unwrap();
    {
        let fh = std::fs::File::create(&f).unwrap();
        fh.set_len(24 << 20).unwrap();
    }
    let p1 = u.spend_pass().unwrap();
    w.later(400.0);
    let p2 = u.spend_pass().unwrap();
    assert_eq!((p1.bytes, p1.behind), (24 << 20, false));
    assert_eq!(p2.files, 0);
    use std::io::Write;
    let t = w.now() - 60.0;
    let mut fh = std::fs::OpenOptions::new().append(true).open(&f).unwrap();
    fh.write_all(format!("\n{}\n", answer("msg_after", "claude-opus-5-5", t, P1, S1)).as_bytes())
        .unwrap();
    drop(fh);
    std::thread::sleep(Duration::from_millis(20));
    w.later(400.0);
    u.spend_pass().unwrap();
    assert_eq!(requests(&w, "claude"), 1);
}

/// What is taken out of a name before it is kept or given: also the Arabic letter mark (a direction mark), the word
/// joiner and the invisible operators, the soft hyphen, the Mongolian vowel separator, the annotation marks, and the
/// tag characters and far variation selectors (invisible, read by a model). An emoji's own selector stays.
#[test]
fn every_mark_that_shows_nothing_is_taken_out_of_names() {
    for (what, s) in [
        ("U+061C arabic letter mark", "a\u{061C}b"),
        ("U+2060 word joiner", "a\u{2060}b"),
        ("U+2064 invisible plus", "a\u{2064}b"),
        ("U+206A inhibit symmetric swapping", "a\u{206A}b"),
        ("U+E0041 tag A", "a\u{E0041}\u{E0042}b"),
        ("U+E0100 variation selector 17", "a\u{E0100}b"),
        ("U+00AD soft hyphen", "a\u{00AD}b"),
        ("U+180E mongolian vowel separator", "a\u{180E}b"),
        ("U+FFF9 annotation anchor", "a\u{FFF9}\u{FFFB}b"),
        ("U+202E right-to-left override", "a\u{202E}b"),
    ] {
        assert_eq!(report::clean(s), "ab", "{what}");
        assert_eq!(read::folder_name(&format!("/zq/{s}")), "/zq/ab", "{what}");
    }
    assert_eq!(report::clean("a\u{2764}\u{FE0F}b"), "a\u{2764}\u{FE0F}b");
    let (out, _) = sturnus_usage::cli::said_of(&json!({"code": 0, "text": "x\u{061C}\u{E0041}y"}));
    assert_eq!(out, "xy");
}

/// An inode that uses all 64 bits (some network and FUSE file systems give such) is kept as it is and read back the
/// same: cut to what a signed column holds it would never equal the file's again, and the file would be taken for
/// another at every pass.
#[test]
fn an_inode_of_all_64_bits_is_kept_as_it_is() {
    let w = W::new();
    let _u = w.usage(&[]);
    for (dev, ino) in [
        (u64::MAX, u64::MAX - 5),
        (1 << 63, (1 << 63) + 7),
        (0, 0),
        (16_777_234, 9_007_199_254_740_993),
    ] {
        let p = read::Place {
            path: "/zq/made-up/x.jsonl".into(),
            agent: "codex".into(),
            dev,
            ino,
            ..Default::default()
        };
        sp::write(&w.book, &Default::default(), &[], &[p], &[], None).unwrap();
        let back = sp::places(&w.book).unwrap()["/zq/made-up/x.jsonl"].clone();
        assert_eq!((back.dev, back.ino), (dev, ino));
    }
    // (what is no whole number in the record reads as "not known", never as an error)
    w.book
        .tx(|c| {
            c.execute("UPDATE us_files SET dev = 'x', ino = 1.5", [])?;
            Ok(())
        })
        .unwrap();
    let back = sp::places(&w.book).unwrap()["/zq/made-up/x.jsonl"].clone();
    assert_eq!((back.dev, back.ino), (0, 0));
}
