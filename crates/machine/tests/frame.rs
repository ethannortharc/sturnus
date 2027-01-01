//! The whole page with this plugin's script and without it (`frame_page.js`): its way in on a wide page, in the folded
//! strip, on a phone and in search; opened at its address before the deck's first word; where a session's row leads on
//! each; the row over the list and its ··· menu; a session's head; and what the usage plugin counts at the start.

use std::io::Write;

use serde_json::{Value, json};

const OTHERS: [&str; 8] = [
    "apps",
    "publish",
    "usage",
    "usage/active",
    "overlap",
    "push",
    "news",
    "companion",
];

fn page(phone: bool, bare: bool) -> Option<Value> {
    page_of(phone, bare, &OTHERS)
}

fn page_of(phone: bool, bare: bool, others: &[&str]) -> Option<Value> {
    if std::process::Command::new("node")
        .arg("--version")
        .output()
        .is_err()
    {
        eprintln!("no node here: the page is not run");
        return None;
    }
    let here = env!("CARGO_MANIFEST_DIR");
    let mut p = std::process::Command::new("node")
        .arg(format!("{here}/tests/frame_page.js"))
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("node");
    let input = json!({"root": format!("{here}/../.."), "phone": phone, "bare": bare,
                       "plugins": others});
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

#[test]
fn without_the_plugin_the_page_goes_on_with_the_others_figures() {
    for phone in [false, true] {
        let Some(d) = page(phone, true) else { return };
        let found = json!({"zh": ["#/figures"], "en": ["#/figures"]});
        assert_eq!(
            (&d["search"], &d["route"], &d["menu"], &d["docks"]),
            (&found, &json!("figures"), &json!(true), &json!(true)),
            "phone {phone}"
        );
        assert_eq!(d["page"], json!(["today"]), "phone {phone}");
        assert_eq!(d["off"], json!([true, []]));
        assert_eq!(d["remembered"], json!(["figures", [["figures", 1]]]));
        assert_eq!(
            d["late"],
            json!([
                ["figures", 1, 1, [["figures", 1]]],
                ["figures", 2, 2, [["figures", 1]]],
                [false, false, true, true]
            ])
        );
    }
}

/// Neither plugin on: nothing leads there from anywhere, and who keeps its address is told what is off.
#[test]
fn with_neither_plugin_there_is_no_way_in_anywhere() {
    for phone in [false, true] {
        let others = OTHERS.into_iter().filter(|p| !p.starts_with("usage"));
        let Some(d) = page_of(phone, true, &others.collect::<Vec<_>>()) else {
            return;
        };
        assert_eq!(
            (&d["search"], &d["menu"], &d["docks"]),
            (&json!({"zh": [], "en": []}), &json!(false), &json!(false)),
            "phone {phone}"
        );
        assert_eq!(d["said"], json!([true, true]), "phone {phone}");
    }
}

#[test]
fn its_page_opens_at_its_address_and_is_found_on_every_width() {
    for (phone, to) in [(false, "#/k/s-1"), (true, "#/s/claude%3Aa")] {
        let Some(d) = page(phone, false) else { return };
        // (the script read before the deck's first word: the page is there once that word has come)
        assert_eq!(d["cold"], json!(["figures", true]), "phone {phone}");
        assert_eq!(d["row"], json!([to, "session"]), "phone {phone}");
        // (by its name in either language, whichever the page is in)
        let found = json!({"zh": ["#/figures"], "en": ["#/figures"]});
        assert_eq!((&d["search"], &d["search_en"]), (&found, &found));
        assert_eq!(d["menu"], json!(true));
        // (opened at it: counted as itself, and not as the first page while its script was on the way)
        let width = if phone { "phone" } else { "wide" };
        assert_eq!(d["counted_before"], json!([format!("figures|{width}")]));
        assert_eq!(d["counted"], json!([["figures", width, 1]]));
        assert_eq!(
            d["counted_next"],
            json!([["figures", width, 1], ["agents", width, 1]])
        );
        // (the address it had leads there still, and is counted as what it is)
        assert_eq!(
            d["counted_old"],
            json!([["figures", width, 2], ["agents", width, 1]])
        );
        assert_eq!(d["nowhere"], json!([[], [["home", width, 1]]]));
        if !phone {
            assert_eq!(d["new_here"], json!([["home", width, 1]]));
        }
    }
}

/// However much waits, the row over the list holds four names and no number: a count grew with it and pushed the names
/// out of the row. What waits under ··· is one dot on it; the briefings are on the desk's side alone, a dot there for a
/// report not looked at yet.
#[test]
fn the_row_holds_four_names_and_no_count() {
    let Some(d) = page(false, false) else { return };
    let r = &d["places_row"];
    assert_eq!(
        r["names"],
        json!([
            ["#/agents", "Agent"],
            ["#/figures", "统计"],
            ["#/tools", "工具"],
            ["#/tasks", "任务"]
        ])
    );
    assert_eq!(
        (&r["words"], &r["dots"]),
        (&json!("Agent统计工具任务"), &json!(1))
    );
    assert_eq!(
        (&r["briefings"], &r["tasks"]),
        (&json!([false, false]), &json!(""))
    );
    let dot = "简报<i class=\"dk-due\"></i>";
    assert_eq!(
        r["desk"],
        json!([
            ["#/review/day/2026-12-23", dot],
            ["#/review/week/2026-W51", dot],
            ["#/review", "简报"]
        ])
    );
    // read out, each begins with the name it is seen under, also while the machine runs short of memory
    let heard = d["read_out"].as_array().unwrap();
    assert_eq!(heard.len(), 10, "{heard:?}");
    assert!(heard.iter().all(|h| h[1] == json!(true)), "{heard:?}");
}

/// A press of the mouse takes about a tenth of a second. Where the page was drawn anew within it, what was pressed was
/// gone before the button came up, and the browser gave no click.
#[test]
fn nothing_is_drawn_over_what_is_being_pressed() {
    let Some(d) = page(false, false) else { return };
    assert_eq!(
        d["pressed"],
        json!({"held": [], "first": ["first"], "up": ["anew"], "after": [1], "nothing": [], "touch": [2],
               "right": [3], "long": [4]})
    );
}

#[test]
fn the_row_s_menu_shuts_wherever_one_goes_and_the_keyboard_goes_along() {
    let Some(d) = page(false, false) else { return };
    assert_eq!(d["strip"], json!(true));
    let (open, shut) = (json!([true, true]), json!([false, false]));
    let p = &d["places"];
    assert_eq!(p["mouse"], json!([open, []]));
    assert_eq!(p["beside"], json!([shut, []]));
    assert_eq!(p["keys"], json!([open, [".ks-pl [role=\"menuitem\"]"]]));
    assert_eq!(p["escape"], json!([shut, ["[data-kplaces]"]]));
    assert_eq!(p["elsewhere"], json!([shut, []]));
    // (the desk has not this side: nothing is left open behind it to take its Escape)
    assert_eq!(
        d["desk"],
        json!([["desk", 1, 0], ["desk", 1, 0], ["desk", 1, 0]])
    );
    let m = &d["menu_k"];
    assert_eq!(m["keys"][0], json!(true));
    assert!(
        m["keys"][1][0].as_str().unwrap().contains("menuitem"),
        "{m}"
    );
    assert_eq!(m["escape"], json!([false, ["[data-kmenu]"]]));
    assert_eq!(m["mouse"], json!([true, []]));
    // (a session's head: its conversation and terminal; what is called up from ··· beside them while it is open)
    assert_eq!(
        d["head"],
        json!({"chat": ["*对话", "终端"], "term": ["对话", "*终端"], "overview": ["对话", "终端", "*概览"],
               "msgs": ["对话", "终端", "*消息"], "past": [], "past overview": ["对话", "*概览"], "nothing": []})
    );
}
