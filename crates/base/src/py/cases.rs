//! Cases with Python 3.9's own answers, written out by `tables.py` (`/usr/bin/python3 crates/base/src/py/tables.py`):
//! the tests below hold base::py to them.

#![allow(clippy::type_complexity)] // (rows of a table, each as it is read)

use serde_json::Value;

use super::*;

const REPR: &[(&str, &str)] = &[
    ("", "''"),
    ("a", "'a'"),
    ("it's", "\"it's\""),
    ("say \"x\"", "'say \"x\"'"),
    ("both ' and \"", "'both \\' and \"'"),
    ("back\\slash", "'back\\\\slash'"),
    ("tab\u{9}nl\u{a}cr\u{d}", "'tab\\tnl\\ncr\\r'"),
    ("\u{0}\u{1}\u{1b}\u{1f}", "'\\x00\\x01\\x1b\\x1f'"),
    ("\u{7f}", "'\\x7f'"),
    (
        "\u{80}\u{9f}\u{a0}\u{a1}\u{ad}\u{ff}",
        "'\\x80\\x9f\\xa0\u{a1}\\xad\u{ff}'",
    ),
    (
        "\u{e9} \u{f1} \u{4e2d}\u{6587} \u{395}\u{3bb}\u{3bb}\u{3b7}\u{3bd}\u{3b9}\u{3ba}\u{3ac}",
        "'\u{e9} \u{f1} \u{4e2d}\u{6587} \u{395}\u{3bb}\u{3bb}\u{3b7}\u{3bd}\u{3b9}\u{3ba}\u{3ac}'",
    ),
    (
        "\u{2028}\u{2029}\u{3000}\u{200b}\u{200e}\u{feff}",
        "'\\u2028\\u2029\\u3000\\u200b\\u200e\\ufeff'",
    ),
    ("\u{378}\u{590}", "'\\u0378\\u0590'"),
    ("\u{e000}\u{f8ff}\u{f0000}", "'\\ue000\\uf8ff\\U000f0000'"),
    (
        "\u{1f600}\u{1f9d1}\u{200d}\u{1f4bb}",
        "'\u{1f600}\u{1f9d1}\\u200d\u{1f4bb}'",
    ),
    (
        "\u{10ffff}\u{e0001}\u{e0020}",
        "'\\U0010ffff\\U000e0001\\U000e0020'",
    ),
    (
        "\u{600}\u{61c}\u{6dd}\u{70f}\u{180e}",
        "'\\u0600\\u061c\\u06dd\\u070f\\u180e'",
    ),
    ("\u{fff9}\u{fffe}\u{ffff}", "'\\ufff9\\ufffe\\uffff'"),
    ("\u{1d173}\u{110bd}", "'\\U0001d173\\U000110bd'"),
    ("\u{1c5} \u{df} \u{fb01}", "'\u{1c5} \u{df} \u{fb01}'"),
    ("\u{b2}\u{2460}", "'\u{b2}\u{2460}'"),
];

const TEXT: &[(&str, &str, &str)] = &[
    ("null", "None", ""),
    ("true", "True", "True"),
    ("false", "False", ""),
    ("0", "0", ""),
    ("0.0", "0.0", ""),
    ("-0.0", "-0.0", ""),
    ("1", "1", "1"),
    ("-7", "-7", "-7"),
    ("1.0", "1.0", "1.0"),
    ("2.5", "2.5", "2.5"),
    ("1e16", "1e+16", "1e+16"),
    ("1e-05", "1e-05", "1e-05"),
    (
        "123456789012345678",
        "123456789012345678",
        "123456789012345678",
    ),
    (
        "18446744073709551615",
        "18446744073709551615",
        "18446744073709551615",
    ),
    ("\"\"", "", ""),
    ("\"x\"", "x", "x"),
    ("\"it's\"", "it's", "it's"),
    ("[]", "[]", ""),
    ("{}", "{}", ""),
    ("[0]", "[0]", "[0]"),
    (
        "[\"a\", 1, 2.0, null, true]",
        "['a', 1, 2.0, None, True]",
        "['a', 1, 2.0, None, True]",
    ),
    (
        "{\"k\": \"it's\", \"n\": [1, {\"b\": null}]}",
        "{'k': \"it's\", 'n': [1, {'b': None}]}",
        "{'k': \"it's\", 'n': [1, {'b': None}]}",
    ),
    (
        "{\"\\u4e2d\": \"\\u00e9\\n\"}",
        "{'\u{4e2d}': '\u{e9}\\n'}",
        "{'\u{4e2d}': '\u{e9}\\n'}",
    ),
    (
        "[\"\\u2028\", \"\\u00a0\"]",
        "['\\u2028', '\\xa0']",
        "['\\u2028', '\\xa0']",
    ),
];

const EQ: &[(&str, &str, bool)] = &[
    ("1", "1.0", true),
    ("1", "true", true),
    ("0", "false", true),
    ("\"1\"", "1", false),
    ("[1, 2]", "[1.0, 2]", true),
    ("{\"a\": 1, \"b\": 2}", "{\"b\": 2.0, \"a\": true}", true),
    ("{\"a\": 1}", "{\"a\": 1, \"b\": 2}", false),
    ("null", "false", false),
    ("[]", "{}", false),
    ("18446744073709551615", "18446744073709551614", false),
    ("18446744073709551615", "18446744073709551615", true),
    ("9223372036854775807", "9223372036854775806", false),
    ("-1", "18446744073709551615", false),
    ("2.5", "2.5", true),
    ("9007199254740993", "9007199254740993", true),
];

const INTS: &[(&str, Result<i64, &str>)] = &[
    ("0", Ok(0)),
    ("12", Ok(12)),
    (" 12 ", Ok(12)),
    ("+12", Ok(12)),
    ("-12", Ok(-12)),
    ("-0", Ok(0)),
    ("1_000", Ok(1000)),
    (
        "1__0",
        Err("invalid literal for int() with base 10: '1__0'"),
    ),
    ("_1", Err("invalid literal for int() with base 10: '_1'")),
    ("1_", Err("invalid literal for int() with base 10: '1_'")),
    ("", Err("invalid literal for int() with base 10: ''")),
    (" ", Err("invalid literal for int() with base 10: ' '")),
    ("+", Err("invalid literal for int() with base 10: '+'")),
    ("-", Err("invalid literal for int() with base 10: '-'")),
    ("1.0", Err("invalid literal for int() with base 10: '1.0'")),
    ("1e3", Err("invalid literal for int() with base 10: '1e3'")),
    ("x", Err("invalid literal for int() with base 10: 'x'")),
    (
        "0x1f",
        Err("invalid literal for int() with base 10: '0x1f'"),
    ),
    ("\u{662}\u{660}\u{662}\u{666}", Ok(2026)),
    ("\u{ff11}_0", Ok(10)),
    ("\u{1d7d7}", Ok(9)),
    ("\u{a8d0}", Ok(0)),
    ("\u{7c0}", Ok(0)),
    (
        "\u{11f50}",
        Err("invalid literal for int() with base 10: '\\U00011f50'"),
    ),
    (
        "\u{16ac0}",
        Err("invalid literal for int() with base 10: '\\U00016ac0'"),
    ),
    (
        "\u{1e4f0}",
        Err("invalid literal for int() with base 10: '\\U0001e4f0'"),
    ),
    (
        "\u{b2}",
        Err("invalid literal for int() with base 10: '\u{b2}'"),
    ),
    (
        "\u{2460}",
        Err("invalid literal for int() with base 10: '\u{2460}'"),
    ),
    ("\u{3000} 7 \u{3000}", Ok(7)),
    (
        "\u{1c}9\u{1f}",
        Err("invalid literal for int() with base 10: '\\x1c9\\x1f'"),
    ),
    ("9223372036854775807", Ok(9223372036854775807)),
    ("9223372036854775808", Ok(9223372036854775807)),
    ("-9223372036854775808", Ok(-9223372036854775808)),
    ("-9223372036854775809", Ok(-9223372036854775808)),
    ("99999999999999999999999", Ok(9223372036854775807)),
    ("00012", Ok(12)),
    ("1 2", Err("invalid literal for int() with base 10: '1 2'")),
];

