//! A package kept current by the deck: once the commits after its `rev` have stood a while, a step brings it up to date
//! from an **outline** of them (the commits' messages, the files with their lines added and removed, the declarations
//! and the comments that document that came and went: never the whole diff), made by the deck, and asks a model only
//! for a **patch** of the parts those commits touched, which the deck checks, applies and keeps. A step that needs no
//! model (only documents, tests or files of no part changed) only moves `rev`.
//!
//! Nothing a model answers writes a command or an address the person might run or open: of its patch only the parts,
//! links, features and issues are taken, and an interface's example (`eg`) is put back as it was.
//!
//! The loop (`Pack::pass`, a pass a minute) takes one step for one matter at most, by the setting `pack_auto`
//! (`follow`, `daily`, `off`) and `pack_per_day`; the person may ask for a step at any time (`Pack::update`).

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, LazyLock, Mutex};

use regex::Regex;
use serde_json::{Map, Value, json};
use sturnus_base::{py, py_slice, tx};

use super::behind::{behind, commit_of, head_of};
use super::facts::Asking;
use super::{Pack, Put, Said, Shown};
use crate::api;
use crate::config::{pack_all_per_day, pack_auto, pack_on, pack_per_day};
use crate::tasks::BRACED;

/// The longest an outline of the commits a step takes may be, in characters (one commit is taken whatever its length,
/// its outline cut).
pub const OUTLINE_MAX: usize = 28_000;
/// The most one file's share of an outline is, in characters.
pub const FILE_MAX: usize = 4_000;
/// Commits an outline names, the oldest; of more, how many more.
pub const COMMITS_MAX: usize = 30;
/// Characters of a commit's body an outline gives.
pub const BODY_MAX: usize = 400;
/// Characters of a line of an outline, at most.
pub const LINE_MAX: usize = 200;
/// Seconds the newest commit must have stood before the loop takes a step for it.
pub const QUIET: f64 = 900.0;
/// The hour of the machine's day after which a `daily` run may begin.
pub const HOUR: i32 = 4;
/// Characters of a model's note kept in a step's event.
pub const NOTE_MAX: usize = 200;
/// Seconds the git commands of one step may take in all.
pub const WITHIN: f64 = 60.0;
/// Seconds of rest between two passes of the loop.
pub const PASS: f64 = 60.0;
/// Times one answer is mended: what a fault is in is left out of it, and the rest tried again.
pub const MENDS: usize = 4;
/// Faults a step's event names of what was left out of an answer.
pub const LEFT_MAX: usize = 12;
/// Seconds a model may take over one answer (the step is on a thread of its own, and holds nothing up).
pub const ANSWER: f64 = 300.0;
/// Seconds the loop takes no step for a matter whose last step could not be written to the record (a full disk): no
/// record of its asking was kept, so the loop would ask the same model the same thing a minute later, and again.
pub const STOPPED: f64 = 6.0 * 3600.0;
/// A file whose change is more lines than this is not asked for its diff: it is said to be cut.
const DIFF_LINES: i64 = 4_000;
/// Lines of one comment that documents an outline gives: of a module's (`//!`) and of any other. What a thing is for
/// is said first; the rest is detail a package does not hold.
const DOC_LINES: (usize, usize) = (4, 2);
/// Room kept at an outline's end for the line that says it was cut.
const CUT_ROOM: usize = 100;

/// What a model is asked: the package's parts (each by its name and where its code is: enough to place a new file and
/// to name a link's other end), those the commits touched as they are written now, what is linked to them, and the
/// outline. (`{{`, `}}`: braces the model sees single.)
pub const PROMPT: &str = r#"你在维护一个软件项目的「档案」：一份 JSON，记着项目由哪些模块组成、各模块的接口、模块之间的连线、功能和已知问题。代码刚有了改动，请把档案里因此不对了的地方改对，只改这些。

项目：{title}。档案上次核对到提交 {from}，这次看到提交 {to} 为止（{n} 次提交）。

## 档案里现有的模块（id｜名字｜代码位置）
{parts}

## 这次改动碰到的模块，档案里现在是这样写的（JSON）
{touched}

## 和它们有关的连线、功能、问题（JSON）
{related}

## 这次改动的提要
不是完整的 diff：只有提交说明、每个文件增删的行数、增删的声明（函数、类型、路由、命令）和说明性注释的头几行。「+」开头是加的，「-」开头是删的。测试文件只列出、不展开。
{outline}

## 怎么回答
只输出一个 JSON 对象（补丁），不要别的字：
{{"format": "sturnus.package.patch/1", "parts": {{"set": [], "drop": []}}, "links": {{"set": [], "drop": []}}, "features": {{"set": []}}, "issues": {{"set": []}}, "unsure": [], "note": "一句话：这次改了档案的什么"}}
规则：
- set 里的一项：id 是已有的，只写要改的字段（没写的保持原样；字段里的列表，比如 gives，要改就写完整的）；id 是新的，写完整的一项。drop 是要去掉的 id。连线的 id 是「from>to:kind」。用不到的键可以不写。
- 只改提要里看得出来变了的。模块的一句话（does）不再准确了才改；接口（gives）有增、删、改名、换了参数才改；出现了新的目录或文件、而且是一个新模块，就加一个模块（kind、title、does、code；顶层模块的 layer 用已有的层名）和它与别的模块的连线；整个模块删掉了，就 drop 它和它的连线。
- 不在「这次改动碰到的模块」里的模块，只能改它的名字（title），不能 drop。上面没有列出的连线、功能、问题不要改。已有的连线只改 what 和 via，已有的功能只改 state 和 by，已有的问题只改 state 和 at；功能和问题不要删（见下一条）。
- 提交说明里说修好了的问题，如果在 issues 里，把它的 state 改成 closed；说明里明说还没解决的新问题，可以加一条（kind 是 bug、limit、debt、risk、question 之一，state 是 open）。功能做完了，把它的 state 改成 done。上面列出的功能和问题只给了几个字段；新加一项要写完整：功能是 id、title、does（一句话）、state、by（做它的模块 id）；问题是 id、title、kind、state、at（所在模块 id）。
- 提要里看不出来的不要猜：把那个模块的 id 放进 unsure，它的内容保持原样。放进 unsure 的模块不要再写它的 set 项，也不要 drop（写了不收）；看得出一部分、足够改对的，就改，不要放进 unsure。
- 给人看的文字写中文，短而平实；代码里的名字（name、sig、code）照代码原样。长度：does 不超过 160 字，title 40，sig 200，连线的 what 60；一个模块的 gives 最多 10 条，owns 最多 6 条。
- 什么都不用改，就输出 {{"format": "sturnus.package.patch/1", "note": "档案不用改"}}。"#;

/// The keys of a model's patch that are taken; anything else it holds is dropped.
const TAKEN: [&str; 7] = [
    "format", "parts", "links", "features", "issues", "unsure", "note",
];

const CODE: [&str; 18] = [
    "rs", "py", "js", "mjs", "ts", "tsx", "jsx", "go", "swift", "kt", "java", "c", "h", "cc",
    "cpp", "rb", "sh", "sql",
];

/// The beginnings of a line that make it a declaration.
const DECLARES: [&str; 21] = [
    "pub ",
    "fn ",
    "async fn ",
    "struct ",
    "enum ",
    "trait ",
    "impl ",
    "mod ",
    "const ",
    "static ",
    "type ",
    "macro_rules!",
    "def ",
    "class ",
    "function ",
    "export ",
    "func ",
    "protocol ",
    "extension ",
    "interface ",
    "CREATE TABLE",
];

/// The beginnings of a comment that documents.
const DOCUMENTS: [&str; 4] = ["///", "//!", "/**", "\"\"\""];

fn ending(path: &str) -> &str {
    let name = path.rsplit('/').next().unwrap_or(path);
    match name.rfind('.') {
        Some(i) if i > 0 => &name[i + 1..],
        _ => "",
    }
}

/// Whether a file is code, by its name: an ending of `CODE`, `Cargo.toml`, `package.json`, `Dockerfile`, and a `yml` or
/// `yaml` under a folder named `deploy` or at the top.
pub fn is_code(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    let ext = ending(path);
    if CODE.contains(&ext) || ["Cargo.toml", "package.json", "Dockerfile"].contains(&name) {
        return true;
    }
    if ext == "yml" || ext == "yaml" {
        let folders: Vec<&str> = path.split('/').collect();
        return folders.len() == 1 || folders[..folders.len() - 1].contains(&"deploy");
    }
    false
}

/// Whether a file is a test, a fixture or a lock (`tests/`, `test/`, `*.lock`, `*.snap`, a path with a folder named
/// `tests` or `fixtures`): it tells nothing of the design, whichever part it is in. It is named with its counts, never
/// outlined, and no reason to ask a model.
pub fn is_test(path: &str) -> bool {
    let folders: Vec<&str> = path.split('/').collect();
    let folders = &folders[..folders.len() - 1];
    path.starts_with("tests/")
        || path.starts_with("test/")
        || ["lock", "snap"].contains(&ending(path))
        || folders.iter().any(|f| *f == "tests" || *f == "fixtures")
}

/// Whether a file is a document, a test or a lock (`is_test`, `docs/`, `*.md`): never outlined; one of no part is only
/// counted. (A document a part names as its own is still a reason to ask: the part may be that document.)
pub fn is_aside(path: &str) -> bool {
    is_test(path) || path.starts_with("docs/") || ending(path) == "md"
}

