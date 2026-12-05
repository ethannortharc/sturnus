//! Bytes as Python reads them: `bytes.strip()`, `bytes.splitlines(keepends=True)`, `binascii.a2b_base64` (what
//! `base64.b64decode` calls) with its tolerance, `bytes.fromhex`.

/// `bytes.strip()` is empty: only ASCII white space.
pub fn blank(b: &[u8]) -> bool {
    b.iter().all(|c| b" \t\n\r\x0b\x0c".contains(c))
}

/// `data.splitlines(keepends=True)` of bytes: at \n, \r\n and \r, each line with its end.
pub fn byte_lines(b: &[u8]) -> Vec<&[u8]> {
    let mut out = Vec::new();
    let (mut start, mut i) = (0, 0);
    while i < b.len() {
        if b[i] == b'\n' || b[i] == b'\r' {
            let end = if b[i] == b'\r' && b.get(i + 1) == Some(&b'\n') {
                i + 2
            } else {
                i + 1
            };
            out.push(&b[start..end]);
            start = end;
            i = end;
        } else {
            i += 1;
        }
    }
    if start < b.len() {
        out.push(&b[start..]);
    }
    out
}

/// `binascii.a2b_base64` as Python 3.9 has it (what `base64.b64decode` calls): characters outside the alphabet
/// passed over, a pad sequence ends the data, too few or one too many characters an error.
pub fn a2b_base64(data: &[u8]) -> Option<Vec<u8>> {
    let val = |c: u8| match c {
        b'A'..=b'Z' => Some(c - b'A'),
        b'a'..=b'z' => Some(c - b'a' + 26),
        b'0'..=b'9' => Some(c - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    };
    let mut out = Vec::with_capacity(data.len() / 4 * 3);
    let (mut quad, mut left, mut pads) = (0u8, 0u8, 0u8);
    for &c in data {
        if c == b'=' {
            if quad >= 2 {
                pads += 1;
                if quad + pads >= 4 {
                    return Some(out);
                }
            }
            continue;
        }
        let Some(v) = val(c) else {
            continue;
        };
        pads = 0;
        match quad {
            0 => {
                quad = 1;
                left = v;
            }
            1 => {
                quad = 2;
                out.push((left << 2) | (v >> 4));
                left = v & 0x0f;
            }
            2 => {
                quad = 3;
                out.push((left << 4) | (v >> 2));
                left = v & 0x03;
            }
            _ => {
                quad = 0;
                out.push((left << 6) | v);
                left = 0;
            }
        }
    }
    (quad == 0).then_some(out)
}

/// `bytes.fromhex(s)`: pairs of hex digits, ASCII white space between them passed over; None where it raises.
pub fn fromhex(s: &str) -> Option<Vec<u8>> {
    let b = s.as_bytes();
    if !s.is_ascii() {
        return None;
    }
    let (mut out, mut i) = (Vec::with_capacity(b.len() / 2), 0);
    let hex = |c: u8| (c as char).to_digit(16).map(|d| d as u8);
    while i < b.len() {
        if b" \t\n\r\x0b\x0c".contains(&b[i]) {
            i += 1;
            continue;
        }
        let top = hex(b[i])?;
        let bot = hex(*b.get(i + 1)?)?;
        out.push((top << 4) | bot);
        i += 2;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use crate::py::*;

    #[test]
    fn base64_with_python_s_tolerance() {
        let d = |s: &[u8]| a2b_base64(s);
        assert_eq!(d(b"AA=="), Some(vec![0]));
        assert_eq!(d(b"AA="), None);
        assert_eq!(d(b"AAA="), Some(vec![0, 0]));
        assert_eq!(d(b"AAAA=="), Some(vec![0, 0, 0]));
        assert_eq!(d(b"AAAAAAA=="), Some(vec![0; 5]));
        assert_eq!(
            (d(b"AAAAA"), d(b"AA"), d(b"AAA"), d(b"A===")),
            (None, None, None, None)
        );
        assert_eq!(d(b"AAAA="), Some(vec![0, 0, 0]));
        assert_eq!(d(b"AAAAAA="), None);
        assert_eq!(d(b"AAAAAA=="), Some(vec![0; 4]));
        assert_eq!(fromhex("0a 1B\n"), Some(vec![0x0a, 0x1b]));
        assert_eq!(
            (fromhex("0a1"), fromhex("0 a"), fromhex("zz")),
            (None, None, None)
        );
    }
}
