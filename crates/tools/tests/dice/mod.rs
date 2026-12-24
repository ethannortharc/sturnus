//! Numbers that look like chance, the same each time: what the made-up lines and scripts are made of.
#![allow(dead_code)]

/// The number to go on from, and how many names were given.
pub struct Dice(pub u64, pub usize);

impl Dice {
    pub fn roll(&mut self, n: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 33) % n as u64) as usize
    }

    pub fn name(&mut self) -> String {
        self.1 += 1;
        format!("go{}", self.1)
    }

    pub fn of<'a>(&mut self, l: &[&'a str]) -> &'a str {
        l[self.roll(l.len())]
    }
}

/// What the environment says for K, a number; else OR.
pub fn number(k: &str, or: u64) -> u64 {
    let v = std::env::var(k).ok();
    v.and_then(|v| v.parse().ok()).unwrap_or(or)
}