/// Whether a line is a comment that documents. (EXT: the file's ending; `# ` at a line's start is a comment of a py or
/// sh file.)
fn documents(line: &str, ext: &str) -> bool {
    let t = line.trim_start();
    DOCUMENTS.iter().any(|d| t.starts_with(d))
        || ((ext == "py" || ext == "sh") && line.starts_with("# "))
}

/// Whether a line added or removed tells something of the design: a declaration, a route, a usage line, or a comment
/// that documents.
fn telling(line: &str, ext: &str) -> bool {
    let t = line.trim_start();
    DECLARES.iter().any(|d| t.starts_with(d))
        || line.contains("\"/api/")
        || line.contains("'/api/")
        || line.contains("usage:")
        || documents(line, ext)
}

fn cut(s: &str, n: usize) -> String {
    py_slice(s, 0, n).to_string()
}

/// A file that differs between the two ends of a range.
#[derive(Debug, Clone)]
struct File {
    /// Its name at the range's end.
    path: String,
    /// A rename's name at its beginning.
    old: Option<String>,
    /// Lines added and removed (None for a file that is not text).
    lines: Option<(i64, i64)>,
    part: Option<String>,
    /// The part of a rename's name at its beginning: a file moved out of a part still touches that part.
    old_part: Option<String>,
}

impl File {
    /// The part it is placed with: its own, else the one it was moved out of.
    fn home(&self) -> Option<&str> {
        self.part.as_deref().or(self.old_part.as_deref())
    }

    /// Whether it is a document, a test or a lock of no part by both its names, which is only counted.
    fn loose_aside(&self) -> bool {
        self.home().is_none() && is_aside(&self.path) && self.old.as_deref().is_none_or(is_aside)
    }

    /// Whether it is a reason to ask a model, by either of its names: a part's file that is no test, or a file of no
    /// part that is code (and no document, test or lock).
    fn matters(&self) -> bool {
        let by = |path: &str, part: &Option<String>| match part {
            Some(_) => !is_test(path),
            None => is_code(path) && !is_aside(path),
        };
        by(&self.path, &self.part) || self.old.as_deref().is_some_and(|o| by(o, &self.old_part))
    }

    fn counted(&self) -> String {
        match self.lines {
            Some((a, r)) => format!("+{a} -{r}"),
            None => "binary".into(),
        }
    }
}

/// The files that differ between FROM and TO (whole names), with their lines added and removed: `diff --numstat -z`,
/// a rename by its new name; the first `behind::NAMES`, and whether there were more (`true`: the list was cut there).
/// None: git did not say (it failed, or there was no time), which is not "no file".
fn numstat(ask: &Asking, root: &str, from: &str, to: &str) -> Option<(Vec<File>, bool)> {
    let said = ask.ask(
        root,
        &[
            "diff",
            "--numstat",
            "-z",
            "-M",
            "--no-ext-diff",
            "--no-textconv",
            "--ignore-submodules=all",
            from,
            to,
            "--",
        ],
    )?;
    let (mut out, mut cut) = (vec![], false);
    let mut it = said.split('\0');
    while let Some(head) = it.next() {
        if head.trim().is_empty() {
            continue;
        }
        if out.len() >= super::behind::NAMES {
            cut = true;
            break;
        }
        let mut f = head.splitn(3, '\t');
        let (a, r, rest) = (
            f.next().unwrap_or(""),
            f.next().unwrap_or(""),
            f.next().unwrap_or(""),
        );
        let (path, old) = if rest.is_empty() {
            let old = it.next().unwrap_or("").to_string();
            (it.next().unwrap_or("").to_string(), Some(old))
        } else {
            (rest.to_string(), None)
        };
        if path.is_empty() {
            continue;
        }
        let lines = match (a.parse::<i64>(), r.parse::<i64>()) {
            (Ok(a), Ok(r)) => Some((a, r)),
            _ => None,
        };
        out.push(File {
            path,
            old,
            lines,
            part: None,
            old_part: None,
        });
    }
    Some((out, cut))
}

/// What a step makes of a range of commits.
#[derive(Debug, Clone, Default)]
pub struct Outline {
    pub text: String,
    /// Commits in the range.
    pub commits: usize,
    /// Files that differ in it.
    pub files: usize,
    /// The parts those files are (a renamed file's by both its names), in the package's order.
    pub parts: Vec<String>,
    /// The parts whose files' outline was cut: the deck's own word that they are not sure.
    pub unsure: Vec<String>,
    /// Whether a model is to be asked: a file that is no test is a part's, or a file of no part is code (and no
    /// document, test or lock), by either name of a renamed one.
    pub matters: bool,
    /// Whether it was cut to fit `OUTLINE_MAX`.
    pub over: bool,
    /// Whether git did not say what it was asked for the whole range (the commits, the files, or the commits' messages):
    /// then nothing of it is to be taken for unchanged.
    pub broken: bool,
    /// Whether the list of files was cut at `behind::NAMES`: what the files past it are is not known, and a step does
    /// not take such a stretch at all.
    pub cut_files: bool,
}

/// The parts of a file whose outline was cut (by both names of a renamed one) marked unsure (once).
fn lost(f: &File, unsure: &mut Vec<String>) {
    for p in [&f.part, &f.old_part].into_iter().flatten() {
        if !unsure.contains(p) {
            unsure.push(p.clone());
        }
    }
}

/// The text of an outline, written up to its room.
struct Writer {
    text: String,
    n: usize,
    room: usize,
    full: bool,
}

impl Writer {
    fn put(&mut self, line: &str) -> bool {
        let k = line.chars().count() + 1;
        if self.full || self.n + k > self.room {
            self.full = true;
            return false;
        }
        self.text.push_str(line);
        self.text.push('\n');
        self.n += k;
        true
    }
}

/// The lines of one file's outline, from its diff of FROM and TO: each hunk's function context once, each line added or
/// removed that tells something (`telling`), cut at `LINE_MAX`; of a comment that documents and runs over lines, the
/// first few (`DOC_LINES`). Also how many lines its share (`FILE_MAX`, its header HEAD included) left out. None: its
/// diff could not be read.
fn of_file(
    ask: &Asking,
    root: &str,
    from: &str,
    to: &str,
    f: &File,
    head: &str,
) -> Option<(Vec<String>, usize)> {
    let mut args = vec![
        "--literal-pathspecs",
        "diff",
        "-U0",
        "-M",
        "--no-ext-diff",
        "--no-textconv",
        "--no-color",
        "--ignore-submodules=all",
        from,
        to,
        "--",
    ];
    if let Some(old) = &f.old {
        args.push(old);
    }
    args.push(&f.path);
    let said = ask.ask(root, &args)?;
    let ext = ending(&f.path);
    let (mut lines, mut seen): (Vec<String>, HashSet<String>) = (vec![], HashSet::new());
    let mut inside = false;
    // (the comment being read: its sign, whether a module's, and how many of its lines were taken)
    let mut doc: Option<(u8, bool, usize)> = None;
    for l in said.lines() {
        if l.starts_with("diff --git ") {
            inside = false;
            continue;
        }
        if let Some(rest) = l.strip_prefix("@@") {
            inside = true;
            doc = None;
            let context = rest.split_once("@@").map_or("", |(_, c)| c).trim();
            if !context.is_empty() && seen.insert(context.to_string()) {
                lines.push(cut(&format!("@@ {context}"), LINE_MAX));
            }
            continue;
        }
        if !inside {
            continue;
        }
        if !(l.starts_with('+') || l.starts_with('-')) {
            doc = None;
            continue;
        }
        let (sign, body) = (l.as_bytes()[0], &l[1..]);
        if documents(body, ext) {
            let module = body.trim_start().starts_with("//!");
            let taken = match doc {
                Some((s, m, n)) if s == sign && m == module => n,
                _ => 0,
            };
            doc = Some((sign, module, taken + 1));
            if taken < if module { DOC_LINES.0 } else { DOC_LINES.1 } {
                lines.push(cut(l, LINE_MAX));
            }
            continue;
        }
        doc = None;
        if telling(body, ext) {
            lines.push(cut(l, LINE_MAX));
        }
    }
    let mut n = head.chars().count() + 1;
    let mut kept = vec![];
    for (i, l) in lines.iter().enumerate() {
        let k = l.chars().count() + 1;
        if n + k > FILE_MAX {
            return Some((kept, lines.len() - i));
        }
        n += k;
        kept.push(l.clone());
    }
    Some((kept, 0))
}

