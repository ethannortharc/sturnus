//! What a conversation names, for the page to show: a file whose path stands in something said (`/api/shown`), and a step
//! as it was, with what came of it (`/api/step`). (docs/design/briefs/75)
//!
//! A conversation is words, and the words of an agent are not all its own: a page it read may have put a path in its mouth.
//! So a file is given only when the very thing that was said names it, as itself, a plain file, of a kind that nothing on
//! the page runs; never one that holds keys; and one in a folder macOS guards only once the person has pressed for it.

use std::os::unix::fs::{FileExt, MetadataExt, OpenOptionsExt};
use std::path::{Component, Path, PathBuf};

use serde_json::{Value, json};
use sturnus_base::{paths, tx};
use sturnus_transcripts::{Step, holds, step_at};

use super::{Keep, rows_at, seg_file};
use crate::files::routes::pct;
use crate::sessions::{at, text_at};
use crate::web::{Answer, Asked, Req};

/// As much of a file as one answer carries when a part of it is asked for.
const PART: u64 = 8 << 20;
/// As much as one carries when all of it is.
const WHOLE: u64 = 64 << 20;

/// What a file is given to the browser as, by the end of its name. What is not here is words where it reads as words, or
/// bytes to be saved: never a page, never a drawing that could run something.
const TYPES: &[(&str, &str)] = &[
    ("png", "image/png"),
    ("apng", "image/apng"),
    ("jpg", "image/jpeg"),
    ("jpeg", "image/jpeg"),
    ("gif", "image/gif"),
    ("webp", "image/webp"),
    ("avif", "image/avif"),
    ("bmp", "image/bmp"),
    ("ico", "image/x-icon"),
    ("heic", "image/heic"),
    ("tif", "image/tiff"),
    ("tiff", "image/tiff"),
    ("mp4", "video/mp4"),
    ("m4v", "video/mp4"),
    ("webm", "video/webm"),
    ("mov", "video/quicktime"),
    ("ogv", "video/ogg"),
    ("mp3", "audio/mpeg"),
    ("m4a", "audio/mp4"),
    ("aac", "audio/aac"),
    ("wav", "audio/wav"),
    ("flac", "audio/flac"),
    ("ogg", "audio/ogg"),
    ("oga", "audio/ogg"),
    ("opus", "audio/ogg"),
    ("pdf", "application/pdf"),
];

