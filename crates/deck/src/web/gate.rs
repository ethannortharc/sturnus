//! Who may come in. (`Handler.who`, `signed`, `own_origin`, `gate`.)
//!
//! A request is let in when it comes from this machine or one of the owner's own devices on the tailnet, names this
//! machine (no DNS rebinding), is the deck's own page asking (not another page of this or another site, though a
//! browser sends the sign-in with what such a page asks for), and carries a sign-in that holds: a browser's cookie,
//! or a paired phone's key. A few things need no sign-in: what the sign-in page itself is made of, signing in, and
//! pairing.

use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Value, json};
use sturnus_base::tx;

use super::answer::Answer;
use super::req::Req;
use crate::access::Access;
use crate::tailnet::Tailnet;

/// (what the sign-in page itself needs; and `there.sh`, that a computer is looked over with: asked for in a terminal, which
/// has no sign-in, and with nothing of the deck's content in it)
static OPEN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^/(fonts/[A-Za-z0-9._-]+|login\.html|style\.css|icon\.svg|icon-180\.png|there\.sh)$",
    )
    .unwrap()
});
static DECK_COOKIE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?:^|;\s*)deck=([^;]+)").unwrap());

/// Who came in, and how.
#[derive(Clone, Debug, PartialEq)]
pub struct Came {
    /// `本机`, or the device and its address on the tailnet.
    pub via: String,
    /// Through `tailscale serve` (https, by this machine's tailnet name).
    pub https: bool,
}

/// Why a request was turned away.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// Not from here, or not the deck's own page asking.
    Forbidden,
    /// No sign-in that holds.
    SignIn,
    /// The same, asking for the page itself: the sign-in page is shown in its place.
    LoginPage,
}

impl Refused {
    /// The answer a refusal is told with. `web`: the folder of the page's files.
    pub fn answer(&self, req: &Req, web: &std::path::Path) -> Answer {
        match self {
            Refused::Forbidden => Answer::json(req, &json!({"ok": false, "msg": "forbidden"}), 403),
            Refused::SignIn => Answer::json(
                req,
                &json!({"ok": false, "msg": tx("要先登录", "Sign in first"), "login": true}),
                401,
            ),
            Refused::LoginPage => Answer::file(req, web, "login.html"),
        }
    }
}

/// `本机`; or, from the tailnet (straight to this machine's Tailscale address, or through tailscale serve), the
/// owner's own devices only; none for anyone else. A request must also name this machine (no DNS rebinding).
pub fn who(req: &Req, tailnet: &dyn Tailnet) -> Option<Came> {
    let said = req
        .header("X-Forwarded-Host")
        .filter(|h| !h.is_empty())
        .or(req.header("Host"))
        .unwrap_or("");
    let host = said
        .rsplit_once(':')
        .map_or(said, |(h, _)| h)
        .trim_matches(|c| c == '[' || c == ']')
        .to_lowercase();
    let login = req.header("Tailscale-User-Login").filter(|l| !l.is_empty());
    let (name, owner) = tailnet.this();
    if req.peer == "127.0.0.1" || req.peer == "::1" {
        // (tailscale serve also comes from here, with X-Forwarded-*: a peer it gives no login, a tagged machine or a
        // Funnel visitor, could name localhost as its host, and is not this machine)
        let proxied = ["X-Forwarded-For", "X-Forwarded-Host", "X-Forwarded-Proto"]
            .iter()
            .any(|h| req.header(h).is_some_and(|v| !v.is_empty()));
        if ["127.0.0.1", "localhost", "::1"].contains(&host.as_str()) && login.is_none() && !proxied
        {
            return Some(Came {
                via: "本机".to_string(),
                https: false,
            });
        }
        // (tailscale serve: it sets the login itself)
        if let (Some(name), Some(owner)) = (&name, &owner)
            && host == *name
            && login == Some(owner.as_str())
        {
            let from = req
                .header("X-Forwarded-For")
                .filter(|v| !v.is_empty())
                .unwrap_or("tailnet");
            return Some(Came {
                via: format!("{from}（{owner}）"),
                https: true,
            });
        }
        return None;
    }
    let mut names: Vec<String> = tailnet.ips();
    if let Some(name) = &name {
        names.push(name.clone());
        names.push(name.split('.').next().unwrap_or("").to_string());
    }
    names.retain(|n| !n.is_empty());
    let (who_login, who_name) = tailnet.login(&req.peer)?;
    // (only the owner's own devices, not ones shared in)
    if names.contains(&host) && who_login.is_some() && owner.is_some() && who_login == owner {
        let device = who_name
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| req.peer.clone());
        return Some(Came {
            via: format!("{device}（{}）", req.peer),
            https: false,
        });
    }
    None
}

