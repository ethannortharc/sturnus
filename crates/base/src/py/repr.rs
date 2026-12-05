//! A value as text: `str()` and `repr()` of what JSON gives (`str(v or '')` most of all), a string's `repr` with
//! Python's escapes, a float's shortest digits, `round()`.

use serde_json::{Number, Value};

use super::printable::NOT_PRINTABLE;
use super::values::truthy;

/// `str(v or '')`: the text of a value; None, False, 0 and empty things are ''. A number is written as Python writes
/// it, a list or a dict as its `repr`.
pub fn text(v: &Value) -> String {
    if truthy(v) { py_str(v) } else { String::new() }
}

/// `str(d.get(k) or '')`, of a value that may be absent.
pub fn text_opt(v: Option<&Value>) -> String {
    v.map_or_else(String::new, text)
}

/// `str(a or b or ... or '')`: the first true one under `str()`, else ''.
pub fn str_or(vals: &[&Value]) -> String {
    vals.iter()
        .find(|v| truthy(v))
        .map(|v| py_str(v))
        .unwrap_or_default()
}

/// `str(v)` of a value read from JSON: a str as it is, None, True and False by their names, a number as Python writes
/// it, a list or a dict as its `repr`.
pub fn py_str(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        other => py_repr(other),
    }
}

