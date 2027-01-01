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
/// A sign-in for one time only (a computer that is not the person's own): over this long after it was last used …
pub const BRIEF_IDLE: f64 = 1800.0;
/// … and this long after it began, whatever is done with it.
pub const BRIEF_LIFE: f64 = 12.0 * 3600.0;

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
    /// (a sign-in's or a phone's key → when it was last used, where the disk has not taken that yet: it stands here)
    used: HashMap<String, f64>,
    /// (a sign-in's key → when it last asked for something, to the second: this run of the service's own knowledge)
    last: HashMap<String, f64>,
}

/// One that may come in, as the access check has it: a browser signed in, or a paired phone.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Use {
    pub key: String,
    /// Where it signed in from, as the gate named that then.
    pub who: String,
    /// The name of the device it is, where that is known.
    pub device: String,
    pub at: f64,
    /// When it last asked for something; none where nothing is known of that.
    pub seen: Option<f64>,
    /// Whether it asked for something just now, as a page or an app that is open does.
    pub open: bool,
    pub me: bool,
    pub brief: bool,
    pub phone: bool,
}

/// (a sign-in nobody used for this long may go; a phone's key, that is used by an app now and then, for longer)
const IDLE: f64 = 7.0 * DAY;
const IDLE_PHONE: f64 = 30.0 * DAY;
/// (a page that is open asks at least this often, in a window behind others too)
const OPEN_FOR: f64 = 150.0;