/// The sign-in a request carries, when it carries one that holds: among everything it sends under that name, the
/// first few of them. A browser keeps cookies by a machine's name, not by its port: another page of the same name (a
/// tool the person runs, a page the deck passes on) can put one of the same name before the real one, and one that
/// does not hold is passed over, not taken for "not signed in".
pub fn signed(req: &Req, access: &Access) -> Option<String> {
    cookies(req).into_iter().find(|v| access.check(v))
}

/// Whether the browser that asks carries a sign-in that is over and is to forget what it kept (`Access::forgets`).
pub fn forgets(req: &Req, access: &Access) -> bool {
    cookies(req).iter().any(|v| access.forgets(v))
}

/// What a request sends under the name of the sign-in, the first few of them.
fn cookies(req: &Req) -> Vec<String> {
    let said: Vec<String> = req
        .header_all("Cookie")
        .iter()
        .flat_map(|line| {
            DECK_COOKIE
                .captures_iter(line)
                .map(|m| m[1].to_string())
                .collect::<Vec<_>>()
        })
        .collect();
    said.into_iter().take(8).collect()
}

/// The host and port of `scheme://host[:port]…` or `//host[:port]…`, as `urlsplit` gives them: the host in lower
/// case without its brackets, the port a number or none. An error for a port that is none.
fn host_port(rest: &str) -> Result<(String, Option<u32>), ()> {
    let netloc = rest.split(['/', '?', '#']).next().unwrap_or("");
    let netloc = netloc.rsplit_once('@').map_or(netloc, |(_, h)| h);
    let (host, port) = if let Some(inner) = netloc.strip_prefix('[') {
        let (h, after) = inner.split_once(']').ok_or(())?;
        (h, after.strip_prefix(':'))
    } else {
        match netloc.rsplit_once(':') {
            Some((h, p)) => (h, Some(p)),
            None => (netloc, None),
        }
    };
    let port = match port {
        Some("") | None => None,
        Some(p) if p.chars().all(|c| c.is_ascii_digit()) => {
            Some(p.parse::<u32>().ok().filter(|n| *n <= 65535).ok_or(())?)
        }
        Some(_) => return Err(()),
    };
    Ok((host.to_lowercase(), port))
}

/// Whether what a browser says a request comes from (`Origin`) is this deck's own address, to the port: the address
/// the request itself was made to. A request that says nothing of it (a program; a browser going to a page) is not
/// judged by it. Another port of the same machine is another page's: a tool the person runs there, a page the deck
/// passes on; the browser sends the deck's sign-in with what such a page asks for, and for a socket it says nothing
/// else of where the asking comes from.
pub fn own_origin(req: &Req) -> bool {
    let Some(said) = req.header("Origin") else {
        return true;
    };
    let said = said.trim();
    let Some((scheme, rest)) = said.split_once("://") else {
        return false;
    };
    let scheme = scheme.to_lowercase();
    if scheme != "http" && scheme != "https" {
        return false;
    }
    let mine = req
        .header("X-Forwarded-Host")
        .filter(|h| !h.is_empty())
        .or(req.header("Host"))
        .unwrap_or("")
        .trim();
    let (Ok((host, port)), Ok((my_host, my_port))) = (host_port(rest), host_port(mine)) else {
        return false;
    };
    let usual = if scheme == "https" { 443 } else { 80 };
    !host.is_empty() && (host, port.unwrap_or(usual)) == (my_host, my_port.unwrap_or(usual))
}

