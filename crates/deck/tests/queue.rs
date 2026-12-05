//! The queue's part. The Python has no tests of its own for it: these are this port's — each word of the person's on
//! the queue, what is kept of it, a pass (what the assistant is asked, what its answer makes of an item, what is
//! noted), the action and the loop through the kernel — and the same queue gone through by the Python and by this.
//!
//! What is handed over is typed through a stand-in of `kept` that types nowhere; the model is a stand-in that answers
//! what the test says. Every test runs in a world of its own (`p16::world`).

mod p16;

use std::sync::Arc;

use p16::{Kept, Model, Places, Sessions, Summaries, World, line, obj, world};
use serde_json::{Value, json};
use sturnus_base::{Lang, now, py, with_lang};
use sturnus_deck::api::{self, Obj, Queue as _, Sessions as _};
use sturnus_deck::config::Config;
use sturnus_deck::queue::{Queue, With, free};

struct Made {
    queue: Arc<Queue>,
    sessions: Arc<Sessions>,
    summaries: Arc<Summaries>,
    model: Arc<Model>,
    kept: Arc<Kept>,
}

fn made(w: &World, sessions: Vec<Obj>) -> Made {
    let places = Arc::new(Places::new(w));
    let sessions = Sessions::new(places, sessions);
    let summaries = Arc::new(Summaries::default());
    let model = Arc::new(Model::default());
    let kept = Arc::new(Kept::default());
    let queue = Arc::new(Queue::new(With {
        cfg: Arc::new(Config::load()),
        model: model.clone(),
        sessions: sessions.clone(),
        summaries: summaries.clone(),
        kept: kept.clone(),
    }));
    Made {
        queue,
        sessions,
        summaries,
        model,
        kept,
    }
}

fn pane(group: &str) -> Value {
    json!({"mux": "zellij", "session": group, "pane": "3"})
}

/// A session of the page: idle in a pane of group `work` unless said.
fn s(name: &str, over: Value) -> Obj {
    let mut s = obj(json!({
        "id": format!("claude:{name}"), "name": name, "kind": "claude", "state": "idle", "loc": pane("work"),
        "title": format!("{name}'s work"), "summary": "going well", "needs_you": "",
    }));
    s.extend(obj(over));
    s
}

fn act(m: &Made, b: Value) -> (bool, String) {
    line(&m.queue.queue_act(&obj(b)).unwrap())
}

/// What the file holds.
fn file(w: &World) -> Vec<Obj> {
    let text = std::fs::read_to_string(w.dir.join("cache/queue.json")).unwrap_or_default();
    match py::loads(&text) {
        Ok(Value::Array(items)) => items
            .into_iter()
            .map(|x| x.as_object().unwrap().clone())
            .collect(),
        _ => vec![],
    }
}

/// The mail the person sent from the deck: (to, text) of each, in no order but the names'.
fn mail(w: &World) -> Vec<(String, String)> {
    let mut out = vec![];
    let Ok(names) = std::fs::read_dir(w.dir.join("mail/mail")) else {
        return out;
    };
    for n in names.flatten() {
        let Ok(files) = std::fs::read_dir(n.path().join("new")) else {
            continue;
        };
        for f in files.flatten() {
            let m = py::loads(&std::fs::read_to_string(f.path()).unwrap()).unwrap();
            out.push((
                m["to"].as_str().unwrap().into(),
                m["text"].as_str().unwrap().into(),
            ));
        }
    }
    out.sort();
    out
}

// ---------- the person's words on the queue ----------

