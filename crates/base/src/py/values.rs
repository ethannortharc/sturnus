//! Values as Python has them: when one counts as true, when two are equal, what is a number and an int, what
//! iterating one gives, `d.get(k)`, `a or b`, `int()` of a value, and the errors Python raises where a value is not
//! what an operation takes (`x[k]`, `str.join`, `in`, `<=`).

use anyhow::Result;
use serde_json::{Map, Value};

use super::errors::raise;
use super::repr::repr_str;
use super::text::{float_of, int_str};

/// A Python dict as JSON has it: the keys in the order they were put in.
pub type Obj = Map<String, Value>;

/// A row of the record as the Python's `dict(row)`: column name to value, in the query's order.
pub type Row = Map<String, Value>;

/// None, for what is not there.
pub static NULL: Value = Value::Null;

/// `d.get(k)`: the value, or None when there is no such key (or `d` is no dict).
pub fn get<'a>(d: &'a Value, k: &str) -> &'a Value {
    d.get(k).unwrap_or(&NULL)
}

/// `d.get(k)` of a dict (a row of the record, a JSON object).
pub fn at<'a>(r: &'a Row, k: &str) -> &'a Value {
    r.get(k).unwrap_or(&NULL)
}

/// `bool(v)`: None, False, 0, '' and empty lists and dicts are false.
pub fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

/// `if d.get(k):`
pub fn truthy_opt(v: Option<&Value>) -> bool {
    v.is_some_and(truthy)
}

/// `a or b`.
pub fn or(a: &Value, b: impl Into<Value>) -> Value {
    if truthy(a) { a.clone() } else { b.into() }
}

/// `a or b` of two values held elsewhere: A when it is true, else B.
pub fn or_ref<'a>(a: &'a Value, b: &'a Value) -> &'a Value {
    if truthy(a) { a } else { b }
}

/// The number a value is to Python's arithmetic and comparisons (`isinstance(x, (int, float))`, True as 1); None for
/// what is no number.
pub fn num(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::Bool(b) => Some(f64::from(u8::from(*b))),
        _ => None,
    }
}

/// `(v or 0)` as a number.
pub fn num0(v: &Value) -> f64 {
    num(v).unwrap_or(0.0)
}

/// `isinstance(x, (int, float)) and not isinstance(x, bool)`, as a number.
pub fn plain_num(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        _ => None,
    }
}

/// `isinstance(x, int)` (a bool too), as an integer.
pub fn as_int(v: &Value) -> Option<i64> {
    match v {
        Value::Number(n) if !n.is_f64() => n.as_i64(),
        Value::Bool(b) => Some(i64::from(*b)),
        _ => None,
    }
}

/// `isinstance(v, (int, float)) and not isinstance(v, bool)`.
pub fn is_num(v: &Value) -> bool {
    v.is_number()
}

/// `isinstance(v, int) and not isinstance(v, bool)`.
pub fn is_int(v: &Value) -> bool {
    matches!(v, Value::Number(n) if !n.is_f64())
}

/// `int(v or 0)`: a float cut toward zero, True as 1, a string read as `int()` reads it (what is no number at all, 0).
pub fn int(v: &Value) -> i64 {
    match v {
        Value::Number(n) => n
            .as_i64()
            .unwrap_or_else(|| n.as_f64().map_or(0, |f| f as i64)),
        Value::Bool(b) => i64::from(*b),
        Value::String(s) => int_str(s).unwrap_or(0),
        _ => 0,
    }
}

/// `int(v)` of a value read from JSON, or None where Python raises: a float cut toward zero, True as 1, a word read as
/// `int()` reads one; None for None, a list, a dict, a word that is no number, a float that is no finite number.
pub fn int_of(v: &Value) -> Option<i64> {
    match v {
        Value::Bool(b) => Some(i64::from(*b)),
        Value::Number(n) => match (n.as_i64(), n.as_u64(), n.as_f64()) {
            (Some(i), _, _) => Some(i),
            (None, Some(_), _) => Some(i64::MAX),
            (None, None, Some(f)) if f.is_finite() => Some(f.trunc() as i64),
            _ => None,
        },
        Value::String(s) => int_str(s).ok(),
        _ => None,
    }
}

