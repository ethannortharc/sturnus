//! Platforms as files: the six shipped load without a fault; the person's own file wins by id; a faulty one is listed
//! with its faults and used for nothing; a link in the own layer is not followed; `amail publish platform new` writes a
//! starting file and never over one.

mod w;

use serde_json::{Value, json};
use sturnus_publish::platforms;
use w::W;

fn plat<'a>(all: &'a Value, id: &str) -> &'a Value {
    all["platforms"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == id)
        .unwrap_or_else(|| panic!("no {id}"))
}

fn shipped_text(id: &str) -> Value {
    let (_, text) = platforms::SHIPPED.iter().find(|(i, _)| *i == id).unwrap();
    serde_json::from_str(text).unwrap()
}

fn put_own(w: &W, id: &str, doc: &Value) {
    std::fs::create_dir_all(w.own()).unwrap();
    std::fs::write(
        w.own().join(format!("{id}.json")),
        serde_json::to_string_pretty(doc).unwrap(),
    )
    .unwrap();
}

#[test]
fn the_six_shipped_load_without_a_fault() {
    let w = W::new();
    let g = w.get();
    let ids: Vec<&str> = g["platforms"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["id"].as_str().unwrap())
        .collect();
    assert_eq!(
        ids,
        vec!["hn", "reddit", "x", "youtube", "xiaohongshu", "wechat-mp"]
    );
    for p in g["platforms"].as_array().unwrap() {
        assert_eq!(p["faults"], json!([]), "{}", p["id"]);
        assert_eq!(p["usable"], json!(true));
        assert_eq!(p["layer"], "shipped");
        assert!(p["compose"].as_str().unwrap().starts_with("https://"));
        assert!(
            p["fill"].as_str().unwrap().contains("Do not press"),
            "{}: fill ends before the last button",
            p["id"]
        );
    }
    assert_eq!(plat(&g, "youtube")["secrets"][0]["name"], "youtube_api_key");
    assert_eq!(plat(&g, "youtube")["secrets"][0]["set"], json!(false));
    assert_eq!(plat(&g, "xiaohongshu")["lang"], "zh");
    assert_eq!(plat(&g, "hn")["track"], "hn");
    assert_eq!(plat(&g, "x")["track"], "none");
    // the first picture is a cover, at the shape it is shown at in a list, where a file says so
    let cover = |id: &str| plat(&g, id)["takes"]["images"]["cover"].clone();
    assert_eq!(
        [cover("wechat-mp"), cover("youtube"), cover("xiaohongshu")],
        [json!(2.35), json!(1.7778), json!(0.0)]
    );
}

#[test]
fn an_own_file_wins_by_id_and_a_new_one_is_added() {
    let w = W::new();
    let mut hn = shipped_text("hn");
    hn["name"] = json!("Hacker News (mine)");
    hn["takes"]["title"]["most"] = json!(60);
    hn["something_later"] = json!({"kept": "and ignored"});
    put_own(&w, "hn", &hn);
    let mut mine = platforms::starting_file("lobsters");
    mine["name"] = json!("Lobsters");
    put_own(&w, "lobsters", &mine);
    let g = w.get();
    let h = plat(&g, "hn");
    assert_eq!(h["name"], "Hacker News (mine)");
    assert_eq!(h["layer"], "own");
    assert_eq!(h["takes"]["title"]["most"], json!(60));
    assert_eq!(h["usable"], json!(true), "{}", h["faults"]);
    assert_eq!(
        plat(&g, "lobsters")["usable"],
        json!(true),
        "{}",
        plat(&g, "lobsters")["faults"]
    );
    // the person's limit is the one held: a title of 61 characters is over it
    let p = w.piece("A piece", "What to say", "https://example.invalid/demo");
    let v = w.version(&p, "hn");
    w.ok(json!({"do": "version_set", "id": v, "title": "t".repeat(61)}));
    let why = w.refused(w.press("version_ready", &v));
    assert!(why.contains("61") && why.contains("60"), "{why}");
}

#[test]
fn how_the_numbers_come_is_said_as_they_are_read() {
    let w = W::new();
    // (a file of the person's own for YouTube that names no key: the reader needs it all the same)
    let mut yt = shipped_text("youtube");
    yt["secrets"] = json!([]);
    put_own(&w, "youtube", &yt);
    let said = |id: &str| plat(&w.get(), id)["numbers"].clone();
    assert_eq!(
        [said("hn"), said("youtube"), said("x")],
        [json!("day"), json!("key"), json!("hand")]
    );
    // (at fault: not read, whatever reader it names)
    let mut hn = shipped_text("hn");
    hn["post_url"] = json!("^https://(");
    put_own(&w, "hn", &hn);
    assert_eq!(said("hn"), json!("hand"));
    w.ok(json!({"do": "secret_set", "name": "youtube_api_key", "value": concat!("made-", "up-for-this")}));
    assert_eq!(said("youtube"), json!("day"));
}

#[test]
fn a_file_without_an_address_to_post_at_is_at_fault() {
    let w = W::new();
    let mut x = shipped_text("x");
    x["compose"] = json!("");
    put_own(&w, "x", &x);
    let g = w.get();
    let p = plat(&g, "x");
    assert_eq!(p["usable"], json!(false));
    assert!(
        p["faults"].to_string().contains("compose is the https"),
        "{}",
        p["faults"]
    );
}

