//! The summaries' part against the Python: the same made-up sessions, conversation files, settings and tasks, and the
//! same canned answers of a model and of a service at an address, given to both; the prompts asked, every result and
//! every file each class leaves compared as JSON text, byte for byte. (The Python's `ask_model`, `http_json`, amail's
//! tasks, the clock and the ids are put in their places by functions of the test's: no model, no agent and no
//! address outside the process is reached.)

mod p17;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use sturnus_base::{Lang, py, with_lang};
use sturnus_deck::api::{self, Done, Sessions as _, Sums as _};
use sturnus_deck::config::Config;
use sturnus_deck::summaries::{Cuts, Digests, Hub, With};
use sturnus_deck::web::Reply;
use sturnus_store::Book;

use p17::stand::{Canned, Desk, Mind, Net, Queue, Store, Tasks, env_of, fresh, obj, world};

// ---------- the Rust side ----------

struct Side {
    root: PathBuf,
    clock: Arc<Mutex<f64>>,
    model: Arc<Canned>,
    desk: Arc<Desk>,
    store: Arc<Store>,
    net: Arc<Net>,
    queue: Arc<Queue>,
    tasks: Arc<Tasks>,
    cfg: Arc<Config>,
    hub: Arc<Hub>,
    cuts: Cuts,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn raised(e: &anyhow::Error) -> Value {
    json!({"raised": sturnus_store::py::described(e)})
}

fn done(d: Done) -> Value {
    match d.1 {
        Reply::Msg(m) => json!([d.0, m]),
        Reply::Data(o) => json!([d.0, o]),
    }
}

impl Side {
    fn new(root: &Path) -> Side {
        let clock = Arc::new(Mutex::new(0.0));
        let (model, desk, store, net) = (
            Canned::new(),
            Desk::new(),
            Arc::new(Store::default()),
            Arc::new(Net::default()),
        );
        let queue = Arc::new(Queue(Mutex::default()));
        let tasks = Arc::new(Tasks {
            scopes: Mutex::default(),
            tidied: Mutex::default(),
        });
        let cfg = Arc::new(Config::load_at(&root.join("conf/config.json")));
        let hub = Self::hub(
            root, &clock, &model, &desk, &store, &net, &cfg, &queue, &tasks,
        );
        Side {
            root: root.to_path_buf(),
            clock,
            model,
            desk,
            store,
            net,
            queue,
            tasks,
            cfg,
            hub,
            cuts: Cuts::new(),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn hub(
        root: &Path,
        clock: &Arc<Mutex<f64>>,
        model: &Arc<Canned>,
        desk: &Arc<Desk>,
        store: &Arc<Store>,
        net: &Arc<Net>,
        cfg: &Arc<Config>,
        queue: &Arc<Queue>,
        tasks: &Arc<Tasks>,
    ) -> Arc<Hub> {
        *lock(&model.cfg) = Some(cfg.clone());
        let book = Arc::new(Book::new(Some(&root.join("rec.db"))).unwrap());
        let hub = Hub::new(With {
            cfg: cfg.clone(),
            model: model.clone(),
            book,
            sessions: desk.clone(),
            world: world(root, clock.clone(), store.clone(), net.clone()),
        })
        .unwrap();
        hub.mind.set(Some(Arc::new(Mind(desk.clone()))));
        hub.queue.set(Some(queue.clone()));
        hub.tasks.set(Some(tasks.clone()));
        Arc::new(hub)
    }

    fn renew(&mut self) {
        self.cfg = Arc::new(Config::load_at(&self.root.join("conf/config.json")));
        self.hub = Self::hub(
            &self.root,
            &self.clock,
            &self.model,
            &self.desk,
            &self.store,
            &self.net,
            &self.cfg,
            &self.queue,
            &self.tasks,
        );
    }

    fn run(&mut self, plan: &[Value]) -> Vec<Value> {
        let mut out = Vec::new();
        for st in plan {
            let lang = if st.get("lang") == Some(&json!("en")) {
                Lang::En
            } else {
                Lang::Zh
            };
            let r = with_lang(Some(lang), || self.step(st));
            out.push(json!({"r": r, "asked": self.model.taken()}));
        }
        // (what the work_lang action set for the whole process is put back)
        sturnus_base::lang::set_work_lang(Lang::Zh);
        out
    }

    fn step(&mut self, st: &Value) -> Value {
        let s = || obj(st["s"].clone());
        let text = |k: &str| py::py_str(&st[k]);
        let h = self.hub.clone();
        match st["do"].as_str().unwrap() {
            "clock" => *lock(&self.clock) = st["t"].as_f64().unwrap(),
            "answers" => self.model.hand(st["list"].as_array().unwrap()),
            "http" => {
                *lock(&self.net.answers) = st["list"].as_array().unwrap().iter().cloned().collect()
            }
            "tasks" => {
                *lock(&self.store.open) = py::items(&st["open"]).into_iter().map(obj).collect();
                *lock(&self.store.gone) = st
                    .get("gone")
                    .and_then(Value::as_object)
                    .cloned()
                    .unwrap_or_default();
            }
            "write" | "append" => {
                let p = Path::new(st["path"].as_str().unwrap());
                std::fs::create_dir_all(p.parent().unwrap()).unwrap();
                use std::io::Write;
                let mut f = std::fs::OpenOptions::new()
                    .create(true)
                    .write(true)
                    .append(st["do"] == "append")
                    .truncate(st["do"] == "write")
                    .open(p)
                    .unwrap();
                f.write_all(text("text").as_bytes()).unwrap();
                drop(f);
                if let Some(t) = st.get("mtime").and_then(Value::as_f64) {
                    let t = std::time::UNIX_EPOCH + std::time::Duration::from_secs_f64(t);
                    std::fs::File::options()
                        .write(true)
                        .open(p)
                        .unwrap()
                        .set_times(std::fs::FileTimes::new().set_accessed(t).set_modified(t))
                        .unwrap();
                }
            }
            "remove" => std::fs::remove_file(text("path")).unwrap(),
            "new" => self.renew(),
            "deck" => {
                if let Some(all) = st.get("all") {
                    *lock(&self.desk.all) = Arc::new(py::items(all).into_iter().map(obj).collect());
                }
                if let Some(t) = st.get("talk") {
                    *lock(&self.desk.talk) = py::items(t).into_iter().map(obj).collect();
                }
                if let Some(q) = st.get("queue") {
                    *lock(&self.queue.0) = py::items(q).into_iter().map(obj).collect();
                }
                if let Some(state) = st.get("state") {
                    *lock(&self.desk.state) = obj(state.clone());
                }
                if let Some(k) = st.get("known") {
                    *lock(&self.desk.known.0) = obj(k.clone());
                }
                if let Some(sc) = st.get("scopes") {
                    *lock(&self.tasks.scopes) = obj(sc.clone());
                }
            }
            "files" => {
                let mut o = api::Obj::new();
                for n in py::items(&st["names"]) {
                    let n = py::py_str(&n);
                    o.insert(n.clone(), json!(std::fs::read_to_string(&n).ok()));
                }
                return Value::Object(o);
            }
            "sums.due" => {
                return json!(
                    h.sums
                        .due(&s(), &st["cfg"])
                        .map_or(json!(false), |b| json!(b))
                );
            }
            "sums.make" => {
                let s = s();
                h.sums.make(&s, &text("basis"));
                let sid = py::py_str(&s["id"]);
                return json!({"error": h.sums.error(), "busy": h.sums.busy(), "row": h.sums.data().get(&sid)});
            }
            "sums.open_asks" => return json!(h.sums.open_asks(&text("sid"))),
            "sums.ticked" => {
                return json!(h.sums.ticked(&text("sid"), st["since"].as_f64().unwrap()));
            }
            "sums.ask_done" => return done(h.sums.ask_done(&text("aid")).unwrap()),
            "sums.state" => {
                return json!({"data": h.sums.data(), "asks": h.sums.asks(), "decisions": *h.sums.decisions()});
            }
            "reports.due" => return json!(h.reports.due(&s())),
            "reports.last_due" => return json!(h.reports.last_due(&s())),
            "reports.offered" => {
                return match h.reports.offered(&s(), &text("key")) {
                    Ok(v) => json!(v),
                    Err(e) => raised(&e),
                };
            }
            "reports.make" => {
                let s = s();
                let decisions: Vec<api::Obj> =
                    py::items(&st["decisions"]).into_iter().map(obj).collect();
                let story = st
                    .get("story")
                    .filter(|x| !x.is_null())
                    .map(|x| obj(x.clone()));
                let scope = st
                    .get("scope")
                    .filter(|x| py::truthy(x))
                    .map(|x| (py::py_str(&x[0]), py::py_str(&x[1])));
                let ret = match h.reports.make(&s, &decisions, story.as_ref(), scope) {
                    Ok(()) => Value::Null,
                    Err(e) => raised(&e),
                };
                let reports: &dyn api::Reports = h.reports.as_ref();
                let mut asked = reports.asked();
                asked.sort();
                return json!({
                    "ret": ret, "error": h.reports.error(), "busy": reports.busy(),
                    "row": reports.get(&py::py_str(&s["id"])), "asked": asked,
                });
            }
            "reports.ask" => h.reports.ask(&text("sid")),
            "ops" => return json!(std::mem::take(&mut *lock(&self.store.ops))),
            "cuts" => {
                return match self.cuts.of(&text("path")) {
                    Ok(segs) => json!(segs.iter().map(|g| g.to_value()).collect::<Vec<_>>()),
                    Err(e) => json!({"raised": e.to_string()}),
                };
            }
            "stories.todo" => {
                return match h.stories.todo(&s()) {
                    Ok(None) => Value::Null,
                    Ok(Some((segs, i))) => {
                        json!([segs.iter().map(|g| g.to_value()).collect::<Vec<_>>(), i])
                    }
                    Err(e) => raised(&e),
                };
            }
            "stories.due" => {
                return match h.stories.due(&s()) {
                    Ok(b) => json!(b),
                    Err(e) => raised(&e),
                };
            }
            "stories.make" => {
                let s = s();
                let ret = match h.stories.make(&s) {
                    Ok(()) => Value::Null,
                    Err(e) => raised(&e),
                };
                let stories: &dyn api::Stories = h.stories.as_ref();
                let mut asked = stories.asked();
                asked.sort();
                return json!({
                    "ret": ret, "error": h.stories.error(), "busy": stories.busy(),
                    "row": stories.get(&py::py_str(&s["id"])), "asked": asked,
                });
            }
            "stories.view" => return json!(h.stories.view(&text("sid"))),
            "stories.latest" => return json!(h.stories.latest(st["n"].as_u64().unwrap() as usize)),
            "stories.ask" => h.stories.ask(&text("sid")),
            "digests.sessions" => {
                let all: Vec<api::Obj> = py::items(&st["sessions"]).into_iter().map(obj).collect();
                return json!(Digests::sessions(&text("wkey"), &all));
            }
            "digests.basis" => {
                let ss: Vec<api::Obj> = py::items(&st["ss"]).into_iter().map(obj).collect();
                return json!(Digests::basis(&ss));
            }
            "digests.want" => h.digests.want(&text("wkey")),
            "digests.due" => {
                let ss: Vec<api::Obj> = py::items(&st["ss"]).into_iter().map(obj).collect();
                return json!(h.digests.due(&text("wkey"), &ss));
            }
            "digests.make" => {
                let ss: Vec<api::Obj> = py::items(&st["ss"]).into_iter().map(obj).collect();
                let known = st["known"].clone();
                let pname = |s: &api::Obj| {
                    let p = py::py_str(s.get("project").unwrap_or(&Value::Null));
                    py::get(py::get(&known, &p), "name").clone()
                };
                let w = obj(st["w"].clone());
                h.digests.make(&w, &ss, &pname);
                let k = py::py_str(&w["key"]);
                let d: &dyn api::Digests = h.digests.as_ref();
                return json!({
                    "error": d.errors().get(&k), "busy": d.busy(), "next": h.digests.next_of(&k),
                    "row": h.digests.data().get(&k),
                });
            }
            "digests.view" => return json!(api::Digests::view(h.digests.as_ref())),
            "assist" => return done(h.assist(&text("q"), &st["history"]).unwrap()),
            "recommend" => {
                return done(
                    h.recommend(&text("text"), &text("group"), &text("project"))
                        .unwrap(),
                );
            }
            "act" => {
                return match h.act(&text("what"), &obj(st["body"].clone())) {
                    Ok(d) => done(d),
                    Err(e) => raised(&e),
                };
            }
            "model_from" => {
                return match h.model_from(&obj(st["b"].clone())) {
                    Ok((role, m, key)) => json!([role, m, key]),
                    Err(e) => raised(&e),
                };
            }
            "models_view" => return json!(h.models_view()),
            "voice_view" => return json!(h.voice_view()),
            "review_cfg" => return json!(h.review_cfg()),
            "report" => {
                let s = s();
                let ret = match h.report(&s) {
                    Ok(()) => Value::Null,
                    Err(e) => raised(&e),
                };
                return json!({"ret": ret, "row": api::Reports::get(h.reports.as_ref(), &py::py_str(&s["id"]))});
            }
            "cfg" => return self.cfg.all(),
            "state" => return Value::Object((*self.desk.state()).clone()),
            "transcribe" => {
                let audio = hex(&text("audio"));
                return match h.voice.transcribe(
                    &audio,
                    &text("ctype"),
                    &obj(st["v"].clone()),
                    &text("key"),
                ) {
                    Ok(v) => v,
                    Err(e) => raised(&e),
                };
            }
            "voice_models" => {
                return match h.voice.voice_models(&obj(st["v"].clone()), &text("key")) {
                    Ok(v) => json!(v),
                    Err(e) => raised(&e),
                };
            }
            "voice_bases" => {
                let (typed, bases) = h.voice.voice_bases(&obj(st["v"].clone()));
                return json!([typed, bases]);
            }
            "voice_base" => {
                if py::truthy(&st["clear"]) {
                    h.voice.base_clear();
                }
                for (k, v) in st
                    .get("set")
                    .and_then(Value::as_object)
                    .cloned()
                    .unwrap_or_default()
                {
                    h.voice.base_set(&k, v.as_str());
                }
                return Value::Object(h.voice.base_all());
            }
            "multipart" => {
                let fields: Vec<(String, String)> = py::items(&st["fields"])
                    .iter()
                    .map(|f| (py::py_str(&f[0]), py::py_str(&f[1])))
                    .collect();
                let fields: Vec<(&str, &str)> = fields
                    .iter()
                    .map(|(a, b)| (a.as_str(), b.as_str()))
                    .collect();
                let (body, ct) = sturnus_deck::summaries::voice::multipart(
                    &fields,
                    &hex(&text("audio")),
                    &text("ctype"),
                    &"ab".repeat(12),
                );
                return json!([body.iter().map(|b| char::from(*b)).collect::<String>(), ct]);
            }
            "calls" => {
                let calls = std::mem::take(&mut *lock(&self.net.calls));
                let slept = std::mem::take(&mut *lock(&self.net.slept));
                return json!({"calls": calls, "slept": slept});
            }
            "voice_key" => return json!(h.voice.voice_key(&text("p"))),
            "own_names" => {
                for a in py::items(&st["add"]) {
                    let t = |i: usize| py::py_str(&a[i]);
                    h.book.add(&t(0), &t(1), &t(2), None, "", None).unwrap();
                }
                for sp in py::items(&st["spaces"]) {
                    let paths: Vec<String> = py::items(&sp[1]).iter().map(py::py_str).collect();
                    h.book
                        .space_add(&py::py_str(&sp[0]), &paths, None, "", None)
                        .unwrap();
                }
                return json!(
                    sturnus_deck::summaries::own_names(&h.book, &py::items(&st["more"])).unwrap()
                );
            }
            other => panic!("no such step: {other}"),
        }
        Value::Null
    }
}

fn hex(s: &str) -> Vec<u8> {
    py::fromhex(s).unwrap()
}

/// The plan run by the Python and by this, each in the same folder made anew; every step's result compared.
fn cross(tag: &str, plan: impl Fn(&Path) -> Vec<Value>) {
    let _one = p17::serial();
    let (_dir, base) = p17::root(tag);
    let root = base.join("w");
    let plan = plan(&root);
    let mut env = env_of(&root);
    env.push(("REC", root.join("rec.db").to_string_lossy().into_owned()));
    env.push(("PATH", "/usr/bin:/bin".into()));
    // the Python's side
    fresh(&root);
    std::fs::write(base.join("plan.json"), py::dumps(&json!(plan), false)).unwrap();
    let py_side = p17::python(
        &base,
        p17::side::SIDE,
        &[&base.join("plan.json").to_string_lossy()],
        &env,
    );
    // this side, on the same folder made anew
    fresh(&root);
    let mut guard = p17::EnvGuard::new();
    for (k, v) in &env {
        guard.set(k, v);
    }
    for k in ["CLAUDE_CONFIG_DIR", "ZELLIJ", "TMUX", "AMAIL_NAME"] {
        guard.unset(k);
    }
    sturnus_transcripts::forget();
    let mut side = Side::new(&root);
    let rust_side = side.run(&plan);
    drop(side);
    p17::same(&plan, &py_side, &rust_side);
}

// ---------- made-up conversations ----------

/// A line of Claude Code's conversation file.
fn cc(who: &str, text: &str, at: &str) -> String {
    let v = match who {
        "user" => {
            json!({"type": "user", "message": {"role": "user", "content": text}, "timestamp": at})
        }
        "assistant" => {
            json!({"type": "assistant", "message": {"role": "assistant", "content": [{"type": "text", "text": text}]}, "timestamp": at})
        }
        "tool" => {
            json!({"type": "assistant", "message": {"role": "assistant", "content": [{"type": "tool_use", "name": "Bash", "input": {"command": text}}]}, "timestamp": at})
        }
        "result" => {
            json!({"type": "user", "message": {"role": "user", "content": [{"type": "tool_result", "content": text}]}, "timestamp": at})
        }
        "mid" => {
            json!({"type": "attachment", "attachment": {"type": "queued_command", "prompt": text}, "timestamp": at})
        }
        "meta" => {
            json!({"type": "user", "isMeta": true, "message": {"role": "user", "content": text}, "timestamp": at})
        }
        _ => unreachable!(),
    };
    format!("{}\n", serde_json::to_string(&v).unwrap())
}

fn conv(lines: &[(&str, &str)], day: u32) -> String {
    lines
        .iter()
        .enumerate()
        .map(|(i, (who, text))| {
            cc(
                who,
                text,
                &format!("2025-12-{day:02}T10:{:02}:{:02}.000Z", i / 60, i % 60),
            )
        })
        .collect()
}

fn write(path: &Path, text: &str, mtime: f64) -> Value {
    json!({"do": "write", "path": path, "text": text, "mtime": mtime})
}

const T0: f64 = 1_764_800_000.0;

// ---------- the plans ----------

#[test]
fn the_summaries_asks_and_decisions_are_the_python_s() {
    cross("sums", |r| {
        let t1 = r.join("t/one.jsonl");
        let cache = |n: &str| r.join("cache").join(n);
        let files = json!({"do": "files", "names": [cache("summaries.json"), cache("asks.json"), cache("decisions.json")]});
        let s1 = json!({"id": "claude:one", "kind": "claude", "name": "work-1", "cwd": "/r/sturnus", "state": "working", "at": T0 - 10.0, "transcript": t1});
        let s1i = {
            let mut s = s1.clone();
            s["state"] = json!("idle");
            s
        };
        let cfg = json!({"summarizer": {"every_working": 90, "every_other": 20}});
        let good = r#"好的，{"title": "发布 sturnus 0.45，然后再看看手机上的页面怎么样", "summary": "在写测试", "status": "waiting_user", "needs_you": "决定版本号用 0.45 还是 1.0", "ask_quote": "版本号用 0.45 还是 1.0？", "resolved": [], "decisions": [{"what": "先发 0.45", "by": "user"}, {"what": "测试用假模型", "by": "agent"}]} 以上"#;
        let mut p = vec![
            json!({"do": "clock", "t": T0}),
            write(
                &t1,
                &conv(
                    &[
                        ("user", "把 0.45 发出去"),
                        ("tool", "cargo test"),
                        ("result", "ok"),
                        ("assistant", "测试都过了。版本号用 0.45 还是 1.0？"),
                    ],
                    1,
                ),
                T0 - 100.0,
            ),
            json!({"do": "new"}),
            json!({"do": "sums.due", "s": s1, "cfg": cfg}),
            json!({"do": "sums.due", "s": {"id": "claude:said", "kind": "claude", "name": "x", "state": "idle", "said": "我在等你决定 ".repeat(30)}, "cfg": cfg}),
            json!({"do": "sums.due", "s": {"id": "claude:gone", "kind": "claude", "name": "g", "state": "gone", "at": T0 - 4000.0, "transcript": t1}, "cfg": cfg}),
            json!({"do": "sums.due", "s": {"id": "claude:none", "kind": "claude", "name": "n", "state": "idle"}, "cfg": cfg}),
            // (a good answer, with text around it: an ask kept, two decisions)
            json!({"do": "answers", "list": [{"say": good}]}),
            json!({"do": "sums.make", "s": s1, "basis": format!("{:.0}", T0 - 100.0)}),
            files.clone(),
            json!({"do": "sums.due", "s": s1, "cfg": cfg}),
            json!({"do": "sums.open_asks", "sid": "claude:one"}),
            // (the person ticks it off; the next summary that names it again is not believed)
            json!({"do": "clock", "t": T0 + 30.0}),
            json!({"do": "sums.ask_done", "aid": "000000000001"}),
            json!({"do": "sums.ask_done", "aid": "000000000001"}),
            json!({"do": "sums.ticked", "sid": "claude:one", "since": 0.0}),
            json!({"do": "answers", "list": [{"say": r#"{"title": "发布", "status": "waiting_user", "needs_you": "决定版本号用0.45还是1.0", "ask_quote": "版本号用 0.45 还是 1.0？", "decisions": [{"what": "先发  0.45!", "by": "user"}]}"#}]}),
            json!({"do": "sums.make", "s": s1i, "basis": "b2"}),
            // (a new ask with no quote, then its quote, then answered as the excerpt shows)
            json!({"do": "answers", "list": [{"say": r#"{"title": "颜色", "needs_you": "选一个颜色", "ask_quote": "", "status": "waiting_user"}"#}]}),
            json!({"do": "sums.make", "s": s1i, "basis": "b3"}),
            json!({"do": "answers", "list": [{"say": r#"{"title": "颜色", "needs_you": "选一个颜色。", "ask_quote": "  红还是蓝？  ", "status": "waiting_user"}"#}]}),
            json!({"do": "sums.make", "s": s1i, "basis": "b4"}),
            json!({"do": "answers", "list": [{"say": r#"{"title": "颜色", "needs_you": "", "resolved": ["1", "x", 2.0, true, " 1 "], "status": "working", "decisions": [null, [], {"what": "选蓝色", "by": "user"}, {"what": "a"}, {"what": "b"}, {"what": "c"}, {"what": "seventh"}]}"#}]}),
            json!({"do": "sums.make", "s": s1i, "basis": "b5"}),
            files.clone(),
            // (answers a model gets wrong)
            json!({"do": "answers", "list": [{"say": "no json here at all"}]}),
            json!({"do": "sums.make", "s": s1i, "basis": "b6"}),
            json!({"do": "answers", "list": [{"say": "still none"}], "lang": "en"}),
            json!({"do": "sums.make", "s": s1i, "basis": "b6", "lang": "en"}),
            json!({"do": "answers", "list": [{"say": r#"{"title": ["a", "b"], "summary": 5, "status": 7, "needs_you": "无需处理", "decisions": "abc"}"#}]}),
            json!({"do": "sums.make", "s": s1i, "basis": "b7"}),
            json!({"do": "answers", "list": [{"say": r#"{"needs_you": "None needed", "resolved": ["²"]}"#}]}),
            // (fixed in 0.45.1: a resolved index int() cannot read is passed over, and the summary is kept)
            json!({"do": "sums.make", "s": s1i, "basis": "b8", "level": ["/r/error", "/r/row"]}),
            json!({"do": "answers", "list": [{"say": r#"{"needs_you": "看一下", "decisions": {"what": "x"}}"#}]}),
            json!({"do": "sums.make", "s": s1i, "basis": "b9"}),
            // (fixed in 0.45.1: an answer `{"title": "x"} and then {"y": 1}`, basis b10, is no longer gone through
            // by both: its first whole value is read here, where the Python refused the whole with "Extra data", and
            // the summary it leaves is in every step after. Held by `an_answer_followed_by_more_words_holding_a_brace_
            // is_read` in summaries.rs)
            json!({"do": "answers", "list": [{"raise": ["RuntimeError", "the model is down"]}]}),
            json!({"do": "sums.make", "s": s1i, "basis": "b11"}),
            // (nothing to read yet: noted all the same)
            json!({"do": "sums.make", "s": {"id": "claude:empty", "kind": "claude", "name": "e", "state": "idle", "transcript": r.join("t/none.jsonl")}, "basis": "e1"}),
            json!({"do": "sums.make", "s": {"id": "claude:said", "kind": "claude", "name": "x", "state": "idle", "said": "我在等你"}, "basis": "s1"}),
            files.clone(),
            // (a long need is cut; an ask with no quote that the person ticked off is believed gone for six hours)
            json!({"do": "answers", "list": [{"say": json!({"title": "长", "needs_you": format!("请{}", "看一下这个很长的问题，".repeat(30)), "status": "waiting_user"}).to_string()}]}),
            json!({"do": "sums.make", "s": s1i, "basis": "b12"}),
            json!({"do": "answers", "list": [{"say": r#"{"title": "名字", "needs_you": "换个名字", "ask_quote": "", "status": "waiting_user"}"#}]}),
            json!({"do": "sums.make", "s": s1i, "basis": "b13"}),
            json!({"do": "sums.open_asks", "sid": "claude:one"}),
            json!({"do": "sums.ask_done", "aid": "000000000005"}),
            json!({"do": "clock", "t": T0 + 5.5 * 3600.0}),
            json!({"do": "answers", "list": [{"say": r#"{"title": "名字", "needs_you": "换个名字吧", "status": "waiting_user"}"#}]}),
            json!({"do": "sums.make", "s": s1i, "basis": "b14"}),
            json!({"do": "clock", "t": T0 + 7.0 * 3600.0}),
            json!({"do": "answers", "list": [{"say": r#"{"title": "名字", "needs_you": "换个名字吧", "status": "waiting_user"}"#}]}),
            json!({"do": "sums.make", "s": s1i, "basis": "b15"}),
            json!({"do": "sums.open_asks", "sid": "claude:one"}),
            // (a week on, handled or not, an ask goes)
            json!({"do": "clock", "t": T0 + 8.0 * 86400.0}),
            json!({"do": "sums.ask_done", "aid": "000000000003"}),
            json!({"do": "sums.state"}),
            files.clone(),
            json!({"do": "new"}),
            json!({"do": "sums.state"}),
        ];
        // (more due checks after changes)
        p.push(json!({"do": "sums.due", "s": s1, "cfg": cfg}));
        p
    });
}

#[test]
fn the_reports_and_the_tasks_they_tell_are_the_python_s() {
    cross("reports", |r| {
        let t1 = r.join("t/one.jsonl");
        let t2 = r.join("t/two.jsonl");
        let file = json!({"do": "files", "names": [r.join("cache/reports.json")]});
        let s1 = json!({"id": "claude:one", "kind": "claude", "name": "work-1", "cwd": "/r/sturnus", "state": "idle", "at": T0 - 10.0, "transcript": t1, "loc": {"session": "work", "pane": "3"}});
        let s2 = json!({"id": "claude:two", "kind": "claude", "name": "work-2", "state": "working", "at": T0, "transcript": t2});
        let gone = json!({"id": "claude:gone", "kind": "claude", "name": "work-3", "state": "gone", "at": T0 - 100.0, "transcript": t2});
        let long_now = "在写测试，".repeat(30);
        let tasks = json!({"do": "tasks", "open": [
            {"id": "t-aaa", "scope": "p-1", "scope_name": "sturnus", "title": "发布 0.45", "status": "doing", "now": long_now, "next": "", "sessions": [{"name": "work-1"}]},
            {"id": "t-bbb", "scope": "p-2", "title": "other", "status": "todo", "now": "x", "sessions": [{"name": "work-1"}, {"name": "z"}]},
            {"id": "t-ccc", "scope": "p-3", "title": "not mine", "status": "todo", "now": "", "sessions": []},
            {"id": "t-ddd", "scope": "p-1", "title": "theirs", "status": "waiting", "now": "等", "sessions": [{"name": "work-9"}]},
        ], "gone": {"p-1": ["旧任务", "删掉的"]}});
        let report = r#"Here: {"goal": "把 0.45 发出去", "done": ["写了测试", "", 5, "  跑   通了  "], "decisions": [{"what": "先发 0.45", "by": "user"}, {"what": "", "by": "agent"}, {"what": "用假模型", "by": "x"}, "not a dict"], "now": "等发版", "next": ["打 tag"], "refs": ["v0.45.0"], "tasks": [
            {"id": "t-aaa", "status": "doing", "now": "测完了", "next": "打 tag", "decisions": [{"topic": "版本", "what": "0.45", "by": "user"}], "results": ["v0.45.0"]},
            {"title": "写发布说明", "status": "todo"},
            {"title": "", "status": "done"},
            "not a dict",
            {"id": "t-zzz", "title": "别处的任务", "status": "waiting"},
            {"id": "t-bbb", "status": "bogus", "decisions": "x", "results": 5},
            {"title": "第七件，不看"}]}"#;
        vec![
            json!({"do": "clock", "t": T0}),
            write(
                &t1,
                &conv(
                    &[
                        ("user", "把 0.45 发出去"),
                        ("assistant", "好"),
                        ("user", "再写个发布说明"),
                        ("assistant", "写好了"),
                    ],
                    1,
                ),
                T0 - 500.0,
            ),
            write(&r.join("t/one.jsonl-wal"), "x", T0 - 50.0),
            write(
                &t2,
                &conv(&[("user", "看一下"), ("assistant", "看过了")], 2),
                T0 - 300.0,
            ),
            tasks,
            json!({"do": "new"}),
            json!({"do": "reports.due", "s": s1}),
            json!({"do": "reports.offered", "s": s1, "key": "p-1"}),
            json!({"do": "ops"}),
            json!({"do": "answers", "list": [{"say": report}]}),
            json!({"do": "reports.make", "s": s1, "decisions": [{"sid": "claude:one", "name": "work-1", "what": "旧的决定", "by": "user", "at": 1.0}],
                   "story": {"topics": [{"topic": "版本", "now": "0.45", "by": "user"}, {"topic": "测试", "now": "用假模型", "by": "agent"}]}, "scope": ["p-1", "sturnus"]}),
            // (fixed in 0.45.1: the scope's gone tasks asked once, not twice)
            json!({"do": "ops", "drop": ["/r/2"]}),
            file.clone(),
            json!({"do": "reports.due", "s": s1}),
            // (it moved on, and half an hour went by: due again)
            json!({"do": "append", "path": t1, "text": cc("user", "还有一件", "2025-12-01T11:00:00.000Z"), "mtime": T0 + 1000.0}),
            json!({"do": "clock", "t": T0 + 2000.0}),
            json!({"do": "reports.due", "s": s1}),
            json!({"do": "answers", "list": [{"say": "no json"}]}),
            // (fixed in 0.45.1: the conversation's last line, whole, is part of how it began: 还有一件 is among the
            // earliest asks in the prompt; the Python's opening dropped it)
            json!({"do": "reports.make", "s": s1, "decisions": [
                {"sid": "claude:one", "name": "work-1", "what": "a", "by": "user", "at": 1.0},
                {"sid": "claude:other", "name": "x", "what": "not its", "by": "user", "at": 1.0},
                {"sid": "claude:one", "name": "work-1", "what": "b", "by": "agent", "at": 2.0}], "story": null, "scope": null,
                "level": ["/asked/0/1"]}),
            json!({"do": "answers", "list": [{"say": r#"{"goal": 5, "done": "abc", "decisions": [{"what": "x", "by": "user"}], "next": 7}"#}]}),
            json!({"do": "reports.make", "s": s2, "decisions": [], "story": {"topics": []}, "scope": ["w-1", "software"]}),
            json!({"do": "reports.due", "s": s2}),
            json!({"do": "answers", "list": [{"say": json!({"goal": "多", "done": (0..12).map(|i| format!("做了 {i}")).collect::<Vec<_>>(),
                "decisions": (0..10).map(|i| json!({"what": format!("定 {i}"), "by": "agent"})).collect::<Vec<_>>(),
                "next": ["a", "b", "c", "d", "e"], "refs": (0..10).map(|i| format!("r{i}")).collect::<Vec<_>>()}).to_string()}]}),
            json!({"do": "reports.make", "s": s2, "decisions": [], "story": null, "scope": null}),
            json!({"do": "answers", "list": [{"say": r#"{"goal": "看过了", "done": "ab", "now": ["a", "b"], "next": {"k": 1}, "refs": [], "decisions": [], "tasks": {"title": "x"}}"#}]}),
            json!({"do": "reports.last_due", "s": gone}),
            json!({"do": "reports.make", "s": gone, "decisions": [], "story": null, "scope": ["w-1", "software"]}),
            json!({"do": "reports.last_due", "s": gone}),
            json!({"do": "ops"}),
            // (asked for: due whatever it is; one with no conversation file is passed over)
            json!({"do": "reports.ask", "sid": "claude:none"}),
            json!({"do": "reports.due", "s": {"id": "claude:none", "kind": "claude", "name": "n", "state": "idle"}}),
            json!({"do": "reports.make", "s": {"id": "claude:none", "kind": "claude", "name": "n", "state": "idle"}, "decisions": [], "scope": null}),
            json!({"do": "reports.due", "s": {"id": "claude:none", "kind": "claude", "name": "n", "state": "idle"}}),
            json!({"do": "reports.due", "s": {"id": "claude:start", "kind": "claude", "name": "n", "state": "idle", "starting": true, "transcript": t2}}),
            json!({"do": "reports.last_due", "s": {"id": "claude:old", "kind": "claude", "name": "o", "state": "ended", "at": T0 - 7.0 * 3600.0, "transcript": t2}}),
            // (a topic with no word of its own fails the prompt: the Python raises there)
            json!({"do": "reports.make", "s": s2, "decisions": [], "story": {"topics": [{"topic": "x"}]}, "scope": null}),
            file.clone(),
            json!({"do": "new"}),
            json!({"do": "reports.due", "s": s1}),
            json!({"do": "reports.due", "s": s2}),
        ]
    });
}

#[test]
fn the_stories_and_the_cuts_they_read_are_the_python_s() {
    cross("stories", |r| {
        let t = r.join("t/story.jsonl");
        let file = json!({"do": "files", "names": [r.join("cache/stories.json")]});
        let s = json!({"id": "claude:s", "kind": "claude", "name": "work-1", "cwd": "/r/sturnus", "state": "idle", "at": T0, "transcript": t});
        let working = {
            let mut w = s.clone();
            w["state"] = json!("working");
            w
        };
        let head = conv(
            &[
                ("user", "把会话改成连续的"),
                ("tool", "ls"),
                ("result", "a b"),
                ("mid", "顺便看一下测试"),
                ("assistant", "改好了，测试也过了"),
                ("meta", "<command-name>/clear</command-name>"),
                ("user", "<system-reminder>x</system-reminder>"),
                ("user", "[Request interrupted by user]"),
                ("user", "发 0.45"),
                ("assistant", "发了 v0.45.0"),
                ("user", "下一步？"),
            ],
            1,
        );
        let mut p = vec![
            json!({"do": "clock", "t": T0}),
            write(
                &t,
                &format!(
                    "{head}not json\n{{\"type\": \"user\", \"message\": {{\"role\": \"user\", \"content\": \"半行"
                ),
                T0 - 10.0,
            ),
            json!({"do": "cuts", "path": t}),
            json!({"do": "append", "path": t, "text": "\"}, \"timestamp\": \"2025-12-01T11:00:00.000Z\"}\n", "mtime": T0 - 5.0}),
            json!({"do": "cuts", "path": t}),
            json!({"do": "cuts", "path": r.join("t/none.jsonl")}),
            json!({"do": "new"}),
            json!({"do": "stories.todo", "s": s}),
            json!({"do": "stories.todo", "s": working}),
            json!({"do": "stories.due", "s": s}),
            json!({"do": "answers", "list": [
                {"say": r#"{"turns": [{"n": 1, "ask": "改成连续的会话", "done": ["改好了", 5, "", "测试过了", "x", "y"], "decided": [{"what": "用 Rust", "by": "user", "why": "快"}, {"what": ""}, "x", {"what": "a", "by": "agent"}, {"what": "b"}], "out": ["v0.45"]}, {"n": "2", "ask": "发版", "decided": [{"what": "发 0.45", "by": "user", "why": ""}]}, {"n": "x"}, {"n": 3.0}, "no"]}"#},
                {"say": r#"{"topics": [{"topic": "语言", "now": "用 Rust", "by": "user", "n": 1, "why": "快", "was": ["用 Go", 5, "", "用 C"]}, {"topic": "x", "now": ""}, {"now": "no n", "n": "9"}, {"topic": "发版", "now": "0.45", "by": "agent", "n": "2"}, 7]}"#},
            ]}),
            json!({"do": "stories.make", "s": s}),
            json!({"do": "stories.view", "sid": "claude:s"}),
            json!({"do": "stories.latest", "n": 150}),
            file.clone(),
            json!({"do": "stories.due", "s": s}),
        ];
        // (a long conversation: in batches of ten, three a run, a long reply counted against the room)
        let mut more = String::new();
        for i in 0..24 {
            let reply = if i == 4 {
                "很长的回复。".repeat(400)
            } else {
                format!("做完第 {i} 件")
            };
            more += &cc(
                "user",
                &format!("第 {i} 件事"),
                &format!("2025-12-02T10:{i:02}:00.000Z"),
            );
            more += &cc(
                "assistant",
                &reply,
                &format!("2025-12-02T10:{i:02}:30.000Z"),
            );
        }
        let pair = |i: usize| -> String {
            cc(
                "user",
                &format!("第 {i} 件事"),
                &format!("2025-12-02T11:{i:02}:00.000Z"),
            ) + &cc(
                "assistant",
                &format!("做完第 {i} 件"),
                &format!("2025-12-02T11:{i:02}:30.000Z"),
            )
        };
        let turns = |from: usize, to: usize| -> Value {
            let t: Vec<Value> = (from..to)
                .map(|n| json!({"n": n, "ask": format!("事 {n}"), "decided": [{"what": format!("定 {n}"), "by": if n % 2 == 0 { "user" } else { "agent" }, "why": "因为"}]}))
                .collect();
            json!({"say": json!({"turns": t}).to_string()})
        };
        p.extend([
            json!({"do": "append", "path": t, "text": more, "mtime": T0 + 50.0}),
            json!({"do": "clock", "t": T0 + 100.0}),
            json!({"do": "stories.due", "s": s}),
            json!({"do": "answers", "list": [turns(4, 14), turns(14, 24), turns(24, 30), {"say": r#"{"topics": [{"topic": "全部", "now": "定了", "by": "user", "n": 5, "why": "", "was": []}]}"#}]}),
            json!({"do": "stories.make", "s": s}),
            json!({"do": "stories.view", "sid": "claude:s"}),
            json!({"do": "clock", "t": T0 + 120.0}),
            json!({"do": "stories.due", "s": s}),
            json!({"do": "stories.ask", "sid": "claude:s"}),
            json!({"do": "stories.due", "s": s}),
            // (one more turn, and the model fails on it: twice an error, the third time it goes in with the words alone)
            json!({"do": "append", "path": t, "text": pair(24), "mtime": T0 + 130.0}),
            json!({"do": "answers", "list": [{"raise": ["RuntimeError", "down"]}]}),
            json!({"do": "stories.make", "s": s}),
            json!({"do": "clock", "t": T0 + 200.0}),
            json!({"do": "answers", "list": [{"say": "nope"}]}),
            json!({"do": "stories.make", "s": s}),
            json!({"do": "clock", "t": T0 + 300.0}),
            json!({"do": "answers", "list": [{"say": r#"{"turns": [{"n": "²"}]}"#}]}),
            json!({"do": "stories.make", "s": s}),
            json!({"do": "stories.view", "sid": "claude:s"}),
            // (what was settled cannot be merged: what was read stays, merged where it was)
            json!({"do": "append", "path": t, "text": pair(25), "mtime": T0 + 310.0}),
            json!({"do": "clock", "t": T0 + 400.0}),
            json!({"do": "answers", "list": [turns(20, 40), {"say": r#"{"topics": [{"topic": "t", "now": "n", "n": "²"}]}"#}]}),
            json!({"do": "stories.make", "s": s}),
            json!({"do": "stories.view", "sid": "claude:s"}),
            json!({"do": "stories.ask", "sid": "claude:s"}),
            json!({"do": "answers", "list": [{"say": r#"{"topics": [{"topic": "t", "now": "n", "n": 3}, {"topic": "u", "now": "m", "n": 999, "by": "user"}]}"#}]}),
            json!({"do": "stories.make", "s": s}),
            json!({"do": "stories.latest", "n": 3}),
            file.clone(),
            // (a story a week old goes when the next one is written)
            json!({"do": "clock", "t": T0 + 8.0 * 86400.0}),
            json!({"do": "write", "path": r.join("t/other.jsonl"), "text": conv(&[("user", "别的"), ("assistant", "好")], 3), "mtime": T0}),
            json!({"do": "answers", "list": [{"say": r#"{"turns": []}"#}]}),
            json!({"do": "stories.make", "s": {"id": "claude:o", "kind": "claude", "name": "o", "state": "idle", "transcript": r.join("t/other.jsonl")}}),
            file.clone(),
            json!({"do": "new"}),
            json!({"do": "stories.view", "sid": "claude:o"}),
            json!({"do": "stories.todo", "s": {"id": "claude:nothing", "kind": "claude", "name": "x", "state": "idle"}}),
            // (a file read again from its start once it is shorter than what was read)
            json!({"do": "write", "path": t, "text": conv(&[("user", "重新开始"), ("assistant", "好")], 4), "mtime": T0}),
            json!({"do": "cuts", "path": t}),
        ]);
        p
    });
}

#[test]
fn the_workspaces_overviews_are_the_python_s() {
    cross("digests", |r| {
        let file = json!({"do": "files", "names": [r.join("cache/digests.json")]});
        let ss = json!([
            {"id": "claude:a", "name": "a", "workspace": "w1", "state": "working", "at": T0 - 30.0, "title": "发布", "summary": "在测", "project": "p1", "branch": "main"},
            {"id": "claude:b", "name": "b", "workspace": "w1", "state": "waiting", "at": T0 - 4000.0, "title": "", "summary": "", "needs_you": "看一下", "parent_id": "claude:a", "parent": "a"},
            {"id": "claude:c", "name": "c", "workspace": "w1", "state": "idle", "since": T0 - 90000.0, "project": "p2"},
            {"id": "claude:d", "name": "d", "workspace": "w1", "state": "gone", "at": T0},
            {"id": "claude:e", "name": "e", "workspace": "w2", "state": "idle", "at": T0},
            {"id": "claude:f", "name": "f", "workspace": "w1", "state": "idle", "at": T0, "unknown": true},
            {"id": "claude:g", "name": "g", "workspace": "w1", "state": "idle", "at": T0, "stale": true},
            {"id": "claude:h", "name": "h", "workspace": "w1", "state": "idle", "at": T0 - 10.0, "unknown": true, "summary": "有总结"},
        ]);
        let w1 = json!({"key": "w1", "name": "software"});
        let known = json!({"p1": {"name": "sturnus"}, "p2": {"name": "columba"}});
        let mine = |all: &Value| -> Value {
            json!(
                all.as_array()
                    .unwrap()
                    .iter()
                    .filter(|s| s["workspace"] == "w1"
                        && s["state"] != "gone"
                        && s["stale"] != true
                        && !(s["unknown"] == true && s.get("summary").is_none()))
                    .cloned()
                    .collect::<Vec<_>>()
            )
        };
        let mut ss2 = ss.clone();
        ss2[0]["summary"] = json!("测完了");
        vec![
            json!({"do": "clock", "t": T0}),
            json!({"do": "new"}),
            json!({"do": "digests.sessions", "wkey": "w1", "sessions": ss}),
            json!({"do": "digests.basis", "ss": mine(&ss)}),
            json!({"do": "digests.due", "wkey": "w1", "ss": mine(&ss)}),
            json!({"do": "digests.want", "wkey": "w1"}),
            json!({"do": "digests.due", "wkey": "w1", "ss": mine(&ss)}),
            json!({"do": "digests.due", "wkey": "w1", "ss": [ss[0]]}),
            json!({"do": "answers", "list": [{"say": r#"{"headline": "在发 0.45", "items": [{"thing": "发布 sturnus 0.45 和它的手机版", "now": "在测", "sessions": ["a", "b", "a", 5, "ghost"]}, {"thing": "", "sessions": ["c"]}, {"thing": "其他", "now": "", "sessions": ["b", "c"]}, "x", {"thing": "空的", "sessions": []}, {"thing": "字", "sessions": "hc"}]}"#}]}),
            json!({"do": "digests.make", "w": w1, "ss": mine(&ss), "known": known}),
            file.clone(),
            json!({"do": "digests.due", "wkey": "w1", "ss": mine(&ss)}),
            json!({"do": "clock", "t": T0 + 130.0}),
            json!({"do": "digests.want", "wkey": "w1"}),
            json!({"do": "digests.due", "wkey": "w1", "ss": mine(&ss2)}),
            json!({"do": "answers", "list": [{"say": "none"}]}),
            json!({"do": "digests.make", "w": w1, "ss": mine(&ss2), "known": known}),
            json!({"do": "answers", "list": [{"say": r#"{"items": 5}"#}]}),
            json!({"do": "digests.make", "w": {"key": "w2", "name": "other"}, "ss": [ss[4]], "known": {}}),
            json!({"do": "digests.view"}),
            json!({"do": "clock", "t": T0 + 8.0 * 86400.0}),
            json!({"do": "digests.want", "wkey": "w3"}),
            json!({"do": "answers", "list": [{"say": r#"{"headline": "h", "items": []}"#}]}),
            json!({"do": "digests.make", "w": {"key": "w3", "name": "third"}, "ss": [ss[0], ss[1]], "known": {}}),
            file.clone(),
            json!({"do": "new"}),
            json!({"do": "digests.view"}),
        ]
    });
}

#[test]
fn the_assistant_the_settings_and_the_actions_are_the_python_s() {
    cross("deck", |r| {
        let t1 = r.join("t/one.jsonl");
        let conf = r.join("conf/config.json");
        let secrets = r.join("conf/secrets.json");
        let files = json!({"do": "files", "names": [conf, secrets]});
        let s1 = json!({"id": "claude:one", "kind": "claude", "name": "work-1", "cwd": r.join("home/r/sturnus"), "state": "working", "at": T0 - 90.0, "hidden": false,
                        "title": "发布 0.45", "summary": "在测试", "needs_you": "看版本号", "loc": {"session": "tmux:work", "pane": "%3"}, "project": "p1", "transcript": t1});
        let kid = json!({"id": "claude:kid", "kind": "claude", "name": "kid-1", "state": "idle", "at": T0 - 4000.0, "hidden": false, "parent_id": "claude:one", "parent": "work-1", "said": "子任务做完了"});
        let quiet = json!({"id": "codex:T-1", "kind": "codex", "name": "codex-1", "state": "idle", "at": T0 - 200000.0, "hidden": false, "stale": true, "loc": {"session": "play"}, "project": "p2", "cwd": "/x/columba"});
        let hidden = json!({"id": "claude:h", "kind": "claude", "name": "hid", "state": "idle", "hidden": true});
        let mut talk = vec![
            json!({"from": "work-1", "to": "codex-1", "text": "看一下 ".repeat(80), "at": T0 - 30.0}),
            json!({"from": "a", "to": "b", "text": "x", "at": null}),
        ];
        talk.extend((0..16).map(|i| json!({"from": format!("s{i}"), "to": "work-1", "text": format!("第 {i} 条"), "at": T0 - 100.0 * f64::from(i)})));
        vec![
            json!({"do": "clock", "t": T0}),
            write(&conf, &json!({"port": 7788, "work_lang": "zh",
                "models": {"summary": {"source": "api", "url": "http://127.0.0.1:9/v1", "model": "m", "key_env": "K"}, "assist": {"source": "codex", "model": ""}},
                "voice": {"on": true, "provider": "openai", "model": "", "url": "http://127.0.0.1:9", "extra": 1},
                "review": {"look": true, "per_day": 3, "flows": [{"id": "", "name": "n", "ask": "  what is new  "}, {"ask": ""}, 5]}}).to_string(), T0),
            write(&secrets, &json!({"assist": "sk-abcdefghijklmnop", "voice:openai": "short", "voice": "old-key-0123456789"}).to_string(), T0),
            write(&t1, &conv(&[("user", "把 0.45 发出去"), ("assistant", "版本号用 0.45 还是 1.0？")], 1), T0 - 100.0),
            json!({"do": "new"}),
            json!({"do": "models_view"}),
            json!({"do": "models_view", "lang": "en"}),
            json!({"do": "voice_view"}),
            json!({"do": "review_cfg"}),
            json!({"do": "voice_key", "p": "openai"}),
            json!({"do": "voice_key", "p": "soniox"}),
            json!({"do": "deck", "all": [s1, kid, quiet, hidden],
                   "state": {"sessions": [s1, kid, quiet], "groups": {"work": {}, "play": {}},
                             "locks": [{"branch": "main", "repo": "/r/sturnus", "holder": "work-1", "since": T0 - 7200.0}, {"holder": "x"}],
                             "workspaces": [{"key": sturnus_mail::key_of("w", "/r"), "groups": ["work"]}]},
                   "talk": talk,
                   "queue": [{"to": "work-1", "status": "waiting", "text": "做完再说"}, {"group": "play", "status": "held", "text": "等"}, {"status": "ready"}, {"status": "sent", "text": "已发"}],
                   "known": {"p1": {"key": "p1", "name": "sturnus", "path": r.join("home/r/sturnus"), "workspace": "/r"}, "p2": {"key": "p2", "name": "columba", "path": "/x/columba", "workspace": ""}},
                   "scopes": {"claude:one": ["p1", "sturnus"]}}),
            // (the assistant: what it is told, its answer, its failures)
            json!({"do": "answers", "list": [{"say": "  它在发 0.45  "}]}),
            json!({"do": "assist", "q": "work-1 在做什么？发布 0.45 呢", "history": [{"who": "user", "text": "早"}, {"who": "assistant", "text": "早 ".repeat(400)}, "x", {"text": 5}]}),
            json!({"do": "assist", "q": "", "history": []}),
            json!({"do": "answers", "list": [{"raise": ["RuntimeError", "down ".repeat(80)]}]}),
            json!({"do": "assist", "q": "随便问问", "history": "abcdefgh"}),
            json!({"do": "answers", "list": [{"raise": ["RuntimeError", "down"]}]}),
            json!({"do": "assist", "q": "随便问问", "history": [], "lang": "en"}),
            json!({"do": "act", "what": "assistant", "body": {"q": "x", "history": {"a": 1}}}),
            json!({"do": "act", "what": "assistant", "body": {"q": "  ", "history": null}}),
            // (who takes a task)
            json!({"do": "answers", "list": [{"say": r#"{"to": "work-1", "why": "它在做这个", "new": {"kind": "pi", "cwd": "/elsewhere", "name": "bad name!", "why": "也可以新开"}}"#}]}),
            json!({"do": "recommend", "text": "修 bug", "group": "", "project": "p1"}),
            json!({"do": "answers", "list": [{"say": r#"{"to": null, "new": {}}"#}]}),
            // (fixed in 0.45.1: an empty new session is none)
            json!({"do": "recommend", "text": "修 bug", "group": "tmux:play", "project": "", "level": ["/r/1/new"]}),
            json!({"do": "answers", "list": [{"say": r#"{"to": "ghost", "why": 5, "new": {"kind": "codex", "name": "fix-1", "cwd": "~/x"}}"#}]}),
            json!({"do": "recommend", "text": "修 bug", "group": "", "project": "p1"}),
            json!({"do": "answers", "list": [{"say": r#"{"to": "codex-1", "new": {"kind": "cursor", "name": 7}}"#}]}),
            json!({"do": "recommend", "text": "修 bug", "group": "", "project": ""}),
            json!({"do": "answers", "list": [{"say": "not json"}]}),
            json!({"do": "recommend", "text": "修 bug", "group": "", "project": ""}),
            json!({"do": "recommend", "text": "", "group": "", "project": ""}),
            // (the actions on asks, reports and summaries)
            json!({"do": "act", "what": "ask_done", "body": {"ask": "nope"}}),
            json!({"do": "act", "what": "report", "body": {"id": "claude:one"}}),
            json!({"do": "act", "what": "report", "body": {"id": "claude:kid"}}),
            json!({"do": "act", "what": "report", "body": {"id": 5}}),
            json!({"do": "act", "what": "summarize", "body": {"id": "nobody"}}),
            json!({"do": "act", "what": "summarize", "body": {"id": "claude:one"}, "lang": "en"}),
            json!({"do": "answers", "list": [{"say": "  可以，就用 0.45  "}]}),
            json!({"do": "act", "what": "draft", "body": {"id": "claude:one"}}),
            json!({"do": "answers", "list": [{"say": "好"}]}),
            json!({"do": "act", "what": "draft", "body": {"id": "claude:kid"}}),
            json!({"do": "answers", "list": [{"raise": ["TimeoutError", "too slow"]}]}),
            json!({"do": "act", "what": "draft", "body": {"id": "codex:T-1"}}),
            json!({"do": "act", "what": "draft", "body": {}}),
            json!({"do": "answers", "list": [{"say": r#"{"goal": "发版", "done": [], "now": "等", "next": [], "refs": [], "decisions": [], "tasks": [{"title": "发 0.45", "status": "doing"}]}"#}]}),
            json!({"do": "tasks", "open": [], "gone": {}}),
            json!({"do": "report", "s": s1}),
            json!({"do": "ops"}),
            // (the models)
            json!({"do": "model_from", "b": {"role": "summary", "source": "claude", "model": "  haiku  ", "key": "sk-…abcd"}}),
            json!({"do": "model_from", "b": {"role": "nope", "source": "claude"}}),
            json!({"do": "model_from", "b": {"role": "summary", "source": "nope"}}),
            json!({"do": "model_from", "b": {"role": "bot", "source": "pi"}}),
            json!({"do": "model_from", "b": {"role": "bot", "source": "pi"}, "lang": "en"}),
            json!({"do": "model_from", "b": {"role": "report", "source": "api", "url": "ftp://x"}}),
            json!({"do": "model_from", "b": {"role": "report", "source": "api", "url": " https://x.example.invalid/v1 ", "model": "  "}}),
            json!({"do": "model_from", "b": {"role": "report", "source": "api", "url": "https://x.example.invalid/v1", "model": "m", "key_env": " K ", "key": "已设置"}}),
            json!({"do": "act", "what": "models", "body": {"role": "assist", "source": "api", "url": "https://x.example.invalid/v1", "model": "m", "key": "sk-new-key-123456", "key_env": " K "}}),
            json!({"do": "act", "what": "models", "body": {"role": "bot", "source": "pi"}}),
            json!({"do": "act", "what": "models", "body": {"role": "report", "source": "claude", "model": "opus"}, "lang": "en"}),
            json!({"do": "cfg"}),
            files.clone(),
            json!({"do": "models_view"}),
            json!({"do": "review_cfg"}),
            // (voice input's settings)
            json!({"do": "act", "what": "voice", "body": {"only_on": 0}}),
            json!({"do": "act", "what": "voice", "body": {"only_on": true}, "lang": "en"}),
            json!({"do": "act", "what": "voice", "body": {"provider": "nope"}}),
            json!({"do": "act", "what": "voice", "body": {"provider": "openai", "model": "gpt-4o-mini-transcribe", "url": "ftp://x"}}),
            json!({"do": "act", "what": "voice", "body": {"provider": "soniox", "model": "  stt-x ", "lang": "fr", "on": 1, "key": "sonkey-0123456789", "url": " "}}),
            json!({"do": "act", "what": "voice", "body": {"provider": "elevenlabs", "model": "scribe_v1", "lang": "en", "key": "set"}}),
            // (since 0.54: a model saved is in the state at once, as the voice's settings are)
            json!({"do": "state", "new": ["/r/models"]}),
            json!({"do": "voice_view"}),
            files.clone(),
            // (the test in settings: found under /v1, said where; a model the server lacks, the ones it has)
            json!({"do": "voice_base", "clear": true}),
            json!({"do": "http", "list": [{"status": 404, "body": "{\"detail\": \"Not Found\"}"}, {"json": {"text": "heard"}}]}),
            json!({"do": "act", "what": "voice_test", "body": {"provider": "openai", "model": "Qwen3-ASR", "url": "http://127.0.0.1:9", "on": true, "key": "good"}}),
            json!({"do": "calls"}),
            json!({"do": "http", "list": [{"json": {"text": "heard"}}]}),
            json!({"do": "act", "what": "voice_test", "body": {"provider": "openai", "model": "Qwen3-ASR", "url": "http://127.0.0.1:9/v1", "on": true, "key": "good"}, "lang": "en"}),
            json!({"do": "http", "list": [{"status": 404, "body": "{\"error\": {\"message\": \"Model 'whisper-1' not found\"}}"}, {"json": {"data": [{"id": "Kokoro"}, {"id": "Qwen3-ASR"}, {"id": "whisper-large"}, {"x": 1}]}}]}),
            json!({"do": "act", "what": "voice_test", "body": {"provider": "openai", "model": "whisper-1", "url": "http://127.0.0.1:9", "key": "good"}}),
            json!({"do": "http", "list": [{"status": 401, "body": "{\"error\": \"API key required\"}"}, {"raise": ["ConnectionRefusedError", "no"]}]}),
            json!({"do": "act", "what": "voice_test", "body": {"provider": "openai", "url": "http://127.0.0.1:9/v1"}}),
            json!({"do": "http", "list": [{"status": 500, "body": "boom ".repeat(100)}]}),
            json!({"do": "act", "what": "voice_test", "body": {"provider": "elevenlabs", "key": "k"}}),
            json!({"do": "act", "what": "voice_test", "body": {"provider": "assemblyai"}}),
            json!({"do": "calls"}),
            json!({"do": "voice_base"}),
            // (the language the agents write in)
            json!({"do": "act", "what": "work_lang", "body": {"lang": "en"}}),
            json!({"do": "act", "what": "work_lang", "body": {"lang": "fr"}, "lang": "en"}),
            json!({"do": "cfg"}),
            // (how the reports of spans are made, and one asked for)
            json!({"do": "act", "what": "review", "body": {"set": {"on": false, "look": 1, "flows": [{"id": "a", "name": "n", "ask": "what", "on": false}, {"id": "b", "name": "no ask"}, 7]}}}),
            json!({"do": "review_cfg"}),
            json!({"do": "act", "what": "review", "body": {"set": {"flows": null}}}),
            // (fixed in 0.45.1: settings that are no object are refused, not saved unchanged)
            json!({"do": "act", "what": "review", "body": {"set": "x"}, "level": ["/r"]}),
            json!({"do": "review_cfg"}),
            json!({"do": "act", "what": "review", "body": {"span": "hour"}}),
            json!({"do": "act", "what": "review", "body": {"span": "day", "key": "2999-01-01"}}),
            json!({"do": "act", "what": "review", "body": {"span": "day", "key": "nonsense"}}),
            json!({"do": "act", "what": "review", "body": {"span": "day", "key": "2025-12-01"}}),
            json!({"do": "act", "what": "review", "body": {"span": "week", "key": "2025-W48", "how": "look"}, "lang": "en"}),
            files.clone(),
            // (what a look outside must not name: the workspaces, the folders below the home folder, the projects in them)
            write(&r.join("home/ws/proj1/.git/HEAD"), "ref: refs/heads/main", T0),
            write(&r.join("home/ws/proj2/.git"), "gitdir: /elsewhere", T0),
            write(&r.join("home/ws/plain/README"), "x", T0),
            json!({"do": "own_names", "add": [["t", r.join("home/ws/proj1"), "claude"], ["u", "", "codex"], ["v", "/opt/other/place", "claude"]],
                   "spaces": [["Software", [r.join("home/ws")]], ["Empty", []]], "more": ["sturnus", 5, null, "columba"]}),
        ]
    });
}

#[test]
fn voice_input_asks_the_services_as_the_python_does() {
    cross("voice", |_r| {
        let v = |p: &str, url: &str, model: &str, lang: &str| json!({"provider": p, "model": model, "url": url, "lang": lang});
        let wav = "52494646".to_string() + &"00".repeat(8);
        let tr = |v: Value, key: &str, ctype: &str| json!({"do": "transcribe", "audio": wav, "ctype": ctype, "v": v, "key": key});
        vec![
            json!({"do": "multipart", "fields": [["model", "m"], ["language", "zh"]], "audio": wav, "ctype": "audio/webm;codecs=opus"}),
            json!({"do": "multipart", "fields": [], "audio": "", "ctype": "audio/mp4"}),
            json!({"do": "voice_bases", "v": {"provider": "openai"}}),
            json!({"do": "voice_bases", "v": {"url": "http://127.0.0.1:8000/"}}),
            json!({"do": "voice_bases", "v": {"url": "http://127.0.0.1:8000/v2"}}),
            // (an OpenAI-compatible service: as typed first, then under /v1; what answered is remembered)
            json!({"do": "http", "list": [{"status": 404, "body": "Not Found"}, {"json": {"text": "heard voice.wav"}}, {"json": {"text": "again"}}]}),
            tr(
                v("openai", "http://127.0.0.1:9", "Qwen3-ASR", ""),
                "good",
                "audio/wav",
            ),
            tr(v("openai", "http://127.0.0.1:9", "", "zh"), "", "audio/ogg"),
            json!({"do": "voice_base"}),
            json!({"do": "voice_bases", "v": {"url": "http://127.0.0.1:9"}}),
            json!({"do": "calls"}),
            // (one that moved: found again where it is now)
            json!({"do": "http", "list": [{"status": 405, "body": "{}"}, {"json": {"text": "here"}}]}),
            tr(
                v("openai", "http://127.0.0.1:9", "Qwen3-ASR", ""),
                "good",
                "audio/wav",
            ),
            json!({"do": "voice_base"}),
            // (said as it said it: a model it lacks, a key it wants)
            json!({"do": "voice_base", "clear": true}),
            json!({"do": "http", "list": [{"status": 404, "body": "{\"error\": {\"message\": \"Model 'whisper-1' not found\"}}"}]}),
            tr(
                v("openai", "http://127.0.0.1:9", "whisper-1", ""),
                "good",
                "audio/wav",
            ),
            json!({"do": "voice_base"}),
            json!({"do": "http", "list": [{"status": 401, "body": "API key required"}]}),
            tr(
                v("openai", "http://127.0.0.1:9", "", ""),
                "wrong",
                "audio/wav",
            ),
            // (nothing at either place: both named)
            json!({"do": "voice_base", "clear": true}),
            json!({"do": "http", "list": [{"status": 404, "body": "x"}, {"status": 404, "body": "y"}]}),
            tr(
                v("openai", "http://127.0.0.1:9/nowhere", "", ""),
                "good",
                "audio/wav",
            ),
            json!({"do": "http", "list": [{"status": 404, "body": "x"}, {"status": 404, "body": "y"}]}),
            json!({"do": "transcribe", "audio": wav, "ctype": "audio/wav", "v": v("openai", "http://127.0.0.1:9/nowhere", "", ""), "key": "good", "lang": "en"}),
            json!({"do": "http", "list": [{"status": 404, "body": "Not Found"}]}),
            tr(
                v("openai", "http://127.0.0.1:9/v2", "", ""),
                "good",
                "audio/wav",
            ),
            json!({"do": "voice_base"}),
            json!({"do": "http", "list": [{"raise": ["ConnectionRefusedError", "[Errno 61] Connection refused"]}]}),
            tr(v("openai", "", "", ""), "k", "audio/wav"),
            json!({"do": "http", "list": [{"raw": ""}, {"raw": "[1, 2]"}, {"json": {"text": null}}]}),
            tr(v("openai", "", "", ""), "k", "audio/wav"),
            tr(v("openai", "", "", ""), "k", "audio/wav"),
            // (fixed in 0.45.1: a service that heard nothing, `"text": null`, is an empty text, not None)
            {
                let mut x = tr(v("openai", "", "", ""), "k", "audio/wav");
                x["level"] = json!(["/r"]);
                x
            },
            json!({"do": "calls"}),
            // (no key: refused before anything is asked; a server of one's own may want none)
            tr(v("elevenlabs", "", "", ""), "", "audio/wav"),
            json!({"do": "transcribe", "audio": wav, "ctype": "audio/wav", "v": v("elevenlabs", "", "", ""), "key": "", "lang": "en"}),
            tr(v("nope", "", "m", ""), "k", "audio/wav"),
            tr(v("nope", "", "", ""), "k", "audio/wav"),
            // (ElevenLabs, AssemblyAI, Soniox)
            json!({"do": "http", "list": [{"json": {"text": "eleven"}}, {"status": 422, "body": "bad audio"}]}),
            tr(v("elevenlabs", "", "", "zh"), "xi", "audio/webm"),
            tr(v("elevenlabs", "", "scribe_v2", ""), "xi", "audio/webm"),
            json!({"do": "http", "list": [{"json": {"upload_url": "https://cdn.example.invalid/u1"}}, {"json": {"id": "tr-1"}}, {"json": {"status": "queued"}}, {"json": {"status": "processing"}}, {"json": {"status": "completed", "text": "assembled"}}]}),
            tr(v("assemblyai", "", "", ""), "aai", "audio/wav"),
            json!({"do": "http", "list": [{"json": {"upload_url": "u"}}, {"json": {"id": 7}}, {"json": {"status": "error", "error": "bad file"}}]}),
            tr(v("assemblyai", "", "best", "en"), "aai", "audio/wav"),
            json!({"do": "http", "list": [{"json": {"upload_url": "u"}}, {"json": {"id": 7}}, {"json": {"status": "error"}}]}),
            json!({"do": "transcribe", "audio": wav, "ctype": "audio/wav", "v": v("assemblyai", "", "", ""), "key": "aai", "lang": "en"}),
            json!({"do": "http", "list": [{"json": {"no": "upload"}}]}),
            tr(v("assemblyai", "", "", ""), "aai", "audio/wav"),
            json!({"do": "http", "list": [{"json": {"upload_url": "u"}}, {"json": {"id": "t"}}, {"json": {"status": "completed"}}]}),
            tr(v("assemblyai", "", "", ""), "aai", "audio/wav"),
            json!({"do": "calls"}),
            json!({"do": "http", "list": [{"json": {"id": "file-1"}}, {"json": {"id": "tx-1"}}, {"json": {"status": "running"}}, {"json": {"status": "completed"}}, {"json": {"text": "soniox heard"}}, {"json": {}}, {"json": {}}]}),
            tr(v("soniox", "", "", ""), "sk", "audio/ogg"),
            json!({"do": "calls"}),
            json!({"do": "http", "list": [{"json": {"id": "file-2"}}, {"json": {"id": "tx-2"}}, {"json": {"status": "error", "error_message": "nope"}}, {"raise": ["ConnectionResetError", "gone"]}, {"json": {}}]}),
            tr(v("soniox", "", "stt-x", "en"), "sk", "audio/mp4"),
            json!({"do": "calls"}),
            json!({"do": "http", "list": [{"json": {"id": "file-3"}}, {"status": 400, "body": "no model"}, {"json": {}}]}),
            tr(v("soniox", "", "", ""), "sk", "audio/mp4"),
            json!({"do": "calls"}),
            json!({"do": "http", "list": [{"json": {"x": 1}}, {"json": {}}]}),
            tr(v("soniox", "", "", ""), "sk", "audio/mp4"),
            json!({"do": "calls"}),
            // (the models a compatible service serves)
            json!({"do": "voice_base", "clear": true}),
            json!({"do": "http", "list": [{"json": {"data": [{"id": "Kokoro-82M"}, {"id": "Qwen3-ASR-1.7B"}, {"id": "whisper-large-v3"}, {"x": 1}, {"id": ""}]}}, {"json": {"data": [{"id": "a"}, {"id": "b"}]}}, {"json": {"data": "x"}}, {"json": {"data": [5]}}]}),
            json!({"do": "voice_models", "v": v("openai", "http://127.0.0.1:9/v1", "", ""), "key": "good"}),
            json!({"do": "voice_models", "v": v("openai", "http://127.0.0.1:9/v1", "", ""), "key": ""}),
            json!({"do": "voice_models", "v": v("openai", "http://127.0.0.1:9/v1", "", ""), "key": ""}),
            json!({"do": "voice_models", "v": v("openai", "http://127.0.0.1:9/v1", "", ""), "key": ""}),
            json!({"do": "calls"}),
        ]
    });
}
