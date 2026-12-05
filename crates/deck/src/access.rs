//! Who may come in: the token, the browsers signed in with it, the phones paired. (`sturnus`: `write_private`,
//! `access_locked`, `access_read`, `access_data`, `access_mtime`, the class `Access`.)
//!
//! Every page and call needs the token once per browser; the browser then holds a session cookie for 30 days. The
//! file (`access.json` beside the settings, 0600) holds the token and only hashes of the cookies, codes and keys. It
//! is read, changed and written with no other thread or process in between: the service, `sturnus token` and
//! `sturnus pair` all write it.

use std::collections::{HashMap, VecDeque};
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::io::AsRawFd;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use base64::Engine;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use sturnus_base::{now, py, tx};

pub const DAY: f64 = 86400.0;
/// (no 0/O, 1/I/L: a code read off a screen and typed)
pub const PAIR_ABC: &str = "ABCDEFGHJKMNPQRSTUVWXYZ23456789";
pub const PAIR_LIFE: f64 = 600.0;

/// The access file: beside the settings (0600: the token, the signed-in browsers, the paired phones).
pub fn access_path() -> PathBuf {
    sturnus_base::paths::conf()
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_default()
        .join("access.json")
}

fn random(n: usize) -> Vec<u8> {
    let mut bytes = vec![0u8; n];
    getrandom::fill(&mut bytes).expect("the system gives random bytes");
    bytes
}

/// Python's `secrets.token_urlsafe(n)`.
pub fn token_urlsafe(n: usize) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(random(n))
}

/// Whether two texts are the same, in a time that does not tell where they differ (`hmac.compare_digest`).
fn same(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    let mut diff = a.len() ^ b.len();
    for i in 0..a.len().max(b.len()) {
        diff |= (a.get(i).copied().unwrap_or(0) ^ b.get(i).copied().unwrap_or(0)) as usize;
    }
    diff == 0
}

/// All of it or none: written beside the file (0600), then put in its place, so no reader sees half a file.
pub fn write_private(path: &Path, data: &Value) -> std::io::Result<()> {
    let dir = path.parent().unwrap_or(Path::new(""));
    std::fs::create_dir_all(dir)?;
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("file");
    let tmp = dir.join(
        format!(
            ".{name}.{}.{:?}.tmp",
            std::process::id(),
            std::thread::current().id()
        )
        .replace(['(', ')'], ""),
    );
    let mut f = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&tmp)?;
    f.write_all(py::dumps(data, true).as_bytes())?;
    f.sync_all()?;
    drop(f);
    std::fs::rename(&tmp, path)
}

/// The access file's read-change-write, one process at a time: held while this lives.
pub struct AccessLock(File);

pub fn access_locked(path: &Path) -> std::io::Result<AccessLock> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut lock = path.as_os_str().to_owned();
    lock.push(".lock");
    let f = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .open(lock)?;
    // SAFETY: flock on a descriptor this function owns.
    if unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(AccessLock(f))
}

impl Drop for AccessLock {
    fn drop(&mut self) {
        // SAFETY: the descriptor is this lock's own and still open.
        unsafe { libc::flock(self.0.as_raw_fd(), libc::LOCK_UN) };
    }
}

/// The access file (`{}` when there is none). One that cannot be read is an error, never a reason for a new token:
/// that would sign out every browser and phone.
pub fn access_read(path: &Path) -> anyhow::Result<Map<String, Value>> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Map::new()),
        Err(e) => return Err(e.into()),
    };
    match serde_json::from_str::<Value>(&text)? {
        Value::Object(d) => Ok(d),
        _ => anyhow::bail!("{} is not an object", path.display()),
    }
}

/// The access data, made when there is none (or anew, with `rotate`: a new token signs every browser and phone out).
/// An error is what the command line says and stops with.
pub fn access_data(path: &Path, rotate: bool) -> anyhow::Result<Map<String, Value>> {
    let _lock = access_locked(path)?;
    let mut d = if rotate {
        Map::new()
    } else {
        access_read(path).map_err(|e| anyhow::anyhow!("{} cannot be read ({e}); `sturnus token --rotate` makes a new one (everyone signs in again)", path.display()))?
    };
    if rotate || !py::truthy(d.get("token").unwrap_or(&Value::Null)) {
        d = Map::new();
        d.insert("token".into(), json!(token_urlsafe(24)));
        d.insert("sessions".into(), json!({}));
        write_private(path, &Value::Object(d.clone()))?;
    }
    Ok(d)
}

