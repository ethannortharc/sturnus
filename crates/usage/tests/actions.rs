//! The table of the deck's actions the usage plugin counts by (`names::ACTIONS`) held whole: every action of the deck
//! and every posted route has its row, and every `do` the page's own scripts send to an action is on it as
//! `action/do`, with nothing on it that no script sends. A `do` not on the table is counted as `action/other`, so a
//! word the page sends and the table lacks would never be seen; and a word on it that the page never sends is one a
//! caller could choose.
//!
//! **How the scripts' words are found.** The scripts are `web/app.js`, `agents.js`, `rules.js`, `desk.js`, `kept.js`,
//! `files.js`, `over.js`, `material.js`, `pack.js`, `plug.js`. Every `do:` key in their code (outside strings and comments) is read, and must be read: one
//! the test cannot read fails it, naming the place, so that a new way of sending cannot slip by. The action is the
//! call it is written in, the innermost one of the page's senders around it (`SENDERS`: `api`, `post`, `kDo` take the
//! action as their first argument; `dkAct`, `flAct`, `flSend` send to `matter`; `pkAct`, `pkSend`, `ovAct` to `pack`;
//! `dkNoteDo` to `know`, `mtDo` to `material`, `rlFile` to `rules`), else the first sender called after it on the same line (an object put together before it is
//! sent). The words of the `do:` (and of an action given as an argument) are read from these forms, and from no other:
//!
//! - a word in quotes: `do: 'add'`;
//! - a choice: `do: cond ? A : B`, the words of A and of B (each of these forms again); where the choice tests a name
//!   against a word and a branch is that name (`what === 'unarchive' ? 'archive' : what`), the name is not that word
//!   there;
//! - an attribute of the element clicked: `do: el.dataset.kdo`, every value the script writes for `data-kdo="…"`
//!   (a value that is itself a choice, `data-kdo="${k.archived ? 'unarchive' : 'archive'}"`, read as one);
//! - a name: `do: what`, what it was set to last before, in the lines above (`what = el.dataset.kdo`).
//!
//! A key written `'do':` or `"do":`, or a `do` set on an object afterwards (`.do =`), is a form the test does not read:
//! the scripts have none, and the test fails if one comes. A posted route (`api::POST`, `/api/access`) is counted by
//! its name alone, whatever its body says: the words sent to it are passed over.

use std::collections::{BTreeMap, BTreeSet};

use sturnus_deck::api;
use sturnus_deck::web::table::a_counted_word;
use sturnus_usage::names;

const SCRIPTS: [&str; 12] = [
    "app.js",
    "agents.js",
    "rules.js",
    "desk.js",
    "place.js",
    "kept.js",
    "project.js",
    "files.js",
    "material.js",
    "over.js",
    "pack.js",
    "plug.js",
];

/// The page's functions that send an action, and the action each sends to (None: the call's first argument).
const SENDERS: &[(&str, Option<&str>)] = &[
    ("api", None),
    ("post", None),
    ("kDo", None),
    ("dkAct", Some("matter")),
    ("flAct", Some("matter")),
    ("flSend", Some("matter")),
    ("pkAct", Some("pack")),
    ("pkSend", Some("pack")),
    ("ovAct", Some("pack")),
    ("dkNoteDo", Some("know")),
    ("mtDo", Some("material")),
    ("agDo", None),
    ("rlDo", None),
    ("rlFile", Some("rules")),
];

fn script(name: &str) -> String {
    std::fs::read_to_string(format!("{}/../../web/{name}", env!("CARGO_MANIFEST_DIR")))
        .unwrap_or_else(|e| panic!("web/{name}: {e}"))
}

fn ident_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'$'
}

/// What a line holds, byte by byte, read from its beginning as code: for each byte, whether it is code (not in a
/// string, a template or a comment), and the brackets open before it in code ((the byte, where)).
struct Lexed {
    code: Vec<bool>,
    open: Vec<Vec<(u8, usize)>>,
}

