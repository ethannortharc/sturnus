//! What the methods of `str` do: white space as `str.isspace()` knows it (and `\s` in a pattern), `strip()`,
//! `split()`, lines as `str.splitlines()` cuts them, a string's head and tail by characters, `lower()`, `casefold()`
//! and NFKC, the digits `str.isdecimal()`, `str.isdigit()` and `int()` take (Unicode 13.0, as Python 3.9 has them),
//! `str.islower()`, `int()` and `float()` of a word, `str.format` for named fields.

use anyhow::Result;
use unicode_normalization::UnicodeNormalization;

use super::errors::raise;
use super::fold::FOLD;
use super::repr::repr_str;
use super::titles::{CASED, TITLE_FULL};

// ---------- white space and lines ----------

/// `c.isspace()`: Unicode's white space, and the four separators 0x1c-0x1f Python counts as space too.
pub fn isspace(c: char) -> bool {
    c.is_whitespace() || ('\x1c'..='\x1f').contains(&c)
}

/// Python's `\s` inside a character class (`[{S}]`): Unicode's white space and, as Python has it, 0x1c-0x1f.
pub const S: &str = r"\s\x1c-\x1f";
/// Python's `\w` inside a character class: the letters and numbers of every script, and `_`.
pub const W: &str = r"\p{L}\p{N}_";

/// `s.strip()`.
pub fn strip(s: &str) -> &str {
    s.trim_matches(isspace)
}

/// `s.lstrip()`.
pub fn lstrip(s: &str) -> &str {
    s.trim_start_matches(isspace)
}

/// `s.rstrip()`.
pub fn rstrip(s: &str) -> &str {
    s.trim_end_matches(isspace)
}

/// `s.split()`: the words between runs of white space.
pub fn split(s: &str) -> Vec<&str> {
    s.split(isspace).filter(|w| !w.is_empty()).collect()
}

/// `' '.join(s.split())`: white space run together into single spaces, none at the ends.
pub fn squash(s: &str) -> String {
    split(s).join(" ")
}

/// `s.splitlines()`: lines end at \n, \r, \r\n, \v, \f, \x1c-\x1e, \x85, U+2028 and U+2029, the ends left out; a last
/// line break makes no empty line after it.
pub fn splitlines(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut it = s.char_indices().peekable();
    while let Some((i, c)) = it.next() {
        if matches!(
            c,
            '\n' | '\r'
                | '\x0b'
                | '\x0c'
                | '\x1c'
                | '\x1d'
                | '\x1e'
                | '\u{85}'
                | '\u{2028}'
                | '\u{2029}'
        ) {
            out.push(&s[start..i]);
            let mut end = i + c.len_utf8();
            if c == '\r' && it.peek().is_some_and(|(_, n)| *n == '\n') {
                it.next();
                end += 1;
            }
            start = end;
        }
    }
    if start < s.len() {
        out.push(&s[start..]);
    }
    out
}

/// `s[:n]`, by characters.
pub fn head(s: &str, n: usize) -> &str {
    crate::py_slice(s, 0, n)
}

/// `s[-n:]`, by characters (all of it when N is larger).
pub fn tail(s: &str, n: usize) -> &str {
    let len = crate::py_len(s);
    crate::py_slice(s, len.saturating_sub(n), len)
}

// ---------- case ----------

/// `s.lower()`.
pub fn lower(s: &str) -> String {
    s.to_lowercase()
}

/// `s.casefold()`: the full case folding where it is not the lowercase (the table `fold` holds those), else the
/// lowercase.
pub fn casefold(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match FOLD.binary_search_by(|(k, _)| k.cmp(&c)) {
            Ok(i) => out.push_str(FOLD[i].1),
            Err(_) => out.extend(c.to_lowercase()),
        }
    }
    out
}

/// `unicodedata.normalize('NFKC', s)`.
pub fn nfkc(s: &str) -> String {
    s.nfkc().collect()
}

/// `s.islower()`: a lowercase letter in it, and no capital (nor titlecase) one.
pub fn islower(s: &str) -> bool {
    let mut cased = false;
    for c in s.chars() {
        if c.is_uppercase() || within(&TITLE, c).is_some() {
            return false;
        }
        cased |= c.is_lowercase();
    }
    cased
}

/// Whether a character is cased (`_PyUnicode_IsCased`: a capital, small or titlecase letter, as Unicode 13.0 has them).
pub fn cased(c: char) -> bool {
    let c = c as u32;
    let i = CASED.partition_point(|&x| x <= c);
    // (an odd count of bounds at or below it: it is within a run)
    i % 2 == 1 || (i > 0 && CASED[i - 1] == c)
}

