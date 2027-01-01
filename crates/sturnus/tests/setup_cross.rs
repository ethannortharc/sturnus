//! Installing across the two programs. Each case lays the same files in two root folders (a home, settings, a made-up
//! install, a folder to install from, checkouts with a bare repository beside each as its remote); the Python's
//! installing functions are called on one (`setup_side.py`, sealed: see there) and these on the other, with the same
//! recorders in the place of every program, address, Tailscale, sleep and `exec`. What each step gave back, printed,
//! raised, exited with, ran (with its time limit), slept, fetched and became, and every file left in the root, are
//! compared, with the root named alike and what differs by decision made alike (the version's folder, the service's
//! command, the token, the program that becomes the install).
//!
//! It runs /usr/bin/python3 (3.9, the person's) on this tree's `sturnus`. Nothing of the machine is reached on
//! either side: no launchctl, systemctl or tailscale, no network, no program becomes another, and git only on the
//! checkouts the test made.

mod setup_common;

use std::path::Path;

use serde_json::{Value, json};
use setup_common::{lay, reference, run_step, setup_for, side, tree};

const V: &str = sturnus_deck::VERSION;
const SHARE: &str = "home/.local/share/sturnus";
const NEW: &str = "9.8.7";

fn share(rest: &str) -> String {
    format!("{SHARE}/{rest}")
}

fn file(path: &str, text: &str) -> Value {
    json!({"path": path, "file": text})
}

fn link(path: &str, to: &str) -> Value {
    json!({"path": path, "link": to})
}

fn dir(path: &str) -> Value {
    json!({"path": path, "dir": true})
}

fn mtime(path: &str, t: i64) -> Value {
    json!({"path": path, "mtime": t})
}

/// A case: its name, a Mac or not, the files it starts from, its steps; `more` laid over (said, fetch, tailscale,
/// path, alike, app).
fn case(name: &str, mac: bool, files: Vec<Value>, steps: Vec<Value>, more: Value) -> Value {
    let mut c = json!({"name": name, "mac": mac, "version": V, "app": "<root>/src", "lay": files, "steps": steps});
    for (k, v) in more.as_object().unwrap() {
        c[k] = v.clone();
    }
    c
}

fn none() -> Value {
    json!({})
}

/// The program being installed, and a folder to install from as a checkout of the project holds it.
fn program_and_source() -> Vec<Value> {
    vec![
        json!({"path": "prog/sturnus", "file": "#!a made-up program\n", "mode": 0o755}),
        file(
            "src/web/index.html",
            "<!doctype html><title>Sturnus</title>\n",
        ),
        file("src/web/style.css", "body { margin: 0 }\n"),
        file("src/teams/coding/skill.md", "# 写代码\n"),
        file("src/zellij-jump.wasm", "\0asm made up\n"),
        file("src/README.md", "# Sturnus\n"),
        file("src/LICENSE", "MIT\n"),
        file("src/VERSION", &format!("{V}\n")),
        json!({"path": "src/sturnus", "file": "#!/usr/bin/env python3\n", "mode": 0o755}),
        file("src/amail", "#!/usr/bin/env python3\n"),
        file("src/terms.py", "# terms\n"),
        dir("conf"),
        dir("cache"),
        dir("mail"),
        dir("state"),
    ]
}

fn settings(cfg: Value) -> Value {
    file("conf/config.json", &cfg.to_string())
}

/// What `tailscale status --json` says of a machine on a made-up tailnet.
fn on_tailnet() -> Value {
    json!({"argv": ["<root>/no-such/tailscale", "status", "--json"], "answers": [[0, json!({
        "Self": {"DNSName": "deck-box.example-tail.ts.net.", "UserID": 7, "TailscaleIPs": ["100.64.0.9", "fd7a:115c:a1e0::9"]},
        "User": {"7": {"LoginName": "someone@example.invalid"}}}).to_string(), ""]]})
}

fn said(argv: &[&str], answers: Value) -> Value {
    json!({"argv": argv, "answers": answers})
}

// ---------- the cases ----------

fn grants() -> Vec<Value> {
    let ours = |wasm: &str| format!("\"{wasm}\" {{\n    ReadApplicationState\n}}\n");
    let other = "\"/opt/other/plugin.wasm\" {\n    ReadApplicationState\n    RunCommands\n}\n";
    let mac_grants = "home/Library/Caches/org.Zellij-Contributors.Zellij/permissions.kdl";
    let wasm = format!("<root>/{}", share("zellij-jump.wasm"));
    let old = "<root>/home/.local/share/agentdeck/zellij-jump.wasm";
    vec![
        case(
            "grant, no file",
            true,
            vec![],
            vec![json!({"do": "grant_zellij"})],
            none(),
        ),
        case(
            "grant, linux, no file",
            false,
            vec![],
            vec![json!({"do": "grant_zellij"})],
            none(),
        ),
        case(
            "grant beside other plugins",
            true,
            vec![file(mac_grants, other)],
            vec![json!({"do": "grant_zellij"})],
            none(),
        ),
        case(
            "grant over an old grant of ours",
            true,
            vec![file(mac_grants, &format!("{other}{}{other}", ours(&wasm)))],
            vec![json!({"do": "grant_zellij"}), json!({"do": "grant_zellij"})],
            none(),
        ),
        case(
            "grant, line ends of another system",
            true,
            vec![file(mac_grants, &other.replace('\n', "\r\n"))],
            vec![json!({"do": "grant_zellij"})],
            none(),
        ),
        case(
            "ungrant ours and agentdeck's",
            true,
            vec![file(
                mac_grants,
                &format!("{}{other}{}", ours(&wasm), ours(old)),
            )],
            vec![
                json!({"do": "ungrant_zellij"}),
                json!({"do": "ungrant_zellij", "wasm": old}),
            ],
            none(),
        ),
        case(
            "ungrant, no file",
            true,
            vec![],
            vec![json!({"do": "ungrant_zellij"})],
            none(),
        ),
    ]
}

fn units() -> Vec<Value> {
    let cur = format!("<root>/{}", share("current"));
    let w = |path: &str| json!({"path": path, "alike": ["unit"]});
    vec![
        case(
            "unit, mac",
            true,
            vec![],
            vec![json!({"do": "write_unit", "cur": cur})],
            w("/usr/bin:/bin:/opt/homebrew/bin"),
        ),
        case(
            "unit, linux",
            false,
            vec![],
            vec![json!({"do": "write_unit", "cur": cur})],
            w("/usr/bin:/bin"),
        ),
        case(
            "unit, mac, a PATH to escape",
            true,
            vec![],
            vec![json!({"do": "write_unit", "cur": cur})],
            w("/a&b/<c>:/d\r\ne:/路径/bin:/x\ry"),
        ),
        case(
            "unit, linux, a PATH to escape",
            false,
            vec![],
            vec![json!({"do": "write_unit", "cur": cur})],
            w("/a&b/<c>:/路径"),
        ),
        case(
            "unit, mac, empty PATH",
            true,
            vec![],
            vec![json!({"do": "write_unit", "cur": cur})],
            w(""),
        ),
        // (a character XML cannot hold: plistlib refuses it; the Python has opened the file by then, this has not)
        case(
            "unit, mac, a control character",
            true,
            vec![],
            vec![json!({"do": "write_unit", "cur": cur})],
            json!({"path": "/bin:/a\u{1}b", "alike": ["unit", "no unit file"]}),
        ),
    ]
}

