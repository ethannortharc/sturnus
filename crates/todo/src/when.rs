//! When a task is to be done, and which list that puts it on. No clock is read here: today is given.
//!
//! A day is a number, days since 1970-01-01 in the calendar of the wall; it is kept and sent as `YYYY-MM-DD`. A task has
//! a day, a week (kept as its Monday), or none. The lists are worked out from that alone (`at`); a task is never moved
//! from one to another by hand of the program.

use serde_json::{Value, json};
use sturnus_mail::zone::{civil_from_days, days_from_civil};

pub type Day = i64;

/// The days the list takes: 1970 to 2200 (a date typed wrong is refused, not kept for a thousand years).
const LAST: Day = 84_005;

pub fn weekday(d: Day) -> i64 {
    // (1970-01-01 was a Thursday; Monday is 0)
    (d + 3).rem_euclid(7)
}

pub fn monday(d: Day) -> Day {
    d - weekday(d)
}

pub fn text(d: Day) -> String {
    let (y, m, d) = civil_from_days(d);
    format!("{y:04}-{m:02}-{d:02}")
}

/// The day a text names, `YYYY-MM-DD` and a day there is.
pub fn day(s: &str) -> Option<Day> {
    let b = s.as_bytes();
    let shape = b.len() == 10
        && b.iter().enumerate().all(|(i, c)| match i {
            4 | 7 => *c == b'-',
            _ => c.is_ascii_digit(),
        });
    if !shape {
        return None;
    }
    let n = |r: std::ops::Range<usize>| s[r].parse::<i64>().ok();
    let d = days_from_civil(n(0..4)?, n(5..7)?, n(8..10)?);
    ((0..=LAST).contains(&d) && text(d) == s).then_some(d)
}

/// The days of the month D is in.
fn month_days(d: Day) -> i64 {
    let (y, m, _) = civil_from_days(d);
    let next = if m == 12 { (y + 1, 1) } else { (y, m + 1) };
    days_from_civil(next.0, next.1, 1) - days_from_civil(y, m, 1)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum When {
    #[default]
    None,
    Day(Day),
    /// The week that begins on this Monday.
    Week(Day),
}

impl When {
    pub fn day(self) -> Option<Day> {
        match self {
            When::None => None,
            When::Day(d) | When::Week(d) => Some(d),
        }
    }

    pub fn span(self) -> &'static str {
        match self {
            When::None => "",
            When::Day(_) => "day",
            When::Week(_) => "week",
        }
    }

    /// As it is kept and sent: the day as text ('' for none) and what it stands for.
    pub fn of(day_text: &str, span: &str) -> Option<When> {
        match span {
            "" => Some(When::None),
            "day" => day(day_text).map(When::Day),
            "week" => day(day_text).map(|d| When::Week(monday(d))),
            _ => None,
        }
    }

    pub fn text(self) -> String {
        self.day().map(text).unwrap_or_default()
    }

    /// In a word or two, as a session reads it.
    pub fn words(self, today: Day) -> String {
        const DAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
        match self {
            When::None => "no day".into(),
            When::Day(d) if d == today => "today".into(),
            When::Day(d) if d == today + 1 => "tomorrow".into(),
            When::Day(d) => format!("{} {}", DAYS[weekday(d) as usize], text(d)),
            When::Week(d) if d == monday(today) => "this week".into(),
            When::Week(d) if d == monday(today) + 7 => "next week".into(),
            When::Week(d) => format!("the week of {}", text(d)),
        }
    }
}

/// How often a task comes back.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Every {
    #[default]
    Once,
    Day,
    Weekday,
    Week,
    /// On this day of each month; on its last day where it has fewer.
    Month(i64),
}

impl Every {
    pub fn word(self) -> &'static str {
        match self {
            Every::Once => "",
            Every::Day => "day",
            Every::Weekday => "weekday",
            Every::Week => "week",
            Every::Month(_) => "month",
        }
    }

    /// The word W with the day of the month ON (1 to 31; of a month only).
    pub fn of(w: &str, on: i64) -> Option<Every> {
        Some(match w {
            "" => Every::Once,
            "day" => Every::Day,
            "weekday" => Every::Weekday,
            "week" => Every::Week,
            "month" if (1..=31).contains(&on) => Every::Month(on),
            _ => return None,
        })
    }

    pub fn on(self) -> i64 {
        match self {
            Every::Month(n) => n,
            _ => 0,
        }
    }

    /// The first day of it on or after D. (A week's goes by the weekday of the day it was set for, which `next` has.)
    pub fn first(self, d: Day) -> Day {
        match self {
            Every::Weekday => d + (0..3).find(|i| weekday(d + i) < 5).unwrap_or(0),
            Every::Month(on) => {
                let (y, m, day) = civil_from_days(d);
                let here = days_from_civil(y, m, 1) + on.min(month_days(d)) - 1;
                if day <= on.min(month_days(d)) {
                    here
                } else {
                    let n = days_from_civil(y, m, 1) + month_days(d);
                    n + on.min(month_days(n)) - 1
                }
            }
            _ => d,
        }
    }

    /// When it comes back once it was done: the first day of it after both the day it stood for and today. Days that were
    /// missed do not pile up; one done ahead of its day is not asked for again on that day.
    pub fn next(self, was: When, today: Day) -> When {
        let from = was.day().unwrap_or(today);
        let after = from.max(today);
        match (self, was) {
            (Every::Once, _) => When::None,
            (Every::Week, When::Week(d)) => When::Week(d + ((after - d) / 7 + 1) * 7),
            (Every::Week, _) => When::Day(from + ((after - from) / 7 + 1) * 7),
            _ => When::Day(self.first(after + 1)),
        }
    }

    pub fn words(self, was: When) -> String {
        const DAYS: [&str; 7] = [
            "Monday",
            "Tuesday",
            "Wednesday",
            "Thursday",
            "Friday",
            "Saturday",
            "Sunday",
        ];
        match (self, was) {
            (Every::Once, _) => String::new(),
            (Every::Day, _) => "every day".into(),
            (Every::Weekday, _) => "every weekday".into(),
            (Every::Week, When::Day(d)) => format!("every {}", DAYS[weekday(d) as usize]),
            (Every::Week, _) => "every week".into(),
            (Every::Month(n), _) => format!("on day {n} of every month"),
        }
    }
}

