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
    assert_eq!(
        argvs(&out),
        vec![vec![
            format!("<root>/{}", share(&format!("versions/{V}/sturnus"))),
            "check".to_string()
        ]]
    );
    // (all as it was but the new version's folder, made and checked: the Python's leaves it too)
    let now: Vec<Value> = tree(&root)
        .into_iter()
        .filter(|e| !e[0].as_str().unwrap().contains(&format!("versions/{V}")))
        .collect();
    assert_eq!(now, before);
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
    let dest = format!("<root>/{}", share(&format!("versions/{V}")));
    let cur = format!("<root>/{}", share("current"));
    let unit = "<root>/home/Library/LaunchAgents/com.giomni.sturnus.plist".to_string();
    let print = vec!["launchctl".into(), "print".into(), job.clone()];
    assert_eq!(
        argvs(&out),
        vec![
            vec![format!("{dest}/sturnus"), "check".into()],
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
    assert_eq!(
        job_text,
        setup::plist(
            &[
                format!("{root}/{}", share("current/sturnus")),
                "serve".into()
            ],
            &format!("{root}/home/Library/Logs/sturnus.log"),
            "/usr/bin:/bin"
        )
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
    // (the program is the one in its version's folder, which install empties and makes anew)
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