/// `repr(v)` of a value read from JSON: `None`, `True`, `'text'`, `[1, 2.0]`, `{'a': 1}`.
pub fn py_repr(v: &Value) -> String {
    match v {
        Value::Null => "None".into(),
        Value::Bool(b) => if *b { "True" } else { "False" }.into(),
        Value::Number(n) => number(n),
        Value::String(s) => repr_str(s),
        Value::Array(a) => format!("[{}]", a.iter().map(py_repr).collect::<Vec<_>>().join(", ")),
        Value::Object(o) => format!(
            "{{{}}}",
            o.iter()
                .map(|(k, v)| format!("{}: {}", repr_str(k), py_repr(v)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
}

fn number(n: &Number) -> String {
    if n.is_f64() {
        float_repr(n.as_f64().unwrap_or(0.0))
    } else {
        n.to_string()
    }
}

/// `c.isprintable()` of one character: whether `repr()` shows it as it is.
pub fn isprintable(c: char) -> bool {
    let u = c as u32;
    if (0x20..0x7f).contains(&u) {
        return true;
    }
    // (the last run that begins at or before U, and whether U is in it)
    let (mut lo, mut hi) = (0, NOT_PRINTABLE.len() / 2);
    while lo < hi {
        let mid = (lo + hi) / 2;
        if NOT_PRINTABLE[2 * mid] <= u {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    !(lo > 0 && u <= NOT_PRINTABLE[2 * (lo - 1) + 1])
}

/// `repr(s)` of a string, as Python writes it: in single quotes unless it holds one and no double quote; a character
/// that is not printable as `\xhh`, `\uhhhh` or `\Uhhhhhhhh`.
pub fn repr_str(s: &str) -> String {
    let q = if s.contains('\'') && !s.contains('"') {
        '"'
    } else {
        '\''
    };
    let mut out = String::with_capacity(s.len() + 2);
    out.push(q);
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            c if c == q => {
                out.push('\\');
                out.push(c);
            }
            c if isprintable(c) => out.push(c),
            c if (c as u32) < 0x100 => out.push_str(&format!("\\x{:02x}", c as u32)),
            c if (c as u32) < 0x10000 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push_str(&format!("\\U{:08x}", c as u32)),
        }
    }
    out.push(q);
    out
}

/// `repr(f)` of a float: the shortest digits that read back the same, in positional notation from 1e-4 up to 1e16
/// (with ".0" when whole), in exponent notation outside it ("1e-05", "1.5e+16").
pub fn float_repr(f: f64) -> String {
    if f.is_nan() {
        return "nan".into();
    }
    if f.is_infinite() {
        return if f > 0.0 { "inf" } else { "-inf" }.into();
    }
    if f == 0.0 {
        return if f.is_sign_negative() { "-0.0" } else { "0.0" }.into();
    }
    let e = format!("{:e}", f.abs());
    let (mant, exp) = e.split_once('e').unwrap_or((&e, "0"));
    let exp: i32 = exp.parse().unwrap_or(0);
    let digits: String = mant.chars().filter(|c| *c != '.').collect();
    let decpt = exp + 1;
    let body = if decpt <= -4 || decpt > 16 {
        let m = if digits.len() > 1 {
            format!("{}.{}", &digits[..1], &digits[1..])
        } else {
            digits
        };
        format!("{m}e{}{:02}", if exp < 0 { '-' } else { '+' }, exp.abs())
    } else if decpt <= 0 {
        format!("0.{}{digits}", "0".repeat(decpt.unsigned_abs() as usize))
    } else if decpt as usize >= digits.len() {
        format!("{digits}{}.0", "0".repeat(decpt as usize - digits.len()))
    } else {
        format!(
            "{}.{}",
            &digits[..decpt as usize],
            &digits[decpt as usize..]
        )
    };
    if f < 0.0 { format!("-{body}") } else { body }
}

/// `round(x, n)` of a float: the decimal nearest to x's exact value, ties to even, read back.
pub fn round(x: f64, n: usize) -> f64 {
    format!("{x:.n$}").parse().unwrap_or(x)
}

/// `f'{x:g}'`: six digits that count, in positional notation while the exponent is from -4 up to 5, in exponent
/// notation outside it, the zeros at the end left off ("7", "0.5", "1e+06", "1e-05").
pub fn format_g(f: f64) -> String {
    if f.is_nan() {
        return "nan".into();
    }
    if f.is_infinite() {
        return if f > 0.0 { "inf" } else { "-inf" }.into();
    }
    let sign = if f.is_sign_negative() { "-" } else { "" };
    if f == 0.0 {
        return format!("{sign}0");
    }
    // (six digits, rounded as Python rounds them: by the number's exact value)
    let e = format!("{:.5e}", f.abs());
    let (mant, exp) = e.split_once('e').unwrap_or((&e, "0"));
    let exp: i32 = exp.parse().unwrap_or(0);
    let digits: String = mant.chars().filter(|c| *c != '.').collect();
    let cut = |s: &str| {
        let s = if s.contains('.') {
            s.trim_end_matches('0').trim_end_matches('.')
        } else {
            s
        };
        s.to_string()
    };
    let body = if !(-4..6).contains(&exp) {
        let m = cut(&format!("{}.{}", &digits[..1], &digits[1..]));
        format!("{m}e{}{:02}", if exp < 0 { '-' } else { '+' }, exp.abs())
    } else if exp < 0 {
        cut(&format!("0.{}{digits}", "0".repeat((-exp - 1) as usize)))
    } else {
        let whole = (exp + 1) as usize;
        cut(&format!("{}.{}", &digits[..whole], &digits[whole..]))
    };
    format!("{sign}{body}")
}

#[cfg(test)]
mod tests {
    use crate::py::*;
    use serde_json::json;

    #[test]
    fn a_number_is_shown_short_as_python_s_g_shows_it() {
        // (Python 3.9's own answers: `format(x, 'g')`)
        for (x, want) in [
            (0.0, "0"),
            (-0.0, "-0"),
            (7.0, "7"),
            (0.5, "0.5"),
            (1.5, "1.5"),
            (365.0, "365"),
            (0.25, "0.25"),
            (1e-5, "1e-05"),
            (0.0001, "0.0001"),
            (0.00012345678, "0.000123457"),
            (123456.0, "123456"),
            (1234567.0, "1.23457e+06"),
            (999999.5, "1e+06"),
            (99999.95, "99999.9"),
            (0.1 + 0.2, "0.3"),
            (2.675, "2.675"),
            (1e22, "1e+22"),
            (-3.25, "-3.25"),
            (30.0, "30"),
            (1.0 / 3.0, "0.333333"),
            (100000.0, "100000"),
            (1000000.0, "1e+06"),
            (9.9999996e-05, "0.0001"),
            (12345.678901, "12345.7"),
        ] {
            assert_eq!(format_g(x), want, "{x:e}");
        }
        assert_eq!(
            (format_g(f64::NAN), format_g(f64::NEG_INFINITY)),
            ("nan".to_string(), "-inf".to_string())
        );
    }

    #[test]
    fn floats_are_written_as_python_writes_them() {
        for (f, want) in [
            (100.0, "100.0"),
            (1.5, "1.5"),
            (0.1, "0.1"),
            (-2.25, "-2.25"),
            (1e16, "1e+16"),
            (1.2345678901234567e16, "1.2345678901234568e+16"),
            (1234567890123456.0, "1234567890123456.0"),
            (0.0001, "0.0001"),
            (0.00001, "1e-05"),
            (5e-324, "5e-324"),
            (1.7976931348623157e308, "1.7976931348623157e+308"),
            (1764806400.123, "1764806400.123"),
            (0.0, "0.0"),
        ] {
            assert_eq!(float_repr(f), want, "{f}");
        }
        // (and as amail's port had it)
        for (f, s) in [
            (0.0, "0.0"),
            (-0.0, "-0.0"),
            (1.0, "1.0"),
            (23.5, "23.5"),
            (0.1, "0.1"),
            (1e-4, "0.0001"),
            (1e-5, "1e-05"),
            (1.5e-7, "1.5e-07"),
            (1e16, "1e+16"),
            (1234567890123456.0, "1234567890123456.0"),
            (1.2345678901234567e16, "1.2345678901234568e+16"),
            (1764812345.1234567, "1764812345.1234567"),
            (2000000000.0, "2000000000.0"),
            (-2.5, "-2.5"),
            (1e100, "1e+100"),
        ] {
            assert_eq!(float_repr(f), s, "{f}");
        }
        assert_eq!(round(0.125, 2), 0.12);
        assert_eq!(round(1.25 + 0.0001, 4), 1.2501);
        assert_eq!(round(2.675, 2), 2.67); // (2.675 is 2.67499999… as a double)
        assert_eq!(round(1_764_812_345.123_456_7, 6), 1764812345.123457);
    }

    #[test]
    fn a_string_s_repr_is_python_s() {
        assert_eq!(repr_str("/r/a"), "'/r/a'");
        assert_eq!(repr_str("it's"), "\"it's\"");
        assert_eq!(repr_str("a'\"b\n"), "'a\\'\"b\\n'");
    }

    #[test]
    fn values_read_as_python_writes_them() {
        assert_eq!(py_str(&json!(null)), "None");
        assert_eq!(
            py_str(&json!([1, "a'b", {"k": true}])),
            r#"[1, "a'b", {'k': True}]"#
        );
        assert_eq!(py_str(&json!(1.0)), "1.0");
        assert_eq!(float_repr(1e16), "1e+16");
        assert_eq!(float_repr(1234567890123456.0), "1234567890123456.0");
        assert_eq!(float_repr(0.0001), "0.0001");
        assert_eq!(float_repr(0.00001), "1e-05");
        assert_eq!(float_repr(-2.5e-300), "-2.5e-300");
        assert_eq!(float_repr(1700000000.25), "1700000000.25");
        assert_eq!(
            dumps(
                &json!({"role": "user", "content": "一\n\"x\"", "n": [1, 2.5]}),
                true
            ),
            r#"{"role": "user", "content": "\u4e00\n\"x\"", "n": [1, 2.5]}"#
        );
        assert_eq!(dumps(&json!("😀"), true), r#""\ud83d\ude00""#);
        assert!(
            eq(&json!(1), &json!(1.0))
                && eq(&json!(true), &json!(1))
                && !eq(&json!("1"), &json!(1))
        );
    }

    #[test]
    fn str_of_a_value_is_python_s() {
        assert_eq!(py_str(&json!("a")), "a");
        assert_eq!(py_str(&json!(true)), "True");
        assert_eq!(py_str(&json!(null)), "None");
        assert_eq!(py_str(&json!(5)), "5");
        assert_eq!(py_str(&json!(1.0)), "1.0");
        assert_eq!(
            py_str(&json!(["a", 1, null, {"k": "it's"}])),
            "['a', 1, None, {'k': \"it's\"}]"
        );
        assert_eq!(text(&json!(0)), "");
        assert_eq!(text(&json!([])), "");
    }

    #[test]
    fn values_are_written_as_str_and_repr_write_them() {
        assert_eq!(py_str(&json!(null)), "None");
        assert_eq!(py_str(&json!(false)), "False");
        assert_eq!(py_str(&json!(2.0)), "2.0");
        assert_eq!(
            py_str(&json!(["a", 1, {"b": null}])),
            "['a', 1, {'b': None}]"
        );
        assert_eq!(py_str(&json!("x")), "x");
    }

    #[test]
    fn values_are_written_as_python_writes_them() {
        assert_eq!(
            py_repr(&json!({"a": [1, 2.0, null, true, "x"]})),
            "{'a': [1, 2.0, None, True, 'x']}"
        );
        assert_eq!(py_str(&json!("x")), "x");
        assert_eq!(py_str(&json!(null)), "None");
        assert_eq!(text(&json!(null)), "");
        assert_eq!(text(&json!(5)), "5");
        // (and as the matters' port had it)
        assert_eq!(
            py_str(&json!(["a", 1, 2.0, null, true, {"k": "it's"}])),
            "['a', 1, 2.0, None, True, {'k': \"it's\"}]"
        );
        assert_eq!(
            (text(&json!(0)), text(&json!(null)), text(&json!(1.5))),
            ("".into(), "".into(), "1.5".into())
        );
        assert_eq!(crate::clip("  a \x1c b\u{3000}c ", 10), "a b c");
        assert_eq!(crate::clip("一二三四五", 4), "一二三…");
        assert_eq!(
            (crate::clip("abc", 0), crate::clip("abc", 1)),
            ("ab…".to_string(), "…".to_string())
        ); // (as Python's s[:n - 1] cuts)
    }
}