fn services() -> Vec<Value> {
    let st = |w: &str| json!({"do": "service", "what": w});
    let job = format!("gui/{}/com.giomni.sturnus", unsafe { libc::getuid() });
    let domain = format!("gui/{}", unsafe { libc::getuid() });
    let busy = said(
        &["launchctl", "bootstrap", &domain],
        json!([
            [5, "", "Bootstrap failed: 5: Input/output error"],
            [5, "", "busy"],
            [0, "", ""]
        ]),
    );
    let never = said(
        &["launchctl", "bootstrap", &domain],
        json!([[37, "", "Operation already in progress"]]),
    );
    vec![
        case(
            "service, mac, start after two refusals",
            true,
            vec![],
            vec![st("start")],
            json!({"said": [busy]}),
        ),
        case(
            "service, mac, start refused twenty times",
            true,
            vec![],
            vec![st("start")],
            json!({"said": [never]}),
        ),
        case(
            "service, mac, stop and gone",
            true,
            vec![],
            vec![st("stop"), st("gone"), st("anything")],
            none(),
        ),
        case(
            "service, mac, how it stands",
            true,
            vec![],
            vec![st("state"), st("state"), st("state")],
            json!({"said": [said(&["launchctl", "print", &job], json!([
                [0, &format!("{job} = {{\n\tactive count = 1\n\tstate = running\n}}\n"), ""],
                [0, "\tstate = spawn scheduled\n", ""],
                [113, "", "Could not find service \"com.giomni.sturnus\" in domain for user gui"]]))]}),
        ),
        case(
            "service, linux, each word",
            false,
            vec![],
            vec![st("start"), st("stop"), st("gone"), st("other")],
            none(),
        ),
        case(
            "service, linux, how it stands",
            false,
            vec![],
            vec![st("state"), st("state")],
            json!({"said": [said(&["systemctl", "--user", "is-active"], json!([[0, " active \n", ""], [3, "", " Failed to connect to bus \n"]]))]}),
        ),
    ]
}

fn moves() -> Vec<Value> {
    let mv = |old: &str, new: &str| json!({"do": "move_into", "old": format!("<root>/{old}"), "new": format!("<root>/{new}")});
    vec![
        case(
            "move, nothing there",
            true,
            vec![dir("b")],
            vec![mv("a", "b")],
            none(),
        ),
        case(
            "move into none",
            true,
            vec![
                file("a/one", "1"),
                file("a/sub/two", "2"),
                json!({"path": "a", "mode": 0o700}),
            ],
            vec![mv("a", "new/b")],
            none(),
        ),
        case(
            "move into one with the same names",
            true,
            vec![
                file("a/one", "old 1"),
                file("a/two", "old 2"),
                file("b/one", "new 1"),
                file("b/three", "new 3"),
                dir("a/sub"),
            ],
            vec![mv("a", "b")],
            none(),
        ),
        case(
            "move, old is a link to new",
            true,
            vec![file("b/one", "1"), link("a", "<root>/b")],
            vec![mv("a", "b")],
            none(),
        ),
        case(
            "move, new is a link to old",
            true,
            vec![file("a/one", "1"), link("b", "<root>/a")],
            vec![mv("a", "b")],
            none(),
        ),
        case(
            "move, old is a link elsewhere",
            true,
            vec![
                file("elsewhere/one", "1"),
                link("a", "<root>/elsewhere"),
                dir("b"),
            ],
            vec![mv("a", "b")],
            none(),
        ),
    ]
}

/// A made-up agentdeck install: its folder (a Zellij plugin in it), settings, cache, a link in bin, its grant.
fn agentdeck(unit: bool, source_named: &str) -> Vec<Value> {
    let mut v = vec![
        file("home/.local/share/agentdeck/agentdeck", "#!old\n"),
        file("home/.local/share/agentdeck/zellij-jump.wasm", "old wasm"),
        link(
            "home/.local/bin/agentdeck",
            "<root>/home/.local/share/agentdeck/agentdeck",
        ),
        link("home/.local/bin/other", "<root>/elsewhere/other"),
        file(
            "home/.config/agentdeck/config.json",
            &json!({"port": 7790, "source": source_named, "theme": "dark"}).to_string(),
        ),
        file("home/.config/agentdeck/access.json", "{\"token\": \"old\"}"),
        file("home/.cache/agentdeck/summaries.json", "{}"),
        file(
            "home/Library/Caches/org.Zellij-Contributors.Zellij/permissions.kdl",
            "\"<root>/home/.local/share/agentdeck/zellij-jump.wasm\" {\n    ReadApplicationState\n}\n\"/opt/x.wasm\" {\n    WriteToStdin\n}\n",
        ),
        dir("conf"),
    ];
    if unit {
        v.push(file(
            "home/.config/systemd/user/agentdeck.service",
            "[Service]\n",
        ));
    }
    v
}

fn adopts() -> Vec<Value> {
    let ad = |ws: bool| json!({"do": "adopt", "with_service": ws});
    let away = "<root>/home/.local/share/agentdeck";
    vec![
        case(
            "adopt, nothing there",
            true,
            vec![dir("conf")],
            vec![ad(true)],
            none(),
        ),
        case(
            "adopt, its unit, no service",
            false,
            agentdeck(true, away),
            vec![ad(false)],
            none(),
        ),
        case(
            "adopt, its unit, with the service",
            false,
            agentdeck(true, away),
            vec![ad(true)],
            none(),
        ),
        case(
            "adopt, no unit, no service",
            true,
            agentdeck(false, away),
            vec![ad(false)],
            none(),
        ),
        case(
            "adopt, no unit, with the service, settings already here",
            true,
            {
                let mut v = agentdeck(false, away);
                v.push(file("conf/config.json", "{\"port\": 7788}"));
                v
            },
            vec![ad(true)],
            none(),
        ),
        case(
            "adopt, its source is a folder of this program",
            true,
            {
                let mut v = agentdeck(false, "<root>/checkout");
                v.push(file("checkout/sturnus", "#!\n"));
                v
            },
            vec![ad(true)],
            none(),
        ),
    ]
}

fn version_check(ok: bool) -> Value {
    let argv = format!("<root>/{}", share(&format!("versions/{V}/sturnus")));
    if ok {
        said(
            &[&argv, "check"],
            json!([[0, "ok: 3 sessions, 1 groups, 0 messages\n", ""]]),
        )
    } else {
        said(
            &[&argv, "check"],
            json!([[
                1,
                "",
                format!(
                    "Traceback (most recent call last):\n{}\nValueError: the record cannot be read",
                    "  x\n".repeat(600)
                )
            ]]),
        )
    }
}

fn hooks_said() -> Value {
    said(
        &[&format!("<root>/{}", share("current/amail")), "install"],
        json!([[
            0,
            "Claude Code: ~/.claude/settings.json (no status line set)\nCodex: not here\n",
            ""
        ]]),
    )
}

