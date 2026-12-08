//! The format's check against the Python checker it is a port of (`docs/design/package-examples/check.py`).
//!
//! `sample.json` is a small made-up document. `cases.json` holds, for each rule of the checker, the sample changed in
//! one thing that breaks it (a list of edits), and the faults and counts the Python checker gave for the changed
//! document when the cases were written (it was run on them once; this test runs no Python). The two real documents
//! beside the checker have no fault and the counts the Python gives them.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use sturnus_package::{DOC, FORMAT, FORMATS, LISTS, check, said};

fn here(p: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(p)
}

fn read(p: &Path) -> Value {
    serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
}

fn sample() -> Value {
    read(&here("tests/sample.json"))
}

/// One edit of `cases.json`: `["set", path, value]` (an empty path: the whole document), `["del", path]`,
/// `["push", path, value]`; a path is keys and places.
fn apply(doc: &mut Value, op: &Value) {
    let op = op.as_array().unwrap();
    let (kind, path) = (op[0].as_str().unwrap(), op[1].as_array().unwrap());
    if path.is_empty() {
        *doc = op[2].clone();
        return;
    }
    let mut at = doc;
    for k in &path[..path.len() - 1] {
        at = step(at, k);
    }
    let last = &path[path.len() - 1];
    match kind {
        "set" => match last {
            Value::String(k) => {
                at.as_object_mut().unwrap().insert(k.clone(), op[2].clone());
            }
            n => at[n.as_u64().unwrap() as usize] = op[2].clone(),
        },
        "del" => match last {
            Value::String(k) => {
                at.as_object_mut().unwrap().shift_remove(k);
            }
            n => {
                at.as_array_mut()
                    .unwrap()
                    .remove(n.as_u64().unwrap() as usize);
            }
        },
        "push" => step(at, last).as_array_mut().unwrap().push(op[2].clone()),
        other => panic!("no edit {other}"),
    }
}

fn step<'a>(at: &'a mut Value, k: &Value) -> &'a mut Value {
    match k {
        Value::String(k) => &mut at[k.as_str()],
        n => &mut at[n.as_u64().unwrap() as usize],
    }
}

#[test]
fn the_sample_has_no_fault_and_the_python_s_counts() {
    let (faults, counts) = check(&sample());
    assert_eq!(faults, Vec::<String>::new());
    assert_eq!(
        counts,
        json!({"layers": ["网页", "后端", "基础"], "parts": 6, "top-level modules": 3, "nested modules": 1,
               "stores": 1, "outside": 1, "interfaces": 2, "links": 4, "features": 1, "needs": 0, "flows": 0,
               "deploys": 1, "guides": 0, "issues": 0, "choices": 0})
    );
    // (the counts in the Python's order of keys, and what the Python prints for it)
    let keys: Vec<&String> = counts.as_object().unwrap().keys().collect();
    assert_eq!(
        keys,
        [
            "layers",
            "parts",
            "top-level modules",
            "nested modules",
            "stores",
            "outside",
            "interfaces",
            "links",
            "features",
            "needs",
            "flows",
            "deploys",
            "guides",
            "issues",
            "choices"
        ]
    );
    assert_eq!(
        said(&faults, &counts),
        "{\"layers\": [\"网页\", \"后端\", \"基础\"], \"parts\": 6, \"top-level modules\": 3, \"nested modules\": 1, \
         \"stores\": 1, \"outside\": 1, \"interfaces\": 2, \"links\": 4, \"features\": 1, \"needs\": 0, \"flows\": 0, \
         \"deploys\": 1, \"guides\": 0, \"issues\": 0, \"choices\": 0}\nfaults: 0\n"
    );
}

