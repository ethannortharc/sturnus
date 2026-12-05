//! A release archive read as Python 3.9's `tarfile` reads one (`TarInfo.frombuf`, `fromtarfile`, `_proc_member` and the
//! three ways it goes on from a header, `_apply_pax_info`, `TarFile.next`), and unpacked as `extractall` unpacks it
//! (the Python 3.9 of this machine: no extraction filter). Only what `fetch_release` lets through is unpacked: plain
//! files and folders. (No crate on the list reads tar: this is the reading, kept to the Python's own steps so that
//! the same names and kinds come out of the same bytes.)

use std::io::Read;
use std::os::unix::fs::OpenOptionsExt;

use sturnus_base::py;

use super::{makedirs, os_err, utimens};

const BLOCK: usize = 512;
const REGTYPE: u8 = b'0';
const AREGTYPE: u8 = 0;
const DIRTYPE: u8 = b'5';
const CONTTYPE: u8 = b'7';
const GNUTYPE_LONGNAME: u8 = b'L';
const GNUTYPE_LONGLINK: u8 = b'K';
const GNUTYPE_SPARSE: u8 = b'S';
/// (`SUPPORTED_TYPES`: a member of another type is a plain file to `tarfile`, its data passed over as one's)
const SUPPORTED: &[u8] = b"0\x001256734LKS";

/// A member of the archive, as `getmembers()` gives it.
#[derive(Clone, Debug)]
pub struct Member {
    pub name: String,
    /// Its type, the header's byte (`b'0'` a file, `b'5'` a folder, `b'2'` a link, …).
    pub kind: u8,
    pub mode: i128,
    pub size: i128,
    pub mtime: f64,
    pub linkname: String,
    /// Where its data begins in the archive.
    pub offset_data: usize,
    /// A sparse file of GNU's (`tarfile` takes it for a plain file and puts its pieces together; here it is refused).
    pub sparse: bool,
}

impl Member {
    /// `isreg()`.
    pub fn isreg(&self) -> bool {
        matches!(self.kind, REGTYPE | AREGTYPE | CONTTYPE | GNUTYPE_SPARSE)
    }

    /// `isfile()`: a plain file. (A sparse one is refused here, where `tarfile` would unpack it.)
    pub fn isfile(&self) -> bool {
        self.isreg() && !self.sparse && self.kind != GNUTYPE_SPARSE
    }

    /// `isdir()`.
    pub fn isdir(&self) -> bool {
        self.kind == DIRTYPE
    }
}

/// `tarfile.ReadError(words)`.
fn read_error(words: &str) -> anyhow::Error {
    py::raise("ReadError", words)
}

/// The archive's bytes, ungzipped as `tarfile.open(mode='r:gz')` reads them: what is no gzip is "not a gzip file".
/// (`tarfile` reads only as far as the end of the archive, so what follows the first gzip stream that cannot be read
/// is let go once something has been read.)
pub fn gunzip(data: &[u8]) -> anyhow::Result<Vec<u8>> {
    if !data.starts_with(&[0x1f, 0x8b]) {
        return Err(read_error("not a gzip file"));
    }
    let mut d = flate2::read::MultiGzDecoder::new(data);
    let mut out = Vec::new();
    let mut chunk = vec![0u8; 1 << 16];
    loop {
        match d.read(&mut chunk) {
            Ok(0) => return Ok(out),
            Ok(n) => out.extend_from_slice(&chunk[..n]),
            Err(_) if !out.is_empty() => return Ok(out),
            Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => {
                return Err(py::raise(
                    "EOFError",
                    "Compressed file ended before the end-of-stream marker was reached",
                ));
            }
            Err(_) => return Err(read_error("not a gzip file")),
        }
    }
}

