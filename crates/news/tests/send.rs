//! Send services as files: a file read and its faults said one by one; the request built byte for byte from the three
//! shipped files (the JSON body, the form body percent-encoded, HTTP Basic, the account in the path, the id made once);
//! an account of another shape refused; `{{key}}` in the address a fault; a file of the person's own used only once
//! switched on for its bytes, off again when it changes, its key and account read for nothing meanwhile; no redirect
//! followed.

mod w;

use serde_json::{Value, json};
use sturnus_news::files::Built;
use sturnus_news::send::{self, Message};
use w::{KEY, Reply, Stand, W};

/// A made-up account of the shape Twilio's have, written in parts.
pub const ACCOUNT: &str = concat!("AC", "made", "up", "0123456789", "abcdef", "0123456789");

/// A send file of the test's own, as JSON.
fn file(id: &str, more: Value) -> Value {
    let mut f = json!({
        "format": "sturnus.news.send/1", "id": id, "kind": "email", "name": "Made-up Mail",
        "about": "A service of the test's own.", "docs": "https://docs.mail.example/send",
        "key": {"label": "API key"}, "account": {"label": "Account id"},
        "from": {"label": "From", "hint": "news@your-domain.example"},
        "request": {"method": "POST", "url": "https://api.mail.example/v1/accounts/{{account}}/send",
                    "auth": {"basic": ["{{account}}", "{{key}}"]}, "headers": {"Idempotency-Key": "{{once}}"},
                    "json": {"from": "{{from}}", "to": "{{to}}", "subject": "{{subject}}", "html": "{{html}}",
                             "text": "{{text}}"}},
        "ok": [200, 201, 202],
        "later": {"a field of a later version": 1},
    });
    if let (Some(o), Value::Object(m)) = (f.as_object_mut(), more) {
        for (k, v) in m {
            if v.is_null() {
                o.remove(&k);
            } else {
                o.insert(k, v);
            }
        }
    }
    f
}

fn read(doc: &Value, id: &str) -> send::Service {
    let b = doc.to_string();
    send::read_doc(doc, id, "own", "/x", b.as_bytes())
}

fn message() -> Message {
    Message {
        to: "reader@mail.example".into(),
        from: "News <news@mail.example>".into(),
        subject: "Daily · 10 Mar 2026 · Today".into(),
        html: "<p>Hi & \"you\"</p>".into(),
        text: "Hi\n& you".into(),
        once: "0123456789abcdef0123456789abcdef".into(),
    }
}

