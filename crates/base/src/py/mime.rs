//! The type of a file by its name, as Python's `mimetypes` says it (`mimetypes.guess_type(path)[0]`, strict): Python
//! 3.9's own table (written out by `tables.py` into `mime_types.rs`), with what the system's `mime.types` files add
//! and change, read once, in the order `mimetypes.knownfiles` names them (on macOS `/etc/apache2/mime.types`).

use std::collections::HashMap;
use std::sync::OnceLock;

use super::mime_types::{ENCODINGS, SUFFIXES, TYPES};
use super::paths::splitext;
use super::text::{lower, split};

/// (`mimetypes.knownfiles`)
pub const KNOWNFILES: [&str; 9] = [
    "/etc/mime.types",
    "/etc/httpd/mime.types",
    "/etc/httpd/conf/mime.types",
    "/etc/apache/mime.types",
    "/etc/apache2/mime.types",
    "/usr/local/etc/httpd/conf/mime.types",
    "/usr/local/lib/netscape/mime.types",
    "/usr/local/etc/httpd/conf/mime.types",
    "/usr/local/etc/mime.types",
];

/// What `mimetypes.MimeTypes` knows (its strict types).
#[derive(Debug, Clone)]
pub struct Db {
    types: HashMap<String, String>,
}

impl Db {
    /// `MimeTypes(filenames=())`: Python's own table and nothing else.
    pub fn defaults() -> Db {
        Db {
            types: TYPES
                .iter()
                .map(|(e, t)| (e.to_string(), t.to_string()))
                .collect(),
        }
    }

    /// `readfp`: the lines of a `mime.types` file, `type ext ext …`, what follows a word that begins with `#` left
    /// out. An extension already known takes the new type.
    pub fn readfp(&mut self, text: &str) {
        for line in text.split_inclusive(['\n', '\r']) {
            let mut words: Vec<&str> = split(line);
            if let Some(i) = words.iter().position(|w| w.starts_with('#')) {
                words.truncate(i);
            }
            if let Some((ty, suffixes)) = words.split_first() {
                for s in suffixes {
                    self.types.insert(format!(".{s}"), ty.to_string());
                }
            }
        }
    }

    /// `guess_type(url)[0]`: the type of a path by its extension (an extension that stands for another, `.tgz`, read
    /// as that one; one of packing, `.gz`, passed over to the one before it), as written, else in lower case.
    pub fn guess_type(&self, url: &str) -> Option<String> {
        let (mut base, mut ext) = splitext(url);
        while let Some((_, to)) = SUFFIXES.iter().find(|(s, _)| *s == ext) {
            (base, ext) = splitext(&format!("{base}{to}"));
        }
        if ENCODINGS.iter().any(|(e, _)| *e == ext) {
            (_, ext) = splitext(&base);
        }
        self.types
            .get(&ext)
            .or_else(|| self.types.get(&lower(&ext)))
            .cloned()
    }
}

/// `mimetypes.guess_type(path)[0]`, with the system's files read the first time (`mimetypes.init()`). A file that
/// is no UTF-8 is passed over (Python's `init` raises, and every guess with it).
pub fn guess_type(path: &str) -> Option<String> {
    static DB: OnceLock<Db> = OnceLock::new();
    DB.get_or_init(|| {
        let mut db = Db::defaults();
        for f in KNOWNFILES {
            if std::path::Path::new(f).is_file()
                && let Ok(text) = std::fs::read_to_string(f)
            {
                db.readfp(&text);
            }
        }
        db
    })
    .guess_type(path)
}