#[test]
fn every_rule_a_small_document_breaks_is_said_as_the_python_says_it() {
    let cases = read(&here("tests/cases.json"));
    let cases = cases.as_array().unwrap();
    assert!(cases.len() >= 60, "{} cases", cases.len());
    let mut wrong = Vec::new();
    for c in cases {
        let mut doc = sample();
        for op in c["ops"].as_array().unwrap() {
            apply(&mut doc, op);
        }
        let (faults, counts) = check(&doc);
        let want: Vec<String> = serde_json::from_value(c["faults"].clone()).unwrap();
        if faults != want || counts != c["counts"] {
            wrong.push(format!(
                "{}:\n  faults {faults:?}\n  wanted {want:?}\n  counts {counts}\n  wanted {}",
                c["case"], c["counts"]
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_document_with_faults_is_printed_as_the_python_prints_it() {
    let mut doc = sample();
    doc["format"] = json!("x");
    doc["parts"][0]["title"] = json!("\"引号\"");
    doc["deploys"][0]["kind"] = json!("ser'ver");
    let (faults, counts) = check(&doc);
    assert_eq!(
        faults,
        [
            "`format` is not \"sturnus.package/2\"",
            "deploys[mac]: kind \"ser'ver\""
        ]
    );
    assert!(said(&faults, &counts).starts_with(
        "- `format` is not \"sturnus.package/2\"\n- deploys[mac]: kind \"ser'ver\"\n{\"layers\""
    ));
    assert!(said(&faults, &counts).ends_with("\"choices\": 0}\nfaults: 2\n"));
}

#[test]
fn the_format_and_its_document() {
    assert_eq!(FORMAT, "sturnus.package/2");
    assert_eq!(FORMATS, ["sturnus.package/1", "sturnus.package/2"]);
    assert_eq!(
        LISTS,
        [
            "parts", "links", "features", "needs", "flows", "deploys", "guides", "issues",
            "choices"
        ]
    );
    assert!(DOC.starts_with("# A project's package: the format (`sturnus.package/2`)"));
    assert_eq!(sample()["format"], FORMAT);
}

/// A document far larger than any project's, of things with names of their own: every list the check looks names up
/// in, tens of thousands long.
fn huge(n: usize) -> Value {
    let mut d = sample();
    let part = |i: usize| {
        json!({"id": format!("p{i}"), "kind": "module", "layer": format!("层 {i}"), "title": "模块", "does": "做一件事。",
               "gives": [{"id": format!("g{i}.a"), "name": "a", "form": "call", "sig": "x → y", "does": "一。"},
                         {"id": format!("g{i}.b"), "name": "b", "form": "call", "sig": "x → y", "does": "二。"}]})
    };
    d["parts"] = (0..n).map(part).collect();
    d["links"] = (0..n)
        .map(|i| json!({"from": format!("p{i}"), "to": format!("p{}", (i + 1) % n), "kind": "call", "what": "叫它",
                        "via": format!("g{}.a", (i + 1) % n)}))
        .collect();
    d["features"] = (0..n)
        .map(|i| json!({"id": format!("f{i}"), "title": "看", "does": "看它。", "state": "done", "by": [format!("p{i}")]}))
        .collect();
    d["needs"] = (0..n)
        .map(|i| json!({"id": format!("n{i}"), "title": "要", "from": "他", "state": "done", "met_by": [format!("f{i}")]}))
        .collect();
    d["flows"] = json!([]);
    d["deploys"] = json!([]);
    d
}

#[test]
fn a_document_of_tens_of_thousands_of_things_is_checked_in_a_time_that_grows_with_it() {
    // (names were looked up by going through the list each time: the time grew with the square, and a file of a few
    // megabytes handed in held the deck's look for a long while)
    let n = 20_000;
    let d = huge(n);
    let began = std::time::Instant::now();
    let (faults, counts) = check(&d);
    let took = began.elapsed();
    assert_eq!(
        (
            &counts["parts"],
            &counts["interfaces"],
            &counts["links"],
            &counts["features"],
            &counts["needs"]
        ),
        (&json!(n), &json!(2 * n), &json!(n), &json!(n), &json!(n))
    );
    // (what is wrong with it is its size alone: too many layers, too many needs)
    assert_eq!(faults.len(), 2, "{:?}", &faults[faults.len().min(1)..]);
    assert!(
        faults[0].starts_with(&format!(
            "the top-level modules are in {n} layers (3 to 6): ['层 0', '层 1', "
        )),
        "{}",
        &faults[0][..200]
    );
    assert_eq!(faults[1], format!("{n} needs (10 to 40)"));
    assert!(took.as_secs_f64() < 3.0, "the check took {took:?}");
    // (and things written twice are still found, each said where it stands)
    let mut d = huge(300);
    d["parts"][7]["id"] = json!("p3");
    d["parts"][9]["gives"][1]["id"] = json!("g2.a");
    d["links"][11] = d["links"][4].clone();
    let (faults, _) = check(&d);
    for want in [
        "parts: id 'p3' is used twice",
        "parts[p9].gives[1]: id 'g2.a' is used twice in the package",
        "links[11]: ('p4', 'p5', 'call') is written twice",
    ] {
        assert!(faults.iter().any(|f| f == want), "{want}: {faults:?}");
    }
}

#[test]
fn the_two_real_documents_have_no_fault_and_the_python_s_counts() {
    let dir = here("../../docs/design/package-examples");
    if !dir.is_dir() {
        // (the folder is private and not in the published tree)
        eprintln!(
            "{} is not here: the two real documents are not checked",
            dir.display()
        );
        return;
    }
    let want = [
        (
            "sturnus.json",
            json!({"layers": ["人接触的：页面与命令", "桌面与事情", "会话", "agent 与终端", "内核与基础"], "parts": 56,
                   "top-level modules": 33, "nested modules": 9, "stores": 4, "outside": 10, "interfaces": 150,
                   "links": 107, "features": 47, "needs": 40, "flows": 8, "deploys": 4,
                   "guides": 6, "issues": 26, "choices": 12}),
        ),
        (
            "nucifraga.json",
            json!({"layers": ["入口", "提醒与后台", "闭环", "网络与练习", "助手与外面", "底座"], "parts": 46,
                   "top-level modules": 29, "nested modules": 5, "stores": 1, "outside": 11, "interfaces": 128,
                   "links": 135, "features": 46, "needs": 37, "flows": 8, "deploys": 2, "guides": 6, "issues": 18,
                   "choices": 9}),
        ),
    ];
    for (name, counts) in want {
        let (faults, got) = check(&read(&dir.join(name)));
        assert_eq!((name, faults, got), (name, vec![], counts));
    }
}

/// A `layer` is read by the page of any part that has one: one that is there and is no text is a fault wherever it
/// stands (a top-level store or outside part was not looked at), and that fault alone, not also "needs a `layer`" or
/// "has no `layer` of its own". A `layer` of `null` is none. (The Python's rule is the same; `cases.json` was not
/// written anew for it.)
#[test]
fn a_layer_that_is_no_text_is_a_fault_wherever_it_stands() {
    for (place, layer, want) in [
        // (db: a top-level store; you: outside; base: a top-level module; core.rules: a nested one)
        (5, json!(7), vec!["parts[db]: `layer` is no text"]),
        (
            0,
            json!({"deep": [1]}),
            vec!["parts[you]: `layer` is no text"],
        ),
        (5, json!(["后端"]), vec!["parts[db]: `layer` is no text"]),
        (5, json!(false), vec!["parts[db]: `layer` is no text"]),
        (4, json!(3), vec!["parts[base]: `layer` is no text"]),
        (
            3,
            json!(true),
            vec!["parts[core.rules]: `layer` is no text"],
        ),
        (3, json!(0), vec!["parts[core.rules]: `layer` is no text"]),
        // (as before: a text on a store says nothing, a null is none, a nested part's text is its own fault)
        (5, json!("后端"), vec![]),
        (5, Value::Null, vec![]),
        (
            3,
            json!("后端"),
            vec!["parts[core.rules]: a nested part has no `layer` of its own"],
        ),
    ] {
        let mut d = sample();
        d["parts"][place]["layer"] = layer.clone();
        let (mut faults, _) = check(&d);
        // (a top-level module with no layer of a text stands in one layer fewer)
        faults.retain(|f| !f.starts_with("the top-level modules are in"));
        assert_eq!(faults, want, "parts[{place}].layer = {layer}");
    }
}
