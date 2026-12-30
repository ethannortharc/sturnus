//! The fourth independent review's findings, turned round: each test here failed before the mend and passes after. They are
//! about a version's pictures and video: which they are is part of what the person was shown, and what goes out is what the
//! page showed. (What the page itself draws, keeps and sends of them: `live.js`.)

mod w;

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Map, Value, json};
use sturnus_deck::api::{Ask, Model};
use sturnus_publish::{Around, FileOf, Matter, Publish, platforms};
use w::{MID, Said, Stand, W};

type Then = Mutex<Option<Box<dyn FnOnce() + Send>>>;

/// The deck, with something done by another hand the next time the matter's files are read: between that and what is written.
struct Between {
    stand: Arc<Stand>,
    then: Then,
}

impl Around for Between {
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
        let read = self.stand.files(mid);
        if let Some(then) = self.then.lock().unwrap().take() {
            then();
        }
        read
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
        self.stand.settings_change(change)
    }
    fn note(&self, t: &str, ok: bool) {
        self.stand.note(t, ok)
    }
    fn model_reads(&self) -> bool {
        true
    }
}

/// The model, with something done by another hand while it writes.
struct Writing {
    said: Arc<Said>,
    then: Then,
}

impl Model for Writing {
    fn ask(&self, prompt: &str, role: &str, how: &Ask) -> anyhow::Result<String> {
        if let Some(then) = self.then.lock().unwrap().take() {
            then();
        }
        self.said.ask(prompt, role, how)
    }
    fn can_search(&self, _role: &str) -> bool {
        false
    }
}

/// Publish on W's record, over the deck AROUND and the model MODEL.
fn over(w: &W, around: Arc<dyn Around>, model: Arc<dyn Model>) -> Publish {
    let c = w.clock.clone();
    let mut p = Publish::new(
        w.p.book.clone(),
        Arc::new(move || *c.lock().unwrap()),
        around,
        model,
    )
    .unwrap();
    p.own = w.p.own.clone();
    p.model_wait = 5.0;
    p
}

/// THEN done by another hand between a look at the matter's files and what is written after it.
fn between(w: &W, then: impl FnOnce() + Send + 'static) -> Publish {
    let around = Arc::new(Between {
        stand: w.stand.clone(),
        then: Mutex::new(Some(Box::new(then))),
    });
    over(w, around, w.model.clone())
}

