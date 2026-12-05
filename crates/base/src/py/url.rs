//! Addresses as `urllib.parse` cuts and joins them (`urlsplit` and its `hostname`, `port`, `username`, `password`;
//! `urlunsplit`, `urlparse`, `urljoin`, `quote` as `url_quote`), and a name as the `idna` codec writes it for the network
//! (`str.encode('idna')`). Python 3.9's, with what it raises as `Err` with its words.

use unicode_normalization::UnicodeNormalization;

use super::idna_tables::{NAMEPREP_B1, NAMEPREP_L, NAMEPREP_MAP, NAMEPREP_NO, NAMEPREP_RANDAL};
use super::repr::repr_str;
use super::text::int_str;

/// (the characters a scheme is written in)
fn scheme_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.')
}

/// `uses_netloc`: the schemes whose addresses have a `//netloc`.
const USES_NETLOC: [&str; 25] = [
    "", "ftp", "http", "gopher", "nntp", "telnet", "imap", "wais", "file", "mms", "https", "shttp",
    "snews", "prospero", "rtsp", "rtspu", "rsync", "svn", "svn+ssh", "sftp", "nfs", "git",
    "git+ssh", "ws", "wss",
];
/// `uses_relative`.
const USES_RELATIVE: [&str; 19] = [
    "", "ftp", "http", "gopher", "nntp", "imap", "wais", "file", "https", "shttp", "mms",
    "prospero", "rtsp", "rtspu", "sftp", "svn", "svn+ssh", "ws", "wss",
];
/// `uses_params`.
const USES_PARAMS: [&str; 15] = [
    "", "ftp", "hdl", "prospero", "http", "imap", "https", "shttp", "rtsp", "rtspu", "sip", "sips",
    "mms", "sftp", "tel",
];

/// What `urlsplit` gives: the five parts, as text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Split {
    pub scheme: String,
    pub netloc: String,
    pub path: String,
    pub query: String,
    pub fragment: String,
}

/// `urllib.parse.urlsplit(url)`. Err: the words of the ValueError it raises (a bracket not closed, a netloc that
/// NFKC turns into another).
pub fn urlsplit(url: &str) -> Result<Split, String> {
    urlsplit_with(url, "")
}

/// `urlsplit(url, scheme)`: SCHEME the one taken when the address names none.
pub fn urlsplit_with(url: &str, scheme: &str) -> Result<Split, String> {
    let unsafe_out = |s: &str| {
        s.chars()
            .filter(|c| !matches!(c, '\t' | '\r' | '\n'))
            .collect::<String>()
    };
    let mut url = unsafe_out(url);
    let mut scheme = unsafe_out(scheme);
    let (mut netloc, mut query, mut fragment) = (String::new(), String::new(), String::new());
    if let Some(i) = url.find(':')
        && i > 0
        && url.as_bytes()[0].is_ascii_alphabetic()
        && url[..i].chars().all(scheme_char)
    {
        scheme = url[..i].to_ascii_lowercase();
        url = url[i + 1..].to_string();
    }
    if url.starts_with("//") {
        let rest = &url[2..];
        let delim = rest.find(['/', '?', '#']).unwrap_or(rest.len());
        netloc = rest[..delim].to_string();
        url = rest[delim..].to_string();
        if netloc.contains('[') != netloc.contains(']') {
            return Err("Invalid IPv6 URL".into());
        }
    }
    if let Some((u, f)) = url.split_once('#') {
        fragment = f.to_string();
        url = u.to_string();
    }
    if let Some((u, q)) = url.split_once('?') {
        query = q.to_string();
        url = u.to_string();
    }
    checknetloc(&netloc)?;
    Ok(Split {
        scheme,
        netloc,
        path: url,
        query,
        fragment,
    })
}

/// `_checknetloc`: a netloc whose characters NFKC makes into a delimiter is refused.
fn checknetloc(netloc: &str) -> Result<(), String> {
    if netloc.is_empty() || netloc.is_ascii() {
        return Ok(());
    }
    let n: String = netloc
        .chars()
        .filter(|c| !matches!(c, '@' | ':' | '#' | '?'))
        .collect();
    let n2: String = n.nfkc().collect();
    if n == n2 {
        return Ok(());
    }
    if n2.contains(['/', '?', '#', '@', ':']) {
        return Err(format!(
            "netloc '{netloc}' contains invalid characters under NFKC normalization"
        ));
    }
    Ok(())
}