/// `int(v or default)` of a value read from JSON (a workflow's numbers): what Python's `int()` refuses raises as it
/// would.
pub fn int_or(v: Option<&Value>, default: i64) -> Result<i64> {
    let v = match v {
        Some(v) if truthy(v) => v,
        _ => return Ok(default),
    };
    match v {
        Value::Bool(b) => Ok(i64::from(*b)),
        Value::Number(n) => match (n.as_i64(), n.as_u64(), n.as_f64()) {
            (Some(i), _, _) => Ok(i),
            (None, Some(_), _) => Ok(i64::MAX),
            (None, None, Some(f)) if f.is_nan() => {
                Err(raise("ValueError", "cannot convert float NaN to integer"))
            }
            (None, None, Some(f)) if f.is_infinite() => Err(raise(
                "OverflowError",
                "cannot convert float infinity to integer",
            )),
            (None, None, Some(f)) => Ok(f.trunc() as i64),
            _ => Ok(default),
        },
        Value::String(s) => int_str(s),
        Value::Array(_) => Err(raise(
            "TypeError",
            "int() argument must be a string, a bytes-like object or a number, not 'list'",
        )),
        Value::Object(_) => Err(raise(
            "TypeError",
            "int() argument must be a string, a bytes-like object or a number, not 'dict'",
        )),
        Value::Null => Ok(default),
    }
}

/// `float(v)` of a value read from JSON: a number as it is (True 1.0), a word read as `float()` reads one; what Python
/// refuses raises as it would (ValueError for a word that is no number, TypeError for None, a list, a dict).
pub fn float(v: &Value) -> Result<f64> {
    match v {
        Value::Bool(b) => Ok(f64::from(u8::from(*b))),
        Value::Number(n) => Ok(n.as_f64().unwrap_or(0.0)),
        Value::String(s) => float_of(s).ok_or_else(|| {
            raise(
                "ValueError",
                format!("could not convert string to float: {}", repr_str(s)),
            )
        }),
        other => Err(raise(
            "TypeError",
            format!(
                "float() argument must be a string or a number, not '{}'",
                py_type(other)
            ),
        )),
    }
}

/// `a == b` as Python has it: 1, 1.0 and True are equal; two ints exactly, however large; lists and dicts by their
/// items, a dict whatever the order of its keys.
pub fn eq(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(_) | Value::Bool(_), Value::Number(_) | Value::Bool(_)) => {
            let whole = |v: &Value| match v {
                Value::Number(n) if !n.is_f64() => n
                    .as_i64()
                    .map(i128::from)
                    .or_else(|| n.as_u64().map(i128::from)),
                Value::Bool(b) => Some(i128::from(*b)),
                _ => None,
            };
            match (whole(a), whole(b)) {
                (Some(x), Some(y)) => x == y,
                _ => num(a) == num(b),
            }
        }
        (Value::Array(x), Value::Array(y)) => {
            x.len() == y.len() && x.iter().zip(y).all(|(a, b)| eq(a, b))
        }
        (Value::Object(x), Value::Object(y)) => {
            x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| eq(v, w)))
        }
        _ => a == b,
    }
}

/// `eq` of two that may be absent (`d.get(k) == e.get(k)`, None for absent).
pub fn eq_opt(a: Option<&Value>, b: Option<&Value>) -> bool {
    eq(a.unwrap_or(&NULL), b.unwrap_or(&NULL))
}

/// `max(a, b)` of two numbers: the first when they are equal, as Python's `max` gives it.
pub fn max(a: &Value, b: &Value) -> Value {
    if num0(b) > num0(a) {
        b.clone()
    } else {
        a.clone()
    }
}

/// `min(a, b)` of two numbers: the first when they are equal, as Python's `min` gives it.
pub fn min(a: &Value, b: &Value) -> Value {
    if num0(b) < num0(a) {
        b.clone()
    } else {
        a.clone()
    }
}

/// `len(v)` of what has a length (a list, a dict, a string by its characters); 0 for what has none.
pub fn pylen(v: &Value) -> usize {
    match v {
        Value::Array(a) => a.len(),
        Value::Object(o) => o.len(),
        Value::String(s) => s.chars().count(),
        _ => 0,
    }
}