fn installs() -> Vec<Value> {
    let ins = |ws: bool| json!({"do": "install", "src": "<root>/src", "with_service": ws});
    let job = format!("gui/{}/com.giomni.sturnus", unsafe { libc::getuid() });
    let running = said(
        &["launchctl", "print", &job],
        json!([[0, "", ""], [0, "\tstate = running\n", ""]]),
    );
    let alike = json!(["version", "unit", "access"]);
    let mut out = vec![
        case(
            "install, no service, settings there",
            true,
            [
                program_and_source(),
                vec![settings(json!({"port": 7811, "host": "127.0.0.1"}))],
            ]
            .concat(),
            vec![ins(false)],
            json!({"said": [version_check(true), hooks_said()], "alike": alike}),
        ),
        case(
            "install, no service, no settings",
            false,
            program_and_source(),
            vec![ins(false)],
            json!({"said": [version_check(true), hooks_said()], "alike": alike}),
        ),
        // (fixed in 0.45.1: the version's folder is made beside its place and moved in once its check has passed; one
        // that fails is taken away again, where the Python's stays: "check fails" takes it out of the Python's tree.
        // Held by `a_version_s_folder_is_moved_in_only_once_its_check_has_passed` in tests/setup.rs)
        case(
            "install, no service, a check that fails",
            true,
            [program_and_source(), vec![settings(json!({"port": 7811}))]].concat(),
            vec![ins(false)],
            json!({"said": [version_check(false)], "alike": ["version", "unit", "access", "check fails"]}),
        ),
        case(
            "install with the service, mac, no tailscale",
            true,
            [
                program_and_source(),
                vec![
                    settings(json!({"port": 7811, "lock_repos": ["~/proj", "~/gone"]})),
                    dir("home/proj"),
                ],
            ]
            .concat(),
            vec![ins(true)],
            json!({"said": [version_check(true), hooks_said(), running], "alike": alike}),
        ),
        case(
            "install with the service, mac, on a tailnet",
            true,
            [program_and_source(), vec![settings(json!({"port": 7811}))]].concat(),
            vec![ins(true)],
            json!({"said": [version_check(true), hooks_said(), running, on_tailnet()], "tailscale": true, "alike": alike}),
        ),
        // (fixed in 0.45.1: why https could not be set up is on a line of its own, where the Python glues it to the
        // address: "https apart" puts the Python's on its line. Held by
        // `https_that_could_not_be_set_up_is_said_on_a_line_of_its_own` in tests/setup.rs)
        case(
            "install with the service, mac, tailscale refuses",
            true,
            [program_and_source(), vec![settings(json!({"port": 7811}))]].concat(),
            vec![ins(true)],
            json!({"said": [version_check(true), hooks_said(), running,
                            said(&["<root>/no-such/tailscale", "serve"], json!([[1, "", "Access denied: serve config denied\n"]]))],
                   "tailscale": true, "alike": ["version", "unit", "access", "https apart"]}),
        ),
        case(
            "install with the service, linux, it never starts",
            false,
            [
                program_and_source(),
                vec![settings(json!({"port": 7811, "tailnet": false}))],
            ]
            .concat(),
            vec![ins(true)],
            // (fixed in 0.45.1: with the tailnet off the Rust asks Tailscale nothing, where the Python asks `status
            // --json` and throws the answer away: "tailnet off" takes that one ask out of the Python's; held by
            // `with_the_tailnet_off_it_is_not_asked` in the deck's tailnet.rs)
            json!({"said": [version_check(true), hooks_said(), said(&["systemctl", "--user", "is-active"], json!([[3, "activating\n", ""]]))],
                   "tailscale": true, "alike": ["version", "unit", "access", "tailnet off"]}),
        ),
    ];
    // (an install over an install, with three older versions there: the oldest goes, three are kept)
    let mut over = [program_and_source(), vec![settings(json!({"port": 7811}))]].concat();
    for (v, t) in [
        ("0.1.0", 1_600_000_000),
        ("0.2.0", 1_600_100_000),
        ("0.3.0", 1_600_200_000),
    ] {
        over.push(file(&share(&format!("versions/{v}/sturnus")), "old\n"));
        over.push(mtime(&share(&format!("versions/{v}")), t));
    }
    over.push(link(
        &share("current"),
        &format!("<root>/{}", share("versions/0.3.0")),
    ));
    out.push(case(
        "install over an install, versions kept",
        true,
        over,
        vec![ins(true), ins(true)],
        json!({"said": [version_check(true), hooks_said(), running], "alike": alike}),
    ));
    // (from the deck's own copy: no source set; agentdeck there to take over)
    let mut own = [
        program_and_source(),
        vec![settings(json!({"port": 7811}))],
        agentdeck(false, "<root>/home/.local/share/agentdeck"),
    ]
    .concat();
    for f in [
        "web/index.html",
        "zellij-jump.wasm",
        "README.md",
        "terms.py",
    ] {
        own.push(file(&share(&format!("versions/{V}/{f}")), "ours\n"));
    }
    // (the Python reads the version from the folder it installs from; this program has its own)
    own.push(file(
        &share(&format!("versions/{V}/VERSION")),
        &format!("{V}\n"),
    ));
    own.push(link(&share(&format!("versions/{V}/amail")), "sturnus"));
    own.push(json!({"path": share(&format!("versions/{V}/sturnus")), "file": "#!a made-up program\n", "mode": 0o755}));
    out.push(case(
        "install from its own copy, taking over agentdeck",
        true,
        own,
        vec![json!({"do": "install", "src": format!("<root>/{}", share(&format!("versions/{V}"))), "with_service": false})],
        json!({"said": [version_check(true), hooks_said()], "alike": ["unit"]}),
    ));
    out
}

/// A made-up install of this version, with its service, log, links, grants, the hooks of two projects and a page
/// passed on through Tailscale.
fn installed(mac: bool) -> Vec<Value> {
    let unit = if mac {
        "home/Library/LaunchAgents/com.giomni.sturnus.plist"
    } else {
        "home/.config/systemd/user/sturnus.service"
    };
    let grants = if mac {
        "home/Library/Caches/org.Zellij-Contributors.Zellij/permissions.kdl"
    } else {
        "home/.cache/zellij/permissions.kdl"
    };
    vec![
        file(&share(&format!("versions/{V}/sturnus")), "#!\n"),
        link(&share(&format!("versions/{V}/amail")), "sturnus"),
        link(&share("current"), &format!("<root>/{}", share(&format!("versions/{V}")))),
        file(&share("zellij-jump.wasm"), "wasm"),
        link("home/.local/bin/sturnus", &format!("<root>/{}", share("current/sturnus"))),
        link("home/.local/bin/amail", &format!("<root>/{}", share("current/amail"))),
        link("home/.local/bin/other", "/usr/bin/true"),
        file(unit, "<plist/>\n"),
        file("home/Library/Logs/sturnus.log", "log\n"),
        file(grants, &format!("\"<root>/{}\" {{\n    ReadCliPipes\n}}\n\"/opt/x.wasm\" {{\n    WriteToStdin\n}}\n", share("zellij-jump.wasm"))),
        // (fixed in 0.45.1: a hook with amail's command and no comment line, `exec "/usr/bin/python3" "/x/amail"
        // prepush "$@"`, is amail's to the Rust and stays with the Python; and one with amail's comment and a command
        // that is not amail's (`exec x`) is the person's to the Rust and amail's to the Python. Both are out of what
        // is compared: the hook here is the one amail writes, whole. Held by
        // `uninstall_takes_the_hook_amail_wrote_by_its_command` in tests/setup.rs)
        file("home/projects/group/two/.git/hooks/pre-push", "#!/bin/sh\n# amail: refuse a push to a branch another session holds the lock on (amail lock). Without amail: no-op.\n[ -e \"/x/amail\" ] || exit 0\nexec \"/usr/bin/python3\" \"/x/amail\" prepush \"$@\"\n"),
        file("home/projects/three/.git/hooks/pre-push", "#!/bin/sh\n# the person's own\n"),
        file("home/projects/.hidden/.git/hooks/pre-push", "amail prepush\n"),
        settings(json!({"port": 7811, "https": true, "https_port": 7443})),
        file("conf/relays.json", &json!({"http://127.0.0.1:3000": {"q": 23000, "front": 53000, "made": 1}, "http://127.0.0.1:4000": {"q": 24000, "front": 0, "made": 2}}).to_string()),
        file("conf/access.json", "{\"token\": \"t\"}"),
        file("cache/summaries.json", "{}"),
        file("mail/board/a.json", "{}"),
        file("state/tasks.db", "x"),
        file("state/tasks.db-journal", "x"),
        file("state/sessions.db", "x"),
        file("state/sessions.db-wal", "x"),
        dir("elsewhere"),
    ]
}

