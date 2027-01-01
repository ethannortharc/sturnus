//! The plugin's page (`web/machine.js`) run in node as the browser runs it (`machine_page.js`): what is drawn from an
//! answer whose names are hostile, how seldom the deck is asked, that the watch stands on the desk alone, goes once a second
//! and only while it is seen, and keeps clear of the cards; and that none of the script's names is another script's.

use std::collections::BTreeSet;
use std::io::Write;

use serde_json::{Value, json};

fn root() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// What `machine_page.js` printed for ANSWER; None where there is no node.
fn drawn(answer: &Value) -> Option<Value> {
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
            "{}/tests/machine_page.js",
            env!("CARGO_MANIFEST_DIR")
        ))
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("node");
    let input = json!({"web": root().join("web"), "js": format!("{}/web/machine.js", env!("CARGO_MANIFEST_DIR")),
                       "answer": answer});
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

fn answer() -> Value {
    const GIB: u64 = 1 << 30;
    const GB: u64 = 1_000_000_000;
    // (a point every five minutes, with a stretch missing: the machine asleep)
    let points: Vec<Value> = (0..20)
        .filter(|i| !(8..12).contains(i))
        .map(|i| {
            let mut p = vec![json!(1_000_000 + i * 300), json!(0.2), json!(0.4)];
            p.extend([json!(5 * GIB), json!(100 * GB)]);
            p.extend((i == 12).then(|| json!(1)));
            json!(p)
        })
        .collect();
    json!({"ok": true, "at": 1.0, "cpu": {"share": 0.25, "cores": 14, "load": [3.25, 2, 1]},
           "mem": {"total": 16 * GIB, "used": 15 * GIB, "level": 1, "swap_used": 3 * GIB, "swap_total": 4 * GIB},
           "disk": {"total": 500 * GB, "left": 20 * GB, "level": 1},
           "line": {"points": points},
           "who": {"soon": false, "shared": true,
                   "sessions": [{"id": "claude:a", "mem": 3 * GIB, "cpu": 12.5, "n": 7},
                                {"id": "claude:b", "mem": GIB, "cpu": 0.04, "n": 2},
                                {"id": "claude:<i>", "mem": 1, "cpu": 0, "n": 1},
                                {"id": "codex:s", "mem": 0, "cpu": 0, "n": 0}],
                   "self": {"mem": 50 << 20, "cpu": 0.3, "n": 1},
                   "others": [{"name": "<script>x</script>", "mem": 2 * GIB, "cpu": 1.0, "n": 3}],
                   "more": {"mem": GIB, "cpu": 0, "n": 9}}})
}

