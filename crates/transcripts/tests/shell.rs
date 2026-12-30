//! What the reader of command lines says of a line, held against the shells themselves: lines made up of a shell's own
//! forms are run by bash (and zsh, where it is) with programs of the test's own that note that they ran and end as they
//! are told. What the reader says was run, was; whom it blames for a line's bad end, failed; and whom a line's good end
//! clears, ran and did well.
//!
//! `SHELL_LINES=5000 SHELL_SEED=7` runs more lines, and others; `SHELL_BITS=40000` more of the broken ones.

mod dice;

use std::collections::{BTreeMap, BTreeSet};
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};

use dice::{Dice, number};
use sturnus_transcripts::shell::{Did, did};

const FOLDERS: [&str; 2] = ["one", "two"];
const NAMES: [&str; 2] = ["a.sh", "b.sh"];

/// A command that starts one of the programs, or only speaks of it.
fn program(d: &mut Dice) -> String {
    let (folder, name) = (d.of(&FOLDERS), d.of(&NAMES));
    let at = match d.roll(18) {
        0 => format!("\"$BASE/{folder}/{name}\""),
        1 => format!("$D/{name}"),
        2 => format!("\"${{D}}/{name}\""),
        3 => format!("./{name}"),
        4 => format!("${{E:-$BASE/{folder}}}/{name}"),
        5 => format!("$BASE/{folder}/../{folder}/{name}"),
        6 => format!("$BASE/link/../{name}"),
        7 => format!("../{name}"),
        8 => format!("${{D:-$BASE/{folder}}}/{name}"),
        9 => format!("${{E{}$BASE/{folder}}}/{name}", d.of(&["-", "=", ":="])),
        10 => format!("${{1:-$BASE/{folder}}}/{name}"),
        11 => format!("$1/{name}"),
        _ => format!("$BASE/{folder}/{name}"),
    };
    match d.roll(32) {
        0 => format!("bash {at}"),
        1 => format!("sh {at} x"),
        2 => format!("env V=1 {at}"),
        3 => format!("D=$BASE/two {at}"),
        4 => format!("nohup {at}"),
        5 => format!("command {at}"),
        6 => format!("bash -n {at}"),
        7 => format!("command -v {at}"),
        8 => format!("echo {at}"),
        9 => format!("bash -c \"{}\"", at.replace('"', "")),
        10 => format!("bash -c '{}'", at.replace('"', "")),
        11 => format!("export D; bash -c '{}'", at.replace('"', "")),
        12 => format!("exec {at}"),
        13 => format!(". {at}"),
        14 => format!("test -x {at}"),
        15 => format!("eval \"{}\"", at.replace('"', "\\\"")),
        16 => format!("cat {at} <<'X'\n{at}\nX\n"),
        17 => format!("nice {at}"),
        18 => format!(
            "{at} {}",
            d.of(&["nope*", "$NOPE", "${D:?}", "~nope", "$((1/0))"])
        ),
        19 => format!("[[ -d $WHERE && -n $({at}) ]]"),
        20 => format!("[[ -d $WHERE || -n $({at}) ]]"),
        21 => format!("env -i RUN=$RUN bash -c '{}'", at.replace('"', "")),
        _ => at,
    }
}

/// Where a command writes to or reads from: what is there, what is not, and what is only sometimes.
fn aside(d: &mut Dice) -> &'static str {
    d.of(&[
        " > /dev/null",
        " > $BASE/one/out",
        " > $BASE/missing/out",
        " > $WHERE/out",
        " > $D/out",
        " > \"$1\"",
        " >> $BASE/link/../out",
        " >&2",
        " >&7",
        " < $BASE/one/a.sh",
        " < $WHERE/a.sh",
        " 3< $BASE/missing/x",
        " <<< x",
    ])
}

fn small(d: &mut Dice) -> String {
    let one = plain(d);
    match d.roll(8) {
        0 if !one.ends_with('\n') => one + aside(d),
        _ => one,
    }
}

