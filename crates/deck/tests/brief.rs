//! What the page does when the line is cut, and what it is on a computer that is not the person's
//! (`docs/design/briefs/81-nothing-left-behind.md`): `api` in web/app.js and web/brief.js, run by node.

mod page;

use serde_json::{Value, json};

fn ran() -> Option<Value> {
    page::page(
        "brief_page.js",
        json!({"web": format!("{}/../../web", env!("CARGO_MANIFEST_DIR"))}),
    )
}

#[test]
fn what_was_cut_off_is_sent_again_under_the_same_id() {
    let Some(d) = ran() else { return };
    let once = &d["once"];
    let was = |name: &str| {
        let x = &once[name];
        // (never another id, nor other words, for the same press; and nothing left counted as under way)
        assert_eq!(
            (&x["one_id"], &x["same"], &x["posting"]),
            (&json!(true), &json!(true), &json!(0)),
            "{name}: {x}"
        );
        (
            x["asked"].as_i64().unwrap(),
            x["said"].clone(),
            x["failed"].as_str().map(str::to_string),
        )
    };
    let done = json!({"ok": true, "msg": "zq"});
    let id = once["usual"]["id"].as_str().unwrap();
    assert!(id.starts_with("r1.") && id.len() == 35, "{id}");
    assert_eq!(was("usual"), (1, done.clone(), None));
    assert_eq!(once["usual"]["again"], json!([null]));
    assert_eq!(was("cut"), (3, done.clone(), None));
    assert_eq!(once["cut"]["again"], json!([null, "1", "1"]));
    // (what stands before the deck says that it is down; the deck's own answer of an error is one, asked for once)
    assert_eq!(was("before"), (2, done, None));
    assert_eq!(was("own"), (1, json!({"ok": false, "msg": "zq"}), None));
    // (half a minute of it, and then it is said)
    let (n, said, failed) = was("gone");
    assert!((8..=12).contains(&n) && said.is_null() && failed.is_some());
    // (not where the deck gave no name of its run, what failed was not the line, or the computer slept)
    for name in ["old", "odd", "slept"] {
        let (n, said, failed) = was(name);
        assert!(n == 1 && said.is_null() && failed.is_some(), "{name}");
    }
    // (an error that is not the deck's own answer says as little of what was done as a cut)
    assert_eq!(was("broke").0, 2);
    // (where its answer is waited for so long and no longer, the time between two tries counts in)
    let (n, said, failed) = was("end");
    assert!(n == 3 && said.is_null(), "{n}");
    assert_eq!(failed.as_deref(), Some("sturnus 服务没有回应"));
    for (name, x) in once.as_object().unwrap() {
        assert!(x["held"].is_null() || x["held"] == 0, "{name}");
    }
    assert_eq!(once["old"]["id"], Value::Null);
    assert_eq!(once["out"]["reloads"], json!(1));
}

#[test]
fn what_was_pressed_first_does_not_come_last() {
    let Some(d) = ran() else { return };
    let once = &d["once"];
    // (while the first is being sent again the second waits, and what goes by another name does not)
    assert_eq!(once["waits"], json!([[1, null], [9, null]]));
    assert_eq!(
        once["order"],
        json!([
            [[1, null], [9, null], [1, "1"], [2, null]],
            [[1, "one"], [9, "nine"], [2, "two"]]
        ])
    );
    // (the first hung, the second went meanwhile and was done: the first is asked about, not done late)
    assert_eq!(
        once["look"],
        json!([
            [[1, null], [2, null], [1, "look"]],
            [[2, "two"], [1, "left"]]
        ])
    );
    // (three of one thing: the third waits for the second as well)
    assert_eq!(
        once["three"],
        json!([
            [["A", null], ["A", "1"], ["B", null]],
            [["A", null], ["A", "1"], ["B", null], ["C", null]],
            [0, 0]
        ])
    );
    // (another field, another task, one more of something: none is in the way of another)
    assert_eq!(once["apart"], json!([["title", "1"], ["one", "1"]]));
    assert_eq!(
        once["behind"],
        json!([
            120000,
            [["A", null], ["A", "1"], ["B", null]],
            [
                ["A", "A"],
                ["C", "前一下还没有送到，这一下没有发出"],
                ["B", "B"]
            ],
            [0, 0]
        ])
    );
    assert_eq!(once["as"], "as-zq");
    let all = |of: &str, again: &str| {
        let of = once[of].as_object().unwrap();
        assert!(of.len() > 6, "{of:?}");
        for (what, sent) in of {
            assert_eq!(sent, again, "{what}");
        }
    };
    all("one_thing", "look");
    all("two_things", "1");
    // (one that hangs holds up its own kind only as long as that waits, and two minutes at most)
    assert_eq!(
        once["hung"],
        json!([
            [30000],
            [["A", null], ["A", "1"], ["C", null]],
            [
                ["B", "前一下还没有送到，这一下没有发出"],
                ["A", "不知道这一下有没有送到，看一眼再决定要不要重来"],
                ["C", "C"]
            ],
            [0, 0]
        ])
    );
}

