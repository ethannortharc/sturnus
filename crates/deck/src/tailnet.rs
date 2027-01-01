//! This machine on its tailnet: its name, its owner, and whose device an address is. (`sturnus`: `tailscale`,
//! `tailnet_self`, `tailnet_login`, `TAILNET`.) Asked of the `tailscale` command, and looked up again every few
//! minutes.

use std::collections::HashMap;
use std::net::IpAddr;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::Value;
use sturnus_base::{now, py};

/// A device of the tailnet, and how this machine's line to it is now.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Peer {
    pub ips: Vec<String>,
    pub name: String,
    pub os: String,
    /// Straight from machine to machine; else by a relay of Tailscale's, where one is named.
    pub direct: bool,
    pub relay: String,
}

/// What the gate needs to know of the tailnet. (A trait so that the gate is tested with no Tailscale.)
pub trait Tailnet: Send + Sync {
    /// This machine's tailnet name and its owner's login, or none.
    fn this(&self) -> (Option<String>, Option<String>);
    /// This machine's tailnet addresses (IPv4).
    fn ips(&self) -> Vec<String>;
    /// Whose device a tailnet address is: (the login, the device's name); none for an address that is no tailnet's.
    fn login(&self, ip: &str) -> Option<(Option<String>, Option<String>)>;
    /// The other devices of the tailnet, as they are now.
    fn peers(&self) -> Vec<Peer> {
        Vec::new()
    }
    /// What is known of this machine is asked anew at the next asking (`_tailnet['at'] = 0`).
    fn forget(&self) {}
}

/// Whether the settings let the tailnet in (`cfg.get('tailnet', True)`).
pub fn wanted(cfg: &Value) -> bool {
    cfg.get("tailnet").is_none_or(py::truthy)
}

/// Whether the deck listens where Tailscale hands https on to, 127.0.0.1 (`serve_https`). Set to listen at one other
/// address alone, it is reached there only, in the plain; and `[::]` has 127.0.0.1 with it on some systems only.
pub fn at_loopback(cfg: &Value) -> bool {
    let host = cfg.get("host").filter(|h| !h.is_null()).map(py::py_str);
    host.is_none_or(|h| ["127.0.0.1", "0.0.0.0"].contains(&h.as_str()))
}

/// Whether the deck is to be had by https on the tailnet: the settings have it, and it gets to the deck.
pub fn by_https(cfg: &Value) -> bool {
    py::truthy(py::get(cfg, "https")) && at_loopback(cfg)
}

/// The deck's addresses on the tailnet by this machine's name: the https one when the settings have it, and the
/// plain one by the short name.
fn named(cfg: &Value, name: &str) -> (Option<String>, String) {
    let port = |key: &str, usual: &str| cfg.get(key).map_or_else(|| usual.to_string(), py::py_str);
    let https = by_https(cfg).then(|| format!("https://{name}:{}", port("https_port", "7443")));
    let short = name.split('.').next().unwrap_or("");
    (https, format!("http://{short}:{}", port("port", "None")))
}

/// This deck's https address on the tailnet: none where it has none (`by_https`), '' where it has one and this machine's
/// name is not known now (Tailscale does not answer). Whoever comes over the tailnet by plain http is sent
/// there, and answered nothing else (`Web::moved`).
pub fn https_url(cfg: &Value, tailnet: &dyn Tailnet) -> Option<String> {
    if !by_https(cfg) {
        return None;
    }
    let name = tailnet.this().0.filter(|n| !n.is_empty());
    Some(
        name.and_then(|name| named(cfg, &name).0)
            .unwrap_or_default(),
    )
}

