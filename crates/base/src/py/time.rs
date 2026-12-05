//! The clock as Python's `time` and `calendar` read it: `time.localtime`, `time.mktime` (the system's own, as Python
//! calls it), `time.strptime` of the ISO forms the agents write, `calendar.timegm`, `time.timezone`, and
//! `time.strftime` of a day.

use std::sync::LazyLock;

use regex::Regex;

/// A moment by the local clock, as `time.localtime` gives it (month 1-12, weekday 0 = Monday).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tm {
    pub year: i32,
    pub mon: i32,
    pub mday: i32,
    pub hour: i32,
    pub min: i32,
    pub sec: i32,
    pub wday: i32,
    pub yday: i32,
    pub isdst: i32,
}

fn local(secs: i64) -> libc::tm {
    // (seconds as the C library counts them, `time_t`: not named here, the libc crate marks the name deprecated on
    // musl, where its width changes on 32-bit machines)
    let tt = secs as _;
    // SAFETY: localtime_r writes into the struct given.
    unsafe {
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&tt, &mut tm);
        tm
    }
}

/// `time.localtime(t)` (seconds rounded down, as Python does).
pub fn localtime(t: f64) -> Tm {
    let tm = local(t.floor() as i64);
    Tm {
        year: tm.tm_year + 1900,
        mon: tm.tm_mon + 1,
        mday: tm.tm_mday,
        hour: tm.tm_hour,
        min: tm.tm_min,
        sec: tm.tm_sec,
        wday: (tm.tm_wday + 6) % 7,
        yday: tm.tm_yday + 1,
        isdst: tm.tm_isdst,
    }
}

/// `time.mktime((year, mon, mday, hour, min, sec, 0, 0, -1))`: a day past the month's end runs on into the next, and
/// whether summer time holds is the clock's to say, by the system's own `mktime`, as Python asks it. (Where the clock
/// goes back and a time is there twice, which of the two it gives is the system's choice, and not the same in every
/// zone: macOS gives standard time in Los Angeles and summer time in Sydney. Only the same call gives the same
/// answer.) None where Python says "mktime argument out of range".
pub fn mktime(year: i32, mon: i32, mday: i32, hour: i32, min: i32, sec: i32) -> Option<f64> {
    // SAFETY: a zeroed `tm` is a valid one (its zone name a null pointer, which mktime does not read); mktime only
    // reads and normalises the struct it is given.
    unsafe {
        let mut tm: libc::tm = std::mem::zeroed();
        tm.tm_year = year - 1900;
        tm.tm_mon = mon - 1;
        tm.tm_mday = mday;
        tm.tm_hour = hour;
        tm.tm_min = min;
        tm.tm_sec = sec;
        tm.tm_isdst = -1;
        tm.tm_wday = -1; // (as Python: a -1 left here after a -1 returned is a failure)
        let tt = libc::mktime(&mut tm);
        if tt == -1 && tm.tm_wday == -1 {
            None
        } else {
            Some(tt as f64)
        }
    }
}

/// (year, month, day, hour, minute, second), as `time.strptime` reads them.
pub type Ymdhms = (i32, i32, i32, i32, i32, i32);

static ISO_COLON: LazyLock<Regex> = LazyLock::new(|| iso_regex(':'));
static ISO_DASH: LazyLock<Regex> = LazyLock::new(|| iso_regex('-'));

/// The pattern `time.strptime` makes of '%Y-%m-%dT%H:%M:%S' (or with '-' between the parts of the time). (Python's
/// `\d` takes any decimal digit; here only 0-9: a time written in other digits is no time.)
fn iso_regex(sep: char) -> Regex {
    Regex::new(&format!(
        r"(?i)^([0-9]{{4}})-(1[0-2]|0[1-9]|[1-9])-(3[01]|[12][0-9]|0[1-9]|[1-9]| [1-9])T(2[0-3]|[0-1][0-9]|[0-9]){sep}([0-5][0-9]|[0-9]){sep}(6[0-1]|[0-5][0-9]|[0-9])$"
    ))
    .expect("a valid pattern")
}

fn leap(y: i32) -> bool {
    y % 4 == 0 && (y % 100 != 0 || y % 400 == 0)
}

