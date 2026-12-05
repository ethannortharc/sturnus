//! Python's `difflib.SequenceMatcher`, as far as Sturnus asks it: how alike two sequences are (`ratio`), and the
//! blocks that match on which that rests. Ported from the Python 3.9 library, step for step: the same longest-match
//! search (b2j, junk, the "popular" elements of a long second sequence left out), the same order of the blocks, the
//! same arithmetic, so that a threshold such as 0.84 falls where it falls in the Python.
//!
//! A string is compared as Python compares one: as a sequence of characters (code points), not of bytes.

use std::collections::{HashMap, HashSet};
use std::hash::Hash;

/// A block that matches: `a[i..i + size] == b[j..j + size]` (Python's `Match(a, b, size)`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Match {
    pub a: usize,
    pub b: usize,
    pub size: usize,
}

/// `SequenceMatcher(isjunk, a, b, autojunk)`.
pub struct SequenceMatcher<'f, T> {
    a: Vec<T>,
    b: Vec<T>,
    b2j: HashMap<T, Vec<usize>>,
    bjunk: HashSet<T>,
    bpopular: HashSet<T>,
    matching_blocks: Option<Vec<Match>>,
    isjunk: Option<&'f dyn Fn(&T) -> bool>,
    autojunk: bool,
}

impl<'f, T: Eq + Hash + Clone> SequenceMatcher<'f, T> {
    pub fn new(
        isjunk: Option<&'f dyn Fn(&T) -> bool>,
        a: Vec<T>,
        b: Vec<T>,
        autojunk: bool,
    ) -> Self {
        let mut s = SequenceMatcher {
            a,
            b: Vec::new(),
            b2j: HashMap::new(),
            bjunk: HashSet::new(),
            bpopular: HashSet::new(),
            matching_blocks: None,
            isjunk,
            autojunk,
        };
        s.set_seq2(b);
        s
    }

    pub fn set_seq1(&mut self, a: Vec<T>) {
        self.a = a;
        self.matching_blocks = None;
    }

    pub fn set_seq2(&mut self, b: Vec<T>) {
        self.b = b;
        self.matching_blocks = None;
        self.chain_b();
    }

    fn chain_b(&mut self) {
        let mut b2j: HashMap<T, Vec<usize>> = HashMap::new();
        for (i, elt) in self.b.iter().enumerate() {
            b2j.entry(elt.clone()).or_default().push(i);
        }
        let mut junk = HashSet::new();
        if let Some(isjunk) = self.isjunk {
            for elt in b2j.keys() {
                if isjunk(elt) {
                    junk.insert(elt.clone());
                }
            }
            for elt in &junk {
                b2j.remove(elt);
            }
        }
        let mut popular = HashSet::new();
        let n = self.b.len();
        if self.autojunk && n >= 200 {
            let ntest = n / 100 + 1;
            for (elt, idxs) in &b2j {
                if idxs.len() > ntest {
                    popular.insert(elt.clone());
                }
            }
            for elt in &popular {
                b2j.remove(elt);
            }
        }
        self.b2j = b2j;
        self.bjunk = junk;
        self.bpopular = popular;
    }

    /// The elements of `b` left out as popular (autojunk), as Python's `bpopular`.
    pub fn bpopular(&self) -> &HashSet<T> {
        &self.bpopular
    }

    /// The longest matching block in `a[alo..ahi]` and `b[blo..bhi]`: of several as long, the one that starts earliest
    /// in `a`, and of those the one that starts earliest in `b`; extended by junk on either side as Python does.
    pub fn find_longest_match(&self, alo: usize, ahi: usize, blo: usize, bhi: usize) -> Match {
        let (a, b) = (&self.a, &self.b);
        let isbjunk = |x: &T| self.bjunk.contains(x);
        let (mut besti, mut bestj, mut bestsize) = (alo, blo, 0usize);
        let mut j2len: HashMap<usize, usize> = HashMap::new();
        for (i, ai) in a.iter().enumerate().take(ahi).skip(alo) {
            let mut newj2len: HashMap<usize, usize> = HashMap::new();
            if let Some(js) = self.b2j.get(ai) {
                for &j in js {
                    if j < blo {
                        continue;
                    }
                    if j >= bhi {
                        break;
                    }
                    let k = j
                        .checked_sub(1)
                        .and_then(|p| j2len.get(&p))
                        .copied()
                        .unwrap_or(0)
                        + 1;
                    newj2len.insert(j, k);
                    if k > bestsize {
                        besti = i + 1 - k;
                        bestj = j + 1 - k;
                        bestsize = k;
                    }
                }
            }
            j2len = newj2len;
        }
        while besti > alo && bestj > blo && !isbjunk(&b[bestj - 1]) && a[besti - 1] == b[bestj - 1]
        {
            besti -= 1;
            bestj -= 1;
            bestsize += 1;
        }
        while besti + bestsize < ahi
            && bestj + bestsize < bhi
            && !isbjunk(&b[bestj + bestsize])
            && a[besti + bestsize] == b[bestj + bestsize]
        {
            bestsize += 1;
        }
        while besti > alo && bestj > blo && isbjunk(&b[bestj - 1]) && a[besti - 1] == b[bestj - 1] {
            besti -= 1;
            bestj -= 1;
            bestsize += 1;
        }
        while besti + bestsize < ahi
            && bestj + bestsize < bhi
            && isbjunk(&b[bestj + bestsize])
            && a[besti + bestsize] == b[bestj + bestsize]
        {
            bestsize += 1;
        }
        Match {
            a: besti,
            b: bestj,
            size: bestsize,
        }
    }

