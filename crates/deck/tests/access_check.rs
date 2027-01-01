//! The access check (`docs/design/briefs/83-access-check.md`) where its parts meet: what the server answers, as the page
//! shows it (web/check.js, run by node), and the command for the computer one sits at (web/there.sh), run with stand-ins
//! for every program it asks.

mod page;

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, OnceLock};

use serde_json::{Value, json};
use sturnus_deck::access::Access;
use sturnus_deck::tailnet::{Peer, Tailnet};
use sturnus_deck::web::check::{self, Ask};
use sturnus_deck::web::{Req, Web};

const PRINT: &str = "0A:1B:2C:3D:4E:5F:60:71:82:93:A4:B5:C6:D7:E8:F9:0A:1B:2C:3D:4E:5F:60:71:82:93:A4:B5:C6:D7:E8:F9";

fn web_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web")
}

struct Tail;

impl Tailnet for Tail {
    fn this(&self) -> (Option<String>, Option<String>) {
        (
            Some("box.example-net.ts.net".into()),
            Some("me@example.invalid".into()),
        )
    }
    fn ips(&self) -> Vec<String> {
        vec!["100.64.0.9".into()]
    }
    fn login(&self, ip: &str) -> Option<(Option<String>, Option<String>)> {
        (ip == "100.64.0.7").then(|| {
            (
                Some("me@example.invalid".into()),
                Some("their-laptop".into()),
            )
        })
    }
    fn peers(&self) -> Vec<Peer> {
        vec![Peer {
            ips: vec!["100.64.0.7".into()],
            name: "their-laptop".into(),
            os: "macOS".into(),
            direct: true,
            relay: String::new(),
        }]
    }
}

/// A machine whose Tailscale answers, or does not.
struct Said(bool);

impl Ask for Said {
    fn tailscale(&self) -> bool {
        true
    }
    fn serve(&self) -> Option<Value> {
        self.0.then(|| json!({"TCP": {"7443": {"HTTPS": true}}}))
    }
    fn cert(&self, _name: &str, _port: i64) -> Option<String> {
        Some(format!(
            "issuer= /C=US/O=Let's Encrypt/CN=YE1\nnotAfter=Feb 18 08:06:33 2099 GMT\nSHA256 Fingerprint={PRINT}\n"
        ))
    }
    fn disk(&self) -> Option<bool> {
        Some(true)
    }
}

