//! A patch laid over a package (`apply`), and the part a file of the repository belongs to (`place`), on the sample
//! (`sample.json`).

use std::path::Path;

use serde_json::{Value, json};
use sturnus_package::{FORMAT, PATCH, apply, check, item_id, place};

fn sample() -> Value {
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/sample.json");
    serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
}

fn ok(doc: &Value, patch: Value) -> Value {
    match apply(doc, &patch) {
        Ok(d) => d,
        Err(f) => panic!("refused: {f:?}"),
    }
}

fn ids(d: &Value, list: &str) -> Vec<String> {
    d[list]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| item_id(list, x))
        .collect()
}

#[test]
fn a_patch_of_every_kind_of_entry_is_laid_over_the_sample() {
    let doc = sample();
    let got = ok(
        &doc,
        json!({
            "format": PATCH, "rev": "f33f64d",
            "about": {"runs": "一个程序，加一个页面。", "aka": null, "stack": ["SQLite", "tokio"]},
            "parts": {"set": [
                {"id": "core", "does": "回答页面的请求，也记下来。", "owns": null,
                 "gives": [{"id": "core.state", "name": "GET /api/state", "form": "http", "sig": "→ JSON",
                            "does": "页面的状态。"},
                           {"id": "core.act", "name": "POST /api/act", "form": "http", "sig": "JSON → JSON",
                            "does": "做一件事。"}]},
                {"id": "cli", "kind": "module", "layer": "网页", "title": "命令", "does": "在终端里用。",
                 "code": "src/cli.rs", "note": null}],
                      "drop": ["db"]},
            "links": {"set": [{"from": "web", "to": "core", "kind": "call", "what": "取状态和做事"},
                              {"from": "cli", "to": "core", "kind": "call", "what": "做事", "via": "core.act"}],
                      "drop": ["core>db:write"]},
            "features": {"set": [{"id": "f.see", "state": "doing", "since": null}]},
            "issues": {"set": [{"id": "i.one", "title": "慢", "kind": "limit", "state": "open", "at": ["core"]}]},
            "unsure": ["web"], "note": "加了命令行，去掉了记录库",
        }),
    );
    let mut want = doc.clone();
    want["about"]["rev"] = json!("f33f64d");
    want["about"]["runs"] = json!("一个程序，加一个页面。");
    want["about"]["stack"] = json!(["SQLite", "tokio"]);
    want["about"].as_object_mut().unwrap().shift_remove("aka");
    let core = want["parts"][2].as_object_mut().unwrap();
    core.insert("does".into(), json!("回答页面的请求，也记下来。"));
    core.shift_remove("owns");
    core["gives"].as_array_mut().unwrap().push(
        json!({"id": "core.act", "name": "POST /api/act", "form": "http", "sig": "JSON → JSON",
                     "does": "做一件事。"}),
    );
    want["parts"].as_array_mut().unwrap().remove(5);
    want["parts"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id": "cli", "kind": "module", "layer": "网页",
        "title": "命令", "does": "在终端里用。", "code": "src/cli.rs"}));
    want["links"][1]["what"] = json!("取状态和做事");
    want["links"].as_array_mut().unwrap().remove(3);
    want["links"].as_array_mut().unwrap().push(
        json!({"from": "cli", "to": "core", "kind": "call", "what": "做事", "via": "core.act"}),
    );
    want["features"][0]["state"] = json!("doing");
    want["features"][0]
        .as_object_mut()
        .unwrap()
        .shift_remove("since");
    want["issues"] =
        json!([{"id": "i.one", "title": "慢", "kind": "limit", "state": "open", "at": ["core"]}]);
    assert_eq!(got, want);
    // (field by field, in the item's own order: a field laid over keeps its place, a new one comes last)
    assert_eq!(
        got["parts"][2]
            .as_object()
            .unwrap()
            .keys()
            .collect::<Vec<_>>(),
        ["id", "kind", "layer", "title", "does", "gives"]
    );
    // (`unsure` and `note` are no part of a package; and the result is a good one)
    assert!(got.get("unsure").is_none() && got.get("note").is_none());
    assert_eq!(check(&got).0, Vec::<String>::new());
    // (the document given is not changed)
    assert_eq!(doc, sample());
}