/// The outline of the range FROM..TO (whole names) of the repository ROOT, for the package DOC, no longer than
/// `OUTLINE_MAX` (`over`: it was cut to fit).
pub(super) fn outline(ask: &Asking, root: &str, doc: &Value, from: &str, to: &str) -> Outline {
    let span = format!("{from}..{to}");
    let listed = ask.ask(root, &["rev-list", "--reverse", &span]);
    let numbered = numstat(ask, root, from, to);
    let broken = listed.is_none() || numbered.is_none();
    let all: Vec<String> = listed
        .unwrap_or_default()
        .lines()
        .filter(|h| !h.is_empty())
        .map(str::to_string)
        .collect();
    let (mut files, cut_files) = numbered.unwrap_or_default();
    let mut out = Outline {
        commits: all.len(),
        files: files.len(),
        broken,
        cut_files,
        ..Outline::default()
    };
    let rank: HashMap<&str, usize> = doc["parts"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
        .filter_map(|(i, p)| Some((p["id"].as_str()?, i)))
        .collect();
    for f in files.iter_mut() {
        f.part = sturnus_package::place(doc, &f.path);
        f.old_part = f
            .old
            .as_deref()
            .and_then(|o| sturnus_package::place(doc, o));
    }
    let ranked = |p: Option<&str>| {
        p.map_or(usize::MAX, |p| {
            rank.get(p).copied().unwrap_or(usize::MAX - 1)
        })
    };
    // (by part, in the package's order, then those of no part; each in git's order)
    files.sort_by_key(|f| ranked(f.home()));
    let mut touched: Vec<String> = vec![];
    for f in &files {
        for p in [&f.part, &f.old_part].into_iter().flatten() {
            if !touched.contains(p) {
                touched.push(p.clone());
            }
        }
    }
    touched.sort_by_key(|p| ranked(Some(p)));
    out.matters = files.iter().any(File::matters);
    out.parts = touched;
    let mut w = Writer {
        text: String::new(),
        n: 0,
        room: OUTLINE_MAX - CUT_ROOM,
        full: false,
    };
    let mut unsure: Vec<String> = vec![];

    // ---- the commits ----
    w.put(&format!("commits ({}, oldest first):", all.len()));
    let first: Vec<&str> = all.iter().take(COMMITS_MAX).map(String::as_str).collect();
    if !first.is_empty() {
        let mut args = vec![
            "log",
            "--no-walk=unsorted",
            "--no-show-signature",
            "--abbrev=7",
            "--format=%h%x1f%s%x1f%b%x1e",
        ];
        args.extend(&first);
        let said = ask.ask(root, &args);
        out.broken |= said.is_none();
        let said = said.unwrap_or_default();
        for c in said.split('\u{1e}') {
            let f: Vec<&str> = c.trim_start_matches('\n').splitn(3, '\u{1f}').collect();
            if f.len() < 2 || f[0].is_empty() {
                continue;
            }
            w.put(&cut(&format!("- {} {}", f[0], f[1]), LINE_MAX));
            let body = cut(f.get(2).copied().unwrap_or("").trim(), BODY_MAX);
            for l in body.lines().filter(|l| !l.trim().is_empty()) {
                w.put(&format!("  {l}"));
            }
        }
    }
    if all.len() > COMMITS_MAX {
        w.put(&format!("… and {} more commits", all.len() - COMMITS_MAX));
    }

    // ---- the files ----
    w.put("");
    w.put(&format!("files ({}):", files.len()));
    let aside: Vec<&File> = files.iter().filter(|f| f.loose_aside()).collect();
    let mut loose_said = false;
    for f in &files {
        if f.loose_aside() {
            continue;
        }
        if f.home().is_none() && !loose_said {
            loose_said = true;
            w.put("of no part:");
        }
        // (a renamed file by both its names, and the part of each when they differ)
        let name = match &f.old {
            Some(o) => format!("{o} → {}", f.path),
            None => f.path.clone(),
        };
        let part = match (&f.old_part, &f.part) {
            (Some(o), Some(p)) if o != p => format!("{o} → {p}"),
            (Some(o), None) => format!("{o} → no part"),
            (None, Some(p)) if f.old.is_some() => format!("no part → {p}"),
            (_, Some(p)) => p.clone(),
            (None, None) => String::new(),
        };
        let line = if part.is_empty() {
            format!("{name}  {}", f.counted())
        } else {
            format!("{name}  {}  {part}", f.counted())
        };
        if !w.put(&cut(&line, LINE_MAX)) {
            lost(f, &mut unsure);
        }
    }
    if !aside.is_empty() {
        w.put(&format!(
            "{} documents, tests or locks of no part, not outlined",
            aside.len()
        ));
    }
    if out.cut_files {
        w.put(&format!(
            "… the list of files is cut here: there are more than {}",
            super::behind::NAMES
        ));
    }

    // ---- what the code files say ----
    for f in &files {
        if !is_code(&f.path) || is_aside(&f.path) {
            continue;
        }
        if w.full {
            lost(f, &mut unsure);
            continue;
        }
        let head = match &f.part {
            Some(p) => format!("{} ({p})", f.path),
            None => f.path.clone(),
        };
        let size = f.lines.map_or(0, |(a, r)| a + r);
        let (lines, more) = if f.lines.is_none() {
            continue; // (not text: nothing to read in it)
        } else if size > DIFF_LINES {
            (vec![], size as usize)
        } else {
            match of_file(ask, root, from, to, f, &head) {
                Some(got) => got,
                None => {
                    lost(f, &mut unsure);
                    (vec![], 0)
                }
            }
        };
        if lines.is_empty() && more == 0 {
            continue;
        }
        w.put("");
        w.put(&head);
        for l in &lines {
            w.put(l);
        }
        if more > 0 {
            w.put(&format!("… {more} more lines of this file's outline"));
            lost(f, &mut unsure);
        }
        if w.full {
            lost(f, &mut unsure);
        }
    }
    if w.full {
        out.over = true;
        w.text
            .push_str("… the outline is cut here: what follows did not fit\n");
    }
    out.text = w.text.trim_end().to_string();
    out.unsure = unsure;
    out
}

/// The range a step takes, and its outline: the commits after FROM on the first-parent line of HEAD, oldest first (FROM
/// no ancestor of HEAD: the one range FROM..HEAD), as many of the oldest as fit their outline in `OUTLINE_MAX` and
/// change no more files than are read (`behind::NAMES`), one at least. `to`: the last commit taken (a whole name).
pub(super) fn range(
    ask: &Asking,
    root: &str,
    doc: &Value,
    from: &str,
    head: &str,
) -> (String, Outline) {
    let line: Vec<String> = if ask
        .ask(root, &["merge-base", "--is-ancestor", from, head])
        .is_some()
    {
        let span = format!("{from}..{head}");
        ask.ask(root, &["rev-list", "--reverse", "--first-parent", &span])
            .unwrap_or_default()
            .lines()
            .filter(|h| !h.is_empty())
            .map(str::to_string)
            .collect()
    } else {
        vec![]
    };
    if line.is_empty() {
        return (head.to_string(), outline(ask, root, doc, from, head));
    }
    let mut made: HashMap<usize, Outline> = HashMap::new();
    let at = |k: usize, made: &mut HashMap<usize, Outline>| -> bool {
        let o = made
            .entry(k)
            .or_insert_with(|| outline(ask, root, doc, from, &line[k - 1]));
        // (a stretch of more files than are read is not taken either: fewer commits are tried, so that what came
        // before a change too large is still read)
        !o.over && !o.cut_files
    };
    let n = line.len();
    let k = if at(n, &mut made) {
        n
    } else {
        // (the most that fit: lo fits, hi does not)
        let (mut lo, mut hi) = (0, n);
        while hi - lo > 1 {
            let mid = (lo + hi) / 2;
            if at(mid, &mut made) {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        lo.max(1)
    };
    if !made.contains_key(&k) {
        at(k, &mut made);
    }
    let o = made.remove(&k).unwrap_or_default();
    (line[k - 1].clone(), o)
}

/// `outline`, with a reading of its own (`WITHIN` seconds at most): FROM and TO as git takes a commit's name.
pub fn outline_of(root: &str, doc: &Value, from: &str, to: &str) -> Outline {
    outline(&Asking::within(WITHIN), root, doc, from, to)
}

/// `range`, with a reading of its own (`WITHIN` seconds at most).
pub fn range_of(root: &str, doc: &Value, from: &str, head: &str) -> (String, Outline) {
    range(&Asking::within(WITHIN), root, doc, from, head)
}

/// The parts of a package in the order the prompt lists them: each top-level part followed by the parts in it (and
/// theirs); a part that names no part it is in, at the end.
fn ordered(parts: &[Value]) -> Vec<&Value> {
    let id = |p: &Value| p["id"].as_str().unwrap_or("").to_string();
    let ids: HashSet<String> = parts.iter().map(id).collect();
    let mut out: Vec<&Value> = vec![];
    let mut done: HashSet<usize> = HashSet::new();
    fn walk<'a>(
        parts: &'a [Value],
        up: &str,
        out: &mut Vec<&'a Value>,
        done: &mut HashSet<usize>,
        depth: usize,
    ) {
        if depth > 4 {
            return;
        }
        for (i, p) in parts.iter().enumerate() {
            if !done.contains(&i) && p["in"].as_str() == Some(up) {
                done.insert(i);
                out.push(p);
                walk(parts, p["id"].as_str().unwrap_or(""), out, done, depth + 1);
            }
        }
    }
    for (i, p) in parts.iter().enumerate() {
        let up = p["in"].as_str().unwrap_or("");
        if done.contains(&i) || (!up.is_empty() && ids.contains(up)) {
            continue;
        }
        done.insert(i);
        out.push(p);
        walk(
            parts,
            p["id"].as_str().unwrap_or(""),
            &mut out,
            &mut done,
            1,
        );
    }
    for (i, p) in parts.iter().enumerate() {
        if !done.contains(&i) {
            out.push(p);
        }
    }
    out
}

/// Whether V names a part the stretch touched (TOUCHED).
fn at_touched(v: &Value, touched: &HashSet<&str>) -> bool {
    v.as_str().is_some_and(|i| touched.contains(i))
}

/// Whether the prompt shows the link L: one of its ends is a part the stretch touched.
fn shown_link(l: &Value, touched: &HashSet<&str>) -> bool {
    at_touched(&l["from"], touched) || at_touched(&l["to"], touched)
}

/// Whether the prompt shows the feature F: a part the stretch touched does it.
fn shown_feature(f: &Value, touched: &HashSet<&str>) -> bool {
    f["by"]
        .as_array()
        .is_some_and(|b| b.iter().any(|p| at_touched(p, touched)))
}

/// Whether the prompt shows the issue I: it is at a part the stretch touched, or at none.
fn shown_issue(i: &Value, touched: &HashSet<&str>) -> bool {
    match i["at"].as_array() {
        Some(a) if !a.is_empty() => a.iter().any(|p| at_touched(p, touched)),
        _ => true,
    }
}

/// Whether the prompt shows the item IT of LIST (a part: every one, at least by its name).
fn shown(list: &str, it: &Value, touched: &HashSet<&str>) -> bool {
    match list {
        "links" => shown_link(it, touched),
        "features" => shown_feature(it, touched),
        "issues" => shown_issue(it, touched),
        _ => true,
    }
}

/// The prompt for the package DOC (its project's TITLE), the range FROM (as the package writes it) .. TO (short) of N
/// commits, and its outline.
pub fn prompt(title: &str, doc: &Value, from: &str, to: &str, o: &Outline) -> String {
    let empty = vec![];
    let parts = doc["parts"].as_array().unwrap_or(&empty);
    let s = |v: &Value| v.as_str().unwrap_or("").to_string();
    let lines: Vec<String> = ordered(parts)
        .iter()
        .map(|p| {
            let mut code = vec![s(&p["code"])];
            code.extend(p["also"].as_array().into_iter().flatten().map(s));
            let code: Vec<String> = code.into_iter().filter(|c| !c.is_empty()).collect();
            format!("{}｜{}｜{}", s(&p["id"]), s(&p["title"]), code.join(", "))
        })
        .collect();
    let touched: HashSet<&str> = o.parts.iter().map(String::as_str).collect();
    let items: Vec<&Value> = parts
        .iter()
        .filter(|p| p["id"].as_str().is_some_and(|i| touched.contains(i)))
        .collect();
    let links: Vec<&Value> = doc["links"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|l| shown_link(l, &touched))
        .collect();
    let features: Vec<Value> = doc["features"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|f| shown_feature(f, &touched))
        .map(|f| json!({"id": f["id"], "title": f["title"], "state": f["state"], "by": f["by"]}))
        .collect();
    let issues: Vec<Value> = doc["issues"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|i| shown_issue(i, &touched))
        .map(|i| json!({"id": i["id"], "title": i["title"], "kind": i["kind"], "state": i["state"], "at": i["at"]}))
        .collect();
    let compact = |v: &Value| serde_json::to_string(v).unwrap_or_default();
    py::format(
        PROMPT,
        &[
            ("title", title),
            ("from", from),
            ("to", to),
            ("n", &o.commits.to_string()),
            ("parts", &lines.join("\n")),
            ("touched", &compact(&json!(items))),
            (
                "related",
                &compact(&json!({"links": links, "features": features, "issues": issues})),
            ),
            ("outline", &o.text),
        ],
    )
}

/// The fields an entry of a list's `set` may have, as `docs/package.md` gives them for that kind of item (and as
/// `sturnus_package::check` reads them); a link's `id` is how an entry names its link. Anything else is taken off.
const FIELDS: [(&str, &[&str]); 4] = [
    (
        "parts",
        &[
            "id", "kind", "title", "does", "layer", "in", "code", "also", "owns", "gives",
        ],
    ),
    ("links", &["id", "from", "to", "kind", "what", "via"]),
    (
        "features",
        &["id", "title", "does", "by", "state", "since", "group"],
    ),
    (
        "issues",
        &[
            "id", "title", "kind", "state", "at", "from", "since", "note",
        ],
    ),
];
/// The fields of an interface (`gives`).
const GIVES: [&str; 6] = ["id", "name", "form", "sig", "does", "eg"];
/// What an entry for an item the package has may change, by list: what the prompt showed of it. Of a part the
/// stretch did not touch, its name (the prompt lists it by id, name and place, without its sentence; a touched one is
/// taken as it is); of a link, what it is for and
/// the interface it goes by (its ends name it); of a feature, where it stands and the parts that do it; of an issue,
/// where it stands and the parts it is at (the prompt shows no `note`).
const OF_KEPT: [(&str, &[&str]); 4] = [
    ("parts", &["id", "title"]),
    ("links", &["id", "from", "to", "kind", "what", "via"]),
    ("features", &["id", "state", "by"]),
    ("issues", &["id", "state", "at"]),
];
/// The fields an entry names its item by, by list: what is no change of the item.
const NAMING: [(&str, &[&str]); 4] = [
    ("parts", &["id"]),
    ("links", &["id", "from", "to", "kind"]),
    ("features", &["id"]),
    ("issues", &["id"]),
];
/// Characters of an id a model wrote that an event names.
const ID_SAID: usize = 60;
/// The longest answer that is read, in characters.
pub const ANSWER_MAX: usize = 200_000;
/// What an event names of what the rules held back of an answer, at most (of more: how many more).
pub const HELD_MAX: usize = 12;

fn fields_of<'a>(table: &[(&str, &'a [&'a str])], list: &str) -> &'a [&'a str] {
    table
        .iter()
        .find(|(l, _)| *l == list)
        .map_or(&[], |(_, f)| *f)
}

/// What a model's answer was made of, taken as far as it may be.
#[derive(Debug, Clone, PartialEq)]
pub struct Taken {
    /// The patch that is laid over the package.
    pub patch: Value,
    /// The keys of the answer that are not taken at all (`TAKEN`).
    pub dropped: Vec<String>,
    /// What the rules took out of the lists that would have changed something, in short words (`parts.drop base`,
    /// `parts[db].gives`), `HELD_MAX` at most and then how many more.
    pub held: Vec<String>,
}

/// A model's answer read as a patch, of which only what it may write is taken: the keys of `TAKEN`; of every entry
/// the fields of `FIELDS` (an interface's of `GIVES`), each of the kind it is (`of_its_kind`); no `order`; `drop` of
/// `parts` and `links` only, a part only when the stretch touched it (TOUCHED: `Outline::parts`) and the answer does
/// not name it `unsure`, a link only when one of its ends is touched or dropped by this same patch; of an item the
/// package has, nothing when the prompt did not show it, else what `OF_KEPT` says (a part the stretch touched is
/// taken as it is); a new item only with an id as the format says; no entry for a part the answer itself names
/// `unsure`. The model was shown only those parts whole, the rest by name, and of links, features and issues those
/// that name the touched parts: what it could not see it may not rewrite. In every interface of a part it sets, `eg` is
/// as the kept package DOC has it for that interface id, wherever the interface stood (interface ids are one namespace
/// in a package), and taken off a new one. Err: the sentence that says why it is no patch (no JSON object in it;
/// longer than `ANSWER_MAX`).
pub fn taken(answer: &str, doc: &Value, touched: &[String]) -> Result<Taken, String> {
    if answer.len() > ANSWER_MAX {
        let n = answer.chars().count();
        if n > ANSWER_MAX {
            return Err(format!("the answer is too long ({n} characters)"));
        }
    }
    let Some(found) = BRACED.find(answer) else {
        return Err("the answer holds no JSON object".into());
    };
    let v = py::loads_answer(found.as_str()).map_err(|e| format!("the answer is no JSON: {e}"))?;
    let Value::Object(got) = v else {
        return Err("the answer is no JSON object".into());
    };
    let mut patch = Map::new();
    let mut dropped = vec![];
    for (k, v) in got {
        if TAKEN.contains(&k.as_str()) {
            patch.insert(k, v);
        } else {
            dropped.push(k);
        }
    }
    // (what an event names of an answer is a few short names, whatever the answer wrote)
    if dropped.len() > HELD_MAX {
        let more = dropped.len() - (HELD_MAX - 1);
        dropped.truncate(HELD_MAX - 1);
        dropped.push(format!("… and {more} more"));
    }
    let dropped: Vec<String> = dropped.iter().map(|k| cut(k, ID_SAID)).collect();
    let mut held = vec![];
    ruled(&mut patch, doc, touched, &mut held);
    if held.len() > HELD_MAX {
        let more = held.len() - (HELD_MAX - 1);
        held.truncate(HELD_MAX - 1);
        held.push(format!("… and {more} more"));
    }
    let held: Vec<String> = held.iter().map(|h| cut(h, LINE_MAX)).collect();
    // (the examples the kept package has, by interface: an interface's id is its own in the whole package, so that
    // one moved from a part to another keeps its example)
    let mut eg: HashMap<String, Value> = HashMap::new();
    for p in doc["parts"].as_array().into_iter().flatten() {
        for g in p["gives"].as_array().into_iter().flatten() {
            if let Some(gid) = g["id"].as_str()
                && let Some(e) = g.get("eg")
            {
                eg.insert(gid.to_string(), e.clone());
            }
        }
    }
    if let Some(set) = patch
        .get_mut("parts")
        .and_then(|p| p.get_mut("set"))
        .and_then(Value::as_array_mut)
    {
        for e in set.iter_mut() {
            let Some(gives) = e.get_mut("gives").and_then(Value::as_array_mut) else {
                continue;
            };
            for g in gives.iter_mut() {
                let Some(g) = g.as_object_mut() else { continue };
                let gid = g
                    .get("id")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                match eg.get(&gid) {
                    Some(e) => {
                        g.insert("eg".into(), e.clone());
                    }
                    None => {
                        g.shift_remove("eg");
                    }
                }
            }
        }
    }
    Ok(Taken {
        patch: Value::Object(patch),
        dropped,
        held,
    })
}

/// The ends of a link named by its id (`from>to:kind`).
fn ends(id: &str) -> Option<(&str, &str)> {
    let (from, rest) = id.split_once('>')?;
    let (to, _) = rest.rsplit_once(':')?;
    Some((from, to))
}

/// Whether V is of the kind the field K of an entry is: `gives` a list of objects whose values are texts (`eg` aside:
/// it is put back as the kept package has it), `also`, `owns`, `by` and `at` lists of texts, any other a text. A null
/// is of every kind (it takes a field off). So nothing nested, and nothing of a kind the check does not look for,
/// reaches the record through a field.
fn of_its_kind(k: &str, v: &Value) -> bool {
    let texts = |v: &Value| v.as_array().is_some_and(|a| a.iter().all(Value::is_string));
    v.is_null()
        || match k {
            "gives" => v.as_array().is_some_and(|a| {
                a.iter().all(|g| {
                    g.as_object()
                        .is_some_and(|g| g.iter().all(|(k, x)| k == "eg" || x.is_string()))
                })
            }),
            "also" | "owns" | "by" | "at" => texts(v),
            _ => v.is_string(),
        }
}

/// The item of LIST in the package DOC whose id is ID.
fn kept_in<'a>(doc: &'a Value, list: &str, id: &str) -> Option<&'a Value> {
    doc[list]
        .as_array()
        .into_iter()
        .flatten()
        .find(|x| sturnus_package::item_id(list, x) == id)
}

/// The rules of `taken` laid over the lists of PATCH, what they took out that would have changed something said in
/// HELD. (What is not as a patch's form says is left as it is: `apply` says it, and the step leaves that entry out.)
fn ruled(patch: &mut Map<String, Value>, doc: &Value, touched: &[String], held: &mut Vec<String>) {
    let touched: HashSet<&str> = touched.iter().map(String::as_str).collect();
    let unsure: HashSet<String> = patch
        .get("unsure")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_string)
        .collect();
    // (whether the field K given as V would change the item IT as kept)
    let changes = |it: &Value, k: &str, v: &Value| match it.get(k) {
        Some(was) => was != v,
        None => !v.is_null(),
    };
    let mut parts_dropped: HashSet<String> = HashSet::new();
    for list in ["parts", "links", "features", "issues"] {
        let Some(Value::Object(ops)) = patch.get_mut(list) else {
            continue;
        };
        // ---- order: never ----
        if let Some(order) = ops.shift_remove("order")
            && order.as_array().is_some_and(|o| !o.is_empty())
        {
            held.push(format!("{list}.order"));
        }
        // ---- drop: of parts the stretch touched and the answer is sure of, of links to or from them or to a part
        // dropped here ----
        let all_texts = |v: &Value| v.as_array().is_some_and(|a| a.iter().all(Value::is_string));
        if let Some(drop) = ops.get("drop").cloned()
            && all_texts(&drop)
        {
            let mut keep: Vec<Value> = vec![];
            for d in drop.as_array().into_iter().flatten() {
                let id = d.as_str().unwrap_or("");
                let may = match list {
                    "parts" => touched.contains(id) && !unsure.contains(id),
                    "links" => ends(id).is_some_and(|(f, t)| {
                        [f, t]
                            .iter()
                            .any(|p| touched.contains(p) || parts_dropped.contains(*p))
                    }),
                    _ => false,
                };
                if may {
                    if list == "parts" {
                        parts_dropped.insert(id.to_string());
                    }
                    keep.push(d.clone());
                } else if kept_in(doc, list, id).is_some() {
                    held.push(format!("{list}.drop {id}"));
                }
            }
            if keep.is_empty() {
                ops.shift_remove("drop");
            } else {
                ops.insert("drop".into(), Value::Array(keep));
            }
        }
        // ---- set: the format's fields, each of its kind; of a kept item nothing when it was not shown, else what it
        // may change; a new item with an id as the format says; no part the answer is unsure of ----
        let Some(set) = ops.get_mut("set").and_then(Value::as_array_mut) else {
            continue;
        };
        let fields = fields_of(&FIELDS, list);
        let of_kept = fields_of(&OF_KEPT, list);
        let naming = fields_of(&NAMING, list);
        let mut out = Vec::with_capacity(set.len());
        for (i, mut e) in set.drain(..).enumerate() {
            let Some(o) = e.as_object_mut() else {
                out.push(e);
                continue;
            };
            o.retain(|k, _| fields.contains(&k.as_str()));
            if let Some(gives) = o.get_mut("gives").and_then(Value::as_array_mut) {
                for g in gives.iter_mut().filter_map(Value::as_object_mut) {
                    g.retain(|k, _| GIVES.contains(&k.as_str()));
                }
            }
            // (a field whose value is of another kind than the field's is taken off, and said)
            let at = match sturnus_package::entry_id(list, &e) {
                Some(id) => format!("{list}[{}]", cut(&id, ID_SAID)),
                None => format!("{list}.set[{i}]"),
            };
            let Some(o) = e.as_object_mut() else { continue };
            let odd: Vec<String> = o
                .iter()
                .filter(|(k, v)| !of_its_kind(k, v))
                .map(|(k, _)| k.clone())
                .collect();
            for k in odd {
                held.push(format!("{at}.{k}"));
                o.shift_remove(&k);
            }
            let Some(id) = sturnus_package::entry_id(list, &e) else {
                out.push(e);
                continue;
            };
            if list == "parts" && unsure.contains(&id) {
                held.push(format!("parts[{id}]"));
                continue;
            }
            let Some(it) = kept_in(doc, list, &id) else {
                // (a new item named otherwise than the format says would be named by the check by its place, which
                // is no entry's: the whole answer would be lost for it)
                if list != "links" && !sturnus_package::is_id(&id) {
                    held.push(format!("{list}[{}]", cut(&id, ID_SAID)));
                    continue;
                }
                out.push(e);
                continue;
            };
            if list == "parts" && touched.contains(id.as_str()) {
                out.push(e);
                continue;
            }
            let Some(o) = e.as_object_mut() else { continue };
            // (an item the prompt did not show is not changed at all)
            if !shown(list, it, &touched) {
                if o.iter()
                    .any(|(k, v)| !naming.contains(&k.as_str()) && changes(it, k, v))
                {
                    held.push(format!("{list}[{id}]"));
                }
                continue;
            }
            let nulls_off = list == "parts";
            let mut off: Vec<String> = vec![];
            for (k, v) in o.iter() {
                let outside = !of_kept.contains(&k.as_str());
                let null_name = nulls_off && v.is_null() && (k == "title" || k == "does");
                if outside || null_name {
                    if changes(it, k, v) {
                        held.push(format!("{list}[{id}].{k}"));
                    }
                    off.push(k.clone());
                }
            }
            for k in off {
                o.shift_remove(&k);
            }
            out.push(e);
        }
        *set = out;
    }
}