const LOADS: &[(
    &str,
    Result<&str, &str>,
    Result<&str, &str>,
    Result<&str, &str>,
)] = &[
    ("null", Ok("null"), Ok("null"), Ok("null")),
    (" true ", Ok("true"), Ok("true"), Ok("true")),
    (
        "[1, 2.5, -0, -0.0, 1e2, 1E-2, 12345678901234567890, 123456789012345678901234567890]",
        Ok("[1, 2.5, 0, -0.0, 100.0, 0.01, 12345678901234567890, 1.2345678901234568e+29]"),
        Ok("[1, 2.5, 0, -0.0, 100.0, 0.01, 12345678901234567890, 1.2345678901234568e+29]"),
        Ok("[1, 2.5, 0, -0.0, 100.0, 0.01, 12345678901234567890, 1.2345678901234568e+29]"),
    ),
    (
        "{\"a\": 1, \"b\": [true, false, null], \"a\": 2}",
        Ok("{\"a\": 2, \"b\": [true, false, null]}"),
        Ok("{\"a\": 2, \"b\": [true, false, null]}"),
        Ok("{\"a\": 2, \"b\": [true, false, null]}"),
    ),
    (
        "\"\\u00e9\\ud83d\\ude00\\n\\t\\\"\\\\\\/\\b\\f\\r\"",
        Ok("\"\\u00e9\\ud83d\\ude00\\n\\t\\\"\\\\/\\b\\f\\r\""),
        Ok("\"\\u00e9\\ud83d\\ude00\\n\\t\\\"\\\\/\\b\\f\\r\""),
        Ok("\"\\u00e9\\ud83d\\ude00\\n\\t\\\"\\\\/\\b\\f\\r\""),
    ),
    (
        "\"\u{e9}\u{1f600}\"",
        Ok("\"\\u00e9\\ud83d\\ude00\""),
        Ok("\"\\u00e9\\ud83d\\ude00\""),
        Ok("\"\\u00e9\\ud83d\\ude00\""),
    ),
    (
        "\"\\ud800\"",
        Ok("\"\\ufffd\""),
        Ok("\"\""),
        Ok("\"\\ufffd\""),
    ),
    (
        "\"x\\udc00y\"",
        Ok("\"x\\ufffdy\""),
        Ok("\"xy\""),
        Ok("\"x\\ufffdy\""),
    ),
    (
        "\"\\ud800\\u0041\"",
        Ok("\"\\ufffdA\""),
        Ok("\"A\""),
        Ok("\"\\ufffdA\""),
    ),
    (
        "\"\\ud83d\\ud83d\\ude00\"",
        Ok("\"\\ufffd\\ud83d\\ude00\""),
        Ok("\"\\ud83d\\ude00\""),
        Ok("\"\\ufffd\\ud83d\\ude00\""),
    ),
    (
        "[NaN, Infinity, -Infinity]",
        Ok("[null, null, null]"),
        Ok("[null, null, null]"),
        Ok("[null, null, null]"),
    ),
    ("1e400", Ok("null"), Ok("null"), Ok("null")),
    ("[-1e400]", Ok("[null]"), Ok("[null]"), Ok("[null]")),
    (
        "",
        Err("Expecting value: line 1 column 1 (char 0)"),
        Err(""),
        Err("Expecting value: line 1 column 1 (char 0)"),
    ),
    (
        " ",
        Err("Expecting value: line 1 column 2 (char 1)"),
        Err(""),
        Err("Expecting value: line 1 column 2 (char 1)"),
    ),
    (
        "[",
        Err("Expecting value: line 1 column 2 (char 1)"),
        Err(""),
        Err("Expecting value: line 1 column 2 (char 1)"),
    ),
    (
        "[1,]",
        Err("Expecting value: line 1 column 4 (char 3)"),
        Err(""),
        Err("Expecting value: line 1 column 4 (char 3)"),
    ),
    (
        "[1 2]",
        Err("Expecting ',' delimiter: line 1 column 4 (char 3)"),
        Err(""),
        Err("Expecting ',' delimiter: line 1 column 4 (char 3)"),
    ),
    (
        "{\"a\" 1}",
        Err("Expecting ':' delimiter: line 1 column 6 (char 5)"),
        Err(""),
        Err("Expecting ':' delimiter: line 1 column 6 (char 5)"),
    ),
    (
        "{\"a\": 1,}",
        Err("Expecting property name enclosed in double quotes: line 1 column 9 (char 8)"),
        Err(""),
        Err("Expecting property name enclosed in double quotes: line 1 column 9 (char 8)"),
    ),
    (
        "{1: 2}",
        Err("Expecting property name enclosed in double quotes: line 1 column 2 (char 1)"),
        Err(""),
        Err("Expecting property name enclosed in double quotes: line 1 column 2 (char 1)"),
    ),
    (
        "{\"a\":}",
        Err("Expecting value: line 1 column 6 (char 5)"),
        Err(""),
        Err("Expecting value: line 1 column 6 (char 5)"),
    ),
    (
        "\"abc",
        Err("Unterminated string starting at: line 1 column 1 (char 0)"),
        Err(""),
        Err("Unterminated string starting at: line 1 column 1 (char 0)"),
    ),
    (
        "\"ab\\",
        Err("Unterminated string starting at: line 1 column 1 (char 0)"),
        Err(""),
        Err("Unterminated string starting at: line 1 column 1 (char 0)"),
    ),
    (
        "\"\\x\"",
        Err("Invalid \\escape: line 1 column 2 (char 1)"),
        Err(""),
        Err("Invalid \\escape: line 1 column 2 (char 1)"),
    ),
    (
        "\"\\u12\"",
        Err("Invalid \\uXXXX escape: line 1 column 3 (char 2)"),
        Err(""),
        Err("Invalid \\uXXXX escape: line 1 column 3 (char 2)"),
    ),
    (
        "\"\\u12x4\"",
        Err("Invalid \\uXXXX escape: line 1 column 3 (char 2)"),
        Err(""),
        Err("Invalid \\uXXXX escape: line 1 column 3 (char 2)"),
    ),
    (
        "\"\\u1234",
        Err("Invalid \\uXXXX escape: line 1 column 3 (char 2)"),
        Err(""),
        Err("Invalid \\uXXXX escape: line 1 column 3 (char 2)"),
    ),
    (
        "\"\\ud800\\u12\"",
        Err("Invalid \\uXXXX escape: line 1 column 9 (char 8)"),
        Err(""),
        Err("Invalid \\uXXXX escape: line 1 column 9 (char 8)"),
    ),
    (
        "\"\\ud800\\u12zz\"",
        Err("Invalid \\uXXXX escape: line 1 column 9 (char 8)"),
        Err(""),
        Err("Invalid \\uXXXX escape: line 1 column 9 (char 8)"),
    ),
    (
        "\"a\u{1}\"",
        Err("Invalid control character at: line 1 column 3 (char 2)"),
        Err(""),
        Err("Invalid control character at: line 1 column 3 (char 2)"),
    ),
    (
        "\"a\u{a}b\"",
        Err("Invalid control character at: line 1 column 3 (char 2)"),
        Err(""),
        Err("Invalid control character at: line 1 column 3 (char 2)"),
    ),
    (
        "1e",
        Err("Extra data: line 1 column 2 (char 1)"),
        Err(""),
        Err("Extra data: line 1 column 2 (char 1)"),
    ),
    (
        "1.",
        Err("Extra data: line 1 column 2 (char 1)"),
        Err(""),
        Err("Extra data: line 1 column 2 (char 1)"),
    ),
    (
        ".5",
        Err("Expecting value: line 1 column 1 (char 0)"),
        Err(""),
        Err("Expecting value: line 1 column 1 (char 0)"),
    ),
    (
        "01",
        Err("Extra data: line 1 column 2 (char 1)"),
        Err(""),
        Err("Extra data: line 1 column 2 (char 1)"),
    ),
    (
        "-",
        Err("Expecting value: line 1 column 1 (char 0)"),
        Err(""),
        Err("Expecting value: line 1 column 1 (char 0)"),
    ),
    (
        "--1",
        Err("Expecting value: line 1 column 1 (char 0)"),
        Err(""),
        Err("Expecting value: line 1 column 1 (char 0)"),
    ),
    (
        "+1",
        Err("Expecting value: line 1 column 1 (char 0)"),
        Err(""),
        Err("Expecting value: line 1 column 1 (char 0)"),
    ),
    (
        "nul",
        Err("Expecting value: line 1 column 1 (char 0)"),
        Err(""),
        Err("Expecting value: line 1 column 1 (char 0)"),
    ),
    (
        "tru",
        Err("Expecting value: line 1 column 1 (char 0)"),
        Err(""),
        Err("Expecting value: line 1 column 1 (char 0)"),
    ),
    (
        "[1]]",
        Err("Extra data: line 1 column 4 (char 3)"),
        Err(""),
        Err("Extra data: line 1 column 4 (char 3)"),
    ),
    (
        "{} {}",
        Err("Extra data: line 1 column 4 (char 3)"),
        Err(""),
        Err("Extra data: line 1 column 4 (char 3)"),
    ),
    (
        "\"\u{feff}\"",
        Ok("\"\\ufeff\""),
        Ok("\"\\ufeff\""),
        Ok("\"\\ufeff\""),
    ),
    (
        "\u{feff}{}",
        Err("Unexpected UTF-8 BOM (decode using utf-8-sig): line 1 column 1 (char 0)"),
        Err(""),
        Ok("{}"),
    ),
    (
        "{\u{a} \"a\":\u{a} x}",
        Err("Expecting value: line 3 column 2 (char 9)"),
        Err(""),
        Err("Expecting value: line 3 column 2 (char 9)"),
    ),
    (
        "\"\u{e9}\" x",
        Err("Extra data: line 1 column 5 (char 4)"),
        Err(""),
        Err("Extra data: line 1 column 5 (char 4)"),
    ),
    (
        "[\"\u{e9}\", ",
        Err("Expecting value: line 1 column 7 (char 6)"),
        Err(""),
        Err("Expecting value: line 1 column 7 (char 6)"),
    ),
    (
        "[\u{a}\u{a}  \"\u{e9}\",\u{a}  \u{e9}]",
        Err("Expecting value: line 4 column 3 (char 12)"),
        Err(""),
        Err("Expecting value: line 4 column 3 (char 12)"),
    ),
    (
        "{\"\u{e9}\": 1, \"\u{e9}\": [}",
        Err("Expecting value: line 1 column 16 (char 15)"),
        Err(""),
        Err("Expecting value: line 1 column 16 (char 15)"),
    ),
    (
        "\u{9}\u{a}\u{d} [] \u{9}\u{a}\u{d}",
        Ok("[]"),
        Ok("[]"),
        Ok("[]"),
    ),
];

