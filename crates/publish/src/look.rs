//! The numbers, read back: a loop of the plugin's, and the fetchers it calls.
//!
//! Every post whose platform has a fetcher is looked at once a day (and when the person presses 「现在看」), the newest
//! first, at most `LOOKS_A_PASS` looks a pass, one at a time, `LOOK_WAIT` each, at most `LOOK_BYTES` read. A failure
//! is kept as the post's last fault (secrets hidden, `FAULT_MOST` characters) and tried again the next day, not
//! sooner. So is a piece whose link is a repository on GitHub: its stars, once a day.
//!
//! A fetcher is a function of (the post's id there, a secret) to numbers. Its address is fixed here, per kind; a
//! platform file names only the kind (`track.kind`), never an address, and the post's id is held to the kind's own
//! shape before it is put into one. A request carries a generic client name (`sturnus-publish`), the post's public
//! id, and for YouTube the key: nothing else of the person's (no name, no address, no token of the deck's; no
//! cookie, no proxy). An answer that sends elsewhere is followed only within the same host, three times at most.
//! The base of each address is a parameter (`Bases`): the tests give a stand-in server of their own on 127.0.0.1.

use std::io::Read;
use std::time::{Duration, Instant};

use serde_json::Value;

use super::platforms;
use super::store::{self, Stat};
use super::{Publish, day_of, fault_kept};

/// Looks a pass at most, seconds each, bytes read each.
pub const LOOKS_A_PASS: usize = 40;
pub const LOOK_WAIT: Duration = Duration::from_secs(10);
pub const LOOK_BYTES: u64 = 256 << 10;
/// Redirects followed within one host, at most.
pub const HOPS_MOST: usize = 3;
/// The name requests go by.
pub const CLIENT: &str = "sturnus-publish";
/// The secret the YouTube fetcher reads.
pub const YOUTUBE_KEY: &str = "youtube_api_key";

/// How the numbers of a post on P come: `day`, read here once a day; `key`, read so once the key its reader needs is
/// set (HAS says which are); `hand`, written down by the person (the platform names no reader, or its file is at fault).
pub fn numbers_by(p: &platforms::Platform, has: impl Fn(&str) -> bool) -> &'static str {
    match p.track.as_str() {
        _ if !p.usable() => "hand",
        "hn" | "reddit" => "day",
        "youtube" if has(YOUTUBE_KEY) => "day",
        "youtube" => "key",
        _ => "hand",
    }
}

/// Where each kind's numbers are read from: the scheme and host of a fixed address (the path is the code's).
#[derive(Clone, Debug)]
pub struct Bases {
    pub hn: String,
    pub reddit: String,
    pub youtube: String,
    pub github: String,
}

impl Bases {
    /// The platforms' own.
    pub fn real() -> Bases {
        Bases {
            hn: "https://hacker-news.firebaseio.com".into(),
            reddit: "https://www.reddit.com".into(),
            youtube: "https://www.googleapis.com".into(),
            github: "https://api.github.com".into(),
        }
    }

    /// Every kind from one stand-in (a test's server).
    pub fn all_at(base: &str) -> Bases {
        Bases {
            hn: base.into(),
            reddit: base.into(),
            youtube: base.into(),
            github: base.into(),
        }
    }
}

fn ok_chars(s: &str, most: usize, ok: impl Fn(u8) -> bool) -> bool {
    !s.is_empty() && s.len() <= most && s.bytes().all(ok)
}

/// Whether ID is of the shape a post's id of KIND has.
pub fn an_id(kind: &str, id: &str) -> bool {
    match kind {
        "hn" => ok_chars(id, 12, |b| b.is_ascii_digit()),
        "reddit" => ok_chars(id, 12, |b| b.is_ascii_lowercase() || b.is_ascii_digit()),
        "youtube" => {
            id.len() == 11
                && ok_chars(id, 11, |b| {
                    b.is_ascii_alphanumeric() || b == b'-' || b == b'_'
                })
        }
        _ => false,
    }
}

/// The repository a piece's link names (`https://github.com/OWNER/REPO`, a slash or `.git` after it): (owner,
/// repository). None for any other link.
pub fn github_repo(link: &str) -> Option<(String, String)> {
    let rest = link.trim().strip_prefix("https://github.com/")?;
    let rest = rest.trim_end_matches('/');
    let rest = rest.strip_suffix(".git").unwrap_or(rest);
    let (owner, repo) = rest.split_once('/')?;
    let owner_ok = ok_chars(owner, 39, |b| b.is_ascii_alphanumeric() || b == b'-');
    let repo_ok = ok_chars(repo, 100, |b| {
        b.is_ascii_alphanumeric() || b"._-".contains(&b)
    }) && repo != "."
        && repo != "..";
    (owner_ok && repo_ok).then(|| (owner.to_string(), repo.to_string()))
}

