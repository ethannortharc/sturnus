//! Companion (`docs/design/briefs/64-companion.md`): a small window of a companion of the person's own in the corner
//! of the deck's page. The person's words: it should be able to turn up "on the desktop, a web page, in Sturnus
//! and other apps and workbenches", like a pet, to be woken and talked to at any time.
//!
//! **What it is on the page.** A frame of another site, and nothing else of it: the deck's page can type into
//! terminals, so no script of the companion's is ever loaded into it. The frame is sandboxed (its own scripts and its
//! own origin, no more: no pop-ups, no moving the page elsewhere), is told nothing of Sturnus, and is listened to for
//! one word: how much room it wants (`web/companion.js`).
//!
//! **What the person gives.** The line the companion's own settings page makes for putting it into another page
//! (`<script src="https://HOST/s/embed.js" data-key="KEY" defer></script>`), pasted whole; of it only the address and
//! the key are kept (`pasted`), the line itself is never run. No address is written into the program: whose companion
//! it is, and where it lives, is the person's to say. The key can only talk to the companion, and is taken back there.
//!
//! **Where it may live.** By https, at a host's name, and never at a name the deck itself is opened at (`pasted`, the
//! action's check of the request's own host, and the page's once more as it draws): the ports of one host share their
//! cookies, so a frame of the same host would be sent the deck's sign-in.
//!
//! **Who.** Only the person, in a browser signed in, reads or sets any of it: the key goes to that page alone, not to
//! a phone's key and not to a session. The address and the key are kept as one secret (`WINDOW`,
//! `sturnus_publish::secrets`: a file 0600 beside the settings), in no log, record or list: written whole and put in
//! place at once, so that one takes the other's place entirely or, where it cannot be written, not at all.
//!
//! This crate is a **built-in plugin** of the deck (`sturnus_deck::builtins`), off until the person switches it on:
//! its route (`GET /api/companion`), its action (`POST /api/companion`: `set`, `drop`), its page. It keeps no table,
//! runs no loop, and brings no command to `amail`. The program itself never calls the companion: the browser does.

pub mod routes;

use std::sync::Arc;

use sturnus_publish::secrets::Secrets;

pub use routes::{Parts, builtin, plugin};

/// The name the plugin is loaded and provided under, and its id among the built-in plugins.
pub const COMPANION: &str = "companion";
/// The name its window's address, the key in it, is kept under among the secrets (`Pasted::window`).
pub const WINDOW: &str = "companion_window";
/// The most that may be pasted (bytes).
pub const PASTE_MOST: usize = 2000;
/// The fewest and the most characters of a key.
pub const KEY_LEN: std::ops::RangeInclusive<usize> = 8..=200;

/// The part: the secrets it keeps its one thing in.
#[derive(Clone)]
pub struct Companion {
    pub secrets: Arc<Secrets>,
    pub clock: Clock,
}

/// The deck's clock.
pub type Clock = Arc<dyn Fn() -> f64 + Send + Sync>;

/// Why what was pasted is not taken, in Chinese and in English.
pub type Why = (&'static str, &'static str);

/// What was pasted, read: where the companion lives (an origin, `https://HOST[:PORT]`) and the key.
#[derive(Clone, PartialEq, Eq)]
pub struct Pasted {
    pub home: String,
    pub key: String,
}

impl Pasted {
    /// The address its window is opened at, as it is kept; `pasted` reads it back.
    pub fn window(&self) -> String {
        format!("{}/s/window#key={}", self.home, self.key)
    }
}

