//! The fetches of §5: only a public address is called (every kind that must be refused, a name that resolves to one,
//! a redirect to one), the address resolved is the one connected to, redirects judged again and five at most, the
//! bounds of a page and of a picture, SVG and HTML refused as pictures, a page's own facts read as bounded text, no
//! cookie kept; the picture route's headers; pictures of old issues let go. The resolver is the test's, and the only
//! address let through that is not public is the test's own stand-in on 127.0.0.1.

mod w;

use std::net::{IpAddr, Ipv4Addr};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::json;
use sturnus_news::fetch::{self, Fail, Pages};
use w::{Reply, Stand, W};

/// A PNG of one pixel, as its bytes begin; and a JPEG's and a GIF's and a WebP's first bytes.
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR\x00\x00\x00\x01\x00\x00\x00\x01\x08\x06\x00\x00\x00\x1f\x15\xc4\x89";
const JPEG: &[u8] = b"\xff\xd8\xff\xe0\x00\x10JFIF\x00";
const GIF: &[u8] = b"GIF89a\x01\x00\x01\x00";
const WEBP: &[u8] = b"RIFF\x24\x00\x00\x00WEBPVP8 ";

/// Pages with the test's resolver (NAMES: each name and what it resolves to; any other: not found) and the stand-in
/// let through; every name asked of the resolver is kept in ASKED.
fn pages(stand: &Stand, names: &[(&str, &[IpAddr])], asked: Arc<Mutex<Vec<String>>>) -> Pages {
    let names: Vec<(String, Vec<IpAddr>)> = names
        .iter()
        .map(|(n, ips)| (n.to_string(), ips.to_vec()))
        .collect();
    Pages {
        resolve: Arc::new(move |host, _port, _wait| {
            asked.lock().unwrap().push(host.to_string());
            names
                .iter()
                .find(|(n, _)| n == host)
                .map(|(_, ips)| ips.clone())
                .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "no such host"))
        }),
        door: Some(stand.addr()),
        wait: Duration::from_secs(5),
    }
}

const LOOP: IpAddr = IpAddr::V4(Ipv4Addr::new(127, 0, 0, 1));

#[test]
fn only_a_public_address_is_public() {
    for not in [
        "0.0.0.0",
        "0.1.2.3",
        "10.1.2.3",
        "100.64.0.1",
        "100.127.255.254",
        "127.0.0.1",
        "127.9.9.9",
        "169.254.1.1",
        "172.16.0.1",
        "172.31.255.255",
        "192.0.0.8",
        "192.0.2.1",
        "192.168.1.1",
        "198.18.0.1",
        "198.51.100.7",
        "203.0.113.9",
        "224.0.0.1",
        "239.1.1.1",
        "240.0.0.1",
        "255.255.255.255",
        "::",
        "::1",
        "fe80::1",
        "fc00::1",
        "fd7a:115c:a1e0::1",
        "fec0::1",
        "ff02::1",
        "::ffff:127.0.0.1",
        "::ffff:10.0.0.1",
        "::ffff:192.168.0.1",
        "::127.0.0.1",
        "2002:7f00:1::1",
        "2002:c0a8:101::1",
        "64:ff9b::a00:1",
        "64:ff9b::7f00:1",
        "2001:db8::1",
        "2001::1",
        "100::1",
    ] {
        let ip: IpAddr = not.parse().unwrap();
        assert!(!fetch::public(ip), "{not} is not public");
    }
    for ok in [
        "1.1.1.1",
        "8.8.4.4",
        "93.184.216.34",
        "100.63.255.255",
        "100.128.0.1",
        "172.15.0.1",
        "172.32.0.1",
        "192.169.0.1",
        "2606:4700::1111",
        "2a00:1450::1",
        "::ffff:8.8.8.8",
        "2002:808:808::1",
        "64:ff9b::808:808",
    ] {
        let ip: IpAddr = ok.parse().unwrap();
        assert!(fetch::public(ip), "{ok} is public");
    }
}

