//! Installing, where it is this program's own: the steps that differ from the Python's by decision (the program
//! built from a checkout, the release's program for this platform, no cargo), what a failing check or build leaves
//! (everything as it was), the program in use replaced by itself, the launchd job and the systemd unit as written, the
//! places a home's environment names (against the Python's constants), and the release archive read as Python's
//! `tarfile` reads it, on archives made by hand to reach its odd corners.
//!
//! Every hand of every `Setup` here is a recorder (`setup_common`): no launchctl, systemctl or tailscale, no network,
//! no program becomes another; git runs only on checkouts the test made.

mod setup_common;

use std::collections::HashMap;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::sync::Arc;

use serde_json::{Value, json};
use setup_common::{lay, reference, run_step, setup_for, side, side_with, tree};
use sturnus::setup::{self, Hands, Program, Setup};

const V: &str = sturnus_deck::VERSION;
const NEW: &str = "9.8.7";
const SHARE: &str = "home/.local/share/sturnus";

fn base() -> (tempfile::TempDir, String) {
    let dir = tempfile::Builder::new()
        .prefix("sturnus-setup1-")
        .tempdir()
        .unwrap();
    let path = dir.path().canonicalize().unwrap();
    (dir, path.to_string_lossy().into_owned())
}

fn file(path: &str, text: &str) -> Value {
    json!({"path": path, "file": text})
}

fn share(rest: &str) -> String {
    format!("{SHARE}/{rest}")
}

fn source() -> Vec<Value> {
    vec![
        json!({"path": "prog/sturnus", "file": "#!a made-up program\n", "mode": 0o755}),
        file("src/web/index.html", "<!doctype html>\n"),
        file("src/zellij-jump.wasm", "\0asm\n"),
        file("src/README.md", "# Sturnus\n"),
        json!({"path": "conf", "dir": true}),
    ]
}

/// A version 0.3.0 in use: its folder, `current`, the two links, a grant, settings.
fn in_use() -> Vec<Value> {
    vec![
        file(&share("versions/0.3.0/sturnus"), "#!the old program\n"),
        json!({"path": share("versions/0.3.0/amail"), "link": "sturnus"}),
        json!({"path": share("current"), "link": format!("<root>/{}", share("versions/0.3.0"))}),
        json!({"path": "home/.local/bin/sturnus", "link": format!("<root>/{}", share("current/sturnus"))}),
        json!({"path": "home/.local/bin/amail", "link": format!("<root>/{}", share("current/amail"))}),
        file(
            "conf/config.json",
            "{\"port\": 7811, \"source\": \"<root>/elsewhere\"}",
        ),
    ]
}

fn check(code: i64) -> Value {
    json!({"argv": [format!("<root>/{}", share(&format!("versions/{V}/sturnus"))), "check"],
           "answers": [[code, if code == 0 { "ok: 0 sessions, 0 groups, 0 messages\n" } else { "" }, "the record cannot be read\n"]]})
}

fn case(mac: bool, files: Vec<Value>, more: Value) -> Value {
    let mut c =
        json!({"name": "a case", "mac": mac, "version": V, "app": "<root>/src", "lay": files});
    for (k, v) in more.as_object().unwrap() {
        c[k] = v.clone();
    }
    c
}

/// The tree under ROOT but what lies under the test's checkout.
fn left(root: &str) -> Vec<Value> {
    tree(root)
        .into_iter()
        .filter(|e| {
            let p = e[0].as_str().unwrap();
            !p.starts_with("co/") && !p.starts_with("co.git")
        })
        .collect()
}

fn argvs(out: &Value) -> Vec<Vec<String>> {
    out["ran"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| serde_json::from_value(r[0].clone()).unwrap())
        .collect()
}

#[test]
fn the_places_are_the_python_s_constants() {
    let (_dir, b) = base();
    let sturnus_py = reference().join("sturnus");
    let program = || Program {
        exe: String::new(),
        app: String::new(),
        version: V.into(),
    };
    let hands = || Hands {
        run: Arc::new(|_r: &sturnus_base::run::Run| panic!("nothing is run here")),
        sleep: Arc::new(|_| {}),
        now: Arc::new(|| panic!("nobody asks the time here")),
        fetch: Arc::new(|_c: &sturnus_deck::fetch::Call| panic!("nothing is fetched here")),
        r#become: Arc::new(|_a: &[String]| panic!("nothing becomes anything here")),
        served: Arc::new(sturnus_deck::pages::Served::new(Arc::new(
            setup_common::RecServe {
                ts: None,
                run: Arc::new(|_r: &sturnus_base::run::Run| panic!("nothing is run here")),
            },
        ))),
        tailnet: Arc::new(sturnus_deck::tailnet::NoTailnet),
    };
    let all = [
        ("HOME", format!("{b}/h")),
        ("STURNUS_CONF", format!("{b}/c/settings.json")),
        ("STURNUS_CACHE", format!("{b}/cc")),
        ("STURNUS_TASKS", format!("{b}/t/tasks.db")),
        ("STURNUS_SESSIONS", format!("{b}/s/record.db")),
        ("AMAIL_HOME", format!("{b}/m")),
        ("PATH", "/usr/bin:/bin:/opt/x".to_string()),
    ];
    // (each named; then only HOME and the mailbox, one of them named empty, and no PATH: what is usual)
    let only = [
        ("HOME", format!("{b}/h")),
        ("AMAIL_HOME", format!("{b}/m")),
        ("STURNUS_CONF", String::new()),
    ];
    let names = [
        "HOME",
        "STURNUS_CONF",
        "STURNUS_CACHE",
        "STURNUS_TASKS",
        "STURNUS_SESSIONS",
        "AMAIL_HOME",
        "PATH",
    ];
    for env in [&all[..], &only[..]] {
        let more: Vec<(&str, &str)> = env.iter().map(|(k, v)| (*k, v.as_str())).collect();
        let unset: Vec<&str> = names
            .iter()
            .copied()
            .filter(|n| !env.iter().any(|(k, _)| k == n))
            .collect();
        let py: Value = serde_json::from_str(
            side_with(
                Path::new(&b),
                &[sturnus_py.to_str().unwrap(), "places"],
                &more,
                &unset,
            )
            .trim(),
        )
        .unwrap();
        let vars: HashMap<&str, String> = env.iter().map(|(k, v)| (*k, v.clone())).collect();
        let s = Setup::of(
            &vars["HOME"],
            &|k| vars.get(k).cloned(),
            py["mac"].as_bool().unwrap(),
            program(),
            hands(),
        );
        let rust = json!({"share": s.share, "bin": s.bin, "unit": s.unit, "log": s.log, "grants": s.grants, "wasm": s.wasm,
                          "conf": s.conf, "cache": s.cache, "relays": s.relays, "access": s.access, "mail": s.mail,
                          "tasks": s.tasks, "record": s.record, "mac": cfg!(target_os = "macos"), "path": s.path});
        assert_eq!(py, rust, "with {env:?}");
    }
    // (with no mailbox named, amail's own place: not handed to the Python, which would only name it)
    let s = Setup::of(&format!("{b}/h"), &|_| None, true, program(), hands());
    assert_eq!(s.mail, format!("/tmp/amail-{}", unsafe { libc::getuid() }));
    assert_eq!(s.path, "/usr/bin:/bin");
}

#[test]
fn a_folder_with_no_page_is_refused_before_anything_changes() {
    let (_dir, root) = base();
    let mut files = source();
    files.retain(|f| f["path"] != "src/web/index.html");
    files.extend(in_use());
    let c = case(true, files, json!({}));
    lay(&root, &c["lay"]);
    let before = tree(&root);
    let (s, rec) = setup_for(&c, &root);
    let out = run_step(
        &s,
        &json!({"do": "install", "src": "<root>/src", "with_service": true}),
        &root,
        &rec,
    );
    assert_eq!(
        (out["code"].clone(), out["err"].clone()),
        (
            json!(1),
            json!("sturnus: <root>/src holds no Sturnus (no web/index.html)\n")
        )
    );
    assert_eq!(out["ran"], json!([]));
    assert_eq!(tree(&root), before);
    // (the same through main, with the folder by --from)
    let mut err = Vec::new();
    let code = setup::main(
        &s,
        &[
            "install".into(),
            "--from".into(),
            format!("{root}/src"),
            "--no-service".into(),
        ],
        &mut Vec::new(),
        &mut err,
    );
    assert_eq!(code, 1);
    assert_eq!(
        String::from_utf8(err).unwrap(),
        format!("sturnus: {root}/src holds no Sturnus (no web/index.html)\n")
    );
    assert_eq!(tree(&root), before);
}

#[test]
fn a_check_that_fails_leaves_the_version_in_use() {
    let (_dir, root) = base();
    let c = case(
        true,
        [source(), in_use()].concat(),
        json!({"said": [check(1)]}),
    );
    lay(&root, &c["lay"]);
    let before = tree(&root);
    let (s, rec) = setup_for(&c, &root);
    let out = run_step(
        &s,
        &json!({"do": "install", "src": "<root>/src", "with_service": true}),
        &root,
        &rec,
    );
    assert_eq!(out["code"], json!(1));
    assert_eq!(
        out["err"],
        json!(format!(
            "sturnus {V} failed its check, the current version stays:\nthe record cannot be read\n\n"
        ))
    );
    // (checked in the folder made beside its place)
    assert_eq!(
        argvs(&out),
        vec![vec![
            format!("<root>/{}", share(&format!("versions/.{V}.new/sturnus"))),
            "check".to_string()
        ]]
    );
    // (all as it was: the folder made and checked is taken away again. Fixed in 0.45.1: the Python leaves the new
    // version's folder there)
    assert_eq!(tree(&root), before);
}