/// `type(v).__name__` of a value read from JSON.
pub fn py_type(v: &Value) -> &'static str {
    match v {
        Value::Null => "NoneType",
        Value::Bool(_) => "bool",
        Value::Number(n) if n.is_f64() => "float",
        Value::Number(_) => "int",
        Value::String(_) => "str",
        Value::Array(_) => "list",
        Value::Object(_) => "dict",
    }
}

/// `for x in v`: a list's items, a dict's keys, a string's characters; TypeError for what cannot be gone through.
pub fn iterate(v: &Value) -> Result<Vec<Value>> {
    match v {
        Value::Array(a) => Ok(a.clone()),
        Value::Object(o) => Ok(o.keys().map(|k| Value::String(k.clone())).collect()),
        Value::String(s) => Ok(s.chars().map(|c| Value::String(c.to_string())).collect()),
        other => Err(raise(
            "TypeError",
            format!("'{}' object is not iterable", py_type(other)),
        )),
    }
}

/// `list(v or [])`: what iterating a value gives in Python: a list's items, a string's characters, a dict's keys.
/// (A number cannot be iterated: the Python fails there; here it gives nothing.)
pub fn items(v: &Value) -> Vec<Value> {
    iterate(v).unwrap_or_default()
}

/// `x[k]` of a dict: KeyError when it has no such key; TypeError when X is no dict.
pub fn item<'a>(x: &'a Value, k: &str) -> Result<&'a Value> {
    match x {
        Value::Object(o) => o.get(k).ok_or_else(|| raise("KeyError", repr_str(k))),
        Value::String(_) => Err(raise("TypeError", "string indices must be integers")),
        Value::Array(_) => Err(raise(
            "TypeError",
            "list indices must be integers or slices, not str",
        )),
        other => Err(raise(
            "TypeError",
            format!("'{}' object is not subscriptable", py_type(other)),
        )),
    }
}

/// `sep.join(v)`.
pub fn join(sep: &str, v: &Value) -> Result<String> {
    let items = match v {
        Value::Null | Value::Bool(_) | Value::Number(_) => {
            return Err(raise("TypeError", "can only join an iterable"));
        }
        other => iterate(other)?,
    };
    join_all(sep, &items)
}

/// `sep.join(items)` of values that are to be strings.
pub fn join_all(sep: &str, items: &[Value]) -> Result<String> {
    let mut out = Vec::with_capacity(items.len());
    for (i, x) in items.iter().enumerate() {
        match x {
            Value::String(s) => out.push(s.as_str()),
            other => {
                return Err(raise(
                    "TypeError",
                    format!(
                        "sequence item {i}: expected str instance, {} found",
                        py_type(other)
                    ),
                ));
            }
        }
    }
    Ok(out.join(sep))
}

/// `v in d` of a dict with the keys KEYS: TypeError for a value that cannot be a key (a list, a dict).
pub fn in_keys(v: &Value, keys: &[&str]) -> Result<bool> {
    match v {
        Value::Array(_) | Value::Object(_) => Err(raise(
            "TypeError",
            format!("unhashable type: '{}'", py_type(v)),
        )),
        Value::String(s) => Ok(keys.contains(&s.as_str())),
        _ => Ok(false),
    }
}

/// `a <= v` of a float A and V, for an ordering: the number V is (True 1); TypeError for one that is no number.
pub fn ordered(op: &str, v: &Value) -> Result<f64> {
    num(v).ok_or_else(|| {
        raise(
            "TypeError",
            format!(
                "'{op}' not supported between instances of 'float' and '{}'",
                py_type(v)
            ),
        )
    })
}

/// A dict's value by key, the dict made where it is missing (`d.setdefault(k, {})`).
pub fn obj<'a>(m: &'a mut Map<String, Value>, k: &str) -> &'a mut Map<String, Value> {
    let v = m
        .entry(k.to_string())
        .or_insert_with(|| Value::Object(Map::new()));
    if !v.is_object() {
        *v = Value::Object(Map::new());
    }
    v.as_object_mut().expect("an object")
}