/// Where a fault of the checker is: `parts[id]`, `features[id]`, `issues[id]`, or a link by its place in the list.
static IN_ITEM: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\A(parts|links|features|issues)\[([^\]]+)\]").expect("IN_ITEM"));
/// Where a fault of a patch's form is: an entry of a list's `set`, by its place.
static IN_ENTRY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\A`(parts|links|features|issues)\.set\[(\d+)\]`").expect("IN_ENTRY")
});

/// The entries of PATCH's `set`s that FAULTS are in, taken out of the patch, each with its list and the fault that named
/// it: so that one item a model wrote wrongly (a list one entry too long, a link to a part that is not there) does not
/// throw away the rest of its answer. RESULT: the package the patch made, when the faults are the checker's (a link is
/// then named by its place there); none, when they are of the patch's own form (an entry by its place in `set`). A
/// fault in nothing the patch set takes nothing out.
fn left_out(
    patch: &mut Value,
    result: Option<&Value>,
    faults: &[String],
) -> Vec<(String, Value, String)> {
    let mut out: Vec<(String, Value, String)> = vec![];
    let Some(result) = result else {
        // (by place, the last first, so that no place moves before it is taken)
        let mut at: Vec<(String, usize, &String)> = faults
            .iter()
            .filter_map(|f| {
                let c = IN_ENTRY.captures(f)?;
                Some((c[1].to_string(), c[2].parse().ok()?, f))
            })
            .collect();
        at.sort_by(|a, b| b.1.cmp(&a.1));
        at.dedup_by(|a, b| a.0 == b.0 && a.1 == b.1);
        for (list, i, f) in at {
            if let Some(set) = patch
                .get_mut(&list)
                .and_then(|l| l.get_mut("set"))
                .and_then(Value::as_array_mut)
                && i < set.len()
            {
                out.push((list, set.remove(i), f.clone()));
            }
        }
        out.reverse();
        return out;
    };
    let mut seen: HashSet<(String, String)> = HashSet::new();
    for f in faults {
        let Some(c) = IN_ITEM.captures(f) else {
            continue;
        };
        let list = c[1].to_string();
        let id = if list == "links" {
            match c[2]
                .parse::<usize>()
                .ok()
                .and_then(|i| result["links"].get(i))
            {
                Some(x) => sturnus_package::item_id("links", x),
                None => continue,
            }
        } else {
            c[2].to_string()
        };
        if !seen.insert((list.clone(), id.clone())) {
            continue;
        }
        let Some(set) = patch
            .get_mut(&list)
            .and_then(|l| l.get_mut("set"))
            .and_then(Value::as_array_mut)
        else {
            continue;
        };
        let mut kept = Vec::with_capacity(set.len());
        for e in set.drain(..) {
            if sturnus_package::entry_id(&list, &e).as_deref() == Some(id.as_str()) {
                out.push((list.clone(), e, f.clone()));
            } else {
                kept.push(e);
            }
        }
        *set = kept;
    }
    out
}