/// The address a phone reaches this deck at: its tailnet address by this machine's name (https when it has one), as
/// the phone is paired with; '' for a machine that is on no tailnet. CFG: the settings. (Also where a push to the
/// phone leads, `sturnus_push`.)
pub fn phone_url(cfg: &Value, tailnet: &dyn Tailnet) -> String {
    // (the setting first: with the tailnet off it is not asked. Fixed in 0.45.1, the Python asked and then threw the
    // answer away)
    let name = wanted(cfg).then(|| tailnet.this().0).flatten();
    let Some(name) = name.filter(|n| !n.is_empty()) else {
        return String::new();
    };
    let (https, plain) = named(cfg, &name);
    https.unwrap_or(plain)
}

/// What the phone opens to pair: this deck's tailnet address (https when it has one) and the link a camera opens
/// the app with; two empty texts for a machine that is on no tailnet. (`pair_link`.) CFG: the settings.
pub fn pair_link(cfg: &Value, tailnet: &dyn Tailnet, code: &str) -> (String, String) {
    // (the setting first: with the tailnet off it is not asked. Fixed in 0.45.1, the Python asked and then threw the
    // answer away)
    let name = wanted(cfg).then(|| tailnet.this().0).flatten();
    let Some(name) = name.filter(|n| !n.is_empty()) else {
        return (String::new(), String::new());
    };
    let (https, plain) = named(cfg, &name);
    let url = https.unwrap_or(plain);
    let short = name.split('.').next().unwrap_or("");
    let link = format!(
        "sturnus://pair?url={}&code={code}&name={}",
        py::url_quote(&url, ""),
        py::url_quote(short, "")
    );
    (url, link)
}

/// Every address the deck is reached at over the tailnet, in one line; '' with none. (`tailnet_urls`.) With https that is
/// the one: what comes to the plain ones is sent on to it.
pub fn tailnet_urls(cfg: &Value, tailnet: &dyn Tailnet) -> String {
    // (the setting first, as in `pair_link`)
    let name = wanted(cfg).then(|| tailnet.this().0).flatten();
    let Some(name) = name.filter(|n| !n.is_empty()) else {
        return String::new();
    };
    let (https, plain) = named(cfg, &name);
    if let Some(https) = https {
        return https;
    }
    let port = py::py_str(py::get(cfg, "port"));
    let mut all = vec![plain];
    all.extend(tailnet.ips().iter().map(|ip| format!("http://{ip}:{port}")));
    all.join("  ·  ")
}

/// The tailscale command, as the start of an argv; none without one. On macOS the app's own (a Homebrew one can be
/// older than the app's daemon), through sh with stdin from /dev/null: run straight from a launchd job, it starts as
/// the app and fails, not as the command line.
///
/// `STURNUS_TAILSCALE`, where it is set, says it in place of the looking: the command's path, or nothing at all
/// (empty). A test's world sets it: the app's fixed place is not along the PATH, so a stand-in put first there
/// would be passed by and the machine's own Tailscale asked.
pub fn tailscale() -> Option<Vec<String>> {
    if let Some(named) = std::env::var_os("STURNUS_TAILSCALE") {
        return named_tailscale(&named.to_string_lossy());
    }
    let app = "/Applications/Tailscale.app/Contents/MacOS/Tailscale";
    if cfg!(target_os = "macos") && std::path::Path::new(app).exists() {
        return Some(vec![
            "/bin/sh".into(),
            "-c".into(),
            "exec \"$0\" \"$@\" < /dev/null".into(),
            app.into(),
        ]);
    }
    which("tailscale").map(|found| vec![found])
}

/// What `STURNUS_TAILSCALE` names: that command, or none when it is empty.
fn named_tailscale(named: &str) -> Option<Vec<String>> {
    (!named.is_empty()).then(|| vec![named.to_string()])
}

fn which(name: &str) -> Option<String> {
    use std::os::unix::fs::PermissionsExt;
    std::env::var_os("PATH").and_then(|path| {
        std::env::split_paths(&path)
            .map(|d| d.join(name))
            .find(|p| {
                p.is_file()
                    && p.metadata()
                        .is_ok_and(|m| m.permissions().mode() & 0o111 != 0)
            })
            .map(|p| p.to_string_lossy().into_owned())
    })
}