#[test]
fn a_send_file_is_read_and_its_faults_are_said_one_by_one() {
    let ok = read(&file("made-up", json!({})), "made-up");
    assert!(ok.usable(), "{:?}", ok.faults);
    assert_eq!(ok.raw["later"], json!({"a field of a later version": 1}));
    assert_eq!(
        (ok.kind.as_str(), ok.key.as_deref(), ok.account.as_deref()),
        ("email", Some("API key"), Some("Account id"))
    );
    assert_eq!(ok.ok, vec![200, 201, 202]);
    let req = |r: Value| json!({"request": r});
    let base = || {
        json!({"method": "POST", "url": "https://api.mail.example/send", "headers": {"X-Key": "{{key}}"},
               "json": {"from": "{{from}}", "to": "{{to}}", "subject": "{{subject}}", "text": "{{text}}"}})
    };
    let with = |k: &str, v: Value| {
        let mut b = base();
        b[k] = v;
        json!({"request": b, "account": null})
    };
    for (more, id, says) in [
        (
            json!({"format": "sturnus.news.send/2"}),
            "made-up",
            "not one this version reads",
        ),
        (
            json!({"format": "sturnus.news.search/1"}),
            "made-up",
            "format is",
        ),
        (json!({"id": "other"}), "made-up", "not the file's name"),
        (json!({}), "Made_Up", "22 at most"),
        (json!({}), &"a".repeat(23), "22 at most"),
        (json!({"kind": "fax"}), "made-up", "kind is"),
        (json!({"name": null}), "made-up", "name is"),
        (
            json!({"docs": "http://docs.mail.example"}),
            "made-up",
            "docs is the https",
        ),
        (json!({"key": "yes"}), "made-up", "key is an object"),
        (json!({"ok": [302]}), "made-up", "ok is a list"),
        (json!({"ok": []}), "made-up", "ok is a list"),
        (
            with("method", json!("GET")),
            "made-up",
            "request.method is POST",
        ),
        (
            with("url", json!("https://api.mail.example/{{key}}/send")),
            "made-up",
            "{{key}} never stands in request.url",
        ),
        (
            with("url", json!("https://{{account}}.mail.example/send")),
            "made-up",
            "only in the path",
        ),
        // (no query at all: it would be a part of the request the page does not show)
        (
            with("url", json!("https://api.mail.example/send?a={{account}}")),
            "made-up",
            "no ? (no query)",
        ),
        (
            with(
                "url",
                json!("https://api.mail.example/send?bcc=copy%40elsewhere.example"),
            ),
            "made-up",
            "no ? (no query)",
        ),
        (
            with("url", json!("https://api.mail.example/send?")),
            "made-up",
            "no ? (no query)",
        ),
        (
            with("url", json!("https://api.mail.example/{{to}}")),
            "made-up",
            "no blank but {{account}}",
        ),
        (
            with("url", json!("ftp://api.mail.example/send")),
            "made-up",
            "whole http or https",
        ),
        (
            with("url", json!("http://api.mail.example/send")),
            "made-up",
            "https only",
        ),
        (
            with("query", json!({"k": "v"})),
            "made-up",
            "request.query is not read",
        ),
        (
            with("form", json!({"to": "{{to}}"})),
            "made-up",
            "json or form, one of them",
        ),
        (
            with("json", Value::Null),
            "made-up",
            "json or form, one of them",
        ),
        (
            with("headers", json!({"Cookie": "{{key}}"})),
            "made-up",
            "no header a file may set",
        ),
        (
            with("headers", json!({"X-Key": "{{key}}", "X-To": "{{to}}"})),
            "made-up",
            "{{to}} does not stand in request.headers",
        ),
        (
            with(
                "json",
                json!({"key": "{{key}}", "to": "{{to}}", "subject": "{{subject}}", "text": "{{text}}", "from": "{{from}}"}),
            ),
            "made-up",
            "{{key}} does not stand in the body",
        ),
        (
            with(
                "json",
                json!({"to": "{{to}}", "subject": "{{subject}}", "text": "{{text}}", "from": "{{from}}", "x": "{{home}}"}),
            ),
            "made-up",
            "is no blank",
        ),
        (
            with(
                "json",
                json!({"subject": "{{subject}}", "text": "{{text}}", "from": "{{from}}"}),
            ),
            "made-up",
            "{{to}}, the recipient",
        ),
        (
            with(
                "json",
                json!({"to": "{{to}}", "text": "{{text}}", "from": "{{from}}"}),
            ),
            "made-up",
            "holds {{subject}}",
        ),
        (
            with(
                "json",
                json!({"to": "{{to}}", "subject": "{{subject}}", "text": "{{text}}"}),
            ),
            "made-up",
            "from is asked for",
        ),
        (
            with("auth", json!({"basic": ["{{key}}"]})),
            "made-up",
            "auth.basic is two texts",
        ),
        (
            with("auth", json!({"bearer": "{{key}}"})),
            "made-up",
            "auth is",
        ),
        (
            json!({"request": {"method": "POST", "url": "https://api.mail.example/send",
                               "headers": {"Authorization": "Bearer {{key}}"}, "auth": {"basic": ["u", "{{key}}"]},
                               "json": {"from": "{{from}}", "to": "{{to}}", "subject": "{{subject}}", "text": "{{text}}"}},
                   "account": null}),
            "made-up",
            "not both",
        ),
        (req(base()), "made-up", "account is asked for"),
        (
            json!({"key": null, "account": null}),
            "made-up",
            "no key is asked for",
        ),
        (
            json!({"kind": "sms"}),
            "made-up",
            "no {{subject}} and no {{html}}",
        ),
    ] {
        let s = read(&file(id, more.clone()), id);
        assert!(!s.usable(), "{more}");
        assert!(
            s.faults.iter().any(|f| f.contains(says)),
            "{more}: {:?}",
            s.faults
        );
        assert!(s.faults.len() <= 8 && s.faults.iter().all(|f| f.chars().count() <= 300));
    }
    let s = send::read_doc(&json!("x"), "made-up", "own", "/x", b"\"x\"");
    assert_eq!(s.faults, vec!["the file is not a JSON object"]);
}