#[test]
fn what_is_no_public_address_is_never_called() {
    let _w = W::new();
    let stand = Stand::new();
    stand.on("/a", Reply::ok("text/html", "<title>ok</title>"));
    let asked: Arc<Mutex<Vec<String>>> = Arc::default();
    let inner: &[IpAddr] = &["10.0.0.5".parse().unwrap()];
    let mixed: &[IpAddr] = &[
        "93.184.216.34".parse().unwrap(),
        "192.168.1.9".parse().unwrap(),
    ];
    let mapped: &[IpAddr] = &["::ffff:127.0.0.1".parse().unwrap()];
    let p = pages(
        &stand,
        &[
            ("inner.example", inner),
            ("mixed.example", mixed),
            ("mapped.example", mapped),
            ("page.example", &[LOOP]),
        ],
        asked.clone(),
    );
    let port = stand.port;
    for url in [
        format!("http://inner.example:{port}/a"),
        format!("http://mixed.example:{port}/a"),
        format!("http://mapped.example:{port}/a"),
        // (the stand-in's own address at another port: not the door)
        "http://127.0.0.1:1/a".to_string(),
        "http://[::1]:1/a".to_string(),
        "http://10.0.0.1/a".to_string(),
        "http://169.254.169.254/latest/meta-data".to_string(),
        "http://100.100.100.100/a".to_string(),
        "http://[fd7a:115c:a1e0::1]/a".to_string(),
        "http://[::ffff:7f00:1]/a".to_string(),
    ] {
        assert!(
            matches!(p.page(&url), Err(Fail::Refused(_))),
            "{url}: {:?}",
            p.page(&url)
        );
    }
    for url in [
        "file:///etc/passwd",
        "ftp://page.example/a",
        "https://user:pw@page.example/a",
        "http://page.example:99999/a",
        "http://%31%32%37.0.0.1/a",
        "http://pagé.example/a",
        "javascript:alert(1)",
    ] {
        assert!(matches!(p.page(url), Err(Fail::Refused(_))), "{url}");
    }
    assert!(stand.got().is_empty(), "nothing reached the stand-in");
    // (a name that does not resolve is gone; the door itself is let through)
    assert!(matches!(
        p.page(&format!("http://nowhere.example:{port}/a")),
        Err(Fail::Gone(_))
    ));
    let (at, f) = p.page(&format!("http://page.example:{port}/a")).unwrap();
    assert_eq!(at, format!("http://page.example:{port}/a"));
    assert_eq!(f.title, "ok");
    let got = stand.got();
    assert_eq!(got.len(), 1);
    // (the address connected to is the one resolved: the request names its host, and carries nothing of the person)
    assert_eq!(
        got[0].head("host"),
        Some(format!("page.example:{port}").as_str())
    );
    assert_eq!(got[0].head("user-agent"), Some(fetch::AGENT));
    assert_eq!(got[0].head("cookie"), None);
    assert!(asked.lock().unwrap().contains(&"page.example".to_string()));
}

#[test]
fn each_redirect_is_judged_again_and_five_at_most() {
    let _w = W::new();
    let stand = Stand::new();
    let port = stand.port;
    let asked: Arc<Mutex<Vec<String>>> = Arc::default();
    let inner: &[IpAddr] = &["192.168.0.2".parse().unwrap()];
    let p = pages(
        &stand,
        &[("page.example", &[LOOP]), ("inner.example", inner)],
        asked,
    );
    let base = format!("http://page.example:{port}");
    stand.on(
        "/to-inner",
        Reply::to(302, &format!("http://inner.example:{port}/x")),
    );
    stand.on("/to-loop", Reply::to(301, "http://127.0.0.1:1/x"));
    stand.on("/to-meta", Reply::to(307, "http://169.254.169.254/x"));
    for path in ["/to-inner", "/to-loop", "/to-meta"] {
        assert!(
            matches!(p.page(&format!("{base}{path}")), Err(Fail::Refused(_))),
            "{path}"
        );
    }
    // (followed within what is let through, relative or whole; a sixth is too many)
    stand.on("/r1", Reply::to(302, "/r2"));
    stand.on("/r2", Reply::to(302, &format!("{base}/end")));
    stand.on(
        "/end",
        Reply::ok("text/html", "<meta property=og:title content='The end'>"),
    );
    let (at, f) = p.page(&format!("{base}/r1")).unwrap();
    assert_eq!(
        (at.as_str(), f.title.as_str()),
        (format!("{base}/end").as_str(), "The end")
    );
    for i in 0..7 {
        stand.on(&format!("/h{i}"), Reply::to(302, &format!("/h{}", i + 1)));
    }
    stand.on("/h7", Reply::ok("text/html", "<title>far</title>"));
    assert!(
        matches!(p.page(&format!("{base}/h1")), Err(Fail::Other(w)) if w.contains("more than 5"))
    );
    stand.on("/h5", Reply::ok("text/html", "<title>five</title>"));
    assert_eq!(p.page(&format!("{base}/h0")).unwrap().1.title, "five");
}

