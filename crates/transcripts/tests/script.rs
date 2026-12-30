//! What the reader of scripts says of a script, held against the language itself: scripts made up of its own forms are
//! run by node (`scripts.js`) with a tool that notes what it was called with, in surroundings where a question is
//! answered this way and that. Each command the reader says was run, was, in every one of them; and one that it says
//! was the only one, was.
//!
//! `SCRIPT_LINES=20000 SCRIPT_SEED=7` runs more scripts, and others.

mod dice;

use std::collections::BTreeSet;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use dice::{Dice, number};
use sturnus_transcripts::calls;
use sturnus_transcripts::shell::Did;

/// Where a piece of script stands.
#[derive(Clone, Copy)]
struct Place {
    /// how deep what is made may go
    deep: usize,
    /// what a `break` may leave, and a `continue`; where `await` may stand
    breaks: bool,
    looped: bool,
    waits: bool,
}

impl Place {
    fn within(self) -> Place {
        Place {
            deep: self.deep.saturating_sub(1),
            ..self
        }
    }

    fn function(self, waits: bool) -> Place {
        Place {
            breaks: false,
            looped: false,
            waits,
            ..self.within()
        }
    }
}

/// The tool called with a command of its own.
fn made(d: &mut Dice) -> String {
    d.1 += 1;
    let at = format!("sh /b/c{}.sh", d.1);
    let given = match d.roll(9) {
        0 => format!("{{cmd:`{at}`}}"),
        1 => format!("{{workdir:'/w', cmd:'{at}'}}"),
        2 => format!("{{cmd:String.raw`{at}`, yield_time_ms:1000}}"),
        3 => format!("{{\"cmd\":\"{at}\"}}"),
        4 => format!("{{...{{a:1}}, cmd:\"{at}\"}}"),
        5 => format!("{{\n  cmd: \"{at}\", // {{ (\n  n: 5 / 2,\n}}"),
        6 => format!("{{cmd:\"{at} \" + id('x')}}"),
        _ => format!("{{cmd:\"{at}\"}}"),
    };
    format!("tools.exec_command({given})")
}

/// An expression, in which calls may stand.
fn one(d: &mut Dice, p: Place) -> String {
    if p.deep == 0 {
        return match d.roll(8) {
            0 => "1".into(),
            1 => "'tools.exec_command({cmd:\"sh /b/no.sh\"})'".into(),
            2 => "/[/'\"`{(]/g.test('a')".into(),
            3 => d
                .of(&["x", "y", "l.length", "-1", "4 / 2 / 1", "null"])
                .into(),
            _ if p.waits && d.roll(2) == 0 => format!("await {}", made(d)),
            _ => made(d),
        };
    }
    let p = p.within();
    match d.roll(34) {
        0 => format!("text({})", one(d, p)),
        1 => format!("({})", one(d, p)),
        2 => format!("{} && {}", low(d, p), low(d, p)),
        3 => format!("{} || {}", low(d, p), low(d, p)),
        4 => format!("{} ?? {}", low(d, p), low(d, p)),
        5 => format!(
            "{} ? {} : {}",
            d.of(&["x", "y", "l.length > 1"]),
            one(d, p),
            one(d, p)
        ),
        6 => format!("y ? {{a: {}}} : {}", one(d, p), one(d, p)),
        7 => format!("o?.go({})", one(d, p)),
        8 => format!("(o?.a, {})", one(d, p)),
        9 => format!("[{}, {}]", one(d, p), one(d, p)),
        10 => format!(
            "[...[{}], 1].map((v) => {})",
            one(d, p),
            one(d, p.function(false))
        ),
        11 => format!("id({{a: {}, 'b': 1, [id('c')]: {}}})", one(d, p), one(d, p)),
        12 => format!(
            "id({{async go() {{ {} }}, get x() {{ {} }}, b: {}}})",
            many(d, p.function(true)),
            many(d, p.function(false)),
            one(d, p)
        ),
        13 => format!("`a ${{{}}} b ${{`${{{}}}`}}`", one(d, p), one(d, p)),
        14 => format!("(v) => {}", low(d, p.function(false))),
        15 => format!("async v => {{ {} }}", many(d, p.function(true))),
        16 => format!("(a = {}) => a", one(d, p.function(false))),
        17 => format!("({}, {})", one(d, p), one(d, p)),
        18 => format!("!({})", one(d, p)),
        19 => format!("typeof ({})", one(d, p)),
        20 => format!("(() => {})()", low(d, p.function(false))),
        21 => format!("(async () => {{ {} }})()", many(d, p.function(true))),
        22 => format!("function (a = 1) {{ {} }}", many(d, p.function(false))),
        23 => format!("Promise.all([{}, {}])", one(d, p), one(d, p)),
        24 => format!("[{}].length / 2 / {}", one(d, p), "id(1)"),
        25 => format!(
            "class {{ a = {}; go() {{ {} }} }}",
            one(d, p.function(false)),
            many(d, p.function(false))
        ),
        26 => format!("x in {{a: {}}}", one(d, p)),
        27 => format!("id(\n  {}\n  ,\n  {}\n)", one(d, p), one(d, p)),
        28 if p.waits => format!("(await {}).output", made(d)),
        29 if p.waits => format!("await {}", low(d, p)),
        _ => made(d),
    }
}