fn lex(line: &str) -> Lexed {
    #[derive(Clone, Copy, PartialEq)]
    enum In {
        Code,
        Quote(u8),
        Template,
    }
    let b = line.as_bytes();
    let mut code = vec![false; b.len()];
    let mut open: Vec<Vec<(u8, usize)>> = vec![vec![]; b.len() + 1];
    let mut stack: Vec<(u8, usize)> = vec![];
    // (where a template's `${` was opened: back to the template at its `}`)
    let mut modes: Vec<In> = vec![In::Code];
    let mut i = 0;
    while i < b.len() {
        let mode = *modes.last().unwrap();
        open[i] = stack.clone();
        match mode {
            In::Code => {
                code[i] = true;
                match b[i] {
                    b'/' if b.get(i + 1) == Some(&b'/') => {
                        for c in code.iter_mut().skip(i) {
                            *c = false;
                        }
                        break;
                    }
                    q @ (b'\'' | b'"') => {
                        code[i] = false;
                        modes.push(In::Quote(q));
                    }
                    b'`' => {
                        code[i] = false;
                        modes.push(In::Template);
                    }
                    o @ (b'(' | b'[' | b'{') => stack.push((o, i)),
                    b')' | b']' | b'}' => {
                        if b[i] == b'}' && stack.last().is_some_and(|s| s.0 == b'$') {
                            stack.pop();
                            modes.pop();
                            code[i] = false;
                        } else {
                            stack.pop();
                        }
                    }
                    _ => {}
                }
            }
            In::Quote(q) => {
                if b[i] == b'\\' {
                    i += 1;
                } else if b[i] == q {
                    modes.pop();
                }
            }
            In::Template => {
                if b[i] == b'\\' {
                    i += 1;
                } else if b[i] == b'`' {
                    modes.pop();
                } else if b[i] == b'$' && b.get(i + 1) == Some(&b'{') {
                    stack.push((b'$', i));
                    modes.push(In::Code);
                    i += 1;
                }
            }
        }
        i += 1;
    }
    if b.len() < open.len() {
        open[b.len()] = stack;
    }
    Lexed { code, open }
}

/// The expression of TEXT from its start up to the first `,` `;` `}` `)` or `]` outside brackets and strings.
fn expression(text: &str) -> &str {
    let l = lex(text);
    let b = text.as_bytes();
    let mut depth = 0i32;
    for i in 0..b.len() {
        if !l.code[i] {
            continue;
        }
        match b[i] {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' if depth == 0 => return &text[..i],
            b')' | b']' | b'}' => depth -= 1,
            b',' | b';' if depth == 0 => return &text[..i],
            _ => {}
        }
    }
    text
}

/// A choice `C ? A : B` of TEXT at its top level: (C, A, B).
fn choice(text: &str) -> Option<(&str, &str, &str)> {
    let l = lex(text);
    let b = text.as_bytes();
    let mut depth = 0i32;
    let mut q = None;
    let mut nested = 0;
    for i in 0..b.len() {
        if !l.code[i] {
            continue;
        }
        match b[i] {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth -= 1,
            b'?' if depth == 0 => {
                // (not `?.` nor `??`)
                if b.get(i + 1).is_some_and(|c| *c == b'.' || *c == b'?')
                    || (i > 0 && b[i - 1] == b'?')
                {
                    continue;
                }
                if q.is_none() {
                    q = Some(i);
                } else {
                    nested += 1;
                }
            }
            b':' if depth == 0 && q.is_some() => {
                if nested == 0 {
                    let q = q.unwrap();
                    return Some((&text[..q], &text[q + 1..i], &text[i + 1..]));
                }
                nested -= 1;
            }
            _ => {}
        }
    }
    None
}

