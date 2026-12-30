//! The third independent review's findings in what the deck keeps and answers, turned round: each test here failed
//! before the mend and passes after. What they have in common: an act of the person's goes for what their page showed
//! when they pressed, and for nothing else. (What the page itself draws, keeps and sends of them: `live.js`.)

mod w;

use std::sync::Arc;

use serde_json::{Map, Value, json};
use sturnus_publish::{Around, FileOf, Matter, Publish, platforms};
use w::{Stand, W};

/// Set by hand, as far as final, on the platform PLATFORM: the version's id.
fn finals(w: &W, platform: &str) -> String {
    let v = w.version(
        &w.piece("A thing", "What it does", "https://example.invalid/demo"),
        platform,
    );
    w.ok(json!({"do": "version_set", "id": v, "title": "A title", "text": "Words"}));
    w.ok(w.press("version_ready", &v));
    v
}

/// Finding: 「改回草稿」, 「放弃」 and 「撤回记录」 went without saying of which version. From an older window they undid what was
/// made final, handed over or posted in another one since. Each is refused when the version is not as it was drawn.
#[test]
fn an_older_window_does_not_undo_what_another_one_did() {
    let w = W::new();
    let v = finals(&w, "hn");
    // (drawn when it was final; since then taken back, changed and made final again elsewhere)
    let older = |act: &str, at: f64| json!({"do": act, "id": v, "at": at});
    let drawn = w.v(&v).at;
    w.ok(w.press("version_back", &v));
    w.ok(json!({"do": "version_set", "id": v, "title": "Another title"}));
    w.ok(w.press("version_ready", &v));
    for act in ["version_back", "version_drop"] {
        let why = w.refused(older(act, drawn));
        assert!(why.contains("changed since you looked"), "{act}: {why}");
        // (a page that does not say which one it showed is refused too)
        w.refused(json!({"do": act, "id": v}));
    }
    let now = w.v(&v);
    assert_eq!(
        (now.state.as_str(), now.title.as_str()),
        ("ready", "Another title")
    );
    // a post: another one since the page drew it, with a link and numbers of its own, stands
    let url = |n: u32| format!("https://news.ycombinator.com/item?id={n}");
    let posted = |n: u32| {
        let mut b = w.press("posted", &v);
        b["url"] = json!(url(n));
        w.ok(b);
    };
    posted(1);
    let first = w.v(&v).at;
    w.ok(w.press("unposted", &v));
    posted(2);
    w.refused(older("unposted", first));
    w.refused(json!({"do": "unposted", "id": v}));
    let shown = w.get()["pieces"][0]["versions"][0].clone();
    assert_eq!(
        (&shown["state"], &shown["post"]["url"]),
        (&json!("posted"), &json!(url(2)))
    );
    w.ok(w.press("unposted", &v));
    assert_eq!(w.v(&v).state, "ready");
}

