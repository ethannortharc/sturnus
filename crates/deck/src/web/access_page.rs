//! The page's settings for who may come in: the browsers signed in and the paired phones listed, one of them taken
//! out, a pairing code for a phone. (`Handler._post`, the branch `what == 'access'`, 8510.)

use std::sync::Arc;

use serde_json::{Value, json};
use sturnus_base::{py, tx};

use super::gate::signed;
use super::{Answer, Route};
use crate::access::{Access, PAIR_LIFE};
use crate::config::Config;
use crate::tailnet::{Tailnet, pair_link, tailnet_urls};

/// The posted `/api/access`. Only a browser that is signed in manages access: a phone's key does not, nor does this
/// machine asking with no sign-in.
pub fn route(cfg: Arc<Config>, access: Arc<Access>, tailnet: Arc<dyn Tailnet>) -> Route {
    Arc::new(move |asked| {
        let (req, body) = (asked.req, asked.body);
        let Some(sid) = signed(req, &access) else {
            return Answer::json(req, &json!({"ok": false, "msg": "forbidden"}), 403);
        };
        let (mine, cfg) = (Access::key(&sid), cfg.all());
        let what = body.get("do").and_then(Value::as_str).unwrap_or("");
        if what == "pair" {
            // (a code for a phone, and the link a camera opens the app with)
            let Some(code) = access.pair_code() else {
                return Answer::json(req, &json!({"ok": false, "msg": Access::unwritten()}), 200);
            };
            let (url, link) = pair_link(&cfg, tailnet.as_ref(), &code);
            let mut out = json!({"ok": true, "code": code, "url": url, "link": link, "life": PAIR_LIFE as i64});
            if url.is_empty() {
                out["msg"] = json!(tx(
                    "这台机器没连 Tailscale，手机够不着它",
                    "This machine is not on Tailscale, so a phone cannot reach it"
                ));
            }
            return Answer::json(req, &out, 200);
        }
        if what == "once" {
            // (a code for one sign-in on another computer, in place of the token)
            let Some(code) = access.once_code() else {
                return Answer::json(req, &json!({"ok": false, "msg": Access::unwritten()}), 200);
            };
            return Answer::json(
                req,
                &json!({"ok": true, "code": code, "life": PAIR_LIFE as i64}),
                200,
            );
        }
        if what == "brief" {
            // (this browser, signed in for thirty days, is here for this time only from now on: its cookie goes with
            // the last window, and what it kept goes now. The page is loaded anew after it)
            // (a page left standing from an earlier sign-in of this browser does not speak for the one that is here by now)
            if body.get("as").and_then(Value::as_str) != Some(Access::mark(&mine)) {
                let msg = tx(
                    "这个浏览器里现在是另一次登录，没有动它：重新载入页面再试",
                    "This browser is signed in anew since, and that was left as it is: reload the page, then try again",
                );
                return Answer::json(req, &json!({"ok": false, "other": true, "msg": msg}), 200);
            }
            if !access.make_brief(&mine) {
                return Answer::json(req, &json!({"ok": false, "msg": Access::unwritten()}), 200);
            }
            let cookie = super::table::cookie_brief(&sid, asked.came.https);
            return Answer::json_with(req, &json!({"ok": true}), 200, &[cookie], None).forgetting();
        }
        if what == "drop" {
            // (a page left standing from an earlier sign-in of this browser ends its own, `as`, and not the one that is
            // here by now)
            let its = body.get("as").and_then(Value::as_str).unwrap_or("");
            if body.get("key").and_then(Value::as_str) == Some("me") && its != Access::mark(&mine) {
                access.drop_brief(its);
                let msg = tx(
                    "这个浏览器里现在是另一次登录，没有动它：重新载入页面，再退出",
                    "This browser is signed in anew since, and that was left as it is: reload the page, then sign out",
                );
                return Answer::json(req, &json!({"ok": false, "other": true, "msg": msg}), 200);
            }
            let key = match body.get("key") {
                Some(Value::String(k)) if k == "me" => mine.clone(),
                k => py::text_opt(k),
            };
            // (this browser is out by its cookie gone, whether or not the disk could be written; its sign-in, which nobody
            // has any more, is then over when its time is)
            if !access.drop_key(&key) && key != mine {
                return Answer::json(req, &json!({"ok": false, "msg": Access::unwritten()}), 200);
            }
            if key == mine {
                let gone = super::table::cookie_gone(asked.came.https);
                return Answer::json_with(req, &json!({"ok": true}), 200, &[gone], None)
                    .forgetting();
            }
        }
        // (the ones the check found nobody uses: those that are still so)
        let mut gone = None;
        if what == "drop_idle" {
            let keys = body.get("keys").and_then(Value::as_array);
            let keys: Vec<String> = keys.into_iter().flatten().map(py::text).collect();
            gone = access.drop_idle(&keys);
            if gone.is_none() {
                return Answer::json(req, &json!({"ok": false, "msg": Access::unwritten()}), 200);
            }
        }
        let mut out = json!({
            "ok": true,
            "sessions": access.listing(&mine),
            "devices": access.devices_listed(),
            "local": format!("http://127.0.0.1:{}", py::py_str(py::get(&cfg, "port"))),
            "tailnet": tailnet_urls(&cfg, tailnet.as_ref()),
        });
        if let Some(n) = gone {
            out["gone"] = json!(n);
        }
        Answer::json(req, &out, 200)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::web::{Req, Web};

    const ME: (&str, &str) = ("Host", "127.0.0.1:7788");

    /// A machine on a tailnet of the test's own making: nothing is asked of Tailscale.
    struct Net;

    impl Tailnet for Net {
        fn this(&self) -> (Option<String>, Option<String>) {
            (
                Some("box.example-net.ts.net".into()),
                Some("me@example.invalid".into()),
            )
        }
        fn ips(&self) -> Vec<String> {
            vec!["100.64.0.9".into()]
        }
        fn login(&self, _ip: &str) -> Option<(Option<String>, Option<String>)> {
            None
        }
    }

    fn web(cfg: Value) -> (tempfile::TempDir, Web) {
        let dir = tempfile::tempdir().unwrap();
        let conf = dir.path().join("config.json");
        std::fs::write(&conf, cfg.to_string()).unwrap();
        let access = Arc::new(Access::open(&dir.path().join("access.json")).unwrap());
        let tailnet: Arc<dyn Tailnet> = Arc::new(Net);
        let web = Web::new(access.clone(), tailnet.clone(), dir.path().join("web"));
        let cfg = Arc::new(Config::load_at(&conf));
        web.route_exact(50, "POST", "/api/access", route(cfg, access, tailnet));
        (dir, web)
    }

    fn ask(web: &Web, headers: &[(&str, &str)], body: Value) -> (u16, Value, Vec<String>) {
        let mut req = Req::new("POST", "/api/access", "127.0.0.1", headers);
        req.body = body.to_string().into_bytes();
        let a = web.handle(&req);
        let cookies = a
            .headers
            .iter()
            .filter(|(k, _)| k.eq_ignore_ascii_case("Set-Cookie"))
            .map(|(_, v)| v.clone())
            .collect();
        (a.status, serde_json::from_slice(&a.body).unwrap(), cookies)
    }

    #[test]
    fn a_machine_on_a_tailnet_gives_a_phone_its_address_and_a_link() {
        let (_dir, web) = web(json!({"port": 7788, "https": true}));
        let sid = web.access.login(&web.access.token(), "browser").0.unwrap();
        let cookie = format!("deck={sid}");
        let me = [ME, ("X-Deck", "1"), ("Cookie", cookie.as_str())];
        let (status, j, _) = ask(&web, &me, json!({"do": "pair"}));
        let code = j["code"].as_str().unwrap().to_string();
        assert_eq!(status, 200);
        assert_eq!(
            j,
            json!({"ok": true, "code": code, "url": "https://box.example-net.ts.net:7443",
                "link": format!("sturnus://pair?url=https%3A%2F%2Fbox.example-net.ts.net%3A7443&code={code}&name=box"),
                "life": 600})
        );
        // (the keys in the Python's order, with no word of a machine out of reach)
        let keys: Vec<&String> = j.as_object().unwrap().keys().collect();
        assert_eq!(keys, ["ok", "code", "url", "link", "life"]);
        // (the phone that took the code is listed, each value as the file holds it)
        let key = web
            .access
            .pair(&code, "  my   phone ", "tailnet")
            .0
            .unwrap();
        let (_, j, _) = ask(&web, &me, json!({}));
        assert_eq!(j["tailnet"], "https://box.example-net.ts.net:7443");
        assert_eq!(j["local"], "http://127.0.0.1:7788");
        let phones = j["devices"].as_array().unwrap();
        assert_eq!(phones.len(), 1);
        let keys: Vec<&String> = phones[0].as_object().unwrap().keys().collect();
        assert_eq!(keys, ["key", "name", "at", "seen", "who"]);
        assert_eq!(
            (&phones[0]["key"], &phones[0]["name"], &phones[0]["who"]),
            (
                &json!(Access::key(&key)),
                &json!("my phone"),
                &json!("tailnet")
            )
        );
        assert!(phones[0]["at"].is_f64() && phones[0]["seen"].is_f64());
        // (a phone's key manages no access; nor does a sign-in that does not hold beside it)
        let bearer = format!("Bearer {key}");
        let phone = [ME, ("X-Deck", "1"), ("Authorization", bearer.as_str())];
        assert_eq!(
            ask(&web, &phone, json!({"do": "pair"})),
            (403, json!({"ok": false, "msg": "forbidden"}), vec![])
        );
        // (the phone taken out by the browser: its key holds no more)
        let (_, j, cookies) = ask(&web, &me, json!({"do": "drop", "key": Access::key(&key)}));
        assert_eq!((j["devices"].clone(), cookies), (json!([]), vec![]));
        assert_eq!(ask(&web, &phone, json!({})).0, 401);
    }

    /// A browser signed in for thirty days goes over to "this time only": its cookie is one of the window's from then on,
    /// what it kept goes, and its page is told to keep nothing.
    #[test]
    fn a_browser_goes_over_to_this_time_only() {
        let (dir, web) = web(json!({"port": 7788}));
        std::fs::create_dir(dir.path().join("web")).unwrap();
        std::fs::write(dir.path().join("web/index.html"), "<html lang=\"zh\">").unwrap();
        let sid = web.access.login(&web.access.token(), "browser").0.unwrap();
        let cookie = format!("deck={sid}");
        let me = [ME, ("X-Deck", "1"), ("Cookie", cookie.as_str())];
        let page = || {
            let a = web.handle(&Req::new("GET", "/", "127.0.0.1", &me));
            String::from_utf8_lossy(&a.body).contains("data-brief=\"1\"")
        };
        assert!(!page());
        let mark = Access::mark(&Access::key(&sid)).to_string();
        // (a page left standing from another sign-in of this browser, or that does not say of which it is: nothing is done)
        for its in [json!("0a0a0a0a0a0a"), json!(""), Value::Null] {
            let (_, said, cookies) = ask(&web, &me, json!({"do": "brief", "as": its}));
            assert!(said["ok"] == json!(false) && said["other"] == json!(true));
            assert!(cookies.is_empty() && !page());
        }
        let mut req = Req::new("POST", "/api/access", "127.0.0.1", &me);
        req.body = json!({"do": "brief", "as": mark}).to_string().into_bytes();
        let a = web.handle(&req);
        assert_eq!(a.status, 200);
        assert_eq!(
            a.header("Set-Cookie"),
            Some(format!("deck={sid}; HttpOnly; SameSite=Strict; Path=/").as_str())
        );
        assert!(a.header("Clear-Site-Data").is_some());
        assert!(page() && web.access.brief(&sid));
        // (somebody who is not signed in changes nothing of anybody's)
        assert_eq!(
            ask(&web, &[ME, ("X-Deck", "1")], json!({"do": "brief"})).0,
            401
        );
    }

    /// The sign-ins nobody uses go by the list of the page, and the deck says how many did.
    #[test]
    fn those_nobody_uses_go_together() {
        let (dir, web) = web(json!({"port": 7788}));
        let sign = || web.access.login(&web.access.token(), "browser").0.unwrap();
        let (sid, old, used) = (sign(), sign(), sign());
        let file = dir.path().join("access.json");
        let mut d: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        d["sessions"][Access::key(&old)]["at"] = json!(sturnus_base::now() - 20.0 * 86400.0);
        d["uses_from"] = json!(1.0);
        std::fs::write(&file, d.to_string()).unwrap();
        let cookie = format!("deck={sid}");
        let me = [ME, ("X-Deck", "1"), ("Cookie", cookie.as_str())];
        let keys = [Access::key(&old), Access::key(&used)];
        let (_, said, _) = ask(&web, &me, json!({"do": "drop_idle", "keys": keys}));
        assert_eq!((&said["ok"], &said["gone"]), (&json!(true), &json!(1)));
        assert_eq!(said["sessions"].as_array().unwrap().len(), 2);
        assert!(!web.access.holds(&old) && web.access.holds(&used));
    }

    /// A page left standing from an earlier sign-in of a browser ends that one only; and who signs out is out of that
    /// browser whether or not the disk can be written, while another browser is not said to be taken out then.
    #[test]
    fn signing_out_ends_the_sign_in_the_page_is_of() {
        use std::os::unix::fs::PermissionsExt;
        let (dir, web) = web(json!({"port": 7788}));
        let sign = || web.access.login(&web.access.token(), "browser").0.unwrap();
        let (sid, other) = (sign(), sign());
        let cookie = format!("deck={sid}");
        let me = [ME, ("X-Deck", "1"), ("Cookie", cookie.as_str())];
        let drop =
            |key: &str, of: &str| ask(&web, &me, json!({"do": "drop", "key": key, "as": of}));
        let (key, others) = (Access::key(&sid), Access::key(&other));
        // (one of another, or that does not say which: it stays, and is not said to be over)
        for its in [&others[..12], "", &key[..11], &key] {
            let (_, said, cookies) = drop("me", its);
            assert!(said["ok"] == json!(false) && said["other"] == json!(true));
            assert!(cookies.is_empty() && web.access.holds(&sid) && web.access.holds(&other));
        }
        // (one for this time only, which has no page any more, is over with that)
        let brief = web
            .access
            .sign_in(&web.access.token(), "browser", Some(true));
        let brief = brief.0.unwrap();
        drop("me", Access::mark(&Access::key(&brief)));
        assert!(!web.access.holds(&brief) && web.access.holds(&sid));
        // SAFETY: geteuid cannot fail. (root writes where nobody may)
        if unsafe { libc::geteuid() } != 0 {
            let may = |mode| {
                std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(mode)).unwrap()
            };
            may(0o500);
            let (taken, out) = (drop(&others, ""), drop("me", &key[..12]));
            may(0o700);
            assert_eq!(taken.1, json!({"ok": false, "msg": Access::unwritten()}));
            assert!(out.1 == json!({"ok": true}) && out.2[0].contains("Max-Age=0"));
        }
        let (_, said, cookies) = drop("me", &key[..12]);
        assert!(said == json!({"ok": true}) && cookies[0].contains("Max-Age=0"));
        assert!(!web.access.holds(&sid) && web.access.holds(&other));
    }

    /// Fixed in 0.45.1: with the setting `tailnet` off and `https` on, a browser that came through `tailscale serve`
    /// signs in (a cookie marked Secure) and is let in by that cookie after (the deck answered "forbidden"); the page
    /// still shows no address of the tailnet and gives a phone none, as with the setting off.
    #[test]
    fn with_the_tailnet_off_a_browser_through_tailscale_serve_signs_in() {
        let cfg = json!({"port": 7788, "tailnet": false, "https": true});
        let dir = tempfile::tempdir().unwrap();
        let conf = dir.path().join("config.json");
        std::fs::write(&conf, cfg.to_string()).unwrap();
        let access = Arc::new(Access::open(&dir.path().join("access.json")).unwrap());
        let tailnet = crate::tailnet::deck_kind(&cfg, false, false).over(Arc::new(Net));
        let web = Web::new(access.clone(), tailnet.clone(), dir.path().join("web"));
        let cfg = Arc::new(Config::load_at(&conf));
        web.route_exact(50, "POST", "/api/access", route(cfg, access, tailnet));
        web.route_exact(
            50,
            "GET",
            "/api/state",
            Arc::new(|asked| Answer::json(asked.req, &json!({"via": asked.came.via}), 200)),
        );
        // (as `tailscale serve` hands a request on: from this machine, under the machine's tailnet name, the browser
        // saying it is the deck's own page asking)
        let served = [
            ("Host", "box.example-net.ts.net"),
            ("X-Forwarded-Host", "box.example-net.ts.net:7443"),
            ("X-Forwarded-For", "100.64.0.7"),
            ("X-Forwarded-Proto", "https"),
            ("Tailscale-User-Login", "me@example.invalid"),
            ("Origin", "https://box.example-net.ts.net:7443"),
            ("Sec-Fetch-Site", "same-origin"),
            ("X-Deck", "1"),
        ];
        let mut login = Req::new("POST", "/api/login", "127.0.0.1", &served);
        login.body = json!({"token": web.access.token()})
            .to_string()
            .into_bytes();
        let a = web.handle(&login);
        assert_eq!(a.status, 200, "{}", String::from_utf8_lossy(&a.body));
        let set: Vec<&String> = a
            .headers
            .iter()
            .filter(|(k, _)| k.eq_ignore_ascii_case("Set-Cookie"))
            .map(|(_, v)| v)
            .collect();
        assert_eq!(set.len(), 1);
        assert!(set[0].ends_with("; Secure"), "{}", set[0]);
        let sid = set[0]
            .strip_prefix("deck=")
            .and_then(|v| v.split(';').next())
            .unwrap();
        let cookie = format!("deck={sid}");
        let mut with = served.to_vec();
        with.push(("Cookie", cookie.as_str()));
        let state = web.handle(&Req::new("GET", "/api/state", "127.0.0.1", &with));
        assert_eq!(
            (
                state.status,
                serde_json::from_slice::<Value>(&state.body).unwrap()
            ),
            (200, json!({"via": "100.64.0.7（me@example.invalid）"}))
        );
        // (no address of the tailnet shown, none given to a phone)
        let (status, j, _) = ask(&web, &with, json!({}));
        assert_eq!((status, &j["tailnet"]), (200, &json!("")));
        let (_, j, _) = ask(&web, &with, json!({"do": "pair"}));
        assert_eq!((&j["url"], &j["link"]), (&json!(""), &json!("")));
        // (the same handed on with another login: not let in)
        let mut guest = served.to_vec();
        guest[4] = ("Tailscale-User-Login", "guest@example.invalid");
        guest.push(("Cookie", cookie.as_str()));
        assert_eq!(
            web.handle(&Req::new("GET", "/api/state", "127.0.0.1", &guest))
                .status,
            403
        );
    }

    #[test]
    fn signing_out_over_https_takes_back_a_cookie_marked_secure() {
        let (_dir, web) = web(json!({"port": 7788, "https": true}));
        let sid = web.access.login(&web.access.token(), "browser").0.unwrap();
        let cookie = format!("deck={sid}");
        // (as `tailscale serve` hands a request on: from this machine, under the machine's tailnet name)
        let me = [
            ("Host", "box.example-net.ts.net:7443"),
            ("X-Forwarded-For", "100.64.0.7"),
            ("X-Forwarded-Proto", "https"),
            ("Tailscale-User-Login", "me@example.invalid"),
            ("X-Deck", "1"),
            ("Cookie", cookie.as_str()),
        ];
        let key = Access::key(&sid);
        let (status, j, cookies) = ask(
            &web,
            &me,
            json!({"do": "drop", "key": "me", "as": Access::mark(&key)}),
        );
        assert_eq!((status, j), (200, json!({"ok": true})));
        assert_eq!(
            cookies,
            ["deck=; HttpOnly; SameSite=Strict; Path=/; Max-Age=0; Secure"]
        );
        assert!(!web.access.check(&sid));
    }
}
