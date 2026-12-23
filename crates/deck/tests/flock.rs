//! What moves on the desk (`web/desk.js`), run in node as a browser runs it (`flock_page.js`): the flock is drawn
//! thirty times a second and no more, and flies as quick on every screen; what runs shows it now and then, not without
//! end. Everything on the desk that is glass is blurred anew with each picture, so how many there are is what it costs.

use std::io::Write;

use serde_json::{Value, json};

fn root() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// What `flock_page.js` printed; None where there is no node.
fn seen() -> Option<Value> {
    if std::process::Command::new("node")
        .arg("--version")
        .output()
        .is_err()
    {
        eprintln!("no node here: the page is not run");
        return None;
    }
    let mut p = std::process::Command::new("node")
        .arg(root().join("crates/deck/tests/flock_page.js"))
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("node");
    let page = std::fs::read(root().join("web/desk.js")).unwrap();
    p.stdin.take().unwrap().write_all(&page).unwrap();
    let out = p.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    Some(serde_json::from_slice(&out.stdout).unwrap())
}

#[test]
fn the_flock_is_drawn_thirty_times_a_second_and_flies_as_quick_on_every_screen() {
    let Some(d) = seen() else { return };
    let of = |hz: &str, k: &str| d["screens"][hz][k].as_f64().unwrap();
    for hz in ["50", "60", "75", "90", "100", "120", "144", "165", "240"] {
        let (pictures, steps) = (of(hz, "pictures"), of(hz, "steps"));
        assert!((240.0..=303.0).contains(&pictures), "{hz}: {d}");
        assert!((590.0..=605.0).contains(&steps), "{hz}: {d}");
        assert!(
            (of(hz, "clock") / of("60", "clock") - 1.0).abs() < 0.02,
            "{d}"
        );
        assert!(of(hz, "birds") > 300.0 && of(hz, "fit") == 1.0, "{hz}: {d}");
        assert_eq!(
            d["screens"][hz]["after"],
            json!([0, 0]),
            "off the desk nothing runs"
        );
    }
    assert_eq!(
        (of("60", "pictures"), of("120", "pictures")),
        (301.0, 300.0)
    );
    // (a machine that takes long over each picture has fewer birds to draw)
    for k in ["slow", "slower"] {
        assert!(d[k]["fit"].as_f64().unwrap() < 1.0, "{k}: {d}");
    }
}

#[test]
fn what_runs_shows_it_now_and_then_and_not_out_of_sight() {
    let Some(d) = seen() else { return };
    let (on, off) = (true, false);
    assert_eq!(
        d["beat"],
        json!([on, on, off, off, off, on, on, off, off, off])
    );
    assert_eq!(d["hidden"], json!([off, off, off, off, off, off]));
    assert_eq!(d["anew"], json!([on, "--beat-600ms"]));
    assert_eq!(d["after"], json!(off));
    // (nothing that is always on the desk goes on without end)
    let css = std::fs::read_to_string(root().join("web/desk.css")).unwrap();
    let page = std::fs::read_to_string(root().join("web/desk.js")).unwrap();
    for l in css.lines().filter(|l| l.contains("infinite")) {
        assert!(!l.contains(".dk-now") && !l.contains(".dk-pill"), "{l}");
    }
    for l in [
        ".dk-now .dk-ping::after, .dk-pill .dk-ping::after { animation: none; }",
        ".dk-now.beat .dk-ping::after, .dk-pill.beat .dk-ping::after { animation: dk-ping 1.7s ",
        ".dk-now.beat .tk i::before { animation: dk-glide 1.7s ",
    ] {
        assert!(css.contains(l), "{l}");
    }
    assert!(
        page.contains("DK_GLIDE = 1700;"),
        "as long as the two above"
    );
}
