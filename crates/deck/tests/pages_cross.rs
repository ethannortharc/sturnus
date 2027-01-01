//! `pages` across the two programs. The Python (`reference/sturnus`, loaded as its tests load it, with
//! `tests/pages_cross/pages_side.py`) and the Rust are given the same input and what they give back is compared as the
//! JSON the Python writes of it, or, for the proxy, byte for byte on the wire:
//!
//! - every pure rule on a table of cases: `frame_source_ok`, `frame_ok`, `frame_passed`, `deck_origins`, `way_to`,
//!   `near_addrs`, `relays_read`, `relays_write`, `serve_ways`, a head as `http.client.parse_headers` reads it, and a
//!   deck's `is_deck`, `is_near`, `origin_of`, `web_way` over settings and tailnets;
//! - `web_probe` (and with it `web_ask`) on the same pages, served by a far side of the test's own;
//! - `Through`: the Python's and the Rust's, each in front of a far side that writes down what reaches it, given the
//!   same requests, among them requests made to trip a proxy; what reached the far side and what came back to the
//!   client compared byte for byte (the ports, which differ, and a refusal's `Date` named in place of their values);
//! - a page that speaks https (a certificate made by `openssl`), passed on and probed.
//!
//!     cargo test -p sturnus-deck --test pages_cross
//!
//! Nothing real is reached: Tailscale and the deck's sign-in are stand-ins, names are looked up in a table of the
//! test's own, every address is this machine's loopback or a made-up one that is never dialled.

mod pages_common;

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use pages_common::*;
use serde_json::{Map, Value, json};
use sturnus_base::py;
use sturnus_deck::api::Pages as _;
use sturnus_deck::config::Config;
use sturnus_deck::pages::{self, Near, Pages, Served, ThroughServer, ThroughTo, Times};
use sturnus_deck::tailnet;

fn has(b: &[u8], what: &[u8]) -> bool {
    b.windows(what.len()).any(|w| w == what)
}

fn dumps(v: &Value) -> String {
    py::dumps(v, py::json::TEXT)
}

fn raised<T: Into<Value>>(r: Result<T, String>) -> Value {
    match r {
        Ok(v) => v.into(),
        Err(_) => json!("raise:ValueError"),
    }
}

fn pairs(v: &Value) -> Vec<(String, String)> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|p| {
            (
                p[0].as_str().unwrap().to_string(),
                p[1].as_str().unwrap().to_string(),
            )
        })
        .collect()
}

fn texts(v: &Value) -> Vec<String> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_str().unwrap().to_string())
        .collect()
}

fn s(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}

// ---------- the pure rules ----------

