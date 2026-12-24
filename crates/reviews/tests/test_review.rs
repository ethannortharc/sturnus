//! Looking back (review.py): the spans, what a report is written from, which is due, and a week's look outside.
//!
//! Everything runs on a temporary record with a clock of its own; the models are functions here, none is called.
//!
//! (Ported from tests/test_review.py, names and comments kept. Its `Program` cases test the deck itself (`ask_model`,
//! `own_names`, `model_for`, the page's script) and are another brief's.)

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, Weak};

use chrono::NaiveDate;
use serde_json::{Value, json};
use sturnus_base::{py_len, py_slice};
use sturnus_reviews::py::{Row, dumps, loads, mktime, shown};
use sturnus_reviews::*;
use sturnus_store::Book;

fn lk<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap()
}

fn at(y: i32, m: i32, d: i32, h: i32, mi: i32) -> f64 {
    mktime(y, m, d, h, mi, 0).unwrap()
}

fn date(y: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, d).unwrap()
}

fn w(a: &str, b: &str) -> What {
    (a.to_string(), b.to_string())
}

fn report() -> Value {
    json!({"headline": "发布了 0.9", "work": [{"thing": "发布", "project": "app", "did": ["发了 0.9"], "state": "done", "s": ["S1"]}],
          "open": [{"what": "手机没验", "next": "装上试", "who": "me", "s": ["S1"]}], "problems": [], "lessons": ["先在副本上试"],
          "ideas": [{"what": "加用量页", "by": "user", "s": ["S9"]}], "projects": [], "dig": []})
}

type Answer = Arc<dyn Fn(&str) -> String + Send + Sync>;

struct St {
    now: f64,
    asked: Vec<String>,
    searched: Vec<String>,
    answer: Answer,
    fail: bool,
}

/// A record with two sessions, a clock, and models that note what they were asked.
struct Fake {
    _dir: tempfile::TempDir,
    book: Arc<Book>,
    st: Arc<Mutex<St>>,
    found: Option<Answer>,
    n: Arc<Mutex<HashMap<String, i64>>>,
    me: Arc<OnceLock<Weak<Reviews>>>,
    space: String,
    a: String,
    b: String,
    rv: Arc<Reviews>,
}

impl Fake {
    fn new(now: f64, found: Option<Answer>) -> Fake {
        let dir = tempfile::Builder::new()
            .prefix("sturnus-review-")
            .tempdir()
            .unwrap();
        let book = Arc::new(Book::new(Some(&dir.path().join("r.db"))).unwrap());
        let st = Arc::new(Mutex::new(St {
            now,
            asked: vec![],
            searched: vec![],
            answer: Arc::new(|_| dumps(&report(), false)),
            fail: false,
        }));
        let space = book
            .space_add("garden", &["/r/garden"], None, "", None)
            .unwrap();
        let a = book
            .add(
                "发布 0.9",
                "/r/garden/app",
                "claude",
                Some(&space),
                "",
                None,
            )
            .unwrap();
        let b = book.add("", "/r/else", "codex", None, "", None).unwrap();
        let n = Arc::new(Mutex::new(HashMap::new()));
        let me = Arc::new(OnceLock::new());
        let rv = Arc::new(Fake::make(&book, &st, &found, 0.0));
        me.set(Arc::downgrade(&rv)).ok();
        Fake {
            _dir: dir,
            book,
            st,
            found,
            n,
            me,
            space,
            a,
            b,
            rv,
        }
    }

    /// `R.Reviews(f.book, f.ask, f.search if found else None, lambda a, b: [], lambda: f.now + LATER)`.
    fn reviews(&self, later: f64) -> Reviews {
        Fake::make(&self.book, &self.st, &self.found, later)
    }

    fn make(book: &Arc<Book>, st: &Arc<Mutex<St>>, found: &Option<Answer>, later: f64) -> Reviews {
        let st1 = st.clone();
        let ask: Model = Arc::new(move |p: &str| {
            let answer = {
                let mut s = lk(&st1);
                s.asked.push(p.to_string());
                if s.fail {
                    return Err(sturnus_reviews::py::raise("RuntimeError", "exit 1"));
                }
                s.answer.clone()
            };
            Ok(answer(p))
        });
        let search: Option<Model> = found.clone().map(|found| {
            let st = st.clone();
            Arc::new(move |p: &str| {
                lk(&st).searched.push(p.to_string());
                Ok(found(p))
            }) as Model
        });
        let st = st.clone();
        Reviews::new(
            book.clone(),
            ask,
            search,
            Some(Box::new(|_, _| Ok(vec![]))),
            Some(Box::new(move || lk(&st).now + later)),
        )
        .unwrap()
    }

    fn now(&self) -> f64 {
        lk(&self.st).now
    }

    fn add_now(&self, dt: f64) {
        lk(&self.st).now += dt;
    }

    fn asked(&self) -> Vec<String> {
        lk(&self.st).asked.clone()
    }

    fn searched(&self) -> Vec<String> {
        lk(&self.st).searched.clone()
    }

    fn set_fail(&self, fail: bool) {
        lk(&self.st).fail = fail;
    }

    fn set_answer(&self, answer: Answer) {
        lk(&self.st).answer = answer;
    }

    fn say(&self, kid: &str, who: &str, text: &str, when: f64) {
        say(&self.book, &self.n, &self.me, kid, who, text, when);
    }

    fn step(&self) -> bool {
        self.rv.step(true, true, &[], &[], PER_DAY).unwrap()
    }

    fn step_asked(&self) -> bool {
        self.rv.step(false, true, &[], &[], PER_DAY).unwrap()
    }

    fn due(&self) -> Option<What> {
        self.rv.due(true).unwrap()
    }

    fn rest(&self) {
        *lk(&self.rv.next) = 0.0;
    }

    fn asks(&self) -> Vec<Asked> {
        lk(&self.rv.asked).clone()
    }