#[test]
fn every_word_of_the_person_on_the_queue_is_done_and_said() {
    let w = world();
    let m = made(
        &w,
        vec![
            s("work-1", json!({})),
            s("cx-2", json!({"kind": "codex", "loc": null})),
        ],
    );
    assert_eq!(
        act(&m, json!({"do": "add", "text": "  \n"})),
        (false, "写下要做的事".into())
    );
    assert_eq!(
        act(
            &m,
            json!({"do": "add", "text": " look at the tests ", "to": " work-1 "})
        ),
        (true, "排上了：等 work-1 空闲，到时先由助手确认再发".into())
    );
    assert_eq!(
        act(
            &m,
            json!({"do": "add", "text": "remind me", "mode": "remind", "group": "work"})
        ),
        (true, "排上了：等work 组里有会话空闲，到时提醒你".into())
    );
    assert_eq!(
        with_lang(Some(Lang::En), || act(
            &m,
            json!({"do": "add", "text": "anyone", "mode": "nonsense"})
        )),
        (
            true,
            "Queued: wait for a free session; the assistant checks it before sending".into()
        )
    );
    assert_eq!(
        act(
            &m,
            json!({"do": "add", "text": "my words", "to": "work-1", "mode": "plain"})
        ),
        (
            true,
            "work-1 正在做事：等它这一轮做完，把你的原话发给它".into()
        )
    );
    let q = m.queue.queue();
    assert_eq!(q.len(), 4);
    assert_eq!(
        (
            &q[0]["text"],
            &q[0]["to"],
            &q[0]["mode"],
            &q[0]["status"],
            &q[0]["note"]
        ),
        (
            &json!("look at the tests"),
            &json!("work-1"),
            &json!("auto"),
            &json!("waiting"),
            &json!("")
        )
    );
    let id = q[0]["id"].as_str().unwrap().to_string();
    assert!(id.len() == 10 && id.chars().all(|c| c.is_ascii_hexdigit()));
    assert_eq!(
        q.iter().map(|x| x["mode"].clone()).collect::<Vec<_>>(),
        [
            json!("auto"),
            json!("remind"),
            json!("auto"),
            json!("plain")
        ]
    );
    assert_eq!(file(&w), q); // (kept as it is)
    // (a text past 4000 characters is cut)
    act(&m, json!({"do": "add", "text": "字".repeat(4100)}));
    assert_eq!(
        m.queue.queue()[4]["text"].as_str().unwrap().chars().count(),
        4000
    );
    let ids: Vec<String> = m
        .queue
        .queue()
        .iter()
        .map(|x| x["id"].as_str().unwrap().to_string())
        .collect();
    // changed: its text, and whom it is for
    assert_eq!(
        act(
            &m,
            json!({"do": "edit", "id": ids[0], "text": "  again  ", "to": " cx-2 "})
        ),
        (true, "改好了".into())
    );
    assert_eq!(
        act(&m, json!({"do": "edit", "id": ids[1], "text": ""})),
        (true, "改好了".into())
    ); // (no new text: the old one stays)
    let q = m.queue.queue();
    assert_eq!(
        (&q[0]["text"], &q[0]["to"], &q[1]["text"]),
        (&json!("again"), &json!("cx-2"), &json!("remind me"))
    );
    // dropped (its note kept when it had one), queued again
    assert_eq!(
        act(&m, json!({"do": "drop", "id": ids[1]})),
        (true, "不发了".into())
    );
    assert_eq!(
        (&m.queue.queue()[1]["status"], &m.queue.queue()[1]["note"]),
        (&json!("dropped"), &json!("你取消了"))
    );
    assert_eq!(
        act(&m, json!({"do": "restore", "id": ids[1]})),
        (true, "重新排上了".into())
    );
    assert_eq!(
        (
            &m.queue.queue()[1]["status"],
            &m.queue.queue()[1]["note"],
            &m.queue.queue()[1]["checked"]
        ),
        (&json!("waiting"), &json!(""), &json!(0))
    );
    // sent now: typed into the pane of one that has one, else into its mailbox
    assert_eq!(
        act(&m, json!({"do": "send", "id": ids[2]})),
        (false, "先选一个要发给的会话".into())
    );
    assert_eq!(
        act(&m, json!({"do": "send", "id": ids[2], "to": "work-1"})),
        (true, "发给了 work-1".into())
    );
    assert_eq!(
        m.kept.typed(),
        [(Some("work-1".into()), "anyone".into(), true)]
    );
    let sent = &m.queue.queue()[2];
    assert_eq!(
        (&sent["status"], &sent["sent_to"], &sent["note"]),
        (&json!("sent"), &json!("work-1"), &json!("你手动发出"))
    );
    assert!((py::num0(&sent["sent_at"]) - now()).abs() < 60.0);
    assert_eq!(
        act(&m, json!({"do": "send", "id": ids[0]})),
        (true, "发给了 cx-2".into())
    ); // (its own `to`: in no pane, so by mail)
    assert_eq!(mail(&w), [("cx-2".into(), "again".into())]);
    // (typing that does not get there: by mail all the same)
    *m.kept.answer.lock().unwrap() = (false, "没有窗格".into());
    assert_eq!(
        act(&m, json!({"do": "send", "id": ids[3]})),
        (true, "发给了 work-1".into())
    );
    assert_eq!(mail(&w).len(), 2);
    // deleted; then an item that is not there, and a word of no meaning
    assert_eq!(
        act(&m, json!({"do": "delete", "id": ids[4]})),
        (true, "删掉了".into())
    );
    assert_eq!(m.queue.queue().len(), 4);
    assert_eq!(
        act(&m, json!({"do": "drop", "id": ids[4]})),
        (false, "找不到这件排队的事".into())
    );
    assert_eq!(
        with_lang(Some(Lang::En), || act(
            &m,
            json!({"do": "frob", "id": ids[0]})
        )),
        (false, "Unknown action".into())
    );
}

