//! A page of HTML printed as a PDF, by a browser of this machine that is Chrome underneath: as it looks, for somebody
//! else to read (`docs/design/briefs/69-connectors.md`).
//!
//! The page is an agent's work, or came from the web. It runs, as a page does, and is given no way out: the browser
//! has no window and a profile of its own, and every address leads nowhere but the one the page itself is asked for
//! at. That one answers on this machine for as long as the print lasts (`Served`), with a policy that lets the page
//! load nothing, send nothing and open nothing. So it cannot put into its own print what lies on this machine or in
//! the person's network.
//!
//! A page may still go away from where it is, to an address that leads nowhere: what is printed then are the browser's
//! words for that. That the print is of this page is told by its title (`title_of`).

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::sync::Arc;
use std::sync::LazyLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use regex::bytes::Regex;
use sturnus_base::py;

use super::{No, no};

/// The browsers that print, the first there is.
#[cfg(target_os = "macos")]
const BROWSERS: [&str; 4] = [
    "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
    "/Applications/Chromium.app/Contents/MacOS/Chromium",
    "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
    "/Applications/Brave Browser.app/Contents/MacOS/Brave Browser",
];
#[cfg(not(target_os = "macos"))]
const BROWSERS: [&str; 5] = [
    "google-chrome",
    "google-chrome-stable",
    "chromium",
    "chromium-browser",
    "microsoft-edge",
];

/// Seconds a print may take. (One takes less than one, here; a page that never comes to an end is stopped.)
const LONG: f64 = 40.0;
/// Milliseconds the page is given to draw itself, by its own clock, which runs as fast as the page follows.
const DRAWS: &str = "5000";
/// The name the page's address goes by in the browser: one that is nobody's.
const HOST: &str = "report.invalid";
/// What the page may do: draw itself with what it holds, and run. (`sandbox`: it opens no window, sends no form, and
/// its `alert` does not wait for anybody.)
const POLICY: &str = "default-src 'none'; style-src 'unsafe-inline' data:; script-src 'unsafe-inline'; \
                      img-src data: blob:; font-src data:; media-src data:; base-uri 'none'; form-action 'none'; \
                      sandbox allow-scripts";
/// What is put before the page's own words.
const HEAD: &str = include_str!("print.html");

/// The browser of this machine that prints; None where there is none.
pub fn browser() -> Option<String> {
    BROWSERS.iter().find_map(|b| sturnus_base::run::which(b))
}

/// The page HTML with `HEAD` in it, its title TITLE: after the page's first words for what it is (its doctype, before
/// which nothing may stand), else in front of all. A page that loads itself anew every few seconds, as one that shows
/// how things stand may, does so no more: it would never be done.
fn wrapped(title: &str, html: &[u8]) -> Vec<u8> {
    static FRONT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?is-u)\A(?:\xEF\xBB\xBF)?(?:(?:\s|<!--.*?-->)*<!doctype[^>]*>)?").unwrap()
    });
    static AGAIN: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?is-u)<meta\b[^>]*http-equiv\s*=\s*["']?refresh\b[^>]*>"#).unwrap()
    });
    let at = FRONT.find(html).map_or(0, |m| m.end());
    // (one that leads to another page is let stand: this one is not what is meant then, and the print fails)
    let leads = |tag: &[u8]| tag.to_ascii_lowercase().windows(3).any(|w| w == b"url");
    let rest = AGAIN.replace_all(&html[at..], |c: &regex::bytes::Captures<'_>| {
        if leads(&c[0]) { c[0].to_vec() } else { vec![] }
    });
    // (in letters every encoding has)
    let title: String = title
        .chars()
        .map(|c| match c {
            '<' | '>' | '&' => format!("&#{};", c as u32),
            c if c.is_ascii() => c.to_string(),
            c => format!("&#{};", c as u32),
        })
        .collect();
    let mut out = html[..at].to_vec();
    out.extend(HEAD.replacen("TITLE", &title, 1).trim_end().as_bytes());
    out.extend(rest.as_ref());
    out
}

/// How the page HTML is encoded: UTF-8 where it reads as that, else as it says itself; None where it does not say.
fn charset(html: &[u8]) -> Option<String> {
    static SAYS: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?i-u)<meta[^>]*charset\s*=\s*["']?([a-z0-9][a-z0-9_:.-]{0,39})"#).unwrap()
    });
    if std::str::from_utf8(html).is_ok() {
        return Some("utf-8".into());
    }
    let says = SAYS.captures(html)?.get(1)?.as_bytes();
    Some(String::from_utf8_lossy(says).to_lowercase())
}

