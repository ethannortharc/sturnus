//! Platforms as files (`sturnus.platform/1`): adding a platform adds a file, no code.
//!
//! Two layers, as workflows have them: what the program **ships** (the six files of `crates/publish/platforms`,
//! carried in the program as the plugin's page is) and the person's **own** (`publish/platforms/*.json` beside the
//! deck's settings), which win by id. A file of the person's is read with care: the folder opened without following a
//! link at its last step and the files read from that descriptor (`Folder`; `all` and `one` read the same files), at
//! most `FILE_MOST` bytes, a plain file of its own opened without following a link and judged by what was opened, its
//! faults said one by one (at most `FAULTS_MOST`, each a line of at most `FAULT_MOST` characters quoting at most
//! `QUOTE_MOST` of what the file says). The file that would be used and has a fault is listed with its faults and used
//! for nothing: not another one in its place (as a workflow of the person's that cannot be read hides the shipped one
//! of its name).
//!
//! What a file says is the person's (or a session's: any session can write the person's files) and is text: the page
//! escapes it, the model is told it is data, and no field of it names an address the deck fetches (`track.kind` is a
//! word of the code's: `look`). Unknown fields are kept and ignored, so that a file written for a later version still
//! loads.

use std::io::Read;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::{Regex, RegexBuilder};
use serde_json::{Map, Value, json};

use super::{
    FILES_MOST, SUMMARY_MOST, TAG_MOST, TAGS_MOST, TEXT_MOST, TITLE_MOST, WHERE_MOST, count,
    count_as,
};

/// The format a platform file says it is in.
pub const FORMAT: &str = "sturnus.platform/1";
/// The most a platform file may be (bytes), and files of the person's looked at.
pub const FILE_MOST: u64 = 64 << 10;
pub const OWN_MOST: usize = 64;
/// Characters of a name, a sentence on how to write or fill, a pattern.
pub const NAME_MOST: usize = 60;
pub const WORDS_MOST: usize = 6000;
pub const ABOUT_MOST: usize = 600;
pub const PATTERN_MOST: usize = 400;
/// Posts of a thread at most.
pub const POSTS_MOST: usize = 50;
/// The kinds of reading numbers back: each is one small fetcher of the code's (`look`).
pub const TRACKS: [&str; 4] = ["hn", "reddit", "youtube", "none"];
/// How a field's characters may be counted beside as the person reads them (`count`): `x`, as X counts them.
pub const COUNTS: [&str; 1] = ["x"];
/// What may stand before each of a post's tags where they are words of it (`mark`).
pub const MARKS: [&str; 1] = ["#"];
/// Faults said of a file at most, characters of each, and of what a file says quoted in one.
pub const FAULTS_MOST: usize = 8;
pub const FAULT_MOST: usize = 300;
pub const QUOTE_MOST: usize = 60;
/// The fields of a version, as `takes` names them.
pub const FIELDS: [&str; 8] = [
    "title", "text", "summary", "link", "where", "tags", "images", "video",
];

/// What the program ships: (the id, the file).
pub const SHIPPED: [(&str, &str); 6] = [
    ("hn", include_str!("../platforms/hn.json")),
    ("reddit", include_str!("../platforms/reddit.json")),
    ("x", include_str!("../platforms/x.json")),
    ("youtube", include_str!("../platforms/youtube.json")),
    ("xiaohongshu", include_str!("../platforms/xiaohongshu.json")),
    ("wechat-mp", include_str!("../platforms/wechat-mp.json")),
];

/// The person's own platform files: `publish/platforms` beside the deck's settings.
pub fn own_folder() -> PathBuf {
    sturnus_base::paths::conf()
        .parent()
        .map(|p| p.join("publish").join("platforms"))
        .unwrap_or_else(|| PathBuf::from("publish/platforms"))
}

/// Whether ID may be a platform's id: a small letter or digit, then small letters, digits and `-`, 32 at most (it is
/// the name of its file).
pub fn an_id(id: &str) -> bool {
    let b = id.as_bytes();
    !b.is_empty()
        && b.len() <= 32
        && (b[0].is_ascii_lowercase() || b[0].is_ascii_digit())
        && b.iter()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'-')
}

/// One field of what a platform takes, as its file says it (0: not said).
#[derive(Clone, Debug, Default)]
pub struct Field {
    pub most: usize,
    pub least: usize,
    pub needed: bool,
    /// Of a text: the posts of a thread at most (more than one: the text is posts parted by a line of `---`).
    pub posts: usize,
    /// Of tags: characters of each, and of all together.
    pub each: usize,
    pub total: usize,
    pub format: String,
    /// How its characters are counted against its limits: '' as the person reads them, `x` as X counts them
    /// (`count_x`).
    pub count: String,
    /// Of pictures: the shape (its width to its height) the first is shown at where the post is listed, as its cover,
    /// apart from the others; 0: it is one of them.
    pub cover: f64,
    /// Of tags: what stands before each where they are words of the post itself (`#`); '': they go into a field of their
    /// own, parted by commas.
    pub mark: String,
    pub about: String,
    pub about_zh: String,
    /// Of a place within the platform: what it is called, and the shape it must have.
    pub what: String,
    pub what_zh: String,
    pub pattern: Option<Regex>,
}

/// What a version for a platform holds and its limits.
#[derive(Clone, Debug, Default)]
pub struct Takes {
    pub title: Option<Field>,
    pub text: Option<Field>,
    pub summary: Option<Field>,
    pub link: Option<Field>,
    pub place: Option<Field>,
    pub tags: Option<Field>,
    pub images: Option<Field>,
    pub video: Option<Field>,
    /// Groups of fields of which one at least is needed (`[["link", "text"]]`), and groups not to be given together.
    pub either: Vec<Vec<String>>,
    pub apart: Vec<Vec<String>>,
}

impl Takes {
    pub fn field(&self, name: &str) -> Option<&Field> {
        match name {
            "title" => self.title.as_ref(),
            "text" => self.text.as_ref(),
            "summary" => self.summary.as_ref(),
            "link" => self.link.as_ref(),
            "where" => self.place.as_ref(),
            "tags" => self.tags.as_ref(),
            "images" => self.images.as_ref().filter(|f| f.most > 0),
            "video" => self.video.as_ref(),
            _ => None,
        }
    }
}

/// A secret a platform's file asks for.
#[derive(Clone, Debug, Default)]
pub struct Asks {
    pub name: String,
    pub what: String,
    pub what_zh: String,
    pub how: String,
    pub how_zh: String,
}

/// A platform as its file says it, with where the file is and its faults.
#[derive(Clone, Debug, Default)]
pub struct Platform {
    pub id: String,
    pub name: String,
    pub name_zh: String,
    pub lang: String,
    pub compose: String,
    pub takes: Takes,
    pub voice: String,
    pub fill: String,
    pub secrets: Vec<Asks>,
    pub track: String,
    pub post_url: Option<Regex>,
    pub post_url_text: String,
    /// The file as it was read (what is shown of `takes` on the page and to sessions).
    pub raw: Map<String, Value>,
    /// `shipped` or `own`, and the file's path (for one shipped: where it lies in the source, carried in the program).
    pub layer: String,
    pub path: String,
    pub faults: Vec<String>,
}

