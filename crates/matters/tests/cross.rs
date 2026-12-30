//! The record of matters across the two programs. The Python (tests/cross.py) makes one record: three repositories
//! with a release and commits after it, sessions whose words go by each of the counting rules (steps, carry, home,
//! lead, talk, a trial's none, said), more words not yet gone through, the person's own changes (a title, a placing,
//! matters made, merged, put away, moved), ideas, asks of every kind and state with their steps, a matter's pages
//! and the remarks on them, a sync with its check answered, a day's report, the agents' memory files, instructions
//! and skills. Then each program, on its own copy of that record, brings the index up and gives every read and every
//! view (`desk`, `view`, `words`, `turn`, `part`, `commit`, `product`, `remembered`, `model`, `material`,
//! `judge_prompt`, `sync`, `check`, …) and every reader of a model's answer on the same table of good and malformed
//! replies; and each makes the same row of changes on another copy and gives what each returned and the tables
//! after. All of it is compared as the JSON the Python writes of it, byte for byte.
//!
//! The Python writes its JSON with `ensure_ascii`, and it is read here by the crate's own reader: a half character the
//! Python keeps from a model's reply (see the report: `judge_read`'s `why` and `terms`) is left out by both then.
//!
//! It runs `python3` on reference/kept.py and matters.py in a temporary folder, with HOME and git's own settings
//! pointed into it.

use std::path::Path;
use std::process::Command;
use std::sync::Arc;

use serde_json::{Map, Value, json};
use sturnus_base::py::dumps;
use sturnus_matters::py::loads;
use sturnus_matters::{Matters, Remembered, Roots, Stand};
use sturnus_store::Book;
use sturnus_store::py::dicts;

const SCRIPT: &str = include_str!("cross.py");

/// The folder of the Python program (its kept.py, matters.py, bot.py): `reference/` at this tree's top.
fn reference() -> String {
    format!("{}/../../reference", env!("CARGO_MANIFEST_DIR"))
}

fn python(root: &str, args: &[&str]) {
    let script = format!("{root}/cross.py");
    std::fs::write(&script, SCRIPT).unwrap();
    let mut cmd = Command::new("python3");
    cmd.args([
        "-I",
        "-c",
        "import sys; p = sys.argv[1]; exec(compile(open(p, encoding='utf-8').read(), p, 'exec'))",
    ])
    .arg(&script)
    .args(args)
    .env_clear()
    .env("PATH", std::env::var_os("PATH").unwrap_or_default())
    .env("HOME", format!("{root}/home"))
    .env("GIT_CONFIG_GLOBAL", "/dev/null")
    .env("GIT_CONFIG_NOSYSTEM", "1")
    .env("KEPT", format!("{}/kept.py", reference()))
    .env("MATTERS", format!("{}/matters.py", reference()))
    .env("BOT", format!("{}/bot.py", reference()));
    if let Some(tz) = std::env::var_os("TZ") {
        cmd.env("TZ", tz);
    }
    let got = cmd
        .output()
        .expect("python3 is needed: the Python program is the measure");
    assert!(
        got.status.success(),
        "python3 {args:?} failed:\n{}",
        String::from_utf8_lossy(&got.stderr)
    );
}

fn q(book: &Book, sql: &str) -> Value {
    Value::Array(
        book.read(|c| dicts(c, sql, []))
            .unwrap()
            .into_iter()
            .map(Value::Object)
            .collect(),
    )
}

fn s(v: &Value) -> String {
    v.as_str().unwrap_or("").to_string()
}

fn strs(v: &Value) -> Vec<String> {
    v.as_array().unwrap().iter().map(s).collect()
}

fn opt<T: serde::Serialize>(x: Option<T>) -> Value {
    x.map_or(Value::Null, |x| serde_json::to_value(x).unwrap())
}

/// V without what each of its decisions, in the list OF, is found by here: the Python names none (they were found by
/// their place in the list, which moves as others come). Each has one, and none has another's.
fn unnamed(mut v: Value, of: &str) -> Value {
    let mut seen = std::collections::HashSet::new();
    for d in (v.get_mut(of).and_then(Value::as_array_mut).into_iter()).flatten() {
        let id = d.as_object_mut().unwrap().shift_remove("id").unwrap();
        let id = id.as_str().unwrap().to_string();
        assert!(id.len() == 10 && id.bytes().all(|b| b.is_ascii_hexdigit()));
        assert!(seen.insert(id));
    }
    v
}

fn set_of(v: &Value) -> std::collections::HashSet<String> {
    strs(v).into_iter().collect()
}

struct Env {
    root: String,
    home: String,
    ws: String,
    claude: String,
    codex: String,
    inputs: Value,
}

impl Env {
    fn now(&self) -> f64 {
        self.inputs["now"].as_f64().unwrap()
    }

    fn tasks(&self) -> Vec<Value> {
        self.inputs["tasks"].as_array().unwrap().clone()
    }

    fn ids(&self) -> &Value {
        &self.inputs["ids"]
    }

    fn mid(&self, name: &str) -> String {
        s(&self.ids()["mids"][name])
    }