/// The same, so written that it may stand beside a sign.
fn low(d: &mut Dice, p: Place) -> String {
    format!("({})", one(d, p))
}

/// A statement that may stand alone behind an `if (…)`.
fn alone(d: &mut Dice, p: Place) -> String {
    match d.roll(12) {
        0 => format!("return {};", one(d, p.within())),
        1 => "return;".into(),
        2 => "throw new Error('no');".into(),
        3 => "exit();".into(),
        4 if p.breaks => "break;".into(),
        5 if p.looped => "continue;".into(),
        6 | 7 => format!("{{ {} }}", many(d, p.within())),
        8 => ";".into(),
        _ => format!("id({});", one(d, p.within())),
    }
}

fn statement(d: &mut Dice, p: Place) -> String {
    let end = d.of(&[";", "\n", "\n", " // (\n", "; /* ' */ "]);
    if p.deep == 0 {
        return format!("{}{end}", first(one(d, p)));
    }
    let k = p.within();
    let round = Place {
        breaks: true,
        looped: true,
        ..k
    };
    let switch = Place { breaks: true, ..k };
    d.1 += 1;
    let n = d.1;
    match d.roll(34) {
        0 => format!("if ({}) {}", one(d, k), alone(d, k)),
        1 => format!("if ({}) {} else {}", one(d, k), alone(d, k), alone(d, k)),
        2 => format!(
            "if (x) {{ {} }} else if (y) {{ {} }}\nelse {}",
            many(d, k),
            many(d, k),
            alone(d, k)
        ),
        3 => format!("for (const i of l) {}", alone(d, round)),
        4 => format!("for (const i of l) {{ {} }}", many(d, round)),
        5 => format!(
            "for (let i = ({}, 0); i < 1; i += ({}, 1)) {}",
            one(d, k),
            one(d, k),
            alone(d, round)
        ),
        6 => format!("let n{n} = 0; while (n{n}++ < 2) {}", alone(d, round)),
        7 => format!(
            "let n{n} = 0; do {{ {} }} while (n{n}++ < 1){end}",
            many(d, round)
        ),
        8 => format!("let n{n} = 0\ndo {} while (n{n}++ < 1);", alone(d, round)),
        9 => format!(
            "switch ({}) {{ case true: {} break; case 'a': {{ {} }} default: {} }}",
            one(d, k),
            many(d, switch),
            many(d, switch),
            many(d, switch)
        ),
        10 => format!("try {{ {} }} catch {{ {} }}", many(d, k), many(d, k)),
        11 => format!(
            "try {{ {} }} catch (e) {{ {} }} finally {{ {} }}",
            many(d, k),
            many(d, k),
            many(d, k)
        ),
        12 => format!("{{ {} }}", many(d, k)),
        13 => format!(
            "on{n}: {{ {} if (x) break on{n}; {} }}",
            many(d, k),
            many(d, k)
        ),
        14 => format!(
            "on{n}: for (const i of [1, 2]) {{ for (const j of [1]) {{ {} if (y) continue on{n} }} {} }}",
            many(d, round),
            many(d, round)
        ),
        15 => format!(
            "function f{n}(a = {}) {{ {} }}",
            one(d, k.function(false)),
            many(d, k.function(false))
        ),
        16 => format!(
            "async function f{n}() {{ {} }}\nid(f{n}());",
            many(d, k.function(true))
        ),
        17 => format!(
            "class C{n} {{ a = {}\n static async go(a) {{ {} }}\n #b = 1; }}",
            one(d, k.function(false)),
            many(d, k.function(true))
        ),
        18 => format!("const v{n} = {}{end}", one(d, k)),
        19 => format!("const [v{n}, w{n} = 1] = [{}, 2]{end}", one(d, k)),
        20 => format!("const {{a: v{n}, b = {}}} = {{a: 1, b: 2}}{end}", one(d, k))
            .replace(", b =", &format!(", b{n} =")),
        21 => format!("let v{n}\nv{n} = {}{end}", one(d, k)),
        22 => format!(
            "const go{n} = async (a, b) => {{ {} }}\nawait go{n}(1){end}",
            many(d, k.function(true))
        )
        .replace("await ", if p.waits { "await " } else { "" }),
        23 => alone(d, p),
        24 => "// tools.exec_command({cmd:'sh /b/no.sh'})\n".into(),
        25 => "/* tools.exec_command({cmd:'sh /b/no.sh'}) */ ".into(),
        _ => format!("{}{end}", first(one(d, k))),
    }
}