/// The lists.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum At {
    Today,
    Week,
    Later,
    /// One that comes back, and not before the end of the week (or every day, and not today).
    Again,
}

impl At {
    pub fn word(self) -> &'static str {
        match self {
            At::Today => "today",
            At::Week => "week",
            At::Later => "later",
            At::Again => "again",
        }
    }
}

/// The list a task is on today, and whether it was left over from a day (or a week) before.
pub fn at(when: When, every: Every, today: Day) -> (At, bool) {
    // (what comes every day is today's when it comes, whether or not yesterday's was done)
    let daily = matches!(every, Every::Day | Every::Weekday);
    match when {
        When::Day(d) if d <= today => (At::Today, d < today && !daily),
        When::Week(d) if d <= monday(today) => (At::Week, d < monday(today)),
        When::Day(d) if d < monday(today) + 7 && !daily => (At::Week, false),
        _ if every != Every::Once => (At::Again, false),
        _ => (At::Later, false),
    }
}

/// Where a press on 今天, 这周 or 以后 puts one.
pub fn moved(to: &str, today: Day) -> Option<When> {
    Some(match to {
        "today" => When::Day(today),
        "week" => When::Week(monday(today)),
        "later" => When::None,
        _ => return None,
    })
}

/// When, as a session writes it (`--when`): `today`, `tomorrow`, `week` (this one), `next-week`, `later`, or a day.
pub fn written(s: &str, today: Day) -> Option<When> {
    Some(match s {
        "today" => When::Day(today),
        "tomorrow" => When::Day(today + 1),
        "week" | "this-week" => When::Week(monday(today)),
        "next-week" => When::Week(monday(today) + 7),
        "later" | "none" => When::None,
        d => When::Day(day(d)?),
    })
}

