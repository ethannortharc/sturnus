//! The newest version: from the git checkout it was installed from, or from a release on GitHub. (`sturnus`: `newer`
//! 9066, `RELEASES` 9070, `git_source` 9073, `latest_release` 9086, `fetch_release` 9101, `upgrade` 9119.)
//!
//! Every program is run through the `Setup`'s `run`, every address asked through its `fetch`, and the last step
//! (this process becomes the new version's `install`) is its `become`: a test gives recorders for all three.

use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use sturnus_base::py;
use sturnus_base::run::Run;
use sturnus_deck::fetch::{Call, Fetched, http_json_by};

use super::tar::{gunzip, members, unpack};
use super::{Setup, makedirs, said_of, say};

/// (the GitHub repository releases come from; config "releases" names another)
pub const RELEASES: &str = "ethannortharc/sturnus";

/// Whether version A is newer than B, compared number by number (`int()` of each part: what it cannot read raises
/// its ValueError).
pub fn newer(a: &str, b: &str) -> anyhow::Result<bool> {
    let parts = |v: &str| {
        v.split('.')
            .map(py::int_str)
            .collect::<anyhow::Result<Vec<i64>>>()
    };
    let a = parts(a)?;
    Ok(a > parts(b)?)
}

/// A git checkout to upgrade from: pull it (fast-forward only, when nothing is uncommitted). Says what happened;
/// none when SRC is no checkout. (A `source` that is no text is none: the Python fails on it, in `subprocess`.)
pub fn git_source(s: &Setup, src: &Value) -> Option<String> {
    let src = src.as_str().filter(|v| !v.is_empty())?;
    let git = |args: &[&str], timeout: f64| {
        let argv = ["git", "-C", src].into_iter().chain(args.iter().copied());
        (s.run)(&Run::new(argv).timeout(timeout))
    };
    if py::strip(&git(&["rev-parse", "--is-inside-work-tree"], 10.0).stdout) != "true" {
        return None;
    }
    if !py::strip(&git(&["status", "--porcelain"], 10.0).stdout).is_empty() {
        return Some(format!("{src} has uncommitted changes: not pulled"));
    }
    if git(&["rev-parse", "--abbrev-ref", "@{u}"], 10.0).returncode != 0 {
        return Some(format!("{src} follows no remote branch: not pulled"));
    }
    let r = git(&["pull", "--ff-only", "-q"], 120.0);
    Some(if r.returncode == 0 {
        format!("pulled {src}")
    } else {
        format!(
            "could not pull {src}: {}",
            py::head(py::strip(r.said()), 200)
        )
    })
}

pub static A_VERSION: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\d+(\.\d+)*$").unwrap());

/// `AttributeError: '<type>' object has no attribute 'get'`, what `.get` on a value that is no dict raises.
fn no_get(v: &Value) -> anyhow::Error {
    py::raise(
        "AttributeError",
        format!("'{}' object has no attribute 'get'", py::py_type(v)),
    )
}

/// The newest release on GitHub: (version, archive url, checksum url). CFG: the settings file as it is.
pub fn latest_release(
    s: &Setup,
    cfg: &Map<String, Value>,
) -> anyhow::Result<(String, String, String)> {
    let repo = match cfg.get("releases").filter(|v| py::truthy(v)) {
        Some(r) => py::py_str(r),
        None => RELEASES.to_string(),
    };
    let agent = format!("sturnus/{}", s.version);
    let d = http_json_by(
        &*s.fetch,
        &format!("https://api.github.com/repos/{repo}/releases/latest"),
        None,
        &[
            ("Accept", "application/vnd.github+json"),
            ("User-Agent", agent.as_str()),
        ],
        None,
        30.0,
    )?;
    let Some(d) = d.as_object() else {
        return Err(no_get(&d));
    };
    let tag = d.get("tag_name").cloned().unwrap_or(Value::Null);
    let v = if py::truthy(&tag) {
        py::py_str(&tag)
    } else {
        String::new()
    };
    let v = v.trim_start_matches('v').to_string();
    if !A_VERSION.is_match(&v) {
        return Err(py::raise(
            "ValueError",
            format!(
                "the newest release of {repo} is not a version: {}",
                py::py_repr(&tag)
            ),
        ));
    }
    let mut assets: Vec<(Value, Value)> = Vec::new();
    let listed = d.get("assets").filter(|a| py::truthy(a)).cloned();
    for a in listed
        .map(|l| py::iterate(&l))
        .transpose()?
        .unwrap_or_default()
    {
        let Some(a) = a.as_object() else {
            return Err(no_get(&a));
        };
        let name = a.get("name").cloned().unwrap_or(Value::Null);
        let url = a
            .get("browser_download_url")
            .cloned()
            .unwrap_or(Value::Null);
        // (a dict: the last of one name holds)
        match assets.iter_mut().find(|(n, _)| py::eq(n, &name)) {
            Some(had) => had.1 = url,
            None => assets.push((name, url)),
        }
    }
    let asset = |name: String| {
        assets
            .iter()
            .find(|(n, _)| n.as_str() == Some(name.as_str()))
            .map(|(_, u)| u.clone())
            .filter(py::truthy)
    };
    match (
        asset(format!("sturnus-{v}.tar.gz")),
        asset(format!("sturnus-{v}.tar.gz.sha256")),
    ) {
        (Some(tar), Some(sha)) => Ok((v, py::py_str(&tar), py::py_str(&sha))),
        _ => Err(py::raise(
            "ValueError",
            format!("release v{v} of {repo} has no sturnus-{v}.tar.gz with its .sha256"),
        )),
    }
}