/// Until no model is writing.
fn wait(p: &Publish) {
    let end = Instant::now() + Duration::from_secs(10);
    while !p.drafting_none() {
        assert!(Instant::now() < end, "the drafts never ended");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn asked(kind: &str, cwd: String, body: Value) -> sturnus_mail::answered::Asked {
    sturnus_mail::answered::Asked {
        id: "0".repeat(32),
        kind: format!("publish-{kind}"),
        from: "claude-a".into(),
        cwd,
        body,
    }
}

/// The file ID given again: another picture, under the same id.
fn again(stand: &Stand, id: &str) {
    for (_, f) in stand.files.lock().unwrap().iter_mut() {
        if f.id == id {
            f.version += "+";
        }
    }
}

/// A piece with FILES and a version of it for PLATFORM, with words in it and the piece's files: (the piece, the version).
fn with_files(w: &W, platform: &str, files: &[&str]) -> (String, String) {
    let p = w.ok(
        json!({"do": "piece_add", "matter": MID, "title": "T", "say": "s", "files": files}),
    )["id"]
        .as_str()
        .unwrap()
        .to_string();
    let v = w.version(&p, platform);
    w.ok(json!({"do": "version_set", "id": v, "title": "标题", "text": "正文"}));
    (p, v)
}

/// A picture given again keeps its id: what an older page showed is another picture, and is not made final nor handed
/// over by it.
#[test]
fn a_picture_given_again_is_another_picture() {
    let w = W::new();
    let one = w.file("f-00000001", "one.png").id;
    let (_, v) = with_files(&w, "xiaohongshu", &[&one]);
    let drawn = w.press("version_ready", &v);
    again(&w.stand, &one);
    let why = w.refused(drawn);
    assert!(why.contains("changed since you looked"), "{why}");
    assert_eq!(w.v(&v).state, "draft");
    // (a page that does not say what it showed is refused too)
    w.refused(json!({"do": "version_ready", "id": v, "at": w.v(&v).at}));
    w.ok(w.press("version_ready", &v));
    let drawn = w.press("version_fill", &v);
    again(&w.stand, &one);
    let why = w.refused(drawn);
    assert!(why.contains("changed since you looked"), "{why}");
    assert_eq!(
        (
            w.v(&v).state.as_str(),
            w.stand.started.lock().unwrap().len()
        ),
        ("ready", 0)
    );
    w.ok(w.press("version_fill", &v));
    assert_eq!(w.stand.started.lock().unwrap().len(), 1);
}

/// What the session is told of is what was looked at: a picture given again just after is not slipped in.
#[test]
fn the_session_is_given_the_files_that_were_looked_at() {
    let w = W::new();
    let one = w.file("f-00000001", "one.png");
    let (_, v) = with_files(&w, "xiaohongshu", &[&one.id]);
    w.ok(w.press("version_ready", &v));
    let ask = w.press("version_fill", &v);
    let stand = w.stand.clone();
    let p = between(&w, move || {
        for (_, f) in stand.files.lock().unwrap().iter_mut() {
            f.path = "/x/another.png".into();
        }
    });
    p.version_fill(&v, ask["at"].as_f64(), &ask["seen"])
        .expect("handed over");
    let told = w.stand.started.lock().unwrap()[0].2.clone();
    assert!(
        told.contains(&one.path) && !told.contains("another.png"),
        "{told}"
    );
}

/// The person chose the pictures of a new version and wrote nothing in it yet: it is theirs, and no session writes it over.
/// One the model could write nothing into is nobody's still.
#[test]
fn pictures_chosen_are_the_person_s_doing() {
    let w = W::new();
    let files = [
        w.file("f-00000001", "one.png").id,
        w.file("f-00000002", "two.png").id,
    ];
    let p = w.ok(json!({"do": "piece_add", "matter": MID, "title": "T", "say": "s", "files": files}))["id"]
        .as_str()
        .unwrap()
        .to_string();
    let write = |to: &str| {
        w.session("claude-a", "version", json!({"piece": p, "to": to, "title": "Of a session", "text": "Its words", "files": ["one.png"]}))
    };
    let v = w.version(&p, "xiaohongshu");
    w.later(5.0);
    w.ok(json!({"do": "version_set", "id": v, "files": [files[1]], "at": w.v(&v).at}));
    let (code, said) = write("xiaohongshu");
    assert!(code == 1 && said.contains("the person"), "{code} {said}");
    assert_eq!(
        (w.v(&v).title.as_str(), &w.v(&v).files),
        ("", &vec![files[1].clone()])
    );
    // (nor is it given to the model, by whose name it would be nobody's again, unless they say so)
    let ask = |sure: Value| {
        w.ok(json!({"do": "versions_draft", "id": p, "platforms": ["xiaohongshu"], "sure": sure}))
    };
    let r = ask(json!({}));
    assert_eq!(
        (&r["begun"], &r["left"]),
        (
            &json!([]),
            &json!([{"platform": "xiaohongshu", "why": "person"}])
        )
    );
    assert_eq!(
        ask(json!({"xiaohongshu": w.v(&v).at}))["begun"],
        json!(["xiaohongshu"])
    );
    wait(&w.p);
    // added and left as it was: a session may write it, also after the model could not
    let mp = w.version(&p, "wechat-mp");
    w.later(5.0);
    w.ok(json!({"do": "versions_draft", "id": p, "platforms": ["wechat-mp"]}));
    wait(&w.p);
    assert!(!w.v(&mp).note.is_empty() && w.v(&mp).empty());
    let (code, said) = write("wechat-mp");
    assert_eq!(code, 0, "{said}");
    assert_eq!(w.v(&mp).title, "Of a session");
}

/// A session's piece and its versions are made at once: where a version cannot be written, no piece is left behind.
#[test]
fn a_piece_is_made_with_its_versions_or_not_at_all() {
    let w = W::new();
    w.p.book
        .tx(|c| {
            Ok(c.execute_batch(
                "CREATE TRIGGER no_x BEFORE INSERT ON pb_versions WHEN NEW.platform = 'x' BEGIN SELECT RAISE(ABORT, 'full'); END;",
            )?)
        })
        .unwrap();
    let draft = |to: Value| {
        w.session(
            "claude-a",
            "draft",
            json!({"title": "T", "say": "s", "to": to}),
        )
    };
    assert_ne!(draft(json!(["hn", "x"])).0, 0);
    assert!(w.get()["pieces"].as_array().unwrap().is_empty());
    assert_eq!(draft(json!(["hn"])).0, 0);
    assert_eq!(
        w.get()["pieces"][0]["versions"].as_array().unwrap().len(),
        1
    );
}

/// What is written goes by the piece as it is then, not as it was when the files were read: its link where a version is made
/// final, whether it is still open and which files it has where a session writes one.
#[test]
fn what_is_written_goes_by_the_piece_as_it_is_then() {
    let w = W::new();
    let piece = w.piece("A thing", "What it does", "https://example.invalid/one");
    let v = w.version(&piece, "hn");
    w.ok(json!({"do": "version_set", "id": v, "title": "T", "text": "Words"}));
    let ask = w.press("version_ready", &v);
    let changed = |form: Value| {
        let (p, piece) = (w.p.clone(), piece.clone());
        move || {
            p.piece_set(&piece, form.as_object().unwrap())
                .expect("the person's change");
        }
    };
    let p = between(&w, changed(json!({"link": "https://example.invalid/two"})));
    assert!(
        p.version_ready(&v, ask["at"].as_f64(), &ask["seen"])
            .is_err()
    );
    assert_eq!(w.v(&v).state, "draft");
    w.ok(w.press("version_ready", &v));
    // the piece's files changed as a session writes a new version: it goes out with those it has now
    let one = w.file("f-00000001", "one.png").id;
    let body =
        |to: &str| json!({"piece": piece, "to": to, "title": "Of a session", "text": "Its words"});
    let p = between(&w, changed(json!({"files": [one]})));
    let said = p.asked_answer(&asked("version", w.work(), body("xiaohongshu")));
    assert_eq!(said["code"], 0, "{said}");
    let of = |platform: &str| {
        let g = w.get();
        let vs = g["pieces"][0]["versions"].as_array().unwrap().clone();
        vs.into_iter().find(|v| v["platform"] == platform)
    };
    assert_eq!(of("xiaohongshu").unwrap()["files"], json!([one]));
    // the piece's link taken away as a session writes for a platform that needs one: that it lacks it is said
    let p = between(&w, changed(json!({"link": ""})));
    let linkless = json!({"piece": piece, "to": "reddit", "title": "Of a session", "where": "r/test", "files": []});
    let said = p.asked_answer(&asked("version", w.work(), linkless));
    assert!(
        said["code"] == 0 && said["text"].as_str().unwrap().contains("Still to mend"),
        "{said}"
    );
    // marked done as a session writes: nothing is written any more
    let (q, id) = (w.p.clone(), piece.clone());
    let p = between(&w, move || {
        q.piece_state(&id, "done").expect("the person's done");
    });
    let said = p.asked_answer(&asked("version", w.work(), body("wechat-mp")));
    assert!(
        said["code"] == 1 && said["text"].as_str().unwrap().contains("done or dropped"),
        "{said}"
    );
    assert!(of("wechat-mp").is_none());
}

/// How a version is shown comes from its platform's file: made final by a page that showed it by another, it is refused.
#[test]
fn a_platform_s_file_changed_since_is_not_what_was_shown() {
    let w = W::new();
    let v = w.version(&w.piece("One", "Say", ""), "hn");
    w.ok(json!({"do": "version_set", "id": v, "title": "T", "text": "Words"}));
    let drawn = w.press("version_ready", &v);
    let mut own: Value = serde_json::from_str(include_str!("../platforms/hn.json")).unwrap();
    own["takes"]["title"]["most"] = json!(70);
    std::fs::create_dir_all(w.own()).unwrap();
    std::fs::write(w.own().join("hn.json"), own.to_string()).unwrap();
    let why = w.refused(drawn);
    assert!(why.contains("changed since you looked"), "{why}");
    // (nor by a page that does not say what it showed: one of the program before, open since)
    let now = w.press("version_ready", &v);
    for (part, say) in [
        ("platform", "before the program was brought up to date"),
        ("link", "changed since you looked"),
    ] {
        let mut old = now.clone();
        old["seen"].as_object_mut().unwrap().remove(part);
        let why = w.refused(old);
        assert!(why.contains(say), "{part}: {why}");
    }
    let mut old = now.clone();
    old.as_object_mut().unwrap().remove("seen");
    w.refused(old);
    assert_eq!(w.v(&v).state, "draft");
    w.ok(now);
}

/// What a platform does not take is not kept of what a session writes, and the session is told so.
#[test]
fn what_a_platform_does_not_take_is_said_and_not_kept() {
    let w = W::new();
    let p = w.piece("One", "Say", "");
    let (code, said) = w.session(
        "claude-a",
        "version",
        json!({"piece": p, "to": "x", "title": "A title", "summary": "In short", "text": "Words", "tags": ["one"]}),
    );
    assert!(
        code == 0 && said.contains("Not kept, for x takes none: title, summary."),
        "{said}"
    );
    let g = w.get();
    let v = &g["pieces"][0]["versions"][0];
    assert_eq!(
        (&v["title"], &v["summary"], &v["text"], &v["tags"]),
        (&json!(""), &json!(""), &json!("Words"), &json!(["one"]))
    );
}

/// Tags that are words of a thread stand in its first post: they are counted there, and handed over there. Those that go
/// into a field of their own are given as that takes them.
#[test]
fn tags_go_where_the_platform_has_them() {
    let w = W::new();
    let p = w.piece("One", "Say", "");
    let x = w.version(&p, "x");
    let set = |text: String, tags: Value| {
        w.ok(json!({"do": "version_set", "id": x, "text": text, "tags": tags}));
        let g = w.get();
        let vs = g["pieces"][0]["versions"].as_array().unwrap().clone();
        vs.into_iter().find(|v| v["platform"] == "x").unwrap()["check"].clone()
    };
    // (`\n\n#one #two` is 11 characters more)
    let two = json!(["#one", "two"]);
    let c = set(format!("{}\n---\nMore", "a".repeat(269)), two.clone());
    assert_eq!(c["over"], json!([]));
    let c = set(format!("{}\n---\nMore", "a".repeat(270)), two.clone());
    assert_eq!(
        (&c["over"][0]["post"], &c["over"][0]["n"]),
        (&json!(1), &json!(281))
    );
    set("First\n---\nMore".into(), two);
    w.ok(w.press("version_ready", &x));
    w.ok(w.press("version_fill", &x));
    let yt = w.version(&p, "youtube");
    let film = w.file("f-00000001", "film.mp4").id;
    w.ok(json!({"do": "version_set", "id": yt, "title": "T", "tags": "a b, #c", "files": [film]}));
    w.ok(w.press("version_ready", &yt));
    w.ok(w.press("version_fill", &yt));
    let told = w.stand.started.lock().unwrap();
    assert!(
        told[0].2.contains("First\n\n#one #two\n") && !told[0].2.contains("Tags"),
        "{}",
        told[0].2
    );
    assert!(told[1].2.contains("a b, c"), "{}", told[1].2);
}

/// Lines that part the posts of a thread are no post: nothing but those is no text.
#[test]
fn a_thread_of_nothing_is_no_text() {
    let w = W::new();
    let x = w.version(&w.piece("One", "Say", ""), "x");
    w.ok(json!({"do": "version_set", "id": x, "text": "---\n\n---"}));
    let why = w.refused(w.press("version_ready", &x));
    assert!(why.contains("text"), "{why}");
    w.ok(json!({"do": "version_set", "id": x, "text": "---\nOne"}));
    w.ok(w.press("version_ready", &x));
}

/// The numbers the model writes by are those the version goes out with, whatever is done to the project's files while it
/// writes; one that is there no more keeps its number.
#[test]
fn the_model_s_numbers_are_the_version_s() {
    let w = W::new();
    let ids: Vec<String> = [
        ("f-00000001", "one.png"),
        ("f-00000002", "two.png"),
        ("f-00000003", "three.png"),
    ]
    .iter()
    .map(|(id, n)| w.file(id, n).id)
    .collect();
    let p = w.ok(json!({"do": "piece_add", "matter": MID, "title": "T", "say": "s", "files": ids}))
        ["id"]
        .as_str()
        .unwrap()
        .to_string();
    let say = |w: &W| {
        let a = json!({"title": "标题", "text": "正文\n\n（图 3：三）", "summary": "摘要"});
        w.model.answers.lock().unwrap().push_back(Ok(a.to_string()));
    };
    say(&w);
    let stand = w.stand.clone();
    let model = Arc::new(Writing {
        said: w.model.clone(),
        then: Mutex::new(Some(Box::new(move || {
            stand
                .files
                .lock()
                .unwrap()
                .retain(|(_, f)| f.id != "f-00000001");
        }))),
    });
    let q = over(&w, w.stand.clone(), model);
    q.draft_begin(&p, &["wechat-mp".to_string()], &[])
        .expect("begun");
    wait(&q);
    let live = || {
        let g = w.get();
        g["pieces"][0]["versions"][0].clone()
    };
    assert_eq!(live()["files"], json!(ids));
    // (drafted again, with the first one gone)
    say(&w);
    w.ok(json!({"do": "versions_draft", "id": p, "platforms": ["wechat-mp"]}));
    wait(&w.p);
    let told = w.model.asked.lock().unwrap().last().unwrap().0.clone();
    assert!(
        told.contains("in their order: 1 (there no more); 2 two.png; 3 three.png\n"),
        "{told}"
    );
}

/// A file of the project's folder is listed while it is there: moved or taken away it is none, as 「页面和文件」 has it.
#[test]
fn a_file_gone_from_the_folder_is_none() {
    use sturnus_deck::files::store::Item;
    let dir = tempfile::tempdir().unwrap();
    let top = dir.path().canonicalize().unwrap();
    std::fs::write(top.join("shot.png"), b"one").unwrap();
    let item = |place: &str, path: &str, copy: &str| Item {
        id: "f-00000001".into(),
        matter: MID.into(),
        name: "Shot".into(),
        note: String::new(),
        file: "shot.png".into(),
        kind: "image/png".into(),
        size: 3,
        place: place.into(),
        path: path.into(),
        made: 1.0,
        at: 1.0,
        by: "you".into(),
        given: String::new(),
        pin: false,
        copy: copy.into(),
    };
    let copies = top.join("copies");
    let of = |folder: Option<&str>| {
        sturnus_publish::routes::listed(item("folder", "shot.png", ""), folder, &copies)
    };
    let at = top.to_string_lossy().into_owned();
    let there = of(Some(&at)).unwrap();
    assert!(
        there.path.ends_with("shot.png") && !there.version.is_empty() && there.kind == "image",
        "{there:?}"
    );
    std::fs::rename(top.join("shot.png"), top.join("moved.png")).unwrap();
    assert!(of(Some(&at)).is_none() && of(None).is_none() && of(Some("no folder")).is_none());
    // (a kept one is its copy, wherever the folder is)
    let kept = sturnus_publish::routes::listed(item("kept", "", "f-0000000a"), None, &copies);
    assert_eq!(kept.unwrap().version, "f-0000000a");
}

/// A tag's mark is one of those there are; a file without one says nothing of it.
#[test]
fn a_platform_s_file_says_how_its_tags_stand() {
    let w = W::new();
    std::fs::create_dir_all(w.own()).unwrap();
    let write = |mark: Value| {
        let mut f = platforms::starting_file("mine");
        f["takes"]["tags"] = json!({"most": 3, "mark": mark});
        std::fs::write(w.own().join("mine.json"), f.to_string()).unwrap();
        platforms::one(&w.own(), "mine").unwrap()
    };
    let tags = ["a b".to_string(), "c".to_string()];
    assert_eq!(
        platforms::tags_words(&write(json!("#")).takes, &tags),
        "#a b #c"
    );
    assert_eq!(
        platforms::tags_words(&write(Value::Null).takes, &tags),
        "a b, c"
    );
    for bad in [json!("@"), json!(5), json!("##")] {
        let p = write(bad);
        assert!(
            !p.usable() && p.faults[0].contains("mark"),
            "{:?}",
            p.faults
        );
    }
}

/// A file named that is gone by the time the version is written: nothing is written, neither the version nor the piece's
/// files, and no day's count goes up.
#[test]
fn a_file_gone_as_it_is_named_is_written_nowhere() {
    let w = W::new();
    let piece = w.piece("A thing", "What it does", "");
    let one = w.file("f-00000001", "one.png").id;
    let stand = w.stand.clone();
    let gone = one.clone();
    let p = between(&w, move || {
        stand.files.lock().unwrap().retain(|(_, f)| f.id != gone);
    });
    let body = json!({"piece": piece, "to": "xiaohongshu", "title": "T", "text": "x", "files": ["one.png"]});
    let said = p.asked_answer(&asked("version", w.work(), body));
    let text = said["text"].as_str().unwrap();
    assert!(
        said["code"] == 1 && text.contains(&one) && text.contains("nothing was written"),
        "{said}"
    );
    let g = w.get();
    assert_eq!(g["pieces"][0]["versions"], json!([]), "{g}");
    assert_eq!(g["pieces"][0]["files"], json!([]), "{g}");
}

/// A file handed in under a name that was taken is kept beside the first, with a number: the name alone does not say which
/// of the two is meant, and is not guessed at. By its id, or by the whole of its own name, one is.
#[test]
fn a_name_that_was_taken_is_not_guessed_at() {
    let w = W::new();
    let piece = w.piece("A thing", "What it does", "");
    let long = "a picture whose name is forty letters.png";
    for (n, name) in [
        "photo.png",
        "photo.png 2",
        "photo.png 20",
        "cover 3.png",
        &long[..40],
        &format!("{} 2", &long[..38]),
    ]
    .iter()
    .enumerate()
    {
        w.file(&format!("f-0000000{n}"), name);
    }
    for (_, f) in w.stand.files.lock().unwrap().iter_mut() {
        f.kind = "image".into();
    }
    let ask = |file: &str| {
        w.p.asked_answer(&asked(
            "version",
            w.work(),
            json!({"piece": piece, "to": "xiaohongshu", "title": "T", "text": "x", "files": [file]}),
        ))
    };
    for (file, both) in [
        ("photo.png", ["f-00000000", "f-00000001"]),
        (&long[..40], ["f-00000004", "f-00000005"]),
    ] {
        let said = ask(file);
        let text = said["text"].as_str().unwrap();
        assert!(
            said["code"] == 1 && both.iter().all(|id| text.contains(id)),
            "{said}"
        );
        assert!(!text.contains("f-00000002"), "{said}");
    }
    assert_eq!(w.get()["pieces"][0]["versions"], json!([]));
    for (file, id) in [
        ("photo.png 2", "f-00000001"),
        ("cover 3.png", "f-00000003"),
        ("f-00000000", "f-00000000"),
    ] {
        let said = ask(file);
        assert_eq!(said["code"], 0, "{said}");
        assert_eq!(
            w.get()["pieces"][0]["versions"][0]["files"],
            json!([id]),
            "{file}"
        );
    }
}

/// A tag is kept without the marks before it, however many, so that what is shown, copied and handed over is one and the
/// same; and tags that are words of a post need one to stand in.
#[test]
fn a_tag_read_again_is_the_same_tag() {
    let w = W::new();
    let v = w.version(&w.piece("One", "Say", ""), "x");
    w.ok(json!({"do": "version_set", "id": v, "text": "Words", "tags": "# # #cat, ＃red   panda, ## ,#＃ #"}));
    assert_eq!(w.v(&v).tags, ["cat", "red panda"]);
    let kept = sturnus_publish::routes::tags_kept(&w.v(&v).tags)
        .ok()
        .unwrap();
    assert_eq!(kept, w.v(&v).tags);
    let mut p: Value = serde_json::from_str(include_str!("../platforms/x.json")).unwrap();
    p["takes"]["text"]["needed"] = json!(false);
    std::fs::create_dir_all(w.own()).unwrap();
    std::fs::write(w.own().join("x.json"), p.to_string()).unwrap();
    w.ok(json!({"do": "version_set", "id": v, "text": "---"}));
    let why = w.refused(w.press("version_ready", &v));
    assert!(why.contains("text"), "{why}");
}

/// A platform's limits changed since a version was made final: it is not handed over past them.
#[test]
fn what_is_final_is_held_against_the_limits_there_are() {
    let w = W::new();
    let v = w.version(&w.piece("One", "Say", ""), "x");
    w.ok(json!({"do": "version_set", "id": v, "text": "Twelve chars"}));
    w.ok(w.press("version_ready", &v));
    let mut p: Value = serde_json::from_str(include_str!("../platforms/x.json")).unwrap();
    p["takes"]["text"]["most"] = json!(10);
    std::fs::create_dir_all(w.own()).unwrap();
    std::fs::write(w.own().join("x.json"), p.to_string()).unwrap();
    let why = w.refused(w.press("version_fill", &v));
    assert!(
        why.contains("post 1 is 12 characters, 10 at most") && why.contains("back to a draft"),
        "{why}"
    );
    assert_eq!(w.v(&v).state, "ready");
    assert!(w.stand.started.lock().unwrap().is_empty());
}