pub fn access_mtime(path: &Path) -> i128 {
    use std::os::unix::fs::MetadataExt;
    std::fs::metadata(path)
        .map(|m| m.mtime() as i128 * 1_000_000_000 + m.mtime_nsec() as i128)
        .unwrap_or(0)
}

struct State {
    /// (who → when they tried a wrong token or code: each caller its own count)
    fails: HashMap<String, VecDeque<f64>>,
    d: Map<String, Value>,
    mtime: i128,
}

pub struct Access {
    path: PathBuf,
    state: Mutex<State>,
}

/// One paired phone, as it is listed.
#[derive(Clone, Debug, PartialEq)]
pub struct Device {
    pub key: String,
    pub name: String,
    pub at: f64,
    pub seen: Option<f64>,
    pub who: Option<String>,
}

impl Access {
    /// The access of the settings in use.
    pub fn new() -> anyhow::Result<Access> {
        Self::open(&access_path())
    }

    pub fn open(path: &Path) -> anyhow::Result<Access> {
        let d = access_data(path, false)?;
        Ok(Access {
            path: path.to_path_buf(),
            state: Mutex::new(State {
                fails: HashMap::new(),
                d,
                mtime: access_mtime(path),
            }),
        })
    }

    /// (`sturnus token --rotate` and `sturnus pair` write the file under the running service)
    fn fresh(&self, s: &mut State, force: bool) {
        let m = access_mtime(&self.path);
        if force || m != s.mtime {
            // (one that cannot be read: kept as it was; read again next time)
            if let Ok(d) = access_read(&self.path)
                && py::truthy(d.get("token").unwrap_or(&Value::Null))
            {
                s.d = d;
                s.mtime = m;
            }
        }
    }

    /// Read, change and save the file with no other thread or process in between.
    fn changing<T>(&self, f: impl FnOnce(&mut State, &dyn Fn(&mut State)) -> T) -> T {
        let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let _lock = access_locked(&self.path);
        self.fresh(&mut s, true);
        let save = |s: &mut State| {
            if let Err(e) = write_private(&self.path, &Value::Object(s.d.clone())) {
                tracing::error!("the access file could not be written: {e}");
            }
            s.mtime = access_mtime(&self.path);
        };
        f(&mut s, &save)
    }

    /// (what is kept is a hash: the file holds no live cookie)
    pub fn key(sid: &str) -> String {
        Sha256::digest(sid.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    fn tries(s: &State, who: &str, now: f64) -> usize {
        s.fails
            .get(who)
            .map_or(0, |v| v.iter().filter(|t| now - **t < 600.0).count())
    }

    fn wrong(s: &mut State, who: &str, now: f64) {
        if s.fails.len() > 200 {
            s.fails
                .retain(|_, v| v.back().is_some_and(|t| now - *t < 600.0));
        }
        let v = s.fails.entry(who.to_string()).or_default();
        if v.len() == 20 {
            v.pop_front();
        }
        v.push_back(now);
    }

    fn table<'a>(d: &'a Map<String, Value>, name: &str) -> Option<&'a Map<String, Value>> {
        d.get(name).and_then(Value::as_object)
    }