#[test]
fn a_page_signed_in_for_one_time_writes_nothing_down() {
    let Some(d) = ran() else { return };
    let b = &d["brief"];
    // (what was there from before is gone at once, and what the page remembers is in its memory)
    assert_eq!(
        b["first"],
        json!([
            "localStorage cleared",
            "sessionStorage cleared",
            "class notranslate",
            "form noForm autocomplete off"
        ])
    );
    assert_eq!(b["kept"], json!([0, 0]));
    assert_eq!(
        b["memory"],
        json!([["7", 1, "deck.look", ["deck.look"], "zq", null], 0])
    );
    assert_eq!(b["kept_after"], json!([0, 0]));
    assert_eq!(b["notes"], json!(false));
    // (every field, those that come later too, those of a form that did not say so: none is in the browser's file of
    // open tabs)
    assert_eq!(b["fields"], json!(["noForm", "noForm", null, "off"]));
    // (held back once each: the file in a window of its own, the download; never a page of the deck or another site's)
    assert_eq!(
        b["press"],
        json!([true, false, true, false, false, false, false])
    );
    assert_eq!(b["press_late"], json!([true, true]));
    assert_eq!(b["open"], json!([true, false, false, 2]));
    assert_eq!(b["each"], json!([true, true, true]));
    assert_eq!(b["made"], json!([true, true, false]));
    assert_eq!(b["read"], json!([false, false, true, false]));
    assert_eq!(b["apart"], json!([[true, false], [true, false]]));
    // (what the deck passes on, or any page of another address, is loaded when the person lets it in)
    assert_eq!(b["holds"], json!([true, false, true]));
    assert_eq!(b["let_in"], json!([false, true, ["render"]]));
    assert!(b["html"].as_str().unwrap().contains("data-leave"));
    assert_eq!((&b["bar"], &b["icon"]), (&b["html"], &json!(true)));
    assert_eq!(b["again"], json!(["reload"]));
}

#[test]
fn leaving_clears_and_a_page_left_alone_leaves_by_itself() {
    let Some(d) = ran() else { return };
    let b = &d["brief"];
    // (words not sent are said first)
    assert_eq!(b["unsent"], json!([]));
    assert_eq!(b["in_a_field"], json!([true, false, true, true, false]));
    // (left: the screen is emptied, nothing of the page runs on, and the deck is asked to end the sign-in until it says
    // that it has; a reload meanwhile asks for the same)
    let asks = r#"/api/access {"do":"drop","key":"me","as":"as-zq"}"#;
    let emptied = [
        "microphone off",
        "terminal closed",
        "stop",
        "address /?leave=as-zq",
        asks,
    ];
    assert_eq!(b["unheard"], json!(emptied));
    assert_eq!(b["left"], json!([asks, "to /"]));
    assert!(!b["left_body"].as_str().unwrap().contains("zq") && b["left_jobs"] == 0);
    // (an hour without a hand on it: the same by itself, whatever the line does)
    assert_eq!(
        (&b["idle_not_yet"], &b["idle_hand"]),
        (&json!([]), &json!([]))
    );
    assert_eq!(b["idle"], json!(emptied));
    assert!(!b["idle_body"].as_str().unwrap().contains("zq") && b["idle_state"].is_null());
    assert_eq!(b["idle_again"], json!([asks, asks, asks, "to /"]));
    assert_eq!(b["address_off"], json!(["to /", b["idle_over"]]));
    assert_eq!(b["idle_over"], json!(0));
    // (two tabs of one browser are one person's: neither leaves while a hand is on the other, both when there is none)
    assert_eq!(
        (&b["tabs_told"], &b["tabs_asked"]),
        (&json!([]), &json!([]))
    );
    assert_eq!(b["tabs_out"], json!([[true, false], [true, false]]));
    // (one of an earlier sign-in of this browser ends that, and not the one that came after it)
    assert_eq!(b["earlier"][0].as_array().unwrap().last().unwrap(), "to /");
    assert!(b["earlier"][0].to_string().contains("as-old"));
    assert_eq!(
        (&b["earlier"][1], &b["earlier"][2]),
        (&json!([]), &json!(1))
    );
    assert_eq!(b["drawn"], json!([]));
    assert_eq!(
        b["other"],
        json!([
            asks,
            "这次临时登录已经退出。这个浏览器里现在是另一次登录，没有动它。",
            0
        ])
    );
    assert_eq!(
        b["mic"],
        json!([["records", "stopped", "track off"], ["track off"]])
    );
    // (an ordinary sign-in is as it was, and signing out of it clears too)
    let u = &d["usual"];
    assert_eq!(
        (&u["html"], &u["icon"], &u["notes"], &u["every"]),
        (&json!(""), &json!(""), &json!(true), &json!(0))
    );
    assert_eq!((&u["calls"], &u["kept"]), (&json!([]), &json!([1, 1])));
    assert_eq!(u["holds"], json!(false));
    let cleared = ["localStorage cleared", "sessionStorage cleared", "to /"];
    assert_eq!(u["signed_out"], json!([cleared, cleared, 0]));
    assert_eq!(u["stowed"], json!([[[false, "deck.words"]], true, true]));
}