#[test]
fn install_with_the_service_runs_these_and_only_these() {
    let (_dir, root) = base();
    let uid = unsafe { libc::getuid() };
    let job = format!("gui/{uid}/com.giomni.sturnus");
    let c = case(
        true,
        [source(), in_use()].concat(),
        json!({"said": [check(0), {"argv": ["launchctl", "print"], "answers": [[0, "", ""], [0, "", ""], [0, "\tstate = running\n", ""]]},
                        {"argv": ["launchctl", "bootstrap"], "answers": [[5, "", "busy"], [0, "", ""]]}],
               "path": "/usr/bin:/bin"}),
    );
    lay(&root, &c["lay"]);
    let (s, rec) = setup_for(&c, &root);
    let out = run_step(
        &s,
        &json!({"do": "install", "src": "<root>/src", "with_service": true}),
        &root,
        &rec,
    );
    assert_eq!(out["raised"], Value::Null, "{out}");
    let made = format!("<root>/{}", share(&format!("versions/.{V}.new")));
    let cur = format!("<root>/{}", share("current"));
    let unit = "<root>/home/Library/LaunchAgents/com.giomni.sturnus.plist".to_string();
    let print = vec!["launchctl".into(), "print".into(), job.clone()];
    assert_eq!(
        argvs(&out),
        vec![
            vec![format!("{made}/sturnus"), "check".into()],
            vec![format!("{cur}/amail"), "install".into()],
            vec!["launchctl".into(), "bootout".into(), job.clone()],
            vec![
                "launchctl".into(),
                "bootstrap".into(),
                format!("gui/{uid}"),
                unit.clone()
            ],
            vec![
                "launchctl".into(),
                "bootstrap".into(),
                format!("gui/{uid}"),
                unit
            ],
            print.clone(),
            print.clone(),
            print,
        ]
    );
    let limits: Vec<f64> = out["ran"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r[1].as_f64().unwrap())
        .collect();
    assert_eq!(limits, [120.0, 90.0, 20.0, 20.0, 20.0, 10.0, 10.0, 10.0]);
    assert_eq!(out["slept"], json!([0.5, 0.25, 0.25]));
    assert_eq!(
        out["value"],
        json!(format!(
            "sturnus {V} installed: http://127.0.0.1:7811\nsign in with the token from: sturnus token"
        ))
    );
    assert_eq!(out["became"], json!([]));
    // (the version in use is this one now; the old one is kept; the job is this program's)
    assert_eq!(
        std::fs::read_link(format!("{root}/{}", share("current"))).unwrap(),
        Path::new(&format!("{root}/{}", share(&format!("versions/{V}"))))
    );
    assert!(Path::new(&format!("{root}/{}", share("versions/0.3.0"))).exists());
    let job_text = std::fs::read_to_string(format!(
        "{root}/home/Library/LaunchAgents/com.giomni.sturnus.plist"
    ))
    .unwrap();
    // (on macOS the job runs the copy at the place that stays from version to version, and the copy is this
    // version's program)
    assert_eq!(
        job_text,
        setup::plist(
            &[format!("{root}/{}", share("sturnus")), "serve".into()],
            &format!("{root}/home/Library/Logs/sturnus.log"),
            "/usr/bin:/bin"
        )
        .unwrap()
    );
    assert_eq!(
        std::fs::read(format!("{root}/{}", share("sturnus"))).unwrap(),
        std::fs::read(format!(
            "{root}/{}",
            share(&format!("versions/{V}/sturnus"))
        ))
        .unwrap()
    );
    let settings: Value =
        serde_json::from_str(&std::fs::read_to_string(format!("{root}/conf/config.json")).unwrap())
            .unwrap();
    assert_eq!(
        settings,
        json!({"port": 7811, "source": format!("{root}/src")})
    );
}

#[test]
fn the_launchd_job_and_the_unit_as_written() {
    let argv = [
        "/h/.local/share/sturnus/current/sturnus".to_string(),
        "serve".into(),
    ];
    assert_eq!(
        setup::plist(&argv, "/h/Library/Logs/sturnus.log", "/usr/bin:/bin&<x>").unwrap(),
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>
<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">
<plist version=\"1.0\">
<dict>
\t<key>EnvironmentVariables</key>
\t<dict>
\t\t<key>PATH</key>
\t\t<string>/usr/bin:/bin&amp;&lt;x&gt;</string>
\t</dict>
\t<key>KeepAlive</key>
\t<dict>
\t\t<key>SuccessfulExit</key>
\t\t<false/>
\t</dict>
\t<key>Label</key>
\t<string>com.giomni.sturnus</string>
\t<key>ProcessType</key>
\t<string>Interactive</string>
\t<key>ProgramArguments</key>
\t<array>
\t\t<string>/h/.local/share/sturnus/current/sturnus</string>
\t\t<string>serve</string>
\t</array>
\t<key>RunAtLoad</key>
\t<true/>
\t<key>StandardErrorPath</key>
\t<string>/h/Library/Logs/sturnus.log</string>
\t<key>StandardOutPath</key>
\t<string>/h/Library/Logs/sturnus.log</string>
\t<key>ThrottleInterval</key>
\t<integer>3</integer>
</dict>
</plist>
"
    );
    assert_eq!(
        setup::unit_text(&argv, "/usr/bin:/bin"),
        "[Unit]
Description=sturnus: the sessions on this machine, one page
After=default.target

[Service]
ExecStart=/h/.local/share/sturnus/current/sturnus serve
Restart=on-failure
RestartSec=3
KillMode=process
Environment=PATH=/usr/bin:/bin

[Install]
WantedBy=default.target
"
    );
    let e = setup::plist(&argv, "/l", "/bin:\u{7}").unwrap_err();
    assert_eq!(
        e.to_string(),
        "strings can't contains control characters; use bytes instead"
    );
}

/// The release archives the cases fetch (made by the Python's tarfile), and a case's plan for the release list.
fn archives(b: &str) -> Value {
    let dir = format!("{b}/archives");
    std::fs::create_dir_all(&dir).unwrap();
    serde_json::from_str(
        side(
            Path::new(b),
            &["-", "archives", &dir, NEW, &setup::platform()],
        )
        .trim(),
    )
    .unwrap()
}

fn release(archives: &Value, which: &str) -> Value {
    let tar = format!("https://example.invalid/sturnus-{NEW}.tar.gz");
    json!({
        "https://api.github.com/repos/ethannortharc/sturnus/releases/latest": {"body": json!({"tag_name": format!("v{NEW}"), "assets": [
            {"name": format!("sturnus-{NEW}.tar.gz"), "browser_download_url": tar},
            {"name": format!("sturnus-{NEW}.tar.gz.sha256"), "browser_download_url": format!("{tar}.sha256")}]}).to_string()},
        tar.clone(): {"file": archives[which]["path"]},
        format!("{tar}.sha256"): {"body": archives[which]["sha256"]},
    })
}

fn checkout_case(version: &str, path: &str, more: Value) -> Value {
    let mut files = in_use();
    files.retain(|f| f["path"] != "conf/config.json");
    files.push(json!({"checkout": "co", "version": version, "state": "clean"}));
    files.push(file("conf/config.json", "{\"source\": \"<root>/co\"}"));
    files.push(json!({"path": "tools/cargo", "file": "#!/bin/sh\nexit 1\n", "mode": 0o755}));
    files.push(json!({"path": "empty", "dir": true}));
    let mut c = case(true, files, json!({"path": path}));
    for (k, v) in more.as_object().unwrap() {
        c[k] = v.clone();
    }
    c
}

#[test]
fn upgrade_from_a_checkout_builds_it_and_becomes_its_build() {
    let (_dir, root) = base();
    let c = checkout_case("99.0.0", "<root>/empty:<root>/tools", json!({}));
    lay(&root, &c["lay"]);
    let before = left(&root);
    let (s, rec) = setup_for(&c, &root);
    let out = run_step(
        &s,
        &json!({"do": "upgrade", "argv": ["upgrade", "--no-service"]}),
        &root,
        &rec,
    );
    assert_eq!(
        (out["code"].clone(), out["out"].clone(), out["err"].clone()),
        (json!(0), json!("pulled <root>/co\n"), json!(""))
    );
    let build = out["ran"].as_array().unwrap().last().unwrap().clone();
    assert_eq!(
        build,
        json!([
            ["<root>/tools/cargo", "build", "--release", "-p", "sturnus"],
            1800.0,
            "<root>/co"
        ])
    );
    assert_eq!(
        out["became"],
        json!([[
            "<root>/co/target/release/sturnus",
            "install",
            "--from",
            "<root>/co",
            "--no-service"
        ]])
    );
    assert_eq!(left(&root), before);
}

#[test]
fn a_build_that_fails_changes_nothing() {
    let (_dir, root) = base();
    let said = format!(
        "{}error[E0425]: cannot find value `x`\n",
        "   Compiling a\n".repeat(200)
    );
    let c = checkout_case(
        "99.0.0",
        "<root>/tools",
        json!({"said": [{"argv": ["<root>/tools/cargo"], "answers": [[101, "", said]]}]}),
    );
    lay(&root, &c["lay"]);
    let before = left(&root);
    let (s, rec) = setup_for(&c, &root);
    let out = run_step(
        &s,
        &json!({"do": "upgrade", "argv": ["upgrade"]}),
        &root,
        &rec,
    );
    assert_eq!(out["code"], json!(1));
    assert_eq!(out["out"], json!("pulled <root>/co\n"));
    let tail: String = {
        let n = said.chars().count();
        said.chars().skip(n - 1500).collect()
    };
    assert_eq!(
        out["err"],
        json!(format!(
            "sturnus: <root>/co did not build, the current version stays:\n{tail}\n"
        ))
    );
    assert_eq!(out["became"], json!([]));
    assert_eq!(left(&root), before);
}

#[test]
fn with_no_cargo_the_release_is_taken() {
    let (_dir, b) = base();
    let archives = archives(&b);
    let root = format!("{b}/root");
    std::fs::create_dir_all(&root).unwrap();
    let c = checkout_case(
        "99.0.0",
        "<root>/empty",
        json!({"fetch": release(&archives, "good")}),
    );
    lay(&root, &c["lay"]);
    let (s, rec) = setup_for(&c, &root);
    let out = run_step(
        &s,
        &json!({"do": "upgrade", "argv": ["upgrade"]}),
        &root,
        &rec,
    );
    assert_eq!(
        (out["code"].clone(), out["err"].clone()),
        (json!(0), json!(""))
    );
    assert_eq!(
        out["out"],
        json!(format!(
            "pulled <root>/co\nno cargo here to build <root>/co: taking the release instead\ngot release {NEW}\n"
        ))
    );
    let src = format!("<root>/{}", share(&format!("src/sturnus-{NEW}")));
    let program = format!("{src}/native/{}/sturnus", setup::platform());
    assert_eq!(out["became"], json!([[program, "install", "--from", src]]));
    // (the archive's program kept its mode, 0644; it is made one to run)
    let mode = std::fs::metadata(program.replace("<root>", &root))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o755);
    assert!(argvs(&out).iter().all(|a| !a[0].ends_with("cargo")));
}