/// TEXT as origin: `https://HOST[:PORT]` as a browser writes it (small letters, no port where it is 443), when ADDRESS
/// begins so and its host is a name: labels of letters, digits and `-`, two at least, the last not a number. None for
/// anything else: plain http, a name and password, an IP address however it is written, this machine's own names. What
/// follows the host is given beside it.
fn origin(address: &str) -> Option<(String, &str)> {
    let rest = address.strip_prefix("https://")?;
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (place, path) = rest.split_at(end);
    let (host, port) = match place.split_once(':') {
        None => (place, None),
        Some((h, p)) => {
            let digits = (1..=5).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit());
            let n = p.parse::<u16>().ok().filter(|n| digits && *n > 0)?;
            (h, Some(n))
        }
    };
    let host = host.to_ascii_lowercase();
    let labels: Vec<&str> = host.split('.').collect();
    let label = |l: &&str| {
        (1..=63).contains(&l.len())
            && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            && !l.starts_with('-')
            && !l.ends_with('-')
    };
    // (a browser reads a host whose last label is a number, `0x7f` among them, as an IPv4 address)
    let last = labels.last()?;
    let number = last.as_bytes()[..].first().is_some_and(u8::is_ascii_digit);
    if host.len() > 253
        || labels.len() < 2
        || !labels.iter().all(label)
        || number
        || *last == "localhost"
    {
        return None;
    }
    let port = match port {
        None | Some(443) => String::new(),
        Some(n) => format!(":{n}"),
    };
    Some((format!("https://{host}{port}"), path))
}

/// The host of an origin (`Pasted::home`).
pub fn host_of(home: &str) -> &str {
    let rest = home.strip_prefix("https://").unwrap_or(home);
    rest.split_once(':').map_or(rest, |(h, _)| h)
}

/// Whether KEY may be a key: `KEY_LEN` letters, digits, `-` and `_`.
pub fn a_key(key: &str) -> bool {
    KEY_LEN.contains(&key.len())
        && key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// The value of the attribute NAME in the tag TAG (`name="value"`, in double or single quotes), when it is there once.
fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let mut found = None;
    for (at, _) in tag.match_indices(name) {
        if !tag[..at].ends_with(|c: char| c.is_ascii_whitespace()) {
            continue;
        }
        let Some(rest) = tag[at + name.len()..].strip_prefix('=') else {
            continue;
        };
        let quote = rest.chars().next().filter(|c| matches!(c, '"' | '\''))?;
        let value = rest[1..].split_once(quote)?.0;
        if found.replace(value).is_some() {
            return None;
        }
    }
    found
}