/// Why a file is not given: the word the page goes by, what it tells the person, and the status.
#[derive(Debug, PartialEq)]
struct No(&'static str, String, u16);

fn no(why: &'static str, zh: &str, en: &str, status: u16) -> No {
    No(why, tx(zh, en).to_string(), status)
}

fn gone() -> No {
    no(
        "gone",
        "这个文件已经不在了",
        "This file is no longer there",
        404,
    )
}

fn unnamed() -> No {
    no(
        "unnamed",
        "这句话里没有提到这个文件",
        "What was said here does not name this file",
        404,
    )
}

/// Whether a file of this path holds keys or passwords, by what such files are called.
pub(crate) fn keys(path: &Path) -> bool {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let within = |dir: &str| {
        path.components().any(
            |c| matches!(c, Component::Normal(n) if n.to_string_lossy().eq_ignore_ascii_case(dir)),
        )
    };
    let ends = |all: &[&str]| all.iter().any(|e| name.ends_with(e));
    let example = ends(&[".example", ".sample", ".template", ".dist"]);
    within(".ssh") && name != "config" && name != "known_hosts" && !name.ends_with(".pub")
        || within(".gnupg")
        || within("keychains")
        || (name == ".env" || name.starts_with(".env.") || name.ends_with(".env")) && !example
        || name.starts_with("id_") && !name.contains('.')
        || ends(&[
            ".pem",
            ".key",
            ".p8",
            ".p12",
            ".pfx",
            ".jks",
            ".keystore",
            ".kdbx",
            ".keychain",
            ".keychain-db",
            ".ppk",
            ".mobileprovision",
        ])
        || matches!(
            name.as_str(),
            ".netrc"
                | "_netrc"
                | ".pgpass"
                | ".npmrc"
                | ".pypirc"
                | ".htpasswd"
                | ".git-credentials"
                | "credentials"
                | ".credentials.json"
                | "credentials.json"
                | "auth.json"
                | "secrets.json"
                | "secrets.yaml"
                | "secrets.yml"
                | "secrets.toml"
                | ".vault-token"
                | ".dockercfg"
                | "token.json"
        )
        || name == "config.json" && within(".docker")
}

/// The path as a person's shell reads it: `~` is their home folder; one that is not whole begins in one of BASES, the
/// first that has it. Names written percent by percent, as in an address, are read so where there is no file by the name
/// as it stands.
fn places(path: &str, bases: &[String]) -> Vec<PathBuf> {
    let plain = unquoted(path);
    let mut out = vec![];
    for p in [Some(path), plain.as_deref()].into_iter().flatten() {
        if let Some(rest) = p.strip_prefix("~/") {
            out.push(paths::home().join(rest));
        } else if p.starts_with('/') {
            out.push(p.into());
        } else {
            out.extend(
                bases
                    .iter()
                    .filter(|b| b.starts_with('/'))
                    .map(|b| Path::new(b).join(p)),
            );
        }
    }
    out
}

/// P with its `%20`s read; None when it has none, or they are no words.
pub(crate) fn unquoted(p: &str) -> Option<String> {
    let b = p.as_bytes();
    let (mut out, mut i, mut any) = (Vec::with_capacity(b.len()), 0, false);
    while i < b.len() {
        let two = b
            .get(i + 1..i + 3)
            .and_then(|h| std::str::from_utf8(h).ok());
        match two
            .and_then(|h| u8::from_str_radix(h, 16).ok())
            .filter(|_| b[i] == b'%')
        {
            Some(c) => {
                out.push(c);
                any = true;
                i += 3;
            }
            None => {
                out.push(b[i]);
                i += 1;
            }
        }
    }
    String::from_utf8(out).ok().filter(|_| any)
}

/// What was said, as far as it can name a file: its words, or a step's whole of what it was given and what came of it.
enum Said {
    Words(String),
    Step(Box<Step>),
}

impl Said {
    /// Whether PATH stands in it: as it is, or as a string of JSON has it (Codex's marks hold one).
    fn names(&self, path: &str) -> bool {
        let quoted = || {
            let q = serde_json::to_string(path).unwrap_or_default();
            q[1..q.len().max(2) - 1].to_string()
        };
        match self {
            Said::Words(w) => w.contains(path) || w.contains(&quoted()),
            Said::Step(s) => {
                holds(&s.given, path)
                    || s.came
                        .as_ref()
                        .is_some_and(|c| c.text.contains(path) || holds(&c.more, path))
            }
        }
    }
}

/// Which bytes `Range` asks for, of SIZE: the first run of them (from, to: past the last). None: all of them; Err: none
/// there are.
fn asked_part(range: Option<&str>, size: u64) -> Result<Option<(u64, u64)>, ()> {
    let Some((a, b)) = range
        .and_then(|r| r.strip_prefix("bytes="))
        .and_then(|r| r.split(',').next())
        .and_then(|r| r.trim().split_once('-'))
    else {
        return Ok(None);
    };
    let n = |s: &str| s.trim().parse::<u64>().ok();
    let (from, to) = match (n(a), n(b)) {
        (Some(a), Some(b)) if b < a => return Ok(None),
        (Some(a), b) => (a, b.map_or(size, |b| b.saturating_add(1).min(size))),
        (None, Some(last)) if a.trim().is_empty() => (size.saturating_sub(last), size),
        _ => return Ok(None),
    };
    if from >= size {
        Err(())
    } else {
        Ok(Some((from, to)))
    }
}

/// What an answer of type KIND may do where it is opened by itself: nothing, and with no origin of its own. The sandbox
/// would keep a PDF's reader from opening, and a film from being asked for once more by the browser's own player (it would
/// come without the cookie): neither of the two is a type that runs anything.
fn policy(kind: Option<&str>) -> &'static str {
    match kind.unwrap_or_default() {
        "application/pdf" => "default-src 'none'; style-src 'unsafe-inline'",
        t if t.starts_with("video/") || t.starts_with("audio/") => {
            "default-src 'none'; media-src 'self'; style-src 'unsafe-inline'"
        }
        _ => "default-src 'none'; style-src 'unsafe-inline'; sandbox",
    }
}