/// A URL's bytes, as `urllib.request.urlopen(…).read()` gives them: an answer that is no success raised as its
/// HTTPError (`HTTP Error 404: Not Found`).
fn get(s: &Setup, url: &str) -> anyhow::Result<Vec<u8>> {
    let headers = [("User-Agent".to_string(), format!("sturnus/{}", s.version))];
    match (s.fetch)(&Call {
        url,
        data: None,
        headers: &headers,
        method: None,
        timeout: 120.0,
    })? {
        Fetched::Body(b) => Ok(b),
        Fetched::Status(code, _) => {
            let why = ureq::http::StatusCode::from_u16(code)
                .ok()
                .and_then(|c| c.canonical_reason())
                .unwrap_or("");
            Err(py::raise("HTTPError", format!("HTTP Error {code}: {why}")))
        }
    }
}

/// A release archive, downloaded, checked against its checksum and unpacked under the install's own folder: the
/// folder to install from.
pub fn fetch_release(s: &Setup, v: &str, tar: &str, sha: &str) -> anyhow::Result<String> {
    let data = get(s, tar)?;
    let said = get(s, sha)?;
    let said = std::str::from_utf8(&said).map_err(|e| py::decode_error(&said, &e))?;
    let want = py::split(said)
        .first()
        .map(|w| py::lower(w))
        .ok_or_else(|| py::raise("IndexError", "list index out of range"))?;
    let have: String = Sha256::digest(&data)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    if have != want {
        return Err(py::raise(
            "ValueError",
            format!("sturnus-{v}.tar.gz does not match its checksum: not installed"),
        ));
    }
    let (top, dest) = (format!("sturnus-{v}"), py::pjoin(&s.share, "src"));
    let buf = gunzip(&data)?;
    let all = members(&buf)?;
    // (an archive with nothing in it is no release. Fixed in 0.45.1: the Python gave back a folder that was not there)
    if all.is_empty() {
        return Err(py::raise(
            "ValueError",
            format!("sturnus-{v}.tar.gz holds nothing: not installed"),
        ));
    }
    // (only plain files and folders inside its own folder)
    for m in &all {
        let parts: Vec<&str> = m.name.split('/').collect();
        if parts[0] != top
            || parts.contains(&"..")
            || m.name.starts_with('/')
            || !(m.isfile() || m.isdir())
        {
            return Err(py::raise(
                "ValueError",
                format!(
                    "sturnus-{v}.tar.gz holds {}: not installed",
                    py::repr_str(&m.name)
                ),
            ));
        }
    }
    let to = py::pjoin(&dest, &top);
    py::rmtree(to.as_ref());
    makedirs(&dest)?;
    unpack(&buf, &all, &dest)?;
    Ok(to)
}

/// The platform a release holds a program for, as Python names it: `platform.system().lower()` and
/// `platform.machine()` (`darwin-arm64`, `darwin-x86_64`, `linux-x86_64`, `linux-aarch64`).
pub fn platform() -> String {
    let system = match std::env::consts::OS {
        "macos" => "darwin",
        other => other,
    };
    let machine = match (std::env::consts::OS, std::env::consts::ARCH) {
        ("macos", "aarch64") => "arm64",
        (_, arch) => arch,
    };
    format!("{system}-{machine}")
}