#[test]
fn a_release_with_no_program_for_this_platform_is_not_installed() {
    let (_dir, b) = base();
    let archives = archives(&b);
    let root = format!("{b}/root");
    std::fs::create_dir_all(&root).unwrap();
    let c = case(
        true,
        in_use(),
        json!({"fetch": release(&archives, "nonative")}),
    );
    lay(&root, &c["lay"]);
    let (s, rec) = setup_for(&c, &root);
    let out = run_step(
        &s,
        &json!({"do": "upgrade", "argv": ["upgrade", "--release"]}),
        &root,
        &rec,
    );
    assert_eq!(out["code"], json!(1));
    assert_eq!(out["out"], json!(format!("got release {NEW}\n")));
    assert_eq!(
        out["err"],
        json!(format!(
            "sturnus: release {NEW} has no program for {}\n",
            setup::platform()
        ))
    );
    assert_eq!(out["became"], json!([]));
    assert_eq!(out["ran"], json!([]));
    assert_eq!(
        std::fs::read_link(format!("{root}/{}", share("current"))).unwrap(),
        Path::new(&format!("{root}/{}", share("versions/0.3.0")))
    );
}

#[test]
fn the_program_in_use_can_install_itself_again() {
    // (the program is the one in its version's folder, which install replaces by one made and checked beside it)
    let (_dir, root) = base();
    let mut files = source();
    files.push(json!({"path": share(&format!("versions/{V}/sturnus")), "file": "#!the program in use\n", "mode": 0o755}));
    files.push(file(&share(&format!("versions/{V}/stale")), "x"));
    let c = case(true, files, json!({"said": [check(0)]}));
    lay(&root, &c["lay"]);
    let (mut s, rec) = setup_for(&c, &root);
    s.exe = format!("{root}/{}", share(&format!("versions/{V}/sturnus")));
    let out = run_step(
        &s,
        &json!({"do": "install", "src": "<root>/src", "with_service": false}),
        &root,
        &rec,
    );
    assert_eq!(out["raised"], Value::Null, "{out}");
    assert_eq!(out["code"], json!(0), "{out}");
    let dest = format!("{root}/{}", share(&format!("versions/{V}")));
    assert_eq!(
        std::fs::read_to_string(format!("{dest}/sturnus")).unwrap(),
        "#!the program in use\n"
    );
    assert!(!Path::new(&format!("{dest}/stale")).exists());
    assert_eq!(
        std::fs::read_to_string(format!("{dest}/VERSION")).unwrap(),
        format!("{V}\n")
    );
    assert_eq!(
        std::fs::read_link(format!("{dest}/amail")).unwrap(),
        Path::new("sturnus")
    );
    // (nothing of the copy made beside the folder is left)
    let versions: Vec<String> = std::fs::read_dir(format!("{root}/{}", share("versions")))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(versions, [V]);
}