    fn review(&self, span: &str, key: &str) -> Option<Row> {
        self.book.review(span, key).unwrap()
    }
}

fn say(
    book: &Book,
    n: &Mutex<HashMap<String, i64>>,
    me: &OnceLock<Weak<Reviews>>,
    kid: &str,
    who: &str,
    text: &str,
    when: f64,
) {
    let k = {
        let mut n = lk(n);
        let k = n.entry(kid.to_string()).or_insert(0);
        *k += 1;
        *k
    };
    book.say(
        kid,
        1,
        &format!("/t/{kid}.jsonl"),
        k,
        &[json!({"who": who, "text": text, "at": when})],
        0,
        false,
    )
    .unwrap();
    if let Some(rv) = me.get().and_then(Weak::upgrade) {
        *lk(&rv.seen) = (0.0, Default::default()); // (the days that have anything are looked up anew)
    }
}

/// `[p.split('（')[1].split('）')[0] for p in prompts]`: the spans the prompts were for.
fn labels(prompts: &[String]) -> Vec<String> {
    prompts
        .iter()
        .map(|p| {
            p.split('（')
                .nth(1)
                .unwrap()
                .split('）')
                .next()
                .unwrap()
                .to_string()
        })
        .collect()
}

mod spans {
    use super::*;

    #[test]
    fn test_a_day_begins_at_four_in_the_morning() {
        assert_eq!(key_at("day", at(2026, 11, 29, 3, 59)), "2026-11-28");
        assert_eq!(key_at("day", at(2026, 11, 29, 4, 0)), "2026-11-29");
        let (since, until) = bounds("day", "2026-11-28").unwrap();
        assert_eq!(
            (since, until),
            (at(2026, 11, 28, 4, 0), at(2026, 11, 29, 4, 0))
        );
    }

    #[test]
    fn test_weeks_months_and_years_are_made_of_days() {
        assert_eq!(
            days("week", "2026-W48"),
            Some((date(2026, 11, 23), date(2026, 11, 29)))
        );
        assert_eq!(
            days("month", "2026-02"),
            Some((date(2026, 2, 1), date(2026, 2, 28)))
        );
        assert_eq!(days("month", "2028-02").unwrap().1, date(2028, 2, 29));
        assert_eq!(
            days("year", "2026"),
            Some((date(2026, 1, 1), date(2026, 12, 31)))
        );
        assert_eq!(key_at("week", at(2026, 11, 30, 3, 0)), "2026-W48"); // (Monday before four: still Sunday's week)
        assert_eq!(key_at("month", at(2026, 12, 1, 2, 0)), "2026-11");
        assert_eq!(key_at("year", at(2027, 1, 1, 1, 0)), "2026");
        assert_eq!(
            parts("week", "2026-W48")
                .unwrap()
                .into_iter()
                .map(|(_, k)| k)
                .collect::<Vec<_>>(),
            (23..30).map(|d| format!("2026-11-{d}")).collect::<Vec<_>>()
        );
        assert_eq!(parts("month", "2026-11").unwrap().len(), 30);
        assert_eq!(parts("year", "2026").unwrap()[0], w("month", "2026-01"));
        assert_eq!(parts("day", "2026-11-28").unwrap(), vec![]);
    }

    #[test]
    fn test_the_span_before_and_after() {
        assert_eq!(step("day", "2026-12-01", -1).unwrap(), "2026-11-30");
        assert_eq!(step("week", "2026-W53", 1).unwrap(), "2027-W01");
        assert_eq!(step("month", "2026-12", 1).unwrap(), "2027-01");
        assert_eq!(step("year", "2026", -1).unwrap(), "2025");
    }

    #[test]
    fn test_a_key_that_names_no_span() {
        for (span, key) in [
            ("day", "2026-13-01"),
            ("day", "2026-11"),
            ("week", "2026-W60"),
            ("month", "2026-00"),
            ("year", "26"),
            ("hour", "2026"),
            ("day", "../etc"),
            ("day", "9999-12-31"),
            ("year", "9999"),
            ("day", "0001-01-01"),
            ("month", "1969-12"),
            ("week", "3000-W01"),
        ] {
            assert_eq!(days(span, key), None, "{span} {key}");
        }
    }

    #[test]
    fn test_the_days_anything_was_said_on_agree_with_the_clock_when_it_is_put_forward_and_back() {
        // (in a program of its own, with the clock of a place that puts it forward and back: this test binary again,
        // running only the case below)
        let dir = tempfile::tempdir().unwrap();
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "spans::in_another_time_zone",
                "--include-ignored",
                "--nocapture",
                "--test-threads=1",
            ])
            .env("TZ", "America/Los_Angeles")
            .env("REVIEW_DST_DB", dir.path().join("dst.db"))
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(
            stdout.contains("RESULT True [\"2026-03-07\", \"2026-03-08\", \"2026-06-30\", \"2026-10-31\", \"2026-11-01\"]"),
            "{stdout}\n{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    #[test]
    #[ignore = "run by the test above, with TZ set"]
    fn in_another_time_zone() {
        let Some(db) = std::env::var_os("REVIEW_DST_DB") else {
            return;
        };
        let b = Arc::new(Book::new(Some(std::path::Path::new(&db))).unwrap());
        let kid = b.add("t", "/x", "claude", None, "", None).unwrap();
        let mut out = Vec::new();
        for (i, (y, m, d, h, mi, s)) in [
            (2026, 3, 8, 4, 30, 0),
            (2026, 3, 8, 3, 59, 0),
            (2026, 11, 1, 3, 30, 0),
            (2026, 11, 1, 4, 0, 0),
            (2026, 7, 1, 3, 59, 59),
        ]
        .into_iter()
        .enumerate()
        {
            let when = mktime(y, m, d, h, mi, s).unwrap();
            b.say(
                &kid,
                1,
                "/t",
                i as i64 + 1,
                &[json!({"who": "user", "text": "x", "at": when})],
                0,
                false,
            )
            .unwrap();
            out.push(key_at("day", when));
        }
        let rv = Reviews::new(
            b,
            Arc::new(|_| Err(anyhow::anyhow!("none"))),
            None,
            None,
            None,
        )
        .unwrap();
        out.sort();
        out.dedup();
        let mut act: Vec<String> = rv.active().unwrap().into_iter().collect();
        act.sort();
        println!(
            "RESULT {} {}",
            if out == act { "True" } else { "False" },
            dumps(&json!(act), false)
        );
    }
}