/// The parts an entry left out of an answer was about, whose description may now be short of something: the part
/// itself, a link's two ends. (A feature or an issue left out says nothing against the parts it names: it is in the
/// step's record, and no part is marked for it.)
fn about_parts(list: &str, e: &Value) -> Vec<String> {
    let t = |k: &str| e.get(k).and_then(Value::as_str).map(str::to_string);
    match list {
        "parts" => t("id").into_iter().collect(),
        "links" => match sturnus_package::entry_id("links", e) {
            Some(id) => {
                let (from, rest) = id.split_once('>').unwrap_or((&id, ""));
                let to = rest.rsplit_once(':').map_or(rest, |(to, _)| to);
                vec![from.to_string(), to.to_string()]
            }
            None => t("from").into_iter().chain(t("to")).collect(),
        },
        _ => vec![],
    }
}

/// What a step came to.
#[derive(Debug, Clone, PartialEq)]
pub enum Stepped {
    /// The matter has no package, or is no repository.
    Nothing,
    /// Nothing behind: nothing to do.
    Level,
    /// The package brought up to date (`quiet`: without a model): the event's body.
    Done(Value),
    /// Nothing kept: the event's body, with the sentence under `failed`.
    Failed(Value),
    /// Nothing kept, and the package was changed (or dropped) while the step was under way: the event's body, with
    /// `MOVED` under `failed`, or the step's own reason when it had failed besides. As `Failed`, except that it does
    /// not end a `daily` run: what was handed in may have left the package still behind.
    Moved(Value),
    /// Nothing done, because git did not say how far behind the package is (not waited for, or the commit `rev` names
    /// not found): not `Level`, and it does not end a `daily` run.
    Unknown,
    /// Nothing done and nothing written, no model asked: while the step read the commits the person held the project
    /// or switched packages off, or (a step of the loop's own) other steps used up the day's count.
    Stood,
}