#[test]
fn amail_s_stable_path_holds_the_file_both_read_and_uninstall_takes_only_its_own() {
    use std::os::unix::fs::PermissionsExt;
    let (_dir, root) = base();
    // (a version in use as the Python left it: a link at bin/amail)
    let mut files = source();
    files.extend(in_use());
    let c = case(true, files, json!({"said": [check(0)]}));
    lay(&root, &c["lay"]);
    let (s, rec) = setup_for(&c, &root);
    let at = format!("{root}/home/.local/bin/amail");
    assert!(
        std::fs::symlink_metadata(&at)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    let step = json!({"do": "install", "src": "<root>/src", "with_service": false});
    let out = run_step(&s, &step, &root, &rec);
    assert_eq!(
        (&out["raised"], &out["code"]),
        (&Value::Null, &json!(0)),
        "{out}"
    );
    let m = std::fs::symlink_metadata(&at).unwrap();
    assert!(
        m.is_file() && m.permissions().mode() & 0o777 == 0o755,
        "{m:?}"
    );
    assert_eq!(
        std::fs::read_to_string(&at).unwrap(),
        sturnus::setup::AMAIL_AT_BIN
    );
    // (`sturnus` beside it is the link it was, and nothing of the file written beside is left)
    assert_eq!(
        std::fs::read_link(format!("{root}/home/.local/bin/sturnus")).unwrap(),
        Path::new(&format!("{root}/{}", share("current/sturnus")))
    );
    let mut names: Vec<String> = std::fs::read_dir(format!("{root}/home/.local/bin"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(names, ["amail", "sturnus"]);
    // (installed again: the same file, put there in one step)
    let out = run_step(&s, &step, &root, &rec);
    assert_eq!(out["code"], json!(0), "{out}");
    assert_eq!(
        std::fs::read_to_string(&at).unwrap(),
        sturnus::setup::AMAIL_AT_BIN
    );

    // (taken out again: the file goes with the rest)
    let gone = json!({"do": "uninstall", "purge": false, "with_service": false});
    let out = run_step(&s, &gone, &root, &rec);
    assert_eq!(
        (&out["raised"], &out["code"]),
        (&Value::Null, &json!(0)),
        "{out}"
    );
    assert!(
        std::fs::symlink_metadata(&at).is_err(),
        "bin/amail is still there"
    );
    assert!(std::fs::symlink_metadata(format!("{root}/home/.local/bin/sturnus")).is_err());

    // (but a file of the person's own under that name is theirs, and stays)
    std::fs::write(&at, "#!/bin/sh\necho mine\n").unwrap();
    let out = run_step(&s, &gone, &root, &rec);
    assert_eq!(out["code"], json!(0), "{out}");
    assert_eq!(
        std::fs::read_to_string(&at).unwrap(),
        "#!/bin/sh\necho mine\n"
    );
}

#[test]
fn the_service_is_the_account_s_and_another_home_may_not_touch_it() {
    use sturnus::setup::not_this_account;
    let words = |argv: &[&str]| -> Vec<String> { argv.iter().map(|a| a.to_string()).collect() };
    let dir = tempfile::tempdir().unwrap();
    let own = dir.path().join("own");
    let other = dir.path().join("other");
    std::fs::create_dir_all(&own).unwrap();
    std::fs::create_dir_all(&other).unwrap();
    let link = dir.path().join("link-to-own");
    std::os::unix::fs::symlink(&own, &link).unwrap();
    let (own, other, link) = (
        own.to_string_lossy().into_owned(),
        other.to_string_lossy().into_owned(),
        link.to_string_lossy().into_owned(),
    );
    // (the account's own folder, by its name or by a link to it: everything goes on)
    for home in [&own, &link] {
        for argv in [&["install"][..], &["upgrade"], &["uninstall", "--purge"]] {
            assert_eq!(not_this_account(home, Some(&own), &words(argv)), None);
        }
    }
    // (another folder as HOME: a trial, a test's home. Only without the service)
    for argv in [
        &["install"][..],
        &["install", "--from", "/x"],
        &["upgrade"],
        &["upgrade", "--release"],
        &["uninstall"],
        &["uninstall", "--purge"],
    ] {
        let why = not_this_account(&other, Some(&own), &words(argv)).unwrap();
        assert!(
            why.starts_with(&format!(
                "sturnus: HOME is {other}, not this account's own folder ({own})"
            )),
            "{why}"
        );
        let mut quiet = words(argv);
        quiet.push("--no-service".into());
        assert_eq!(not_this_account(&other, Some(&own), &quiet), None);
    }
    // (an account the system knows no folder for: nothing to hold HOME against)
    assert_eq!(not_this_account(&other, None, &words(&["install"])), None);
}

// ---------- fixed in 0.45.1 ----------

/// What the service answers on Linux when asked how it stands: running.
fn active() -> Value {
    json!({"argv": ["systemctl", "--user", "is-active"], "answers": [[0, "active\n", ""]]})
}

/// What `tailscale status --json` says of a machine on a made-up tailnet.
fn on_tailnet() -> Value {
    json!({"argv": ["<root>/no-such/tailscale", "status", "--json"], "answers": [[0, json!({
        "Self": {"DNSName": "deck-box.example-tail.ts.net.", "UserID": 7, "TailscaleIPs": ["100.64.0.9"]},
        "User": {"7": {"LoginName": "someone@example.invalid"}}}).to_string(), ""]]})
}

/// Fixed in 0.45.1: `install` with the service and the setting `tailnet` off asks Tailscale nothing, for https or for
/// the addresses of its last line. (The Python asked `tailscale status --json` and threw the answer away.)
#[test]
fn install_with_the_tailnet_off_asks_tailscale_nothing() {
    let (_dir, root) = base();
    let mut files = source();
    files.push(file(
        "conf/config.json",
        "{\"port\": 7811, \"tailnet\": false}",
    ));
    let c = case(
        false,
        files,
        json!({"said": [check(0), active(), on_tailnet()], "tailscale": true}),
    );
    lay(&root, &c["lay"]);
    let (s, rec) = setup_for(&c, &root);
    let out = run_step(
        &s,
        &json!({"do": "install", "src": "<root>/src", "with_service": true}),
        &root,
        &rec,
    );
    assert_eq!(
        (&out["raised"], &out["code"]),
        (&Value::Null, &json!(0)),
        "{out}"
    );
    let asked: Vec<Vec<String>> = argvs(&out)
        .into_iter()
        .filter(|a| a[0].ends_with("/tailscale"))
        .collect();
    assert_eq!(asked, Vec::<Vec<String>>::new());
    assert_eq!(
        out["value"],
        json!(format!(
            "sturnus {V} installed: http://127.0.0.1:7811\nsign in with the token from: sturnus token"
        ))
    );
    // (on Linux nothing keeps a list of programs by the place they are at: the service runs the current version's,
    // and no copy of it is made)
    assert!(!Path::new(&format!("{root}/{}", share("sturnus"))).exists());
    let unit = std::fs::read_to_string(format!("{root}/home/.config/systemd/user/sturnus.service"))
        .unwrap();
    assert!(
        unit.contains(&format!(
            "ExecStart={root}/{} serve\n",
            share("current/sturnus")
        )),
        "{unit}"
    );
}

/// Fixed in 0.45.1: why https could not be set up is said on a line of its own (it was glued to the address when the
/// machine had no tailnet addresses to name: `http://127.0.0.1:7811https: not set up (…)`).
#[test]
fn https_that_could_not_be_set_up_is_said_on_a_line_of_its_own() {
    let refused = json!({"argv": ["<root>/no-such/tailscale", "serve"], "answers": [[1, "", "Access denied: serve config denied\n"]]});
    let why = "https: not set up (Access denied: serve config denied; sudo tailscale set --operator=$USER lets this user run it)";
    for (tailnet, reach) in [
        (None, String::new()),
        (
            Some(on_tailnet()),
            "\ntailnet (your own devices): http://deck-box:7811  ·  http://100.64.0.9:7811"
                .to_string(),
        ),
    ] {
        let (_dir, root) = base();
        let mut files = source();
        files.push(file("conf/config.json", "{\"port\": 7811}"));
        let mut said = vec![check(0), active(), refused.clone()];
        said.extend(tailnet);
        let c = case(false, files, json!({"said": said, "tailscale": true}));
        lay(&root, &c["lay"]);
        let (s, rec) = setup_for(&c, &root);
        let out = run_step(
            &s,
            &json!({"do": "install", "src": "<root>/src", "with_service": true}),
            &root,
            &rec,
        );
        assert_eq!(
            out["value"],
            json!(format!(
                "sturnus {V} installed: http://127.0.0.1:7811{reach}\n{why}\nsign in with the token from: sturnus token"
            )),
            "{out}"
        );
    }
}

/// The service reads the settings as it starts: https is set up and written down before that, or the first service of an
/// install would go on giving the plain address (to a phone that pairs, say) until it is started again. And a deck that
/// listens at another address than the one Tailscale hands https on to is not given one.
#[test]
fn https_is_there_before_the_service_starts() {
    for (host, served) in [("127.0.0.1", true), ("100.64.0.9", false)] {
        let (_dir, root) = base();
        let mut files = source();
        let conf = json!({"port": 7811, "host": host}).to_string();
        files.push(file("conf/config.json", &conf));
        let c = case(
            false,
            files,
            json!({"said": [check(0), active(), on_tailnet()], "tailscale": true}),
        );
        lay(&root, &c["lay"]);
        let (s, rec) = setup_for(&c, &root);
        let out = run_step(
            &s,
            &json!({"do": "install", "src": "<root>/src", "with_service": true}),
            &root,
            &rec,
        );
        let ran = argvs(&out);
        let first = |f: &dyn Fn(&Vec<String>) -> bool| ran.iter().position(f);
        let serve = first(&|a| a[0].ends_with("/tailscale") && a[1] == "serve");
        let service = first(&|a| a[0] == "systemctl").unwrap();
        let said = out["value"].as_str().unwrap();
        let kept = std::fs::read_to_string(format!("{root}/conf/config.json")).unwrap();
        let kept: Value = serde_json::from_str(&kept).unwrap();
        if served {
            assert!(serve.is_some_and(|n| n < service), "{ran:?}");
            assert_eq!(kept["https"], json!(true));
            assert!(
                said.contains(
                    "tailnet (your own devices): https://deck-box.example-tail.ts.net:7443\nsign in"
                ),
                "{said}"
            );
        } else {
            assert!(serve.is_none() && kept["https"].is_null(), "{ran:?}");
            assert!(
                said.contains("http://deck-box:7811") && !said.contains("https://"),
                "{said}"
            );
            assert!(
                said.contains("https: not set up (the deck listens at 100.64.0.9 only"),
                "{said}"
            );
        }
    }
}

/// Fixed in 0.45.1: `uninstall` knows the pre-push hook amail wrote by its command, whichever program wrote it (the
/// Python's, its interpreter on the stable path; the Rust's, the stable path alone), with its comment line or without;
/// a hook of the person's own that only names `amail prepush` stays. (`'amail prepush' in hook` never matched the
/// hook amail writes, and matched the person's.)
#[test]
fn uninstall_takes_the_hook_amail_wrote_by_its_command() {
    let (_dir, root) = base();
    let stable = format!("{root}/home/.local/bin/amail");
    let hook = |at: &str| format!("home/projects/{at}/.git/hooks/pre-push");
    let mut files = source();
    files.extend(in_use());
    files.push(file(
        &hook("py"),
        &format!("#!/bin/sh\nexec \"/usr/bin/python3\" \"{stable}\" prepush \"$@\"\n"),
    ));
    files.push(file(
        &hook("group/rs"),
        &format!("#!/bin/sh\n[ -e \"{stable}\" ] || exit 0\nexec \"{stable}\" prepush \"$@\"\n"),
    ));
    files.push(file(
        &hook("whole"),
        &format!(
            "#!/bin/sh\n# amail: refuse a push to a branch another session holds the lock on (amail lock). Without amail: no-op.\n[ -e \"{stable}\" ] || exit 0\nexec \"{stable}\" prepush \"$@\"\n"
        ),
    ));
    files.push(file(
        &hook("mine"),
        "#!/bin/sh\n# my own: run amail prepush by hand first\nmake check\n",
    ));
    // (the person's own checks, then amail's command: the file is theirs, and stays whole)
    files.push(file(
        &hook("own-first"),
        &format!("#!/bin/sh\nmake check || exit 1\nexec \"{stable}\" prepush \"$@\"\n"),
    ));
    // (amail's file with a line of the person's added to it: theirs too)
    files.push(file(
        &hook("group/added"),
        &format!(
            "#!/bin/sh\n# amail: refuse a push to a branch another session holds the lock on (amail lock). Without amail: no-op.\n[ -e \"{stable}\" ] || exit 0\nmake check || exit 1\nexec \"{stable}\" prepush \"$@\"\n"
        ),
    ));
    // (amail's command behind a guard that looks for another amail, or behind two guards: not as amail writes it)
    files.push(file(
        &hook("other-guard"),
        &format!(
            "#!/bin/sh\n[ -e \"/opt/team/amail\" ] || exit 0\nexec \"{stable}\" prepush \"$@\"\n"
        ),
    ));
    files.push(file(
        &hook("two-guards"),
        &format!("#!/bin/sh\n[ -e \"{stable}\" ] || exit 0\n[ -e \"{stable}\" ] || exit 0\nexec \"{stable}\" prepush \"$@\"\n"),
    ));
    // (amail's comment and no command of amail's)
    files.push(file(
        &hook("marked"),
        "#!/bin/sh\n# amail: refuse a push to a branch another session holds the lock on (amail lock). Without amail: no-op.\nmake check\n",
    ));
    let c = case(true, files, json!({}));
    lay(&root, &c["lay"]);
    let (s, rec) = setup_for(&c, &root);
    let out = run_step(
        &s,
        &json!({"do": "uninstall", "purge": false, "with_service": false}),
        &root,
        &rec,
    );
    assert_eq!(
        (&out["raised"], &out["code"]),
        (&Value::Null, &json!(0)),
        "{out}"
    );
    for at in ["py", "group/rs", "whole"] {
        assert!(!Path::new(&format!("{root}/{}", hook(at))).exists(), "{at}");
        assert!(
            out["value"]
                .as_str()
                .unwrap()
                .contains(&format!("removed <root>/{}", hook(at))),
            "{out}"
        );
    }
    for at in [
        "mine",
        "own-first",
        "group/added",
        "marked",
        "other-guard",
        "two-guards",
    ] {
        assert!(Path::new(&format!("{root}/{}", hook(at))).exists(), "{at}");
    }
}

/// Fixed in 0.45.1: a version's folder is made beside its place, checked there, and moved in only once its check has
/// passed. A reinstall of the version in use whose check fails leaves its folder as it was (the Python emptied and
/// made it anew first, so that "the current version stays" held for the link alone); one whose check passes replaces
/// it, nothing made beside it left.
#[test]
fn a_version_s_folder_is_moved_in_only_once_its_check_has_passed() {
    let (_dir, root) = base();
    let dest = share(&format!("versions/{V}"));
    let mut files = source();
    files.push(
        json!({"path": format!("{dest}/sturnus"), "file": "#!the program in use\n", "mode": 0o755}),
    );
    files.push(json!({"path": format!("{dest}/amail"), "link": "sturnus"}));
    files.push(file(&format!("{dest}/stale"), "x"));
    files.push(json!({"path": share("current"), "link": format!("<root>/{dest}")}));
    files.push(file("conf/config.json", "{\"port\": 7811}"));
    let beside = format!("<root>/{}", share(&format!("versions/.{V}.new/sturnus")));
    let c = case(true, files.clone(), json!({"said": [check(1)]}));
    lay(&root, &c["lay"]);
    let before = tree(&root);
    let (s, rec) = setup_for(&c, &root);
    let step = json!({"do": "install", "src": "<root>/src", "with_service": false});
    let out = run_step(&s, &step, &root, &rec);
    assert_eq!(out["code"], json!(1), "{out}");
    assert!(
        out["err"].as_str().unwrap().starts_with(&format!(
            "sturnus {V} failed its check, the current version stays:\n"
        )),
        "{out}"
    );
    // (checked where it was made: beside the folder in use, which is not touched)
    assert_eq!(argvs(&out), vec![vec![beside.clone(), "check".to_string()]]);
    assert_eq!(tree(&root), before);
    // (a check that passes: the folder replaced, the program copied, nothing left beside it)
    let (_dir2, root) = base();
    let c = case(true, files, json!({"said": [check(0)]}));
    lay(&root, &c["lay"]);
    let (s, rec) = setup_for(&c, &root);
    let out = run_step(&s, &step, &root, &rec);
    assert_eq!(
        (&out["raised"], &out["code"]),
        (&Value::Null, &json!(0)),
        "{out}"
    );
    assert_eq!(argvs(&out)[0], vec![beside, "check".to_string()]);
    assert_eq!(
        std::fs::read_to_string(format!("{root}/{dest}/sturnus")).unwrap(),
        "#!a made-up program\n"
    );
    assert!(!Path::new(&format!("{root}/{dest}/stale")).exists());
    let versions: Vec<String> = std::fs::read_dir(format!("{root}/{}", share("versions")))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(versions, [V]);
}

/// An install stopped between setting the old folder aside and moving the new one in (which can only be where the
/// two cannot change places in one step) left no folder where `current` points, and the old one beside it as
/// `.<version>.old`. The next install puts the old one back first: a check that fails then leaves the version in use
/// as it was, and one that passes replaces it, with nothing left beside it.
#[test]
fn what_an_install_that_was_stopped_set_aside_is_put_back_by_the_next() {
    let dest = share(&format!("versions/{V}"));
    let aside = share(&format!("versions/.{V}.old"));
    let mut files = source();
    files.push(
        json!({"path": format!("{aside}/sturnus"), "file": "#!the program in use\n", "mode": 0o755}),
    );
    files.push(json!({"path": format!("{aside}/amail"), "link": "sturnus"}));
    files.push(json!({"path": share("current"), "link": format!("<root>/{dest}")}));
    files.push(file("conf/config.json", "{\"port\": 7811}"));
    let step = json!({"do": "install", "src": "<root>/src", "with_service": false});
    let versions = |root: &str| {
        let mut v: Vec<String> = std::fs::read_dir(format!("{root}/{}", share("versions")))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        v.sort();
        v
    };
    for (code, program) in [(1, "#!the program in use\n"), (0, "#!a made-up program\n")] {
        let (_dir, root) = base();
        let c = case(true, files.clone(), json!({"said": [check(code)]}));
        lay(&root, &c["lay"]);
        assert!(!Path::new(&format!("{root}/{}", share("current/sturnus"))).exists());
        let (s, rec) = setup_for(&c, &root);
        let out = run_step(&s, &step, &root, &rec);
        assert_eq!(out["code"], json!(code), "{out}");
        assert_eq!(
            std::fs::read_to_string(format!("{root}/{}", share("current/sturnus"))).unwrap(),
            program,
            "check {code}: {out}"
        );
        assert_eq!(versions(&root), [V], "check {code}");
    }
}

/// Found by the second look at the fix round. What a stopped install set aside is put back before anything else
/// is looked at, and for whichever version it was: an install of another version, and one that is refused at once
/// (its folder holds no Sturnus), leave the version in use whole again all the same.
#[test]
fn what_was_set_aside_is_put_back_first_whatever_is_installed_next() {
    const WAS: &str = "0.9.0-was";
    let dest = share(&format!("versions/{WAS}"));
    let aside = share(&format!("versions/.{WAS}.old"));
    let mut files = source();
    files.push(
        json!({"path": format!("{aside}/sturnus"), "file": "#!the program in use\n", "mode": 0o755}),
    );
    files.push(json!({"path": share("current"), "link": format!("<root>/{dest}")}));
    // (one more left aside, whose version is there: a leftover)
    files.push(file(&share("versions/0.8.0-older/sturnus"), "#!older\n"));
    files.push(file(
        &share("versions/.0.8.0-older.old/sturnus"),
        "#!left over\n",
    ));
    files.push(file("conf/config.json", "{\"port\": 7811}"));
    files.push(file("empty/readme", "no Sturnus here\n"));
    for (src, code) in [("<root>/empty", 1), ("<root>/src", 1), ("<root>/src", 0)] {
        let (_dir, root) = base();
        let c = case(true, files.clone(), json!({"said": [check(code)]}));
        lay(&root, &c["lay"]);
        assert!(!Path::new(&format!("{root}/{}", share("current/sturnus"))).exists());
        let (s, rec) = setup_for(&c, &root);
        let step = json!({"do": "install", "src": src, "with_service": false});
        let out = run_step(&s, &step, &root, &rec);
        assert_eq!(out["code"], json!(code), "{src}: {out}");
        assert_eq!(
            std::fs::read_to_string(format!("{root}/{dest}/sturnus")).unwrap(),
            "#!the program in use\n",
            "{src} {code}: {out}"
        );
        for gone in [
            aside.clone(),
            share("versions/.0.8.0-older.old"),
            share(&format!("versions/.{V}.new")),
        ] {
            assert!(!Path::new(&format!("{root}/{gone}")).exists(), "{gone}");
        }
        assert_eq!(
            std::fs::read_to_string(format!("{root}/{}", share("versions/0.8.0-older/sturnus")))
                .unwrap(),
            "#!older\n"
        );
    }
}

/// Found by the second look at the fix round. Where a version's folder is made, a link can be left (two folders that
/// changed places, one of them a link, by an install stopped just then): it is taken away as a link, and the install
/// goes on (emptied as a folder it stayed, and the folder could not be made).
#[test]
fn a_link_left_where_a_version_is_made_is_taken_away() {
    let (_dir, root) = base();
    let mut files = source();
    files.push(file("elsewhere/keep", "not the install's\n"));
    files.push(json!({"path": share(&format!("versions/.{V}.new")), "link": "<root>/elsewhere"}));
    let c = case(true, files, json!({"said": [check(0)]}));
    lay(&root, &c["lay"]);
    let (s, rec) = setup_for(&c, &root);
    let step = json!({"do": "install", "src": "<root>/src", "with_service": false});
    let out = run_step(&s, &step, &root, &rec);
    assert_eq!(
        (&out["raised"], &out["code"]),
        (&Value::Null, &json!(0)),
        "{out}"
    );
    assert!(
        Path::new(&format!(
            "{root}/{}",
            share(&format!("versions/{V}/sturnus"))
        ))
        .is_file()
    );
    assert!(!Path::new(&format!("{root}/{}", share(&format!("versions/.{V}.new")))).exists());
    assert_eq!(
        std::fs::read_to_string(format!("{root}/elsewhere/keep")).unwrap(),
        "not the install's\n"
    );
}

/// Fixed in 0.45.1: a release archive that holds nothing is refused, saying so (the folder to install from that was
/// given back did not exist).
#[test]
fn a_release_archive_that_holds_nothing_is_refused() {
    let (_dir, b) = base();
    let archives = archives(&b);
    let root = format!("{b}/root");
    std::fs::create_dir_all(&root).unwrap();
    let c = case(
        true,
        in_use(),
        json!({"fetch": release(&archives, "empty")}),
    );
    lay(&root, &c["lay"]);
    let (s, rec) = setup_for(&c, &root);
    let tar = format!("https://example.invalid/sturnus-{NEW}.tar.gz");
    let out = run_step(
        &s,
        &json!({"do": "fetch_release", "v": NEW, "tar": tar, "sha": format!("{tar}.sha256")}),
        &root,
        &rec,
    );
    assert_eq!(
        out["raised"],
        json!([
            "ValueError",
            format!("sturnus-{NEW}.tar.gz holds nothing: not installed")
        ]),
        "{out}"
    );
    assert!(!Path::new(&format!("{root}/{}", share("src"))).exists());
    let out = run_step(
        &s,
        &json!({"do": "upgrade", "argv": ["upgrade", "--release"]}),
        &root,
        &rec,
    );
    assert_eq!(
        (&out["code"], &out["out"], &out["err"], &out["became"]),
        (
            &json!(1),
            &json!(""),
            &json!(format!(
                "sturnus: could not get release {NEW}: sturnus-{NEW}.tar.gz holds nothing: not installed\n"
            )),
            &json!([])
        )
    );
}

/// Fixed in 0.45.1: taking over agentdeck runs `systemctl` only where systemd is: on macOS its unit file (if one is
/// there) is removed and nothing is run.
#[test]
fn taking_over_agentdeck_on_macos_runs_no_systemctl() {
    let (_dir, root) = base();
    let files = vec![
        file("home/.local/share/agentdeck/agentdeck", "#!old\n"),
        file("home/.config/agentdeck/config.json", "{\"port\": 7790}"),
        file("home/.config/systemd/user/agentdeck.service", "[Service]\n"),
        json!({"path": "conf", "dir": true}),
    ];
    let c = case(true, files, json!({}));
    lay(&root, &c["lay"]);
    let (s, rec) = setup_for(&c, &root);
    let out = run_step(
        &s,
        &json!({"do": "adopt", "with_service": true}),
        &root,
        &rec,
    );
    assert_eq!(
        (&out["raised"], &out["code"]),
        (&Value::Null, &json!(0)),
        "{out}"
    );
    assert_eq!(out["ran"], json!([]));
    assert!(
        !Path::new(&format!(
            "{root}/home/.config/systemd/user/agentdeck.service"
        ))
        .exists()
    );
    assert!(!Path::new(&format!("{root}/home/.local/share/agentdeck")).exists());
    assert_eq!(
        std::fs::read_to_string(format!("{root}/conf/config.json")).unwrap(),
        "{\"port\": 7790}"
    );
}

/// Fixed in 0.45.1: `install --no-service` keeps three versions to go back to, as `install` with the service does (it
/// pruned none).
#[test]
fn install_with_no_service_keeps_three_versions() {
    let (_dir, root) = base();
    let mut files = source();
    files.push(file("conf/config.json", "{\"port\": 7811}"));
    for (v, t) in [
        ("0.1.0", 1_600_000_000),
        ("0.2.0", 1_600_100_000),
        ("0.3.0", 1_600_200_000),
    ] {
        files.push(file(&share(&format!("versions/{v}/sturnus")), "old\n"));
        files.push(json!({"path": share(&format!("versions/{v}")), "mtime": t}));
    }
    files.push(
        json!({"path": share("current"), "link": format!("<root>/{}", share("versions/0.3.0"))}),
    );
    let c = case(true, files, json!({"said": [check(0)]}));
    lay(&root, &c["lay"]);
    let (s, rec) = setup_for(&c, &root);
    let out = run_step(
        &s,
        &json!({"do": "install", "src": "<root>/src", "with_service": false}),
        &root,
        &rec,
    );
    assert_eq!(
        (&out["raised"], &out["code"]),
        (&Value::Null, &json!(0)),
        "{out}"
    );
    let mut versions: Vec<String> = std::fs::read_dir(format!("{root}/{}", share("versions")))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    versions.sort();
    let mut want = vec!["0.2.0", "0.3.0", V];
    want.sort();
    assert_eq!(versions, want);
}

/// The names in the folder P, in order.
fn names_in(p: &str) -> Vec<String> {
    let mut out: Vec<String> = std::fs::read_dir(p)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    out.sort();
    out
}

/// What upgrades to earlier versions unpacked in the share folder is taken away once a version is installed (each left
/// some 100 MB there for good until 0.63.0): not the folder this install is from or that holds it, however it is
/// named, not a newer one, nothing of another name, none that has just come, none that is not as it was unpacked; and
/// nothing anywhere else.
#[test]
fn an_install_takes_away_what_earlier_upgrades_unpacked() {
    // (where this install is from within the share's `src`; how many seconds after all of it was put there; whether that
    // `src` is a link; what is left there)
    let all = [
        "notes",
        "sturnus-0.1.0",
        "sturnus-0.2.0",
        "sturnus-0.3.0",
        "sturnus-0.4.0",
        "sturnus-0.4.1",
        "sturnus-0.4.2",
        "sturnus-0.4.3",
        "sturnus-0.40.2",
        "sturnus-999.0.0",
        "sturnus-mine",
    ];
    // (what an archive gives all of its members)
    fn of_one_time(p: &std::path::Path) {
        if p.is_dir() {
            for e in std::fs::read_dir(p).unwrap() {
                of_one_time(&e.unwrap().path());
            }
        }
        let t = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000);
        std::fs::File::open(p).unwrap().set_modified(t).unwrap();
    }
    let kept = |gone: &[&str]| -> Vec<&str> {
        all.iter().filter(|n| !gone.contains(n)).copied().collect()
    };
    let old = ["sturnus-0.1.0", "sturnus-0.40.2"];
    let cases = [
        ("sturnus-0.3.0", 7200.0, false, kept(&old)),
        ("sturnus-0.3.0/in/side", 7200.0, false, kept(&old)),
        // (the same folder by another name, where the file system takes both for one)
        ("STURNUS-0.3.0", 7200.0, false, kept(&old)),
        (
            "sturnus-999.0.0",
            7200.0,
            false,
            kept(&["sturnus-0.1.0", "sturnus-0.3.0", "sturnus-0.40.2"]),
        ),
        // (another upgrade unpacked them a moment ago, and is about to install from one)
        ("sturnus-0.3.0", 3000.0, false, kept(&[])),
        ("sturnus-0.3.0", 7200.0, true, kept(&[])),
    ];
    for (from, late, link, want) in &cases {
        for with_service in [false, true] {
            let (_dir, base) = base();
            // (a folder whose name is a pattern too, and beside it what that pattern would find)
            let root = format!("{base}/zq[1]");
            let other = format!("{base}/zq1/{}", share("src/sturnus-0.1.0"));
            std::fs::create_dir_all(&root).unwrap();
            std::fs::create_dir_all(&other).unwrap();
            let within = if *link {
                "elsewhere".to_string()
            } else {
                share("src")
            };
            let mut files = source();
            files.push(file("conf/config.json", "{\"port\": 7811}"));
            for name in all.iter().filter(|n| **n != "sturnus-0.2.0") {
                let v = name.strip_prefix("sturnus-").unwrap_or("");
                for (f, text) in [
                    ("README.md", "there"),
                    ("VERSION", v),
                    ("web/style.css", "a {}"),
                ] {
                    files.push(file(&format!("{within}/{name}/{f}"), &format!("{text}\n")));
                }
            }
            files.push(json!({"path": format!("{within}/sturnus-0.2.0"), "link": "notes"}));
            if *link {
                files.push(json!({"path": share("src"), "link": "<root>/elsewhere"}));
            }
            // (this install is from such a folder itself)
            let own = from.replace("STURNUS", "sturnus");
            for f in source() {
                let mut f = f.clone();
                let p = f["path"].as_str().unwrap();
                f["path"] = json!(p.replacen("src", &format!("{within}/{own}"), 1));
                files.push(f);
            }
            let c = case(true, files, json!({"said": [check(0)], "late": late}));
            lay(&root, &c["lay"]);
            // (each as an upgrade unpacks it, but for four: a checkout of somebody's, one that says it is another
            // version, one with a note of theirs in it, and one they changed)
            let at = |p: &str| std::path::PathBuf::from(format!("{root}/{within}/{p}"));
            std::fs::create_dir_all(at("sturnus-0.4.0/.git")).unwrap();
            std::fs::write(at("sturnus-0.4.1/VERSION"), "0.4.0\n").unwrap();
            let plain = |n: &&&str| !["sturnus-0.2.0", "sturnus-0.4.0"].contains(*n);
            for name in all.iter().filter(plain) {
                of_one_time(&at(name));
            }
            std::fs::write(at("sturnus-0.4.2/web/note.txt"), "mine\n").unwrap();
            std::fs::write(at("sturnus-0.4.3/web/style.css"), "b {}\n").unwrap();
            let src = share(&format!("src/{from}"));
            if !std::path::Path::new(&format!("{root}/{src}")).is_dir() {
                continue;
            }
            let (s, rec) = setup_for(&c, &root);
            let step = json!({"do": "install", "src": format!("<root>/{src}"), "with_service": with_service});
            let out = run_step(&s, &step, &root, &rec);
            assert_eq!(
                (&out["raised"], &out["code"]),
                (&Value::Null, &json!(0)),
                "{out}"
            );
            assert_eq!(
                names_in(&format!("{root}/{within}")),
                *want,
                "from {from}, {late} s late, {link}"
            );
            // (whole, what is left; and of what lies elsewhere nothing is touched)
            assert!(std::path::Path::new(&format!("{root}/{src}/web/index.html")).is_file());
            assert!(std::path::Path::new(&format!("{root}/{within}/notes/README.md")).is_file());
            assert!(std::path::Path::new(&other).is_dir());
        }
    }
}

/// With settings that are no whole JSON nothing is installed: they could not be written once the new version is in its
/// place, and what was written there anew would be all that is left of them. (Fixed after 0.61.0.)
#[test]
fn an_install_over_settings_that_cannot_be_read_changes_nothing() {
    for text in ["", "{\"port\": 78", "[]"] {
        let (_dir, root) = base();
        let mut files = [source(), in_use()].concat();
        files.retain(|f| f["path"] != "conf/config.json");
        files.push(file("conf/config.json", text));
        let c = case(true, files, json!({"said": [check(0)]}));
        lay(&root, &c["lay"]);
        let before = left(&root);
        let (s, rec) = setup_for(&c, &root);
        let step = json!({"do": "install", "src": "<root>/src", "with_service": false});
        let out = run_step(&s, &step, &root, &rec);
        assert_eq!(out["code"], json!(1), "{out}");
        let said = out["err"].as_str().unwrap();
        assert!(
            said.starts_with("sturnus: nothing was installed: ")
                && said.contains("conf/config.json"),
            "{said}"
        );
        assert_eq!(left(&root), before, "{text}");
        assert_eq!(out["ran"], json!([]));
    }
}

/// Fixed in 0.45.1: on macOS the service's program is a copy at one place for every version (macOS keeps what the
/// person allowed a program by the place it is at: run from `versions/<version>/sturnus`, every version was asked
/// about anew). An install with no service makes no such copy where there is none, and brings one that is there to
/// the new version, so that the service finds at its next start what it would have found through `current`.
#[test]
fn an_install_with_no_service_brings_the_service_s_copy_along_only_where_there_is_one() {
    for there in [false, true] {
        let (_dir, root) = base();
        let mut files = [source(), in_use()].concat();
        if there {
            files.push(file(&share("sturnus"), "#!the old program\n"));
        }
        let c = case(true, files, json!({"said": [check(0)]}));
        lay(&root, &c["lay"]);
        let (s, rec) = setup_for(&c, &root);
        let out = run_step(
            &s,
            &json!({"do": "install", "src": "<root>/src", "with_service": false}),
            &root,
            &rec,
        );
        assert_eq!(
            (&out["raised"], &out["code"]),
            (&Value::Null, &json!(0)),
            "{out}"
        );
        let copy = format!("{root}/{}", share("sturnus"));
        if there {
            assert_eq!(
                std::fs::read(&copy).unwrap(),
                std::fs::read(format!(
                    "{root}/{}",
                    share(&format!("versions/{V}/sturnus"))
                ))
                .unwrap()
            );
        } else {
            assert!(!Path::new(&copy).exists());
        }
        assert!(!Path::new(&format!("{root}/{}", share(".sturnus.new"))).exists());
    }
}

/// The copy is made before `current` is switched and before anything of the service is touched: where it cannot be
/// made, the version in use stays the one in use, and nothing is left beside it.
#[test]
fn where_the_service_s_copy_cannot_be_made_the_version_in_use_stays() {
    let (_dir, root) = base();
    let mut files = [source(), in_use()].concat();
    // (a folder that holds something stands where the copy goes: a file cannot take its place)
    files.push(file(&share("sturnus/kept"), "x\n"));
    let c = case(true, files, json!({"said": [check(0)]}));
    lay(&root, &c["lay"]);
    let (s, rec) = setup_for(&c, &root);
    let out = run_step(
        &s,
        &json!({"do": "install", "src": "<root>/src", "with_service": true}),
        &root,
        &rec,
    );
    assert_ne!(out["raised"], Value::Null, "{out}");
    assert_eq!(
        std::fs::read_link(format!("{root}/{}", share("current"))).unwrap(),
        Path::new(&format!("{root}/{}", share("versions/0.3.0")))
    );
    assert_eq!(made_ready(&root), Vec::<String>::new());
    assert!(Path::new(&format!("{root}/{}", share("sturnus/kept"))).exists());
    assert!(
        argvs(&out)
            .iter()
            .all(|a| a[0] != "launchctl" && !a[0].ends_with("/amail")),
        "{out}"
    );
}

/// What stands in the share folder under a name the copy is made ready by (`.sturnus.new`, `.sturnus.new.<n>`).
fn made_ready(root: &str) -> Vec<String> {
    let mut all: Vec<String> = std::fs::read_dir(format!("{root}/{}", share("")))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with(".sturnus.new"))
        .collect();
    all.sort();
    all
}

/// The copy is made ready under a name of the install's own (two installs at once never write one file), and what
/// an install that was ended left under such a name, a file or a folder, is cleared away once it is an hour old;
/// one that is newer may be another install's at work, and is left.
#[test]
fn what_an_ended_install_left_where_the_copy_is_made_is_cleared_when_it_is_old() {
    let (_dir, root) = base();
    let mut files = [source(), in_use()].concat();
    files.push(file(&share(".sturnus.new"), "half a program\n"));
    files.push(file(&share(".sturnus.new.7/kept"), "x\n"));
    files.push(file(&share(".sturnus.new.8"), "another's, at work\n"));
    let c = case(true, files, json!({"said": [check(0)]}));
    lay(&root, &c["lay"]);
    let long_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(2 * 3600);
    for old in [".sturnus.new", ".sturnus.new.7"] {
        std::fs::File::open(format!("{root}/{}", share(old)))
            .unwrap()
            .set_modified(long_ago)
            .unwrap();
    }
    let (s, rec) = setup_for(&c, &root);
    let out = run_step(
        &s,
        &json!({"do": "install", "src": "<root>/src", "with_service": true}),
        &root,
        &rec,
    );
    assert_eq!(out["raised"], Value::Null, "{out}");
    assert_eq!(made_ready(&root), [".sturnus.new.8"]);
    assert_eq!(
        std::fs::read(format!("{root}/{}", share("sturnus"))).unwrap(),
        std::fs::read(format!("{root}/{}", share("current/sturnus"))).unwrap()
    );
}

/// What the check copies to look at lies in a folder the install gives it (`STURNUS_CHECK_DIR`, in the share folder,
/// the person's alone), and the install takes the folder away when the check is over: a check that runs over its
/// time is ended and clears nothing away itself (here it leaves a copy of the mailbox behind). What an install that
/// was itself ended left under such a name is cleared away once it is an hour old.
#[test]
fn the_folder_a_check_copies_into_is_the_install_s_to_give_and_to_take_away() {
    let (_dir, root) = base();
    let mut files = [source(), in_use()].concat();
    files.push(file(&share(".check.7/sturnus-check-7-1/mail/x"), "left\n"));
    files.push(file(
        &share(".check.8/sturnus-check-8-1/mail/x"),
        "another's, at work\n",
    ));
    let c = case(true, files, json!({"said": [check(1)]}));
    lay(&root, &c["lay"]);
    let long_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(2 * 3600);
    std::fs::File::open(format!("{root}/{}", share(".check.7")))
        .unwrap()
        .set_modified(long_ago)
        .unwrap();
    let (mut s, rec) = setup_for(&c, &root);
    let seen: Arc<std::sync::Mutex<Vec<(String, u32, bool)>>> = Arc::default();
    let (run, saw) = (s.run.clone(), seen.clone());
    s.run = Arc::new(move |r: &sturnus_base::run::Run| {
        if r.argv().last().map(String::as_str) == Some("check") {
            let env = r.env_given().cloned().unwrap_or_default();
            let dir = env.get("STURNUS_CHECK_DIR").cloned().unwrap_or_default();
            let mode = std::fs::metadata(&dir).map_or(0, |m| m.permissions().mode() & 0o777);
            std::fs::create_dir_all(format!("{dir}/sturnus-check-1-1/mail")).unwrap();
            std::fs::write(format!("{dir}/sturnus-check-1-1/mail/x"), "a letter\n").unwrap();
            // (the rest of what the check is given is this process's own environment)
            let rest = std::env::vars().all(|(k, v)| env.get(&k) == Some(&v));
            saw.lock().unwrap().push((dir, mode, rest));
        }
        run(r)
    });
    let out = run_step(
        &s,
        &json!({"do": "install", "src": "<root>/src", "with_service": false}),
        &root,
        &rec,
    );
    assert_eq!(out["code"], json!(1), "{out}");
    let seen = seen.lock().unwrap().clone();
    assert_eq!(seen.len(), 1, "{seen:?}");
    let (dir, mode, rest) = &seen[0];
    assert_eq!(
        dir,
        &format!(
            "{root}/{}",
            share(&format!(".check.{}", std::process::id()))
        )
    );
    assert_eq!((*mode, *rest), (0o700, true));
    let mut left: Vec<String> = std::fs::read_dir(format!("{root}/{}", share("")))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with(".check"))
        .collect();
    left.sort();
    assert_eq!(left, [".check.8"]);
}