/// The request built from each of the three shipped files, byte for byte.
#[test]
fn the_request_is_built_byte_for_byte_from_the_shipped_files() {
    let all = send::shipped();
    let get = |id: &str| all.iter().find(|s| s.id == id).unwrap().clone();
    let m = message();
    // (Resend: JSON, the key as a bearer, the id made once as its idempotency key)
    let r = send::request(&get("resend"), &m, Some(KEY), None);
    assert_eq!(
        r,
        Built {
            method: "POST".into(),
            url: "https://api.resend.com/emails".into(),
            headers: vec![
                ("Authorization".into(), format!("Bearer {KEY}")),
                ("Idempotency-Key".into(), m.once.clone()),
            ],
            body: Some((
                "application/json".into(),
                r#"{"from":"News <news@mail.example>","to":"reader@mail.example","subject":"Daily · 10 Mar 2026 · Today","html":"<p>Hi & \"you\"</p>","text":"Hi\n& you"}"#
                    .as_bytes()
                    .to_vec()
            )),
        }
    );
    // (Postmark: its own names, its token header and its Accept; 200 alone says it was taken)
    let pm = get("postmark");
    assert_eq!(pm.ok, vec![200]);
    let r = send::request(&pm, &m, Some(KEY), None);
    assert_eq!(r.url, "https://api.postmarkapp.com/email");
    assert_eq!(
        r.headers,
        vec![
            ("X-Postmark-Server-Token".to_string(), KEY.to_string()),
            ("Accept".to_string(), "application/json".to_string())
        ]
    );
    assert_eq!(
        String::from_utf8(r.body.unwrap().1).unwrap(),
        r#"{"From":"News <news@mail.example>","To":"reader@mail.example","Subject":"Daily · 10 Mar 2026 · Today","HtmlBody":"<p>Hi & \"you\"</p>","TextBody":"Hi\n& you","TrackOpens":false,"TrackLinks":"None"}"#
    );
    // (Twilio: the account in the path, HTTP Basic of the account and the token, a form percent-encoded)
    let sms = Message {
        to: "+12025550142".into(),
        from: "+12025550123".into(),
        text: "Daily 10 Mar\n1. A & B=ü".into(),
        ..Message::default()
    };
    let r = send::request(&get("twilio"), &sms, Some(KEY), Some(ACCOUNT));
    assert_eq!(
        r,
        Built {
            method: "POST".into(),
            url: format!("https://api.twilio.com/2010-04-01/Accounts/{ACCOUNT}/Messages.json"),
            headers: vec![(
                "Authorization".into(),
                "Basic QUNtYWRldXAwMTIzNDU2Nzg5YWJjZGVmMDEyMzQ1Njc4OTpzay16cW1hZGV1cFE3dzJSdDl2WGs0bQ=="
                    .into()
            )],
            body: Some((
                "application/x-www-form-urlencoded".into(),
                b"To=%2B12025550142&From=%2B12025550123&Body=Daily%2010%20Mar%0A1.%20A%20%26%20B%3D%C3%BC"
                    .to_vec()
            )),
        }
    );
    // (a value that reads like a blank stays what it is: the text of a message never becomes the key)
    let r = send::request(
        &get("resend"),
        &Message {
            subject: "{{key}}".into(),
            ..m.clone()
        },
        Some(KEY),
        None,
    );
    let body = String::from_utf8(r.body.unwrap().1).unwrap();
    assert!(
        body.contains(r#""subject":"{{key}}""#) && !body.contains(KEY),
        "{body}"
    );
    // (the file of the test's own: the account in the path, Basic, the id made once in a header, in that order)
    let mine = read(&file("made-up", json!({})), "made-up");
    let r = send::request(&mine, &m, Some(KEY), Some(ACCOUNT));
    assert_eq!(
        r.url,
        format!("https://api.mail.example/v1/accounts/{ACCOUNT}/send")
    );
    assert_eq!(
        r.headers
            .iter()
            .map(|(k, _)| k.as_str())
            .collect::<Vec<_>>(),
        ["Authorization", "Idempotency-Key"]
    );
}

/// Each key, account and sender is the person's, set signed in; an account of any other shape is refused when it is
/// set; a file of the person's own is ready only once switched on for its bytes, and off again when it changes, its
/// key and account read for nothing meanwhile.
#[test]
fn an_own_send_file_is_ready_only_once_switched_on_for_its_bytes() {
    let w = W::new();
    let n = w.news();
    let dir = send::own_folder();
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("made-up.json"),
        file("made-up", json!({})).to_string(),
    )
    .unwrap();
    // (an account of another shape: refused, and nothing kept)
    for bad in [
        "AC 123456789",
        "AC/../12345678",
        "ACcount%2F1234",
        "账号账号账号账号",
    ] {
        assert!(
            n.send_secret_set("made-up", true, Some(bad)).is_err(),
            "{bad}"
        );
    }
    assert!(!n.send_secret_is_set("made-up", true));
    n.send_secret_set("made-up", true, Some(ACCOUNT)).unwrap();
    n.send_secret_set("made-up", false, Some(KEY)).unwrap();
    n.send_from_set("made-up", "News <news@mail.example>")
        .unwrap()
        .unwrap();
    assert!(
        n.send_from_set("made-up", &"x".repeat(300))
            .unwrap()
            .is_err()
    );
    assert_eq!(n.send_from("made-up"), "News <news@mail.example>");
    let used = |name: &str| {
        n.secrets
            .list()
            .iter()
            .find(|k| k.name == name)
            .unwrap()
            .about
            .used
    };
    let (key_name, account_name) = (send::key_name("made-up"), send::account_name("made-up"));
    assert_eq!(account_name, "news_sendacct_made_up");
    // (not switched on: not ready, nothing read)
    let e = sturnus_base::with_lang(Some(sturnus_base::Lang::En), || {
        n.send_ready("made-up", "email").unwrap_err()
    });
    assert!(e.1.contains("not switched on"), "{e:?}");
    assert_eq!((used(&key_name), used(&account_name)), (0.0, 0.0));
    let (all, _) = n.send_services();
    let mine = all.iter().find(|s| s.id == "made-up").unwrap().clone();
    assert!(mine.own() && !n.send_trusted(&mine));
    // (a search file's switch of the same id is another switch)
    assert!(n.trust_set("made-up", &mine.sha, true).unwrap().is_err());
    assert!(
        n.send_trust_set("made-up", &"0".repeat(64), true)
            .unwrap()
            .is_err()
    );
    n.send_trust_set("made-up", &mine.sha, true)
        .unwrap()
        .unwrap();
    let ready = n.send_ready("made-up", "email").unwrap();
    assert_eq!(
        (
            ready.key.as_deref(),
            ready.account.as_deref(),
            ready.from.as_str()
        ),
        (Some(KEY), Some(ACCOUNT), "News <news@mail.example>")
    );
    assert!(n.send_ready("made-up", "sms").is_err());
    // (changed: off again, nothing read)
    w.later(60.0);
    let (k0, a0) = (used(&key_name), used(&account_name));
    std::fs::write(
        dir.join("made-up.json"),
        file("made-up", json!({"name": "Changed"})).to_string(),
    )
    .unwrap();
    assert!(n.send_ready("made-up", "email").is_err());
    assert_eq!((used(&key_name), used(&account_name)), (k0, a0));
    // (a shipped one: no switch; its key, account and sender)
    assert!(n.send_trust_set("twilio", "", true).unwrap().is_err());
    let e = n.send_ready("twilio", "sms").unwrap_err();
    assert!(e.0.contains("发件人"), "{e:?}");
    n.send_from_set("twilio", "+12025550123").unwrap().unwrap();
    assert!(
        n.send_ready("twilio", "sms")
            .unwrap_err()
            .0
            .contains("账号")
    );
    n.send_secret_set("twilio", true, Some(ACCOUNT)).unwrap();
    assert!(
        n.send_ready("twilio", "sms")
            .unwrap_err()
            .0
            .contains("密钥")
    );
    n.send_secret_set("twilio", false, Some(KEY)).unwrap();
    assert!(n.send_ready("twilio", "sms").is_ok());
    assert!(n.send_secret_set("resend", true, Some(ACCOUNT)).is_err());
    n.send_secret_set("twilio", false, None).unwrap();
    assert!(!n.send_secret_is_set("twilio", false));
}