/// `a // b` of two floats, as CPython works it out (`_float_div_mod`): from what `fmod` leaves, snapped to the nearest
/// whole number, so that a time just below a whole hour is in the hour before it, where `(a / b).floor()` can round up
/// into the next.
pub fn floordiv(vx: f64, wx: f64) -> f64 {
    let m = vx % wx; // (fmod)
    let mut div = (vx - m) / wx;
    if m != 0.0 && ((wx < 0.0) != (m < 0.0)) {
        div -= 1.0;
    }
    if div != 0.0 {
        let f = div.floor();
        if div - f > 0.5 { f + 1.0 } else { f }
    } else {
        0.0_f64.copysign(vx / wx)
    }
}

/// `v // n` of a value that is a number (`(t or 0) // 3600`): an int's floor exactly, a float's as Python works it
/// out; None for what is no number.
pub fn floordiv_of(v: &Value, n: i64) -> Option<Value> {
    match v {
        Value::Number(x) if !x.is_f64() && x.as_i64().is_some() => {
            Some(Value::from(x.as_i64()?.div_euclid(n)))
        }
        Value::Bool(b) => Some(Value::from(i64::from(*b).div_euclid(n))),
        _ => num(v).map(|f| Value::from(floordiv(f, n as f64))),
    }
}

#[cfg(test)]
mod tests {
    use crate::py::*;
    use serde_json::{Map, Value, json};

    #[test]
    fn a_float_is_floor_divided_as_cpython_does() {
        // (python3 -c "for a in (7200.0, 7199.999999999, -1.0, -0.5, 1764812345.25, 3600.0*470000-2.3e-7, -7200.0, 0.0, -0.0): print(repr(a // 3600))")
        let cases = [
            (7200.0, 2.0),
            (7199.999999999, 1.0),
            (-1.0, -1.0),
            (-0.5, -1.0),
            (1764812345.25, 490225.0),
            (3600.0 * 470000.0 - 2.3e-7, 469999.0),
            (-7200.0, -2.0),
            (0.0, 0.0),
        ];
        for (a, want) in cases {
            assert_eq!(floordiv(a, 3600.0), want, "{a}");
        }
        assert!(floordiv(-0.0, 3600.0).is_sign_negative());
        assert_eq!(
            float_repr(floordiv(1e308, 3600.0)),
            "2.777777777777778e+304"
        );
        // (an int exactly, a float as a float, True as 1; nothing for what is no number)
        assert_eq!(floordiv_of(&json!(-1), 3600), Some(json!(-1)));
        assert_eq!(floordiv_of(&json!(7199), 3600), Some(json!(1)));
        assert_eq!(floordiv_of(&json!(7200.5), 3600), Some(json!(2.0)));
        assert_eq!(floordiv_of(&json!(true), 3600), Some(json!(0)));
        assert_eq!(floordiv_of(&json!("7200"), 3600), None);
    }

    #[test]
    fn int_of_a_value_is_none_where_python_raises() {
        assert_eq!(int_of(&json!(" 80 ")), Some(80));
        assert_eq!(int_of(&json!("+1_2")), Some(12));
        assert_eq!(int_of(&json!("1__2")), None);
        assert_eq!(int_of(&json!("0x10")), None);
        assert_eq!(int_of(&json!("")), None);
        assert_eq!(int_of(&json!(80.9)), Some(80));
        assert_eq!(int_of(&json!(-3.5)), Some(-3));
        assert_eq!(int_of(&json!(0)), Some(0));
        assert_eq!(int_of(&json!(true)), Some(1));
        assert_eq!(int_of(&json!(null)), None);
        assert_eq!(int_of(&json!([1])), None);
        assert_eq!(int_of(&json!({"a": 1})), None);
    }

    #[test]
    fn truth_and_equality_are_python_s() {
        assert!(
            !truthy(&json!(0))
                && !truthy(&json!(0.0))
                && !truthy(&json!(""))
                && !truthy(&json!({}))
                && !truthy(&json!(null))
        );
        assert!(truthy(&json!(" ")) && truthy(&json!([0])) && truthy(&json!(-1)));
        assert!(
            eq(&json!(215), &json!(215.0))
                && eq(&json!(true), &json!(1))
                && !eq(&json!("1"), &json!(1))
        );
        assert!(eq(&json!([1, {"a": 2.0}]), &json!([1.0, {"a": 2}])));
        assert_eq!(text(&json!(3)), "3");
        assert_eq!(text(&json!(3.0)), "3.0");
        assert_eq!(text(&json!(null)), "");
        assert_eq!(strip("\x1c a \u{3000}"), "a");
        assert_eq!(int(&json!(70.9)), 70);
        assert_eq!(int(&json!(-70.9)), -70);
    }