impl Platform {
    /// Whether it can be used: its file has no fault.
    pub fn usable(&self) -> bool {
        self.faults.is_empty()
    }

    /// Its name in the language the page is read in.
    pub fn shown_name(&self) -> &str {
        if sturnus_base::lang::lang_now() == sturnus_base::Lang::En || self.name_zh.is_empty() {
            &self.name
        } else {
            &self.name_zh
        }
    }

    /// The post's id there, from its link: the first of the pattern's groups that matched (a platform with several
    /// forms of address has a group in each); '' where none did. None when the link does not match.
    pub fn post_id(&self, url: &str) -> Option<String> {
        let re = self.post_url.as_ref()?;
        let c = re.captures(url)?;
        Some(
            c.iter()
                .skip(1)
                .flatten()
                .next()
                .map(|m| m.as_str().to_string())
                .unwrap_or_default(),
        )
    }
}

fn text_of(o: &Map<String, Value>, k: &str) -> Option<String> {
    o.get(k).and_then(Value::as_str).map(str::to_string)
}

/// A whole number of a field, or a fault.
fn n_of(o: &Map<String, Value>, k: &str, most: usize, at: &str, faults: &mut Vec<String>) -> usize {
    match o.get(k) {
        None | Some(Value::Null) => 0,
        Some(v) => match v.as_u64() {
            Some(n) if n as usize <= most => n as usize,
            _ => {
                faults.push(format!("{at}.{k} is a whole number from 0 to {most}"));
                0
            }
        },
    }
}

/// A sentence of a field (one of `about`, `what`): a text of at most `ABOUT_MOST` characters.
fn words_of(o: &Map<String, Value>, k: &str, at: &str, faults: &mut Vec<String>) -> String {
    match o.get(k) {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) if count(s) <= ABOUT_MOST => s.clone(),
        Some(_) => {
            faults.push(format!(
                "{at}.{k} is a text of at most {ABOUT_MOST} characters"
            ));
            String::new()
        }
    }
}

/// The field NAME of `takes` as the file says it: None when it is `null`, `false` or left out; a field of nothing
/// said when it is `true`.
fn field_of(
    t: &Map<String, Value>,
    name: &str,
    most_of: usize,
    faults: &mut Vec<String>,
) -> Option<Field> {
    let at = format!("takes.{name}");
    let o = match t.get(name) {
        None | Some(Value::Null) | Some(Value::Bool(false)) => return None,
        Some(Value::Bool(true)) => return Some(Field::default()),
        Some(Value::Object(o)) => o,
        Some(_) => {
            faults.push(format!("{at} is null, true, false or an object"));
            return None;
        }
    };
    let mut f = Field {
        most: n_of(o, "most", most_of, &at, faults),
        least: n_of(o, "least", most_of, &at, faults),
        needed: match o.get("needed") {
            None | Some(Value::Null) => false,
            Some(Value::Bool(b)) => *b,
            Some(_) => {
                faults.push(format!("{at}.needed is true or false"));
                false
            }
        },
        cover: match o.get("cover") {
            None | Some(Value::Null) => 0.0,
            Some(n) if n.as_f64().is_some_and(|n| (0.2..=5.0).contains(&n)) => {
                n.as_f64().unwrap_or(0.0)
            }
            Some(_) => {
                faults.push(format!(
                    "{at}.cover is a shape, its width to its height, from 0.2 to 5"
                ));
                0.0
            }
        },
        mark: match o.get("mark") {
            None | Some(Value::Null) => String::new(),
            Some(Value::String(m)) if MARKS.contains(&m.as_str()) => m.clone(),
            Some(_) => {
                faults.push(format!(
                    "{at}.mark is one of {} or left out",
                    MARKS.join(", ")
                ));
                String::new()
            }
        },
        posts: n_of(o, "posts", POSTS_MOST, &at, faults),
        each: n_of(o, "each", TAG_MOST, &at, faults),
        total: n_of(o, "total", TAGS_MOST * TAG_MOST, &at, faults),
        format: words_of(o, "format", &at, faults),
        count: match o.get("count") {
            None | Some(Value::Null) => String::new(),
            Some(Value::String(c)) if COUNTS.contains(&c.as_str()) => c.clone(),
            Some(_) => {
                faults.push(format!(
                    "{at}.count is one of {} or left out",
                    COUNTS.join(", ")
                ));
                String::new()
            }
        },
        about: words_of(o, "about", &at, faults),
        about_zh: words_of(o, "about_zh", &at, faults),
        what: words_of(o, "what", &at, faults),
        what_zh: words_of(o, "what_zh", &at, faults),
        pattern: None,
    };
    if f.least > f.most && f.most > 0 {
        faults.push(format!("{at}.least is more than its most"));
    }
    if let Some(p) = o.get("pattern").filter(|p| !p.is_null()) {
        match p
            .as_str()
            .filter(|p| count(p) <= PATTERN_MOST)
            .map(compiled)
        {
            Some(Ok(re)) => f.pattern = Some(re),
            _ => faults.push(format!(
                "{at}.pattern is a regular expression of at most {PATTERN_MOST} characters"
            )),
        }
    }
    // (where nothing says how long, the record's own bound)
    if f.most == 0 && !matches!(name, "link" | "video" | "images") {
        f.most = most_of;
    }
    Some(f)
}

/// A pattern of a file, compiled with bounds of its size (the regex crate's matching takes time that grows with the
/// text and no faster, whatever the pattern).
fn compiled(p: &str) -> Result<Regex, regex::Error> {
    RegexBuilder::new(p)
        .size_limit(1 << 20)
        .dfa_size_limit(1 << 20)
        .nest_limit(40)
        .build()
}

/// Groups of fields (`either`, `apart`): lists of the fields' names.
fn groups_of(t: &Map<String, Value>, k: &str, faults: &mut Vec<String>) -> Vec<Vec<String>> {
    let Some(v) = t.get(k).filter(|v| !v.is_null()) else {
        return vec![];
    };
    let ok = v.as_array().filter(|a| a.len() <= 8).map(|groups| {
        groups
            .iter()
            .map(|g| {
                g.as_array()
                    .filter(|g| (2..=8).contains(&g.len()))
                    .map(|g| {
                        g.iter()
                            .map(|f| {
                                f.as_str()
                                    .filter(|f| FIELDS.contains(f))
                                    .map(str::to_string)
                            })
                            .collect::<Option<Vec<String>>>()
                    })
                    .unwrap_or(None)
            })
            .collect::<Option<Vec<Vec<String>>>>()
    });
    match ok.flatten() {
        Some(g) => g,
        None => {
            faults.push(format!(
                "takes.{k} is a list of groups, each a list of two to eight of {}",
                FIELDS.join(", ")
            ));
            vec![]
        }
    }
}

