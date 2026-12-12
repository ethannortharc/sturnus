//! A time zone an error's words name (`stops::said_reset`), and the moment a day and a time of day by its clock are:
//! a fixed offset (`UTC`, `GMT+8`, `UTC-05:30`, a few common names such as `PST`), or a zone of the system's own time
//! zone files by its name (`America/Los_Angeles`: `/usr/share/zoneinfo`, read as RFC 8536 says, its last line's rule
//! for the years after its table). Nothing here is started or asked of the system's clock: the zone the process runs
//! in is not touched.
//!
//! An error's words and a zone file can say anything: a moment further from 1970 than `FAR`, an offset larger than a
//! zone can have (`OFFSET_MOST`, `OFFSET_LEAST`), a rule's hours past what it may say, are no time known here. So
//! every sum below stays within its numbers, in a debug build and a release build alike.

use std::path::{Path, PathBuf};

/// The seconds of a day.
const DAY: i64 = 86_400;

/// The furthest a moment is taken from 1970, in seconds either way (about the year 5138): further is no time known.
pub const FAR: i64 = 100_000_000_000;
/// The largest offsets from UTC a zone file may give (RFC 8536: from -24:59:59 to 25:59:59): a larger one is none.
pub const OFFSET_LEAST: i64 = -89_999;
pub const OFFSET_MOST: i64 = 93_599;

/// T, where it is no further from 1970 than `FAR`.
fn near(t: i64) -> Option<i64> {
    (-FAR..=FAR).contains(&t).then_some(t)
}

/// The days from 1970-01-01 to the day Y-M-D of the civil calendar (M 1-12; a D past the month's end runs on). A day
/// past what a number holds is the furthest one (and so no time known: `near`).
pub fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let (m, d) = (m.clamp(-1_000, 1_000), d.clamp(-100_000, 100_000));
    let y = if m <= 2 { y.saturating_sub(1) } else { y };
    let (era, yoe) = (y.div_euclid(400), y.rem_euclid(400));
    let mp = (m + 9).rem_euclid(12);
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era.saturating_mul(146_097)
        .saturating_add(doe)
        .saturating_sub(719_468)
}

/// The day (year, month 1-12, day) DAYS after 1970-01-01.
pub fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days.saturating_add(719_468);
    let (era, doe) = (z.div_euclid(146_097), z.rem_euclid(146_097));
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    ((yoe + era * 400).saturating_add(i64::from(m <= 2)), m, d)
}

fn leap(y: i64) -> bool {
    y % 4 == 0 && (y % 100 != 0 || y % 400 == 0)
}