/// What a word that begins with C begins with under `title()` and `capitalize()`: its full titlecase ('ß' "Ss", 'ǆ'
/// "ǅ", a Georgian letter itself).
fn title_of(c: char) -> String {
    match TITLE_FULL.binary_search_by(|(k, _)| k.cmp(&c)) {
        Ok(i) => TITLE_FULL[i].1.to_string(),
        Err(_) => c.to_string(),
    }
}

/// The character of S at byte I lowercased as `str.lower()` lowercases it there: a capital sigma ends a word as 'ς'.
fn lower_at(s: &str, i: usize, c: char) -> String {
    if c != '\u{3a3}' {
        return c.to_lowercase().collect();
    }
    // (whether it ends a word is read from the whole string, as Python reads it: where its lowercase stands in the
    // lowercase of all of it, the text before it lowercased alone being as long)
    let at = s[..i].to_lowercase().len();
    let whole = s.to_lowercase();
    whole[at..]
        .chars()
        .next()
        .map_or_else(|| "\u{3c3}".into(), String::from)
}

/// `s.title()`: each word's first letter in titlecase, the letters after a cased one lowercased.
pub fn title(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut after_cased = false;
    for (i, c) in s.char_indices() {
        out.push_str(&if after_cased {
            lower_at(s, i, c)
        } else {
            title_of(c)
        });
        after_cased = cased(c);
    }
    out
}

/// `s.capitalize()`: the first character in titlecase, the rest lowercased.
pub fn capitalize(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for (i, c) in s.char_indices() {
        out.push_str(&if i == 0 {
            title_of(c)
        } else {
            lower_at(s, i, c)
        });
    }
    out
}

// ---------- digits, as Python 3.9 (Unicode 13.0) takes them ----------

/// The decimal digits (`str.isdecimal`, `\d`, what `int()` reads): the ten of each script are in a row, 0 first.
const DECIMAL: [(u32, u32); 61] = [
    (0x30, 0x39),
    (0x660, 0x669),
    (0x6F0, 0x6F9),
    (0x7C0, 0x7C9),
    (0x966, 0x96F),
    (0x9E6, 0x9EF),
    (0xA66, 0xA6F),
    (0xAE6, 0xAEF),
    (0xB66, 0xB6F),
    (0xBE6, 0xBEF),
    (0xC66, 0xC6F),
    (0xCE6, 0xCEF),
    (0xD66, 0xD6F),
    (0xDE6, 0xDEF),
    (0xE50, 0xE59),
    (0xED0, 0xED9),
    (0xF20, 0xF29),
    (0x1040, 0x1049),
    (0x1090, 0x1099),
    (0x17E0, 0x17E9),
    (0x1810, 0x1819),
    (0x1946, 0x194F),
    (0x19D0, 0x19D9),
    (0x1A80, 0x1A89),
    (0x1A90, 0x1A99),
    (0x1B50, 0x1B59),
    (0x1BB0, 0x1BB9),
    (0x1C40, 0x1C49),
    (0x1C50, 0x1C59),
    (0xA620, 0xA629),
    (0xA8D0, 0xA8D9),
    (0xA900, 0xA909),
    (0xA9D0, 0xA9D9),
    (0xA9F0, 0xA9F9),
    (0xAA50, 0xAA59),
    (0xABF0, 0xABF9),
    (0xFF10, 0xFF19),
    (0x104A0, 0x104A9),
    (0x10D30, 0x10D39),
    (0x11066, 0x1106F),
    (0x110F0, 0x110F9),
    (0x11136, 0x1113F),
    (0x111D0, 0x111D9),
    (0x112F0, 0x112F9),
    (0x11450, 0x11459),
    (0x114D0, 0x114D9),
    (0x11650, 0x11659),
    (0x116C0, 0x116C9),
    (0x11730, 0x11739),
    (0x118E0, 0x118E9),
    (0x11950, 0x11959),
    (0x11C50, 0x11C59),
    (0x11D50, 0x11D59),
    (0x11DA0, 0x11DA9),
    (0x16A60, 0x16A69),
    (0x16B50, 0x16B59),
    (0x1D7CE, 0x1D7FF),
    (0x1E140, 0x1E149),
    (0x1E2F0, 0x1E2F9),
    (0x1E950, 0x1E959),
    (0x1FBF0, 0x1FBF9),
];