/// The file at PATH for the browser. PATH is made real already.
fn answer(req: &Req, path: &Path) -> Result<Answer, No> {
    let f = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC)
        .open(path)
        .map_err(|e| match e.kind() {
            std::io::ErrorKind::PermissionDenied => no(
                "shut",
                "系统不让 Sturnus 读这个文件",
                "The system does not let Sturnus read this file",
                403,
            ),
            _ => gone(),
        })?;
    let m = f.metadata().map_err(|_| gone())?;
    if m.is_dir() {
        return Err(no("folder", "这是一个文件夹", "This is a folder", 404));
    }
    if !m.is_file() {
        return Err(gone());
    }
    let size = m.len();
    let head = |k: &str, v: String| (k.to_string(), v);
    let mark = format!("\"{:x}-{:x}-{size:x}\"", m.mtime(), m.mtime_nsec());
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let kind = TYPES.iter().find(|(e, _)| *e == ext).map(|(_, t)| *t);
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut headers = vec![
        head("X-Content-Type-Options", "nosniff".into()),
        head("Content-Security-Policy", policy(kind).into()),
        head("Cache-Control", "private, no-cache".into()),
        head("Accept-Ranges", "bytes".into()),
        head("ETag", mark.clone()),
    ];
    let done = |status: u16, headers, body| Answer {
        status,
        headers,
        body,
        takeover: None,
    };
    let range = req.header("range");
    if range.is_none() && req.header("if-none-match") == Some(mark.as_str()) {
        return Ok(done(304, headers, vec![]));
    }
    let Ok(part) = asked_part(range, size) else {
        headers.push(head("Content-Range", format!("bytes */{size}")));
        headers.push(head("Content-Length", "0".into()));
        return Ok(done(416, headers, vec![]));
    };
    let (from, to) = part.map_or((0, size), |(a, b)| (a, b.min(a + PART)));
    if to - from > WHOLE {
        return Err(no(
            "large",
            "这个文件太大，不能一次读完",
            "This file is too large to be read at once",
            413,
        ));
    }
    let mut body = vec![0; (to - from) as usize];
    let mut have = 0;
    while have < body.len() {
        match f.read_at(&mut body[have..], from + have as u64) {
            Ok(0) => break,
            Ok(n) => have += n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => return Err(gone()),
        }
    }
    body.truncate(have); // (a file that is being written may have become shorter)
    let words = kind.is_none() && !body[..have.min(8192)].contains(&0);
    headers.push(head(
        "Content-Type",
        kind.unwrap_or(if words {
            "text/plain; charset=utf-8"
        } else {
            "application/octet-stream"
        })
        .into(),
    ));
    headers.push(head(
        "Content-Disposition",
        format!(
            "{}; filename=\"file\"; filename*=UTF-8''{}",
            if kind.is_some() || words {
                "inline"
            } else {
                "attachment"
            },
            pct(&name)
        ),
    ));
    headers.push(head("Content-Length", have.to_string()));
    if part.is_some() {
        headers.push(head(
            "Content-Range",
            format!(
                "bytes {from}-{}/{size}",
                (from + have as u64).saturating_sub(1)
            ),
        ));
        return Ok(done(206, headers, body));
    }
    Ok(done(200, headers, body))
}

impl Keep {
    /// The step at (KID, SEG, N) of the record, out of the agent's own file. None when there is none, or it lies there no more.
    fn step_of(&self, kid: &str, seg: i64, n: i64) -> anyhow::Result<Option<Step>> {
        let Some(r) = self
            .book
            .said_one(kid, seg, n)?
            .filter(|r| text_at(r, "who") == "tool")
        else {
            return Ok(None);
        };
        let k = self.book.get(kid)?.unwrap_or_default();
        let file = rows_at(&k, "segs")
            .find(|s| at(s, "n").as_i64() == Some(seg))
            .and_then(seg_file);
        let (Some(file), Some(second)) = (file, at(&r, "at").as_f64()) else {
            return Ok(None);
        };
        let nth = at(&r, "nth").as_u64().unwrap_or(0) as usize;
        Ok(step_at(&file, second as i64, text_at(&r, "text"), nth)?)
    }