fn plain(d: &mut Dice) -> String {
    match d.roll(56) {
        0 => "true".into(),
        1 => "false".into(),
        2 => "echo hi".into(),
        3 => "test -f missing".into(),
        4 => "[ -d / ]".into(),
        5 => "cd $BASE/one".into(),
        6 => "cd ../two".into(),
        7 => "cd \"$WHERE\"".into(),
        8 => "D=$BASE/one".into(),
        9 => "D=../two".into(),
        10 => "exit 1".into(),
        11 => "exit 0".into(),
        12 => "ls \"$WHERE\"".into(),
        13 => "set -e".into(),
        14 => "set -o pipefail".into(),
        15 => "unset E".into(),
        16 => "E=$D".into(),
        17 => "(( 1 > 2 ))".into(),
        18 => "[[ -n $E ]]".into(),
        19 => "set -- $BASE/one $BASE/two".into(),
        20 => "shift".into(),
        21 => "shift 3".into(),
        22 => "set -u".into(),
        23 => "set -C".into(),
        24 => d.of(&["set +e", "set +u"]).into(),
        25 => ". $BASE/set.sh".into(),
        26 => "cd $BASE/link".into(),
        27 => "cd ..".into(),
        28 => d
            .of(&["trap 'exit 3' EXIT", "trap - EXIT", "trap 'true' EXIT"])
            .into(),
        29 => d
            .of(&[
                "ls nope*",
                "echo ~nope",
                "x=(nope*)",
                "x=$((1/0))",
                ": ${E:?}",
            ])
            .into(),
        30 => d.of(&["unset D", "export D", "D=", "E="]).into(),
        31 => "eval \"D=$BASE/one; $E\"".into(),
        _ => program(d),
    }
}

fn list(d: &mut Dice, deep: usize) -> String {
    let n = 1 + d.roll(3);
    let all: Vec<String> = (0..n).map(|_| one(d, deep)).collect();
    all.join(d.of(&["; ", "\n"]))
}

/// A command, or several that hang together, at most DEEP within one another.
fn one(d: &mut Dice, deep: usize) -> String {
    if deep == 0 {
        return small(d);
    }
    let one = several(d, deep - 1);
    match d.roll(10) {
        0 if !one.ends_with('\n') => one + aside(d),
        _ => one,
    }
}

fn several(d: &mut Dice, k: usize) -> String {
    match d.roll(34) {
        0..=3 => format!("{} && {}", one(d, k), one(d, k)),
        4 | 5 => format!("{} || {}", one(d, k), one(d, k)),
        6 => format!("{} && {} || {}", one(d, k), small(d), small(d)),
        7 | 8 => format!("( {} )", list(d, k)),
        9 => format!("{{ {}; }}", list(d, k)),
        10 => format!(
            "if {}; then {}; else {}; fi",
            list(d, k),
            list(d, k),
            list(d, k)
        ),
        11 => format!("if {}; then {}; fi", one(d, k), list(d, k)),
        12 => format!("for i in x y; do {}; done", list(d, k)),
        13 => format!("for D in $BASE/one $BASE/two; do {}; done", list(d, k)),
        14 => format!("while {}; do {}; break; done", one(d, k), list(d, k)),
        15 => format!("until {}; do {}; break; done", one(d, k), list(d, k)),
        16 | 17 => format!("x=$( {})", list(d, k)),
        18 => format!("echo \"$( {})\"", list(d, k)),
        19 => format!("export y=`{}`", small(d).replace('`', "")),
        20 => format!("{} | cat", one(d, k)),
        // (who does not read what it is given may be the end of the one before it)
        21 => format!("{} | {{ cat; {}; }}", one(d, k), list(d, k)),
        22 => format!("! {}", small(d)),
        // (each function by a name of its own: one that is named again within itself may call itself for ever)
        23 => {
            let (name, l) = (d.name(), list(d, k));
            format!("{name}() {{ {l}; }}; {name}")
        }
        24 => {
            let (name, l) = (d.name(), list(d, k));
            let next = small(d);
            format!("{name}() {{ local D=$BASE/two; {l}; return $?; }}; {name}; {next}")
        }
        25 => format!("case $D in *one) {};; *) {};; esac", list(d, k), list(d, k)),
        26 => format!("{} & wait", small(d)),
        27 => format!(
            "for i in x y; do {} && {}; done",
            small(d),
            d.of(&["break", "continue"])
        ),
        28 => format!(
            "for i in x y; do for j in x y; do {}; {} 2; done; {}; done",
            small(d),
            d.of(&["break", "continue"]),
            small(d)
        ),
        29 => {
            let (name, l) = (d.name(), list(d, k));
            let (to, next) = (d.of(&["$BASE/one", "$BASE/two", "$D", "$E", ""]), small(d));
            format!("{name}() {{ {l}; }}; {name} {to} $BASE/two; {next}")
        }
        30 => {
            let (name, l) = (d.name(), list(d, k));
            let (to, next) = (d.of(&["$BASE/one", "$BASE/two", "$E"]), small(d));
            format!("{name}() {{ {l}; }}; D={to} {name}; {next}")
        }
        31 => {
            let (name, l) = (d.name(), list(d, k));
            format!("{name}() {{ local D; {l}; }}{}; {name}", aside(d))
        }
        _ => small(d),
    }
}