/// The words EXPR can be, read as the module's comment says, in the script SRC (whose lines are LINES) at the line AT.
fn words(
    expr: &str,
    src: &str,
    lines: &[&str],
    at: usize,
    depth: u32,
) -> Result<BTreeSet<String>, String> {
    let e = expr.trim();
    if depth > 6 {
        return Err(format!("read too deep: {e}"));
    }
    if let Some((c, a, b)) = choice(e) {
        // (a choice that tests a name against a word: in the branch where the name is not that word, it is not)
        let tested = ["===", "!=="].iter().find_map(|op| {
            let (name, word) = c.split_once(op)?;
            let (name, word) = (name.trim(), word.trim());
            let word = word.strip_prefix('\'')?.strip_suffix('\'')?;
            (name.bytes().all(ident_byte) && !name.is_empty()).then_some((name, word, *op == "==="))
        });
        let mut w = BTreeSet::new();
        for (branch, first) in [(a, true), (b, false)] {
            let mut got = words(branch, src, lines, at, depth + 1)?;
            if let Some((name, word, eq)) = tested
                && branch.trim() == name
            {
                if eq == first {
                    got.retain(|x| x == word);
                } else {
                    got.remove(word);
                }
            }
            w.extend(got);
        }
        return Ok(w);
    }
    if e.len() >= 2
        && e.starts_with('(')
        && e.ends_with(')')
        && expression(&e[1..]).len() == e.len() - 2
    {
        return words(&e[1..e.len() - 1], src, lines, at, depth + 1);
    }
    for q in ['\'', '"', '`'] {
        if e.len() >= 2 && e.starts_with(q) && e.ends_with(q) {
            let inner = &e[1..e.len() - 1];
            if inner.contains(q) || inner.contains("${") || inner.contains('\\') {
                return Err(format!("not one word: {e}"));
            }
            return Ok(BTreeSet::from([inner.to_string()]));
        }
    }
    if let Some((_, key)) = e.split_once(".dataset.")
        && !key.is_empty()
        && key.bytes().all(|c| c.is_ascii_alphanumeric())
        && e[..e.len() - key.len() - ".dataset.".len()]
            .bytes()
            .all(ident_byte)
    {
        let mut attr = String::from("data-");
        for c in key.chars() {
            if c.is_ascii_uppercase() {
                attr.push('-');
                attr.push(c.to_ascii_lowercase());
            } else {
                attr.push(c);
            }
        }
        let mut out = BTreeSet::new();
        for q in ['"', '\''] {
            let pat = format!("{attr}={q}");
            for (i, _) in src.match_indices(&pat) {
                // (an attribute of its own, not the end of a longer one)
                if i > 0
                    && (src.as_bytes()[i - 1].is_ascii_alphanumeric()
                        || src.as_bytes()[i - 1] == b'-')
                {
                    continue;
                }
                let rest = &src[i + pat.len()..];
                let v = if let Some(inner) = rest.strip_prefix("${") {
                    let x = expression(inner);
                    if !inner[x.len()..].starts_with('}') || !inner[x.len() + 1..].starts_with(q) {
                        return Err(format!(
                            "{attr}: a value the test does not read: {}",
                            &rest[..rest.len().min(60)]
                        ));
                    }
                    words(x, src, lines, at, depth + 1)?
                } else {
                    let end = rest.find(q).ok_or(format!("{attr}: no end"))?;
                    let v = &rest[..end];
                    if v.contains("${") {
                        return Err(format!("{attr}: a value the test does not read: {v}"));
                    }
                    BTreeSet::from([v.to_string()])
                };
                out.extend(v);
            }
        }
        return if out.is_empty() {
            Err(format!("{attr}: no value of it is written in the script"))
        } else {
            Ok(out)
        };
    }
    if !e.is_empty() && e.bytes().all(ident_byte) && !e.as_bytes()[0].is_ascii_digit() {
        // (a name: what it was set to last before, on this line before it or on the lines above)
        for k in (at.saturating_sub(40)..=at).rev() {
            let line = lines[k];
            let mut found = None;
            for (i, _) in line.match_indices(e) {
                let after = &line[i + e.len()..];
                let before_ok =
                    i == 0 || !ident_byte(line.as_bytes()[i - 1]) && line.as_bytes()[i - 1] != b'.';
                let t = after.trim_start();
                if before_ok && t.starts_with('=') && !t.starts_with("==") && !t.starts_with("=>") {
                    found = Some(&t[1..]);
                }
            }
            if let Some(rhs) = found {
                return words(expression(rhs), src, lines, at, depth + 1);
            }
        }
        return Err(format!("{e}: not set in the lines before"));
    }
    Err(format!("a form the test does not read: {e}"))
}