/// The days of month MO of year Y (the calendar carried back before 1582, as Python's `datetime` has it).
fn days_in(y: i32, mo: i32) -> i32 {
    match mo {
        2 if leap(y) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// `time.strptime(s, '%Y-%m-%dT%H:%M:%S')` (SEP ':') or `'%Y-%m-%dT%H-%M-%S'` (SEP '-'): (year, month, day, hour,
/// minute, second), or None where it raises. A day the month does not have raises, as do years before 1.
pub fn strptime(s: &str, sep: char) -> Option<Ymdhms> {
    let c = if sep == ':' { &ISO_COLON } else { &ISO_DASH }.captures(s)?;
    let n = |i: usize| c[i].trim().parse::<i32>().ok();
    let (y, mo, d) = (n(1)?, n(2)?, n(3)?);
    if y < 1 || d > days_in(y, mo) {
        return None;
    }
    Some((y, mo, d, n(4)?, n(5)?, n(6)?))
}

/// The days from 1970-01-01 to the first of month MO of year Y.
fn days_to(y: i32, mo: i32) -> i64 {
    // (the days before year Y since 0001-01-01, then the months before MO, less those to 1970)
    let p = i64::from(y) - 1;
    let before = p * 365 + p / 4 - p / 100 + p / 400;
    let months: i64 = (1..mo).map(|m| i64::from(days_in(y, m))).sum();
    before + months - 719_162
}

/// `calendar.timegm(...)`: the time as UTC, in seconds.
pub fn timegm(t: Ymdhms) -> i64 {
    let (y, mo, d, h, mi, s) = t;
    let days = days_to(y, mo) + i64::from(d) - 1;
    ((days * 24 + i64::from(h)) * 60 + i64::from(mi)) * 60 + i64::from(s)
}

/// Why a date could not be read by `parsedate_to_datetime`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DateFault {
    /// It raises TypeError, IndexError, OverflowError or ValueError: what is no date. (A time of four parts or more
    /// cut by dots, `1.2.3.4`, is one of these, as in the later Pythons, 3.9.25 among them, whose `_parsedate_tz`
    /// gives None for it. Apple's 3.9.6 takes it into neither of its two forms and then reads it: UnboundLocalError,
    /// which nothing that asks for a date expects.)
    Ill,
}

const MONTHS: [&str; 24] = [
    "jan",
    "feb",
    "mar",
    "apr",
    "may",
    "jun",
    "jul",
    "aug",
    "sep",
    "oct",
    "nov",
    "dec",
    "january",
    "february",
    "march",
    "april",
    "may",
    "june",
    "july",
    "august",
    "september",
    "october",
    "november",
    "december",
];
const DAYS: [&str; 7] = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];
const ZONES: [(&str, i64); 14] = [
    ("UT", 0),
    ("UTC", 0),
    ("GMT", 0),
    ("Z", 0),
    ("AST", -400),
    ("ADT", -300),
    ("EST", -500),
    ("EDT", -400),
    ("CST", -600),
    ("CDT", -500),
    ("MST", -700),
    ("MDT", -600),
    ("PST", -800),
    ("PDT", -700),
];

/// `s[-1] == c`, raising IndexError for an empty one.
fn last_is(s: &str, c: char) -> Result<bool, DateFault> {
    s.chars().last().map(|l| l == c).ok_or(DateFault::Ill)
}

