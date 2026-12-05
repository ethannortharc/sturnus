//! An exception as the Python raises it: the name of its class and what `str()` of it says, carried in an
//! `anyhow::Error`; the words of an `OSError` and of a `UnicodeDecodeError`. (What names an error of SQLite as Python's
//! sqlite3 does is `sturnus_store::py`'s.)

use std::fmt;

use super::repr::repr_str;

/// An exception as the Python raises it: the name of its type and its text. It travels in an `anyhow::Error`; what a
/// page or a log is told of it is `f'{type(e).__name__}: {e}'` (`sturnus_store::py::shown`, `described`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Raised {
    pub kind: String,
    pub text: String,
}

impl fmt::Display for Raised {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text)
    }
}

impl std::error::Error for Raised {}

/// `raise KIND(TEXT)`.
pub fn raise(kind: &str, text: impl Into<String>) -> anyhow::Error {
    Raised {
        kind: kind.into(),
        text: text.into(),
    }
    .into()
}

/// What indexing None raises (`j['state']` of a job that is not there).
pub fn none_subscript() -> anyhow::Error {
    raise("TypeError", "'NoneType' object is not subscriptable")
}

/// `str(e)` of an error: an error of the system as Python's OSError words it (`[Errno 2] No such file or directory`),
/// any other by its own words.
pub fn str_of(e: &anyhow::Error) -> String {
    match e.downcast_ref::<std::io::Error>() {
        Some(io) => match io.raw_os_error() {
            Some(n) => format!("[Errno {n}] {}", strerror(n)),
            None => io.to_string(),
        },
        None => e.to_string(),
    }
}

/// The words of the system's error number N (`os.strerror`).
pub fn strerror(n: i32) -> String {
    let mut buf = [0 as libc::c_char; 512];
    // SAFETY: strerror_r writes a terminated string of at most the length given into the buffer.
    unsafe {
        if libc::strerror_r(n, buf.as_mut_ptr(), buf.len()) != 0 {
            return format!("Unknown error {n}");
        }
        std::ffi::CStr::from_ptr(buf.as_ptr())
            .to_string_lossy()
            .into_owned()
    }
}

/// `str(e)` of the `OSError` Python raises for this error: `[Errno 2] No such file or directory: 'name'` (with no
/// name when the call had none).
pub fn os_error(e: &std::io::Error, filename: Option<&str>) -> String {
    match e.raw_os_error() {
        Some(n) => match filename {
            Some(f) => format!("[Errno {n}] {}: {}", strerror(n), repr_str(f)),
            None => format!("[Errno {n}] {}", strerror(n)),
        },
        None => e.to_string(),
    }
}

/// The class of the `OSError` Python raises for this error (PEP 3151: `ConnectionRefusedError` for ECONNREFUSED, …;
/// `timeout` for a socket's time limit passed, as Python 3.9 names `socket.timeout`).
pub fn os_error_kind(e: &std::io::Error) -> &'static str {
    if e.kind() == std::io::ErrorKind::TimedOut && e.raw_os_error().is_none() {
        return "timeout";
    }
    match e.raw_os_error() {
        Some(libc::EAGAIN | libc::EALREADY | libc::EINPROGRESS) => "BlockingIOError",
        Some(libc::ECHILD) => "ChildProcessError",
        Some(libc::EPIPE | libc::ESHUTDOWN) => "BrokenPipeError",
        Some(libc::ECONNABORTED) => "ConnectionAbortedError",
        Some(libc::ECONNREFUSED) => "ConnectionRefusedError",
        Some(libc::ECONNRESET) => "ConnectionResetError",
        Some(libc::EEXIST) => "FileExistsError",
        Some(libc::ENOENT) => "FileNotFoundError",
        Some(libc::EISDIR) => "IsADirectoryError",
        Some(libc::ENOTDIR) => "NotADirectoryError",
        Some(libc::EINTR) => "InterruptedError",
        Some(libc::EACCES | libc::EPERM) => "PermissionError",
        Some(libc::ESRCH) => "ProcessLookupError",
        Some(libc::ETIMEDOUT) => "TimeoutError",
        _ => "OSError",
    }
}