    fn matters(&self, db: &str) -> (Arc<Book>, Arc<Roots>, Matters) {
        let book = Arc::new(Book::new(Some(Path::new(db))).unwrap());
        let roots = Arc::new(Roots::new(Some(&self.home), &[]));
        let m = Matters::new(book.clone(), Some(roots.clone()), None, None).unwrap();
        // (the Python's record says nothing of the rules it was gone through by, and this program would go through
        // every session of such a record once more (new after 0.53: brief 60). Here the two are compared on a record
        // both take for gone through: test_matters.rs has the going-through again. What each session was gone through
        // by, which is none of the Python's either, is had from a copy this program has gone through.)
        let done = format!("{db}.done");
        std::fs::copy(db, &done).unwrap();
        let copy = Arc::new(Book::new(Some(Path::new(&done))).unwrap());
        let its = Matters::new(copy, Some(roots.clone()), None, None).unwrap();
        its.index(true, Some(self.now()), true, true).unwrap();
        let c = rusqlite::Connection::open(db).unwrap();
        c.execute("ATTACH ? AS done", [&done]).unwrap();
        c.execute_batch(
            "UPDATE went_seen SET within = (SELECT d.within FROM done.went_seen d WHERE d.kept = went_seen.kept)
             WHERE within IS NULL",
        )
        .unwrap();
        drop(c);
        std::fs::remove_file(&done).unwrap();
        book.meta(
            sturnus_matters::TRACED_KEY,
            Some(sturnus_matters::TRACED_BY),
        )
        .unwrap();
        (book, roots, m)
    }
}