#[test]
fn a_list_inside_an_item_is_replaced_whole_and_null_takes_a_field_off() {
    let got = ok(
        &sample(),
        json!({"format": PATCH, "parts": {"set": [{"id": "web", "gives": [], "code": null}]}}),
    );
    assert_eq!(
        got["parts"][1],
        json!({"id": "web", "kind": "module", "layer": "网页", "title": "网页", "does": "画出页面。", "gives": []})
    );
}

#[test]
fn order_puts_the_named_first_and_passes_over_what_is_not_there() {
    let got = ok(
        &sample(),
        json!({"format": PATCH,
               "parts": {"order": ["db", "ghost", "base"]},
               "links": {"order": ["core>db:write", "you>web:call"], "drop": ["nobody>none:call"]},
               "features": {"drop": ["f.none"]}}),
    );
    assert_eq!(
        ids(&got, "parts"),
        ["db", "base", "you", "web", "core", "core.rules"]
    );
    assert_eq!(
        ids(&got, "links"),
        [
            "core>db:write",
            "you>web:call",
            "web>core:call",
            "core>base:call"
        ]
    );
    assert_eq!(got["features"], sample()["features"]);
    // (a new item can be put in its place in the same patch: set, then drop, then order)
    let got = ok(
        &sample(),
        json!({"format": PATCH, "deploys": {"set": [{"id": "nas", "title": "NAS", "kind": "stack", "where": "x"}],
                                            "order": ["nas"]}}),
    );
    assert_eq!(ids(&got, "deploys"), ["nas", "mac"]);
}

#[test]
fn a_link_is_named_by_its_ends_and_kind() {
    let got = ok(
        &sample(),
        json!({"format": PATCH, "links": {"set": [{"from": "core", "to": "db", "kind": "write", "via": "x",
                                                    "what": null}],
                                          "drop": ["you>web:call"]}}),
    );
    assert_eq!(
        got["links"],
        json!([{"from": "web", "to": "core", "kind": "call", "what": "取状态", "via": "core.state"},
               {"from": "core", "to": "base", "kind": "call", "what": "找路径"},
               {"from": "core", "to": "db", "kind": "write", "via": "x"}])
    );
}

/// A link's entry may name it as `drop` names one, by an id written `from>to:kind` (what a model asked for a patch
/// writes), alone or beside the three fields: the link it is laid over is the same, and no `id` is kept in a link.
#[test]
fn a_link_s_entry_may_name_it_by_its_id() {
    let got = ok(
        &sample(),
        json!({"format": PATCH, "links": {"set": [
            {"id": "web>core:call", "what": "取状态和列表"},
            {"id": "core>db:read", "from": "core", "to": "db", "kind": "read", "what": "读回来"},
            {"id": "core.rules>base:call", "what": "找路径"}]}}),
    );
    assert_eq!(
        got["links"],
        json!([{"from": "you", "to": "web", "kind": "call", "what": "看和说"},
               {"from": "web", "to": "core", "kind": "call", "what": "取状态和列表", "via": "core.state"},
               {"from": "core", "to": "base", "kind": "call", "what": "找路径"},
               {"from": "core", "to": "db", "kind": "write", "what": "记下来"},
               {"from": "core", "to": "db", "kind": "read", "what": "读回来"},
               {"from": "core.rules", "to": "base", "kind": "call", "what": "找路径"}])
    );
    let (faults, _) = check(&got);
    assert!(faults.is_empty(), "{faults:?}");
}

#[test]
fn a_patch_with_nothing_but_its_format_changes_only_the_format() {
    let mut first = sample();
    first["format"] = json!("sturnus.package/1");
    let got = ok(&first, json!({"format": PATCH, "note": "档案不用改"}));
    assert_eq!(got, sample());
    assert_eq!(got["format"], FORMAT);
    // (laid over nothing: what the patch says, and the format)
    assert_eq!(
        ok(&json!({}), json!({"format": PATCH, "rev": "abc1234"})),
        json!({"format": FORMAT, "about": {"rev": "abc1234"}})
    );
}

