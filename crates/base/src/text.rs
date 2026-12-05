//! Text counted and cut as Python counts and cuts it: by code points, not bytes.

/// `len(s)` of a Python string.
pub fn py_len(s: &str) -> usize {
    s.chars().count()
}

/// `s[a:b]` of a Python string, for `0 <= a <= b` (ends past the string's are its end).
pub fn py_slice(s: &str, a: usize, b: usize) -> &str {
    let mut idx = s
        .char_indices()
        .map(|(i, _)| i)
        .chain(std::iter::once(s.len()));
    let start = idx.clone().nth(a).unwrap_or(s.len());
    let end = idx.nth(b.max(a)).unwrap_or(s.len());
    &s[start..end]
}

/// The Python's `clip(s, n)`: white space run together into single spaces, and no more than `n` characters, the last
/// of them `…` when something was cut.
pub fn clip(s: &str, n: usize) -> String {
    // (white space as Python's `str.split()` takes it: the separators 0x1c to 0x1f too, which Rust's
    // `split_whitespace` does not)
    let s = s
        .split(crate::py::isspace)
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let len = py_len(&s);
    if len <= n {
        s
    } else {
        // (s[:n - 1]: with n 0, all but the last character)
        format!("{}…", py_slice(&s, 0, if n == 0 { len - 1 } else { n - 1 }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_cut_by_characters() {
        assert_eq!(py_len("一壶 a"), 4);
        assert_eq!(py_slice("一二三四", 1, 3), "二三");
        assert_eq!(py_slice("ab", 1, 9), "b");
        assert_eq!(py_slice("ab", 5, 9), "");
        assert_eq!(clip("  一  二\n三  ", 10), "一 二 三");
        assert_eq!(clip("一二三四五", 4), "一二三…");
        assert_eq!(clip("abc", 3), "abc");
        assert_eq!(clip("", 3), "");
        assert_eq!(clip("a\u{1c}b\u{1f}\u{85}c\u{a0}d", 9), "a b c d");
        assert_eq!(
            (clip("abc", 0), clip("abc", 1), clip("", 0)),
            ("ab…".into(), "…".into(), "".into())
        );
    }
}