/// Fixed in 0.45.1: on macOS agentdeck's unit file is a leftover, no service that may be running, so an install with
/// `--no-service` takes agentdeck over too. (It said "agentdeck is still installed with its service" and left all of
/// it, as it rightly does where systemd is.)
#[test]
fn taking_over_agentdeck_with_no_service_waits_only_where_its_service_may_run() {
    for mac in [true, false] {
        let (_dir, root) = base();
        let files = vec![
            file("home/.local/share/agentdeck/agentdeck", "#!old\n"),
            file("home/.config/agentdeck/config.json", "{\"port\": 7790}"),
            file("home/.config/systemd/user/agentdeck.service", "[Service]\n"),
            json!({"path": "conf", "dir": true}),
        ];
        let c = case(mac, files, json!({}));
        lay(&root, &c["lay"]);
        let (s, rec) = setup_for(&c, &root);
        let out = run_step(
            &s,
            &json!({"do": "adopt", "with_service": false}),
            &root,
            &rec,
        );
        assert_eq!(
            (&out["raised"], &out["code"]),
            (&Value::Null, &json!(0)),
            "{out}"
        );
        assert_eq!(out["ran"], json!([]), "mac {mac}");
        let value = out["value"].as_str().unwrap();
        let unit = format!("{root}/home/.config/systemd/user/agentdeck.service");
        let old = format!("{root}/home/.local/share/agentdeck");
        if mac {
            assert!(value.starts_with("took over agentdeck"), "{value}");
            assert!(!Path::new(&unit).exists() && !Path::new(&old).exists());
            assert_eq!(
                std::fs::read_to_string(format!("{root}/conf/config.json")).unwrap(),
                "{\"port\": 7790}"
            );
        } else {
            assert!(
                value.starts_with("agentdeck is still installed with its service"),
                "{value}"
            );
            assert!(Path::new(&unit).exists() && Path::new(&old).exists());
        }
    }
}