fn month_days(y: i64, m: i64) -> i64 {
    match m {
        2 if leap(y) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// A zone: its offset from UTC in seconds east, at a moment.
#[derive(Clone, Debug, PartialEq)]
pub enum Zone {
    /// The same offset always.
    Fixed(i64),
    /// The table of a time zone file and the rule after it.
    Table(Table),
}

impl Zone {
    /// The offset from UTC (seconds east) at the moment T (seconds since 1970, UTC); None where T is further than
    /// `FAR`, or the offset is none a zone can have.
    pub fn offset_at(&self, t: i64) -> Option<i64> {
        let t = near(t)?;
        let o = match self {
            Zone::Fixed(o) => *o,
            Zone::Table(tb) => tb.offset_at(t),
        };
        (OFFSET_LEAST..=OFFSET_MOST).contains(&o).then_some(o)
    }

    /// The moment (seconds since 1970, UTC) that is SECS past midnight of the day DAYS after 1970-01-01 by this
    /// zone's clock. (Where its clock goes forward or back, one of the moments near it.) None where it is no time
    /// known (`FAR`).
    pub fn moment(&self, days: i64, secs: i64) -> Option<i64> {
        let wall = near(days.checked_mul(DAY)?.checked_add(secs)?)?;
        let first = wall - self.offset_at(wall)?;
        near(wall - self.offset_at(first)?)
    }

    /// The day (days after 1970-01-01) by this zone's clock at the moment T; None where it is no time known.
    pub fn day_of(&self, t: i64) -> Option<i64> {
        Some((t + self.offset_at(t)?).div_euclid(DAY))
    }
}

/// What a time zone file says: the moments its offset changes, the offset from each, and the rule after the last.
#[derive(Clone, Debug, PartialEq)]
pub struct Table {
    times: Vec<i64>,
    /// (the offset in force from each of `times`)
    after: Vec<i64>,
    /// (the offset before the first of `times`)
    before: i64,
    rule: Option<Rule>,
}

impl Table {
    fn offset_at(&self, t: i64) -> i64 {
        if self.times.last().is_none_or(|last| t >= *last)
            && let Some(r) = &self.rule
        {
            return r.offset_at(t);
        }
        match self.times.partition_point(|x| *x <= t) {
            0 => self.before,
            i => self.after[i - 1],
        }
    }
}

/// A rule as the last line of a time zone file writes it (POSIX `TZ`): `EST5EDT,M3.2.0,M11.1.0`.
#[derive(Clone, Debug, PartialEq)]
pub struct Rule {
    /// (the standard offset, seconds east)
    std: i64,
    /// (summer time: its offset, and when it begins and ends by the clock, standard time and summer time)
    dst: Option<(i64, When, When)>,
}

/// A day of a year and a time of it, as a rule says them.
#[derive(Clone, Debug, PartialEq)]
struct When {
    day: Day,
    secs: i64,
}

#[derive(Clone, Debug, PartialEq)]
enum Day {
    /// `Jn`: the day 1-365 of the year, February 29 never counted.
    Julian(i64),
    /// `n`: the day 0-365 of the year, February 29 counted.
    Zero(i64),
    /// `Mm.w.d`: the d-th weekday (0 Sunday) of week w (5: the last) of month m.
    Month(i64, i64, i64),
}

impl When {
    /// The day (days after 1970-01-01) it is in year Y.
    fn day_in(&self, y: i64) -> i64 {
        let jan1 = days_from_civil(y, 1, 1);
        match self.day {
            Day::Julian(n) => jan1 + n - 1 + i64::from(leap(y) && n >= 60),
            Day::Zero(n) => jan1 + n,
            Day::Month(m, w, d) => {
                let first = days_from_civil(y, m, 1);
                // (1970-01-01 was a Thursday)
                let wd = (first + 4).rem_euclid(7);
                let mut day = 1 + (d - wd).rem_euclid(7) + (w - 1) * 7;
                while day > month_days(y, m) {
                    day -= 7;
                }
                first + day - 1
            }
        }
    }
}

impl Rule {
    fn offset_at(&self, t: i64) -> i64 {
        let Some((dst, begin, end)) = &self.dst else {
            return self.std;
        };
        let (y, _, _) = civil_from_days((t + self.std).div_euclid(DAY));
        // (the changes of the year before, this one and the next, in order: the last one before T says which holds.
        // So the southern half, whose summer runs over the new year, is as the northern)
        let mut changes: Vec<(i64, bool)> = [y - 1, y, y + 1]
            .iter()
            .flat_map(|&y| {
                [
                    (begin.day_in(y) * DAY + begin.secs - self.std, true),
                    (end.day_in(y) * DAY + end.secs - dst, false),
                ]
            })
            .collect();
        changes.sort_by_key(|c| c.0);
        match changes.iter().rev().find(|c| c.0 <= t) {
            Some((_, true)) => *dst,
            _ => self.std,
        }
    }

    /// The rule TEXT says, or None for one not read.
    pub fn parse(text: &str) -> Option<Rule> {
        let mut r = Reader {
            s: text.as_bytes(),
            i: 0,
        };
        r.name()?;
        let std = -r.offset(24)?;
        if r.done() {
            return Some(Rule { std, dst: None });
        }
        r.name()?;
        let dst = if r.peek().is_some_and(|c| c != b',') {
            -r.offset(24)?
        } else {
            std + 3600
        };
        let (begin, end) = if r.done() {
            // (no rule said: the one POSIX systems take then, the United States')
            (
                When {
                    day: Day::Month(3, 2, 0),
                    secs: 7200,
                },
                When {
                    day: Day::Month(11, 1, 0),
                    secs: 7200,
                },
            )
        } else {
            r.eat(b',')?;
            let b = r.when()?;
            r.eat(b',')?;
            let e = r.when()?;
            (b, e)
        };
        r.done().then_some(Rule {
            std,
            dst: Some((dst, begin, end)),
        })
    }
}

struct Reader<'a> {
    s: &'a [u8],
    i: usize,
}

impl Reader<'_> {
    fn peek(&self) -> Option<u8> {
        self.s.get(self.i).copied()
    }
    fn done(&self) -> bool {
        self.i >= self.s.len()
    }
    fn eat(&mut self, c: u8) -> Option<()> {
        (self.peek() == Some(c)).then(|| self.i += 1)
    }
    fn name(&mut self) -> Option<()> {
        if self.eat(b'<').is_some() {
            while self.peek()? != b'>' {
                self.i += 1;
            }
            self.i += 1;
            return Some(());
        }
        let from = self.i;
        while self.peek().is_some_and(|c| c.is_ascii_alphabetic()) {
            self.i += 1;
        }
        (self.i - from >= 3).then_some(())
    }
    fn number(&mut self) -> Option<i64> {
        let from = self.i;
        while self.peek().is_some_and(|c| c.is_ascii_digit()) {
            self.i += 1;
        }
        std::str::from_utf8(&self.s[from..self.i])
            .ok()?
            .parse()
            .ok()
    }
    /// `[+-]hh[:mm[:ss]]` in seconds (as written: POSIX counts west of UTC positive), its hours no more than HOURS
    /// (an offset's 24; a time of a day's change, as RFC 8536 lets it, 167) and its minutes and seconds under 60:
    /// None for more.
    fn offset(&mut self, hours: i64) -> Option<i64> {
        let sign = if self.eat(b'-').is_some() {
            -1
        } else {
            let _ = self.eat(b'+');
            1
        };
        let part = |r: &mut Self, most: i64| r.number().filter(|n| (0..=most).contains(n));
        let mut secs = part(self, hours)? * 3600;
        if self.eat(b':').is_some() {
            secs += part(self, 59)? * 60;
            if self.eat(b':').is_some() {
                secs += part(self, 59)?;
            }
        }
        Some(sign * secs)
    }
    fn when(&mut self) -> Option<When> {
        let day = if self.eat(b'J').is_some() {
            Day::Julian(self.number().filter(|n| (1..=365).contains(n))?)
        } else if self.eat(b'M').is_some() {
            let m = self.number().filter(|n| (1..=12).contains(n))?;
            self.eat(b'.')?;
            let w = self.number().filter(|n| (1..=5).contains(n))?;
            self.eat(b'.')?;
            let d = self.number().filter(|n| (0..=6).contains(n))?;
            Day::Month(m, w, d)
        } else {
            Day::Zero(self.number().filter(|n| (0..=365).contains(n))?)
        };
        let secs = if self.eat(b'/').is_some() {
            self.offset(167)?
        } else {
            7200
        };
        Some(When { day, secs })
    }
}

