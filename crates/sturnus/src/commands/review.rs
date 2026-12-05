//! Looking back from the command line: `sturnus review` (`review_cmd` 9244). The reports are `sturnus_reviews`', given
//! the models and the tasks as the summaries' part gives them (`Hub::ask_of`, `Hub::search_of`, `tasks_between`).

use std::collections::HashSet;
use std::io::Write;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use anyhow::Result;
use sturnus_base::py::{self, json::INDENT1};
use sturnus_base::{Lang, now, tx, with_lang};
use sturnus_deck::summaries::{Hub, own_names, tasks_between};
use sturnus_reviews::{self as rv, Reviews};

use super::{World, failed, lang_of, say};

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `re.fullmatch(r'-?\d{1,3}', key)`: a number back from now. (`\d` is a decimal digit of any script, as `int()`
/// reads it.)
fn back(key: &str) -> bool {
    let digits = key.strip_prefix('-').unwrap_or(key);
    (1..=3).contains(&digits.chars().count()) && digits.chars().all(py::isdecimal)
}

/// sturnus review [day|week|month|year] [KEY] [--make] [--look] [--json]: a report on the command line. KEY as the
/// page's address has it (2026-11-28, 2026-W48, 2026-11, 2026), or a number back from now (-1: the one before this
/// one; the default, as this one is still running). --make writes it now if it is not there or is behind (its parts
/// first), --look also makes a week's look outside.
pub fn review_cmd(w: &World, a: &[String], out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let lang = lang_of(&w.config());
    with_lang(Some(lang), || match review(w, a, lang, out, err) {
        Ok(code) => code,
        Err(e) => failed(err, &e),
    })
}

fn review(
    w: &World,
    a: &[String],
    lang: Lang,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<i32> {
    let cfg = w.config();
    let lang = if lang == Lang::En { "en" } else { "zh" };
    let (flags, a): (Vec<&String>, Vec<&String>) = a.iter().partition(|x| x.starts_with("--"));
    let flag = |f: &str| flags.iter().any(|x| *x == f);
    let spanned = a.first().is_some_and(|x| rv::SPANS.contains(&x.as_str()));
    let span = if spanned { a[0].as_str() } else { "day" };
    let rest = if spanned { &a[1..] } else { &a[..] };
    let mut key = rest.first().map_or("-1".to_string(), |k| k.to_string());
    if back(&key) && !(span == "year" && key.chars().count() == 4) {
        let mut k = rv::key_at(span, now());
        for _ in 0..py::int_str(&key)?.unsigned_abs() {
            k = rv::step(span, &k, -1)?;
        }
        key = k;
    }
    if rv::days(span, &key).is_none() {
        say(out, &format!("no such {span}: {key}"));
        return Ok(2);
    }
    let book = Arc::new(w.book()?);
    let search = w
        .model
        .can_search("report")
        .then(|| Hub::search_of(&w.model));
    let tasks = w.tasks.clone();
    let between: rv::Tasks =
        Box::new(move |since, until| tasks_between(tasks.as_ref(), since, until));
    let rv = Reviews::new(
        book.clone(),
        Hub::ask_of(&w.model),
        search,
        Some(between),
        None,
    )?;
    if flag("--make") || flag("--look") {
        if !rv.has(span, &key)? {
            say(
                out,
                tx("这段时间没有记录。", "Nothing was said in this span."),
            );
            return Ok(1);
        }
        let how = if flag("--look") && span == "week" {
            "look"
        } else {
            ""
        };
        rv.want(span, &key, how);
        let own = own_names(&book, &[])?;
        let flows = rv::flows_of(&cfg, lang);
        loop {
            let Some(first) = lock(&rv.asked).first().cloned() else {
                break;
            };
            let what = rv
                .need(&first.0, &first.1, &HashSet::new())?
                .unwrap_or((first.0, first.1));
            say(err, &format!("… {} {}", what.0, what.1));
            rv.step(true, true, &flows, &own, rv::PER_DAY)?;
        }
        let errors = lock(&rv.errors);
        let mine = errors
            .get(&(span.to_string(), key.clone()))
            .filter(|e| !e.is_empty())
            .or_else(|| errors.get(&("look".to_string(), key.clone())))
            .filter(|e| !e.is_empty());
        if let Some(e) = mine {
            say(err, e);
            return Ok(1);
        }
    }
    let v = rv.view(span, &key)?;
    say(
        out,
        &if flag("--json") {
            py::dumps(&v, INDENT1)
        } else {
            rv::text_of(&v, lang)?
        },
    );
    Ok(0)
}