const CLIP: &[(&str, usize, &str)] = &[
    ("abc", 0, "ab\u{2026}"),
    ("abc", 1, "\u{2026}"),
    ("abc", 2, "a\u{2026}"),
    ("abc", 3, "abc"),
    ("", 0, ""),
    ("  a \u{1c} b\u{3000}c ", 10, "a b c"),
    (
        "\u{4e00}\u{4e8c}\u{4e09}\u{56db}\u{4e94}",
        4,
        "\u{4e00}\u{4e8c}\u{4e09}\u{2026}",
    ),
    ("a\u{1c}b\u{1f}\u{85}c\u{a0}d", 9, "a b c d"),
    ("x", 0, "\u{2026}"),
    ("one two  three", 9, "one two \u{2026}"),
];

const FORMAT: &[(&str, [(&str, &str); 2], &str)] = &[
    (
        "{{\"a\": {x}}} {y}",
        [("x", "1"), ("y", "{b}")],
        "{\"a\": 1} {b}",
    ),
    (
        "{x}{x} {{x}}",
        [("x", "\u{e9}"), ("y", "")],
        "\u{e9}\u{e9} {x}",
    ),
    ("}}{{", [("x", ""), ("y", "")], "}{"),
    ("no fields", [("x", "1"), ("y", "2")], "no fields"),
    ("{y}: {x}.", [("x", "a b"), ("y", "n")], "n: a b."),
];

const RELPATH: &[(&str, &str, &str)] = &[
    ("/a/b/c", "/a", "b/c"),
    ("/a", "/a", "."),
    ("/a", "/a/b/c", "../.."),
    ("/a/b", "/a/c/d", "../../b"),
    ("/", "/x", ".."),
    ("/x/y", "/", "x/y"),
    ("/h/a/.b/c", "/h", "a/.b/c"),
    ("/a//b/./c/", "/a/b", "c"),
    ("/a/b/../c", "/a", "c"),
];

const FLOATS: &[(f64, &str)] = &[
    (0.0, "0.0"),
    (-0.0, "-0.0"),
    (1.0, "1.0"),
    (0.1, "0.1"),
    (0.5, "0.5"),
    (2.5, "2.5"),
    (-2.25, "-2.25"),
    (100.0, "100.0"),
    (1000000000000000.0, "1000000000000000.0"),
    (1e+16, "1e+16"),
    (1e+17, "1e+17"),
    (1234567890123456.0, "1234567890123456.0"),
    (1.2345678901234568e+16, "1.2345678901234568e+16"),
    (0.0001, "0.0001"),
    (1e-05, "1e-05"),
    (1.5e-07, "1.5e-07"),
    (5e-324, "5e-324"),
    (1.7976931348623157e+308, "1.7976931348623157e+308"),
    (2.2250738585072014e-308, "2.2250738585072014e-308"),
    (1764806400.123, "1764806400.123"),
    (1764812345.1234567, "1764812345.1234567"),
    (0.3333333333333333, "0.3333333333333333"),
    (0.6666666666666666, "0.6666666666666666"),
    (1e+22, "1e+22"),
    (1e-22, "1e-22"),
    (123.456, "123.456"),
    (-1e-05, "-1e-05"),
    (9007199254740992.0, "9007199254740992.0"),
];

const LINES: &[(&str, &[&str], &[&str], &str)] = &[
    ("", &[], &[], ""),
    ("\u{a}", &[""], &[], ""),
    ("x", &["x"], &["x"], "x"),
    ("a\u{a}b", &["a", "b"], &["a", "b"], "a\u{a}b"),
    (
        "a\u{d}\u{a}b\u{d}c\u{a}\u{a}d\u{b}e\u{c}f",
        &["a", "b", "c", "", "d", "e", "f"],
        &["a", "b", "c", "d", "e", "f"],
        "a\u{d}\u{a}b\u{d}c\u{a}\u{a}d\u{b}e\u{c}f",
    ),
    (
        "a\u{1c}b\u{1d}c\u{1e}d\u{1f}e",
        &["a", "b", "c", "d\u{1f}e"],
        &["a", "b", "c", "d", "e"],
        "a\u{1c}b\u{1d}c\u{1e}d\u{1f}e",
    ),
    (
        "a\u{85}b\u{2028}c\u{2029}d",
        &["a", "b", "c", "d"],
        &["a", "b", "c", "d"],
        "a\u{85}b\u{2028}c\u{2029}d",
    ),
    ("a\u{d}", &["a"], &["a"], "a"),
    ("\u{d}\u{a}\u{d}\u{a}", &["", ""], &[], ""),
    (
        " a \u{9} b\u{3000}c\u{a0}d\u{200b}e ",
        &[" a \u{9} b\u{3000}c\u{a0}d\u{200b}e "],
        &["a", "b", "c", "d\u{200b}e"],
        "a \u{9} b\u{3000}c\u{a0}d\u{200b}e",
    ),
];