mod material {
    use super::*;

    fn row(who: &str, text: &str, at: i64) -> Row {
        json!({"who": who, "text": text, "at": at})
            .as_object()
            .unwrap()
            .clone()
    }

    #[test]
    fn test_a_conversation_is_cut_at_the_persons_words() {
        let rows = [
            row("assistant", "昨晚的活做完了", 1),
            row("user", "发 0.9", 2),
            row("user", "再推到远端", 3),
            row("assistant", "我先看看", 4),
            row("assistant", "0.9 已发布", 5),
            row("user", "<task-notification>done</task-notification>", 6),
            row("user", "[amail] mail for you", 7),
            row("user", "下一步呢", 8),
        ];
        let turn = |at: i64, ask: &[&str], reply: &str| Turn {
            at: json!(at),
            ask: ask.iter().map(|x| x.to_string()).collect(),
            reply: reply.into(),
        };
        assert_eq!(
            turns(&rows),
            vec![
                turn(1, &[], "昨晚的活做完了"),
                turn(2, &["发 0.9", "再推到远端"], "0.9 已发布"),
                turn(8, &["下一步呢"], "")
            ]
        );
    }

    #[test]
    fn test_a_long_day_is_told_in_the_room_there_is() {
        let one = Session {
            id: String::new(),
            title: "t".into(),
            kind: "Claude Code".into(),
            r#where: "w".into(),
            turns: (0..400)
                .map(|i| Turn {
                    at: json!(i),
                    ask: vec!["问".repeat(1200)],
                    reply: "答".repeat(5000),
                })
                .collect(),
            at: 0.0,
        };
        let short = Session {
            turns: one.turns[..3].to_vec(),
            ..one.clone()
        };
        let text = fit(&[("S1".into(), one), ("S2".into(), short)], 20000);
        assert!(py_len(&text) <= 20000);
        assert!(text.contains("【S1】"));
        assert!(text.contains("【S2】")); // (the short session is not pushed out by the long one)
        assert!(text.contains("轮略去"));
        assert_eq!(
            py_slice(&ends(&"abcdefghij".repeat(10), 20), 0, 14),
            "abcdefghijabcd"
        );
        assert!(ends(&"abcdefghij".repeat(10), 20).ends_with("efghij"));
    }

    #[test]
    fn test_a_models_answer_is_kept_within_bounds() {
        let tags: HashMap<String, String> = [("S1".to_string(), "k1".to_string())].into();
        let b = tidy(
            &json!({"headline": "h".repeat(900), "work": [{"thing": "x", "did": "one thing", "state": "flying", "s": ["s1", "S7", "【S1】", 5]}, {"did": ["no name"]}, "text"],
                    "open": "not a list", "lessons": ["a lesson", {"what": "another", "s": "S1"}], "ideas": [{"what": "i", "by": "him"}], "problems": [{"what": "p", "fixed": "yes"}],
                    "projects": [{"name": "n".repeat(200), "why": null}], "dig": null}),
            &tags,
        )
        .unwrap();
        assert_eq!(py_len(b["headline"].as_str().unwrap()), 240);
        assert_eq!(
            b["work"],
            json!([{"thing": "x", "project": "", "did": ["one thing"], "state": "going", "s": ["k1"]}])
        );
        assert_eq!(b["open"], json!([]));
        assert_eq!(
            b["lessons"],
            json!([{"what": "a lesson", "s": []}, {"what": "another", "s": ["k1"]}])
        );
        assert_eq!(b["ideas"], json!([{"what": "i", "by": "agent", "s": []}]));
        assert_eq!(b["problems"][0]["fixed"], json!(false));
        assert_eq!(py_len(b["projects"][0]["name"].as_str().unwrap()), 60);
        assert_eq!(
            tidy(&json!("nothing"), &HashMap::new()).unwrap()["work"],
            json!([])
        );
        assert_eq!(one("a\x1b[31mb\x07\u{2028}c\n d", 40), "a [31mb c d"); // (nothing that moves a terminal's cursor, or breaks a line of a page's script)
        let e = answer("I could not do that.").unwrap_err();
        assert!(shown(&e).starts_with("ValueError: "), "{}", shown(&e));
    }
}

mod due {
    use super::*;

    fn set_up() -> Fake {
        let f = Fake::new(at(2026, 12, 1, 12, 0), None); // (a Tuesday noon)
        f.say(&f.a, "user", "发 0.9", at(2026, 11, 28, 10, 0));
        f.say(&f.a, "assistant", "0.9 已发布", at(2026, 11, 28, 11, 0));
        f.say(&f.b, "user", "半夜接着改", at(2026, 11, 29, 2, 0)); // (past midnight: the 28th's)
        f.say(&f.a, "user", "看看日志", at(2026, 11, 30, 9, 0));
        f.say(&f.a, "user", "今天的事", at(2026, 12, 1, 9, 0));
        f
    }

    #[test]
    fn test_what_is_over_is_written_the_latest_first_and_today_is_not() {
        let f = set_up();
        let mut done = vec![];
        assert_eq!(f.due(), Some(w("day", "2026-11-30")));
        for _ in 0..12 {
            let Some(what) = f.due() else { break };
            done.push(what);
            f.rest();
            assert!(f.step());
        }
        assert_eq!(
            done,
            vec![
                w("day", "2026-11-30"),
                w("day", "2026-11-28"),
                w("week", "2026-W48"),
                w("month", "2026-11")
            ]
        );
        assert_eq!(*lk(&f.rv.left), 0);
        assert!(f.review("day", "2026-12-01").is_none());
        assert!(f.review("year", "2026").is_none()); // (still running)
        assert_eq!(f.asked().len(), 4);
    }

