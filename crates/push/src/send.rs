//! How a push leaves the machine: what it says (`Said`), the ways of sending it (`Way`), and the one way there is in
//! this step, a `POST` to a URL the person set (`Hook`) in one of two forms (`Form`).
//!
//! **A second way of sending** (Apple's push service for the iPhone app) is added here and nowhere else: another
//! `Way`, made beside `Hook` in `ways`, from the settings and secrets it needs. Everything before (when, what it
//! says, once for a prompt, the minute between two, the quiet hours, the record, the settings' last word) is the
//! same for every way; `Push::deliver` tries each way the settings have once, and once more after a failure that
//! another try could get past (`Failed::again`).

use std::time::Duration;

use serde_json::json;
use sturnus_base::tx;

/// The title of every push.
pub const TITLE: &str = "Sturnus";
/// The ntfy tag a push carries (a word, not an emoji's name), and its priority there (4: high, it sounds).
pub const TAG: &str = "sturnus";
pub const PRIORITY: &str = "4";

/// A push as it goes out: the one line, where it leads (none when no address of the deck is known), how many
/// sessions it is for (0 for a test), and when it was sent. Nothing of any prompt is in it.
#[derive(Clone, Debug, PartialEq)]
pub struct Said {
    pub text: String,
    pub link: Option<String>,
    pub count: usize,
    pub at: f64,
}

/// The two forms a push is sent in: `ntfy` (the line as the body, with the headers ntfy reads), `json` (a small fixed
/// object, for anything else).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    Ntfy,
    Json,
}

impl Form {
    pub fn of(word: &str) -> Option<Form> {
        match word {
            "ntfy" => Some(Form::Ntfy),
            "json" => Some(Form::Json),
            _ => None,
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            Form::Ntfy => "ntfy",
            Form::Json => "json",
        }
    }
}

/// Why a try failed, in Chinese and in English: never with a secret or the destination's address in it (`hidden`).
pub type Why = (String, String);

/// A try that failed: why (what it says may still hold a secret: the caller takes them out), and whether one more try
/// could go otherwise: after a failure of the network or of the destination itself (a 5xx), yes; after an answer
/// that would be the same again (a redirect, a refusal, nothing at that address, too many for now), or an address
/// the program will not send to, no.
#[derive(Clone, Debug, PartialEq)]
pub struct Failed {
    pub why: Why,
    pub again: bool,
}

/// A way a push is sent.
pub trait Way: Send + Sync {
    /// One try. Why not, when it failed.
    fn send(&self, said: &Said) -> Result<(), Failed>;
}

/// The headers (beside those the client sets itself: host, length, user agent) and the body of a push in FORM.
pub fn request(form: Form, said: &Said) -> (Vec<(&'static str, String)>, Vec<u8>) {
    match form {
        Form::Ntfy => {
            let mut h = vec![("Title", TITLE.to_string())];
            if let Some(l) = &said.link {
                h.push(("Click", l.clone()));
            }
            h.push(("Tags", TAG.to_string()));
            h.push(("Priority", PRIORITY.to_string()));
            h.push(("Content-Type", "text/plain; charset=utf-8".to_string()));
            (h, said.text.as_bytes().to_vec())
        }
        Form::Json => {
            let body = json!({
                "title": TITLE, "text": said.text, "link": said.link, "count": said.count,
                "at": said.at.floor() as i64,
            });
            (
                vec![("Content-Type", "application/json".to_string())],
                body.to_string().into_bytes(),
            )
        }
    }
}

/// An http(s) address as the HTTP client reads it: whether by https, its host in lower case (an IPv6 address without
/// its brackets), and its port when one is written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Read {
    pub https: bool,
    pub host: String,
    pub port: Option<u16>,
}

impl Read {
    /// Where it goes: the scheme, the host and the port it is sent to (the scheme's own when none is written).
    pub fn place(&self) -> (bool, &str, u16) {
        let usual = if self.https { 443 } else { 80 };
        (self.https, &self.host, self.port.unwrap_or(usual))
    }
}