    /// The matching blocks, in order, adjacent ones run together, ending with `(len(a), len(b), 0)`.
    pub fn get_matching_blocks(&mut self) -> Vec<Match> {
        if let Some(m) = &self.matching_blocks {
            return m.clone();
        }
        let (la, lb) = (self.a.len(), self.b.len());
        let mut queue = vec![(0, la, 0, lb)];
        let mut blocks = Vec::new();
        while let Some((alo, ahi, blo, bhi)) = queue.pop() {
            let x = self.find_longest_match(alo, ahi, blo, bhi);
            let (i, j, k) = (x.a, x.b, x.size);
            if k > 0 {
                blocks.push(x);
                if alo < i && blo < j {
                    queue.push((alo, i, blo, j));
                }
                if i + k < ahi && j + k < bhi {
                    queue.push((i + k, ahi, j + k, bhi));
                }
            }
        }
        blocks.sort();
        let (mut i1, mut j1, mut k1) = (0, 0, 0);
        let mut non_adjacent = Vec::new();
        for m in blocks {
            if i1 + k1 == m.a && j1 + k1 == m.b {
                k1 += m.size;
            } else {
                if k1 > 0 {
                    non_adjacent.push(Match {
                        a: i1,
                        b: j1,
                        size: k1,
                    });
                }
                (i1, j1, k1) = (m.a, m.b, m.size);
            }
        }
        if k1 > 0 {
            non_adjacent.push(Match {
                a: i1,
                b: j1,
                size: k1,
            });
        }
        non_adjacent.push(Match {
            a: la,
            b: lb,
            size: 0,
        });
        self.matching_blocks = Some(non_adjacent.clone());
        non_adjacent
    }

    /// `2.0 * M / T`: M the elements matched, T the elements of both; 1.0 when both are empty.
    pub fn ratio(&mut self) -> f64 {
        let matches: usize = self.get_matching_blocks().iter().map(|m| m.size).sum();
        calculate_ratio(matches, self.a.len() + self.b.len())
    }
}

fn calculate_ratio(matches: usize, length: usize) -> f64 {
    if length > 0 {
        2.0 * matches as f64 / length as f64
    } else {
        1.0
    }
}

/// `difflib.SequenceMatcher(None, a, b).ratio()` of two strings.
pub fn ratio(a: &str, b: &str) -> f64 {
    SequenceMatcher::new(None, a.chars().collect(), b.chars().collect(), true).ratio()
}

#[cfg(test)]
mod tests {
    use super::*;

    // (each written down from Python 3.9's own `difflib.SequenceMatcher(None, a, b).ratio()`, as `repr` gives it)
    #[test]
    fn ratios_are_python_s_to_the_last_digit() {
        for (a, b, want) in TABLE {
            assert_eq!(
                ratio(a, b).to_bits(),
                want.to_bits(),
                "{a:?} {b:?}: {} != {want}",
                ratio(a, b)
            );
        }
    }

    #[test]
    fn matching_blocks_are_python_s() {
        let mut s = SequenceMatcher::new(
            None,
            "abxcd".chars().collect(),
            "abcd".chars().collect(),
            true,
        );
        assert_eq!(
            s.get_matching_blocks(),
            vec![
                Match {
                    a: 0,
                    b: 0,
                    size: 2
                },
                Match {
                    a: 3,
                    b: 2,
                    size: 2
                },
                Match {
                    a: 5,
                    b: 4,
                    size: 0
                }
            ]
        );
        // (the example of Python's documentation, with blanks as junk)
        let junk = |c: &char| *c == ' ';
        let s = SequenceMatcher::new(
            Some(&junk),
            " abcd".chars().collect(),
            "abcd abcd".chars().collect(),
            true,
        );
        assert_eq!(
            s.find_longest_match(0, 5, 0, 9),
            Match {
                a: 1,
                b: 0,
                size: 4
            }
        );
        let mut s = SequenceMatcher::new(
            None,
            " abcd".chars().collect(),
            "abcd abcd".chars().collect(),
            true,
        );
        assert_eq!(
            s.find_longest_match(0, 5, 0, 9),
            Match {
                a: 0,
                b: 4,
                size: 5
            }
        );
        assert_eq!(
            SequenceMatcher::new(
                Some(&junk),
                "private Thread currentThread;".chars().collect(),
                "private volatile Thread currentThread;".chars().collect(),
                true
            )
            .ratio()
            .to_bits(),
            0.8656716417910447f64.to_bits()
        );
        s.set_seq1("abcd".chars().collect());
        assert_eq!(s.ratio(), 2.0 * 4.0 / 13.0);
    }