impl Use {
    /// Whether nobody used it for long, as far as that is known: SINCE, its use is written down.
    pub fn idle(&self, now: f64, since: f64) -> bool {
        now - self.seen.unwrap_or(since).max(self.at) > if self.phone { IDLE_PHONE } else { IDLE }
    }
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
                used: HashMap::new(),
                last: HashMap::new(),
            }),
        })
    }

    /// The file it is kept in.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// (`sturnus token --rotate` and `sturnus pair` write the file under the running service)
    fn fresh(&self, s: &mut State, force: bool) {
        let m = access_mtime(&self.path);
        if force || m != s.mtime {
            // (one that cannot be read: kept as it was; read again next time)
            self.read_in(s, m);
        }
        Self::with_used(s);
    }

    /// The file as it is now, M its time, in the place of what was known; false, and nothing changed, where it cannot be
    /// read (it is read again next time).
    fn read_in(&self, s: &mut State, m: i128) -> bool {
        match access_read(&self.path) {
            Ok(d) if py::truthy(d.get("token").unwrap_or(&Value::Null)) => {
                (s.d, s.mtime) = (d, m);
                true
            }
            _ => false,
        }
    }

    /// What was used and is not in the file yet, put to it.
    fn with_used(s: &mut State) {
        let State { d, used, .. } = s;
        used.retain(|key, at| {
            let mut there = false;
            for name in ["sessions", "devices"] {
                let row = d.get_mut(name).and_then(|t| t.get_mut(key));
                if let Some(o) = row.and_then(Value::as_object_mut) {
                    there = true;
                    if o.get("seen").map_or(0.0, py::num0) < *at {
                        o.insert("seen".into(), json!(*at));
                    }
                }
            }
            there
        });
    }

    /// Read, change and save the file with no other thread or process in between. (Saving says whether the file has it;
    /// where it has not, what is known here is as it was too, so that one more try is a try.)
    fn changing<T>(&self, f: impl FnOnce(&mut State, &dyn Fn(&mut State) -> bool) -> T) -> T {
        self.change(false, f).expect("done whatever the file is")
    }

    /// The same; SURE, only over the file as it is: where that cannot be held still or read, nothing is done, and None.
    /// (What is known here may be older than the file, and would be put in its place.)
    fn change<T>(
        &self,
        sure: bool,
        f: impl FnOnce(&mut State, &dyn Fn(&mut State) -> bool) -> T,
    ) -> Option<T> {
        let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let lock = access_locked(&self.path);
        let m = access_mtime(&self.path);
        let read = self.read_in(&mut s, m);
        Self::with_used(&mut s);
        if sure && !(read && lock.is_ok()) {
            return None;
        }
        let was = s.d.clone();
        let save = |s: &mut State| {
            let wrote = write_private(&self.path, &Value::Object(s.d.clone()));
            if let Err(e) = &wrote {
                tracing::error!("the access file could not be written: {e}");
                s.d = was.clone();
            } else {
                s.used.clear();
            }
            s.mtime = access_mtime(&self.path);
            wrote.is_ok()
        };
        Some(f(&mut s, &save))
    }

    /// What could not be kept: the access file was not written (a full disk).
    pub fn unwritten() -> String {
        tx(
            "没能写进磁盘，可能是满了：腾出一点空间再试",
            "It could not be written to the disk, which may be full: make some room and try again",
        )
        .to_string()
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

    /// Whether a sign-in is for one time only.
    fn is_brief(v: &Value) -> bool {
        py::truthy(py::get(v, "brief"))
    }

    /// Whether a sign-in is over.
    fn over(v: &Value, now: f64) -> bool {
        let at = py::num0(py::get(v, "at"));
        if Self::is_brief(v) {
            now - at >= BRIEF_LIFE || now - py::num0(py::get(v, "seen")) >= BRIEF_IDLE
        } else {
            now - at >= 30.0 * DAY
        }
    }

    /// A browser's sign-in by its cookie, as the file has it.
    fn session(&self, sid: &str) -> Option<Value> {
        if sid.is_empty() {
            return None;
        }
        let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
        self.fresh(&mut s, false);
        Self::table(&s.d, "sessions")
            .and_then(|t| t.get(&Self::key(sid)))
            .cloned()
    }

    /// Whether a browser's cookie is a sign-in that holds: asked for a request, so one for this time only is in use.
    pub fn check(&self, sid: &str) -> bool {
        let now = now();
        let Some(v) = self.session(sid).filter(|v| !Self::over(v, now)) else {
            return false;
        };
        // (when it was last used, to the minute: not a write per call. One for thirty days ends by its age alone, and
        // when it was used is written for the person to see who still comes: to the hour)
        let key = Self::key(sid);
        let every = if Self::is_brief(&v) { 60.0 } else { 3600.0 };
        if now - py::num0(py::get(&v, "seen")) >= every {
            self.using("sessions", &key, now, every);
        }
        self.asks(key, now);
        true
    }

    /// It asks for something NOW.
    fn asks(&self, key: String, now: f64) {
        let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
        s.last.insert(key, now);
    }

    /// One that may come in, as the check has it: KEY's row V, of a phone or of a browser.
    fn use_of(s: &State, key: &str, v: &Value, phone: bool, now: f64) -> Use {
        let filed = py::num(py::get(v, "seen"));
        let last = s.last.get(key).copied();
        Use {
            key: key.to_string(),
            who: py::text(py::get(v, "who")),
            device: if phone {
                py::text(py::get(v, "name"))
            } else {
                String::new()
            },
            at: py::num0(py::get(v, "at")),
            seen: last.into_iter().chain(filed).reduce(f64::max),
            open: last.is_some_and(|t| now - t < OPEN_FOR),
            me: false,
            brief: Self::is_brief(v),
            phone,
        }
    }

    /// Everybody who may come in now, and since when their use is written down (`uses_from`: before that, one not seen
    /// may well have been used). MINE: the key of the browser that asks.
    pub fn uses(&self, mine: &str) -> (Vec<Use>, f64) {
        let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
        self.fresh(&mut s, false);
        let now = now();
        let since = s.d.get("uses_from").and_then(py::num).unwrap_or(now);
        let mut out = Vec::new();
        for (table, phone) in [("sessions", false), ("devices", true)] {
            for (key, v) in Self::table(&s.d, table).into_iter().flatten() {
                if !phone && Self::over(v, now) {
                    continue;
                }
                out.push(Use {
                    me: key == mine,
                    ..Self::use_of(&s, key, v, phone, now)
                });
            }
        }
        (out, since)
    }

    /// Of KEYS those that nobody used for long are taken out: how many. One that was used since the page listed it stays
    /// (the list is of a while ago, and who came back would lose what they are at). None: that is not on the disk.
    pub fn drop_idle(&self, keys: &[String]) -> Option<usize> {
        self.change(true, |s, save| {
            let now = now();
            let since = s.d.get("uses_from").and_then(py::num).unwrap_or(now);
            let mut gone = Vec::new();
            for (table, phone) in [("sessions", false), ("devices", true)] {
                for (key, v) in Self::table(&s.d, table).into_iter().flatten() {
                    if keys.contains(key) && Self::use_of(s, key, v, phone, now).idle(now, since) {
                        gone.push((table, key.clone()));
                    }
                }
            }
            for (table, key) in &gone {
                Self::table_mut(&mut s.d, table).remove(key);
                if *table == "sessions" {
                    Self::out(s, key, now);
                }
            }
            (gone.is_empty() || save(s)).then_some(gone.len())
        })
        .flatten()
    }

    /// That browser is told to forget what it kept, when it next asks: `forgets`.
    fn out(s: &mut State, key: &str, now: f64) {
        let outs = Self::table_mut(&mut s.d, "outs");
        outs.retain(|_, at| now - py::num0(at) < 30.0 * DAY);
        outs.insert(key.to_string(), json!(now));
    }

    /// How many wrong tokens and codes were tried in the last day, as far as this run of the service knows.
    pub fn wrong_lately(&self) -> usize {
        let s = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let now = now();
        s.fails
            .values()
            .flatten()
            .filter(|t| now - **t < DAY)
            .count()
    }

    /// A browser that is signed in for thirty days is from now on here for this time only. False when that is not on the
    /// disk: nothing has changed then.
    pub fn make_brief(&self, key: &str) -> bool {
        let done = self.change(true, |s, save| {
            let now = now();
            let Some(row) = Self::table_mut(&mut s.d, "sessions")
                .get_mut(key)
                .and_then(Value::as_object_mut)
            else {
                return false;
            };
            // (one that is so already keeps the hours it has: pressed again, they do not begin anew)
            if row.get("brief") == Some(&json!(true)) {
                return true;
            }
            row.insert("brief".into(), json!(true));
            row.insert("at".into(), json!(now));
            row.insert("seen".into(), json!(now));
            save(s)
        });
        done.unwrap_or(false)
    }

    /// It is in use NOW, a row KEY of TABLE: known here from now on, and in the file as soon as that can be written, once
    /// in EVERY so many seconds. Nobody waits for it, so it is written only over the file as it is: where that cannot be
    /// read, or held still, an older one is not put in its place, and the use goes in with the next that is written.
    fn using(&self, table: &str, key: &str, now: f64, every: f64) {
        let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
        s.used.insert(key.to_string(), now);
        let lock = access_locked(&self.path);
        let m = access_mtime(&self.path);
        let read = lock.is_ok() && self.read_in(&mut s, m);
        // (another program, or another request, wrote it down while this one waited)
        let filed = Self::table(&s.d, table).and_then(|t| t.get(key));
        let due = filed.is_some_and(|v| now - py::num0(py::get(v, "seen")) >= every);
        Self::with_used(&mut s);
        if !(read && due) {
            return;
        }
        // (from here on, that nothing is written of one means that it was not used)
        s.d.entry("uses_from").or_insert_with(|| json!(now));
        match write_private(&self.path, &Value::Object(s.d.clone())) {
            Ok(()) => s.used.clear(),
            Err(e) => tracing::error!("the access file could not be written: {e}"),
        }
        s.mtime = access_mtime(&self.path);
    }

    /// The same, asked for a connection that is open already: looking is not using it.
    pub fn holds(&self, sid: &str) -> bool {
        self.session(sid).is_some_and(|v| !Self::over(&v, now()))
    }

    /// What tells a sign-in from another, for its own page (`X-In`): the first of its KEY, which opens nothing.
    pub fn mark(key: &str) -> &str {
        key.get(..12).unwrap_or(key)
    }

    /// A sign-in for one time only is over, by its mark: its page was left after another took its place in that browser.
    pub fn drop_brief(&self, mark: &str) {
        let key = {
            let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
            self.fresh(&mut s, false);
            Self::table(&s.d, "sessions").and_then(|t| {
                t.iter()
                    .find(|(k, v)| Self::mark(k) == mark && Self::is_brief(v))
                    .map(|(k, _)| k.clone())
            })
        };
        if let Some(key) = key {
            self.drop_key(&key);
        }
    }

    /// Whether a sign-in is for one time only: that browser is to keep nothing.
    pub fn brief(&self, sid: &str) -> bool {
        self.session(sid).is_some_and(|v| Self::is_brief(&v))
    }

    /// Whether the browser of a cookie that holds no longer is to forget what it kept of the deck: it was taken out,
    /// or was signed in for one time and that is over. (Not one whose thirty days ran out: what was written there and
    /// not sent is to be there after signing in again.)
    pub fn forgets(&self, sid: &str) -> bool {
        if sid.is_empty() {
            return false;
        }
        let out = {
            let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
            self.fresh(&mut s, false);
            Self::table(&s.d, "outs")
                .and_then(|t| t.get(&Self::key(sid)))
                .is_some_and(|at| now() - py::num0(at) < 30.0 * DAY)
        };
        out || self
            .session(sid)
            .is_some_and(|v| Self::is_brief(&v) && Self::over(&v, now()))
    }

    /// A browser signs in with the token: its cookie, or why not.
    pub fn login(&self, token: &str, who: &str) -> (Option<String>, String) {
        self.sign_in(token, who, None)
    }

    /// A browser signs in, with the token or a code made for one sign-in (`once_code`), for thirty days or, `brief`,
    /// for this time only: its cookie, or why not. Where it is not said for how long, a code is for this time only: it
    /// was made for a computer that is not the person's.
    pub fn sign_in(&self, token: &str, who: &str, brief: Option<bool>) -> (Option<String>, String) {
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
            // (a code is used once: one that worked is gone, as is one that ran out)
            let mut by_code = || {
                let code = Self::typed(token);
                let codes = s.d.get_mut("onces").and_then(Value::as_object_mut)?;
                codes.remove(&Self::key(&code)).map(|v| py::num0(&v))
            };
            let coded = !same(token, &mine);
            if coded && by_code().unwrap_or(0.0) < now {
                Self::wrong(s, who, now);
                // (of the shape of a code: that a code is for once, and for how long, is what the person needs to know)
                let why = if Self::typed(token).len() == 8 {
                    tx(
                        "登录码不对：一个码只能用一次，生成后 10 分钟内有效",
                        "Wrong code: a code works once, within 10 minutes of being made",
                    )
                } else {
                    tx("令牌不对", "Wrong token")
                };
                return (None, why.to_string());
            }
            let sid = token_urlsafe(32);
            let sessions = Self::table_mut(&mut s.d, "sessions");
            sessions.retain(|_, v| now - py::num0(py::get(v, "at")) < 30.0 * DAY);
            let mut row = json!({"at": now, "who": who});
            if brief.unwrap_or(coded) {
                row["brief"] = json!(true);
                row["seen"] = json!(now);
            }
            sessions.insert(Self::key(&sid), row);
            // (a code whose use is not on the disk would work again)
            if !save(s) {
                return (None, Self::unwritten());
            }
            (Some(sid), String::new())
        })
    }

    /// A browser's sign-in or a phone's key taken away, by the hash it is listed under. False when that is not on the
    /// disk: it would be back with the next start.
    pub fn drop_key(&self, key: &str) -> bool {
        self.changing(|s, save| {
            let a = Self::table_mut(&mut s.d, "sessions")
                .remove(key)
                .is_some_and(|v| py::truthy(&v));
            if a {
                Self::out(s, key, now());
            }
            let b = !a
                && s.d
                    .get_mut("devices")
                    .and_then(Value::as_object_mut)
                    .and_then(|t| t.remove(key))
                    .is_some_and(|v| py::truthy(&v));
            !(a || b) || save(s)
        })
    }

    // (the phone app: a pairing code made here, typed or scanned on the phone, buys that phone a key of its own; the
    // key is sent as "Authorization: Bearer", kept as a hash, and holds until the phone is taken out or the token rotated)

    /// A new code for a phone; any earlier one stops working (a code once shown on a screen may have been seen).
    pub fn pair_code(&self) -> Option<String> {
        self.code_in("codes")
    }

    /// A new code for one sign-in of a browser, typed there in place of the token: a computer that is not the person's
    /// own never sees the token. Any earlier one stops working; it is no phone's code, nor a phone's code this. None
    /// when it is not on the disk: it would not work.
    pub fn once_code(&self) -> Option<String> {
        self.code_in("onces")
    }

    /// A code as it is typed: in any case, with or without the dash between its halves.
    fn typed(code: &str) -> String {
        code.to_uppercase()
            .chars()
            .filter(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
            .collect()
    }

    fn code_in(&self, table: &str) -> Option<String> {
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
        let kept = self.changing(|s, save| {
            let mut codes = Map::new();
            codes.insert(Self::key(&code), json!(now() + PAIR_LIFE));
            s.d.insert(table.into(), Value::Object(codes));
            save(s)
        });
        kept.then_some(code)
    }

    /// A phone pairs with a code: its key, or why not.
    pub fn pair(&self, code: &str, device: &str, who: &str) -> (Option<String>, String) {
        let now = now();
        let code = Self::typed(code);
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
            // (a phone told that it is paired, and not known here, would be turned away at its first word)
            if !save(s) {
                return (None, Self::unwritten());
            }
            (Some(key), String::new())
        })
    }

    /// The paired phone a key belongs to, or None.
    pub fn device(&self, key: &str) -> Option<Value> {
        if key.is_empty() {
            return None;
        }
        let h = Self::key(key);
        let row = || {
            let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
            self.fresh(&mut s, false);
            Self::table(&s.d, "devices")
                .and_then(|t| t.get(&h))
                .cloned()
                .filter(py::truthy)
        };
        let d = row()?;
        self.asks(h.clone(), now());
        // (when it was last seen, to the hour: not a write per call)
        if now() - py::num0(py::get(&d, "seen")) > 3600.0 {
            self.using("devices", &h, now(), 3600.0);
            return row();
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
        let now = now();
        rows.into_iter()
            // (one that is over lets nobody in: only `forgets` still asks for it)
            .filter(|(_, v)| !Self::over(v, now))
            .map(|(k, v)| {
                let mut row = json!({"key": k, "who": py::get(&v, "who"), "at": py::get(&v, "at"), "me": k == mine});
                if Self::is_brief(&v) {
                    row["brief"] = json!(true);
                }
                row
            })
            .collect()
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
        let code = a.pair_code().unwrap();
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
        let code = a.pair_code().unwrap();
        let mut d = access_read(&path).unwrap();
        d["codes"][Access::key(&code)] = json!(now() - 1.0);
        write_private(&path, &Value::Object(d)).unwrap();
        assert!(a.pair(&code, "x", "tailnet").0.is_none());
    }

    /// The file with a value of the sign-in SID set back by SECS.
    fn back(path: &Path, sid: &str, what: &[&str], secs: f64) {
        let mut d = access_read(path).unwrap();
        for w in what {
            let v = &mut d["sessions"][Access::key(sid)][*w];
            *v = json!(v.as_f64().unwrap() - secs);
        }
        write_private(path, &Value::Object(d)).unwrap();
    }

    #[test]
    fn a_sign_in_for_one_time_ends_by_itself() {
        let (_d, path, a) = fresh();
        let sid = a.sign_in(&a.token(), "browser", Some(true)).0.unwrap();
        let usual = a.login(&a.token(), "browser").0.unwrap();
        assert!(a.check(&sid) && a.brief(&sid) && !a.brief(&usual));
        let seen =
            |sid: &str| access_read(&path).unwrap()["sessions"][Access::key(sid)]["seen"].clone();
        // (in use: when it was last used goes along, to the minute; looking at it does not count as using it)
        back(&path, &sid, &["seen"], 1000.0);
        let old = seen(&sid);
        assert!(a.holds(&sid) && seen(&sid) == old);
        assert!(a.check(&sid) && seen(&sid).as_f64() > old.as_f64());
        // (not used for half an hour)
        back(&path, &sid, &["seen"], BRIEF_IDLE + 1.0);
        assert!(!a.holds(&sid) && !a.check(&sid));
        assert!(a.forgets(&sid) && !a.forgets(&usual) && !a.forgets("") && !a.forgets("other"));
        let rows = a.listing("");
        assert!(rows.len() == 1 && rows[0].get("brief").is_none());
        // (used all along: over after twelve hours)
        let sid = a.sign_in(&a.token(), "browser", Some(true)).0.unwrap();
        back(&path, &sid, &["at"], BRIEF_LIFE + 1.0);
        assert!(!a.check(&sid) && a.forgets(&sid));
        // (the usual one goes by its thirty days alone, however lately it was used, and forgets nothing when they are over)
        back(&path, &usual, &["at"], 29.0 * DAY);
        assert!(a.check(&usual));
        back(&path, &usual, &["at"], 2.0 * DAY);
        assert!(!a.check(&usual) && !a.forgets(&usual));
    }

    #[test]
    fn when_a_sign_in_was_last_used_is_known() {
        let (_d, path, a) = fresh();
        let sid = a.login(&a.token(), "browser").0.unwrap();
        let key = Access::key(&sid);
        let of = |a: &Access| {
            a.uses(&key)
                .0
                .into_iter()
                .find(|u| u.key == key)
                .expect("signed in")
        };
        assert!(of(&a).seen.is_none() && of(&a).me);
        assert!(a.check(&sid));
        let filed = || access_read(&path).unwrap()["sessions"][Access::key(&sid)]["seen"].as_f64();
        let first = filed().unwrap();
        // (known to the second here, and written once an hour)
        std::thread::sleep(std::time::Duration::from_millis(20));
        assert!(a.check(&sid));
        assert_eq!(filed(), Some(first));
        assert!(of(&a).seen.unwrap() > first);
        back(&path, &sid, &["seen"], 3601.0);
        assert!(a.check(&sid) && filed().unwrap() > first);
        // (looking at it is not using it, and the next run of the service knows what the file has, and since when)
        let next = Access::open(&path).unwrap();
        assert!(next.holds(&sid));
        assert_eq!(of(&next).seen, filed());
        assert!(next.uses("").1 <= now() && access_read(&path).unwrap()["uses_from"].is_number());
        // (one that is over is on no list; a phone is, by its name)
        back(&path, &sid, &["at"], 31.0 * DAY);
        assert!(a.uses("").0.is_empty());
        a.pair(&a.pair_code().unwrap(), "phone", "tailnet");
        let phone = a.uses("").0.remove(0);
        assert!(phone.phone && phone.device == "phone" && !phone.me);
    }

    impl Access {
        /// When it was last used, as this one knows it.
        fn last_seen(&self, sid: &str) -> f64 {
            let all = self.uses("").0;
            let mine = all.iter().find(|u| u.key == Access::key(sid)).unwrap();
            mine.seen.unwrap_or(0.0)
        }
    }

    #[test]
    fn a_browser_may_go_over_to_this_time_only() {
        let (_d, path, a) = fresh();
        let sid = a.login(&a.token(), "browser").0.unwrap();
        back(&path, &sid, &["at"], 20.0 * DAY);
        assert!(a.make_brief(&Access::key(&sid)));
        // (from now on: its twelve hours begin here, not when it signed in)
        assert!(a.brief(&sid) && a.check(&sid));
        back(&path, &sid, &["seen"], BRIEF_IDLE + 1.0);
        assert!(!a.check(&sid) && a.forgets(&sid));
        assert!(!a.make_brief("nobody's"));
    }

    #[test]
    fn gone_over_to_this_time_only_twice_the_hours_are_those_of_the_first() {
        let (_d, path, a) = fresh();
        let sid = a.login(&a.token(), "browser").0.unwrap();
        assert!(a.make_brief(&Access::key(&sid)));
        back(&path, &sid, &["at"], BRIEF_LIFE - 60.0);
        assert!(a.make_brief(&Access::key(&sid)) && a.check(&sid));
        back(&path, &sid, &["at"], 120.0);
        assert!(!a.check(&sid));
    }

    /// The list a page has is of a while ago: who came back since stays signed in.
    #[test]
    fn of_those_nobody_uses_one_that_came_back_stays() {
        let (_d, path, a) = fresh();
        let sign = || a.login(&a.token(), "browser").0.unwrap();
        let (old, back_again, lately) = (sign(), sign(), sign());
        for sid in [&old, &back_again] {
            back(&path, sid, &["at"], 20.0 * DAY);
        }
        a.changing(|s, save| {
            s.d.insert("uses_from".into(), json!(now() - 15.0 * DAY));
            save(s)
        });
        let keys: Vec<String> = [&old, &back_again, &lately].map(|s| Access::key(s)).into();
        let (uses, since) = a.uses("");
        assert_eq!(uses.iter().filter(|u| u.idle(now(), since)).count(), 2);
        assert!(a.check(&back_again));
        assert_eq!(a.drop_idle(&keys), Some(1));
        assert!(!a.holds(&old) && a.forgets(&old));
        assert!(a.holds(&back_again) && a.holds(&lately) && !a.forgets(&back_again));
        assert_eq!(a.drop_idle(&keys), Some(0));
    }

    /// That a sign-in was used is noted by nobody's wish: where the file cannot be read, what another program wrote into it
    /// meanwhile is not written over by what this one knew before.
    #[test]
    fn noting_a_use_never_puts_an_older_file_in_place_of_a_newer() {
        use std::os::unix::fs::PermissionsExt;
        // SAFETY: geteuid cannot fail. (root reads what nobody may)
        if unsafe { libc::geteuid() } == 0 {
            return;
        }
        let (_d, path, a) = fresh();
        let (one, two) = (
            a.login(&a.token(), "browser").0.unwrap(),
            a.login(&a.token(), "browser").0.unwrap(),
        );
        for sid in [&one, &two] {
            assert!(a.check(sid));
            back(&path, sid, &["at", "seen"], 20.0 * DAY);
            assert!(a.holds(sid));
        }
        // (another program's: a sign-in, a phone, and that the use is written down since long)
        let b = Access::open(&path).unwrap();
        b.changing(|s, save| {
            s.d.insert("uses_from".into(), json!(now() - 19.0 * DAY));
            save(s)
        });
        let new = b.login(&b.token(), "another").0.unwrap();
        let phone = b.pair(&b.pair_code().unwrap(), "phone", "x").0.unwrap();
        let may =
            |p: &Path, m| std::fs::set_permissions(p, std::fs::Permissions::from_mode(m)).unwrap();
        let lock = PathBuf::from(format!("{}.lock", path.display()));
        for (shut, sid) in [(&path, &one), (&lock, &two)] {
            let was = std::fs::read(&path).unwrap();
            let known = a.last_seen(sid);
            may(shut, 0o000);
            // (nor are those taken out that nobody used as far as this one knows, or one changed that it knows of old)
            assert_eq!(a.drop_idle(&[Access::key(sid)]), None);
            assert!(!a.make_brief(&Access::key(sid)));
            // (let in as before, and the use is known here)
            assert!(a.check(sid) && a.last_seen(sid) > known);
            may(shut, 0o600);
            assert_eq!(std::fs::read(&path).unwrap(), was, "{}", shut.display());
        }
        let c = Access::open(&path).unwrap();
        assert!(c.holds(&new) && c.device(&phone).is_some() && c.holds(&one) && !c.brief(&two));
        // (and it goes into the file with the next that is written)
        assert!(a.login(&a.token(), "one more").0.is_some());
        let c = Access::open(&path).unwrap();
        for sid in [&one, &two] {
            assert!(now() - c.last_seen(sid) < 60.0);
        }
    }

    #[test]
    fn a_sign_in_whose_thirty_days_are_over_is_on_no_list() {
        let (_d, path, a) = fresh();
        let sid = a.login(&a.token(), "browser").0.unwrap();
        assert_eq!(a.listing("").len(), 1);
        back(&path, &sid, &["at"], 31.0 * DAY);
        assert!(a.listing("").is_empty() && a.uses("").0.is_empty());
    }

    /// Open is what asks now, not what was paired or seen within the hour.
    #[test]
    fn a_phone_is_open_while_it_asks() {
        let (_d, _p, a) = fresh();
        let key = a.pair(&a.pair_code().unwrap(), "phone", "x").0.unwrap();
        assert!(!a.uses("").0[0].open);
        a.device(&key).unwrap();
        a.device(&key).unwrap();
        assert!(a.uses("").0[0].open);
    }

    #[test]
    fn wrong_tries_are_counted_for_a_day() {
        let (_d, _p, a) = fresh();
        assert_eq!(a.wrong_lately(), 0);
        a.login("wrong", "one");
        a.login("wrong", "two");
        a.login(&a.token(), "one");
        assert_eq!(a.wrong_lately(), 2);
        let mut s = a.state.lock().unwrap();
        *s.fails.get_mut("one").unwrap().back_mut().unwrap() -= DAY;
        drop(s);
        assert_eq!(a.wrong_lately(), 1);
    }

    #[test]
    fn a_browser_taken_out_is_to_forget() {
        let (_d, _p, a) = fresh();
        let sid = a.login(&a.token(), "browser").0.unwrap();
        assert!(!a.forgets(&sid));
        a.drop_key(&Access::key(&sid));
        assert!(!a.check(&sid) && a.forgets(&sid));
        // (a phone is no browser)
        let key = a
            .pair(&a.pair_code().unwrap(), "phone", "tailnet")
            .0
            .unwrap();
        a.drop_key(&Access::key(&key));
        assert!(!a.forgets(&key));
    }

    #[test]
    fn a_code_in_place_of_the_token_signs_in_once() {
        let (_d, path, a) = fresh();
        let code = a.once_code().unwrap();
        // (no phone's code, nor a phone's this)
        assert!(a.pair(&code, "x", "tailnet").0.is_none());
        let phone = a.pair_code().unwrap();
        assert!(a.sign_in(&phone, "browser", Some(true)).0.is_none());
        let typed = format!("{} - {}", code[..4].to_lowercase(), &code[4..]);
        let sid = a.sign_in(&typed, "browser", Some(true)).0.unwrap();
        assert!(a.check(&sid));
        // (a second time it is said what a code is; of what is no code, only that it is wrong)
        let (again, why) = a.sign_in(&typed, "browser", Some(true));
        assert!(again.is_none() && why.contains("只能用一次"), "{why}");
        // (the one before it stops working; and it runs out)
        let (old, new) = (a.once_code().unwrap(), a.once_code().unwrap());
        assert!(a.sign_in(&old, "other", Some(false)).0.is_none());
        let mut d = access_read(&path).unwrap();
        d["onces"][Access::key(&new)] = json!(now() - 1.0);
        write_private(&path, &Value::Object(d)).unwrap();
        assert!(a.sign_in(&new, "other", Some(false)).0.is_none());
        assert!(a.sign_in("", "other", Some(false)).0.is_none());
        assert!(!std::fs::read_to_string(&path).unwrap().contains(&code));
        // (a new one is good for ten minutes)
        let key = Access::key(&a.once_code().unwrap());
        let until = py::num0(&access_read(&path).unwrap()["onces"][&key]);
        assert!((until - now() - 600.0).abs() < 5.0, "{until}");
    }

    #[test]
    fn what_does_not_reach_the_disk_is_not_said_to_be_done() {
        use std::os::unix::fs::PermissionsExt;
        // SAFETY: geteuid cannot fail. (root writes where nobody may)
        if unsafe { libc::geteuid() } == 0 {
            return;
        }
        let (_d, path, a) = fresh();
        let sid = a.login(&a.token(), "browser").0.unwrap();
        let code = a.once_code().unwrap();
        let may = |mode| {
            let to = std::fs::Permissions::from_mode(mode);
            std::fs::set_permissions(path.parent().unwrap(), to).unwrap();
        };
        let phone = a.pair_code().unwrap();
        may(0o500);
        let used = a.sign_in(&code, "browser", None);
        let made = a.once_code();
        let out = a.drop_key(&Access::key(&sid));
        // (a phone is not told that it is paired, nor a code shown that would not work)
        let paired = a.pair(&phone, "phone", "tailnet");
        assert!(a.pair_code().is_none());
        may(0o700);
        assert_eq!(paired, (None, Access::unwritten()));
        assert!(a.pair(&phone, "phone", "tailnet").0.is_some());
        assert_eq!(used, (None, Access::unwritten()));
        assert!(made.is_none() && !out);
        // (nor is it here any other way than there: it still holds, and the next try is one)
        assert!(a.holds(&sid) && a.drop_key(&Access::key(&sid)) && !a.holds(&sid));
        let sid = a.login(&a.token(), "browser").0.unwrap();
        // (it still holds after a start anew, as was said; and the code is there to be used)
        let again = Access::open(&path).unwrap();
        assert!(again.check(&sid));
        assert!(again.sign_in(&code, "browser", None).0.is_some());
        assert!(again.drop_key(&Access::key(&sid)));
    }

    /// One that is being used is not over because nobody could write down that it is; taken out, or after its twelve
    /// hours, it is.
    #[test]
    fn one_in_use_stays_while_the_disk_cannot_be_written() {
        use std::os::unix::fs::PermissionsExt;
        // SAFETY: geteuid cannot fail. (root writes where nobody may)
        if unsafe { libc::geteuid() } == 0 {
            return;
        }
        let (_d, path, a) = fresh();
        let sid = a.sign_in(&a.token(), "browser", Some(true)).0.unwrap();
        let key = Access::key(&sid);
        let set = |name: &str, ago: f64| {
            let mut d = access_read(&path).unwrap();
            d["sessions"][&key][name] = json!(now() - ago);
            write_private(&path, &Value::Object(d)).unwrap();
        };
        let may = |mode| {
            let to = std::fs::Permissions::from_mode(mode);
            std::fs::set_permissions(path.parent().unwrap(), to).unwrap();
        };
        set("seen", BRIEF_IDLE - 100.0);
        may(0o500);
        assert!(a.check(&sid));
        may(0o700);
        // (the file as it was, and older by now)
        set("seen", BRIEF_IDLE + 100.0);
        assert!(a.check(&sid) && a.holds(&sid) && !a.forgets(&sid));
        // (another process, which has not seen it used, goes by the file; what is written next has it)
        assert!(!Access::open(&path).unwrap().holds(&sid));
        assert!(a.once_code().is_some());
        assert!(Access::open(&path).unwrap().holds(&sid));
        set("at", BRIEF_LIFE + 1.0);
        assert!(!a.check(&sid) && a.forgets(&sid));
        set("at", 0.0);
        assert!(a.check(&sid));
        Access::open(&path).unwrap().drop_key(&key);
        assert!(!a.check(&sid) && a.forgets(&sid));
    }

    #[test]
    fn test_wrong_codes_are_counted_with_wrong_tokens() {
        let (_d, _p, a) = fresh();
        for _ in 0..8 {
            assert!(a.pair("AAAAAAAA", "x", "tailnet").0.is_none());
        }
        let code = a.pair_code().unwrap();
        let (key, msg) = a.pair(&code, "x", "tailnet");
        assert!(key.is_none());
        assert!(msg.contains("10"));
    }

    #[test]
    fn test_the_file_keeps_only_hashes() {
        let (_d, path, a) = fresh();
        let code = a.pair_code().unwrap();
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
        let key = a
            .pair(&a.pair_code().unwrap(), "phone", "tailnet")
            .0
            .unwrap();
        let devices = a.devices();
        assert_eq!(devices.len(), 1);
        a.drop_key(&devices[0].key);
        assert!(a.device(&key).is_none());
    }

    #[test]
    fn test_a_new_token_signs_out_phones_too() {
        let (_d, path, a) = fresh();
        let key = a
            .pair(&a.pair_code().unwrap(), "phone", "tailnet")
            .0
            .unwrap();
        access_data(&path, true).unwrap();
        assert!(Access::open(&path).unwrap().device(&key).is_none());
    }

    #[test]
    fn test_no_key_and_a_wrong_key_are_nobody() {
        let (_d, _p, a) = fresh();
        a.pair(&a.pair_code().unwrap(), "phone", "tailnet");
        assert!(a.device("").is_none());
        assert!(a.device("not-a-key").is_none());
    }

    #[test]
    fn test_a_file_read_half_written_signs_nobody_out() {
        let (_d, path, a) = fresh();
        let key = a
            .pair(&a.pair_code().unwrap(), "phone", "tailnet")
            .0
            .unwrap();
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
        let code = a.pair_code().unwrap(); // (as `sturnus pair` would, in its own process: another Access over the same file)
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
        let (old, new) = (a.pair_code().unwrap(), a.pair_code().unwrap());
        assert!(a.pair(&old, "x", "tailnet").0.is_none());
        assert!(a.pair(&new, "x", "tailnet").0.is_some());
    }

    #[test]
    fn test_wrong_tries_are_counted_per_caller() {
        let (_d, _p, a) = fresh();
        for _ in 0..8 {
            a.pair("AAAAAAAA", "x", "本机");
        }
        assert!(
            a.pair(&a.pair_code().unwrap(), "x", "本机")
                .1
                .contains("10")
        );
        assert!(
            a.pair(&a.pair_code().unwrap(), "x", "my-iphone (192.0.2.3)")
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