/// URL as the HTTP client reads it (`ureq::http::Uri`, the parse it sends by), and only where this reading of what is
/// written comes to the same: http or https as written, no name and password, a host of ASCII letters, digits, `-`
/// and `.` or an IPv6 address in brackets, and after it nothing or a port of digits, at most 65535. None for anything
/// the two could read otherwise (`[::1]evil.example`, brackets round what is no IPv6 address, `host:80.ts.net`, a
/// port of 99999 or none after its colon, an escaped character in the host): what is judged is then where the
/// request goes.
pub fn read(url: &str) -> Option<Read> {
    let uri: ureq::http::Uri = url.parse().ok()?;
    let https = match uri.scheme_str()? {
        "https" if url.starts_with("https://") => true,
        "http" if url.starts_with("http://") => false,
        _ => return None,
    };
    let auth = uri.authority()?.as_str();
    if auth.contains('@') {
        return None;
    }
    let (host, after, bracketed) = if let Some(inner) = auth.strip_prefix('[') {
        let (h, after) = inner.split_once(']')?;
        h.parse::<std::net::Ipv6Addr>().ok()?;
        (h, after, true)
    } else {
        let (h, after) = auth.find(':').map_or((auth, ""), |i| auth.split_at(i));
        let name = |b: u8| b.is_ascii_alphanumeric() || b == b'-' || b == b'.';
        if h.is_empty() || !h.bytes().all(name) {
            return None;
        }
        (h, after, false)
    };
    let port = match after.strip_prefix(':') {
        None if after.is_empty() => None,
        Some(p) if (1..=5).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit()) => {
            Some(p.parse::<u16>().ok()?)
        }
        _ => return None,
    };
    // (and the client's own reading of the same: the host and port it connects to)
    let theirs = uri.host()?;
    let mine = if bracketed {
        format!("[{host}]")
    } else {
        host.to_string()
    };
    if !theirs.eq_ignore_ascii_case(&mine) || uri.port_u16() != port {
        return None;
    }
    Some(Read {
        https,
        host: host.to_ascii_lowercase(),
        port,
    })
}

/// Whether HOST is this machine or an address of the private network (Tailscale's: 100.64.0.0/10, fd7a:115c:a1e0::/48,
/// a name under `ts.net`): where plain http is read by no one on the way.
pub fn private_host(host: &str) -> bool {
    if host == "localhost" || host.ends_with(".ts.net") {
        return true;
    }
    match host.parse::<std::net::IpAddr>() {
        Ok(std::net::IpAddr::V4(a)) => {
            let o = a.octets();
            a.is_loopback() || (o[0] == 100 && (64..128).contains(&o[1]))
        }
        Ok(std::net::IpAddr::V6(a)) => {
            let s = a.segments();
            a.is_loopback() || (s[0] == 0xfd7a && s[1] == 0x115c && s[2] == 0xa1e0)
        }
        Err(_) => false,
    }
}

/// URL as a destination: a whole http or https address (ASCII, no white space or control character) as the HTTP
/// client reads it (`read`), plain http only to this machine or the private network. Why not, in Chinese and in
/// English.
pub fn destination(url: &str) -> Result<String, (&'static str, &'static str)> {
    let whole = sturnus_publish::a_link(url).filter(|u| u.is_ascii());
    let Some((url, r)) = whole.and_then(|u| read(&u).map(|r| (u, r))) else {
        return Err((
            "推送地址要是一个完整的 http 或 https 地址：主机是名字（字母、数字、- 和 .）或 IP 地址，端口是不超过 65535 的数字，里面不放用户名和密码（令牌填在下面）",
            "The address is a whole http or https address: a host that is a name (letters, digits, - and .) or an IP address, a port in digits up to 65535, and no name and password in it (the token goes below)",
        ));
    };
    if !r.https && !private_host(&r.host) {
        return Err((
            "http 只用于这台机器和私有网络（Tailscale）上的地址；别的地址用 https，令牌才不会被路上的人看到",
            "Plain http only to this machine or the private network (Tailscale); any other address by https, so that no one on the way reads the token",
        ));
    }
    Ok(url)
}

