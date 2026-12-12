//! The `do` words publish's action takes, as the plugin declares them (its `Builtin::dos`: what the usage plugin counts
//! the person's actions on publish by), held to what the action dispatches (`Publish::act`, the arms of
//! `match word("do")` in `src/routes.rs`): a word added there and not declared would be counted as `publish/other`,
//! and one declared that the action does not take would be a caller's word kept as a name.

use std::collections::BTreeSet;

/// The words of the arms of `match word("do").as_str() {` in SRC, up to its `_` arm.
fn arms_of(src: &str) -> BTreeSet<String> {
    let lines: Vec<&str> = src.lines().collect();
    let heads: Vec<usize> = (0..lines.len())
        .filter(|i| lines[*i].trim() == r#"match word("do").as_str() {"#)
        .collect();
    assert_eq!(heads.len(), 1, "one place dispatches on `do`");
    let m = heads[0];
    let indent = " ".repeat(lines[m].len() - lines[m].trim_start().len() + 4);
    let mut out = BTreeSet::new();
    for l in &lines[m + 1..] {
        let Some(arm) = l.strip_prefix(&indent) else {
            continue;
        };
        if arm.starts_with("_ =>") {
            return out;
        }
        if !arm.starts_with('"') {
            continue;
        }
        let pats = arm
            .split(" =>")
            .next()
            .unwrap()
            .split(" if ")
            .next()
            .unwrap();
        for p in pats.split(" | ") {
            out.insert(p.trim().trim_matches('"').to_string());
        }
    }
    panic!("the match on `do` has no `_` arm");
}

#[test]
fn the_dos_declared_are_those_the_action_dispatches() {
    let arms = arms_of(include_str!("../src/routes.rs"));
    let dos = sturnus_publish::builtin().dos;
    let declared: BTreeSet<String> = dos.iter().map(|d| d.to_string()).collect();
    assert_eq!(declared, arms);
    assert_eq!(declared.len(), dos.len(), "a word twice");
    assert!(arms.len() >= 20, "{arms:?}");
}