/// What reading a header can end in (`tarfile`'s HeaderError and its kinds).
enum HeaderError {
    Empty,
    Truncated,
    Eof,
    Invalid(&'static str),
    Subsequent,
}

/// `nts`: the text of a field up to its first NUL. (`tarfile` decodes it with `surrogateescape`; a byte that is no
/// UTF-8 is a U+FFFD here.)
fn nts(b: &[u8]) -> String {
    let end = b.iter().position(|&c| c == 0).unwrap_or(b.len());
    String::from_utf8_lossy(&b[..end]).into_owned()
}

/// `int(s, 8)` of an octal field's text (white space taken off already): a sign, `0o`, single underscores between
/// digits; none for what `int` refuses.
fn octal(s: &str) -> Option<i128> {
    let (neg, body) = match s.as_bytes().first() {
        Some(b'-') => (true, &s[1..]),
        Some(b'+') => (false, &s[1..]),
        _ => (false, s),
    };
    let (prefixed, digits) = match body.get(..2) {
        Some("0o" | "0O") => (true, &body[2..]),
        _ => (false, body),
    };
    let digits = if prefixed {
        digits.strip_prefix('_').unwrap_or(digits)
    } else {
        digits
    };
    if digits.is_empty()
        || digits.starts_with('_')
        || digits.ends_with('_')
        || digits.contains("__")
    {
        return None;
    }
    let mut n: i128 = 0;
    for c in digits.chars() {
        if c == '_' {
            continue;
        }
        let d = c.to_digit(8)?;
        n = n.saturating_mul(8).saturating_add(i128::from(d));
    }
    Some(if neg { -n } else { n })
}

/// `nti`: a number field, octal text or GNU's base 256.
fn nti(b: &[u8]) -> Result<i128, HeaderError> {
    if matches!(b.first(), Some(0o200 | 0o377)) {
        let mut n: i128 = 0;
        for &c in &b[1..] {
            n = n.saturating_mul(256).saturating_add(i128::from(c));
        }
        if b[0] == 0o377 {
            let whole = 256i128.saturating_pow(b.len() as u32 - 1);
            n = -(whole - n);
        }
        return Ok(n);
    }
    let end = b.iter().position(|&c| c == 0).unwrap_or(b.len());
    let text = std::str::from_utf8(&b[..end])
        .ok()
        .filter(|t| t.is_ascii())
        .ok_or(HeaderError::Invalid("invalid header"))?;
    let t = py::strip(text);
    if t.is_empty() {
        return Ok(0);
    }
    octal(t).ok_or(HeaderError::Invalid("invalid header"))
}

/// `calc_chksums`: the header's sum with its own field taken as spaces, of its bytes unsigned and signed.
fn chksums(b: &[u8]) -> (i128, i128) {
    let bytes = b[..148].iter().chain(&b[156..512]);
    let unsigned: i128 = 256 + bytes.clone().map(|&c| i128::from(c)).sum::<i128>();
    let signed: i128 = 256 + bytes.map(|&c| i128::from(c as i8)).sum::<i128>();
    (unsigned, signed)
}

/// `_block`: a count of bytes up to whole blocks.
fn block(count: i128) -> usize {
    let count = count.max(0) as usize;
    count.div_ceil(BLOCK).saturating_mul(BLOCK)
}

/// A header read (`frombuf`): the member it names, and (for GNU's old sparse format) whether more blocks of its
/// pieces follow.
fn frombuf(b: &[u8]) -> Result<(Member, Option<(bool, i128)>), HeaderError> {
    if b.is_empty() {
        return Err(HeaderError::Empty);
    }
    if b.len() != BLOCK {
        return Err(HeaderError::Truncated);
    }
    if b.iter().all(|&c| c == 0) {
        return Err(HeaderError::Eof);
    }
    let chksum = nti(&b[148..156])?;
    let (u, s) = chksums(b);
    if chksum != u && chksum != s {
        return Err(HeaderError::Invalid("bad checksum"));
    }
    let mut m = Member {
        name: nts(&b[0..100]),
        mode: nti(&b[100..108])?,
        size: 0,
        mtime: 0.0,
        linkname: String::new(),
        kind: b[156],
        offset_data: 0,
        sparse: false,
    };
    nti(&b[108..116])?;
    nti(&b[116..124])?;
    m.size = nti(&b[124..136])?;
    m.mtime = nti(&b[136..148])? as f64;
    m.linkname = nts(&b[157..257]);
    nti(&b[329..337])?;
    nti(&b[337..345])?;
    let prefix = nts(&b[345..500]);
    // (the old V7 format writes a folder as a plain file whose name ends in a slash)
    if m.kind == AREGTYPE && m.name.ends_with('/') {
        m.kind = DIRTYPE;
    }
    let mut sparse = None;
    if m.kind == GNUTYPE_SPARSE {
        for i in 0..4 {
            let at = 386 + i * 24;
            nti(&b[at..at + 12])?;
            nti(&b[at + 12..at + 24])?;
        }
        sparse = Some((b[482] != 0, nti(&b[483..495])?));
    }
    if m.isdir() {
        m.name = m.name.trim_end_matches('/').to_string();
    }
    if !prefix.is_empty() && ![GNUTYPE_LONGNAME, GNUTYPE_LONGLINK, GNUTYPE_SPARSE].contains(&m.kind)
    {
        m.name = format!("{prefix}/{}", m.name);
    }
    Ok((m, sparse))
}

/// The archive being read: its bytes, where its file is (`fileobj.tell()`), where the next header begins
/// (`tarfile.offset`), and the global pax headers.
struct Reader<'a> {
    buf: &'a [u8],
    tell: usize,
    offset: usize,
    global: Vec<(String, String)>,
}