/// (fixed in 0.45.1: `uninstall --no-service` touches nothing of the service, its file included, and says so in its
/// first line (and in a second, where that file is there, that it starts nothing now), where the Python removes the
/// file and says "service removed": "service kept" sets the Rust's down as the Python's, its unit file seen to be
/// there as it was. Held by
/// `uninstall_with_no_service_leaves_the_service_as_it_is` in tests/setup.rs)
fn uninstalls() -> Vec<Value> {
    let un = |purge: bool, ws: bool| json!({"do": "uninstall", "purge": purge, "with_service": ws});
    let amail = said(
        &[&format!("<root>/{}", share("current/amail")), "uninstall"],
        json!([[0, "Claude Code hooks removed\nCodex hooks removed\n", ""]]),
    );
    let serving = said(
        &["<root>/no-such/tailscale", "serve", "status", "--json"],
        json!([[0, json!({"TCP": {"53000": {"HTTPS": true}}, "Web": {"deck-box.example-tail.ts.net:53000": {"Handlers": {"/": {"Proxy": "http://127.0.0.1:23000"}}}}}).to_string(), ""]]),
    );
    vec![
        case(
            "uninstall with the service, mac",
            true,
            installed(true),
            vec![un(false, true)],
            json!({"said": [amail, serving], "tailscale": true}),
        ),
        case(
            "uninstall with the service, purge, mac",
            true,
            installed(true),
            vec![un(true, true)],
            json!({"said": [amail, serving], "tailscale": true}),
        ),
        case(
            "uninstall, no service, linux",
            false,
            installed(false),
            vec![un(false, false)],
            json!({"said": [amail], "tailscale": true, "alike": ["service kept"]}),
        ),
        case(
            "uninstall, no service, purge, linux",
            false,
            installed(false),
            vec![un(true, false)],
            json!({"said": [amail], "alike": ["service kept"]}),
        ),
        case(
            "uninstall, nothing installed",
            true,
            vec![dir("conf")],
            vec![un(false, true)],
            none(),
        ),
    ]
}

fn newers() -> Vec<Value> {
    let pairs = [
        ("1.2.3", "1.2.2"),
        ("1.10", "1.9"),
        ("1.2", "1.2.0"),
        ("1.2.0", "1.2"),
        ("2", "10"),
        ("0.45.0", "0.45.0"),
        (" 1 .2", "1.1"),
        ("1_0", "9"),
        ("١.٢", "1.1"),
        ("1.a", "1"),
        ("", "1"),
        ("1", "x"),
        ("1..2", "1"),
    ];
    let steps = pairs
        .iter()
        .map(|(a, b)| json!({"do": "newer", "a": a, "b": b}))
        .collect();
    vec![case("newer", true, vec![], steps, none())]
}

fn gits() -> Vec<Value> {
    let gs = |src: Value| json!({"do": "git_source", "src": src});
    let co = |state: &str| json!({"checkout": "co", "version": "0.1.0", "state": state});
    vec![
        case(
            "git_source, none named",
            true,
            vec![],
            vec![gs(Value::Null), gs(json!(""))],
            none(),
        ),
        case(
            "git_source, a plain folder",
            true,
            vec![dir("plain")],
            vec![gs(json!("<root>/plain"))],
            none(),
        ),
        case(
            "git_source, no git",
            true,
            vec![co("clean")],
            vec![gs(json!("<root>/co"))],
            json!({"no_git": true}),
        ),
        case(
            "git_source, uncommitted changes",
            true,
            vec![co("dirty")],
            vec![gs(json!("<root>/co"))],
            none(),
        ),
        case(
            "git_source, no upstream",
            true,
            vec![co("alone")],
            vec![gs(json!("<root>/co"))],
            none(),
        ),
        case(
            "git_source, a pull that goes through",
            true,
            vec![co("behind")],
            vec![gs(json!("<root>/co"))],
            none(),
        ),
        case(
            "git_source, a pull that cannot",
            true,
            vec![co("diverged")],
            vec![gs(json!("<root>/co"))],
            none(),
        ),
    ]
}

const LATEST: &str = "https://api.github.com/repos/ethannortharc/sturnus/releases/latest";

fn release_list(tag: Value, assets: Value) -> Value {
    json!({"body": json!({"tag_name": tag, "assets": assets}).to_string()})
}

fn assets_of(v: &str) -> Value {
    json!([
        {"name": format!("sturnus-{v}.tar.gz"), "browser_download_url": format!("https://example.invalid/sturnus-{v}.tar.gz")},
        {"name": format!("sturnus-{v}.tar.gz.sha256"), "browser_download_url": format!("https://example.invalid/sturnus-{v}.tar.gz.sha256")},
        {"name": "notes.txt", "browser_download_url": "https://example.invalid/notes.txt"},
    ])
}

