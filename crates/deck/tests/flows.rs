//! A team's workflow on the deck's side (new in 0.45.2): the words it adds to an agent's command line, and
//! `amail workflow …` over files of the test's own.
//!
//!     cargo test -p sturnus-deck --test flows

use serde_json::json;
use sturnus_deck::matters::{flows_cli, how_words};
use sturnus_teams::flows::Files;

fn args(a: &[&str]) -> Vec<String> {
    a.iter().map(|x| x.to_string()).collect()
}

#[test]
fn each_word_a_workflow_adds_is_one_option_with_one_value() {
    let how = json!({"model": "sonnet", "effort": "high", "mode": "acceptEdits",
        "allow": ["Bash(cargo test:*)", "Edit"], "deny": ["WebSearch"]});
    let words = how_words("claude", how.as_object().unwrap());
    assert_eq!(
        words[..6],
        [
            "--model",
            "sonnet",
            "--effort",
            "high",
            "--permission-mode",
            "acceptEdits"
        ]
    );
    // (the tools as settings: one value, so that what follows on the command line, the prompt, stays the prompt)
    assert_eq!((words.len(), words[6].as_str()), (8, "--settings"));
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&words[7]).unwrap(),
        json!({"permissions": {"allow": ["Bash(cargo test:*)", "Edit"], "deny": ["WebSearch"]}})
    );
    assert!(words.iter().all(|w| !w.contains('\n')));
    // a folder beside the one it works in that is its to write in (the engine's word: a team's own folder), when it
    // is there and a whole path; with how it asks alone, settings that say only that
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().to_string_lossy().into_owned();
    let how =
        json!({"mode": "acceptEdits", "dirs": [dir, "relative/one", "/no/such/folder/here", 7]});
    let words = how_words("claude", how.as_object().unwrap());
    assert_eq!(
        words[..3],
        ["--permission-mode", "acceptEdits", "--settings"]
    );
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&words[3]).unwrap(),
        json!({"permissions": {"additionalDirectories": [dir]}})
    );
    // nothing said, nothing added; and another agent is started as it always is
    assert!(how_words("claude", json!({}).as_object().unwrap()).is_empty());
    assert!(how_words("codex", how.as_object().unwrap()).is_empty());
    // what no file may say reaches no command line, wherever it came from
    let not_theirs = json!({"model": "--dangerously-skip-permissions", "mode": "bypassPermissions", "effort": "-x"});
    assert!(how_words("claude", not_theirs.as_object().unwrap()).is_empty());
    // (nor one that only plans: a step has to write its result)
    assert!(how_words("claude", json!({"mode": "plan"}).as_object().unwrap()).is_empty());
    assert_eq!(
        how_words(
            "claude",
            json!({"deny": ["WebFetch"], "model": ""})
                .as_object()
                .unwrap()
        ),
        ["--settings", r#"{"permissions":{"deny":["WebFetch"]}}"#]
    );
}