/// A page held at an address of this machine that is told to nobody but the browser that prints it, until this goes.
struct Served {
    port: u16,
    key: String,
    over: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Served {
    fn new(page: Vec<u8>, charset: &str) -> std::io::Result<Served> {
        let door = TcpListener::bind(("127.0.0.1", 0))?;
        door.set_nonblocking(true)?;
        let port = door.local_addr()?.port();
        let key = format!("{}{}", super::new_undo(), super::new_undo());
        let head = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset={charset}\r\nContent-Length: {}\r\n\
             Cache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nX-Content-Type-Options: nosniff\r\n\
             Content-Security-Policy: {POLICY}\r\nConnection: close\r\n\r\n",
            page.len()
        );
        let over = Arc::new(AtomicBool::new(false));
        let (all, asked, ends) = (Arc::new((head, page)), format!("GET /{key} "), over.clone());
        let thread = std::thread::spawn(move || {
            while !ends.load(Ordering::Relaxed) {
                match door.accept() {
                    // (each by itself: a browser opens doors it does not go through)
                    Ok((s, _)) => {
                        let (all, asked) = (all.clone(), asked.clone());
                        std::thread::spawn(move || answer(s, &asked, &all.0, &all.1));
                    }
                    Err(_) => std::thread::sleep(Duration::from_millis(10)),
                }
            }
        });
        Ok(Served {
            port,
            key,
            over,
            thread: Some(thread),
        })
    }
}

