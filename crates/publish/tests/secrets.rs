//! The small credential layer: a secret is set, known to be there, used by the deck's own code, and taken away; its
//! value is never in an answer, the record or a fault; its file is this user's alone; a link in its place is refused.

mod w;

use std::os::unix::fs::PermissionsExt;

use serde_json::json;
use sturnus_publish::secrets::{self, Secrets};
use w::{W, contains};

/// A made-up key, written in parts (a host's push protection refuses a key written whole).
fn key() -> String {
    concat!("AIza", "Sy", "Test0nlyNotARealKey", "0123456789ab").to_string()
}

fn mode(p: &std::path::Path) -> u32 {
    std::fs::symlink_metadata(p).unwrap().permissions().mode() & 0o777
}

#[test]
fn a_secret_is_set_known_used_and_taken_away() {
    let w = W::new();
    let s = &w.p.secrets;
    assert!(!s.has("youtube_api_key"));
    let (ok, v) = w.act(
        json!({"do": "secret_set", "name": "youtube_api_key", "value": format!("  {}\n", key())}),
    );
    assert!(ok, "{v}");
    // (the answer says the name, never the value)
    assert!(!v.to_string().contains(&key()), "{v}");
    assert!(s.has("youtube_api_key"));
    let dir = secrets::folder();
    assert_eq!(mode(&dir), 0o700);
    assert_eq!(mode(&dir.join("youtube_api_key")), 0o600);
    assert_eq!(
        std::fs::read_to_string(dir.join("youtube_api_key")).unwrap(),
        key()
    );
    let listed = s.list();
    assert_eq!(listed.len(), 1);
    assert!(listed[0].about.set > 0.0 && listed[0].about.used == 0.0);
    // used by the deck's own code: when and by what is kept beside it
    assert_eq!(
        s.get("youtube_api_key", "a test", 42.0).as_deref(),
        Some(key().as_str())
    );
    let k = &s.list()[0];
    assert_eq!((k.about.used, k.about.by.as_str()), (42.0, "a test"));
    // the page is told whether it is set and when it was used, never what it is
    let g = w.get();
    let yt = g["platforms"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == "youtube")
        .unwrap();
    assert_eq!(yt["secrets"][0]["set"], json!(true));
    assert_eq!(yt["secrets"][0]["used_at"], json!(42.0));
    let (_, raw) = w.get_raw("");
    assert!(!contains(&raw, &key()), "the answer holds the secret");
    assert!(
        !contains(&w.record_bytes(), &key()),
        "the record holds the secret"
    );
    // taken away
    w.ok(json!({"do": "secret_drop", "name": "youtube_api_key"}));
    assert!(!s.has("youtube_api_key"));
    assert!(!dir.join("youtube_api_key").exists());
    assert!(!dir.join(".youtube_api_key.about").exists());
}

/// Several windows of the deck keep one at the same time: each is told it was kept only where it was, and what stands
/// after is the whole of one of them.
#[test]
fn two_at_once_do_not_write_into_each_other() {
    let w = W::new();
    let values: Vec<String> = (0..4)
        .map(|n| format!("{}-{}", key(), n.to_string().repeat(200)))
        .collect();
    std::thread::scope(|s| {
        for v in &values {
            s.spawn(|| {
                for _ in 0..25 {
                    let s = secrets::Secrets::files(secrets::folder());
                    s.set("youtube_api_key", v, 1.0).unwrap();
                    let now = s.peek("youtube_api_key");
                    assert!(now.is_some_and(|n| values.contains(&n)));
                }
            });
        }
    });
    let left: Vec<String> = std::fs::read_dir(secrets::folder())
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|n| n.ends_with(".part"))
        .collect();
    assert!(left.is_empty(), "{left:?}");
    drop(w);
}

#[test]
fn names_and_values_are_held_to_their_shape() {
    let w = W::new();
    for bad in ["../x", "A", "a-b", "", &"a".repeat(41)] {
        let why = w.refused(json!({"do": "secret_set", "name": bad, "value": "value-0f-mine"}));
        assert!(!why.contains("value-0f-mine"), "{why}");
    }
    let why = w.refused(json!({"do": "secret_set", "name": "k", "value": "two\nlines"}));
    assert!(
        !why.contains("two"),
        "a refusal does not say the value: {why}"
    );
    w.refused(json!({"do": "secret_set", "name": "k", "value": "   "}));
    assert!(w.p.secrets.list().is_empty());
}

#[test]
fn a_link_in_its_place_is_refused() {
    let w = W::new();
    let dir = secrets::folder();
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
    let elsewhere = w.dir.path().join("someone-elses-file");
    std::fs::write(&elsewhere, "theirs").unwrap();
    std::os::unix::fs::symlink(&elsewhere, dir.join("k")).unwrap();
    // not written through, not read through
    w.refused(json!({"do": "secret_set", "name": "k", "value": "mine-0123"}));
    assert_eq!(std::fs::read_to_string(&elsewhere).unwrap(), "theirs");
    assert!(!w.p.secrets.has("k"));
    assert_eq!(w.p.secrets.get("k", "test", 1.0), None);
    // the folder itself a link: nothing kept there
    let w2 = w.dir.path().join("other-secrets");
    std::fs::create_dir_all(&w2).unwrap();
    let linked = w.dir.path().join("linked-secrets");
    std::os::unix::fs::symlink(&w2, &linked).unwrap();
    let s = Secrets::files(linked);
    assert!(s.set("k", "mine-0123", 1.0).is_err());
    assert!(std::fs::read_dir(&w2).unwrap().next().is_none());
    // a folder others may read is closed as it is used
    let open = w.dir.path().join("open-secrets");
    std::fs::create_dir_all(&open).unwrap();
    std::fs::set_permissions(&open, std::fs::Permissions::from_mode(0o755)).unwrap();
    Secrets::files(open.clone())
        .set("k", "mine-0123", 1.0)
        .unwrap();
    assert_eq!(mode(&open), 0o700);
}

#[test]
fn a_session_has_no_word_for_a_secret() {
    let w = W::new();
    w.p.secrets.set("youtube_api_key", &key(), 1.0).unwrap();
    for words in [
        vec!["secret", "set", "x"],
        vec!["secrets"],
        vec!["get", "youtube_api_key"],
    ] {
        let args: Vec<String> = words.iter().map(|s| s.to_string()).collect();
        let (said, code) = sturnus_publish::cli::run(Some("claude-a"), &w.work(), &args);
        assert_eq!(code, 2, "{words:?}: {said}");
        assert!(!said.contains(&key()));
    }
    // what a session reads of the platforms names the secret and says nothing of it
    let (code, text) = w.session("claude-a", "platforms", json!({}));
    assert_eq!(code, 0);
    assert!(!text.contains(&key()));
    // and no kind of question reads one
    for kind in ["secret", "secret-get", "secrets"] {
        let (code, _) = w.session("claude-a", kind, json!({"name": "youtube_api_key"}));
        assert_ne!(code, 0, "{kind}");
    }
}