/// Every read and view, as the Python's read() gives them, in the same order.
fn read(e: &Env, db: &str) -> Map<String, Value> {
    let (now, t, l, ids) = (e.now(), e.tasks(), &e.inputs["live"], e.ids());
    let i = &e.inputs;
    let app = e.mid("app");
    let (book, roots, m) = e.matters(db);
    let rem = Remembered::new(Some(&e.claude), Some(&e.codex));
    let mut out = Map::new();
    let mut put = |k: &str, v: Value| {
        out.insert(k.to_string(), v);
    };
    put(
        "index",
        json!(m.index(false, Some(now), false, false).unwrap()),
    );
    put("went", q(&book, "SELECT * FROM went ORDER BY kept, seg, n"));
    put(
        "went_seen",
        q(&book, "SELECT kept, mark, at FROM went_seen ORDER BY kept"),
    );
    put("matters", q(&book, "SELECT * FROM matters ORDER BY id"));
    let rows = m.rows().unwrap();
    let mut every: Vec<String> = rows.keys().cloned().collect();
    every.sort();
    let sorted_mids = every.clone();
    every.push("m-none".into());
    put("rows", Value::Object(rows.clone()));
    let g = m.gather(Some(now), false).unwrap();
    put(
        "gather",
        json!({"rows": g.rows, "kept": g.kept, "of": g.of, "tally": g.tally, "spaces": g.spaces, "now": g.now}),
    );
    put(
        "gather fresh",
        Value::Object(m.gather(Some(now), true).unwrap().of),
    );
    let mut parts = Map::new();
    for mid in &sorted_mids {
        let (p, r) = m.parts(&rows[mid], &t, Some(now), false);
        parts.insert(mid.clone(), json!([p, r]));
    }
    put("parts", Value::Object(parts));
    let desk = m.desk(l, &t, Some(now)).unwrap();
    put("desk", unnamed(desk.clone(), "decided"));
    put(
        "desk bare",
        m.desk(&json!({}), &[], Some(now + 8.0 * 86400.0)).unwrap(),
    );
    let mut words = vec![
        json!(m.words(0.0, None, None, 200, None, None).unwrap()),
        json!(
            m.words(now - 86400.0, None, None, 200, None, Some(l))
                .unwrap()
        ),
        json!(
            m.words(
                now - 5.0 * 86400.0,
                Some(now - 86400.0),
                None,
                5,
                None,
                None
            )
            .unwrap()
        ),
    ];
    words.extend(
        every
            .iter()
            .map(|mid| json!(m.words(0.0, None, Some(mid), 40, None, Some(l)).unwrap())),
    );
    put("words", json!(words));
    let mut turns: Vec<Value> = ids["words"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| {
            opt(m
                .turn(&s(&w[0]), w[1].as_i64().unwrap(), w[2].as_i64().unwrap(), 3)
                .unwrap())
        })
        .collect();
    turns.push(opt(m.turn(&s(&ids["k"][0]), 1, 2, 400).unwrap()));
    turns.push(opt(m.turn("s-none", 1, 1, 400).unwrap()));
    put("turn", json!(turns));
    let (mut views, mut part, mut commit) = (Map::new(), Vec::new(), Vec::new());
    for mid in &every {
        let v = m.view(mid, l, &t, Some(now), false).unwrap();
        if let Some(v) = &v {
            for p in v["parts"].as_array().unwrap() {
                part.push(opt(m.part(mid, &s(&p["id"]), &t, Some(now)).unwrap()));
            }
            for c in v["ahead"].as_array().unwrap() {
                commit.push(opt(m.commit(mid, &s(&c["id"])).unwrap()));
            }
        }
        views.insert(mid.clone(), unnamed(opt(v), "settled"));
    }
    for pid in ["t:none", "g:v9", "x", "a:", "t:odd"] {
        part.push(opt(m.part(&app, pid, &t, Some(now)).unwrap()));
    }
    let h = s(&ids["commit"]);
    for x in [h.as_str(), &h[..10], "--all", "main"] {
        commit.push(opt(m.commit(&app, x).unwrap()));
    }
    commit.push(opt(m.commit(&e.mid("lib"), &h).unwrap()));
    put("view", Value::Object(views));
    put("part", json!(part));
    put("commit", json!(commit));
    put(
        "view fresh",
        unnamed(
            opt(m.view(&app, l, &t, Some(now), true).unwrap()),
            "settled",
        ),
    );
    let mut ideas: Vec<Value> = [
        Some("open"),
        Some("used"),
        Some("dropped"),
        None,
        Some("odd"),
    ]
    .iter()
    .map(|st| json!(m.ideas(*st, 200).unwrap()))
    .collect();
    ideas.push(json!(m.ideas(None, 2).unwrap()));
    put("ideas", json!(ideas));
    put(
        "named",
        json!(
            strs(&i["named"])
                .iter()
                .map(|t| opt(m.named(t, None).unwrap()))
                .collect::<Vec<_>>()
        ),
    );
    let three = |x: &Value| (s(&x[0]), s(&x[1]), x[2].as_bool().unwrap());
    put(
        "card_named",
        json!(
            i["card_named"]
                .as_array()
                .unwrap()
                .iter()
                .map(|x| {
                    let (a, b, c) = three(x);
                    opt(m.card_named(&a, None, &b, c).unwrap())
                })
                .collect::<Vec<_>>()
        ),
    );
    put(
        "page_named",
        json!(
            i["page_named"]
                .as_array()
                .unwrap()
                .iter()
                .map(|x| {
                    let (a, b, c) = three(x);
                    opt(m.page_named(&a, None, &b, c).unwrap())
                })
                .collect::<Vec<_>>()
        ),
    );
    let pages = m.pages_of(None).unwrap();
    put(
        "pages_of",
        Value::Object(pages.iter().map(|(k, v)| (k.clone(), json!(v))).collect()),
    );
    let mut of_kept: Vec<Value> = strs(&ids["k"])
        .iter()
        .map(|k| json!(m.of_kept(k).unwrap()))
        .collect();
    of_kept.push(json!(m.of_kept("k-none").unwrap()));
    of_kept.push(json!(m.of_kept("").unwrap()));
    put("of_kept", json!(of_kept));
    let mut asks: Vec<Value> = [Some("say"), Some("ask"), Some("show"), Some("work"), None]
        .iter()
        .map(|k| json!(m.asks(0.0, *k, 100).unwrap()))
        .collect();
    asks.push(json!(m.asks(now - 225.0, None, 3).unwrap()));
    put("asks", json!(asks));
    let mut ask: Vec<Value> = strs(&ids["asks"])
        .iter()
        .map(|a| opt(m.ask(a).unwrap()))
        .collect();
    ask.push(opt(m.ask("a-none").unwrap()));
    put("ask", json!(ask));
    put(
        "learned",
        json!(
            m.learned(&rows, 8)
                .unwrap()
                .into_iter()
                .map(|(a, b, c, d)| json!([a, b, c, d]))
                .collect::<Vec<_>>()
        ),
    );
    put("learned_text", json!(m.learned_text().unwrap()));
    put(
        "judge_prompt",
        json!(
            m.judge_prompt(
                "打开那个代理的页面 {text}",
                desk["cards"].as_array().unwrap(),
                None
            )
            .unwrap()
        ),
    );
    put(
        "product",
        json!(
            every
                .iter()
                .map(|mid| opt(m.product(mid).unwrap()))
                .collect::<Vec<_>>()
        ),
    );
    put(
        "material",
        json!(
            i["material"]
                .as_array()
                .unwrap()
                .iter()
                .map(|x| {
                    let (txt, src) = m
                        .material(
                            &strs(&x[0]),
                            x[1].as_i64().unwrap(),
                            &s(&x[2]),
                            &t,
                            Some(now),
                            x[3].as_u64().unwrap() as usize,
                        )
                        .unwrap();
                    json!([txt, src])
                })
                .collect::<Vec<_>>()
        ),
    );
    let cid = ids["cid"].clone();
    put("sync", opt(m.sync(&app, l, &t, Some(now), &cid).unwrap()));
    put(
        "check",
        json!([
            opt(m.check(&app, &cid, &json!({}), l, &t, Some(now)).unwrap()),
            opt(m
                .check(&app, &json!("no-such"), &json!({}), l, &t, Some(now))
                .unwrap()),
            opt(m
                .check("m-none", &cid, &json!({}), l, &t, Some(now))
                .unwrap())
        ]),
    );
    let kept_qs = loads(&s(&q(
        &book,
        &format!("SELECT qs FROM checks WHERE id = '{}'", s(&cid)),
    )[0]["qs"]))
    .unwrap();
    let mut stood = Vec::new();
    for mid in &every {
        stood.push(match m._stand(mid, l, &t, now).unwrap() {
            None => Value::Null,
            Some(Stand { mid, m: row, ps, repo, mine, lv, .. }) => json!({"mid": mid, "checks": Matters::_checks(&row, &ps, repo.as_ref(), &mine, &lv, now),
                "still": kept_qs.as_array().unwrap().iter().map(|qq| Matters::_still(qq, &ps, repo.as_ref(), &mine, &lv)).collect::<Vec<_>>()}),
        });
    }
    put("stand", json!(stood));
    put("remembered", m.remembered(&t, &rem, Some(now)).unwrap());
    put("model", m.model(&t).unwrap());
    let mut folders = Map::new();
    folders.insert(e.ws.clone(), json!("garden"));
    folders.insert(format!("{}/", e.ws), json!("twice"));
    put("rules", json!(rem.rules(Some(&folders))));
    let repos = &ids["repos"];
    put(
        "skills",
        json!(rem.skills(&[s(&repos["app"]), s(&repos["lib"])])),
    );
    put(
        "memory_dirs",
        json!(
            rem.memory_dirs()
                .into_iter()
                .map(|(a, b)| json!([a, b]))
                .collect::<Vec<_>>()
        ),
    );
    let fronts = [
        format!("{}/CLAUDE.md", e.claude),
        format!("{}/AGENTS.md", e.codex),
        format!("{}/skills/git-home/SKILL.md", e.claude),
        format!("{}/none.md", e.home),
    ];
    put(
        "front",
        json!(
            fronts
                .iter()
                .map(|p| {
                    let (a, b) = Remembered::front(p, 4000);
                    json!([a, b])
                })
                .collect::<Vec<_>>()
        ),
    );
    put(
        "tools_used",
        json!(sturnus_matters::tools_used(&book, now - 30.0 * 86400.0).unwrap()),
    );
    let mut repo = Map::new();
    for (name, p) in repos.as_object().unwrap() {
        repo.insert(name.clone(), m.repo.of(&s(p), Some(now), true));
    }
    put("repo", Value::Object(repo));
    let (a_repo, tool_repo) = (s(&repos["app"]), s(&repos["tool"]));
    let since = |a, b, c| {
        let (x, y, z) = m.repo.since(&a_repo, a, b, c);
        json!([x, y, z])
    };
    put(
        "repo since",
        json!([
            since(0, now as i64 + 100, 40),
            since(now as i64 - 2 * 86400, now as i64, 1)
        ]),
    );
    put(
        "repo release",
        json!([
            m.repo.release(&a_repo, "v1.0"),
            m.repo.release(&tool_repo, "v0.1")
        ]),
    );
    put(
        "repo tags",
        json!(
            repos
                .as_object()
                .unwrap()
                .values()
                .map(|p| json!(m.repo.tags(&s(p), 6, None)))
                .collect::<Vec<_>>()
        ),
    );
    put(
        "roots",
        json!(
            strs(&i["roots"])
                .iter()
                .map(|p| opt(roots.of(p)))
                .collect::<Vec<_>>()
        ),
    );
    put(
        "in_text",
        json!(
            i["in_text"]
                .as_array()
                .unwrap()
                .iter()
                .map(|x| json!(roots.in_text(&s(&x[0]), &s(&x[1]))))
                .collect::<Vec<_>>()
        ),
    );
    let visible: std::collections::HashSet<String> = rows
        .iter()
        .filter(|(_, r)| !sturnus_base::py::truthy(&r["hidden"]))
        .map(|(k, _)| k.clone())
        .collect();
    put(
        "judge_read",
        json!(
            i["judge"]
                .as_array()
                .unwrap()
                .iter()
                .map(|x| m.judge_read(
                    &s(&x[0]),
                    &visible,
                    if x[1] == true { Some(&pages) } else { None },
                    x[2].as_str()
                ))
                .collect::<Vec<_>>()
        ),
    );
    let src = vec![
        json!({"id": "S1", "kind": "turn"}),
        json!({"id": "S2", "kind": "task"}),
        json!({"id": "S3", "kind": "day"}),
    ];
    let answer = |r: &str, material: Option<&str>| match m.answer_read(r, &src, material) {
        Ok((a, b, c)) => json!([a, b, c]),
        Err(e) => json!(format!("ValueError: {e}")),
    };
    let work = |r: &str, material: Option<&str>| match m.work_read(
        r,
        &src,
        "the words 的",
        &app,
        Some(&visible),
        material,
    ) {
        Ok((a, b, c, d)) => json!([a, b, c, d]),
        Err(e) => json!(format!("ValueError: {e}")),
    };
    put(
        "answer_read",
        json!(
            i["answer"]
                .as_array()
                .unwrap()
                .iter()
                .map(|x| answer(&s(&x[0]), x[1].as_str()))
                .collect::<Vec<_>>()
        ),
    );
    let mut works: Vec<Value> = i["answer"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| work(&s(&x[0]), x[1].as_str()))
        .collect();
    works.extend(
        i["next_of"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| work(&dumps(&json!({"answer": "x", "next": x[0]}), true), None)),
    );
    put("work_read", json!(works));
    put(
        "blocks_read",
        json!(
            i["blocks"]
                .as_array()
                .unwrap()
                .iter()
                .map(|x| json!(Matters::blocks_read(&x[0], &set_of(&x[1]), x[2].as_str())))
                .collect::<Vec<_>>()
        ),
    );
    put(
        "next_of",
        json!(
            i["next_of"]
                .as_array()
                .unwrap()
                .iter()
                .map(|x| {
                    let ids = if x[3].is_null() {
                        None
                    } else {
                        Some(set_of(&x[3]))
                    };
                    m.next_of(&x[0], &s(&x[1]), &s(&x[2]), ids.as_ref())
                })
                .collect::<Vec<_>>()
        ),
    );
    put(
        "next_read",
        json!(
            i["next_read"]
                .as_array()
                .unwrap()
                .iter()
                .map(|r| opt(m.next_read(r)))
                .collect::<Vec<_>>()
        ),
    );
    put(
        "went_read",
        json!(
            i["went_read"]
                .as_array()
                .unwrap()
                .iter()
                .map(|r| m.went_read(r))
                .collect::<Vec<_>>()
        ),
    );
    put(
        "looked_read",
        json!(
            i["looked_read"]
                .as_array()
                .unwrap()
                .iter()
                .map(|r| opt(Matters::looked_read(r)))
                .collect::<Vec<_>>()
        ),
    );
    put(
        "json",
        json!(
            i["json"]
                .as_array()
                .unwrap()
                .iter()
                .map(|x| opt(Matters::_json(&s(&x[0]), x[1].as_u64().unwrap() as usize)))
                .collect::<Vec<_>>()
        ),
    );
    put(
        "team_of",
        json!(
            i["team_of"]
                .as_array()
                .unwrap()
                .iter()
                .map(|x| Value::Object(Matters::_team_of(x)))
                .collect::<Vec<_>>()
        ),
    );
    put(
        "plain",
        json!(
            i["plain"]
                .as_array()
                .unwrap()
                .iter()
                .map(|x| json!(Matters::_plain(&x[0], x[1].as_u64().unwrap() as usize)))
                .collect::<Vec<_>>()
        ),
    );
    put(
        "work_st",
        json!(
            i["work_st"]
                .as_array()
                .unwrap()
                .iter()
                .map(|x| {
                    let o = |v: &Value| if v.is_null() { None } else { Some(v.clone()) };
                    json!(Matters::work_st(
                        &x[0],
                        o(&x[1]).as_ref(),
                        o(&x[2]).as_ref()
                    ))
                })
                .collect::<Vec<_>>()
        ),
    );
    put(
        "became",
        json!(
            i["became"]
                .as_array()
                .unwrap()
                .iter()
                .map(|x| {
                    let ws = x[1].as_array().unwrap();
                    opt(Matters::became(&x[0], ws).map(|k| ws[k].clone()))
                })
                .collect::<Vec<_>>()
        ),
    );
    put(
        "page_name",
        json!(
            i["page_name"]
                .as_array()
                .unwrap()
                .iter()
                .map(|x| opt(Matters::page_name(x)))
                .collect::<Vec<_>>()
        ),
    );
    put(
        "name_key",
        json!(
            strs(&i["name_key"])
                .iter()
                .map(|x| Matters::_name_key(x))
                .collect::<Vec<_>>()
        ),
    );
    put(
        "web_address",
        json!(
            i["web_address"]
                .as_array()
                .unwrap()
                .iter()
                .map(|x| opt(Matters::web_address(x)))
                .collect::<Vec<_>>()
        ),
    );
    put(
        "terms_of",
        json!(
            strs(&i["terms_of"])
                .iter()
                .map(|x| sturnus_matters::terms_of(x, 6))
                .collect::<Vec<_>>()
        ),
    );
    put(
        "team_asked",
        json!(
            strs(&i["team_asked"])
                .iter()
                .map(|x| {
                    let (a, b) = sturnus_matters::team_asked(x);
                    json!([a, b])
                })
                .collect::<Vec<_>>()
        ),
    );
    put(
        "card_leads",
        json!(
            strs(&i["card_leads"])
                .iter()
                .map(|x| sturnus_matters::card_leads(x))
                .collect::<Vec<_>>()
        ),
    );
    put(
        "look_asked",
        json!(
            strs(&i["look_asked"])
                .iter()
                .map(|x| sturnus_matters::look_asked(x))
                .collect::<Vec<_>>()
        ),
    );
    put(
        "fp",
        json!(
            strs(&i["fp"])
                .iter()
                .map(|x| sturnus_matters::fp(x))
                .collect::<Vec<_>>()
        ),
    );
    put(
        "clip",
        json!(
            i["clip"]
                .as_array()
                .unwrap()
                .iter()
                .map(|x| sturnus_matters::clip(&s(&x[0]), x[1].as_u64().unwrap() as usize))
                .collect::<Vec<_>>()
        ),
    );
    put(
        "day_start",
        json!(
            i["day_start"]
                .as_array()
                .unwrap()
                .iter()
                .map(|x| sturnus_matters::day_start(x.as_f64().unwrap()))
                .collect::<Vec<_>>()
        ),
    );
    put("texts", texts());
    out
}