/// URL as the address the deck is reached at from the phone: a whole http or https address, ASCII, with no query
/// and no `#` (a session's page is added after it), its last `/` taken off. Why not, in Chinese and in English.
pub fn deck_address(url: &str) -> Result<String, (&'static str, &'static str)> {
    match sturnus_publish::a_link(url).filter(|u| u.is_ascii() && !u.contains(['?', '#'])) {
        Some(u) => Ok(u.trim_end_matches('/').to_string()),
        None => Err((
            "手机打开 Sturnus 的地址要是一个完整的 http 或 https 地址，不带 ? 和 #",
            "The address the phone opens Sturnus at is a whole http or https address, with no ? or #",
        )),
    }
}

/// The ways a push goes out, as the settings have them: today one, a URL with its form and token.
pub fn ways(url: &str, form: Form, token: Option<String>, wait: Duration) -> Vec<Box<dyn Way>> {
    vec![Box::new(Hook {
        url: url.to_string(),
        form,
        token,
        wait,
    })]
}

/// A `POST` to a URL the person set, in FORM, with TOKEN as `Authorization: Bearer` when there is one, given WAIT for
/// all of it: no redirect followed, no proxy, https held to the system's roots. It says it is `sturnus`, and not which
/// version: the service has no need of it.
pub struct Hook {
    pub url: String,
    pub form: Form,
    pub token: Option<String>,
    pub wait: Duration,
}

fn no(zh: impl Into<String>, en: impl Into<String>) -> Why {
    (zh.into(), en.into())
}

/// A failure WHY after which one more try could go otherwise (AGAIN), or not.
fn failed(why: Why, again: bool) -> Failed {
    Failed { why, again }
}

impl Way for Hook {
    fn send(&self, said: &Said) -> Result<(), Failed> {
        // (the settings' file may have been changed by hand: the address is judged again)
        let url = destination(&self.url).map_err(|(zh, en)| failed(no(zh, en), false))?;
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .max_redirects(0)
            .proxy(None)
            .https_only(!url.starts_with("http://"))
            .timeout_global(Some(self.wait))
            .user_agent("sturnus")
            .tls_config(
                ureq::tls::TlsConfig::builder()
                    .root_certs(ureq::tls::RootCerts::PlatformVerifier)
                    .build(),
            )
            .build()
            .into();
        let (heads, body) = request(self.form, said);
        let mut req = agent.post(&url);
        for (k, v) in heads {
            req = req.header(k, v);
        }
        if let Some(t) = &self.token {
            req = req.header("Authorization", format!("Bearer {t}"));
        }
        let secs = self.wait.as_secs_f64().round().max(1.0) as i64;
        let r = req.send(&body[..]).map_err(|e| failure(e, secs))?;
        answered(r.status().as_u16())
    }
}

/// What the destination's answer STATUS means: sent, or why not and whether one more try could go otherwise (only
/// after a 5xx: the destination's own fault, which may pass).
pub fn answered(status: u16) -> Result<(), Failed> {
    match status {
        200..=299 => Ok(()),
        300..=399 => Err(failed(
            no(
                format!("回答 {status}，要转到别处：不跟过去"),
                format!("answered {status}, sending elsewhere: not followed"),
            ),
            false,
        )),
        401 | 403 => Err(failed(
            no(
                format!("回答 {status}：被拒绝了，看看令牌对不对"),
                format!("answered {status}: refused; is the token right?"),
            ),
            false,
        )),
        404 => Err(failed(
            no(
                "回答 404：那个地址上没有接收推送的东西",
                "answered 404: nothing takes pushes at that address",
            ),
            false,
        )),
        429 => Err(failed(
            no(
                "回答 429：发得太多，对方暂时不收",
                "answered 429: too many for now",
            ),
            false,
        )),
        s => Err(failed(
            no(format!("回答 {s}"), format!("answered {s}")),
            (500..=599).contains(&s),
        )),
    }
}