const TITLES: &[(&str, &str, &str)] = &[
    ("", "", ""),
    ("pro", "Pro", "Pro"),
    ("PRO", "Pro", "Pro"),
    ("plus team", "Plus Team", "Plus team"),
    ("team2x", "Team2X", "Team2x"),
    ("they're", "They'Re", "They're"),
    ("hello_world", "Hello_World", "Hello_world"),
    ("1st 2nd", "1St 2Nd", "1st 2nd"),
    (
        "\u{c9}COLE \u{e9}l\u{e8}ve",
        "\u{c9}cole \u{c9}l\u{e8}ve",
        "\u{c9}cole \u{e9}l\u{e8}ve",
    ),
    (
        "\u{4e2d}\u{6587} abc",
        "\u{4e2d}\u{6587} Abc",
        "\u{4e2d}\u{6587} abc",
    ),
    (
        "\u{3a3}\u{391}\u{3a3} \u{3a3}\u{391}\u{3a3}",
        "\u{3a3}\u{3b1}\u{3c2} \u{3a3}\u{3b1}\u{3c2}",
        "\u{3a3}\u{3b1}\u{3c2} \u{3c3}\u{3b1}\u{3c2}",
    ),
    ("a\u{3a3} b", "A\u{3c2} B", "A\u{3c2} b"),
    ("\u{391}\u{3a3}.", "\u{391}\u{3c2}.", "\u{391}\u{3c2}."),
    (
        "\u{1c6}a \u{1c5}B \u{1c4}",
        "\u{1c5}a \u{1c5}b \u{1c5}",
        "\u{1c5}a \u{1c6}b \u{1c6}",
    ),
    ("\u{df} stra\u{df}e", "Ss Stra\u{df}e", "Ss stra\u{df}e"),
    ("\u{fb01}x \u{fb02}", "Fix Fl", "Fix \u{fb02}"),
    (
        "\u{10d0} \u{10d1}",
        "\u{10d0} \u{10d1}",
        "\u{10d0} \u{10d1}",
    ),
    ("\u{130}stanbul", "\u{130}stanbul", "\u{130}stanbul"),
    ("\u{149}", "\u{2bc}N", "\u{2bc}N"),
    (
        "\u{1fb3} \u{1fbc}",
        "\u{1fbc} \u{1fbc}",
        "\u{1fbc} \u{1fb3}",
    ),
    ("\u{1f0}", "J\u{30c}", "J\u{30c}"),
    ("x\u{345}y", "X\u{345}y", "X\u{345}y"),
    ("mIxEd CaSe", "Mixed Case", "Mixed case"),
    (
        "\u{24d0}\u{24d1} \u{24d2}",
        "\u{24b6}\u{24d1} \u{24b8}",
        "\u{24b6}\u{24d1} \u{24d2}",
    ),
    ("\u{1f2}z", "\u{1f2}z", "\u{1f2}z"),
];

const FLOATS_OF: &[(&str, Result<&str, &str>)] = &[
    (
        "null",
        Err("TypeError: float() argument must be a string or a number, not 'NoneType'"),
    ),
    ("true", Ok("1.0")),
    ("false", Ok("0.0")),
    ("0", Ok("0.0")),
    ("7", Ok("7.0")),
    ("-2.5", Ok("-2.5")),
    ("1e16", Ok("1e+16")),
    ("\"1.5\"", Ok("1.5")),
    ("\" 2 \"", Ok("2.0")),
    (
        "\"x\"",
        Err("ValueError: could not convert string to float: 'x'"),
    ),
    (
        "\"\"",
        Err("ValueError: could not convert string to float: ''"),
    ),
    ("\"1_0\"", Ok("10.0")),
    ("\"nan\"", Ok("nan")),
    ("\"-inf\"", Ok("-inf")),
    ("\"Infinity\"", Ok("inf")),
    (
        "[1]",
        Err("TypeError: float() argument must be a string or a number, not 'list'"),
    ),
    (
        "{}",
        Err("TypeError: float() argument must be a string or a number, not 'dict'"),
    ),
    (
        "[]",
        Err("TypeError: float() argument must be a string or a number, not 'list'"),
    ),
];

const SPLITEXT: &[(&str, &str, &str)] = &[
    ("", "", ""),
    ("a", "a", ""),
    ("a.b", "a", ".b"),
    ("a.b.c", "a.b", ".c"),
    (".a", ".a", ""),
    ("..a", "..a", ""),
    ("...", "...", ""),
    ("a.", "a", "."),
    ("/x.y/z", "/x.y/z", ""),
    ("/x/.y", "/x/.y", ""),
    ("/x/..y.z", "/x/..y", ".z"),
    ("a/b.c/", "a/b.c/", ""),
    ("dir.d/file", "dir.d/file", ""),
    ("/p/index.HTML", "/p/index", ".HTML"),
    ("x.tar.gz", "x.tar", ".gz"),
    ("\u{4e00}.\u{4e8c}", "\u{4e00}", ".\u{4e8c}"),
];

const UNQUOTES: &[(&str, &str, Result<&str, &str>)] = &[
    ("", "", Ok("")),
    ("a", "a", Ok("a")),
    ("/a%20b", "/a b", Ok("/a b")),
    ("%", "%", Ok("%")),
    ("%2", "%2", Ok("%2")),
    ("%zz", "%zz", Ok("%zz")),
    ("%41%42", "AB", Ok("AB")),
    (
        "/%E4%B8%AD%E6%96%87",
        "/\u{4e2d}\u{6587}",
        Ok("/\u{4e2d}\u{6587}"),
    ),
    ("/%E4%B8", "/\u{fffd}", Err("raises")),
    ("/%ff", "/\u{fffd}", Err("raises")),
    ("/%ED%A0%80", "/\u{fffd}\u{fffd}\u{fffd}", Err("lone")),
    (
        "/x%ED%A0%80y%e4%b8%ad",
        "/x\u{fffd}\u{fffd}\u{fffd}y\u{4e2d}",
        Err("lone"),
    ),
    ("\u{4e2d}%41", "\u{4e2d}A", Ok("\u{4e2d}A")),
    (
        "%e4\u{4e2d}%b8%ad",
        "\u{fffd}\u{4e2d}\u{fffd}\u{fffd}",
        Err("raises"),
    ),
    ("/%2e%2e/secret", "/../secret", Ok("/../secret")),
    ("/a%2Fb", "/a/b", Ok("/a/b")),
    ("%%41", "%A", Ok("%A")),
];

const MIMES: &[(&str, Option<&str>, Option<&str>)] = &[
    ("/x/index.html", Some("text/html"), Some("text/html")),
    ("/x/a.HTML", Some("text/html"), Some("text/html")),
    ("/x/a.htm", Some("text/html"), Some("text/html")),
    (
        "/x/app.js",
        Some("application/javascript"),
        Some("text/javascript"),
    ),
    (
        "/x/app.mjs",
        Some("application/javascript"),
        Some("text/javascript"),
    ),
    ("/x/a.css", Some("text/css"), Some("text/css")),
    (
        "/x/a.json",
        Some("application/json"),
        Some("application/json"),
    ),
    ("/x/a.png", Some("image/png"), Some("image/png")),
    ("/x/a.JPG", Some("image/jpeg"), Some("image/jpeg")),
    ("/x/a.svg", Some("image/svg+xml"), Some("image/svg+xml")),
    ("/x/a.svgz", Some("image/svg+xml"), Some("image/svg+xml")),
    (
        "/x/a.wasm",
        Some("application/wasm"),
        Some("application/wasm"),
    ),
    ("/x/a.woff2", None, Some("font/woff2")),
    (
        "/x/a.ico",
        Some("image/vnd.microsoft.icon"),
        Some("image/x-icon"),
    ),
    ("/x/a.txt", Some("text/plain"), Some("text/plain")),
    ("/x/a.map", None, None),
    (
        "/x/a.tar.gz",
        Some("application/x-tar"),
        Some("application/x-tar"),
    ),
    (
        "/x/a.tgz",
        Some("application/x-tar"),
        Some("application/x-tar"),
    ),
    ("/x/a.gz", None, None),
    ("/x/a.html.br", Some("text/html"), Some("text/html")),
    ("/x/a", None, None),
    ("/x/.html", None, None),
    ("/x/a.made-up", None, Some("application/x-made")),
    ("/x/a.xml", Some("text/xml"), Some("text/xml")),
    (
        "/x/a.webmanifest",
        Some("application/manifest+json"),
        Some("application/manifest+json"),
    ),
];

