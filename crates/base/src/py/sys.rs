//! Who and where the program runs: `getpass.getuser()`, `socket.gethostname()`.

use std::ffi::CStr;

use anyhow::Result;

use super::errors::raise;

/// `getpass.getuser()`: LOGNAME, USER, LNAME or USERNAME, else the login of this process's user.
pub fn getuser() -> Result<String> {
    for name in ["LOGNAME", "USER", "LNAME", "USERNAME"] {
        if let Some(v) = std::env::var_os(name).filter(|v| !v.is_empty()) {
            return Ok(v.to_string_lossy().into_owned());
        }
    }
    // SAFETY: getpwuid_r writes only into the buffers given; the result points into them.
    unsafe {
        let mut pw: libc::passwd = std::mem::zeroed();
        let mut buf = vec![0 as libc::c_char; 16384];
        let mut res: *mut libc::passwd = std::ptr::null_mut();
        let uid = libc::getuid();
        let rc = libc::getpwuid_r(uid, &mut pw, buf.as_mut_ptr(), buf.len(), &mut res);
        if rc != 0 || res.is_null() || pw.pw_name.is_null() {
            return Err(raise(
                "KeyError",
                format!("'getpwuid(): uid not found: {uid}'"),
            ));
        }
        Ok(CStr::from_ptr(pw.pw_name).to_string_lossy().into_owned())
    }
}

/// `socket.gethostname()`.
pub fn gethostname() -> String {
    let mut buf = [0 as libc::c_char; 1024];
    // SAFETY: gethostname writes at most the length given.
    let rc = unsafe { libc::gethostname(buf.as_mut_ptr(), buf.len() - 1) };
    if rc != 0 {
        return String::new();
    }
    // SAFETY: the buffer ends in a NUL (its last byte is never written).
    unsafe { CStr::from_ptr(buf.as_ptr()) }
        .to_string_lossy()
        .into_owned()
}
