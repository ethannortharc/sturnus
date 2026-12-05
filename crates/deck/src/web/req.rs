//! One request, as the gate and the handlers see it.

/// A request: its method, its path as asked (query and all), its headers (names in lower case, in the order they
/// came, one entry for each line), the address it came from, and its body.
#[derive(Clone, Debug, Default)]
pub struct Req {
    pub method: String,
    pub path: String,
    pub headers: Vec<(String, String)>,
    pub peer: String,
    pub body: Vec<u8>,
}

impl Req {
    pub fn new(method: &str, path: &str, peer: &str, headers: &[(&str, &str)]) -> Req {
        Req {
            method: method.to_string(),
            path: path.to_string(),
            peer: peer.to_string(),
            headers: headers
                .iter()
                .map(|(k, v)| (k.to_lowercase(), v.to_string()))
                .collect(),
            body: Vec::new(),
        }
    }

    /// The first header of a name (as `headers.get`), or none.
    pub fn header(&self, name: &str) -> Option<&str> {
        let name = name.to_lowercase();
        self.headers
            .iter()
            .find(|(k, _)| *k == name)
            .map(|(_, v)| v.as_str())
    }

    /// Every header of a name (as `headers.get_all`).
    pub fn header_all(&self, name: &str) -> Vec<&str> {
        let name = name.to_lowercase();
        self.headers
            .iter()
            .filter(|(k, _)| *k == name)
            .map(|(_, v)| v.as_str())
            .collect()
    }

    /// The path without its query (`path.split('?')[0]`).
    pub fn bare(&self) -> &str {
        self.path.split('?').next().unwrap_or("")
    }

    /// The path without its query and without a fragment: what an action is found by (the gate let it in by this
    /// path, and a query such as "/api/login?/say" must not reach another action than the one let in).
    pub fn action_path(&self) -> &str {
        self.bare().split('#').next().unwrap_or("")
    }

    /// One value of the query, percent-decoded (`parse_qs(...).get(k)[0]`), or none.
    pub fn query(&self, key: &str) -> Option<String> {
        let query = self.path.split_once('?')?.1.split('#').next()?;
        query
            .split('&')
            .filter_map(|pair| pair.split_once('=').or(Some((pair, ""))))
            .find(|(k, v)| unquote(k) == key && !v.is_empty())
            .map(|(_, v)| unquote(v))
    }
}

/// `urllib.parse.unquote_plus`: `+` a space, `%XX` a byte; what is no UTF-8 is replaced.
pub fn unquote(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < bytes.len()
                && bytes.get(i + 1).is_some_and(u8::is_ascii_hexdigit)
                && bytes.get(i + 2).is_some_and(u8::is_ascii_hexdigit) =>
            {
                out.push(u8::from_str_radix(&s[i + 1..i + 3], 16).unwrap_or(b'?'));
                i += 2;
            }
            b => out.push(b),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_is_read_as_the_python_reads_it() {
        let r = Req::new(
            "GET",
            "/api/web?url=http%3A%2F%2F127.0.0.1%3A9%2Fa+b&from=x&empty=#frag",
            "127.0.0.1",
            &[
                ("Cookie", "a=1"),
                ("cookie", "deck=2"),
                ("Host", "localhost:7788"),
            ],
        );
        assert_eq!((r.bare(), r.action_path()), ("/api/web", "/api/web"));
        assert_eq!(r.query("url").as_deref(), Some("http://127.0.0.1:9/a b"));
        assert_eq!(
            (
                r.query("from").as_deref(),
                r.query("empty"),
                r.query("none")
            ),
            (Some("x"), None, None)
        );
        assert_eq!(
            (r.header("cookie"), r.header_all("Cookie"), r.header("HOST")),
            (Some("a=1"), vec!["a=1", "deck=2"], Some("localhost:7788"))
        );
        assert_eq!(
            Req::new("POST", "/api/login#/say", "", &[]).action_path(),
            "/api/login"
        );
        assert_eq!(unquote("%E4%B8%80%zz%"), "一%zz%");
    }
}