    fn shown_file(&self, a: &Asked) -> anyhow::Result<Result<Answer, No>> {
        let q = |k: &str| a.req.query(k).unwrap_or_default();
        let int = |k: &str| a.req.query(k).and_then(|v| v.parse::<i64>().ok());
        let (kid, path, beside) = (q("kept"), q("path"), q("beside"));
        let (Some(seg), Some(n)) = (int("seg"), int("n")) else {
            return Ok(Err(unnamed()));
        };
        if path.trim().len() < 2 || path.contains('\0') || path.len() > 4096 {
            return Ok(Err(unnamed()));
        }
        let (Some(k), Some(row)) = (self.book.get(&kid)?, self.book.said_one(&kid, seg, n)?) else {
            return Ok(Err(unnamed()));
        };
        let said = if text_at(&row, "who") == "tool" {
            match self.step_of(&kid, seg, n)? {
                Some(s) => Said::Step(Box::new(s)),
                None => Said::Words(text_at(&row, "text").into()),
            }
        } else {
            Said::Words(text_at(&row, "text").into())
        };
        // (a picture of a page that is shown is asked for by leave of that page, which is what was named)
        let named = if beside.is_empty() { &path } else { &beside };
        if !said.names(named) {
            return Ok(Err(unnamed()));
        }
        let mut bases: Vec<String> = vec![];
        for f in ["cwd", "wt", "work", "folder"] {
            let f = text_at(&k, f);
            if !f.is_empty() && !bases.iter().any(|b| b == f) {
                bases.push(f.to_string());
            }
        }
        let guarded = q("ok") != "1";
        // (nothing in a folder macOS guards is so much as looked at before the person has pressed: looking is what brings
        // up its question)
        let real = |p: &str| -> Result<PathBuf, No> {
            let mut last = gone();
            for at in places(p, &bases) {
                if keys(&at) {
                    return Err(no(
                        "keys",
                        "这个文件像是放密钥的，不在这里显示",
                        "This file looks like one that holds keys: it is not shown here",
                        403,
                    ));
                }
                if guarded && paths::leads_into(&at.to_string_lossy(), &guarded_by_system) {
                    last = no(
                        "guarded",
                        "它在系统保护的文件夹里（文稿、桌面、下载、云盘）。读它的时候，macOS 可能会在那台电脑的屏幕上问你一次。",
                        "It is in a folder the system guards (Documents, Desktop, Downloads, a cloud drive). When it is read, macOS may ask you once, on that machine’s screen.",
                        409,
                    );
                    continue;
                }
                match std::fs::canonicalize(&at) {
                    Ok(real) if keys(&real) => {
                        return Err(no(
                            "keys",
                            "这个文件像是放密钥的，不在这里显示",
                            "This file looks like one that holds keys: it is not shown here",
                            403,
                        ));
                    }
                    Ok(real) => return Ok(real),
                    Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
                        last = no(
                            "shut",
                            "系统不让 Sturnus 读这个文件",
                            "The system does not let Sturnus read this file",
                            403,
                        );
                    }
                    Err(_) => {}
                }
            }
            Err(last)
        };
        let file = match real(&path) {
            Ok(f) => f,
            Err(e) => return Ok(Err(e)),
        };
        if !beside.is_empty() {
            // (from the folder of the page it belongs to and below, or from the folder the session works in)
            let page = match real(&beside) {
                Ok(p) => p,
                Err(e) => return Ok(Err(e)),
            };
            let near = page.parent().is_some_and(|d| file.starts_with(d));
            let ours = || {
                bases
                    .iter()
                    .filter_map(|b| std::fs::canonicalize(b).ok())
                    .any(|b| b.parent().is_some() && file.starts_with(&b) && page.starts_with(&b))
            };
            if !near && !ours() {
                return Ok(Err(unnamed()));
            }
        }
        Ok(answer(a.req, &file))
    }

    /// `GET /api/shown?kept=&seg=&n=&path=[&beside=][&ok=1]`
    pub fn shown(&self, a: &Asked) -> anyhow::Result<Answer> {
        Ok(self.shown_file(a)?.unwrap_or_else(|No(why, msg, status)| {
            Answer::json(a.req, &json!({"ok": false, "why": why, "msg": msg}), status)
        }))
    }

    /// `GET /api/step?kept=&seg=&n=`: `{ok, name, given, text, bad, more, cut}`
    pub fn step(&self, a: &Asked) -> anyhow::Result<Answer> {
        let int = |k: &str| a.req.query(k).and_then(|v| v.parse::<i64>().ok());
        let step = match (int("seg"), int("n")) {
            (Some(seg), Some(n)) => {
                self.step_of(&a.req.query("kept").unwrap_or_default(), seg, n)?
            }
            _ => None,
        };
        Ok(match step {
            Some(s) => {
                let mut v = s.shown();
                v.insert("ok".into(), true.into());
                Answer::json(a.req, &Value::Object(v), 200)
            }
            None => {
                let msg = tx(
                    "这一步的原文已经不在了",
                    "This step is no longer in the agent’s own file",
                );
                Answer::json(a.req, &json!({"ok": false, "msg": msg}), 404)
            }
        })
    }
}

