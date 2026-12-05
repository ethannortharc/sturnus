//! What the Python does without saying is `sturnus_base::py`'s (with `sturnus_base::clip`), given on from here. What
//! is this crate's own: a model's reply read as matters.py reads it (a surrogate that stands alone left out, as its
//! readers' `.encode('utf-8', 'ignore')` leaves it), `clip` of any value, and the hashes and random names it makes.

use serde_json::Value;
use sha1::{Digest, Sha1};

pub use sturnus_base::clip;
pub use sturnus_base::py::*;

/// `json.loads(s)`, or None where it raises. Python takes a `\ud800` that stands alone into its string, and a reader
/// here then leaves it out, as `.encode('utf-8', 'ignore')` does.
pub fn loads(s: &str) -> Option<Value> {
    loads_as(s, Lone::Drop).ok()
}

/// `clip(v, n)` of any value: `str(v or '')` first.
pub fn clipv(v: &Value, n: usize) -> String {
    clip(&text(v), n)
}

/// `hashlib.sha1(s.encode()).hexdigest()`.
pub fn sha1_hex(s: &str) -> String {
    Sha1::digest(s.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// `os.urandom(n).hex()`.
pub fn urandom_hex(n: usize) -> anyhow::Result<String> {
    let mut b = vec![0u8; n];
    getrandom::fill(&mut b).map_err(|e| anyhow::anyhow!("no random bytes: {e}"))?;
    Ok(b.iter().map(|x| format!("{x:02x}")).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_reply_is_read_as_json_loads_reads_it() {
        assert_eq!(
            loads(r#"{"a": "half \ud800 a", "b": "🙂", "c": "\\ud800"}"#),
            Some(json!({"a": "half  a", "b": "🙂", "c": "\\ud800"}))
        );
        assert_eq!(loads(r#"{"a": 1, "a": 2}"#), Some(json!({"a": 2})));
        assert_eq!(loads("{not json"), None);
        assert_eq!(
            dumps(&json!({"a.md": ["x\r\n", "y"], "b": []}), json::INDENT1),
            "{\n \"a.md\": [\n  \"x\\r\\n\",\n  \"y\"\n ],\n \"b\": []\n}"
        );
        assert_eq!(dumps(&json!({}), json::INDENT1), "{}");
    }
}