/// Which of the four programs end badly, a bit each: none, each alone, all.
const CODES: [usize; 6] = [0, 1, 2, 4, 8, 15];

type Ended = (Vec<(String, bool)>, bool, bool);

/// What came of LINE, run by SHELL in BASE with the programs ending as CODES say: those that ran, each with how it
/// ended; whether the line ended well; and whether it called what is not there. None where it does not come to an end.
fn run(shell: &str, base: &Path, at: &Path, line: &str, codes: usize) -> Option<Ended> {
    std::fs::create_dir_all(at).unwrap();
    let mut n = 0;
    for f in FOLDERS {
        for name in NAMES {
            let bad = codes >> n & 1;
            std::fs::write(at.join(format!("{f}-{name}")), format!("{bad}\n")).unwrap();
            n += 1;
        }
    }
    // (it is there, empty: after `set -C` zsh adds to none that is not)
    std::fs::write(at.join("ran"), "").unwrap();
    let quiet = if shell == "zsh" { "-fc" } else { "-c" };
    let mut child = Command::new(shell)
        .args([quiet, line])
        .current_dir(base.join("one"))
        .env_clear()
        .env("PATH", "/bin:/usr/bin")
        .env("HOME", base)
        .env("RUN", at)
        .env("BASE", base)
        .env("D", base.join("two"))
        .env("WHERE", base.join(["one", "missing"][codes % 2]))
        .env("QUIT", ["", "", "0", "", "3"].get(codes).unwrap_or(&""))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(std::fs::File::create(at.join("said")).unwrap())
        .process_group(0)
        .spawn()
        .unwrap();
    // (a line that does not come to an end is stopped, with all it started)
    let began = std::time::Instant::now();
    let end = loop {
        if let Some(end) = child.try_wait().unwrap() {
            break end;
        }
        if began.elapsed().as_secs() > 10 {
            unsafe { libc::kill(-(child.id() as i32), libc::SIGKILL) };
            let _ = child.wait();
            return None;
        }
        std::thread::sleep(std::time::Duration::from_micros(300));
    };
    // (what the line did not wait for may still be at it)
    if line.contains('&') {
        std::thread::sleep(std::time::Duration::from_millis(15));
    }
    let ran = std::fs::read_to_string(at.join("ran")).unwrap_or_default();
    let ran = ran
        .lines()
        .filter_map(|l| l.split_once(' '))
        .map(|(p, c)| (p.to_string(), c == "0"))
        .collect();
    let said = std::fs::read_to_string(at.join("said")).unwrap_or_default();
    // (a variable of a function is not handed on by zsh: `$D/a.sh` is `/a.sh` to what is started there. And the rest is
    // what fails by itself, whatever the programs do)
    let lost = [
        "command not found",
        " /a.sh",
        " /b.sh",
        "o such file or directory",
        "no matches found",
        "no such user or named directory",
        "not set",
        "unbound variable",
        "ivision by",
        "cannot overwrite",
        "file exists",
        "ad file descriptor",
        "is a directory",
        "Is a directory",
        "ermission denied",
        "ead-only file system",
        "ambiguous redirect",
    ];
    Some((ran, end.success(), lost.iter().any(|l| said.contains(l))))
}