/// Fixed in 0.45.1: `uninstall --no-service` touches nothing of the service, its file included, and says so (it
/// removed the unit file, and on Linux reloaded nothing, while it said "service removed").
#[test]
fn uninstall_with_no_service_leaves_the_service_as_it_is() {
    for mac in [false, true] {
        let (_dir, root) = base();
        let unit = if mac {
            "home/Library/LaunchAgents/com.giomni.sturnus.plist"
        } else {
            "home/.config/systemd/user/sturnus.service"
        };
        let mut files = in_use();
        files.push(file(unit, "[Service]\n"));
        files.push(file("home/Library/Logs/sturnus.log", "log\n"));
        let c = case(mac, files, json!({"tailscale": true}));
        lay(&root, &c["lay"]);
        let (s, rec) = setup_for(&c, &root);
        let out = run_step(
            &s,
            &json!({"do": "uninstall", "purge": true, "with_service": false}),
            &root,
            &rec,
        );
        assert_eq!(
            (&out["raised"], &out["code"]),
            (&Value::Null, &json!(0)),
            "{out}"
        );
        let value = out["value"].as_str().unwrap().to_string();
        assert_eq!(
            value.lines().next(),
            Some("service left as it is (--no-service)"),
            "{value}"
        );
        assert!(!value.contains("service removed"), "{value}");
        // (… and that its file, still there, now starts nothing)
        assert_eq!(
            value.lines().nth(1),
            Some(format!("its file is still there and starts nothing now: <root>/{unit}").as_str()),
            "{value}"
        );
        assert_eq!(
            std::fs::read_to_string(format!("{root}/{unit}")).unwrap(),
            "[Service]\n"
        );
        assert!(Path::new(&format!("{root}/home/Library/Logs/sturnus.log")).exists());
        // (amail's own uninstall is run: nothing of the service manager or Tailscale)
        for a in argvs(&out) {
            assert!(
                !["launchctl", "systemctl"].contains(&a[0].as_str())
                    && !a[0].ends_with("/tailscale"),
                "{a:?}"
            );
        }
        assert!(!Path::new(&format!("{root}/{SHARE}")).exists());
    }
}