/// (the action, the `do`) → where each is sent from.
type Sent = BTreeMap<(String, String), Vec<String>>;

/// What the scripts send: (the action, the `do`) → where each is sent from. Errors: each `do:` the test could not read.
fn sent() -> (Sent, Vec<String>) {
    let mut out: BTreeMap<(String, String), Vec<String>> = BTreeMap::new();
    let mut unread = vec![];
    for name in SCRIPTS {
        let src = script(name);
        let lines: Vec<&str> = src.lines().collect();
        for (n, line) in lines.iter().enumerate() {
            let place = format!("web/{name}:{}", n + 1);
            let l = lex(line);
            let b = line.as_bytes();
            for (i, _) in line.match_indices("do") {
                if !l.code[i] || (i > 0 && (ident_byte(b[i - 1]) || b[i - 1] == b'.')) {
                    continue;
                }
                let after = &line[i + 2..];
                if ident_byte(*after.as_bytes().first().unwrap_or(&b' ')) {
                    continue;
                }
                if !after.trim_start().starts_with(':') || after.trim_start().starts_with("::") {
                    continue;
                }
                // (the call it is sent by)
                let mut sender: Option<(String, usize)> = None;
                for (o, at) in l.open[i].iter().rev() {
                    if *o != b'(' {
                        continue;
                    }
                    let head = line[..*at].trim_end();
                    let start = head
                        .bytes()
                        .rposition(|c| !ident_byte(c))
                        .map_or(0, |p| p + 1);
                    let id = &head[start..];
                    if SENDERS.iter().any(|s| s.0 == id) {
                        sender = Some((id.to_string(), *at));
                        break;
                    }
                }
                if sender.is_none() {
                    for s in SENDERS {
                        let pat = format!("{}(", s.0);
                        for (j, _) in line[i..].match_indices(&pat) {
                            let j = i + j;
                            if l.code[j] && (j == 0 || !ident_byte(b[j - 1]) && b[j - 1] != b'.') {
                                if sender.as_ref().is_none_or(|x| j + s.0.len() < x.1) {
                                    sender = Some((s.0.to_string(), j + s.0.len()));
                                }
                                break;
                            }
                        }
                    }
                }
                let Some((who, paren)) = sender else {
                    unread.push(format!(
                        "{place}: a `do:` sent by none of the page's senders"
                    ));
                    continue;
                };
                let whats = match SENDERS.iter().find(|s| s.0 == who).unwrap().1 {
                    Some(w) => Ok(BTreeSet::from([w.to_string()])),
                    None => words(expression(&line[paren + 1..]), &src, &lines, n, 0),
                };
                let dos = words(
                    expression(after.trim_start()[1..].trim_start()),
                    &src,
                    &lines,
                    n,
                    0,
                );
                match (whats, dos) {
                    (Ok(whats), Ok(dos)) => {
                        for w in &whats {
                            for d in &dos {
                                out.entry((w.clone(), d.clone()))
                                    .or_default()
                                    .push(place.clone());
                            }
                        }
                    }
                    (Err(e), _) | (_, Err(e)) => unread.push(format!("{place}: {e}")),
                }
            }
            for bad in ["'do'", "\"do\"", ".do"] {
                for (i, _) in line.match_indices(bad) {
                    let after = line[i + bad.len()..].trim_start();
                    let set = if bad == ".do" {
                        // (`x.do = …`, `x.do ||= …`: set afterwards; `x.do === …` only looks)
                        l.code[i]
                            && !ident_byte(*line.as_bytes().get(i + 3).unwrap_or(&b' '))
                            && (after.starts_with('=')
                                && !after.starts_with("==")
                                && !after.starts_with("=>")
                                || after.starts_with("||=")
                                || after.starts_with("??="))
                    } else {
                        // (a key in quotes, in an object or between brackets)
                        after.starts_with(':') && (i == 0 || l.code[i - 1])
                            || line[..i].ends_with('[') && after.starts_with(']')
                    };
                    if set {
                        unread.push(format!(
                            "{place}: `{bad}` set so is a form the test does not read"
                        ));
                    }
                }
            }
        }
    }
    (out, unread)
}