/// A command run to its end with a limit on its time: what it wrote, or none when it could not be run or took too long.
fn run(argv: &[String], timeout: Duration) -> Option<String> {
    let mut child = Command::new(argv.first()?)
        .args(&argv[1..])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut out = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut text = String::new();
        let _ = std::io::Read::read_to_string(&mut out, &mut text);
        text
    });
    let end = std::time::Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if std::time::Instant::now() < end => {
                std::thread::sleep(Duration::from_millis(20))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    reader.join().ok()
}

fn in_tailnet(ip: &str) -> bool {
    match ip.parse::<IpAddr>() {
        // 100.64.0.0/10
        Ok(IpAddr::V4(a)) => a.octets()[0] == 100 && a.octets()[1] & 0xc0 == 64,
        // fd7a:115c:a1e0::/48
        Ok(IpAddr::V6(a)) => a.segments()[..3] == [0xfd7a, 0x115c, 0xa1e0],
        Err(_) => false,
    }
}

#[derive(Default)]
struct Known {
    at: f64,
    name: Option<String>,
    owner: Option<String>,
    ips: Vec<String>,
    whois: HashMap<String, (f64, Option<String>, Option<String>)>,
}

/// The tailnet as the `tailscale` command tells it.
#[derive(Default)]
pub struct Tailscale(Mutex<Known>);

/// The devices `tailscale status --json` names.
fn peers_read(status: &Value) -> Vec<Peer> {
    let word = |p: &Value, key: &str| py::get(p, key).as_str().unwrap_or("").to_string();
    let rows = py::get(status, "Peer").as_object();
    rows.into_iter()
        .flat_map(|r| r.values())
        .map(|p| Peer {
            ips: py::get(p, "TailscaleIPs")
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default(),
            // (as the tailnet names it, which is told apart from another of the same host name)
            name: Some(word(p, "DNSName"))
                .and_then(|n| n.split('.').next().map(str::to_string))
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| word(p, "HostName")),
            os: word(p, "OS"),
            direct: !word(p, "CurAddr").is_empty(),
            relay: word(p, "Relay"),
        })
        .collect()
}

impl Tailscale {
    fn refresh(&self, k: &mut Known) {
        if now() - k.at <= 300.0 {
            return;
        }
        let said = tailscale().and_then(|ts| {
            run(
                &[ts, vec!["status".into(), "--json".into()]].concat(),
                Duration::from_secs(5),
            )
        });
        let d: Value = said
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or(Value::Null);
        let me = py::get(&d, "Self");
        let name = py::get(me, "DNSName")
            .as_str()
            .map(|n| n.trim_end_matches('.').to_lowercase());
        let owner = py::get(
            py::get(py::get(&d, "User"), &py::text(py::get(me, "UserID"))),
            "LoginName",
        )
        .as_str()
        .map(str::to_string);
        match (name, owner) {
            (Some(name), Some(owner)) => {
                k.name = Some(name);
                k.owner = Some(owner);
                k.ips = py::get(me, "TailscaleIPs")
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .filter_map(Value::as_str)
                            .filter(|x| x.contains('.'))
                            .map(str::to_string)
                            .collect()
                    })
                    .unwrap_or_default();
            }
            _ => {
                k.name = None;
                k.owner = None;
                k.ips = Vec::new();
            }
        }
        k.at = now();
    }
}

impl Tailnet for Tailscale {
    fn this(&self) -> (Option<String>, Option<String>) {
        let mut k = self.0.lock().unwrap_or_else(|e| e.into_inner());
        self.refresh(&mut k);
        (k.name.clone(), k.owner.clone())
    }