/// What `str.isdigit` takes besides the decimal digits: superscripts, circled digits and the like (`int()` reads none).
const DIGIT_ONLY: [(u32, u32); 20] = [
    (178, 179),
    (185, 185),
    (4969, 4977),
    (6618, 6618),
    (8304, 8304),
    (8308, 8313),
    (8320, 8329),
    (9312, 9320),
    (9332, 9340),
    (9352, 9360),
    (9450, 9450),
    (9461, 9469),
    (9471, 9471),
    (10102, 10110),
    (10112, 10120),
    (10122, 10130),
    (68160, 68163),
    (69216, 69224),
    (69714, 69722),
    (127232, 127242),
];

/// The titlecase letters (category Lt): `str.islower` counts them as capitals.
const TITLE: [(u32, u32); 10] = [
    (453, 453),
    (456, 456),
    (459, 459),
    (498, 498),
    (8072, 8079),
    (8088, 8095),
    (8104, 8111),
    (8124, 8124),
    (8140, 8140),
    (8188, 8188),
];

fn within(table: &[(u32, u32)], c: char) -> Option<u32> {
    let c = c as u32;
    table
        .iter()
        .find(|(a, b)| (*a..=*b).contains(&c))
        .map(|(a, _)| c - a)
}

/// The value of one decimal digit, of any script; None for what is none.
pub fn decimal(c: char) -> Option<u32> {
    if c.is_ascii_digit() {
        return Some(c as u32 - '0' as u32);
    }
    within(&DECIMAL, c).map(|i| i % 10)
}

/// `str.isdecimal()` of one character (`\d` in a pattern).
pub fn isdecimal(c: char) -> bool {
    decimal(c).is_some()
}

/// `s.isdigit()`: something, and only digits.
pub fn isdigit(s: &str) -> bool {
    !s.is_empty()
        && s.chars()
            .all(|c| isdecimal(c) || within(&DIGIT_ONLY, c).is_some())
}

/// The number decimal digits of any script make (what a pattern let through), as `int()` reads them.
pub fn digits(s: &str) -> i64 {
    s.chars().fold(0i64, |n, c| {
        n.saturating_mul(10)
            .saturating_add(i64::from(decimal(c).unwrap_or(0)))
    })
}

/// `int(s)` of a string, base 10: white space around it, a sign, decimal digits of any script with single underscores
/// between them. What it refuses raises ValueError as Python's does. (A number past i64 is held at its end: Python's
/// has none.)
pub fn int_str(s: &str) -> Result<i64> {
    let bad = || {
        raise(
            "ValueError",
            format!("invalid literal for int() with base 10: {}", repr_str(s)),
        )
    };
    // (the white space int() passes over is Unicode's: of the ASCII separators 0x1c-0x1f, which str.strip() takes
    // too, it takes none)
    let t = s.trim_matches(char::is_whitespace);
    let (neg, body) = match t.chars().next() {
        Some('-') => (true, &t[1..]),
        Some('+') => (false, &t[1..]),
        _ => (false, t),
    };
    if body.is_empty() || body.starts_with('_') || body.ends_with('_') || body.contains("__") {
        return Err(bad());
    }
    let mut n: i128 = 0;
    for c in body.chars() {
        if c == '_' {
            continue;
        }
        let d = decimal(c).ok_or_else(bad)?;
        n = (n * 10 + i128::from(d)).min(i128::from(i64::MAX) + 1);
    }
    let n = if neg { -n } else { n };
    Ok(n.clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64)
}

/// `int(s)` of a string, or None where Python raises ValueError.
pub fn py_int(s: &str) -> Option<i64> {
    int_str(s).ok()
}

/// `float(word)`.
pub fn float_of(s: &str) -> Option<f64> {
    let s = strip(s);
    if s.is_empty() {
        return None;
    }
    if let Ok(f) = s.parse::<f64>() {
        return Some(f);
    }
    // (underscores between digits, as Python takes them)
    if s.contains('_') && !s.contains("__") {
        let ok = s.char_indices().all(|(i, c)| {
            c != '_' || {
                let b = s.as_bytes();
                i > 0 && i + 1 < b.len() && b[i - 1].is_ascii_digit() && b[i + 1].is_ascii_digit()
            }
        });
        if ok {
            return s.replace('_', "").parse().ok();
        }
    }
    None
}

// ---------- str.format, for the named fields a template has ----------