/// The words the deck counts an action by: its actions (`api::ACTIONS`) and the word after `/api/` of each posted
/// route (`api::POST`), by the deck's own `posted_name`.
fn deck_actions() -> (BTreeSet<String>, BTreeSet<String>) {
    let actions = api::ACTIONS.iter().map(|a| a.0.to_string()).collect();
    let posted = api::POST
        .iter()
        .map(|p| {
            p.path
                .strip_prefix("/api/")
                .and_then(|r| r.split('/').next())
                .unwrap_or("")
                .to_string()
        })
        .collect();
    (actions, posted)
}

#[test]
fn every_do_the_page_sends_is_on_the_table_of_actions_and_nothing_else_is() {
    let (sent, unread) = sent();
    assert!(
        unread.is_empty(),
        "do: the test could not read:\n{}",
        unread.join("\n")
    );
    let (actions, posted) = deck_actions();
    let table: BTreeSet<&str> = names::ACTIONS.iter().map(|a| a.0).collect();
    if std::env::var_os("USAGE_TABLE_PRINT").is_some() {
        for ((w, d), at) in &sent {
            println!("{w}/{d}  {}", at.join(" "));
        }
    }
    // (every `do` the page sends to an action of the deck: on the table as the pair)
    let mut missing = vec![];
    for ((w, d), at) in &sent {
        assert!(
            actions.contains(w) || posted.contains(w),
            "{w} (sent from {}) is no action of the deck",
            at.join(", ")
        );
        if posted.contains(w) {
            continue;
        }
        assert!(
            a_counted_word(d),
            "{w}/{d} (sent from {}) is no counted word",
            at.join(", ")
        );
        if !table.contains(format!("{w}/{d}").as_str()) {
            missing.push(format!("{w}/{d} (sent from {})", at.join(", ")));
        }
    }
    assert!(
        missing.is_empty(),
        "not on names::ACTIONS:\n{}",
        missing.join("\n")
    );
    // (every action and posted route of the deck: its row, by its bare name)
    for a in actions.iter().chain(&posted) {
        assert!(
            table.contains(a.as_str()),
            "{a} has no row in names::ACTIONS"
        );
    }
    // (and nothing else: a bare row is an action of the deck, a pair one the page sends; every row's name a counted one
    // and in both languages, and none twice)
    let mut seen = BTreeSet::new();
    for (n, zh, en) in names::ACTIONS {
        assert!(seen.insert(*n), "{n} twice in names::ACTIONS");
        assert!(!zh.is_empty() && !en.is_empty(), "{n}");
        match n.split_once('/') {
            None => assert!(
                actions.contains(*n) || posted.contains(*n),
                "{n} is no action of the deck"
            ),
            Some((w, d)) => {
                assert!(a_counted_word(w) && a_counted_word(d), "{n}");
                assert!(
                    sent.contains_key(&(w.to_string(), d.to_string())),
                    "{n} is on names::ACTIONS, and no script of the page sends it"
                );
            }
        }
    }
}