/// Whether the request may go on. `agent_job`: whether a token names a job an agent is doing for the deck now (such an
/// agent, on this machine, may ask for that job's tools and nothing else).
pub fn gate(
    req: &Req,
    access: &Access,
    tailnet: &dyn Tailnet,
    agent_job: &dyn Fn(&str) -> bool,
) -> Result<Came, Refused> {
    let came = who(req, tailnet).ok_or(Refused::Forbidden)?;
    let bare = req.bare();
    // (what a browser says of where a request comes from: one that another page made, of this site or another, is not
    // the deck's own page asking, though the browser sends the sign-in with it. A program that is no browser says
    // nothing of it, and is known by its key)
    let site = req
        .header("Sec-Fetch-Site")
        .filter(|s| !s.is_empty())
        .unwrap_or("none")
        .to_lowercase();
    if bare.starts_with("/api/")
        && (!["same-origin", "none"].contains(&site.as_str()) || !own_origin(req))
    {
        return Err(Refused::Forbidden);
    }
    let (get, post) = (req.method == "GET", req.method == "POST");
    // (an agent at a job of the deck's, on this machine, by its job's token: that job's tools and nothing else)
    if post && ["/api/agent/tools", "/api/agent/call"].contains(&bare) {
        return if came.via == "本机" && agent_job(req.header("X-Sturnus-Agent").unwrap_or("")) {
            Ok(came)
        } else {
            Err(Refused::Forbidden)
        };
    }
    let auth = req.header("Authorization").unwrap_or("");
    let device = || {
        auth.strip_prefix("Bearer ")
            .and_then(|key| access.device(key.trim()))
            .is_some_and(|d: Value| sturnus_base::py::truthy(&d))
    };
    if signed(req, access).is_some()
        || device()
        || (get && OPEN.is_match(bare))
        || (post && ["/api/login", "/api/app/pair"].contains(&bare))
    {
        return Ok(came);
    }
    if get && ["/", "/index.html"].contains(&bare) {
        return Err(Refused::LoginPage);
    }
    Err(Refused::SignIn)
}

#[cfg(test)]
mod tests {
    //! What `tests/test_app.py` (`OverHttp`, `Relay`) holds the gate to, here without a socket.
    use super::*;
    use crate::tailnet::NoTailnet;

    struct Net;
    impl Tailnet for Net {
        fn this(&self) -> (Option<String>, Option<String>) {
            (
                Some("box.example-net.ts.net".into()),
                Some("owner@example.invalid".into()),
            )
        }
        fn ips(&self) -> Vec<String> {
            vec!["100.64.0.7".into()]
        }
        fn login(&self, ip: &str) -> Option<(Option<String>, Option<String>)> {
            match ip {
                "100.64.0.9" => Some((
                    Some("owner@example.invalid".into()),
                    Some("my-phone".into()),
                )),
                "100.64.0.8" => Some((
                    Some("guest@example.invalid".into()),
                    Some("their-laptop".into()),
                )),
                _ => None,
            }
        }
    }

    fn access() -> (tempfile::TempDir, Access) {
        let dir = tempfile::tempdir().unwrap();
        let a = Access::open(&dir.path().join("access.json")).unwrap();
        (dir, a)
    }

    const ME: (&str, &str) = ("Host", "127.0.0.1:7788");