/// `pax_headers[keyword] = value` in a dict: a keyword given again keeps its place.
fn put_pax(headers: &mut Vec<(String, String)>, k: String, v: String) {
    match headers.iter_mut().find(|(have, _)| *have == k) {
        Some(had) => had.1 = v,
        None => headers.push((k, v)),
    }
}

fn pax_get<'h>(headers: &'h [(String, String)], k: &str) -> Option<&'h str> {
    headers
        .iter()
        .find(|(have, _)| have == k)
        .map(|(_, v)| v.as_str())
}

/// `_apply_pax_info`: what pax headers say of a member laid over its header's.
fn apply_pax(m: &mut Member, headers: &[(String, String)]) {
    let int = |v: &str| py::int_str(v).map(i128::from).unwrap_or(0);
    for (k, v) in headers {
        match k.as_str() {
            "GNU.sparse.name" => m.name = v.clone(),
            "GNU.sparse.size" | "GNU.sparse.realsize" => {
                m.size = int(v);
                m.sparse = true;
            }
            "path" => m.name = v.trim_end_matches('/').to_string(),
            "linkpath" => m.linkname = v.clone(),
            "size" => m.size = int(v),
            "mtime" => m.mtime = py::float_of(v).unwrap_or(0.0),
            _ => {}
        }
    }
}