impl Drop for Served {
    fn drop(&mut self) {
        self.over.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// One who knocks: given the page for the one address it has (what is ASKED begins so), and nothing for any other.
fn answer(mut s: TcpStream, asked: &str, head: &str, page: &[u8]) {
    let _ = s.set_nonblocking(false);
    let _ = s.set_read_timeout(Some(Duration::from_secs(10)));
    let _ = s.set_write_timeout(Some(Duration::from_secs(30)));
    let (mut got, mut b) = (Vec::new(), [0u8; 2048]);
    while !got.windows(4).any(|w| w == b"\r\n\r\n") && got.len() < 32 << 10 {
        match s.read(&mut b) {
            Ok(n) if n > 0 => got.extend(&b[..n]),
            _ => return,
        }
    }
    let _ = if got.starts_with(asked.as_bytes()) {
        s.write_all(head.as_bytes())
            .and_then(|()| s.write_all(page))
    } else {
        s.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
    };
}

/// The command that prints what is SERVED to the file OUT, with a profile in the folder DIR.
fn argv(browser: &str, served: &Served, dir: &Path, out: &Path) -> Vec<String> {
    let mut all: Vec<String> = [
        browser,
        "--headless=new",
        "--disable-gpu",
        "--no-first-run",
        "--no-default-browser-check",
        "--disable-extensions",
        "--disable-background-networking",
        "--disable-sync",
        "--disable-component-update",
        "--disable-default-apps",
        "--no-pdf-header-footer",
        "--force-prefers-reduced-motion",
        "--window-size=1123,1588",
        // (it asks nobody for the keys of a keychain: its profile has nothing to lock)
        "--use-mock-keychain",
        "--password-store=basic",
    ]
    .map(String::from)
    .to_vec();
    all.push(format!("--virtual-time-budget={DRAWS}"));
    all.push(format!("--user-data-dir={}", dir.join("profile").display()));
    all.push(format!(
        "--host-resolver-rules=MAP {HOST}:80 127.0.0.1:{}, MAP * ~NOTFOUND",
        served.port
    ));
    all.push(format!("--print-to-pdf={}", out.display()));
    all.push(format!("http://{HOST}/{}", served.key));
    all
}

/// The page HTML printed by BROWSER, its title TITLE, in the folder DIR (which is this print's own); or why it was not.
pub fn print(browser: &str, title: &str, html: &[u8], dir: &Path) -> Result<Vec<u8>, No> {
    let failed = |zh: &str, en: &str| {
        no(
            format!("没有打成 PDF：{zh}"),
            format!("It was not printed as a PDF: {en}"),
        )
    };
    let Some(charset) = charset(html) else {
        return Err(failed(
            "看不出这个网页用的是什么编码",
            "the page does not say how it is encoded",
        ));
    };
    let broke = |e: String| {
        let e = py::head(&e, 160);
        failed(
            &format!("浏览器没有做成（{e}）"),
            &format!("the browser failed ({e})"),
        )
    };
    let served = Served::new(wrapped(title, html), &charset).map_err(|e| broke(e.to_string()))?;
    let out = dir.join("page.pdf");
    // (nothing of the deck's environment but what a program needs to run)
    let env: Vec<_> = ["HOME", "PATH", "TMPDIR", "USER", "LOGNAME", "LANG", "TZ"]
        .iter()
        .filter_map(|k| Some(((*k).into(), std::env::var_os(k)?)))
        .collect();
    let argv = argv(browser, &served, dir, &out);
    sturnus_agents::run_well(&argv, &env, dir, LONG).map_err(|e| {
        let e = e.to_string();
        if e.starts_with("took longer") {
            return failed(
                &format!("{LONG} 秒了，这个网页还没有画完"),
                &format!("the page was not done after {LONG} seconds"),
            );
        }
        broke(e)
    })?;
    let pdf = std::fs::read(&out).unwrap_or_default();
    if !pdf.starts_with(b"%PDF-") {
        return Err(failed("浏览器没有写出文件", "the browser wrote no file"));
    }
    if !whole(&pdf) {
        return Err(failed(
            "浏览器写出的文件不完整",
            "the browser did not write it to its end",
        ));
    }
    if title_of(&pdf).as_deref() != Some(&py::squash(title)) {
        return Err(failed(
            "这个网页一打开就转去了别的地址",
            "the page goes to another address by itself",
        ));
    }
    Ok(pdf)
}

/// Whether a PDF was written to its end: what it is read by stands there, and the mark after it.
fn whole(pdf: &[u8]) -> bool {
    let end = &pdf[pdf.len().saturating_sub(1024)..];
    let has = |w: &[u8]| end.windows(w.len()).any(|x| x == w);
    has(b"startxref") && has(b"%%EOF")
}

/// The title a PDF says it has, spaces however many as one: the first `/Title` in it, written `(…)` with its escapes
/// or `<…>` in hexadecimal digits, in UTF-16 where it begins with its mark.
fn title_of(pdf: &[u8]) -> Option<String> {
    let at = pdf.windows(6).position(|w| w == b"/Title")? + 6;
    let mut s = pdf[at..]
        .iter()
        .copied()
        .skip_while(u8::is_ascii_whitespace);
    let mut raw = vec![];
    match s.next()? {
        b'(' => {
            let mut deep = 0;
            loop {
                match s.next()? {
                    b')' if deep == 0 => break,
                    c @ (b'(' | b')') => {
                        deep += if c == b'(' { 1 } else { -1 };
                        raw.push(c);
                    }
                    b'\\' => match s.next()? {
                        b'n' => raw.push(b'\n'),
                        b'r' => raw.push(b'\r'),
                        b't' => raw.push(b'\t'),
                        d @ b'0'..=b'7' => {
                            let two = [s.next()?, s.next()?];
                            let of = |v: u32, d: u8| v * 8 + u32::from(d.wrapping_sub(b'0'));
                            raw.push(two.into_iter().fold(of(0, d), of) as u8);
                        }
                        c => raw.push(c),
                    },
                    c => raw.push(c),
                }
            }
        }
        b'<' => {
            let hex: Vec<u8> = s
                .take_while(|c| *c != b'>')
                .filter(u8::is_ascii_hexdigit)
                .collect();
            let two = |d: &[u8]| u8::from_str_radix(std::str::from_utf8(d).ok()?, 16).ok();
            raw = hex.chunks_exact(2).map(two).collect::<Option<_>>()?;
        }
        _ => return None,
    }
    let text = match raw.strip_prefix(b"\xFE\xFF") {
        Some(wide) => {
            let units = wide
                .chunks_exact(2)
                .map(|u| u16::from_be_bytes([u[0], u[1]]));
            char::decode_utf16(units)
                .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
                .collect()
        }
        None => raw.iter().map(|b| *b as char).collect::<String>(),
    };
    Some(py::squash(&text))
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;
    use std::path::PathBuf;

    use super::*;

    fn text(b: &[u8]) -> String {
        String::from_utf8_lossy(b).into_owned()
    }

    /// What is put into a page stands after its first words for what it is, and in letters every encoding has.
    #[test]
    fn a_page_is_wrapped_after_its_doctype_and_goes_by_the_title_given() {
        assert!(HEAD.is_ascii());
        assert_eq!(HEAD.matches("TITLE").count(), 1);
        for front in [
            "<!DOCTYPE html>",
            "\u{feff}<!doctype html>",
            " \n<!-- saved from\nsomewhere --> <!-- twice -->\n<!DOCTYPE html PUBLIC \"-//W3C//DTD\">",
            "",
        ] {
            let page = format!("{front}<html><title>Its own</title><p>words");
            let out = text(&wrapped("周报 <1> & more", page.as_bytes()));
            let want =
                format!("{front}<title>&#21608;&#25253; &#60;1&#62; &#38; more</title><style>");
            assert!(out.starts_with(&want), "{front:?}: {}", &out[..160]);
            assert!(
                out.ends_with("</script><html><title>Its own</title><p>words"),
                "{front:?}"
            );
        }
        // (what looks like one within the page's words is none)
        let out = text(&wrapped("x", b"<p>about <!doctype html>"));
        assert!(out.starts_with("<title>x</title>"));
    }

    #[test]
    fn a_page_that_loads_itself_anew_does_so_no_more_and_one_that_leads_away_still_does() {
        let of = |page: &str| {
            let out = text(&wrapped("x", page.as_bytes()));
            out[out.find("</script>").unwrap() + 9..].to_string()
        };
        assert_eq!(
            of(
                "<head><META content=5 HTTP-EQUIV = 'Refresh'><p>a<meta http-equiv=refresh content=\"30\">b"
            ),
            "<head><p>ab"
        );
        for kept in [
            "<meta http-equiv=\"refresh\" content=\"0; URL=there.html\">",
            "<meta http-equiv=\"content-type\" content=\"text/html\"><meta name=\"refresh\">",
        ] {
            assert_eq!(of(kept), kept);
        }
    }

    #[test]
    fn the_encoding_is_utf_8_where_it_reads_as_that_else_what_the_page_says() {
        assert_eq!(
            charset("<meta charset=gbk>中文".as_bytes()).as_deref(),
            Some("utf-8")
        );
        let page = |says: &str| [says.as_bytes(), b"\xD6\xD0\xCE\xC4"].concat();
        for (says, want) in [
            ("<meta charset=\"GBK\">", Some("gbk")),
            (
                "<meta http-equiv='Content-Type' content='text/html; charset=GB18030'>",
                Some("gb18030"),
            ),
            ("<p>charset=gbk", None),
            ("<meta charset=\"\r\nSet-Cookie\">", None),
        ] {
            assert_eq!(charset(&page(says)).as_deref(), want, "{says}");
        }
    }

    fn asked(port: u16, path: &str) -> Option<String> {
        let mut s = TcpStream::connect(("127.0.0.1", port)).ok()?;
        write!(s, "GET {path} HTTP/1.1\r\nHost: {HOST}\r\n\r\n").ok()?;
        let mut all = vec![];
        s.read_to_end(&mut all).ok()?;
        Some(text(&all))
    }

    #[test]
    fn the_page_answers_at_its_one_address_until_the_print_is_over() {
        let served = Served::new("<p>页".into(), "utf-8").unwrap();
        let (port, key) = (served.port, served.key.clone());
        assert!(key.len() == 32 && key.bytes().all(|b| b.is_ascii_hexdigit()));
        // (as often as it is asked for, and one who says nothing holds up nobody)
        let _mute = TcpStream::connect(("127.0.0.1", port)).unwrap();
        for _ in 0..2 {
            let a = asked(port, &format!("/{key}")).unwrap();
            assert!(a.starts_with("HTTP/1.1 200 OK\r\n"), "{a}");
            assert!(a.ends_with("\r\n\r\n<p>页"), "{a}");
            assert!(
                a.contains("Content-Type: text/html; charset=utf-8\r\n"),
                "{a}"
            );
            let policy = "Content-Security-Policy: default-src 'none'; ";
            assert!(
                a.contains(policy) && a.contains("; sandbox allow-scripts\r\n"),
                "{a}"
            );
        }
        for other in [
            "/",
            "/favicon.ico",
            &format!("/{key}x"),
            &format!("/{}", &key[1..]),
        ] {
            let a = asked(port, other).unwrap();
            assert!(a.starts_with("HTTP/1.1 404 "), "{other}: {a}");
            assert!(!a.contains("页"), "{other}");
        }
        drop(served);
        assert_eq!(asked(port, &format!("/{key}")), None);
    }

    #[test]
    fn a_pdf_s_title_is_read_in_every_way_it_is_written() {
        for (pdf, want) in [
            (
                &b"%PDF-1.4\n<</Title (Week 1)\n/Creator (x)>>"[..],
                Some("Week 1"),
            ),
            (
                b"<</Title(a \\(b\\) (c) \\\\ \\101\\n  d)>>",
                Some("a (b) (c) \\ A d"),
            ),
            (b"<</Title <FEFF 5468 62A5 D83D DE00>>>", Some("周报😀")),
            (b"<</Title (\xFE\xFF\x54\x68\x62\xA5)>>", Some("周报")),
            (b"<</Title <41 42>>>", Some("AB")),
            (b"<</Title ()>>", Some("")),
            (b"<</Title /Name>>", None),
            (b"<</Title (cut", None),
            (b"%PDF-1.4", None),
        ] {
            assert_eq!(title_of(pdf).as_deref(), want, "{}", text(pdf));
        }
    }

    /// A folder of the test's own, gone after it.
    struct Dir(PathBuf);
    impl Dir {
        fn new(tag: &str) -> Dir {
            let of = std::process::id();
            let d = std::env::temp_dir().join(format!("sturnus-print-{tag}-{of}"));
            let _ = std::fs::remove_dir_all(&d);
            std::fs::create_dir_all(&d).unwrap();
            Dir(d)
        }
    }
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// The printing itself, by a program that stands in for the browser (a real one is never started by a test): what
    /// it is given, and each way it may end.
    #[test]
    fn a_print_is_taken_only_when_it_is_whole_and_of_this_page() {
        let d = Dir::new("stand-in");
        // (it prints the title it is told by NAME, and keeps what it was given)
        let browser = |does: &str| {
            // (a new file each time: macOS ends a program written over where it lies, once that file was run)
            let p = d.0.join("browser");
            let _ = std::fs::remove_file(&p);
            let words = "#!/bin/sh\nfor a; do case \"$a\" in --print-to-pdf=*) out=\"${a#*=}\";; esac; done\n\
                         printf '%s\\n' \"$@\" > args; env > env\n";
            std::fs::write(&p, format!("{words}{does}\n")).unwrap();
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o700)).unwrap();
            p.to_string_lossy().into_owned()
        };
        let go = |does: &str, title: &str, html: &[u8]| print(&browser(does), title, html, &d.0);
        let whole = |title: &str| {
            format!(
                "printf '%%PDF-1.4\\n<</Title ({title})>>\\nstartxref\\n9\\n%%%%EOF\\n' > \"$out\""
            )
        };
        let pdf = whole("The week");
        assert_eq!(
            text(&go(&pdf, "The  week", b"<p>x").unwrap()),
            "%PDF-1.4\n<</Title (The week)>>\nstartxref\n9\n%%EOF\n"
        );
        let read = |f: &str| std::fs::read_to_string(d.0.join(f)).unwrap();
        let args = read("args");
        for want in [
            "--headless=new\n",
            "MAP * ~NOTFOUND\n",
            "\nhttp://report.invalid/",
        ] {
            assert!(args.contains(want), "{want}: {args}");
        }
        assert!(args.contains(&format!("--user-data-dir={}/profile\n", d.0.display())));
        // (of the environment only what a program needs: not what the deck, or here the tests' own runner, was given)
        assert!(std::env::var_os("CARGO_MANIFEST_DIR").is_some());
        for l in read("env").lines() {
            let k = l.split('=').next().unwrap_or("");
            let known = [
                "HOME", "PATH", "TMPDIR", "USER", "LOGNAME", "LANG", "TZ", "PWD", "SHLVL", "_",
            ];
            assert!(known.contains(&k) || k == "OLDPWD", "{l}");
        }
        for (does, says) in [
            (&*whole("report.invalid"), "转去了别的地址"),
            ("printf 'no pdf' > \"$out\"", "没有写出文件"),
            ("rm -f \"$out\"", "没有写出文件"),
            ("echo 'cannot draw' >&2; exit 3", "cannot draw"),
            // (written in part; and written whole by one that says it failed, whatever else it says)
            (
                "printf '%%PDF-1.4\\n<</Title (The week)>>\\n' > \"$out\"",
                "不完整",
            ),
            (&*format!("{pdf}; echo written; exit 1"), "exit 1"),
        ] {
            let no = go(does, "The week", b"<p>x").unwrap_err();
            assert!(
                no.0.starts_with("没有打成 PDF：") && no.0.contains(says),
                "{no:?}"
            );
            assert!(no.1.starts_with("It was not printed as a PDF: "), "{no:?}");
        }
        // (a page in letters it does not name is not sent for a guess: nothing is started)
        std::fs::remove_file(d.0.join("args")).unwrap();
        let no = go(&pdf, "The week", b"<p>\xD6\xD0").unwrap_err();
        assert!(
            no.0.contains("编码") && !d.0.join("args").exists(),
            "{no:?}"
        );
    }
}