#[test]
fn platform_is_named_as_python_names_it() {
    let got = std::process::Command::new(setup_common::python3())
        .args([
            "-I",
            "-c",
            "import platform; print(platform.system().lower() + '-' + platform.machine())",
        ])
        .env_clear()
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8(got.stdout).unwrap().trim(),
        setup::platform()
    );
}

// ---------- the archive, read as tarfile reads it ----------

enum Sum {
    Unsigned,
    Signed,
    Wrong,
}

/// One header block: NAME, TYPE, SIZE (the field's bytes), and the rest as given.
struct H<'a> {
    name: &'a [u8],
    kind: u8,
    size: &'a [u8],
    mode: &'a [u8],
    mtime: &'a [u8],
    prefix: &'a [u8],
    sum: Sum,
}

impl Default for H<'_> {
    fn default() -> Self {
        H {
            name: b"",
            kind: b'0',
            size: b"00000000000\0",
            mode: b"0000644\0",
            mtime: b"14441371000\0",
            prefix: b"",
            sum: Sum::Unsigned,
        }
    }
}

fn header(h: H) -> Vec<u8> {
    let mut b = vec![0u8; 512];
    b[..h.name.len()].copy_from_slice(h.name);
    b[100..100 + h.mode.len()].copy_from_slice(h.mode);
    b[108..116].copy_from_slice(b"0000000\0");
    b[116..124].copy_from_slice(b"0000000\0");
    b[124..124 + h.size.len()].copy_from_slice(h.size);
    b[136..136 + h.mtime.len()].copy_from_slice(h.mtime);
    b[156] = h.kind;
    b[257..263].copy_from_slice(b"ustar\0");
    b[263..265].copy_from_slice(b"00");
    b[345..345 + h.prefix.len()].copy_from_slice(h.prefix);
    b[148..156].copy_from_slice(b"        ");
    let sum: i64 = match h.sum {
        Sum::Signed => b.iter().map(|&c| i64::from(c as i8)).sum(),
        _ => b.iter().map(|&c| i64::from(c)).sum(),
    };
    let sum = if matches!(h.sum, Sum::Wrong) {
        sum + 1
    } else {
        sum
    };
    b[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
    b
}

fn data(bytes: &[u8]) -> Vec<u8> {
    let mut d = bytes.to_vec();
    d.resize(bytes.len().div_ceil(512) * 512, 0);
    d
}

fn pax(records: &[(&str, &str)]) -> Vec<u8> {
    let mut out = Vec::new();
    for (k, v) in records {
        let body = format!(" {k}={v}\n");
        let mut n = body.len() + 1;
        while format!("{n}{body}").len() != n {
            n += 1;
        }
        out.extend_from_slice(format!("{n}{body}").as_bytes());
    }
    out
}

fn size_field(n: usize) -> Vec<u8> {
    format!("{n:011o}\0").into_bytes()
}

fn end() -> Vec<u8> {
    vec![0u8; 1024]
}

#[test]
fn the_archive_is_read_as_tarfile_reads_it() {
    let (_dir, b) = base();
    let file = |name: &'static [u8], body: &[u8]| -> Vec<u8> {
        let size = size_field(body.len());
        [
            header(H {
                name,
                size: &size,
                ..H::default()
            }),
            data(body),
        ]
        .concat()
    };
    let dir = |name: &'static [u8]| {
        header(H {
            name,
            kind: b'5',
            ..H::default()
        })
    };
    let long = b"t/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/x";
    let pax_x = pax(&[
        ("path", "t/from-pax/"),
        ("size", "3"),
        ("mtime", "1700000000.5"),
        ("comment", "x"),
    ]);
    let pax_g = pax(&[("comment", "everywhere"), ("mtime", "1600000000")]);
    let pax_bad = b"7 x=yz\n".to_vec();
    let cases: Vec<(&str, Vec<u8>)> = vec![
        (
            "plain",
            [dir(b"t/"), file(b"t/a", b"hello"), end()].concat(),
        ),
        (
            "a V7 folder",
            [
                header(H {
                    name: b"t/sub/",
                    kind: 0,
                    ..H::default()
                }),
                file(b"t/sub/x", b"x"),
                end(),
            ]
            .concat(),
        ),
        (
            "a size in base 256",
            [
                header(H {
                    name: b"t/b",
                    size: b"\x80\0\0\0\0\0\0\0\0\0\0\x05",
                    ..H::default()
                }),
                data(b"12345"),
                end(),
            ]
            .concat(),
        ),
        (
            "a signed checksum",
            [
                header(H {
                    name: "t/é".as_bytes(),
                    sum: Sum::Signed,
                    ..H::default()
                }),
                end(),
            ]
            .concat(),
        ),
        (
            "octal as int() reads it",
            [
                header(H {
                    name: b"t/c",
                    mode: b" 0o755 \0",
                    size: b"   0000003 \0",
                    ..H::default()
                }),
                data(b"abc"),
                end(),
            ]
            .concat(),
        ),
        (
            "a ustar prefix",
            [
                header(H {
                    name: b"c",
                    prefix: b"t/a/b",
                    ..H::default()
                }),
                end(),
            ]
            .concat(),
        ),
        (
            "a GNU long name",
            [
                header(H {
                    name: b"././@LongLink",
                    kind: b'L',
                    size: &size_field(long.len() + 1),
                    ..H::default()
                }),
                data(&[&long[..], b"\0"].concat()),
                file(b"t/short", b"long one"),
                end(),
            ]
            .concat(),
        ),
        (
            "a pax header",
            [
                header(H {
                    name: b"t/PaxHeader",
                    kind: b'x',
                    size: &size_field(pax_x.len()),
                    ..H::default()
                }),
                data(&pax_x),
                header(H {
                    name: b"t/plain-name",
                    size: &size_field(9),
                    ..H::default()
                }),
                data(b"abc"),
                file(b"t/after", b"z"),
                end(),
            ]
            .concat(),
        ),
        (
            "a global pax header",
            [
                header(H {
                    name: b"pax_global_header",
                    kind: b'g',
                    size: &size_field(pax_g.len()),
                    ..H::default()
                }),
                data(&pax_g),
                file(b"t/one", b"1"),
                dir(b"t/two/"),
                end(),
            ]
            .concat(),
        ),
        (
            "a bad pax header first",
            [
                header(H {
                    name: b"p",
                    kind: b'x',
                    size: &size_field(pax_bad.len()),
                    ..H::default()
                }),
                data(&pax_bad),
                file(b"t/x", b"x"),
                end(),
            ]
            .concat(),
        ),
        (
            "a bad pax header later",
            [
                file(b"t/x", b"x"),
                header(H {
                    name: b"p",
                    kind: b'x',
                    size: &size_field(pax_bad.len()),
                    ..H::default()
                }),
                data(&pax_bad),
                file(b"t/y", b"y"),
                end(),
            ]
            .concat(),
        ),
        (
            "a bad checksum first",
            [
                header(H {
                    name: b"t/x",
                    sum: Sum::Wrong,
                    ..H::default()
                }),
                end(),
            ]
            .concat(),
        ),
        (
            "a bad checksum later",
            [
                file(b"t/x", b"x"),
                header(H {
                    name: b"t/y",
                    sum: Sum::Wrong,
                    ..H::default()
                }),
                file(b"t/z", b"z"),
                end(),
            ]
            .concat(),
        ),
        (
            "a mode that is no number",
            [
                header(H {
                    name: b"t/x",
                    mode: b"0009\0\0\0\0",
                    ..H::default()
                }),
                end(),
            ]
            .concat(),
        ),
        ("nothing", vec![]),
        ("half a header", vec![b'x'; 100]),
        ("only the end", end()),
        (
            "the last file cut short",
            [
                file(b"t/x", b"x"),
                header(H {
                    name: b"t/y",
                    size: &size_field(2000),
                    ..H::default()
                }),
                vec![b'y'; 700],
            ]
            .concat(),
        ),
        (
            "a long name and nothing after",
            [
                header(H {
                    name: b"././@LongLink",
                    kind: b'L',
                    size: &size_field(10),
                    ..H::default()
                }),
                data(b"t/longer\0\0"),
            ]
            .concat(),
        ),
        (
            "a type tarfile does not know",
            [
                header(H {
                    name: b"t/z",
                    kind: b'Z',
                    size: &size_field(600),
                    ..H::default()
                }),
                data(&[b'z'; 600]),
                file(b"t/after", b"a"),
                end(),
            ]
            .concat(),
        ),
        (
            "a link and a device",
            [
                header(H {
                    name: b"t/l",
                    kind: b'2',
                    ..H::default()
                }),
                header(H {
                    name: b"t/d",
                    kind: b'3',
                    ..H::default()
                }),
                end(),
            ]
            .concat(),
        ),
        (
            "an old GNU sparse file",
            [
                {
                    let mut h = header(H {
                        name: b"t/sparse",
                        kind: b'S',
                        size: &size_field(512),
                        ..H::default()
                    });
                    h[483..495].copy_from_slice(b"00000010000\0");
                    h[148..156].copy_from_slice(b"        ");
                    let sum: i64 = h.iter().map(|&c| i64::from(c)).sum();
                    h[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
                    h
                },
                data(&[b's'; 512]),
                file(b"t/after", b"a"),
                end(),
            ]
            .concat(),
        ),
    ];
    let mut paths = Vec::new();
    for (i, (_, bytes)) in cases.iter().enumerate() {
        let p = format!("{b}/{i}.tar");
        std::fs::write(&p, bytes).unwrap();
        paths.push(p);
    }
    let mut args = vec!["-", "members"];
    args.extend(paths.iter().map(String::as_str));
    let python: Vec<Value> = serde_json::from_str(side(Path::new(&b), &args).trim()).unwrap();
    let mut problems = Vec::new();
    for ((name, bytes), py) in cases.iter().zip(&python) {
        let rust = match setup::members(bytes) {
            Ok(ms) => json!(
                ms.iter()
                    .map(|m| json!([m.name, m.kind, m.size as i64, m.mode as i64, m.mtime]))
                    .collect::<Vec<_>>()
            ),
            Err(e) => json!([
                e.downcast_ref::<sturnus_base::py::Raised>()
                    .map_or("?".into(), |r| r.kind.clone()),
                sturnus_base::py::str_of(&e)
            ]),
        };
        if &rust != py {
            problems.push(format!("{name}\n  python: {py}\n  rust:   {rust}"));
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn what_is_unpacked_is_what_was_listed() {
    // (a file with its time and its mode as `tarfile`'s data filter leaves it; a folder made as this account makes
    // folders whatever the archive says of it, its time set last, deepest first)
    let (_dir, b) = base();
    let mut bytes = header(H {
        name: b"t/",
        kind: b'5',
        mode: b"0000700\0",
        ..H::default()
    });
    bytes.extend(header(H {
        name: b"t/x",
        mode: b"0000600\0",
        size: &size_field(3),
        mtime: b"14441371000\0",
        ..H::default()
    }));
    bytes.extend(data(b"abc"));
    // (one that anyone may write and that says it is run as its owner; one only others may run; one to run)
    for (name, mode) in [
        (&b"t/open"[..], &b"0004666\0"[..]),
        (&b"t/odd"[..], &b"0000011\0"[..]),
        (&b"t/run"[..], &b"0000775\0"[..]),
    ] {
        bytes.extend(header(H {
            name,
            mode,
            size: &size_field(0),
            ..H::default()
        }));
    }
    bytes.extend(end());
    let all = setup::members(&bytes).unwrap();
    setup::unpack(&bytes, &all, &b).unwrap();
    let meta = |p: &str| std::fs::metadata(format!("{b}/{p}")).unwrap();
    let mode = |p: &str| meta(p).permissions().mode() & 0o7777;
    assert_eq!(std::fs::read(format!("{b}/t/x")).unwrap(), b"abc");
    assert_eq!(
        [mode("t/x"), mode("t/open"), mode("t/odd"), mode("t/run")],
        [0o600, 0o644, 0o600, 0o755]
    );
    // (the folder: as one this account has just made beside it, not the archive's 0700)
    std::fs::create_dir(format!("{b}/made")).unwrap();
    assert_eq!(mode("t"), mode("made"));
    assert_ne!(mode("t"), 0o700, "the test's own umask makes folders 0700");
    assert_eq!(
        [0o4666, 0o11, 0o775, 0o644, 0o700].map(setup::data_mode),
        [0o644, 0o600, 0o755, 0o644, 0o700]
    );
    use std::os::unix::fs::MetadataExt;
    assert_eq!(meta("t/x").mtime(), 0o14441371000);
    assert_eq!(meta("t").mtime(), 0o14441371000);
}