/// `t.format(**args)`: `{name}` is the value given for it, `{{` and `}}` are braces. (A field given no value is left
/// as it is, where Python raises KeyError: the templates are the program's own.)
pub fn format(t: &str, args: &[(&str, &str)]) -> String {
    let mut out = String::with_capacity(t.len());
    let mut rest = t;
    while let Some(i) = rest.find(['{', '}']) {
        out.push_str(&rest[..i]);
        let tail = &rest[i..];
        if tail.starts_with("{{") || tail.starts_with("}}") {
            out.push_str(&tail[..1]);
            rest = &tail[2..];
        } else if let Some(stop) = tail.strip_prefix('{').and_then(|t| t.find('}')) {
            let name = &tail[1..1 + stop];
            match args.iter().find(|(k, _)| *k == name) {
                Some((_, v)) => out.push_str(v),
                None => out.push_str(&tail[..stop + 2]),
            }
            rest = &tail[stop + 2..];
        } else {
            out.push_str(&tail[..1]);
            rest = &tail[1..];
        }
    }
    out.push_str(rest);
    out
}

/// `f'{n:,}'` of an int: its digits in threes, a comma between.
pub fn commas(n: i64) -> String {
    let digits = n.unsigned_abs().to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3 + 1);
    if n < 0 {
        out.push('-');
    }
    for (i, d) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(d);
    }
    out
}

#[cfg(test)]
mod tests {
    use crate::py::*;
    use serde_json::json;

    /// `type(e).__name__` of what was raised.
    fn name_of(e: &anyhow::Error) -> String {
        e.downcast_ref::<Raised>().expect("raised").kind.clone()
    }

    #[test]
    fn lines_and_space_as_python_cuts_them() {
        assert_eq!(
            splitlines("a\nb\r\nc\rd\u{2028}e\x0bf\n"),
            ["a", "b", "c", "d", "e", "f"]
        );
        assert_eq!(splitlines(""), Vec::<&str>::new());
        assert_eq!(splitlines("\n"), [""]);
        assert_eq!(strip("\x1c a \u{3000}"), "a");
        assert_eq!(squash(" a \n b\x1f c "), "a b c");
        let mut r = std::io::Cursor::new(b"abcdef\ngh".to_vec());
        assert_eq!(readline(&mut r, 4).unwrap(), b"abcd");
        assert_eq!(readline(&mut r, 4).unwrap(), b"ef\n");
        assert_eq!(readline(&mut r, 4).unwrap(), b"gh");
        assert_eq!(readline(&mut r, 4).unwrap(), b"");
    }

    #[test]
    fn white_space_and_lines_are_python_s() {
        assert_eq!(split(" a\x1cb\u{3000}c\t"), ["a", "b", "c"]);
        assert_eq!(squash("  一  二\n三 "), "一 二 三");
        assert_eq!(strip("\x1f x \u{85}"), "x");
        assert_eq!(
            splitlines("a\r\nb\rc\n\nd\x0be\u{2028}f\n"),
            ["a", "b", "c", "", "d", "e", "f"]
        );
        assert_eq!(splitlines(""), Vec::<&str>::new());
        assert_eq!(splitlines("x"), ["x"]);
        assert_eq!(tail("abcdef", 3), "def");
        assert_eq!(tail("ab", 6), "ab");
        assert_eq!(head("一二三", 2), "一二");
    }

    #[test]
    fn int_reads_what_python_reads_and_refuses_what_it_refuses() {
        assert_eq!(int_str(" 12 ").unwrap(), 12);
        assert_eq!(int_str("-1_000").unwrap(), -1000);
        assert_eq!(int_str("١٢").unwrap(), 12);
        assert_eq!(int_str("𝟗").unwrap(), 9);
        for bad in ["", "x", "1.0", "_1", "1__0", "1_", "+"] {
            let e = int_str(bad).unwrap_err();
            assert_eq!(name_of(&e), "ValueError", "{bad}");
        }
        assert_eq!(
            str_of(&int_str("x").unwrap_err()),
            "invalid literal for int() with base 10: 'x'"
        );
        assert_eq!(int_or(None, 12).unwrap(), 12);
        assert_eq!(int_or(Some(&json!(0)), 12).unwrap(), 12);
        assert_eq!(int_or(Some(&json!(false)), 12).unwrap(), 12);
        assert_eq!(int_or(Some(&json!(true)), 12).unwrap(), 1);
        assert_eq!(int_or(Some(&json!(5.9)), 12).unwrap(), 5);
        assert_eq!(int_or(Some(&json!("7")), 12).unwrap(), 7);
        assert_eq!(
            name_of(&int_or(Some(&json!([1])), 12).unwrap_err()),
            "TypeError"
        );
    }