/// What the person pasted: the line the companion's page gives for another page, `<script src="https://HOST/s/embed.js"
/// data-key="KEY" …></script>`, or the address of its window, `https://HOST/s/window#key=KEY`. Only read, never run.
pub fn pasted(text: &str) -> Result<Pasted, Why> {
    const WHAT: Why = (
        "没认出来：要粘贴的是它的网页给出的那一整行（<script src=\"https://…\" data-key=\"…\"></script>）",
        "Not recognised: paste the whole line its page gives (<script src=\"https://…\" data-key=\"…\"></script>)",
    );
    let text = text.trim();
    if text.is_empty() || text.len() > PASTE_MOST {
        return Err(WHAT);
    }
    let (address, page, key) = if let Some(tag) = text.strip_prefix("<script") {
        let tag = tag.split_once('>').ok_or(WHAT)?.0;
        let src = attribute(tag, "src").ok_or(WHAT)?;
        (src, "/s/embed.js", attribute(tag, "data-key").ok_or(WHAT)?)
    } else {
        let (address, key) = text.split_once("#key=").ok_or(WHAT)?;
        (address, "/s/window", key)
    };
    let (home, path) = origin(address).ok_or((
        "它的地址要是 https 开头的一个域名",
        "Its address must be a name, by https",
    ))?;
    if path != page || !a_key(key) {
        return Err(WHAT);
    }
    Ok(Pasted {
        home,
        key: key.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const K: &str = concat!("reg_", "madeup", "_Key-0123456789");

    fn line(src: &str, key: &str) -> String {
        format!("<script src=\"{src}\" data-key=\"{key}\" defer></script>")
    }

    #[test]
    fn the_line_its_page_gives_is_read_and_nothing_else() {
        let ok = |t: &str| pasted(t).ok().map(|p| (p.home, p.key));
        let at = |h: &str| Some((h.to_string(), K.to_string()));
        let home = "https://pet.example.com";
        assert_eq!(ok(&line("https://pet.example.com/s/embed.js", K)), at(home));
        // (as it is copied: white space round it; single quotes; the address of its window)
        assert_eq!(
            ok(&format!(
                "\n  {}\n",
                line("https://pet.example.com/s/embed.js", K)
            )),
            at(home)
        );
        assert_eq!(
            ok(&format!(
                "<script defer data-key='{K}' src='https://pet.example.com/s/embed.js'></script>"
            )),
            at(home)
        );
        assert_eq!(
            ok(&format!("https://pet.example.com/s/window#key={K}")),
            at(home)
        );
        // (as a browser writes an origin)
        assert_eq!(
            ok(&line("https://PET.Example.com:443/s/embed.js", K)),
            at(home)
        );
        assert_eq!(
            ok(&line("https://pet.example.com:8443/s/embed.js", K)),
            at("https://pet.example.com:8443")
        );
        for bad in [
            "",
            "reg_only_the_key",
            "https://pet.example.com",
            "<script",
            "<script src=\"https://pet.example.com/s/embed.js\"></script>",
        ] {
            assert!(ok(bad).is_none(), "{bad}");
        }
        for src in [
            "http://pet.example.com/s/embed.js",
            "//pet.example.com/s/embed.js",
            "javascript:alert(1)",
            "https://pet.example.com/other.js",
            "https://pet.example.com/s/embed.js?x=1",
            "https://pet.example.com@evil.example/s/embed.js",
            "https://pet.example.com:x/s/embed.js",
            "https://pet.example.com:0/s/embed.js",
            "https://pet.example.com:99999/s/embed.js",
            "https://pet..example.com/s/embed.js",
            "https://-pet.example.com/s/embed.js",
            "https://pet.example.com./s/embed.js",
            "https://pet_x.example.com/s/embed.js",
            "https://宠物.example/s/embed.js",
            "https:///s/embed.js",
            // (this machine and addresses, however written: the deck's own host is one of them)
            "https://localhost/s/embed.js",
            "https://pet.localhost/s/embed.js",
            "https://127.0.0.1:7788/s/embed.js",
            "https://127.1/s/embed.js",
            "https://127.0.0.0x1/s/embed.js",
            "https://[::1]/s/embed.js",
        ] {
            assert!(ok(&line(src, K)).is_none(), "{src}");
        }
        for key in [
            "",
            "short",
            "with space in it",
            "a\u{a0}bcdefgh",
            "abcdefgh&x=1",
            "钥匙钥匙钥匙",
        ] {
            assert!(
                ok(&line("https://pet.example.com/s/embed.js", key)).is_none(),
                "{key}"
            );
        }
        assert!(
            ok(&line(
                "https://pet.example.com/s/embed.js",
                &"k".repeat(201)
            ))
            .is_none()
        );
        // (an attribute given twice is no attribute; one whose name only ends so is another)
        assert!(ok(&format!("<script src=\"https://a.example.com/s/embed.js\" src=\"https://b.example.com/s/embed.js\" data-key=\"{K}\"></script>")).is_none());
        assert!(
            ok(&format!(
                "<script data-src=\"https://a.example.com/s/embed.js\" data-key=\"{K}\"></script>"
            ))
            .is_none()
        );
        // (longer than anything of its kind)
        assert!(
            ok(&format!(
                "{}{}",
                line("https://pet.example.com/s/embed.js", K),
                " x".repeat(PASTE_MOST)
            ))
            .is_none()
        );
    }

    #[test]
    fn what_is_kept_is_read_back_as_it_was() {
        for home in ["https://pet.example.com", "https://pet.example.com:8443"] {
            let p = pasted(&line(&format!("{home}/s/embed.js"), K))
                .ok()
                .unwrap();
            assert_eq!(p.window(), format!("{home}/s/window#key={K}"));
            assert!(pasted(&p.window()).is_ok_and(|q| q == p));
            assert_eq!(host_of(&p.home), "pet.example.com");
        }
    }
}