#[test]
fn a_page_is_gone_kept_unchecked_or_read_within_bounds() {
    let _w = W::new();
    let stand = Stand::new();
    let port = stand.port;
    let p = pages(&stand, &[("page.example", &[LOOP])], Arc::default());
    let base = format!("http://page.example:{port}");
    stand.on("/404", Reply::status(404));
    stand.on("/410", Reply::status(410));
    stand.on("/403", Reply::status(403));
    stand.on("/500", Reply::status(500));
    assert!(matches!(p.page(&format!("{base}/404")), Err(Fail::Gone(_))));
    assert!(matches!(p.page(&format!("{base}/410")), Err(Fail::Gone(_))));
    assert!(matches!(p.page(&format!("{base}/403")), Err(Fail::Other(w)) if w.contains("403")));
    assert!(matches!(
        p.page(&format!("{base}/500")),
        Err(Fail::Other(_))
    ));
    // (a page's own facts, as text, bounded; its picture made whole; what is past the head not read)
    let head = format!(
        "<html><head><title>Plain &amp; title</title>\
         <meta property=\"og:title\" content=\"The &lt;b&gt;real&lt;/b&gt; title {}\">\
         <meta name=description content='Desc\nof it'>\
         <META PROPERTY=\"og:image\" CONTENT=\"/img/one.png\">\
         <meta property=\"og:site_name\" content=\"Example News\">\
         <meta property=\"article:published_time\" content=\"2026-03-09T08:00:00Z\"></head>\
         <body><meta property=\"og:site_name\" content=\"not this\">",
        "x".repeat(400)
    );
    let mut big = head.clone().into_bytes();
    big.extend(std::iter::repeat_n(b'y', 2 << 20));
    stand.on("/big", Reply::ok("text/html", big));
    let (_, f) = p.page(&format!("{base}/big")).unwrap();
    assert!(
        f.title.starts_with("The <b>real</b> title xxx"),
        "{}",
        f.title
    );
    assert_eq!(f.title.chars().count(), fetch::TITLE_MOST);
    assert_eq!(f.description, "Desc of it");
    assert_eq!(f.image, format!("{base}/img/one.png"));
    assert_eq!(f.site, "Example News");
    assert_eq!(f.date, "2026-03-09T08:00:00Z");
    // (a picture that is no http(s) address is none)
    let f = fetch::facts(
        b"<meta property=og:image content='javascript:alert(1)'>",
        &base,
    );
    assert_eq!(f.image, "");
}

#[test]
fn a_picture_is_kept_only_when_it_is_one_of_four_kinds() {
    let _w = W::new();
    let stand = Stand::new();
    let port = stand.port;
    let p = pages(&stand, &[("img.example", &[LOOP])], Arc::default());
    let base = format!("http://img.example:{port}");
    for (path, bytes, kind) in [
        ("/p.png", PNG, "png"),
        ("/j.jpg", JPEG, "jpg"),
        ("/g.gif", GIF, "gif"),
        ("/w.webp", WEBP, "webp"),
    ] {
        stand.on(path, Reply::ok("application/octet-stream", bytes.to_vec()));
        let (k, b) = p.picture(&format!("{base}{path}")).unwrap();
        assert_eq!((k, b.as_slice()), (kind, bytes));
    }
    // (SVG and HTML are no pictures here, whatever the server calls them; nor is too much)
    stand.on(
        "/s.svg",
        Reply::ok(
            "image/png",
            "<svg xmlns='http://www.w3.org/2000/svg' onload='alert(1)'/>",
        ),
    );
    stand.on(
        "/h.png",
        Reply::ok("image/png", "<html><script>alert(1)</script>"),
    );
    for path in ["/s.svg", "/h.png"] {
        assert!(
            matches!(p.picture(&format!("{base}{path}")), Err(Fail::Refused(_))),
            "{path}"
        );
    }
    let mut huge = PNG.to_vec();
    huge.resize((3 << 20) + 1, 0);
    stand.on("/huge.png", Reply::ok("image/png", huge));
    assert!(
        matches!(p.picture(&format!("{base}/huge.png")), Err(Fail::Other(w)) if w.contains("more than"))
    );
    let mut full = PNG.to_vec();
    full.resize(3 << 20, 0);
    stand.on("/full.png", Reply::ok("image/png", full));
    assert!(p.picture(&format!("{base}/full.png")).is_ok());
}