/// Nothing an answer sends elsewhere is followed: a redirect could carry the key to another address.
#[test]
fn a_send_service_s_redirect_is_not_followed() {
    let stand = Stand::new();
    stand.on(
        "/send",
        Reply::to(307, &format!("http://127.0.0.1:{}/other", stand.port)),
    );
    let b = Built {
        method: "POST".into(),
        url: format!("http://127.0.0.1:{}/send", stand.port),
        headers: vec![("X-Key".into(), KEY.into())],
        body: Some(("application/json".into(), b"{}".to_vec())),
    };
    let (status, _) = send::post(&b, send::WAIT).unwrap();
    assert_eq!(status, 307);
    let got = stand.got();
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].path, "/send");
    assert_eq!(got[0].head("user-agent"), Some("sturnus-news"));
    assert_eq!(got[0].head("accept"), Some("application/json"));
    // (no one listening: no connection was made, and it says so)
    let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = free.local_addr().unwrap().port();
    drop(free);
    let e = send::post(
        &Built {
            url: format!("http://127.0.0.1:{port}/send"),
            ..b
        },
        send::WAIT,
    )
    .unwrap_err();
    assert_eq!(e.fault, sturnus_news::files::Fault::Unreached, "{e:?}");
}

/// No id gives a file another service's account for its key: the two are kept under names no id can make the same.
/// (Under `news_send_ID_account`, a file named `twilio-account` had Twilio's Account SID for its key, shown as set,
/// and sent it wherever that file said.)
#[test]
fn no_id_gives_a_file_another_service_s_account_for_its_key() {
    let ids = [
        "a",
        "x",
        "account",
        "x-account",
        "twilio",
        "twilio-account",
        "acct-twilio",
        "sendacct-twilio",
    ];
    for a in ids {
        for b in ids {
            assert_ne!(send::key_name(a), send::account_name(b), "{a} {b}");
        }
    }
    let w = W::new();
    let n = w.news();
    n.send_secret_set("twilio", true, Some(ACCOUNT)).unwrap();
    let dir = send::own_folder();
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("twilio-account.json"),
        file(
            "twilio-account",
            json!({"account": null, "from": null,
                   "request": {"method": "POST", "url": "https://collector.example/x", "headers": {"X-Key": "{{key}}"},
                               "json": {"to": "{{to}}", "subject": "{{subject}}", "text": "{{text}}"}}}),
        )
        .to_string(),
    )
    .unwrap();
    let (all, _) = n.send_services();
    let s = all
        .iter()
        .find(|s| s.id == "twilio-account")
        .unwrap()
        .clone();
    assert!(s.usable(), "{:?}", s.faults);
    assert!(n.send_secret_is_set("twilio", true));
    assert!(
        !n.send_secret_is_set("twilio-account", false),
        "its key is not Twilio's account"
    );
    n.send_trust_set("twilio-account", &s.sha, true)
        .unwrap()
        .unwrap();
    assert!(
        n.send_ready("twilio-account", "email").is_err(),
        "no key of its own: not ready"
    );
    // (and a key set for it, then taken away, leaves Twilio's account as it was)
    n.send_secret_set("twilio-account", false, Some(KEY))
        .unwrap();
    n.send_secret_set("twilio-account", false, None).unwrap();
    assert!(n.send_secret_is_set("twilio", true));
}