/// The most a time zone file may be to be read.
const FILE_MOST: u64 = 512 * 1024;

/// A time zone file's table and rule (RFC 8536: its 64-bit part where it has one), or None for what is not one.
pub fn read_table(data: &[u8]) -> Option<Table> {
    let head = |at: usize| -> Option<(u8, [usize; 6])> {
        let h = data.get(at..at + 44)?;
        if &h[..4] != b"TZif" {
            return None;
        }
        let mut n = [0usize; 6];
        for (k, x) in n.iter_mut().enumerate() {
            let b = &h[20 + 4 * k..24 + 4 * k];
            *x = u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize;
        }
        Some((h[4], n))
    };
    let (version, n) = head(0)?;
    // ([isutcnt, isstdcnt, leapcnt, timecnt, typecnt, charcnt])
    let size = |n: [usize; 6], wide: usize| {
        n[3] * wide + n[3] + n[4] * 6 + n[5] + n[2] * (wide + 4) + n[1] + n[0]
    };
    let (at, n, wide) = if version >= b'2' {
        let second = 44 + size(n, 4);
        let (_, n2) = head(second)?;
        (second + 44, n2, 8)
    } else {
        (44, n, 4)
    };
    let body = data.get(at..at + size(n, wide))?;
    let (timecnt, typecnt) = (n[3], n[4]);
    if typecnt == 0 {
        return None;
    }
    let num = |b: &[u8]| -> i64 {
        if wide == 8 {
            i64::from_be_bytes(b.try_into().unwrap_or([0; 8]))
        } else {
            i64::from(i32::from_be_bytes(b.try_into().unwrap_or([0; 4])))
        }
    };
    let times: Vec<i64> = (0..timecnt)
        .map(|k| num(&body[k * wide..(k + 1) * wide]))
        .collect();
    let idx = &body[timecnt * wide..timecnt * wide + timecnt];
    let types = &body[timecnt * wide + timecnt..timecnt * wide + timecnt + typecnt * 6];
    // (an offset larger than a zone can have is none: the file is not read)
    let off = |k: usize| -> Option<i64> {
        let b = types.get(k * 6..k * 6 + 4)?;
        Some(i64::from(i32::from_be_bytes([b[0], b[1], b[2], b[3]])))
            .filter(|o| (OFFSET_LEAST..=OFFSET_MOST).contains(o))
    };
    let after = idx
        .iter()
        .map(|k| off(usize::from(*k)))
        .collect::<Option<Vec<_>>>()?;
    let rule = if wide == 8 {
        // (the last line: `\n<rule>\n`. One that says a rule not read here, its offsets past what a zone can have
        // say, is no zone known: what holds after its table cannot be told)
        let rest = &data[at + size(n, wide)..];
        let line = rest.strip_prefix(b"\n")?;
        let end = line.iter().position(|c| *c == b'\n')?;
        let text = std::str::from_utf8(&line[..end]).ok()?;
        if text.is_empty() {
            None
        } else {
            Some(Rule::parse(text)?)
        }
    } else {
        None
    };
    Some(Table {
        times,
        after,
        before: off(0)?,
        rule,
    })
}