const MIME_SAMPLE: &str = "text/javascript js mjs\u{a}# a comment line\u{a}font/woff2  woff2 # what follows is no type\u{d}\u{a}image/x-icon ico\u{d}application/x-made made-up\u{a}\u{a}";

const DATES: &[(&str, Result<(i64, Option<i64>), DateFault>)] = &[
    ("", Err(DateFault::Ill)),
    ("  ", Err(DateFault::Ill)),
    ("Thu, 04 Dec 2026 10:00:00 GMT", Ok((1796378400, Some(0)))),
    ("Thu, 04 Dec 2026 10:00:00 +0000", Ok((1796378400, Some(0)))),
    ("Thu, 04 Dec 2026 10:00:00 -0000", Ok((1796378400, None))),
    (
        "Thu, 04 Dec 2026 10:00:00 +0100",
        Ok((1796378400, Some(3600))),
    ),
    (
        "Thu, 04 Dec 2026 10:00:00 EST",
        Ok((1796378400, Some(-18000))),
    ),
    (
        "Thursday, 04-Dec-26 10:00:00 GMT",
        Ok((1796378400, Some(0))),
    ),
    ("Thu Dec  4 10:00:00 2026", Ok((1796378400, None))),
    ("04 Dec 2026 10:00", Ok((1796378400, None))),
    ("Thu,04 Dec 2026 10:00:00 GMT", Ok((1796378400, Some(0)))),
    ("Dec 04 2026 10:00:00", Ok((1796378400, None))),
    ("04 Dec 26 10.00.00 GMT", Ok((1796378400, Some(0)))),
    ("04 Dec 26 10.00 GMT", Ok((1796378400, Some(0)))),
    ("04 Dec 2026 1.2.3.4 GMT", Err(DateFault::Ill)),
    ("x Dec 2026 1.2.3.4 GMT", Err(DateFault::Ill)),
    ("31 Feb 2026 10:00:00 GMT", Err(DateFault::Ill)),
    ("04 Dec 2026 24:00:00 GMT", Err(DateFault::Ill)),
    ("04 Dec 2026 10:00:60 GMT", Err(DateFault::Ill)),
    ("04 Dec 10000 10:00:00 GMT", Err(DateFault::Ill)),
    ("04 Foo 2026 10:00:00 GMT", Err(DateFault::Ill)),
    ("Thu, 04 Dec 2026", Err(DateFault::Ill)),
    ("04 Dec 2026 10:00:00 +2400", Err(DateFault::Ill)),
    ("04 Dec 2026 10:00:00 +2359", Ok((1796378400, Some(86340)))),
    ("04 Dec 69 10:00:00 GMT", Ok((-2383200, Some(0)))),
    ("04 Dec 68 10:00:00 GMT", Ok((3121840800, Some(0)))),
    ("04 December 2026 10:00:00 Z", Ok((1796378400, Some(0)))),
    ("04 Dec 2026 10:00:00,", Ok((1796378400, None))),
    ("04, Dec 2026 10:00:00 UT", Err(DateFault::Ill)),
    ("04 Dec 2026 10:00:00 +01:00", Ok((1796378400, None))),
    ("04 Dec 2026 10:00:00 junk", Ok((1796378400, None))),
    ("04 Dec 2026 ,10:00:00 GMT", Err(DateFault::Ill)),
];

#[test]
fn title_and_capitalize_are_python_s() {
    for (s, title_, capitalize_) in TITLES {
        assert_eq!(
            (title(s), capitalize(s)),
            (title_.to_string(), capitalize_.to_string()),
            "{s:?}"
        );
    }
}

#[test]
fn float_of_a_value_is_python_s() {
    for (j, want) in FLOATS_OF {
        let v: Value = serde_json::from_str(j).unwrap();
        let got = float(&v).map(float_repr).map_err(|e| {
            let kind = e
                .downcast_ref::<Raised>()
                .map_or("?", |r| r.kind.as_str())
                .to_string();
            format!("{kind}: {e}")
        });
        assert_eq!(got, want.map(str::to_string).map_err(str::to_string), "{j}");
    }
}