/// The UnicodeDecodeError Python raises for bytes that are not UTF-8.
pub fn decode_error(bytes: &[u8], e: &std::str::Utf8Error) -> anyhow::Error {
    let pos = e.valid_up_to();
    let b = bytes.get(pos).copied().unwrap_or(0);
    let msg = match e.error_len() {
        None if bytes.len() - pos > 1 => format!(
            "'utf-8' codec can't decode bytes in position {pos}-{}: unexpected end of data",
            bytes.len() - 1
        ),
        None => format!(
            "'utf-8' codec can't decode byte 0x{b:02x} in position {pos}: unexpected end of data"
        ),
        Some(_) => {
            let why = if (0x80..0xc2).contains(&b) || b >= 0xf5 {
                "invalid start byte"
            } else {
                "invalid continuation byte"
            };
            format!("'utf-8' codec can't decode byte 0x{b:02x} in position {pos}: {why}")
        }
    };
    raise("UnicodeDecodeError", msg)
}

#[cfg(test)]
mod tests {
    use crate::py::*;

    #[test]
    fn an_os_error_reads_as_python_s() {
        let e = std::io::Error::from_raw_os_error(2);
        assert_eq!(
            os_error(&e, Some("claude")),
            "[Errno 2] No such file or directory: 'claude'"
        );
    }

    #[test]
    fn an_error_s_words_are_python_s() {
        let e = std::io::Error::from_raw_os_error(2);
        assert_eq!(os_error(&e, None), "[Errno 2] No such file or directory");
        assert_eq!(
            str_of(&anyhow::Error::from(std::io::Error::from_raw_os_error(13))),
            "[Errno 13] Permission denied"
        );
        assert_eq!(str_of(&raise("ValueError", "x")), "x");
        assert_eq!(
            none_subscript().to_string(),
            "'NoneType' object is not subscriptable"
        );
    }

    #[test]
    fn bytes_that_are_no_utf8_are_told_of_in_python_s_words() {
        // (each as Python 3.9 says it: b.decode('utf-8'))
        for (b, want) in [
            (
                &b"ab\xffc"[..],
                "'utf-8' codec can't decode byte 0xff in position 2: invalid start byte",
            ),
            (
                b"a\xc3(",
                "'utf-8' codec can't decode byte 0xc3 in position 1: invalid continuation byte",
            ),
            (
                b"a\xe4\xb8",
                "'utf-8' codec can't decode bytes in position 1-2: unexpected end of data",
            ),
            (
                b"a\xe4",
                "'utf-8' codec can't decode byte 0xe4 in position 1: unexpected end of data",
            ),
            (
                b"\x80",
                "'utf-8' codec can't decode byte 0x80 in position 0: invalid start byte",
            ),
        ] {
            let e = std::str::from_utf8(b).unwrap_err();
            let r = decode_error(b, &e);
            assert_eq!(
                r.downcast_ref::<Raised>().unwrap().kind,
                "UnicodeDecodeError"
            );
            assert_eq!(r.to_string(), want, "{b:?}");
        }
    }

    #[test]
    fn an_os_error_is_of_the_class_python_gives_it() {
        let of = |n: i32| os_error_kind(&std::io::Error::from_raw_os_error(n));
        assert_eq!(
            (
                of(libc::ECONNREFUSED),
                of(libc::ECONNRESET),
                of(libc::EPIPE),
                of(libc::EHOSTUNREACH),
                of(libc::ETIMEDOUT)
            ),
            (
                "ConnectionRefusedError",
                "ConnectionResetError",
                "BrokenPipeError",
                "OSError",
                "TimeoutError"
            )
        );
        assert_eq!(
            os_error_kind(&std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                "timed out"
            )),
            "timeout"
        );
    }
}
