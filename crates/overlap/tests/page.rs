//! The plugin's page (`web/overlap.js`) run in node as the browser runs it (`overlap_page.js`): the line drawn on a
//! project's page from a hostile answer, opened and shut, in both languages, on another project's page, and gone with
//! the overlap; and where the page gives it its place (`web/app.js`), and that none of its names is another script's.

use std::collections::BTreeSet;
use std::io::Write;

use serde_json::{Value, json};

fn root() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// What `overlap_page.js` printed for ANSWER on the page of KEY; None where there is no node.
fn drawn(answer: &Value, key: &str) -> Option<Value> {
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
            "{}/tests/overlap_page.js",
            env!("CARGO_MANIFEST_DIR")
        ))
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("node");
    let input = json!({"web": root().join("web"), "js": format!("{}/web/overlap.js", env!("CARGO_MANIFEST_DIR")),
                       "answer": answer, "key": key});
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
fn the_line_is_drawn_escaped_opens_for_the_names_and_goes_with_the_overlap() {
    let answer = json!({"ok": true, "at": 1, "repos": {"p-demo": [
        {"id": "0123456789abcdef",
         "a": {"branch": "feat-<img src=x onerror=alert(1)>", "main": false, "sessions": [{"id": "claude:a", "name": "sa"}]},
         "b": {"branch": "main", "main": true, "sessions": [{"id": "claude:\"b", "name": "s<b>"}, {"id": 3}]},
         "files": ["src/<script>x</script>.rs", "g.txt", "loose.txt"], "more": 2, "locks": ["Cargo.lock"],
         "loose": ["loose.txt"], "conflict": true, "told": 1_800_000_000.5},
        {"id": "NOT-AN-ID", "a": {}, "b": {}, "files": ["x"]},
        {"id": "fedcba9876543210", "a": {}, "b": {}, "files": "x"},
        {"id": "fedcba9876543211", "a": {}, "b": {}, "files": []},
        "a string"
    ], "p-other": [], "p-two": [
        {"id": "0123456789abcde0", "a": {"branch": "one"}, "b": {"branch": "two"}, "files": ["x.txt"]}
    ]}, "cut": {"p-demo": 3, "p-other": "<img src=x>"}});
    let Some(out) = drawn(&answer, "p-demo") else {
        return;
    };
    let d = &out["drawn"];
    let text = |k: &str| d[k].as_str().unwrap().to_string();
    assert_eq!(text("before"), "", "nothing before the deck answered");
    // (shut: one line, the counts, each side by its branch, every name escaped; the malformed pairs left out)
    let shut = text("shut");
    assert_eq!(shut.matches("class=\"lap\"").count(), 1, "{shut}");
    assert!(shut.contains("改到同样的 5 个文件"), "{shut}");
    assert!(shut.contains("，<em>现在合并会冲突</em>"), "{shut}");
    assert!(
        shut.contains(
            "<div class=\"lap-note lap-cut\">还有 3 对改到同样文件的工作区没有列出</div>"
        ),
        "{shut}"
    );
    assert!(
        shut.contains("<b>feat-&lt;img src=x onerror=alert(1)&gt;</b> 和 <b>主工作区（main）</b>"),
        "{shut}"
    );
    assert!(shut.contains("data-lap=\"0123456789abcdef\" aria-expanded=\"false\""));
    assert!(
        !shut.contains("lap-more") && !shut.contains("<img"),
        "{shut}"
    );
    // (asked once, then not again within half a minute)
    assert_eq!(out["askedSoon"], json!(1));
    assert_eq!(out["asked"][0], json!("/api/overlap"));
    // (opened: each side's sessions, the files with what is not committed marked, the lock files apart, what git
    // said of a conflict and what that rests on, and that the two were told)
    let open = text("open");
    assert!(open.contains("aria-expanded=\"true\"") && open.contains("lap-more"));
    let first = open.find("<li>").unwrap();
    assert!(
        open[first..].starts_with(
            "<li><code>src/&lt;script&gt;x&lt;/script&gt;.rs</code></li><li><code>g.txt</code></li>"
        ),
        "{open}"
    );
    assert!(
        open.contains("<span class=\"lap-tag bad\">现在合并会冲突</span> git 说两边已经提交的内容现在合并会冲突（它只说会不会，不说是哪些文件，也可能只是锁文件）"),
        "{open}"
    );
    assert!(open.contains("<code>loose.txt</code><span class=\"lap-tag\">没提交</span>"));
    assert!(open.contains("<code>src/&lt;script&gt;x&lt;/script&gt;.rs</code>"));
    assert!(open.contains("还有 2 个"));
    assert!(open.contains("<code>Cargo.lock</code>"));
    assert!(open.contains("没提交的改动只按文件名比"));
    assert!(open.contains("AGO(1800000000.5)"));
    assert!(
        open.contains("<a data-go=\"claude:a\" title=\"sa\">A &lt;b&gt;title&lt;/b&gt;</a>"),
        "{open}"
    );
    assert!(
        open.contains("<a data-go=\"claude:&quot;b\" title=\"s&lt;b&gt;\">s&lt;b&gt;</a>"),
        "{open}"
    );
    assert!(
        !open.contains("<script") && !open.contains("<img"),
        "{open}"
    );
    let en = text("open_en");
    assert!(
        en.contains("change the same 5 files; <em>they would conflict now</em>"),
        "{en}"
    );
    assert!(en.contains("the main checkout (main)") && en.contains("not committed"));
    assert_eq!(out["open"], json!(["0123456789abcdef"]));
    assert_eq!(text("other"), "", "another project's page");
    // (of a project made of several repositories, each one's lines say which it is)
    let several = text("several");
    assert_eq!(several.matches("class=\"lap\"").count(), 2, "{several}");
    assert!(
        several.contains("<span>demo：<b>feat-")
            && several.contains("<span>two &lt;b&gt;1&lt;/b&gt;：<b>one</b> 和 <b>two</b>"),
        "{several}"
    );
    assert_eq!(
        text("after_bad"),
        open,
        "an answer that is none changes nothing"
    );
    assert_eq!(text("gone"), "", "the overlap gone, the line with it");
    assert_eq!(out["parts"], json!([{"view": "project", "key": "overlap"}]));
}