#[test]
fn what_is_said_of_a_line_is_what_a_shell_does() {
    let tmp = tempfile::tempdir().unwrap();
    let base = std::fs::canonicalize(tmp.path()).unwrap();
    for f in FOLDERS {
        std::fs::create_dir_all(base.join(f)).unwrap();
        for name in NAMES {
            let p = base.join(f).join(name);
            // (it notes itself by where it lies, however it was started)
            let text = format!(
                "#!/bin/sh\nread c < \"$RUN/{f}-{name}\"\necho \"{} $c\" >> \"$RUN/ran\"\n(exit $c)\n",
                p.display()
            );
            std::fs::write(&p, text).unwrap();
            let open = std::os::unix::fs::PermissionsExt::from_mode(0o755);
            std::fs::set_permissions(&p, open).unwrap();
        }
    }
    // (a folder that lies in another than its name says; and a file that is only read in, which changes what it can)
    std::fs::create_dir(base.join("two/in")).unwrap();
    std::os::unix::fs::symlink(base.join("two/in"), base.join("link")).unwrap();
    let text = "echo \"$BASE/set.sh ${QUIT:-0}\" >> \"$RUN/ran\"\n\
        D=$BASE/one\nE=\nset -- x\ncd \"$BASE/two\"\n[ -z \"$QUIT\" ] || exit $QUIT\n";
    std::fs::write(base.join("set.sh"), text).unwrap();
    let mut dice = Dice(number("SHELL_SEED", 67), 0);
    let lines: Vec<String> = (0..number("SHELL_LINES", 160))
        .map(|_| {
            let deep = 1 + dice.roll(3);
            let mut line = list(&mut dice, deep);
            // (not within a loop, which would not be left any more, nor in a pipe, which zsh would wait for)
            if dice.roll(20) == 0 {
                line += dice.of(&["\nset -n\n", "\nset -o noexec\n", "\nexec > $WHERE/out\n"]);
                line += &list(&mut dice, 1);
            }
            line.replace("$BASE", &base.to_string_lossy())
        })
        .collect();
    let shells: Vec<&str> = ["bash", "zsh"]
        .into_iter()
        .filter(|s| Path::new("/bin").join(s).is_file())
        .collect();
    assert!(!shells.is_empty());
    // (the bash of macOS, 3.2, cannot read a `case` within `$(…)`)
    let old = Command::new("bash")
        .args(["-c", "[ \"${BASH_VERSINFO[0]}\" -lt 4 ]"])
        .status()
        .is_ok_and(|s| s.success());
    let hands = std::thread::available_parallelism().map_or(4, |n| n.get().min(8));
    let (home, here) = (base.to_str().unwrap(), base.join("one"));
    let next = std::sync::atomic::AtomicUsize::new(0);
    let said = std::sync::Mutex::new(([0usize; 4], Vec::new()));
    std::thread::scope(|s| {
        for hand in 0..hands {
            let (next, said, lines, shells, base, here) =
                (&next, &said, &lines, &shells, &base, &here);
            s.spawn(move || {
                let at = base.join(format!("run{hand}"));
                loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(line) = lines.get(i) else { return };
                    let l = did(line, home, here.to_str(), false);
                    let names: BTreeSet<&str> = l
                        .did
                        .iter()
                        .map(|d| match d {
                            Did::Ran(p) | Did::Read(p) => &**p,
                        })
                        // (one that is not there does not run, whoever is said to have started it)
                        .filter(|p| Path::new(p).is_file())
                        .collect();
                    let is = |n: &str| {
                        let n = n.to_string();
                        move |d: &Did| matches!(d, Did::Ran(p) if *p == n)
                    };
                    let mut told = [names.len(), 0, 0, 0];
                    let mut wrong = Vec::new();
                    for shell in shells {
                        let within = line.contains("$(") || line.contains('`');
                        if old && *shell == "bash" && within && line.contains("case ") {
                            continue;
                        }
                        for codes in CODES {
                            // (only what is said is held against the shell; and only the programs it speaks of matter)
                            if names.is_empty() {
                                break;
                            }
                            // (a shell may wait for ever at a line nobody would write: there is nothing to hold against
                            // it then)
                            let Some((ran, well, lost)) = run(shell, base, &at, line, codes) else {
                                told[3] += 1;
                                break;
                            };
                            let mut by: BTreeMap<&str, (bool, bool)> = BTreeMap::new();
                            for (p, good) in &ran {
                                let e = by.entry(p).or_default();
                                *(if *good { &mut e.0 } else { &mut e.1 }) = true;
                            }
                            for n in &names {
                                let got = by.get(n).copied();
                                // (`… || exit 1`: a line that ended so has failed; and so has one that calls what it
                                // did not come to give a meaning. And a function's own `trap … EXIT` is zsh's)
                                let left = ["exit 1", "exit 3"].iter().any(|x| line.contains(x));
                                let left = lost || !well && left;
                                if codes == 0 && got.is_none() && !left {
                                    wrong.push(format!("{shell}: {n} did not run"));
                                }
                                if !well && l.blames(is(n)) {
                                    told[1] += 1;
                                    if !got.is_some_and(|(_, bad)| bad) {
                                        wrong.push(format!("{shell} {codes}: {n} blamed, {got:?}"));
                                    }
                                }
                                if well && l.clears(is(n)) {
                                    told[2] += 1;
                                    if !got.is_some_and(|(good, bad)| good && !bad) {
                                        wrong
                                            .push(format!("{shell} {codes}: {n} cleared, {got:?}"));
                                    }
                                }
                            }
                        }
                    }
                    let mut said = said.lock().unwrap();
                    said.0.iter_mut().zip(told).for_each(|(a, b)| *a += b);
                    if !wrong.is_empty() {
                        wrong.dedup();
                        wrong.truncate(4);
                        let text = line.replace(home, "$BASE");
                        said.1.push(
                            format!("{text}\n  {}\n  {l:?}", wrong.join("\n  "))
                                .replace(home, "$BASE"),
                        );
                    }
                }
            });
        }
    });
    let (told, mut wrong) = said.into_inner().unwrap();
    wrong.sort_by_key(String::len);
    assert!(
        wrong.is_empty(),
        "{} of {} lines, the shortest:\n{}",
        wrong.len(),
        lines.len(),
        wrong[..wrong.len().min(6)].join("\n\n")
    );
    // (it does say something)
    eprintln!(
        "{} lines: {told:?} said to have run, blamed, cleared; and without an end",
        lines.len()
    );
    assert!(
        told[0] * 2 > lines.len() && told[1] > 20 && told[2] > 40,
        "{told:?}"
    );
    assert!(told[3] <= 1 + lines.len() / 500, "{told:?}");
}