#[test]
fn a_faulty_file_is_listed_with_its_faults_and_used_for_nothing() {
    let w = W::new();
    // (one that takes the place of a shipped one, and one of its own)
    let mut hn = shipped_text("hn");
    hn["track"] = json!({"kind": "https://example.invalid/steal"});
    hn["post_url"] = json!("^https://(");
    hn["takes"]["images"]["cover"] = json!(true);
    put_own(&w, "hn", &hn);
    std::fs::write(w.own().join("broken.json"), "{ not json").unwrap();
    std::fs::write(w.own().join("Not An Id.json"), "{}").unwrap();
    let g = w.get();
    let h = plat(&g, "hn");
    assert_eq!(h["usable"], json!(false));
    let faults: Vec<&str> = h["faults"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f.as_str().unwrap())
        .collect();
    assert!(
        faults.iter().any(|f| f.starts_with("track.kind")),
        "{faults:?}"
    );
    assert!(
        faults.iter().any(|f| f.starts_with("post_url")),
        "{faults:?}"
    );
    assert!(
        faults
            .iter()
            .any(|f| f.starts_with("takes.images.cover is a shape")),
        "{faults:?}"
    );
    let b = plat(&g, "broken");
    assert_eq!(b["usable"], json!(false));
    assert!(
        b["faults"][0].as_str().unwrap().contains("not JSON"),
        "{}",
        b["faults"]
    );
    assert_eq!(g["skipped"], json!(["Not An Id.json"]));
    // used for nothing: no version, no draft, no post
    let p = w.piece("A piece", "say", "");
    let why = w.refused(json!({"do": "version_add", "id": p, "platform": "hn"}));
    assert!(why.contains("fault"), "{why}");
    let why = w.refused(json!({"do": "version_add", "id": p, "platform": "broken"}));
    assert!(why.contains("fault"), "{why}");
    let (code, text) = w.session("claude-a", "platforms", json!({}));
    assert_eq!(code, 0);
    assert!(
        text.contains("hn (own") && text.contains("cannot be used"),
        "{text}"
    );
}

#[test]
fn a_link_in_the_own_layer_is_not_followed() {
    let w = W::new();
    std::fs::create_dir_all(w.own()).unwrap();
    // (a good file elsewhere, and a link to it in the person's own folder)
    let elsewhere = w.dir.path().join("elsewhere.json");
    let mut doc = platforms::starting_file("linked");
    doc["name"] = json!("Linked");
    std::fs::write(&elsewhere, doc.to_string()).unwrap();
    std::os::unix::fs::symlink(&elsewhere, w.own().join("linked.json")).unwrap();
    // (and one too large to be read)
    let mut big = platforms::starting_file("big");
    big["voice"] = json!("x".repeat(70 << 10));
    std::fs::write(w.own().join("big.json"), big.to_string()).unwrap();
    let g = w.get();
    let l = plat(&g, "linked");
    assert_eq!(l["usable"], json!(false));
    assert!(
        l["faults"][0].as_str().unwrap().contains("link"),
        "{}",
        l["faults"]
    );
    assert_eq!(l["name"], "", "nothing of the file a link leads to is read");
    let b = plat(&g, "big");
    assert!(
        b["faults"][0].as_str().unwrap().contains("KB"),
        "{}",
        b["faults"]
    );
}

#[test]
fn a_platform_file_is_started_and_never_written_over() {
    let w = W::new();
    let args = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let (said, code) = sturnus_publish::cli::run(
        Some("claude-a"),
        &w.work(),
        &args(&["platform", "new", "lobsters"]),
    );
    assert_eq!(code, 0, "{said}");
    let file = w.own().join("lobsters.json");
    let doc: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(doc["id"], "lobsters");
    assert_eq!(doc["format"], "sturnus.platform/1");
    std::fs::write(&file, "mine").unwrap();
    let (said, code) = sturnus_publish::cli::run(
        Some("claude-a"),
        &w.work(),
        &args(&["platform", "new", "lobsters"]),
    );
    assert_eq!(code, 1, "{said}");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "mine");
    // from a shipped one, its id put in
    let (_, code) = sturnus_publish::cli::run(
        Some("claude-a"),
        &w.work(),
        &args(&["platform", "new", "hn2", "--from", "hn"]),
    );
    assert_eq!(code, 0);
    let g = w.get();
    assert_eq!(
        plat(&g, "hn2")["usable"],
        json!(true),
        "{}",
        plat(&g, "hn2")["faults"]
    );
    // a link in the place of the file is not written through
    let target = w.dir.path().join("target.json");
    std::os::unix::fs::symlink(&target, w.own().join("via.json")).unwrap();
    let (_, code) = sturnus_publish::cli::run(
        Some("claude-a"),
        &w.work(),
        &args(&["platform", "new", "via"]),
    );
    assert_ne!(code, 0);
    assert!(!target.exists());
    for bad in ["../x", "A", ""] {
        let (_, code) = sturnus_publish::cli::run(
            Some("claude-a"),
            &w.work(),
            &args(&["platform", "new", bad]),
        );
        assert_eq!(code, 2, "{bad}");
    }
}

#[test]
fn switched_off_in_the_settings_amail_publish_says_so() {
    let w = W::new();
    std::fs::write(
        w.dir.path().join("conf/config.json"),
        json!({"plugins": {"publish": {"on": false}}}).to_string(),
    )
    .unwrap();
    let (said, code) =
        sturnus_publish::cli::run(Some("claude-a"), &w.work(), &["platforms".to_string()]);
    assert_eq!(code, 2);
    assert!(said.contains("switched off"), "{said}");
    let (_, code) = sturnus_publish::cli::run(
        Some("claude-a"),
        &w.work(),
        &["platform".into(), "new".into(), "x2".into()],
    );
    assert_eq!(code, 2);
    assert!(!w.own().join("x2.json").exists());
}
