//! What every crate of Sturnus needs, and nothing that knows what Sturnus is for.
//!
//! The Python program is the measure of these: text is counted and cut by code points as Python's `len` and slices
//! do, a JSON file is written whole or not at all, time is seconds since the epoch as a float, and two strings are as
//! alike as difflib says.

pub mod carry;
pub mod difflib;
pub mod front;
pub mod lang;
pub mod pace;
pub mod paths;
pub mod procs;
pub mod py;
pub mod run;
pub mod text;
pub mod toml;

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

pub use lang::{Lang, tx, with_lang};
pub use text::{clip, py_len, py_slice};

/// Now, as the record keeps time: seconds since the epoch.
pub fn now() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

/// A JSON file read: `None` when it is not there or is no JSON (the Python's `get(file, default)`).
pub fn get(file: impl AsRef<Path>) -> Option<serde_json::Value> {
    let text = std::fs::read_to_string(file).ok()?;
    serde_json::from_str(&text).ok()
}

/// A JSON file written whole or not at all: to a file of this process's own beside it, then renamed over it.
pub fn put(file: impl AsRef<Path>, value: &serde_json::Value, indent: bool) -> std::io::Result<()> {
    let file = file.as_ref();
    std::fs::rename(beside(file, value, indent)?, file)
}

/// The same (indented), only where FILE is still what it was when it was read, WAS (None: it was not there): what
/// another program wrote there meanwhile is not written over. Whether it was written.
pub fn put_over(
    file: impl AsRef<Path>,
    value: &serde_json::Value,
    was: Option<&[u8]>,
) -> std::io::Result<bool> {
    let file = file.as_ref();
    let tmp = beside(file, value, true)?;
    let now = match std::fs::read(file) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        read => read.map(Some),
    };
    let same = now.map(|now| now.as_deref() == was);
    match same {
        Ok(true) => std::fs::rename(&tmp, file)?,
        _ => std::fs::remove_file(&tmp)?,
    }
    same
}

/// VALUE written to a file of this process's own beside FILE.
fn beside(
    file: &Path,
    value: &serde_json::Value,
    indent: bool,
) -> std::io::Result<std::ffi::OsString> {
    let mut tmp = file.as_os_str().to_owned();
    tmp.push(format!(".{}.tmp", std::process::id()));
    let text = if indent {
        serde_json::to_string_pretty(value)
    } else {
        serde_json::to_string(value)
    }
    .map_err(std::io::Error::other)?;
    std::fs::write(&tmp, text)?;
    Ok(tmp)
}

/// Whether a process is there (signal 0, as `os.kill(pid, 0)`): one of another user's counts as not there.
pub fn alive(pid: i64) -> bool {
    if pid <= 0 || pid > i32::MAX as i64 {
        return false;
    }
    // SAFETY: kill with signal 0 sends nothing; it only asks whether the process could be signalled.
    unsafe { libc::kill(pid as libc::pid_t, 0) == 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_json_file_is_read_back_as_written_and_a_missing_one_is_none() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("a.json");
        assert!(get(&f).is_none());
        put(&f, &serde_json::json!({"名字": "一", "n": 1}), false).unwrap();
        assert_eq!(get(&f).unwrap()["名字"], "一");
        assert!(std::fs::read_to_string(&f).unwrap().contains("名字")); // (not escaped: as ensure_ascii=False)
        std::fs::write(&f, "{not json").unwrap();
        assert!(get(&f).is_none());
        // (written over only as it was read)
        let (one, two) = (serde_json::json!({"n": 1}), serde_json::json!({"n": 2}));
        assert!(!put_over(&f, &one, None).unwrap());
        assert!(!put_over(&f, &one, Some(b"{}")).unwrap());
        assert!(get(&f).is_none());
        assert!(put_over(&f, &one, Some(b"{not json")).unwrap());
        std::fs::remove_file(&f).unwrap();
        assert!(!put_over(&f, &two, Some(b"{}")).unwrap() && !f.exists());
        assert!(put_over(&f, &two, None).unwrap());
        assert_eq!(get(&f).unwrap(), two);
        let left = std::fs::read_dir(dir.path()).unwrap().count();
        assert_eq!(left, 1, "nothing is left beside it");
    }

    #[test]
    fn this_process_is_alive_and_none_is_not() {
        assert!(alive(std::process::id() as i64));
        assert!(!alive(0));
        assert!(!alive(-1));
    }
}