#[test]
fn a_text_that_is_no_text_is_refused_as_the_python_refuses_it() {
    let w = world();
    let m = made(&w, vec![]);
    let Err(e) = m.queue.queue_act(&obj(json!({"do": "add", "text": 5}))) else {
        panic!("a number taken as a text")
    };
    assert_eq!(
        sturnus_deck::util::repr_of(&e),
        "AttributeError(\"'int' object has no attribute 'strip'\")"
    );
    // (the page is told so, by the action, as the Python's handler tells it)
    assert_eq!(m.queue.queue(), []);
}

#[test]
fn the_file_keeps_the_last_three_hundred_and_a_new_queue_reads_it() {
    let w = world();
    let m = made(&w, vec![]);
    for i in 0..305 {
        act(&m, json!({"do": "add", "text": format!("item {i}")}));
    }
    assert_eq!(m.queue.queue().len(), 305); // (all of this run's)
    let kept = file(&w);
    assert_eq!(kept.len(), 300);
    assert_eq!(
        (&kept[0]["text"], &kept[299]["text"]),
        (&json!("item 5"), &json!("item 304"))
    );
    let again = made(&w, vec![]);
    assert_eq!(again.queue.queue(), kept);
    // (a file that is no list, or no JSON, is an empty queue; what in it is no dict is left out)
    std::fs::write(w.dir.join("cache/queue.json"), "{\"a\": 1}").unwrap();
    assert_eq!(made(&w, vec![]).queue.queue(), []);
    std::fs::write(w.dir.join("cache/queue.json"), "not json").unwrap();
    assert_eq!(made(&w, vec![]).queue.queue(), []);
    std::fs::write(
        w.dir.join("cache/queue.json"),
        "[1, {\"id\": \"x\", \"status\": \"sent\"}]",
    )
    .unwrap();
    assert_eq!(made(&w, vec![]).queue.queue().len(), 1);
}

// ---------- a pass ----------