/// The address the numbers of the post ID of KIND are read from (KEY for YouTube). None for an id of another shape.
pub fn address(b: &Bases, kind: &str, id: &str, key: &str) -> Option<String> {
    if kind == "github" {
        let (owner, repo) = id.split_once('/')?;
        github_repo(&format!("https://github.com/{owner}/{repo}"))?;
        return Some(format!("{}/repos/{owner}/{repo}", b.github));
    }
    if !an_id(kind, id) {
        return None;
    }
    Some(match kind {
        "hn" => format!("{}/v0/item/{id}.json", b.hn),
        "reddit" => format!("{}/comments/{id}.json", b.reddit),
        "youtube" => {
            if !ok_chars(key, 200, |b| {
                b.is_ascii_alphanumeric() || b == b'-' || b == b'_'
            }) {
                return None;
            }
            format!(
                "{}/youtube/v3/videos?part=statistics&id={id}&key={key}",
                b.youtube
            )
        }
        _ => return None,
    })
}

/// (scheme, host and port) of an address.
fn origin(url: &str) -> Option<&str> {
    let after = url.find("://")? + 3;
    let end = url[after..]
        .find(['/', '?', '#'])
        .map_or(url.len(), |i| after + i);
    Some(&url[..end])
}

fn is_loopback(url: &str) -> bool {
    let o = origin(url).unwrap_or("");
    o.starts_with("http://127.0.0.1:")
        || o == "http://127.0.0.1"
        || o.starts_with("http://localhost:")
}

/// The client: no redirect followed by itself, no proxy, https off this machine held to the system's roots, the
/// whole of a request given WAIT.
fn client(url: &str, wait: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .http_status_as_error(false)
        .max_redirects(0)
        .proxy(None)
        .https_only(!is_loopback(url))
        .timeout_global(Some(wait))
        .user_agent(CLIENT)
        .accept("application/json")
        .tls_config(
            ureq::tls::TlsConfig::builder()
                .root_certs(ureq::tls::RootCerts::PlatformVerifier)
                .build(),
        )
        .build()
        .into()
}

/// The JSON at URL: asked once, with what an answer that sends elsewhere names followed within the same host
/// (`HOPS_MOST`), in `LOOK_WAIT` for all of it, at most `LOOK_BYTES` read. Why not, in English (secrets not yet
/// hidden: the caller hides them).
pub fn get_json(url: &str) -> Result<Value, String> {
    let begun = Instant::now();
    let home = origin(url).ok_or("no address")?.to_string();
    if !(url.starts_with("https://") || is_loopback(url)) {
        return Err("only https is asked".into());
    }
    let mut at = url.to_string();
    for _ in 0..=HOPS_MOST {
        let left = LOOK_WAIT.saturating_sub(begun.elapsed());
        if left.is_zero() {
            return Err("no answer in 10 seconds".into());
        }
        let r = client(&at, left).get(&at).call().map_err(|e| match e {
            ureq::Error::Timeout(_) => "no answer in 10 seconds".to_string(),
            e => format!("it could not be asked: {e}"),
        })?;
        let status = r.status().as_u16();
        if (300..400).contains(&status) {
            let to = r
                .headers()
                .get("location")
                .and_then(|v| v.to_str().ok())
                .unwrap_or("")
                .to_string();
            at = if to.starts_with('/') && !to.starts_with("//") {
                format!("{home}{to}")
            } else if origin(&to) == Some(home.as_str()) {
                to
            } else {
                return Err(format!(
                    "answered {status}, sending elsewhere: not followed to another host"
                ));
            };
            continue;
        }
        match status {
            200 => {}
            404 => return Err("not found there (404)".into()),
            401 | 403 => {
                return Err(format!(
                    "refused ({status}): the platform does not let it be read so"
                ));
            }
            429 => {
                return Err(
                    "refused for now (429, too many requests): tried again tomorrow".into(),
                );
            }
            s => return Err(format!("answered {s}")),
        }
        let mut body = Vec::new();
        r.into_body()
            .into_with_config()
            .limit(LOOK_BYTES)
            .reader()
            .take(LOOK_BYTES + 1)
            .read_to_end(&mut body)
            .map_err(|_| format!("more than {} KB, or broken off", LOOK_BYTES >> 10))?;
        return serde_json::from_slice(&body).map_err(|_| "its answer is no JSON".to_string());
    }
    Err(format!("sent elsewhere more than {HOPS_MOST} times"))
}