/// `cargo` along the PATH the `Setup` has.
fn cargo_on(path: &str) -> Option<String> {
    path.split(':').filter(|d| !d.is_empty()).find_map(|d| {
        let p = py::pjoin(d, "cargo");
        std::fs::metadata(&p)
            .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
            .then_some(p)
    })
}

/// The newest version, installed by itself (its own install steps, not this one's). ARGV: what follows the program's
/// name (`upgrade [--release] [--force] [--no-service]`).
///
/// From a git checkout: pulled as the Python pulls it, its version read from its `VERSION` file; where `cargo` is on
/// the PATH, the program built there, and this process becomes `<src>/target/release/sturnus install --from <src>`;
/// with no `cargo`, the release instead. From a release: the archive's program for this platform
/// (`<src>/native/<platform>/sturnus`) becomes the install.
pub fn upgrade(s: &Setup, argv: &[String], out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let has = |flag: &str| argv.iter().any(|a| a == flag);
    let fail = |err: &mut dyn Write, words: String| {
        say(err, &words);
        1
    };
    let cfg = s.conf_file();
    let source = cfg.get("source").cloned().unwrap_or(Value::Null);
    let pulled = if has("--release") {
        None
    } else {
        git_source(s, &source)
    };
    let mut from_git = None;
    if let Some(pulled) = pulled {
        say(out, &pulled);
        let src = py::text(&source);
        let v = match py::read_text(&py::pjoin(&src, "VERSION")) {
            Ok(v) => py::strip(&v).to_string(),
            Err(e) => return fail(err, said_of(&e)),
        };
        match newer(&v, &s.version) {
            Ok(false) if !has("--force") => {
                say(
                    out,
                    &format!(
                        "sturnus {} is current ({src} has {v}); --force to install it again",
                        s.version
                    ),
                );
                return 0;
            }
            Ok(_) => {}
            Err(e) => return fail(err, said_of(&e)),
        }
        match cargo_on(&s.path) {
            Some(cargo) => {
                let built = (s.run)(
                    &Run::new([cargo.as_str(), "build", "--release", "-p", "sturnus"])
                        .cwd(&src)
                        .timeout(1800.0),
                );
                if built.returncode != 0 {
                    return fail(
                        err,
                        format!(
                            "sturnus: {src} did not build, the current version stays:\n{}",
                            py::tail(built.said(), 1500)
                        ),
                    );
                }
                from_git = Some((py::pjoin(&src, "target/release/sturnus"), src));
            }
            None => say(
                out,
                &format!("no cargo here to build {src}: taking the release instead"),
            ),
        }
    }
    let (program, src) = match from_git {
        Some(built) => built,
        None => {
            let (v, tar, sha) = match latest_release(s, &cfg) {
                Ok(found) => found,
                Err(e) => {
                    return fail(
                        err,
                        format!(
                            "sturnus: could not see the newest release: {}",
                            py::str_of(&e)
                        ),
                    );
                }
            };
            match newer(&v, &s.version) {
                Ok(false) if !has("--force") => {
                    say(
                        out,
                        &format!(
                            "sturnus {} is current (the newest release is {v}); --force to install it again",
                            s.version
                        ),
                    );
                    return 0;
                }
                Ok(_) => {}
                Err(e) => return fail(err, said_of(&e)),
            }
            let src = match fetch_release(s, &v, &tar, &sha) {
                Ok(src) => src,
                Err(e) => {
                    return fail(
                        err,
                        format!("sturnus: could not get release {v}: {}", py::str_of(&e)),
                    );
                }
            };
            say(out, &format!("got release {v}"));
            let program = py::pjoin(&src, &format!("native/{}/sturnus", platform()));
            let plain = std::fs::symlink_metadata(&program).is_ok_and(|m| m.is_file());
            if !plain {
                return fail(
                    err,
                    format!("sturnus: release {v} has no program for {}", platform()),
                );
            }
            // (a member's mode is kept as the archive has it; the program is to be run whatever it says)
            if let Ok(m) = std::fs::metadata(&program) {
                let mode = m.permissions().mode() | 0o111;
                let _ = std::fs::set_permissions(&program, std::fs::Permissions::from_mode(mode));
            }
            (program, src)
        }
    };
    // (what was said so far, before this process becomes the new version's install)
    let _ = out.flush();
    let mut next = vec![program, "install".into(), "--from".into(), src];
    if has("--no-service") {
        next.push("--no-service".into());
    }
    match (s.r#become)(&next) {
        Ok(()) => 0,
        Err(e) => fail(err, said_of(&e)),
    }
}