impl Split {
    /// (`_userinfo`)
    fn userinfo(&self) -> (Option<String>, Option<String>) {
        match self.netloc.rsplit_once('@') {
            Some((info, _)) => match info.split_once(':') {
                Some((u, p)) => (Some(u.to_string()), Some(p.to_string())),
                None => (Some(info.to_string()), None),
            },
            None => (None, None),
        }
    }

    /// (`_hostinfo`: the host as written, brackets taken off, and the port as written, None when there is none)
    fn hostinfo(&self) -> (String, Option<String>) {
        let hostinfo = self
            .netloc
            .rsplit_once('@')
            .map_or(self.netloc.as_str(), |(_, h)| h);
        let (host, port) = match hostinfo.split_once('[') {
            Some((_, bracketed)) => {
                let (h, after) = bracketed.split_once(']').unwrap_or((bracketed, ""));
                (h, after.split_once(':').map_or("", |(_, p)| p))
            }
            None => hostinfo.split_once(':').unwrap_or((hostinfo, "")),
        };
        (
            host.to_string(),
            (!port.is_empty()).then(|| port.to_string()),
        )
    }

    pub fn username(&self) -> Option<String> {
        self.userinfo().0
    }

    pub fn password(&self) -> Option<String> {
        self.userinfo().1
    }

    /// The host in lower case (a zone after `%` as it is), None for none.
    pub fn hostname(&self) -> Option<String> {
        let (host, _) = self.hostinfo();
        if host.is_empty() {
            return None;
        }
        Some(match host.split_once('%') {
            Some((h, zone)) => format!("{}%{zone}", h.to_lowercase()),
            None => host.to_lowercase(),
        })
    }

    /// The port, None for none; Err with the ValueError's words for one that is no number or out of range.
    pub fn port(&self) -> Result<Option<u16>, String> {
        let Some(port) = self.hostinfo().1 else {
            return Ok(None);
        };
        let n = int_str(&port).map_err(|_| {
            format!(
                "Port could not be cast to integer value as {}",
                repr_str(&port)
            )
        })?;
        if !(0..=65535).contains(&n) {
            return Err("Port out of range 0-65535".into());
        }
        Ok(Some(n as u16))
    }
}

/// `urlunsplit((scheme, netloc, path, query, fragment))`.
pub fn urlunsplit(scheme: &str, netloc: &str, path: &str, query: &str, fragment: &str) -> String {
    let mut url = path.to_string();
    if !netloc.is_empty()
        || (!scheme.is_empty() && USES_NETLOC.contains(&scheme) && !url.starts_with("//"))
    {
        if !url.is_empty() && !url.starts_with('/') {
            url = format!("/{url}");
        }
        url = format!("//{netloc}{url}");
    }
    if !scheme.is_empty() {
        url = format!("{scheme}:{url}");
    }
    if !query.is_empty() {
        url = format!("{url}?{query}");
    }
    if !fragment.is_empty() {
        url = format!("{url}#{fragment}");
    }
    url
}

/// `urlparse(url, scheme)`: as `urlsplit`, the path's `;params` apart. (scheme, netloc, path, params, query,
/// fragment)
pub fn urlparse_with(url: &str, scheme: &str) -> Result<[String; 6], String> {
    let s = urlsplit_with(url, scheme)?;
    let (path, params) = if USES_PARAMS.contains(&s.scheme.as_str()) && s.path.contains(';') {
        let i = match s.path.rfind('/') {
            Some(slash) => s.path[slash..].find(';').map(|i| i + slash),
            None => s.path.find(';'),
        };
        match i {
            Some(i) => (s.path[..i].to_string(), s.path[i + 1..].to_string()),
            None => (s.path.clone(), String::new()),
        }
    } else {
        (s.path.clone(), String::new())
    };
    Ok([s.scheme, s.netloc, path, params, s.query, s.fragment])
}

/// `urlunparse(...)`.
fn urlunparse(p: &[String; 6]) -> String {
    let path = if p[3].is_empty() {
        p[2].clone()
    } else {
        format!("{};{}", p[2], p[3])
    };
    urlunsplit(&p[0], &p[1], &path, &p[4], &p[5])
}