    #[test]
    fn this_machine_and_the_owner_s_own_devices_come_in_and_nobody_else() {
        let via = |req: Req| who(&req, &Net).map(|c| (c.via, c.https));
        assert_eq!(
            via(Req::new("GET", "/", "127.0.0.1", &[ME])),
            Some(("本机".into(), false))
        );
        assert_eq!(
            via(Req::new("GET", "/", "::1", &[("Host", "[::1]:7788")])),
            Some(("本机".into(), false))
        );
        assert_eq!(
            via(Req::new("GET", "/", "127.0.0.1", &[("Host", "localhost")])),
            Some(("本机".into(), false))
        );
        // (a name of its own choosing that points here is not this machine)
        assert_eq!(
            via(Req::new(
                "GET",
                "/",
                "127.0.0.1",
                &[("Host", "rebound.example:7788")]
            )),
            None
        );
        // (tailscale serve also comes from here: a peer it gives no login could name localhost as its host)
        assert_eq!(
            via(Req::new(
                "GET",
                "/",
                "127.0.0.1",
                &[ME, ("X-Forwarded-For", "100.64.0.8")]
            )),
            None
        );
        assert_eq!(
            via(Req::new(
                "GET",
                "/",
                "127.0.0.1",
                &[ME, ("Tailscale-User-Login", "owner@example.invalid")]
            )),
            None
        );
        let served = [
            ("Host", "box.example-net.ts.net"),
            ("X-Forwarded-For", "100.64.0.9"),
            ("X-Forwarded-Host", "box.example-net.ts.net:7443"),
            ("Tailscale-User-Login", "owner@example.invalid"),
        ];
        assert_eq!(
            via(Req::new("GET", "/", "127.0.0.1", &served)),
            Some(("100.64.0.9（owner@example.invalid）".into(), true))
        );
        let other = [
            served[0],
            served[1],
            served[2],
            ("Tailscale-User-Login", "guest@example.invalid"),
        ];
        assert_eq!(via(Req::new("GET", "/", "127.0.0.1", &other)), None);
        // (straight to this machine's tailnet address or name: the owner's devices, not ones shared in, not others)
        assert_eq!(
            via(Req::new(
                "GET",
                "/",
                "100.64.0.9",
                &[("Host", "100.64.0.7:7788")]
            )),
            Some(("my-phone（100.64.0.9）".into(), false))
        );
        assert_eq!(
            via(Req::new("GET", "/", "100.64.0.9", &[("Host", "box:7788")])),
            Some(("my-phone（100.64.0.9）".into(), false))
        );
        assert_eq!(
            via(Req::new(
                "GET",
                "/",
                "100.64.0.8",
                &[("Host", "100.64.0.7:7788")]
            )),
            None
        );
        assert_eq!(
            via(Req::new(
                "GET",
                "/",
                "100.64.0.9",
                &[("Host", "elsewhere.example:7788")]
            )),
            None
        );
        assert_eq!(
            via(Req::new(
                "GET",
                "/",
                "192.0.2.5",
                &[("Host", "100.64.0.7:7788")]
            )),
            None
        );
        assert_eq!(
            who(
                &Req::new("GET", "/", "100.64.0.9", &[("Host", "100.64.0.7:7788")]),
                &NoTailnet
            ),
            None
        );
    }

    /// A machine on a made-up tailnet: its address 100.64.0.1, the owner's phone at 100.64.0.7.
    struct Made;
    impl Tailnet for Made {
        fn this(&self) -> (Option<String>, Option<String>) {
            (
                Some("box.tail0000.ts.net".into()),
                Some("someone@example.com".into()),
            )
        }
        fn ips(&self) -> Vec<String> {
            vec!["100.64.0.1".into()]
        }
        fn login(&self, ip: &str) -> Option<(Option<String>, Option<String>)> {
            (ip == "100.64.0.7").then(|| {
                (
                    Some("someone@example.com".into()),
                    Some("their-phone".into()),
                )
            })
        }
    }