    #[test]
    fn test_a_days_report_is_read_from_what_was_said() {
        let f = set_up();
        assert!(f.rv.write("day", "2026-11-28", false));
        let p = &f.asked()[0];
        assert!(
            p.contains("【S1】发布 0.9（Claude Code；garden · garden/app）"),
            "{p}"
        );
        assert!(p.contains("他：发 0.9"));
        assert!(p.contains("agent：0.9 已发布"));
        assert!(p.contains("【S2】半夜接着改（Codex；未归入工作区 · r/else）")); // (no title: its first words)
        assert!(!p.contains("看看日志"));
        let r = f.review("day", "2026-11-28").unwrap();
        let b = loads(r["body"].as_str().unwrap()).unwrap();
        assert_eq!((&r["whole"], &r["head"]), (&json!(1), &json!("发布了 0.9")));
        assert_eq!(b["work"][0]["s"], json!([f.a]));
        assert_eq!(b["ideas"][0]["s"], json!([])); // (a mark the day has no session for)
        assert_eq!(b["sessions"], json!({f.a.clone(): "发布 0.9"}));
        assert_eq!(b["stats"]["sessions"], json!(2));
        assert_eq!(b["stats"]["asks"], json!(2));
        assert_eq!(b["stats"]["spaces"][0], json!(["garden", 2]));
        let _ = &f.space;
    }

    #[test]
    fn test_nothing_new_said_no_model_asked_again() {
        let f = set_up();
        f.rv.write("day", "2026-11-28", false);
        f.rv.write("day", "2026-11-28", false);
        assert_eq!(f.asked().len(), 1);
        f.rv.write("day", "2026-11-28", true);
        assert_eq!(f.asked().len(), 2);
    }

    #[test]
    fn test_a_week_asked_for_gets_its_days_first() {
        let f = set_up();
        f.rv.want("week", "2026-W49", ""); // (the running week: Monday's day, then today's as far as it goes)
        for _ in 0..6 {
            if !f.step_asked() {
                break;
            }
        }
        assert_eq!(f.asks(), vec![]);
        assert_eq!(
            labels(&f.asked()),
            [
                "2026-11-30 周一",
                "2026-12-01 周二",
                "2026-11-30 到 2026-12-06"
            ]
        );
        assert!(f.asked()[2].contains("## 2026-11-30 周一\n发布了 0.9"));
        assert!(f.asked()[2].contains("[S1]"));
        assert_eq!(f.review("week", "2026-W49").unwrap()["whole"], json!(0));
        assert_eq!(f.review("day", "2026-12-01").unwrap()["whole"], json!(0));
        // (asked for again at once: nothing was said since, so no model is asked)
        f.rv.want("week", "2026-W49", "");
        while f.step_asked() {}
        assert_eq!(f.asked().len(), 3);
    }

    #[test]
    fn test_a_running_day_is_not_written_over_and_over() {
        let f = set_up();
        f.rv.want("week", "2026-W49", "");
        while f.step_asked() {}
        let n = f.asked().len();
        f.say(&f.a, "user", "又说了一句", f.now() + 5.0); // (a session goes on talking)
        f.add_now(60.0);
        assert_eq!(
            f.rv.need("week", "2026-W49", &Default::default()).unwrap(),
            None
        ); // (written a minute ago: fresh enough)
        f.rv.open("week", "2026-W49").unwrap();
        assert_eq!(f.asks(), vec![]);
        f.add_now(AGAIN);
        f.rv.open("week", "2026-W49").unwrap();
        assert_eq!(
            f.asks(),
            vec![("week".to_string(), "2026-W49".to_string(), String::new())]
        );
        while f.step_asked() {}
        assert_eq!(f.asked().len(), n + 1); // (today's again; it came out the same, so the week's stands)
        let made = f.review("week", "2026-W49").unwrap()["made"]
            .as_f64()
            .unwrap();
        assert_eq!(made, f.now()); // (and stands as of now: opening it does not ask again)
        f.rv.open("week", "2026-W49").unwrap();
        assert_eq!(f.asks(), vec![]);
    }

    #[test]
    fn test_opening_asks_only_for_what_is_missing() {
        let f = set_up();
        f.rv.open("day", "2026-11-27").unwrap(); // (nothing was said that day)
        f.rv.open("day", "2026-12-05").unwrap(); // (not begun)
        assert_eq!(f.asks(), vec![]);
        f.rv.open("day", "2026-11-28").unwrap();
        f.rv.open("day", "2026-11-28").unwrap();
        assert_eq!(
            f.asks(),
            vec![("day".to_string(), "2026-11-28".to_string(), String::new())]
        );
        f.step_asked();
        f.rv.open("day", "2026-11-28").unwrap();
        assert_eq!(f.asks(), vec![]);
    }