fn num(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse::<f64>().ok(),
        _ => None,
    }
    .filter(|f| f.is_finite())
}

/// The numbers in what KIND's address answered: (name, value). Why not, when it holds none.
pub fn numbers(kind: &str, v: &Value) -> Result<Vec<(String, f64)>, String> {
    let take = |pairs: &[(&str, &Value)]| -> Vec<(String, f64)> {
        pairs
            .iter()
            .filter_map(|(n, v)| num(v).map(|x| (n.to_string(), x)))
            .collect()
    };
    let got = match kind {
        "hn" => {
            if v.is_null() {
                return Err("there is no such item".into());
            }
            take(&[("points", &v["score"]), ("comments", &v["descendants"])])
        }
        "reddit" => {
            let d = &v[0]["data"]["children"][0]["data"];
            take(&[("points", &d["score"]), ("comments", &d["num_comments"])])
        }
        "youtube" => {
            let s = &v["items"][0]["statistics"];
            if v["items"].as_array().is_some_and(Vec::is_empty) {
                return Err("there is no such video, or it is not public".into());
            }
            take(&[
                ("views", &s["viewCount"]),
                ("likes", &s["likeCount"]),
                ("comments", &s["commentCount"]),
            ])
        }
        "github" => take(&[("stars", &v["stargazers_count"])]),
        _ => vec![],
    };
    if got.is_empty() {
        Err("its answer holds none of the numbers".into())
    } else {
        Ok(got)
    }
}

/// The numbers of the post ID of KIND (KEY for YouTube), read now.
pub fn fetch(b: &Bases, kind: &str, id: &str, key: &str) -> Result<Vec<(String, f64)>, String> {
    let url = address(b, kind, id, key)
        .ok_or("its id there is not of the shape the platform's ids have")?;
    numbers(kind, &get_json(&url)?)
}

impl Publish {
    /// The numbers of one post (by its version's id) read now and kept, or its fault kept. Why not, as kept.
    pub fn look_post(&self, version: &str) -> Result<(), String> {
        let now = self.now();
        let (post, v) = match self.book.read(|c| {
            Ok((
                store::post_get(c, version)?,
                store::version_get(c, version)?,
            ))
        }) {
            Ok((Some(p), Some(v))) => (p, v),
            _ => return Err("no such post".into()),
        };
        let kind = platforms::one(&self.own, &v.platform)
            .filter(platforms::Platform::usable)
            .map(|p| p.track)
            .unwrap_or_else(|| "none".into());
        let got = match kind.as_str() {
            "hn" | "reddit" => fetch(&self.bases, &kind, &post.pid, ""),
            "youtube" => {
                match self
                    .secrets
                    .get(YOUTUBE_KEY, "publish: the numbers of YouTube videos", now)
                {
                    Some(key) => {
                        fetch(&self.bases, &kind, &post.pid, &key).map_err(|e| fault_kept(&e, &key))
                    }
                    None => Err(format!(
                        "no secret {YOUTUBE_KEY} is set: set it on the platforms' page"
                    )),
                }
            }
            _ => Err("its numbers are not read by the deck: write them down by hand".into()),
        };
        let fault = match &got {
            Ok(_) => String::new(),
            Err(e) => fault_kept(e, ""),
        };
        let day = day_of(now);
        self.book
            .tx(|c| {
                if let Ok(nums) = &got {
                    for (name, value) in nums {
                        store::stat_put(
                            c,
                            &Stat {
                                of: version.into(),
                                day,
                                name: name.clone(),
                                value: *value,
                                by: "fetched".into(),
                                at: now,
                            },
                        )?;
                    }
                }
                store::post_looked(c, version, now, &fault)
            })
            .map_err(|e| format!("{e}"))?;
        if fault.is_empty() { Ok(()) } else { Err(fault) }
    }

    /// The stars of a piece whose link is a repository on GitHub, read now and kept, or the fault kept.
    pub fn look_piece(&self, piece: &str) -> Result<(), String> {
        let now = self.now();
        let Ok(Some(p)) = self.book.read(|c| store::piece_get(c, piece)) else {
            return Err("no such piece".into());
        };
        let Some((owner, repo)) = github_repo(&p.link) else {
            return Err("its link is no repository on GitHub".into());
        };
        let got = fetch(&self.bases, "github", &format!("{owner}/{repo}"), "");
        let fault = got
            .as_ref()
            .err()
            .map(|e| fault_kept(e, ""))
            .unwrap_or_default();
        let day = day_of(now);
        self.book
            .tx(|c| {
                if let Ok(nums) = &got {
                    for (name, value) in nums {
                        store::stat_put(
                            c,
                            &Stat {
                                of: piece.into(),
                                day,
                                name: name.clone(),
                                value: *value,
                                by: "fetched".into(),
                                at: now,
                            },
                        )?;
                    }
                }
                store::piece_looked(c, piece, now, &fault)
            })
            .map_err(|e| format!("{e}"))?;
        if fault.is_empty() { Ok(()) } else { Err(fault) }
    }