/// One step for the matter M (of kind `repo`, with a package): how far behind it is, the range and its outline, and,
/// unless nothing of it matters, the model's patch, applied, checked and kept with one event `auto`; the parts the model
/// or the outline's cuts left unsure marked so. ASKED: the person asked for it.
pub fn step(
    pack: &Pack,
    m: &Shown,
    model: &dyn api::Model,
    now: f64,
    asked: bool,
) -> anyhow::Result<Stepped> {
    if m.kind != "repo" {
        return Ok(Stepped::Nothing);
    }
    let Some(kept) = pack.store.get(&m.id)? else {
        return Ok(Stepped::Nothing);
    };
    // (asked before anything of the project is read: the person may have held it, or switched packages off, between
    // the moment the step was decided on and now)
    if pack.quiet(&m.id)? {
        return Ok(Stepped::Stood);
    }
    let doc = kept.doc;
    let b = behind(&m.key, &doc, now, true);
    if b["known"] != true {
        return Ok(Stepped::Unknown);
    }
    if b["commits"].as_i64().unwrap_or(0) == 0 {
        return Ok(Stepped::Level);
    }
    let rev = b["rev"].as_str().unwrap_or("").to_string();
    // (the commits are read by many commands: once the person holds the project or switches packages off, the one
    // that is running ends and no further one is begun)
    let ask = Asking::within(WITHIN).unless({
        let (pack, id) = (pack.clone(), m.id.clone());
        move || pack.quiet(&id).unwrap_or(true)
    });
    let (Some(from), Some((head, short_head))) =
        (commit_of(&ask, &m.key, &rev), head_of(&ask, &m.key))
    else {
        // (git said nothing: for want of time, or because the person's word ended the reading)
        return Ok(if pack.quiet(&m.id)? {
            Stepped::Stood
        } else {
            Stepped::Unknown
        });
    };
    let (to, o) = range(&ask, &m.key, &doc, &from, &head);
    // (seven at least, whatever `core.abbrev` the repository sets: a shorter name is no `rev` `behind` takes)
    let to_short = ask
        .ask(&m.key, &["rev-parse", "--short=7", &to])
        .unwrap_or_else(|| to.chars().take(7).collect());
    // (reading the range may have taken a while, and the person may have held the project or switched packages off
    // meanwhile: asked again before anything is written)
    if pack.quiet(&m.id)? {
        return Ok(Stepped::Stood);
    }
    let mut body = Map::new();
    body.insert("from".into(), json!(rev));
    body.insert("to".into(), json!(to_short));
    body.insert("commits".into(), json!(o.commits));
    body.insert("files".into(), json!(o.files));
    body.insert("parts".into(), json!(o.parts));
    body.insert("chars".into(), json!([0, 0]));
    body.insert("n".into(), json!(0));
    body.insert("changed".into(), json!({}));
    body.insert("unsure".into(), json!([]));
    body.insert("note".into(), json!(""));
    body.insert("dropped".into(), json!([]));
    body.insert("left".into(), json!([]));
    body.insert("held".into(), json!([]));
    body.insert("quiet".into(), json!(false));
    body.insert("failed".into(), json!(""));
    if o.cut_files {
        body.insert("cut".into(), json!(true));
    }
    let with_rev = |d: &Value| {
        let mut d = d.clone();
        d["about"]["rev"] = json!(to_short);
        d
    };
    // (every step that keeps nothing says so as made from the package it read: when that has changed meanwhile, the
    // state is not marked)
    let failing = |body: Map<String, Value>, why: &str| -> anyhow::Result<Stepped> {
        fail(pack, m, now, body, (&rev, &short_head), &doc, why)
    };

    // (git not waited for, or not saying what changed in the range: what is not known is not taken for nothing, and
    // rev stays)
    if ask.late() || o.broken || o.commits == 0 {
        let why = if ask.late() {
            "git did not answer in time: the range was not read whole"
        } else {
            "git did not say what changed in the commits after rev"
        };
        return failing(body, why);
    }
    // (a change of more files than are read is not read at all: neither the outline nor a model sees the files past
    // the cut, and an answer that changes nothing would move rev over them)
    if o.cut_files {
        let why = format!(
            "more than {} files changed in these commits: the deck does not read a change of that size (a session of the project hands the package in anew)",
            super::behind::NAMES
        );
        return failing(body, &why);
    }

    // ---- nothing of it matters: only rev moves ----
    if !o.matters {
        body.insert("quiet".into(), json!(true));
        let said = Said {
            kind: "auto".into(),
            body: body.clone(),
        };
        return Ok(
            match pack.store.put_as(
                &m.id,
                &with_rev(&doc),
                "sturnus",
                now,
                Some(said),
                &[],
                Some(&doc),
            )? {
                Put::Taken { changed, n } => {
                    body.insert("n".into(), json!(n));
                    body.insert("changed".into(), changed);
                    Stepped::Done(Value::Object(body))
                }
                Put::Refused(faults) => failing(body, &faults[0])?,
                Put::Moved => moved(pack, m, now, body)?,
            },
        );
    }

    // ---- the model's patch ----
    // (the model set for the role is read once, checked, and that same one is asked: a setting changed in between does
    // not send the text to a model that was not checked. A model whose command line runs with tools could act on what
    // a repository's text tells it: it is given none)
    let chosen = crate::config::model_for(&pack.cfg.all(), "assist");
    if let Some(source) = chosen
        .as_ref()
        .and_then(|c| c.get("source"))
        .and_then(Value::as_str)
        && TOOLED.contains(&source)
    {
        let why = format!(
            "the model set for keeping packages current ({source}) runs with tools: text of a repository is not given to it"
        );
        return failing(body, &why);
    }
    let p = prompt(&m.title, &doc, &rev, &to_short, &o);
    let how = api::Ask {
        m: chosen,
        timeout: Some(ANSWER),
        ..api::Ask::default()
    };
    // (let through, or not, at the moment the model would be asked: `Pack::admit`. A project held or packages
    // switched off since the step began is asked nothing; a step of the loop's own also stands when the day's count
    // was used up meanwhile, or the person chose that nothing be updated by itself. A request let through is not
    // called back: its answer is kept, and it counts from here on, whatever comes of it, for the day of this moment)
    let Some((at, n)) = pack.admit(&m.id, now, asked)? else {
        return Ok(Stepped::Stood);
    };
    // (from here until the step ends a request is out for the matter)
    let _out = pack.sent(&m.id);
    // (the moment, and the number of the asking as the record counts it, are written into whatever record comes of
    // the step: an event that names its asking is not counted a second time)
    body.insert("asked_at".into(), json!(at));
    body.insert("asked".into(), json!(n));
    let answer = model.ask(&p, "assist", &how);
    let answer_len = answer.as_ref().map_or(0, |a| a.chars().count());
    body.insert("chars".into(), json!([p.chars().count(), answer_len]));
    let answer = match answer {
        Ok(a) => a,
        Err(e) => {
            let why = format!("the model did not answer: {}", cut(&e.to_string(), 300));
            return failing(body, &why);
        }
    };
    let Taken {
        patch,
        dropped,
        held,
    } = match taken(&answer, &doc, &o.parts) {
        Ok(t) => t,
        Err(why) => return failing(body, &why),
    };
    body.insert("dropped".into(), json!(dropped));
    body.insert("held".into(), json!(held));
    let note = patch["note"]
        .as_str()
        .map(|n| cut(n, NOTE_MAX))
        .unwrap_or_default();
    body.insert("note".into(), json!(note));
    let mut patch = patch;
    patch["rev"] = json!(to_short);
    // (a fault in one item the answer set does not throw the rest of the answer away: that item is left out and said,
    // the parts it was about are marked not sure, and the rest is tried again; a fault in nothing the answer set, or
    // one still there after `MENDS` times, and nothing is kept)
    let (mut left, mut left_parts): (Vec<String>, Vec<String>) = (vec![], vec![]);
    let mut mended = 0;
    let result = loop {
        let (out, why) = match sturnus_package::apply(&doc, &patch) {
            Err(faults) => (
                left_out(&mut patch, None, &faults),
                format!("the answer is no patch as its form says: {}", faults[0]),
            ),
            Ok(r) => {
                let (faults, _) = sturnus_package::check(&r);
                let Some(first) = faults.first() else {
                    break r;
                };
                (
                    left_out(&mut patch, Some(&r), &faults),
                    format!("the package the patch makes is not as the format says: {first}"),
                )
            }
        };
        if out.is_empty() || mended >= MENDS {
            return failing(body, &why);
        }
        mended += 1;
        for (list, e, f) in out {
            if left.len() < LEFT_MAX {
                left.push(cut(&f, LINE_MAX));
            }
            left_parts.extend(about_parts(&list, &e));
        }
    };
    body.insert("left".into(), json!(left));
    // (unsure: the parts the model named, of those the package has, those the outline's cuts left, and those what was
    // left out of the answer was about)
    let have: HashSet<&str> = result["parts"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| p["id"].as_str())
        .collect();
    let mut unsure: Vec<String> = vec![];
    for u in patch["unsure"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .chain(o.unsure.iter().map(String::as_str))
        .chain(left_parts.iter().map(String::as_str))
    {
        if have.contains(u) && !unsure.iter().any(|x| x == u) {
            unsure.push(u.to_string());
        }
    }
    body.insert("unsure".into(), json!(unsure));
    let said = Said {
        kind: "auto".into(),
        body: body.clone(),
    };
    Ok(
        match pack.store.put_as(
            &m.id,
            &result,
            "sturnus",
            now,
            Some(said),
            &unsure,
            Some(&doc),
        )? {
            Put::Taken { changed, n } => {
                body.insert("n".into(), json!(n));
                body.insert("changed".into(), changed);
                Stepped::Done(Value::Object(body))
            }
            Put::Refused(faults) => {
                let why = format!(
                    "the package the patch makes is not as the format says: {}",
                    faults[0]
                );
                failing(body, &why)?
            }
            Put::Moved => moved(pack, m, now, body)?,
        },
    )
}

/// The sources of models whose command line runs with tools (`models.rs` starts `pi` so): a repository's text is
/// not given to one.
const TOOLED: [&str; 1] = ["pi"];

/// A step whose package was changed (or dropped) while it was under way: what it made is not laid over what was handed
/// in meanwhile. Its event says so (the day's count has the call, when a model was asked), without the mark that keeps
/// the loop from this state: what was handed in has likely moved `rev`, and the loop is to look again. A package that
/// is gone needs no event.
fn moved(
    pack: &Pack,
    m: &Shown,
    now: f64,
    mut body: Map<String, Value>,
) -> anyhow::Result<Stepped> {
    body.insert("failed".into(), json!(MOVED));
    let body = Value::Object(body);
    pack.store.alone(&m.id, now, "auto", "sturnus", &body)?;
    Ok(Stepped::Moved(body))
}

/// What a step's event says when the package was changed while it was under way.
pub const MOVED: &str =
    "the package was changed while this step was under way: what it made was not laid over it";

/// A step that kept nothing: its event says why, and the state (REV, HEAD) is not tried again by the loop, while the
/// package is still FROM, the one the step read (a session that handed the repair in meanwhile is not held off; a
/// package that is gone gets no event).
fn fail(
    pack: &Pack,
    m: &Shown,
    now: f64,
    mut body: Map<String, Value>,
    (rev, head): (&str, &str),
    from: &Value,
    why: &str,
) -> anyhow::Result<Stepped> {
    let why = cut(why, 400);
    body.insert("failed".into(), json!(why));
    let body = Value::Object(body);
    let marked = pack
        .store
        .failed(&m.id, now, "sturnus", &body, rev, head, &why, from)?;
    // (the package was changed, or dropped, while the step was under way: nothing was marked, and as with `moved` a
    // `daily` run is not ended by it, for the package may still be behind)
    Ok(if marked {
        Stepped::Failed(body)
    } else {
        Stepped::Moved(body)
    })
}

/// A request that is out to a model for a matter, for as long as this is held (`Pack::sent`).
struct Out(Arc<Mutex<HashSet<String>>>, String);

impl Drop for Out {
    fn drop(&mut self) {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&self.1);
    }
}