fn cases() -> Value {
    let origins = [
        "http://127.0.0.1:7788",
        "https://box.example-net.ts.net:7443",
        "http://localhost:7788",
        "HTTP://LOCALHOST:7788",
        "https://a.b.example",
        "http://[::1]:7788",
        "http://[::1",
        "nonsense",
        "",
        "http://h:bad",
        "http://h:0",
        "https://h:443",
        "ftp://h",
        "http://10.0.0.1:80",
    ];
    let srcs = [
        "'none'",
        "'self'",
        "*",
        "http:",
        "https:",
        "HTTPS:",
        "ws:",
        "127.0.0.1:7788",
        "127.0.0.1:*",
        "127.0.0.1",
        "http://127.0.0.1",
        "https://127.0.0.1:7788",
        "*.0.0.1:7788",
        "*.example-net.ts.net:7443",
        "*.ts.net",
        "https://*.ts.net:*",
        "[::1]:7788",
        "http://[::1]:7788",
        "localhost:7788/path",
        "LOCALHOST:7788",
        "a.b.example",
        "*.b.example",
        "*.a.b.example",
        "http://a.b.example:443",
        "https://a.b.example:443",
        "box:7788",
        "x:٧٧٨٨",
        "x:99999",
        "x:7788x",
        "'unsafe-inline'",
        "*:7788",
        "http://*:7788",
        "/path",
        "*.",
        "*.0.0.1",
    ];
    let mut source_ok = Vec::new();
    for src in srcs {
        for o in origins {
            source_ok.push(json!([src, o, "http://127.0.0.1:7788"]));
        }
        source_ok.push(json!([
            src,
            "http://127.0.0.1:7788",
            "http://127.0.0.1:7788"
        ]));
    }
    let csp = |v: &str| json!([["Content-Security-Policy", v]]);
    let heads = vec![
        json!([]),
        json!([["X-Frame-Options", "DENY"]]),
        json!([["X-Frame-Options", "sameorigin"]]),
        json!([["X-Frame-Options", "allow-from x, SAMEORIGIN"]]),
        json!([["x-frame-options", " Deny "]]),
        csp("default-src 'self'; frame-ancestors 'none'"),
        csp("frame-ancestors 'self'"),
        csp("frame-ancestors http://127.0.0.1:7788 https://x.example"),
        csp("frame-ancestors *"),
        csp("frame-ancestors http:"),
        csp("default-src 'self'"),
        json!([
            ["Content-Security-Policy", "frame-ancestors *"],
            ["Content-Security-Policy", "frame-ancestors 'none'"]
        ]),
        csp("frame-ancestors *, frame-ancestors 'none'"),
        csp("frame-ancestors"),
        csp("FRAME-ANCESTORS 'NONE'"),
        csp("default-src 'self'; report-uri /frame-ancestors 'none'"),
        csp("frame-ancestors 'none'; frame-ancestors *"),
        json!([
            ["X-Frame-Options", "DENY"],
            [
                "Content-Security-Policy",
                "frame-ancestors http://127.0.0.1:7788"
            ]
        ]),
        csp(" frame-ancestors\u{a0}http://127.0.0.1:7788"),
        csp("frame-ancestors\u{1c}*"),
        csp("frame-ancestors http://127.0.0.1:*/x"),
    ];
    let mut frame_ok = Vec::new();
    for h in &heads {
        for o in [
            "http://127.0.0.1:7788",
            "http://[::1",
            "http://127.0.0.1:9",
            "",
        ] {
            frame_ok.push(json!([h, o, "http://127.0.0.1:7788"]));
        }
    }
    let owns = json!([
        "http://127.0.0.1:7788",
        "http://localhost:7788",
        "http://box.example-net.ts.net:7788",
        "http://box:7788",
        "https://box.example-net.ts.net:7443"
    ]);
    let now = "https://box.example-net.ts.net:7443";
    let mine = "frame-ancestors http://127.0.0.1:7788 http://localhost:7788";
    let mut passed = Vec::new();
    for v in [
        mine.to_string(),
        format!("default-src 'self'; {mine}; img-src *"),
        format!("script-src 'none', {mine} ;report-uri /r"),
        format!("frame-ancestors {now}"),
        "frame-ancestors *".into(),
        "frame-ancestors 'none'".into(),
        "frame-ancestors 'self'".into(),
        "frame-ancestors https://other.example http://127.0.0.1:9999".into(),
        "default-src 'self'".into(),
        "frame-ancestors".into(),
        String::new(),
        format!("frame-ancestors 'none', {mine}"),
        format!("{mine}\u{a0}"),
        "FRAME-ancestors http://LOCALHOST:7788  ; x".to_string(),
        ",,;;".into(),
    ] {
        for n in [
            now,
            "http://box:7788",
            "http://[::1",
            "https://evil.example",
        ] {
            passed.push(json!([v, owns, "http://127.0.0.1:22090", n]));
        }
    }
    let way_to = json!([
        "http://127.0.0.1:8790/x?y=1",
        "http://localhost:3000",
        "http://LOCALHOST/",
        "https://127.0.0.1:8443/",
        "http://[::1]:5173/",
        "https://app.localhost/",
        "http://192.168.1.5:3000/",
        "https://10.2.3.4/",
        "http://100.64.3.2:8790/",
        "http://169.254.7.7/",
        "http://[fd00::7]:81/",
        "http://192.0.2.8/",
        "https://[2001:db8::8888]/",
        "http://[::ffff:192.0.2.8]/",
        "http://u:p@127.0.0.1:1/",
        "ftp://127.0.0.1/",
        "javascript:alert(1)",
        "http://2130706433/",
        "http://127.1/",
        "http://0x7f.1/",
        "",
        null,
        7,
        "http://nas.home.example:8080/",
        "http://both.example:8080/",
        "http://public.example/",
        "http://six.home.example:8080/",
        "http://nowhere.example/",
        "http://nas.home.example:8080/again",
        "http://mapped.example/",
        "http://linklocal.example/",
        "http://127.0.0.1:0/",
        "https://127.0.0.1:0/",
        "http://127.0.0.1:65535/",
        "http://127.0.0.1:65536/",
        "http://[::1/",
        " http://127.0.0.1:9/ ",
        "http://127.0.0.1:9/a b",
        "http://a..b/",
        "http://-a/",
        "http://a-/",
        "http://Nas.Home.Example:1/",
        "http://[::ffff:127.0.0.1]:3/",
        "http://[fe80::1]/",
        "http://[fe80::1%25en0]/",
        "http://%31%32%37.0.0.1/",
        "http://127.0.0.1:٣/"
    ]);
    let near_addrs = json!([
        ["127.0.0.1", 80],
        ["[::1]", 80],
        ["::1", 80],
        ["localhost", 80],
        ["x.localhost", 80],
        ["192.0.2.8", 80],
        ["both.example", 80],
        ["nas.home.example", 80],
        ["six.home.example", 1],
        ["mapped.example", 1],
        ["linklocal.example", 1],
        ["public.example", 1],
        ["nowhere.example", 1],
        ["0x7f.1", 1],
        ["127.1", 1],
        ["a..b", 1],
        ["[fd00::7]", 1],
        ["fe80::1", 1]
    ]);
    let relays_read = json!([
        "{\"http://127.0.0.1:8790\": {\"q\": 28790, \"front\": 8790, \"made\": 5.0}, \"https://nas.home.example:8443\": {\"q\": 28443, \"front\": 0, \"made\": 6}}",
        "{\"ftp://127.0.0.1:21\": {\"q\": 20021}, \"http://127.0.0.1\": {\"q\": 20080}, \"http://127.0.0.1:99999\": {\"q\": 29999}, \"http://127.0.0.1:0\": {\"q\": 20000}, \"http://127.0.0.1:81\": {\"q\": 81}, \"http://127.0.0.1:82\": {\"q\": \"20082\"}, \"http://127.0.0.1:83\": {\"q\": true}, \"http://127.0.0.1:84\": \"x\", \"http://127.0.0.1:٣\": {\"q\": 20003}, \"http://EVIL host:85\": {\"q\": 20085}, \"http://127.0.0.1:86\": {\"q\": 20086, \"front\": -1}, \"http://127.0.0.1:87/x\": {\"q\": 20087}, \"8790\": {\"q\": 28790}, \"http://127.0.0.1:88\": {\"q\": 20088, \"front\": null}, \"http://127.0.0.1:89\": {\"q\": 20089.0}, \"http://127.0.0.1:90\": {\"q\": 20090, \"made\": true}, \"http://127.0.0.1:91\": {\"q\": 20091, \"made\": \"1\"}, \"http://[::1]:92\": {\"q\": 20092, \"front\": 65535, \"made\": 1e3}}",
        "{\"http://127.0.0.1:1\": {\"q\": 2000}, \"http://127.0.0.1:1\": {\"q\": 20001}}",
        "[1, 2]",
        "\"x\"",
        "not json",
        "{\"a\": NaN}",
        "",
        "\u{feff}{}",
        null,
        format!(
            "{{{}}}",
            (0..40)
                .map(|i| format!(
                    "\"http://127.0.0.1:{}\": {{\"q\": {}}}",
                    3000 + i,
                    23000 + i
                ))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        "[".repeat(100000),
        format!(
            "{{\"http://127.0.0.1:1\": {{\"q\": 20001}}, \"pad\": \"{}\"}}",
            "x".repeat(70000)
        ),
    ]);
    let relays_write = json!([{}, {"http://127.0.0.1:8790": {"q": 28790, "front": 0, "made": 1764806400.123}},
        {"https://[::1]:1": {"q": 20001, "front": 50001, "made": 6}, "http://a.example:2": {"q": 20002, "front": 0, "made": 1e16}}]);
    let serve_ways = json!([
        {"TCP": {"3080": {"HTTPS": true}, "443": {"HTTPS": true}, "5197": {"TCPForward": "127.0.0.1:5197"}, "7443": {"HTTPS": true}},
         "Web": {"box:3080": {"Handlers": {"/": {"Proxy": "http://127.0.0.1:3080"}}}, "box:443": {"Handlers": {"/": {"Proxy": "http://127.0.0.1:8000"}}},
                 "box:7443": {"Handlers": {"/": {"Proxy": "http://127.0.0.1:7788"}}}}},
        {"TCP": {"1": {"HTTPS": true}, "2": {"HTTPS": true}, "3": {}, "4": {"HTTPS": true}, "5": {"HTTPS": true}, "x": {"HTTPS": true}, "6": 7, "٣": {"HTTPS": true}},
         "Web": {"h:1": {"Handlers": {"/api": {"Proxy": "http://127.0.0.1:1001"}}}, "h:2": {"Handlers": {"/": {"Proxy": "https+insecure://127.0.0.1:1002"}}},
                 "h:3": {"Handlers": {"/": {"Proxy": "http://127.0.0.1:1003"}}}, "h:4": {"Handlers": {"/": {"Proxy": "http://10.0.0.5:1004"}}},
                 "h:5": {"Handlers": {"/": {"Proxy": "http://localhost:1005/"}}}, "h:x": {"Handlers": {"/": {"Proxy": "http://127.0.0.1:1006"}}}, "h:6": "no",
                 "none": null, "h:7": {"Handlers": ["/"]}, "h:٣": {"Handlers": {"/": {"Proxy": "http://127.0.0.1:1007"}}}}},
        {}, null, {"TCP": 7, "Web": []}, {"Web": {"h:9": {"Handlers": {"/": {"Proxy": "http://[::1]:9000"}}}}, "TCP": {"9": {"HTTPS": true}}},
        {"Web": {"a:9": {"Handlers": {"/": {"Proxy": "http://127.0.0.1:9000"}}}, "b:9": {"Handlers": {"/": {"Proxy": "http://127.0.0.1:9001"}}},
                 "c:8": {"Handlers": {"/": {"Proxy": "http://127.0.0.1:9000"}}}, "d:7": {"Handlers": {"/": {"Proxy": 7}}}, "e:6": {"Handlers": {"/": {}}}},
         "TCP": {"9": {"HTTPS": 1}, "8": {"HTTPS": true}, "7": {"HTTPS": true}, "6": {"HTTPS": true}, "99999": {}, "123456": {}}},
    ]);
    let long = "x".repeat(70000);
    let headers = json!([
        "Host: a\r\n\r\n",
        "Host: a\r\nX-Folded: a\r\n b\r\n\tc\r\n\r\n",
        "CR: one\rTwo: 2\r\n\r\n",
        "A: 1\r\nNo colon here\r\nB: 2\r\n\r\n",
        " folded first\r\n: no name\r\nC:3\r\n\r\n",
        "From x\r\nD: 4\r\n\r\n",
        "D: 4\r\nFrom x\r\nE: 5\r\n\r\n",
        "D: 4\r\nFrom x\r\n\r\n",
        "LF: 1\nLF2: 2\n\n",
        "Mixed: 1\r\n\nAfter: 2\r\n\r\n",
        "Bare: 1\r\r\nNext: 2\r\n\r\n",
        "Sp ace: 1\r\n\r\n",
        "Tab\t: 1\r\n\r\n",
        "Colon:: 2\r\nEmpty:\r\nSpaces:   x  \r\n\r\n",
        "Nul: a\u{0}b\r\nHigh: \u{e9}\u{ff}\r\n\r\n",
        "\u{e9}t\u{e9}: 1\r\nOK: 2\r\n\r\n",
        "Trail: x \r\n \r\n\r\n",
        "End: no blank line",
        "",
        "\r\n",
        "V: 1\x0b2\x0c3\x1c4\u{85}5\u{a0}6\r\n\r\n",
        format!("Long: {long}\r\n\r\n"),
        format!(
            "{}\r\n",
            (0..100).map(|i| format!("H{i}: x\r\n")).collect::<String>()
        ),
        format!(
            "{}\r\n",
            (0..99).map(|i| format!("H{i}: x\r\n")).collect::<String>()
        ),
        "Cookie: a=1\r\nCookie: b=2\r\nCOOKIE: c=3\r\n\r\n"
    ]);
    let net = |name: Option<&str>, ips: &[&str], ts: bool, dry: bool, serve: Value| json!({"name": name, "owner": OWNER, "ips": ips, "tailscale": ts, "dry": dry, "serve": serve});
    let served = json!({"TCP": {"3080": {"HTTPS": true}, "7443": {"HTTPS": true}},
        "Web": {"box.example-net.ts.net:3080": {"Handlers": {"/": {"Proxy": "http://127.0.0.1:3080"}}}}});
    let urls = json!([
        "http://127.0.0.1:8790/",
        "https://example.com/",
        "http://192.0.2.8:3000/",
        "http://127.0.0.1:7788/",
        "https://box.example-net.ts.net:7443/x",
        "https://box.example-net.ts.net/",
        "http://box:7788/",
        "http://127.0.0.9:7788/",
        "http://localhost:7443/",
        "http://192.168.1.5:7788/",
        "https://box.example-net.ts.net:8790/",
        "http://127.0.0.1:3080/a/b?c=1#d",
        "http://[::ffff:127.0.0.1]:7788/",
        "http://[::1]:443/",
        "http://100.64.0.9:7788/",
        "http://Box.Example-Net.TS.net.:7788/",
        "http://deck.example:7788/",
        "http://h:bad/",
        "http://[::1/",
        "nonsense",
        "",
        "http://x.localhost/",
        "http://192.168.1.5:3080/",
        "http://[fd00::7]:81/p?q#f",
        "http://127.0.0.1:0/"
    ]);
    let origins = json!([
        "http://box:7788",
        "https://box.example-net.ts.net:7443",
        "HTTPS://BOX.EXAMPLE-NET.TS.NET:7443",
        "http://127.0.0.1:7788",
        "http://localhost:7788",
        "http://elsewhere.example:7788",
        "https://box:7443",
        "https://box.example-net.ts.net.:7443",
        "https://x@box.example-net.ts.net:7443",
        "https://box.example-net.ts.net:bad",
        "https://box.example-net.ts.net:7443/path",
        "https://box.example-net.ts.net:7443/?q=1",
        "ftp://127.0.0.1",
        "http://[::1]:7788",
        "http://100.64.0.9:7788",
        "",
        "nonsense",
        "http://[::1",
        "http://box.example-net.ts.net:7788",
        "http://@localhost:7788",
        "http://:@localhost",
        "http://localhost/",
        "http://localhost#x"
    ]);
    let decks = json!([
        {"cfg": {"host": "127.0.0.1", "port": 7788, "tailnet": true}, "ts": net(Some(HOST), &["100.64.0.9"], true, false, served.clone()), "urls": urls, "origins": origins},
        {"cfg": {"host": "deck.example", "port": 7788, "https_port": 443}, "ts": net(Some(HOST), &[], true, false, served.clone()), "urls": urls, "origins": origins},
        {"cfg": {"host": "127.0.0.1", "port": 7821, "tailnet": false}, "ts": net(Some(HOST), &["100.64.0.9"], true, false, served.clone()), "urls": urls, "origins": origins},
        {"cfg": {"host": "127.0.0.1", "port": 7788}, "ts": net(Some(HOST), &["100.64.0.9"], true, true, served.clone()), "urls": urls, "origins": origins},
        {"cfg": {"host": "127.0.0.1", "port": 7788}, "ts": net(None, &[], false, false, Value::Null), "urls": urls, "origins": origins},
        {"cfg": {"host": "127.0.0.1", "port": 7788}, "ts": net(Some(HOST), &["100.64.0.9", "fd7a:115c:a1e0::9"], true, false, Value::Null), "urls": urls, "origins": origins},
    ]);
    // (the addresses a deck is reached at over the tailnet, and what a phone opens to pair: settings, this machine's
    // name, its addresses, the code)
    let reach = json!([
        [{"port": 7788}, HOST, ["100.64.0.9"], "ABCD2345"],
        [{"port": 7788, "https": true}, HOST, ["100.64.0.9"], "ABCD2345"],
        [{"port": 7788, "https": true, "https_port": 443}, HOST, [], "ZZZZ9999"],
        [{"port": 7788, "https": false, "https_port": 443}, HOST, ["100.64.0.9", "100.64.0.10"], "ABCD2345"],
        [{"port": 7788, "tailnet": false, "https": true}, HOST, ["100.64.0.9"], "ABCD2345"],
        [{"port": 7788, "tailnet": null}, HOST, ["100.64.0.9"], "ABCD2345"],
        [{"port": 7788, "tailnet": 0}, HOST, ["100.64.0.9"], "ABCD2345"],
        [{"port": 7788, "tailnet": "yes", "https": 1}, HOST, ["100.64.0.9"], "ABCD2345"],
        [{"port": 7788}, null, ["100.64.0.9"], "ABCD2345"],
        [{"port": 7788, "https": true}, "", [], "ABCD2345"],
        [{"port": 7788}, "box", [], "ABCD2345"],
        [{"port": "7788", "https": "yes", "https_port": null}, HOST, [], "ABCD2345"],
        [{"port": 7788.0, "https": true, "https_port": "44 3"}, "b\u{f8}x one.example-net.ts.net", ["100.64.0.9"], "AB&D=3 5"],
        [{"port": 7788}, "b\u{f8}x/one~_-.example-net.ts.net", ["100.64.0.9"], "ABCD2345"],
    ]);
    json!({"frame_source_ok": source_ok, "frame_ok": frame_ok, "frame_passed": passed, "reach": reach,
        "deck_origins": [[7788, 7443, HOST, ["100.64.0.9", "fd7a::1"]], [7788, 443, "Box.Example.TS.Net..", []], [1, 2, null, []], [0, 7443, "", ["1.2.3.4"]]],
        "way_to": way_to, "near_addrs": near_addrs, "relays_read": relays_read, "relays_write": relays_write, "serve_ways": serve_ways,
        "headers": headers, "deck": decks})
}

/// The Rust's answers to the cases, in the shape the Python side writes them.
fn rust_table(c: &Value, dir: &std::path::Path) -> Value {
    let mut out = Map::new();
    out.insert(
        "frame_source_ok".into(),
        c["frame_source_ok"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| raised(pages::frame_source_ok(s(&x[0]), s(&x[1]), s(&x[2]))))
            .collect(),
    );
    out.insert(
        "frame_ok".into(),
        c["frame_ok"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| raised(pages::frame_ok(&pairs(&x[0]), s(&x[1]), s(&x[2]))))
            .collect(),
    );
    out.insert(
        "frame_passed".into(),
        c["frame_passed"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| {
                raised(pages::frame_passed(
                    s(&x[0]),
                    &texts(&x[1]),
                    s(&x[2]),
                    s(&x[3]),
                ))
            })
            .collect(),
    );
    out.insert(
        "deck_origins".into(),
        c["deck_origins"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| {
                json!(pages::deck_origins(
                    py::int(&x[0]),
                    py::int(&x[1]),
                    x[2].as_str(),
                    &texts(&x[3])
                ))
            })
            .collect(),
    );
    let near = Near::new(resolve());
    out.insert(
        "way_to".into(),
        c["way_to"]
            .as_array()
            .unwrap()
            .iter()
            .map(|u| {
                near.way_to(u)
                    .map_or(Value::Null, |t| json!([t.0, t.1, t.2]))
            })
            .collect(),
    );
    out.insert(
        "near_addrs".into(),
        c["near_addrs"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| {
                json!(pages::near_addrs(
                    s(&x[0]),
                    py::int(&x[1]) as u16,
                    &resolve()
                ))
            })
            .collect(),
    );
    let relays = dir.join("home/relays-rust.json");
    let mut reads = Vec::new();
    for text in c["relays_read"].as_array().unwrap() {
        match text.as_str() {
            Some(t) => std::fs::write(&relays, t).unwrap(),
            None => {
                let _ = std::fs::remove_file(&relays);
            }
        }
        let got: Vec<Value> = pages::relays_read(&relays)
            .into_iter()
            .map(|(k, v)| json!([k, {"q": v.q, "front": v.front, "made": v.made, "to": [v.to.0, v.to.1, v.to.2]}]))
            .collect();
        reads.push(Value::Array(got));
    }
    out.insert("relays_read".into(), Value::Array(reads));
    let mut writes = Vec::new();
    for d in c["relays_write"].as_array().unwrap() {
        let items: Vec<(String, u16, u16, Value)> = d
            .as_object()
            .unwrap()
            .iter()
            .map(|(k, v)| {
                (
                    k.clone(),
                    py::int(&v["q"]) as u16,
                    py::int(&v["front"]) as u16,
                    v["made"].clone(),
                )
            })
            .collect();
        pages::relays_write(&relays, &items).unwrap();
        writes.push(json!(std::fs::read_to_string(&relays).unwrap()));
    }
    out.insert("relays_write".into(), Value::Array(writes));
    out.insert(
        "serve_ways".into(),
        c["serve_ways"]
            .as_array()
            .unwrap()
            .iter()
            .map(|cfg| {
                let (ways, used) = pages::serve_ways(Some(cfg));
                let mut ways: Vec<(i64, i64)> = ways.into_iter().collect();
                ways.sort();
                let mut used: Vec<i64> = used.into_iter().collect();
                used.sort();
                json!([
                    ways.iter().map(|(a, b)| json!([a, b])).collect::<Vec<_>>(),
                    used
                ])
            })
            .collect(),
    );
    out.insert(
        "headers".into(),
        c["headers"]
            .as_array()
            .unwrap()
            .iter()
            .map(|raw| {
                let bytes: Vec<u8> = s(raw).chars().map(|c| c as u8).collect();
                let mut w = Bytes(bytes, 0);
                let mut r = pages::http::PyReader::new();
                match pages::http::read_headers(&mut r, &mut w) {
                    Ok(head) => json!(
                        pages::http::parse_headers(&head)
                            .iter()
                            .map(|(k, v)| json!([k, v]))
                            .collect::<Vec<_>>()
                    ),
                    Err(pages::http::HeadError::LineTooLong(e)) => {
                        json!(format!("raise:LineTooLong:{e}"))
                    }
                    Err(pages::http::HeadError::TooMany(e)) => {
                        json!(format!("raise:HTTPException:{e}"))
                    }
                    Err(pages::http::HeadError::Io(e)) => json!(format!("raise:{e}")),
                }
            })
            .collect(),
    );
    out.insert(
        "reach".into(),
        c["reach"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| {
                let ips = texts(&x[2]);
                let ips: Vec<&str> = ips.iter().map(String::as_str).collect();
                let net = Net::new(x[1].as_str(), None, &ips);
                let (url, link) = tailnet::pair_link(&x[0], net.as_ref(), s(&x[3]));
                json!([[url, link], tailnet::tailnet_urls(&x[0], net.as_ref())])
            })
            .collect(),
    );
    let mut decks = Vec::new();
    for (i, d) in c["deck"].as_array().unwrap().iter().enumerate() {
        let ts = &d["ts"];
        let cfg_file = dir.join(format!("home/deck-{i}.json"));
        std::fs::write(&cfg_file, d["cfg"].to_string()).unwrap();
        let ips: Vec<&str> = ts["ips"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| x.as_str().unwrap())
            .collect();
        let net = Net::new(ts["name"].as_str(), ts["owner"].as_str(), &ips);
        let asked = Asked::new(ts["serve"].clone());
        asked
            .dumb
            .store(ts["serve"].is_null(), std::sync::atomic::Ordering::SeqCst);
        asked
            .there
            .store(ts["tailscale"] == true, std::sync::atomic::Ordering::SeqCst);
        let p = Pages::new(
            Arc::new(Config::load_at(&cfg_file)),
            net,
            Arc::new(Served::new(asked)),
            Arc::new(Near::new(resolve())),
            access(dir),
            dir.join(format!("home/relays-{i}.json")),
            ts["dry"] == true,
            Times::default(),
        );
        let urls = texts(&d["urls"]);
        let origins = texts(&d["origins"]);
        decks.push(json!({
            "is_deck": urls.iter().map(|u| p.is_deck(u)).collect::<Vec<_>>(),
            "is_near": urls.iter().map(|u| p.is_near(u)).collect::<Vec<_>>(),
            "origin_of": origins.iter().map(|o| p.origin_of(o).map_or(Value::Null, |o| json!([o.0, o.1, o.2]))).collect::<Vec<_>>(),
            "web_way": urls.iter().map(|u| origins.iter().map(|o| Value::Object(p.web_way(u, o).unwrap())).collect::<Vec<_>>()).collect::<Vec<_>>(),
        }));
    }
    out.insert("deck".into(), Value::Array(decks));
    Value::Object(out)
}

/// Bytes read as a socket gives them, in pieces of at most so many.
struct Bytes(Vec<u8>, usize);

impl pages::http::Wire for Bytes {
    fn recv_into(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = (self.0.len() - self.1).min(buf.len()).min(1000);
        buf[..n].copy_from_slice(&self.0[self.1..self.1 + n]);
        self.1 += n;
        Ok(n)
    }
    fn sendall(&mut self, _: &[u8]) -> std::io::Result<()> {
        Ok(())
    }
    fn settimeout(&mut self, _: Option<f64>) {}
    fn fd(&self) -> i32 {
        -1
    }
    fn tcp(&self) -> std::io::Result<std::net::TcpStream> {
        Err(std::io::Error::other("none"))
    }
}

#[test]
fn every_rule_is_the_python_s_on_a_table_of_cases() {
    let (_tmp, dir) = home("table");
    let cases = cases();
    let file = dir.join("cases.json");
    std::fs::write(&file, dumps(&cases)).unwrap();
    let out = dir.join("out.json");
    let python = python(
        &dir,
        &["table", file.to_str().unwrap(), out.to_str().unwrap()],
        &out,
    );
    let mut python: Value = py::loads(&python).unwrap();
    // (changed since: a deck reached by https says that address alone, the Python the plain ones after it, which now
    // only lead there)
    for told in python["reach"].as_array_mut().unwrap() {
        let all = told[1].as_str().unwrap();
        if all.starts_with("https://") {
            told[1] = json!(all.split("  ·  ").next());
        }
    }
    let rust = rust_table(&cases, &dir);
    let mut differ = Vec::new();
    for (k, want) in python.as_object().unwrap() {
        let got = &rust[k];
        let (w, g) = (want.as_array().unwrap(), got.as_array().unwrap());
        assert_eq!(w.len(), g.len(), "{k}");
        for (i, (w, g)) in w.iter().zip(g).enumerate() {
            if dumps(w) != dumps(g) {
                let case = cases[k]
                    .get(i)
                    .map(|c| py::head(&dumps(c), 300).to_string())
                    .unwrap_or_default();
                differ.push(format!(
                    "{k}[{i}] {case}\n  python: {}\n  rust:   {}",
                    py::head(&dumps(w), 600),
                    py::head(&dumps(g), 600)
                ));
            }
        }
    }
    assert!(
        differ.is_empty(),
        "{} differ:\n{}",
        differ.len(),
        differ.join("\n")
    );
    let count: usize = cases
        .as_object()
        .unwrap()
        .values()
        .map(|v| v.as_array().unwrap().len())
        .sum();
    eprintln!("{count} cases, the same in both");
}

// ---------- the probe ----------

fn probe_script(port_of: Arc<std::sync::Mutex<u16>>) -> Script {
    Arc::new(move |path: &str, _got: &[u8]| {
        let port = *port_of.lock().unwrap();
        let ok = |more: &str| {
            Act::SayClose(
                format!("HTTP/1.1 200 OK\r\n{more}Content-Length: 2\r\n\r\nok").into_bytes(),
            )
        };
        let to = |code: u16, at: &str| {
            Act::SayClose(
                format!("HTTP/1.1 {code} Moved\r\nLocation: {at}\r\nContent-Length: 0\r\n\r\n")
                    .into_bytes(),
            )
        };
        let raw = |b: &str| Act::SayClose(b.as_bytes().to_vec());
        if let Some(h) = path.strip_prefix("/csp/") {
            return ok(&format!(
                "Content-Security-Policy: {}\r\n",
                sturnus_deck::web::req::unquote(h)
            ));
        }
        if let Some(h) = path.strip_prefix("/xfo/") {
            return ok(&format!(
                "X-Frame-Options: {}\r\n",
                sturnus_deck::web::req::unquote(h)
            ));
        }
        if let Some(c) = path.strip_prefix("/code/") {
            return raw(&format!(
                "HTTP/1.1 {c} Something\r\nContent-Length: 0\r\n\r\n"
            ));
        }
        match path {
            "/plain" | "/page2" => ok(""),
            "/loop" => to(302, "/loop"),
            "/far" => to(302, "/far2"),
            "/far2" => to(301, "/far3"),
            "/far3" => to(307, "/far4"),
            "/far4" => to(308, "/far5"),
            "/far5" => ok(""),
            "/on" => to(303, "/page"),
            "/page" => ok("X-Frame-Options: DENY\r\n"),
            "/away" => to(302, "ftp://x.example/file"),
            "/abs" => to(302, &format!("http://127.0.0.1:{port}/page2")),
            "/nolocation" => raw("HTTP/1.1 302 Found\r\nContent-Length: 0\r\n\r\n"),
            "/emptylocation" => raw("HTTP/1.1 302 Found\r\nLocation: \r\n\r\n"),
            "/badloc" => to(302, "http://[::1/x"),
            "/to-ipv6" => to(302, "http://[::1]/x"),
            "/garbage" => raw("garbage\r\n\r\n"),
            "/empty" => Act::Close,
            "/http2" => raw("HTTP/2 200 OK\r\n\r\n"),
            "/http10" => raw("HTTP/1.0 200 OK\r\nX-Frame-Options: DENY\r\n\r\n"),
            "/http09" => raw("HTTP/0.9 200 OK\r\n\r\n"),
            "/http15" => raw("HTTP/1.5 200 OK\r\n\r\n"),
            "/status-abc" => raw("HTTP/1.1 abc OK\r\n\r\n"),
            "/status-99" => raw("HTTP/1.1 99 Low\r\n\r\n"),
            "/status-1000" => raw("HTTP/1.1 1000 High\r\n\r\n"),
            "/status-plus" => raw("HTTP/1.1 +200 OK\r\n\r\n"),
            "/status-uscore" => raw("HTTP/1.1 2_00 OK\r\n\r\n"),
            "/status-only" => raw("HTTP/1.1 200\r\n\r\n"),
            "/status-nbsp" => raw("HTTP/1.1\u{a0}200\u{a0}OK\r\n\r\n"),
            "/continue" => raw(
                "HTTP/1.1 100 Continue\r\nX: y\r\n\r\nHTTP/1.1 200 OK\r\nX-Frame-Options: DENY\r\n\r\n",
            ),
            "/continue-bad" => raw("HTTP/1.1 100 Continue\r\n\r\ngarbage\r\n\r\n"),
            "/many" => raw(&format!(
                "HTTP/1.1 200 OK\r\n{}\r\n",
                (0..101).map(|i| format!("H{i}: x\r\n")).collect::<String>()
            )),
            "/longline" => raw(&format!(
                "HTTP/1.1 200 OK\r\nX: {}\r\n\r\n",
                "y".repeat(70000)
            )),
            "/longstatus" => raw(&format!("HTTP/1.1 200 {}\r\n\r\n", "y".repeat(70000))),
            "/cr" => raw(
                "HTTP/1.1 200 OK\r\nX: a\rContent-Security-Policy: frame-ancestors 'none'\r\n\r\n",
            ),
            "/fold" => raw(
                "HTTP/1.1 200 OK\r\nContent-Security-Policy: frame-ancestors\r\n 'none'\r\n\r\n",
            ),
            "/nocolon" => raw("HTTP/1.1 200 OK\r\nbroken line\r\nX-Frame-Options: DENY\r\n\r\n"),
            "/lf" => raw("HTTP/1.1 200 OK\nX-Frame-Options: DENY\n\n"),
            "/nohead" => raw("HTTP/1.1 200 OK\r\n"),
            "/head-eof" => raw("HTTP/1.1 200 OK\r\nX-Frame-Options: DENY"),
            "/body" => Act::Endless(
                b"HTTP/1.1 302 Found\r\nLocation: /page\r\n\r\n".to_vec(),
                vec![b'x'; 65536],
                Duration::from_millis(10),
            ),
            "/slow" => Act::Endless(
                b"HTTP/1.1 200 OK\r\n".to_vec(),
                b"X-n: y\r\n".to_vec(),
                Duration::from_millis(250),
            ),
            "/two-xfo" => raw(
                "HTTP/1.1 200 OK\r\nX-Frame-Options: SAMEORIGIN\r\nX-Frame-Options: DENY\r\n\r\n",
            ),
            _ => ok(""),
        }
    })
}

#[test]
fn the_probe_says_what_the_python_s_says_of_the_same_pages() {
    let (_tmp, dir) = home("probe");
    let port_of = Arc::new(std::sync::Mutex::new(0));
    let far = Far::start(probe_script(port_of.clone()), Duration::from_millis(30));
    *port_of.lock().unwrap() = far.port;
    let at = format!("http://127.0.0.1:{}", far.port);
    let deck = "http://127.0.0.1:7788";
    let q = |v: &str| py::url_quote(v, "");
    let owns = json!([
        "http://127.0.0.1:7788",
        "http://localhost:7788",
        "https://box.example-net.ts.net:7443"
    ]);
    let mut list: Vec<Value> = Vec::new();
    for v in [
        "frame-ancestors 'none'",
        "frame-ancestors 'self'",
        "frame-ancestors http://127.0.0.1:7788",
        "frame-ancestors *",
        "frame-ancestors http:",
        "default-src 'self'",
        "frame-ancestors http://localhost:7788",
        "frame-ancestors https://box.example-net.ts.net:7443",
        "frame-ancestors",
        "frame-ancestors http://127.0.0.1:*",
    ] {
        for o in [
            deck,
            "https://box.example-net.ts.net:7443",
            "http://[::1",
            "",
            "http://localhost:7788",
        ] {
            list.push(json!({"url": format!("{at}/csp/{}", q(v)), "origin": o}));
            list.push(json!({"url": format!("{at}/csp/{}", q(v)), "origin": o, "owns": owns}));
        }
    }
    for v in ["DENY", "sameorigin", "allow-from x", "deny, x"] {
        for o in [deck, at.as_str()] {
            list.push(json!({"url": format!("{at}/xfo/{}", q(v)), "origin": o}));
        }
    }
    for path in [
        "/plain",
        "/loop",
        "/far",
        "/on",
        "/away",
        "/abs",
        "/nolocation",
        "/emptylocation",
        "/badloc",
        "/to-ipv6",
        "/garbage",
        "/empty",
        "/http2",
        "/http10",
        "/http09",
        "/http15",
        "/status-abc",
        "/status-99",
        "/status-1000",
        "/status-plus",
        "/status-uscore",
        "/status-only",
        "/status-nbsp",
        "/continue",
        "/continue-bad",
        "/many",
        "/longline",
        "/longstatus",
        "/cr",
        "/fold",
        "/nocolon",
        "/lf",
        "/nohead",
        "/head-eof",
        "/body",
        "/two-xfo",
        "/code/404",
        "/code/500",
        "/code/204",
        "/code/301",
        "/应用/页?q=中文&x=1%20y",
        "/a b",
        "/%zz",
        "/?only",
    ] {
        list.push(json!({"url": format!("{at}{path}"), "origin": deck}));
    }
    list.push(json!({"url": format!("{at}/slow"), "origin": deck, "seconds": 1}));
    let gone = {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap().port()
    };
    for u in [
        format!("http://127.0.0.1:{gone}/"),
        "".into(),
        "javascript:alert(1)".into(),
        "file:///etc/passwd".into(),
        "http://x y/".into(),
        format!("http://{}", "a".repeat(700)),
        format!("http://{}", "a".repeat(2100)),
        "http://[::1".into(),
        "http://h:bad/".into(),
        "http://h:99999/".into(),
        "http://[::1]/".into(),
        format!("http://[::1]:{gone}/"),
        "http://[fe80::1%25en0]/".into(),
        "http://\u{1}x/".into(),
        "http://a..b/".into(),
        "http://nowhere.example/".into(),
        "ftp://127.0.0.1/".into(),
        format!("HTTP://127.0.0.1:{}/plain", far.port),
        format!("http://localhost:{}/plain", far.port),
        "https://127.0.0.1:1/".into(),
        format!("http://127.0.0.1:{}/plain#frag", far.port),
        format!("http://u:p@127.0.0.1:{}/plain", far.port),
    ] {
        list.push(json!({"url": u, "origin": deck}));
    }
    list.push(json!({"url": null, "origin": deck}));
    list.push(json!({"url": 7, "origin": 7}));
    list.push(json!({"url": format!("{at}/plain"), "origin": null}));
    let file = dir.join("probe.json");
    std::fs::write(&file, dumps(&Value::Array(list.clone()))).unwrap();
    let out = dir.join("probe-out.json");
    let python: Value = py::loads(&python(
        &dir,
        &["probe", file.to_str().unwrap(), out.to_str().unwrap()],
        &out,
    ))
    .unwrap();
    let resolve = resolve();
    let mut differ = Vec::new();
    let mut fixed = 0;
    for (i, c) in list.iter().enumerate() {
        // (the cases where the Rust no longer does as the Python does: held by the Rust's own tests,
        // `an_address_or_an_origin_urlsplit_refuses_is_no_address_to_the_probe` and
        // `the_probe_asks_an_ipv6_address_with_no_port_at_its_scheme_s_usual_port`)
        let (url, origin) = (s(&c["url"]), s(&c["origin"]));
        if origin == "http://[::1" {
            fixed += 1;
            continue; // fixed in 0.45.1: an origin urlsplit refuses is no address, whatever the page says
        }
        if url == "http://[::1" || url == format!("{at}/badloc") {
            fixed += 1;
            continue; // fixed in 0.45.1: an address urlsplit refuses, or a redirect to one, is no address
        }
        if ["http://[::1]/", "http://[fe80::1%25en0]/"].contains(&url)
            || url == format!("{at}/to-ipv6")
        {
            fixed += 1;
            continue; // fixed in 0.45.1: an IPv6 address with no port is asked at its scheme's usual port
        }
        let owns: Vec<String> = c.get("owns").map(texts).unwrap_or_default();
        let secs = c
            .get("seconds")
            .and_then(Value::as_f64)
            .unwrap_or(pages::WEB_SECONDS);
        let got = Value::Object(pages::web_probe_in(
            &c["url"],
            &c["origin"],
            true,
            &owns,
            &resolve,
            secs,
        ));
        if dumps(&got) != dumps(&python[i]) {
            differ.push(format!(
                "{}\n  python: {}\n  rust:   {}",
                py::head(&dumps(c), 200),
                dumps(&python[i]),
                dumps(&got)
            ));
        }
    }
    assert!(
        differ.is_empty(),
        "{} of {} differ:\n{}",
        differ.len(),
        list.len() - fixed,
        differ.join("\n")
    );
    assert_eq!(fixed, 25, "the cases taken out of the comparison");
    let mut kinds: Vec<String> = python
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            format!(
                "{}/{}/{}",
                r["why"],
                r.get("msg").map_or(String::new(), |m| m.to_string()),
                r.get("own").is_some()
            )
        })
        .collect();
    kinds.sort();
    kinds.dedup();
    eprintln!(
        "{} probes, the same in both ({fixed} more no longer compared: fixed in 0.45.1); answers seen: {}",
        list.len() - fixed,
        kinds.join(" ")
    );
}