/// A project's first page gives the plugin its place under the changes, and draws what it adds there at each drawing; so
/// does the page of a repository no session has worked on.
#[test]
fn the_project_s_page_has_the_place_and_the_frame_draws_it() {
    let js = std::fs::read_to_string(root().join("web/project.js")).unwrap();
    for (built, drawn) in [
        ("function pjBuildOver(", "function pjDrawOver("),
        ("function pjDrawRepo(", "function pjDrawRepo("),
    ] {
        let body = |begins: &str| {
            let start = js.find(begins).unwrap();
            &js[start..start + js[start..].find("\n}\n").unwrap()]
        };
        assert_eq!(body(built).matches("<div id=\"pjPlug\"></div>").count(), 1);
        assert!(body(drawn).contains("dkPlugParts('project', $('#pjPlug'));"));
    }
    let desk = std::fs::read_to_string(root().join("web/desk.js")).unwrap();
    assert!(desk.contains("function dkPlugParts(view, box, only = '') {"));
}

/// Every name the script declares at its top is its own: none is declared by the page's scripts or another plugin's
/// (they all share one scope in the browser).
#[test]
fn none_of_the_script_s_names_is_another_s() {
    let declared = |src: &str| -> BTreeSet<String> {
        src.lines()
            .filter_map(|l| {
                let rest = l
                    .strip_prefix("const ")
                    .or_else(|| l.strip_prefix("let "))
                    .or_else(|| l.strip_prefix("var "))
                    .or_else(|| l.strip_prefix("function "))
                    .or_else(|| l.strip_prefix("async function "))?;
                let name: String = rest
                    .chars()
                    .take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '$')
                    .collect();
                (!name.is_empty()).then_some(name)
            })
            .collect()
    };
    let mine = declared(include_str!("../web/overlap.js"));
    assert!(mine.contains("LAP") && mine.contains("lapHtml"), "{mine:?}");
    let mut others: Vec<std::path::PathBuf> = std::fs::read_dir(root().join("web"))
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .collect();
    for c in std::fs::read_dir(root().join("crates")).unwrap().flatten() {
        if c.file_name() == "overlap" {
            continue;
        }
        if let Ok(rd) = std::fs::read_dir(c.path().join("web")) {
            others.extend(rd.flatten().map(|e| e.path()));
        }
    }
    let mut seen = 0;
    for p in others
        .iter()
        .filter(|p| p.extension().is_some_and(|x| x == "js"))
    {
        let theirs = declared(&std::fs::read_to_string(p).unwrap());
        let both: Vec<&String> = mine.intersection(&theirs).collect();
        assert!(both.is_empty(), "{}: {both:?}", p.display());
        seen += 1;
    }
    assert!(seen >= 8, "{seen} scripts looked at");
    // (its classes too: `lap` and `lap-…` are no other stylesheet's)
    for p in others
        .iter()
        .filter(|p| p.extension().is_some_and(|x| x == "css"))
    {
        let css = std::fs::read_to_string(p).unwrap();
        assert!(
            !css.contains(".lap ") && !css.contains(".lap-") && !css.contains(".lap{"),
            "{}",
            p.display()
        );
    }
}