/// Whatever stands in a line or a script, however broken, deep or long: it is read, and soon.
#[test]
fn no_line_is_too_much_for_it() {
    const BITS: &str = "( ) { } (( )) [[ ]] [ ] $( ${ $(( ` \" ' $' $\" \\ ; ;; ;& & && || | |& < > >> <<E <<-'E' <<< <( >( E 2>&1 \
        case esac in if then elif else fi for while until do done select function f() f set -e -o pipefail trap eval exec \
        source . bash -c -lc env xargs time ! # ~ $D ${D:- D= D+= x[ cd pushd popd $HOME/a.sh python3 好 * ? \
        tools.exec_command({cmd: }) => async await Promise.all([ ]) // /* */ const function* return try catch , : = /re/ \u{41} \
        exit break continue shift local export unset read printf -v --";
    let mut bits: Vec<&str> = BITS.split_whitespace().filter(|b| *b != "\\").collect();
    bits.extend(["\\", "\n", "\nE\n", "\t", "\0", "  "]);
    let many: Option<usize> = std::env::var("SHELL_BITS")
        .ok()
        .and_then(|n| n.parse().ok());
    let seed = std::env::var("SHELL_SEED")
        .ok()
        .and_then(|n| n.parse().ok());
    let mut d = Dice(seed.unwrap_or(11), 0);
    let long = if many.is_some() { 30_000 } else { 2000 };
    let mut lines: Vec<String> = (0..many.unwrap_or(600))
        .map(|_| {
            let (n, gap) = (1 + d.roll(60), d.roll(3));
            let mut line = String::new();
            for _ in 0..n {
                line += d.of(&bits);
                line += ["", " ", if d.roll(2) == 0 { "" } else { " " }][gap];
            }
            line
        })
        .collect();
    for b in &bits {
        lines.push(b.repeat(long));
        lines.push(format!("{b} ").repeat(long));
        lines.push(format!("{b} a {b}\n").repeat(long / 3));
    }
    for (open, shut) in [
        ("( ", " )"),
        ("{ ", "; }"),
        ("x=$(", ")"),
        ("\"$(", ")\""),
        ("if a; then ", "; fi"),
        ("${D:-", "}"),
        ("f() { ", "; }; f"),
        ("eval '", "'"),
        ("[[ ( ", " ) ]]"),
        ("a <(", ")"),
        ("tools.exec_command({cmd:`${", "}`})"),
        ("(() => {", "})()"),
    ] {
        lines.push(format!("{}/t/a.sh{}", open.repeat(5000), shut.repeat(5000)));
    }
    let mut slow = (0.0, String::new());
    for line in &lines {
        for by in ["Bash", "exec", "exec_command", "shell"] {
            for given in [
                line.clone(),
                serde_json::json!({"cmd": line, "command": [line, line]}).to_string(),
            ] {
                let began = std::time::Instant::now();
                sturnus_transcripts::calls::did(by, &given, "/h", d.roll(2) == 0);
                let took = began.elapsed().as_secs_f64();
                if took > slow.0 {
                    slow = (
                        took,
                        format!("{by} {}", given.chars().take(80).collect::<String>()),
                    );
                }
            }
        }
    }
    eprintln!("{} lines, the slowest {slow:?}", lines.len());
    assert!(slow.0 < 5.0, "{slow:?}");
}