    fn table_mut<'a>(d: &'a mut Map<String, Value>, name: &str) -> &'a mut Map<String, Value> {
        let slot = d.entry(name.to_string()).or_insert_with(|| json!({}));
        if !slot.is_object() {
            *slot = json!({});
        }
        slot.as_object_mut().expect("just made an object")
    }

    /// Whether a browser's cookie is a sign-in that holds.
    pub fn check(&self, sid: &str) -> bool {
        let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
        self.fresh(&mut s, false);
        if sid.is_empty() {
            return false;
        }
        let at = Self::table(&s.d, "sessions")
            .and_then(|t| t.get(&Self::key(sid)))
            .map(|v| py::num0(py::get(v, "at")));
        at.is_some_and(|at| now() - at < 30.0 * DAY)
    }

    /// A browser signs in with the token: its cookie, or why not.
    pub fn login(&self, token: &str, who: &str) -> (Option<String>, String) {
        let now = now();
        self.changing(|s, save| {
            if Self::tries(s, who, now) >= 8 {
                return (
                    None,
                    tx(
                        "试错太多次，10 分钟后再试",
                        "Too many wrong tries; try again in 10 minutes",
                    )
                    .to_string(),
                );
            }
            let mine =
                s.d.get("token")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
            if !same(token, &mine) {
                Self::wrong(s, who, now);
                return (None, tx("令牌不对", "Wrong token").to_string());
            }
            let sid = token_urlsafe(32);
            let sessions = Self::table_mut(&mut s.d, "sessions");
            sessions.retain(|_, v| now - py::num0(py::get(v, "at")) < 30.0 * DAY);
            sessions.insert(Self::key(&sid), json!({"at": now, "who": who}));
            save(s);
            (Some(sid), String::new())
        })
    }

    /// A browser's sign-in or a phone's key taken away, by the hash it is listed under.
    pub fn drop_key(&self, key: &str) {
        self.changing(|s, save| {
            let a = Self::table_mut(&mut s.d, "sessions")
                .remove(key)
                .is_some_and(|v| py::truthy(&v));
            let b = !a
                && s.d
                    .get_mut("devices")
                    .and_then(Value::as_object_mut)
                    .and_then(|t| t.remove(key))
                    .is_some_and(|v| py::truthy(&v));
            if a || b {
                save(s);
            }
        })
    }

    // (the phone app: a pairing code made here, typed or scanned on the phone, buys that phone a key of its own; the
    // key is sent as "Authorization: Bearer", kept as a hash, and holds until the phone is taken out or the token rotated)

    /// A new code; any earlier one stops working (a code once shown on a screen may have been seen).
    pub fn pair_code(&self) -> String {
        let abc: Vec<char> = PAIR_ABC.chars().collect();
        let mut code = String::new();
        while code.len() < 8 {
            // (each letter as likely as any other: a byte that would favour the first ones is passed over)
            for b in random(16) {
                if (b as usize) < 256 - 256 % abc.len() && code.len() < 8 {
                    code.push(abc[b as usize % abc.len()]);
                }
            }
        }
        self.changing(|s, save| {
            let mut codes = Map::new();
            codes.insert(Self::key(&code), json!(now() + PAIR_LIFE));
            s.d.insert("codes".into(), Value::Object(codes));
            save(s);
        });
        code
    }

    /// A phone pairs with a code: its key, or why not.
    pub fn pair(&self, code: &str, device: &str, who: &str) -> (Option<String>, String) {
        let now = now();
        let code: String = code
            .to_uppercase()
            .chars()
            .filter(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
            .collect();
        self.changing(|s, save| {
            if Self::tries(s, who, now) >= 8 {
                return (None, tx("试错太多次，10 分钟后再试", "Too many wrong tries; try again in 10 minutes").to_string());
            }
            // (used once: a code that worked is gone, as is one that ran out)
            let until = s.d.get_mut("codes").and_then(Value::as_object_mut).and_then(|c| c.remove(&Self::key(&code))).map_or(0.0, |v| py::num0(&v));
            if until < now {
                Self::wrong(s, who, now);
                return (None, tx("配对码不对，或者已经过期：在电脑上的设置 → 访问里再生成一个", "Wrong or expired pairing code: make a new one in Settings → Access on the computer").to_string());
            }
            let key = token_urlsafe(32);
            let name: String = device.split_whitespace().collect::<Vec<_>>().join(" ");
            let name = sturnus_base::py_slice(&name, 0, 60);
            let name = if name.is_empty() { "iPhone" } else { name };
            Self::table_mut(&mut s.d, "devices").insert(Self::key(&key), json!({"name": name, "at": now, "seen": now, "who": who}));
            save(s);
            (Some(key), String::new())
        })
    }

    /// The paired phone a key belongs to, or None.
    pub fn device(&self, key: &str) -> Option<Value> {
        if key.is_empty() {
            return None;
        }
        let h = Self::key(key);
        let found = {
            let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
            self.fresh(&mut s, false);
            Self::table(&s.d, "devices")
                .and_then(|t| t.get(&h))
                .cloned()
        };
        let d = found.filter(py::truthy)?;
        // (when it was last seen, to the hour: not a write per call)
        if now() - py::num0(py::get(&d, "seen")) > 3600.0 {
            return self.changing(|s, save| {
                let d =
                    s.d.get_mut("devices")
                        .and_then(Value::as_object_mut)
                        .and_then(|t| t.get_mut(&h))
                        .filter(|d| py::truthy(d))?;
                if let Some(o) = d.as_object_mut() {
                    o.insert("seen".into(), json!(now()));
                }
                let out = d.clone();
                save(s);
                Some(out)
            });
        }
        Some(d)
    }

    /// The paired phones, the latest first.
    pub fn devices(&self) -> Vec<Device> {
        let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
        self.fresh(&mut s, false);
        let mut out: Vec<Device> = Self::table(&s.d, "devices")
            .map(|t| {
                t.iter()
                    .map(|(k, v)| Device {
                        key: k.clone(),
                        name: py::text(py::get(v, "name")),
                        at: py::num0(py::get(v, "at")),
                        seen: py::num(py::get(v, "seen")),
                        who: py::get(v, "who").as_str().map(str::to_string),
                    })
                    .collect()
            })
            .unwrap_or_default();
        out.sort_by(|a, b| b.at.partial_cmp(&a.at).unwrap_or(std::cmp::Ordering::Equal));
        out
    }

    /// The paired phones as the page's settings list them, the latest first: each value as the file holds it.
    /// (`Access.devices`, as it is sent.)
    pub fn devices_listed(&self) -> Vec<Value> {
        let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
        self.fresh(&mut s, false);
        let mut rows: Vec<(String, Value)> = Self::table(&s.d, "devices")
            .map(|t| t.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
            .unwrap_or_default();
        rows.sort_by(|a, b| {
            py::num0(py::get(&b.1, "at"))
                .partial_cmp(&py::num0(py::get(&a.1, "at")))
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        rows.into_iter()
            .map(|(k, v)| {
                json!({"key": k, "name": py::get(&v, "name"), "at": py::get(&v, "at"),
                       "seen": py::get(&v, "seen"), "who": py::get(&v, "who")})
            })
            .collect()
    }

    /// The browsers signed in, the latest first: `(key, who, at, me)`, `me` for the one that asks.
    pub fn listing(&self, mine: &str) -> Vec<Value> {
        let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
        self.fresh(&mut s, false);
        let mut rows: Vec<(String, Value)> = Self::table(&s.d, "sessions")
            .map(|t| t.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
            .unwrap_or_default();
        rows.sort_by(|a, b| {
            py::num0(py::get(&b.1, "at"))
                .partial_cmp(&py::num0(py::get(&a.1, "at")))
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        rows.into_iter().map(|(k, v)| json!({"key": k, "who": py::get(&v, "who"), "at": py::get(&v, "at"), "me": k == mine})).collect()
    }

    /// The token, for `sturnus token` and the tests.
    pub fn token(&self) -> String {
        let s = self.state.lock().unwrap_or_else(|e| e.into_inner());
        s.d.get("token")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string()
    }
}

#[cfg(test)]
mod tests {
    //! `tests/test_app.py`: `Pairing` and `AccessFile`, by name.
    use super::*;

    fn fresh() -> (tempfile::TempDir, PathBuf, Access) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("conf").join("access.json");
        let a = Access::open(&path).unwrap();
        (dir, path, a)
    }

    #[test]
    fn test_a_code_pairs_one_phone_once() {
        let (_d, _p, a) = fresh();
        let code = a.pair_code();
        assert!(
            code.len() == 8 && code.chars().all(|c| PAIR_ABC.contains(c)),
            "{code}"
        );
        // (as typed: a dash, any case)
        let (key, msg) = a.pair(
            &format!("{}-{}", &code[..4], code[4..].to_lowercase()),
            "Someone’s iPhone",
            "tailnet",
        );
        let key = key.expect(&msg);
        assert_eq!(a.device(&key).unwrap()["name"], "Someone’s iPhone");
        let (again, msg) = a.pair(&code, "another", "tailnet");
        assert!(again.is_none());
        assert!(msg.contains("配对码"));
    }

    #[test]
    fn test_a_code_that_ran_out_pairs_nothing() {
        let (_d, path, a) = fresh();
        let code = a.pair_code();
        let mut d = access_read(&path).unwrap();
        d["codes"][Access::key(&code)] = json!(now() - 1.0);
        write_private(&path, &Value::Object(d)).unwrap();
        assert!(a.pair(&code, "x", "tailnet").0.is_none());
    }

    #[test]
    fn test_wrong_codes_are_counted_with_wrong_tokens() {
        let (_d, _p, a) = fresh();
        for _ in 0..8 {
            assert!(a.pair("AAAAAAAA", "x", "tailnet").0.is_none());
        }
        let code = a.pair_code();
        let (key, msg) = a.pair(&code, "x", "tailnet");
        assert!(key.is_none());
        assert!(msg.contains("10"));
    }

    #[test]
    fn test_the_file_keeps_only_hashes() {
        let (_d, path, a) = fresh();
        let code = a.pair_code();
        let key = a.pair(&code, "phone", "tailnet").0.unwrap();
        let raw = std::fs::read_to_string(&path).unwrap();
        assert!(!raw.contains(&key) && !raw.contains(&code));
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }

    #[test]
    fn test_taking_a_phone_out_ends_its_key() {
        let (_d, _p, a) = fresh();
        let key = a.pair(&a.pair_code(), "phone", "tailnet").0.unwrap();
        let devices = a.devices();
        assert_eq!(devices.len(), 1);
        a.drop_key(&devices[0].key);
        assert!(a.device(&key).is_none());
    }

    #[test]
    fn test_a_new_token_signs_out_phones_too() {
        let (_d, path, a) = fresh();
        let key = a.pair(&a.pair_code(), "phone", "tailnet").0.unwrap();
        access_data(&path, true).unwrap();
        assert!(Access::open(&path).unwrap().device(&key).is_none());
    }

    #[test]
    fn test_no_key_and_a_wrong_key_are_nobody() {
        let (_d, _p, a) = fresh();
        a.pair(&a.pair_code(), "phone", "tailnet");
        assert!(a.device("").is_none());
        assert!(a.device("not-a-key").is_none());
    }

    #[test]
    fn test_a_file_read_half_written_signs_nobody_out() {
        let (_d, path, a) = fresh();
        let key = a.pair(&a.pair_code(), "phone", "tailnet").0.unwrap();
        let token = a.token();
        std::fs::write(&path, "").unwrap(); // (empty, as a reader could once catch it mid-write)
        assert!(a.device("x").is_none());
        assert_eq!(a.token(), token);
        assert!(a.device(&key).is_some());
        let e = access_data(&path, false).unwrap_err().to_string();
        assert!(
            e.contains("cannot be read") && e.contains("sturnus token --rotate"),
            "{e}"
        );
        // (and the way out is the one the message names)
        assert_ne!(access_data(&path, true).unwrap()["token"], json!(token));
    }

    #[test]
    fn test_writes_from_two_processes_both_stay() {
        let (_d, path, a) = fresh();
        let code = a.pair_code(); // (as `sturnus pair` would, in its own process: another Access over the same file)
        let other = Access::open(&path).unwrap();
        let key = other.pair(&code, "phone", "tailnet").0.unwrap();
        let sid = a.login(&a.token(), "browser").0.unwrap();
        let fresh = Access::open(&path).unwrap();
        assert!(fresh.device(&key).is_some());
        assert!(fresh.check(&sid));
    }

    #[test]
    fn test_a_new_code_ends_the_one_before() {
        let (_d, _p, a) = fresh();
        let (old, new) = (a.pair_code(), a.pair_code());
        assert!(a.pair(&old, "x", "tailnet").0.is_none());
        assert!(a.pair(&new, "x", "tailnet").0.is_some());
    }

    #[test]
    fn test_wrong_tries_are_counted_per_caller() {
        let (_d, _p, a) = fresh();
        for _ in 0..8 {
            a.pair("AAAAAAAA", "x", "本机");
        }
        assert!(a.pair(&a.pair_code(), "x", "本机").1.contains("10"));
        assert!(
            a.pair(&a.pair_code(), "x", "my-iphone (192.0.2.3)")
                .0
                .is_some()
        );
    }

    #[test]
    fn a_wrong_token_signs_nobody_in_and_the_right_one_does() {
        let (_d, _p, a) = fresh();
        assert_eq!(a.login("nope", "browser"), (None, "令牌不对".to_string()));
        let sid = a.login(&a.token(), "browser").0.unwrap();
        assert!(a.check(&sid) && !a.check("other") && !a.check(""));
        let rows = a.listing(&Access::key(&sid));
        assert_eq!(
            (rows.len(), &rows[0]["me"], &rows[0]["who"]),
            (1, &json!(true), &json!("browser"))
        );
        a.drop_key(&Access::key(&sid));
        assert!(!a.check(&sid));
    }
}