/// What the server answers a browser that is signed in, on another computer or HERE, with MORE headers; STALE: another
/// sign-in stands that nobody used for long.
fn answer(here: bool, serves: bool, stale: bool, more: &[(&str, &str)]) -> Value {
    let dir = tempfile::tempdir().unwrap();
    let (conf, file) = (
        dir.path().join("config.json"),
        dir.path().join("access.json"),
    );
    std::fs::write(&conf, r#"{"port": 7788, "https": true}"#).unwrap();
    let mut access = Access::open(&file).unwrap();
    if stale {
        access.login(&access.token(), "100.64.0.8").0.unwrap();
        let mut d: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        for (_, s) in d["sessions"].as_object_mut().unwrap() {
            s["at"] = json!(s["at"].as_f64().unwrap() - 20.0 * 86400.0);
        }
        d["uses_from"] = json!(1.0);
        std::fs::write(&file, d.to_string()).unwrap();
        access = Access::open(&file).unwrap();
    }
    let access = Arc::new(access);
    let sid = access.login(&access.token(), "x").0.unwrap();
    let tailnet: Arc<dyn Tailnet> = Arc::new(Tail);
    let web = Web::new(access.clone(), tailnet.clone(), web_dir());
    let cfg = Arc::new(sturnus_deck::config::Config::load_at(&conf));
    web.route_exact(
        250,
        "GET",
        "/api/check",
        check::route(cfg, access, tailnet, Arc::new(Said(serves))),
    );
    let cookie = format!("deck={sid}");
    let mut heads = vec![("Host", "127.0.0.1:7788"), ("Cookie", cookie.as_str())];
    if !here {
        heads.extend([
            ("X-Forwarded-Host", "box.example-net.ts.net:7443"),
            ("X-Forwarded-For", "100.64.0.7"),
            ("X-Forwarded-Proto", "https"),
            ("Tailscale-User-Login", "me@example.invalid"),
        ]);
    }
    heads.extend(more);
    let a = web.handle(&Req::new("GET", "/api/check", "127.0.0.1", &heads));
    assert_eq!(a.status, 200);
    serde_json::from_slice(&a.body).unwrap()
}

#[test]
fn the_page_says_what_was_found_and_never_more() {
    let said = json!({
        "far": answer(false, true, false, &[]),
        "here": answer(true, true, false, &[]),
        "dark": answer(false, false, false, &[]),
        "between": answer(false, true, false, &[("Via", "1.1 zq")]),
        "stale": answer(false, true, true, &[]),
    });
    let Some(d) = page::page("check_page.js", json!({"web": web_dir(), "said": said})) else {
        return;
    };
    let head = |name: &str| d[name]["head"][0].as_str().unwrap().to_string();
    let level = |name: &str, id: &str| {
        let rows = d[name]["rows"].as_array().unwrap();
        let hit = rows.iter().find(|r| r[0] == id);
        hit.map(|r| r[1].as_str().unwrap().to_string())
    };
    let html = |name: &str| d[name]["html"].as_str().unwrap().to_string();
    // (in order; on another computer the thirty days are said, and are no fault)
    assert_eq!((head("far"), head("here")), ("ok".into(), "ok".into()));
    assert_eq!(level("far", "stay").as_deref(), Some("info"));
    assert_eq!(level("brief", "stay").as_deref(), Some("ok"));
    assert_eq!(level("here", "stay").as_deref(), Some("info"));
    // (what could not be looked at is not in order, and is said with the number of it)
    assert_eq!(
        (head("dark"), d["dark"]["bad"].as_bool()),
        ("unknown".into(), Some(false))
    );
    assert!(
        d["dark"]["head"][1]
            .as_str()
            .unwrap()
            .contains("1 件没查到")
    );
    // (somebody in between comes first, is open, and shows on the line, beside "Live" and on the desk)
    assert_eq!(head("between"), "bad");
    assert_eq!(d["between"]["rows"][0], json!(["middle", "bad"]));
    assert_eq!(level("between", "line"), None);
    assert!(html("between").contains(r#"data-way="bad""#));
    assert!(html("between").contains(r#"data-lv="bad" data-ck-id="middle" open"#));
    assert!(
        d["between"]["live"]
            .as_str()
            .unwrap()
            .contains("ks-conn risk")
    );
    assert!(
        d["between"]["pill"]
            .as_str()
            .unwrap()
            .contains("data-ck-open")
    );
    assert!(!d["far"]["live"].as_str().unwrap().contains("risk") && d["far"]["pill"] == "");
    assert_eq!((&d["redrawn"], &d["asked"]), (&json!(1), &json!(2)));
    assert_eq!(d["opened"], json!(["opened", "access"]));
    // (what the browser alone knows)
    for (name, id) in [
        ("hop", "hop"),
        ("driven", "driven"),
        ("translated", "translated"),
        ("translated by edge", "translated"),
        ("fetch put in its place", "swapped"),
        ("xhr put in its place", "swapped"),
        ("foreign", "foreign"),
        ("foreign beside", "foreign"),
        ("foreign mark", "foreign"),
    ] {
        assert_eq!(level(name, id).as_deref(), Some("warn"), "{name}");
        assert_eq!(head(name), "warn", "{name}");
        // (and then the page, or the line, is not said to be in order)
        let fine = if id == "hop" { "line" } else { "page" };
        assert!(name == "driven" || level(name, fine).is_none(), "{name}");
        assert_eq!(level("far", id), None);
    }
    // (a browser that does not say how the page came leaves that open; and one that went over to this time only in another
    // tab is not said to stay signed in)
    assert_eq!(level("no hop", "carried").as_deref(), Some("unknown"));
    assert_eq!(head("no hop"), "unknown");
    assert_eq!(level("behind", "stay").as_deref(), Some("warn"));
    assert!(!html("behind").contains("30 天") && html("far").contains("30 天"));
    assert_eq!(level("notify", "notify").as_deref(), Some("info"));
    assert_eq!(
        (level("no hop", "hop"), level("hop here", "hop")),
        (None, None)
    );
    let foreign = html("foreign");
    assert!(foreign.contains("zq-panel") && foreign.contains("chrome-extension:"));
    assert!(!foreign.contains("x-show") && !foreign.contains("font-face"));
    assert!(!foreign.contains("extension://said"));
    // (not reached: said, and nothing of it is in order)
    assert_eq!(
        (head("cut"), &d["cut"]["rows"]),
        ("unknown".into(), &json!([]))
    );
    // (reached before and not now: nothing of what was found then is shown as if it still were; what was bad stays so)
    let lost = &d["reached, then not"];
    assert_eq!(
        (&lost["head"][0], &lost["rows"]),
        (&json!("unknown"), &json!([]))
    );
    assert_eq!((&lost["bad"], &lost["busy"]), (&json!(true), &json!(false)));
    // (found in the one language, and the page is in the other by now)
    assert_eq!(d["another language"], json!([[], "wait", 2]));
    // (a browser that lacks some of what is asked of it: that is not known, the rest is, and it can be asked again)
    let old = &d["an old browser"];
    assert_eq!(level("an old browser", "page").as_deref(), Some("unknown"));
    assert_eq!(
        level("an old browser", "carried").as_deref(),
        Some("unknown")
    );
    assert_eq!(level("an old browser", "line").as_deref(), Some("ok"));
    assert_eq!((&old["busy"], &old["again"]), (&json!(false), &json!(2)));
    // (HTTP/1.1 is a sign and no proof: said as one)
    assert!(html("hop").contains("可能经过别的程序") && html("between").contains("中间有别的程序"));
    // (nobody's name is a part of the page)
    let odd = html("odd");
    assert!(!odd.contains("<img") && !odd.contains("<b>zq") && !odd.contains("zq-<i>"));
    let hanzi = |s: &str| s.chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c));
    assert!(hanzi(&html("far")) && head("english") == "ok");
    // (the command, for the machine that it is; where it does not run there is none)
    let cmd = " unset HISTFILE; curl -fsS 'https://box.example-net.ts.net:7443/there.sh' | sh";
    assert_eq!(d["copied"], cmd);
    assert!(html("here").contains("curl -fsS") && !html("here").contains("HISTFILE"));
    assert!(!html("phone").contains("there.sh") && html("phone").contains("chrome://extensions"));
    // (the sign-ins nobody uses go together, by one request that names each, and the list is drawn again; while it is
    // looked at anew the button does nothing)
    let gone = d["dropped"].as_array().unwrap();
    assert_eq!(gone.len(), 2, "{gone:?}");
    let keys = gone[0][2].as_array().unwrap();
    assert!(gone[0][1] == "drop_idle" && keys.len() == 1 && keys[0].as_str().unwrap().len() > 20);
    assert_eq!(gone[1], "list drawn");
    assert_eq!(d["drop while looking"], json!(true));
    // (over to this time only: what is kept here goes, the other tabs are told, and the page comes anew. What was written
    // and not sent is asked about first; refused, nothing is done)
    let done = json!([
        ["access", "brief", "as-zq", "held still"],
        ["tabs", true, "as-zq"],
        "words cleared",
        "forgot",
        "reload"
    ]);
    assert_eq!(d["over"]["first"], done);
    assert_eq!(d["over unsent"]["first"], json!([]));
    assert_eq!(d["over unsent"]["both"], done);
    assert_eq!(
        d["over refused"]["first"],
        json!([["access", "brief", "as-zq", "held still"], ["toast", false]])
    );
    assert_eq!(d["over refused"]["still"], json!(false));
    // (heard of by the way: said once while something is not sent, and the page comes anew when nothing is)
    assert_eq!(
        d["anew"],
        json!([
            [false, false],
            true,
            ["kept no more", ["toast", false], "reload"]
        ])
    );
    assert_eq!(d["over refused"]["off"], json!(false));
    assert_eq!(
        d["heard"],
        json!([
            ["kept no more"],
            ["kept no more", ["toast", false]],
            ["kept no more", ["toast", false], "reload"]
        ])
    );
    assert_eq!(
        d["written meanwhile"],
        json!([
            [
                ["access", "brief", "as-zq", "held still"],
                ["tabs", true, "as-zq"],
                "kept no more",
                ["toast", false]
            ],
            false,
            ["reload"]
        ])
    );
    // (sent a moment ago: held still until that has an answer; what came back is asked about, though nothing stood there as
    // the button was pressed)
    assert_eq!(d["sending"], json!([true, [], false, false, 5]));
    assert_eq!(
        d["sending for long"],
        json!([true, [["toast", false]], false])
    );
    assert_eq!(
        d["uses"],
        json!([
            [" · 正开着", "zq-by-address"],
            [" · zq before", "zq-device"]
        ])
    );
    assert_eq!(
        d["another language meanwhile"],
        json!([true, "bad", "en", 3])
    );
}

/// Stand-ins for the programs the command asks, one for all: each says what lies under its name in the folder `ZQ_SAYS`,
/// or nothing at all and fails; where that is `REAL`, this machine's own answers. (Made once: macOS looks at every new program before it runs, and takes its time.)
fn stand_ins() -> &'static Path {
    static DIR: OnceLock<tempfile::TempDir> = OnceLock::new();
    let dir = DIR.get_or_init(|| {
        let dir = tempfile::tempdir().unwrap();
        let one = dir.path().join("one");
        std::fs::write(
            &one,
            "#!/bin/sh\nn=${0##*/}\ncase \"$n $*\" in 'ps '*pid=*) sed '/^$/d; =' \"$ZQ_SAYS/ps\" 2>/dev/null | paste -d ' ' - -; exit;; esac\n[ \"$(cat \"$ZQ_SAYS/$n\" 2>/dev/null)\" = REAL ] && exec \"/usr/bin/$n\" \"$@\"\n\
             exec cat \"$ZQ_SAYS/$n\" 2>/dev/null\n",
        )
        .unwrap();
        std::fs::set_permissions(&one, std::fs::Permissions::from_mode(0o755)).unwrap();
        for name in [
            "uname",
            "ps",
            "lsof",
            "scutil",
            "profiles",
            "security",
            "osascript",
            "nc",
            "fdesetup",
            "launchctl",
            "dscacheutil",
            "sqlite3",
            "openssl",
        ] {
            std::os::unix::fs::symlink(&one, dir.path().join(name)).unwrap();
        }
        dir
    });
    dir.path()
}

/// The command as it is handed out for AT, run with a home of its own and stand-ins that say what SAYS has of them.
fn there(at: &str, home: &Path, says: &[(&str, &str)]) -> String {
    let dir = tempfile::tempdir().unwrap();
    // (of two for one program the first holds)
    for (name, text) in says.iter().rev() {
        std::fs::write(dir.path().join(name), format!("{text}\n")).unwrap();
    }
    let script = std::fs::read_to_string(web_dir().join("there.sh"))
        .unwrap()
        .replace("@@AT@@", at)
        .replace("@@PRINT@@", PRINT)
        .replace("@@LANG@@", "en");
    let file = dir.path().join("there.sh");
    std::fs::write(&file, script).unwrap();
    let out = Command::new("/bin/sh")
        .arg(&file)
        .env_clear()
        .env("HOME", home)
        // (as a terminal has it: what sorts and cuts goes by it)
        .env("LANG", "en_US.UTF-8")
        .env("ZQ_SAYS", dir.path())
        .env("PATH", format!("{}:/usr/bin:/bin", stand_ins().display()))
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(err.is_empty(), "{err}");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// What was said of the thing NAME: the word before it.
fn mark(said: &str, name: &str) -> String {
    let hit = said.lines().find(|l| {
        let l = l.trim_start();
        ["DANGER", "LOOK", "?", "ok"].iter().any(|w| {
            l.strip_prefix(w)
                .is_some_and(|r| r.trim_start().starts_with(&format!("{name}  ")))
        })
    });
    let hit = hit.unwrap_or_else(|| panic!("nothing is said of {name} in {said}"));
    hit.split_whitespace().next().unwrap().to_string()
}

const AT: &str = "https://127.0.0.1:1";
const RUNS: &str = "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";
/// What the look at the browsers says of one that runs, and was read, with nothing in it.
const CHROME: &str =
    "asked\napp\tGoogle Chrome\t/Applications/Google Chrome.app\tyes\nread\t-\t-\tGoogle Chrome";
const THINGS: [&str; 11] = [
    "Certificate",
    "Who is connected",
    "Proxy",
    "Root certificates",
    "Key log",
    "How the browser was started",
    "Extensions",
    "Management",
    "Remote control",
    "Disk",
    "Programs that keep things",
];

#[test]
fn the_command_says_nothing_is_in_order_that_it_could_not_look_at() {
    let home = tempfile::tempdir().unwrap();
    // (every program it asks fails)
    let said = there(AT, home.path(), &[("uname", "Darwin")]);
    for name in [
        "Certificate",
        "Who is connected",
        "Proxy",
        "Root certificates",
        "Key log",
        "How the browser was started",
        "Extensions",
        "Management",
        "Disk",
    ] {
        assert_eq!(mark(&said, name), "?", "{name}: {said}");
    }
    assert!(
        said.contains("Remote control, recorders  Not known"),
        "{said}"
    );
    // (another system: it says so and looks at nothing)
    let said = there(AT, home.path(), &[("uname", "Linux")]);
    assert!(
        said.contains("macOS only") && !said.contains("looked at:"),
        "{said}"
    );
}

#[test]
fn the_command_tells_what_is_in_order_from_what_is_not() {
    let home = tempfile::tempdir().unwrap();
    let open = home.path().join("open-by-the-browser");
    std::fs::write(&open, "nothing\n").unwrap();
    let files = format!("p1\ncGoogle Chrome\nf3\naw\nn{}", open.display());
    let fine = [
        ("uname", "Darwin"),
        (
            "ps",
            "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
        ),
        ("lsof", files.as_str()),
        ("scutil", "<dictionary> {\n  HTTPSEnable : 0\n}"),
        ("profiles", "Enrolled via DEP: No\nMDM enrollment: No"),
        // (asked twice, for the machine's and for one's own)
        (
            "security",
            "SecTrustSettingsCopyCertificates: No Trust Settings were found.",
        ),
        ("osascript", CHROME),
        ("fdesetup", "FileVault is On."),
    ];
    let said = there(AT, home.path(), &fine);
    for name in THINGS
        .iter()
        .filter(|n| !["Certificate", "Who is connected"].contains(n))
    {
        assert_eq!(mark(&said, name), "ok", "{name}: {said}");
    }
    assert_eq!(mark(&said, "What is left here"), "ok", "{said}");
    let with = |more: &[(&'static str, &str)]| {
        let mut all: Vec<(&str, &str)> = more.to_vec();
        all.extend(fine);
        there(AT, home.path(), &all)
    };
    let one = |what: &'static str, says: &str| with(&[(what, says)]);
    // (a key log is known by its lines, whatever the file is called)
    std::fs::write(
        &open,
        format!("CLIENT_RANDOM {} {}\n", "0a".repeat(32), "1b".repeat(48)),
    )
    .unwrap();
    assert_eq!(mark(&with(&[]), "Key log"), "DANGER");
    std::fs::write(&open, "nothing\n").unwrap();
    assert_eq!(mark(&one("launchctl", "/tmp/keys"), "Key log"), "LOOK");
    let run = "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";
    for (what, says, name) in [
        ("scutil", "<dictionary> {\n  HTTPSEnable : 1\n  HTTPSProxy : 127.0.0.1\n  HTTPSPort : 8080\n}".to_string(), "Proxy"),
        ("scutil", "<dictionary> {\n  ProxyAutoConfigEnable : 1\n  ProxyAutoConfigURLString : http://zq/p.pac\n}".into(), "Proxy"),
        ("security", "Number of trusted certs = 1\nCert 0: zq inspection".to_string(), "Root certificates"),
        ("ps", format!("{run} --remote-debugging-port=9222"), "How the browser was started"),
        ("osascript", format!("{CHROME}\nusual\town\tzq\tGoogle Chrome · Default"), "Extensions"),
        // (one that sees no page, and sees what the tabs are called)
        ("osascript", format!("{CHROME}\ntitle\town\tzq [tabs]\tGoogle Chrome · Default"), "Extensions"),
        ("profiles", "MDM enrollment: Yes (User Approved)".into(), "Management"),
        ("ps", format!("{run}\n/x/ZscalerTunnel"), "Management"),
        ("ps", format!("{run}\n/x/TeamViewer"), "Remote control"),
        ("nc", String::new(), "Remote control"),
        ("ps", format!("{run}\n/x/Maccy"), "Programs that keep things"),
        ("fdesetup", "FileVault is Off.".into(), "Disk"),
    ] {
        let said = one(what, &says);
        assert_eq!(mark(&said, name), "LOOK", "{name}: {said}");
    }
    // (a browser whose list could not be read makes the whole not known)
    let said = one(
        "osascript",
        &format!("{CHROME}\nunread\t-\t-\tMicrosoft Edge"),
    );
    assert_eq!(mark(&said, "Extensions"), "?");
    // (who else holds a line to that address)
    let line = |c: &str| format!("p1\n{c}\nf3\naw\nn10.0.0.2:5000->127.0.0.1:1");
    for (held, is) in [
        ("cGoogle Chrome", "ok"),
        (
            "cGoogle Chrome\nn10.0.0.2:5000->127.0.0.1:1\np2\nczqproxy",
            "LOOK",
        ),
    ] {
        let said = with(&[
            ("lsof", &line(held)),
            ("dscacheutil", "name: x\nip_address: 127.0.0.1"),
        ]);
        assert_eq!(mark(&said, "Who is connected"), is, "{said}");
    }
}

/// The certificate this command is shown is not the one the browser is, where something may stand between the two.
#[test]
fn the_command_takes_no_certificate_for_the_browsers_own_while_a_proxy_may_be_there() {
    let home = tempfile::tempdir().unwrap();
    let shown = |print: &str| format!("issuer=C = US, O = Zq, CN = Z1\nsha256 Fingerprint={print}");
    let (right, other) = (shown(PRINT), shown(&PRINT.replace("0A", "0B")));
    let none = "SecTrustSettingsCopyCertificates: No Trust Settings were found.";
    let (off, auto) = (
        "<dictionary> {\n  HTTPSEnable : 0\n}",
        "<dictionary> {\n  ProxyAutoDiscoveryEnable : 1\n}",
    );
    let on = "<dictionary> {\n  HTTPSEnable : 1\n  HTTPSProxy : 127.0.0.1\n  HTTPSPort : 8080\n}";
    for (cert, proxy, roots, is) in [
        (&right, off, none, "ok"),
        (&right, on, none, "?"),
        (&right, auto, none, "?"),
        (
            &right,
            off,
            "Number of trusted certs = 1\nCert 0: zq inspection",
            "?",
        ),
        (&right, off, "", "?"),
        (&right, "", none, "?"),
        (&other, off, none, "DANGER"),
    ] {
        let said = there(
            AT,
            home.path(),
            &[
                ("uname", "Darwin"),
                ("openssl", cert),
                ("scutil", proxy),
                ("security", roots),
                ("nc", ""),
            ],
        );
        assert_eq!(mark(&said, "Certificate"), is, "{proxy} {roots}: {said}");
        // (what to hold it against is given where the person has to look)
        assert_eq!(said.contains(PRINT), is == "?", "{said}");
    }
    // (not over https, or of no address at all: said, and not left out)
    for (at, is) in [("http://100.64.0.9:7788", "LOOK"), ("", "?")] {
        assert_eq!(
            mark(
                &there(at, home.path(), &[("uname", "Darwin")]),
                "Certificate"
            ),
            is
        );
    }
}

/// The files under DIR, each with how long it is.
fn files_in(dir: &Path) -> Vec<(PathBuf, u64)> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let (at, m) = (e.path(), e.metadata().unwrap());
        if m.is_dir() {
            out.extend(files_in(&at));
        } else {
            out.push((at, m.len()));
        }
    }
    out.sort();
    out
}

/// A folder or file of the test's that nobody may open while this lives.
struct Shut<'a>(&'a Path, u32);

impl<'a> Shut<'a> {
    fn new(at: &'a Path) -> Shut<'a> {
        let was = std::fs::metadata(at).unwrap().permissions().mode();
        std::fs::set_permissions(at, std::fs::Permissions::from_mode(0o000)).unwrap();
        Shut(at, was & 0o777)
    }
}

impl Drop for Shut<'_> {
    fn drop(&mut self) {
        let _ = std::fs::set_permissions(self.0, std::fs::Permissions::from_mode(self.1));
    }
}

/// A file a browser writes that is not opened here is not said to be no key log.
#[test]
fn the_command_names_each_file_it_did_not_open() {
    let home = tempfile::tempdir().unwrap();
    let inside = home.path().join("some/folder");
    std::fs::create_dir_all(&inside).unwrap();
    std::fs::create_dir(home.path().join("Documents")).unwrap();
    let (file, kept) = (
        inside.join("keys-of-zq"),
        home.path().join("Documents/keys-of-zq"),
    );
    for f in [&file, &kept] {
        std::fs::write(
            f,
            format!("CLIENT_RANDOM {} {}\n", "0a".repeat(32), "1b".repeat(48)),
        )
        .unwrap();
    }
    let run = |at: &str| {
        let lsof = format!("p1\nf3\naw\ntREG\nn{at}");
        let says = [
            ("uname", "Darwin"),
            ("ps", RUNS),
            ("lsof", lsof.as_str()),
            ("osascript", CHROME),
        ];
        there(AT, home.path(), &says)
    };
    let of = |p: &Path| run(&p.display().to_string());
    assert_eq!(mark(&of(&file), "Key log"), "DANGER");
    // (macOS would ask the person before one there is opened; one whose name `lsof` could not write is not found by it)
    for at in [
        kept.display().to_string(),
        format!("{}/\\xe6\\x97", inside.display()),
    ] {
        let said = run(&at);
        assert!(
            mark(&said, "Key log") == "?" && said.contains(&at),
            "{said}"
        );
    }
    // (taken away again: nobody else can read it. And what is no file is none)
    assert_eq!(mark(&of(&inside.join("gone")), "Key log"), "ok");
    assert_eq!(mark(&of(&inside.join("gone/deeper")), "Key log"), "ok");
    // SAFETY: geteuid cannot fail. (root reads what nobody may)
    if unsafe { libc::geteuid() } != 0 {
        for shut in [file.as_path(), &inside, &home.path().join("some")] {
            let _held = Shut::new(shut);
            let said = of(&file);
            assert!(
                mark(&said, "Key log") == "?" && said.contains("keys-of-zq"),
                "{said}"
            );
        }
    }
}

/// An application of the test's own under DIR, that opens addresses of these SCHEMES: the path of its program.
#[cfg(target_os = "macos")]
fn an_app(dir: &Path, name: &str, exe: &str, schemes: &[&str]) -> String {
    let at = dir.join(format!("{name}.app/Contents"));
    std::fs::create_dir_all(at.join("MacOS")).unwrap();
    let list: String = schemes
        .iter()
        .map(|s| format!("<string>{s}</string>"))
        .collect();
    let plist = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?><plist version=\"1.0\"><dict><key>CFBundleURLTypes</key><array><dict>\
         <key>CFBundleURLSchemes</key><array>{list}</array></dict></array></dict></plist>"
    );
    std::fs::write(at.join("Info.plist"), plist).unwrap();
    at.join("MacOS").join(exe).display().to_string()
}