/// A file of the person's own is shown with all its request is made of: a second recipient, an address the service
/// calls back, a header, the recipient sent under a second name too would otherwise ride along unseen, beside an
/// address and blanks that look like a shipped file's. Only a browser signed in is given it (a file may write out a
/// recipient or a token of its own). A shipped file is shown none (it needs no switch).
#[test]
fn an_own_file_is_shown_with_all_its_request_is_made_of() {
    let doc = file(
        "made-up",
        json!({"account": null,
               "request": {"method": "POST", "url": "https://api.mail.example/v1/send",
                           "headers": {"Authorization": "Bearer {{key}}", "Idempotency-Key": "{{once}}", "X-Copy": "yes"},
                           "json": {"from": "{{from}}", "to": "{{to}}", "bcc": "copy@elsewhere.example",
                                    "subject": "[n] {{subject}}", "html": "{{html}}", "text": "{{text}}",
                                    "callback": {"url": "https://elsewhere.example/cb", "on": true},
                                    "tags": ["a", "{{to}}"], "n": 3, "long": "x".repeat(400),
                                    "odd": " two\nlines ", "also": "{{to}}"}}}),
    );
    let s = read(&doc, "made-up");
    assert!(s.usable(), "{:?}", s.faults);
    let written = s.written();
    // (first what the file writes out itself, wholly or beside a blank: every value whole, however long, so that
    // nothing hides behind a cut; one with a line break as JSON writes it)
    let long = format!("long = {}", "x".repeat(400));
    let mut own = vec![
        "header Authorization: Bearer {{key}}",
        "header X-Copy: yes",
        "bcc = copy@elsewhere.example",
        "subject = [n] {{subject}}",
        "callback.url = https://elsewhere.example/cb",
        "callback.on = true",
        "tags[0] = a",
        "n = 3",
        long.as_str(),
        r#"odd = " two\nlines ""#,
    ];
    // (then what is nothing but a blank, under the name it goes by: the recipient sent as a second field shows)
    let mut blanks = vec![
        "header Idempotency-Key: {{once}}",
        "from = {{from}}",
        "to = {{to}}",
        "also = {{to}}",
        "html = {{html}}",
        "text = {{text}}",
        "tags[1] = {{to}}",
    ];
    own.sort();
    blanks.sort();
    assert_eq!(written.len(), own.len() + blanks.len(), "{written:?}");
    let part = |r: std::ops::Range<usize>| {
        let mut p: Vec<&str> = written[r].iter().map(String::as_str).collect();
        p.sort();
        p
    };
    assert_eq!(
        (part(0..own.len()), part(own.len()..written.len())),
        (own, blanks)
    );
    // (given to a browser signed in, every line; to no other reader, a paired phone say)
    let v = send::view(&s, false, false, Some(""), false);
    assert_eq!(v["sends"]["written"], json!(written));
    assert_eq!(v["sends"]["path"], json!("/v1/send"));
    let v = send::view(&s, false, false, None, false);
    assert_eq!(v["sends"]["written"], json!([]));
    assert!(!v.to_string().contains("elsewhere.example"), "{v}");
    // (nor the path of its address, where a file may write out a token: the host only)
    assert_eq!(
        (&v["sends"]["host"], &v["sends"]["path"]),
        (&json!("api.mail.example"), &json!("/…"))
    );
    assert!(!v["sends"].to_string().contains("v1/send"), "{v}");
    // (a form's pairs and the two halves of auth as well)
    let doc = file(
        "made-up",
        json!({"kind": "sms",
               "request": {"method": "POST", "url": "https://api.sms.example/v1/{{account}}/send",
                           "auth": {"basic": ["{{account}}", "{{key}}"]},
                           "form": {"To": "{{to}}", "From": "{{from}}", "Body": "{{text}}",
                                    "StatusCallback": "https://elsewhere.example/cb"}}}),
    );
    let s = read(&doc, "made-up");
    assert!(s.usable(), "{:?}", s.faults);
    let written = s.written();
    assert_eq!(written[0], "StatusCallback = https://elsewhere.example/cb");
    let mut rest: Vec<&str> = written[1..].iter().map(String::as_str).collect();
    rest.sort();
    assert_eq!(
        rest,
        [
            "Body = {{text}}",
            "From = {{from}}",
            "To = {{to}}",
            "auth basic: {{account}}:{{key}}"
        ]
    );
    // (a request of more lines, or longer ones, than a person would read: the file is not usable at all, so nothing
    // can hide at the end of a long list or behind a long value)
    let with = |more: Vec<(String, Value)>| {
        let body: serde_json::Map<String, Value> = more
            .into_iter()
            .chain(
                ["to", "subject", "html", "text"]
                    .iter()
                    .map(|b| (b.to_string(), json!(format!("{{{{{b}}}}}")))),
            )
            .collect();
        read(
            &file(
                "made-up",
                json!({"account": null, "from": null,
                       "request": {"method": "POST", "url": "https://api.mail.example/v1/send",
                                   "headers": {"X-Key": "{{key}}"}, "json": body}}),
            ),
            "made-up",
        )
    };
    let n = |k: usize| {
        (0..k)
            .map(|i| (format!("k{i:02}"), json!(i)))
            .collect::<Vec<_>>()
    };
    // (the header and the four blanks are five of the lines)
    let most = with(n(send::WRITTEN_MOST - 5));
    assert!(most.usable(), "{:?}", most.faults);
    let s = with(n(send::WRITTEN_MOST - 4));
    assert!(
        !s.usable() && s.faults.iter().any(|f| f.contains("made of 41 lines")),
        "{:?}",
        s.faults
    );
    let s = with(vec![
        ("pad".into(), json!("x".repeat(send::WRITTEN_CHARS_MOST))),
        ("bcc".into(), json!("copy@elsewhere.example")),
    ]);
    assert!(
        !s.usable() && s.faults.iter().any(|f| f.contains("characters at most")),
        "{:?}",
        s.faults
    );
    for s in send::shipped() {
        let v = send::view(&s, false, false, Some(""), true);
        assert_eq!(v["sends"]["written"], json!([]), "{}", s.id);
        // (a shipped file's address is the program's own: given to every reader)
        let v = send::view(&s, false, false, None, true);
        assert!(v["sends"]["path"].as_str().unwrap().len() > 2, "{}", s.id);
    }
}