const URLS: &[(
    &str,
    Result<
        (
            [&str; 5],
            Option<&str>,
            Option<&str>,
            Option<&str>,
            Result<Option<u16>, &str>,
        ),
        &str,
    >,
)] = &[
    (
        "http://127.0.0.1:8790/x?y=1",
        Ok((
            ["http", "127.0.0.1:8790", "/x", "y=1", ""],
            None,
            None,
            Some("127.0.0.1"),
            Ok(Some(8790)),
        )),
    ),
    (
        "HTTP://User:Pw@[::1]:8080/a/b;p?q=1#f",
        Ok((
            ["http", "User:Pw@[::1]:8080", "/a/b;p", "q=1", "f"],
            Some("User"),
            Some("Pw"),
            Some("::1"),
            Ok(Some(8080)),
        )),
    ),
    ("http://[::1", Err("Invalid IPv6 URL")),
    ("http://::1]/", Err("Invalid IPv6 URL")),
    (
        "http://h:x/",
        Ok((
            ["http", "h:x", "/", "", ""],
            None,
            None,
            Some("h"),
            Err("Port could not be cast to integer value as 'x'"),
        )),
    ),
    (
        "http://h:70000/",
        Ok((
            ["http", "h:70000", "/", "", ""],
            None,
            None,
            Some("h"),
            Err("Port out of range 0-65535"),
        )),
    ),
    (
        "http://h:-0/",
        Ok((
            ["http", "h:-0", "/", "", ""],
            None,
            None,
            Some("h"),
            Ok(Some(0)),
        )),
    ),
    (
        "http://h:-1/",
        Ok((
            ["http", "h:-1", "/", "", ""],
            None,
            None,
            Some("h"),
            Err("Port out of range 0-65535"),
        )),
    ),
    (
        "http://h:\u{663}/",
        Ok((
            ["http", "h:\u{663}", "/", "", ""],
            None,
            None,
            Some("h"),
            Ok(Some(3)),
        )),
    ),
    (
        "http://h: 5/",
        Ok((
            ["http", "h: 5", "/", "", ""],
            None,
            None,
            Some("h"),
            Ok(Some(5)),
        )),
    ),
    (
        "http://h:1_0/",
        Ok((
            ["http", "h:1_0", "/", "", ""],
            None,
            None,
            Some("h"),
            Ok(Some(10)),
        )),
    ),
    (
        "http://h:/",
        Ok((["http", "h:", "/", "", ""], None, None, Some("h"), Ok(None))),
    ),
    (
        "javascript:alert(1)",
        Ok((
            ["javascript", "", "alert(1)", "", ""],
            None,
            None,
            None,
            Ok(None),
        )),
    ),
    (
        "//x/y",
        Ok((["", "x", "/y", "", ""], None, None, Some("x"), Ok(None))),
    ),
    ("x", Ok((["", "", "x", "", ""], None, None, None, Ok(None)))),
    ("", Ok((["", "", "", "", ""], None, None, None, Ok(None)))),
    (
        "http://a\u{9}b\u{a}c/\u{d}",
        Ok((
            ["http", "abc", "/", "", ""],
            None,
            None,
            Some("abc"),
            Ok(None),
        )),
    ),
    (
        "http:/x",
        Ok((["http", "", "/x", "", ""], None, None, None, Ok(None))),
    ),
    (
        "http://\u{2100}/",
        Err("netloc '\u{2100}' contains invalid characters under NFKC normalization"),
    ),
    (
        "http://ex\u{2100}ample.com/",
        Err("netloc 'ex\u{2100}ample.com' contains invalid characters under NFKC normalization"),
    ),
    (
        "http://EXAMPLE.Com./",
        Ok((
            ["http", "EXAMPLE.Com.", "/", "", ""],
            None,
            None,
            Some("example.com."),
            Ok(None),
        )),
    ),
    (
        "https://[FE80::1%25eTh0]:1/",
        Ok((
            ["https", "[FE80::1%25eTh0]:1", "/", "", ""],
            None,
            None,
            Some("fe80::1%25eTh0"),
            Ok(Some(1)),
        )),
    ),
    (
        "http://u@h",
        Ok((
            ["http", "u@h", "", "", ""],
            Some("u"),
            None,
            Some("h"),
            Ok(None),
        )),
    ),
    (
        "http://:@h:",
        Ok((
            ["http", ":@h:", "", "", ""],
            Some(""),
            Some(""),
            Some("h"),
            Ok(None),
        )),
    ),
    (
        "http://@/",
        Ok((["http", "@", "/", "", ""], Some(""), None, None, Ok(None))),
    ),
    (
        "a:b",
        Ok((["a", "", "b", "", ""], None, None, None, Ok(None))),
    ),
    (
        "1a:b",
        Ok((["", "", "1a:b", "", ""], None, None, None, Ok(None))),
    ),
    (
        "a1+.-:b",
        Ok((["a1+.-", "", "b", "", ""], None, None, None, Ok(None))),
    ),
    (
        "http://x?y#z?w",
        Ok((
            ["http", "x", "", "y", "z?w"],
            None,
            None,
            Some("x"),
            Ok(None),
        )),
    ),
    (
        "mailto:x@y",
        Ok((["mailto", "", "x@y", "", ""], None, None, None, Ok(None))),
    ),
    (
        "http://\u{4e2d}\u{6587}.example/\u{8def}?\u{67e5}=1#\u{7247}",
        Ok((
            [
                "http",
                "\u{4e2d}\u{6587}.example",
                "/\u{8def}",
                "\u{67e5}=1",
                "\u{7247}",
            ],
            None,
            None,
            Some("\u{4e2d}\u{6587}.example"),
            Ok(None),
        )),
    ),
    (
        "http://x:80:90/",
        Ok((
            ["http", "x:80:90", "/", "", ""],
            None,
            None,
            Some("x"),
            Err("Port could not be cast to integer value as '80:90'"),
        )),
    ),
    (
        "http://[::1]x:5/",
        Ok((
            ["http", "[::1]x:5", "/", "", ""],
            None,
            None,
            Some("::1"),
            Ok(Some(5)),
        )),
    ),
    (
        "http://a@b@c:7/",
        Ok((
            ["http", "a@b@c:7", "/", "", ""],
            Some("a@b"),
            None,
            Some("c"),
            Ok(Some(7)),
        )),
    ),
    (
        "HtTpS://H/",
        Ok((["https", "H", "/", "", ""], None, None, Some("h"), Ok(None))),
    ),
    (
        "http://h:99999999999999999999/",
        Ok((
            ["http", "h:99999999999999999999", "/", "", ""],
            None,
            None,
            Some("h"),
            Err("Port out of range 0-65535"),
        )),
    ),
    (
        "http://h:+80/",
        Ok((
            ["http", "h:+80", "/", "", ""],
            None,
            None,
            Some("h"),
            Ok(Some(80)),
        )),
    ),
    (
        " http://x/",
        Ok((["", "", " http://x/", "", ""], None, None, None, Ok(None))),
    ),
    (
        "http:x",
        Ok((["http", "", "x", "", ""], None, None, None, Ok(None))),
    ),
    (
        "http://x#a#b",
        Ok((
            ["http", "x", "", "", "a#b"],
            None,
            None,
            Some("x"),
            Ok(None),
        )),
    ),
    (
        "http://[v1.x]/",
        Ok((
            ["http", "[v1.x]", "/", "", ""],
            None,
            None,
            Some("v1.x"),
            Ok(None),
        )),
    ),
    (
        "http://h:\u{661}\u{662}/",
        Ok((
            ["http", "h:\u{661}\u{662}", "/", "", ""],
            None,
            None,
            Some("h"),
            Ok(Some(12)),
        )),
    ),
    (
        "http://\u{c9}.example/",
        Ok((
            ["http", "\u{c9}.example", "/", "", ""],
            None,
            None,
            Some("\u{e9}.example"),
            Ok(None),
        )),
    ),
];

const URLJOINS: &[(&str, &str, Result<&str, &str>)] = &[
    ("http://a/b/c/d;p?q", "g", Ok("http://a/b/c/g")),
    ("http://a/b/c/d;p?q", "../../g", Ok("http://a/g")),
    ("http://a/b/c/d;p?q", "../../../../g", Ok("http://a/g")),
    ("http://a/b/c/d;p?q", "/./g", Ok("http://a/g")),
    ("http://a/b/c/d;p?q", "?y", Ok("http://a/b/c/d;p?y")),
    ("http://a/b/c/d;p?q", "#s", Ok("http://a/b/c/d;p?q#s")),
    ("http://a/b/c/d;p?q", ";x", Ok("http://a/b/c/;x")),
    ("http://a/b/c/d;p?q", ".", Ok("http://a/b/c/")),
    ("http://a/b/c/d;p?q", "..", Ok("http://a/b/")),
    ("http://a/b/c/d;p?q", "g/./h", Ok("http://a/b/c/g/h")),
    ("http://a/b/c/d;p?q", "//g", Ok("http://g")),
    ("http://a/b/c/d;p?q", "https://x/y", Ok("https://x/y")),
    ("http://a/b/c/d;p?q", "ftp://x/y", Ok("ftp://x/y")),
    (
        "http://127.0.0.1:9/away",
        "/next?a=1",
        Ok("http://127.0.0.1:9/next?a=1"),
    ),
    (
        "http://127.0.0.1:9/a",
        "ftp://x.example/file",
        Ok("ftp://x.example/file"),
    ),
    ("http://127.0.0.1:9/a", "http:g", Ok("http://127.0.0.1:9/g")),
    ("http://127.0.0.1:9/a/b", "", Ok("http://127.0.0.1:9/a/b")),
    ("", "x", Ok("x")),
    ("http://a/b", "//[::1", Err("Invalid IPv6 URL")),
    ("http://a/b//c", "d", Ok("http://a/b/d")),
    ("http://a", "b", Ok("http://a/b")),
    ("http://a/b/", "../../..", Ok("http://a/")),
    ("http://a/", "http://b", Ok("http://b")),
    ("http://a/b?q", "g?y/./x", Ok("http://a/g?y/./x")),
];

const QUOTES: &[(&str, &str, &str)] = &[
    (
        "/\u{5e94}\u{7528}/\u{9875}",
        "/%:@!$&'()*+,;=~-._",
        "/%E5%BA%94%E7%94%A8/%E9%A1%B5",
    ),
    (
        "q=\u{4e2d}\u{6587}&x=1%20y",
        "/%:@!$&'()*+,;=~-._?",
        "q=%E4%B8%AD%E6%96%87&x=1%20y",
    ),
    ("a b", "/", "a%20b"),
    ("", "/", ""),
    ("~_.-", "", "~_.-"),
    ("\u{0}\u{7f}\u{80}\u{ff}", "/", "%00%7F%C2%80%C3%BF"),
    ("#[]", "#", "#%5B%5D"),
    ("\u{1f600}", "", "%F0%9F%98%80"),
];