#[test]
fn the_page_says_how_the_machine_stands_and_who_uses_it() {
    let Some(d) = drawn(&answer()) else { return };
    let text = |k: &str| d[k].as_str().unwrap_or_else(|| panic!("{k}")).to_string();
    for (k, want) in [
        ("mem", "<b>94%</b>"),
        ("mem", "偏紧"),
        ("mem", "用了 15 GB，共 16 GB"),
        ("mem", "另有 3 GB 换到了磁盘上"),
        ("cpu", "<b>25%</b>"),
        ("disk", "<b>20 GB</b>"),
        ("disk", "共 500 GB，用了 96%"),
        ("foot", "Sturnus 自己用了 50 MB 内存、0.3% 处理器"),
        ("foot", "几条会话共用的后台服务分不出是谁用的"),
    ] {
        assert!(text(k).contains(want), "{k}: {}", text(k));
    }
    // (every name escaped; a session by its title, and the way to it)
    let who = text("who");
    assert!(!who.contains("<script") && !who.contains("<img"), "{who}");
    assert!(who.contains("&lt;script&gt;x&lt;/script&gt;"), "{who}");
    assert!(
        who.contains("href=\"#/k/s-1\"") && who.contains("href=\"#/s/claude%3Ab\""),
        "{who}"
    );
    assert!(who.contains("4 条，共 4 GB 内存，不算共用的"), "{who}");
    let shared = text("all_shared");
    assert!(shared.contains("<small>2 条</small>"), "{shared}");
    assert_eq!(shared.matches(">共用<").count(), 2, "{shared}");
    // (one that is there only in a service it shares: it stands among the sessions, with no figures of its own)
    assert_eq!(who.matches(">共用<").count(), 1, "{who}");
    assert!(
        who.contains("其余的程序") && who.contains("共 3 GB 内存"),
        "{who}"
    );
    assert!(
        text("who_en").contains("4, 4 GB of memory") && !text("who_en").contains("内存"),
        "{}",
        text("who_en")
    );
    // (the line is broken where nothing was read, and is drawn over its own span for the disk)
    for k in ["plot_mem", "plot_cpu", "plot_disk"] {
        assert_eq!(text(k).matches("<path class=\"l\"").count(), 2, "{k}");
    }
    assert!(text("plot_disk").contains(">95 GB<") && text("plot_disk").contains(">105 GB<"));
    // (a look that failed leaves what was there; an answer out of shape draws nothing of what is wrong, and stops nothing)
    assert_eq!(d["kept"], json!(true));
    assert!(
        d["plugs"].as_u64().unwrap() >= 1,
        "asked whether the plugin is still on"
    );
    assert_eq!(d["odd"]["threw"], json!(""));
    let odd = d["odd"]["html"].as_str().unwrap();
    assert!(
        !odd.contains("<i>") && !odd.contains("NaN") && !odd.contains("Infinity"),
        "{odd}"
    );
    assert!(odd.contains("没有名字的程序"), "{odd}");
    let night = d["night"].as_str().unwrap();
    assert_eq!(night.matches("<path class=\"l\"").count(), 2, "{night}");
    // (one reading alone is a dot, which goes nowhere; and no line goes over the night where the first after it has no
    // figure)
    let cpu = d["night_cpu"].as_str().unwrap();
    let lines: Vec<&str> = cpu.split("class=\"l\" d=\"").skip(1).collect();
    assert_eq!(lines.len(), 2, "{cpu}");
    assert!(
        lines
            .iter()
            .all(|p| p.split('"').next().unwrap().ends_with("h.01")),
        "{cpu}"
    );
    let one = d["one_moment"].as_str().unwrap();
    assert!(one.contains("<svg") && !one.contains("NaN"), "{one}");
    assert_eq!(
        d["stands"],
        json!([
            "#/s/claude%3Ab",
            "#/s/claude%3Ab",
            "oth",
            "oth",
            "#/k/s-1",
            "#/k/s-1"
        ])
    );
}