#[test]
fn a_patch_not_as_its_form_says_is_refused_whole() {
    let cases = [
        (json!([1]), vec!["the patch is no object"]),
        (
            json!({}),
            vec!["`format` is not \"sturnus.package.patch/1\""],
        ),
        (
            json!({"format": "sturnus.package/2"}),
            vec!["`format` is not \"sturnus.package.patch/1\""],
        ),
        (
            json!({"format": PATCH, "deploy": {}, "flows": {"set": []}}),
            vec!["`deploy` is not a part of a patch"],
        ),
        (json!({"format": PATCH, "rev": 7}), vec!["`rev` is no text"]),
        (
            json!({"format": PATCH, "about": "x"}),
            vec!["`about` is no object"],
        ),
        (
            json!({"format": PATCH, "parts": []}),
            vec!["`parts` is no object of `set`, `drop`, `order`"],
        ),
        (
            json!({"format": PATCH, "parts": {"add": []}}),
            vec!["`parts.add` is none of `set`, `drop`, `order`"],
        ),
        (
            json!({"format": PATCH, "parts": {"set": {"id": "x"}}}),
            vec!["`parts.set` is no list"],
        ),
        (
            json!({"format": PATCH, "issues": {"set": [3, {"title": "x"}, {"id": ""}, {"id": "i"}]}}),
            vec![
                "`issues.set[0]` is no object",
                "`issues.set[1]` names no item: it has no `id`",
                "`issues.set[2]` names no item: it has no `id`",
            ],
        ),
        (
            json!({"format": PATCH, "links": {"set": [{"from": "a", "to": "b"}, {"id": "a>b"}, {"id": "ab:call"},
                                                      {"id": ">b:call"}, {"id": 3, "from": "a", "to": "b", "kind": "call"},
                                                      {"id": "a>b:call", "to": "c"}, {"id": "a>b:call", "kind": 1},
                                                      {"id": "a>b:call", "from": "a", "to": "b", "kind": "call"},
                                                      {"id": "a>b:call"}]}}),
            vec![
                "`links.set[0]` names no link: it has no `from`, `to` and `kind`",
                "`links.set[1]` names no link: it has no `from`, `to` and `kind`",
                "`links.set[2]` names no link: it has no `from`, `to` and `kind`",
                "`links.set[3]` names no link: it has no `from`, `to` and `kind`",
                "`links.set[4]` names no link: it has no `from`, `to` and `kind`",
                "`links.set[5]` names two links: its `id` is not its `from>to:kind`",
                "`links.set[6]` names two links: its `id` is not its `from>to:kind`",
            ],
        ),
        (
            json!({"format": PATCH, "parts": {"drop": "db", "order": ["a", 1]}}),
            vec![
                "`parts.drop` is no list of texts",
                "`parts.order` is no list of texts",
            ],
        ),
    ];
    for (patch, want) in cases {
        assert_eq!(
            apply(&sample(), &patch),
            Err(want.iter().map(|s| s.to_string()).collect()),
            "{patch}"
        );
    }
}

/// The sample's parts with places: a nested part in its parent's folder, a file of its own, a folder whose name
/// begins as another's, places outside the repository.
fn placed() -> Value {
    let mut d = sample();
    d["parts"] = json!([
        {"id": "you", "kind": "outside", "title": "你", "does": "看。", "code": "~/notes"},
        {"id": "deck", "kind": "module", "layer": "a", "title": "台", "does": "台。", "code": "crates/deck/",
         "also": ["web", "./docs/deck-api.md"]},
        {"id": "deck.pack", "kind": "module", "in": "deck", "title": "档案", "does": "档案。",
         "code": "crates/deck/src/package"},
        {"id": "deck.lib", "kind": "module", "in": "deck", "title": "入口", "does": "入口。",
         "code": "crates/deck/src/lib.rs"},
        {"id": "hand", "kind": "module", "layer": "b", "title": "手", "does": "手。", "code": "crates/deckhand"},
        {"id": "etc", "kind": "store", "title": "设置", "does": "设置。", "code": "/etc/thing"},
        {"id": "web2", "kind": "module", "layer": "c", "title": "页", "does": "页。", "code": "web"},
    ]);
    d
}