const IPS: &[(
    &str,
    Option<(u8, u128, bool, bool, Option<u128>, [bool; 6])>,
)] = &[
    (
        "127.0.0.1",
        Some((
            4,
            2130706433,
            true,
            false,
            None,
            [false, false, false, false, false, false],
        )),
    ),
    (
        "127.255.255.254",
        Some((
            4,
            2147483646,
            true,
            false,
            None,
            [false, false, false, false, false, false],
        )),
    ),
    ("127.000.0.1", None),
    ("127.1", None),
    ("2130706433", None),
    ("0x7f.1", None),
    ("1.2.3.4.", None),
    (" 1.2.3.4", None),
    ("1.2.3.256", None),
    (
        "::1",
        Some((
            6,
            1,
            true,
            false,
            None,
            [false, false, false, false, false, false],
        )),
    ),
    (
        "::",
        Some((
            6,
            0,
            false,
            false,
            None,
            [false, false, false, false, false, false],
        )),
    ),
    (
        "::ffff:127.0.0.1",
        Some((
            6,
            281472812449793,
            false,
            false,
            Some(2130706433),
            [false, false, false, false, false, false],
        )),
    ),
    (
        "::ffff:8.8.8.8",
        Some((
            6,
            281470816487432,
            false,
            false,
            Some(134744072),
            [false, false, false, false, false, false],
        )),
    ),
    (
        "::ffff:7f00:1",
        Some((
            6,
            281472812449793,
            false,
            false,
            Some(2130706433),
            [false, false, false, false, false, false],
        )),
    ),
    (
        "fe80::1",
        Some((
            6,
            338288524927261089654018896841347694593,
            false,
            true,
            None,
            [false, false, false, false, false, false],
        )),
    ),
    (
        "fe80::1%en0",
        Some((
            6,
            338288524927261089654018896841347694593,
            false,
            true,
            None,
            [false, false, false, false, false, false],
        )),
    ),
    ("fe80::1%", None),
    ("fe80::1%a%b", None),
    (
        "febf::1",
        Some((
            6,
            338615639629348783794616318110088560641,
            false,
            true,
            None,
            [false, false, false, false, false, false],
        )),
    ),
    (
        "fec0::1",
        Some((
            6,
            338620831926207318622244848606417780737,
            false,
            false,
            None,
            [false, false, false, false, false, false],
        )),
    ),
    (
        "169.254.7.7",
        Some((
            4,
            2851997447,
            false,
            true,
            None,
            [false, false, false, false, false, false],
        )),
    ),
    (
        "10.0.0.5",
        Some((
            4,
            167772165,
            false,
            false,
            None,
            [true, false, false, false, false, false],
        )),
    ),
    (
        "100.64.3.2",
        Some((
            4,
            1681916674,
            false,
            false,
            None,
            [false, false, false, false, true, false],
        )),
    ),
    (
        "fd00::7",
        Some((
            6,
            336294682933583715844663186250927177735,
            false,
            false,
            None,
            [false, false, false, true, false, false],
        )),
    ),
    (
        "fd7a:115c:a1e0::1",
        Some((
            6,
            336928495290377064170890405512231256065,
            false,
            false,
            None,
            [false, false, false, true, false, true],
        )),
    ),
    ("1::2::3", None),
    (":1::2", None),
    ("1::2:", None),
    (
        "1:2:3:4:5:6:7:8",
        Some((
            6,
            5192455318486707404433266433261576,
            false,
            false,
            None,
            [false, false, false, false, false, false],
        )),
    ),
    ("1:2:3:4:5:6:7:8:9", None),
    (
        "1:2:3:4:5:6:7::",
        Some((
            6,
            5192455318486707404433266433261568,
            false,
            false,
            None,
            [false, false, false, false, false, false],
        )),
    ),
    (
        "::1:2:3:4:5:6:7",
        Some((
            6,
            79230580421244924994404089863,
            false,
            false,
            None,
            [false, false, false, false, false, false],
        )),
    ),
    ("1:2:3:4:5:6::7:8", None),
    ("12345::1", None),
    ("g::1", None),
    (
        "::1.2.3.4",
        Some((
            6,
            16909060,
            false,
            false,
            None,
            [false, false, false, false, false, false],
        )),
    ),
    ("::1.2.3", None),
    (
        "1:2:3:4:5:6:1.2.3.4",
        Some((
            6,
            5192455318486707404433266449711876,
            false,
            false,
            None,
            [false, false, false, false, false, false],
        )),
    ),
    ("1:2:3:4:5:6:7:1.2.3.4", None),
    ("\u{661}.2.3.4", None),
    ("", None),
    ("1.2.3.4/32", None),
    ("localhost", None),
    ("[::1]", None),
    (
        "0.0.0.0",
        Some((
            4,
            0,
            false,
            false,
            None,
            [false, false, false, false, false, false],
        )),
    ),
    (
        "::ffff:0.0.0.0",
        Some((
            6,
            281470681743360,
            false,
            false,
            Some(0),
            [false, false, false, false, false, false],
        )),
    ),
    (
        "192.168.1.5",
        Some((
            4,
            3232235781,
            false,
            false,
            None,
            [false, false, true, false, false, false],
        )),
    ),
    (
        "172.31.255.255",
        Some((
            4,
            2887778303,
            false,
            false,
            None,
            [false, true, false, false, false, false],
        )),
    ),
    (
        "172.32.0.0",
        Some((
            4,
            2887778304,
            false,
            false,
            None,
            [false, false, false, false, false, false],
        )),
    ),
];

const NETS: &[&str] = &[
    "10.0.0.0/8",
    "172.16.0.0/12",
    "192.168.0.0/16",
    "fc00::/7",
    "100.64.0.0/10",
    "fd7a:115c:a1e0::/48",
];

const IDNAS: &[(&str, Result<&str, &str>)] = &[
    ("", Ok("")),
    ("example.com", Ok("example.com")),
    (
        "a..b",
        Err("encoding with 'idna' codec failed (UnicodeError: label empty or too long)"),
    ),
    ("a.", Ok("a.")),
    (
        ".a",
        Err("encoding with 'idna' codec failed (UnicodeError: label empty or too long)"),
    ),
    (
        "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx.y",
        Ok("xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx.y"),
    ),
    (
        "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx.y",
        Err("encoding with 'idna' codec failed (UnicodeError: label empty or too long)"),
    ),
    (
        "y.xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
        Err("encoding with 'idna' codec failed (UnicodeError: label too long)"),
    ),
    ("b\u{fc}cher.example", Ok("xn--bcher-kva.example")),
    (
        "\u{4e2d}\u{6587}.\u{4f8b}\u{5b50}",
        Ok("xn--fiq228c.xn--fsqu00a"),
    ),
    ("B\u{dc}CHER.EXAMPLE", Ok("xn--bcher-kva.EXAMPLE")),
    ("stra\u{df}e.de", Ok("strasse.de")),
    ("xn--abc.\u{e9}", Ok("xn--abc.xn--9ca")),
    ("a\u{3002}b\u{ff0e}\u{e9}\u{ff61}", Ok("a.b.xn--9ca.")),
    ("\u{e9}.", Ok("xn--9ca.")),
    (
        "\u{e9}..x",
        Err("encoding with 'idna' codec failed (UnicodeError: label empty or too long)"),
    ),
    ("caf\u{e9}\u{ad}", Ok("xn--caf-dma")),
    (
        "\u{627}\u{644}\u{639}\u{631}\u{628}\u{64a}\u{629}",
        Ok("xn--mgbcd4a2b0d2b"),
    ),
    (
        "\u{5d0}a",
        Err("encoding with 'idna' codec failed (UnicodeError: Violation of BIDI requirement 2)"),
    ),
    (
        "a\u{5d0}",
        Err("encoding with 'idna' codec failed (UnicodeError: Violation of BIDI requirement 2)"),
    ),
    (
        "\u{627}\u{661}",
        Err("encoding with 'idna' codec failed (UnicodeError: Violation of BIDI requirement 3)"),
    ),
    ("\u{2163}", Ok("iv")),
    ("\u{ff21}\u{ff22}", Ok("ab")),
    ("ex\u{2100}ample", Ok("exa/cample")),
    (
        "\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}",
        Err("encoding with 'idna' codec failed (UnicodeError: label empty or too long)"),
    ),
    ("a\u{3000}b", Ok("a b")),
    (
        "\u{e0001}x\u{e9}",
        Err("encoding with 'idna' codec failed (UnicodeError: Invalid character '\\U000e0001')"),
    ),
    (
        "\u{440}\u{43e}\u{441}\u{441}\u{438}\u{44f}.\u{440}\u{444}",
        Ok("xn--h1alffa9f.xn--p1ai"),
    ),
    ("\u{d55c}\u{ad6d}", Ok("xn--3e0b707e")),
    ("fa\u{df}a\u{308}", Ok("xn--fass-ooa")),
];

