//! Who may show a page inside a frame, as a browser judges it from what the page says. (`sturnus`: `frame_source_ok`,
//! `frame_ok`, `frame_passed`, `deck_origins`.)
//!
//! An origin that `urlsplit` refuses raises ValueError in the Python as soon as a source is judged against it: here
//! that is an `Err` with its words, given on to whoever asked (`web_ask` says it as the probe's failure).

use std::sync::LazyLock;

use regex::Regex;
use sturnus_base::py;

static SCHEME_ONLY: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[a-z][a-z0-9+.-]*:$").unwrap());
static SOURCE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^(?:([a-z][a-z0-9+.-]*)://)?(\*|\*\.[^:/*]+|\[[0-9a-f:.]+\]|[^:/*\[\]]+)(?::(\*|\d{1,5}))?(?:/.*)?$",
    )
    .unwrap()
});
static BY_NUMBER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(?:[0-9.]+|.*:.*)$").unwrap());

/// Whether one source of a `frame-ancestors` list lets a page of ORIGIN in (TARGET: the origin of the page that sent
/// the list): 'none', 'self', *, a scheme (`https:`), or a host with an optional scheme, a `*.` before it, and a port
/// or `:*`. A path after the host is not looked at.
pub fn frame_source_ok(src: &str, origin: &str, target: &str) -> Result<bool, String> {
    let low = py::lower(py::strip(src));
    let o = py::urlsplit(origin)?;
    let Some(hostname) = o
        .hostname()
        .filter(|_| low != "'none'" && !o.scheme.is_empty())
    else {
        return Ok(false);
    };
    if low == "'self'" {
        return Ok(origin == target);
    }
    if low == "*" {
        return Ok(true);
    }
    if SCHEME_ONLY.is_match(&low) {
        return Ok(low[..low.len() - 1] == o.scheme || (low == "http:" && o.scheme == "https"));
    }
    let Some(m) = SOURCE.captures(&low) else {
        return Ok(false);
    };
    let (scheme, host, port) = (
        m.get(1).map(|x| x.as_str()),
        m.get(2).map_or("", |x| x.as_str()),
        m.get(3).map(|x| x.as_str()),
    );
    if let Some(scheme) = scheme
        && scheme != o.scheme
        && !(scheme == "http" && o.scheme == "https")
    {
        return Ok(false);
    }
    let mine = py::lower(&hostname);
    if host.starts_with("*.") && BY_NUMBER.is_match(&mine) {
        return Ok(false); // (a number is no name with parts before it: an address by number is matched whole)
    }
    let fits = if let Some(after) = host.strip_prefix("*.") {
        mine.ends_with(&host[1..]) && mine != after
    } else if host == "*" {
        true
    } else {
        host.trim_matches(|c| c == '[' || c == ']') == mine
    };
    if host != "*" && !fits {
        return Ok(false);
    }
    let usual = if o.scheme == "https" { 443 } else { 80 };
    let at = match o.port() {
        Ok(Some(p)) if p != 0 => i64::from(p),
        Ok(_) => usual,
        Err(_) => return Ok(false),
    };
    Ok(match port {
        Some("*") => true,
        Some(p) => at == py::int_str(p).unwrap_or(-1),
        None => {
            at == if scheme.unwrap_or(&o.scheme) == "https" {
                443
            } else {
                80
            }
        }
    })
}

/// (`t[0].lower() == 'frame-ancestors'` of a directive's words)
fn is_frame_ancestors(words: &[&str]) -> bool {
    words
        .first()
        .is_some_and(|w| py::lower(w) == "frame-ancestors")
}