    #[test]
    fn test_a_model_that_fails_is_not_hammered() {
        let f = set_up();
        f.set_fail(true);
        for _ in 0..8 {
            f.rest();
            f.step();
        }
        assert_eq!(f.asked().len(), 2); // (each day that is over, once)
        assert_eq!(f.due(), None); // (the week waits for its days: it is not read without them)
        assert!(lk(&f.rv.errors)[&w("day", "2026-11-30")].contains("exit 1"));
        f.add_now(601.0);
        assert_eq!(f.due(), Some(w("day", "2026-11-30")));
        // (asked for by the person: tried once, then left with its error, not asked on and on)
        f.rv.want("week", "2026-W48", "");
        for _ in 0..5 {
            f.step_asked();
        }
        assert_eq!(f.asks(), vec![]);
        assert!(
            f.rv.view("week", "2026-W48").unwrap()["error"]
                .as_str()
                .unwrap()
                .contains("exit 1")
        );
        let n = f.asked().len();
        f.rv.open("week", "2026-W48").unwrap();
        assert_eq!(f.asks(), vec![]); // (opening it again does not ask again: the person does)
        assert_eq!(f.asked().len(), n);
        // (four times in all, then it is given up on, and the week is read without it)
        f.set_fail(false);
        lk(&f.rv.tried).set(w("day", "2026-11-30"), (4, f.now()));
        lk(&f.rv.tried).pop(&w("day", "2026-11-28"));
        assert_eq!(f.due(), Some(w("day", "2026-11-28")));
        f.step();
        f.rest();
        assert_eq!(f.due(), Some(w("week", "2026-W48")));
    }

    #[test]
    fn test_what_failed_is_remembered_when_the_deck_starts_again() {
        let f = set_up();
        f.set_fail(true);
        f.step();
        let again = f.reviews(0.0);
        assert_eq!(lk(&again.tried).get(&w("day", "2026-11-30")).unwrap().0, 1);
        assert_eq!(again.due(true).unwrap(), Some(w("day", "2026-11-28"))); // (not the one that has just failed)
        f.set_fail(false);
        f.add_now(601.0);
        again.step(true, true, &[], &[], PER_DAY).unwrap();
        assert_eq!(lk(&f.reviews(0.0).tried).get(&w("day", "2026-11-30")), None);
        let later = f.reviews(8.0 * 86400.0);
        assert!(lk(&later.tried).is_empty());
    }

    #[test]
    fn test_no_more_are_written_unasked_in_a_day_than_allowed() {
        let f = set_up();
        for _ in 0..6 {
            f.rest();
            f.rv.step(true, true, &[], &[], 2).unwrap();
        }
        assert_eq!(f.asked().len(), 2);
        f.rv.want("month", "2026-11", ""); // (what the person asks for is written all the same)
        while f.rv.step(false, true, &[], &[], 2).unwrap() {}
        assert_eq!(f.asked().len(), 3);
        f.add_now(86400.0 + 1.0);
        f.rest();
        assert!(f.rv.step(true, true, &[], &[], 2).unwrap());
    }

