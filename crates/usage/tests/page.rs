//! The usage plugin's page (`web/usage.js`) run in node as the browser runs it (`usage_page.js`): the name of every
//! view is made from the page's own parsers with every id and title taken out, and the deck keeps nothing else; time
//! counts only while the tab is seen, focused and not idle, and one stay at most thirty minutes; nothing is sent from
//! a hidden tab and no timer is faster than five seconds; the section of 简报 and the settings' list draw every name
//! as text.

mod w;

use std::collections::{BTreeMap, HashSet};
use std::io::Write;

use serde_json::{Value, json};
use sturnus_usage::names;
use w::{W, holds};

const MARKUP: &str = "<xss a=\"1\">&";

/// The addresses the page is read at: every kind of view, each full of ids and of markup.
fn hashes() -> Vec<String> {
    let zq = "zq-id-1%3Cimg%20src%3Dx%3E";
    let raw = "zq<b>title</b>";
    let mut h: Vec<String> = [
        "",
        "#",
        "#/desk",
        "#/over",
        "#/packs",
        "#/said",
        "#/align",
        "#/mem",
        "#/model",
        "#/learned",
        "#/flows",
        "#/board",
        "#/need",
        "#/all",
        "#/plans",
        "#/agents",
        "#/workspaces",
        "#/talk",
        "#/queue",
        "#/reports",
        "#/tasks",
        "#/boards",
        "#/review",
        "#/review/week/2026-W02",
        "#/toy",
        "#/side",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    for pat in [
        "#/m/{}",
        "#/m/{}/board",
        "#/m/{}/w/{}",
        "#/m/{}/p/{}",
        "#/m/{}/c/{}",
        "#/m/{}/d/{}",
        "#/m/{}/x/{}",
        "#/m/{}/team",
        "#/m/{}/team/t-0123abcd",
        "#/m/{}/product",
        "#/m/{}/files",
        "#/m/{}/files/{}",
        "#/m/{}/pack",
        "#/m/{}/pack/arch",
        "#/m/{}/pack/api/{}",
        "#/m/{}/pack/life",
        "#/sync/{}",
        "#/flows/{}",
        "#/a/a-0123456789",
        "#/k/{}",
        "#/k/{}/term",
        "#/k/{}/msgs",
        "#/w/{}",
        "#/w/{}/tasks",
        "#/w/{}/projects",
        "#/w/+",
        "#/w/zq-space-1<b>/folders",
        "#/s/{}",
        "#/s/{}/msgs",
        "#/s/{}/report",
        "#/s/{}/sub/abcdef12",
        "#/p/{}",
        "#/p/{}/board",
        "#/b/{}",
        "#/boards/{}",
        "#/term/{}",
        "#/term/{}/{}",
        "#/tasks/{}",
        "#/toy/{}",
        "#/{}",
        "#/{}/{}",
    ] {
        for id in [zq, raw] {
            h.push(pat.replace("{}", id));
        }
    }
    h
}

fn run(input: &Value) -> Option<Value> {
    if std::process::Command::new("node")
        .arg("--version")
        .output()
        .is_err()
    {
        eprintln!("no node here: the page is not run");
        return None;
    }
    let mut p = std::process::Command::new("node")
        .arg(format!(
            "{}/tests/usage_page.js",
            env!("CARGO_MANIFEST_DIR")
        ))
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("node");
    p.stdin
        .take()
        .unwrap()
        .write_all(input.to_string().as_bytes())
        .unwrap();
    let out = p.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    Some(serde_json::from_slice(&out.stdout).unwrap())
}

/// What the deck answered, with markup in every name and label it could hold.
fn hostile_report(w: &W) -> Value {
    let u = w.usage(&["say"]);
    let mut r = u.report(7).unwrap();
    let bad = json!({"kind": "view", "name": MARKUP, "label": [MARKUP, MARKUP], "times": MARKUP, "secs": {"x": 1}});
    r["most"] = json!([bad, {"kind": "action", "name": "say/add", "label": null, "times": 3}, {"kind": "view", "name": "toy/toy-item", "times": 2}, null, 5]);
    r["longest"] = json!([bad, {"name": "desk", "label": ["桌面", "Desk"], "secs": 3725}]);
    r["rare"] =
        json!([bad, {"kind": "view", "name": "search", "label": ["搜索", "Search"], "times": 0}]);
    r["amail"] = json!([{"name": MARKUP, "times": 2}, {"name": "app/deploy", "times": 1}]);
    r["amail_never"] = json!([MARKUP, "send", 7]);
    r["bot"] = json!([{"name": "done", "label": [MARKUP, MARKUP], "times": 4}]);
    r["daily"] = json!([{"day": MARKUP, "secs": 60}, {"day": "2026-03-10", "secs": "<b>"}]);
    r["totals"]["opened"] = json!(MARKUP);
    r
}

/// What the deck answered of the agents' work, from made-up files, then with markup in every name and value it could
/// hold.
fn hostile_spend(w: &W) -> Value {
    let u = w.usage(&[]);
    let f = w
        .dir
        .join("home/.claude/projects/-made-up/0a1b2c3d-0000-4000-8000-000000000001.jsonl");
    std::fs::create_dir_all(f.parent().unwrap()).unwrap();
    // (within a day of the test's clock, whatever the zone: its day is among the last seven)
    let line = |id: &str, model: &str, folder: &str, n: i64| {
        json!({"type": "assistant", "cwd": folder, "sessionId": "0a1b2c3d-0000-4000-8000-000000000001",
            "timestamp": "2026-03-10T11:00:00.000Z", "message": {"id": id, "model": model,
            "usage": {"input_tokens": n, "cache_read_input_tokens": n * 9, "output_tokens": n}}})
        .to_string()
    };
    std::fs::write(
        &f,
        [
            line(
                "m1",
                "claude-opus-5-5",
                &format!("/made-up/{MARKUP}/x"),
                1000,
            ),
            line("m2", "made-up-model", "/made-up/a/b", 100),
        ]
        .join("\n")
            + "\n",
    )
    .unwrap();
    u.spend_pass().unwrap();
    let mut r = u.spend_report(7, None).unwrap();
    assert_eq!(r["total"]["tokens"]["requests"], json!(2), "{r}");
    r["projects"][0]["matter"] = json!(format!("\"><b>{MARKUP}"));
    r["projects"][0]["folder"] = json!(MARKUP);
    r["projects"][0]["list"][0]["name"] = json!(MARKUP);
    r["projects"][0]["list"][0]["kept"] = json!("javascript:alert(1)");
    r["projects"][1]["cost"] = json!(MARKUP);
    r["projects"][1]["tokens"] = json!({"in": MARKUP, "write": {"x": 1}});
    r["projects"].as_array_mut().unwrap().push(json!(null));
    r["sessions"][0]["name"] = json!(MARKUP);
    r["sessions"][0]["kept"] = json!(format!("k\"><b>{MARKUP}"));
    r["sessions"][0]["models"] = json!([MARKUP, 5, null]);
    r["sessions"][0]["subs"] =
        json!([{"kind": MARKUP, "cost": 0.5}, {"kind": "worker-opus", "cost": MARKUP}]);
    r["sessions"][0]["project"] = json!(MARKUP);
    for i in 0..12 {
        r["sessions"]
            .as_array_mut()
            .unwrap()
            .push(json!({"agent": "codex", "id": format!("{MARKUP}{i}"), "name": "", "cost": i, "hit": 0.5}));
    }
    r["models"][0]["model"] = json!(MARKUP);
    r["models"][0]["agent"] = json!(MARKUP);
    r["unpriced"] = json!([MARKUP, 3]);
    r["prices"]["sources"] = json!([
        "javascript:alert(1)",
        MARKUP,
        "https://example.com/zq-prices"
    ]);
    r["prices"]["own"] = json!({"ok": false, "why": MARKUP});
    r["read"] = json!({"behind": true, "bytes": 1.2e9, "of": 4.5e9, "at": 1});
    r
}

#[test]
fn the_page_names_views_without_ids_counts_time_as_the_person_is_there_and_draws_names_as_text() {
    let w = W::new();
    let web = format!("{}/../../web", env!("CARGO_MANIFEST_DIR"));
    let mut plugins: Value = {
        let page = std::fs::canonicalize(&web).unwrap();
        let _ = page;
        json!({"ok": true, "version": "9.9.9", "plugins": [
            {"id": "usage", "name": "用量", "about": "统计", "on": true},
            {"id": "zq-bad", "name": MARKUP, "about": MARKUP, "on": false},
        ], "parts": []})
    };
    plugins["parts"] = json!(sturnus_deck::builtins::PROGRAM
        .iter()
        .map(|p| json!({"id": p.id, "name": p.name.0, "about": p.about.0, "switch": p.switch.0, "switch_at": p.switch.1}))
        .chain([json!({"id": "x", "name": MARKUP, "about": MARKUP, "switch": "javascript:alert(1)", "switch_at": MARKUP}),
                json!({"id": "y", "name": "y", "about": "y", "switch": "settings:<b>", "switch_at": "y"})])
        .collect::<Vec<_>>());
    let input = json!({
        "web": web,
        "usage_js": format!("{}/web/usage.js", env!("CARGO_MANIFEST_DIR")),
        "hashes": hashes(),
        "report": hostile_report(&w),
        "spend": hostile_spend(&w),
        "plugins": plugins,
    });
    let Some(out) = run(&input) else { return };

    // ---------- names: of the fixed table (or a built-in plugin's id), never an id or a title ----------
    let known: HashSet<&str> = names::VIEWS.iter().map(|v| v.0).collect();
    let mut by: BTreeMap<(String, bool), String> = BTreeMap::new();
    for x in out["names"].as_array().unwrap() {
        let (h, phone, name) = (
            x[0].as_str().unwrap(),
            x[1].as_bool().unwrap(),
            x[2].as_str().unwrap(),
        );
        assert!(
            known.contains(name)
                || ["toy", "toy/toy-item", "side", "other"].contains(&name)
                || name
                    .strip_suffix("/other")
                    .is_some_and(|k| known.iter().any(|v| v.starts_with(&format!("{k}/")))),
            "{h} ({phone}): {name} is on no table"
        );
        assert!(sturnus_usage::a_name(name), "{h}: {name}");
        assert!(!name.contains("zq") && !name.contains('<'), "{h}: {name}");
        by.insert((h.to_string(), phone), name.to_string());
    }
    let at = |h: &str, phone: bool| {
        by.get(&(h.to_string(), phone))
            .unwrap_or_else(|| panic!("{h} was not read"))
            .clone()
    };
    let zq = "zq-id-1%3Cimg%20src%3Dx%3E";
    for (h, want) in [
        ("#/desk", "desk"),
        ("#/packs", "over"),
        ("#/review/week/2026-W02", "brief"),
        ("#/said", "intel/said"),
        ("#/align", "intel/align"),
        ("#/board", "board"),
        ("#/toy", "toy"),
        // (a plugin's page on the sessions' side)
        ("#/side", "side"),
        (&format!("#/toy/{zq}"), "toy/toy-item"),
        (&format!("#/m/{zq}"), "matter"),
        (&format!("#/m/{zq}/board"), "matter/board"),
        (&format!("#/m/{zq}/w/{zq}"), "matter/turn"),
        (&format!("#/m/{zq}/d/{zq}"), "matter/decision"),
        (&format!("#/m/{zq}/team/t-0123abcd"), "matter/team"),
        (&format!("#/m/{zq}/files/{zq}"), "matter/files"),
        (&format!("#/m/{zq}/pack/api/{zq}"), "matter/pack/api"),
        (&format!("#/sync/{zq}"), "intel/align"),
        (&format!("#/flows/{zq}"), "intel/flows"),
        ("#/a/a-0123456789", "answer"),
        (&format!("#/k/{zq}/term"), "session/term"),
        ("#/w/zq-space-1<b>/folders", "space/folders"),
        ("#/w/+", "space/new"),
        (&format!("#/s/{zq}/sub/abcdef12"), "session/sub"),
        (&format!("#/p/{zq}/board"), "project/board"),
        (&format!("#/term/{zq}/{zq}"), "term"),
        (&format!("#/{zq}"), "home"),
    ] {
        assert_eq!(at(h, false), want, "{h}");
    }
    // (a phone reads the sessions' addresses as its own pages do)
    assert_eq!(at(&format!("#/s/{zq}/report"), true), "session/overview");
    assert_eq!(at(&format!("#/w/{zq}/projects"), true), "ws/projects");
    assert_eq!(at("#/review", true), "brief");
    let over: Vec<&str> = out["names"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|x| !x[0].as_str().unwrap().starts_with('#') && x[0] != "")
        .map(|x| x[2].as_str().unwrap())
        .collect();
    assert_eq!(over, ["settings/other", "settings/look", "search", "desk"]);
    let distinct: HashSet<&String> = by.values().collect();
    assert!(distinct.len() >= 40, "{distinct:?}");

    // ---------- the clock ----------
    let c = &out["clock"];
    let sent = c["sent"].as_array().unwrap();
    assert!(!sent.is_empty());
    let mut secs: BTreeMap<String, f64> = BTreeMap::new();
    let mut opened: BTreeMap<String, i64> = BTreeMap::new();
    for b in sent {
        assert_eq!(b["url"], json!("/api/usage"));
        assert_eq!(b["opts"]["method"], json!("POST"));
        assert_eq!(b["opts"]["keepalive"], json!(true));
        assert_eq!(b["opts"]["headers"]["X-Deck"], json!("1"));
        assert_eq!(b["body"]["do"], json!("views"));
        let views = b["body"]["views"].as_array().unwrap();
        assert!(!views.is_empty() && views.len() <= 100);
        assert_eq!(b["body"].as_object().unwrap().len(), 2);
        for v in views {
            let mut keys: Vec<&String> = v.as_object().unwrap().keys().collect();
            keys.sort();
            assert_eq!(keys, ["d", "n", "o", "s"]);
            assert_eq!(v["d"], json!("wide"));
            *secs.entry(v["n"].as_str().unwrap().into()).or_default() += v["s"].as_f64().unwrap();
            *opened.entry(v["n"].as_str().unwrap().into()).or_default() += v["o"].as_i64().unwrap();
        }
    }
    // (the desk: one thing done, then nothing for ten minutes: one minute. A matter's board: forty minutes at work,
    // thirty of them one stay; ten hidden, five seen with the focus elsewhere: nothing; two more back at it)
    assert_eq!(
        opened,
        BTreeMap::from([("desk".into(), 1), ("matter/board".into(), 1)])
    );
    assert!((secs["desk"] - 60.0).abs() < 0.5, "{secs:?}");
    assert!((secs["matter/board"] - 1920.0).abs() < 0.5, "{secs:?}");
    // (no timer faster than five seconds; none left while the tab was hidden; every listener passive)
    assert!(
        c["delays"]
            .as_array()
            .unwrap()
            .iter()
            .all(|d| d.as_f64().unwrap() >= 5000.0),
        "{}",
        c["delays"]
    );
    assert_eq!(c["timers_hidden"], json!(0));
    for l in c["listeners"].as_array().unwrap() {
        assert_eq!(l["opts"]["passive"], json!(true), "{l}");
    }
    // (the deck keeps the names it is sent and nothing else; what a page could send that is no name is `other`)
    let u = w.usage(&[]);
    let mut views: Vec<Value> = by
        .values()
        .map(|n| json!({"n": n, "d": "wide", "o": 1, "s": 1}))
        .collect();
    views.truncate(90);
    views.push(json!({"n": format!("matter/{zq}"), "d": "wide", "o": 1}));
    views.push(json!({"n": "zq<b>title</b>", "d": "wide", "o": 1}));
    assert_eq!(
        w.act(&u, json!({"do": "views", "views": views}), "b")["ok"],
        json!(true)
    );
    let bytes = w.record_bytes();
    for bad in ["zq", "<b>", "%3C"] {
        assert!(!holds(&bytes, bad), "{bad} is in the record");
    }

    // ---------- drawn: every name and label as text ----------
    let d = &out["drawn"];
    for k in [
        "section",
        "section_en",
        "section_none",
        "clear",
        "settings",
        "spend",
        "spend_open",
        "spend_en",
        "spend_none",
    ] {
        let html = d[k].as_str().unwrap();
        assert!(
            !html.contains("<xss") && !html.contains("<img") && !html.contains("<b>title"),
            "{k}: {html}"
        );
        assert!(!html.contains("玩具<b>"), "{k}: {html}");
        assert!(
            !html.contains("[object Object]")
                && !html.contains("undefined")
                && !html.contains("NaN"),
            "{k}: {html}"
        );
    }
    let section = d["section"].as_str().unwrap();
    assert!(
        section.contains("&lt;xss a=&quot;1&quot;&gt;&amp;"),
        "{section}"
    );
    assert!(
        section.contains("Sturnus 用了什么") && section.contains("1 小时 2 分"),
        "{section}"
    );
    assert!(
        section.contains("玩具&lt;b&gt; · toy-item"),
        "a built-in's view by its way in: {section}"
    );
    assert!(
        section.contains("对会话说话") || section.contains("say/add"),
        "{section}"
    );
    assert!(section.contains("不发到任何地方"), "{section}");
    assert!(
        d["section_en"]
            .as_str()
            .unwrap()
            .contains("What of Sturnus is used")
    );
    assert_eq!(
        d["parts"],
        json!([["review", "usage"], ["review", "usage-spend"]])
    );
    // (what the agents' work cost: names as text, links only within the page, what is not a number drawn as none)
    let spend = d["spend"].as_str().unwrap();
    let open = d["spend_open"].as_str().unwrap();
    for html in [spend, open] {
        assert!(html.contains("&lt;xss a=&quot;1&quot;&gt;&amp;"), "{html}");
        assert!(
            !html.contains("javascript:") && !html.contains("<b><xss"),
            "{html}"
        );
        for href in html.split("href=\"").skip(1) {
            assert!(
                href.starts_with("#/k/") || href.starts_with("#/m/"),
                "{href}"
            );
        }
    }
    assert!(
        spend.contains("费用") && spend.contains("按 API 标价估算"),
        "{spend}"
    );
    assert!(
        spend.contains("还在读对话文件：已读 1.2 GB / 共 4.5 GB"),
        "{spend}"
    );
    assert!(
        spend.contains("还有 3 个"),
        "ten sessions, more by a click: {spend}"
    );
    // (what has no price: no dollars at all, or a mark beside the dollars of what has one, said under the block)
    assert!(spend.contains("没有价格"), "{spend}");
    assert!(
        spend.contains("class=\"sp-mark\"") && spend.contains("没算进这个数"),
        "{spend}"
    );
    assert!(
        d["spend_en"].as_str().unwrap().contains(">unpriced<"),
        "{}",
        d["spend_en"]
    );
    assert!(
        open.contains("2026-12-11")
            && open.contains("example.com")
            && open.contains("sp-in")
            && open.contains("worker-opus"),
        "{open}"
    );
    assert!(
        d["spend_en"]
            .as_str()
            .unwrap()
            .contains("estimated at API list price")
    );
    assert!(d["spend_none"].as_str().unwrap().contains("data-sp-again"));
    assert!(d["clear"].as_str().unwrap().contains("data-us-clear"));
    let settings = d["settings"].as_str().unwrap();
    for p in sturnus_deck::builtins::PROGRAM {
        assert!(
            settings.contains(p.name.0),
            "{} is not listed: {settings}",
            p.id
        );
    }
    assert!(
        settings.contains("9.9.9")
            && settings.contains("用量")
            && settings.contains("data-plug-on=\"zq-bad\"")
    );
    assert!(settings.contains("href=\"#/over\"") && settings.contains("data-plug-pane=\"models\""));
    assert!(
        !settings.contains("javascript:") && !settings.contains("data-plug-pane=\"&lt;"),
        "{settings}"
    );
    // (what the usage plugin adds under its row while it is on; nothing under one that is off)
    assert_eq!(settings.matches("data-us-clear").count(), 1);
}

/// What `usage_loop.js` printed, or None where there is no node.
fn run_loop() -> Option<Value> {
    if std::process::Command::new("node")
        .arg("--version")
        .output()
        .is_err()
    {
        eprintln!("no node here: the page is not run");
        return None;
    }
    let mut p = std::process::Command::new("node")
        .arg(format!(
            "{}/tests/usage_loop.js",
            env!("CARGO_MANIFEST_DIR")
        ))
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("node");
    let input = json!({
        "web": format!("{}/../../web", env!("CARGO_MANIFEST_DIR")),
        "usage_js": format!("{}/web/usage.js", env!("CARGO_MANIFEST_DIR")),
    });
    p.stdin
        .take()
        .unwrap()
        .write_all(input.to_string().as_bytes())
        .unwrap();
    let out = p.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    Some(serde_json::from_slice(&out.stdout).unwrap())
}

/// The section of 简报 while the deck's answer fails: asked again only after a pause (30 seconds, doubling), drawn
/// once to say so with 「再试」, which asks at once; and whatever a plugin's section does, the page calls its `load`
/// from its draws no more than once in five seconds.
#[test]
fn a_failing_answer_is_asked_for_again_only_after_a_pause() {
    let Some(out) = run_loop() else { return };
    let failing = &out["failing"];
    let gets = failing["gets"].as_i64().unwrap();
    assert!(
        (1..=3).contains(&gets),
        "GET /api/usage asked {gets} times in a minute of failures: {failing}"
    );
    let html = failing["html"].as_str().unwrap();
    assert!(
        html.contains("没读到统计") && html.contains("data-us-again") && html.contains("再试"),
        "{html}"
    );
    // (the block 「费用」 likewise, on its own)
    let spend = failing["spend"].as_i64().unwrap();
    assert!(
        (1..=3).contains(&spend),
        "GET /api/usage?spend=1 asked {spend} times in a minute of failures: {failing}"
    );
    let html = failing["spend_html"].as_str().unwrap();
    assert!(
        html.contains("没读到费用") && html.contains("data-sp-again"),
        "{html}"
    );
    // (the person asks again: at once, and what comes is drawn)
    let again = &out["again"];
    assert_eq!(again["gets"], json!(1), "{again}");
    let html = again["html"].as_str().unwrap();
    assert!(
        html.contains("打开 3 次") && !html.contains("没读到统计"),
        "{html}"
    );
    // (a section that asks to be drawn again each time it loads: one load in five seconds at most, from draws)
    let hostile = &out["hostile"];
    let loads = hostile["loads"].as_i64().unwrap();
    assert!((1..=13).contains(&loads), "{hostile}");
    assert!(hostile["gets"].as_i64().unwrap() <= 1, "{hostile}");
}