/// `urljoin(base, url)`: URL read against BASE. Err: what `urlparse` raises of either.
pub fn urljoin(base: &str, url: &str) -> Result<String, String> {
    if base.is_empty() {
        return Ok(url.to_string());
    }
    if url.is_empty() {
        return Ok(base.to_string());
    }
    let b = urlparse_with(base, "")?;
    let [scheme, mut netloc, path, mut params, mut query, fragment] = urlparse_with(url, &b[0])?;
    if scheme != b[0] || !USES_RELATIVE.contains(&scheme.as_str()) {
        return Ok(url.to_string());
    }
    if USES_NETLOC.contains(&scheme.as_str()) {
        if !netloc.is_empty() {
            return Ok(urlunparse(&[scheme, netloc, path, params, query, fragment]));
        }
        netloc = b[1].clone();
    }
    if path.is_empty() && params.is_empty() {
        params = b[3].clone();
        if query.is_empty() {
            query = b[4].clone();
        }
        return Ok(urlunparse(&[
            scheme,
            netloc,
            b[2].clone(),
            params,
            query,
            fragment,
        ]));
    }
    let mut base_parts: Vec<&str> = b[2].split('/').collect();
    if base_parts.last() != Some(&"") {
        // (the last item is not a directory, so will not be taken into account in resolving the relative path)
        base_parts.pop();
    }
    let segments: Vec<&str> = if path.starts_with('/') {
        path.split('/').collect()
    } else {
        let mut s: Vec<&str> = base_parts;
        s.extend(path.split('/'));
        // (filter out elements that would cause redundant slashes on re-joining the resolved_path)
        if s.len() > 2 {
            let last = s.len() - 1;
            let middle: Vec<&str> = s[1..last]
                .iter()
                .copied()
                .filter(|x| !x.is_empty())
                .collect();
            let (first, end) = (s[0], s[last]);
            s = std::iter::once(first)
                .chain(middle)
                .chain(std::iter::once(end))
                .collect();
        }
        s
    };
    let mut resolved: Vec<&str> = Vec::new();
    for seg in &segments {
        match *seg {
            ".." => {
                resolved.pop();
            }
            "." => {}
            _ => resolved.push(seg),
        }
    }
    if matches!(segments.last(), Some(&".") | Some(&"..")) {
        // (if the last segment was a relative dir, then we need to append the trailing '/')
        resolved.push("");
    }
    let joined = resolved.join("/");
    let joined = if joined.is_empty() {
        "/".to_string()
    } else {
        joined
    };
    Ok(urlunparse(&[
        scheme, netloc, joined, params, query, fragment,
    ]))
}