// ---------- the proxy on the wire ----------

/// What the far side of the proxy answers, by the path asked (`/s/<what>`).
fn far_script(far_port: Arc<std::sync::Mutex<u16>>) -> Script {
    Arc::new(move |path: &str, _got: &[u8]| {
        let port = *far_port.lock().unwrap();
        let what = path.strip_prefix("/s/").unwrap_or("plain");
        let what = what.split(['?', '/']).next().unwrap_or("");
        let say = |b: String| Act::Say(b.into_bytes());
        match what {
            "early" => say("HTTP/1.1 103 Early Hints\r\nLink: </app.js>; rel=preload\r\n\r\nHTTP/1.1 102 Processing\r\n\r\nHTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: keep-alive\r\nSet-Cookie: deck=late\r\n\r\nok".into()),
            "cookies" => say(format!("HTTP/1.1 302 Found\r\nSet-Cookie: deck=stolen; Path=/\r\nSet-Cookie: DECK = also; Path=/\r\nSet-Cookie: =deck=nameless\r\nSet-Cookie: Deck; Path=/\r\nSet-Cookie:deck\r\nSet-Cookie: decks=1\r\nSet-Cookie: app=1; Path=/\r\nset-cookie:  deck\t=x\r\nSet-Cookie : deck=spaced\r\nLocation: http://127.0.0.1:{port}/next?a=1\r\nContent-Length: 0\r\n\r\n")),
            "location" => {
                let l = path.split_once('?').map_or("", |(_, l)| l);
                let l = sturnus_deck::web::req::unquote(l).replace("{far}", &port.to_string());
                say(format!("HTTP/1.1 302 Found\r\nLocation: {l}\r\nlocation :{l}\r\nContent-Length: 0\r\n\r\n"))
            }
            "csp" => say("HTTP/1.1 200 OK\r\nContent-Security-Policy: frame-ancestors http://127.0.0.1:7788\r\nContent-Security-Policy: default-src 'self'; frame-ancestors http://127.0.0.1:7788 https://other.example\r\ncontent-security-policy: FRAME-ANCESTORS 'none', frame-ancestors http://localhost:7788\r\nX-Frame-Options: DENY\r\nContent-Length: 2\r\n\r\nok".into()),
            "lf" => say(format!("HTTP/1.1 302 Found\nSet-Cookie: deck=lf; Path=/\nSet-Cookie: =deck=nameless\nSet-Cookie: Deck; Path=/\nSet-Cookie: app=2\nLocation: http://127.0.0.1:{port}/lf2\nContent-Length: 0\n\n")),
            "mixed" => say("HTTP/1.1 200 OK\r\nA: 1\nB: 2\r\n\nbody".into()),
            "big" => say(format!("HTTP/1.1 200 OK\r\nX-Pad: {}\r\nContent-Length: 3\r\nSet-Cookie: deck=behind\r\n\r\nbig", "p".repeat(70000))),
            "huge" => say(format!("HTTP/1.1 200 OK\r\nX-Pad: {}\r\nSet-Cookie: deck=huge\r\nContent-Length: 4\r\n\r\nhuge", "p".repeat(300000))),
            "edge" => say(format!("HTTP/1.1 200 OK\r\nX-Pad: {}\r\n\r\nedge", "p".repeat(262144 - 36))),
            "trunc" => Act::SayClose(b"HTTP/1.1 200 OK\r\nSet-Cookie: deck=cut; Path=/\r\n".to_vec()),
            "reset" => Act::Close,
            "silent" => Act::Silent(Duration::from_millis(2500)),
            "ws" => Act::Upper(b"HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nKeep-Alive: x\r\n\r\n".to_vec()),
            "ws-early" => Act::Upper(b"HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\r\nfrom the page".to_vec()),
            "crinside" => Act::Say(b"HTTP/1.1 200 OK\r\nX-A: a\rSet-Cookie: deck=evil\r\nContent-Length: 2\r\n\r\nok".to_vec()),
            "crcrlf" => Act::Say(b"HTTP/1.1 200 OK\r\nX-A: a\r\r\nSet-Cookie: deck=evil\r\nContent-Length: 2\r\n\r\nok".to_vec()),
            "early-cr" => Act::Say(b"HTTP/1.1 103 Early Hints\r\nLink: x\rSet-Cookie: deck=evil\r\n\r\nHTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok".to_vec()),
            "late-cr" => Act::Say(b"HTTP/1.1 103 Early Hints\r\nLink: </app.js>; rel=preload\r\n\r\nHTTP/1.1 200 OK\r\nX-A: a\rSet-Cookie: deck=evil\r\nContent-Length: 2\r\n\r\nok".to_vec()),
            "crbody" => Act::Say(b"HTTP/1.1 200 OK\r\nContent-Length: 3\r\n\r\na\rb".to_vec()),
            "nostatus" => say("garbage line\r\nX: 1\r\n\r\nrest".into()),
            "highbytes" => Act::Say(b"HTTP/1.1 200 OK\r\nX-L: \xe9\xff\x80\r\nX-C: a\x0bb\r\n\r\nok".to_vec()),
            "stream" => Act::Hold(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: keep-alive\r\n\r\ndata: one\n\n".to_vec()),
            "hold" => Act::Hold(b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nhello".to_vec()),
            _ => say("HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: 5\r\nConnection: keep-alive\r\nKeep-Alive: timeout=5\r\n\r\nhello".into()),
        }
    })
}

fn req(head: &str) -> Sent {
    Sent {
        pieces: vec![(0, head.replace('\n', "\r\n").into_bytes())],
        half_close: false,
        read_for: Duration::from_secs(3),
    }
}

fn raw(b: &[u8]) -> Sent {
    Sent {
        pieces: vec![(0, b.to_vec())],
        half_close: false,
        read_for: Duration::from_secs(3),
    }
}

/// The requests: those of test_app.py's Relay, and those made to trip a proxy. ({q}: the proxy's port; {far}: its far
/// side's.) A socket's last bytes are given time to be echoed before the client shuts its side: else whether the echo
/// is back first is the machine's timing.
///
/// (Where the client says more after its request, the page is made to keep its answer open: had it closed it, the
/// Python's proxy would find both the page's end and the client's bytes waiting, take the page's first, and close with
/// the client's bytes unread, which resets the connection; whether the client reads the end before the reset is the
/// machine's timing. `how_a_connection_ends_when_more_is_said_after_the_request` counts it. Fixed in 0.45.1 in the
/// Rust's, which reads what is still said and lets it go before it closes:
/// `the_answer_arrives_whole_when_more_is_said_after_the_request`.)
fn tripping() -> Vec<(&'static str, Sent)> {
    let me = "Host: 127.0.0.1:{q}\nCookie: deck=good\n";
    let r = |head: String| req(&head);
    let mut v: Vec<(&'static str, Sent)> = vec![
        ("a plain request, signed in", r(format!("GET /s/plain?x=1&y=%E4%B8%AD HTTP/1.1\n{me}Accept: text/html\nX-Folded: a\n b\n\n"))),
        ("not signed in", r("GET /s/plain HTTP/1.1\nHost: 127.0.0.1:{q}\n\n".into())),
        ("signed in elsewhere", r("GET /s/plain HTTP/1.1\nHost: 127.0.0.1:{q}\nCookie: deck=bad\n\n".into())),
        ("a name that is not this machine's", r("GET /s/plain HTTP/1.1\nHost: evil.example:{q}\nCookie: deck=good\n\n".into())),
        ("forwarded for someone, from here", r("GET /s/plain HTTP/1.1\nHost: 127.0.0.1:{q}\nCookie: deck=good\nX-Forwarded-For: 203.0.113.9\n\n".into())),
        ("no Host", r("GET /s/plain HTTP/1.1\nCookie: deck=good\n\n".into())),
        ("two Hosts", r("GET /s/plain HTTP/1.1\nHost: evil.example\nHost: 127.0.0.1:{q}\nCookie: deck=good\n\n".into())),
        ("the deck's sign-in however written", r("GET /s/plain HTTP/1.1\nHost: 127.0.0.1:{q}\nCookie: theme=dark; deck=bogus; deck=good; DECK = other; app=7\nCookie: app=2; deck=good\nCookie: deck=good\n\n".into())),
        ("origin and referer of the proxy", r(format!("GET /s/plain HTTP/1.1\n{me}Origin: http://127.0.0.1:{{q}}\nReferer: HTTPS://127.0.0.1:{{q}}/page?z=1\nOrigin: http://127.0.0.1:{{q}}x\n\n"))),
        ("by tailscale serve", r("GET /s/plain HTTP/1.1\nHost: box.example-net.ts.net:8790\nCookie: deck=x; deck=good\nX-Forwarded-For: 100.64.0.7\nX-Forwarded-Host: box.example-net.ts.net:8790\nX-Forwarded-Proto: https\nTailscale-User-Login: me@example.invalid\nTailscale-User-Name: Me\nForwarded: for=100.64.0.7\nX-Real-IP: 100.64.0.7\nOrigin: https://box.example-net.ts.net:8790\nX-Mine: kept\n\n".into())),
        ("by tailscale serve, someone else", r("GET /s/plain HTTP/1.1\nHost: box.example-net.ts.net:8790\nCookie: deck=good\nX-Forwarded-For: 100.64.0.8\nTailscale-User-Login: other@example.invalid\n\n".into())),
        ("a body by its length", r(format!("POST /s/plain HTTP/1.1\n{me}Content-Type: application/json\nContent-Length: 11\n\n{{\"a\": \"xy\"}}"))),
        ("a long body", Sent { pieces: vec![(0, format!("POST /s/plain HTTP/1.1\r\nHost: 127.0.0.1:{{q}}\r\nCookie: deck=good\r\nContent-Length: 200009\r\n\r\n{{\"a\": \"{}\"}}", "x".repeat(200000)).into_bytes())], half_close: false, read_for: Duration::from_secs(3) }),
        ("a chunked body", raw(b"PUT /s/plain HTTP/1.1\r\nHost: 127.0.0.1:{q}\r\nCookie: deck=good\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhello\r\n6\r\n world\r\n0\r\n\r\n")),
        ("Content-Length beside chunked", raw(b"POST /s/plain HTTP/1.1\r\nHost: 127.0.0.1:{q}\r\nCookie: deck=good\r\nContent-Length: 3\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhello\r\n0\r\n\r\nGET /smuggled HTTP/1.1\r\n\r\n")),
        ("chunked, then trailers", raw(b"POST /s/plain HTTP/1.1\r\nHost: 127.0.0.1:{q}\r\nCookie: deck=good\r\nTransfer-Encoding: chunked\r\nTrailer: X-After\r\n\r\n5;ext=1\r\nhello\r\n0\r\nX-After: smuggled\r\n\r\n")),
        ("two Content-Lengths", r(format!("POST /s/plain HTTP/1.1\n{me}Content-Length: 3\nContent-Length: 30\n\nabc"))),
        ("two Content-Lengths, the same", r(format!("POST /s/plain HTTP/1.1\n{me}Content-Length: 3\nContent-Length: 3\n\nabc"))),
        ("Content-Length -3", r(format!("POST /s/plain HTTP/1.1\n{me}Content-Length: -3\n\nabc"))),
        ("Content-Length 3x", r(format!("POST /s/plain HTTP/1.1\n{me}Content-Length: 3x\n\nabc"))),
        ("Content-Length with spaces", r(format!("POST /s/plain HTTP/1.1\n{me}Content-Length:   3  \n\nabc"))),
        ("Content-Length with a separator 0x1c", raw(b"POST /s/plain HTTP/1.1\r\nHost: 127.0.0.1:{q}\r\nCookie: deck=good\r\nContent-Length: \x1c3\r\n\r\nabc")),
        ("Content-Length of sixteen digits", r(format!("POST /s/plain HTTP/1.1\n{me}Content-Length: 1234567890123456\n\nabc"))),
        ("Content-Length folded", r(format!("POST /s/plain HTTP/1.1\n{me}Content-Length: 3\n 0\n\nabc"))),
        ("Transfer-Encoding gzip, chunked", r(format!("POST /s/plain HTTP/1.1\n{me}Transfer-Encoding: gzip, chunked\n\nabc"))),
        ("Transfer-Encoding twice", r(format!("POST /s/plain HTTP/1.1\n{me}Transfer-Encoding: chunked\nTransfer-Encoding: identity\n\nabc"))),
        ("Transfer-Encoding xchunked", r(format!("POST /s/plain HTTP/1.1\n{me}Transfer-Encoding: xchunked\n\nabc"))),
        ("Transfer-Encoding Chunked, spaced", raw(b"POST /s/plain HTTP/1.1\r\nHost: 127.0.0.1:{q}\r\nCookie: deck=good\r\nTransfer-Encoding:  Chunked , \r\n\r\n3\r\nabc\r\n0\r\n\r\n")),
        ("Transfer-Encoding chunked with a 0x85", raw(b"POST /s/plain HTTP/1.1\r\nHost: 127.0.0.1:{q}\r\nCookie: deck=good\r\nTransfer-Encoding: chunked\x85\r\n\r\n3\r\nabc\r\n0\r\n\r\n")),
        ("a chunk size zz", raw(b"POST /s/plain HTTP/1.1\r\nHost: 127.0.0.1:{q}\r\nCookie: deck=good\r\nTransfer-Encoding: chunked\r\n\r\nzz\r\nhello\r\n0\r\n\r\n")),
        ("a chunk size -5", raw(b"POST /s/plain HTTP/1.1\r\nHost: 127.0.0.1:{q}\r\nCookie: deck=good\r\nTransfer-Encoding: chunked\r\n\r\n-5\r\nhello\r\n0\r\n\r\n")),
        ("a chunk size with a space", raw(b"POST /s/plain HTTP/1.1\r\nHost: 127.0.0.1:{q}\r\nCookie: deck=good\r\nTransfer-Encoding: chunked\r\n\r\n5 \r\nhello\r\n0\r\n\r\n")),
        ("chunks by bare LF", raw(b"POST /s/plain HTTP/1.1\r\nHost: 127.0.0.1:{q}\r\nCookie: deck=good\r\nTransfer-Encoding: chunked\r\n\r\n5\nhello\n0\n\n")),
        ("a chunk shorter than it says", raw(b"POST /s/plain HTTP/1.1\r\nHost: 127.0.0.1:{q}\r\nCookie: deck=good\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhelloXX0\r\n\r\n")),
        ("a chunk size of thirteen digits", raw(b"POST /s/plain HTTP/1.1\r\nHost: 127.0.0.1:{q}\r\nCookie: deck=good\r\nTransfer-Encoding: chunked\r\n\r\n0000000000005\r\nhello\r\n0\r\n\r\n")),
        ("a chunk size line of 1100 bytes", Sent { pieces: vec![(0, format!("POST /s/plain HTTP/1.1\r\nHost: 127.0.0.1:{{q}}\r\nCookie: deck=good\r\nTransfer-Encoding: chunked\r\n\r\n5;{}\r\nhello\r\n0\r\n\r\n", "e".repeat(1100)).into_bytes())], half_close: false, read_for: Duration::from_secs(3) }),
        ("a chunk size with a control in its extension", raw(b"POST /s/plain HTTP/1.1\r\nHost: 127.0.0.1:{q}\r\nCookie: deck=good\r\nTransfer-Encoding: chunked\r\n\r\n5;a\x01\r\nhello\r\n0\r\n\r\n")),
        ("seventy trailer lines", Sent { pieces: vec![(0, format!("POST /s/plain HTTP/1.1\r\nHost: 127.0.0.1:{{q}}\r\nCookie: deck=good\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabc\r\n0\r\n{}\r\n", (0..70).map(|i| format!("T{i}: x\r\n")).collect::<String>()).into_bytes())], half_close: false, read_for: Duration::from_secs(3) }),
        ("a body shorter than it says, the client done", Sent { pieces: vec![(0, b"POST /s/plain HTTP/1.1\r\nHost: 127.0.0.1:{q}\r\nCookie: deck=good\r\nContent-Length: 10\r\n\r\nabc".to_vec())], half_close: true, read_for: Duration::from_secs(3) }),
        ("a body longer than it says, at once", raw(b"POST /s/plain HTTP/1.1\r\nHost: 127.0.0.1:{q}\r\nCookie: deck=good\r\nContent-Length: 3\r\n\r\nabcGET /smuggled HTTP/1.1\r\nHost: x\r\n\r\n")),
        ("a body longer than it says, after a pause", Sent { pieces: vec![(0, b"POST /s/hold HTTP/1.1\r\nHost: 127.0.0.1:{q}\r\nCookie: deck=good\r\nContent-Length: 3\r\n\r\nabc".to_vec()), (60, b"GET /smuggled HTTP/1.1\r\nHost: x\r\n\r\n".to_vec())], half_close: false, read_for: Duration::from_secs(3) }),
        ("a second request on the connection", Sent { pieces: vec![(0, b"GET /s/hold HTTP/1.1\r\nHost: 127.0.0.1:{q}\r\nCookie: deck=good\r\n\r\n".to_vec()), (400, b"GET /s/second HTTP/1.1\r\nHost: 127.0.0.1:{q}\r\nCookie: deck=good\r\n\r\n".to_vec())], half_close: false, read_for: Duration::from_secs(3) }),
        ("a header line folded", r(format!("GET /s/plain HTTP/1.1\n{me}X-A: one\n\ttwo\n  three\n\n"))),
        ("Host folded", r("GET /s/plain HTTP/1.1\nHost: 127.0.0.1\n :{q}\nCookie: deck=good\n\n".into())),
        ("Cookie folded", r("GET /s/plain HTTP/1.1\nHost: 127.0.0.1:{q}\nCookie: app=1;\n deck=good\n\n".into())),
        ("the first header line folded", r(format!("GET /s/plain HTTP/1.1\n folded: first\n{me}\n"))),
        ("a header line with no colon in the middle", r("GET /s/plain HTTP/1.1\nHost: 127.0.0.1:{q}\nno colon here\nCookie: deck=good\n\n".into())),
        ("a header line with a space before its colon", r("GET /s/plain HTTP/1.1\nHost: 127.0.0.1:{q}\nCookie : deck=good\nCookie: deck=good\n\n".into())),
        ("a header named with no name", r(format!("GET /s/plain HTTP/1.1\n{me}: nameless\nX-B: 1\n\n"))),
        ("a header named past a token", r(format!("GET /s/plain HTTP/1.1\n{me}X(A): 1\nX\"B: 2\nX,C: 3\nX@D: 4\n\n"))),
        ("From lines", r(format!("GET /s/plain HTTP/1.1\nFrom start\n{me}From middle\nX-B: 1\nFrom end\n\n"))),
        ("a bare CR inside a header line", raw(b"POST /s/plain HTTP/1.1\r\nHost: 127.0.0.1:{q}\r\nCookie: deck=good\r\nX-A: a\rContent-Length: 5\r\n\r\nhello")),
        ("a bare CR inside the Host line", raw(b"GET /s/plain HTTP/1.1\r\nHost: evil.example\rHost: 127.0.0.1:{q}\r\nCookie: deck=good\r\n\r\n")),
        ("CR CR LF ends", raw(b"GET /s/plain HTTP/1.1\r\r\nHost: 127.0.0.1:{q}\r\r\nCookie: deck=good\r\r\n\r\r\n")),
        ("a request line with a bare LF", raw(b"GET /s/plain HTTP/1.1\nHost: 127.0.0.1:{q}\r\nCookie: deck=good\r\n\r\n")),
        ("all of it by bare LF", raw(b"GET /s/plain HTTP/1.1\nHost: 127.0.0.1:{q}\nCookie: deck=good\n\n")),
        ("values with what Python splits on", raw(b"GET /s/plain HTTP/1.1\r\nHost: 127.0.0.1:{q}\r\nCookie: deck=good\r\nX-V: a\x0bb\x0cc\x1cd\x1fe\x85f\xa0g\th  i\r\nX-N: a\x00b\x7fc\xffd\r\n\r\n")),
        ("a NUL in the path", raw(b"GET /s/pl\x00ain HTTP/1.1\r\nHost: 127.0.0.1:{q}\r\nCookie: deck=good\r\n\r\n")),
        ("a control in the path", r("GET /a\x01b HTTP/1.1\nHost: 127.0.0.1:{q}\nCookie: deck=good\n\n".into())),
        ("a byte past ASCII in the path", raw(b"GET /s/plain\xe9 HTTP/1.1\r\nHost: 127.0.0.1:{q}\r\nCookie: deck=good\r\n\r\n")),
        ("a path of two slashes", r("GET //s/plain?x HTTP/1.1\nHost: 127.0.0.1:{q}\nCookie: deck=good\n\n".into())),
        ("an absolute address as the path", r("GET http://example.invalid/ HTTP/1.1\nHost: 127.0.0.1:{q}\nCookie: deck=good\n\n".into())),
        ("a path with no slash", r("GET * HTTP/1.1\nHost: 127.0.0.1:{q}\nCookie: deck=good\n\n".into())),
        ("words split by a 0x85", raw(b"GET\x85/s/plain\x85HTTP/1.1\r\nHost: 127.0.0.1:{q}\r\nCookie: deck=good\r\n\r\n")),
        ("words split by a tab", raw(b"GET\t/s/plain\tHTTP/1.1\r\nHost: 127.0.0.1:{q}\r\nCookie: deck=good\r\n\r\n")),
        ("CONNECT", r("CONNECT example.invalid:443 HTTP/1.1\nHost: example.invalid:443\n\n".into())),
        ("get in small letters", r("get /s/plain HTTP/1.1\nHost: 127.0.0.1:{q}\nCookie: deck=good\n\n".into())),
        ("TRACE", r("TRACE /s/plain HTTP/1.1\nHost: 127.0.0.1:{q}\nCookie: deck=good\n\n".into())),
        ("HEAD, not signed in", r("HEAD /s/plain HTTP/1.1\nHost: 127.0.0.1:{q}\n\n".into())),
        ("HEAD, DELETE, OPTIONS, PATCH signed in", r(format!("PATCH /s/plain HTTP/1.1\n{me}Content-Length: 2\n\nhi"))),
        ("DELETE", r(format!("DELETE /s/plain HTTP/1.1\n{me}\n"))),
        ("OPTIONS", r(format!("OPTIONS /s/plain HTTP/1.1\n{me}\n"))),
        ("HEAD", r(format!("HEAD /s/plain HTTP/1.1\n{me}\n"))),
        ("HTTP/0.9", raw(b"GET /s/plain\r\n\r\n")),
        ("HTTP/0.9 with headers, signed in", raw(b"GET /s/plain\r\nHost: 127.0.0.1:{q}\r\nCookie: deck=good\r\n\r\n")),
        ("HTTP/0.9 POST", raw(b"POST /s/plain\r\n\r\n")),
        ("HTTP/2.0", r("GET /s/plain HTTP/2.0\nHost: 127.0.0.1:{q}\n\n".into())),
        ("HTTX/1.1", r("GET /s/plain HTTX/1.1\nHost: 127.0.0.1:{q}\n\n".into())),
        ("HTTP/1.1.1", r("GET /s/plain HTTP/1.1.1\n\n".into())),
        ("HTTP/1.x", r("GET /s/plain HTTP/1.x\n\n".into())),
        ("HTTP/-1.5, signed in", r(format!("GET /s/plain HTTP/-1.5\n{me}\n"))),
        ("HTTP/１.１, signed in", r(format!("GET /s/plain HTTP/\u{ff11}.\u{ff11}\n{me}\n"))),
        ("four words", r("GET /s/plain x HTTP/1.1\n\n".into())),
        ("one word", r("GET\n\n".into())),
        ("an empty request line", raw(b"\r\n")),
        ("nothing at all, the client done", Sent { pieces: vec![], half_close: true, read_for: Duration::from_secs(3) }),
        ("a request line of 70000 bytes", Sent { pieces: vec![(0, format!("GET /{} HTTP/1.1\r\n\r\n", "a".repeat(70000)).into_bytes())], half_close: false, read_for: Duration::from_secs(3) }),
        ("a header line of 70000 bytes", Sent { pieces: vec![(0, format!("GET /s/plain HTTP/1.1\r\nHost: 127.0.0.1:{{q}}\r\nX-Long: {}\r\n\r\n", "a".repeat(70000)).into_bytes())], half_close: false, read_for: Duration::from_secs(3) }),
        ("a header line of 65530 bytes", Sent { pieces: vec![(0, format!("GET /s/plain HTTP/1.1\r\nHost: 127.0.0.1:{{q}}\r\nCookie: deck=good\r\nX-Long: {}\r\n\r\n", "a".repeat(65520)).into_bytes())], half_close: false, read_for: Duration::from_secs(3) }),
        ("a hundred header lines", Sent { pieces: vec![(0, format!("GET /s/plain HTTP/1.1\r\n{}\r\n", (0..100).map(|i| format!("H{i}: x\r\n")).collect::<String>()).into_bytes())], half_close: false, read_for: Duration::from_secs(3) }),
        ("ninety-nine header lines", Sent { pieces: vec![(0, format!("GET /s/plain HTTP/1.1\r\nHost: 127.0.0.1:{{q}}\r\nCookie: deck=good\r\n{}\r\n", (0..97).map(|i| format!("H{i}: x\r\n")).collect::<String>()).into_bytes())], half_close: false, read_for: Duration::from_secs(3) }),
        ("Expect: 100-continue", r(format!("POST /s/plain HTTP/1.1\n{me}Expect: 100-continue\nContent-Length: 2\n\nhi"))),
        ("hop-by-hop headers", r(format!("GET /s/plain HTTP/1.1\n{me}Connection: keep-alive, X-Drop\nKeep-Alive: 300\nProxy-Connection: x\nTE: trailers\nTrailer: X\nUpgrade: h2c\nX-Drop: kept anyway\n\n"))),
        ("an upgrade to a socket of the page's own", Sent { pieces: vec![(0, b"GET /s/ws HTTP/1.1\r\nHost: 127.0.0.1:{q}\r\nCookie: deck=good\r\nConnection: Upgrade\r\nUpgrade: websocket\r\nOrigin: http://127.0.0.1:{q}\r\n\r\nhello".to_vec()), (300, b"again".to_vec()), (300, Vec::new())], half_close: true, read_for: Duration::from_secs(3) }),
        ("an upgrade, the page speaking first", Sent { pieces: vec![(0, b"GET /s/ws-early HTTP/1.1\r\nHost: 127.0.0.1:{q}\r\nCookie: deck=good\r\nConnection: keep-alive, Upgrade\r\nUpgrade: websocket\r\n\r\n".to_vec()), (300, b"x".to_vec()), (300, Vec::new())], half_close: true, read_for: Duration::from_secs(3) }),
        ("an upgrade said with a space in it", r(format!("GET /s/ws HTTP/1.1\n{me}Connection: Upgrade\nUpgrade: web socket\n\n"))),
        ("an upgrade said folded", r(format!("GET /s/ws HTTP/1.1\n{me}Connection: Upgrade\nUpgrade: websocket,\n h2c\n\n"))),
        ("an upgrade with no Connection: upgrade", r(format!("GET /s/ws HTTP/1.1\n{me}Upgrade: websocket\n\n"))),
        ("an upgrade asked with a body", Sent { pieces: vec![(0, b"POST /s/ws HTTP/1.1\r\nHost: 127.0.0.1:{q}\r\nCookie: deck=good\r\nConnection: upgrade\r\nUpgrade: x\r\nContent-Length: 3\r\n\r\nabcdef".to_vec()), (300, Vec::new())], half_close: true, read_for: Duration::from_secs(3) }),
        ("a client that stops in the request line", Sent { pieces: vec![(0, b"GET /s/pla".to_vec())], half_close: true, read_for: Duration::from_secs(3) }),
        ("a client that stops in the head", Sent { pieces: vec![(0, b"GET /s/plain HTTP/1.1\r\nHost: 127.0.0.1:{q}\r\nCookie: deck=go".to_vec())], half_close: true, read_for: Duration::from_secs(3) }),
        ("a client that stops in a chunk", Sent { pieces: vec![(0, b"POST /s/plain HTTP/1.1\r\nHost: 127.0.0.1:{q}\r\nCookie: deck=good\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhel".to_vec())], half_close: true, read_for: Duration::from_secs(3) }),
        ("a client that says nothing", Sent { pieces: vec![], half_close: false, read_for: Duration::from_secs(3) }),
        ("a client that says half a head and waits", Sent { pieces: vec![(0, b"GET /s/plain HTTP/1.1\r\nHost: 127".to_vec())], half_close: false, read_for: Duration::from_secs(3) }),
        ("a head said a byte at a time", Sent { pieces: b"GET /s/plain HTTP/1.1\r\nHost: 127.0.0.1:{q}\r\nCookie: deck=good\r\n\r\n".iter().map(|b| (2, vec![*b])).collect(), half_close: false, read_for: Duration::from_secs(3) }),
        ("an answer before the answer", r(format!("GET /s/early HTTP/1.1\n{me}\n"))),
        ("the page's cookies", r(format!("GET /s/cookies HTTP/1.1\n{me}\n"))),
        ("the page's own address sent back", r(format!("GET /s/location?http://127.0.0.1:{{far}}/next%3Fa=1 HTTP/1.1\n{me}\n"))),
        ("the page's own address by another name", r(format!("GET /s/location?HTTP://LOCALHOST:{{far}}#x HTTP/1.1\n{me}\n"))),
        ("the page's own address, by ::1", r(format!("GET /s/location?http://[::1]:{{far}}?q HTTP/1.1\n{me}\n"))),
        ("the page's own address with nothing after", r(format!("GET /s/location?http://127.0.0.1:{{far}} HTTP/1.1\n{me}\n"))),
        ("an address that only begins like the page's", r(format!("GET /s/location?http://127.0.0.1:{{far}}0/x HTTP/1.1\n{me}\n"))),
        ("an address of another page", r(format!("GET /s/location?https://example.invalid/x HTTP/1.1\n{me}\n"))),
        ("who may show it inside, by 127.0.0.1", r(format!("GET /s/csp HTTP/1.1\n{me}\n"))),
        ("who may show it inside, by localhost", r("GET /s/csp HTTP/1.1\nHost: localhost:{q}\nCookie: deck=good\n\n".into())),
        ("who may show it inside, by tailscale serve", r("GET /s/csp HTTP/1.1\nHost: box.example-net.ts.net:22090\nCookie: deck=good\nX-Forwarded-For: 100.64.0.7\nX-Forwarded-Host: box.example-net.ts.net:22090\nX-Forwarded-Proto: https\nTailscale-User-Login: me@example.invalid\n\n".into())),
        ("an answer by bare LF", r(format!("GET /s/lf HTTP/1.1\n{me}\n"))),
        ("an answer with mixed line ends", r(format!("GET /s/mixed HTTP/1.1\n{me}\n"))),
        ("a long head", r(format!("GET /s/big HTTP/1.1\n{me}\n"))),
        ("a head longer than a head is", r(format!("GET /s/huge HTTP/1.1\n{me}\n"))),
        ("a head at the edge", r(format!("GET /s/edge HTTP/1.1\n{me}\n"))),
        ("a head that does not end", r(format!("GET /s/trunc HTTP/1.1\n{me}\n"))),
        ("a page that closes without a word", r(format!("GET /s/reset HTTP/1.1\n{me}\n"))),
        ("a page that does not answer in time", r(format!("GET /s/silent HTTP/1.1\n{me}\n"))),
                (
            "a bare CR inside a line of the answer",
            r(format!("GET /s/crinside HTTP/1.1\n{me}\n")),
        ),
("a page whose status line is no status line", r(format!("GET /s/nostatus HTTP/1.1\n{me}\n"))),
        ("an answer with bytes past ASCII", r(format!("GET /s/highbytes HTTP/1.1\n{me}\n"))),
        ("an answer kept open", Sent { pieces: vec![(0, b"GET /s/stream HTTP/1.1\r\nHost: 127.0.0.1:{q}\r\nCookie: deck=good\r\n\r\n".to_vec())], half_close: false, read_for: Duration::from_millis(800) }),
    ];
    v.push((
        "a request to a page not up",
        r(format!("GET /s/plain HTTP/1.1\n{me}\n")),
    ));
    v
}

/// The requests where the Rust no longer answers as the Python does, taken out of the comparison by name: what the
/// Rust answers to each is held by its own test (below, under "fixed in 0.45.1"), named beside it.
const FIXED: &[&str] = &[
    // fixed in 0.45.1: a page's answer with a bare CR in its head is not passed on (a_page_s_answer_with_a_bare_cr…)
    "a bare CR inside a line of the answer",
    // fixed in 0.45.1: what is said before the page's 101 ends the connection; a 101 not asked for is not passed on
    // (an_upgrade_is_handed_on_only_where_it_was_asked_for…)
    "an upgrade to a socket of the page's own",
    "an upgrade asked with a body",
    "an upgrade with no Connection: upgrade",
    // fixed in 0.45.1: a request head with a line that is no header is refused at once
    // (a_request_head_with_a_line_that_is_no_header…)
    "a header line with no colon in the middle",
    "a header line with a space before its colon",
    "a bare CR inside a header line",
    "a bare CR inside the Host line",
    "CR CR LF ends",
    // fixed in 0.45.1: a Content-Length `int()` does not read is refused (a_content_length_that_is_no_number…)
    "Content-Length with a separator 0x1c",
    // fixed in 0.45.1: only HTTP/1 is passed on, and every refusal has a status line (only_a_request_of_http_1…)
    "HTTP/0.9",
    "HTTP/0.9 with headers, signed in",
    "HTTP/0.9 POST",
    "a client that stops in the request line",
    "HTTP/-1.5, signed in",
    "HTTP/\u{ff11}.\u{ff11}, signed in",
    "HTTP/2.0",
    "HTTX/1.1",
    "HTTP/1.1.1",
    "HTTP/1.x",
    "one word",
];

/// An error page of the Python's (`send_error`) with its code said by its words, as the Rust says it since 0.45.1
/// (Python 3.9 wrote `str()` of its enum there, `HTTPStatus.BAD_REQUEST`), and the length its head gives made the
/// page's again. Anything else as it is.
fn by_its_words(b: &[u8]) -> Vec<u8> {
    let s: String = b.iter().map(|&c| c as char).collect();
    let said = regex::Regex::new(r"Error code explanation: HTTPStatus\.([A-Z_]+) - ").unwrap();
    let Some(m) = said.captures(&s) else {
        return b.to_vec();
    };
    let words = match &m[1] {
        "BAD_REQUEST" => "Bad Request",
        "REQUEST_URI_TOO_LONG" => "Request-URI Too Long",
        "REQUEST_HEADER_FIELDS_TOO_LARGE" => "Request Header Fields Too Large",
        "NOT_IMPLEMENTED" => "Not Implemented",
        "HTTP_VERSION_NOT_SUPPORTED" => "HTTP Version Not Supported",
        other => panic!("an error page of a code not known here: {other}"),
    };
    let was = format!("HTTPStatus.{}", &m[1]);
    let s = s.replacen(&was, words, 1);
    let length = regex::Regex::new(r"\r\nContent-Length: ([0-9]+)\r\n").unwrap();
    let s = match length.captures(&s) {
        Some(l) => {
            let n: usize = l[1].parse().unwrap();
            let fixed = format!("\r\nContent-Length: {}\r\n", n + words.len() - was.len());
            s.replacen(&l[0], &fixed, 1)
        }
        None => s,
    };
    s.chars().map(|c| c as u8).collect()
}

/// The Rust's proxy in front of TO, as the Python's side runs its own.
fn rust_through(dir: &std::path::Path, to: pages::To, wait: f64, timeout: f64) -> ThroughServer {
    let mut t = ThroughTo::new(
        to,
        (7788, 7443),
        Net::new(Some(HOST), Some(OWNER), &[]),
        access(dir),
        resolve(),
    );
    t.live = Some(Arc::new(pages::Live::default()));
    t.used = Some(Arc::new(std::sync::atomic::AtomicU64::new(0)));
    t.wait = wait;
    t.timeout = timeout;
    ThroughServer::bind("127.0.0.1", 0, Arc::new(t)).unwrap()
}

#[test]
fn the_proxy_is_the_python_s_on_the_wire_for_every_request_made_to_trip_it() {
    let (_tmp, dir) = home("through");
    let (wait, timeout) = (1.5, 1.0);
    // (a far side for each, alike: the two run side by side)
    let ports = [
        Arc::new(std::sync::Mutex::new(0)),
        Arc::new(std::sync::Mutex::new(0)),
    ];
    let fars = [
        Far::start(far_script(ports[0].clone()), Duration::from_millis(120)),
        Far::start(far_script(ports[1].clone()), Duration::from_millis(120)),
    ];
    *ports[0].lock().unwrap() = fars[0].port;
    *ports[1].lock().unwrap() = fars[1].port;
    let to_file = dir.join("to.json");
    std::fs::write(
        &to_file,
        json!(["http", "127.0.0.1", fars[0].port]).to_string(),
    )
    .unwrap();
    let py_through = python_running(
        &dir,
        &[
            "through",
            to_file.to_str().unwrap(),
            &wait.to_string(),
            &timeout.to_string(),
        ],
    )
    .unwrap();
    let rs_through = rust_through(
        &dir,
        ("http".into(), "127.0.0.1".into(), fars[1].port),
        wait,
        timeout,
    );
    // (one more of each, to a page that is not up)
    let down = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let down_file = dir.join("down.json");
    std::fs::write(&down_file, json!(["http", "127.0.0.1", down]).to_string()).unwrap();
    let py_down = python_running(
        &dir,
        &[
            "through",
            down_file.to_str().unwrap(),
            &wait.to_string(),
            &timeout.to_string(),
        ],
    )
    .unwrap();
    let rs_down = rust_through(
        &dir,
        ("http".into(), "127.0.0.1".into(), down),
        wait,
        timeout,
    );
    let sides = [
        (py_through.port, fars[0].port, py_down.port),
        (rs_through.addr.port(), fars[1].port, rs_down.addr.port()),
    ];
    let mut differ = Vec::new();
    let mut table = Vec::new();
    let names: Vec<&str> = tripping().iter().map(|(n, _)| *n).collect();
    assert!(
        FIXED.iter().all(|f| names.contains(f)),
        "every request taken out of the comparison is one of them"
    );
    for (name, send) in tripping() {
        let got: Vec<(Back, Vec<Vec<u8>>)> = std::thread::scope(|sc| {
            let runs: Vec<_> = (0..2)
                .map(|i| {
                    let (q, far, q_down) = sides[i];
                    let send = send.clone();
                    let far_side = &fars[i];
                    sc.spawn(move || {
                        let q = if name == "a request to a page not up" {
                            q_down
                        } else {
                            q
                        };
                        let fill = |b: &[u8]| -> Vec<u8> {
                            let s: String = b.iter().map(|&c| c as char).collect();
                            s.replace("{q}", &q.to_string())
                                .replace("{far}", &far.to_string())
                                .chars()
                                .map(|c| c as u8)
                                .collect()
                        };
                        let back = play(q, &send, &fill);
                        std::thread::sleep(Duration::from_millis(150));
                        let reached = far_side.take();
                        let names: HashMap<String, String> = [
                            (q.to_string(), "{q}".to_string()),
                            (far.to_string(), "{far}".to_string()),
                        ]
                        .into();
                        (
                            Back {
                                bytes: normal(&back.bytes, &names),
                                end: back.end,
                            },
                            reached.iter().map(|b| normal(b, &names)).collect(),
                        )
                    })
                })
                .collect();
            runs.into_iter().map(|r| r.join().unwrap()).collect()
        });
        let (py, rs) = (&got[0], &got[1]);
        let first = |b: &[u8]| {
            String::from_utf8_lossy(b.split(|c| *c == b'\n').next().unwrap_or(b""))
                .trim_end()
                .to_string()
        };
        table.push(format!(
            "{name} | python: {} ({} bytes, {}), far side got {} | rust: {} ({} bytes, {}), far side got {}",
            first(&py.0.bytes),
            py.0.bytes.len(),
            py.0.end,
            py.1.iter().map(|b| format!("{} bytes", b.len())).collect::<Vec<_>>().join(", "),
            first(&rs.0.bytes),
            rs.0.bytes.len(),
            rs.0.end,
            rs.1.iter().map(|b| format!("{} bytes", b.len())).collect::<Vec<_>>().join(", ")
        ));
        // (what the Python does that the record says of it, as seen here; the Rust no longer does it, see FIXED)
        if name == "a bare CR inside a line of the answer" {
            assert!(
                has(&py.0.bytes, b"X-A: a\rSet-Cookie: deck=evil\r\n"),
                "{}",
                shown(&py.0.bytes)
            );
        }
        if name == "an upgrade asked with a body" {
            assert!(
                py.1.iter().any(|b| has(b, b"\r\n\r\nabcdef")),
                "{:?}",
                py.1.iter().map(|b| shown(b)).collect::<Vec<_>>()
            );
        }
        if FIXED.contains(&name) {
            continue; // fixed in 0.45.1: not compared, see FIXED
        }
        // (fixed in 0.45.1: an error page names its code by its words, where Python 3.9 wrote its enum: levelled in
        // the Python's answer, and the rest of it compared)
        let py_bytes = by_its_words(&py.0.bytes);
        if py_bytes != rs.0.bytes || py.1 != rs.1 || py.0.end != rs.0.end {
            differ.push(format!(
                "{name}:\n  python said back ({}): {}\n  rust said back ({}):   {}\n  python's far side got: {:?}\n  rust's far side got:   {:?}",
                py.0.end,
                py::head(&shown(&py_bytes), 1500),
                rs.0.end,
                py::head(&shown(&rs.0.bytes), 1500),
                py.1.iter().map(|b| py::head(&shown(b), 1500).to_string()).collect::<Vec<_>>(),
                rs.1.iter().map(|b| py::head(&shown(b), 1500).to_string()).collect::<Vec<_>>()
            ));
        }
    }
    if let Ok(path) = std::env::var("PAGES_CROSS_TABLE") {
        std::fs::write(path, table.join("\n")).unwrap();
    }
    // (what the comparison levels in the Python's answers, `normal`: fixed in 0.45.1, the proxy names itself by this
    // program and its version, where the Python named its library)
    assert_eq!(
        sturnus_deck::pages::through::SERVER,
        format!("Sturnus/{}", sturnus_deck::VERSION)
    );
    assert!(
        differ.is_empty(),
        "{} of {} differ:\n{}",
        differ.len(),
        table.len() - FIXED.len(),
        differ.join("\n\n")
    );
    eprintln!(
        "{} requests, the same on the wire from both ({} more no longer compared: fixed in 0.45.1)",
        table.len() - FIXED.len(),
        FIXED.len()
    );
}

#[test]
fn a_page_that_speaks_https_is_passed_on_and_probed_as_the_python_does() {
    if sturnus_base::run::which("openssl").is_none() {
        eprintln!("no openssl to make a certificate with: passed over");
        return;
    }
    let (_tmp, dir) = home("tls");
    let Some(page) = python_running(&dir, &["tlspage", dir.join("home").to_str().unwrap()]) else {
        eprintln!("openssl made no certificate: passed over");
        return;
    };
    let to_file = dir.join("to.json");
    std::fs::write(
        &to_file,
        json!(["https", "127.0.0.1", page.port]).to_string(),
    )
    .unwrap();
    let py_through =
        python_running(&dir, &["through", to_file.to_str().unwrap(), "5", "5"]).unwrap();
    let rs_through = rust_through(
        &dir,
        ("https".into(), "127.0.0.1".into(), page.port),
        5.0,
        5.0,
    );
    let sends = [
        ("a body to a page of https", raw(format!("POST /hello HTTP/1.1\r\nHost: 127.0.0.1:{{q}}\r\nCookie: deck=good\r\nOrigin: http://127.0.0.1:{{q}}\r\nContent-Length: 40000\r\n\r\n{}", "x".repeat(40000)).as_bytes())),
        ("its own address sent back", raw(b"GET /away HTTP/1.1\r\nHost: 127.0.0.1:{q}\r\nCookie: deck=good\r\n\r\n")),
        ("not signed in", raw(b"GET /hello HTTP/1.1\r\nHost: 127.0.0.1:{q}\r\n\r\n")),
    ];
    for (name, send) in sends {
        let mut backs = Vec::new();
        for q in [py_through.port, rs_through.addr.port()] {
            let fill = |b: &[u8]| -> Vec<u8> {
                let s: String = b.iter().map(|&c| c as char).collect();
                s.replace("{q}", &q.to_string())
                    .chars()
                    .map(|c| c as u8)
                    .collect()
            };
            let back = play(q, &send, &fill);
            let names: HashMap<String, String> = [
                (q.to_string(), "{q}".to_string()),
                (page.port.to_string(), "{page}".to_string()),
            ]
            .into();
            backs.push((normal(&back.bytes, &names), back.end));
        }
        assert_eq!(
            backs[0],
            backs[1],
            "{name}:\n{}\n{}",
            shown(&backs[0].0),
            shown(&backs[1].0)
        );
        assert!(
            backs[0].0.starts_with(b"HTTP/1."),
            "{name}: {}",
            shown(&backs[0].0)
        );
    }
    // (asked as a browser asks: its certificate is not taken; asked as the deck passes it on: it answers)
    let url = json!(format!("https://127.0.0.1:{}/hello", page.port));
    let r = resolve();
    let verified = pages::web_probe(&url, &json!(""), true, &[], &r);
    let loose = pages::web_probe(&url, &json!(""), false, &[], &r);
    assert_eq!(
        (verified["why"].clone(), loose["ok"].clone()),
        (json!("cert"), json!(true)),
        "{verified:?} {loose:?}"
    );
    // (said to speak https, and does not: given up on, as the Python does)
    let far = Far::start(
        Arc::new(|_: &str, _: &[u8]| Act::Silent(Duration::from_secs(8))),
        Duration::from_millis(50),
    );
    let to_file = dir.join("plain.json");
    std::fs::write(
        &to_file,
        json!(["https", "127.0.0.1", far.port]).to_string(),
    )
    .unwrap();
    let py_plain = python_running(&dir, &["through", to_file.to_str().unwrap(), "5", "5"]).unwrap();
    let rs_plain = rust_through(
        &dir,
        ("https".into(), "127.0.0.1".into(), far.port),
        5.0,
        5.0,
    );
    let mut backs = Vec::new();
    for q in [py_plain.port, rs_plain.addr.port()] {
        let send = Sent {
            pieces: vec![(
                0,
                format!("GET / HTTP/1.1\r\nHost: 127.0.0.1:{q}\r\nCookie: deck=good\r\n\r\n")
                    .into_bytes(),
            )],
            half_close: false,
            read_for: Duration::from_secs(15),
        };
        let back = play(q, &send, &|b: &[u8]| b.to_vec());
        let names: HashMap<String, String> = [(q.to_string(), "{q}".to_string())].into();
        backs.push((normal(&back.bytes, &names), back.end));
    }
    assert_eq!(
        backs[0],
        backs[1],
        "{}\n{}",
        shown(&backs[0].0),
        shown(&backs[1].0)
    );
    assert!(
        backs[0].0.starts_with(b"HTTP/1.0 502 "),
        "{}",
        shown(&backs[0].0)
    );
}

/// (not run with the rest: a count of how a connection ends when the client says more after its request, the page
/// having answered and closed. Run it by name, with `--ignored --nocapture`. Since 0.45.1 the Rust's ends closed, the
/// answer whole, every time: held by `the_answer_arrives_whole_when_more_is_said_after_the_request`)
#[test]
#[ignore]
fn how_a_connection_ends_when_more_is_said_after_the_request() {
    let (_tmp, dir) = home("race");
    let ports = [
        Arc::new(std::sync::Mutex::new(0)),
        Arc::new(std::sync::Mutex::new(0)),
    ];
    let fars = [
        Far::start(far_script(ports[0].clone()), Duration::from_millis(120)),
        Far::start(far_script(ports[1].clone()), Duration::from_millis(120)),
    ];
    let to_file = dir.join("to.json");
    std::fs::write(
        &to_file,
        json!(["http", "127.0.0.1", fars[0].port]).to_string(),
    )
    .unwrap();
    let py_through =
        python_running(&dir, &["through", to_file.to_str().unwrap(), "1.5", "1.0"]).unwrap();
    let rs_through = rust_through(
        &dir,
        ("http".into(), "127.0.0.1".into(), fars[1].port),
        1.5,
        1.0,
    );
    let send = Sent {
        pieces: vec![
            (0, b"POST /s/plain HTTP/1.1\r\nHost: 127.0.0.1:{q}\r\nCookie: deck=good\r\nContent-Length: 3\r\n\r\nabc".to_vec()),
            (60, b"GET /smuggled HTTP/1.1\r\nHost: x\r\n\r\n".to_vec()),
        ],
        half_close: false,
        read_for: Duration::from_secs(3),
    };
    for (who, q, far) in [
        ("python", py_through.port, &fars[0]),
        ("rust", rs_through.addr.port(), &fars[1]),
    ] {
        let mut ends: HashMap<String, usize> = HashMap::new();
        for _ in 0..30 {
            let fill = |b: &[u8]| -> Vec<u8> {
                let s: String = b.iter().map(|&c| c as char).collect();
                s.replace("{q}", &q.to_string())
                    .chars()
                    .map(|c| c as u8)
                    .collect()
            };
            let back = play(q, &send, &fill);
            *ends
                .entry(format!("{} bytes, {}", back.bytes.len(), back.end))
                .or_default() += 1;
            far.take();
        }
        eprintln!("{who}: {ends:?}");
    }
}

// ---------- where the Rust no longer does as the Python does (fixed in 0.45.1) ----------
//
// The requests taken out of the comparisons above, and more of their kind: what the Rust's proxy and probe answer to
// them now. Nothing of the Python is run here.

/// The Rust's proxy in front of a far side of `far_script`'s, with a time limit of TIMEOUT for a request to be said:
/// (the far side, the proxy, where the test's world is).
fn rust_alone(name: &str, timeout: f64) -> (Far, ThroughServer, tempfile::TempDir) {
    let (tmp, dir) = home(name);
    let port = Arc::new(std::sync::Mutex::new(0));
    let far = Far::start(far_script(port.clone()), Duration::from_millis(120));
    *port.lock().unwrap() = far.port;
    let through = rust_through(
        &dir,
        ("http".into(), "127.0.0.1".into(), far.port),
        1.5,
        timeout,
    );
    (far, through, tmp)
}

/// SEND played to the proxy at Q, `{q}` and `{far}` filled in: what came back.
fn played(q: u16, far: u16, send: &Sent) -> Back {
    let fill = |b: &[u8]| -> Vec<u8> {
        let s: String = b.iter().map(|&c| c as char).collect();
        s.replace("{q}", &q.to_string())
            .replace("{far}", &far.to_string())
            .chars()
            .map(|c| c as u8)
            .collect()
    };
    play(q, send, &fill)
}

/// The proxy's own words for an answer of the page's it cannot pass on, in the language it speaks here.
fn no_answer() -> &'static [u8] {
    sturnus_base::tx(
        "这个页面的服务没有答完，或者答得不像样。",
        "What serves this page did not finish its answer, or answered what is no answer.",
    )
    .as_bytes()
}

#[test]
fn a_page_s_answer_with_a_bare_cr_in_its_head_is_not_passed_on() {
    let (far, through, _tmp) = rust_alone("bare-cr", 1.0);
    let q = through.addr.port();
    let me = "Host: 127.0.0.1:{q}\nCookie: deck=good\n";
    // (a CR inside a line, and a CR before a line's CR LF: a browser that ended the line there would read a
    // `Set-Cookie: deck=…` behind another header's value)
    for path in ["crinside", "crcrlf", "early-cr"] {
        let back = played(
            q,
            far.port,
            &req(&format!("GET /s/{path} HTTP/1.1\n{me}\n")),
        );
        assert!(
            back.bytes.starts_with(b"HTTP/1.0 502 Bad Gateway\r\n")
                && back.bytes.ends_with(no_answer())
                && !has(&back.bytes, b"deck=evil"),
            "{path}: {}",
            shown(&back.bytes)
        );
    }
    // (an answer before the answer handed on already: the head after it, with a bare CR, is not; the connection ends)
    let back = played(
        q,
        far.port,
        &req(&format!("GET /s/late-cr HTTP/1.1\n{me}\n")),
    );
    assert_eq!(
        (shown(&back.bytes), back.end.as_str()),
        (
            shown(b"HTTP/1.1 103 Early Hints\r\nLink: </app.js>; rel=preload\r\n\r\n"),
            "closed"
        )
    );
    // (a CR in the body is the body's: passed on as it is)
    let back = played(
        q,
        far.port,
        &req(&format!("GET /s/crbody HTTP/1.1\n{me}\n")),
    );
    assert!(
        back.bytes.starts_with(b"HTTP/1.1 200 OK\r\n") && back.bytes.ends_with(b"\r\n\r\na\rb"),
        "{}",
        shown(&back.bytes)
    );
}

#[test]
fn an_upgrade_is_handed_on_only_where_it_was_asked_for_to_a_browser_that_waits_for_it() {
    let (far, through, _tmp) = rust_alone("upgrade", 1.0);
    let q = through.addr.port();
    let asked = "GET /s/ws HTTP/1.1\r\nHost: 127.0.0.1:{q}\r\nCookie: deck=good\r\nConnection: Upgrade\r\nUpgrade: websocket\r\n\r\n";
    // (the browser says nothing more until it has the 101: a socket of the page's own, both ways)
    let back = played(
        q,
        far.port,
        &Sent {
            pieces: vec![
                (0, asked.as_bytes().to_vec()),
                (500, b"hello".to_vec()),
                (300, Vec::new()),
            ],
            half_close: true,
            read_for: Duration::from_secs(3),
        },
    );
    assert!(
        back.bytes.starts_with(
            b"HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n"
        ) && back.bytes.ends_with(b"\r\n\r\nHELLO"),
        "{}",
        shown(&back.bytes)
    );
    far.take();
    // (said before the 101, right behind the asking, or past the length the request gave: no browser does that, and
    // a page that answers 101 and goes on reading HTTP would read it as a second request. The connection ends;
    // nothing of it, nor of the page's socket, is handed on)
    for (name, said, first, more) in [
        (
            "right behind the asking",
            format!("{asked}hello"),
            &b"Upgrade: websocket\r\n\r\n"[..],
            &b"hello"[..],
        ),
        (
            "past the request's length",
            "POST /s/ws HTTP/1.1\r\nHost: 127.0.0.1:{q}\r\nCookie: deck=good\r\nConnection: upgrade\r\nUpgrade: x\r\nContent-Length: 3\r\n\r\nabcdef".into(),
            &b"\r\n\r\nabc"[..],
            &b"def"[..],
        ),
    ] {
        let back = played(
            q,
            far.port,
            &Sent {
                pieces: vec![(0, said.into_bytes()), (300, Vec::new())],
                half_close: true,
                read_for: Duration::from_secs(3),
            },
        );
        let reached = far.take();
        assert_eq!(
            (shown(&back.bytes), back.end.as_str()),
            (String::new(), "closed"),
            "{name}"
        );
        assert!(
            reached.len() == 1 && has(&reached[0], first) && !has(&reached[0], more),
            "{name}: {:?}",
            reached.iter().map(|b| shown(b)).collect::<Vec<_>>()
        );
    }
    // (a 101 to a request that asked for none: the proxy said `Connection: close`; no answer to pass on)
    let back = played(
        q,
        far.port,
        &req("GET /s/ws HTTP/1.1\nHost: 127.0.0.1:{q}\nCookie: deck=good\nUpgrade: websocket\n\n"),
    );
    let reached = far.take();
    assert!(
        back.bytes.starts_with(b"HTTP/1.0 502 Bad Gateway\r\n")
            && back.bytes.ends_with(no_answer()),
        "{}",
        shown(&back.bytes)
    );
    assert!(
        reached.len() == 1
            && has(&reached[0], b"\r\nConnection: close\r\n")
            && !has(&reached[0], b"Upgrade"),
        "{:?}",
        reached.iter().map(|b| shown(b)).collect::<Vec<_>>()
    );
}

#[test]
fn a_request_head_with_a_line_that_is_no_header_is_refused_at_once() {
    // (a long time to say a request in: a refusal that waited it out would be seen)
    let (far, through, _tmp) = rust_alone("head", 5.0);
    let q = through.addr.port();
    for (name, said) in [
        (
            "no colon",
            &b"GET /s/plain HTTP/1.1\r\nHost: 127.0.0.1:{q}\r\nno colon here\r\nCookie: deck=good\r\n\r\n"[..],
        ),
        (
            "a space before the colon",
            b"GET /s/plain HTTP/1.1\r\nHost: 127.0.0.1:{q}\r\nCookie : deck=good\r\nCookie: deck=good\r\n\r\n",
        ),
        (
            "a bare CR inside a line",
            b"POST /s/plain HTTP/1.1\r\nHost: 127.0.0.1:{q}\r\nCookie: deck=good\r\nX-A: a\rContent-Length: 5\r\n\r\nhello",
        ),
        (
            "a bare CR inside the Host line",
            b"GET /s/plain HTTP/1.1\r\nHost: evil.example\rHost: 127.0.0.1:{q}\r\nCookie: deck=good\r\n\r\n",
        ),
        (
            "lines that end in CR CR LF",
            b"GET /s/plain HTTP/1.1\r\r\nHost: 127.0.0.1:{q}\r\r\nCookie: deck=good\r\r\n\r\r\n",
        ),
        (
            "a line that is no header, by bare LF",
            b"GET /s/plain HTTP/1.1\nHost: 127.0.0.1:{q}\n[x]\nCookie: deck=good\n\n",
        ),
    ] {
        let began = std::time::Instant::now();
        let back = played(q, far.port, &raw(said));
        assert!(
            back.bytes.starts_with(b"HTTP/1.0 400 Bad header line\r\n")
                && has(&back.bytes, b"<p>Message: Bad header line.</p>")
                && began.elapsed() < Duration::from_secs(2),
            "{name} ({:?}): {}",
            began.elapsed(),
            shown(&back.bytes)
        );
    }
    assert_eq!(far.take().len(), 0, "nothing reached the page");
    // (what the `email` package reads whole as it stands is passed on as before: a folded line, a header with no
    // name, an envelope's line)
    let back = played(
        q,
        far.port,
        &req(
            "GET /s/plain HTTP/1.1\nHost: 127.0.0.1:{q}\nX-A: one\n two\n: nameless\nFrom x\nCookie: deck=good\n\n",
        ),
    );
    assert!(
        back.bytes.starts_with(b"HTTP/1.1 200 OK\r\n"),
        "{}",
        shown(&back.bytes)
    );
    let reached = far.take();
    assert!(
        reached.len() == 1 && has(&reached[0], b"\r\nX-A: one two\r\n"),
        "{:?}",
        reached.iter().map(|b| shown(b)).collect::<Vec<_>>()
    );
}

#[test]
fn a_content_length_that_is_no_number_to_int_is_refused() {
    let (far, through, _tmp) = rust_alone("length", 1.0);
    let q = through.addr.port();
    for c in [0x1c_u8, 0x1d, 0x1e, 0x1f] {
        for value in [vec![c, b'3'], vec![b'3', c]] {
            let mut said =
                b"POST /s/plain HTTP/1.1\r\nHost: 127.0.0.1:{q}\r\nCookie: deck=good\r\nContent-Length: "
                    .to_vec();
            said.extend_from_slice(&value);
            said.extend_from_slice(b"\r\n\r\nabc");
            let back = played(q, far.port, &raw(&said));
            assert!(
                back.bytes.starts_with(b"HTTP/1.0 400 Bad Request\r\n")
                    && back.bytes.ends_with(b"\r\n\r\nbad request"),
                "{}: {}",
                shown(&value),
                shown(&back.bytes)
            );
        }
    }
    assert_eq!(far.take().len(), 0, "nothing reached the page");
}

#[test]
fn only_a_request_of_http_1_is_passed_on_and_every_refusal_has_a_status_line() {
    let (far, through, _tmp) = rust_alone("version", 1.0);
    let q = through.addr.port();
    let me = "Host: 127.0.0.1:{q}\r\nCookie: deck=good\r\n";
    // (what is said is read as Latin-1, a character a byte; the message is said back in the status line as such,
    // and in the page as UTF-8, as the Python's `send_error` writes them)
    let latin = |b: &[u8]| b.iter().map(|&c| c as char).collect::<String>();
    let syntax = |line: &str| {
        format!(
            "Bad request syntax ({})",
            py::repr_str(&latin(line.as_bytes()))
        )
    };
    let version = |v: &str| {
        format!(
            "Bad request version ({})",
            py::repr_str(&latin(v.as_bytes()))
        )
    };
    for (said, status, message) in [
        // (two words, HTTP/0.9: with headers, without, and not a GET)
        (
            format!("GET /s/plain\r\n{me}\r\n"),
            "400 Bad Request",
            syntax("GET /s/plain"),
        ),
        (
            "GET /s/plain\r\n\r\n".into(),
            "400 Bad Request",
            syntax("GET /s/plain"),
        ),
        (
            "POST /s/plain\r\n\r\n".into(),
            "400 Bad Request",
            syntax("POST /s/plain"),
        ),
        // (a version that is not HTTP's two numbers, or is below 1.0)
        (
            format!("GET /s/plain HTTP/-1.5\r\n{me}\r\n"),
            "400 Bad Request",
            version("HTTP/-1.5"),
        ),
        (
            format!("GET /s/plain HTTP/\u{ff11}.\u{ff11}\r\n{me}\r\n"),
            "400 Bad Request",
            version("HTTP/\u{ff11}.\u{ff11}"),
        ),
        (
            format!("GET /s/plain HTTP/1_0.1\r\n{me}\r\n"),
            "400 Bad Request",
            version("HTTP/1_0.1"),
        ),
        (
            format!("GET /s/plain HTTP/0.9\r\n{me}\r\n"),
            "400 Bad Request",
            version("HTTP/0.9"),
        ),
        (
            format!("GET /s/plain HTTP/+1.1\r\n{me}\r\n"),
            "400 Bad Request",
            version("HTTP/+1.1"),
        ),
        (
            "GET /s/plain HTTX/1.1\r\n\r\n".into(),
            "400 Bad Request",
            version("HTTX/1.1"),
        ),
        (
            "GET /s/plain HTTP/1.x\r\n\r\n".into(),
            "400 Bad Request",
            version("HTTP/1.x"),
        ),
        (
            "GET /s/plain HTTP/2.0\r\n\r\n".into(),
            "505 HTTP Version Not Supported",
            "Invalid HTTP version (2.0)".into(),
        ),
        ("GET\r\n\r\n".into(), "400 Bad Request", syntax("GET")),
    ] {
        let back = played(q, far.port, &raw(said.as_bytes()));
        let text = latin(&back.bytes);
        let (code, phrase) = status.split_once(' ').unwrap();
        let explain = if code == "505" {
            "Cannot fulfill request"
        } else {
            "Bad request syntax or unsupported method"
        };
        assert!(
            text.starts_with(&format!("HTTP/1.0 {code} {message}\r\nServer: "))
                && text.contains(&format!(
                    "<p>Message: {}.</p>",
                    latin(
                        message
                            .replace('&', "&amp;")
                            .replace('<', "&lt;")
                            .replace('>', "&gt;")
                            .as_bytes()
                    )
                ))
                && text.contains(&format!(
                    "<p>Error code explanation: {phrase} - {explain}.</p>"
                ))
                && !text.contains("HTTPStatus"),
            "{said:?}: {}",
            shown(&back.bytes)
        );
    }
    assert_eq!(far.take().len(), 0, "nothing reached the page");
    // (HTTP/1.0 and 1.1 are passed on, as HTTP/1.1)
    for v in ["HTTP/1.0", "HTTP/1.1", "HTTP/01.01"] {
        let back = played(
            q,
            far.port,
            &raw(format!("GET /s/plain {v}\r\n{me}\r\n").as_bytes()),
        );
        assert!(
            back.bytes.starts_with(b"HTTP/1.1 200 OK\r\n"),
            "{v}: {}",
            shown(&back.bytes)
        );
    }
    let reached = far.take();
    assert!(
        reached.len() == 3
            && reached
                .iter()
                .all(|b| b.starts_with(b"GET /s/plain HTTP/1.1\r\n")),
        "{:?}",
        reached.iter().map(|b| shown(b)).collect::<Vec<_>>()
    );
}

#[test]
fn the_answer_arrives_whole_when_more_is_said_after_the_request() {
    // (the page answers and closes at once; the browser has said more after its request. Closed with those bytes
    // unread, the connection was reset, and the reset could come before the answer was read: 28 times in 30 on this
    // machine. What it still says is read and let go of before the proxy closes)
    let (far, through, _tmp) = rust_alone("more", 1.0);
    let q = through.addr.port();
    let send = Sent {
        pieces: vec![
            (0, b"POST /s/plain HTTP/1.1\r\nHost: 127.0.0.1:{q}\r\nCookie: deck=good\r\nContent-Length: 3\r\n\r\nabc".to_vec()),
            (60, b"GET /smuggled HTTP/1.1\r\nHost: x\r\n\r\n".to_vec()),
        ],
        half_close: false,
        read_for: Duration::from_secs(3),
    };
    let mut ends = Vec::new();
    for _ in 0..20 {
        let back = played(q, far.port, &send);
        let whole = back.bytes.starts_with(b"HTTP/1.1 200 OK\r\n")
            && back.bytes.ends_with(b"\r\n\r\nhello");
        ends.push(format!(
            "{} bytes, {}{}",
            back.bytes.len(),
            back.end,
            if whole { "" } else { ", not whole" }
        ));
        far.take();
    }
    assert!(ends.iter().all(|e| e.ends_with(", closed")), "{ends:?}");
    // (nothing of what was said after the request reached the page)
    let back = played(q, far.port, &send);
    let reached = far.take();
    assert!(back.end == "closed" && reached.len() == 1 && !has(&reached[0], b"smuggled"));
}

#[test]
fn what_is_said_after_the_request_is_taken_up_to_its_limit_and_no_further() {
    // (the reading before the connection is closed asked for a whole piece of 16 KiB each time, and could take as much
    // as a piece past `LINGER_MOST`. A browser that says one byte more than it after its request: that byte is left
    // unread, and the connection closed with it unread is reset; of exactly as many, every byte is taken, and the
    // connection is closed. A first piece is taken alone, so that the rest comes in pieces that do not end at the limit)
    let most = sturnus_deck::pages::through::LINGER_MOST;
    let (far, through, _tmp) = rust_alone("most", 1.0);
    let q = through.addr.port();
    let ended = |more: usize| -> (bool, bool) {
        use std::io::{Read, Write};
        let mut c = std::net::TcpStream::connect(("127.0.0.1", q)).unwrap();
        c.set_read_timeout(Some(Duration::from_secs(4))).unwrap();
        let head =
            format!("GET /s/plain HTTP/1.1\r\nHost: 127.0.0.1:{q}\r\nCookie: deck=good\r\n\r\n");
        for (pause, piece) in [
            (0, head.into_bytes()),
            (400, vec![b'x'; 1000]),
            (400, vec![b'x'; more - 1000]),
        ] {
            std::thread::sleep(Duration::from_millis(pause));
            c.write_all(&piece).unwrap();
        }
        // (time for the proxy to take it and close)
        std::thread::sleep(Duration::from_millis(300));
        let (mut bytes, mut buf) = (Vec::new(), [0u8; 65536]);
        let mut reset = loop {
            match c.read(&mut buf) {
                Ok(0) => break false,
                Ok(n) => bytes.extend_from_slice(&buf[..n]),
                Err(e) => break e.kind() == std::io::ErrorKind::ConnectionReset,
            }
        };
        // (a reset met after the end was read is the socket's error still: Linux reads the end first)
        reset |= matches!(c.take_error(), Ok(Some(e)) if e.kind() == std::io::ErrorKind::ConnectionReset);
        (bytes.ends_with(b"\r\n\r\nhello"), reset)
    };
    assert_eq!(ended(most), (true, false), "all of it taken: closed");
    assert!(ended(most + 1).1, "one byte left unread: reset");
    far.take();
}

#[test]
fn the_proxy_s_own_answers_name_sturnus_and_its_version() {
    assert_eq!(
        sturnus_deck::pages::through::SERVER,
        format!("Sturnus/{}", sturnus_deck::VERSION)
    );
    let (far, through, _tmp) = rust_alone("server", 1.0);
    let q = through.addr.port();
    let back = played(
        q,
        far.port,
        &req("GET /s/plain HTTP/1.1\nHost: 127.0.0.1:{q}\n\n"),
    );
    assert!(
        back.bytes.starts_with(
            format!(
                "HTTP/1.0 401 Unauthorized\r\nServer: Sturnus/{}\r\nDate: ",
                sturnus_deck::VERSION
            )
            .as_bytes()
        ),
        "{}",
        shown(&back.bytes)
    );
}

#[test]
fn the_probe_asks_an_ipv6_address_with_no_port_at_its_scheme_s_usual_port() {
    let port_of = Arc::new(std::sync::Mutex::new(0));
    let far = Far::start(probe_script(port_of.clone()), Duration::from_millis(30));
    *port_of.lock().unwrap() = far.port;
    let r = resolve();
    // (the Python asked it at host `:` port 1, by a name that is none: every such page was down by `gaierror`. Asked
    // at [::1]:80 now: where nothing listens there it is down because nothing answers)
    for url in [
        "http://[::1]/".to_string(),
        "https://[::1]/".to_string(),
        format!("http://127.0.0.1:{}/to-ipv6", far.port),
    ] {
        let got = pages::web_probe_in(
            &json!(url),
            &json!("http://127.0.0.1:7788"),
            true,
            &[],
            &r,
            5.0,
        );
        assert!(
            got.get("msg") != Some(&json!("gaierror")) && got["why"] != json!("address"),
            "{url}: {got:?}"
        );
    }
}

#[test]
fn an_address_or_an_origin_urlsplit_refuses_is_no_address_to_the_probe() {
    let port_of = Arc::new(std::sync::Mutex::new(0));
    let far = Far::start(probe_script(port_of.clone()), Duration::from_millis(30));
    *port_of.lock().unwrap() = far.port;
    let at = format!("http://127.0.0.1:{}", far.port);
    let r = resolve();
    let probe = |url: &str, origin: &str| {
        Value::Object(pages::web_probe_in(
            &json!(url),
            &json!(origin),
            true,
            &[],
            &r,
            5.0,
        ))
    };
    let address = json!({"ok": false, "why": "address"});
    // (an address the WEB pattern takes and urlsplit refuses; a redirect to one)
    assert_eq!(probe("http://[::1", "http://127.0.0.1:7788"), address);
    assert_eq!(
        probe(&format!("{at}/badloc"), "http://127.0.0.1:7788"),
        address
    );
    far.take();
    // (an origin urlsplit refuses: the same answer whatever the page says of who may frame it, and nothing asked of
    // the page on its strength. A page that names who may frame it would match its sources against that origin, a
    // page that says SAMEORIGIN would compare it with its own, and one that says nothing lets any origin in: none of
    // them can be judged against what is no origin. The Python failed the first (`down`, `ValueError`) and passed the
    // last)
    let csp = |v: &str| format!("{at}/csp/{}", py::url_quote(v, ""));
    for url in [
        csp("frame-ancestors 'none'"),
        csp("frame-ancestors *"),
        csp("default-src 'self'"),
        format!("{at}/xfo/sameorigin"),
        format!("{at}/plain"),
    ] {
        for origin in ["http://[::1", "https://[a", "http://a]b"] {
            assert_eq!(probe(&url, origin), address, "{url} {origin}");
        }
    }
    assert_eq!(far.take().len(), 0, "nothing was asked of the page");
    // (an origin urlsplit takes is judged as before)
    assert_eq!(
        probe(&format!("{at}/plain"), "http://127.0.0.1:7788"),
        json!({"ok": true, "why": "", "status": 200})
    );
}
