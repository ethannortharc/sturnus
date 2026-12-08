//! The user service: systemd's on Linux, launchd's on macOS. (`sturnus`: `LABEL` 59, `systemctl` 8843, `write_unit`
//! 8847, `service` 8873.)
//!
//! Run for real, `service(s, "stop")` stops the person's deck (`launchctl bootout gui/<uid>/com.giomni.sturnus`). Every
//! program here is run through the `Setup`'s `run`, which a test gives as a recorder.

use std::sync::LazyLock;

use regex::Regex;
use sturnus_base::py;
use sturnus_base::run::{Ran, Run};

use super::{Setup, makedirs, os_err};

/// The launchd job of the service (`LABEL`).
pub const LABEL: &str = "com.giomni.sturnus";

static STATE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^\s*state = (\S+)").unwrap());

/// `systemctl --user ARGS`, twenty seconds at most.
pub fn systemctl(s: &Setup, args: &[&str]) -> Ran {
    let argv = ["systemctl", "--user"]
        .into_iter()
        .chain(args.iter().copied());
    (s.run)(&Run::new(argv).timeout(20.0))
}

/// The service's file: launchd's job (a property list, as `plistlib.dump` writes one) or systemd's unit. Its command
/// is PROGRAM, serving (`[PROGRAM, serve]`): on Linux the current version's (`<current>/sturnus`), on macOS the copy
/// at the place that stays (`install::service_program`). The Python's is its interpreter on its script, and its job sets
/// `PYTHONUTF8`, which this one has no use for.
pub fn write_unit(s: &Setup, program: &str) -> anyhow::Result<()> {
    let argv = [program.to_string(), "serve".into()];
    makedirs(&py::dirname(&s.unit))?;
    // (made whole before the file is opened: a value plistlib cannot write leaves the file as it was)
    let text = if s.mac {
        plist(&argv, &s.log, &s.path)?
    } else {
        unit_text(&argv, &s.path)
    };
    std::fs::write(&s.unit, text).map_err(|e| os_err(e, &s.unit))
}

/// A value of a property list.
enum P<'a> {
    S(&'a str),
    B(bool),
    I(i64),
    A(Vec<P<'a>>),
    D(Vec<(&'a str, P<'a>)>),
}

/// launchd's job of the service, as Python 3.9's `plistlib.dump` writes it (XML, keys sorted, a tab a level).
pub fn plist(argv: &[String], log: &str, path: &str) -> anyhow::Result<String> {
    let job = P::D(vec![
        ("Label", P::S(LABEL)),
        (
            "ProgramArguments",
            P::A(argv.iter().map(|a| P::S(a)).collect()),
        ),
        ("RunAtLoad", P::B(true)),
        ("KeepAlive", P::D(vec![("SuccessfulExit", P::B(false))])),
        ("ThrottleInterval", P::I(3)),
        ("ProcessType", P::S("Interactive")),
        ("StandardOutPath", P::S(log)),
        ("StandardErrorPath", P::S(log)),
        ("EnvironmentVariables", P::D(vec![("PATH", P::S(path))])),
    ]);
    let mut out = String::from(concat!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
        "<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n",
        "<plist version=\"1.0\">\n"
    ));
    write_value(&job, 0, &mut out)?;
    out.push_str("</plist>\n");
    Ok(out)
}