    /// What is due a look today: posts whose platform has a fetcher and pieces whose link is a repository, not looked
    /// at today (a failure counts as a look), the newest first, `LOOKS_A_PASS` at most. Each a post's version id or
    /// a piece's id.
    pub fn due(&self) -> Vec<String> {
        let today = day_of(self.now());
        let (all, _) = platforms::all(&self.own);
        let fetched = |id: &str| {
            all.iter().any(|p| {
                p.id == id && p.usable() && matches!(p.track.as_str(), "hn" | "reddit" | "youtube")
            })
        };
        let Ok((posts, pieces)) = self.book.read(|c| {
            let posts: Vec<(f64, String, f64, String)> = store::posts(c)?
                .into_iter()
                .filter_map(|p| {
                    let v = store::version_get(c, &p.version).ok().flatten()?;
                    Some((p.at, p.version, p.looked, v.platform))
                })
                .collect();
            Ok((posts, store::pieces(c)?))
        }) else {
            return vec![];
        };
        let fresh = |looked: f64| looked > 0.0 && day_of(looked) >= today;
        let mut due: Vec<(f64, String)> = posts
            .into_iter()
            .filter(|(_, _, looked, platform)| !fresh(*looked) && fetched(platform))
            .map(|(at, v, _, _)| (at, v))
            .collect();
        due.extend(
            pieces
                .into_iter()
                .filter(|p| {
                    p.state != "dropped" && !fresh(p.looked) && github_repo(&p.link).is_some()
                })
                .map(|p| (p.made, p.id)),
        );
        due.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        due.into_iter()
            .take(LOOKS_A_PASS)
            .map(|(_, id)| id)
            .collect()
    }

    /// One look at THING (a post's version id, or a piece's id), unless one is under way.
    pub fn look(&self, thing: &str) -> Result<(), String> {
        if !self.with(|l| l.looking.insert(thing.to_string())) {
            return Err("being looked at already".into());
        }
        let r = if super::is_piece_id(thing) {
            self.look_piece(thing)
        } else {
            self.look_post(thing)
        };
        self.with(|l| l.looking.remove(thing));
        r
    }

    /// The loop: what is due, one at a time. The seconds to rest.
    pub fn look_pass(&self) -> f64 {
        for thing in self.due() {
            if self.is_off() {
                break;
            }
            let _ = self.look(&thing);
        }
        300.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_is_the_code_s_and_an_id_has_its_kind_s_shape() {
        let b = Bases::real();
        assert_eq!(
            address(&b, "hn", "4242", "").as_deref(),
            Some("https://hacker-news.firebaseio.com/v0/item/4242.json")
        );
        assert_eq!(address(&b, "hn", "42/../x", ""), None);
        assert_eq!(
            address(&b, "reddit", "1abc", "").as_deref(),
            Some("https://www.reddit.com/comments/1abc.json")
        );
        assert_eq!(address(&b, "youtube", "abcdefghijk", "k&x=1"), None);
        assert_eq!(address(&b, "none", "1", ""), None);
        assert_eq!(
            github_repo("https://github.com/OWNER/REPO.git")
                .map(|(o, r)| format!("{o}/{r}"))
                .as_deref(),
            Some("OWNER/REPO")
        );
        for bad in [
            "https://github.com/OWNER",
            "https://github.com/a/../b",
            "https://example.invalid/a/b",
            "https://github.com/a/b/c",
        ] {
            assert_eq!(github_repo(bad), None, "{bad}");
        }
    }

    #[test]
    fn numbers_are_read_from_each_kind_s_answer() {
        let hn = serde_json::json!({"score": 12, "descendants": 3});
        assert_eq!(
            numbers("hn", &hn).unwrap(),
            vec![("points".into(), 12.0), ("comments".into(), 3.0)]
        );
        let yt = serde_json::json!({"items": [{"statistics": {"viewCount": "100", "likeCount": "7", "commentCount": "2"}}]});
        assert_eq!(numbers("youtube", &yt).unwrap().len(), 3);
        assert!(numbers("youtube", &serde_json::json!({"items": []})).is_err());
        assert!(numbers("hn", &Value::Null).is_err());
    }
}