// ---------- when ----------

/// The beginning of the machine's day NOW is in, and the hour `HOUR` of it.
pub fn day_of(now: f64) -> (f64, f64) {
    let t = py::localtime(now);
    let start = py::mktime(t.year, t.mon, t.mday, 0, 0, 0).unwrap_or(now - (now % 86400.0));
    let hour =
        py::mktime(t.year, t.mon, t.mday, HOUR, 0, 0).unwrap_or(start + f64::from(HOUR) * 3600.0);
    (start, hour)
}

/// `HOUR` of the machine's next day after NOW's.
fn next_hour(now: f64) -> f64 {
    let t = py::localtime(now);
    py::mktime(t.year, t.mon, t.mday + 1, HOUR, 0, 0).unwrap_or(now + 86400.0)
}

/// When the main folder's HEAD was made (its committer's time).
fn head_at(root: &str) -> f64 {
    let ask = Asking::within(super::facts::WITHIN);
    ask.ask(
        root,
        &["log", "-1", "--no-show-signature", "--format=%ct", "HEAD"],
    )
    .and_then(|t| t.trim().parse().ok())
    .unwrap_or(0.0)
}

/// Where a matter's package stands with the deck's keeping it current.
#[derive(Debug, Clone, PartialEq)]
pub struct Standing {
    pub mode: &'static str,
    pub per_day: i64,
    /// Steps of today that asked a model.
    pub today: i64,
    /// `level`, `unknown`, `waiting`, `due`, `running`, `spent` (`why` is `all` when it is the day's count of all
    /// packages together that is used up), `failed`, `off`, `held` (the person holds this project: not followed),
    /// `shut` (packages are switched off altogether).
    pub state: &'static str,
    pub next: f64,
    pub why: String,
}

/// A step under way for a matter: ended when this goes out of scope, whatever became of the step (a panic in it too),
/// so that no matter is left "being updated" for good.
struct Under<'a>(&'a Pack, &'a str);

impl Drop for Under<'_> {
    fn drop(&mut self) {
        self.0.end(self.1);
    }
}

impl Pack {
    /// Whether a step for the matter MID is under way.
    pub fn running(&self, mid: &str) -> bool {
        self.running
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .contains(mid)
    }

    /// The step for MID begun: false when one is under way already.
    fn begin(&self, mid: &str) -> bool {
        self.running
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(mid.to_string())
    }

    fn end(&self, mid: &str) {
        self.running
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(mid);
    }

    /// The matter MID held from the loop until `STOPPED` seconds after NOW: its step ended in E.
    fn stop(&self, mid: &str, now: f64, e: &anyhow::Error) {
        let why = format!(
            "the deck could not write its record: {}",
            cut(&e.to_string(), 300)
        );
        self.stopped
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(mid.to_string(), (now + STOPPED, why));
    }

    /// Why the loop holds MID back at NOW, when it does (`stop`).
    fn stopped_why(&self, mid: &str, now: f64) -> Option<String> {
        let mut held = self.stopped.lock().unwrap_or_else(|e| e.into_inner());
        match held.get(mid) {
            Some((until, why)) if now < *until => Some(why.clone()),
            Some(_) => {
                held.remove(mid);
                None
            }
            None => None,
        }
    }

    /// Steps of today (the machine's day) that asked a model for MID. Every asking is written to the record before
    /// the model is asked (`Store::asked_add`, by `admit`), so the count holds whatever came of the step: its event
    /// could not be written, its package was dropped while the model answered, the deck was started again before the
    /// answer came. A step is of the day its model was asked in.
    pub fn today(&self, mid: &str, now: f64) -> anyhow::Result<i64> {
        self.store.asked_n(Some(mid), day_of(now).0)
    }

    /// Steps of today that asked a model, of all matters together.
    pub fn today_all(&self, now: f64) -> anyhow::Result<i64> {
        self.store.asked_n(None, day_of(now).0)
    }

    /// Whether a request is out to a model for MID just now: a step that was let through and has not ended.
    pub fn out(&self, mid: &str) -> bool {
        self.out
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .contains(mid)
    }