/// `plistlib._escape`: what XML cannot hold refused, line ends made \n, `&`, `<` and `>` written as entities.
fn escape(text: &str) -> anyhow::Result<String> {
    let control = |c: char| matches!(c, '\x00'..='\x08' | '\x0b' | '\x0c' | '\x0e'..='\x1f');
    if text.chars().any(control) {
        return Err(py::raise(
            "ValueError",
            "strings can't contains control characters; use bytes instead",
        ));
    }
    Ok(text
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;"))
}

fn line(level: usize, text: &str, out: &mut String) {
    out.push_str(&"\t".repeat(level));
    out.push_str(text);
    out.push('\n');
}

fn simple(
    level: usize,
    element: &str,
    value: Option<&str>,
    out: &mut String,
) -> anyhow::Result<()> {
    match value {
        Some(v) => line(
            level,
            &format!("<{element}>{}</{element}>", escape(v)?),
            out,
        ),
        None => line(level, &format!("<{element}/>"), out),
    }
    Ok(())
}

fn write_value(v: &P, level: usize, out: &mut String) -> anyhow::Result<()> {
    match v {
        P::S(s) => simple(level, "string", Some(s), out)?,
        P::B(true) => simple(level, "true", None, out)?,
        P::B(false) => simple(level, "false", None, out)?,
        P::I(n) => simple(level, "integer", Some(&n.to_string()), out)?,
        P::A(items) if items.is_empty() => simple(level, "array", None, out)?,
        P::A(items) => {
            line(level, "<array>", out);
            for item in items {
                write_value(item, level + 1, out)?;
            }
            line(level, "</array>", out);
        }
        P::D(items) if items.is_empty() => simple(level, "dict", None, out)?,
        P::D(items) => {
            line(level, "<dict>", out);
            let mut sorted: Vec<&(&str, P)> = items.iter().collect();
            sorted.sort_by(|a, b| a.0.cmp(b.0));
            for (key, value) in sorted {
                simple(level + 1, "key", Some(key), out)?;
                write_value(value, level + 1, out)?;
            }
            line(level, "</dict>", out);
        }
    }
    Ok(())
}

/// systemd's unit of the service: the Python's text, with this program's command.
pub fn unit_text(argv: &[String], path: &str) -> String {
    format!(
        "[Unit]
Description=sturnus: the sessions on this machine, one page
After=default.target

[Service]
ExecStart={}
Restart=on-failure
RestartSec=3
KillMode=process
Environment=PATH={path}

[Install]
WantedBy=default.target
",
        argv.join(" ")
    )
}

/// The user service: `start` (afresh, now and at every login), `stop` (and not at login), or `gone` (its unit file
/// was removed): what the last program run said (none for `gone` on macOS, where nothing is run). How it stands is
/// `state`. (Any other word stops it, as the Python's last branch does.)
pub fn service(s: &Setup, what: &str) -> Option<Ran> {
    if !s.mac {
        if what == "start" {
            systemctl(s, &["daemon-reload"]);
            systemctl(s, &["enable", "sturnus.service"]);
            return Some(systemctl(s, &["restart", "sturnus.service"]));
        }
        return Some(if what == "gone" {
            systemctl(s, &["daemon-reload"])
        } else {
            systemctl(s, &["disable", "--now", "sturnus.service"])
        });
    }
    let job = format!("gui/{}/{LABEL}", s.uid);
    if what == "gone" {
        return None;
    }
    let mut r = (s.run)(&Run::new(["launchctl", "bootout", job.as_str()]).timeout(20.0));
    if what == "start" {
        // (bootout returns before launchd has let go of the job)
        let domain = format!("gui/{}", s.uid);
        for _ in 0..20 {
            r = (s.run)(
                &Run::new(["launchctl", "bootstrap", domain.as_str(), s.unit.as_str()])
                    .timeout(20.0),
            );
            if r.returncode == 0 {
                break;
            }
            (s.sleep)(0.5);
        }
    }
    Some(r)
}

/// `service('state')`: how the service stands, as the `Setup`'s machine says it.
pub fn state(s: &Setup) -> String {
    state_of(&*s.run, s.mac, s.uid)
}

/// How the user service stands, as `service('state')` says it: systemd's word on Linux (`is-active`), and on macOS
/// launchd's state of the job (`active` when it runs, `inactive` when launchd has none), the programs run by RUN.
pub fn state_of(run: &dyn Fn(&Run) -> Ran, mac: bool, uid: u32) -> String {
    if !mac {
        let r =
            run(&Run::new(["systemctl", "--user", "is-active", "sturnus.service"]).timeout(20.0));
        let out = py::strip(&r.stdout);
        return if out.is_empty() {
            py::strip(&r.stderr)
        } else {
            out
        }
        .to_string();
    }
    let job = format!("gui/{uid}/{LABEL}");
    let r = run(&Run::new(["launchctl", "print", job.as_str()]));
    match STATE.captures(&r.stdout) {
        Some(m) if &m[1] == "running" => "active".into(),
        Some(m) => m[1].to_string(),
        None => "inactive".into(),
    }
}

/// How this machine's user service stands (what `sturnus status` prints).
pub fn service_state() -> String {
    service_state_by(&|r: &Run| r.go(), cfg!(target_os = "macos"))
}

/// `service_state` with the programs run by RUN.
pub fn service_state_by(run: &dyn Fn(&Run) -> Ran, mac: bool) -> String {
    // SAFETY: getuid cannot fail.
    state_of(run, mac, unsafe { libc::getuid() })
}