fn latests() -> Vec<Value> {
    let lr = |cfg: Value| json!({"do": "latest_release", "cfg": cfg});
    let one = |name: &str, answer: Value| {
        case(
            name,
            true,
            vec![],
            vec![lr(json!({}))],
            json!({"fetch": {LATEST: answer}}),
        )
    };
    vec![
        one(
            "latest, good",
            release_list(json!(format!("v{NEW}")), assets_of(NEW)),
        ),
        one(
            "latest, no assets",
            release_list(json!("v1.2.3"), json!([])),
        ),
        one(
            "latest, assets null",
            release_list(json!("1.2.3"), Value::Null),
        ),
        one(
            "latest, no checksum",
            release_list(
                json!("v1.2.3"),
                json!([{"name": "sturnus-1.2.3.tar.gz", "browser_download_url": "https://example.invalid/a"}]),
            ),
        ),
        one(
            "latest, a tag that is no version",
            release_list(json!("nightly"), assets_of("1")),
        ),
        one("latest, no tag", release_list(Value::Null, json!([]))),
        one(
            "latest, a tag that is a number",
            release_list(json!(10), assets_of("10")),
        ),
        one(
            "latest, vv and spaces",
            release_list(json!("vv 1.2"), json!([])),
        ),
        one(
            "latest, an asset that is no object",
            release_list(json!("v1.0"), json!(["sturnus-1.0.tar.gz"])),
        ),
        one("latest, a list", json!({"body": "[1, 2]"})),
        one(
            "latest, no JSON",
            json!({"body": "<html>rate limited</html>"}),
        ),
        one("latest, empty body", json!({"body": ""})),
        one(
            "latest, not found",
            json!({"status": 404, "body": "{\"message\": \"Not Found\"}"}),
        ),
        one(
            "latest, cannot be reached",
            json!({"error": "[Errno 8] nodename nor servname provided, or not known"}),
        ),
        case(
            "latest, another repository from the settings",
            true,
            vec![],
            vec![
                lr(json!({"releases": "someone/fork"})),
                lr(json!({"releases": ""})),
            ],
            json!({"fetch": {"https://api.github.com/repos/someone/fork/releases/latest": release_list(json!("v2.0.0"), assets_of("2.0.0")),
                             LATEST: release_list(json!("v2.0.1"), assets_of("2.0.1"))}}),
        ),
    ]
}

fn fetches(archives: &Value) -> Vec<Value> {
    let tar = format!("https://example.invalid/sturnus-{NEW}.tar.gz");
    let sha = format!("{tar}.sha256");
    let fr = json!({"do": "fetch_release", "v": NEW, "tar": tar, "sha": sha});
    let with = |name: &str, archive: &str, sum: Option<String>| {
        let a = &archives[archive];
        let sum = sum.unwrap_or_else(|| {
            format!("{}  sturnus-{NEW}.tar.gz\n", a["sha256"].as_str().unwrap())
        });
        case(
            name,
            true,
            vec![dir("conf")],
            vec![fr.clone()],
            json!({"fetch": {tar.clone(): {"file": a["path"]}, sha.clone(): {"body": sum}}}),
        )
    };
    let mut out: Vec<Value> = [
        "good", "gnu", "ustar", "global", "nonative", "outside", "dotdot", "absolute", "symlink",
        "hardlink", "device", "fifo", "notgzip", "garbage",
        "notar",
        // (fixed in 0.45.1: "empty", an archive with nothing in it, is refused by the Rust where the Python gives back
        // a folder that is not there; taken out of what is compared, held by
        // `a_release_archive_that_holds_nothing_is_refused` in tests/setup.rs)
    ]
    .iter()
    .map(|n| with(&format!("fetch, {n}"), n, None))
    .collect();
    let good = archives["good"]["sha256"].as_str().unwrap();
    out.push(with(
        "fetch, a wrong checksum",
        "good",
        Some(format!("{}\n", "0".repeat(64))),
    ));
    out.push(with(
        "fetch, the checksum in capitals and alone",
        "good",
        Some(good.to_uppercase()),
    ));
    out.push(with(
        "fetch, an empty checksum file",
        "good",
        Some("  \n".into()),
    ));
    out.push(with(
        "fetch, a checksum that is no hash",
        "good",
        Some("\u{0}".into()),
    ));
    out.push(case(
        "fetch, a checksum file that is no text",
        true,
        vec![],
        vec![fr.clone()],
        json!({"fetch": {tar.clone(): {"file": archives["good"]["path"]}, sha.clone(): {"file": archives["badsha"]["path"]}}}),
    ));
    out.push(case(
        "fetch, the archive not found",
        true,
        vec![],
        vec![fr.clone()],
        json!({"fetch": {tar.clone(): {"status": 404}, sha.clone(): {"body": good}}}),
    ));
    out.push(case(
        "fetch, the checksum cannot be reached",
        true,
        vec![],
        vec![fr.clone()],
        json!({"fetch": {tar.clone(): {"file": archives["good"]["path"]}, sha.clone(): {"error": "timed out"}}}),
    ));
    // (an earlier unpacking of the same version is replaced)
    out.push(case(
        "fetch, over an earlier one",
        true,
        vec![file(&share(&format!("src/sturnus-{NEW}/stale")), "old")],
        vec![fr],
        json!({"fetch": {tar: {"file": archives["good"]["path"]}, sha: {"body": good}}}),
    ));
    out
}

fn upgrades(archives: &Value) -> Vec<Value> {
    let up = |argv: &[&str]| json!({"do": "upgrade", "argv": argv});
    let tar = format!("https://example.invalid/sturnus-{NEW}.tar.gz");
    let sha = format!("{tar}.sha256");
    let good = json!({
        LATEST: release_list(json!(format!("v{NEW}")), assets_of(NEW)),
        tar.clone(): {"file": archives["good"]["path"]},
        sha.clone(): {"body": archives["good"]["sha256"]},
    });
    let current = json!({LATEST: release_list(json!(format!("v{V}")), assets_of(V))});
    let co = |v: &str| json!({"checkout": "co", "version": v, "state": "clean"});
    let src = settings(json!({"source": "<root>/co"}));
    let cargo = json!({"path": "prog/cargo", "file": "#!/bin/sh\nexit 1\n", "mode": 0o755});
    let path = format!("<root>/prog:{}", std::env::var("PATH").unwrap_or_default());
    vec![
        case(
            "upgrade, the release is current",
            true,
            vec![dir("conf")],
            vec![up(&["upgrade"])],
            json!({"fetch": current}),
        ),
        case(
            "upgrade, --force, the release",
            true,
            vec![dir("conf")],
            vec![up(&["upgrade", "--force", "--no-service"])],
            json!({"fetch": current.as_object().unwrap().clone().into_iter().chain([
                (format!("https://example.invalid/sturnus-{V}.tar.gz"), json!({"status": 404}))]).collect::<serde_json::Map<_, _>>()}),
        ),
        case(
            "upgrade, a newer release",
            true,
            vec![dir("conf")],
            vec![up(&["upgrade", "--no-service"])],
            json!({"fetch": good, "alike": ["native"]}),
        ),
        case(
            "upgrade, the release cannot be seen",
            true,
            vec![dir("conf")],
            vec![up(&["upgrade"])],
            json!({"fetch": {LATEST: {"status": 403, "body": "rate limit"}}}),
        ),
        case(
            "upgrade, the release cannot be got",
            true,
            vec![dir("conf")],
            vec![up(&["upgrade"])],
            json!({"fetch": {LATEST: release_list(json!(format!("v{NEW}")), assets_of(NEW)), tar.clone(): {"status": 404}, sha.clone(): {"body": "x"}}}),
        ),
        case(
            "upgrade, a release with a link in it",
            true,
            vec![dir("conf")],
            vec![up(&["upgrade"])],
            json!({"fetch": {LATEST: release_list(json!(format!("v{NEW}")), assets_of(NEW)), tar: {"file": archives["symlink"]["path"]},
                             sha: {"body": archives["symlink"]["sha256"]}}}),
        ),
        case(
            "upgrade, the checkout is current",
            true,
            vec![co("0.1.0"), src.clone(), cargo.clone()],
            vec![up(&["upgrade", "--no-service"])],
            json!({"path": path}),
        ),
        case(
            "upgrade, the checkout is newer",
            true,
            vec![co("99.0.0"), src.clone(), cargo.clone()],
            vec![up(&["upgrade"])],
            json!({"path": path, "alike": ["build"]}),
        ),
        case(
            "upgrade, --force from the checkout",
            true,
            vec![co("0.1.0"), src.clone(), cargo],
            vec![up(&["upgrade", "--force", "--no-service"])],
            json!({"path": path, "alike": ["build"]}),
        ),
        case(
            "upgrade, the checkout's version is no version",
            true,
            vec![co("next"), src],
            vec![up(&["upgrade"])],
            json!({"alike": ["traceback"]}),
        ),
        case(
            "upgrade, --release past a checkout",
            true,
            vec![
                co("99.0.0"),
                settings(json!({"source": "<root>/co", "releases": "someone/fork"})),
            ],
            vec![up(&["upgrade", "--release"])],
            json!({"fetch": {"https://api.github.com/repos/someone/fork/releases/latest": release_list(json!("v0.0.1"), assets_of("0.0.1"))}}),
        ),
    ]
}