/// The folders the system keeps its time zone files in (`TZDIR` first, when set).
fn folders() -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = std::env::var_os("TZDIR")
        .filter(|d| !d.is_empty())
        .map(PathBuf::from)
        .into_iter()
        .collect();
    out.extend(
        [
            "/usr/share/zoneinfo",
            "/var/db/timezone/zoneinfo",
            "/usr/lib/zoneinfo",
            "/usr/share/lib/zoneinfo",
        ]
        .map(PathBuf::from),
    );
    out
}

/// Whether NAME can be a zone's name (`Area/Place`, letters, digits, `_`, `+`, `-`): nothing that leaves the folder.
pub fn name_ok(name: &str) -> bool {
    let parts: Vec<&str> = name.split('/').collect();
    name.len() <= 64
        && parts.len() >= 2
        && parts.iter().all(|p| {
            p.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
                && p.chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '+' | '-'))
        })
}

/// The zone of the system's files named NAME (`Europe/Berlin`), or None where there is none here.
pub fn named(name: &str) -> Option<Zone> {
    if !name_ok(name) {
        return None;
    }
    folders().iter().find_map(|d| read_file(&d.join(name)))
}

fn read_file(f: &Path) -> Option<Zone> {
    let m = std::fs::metadata(f).ok()?;
    if !m.is_file() || m.len() > FILE_MOST {
        return None;
    }
    read_table(&std::fs::read(f).ok()?).map(Zone::Table)
}

