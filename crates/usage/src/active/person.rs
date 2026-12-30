//! When the person was there (`docs/design/briefs/72-person-and-agents.md`), beside the hours of the agents: from what
//! they said to a session, and from the times a page of Sturnus was before them (`store::there`). Two such signs no
//! more than `AWAY` apart are one stretch. Whose the time was, of the sessions, is told from what was said next.

use std::collections::BTreeMap;

use super::report::{Time, joined, within};

/// Milliseconds before something said in which the person was there already: writing it, reading what it answers.
pub const LEAD: i64 = 2 * 60 * 1000;
/// Milliseconds from one sign of the person to the next, at most, between which they were there all along.
pub const AWAY: i64 = 10 * 60 * 1000;

/// A conversation: its agent and its id.
pub type Talk = (String, String);

/// The person's time, in order: all of it, and what of it went to each conversation.
#[derive(Debug, Default, PartialEq)]
pub struct Person {
    pub all: Vec<Time>,
    pub on: BTreeMap<Talk, Vec<Time>>,
}

impl Person {
    /// From what they SAID (when, and in which conversation) and when a page was before them (SEEN). A moment goes to
    /// the conversation of the next thing said in its stretch, after the last to that one's; a stretch in which nothing
    /// was said to none.
    pub fn of(said: &[(i64, Talk)], seen: Vec<Time>) -> Person {
        let mut signs = seen;
        signs.extend(said.iter().map(|s| (s.0 - LEAD, s.0)));
        let all = joined(signs, AWAY);
        let mut said: Vec<&(i64, Talk)> = said.iter().collect();
        said.sort();
        let mut on: BTreeMap<Talk, Vec<Time>> = BTreeMap::new();
        let mut rest = &said[..];
        for t in &all {
            let (here, after) = rest.split_at(rest.partition_point(|s| s.0 <= t.1));
            rest = after;
            let mut from = t.0;
            for (i, s) in here.iter().enumerate() {
                let to = if i + 1 == here.len() { t.1 } else { s.0 };
                if from < to {
                    on.entry(s.1.clone()).or_default().push((from, to));
                    from = to;
                }
            }
        }
        Person { all, on }
    }

    /// Only what went to the conversations of AGENT.
    pub fn with(mut self, agent: &str) -> Person {
        self.on.retain(|k, _| k.0 == agent);
        self.all = joined(self.on.values().flatten().copied().collect(), 0);
        self
    }

    /// Only what lies after T.
    pub fn after(mut self, t: i64) -> Person {
        for v in std::iter::once(&mut self.all).chain(self.on.values_mut()) {
            *v = within(v, t, i64::MAX);
        }
        self.on.retain(|_, v| !v.is_empty());
        self
    }
}

/// What A and B have in common, each in order and without overlaps.
pub fn common(a: &[Time], b: &[Time]) -> Vec<Time> {
    let (mut i, mut j) = (0, 0);
    let mut out = Vec::new();
    while i < a.len() && j < b.len() {
        let t = (a[i].0.max(b[j].0), a[i].1.min(b[j].1));
        if t.0 < t.1 {
            out.push(t);
        }
        if a[i].1 < b[j].1 {
            i += 1;
        } else {
            j += 1;
        }
    }
    out
}

/// What of A lies outside B, each in order and without overlaps.
pub fn without(a: &[Time], b: &[Time]) -> Vec<Time> {
    let mut out = Vec::new();
    let mut j = 0;
    for &(from, to) in a {
        let mut from = from;
        while j < b.len() && b[j].1 <= from {
            j += 1;
        }
        for x in b[j..].iter().take_while(|x| x.0 < to) {
            if x.0 > from {
                out.push((from, x.0));
            }
            from = from.max(x.1);
        }
        if from < to {
            out.push((from, to));
        }
    }
    out
}

#[cfg(test)]
pub mod tests {
    use super::*;

    const M: i64 = 60_000;

    /// Made-up numbers, the same for the same SEED: each below what is asked.
    pub fn numbers(mut seed: u64) -> impl FnMut(u64) -> u64 {
        move |n| {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (seed >> 33) % n
        }
    }

    fn talk(id: &str) -> Talk {
        ("claude".into(), id.into())
    }

    fn said(v: &[(i64, &str)]) -> Vec<(i64, Talk)> {
        v.iter().map(|(t, id)| (t * M, talk(id))).collect()
    }

    fn mins(v: &[Time]) -> Vec<(i64, i64)> {
        v.iter().map(|t| (t.0 / M, t.1 / M)).collect()
    }

    #[test]
    fn a_word_alone_is_two_minutes_and_signs_ten_minutes_apart_are_one_stretch() {
        let p = Person::of(&said(&[(100, "a")]), vec![]);
        assert_eq!(mins(&p.all), [(98, 100)]);
        // (from the word at 100 to the beginning of the next one's two minutes: 10 minutes, then more)
        let p = Person::of(&said(&[(100, "a"), (112, "a")]), vec![]);
        assert_eq!(mins(&p.all), [(98, 112)]);
        let mut more = said(&[(100, "a"), (112, "a")]);
        more[1].0 += 1;
        assert_eq!(
            Person::of(&more, vec![]).all,
            [(98 * M, 100 * M), (110 * M + 1, 112 * M + 1)]
        );
        // (the page before them says so too, with nothing before it)
        let p = Person::of(
            &said(&[(100, "a")]),
            vec![(108 * M, 115 * M), (20 * M, 30 * M)],
        );
        assert_eq!(mins(&p.all), [(20, 30), (98, 115)]);
        assert_eq!(Person::of(&[], vec![]), Person::default());
    }