/// Whatever browser runs and was not read is named, however it is called and started: then nothing is in order.
#[cfg(target_os = "macos")]
#[test]
fn the_command_takes_no_browser_it_did_not_read_for_a_clean_one() {
    let home = tempfile::tempdir().unwrap();
    let support = home.path().join("Library/Application Support");
    let chrome = support.join("Google/Chrome");
    std::fs::create_dir_all(chrome.join("Default")).unwrap();
    std::fs::write(chrome.join("Default/Preferences"), "{}").unwrap();
    let run = |ps: &str| {
        let says = [
            ("uname", "Darwin"),
            ("ps", ps),
            ("osascript", "REAL"),
            ("sqlite3", "REAL"),
        ];
        there("https://box.example-net.ts.net:7443", home.path(), &says)
    };
    let was = files_in(home.path());
    let both = ["Extensions", "What is left here"];
    let said = run(RUNS);
    for name in both {
        assert_eq!(mark(&said, name), "ok", "{name}: {said}");
    }
    // (it reads, and makes nothing: `sqlite3` would, of a history that is not there)
    assert_eq!(files_in(home.path()), was);
    let apps = home.path().join("Apps");
    let wolf = an_app(&apps, "ZqWolf", "zqwolf", &["http", "HTTPS"]);
    let none = an_app(&apps, "ZqMail", "zqmail", &["mailto"]);
    // (nor is a command that only names an application one)
    for other in [
        none,
        "/bin/sh -c /Applications/ZqGone.app/Contents/MacOS/zqgone".into(),
    ] {
        assert_eq!(
            mark(&run(&format!("{RUNS}\n{other}")), "Extensions"),
            "ok",
            "{other}"
        );
    }
    let fox = "/Applications/Firefox.app/Contents/MacOS/firefox";
    for (other, called) in [
        (wolf.clone(), "ZqWolf"),
        (format!("{wolf} --some=thing"), "ZqWolf"),
        // (one that says nothing of itself)
        (
            "/Applications/ZqGone.app/Contents/MacOS/zqgone".into(),
            "ZqGone",
        ),
        (
            "/System/Cryptexes/App/System/Applications/Safari.app/Contents/MacOS/Safari".into(),
            "Safari",
        ),
        (
            "/Applications/Google Chrome Beta.app/Contents/MacOS/Google Chrome Beta".into(),
            "Google Chrome Beta",
        ),
        (
            format!("{RUNS} --user-data-dir=/Users/Shared/zq --other"),
            "Google Chrome (with a folder of its own)",
        ),
        (
            format!(
                "{RUNS} --user-data-dir={}/Google/Chrome-Zq",
                support.display()
            ),
            "Google Chrome (with a folder of its own)",
        ),
        (fox.into(), "Firefox"),
        (
            format!("{fox} --profile /Users/Shared/zq"),
            "Firefox (with a folder of its own)",
        ),
        (
            format!("{fox} -profile /Users/Shared/zq"),
            "Firefox (with a folder of its own)",
        ),
    ] {
        let said = run(&format!("{RUNS}\n{other}"));
        for name in both {
            assert_eq!(mark(&said, name), "?", "{name} {other}: {said}");
        }
        assert!(said.lines().any(|l| l.trim() == called), "{called}: {said}");
    }
    // (the folder it has anyway, named)
    let same = format!("{RUNS} --user-data-dir={} --other", chrome.display());
    assert_eq!(mark(&run(&same), "Extensions"), "ok");
    // (a profile by any name is read; one with a list of its own and no more, too)
    std::fs::create_dir(chrome.join("Work")).unwrap();
    let all = json!({"extensions": {"settings": {"a": {"path": "/none", "location": 1, "manifest": {"name": "zq-work"},
        "active_permissions": {"explicit_host": ["<all_urls>"]}}}}});
    std::fs::write(chrome.join("Work/Secure Preferences"), all.to_string()).unwrap();
    assert!(run(RUNS).contains("zq-work"));
    std::fs::remove_dir_all(chrome.join("Work")).unwrap();
    // SAFETY: geteuid cannot fail. (root reads what nobody may)
    if unsafe { libc::geteuid() } != 0 {
        let edge = support.join("Microsoft Edge");
        std::fs::create_dir_all(edge.join("Default")).unwrap();
        std::fs::write(edge.join("Default/Preferences"), "{}").unwrap();
        for shut in [edge.as_path(), &edge.join("Default")] {
            let _held = Shut::new(shut);
            let said = run(RUNS);
            for name in both {
                assert!(
                    mark(&said, name) == "?" && said.contains("Microsoft Edge"),
                    "{name}: {said}"
                );
            }
        }
    }
}