    #[test]
    fn a_long_second_sequence_leaves_its_popular_elements_out() {
        // (as Python gives them: 210 long, so more than three of one element is popular; 199 long, none is)
        let b: Vec<char> = format!("{}{}", "x".repeat(150), "abcdefghij".repeat(6))
            .chars()
            .collect();
        let s = SequenceMatcher::new(None, "xxxabc".chars().collect(), b, true);
        let mut popular: Vec<char> = s.bpopular().iter().copied().collect();
        popular.sort();
        assert_eq!(popular, "abcdefghijx".chars().collect::<Vec<_>>());
        let b: Vec<char> = format!(
            "{}{}{}",
            "x".repeat(150),
            "abcdefghij".repeat(4),
            "klm".repeat(3)
        )
        .chars()
        .collect();
        assert!(
            SequenceMatcher::new(None, "xxxabc".chars().collect(), b, true)
                .bpopular()
                .is_empty()
        );
    }

    const TABLE: &[(&str, &str, f64)] = &[
        ("flexyproxy", "flexproxy", 0.9473684210526315),
        ("flex-proxy", "flexproxy", 0.9473684210526315),
        ("proxyflex", "flexproxy", 0.5555555555555556),
        ("reeder", "reader", 0.8333333333333334),
        ("librari", "library", 0.8571428571428571),
        ("flexproxi", "flexproxy", 0.8888888888888888),
        ("flexyproxy", "flexproxi", 0.8421052631578947),
        ("openapi", "configs", 0.42857142857142855),
        ("config", "configs", 0.9230769230769231),
        ("proxy", "flexproxy", 0.7142857142857143),
        ("", "", 1.0),
        ("", "a", 0.0),
        ("a", "", 0.0),
        ("abc", "abc", 1.0),
        ("abcd", "bcde", 0.75),
        ("quelea", "queleaa", 0.9230769230769231),
        ("reading room", "reading", 0.7368421052631579),
        ("控制台", "控制台台", 0.8571428571428571),
        ("控制台", "控制", 0.8),
        ("一壶千年", "一壶千年的游戏", 0.7272727272727273),
        ("flexproxy 控制台", "flexproxy", 0.8181818181818182),
        ("游戏工作台", "游戏台", 0.75),
        ("touhu", "tohu", 0.8888888888888888),
        ("garrulus", "garulus", 0.9333333333333333),
        ("nucifraga", "nucifrage", 0.8888888888888888),
        ("sturnus", "saturn", 0.7692307692307693),
        ("aaaa", "aa", 0.6666666666666666),
        ("abab", "baba", 0.75),
        (
            "the quick brown fox",
            "the quick brown dog",
            0.8947368421052632,
        ),
        ("mañana", "manana", 0.6666666666666666),
        ("🙂ab", "ab🙂", 0.6666666666666666),
        ("aaaaaaaaaab", "baaaaaaaaaa", 0.9090909090909091),
    ];

    #[test]
    fn long_sequences_too() {
        // (the second at least 200 long: its popular elements are junk, as Python has it)
        let x = format!("{}{}", "x".repeat(150), "abcdefghij".repeat(6));
        let lorem = "lorem ipsum dolor sit amet ".repeat(10);
        let lorem2 = "lorem ipsum dolor sit amet, consectetur ".repeat(6);
        let (ab, ba) = (
            "ab".repeat(120),
            format!("{}{}", "ba".repeat(110), "c".repeat(30)),
        );
        for (a, b, want) in [
            (x.as_str(), "xxxabcdefghij", 0.11659192825112108f64),
            ("xxxabcdefghij", x.as_str(), 0.026905829596412557),
            (ab.as_str(), ba.as_str(), 0.0),
            (lorem.as_str(), lorem2.as_str(), 0.10196078431372549),
        ] {
            assert_eq!(
                ratio(a, b).to_bits(),
                want.to_bits(),
                "{a:?} {b:?}: {}",
                ratio(a, b)
            );
        }
    }
}