/// E at the beginning of a statement, where some of them would mean another thing, or belong to the line before.
fn first(e: String) -> String {
    let word = e.starts_with(|c: char| c.is_alphabetic());
    if word && !e.starts_with("function") && !e.starts_with("class") && !e.starts_with("async") {
        e
    } else {
        format!("id({e})")
    }
}

fn many(d: &mut Dice, p: Place) -> String {
    (0..1 + d.roll(3)).map(|_| statement(d, p)).collect()
}

#[test]
fn what_is_said_of_a_script_is_what_it_does() {
    if Command::new("node").arg("--version").output().is_err() {
        eprintln!("no node here: no script is run");
        return;
    }
    let mut dice = Dice(number("SCRIPT_SEED", 67), 0);
    let scripts: Vec<String> = (0..number("SCRIPT_LINES", 1500))
        .map(|_| {
            let p = Place {
                deep: 1 + dice.roll(4),
                breaks: false,
                looped: false,
                waits: true,
            };
            let mut s = many(&mut dice, p);
            s += "\n;tools.exec_command({cmd:'sh /b/last.sh'})";
            s
        })
        .collect();
    let mut p = Command::new("node")
        .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/scripts.js"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let given = serde_json::json!({ "scripts": scripts }).to_string();
    let mut to = p.stdin.take().unwrap();
    let hand = std::thread::spawn(move || to.write_all(given.as_bytes()));
    let out = p.wait_with_output().unwrap();
    hand.join().unwrap().unwrap();
    let out = String::from_utf8(out.stdout).unwrap();
    let out: Vec<&str> = out.lines().collect();
    assert_eq!(out.len(), scripts.len(), "node came to its end too soon");
    let (mut told, mut only, mut wrong) = (0, 0, Vec::new());
    // (it is the test's own fault if one is no script, or falls by itself)
    let mut bad: Vec<String> = scripts
        .iter()
        .zip(&out)
        .filter(|(_, l)| l.starts_with("{\"bad"))
        .map(|(s, l)| format!("{l}\n{s}"))
        .collect();
    bad.sort_by_key(String::len);
    assert!(
        bad.is_empty(),
        "{} are none:\n{}",
        bad.len(),
        bad[..bad.len().min(5)].join("\n\n")
    );
    for (s, line) in scripts.iter().zip(out) {
        let v: serde_json::Value = serde_json::from_str(line).unwrap();
        let made: Vec<Vec<&str>> = v["made"]
            .as_array()
            .unwrap()
            .iter()
            .map(|l| {
                let l = l.as_array().unwrap().iter();
                l.map(|c| c.as_str().unwrap().split(' ').nth(1).unwrap())
                    .collect()
            })
            .collect();
        let ran = calls::did("exec", s, "/h", false);
        let names = |r: &calls::Ran| -> Vec<String> {
            let did = r.lines.iter().flat_map(|l| &l.did);
            did.map(|d| match d {
                Did::Ran(p) | Did::Read(p) => p.clone(),
            })
            .collect()
        };
        let said = names(&ran);
        told += said.len();
        for n in &said {
            if let Some(k) = made.iter().position(|m| !m.contains(&&**n)) {
                wrong.push(format!("{s}\n  {n} was not called ({k})"));
            }
        }
        if ran.alone {
            only += 1;
            if made.iter().any(|m| m.len() != 1 || *m[0] != said[0]) {
                wrong.push(format!("{s}\n  {} was not the only one", said[0]));
            }
        }
        // (where nothing can have left it, the last of them is come to; and the reader knows)
        let may = ["return", "throw", "exit", "break", "continue"];
        if !may.iter().any(|w| s.contains(w)) && !said.iter().any(|n| n == "/b/last.sh") {
            wrong.push(format!("{s}\n  /b/last.sh is not said to have been called"));
        }
        // (the beginning of it says no more than all of it, but for a name that is cut)
        let at = dice.roll(s.chars().count());
        let begun: String = s.chars().take(at).collect();
        let whole: BTreeSet<&str> = made[0].iter().copied().collect();
        for n in names(&calls::did("exec", &begun, "/h", true)) {
            let is = |m: &[&str]| m.iter().any(|x| x.starts_with(&n));
            if !(made.iter().all(|m| is(m)) || whole.is_empty() || begun.contains("(a = ")) {
                wrong.push(format!("{begun}\n  {n} was not called (cut)"));
            }
        }
    }
    wrong.sort_by_key(String::len);
    assert!(
        wrong.is_empty(),
        "{} of {} scripts, the shortest:\n{}",
        wrong.len(),
        scripts.len(),
        wrong[..wrong.len().min(8)].join("\n\n")
    );
    eprintln!(
        "{} scripts: {told} said to have been called, {only} alone",
        scripts.len()
    );
    assert!(told > scripts.len() && only > 5, "{told} {only}");
}