/// What a platform's file says, read: the platform, with every fault of it (none: it can be used). FILE_ID is the
/// id its file's name gives it.
pub fn read_doc(doc: &Value, file_id: &str, layer: &str, path: &str) -> Platform {
    let mut faults: Vec<String> = vec![];
    let mut p = Platform {
        id: file_id.to_string(),
        layer: layer.to_string(),
        path: path.to_string(),
        track: "none".into(),
        ..Platform::default()
    };
    let Some(o) = doc.as_object() else {
        p.faults = vec!["the file is not a JSON object".into()];
        return p;
    };
    p.raw = o.clone();
    match text_of(o, "format").as_deref() {
        Some(FORMAT) => {}
        Some(f) if f.starts_with("sturnus.platform/") => faults.push(format!(
            "format {} is not one this version reads ({FORMAT})",
            quoted(f)
        )),
        _ => faults.push(format!("format is \"{FORMAT}\"")),
    }
    match text_of(o, "id") {
        Some(id) if id == file_id => {}
        Some(id) => faults.push(format!(
            "id {} is not the file's name ({file_id}.json)",
            quoted(&id)
        )),
        None => faults.push("id is needed: the file's name without .json".into()),
    }
    let one = |k: &str, most: usize, needed: bool, faults: &mut Vec<String>| -> String {
        match o.get(k) {
            Some(Value::String(s))
                if count(s) <= most && super::one_line(s, most).as_deref() == Some(s.trim()) =>
            {
                s.trim().to_string()
            }
            None | Some(Value::Null) if !needed => String::new(),
            _ => {
                faults.push(format!("{k} is one line of at most {most} characters"));
                String::new()
            }
        }
    };
    p.name = one("name", NAME_MOST, true, &mut faults);
    p.name_zh = one("name_zh", NAME_MOST, false, &mut faults);
    if p.name.is_empty() && !faults.iter().any(|f| f.starts_with("name ")) {
        faults.push("name is needed".into());
    }
    p.lang = one("lang", 12, true, &mut faults);
    if !p.lang.is_empty()
        && !p
            .lang
            .split('-')
            .all(|w| (2..=8).contains(&w.len()) && w.bytes().all(|b| b.is_ascii_alphanumeric()))
    {
        faults.push("lang is a language's code, such as en or zh".into());
    }
    // (needed, and an empty one is none: a post is opened there, and a session is sent there)
    let before = faults.len();
    p.compose = one("compose", super::LINK_MOST, true, &mut faults);
    if faults.len() == before
        && (!p.compose.starts_with("https://") || super::a_link(&p.compose).is_none())
    {
        faults.push("compose is the https address of the page a post is written on".into());
    }
    // (how to write there, and how a session fills the page: words, which hold no control character but a new line and
    // a tab; a file with another is at fault, so that nothing a terminal or a page would obey, nor a character a JSON
    // text writes six times as long, is passed on)
    let words = |k: &str, needed: bool, faults: &mut Vec<String>| -> String {
        match o.get(k) {
            Some(Value::String(s))
                if s.chars().any(|c| c.is_control() && c != '\n' && c != '\t') =>
            {
                faults.push(format!(
                    "{k} holds a control character other than a new line or a tab"
                ));
                String::new()
            }
            Some(Value::String(s))
                if count(s) <= WORDS_MOST && (!needed || !s.trim().is_empty()) =>
            {
                s.trim().to_string()
            }
            None | Some(Value::Null) if !needed => String::new(),
            _ => {
                faults.push(format!(
                    "{k} is a text of at most {WORDS_MOST} characters{}",
                    if needed { ", not empty" } else { "" }
                ));
                String::new()
            }
        }
    };
    p.voice = words("voice", false, &mut faults);
    p.fill = words("fill", true, &mut faults);
    match o.get("takes") {
        Some(Value::Object(t)) => {
            p.takes = Takes {
                title: field_of(t, "title", TITLE_MOST, &mut faults),
                text: field_of(t, "text", TEXT_MOST, &mut faults),
                summary: field_of(t, "summary", SUMMARY_MOST, &mut faults),
                link: field_of(t, "link", 0, &mut faults),
                place: field_of(t, "where", WHERE_MOST, &mut faults),
                tags: field_of(t, "tags", TAGS_MOST, &mut faults),
                images: field_of(t, "images", FILES_MOST, &mut faults),
                video: field_of(t, "video", 1, &mut faults),
                either: groups_of(t, "either", &mut faults),
                apart: groups_of(t, "apart", &mut faults),
            };
            if let Some(tags) = p.takes.tags.as_mut()
                && tags.each == 0
            {
                tags.each = TAG_MOST;
            }
            if let Some(v) = p.takes.video.as_mut() {
                v.most = 1;
            }
            if FIELDS.iter().all(|f| p.takes.field(f).is_none()) {
                faults.push("takes says the platform takes nothing".into());
            }
        }
        _ => faults.push("takes is an object: what a version holds and its limits".into()),
    }
    match o.get("secrets") {
        None | Some(Value::Null) => {}
        Some(Value::Array(a)) if a.len() <= 8 => {
            for (i, s) in a.iter().enumerate() {
                let at = format!("secrets[{i}]");
                let Some(s) = s.as_object() else {
                    faults.push(format!("{at} is an object: name, for, how"));
                    continue;
                };
                let name = text_of(s, "name").unwrap_or_default();
                if !super::secrets::a_name(&name) {
                    faults.push(format!(
                        "{at}.name is small letters, digits and _, 40 at most"
                    ));
                    continue;
                }
                p.secrets.push(Asks {
                    name,
                    what: words_of(s, "for", &at, &mut faults),
                    what_zh: words_of(s, "for_zh", &at, &mut faults),
                    how: words_of(s, "how", &at, &mut faults),
                    how_zh: words_of(s, "how_zh", &at, &mut faults),
                });
            }
        }
        Some(_) => faults.push("secrets is a list of at most 8".into()),
    }
    match o.get("track") {
        None | Some(Value::Null) => {}
        Some(Value::Object(t)) => match t.get("kind").and_then(Value::as_str) {
            Some(k) if TRACKS.contains(&k) => p.track = k.into(),
            _ => faults.push(format!("track.kind is one of {}", TRACKS.join(", "))),
        },
        Some(_) => faults.push("track is an object: {\"kind\": …}".into()),
    }
    match o.get("post_url") {
        Some(Value::String(s)) if count(s) <= PATTERN_MOST && s.starts_with("^https://") => match compiled(s) {
            Ok(re) if re.captures_len() >= 2 => {
                p.post_url = Some(re);
                p.post_url_text = s.clone();
            }
            Ok(_) => faults.push("post_url has a group (…): the post's id there".into()),
            Err(_) => faults.push("post_url is not a regular expression this program reads".into()),
        },
        _ => faults.push(format!(
            "post_url is the pattern a post's link matches, beginning ^https://, at most {PATTERN_MOST} characters"
        )),
    }
    p.faults = bounded(faults);
    p
}