fn mains() -> Vec<Value> {
    let m = |argv: &[&str]| json!({"do": "main", "argv": argv});
    vec![
        case(
            "main, install --from and --no-service",
            true,
            [program_and_source(), vec![settings(json!({"port": 7811}))]].concat(),
            vec![m(&["install", "--no-service", "--from", "<root>/src"])],
            json!({"said": [version_check(true), hooks_said()], "alike": ["version", "access", "unit"]}),
        ),
        case(
            "main, install with no folder after --from",
            true,
            program_and_source(),
            vec![m(&["install", "--from"])],
            json!({"alike": ["traceback"]}),
        ),
        case(
            "main, install, a check that fails",
            true,
            [program_and_source(), vec![settings(json!({"port": 7811}))]].concat(),
            vec![m(&["install", "--no-service"])],
            json!({"said": [version_check(false)], "alike": ["version", "check fails"]}),
        ),
        case(
            "main, uninstall --purge --no-service",
            false,
            installed(false),
            vec![m(&["uninstall", "--purge", "--no-service"])],
            json!({"said": [said(&[&format!("<root>/{}", share("current/amail")), "uninstall"], json!([[0, "no hooks found\n", ""]]))],
                   "alike": ["service kept"]}),
        ),
    ]
}

// ---------- made alike ----------

fn rel(e: &Value) -> &str {
    e[0].as_str().unwrap()
}