/// What a `ureq::Error` of sending means, in the two languages (SECS: the seconds a try is given), and whether it is
/// a failure of the network (no answer in time, no host, no connection, the connection broken, an answer that did not
/// come through whole), after which one more try could go otherwise; https that failed (a certificate) would fail
/// again.
fn failure(e: ureq::Error, secs: i64) -> Failed {
    use std::io::ErrorKind as K;
    use ureq::Error as E;
    let late = || {
        let unit = if secs == 1 { "second" } else { "seconds" };
        no(
            format!("{secs} 秒内没有回答"),
            format!("no answer in {secs} {unit}"),
        )
    };
    let net = |why: Why| failed(why, true);
    match e {
        E::Timeout(_) => net(late()),
        E::HostNotFound => net(no("找不到这个地址的主机", "its host was not found")),
        E::ConnectionFailed => net(no("连不上", "no connection")),
        E::Io(io) => net(match io.kind() {
            K::TimedOut | K::WouldBlock => late(),
            K::ConnectionRefused => no("连接被拒绝", "the connection was refused"),
            _ => no(format!("没发出去：{io}"), format!("not sent: {io}")),
        }),
        E::Protocol(why) => net(no(
            format!("回答不完整：{why}"),
            format!("the answer did not come through: {why}"),
        )),
        E::Tls(why) => failed(
            no(format!("https 没通：{why}"), format!("https failed: {why}")),
            false,
        ),
        E::Rustls(why) => failed(
            no(format!("https 没通：{why}"), format!("https failed: {why}")),
            false,
        ),
        other => failed(
            no(format!("没发出去：{other}"), format!("not sent: {other}")),
            false,
        ),
    }
}

/// WHY as it may be kept and shown: the address and the token taken out where they stand in it, anything else that
/// looks like a secret too (`sturnus_publish::fault_kept`), one line, at most 300 characters.
pub fn hidden(why: &Why, url: &str, token: Option<&str>) -> Why {
    let one = |t: &str| {
        let t = if url.is_empty() {
            t.to_string()
        } else {
            t.replace(url, "[the address]")
        };
        sturnus_publish::fault_kept(&t, token.unwrap_or(""))
    };
    (one(&why.0), one(&why.1))
}