#[test]
fn a_pass_asks_the_assistant_and_does_what_it_answers() {
    let w = world();
    let sessions = vec![
        s("work-1", json!({})),
        s("busy-3", json!({"state": "working"})),
        s("ask-4", json!({"needs_you": "a question"})),
        s("unk-5", json!({"unknown": true})),
        s("grp-6", json!({"loc": pane("other")})),
        s("blk-7", json!({"status": "blocked"})),
        s("old-8", json!({"stale": true})),
    ];
    assert_eq!(
        sessions.iter().map(free).collect::<Vec<_>>(),
        [true, false, false, false, true, false, false]
    );
    let m = made(&w, sessions);
    *m.summaries.sums.decisions.lock().unwrap() = (0..14)
        .map(|i| obj(json!({"what": format!("decision {i}"), "name": "work-1"})))
        .collect();
    act(
        &m,
        json!({"do": "add", "text": "look at the tests", "to": "work-1"}),
    );
    act(
        &m,
        json!({"do": "add", "text": "for the group", "group": "other"}),
    );
    act(
        &m,
        json!({"do": "add", "text": "my own words", "to": "busy-3", "mode": "plain"}),
    );
    act(
        &m,
        json!({"do": "add", "text": "to nobody", "to": "nobody"}),
    );
    act(
        &m,
        json!({"do": "add", "text": "remind me", "mode": "remind"}),
    );
    act(
        &m,
        json!({"do": "add", "text": "to a busy one", "to": "busy-3"}),
    );
    m.model.answer(Ok(
        "{\"verdict\": \"send\", \"to\": \"grp-6\", \"reason\": \"still needed\", \"text\": \" Please look at the tests again \"}".into(),
    ));
    m.model.answer(Ok(
        "I think: {\"verdict\": \"hold\", \"reason\": \"waits for the build\"} end".into(),
    ));
    m.queue.queue_pass().unwrap();
    let q = m.queue.queue();
    let st: Vec<Value> = q.iter().map(|x| x["status"].clone()).collect();
    assert_eq!(
        st,
        [
            json!("sent"),
            json!("held"),
            json!("waiting"),
            json!("held"),
            json!("ready"),
            json!("waiting")
        ]
    );
    // what the assistant was asked: the item, who is free for it, the latest twelve decisions
    let asked = m.model.asked();
    assert_eq!(asked.len(), 2);
    let (prompt, role) = &asked[0];
    assert_eq!(role, "assist");
    assert!(prompt.starts_with(
        "你是一位开发者的助手，替他管一个「排队」：他先写下要交给某个 AI 编码会话的事，等会话空闲了再发。现在"
    ));
    assert!(prompt.contains("- to：只能是 work-1\n\n排队的事（刚才写的）：\nlook at the tests\n\n候选会话（名字 · 状态 · 在做的事 · 进展）：\n- work-1 · 空闲 · work-1's work · going well\n\n最近的决定：\n- decision 2（work-1）\n"), "{prompt}");
    assert!(prompt.ends_with("- decision 13（work-1）\n"));
    assert!(!prompt.contains("decision 1（"));
    assert!(asked[1].0.contains("- to：从候选里挑最合适的一个"));
    assert!(
        asked[1]
            .0
            .contains("\n- grp-6 · 空闲 · grp-6's work · going well\n")
    );
    // sent: to the one it was for (the answer's `to` is not taken over an item's own), its words as the assistant
    // put them
    assert_eq!(
        m.kept.typed(),
        [(
            Some("work-1".into()),
            "Please look at the tests again".into(),
            true
        )]
    );
    assert_eq!(
        (&q[0]["sent_to"], &q[0]["sent_text"], &q[0]["note"]),
        (
            &json!("work-1"),
            &json!("Please look at the tests again"),
            &json!("助手确认后发出：still needed")
        )
    );
    assert_eq!(
        m.sessions.notes(),
        [("排队的事发给了 work-1".to_string(), true)]
    );
    assert_eq!(q[1]["note"], "助手建议先等：waits for the build");
    assert_eq!(q[3]["note"], "nobody 不在了：换一个会话，或删掉");
    assert_eq!(
        (&q[4]["note"], &q[4]["ready_to"]),
        (&json!("work-1 空了，可以发了"), &json!("work-1"))
    );
    assert_eq!(file(&w), q);
    // the next pass: what is held was looked at a moment ago; the person's own words go once their session stops
    m.sessions.set(vec![
        s("work-1", json!({})),
        s("busy-3", json!({"state": "waiting"})),
    ]);
    *m.kept.answer.lock().unwrap() = (false, "no pane".into());
    m.queue.queue_pass().unwrap();
    assert_eq!(m.model.asked().len(), 2); // (nothing more asked: work-1 is free, but the item for busy-3 waits on it)
    let q = m.queue.queue();
    assert_eq!(
        (&q[2]["status"], &q[2]["sent_to"], &q[2]["note"]),
        (
            &json!("sent"),
            &json!("busy-3"),
            &json!("它这一轮做完了，原话发出")
        )
    );
    assert_eq!(mail(&w), [("busy-3".into(), "my own words".into())]); // (no pane took it: by mail)
    // a model that fails, one whose answer drops it, one with no verdict
    act(&m, json!({"do": "add", "text": "fails", "to": "work-1"}));
    m.model
        .answer(Err(py::raise("RuntimeError", "claude exited with code 1")));
    m.queue.queue_pass().unwrap();
    let last = m.queue.queue().last().cloned().unwrap();
    assert_eq!(
        (&last["status"], &last["note"]),
        (
            &json!("waiting"),
            &json!("助手没回上来，稍后再试：claude exited with code 1")
        )
    );
    m.model.answer(Ok(
        "{\"verdict\": \"drop\", \"reason\": \"already done\"}".into()
    ));
    m.queue.queue_pass().unwrap();
    let last = m.queue.queue().last().cloned().unwrap();
    assert_eq!(
        (&last["status"], &last["note"]),
        (&json!("dropped"), &json!("助手觉得不用发了：already done"))
    );
    act(
        &m,
        json!({"do": "add", "text": "no verdict", "to": "work-1"}),
    );
    m.model.answer(Ok("no braces at all".into()));
    m.queue.queue_pass().unwrap();
    let last = m.queue.queue().last().cloned().unwrap();
    assert_eq!(
        (&last["status"], &last["note"]),
        (&json!("held"), &json!("助手建议先等："))
    );
}

#[test]
fn a_pass_that_fails_is_said_on_the_page_and_the_loop_goes_on() {
    let w = world();
    std::fs::write(
        w.dir.join("cache/queue.json"),
        "[{\"id\": \"0123456789\", \"text\": \"x\"}]",
    )
    .unwrap();
    let m = made(&w, vec![s("work-1", json!({}))]);
    assert_eq!(m.queue.queue_loop(), 8.0);
    assert_eq!(
        m.sessions.notes(),
        [("排队处理出错：KeyError('status')".to_string(), false)]
    );
}

// ---------- the part as a plugin ----------

