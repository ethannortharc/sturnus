//! Two faults of kept.py the port put right as it went (porting.md, "Found on the way"), held by a test: what the
//! whole process shares (its environment, its folder) is changed here, so this is a test binary of its own, with one
//! test, and nothing else runs beside it.

use std::path::Path;

#[test]
fn fixed_in_0451_what_the_process_shares() {
    // `STURNUS_QUIET` that `float()` cannot read stopped the Python at import: the Rust takes 20.
    // SAFETY: the only test of this binary, run before it reads the environment anywhere else.
    unsafe { std::env::set_var("STURNUS_QUIET", "soon") };
    assert_eq!(*sturnus_store::QUIET, 20.0);

    // `Book('x.db')`, a path with no folder in it, failed at `os.makedirs('')`: the Rust opens it where the program
    // stands.
    let dir = tempfile::tempdir().unwrap();
    let was = std::env::current_dir().unwrap();
    std::env::set_current_dir(dir.path()).unwrap();
    let opened = sturnus_store::Book::new(Some(Path::new("x.db"))).and_then(|b| {
        b.add("t", "", "claude", None, "", Some(1.0))
            .map(|k| (b.fts, k))
    });
    std::env::set_current_dir(was).unwrap();
    let (fts, kid) = opened.unwrap();
    assert!(fts);
    assert!(kid.starts_with("s-"), "{kid}");
    assert!(dir.path().join("x.db").is_file());
}