/// `email.utils.parsedate_to_datetime(s)` (with `email._parseaddr._parsedate_tz`, Python 3.9's): the moment named,
/// as seconds of a UTC clock (`calendar.timegm` of the date and time as written), and its zone's offset in seconds
/// east; None for a date with no zone or `-0000` (Python gives a datetime with no zone).
pub fn parsedate_to_datetime(s: &str) -> Result<(i64, Option<i64>), DateFault> {
    use DateFault::Ill;
    let mut data: Vec<String> = super::text::split(s)
        .into_iter()
        .map(str::to_string)
        .collect();
    // (`if not data: return` gives None, which the caller cannot unpack: TypeError; an empty list: IndexError)
    let first = data.first().ok_or(Ill)?.clone();
    if first.ends_with(',') || DAYS.contains(&super::text::lower(&first).as_str()) {
        data.remove(0);
    } else if let Some(i) = first.rfind(',') {
        data[0] = first[i + 1..].to_string();
    }
    if data.len() == 3 {
        let stuff: Vec<String> = data[0].split('-').map(str::to_string).collect();
        if stuff.len() == 3 {
            data = stuff.into_iter().chain(data[1..].iter().cloned()).collect();
        }
    }
    if data.len() == 4 {
        let s = data[3].clone();
        let i = s.find('+').or_else(|| s.find('-'));
        match i {
            Some(i) if i > 0 => {
                data.truncate(3);
                data.push(s[..i].to_string());
                data.push(s[i..].to_string());
            }
            _ => data.push(String::new()), // (a zone left out)
        }
    }
    if data.len() < 5 {
        return Err(Ill);
    }
    let (mut dd, mut mm, mut yy, mut tm, mut tz) = (
        data[0].clone(),
        super::text::lower(&data[1]),
        data[2].clone(),
        data[3].clone(),
        data[4].clone(),
    );
    if !MONTHS.contains(&mm.as_str()) {
        (dd, mm) = (mm, super::text::lower(&dd));
        if !MONTHS.contains(&mm.as_str()) {
            return Err(Ill);
        }
    }
    let mut month = MONTHS.iter().position(|m| *m == mm).unwrap_or(0) as i64 + 1;
    if month > 12 {
        month -= 12;
    }
    if last_is(&dd, ',')? {
        dd.pop();
    }
    if yy.find(':').is_some_and(|i| i > 0) {
        (yy, tm) = (tm, yy);
    }
    if last_is(&yy, ',')? {
        yy.pop();
    }
    let lead = yy.chars().next().ok_or(Ill)?;
    if !super::text::isdigit(&lead.to_string()) {
        (yy, tz) = (tz, yy);
    }
    if last_is(&tm, ',')? {
        tm.pop();
    }
    let parts: Vec<&str> = tm.split(':').collect();
    let dots: Vec<&str> = tm.split('.').collect();
    let time = match parts.len() {
        2 => (parts[0], parts[1], "0"),
        3 => (parts[0], parts[1], parts[2]),
        1 if tm.contains('.') => match dots.len() {
            2 => (dots[0], dots[1], "0"),
            3 => (dots[0], dots[1], dots[2]),
            _ => return Err(Ill),
        },
        _ => return Err(Ill),
    };
    let int = |x: &str| super::text::int_str(x).map_err(|_| Ill);
    let (mut yy, dd) = (int(&yy)?, int(&dd)?);
    let (thh, tmm, tss) = time;
    let (thh, tmm, tss) = (int(thh)?, int(tmm)?, int(tss)?);
    if yy < 100 {
        yy += if yy > 68 { 1900 } else { 2000 };
    }
    let tz = tz.to_uppercase();
    let mut off = match ZONES.iter().find(|(z, _)| *z == tz) {
        Some((_, o)) => Some(*o),
        None => {
            let o = super::text::int_str(&tz).ok();
            if o == Some(0) && tz.starts_with('-') {
                None
            } else {
                o
            }
        }
    };
    if let Some(o) = off.filter(|o| *o != 0) {
        let (sign, o) = if o < 0 { (-1, -o) } else { (1, o) };
        off = Some(sign * ((o / 100) * 3600 + (o % 100) * 60));
    }
    // (`datetime(*t[:6])`, and its zone `timezone(timedelta(seconds=off))`: within a day either way)
    let fits = |v: i64, lo: i64, hi: i64| (lo..=hi).contains(&v);
    if !fits(yy, 1, 9999)
        || !fits(dd, 1, i64::from(days_in(yy as i32, month as i32)))
        || !fits(thh, 0, 23)
        || !fits(tmm, 0, 59)
        || !fits(tss, 0, 59)
        || off.is_some_and(|o| o.abs() >= 86400)
    {
        return Err(Ill);
    }
    let at = timegm((
        yy as i32,
        month as i32,
        dd as i32,
        thh as i32,
        tmm as i32,
        tss as i32,
    ));
    Ok((at, off))
}

/// The local zone's offset from UTC in standard time, in seconds east (`-time.timezone`): the smaller of the
/// offsets at the first of January and the first of July this year.
pub fn std_offset() -> i64 {
    let year = localtime(crate::now()).year;
    let at = |mo| local(timegm((year, mo, 1, 0, 0, 0)) as i64).tm_gmtoff;
    at(1).min(at(7))
}

/// `time.strftime('%Y-%m-%d', time.localtime(t))`, and with `' %H:%M'` after it when CLOCK.
pub fn day_text(t: f64, clock: bool) -> String {
    let tm = localtime(t);
    let d = format!("{:04}-{:02}-{:02}", tm.year, tm.mon, tm.mday);
    if clock {
        format!("{d} {:02}:{:02}", tm.hour, tm.min)
    } else {
        d
    }
}

#[cfg(test)]
mod tests {
    use crate::py::*;

    #[test]
    fn times_read_as_strptime_reads_them() {
        assert_eq!(
            strptime("2026-11-19T10:00:00", ':'),
            Some((2026, 11, 19, 10, 0, 0))
        );
        assert_eq!(
            strptime("2026-1-5t1:2:61", ':'),
            Some((2026, 1, 5, 1, 2, 61))
        );
        assert_eq!(strptime("2026-02-30T00:00:00", ':'), None);
        assert_eq!(strptime("0000-01-01T00:00:00", ':'), None);
        assert_eq!(
            strptime("2026-11-19T10:00:0", ':'),
            Some((2026, 11, 19, 10, 0, 0))
        );
        assert_eq!(strptime("2026-11-19T10:00:000", ':'), None);
        assert_eq!(timegm((2026, 11, 19, 10, 0, 0)), 1_795_082_400);
        assert_eq!(timegm((1970, 1, 1, 0, 0, 61)), 61);
    }
}