#[test]
fn the_plugin_takes_the_action_and_passes_over_the_queue_by_itself() {
    use sturnus_deck::access::Access;
    use sturnus_deck::tailnet::NoTailnet;
    use sturnus_deck::web::{Answer, Req, Web};
    use sturnus_kernel::{Inject, plugin_fn};

    let w = world();
    let page = w.dir.join("web");
    std::fs::create_dir_all(&page).unwrap();
    std::fs::write(page.join("index.html"), "<title>Sturnus</title>").unwrap();
    let web = Arc::new(Web::new(
        Arc::new(Access::open(&w.dir.join("access.json")).unwrap()),
        Arc::new(NoTailnet),
        page,
    ));
    let cookie = format!(
        "deck={}",
        web.access.login(&web.access.token(), "browser").0.unwrap()
    );
    let places = Arc::new(Places::new(&w));
    let sessions = Sessions::new(places, vec![s("work-1", json!({}))]);
    let kept = Arc::new(Kept::default());
    let s_ = sessions.clone();
    web.set_note(Arc::new(move |text, ok| {
        api::Sessions::note(&*s_, text, ok)
    }));

    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_time()
        .build()
        .unwrap();
    rt.block_on(sturnus_kernel::run(|root| async move {
        let ask = |body: Value| -> Value {
            let h = [
                ("Host", "127.0.0.1:7788"),
                ("Cookie", cookie.as_str()),
                ("X-Deck", "1"),
            ];
            let mut req = Req::new("POST", "/api/queue", "127.0.0.1", &h);
            req.body = body.to_string().into_bytes();
            let a: Answer = web.handle(&req);
            serde_json::from_slice(&a.body).unwrap()
        };
        let (web_, sessions_, kept_) = (web.clone(), sessions.clone(), kept.clone());
        let below = plugin_fn("below", Inject::default(), move |ctx, _| {
            ctx.provide(api::CONFIG, Arc::new(Config::load()))?;
            ctx.provide(
                api::MODELS,
                Arc::new(Arc::new(Model::default()) as Arc<dyn api::Model>),
            )?;
            ctx.provide(api::WEB, web_.clone())?;
            ctx.provide(
                api::SESSIONS,
                Arc::new(sessions_.clone() as Arc<dyn api::Sessions>),
            )?;
            ctx.provide(
                api::SUMMARIES,
                Arc::new(Arc::new(Summaries::default()) as Arc<dyn api::Summaries>),
            )?;
            ctx.provide(
                api::KEPT,
                Arc::new(kept_.clone() as Arc<dyn api::Kept>),
            )?;
            Ok(())
        });
        root.plugin(&below, Value::Null)
            .unwrap()
            .settled()
            .await
            .unwrap();
        let fiber = root
            .plugin(&sturnus_deck::queue::plugin(), Value::Null)
            .unwrap();
        fiber.settled().await.unwrap();

        assert_eq!(
            ask(json!({"do": "add", "text": "remind me", "mode": "remind"})),
            json!({"ok": true, "msg": "排上了：等有会话空闲，到时提醒你"})
        );
        // (the loop's pass: the reminder is made ready, with nobody asked)
        // (the loop's first pass came as it was loaded, before the item: the next is eight seconds after)
        let mut ready = Value::Null;
        for _ in 0..240 {
            let q = std::fs::read_to_string(w.dir.join("cache/queue.json")).unwrap();
            ready = py::loads(&q).unwrap()[0]["status"].clone();
            if ready == "ready" {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        assert_eq!(ready, "ready");
        // (what `queue_act` raises is said in the Python's words)
        assert_eq!(
            ask(json!({"do": "add", "text": ["x"]})),
            json!({"ok": false, "msg": "AttributeError(\"'list' object has no attribute 'strip'\")"})
        );
        fiber.dispose().await;
        assert_eq!(
            ask(json!({"do": "add", "text": "x"}))["msg"],
            "不认识的操作 queue"
        );
    }));
}

// ---------- the same queue gone through by the Python and by this ----------

const SIDE: &str = r#"
import copy, importlib.machinery, importlib.util, json, os, re, sys, types


def load(name, path):
    loader = importlib.machinery.SourceFileLoader(name, path)
    module = importlib.util.module_from_spec(importlib.util.spec_from_loader(name, loader))
    loader.exec_module(module)
    return module


S = load('sturnus', os.environ['STURNUS_PY'])
A = S.A
plan = json.load(open(sys.argv[2]))
asked, answers, notes, typed = [], [], [], []
type_answer = [True, 'typed']


def ask_model(prompt, cfg, role, **kw):
    asked.append([re.sub(r'现在\d\d-\d\d \d\d:\d\d。', '现在<when>。', prompt), role])
    a = answers.pop(0)
    if isinstance(a, dict):
        raise RuntimeError(a['raise'])
    return a


S.ask_model = ask_model
d = S.Deck.__new__(S.Deck)
d.cfg = S.config()
d.state = {'sessions': []}
d.sums = types.SimpleNamespace(decisions=[])
d.note = lambda text, ok=True: notes.append([text, ok])
d.type_in = lambda s, text, enter=True: (typed.append([s.get('name') if s else None, text, enter]), tuple(type_answer))[1]


def made():
    d.qfile = os.path.join(S.CACHE, 'queue.json')
    d.queue = A.get(d.qfile, []) or []


def mail():
    out = []
    root = os.path.join(A.HOME, 'mail')
    for n in sorted(os.listdir(root)) if os.path.isdir(root) else []:
        new = os.path.join(root, n, 'new')
        for f in os.listdir(new) if os.path.isdir(new) else []:
            m = json.load(open(os.path.join(new, f)))
            out.append([m['to'], m['text']])
    return sorted(out)


made()
out = []
for st in plan:
    S._REQ.lang = st.get('lang')
    do, r = st['do'], None
    try:
        if do == 'sessions':
            d.state['sessions'] = st['sessions']
        elif do == 'decisions':
            d.sums.decisions = st['decisions']
        elif do == 'answers':
            answers[:] = st['answers']
        elif do == 'type_answer':
            type_answer[:] = st['answer']
        elif do == 'file':
            with open(d.qfile, 'w') as f:
                f.write(st['text'])
        elif do == 'made':
            made()
        elif do == 'act':
            b = dict(st['b'])
            if 'nth' in st:
                b['id'] = d.queue[st['nth']]['id']
            r = list(d.queue_act(b))
        elif do == 'pass':
            d.queue_pass()
        elif do == 'free':
            r = [d.free(s) for s in st['sessions']]
    except Exception as e:
        r = {'raised': type(e).__name__, 'words': str(e)}
    out.append({'r': r, 'queue': copy.deepcopy(d.queue), 'file': A.get(d.qfile), 'asked': asked[:], 'typed': typed[:],
                'notes': notes[:], 'mail': mail()})
    for x in (asked, typed, notes):
        x.clear()
print(json.dumps(out, ensure_ascii=False))
"#;

fn plan() -> Vec<Value> {
    let sessions = json!([
        s("work-1", json!({})),
        s(
            "cx-2",
            json!({"kind": "codex", "loc": null, "summary": null})
        ),
        s("busy-3", json!({"state": "working"})),
        s("ask-4", json!({"needs_you": "a question"})),
        s("unk-5", json!({"unknown": true})),
        s("grp-6", json!({"loc": pane("other"), "title": null})),
        s("blk-7", json!({"status": "waiting_user"})),
        s("old-8", json!({"stale": true})),
    ]);
    let all = sessions.as_array().unwrap().clone();
    let act = |b: Value| json!({"do": "act", "b": b});
    let nth = |n: usize, b: Value| json!({"do": "act", "b": b, "nth": n});
    let decisions: Vec<Value> = (0..14)
        .map(|i| json!({"what": format!("decision {i}"), "name": if i % 2 == 0 { "work-1" } else { "cx-2" }}))
        .collect();
    let mut later = all.clone();
    later[2] = json!(s("busy-3", json!({"state": "idle"})));
    vec![
        json!({"do": "sessions", "sessions": sessions}),
        json!({"do": "free", "sessions": all}),
        json!({"do": "decisions", "decisions": decisions}),
        act(json!({"do": "add", "text": ""})),
        act(json!({"do": "add", "text": " look at the tests ", "to": "work-1"})),
        act(json!({"do": "add", "text": "remind me", "mode": "remind"})),
        act(json!({"do": "add", "text": "for the group", "group": "other"})),
        act(json!({"do": "add", "text": "my own words", "to": "busy-3", "mode": "plain"})),
        act(json!({"do": "add", "text": "to someone gone", "to": "nobody"})),
        json!({"do": "act", "b": {"do": "add", "text": "x", "to": "cx-2", "mode": "remind"}, "lang": "en"}),
        json!({"do": "act", "b": {"do": "add", "text": "y", "group": "g"}, "lang": "en"}),
        json!({"do": "act", "b": {"do": "add", "text": "z", "mode": "plain"}, "lang": "en"}),
        act(json!({"do": "add", "text": 5})),
        nth(
            0,
            json!({"do": "edit", "text": "  look at the tests again  ", "to": " work-1 "}),
        ),
        nth(6, json!({"do": "edit"})),
        nth(1, json!({"do": "drop"})),
        nth(1, json!({"do": "drop"})),
        nth(1, json!({"do": "restore"})),
        nth(7, json!({"do": "delete"})),
        nth(0, json!({"do": "frob"})),
        act(json!({"do": "delete", "id": "nope"})),
        json!({"do": "answers", "answers": [
            "{\"verdict\": \"send\", \"to\": \"grp-6\", \"reason\": \"it is free and this is still needed, and here are many more words to go past the limit of a hundred and sixty characters that a reason is cut to, so that the cut is seen on both sides of this test, the same\", \"text\": \"Please look at the tests again\"}",
            "I think: {\"verdict\": \"hold\", \"reason\": \"waits for the build\"} end",
        ]}),
        json!({"do": "pass"}),
        json!({"do": "pass"}),
        json!({"do": "sessions", "sessions": later}),
        json!({"do": "type_answer", "answer": [false, "no pane"]}),
        json!({"do": "pass"}),
        nth(4, json!({"do": "send", "to": ""})),
        nth(5, json!({"do": "send"})),
        json!({"do": "type_answer", "answer": [true, "typed it"]}),
        nth(1, json!({"do": "send"})),
        act(json!({"do": "add", "text": "fails", "to": "work-1"})),
        json!({"do": "answers", "answers": [{"raise": "claude exited with code 1: and a long story that goes on past the hundred and sixty characters a note keeps of it, so that the note is seen cut the same way on both sides"}]}),
        json!({"do": "pass"}),
        json!({"do": "answers", "answers": ["{\"verdict\": \"drop\", \"reason\": \"already done\"}"]}),
        json!({"do": "pass"}),
        act(json!({"do": "add", "text": "no verdict", "to": "busy-3"})),
        json!({"do": "answers", "answers": ["no braces", "{\"verdict\": \"send\", \"text\": \"   \"}"]}),
        json!({"do": "pass"}),
        act(json!({"do": "add", "text": "to the second", "to": "busy-3"})),
        json!({"do": "answers", "answers": ["{\"verdict\": \"send\", \"text\": \"   \"}"]}),
        json!({"do": "pass"}),
        json!({"do": "made"}),
        json!({"do": "file", "text": "[{\"id\": \"0123456789\", \"text\": \"x\", \"status\": \"waiting\", \"to\": \"\", \"group\": \"\", \"mode\": \"remind\", \"created\": 5}, {\"id\": \"9876543210\", \"text\": \"y\"}]"}),
        json!({"do": "made"}),
        json!({"do": "pass"}),
    ]
}

/// The same plan, gone through by this part.
fn rust_side(w: &World, plan: &[Value]) -> Vec<Value> {
    let mut m = made(w, vec![]);
    let when = regex::Regex::new(r"现在\d\d-\d\d \d\d:\d\d。").unwrap();
    let mut out = vec![];
    for st in plan {
        let lang = (st["lang"] == "en").then_some(Lang::En);
        let r = with_lang(lang, || -> Value {
            let list = |k: &str| -> Vec<Obj> {
                st[k]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|x| x.as_object().unwrap().clone())
                    .collect()
            };
            match st["do"].as_str().unwrap() {
                "sessions" => {
                    m.sessions.set(list("sessions"));
                    Value::Null
                }
                "decisions" => {
                    *m.summaries.sums.decisions.lock().unwrap() = list("decisions");
                    Value::Null
                }
                "answers" => {
                    // (`answers[:] = …`: what was left is gone)
                    m.model.answers.lock().unwrap().clear();
                    for a in st["answers"].as_array().unwrap() {
                        m.model.answer(match a {
                            Value::String(t) => Ok(t.clone()),
                            other => {
                                Err(py::raise("RuntimeError", other["raise"].as_str().unwrap()))
                            }
                        });
                    }
                    Value::Null
                }
                "type_answer" => {
                    let a = st["answer"].as_array().unwrap();
                    *m.kept.answer.lock().unwrap() =
                        (a[0] == true, a[1].as_str().unwrap().to_string());
                    Value::Null
                }
                "file" => {
                    std::fs::write(&m.queue.qfile, st["text"].as_str().unwrap()).unwrap();
                    Value::Null
                }
                "made" => {
                    let was = (
                        m.sessions.state(),
                        m.summaries.sums.decisions.lock().unwrap().clone(),
                    );
                    let answer = m.kept.answer.lock().unwrap().clone();
                    m = made(w, vec![]);
                    m.sessions.set(
                        was.0["sessions"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .map(|x| x.as_object().unwrap().clone())
                            .collect(),
                    );
                    *m.summaries.sums.decisions.lock().unwrap() = was.1;
                    *m.kept.answer.lock().unwrap() = answer;
                    Value::Null
                }
                "act" => {
                    let mut b = st["b"].as_object().unwrap().clone();
                    if let Some(n) = st["nth"].as_u64() {
                        b.insert("id".into(), m.queue.queue()[n as usize]["id"].clone());
                    }
                    match m.queue.queue_act(&b) {
                        Ok((ok, sturnus_deck::web::Reply::Msg(msg))) => json!([ok, msg]),
                        Ok((ok, sturnus_deck::web::Reply::Data(d))) => json!([ok, d]),
                        Err(e) => {
                            json!({"raised": sturnus_store::py::name_of(&e), "words": py::str_of(&e)})
                        }
                    }
                }
                "pass" => match m.queue.queue_pass() {
                    Ok(()) => Value::Null,
                    Err(e) => {
                        json!({"raised": sturnus_store::py::name_of(&e), "words": py::str_of(&e)})
                    }
                },
                "free" => json!(list("sessions").iter().map(free).collect::<Vec<_>>()),
                other => panic!("no step {other}"),
            }
        });
        let asked: Vec<Value> = m
            .model
            .asked
            .lock()
            .unwrap()
            .drain(..)
            .map(|(p, role)| json!([when.replace_all(&p, "现在<when>。"), role]))
            .collect();
        let typed: Vec<Value> = m
            .kept
            .typed
            .lock()
            .unwrap()
            .drain(..)
            .map(|(n, t, e)| json!([n, t, e]))
            .collect();
        let notes: Vec<Value> = m
            .sessions
            .notes
            .lock()
            .unwrap()
            .drain(..)
            .map(|(t, ok)| json!([t, ok]))
            .collect();
        let file = sturnus_mail::get(&m.queue.qfile);
        out.push(json!({
            "r": r, "queue": m.queue.queue(), "file": file, "asked": asked, "typed": typed, "notes": notes,
            "mail": mail(w).into_iter().map(|(a, b)| json!([a, b])).collect::<Vec<_>>(),
        }));
    }
    out
}

#[test]
fn the_same_queue_gone_through_by_the_python_and_by_this() {
    let plan = plan();
    let py_world = world();
    let plan_file = py_world.dir.join("plan.json");
    std::fs::write(&plan_file, py::dumps(&json!(plan), true)).unwrap();
    let py_side = p16::python(
        &py_world.dir,
        SIDE,
        &[&plan_file.to_string_lossy()],
        &py_world.env(),
    );
    drop(py_world);
    let w = world();
    let rust = rust_side(&w, &plan);
    p16::same(&plan, &py_side, &rust);
    // (and the steps reached what they were for)
    let got = py::loads(&py_side).unwrap();
    let passes: Vec<&Value> = plan
        .iter()
        .zip(got.as_array().unwrap())
        .filter(|(s, _)| s["do"] == "pass")
        .map(|(_, g)| g)
        .collect();
    assert_eq!(
        passes[0]["asked"].as_array().unwrap().len(),
        2,
        "{}",
        passes[0]
    );
    assert!(
        passes
            .iter()
            .any(|p| !p["typed"].as_array().unwrap().is_empty())
    );
    assert!(
        got.as_array()
            .unwrap()
            .iter()
            .any(|g| !g["mail"].as_array().unwrap().is_empty())
    );
}

#[test]
fn a_reminder_s_ready_and_a_held_item_are_said_in_the_request_s_language() {
    let w = world();
    let m = made(&w, vec![s("work-1", json!({}))]);
    with_lang(Some(Lang::En), || {
        act(&m, json!({"do": "add", "text": "x", "mode": "remind"}));
        act(&m, json!({"do": "add", "text": "y", "to": "gone-9"}));
        m.queue.queue_pass().unwrap();
    });
    let q = m.queue.queue();
    assert_eq!(q[0]["note"], "work-1 is free; ready to send");
    assert_eq!(
        q[1]["note"],
        "gone-9 is gone: pick another session, or delete it"
    );
    // (a held one is looked at again after ten minutes)
    let mut items = file(&w);
    items[1].insert("checked".into(), json!(now() - 601.0));
    std::fs::write(
        w.dir.join("cache/queue.json"),
        serde_json::to_string(&items).unwrap(),
    )
    .unwrap();
    let m = made(&w, vec![s("gone-9", json!({}))]);
    m.model.answer(Ok("{\"verdict\": \"send\"}".into()));
    m.queue.queue_pass().unwrap();
    assert_eq!(m.queue.queue()[1]["status"], "sent");
    assert_eq!(m.kept.typed(), [(Some("gone-9".into()), "y".into(), true)]);
}