impl<'a> Reader<'a> {
    fn read(&mut self, n: usize) -> &'a [u8] {
        let from = self.tell.min(self.buf.len());
        let to = self.tell.saturating_add(n).min(self.buf.len());
        self.tell = to;
        &self.buf[from..to]
    }

    /// `fromtarfile`: the next member, from the header where the file is.
    fn fromtarfile(&mut self) -> Result<Member, HeaderError> {
        let b = self.read(BLOCK);
        let (m, sparse) = frombuf(b)?;
        match m.kind {
            GNUTYPE_LONGNAME | GNUTYPE_LONGLINK => self.gnulong(m),
            GNUTYPE_SPARSE => {
                let (extended, origsize) = sparse.unwrap_or((false, 0));
                self.sparse(m, extended, origsize)
            }
            b'x' | b'g' | b'X' => self.pax(m),
            _ => Ok(self.builtin(m)),
        }
    }

    /// `_proc_builtin`: its data passed over (a file's, or one of a type `tarfile` does not know), the global pax
    /// headers laid over it.
    fn builtin(&mut self, mut m: Member) -> Member {
        m.offset_data = self.tell;
        let mut offset = m.offset_data;
        if m.isreg() || !SUPPORTED.contains(&m.kind) {
            offset += block(m.size);
        }
        self.offset = offset;
        let global = self.global.clone();
        apply_pax(&mut m, &global);
        m
    }

    /// `_proc_gnulong`: a long name (or link) in the blocks after the header, for the member after them.
    fn gnulong(&mut self, m: Member) -> Result<Member, HeaderError> {
        let long = nts(self.read(block(m.size)));
        let mut next = self.fromtarfile().map_err(|_| HeaderError::Subsequent)?;
        if m.kind == GNUTYPE_LONGNAME {
            next.name = long;
        } else {
            next.linkname = long;
        }
        Ok(next)
    }

    /// `_proc_sparse`: GNU's old sparse format, its further blocks of pieces passed over; its size the whole file's.
    fn sparse(
        &mut self,
        mut m: Member,
        mut extended: bool,
        origsize: i128,
    ) -> Result<Member, HeaderError> {
        while extended {
            let b = self.read(BLOCK);
            for i in 0..21 {
                let at = i * 24;
                if b.len() < at + 24 {
                    break;
                }
                nti(&b[at..at + 12])?;
                nti(&b[at + 12..at + 24])?;
            }
            extended = b.get(504).is_some_and(|&c| c != 0);
        }
        m.sparse = true;
        m.offset_data = self.tell;
        self.offset = m.offset_data + block(m.size);
        m.size = origsize;
        Ok(m)
    }

    /// `_proc_pax`: a pax header (records `"%d %s=%s\n"`) for the member after it, or (global) for all after it.
    fn pax(&mut self, m: Member) -> Result<Member, HeaderError> {
        let b = self.read(block(m.size));
        let invalid = HeaderError::Invalid("invalid header");
        let mut headers = self.global.clone();
        let mut pos = 0usize;
        while pos < b.len() && b[pos] != 0 {
            let digits = b[pos..]
                .iter()
                .take(21)
                .take_while(|c| c.is_ascii_digit())
                .count();
            if digits == 0 || digits > 20 || b.get(pos + digits) != Some(&b' ') {
                return Err(invalid);
            }
            let length: usize = std::str::from_utf8(&b[pos..pos + digits])
                .ok()
                .and_then(|d| d.parse().ok())
                .ok_or(HeaderError::Invalid("invalid header"))?;
            if length < 5 || pos.saturating_add(length) > b.len() {
                return Err(invalid);
            }
            let end = pos + length - 1;
            let start = pos + digits + 1;
            let kv = if start <= end {
                &b[start..end]
            } else {
                &[][..]
            };
            let eq = kv.iter().position(|&c| c == b'=');
            let (k, v) = match eq {
                Some(i) => (&kv[..i], &kv[i + 1..]),
                None => (kv, &[][..]),
            };
            if k.is_empty() || eq.is_none() || b[end] != b'\n' {
                return Err(invalid);
            }
            put_pax(
                &mut headers,
                String::from_utf8_lossy(k).into_owned(),
                String::from_utf8_lossy(v).into_owned(),
            );
            pos += length;
        }
        if m.kind == b'g' {
            self.global = headers.clone();
        }
        let mut next = self.fromtarfile().map_err(|_| HeaderError::Subsequent)?;
        let gnu_sparse = pax_get(&headers, "GNU.sparse.map").is_some()
            || pax_get(&headers, "GNU.sparse.size").is_some()
            || (pax_get(&headers, "GNU.sparse.major") == Some("1")
                && pax_get(&headers, "GNU.sparse.minor") == Some("0"));
        if gnu_sparse {
            next.sparse = true;
        }
        if m.kind == b'x' || m.kind == b'X' {
            apply_pax(&mut next, &headers);
            if pax_get(&headers, "size").is_some() {
                let mut offset = next.offset_data;
                if next.isreg() || !SUPPORTED.contains(&next.kind) {
                    offset += block(next.size);
                }
                self.offset = offset;
            }
        }
        Ok(next)
    }
}