    /// Fixed in 0.45.1: with the setting `tailnet` off and `https` on, what `tailscale serve` hands on under this
    /// machine's name with the owner's login is let in (the Python's door asked Tailscale whatever the setting said;
    /// the deck answered "forbidden"). Nothing that comes straight from the tailnet is, as nothing of the deck listens
    /// there; and this machine is itself whatever the settings say.
    #[test]
    fn with_the_tailnet_off_what_tailscale_serve_hands_on_still_comes_in() {
        use crate::tailnet::deck_kind;
        let net = |cfg: Value| deck_kind(&cfg, false, false).over(std::sync::Arc::new(Made));
        let (whole, served, off) = (
            net(json!({"https": true})),
            net(json!({"tailnet": false, "https": true})),
            net(json!({"tailnet": false, "https": false})),
        );
        let via = |headers: &[(&str, &str)], peer: &str, t: &dyn Tailnet| {
            who(&Req::new("GET", "/", peer, headers), t).map(|c| (c.via, c.https))
        };
        let handed = |host: &'static str, login: &'static str| {
            [
                ("Host", "box.tail0000.ts.net"),
                ("X-Forwarded-Host", host),
                ("X-Forwarded-For", "100.64.0.7"),
                ("X-Forwarded-Proto", "https"),
                ("Tailscale-User-Login", login),
            ]
        };
        let owner = handed("box.tail0000.ts.net:7443", "someone@example.com");
        let came = Some(("100.64.0.7（someone@example.com）".to_string(), true));
        assert_eq!(via(&owner, "127.0.0.1", served.as_ref()), came);
        assert_eq!(via(&owner, "127.0.0.1", whole.as_ref()), came);
        assert_eq!(via(&owner, "127.0.0.1", off.as_ref()), None);
        // (another login, or another host named: not)
        let guest = handed("box.tail0000.ts.net:7443", "guest@example.com");
        assert_eq!(via(&guest, "127.0.0.1", served.as_ref()), None);
        let elsewhere = handed("elsewhere.example:7443", "someone@example.com");
        assert_eq!(via(&elsewhere, "127.0.0.1", served.as_ref()), None);
        // (straight from the owner's phone to this machine's tailnet address or name: in only where the deck stands on
        // the tailnet itself)
        for host in ["100.64.0.1:7788", "box:7788", "box.tail0000.ts.net:7788"] {
            let straight = [("Host", host)];
            let phone = Some(("their-phone（100.64.0.7）".to_string(), false));
            assert_eq!(
                via(&straight, "100.64.0.7", whole.as_ref()),
                phone,
                "{host}"
            );
            assert_eq!(
                via(&straight, "100.64.0.7", served.as_ref()),
                None,
                "{host}"
            );
            assert_eq!(via(&straight, "100.64.0.7", off.as_ref()), None, "{host}");
        }
        // (this machine, with nothing handed on: itself in all three)
        for t in [&whole, &served, &off] {
            assert_eq!(
                via(&[ME], "127.0.0.1", t.as_ref()),
                Some(("本机".into(), false))
            );
        }
    }

    #[test]
    fn only_the_deck_s_own_page_asks_the_api() {
        let (_d, a) = access();
        let sid = a.login(&a.token(), "browser").0.unwrap();
        let cookie = format!("deck={sid}");
        let ask = |more: &[(&str, &str)]| {
            let mut h = vec![ME, ("Cookie", cookie.as_str())];
            h.extend_from_slice(more);
            gate(
                &Req::new("GET", "/api/desk", "127.0.0.1", &h),
                &a,
                &NoTailnet,
                &|_| false,
            )
            .is_ok()
        };
        let got: Vec<bool> = [
            vec![],
            vec![("Origin", "http://127.0.0.1:7788")],
            vec![("Origin", "HTTP://127.0.0.1:7788")],
            vec![("Origin", "http://127.0.0.1:9999")], // (another port of this machine is another page's)
            vec![("Origin", "http://localhost:7788")],
            vec![("Origin", "null")],
            vec![("Origin", "https://127.0.0.1:7788")], // (the same name and port by https: the same address, as the Python takes it)
            vec![("Origin", "http://127.0.0.1:x")],
            vec![("Sec-Fetch-Site", "same-origin")],
            vec![("Sec-Fetch-Site", "same-site")],
            vec![("Sec-Fetch-Site", "cross-site")],
            vec![("Sec-Fetch-Site", "none")],
        ]
        .iter()
        .map(|h| ask(h))
        .collect();
        assert_eq!(
            got,
            [
                true, true, true, false, false, false, true, false, true, false, false, true
            ]
        );
        // (the port that is usual for the scheme need not be said)
        let on80 = Req::new(
            "GET",
            "/api/desk",
            "127.0.0.1",
            &[
                ("Host", "localhost"),
                ("Origin", "http://localhost:80"),
                ("Cookie", &cookie),
            ],
        );
        assert!(gate(&on80, &a, &NoTailnet, &|_| false).is_ok());
    }