/// Whether P lies in a folder macOS asks the person about.
fn guarded_by_system(p: &str) -> bool {
    let p = p.to_lowercase();
    paths::asked().iter().any(|d| {
        let d = d.to_lowercase();
        p == d || p.starts_with(&format!("{d}/"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_that_holds_keys_is_known_by_its_name() {
        for p in [
            "/h/.ssh/id_ed25519",
            "/h/.ssh/work",
            "/w/.env",
            "/w/.env.local",
            "/h/keys.env",
            "/w/a/server.pem",
            "/w/x.KEY",
            "/h/.netrc",
            "/h/.codex/auth.json",
            "/h/.claude/.credentials.json",
            "/h/.docker/config.json",
            "/w/id_rsa",
            "/h/.gnupg/pubring.kbx",
            "/h/Library/Keychains/login",
            "/w/AuthKey_X.p8",
        ] {
            assert!(keys(Path::new(p)), "{p}");
        }
        for p in [
            "/h/.ssh/id_ed25519.pub",
            "/h/.ssh/config",
            "/w/.env.example",
            "/w/config.json",
            "/w/keys.md",
            "/w/environment.rs",
            "/w/id_list.txt",
            "/w/monkey",
            "/w/a.html",
        ] {
            assert!(!keys(Path::new(p)), "{p}");
        }
    }

    #[test]
    fn a_part_of_a_file_is_what_the_browser_asked_for() {
        let of = |r: &str| asked_part(Some(r), 100);
        assert_eq!(of("bytes=0-"), Ok(Some((0, 100))));
        assert_eq!(of("bytes=0-1"), Ok(Some((0, 2))));
        assert_eq!(of("bytes=90-200"), Ok(Some((90, 100))));
        assert_eq!(of("bytes=-10"), Ok(Some((90, 100))));
        assert_eq!(of("bytes=5-6, 9-10"), Ok(Some((5, 7))));
        assert_eq!(
            (of("bytes=100-"), asked_part(Some("bytes=0-"), 0)),
            (Err(()), Err(()))
        );
        for r in ["bytes=9-5", "bytes=-", "bytes=x-1", "items=0-1", ""] {
            assert_eq!(of(r), Ok(None), "{r}");
        }
        assert_eq!(asked_part(None, 100), Ok(None));
    }

    #[test]
    fn a_path_is_read_as_it_is_written_and_as_an_address_writes_it() {
        let of = |p: &str| {
            places(p, &["/w".into(), "x".into(), "/v".into()])
                .iter()
                .map(|p| p.display().to_string())
                .collect::<Vec<_>>()
        };
        assert_eq!(of("/a/b%20c"), ["/a/b%20c", "/a/b c"]);
        assert_eq!(of("s/a.rs"), ["/w/s/a.rs", "/v/s/a.rs"]);
        assert_eq!(of("/a/100%"), ["/a/100%"]);
        assert_eq!(of("~/a"), [paths::home().join("a").display().to_string()]);
    }

    #[test]
    fn a_path_is_named_by_the_words_that_hold_it() {
        let w = Said::Words("see [a](/w/a.md:3) and \u{e200}visualize\u{e202}{\"path\":\"/w/a \\\"b\\\".html\"}\u{e201}".into());
        assert!(w.names("/w/a.md") && w.names("/w/a \"b\".html") && !w.names("/w/b.md"));
        let s = Said::Step(Box::new(Step {
            name: "Write".into(),
            given: json!({"file_path": "/w/c.html"}),
            came: None,
        }));
        assert!(s.names("/w/c.html") && !s.names("/w/a.md"));
    }
}
