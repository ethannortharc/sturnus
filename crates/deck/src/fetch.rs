//! JSON asked of an address, as `urllib.request.urlopen` asks it. (`sturnus`: `http_json` 1517.)
//!
//! One way of asking for every part that calls a service (voice input, the pages; the sessions that last and the
//! matters when they need it). A part that is tested without the network takes the asking itself as a `Fetch` and
//! is given another in its tests; `fetch` is this machine's.
//!
//! What cannot be asked at all is raised by urllib's names and words (`URLError('<urlopen error …>')`, `timeout`),
//! which the pages show the person as they are.

use std::time::Duration;

use serde_json::Value;
use sturnus_base::{py, py_slice};

/// One request (`urllib.request.Request(url, data, headers, method)`, with seconds to answer in).
pub struct Call<'a> {
    pub url: &'a str,
    pub data: Option<&'a [u8]>,
    pub headers: &'a [(String, String)],
    pub method: Option<&'a str>,
    pub timeout: f64,
}

/// What came back: a body, or an answer that is no success (urllib's HTTPError) with its code and body. What could
/// not be asked at all is an `Err` with Python's name and words for it.
pub enum Fetched {
    Body(Vec<u8>),
    Status(u16, Vec<u8>),
}

pub type Fetch = dyn Fn(&Call) -> anyhow::Result<Fetched> + Send + Sync;

/// This machine's way of asking: the address itself, by http or https. DATA is sent where given (a POST then, unless
/// the method says otherwise); each wait is given the call's seconds; an answer that sends elsewhere is followed,
/// ten times at most, and one that is no success after that (anything but 200 to 299, as urllib's
/// `HTTPErrorProcessor` has it) comes back as `Status`.
pub fn fetch(c: &Call) -> anyhow::Result<Fetched> {
    let t = Some(Duration::try_from_secs_f64(c.timeout.max(0.001)).unwrap_or(Duration::MAX));
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_connect(t)
        .timeout_send_request(t)
        .timeout_send_body(t)
        .timeout_recv_response(t)
        .timeout_recv_body(t)
        .http_status_as_error(false)
        .max_redirects(10)
        .user_agent("Python-urllib/3.9")
        .tls_config(sturnus_agents::trust())
        .build()
        .into();
    let method = c
        .method
        .unwrap_or(if c.data.is_some() { "POST" } else { "GET" });
    let mut b = ureq::http::Request::builder().method(method).uri(c.url);
    for (k, v) in c.headers {
        b = b.header(k.as_str(), v.as_str());
    }
    let unknown = |e: ureq::http::Error| py::raise("ValueError", e.to_string());
    let sent = match c.data {
        Some(d) => b
            .body(d.to_vec())
            .map_err(unknown)
            .and_then(|r| agent.run(r).map_err(failure)),
        None => b
            .body(())
            .map_err(unknown)
            .and_then(|r| agent.run(r).map_err(failure)),
    };
    let mut r = sent?;
    let status = r.status().as_u16();
    let body = r
        .body_mut()
        .with_config()
        .limit(u64::MAX)
        .read_to_vec()
        .map_err(failure)?;
    Ok(if (200..300).contains(&status) {
        Fetched::Body(body)
    } else {
        Fetched::Status(status, body)
    })
}

/// What urllib raises where nothing answered as it should, by its name and words.
fn failure(e: ureq::Error) -> anyhow::Error {
    use std::io::ErrorKind as K;
    use ureq::Error as E;
    let url_error = |why: &str| py::raise("URLError", format!("<urlopen error {why}>"));
    match e {
        E::Timeout(ureq::Timeout::Resolve | ureq::Timeout::Connect) => url_error("timed out"),
        E::Timeout(_) => py::raise("timeout", "timed out"),
        E::HostNotFound => url_error("[Errno 8] nodename nor servname provided, or not known"),
        E::ConnectionFailed => url_error("[Errno 61] Connection refused"),
        E::Io(io) => match io.kind() {
            K::ConnectionRefused
            | K::NotFound
            | K::AddrNotAvailable
            | K::NetworkUnreachable
            | K::HostUnreachable => url_error(&py::os_error(&io, None)),
            K::TimedOut | K::WouldBlock => py::raise("timeout", "timed out"),
            _ => py::raise(py::os_error_kind(&io), py::os_error(&io, None)),
        },
        E::Http(_) | E::BadUri(_) => py::raise("ValueError", "unknown url type"),
        other => py::raise("OSError", other.to_string()),
    }
}

/// What was fetched, as `http_json` gives it: the body read as JSON (an empty one as `{}`); an answer that is no
/// success raised as `RuntimeError('<code>: <what it said, 240 characters at most>')`.
pub fn read(got: Fetched) -> anyhow::Result<Value> {
    match got {
        Fetched::Body(b) => py::loads_bytes(if b.is_empty() { b"{}" } else { &b }),
        Fetched::Status(code, body) => {
            let said = String::from_utf8_lossy(&body);
            Err(py::raise(
                "RuntimeError",
                format!("{code}: {}", py_slice(&said, 0, 240)),
            ))
        }
    }
}

/// `http_json(url, data=None, headers=None, method=None, timeout=90)`, asked from this machine.
pub fn http_json(
    url: &str,
    data: Option<&[u8]>,
    headers: &[(&str, &str)],
    method: Option<&str>,
    timeout: f64,
) -> anyhow::Result<Value> {
    http_json_by(&fetch, url, data, headers, method, timeout)
}

/// `http_json`, asked by FETCH: this machine's `fetch`, or what a caller tested without the network gives in its
/// place (installing reads the release list so).
pub fn http_json_by(
    fetch: &Fetch,
    url: &str,
    data: Option<&[u8]>,
    headers: &[(&str, &str)],
    method: Option<&str>,
    timeout: f64,
) -> anyhow::Result<Value> {
    let headers: Vec<(String, String)> = headers
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    read(fetch(&Call {
        url,
        data,
        headers: &headers,
        method,
        timeout,
    })?)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The machine's own authorities take the certificate of a public address. It reaches the network, so it is not
    /// run with the rest: `cargo test -p sturnus-deck --lib fetch -- --ignored`, by hand, on each kind of machine a
    /// release is made for (the trust is the machine's: `sturnus_agents::trust`).
    #[test]
    #[ignore = "reaches the network"]
    fn a_public_address_s_certificate_is_taken_by_the_machine_s_trust() {
        let call = Call {
            url: "https://example.com/",
            data: None,
            headers: &[],
            method: None,
            timeout: 20.0,
        };
        match fetch(&call) {
            Ok(Fetched::Body(b)) => assert!(!b.is_empty()),
            Ok(Fetched::Status(code, _)) => panic!("answered {code}"),
            Err(e) => panic!("{e:#}"),
        }
    }
}