/// What a file says, as a fault quotes it: one line in quotes, at most `QUOTE_MOST` of its characters.
pub fn quoted(text: &str) -> String {
    let t: String = sturnus_base::py::squash(text)
        .chars()
        .filter(|c| !c.is_control() && !sturnus_base::text::unseen(*c))
        .collect();
    let n = t.chars().count();
    let cut: String = t.chars().take(QUOTE_MOST).collect();
    format!("\"{cut}{}\"", if n > QUOTE_MOST { "…" } else { "" })
}

/// A file's faults as they are said: each one line of at most `FAULT_MOST` characters, `FAULTS_MOST` at most (the
/// last of them then says how many more there were).
pub fn bounded(faults: Vec<String>) -> Vec<String> {
    let one = |f: &str| -> String {
        let t = sturnus_base::py::squash(f);
        if t.chars().count() > FAULT_MOST {
            let mut c: String = t.chars().take(FAULT_MOST - 1).collect();
            c.push('…');
            c
        } else {
            t
        }
    };
    let n = faults.len();
    if n <= FAULTS_MOST {
        return faults.iter().map(|f| one(f)).collect();
    }
    let mut out: Vec<String> = faults[..FAULTS_MOST - 1].iter().map(|f| one(f)).collect();
    out.push(format!("and {} more", n - (FAULTS_MOST - 1)));
    out
}

/// The person's own folder, open: opened as its path says without following a link at its last step (`O_NOFOLLOW`),
/// a folder of this user's, its names listed and its files read from that descriptor (as `sturnus_teams::inrepo`
/// reads a repository's), so that what is read is in the folder that was opened, whatever is swapped in.
pub struct Folder(std::fs::File);

/// NAME as one name in a folder: never a path, nor `.` or `..`.
fn one_name(name: &str) -> Option<std::ffi::CString> {
    if name.is_empty() || name == "." || name == ".." || name.contains('/') {
        return None;
    }
    std::ffi::CString::new(name).ok()
}

impl Folder {
    /// The folder DIR, open; None when there is none. Why not, when it is there and is no folder of this user's own
    /// (a link stands there, a file, another's folder).
    pub fn open(dir: &Path) -> Result<Option<Folder>, String> {
        use std::os::fd::FromRawFd;
        use std::os::unix::ffi::OsStrExt;
        let Ok(c) = std::ffi::CString::new(dir.as_os_str().as_bytes()) else {
            return Ok(None);
        };
        // SAFETY: C ends in a NUL; the descriptor, when there is one, is owned by the File from here on.
        let fd = unsafe {
            libc::open(
                c.as_ptr(),
                libc::O_RDONLY
                    | libc::O_DIRECTORY
                    | libc::O_NOFOLLOW
                    | libc::O_NONBLOCK
                    | libc::O_CLOEXEC,
            )
        };
        if fd < 0 {
            let e = std::io::Error::last_os_error();
            // (looked at by its name, as it is now: a link is said so, whichever word the system gave)
            return match std::fs::symlink_metadata(dir) {
                Err(_) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
                Ok(m) if m.file_type().is_symlink() => Err(
                    "the folder is a link, and a link is not followed: no file of yours is read"
                        .into(),
                ),
                Ok(m) if !m.is_dir() => Err("it is not a folder: no file of yours is read".into()),
                _ => Err(format!("the folder cannot be opened: {e}")),
            };
        }
        // SAFETY: a descriptor just opened, which nothing else holds.
        let f = unsafe { std::fs::File::from_raw_fd(fd) };
        let m = f
            .metadata()
            .map_err(|_| "the folder cannot be looked at".to_string())?;
        // SAFETY: geteuid cannot fail.
        if !m.is_dir() || m.uid() != unsafe { libc::geteuid() } {
            return Err("it is no folder of this user's own: no file of it is read".into());
        }
        Ok(Some(Folder(f)))
    }

    /// The names in it that are UTF-8 (other than `.` and `..`), read through a descriptor of its own onto it.
    pub fn names(&self) -> Vec<String> {
        use std::os::fd::AsRawFd;
        // SAFETY: `.` under an open folder is that folder. The stream owns the new descriptor from fdopendir on and
        // closedir closes it; each name is copied before the next is read.
        unsafe {
            let fd = libc::openat(
                self.0.as_raw_fd(),
                c".".as_ptr(),
                libc::O_RDONLY | libc::O_DIRECTORY | libc::O_CLOEXEC,
            );
            if fd < 0 {
                return vec![];
            }
            let stream = libc::fdopendir(fd);
            if stream.is_null() {
                libc::close(fd);
                return vec![];
            }
            let mut names = vec![];
            loop {
                let e = libc::readdir(stream);
                if e.is_null() {
                    break;
                }
                let name = std::ffi::CStr::from_ptr((*e).d_name.as_ptr());
                if let Ok(n) = name.to_str()
                    && n != "."
                    && n != ".."
                {
                    names.push(n.to_string());
                }
            }
            libc::closedir(stream);
            names
        }
    }

    /// The bytes of the file NAME in it: opened without following a link, without waiting should it be a pipe, and
    /// read only when what was opened is a plain file of this user's of at most `FILE_MOST` bytes. Why not.
    pub fn read(&self, name: &str) -> Result<Vec<u8>, String> {
        use std::os::fd::{AsRawFd, FromRawFd};
        let n = one_name(name).ok_or("it is no file's name")?;
        // SAFETY: the folder is open and N ends in a NUL.
        let fd = unsafe {
            libc::openat(
                self.0.as_raw_fd(),
                n.as_ptr(),
                libc::O_RDONLY
                    | libc::O_NOFOLLOW
                    | libc::O_NONBLOCK
                    | libc::O_NOCTTY
                    | libc::O_CLOEXEC,
            )
        };
        if fd < 0 {
            let e = std::io::Error::last_os_error();
            return Err(match e.raw_os_error() {
                Some(libc::ELOOP) | Some(libc::EMLINK) => {
                    "it is a link, and a link is not followed".to_string()
                }
                _ => format!("it cannot be opened: {e}"),
            });
        }
        // SAFETY: a descriptor just opened, which nothing else holds.
        let f = unsafe { std::fs::File::from_raw_fd(fd) };
        let m = f
            .metadata()
            .map_err(|_| "it cannot be looked at".to_string())?;
        if !m.is_file() {
            return Err("it is not a plain file".into());
        }
        // SAFETY: geteuid cannot fail.
        if m.uid() != unsafe { libc::geteuid() } {
            return Err("it is another user's file".into());
        }
        if m.len() > FILE_MOST {
            return Err(format!("it is more than {} KB", FILE_MOST >> 10));
        }
        let mut b = Vec::new();
        f.take(FILE_MOST + 1)
            .read_to_end(&mut b)
            .map_err(|_| "it cannot be read".to_string())?;
        if b.len() as u64 > FILE_MOST {
            return Err(format!("it is more than {} KB", FILE_MOST >> 10));
        }
        Ok(b)
    }