/// Finding: a hand-over took the link, the platform's page and steps, the account and the agent as they stood when it
/// arrived. What the page said beside the button comes with it, and nothing is started when any of it is another by
/// then, or is not said.
#[test]
fn a_session_is_handed_what_the_page_showed_beside_the_button() {
    let w = W::new();
    let v = finals(&w, "hn");
    let piece = w.v(&v).piece;
    w.ok(json!({"do": "account_set", "platform": "hn", "account": "mine"}));
    w.ok(json!({"do": "fill_set", "agent": "claude", "model": "a-model", "effort": "high"}));
    // (the platform's file: the person's own, in the place of the shipped one)
    let file = |what: &str, to: &str| {
        let had = std::fs::read_to_string(w.own().join("hn.json"));
        let mut doc: Value =
            serde_json::from_str(had.as_deref().unwrap_or(platforms::SHIPPED[0].1)).unwrap();
        assert_eq!(doc["id"], "hn");
        doc[what] = json!(to);
        std::fs::create_dir_all(w.own()).unwrap();
        std::fs::write(w.own().join("hn.json"), doc.to_string()).unwrap();
    };
    let link = |to: &str| json!({"do": "piece_set", "id": piece, "link": to});
    let changes: [(&str, &dyn Fn()); 8] = [
        ("the piece's link", &|| {
            drop(w.ok(link("https://example.invalid/other")))
        }),
        ("the compose page", &|| {
            file("compose", "https://news.ycombinator.com/submit?other")
        }),
        ("the steps", &|| {
            file(
                "fill",
                "Other steps. Do not press the button that publishes.",
            )
        }),
        ("the account", &|| {
            w.ok(json!({"do": "account_set", "platform": "hn", "account": "another"}));
        }),
        ("the model", &|| {
            drop(w.ok(json!({"do": "fill_set", "model": "b-model"})))
        }),
        ("the effort", &|| {
            drop(w.ok(json!({"do": "fill_set", "effort": "low"})))
        }),
        ("the mode", &|| {
            drop(w.ok(json!({"do": "fill_set", "mode": "auto"})))
        }),
        ("the agent", &|| {
            drop(w.ok(json!({"do": "fill_set", "agent": "codex"})))
        }),
    ];
    for (what, change) in &changes {
        let drawn = w.press("version_fill", &v);
        change();
        let why = w.refused(drawn);
        assert!(why.contains("changed since you looked"), "{what}: {why}");
        assert!(
            w.stand.started.lock().unwrap().is_empty(),
            "{what}: a session was started"
        );
        assert_eq!(w.v(&v).state, "ready", "{what}");
    }
    // a page that does not say one of them: refused
    let whole = w.press("version_fill", &v);
    for k in ["link", "platform", "account", "agent"] {
        let mut b = whole.clone();
        b["seen"].as_object_mut().unwrap().remove(k);
        w.refused(b);
    }
    w.refused(json!({"do": "version_fill", "id": v, "at": w.v(&v).at}));
    assert!(w.stand.started.lock().unwrap().is_empty());
    // as it is shown now: started so, with the link, the page, the steps and the account it showed
    w.ok(whole);
    let started = w.stand.started.lock().unwrap()[0].clone();
    assert_eq!(started.0, "codex");
    assert_eq!(
        (
            &started.4["model"],
            &started.4["effort"],
            &started.4["mode"]
        ),
        (&json!("b-model"), &json!("low"), &json!("auto"))
    );
    for said in [
        "https://example.invalid/other",
        "submit?other",
        "Other steps.",
        "another",
    ] {
        assert!(started.2.contains(said), "{said}: {}", started.2);
    }
}

/// The link stands beside the version on its page and is sent with it: 「定稿」 of a version whose piece has had another
/// link since is refused. (One for a platform that takes no link goes whatever the link is.)
#[test]
fn final_is_said_of_the_link_that_was_shown() {
    let w = W::new();
    let p = w.piece("A thing", "What it does", "https://example.invalid/demo");
    let v = w.version(&p, "hn");
    w.ok(json!({"do": "version_set", "id": v, "title": "A title"}));
    let with = |v: &str, link: &str| {
        let mut b = w.press("version_ready", v);
        b["link"] = json!(link);
        b
    };
    let drawn = with(&v, "https://example.invalid/demo");
    w.ok(json!({"do": "piece_set", "id": p, "link": "https://example.invalid/other"}));
    let why = w.refused(drawn);
    assert!(why.contains("changed since you looked"), "{why}");
    assert_eq!(w.v(&v).state, "draft");
    w.ok(with(&v, "https://example.invalid/other"));
    assert_eq!(w.v(&v).state, "ready");
}

