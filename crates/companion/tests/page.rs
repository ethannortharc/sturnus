//! The plugin's page (`web/companion.js`) run in node as the browser runs it (`companion_page.js`): a frame of the
//! companion's site and nothing of its scripts, held back before its address is given, not shown before its first word,
//! heard only itself and only for the room it wants; taken away when it says nothing, tucked away by the person; its
//! line pasted, sent once and gone from the page; what stands kept in step with the deck and its other windows; and that
//! none of its names or classes is another script's.

use std::collections::BTreeSet;
use std::io::Write;

use serde_json::{Value, json};

fn root() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// What `companion_page.js` printed; None where there is no node.
fn drawn() -> Option<Value> {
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
        .arg(format!("{here}/tests/companion_page.js"))
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("node");
    let input = json!({"web": root().join("web"), "js": format!("{here}/web/companion.js")});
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
fn a_frame_and_nothing_more_shown_once_it_answers() {
    let Some(out) = drawn() else {
        return;
    };
    let has = |v: &Value, s: &str| {
        let t = v.as_str().unwrap();
        assert!(t.contains(s), "{s} not in {t}");
    };
    has(&out["unknown"], "没有读到设置");
    assert_eq!(
        (&out["none"][0], &out["none"][2]),
        (&Value::Null, &json!(0))
    );
    has(&out["none"][1], "data-cmp-form");
    has(&out["none"][1], "&lt;script src=&quot;https://…&quot;");
    // (the frame: its scripts and its own origin, no permission, no referrer; all of it before the address; the key in
    // the fragment, which no server is sent)
    let f = &out["frame"];
    assert_eq!(
        f["attrs"],
        json!({
            "sandbox": "allow-scripts allow-same-origin",
            "allow": "picture-in-picture 'none'; storage-access 'none'; gamepad 'none'; focus-without-user-activation 'none'",
            "tabindex": "-1",
            "referrerpolicy": "no-referrer"
        })
    );
    assert_eq!(
        f["before"],
        json!(["sandbox", "allow", "tabindex", "referrerpolicy"])
    );
    assert_eq!(
        f["src"],
        json!("https://pet.example.com/s/window#key=made%20up%20%26%20%22odd%22")
    );
    let rest = json!({"room": "rest", "w": "204px", "h": "204px", "is": ["cmp"]});
    assert_eq!(f["now"], rest, "not shown before its first word");
    has(&f["row"], "正在连它");
    assert!(
        !f["row"].as_str().unwrap().contains("made up"),
        "the key is not shown"
    );
    assert_eq!(
        out["deaf"], rest,
        "something that is not its word was heard"
    );
    // (its rooms)
    let at =
        |room: &str, w: &str, h: &str, is: Value| json!({"room": room, "w": w, "h": h, "is": is});
    assert_eq!(
        out["rest"][0],
        at("rest", "204px", "204px", json!(["cmp", "cmp-here"]))
    );
    has(&out["rest"][1], "<b>pet.example.com</b> · 在页面右下角");
    assert_eq!(out["rest"][2], json!(0), "a timer is left");
    assert_eq!(
        out["bubble"],
        at("bubble", "360px", "420px", json!(["cmp", "cmp-here"]))
    );
    assert_eq!(
        out["heights"],
        json!(["250px", "204px", "420px", "420px", "420px", "420px"])
    );
    assert_eq!(
        out["talk"][0],
        at("talk", "400px", "600px", json!(["cmp", "cmp-here"]))
    );
    // (tucked away and back)
    assert_eq!(out["tucked"][0]["is"], json!(["cmp", "cmp-here", "cmp-in"]));
    assert_eq!(out["tucked"][1], json!({"deck.companionTucked": true}));
    has(&out["tucked"][2], "收起在页面右边");
    assert_eq!(
        out["said"]["is"],
        json!(["cmp", "cmp-here", "cmp-in", "cmp-spoke"])
    );
    assert_eq!(out["back"][0]["is"], json!(["cmp", "cmp-here"]));
    assert_eq!(out["back"][1], json!({"deck.companionTucked": false}));
    assert_eq!(out["same"], json!(true), "loaded anew for the same answer");
    // (made narrow it is only hidden, by its styles: what is being typed to it is in there)
    assert_eq!(out["narrow"][0], json!(true));
    has(&out["narrow"][1], "窗口窄的时候不显示");
    assert_eq!(out["wide"], json!(true));
}

#[test]
fn one_that_says_nothing_is_taken_away_and_tried_again() {
    let Some(out) = drawn() else {
        return;
    };
    let s = &out["silent"];
    assert_eq!(
        (
            &s["still"],
            &s["gone"],
            &s["early"],
            &s["again"],
            &s["second"],
            &s["third"]
        ),
        (
            &json!(true),
            &Value::Null,
            &Value::Null,
            &json!(true),
            &Value::Null,
            &json!(true)
        )
    );
    assert!(s["said"].as_str().unwrap().contains("没有连上"));
    assert_eq!(out["hidden"], json!([null, true]));
    // (its key taken back)
    assert_eq!(out["refused"][0], Value::Null);
    assert!(
        out["refused"][1]
            .as_str()
            .unwrap()
            .contains("这把钥匙不管用了")
    );
    assert_eq!(out["refused_later"], Value::Null);
    assert_eq!(
        out["rekeyed"],
        json!("https://pet.example.com/s/window#key=another-key")
    );
    // (signed in for this time only: taken away, and its row says why)
    assert_eq!(out["brief"][0], Value::Null);
    assert!(
        out["brief"][1]
            .as_str()
            .unwrap()
            .contains("临时登录时不显示")
    );
    // (the deck at the companion's own name; what is no address)
    assert_eq!(out["own"][0], Value::Null);
    assert!(out["own"][1].as_str().unwrap().contains("这里不显示"));
    assert_eq!(out["odd"], json!([null, null, null, null, null, null]));
    assert_eq!(out["en"][0], json!("Tuck it away"));
    assert_eq!(out["en"][1], json!(1));
    assert!(out["en"][2].as_str().unwrap().contains("Take away"));
    // (the wait each time: a minute, doubled, a quarter of an hour at most; or by hand)
    assert_eq!(
        out["waits"],
        json!([60, 120, 240, 480, 900, 900, 900]),
        "seconds without a frame"
    );
    assert!(out["by_hand"][0].as_str().unwrap().contains("现在再试"));
    assert_eq!(out["by_hand"][1], json!(true));
}

/// The keyboard is the page's: the frame has it only where the person pressed it, and only while its talk is open. A
/// press that cannot be told from one on the page is asked for once more; the keyboard taken by itself is given back at
/// once, and the window taken away at the second time, or at the first where it is not even shown; beside a terminal
/// there is none.
#[test]
fn it_has_the_keyboard_only_while_it_is_talked_to() {
    let Some(out) = drawn() else {
        return;
    };
    assert_eq!(out["unasked"], json!("rest"), "a talk nobody pressed for");
    assert_eq!(
        out["talk"].as_array().unwrap()[1..],
        json!(["the frame", "the frame", "a box", "rest"])
            .as_array()
            .unwrap()[..]
    );
    assert_eq!(out["word_first"], json!(["rest", "talk", "the frame"]));
    assert_eq!(
        out["pressed_only"],
        json!(["the frame", "a box", "a box", 0, "the frame", "talk"]),
        "pressed and no talk opened: not for long, once for a press, and nothing held against it"
    );
    let g = &out["grabbed"];
    assert_eq!(g[0], json!(["a box", true]), "given back, the first time");
    assert_eq!((&g[1], &g[2]), (&json!("a box"), &json!(false)));
    assert_eq!(
        (&g[3], &g[4]),
        (&json!(false), &json!(true)),
        "said, and in the row"
    );
    assert_eq!(
        (&g[5], &g[6], &g[7]),
        (&json!(false), &json!(true), &json!(1)),
        "back by the person's word alone"
    );
    // (as the person types: given back each time, a few times forgotten, too many at once not)
    assert_eq!(
        out["typing"],
        json!(["a box", true, 5, 0, "a box", false]),
        "taken in the middle of typing"
    );
    assert_eq!(
        out["pressed"],
        json!([4, 4, 0, true]),
        "held against it though it was pressed"
    );
    // (asked to press once more: what is typed goes nowhere, but for the browser's own keys)
    let q = "cmp-ask";
    assert_eq!(
        out["asked"],
        json!([
            q,
            q,
            "rest",
            2,
            2,
            0,
            2,
            2,
            q,
            "the frame",
            "talk",
            false,
            0,
            "a box"
        ])
    );
    assert_eq!(
        out["not_asked"],
        json!(["a box", true, false, "another box", false, false]),
        "the window is opened anew, and the keyboard where the person left it"
    );
    assert_eq!(
        out["told"],
        json!([q, "the frame", "talk", q, "a box", false, "rest"]),
        "waited for: opened by a press that was in the frame, and not by one that was not"
    );
    assert_eq!(
        out["after"],
        json!([q, "rest", q]),
        "a talk that was closed, or left by a press on the page, went on by itself"
    );
    assert_eq!(
        out["beside"],
        json!([q, 0, q, "a box", "rest", "the frame", "talk"]),
        "beside another web page on this one, a press can never be told"
    );
    // (what is sent holds up the page while it is unpacked: one great one, not a minute of small ones)
    assert_eq!(
        out["heavy"],
        json!([
            true,
            true,
            false,
            ["伙伴小窗把页面卡住了，已经把它收走了", false],
            true,
            true
        ])
    );
    assert_eq!(
        out["again"],
        json!([q, "a box", "talk", true, "the frame", "the frame"]),
        "an open talk pressed into again"
    );
    assert_eq!(out["anew"], json!(["the box drawn anew", 4, 4]));
    assert_eq!(
        out["hidden_grab"],
        json!(["a box", false, "a box", false]),
        "taken while it was out of sight"
    );
    assert_eq!(
        out["looked"],
        json!(["a box", 1, 250, "a web page", "nobody", 1])
    );
    assert_eq!(out["no_note"], json!([q, "rest", "the frame", "talk"]));
    assert_eq!(out["put_away"], json!(["a box", "a box", "a box", false]));
    assert_eq!(
        out["terminal"],
        json!([false, "a box", true, 0, false, true])
    );
    // (five hundred words before the page is drawn: laid out once, by the last of them)
    assert_eq!(out["many"], json!([1, 1, "304px"]));
}

/// The settings' row, as the person uses it: the line typed is sent once, is gone from the page as soon as it is kept
/// (the key is in it), stays where it was not, and what is typed meanwhile is not lost.
#[test]
fn the_line_is_sent_once_and_leaves_the_page() {
    let Some(out) = drawn() else {
        return;
    };
    let line =
        |k: &str| format!("<script src=\"https://pet.example.com/s/embed.js\" data-key=\"{k}\">");
    let row = |src: Option<&str>, typed: Option<&str>, off: Option<bool>| json!({"el": src.is_some(), "n": i32::from(src.is_some()), "src": src, "form": typed.is_some(), "typed": typed, "off": off});
    assert_eq!(
        out["editing"],
        row(Some("a-third-key"), Some(""), Some(false))
    );
    assert_eq!(
        out["sending"],
        row(Some("a-third-key"), Some(&line("k1")), Some(true))
    );
    assert_eq!(
        out["saved"],
        json!([
            row(Some("k1"), None, None),
            [["companion", {"do": "set", "line": line("k1")}]],
            0,
            "",
            false
        ]),
        "sent twice, asked again, or left on the page"
    );
    // (not kept: the window and the line stand)
    let stands = row(Some("k1"), Some(&line("k2")), Some(false));
    assert_eq!(out["not_saved"], stands);
    assert_eq!(
        out["no_deck"],
        json!([stands, [["no", false], ["没连上 sturnus 服务", false]]])
    );
    // (the row drawn anew while it was under way)
    assert_eq!(
        out["redrawn"],
        json!([
            row(Some("k1"), Some(&line("k2")), Some(true)),
            row(Some("k2"), None, None)
        ])
    );
    assert_eq!(
        out["typed_on"],
        json!([row(Some("k3"), Some(&line("k4")), Some(false)), true])
    );
    assert_eq!(out["cancelled"], json!([row(Some("k3"), None, None), ""]));
    assert_eq!(out["kept_open"], row(Some("k5"), None, None));
}

/// What stands on the page is what stands at the deck: an older answer never undoes what was just done, another window's
/// change arrives, and a deck that does not answer is asked again, seldom, and only while the page is looked at.
#[test]
fn the_page_keeps_in_step_with_the_deck() {
    let Some(out) = drawn() else {
        return;
    };
    let src = |k: &str| out[k]["src"].clone();
    assert_eq!(src("raced"), json!("k6"));
    assert_eq!(
        (&out["dropped"][0]["n"], &out["dropped"][1]),
        (&json!(0), &json!(0))
    );
    assert_eq!(src("elsewhere"), json!("k7"));
    assert_eq!(
        out["tucked_there"],
        json!(["cmp", "cmp-here", "cmp-in"]),
        "tucked away in another window"
    );
    assert_eq!(out["other_word"], json!(0));
    assert_eq!(
        out["dot"],
        json!(["cmp", "cmp-here", "cmp-in", "cmp-spoke"])
    );
    assert_eq!(out["focus"], json!("k8"));
    assert_eq!(
        out["crossed"],
        json!([0, "a3"]),
        "an answer that came late undid what stands"
    );
    // (a line being typed as another window sets one: it stays, and what stands can be gone back to)
    assert_eq!(out["meanwhile"][0]["form"], json!(true));
    assert!(
        out["meanwhile"][0]["typed"]
            .as_str()
            .unwrap()
            .contains("b1")
    );
    assert_eq!(
        out["meanwhile"].as_array().unwrap()[1..],
        [json!(false), json!(true), json!(true), json!(3)],
        "the way back comes with it, and the caret stays where it was"
    );
    assert_eq!(out["not_undone"], json!([1, "by-hand"]));
    assert_eq!(out["hangs"], json!([2, 1, "late"]));
    assert_eq!(out["old_401"], json!(false));
    let s = &out["start"];
    assert!(s["first"].as_str().unwrap().contains("data-cmp-again"));
    assert_eq!(s["asks"], json!([5, 10, 20, 40, 80, 160, 300, 300, 300]));
    assert_eq!((&s["now"]["src"], &s["timers"]), (&json!("k9"), &json!(1)));
    assert_eq!(out["wavers"], json!(["k9", "k10", 0, "k10"]));
    assert_eq!(
        (&out["off"][0]["n"], &out["off"][1], &out["signed_out"]),
        (&json!(0), &json!(0), &json!(true))
    );
    assert_eq!(out["off"][2], json!("已经关掉了"));
    assert_eq!(
        out["unseen"],
        json!([0, 0]),
        "a page not looked at asks nothing"
    );
}

/// Where it is not shown and what it does not cover, in its styles and above the line where the page is written to
/// (whose names are the page's own).
#[test]
fn it_makes_way() {
    let css = include_str!("../web/companion.css");
    let hidden = css
        .lines()
        .find(|l| l.starts_with("body:has(#xterm)") && l.ends_with("{ display: none; }"))
        .expect("the rule that hides it");
    for at in [
        "body:has(#xterm) .cmp",
        "body:has(.asst:not([hidden])) .cmp",
        "html.phone .cmp",
    ] {
        assert!(hidden.contains(at), "{at}");
    }
    let of = |f: &str| std::fs::read_to_string(root().join("web").join(f)).unwrap();
    let (app, desk, kept) = (of("app.js"), of("desk.js"), of("kept.js"));
    assert!(app.contains("id=\"xterm\"") || kept.contains("id=\"xterm\""));
    assert!(app.contains("classList.toggle('phone', phone())"));
    assert!(kept.contains("id=\"kpFoot\"") && desk.contains("id=\"dkLine\""));
    let Some(out) = drawn() else {
        return;
    };
    // (nothing at the foot; a box that reaches into the corner; one that ends short of it, is at the page's top, or is
    // not shown; one that takes up most of the page: as high as leaves room for it, over the words and not the buttons)
    assert_eq!(
        out["lift"],
        json!([
            "0px",
            "128px",
            "0px",
            "0px",
            "0px",
            "602px",
            "#kpFoot > *, #dkLine",
            6
        ])
    );
    // (wider and higher: a line that is clear of it at rest, one that is clear of it at any size, the box as before)
    assert_eq!(out["lift_bubble"], json!(["78px", "0px", "454px"]));
    assert_eq!(out["lift_talk"], json!(["78px", "0px", "404px"]));
    assert_eq!(out["lift_tucked"], json!(["0px", "0px", "0px"]));
}

/// No script and no address of anyone's companion is in the program: the page loads none, and names none.
#[test]
fn nothing_of_the_companion_s_runs_in_the_page() {
    let js = include_str!("../web/companion.js");
    for w in [
        "createElement('script')",
        "embed.js",
        "import(",
        "eval(",
        "new Function",
        ".innerHTML = d",
        "postMessage",
    ] {
        assert!(!js.contains(w), "{w}");
    }
    for l in js.lines().filter(|l| l.contains("https://")) {
        assert!(l.contains("https://…"), "an address in the script: {l}");
    }
}

/// Every name the script declares at its top is its own: none is declared by the page's scripts or another plugin's
/// (they all share one scope in the browser); its classes are no other stylesheet's.
#[test]
fn none_of_the_script_s_names_is_another_s() {
    let declared = |src: &str| -> BTreeSet<String> {
        src.lines()
            .filter_map(|l| {
                let rest = ["const ", "let ", "var ", "function ", "async function "]
                    .iter()
                    .find_map(|k| l.strip_prefix(k))?;
                let name: String = rest
                    .chars()
                    .take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '$')
                    .collect();
                (!name.is_empty()).then_some(name)
            })
            .collect()
    };
    let mine = declared(include_str!("../web/companion.js"));
    assert!(mine.contains("CMP") && mine.contains("cmpSync"), "{mine:?}");
    let mut others: Vec<std::path::PathBuf> = std::fs::read_dir(root().join("web"))
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .collect();
    for c in std::fs::read_dir(root().join("crates")).unwrap().flatten() {
        if c.file_name() != "companion"
            && let Ok(rd) = std::fs::read_dir(c.path().join("web"))
        {
            others.extend(rd.flatten().map(|e| e.path()));
        }
    }
    // (every class the script gives its window begins with its own: a plain word such as `said` is another's, whose rules
    // would fall on it)
    let js = include_str!("../web/companion.js");
    for call in ["classList.toggle('", "classList.add('", "className = '"] {
        for rest in js.split(call).skip(1) {
            assert!(rest.starts_with("cmp"), "{call}{}", &rest[..12]);
        }
    }
    let mut seen = 0;
    for p in &others {
        let Ok(text) = std::fs::read_to_string(p) else {
            continue;
        };
        if p.extension().is_some_and(|x| x == "js") {
            let theirs = declared(&text);
            let both: Vec<&String> = mine.intersection(&theirs).collect();
            assert!(both.is_empty(), "{}: {both:?}", p.display());
            seen += 1;
        } else if p.extension().is_some_and(|x| x == "css") {
            for c in [".cmp ", ".cmp-", ".cmp.", ".cmp:", ".cmp{"] {
                assert!(!text.contains(c), "{}: {c}", p.display());
            }
        }
    }
    assert!(seen >= 8, "{seen} scripts looked at");
}
