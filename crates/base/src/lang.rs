//! The two languages the page and the agents are spoken to in.
//!
//! The language is that of the request being handled (the page sends it); with no request behind a piece of work, the
//! working language set for the agents. It is kept for the thread at work, as the Python keeps it.

use std::cell::Cell;
use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    Zh,
    En,
}

thread_local! {
    static REQ: Cell<Option<Lang>> = const { Cell::new(None) };
}
static WORK: AtomicU8 = AtomicU8::new(0);

/// The working language (what is used with no request behind the work): set from the settings.
pub fn set_work_lang(lang: Lang) {
    WORK.store(lang as u8, Ordering::Relaxed);
}

pub fn lang_now() -> Lang {
    REQ.with(|r| r.get())
        .unwrap_or(if WORK.load(Ordering::Relaxed) == Lang::En as u8 {
            Lang::En
        } else {
            Lang::Zh
        })
}

/// The words shown: Chinese or English, by the request's language (else the working language).
pub fn tx<'a>(zh: &'a str, en: &'a str) -> &'a str {
    if lang_now() == Lang::En { en } else { zh }
}

/// `f` done with the request's language set for this thread, and what was set before put back after.
pub fn with_lang<T>(lang: Option<Lang>, f: impl FnOnce() -> T) -> T {
    let was = REQ.with(|r| r.replace(lang));
    struct Back(Option<Lang>);
    impl Drop for Back {
        fn drop(&mut self) {
            REQ.with(|r| r.set(self.0));
        }
    }
    let _back = Back(was);
    f()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_request_s_language_holds_for_its_work_and_no_longer() {
        assert_eq!(tx("好", "ok"), "好");
        assert_eq!(with_lang(Some(Lang::En), || tx("好", "ok")), "ok");
        assert_eq!(
            with_lang(Some(Lang::En), || with_lang(Some(Lang::Zh), || tx(
                "好", "ok"
            ))),
            "好"
        );
        assert_eq!(tx("好", "ok"), "好");
    }
}