    fn ips(&self) -> Vec<String> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).ips.clone()
    }

    fn peers(&self) -> Vec<Peer> {
        tailscale()
            .and_then(|ts| {
                run(
                    &[ts, vec!["status".into(), "--json".into()]].concat(),
                    Duration::from_secs(5),
                )
            })
            .and_then(|s| serde_json::from_str(&s).ok())
            .map(|d| peers_read(&d))
            .unwrap_or_default()
    }

    fn forget(&self) {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).at = 0.0;
    }

    fn login(&self, ip: &str) -> Option<(Option<String>, Option<String>)> {
        if !in_tailnet(ip) {
            return None;
        }
        let mut k = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let stale = k.whois.get(ip).is_none_or(|hit| now() - hit.0 > 300.0);
        if stale {
            // (with no tailscale, nothing is run: the device is one nobody knows, as when its answer says nothing. The
            // Python ran a bare `tailscale` along the PATH, which a test's world that names none does not have)
            let d: Value = tailscale()
                .and_then(|ts| {
                    let argv = [ts, vec!["whois".into(), "--json".into(), ip.into()]].concat();
                    run(&argv, Duration::from_secs(5))
                })
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or(Value::Null);
            let login = py::get(py::get(&d, "UserProfile"), "LoginName")
                .as_str()
                .map(str::to_string);
            let node = py::get(&d, "Node");
            let name = py::get(node, "ComputedName")
                .as_str()
                .filter(|n| !n.is_empty())
                .map(str::to_string)
                .or_else(|| {
                    py::get(node, "Name")
                        .as_str()
                        .map(|n| n.split('.').next().unwrap_or("").to_string())
                });
            let hit = match login {
                Some(login) => (now(), Some(login), name),
                None => (now(), None, None),
            };
            k.whois.insert(ip.to_string(), hit);
        }
        k.whois.get(ip).map(|hit| (hit.1.clone(), hit.2.clone()))
    }
}

/// No tailnet at all (the settings `tailnet` and `https` both off, and the tests).
pub struct NoTailnet;

impl Tailnet for NoTailnet {
    fn this(&self) -> (Option<String>, Option<String>) {
        (None, None)
    }
    fn ips(&self) -> Vec<String> {
        Vec::new()
    }
    fn login(&self, _ip: &str) -> Option<(Option<String>, Option<String>)> {
        None
    }
}

/// This machine's name and owner and nothing more: the tailnet as a deck has it whose settings put it off the tailnet
/// (`tailnet: false`) but take `tailscale serve` as its way in from there (`https: true`). The name and owner are
/// asked of Tailscale by the door, so that what `tailscale serve` hands on under this machine's name with the owner's
/// login is let in, as in the Python, whose door asked Tailscale whatever the setting said; and by whoever else reads
/// this machine's name (whether an address is the deck's own or near, the origins a page passed on may be framed
/// by, the name the phone is shown: the Python's read what its door had asked last, these ask anew when that has
/// gone stale). No device that comes straight from a tailnet address is looked up: one that reaches the deck there,
/// as it can only where the deck's `host` names that address or every address, is refused. Nor is the tailnet's
/// address this machine's to the deck (whether an address is the deck's own, the origins): on purpose, though the
/// Python knew it from what its door had asked.
pub struct ServedOnly(pub Arc<dyn Tailnet>);

impl Tailnet for ServedOnly {
    fn this(&self) -> (Option<String>, Option<String>) {
        self.0.this()
    }
    fn ips(&self) -> Vec<String> {
        Vec::new()
    }
    fn login(&self, _ip: &str) -> Option<(Option<String>, Option<String>)> {
        None
    }
    /// (only how a page is told of the devices: who is let in, the door knows by itself)
    fn peers(&self) -> Vec<Peer> {
        self.0.peers()
    }
    fn forget(&self) {
        self.0.forget();
    }
}

/// How much of the tailnet a running deck has (chosen by `deck_kind`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// All of it: the setting `tailnet` on (or not named).
    Whole,
    /// This machine's name and owner, and nothing more (`ServedOnly`).
    Served,
    /// None (`NoTailnet`).
    Off,
}

impl Kind {
    /// The tailnet of this kind over NET, the one that is asked.
    pub fn over(self, net: Arc<dyn Tailnet>) -> Arc<dyn Tailnet> {
        match self {
            Kind::Whole => net,
            Kind::Served => Arc::new(ServedOnly(net)),
            Kind::Off => Arc::new(NoTailnet),
        }
    }
}