/// The texts models read and the module's own tables and limits, as the Python has them.
fn texts() -> Value {
    use sturnus_matters::{bot, prompts, py::format, words};
    let mut card_words = Map::new();
    for (c, ws) in words::CARD_WORDS {
        card_words.insert(c.to_string(), json!(ws));
    }
    let mut card_of = Map::new();
    for (w, (c, sp)) in words::CARD_OF.iter() {
        card_of.insert(w.to_string(), json!([c, sp]));
    }
    let mut cards = Map::new();
    for (c, m) in words::CARDS {
        cards.insert(c.to_string(), json!(m));
    }
    let mut spans = Map::new();
    for (w, sp) in words::CARD_SPANS {
        spans.insert(w.to_string(), json!(sp));
    }
    let mut noise: Vec<&str> = words::ASK_NOISE.split_whitespace().collect();
    noise.sort();
    let lookups: Vec<Value> = bot::LOOKUPS
        .iter()
        .map(|l| json!([l.name, l.what, l.takes, l.needs]))
        .collect();
    json!({"JUDGE": prompts::JUDGE, "ANSWER": prompts::ANSWER, "WORK": prompts::WORK, "TEAM_HINT": prompts::TEAM_HINT, "SCHEMA": prompts::SCHEMA,
        "WORK formatted": format(prompts::WORK, &[("text", "the words {x}"), ("hint", prompts::TEAM_HINT), ("matters", "m-1 | app"), ("material", "[S1] a")]),
        "ANSWER formatted": format(prompts::ANSWER, &[("q", "a question"), ("material", "[S1] a")]),
        "PROMPT": bot::PROMPT, "prompt": [bot::prompt("the words {text}", ""), bot::prompt("w", "- <<<x>>> -> kept as an idea")], "STEPS": bot::STEPS,
        "LOOKUPS": lookups, "CONCEPTS": sturnus_matters::CONCEPTS, "TIES": sturnus_matters::TIES, "CARD_WORDS": card_words, "CARD_SPANS": spans, "CARD_OF": card_of,
        "ASK_WORDS": *words::ASK_WORDS, "CARDS": cards, "MATTER_CARDS": words::MATTER_CARDS, "ASK_NOISE": noise, "CJK_NOISE": *words::CJK_NOISE,
        "patterns": [words::CARD_VERB, words::CARD_HERE, words::CARD_SEE, sturnus_matters::PATH_END],
        "limits": [sturnus_matters::IDEA_MAX, sturnus_matters::READ_MAX, sturnus_matters::NOTE_MAX, sturnus_matters::FOUND_MAX, sturnus_matters::BLOCK_MAX,
                   sturnus_matters::PAGE_NAME_MAX, sturnus_matters::PAGES_MAX, sturnus_matters::DAY_AT, sturnus_matters::ACTIVE as i64, sturnus_matters::TEAM_N,
                   sturnus_matters::NEXT_DO, sturnus_matters::NEXT_STATES, sturnus_matters::COUNTED, sturnus_matters::STAGES]})
}