/// The members of an archive (`getmembers()`), in their order. What cannot be read at the start is a ReadError, as
/// `tarfile` raises it; a header that cannot be read further on ends the list, as it does there.
pub fn members(buf: &[u8]) -> anyhow::Result<Vec<Member>> {
    let mut r = Reader {
        buf,
        tell: 0,
        offset: 0,
        global: Vec::new(),
    };
    let mut out = Vec::new();
    loop {
        // (on past the data of the member before)
        if r.offset != r.tell {
            // (`seek(offset - 1)` and a byte read there: none past the end)
            if r.offset > buf.len() {
                return Err(read_error("unexpected end of data"));
            }
            r.tell = r.offset;
        }
        let at = r.offset;
        match r.fromtarfile() {
            Ok(m) => out.push(m),
            Err(HeaderError::Eof) => break,
            Err(HeaderError::Invalid(words)) if at == 0 => return Err(read_error(words)),
            Err(HeaderError::Empty) if at == 0 => return Err(read_error("empty file")),
            Err(HeaderError::Truncated) if at == 0 => return Err(read_error("truncated header")),
            Err(HeaderError::Subsequent) => {
                return Err(read_error("missing or bad subsequent header"));
            }
            Err(_) => break,
        }
    }
    Ok(out)
}

/// The time of a file or folder set to a member's (`os.utime(p, (mtime, mtime))`).
fn utime(p: &str, mtime: f64) -> std::io::Result<()> {
    let secs = mtime.floor();
    let t = libc::timespec {
        tv_sec: secs as _,
        tv_nsec: ((mtime - secs) * 1e9) as _,
    };
    utimens(p, &[t, t])
}

fn chmod(p: &str, mode: i128) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(p, std::fs::Permissions::from_mode((mode & 0o7777) as u32))
}

/// What `tarfile`'s `data` filter makes of a file's mode: no high bits and nothing for the group or for others to
/// write, nothing to run where its owner may not run it, and its owner may read and write it.
pub fn data_mode(mode: i128) -> u32 {
    let mut mode = (mode & 0o755) as u32;
    if mode & 0o100 == 0 {
        mode &= !0o111;
    }
    mode | 0o600
}

/// `extractall(dest, filter='data')` of the members given (plain files and folders only: `fetch_release` refused
/// the rest). `fetch_release` asks for that filter wherever the Python has one (3.9.17 and every later line), and
/// it is what is done here on every machine: a folder is made as this account makes folders, whatever mode the
/// archive gives it; a file is written with its mode as the filter leaves it (`data_mode`) and its time; the
/// folders' times are set at the end, deepest first. (A Python before the filter, Apple's 3.9.6 among them, gives
/// folders and files the archive's modes as they are: an archive could leave a file there that anyone may write.)
/// A mode or time that cannot be set is let go, as `tarfile` lets it go.
pub fn unpack(buf: &[u8], all: &[Member], dest: &str) -> anyhow::Result<()> {
    let mut dirs: Vec<&Member> = Vec::new();
    for m in all {
        let target = py::pjoin(dest, &m.name);
        let target = target.trim_end_matches('/');
        let upper = py::dirname(target);
        if !upper.is_empty() && !py::exists(&upper) {
            makedirs(&upper)?;
        }
        if m.isdir() {
            dirs.push(m);
            match std::fs::create_dir(target) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(os_err(e, target)),
            }
        } else if m.isfile() {
            let size = m.size.max(0) as usize;
            let data = buf
                .get(m.offset_data..m.offset_data.saturating_add(size))
                .ok_or_else(|| read_error("unexpected end of data"))?;
            std::fs::OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .mode(0o666)
                .open(target)
                .and_then(|mut f| std::io::Write::write_all(&mut f, data))
                .map_err(|e| os_err(e, target))?;
            let _ = chmod(target, data_mode(m.mode) as i128);
            let _ = utime(target, m.mtime);
        }
    }
    dirs.sort_by(|a, b| a.name.cmp(&b.name));
    for d in dirs.iter().rev() {
        let p = py::pjoin(dest, &d.name);
        let _ = utime(&p, d.mtime);
    }
    Ok(())
}