    /// The files that are read of it, in the order of their names, with their ids: a name `ID.json` of an id, the
    /// first `OWN_MOST` of them; and the names of the others that end in `.json` (no id's name, or past the most).
    /// `all` and `one` read the same by this.
    pub fn chosen(&self) -> (Vec<(String, String)>, Vec<String>) {
        let mut names: Vec<String> = self
            .names()
            .into_iter()
            .filter(|n| n.ends_with(".json") && !n.starts_with('.'))
            .collect();
        names.sort();
        let mut out = vec![];
        let mut skipped = vec![];
        for n in names {
            match n.strip_suffix(".json").filter(|id| an_id(id)) {
                Some(id) if out.len() < OWN_MOST => out.push((n.clone(), id.to_string())),
                _ => skipped.push(n),
            }
        }
        (out, skipped)
    }

    /// The file NAME of it, read and judged as the platform FILE_ID; SHOWN: its path, as the page shows it.
    pub fn platform(&self, name: &str, file_id: &str, shown: &str) -> Platform {
        let doc = self.read(name).and_then(|b| {
            let t = String::from_utf8(b).map_err(|_| "it is not UTF-8 text".to_string())?;
            sturnus_base::py::loads(&t)
                .map_err(|e| format!("it is not JSON: {}", super::kept(&e.to_string(), 160)))
        });
        match doc {
            Ok(doc) => read_doc(&doc, file_id, "own", shown),
            Err(why) => Platform {
                id: file_id.to_string(),
                layer: "own".into(),
                path: shown.to_string(),
                track: "none".into(),
                faults: bounded(vec![why]),
                ..Platform::default()
            },
        }
    }
}

/// What the program ships, read. (once: it is the same as long as the program runs, and its patterns take time to make)
pub fn shipped() -> Vec<Platform> {
    static READ: LazyLock<Vec<Platform>> = LazyLock::new(|| {
        SHIPPED
            .iter()
            .map(|(id, text)| {
                let doc = sturnus_base::py::loads(text).unwrap_or(Value::Null);
                read_doc(
                    &doc, id, "shipped",
                    // (carried in the program: no file of the person's machine; said so where a path would be)
                    "",
                )
            })
            .collect()
    });
    READ.clone()
}

/// The files of the person's own folder DIR (`Folder::chosen`), each read and judged; with the names of those left
/// out. A folder that is not there, or is no folder of this user's own (a link is not followed), has none.
pub fn own(dir: &Path) -> (Vec<Platform>, Vec<String>) {
    let Ok(Some(f)) = Folder::open(dir) else {
        return (vec![], vec![]);
    };
    let (chosen, skipped) = f.chosen();
    let out = chosen
        .iter()
        .map(|(n, id)| f.platform(n, id, &dir.join(n).to_string_lossy()))
        .collect();
    (out, skipped)
}

/// Why the person's own folder DIR is not read, when it is there and is not: '' when it is read, or not there.
pub fn own_fault(dir: &Path) -> String {
    Folder::open(dir).err().unwrap_or_default()
}

/// Every platform, the person's own in the place of a shipped one of its id, in the order: the shipped ones as they
/// are shipped, then the person's own new ones by their ids. With the names of files of the own folder that were
/// left out (no id's name, or too many).
pub fn all(dir: &Path) -> (Vec<Platform>, Vec<String>) {
    let (mine, skipped) = own(dir);
    let mut out: Vec<Platform> = shipped()
        .into_iter()
        .map(|s| mine.iter().find(|m| m.id == s.id).cloned().unwrap_or(s))
        .collect();
    for m in mine {
        if !out.iter().any(|p| p.id == m.id) {
            out.push(m);
        }
    }
    (out, skipped)
}

/// The platform ID as it is used now, as `all` has it; None when there is none. One with faults is given back too:
/// the caller asks `usable`.
pub fn one(dir: &Path, id: &str) -> Option<Platform> {
    if !an_id(id) {
        return None;
    }
    if let Ok(Some(f)) = Folder::open(dir) {
        let (chosen, _) = f.chosen();
        if let Some((n, id)) = chosen.iter().find(|(_, i)| i == id) {
            return Some(f.platform(n, id, &dir.join(n).to_string_lossy()));
        }
    }
    shipped().into_iter().find(|p| p.id == id)
}

/// A field's limits in one short line, in English (what `amail publish platforms` prints).
fn field_words(name: &str, f: &Field) -> String {
    let mut w = name.to_string();
    if name == "where" && !f.what.is_empty() {
        w = format!("where ({})", f.what);
    }
    let mut more = vec![];
    match name {
        "images" => {
            if f.least > 0 {
                more.push(format!("{} to {}", f.least, f.most));
            } else {
                more.push(format!("up to {}", f.most));
            }
        }
        "video" | "link" => {}
        "tags" => {
            more.push(format!("up to {}", f.most));
            more.push(format!("each ≤ {}", f.each));
            if f.total > 0 {
                more.push(format!("all ≤ {}", f.total));
            }
        }
        _ if f.most > 0 => more.push(format!("≤ {}", f.most)),
        _ => {}
    }
    if f.posts > 1 {
        more.push(format!(
            "a thread of up to {} posts parted by a line of ---",
            f.posts
        ));
    }
    if !f.format.is_empty() {
        more.push(f.format.clone());
    }
    if f.count == "x" {
        more.push(
            "counted as X counts: a link 23, a character of Chinese, Japanese or Korean 2".into(),
        );
    }
    if f.needed {
        more.push("needed".into());
    }
    if more.is_empty() {
        w
    } else {
        format!("{w} {}", more.join(", "))
    }
}

/// How a platform takes posts, in one line of English.
pub fn takes_words(p: &Platform) -> String {
    let mut parts: Vec<String> = FIELDS
        .iter()
        .filter_map(|n| p.takes.field(n).map(|f| field_words(n, f)))
        .collect();
    for g in &p.takes.either {
        parts.push(format!("one of {} needed", g.join(" / ")));
    }
    for g in &p.takes.apart {
        parts.push(format!("not {} together", g.join(" and ")));
    }
    parts.join("; ")
}

/// What a file of the person's starts as (`amail publish platform new ID`): every field there, to be filled in.
pub fn starting_file(id: &str) -> Value {
    json!({
        "format": FORMAT,
        "id": id,
        "name": id,
        "name_zh": id,
        "lang": "en",
        "compose": "https://example.invalid/submit",
        "takes": {
            "title": {"most": 100, "needed": true},
            "text": {"most": 2000},
            "summary": null,
            "link": {"needed": false},
            "where": null,
            "tags": null,
            "images": {"least": 0, "most": 4},
            "video": false
        },
        "voice": "How to write there: the tone, what readers like, what they dislike.",
        "fill": "Open the compose page in the person's browser. If it asks to sign in, stop and say so. Put the title in … and the text in …. Do not press the button that publishes.",
        "secrets": [],
        "track": {"kind": "none"},
        "post_url": "^https://example\\.invalid/p/([0-9]+)$"
    })
}