    #[test]
    fn a_sign_in_that_holds_is_found_among_those_that_do_not() {
        let (_d, a) = access();
        let sid = a.login(&a.token(), "browser").0.unwrap();
        let with = |cookie: String| {
            gate(
                &Req::new("GET", "/api/desk", "127.0.0.1", &[ME, ("Cookie", &cookie)]),
                &a,
                &NoTailnet,
                &|_| false,
            )
        };
        // (a sign-in that does not hold, put before the one that does by another page of this name: passed over, not taken for "not signed in")
        assert!(with(format!("deck=bogus; deck={sid}")).is_ok());
        assert!(with(format!("deck=a; deck=b; deck={sid}; x=1")).is_ok());
        assert_eq!(with("deck=bogus".into()), Err(Refused::SignIn));
        assert_eq!(with(format!("notdeck={sid}")), Err(Refused::SignIn));
        assert_eq!(
            with(format!("{}; deck={sid}", ["deck=x"; 9].join("; "))),
            Err(Refused::SignIn)
        );
    }

    #[test]
    fn what_needs_no_sign_in_and_what_does() {
        let (_d, a) = access();
        let ask = |method: &str, path: &str, more: &[(&str, &str)]| {
            let mut h = vec![ME];
            h.extend_from_slice(more);
            gate(
                &Req::new(method, path, "127.0.0.1", &h),
                &a,
                &NoTailnet,
                &|tok| tok == "job-1",
            )
        };
        for open in [
            "/login.html",
            "/style.css",
            "/icon.svg",
            "/icon-180.png",
            "/fonts/a.woff2",
        ] {
            assert!(ask("GET", open, &[]).is_ok(), "{open}");
        }
        assert_eq!(ask("GET", "/", &[]), Err(Refused::LoginPage));
        assert_eq!(ask("GET", "/index.html", &[]), Err(Refused::LoginPage));
        assert_eq!(ask("GET", "/app.js", &[]), Err(Refused::SignIn));
        assert_eq!(ask("GET", "/api/state", &[]), Err(Refused::SignIn));
        assert!(ask("POST", "/api/login", &[]).is_ok());
        assert!(ask("POST", "/api/app/pair", &[]).is_ok());
        assert_eq!(ask("GET", "/api/login", &[]), Err(Refused::SignIn));
        // (a paired phone's key)
        let key = a
            .pair(&a.pair_code().unwrap(), "phone", "tailnet")
            .0
            .unwrap();
        assert!(
            ask(
                "GET",
                "/api/app/state",
                &[("Authorization", &format!("Bearer {key}"))]
            )
            .is_ok()
        );
        assert_eq!(
            ask(
                "GET",
                "/api/app/state",
                &[("Authorization", "Bearer wrong")]
            ),
            Err(Refused::SignIn)
        );
        // (an agent at a job: by its job's token, from this machine, and those two calls only)
        assert!(ask("POST", "/api/agent/call", &[("X-Sturnus-Agent", "job-1")]).is_ok());
        assert_eq!(
            ask("POST", "/api/agent/tools", &[("X-Sturnus-Agent", "no-job")]),
            Err(Refused::Forbidden)
        );
        assert_eq!(
            ask(
                "POST",
                "/api/agent/tools",
                &[("Authorization", &format!("Bearer {key}"))]
            ),
            Err(Refused::Forbidden)
        );
        assert_eq!(
            ask("POST", "/api/matter", &[("X-Sturnus-Agent", "job-1")]),
            Err(Refused::SignIn)
        );
        let web = tempfile::tempdir().unwrap();
        std::fs::write(web.path().join("login.html"), "<title>sign in</title>").unwrap();
        let req = Req::new("GET", "/", "127.0.0.1", &[ME]);
        assert_eq!(
            Refused::LoginPage.answer(&req, web.path()).body,
            b"<title>sign in</title>"
        );
        assert_eq!(Refused::SignIn.answer(&req, web.path()).status, 401);
        assert_eq!(
            Refused::Forbidden.answer(&req, web.path()).body,
            b"{\"ok\": false, \"msg\": \"forbidden\"}"
        );
    }
}