#[test]
fn the_deck_is_asked_seldom_and_the_watch_goes_only_where_it_is_seen() {
    let Some(d) = drawn(&answer()) else { return };
    let asked = |k: &str| d[k].as_array().unwrap().len();
    assert_eq!(asked("elsewhere"), 2, "once a minute on another page");
    assert_eq!(asked("hidden"), 0, "never while the page is out of sight");
    assert_eq!(
        d["born_hidden"],
        json!(0),
        "nor when it is opened out of sight"
    );
    assert!((5..=8).contains(&asked("set_back")), "{}", d["set_back"]);
    let page: Vec<&str> = d["page"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_str().unwrap())
        .collect();
    assert_eq!(page[0], "/api/machine?who=1&line=1");
    assert!((6..=8).contains(&page.len()), "{page:?}");
    assert!(
        page[1..6].iter().all(|p| *p == "/api/machine?who=1"),
        "the day's line once in half a minute: {page:?}"
    );
    // (on the desk who uses the machine is not looked at)
    assert!((2..=3).contains(&asked("desk")), "{}", d["desk"]);
    assert!(
        d["desk"]
            .as_array()
            .unwrap()
            .iter()
            .all(|p| p == "/api/machine")
    );
    // (the watch: as large as the corner has room for, a button for the card, with what runs short in amber)
    let m = &d["dial"];
    assert_eq!(m["how"], json!([386, "mc-dial whole", "386px", true]));
    assert_eq!(
        (&m["tag"], &m["card"]),
        (&json!("button"), &json!("figures"))
    );
    assert_eq!(
        m["of"],
        json!(["mc-k k-mem hot", "mc-k k-cpu", "mc-k k-disk hot"])
    );
    assert_eq!(m["mem"], json!("94"));
    assert_eq!(m["memTurn"], json!("rotate(115.5deg)"));
    assert!(
        m["say"]
            .as_str()
            .unwrap()
            .starts_with("内存 94%，处理器 25%，磁盘 96%")
    );
    assert_eq!(m["watched"], json!(["dkSurf", "pile", "dkDock"]));
    let h = &d["hands"];
    assert_eq!(h["steps"], json!([6, 6, 6, 6]), "{h}");
    assert_eq!(json!([h["hour"], h["minute"]]), h["right"], "{h}");
    assert_eq!(
        (&h["written"], &h["timers"], &h["frames"]),
        (&json!(0), &json!(0), &json!(0)),
        "nothing moves by itself: {h}"
    );
    assert_eq!((&d["unseen"], &d["seen"]), (&json!(0), &json!(0)));
    // (clear of the cards; two pixels more do not set it breathing; no room: the three small dials alone)
    let room = d["room"].as_array().unwrap();
    let size = |i: usize| room[i][0].as_i64().unwrap();
    assert_eq!((size(0), size(1), size(3)), (386, 386, 0), "{room:?}");
    assert!((188..=340).contains(&size(2)), "{room:?}");
    assert_eq!((size(4), size(5)), (size(2), 386), "{room:?}");
    assert_eq!(room[3], json!([0, "mc-dial", "", false]));
    assert_eq!(d["held"], room[5], "while a card is in the hand it stays");
    let near = |k: &str| d[k].as_i64().unwrap();
    assert!((188..300).contains(&near("dock")), "{}", d["dock"]);
    assert!((188..320).contains(&near("over")), "{}", d["over"]);
    assert!(near("low") >= 188, "{}", d["low"]);
    assert_eq!(d["first_held"], room[5]);
    assert_eq!(
        d["round"],
        json!([
            ["25", "处理器 25%"],
            ["26", "处理器 26%"],
            ["100", "处理器 100%"],
            ["0", "处理器 0%"]
        ])
    );
    // (drawn anew in the middle of a second: right again at once, and the minute goes with the second)
    assert_eq!(d["late"], d["late_right"]);
    // (at the first look nothing is known of the processor: that is not "at rest")
    assert_eq!(
        d["first"],
        json!(["处理器 还没有读数", "…", "mc-k k-cpu none"])
    );
    assert_eq!(d["left"], json!({"dial": false, "watched": null}));
    // (less motion asked for: no second hand)
    assert_eq!(
        d["still"],
        json!([[386, "mc-dial whole", "386px", true], false])
    );
    assert_eq!(d["moving"], json!(true));
    // (switched off: the three small dials stay)
    assert_eq!(
        d["off"],
        json!([
            [0, "mc-dial", "", false],
            false,
            ["mc-k k-mem hot", "mc-k k-cpu", "mc-k k-disk hot"]
        ])
    );
    assert!(d["row"].as_str().unwrap().contains("data-mc-dial=\"1\""));
}