#[test]
fn a_file_belongs_to_the_part_with_the_longest_place_it_is_in() {
    let d = placed();
    for (path, want) in [
        ("crates/deck/src/x.rs", Some("deck")),
        ("crates/deck", Some("deck")),
        ("crates/deck/src/package/auto.rs", Some("deck.pack")),
        ("crates/deck/src/package", Some("deck.pack")),
        // (a file that is a part's own place)
        ("crates/deck/src/lib.rs", Some("deck.lib")),
        ("crates/deck/src/lib.rs.bak", Some("deck")),
        // (a near miss by name: another folder)
        ("crates/deckhand/y.rs", Some("hand")),
        ("crates/deckard/z.rs", None),
        ("crates/dec", None),
        // (an `also`, written with `./` before it)
        ("docs/deck-api.md", Some("deck")),
        ("docs/other.md", None),
        // (the same place twice: the part written later)
        ("web/app.js", Some("web2")),
        // (places outside the repository are no place in it)
        ("notes/a.md", None),
        ("etc/thing", None),
        ("README.md", None),
    ] {
        assert_eq!(place(&d, path).as_deref(), want, "{path}");
    }
    // (a package with no parts, or none with a place)
    assert_eq!(place(&json!({}), "x.rs"), None);
    assert_eq!(place(&sample(), "src/main.rs"), None);
    assert_eq!(place(&sample(), "web/index.html").as_deref(), Some("web"));
}

/// Each entry of a `set` or a `drop` is laid over the list by a look along it: a patch that names more than 400 in one
/// list is a fault, said before anything is laid over.
#[test]
fn a_list_of_a_patch_with_more_than_four_hundred_entries_is_a_fault() {
    let doc = sample();
    let many = |n: usize| -> Vec<Value> {
        (0..n)
            .map(|i| json!({"id": "f.see", "note": format!("{i}")}))
            .collect()
    };
    let names = |n: usize| -> Vec<String> { (0..n).map(|i| format!("x{i}")).collect() };
    assert_eq!(
        apply(
            &doc,
            &json!({"format": PATCH, "features": {"set": many(401)}, "parts": {"drop": names(401)}})
        ),
        Err(vec![
            "`parts.drop` has 401 entries (at most 400)".to_string(),
            "`features.set` has 401 entries (at most 400)".to_string(),
        ])
    );
    // (four hundred is as many as may be)
    let got = ok(
        &doc,
        json!({"format": PATCH, "features": {"set": many(400)}, "parts": {"drop": names(400)}}),
    );
    assert_eq!(got["features"][0]["note"], "399");
    assert_eq!(ids(&got, "parts"), ids(&doc, "parts"));
}

/// `order` is laid by each id's first place in it, found once: a patch's `order` is not bounded as `set` and `drop`
/// are, and a long one over a long list was a look along the one for every comparison of the other's sort (a patch of
/// 300,000 names held a hand-in for minutes). What it does is as before: the first place of a name written twice.
#[test]
fn a_long_order_over_a_long_list_is_laid_in_a_time_that_grows_with_them() {
    let mut doc = sample();
    let n = 5_000;
    doc["features"] = (0..n)
        .map(|i| json!({"id": format!("f{i}"), "title": "看", "does": "看它。", "state": "done", "by": ["web"]}))
        .collect();
    // (names of no feature first, then the features from the last to the first, each written twice)
    let mut order: Vec<String> = (0..300_000).map(|i| format!("ghost{i}")).collect();
    order.extend((0..n).rev().map(|i| format!("f{i}")));
    order.extend((0..n).map(|i| format!("f{i}")));
    let began = std::time::Instant::now();
    let got = ok(&doc, json!({"format": PATCH, "features": {"order": order}}));
    let took = began.elapsed();
    let want: Vec<String> = (0..n).rev().map(|i| format!("f{i}")).collect();
    assert_eq!(ids(&got, "features"), want);
    assert!(took.as_secs_f64() < 5.0, "the order took {took:?}");
    // (a name written twice stands at its first place; one not named keeps its place after the named)
    let got = ok(
        &sample(),
        json!({"format": PATCH, "parts": {"order": ["base", "db", "base", "web", "db"]}}),
    );
    assert_eq!(
        ids(&got, "parts"),
        ["base", "db", "web", "you", "core", "core.rules"]
    );
}
