//! The plugin's page (`web/tools.js`) run in node as the browser runs it (`tools_page.js`), on what the program itself
//! answers for a home with hostile names in it; how seldom the deck is asked; and that none of the script's names is
//! another script's.

use std::collections::BTreeSet;
use std::io::Write;
use std::path::Path;
use std::sync::Arc;

use serde_json::{Value, json};
use sturnus_store::Book;
use sturnus_tools::Tools;
use sturnus_tools::list::Places;

fn root() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// What the program answers for the list, and for one tool of it.
fn answers() -> (Value, Value) {
    let tmp = tempfile::tempdir().unwrap();
    let h = std::fs::canonicalize(tmp.path()).unwrap();
    let put = |p: &str, text: &str| {
        let p = h.join(p);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    };
    put(
        "mine/skills/ship/SKILL.md",
        "---\ndescription: Ships <script>x</script> an app.\nmetadata:\n  keys: |\n    Upload <i>key</i> | at: ~/<b>keys | backup: vault | can: all\n    Second | at: ~/x\n  acts: |\n    Uploads <u>it</u> | ask: every <s>time\n    Looks\n---\n# Ship\n\n<img src=x onerror=alert(1)>\n",
    );
    put("mine/skills/ship/ship.py", "x");
    put(
        "mine/skills/plain/SKILL.md",
        "---\ndescription: Says nothing of keys.\n---\n",
    );
    for a in [".claude", ".codex"] {
        std::fs::create_dir_all(h.join(a).join("skills")).unwrap();
        std::os::unix::fs::symlink(h.join("mine/skills/ship"), h.join(a).join("skills/ship"))
            .unwrap();
    }
    std::os::unix::fs::symlink(h.join("mine/skills/plain"), h.join(".claude/skills/plain"))
        .unwrap();
    put(
        ".agents/skills/listed/SKILL.md",
        "---\ndescription: Installed.\n---\n",
    );
    put(
        ".agents/.skill-lock.json",
        r#"{"skills": {"listed": {"source": "some/<where>"}}}"#,
    );
    let p = h.join(".claude/plugins/cache/shop/browser/1.0");
    put(
        ".claude/plugins/cache/shop/browser/1.0/.claude-plugin/plugin.json",
        r#"{"name": "browser", "description": "Drives <a> browser."}"#,
    );
    put(
        ".claude/plugins/installed_plugins.json",
        &json!({"plugins": {"browser@shop": [{"installPath": p, "version": "1.0"}]}}).to_string(),
    );
    let book = Arc::new(Book::new(Some(&h.join("sessions.db"))).unwrap());
    let now = 1_800_000_000.0;
    book.tx(|c| {
        c.execute_batch(
            "INSERT INTO kept (id, title, made, at) VALUES ('s-1', 'First <b>', 1, 1), ('s-2', 'Second <b>', 1, 1);",
        )?;
        for (n, (kept, ago)) in [("s-2", 900.0), ("s-1", 500.0), ("s-1", 400.0)].iter().enumerate() {
            c.execute(
                "INSERT INTO said (kept, seg, n, who, text, at) VALUES (?1, 1, ?2, 'tool', 'Bash(python3 ~/.claude/skills/ship/ship.py up)', ?3)",
                (kept, n as i64, now - ago),
            )?;
        }
        Ok(())
    })
    .unwrap();
    let t = Tools::new(
        book,
        Arc::new(move || now),
        Places {
            home: h.clone(),
            claude: h.join(".claude"),
            notes: h.join(".claude.json"),
            codex: h.join(".codex"),
            agents: h.join(".agents"),
        },
    );
    (t.view().unwrap(), t.one("skill:ship").unwrap().unwrap())
}

