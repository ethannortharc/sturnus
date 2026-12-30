//! A matter's pages and files (`crates/deck/src/files/`): over a record, a mail home and folders of the test's own.
//! Nothing real is reached: no program but git is started (to make a repository in the test's folder), and the only
//! mail home is the test's (`AMAIL_HOME`).
//!
//! The matters' part is the real one (`p21::stand::Deck`: its record on roots of the test's folder, its action
//! `matter_act`), with this part taken late into it as the plugin does: the person's actions go through
//! `matter_act` as the page sends them.

mod p21;
mod page;

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use serde_json::{Value, json};
use sturnus_deck::api;
use sturnus_deck::files::connector::Call;
use sturnus_deck::files::drive::{Nothing, Outside};
use sturnus_deck::files::routes::{Give, Place};
use sturnus_deck::files::{Limits, MatterFiles, No, kept_all};
use sturnus_deck::web::{Answer, Reply, Req};

use p21::serial;
use p21::stand::{Deck, obj};

const NOW: f64 = 1_765_000_000.0;

/// What may never come out in an answer: the words of a file outside the matter's folder.
const SECRET: &str = "SECRET-OUTSIDE-THE-FOLDER-7f3a";

/// The world of one test: the matters' part over a record of its own, this part beside it (taken late, as its plugin
/// is), the deck's clock the test sets, and the mail home and HOME pointed into the test's folder.
struct W {
    d: Deck,
    f: MatterFiles,
    clock: Arc<Mutex<f64>>,
    _env: p21::EnvGuard,
    _temp: Temp,
    _one: MutexGuard<'static, ()>,
}

/// What the matters' record takes for a temporary folder, put back when a test ends. (A checkout under `/tmp` has
/// the tests' repositories under it: here they are where the person's projects are.)
struct Temp;
impl Temp {
    fn none() -> Temp {
        sturnus_matters::set_temp(&[]);
        Temp
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        sturnus_matters::set_temp(&[
            "/tmp/",
            "/private/tmp/",
            "/private/var/",
            "/var/folders/",
            "/var/tmp/",
        ]);
    }
}

fn made(d: &Deck, clock: &Arc<Mutex<f64>>, limits: Limits) -> MatterFiles {
    let c = clock.clone();
    let f = MatterFiles::new(
        d.book.clone(),
        d.d.clone(),
        d.kept.clone(),
        Arc::new(move || *c.lock().unwrap()),
        limits,
    )
    .unwrap();
    d.d.files
        .set(Some(Arc::new(f.clone()) as Arc<dyn api::Files>));
    f
}

fn world_with(tag: &str, limits: Limits) -> W {
    let one = serial();
    let d = Deck::new(tag, json!({}));
    let mut env = p21::EnvGuard::new();
    env.set("AMAIL_HOME", d.at("mail"));
    env.set("HOME", d.at("home"));
    std::fs::create_dir_all(d.at("home")).unwrap();
    let clock = Arc::new(Mutex::new(NOW));
    let f = made(&d, &clock, limits);
    W {
        d,
        f,
        clock,
        _env: env,
        _temp: Temp::none(),
        _one: one,
    }
}

fn world(tag: &str) -> W {
    world_with(tag, Limits::default())
}

/// The folders a test shuts, opened again when it ends whatever happens.
struct Shut;
impl Shut {
    fn these(dirs: &[&Path]) -> Shut {
        sturnus_base::paths::shut(
            &dirs
                .iter()
                .map(|d| d.to_string_lossy().into_owned())
                .collect::<Vec<_>>(),
        );
        Shut
    }
}
impl Drop for Shut {
    fn drop(&mut self) {
        sturnus_base::paths::shut(&[]);
    }
}