    #[test]
    fn a_moment_goes_to_what_was_said_next() {
        // (said out of order; two at once; the last one's what comes after it; nothing said in the last stretch)
        let p = Person::of(
            &said(&[(110, "b"), (100, "a"), (118, "a"), (118, "c")]),
            vec![(118 * M, 125 * M), (200 * M, 230 * M)],
        );
        assert_eq!(mins(&p.all), [(98, 125), (200, 230)]);
        assert_eq!(mins(&p.on[&talk("a")]), [(98, 100), (110, 118)]);
        assert_eq!(mins(&p.on[&talk("b")]), [(100, 110)]);
        assert_eq!(mins(&p.on[&talk("c")]), [(118, 125)]);
        let all: i64 = p.on.values().flatten().map(|t| t.1 - t.0).sum();
        assert_eq!(all, 27 * M, "all of a stretch, once");
    }

    #[test]
    fn of_one_agent_only_what_went_to_its_sessions() {
        let mut v = said(&[(100, "a"), (110, "b")]);
        v[1].1.0 = "codex".into();
        let p = Person::of(&v, vec![(300 * M, 310 * M)]).with("codex");
        assert_eq!(mins(&p.all), [(100, 110)]);
        assert_eq!(p.on.len(), 1);
        assert_eq!(Person::of(&v, vec![]).with("other"), Person::default());
    }

    #[test]
    fn a_count_minute_by_minute_says_the_same_of_when_and_whose() {
        let mut next = numbers(11);
        for _ in 0..2000 {
            let words: Vec<(i64, &str)> = (0..next(9))
                .map(|_| (10 + next(140) as i64, ["a", "b", "c"][next(3) as usize]))
                .collect();
            let pages: Vec<Time> = (0..next(5))
                .map(|_| (5 + next(140) as i64, 1 + next(20) as i64))
                .map(|(t, long)| (t, t + long))
                .collect();
            let p = Person::of(
                &said(&words),
                pages.iter().map(|t| (t.0 * M, t.1 * M)).collect(),
            );
            // (a sign of them in that minute, or one before and one after it no more than ten minutes apart)
            let sign: Vec<bool> = (0..200)
                .map(|t| {
                    words.iter().any(|w| w.0 - 2 <= t && t < w.0)
                        || pages.iter().any(|x| x.0 <= t && t < x.1)
                })
                .collect();
            let there: Vec<bool> = (0..200)
                .map(|t| {
                    let before = (0..=t).rev().find(|x| sign[*x]);
                    let after = (t..200).find(|x| sign[*x]);
                    matches!((before, after), (Some(b), Some(a)) if a <= b + 11)
                })
                .collect();
            for t in 0..200 {
                let on = |v: &[Time]| {
                    v.iter()
                        .any(|x| x.0 <= t as i64 * M && (t as i64) * M < x.1)
                };
                assert_eq!(on(&p.all), there[t], "{words:?} {pages:?} at {t}");
                let whose: Vec<&str> =
                    p.on.iter()
                        .filter(|x| on(x.1))
                        .map(|x| x.0.1.as_str())
                        .collect();
                // (the next words of the same stretch; after its last ones, theirs)
                let mut want = None;
                if there[t] {
                    let from = (0..=t).rev().take_while(|x| there[*x]).last().unwrap();
                    let to = (t..200).take_while(|x| there[*x]).last().unwrap() + 1;
                    let mut here: Vec<_> = words
                        .iter()
                        .filter(|w| (from as i64..=to as i64).contains(&w.0))
                        .collect();
                    here.sort();
                    let after = here.iter().find(|w| w.0 > t as i64);
                    want = after.or(here.last()).map(|w| w.1);
                }
                assert_eq!(
                    whose,
                    Vec::from_iter(want),
                    "{words:?} {pages:?} whose at {t}"
                );
            }
        }
    }

    #[test]
    fn what_two_have_in_common_and_what_lies_outside() {
        let a = [(0, 10), (20, 30), (40, 50)];
        let b = [(5, 22), (25, 27), (50, 60)];
        assert_eq!(common(&a, &b), [(5, 10), (20, 22), (25, 27)]);
        assert_eq!(common(&b, &a), common(&a, &b));
        assert_eq!(without(&a, &b), [(0, 5), (22, 25), (27, 30), (40, 50)]);
        assert_eq!(without(&b, &a), [(10, 20), (50, 60)]);
        assert_eq!(without(&a, &[]), a);
        assert_eq!(without(&a, &[(0, 100)]), []);
        assert_eq!((common(&a, &[]), without(&[], &b)), (vec![], vec![]));
        // (held to a count moment by moment, over many made-up ones)
        let mut next = numbers(7);
        for _ in 0..2000 {
            let mut make = || {
                let v = (0..next(6)).map(|_| (next(40) as i64, next(12) as i64));
                joined(v.map(|(a, n)| (a, a + n + 1)).collect(), 0)
            };
            let (a, b) = (make(), make());
            let on = |v: &[Time], t: i64| v.iter().any(|x| x.0 <= t && t < x.1);
            let (c, w) = (common(&a, &b), without(&a, &b));
            for t in 0..60 {
                assert_eq!(on(&c, t), on(&a, t) && on(&b, t), "{a:?} {b:?} at {t}");
                assert_eq!(on(&w, t), on(&a, t) && !on(&b, t), "{a:?} {b:?} at {t}");
            }
            let long = |v: &[Time]| v.iter().map(|x| x.1 - x.0).sum::<i64>();
            assert_eq!(long(&c) + long(&w), long(&a));
        }
    }
}