/// A WHY in the language of the moment.
pub fn said_why(why: &Why) -> String {
    tx(&why.0, &why.1).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_http_only_where_no_one_reads_it_on_the_way() {
        for ok in [
            "http://127.0.0.1:8080/topic",
            "http://localhost/x",
            "http://100.64.0.9:2586/deck",
            "http://box.example-tail.ts.net/x",
            "http://[::1]:80/x",
            "http://[fd7a:115c:a1e0::9]/x",
            "https://ntfy.example.invalid/deck",
        ] {
            assert!(destination(ok).is_ok(), "{ok}");
        }
        for bad in [
            "",
            "ntfy.example.invalid/deck",
            "ftp://127.0.0.1/x",
            "http://192.0.2.7/x",
            "http://100.128.0.1/x",
            "http://ntfy.example.invalid/x",
            "https://user:pass@ntfy.example.invalid/x",
            "https://ntfy.example.invalid/a b",
            "https://ntfy.example.invalid/\u{e9}",
        ] {
            assert!(destination(bad).is_err(), "{bad}");
        }
        let r = |u: &str| read(u).map(|r| (r.https, r.host, r.port));
        assert_eq!(
            r("https://Box.Example:7443/x?y"),
            Some((true, "box.example".into(), Some(7443)))
        );
        assert_eq!(
            r("http://[FD7A::1]:9/"),
            Some((false, "fd7a::1".into(), Some(9)))
        );
        assert_eq!(
            deck_address("https://box.example-tail.ts.net:7443/").as_deref(),
            Ok("https://box.example-tail.ts.net:7443")
        );
        assert!(deck_address("https://box.example/#/s").is_err());
    }

    /// The address is judged as the HTTP client reads it: what the two could read otherwise is refused, whatever its
    /// scheme, and a name that only looks like one under ts.net is not one.
    #[test]
    fn the_address_is_read_as_the_client_reads_it() {
        for bad in [
            // (a port the client does not read as one: it would go to the host, port 80, in clear)
            "http://203.0.113.9:80.ts.net/topic",
            "http://ntfy.example.invalid:1.ts.net/topic",
            "https://ntfy.example.invalid:80.ts.net/topic",
            // (something after the brackets, or brackets round what is no IPv6 address)
            "http://[::1]evil.example.invalid/x",
            "http://[::1].evil.example.invalid/x",
            "http://[100.64.0.1]/x",
            "http://[127.0.0.1]/x",
            "http://[fd7a:115c:a1e0::1%25en0]/x",
            // (a port that is no number of a port, or none after its colon)
            "http://127.0.0.1:99999/x",
            "https://ntfy.example.invalid:65536/x",
            "http://127.0.0.1:/x",
            "http://a.ts.net:/x",
            "http://[::1]:x/",
            "http://127.0.0.1:8o/x",
            // (a name and a password; an escaped host; a scheme in capitals)
            "http://[::1]:80@evil.example.invalid/x",
            "http://%31%32%37.0.0.1/x",
            "http://evil.example.invalid%2f.ts.net/x",
            "HTTP://127.0.0.1/x",
            // (a name that is not one under ts.net, read as it is written)
            "http://box.ts.net./x",
            "http://ts.net/x",
            "http://localhost./x",
            "http://localhost.evil.example.invalid/x",
            "http://127.0.0.1.evil.example.invalid/x",
            "http://2130706433/x",
            "http://127.1/x",
            "http://[::ffff:127.0.0.1]/x",
        ] {
            assert!(destination(bad).is_err(), "{bad}");
        }
        for ok in [
            "http://LOCALHOST/x",
            "http://127.0.0.1:65535/x",
            "http://100.127.255.255/x",
            "http://100.64.0.1:8080/x",
            "http://box.example-tail.ts.net:2586/x",
            "https://ntfy.example.invalid:8443/x",
            "https://203.0.113.9/x",
            "https://[2001:db8::7]:443/x",
        ] {
            assert!(destination(ok).is_ok(), "{ok}");
        }
        // (what is judged is where the client goes)
        for (url, host, port) in [
            ("http://127.0.0.1:2586/x", "127.0.0.1", Some(2586)),
            ("https://[2001:DB8::7]/x", "2001:db8::7", None),
            (
                "http://127.0.0.1#@evil.example.invalid/x",
                "127.0.0.1",
                None,
            ),
        ] {
            let uri: ureq::http::Uri = url.parse().unwrap();
            let r = read(url).unwrap();
            assert_eq!((r.host.as_str(), r.port), (host, port), "{url}");
            assert_eq!(
                uri.host()
                    .unwrap()
                    .trim_matches(['[', ']'])
                    .to_ascii_lowercase(),
                r.host
            );
            assert_eq!(uri.port_u16(), r.port);
        }
        assert_eq!(
            read("https://ntfy.example.invalid/x").unwrap().place(),
            read("https://NTFY.example.invalid:443/y").unwrap().place()
        );
    }

    /// One more try only where it could go otherwise: after a 5xx, and not after an answer that would be the same.
    #[test]
    fn a_second_try_only_where_it_can_help() {
        assert_eq!(answered(204), Ok(()));
        for again in [500, 502, 503, 504] {
            assert!(answered(again).unwrap_err().again, "{again}");
        }
        for not in [301, 302, 307, 308, 400, 401, 403, 404, 405, 410, 413, 429] {
            assert!(!answered(not).unwrap_err().again, "{not}");
        }
    }

    #[test]
    fn a_reason_keeps_no_secret_and_no_address() {
        let token = concat!("tk_", "made", "up", "0123456789abcdef");
        let url = "https://ntfy.example.invalid/deck-topic";
        let why = (
            format!("没发出去：{url} Bearer {token}"),
            format!("not sent: {url} Bearer {token}"),
        );
        let h = hidden(&why, url, Some(token));
        for t in [&h.0, &h.1] {
            assert!(!t.contains(token) && !t.contains("deck-topic"), "{t}");
        }
    }
}