    /// That a request is out for MID, for as long as what this gives is held.
    fn sent(&self, mid: &str) -> Out {
        self.out
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(mid.to_string());
        Out(self.out.clone(), mid.to_string())
    }

    /// The last word before a model is asked for MID, by a step begun at NOW (ASKED: the person asked for it).
    /// Some(the moment): let through, and written to the record as an asking of that moment. None: not let through,
    /// because the person holds the project or switched packages off, or (a step of the loop's own) the day's count
    /// is used up or the person chose that nothing be updated by itself. Under the gate, which the person's switch,
    /// hold and mode also take: a word of theirs acknowledged before this stops the step, and the count is read and
    /// the asking written as one, so that two steps do not both take the day's last place. An asking that cannot be
    /// written is not made: the error is the step's. With the moment, the asking's number in the record.
    ///
    /// An asking is of the day it is written in. One that waited for the record while the day turned was let
    /// through by the count of the day before: it is taken back, and asked anew of the new day's count.
    pub fn admit(&self, mid: &str, now: f64, asked: bool) -> anyhow::Result<Option<(f64, i64)>> {
        let _gate = self.gate.lock().unwrap_or_else(|e| e.into_inner());
        // (a day turns once: the turns are counted only so that a clock gone wild ends this)
        let (mut from, mut turns) = (now, 0);
        loop {
            let at = self.now().max(from);
            if self.quiet(mid)? {
                return Ok(None);
            }
            if !asked && (pack_auto(&self.cfg.all()) == "off" || self.spent(mid, at)?) {
                return Ok(None);
            }
            let n = self.store.asked_add(mid, at)?;
            let after = self.now();
            if turns >= 2 || day_of(after).0 <= day_of(at).0 {
                return Ok(Some((at, n)));
            }
            self.store.asked_drop(n)?;
            (from, turns) = (after, turns + 1);
        }
    }

    /// Whether nothing of the matter MID is to be read or asked just now: the person holds it, or packages are
    /// switched off. Asked of the settings and the record as they are at this moment.
    pub fn quiet(&self, mid: &str) -> anyhow::Result<bool> {
        Ok(!pack_on(&self.cfg.all()) || self.store.held(mid)?)
    }

    /// Whether the day's steps that ask a model are used up at NOW, MID's own or those of all projects together.
    pub fn spent(&self, mid: &str, now: f64) -> anyhow::Result<bool> {
        let cfg = self.cfg.all();
        Ok(self.today(mid, now)? >= pack_per_day(&cfg)
            || self.today_all(now)? >= pack_all_per_day(&cfg))
    }

    /// Where the package of M (kept: DOC) stands, with B what `behind` says of it now.
    pub fn standing(&self, m: &Shown, b: &Value, now: f64) -> anyhow::Result<Standing> {
        let cfg = self.cfg.all();
        let (mode, per_day) = (pack_auto(&cfg), pack_per_day(&cfg));
        let today = self.today(&m.id, now)?;
        let mut st = Standing {
            mode,
            per_day,
            today,
            state: "due",
            next: 0.0,
            why: String::new(),
        };
        let life = self.store.life(&m.id)?;
        let resting = ["paused", "retired"].contains(&life["stage"].as_str().unwrap_or(""));
        // (a step under way is said first: the person may ask for one whatever the setting, and the page is to say so)
        st.state = if self.running(&m.id) {
            "running"
        } else if !pack_on(&cfg) {
            "shut"
        } else if self.store.held(&m.id)? {
            "held"
        } else if mode == "off" || resting {
            "off"
        } else if b["known"] != true {
            // (how far behind is not known: no step is taken, and nothing is said to be level)
            "unknown"
        } else if b["commits"].as_i64().unwrap_or(0) == 0 {
            "level"
        } else if let Some(why) = self.stopped_why(&m.id, now) {
            st.why = why;
            "failed"
        } else if let Some((_, _, _, why)) = self
            .store
            .tried(&m.id)?
            .filter(|(rev, head, _, _)| b["rev"] == rev.as_str() && b["head"] == head.as_str())
        {
            st.why = why;
            "failed"
        } else if today >= per_day {
            "spent"
        } else if self.today_all(now)? >= pack_all_per_day(&cfg) {
            st.why = "all".to_string();
            "spent"
        } else {
            let made = head_at(&m.key);
            let (start, hour) = day_of(now);
            let run = self
                .runs
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .get(&m.id)
                .copied();
            let in_run = run.is_some_and(|d| d == start);
            if made + QUIET > now {
                st.next = made + QUIET;
                "waiting"
            } else if mode == "daily" && now < hour {
                st.next = hour;
                "waiting"
            } else if mode == "daily"
                && !in_run
                && !self.store.events_of(&m.id, "auto", start)?.is_empty()
            {
                st.next = next_hour(now);
                "waiting"
            } else {
                "due"
            }
        };
        Ok(st)
    }

    /// One pass of the loop: every matter of kind `repo` that has a package and whose life is neither paused nor
    /// retired, in the matters' order; the first that is due gets one step. The seconds until the next pass.
    pub fn pass(&self) -> f64 {
        if let Err(e) = self.pass_once() {
            tracing::warn!("the package loop: {e}");
        }
        PASS
    }

    fn pass_once(&self) -> anyhow::Result<()> {
        let cfg = self.cfg.all();
        if !pack_on(&cfg) || pack_auto(&cfg) == "off" {
            return Ok(());
        }
        let have = self.store.matters()?;
        let now = self.now();
        for m in self.shown()? {
            if m.merged || m.kind != "repo" || !have.contains(&m.id) {
                continue;
            }
            // (asked as each project's turn comes, not once for the pass: one project's git may take a while, and the
            // person may switch packages off, or hold the next project, meanwhile. A project held is not looked at:
            // no git is asked for it)
            if !pack_on(&self.cfg.all()) {
                return Ok(());
            }
            if self.store.held(&m.id)? {
                continue;
            }
            let Some(kept) = self.store.get(&m.id)? else {
                continue;
            };
            let b = behind(&m.key, &kept.doc, now, false);
            let st = self.standing(&m, &b, now)?;
            if st.state != "due" {
                // (a daily run ends when there is nothing more to do today)
                if ["level", "spent", "failed"].contains(&st.state) {
                    self.runs
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .remove(&m.id);
                }
                continue;
            }
            // (`begins`: no run of today's was under way for the project before this step)
            let begins = st.mode == "daily" && {
                let (start, _) = day_of(now);
                self.runs
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .insert(m.id.clone(), start)
                    != Some(start)
            };
            if !self.begin(&m.id) {
                continue;
            }
            let got = {
                let _under = Under(self, &m.id);
                step(self, &m, self.model.as_ref(), now, false)
            };
            // (a step whose package was changed meanwhile does not end it: the package may still be behind. One that
            // stood did nothing: the run it would have begun is not under way. A run that had already taken a step
            // today is not ended by one that stood: it goes on when the project is followed again)
            let ends = match &got {
                Ok(Stepped::Failed(_)) | Ok(Stepped::Level) | Err(_) => true,
                Ok(Stepped::Stood) => begins,
                _ => false,
            };
            if ends {
                self.runs
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .remove(&m.id);
            }
            if let Err(e) = &got {
                self.stop(&m.id, now, e);
            }
            got?;
            return Ok(());
        }
        Ok(())
    }

    /// A step for M now, as the person asked, on a thread of its own: Err with the sentence that says why not (no
    /// package, not a repository, nothing behind, one under way already).
    pub fn update(&self, m: &Shown) -> anyhow::Result<Result<(), String>> {
        if m.kind != "repo" {
            return Ok(Err(tx(
                "这件事不是一个代码仓库",
                "This matter is not a repository",
            )
            .to_string()));
        }
        let Some(kept) = self.store.get(&m.id)? else {
            return Ok(Err(tx(
                "这件事还没有档案",
                "This matter has no package yet",
            )
            .to_string()));
        };
        if !pack_on(&self.cfg.all()) {
            return Ok(Err(tx(
                "项目档案已经整个关掉：先在总览页打开",
                "Packages are switched off: switch them on in the overview first",
            )
            .to_string()));
        }
        if self.store.held(&m.id)? {
            return Ok(Err(tx(
                "这个项目暂停了分析和跟踪：先恢复",
                "This project is held: follow it again first",
            )
            .to_string()));
        }
        let now = self.now();
        let b = behind(&m.key, &kept.doc, now, true);
        if b["known"] != true || b["commits"].as_i64().unwrap_or(0) == 0 {
            return Ok(Err(tx(
                "档案已经是最新的（或者看不出落后多少）",
                "The package is up to date (or how far behind it is cannot be told)",
            )
            .to_string()));
        }
        if !self.begin(&m.id) {
            return Ok(Err(tx(
                "这件事的档案正在更新",
                "This package is being updated already",
            )
            .to_string()));
        }
        // (the person's word lets go of a hold the loop keeps, and tries)
        self.stopped
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&m.id);
        let (me, one) = (self.clone(), m.clone());
        let spawned = std::thread::Builder::new()
            .name("pack-update".into())
            .spawn(move || {
                let _under = Under(&me, &one.id);
                let now = me.now();
                if let Err(e) = step(&me, &one, me.model.as_ref(), now, true) {
                    tracing::warn!("the package of {}: {e}", one.id);
                    me.stop(&one.id, now, &e);
                }
            });
        if let Err(e) = spawned {
            self.end(&m.id);
            return Err(e.into());
        }
        Ok(Ok(()))
    }
}