#[test]
fn amail_workflow_lists_shows_checks_and_copies() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = std::fs::canonicalize(tmp.path()).unwrap();
    let here = std::fs::canonicalize(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
        .unwrap()
        .to_string_lossy()
        .into_owned();
    let files = Files {
        own: dir.join("own").to_string_lossy().into_owned(),
        here,
    };
    let cwd = dir.to_string_lossy().into_owned();
    let run = |a: &[&str]| flows_cli::run(&files, &cwd, &args(a));

    // what the program ships
    let (said, code) = run(&[]);
    assert_eq!(code, 0, "{said}");
    assert!(
        said.contains("build  shipped   Build: standard (写代码：标准)")
            && said.contains("lean   shipped   Build: lean (写代码：省额度)  [plan: model opus | piece: model sonnet | accept: model opus]"),
        "{said}"
    );
    let (said, code) = run(&["show", "lean"]);
    assert_eq!(code, 0, "{said}");
    for part in [
        "lean  Build: lean (写代码：省额度)",
        "/teams/workflows/lean.json (shipped)",
        "    piece  piece.md  (",
        "    piece  model sonnet",
        "  limits: at most 12 pieces, 2 tries a piece, 1 round(s) of fixes, up to 8 agents",
        "  rules: none",
        "  inputs: none",
    ] {
        assert!(said.contains(part), "{part}\n{said}");
    }
    assert_eq!(run(&["show", "none-such"]).1, 1);
    assert_eq!(run(&["check", "build"]), ("build: right".to_string(), 0));

    // a copy to make one's own, changed, checked
    let (said, code) = run(&["new", "careful", "--from", "lean"]);
    assert_eq!(code, 0, "{said}");
    let file = dir.join("own/workflows/careful.json");
    assert!(said.starts_with(&*file.to_string_lossy()), "{said}");
    assert_eq!(run(&["new", "careful"]).1, 1, "written over");
    // (a link of that name is there already too, whatever it points to: nothing is written through it)
    std::os::unix::fs::symlink(
        dir.join("planted.json"),
        dir.join("own/workflows/linked.json"),
    )
    .unwrap();
    assert_eq!(run(&["new", "linked"]).1, 1);
    assert!(!dir.join("planted.json").exists());
    assert_eq!(run(&["new", "../x"]).1, 2);
    assert_eq!(run(&["new", "p", "--project"]).1, 2, "no repository here");
    let mut w: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    w["name_en"] = json!("Careful");
    w["rules"] = json!(["Tests first."]);
    w["inputs"] = json!([{"name": "ticket", "label_en": "Ticket", "required": true}]);
    w["agent"] = json!({"mode": "bypassPermissions"});
    std::fs::write(&file, w.to_string()).unwrap();
    let (said, code) = run(&["check", "careful"]);
    assert!(
        code == 1 && said.contains("  - agent.mode is one of acceptEdits"),
        "{said}"
    );
    w["agent"] = json!({"mode": "acceptEdits", "deny": ["WebSearch"]});
    w["skills"]["piece"] = json!("careful-piece.md");
    std::fs::write(&file, w.to_string()).unwrap();
    let (said, code) = run(&["check", "careful"]);
    assert!(
        code == 1 && said.contains("  - no skill file for the step piece"),
        "{said}"
    );
    std::fs::create_dir_all(dir.join("own/skills")).unwrap();
    std::fs::write(
        dir.join("own/skills/careful-piece.md"),
        "Do {{id}} for {{ticket}}.",
    )
    .unwrap();
    assert_eq!(
        run(&["check", "careful"]),
        ("careful: right".to_string(), 0)
    );
    // a file by its path, wherever it lies
    let (said, code) = run(&["check", "own/workflows/careful.json"]);
    assert!(code == 0 && said.ends_with("careful.json: right"), "{said}");
    std::fs::write(dir.join("draft.json"), "{not json").unwrap();
    assert_eq!(run(&["check", "draft.json"]).1, 1);

    let (said, _) = run(&["show", "careful"]);
    for part in [
        "careful  Careful (写代码：省额度)",
        "(own)",
        "    plan   model opus; permission mode acceptEdits; denied: WebSearch",
        "  rules (told to the agent of every step):\n    - Tests first.",
        "    ticket (needed): Ticket",
    ] {
        assert!(said.contains(part), "{part}\n{said}");
    }
    let (said, _) = run(&["list"]);
    assert!(said.starts_with("careful  own "), "{said}");

    // a project's own, in its repository's main checkout, found from a folder inside it
    let repo = dir.join("app");
    std::fs::create_dir_all(repo.join("src")).unwrap();
    let git = |a: &[&str]| {
        assert!(
            std::process::Command::new("git")
                .args(a)
                .current_dir(&repo)
                .output()
                .unwrap()
                .status
                .success()
        )
    };
    git(&["init", "-q", "-b", "main"]);
    let inside = repo.join("src").to_string_lossy().into_owned();
    let (said, code) = flows_cli::run(&files, &inside, &args(&["new", "ours", "--project"]));
    assert_eq!(code, 0, "{said}");
    assert!(repo.join(".sturnus/teams/workflows/ours.json").is_file());
    let (said, _) = flows_cli::run(&files, &inside, &args(&["list"]));
    assert!(said.starts_with("ours     project "), "{said}");
    let (said, _) = run(&["list", "--repo", &repo.to_string_lossy()]);
    assert!(said.starts_with("ours     project "), "{said}");
    assert!(
        !run(&["list"]).0.contains("ours"),
        "a project's workflow seen from elsewhere"
    );
    // a project's own with the name of another stands beside it, and says how it is used
    let (said, code) = flows_cli::run(&files, &inside, &args(&["new", "build", "--project"]));
    assert_eq!(code, 0, "{said}");
    let (said, _) = flows_cli::run(&files, &inside, &args(&["list"]));
    assert!(
        said.contains("build    project ") && said.contains("build    shipped "),
        "{said}"
    );
    let (said, _) = flows_cli::run(&files, &inside, &args(&["show", "build"]));
    assert!(
        said.contains("(project)")
            && said.contains(
                "picked as the project's on the page; there is a shipped one of the same name too"
            ),
        "{said}"
    );
    // a limit that is no number is a fault of the file wherever it is looked at
    let ours = repo.join(".sturnus/teams/workflows/ours.json");
    let mut w: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&ours).unwrap()).unwrap();
    w["tries"] = json!("two");
    std::fs::write(&ours, w.to_string()).unwrap();
    let (said, code) = flows_cli::run(&files, &inside, &args(&["check", "ours"]));
    assert!(
        code == 1 && said.contains("  - tries is a whole number, 1 to 5"),
        "{said}"
    );
    // in a repository nothing is written through a link: what a clone brings may point anywhere
    let other = dir.join("app2");
    std::fs::create_dir_all(other.join(".sturnus")).unwrap();
    assert!(
        std::process::Command::new("git")
            .args(["init", "-q", "-b", "main"])
            .current_dir(&other)
            .output()
            .unwrap()
            .status
            .success()
    );
    std::fs::create_dir_all(dir.join("far")).unwrap();
    std::os::unix::fs::symlink(dir.join("far"), other.join(".sturnus/teams")).unwrap();
    let (said, code) = flows_cli::run(
        &files,
        &other.to_string_lossy(),
        &args(&["new", "theirs", "--project"]),
    );
    assert!(code == 1 && said.contains("is a link"), "{said}");
    assert!(!dir.join("far/workflows").exists());
    assert_eq!(run(&["frobnicate"]).1, 2);
}
