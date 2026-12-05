//! What the Python does without saying is `sturnus_base::py`'s, given on from here; this crate's own is how a time
//! limit it was given is written back.

pub use sturnus_base::py::*;

/// A number of seconds as the Python writes the one it was given (an int as an int).
pub fn secs(t: f64) -> String {
    if t.fract() == 0.0 && t.abs() < 1e15 {
        format!("{}", t as i64)
    } else {
        float_repr(t)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seconds_are_written_as_the_python_was_given_them() {
        assert_eq!(secs(150.0), "150");
        assert_eq!(secs(1.5), "1.5");
    }
}