/// A tree with what differs by decision taken out (and checked, for the Rust's own).
fn alike_tree(tree: &[Value], case: &Value, rust: bool, problems: &mut Vec<String>) -> Vec<Value> {
    let alike: Vec<&str> = case["alike"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    let folder = share(&format!("versions/{V}/"));
    let unit = |p: &str| {
        p.ends_with("LaunchAgents/com.giomni.sturnus.plist")
            || p.ends_with("systemd/user/sturnus.service")
    };
    let mut out = Vec::new();
    // (a release's folder that its archive says is the owner's alone: a Python with no `data` filter, Apple's 3.9.6,
    // keeps the archive's 0700; one with the filter makes it as it makes any folder, and so does the Rust on every
    // machine. The Python's is set down here as the folder beside it, which the archive gives a made folder's mode)
    let closed = format!("{SHARE}/src/sturnus-{NEW}/teams");
    let beside = tree
        .iter()
        .find(|x| rel(x) == format!("{SHARE}/src/sturnus-{NEW}/web"))
        .map(|x| x[2].clone());
    for e in tree {
        let p = rel(e);
        if !rust
            && p == closed
            && e[1] == "d"
            && e[2] == json!(0o700)
            && let Some(mode) = &beside
        {
            out.push(json!([p, "d", mode]));
            continue;
        }
        // (what stands at bin/amail: the Rust's is its own small file, whole and runnable, where the Python's is a
        // link to the version in use; set down here as that link, so that the rest of the folder is compared)
        if rust && p == "home/.local/bin/amail" && e[1] == "f" {
            use sha2::{Digest, Sha256};
            let sum: String = Sha256::digest(sturnus::setup::AMAIL_AT_BIN.as_bytes())
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect();
            if e[2] != json!(0o755) || e[3] != json!(&sum[..16]) {
                problems.push(format!(
                    "{}: bin/amail is not the file that sh and Python both read: {e}",
                    case["name"]
                ));
            }
            out.push(json!([
                p,
                "l",
                format!("<root>/{}", share("current/amail"))
            ]));
            continue;
        }
        // (the test's own checkouts: what git keeps inside them holds the moment of a pull)
        if p.starts_with("co/.git") || p.starts_with("co.git") {
            continue;
        }
        // (on macOS the service's own copy of the program, at the place that stays from version to version: the
        // Python has no such file. Seen to be the program installed, and then not compared)
        if rust && p == share("sturnus") && e[1] == "f" {
            let program = tree.iter().find(|x| rel(x) == "prog/sturnus");
            if case["mac"].as_bool() != Some(true)
                || program.is_some_and(|program| e[3] != program[3] || e[2] != program[2])
            {
                problems.push(format!(
                    "{}: the service's copy is not the program installed, or stands where none is made: {e}",
                    case["name"]
                ));
            }
            continue;
        }
        if alike.contains(&"version")
            && let Some(name) = p.strip_prefix(&folder)
        {
            if rust {
                match name {
                    "sturnus" => {
                        let program = tree.iter().find(|x| rel(x) == "prog/sturnus").unwrap();
                        if e[3] != program[3] || e[2] != program[2] {
                            problems.push(format!(
                                "{}: the version's program is not a copy of the one installed: {e}",
                                case["name"]
                            ));
                        }
                    }
                    "amail" if e[1] != "l" || e[2] != "sturnus" => problems.push(format!(
                        "{}: amail is not a link to sturnus beside it: {e}",
                        case["name"]
                    )),
                    "VERSION" if e[4] != json!(V.len() + 1) => {
                        problems.push(format!("{}: VERSION: {e}", case["name"]))
                    }
                    _ => {}
                }
            }
            if ["sturnus", "amail", "VERSION"].contains(&name) || name.ends_with(".py") {
                continue;
            }
        }
        if alike.contains(&"check fails")
            && !rust
            && (p == folder.trim_end_matches('/') || p.starts_with(&folder))
        {
            continue;
        }
        if alike.contains(&"service kept") && rust && unit(p) {
            if e[1] != "f" || e[4] != json!("<plist/>\n".len()) {
                problems.push(format!(
                    "{}: the service's file is not as it was: {e}",
                    case["name"]
                ));
            }
            continue;
        }
        if alike.contains(&"unit") && unit(p) {
            continue;
        }
        if alike.contains(&"access") && p == "conf/access.json" {
            continue;
        }
        if alike.contains(&"native") && p.contains("/native/") && e[1] == "f" {
            let mut e = e.clone();
            e[2] = json!(0);
            out.push(e);
            continue;
        }
        out.push(e.clone());
    }
    out
}

/// The service's file of each side made alike: the Python's command (its interpreter on its script) and its
/// `PYTHONUTF8` taken out, and the program of the Rust's launchd job (its copy at the place that stays from version
/// to version, which `plists_read` sees to) named as the Python's script is, in the version in use.
fn alike_unit(text: &str) -> String {
    let mut t = text
        .replace("\t\t<key>PYTHONUTF8</key>\n\t\t<string>1</string>\n", "")
        .replace(
            &format!("<string><root>/{}</string>", share("sturnus")),
            &format!("<string><root>/{}</string>", share("current/sturnus")),
        );
    if let Some(i) = t.find("<key>ProgramArguments</key>\n\t<array>\n") {
        let start = i + "<key>ProgramArguments</key>\n\t<array>\n".len();
        let end = start + t[start..].find('\n').unwrap() + 1;
        if t[start..end].contains("python") {
            t.replace_range(start..end, "");
        }
    }
    t.lines()
        .map(|l| {
            if let Some(cmd) = l.strip_prefix("ExecStart=") {
                let words: Vec<&str> = cmd.split(' ').collect();
                format!("ExecStart={}", words[words.len() - 2..].join(" "))
            } else {
                l.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn compare(
    case: &Value,
    i: usize,
    py: &Value,
    rs: &Value,
    roots: (&str, &str),
    problems: &mut Vec<String>,
) {
    let name = format!(
        "{} (step {i}: {})",
        case["name"].as_str().unwrap(),
        case["steps"][i]["do"]
    );
    let alike: Vec<&str> = case["alike"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    let mut py = py.clone();
    let mut rs = rs.clone();
    // (where the Python ends with a traceback, the Rust says it in a line and exits 1)
    if alike.contains(&"traceback") && !py["raised"].is_null() {
        let said = format!("sturnus: {}\n", py["raised"][1].as_str().unwrap());
        py["err"] = json!(format!("{}{said}", py["err"].as_str().unwrap()));
        py["code"] = json!(1);
        py["raised"] = Value::Null;
    }
    if alike.contains(&"build") {
        let ran: Vec<Value> = rs["ran"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| !r[0][0].as_str().unwrap().ends_with("/cargo"))
            .cloned()
            .collect();
        let built = rs["ran"].as_array().unwrap().len() - ran.len();
        if built != 1 {
            problems.push(format!("{name}: cargo was run {built} times"));
        }
        rs["ran"] = json!(ran);
        if let Some(b) = rs["became"].get_mut(0) {
            let program = b[0]
                .as_str()
                .unwrap()
                .replace("/target/release/sturnus", "/sturnus");
            b[0] = json!(program);
        }
    }
    if alike.contains(&"version") {
        // (the check run in the folder made beside the version's place, as the Python's in the version's folder)
        let made = format!("<root>/{}", share(&format!("versions/.{V}.new/sturnus")));
        let at = format!("<root>/{}", share(&format!("versions/{V}/sturnus")));
        for r in rs["ran"].as_array_mut().unwrap() {
            if r[0][0] == json!(made) && r[0][1] == "check" {
                r[0][0] = json!(at);
            }
        }
    }
    if alike.contains(&"https apart") {
        let v = py["value"].as_str().unwrap_or("");
        let glued = ":7811https: not set up (";
        if !v.contains(glued) {
            problems.push(format!(
                "{name}: the Python's https line is no longer glued: {v}"
            ));
        }
        py["value"] = json!(v.replace(glued, ":7811\nhttps: not set up ("));
    }
    for key in ["value", "out"] {
        if let Some(said) = py[key].as_str() {
            py[key] = json!(https_alone(said));
        }
    }
    if name.starts_with("install with the service") {
        // (https is set up before the service is started since 0.72.1, the Python after: what is asked of Tailscale is
        // put behind the rest on both sides. That it comes first is held by `https_is_there_before_the_service_starts`
        // in tests/setup.rs)
        for side in [&mut py, &mut rs] {
            let ran = side["ran"].as_array().cloned().unwrap_or_default();
            let (net, rest): (Vec<_>, Vec<_>) = ran
                .into_iter()
                .partition(|r| r[0][0] == json!("<root>/no-such/tailscale"));
            side["ran"] = json!([rest, net].concat());
        }
    }
    if alike.contains(&"service kept") {
        for key in ["value", "out"] {
            if let Some(t) = rs[key].as_str() {
                if let Some(rest) = t.strip_prefix("service left as it is (--no-service)\n") {
                    // (… and its second line where the service's file is there: that it starts nothing now)
                    let rest = match rest
                        .strip_prefix("its file is still there and starts nothing now: ")
                    {
                        Some(after) => after.split_once('\n').map_or("", |(_, r)| r),
                        None => rest,
                    };
                    rs[key] = json!(format!("service removed\n{rest}"));
                } else if !t.is_empty() {
                    problems.push(format!(
                        "{name}: {key} does not say the service was left: {t}"
                    ));
                }
            }
        }
    }
    if alike.contains(&"tailnet off") {
        let asks = |r: &Value| r[0] == json!(["<root>/no-such/tailscale", "status", "--json"]);
        let ran = py["ran"].as_array().unwrap();
        if ran.iter().filter(|r| asks(r)).count() != 1 {
            problems.push(format!(
                "{name}: the Python did not ask Tailscale once: {ran:?}"
            ));
        }
        py["ran"] = json!(ran.iter().filter(|r| !asks(r)).cloned().collect::<Vec<_>>());
    }
    if alike.contains(&"native")
        && let Some(b) = rs["became"].get_mut(0)
    {
        let p = b[0].as_str().unwrap();
        let native = format!("/native/{}/sturnus", sturnus::setup::platform());
        if !p.ends_with(&native) {
            problems.push(format!("{name}: became {p}"));
        }
        b[0] = json!(p.replace(&native, "/sturnus"));
    }
    for key in [
        "value", "out", "err", "code", "raised", "ran", "slept", "became", "fetched",
    ] {
        if py[key] != rs[key] {
            problems.push(format!(
                "{name}: {key}\n  python: {}\n  rust:   {}",
                py[key], rs[key]
            ));
        }
    }
    let (pt, rt) = (
        alike_tree(py["tree"].as_array().unwrap(), case, false, problems),
        alike_tree(rs["tree"].as_array().unwrap(), case, true, problems),
    );
    if pt != rt {
        let only = |a: &[Value], b: &[Value]| {
            a.iter()
                .filter(|x| !b.contains(x))
                .map(Value::to_string)
                .collect::<Vec<_>>()
        };
        problems.push(format!(
            "{name}: what is left differs\n  only python's: {:?}\n  only rust's:   {:?}",
            only(&pt, &rt),
            only(&rt, &pt)
        ));
    }
    if alike.contains(&"unit") && !alike.contains(&"no unit file") {
        let unit_of = |root: &str| {
            let mac = case["mac"].as_bool().unwrap();
            let p = if mac {
                format!("{root}/home/Library/LaunchAgents/com.giomni.sturnus.plist")
            } else {
                format!("{root}/home/.config/systemd/user/sturnus.service")
            };
            std::fs::read_to_string(&p)
                .ok()
                .map(|t| t.replace(root, "<root>"))
        };
        let (pu, ru) = (
            unit_of(roots.0).map(|t| alike_unit(&t)),
            unit_of(roots.1).map(|t| alike_unit(&t)),
        );
        if pu != ru {
            problems.push(format!(
                "{name}: the service's file\n  python: {pu:?}\n  rust:   {ru:?}"
            ));
        }
    }
    if alike.contains(&"access") {
        // (the token is made by chance: the two files hold the same keys)
        let keys = |root: &str| {
            std::fs::read_to_string(format!("{root}/conf/access.json"))
                .ok()
                .map(|t| {
                    serde_json::from_str::<Value>(&t)
                        .unwrap()
                        .as_object()
                        .unwrap()
                        .keys()
                        .cloned()
                        .collect::<Vec<_>>()
                })
        };
        if keys(roots.0) != keys(roots.1) {
            problems.push(format!(
                "{name}: the access files\n  python: {:?}\n  rust:   {:?}",
                keys(roots.0),
                keys(roots.1)
            ));
        }
    }
}

/// The launchd job of both sides, read by plistlib: every key the same but `ProgramArguments` and
/// `EnvironmentVariables.PYTHONUTF8`.
fn plists_read(base: &Path, roots: &[(String, String)], problems: &mut Vec<String>) {
    for (py_root, rs_root) in roots {
        let read = |root: &str| -> Value {
            let p = format!("{root}/home/Library/LaunchAgents/com.giomni.sturnus.plist");
            serde_json::from_str(side(base, &["-", "readplist", &p]).trim()).unwrap()
        };
        let (mut p, mut r) = (read(py_root), read(rs_root));
        let args = |v: &Value| v["ProgramArguments"].clone();
        let (pa, ra) = (args(&p), args(&r));
        // (the Rust's job runs its own copy of the program, at the place that stays from version to version: macOS
        // keeps what the person allowed a program by the place it is at. The Python's ran the system's interpreter)
        if ra != json!([format!("{rs_root}/{}", share("sturnus")), "serve"]) {
            problems.push(format!("the Rust's job runs {ra}"));
        }
        if pa.as_array().unwrap()[1..]
            != [
                json!(format!("{py_root}/{}", share("current/sturnus"))),
                json!("serve"),
            ]
        {
            problems.push(format!("the Python's job runs {pa}"));
        }
        for v in [&mut p, &mut r] {
            v.as_object_mut().unwrap().remove("ProgramArguments");
        }
        p["EnvironmentVariables"]
            .as_object_mut()
            .unwrap()
            .shift_remove("PYTHONUTF8");
        let named = |v: &Value, root: &str| v.to_string().replace(root, "<root>");
        if named(&p, py_root) != named(&r, rs_root) {
            problems.push(format!(
                "the job read by plistlib\n  python: {p}\n  rust:   {r}"
            ));
        }
    }
}

/// The Python's words with the plain addresses left out after an https one: a deck reached by https says that alone since
/// 0.72.1, as the plain ones only lead to it.
fn https_alone(said: &str) -> String {
    regex::Regex::new(r"(https://\S+)(?:  ·  http://\S+)+")
        .unwrap()
        .replace_all(said, "$1")
        .into_owned()
}

#[test]
fn installing_is_the_python_s_step_for_step() {
    let dir = tempfile::Builder::new()
        .prefix("sturnus-setup-")
        .tempdir()
        .unwrap();
    let base = dir.path().canonicalize().unwrap();
    // (STURNUS_SETUP_KEEP=1: the folder is kept, to be looked at)
    let _kept = std::env::var_os("STURNUS_SETUP_KEEP").map(|_| {
        eprintln!("kept: {}", base.display());
        dir.keep()
    });
    let archives_dir = base.join("archives");
    std::fs::create_dir_all(&archives_dir).unwrap();
    let archives: Value = serde_json::from_str(
        side(
            &base,
            &[
                "-",
                "archives",
                archives_dir.to_str().unwrap(),
                NEW,
                &sturnus::setup::platform(),
            ],
        )
        .trim(),
    )
    .unwrap();
    let mut archives = archives;
    let badsha = archives_dir.join("bad.sha256");
    std::fs::write(&badsha, b"ab\xff\xfe  sturnus.tar.gz\n").unwrap();
    archives["badsha"] = json!({"path": badsha});
    let cases: Vec<Value> = [
        grants(),
        units(),
        services(),
        moves(),
        adopts(),
        installs(),
        uninstalls(),
        newers(),
        gits(),
        latests(),
        fetches(&archives),
        upgrades(&archives),
        mains(),
    ]
    .concat();
    // (each case on two roots, laid alike)
    let mut for_python = Vec::new();
    let mut roots = Vec::new();
    for (i, c) in cases.iter().enumerate() {
        let (p, r) = (base.join(format!("py/{i}")), base.join(format!("rs/{i}")));
        for root in [&p, &r] {
            std::fs::create_dir_all(root).unwrap();
            lay(root.to_str().unwrap(), &c["lay"]);
        }
        let mut c = c.clone();
        c["root"] = json!(p.to_str().unwrap());
        for_python.push(c);
        roots.push((
            p.to_string_lossy().into_owned(),
            r.to_string_lossy().into_owned(),
        ));
    }
    // (both trees laid alike before anything ran)
    let ours = |t: Vec<Value>| -> Vec<Value> {
        t.into_iter()
            .filter(|e| !rel(e).starts_with("co/.git") && !rel(e).starts_with("co.git"))
            .collect()
    };
    for (p, r) in &roots {
        assert!(
            ours(tree(p)) == ours(tree(r)),
            "{p} and {r} laid differently"
        );
    }
    let plan = base.join("cases.json");
    std::fs::write(&plan, serde_json::to_string(&for_python).unwrap()).unwrap();
    let out = base.join("python.json");
    let sturnus_py = reference().join("sturnus");
    side(
        &base,
        &[
            sturnus_py.to_str().unwrap(),
            "run",
            plan.to_str().unwrap(),
            out.to_str().unwrap(),
        ],
    );
    let python: Value = serde_json::from_str(&std::fs::read_to_string(&out).unwrap()).unwrap();
    let mut problems = Vec::new();
    let mut plists = Vec::new();
    let mut steps = 0;
    for (c, (p, r)) in cases.iter().zip(&roots) {
        let (s, rec) = setup_for(c, r);
        let py_steps = python[c["name"].as_str().unwrap()].as_array().unwrap();
        for (i, st) in c["steps"].as_array().unwrap().iter().enumerate() {
            let rs = run_step(&s, st, r, &rec);
            compare(c, i, &py_steps[i], &rs, (p, r), &mut problems);
            steps += 1;
        }
        let alike: Vec<&str> = c["alike"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        if c["mac"].as_bool() == Some(true)
            && alike.contains(&"unit")
            && !alike.contains(&"no unit file")
            && Path::new(&format!(
                "{r}/home/Library/LaunchAgents/com.giomni.sturnus.plist"
            ))
            .exists()
        {
            plists.push((p.clone(), r.clone()));
        }
    }
    plists_read(&base, &plists, &mut problems);
    assert!(
        problems.is_empty(),
        "{} of {steps} steps differ:\n\n{}",
        problems.len(),
        problems.join("\n\n")
    );
    eprintln!(
        "{} cases, {steps} steps, {} property lists read: the same",
        cases.len(),
        plists.len()
    );
}