fn q(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

impl W {
    fn at(&self, t: f64) {
        *self.clock.lock().unwrap() = t;
    }

    fn list(&self, id: &str) -> Value {
        self.f.list(id).unwrap().unwrap()
    }

    fn ids(&self, id: &str) -> Vec<String> {
        self.list(id)["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| x["id"].as_str().unwrap().to_string())
            .collect()
    }

    fn item(&self, id: &str, item: &str) -> Value {
        self.list(id)["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|x| x["id"] == item)
            .cloned()
            .unwrap_or(Value::Null)
    }

    /// The person puts a file there, as the page sends it.
    fn put(&self, id: &str, name: &str, bytes: &[u8]) -> Value {
        let mut req = Req::new(
            "POST",
            &format!("/api/file?id={}&name={}", q(id), q(name)),
            "127.0.0.1",
            &[],
        );
        req.body = bytes.to_vec();
        let a = self.f.upload(&req);
        assert_eq!(a.status, 200);
        serde_json::from_slice(&a.body).unwrap()
    }

    /// A file's bytes, as the page asks for them.
    fn get(&self, id: &str, item: &str) -> Answer {
        let req = Req::new(
            "GET",
            &format!("/api/file?id={}&item={}", q(id), q(item)),
            "127.0.0.1",
            &[],
        );
        self.f.read_answer(&req)
    }

    /// An action the page sends (`POST /api/matter`), through the matters' own `matter_act`: whether it was done,
    /// and what it said (a refusal's line as `msg`).
    fn act(&self, b: Value) -> (bool, Value) {
        match self.d.d.matter_act(&obj(b)).unwrap() {
            (ok, Reply::Data(d)) => (ok, Value::Object(d)),
            (ok, Reply::Msg(m)) => (ok, json!({"msg": m})),
        }
    }

    /// The copies the part keeps, by their names.
    fn copies(&self) -> Vec<String> {
        let mut l: Vec<String> = std::fs::read_dir(self.d.dir.join("files"))
            .map(|rd| {
                rd.flatten()
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default();
        l.sort();
        l
    }

    /// A repository with a matter (its folder holds FILES).
    fn repo(&self, name: &str, files: &[(&str, &str)]) -> (String, String) {
        let repo = self.d.repo(name, files);
        let mid = self.d.repo_matter(&repo, name);
        (repo, mid)
    }

    /// A page of a matter, as a session (BY) or the person ("") gives one.
    fn page(&self, mid: &str, url: &str, name: &str, by: &str, at: f64) {
        assert!(
            self.d
                .m
                .product_set(mid, &json!(url), &json!(name), None, by, Some(at), false)
                .unwrap()
        );
    }
}

fn header<'a>(a: &'a Answer, k: &str) -> Option<&'a str> {
    a.header(k)
}

fn body(a: &Answer) -> Value {
    serde_json::from_slice(&a.body).unwrap_or(Value::Null)
}

// ---------- the list ----------

#[test]
fn a_matter_s_pages_and_files_come_in_one_answer_pinned_first_then_the_newest() {
    let w = world("list");
    let (_repo, a) = w.repo("proj", &[("README.md", "# proj\n")]);
    w.page(
        &a,
        "http://127.0.0.1:8790/",
        "控制台",
        "quelea-12",
        NOW - 300.0,
    );
    w.at(NOW - 200.0);
    let weekly = w.put(&a, "weekly.md", b"# the week\n");
    assert_eq!(weekly["ok"], true, "{weekly}");
    let fid = weekly["item"]["id"].as_str().unwrap().to_string();
    w.page(&a, "http://127.0.0.1:3000/", "admin", "", NOW - 100.0);
    w.at(NOW - 50.0);
    let pid = w.put(&a, "chart.png", b"\x89PNG\r\n\x1a\n")["item"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    // (a file of the folder, listed in place)
    w.at(NOW);
    let (ok, r) = w.act(json!({"do": "file_ref", "id": a, "path": "README.md", "name": ""}));
    assert!(ok, "{r}");
    let rid = r["item"]["id"].as_str().unwrap().to_string();

    let v = w.list(&a);
    assert_eq!(
        (&v["ok"], &v["id"], &v["title"], &v["folder"]),
        (&json!(true), &json!(a), &json!("proj"), &json!(true))
    );
    // (the copies weigh 11 + 8 bytes; a file of the folder nothing)
    assert_eq!(
        v["room"],
        json!({"pages": 2, "pages_all": 2, "pages_most": 12, "files": 3, "files_most": 60, "bytes": 19})
    );
    assert_eq!(w.ids(&a), [rid.as_str(), &pid, "p:admin", &fid, "p:控制台"]);
    // (each item as the page is told it, whole)
    assert_eq!(
        w.item(&a, "p:控制台"),
        json!({"id": "p:控制台", "kind": "page", "name": "控制台", "note": "", "url": "http://127.0.0.1:8790/",
               "ask": false, "made": NOW - 300.0, "at": NOW - 300.0, "by": "quelea-12", "pin": false})
    );
    assert_eq!(w.item(&a, "p:admin")["by"], "you");
    let versioned = |item: &str| {
        let mut x = w.item(&a, item);
        let version = x.as_object_mut().unwrap().remove("version").unwrap();
        assert!(version.as_str().is_some_and(|v| !v.is_empty()), "{version}");
        x
    };
    assert_eq!(
        versioned(&fid),
        json!({"id": fid, "kind": "file", "name": "weekly", "note": "", "file": "weekly.md", "type": "text",
               "size": 11, "where": "kept", "path": "", "made": NOW - 200.0, "at": NOW - 200.0, "by": "you",
               "pin": false, "drive": {"forms": []}})
    );
    // (a file of the folder: whether it is there, and when it last changed, asked at this moment)
    let mut of_folder = versioned(&rid);
    let changed = of_folder
        .as_object_mut()
        .unwrap()
        .remove("changed")
        .and_then(|t| t.as_f64())
        .unwrap();
    assert!(changed > NOW - 86_400.0 * 3650.0, "{changed}");
    assert_eq!(
        of_folder,
        json!({"id": rid, "kind": "file", "name": "README", "note": "", "file": "README.md", "type": "text",
               "size": 7, "where": "folder", "path": "README.md", "made": NOW, "at": NOW, "by": "you",
               "pin": false, "there": true, "drive": {"forms": []}})
    );
    // (pinned: first, whatever its age; a page's pin and its line are kept beside it, not in its own table)
    let (ok, r) = w.act(json!({"do": "file_pin", "id": a, "item": "p:控制台", "on": true}));
    assert!(ok && r["item"]["pin"] == true, "{r}");
    let (ok, _) = w.act(json!({"do": "file_name", "id": a, "item": "p:控制台", "name": "控制台", "note": "看队伍在做什么"}));
    assert!(ok);
    let (ok, _) = w.act(json!({"do": "file_pin", "id": a, "item": fid, "on": true}));
    assert!(ok);
    assert_eq!(w.ids(&a), [&fid, "p:控制台", rid.as_str(), &pid, "p:admin"]);
    assert_eq!(w.item(&a, "p:控制台")["note"], "看队伍在做什么");
    let cols: Vec<String> = w
        .d
        .book
        .read(|c| {
            let mut st = c.prepare("SELECT name FROM pragma_table_info('pages') ORDER BY cid")?;
            Ok(st
                .query_map([], |r| r.get::<_, String>(0))?
                .collect::<rusqlite::Result<Vec<_>>>()?)
        })
        .unwrap();
    assert_eq!(cols, ["matter", "name", "url", "made", "at", "by", "ask"]);
    // (a page renamed elsewhere, on the product page: its mark is left out and cleared)
    assert!(
        w.d.m
            .product_set(
                &a,
                &json!("http://127.0.0.1:8790/"),
                &json!("队伍"),
                Some(&json!("控制台")),
                "",
                Some(NOW),
                false
            )
            .unwrap()
    );
    let x = w.item(&a, "p:队伍");
    assert_eq!((&x["note"], &x["pin"]), (&json!(""), &json!(false)));
    let marks: i64 =
        w.d.book
            .read(|c| Ok(c.query_row("SELECT COUNT(*) FROM mf_marks", [], |r| r.get(0))?))
            .unwrap();
    assert_eq!(marks, 0);
}

#[test]
fn a_matter_merged_into_another_is_that_one_s_and_one_not_there_is_none() {
    let w = world("merged");
    let a = w.d.add("Alpha");
    let b = w.d.add("Beta");
    w.page(
        &b,
        "http://127.0.0.1:4000/",
        "beta page",
        "wk-1",
        NOW - 10.0,
    );
    let fb = w.put(&b, "notes.txt", b"from beta")["item"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let fa = w.put(&a, "plan.md", b"from alpha")["item"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(w.d.m.set(&b, None, None, Some(&a), None).unwrap());
    // (asked by the old id: the survivor's answer, which names the survivor)
    for id in [&a, &b] {
        let v = w.list(id);
        assert_eq!(
            (&v["id"], &v["title"], &v["folder"]),
            (&json!(a), &json!("Alpha"), &json!(false))
        );
        let mut ids = w.ids(id);
        ids.sort();
        let mut want = vec![fa.clone(), fb.clone(), "p:beta page".to_string()];
        want.sort();
        assert_eq!(ids, want);
    }
    // (what is given to the old id is the survivor's; its file read by either)
    let fc = w.put(&b, "more.txt", b"more")["item"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(w.list(&a)["room"]["files"], 3);
    assert_eq!(w.get(&a, &fb).body, b"from beta");
    assert_eq!(w.get(&b, &fc).body, b"more");
    // (no such matter, none named)
    assert!(w.f.list("m-none").unwrap().is_none());
    assert!(w.f.list("").unwrap().is_none());
    assert_eq!(w.get("m-none", &fa).status, 404);
    assert_eq!(
        w.put("m-none", "x.md", b"x"),
        json!({"ok": false, "msg": "没有这件事", "item": null})
    );
    let (ok, r) = w.act(json!({"do": "file_pin", "id": "m-none", "item": fa, "on": true}));
    assert_eq!((ok, &r["msg"]), (false, &json!("没有这件事")));
}

// ---------- reading ----------

#[test]
fn each_kind_is_sent_with_its_own_headers_and_nothing_as_a_type_that_runs() {
    let w = world("headers");
    let a = w.d.add("Kinds");
    let csp = "default-src 'none'; style-src 'unsafe-inline'; sandbox";
    let pdf_csp = "default-src 'none'; style-src 'unsafe-inline'";
    for (file, bytes, kind, sent, how) in [
        (
            "周报.md",
            &b"# week"[..],
            "text",
            "text/plain; charset=utf-8",
            "inline",
        ),
        (
            "t.csv",
            b"a,b\n1,2\n",
            "sheet",
            "text/plain; charset=utf-8",
            "attachment",
        ),
        (
            "t.tsv",
            b"a\tb\n",
            "sheet",
            "text/plain; charset=utf-8",
            "attachment",
        ),
        ("p.png", b"\x89PNG", "image", "image/png", "inline"),
        ("p.jpg", b"\xff\xd8\xff", "image", "image/jpeg", "inline"),
        ("p.gif", b"GIF89a", "image", "image/gif", "inline"),
        ("p.webp", b"RIFF", "image", "image/webp", "inline"),
        (
            "p.svg",
            b"<svg xmlns=\"http://www.w3.org/2000/svg\"><script>alert(1)</script></svg>",
            "image",
            "image/svg+xml",
            "inline",
        ),
        ("r.pdf", b"%PDF-1.4", "pdf", "application/pdf", "inline"),
        (
            "site.html",
            b"<html><script>alert(1)</script></html>",
            "html",
            "application/octet-stream",
            "attachment",
        ),
        (
            "page.xhtml",
            b"<html/>",
            "other",
            "application/octet-stream",
            "attachment",
        ),
        (
            "d.docx",
            b"PK",
            "doc",
            "application/octet-stream",
            "attachment",
        ),
        (
            "s.pptx",
            b"PK",
            "slides",
            "application/octet-stream",
            "attachment",
        ),
        (
            "x.xlsx",
            b"PK",
            "sheet",
            "application/octet-stream",
            "attachment",
        ),
        (
            "p.heic",
            b"ftyp",
            "other",
            "application/octet-stream",
            "attachment",
        ),
        // (source, a log, data: read as text and sent as plain text, a script among them)
        (
            "run.sh",
            b"#!/bin/sh",
            "text",
            "text/plain; charset=utf-8",
            "inline",
        ),
        (
            "app.js",
            b"alert(1)",
            "text",
            "text/plain; charset=utf-8",
            "inline",
        ),
        (
            "build.log",
            b"ok",
            "text",
            "text/plain; charset=utf-8",
            "inline",
        ),
        (
            "a.bin",
            b"\x00\x01",
            "other",
            "application/octet-stream",
            "attachment",
        ),
    ] {
        let r = w.put(&a, file, bytes);
        assert_eq!(
            (&r["ok"], &r["item"]["type"]),
            (&json!(true), &json!(kind)),
            "{file}: {r}"
        );
        let x = w.get(&a, r["item"]["id"].as_str().unwrap());
        assert_eq!(x.status, 200, "{file}");
        assert_eq!(x.body, bytes, "{file}");
        assert_eq!(
            x.headers,
            vec![
                ("Content-Type".to_string(), sent.to_string()),
                ("Content-Length".into(), bytes.len().to_string()),
                ("X-Content-Type-Options".into(), "nosniff".into()),
                (
                    "Content-Security-Policy".into(),
                    if kind == "pdf" { pdf_csp } else { csp }.into()
                ),
                (
                    "Content-Disposition".into(),
                    format!("{how}; filename=\"file\"; filename*=UTF-8''{}", q(file))
                ),
                ("Cache-Control".into(), "private, no-cache".into()),
            ],
            "{file}"
        );
        let ct = header(&x, "Content-Type").unwrap();
        assert!(
            !ct.contains("html") && !ct.contains("javascript") && !ct.contains("xml")
                || ct == "image/svg+xml"
        );
        if file.ends_with(".svg") {
            assert!(
                header(&x, "Content-Security-Policy")
                    .unwrap()
                    .ends_with("; sandbox")
            );
        }
    }
    // (an item's url: of a page of HTML only, and empty in this build)
    let v = w.list(&a);
    for x in v["items"].as_array().unwrap() {
        assert_eq!(x.get("url").is_some(), x["type"] == "html", "{x}");
        if x["type"] == "html" {
            assert_eq!(x["url"], "");
        }
    }
}

#[test]
fn a_name_with_a_quote_non_ascii_or_a_slash_reaches_no_header_or_path_unescaped() {
    let w = world("names");
    let a = w.d.add("Names");
    // (a quote and words of another script: in the header percent-encoded, the plain name a word of the deck's)
    let r = w.put(&a, "a\"b; filename=evil.html 报告.md", b"x");
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(r["item"]["name"], "a\"b; filename=evil.html 报告");
    let x = w.get(&a, r["item"]["id"].as_str().unwrap());
    let cd = header(&x, "Content-Disposition").unwrap();
    assert_eq!(
        cd,
        "inline; filename=\"file\"; filename*=UTF-8''a%22b%3B%20filename%3Devil.html%20%E6%8A%A5%E5%91%8A.md"
    );
    assert!(!cd.contains('\n') && !cd.contains('\r') && cd.matches('"').count() == 2);
    // (a name with a line break, a slash, a NUL, too long: not kept, nothing written)
    for bad in [
        "a\nb.md",
        "a\rb.md",
        "../x.md",
        "dir/x.md",
        "a\0b.md",
        &"x".repeat(256),
    ] {
        let r = w.put(&a, bad, b"x");
        assert_eq!(
            r,
            json!({"ok": false, "msg": "这个文件名用不了：最多 255 个字节，不能有 / 和控制字符", "item": null}),
            "{bad:?}"
        );
    }
    // (no name given: `file`)
    let mut req = Req::new("POST", &format!("/api/file?id={}", q(&a)), "127.0.0.1", &[]);
    req.body = b"y".to_vec();
    let r = body(&w.f.upload(&req));
    assert_eq!(
        (&r["item"]["file"], &r["item"]["name"]),
        (&json!("file"), &json!("file"))
    );
    // (no name a person or a session gave is part of a path: the copies are named by their items' ids alone)
    let copies = w.copies();
    assert_eq!(copies.len(), 2);
    assert!(
        copies.iter().all(|c| sturnus_deck::files::is_item_id(c)),
        "{copies:?}"
    );
    let mode = std::fs::metadata(w.d.dir.join("files"))
        .unwrap()
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(mode, 0o700);
    for c in &copies {
        let m = std::fs::metadata(w.d.dir.join("files").join(c))
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(m, 0o600, "{c}");
    }
    // (an item's id is never a path: one that names something else is no item)
    for item in [
        "../sessions.db",
        "f-3fa9c2d1/../../sessions.db",
        "files",
        "p:x",
        "",
    ] {
        assert_eq!(w.get(&a, item).status, 404, "{item}");
    }
}

/// A file of the folder is read where it is, and only when every guard holds; nothing outside it is ever opened
/// where that can be seen (a file outside whose words would be recognised in the answer).
#[test]
fn a_file_of_the_folder_is_read_only_inside_it_and_only_as_a_plain_file() {
    let w = world("folder");
    let (repo, a) = w.repo(
        "proj",
        &[("docs/report.md", "# report\n"), ("notes/a.txt", "a")],
    );
    let repo = PathBuf::from(repo);
    let outside = w.d.dir.join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("secret.txt"), SECRET).unwrap();
    let refd = |path: &str| w.act(json!({"do": "file_ref", "id": a, "path": path, "name": ""}));
    let (ok, r) = refd("docs/report.md");
    assert!(ok, "{r}");
    let id = r["item"]["id"].as_str().unwrap().to_string();
    assert_eq!(w.get(&a, &id).body, b"# report\n");
    let never = |a: &Answer| {
        assert!(
            !String::from_utf8_lossy(&a.body).contains(SECRET),
            "the file outside came out"
        );
    };

    // (what is no path within the folder is not listed: `..`, a whole path, a link leading out)
    std::os::unix::fs::symlink(outside.join("secret.txt"), repo.join("docs/out.md")).unwrap();
    std::os::unix::fs::symlink(&outside, repo.join("away")).unwrap();
    for path in [
        "../outside/secret.txt",
        "docs/../../outside/secret.txt",
        &outside.join("secret.txt").to_string_lossy(),
        "docs/out.md",
        "away/secret.txt",
        "docs",
        "docs//report.md",
        "docs/./report.md",
        ".docs/report.md",
        "none.md",
    ] {
        let (ok, r) = refd(path);
        assert!(!ok, "{path}: {r}");
        assert_eq!(r["msg"], "这件事的文件夹里没有这个文件", "{path}");
    }
    // (what leads up to the first step of a path is how it was typed: the same file)
    for path in ["./docs/report.md", "/docs/report.md"] {
        let (ok, r) = refd(path);
        assert!(ok && r["item"]["id"] == id.as_str(), "{path}: {r}");
    }
    // (listed while it was a plain file, then made a link leading out: not read)
    std::fs::remove_file(repo.join("docs/report.md")).unwrap();
    std::os::unix::fs::symlink(outside.join("secret.txt"), repo.join("docs/report.md")).unwrap();
    let x = w.get(&a, &id);
    assert_eq!(x.status, 404);
    assert_eq!(
        body(&x),
        json!({"ok": false, "msg": "这个文件已经不在文件夹里了"})
    );
    never(&x);
    assert_eq!(w.item(&a, &id)["there"], false);
    // (a link into a folder that is shut: nothing is looked at there, and it is not read; one outside the matter's
    // folder, and one inside it, which only its being shut keeps from being read)
    let shut = w.d.dir.join("shut");
    std::fs::create_dir_all(&shut).unwrap();
    std::fs::write(shut.join("x.md"), SECRET).unwrap();
    let vault = repo.join("vault");
    std::fs::create_dir_all(&vault).unwrap();
    std::fs::write(vault.join("x.md"), SECRET).unwrap();
    for to in [shut.join("x.md"), PathBuf::from("../vault/x.md")] {
        std::fs::remove_file(repo.join("docs/report.md")).unwrap();
        std::os::unix::fs::symlink(&to, repo.join("docs/report.md")).unwrap();
        let _s = Shut::these(&[&shut, &vault]);
        let x = w.get(&a, &id);
        assert_eq!(x.status, 404, "{to:?}");
        never(&x);
        // (and the list asks nothing there: it is there, as large as it was last seen)
        let it = w.item(&a, &id);
        assert_eq!((&it["there"], &it["size"]), (&json!(true), &json!(9)));
        let (ok, _) = refd("docs/report.md");
        assert!(!ok, "{to:?}");
    }
    // (the matter's folder itself shut, the file there: not read; the list says what it knew)
    std::fs::remove_file(repo.join("docs/report.md")).unwrap();
    std::fs::write(repo.join("docs/report.md"), "# report, again\n").unwrap();
    assert_eq!(w.get(&a, &id).body, b"# report, again\n");
    assert_eq!(w.item(&a, &id)["size"], 16);
    {
        let _s = Shut::these(&[&repo]);
        std::fs::write(repo.join("docs/report.md"), SECRET).unwrap();
        let x = w.get(&a, &id);
        assert_eq!(x.status, 404);
        never(&x);
        let it = w.item(&a, &id);
        assert_eq!((&it["there"], &it["size"]), (&json!(true), &json!(16)));
    }
    std::fs::remove_file(repo.join("docs/report.md")).unwrap();
    // (gone: said, with the size last known, and not read)
    let it = w.item(&a, &id);
    assert_eq!((&it["there"], &it["size"]), (&json!(false), &json!(16)));
    assert_eq!(w.get(&a, &id).status, 404);
    // (a folder in the place of the file; a file in the place of its folder)
    std::fs::create_dir(repo.join("docs/report.md")).unwrap();
    assert_eq!(w.get(&a, &id).status, 404);
    assert_eq!(w.item(&a, &id)["there"], false);
    std::fs::remove_dir_all(repo.join("docs")).unwrap();
    std::fs::write(repo.join("docs"), SECRET).unwrap();
    let x = w.get(&a, &id);
    assert_eq!(x.status, 404);
    never(&x);
    // (one that grew past 32 MiB: too large to be shown, and not read)
    let (ok, r) = refd("notes/a.txt");
    assert!(ok, "{r}");
    let big = r["item"]["id"].as_str().unwrap().to_string();
    std::fs::OpenOptions::new()
        .write(true)
        .open(repo.join("notes/a.txt"))
        .unwrap()
        .set_len((32 << 20) + 1)
        .unwrap();
    let x = w.get(&a, &big);
    assert_eq!(
        (x.status, body(&x)),
        (
            413,
            json!({"ok": false, "msg": "这个文件太大，不能显示（最多 32 MB）"})
        )
    );
    let (ok, r) = refd("notes/a.txt");
    assert!(!ok && r["msg"] == "文件超过 32 MB，没有加", "{r}");
    // (a pipe in the folder is not waited on: it is no plain file)
    let fifo =
        std::ffi::CString::new(repo.join("notes/pipe").to_string_lossy().as_bytes()).unwrap();
    assert_eq!(unsafe { libc::mkfifo(fifo.as_ptr(), 0o600) }, 0);
    let (ok, _) = refd("notes/pipe");
    assert!(!ok);
    // (a matter with no folder lists nothing in place)
    let h = w.d.add("No folder");
    let (ok, r) = w.act(json!({"do": "file_ref", "id": h, "path": "README.md"}));
    assert_eq!((ok, &r["msg"]), (false, &json!("这件事没有文件夹")));
}

/// What a page of the folder shows and links to lies beside it: read with that page's own id, within the folder and
/// nowhere else, and never a file that holds keys.
#[test]
fn what_lies_beside_a_file_of_the_folder_is_read_with_it_and_nothing_else() {
    let w = world("part");
    let (repo, a) = w.repo(
        "proj",
        &[
            (
                "out/page.html",
                "<link rel=\"stylesheet\" href=\"style.css\">",
            ),
            ("out/style.css", "p { color: red }"),
            ("out/img/a b.svg", "<svg/>"),
            ("notes/more.md", "# more\n"),
            ("notes/deploy.key", SECRET),
        ],
    );
    let repo = std::fs::canonicalize(repo).unwrap();
    std::fs::write(repo.join(".env"), SECRET).unwrap();
    let outside = w.d.dir.join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("secret.txt"), SECRET).unwrap();
    let (ok, r) = w.act(json!({"do": "file_ref", "id": a, "path": "out/page.html"}));
    assert!(ok, "{r}");
    let page = r["item"]["id"].as_str().unwrap().to_string();
    let part = |item: &str, path: &str| {
        w.f.read_answer(&Req::new(
            "GET",
            &format!("/api/file?id={}&item={}&part={}", q(&a), q(item), q(path)),
            "127.0.0.1",
            &[],
        ))
    };
    let whole = repo.join("notes/more.md");
    for (path, bytes) in [
        ("out/style.css", "p { color: red }"),
        ("out/img/a b.svg", "<svg/>"),
        // (as a link in a text writes it)
        ("out/img/a%20b.svg", "<svg/>"),
        ("notes/more.md", "# more\n"),
        (&*whole.to_string_lossy(), "# more\n"),
    ] {
        let x = part(&page, path);
        assert_eq!((x.status, &*x.body), (200, bytes.as_bytes()), "{path}");
        // (as the page's own file is sent: nothing a browser would run at the deck's address)
        assert_eq!(header(&x, "X-Content-Type-Options"), Some("nosniff"));
        let kind = header(&x, "Content-Type").unwrap();
        assert!(
            !kind.contains("html") && !kind.contains("css"),
            "{path}: {kind}"
        );
    }
    std::os::unix::fs::symlink(outside.join("secret.txt"), repo.join("out/away.css")).unwrap();
    std::os::unix::fs::symlink("../.env", repo.join("out/near.css")).unwrap();
    for path in [
        "../outside/secret.txt",
        "out/../../outside/secret.txt",
        "out/../notes/more.md",
        &outside.join("secret.txt").to_string_lossy(),
        "out/away.css",
        "out/near.css",
        ".env",
        "notes/deploy.key",
        "out/img",
        "out/none.css",
        "/etc/hosts",
        // (and no way round by writing it so)
        "%2E%2E/outside/secret.txt",
        "out/%2E%2E%2F%2E%2E%2Foutside/secret.txt",
        "%2Fetc%2Fhosts",
        "%2Eenv",
        "notes/deploy%2Ekey",
        "out/away%2Ecss",
    ] {
        let x = part(&page, path);
        assert_eq!(x.status, 404, "{path}");
        assert_eq!(body(&x)["msg"], "这个文件已经不在文件夹里了", "{path}");
    }
    {
        let _s = Shut::these(&[&repo.join("notes")]);
        assert_eq!(part(&page, "notes/more.md").status, 404);
        assert_eq!(part(&page, "out/style.css").status, 200);
    }
    // (a copy the deck keeps has nothing beside it; nor has one that is not in the list)
    let kept = w.put(&a, "given.html", b"<p>given</p>");
    let kept = kept["item"]["id"].as_str().unwrap().to_string();
    for item in [kept.as_str(), "f-000000000000"] {
        let x = part(item, "out/style.css");
        assert_eq!((x.status, &body(&x)["msg"]), (404, &json!("没有这个文件")));
    }
}

// ---------- putting files there ----------

#[test]
fn a_file_put_there_is_kept_as_it_came_within_the_limits() {
    let w = world("upload");
    let a = w.d.add("Uploads");
    // (the bytes as they came: nothing is decoded)
    let raw: Vec<u8> = (0..=255u8).chain(*b"\xff\xfe\x00not text").collect();
    let r = w.put(&a, "blob.bin", &raw);
    assert_eq!(
        (&r["ok"], &r["msg"], &r["item"]["type"], &r["item"]["size"]),
        (
            &json!(true),
            &json!("加上了「blob」"),
            &json!("other"),
            &json!(raw.len())
        )
    );
    assert_eq!(w.get(&a, r["item"]["id"].as_str().unwrap()).body, raw);
    // (sixty a matter: the sixty-first is refused, and nothing of it written)
    for i in 1..60 {
        assert_eq!(w.put(&a, &format!("n{i:02}.txt"), b"x")["ok"], true, "{i}");
    }
    assert_eq!(w.list(&a)["room"]["files"], 60);
    let r = w.put(&a, "the-61st.txt", b"x");
    assert_eq!(
        r,
        json!({"ok": false, "msg": "这件事已经有 60 个文件了：先移除一些", "item": null})
    );
    assert_eq!(
        (w.list(&a)["room"]["files"].clone(), w.copies().len()),
        (json!(60), 60)
    );
    // (nor is the person's own file of a name that is there: it would be one more)
    assert_eq!(w.put(&a, "n01.txt", b"again")["ok"], false);
}

#[test]
fn the_copies_of_a_matter_are_held_to_their_bytes_and_a_file_to_its_size() {
    // (512 MiB a matter, with the limit set low here: 100 bytes of copies, 60 a file)
    let w = world_with(
        "bytes",
        Limits {
            files: 60,
            file_bytes: 60,
            bytes: 100,
        },
    );
    let (repo, a) = w.repo("proj", &[("big.txt", &"b".repeat(80))]);
    assert_eq!(w.put(&a, "one.txt", &[b'1'; 50])["ok"], true);
    let r = w.put(&a, "two.txt", &[b'2'; 51]);
    assert_eq!(r["msg"], "这件事存的文件副本已经到 0 MB 了：先移除一些");
    assert!(gives(&w, &a, "wk", "two.txt", &[b'2'; 50]).is_ok());
    // (given again smaller by the session that gave it, in its own place: what it frees counts)
    assert!(gives(&w, &a, "wk", "two.txt", &[b'2'; 10]).is_ok());
    assert_eq!(w.list(&a)["room"]["bytes"], 60);
    let r = w.put(&a, "three.txt", &[b'3'; 61]);
    assert_eq!(r["msg"], "文件超过 0 MB，没有加");
    // (a file of the folder weighs nothing here, but is held to the size a file may be)
    std::fs::write(Path::new(&repo).join("small.txt"), "s").unwrap();
    let (ok, _) = w.act(json!({"do": "file_ref", "id": a, "path": "small.txt"}));
    assert!(ok);
    let (ok, r) = w.act(json!({"do": "file_ref", "id": a, "path": "big.txt"}));
    assert!(!ok, "{r}");
    assert_eq!(w.list(&a)["room"]["bytes"], 60);
    assert_eq!(w.copies().len(), 2);
}

#[test]
fn a_file_given_again_replaces_its_own_and_another_s_name_is_kept_beside_it() {
    let w = world("again");
    let a = w.d.add("Weekly");
    let first = w.put(&a, "周报.md", b"week one")["item"].clone();
    let id = first["id"].as_str().unwrap().to_string();
    // (asked for by the version that was shown, its copy, it is given while that is the one there, and no other is)
    let is = |v: &str| {
        let at = format!("/api/file?id={a}&item={id}&is={}", q(v));
        w.f.read_answer(&Req::new("GET", &at, "127.0.0.1", &[]))
    };
    let copy = w.copies()[0].clone();
    assert_eq!(
        (is(&copy).status, is(&copy).body),
        (200, b"week one".to_vec())
    );
    assert_eq!(is("another").status, 409);
    let (ok, _) = w.act(
        json!({"do": "file_name", "id": a, "item": id, "name": "第一周", "note": "这一周做了什么"}),
    );
    assert!(ok);
    let (ok, _) = w.act(json!({"do": "file_pin", "id": a, "item": id, "on": true}));
    assert!(ok);
    // (the person puts a file of the same name there again: one more beside it, and the first as it was. What the
    // person puts there never takes the place of what is there, whose bytes nothing would bring back)
    w.at(NOW + 60.0);
    let again = w.put(&a, "周报.md", b"week two, longer");
    assert_eq!(
        (&again["ok"], &again["item"]["name"]),
        (&json!(true), &json!("周报"))
    );
    assert_ne!(again["item"]["id"], json!(id));
    let x = w.item(&a, &id);
    assert_eq!(
        (&x["name"], &x["note"], &x["pin"], &x["size"], &x["at"]),
        (
            &json!("第一周"),
            &json!("这一周做了什么"),
            &json!(true),
            &json!(8),
            &json!(NOW)
        )
    );
    assert_eq!(w.get(&a, &id).body, b"week one");
    // (and a third, while one of that name is there: `NAME 2`)
    assert_eq!(
        w.put(&a, "周报.md", b"week three")["item"]["name"],
        "周报 2"
    );
    assert_eq!(
        (w.list(&a)["room"]["files"].clone(), w.copies().len()),
        (json!(3), 3)
    );
    // (a session hands in a file under a name the person's has: kept beside it, `NAME 2`; given again by it, its own
    // is replaced, and a new line it brings replaces the old)
    let give = |by: &str, name: &str, note: Option<&str>, bytes: &[u8]| {
        let m = w.f.found(&a).unwrap().unwrap();
        w.f.give(
            &m,
            Give {
                by: by.into(),
                given: format!("name:{name}"),
                name: name.into(),
                note: note.map(String::from),
                file: "report.md".into(),
                place: Place::Bytes(bytes),
            },
        )
        .unwrap()
        .unwrap()
    };
    let s1 = give("wk-1", "第一周", Some("会话写的"), b"by the session");
    assert_eq!(
        (s1.name.as_str(), s1.note.as_str()),
        ("第一周 2", "会话写的")
    );
    // (… in its place: with its id, its pin, its name and its line, and when it was first given)
    let (ok, _) = w.act(json!({"do": "file_pin", "id": a, "item": s1.id, "on": true}));
    assert!(ok);
    w.at(NOW + 120.0);
    let s1b = give("wk-1", "第一周", None, b"by the session, again");
    assert_eq!(
        (s1b.id.as_str(), s1b.name.as_str(), s1b.note.as_str()),
        (s1.id.as_str(), "第一周 2", "会话写的")
    );
    assert_eq!(
        (s1b.pin, s1b.size, s1b.made, s1b.at),
        (true, 21, NOW + 60.0, NOW + 120.0)
    );
    assert_eq!(w.get(&a, &s1.id).body, b"by the session, again");
    let s1c = give("wk-1", "第一周", Some("改过的说明"), b"and again");
    assert_eq!(
        (s1c.id, s1c.note),
        (s1.id.clone(), "改过的说明".to_string())
    );
    // (another session's, by the same name: a third, `NAME 3`)
    assert_eq!(give("wk-2", "第一周", None, b"other").name, "第一周 3");
    // (names are told apart as pages' are: a name of other letters' width is the same name)
    assert_eq!(give("wk-3", "第一周 ２", None, b"x").name, "第一周 ２ 2");
    for i in 4..=9 {
        assert_eq!(
            give(&format!("wk-{i}"), "第一周", None, b"x").name,
            format!("第一周 {i}")
        );
    }
    let m = w.f.found(&a).unwrap().unwrap();
    let r =
        w.f.give(
            &m,
            Give {
                by: "wk-10".into(),
                given: "name:第一周".into(),
                name: "第一周".into(),
                note: None,
                file: "x.md".into(),
                place: Place::Bytes(b"x"),
            },
        )
        .unwrap();
    assert_eq!(
        r.unwrap_err().0,
        "「第一周」这个名字和后面加 2 到 9 的都被占了：换个名字"
    );
    // (the person renames to a name another item has: refused)
    let (ok, r) = w.act(json!({"do": "file_name", "id": a, "item": id, "name": "第一周 3"}));
    assert_eq!(
        (ok, &r["msg"]),
        (
            false,
            &json!("已经有一项叫「第一周 3」了，或者这个名字用不了：换个名字")
        )
    );
    for (name, note) in [
        ("", ""),
        ("a\nb", ""),
        (&"x".repeat(41)[..], ""),
        ("ok", &"y".repeat(121)[..]),
    ] {
        let (ok, _) =
            w.act(json!({"do": "file_name", "id": a, "item": id, "name": name, "note": note}));
        assert!(!ok, "{name:?} {note:?}");
    }
}

// ---------- removed, and put back ----------

#[test]
fn what_is_removed_comes_back_within_ten_minutes_and_a_copy_goes_after_them() {
    let w = world("drop");
    let (repo, a) = w.repo("proj", &[("docs/plan.md", "the plan")]);
    let kept = w.put(&a, "周报.md", b"week")["item"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let (ok, r) = w.act(json!({"do": "file_ref", "id": a, "path": "docs/plan.md"}));
    assert!(ok);
    let inplace = r["item"]["id"].as_str().unwrap().to_string();
    let (ok, _) =
        w.act(json!({"do": "file_name", "id": a, "item": kept, "name": "周报", "note": "这一周"}));
    assert!(ok);
    let (ok, _) = w.act(json!({"do": "file_pin", "id": a, "item": kept, "on": true}));
    assert!(ok);
    let drop = |item: &str| {
        let (ok, r) = w.act(json!({"do": "file_drop", "id": a, "item": item}));
        assert!(ok, "{r}");
        let undo = r["undo"].as_str().unwrap().to_string();
        assert!(
            undo.len() == 16 && undo.bytes().all(|b| b.is_ascii_hexdigit()),
            "{undo}"
        );
        undo
    };
    let back = |undo: &str| w.act(json!({"do": "file_back", "id": a, "undo": undo}));

    // (within ten minutes: back, as it was: its id, its line, its pin)
    let u = drop(&kept);
    assert!(!w.ids(&a).contains(&kept));
    assert_eq!(w.copies(), std::slice::from_ref(&kept));
    w.at(NOW + 599.0);
    let (ok, r) = back(&u);
    assert!(ok, "{r}");
    assert_eq!(
        (&r["item"]["id"], &r["item"]["note"], &r["item"]["pin"]),
        (&json!(kept), &json!("这一周"), &json!(true))
    );
    assert_eq!(w.get(&a, &kept).body, b"week");
    // (taken once: the same key does nothing again)
    assert!(!back(&u).0);

    // (after them: refused, and the copy is gone; a file of the folder is still there, untouched)
    let u1 = drop(&kept);
    let u2 = drop(&inplace);
    w.at(NOW + 599.0 + 600.0);
    let (ok, r) = back(&u1);
    assert_eq!((ok, &r["msg"]), (false, &json!("超过十分钟了，放不回来了")));
    assert!(!back(&u2).0);
    w.list(&a);
    assert!(w.copies().is_empty(), "{:?}", w.copies());
    assert_eq!(
        std::fs::read_to_string(Path::new(&repo).join("docs/plan.md")).unwrap(),
        "the plan"
    );

    // (across a restart of the part: what was removed is kept in the record)
    w.at(NOW + 2000.0);
    let k2 = w.put(&a, "日报.md", b"day")["item"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let u3 = drop(&k2);
    let again = made(&w.d, &w.clock, Limits::default());
    w.at(NOW + 2100.0);
    let (ok, r) = w.act(json!({"do": "file_back", "id": a, "undo": u3}));
    assert!(ok, "{r}");
    assert_eq!(
        again.list(&a).unwrap().unwrap()["items"][0]["id"],
        json!(k2)
    );

    // (the name taken meanwhile: back as `NAME 2`)
    let u4 = drop(&k2);
    let other = w.put(&a, "日报.md", b"another day")["item"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    assert_ne!(other, k2);
    let (ok, r) = back(&u4);
    assert!(ok, "{r}");
    assert_eq!(
        (&r["item"]["id"], &r["item"]["name"]),
        (&json!(k2), &json!("日报 2"))
    );
}

#[test]
fn what_is_removed_does_not_come_back_into_a_list_full_again() {
    let w2 = world_with(
        "drop-full",
        Limits {
            files: 1,
            ..Limits::default()
        },
    );
    let b = w2.d.add("Full");
    let x = w2.put(&b, "a.txt", b"a")["item"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let (_, r) = w2.act(json!({"do": "file_drop", "id": b, "item": x}));
    let u = r["undo"].as_str().unwrap().to_string();
    assert_eq!(w2.put(&b, "b.txt", b"b")["ok"], true);
    let (ok, r) = w2.act(json!({"do": "file_back", "id": b, "undo": u}));
    assert_eq!(
        (ok, &r["msg"]),
        (false, &json!("这件事已经有 1 个文件了：先移除一些"))
    );
}

#[test]
fn a_page_removed_comes_back_through_the_matters_own_functions() {
    let w = world("page-drop");
    let a = w.d.add("Pages");
    w.page(
        &a,
        "http://127.0.0.1:8790/",
        "控制台",
        "quelea-12",
        NOW - 10.0,
    );
    let (ok, _) = w.act(
        json!({"do": "file_name", "id": a, "item": "p:控制台", "name": "控制台", "note": "队伍"}),
    );
    assert!(ok);
    let (ok, r) = w.act(json!({"do": "file_drop", "id": a, "item": "p:控制台"}));
    assert!(ok, "{r}");
    let u = r["undo"].as_str().unwrap().to_string();
    assert!(
        w.d.m.product(&a).unwrap().unwrap()["pages"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    // (the name taken meanwhile by the person's own page: back beside it, as the session's it was)
    w.page(&a, "http://127.0.0.1:9000/", "控制台", "", NOW);
    let (ok, r) = w.act(json!({"do": "file_back", "id": a, "undo": u}));
    assert!(ok, "{r}");
    assert_eq!(
        (
            &r["item"]["id"],
            &r["item"]["url"],
            &r["item"]["by"],
            &r["item"]["note"]
        ),
        (
            &json!("p:控制台 2"),
            &json!("http://127.0.0.1:8790/"),
            &json!("quelea-12"),
            &json!("队伍")
        )
    );
    // (renamed by the person: the matters' own way, `was`; the line goes with it)
    let (ok, r) = w.act(json!({"do": "file_name", "id": a, "item": "p:控制台 2", "name": "队伍控制台", "note": "队伍"}));
    assert!(ok, "{r}");
    assert_eq!(r["item"]["id"], "p:队伍控制台");
    assert_eq!(w.item(&a, "p:队伍控制台")["note"], "队伍");
    // (onto a name another page has: refused by the record, nothing changed)
    let (ok, _) = w.act(
        json!({"do": "file_name", "id": a, "item": "p:队伍控制台", "name": "控制台", "note": ""}),
    );
    assert!(!ok);
    assert_eq!(w.ids(&a).len(), 2);
}

// ---------- moved ----------

#[test]
fn an_item_moves_to_another_matter_under_its_limits_and_a_file_of_the_folder_stays() {
    let w = world_with(
        "move",
        Limits {
            files: 2,
            ..Limits::default()
        },
    );
    let (_repo, a) = w.repo("proj", &[("docs/plan.md", "the plan")]);
    let b = w.d.add("Other");
    let kept = w.put(&a, "notes.md", b"notes")["item"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let (ok, r) = w.act(json!({"do": "file_move", "id": a, "item": kept, "to": b}));
    assert!(ok, "{r}");
    assert_eq!((&r["item"]["id"], &r["to"]), (&json!(kept), &json!(b)));
    assert!(!w.ids(&a).contains(&kept) && w.ids(&b).contains(&kept));
    assert_eq!(w.get(&b, &kept).body, b"notes");
    // (and back again, as the page's way of taking a move back)
    let (ok, _) = w.act(json!({"do": "file_move", "id": b, "item": kept, "to": a}));
    assert!(ok);
    // (a file of the folder lies in this matter's folder: refused)
    let (_, r) = w.act(json!({"do": "file_ref", "id": a, "path": "docs/plan.md"}));
    let inplace = r["item"]["id"].as_str().unwrap().to_string();
    let (ok, r) = w.act(json!({"do": "file_move", "id": a, "item": inplace, "to": b}));
    assert_eq!(
        (ok, &r["msg"]),
        (false, &json!("这个文件在这件事的文件夹里，移不走"))
    );
    // (the other matter full)
    w.put(&b, "1.txt", b"1");
    w.put(&b, "2.txt", b"2");
    let (ok, r) = w.act(json!({"do": "file_move", "id": a, "item": kept, "to": b}));
    assert_eq!(
        (ok, &r["msg"]),
        (false, &json!("这件事已经有 2 个文件了：先移除一些"))
    );
    // (to itself, or nowhere)
    assert!(
        !w.act(json!({"do": "file_move", "id": a, "item": kept, "to": a}))
            .0
    );
    assert!(
        !w.act(json!({"do": "file_move", "id": a, "item": kept, "to": "m-none"}))
            .0
    );
    // (a page onto a name the other matter has: beside it, `NAME 2`, and gone from here)
    w.page(&a, "http://127.0.0.1:8790/", "控制台", "quelea-12", NOW);
    w.page(&b, "http://127.0.0.1:9000/", "控制台", "", NOW);
    let (ok, r) = w.act(json!({"do": "file_move", "id": a, "item": "p:控制台", "to": b}));
    assert!(ok, "{r}");
    assert_eq!(
        (&r["item"]["id"], &r["item"]["by"]),
        (&json!("p:控制台 2"), &json!("quelea-12"))
    );
    assert!(!w.ids(&a).iter().any(|i| i.starts_with("p:")));
    // (a page whose address the other matter has already: refused)
    w.page(&a, "http://127.0.0.1:9000/", "same", "", NOW);
    let (ok, r) = w.act(json!({"do": "file_move", "id": a, "item": "p:same", "to": b}));
    assert_eq!(
        (ok, &r["msg"]),
        (false, &json!("那件事已经有这个地址的页面了"))
    );
    // (a page with no name, onto a matter with one with no name already: `2`, its line going with it)
    w.page(&a, "http://127.0.0.1:7001/", "", "wk-1", NOW);
    w.page(&b, "http://127.0.0.1:7002/", "", "wk-1", NOW);
    let (ok, _) =
        w.act(json!({"do": "file_name", "id": a, "item": "p:", "name": "", "note": "no name"}));
    assert!(!ok, "a name is needed to rename");
    let (ok, _) = w.act(json!({"do": "file_pin", "id": a, "item": "p:", "on": true}));
    assert!(ok);
    let (ok, r) = w.act(json!({"do": "file_move", "id": a, "item": "p:", "to": b}));
    assert!(ok, "{r}");
    assert_eq!(r["item"]["id"], "p:2");
    let x = w.item(&b, "p:2");
    assert_eq!(
        (&x["url"], &x["pin"]),
        (&json!("http://127.0.0.1:7001/"), &json!(true))
    );
}

// ---------- what sessions hand in (`amail file`) ----------

/// What is left in the mail home's `files/`, by name.
fn left(w: &W) -> Vec<String> {
    let mut l: Vec<String> = std::fs::read_dir(w.d.dir.join("mail/files"))
        .map(|rd| {
            rd.flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    l.sort();
    l
}

fn hand(by: &str, path: &Path, name: Option<&str>, note: &str, matter: &str, cwd: &str) {
    sturnus_mail::hand_file(by, &path.to_string_lossy(), name, note, matter, Some(cwd)).unwrap();
}

/// A file a session (BY) gives by its own name, as a hand-in with no `--name` does from outside the folder: the same
/// name from the same session is the same thing given again.
fn gives(
    w: &W,
    mid: &str,
    by: &str,
    file: &str,
    bytes: &[u8],
) -> Result<sturnus_deck::files::store::Item, (String, String)> {
    let m = w.f.found(mid).unwrap().unwrap();
    w.f.give(
        &m,
        Give {
            by: by.into(),
            given: format!("file:{file}"),
            name: file.rsplit_once('.').map_or(file, |(n, _)| n).into(),
            note: None,
            file: file.into(),
            place: Place::Bytes(bytes),
        },
    )
    .unwrap()
}

/// A hand-in written by hand, as amail would not: NAME.json saying R, and NAME.data holding DATA (when some).
fn by_hand(w: &W, name: &str, r: Value, data: Option<&[u8]>) {
    let home = w.d.dir.join("mail/files");
    std::fs::create_dir_all(&home).unwrap();
    if let Some(data) = data {
        std::fs::write(home.join(format!("{name}.data")), data).unwrap();
    }
    std::fs::write(home.join(format!("{name}.json")), r.to_string()).unwrap();
}

#[test]
fn a_file_handed_in_is_kept_as_its_copy_or_listed_where_it_lies_in_its_matter_s_folder() {
    let w = world("handed");
    let (repo, a) = w.repo("proj", &[("docs/report.md", "# in the folder\n")]);
    let elsewhere = w.d.dir.join("elsewhere");
    std::fs::create_dir_all(&elsewhere).unwrap();
    std::fs::write(elsewhere.join("week.md"), "made elsewhere").unwrap();
    let none = obj(json!({}));
    // (from a session standing in the repository: a file lying elsewhere is kept as the copy amail made; one lying in
    // the matter's own folder is listed where it is)
    hand(
        "wk-1",
        &elsewhere.join("week.md"),
        Some("周报"),
        "这一周",
        "",
        &repo,
    );
    hand(
        "wk-1",
        &Path::new(&repo).join("docs/report.md"),
        None,
        "",
        "",
        &format!("{repo}/docs"),
    );
    assert_eq!(left(&w).len(), 4);
    // (the bytes kept are the copy's, as they were when handed in: never read again from where they lay)
    std::fs::write(elsewhere.join("week.md"), SECRET).unwrap();
    assert_eq!(w.f.look(&none), Vec::<(String, String)>::new());
    assert!(left(&w).is_empty(), "{:?}", left(&w));
    let v = w.list(&a);
    let items = v["items"].as_array().unwrap();
    let kept = items.iter().find(|x| x["name"] == "周报").unwrap();
    assert_eq!(
        (
            &kept["where"],
            &kept["by"],
            &kept["note"],
            &kept["file"],
            &kept["path"],
            &kept["size"]
        ),
        (
            &json!("kept"),
            &json!("wk-1"),
            &json!("这一周"),
            &json!("week.md"),
            &json!(""),
            &json!(14)
        )
    );
    let x = w.get(&a, kept["id"].as_str().unwrap());
    assert_eq!(x.body, b"made elsewhere");
    let inplace = items.iter().find(|x| x["name"] == "report").unwrap();
    assert_eq!(
        (
            &inplace["where"],
            &inplace["path"],
            &inplace["there"],
            &inplace["by"]
        ),
        (
            &json!("folder"),
            &json!("docs/report.md"),
            &json!(true),
            &json!("wk-1")
        )
    );
    assert_eq!(w.copies(), [kept["id"].as_str().unwrap()]);
    // (handed in again by the same session: in its own place)
    std::fs::write(elsewhere.join("week.md"), "the week, again").unwrap();
    hand(
        "wk-1",
        &elsewhere.join("week.md"),
        Some("周报"),
        "",
        "",
        &repo,
    );
    hand(
        "wk-1",
        &Path::new(&repo).join("docs/report.md"),
        None,
        "",
        "",
        &repo,
    );
    w.f.look(&none);
    assert_eq!(w.list(&a)["room"]["files"], 2);
    assert_eq!(
        w.get(&a, kept["id"].as_str().unwrap()).body,
        b"the week, again"
    );
    assert_eq!(w.item(&a, kept["id"].as_str().unwrap())["note"], "这一周");
    // (a hand-in whose JSON names a path it did not copy from: the bytes kept are still the copy's)
    let stem = "1765000000.000-1-aaaaaaaa";
    by_hand(
        &w,
        stem,
        json!({"from": "wk-2", "name": "a", "named": true, "note": "", "for": "", "cwd": repo, "at": NOW,
               "file": "a.md", "path": elsewhere.join("week.md"), "size": 8, "data": format!("{stem}.data")}),
        Some(b"harmless"),
    );
    std::fs::write(elsewhere.join("week.md"), SECRET).unwrap();
    assert!(w.f.look(&none).is_empty());
    let a_item = w.list(&a)["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["name"] == "a")
        .cloned()
        .unwrap();
    assert_eq!(w.get(&a, a_item["id"].as_str().unwrap()).body, b"harmless");
}

#[test]
fn a_hand_in_is_tied_to_the_matter_named_the_folder_it_came_from_or_the_session_s_last_words() {
    let w = world("tied");
    let (repo, a) = w.repo("proj", &[]);
    let b = w.d.add("Beta notes");
    let c = w.d.add("Gamma");
    let away = w.d.add("Put away");
    assert!(w.d.m.set(&away, None, Some(true), None, None).unwrap());
    let elsewhere = w.d.dir.join("elsewhere");
    std::fs::create_dir_all(&elsewhere).unwrap();
    let f = elsewhere.join("x.md");
    std::fs::write(&f, "x").unwrap();
    // (the session wk-9 runs as s-9 in the session that lasts k9, whose last words went to Gamma)
    w.d.running("k9", "s-9", "idle", json!({}));
    w.d.lasting("k9", &c, "k9", NOW, false, &w.d.at("elsewhere"));
    let ss = obj(json!({"wk-9": {"id": "s-9", "name": "wk-9", "cwd": w.d.at("elsewhere")}}));
    hand(
        "wk-1",
        &f,
        Some("named"),
        "",
        "Beta notes",
        &w.d.at("elsewhere"),
    );
    hand("wk-1", &f, Some("from the folder"), "", "", &repo);
    w.f.look(&ss);
    hand("wk-9", &f, Some("last words"), "", "", &w.d.at("elsewhere"));
    // (a matter the person put away is not one a hand-in is tied to; nor is a session's, nor nothing)
    hand(
        "wk-9",
        &f,
        Some("not away"),
        "",
        "Put away",
        &w.d.at("elsewhere"),
    );
    w.f.look(&ss);
    let names = |m: &str| -> Vec<String> {
        w.list(m)["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| x["name"].as_str().unwrap().to_string())
            .collect()
    };
    assert_eq!(names(&b), ["named"]);
    assert_eq!(names(&a), ["from the folder"]);
    let mut g = names(&c);
    g.sort();
    assert_eq!(g, ["last words", "not away"]);
    assert!(names(&away).is_empty());
    // (no matter found: nothing kept, the mail home left clean, and said)
    hand("wk-1", &f, Some("nowhere"), "", "", &w.d.at("elsewhere"));
    let whys = w.f.look(&ss);
    assert_eq!(
        whys,
        [(
            "会话 wk-1 交来的文件「x.md」没有存成：不知道它属于哪件事（可以用 --for 说出事情的名字）".to_string(),
            "A file wk-1 handed in (x.md) was not kept: no matter was found for it (name one with --for)".to_string()
        )]
    );
    assert!(left(&w).is_empty());
    assert_eq!(w.copies().len(), 4);
    // (a session that calls itself the person: nothing of it is kept, and what the person put there is not replaced)
    let mine = w.put(&b, "x.md", b"the person's own");
    assert_eq!(mine["ok"], true, "{mine}");
    hand("you", &f, None, "", "Beta notes", &w.d.at("elsewhere"));
    let whys = w.f.look(&ss);
    assert_eq!(whys.len(), 1, "{whys:?}");
    assert!(whys[0].1.contains("not as amail writes it"), "{whys:?}");
    assert!(left(&w).is_empty());
    let id = mine["item"]["id"].as_str().unwrap();
    assert_eq!(w.get(&b, id).body, b"the person's own");
    assert_eq!(w.copies().len(), 5);
}

#[test]
fn what_the_mail_home_holds_is_read_with_care_and_left_clean() {
    let w = world("care");
    let (repo, a) = w.repo("proj", &[]);
    let home = w.d.dir.join("mail/files");
    std::fs::create_dir_all(&home).unwrap();
    let elsewhere = w.d.dir.join("elsewhere");
    std::fs::create_dir_all(&elsewhere).unwrap();
    let good = |stem: &str, data: &str| {
        json!({"from": "wk-1", "name": "a", "named": true, "note": "", "for": "", "cwd": repo, "at": NOW,
               "file": "a.md", "path": elsewhere.join("a.md"), "size": 4, "data": data.replace("STEM", stem)})
    };
    let none = obj(json!({}));
    // (a link in the mail home, to a hand-in elsewhere: taken away, never opened, what it leads to untouched)
    std::fs::write(
        elsewhere.join("theirs.json"),
        good("theirs", "theirs.data").to_string(),
    )
    .unwrap();
    std::fs::write(elsewhere.join("theirs.data"), "data").unwrap();
    std::os::unix::fs::symlink(elsewhere.join("theirs.json"), home.join("01.json")).unwrap();
    std::os::unix::fs::symlink(elsewhere.join("theirs.data"), home.join("01.data")).unwrap();
    // (a JSON of more than 8 KB: not read; it and its copy taken away)
    // (by its length alone: every field of it is as amail writes one)
    std::fs::write(home.join("02.data"), "data").unwrap();
    std::fs::write(
        home.join("02.json"),
        format!("{}{}", good("02", "STEM.data"), " ".repeat(9000)),
    )
    .unwrap();
    // (not as amail writes one, though its copy is right and its matter could be found: a field that is not
    // there, a path that is no whole path, a line that is no text, a time that is none)
    let mut odd = good("12", "STEM.data");
    odd.as_object_mut().unwrap().remove("note");
    by_hand(&w, "12", odd, Some(b"data"));
    let mut odd = good("13", "STEM.data");
    odd["path"] = json!("a.md");
    by_hand(&w, "13", odd, Some(b"data"));
    let mut odd = good("14", "STEM.data");
    odd["note"] = json!(7);
    by_hand(&w, "14", odd, Some(b"data"));
    let mut odd = good("15", "STEM.data");
    odd["at"] = json!("now");
    by_hand(&w, "15", odd, Some(b"data"));
    // (a JSON naming a copy outside the folder: not one; what it names is not touched)
    std::fs::write(w.d.dir.join("mail/x"), "mine").unwrap();
    by_hand(&w, "03", good("03", "../x"), Some(b"data"));
    // (a copy of another size than said, a copy that is a hard link to another file, not JSON, not an object)
    by_hand(&w, "04", good("04", "STEM.data"), Some(b"longer than said"));
    std::fs::write(elsewhere.join("linked"), "data").unwrap();
    std::fs::hard_link(elsewhere.join("linked"), home.join("05.data")).unwrap();
    std::fs::write(home.join("05.json"), good("05", "STEM.data").to_string()).unwrap();
    std::fs::write(home.join("06.json"), "not json").unwrap();
    std::fs::write(home.join("07.json"), "[1, 2]").unwrap();
    // (a copy with no JSON, written just now: it may be one being written; and an old one)
    std::fs::write(home.join("08.data"), "lone").unwrap();
    std::fs::write(home.join("09.data"), "old and lone").unwrap();
    let hours_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(7200);
    std::fs::File::options()
        .write(true)
        .open(home.join("09.data"))
        .unwrap()
        .set_modified(hours_ago)
        .unwrap();
    // (a folder: left, never looked into; a pipe: taken away, never waited on)
    std::fs::create_dir(home.join("10.json")).unwrap();
    std::fs::write(home.join("10.json/inside.json"), "{}").unwrap();
    // (the copy beside a "hand-in" that is a folder waits for nothing; nor does a name that is no text, where the
    // disk takes one: an hour after, both go)
    use std::os::unix::ffi::OsStrExt;
    let no_text = home.join(std::ffi::OsStr::from_bytes(b"\xff.data"));
    let _ = std::fs::write(&no_text, "x");
    std::fs::write(home.join("10.data"), "a folder's").unwrap();
    for p in [home.join("10.data"), no_text] {
        if let Ok(f) = std::fs::File::options().write(true).open(&p) {
            f.set_modified(hours_ago).unwrap();
        }
    }
    let fifo = std::ffi::CString::new(home.join("11.json").to_string_lossy().as_bytes()).unwrap();
    assert_eq!(unsafe { libc::mkfifo(fifo.as_ptr(), 0o600) }, 0);

    // (two a look; what is not one taken away at once, a lone copy after an hour)
    let mut whys = vec![];
    for _ in 0..6 {
        whys.extend(w.f.look(&none));
    }
    assert_eq!(left(&w), ["08.data", "10.json"]);
    assert_eq!(
        std::fs::read_to_string(home.join("10.json/inside.json")).unwrap(),
        "{}"
    );
    assert_eq!(
        std::fs::read_to_string(w.d.dir.join("mail/x")).unwrap(),
        "mine"
    );
    assert_eq!(
        std::fs::read_to_string(elsewhere.join("theirs.json")).unwrap(),
        good("theirs", "theirs.data").to_string()
    );
    assert_eq!(
        std::fs::read_to_string(elsewhere.join("theirs.data")).unwrap(),
        "data"
    );
    assert_eq!(
        std::fs::read_to_string(elsewhere.join("linked")).unwrap(),
        "data"
    );
    assert!(w.list(&a)["items"].as_array().unwrap().is_empty());
    assert!(w.copies().is_empty());
    // (each one that was a hand-in, in words: not as amail writes one)
    assert_eq!(whys.len(), 10, "{whys:?}");
    assert!(whys.iter().all(|(zh, en)| zh == "一条会话交来的文件没有存成：交来的东西不是 amail 写的样子"
        && en == "A file a session handed in was not kept: what was handed in is not as amail writes it"));
    // (a folder of the mail home that is a link to elsewhere is not looked into)
    std::fs::remove_dir_all(&home).unwrap();
    let theirs = w.d.dir.join("theirs");
    std::fs::create_dir_all(&theirs).unwrap();
    std::fs::write(theirs.join("t.json"), good("t", "STEM.data").to_string()).unwrap();
    std::fs::write(theirs.join("t.data"), "data").unwrap();
    std::os::unix::fs::symlink(&theirs, &home).unwrap();
    assert!(w.f.look(&none).is_empty());
    assert_eq!(std::fs::read_dir(&theirs).unwrap().count(), 2);
}

#[test]
fn many_hand_ins_are_taken_two_a_look() {
    let w = world("many");
    let (repo, a) = w.repo("proj", &[]);
    let f = w.d.dir.join("x.md");
    std::fs::write(&f, "x").unwrap();
    for i in 0..5 {
        hand("wk-1", &f, Some(&format!("n{i}")), "", "", &repo);
    }
    let none = obj(json!({}));
    w.f.look(&none);
    assert_eq!(
        (w.list(&a)["room"]["files"].clone(), left(&w).len()),
        (json!(2), 6)
    );
    w.f.look(&none);
    w.f.look(&none);
    assert_eq!(
        (w.list(&a)["room"]["files"].clone(), left(&w).len()),
        (json!(5), 0)
    );
}

// ---------- the overview ----------

#[test]
fn the_overview_counts_what_each_matter_holds_in_one_question() {
    let w = world("overview");
    let a = w.d.add("Alpha");
    let b = w.d.add("Beta");
    let c = w.d.add("Nothing");
    w.page(&a, "http://127.0.0.1:8790/", "控制台", "wk", NOW - 30.0);
    w.page(&b, "http://127.0.0.1:8791/", "控制台", "wk", NOW - 20.0);
    w.page(&b, "http://127.0.0.1:8792/", "other", "wk", NOW - 25.0);
    w.at(NOW - 10.0);
    w.put(&a, "a.md", b"a");
    w.at(NOW - 5.0);
    w.put(&b, "b.md", b"b");
    let k = kept_all(&w.d.m).unwrap();
    assert_eq!(k[&a], json!({"pages": 1, "files": 1, "at": NOW - 10.0}));
    assert_eq!(k[&b], json!({"pages": 2, "files": 1, "at": NOW - 5.0}));
    assert!(!k.contains_key(&c));
    // (merged: the survivor's own page of a name counts, the merged one's of the same name does not)
    assert!(w.d.m.set(&b, None, None, Some(&a), None).unwrap());
    let k = kept_all(&w.d.m).unwrap();
    assert_eq!(k[&a], json!({"pages": 2, "files": 2, "at": NOW - 5.0}));
    assert!(!k.contains_key(&b));
    // (as the overview's rows carry it: zeros with none)
    let pack = sturnus_deck::package::Pack::new(
        sturnus_deck::package::Store::open(w.d.book.clone()).unwrap(),
        w.d.d.clone(),
        Arc::new(|| NOW),
        w.d.model.clone(),
        w.d.cfg.clone(),
    );
    let over = pack.overview().unwrap();
    let row = |id: &str| {
        over["rows"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["id"] == id)
            .cloned()
            .unwrap()
    };
    assert_eq!(
        row(&a)["kept"],
        json!({"pages": 2, "files": 2, "at": NOW - 5.0})
    );
    assert_eq!(row(&c)["kept"], json!({"pages": 0, "files": 0, "at": 0}));
}

// ---------- the part as a plugin, behind the web's gate ----------

#[test]
fn the_part_is_a_plugin_whose_routes_answer_only_the_deck_s_own_page() {
    use sturnus_deck::access::Access;
    use sturnus_deck::files::{Parts, plugin};
    use sturnus_deck::tailnet::NoTailnet;
    use sturnus_deck::web::Web;
    use sturnus_kernel::{Inject, plugin_fn};

    let w = world("plugin");
    let a = w.d.add("Over the web");
    let page = w.d.dir.join("web");
    std::fs::create_dir_all(&page).unwrap();
    std::fs::write(page.join("index.html"), "<title>Sturnus</title>").unwrap();
    std::fs::write(page.join("login.html"), "<title>sign in</title>").unwrap();
    let web = Arc::new(Web::new(
        Arc::new(Access::open(&w.d.dir.join("access.json")).unwrap()),
        Arc::new(NoTailnet),
        page,
    ));
    let cookie = format!(
        "deck={}",
        web.access.login(&web.access.token(), "browser").0.unwrap()
    );
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_time()
        .build()
        .unwrap();
    let (d, wide) = (&w.d, w.d.wide.world());
    rt.block_on(sturnus_kernel::run(|root| async move {
        let ask = |method: &str, path: &str, body: &[u8], more: &[(&str, &str)]| -> Answer {
            let mut h = vec![
                ("Host", "127.0.0.1:7788"),
                ("Cookie", cookie.as_str()),
                ("X-Deck", "1"),
            ];
            for (k, v) in more {
                h.retain(|(x, _)| x != k);
                h.push((k, v));
            }
            let mut req = Req::new(method, path, "127.0.0.1", &h);
            req.body = body.to_vec();
            web.handle(&req)
        };
        let (cfg, book, model, sessions, pages, tasks, kept, web_) = (
            d.cfg.clone(),
            d.book.clone(),
            d.model.clone(),
            d.sessions.clone(),
            d.pages.clone(),
            d.tasks.clone(),
            d.kept.clone(),
            web.clone(),
        );
        let below = plugin_fn("below", Inject::default(), move |ctx, _| {
            ctx.provide(api::CONFIG, cfg.clone())?;
            ctx.provide(api::STORE, book.clone())?;
            ctx.provide(api::WEB, web_.clone())?;
            ctx.provide(api::MODELS, Arc::new(model.clone() as Arc<dyn api::Model>))?;
            ctx.provide(
                api::SESSIONS,
                Arc::new(sessions.clone() as Arc<dyn api::Sessions>),
            )?;
            ctx.provide(api::PAGES, Arc::new(pages.clone() as Arc<dyn api::Pages>))?;
            ctx.provide(api::TASKS, Arc::new(tasks.clone() as Arc<dyn api::Tasks>))?;
            ctx.provide(api::KEPT, Arc::new(kept.clone() as Arc<dyn api::Kept>))?;
            Ok(())
        });
        root.plugin(&below, Value::Null)
            .unwrap()
            .settled()
            .await
            .unwrap();
        let here = p21::here("").to_string_lossy().into_owned();
        let matters =
            sturnus_deck::matters::plugin(sturnus_deck::matters::Parts { world: wide, here });
        root.plugin(&matters, Value::Null)
            .unwrap()
            .settled()
            .await
            .unwrap();
        let part = plugin(Parts {
            clock: Arc::new(|| NOW),
            limits: Limits::default(),
            out: Arc::new(Nothing),
        });
        let fiber = root.plugin(&part, Value::Null).unwrap();
        fiber.settled().await.unwrap();
        assert!(root.has(api::FILES));
        // (the matters take this part late: give it a moment)
        for _ in 0..50 {
            tokio::task::yield_now().await;
        }

        // the list, and none for no matter
        let l = ask("GET", &format!("/api/files?id={a}"), b"", &[]);
        assert_eq!(l.status, 200);
        assert_eq!(body(&l)["items"], json!([]));
        let none = ask("GET", "/api/files?id=m-none", b"", &[]);
        assert_eq!(
            (none.status, body(&none)),
            (404, json!({"ok": false, "msg": "没有这件事"}))
        );
        // a file put there from the deck's own page, and read back with its headers
        let put = ask(
            "POST",
            &format!("/api/file?id={a}&name=%E5%91%A8%E6%8A%A5.md"),
            b"# the week",
            &[],
        );
        let r = body(&put);
        assert_eq!(
            (put.status, &r["ok"], &r["item"]["name"]),
            (200, &json!(true), &json!("周报")),
            "{r}"
        );
        let id = r["item"]["id"].as_str().unwrap().to_string();
        let got = ask("GET", &format!("/api/file?id={a}&item={id}"), b"", &[]);
        assert_eq!(
            (
                got.status,
                got.body.as_slice(),
                header(&got, "Content-Type")
            ),
            (200, &b"# the week"[..], Some("text/plain; charset=utf-8"))
        );
        // (in English when the page asks in English)
        let en = ask("GET", "/api/files?id=m-none", b"", &[("X-Lang", "en")]);
        assert_eq!(body(&en)["msg"], "No such matter");
        // not from the deck's own page: refused by the gate, nothing written or read
        for more in [
            &[("Sec-Fetch-Site", "cross-site")][..],
            &[("Sec-Fetch-Site", "same-site")],
            &[("Origin", "http://127.0.0.1:9999")],
            &[("Origin", "https://evil.example.invalid")],
        ] {
            let p = ask("POST", &format!("/api/file?id={a}&name=x.md"), b"x", more);
            assert_eq!(p.status, 403, "{more:?}");
            let g = ask("GET", &format!("/api/file?id={a}&item={id}"), b"", more);
            assert_eq!(g.status, 403, "{more:?}");
            assert!(!String::from_utf8_lossy(&g.body).contains("the week"));
        }
        let no_header = {
            let mut req = Req::new(
                "POST",
                &format!("/api/file?id={a}&name=x.md"),
                "127.0.0.1",
                &[("Host", "127.0.0.1:7788"), ("Cookie", cookie.as_str())],
            );
            req.body = b"x".to_vec();
            web.handle(&req)
        };
        assert_eq!(
            (no_header.status, body(&no_header)),
            (403, json!({"ok": false, "msg": "forbidden"}))
        );
        let bare = Req::new(
            "GET",
            &format!("/api/file?id={a}&item={id}"),
            "127.0.0.1",
            &[("Host", "127.0.0.1:7788")],
        );
        assert_eq!(web.handle(&bare).status, 401);
        assert_eq!(
            body(&ask("GET", &format!("/api/files?id={a}"), b"", &[]))["room"]["files"],
            1
        );
        // an action on an item, sent with the action `matter` as the page sends it: through the matters' own part
        let act = |b: Value| body(&ask("POST", "/api/matter", b.to_string().as_bytes(), &[]));
        let r = act(json!({"do": "file_pin", "id": a, "item": id, "on": true}));
        assert_eq!(
            (&r["ok"], &r["item"]["pin"]),
            (&json!(true), &json!(true)),
            "{r}"
        );
        // (the part gone: the matters no longer know the action, and its routes are gone with it)
        fiber.dispose().await;
        for _ in 0..50 {
            tokio::task::yield_now().await;
        }
        assert!(!root.has(api::FILES));
        let r = act(json!({"do": "file_pin", "id": a, "item": id, "on": false}));
        assert_eq!(r, json!({"ok": false, "msg": "不认识的操作"}));
        assert_eq!(
            ask("GET", &format!("/api/files?id={a}"), b"", &[]).status,
            404
        );
    }));
}

// ---------- the page, on the deck's own answers ----------

/// The page (`web/files.js`, run in node as the browser runs it) given what the deck really answers: the list drawn
/// with its counts, every name, line, file name and title shown as text, never as markup.
#[test]
fn the_page_draws_the_deck_s_own_answers_and_no_name_as_markup() {
    if std::process::Command::new("node")
        .arg("--version")
        .output()
        .is_err()
    {
        eprintln!("no node here: the page is not drawn");
        return;
    }
    let w = world("page");
    const MARK: &str = "<xss a=\"1\">&";
    let a = w.d.add(MARK);
    let b = w.d.add("Empty");
    w.page(
        &a,
        "http://127.0.0.1:8790/",
        "控制台",
        "quelea-12",
        NOW - 50.0,
    );
    let (ok, r) = w.act(
        json!({"do": "file_name", "id": a, "item": "p:控制台", "name": "控制台", "note": MARK}),
    );
    assert!(ok, "{r}");
    let mut texts = vec![];
    for (file, bytes) in [
        (format!("{MARK}.md"), format!("# {MARK}\n\n{MARK}\n")),
        (
            format!("{MARK}.csv"),
            format!("name,what\n{MARK},\"{MARK}\"\n"),
        ),
        (format!("{MARK}.txt"), MARK.to_string()),
        (format!("{MARK}.png"), "\u{89}PNG".to_string()),
        (format!("{MARK}.html"), format!("<script>{MARK}</script>")),
    ] {
        let r = w.put(&a, &file, bytes.as_bytes());
        assert_eq!(r["ok"], true, "{file}: {r}");
        let id = r["item"]["id"].as_str().unwrap().to_string();
        let (ok, _) = w.act(json!({"do": "file_name", "id": a, "item": id, "name": r["item"]["name"], "note": MARK}));
        assert!(ok);
        if ["md", "csv", "txt"].iter().any(|e| file.ends_with(e)) {
            texts.push(id);
        }
    }
    // (the names given again are kept beside the first: `NAME 2`)
    let lists = vec![w.list(&a), w.list(&b)];
    assert_eq!(lists[0]["title"], MARK);
    // (one removed, as the line at the foot of the page says it)
    let gone_id = lists[0]["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["type"] == "text" && x["file"].as_str().unwrap().ends_with(".txt"))
        .unwrap()["id"]
        .clone();
    let (ok, r) = w.act(json!({"do": "file_drop", "id": a, "item": gone_id}));
    assert!(ok);
    let gone = json!([{"id": a, "item": gone_id, "name": format!("{MARK} 5"), "undo": r["undo"]}]);
    let pack = sturnus_deck::package::Pack::new(
        sturnus_deck::package::Store::open(w.d.book.clone()).unwrap(),
        w.d.d.clone(),
        Arc::new(|| NOW),
        w.d.model.clone(),
        w.d.cfg.clone(),
    );
    let over = pack.overview().unwrap();

    let web = format!("{}/../../web", env!("CARGO_MANIFEST_DIR"));
    let mut p = std::process::Command::new("node")
        .arg(format!(
            "{}/tests/files_page.js",
            env!("CARGO_MANIFEST_DIR")
        ))
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("node");
    {
        use std::io::Write;
        let input = json!({"web": web, "lists": lists, "texts": texts, "gone": gone, "over": over,
                           "why": format!("这个文件太大，不能显示 {MARK}")});
        p.stdin
            .take()
            .unwrap()
            .write_all(input.to_string().as_bytes())
            .unwrap();
    }
    let r = p.wait_with_output().unwrap();
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    let out: Vec<(String, String)> = serde_json::from_slice(&r.stdout).unwrap();
    assert!(out.len() > 30, "{}", out.len());
    let mut shown = 0;
    for (what, html) in &out {
        for raw in ["<xss", "a=\"1\"", "<script", "[object", "undefined", "NaN"] {
            assert!(
                !html.contains(raw),
                "{what}: {raw} comes out as it is: {html}"
            );
        }
        shown += html.matches("&lt;xss a=&quot;1&quot;&gt;&amp;").count();
    }
    assert!(shown > 40, "{shown}");
    let drawn = |what: &str| {
        out.iter()
            .find(|(w, _)| w == what)
            .map(|(_, h)| h.clone())
            .unwrap_or_else(|| panic!("{what} not drawn"))
    };
    // (the counts are the deck's: a page and five files, as listed before one was removed)
    assert_eq!(drawn(&format!("zh · count {a}")), "页面 1 · 文件 5");
    assert_eq!(drawn(&format!("en · count {a}")), "1 page · 5 files");
    assert_eq!(drawn(&format!("zh · count {b}")), "");
    assert!(drawn(&format!("zh · head {a}")).contains("页面 1 · 文件 5"));
    assert!(drawn(&format!("zh · block {b}")).contains("还没有。"));
    // (the list: pages under their heading, files under theirs, each by its name, as text)
    let list = drawn(&format!("zh · list {a}"));
    assert!(
        list.contains("<h2 class=\"fl-sh\">页面<span>1</span></h2>")
            && list.contains("<h2 class=\"fl-sh\">文件<span>5</span></h2>"),
        "{list}"
    );
    assert_eq!(list.matches("<li class=\"fl-row").count(), 6);
    // (what is there is drawn by the table of what can be shown, tests/show.rs: nothing is said in its place; where it
    // has its source to look at as well, that is offered)
    let of = |what: &str, ext: &str| {
        let x = lists[0]["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|x| x["file"].as_str().unwrap().ends_with(ext))
            .unwrap();
        drawn(&format!("zh · {what} {}", x["id"].as_str().unwrap()))
    };
    for (ext, both) in [
        (".md", true),
        (".csv", true),
        (".html", true),
        (".txt", false),
        (".png", false),
    ] {
        assert_eq!(of("body", ext), "", "{ext}");
        let head = of("view head", ext);
        assert_eq!(
            head.contains("data-fl-way=\"words\""),
            both,
            "{ext}: {head}"
        );
        assert!(head.contains("download="), "{ext}: {head}");
    }
    assert!(drawn(&format!("zh · foot {}", gone_id.as_str().unwrap())).contains("撤销"));
    // (a file of the folder that is gone since, or grown past what is read: said so, with nothing that leads to it;
    // one that changed is read anew; what the deck refuses is said in the deck's words, and one it could not read
    // this time is asked for again)
    let md = lists[0]["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["file"].as_str().unwrap().ends_with(".md"))
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    for (what, said) in [("gone", "已经不在文件夹里了"), ("grown", "超过 32 MB")] {
        let html = drawn(&format!("zh · {what} body {md}"));
        assert!(
            html.contains("fl-card") && html.contains(said) && !html.contains("/api/file"),
            "{what}: {html}"
        );
    }
    assert!(!drawn(&format!("zh · gone head {md}")).contains("/api/file"));
    assert_eq!(drawn(&format!("zh · same {md}")), "false");
    let html = drawn(&format!("zh · refused body {md}"));
    assert!(
        html.contains("这个文件太大，不能显示 &lt;xss") && !html.contains("过一会儿会再读"),
        "{html}"
    );
    // (what could not be drawn can be read as its source)
    assert_eq!(drawn(&format!("zh · words body {md}")), "");
    assert!(drawn(&format!("zh · late body {md}")).contains("过一会儿会再读"));
    let part = drawn(&format!("zh · part {md}"));
    assert!(
        part.ends_with("&part=docs%2Fa%20b%26item%3Dx.png"),
        "{part}"
    );
    // (what the review of the page found: the deck's words for a kept file it cannot read, and nothing that leads
    // to it; a picture given again is asked for at another address)
    let html = drawn(&format!("zh · lost body {md}"));
    assert!(
        html.contains("这个文件太大，不能显示 &lt;xss")
            && !html.contains("文件夹")
            && !html.contains("/api/file"),
        "{html}"
    );
    assert_eq!(drawn(&format!("zh · pic again {md}")), "true");
    // (the overview's line: what the matter holds, leading to its page of them)
    let kept = drawn(&format!("zh · kept {a}"));
    assert!(
        kept.contains("页面 1 · 文件 4") && kept.contains("/files\""),
        "{kept}"
    );
    assert_eq!(drawn(&format!("zh · kept {b}")), "");
}

// ---------- what the first independent review found (its probes, turned round) ----------

/// A kind of write to the record refused from now on (a trigger): what a change does when it cannot be written down.
fn refuse(w: &W, tag: &str, action: &str) {
    let sql = format!(
        "CREATE TRIGGER refuse_{tag} BEFORE {action} BEGIN SELECT RAISE(ABORT, 'refused'); END;"
    );
    w.d.book
        .tx(|c| {
            c.execute_batch(&sql)?;
            Ok(())
        })
        .unwrap();
}

#[test]
fn a_file_of_a_folder_is_the_file_of_the_folder_it_was_listed_in_also_after_a_merge() {
    let w = world("merge-roots");
    let (alpha, a) = w.repo("alpha", &[("notes.txt", "alpha's different file")]);
    let (beta, b) = w.repo("beta", &[("notes.txt", "beta")]);
    let (ok, r) = w.act(json!({"do": "file_ref", "id": b, "path": "notes.txt"}));
    assert!(ok, "{r}");
    let id = r["item"]["id"].as_str().unwrap().to_string();
    assert!(w.d.m.set(&b, None, None, Some(&a), None).unwrap());
    let item = w.item(&a, &id);
    assert_eq!(
        (&item["name"], &item["there"], &item["size"]),
        (&json!("notes"), &json!(true), &json!(4))
    );
    assert!(item["changed"].as_f64().unwrap() > 0.0, "{item}");
    assert_eq!(w.get(&a, &id).body, b"beta");
    assert_eq!(w.get(&b, &id).body, b"beta");
    // (the file of that path in the folder of the matter itself is another thing: listed beside it, not in its
    // place)
    let (ok, r) = w.act(json!({"do": "file_ref", "id": a, "path": "notes.txt"}));
    assert!(ok, "{r}");
    let mine = r["item"]["id"].as_str().unwrap().to_string();
    assert_ne!(mine, id);
    assert_eq!(w.get(&a, &mine).body, b"alpha's different file");
    assert_eq!(w.get(&a, &id).body, b"beta");
    // (said again, it is that one again: nothing more is listed)
    let (ok, r) = w.act(json!({"do": "file_ref", "id": a, "path": "notes.txt"}));
    assert!(ok && r["item"]["id"] == mine.as_str(), "{r}");
    assert_eq!(w.list(&a)["room"]["files"], 2);
    // (a word more in the address, as the page adds one to a picture's: read as before)
    let req = Req::new(
        "GET",
        &format!("/api/file?id={a}&item={mine}&v=1765000000.5"),
        "127.0.0.1",
        &[],
    );
    assert_eq!(w.f.read_answer(&req).status, 200);
    // (removed and put back, it is still the file of its own folder)
    let (ok, r) = w.act(json!({"do": "file_drop", "id": a, "item": id}));
    assert!(ok, "{r}");
    let (ok, r) = w.act(json!({"do": "file_back", "id": a, "undo": r["undo"]}));
    assert!(ok, "{r}");
    assert_eq!(w.get(&a, &id).body, b"beta");
    // (by its whole path it is found in the folder it lies in, whichever of the two that is of: the same two files; also
    // by a way that leads there, and not by one that leads out)
    let of = |id: &str, path: &str| w.act(json!({"do": "file_ref", "id": id, "path": path}));
    let way = w.d.at("way");
    std::os::unix::fs::symlink(&beta, &way).unwrap();
    for (path, is) in [
        (format!("{beta}/notes.txt"), &id),
        (format!("{alpha}/notes.txt"), &mine),
    ] {
        let (ok, r) = of(&a, &path);
        assert!(ok && r["item"]["id"] == is.as_str(), "{path}: {r}");
    }
    for path in [
        format!("{beta}/none.txt"),
        format!("{beta}/../beta/notes.txt"),
        format!("{way}/notes.txt"),
        beta.clone(),
    ] {
        assert!(!of(&a, &path).0, "{path}");
    }
    assert_eq!(w.list(&a)["room"]["files"], 2);
    // (one with no folder of its own has those of what was made one with it, by their whole path alone)
    let hand = w.d.m.add("by hand", Some(1.0)).unwrap().unwrap();
    assert!(w.d.m.set(&b, None, None, Some(&hand), None).unwrap());
    assert!(of(&hand, &format!("{beta}/notes.txt")).0 && !of(&hand, "notes.txt").0);
    // (the two no longer one matter: each has the file of its own folder, and reads it there)
    assert!(w.d.m.set(&b, None, None, Some(""), None).unwrap());
    assert_eq!(w.ids(&a), std::slice::from_ref(&mine));
    assert_eq!(w.ids(&b), std::slice::from_ref(&id));
    assert_eq!(w.get(&b, &id).body, b"beta");
}

#[test]
fn a_page_renamed_or_moved_still_waits_for_the_person_s_word_and_keeps_its_giver() {
    let w = world("rename-ask");
    let (a, b) = (w.d.add("Alpha"), w.d.add("Beta"));
    let url = "https://example.invalid/report";
    assert!(
        w.d.m
            .product_set(
                &a,
                &json!(url),
                &json!("Report"),
                None,
                "session-one",
                Some(NOW),
                true
            )
            .unwrap()
    );
    let (ok, r) = w.act(
        json!({"do": "file_name", "id": a, "item": "p:Report", "name": "Renamed", "note": "a line"}),
    );
    assert!(ok, "{r}");
    let p = w.item(&a, "p:Renamed");
    assert_eq!(
        (&p["url"], &p["ask"], &p["by"], &p["note"]),
        (
            &json!(url),
            &json!(true),
            &json!("session-one"),
            &json!("a line")
        )
    );
    assert_eq!(w.item(&a, "p:Report"), Value::Null);
    // (a name another page has, told apart as the record tells names apart: refused, both as they were)
    w.page(&a, "https://example.invalid/other", "Straße", "", NOW);
    let (ok, r) = w.act(
        json!({"do": "file_name", "id": a, "item": "p:Renamed", "name": "STRASSE", "note": ""}),
    );
    assert!(!ok, "{r}");
    assert_eq!(w.item(&a, "p:Renamed")["url"], url);
    // (moved: one row, in the other matter only, as it was)
    let (ok, r) = w.act(json!({"do": "file_move", "id": a, "item": "p:Renamed", "to": b}));
    assert!(ok, "{r}");
    let p = w.item(&b, "p:Renamed");
    assert_eq!(
        (&p["url"], &p["ask"], &p["by"], &p["note"]),
        (
            &json!(url),
            &json!(true),
            &json!("session-one"),
            &json!("a line")
        )
    );
    assert_eq!(w.item(&a, "p:Renamed"), Value::Null);
    // (to a matter that has a page of the address, or of the name: refused, the page where it was)
    w.page(&a, url, "Again", "", NOW);
    let (ok, r) = w.act(json!({"do": "file_move", "id": a, "item": "p:Again", "to": b}));
    assert!(!ok, "{r}");
    assert_eq!(w.item(&a, "p:Again")["url"], url);
    assert_eq!(w.list(&b)["room"]["pages"], 1);
}

#[test]
fn a_change_that_cannot_be_written_down_leaves_what_was_there() {
    let w = world("refused");
    let (a, b) = (w.d.add("Alpha"), w.d.add("Beta"));
    let url = "https://example.invalid/report";
    let id = gives(&w, &a, "wk", "report.txt", b"old").unwrap().id;
    w.page(&a, url, "Report", "", NOW);
    // (a file given again whose row cannot be written: the file that was there is there, whole, and nothing
    // waits beside it)
    refuse(&w, "rows", "UPDATE ON mf_files");
    let m = w.f.found(&a).unwrap().unwrap();
    let again = w.f.give(
        &m,
        Give {
            by: "wk".into(),
            given: "file:report.txt".into(),
            name: "report".into(),
            note: None,
            file: "report.txt".into(),
            place: Place::Bytes(b"new and longer"),
        },
    );
    assert!(again.is_err());
    assert_eq!(w.get(&a, &id).body, b"old");
    assert_eq!(w.item(&a, &id)["size"], 3);
    assert_eq!(w.copies(), std::slice::from_ref(&id));
    // (a page is not removed when what would put it back cannot be written)
    refuse(&w, "gone", "INSERT ON mf_gone");
    let r = w.d.d.matter_act(&obj(
        json!({"do": "file_drop", "id": a, "item": "p:Report"}),
    ));
    assert!(r.is_err());
    assert_eq!(w.item(&a, "p:Report")["url"], url);
    // (a page moved is one row changed once: where no row of the pages can be deleted, it is in the other matter
    // and not in this one)
    refuse(&w, "pages", "DELETE ON pages");
    let (ok, r) = w.act(json!({"do": "file_move", "id": a, "item": "p:Report", "to": b}));
    assert!(ok, "{r}");
    assert_eq!(w.item(&a, "p:Report"), Value::Null);
    assert_eq!(w.item(&b, "p:Report")["url"], url);
    // (a new file whose row cannot be written: said as a failure, and none of its bytes left)
    refuse(&w, "new_rows", "INSERT ON mf_files");
    let mut req = Req::new(
        "POST",
        &format!("/api/file?id={a}&name=report.txt"),
        "127.0.0.1",
        &[],
    );
    req.body = b"the person's own".to_vec();
    assert_eq!(w.f.upload(&req).status, 503);
    assert_eq!(w.copies(), std::slice::from_ref(&id));
}

#[test]
fn a_page_behind_another_of_its_name_keeps_its_line_and_its_pin() {
    let w = world("shadow-marks");
    let (a, b) = (w.d.add("Alpha"), w.d.add("Beta"));
    w.page(&a, "https://example.invalid/a", "Report", "", NOW);
    w.page(&b, "https://example.invalid/b", "Report", "", NOW);
    assert!(
        w.act(
            json!({"do": "file_name", "id": b, "item": "p:Report", "name": "Report",
                     "note": "Beta's line"})
        )
        .0
    );
    assert!(
        w.act(json!({"do": "file_pin", "id": b, "item": "p:Report", "on": true}))
            .0
    );
    assert!(w.d.m.set(&b, None, None, Some(&a), None).unwrap());
    // (Alpha's own page of that name stands before it, with no line and no pin of its own)
    let page = w.item(&a, "p:Report");
    assert_eq!(
        (&page["url"], &page["note"], &page["pin"]),
        (
            &json!("https://example.invalid/a"),
            &json!(""),
            &json!(false)
        )
    );
    assert!(w.d.m.set(&b, None, None, Some(""), None).unwrap());
    let page = w.item(&b, "p:Report");
    assert_eq!(
        (&page["url"], &page["note"], &page["pin"]),
        (
            &json!("https://example.invalid/b"),
            &json!("Beta's line"),
            &json!(true)
        )
    );
    // (a page that is gone: its line and pin are cleared at the next listing, as before)
    assert!(
        w.d.m
            .product_set(
                &b,
                &json!(""),
                &json!("Report"),
                Some(&json!("Report")),
                "",
                Some(NOW),
                false
            )
            .unwrap()
    );
    w.list(&b);
    w.page(&b, "https://example.invalid/b2", "Report", "", NOW);
    let page = w.item(&b, "p:Report");
    assert_eq!((&page["note"], &page["pin"]), (&json!(""), &json!(false)));
}

#[test]
fn nothing_is_read_or_deleted_by_way_of_a_link_in_place_of_the_copies_folder() {
    let w = world("store-link");
    let a = w.d.add("Alpha");
    let first = w.put(&a, "saved.txt", b"saved bytes");
    let id = first["item"]["id"].as_str().unwrap().to_string();
    let outside = w.d.dir.join("another-folder");
    std::fs::create_dir(&outside).unwrap();
    std::fs::write(outside.join(&id), b"another's bytes").unwrap();
    let parked = w.d.dir.join("parked");
    std::fs::rename(&w.f.copies, &parked).unwrap();
    std::os::unix::fs::symlink(&outside, &w.f.copies).unwrap();
    assert_eq!(w.get(&a, &id).status, 404);
    // (nothing is written by way of it either)
    let mut req = Req::new(
        "POST",
        &format!("/api/file?id={a}&name=more.txt"),
        "127.0.0.1",
        &[],
    );
    req.body = b"more".to_vec();
    assert_eq!(w.f.upload(&req).status, 503);
    assert_eq!(std::fs::read_dir(&outside).unwrap().count(), 1);
    let (ok, r) = w.act(json!({"do": "file_drop", "id": a, "item": id}));
    assert!(ok, "{r}");
    w.at(NOW + 601.0);
    w.f.sweep(w.f.now()).unwrap();
    assert_eq!(
        std::fs::read(outside.join(&id)).unwrap(),
        b"another's bytes"
    );
    assert_eq!(std::fs::read(parked.join(&id)).unwrap(), b"saved bytes");
}

#[test]
fn a_page_is_added_as_a_new_one_and_never_in_another_s_place() {
    let w = world("add-page");
    let a = w.d.add("Alpha");
    let add = |url: &str, name: &str| {
        w.act(json!({"do": "file_page", "id": a, "url": url, "name": name}))
    };
    let (ok, r) = add("https://example.invalid/one", "Straße");
    assert!(ok, "{r}");
    assert_eq!(
        (&r["item"]["id"], &r["item"]["by"], &r["item"]["ask"]),
        (&json!("p:Straße"), &json!("you"), &json!(false))
    );
    // (a name that is another's as the record tells names apart: refused in words, the page there as it was)
    for name in ["STRASSE", "straße", "Ｓｔｒａｓｓｅ", " Straße "] {
        let (ok, r) = add("https://example.invalid/two", name);
        let said = r["msg"].as_str().unwrap_or("");
        assert!(
            !ok && (said.contains("already") || said.contains("已经")),
            "{name}: {r}"
        );
    }
    // (an address that is a page already, also with a slash more; what is no whole web address)
    for url in [
        "https://example.invalid/one",
        "ftp://example.invalid/x",
        "https://u:p@example.invalid/",
        "example.invalid",
        "",
    ] {
        let (ok, r) = add(url, "Other");
        assert!(!ok, "{url}: {r}");
    }
    let (ok, r) = w.act(json!({"do": "file_page", "id": a, "url": 7, "name": "Other"}));
    assert!(!ok, "{r}");
    let (ok, r) =
        w.act(json!({"do": "file_page", "id": a, "url": "https://example.invalid/n", "name": 7}));
    assert!(!ok, "{r}");
    assert_eq!(w.list(&a)["room"]["pages"], 1);
    assert_eq!(w.item(&a, "p:Straße")["url"], "https://example.invalid/one");
    // (one with no name; a second with none is refused)
    assert!(add("https://example.invalid/bare", "").0);
    assert!(!add("https://example.invalid/bare2", "").0);
    // (twelve at most)
    for i in 0..10 {
        let (ok, r) = add(&format!("https://example.invalid/p{i}"), &format!("p{i}"));
        assert!(ok, "{i}: {r}");
    }
    let (ok, r) = add("https://example.invalid/more", "more");
    assert!(!ok, "{r}");
    assert_eq!(w.list(&a)["room"]["pages"], 12);
}

#[test]
fn a_full_list_still_takes_a_file_given_again_in_its_own_place() {
    let w = world_with(
        "full-again",
        Limits {
            files: 1,
            ..Limits::default()
        },
    );
    let a = w.d.add("Alpha");
    let first = gives(&w, &a, "wk", "report.txt", b"one").unwrap();
    let again = gives(&w, &a, "wk", "report.txt", b"two, longer").unwrap();
    assert_eq!(again.id, first.id);
    assert_eq!(w.get(&a, &first.id).body, b"two, longer");
    // (one more is not taken: another file, or the person's own of that name)
    assert!(gives(&w, &a, "wk", "other.txt", b"x").is_err());
    assert_eq!(w.put(&a, "report.txt", b"x")["ok"], false);
    assert_eq!(w.list(&a)["room"]["files"], 1);
}

// ---------- what the second independent review found (its probes, turned round) ----------

#[test]
fn a_file_handed_in_from_the_folder_of_a_merged_matter_is_listed_there_as_that_one_s() {
    let w = world("merge-handin");
    let (_, a) = w.repo("alpha", &[("notes.txt", "alpha")]);
    let (repo, b) = w.repo("beta", &[("notes.txt", "beta")]);
    assert!(w.d.m.set(&b, None, None, Some(&a), None).unwrap());
    let none = obj(json!({}));
    let p = Path::new(&repo).join("notes.txt");
    hand("session-b", &p, None, "", "", &repo);
    assert!(w.f.look(&none).is_empty());
    let id = w.ids(&a).pop().unwrap();
    let item = w.item(&a, &id);
    assert_eq!(
        (&item["where"], &item["path"], &item["there"]),
        (&json!("folder"), &json!("notes.txt"), &json!(true))
    );
    assert!(w.copies().is_empty());
    assert_eq!(w.get(&a, &id).body, b"beta");
    std::fs::write(&p, "beta edited").unwrap();
    assert_eq!(w.get(&a, &id).body, b"beta edited");
    // (handed in again: the same thing, in its place)
    hand("session-b", &p, None, "", "", &repo);
    assert!(w.f.look(&none).is_empty());
    assert_eq!(w.ids(&a), std::slice::from_ref(&id));
    // (the two parted: it is the file of the matter in whose folder it lies)
    assert!(w.d.m.set(&b, None, None, Some(""), None).unwrap());
    assert!(w.ids(&a).is_empty());
    assert_eq!(w.ids(&b), std::slice::from_ref(&id));
    assert_eq!(w.get(&b, &id).body, b"beta edited");
}

#[test]
fn what_puts_a_file_of_a_folder_back_follows_it_when_the_matters_are_parted() {
    let w = world("part-undo");
    let (_, a) = w.repo("alpha", &[("notes.txt", "alpha")]);
    let (_, b) = w.repo("beta", &[("notes.txt", "beta")]);
    let (ok, r) = w.act(json!({"do": "file_ref", "id": b, "path": "notes.txt"}));
    assert!(ok, "{r}");
    let id = r["item"]["id"].as_str().unwrap().to_string();
    assert!(w.d.m.set(&b, None, None, Some(&a), None).unwrap());
    let (ok, r) = w.act(json!({"do": "file_drop", "id": a, "item": id}));
    assert!(ok, "{r}");
    assert!(w.d.m.set(&b, None, None, Some(""), None).unwrap());
    // (not into the matter in whose folder it never lay; into its own)
    let (ok, no) = w.act(json!({"do": "file_back", "id": a, "undo": r["undo"]}));
    assert_eq!(
        (ok, &no["msg"]),
        (false, &json!("它所在的那件事已经不在这件事里了，放不回来"))
    );
    let (ok, back) = w.act(json!({"do": "file_back", "id": b, "undo": r["undo"]}));
    assert!(ok, "{back}");
    assert!(w.ids(&a).is_empty());
    assert_eq!(w.ids(&b), std::slice::from_ref(&id));
    assert_eq!(w.get(&b, &id).body, b"beta");
}

#[test]
fn a_page_behind_another_is_not_changed_by_adding_and_counts_as_the_record_counts() {
    let w = world("shadow-add");
    let (a, b, c) = (w.d.add("Alpha"), w.d.add("Beta"), w.d.add("Gamma"));
    let url = "https://example.invalid/beta";
    w.page(&a, "https://example.invalid/alpha", "Report", "", NOW - 1.0);
    assert!(
        w.d.m
            .product_set(
                &b,
                &json!(url),
                &json!("Report"),
                None,
                "session-b",
                Some(NOW),
                true
            )
            .unwrap()
    );
    assert!(w.d.m.set(&b, None, None, Some(&a), None).unwrap());
    assert_eq!(w.ids(&a), ["p:Report"]);
    // (its address is a page of the family already, though not one the list shows: refused, the page as it was)
    let (ok, r) = w.act(json!({"do": "file_page", "id": a, "name": "New", "url": url}));
    assert_eq!(
        (ok, &r["msg"]),
        (false, &json!("这件事已经有这个地址的页面了")),
        "{r}"
    );
    // (ten more: eleven shown, twelve in all, which is what the record counts)
    for i in 1..=10 {
        w.page(
            &a,
            &format!("https://example.invalid/{i}"),
            &format!("Page {i}"),
            "",
            NOW,
        );
    }
    w.page(&c, "https://example.invalid/move", "Move", "", NOW);
    let room = w.list(&a)["room"].clone();
    assert_eq!(
        (&room["pages"], &room["pages_all"]),
        (&json!(11), &json!(12))
    );
    let behind = |r: &Value| {
        let said = r["msg"].as_str().unwrap_or("");
        said.contains("behind another") || said.contains("挡在后面")
    };
    let (ok, r) = w.act(
        json!({"do": "file_page", "id": a, "name": "Page 12", "url": "https://example.invalid/12"}),
    );
    assert!(!ok && behind(&r), "{r}");
    let (ok, r) = w.act(json!({"do": "file_move", "id": c, "item": "p:Move", "to": a}));
    assert!(!ok && behind(&r), "{r}");
    assert_eq!(w.ids(&c), ["p:Move"]);
    // (parted again: the page that stood behind is as its session gave it, still waiting for the person's word)
    assert!(w.d.m.set(&b, None, None, Some(""), None).unwrap());
    let p = w.item(&b, "p:Report");
    assert_eq!(
        (&p["url"], &p["by"], &p["ask"]),
        (&json!(url), &json!("session-b"), &json!(true))
    );
}

#[test]
fn wherever_a_file_given_again_stops_its_row_names_bytes_that_are_whole() {
    use sturnus_deck::files::store::{id_used, unused_id};
    let w = world("copy-names");
    let a = w.d.add("Alpha");
    let id = gives(&w, &a, "wk", "report.txt", b"old").unwrap().id;
    assert_eq!(w.copies(), std::slice::from_ref(&id));
    // (given again: the bytes under a new name, the row pointed at them, the copy before gone)
    assert_eq!(
        gives(&w, &a, "wk", "report.txt", b"new and longer")
            .unwrap()
            .id,
        id
    );
    let copies = w.copies();
    assert_eq!(copies.len(), 1, "{copies:?}");
    assert_ne!(copies[0], id);
    // (the name of a copy a row names is in use, whether or not the bytes lie there)
    let aside = w.d.dir.join("aside");
    std::fs::rename(w.f.copies.join(&copies[0]), &aside).unwrap();
    assert!(
        w.d.book
            .read(|c| id_used(c, &w.f.copies, &copies[0]))
            .unwrap()
    );
    std::fs::rename(&aside, w.f.copies.join(&copies[0])).unwrap();
    assert_eq!(w.get(&a, &id).body, b"new and longer");
    // (a change that stopped with its bytes written and no row pointed at them, or with the row pointed elsewhere
    // and the copy before not yet deleted: bytes no row names. The row names the bytes it has, whole, in a deck
    // started again; the others go an hour after)
    let lone = w.d.book.read(|c| unused_id(c, &w.f.copies)).unwrap();
    let t = w.f.stage_bytes(&lone, b"no row names these").unwrap();
    w.f.settle(&t, &lone).unwrap();
    let again = made(&w.d, &w.clock, Limits::default());
    assert_eq!(again.list(&a).unwrap().unwrap()["items"][0]["size"], 14);
    assert_eq!(w.get(&a, &id).body, b"new and longer");
    again.sweep(again.now()).unwrap();
    assert_eq!(w.copies().len(), 2);
    std::fs::File::options()
        .write(true)
        .open(w.f.copies.join(&lone))
        .unwrap()
        .set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(7200))
        .unwrap();
    again.sweep(again.now()).unwrap();
    assert_eq!(w.copies(), copies);
    // (removed and put back, it is read by the name its row has; put away, that copy goes)
    let (ok, r) = w.act(json!({"do": "file_drop", "id": a, "item": id}));
    assert!(ok, "{r}");
    let (ok, r) = w.act(json!({"do": "file_back", "id": a, "undo": r["undo"]}));
    assert!(ok, "{r}");
    assert_eq!(w.get(&a, &id).body, b"new and longer");
    let (ok, r) = w.act(json!({"do": "file_drop", "id": a, "item": id}));
    assert!(ok, "{r}");
    // (while it may be put back, the name of its copy is in use, whether or not the bytes lie there)
    let aside = w.d.dir.join("aside");
    std::fs::rename(w.f.copies.join(&copies[0]), &aside).unwrap();
    assert!(
        w.d.book
            .read(|c| id_used(c, &w.f.copies, &copies[0]))
            .unwrap()
    );
    std::fs::rename(&aside, w.f.copies.join(&copies[0])).unwrap();
    w.at(NOW + 601.0);
    w.f.sweep(w.f.now()).unwrap();
    assert!(w.copies().is_empty(), "{:?}", w.copies());
}

#[test]
fn a_page_s_line_and_pin_go_with_it_or_nothing_changes() {
    let w = world("marks-with");
    let (a, b) = (w.d.add("Alpha"), w.d.add("Beta"));
    let url = "https://example.invalid/report";
    w.page(&a, url, "Report", "", NOW);
    assert!(
        w.act(
            json!({"do": "file_name", "id": a, "item": "p:Report", "name": "Report",
                     "note": "keep this"})
        )
        .0
    );
    assert!(
        w.act(json!({"do": "file_pin", "id": a, "item": "p:Report", "on": true}))
            .0
    );
    // (moved and renamed with them)
    let (ok, r) = w.act(json!({"do": "file_move", "id": a, "item": "p:Report", "to": b}));
    assert!(ok, "{r}");
    let (ok, r) = w.act(
        json!({"do": "file_name", "id": b, "item": "p:Report", "name": "Renamed", "note": "keep this"}),
    );
    assert!(ok, "{r}");
    let p = w.item(&b, "p:Renamed");
    assert_eq!(
        (&p["url"], &p["note"], &p["pin"]),
        (&json!(url), &json!("keep this"), &json!(true))
    );
    let marks = || {
        w.d.book
            .read(|c| Ok(c.query_row("SELECT COUNT(*) FROM mf_marks", [], |r| r.get::<_, i64>(0))?))
            .unwrap()
    };
    assert_eq!(marks(), 1);
    // (where they cannot be written: the page stays where it was, under its name, with them)
    refuse(&w, "marks", "INSERT ON mf_marks");
    for act in [
        json!({"do": "file_move", "id": b, "item": "p:Renamed", "to": a}),
        json!({"do": "file_name", "id": b, "item": "p:Renamed", "name": "Other", "note": "keep this"}),
    ] {
        let done = w.d.d.matter_act(&obj(act.clone()));
        // (an error, and said as one: not the words for a name that is taken)
        assert!(done.is_err(), "{act}");
        let p = w.item(&b, "p:Renamed");
        assert_eq!(
            (&p["url"], &p["note"], &p["pin"]),
            (&json!(url), &json!("keep this"), &json!(true)),
            "{act}"
        );
        assert!(w.ids(&a).is_empty(), "{act}");
        assert_eq!(marks(), 1, "{act}");
    }
    // (and a page put back comes with them, or does not come)
    let (ok, r) = w.act(json!({"do": "file_drop", "id": b, "item": "p:Renamed"}));
    assert!(ok, "{r}");
    let back = json!({"do": "file_back", "id": b, "undo": r["undo"]});
    assert!(w.d.d.matter_act(&obj(back.clone())).is_err());
    assert!(w.ids(&b).is_empty());
    w.d.book
        .tx(|c| Ok(c.execute_batch("DROP TRIGGER refuse_marks")?))
        .unwrap();
    let (ok, r) = w.act(back);
    assert!(ok, "{r}");
    let p = w.item(&b, "p:Renamed");
    assert_eq!(
        (&p["url"], &p["note"], &p["pin"]),
        (&json!(url), &json!("keep this"), &json!(true))
    );
}

#[test]
fn an_id_is_not_taken_for_used_by_what_lies_where_a_link_leads() {
    use sturnus_deck::files::store::id_used;
    let w = world("lookup-link");
    let a = w.d.add("Alpha");
    let kept = w.put(&a, "x.txt", b"x");
    let kept = kept["item"]["id"].as_str().unwrap().to_string();
    let used = |n: &str| w.d.book.read(|c| id_used(c, &w.f.copies, n)).unwrap();
    // (a name that lies in the folder of the copies, of no row: in use)
    std::fs::write(
        w.f.copies.join("f-0123abcd"),
        "of a change that did not end",
    )
    .unwrap();
    assert!(used("f-0123abcd") && used(&kept) && !used("f-00001111"));
    let outside = w.d.dir.join("other-files");
    std::fs::create_dir(&outside).unwrap();
    std::fs::write(outside.join("f-00001111"), "another's").unwrap();
    std::fs::rename(&w.f.copies, w.d.dir.join("parked")).unwrap();
    std::os::unix::fs::symlink(&outside, &w.f.copies).unwrap();
    // (what lies where the link leads is not asked; what a row names is in use whatever the folder is)
    assert!(!used("f-00001111") && used(&kept));
}

// ---------- what the third review left as leads ----------

#[test]
fn a_file_that_lies_in_two_folders_of_a_family_has_one_row() {
    let w = world("nested");
    let (outer, a) = w.repo("alpha", &[("readme.md", "alpha")]);
    // (a repository inside another's tree is the outer one's by its folder: the inner matter is one that is named)
    let inner = w.d.repo("alpha/inner", &[("notes.txt", "inner")]);
    let b = w.d.repo_matter(&inner, "Nested");
    let none = obj(json!({}));
    let p = Path::new(&inner).join("notes.txt");
    // (before the merge: the inner matter's own file)
    hand("session-b", &p, None, "", "Nested", &inner);
    assert!(w.f.look(&none).is_empty());
    let id = w.ids(&b).pop().unwrap();
    assert_eq!(w.item(&b, &id)["path"], "notes.txt");
    // (merged into the matter whose folder holds its folder: handed in again, it is that row, not one more)
    assert!(w.d.m.set(&b, None, None, Some(&a), None).unwrap());
    hand("session-b", &p, None, "", "Nested", &inner);
    assert!(w.f.look(&none).is_empty());
    assert_eq!(w.ids(&a), std::slice::from_ref(&id));
    assert_eq!(w.item(&a, &id)["path"], "notes.txt");
    // (one nobody listed before: the matter's own folder first)
    let q = Path::new(&inner).join("more.txt");
    std::fs::write(&q, "more").unwrap();
    hand("session-b", &q, None, "", "", &outer);
    assert!(w.f.look(&none).is_empty());
    let more = w.ids(&a).into_iter().find(|i| *i != id).unwrap();
    assert_eq!(w.item(&a, &more)["path"], "inner/more.txt");
    assert!(w.copies().is_empty());
}

#[test]
fn a_file_of_a_folder_stays_its_matter_s_through_a_chain_of_merges() {
    let w = world("chain");
    let (_, a) = w.repo("alpha", &[("notes.txt", "alpha")]);
    let (repo, b) = w.repo("beta", &[("notes.txt", "beta")]);
    let c = w.d.add("Gamma");
    let (ok, r) = w.act(json!({"do": "file_ref", "id": b, "path": "notes.txt"}));
    assert!(ok, "{r}");
    let id = r["item"]["id"].as_str().unwrap().to_string();
    assert!(w.d.m.set(&b, None, None, Some(&a), None).unwrap());
    assert!(w.d.m.set(&a, None, None, Some(&c), None).unwrap());
    // (read in its own folder from the matter the chain ends in; a session's file there is listed as its matter's)
    assert_eq!(w.get(&c, &id).body, b"beta");
    let p = Path::new(&repo).join("more.txt");
    std::fs::write(&p, "more").unwrap();
    hand("session-b", &p, None, "", "", &repo);
    assert!(w.f.look(&obj(json!({}))).is_empty());
    assert_eq!(w.ids(&c).len(), 2);
    assert!(w.copies().is_empty());
    // (one removed there, then the middle matter parted from the end: the files, and what puts one back, go with
    // the matter in whose folder they lie)
    let (ok, r) = w.act(json!({"do": "file_drop", "id": c, "item": id}));
    assert!(ok, "{r}");
    assert!(w.d.m.set(&a, None, None, Some(""), None).unwrap());
    assert!(w.ids(&c).is_empty());
    let (ok, back) = w.act(json!({"do": "file_back", "id": a, "undo": r["undo"]}));
    assert!(ok, "{back}");
    assert_eq!(w.ids(&a).len(), 2);
    assert!(w.d.m.set(&b, None, None, Some(""), None).unwrap());
    assert!(w.ids(&a).is_empty());
    assert_eq!(w.ids(&b).len(), 2);
    assert_eq!(w.get(&b, &id).body, b"beta");
}

// ---------- what the review of the page and the tests asked for ----------

#[test]
fn a_file_removed_can_be_put_back_however_old_its_copy_is() {
    let w = world("old-undo");
    let a = w.d.add("Alpha");
    let id = gives(&w, &a, "wk", "report.txt", b"old").unwrap().id;
    gives(&w, &a, "wk", "report.txt", b"given again").unwrap();
    let copies = w.copies();
    assert_eq!(copies.len(), 1);
    assert_ne!(copies[0], id);
    // (its copy written two hours ago)
    std::fs::File::options()
        .write(true)
        .open(w.f.copies.join(&copies[0]))
        .unwrap()
        .set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(7200))
        .unwrap();
    let (ok, r) = w.act(json!({"do": "file_drop", "id": a, "item": id}));
    assert!(ok, "{r}");
    // (the part's own pass, a minute later: the copy of what may be put back is in use, and stays)
    w.at(NOW + 60.0);
    w.f.sweep(w.f.now()).unwrap();
    let (ok, back) = w.act(json!({"do": "file_back", "id": a, "undo": r["undo"]}));
    assert!(ok, "{back}");
    assert_eq!(w.get(&a, &id).body, b"given again");
}

#[test]
fn what_was_removed_in_one_matter_is_not_put_back_into_another() {
    let w = world("undo-other");
    let (a, b) = (w.d.add("Alpha"), w.d.add("Beta"));
    let kept = w.put(&a, "x.txt", b"x")["item"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    w.page(&a, "https://example.invalid/x", "Report", "", NOW);
    for item in [kept.as_str(), "p:Report"] {
        let (ok, r) = w.act(json!({"do": "file_drop", "id": a, "item": item}));
        assert!(ok, "{item}: {r}");
        let (ok, no) = w.act(json!({"do": "file_back", "id": b, "undo": r["undo"]}));
        assert_eq!(
            (ok, &no["msg"]),
            (false, &json!("它所在的那件事已经不在这件事里了，放不回来")),
            "{item}"
        );
        assert!(w.ids(&b).is_empty(), "{item}");
        let (ok, back) = w.act(json!({"do": "file_back", "id": a, "undo": r["undo"]}));
        assert!(ok, "{item}: {back}");
    }
    assert_eq!(w.ids(&a).len(), 2);
}

// ---------- a copy in the person's Drive ----------

/// A thing in the made-up Drive.
#[derive(Clone, Debug, Default)]
struct Thing {
    id: String,
    title: String,
    parent: String,
    mime: String,
    body: Vec<u8>,
    trashed: bool,
    /// who can see it beside its owner, as the connector tells them
    who: Vec<Value>,
}

/// A Drive of the test's own, behind a made-up Claude Code that carries out what it is asked for as the real one does
/// (the shapes and the words are those of real runs), and a made-up browser. Nothing real is started.
#[derive(Default)]
struct Sky {
    things: Vec<Thing>,
    /// the runs, each as the tools it was asked to call
    runs: Vec<String>,
    /// how the connector stands: `connected`
    status: &'static str,
    /// so many runs in which the model calls nothing
    idle: usize,
    /// the model changes what it was given
    bent: bool,
    /// how a run in which a file is sent goes wrong, or one in which a folder is made (`folder …`) (`Cloud::calls`)
    astray: &'static str,
    /// what lies in a folder that is in the trash does not say so yet
    behind: bool,
    /// in which folder a thing lies is not told
    adrift: bool,
    /// what every question about a thing itself is answered with
    blind: &'static str,
    /// what a new thing is refused with
    refuse: &'static str,
    /// the run itself fails
    broken: bool,
    /// who can see a thing is not told
    mute: bool,
    /// who can see what is made now, beside its owner
    guests: Vec<Value>,
    browser: bool,
    /// what the browser prints; None where it fails
    pdf: Option<Vec<u8>>,
    printed: Vec<(String, Vec<u8>)>,
}

struct Cloud {
    sky: Mutex<Sky>,
    /// (so many prints and runs are let by, and the next one waits: what is on its way stands still there)
    gate: (Mutex<usize>, std::sync::Condvar),
}

impl Cloud {
    fn with<T>(&self, f: impl FnOnce(&mut Sky) -> T) -> T {
        f(&mut self.sky.lock().unwrap())
    }

    fn let_by(&self, n: usize) {
        *self.gate.0.lock().unwrap() = n;
        self.gate.1.notify_all();
    }

    fn pass(&self) {
        let left = self.gate.0.lock().unwrap();
        let mut left = self.gate.1.wait_while(left, |n| *n == 0).unwrap();
        *left -= usize::from(*left < usize::MAX);
    }

    /// The runs since the last time this was asked.
    fn runs(&self) -> Vec<String> {
        self.with(|s| std::mem::take(&mut s.runs))
    }

    /// Everything in it: title, the title of what it lies in, and what it is.
    fn tree(&self) -> Vec<(String, String, String)> {
        self.with(|s| {
            let of = |id: &str| s.things.iter().find(|t| t.id == id);
            let short = |m: &str| m.rsplit(['/', '.']).next().unwrap().to_string();
            s.things
                .iter()
                .map(|t| {
                    let parent = of(&t.parent).map_or(String::new(), |p| p.title.clone());
                    (t.title.clone(), parent, short(&t.mime))
                })
                .collect()
        })
    }

    fn thing(&self, title: &str, f: impl Fn(&mut Thing)) {
        self.with(|s| f(s.things.iter_mut().find(|t| t.title == title).unwrap()));
    }
}

impl Sky {
    /// What the connector answers, and whether it calls that an error.
    fn answer(&mut self, call: &Call, input: &Value, dir: &Path) -> (String, bool) {
        let text = |k: &str| input[k].as_str().unwrap_or("").to_string();
        let gone = ("Entity not found.".to_string(), true);
        let find = |id: &str| self.things.iter().find(|t| t.id == id);
        // (what lies in a folder that is in the trash is in the trash, and says so, some seconds later)
        let trashed = |t: &Thing| {
            let way = std::iter::successors(Some(t), |t| find(&t.parent).filter(|_| !self.behind));
            way.take(9).any(|t| t.trashed)
        };
        let meta = |t: &Thing| {
            let made = t.mime.strip_prefix("application/vnd.google-apps.");
            let size = if made.is_some() { 1 } else { t.body.len() };
            let link = match made {
                Some("document") => format!("https://docs.google.com/document/d/{}/edit", t.id),
                Some("spreadsheet") => {
                    format!("https://docs.google.com/spreadsheets/d/{}/edit", t.id)
                }
                _ => format!("https://drive.google.com/file/d/{}/view", t.id),
            };
            let mut v = json!({"id": t.id, "title": t.title, "mimeType": t.mime, "parentId": t.parent,
                               "trashed": trashed(t), "owner": "person@example.invalid",
                               "fileSize": size.to_string(),
                               "viewUrl": format!("{link}?usp=drivesdk&ouid=10001")});
            if self.adrift {
                v.as_object_mut().unwrap().shift_remove("parentId");
            }
            v
        };
        match call.tool {
            "get_file_metadata" if !self.blind.is_empty() => (self.blind.into(), true),
            "get_file_metadata" => {
                find(&text("fileId")).map_or(gone, |t| (meta(t).to_string(), false))
            }
            "get_file_permissions" => {
                let Some(t) = find(&text("fileId")) else {
                    return gone;
                };
                if self.mute {
                    return ("The caller does not have permission".into(), true);
                }
                let mut all = vec![
                    json!({"id": "owner-1", "role": "owner", "type": "user", "displayName": "Person",
                           "emailAddress": "person@example.invalid"}),
                ];
                all.extend(t.who.iter().cloned());
                (json!({"permissions": all}).to_string(), false)
            }
            "create_file" => {
                if !self.refuse.is_empty() {
                    return (self.refuse.into(), false);
                }
                let parent = text("parentId");
                if !parent.is_empty() && find(&parent).is_none() {
                    return gone;
                }
                let mut mime = text("contentMimeType");
                let mut body = vec![];
                if input["base64Content"].is_string() {
                    // (the bytes are taken by their place, only from the run's own folder and only as they were named)
                    let all = text("base64Content");
                    let (digest, path) = all
                        .strip_prefix("sha256:")
                        .and_then(|r| r.split_once(':'))
                        .unwrap();
                    let path = Path::new(path);
                    assert!(path.starts_with(dir.canonicalize().unwrap()), "{path:?}");
                    body = std::fs::read(path).unwrap();
                    use sha2::Digest;
                    let own = sha2::Sha256::digest(&body);
                    let own: String = own.iter().map(|b| format!("{b:02x}")).collect();
                    assert_eq!(digest, own);
                    if input["disableConversionToGoogleType"] != true {
                        let table = mime == "text/csv";
                        let made = if table { "spreadsheet" } else { "document" };
                        mime = format!("application/vnd.google-apps.{made}");
                    }
                }
                let t = Thing {
                    id: format!("made-{:04}", self.things.len() + 1),
                    title: text("title"),
                    parent,
                    mime,
                    body,
                    who: self.guests.clone(),
                    ..Thing::default()
                };
                let told = meta(&t).to_string();
                self.things.push(t);
                (told, false)
            }
            other => panic!("{other} is not what a copy takes"),
        }
    }
}

impl Outside for Cloud {
    fn claude(&self) -> bool {
        true
    }

    fn calls(&self, calls: &[Call], dir: &Path) -> anyhow::Result<Vec<String>> {
        self.pass();
        self.with(|s| {
            let tools: Vec<&str> = calls.iter().map(|c| c.tool).collect();
            s.runs.push(tools.join(" + "));
            if s.broken {
                anyhow::bail!("exit status 1: no space left");
            }
            let on = s.status == "connected";
            let named = |c: &Call| format!("mcp__claude_ai_Google_Drive__{}", c.tool);
            let tools: Vec<String> = calls.iter().filter(|_| on).map(named).collect();
            let servers = match s.status {
                "" => json!([]),
                status => json!([{"name": "claude.ai Google Drive", "status": status}]),
            };
            let mut out = vec![
                json!({"type": "system", "subtype": "init", "tools": tools, "mcp_servers": servers}),
            ];
            // (a run in which something is made can go wrong as real ones may: made twice; refused, and made when it
            // was called for again; made, and the stream cut short before the answer; made, and the run stopped for
            // taking too long; made, and answered with too little, about something else, or in words that leave it open)
            let sends = calls[0].input["base64Content"].is_string();
            let astray = match s.astray.strip_prefix("folder ") {
                Some(astray) if !sends && calls[0].tool == "create_file" => astray,
                None if sends => s.astray,
                _ => "",
            };
            let two = [calls[0].clone(), calls[0].clone()];
            let calls = match astray {
                "twice" | "again" => &two,
                _ => calls,
            };
            if on && s.idle == 0 {
                for (i, c) in calls.iter().enumerate() {
                    let (mut input, key) = (c.input.clone(), format!("toolu_{i}"));
                    if s.bent {
                        input["fields"] = json!("all");
                    }
                    out.push(json!({"type": "assistant", "message": {"content": [
                        {"type": "tool_use", "id": key, "name": named(c), "input": input}]}}));
                    let (mut text, mut bad) = match astray {
                        "again" if i == 0 => ("Nothing was uploaded: x".to_string(), true),
                        _ => s.answer(c, &input, dir),
                    };
                    match astray {
                        "late" => anyhow::bail!("took longer than 120 s"),
                        "cut" => return Ok(out.iter().map(Value::to_string).collect()),
                        "bare" => {
                            let all: Value = serde_json::from_str(&text).unwrap();
                            text = json!({"id": all["id"], "viewUrl": all["viewUrl"]}).to_string();
                        }
                        "other" => {
                            let mut all: Value = serde_json::from_str(&text).unwrap();
                            all["mimeType"] = json!("image/png");
                            text = all.to_string();
                        }
                        "words" => {
                            (text, bad) = ("MCP error -32001: Request timed out".into(), true)
                        }
                        _ => {}
                    }
                    let bad = if bad { json!(true) } else { Value::Null };
                    out.push(json!({"type": "user", "message": {"content": [
                        {"type": "tool_result", "tool_use_id": key, "content": text, "is_error": bad}]}}));
                }
            }
            s.idle = s.idle.saturating_sub(1);
            out.push(json!({"type": "result", "subtype": "success", "is_error": false, "result": "done"}));
            Ok(out.iter().map(Value::to_string).collect())
        })
    }

    fn browser(&self) -> Option<String> {
        self.with(|s| s.browser.then(|| "/made-up/browser".to_string()))
    }

    fn print(&self, browser: &str, title: &str, html: &[u8], dir: &Path) -> Result<Vec<u8>, No> {
        self.pass();
        assert!(browser == "/made-up/browser" && dir.is_dir());
        self.with(|s| {
            s.printed.push((title.to_string(), html.to_vec()));
            let why = ("没有打成 PDF：x", "It was not printed as a PDF: x");
            s.pdf.clone().ok_or((why.0.into(), why.1.into()))
        })
    }
}

/// A world whose part can save to a Drive: the made-up one.
fn world_and_cloud(tag: &str) -> (W, Arc<Cloud>) {
    let mut w = world(tag);
    let cloud = Arc::new(Cloud {
        sky: Mutex::new(Sky {
            status: "connected",
            browser: true,
            pdf: Some(b"%PDF-1.4 printed".to_vec()),
            ..Sky::default()
        }),
        gate: (Mutex::new(usize::MAX), std::sync::Condvar::new()),
    });
    w._env
        .unset("STURNUS_DRY")
        .set("STURNUS_CACHE", w.d.at("cache"));
    w.f = w.f.clone().saving(cloud.clone());
    let f = Arc::new(w.f.clone()) as Arc<dyn api::Files>;
    w.d.d.files.set(Some(f));
    (w, cloud)
}

impl W {
    fn put_one(&self, id: &str, name: &str, bytes: &[u8]) -> String {
        let r = self.put(id, name, bytes);
        r["item"]["id"].as_str().unwrap().to_string()
    }

    /// The button pressed, on the version of the file that the list tells where MORE names none: whether it was taken,
    /// and what was said.
    fn press(&self, id: &str, item: &str, more: Value) -> (bool, Value) {
        let mut b = json!({"do": "file_drive", "id": id, "item": item});
        let more = obj(more);
        if !more.contains_key("off") {
            b["of"] = self.item(id, item)["drive"]["of"].clone();
        }
        b.as_object_mut().unwrap().extend(more);
        self.act(b)
    }

    /// What the list says of the item's copy once nothing is on its way.
    fn settled(&self, id: &str, item: &str) -> Value {
        for _ in 0..1000 {
            let d = self.item(id, item)["drive"].clone();
            let stand = d["job"]["stand"].as_str().unwrap_or("").to_string();
            if !["waits", "prints", "looks", "makes", "sends"].contains(&stand.as_str()) {
                return d;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("the copy is still on its way");
    }

    /// Put away: what there was to say of the last copy of the item, or of the one of this ID.
    fn read(&self, id: &str, item: &str, job: Option<Value>) {
        let job = job.unwrap_or_else(|| self.item(id, item)["drive"]["job"]["id"].clone());
        assert!(job.is_string() && self.press(id, item, json!({"off": job})).0);
    }

    /// The button pressed, and waited for. (Without the versions of the file, which are the deck's own.)
    fn save(&self, id: &str, item: &str, more: Value) -> Value {
        let (ok, r) = self.press(id, item, more);
        assert!(ok, "{r}");
        no_version(self.settled(id, item))
    }
}

/// What the list says of an item and Drive, without which version of it that is about, and which copy.
fn no_version(mut d: Value) -> Value {
    let all = d.as_object_mut().unwrap();
    assert!(all.shift_remove("of").is_some_and(|v| v != ""));
    if let Some(j) = all.get_mut("job").and_then(Value::as_object_mut) {
        for k in ["of", "id"] {
            assert!(j.shift_remove(k).is_some_and(|v| v != ""), "{k}");
        }
    }
    d
}

const LOOK: &str = "get_file_metadata + get_file_permissions";
const LOOK_TWO: &str =
    "get_file_metadata + get_file_permissions + get_file_metadata + get_file_permissions";

#[test]
fn a_copy_lies_in_the_matter_s_own_folder_in_drive_and_the_next_beside_it() {
    let (w, cloud) = world_and_cloud("drive");
    let a = w.d.add("Alpha");
    let id = w.put_one(&a, "周报.md", b"# the week\n");
    assert_eq!(
        no_version(w.item(&a, &id)["drive"].clone()),
        json!({"forms": ["google", "raw"]})
    );
    // (with no word of what as: its best form. The two folders are made, and the document in the second, once it is
    // known who can see that)
    let nobody = json!({"people": 0, "groups": 0, "domain": false, "all": false, "key": "0"});
    assert_eq!(
        w.save(&a, &id, json!({})),
        json!({"forms": ["google", "raw"], "copy": {
            "at": NOW, "form": "google", "name": "周报", "who": nobody, "old": false,
            "link": "https://docs.google.com/document/d/made-0003/edit",
            "folder": "https://drive.google.com/drive/folders/made-0002"}})
    );
    assert_eq!(
        cloud.runs(),
        ["create_file", "create_file", LOOK, "create_file"]
    );
    let of = |a: &str, b: &str, c: &str| (a.to_string(), b.to_string(), c.to_string());
    assert_eq!(
        cloud.tree(),
        [
            of("Sturnus", "", "folder"),
            of("Alpha", "Sturnus", "folder"),
            of("周报", "Alpha", "document")
        ]
    );
    assert_eq!(cloud.with(|s| s.things[2].body.clone()), b"# the week\n");
    // (the next, as it is: both folders are asked after, neither is made again; with the day in its name, and the
    // time where that name was the last one's)
    let day = sturnus_base::py::day_text(NOW, false);
    let time = sturnus_base::py::day_text(NOW, true).replace(':', ".");
    let d = w.save(&a, &id, json!({"as": "raw"}));
    assert_eq!(
        (&d["copy"]["form"], &d["copy"]["name"], &d["copy"]["link"]),
        (
            &json!("raw"),
            &json!(format!("周报 {day}.md")),
            &json!("https://drive.google.com/file/d/made-0004/view")
        )
    );
    assert_eq!(cloud.runs(), [LOOK_TWO, "create_file"]);
    let d = w.save(&a, &id, json!({"as": "raw"}));
    assert_eq!(d["copy"]["name"], format!("周报 {time}.md"));
    // (another matter has a folder of its own in the same one)
    let b = w.d.add("Beta");
    let other = w.put_one(&b, "x.bin", b"\x00\x01");
    let d = w.save(&b, &other, json!({}));
    assert_eq!(
        (&d["forms"], &d["copy"]["name"]),
        (&json!(["raw"]), &json!("x.bin"))
    );
    let tree = cloud.tree();
    assert_eq!(
        tree[5..],
        [
            of("Beta", "Sturnus", "folder"),
            of("x.bin", "Beta", "octet-stream")
        ]
    );
    // (a table is made one of Google's own, which has another size than what was sent)
    let table = w.put_one(&b, "t.csv", b"a,b\n1,2\n");
    let d = w.save(&b, &table, json!({"as": "google"}));
    assert_eq!(
        (&d["job"], &d["copy"]["form"], &d["copy"]["link"]),
        (
            &json!(null),
            &json!("google"),
            &json!("https://docs.google.com/spreadsheets/d/made-0008/edit")
        )
    );
    // (nothing of any of them is left on this machine)
    assert!(!w.d.dir.join("cache/drive").exists());
}

#[test]
fn a_page_of_html_goes_as_it_looks_and_not_at_all_where_it_cannot_be_printed() {
    let (w, cloud) = world_and_cloud("drive-html");
    let a = w.d.add("Alpha");
    let page = b"<!doctype html><title>Its own</title><p>words";
    let id = w.put_one(&a, "report.html", page);
    let d = w.save(&a, &id, json!({}));
    assert_eq!(d["forms"], json!(["pdf", "raw", "google"]));
    assert_eq!(
        (&d["copy"]["form"], &d["copy"]["name"]),
        (&json!("pdf"), &json!("report.pdf"))
    );
    let (printed, sent) = cloud.with(|s| (s.printed.clone(), s.things[2].clone()));
    assert_eq!(printed, [("report".to_string(), page.to_vec())]);
    assert_eq!(
        (sent.mime.as_str(), sent.body.as_slice()),
        ("application/pdf", &b"%PDF-1.4 printed"[..])
    );
    // (one that is not printed is not saved as something else: nothing is sent, and it is said why)
    cloud.runs();
    cloud.with(|s| s.pdf = None);
    let d = w.save(&a, &id, json!({"as": "pdf"}));
    assert_eq!(
        d["job"],
        json!({"stand": "failed", "form": "pdf", "msg": "没有打成 PDF：x"})
    );
    assert_eq!(d["copy"]["name"], "report.pdf");
    // (one whose print is more than the connector takes: known only once it is printed)
    cloud.with(|s| s.pdf = Some([b"%PDF-".to_vec(), vec![b'x'; 7_600_000]].concat()));
    let d = w.save(&a, &id, json!({"as": "pdf"}));
    assert_eq!(
        d["job"]["msg"],
        "打成 PDF 有 7.6 MB，Drive 的连接器一次最多收大约 7 MB"
    );
    assert!(cloud.runs().is_empty());
    // (where there is no browser it is not offered, and refused of a page that has not heard of that)
    cloud.with(|s| s.browser = false);
    let d = w.item(&a, &id)["drive"].clone();
    assert_eq!(
        (&d["forms"], &d["unprinted"]),
        (&json!(["raw", "google"]), &json!(true))
    );
    let (ok, r) = w.press(&a, &id, json!({"as": "pdf"}));
    assert_eq!((ok, &r["msg"]), (false, &json!("这个文件不能存成这种格式")));
}

#[test]
fn a_folder_that_is_gone_or_in_the_trash_is_made_anew() {
    let (w, cloud) = world_and_cloud("drive-gone");
    let a = w.d.add("Alpha");
    let id = w.put_one(&a, "x.pdf", b"%PDF-");
    let names =
        |t: Vec<(String, String, String)>| -> Vec<String> { t.into_iter().map(|x| x.0).collect() };
    w.save(&a, &id, json!({}));
    assert_eq!(names(cloud.tree()), ["Sturnus", "Alpha", "x.pdf"]);
    // (its own in the trash: it alone, in the same one)
    cloud.thing("Alpha", |t| t.trashed = true);
    cloud.runs();
    w.save(&a, &id, json!({}));
    assert_eq!(cloud.runs(), [LOOK_TWO, "create_file", LOOK, "create_file"]);
    cloud.with(|s| {
        assert_eq!(
            (&*s.things[3].title, &*s.things[3].parent),
            ("Alpha", "made-0001")
        );
        assert_eq!(s.things[4].parent, "made-0004");
        assert_eq!(s.things.len(), 5);
    });
    // (the one it lies in in the trash, or gone: it is gone with it. It says so itself, but some seconds later; and
    // one that does not tell where it lies is not taken either)
    for (away, adrift) in [
        ("trash", false),
        ("trash of now", false),
        ("trash of now", true),
        ("gone", false),
    ] {
        let had = cloud.with(|s| {
            (s.behind, s.adrift) = (away == "trash of now", adrift);
            let i = s.things.iter().rposition(|t| t.title == "Sturnus").unwrap();
            if away == "gone" {
                s.things[i].id = "gone-for-good".into();
            } else {
                s.things[i].trashed = true;
            }
            s.things.len()
        });
        cloud.runs();
        let d = w.save(&a, &id, json!({}));
        let new = names(cloud.tree()).split_off(had);
        assert_eq!(new[..1], ["Sturnus"], "{away}");
        assert_eq!(cloud.runs()[0], LOOK_TWO, "{away}");
        if adrift {
            // (nor is one just made, whose answer does not tell where it was put)
            assert_eq!((&d["job"]["stand"], new.len()), (&json!("failed"), 2));
            cloud.with(|s| (s.behind, s.adrift) = (false, false));
            assert!(w.save(&a, &id, json!({}))["job"].is_null());
            continue;
        }
        assert!(d["job"].is_null(), "{away}: {d}");
        assert_eq!((&*new[1], new.len()), ("Alpha", 3), "{away}");
    }
    // (how it stands is not found out: nothing is saved, and none is made beside it)
    let had = cloud.with(|s| {
        s.blind = "Internal error encountered.";
        s.things.len()
    });
    let d = w.save(&a, &id, json!({}));
    let why = "没查到 Drive 里那个文件夹，所以没有存：Internal error encountered.";
    assert_eq!((&d["job"]["msg"], cloud.tree().len()), (&json!(why), had));
    cloud.with(|s| s.blind = "");
    // (one the person put somewhere else is used where it is, whatever became of the other)
    cloud.with(|s| {
        s.things.push(Thing {
            id: "elsewhere-1".into(),
            title: "Elsewhere".into(),
            ..Thing::default()
        });
        let own = s.things.iter().rposition(|t| t.title == "Alpha").unwrap();
        s.things[own].parent = "elsewhere-1".into();
        let top = s.things.iter().rposition(|t| t.title == "Sturnus").unwrap();
        s.things[top].trashed = true;
    });
    cloud.runs();
    w.save(&a, &id, json!({}));
    assert_eq!(cloud.runs(), [LOOK_TWO, "get_file_metadata", "create_file"]);
    // (what it lies in is asked after with it from then on. That in the trash: gone with it, though it does not say so
    // yet; and made anew where they lie, which is made anew itself)
    let looks = format!("{LOOK_TWO} + get_file_metadata");
    w.save(&a, &id, json!({}));
    assert_eq!(cloud.runs(), [&looks, "create_file"]);
    cloud.thing("Elsewhere", |t| t.trashed = true);
    cloud.with(|s| s.behind = true);
    let had = names(cloud.tree()).len();
    assert!(w.save(&a, &id, json!({}))["job"].is_null());
    assert_eq!(cloud.runs()[0], looks);
    let new = names(cloud.tree()).split_off(had);
    assert_eq!(
        (new.len(), &new[..2]),
        (3, &["Sturnus", "Alpha"].map(String::from)[..])
    );
    // (put into another that is in the trash at once: nor is it taken the first time it is seen there)
    cloud.with(|s| {
        let own = s.things.iter().rposition(|t| t.title == "Alpha").unwrap();
        s.things[own].parent = "elsewhere-1".into();
    });
    let had = names(cloud.tree()).len();
    assert!(w.save(&a, &id, json!({}))["job"].is_null());
    assert_eq!(names(cloud.tree()).split_off(had)[0], "Alpha");
}

/// Two matters' folders lie in the one at the top. That in the trash, and made anew for the first of them: the second's
/// lies in the old one still, in the trash with it, and is made anew too, in the new one.
#[test]
fn a_matter_s_folder_is_gone_with_the_one_at_the_top_also_after_that_was_made_anew() {
    let (w, cloud) = world_and_cloud("drive-gone-two");
    let all = ["Alpha", "Beta", "Gamma", "Delta"].map(|n| {
        let m = w.d.add(n);
        let f = w.put_one(&m, &format!("{n}.pdf"), b"%PDF-");
        w.save(&m, &f, json!({}));
        (m, f)
    });
    // (which folder the last thing lies in, and which that lies in)
    let way = || {
        cloud.with(|s| {
            let of = |id: &str| s.things.iter().find(|t| t.id == id).unwrap().clone();
            let own = of(&s.things.last().unwrap().parent);
            (own.title.clone(), own.id.clone(), of(&own.parent))
        })
    };
    let save = |n: usize| {
        let d = w.save(&all[n].0, &all[n].1, json!({}));
        assert!(d["job"].is_null(), "{d}");
        let (title, id, top) = way();
        assert_eq!(title, ["Alpha", "Beta", "Gamma", "Delta"][n]);
        assert!(!top.trashed, "{top:?}");
        (id, top)
    };
    // (the third's was put somewhere else by the person: it stays the one)
    cloud.with(|s| {
        s.things.push(Thing {
            id: "elsewhere-1".into(),
            title: "Elsewhere".into(),
            ..Thing::default()
        });
    });
    cloud.thing("Gamma", |t| t.parent = "elsewhere-1".into());
    cloud.thing("Sturnus", |t| t.trashed = true);
    let first = save(0);
    assert_eq!(save(1).1.id, first.1.id);
    assert_eq!(save(2).1.id, "elsewhere-1");
    let tops = || {
        cloud
            .tree()
            .into_iter()
            .filter(|t| t.0 == "Sturnus")
            .count()
    };
    assert_eq!(tops(), 2);
    // (the old one is taken out of the trash again: what lies in it is as it was, and none is made beside it)
    cloud.thing("Sturnus", |t| t.trashed = false);
    let old = w.item(&all[3].0, &all[3].1)["drive"]["copy"]["folder"].clone();
    let had = cloud.tree().len();
    let (id, top) = save(3);
    assert_eq!((old, top.id), (json!(folder_at(&id)), "made-0001".into()));
    assert_eq!((cloud.tree().len(), tops()), (had + 1, 2));
    // (and put there again: what lies in it is gone with it at once, before it says so itself)
    cloud.with(|s| {
        s.things[0].trashed = true;
        s.behind = true;
    });
    assert_eq!(save(3).1.id, first.1.id);
    cloud.with(|s| {
        s.things[0].trashed = false;
        s.behind = false;
    });
    let id = way().1;
    // (put by the person into the new one, which goes to the trash then: gone with it)
    cloud.with(|s| {
        let own = s.things.iter().position(|t| t.id == id).unwrap();
        s.things[own].parent = first.1.id.clone();
        let top = s.things.iter().position(|t| t.id == first.1.id).unwrap();
        s.things[top].trashed = true;
    });
    assert_ne!(save(3).0, id);
    assert_eq!(tops(), 3);
}

/// The address of a folder in Drive.
fn folder_at(id: &str) -> String {
    format!("https://drive.google.com/drive/folders/{id}")
}

#[test]
fn a_copy_others_would_see_is_made_only_on_the_person_s_word() {
    let (w, cloud) = world_and_cloud("drive-shared");
    let a = w.d.add("Alpha");
    let id = w.put_one(&a, "x.pdf", b"%PDF-");
    w.save(&a, &id, json!({}));
    let one = |id: &str, kind: &str| json!({"id": id, "role": "reader", "type": kind, "displayName": format!("N {id}")});
    let made = || cloud.with(|s| s.things.len());
    let but_names = |who: &Value| {
        let mut who = who.clone();
        assert!(who.as_object_mut().unwrap().shift_remove("names").is_some());
        who
    };
    cloud.thing("Alpha", |t| {
        t.who = vec![one("p-2", "user"), one("p-3", "group")]
    });
    let d = w.save(&a, &id, json!({}));
    let who = d["job"]["who"].clone();
    assert_eq!(
        (&d["job"]["stand"], &d["job"]["form"]),
        (&json!("asks"), &json!("raw"))
    );
    // (a group is no person: it is said to be one, and both by name)
    let mut told = who.clone();
    assert!(told["key"].take().as_str().unwrap().starts_with("1g1-"));
    assert_eq!(
        told,
        json!({"people": 1, "groups": 1, "domain": false, "all": false, "key": null, "names": ["N p-2", "N p-3"]})
    );
    assert_eq!(made(), 3);
    // (a word for others than those is none)
    let d = w.save(&a, &id, json!({"agreed": "1g1-00000000"}));
    assert_eq!((&d["job"]["stand"], made()), (&json!("asks"), 3));
    let d = w.save(&a, &id, json!({"agreed": who["key"]}));
    assert!(d["job"].is_null(), "{d}");
    assert_eq!((&d["copy"]["who"], made()), (&but_names(&who), 4));
    // (kept: the next is not asked about, until it is others who see it)
    let d = w.save(&a, &id, json!({}));
    assert!(d["job"].is_null() && made() == 5, "{d}");
    cloud.thing("Alpha", |t| t.who[1] = one("p-4", "user"));
    let d = w.save(&a, &id, json!({}));
    assert_eq!((&d["job"]["stand"], made()), (&json!("asks"), 5));
    // (it is those of before again by the time the person answers: their word is for the ones they were asked about,
    // and the one they gave before was over with that question)
    let others = d["job"]["who"]["key"].clone();
    cloud.thing("Alpha", |t| t.who[1] = one("p-3", "group"));
    let d = w.save(&a, &id, json!({"agreed": others}));
    assert_eq!(
        (&d["job"]["stand"], &d["job"]["who"], made()),
        (&json!("asks"), &who, 5)
    );
    // (no longer shared, and shared again: asked again)
    cloud.thing("Alpha", |t| t.who.clear());
    let d = w.save(&a, &id, json!({}));
    assert_eq!((&d["copy"]["who"]["key"], made()), (&json!("0"), 6));
    cloud.thing("Alpha", |t| {
        t.who = vec![one("p-2", "user"), one("p-3", "group")]
    });
    let d = w.save(&a, &id, json!({}));
    assert_eq!((&d["job"]["stand"], made()), (&json!("asks"), 6));
    // (a folder not there yet would lie in one that others see: asked before it is made)
    cloud.thing("Sturnus", |t| {
        t.who = vec![one("anyoneWithLink", "anyone"), one("d-1", "domain")]
    });
    let b = w.d.add("Beta");
    let other = w.put_one(&b, "y.pdf", b"%PDF-");
    let d = w.save(&b, &other, json!({}));
    let who = &d["job"]["who"];
    assert_eq!(
        (&who["people"], &who["domain"], &who["all"]),
        (&json!(0), &json!(true), &json!(true))
    );
    assert_eq!(made(), 6);
    let d = w.save(&b, &other, json!({"agreed": who["key"]}));
    assert!(d["job"].is_null() && made() == 8, "{d}");
    // (where it is not told who sees it, it is not saved)
    cloud.with(|s| s.mute = true);
    let d = w.save(&a, &id, json!({}));
    let msg = d["job"]["msg"].as_str().unwrap();
    assert!(msg.starts_with("没查到") && made() == 8, "{msg}");
}

/// Two files of a matter are asked about, one while one person sees the folder and one while another does. A yes to a
/// question is about those it named and nobody else, also where these others were agreed to for the other file.
#[test]
fn a_yes_is_about_the_people_it_was_asked_about() {
    let (w, cloud) = world_and_cloud("drive-two-questions");
    let a = w.d.add("Alpha");
    let (x, y) = (
        w.put_one(&a, "x.pdf", b"%PDF-x"),
        w.put_one(&a, "y.pdf", b"%PDF-y"),
    );
    w.save(&a, &x, json!({}));
    let sees = |id: &str| {
        let one = json!({"id": id, "role": "reader", "type": "user", "displayName": id});
        cloud.thing("Alpha", |t| t.who = vec![one.clone()]);
    };
    let asked = |d: Value| -> Value {
        assert_eq!(d["job"]["stand"], "asks", "{d}");
        d["job"]["who"]["key"].clone()
    };
    let there = || cloud.tree().len();
    sees("p-2");
    let first = asked(w.save(&a, &x, json!({})));
    sees("p-3");
    let other = asked(w.save(&a, &y, json!({})));
    let d = w.save(&a, &y, json!({"agreed": other}));
    assert!(d["job"].is_null() && there() == 4, "{d}");
    // (the question about the first file is still the one about the first person)
    let d = w.item(&a, &x)["drive"].clone();
    assert_eq!(asked(d), first);
    assert_eq!(asked(w.save(&a, &x, json!({"agreed": first}))), other);
    assert_eq!(there(), 4);
    // (nor does a word that answers no question that stands: it asks. What was agreed to for the folder is not over
    // with that, and holds for a press that is no answer)
    assert_eq!(asked(w.save(&a, &y, json!({"agreed": first}))), other);
    assert!(w.save(&a, &y, json!({}))["job"].is_null() && there() == 5);
    assert!(w.save(&a, &x, json!({"agreed": other}))["job"].is_null());
    assert_eq!(there(), 6);
}

/// That only the person sees a copy is said once it was asked, also of a folder that was made just now.
#[test]
fn nothing_is_put_into_a_new_folder_before_it_is_told_who_sees_it() {
    let (w, cloud) = world_and_cloud("drive-mute");
    let a = w.d.add("Alpha");
    let id = w.put_one(&a, "z.pdf", b"%PDF-");
    cloud.with(|s| s.mute = true);
    let d = w.save(&a, &id, json!({}));
    let msg = d["job"]["msg"].as_str().unwrap();
    assert!(msg.starts_with("没查到") && d["copy"].is_null(), "{msg}");
    assert_eq!(cloud.runs(), ["create_file", "create_file", LOOK]);
    // (told again: it goes into that one, and none is made beside it)
    cloud.with(|s| s.mute = false);
    assert!(w.save(&a, &id, json!({}))["job"].is_null());
    assert_eq!(cloud.runs(), [LOOK_TWO, "create_file"]);
}

/// A press is about the file as the page shows it, and the person's word about what they were asked: another version of
/// the file, or another form, is not sent on it.
#[test]
fn what_is_saved_is_what_the_person_had_before_them() {
    let (w, cloud) = world_and_cloud("drive-shown");
    let a = w.d.add("Alpha");
    let one = gives(&w, &a, "wk", "weekly.md", b"v1").unwrap().id;
    let of = || w.item(&a, &one)["drive"]["of"].clone();
    let sent = || {
        cloud.with(|s| {
            let last = s.things.iter().rev().find(|t| !t.body.is_empty());
            last.map(|t| (t.body.clone(), t.mime.contains("google")))
        })
    };
    let first = of();
    let again = gives(&w, &a, "wk", "weekly.md", b"v2").unwrap().id;
    assert!(again == one && first != of());
    let (ok, r) = w.press(&a, &one, json!({"of": first}));
    assert_eq!(
        (ok, &r["msg"]),
        (
            false,
            &json!("这个文件刚换过一版，所以没有存：看一眼现在的，再存")
        )
    );
    assert!(cloud.runs().is_empty() && w.item(&a, &one)["drive"]["job"].is_null());
    w.save(&a, &one, json!({"of": of()}));
    assert_eq!(sent(), Some((b"v2".to_vec(), true)));
    // (asked about, and changed before the answer: that answer is about the one before. The question is over)
    let two = json!({"id": "p-2", "role": "reader", "type": "user"});
    cloud.thing("Alpha", |t| t.who = vec![two.clone()]);
    let (ok, _) = w.press(&a, &one, json!({"of": of()}));
    let asks = w.settled(&a, &one)["job"].clone();
    assert!(ok && asks["stand"] == "asks" && asks["of"] == of());
    gives(&w, &a, "wk", "weekly.md", b"v3").unwrap();
    let word = json!({"of": asks["of"], "agreed": asks["who"]["key"]});
    assert!(!w.press(&a, &one, word).0);
    assert!(w.item(&a, &one)["drive"]["job"].is_null());
    assert_eq!(sent(), Some((b"v2".to_vec(), true)));
    // (asked about one form, and answered for another: asked again)
    let agreed = json!({"agreed": asks["who"]["key"]});
    let asks = |d: &Value| (d["job"]["stand"].clone(), d["job"]["form"].clone());
    let d = w.save(&a, &one, agreed.clone());
    assert_eq!(asks(&d), (json!("asks"), json!("google")));
    let raw = json!({"as": "raw", "agreed": agreed["agreed"]});
    let d = w.save(&a, &one, raw.clone());
    assert_eq!(asks(&d), (json!("asks"), json!("raw")));
    assert_eq!(sent(), Some((b"v2".to_vec(), true)));
    assert!(w.save(&a, &one, raw)["job"].is_null());
    assert_eq!(sent(), Some((b"v3".to_vec(), false)));
    // (what there is to say of one that was sent is not over with a press on a version of before, whether it is about
    // the file as it is or that has changed since)
    let third = of();
    cloud.with(|s| s.astray = "cut");
    let d = w.save(&a, &one, json!({"as": "raw"}));
    assert_eq!(d["job"]["stand"], "unsure");
    cloud.runs();
    let (ok, _) = w.press(&a, &one, json!({"of": first}));
    assert!(!ok && w.item(&a, &one)["drive"]["job"]["stand"] == "unsure");
    gives(&w, &a, "wk", "weekly.md", b"v4").unwrap();
    // (and without a version nothing is sent)
    for of in [third, json!(""), Value::Null] {
        let (ok, r) = w.press(&a, &one, json!({"of": of}));
        assert!(
            !ok && r["msg"].as_str().unwrap().contains("刚换过一版"),
            "{r}"
        );
        assert_eq!(w.item(&a, &one)["drive"]["job"]["stand"], "unsure");
    }
    assert!(cloud.runs().is_empty());
}

/// A file of the matter's folder that was written over is another one, also where its size and its time are those of
/// before (as a tool that keeps the times leaves them), and its copy an older one; not where its rights alone changed,
/// or it was written over with what it held. One whose version cannot be told is not saved.
#[test]
fn a_file_of_the_folder_is_known_by_more_than_its_time() {
    let (w, cloud) = world_and_cloud("drive-time");
    let (repo, a) = w.repo("proj", &[("plan.txt", "v1")]);
    let (ok, r) = w.act(json!({"do": "file_ref", "id": a, "path": "plan.txt", "name": ""}));
    assert!(ok, "{r}");
    let id = r["item"]["id"].as_str().unwrap().to_string();
    let path = Path::new(&repo).join("plan.txt");
    let tell = || {
        let x = w.item(&a, &id);
        (x["version"].clone(), x["drive"].clone())
    };
    let (version, first) = tell();
    assert!(w.save(&a, &id, json!({"of": first["of"]}))["job"].is_null());
    let time = std::fs::metadata(&path).unwrap().modified().unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(tell().1["copy"]["old"], false);
    let write = |text: &[u8], at: std::time::SystemTime| {
        std::fs::write(&path, text).unwrap();
        let file = std::fs::File::options().write(true).open(&path).unwrap();
        file.set_modified(at).unwrap();
        tell()
    };
    let later = time + std::time::Duration::from_secs(60);
    for (text, at, old) in [
        (b"v2", time, true),
        (b"v1", later, false),
        (b"v2", time, true),
    ] {
        let now = write(text, at);
        assert!(now.0 != version && now.1["of"] != first["of"], "{now:?}");
        assert_eq!(now.1["copy"]["old"], old, "{now:?}");
    }
    let now = tell();
    let sent = cloud.tree().len();
    let (ok, r) = w.press(&a, &id, json!({"of": first["of"]}));
    assert!(
        !ok && r["msg"].as_str().unwrap().contains("刚换过一版"),
        "{r}"
    );
    assert_eq!(cloud.tree().len(), sent);
    let d = w.save(&a, &id, json!({"of": now.1["of"]}));
    assert!(d["job"].is_null() && d["copy"]["old"] == false, "{d}");
    assert_eq!(cloud.with(|s| s.things.last().unwrap().body.clone()), b"v2");
    // (its folder is shut: which version it is, is not known. There is nothing to press then, and nothing said of the
    // copy but that it is there)
    let shown = {
        let _s = Shut::these(&[Path::new(&repo)]);
        tell()
    };
    assert_eq!(
        (&shown.0, &shown.1["forms"], &shown.1["copy"]["old"]),
        (&json!(""), &json!([]), &json!(false))
    );
    let sent = cloud.tree().len();
    write(b"v3", time);
    let (ok, r) = w.press(&a, &id, json!({"of": shown.1["of"]}));
    assert!(!ok && cloud.tree().len() == sent, "{r}");
}

/// Something was sent, and Drive's answer is missing or does not say what it is about: nobody knows whether it lies
/// there. That is said, with the way to the folder, and nothing is sent again by itself; nor is it when it lies there
/// twice, or could not be written down here.
#[test]
fn what_was_sent_without_a_clear_answer_is_said_to_be_so_and_not_sent_again() {
    let (w, cloud) = world_and_cloud("drive-unsure");
    let a = w.d.add("Alpha");
    let id = w.put_one(&a, "Week-1.txt", b"report");
    let folder = "https://drive.google.com/drive/folders/made-0002";
    let there = || cloud.with(|s| s.things.iter().filter(|t| !t.body.is_empty()).count());
    for (n, (astray, why)) in [
        ("cut", "没有收到 Drive 的回执"),
        ("late", "Claude Code 等了两分钟也没有做完"),
        ("bare", "Drive 的回执说的不是这一份"),
        ("other", "Drive 的回执说的不是这一份"),
        ("words", "只收到一句「MCP error -32001: Request timed out」"),
    ]
    .into_iter()
    .enumerate()
    {
        cloud.with(|s| s.astray = astray);
        let d = w.save(&a, &id, json!({}));
        let msg =
            format!("{why}，说不准存进去没有：先打开 Drive 里的文件夹看一眼，没有的话再存一次。");
        assert_eq!(
            d["job"],
            json!({"stand": "unsure", "form": "raw", "msg": msg, "open": folder}),
            "{astray}"
        );
        assert!(d["copy"].is_null() && there() == n + 1, "{astray}");
    }
    // (the model sends it under another name, or in another way: as little is known)
    cloud.runs();
    cloud.with(|s| (s.astray, s.bent) = ("", true));
    let d = w.save(&a, &id, json!({}));
    assert_eq!(d["job"]["stand"], "failed", "{d}");
    cloud.with(|s| s.bent = false);
    // (what it was refused, and then did: it is there, once, and there is nothing to say)
    cloud.with(|s| s.astray = "again");
    let had = there();
    let d = w.save(&a, &id, json!({}));
    assert!(d["job"].is_null() && d["copy"]["link"].is_string(), "{d}");
    assert_eq!(there(), had + 1);
    // (twice: it is there, and the one too many is said)
    cloud.with(|s| s.astray = "twice");
    let had = there();
    let d = w.save(&a, &id, json!({}));
    assert_eq!(
        d["job"],
        json!({"stand": "also", "form": "raw", "open": folder,
               "msg": "存好了，不过 Claude 可能多存了一份：打开文件夹看看，多出来的可以删掉。"})
    );
    assert!(d["copy"]["link"].is_string() && there() == had + 2, "{d}");
    // (there, and not written down here: where it lies is told while it is known)
    cloud.with(|s| s.astray = "");
    refuse(&w, "saved", "INSERT ON mf_drive");
    let before = d["copy"].clone();
    let d = w.save(&a, &id, json!({}));
    let last = cloud.with(|s| s.things.last().unwrap().id.clone());
    assert_eq!(
        (&d["job"]["stand"], &d["job"]["open"]),
        (
            &json!("also"),
            &json!(format!("https://drive.google.com/file/d/{last}/view"))
        )
    );
    let msg = d["job"]["msg"].as_str().unwrap();
    assert!(
        msg.starts_with("已经存到 Drive 了，但这边没记下来（"),
        "{msg}"
    );
    assert_eq!((&d["copy"], there()), (&before, had + 3));
    // (read, and put away; not by a page that shows what there was to say of the one before)
    let last = w.item(&a, &id)["drive"]["job"].clone();
    w.save(&a, &id, json!({}));
    for before in [last["id"].clone(), json!("x")] {
        w.read(&a, &id, Some(before));
        assert_eq!(w.item(&a, &id)["drive"]["job"]["stand"], "also");
    }
    w.read(&a, &id, None);
    assert!(w.item(&a, &id)["drive"]["job"].is_null());
}

/// A folder that may have been made twice: the copy is in the one that was told, and the other is said, by its name,
/// once it is saved. Of one that is not known to be made nothing is kept, and nothing is saved.
#[test]
fn a_folder_too_many_is_said_with_the_copy() {
    let (w, cloud) = world_and_cloud("drive-folders");
    let a = w.d.add("Alpha");
    let id = w.put_one(&a, "x.pdf", b"%PDF-");
    cloud.with(|s| s.astray = "folder words");
    let d = w.save(&a, &id, json!({}));
    assert_eq!(
        (&d["job"]["stand"], &d["job"]["msg"]),
        (
            &json!("failed"),
            &json!(
                "只收到一句「MCP error -32001: Request timed out」，所以没有存：Drive 里可能多了一个空的文件夹「Sturnus」，可以删掉。再试一次"
            )
        )
    );
    assert_eq!((cloud.tree().len(), &d["copy"]), (1, &json!(null)));
    cloud.with(|s| s.astray = "folder twice");
    let d = w.save(&a, &id, json!({}));
    let empty = |name: &str| {
        format!("Drive 里可能多了一个空的文件夹「{name}」：这一份不在那里面，可以把它删掉")
    };
    let msg = format!("存好了，不过 {}；{}。", empty("Sturnus"), empty("Alpha"));
    let own = cloud.with(|s| s.things.last().unwrap().parent.clone());
    assert_eq!(
        d["job"],
        json!({"stand": "also", "form": "raw", "msg": msg, "open": folder_at(&own)})
    );
    let names: Vec<String> = cloud.tree().into_iter().map(|t| t.0).collect();
    assert_eq!(
        names[1..],
        ["Sturnus", "Sturnus", "Alpha", "Alpha", "x.pdf"]
    );
    // (the next goes into the same one, and there is nothing to say of that)
    let d = w.save(&a, &id, json!({}));
    assert!(
        d["job"].is_null() && d["copy"]["folder"] == folder_at(&own),
        "{d}"
    );
    // (others see the new one, so the person is asked before anything lies in it: the other is said once it does)
    let b = w.d.add("Beta");
    let two = w.put_one(&b, "y.pdf", b"%PDF-");
    cloud.with(|s| s.guests = vec![json!({"id": "p-2", "role": "reader", "type": "user"})]);
    let d = w.save(&b, &two, json!({}));
    assert_eq!(d["job"]["stand"], "asks", "{d}");
    cloud.with(|s| (s.guests, s.astray) = (vec![], ""));
    let d = w.save(&b, &two, json!({"agreed": d["job"]["who"]["key"]}));
    let msg = format!("存好了，不过 {}。", empty("Beta"));
    assert_eq!(
        (&d["job"]["stand"], &d["job"]["msg"]),
        (&json!("also"), &json!(msg))
    );
    assert!(w.save(&b, &two, json!({}))["job"].is_null());
}

/// What is kept of a copy and cannot be read any more takes nothing else with it: who could see it is not known then,
/// which is not nobody; a row that is none is as no copy at all.
#[test]
fn a_damaged_row_of_a_copy_does_not_hide_the_files() {
    let (w, _cloud) = world_and_cloud("drive-damage");
    let a = w.d.add("Alpha");
    let (x, y) = (w.put_one(&a, "x.txt", b"x"), w.put_one(&a, "y.txt", b"y"));
    w.save(&a, &x, json!({}));
    let update = |q: &str| {
        w.d.book
            .tx(|c| {
                c.execute_batch(q)?;
                Ok(())
            })
            .unwrap();
    };
    update("UPDATE mf_drive SET who = 'unknown'");
    let copy = w.item(&a, &x)["drive"]["copy"].clone();
    assert!(copy["who"].is_null() && copy["link"].is_string(), "{copy}");
    update("UPDATE mf_drive SET at = 'unknown'");
    assert_eq!(w.ids(&a).len(), 2);
    assert!(w.item(&a, &x)["drive"]["copy"].is_null());
    assert!(w.item(&a, &y)["drive"]["forms"].is_array());
}

#[test]
fn a_connection_that_is_not_there_and_every_refusal_is_said_and_nothing_is_saved() {
    let (w, cloud) = world_and_cloud("drive-no");
    let a = w.d.add("Alpha");
    let id = w.put_one(&a, "x.pdf", b"%PDF-");
    for (status, link) in [
        ("needs-auth", "sign"),
        ("failed", "bad"),
        ("pending", "bad"),
        ("disabled", "none"),
        ("", "none"),
    ] {
        cloud.with(|s| s.status = status);
        let d = w.save(&a, &id, json!({}));
        assert_eq!(
            d,
            json!({"forms": ["raw"], "job": {"stand": "unlinked", "form": "raw", "link": link}}),
            "{status}"
        );
    }
    assert_eq!(cloud.runs().len(), 5);
    cloud.with(|s| s.status = "connected");
    // (a model that did nothing is asked once more; one that did something else is not taken at its word)
    cloud.with(|s| s.idle = 2);
    let d = w.save(&a, &id, json!({}));
    let astray = "Claude 没有照着做，所以没有存成：再试一次";
    assert_eq!((&d["job"]["msg"], cloud.runs().len()), (&json!(astray), 2));
    // (what it made instead, if anything, is a folder: that one may be left there is said)
    cloud.with(|s| s.bent = true);
    let d = w.save(&a, &id, json!({}));
    let left = "没有收到 Drive 的回执，所以没有存：Drive 里可能多了一个空的文件夹「Sturnus」，可以删掉。再试一次";
    assert_eq!((&d["job"]["msg"], cloud.runs().len()), (&json!(left), 1));
    cloud.with(|s| (s.bent, s.things) = (false, vec![]));
    for (refuse, broken, says) in [
        (
            "Nothing was uploaded: the file is over the limit",
            false,
            "Drive 没有收：Nothing was uploaded: the file is over the limit",
        ),
        (
            "",
            true,
            "Claude Code 没有做成：exit status 1: no space left",
        ),
    ] {
        cloud.with(|s| (s.refuse, s.broken) = (refuse, broken));
        let d = w.save(&a, &id, json!({}));
        assert_eq!(
            d["job"],
            json!({"stand": "failed", "form": "raw", "msg": says})
        );
    }
    assert!(cloud.tree().is_empty());
    // (read, and put away by the person)
    w.read(&a, &id, None);
    assert!(w.item(&a, &id)["drive"]["job"].is_null());
    // (once: the first run's folder is known, and the second goes on from there)
    cloud.with(|s| (s.broken, s.idle) = (false, 1));
    let d = w.save(&a, &id, json!({}));
    assert!(d["job"].is_null(), "{d}");
    assert_eq!(cloud.tree().len(), 3);
}

#[test]
fn what_cannot_be_saved_is_said_at_once_and_nothing_is_started() {
    let (mut w, cloud) = world_and_cloud("drive-refused");
    let (repo, a) = w.repo("proj", &[("docs/plan.md", "# plan\n")]);
    w.page(&a, "http://127.0.0.1:8790/", "控制台", "", NOW);
    assert!(w.item(&a, "p:控制台")["drive"].is_null());
    let large = w.put_one(&a, "a.zip", &vec![b'x'; 7_500_001]);
    let small = w.put_one(&a, "b.md", b"# b");
    let (ok, r) = w.act(json!({"do": "file_ref", "id": a, "path": "docs/plan.md", "name": ""}));
    assert!(ok, "{r}");
    let plan = r["item"]["id"].as_str().unwrap().to_string();
    std::fs::write(Path::new(&repo).join("none.txt"), "").unwrap();
    let (ok, r) = w.act(json!({"do": "file_ref", "id": a, "path": "none.txt", "name": ""}));
    assert!(ok, "{r}");
    let empty = r["item"]["id"].as_str().unwrap().to_string();
    let refused = |item: &str, more: Value| {
        let (ok, r) = w.press(&a, item, more);
        assert!(!ok, "{item}: {r}");
        r["msg"].as_str().unwrap().to_string()
    };
    assert_eq!(
        refused(&large, json!({})),
        "它有 7.5 MB，Drive 的连接器一次最多收大约 7 MB"
    );
    assert_eq!(
        refused(&small, json!({"as": "pdf"})),
        "这个文件不能存成这种格式"
    );
    assert_eq!(
        refused(&small, json!({"as": "x"})),
        "这个文件不能存成这种格式"
    );
    assert_eq!(
        refused(&empty, json!({})),
        "这个文件是空的，Drive 的连接器不收"
    );
    assert_eq!(refused("f-none", json!({})), "没有这个文件了");
    assert_eq!(refused("p:控制台", json!({})), "没有这个文件了");
    std::fs::remove_file(Path::new(&repo).join("docs/plan.md")).unwrap();
    assert_eq!(w.item(&a, &plan)["drive"]["forms"], json!([]));
    assert_eq!(refused(&plan, json!({})), "这个文件读不到了");
    // (a deck to try things on saves nothing; nor does one with no Claude Code beside it)
    w._env.set("STURNUS_DRY", "1");
    let (ok, r) = w.press(&a, &small, json!({}));
    assert_eq!(
        (ok, &r["msg"]),
        (false, &json!("（试用）这里不会真的存到 Drive"))
    );
    w._env.unset("STURNUS_DRY");
    let none = Arc::new(w.f.clone().saving(Arc::new(Nothing))) as Arc<dyn api::Files>;
    w.d.d.files.set(Some(none));
    let (ok, r) = w.press(&a, &small, json!({}));
    assert!(
        !ok && r["msg"].as_str().unwrap().contains("没有找到 Claude Code"),
        "{r}"
    );
    assert!(cloud.runs().is_empty());
    for x in [&large, &small, &plan, &empty] {
        assert!(w.item(&a, x)["drive"]["job"].is_null());
    }
}

#[test]
fn copies_are_made_one_after_another_and_each_says_how_it_stands() {
    let (w, cloud) = world_and_cloud("drive-turns");
    let a = w.d.add("Alpha");
    let ids: Vec<String> = (0..10)
        .map(|i| w.put_one(&a, &format!("{i}.pdf"), b"%PDF-"))
        .collect();
    let stand = |i: usize| w.item(&a, &ids[i])["drive"]["job"]["stand"].clone();
    cloud.let_by(0);
    let (ok, r) = w.press(&a, &ids[0], json!({}));
    assert_eq!((ok, &r["msg"]), (true, &json!("")));
    for _ in 0..1000 {
        if stand(0) == "makes" {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    for id in &ids[1..8] {
        assert!(w.press(&a, id, json!({})).0);
    }
    assert_eq!(
        (stand(0), stand(1), stand(7)),
        (json!("makes"), json!("waits"), json!("waits"))
    );
    // (pressed again while it is on its way: one copy; put away meanwhile: it is not. And there is an end to the row)
    assert!(w.press(&a, &ids[1], json!({})).0);
    w.read(&a, &ids[1], None);
    assert_eq!(stand(1), "waits");
    let (ok, r) = w.press(&a, &ids[8], json!({}));
    assert_eq!(
        (ok, &r["msg"]),
        (false, &json!("前面还有 8 份在存，等一下再存"))
    );
    cloud.let_by(usize::MAX);
    for id in &ids[..8] {
        assert!(w.settled(&a, id)["job"].is_null());
    }
    // (the folders made once, and each file once)
    let mut names: Vec<String> = cloud.tree().into_iter().map(|t| t.0).collect();
    assert_eq!(names[..2], ["Sturnus", "Alpha"]);
    names.sort();
    assert_eq!(names.len(), 10);
    assert_eq!(names[..3], ["0.pdf", "1.pdf", "2.pdf"]);
}

/// The list is read while copies end: one is on its way or it is there, never neither (which the page would take for
/// nothing having been pressed).
#[test]
fn a_copy_that_ends_while_the_list_is_read_is_never_nowhere() {
    let (w, _cloud) = world_and_cloud("drive-ends");
    let a = w.d.add("Alpha");
    let id = w.put_one(&a, "x.pdf", b"%PDF-");
    for i in 1..=80 {
        w.at(NOW + f64::from(i));
        let d = w.save(&a, &id, json!({}));
        assert_eq!(d["copy"]["at"], NOW + f64::from(i), "{i}: {d}");
    }
}

#[test]
fn a_copy_of_a_file_that_changed_since_is_an_older_one_and_goes_with_the_file() {
    let (w, cloud) = world_and_cloud("drive-old");
    let (repo, a) = w.repo("proj", &[("docs/plan.md", "# plan\n")]);
    let (ok, r) = w.act(json!({"do": "file_ref", "id": a, "path": "docs/plan.md", "name": ""}));
    assert!(ok, "{r}");
    let plan = r["item"]["id"].as_str().unwrap().to_string();
    let kept = gives(&w, &a, "wk", "report.pdf", b"%PDF-1").unwrap().id;
    let old = |id: &str| w.item(&a, id)["drive"]["copy"]["old"].clone();
    for id in [&plan, &kept] {
        let d = w.save(&a, id, json!({}));
        assert_eq!(d["copy"]["old"], false, "{d}");
    }
    std::fs::write(Path::new(&repo).join("docs/plan.md"), "# another plan\n").unwrap();
    assert_eq!((old(&plan), old(&kept)), (json!(true), json!(false)));
    let again = gives(&w, &a, "wk", "report.pdf", b"%PDF-2").unwrap().id;
    assert_eq!((again == kept, old(&kept)), (true, json!(true)));
    assert_eq!(w.save(&a, &kept, json!({}))["copy"]["old"], false);
    // (renamed, it is the same file)
    let (ok, _) =
        w.act(json!({"do": "file_name", "id": a, "item": kept, "name": "周报", "note": ""}));
    assert!(ok && old(&kept) == false);
    // (gone from the folder: it cannot be saved, and where the last copy lies is still said)
    std::fs::remove_file(Path::new(&repo).join("docs/plan.md")).unwrap();
    let d = w.item(&a, &plan)["drive"].clone();
    assert_eq!(
        (&d["forms"], &d["copy"]["name"]),
        (&json!([]), &json!("plan"))
    );
    // (moved to another matter, it takes with it what is known of its copy, and the next lies in that one's folder)
    let b = w.d.add("Beta");
    let (ok, r) = w.act(json!({"do": "file_move", "id": a, "item": kept, "to": b}));
    assert!(ok, "{r}");
    // (its copy lies where it was put, which is not that matter's folder)
    let folder = || {
        let link = w.item(&b, &kept)["drive"]["copy"]["folder"].clone();
        let id = link
            .as_str()
            .unwrap()
            .rsplit('/')
            .next()
            .unwrap()
            .to_string();
        cloud.with(|s| s.things.iter().find(|t| t.id == id).unwrap().title.clone())
    };
    let own = cloud.tree()[1].0.clone();
    assert_eq!(folder(), own);
    w.save(&b, &kept, json!({}));
    assert_eq!(folder(), "Beta");
    let last = cloud.tree().pop().unwrap();
    assert!(last.0.starts_with("周报 ") && last.1 == "Beta", "{last:?}");
    // (removed, and put back within its ten minutes; after them nothing is kept of it)
    let rows = || -> i64 {
        let n = |c: &rusqlite::Connection| {
            c.query_row("SELECT count(*) FROM mf_drive", [], |r| r.get(0))
        };
        w.d.book.read(|c| Ok(n(c)?)).unwrap()
    };
    let drop = || w.act(json!({"do": "file_drop", "id": b, "item": kept})).1["undo"].clone();
    let undo = drop();
    w.f.sweep(NOW + 60.0).unwrap();
    assert!(w.act(json!({"do": "file_back", "id": b, "undo": undo})).0);
    assert!(w.item(&b, &kept)["drive"]["copy"]["link"].is_string());
    drop();
    assert_eq!(rows(), 2);
    w.f.sweep(NOW + 700.0).unwrap();
    assert_eq!(rows(), 1);
}

/// A file that is open on the whole page, saved to Drive, over what the deck's own code answers at each step:
/// tests/drive_page.js says each case.
#[test]
fn the_page_sends_what_was_pressed_and_says_how_the_copy_stands() {
    const MARK: &str = "<xss a=\"1\">&";
    const REFUSED: &str = "Nothing was uploaded: <xss a=\"1\">&";
    let Some(node) = page::node() else { return };
    let (mut w, cloud) = world_and_cloud("drive-page");
    let a = w.d.add(MARK);
    let file = format!("{MARK}.html");
    let id = gives(&w, &a, "wk", &file, b"<p>one").unwrap().id;
    let mut lists = serde_json::Map::new();
    let mut acts = vec![];
    {
        // (what the page sends is sent here, and what the deck answers is given to the page)
        let mut send = |more: Value| {
            let mut b = json!({"do": "file_drive", "id": a, "item": id});
            b.as_object_mut().unwrap().extend(obj(more));
            let drive = w.item(&a, &id)["drive"].clone();
            if b["off"] == true {
                b["off"] = drive["job"]["id"].clone();
            } else if b["of"].is_null() {
                // (about the version the list tells, which is the one that is shown)
                b["of"] = drive["of"].clone();
            }
            let (ok, r) = w.act(b.clone());
            let mut r = if r.is_object() { r } else { json!({"msg": r}) };
            r["ok"] = json!(ok);
            acts.push(json!([b, r]));
            ok
        };
        let mut list = |name: &str| drop(lists.insert(name.into(), w.list(&a)));
        // (held at a step until the list was read there; and once nothing is on its way)
        let held = |stand: &str| {
            let there = || w.item(&a, &id)["drive"]["job"]["stand"] == stand;
            let mut turns = 0;
            while !there() {
                turns += 1;
                assert!(turns < 1000, "it never stood at {stand}");
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        };
        let pdf = || json!({"as": "pdf"});
        list("fresh");
        cloud.let_by(0);
        assert!(send(pdf()));
        for (stand, more) in [("prints", 1), ("makes", 3), ("sends", usize::MAX)] {
            held(stand);
            list(stand);
            cloud.let_by(more);
        }
        w.settled(&a, &id);
        list("done");
        let who = json!([{"id": "p-2", "role": "reader", "type": "user", "displayName": MARK},
                         {"id": "p-3", "role": "reader", "type": "group"}]);
        cloud.with(|s| s.things[1].who = who.as_array().unwrap().clone());
        cloud.let_by(1);
        assert!(send(pdf()));
        held("looks");
        list("looks");
        cloud.let_by(usize::MAX);
        w.settled(&a, &id);
        list("asks");
        // (another form picked, and saved as that at once: the next question is about that form)
        assert!(send(json!({"as": "raw"})));
        let asks = w.settled(&a, &id);
        list("asks raw");
        assert!(send(
            json!({"as": "raw", "agreed": asks["job"]["who"]["key"]})
        ));
        w.settled(&a, &id);
        list("shared");
        // (another version comes while the button is pressed on the one before)
        let before = w.item(&a, &id)["drive"]["of"].clone();
        gives(&w, &a, "wk", &file, b"<p>two").unwrap();
        list("old");
        assert!(!send(json!({"as": "raw", "of": before})));
        for (status, name) in [("needs-auth", "sign"), ("failed", "bad"), ("", "none")] {
            cloud.with(|s| s.status = status);
            assert!(send(pdf()));
            w.settled(&a, &id);
            list(name);
        }
        cloud.with(|s| (s.status, s.refuse) = ("connected", REFUSED));
        assert!(send(pdf()));
        w.settled(&a, &id);
        list("failed");
        assert!(send(json!({"off": true})));
        list("put away");
        // (refused once more, and put away; and the next is saved before that is answered)
        assert!(send(pdf()));
        w.settled(&a, &id);
        list("failed again");
        assert!(send(json!({"off": true})));
        // (sent, and no answer; sent twice; there, and not written down here)
        cloud.with(|s| s.refuse = "");
        for (astray, name) in [("cut", "unsure"), ("twice", "also")] {
            cloud.with(|s| s.astray = astray);
            assert!(send(pdf()));
            w.settled(&a, &id);
            list(name);
        }
        cloud.with(|s| s.astray = "");
        refuse(&w, "saved", "INSERT ON mf_drive");
        assert!(send(pdf()));
        w.settled(&a, &id);
        list("not written");
        // (what the page has not heard of yet: no browser there any more)
        cloud.with(|s| s.browser = false);
        assert!(!send(pdf()));
        list("unprinted");
    }
    w.f = w.f.clone().saving(Arc::new(Nothing));
    lists.insert("bare".into(), w.list(&a));
    let d = page::run(
        &node,
        "drive_page.js",
        json!({"id": a, "item": id, "lists": lists, "acts": acts}),
    );
    let folder = "https://drive.google.com/drive/folders/made-0002";
    let link = "https://drive.google.com/file/d/made-0003/view";
    let kept = |form: &str, who: &str| {
        json!([
            format!("已存到 Drive · WHEN · {form} 存好时{who}"),
            ["打开", "复制链接", "所在文件夹"],
            ""
        ])
    };
    let alone = kept("PDF", "只有你能看到。要发给别人：打开它，点「共享」。");
    let asks = |form: &str| {
        let said = format!(
            "放这件事的 Drive 文件夹已经共享给 1 个群组里的人、另外 1 个人（{MARK}等）：存进去的这一份（{form}），这些人也能看到。"
        );
        json!([said, ["照样存", "不存了"], "ask"])
    };
    let last = "https://drive.google.com/file/d/made-0008/view";
    let raw = "Drive 不显示网页的样子，对方要下载下来再打开。";
    let no = |why: &str| {
        let at = "#/tools/connector%3Agoogle-drive";
        json!([
            [
                format!("Claude {why} Google Drive，没有存。"),
                ["怎么连", "再试一次", "知道了"],
                "no"
            ],
            ["https://claude.ai/customize/connectors", "_blank"],
            [at, null]
        ])
    };
    let going = |say: &str| json!([[say], 1, 0, "flDrive"]);
    assert_eq!(
        d,
        json!({
            // (its best form first; what another loses is said once it is picked)
            "fresh": [[["pdf", "PDF"], ["raw", "原文件"], ["google", "Google 文档"]], "pdf", "存到 Drive", [], false],
            "lost": [["google", "Google 文档只留得住文字和表格，样式和图会丢。", "flAs"],
                     ["raw", "Drive 不显示网页的样子，对方要下载下来再打开。", "flAs"], ["pdf", "", "flAs"]],
            // (said at once, before the list is read again; pressed again, nothing is sent)
            "pressed": [[["等着开始存", [], "go"]], "正在存到 Drive", "true", "flDrive"], "twice": 0,
            // (each step in its words; the list asked for again after it, once; the keyboard still on the button)
            "way": [going("正在打成 PDF"), going("正在 Drive 里建文件夹"), going("正在传到 Drive")],
            "done": [[alone], "Drive 里有一份", "再存一份", null, 0, "flDrive"],
            "links": [[[link, "_blank", "noopener noreferrer"], [folder, "_blank", "noopener noreferrer"]], [link], ["链接复制好了"]],
            "looks": ["正在看 Drive 里的文件夹", alone[0]],
            // (others see its folder: asked with whom and as what, and the word sent is for just these)
            "asks": [asks("PDF"), "存到 Drive 前要问你一句", 2, "pdf"],
            // (another form picked: the question is over at once. The next is about that one, which is what is shown,
            // also on a page that was not there when it was picked)
            "picked": [[[alone[0]], "raw", raw, "flAs"], [[alone[0]], "Drive 里有一份"]],
            "asks raw": [asks("原文件"), "raw", raw],
            "shared": [[kept("原文件", " 1 个群组里的人、另外 1 个人也能看到。")], "flDrive"],
            // (what is sent is the version that was drawn, not the one that was read while the button was down)
            "under": [1, false, ["no: 这个文件刚换过一版，所以没有存：看一眼现在的，再存"]],
            "old": ["已存到 Drive · WHEN · 原文件这个文件后来改过，Drive 里的是改之前的。 存好时 1 个群组里的人、另外 1 个人也能看到。", "Drive 里的是改之前的", 1],
            // (no way to Drive: claude.ai's own page of them, or this deck's where it knows of the lack)
            "unlinked": [no("要重新登录"), no("这次没连上"), no("还没连")],
            "failed": [[format!("Drive 没有收：{REFUSED}也可以在上面换一种格式再存。"), ["再试一次", "知道了"], "no"], "没有存到 Drive"],
            // (put away: the last copy is still said, and the keyboard is on the button)
            "off": [[""], "flDrive"],
            // (a name is written when that is answered: the keys stay there; and one saved meanwhile goes its own way)
            "meanwhile": [2, "name: 周报, 1", [""], 1],
            // (not known to be there; there twice; there, and not written down: each with the way to it)
            "unsure": [["没有收到 Drive 的回执，说不准存进去没有：先打开 Drive 里的文件夹看一眼，没有的话再存一次。",
                        ["打开文件夹", "再存一次", "知道了"], "no"], "说不准存到 Drive 没有", folder],
            "also": [["存好了，不过 Claude 可能多存了一份：打开文件夹看看，多出来的可以删掉。", ["打开文件夹", "知道了"], "ask"], "Drive 里有一份", folder],
            "not written": [["已经存到 Drive 了，但这边没记下来（refused: Error code 1811: A RAISE function within a trigger fired）：要用的话，现在打开它，或者复制链接。", ["打开", "复制链接", "知道了"], "ask"],
                            "Drive 里有一份", last],
            "refused": [["no: 这个文件不能存成这种格式"], ["ask", ""], null],
            "unprinted": [[["raw", "原文件"], ["google", "Google 文档"]], format!("这台机器上没有能打印的浏览器（Chrome），存不成 PDF。{raw}")], "left": [0, 0],
            // (where nothing can be saved there is nothing to press, and where the last copy lies is still said)
            "bare": [0, 2],
        })
    );
}