    #[test]
    fn values_are_compared_and_shown_as_python_does() {
        assert!(
            eq(&json!(1), &json!(1.0))
                && eq(&json!(true), &json!(1))
                && !eq(&json!(1), &json!("1"))
        );
        assert!(eq(
            &json!({"a": [1, {"b": 2.0}], "c": null}),
            &json!({"c": null, "a": [1.0, {"b": 2}]})
        ));
        assert!(!eq(&json!({"a": 1}), &json!({"a": 1, "b": 2})));
        assert_eq!(py_str(&json!(null)), "None");
        assert_eq!(py_str(&json!(1.0)), "1.0");
        assert_eq!(py_str(&json!(7)), "7");
        assert_eq!(py_str(&json!(["a", 1, true])), "['a', 1, True]");
        assert_eq!(py_str(&json!({"k": "it's"})), "{'k': \"it's\"}");
        assert_eq!(repr_str("a\nb\x01"), "'a\\nb\\x01'");
        assert!(
            !truthy(&json!(0.0))
                && !truthy(&json!(""))
                && !truthy(&json!({}))
                && truthy(&json!([0]))
        );
        assert_eq!(py_int(" +12 "), Some(12));
        assert_eq!(py_int("1_000"), Some(1000));
        assert_eq!(py_int("-3"), Some(-3));
        assert!(
            py_int("1.0").is_none()
                && py_int("").is_none()
                && py_int("1__0").is_none()
                && py_int("_1").is_none()
        );
        assert_eq!(float_of(" 2.5 "), Some(2.5));
        assert_eq!(float_of("1_0.5"), Some(10.5));
        assert!(float_of("x").is_none() && float_of("").is_none());
    }

    #[test]
    fn two_ints_are_equal_only_when_they_are_the_same_int_however_large() {
        // (2**64 - 1 and 2**64 - 2 are one float, 2**64: as floats they would be equal)
        let (a, b) = (
            json!(18446744073709551615u64),
            json!(18446744073709551614u64),
        );
        assert!(!eq(&a, &b) && eq(&a, &a.clone()));
        assert!(!eq(&json!(-1), &json!(18446744073709551615u64)));
        assert!(eq(&json!(9007199254740993i64), &json!(9007199254740993u64)));
    }

    #[test]
    fn what_is_iterated_and_indexed_is_python_s() {
        assert_eq!(items(&json!("ab")), vec![json!("a"), json!("b")]);
        assert_eq!(
            items(&json!({"k": 1, "j": 2})),
            vec![json!("k"), json!("j")]
        );
        assert_eq!(items(&json!(5)), Vec::<Value>::new());
        assert_eq!(
            iterate(&json!(5)).unwrap_err().to_string(),
            "'int' object is not iterable"
        );
        assert_eq!(item(&json!({"a": 1}), "b").unwrap_err().to_string(), "'b'");
        assert_eq!(
            item(&json!(null), "b").unwrap_err().to_string(),
            "'NoneType' object is not subscriptable"
        );
        assert_eq!(join(", ", &json!(["a", "b"])).unwrap(), "a, b");
        assert_eq!(
            join(", ", &json!(["a", 1])).unwrap_err().to_string(),
            "sequence item 1: expected str instance, int found"
        );
        assert_eq!(
            join("", &json!(1)).unwrap_err().to_string(),
            "can only join an iterable"
        );
        assert_eq!(
            in_keys(&json!([]), &["a"]).unwrap_err().to_string(),
            "unhashable type: 'list'"
        );
        assert_eq!(
            ordered("<=", &json!("x")).unwrap_err().to_string(),
            "'<=' not supported between instances of 'float' and 'str'"
        );
        assert_eq!((pylen(&json!("一二")), pylen(&json!(3))), (2, 0));
        assert_eq!(
            (min(&json!(2), &json!(2.0)), max(&json!(2), &json!(2.0))),
            (json!(2), json!(2))
        );
        let mut m = Map::new();
        m.insert("k".into(), json!(1));
        obj(&mut m, "k").insert("x".into(), json!(2));
        assert_eq!(Value::Object(m), json!({"k": {"x": 2}}));
    }
}
