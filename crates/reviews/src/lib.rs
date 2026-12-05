//! Looking back: the reports of a day, a week, a month and a year, written from the record. A port of `review.py` (in
//! `review`), with the Python's own ways of reading and writing values that it leans on (in `py`).
//!
//! Its table (`reviews`) and the record's reading of what was said are the Book's (`sturnus_store`); a model is
//! asked through closures given to `Reviews`, as in the Python.

pub mod py;
pub mod review;

pub use review::*;

#[cfg(test)]
mod tests {
    #[test]
    fn the_reports_are_shared_among_threads() {
        // (the page's threads ask and read, the summaries' thread writes)
        fn shared<T: Send + Sync>() {}
        shared::<super::Reviews>();
    }
}