/// The figures as the row on 「统计」 and on 总览 and the desk's card have them, and what is asked of the deck for each:
/// no more than is before the person.
#[test]
fn each_place_asks_for_no_more_than_it_shows() {
    let Some(d) = drawn(&answer()) else { return };
    let f = &d["fig"];
    assert_eq!((&f["part"], &f["lv"]), (&json!("machine"), &json!(1)));
    assert_eq!(
        f["say"],
        json!("内存偏紧：用了 94%；磁盘不多了：还剩 20 GB")
    );
    let list = f["list"].as_array().unwrap();
    let told: Vec<Value> = list
        .iter()
        .map(|x| json!([x["name"], x["value"], x["sub"], x["word"]]))
        .collect();
    assert_eq!(
        json!(told),
        json!([
            ["内存", "<b>94%</b>", "15 GB，共 16 GB", "偏紧"],
            ["处理器", "<b>25%</b>", "14 核加在一起", ""],
            ["磁盘可用", "<b>20 GB</b>", "共 500 GB，用了 96%", "不多了"]
        ])
    );
    let asked = |k: &str| -> Vec<String> {
        let a = d[k].as_array().unwrap_or_else(|| panic!("{k}")).iter();
        a.map(|x| x.as_str().unwrap().replace("/api/machine", ""))
            .collect()
    };
    let (over, open, card, who) = (
        asked("overview"),
        asked("over_open"),
        asked("card"),
        asked("card_who"),
    );
    assert!(
        (3..=4).contains(&over.len()) && over.iter().all(|a| a.is_empty()),
        "{over:?}"
    );
    assert_eq!(d["over_part"], json!(false), "nothing pulled out yet");
    assert_eq!(open[0], "?who=1&line=1", "pulled out: at once");
    assert!((2..=4).contains(&open.len()), "{open:?}");
    assert!(open[1..].iter().all(|a| a == "?who=1"), "{open:?}");
    assert_eq!(d["over_who"], json!(true));
    // (the table far below what is in sight, or under the settings: nobody is counted; near it: at once)
    let (below, near, settings, lacking) = (
        asked("below"),
        asked("near"),
        asked("settings"),
        asked("lacking"),
    );
    assert!((3..=4).contains(&below.len()), "{below:?}");
    assert!(near[0].contains("who=1"), "{near:?}");
    assert!((3..=4).contains(&settings.len()), "{settings:?}");
    let none = |l: &[String]| l.iter().all(|a| !a.contains("who"));
    assert!(none(&below) && none(&settings), "{below:?} {settings:?}");
    assert!(lacking.len() <= 7, "no hurry: {lacking:?}");
    // (the card: the lines once in half a minute, and nobody is counted)
    assert!((2..=4).contains(&card.len()), "{card:?}");
    assert!(card.iter().all(|a| !a.contains("who")), "{card:?}");
    assert_eq!(
        d["card_figs"],
        json!([["mem", 1, 2], ["cpu", 0, 2], ["disk", 1, 2]]),
        "a line broken where the machine slept"
    );
    assert!(who[0].contains("who=1"), "{who:?}");
    let (past, back) = (asked("card_past"), asked("card_back"));
    assert!((2..=3).contains(&past.len()) && none(&past), "{past:?}");
    assert!(back.iter().any(|a| a.contains("who=1")), "{back:?}");
    let (key, thread) = (&d["thread"][0], d["thread"][1].as_str().unwrap());
    assert_eq!(key, &json!("who"));
    assert!(!thread.contains("<script") && !thread.contains("<img"));
    assert!(
        thread.contains("href=\"#/k/s-1\"") && thread.contains("&lt;script&gt;"),
        "{thread}"
    );
    let under = asked("under");
    assert!(
        (1..=3).contains(&under.len()) && under.iter().all(|a| a.is_empty()),
        "{under:?}"
    );
}

/// All the page's scripts share one scope and all its styles one sheet: a name taken twice breaks one of the two.
#[test]
fn none_of_the_script_s_names_is_another_s() {
    let declared = |src: &str| -> BTreeSet<String> {
        src.lines()
            .filter_map(|l| {
                let rest = [
                    "const ",
                    "let ",
                    "var ",
                    "function ",
                    "async function ",
                    "class ",
                ]
                .iter()
                .find_map(|p| l.strip_prefix(p))?;
                let name: String = rest
                    .chars()
                    .take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '$')
                    .collect();
                (!name.is_empty()).then_some(name)
            })
            .collect()
    };
    let classes = |src: &str| -> BTreeSet<String> {
        src.split('.')
            .skip(1)
            .map(|s| {
                s.chars()
                    .take_while(|c| c.is_ascii_alphanumeric() || *c == '-')
                    .collect::<String>()
            })
            .filter(|c| c.starts_with("mc-") || c == "mc")
            .collect()
    };
    let mine = declared(include_str!("../web/machine.js"));
    assert!(mine.contains("MC") && mine.contains("mcDraw"), "{mine:?}");
    let styles = classes(include_str!("../web/machine.css"));
    assert!(styles.contains("mc-plot"), "{styles:?}");
    let mut files: Vec<std::path::PathBuf> = Vec::new();
    let mut folders = vec![root().join("web")];
    for c in std::fs::read_dir(root().join("crates")).unwrap().flatten() {
        if c.file_name() != "machine" {
            folders.push(c.path().join("web"));
        }
    }
    for f in folders {
        if let Ok(rd) = std::fs::read_dir(f) {
            files.extend(rd.flatten().map(|e| e.path()));
        }
    }
    let mut seen = (0, 0);
    for p in files {
        let read = || std::fs::read_to_string(&p).unwrap();
        match p.extension().and_then(|x| x.to_str()) {
            Some("js") => {
                let theirs = declared(&read());
                let both: Vec<&String> = mine.intersection(&theirs).collect();
                assert!(both.is_empty(), "{}: {both:?}", p.display());
                seen.0 += 1;
            }
            Some("css") => {
                let theirs = classes(&read());
                assert!(theirs.is_empty(), "{}: {theirs:?}", p.display());
                seen.1 += 1;
            }
            _ => {}
        }
    }
    assert!(seen.0 >= 8 && seen.1 >= 5, "{seen:?} files looked at");
}