/// `urllib.parse.quote(s, safe)`: what is not a letter, a digit, one of `_.-~` or of SAFE (its ASCII), as `%XX` of its UTF-8.
pub fn url_quote(s: &str, safe: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric()
            || b"_.-~".contains(&b)
            || (b < 128 && safe.as_bytes().contains(&b))
        {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// `urllib.parse.unquote_to_bytes(s)` of text: each `%XX` (two hex digits) the byte it names; any other `%`, and the
/// rest, as it is (in UTF-8).
pub fn unquote_to_bytes(s: &str) -> Vec<u8> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && b.get(i + 1).is_some_and(u8::is_ascii_hexdigit)
            && b.get(i + 2).is_some_and(u8::is_ascii_hexdigit)
        {
            out.push(u8::from_str_radix(&s[i + 1..i + 3], 16).unwrap_or(b'%'));
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    out
}

/// The runs of a text, as `urllib.parse.unquote` cuts it (`_asciire.split`): (whether the run is ASCII, the run).
fn ascii_runs(s: &str) -> Vec<(bool, &str)> {
    let mut out: Vec<(bool, &str)> = Vec::new();
    let mut start = 0;
    for (i, c) in s.char_indices() {
        if i > start && c.is_ascii() != s[start..].starts_with(|x: char| x.is_ascii()) {
            out.push((s[start..i].is_ascii(), &s[start..i]));
            start = i;
        }
    }
    if start < s.len() {
        out.push((s[start..].is_ascii(), &s[start..]));
    }
    out
}

/// `urllib.parse.unquote(s)`: each run of ASCII with its `%XX` read as UTF-8 (what is none of it replaced, a
/// character for each bad stretch, as Python's 'replace' does), the rest as it is.
pub fn unquote(s: &str) -> String {
    if !s.contains('%') {
        return s.to_string();
    }
    ascii_runs(s)
        .into_iter()
        .map(|(ascii, run)| {
            if ascii {
                String::from_utf8_lossy(&unquote_to_bytes(run)).into_owned()
            } else {
                run.to_string()
            }
        })
        .collect()
}

/// What `urllib.parse.unquote(s, errors='surrogatepass')` gives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unquoted {
    Text(String),
    /// A text with a surrogate standing alone in it (three bytes that write one): Rust's text cannot hold it.
    Lone,
    /// It raises UnicodeDecodeError (bytes that are no UTF-8 and no surrogate written as UTF-8 would be).
    Raises,
}

/// `urllib.parse.unquote(s, errors='surrogatepass')`.
pub fn unquote_surrogatepass(s: &str) -> Unquoted {
    if !s.contains('%') {
        return Unquoted::Text(s.to_string());
    }
    let (mut out, mut lone) = (String::new(), false);
    for (ascii, run) in ascii_runs(s) {
        if !ascii {
            out.push_str(run);
            continue;
        }
        let mut b: &[u8] = &unquote_to_bytes(run);
        loop {
            match std::str::from_utf8(b) {
                Ok(t) => {
                    out.push_str(t);
                    break;
                }
                Err(e) => {
                    let ok = e.valid_up_to();
                    out.push_str(std::str::from_utf8(&b[..ok]).unwrap_or(""));
                    let rest = &b[ok..];
                    // (a surrogate as UTF-8 would write it: ED A0..BF 80..BF)
                    if rest.len() >= 3
                        && rest[0] == 0xED
                        && (0xA0..=0xBF).contains(&rest[1])
                        && (0x80..=0xBF).contains(&rest[2])
                    {
                        lone = true;
                        b = &rest[3..];
                    } else {
                        return Unquoted::Raises;
                    }
                }
            }
        }
    }
    if lone {
        Unquoted::Lone
    } else {
        Unquoted::Text(out)
    }
}

// ---------- the idna codec ----------

/// `s.encode('idna')`, as text: each label of a name as the network writes it (nameprep, then punycode with its
/// `xn--`). Err: the words of the UnicodeError it raises (a label empty or too long, a character nameprep forbids).
pub fn idna_encode(s: &str) -> Result<String, String> {
    idna_labels(s).map_err(|e| format!("encoding with 'idna' codec failed (UnicodeError: {e})"))
}

fn idna_labels(s: &str) -> Result<String, String> {
    if s.is_empty() {
        return Ok(String::new());
    }
    if s.is_ascii() {
        // (ASCII name: fast path)
        let labels: Vec<&str> = s.split('.').collect();
        for label in &labels[..labels.len() - 1] {
            if !(1..64).contains(&label.len()) {
                return Err("label empty or too long".into());
            }
        }
        if labels[labels.len() - 1].len() >= 64 {
            return Err("label too long".into());
        }
        return Ok(s.to_string());
    }
    let mut labels: Vec<&str> = s.split(['.', '\u{3002}', '\u{ff0e}', '\u{ff61}']).collect();
    let trailing = if labels.last() == Some(&"") {
        labels.pop();
        "."
    } else {
        ""
    };
    let mut out = String::new();
    for label in labels {
        if !out.is_empty() {
            out.push('.');
        }
        out.push_str(&to_ascii(label)?);
    }
    Ok(out + trailing)
}

/// `encodings.idna.ToASCII(label)`.
fn to_ascii(label: &str) -> Result<String, String> {
    let sized = |l: String| {
        if (1..64).contains(&l.len()) {
            Ok(l)
        } else {
            Err("label empty or too long".to_string())
        }
    };
    if label.is_ascii() {
        return sized(label.to_string());
    }
    let label = nameprep(label)?;
    if label.is_ascii() {
        return sized(label);
    }
    if label.starts_with("xn--") {
        return Err("Label starts with ACE prefix".into());
    }
    sized(format!("xn--{}", punycode(&label)))
}

fn in_ranges(ranges: &[u32], c: char) -> bool {
    let c = c as u32;
    ranges.chunks(2).any(|r| r[0] <= c && c <= r[1])
}

/// `encodings.idna.nameprep`: mapped (B.1 to nothing, B.2), NFKC, refused for a character C.1.2 to C.9 forbid, and
/// the bidi rule. (The tables are Python's, of Unicode 3.2, written out by `tables.py`; NFKC is today's Unicode, where
/// Python's is 3.2's: a character added since then may come out otherwise.)
fn nameprep(label: &str) -> Result<String, String> {
    let mut mapped = String::new();
    for c in label.chars() {
        if NAMEPREP_B1.contains(&(c as u32)) {
            continue;
        }
        match NAMEPREP_MAP.binary_search_by(|(k, _)| k.cmp(&(c as u32))) {
            Ok(i) => mapped.push_str(NAMEPREP_MAP[i].1),
            Err(_) => mapped.push(c),
        }
    }
    let label: String = mapped.nfkc().collect();
    if let Some(c) = label.chars().find(|c| in_ranges(&NAMEPREP_NO, *c)) {
        return Err(format!("Invalid character {}", repr_str(&c.to_string())));
    }
    let rand_al: Vec<bool> = label
        .chars()
        .map(|c| in_ranges(&NAMEPREP_RANDAL, c))
        .collect();
    if rand_al.iter().any(|x| *x) {
        if label.chars().any(|c| in_ranges(&NAMEPREP_L, c)) {
            return Err("Violation of BIDI requirement 2".into());
        }
        if !rand_al[0] || !rand_al[rand_al.len() - 1] {
            return Err("Violation of BIDI requirement 3".into());
        }
    }
    Ok(label)
}

/// `label.encode('punycode')` (RFC 3492).
fn punycode(label: &str) -> String {
    const BASE: u32 = 36;
    const TMIN: u32 = 1;
    const TMAX: u32 = 26;
    let digit = |d: u32| {
        (if d < 26 {
            b'a' + d as u8
        } else {
            b'0' + (d - 26) as u8
        }) as char
    };
    let adapt = |mut delta: u32, first: bool, points: u32| {
        delta = if first { delta / 700 } else { delta / 2 };
        delta += delta / points;
        let mut k = 0;
        while delta > ((BASE - TMIN) * TMAX) / 2 {
            delta /= BASE - TMIN;
            k += BASE;
        }
        k + (BASE - TMIN + 1) * delta / (delta + 38)
    };
    let chars: Vec<u32> = label.chars().map(|c| c as u32).collect();
    let mut out: String = label.chars().filter(char::is_ascii).collect();
    let basic = out.len() as u32;
    if basic > 0 {
        out.push('-');
    }
    let (mut n, mut delta, mut bias, mut h) = (128u32, 0u32, 72u32, basic);
    while (h as usize) < chars.len() {
        let m = chars.iter().copied().filter(|c| *c >= n).min().unwrap_or(n);
        delta = delta.wrapping_add((m - n).wrapping_mul(h + 1));
        n = m;
        for &c in &chars {
            if c < n {
                delta = delta.wrapping_add(1);
            }
            if c == n {
                let mut q = delta;
                let mut k = BASE;
                loop {
                    let t = if k <= bias {
                        TMIN
                    } else if k >= bias + TMAX {
                        TMAX
                    } else {
                        k - bias
                    };
                    if q < t {
                        break;
                    }
                    out.push(digit(t + (q - t) % (BASE - t)));
                    q = (q - t) / (BASE - t);
                    k += BASE;
                }
                out.push(digit(q));
                bias = adapt(delta, h == basic, h + 1);
                delta = 0;
                h += 1;
            }
        }
        delta = delta.wrapping_add(1);
        n += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_is_cut_as_urlsplit_cuts_it() {
        let s = urlsplit("HTTP://User:Pw@[::1]:8080/a/b;p?q=1#f").unwrap();
        assert_eq!(
            (
                s.scheme.as_str(),
                s.netloc.as_str(),
                s.path.as_str(),
                s.query.as_str(),
                s.fragment.as_str()
            ),
            ("http", "User:Pw@[::1]:8080", "/a/b;p", "q=1", "f")
        );
        assert_eq!(
            (s.username(), s.password(), s.hostname(), s.port()),
            (
                Some("User".into()),
                Some("Pw".into()),
                Some("::1".into()),
                Ok(Some(8080))
            )
        );
        assert_eq!(urlsplit("http://[::1/").unwrap_err(), "Invalid IPv6 URL");
        assert_eq!(
            urlsplit("http://h:x/").unwrap().port().unwrap_err(),
            "Port could not be cast to integer value as 'x'"
        );
        assert_eq!(
            urlsplit("http://h:70000/").unwrap().port().unwrap_err(),
            "Port out of range 0-65535"
        );
        assert_eq!(
            urljoin("http://a/b/c/d;p?q", "../../g").unwrap(),
            "http://a/g"
        );
        assert_eq!(url_quote("/应用 x", "/"), "/%E5%BA%94%E7%94%A8%20x");
        assert_eq!(
            idna_encode("bücher.example").unwrap(),
            "xn--bcher-kva.example"
        );
        assert_eq!(
            idna_encode("a..b").unwrap_err(),
            "encoding with 'idna' codec failed (UnicodeError: label empty or too long)"
        );
    }
}