#[test]
fn a_string_s_repr_is_python_s_on_every_kind_of_character() {
    for (s, want) in REPR {
        assert_eq!(repr_str(s), *want, "{s:?}");
    }
}

#[test]
fn str_and_str_or_nothing_of_a_value_are_python_s() {
    for (j, s, t) in TEXT {
        let v: Value = serde_json::from_str(j).unwrap();
        assert_eq!(
            (py_str(&v), text(&v)),
            (s.to_string(), t.to_string()),
            "{j}"
        );
    }
}

#[test]
fn two_values_are_equal_where_python_says_so() {
    for (a, b, want) in EQ {
        let (a, b): (Value, Value) = (
            serde_json::from_str(a).unwrap(),
            serde_json::from_str(b).unwrap(),
        );
        assert_eq!(eq(&a, &b), *want, "{a} == {b}");
        assert_eq!(eq(&b, &a), *want, "{b} == {a}");
    }
}

#[test]
fn int_of_a_word_is_python_s() {
    for (s, want) in INTS {
        let got = int_str(s).map_err(|e| e.to_string());
        assert_eq!(got, want.map_err(str::to_string), "{s:?}");
        assert_eq!(py_int(s), want.ok(), "{s:?}");
    }
}

#[test]
fn json_is_read_as_python_reads_it_and_refused_in_its_words() {
    for (s, replace, drop, as_bytes) in LOADS {
        let got = loads(s).map(|v| dumps(&v, true)).map_err(|e| e.to_string());
        assert_eq!(
            got,
            replace.map(str::to_string).map_err(str::to_string),
            "{s:?}"
        );
        if let Ok(drop) = drop {
            assert_eq!(
                dumps(&loads_as(s, Lone::Drop).unwrap(), true),
                *drop,
                "{s:?}"
            );
        }
        let got = loads_bytes(s.as_bytes())
            .map(|v| dumps(&v, true))
            .map_err(|e| e.to_string());
        assert_eq!(
            got,
            as_bytes.map(str::to_string).map_err(str::to_string),
            "{s:?} (bytes)"
        );
    }
}

#[test]
fn clip_cuts_as_the_python_s_clip_cuts() {
    for (s, n, want) in CLIP {
        assert_eq!(crate::clip(s, *n), *want, "{s:?} {n}");
    }
}

#[test]
fn a_template_is_filled_as_str_format_fills_it_by_python() {
    for (t, args, want) in FORMAT {
        assert_eq!(format(t, args), *want, "{t:?}");
    }
}

#[test]
fn a_path_relative_to_another_is_python_s() {
    for (p, s, want) in RELPATH {
        assert_eq!(relpath(p, s), *want, "{p} from {s}");
    }
}

#[test]
fn a_float_s_repr_is_python_s() {
    for (f, want) in FLOATS {
        assert_eq!(float_repr(*f), *want, "{f:e}");
    }
}

#[test]
fn lines_words_and_ends_are_python_s() {
    for (s, lines, words, stripped) in LINES {
        assert_eq!(splitlines(s), *lines, "{s:?}");
        assert_eq!(split(s), *words, "{s:?}");
        assert_eq!(strip(s), *stripped, "{s:?}");
    }
}

#[test]
fn an_address_is_cut_as_urlsplit_cuts_it() {
    for (u, want) in URLS {
        let got = urlsplit(u).map(|s| {
            let parts = [
                s.scheme.clone(),
                s.netloc.clone(),
                s.path.clone(),
                s.query.clone(),
                s.fragment.clone(),
            ];
            (parts, s.username(), s.password(), s.hostname(), s.port())
        });
        let want = want
            .map(|(p, user, pw, host, port)| {
                (
                    p.map(str::to_string),
                    user.map(str::to_string),
                    pw.map(str::to_string),
                    host.map(str::to_string),
                    port.map_err(str::to_string),
                )
            })
            .map_err(str::to_string);
        assert_eq!(got, want, "{u:?}");
    }
}

#[test]
fn an_address_is_read_against_another_and_quoted_as_urllib_does() {
    for (b, u, want) in URLJOINS {
        assert_eq!(
            urljoin(b, u),
            want.map(str::to_string).map_err(str::to_string),
            "{b:?} {u:?}"
        );
    }
    for (s, safe, want) in QUOTES {
        assert_eq!(url_quote(s, safe), *want, "{s:?}");
    }
}

#[test]
fn an_address_by_number_is_read_and_judged_as_ipaddress_does() {
    let nets: Vec<Net> = NETS.iter().map(|n| net(n)).collect();
    for (a, want) in IPS {
        let got = Ip::parse(a).map(|ip| {
            let within: Vec<bool> = nets.iter().map(|n| ip.within(*n)).collect();
            (
                ip.version,
                ip.int,
                ip.is_loopback(),
                ip.is_link_local(),
                ip.ipv4_mapped().map(|m| m.int),
                within,
            )
        });
        let want = want.map(|(v, i, l, ll, m, w)| (v, i, l, ll, m, w.to_vec()));
        assert_eq!(got, want, "{a:?}");
    }
}

#[test]
fn a_name_is_written_for_the_network_as_the_idna_codec_writes_it() {
    for (n, want) in IDNAS {
        assert_eq!(
            idna_encode(n),
            want.map(str::to_string).map_err(str::to_string),
            "{n:?}"
        );
    }
}

#[test]
fn a_path_s_extension_is_python_s() {
    for (p, root, ext) in SPLITEXT {
        assert_eq!(splitext(p), (root.to_string(), ext.to_string()), "{p:?}");
    }
}

#[test]
fn an_address_is_unquoted_as_urllib_does() {
    for (s, replaced, passed) in UNQUOTES {
        assert_eq!(unquote(s), *replaced, "{s:?}");
        let passed = match passed {
            Ok(t) => Unquoted::Text(t.to_string()),
            Err("lone") => Unquoted::Lone,
            Err(_) => Unquoted::Raises,
        };
        assert_eq!(unquote_surrogatepass(s), passed, "{s:?} (surrogatepass)");
    }
}

#[test]
fn a_file_s_type_is_what_mimetypes_says() {
    let plain = mime::Db::defaults();
    let mut more = mime::Db::defaults();
    more.readfp(MIME_SAMPLE);
    for (p, a, b) in MIMES {
        assert_eq!(plain.guess_type(p).as_deref(), *a, "{p:?}");
        assert_eq!(
            more.guess_type(p).as_deref(),
            *b,
            "{p:?} (with a file read)"
        );
    }
}

#[test]
fn a_date_is_read_as_email_utils_reads_it() {
    for (s, want) in DATES {
        assert_eq!(parsedate_to_datetime(s), *want, "{s:?}");
    }
}