/// The reading itself, on lines made for it: each form the module's comment names is read, and one it does not name
/// fails, so that the test above cannot pass by reading nothing.
#[test]
fn the_forms_are_read_and_another_is_not() {
    let src = "const b = el.dataset.zqKind;\n<b data-zq-kind=\"one\"></b><b data-zq-kind=\"${x ? 'two' : 'three'}\"></b>\n";
    let lines: Vec<&str> = src.lines().collect();
    let w = |e: &str| words(e, src, &lines, 1, 0).map(|s| s.into_iter().collect::<Vec<_>>());
    assert_eq!(w("'add'").unwrap(), ["add"]);
    assert_eq!(
        w("x === 'no' ? 'a' : y ? \"b\" : 'c'").unwrap(),
        ["a", "b", "c"]
    );
    assert_eq!(w("b === 'two' ? 'x' : b").unwrap(), ["one", "three", "x"]);
    assert_eq!(w("el.dataset.zqKind").unwrap(), ["one", "three", "two"]);
    assert_eq!(w("b").unwrap(), ["one", "three", "two"]);
    assert!(w("f(x)").is_err() && w("`a${b}`").is_err() && w("nothing_set").is_err());
    assert_eq!(expression("'a', b: 1 }"), "'a'");
    assert_eq!(expression("x ? f(1, 2) : 'b' }"), "x ? f(1, 2) : 'b' ");
    let (sent, unread) = sent();
    assert!(
        sent.len() > 60 && unread.is_empty(),
        "{} read, {unread:?}",
        sent.len()
    );
    // (a `do:` in a comment or a string is no `do:`)
    let l = lex("x = 'do: a'; // do: b");
    assert!(!l.code[5] && !l.code[16]);
}

/// The senders are what the test takes them for: each that sends to one action calls `api` with it (or another sender
/// of it), and each that takes the action as its first argument passes it on to `api`, which posts to `/api/<what>`.
#[test]
fn each_sender_sends_where_the_test_says() {
    let all: Vec<(String, Vec<String>)> = SCRIPTS
        .iter()
        .map(|n| (n.to_string(), script(n).lines().map(String::from).collect()))
        .collect();
    for (name, to) in SENDERS {
        let def = all.iter().find_map(|(file, lines)| {
            let at = lines.iter().position(|l| {
                l.contains(&format!("function {name}(")) || l.contains(&format!("const {name} = "))
            })?;
            Some((
                file.clone(),
                lines[at..(at + 25).min(lines.len())].join("\n"),
            ))
        });
        let (file, body) =
            def.unwrap_or_else(|| panic!("{name} is defined in none of the scripts"));
        // (with how long the answer is waited for, or without)
        let calls = |what: String| {
            [")", ", "]
                .iter()
                .any(|e| body.contains(&(what.clone() + e)))
        };
        let ok = match to {
            Some(a) => {
                // (by `api` or another that takes the action, or by one that sends there itself)
                SENDERS.iter().any(|(o, t)| match t {
                    None => calls(format!("{o}('{a}', body")),
                    Some(t) => o != name && t == a && body.contains(&format!("{o}(body")),
                })
            }
            None if *name == "api" => body.contains("fetch('/api/' + what"),
            None => calls("api(what, body".into()),
        };
        assert!(
            ok,
            "{name} (web/{file}) does not send where the test says: {to:?}"
        );
    }
}

/// The `do` words the usage plugin declares its own action takes (`routes::DOS`, its `Builtin::dos`) are those its
/// action dispatches (`Usage::act`, the arms of its `match`).
#[test]
fn the_plugin_s_own_dos_are_those_its_action_dispatches() {
    let src = include_str!("../src/routes.rs");
    let lines: Vec<&str> = src.lines().collect();
    let at = lines
        .iter()
        .position(|l| l.starts_with("    pub fn act("))
        .expect("act");
    let m = (at..lines.len())
        .find(|i| lines[*i].trim_start().starts_with("match ") && lines[*i].ends_with('{'))
        .expect("its match");
    let indent = " ".repeat(lines[m].len() - lines[m].trim_start().len() + 4);
    let mut arms = BTreeSet::new();
    for l in &lines[m + 1..] {
        let Some(arm) = l.strip_prefix(&indent) else {
            continue;
        };
        if arm.starts_with("_ =>") {
            break;
        }
        if let Some(rest) = arm.strip_prefix('"') {
            arms.insert(rest.split('"').next().unwrap().to_string());
        }
    }
    let declared: BTreeSet<String> = sturnus_usage::routes::DOS
        .iter()
        .map(|d| d.to_string())
        .collect();
    assert_eq!(declared, arms);
    assert_eq!(sturnus_usage::builtin().dos, sturnus_usage::routes::DOS);
}