/// Finding: a file taken off a piece stayed on its versions, went out with them, and was nowhere to be seen on the page.
/// Each version says which of its files the piece has no more.
#[test]
fn a_file_the_piece_has_no_more_is_said_with_the_version_that_keeps_it() {
    let w = W::new();
    let (a, b) = (
        w.file("f-00000001", "one.png"),
        w.file("f-00000002", "two.png"),
    );
    let p = w.piece("A thing", "What it does", "");
    w.ok(json!({"do": "piece_set", "id": p, "files": [a.id, b.id]}));
    let v = w.version(&p, "xiaohongshu");
    let shown = || w.get()["pieces"][0]["versions"][0].clone();
    assert_eq!(shown()["files"], json!([a.id, b.id]));
    assert_eq!(shown()["files_out"], json!([]));
    w.ok(json!({"do": "piece_set", "id": p, "files": [b.id]}));
    assert_eq!(
        shown()["files"],
        json!([a.id, b.id]),
        "the version keeps what was chosen for it"
    );
    assert_eq!(
        shown()["files_out"],
        json!([{"id": a.id, "name": "one.png", "kind": a.kind, "v": a.version, "there": true}])
    );
    // (gone from 「页面和文件」 too: said so)
    w.stand.files.lock().unwrap().retain(|(_, f)| f.id != a.id);
    assert_eq!(
        shown()["files_out"],
        json!([{"id": a.id, "name": "", "kind": "", "v": "", "there": false}])
    );
    // taken off the version: nothing left to say
    w.ok(json!({"do": "version_set", "id": v, "files": [b.id]}));
    assert_eq!(
        (&shown()["files"], &shown()["files_out"]),
        (&json!([b.id]), &json!([]))
    );
}

/// A file chosen for a version and gone since: what was made final cannot go out as it was, so nothing is started; it is
/// said, and goes once it is taken off.
#[test]
fn a_version_whose_file_is_gone_is_not_handed_over() {
    let w = W::new();
    let (a, b) = (
        w.file("f-00000001", "one.png"),
        w.file("f-00000002", "two.png"),
    );
    let p = w.piece("A thing", "What it does", "");
    w.ok(json!({"do": "piece_set", "id": p, "files": [a.id, b.id]}));
    let v = w.version(&p, "xiaohongshu");
    w.ok(json!({"do": "version_set", "id": v, "title": "T", "text": "Words"}));
    w.ok(w.press("version_ready", &v));
    w.stand.files.lock().unwrap().retain(|(_, f)| f.id != a.id);
    let why = w.refused(w.press("version_fill", &v));
    assert!(why.contains("there no more"), "{why}");
    assert!(w.stand.started.lock().unwrap().is_empty());
    w.ok(w.press("version_back", &v));
    w.ok(json!({"do": "version_set", "id": v, "files": [b.id]}));
    w.ok(w.press("version_ready", &v));
    w.ok(w.press("version_fill", &v));
    assert_eq!(w.stand.started.lock().unwrap().len(), 1);
}