pub fn json_of(when: When, every: Every) -> Value {
    json!({"day": when.text(), "span": when.span(), "every": every.word(), "on": every.on()})
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> Day {
        day(s).unwrap()
    }

    #[test]
    fn a_day_is_a_day_there_is() {
        assert_eq!(text(d("2026-12-25")), "2026-12-25");
        assert_eq!(weekday(d("2026-12-25")), 4);
        assert_eq!(text(monday(d("2026-12-27"))), "2026-12-21");
        assert_eq!(monday(d("2026-12-21")), d("2026-12-21"));
        for no in [
            "",
            "2026-02-29",
            "2026-13-01",
            "2026-1-01",
            "2026-01-32",
            "2026/01/01",
            "1969-12-31",
            "2500-01-01",
            "２026-01-0",
            "2026-01-011",
        ] {
            assert_eq!(day(no), None, "{no}");
        }
        assert_eq!(d("2024-02-29") + 1, d("2024-03-01"));
        assert_eq!(text(LAST), "2199-12-31");
    }

    #[test]
    fn what_comes_back_comes_after_today_and_after_its_day() {
        let friday = d("2026-12-25");
        let next = |e: Every, was: &str| e.next(When::Day(d(was)), friday).text();
        assert_eq!(next(Every::Day, "2026-12-25"), "2026-12-26");
        // (days missed do not pile up)
        assert_eq!(next(Every::Day, "2026-12-01"), "2026-12-26");
        assert_eq!(next(Every::Weekday, "2026-12-25"), "2026-12-28");
        assert_eq!(next(Every::Week, "2026-12-25"), "2027-01-01");
        assert_eq!(next(Every::Week, "2026-12-07"), "2026-12-28");
        // (done ahead: the next one is the week after)
        assert_eq!(next(Every::Week, "2026-12-26"), "2027-01-02");
        assert_eq!(next(Every::Month(25), "2026-12-25"), "2027-01-25");
        assert_eq!(next(Every::Month(31), "2026-11-30"), "2026-12-31");
        let feb = Every::Month(31).next(When::Day(d("2027-01-31")), d("2027-01-31"));
        assert_eq!(feb.text(), "2027-02-28");
        assert_eq!(
            Every::Month(31).next(feb, d("2027-02-28")).text(),
            "2027-03-31"
        );
        // (once a week, whatever the day)
        let w = Every::Week.next(When::Week(d("2026-12-21")), friday);
        assert_eq!(w, When::Week(d("2026-12-28")));
        assert_eq!(
            Every::Week.next(When::Week(d("2026-11-02")), friday),
            When::Week(d("2026-12-28"))
        );
        assert_eq!(Every::Once.next(When::Day(friday), friday), When::None);
    }

    /// A model that walks from day to day, against `next` and `first`: 40 months of every rule and every day.
    #[test]
    fn day_by_day_the_rules_say_the_same() {
        let begins = d("2027-01-01");
        let is = |e: Every, was: Day, x: Day| match e {
            Every::Once => false,
            Every::Day => true,
            Every::Weekday => weekday(x) < 5,
            Every::Week => weekday(x) == weekday(was),
            Every::Month(n) => {
                let (_, m, day) = civil_from_days(x);
                let last = civil_from_days(x + 1).1 != m;
                day == n || last && day < n
            }
        };
        let rules = [
            Every::Day,
            Every::Weekday,
            Every::Week,
            Every::Month(1),
            Every::Month(29),
            Every::Month(30),
            Every::Month(31),
        ];
        for today in begins..begins + 1220 {
            for e in rules {
                for was in [
                    today - 40,
                    today - 7,
                    today - 1,
                    today,
                    today + 1,
                    today + 6,
                ] {
                    let after = today.max(was);
                    let by_walk = (after + 1..).find(|x| is(e, was, *x)).unwrap();
                    let got = e.next(When::Day(was), today);
                    assert_eq!(
                        got,
                        When::Day(by_walk),
                        "{e:?} was {} today {}",
                        text(was),
                        text(today)
                    );
                }
                if !matches!(e, Every::Week) {
                    let by_walk = (today..).find(|x| is(e, today, *x)).unwrap();
                    assert_eq!(e.first(today), by_walk, "{e:?} {}", text(today));
                }
            }
        }
    }

    #[test]
    fn the_list_follows_from_the_day() {
        let today = d("2026-12-23"); // (a Wednesday)
        let on = |day: &str, e: Every| at(When::Day(d(day)), e, today);
        let once = Every::Once;
        assert_eq!(on("2026-12-23", once), (At::Today, false));
        assert_eq!(on("2026-12-22", once), (At::Today, true));
        assert_eq!(on("2026-11-01", once), (At::Today, true));
        assert_eq!(on("2026-12-24", once), (At::Week, false));
        assert_eq!(on("2026-12-27", once), (At::Week, false));
        assert_eq!(on("2026-12-28", once), (At::Later, false));
        assert_eq!(at(When::None, once, today), (At::Later, false));
        let week = |day: &str, e: Every| at(When::Week(d(day)), e, today);
        assert_eq!(week("2026-12-21", once), (At::Week, false));
        assert_eq!(week("2026-12-14", once), (At::Week, true));
        assert_eq!(week("2026-12-28", once), (At::Later, false));
        // (what comes back: today when its day has come, in the week when it is one of the week, else in its own fold)
        assert_eq!(on("2026-12-20", Every::Day), (At::Today, false));
        assert_eq!(on("2026-12-24", Every::Day), (At::Again, false));
        assert_eq!(on("2026-12-21", Every::Week), (At::Today, true));
        assert_eq!(on("2026-12-25", Every::Week), (At::Week, false));
        assert_eq!(on("2026-12-30", Every::Week), (At::Again, false));
        assert_eq!(week("2026-12-28", Every::Week), (At::Again, false));
        assert_eq!(at(When::None, Every::Week, today), (At::Again, false));
    }

    #[test]
    fn what_is_written_is_read_and_nothing_else() {
        let today = d("2026-12-23");
        assert_eq!(written("tomorrow", today), Some(When::Day(today + 1)));
        assert_eq!(written("week", today), Some(When::Week(d("2026-12-21"))));
        assert_eq!(
            written("next-week", today),
            Some(When::Week(d("2026-12-28")))
        );
        assert_eq!(written("later", today), Some(When::None));
        assert_eq!(
            written("2027-02-28", today),
            Some(When::Day(d("2027-02-28")))
        );
        assert_eq!(written("soon", today), None);
        assert_eq!(moved("week", today), Some(When::Week(d("2026-12-21"))));
        assert_eq!(moved("tomorrow", today), None);
        assert_eq!(
            When::of("2026-12-23", "week"),
            Some(When::Week(d("2026-12-21")))
        );
        assert_eq!(When::of("", ""), Some(When::None));
        assert_eq!(When::of("", "day"), None);
        assert_eq!(Every::of("month", 0), None);
        assert_eq!(Every::of("fortnight", 1), None);
        assert_eq!(When::Day(today + 2).words(today), "Fri 2026-12-25");
        assert_eq!(Every::Week.words(When::Day(today)), "every Wednesday");
    }
}