/// The Python's work(): the same row of changes, what each returned, and the tables after them.
fn work(e: &Env, db: &str, claude: &str) -> Map<String, Value> {
    let (now, ids) = (e.now(), e.ids());
    let (app, lib, tool) = (e.mid("app"), e.mid("lib"), e.mid("tool"));
    let (k, a, n, i) = (
        strs(&ids["k"]),
        strs(&ids["asks"]),
        strs(&ids["notes"]),
        strs(&ids["ideas"]),
    );
    let (hand, gone, portal) = (s(&ids["hand"]), s(&ids["gone"]), s(&ids["portal"]));
    let (book, _, m) = e.matters(db);
    let rem = Remembered::new(Some(claude), Some(&e.codex));
    m.index(false, Some(now), false, false).unwrap();
    let n_of = |kid: &str, text: &str| {
        book.read(|c| {
            Ok(sturnus_store::py::one(
                c,
                "SELECT n FROM said WHERE kept = ? AND text = ?",
                [kid, text],
            )?
            .unwrap()["n"]
                .as_i64()
                .unwrap())
        })
        .unwrap()
    };
    let set =
        |mid: &str,
         title: Option<&str>,
         hidden: Option<bool>,
         into: Option<&str>,
         before: Option<&str>| json!(m.set(mid, title, hidden, into, before).unwrap());
    let ps = |mid: &str,
              url: &str,
              name: Value,
              was: Option<Value>,
              by: &str,
              at: Option<f64>,
              ask: bool| {
        json!(
            m.product_set(mid, &json!(url), &name, was.as_ref(), by, at, ask)
                .unwrap()
        )
    };
    let enc = Remembered::enc(&e.ws);
    let mut did = vec![
        set(&app, Some("  Renamed   改名 "), None, None, None),
        set(&lib, None, None, Some(&app), None),
        set(&app, None, None, Some(&lib), None),
        set(&tool, None, None, None, Some(&hand)),
        set(&lib, None, None, Some(""), None),
        set("m-none", Some("x"), None, None, None),
        set(&gone, None, Some(false), None, None),
        set(&portal, None, None, Some(&hand), None),
    ];
    did.push(json!(
        m.r#move(&k[0], 1, n_of(&k[0], "fix the helper too"), &tool)
            .unwrap()
    ));
    did.push(json!(
        m.r#move(&k[0], 1, n_of(&k[0], "and what did that change"), "")
            .unwrap()
    ));
    did.push(json!(m.r#move(&k[1], 1, 1, "m-none").unwrap()));
    did.push(opt(m
        .idea_add("a new idea 新", &lib, "named", Some(now + 2.0))
        .unwrap()));
    did.push(opt(m
        .idea_add(
            "of a matter that is none",
            "m-none",
            "named",
            Some(now + 3.0),
        )
        .unwrap()));
    did.push(json!(m.idea_set(&i[0], None, Some(&lib), None).unwrap()));
    did.push(json!(m.idea_set(&i[1], None, None, Some("a use")).unwrap()));
    did.push(json!(
        m.idea_set(&i[3], None, Some("m-none"), None).unwrap()
    ));
    did.push(json!(
        m.idea_set("i-none", Some("open"), None, None).unwrap()
    ));
    did.push(ps(
        &app,
        "http://127.0.0.1:8791/",
        json!("控制台"),
        None,
        "",
        Some(now + 3.0),
        false,
    ));
    did.push(ps(
        &app,
        "http://127.0.0.1:22090",
        json!("FlexProxy"),
        None,
        "",
        Some(now + 4.0),
        false,
    ));
    did.push(ps(
        &app,
        "http://127.0.0.1:5173/",
        json!("dev"),
        None,
        "agent-2",
        Some(now + 5.0),
        true,
    ));
    did.push(ps(
        &app,
        "http://127.0.0.1:5174/",
        json!("dev 2"),
        Some(json!("dev")),
        "",
        Some(now + 6.0),
        false,
    ));
    did.push(ps(
        &app,
        "http://127.0.0.1:8791/",
        json!("控制台"),
        None,
        "agent-1",
        Some(now + 7.0),
        false,
    ));
    did.push(ps(
        &app,
        "http://127.0.0.1:9999/",
        json!("控制台"),
        None,
        "agent-1",
        Some(now + 8.0),
        false,
    ));
    did.push(json!(m.product_ok(&app, &json!("DOCS")).unwrap()));
    did.push(ps(
        &app,
        "",
        json!("docs"),
        None,
        "",
        Some(now + 9.0),
        false,
    ));
    did.push(ps(
        &app,
        "",
        json!(""),
        Some(json!("gone")),
        "",
        None,
        false,
    ));
    did.push(ps(
        &hand,
        "http://127.0.0.1:9000",
        json!("Room"),
        None,
        "a",
        Some(now + 10.0),
        false,
    ));
    did.push(json!(m.note_set(&app, &json!(n[1]), "dropped").unwrap()));
    did.push(json!(m.note_set(&app, &json!(n[2]), "open").unwrap()));
    did.push(json!(m.note_set(&app, &json!(n[3]), "dropped").unwrap()));
    let (mid, _, text) = m.notes_take(&app, &json!([n[0], n[1], n[2]])).unwrap();
    did.push(json!([mid, text]));
    did.push(json!(m.notes_went(&[n[0].clone()], "task").unwrap()));
    did.push(json!(m.notes_went(&[n[2].clone()], "open").unwrap()));
    did.push(json!(
        m.ask_set(
            &a[4],
            "sent",
            Some(&app),
            None,
            None,
            sturnus_matters::ASK_FROM,
            None,
            None,
            None
        )
        .unwrap()
    ));
    did.push(json!(m.ask_claim(&a[5]).unwrap()));
    did.push(json!(
        m.ask_set(
            &a[5],
            "dropped",
            None,
            None,
            None,
            &["judged"],
            Some("say"),
            None,
            None
        )
        .unwrap()
    ));
    did.push(
        m.ask_went(
            &a[4],
            &json!({"kept": k[0], "session": "S", "how": "start"}),
            Some(now + 11.0),
        )
        .unwrap(),
    );
    did.push(opt(m.next_take(&a[9], Some(now + 12.0)).unwrap()));
    did.push(opt(m.next_take(&a[9], Some(now + 13.0)).unwrap()));
    let nx = m
        .next_read(&json!(dumps(
            &json!({"do": "start", "state": "open"}),
            true
        )))
        .unwrap();
    did.push(json!(
        m.next_set(
            &a[9],
            &nx,
            &json!({"state": "done", "kept": k[0], "at": now + 12.0})
        )
        .unwrap()
    ));
    did.push(opt(m.next_take(&a[13], Some(now + 1000.0)).unwrap()));
    did.push(json!(m.forget(&a[2]).unwrap()));
    did.push(json!(m.forget(&a[2]).unwrap()));
    did.push(json!(
        m.synced(&app, &json!(now + 8.0), Some(now + 9.0)).unwrap()
    ));
    did.push(json!(
        m.synced(&app, &json!("odd"), Some(now + 7.0)).unwrap()
    ));
    did.push(json!(
        rem.rule_set(&format!("f:{enc}/the-app.md"), &json!(false))
            .unwrap()
    ));
    did.push(json!(
        rem.rule_set(&format!("f:{enc}/aside.md.off"), &json!(true))
            .unwrap()
    ));
    m.settle().unwrap();
    m.index(false, Some(now + 20.0), false, false).unwrap();
    let mem = format!("{claude}/projects/{enc}/memory");
    let mut memory: Vec<String> = std::fs::read_dir(&mem)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    memory.sort();
    let text_of = |p: &str| String::from_utf8_lossy(&std::fs::read(p).unwrap()).into_owned();
    let mut out = Map::new();
    for (key, v) in [
        ("did", json!(did)),
        (
            "matters",
            q(
                &book,
                "SELECT id, kind, key, title, titled, pos, made, into_, hidden IS NOT NULL hidden FROM matters ORDER BY id",
            ),
        ),
        ("went", q(&book, "SELECT * FROM went ORDER BY kept, seg, n")),
        (
            "ideas",
            q(
                &book,
                "SELECT id, text, at, matter, how, state, used, closed IS NOT NULL closed FROM ideas ORDER BY id",
            ),
        ),
        (
            "asks",
            q(
                &book,
                "SELECT id, text, at, kind, matter, why, state, final, answer, sources, done IS NOT NULL done, blocks, next, went, found, looked FROM asks ORDER BY id",
            ),
        ),
        (
            "pages",
            q(&book, "SELECT * FROM pages ORDER BY matter, name"),
        ),
        (
            "notes",
            q(
                &book,
                "SELECT id, matter, url, x, y, w, h, text, at, state, done IS NOT NULL done FROM notes ORDER BY id",
            ),
        ),
        (
            "meta",
            q(
                &book,
                "SELECT key, value FROM meta WHERE key LIKE 'sync:%' ORDER BY key",
            ),
        ),
        ("memory", json!(memory)),
        ("index", json!(text_of(&format!("{mem}/MEMORY.md")))),
        ("aside", json!(text_of(&format!("{mem}/.aside.json")))),
    ] {
        out.insert(key.to_string(), v);
    }
    out
}

/// Each part of the Python's output against the Rust's, as the JSON the Python writes: every difference, named.
fn compare(what: &str, py: &Value, rs: &Map<String, Value>) -> Vec<String> {
    let mut bad = Vec::new();
    for (k, p) in py.as_object().unwrap() {
        let (a, b) = (
            dumps(p, false),
            rs.get(k)
                .map_or("(missing)".to_string(), |r| dumps(r, false)),
        );
        if a != b {
            let at = a.chars().zip(b.chars()).take_while(|(x, y)| x == y).count();
            let around = |s: &str| {
                s.chars()
                    .skip(at.saturating_sub(120))
                    .take(360)
                    .collect::<String>()
            };
            bad.push(format!(
                "{what} {k}: the two differ at character {at}\n  python: …{}…\n  rust:   …{}…",
                around(&a),
                around(&b)
            ));
        }
    }
    for k in rs.keys().filter(|k| py.get(k.as_str()).is_none()) {
        bad.push(format!("{what} {k}: the Rust gives it, the Python not"));
    }
    bad
}

#[test]
fn the_record_of_matters_is_read_and_changed_alike_by_both_programs() {
    let dir = tempfile::Builder::new()
        .prefix("sturnus-matters-cross-")
        .tempdir()
        .unwrap();
    let root = std::fs::canonicalize(dir.path())
        .unwrap()
        .to_string_lossy()
        .into_owned();
    let home = format!("{root}/home");
    std::fs::create_dir_all(&home).unwrap();
    // SAFETY: this binary has this one test; nothing else of the process runs meanwhile.
    unsafe {
        std::env::set_var("HOME", &home);
        std::env::set_var("GIT_CONFIG_GLOBAL", "/dev/null");
        std::env::set_var("GIT_CONFIG_NOSYSTEM", "1");
    }
    sturnus_matters::set_temp(&["/nowhere-tmp/", &format!("{home}/scratch/")]);
    sturnus_matters::set_walk_rest(0.0);
    python(&root, &["make", &root]);
    let inputs = loads(&std::fs::read_to_string(format!("{root}/inputs.json")).unwrap()).unwrap();
    let e = Env {
        root: root.clone(),
        home: home.clone(),
        ws: format!("{home}/Projects/garden/workspace"),
        claude: format!("{home}/.claude"),
        codex: format!("{home}/.codex"),
        inputs,
    };
    for name in ["py", "rs", "pyw", "rsw"] {
        std::fs::copy(format!("{home}/sessions.db"), format!("{root}/{name}.db")).unwrap();
    }
    for name in ["pyw", "rsw"] {
        assert!(
            Command::new("cp")
                .args(["-R", &e.claude, &format!("{root}/{name}-claude")])
                .status()
                .unwrap()
                .success()
        );
    }
    python(
        &root,
        &[
            "read",
            &root,
            &format!("{root}/py.db"),
            &format!("{root}/py.json"),
        ],
    );
    let raw = std::fs::read_to_string(format!("{root}/py.json")).unwrap();
    let mut py = loads(&raw).unwrap();
    // (the one place the two differ on purpose: a half character in a model's reply. The Python keeps it in judge_read's
    // why, and would fail when that is written to the record; the Rust leaves it out as it reads the reply. Checked
    // here as that: the Python's own JSON holds it, and the Rust gives what the Python gives with it left out)
    let half = e.inputs["judge"]
        .as_array()
        .unwrap()
        .iter()
        .position(|x| s(&x[0]).contains("\\ud800"))
        .unwrap();
    assert!(raw.contains(r#""why": "half \ud800 a char""#));
    py["judge_read"][half]["why"] = json!("half a char");
    // (and a second one: a question about a project that has no tasks is given none. The Python gives it those of
    // every other project. Checked as that: what the Python gives, without them)
    let mut others = 0;
    let asked = e.inputs["material"].as_array().unwrap().iter();
    for (x, got) in asked.zip(py["material"].as_array_mut().unwrap()) {
        let src = got[1].as_array().unwrap();
        let first = src.iter().position(|t| t["kind"] == "task");
        if let Some(n) = first
            && x[2] != ""
            && src[n..].iter().all(|t| t["matter"] != x[2])
        {
            let txt = s(&got[0]);
            let end = txt.find(&format!("[S{}] task · ", n + 1)).unwrap();
            got[0] = json!(txt[..end].trim_end());
            got[1].as_array_mut().unwrap().truncate(n);
            others += 1;
        }
    }
    assert!(others > 0);
    let rs = read(&e, &format!("{}/rs.db", e.root));
    let mut bad = compare("read", &py, &rs);
    python(
        &root,
        &[
            "work",
            &root,
            &format!("{root}/pyw.db"),
            &format!("{root}/pyw.json"),
            &format!("{root}/pyw-claude"),
        ],
    );
    let pyw = loads(&std::fs::read_to_string(format!("{root}/pyw.json")).unwrap()).unwrap();
    let rsw = work(&e, &format!("{root}/rsw.db"), &format!("{root}/rsw-claude"));
    bad.extend(compare("work", &pyw, &rsw));
    assert!(py.as_object().unwrap().len() >= 60 && pyw.as_object().unwrap().len() == 11);
    assert!(
        bad.is_empty(),
        "{} of the reads differ:\n\n{}",
        bad.len(),
        bad.join("\n\n")
    );
}