    #[test]
    fn test_a_year_asked_for_is_written_though_everything_is_slow_and_the_talk_goes_on() {
        let f = set_up();
        let (st, book, n, me, a) = (
            f.st.clone(),
            f.book.clone(),
            f.n.clone(),
            f.me.clone(),
            f.a.clone(),
        );
        // (each call takes a quarter of an hour, and a session says something meanwhile)
        f.set_answer(Arc::new(move |_| {
            let (now, k) = {
                let mut s = lk(&st);
                s.now += 900.0;
                (s.now, s.asked.len())
            };
            say(
                &book,
                &n,
                &me,
                &a,
                "user",
                &format!("又一句 {k}"),
                now - 60.0,
            );
            let mut r = report();
            r["headline"] = json!(format!("第 {k} 份"));
            dumps(&r, false)
        }));
        f.rv.want("year", "2026", "");
        for _ in 0..40 {
            if !f.step_asked() {
                break;
            }
        }
        assert_eq!(f.asks(), vec![]);
        assert!(lk(&f.rv.wrote).is_empty());
        // (the three days that have anything, the two months, the year: each once)
        assert_eq!(
            labels(&f.asked()),
            [
                "2026-11-28 周六",
                "2026-11-30 周一",
                "2026 年 11 月",
                "2026-12-01 周二",
                "2026 年 12 月",
                "2026 年"
            ]
        );
        assert!(
            !f.review("year", "2026").unwrap()["head"]
                .as_str()
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn test_a_day_of_nothing_but_the_harness_is_noted_once() {
        let f = Fake::new(at(2026, 12, 1, 12, 0), None);
        f.say(
            &f.a,
            "user",
            "<command-name>/clear</command-name>",
            at(2026, 11, 28, 10, 0),
        );
        f.step();
        assert_eq!(f.asked(), Vec::<String>::new());
        assert_eq!(f.review("day", "2026-11-28").unwrap()["body"], json!(""));
        assert_eq!(
            f.rv.view("day", "2026-11-28").unwrap()["empty"],
            json!(true)
        );
        f.rest();
        assert_eq!(f.due(), Some(w("week", "2026-W48")));
    }

    #[test]
    fn test_the_page_is_given_the_spans_beside_it() {
        let f = set_up();
        f.rv.write("day", "2026-11-28", false);
        let v = f.rv.view("day", "2026-11-30").unwrap();
        assert_eq!(
            (
                &v["before"],
                &v["after"],
                &v["has"],
                &v["body"],
                &v["running"]
            ),
            (
                &json!("2026-11-28"),
                &json!("2026-12-01"),
                &json!(true),
                &Value::Null,
                &json!(false)
            )
        );
        assert_eq!(
            v["keys"]
                .as_array()
                .unwrap()
                .iter()
                .map(|k| (k["key"].clone(), k["made"].clone()))
                .collect::<Vec<_>>(),
            [
                (json!("2026-11-28"), json!(true)),
                (json!("2026-11-30"), json!(false)),
                (json!("2026-12-01"), json!(false))
            ]
        );
        assert_eq!(
            f.rv.view("day", "2026-12-01").unwrap()["running"],
            json!(true)
        );
        assert_eq!(f.rv.brief(true)["day"]["key"], json!("2026-11-28"));
        assert!(f.rv.brief(true).get("week").is_none());
        assert!(
            text_of(&f.rv.view("day", "2026-11-28").unwrap(), "zh")
                .unwrap()
                .contains("发布了 0.9")
        );
    }

    /// 简报 as the browser runs it (`briefing_page.js`), over what `view` and `brief` answer here. The report written last
    /// counts as looked at when it stands on the page, read since it was written, and the page is in sight: not while it
    /// waits for a press to be over, nor in a tab behind, nor for an older one. Written anew without success, it is still
    /// there under what is said of that. An answer that was asked for before the last one that came is let go of.
    #[test]
    fn test_the_report_written_last_is_looked_at_once_it_stands_on_the_page() {
        if std::process::Command::new("node")
            .arg("--version")
            .output()
            .is_err()
        {
            eprintln!("no node here: the page is not run");
            return;
        }
        let f = set_up();
        let day = "2026-11-30";
        let stands = || json!({"view": f.rv.view("day", day).unwrap(), "brief": f.rv.brief(true)});
        assert!(f.rv.write("day", "2026-11-28", false));
        let older = f.rv.view("day", "2026-11-28").unwrap();
        let none = stands();
        f.add_now(60.0);
        assert!(f.rv.write("day", day, false));
        let first = stands();
        let mut other = report();
        other["headline"] = json!("看了日志");
        f.set_answer(Arc::new(move |_| dumps(&other, false)));
        f.add_now(60.0);
        assert!(f.rv.write("day", day, true));
        let again = stands();
        f.set_fail(true);
        f.add_now(60.0);
        assert!(!f.rv.write("day", day, true));
        let failed = stands();
        assert_eq!(
            (&failed["view"]["body"], &failed["brief"]["new"]),
            (&again["view"]["body"], &again["brief"]["new"])
        );
        let here = env!("CARGO_MANIFEST_DIR");
        let mut p = std::process::Command::new("node")
            .arg(format!("{here}/tests/briefing_page.js"))
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .expect("node");
        let input = json!({"root": format!("{here}/../.."), "day": day, "older": older, "none": none, "first": first,
                           "again": again, "failed": failed});
        std::io::Write::write_all(&mut p.stdin.take().unwrap(), input.to_string().as_bytes())
            .unwrap();
        let r = p.wait_with_output().unwrap();
        assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
        let out: Value = serde_json::from_slice(&r.stdout).unwrap();
        assert_eq!(
            out,
            json!({
                "none": [true, 0], "cold": [[true, 0], true],
                "pressed": [false, 0], "let_go": [true, true], "gone": [0, true],
                "behind": [true, 0], "in_front": true,
                "anew": [true, true, 1], "anew_read": [true, true],
                "older": [true, 0],
                "failed": [true, true, 1, true],
                "late": [true, false, true],
            })
        );
    }
}

/// A week's look outside: nothing of the person's own reaches the search.
mod outside {
    use super::*;

    fn plan() -> Value {
        json!({"topics": [{"flow": "tools", "topic": "管理多个 AI 编码会话的面板", "why": "对照同类做法", "queries": ["multi agent session dashboard 2026", "zorvex dashboard"]},
                          {"flow": "tools", "topic": "Zorvex 的竞品", "why": "x", "queries": ["dashboards"]},
                          {"flow": "fixes", "topic": "TestFlight 自动上传", "why": "省手工", "queries": ["app release automation", "~/zorvex/app upload", "松鸦 上传"]},
                          {"flow": "off", "topic": "关掉的一类", "why": "x", "queries": ["q"]}, {"flow": "nope", "topic": "t", "queries": ["q"]}, "text"]})
    }

    fn found() -> Value {
        json!({"finds": [{"n": 1, "title": "A panel", "url": "https://example.com/a", "when": "2026-11", "what": "w", "use": "u"},
                         {"n": 1, "title": "Bad link", "url": "javascript:alert(1)"}, {"n": 2, "title": "T", "url": "http://example.org/t"},
                         {"n": 9, "title": "No such subject", "url": "https://example.com/x"}, {"n": 2, "title": "", "url": "https://example.com/y"}]})
    }

    fn flow(id: &str, name: &str, ask: &str, on: bool) -> Flow {
        Flow {
            id: id.into(),
            name: name.into(),
            ask: ask.into(),
            on,
        }
    }

    fn set_up() -> (Fake, Vec<Flow>) {
        let f = Fake::new(
            at(2026, 12, 1, 12, 0),
            Some(Arc::new(|_| dumps(&found(), true))),
        );
        f.say(&f.a, "user", "发 0.9", at(2026, 11, 28, 10, 0));
        f.rv.write("day", "2026-11-28", false);
        f.rv.write("week", "2026-W48", false);
        f.rv.write("month", "2026-11", false);
        lk(&f.st).asked.clear();
        f.set_answer(Arc::new(|_| dumps(&plan(), false)));
        let flows = vec![
            flow("tools", "新动向", "新工具", true),
            flow("fixes", "解法", "现成解法", true),
            flow("off", "关掉的", "x", false),
        ];
        (f, flows)
    }

    #[test]
    fn test_the_search_is_given_subjects_alone() {
        let (f, flows) = set_up();
        assert_eq!(f.due(), Some(w("look", "2026-W48")));
        let own: Vec<String> = ["Zorvex", "app", "松鸦", "software"]
            .map(String::from)
            .to_vec();
        assert!(f.rv.step(true, true, &flows, &own, PER_DAY).unwrap());
        assert!(f.asked()[0].contains("发布了 0.9")); // (the model without tools reads the week)
        assert!(!f.asked()[0].contains("关掉的"));
        let s = &f.searched()[0];
        assert!(!s.contains("发布了 0.9")); // (the one that searches does not)
        assert!(!s.contains("orvex"));
        assert!(!s.contains("松鸦"));
        assert!(s.contains(
            "1｜管理多个 AI 编码会话的面板｜对照同类做法｜multi agent session dashboard 2026"
        ));
        assert!(s.contains("2｜TestFlight 自动上传｜省手工｜app release automation"));
        let look = loads(
            f.review("week", "2026-W48").unwrap()["look"]
                .as_str()
                .unwrap(),
        )
        .unwrap();
        let got: Vec<Value> = look["topics"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| {
                json!([
                    t["flow"],
                    t["name"],
                    t["queries"],
                    t["finds"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|x| x["url"].clone())
                        .collect::<Vec<_>>()
                ])
            })
            .collect();
        assert_eq!(
            got,
            [
                json!([
                    "tools",
                    "新动向",
                    ["multi agent session dashboard 2026"],
                    ["https://example.com/a"]
                ]),
                json!([
                    "fixes",
                    "解法",
                    ["app release automation"],
                    ["http://example.org/t"]
                ])
            ]
        );
        assert_eq!(f.due(), None); // (looked for once)
        assert_eq!(
            f.rv.view("week", "2026-W48").unwrap()["look"]["topics"][0]["topic"],
            json!("管理多个 AI 编码会话的面板")
        );
    }

    #[test]
    fn test_no_search_no_look() {
        let (f, flows) = set_up();
        *lk(&f.rv.search) = None;
        assert_eq!(f.due(), None);
        assert!(!f.rv.outside("2026-W48", &flows, &[], 6));
        assert!(lk(&f.rv.errors)[&w("look", "2026-W48")].contains("no web search"));
        assert_eq!(f.asked(), Vec::<String>::new());
    }

    #[test]
    fn test_asked_for_by_the_person_and_not_twice_the_same() {
        let (f, flows) = set_up();
        f.rv.step(true, true, &flows, &[], PER_DAY).unwrap();
        f.add_now(8.0 * 86400.0); // (the week after has ended too, with nothing said: none of its own)
        f.rv.want("week", "2026-W48", "look");
        assert_eq!(
            f.rv.view("week", "2026-W48").unwrap()["looking"],
            json!(true)
        );
        while f.rv.step(false, true, &flows, &[], PER_DAY).unwrap() {}
        assert_eq!(f.searched().len(), 2);
        assert_eq!(f.asks(), vec![]);
    }

    #[test]
    fn test_the_kinds_looked_for_are_the_persons_own_list_or_the_usual() {
        assert_eq!(
            flows_of(&json!({}), "zh")
                .iter()
                .map(|x| x.id.as_str())
                .collect::<Vec<_>>(),
            ["tools", "fixes", "ideas", "learn"]
        );
        assert_eq!(flows_of(&json!({}), "en")[3].name, "Worth reading");
        let mine = flows_of(
            &json!({"review": {"flows": [{"id": "a", "name": "n", "ask": "找论文", "on": false}, {"name": "no ask"}, "x", {"ask": "y".repeat(900)}]}}),
            "zh",
        );
        assert_eq!(
            mine.iter()
                .map(|x| (x.id.as_str(), x.on, py_len(&x.ask)))
                .collect::<Vec<_>>(),
            [("a", false, 3), ("f3", true, 400)]
        );
        assert_eq!(flows_of(&json!({"review": {"flows": []}}), "zh"), vec![]);
    }

    #[test]
    fn test_a_name_of_the_persons_own() {
        assert!(named("the Garden dashboard", &["garden".into()]));
        assert!(!named("gardening tools", &["garden".into()])); // (a word that only begins so)
        assert!(named("看看 garden 的做法", &["garden".into()]));
        let own = own_words(&[
            json!("Zorvex"),
            json!("sturnus-ios"),
            json!("松鸦"),
            json!("软件"),
            json!("software"),
            json!("nas"),
            json!("2026"),
            json!(".claude"),
            json!("Projects"),
            json!("Garden"),
            Value::Null,
            json!(7),
        ]);
        for x in ["zorvex", "sturnus-ios", "松鸦"] {
            assert!(own.contains(&x.to_string()), "{x}");
        }
        for x in ["软件", "software", "nas", "2026", ".claude"] {
            // (an ordinary word, too short to be a name, a number, a hidden folder)
            assert!(!own.contains(&x.to_string()), "{x}");
        }
        if std::path::Path::new(WORDS).exists() {
            // (where the system has a word list: its words are no names either)
            assert!(!own.contains(&"garden".to_string()));
            assert!(!own.contains(&"projects".to_string()));
        }
    }
}

/// The faults the Python had here, put right in 0.45.1 (porting.md, "The reports (brief 05)").
mod fixed_in_0451 {
    use super::*;

    fn book() -> (tempfile::TempDir, Arc<Book>) {
        let dir = tempfile::Builder::new()
            .prefix("sturnus-review-fixed-")
            .tempdir()
            .unwrap();
        let book = Arc::new(Book::new(Some(&dir.path().join("r.db"))).unwrap());
        (dir, book)
    }

    fn reviews(book: &Arc<Book>, tasks: Vec<Value>, now: f64) -> Reviews {
        let rows: Vec<Row> = tasks
            .into_iter()
            .map(|t| t.as_object().unwrap().clone())
            .collect();
        Reviews::new(
            book.clone(),
            Arc::new(|_| Ok(dumps(&report(), false))),
            None,
            Some(Box::new(move |_, _| Ok(rows.clone()))),
            Some(Box::new(move || now)),
        )
        .unwrap()
    }

    #[test]
    fn a_find_numbered_in_digits_int_cannot_read_is_passed_over_and_the_rest_kept() {
        // (the Python: '²'.isdigit() is True, int('²') raises ValueError, and the whole look outside fails)
        let r = json!({"finds": [
            {"n": "²", "title": "Superscript", "url": "https://example.com/s"},
            {"n": "①", "title": "Circled", "url": "https://example.com/c"},
            {"n": "1", "title": "Plain", "url": "https://example.com/p"},
            {"n": "٢", "title": "Arabic two", "url": "https://example.com/a"},
        ]});
        let got = tidy_finds(&r, 3).unwrap();
        let mut keys: Vec<usize> = got.keys().copied().collect();
        keys.sort();
        assert_eq!(keys, [1, 2]);
        assert_eq!(got[&1][0]["title"], "Plain");
        assert_eq!(got[&2][0]["title"], "Arabic two"); // (a decimal digit of another script is still read)
    }

    #[test]
    fn a_state_or_a_status_that_is_a_list_or_a_dict_is_read_as_none() {
        let tags = HashMap::from([("S1".to_string(), "k1".to_string())]);
        let r = json!({"work": [
            {"thing": "listed", "state": ["done"], "s": ["S1"]},
            {"thing": "dict", "state": {"a": 1}},
            {"thing": "plain", "state": "stuck"},
        ]});
        let got = tidy(&r, &tags).unwrap();
        let states: Vec<&Value> = got["work"]
            .as_array()
            .unwrap()
            .iter()
            .map(|w| &w["state"])
            .collect();
        assert_eq!(states, [&json!("going"), &json!("going"), &json!("stuck")]);
        // a task's status: the report is written, that task told as one of no state
        let (_dir, book) = book();
        let now = at(2026, 11, 30, 12, 0);
        let (since, until) = bounds("day", "2026-11-29").unwrap();
        let mid = since + 3600.0;
        let rv = reviews(
            &book,
            vec![
                json!({"status": ["done"], "closed": mid, "at": mid, "title": "a list"}),
                json!({"status": {"doing": 1}, "at": mid, "title": "a dict"}),
                json!({"status": "done", "closed": mid, "at": mid, "title": "finished", "scope_name": "app"}),
                json!({"status": "doing", "at": mid, "title": "going on", "scope_name": "app"}),
            ],
            now,
        );
        let (text, done) = rv.task_text(since, until).unwrap();
        assert_eq!(done, 1);
        assert_eq!(
            text,
            "- 做完｜app｜finished｜\n- 没做完（在做）｜app｜going on｜现状：—｜接着做：—"
        );
        assert_eq!(
            rv.stats(since, until, None).unwrap()["done"],
            json!(1),
            "the tally of a longer span reads them so too"
        );
    }

    #[test]
    fn the_first_whole_object_of_an_answer_is_taken_and_what_follows_it_let_go() {
        // (the Python: `\{.*\}` is greedy, and good JSON followed by text that holds a '}' is refused: "Extra data")
        assert_eq!(
            answer("Here: {\"headline\": \"h\"}\nThat is all {really}.").unwrap(),
            json!({"headline": "h"})
        );
        assert_eq!(
            answer("{\"a\": {\"b\": \"}\"}} {\"c\": 2}").unwrap(),
            json!({"a": {"b": "}"}})
        );
        assert_eq!(answer("  {\"x\": 1}  ").unwrap(), json!({"x": 1}));
        // (braces in the words before the JSON: the first whole object with a key at one of them. Fixed in 0.45.1:
        // the first was refused, the second read as `{}`)
        assert_eq!(
            answer("Use {branch} here: {\"headline\": \"h\"}").unwrap(),
            json!({"headline": "h"})
        );
        assert_eq!(
            answer("Here {} is it: {\"headline\": \"h\"}").unwrap(),
            json!({"headline": "h"})
        );
        // (what is no JSON is still refused, in the same words; an object that is broken is the answer, broken, and
        // one after it or inside it is not taken for it)
        let e = answer("no json at all").unwrap_err();
        assert_eq!(shown(&e), "ValueError: not JSON: no json at all");
        assert!(answer("{\"headline\": \"h\", \"items\": [{\"k\": 1}], oops}").is_err());
        let e = answer("{\"a\": } and {\"b\": 1}").unwrap_err();
        assert!(
            shown(&e).starts_with("JSONDecodeError: Expecting value: line 1 column 7"),
            "{}",
            shown(&e)
        );
    }

    #[test]
    fn a_count_of_infinity_tried_is_too_high_to_try_again_and_the_rest_is_kept() {
        // (the Python: int(inf) raises OverflowError, which nothing catches, and the deck does not start)
        let (_dir, book) = book();
        let now = 1_800_000_000.0;
        let fresh = now - 100.0;
        book.meta(
            "review_tried",
            Some(&format!(
                "[[\"day\", \"2026-11-30\", Infinity, {fresh}], [\"day\", \"2026-11-29\", 2, {fresh}], [\"week\", \"2026-W48\", -Infinity, {fresh}]]"
            )),
        )
        .unwrap();
        let rv = reviews(&book, vec![], now);
        let tried = lk(&rv.tried).clone();
        assert_eq!(tried.get(&w("day", "2026-11-30")), Some((i64::MAX, fresh)));
        assert_eq!(tried.get(&w("day", "2026-11-29")), Some((2, fresh)));
        assert_eq!(tried.get(&w("week", "2026-W48")), Some((i64::MIN, fresh)));
        assert!(!rv.may(&w("day", "2026-11-30"), now + 1e9)); // (given up on)
        assert!(rv.may(&w("week", "2026-W48"), now + 1e9)); // (no panic on a count that low)
        // one more failure of what was given up on: the count stays at its end, no overflow
        rv.fail(
            &w("day", "2026-11-30"),
            &sturnus_reviews::py::raise("RuntimeError", "exit 1"),
        );
        assert_eq!(
            lk(&rv.tried).get(&w("day", "2026-11-30")),
            Some((i64::MAX, now))
        );
        // (and kept so: read again, the same)
        let again = reviews(&book, vec![], now);
        assert_eq!(
            lk(&again.tried).get(&w("day", "2026-11-30")),
            Some((i64::MAX, now))
        );
        // a word "Infinity" inside a key is a key, not a number
        book.meta(
            "review_tried",
            Some(&format!("[[\"day\", \"Infinity\", 1, {fresh}]]")),
        )
        .unwrap();
        let rv = reviews(&book, vec![], now);
        assert_eq!(lk(&rv.tried).get(&w("day", "Infinity")), Some((1, fresh)));
    }
}