/// How much of the tailnet a running deck has, by its settings CFG: the whole of it with the setting `tailnet` on;
/// with it off and `https` on, this machine's name and owner (asked by the door and by whoever reads the name) and no
/// address or device of the tailnet; else none. A deck loaded quietly
/// (QUIET: the `check` command) and one to try things on (DRY, with `tailnet` off) ask no Tailscale. Everything else
/// of the tailnet (listening on its address, the pages passed on there, the addresses shown, `tailscale serve` set
/// up) reads the setting `tailnet` itself; the front on `tailscale serve` of a page that was passed on and saved is
/// taken down when the person stops that page, whatever the setting says, as in the Python.
pub fn deck_kind(cfg: &Value, quiet: bool, dry: bool) -> Kind {
    if quiet {
        Kind::Off
    } else if wanted(cfg) {
        Kind::Whole
    } else if py::truthy(py::get(cfg, "https")) && !dry {
        Kind::Served
    } else {
        Kind::Off
    }
}

/// The tailnet a running deck has (`deck_kind`), asked of the `tailscale` command.
pub fn for_deck(cfg: &Value, quiet: bool, dry: bool) -> Arc<dyn Tailnet> {
    deck_kind(cfg, quiet, dry).over(Arc::new(Tailscale::default()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tailnet that counts how often it is asked of this machine, and apart from that, of a device (`login`).
    #[derive(Default)]
    struct Counted(
        std::sync::atomic::AtomicUsize,
        std::sync::atomic::AtomicUsize,
    );

    impl Tailnet for Counted {
        fn this(&self) -> (Option<String>, Option<String>) {
            self.0.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            (
                Some("deck-box.example-tail.ts.net".into()),
                Some("someone@example.invalid".into()),
            )
        }
        fn ips(&self) -> Vec<String> {
            self.0.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            vec!["100.64.0.9".into()]
        }
        fn login(&self, _ip: &str) -> Option<(Option<String>, Option<String>)> {
            self.1.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            Some((
                Some("someone@example.invalid".into()),
                Some("their-phone".into()),
            ))
        }
    }

    /// Fixed in 0.45.1: with the setting `tailnet` off, the pairing link and the tailnet's addresses ask the tailnet
    /// nothing (the Python asked Tailscale first and read the setting after).
    #[test]
    fn with_the_tailnet_off_it_is_not_asked() {
        let off = serde_json::json!({"tailnet": false, "port": 7788});
        let net = Counted::default();
        assert_eq!(
            pair_link(&off, &net, "ABCD2345"),
            (String::new(), String::new())
        );
        assert_eq!(tailnet_urls(&off, &net), "");
        assert_eq!(net.0.load(std::sync::atomic::Ordering::Relaxed), 0);
        // (on, or not named: asked, and its addresses said)
        let on = serde_json::json!({"port": 7788});
        assert_eq!(
            tailnet_urls(&on, &net),
            "http://deck-box:7788  ·  http://100.64.0.9:7788"
        );
        assert_eq!(pair_link(&on, &net, "ABCD2345").0, "http://deck-box:7788");
        assert_eq!(https_url(&on, &net), None);
        // (with https: that one, and no other)
        let safe = serde_json::json!({"port": 7788, "https": true, "https_port": 8443});
        let url = tailnet_urls(&safe, &net);
        assert!(
            url.starts_with("https://deck-box.") && url.ends_with(".ts.net:8443"),
            "{url}"
        );
        assert_eq!(https_url(&safe, &net), Some(url));
        // (on, and this machine's name not to be had: still not "none", or the plain one would be open for that while)
        assert_eq!(https_url(&safe, &NoTailnet), Some(String::new()));
        // (listening where Tailscale does not hand it on to: the plain address is the only way in, and stays it)
        let at = |host: &str| serde_json::json!({"port": 7788, "https": true, "host": host});
        assert_eq!(https_url(&at("100.64.0.9"), &net), None);
        assert!(tailnet_urls(&at("100.64.0.9"), &net).starts_with("http://deck-box:7788"));
        assert_eq!(phone_url(&at("100.64.0.9"), &net), "http://deck-box:7788");
        assert_eq!(https_url(&at("[::]"), &net), None);
        for host in ["127.0.0.1", "0.0.0.0"] {
            assert!(https_url(&at(host), &net).is_some_and(|u| u.ends_with(":7443")));
        }
        assert!(net.0.load(std::sync::atomic::Ordering::Relaxed) > 0);
    }

    /// Fixed in 0.45.1: with the setting `tailnet` off and `https` on, the door still knows this machine's name and
    /// owner, so that what `tailscale serve` hands on is let in (the Python's door asked Tailscale whatever the
    /// setting said); with both off, nothing. Chosen by the settings alone: nothing is run to choose.
    #[test]
    fn the_settings_choose_how_much_of_the_tailnet_a_deck_has() {
        let kind = |cfg: Value| deck_kind(&cfg, false, false);
        assert_eq!(kind(serde_json::json!({"port": 7788})), Kind::Whole);
        assert_eq!(
            kind(serde_json::json!({"tailnet": true, "https": true})),
            Kind::Whole
        );
        assert_eq!(
            kind(serde_json::json!({"tailnet": false, "https": true})),
            Kind::Served
        );
        assert_eq!(
            kind(serde_json::json!({"tailnet": false, "https": false})),
            Kind::Off
        );
        assert_eq!(kind(serde_json::json!({"tailnet": false})), Kind::Off);
        // (loaded quietly, or a deck to try things on with the tailnet off: no Tailscale is asked)
        let served = serde_json::json!({"tailnet": false, "https": true});
        assert_eq!(deck_kind(&served, true, false), Kind::Off);
        assert_eq!(deck_kind(&served, false, true), Kind::Off);
        assert_eq!(deck_kind(&serde_json::json!({}), true, false), Kind::Off);
        // (the name and owner and nothing more: no address of the tailnet, no device looked up)
        let net = Arc::new(Counted::default());
        let door = Kind::Served.over(net.clone());
        assert_eq!(
            door.this(),
            (
                Some("deck-box.example-tail.ts.net".into()),
                Some("someone@example.invalid".into())
            )
        );
        assert_eq!((door.ips(), door.login("100.64.0.9")), (vec![], None));
        assert_eq!(
            (
                net.0.load(std::sync::atomic::Ordering::Relaxed),
                net.1.load(std::sync::atomic::Ordering::Relaxed)
            ),
            (1, 0)
        );
        assert_eq!(Kind::Off.over(net.clone()).this(), (None, None));
        let whole = Kind::Whole.over(net.clone());
        assert_eq!(whole.ips(), vec!["100.64.0.9".to_string()]);
        assert!(whole.login("100.64.0.9").is_some());
        assert_eq!(net.1.load(std::sync::atomic::Ordering::Relaxed), 1);
    }

    #[test]
    fn a_test_s_world_names_its_own_tailscale_or_none() {
        assert_eq!(named_tailscale(""), None);
        assert_eq!(
            named_tailscale("/tmp/home/bin/tailscale"),
            Some(vec!["/tmp/home/bin/tailscale".to_string()])
        );
    }

    #[test]
    fn an_address_is_a_tailnet_s_or_not() {
        assert!(
            in_tailnet("100.64.0.1")
                && in_tailnet("100.127.255.254")
                && in_tailnet("fd7a:115c:a1e0::1")
        );
        assert!(
            !in_tailnet("100.128.0.1")
                && !in_tailnet("192.0.2.1")
                && !in_tailnet("fd7a:115c:a1e1::1")
                && !in_tailnet("nonsense")
        );
        assert_eq!(NoTailnet.login("100.64.0.1"), None);
    }
}