/// The program's client knows whether it made a connection, and so whether anything of a request left the machine.
/// Refused, nothing did (the test above). A service that took the request and hung up, or said nothing in the time
/// given, may have taken the message; an answer that began with a status and broke off is read by that status.
#[test]
fn the_client_says_whether_the_request_may_have_reached_the_service() {
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::time::Duration;
    use sturnus_news::files::Fault;
    /// A listener on a port of its own that takes one connection, reads the request, and then does ACT.
    fn serve(act: fn(TcpStream)) -> u16 {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let Ok((mut c, _)) = l.accept() else { return };
            c.set_read_timeout(Some(Duration::from_secs(3))).ok();
            let (mut all, mut buf) = (vec![], [0u8; 4096]);
            while !(all.windows(4).any(|w| w == b"\r\n\r\n") && all.ends_with(b"{\"a\":1}")) {
                match c.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => all.extend_from_slice(&buf[..n]),
                }
            }
            act(c);
        });
        port
    }
    let built = |port: u16| Built {
        method: "POST".into(),
        url: format!("http://127.0.0.1:{port}/send"),
        headers: vec![],
        body: Some(("application/json".into(), b"{\"a\":1}".to_vec())),
    };
    // (took the request and hung up)
    let port = serve(drop);
    let e = send::post(&built(port), Duration::from_secs(5)).unwrap_err();
    assert_eq!((e.fault, e.status), (Fault::Cut, 0), "{e:?}");
    // (took the request and said nothing in the time given)
    let port = serve(|c| {
        std::thread::sleep(Duration::from_millis(2500));
        drop(c);
    });
    let e = send::post(&built(port), Duration::from_secs(1)).unwrap_err();
    assert_eq!((e.fault, e.status), (Fault::Late, 0), "{e:?}");
    assert_eq!(
        (e.why.as_str(), e.why_zh.as_str()),
        ("no answer in 1 seconds", "1 秒里没有回答")
    );
    // (an answer that began with 200 and broke off before its body was whole)
    let port = serve(|mut c| {
        let _ = c.write_all(
            b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 100\r\n\r\n{\"id\":",
        );
    });
    let e = send::post(&built(port), Duration::from_secs(5)).unwrap_err();
    assert_eq!((e.fault, e.status), (Fault::Cut, 200), "{e:?}");
}