/// Finding: 「保存」 pressed on the model's draft with nothing changed made it the person's, so that no session could go on
/// with it. What changes nothing leaves the version as it is: its writer, the note beside it, and when it last changed.
#[test]
fn a_save_that_changes_nothing_leaves_the_version_its_writer_s() {
    let w = W::new();
    let (code, text) = w.session(
        "bot",
        "draft",
        json!({"title": "A thing", "say": "What it does"}),
    );
    assert_eq!(code, 0, "{text}");
    let p = w.get()["pieces"][0]["id"].as_str().unwrap().to_string();
    let write = |title: &str| {
        w.session(
            "bot",
            "version",
            json!({"piece": p, "to": "hn", "title": title}),
        )
    };
    assert_eq!(write("Show HN: a thing").0, 0);
    let v = w.get()["pieces"][0]["versions"][0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let was = w.v(&v);
    assert_eq!(was.by, "bot");
    w.ok(json!({"do": "version_set", "id": v, "at": was.at}));
    w.ok(json!({"do": "version_set", "id": v, "at": was.at, "title": " Show HN: a thing "}));
    assert_eq!(w.v(&v), was);
    assert_eq!(
        write("Show HN: a better thing").0,
        0,
        "the session may go on"
    );
    // (one that changes something is the person's)
    w.ok(json!({"do": "version_set", "id": v, "title": "Mine"}));
    assert_eq!(w.v(&v).by, "");
    assert_ne!(write("Show HN: again").0, 0);
}

/// A piece's form saved from an older window went over what another window had saved since. It says of which it is; and
/// what it does not name is kept.
#[test]
fn a_piece_changed_elsewhere_since_is_not_written_over() {
    let w = W::new();
    let p = w.piece("A thing", "What it does", "https://example.invalid/demo");
    let one = || w.get()["pieces"][0].clone();
    let drawn = one()["at"].as_f64().unwrap();
    w.ok(json!({"do": "piece_set", "id": p, "title": "A better title", "at": drawn}));
    assert!(
        one()["at"].as_f64().unwrap() > drawn,
        "another one by its time, however soon"
    );
    let why = w.refused(json!({"do": "piece_set", "id": p, "say": "Other words", "at": drawn}));
    assert!(why.contains("changed while you were changing it"), "{why}");
    assert_eq!(
        (&one()["title"], &one()["say"]),
        (&json!("A better title"), &json!("What it does"))
    );
    w.ok(json!({"do": "piece_set", "id": p, "say": "Other words", "at": one()["at"]}));
    assert_eq!(
        (&one()["title"], &one()["say"]),
        (&json!("A better title"), &json!("Other words"))
    );
    // (marked done and open again: another one each time, so a form from before says so too)
    let at = one()["at"].as_f64().unwrap();
    w.ok(json!({"do": "piece_done", "id": p}));
    assert!(one()["at"].as_f64().unwrap() > at);
}

/// The settings of the deck, where another window saves a change of its own just before this one's is written.
struct Meanwhile {
    stand: Arc<Stand>,
}

impl Around for Meanwhile {
    fn matters(&self) -> Vec<Matter> {
        self.stand.matters()
    }
    fn matter(&self, id: &str) -> Option<Matter> {
        self.stand.matter(id)
    }
    fn matter_of_folder(&self, f: &str) -> Option<Matter> {
        self.stand.matter_of_folder(f)
    }
    fn package(&self, m: &str) -> Option<Value> {
        self.stand.package(m)
    }
    fn files(&self, mid: &str) -> Vec<FileOf> {
        self.stand.files(mid)
    }
    fn start(
        &self,
        a: &str,
        c: &str,
        p: &str,
        t: &str,
        h: &Map<String, Value>,
    ) -> anyhow::Result<Option<String>> {
        self.stand.start(a, c, p, t, h)
    }
    fn settings(&self) -> Value {
        self.stand.settings()
    }
    fn settings_change(
        &self,
        change: &mut dyn FnMut(&mut Map<String, Value>),
    ) -> anyhow::Result<()> {
        self.stand.settings_change(&mut |mine| {
            mine.insert("fill".into(), json!({"agent": "claude", "model": "theirs"}));
        })?;
        self.stand.settings_change(change)
    }
    fn note(&self, t: &str, ok: bool) {
        self.stand.note(t, ok)
    }
    fn model_reads(&self) -> bool {
        true
    }
}

/// Finding: two windows changed one of the fill settings each, and the one saved first was lost: the other had read
/// the settings before. What is not named is kept as it stands when the change is written; a change refused changes
/// nothing.
#[test]
fn a_change_of_the_fill_settings_keeps_what_another_window_saved_meanwhile() {
    let w = W::new();
    let c = w.clock.clone();
    let p = Publish::new(
        w.p.book.clone(),
        Arc::new(move || *c.lock().unwrap()),
        Arc::new(Meanwhile {
            stand: w.stand.clone(),
        }),
        w.model.clone(),
    )
    .unwrap();
    let form = |k: &str, v: &str| Map::from_iter([(k.to_string(), json!(v))]);
    let made = p.fill_set(&form("effort", "high")).unwrap();
    let kept = json!({"agent": "claude", "model": "theirs", "effort": "high"});
    assert_eq!(Value::Object(made), kept);
    assert_eq!(w.stand.settings()["fill"], kept);
    assert!(p.fill_set(&form("model", "--not a model")).is_err());
    assert_eq!(
        w.stand.settings()["fill"],
        json!({"agent": "claude", "model": "theirs"})
    );
}
