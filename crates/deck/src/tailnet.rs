//! This machine on its tailnet: its name, its owner, and whose device an address is. (`sturnus`: `tailscale`,
//! `tailnet_self`, `tailnet_login`, `TAILNET`.) Asked of the `tailscale` command, and looked up again every few
//! minutes.

use std::collections::HashMap;
use std::net::IpAddr;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::Duration;

use serde_json::Value;
use sturnus_base::{now, py};

/// What the gate needs to know of the tailnet. (A trait so that the gate is tested with no Tailscale.)
pub trait Tailnet: Send + Sync {
    /// This machine's tailnet name and its owner's login, or none.
    fn this(&self) -> (Option<String>, Option<String>);
    /// This machine's tailnet addresses (IPv4).
    fn ips(&self) -> Vec<String>;
    /// Whose device a tailnet address is: (the login, the device's name); none for an address that is no tailnet's.
    fn login(&self, ip: &str) -> Option<(Option<String>, Option<String>)>;
    /// What is known of this machine is asked anew at the next asking (`_tailnet['at'] = 0`).
    fn forget(&self) {}
}

/// Whether the settings let the tailnet in (`cfg.get('tailnet', True)`).
pub fn wanted(cfg: &Value) -> bool {
    cfg.get("tailnet").is_none_or(py::truthy)
}

/// The deck's addresses on the tailnet by this machine's name: the https one when the settings have it, and the
/// plain one by the short name.
fn named(cfg: &Value, name: &str) -> (Option<String>, String) {
    let port = |key: &str, usual: &str| cfg.get(key).map_or_else(|| usual.to_string(), py::py_str);
    let https = py::truthy(py::get(cfg, "https"))
        .then(|| format!("https://{name}:{}", port("https_port", "7443")));
    let short = name.split('.').next().unwrap_or("");
    (https, format!("http://{short}:{}", port("port", "None")))
}

/// What the phone opens to pair: this deck's tailnet address (https when it has one) and the link a camera opens
/// the app with; two empty texts for a machine that is on no tailnet. (`pair_link`.) CFG: the settings.
pub fn pair_link(cfg: &Value, tailnet: &dyn Tailnet, code: &str) -> (String, String) {
    let Some(name) = tailnet.this().0.filter(|n| !n.is_empty() && wanted(cfg)) else {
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

/// Every address the deck is reached at over the tailnet, in one line; '' with none. (`tailnet_urls`.)
pub fn tailnet_urls(cfg: &Value, tailnet: &dyn Tailnet) -> String {
    let Some(name) = tailnet.this().0.filter(|n| !n.is_empty() && wanted(cfg)) else {
        return String::new();
    };
    let (https, plain) = named(cfg, &name);
    let port = py::py_str(py::get(cfg, "port"));
    let mut all: Vec<String> = https.into_iter().collect();
    all.push(plain);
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
            let argv = [
                tailscale().unwrap_or_else(|| vec!["tailscale".into()]),
                vec!["whois".into(), "--json".into(), ip.into()],
            ]
            .concat();
            let d: Value = run(&argv, Duration::from_secs(5))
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

/// No tailnet at all (the setting `tailnet: false`, and the tests).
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

#[cfg(test)]
mod tests {
    use super::*;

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