    #[test]
    fn digits_of_other_scripts_are_read_and_superscripts_are_not() {
        assert_eq!(py_int(" ٢٠٢٦ "), Some(2026));
        assert_eq!(py_int("１_0"), Some(10));
        assert_eq!(py_int("-07"), Some(-7));
        assert_eq!(py_int("²"), None);
        assert_eq!(py_int("1__0"), None);
        assert!(isdigit("²3") && !isdigit("") && !isdigit("1.0"));
        assert!(islower("abc1") && !islower("Abc") && !islower("123") && !islower("ǅx"));
    }

    #[test]
    fn a_number_is_written_in_threes_as_f_n_comma_writes_it() {
        // (each as Python 3.9 writes f'{n:,}')
        let cases = [
            (0, "0"),
            (7, "7"),
            (999, "999"),
            (1000, "1,000"),
            (20000, "20,000"),
            (123456, "123,456"),
            (1234567, "1,234,567"),
            (-1234, "-1,234"),
            (-999, "-999"),
            (i64::MIN, "-9,223,372,036,854,775,808"),
        ];
        for (n, want) in cases {
            assert_eq!(commas(n), want, "{n}");
        }
    }

    #[test]
    fn a_template_is_filled_as_str_format_fills_it() {
        assert_eq!(
            format("{{\"a\": {x}}} {y}{z}", &[("x", "1"), ("y", "{b}")]),
            "{\"a\": 1} {b}{z}"
        );
    }

    #[test]
    fn lines_are_split_where_python_splits_them() {
        assert_eq!(
            splitlines("a\x1cb\x0bc\u{85}d\r\ne\rf"),
            ["a", "b", "c", "d", "e", "f"]
        );
        assert_eq!(splitlines("abc\n"), ["abc"]);
        assert_eq!(splitlines("\n"), [""]);
        assert!(splitlines("").is_empty());
        // (and as the add-ons' port had it)
        assert_eq!(
            splitlines("a\x1cb\x0bc\u{85}d\r\ne\rf"),
            ["a", "b", "c", "d", "e", "f"]
        );
        assert_eq!(splitlines("abc\n"), ["abc"]);
    }

    #[test]
    fn text_is_cut_and_folded_as_python_does_it() {
        assert_eq!(
            splitlines("a\r\nb\rc\x1cd\u{2028}e\n"),
            vec!["a", "b", "c", "d", "e"]
        );
        assert_eq!(splitlines(""), Vec::<&str>::new());
        assert_eq!(
            byte_lines(b"a\r\nb\rc\nd"),
            vec![&b"a\r\n"[..], b"b\r", b"c\n", b"d"]
        );
        assert_eq!(
            casefold("Straße ＦlexProxy ΣΑΣ ﬁ"),
            "strasse ｆlexproxy σασ fi"
        );
        assert_eq!(nfkc("ＦlexProxy"), "FlexProxy");
        assert_eq!(
            format("{{\"a\": {x}}} {y} {z}", &[("x", "1"), ("y", "{q}")]),
            "{\"a\": 1} {q} {z}"
        );
        assert_eq!(relpath("/h/a/.b/c", "/h"), "a/.b/c");
        assert_eq!(
            (
                dirname("/a/b/"),
                dirname("/a"),
                dirname("a"),
                basename("/a/b")
            ),
            ("/a/b".into(), "/".into(), "".into(), "b".into())
        );
    }

    #[test]
    fn white_space_is_what_python_takes_for_it_on_every_code_point() {
        // (the code points of which str.isspace() is true in Python 3.9)
        let python: Vec<u32> = [9, 10, 11, 12, 13, 28, 29, 30, 31, 32, 133, 160, 5760]
            .into_iter()
            .chain(8192..=8202)
            .chain([8232, 8233, 8239, 8287, 12288])
            .collect();
        let ours: Vec<u32> = (0..=0x10FFFFu32)
            .filter_map(char::from_u32)
            .filter(|c| isspace(*c))
            .map(|c| c as u32)
            .collect();
        assert_eq!(ours, python);
        let re = regex::Regex::new(&format!("^[{S}]$")).unwrap();
        for c in (0..=0x10FFFFu32).filter_map(char::from_u32) {
            assert_eq!(re.is_match(c.encode_utf8(&mut [0; 4])), isspace(c), "{c:?}");
        }
    }
}