/// Whether a response lets a page of ORIGIN show it inside. Every Content-Security-Policy it carries that names who
/// may frame it (`frame-ancestors`, as a directive of its own) must let the origin in, as a browser holds to all of
/// them; where one does, X-Frame-Options is not looked at any more, as a browser does not. With none: not DENY, and
/// SAMEORIGIN only for a page of the same origin. HEADERS: (name, value) as the answer gave them.
pub fn frame_ok(headers: &[(String, String)], origin: &str, target: &str) -> Result<bool, String> {
    let mut lists: Vec<Vec<&str>> = Vec::new();
    for v in super::http::get_all(headers, "Content-Security-Policy") {
        for policy in v.split(',') {
            for d in policy.split(';') {
                let t = py::split(d);
                if is_frame_ancestors(&t) {
                    lists.push(t[1..].to_vec());
                    break; // (the first of its name in a policy is the one that counts)
                }
            }
        }
    }
    if !lists.is_empty() {
        for srcs in &lists {
            let mut any = false;
            for x in srcs {
                if frame_source_ok(x, origin, target)? {
                    any = true;
                    break;
                }
            }
            if !any {
                return Ok(false);
            }
        }
        return Ok(true);
    }
    let xfo: Vec<String> = super::http::get_all(headers, "X-Frame-Options")
        .iter()
        .flat_map(|v| v.split(','))
        .map(|x| py::lower(py::strip(x)))
        .collect();
    Ok(!xfo.iter().any(|x| x == "deny")
        && (!xfo.iter().any(|x| x == "sameorigin") || origin == target))
}

/// A Content-Security-Policy as a page gives it, for a browser that gets the page by the deck's passing on. A page
/// says who may show it inside by address (`frame-ancestors`), and one made for this deck names the deck by the
/// addresses it knows it by; the browser elsewhere has the deck by another. Where a policy lets the deck in by an
/// address of the deck's own (OWNS) and not by the one this browser has for it (NOW), that one is added: the deck is
/// the same deck by whichever of its addresses. A page that does not let the deck in at all is not made to. TARGET:
/// the page's own origin.
pub fn frame_passed(
    value: &str,
    owns: &[String],
    target: &str,
    now: &str,
) -> Result<String, String> {
    let mut out = Vec::new();
    for policy in value.split(',') {
        let mut ds: Vec<String> = policy.split(';').map(str::to_string).collect();
        for d in ds.iter_mut() {
            let t = py::split(d);
            if is_frame_ancestors(&t) {
                let mut lets_now = false;
                for x in &t[1..] {
                    if frame_source_ok(x, now, target)? {
                        lets_now = true;
                        break;
                    }
                }
                if !lets_now {
                    let mut lets_own = false;
                    'own: for x in &t[1..] {
                        for o in owns {
                            if frame_source_ok(x, o, target)? {
                                lets_own = true;
                                break 'own;
                            }
                        }
                    }
                    if lets_own {
                        *d = format!("{} {now}", py::rstrip(d));
                    }
                }
                break; // (the first of its name in a policy is the one that counts)
            }
        }
        out.push(ds.join(";"));
    }
    Ok(out.join(","))
}

/// The addresses a browser may have this deck by: this machine's own, and, on the tailnet, its name and addresses by
/// plain http, and its name by https. NAME and IPS: the tailnet's, as last heard.
pub fn deck_origins(port: i64, https_port: i64, name: Option<&str>, ips: &[String]) -> Vec<String> {
    let name = py::lower(name.unwrap_or("").trim_end_matches('.'));
    let mut hosts: Vec<String> = vec!["127.0.0.1".into(), "localhost".into()];
    for h in [name.as_str(), name.split('.').next().unwrap_or("")] {
        if !h.is_empty() {
            hosts.push(h.to_string());
        }
    }
    hosts.extend(ips.iter().filter(|ip| ip.contains('.')).cloned());
    let mut seen = Vec::new();
    for h in hosts {
        if !seen.contains(&h) {
            seen.push(h);
        }
    }
    let mut out: Vec<String> = seen.iter().map(|h| format!("http://{h}:{port}")).collect();
    if !name.is_empty() {
        out.push(format!("https://{name}:{https_port}"));
        if https_port == 443 {
            out.push(format!("https://{name}"));
        }
    }
    out
}