/// The platform as the page and sessions are given it: what its file says (the person's words, texts only where the
/// file has texts), where it is, its faults, whether it can be used; and `rev`, the SHA-256 of all that, another one
/// once any of it is another (what the page showed of a platform is said back by it: `routes::as_seen`).
pub fn view(p: &Platform) -> Value {
    let take = |name: &str| -> Value {
        match p.takes.field(name) {
            None => Value::Null,
            Some(f) => {
                json!({"most": f.most, "least": f.least, "needed": f.needed, "posts": f.posts, "cover": f.cover,
                              "mark": f.mark,
                              "each": f.each, "total": f.total, "format": f.format, "count": f.count, "about": f.about,
                              "about_zh": f.about_zh, "what": f.what, "what_zh": f.what_zh,
                              "pattern": f.pattern.as_ref().map(|r| r.as_str().to_string()).unwrap_or_default()})
            }
        }
    };
    let mut takes = Map::new();
    for f in FIELDS {
        takes.insert(f.into(), take(f));
    }
    takes.insert("either".into(), json!(p.takes.either));
    takes.insert("apart".into(), json!(p.takes.apart));
    let mut v = json!({
        "id": p.id, "name": p.name, "name_zh": p.name_zh, "lang": p.lang, "compose": p.compose,
        "takes": takes, "takes_line": takes_words(p), "voice": p.voice, "fill": p.fill,
        "track": p.track, "post_url": p.post_url_text, "layer": p.layer, "path": p.path,
        "faults": p.faults, "usable": p.usable(),
        "secrets": p.secrets.iter().map(|s| json!({"name": s.name, "for": s.what, "for_zh": s.what_zh,
                                                    "how": s.how, "how_zh": s.how_zh})).collect::<Vec<_>>(),
    });
    let sum = <sha2::Sha256 as sha2::Digest>::digest(v.to_string());
    v["rev"] = json!(format!("{sum:x}"));
    v
}

/// A platform's view (`view`) with its file's long words left out (how to write and fill there, what a field or a
/// secret is about), and said to be (`cut`): what names it, its limits, its faults and where its file is stay.
pub fn cut(v: &mut Value) {
    for k in ["voice", "fill", "takes_line"] {
        v[k] = json!("");
    }
    if let Some(t) = v["takes"].as_object_mut() {
        for f in FIELDS {
            if let Some(o) = t.get_mut(f).and_then(Value::as_object_mut) {
                for k in ["about", "about_zh", "what", "what_zh", "format", "pattern"] {
                    o.insert(k.into(), json!(""));
                }
            }
        }
    }
    if let Some(list) = v["secrets"].as_array_mut() {
        for s in list {
            for k in ["for", "for_zh", "how", "how_zh"] {
                s[k] = json!("");
            }
        }
    }
    v["cut"] = json!(true);
}

// ---------- a version held against what its platform takes ----------

/// What a version holds, as it is held against its platform's limits: its fields, the piece's link, and how many of
/// its files are pictures, videos and anything else.
#[derive(Clone, Debug, Default)]
pub struct Shape<'a> {
    pub title: &'a str,
    pub text: &'a str,
    pub summary: &'a str,
    pub place: &'a str,
    pub tags: &'a [String],
    pub link: &'a str,
    pub images: usize,
    pub videos: usize,
    pub others: usize,
}

/// Something over a limit: the field (`title`, `text`, `post` (one post of a thread: `n`-th), `posts`, `summary`,
/// `where`, `tags`, `tag`, `tags_total`, `images`, `video`), how much it is, and the most.
#[derive(Clone, Debug, PartialEq)]
pub struct Over {
    pub field: String,
    pub n: usize,
    pub most: usize,
    pub post: usize,
}

/// What keeps a version from being made `ready`: what is over a limit, what is missing (a field's name, or a group
/// of `either` as `a|b`), and what is otherwise wrong (`where` of another shape, fields given together that a
/// platform takes apart, files of a kind it does not take).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Checked {
    pub over: Vec<Over>,
    pub missing: Vec<String>,
    pub wrong: Vec<String>,
}

impl Checked {
    pub fn fine(&self) -> bool {
        self.over.is_empty() && self.missing.is_empty() && self.wrong.is_empty()
    }

    /// What it is, in the person's language: one line.
    pub fn words(&self) -> String {
        let zh_en = |zh: String, en: String| sturnus_base::tx(&zh, &en).to_string();
        let mut out: Vec<String> = vec![];
        for o in &self.over {
            out.push(match o.field.as_str() {
                "post" => zh_en(
                    format!("第 {} 条有 {} 字，最多 {}", o.post, o.n, o.most),
                    format!("post {} is {} characters, {} at most", o.post, o.n, o.most),
                ),
                "posts" => zh_en(
                    format!("有 {} 条，最多 {} 条", o.n, o.most),
                    format!("{} posts, {} at most", o.n, o.most),
                ),
                "tags" => zh_en(
                    format!("标签 {} 个，最多 {} 个", o.n, o.most),
                    format!("{} tags, {} at most", o.n, o.most),
                ),
                "tag" => zh_en(
                    format!("一个标签有 {} 字，最多 {}", o.n, o.most),
                    format!("a tag is {} characters, {} at most", o.n, o.most),
                ),
                "tags_total" => zh_en(
                    format!("标签一共 {} 字，最多 {}", o.n, o.most),
                    format!(
                        "the tags are {} characters together, {} at most",
                        o.n, o.most
                    ),
                ),
                "images" => zh_en(
                    format!("图片 {} 张，最多 {} 张", o.n, o.most),
                    format!("{} pictures, {} at most", o.n, o.most),
                ),
                "video" => zh_en(
                    format!("视频 {} 个，最多 {} 个", o.n, o.most),
                    format!("{} videos, {} at most", o.n, o.most),
                ),
                f => zh_en(
                    format!("{} 有 {} 字，最多 {}", field_zh(f), o.n, o.most),
                    format!(
                        "the {} is {} characters, {} at most",
                        field_en(f),
                        o.n,
                        o.most
                    ),
                ),
            });
        }
        for m in &self.missing {
            let names_zh: Vec<&str> = m.split('|').map(field_zh).collect();
            let names_en: Vec<&str> = m.split('|').map(field_en).collect();
            out.push(if names_zh.len() > 1 {
                zh_en(
                    format!("{} 至少要有一样", names_zh.join("、")),
                    format!("one of {} is needed", names_en.join(", ")),
                )
            } else {
                zh_en(
                    format!("缺{}", names_zh[0]),
                    format!("the {} is needed", names_en[0]),
                )
            });
        }
        for w in &self.wrong {
            out.push(match w.split_once(':') {
                Some(("apart", g)) => zh_en(
                    format!(
                        "{} 不能一起发",
                        g.split('|').map(field_zh).collect::<Vec<_>>().join("和")
                    ),
                    format!(
                        "{} do not go together",
                        g.split('|').map(field_en).collect::<Vec<_>>().join(" and ")
                    ),
                ),
                Some(("where", _)) => zh_en(
                    "发到哪里的写法不对".into(),
                    "where it goes is not of the shape the platform takes".into(),
                ),
                _ => zh_en(
                    "有不是图片也不是视频的文件".into(),
                    "a file is neither a picture nor a video".into(),
                ),
            });
        }
        out.join(sturnus_base::tx("；", "; "))
    }