/// A zone of a few letters (`UTC`, `PST`), when it is one known here: its offset in seconds east.
pub fn abbreviation(name: &str) -> Option<i64> {
    let h = 3600;
    Some(match name.to_ascii_uppercase().as_str() {
        "UTC" | "GMT" | "UT" => 0,
        "EST" => -5 * h,
        "EDT" => -4 * h,
        "CST" => -6 * h,
        "CDT" => -5 * h,
        "MST" => -7 * h,
        "MDT" => -6 * h,
        "PST" => -8 * h,
        "PDT" => -7 * h,
        "AKST" => -9 * h,
        "AKDT" => -8 * h,
        "HST" => -10 * h,
        "CET" => h,
        "CEST" => 2 * h,
        "EET" => 2 * h,
        "EEST" => 3 * h,
        "JST" | "KST" => 9 * h,
        "AEST" => 10 * h,
        "AEDT" => 11 * h,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_civil_calendar_both_ways() {
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(days_from_civil(2026, 12, 11), 20_798);
        assert_eq!(civil_from_days(20_798), (2026, 12, 11));
        assert_eq!(civil_from_days(days_from_civil(2024, 2, 29)), (2024, 2, 29));
        // (a day past the month's end runs on)
        assert_eq!(civil_from_days(days_from_civil(2026, 12, 32)), (2027, 1, 1));
    }

    #[test]
    fn a_rule_says_when_summer_time_holds() {
        let ny = Zone::Table(Table {
            times: vec![],
            after: vec![],
            before: -5 * 3600,
            rule: Rule::parse("EST5EDT,M3.2.0,M11.1.0"),
        });
        let at = |y: i64, m: i64, d: i64, h: i64| days_from_civil(y, m, d) * DAY + h * 3600;
        // (2026: summer time from March 8 at 2:00 EST to November 1 at 2:00 EDT)
        assert_eq!(ny.offset_at(at(2026, 1, 15, 12)), Some(-5 * 3600));
        assert_eq!(ny.offset_at(at(2026, 7, 1, 12)), Some(-4 * 3600));
        assert_eq!(ny.offset_at(at(2026, 3, 8, 6)), Some(-5 * 3600));
        assert_eq!(ny.offset_at(at(2026, 3, 8, 7)), Some(-4 * 3600));
        assert_eq!(ny.offset_at(at(2026, 11, 1, 5)), Some(-4 * 3600));
        assert_eq!(ny.offset_at(at(2026, 11, 1, 6)), Some(-5 * 3600));
        // (15:00 by its clock on a summer day is 19:00 UTC)
        assert_eq!(
            ny.moment(days_from_civil(2026, 7, 1), 15 * 3600),
            Some(at(2026, 7, 1, 19))
        );
        // (the southern half: summer over the new year)
        let syd = Zone::Table(Table {
            times: vec![],
            after: vec![],
            before: 10 * 3600,
            rule: Rule::parse("AEST-10AEDT,M10.1.0,M4.1.0/3"),
        });
        assert_eq!(syd.offset_at(at(2026, 1, 15, 0)), Some(11 * 3600));
        assert_eq!(syd.offset_at(at(2026, 7, 15, 0)), Some(10 * 3600));
        assert_eq!(syd.offset_at(at(2026, 12, 15, 0)), Some(11 * 3600));
        assert_eq!(
            Rule::parse("<+0330>-3:30"),
            Some(Rule {
                std: 12_600,
                dst: None
            })
        );
        for bad in ["", "E5", "EST5EDT,M13.1.0,M11.1.0", "EST5EDT,M3.2.0"] {
            assert_eq!(Rule::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_zone_file_is_read_where_the_system_has_one() {
        // (the system's own files: where there are none, nothing to read)
        let Some(tokyo) = named("Asia/Tokyo") else {
            eprintln!("no time zone files here: not looked at");
            return;
        };
        let noon = days_from_civil(2026, 7, 1) * DAY + 12 * 3600;
        assert_eq!(tokyo.offset_at(noon), Some(9 * 3600));
        if let Some(ny) = named("America/New_York") {
            assert_eq!(ny.offset_at(noon), Some(-4 * 3600));
            assert_eq!(ny.offset_at(noon + 180 * DAY), Some(-5 * 3600));
            // (far past the table: the rule)
            assert_eq!(ny.offset_at(noon + 40 * 365 * DAY), Some(-4 * 3600));
        }
        for bad in [
            "../etc/passwd",
            "Asia",
            "/etc/x",
            "Asia/../x",
            "Nowhere/Never",
        ] {
            assert!(named(bad).is_none(), "{bad}");
        }
        assert!(read_table(b"not a zone").is_none());
    }

    #[test]
    fn what_is_past_a_zone_s_numbers_is_no_time_known() {
        // (a rule whose offset, or the hour of its day's change, is past what one may say is not read)
        for bad in [
            "AAA99999999999999999",
            "AAA25",
            "AAA5:60",
            "AAA5BBB-99,M3.2.0,M11.1.0",
            "AAA5BBB,M3.2.0/999999999999,M11.1.0",
            "AAA5BBB,M3.2.0/168,M11.1.0",
        ] {
            assert_eq!(Rule::parse(bad), None, "{bad}");
        }
        // (the hour of a day's change may run to 167 either way, as RFC 8536 lets it)
        assert!(Rule::parse("IST-2IDT,M3.4.4/26,M10.5.0").is_some());
        assert!(Rule::parse("<-03>3<-02>,M3.5.0/-2,M10.5.0/-1").is_some());
        let ny = Zone::Table(Table {
            times: vec![],
            after: vec![],
            before: -5 * 3600,
            rule: Rule::parse("EST5EDT,M3.2.0,M11.1.0"),
        });
        for t in [i64::MAX, i64::MIN, FAR + 1, -FAR - 1] {
            assert_eq!(ny.offset_at(t), None, "{t}");
            assert_eq!(ny.day_of(t), None, "{t}");
            assert_eq!(Zone::Fixed(0).day_of(t), None, "{t}");
        }
        for (d, secs) in [
            (i64::MAX, 0),
            (0, i64::MAX),
            (i64::MIN, -1),
            (FAR / DAY + 1, 0),
        ] {
            assert_eq!(ny.moment(d, secs), None, "{d} {secs}");
        }
        assert_eq!(Zone::Fixed(i64::MAX).offset_at(0), None);
        assert_eq!(Zone::Fixed(i64::MIN).moment(0, 0), None);
        // (the calendar takes any number: what is past it is the furthest day, which is no time known)
        for y in [i64::MAX, i64::MIN] {
            let d = days_from_civil(y, 12, 31);
            assert!(Zone::Fixed(0).moment(d, 0).is_none());
            let _ = civil_from_days(d);
        }
        // (an offset in a file past what a zone can have: the file is no zone)
        let mut f = b"TZif2".to_vec();
        f.extend([0u8; 15]);
        for n in [0u32, 0, 0, 0, 1, 4] {
            f.extend(n.to_be_bytes());
        }
        let body = |o: i32| {
            let mut b = o.to_be_bytes().to_vec();
            b.extend([0u8, 0]);
            b.extend(b"AAA\0");
            b
        };
        let file = |o: i32, rule: &str| {
            let mut d = f.clone();
            d.extend(body(o));
            d.extend(f.clone());
            d.extend(body(o));
            d.extend(format!("\n{rule}\n").as_bytes());
            d
        };
        assert!(read_table(&file(3600, "AAA-1")).is_some());
        assert!(read_table(&file(3600, "")).is_some());
        assert!(read_table(&file(i32::MAX, "AAA-1")).is_none());
        assert!(read_table(&file(3600, "AAA99999999999999999")).is_none());
    }

    #[test]
    fn every_zone_file_of_the_system_is_read() {
        // (the stricter reading of a file's last line loses none the system has: each file that is one is read)
        let Some(root) = ["/usr/share/zoneinfo", "/var/db/timezone/zoneinfo"]
            .map(PathBuf::from)
            .into_iter()
            .find(|d| d.is_dir())
        else {
            eprintln!("no time zone files here: not looked at");
            return;
        };
        let mut todo = vec![root];
        let (mut read, mut not) = (0, Vec::new());
        while let Some(d) = todo.pop() {
            for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
                let p = e.path();
                if p.is_dir() {
                    todo.push(p);
                    continue;
                }
                let Ok(data) = std::fs::read(&p) else {
                    continue;
                };
                if !data.starts_with(b"TZif") {
                    continue;
                }
                match read_table(&data) {
                    Some(_) => read += 1,
                    None => not.push(p.display().to_string()),
                }
            }
        }
        eprintln!("{read} zone files read");
        assert!(not.is_empty(), "{not:?}");
    }
}
