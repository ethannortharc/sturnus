//! The `do` words the apps' action takes, as the plugin declares them (`routes::DOS`, its `Builtin::dos`: what the usage
//! plugin counts the person's actions on apps by), held to what the action dispatches (`Apps::act`, the arms of its
//! `match` in `src/routes.rs`): a word added there and not here would be counted as `apps/other`, and one here that
//! the action does not take would be a caller's word kept as a name.

use std::collections::BTreeSet;

/// The words of the arms of the first `match` in the function of SRC whose line begins HEAD, up to its `_` arm.
fn arms_of(src: &str, head: &str) -> BTreeSet<String> {
    let lines: Vec<&str> = src.lines().collect();
    let at = lines
        .iter()
        .position(|l| l.starts_with(head))
        .unwrap_or_else(|| panic!("no {head} in the source"));
    let m = (at..lines.len())
        .find(|i| lines[*i].trim_start().starts_with("match ") && lines[*i].ends_with('{'))
        .expect("its match");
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
    panic!("the match of {head} has no `_` arm");
}

#[test]
fn the_dos_declared_are_those_the_action_dispatches() {
    let arms = arms_of(include_str!("../src/routes.rs"), "    pub fn act(");
    let declared: BTreeSet<String> = sturnus_apps::routes::DOS
        .iter()
        .map(|d| d.to_string())
        .collect();
    assert_eq!(declared, arms);
    assert_eq!(
        declared.len(),
        sturnus_apps::routes::DOS.len(),
        "a word twice"
    );
    assert_eq!(sturnus_apps::builtin().dos, sturnus_apps::routes::DOS);
}