/// What `tools_page.js` printed; None where there is no node.
fn drawn() -> Option<Value> {
    if std::process::Command::new("node")
        .arg("--version")
        .output()
        .is_err()
    {
        eprintln!("no node here: the page is not run");
        return None;
    }
    let (list, one) = answers();
    let here = env!("CARGO_MANIFEST_DIR");
    let mut p = std::process::Command::new("node")
        .arg(format!("{here}/tests/tools_page.js"))
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("node");
    let input = json!({"web": root().join("web"), "js": format!("{here}/web/tools.js"), "list": list, "one": one});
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
fn the_page_and_the_cards_are_drawn_from_what_the_program_answers() {
    let Some(d) = drawn() else { return };
    let text = |k: &str| {
        d[k].as_str()
            .unwrap_or_else(|| panic!("{k}: {}", d[k]))
            .to_string()
    };
    // (nothing a tool or a session is called becomes markup)
    let all = d.to_string();
    for raw in [
        "<script",
        "<img",
        "<i>key",
        "<u>it",
        "<s>time",
        "First <b>",
        "Second <b>",
        "<where>",
        "Drives <a>",
    ] {
        assert!(!all.contains(raw), "{raw}");
    }
    let folded = text("folded");
    for want in [
        "你自己的",
        "装来的技能",
        "插件",
        "ship",
        "plain",
        "Upload &lt;i&gt;key",
        "先问你",
        "3 次",
        "没写",
    ] {
        assert!(folded.contains(want), "{want}: {folded}");
    }
    assert!(
        folded.find(">ship<") < folded.find(">plain<"),
        "the one used comes first"
    );
    assert!(!folded.contains("skill:listed"), "folded: {folded}");
    let unfolded = text("unfolded");
    assert!(unfolded.contains("skill:listed") && unfolded.contains("plugin:browser@shop"));
    assert!(
        !unfolded.contains("browser@shop</b>"),
        "a plugin is called by its own name"
    );
    let open = text("open");
    for want in [
        "怎么用",
        "/ship",
        "$ship",
        "谁用过",
        "ship.py ×2",
        "href=\"#/k/s-1\"",
        "Second &lt;b&gt;",
        "~/&lt;b&gt;keys",
        "vault",
        "先问你：every &lt;s&gt;time",
        "不用问你",
        "Sturnus 不打开密钥",
    ] {
        assert!(open.contains(want), "{want}: {open}");
    }
    assert!(
        !open.contains("报错"),
        "nothing is said of what cannot be told"
    );
    assert!(!open.contains("# Ship") && text("doc").contains("# Ship"));
    assert_eq!(d["address"], json!("#/tools/skill%3Aship"));
    // (drawn anew while it is read: the place in the instructions, and the focus, on them and on a link)
    assert_eq!(d["held"], json!([true, 120, true, true]));
    assert_eq!(d["back"], json!(["", false]), "the chip leads to the list");
    assert_eq!(d["over"], json!(["", "#/tools", ["/api/tools"]]));
    assert_eq!(d["late"], json!([]));
    assert_eq!(d["closed"], json!(["#/tools", false]));
    assert!(text("gone").contains("First &lt;b&gt;") && !text("gone").contains("#/k/s-1"));
    assert_eq!(
        d["posted"],
        json!([["tools", {"id": "skill:listed", "own": true}]])
    );
    assert_eq!(d["toasts"].as_array().unwrap().len(), 1);
    assert!(text("en").contains("Your own") && !text("en").contains("你自己的"));
    assert_eq!(d["at"], json!(["skill:listed", true]));
    assert_eq!((&d["odd_address"], &d["bad_id"]), (&json!(""), &json!("")));
    // (the desk)
    assert_eq!(d["chip"], json!(["tools", "#/tools", "工具", ["tools"]]));
    assert_eq!(
        (&d["docks"][0]["key"], &d["docks"][0]["href"]),
        (&json!("tools"), &json!("#/tools"))
    );
    // (a card kept on the desk is there again only once the desk is told that its kind has come)
    assert_eq!(d["plugged"], json!(true));
    assert_eq!(
        d["keys"],
        json!(["tools", "tool:skill:ship", "other:#/k/s-1"])
    );
    assert_eq!(d["known"], json!([true, true, true, false, false]));
    assert_eq!(
        (&d["card"][1], &d["card"][2]),
        (&json!("一天内用过 1 个"), &json!("#/tools"))
    );
    let card = d["card"][3].as_str().unwrap();
    assert!(
        card.contains("href=\"#/tools/skill%3Aship\"") && card.contains("全部 4 个"),
        "{card}"
    );
    assert!(!card.contains(">plain<"), "never used: {card}");
    let one = d["one"][2].as_str().unwrap();
    for want in ["谁用过", "2 条会话，3 次", "密钥", "对外操作", "怎么用"] {
        assert!(one.contains(want), "{want}: {one}");
    }
    let opened = text("one_open");
    assert!(
        opened.contains("ship.py ×2") && opened.contains("放在") && opened.contains("不用问你"),
        "{opened}"
    );
    assert!(text("none").contains("没有这个工具了"));
    assert!(text("lost").contains("ship.py ×2") && text("again").contains("ship.py ×2"));
    let deleted = text("deleted");
    assert!(
        deleted.contains("没有这个工具了") && !deleted.contains("密钥"),
        "{deleted}"
    );
    // (an old detail does not hide what the list says since, and is said to be old)
    let (stale, page) = (text("stale"), text("stale_page"));
    let old = "刚才没读全，下面有些是上次读到的";
    for l in [&stale, &page] {
        assert!(
            l.contains("Newer words.") && l.contains("Another key") && l.contains(old),
            "{l}"
        );
        assert!(!l.contains("Second</b>") && l.contains("ship.py ×2"), "{l}");
    }
    assert!(!text("again").contains("上次读到的"));
    // (nor does a list that did not come, and that is said in sight, not within what is folded)
    let before = |k: &str| d["before"][k].as_str().unwrap();
    for k in ["page", "all"] {
        let l = before(k);
        assert!(l.contains("刚才没读到，下面是上次读到的"), "{k}: {l}");
        assert!(l.contains(">ship</b>"), "{k}: {l}");
    }
    assert!(before("one").contains(old), "{}", before("one"));
    assert_eq!(d["before"]["errs"], json!([true, false]));
    for l in d["anew"].as_array().unwrap() {
        assert!(!l.as_str().unwrap().contains("上次读到的"), "{l}");
    }
    // (what was not read of a tool is not said to be missing in it)
    let unread = d["unread"].as_array().unwrap();
    for l in unread {
        let l = l.as_str().unwrap();
        assert!(l.contains("它的说明没读到。"), "{l}");
        assert!(!l.contains("没写") && !l.contains("没有写用途"), "{l}");
    }
    assert!(unread[0].as_str().unwrap().contains(">没读到</i>"));
    let before = text("read_before");
    assert!(
        before.contains("Ships &lt;script&gt;")
            && before.contains("Upload &lt;i&gt;key")
            && !before.contains("说明没读到"),
        "{before}"
    );
    assert_eq!(d["late_tool"], json!([false, true, 0]));
    assert_eq!(d["nowhere"], json!([0, 0]));
    assert_eq!(
        d["race"],
        json!([false, false, ["/api/tools"]]),
        "asked for once more"
    );
    // (the session's name goes with the time that session used it)
    assert_eq!(
        d["last"],
        json!(["tls-c-ls\" title=\"First &lt;b&gt;\">", "tls-c-ls\">"])
    );
    assert_eq!(
        d["ends"],
        json!([
            [
                "报错了",
                "没有报错",
                "",
                "2 次报错",
                "3 次没有报错",
                "都没有报错"
            ],
            ["报错了", "", "", "2 次报错", "", ""]
        ])
    );
    // (an answer that is none keeps what was there; one out of shape stops nothing)
    assert_eq!(d["kept"], json!(true));
    assert_eq!(d["plugs"], json!(1));
    assert_eq!(d["odd"]["threw"], json!(""));
    let odd = d["odd"]["html"].as_str().unwrap();
    assert!(
        !odd.contains("[object") && !odd.contains("NaN") && !odd.contains("undefined"),
        "{odd}"
    );
}

#[test]
fn the_deck_is_asked_only_while_it_is_looked_at_and_seldom() {
    let Some(d) = drawn() else { return };
    assert_eq!(d["elsewhere"], json!(0));
    assert_eq!(d["first"], json!(["/api/tools"]));
    assert_eq!((&d["soon"], &d["hidden"]), (&json!([]), &json!([])));
    assert_eq!(d["later"], json!(["/api/tools"]));
    assert_eq!(d["opened"], json!(["/api/tools?id=skill%3Aship"]));
}

/// The scripts of the page share one scope: a name of this one's that another has would be one of them lost.
#[test]
fn its_names_are_its_own() {
    let names = |src: &str| -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        for l in src.lines() {
            for begins in ["const ", "let ", "function ", "async function ", "class "] {
                if let Some(rest) = l.strip_prefix(begins) {
                    let name: String = rest
                        .chars()
                        .take_while(|c| c.is_alphanumeric() || *c == '_' || *c == '$')
                        .collect();
                    if !name.is_empty() {
                        out.insert(name);
                    }
                }
            }
        }
        out
    };
    let mine = names(include_str!("../web/tools.js"));
    assert!(mine.len() > 25, "{mine:?}");
    assert!(
        mine.iter().all(|n| n.to_lowercase().starts_with("tl")),
        "{mine:?}"
    );
    let mut others = Vec::new();
    for dir in std::iter::once(root().join("web")).chain(
        std::fs::read_dir(root().join("crates"))
            .unwrap()
            .map(|e| e.unwrap().path().join("web")),
    ) {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let p = e.path();
            if p.extension().is_some_and(|x| x == "js") && !p.ends_with("tools.js") {
                others.push(p);
            }
        }
    }
    assert!(others.len() > 8);
    for p in others {
        let theirs = names(&std::fs::read_to_string(&p).unwrap());
        let both: Vec<&String> = mine.intersection(&theirs).collect();
        assert!(both.is_empty(), "{}: {both:?}", p.display());
    }
    // (and its styles: every class it gives a rule of its own to is its own)
    let css = include_str!("../web/tools.css");
    for l in css
        .lines()
        .map(str::trim)
        .filter(|l| l.starts_with('.') && l.contains('{'))
    {
        assert!(l.starts_with(".tls") || l.starts_with(".dk "), "{l}");
    }
}