    pub fn to_json(&self) -> Value {
        json!({"over": self.over.iter().map(|o| json!({"field": o.field, "n": o.n, "most": o.most, "post": o.post}))
                    .collect::<Vec<_>>(),
               "missing": self.missing, "wrong": self.wrong})
    }
}

fn field_zh(f: &str) -> &str {
    match f {
        "title" => "标题",
        "text" => "正文",
        "summary" => "摘要",
        "link" => "链接",
        "where" => "发到哪里",
        "tags" => "标签",
        "images" => "图片",
        "video" => "视频",
        other => other,
    }
}

fn field_en(f: &str) -> &str {
    match f {
        "where" => "place it goes to",
        "images" => "pictures",
        other => other,
    }
}

/// A thread's text as its posts: parted by a line that holds only `---`, each trimmed, none empty.
pub fn posts_of(text: &str) -> Vec<String> {
    let mut out = vec![];
    let mut cur = String::new();
    for line in text.split('\n') {
        if line.trim() == "---" {
            out.push(std::mem::take(&mut cur));
        } else {
            if !cur.is_empty() {
                cur.push('\n');
            }
            cur.push_str(line);
        }
    }
    out.push(cur);
    out.into_iter()
        .map(|p| p.trim().to_string())
        .filter(|p| !p.is_empty())
        .collect()
}

/// TAGS as they are put in: each with the mark that stands before it, where they are words of the post; else parted by
/// commas, as a field of them takes them.
pub fn tags_words(t: &Takes, tags: &[String]) -> String {
    let mark = t.tags.as_ref().map_or("", |f| f.mark.as_str());
    if mark.is_empty() {
        return tags.join(", ");
    }
    let marked: Vec<String> = tags.iter().map(|x| format!("{mark}{x}")).collect();
    marked.join(" ")
}

/// A thread's posts as they go out: those of TEXT, and TAGS on a line of their own at the end of the first where they are
/// words of the post (a thread has no field for them).
pub fn thread_of(t: &Takes, text: &str, tags: &[String]) -> Vec<String> {
    let mut posts = posts_of(text);
    let words = t.tags.as_ref().is_some_and(|f| !f.mark.is_empty()) && !tags.is_empty();
    if let Some(first) = posts.first_mut().filter(|_| words) {
        first.push_str("\n\n");
        first.push_str(&tags_words(t, tags));
    }
    posts
}