/// No name, and nothing a browser was started with, takes what else was found out of the list.
#[cfg(target_os = "macos")]
#[test]
fn the_command_loses_nothing_over_an_odd_name() {
    let home = tempfile::tempdir().unwrap();
    let support = home.path().join("Library/Application Support");
    let (chrome, edge) = (
        support.join("Google/Chrome/Default"),
        support.join("Microsoft Edge/Default"),
    );
    let guarded = home.path().join("Documents/own");
    for dir in [&chrome, &edge, &guarded] {
        std::fs::create_dir_all(dir).unwrap();
    }
    std::fs::write(edge.join("Preferences"), "{}").unwrap();
    std::fs::write(guarded.join("manifest.json"), r#"{"name": "zq-opened"}"#).unwrap();
    let run = |ps: &str| {
        let says = [
            ("uname", "Darwin"),
            ("ps", ps),
            ("osascript", "REAL"),
            ("sqlite3", "REAL"),
        ];
        there("https://box.example-net.ts.net:7443", home.path(), &says)
    };
    // (cut at sixty, this one ends in the middle of a sign that is two halves; a list with half a one in it is no text to
    // `sort`)
    let long = format!("{}\u{1f600} and more", "a".repeat(59));
    let one = |path: &str, name: Option<&str>| {
        json!({"path": path, "location": 1, "manifest": name.map(|n| json!({"name": n})),
            "active_permissions": {"explicit_host": ["<all_urls>"]}})
    };
    let settings = json!({"a": one("/none", Some(&long)), "b": one("/none", Some("zq-plain")),
        "zq-by-id": one(guarded.to_str().unwrap(), None)});
    let all = json!({"extensions": {"settings": settings}});
    std::fs::write(chrome.join("Preferences"), all.to_string()).unwrap();
    let said = run(RUNS);
    assert!(
        said.contains("3 may read") && said.contains("zq-plain"),
        "{said}"
    );
    assert!(
        said.contains(&format!("{}\u{1f600}", "a".repeat(59))),
        "{said}"
    );
    // (the system asks the person before a file of theirs in there is opened: it is not)
    assert!(
        said.contains("zq-by-id") && !said.contains("zq-opened"),
        "{said}"
    );
    // (of how it was started, what is given to it names another application)
    let edge = "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge";
    let odd =
        "--remote-debugging-port=9222 --load-extension=/Applications/Zq.app/Contents/Resources/x";
    let said = run(&format!("{edge}\n{RUNS} {odd}"));
    assert_eq!(mark(&said, "How the browser was started"), "LOOK", "{said}");
    assert!(odd.split(' ').all(|o| said.contains(o)), "{said}");
    // (its helper is started with much, and is not the browser)
    let helper = format!(
        "/Applications/Google Chrome.app/Contents/Frameworks/Zq Helper.app/Contents/MacOS/Zq Helper {odd}"
    );
    assert_eq!(
        mark(
            &run(&format!("{RUNS}\n{helper}")),
            "How the browser was started"
        ),
        "ok"
    );
}

/// What Firefox gave an extension besides is in a file of its own: without it nothing is said of private windows, nor that
/// none may read the page.
#[cfg(target_os = "macos")]
#[test]
fn the_command_says_what_firefox_gave_is_not_known_where_it_is_not() {
    let home = tempfile::tempdir().unwrap();
    let at = home
        .path()
        .join("Library/Application Support/Firefox/Profiles/zq.default");
    std::fs::create_dir_all(&at).unwrap();
    let write = |origins: &[&str]| {
        let addons = json!({"addons": [{"id": "zq", "type": "extension", "active": true, "location": "app-profile",
            "defaultLocale": {"name": "zq-fox"}, "userPermissions": {"origins": origins, "permissions": []}}]});
        std::fs::write(at.join("extensions.json"), addons.to_string()).unwrap();
    };
    let run = || {
        let fox = "/Applications/Firefox.app/Contents/MacOS/firefox";
        let says = [
            ("uname", "Darwin"),
            ("ps", fox),
            ("osascript", "REAL"),
            ("sqlite3", "REAL"),
        ];
        there("https://box.example-net.ts.net:7443", home.path(), &says)
    };
    write(&["<all_urls>"]);
    let said = run();
    assert_eq!(mark(&said, "Extensions"), "LOOK");
    assert!(said.contains("[in private windows: not known]"), "{said}");
    assert!(
        !said.contains("None of them runs in a private window"),
        "{said}"
    );
    write(&[]);
    assert_eq!(mark(&run(), "Extensions"), "?");
    // (there, and nothing was given)
    std::fs::write(at.join("extension-preferences.json"), "{}").unwrap();
    assert_eq!(mark(&run(), "Extensions"), "ok");
    write(&["<all_urls>"]);
    assert!(run().contains("None of them runs in a private window"));
    // (another browser whose program has the same name)
    let says = [
        ("uname", "Darwin"),
        ("ps", "/Applications/Tor Browser.app/Contents/MacOS/firefox"),
        ("osascript", "REAL"),
    ];
    let said = there("https://box.example-net.ts.net:7443", home.path(), &says);
    assert!(said.lines().any(|l| l.trim() == "Tor Browser"), "{said}");
    // (an address given by the person, that the extension did not ask for from the start)
    write(&[]);
    let given = json!({"zq": {"permissions": [], "origins": ["https://*.ts.net/*"]}});
    std::fs::write(at.join("extension-preferences.json"), given.to_string()).unwrap();
    assert_eq!(mark(&run(), "Extensions"), "LOOK");
}

/// What a browser that runs wrote last is beside its history yet, and counts.
#[test]
fn the_command_finds_the_address_a_browser_wrote_just_now() {
    let home = tempfile::tempdir().unwrap();
    let at = home
        .path()
        .join("Library/Application Support/Google/Chrome/Default");
    std::fs::create_dir_all(&at).unwrap();
    std::fs::write(at.join("Preferences"), "{}").unwrap();
    std::fs::write(at.join("History"), "").unwrap();
    let look = |says: &str| {
        there(
            "https://box.example-net.ts.net:7443",
            home.path(),
            &[
                ("uname", "Darwin"),
                ("osascript", CHROME),
                ("sqlite3", says),
            ],
        )
    };
    assert_eq!(mark(&look("0"), "What is left here"), "ok");
    // (a history that cannot be read is not an empty one)
    assert_eq!(mark(&look(""), "What is left here"), "?");
    std::fs::write(
        at.join("History-wal"),
        b"\x00\x01https://box.example-net.ts.net:7443/\x00",
    )
    .unwrap();
    let said = look("0");
    assert_eq!(mark(&said, "What is left here"), "LOOK");
    assert!(said.contains("opened just now"), "{said}");
}

/// Which extensions may read the page, by the browsers' own files, read by the script as macOS runs it.
#[cfg(target_os = "macos")]
#[test]
fn the_command_knows_each_extension_that_may_read_the_page() {
    let home = tempfile::tempdir().unwrap();
    let support = home.path().join("Library/Application Support");
    let at = support.join("Google/Chrome/Default");
    std::fs::create_dir_all(&at).unwrap();
    let one = |name: &str, more: Value| {
        let mut x =
            json!({"path": format!("/none/{name}"), "location": 1, "manifest": {"name": name}});
        x.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        x
    };
    let hosts = |l: &[&str]| json!({"active_permissions": {"explicit_host": l}});
    let list = json!({
        "a": one("zq-all", hosts(&["<all_urls>"])),
        "b": one("zq-net", hosts(&["https://*.ts.net/*"])),
        "c": one("zq-host", hosts(&["https://box.example-net.ts.net:7443/*"])),
        "d": one("zq-script", json!({"active_permissions": {"scriptable_host": ["*://*/*"]}, "incognito": true})),
        "e": one("zq-debugger", json!({"active_permissions": {"api": ["debugger", "storage"]}})),
        "f": one("zq-elsewhere", hosts(&["https://*.example.org/*", "https://sts.net/*"])),
        "g": one("zq-off", json!({"active_permissions": {"explicit_host": ["<all_urls>"]}, "disable_reasons": [1]})),
        "h": one("zq-forced\u{1b}[2J", json!({"active_permissions": {"explicit_host": ["<all_urls>"]}, "location": 7})),
    });
    std::fs::write(at.join("Preferences"), "{}").unwrap();
    std::fs::write(
        at.join("Secure Preferences"),
        json!({"extensions": {"settings": list}}).to_string(),
    )
    .unwrap();
    let fox = support.join("Firefox/Profiles/zq.default");
    std::fs::create_dir_all(&fox).unwrap();
    let addon = |id: &str, origin: &str| {
        json!({"id": id, "type": "extension", "active": true, "location": "app-profile",
        "defaultLocale": {"name": id}, "userPermissions": {"origins": [origin], "permissions": []}})
    };
    let addons = json!({"addons": [addon("zq-fox", "<all_urls>"), addon("zq-fox-private", "*://*.ts.net/*"), addon("zq-fox-elsewhere", "https://example.org/*")]});
    std::fs::write(fox.join("extensions.json"), addons.to_string()).unwrap();
    std::fs::write(fox.join("extension-preferences.json"),
        json!({"zq-fox-private": {"permissions": ["internal:privateBrowsingAllowed"], "origins": []}}).to_string()).unwrap();
    let look = || {
        there(
            "https://box.example-net.ts.net:7443",
            home.path(),
            &[("uname", "Darwin"), ("ps", RUNS), ("osascript", "REAL")],
        )
    };
    let said = look();
    assert_eq!(mark(&said, "Extensions"), "LOOK", "{said}");
    for (name, more) in [
        ("zq-all", ""),
        ("zq-net", ""),
        ("zq-host", ""),
        ("zq-script", "[in private windows too]"),
        ("zq-debugger", "[debugger]"),
        ("zq-forced", "[installed by an administrator]"),
        ("zq-fox ", ""),
        ("zq-fox-private", "[in private windows too]"),
    ] {
        let line = said.lines().find(|l| l.trim_start().starts_with(name));
        let line = line.unwrap_or_else(|| panic!("nothing of {name} in {said}"));
        assert!(
            line.contains(more) && (!more.is_empty() || !line.contains('[')),
            "{line}"
        );
    }
    assert!(
        !said.contains("elsewhere") && !said.contains("zq-off") && !said.contains('\u{1b}'),
        "{said}"
    );
    // (a list that is there and cannot be read is no empty one)
    std::fs::remove_dir_all(support.join("Firefox")).unwrap();
    std::fs::write(at.join("Secure Preferences"), "{not").unwrap();
    assert_eq!(mark(&look(), "Extensions"), "?");
}

#[test]
fn the_command_only_reads() {
    let script = std::fs::read_to_string(web_dir().join("there.sh")).unwrap();
    for (i, l) in script.lines().enumerate() {
        let code = l.trim_start();
        if code.starts_with('#') {
            continue;
        }
        // (what it writes goes to the screen: the one place else is nowhere)
        let to = code
            .replace("2>/dev/null", "")
            .replace(">/dev/null", "")
            .replace("2>&1", "");
        assert!(
            !to.contains(">>") && !to.contains("> \"$") && !to.contains(">\"$"),
            "{}: {l}",
            i + 1
        );
        for word in [
            "rm ",
            "mv ",
            "tee ",
            "curl ",
            "sudo ",
            "defaults write",
            "mktemp",
            "touch ",
            "kill ",
        ] {
            assert!(
                !code.contains(&format!(" {word}")) && !code.starts_with(word),
                "{}: {l}",
                i + 1
            );
        }
    }
    for mark in ["@@AT@@", "@@PRINT@@", "@@LANG@@"] {
        assert_eq!(script.matches(mark).count(), 1, "{mark}");
    }
    // (run by `sh` from a pipe: nothing runs before the whole of it is there)
    assert_eq!(script.trim_end().lines().last(), Some("main </dev/null"));
}