#[test]
fn the_picture_route_gives_only_kept_pictures_with_their_type() {
    let w = W::new();
    let dir = fetch::img_dir(&w.dir.join("state/news"));
    let name = fetch::keep(&dir, "png", PNG).unwrap();
    assert!(fetch::a_picture_name(&name) && name.ends_with(".png"));
    assert_eq!(fetch::keep(&dir, "png", PNG).unwrap(), name);
    let a = fetch::picture_answer(&dir, &name);
    assert_eq!(a.status, 200);
    assert_eq!(a.body, PNG);
    assert_eq!(
        a.headers,
        [
            ("Content-Type", "image/png"),
            ("Content-Length", &PNG.len().to_string()),
            ("Cache-Control", "private, max-age=31536000, immutable"),
            ("X-Content-Type-Options", "nosniff"),
            ("Content-Security-Policy", "default-src 'none'; sandbox"),
            ("Cross-Origin-Resource-Policy", "same-origin"),
        ]
        .map(|(k, v)| (k.to_string(), v.to_string()))
    );
    // (a name of another shape, a file whose bytes are not its kind, a link: none)
    let other = format!("{}.jpg", &name[..32]);
    std::fs::write(dir.join(&other), b"<html>").unwrap();
    let link = format!("{}.gif", "a".repeat(32));
    std::os::unix::fs::symlink(dir.join(&name), dir.join(&link)).unwrap();
    for bad in [
        other.as_str(),
        link.as_str(),
        "../x.png",
        "x.png",
        "",
        &format!("{}.svg", &name[..32]),
    ] {
        assert_eq!(fetch::picture_answer(&dir, bad).status, 404, "{bad}");
    }
    let mode =
        std::os::unix::fs::PermissionsExt::mode(&std::fs::metadata(&dir).unwrap().permissions());
    assert_eq!(mode & 0o077, 0);
}

#[test]
fn pictures_of_old_issues_are_let_go_and_the_items_stay() {
    let w = W::new();
    let n = w.news();
    let dir = fetch::img_dir(&n.state);
    let old = fetch::keep(&dir, "png", PNG).unwrap();
    let new = fetch::keep(&dir, "gif", GIF).unwrap();
    let stray = fetch::keep(&dir, "jpg", JPEG).unwrap();
    std::fs::write(dir.join("not-ours.txt"), "kept").unwrap();
    // (a picture just kept is left alone, named or not: these are from earlier)
    for name in [&old, &new, &stray] {
        let f = std::fs::File::options()
            .write(true)
            .open(dir.join(name))
            .unwrap();
        f.set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(7200))
            .unwrap();
    }
    let now = w.now();
    w.book
        .tx(|c| {
            for (issue, begun, image) in [("i-old", now - 91.0 * 86400.0, &old), ("i-new", now - 89.0 * 86400.0, &new)] {
                c.execute(
                    "INSERT INTO nw_issues (id, letter, n, state, begun) VALUES (?, 'l-00000000', 1, 'done', ?)",
                    rusqlite::params![issue, begun],
                )?;
                c.execute(
                    "INSERT INTO nw_items (id, issue, letter, pos, topic, topic_name, title, summary, why, url, host, site, said_when, image, checked, at)
                     VALUES (?, ?, 'l-00000000', 0, 't', 't', 'T', '', '', 'https://n.example/', 'n.example', '', '', ?, 1, 0)",
                    rusqlite::params![format!("{issue}-x"), issue, image],
                )?;
            }
            Ok(())
        })
        .unwrap();
    assert_eq!(fetch::prune(&w.book, &dir, now).unwrap(), 2);
    assert!(!dir.join(&old).exists() && !dir.join(&stray).exists());
    assert!(dir.join(&new).exists() && dir.join("not-ours.txt").exists());
    let images: Vec<(String, String)> = w
        .book
        .read(|c| {
            let mut st = c.prepare("SELECT id, image FROM nw_items ORDER BY id")?;
            let r = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
            Ok(r.collect::<Result<_, _>>()?)
        })
        .unwrap();
    assert_eq!(
        images,
        vec![("i-new-x".into(), new), ("i-old-x".into(), String::new())]
    );
    let _ = json!(null);
}

#[test]
fn several_pages_are_fetched_in_their_order() {
    let _w = W::new();
    let stand = Stand::new();
    let port = stand.port;
    let p = pages(&stand, &[("page.example", &[LOOP])], Arc::default());
    let urls: Vec<String> = (0..9)
        .map(|i| {
            stand.on(
                &format!("/{i}"),
                Reply::ok("text/html", format!("<title>p{i}</title>")),
            );
            format!("http://page.example:{port}/{i}")
        })
        .collect();
    let steps = Mutex::new(vec![]);
    let got = p.pages(&urls, &|| false, &|n| steps.lock().unwrap().push(n));
    let titles: Vec<String> = got.into_iter().map(|g| g.unwrap().1.title).collect();
    assert_eq!(titles, (0..9).map(|i| format!("p{i}")).collect::<Vec<_>>());
    let mut s = steps.into_inner().unwrap();
    s.sort();
    assert_eq!(s, (1..=9).collect::<Vec<_>>());
    // (stopped before it begins: nothing fetched)
    let before = stand.got().len();
    let got = p.pages(&urls, &|| true, &|_| {});
    assert!(got.iter().all(|g| g.is_err()));
    assert_eq!(stand.got().len(), before);
}