/// The version V held against what the platform P takes.
pub fn check(p: &Platform, v: &Shape) -> Checked {
    let t = &p.takes;
    let mut c = Checked::default();
    let over = |c: &mut Checked, field: &str, n: usize, most: usize| {
        if most > 0 && n > most {
            c.over.push(Over {
                field: field.into(),
                n,
                most,
                post: 0,
            });
        }
    };
    let has = |name: &str| -> bool {
        match name {
            "title" => !v.title.trim().is_empty(),
            // (a thread of nothing but the lines that part its posts says nothing)
            "text" if t.text.as_ref().is_some_and(|f| f.posts > 1) => !posts_of(v.text).is_empty(),
            "text" => !v.text.trim().is_empty(),
            "summary" => !v.summary.trim().is_empty(),
            "link" => !v.link.trim().is_empty(),
            "where" => !v.place.trim().is_empty(),
            "tags" => !v.tags.is_empty(),
            "images" => v.images > 0,
            "video" => v.videos > 0,
            _ => false,
        }
    };
    for (name, f) in [
        ("title", &t.title),
        ("summary", &t.summary),
        ("where", &t.place),
    ] {
        let given = match name {
            "title" => v.title,
            "summary" => v.summary,
            _ => v.place,
        };
        if let Some(f) = f {
            over(&mut c, name, count_as(&f.count, given), f.most);
            if name == "where"
                && !given.trim().is_empty()
                && f.pattern
                    .as_ref()
                    .is_some_and(|re| !re.is_match(given.trim()))
            {
                c.wrong.push("where:".into());
            }
        }
    }
    if let Some(f) = &t.text {
        if f.posts > 1 {
            let posts = thread_of(t, v.text, v.tags);
            for (i, post) in posts.iter().enumerate() {
                let n = count_as(&f.count, post);
                if f.most > 0 && n > f.most {
                    c.over.push(Over {
                        field: "post".into(),
                        n,
                        most: f.most,
                        post: i + 1,
                    });
                }
            }
            over(&mut c, "posts", posts.len(), f.posts);
            // (its tags are words of the first post: where there is none, they would go nowhere)
            let words = t.tags.as_ref().is_some_and(|f| !f.mark.is_empty()) && !v.tags.is_empty();
            if posts.is_empty() && words && !c.missing.iter().any(|m| m == "text") {
                c.missing.push("text".into());
            }
        } else {
            over(&mut c, "text", count_as(&f.count, v.text), f.most);
        }
    }
    if let Some(f) = &t.tags {
        over(&mut c, "tags", v.tags.len(), f.most);
        for tag in v.tags {
            over(&mut c, "tag", count_as(&f.count, tag), f.each);
        }
        if f.total > 0 {
            // (all together as they stand in one field, with a mark between each two of them)
            let each: usize = v.tags.iter().map(|t| count_as(&f.count, t)).sum();
            over(
                &mut c,
                "tags_total",
                each + v.tags.len().saturating_sub(1),
                f.total,
            );
        }
    }
    let images_most = t.images.as_ref().map_or(0, |f| f.most);
    if v.images > images_most {
        c.over.push(Over {
            field: "images".into(),
            n: v.images,
            most: images_most,
            post: 0,
        });
    }
    let video_most = usize::from(t.video.is_some());
    if v.videos > video_most {
        c.over.push(Over {
            field: "video".into(),
            n: v.videos,
            most: video_most,
            post: 0,
        });
    }
    if v.others > 0 {
        c.wrong.push("files:".into());
    }
    for name in FIELDS {
        let Some(f) = t.field(name) else { continue };
        let short = match name {
            "images" => f.least > 0 && v.images < f.least,
            _ => f.needed && !has(name),
        };
        if short {
            c.missing.push(name.into());
        }
    }
    for g in &t.either {
        if !g.iter().any(|f| has(f)) {
            c.missing.push(g.join("|"));
        }
    }
    for g in &t.apart {
        if g.iter().filter(|f| has(f)).count() > 1 {
            c.wrong.push(format!("apart:{}", g.join("|")));
        }
    }
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A post's address has more forms than one on most platforms: each shipped file takes those in use and gives the
    /// post's id from whichever matched; what is no post's address is refused.
    #[test]
    fn a_post_s_address_is_known_in_each_of_its_forms() {
        let all = shipped();
        let id =
            |platform: &str, url: &str| all.iter().find(|p| p.id == platform).unwrap().post_id(url);
        for (platform, url, want) in [
            (
                "reddit",
                "https://www.reddit.com/r/rust/comments/1abc2d/a_title/",
                Some("1abc2d"),
            ),
            (
                "reddit",
                "https://old.reddit.com/comments/1abc2d",
                Some("1abc2d"),
            ),
            ("reddit", "https://redd.it/1abc2d", Some("1abc2d")),
            ("reddit", "https://www.reddit.com/r/rust/s/AbCdEf", None),
            (
                "x",
                "https://x.com/someone/status/1900000000000000001",
                Some("1900000000000000001"),
            ),
            (
                "youtube",
                "https://www.youtube.com/watch?v=abcdefghijk",
                Some("abcdefghijk"),
            ),
            (
                "youtube",
                "https://youtube.com/watch?t=3&v=abcdefghijk",
                Some("abcdefghijk"),
            ),
            (
                "youtube",
                "https://m.youtube.com/shorts/abcdefghijk",
                Some("abcdefghijk"),
            ),
            (
                "youtube",
                "https://youtu.be/abcdefghijk?t=9",
                Some("abcdefghijk"),
            ),
            (
                "youtube",
                "https://www.youtube.com/channel/abcdefghijk",
                None,
            ),
            (
                "xiaohongshu",
                "https://www.xiaohongshu.com/explore/0123456789abcdef01234567?x=1",
                Some("0123456789abcdef01234567"),
            ),
            (
                "xiaohongshu",
                "https://www.xiaohongshu.com/user/profile/aaaaaaaaaaaaaaaaaaaaaaaa/0123456789abcdef01234567",
                Some("0123456789abcdef01234567"),
            ),
            (
                "xiaohongshu",
                "https://xhslink.com/a/AbC123xyz",
                Some("AbC123xyz"),
            ),
            (
                "wechat-mp",
                "https://mp.weixin.qq.com/s/AbCdEf_123-xyz",
                Some("AbCdEf_123-xyz"),
            ),
            (
                "wechat-mp",
                "https://mp.weixin.qq.com/s?__biz=MzA5MTIzNDU2Nw==&mid=2650000001&idx=1&sn=0123456789abcdef0123456789abcdef&chksm=x",
                Some("0123456789abcdef0123456789abcdef"),
            ),
            (
                "wechat-mp",
                "https://mp.weixin.qq.com/s?__biz=MzA5MTIzNDU2Nw==&tempkey=abc",
                None,
            ),
        ] {
            assert_eq!(id(platform, url).as_deref(), want, "{platform}: {url}");
        }
    }

    #[test]
    fn the_six_shipped_load_without_a_fault() {
        let all = shipped();
        assert_eq!(all.len(), 6);
        for p in &all {
            assert!(p.usable(), "{}: {:?}", p.id, p.faults);
            assert!(p.fill.contains("Do not press"), "{}", p.id);
        }
        let hn = all.iter().find(|p| p.id == "hn").unwrap();
        assert_eq!(
            hn.post_id("https://news.ycombinator.com/item?id=4242")
                .as_deref(),
            Some("4242")
        );
        assert_eq!(
            hn.post_id("https://news.ycombinator.com/item?id=4242&x=<b>"),
            None
        );
        let yt = all.iter().find(|p| p.id == "youtube").unwrap();
        assert_eq!(
            yt.post_id("https://youtu.be/abcdefghijk").as_deref(),
            Some("abcdefghijk")
        );
        assert_eq!(
            yt.post_id("https://www.youtube.com/watch?v=abcdefghijk&t=3")
                .as_deref(),
            Some("abcdefghijk")
        );
        let r = all.iter().find(|p| p.id == "reddit").unwrap();
        assert_eq!(
            r.post_id("https://www.reddit.com/r/rust/comments/1abc2d/some_title/")
                .as_deref(),
            Some("1abc2d")
        );
        assert!(r.takes.place.as_ref().unwrap().needed);
    }

    #[test]
    fn a_file_says_each_of_its_faults() {
        let all = json!({"format": "x", "id": "other", "name": "", "takes": {"title": {"most": "9"}, "either": [["no"]]},
                         "track": {"kind": "https://example.invalid/"}, "post_url": "^https://(", "fill": ""});
        let p = read_doc(&all, "mine", "own", "/x/mine.json");
        assert!(!p.usable());
        // (eight at most: the last says how many more)
        assert_eq!(p.faults.len(), FAULTS_MOST, "{:?}", p.faults);
        assert!(
            p.faults[FAULTS_MOST - 1].starts_with("and "),
            "{:?}",
            p.faults
        );
        for want in ["format", "id ", "name", "fill", "takes.title.most"] {
            assert!(
                p.faults.iter().any(|f| f.starts_with(want)),
                "{want}: {:?}",
                p.faults
            );
        }
        // the rest, said of a file that has fewer
        let mut fewer = sturnus_base::py::loads(SHIPPED[0].1).unwrap();
        fewer["takes"]["either"] = json!([["no"]]);
        fewer["track"] = json!({"kind": "https://example.invalid/"});
        fewer["post_url"] = json!("^https://(");
        let p = read_doc(&fewer, "hn", "own", "/x/hn.json");
        for want in ["takes.either", "track.kind", "post_url"] {
            assert!(
                p.faults.iter().any(|f| f.starts_with(want)),
                "{want}: {:?}",
                p.faults
            );
        }
    }

    #[test]
    fn unknown_fields_are_kept_and_ignored() {
        let mut doc = sturnus_base::py::loads(SHIPPED[0].1).unwrap();
        doc["later"] = json!({"anything": [1, 2]});
        let p = read_doc(&doc, "hn", "own", "/x/hn.json");
        assert!(p.usable(), "{:?}", p.faults);
        assert!(p.raw.contains_key("later"));
    }

    #[test]
    fn a_version_is_held_against_its_limits() {
        let all = shipped();
        let get = |id: &str| all.iter().find(|p| p.id == id).unwrap().clone();
        let hn = get("hn");
        let long = "t".repeat(81);
        let c = check(
            &hn,
            &Shape {
                title: &long,
                ..Shape::default()
            },
        );
        assert_eq!(c.over[0].field, "title");
        assert_eq!(c.missing, vec!["link|text".to_string()]);
        let c = check(
            &hn,
            &Shape {
                title: "Show HN: a thing",
                link: "https://example.invalid",
                ..Shape::default()
            },
        );
        assert!(c.fine(), "{c:?}");
        let x = get("x");
        let thread = format!("{}\n---\nsecond\n---\n{}", "a".repeat(10), "b".repeat(281));
        let c = check(
            &x,
            &Shape {
                text: &thread,
                images: 2,
                videos: 1,
                ..Shape::default()
            },
        );
        assert!(
            c.over.iter().any(|o| o.field == "post" && o.post == 3),
            "{c:?}"
        );
        assert!(c.wrong.iter().any(|w| w.starts_with("apart:")), "{c:?}");
        let xhs = get("xiaohongshu");
        let c = check(
            &xhs,
            &Shape {
                title: "标题",
                text: "正文",
                ..Shape::default()
            },
        );
        assert_eq!(c.missing, vec!["images|video".to_string()]);
        let r = get("reddit");
        let c = check(
            &r,
            &Shape {
                title: "t",
                text: "x",
                place: "r/no such",
                ..Shape::default()
            },
        );
        assert!(c.wrong.iter().any(|w| w.starts_with("where")), "{c:?}");
        assert!(!c.words().is_empty());
    }
}
