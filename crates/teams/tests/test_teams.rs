//! A team on a matter (teams.py): a goal split into pieces, each done in a worktree of its own by a session, merged
//! into the team's branch only when the check passes on the merged tree, accepted, and brought into the branch the job
//! began from at the person's word.
//!
//!     cargo test -p sturnus-teams --test test_teams
//!
//! No agent is started: the sessions here are stand-ins, and the test does what an agent would (writes the plan,
//! commits in the worktree it was given) before saying its turn has ended. The repositories are small real ones in a
//! temporary folder.
//! (Ported from tests/test_teams.py, test for test, with their names and comments. The Python's put stand-ins for
//! zellij and the agents first on the PATH (standin.py); nothing here starts an agent or zellij, so none is needed.)

mod common;

use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, OnceLock, Weak};

use common::*;
use serde_json::{Value, json};
use sturnus_base::now;
use sturnus_store::py::{at, int, num};
use sturnus_teams::py::raised;
use sturnus_teams::{IDLE_SECONDS, START_SECONDS, Teams, run_check};

fn txt_files(dir: &str) -> Vec<String> {
    let mut f: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .flatten()
        .filter_map(|e| e.file_name().to_str().map(str::to_string))
        .filter(|n| n.ends_with(".txt"))
        .collect();
    f.sort();
    f
}

// ---------- the way ----------

#[test]
fn test_a_goal_is_planned_worked_in_pieces_checked_merged_and_accepted() {
    let b = Base::setup();
    let jid = b.new(2);
    let (j, lead) = (b.job(&jid), b.s.made()[0].clone());
    assert_eq!(
        (
            s(&j, "state"),
            int(at(&j, "n")),
            s(&j, "onto"),
            lead.kind.as_str(),
            lead.cwd.clone(),
            s(&j, "branch").starts_with("team-")
        ),
        ("planning", 2, "main", "claude", b.wt(&jid, "-plan"), true)
    );
    assert!(
        ["add two things", &b.t.dir(&jid), CHECK, s(&j, "branch")]
            .iter()
            .all(|x| lead.prompt.contains(x))
            && !lead.prompt.contains("{{")
    ); // (every blank of the skill is filled)
    b.tick();
    assert_eq!(b.states(&jid), ("planning".into(), m(&[]))); // (the planner has not said its turn is over: nothing moves)
    b.plan(
        &jid,
        json!([{"id": "p1", "title": "the first", "brief": "write one.txt", "deps": []}, {"id": "p2", "title": "the second", "brief": "write two.txt", "deps": ["p1"]},
               {"id": "p3", "title": "the third", "brief": "write three.txt"}]),
    );
    assert_eq!(
        b.states(&jid),
        (
            "working".into(),
            m(&[("p1", "doing"), ("p2", "todo"), ("p3", "doing")])
        )
    ); // (two hands; the second piece waits for the first)
    assert_eq!(
        (b.s.stopped(), exists(&b.wt(&jid, "-plan"))),
        (vec!["s1".to_string()], false)
    ); // (the planner's step is over: it is ended, and its worktree with it)
    let (one, three) = (b.s.of("p1"), b.s.of("p3"));
    assert_eq!(
        (
            one.cwd.clone(),
            git(&one.cwd, &["rev-parse", "--abbrev-ref", "HEAD"]),
            one.prompt.contains("write one.txt"),
            one.prompt.contains("{{")
        ),
        (
            b.wt(&jid, "-p1"),
            format!("{}-p1", s(&j, "branch")),
            true,
            false
        )
    );
    b.work(&one.id, &[("one.txt", "1\n")], true);
    b.tick();
    assert_eq!(
        b.states(&jid),
        (
            "working".into(),
            m(&[("p1", "merged"), ("p2", "doing"), ("p3", "doing")])
        )
    ); // (merged; the piece that needed it starts, from a branch that holds it)
    let two = b.s.of("p2");
    assert!(exists(&format!("{}/one.txt", two.cwd)) && !exists(&one.cwd)); // (a merged piece's worktree is done with)
    b.work(&three.id, &[("three.txt", "3\n")], true);
    b.work(&two.id, &[("two.txt", "2\n")], true);
    b.tick();
    assert_eq!(b.states(&jid).0, "accepting");
    let (trunk, j) = (b.wt(&jid, ""), b.job(&jid));
    assert_eq!(
        (txt_files(&trunk), git(&trunk, &["rev-parse", "HEAD"])),
        (
            vec![
                "base.txt".to_string(),
                "one.txt".into(),
                "three.txt".into(),
                "two.txt".into()
            ],
            s(&j, "tip").to_string()
        )
    );
    assert!(
        git(&trunk, &["log", "-1", "--format=%B"])
            .contains(&format!("Merged by Sturnus for the team {jid}"))
    );
    let acc = b.s.of("验收");
    assert!(
        acc.prompt.contains("p1: the first")
            && acc.prompt.contains("ACCEPT.json")
            && acc.cwd == b.wt(&jid, "-accept0")
            && exists(&format!("{}/two.txt", acc.cwd))
    );
    b.accept(
        &jid,
        Some(json!({"ok": true, "notes": ["all three files are there"], "pieces": []})),
    );
    let j = b.job(&jid);
    assert_eq!(
        (s(&j, "state"), s(&j, "note")),
        ("done", "accepted: all three files are there")
    );
    assert_eq!(git(&b.repo, &["log", "--format=%s", "main"]), "base"); // (nothing is written to the main branch by the job)
    // (brought into the branch it began from at the person's word; then tidied away)
    assert_eq!(b.t.merge(&jid).unwrap(), (true, String::new()));
    assert_eq!(
        (
            exists(&format!("{}/two.txt", b.repo)),
            git(&b.repo, &["rev-parse", "main"]),
            b.t.merge(&jid).unwrap()
        ),
        (true, s(&j, "tip").to_string(), (false, "state".to_string()))
    );
    assert!(b.t.clear(&jid).unwrap());
    assert_eq!(
        (
            exists(&trunk),
            git(&b.repo, &["branch", "--list", "team-*"]),
            git(&b.repo, &["worktree", "list"]).matches('\n').count()
        ),
        (false, String::new(), 0)
    );
    let log: Vec<String> = at(&b.job(&jid), "log")
        .as_array()
        .unwrap()
        .iter()
        .rev()
        .map(|x| x["what"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(log[..4], ["made", "plan", "planned", "started"]);
}

#[test]
fn test_what_does_not_pass_goes_back_to_its_session_and_never_onto_the_team_s_branch() {
    let b = Base::setup();
    let jid = b.new(1);
    b.plan(&jid, json!([{"id": "p1", "title": "one", "brief": "b"}]));
    let p = b.s.of("p1");
    b.s.end(&p.id); // (its turn is over and nothing was committed)
    b.tick();
    assert_eq!(
        (
            b.states(&jid).1,
            b.s.told_last().1.contains("nothing was committed"),
            b.tries(&jid, 0)
        ),
        (m(&[("p1", "doing")]), true, 1)
    );
    put(
        &format!("{}/left.txt", p.cwd),
        "written, staged, not committed",
    );
    git(&p.cwd, &["add", "-A"]);
    git(
        &p.cwd,
        &[
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "a commit, with what is staged left out",
            "--only",
        ],
    );
    b.s.end(&p.id); // (something of the piece is not committed: not taken as it stands)
    b.tick();
    assert_eq!(
        (
            b.s.told_last().1.contains("not committed"),
            b.tries(&jid, 0)
        ),
        (true, 2)
    );
    b.work(&p.id, &[("broken", "x")], true); // (committed, and the check fails on the merged tree: out of tries, the piece has failed and with it the job)
    b.tick();
    let (trunk, j) = (b.wt(&jid, ""), b.job(&jid));
    assert_eq!(
        (
            s(&j, "state"),
            s(&pieces(&j)[0], "state"),
            s(&j, "note").contains("p1"),
            exists(&format!("{trunk}/broken")),
            git(&trunk, &["status", "--porcelain"]),
            git(&trunk, &["log", "--format=%s"]),
            s(&j, "tip") == s(&j, "base")
        ),
        (
            "failed",
            "failed",
            true,
            false,
            String::new(),
            "base".to_string(),
            true
        )
    );
    assert!(b.s.stopped().contains(&p.id)); // (a job that is over leaves no session of its open)
}

#[test]
fn test_a_piece_that_does_not_merge_is_told_so_and_merges_once_it_brought_the_branch_in() {
    let b = Base::setup();
    let jid = b.new(2);
    b.plan(
        &jid,
        json!([{"id": "p1", "title": "one", "brief": "b"}, {"id": "p2", "title": "two", "brief": "b"}]),
    );
    let (a, bb, j) = (b.s.of("p1"), b.s.of("p2"), b.job(&jid));
    b.work(&a.id, &[("base.txt", "as the first has it\n")], true);
    b.work(&bb.id, &[("base.txt", "as the second has it\n")], true);
    b.tick();
    let last = b.s.told_last();
    assert_eq!(
        (b.states(&jid).1, last.1.contains("does not merge"), last.0),
        (m(&[("p1", "merged"), ("p2", "doing")]), true, bb.id.clone())
    );
    git(&bb.cwd, &["merge", "-q", "-X", "ours", s(&j, "branch")]); // (what its session is told to do: bring the team's branch in, resolve)
    b.s.end(&bb.id);
    b.tick();
    assert_eq!(
        b.states(&jid),
        ("accepting".into(), m(&[("p1", "merged"), ("p2", "merged")]))
    );
}

fn plan_why(b: &Base, pieces: Value) -> String {
    std::fs::create_dir_all(format!("{}/jobs/x", b.dir)).unwrap();
    put(
        &format!("{}/jobs/x/PLAN.json", b.dir),
        &json!({"pieces": pieces}).to_string(),
    );
    let j = json!({"id": "x"}).as_object().unwrap().clone();
    let w = json!({"max_pieces": 12}).as_object().unwrap().clone();
    b.t._plan(&j, &w).unwrap().1
}

#[test]
fn test_a_plan_that_cannot_be_taken_is_asked_for_once_more_and_then_the_job_has_failed() {
    let b = Base::setup();
    let ring = json!([{"id": "p1", "title": "a", "brief": "b", "deps": ["p2"]}, {"id": "p2", "title": "b", "brief": "b", "deps": ["p1"]}]);
    for (bad, why) in [
        (ring.clone(), "ring"),
        (
            json!([{"id": "one", "title": "a", "brief": "b"}]),
            "an id like p1",
        ),
        (
            json!([{"id": "p1", "title": "a", "brief": "b", "deps": ["p9"]}]),
            "not in the plan",
        ),
        (
            json!([{"id": "p1", "title": "a", "brief": "b"}, {"id": "p1", "title": "a", "brief": "b"}]),
            "ids must differ",
        ),
        (json!([]), "at least one piece"),
        (
            json!([{"id": "p1", "title": "\u{0}\u{7}", "brief": "b"}]),
            "an id like p1",
        ),
    ] {
        assert!(plan_why(&b, bad).contains(why), "{why}");
    }
    let jid = b.new(2);
    b.plan(&jid, ring.clone());
    assert_eq!(
        (b.states(&jid).0, b.s.told_last().1.contains("ring")),
        ("planning".into(), true)
    );
    b.plan(
        &jid,
        json!([{"id": "p1", "title": "a\u{0} title\u{1b}with what a terminal would act on", "brief": "b"}]),
    ); // (written again, well: taken, as plain text)
    assert_eq!(
        (
            b.states(&jid),
            s(&pieces(&b.job(&jid))[0], "title").to_string()
        ),
        (
            ("working".into(), m(&[("p1", "doing")])),
            "a title with what a terminal would act on".to_string()
        )
    );
    b.t.stop(&jid).unwrap();
    let other = b.new_job("another", 2, CHECK);
    b.plan(&other, ring.clone());
    b.plan(&other, ring);
    assert_eq!(
        (
            s(&b.job(&other), "state"),
            s(&b.job(&other), "note").contains("no plan")
        ),
        ("failed", true)
    );
}

#[test]
fn test_what_the_acceptance_finds_missing_is_one_more_round_and_no_more() {
    let b = Base::setup();
    let jid = b.new(1);
    b.plan(&jid, json!([{"id": "p2", "title": "one", "brief": "b"}])); // (a plan may number its pieces as it likes)
    b.work(&b.s.of("p2").id, &[("one.txt", "1")], true);
    b.tick();
    b.accept(
        &jid,
        Some(json!({"ok": false, "notes": ["the second file is missing"], "pieces": [{"title": "the missing file", "brief": "write two.txt"}]})),
    );
    assert_eq!(
        (b.states(&jid), int(at(&b.job(&jid), "round"))),
        (
            ("working".into(), m(&[("p2", "merged"), ("p3", "doing")])),
            1
        )
    ); // (numbered on from the highest there is, at work at once)
    b.work(&b.s.of("p3").id, &[("two.txt", "2")], true);
    b.tick();
    assert_eq!(
        (b.states(&jid).0, b.s.of("验收").cwd),
        ("accepting".into(), b.wt(&jid, "-accept1"))
    );
    b.accept(&jid, None); // (it says it is done and wrote nothing: what the round before left is not read as this round's)
    assert_eq!(
        (
            b.states(&jid).0,
            b.s.told_last().1.contains("ACCEPT.json is not there")
        ),
        ("accepting".into(), true)
    );
    b.accept(
        &jid,
        Some(json!({"ok": false, "notes": ["still not all"], "pieces": [{"title": "more", "brief": "more"}]})),
    );
    let j = b.job(&jid);
    assert_eq!(
        (s(&j, "state"), s(&j, "note"), pieces(&j).len()),
        ("done", "not all of the goal is met: still not all", 2)
    ); // (one round of fixes: what is merged stands, and it is said plainly)
}

#[test]
fn test_what_a_job_may_be_made_for_and_what_the_person_can_do_with_it() {
    let b = Base::setup();
    struct Kw<'a> {
        repo: &'a str,
        goal: Value,
        n: Value,
        check: Value,
        workflow: &'a str,
    }
    let kw = || Kw {
        repo: &b.repo,
        goal: json!("g"),
        n: json!(2),
        check: json!("true"),
        workflow: "build",
    };
    let new = |k: Kw| {
        b.t.new(
            k.repo, &k.goal, &k.n, "claude", &k.check, "", k.workflow, None,
        )
        .unwrap()
        .1
    };
    assert_eq!(
        vec![
            new(Kw {
                goal: json!(" "),
                ..kw()
            }),
            new(Kw {
                check: json!(""),
                ..kw()
            }),
            new(Kw {
                n: json!(0),
                ..kw()
            }),
            new(Kw {
                n: json!(9),
                ..kw()
            }),
            new(Kw {
                n: json!(true),
                ..kw()
            }),
            new(Kw {
                n: json!("2"),
                ..kw()
            }),
            new(Kw {
                workflow: "../x",
                ..kw()
            }),
            new(Kw {
                workflow: "none",
                ..kw()
            }),
            new(Kw {
                repo: &b.dir,
                ..kw()
            }),
            new(Kw {
                check: json!(format!("{}&& false", "true ".repeat(300))),
                ..kw()
            }),
            new(Kw {
                goal: json!("g".repeat(8001)),
                ..kw()
            }),
        ],
        [
            "goal",
            "check",
            "n",
            "n",
            "n",
            "n",
            "workflow",
            "workflow",
            "repo",
            "check_long",
            "goal_long"
        ]
    ); // (a command too long is refused, not cut short: its end may be what makes it fail)
    git(&b.repo, &["checkout", "-q", "--detach"]);
    assert_eq!(new(kw()), "detached"); // (on no branch: there is none to bring the work into)
    git(&b.repo, &["checkout", "-q", "main"]);
    assert_eq!(
        (
            b.s.made().len(),
            git(&b.repo, &["branch", "--list", "team-*"])
        ),
        (0, String::new())
    ); // (nothing was started or made for what could not be a job)
    let jid = b.new(2);
    assert_eq!(new(kw()), "busy"); // (one team at a time on a repository)
    assert_eq!(
        (b.t.merge(&jid).unwrap(), b.t.clear(&jid).unwrap()),
        ((false, "state".to_string()), false)
    ); // (not while it is under way)
    b.plan(
        &jid,
        json!([{"id": "p1", "title": "one", "brief": "b"}, {"id": "p2", "title": "two", "brief": "b"}]),
    );
    assert!(b.t.stop(&jid).unwrap());
    let mut stopped = b.s.stopped();
    stopped.sort();
    assert_eq!(
        (s(&b.job(&jid), "state"), stopped, b.t.stop(&jid).unwrap()),
        (
            "stopped",
            vec!["s1".to_string(), "s2".into(), "s3".into()],
            false
        )
    ); // (every session of it is ended: the planner when its plan was taken, the two at work now)
    b.tick();
    assert_eq!(
        (s(&b.job(&jid), "state"), b.t.merge(&jid).unwrap()),
        ("stopped", (false, "state".to_string()))
    );
    assert_eq!(new(kw()), ""); // (the repository is free again)
    // (`lean` is new in 0.45.2: the Python shipped `build` alone)
    assert_eq!(
        b.t.workflows().keys().cloned().collect::<Vec<_>>(),
        ["build", "lean"]
    );
    assert_eq!(s(&b.t.jobs(None, Some(&b.repo)).unwrap()[1], "id"), jid);
}

#[test]
fn test_a_workflow_and_its_skills_are_files_and_the_person_s_own_come_first() {
    let b = Base::setup();
    std::fs::create_dir_all(format!("{}/own/skills", b.dir)).unwrap();
    put(
        &format!("{}/own/skills/plan.md", b.dir),
        "My own way to plan {{goal}} with {{unknown}}",
    );
    b.new_job("the goal", 2, CHECK);
    assert_eq!(
        b.s.made()[0].prompt,
        "My own way to plan the goal with {{unknown}}"
    );
    assert!(b.t._file("skills", "../../etc/passwd").is_none());
}

#[test]
fn test_a_session_that_cannot_be_started_fails_the_job_rather_than_leaving_it_waiting() {
    let b = Base::setup();
    b.s.refuse.store(true, Ordering::SeqCst);
    let made = || {
        b.t.new(
            &b.repo,
            &json!("g"),
            &json!(1),
            "claude",
            &json!("true"),
            "",
            "build",
            None,
        )
        .unwrap()
    };
    let (jid, why) = made();
    assert_eq!(
        (why, s(&b.job(&jid.unwrap()), "state").to_string()),
        (String::new(), "failed".to_string())
    );
    assert_eq!(made().1, ""); // (and the repository is not held by it)
    b.s.refuse.store(false, Ordering::SeqCst);
    let jid = b.new(1);
    b.plan(&jid, json!([{"id": "p1", "title": "one", "brief": "b"}]));
    assert_eq!(b.states(&jid), ("working".into(), m(&[("p1", "doing")])));
}

// ---------- sessions: when a session's turn is over, and what becomes of a piece whose session is gone ----------

#[test]
fn test_a_step_whose_session_is_not_yet_known_is_starting_not_failed() {
    let b = Base::setup();
    let seen = Arc::new(Mutex::new(Vec::<String>::new()));
    let (t, seen2) = (Arc::downgrade(&b.t), seen.clone());
    *b.s.during.lock().unwrap() = Some(Arc::new(move || {
        // (the deck looks at the jobs while the session is still being started)
        let t = t.upgrade().unwrap();
        t.tick(None, true).unwrap();
        let state = s(&t.jobs(None, None).unwrap()[0], "state").to_string();
        seen2.lock().unwrap().push(state);
    }));
    let jid = b.new(2);
    *b.s.during.lock().unwrap() = None;
    assert_eq!(
        (
            seen.lock().unwrap().clone(),
            s(&b.job(&jid), "state").to_string(),
            s(&b.job(&jid), "lead").to_string()
        ),
        (vec!["planning".to_string()], "planning".into(), "s1".into())
    );
    b.book
        .tx(|c| {
            // (and one that never came up has failed, after a while)
            c.execute(
                "UPDATE jobs SET lead = '', lead_at = ? WHERE id = ?",
                rusqlite::params![now() - START_SECONDS - 5.0, jid],
            )?;
            Ok(())
        })
        .unwrap();
    b.tick();
    assert_eq!(
        (
            s(&b.job(&jid), "state"),
            s(&b.job(&jid), "note").contains("never came up")
        ),
        ("failed", true)
    );
}

#[test]
fn test_a_turn_is_over_when_the_session_said_so_and_stayed_at_rest() {
    let b = Base::setup();
    let jid = b.new(1);
    b.write(
        &jid,
        "PLAN.json",
        &json!({"pieces": [{"id": "p1", "title": "one", "brief": "b"}]}),
    );
    let lead = s(&b.job(&jid), "lead").to_string();
    b.s.set(&lead, "idle", 0.0); // (seen at rest, and it never said its turn was over: the plan may be half written)
    b.tick();
    assert_eq!(b.states(&jid).0, "planning");
    b.t.settle.store(8, Ordering::SeqCst);
    b.s.end(&lead); // (it said so this moment: a stop that is taken back comes within moments, so not yet)
    b.tick();
    assert_eq!(b.states(&jid).0, "planning");
    b.tick_at(now() + 9.0);
    assert_eq!(b.states(&jid), ("working".into(), m(&[("p1", "doing")])));
}

#[test]
fn test_a_session_gone_without_saying_it_was_done_leaves_its_piece_to_be_taken_up_again() {
    let b = Base::setup();
    let jid = b.new(1);
    b.plan(&jid, json!([{"id": "p1", "title": "one", "brief": "b"}]));
    let first = b.s.of("p1");
    b.work(&first.id, &[("half.txt", "a first half")], false);
    b.tick(); // (seen at work)
    b.s.lose(&first.id); // (its terminal was closed mid-work: what it committed is not taken for the piece)
    b.tick();
    let again = b.s.of("p1");
    let j = b.job(&jid);
    assert_eq!(
        (
            b.states(&jid).1,
            again.id != first.id,
            again.cwd.clone(),
            exists(&format!("{}/half.txt", again.cwd)),
            again
                .prompt
                .contains("An earlier session worked on this piece"),
            b.tries(&jid, 0),
            s(&j, "tip") == s(&j, "base")
        ),
        (
            m(&[("p1", "doing")]),
            true,
            first.cwd.clone(),
            true,
            true,
            1,
            true
        )
    );
    b.work(&again.id, &[("whole.txt", "the rest")], true);
    b.tick();
    assert_eq!(b.states(&jid), ("accepting".into(), m(&[("p1", "merged")])));
    b.tick();
    b.s.lose(&b.s.of("验收").id); // (the one that accepts gone without a finding: what is merged and checked stands)
    b.tick();
    assert_eq!(
        (
            s(&b.job(&jid), "state"),
            s(&b.job(&jid), "note").contains("gave no finding")
        ),
        ("done", true)
    );
}

// ---------- own: what a job touches is its own, and what reaches the person's branch is what was checked ----------

#[test]
fn test_a_folder_that_stands_where_a_worktree_of_the_job_would_is_never_taken_over() {
    let b = Base::setup();
    let jid = b.new(1);
    for name in ["", "-p1"] {
        // (a plain folder inside the person's checkout: git, asked there, would answer for the checkout itself)
        std::fs::create_dir_all(b.wt(&jid, name)).unwrap();
        put(&format!("{}/keep.txt", b.wt(&jid, name)), "the person's");
    }
    let base_txt = format!("{}/base.txt", b.repo);
    put(
        &base_txt,
        &(read(&base_txt) + "being edited by the person\n"),
    );
    b.plan(&jid, json!([{"id": "p1", "title": "one", "brief": "b"}]));
    let j = b.job(&jid);
    assert_eq!(
        (
            s(&j, "state"),
            s(&j, "note").contains("in the way"),
            b.s.made().iter().filter(|s| s.title.contains("p1")).count()
        ),
        ("failed", true, 0)
    ); // (no session was started in a folder that is not the job's)
    b.t.clear(&jid).unwrap();
    assert_eq!(
        (
            exists(&format!("{}/keep.txt", b.wt(&jid, ""))),
            exists(&format!("{}/keep.txt", b.wt(&jid, "-p1"))),
            git(&b.repo, &["log", "--format=%s", "main"]),
            read(&base_txt).contains("being edited")
        ),
        (true, true, "base".to_string(), true)
    );
    // (the team's own worktree path taken by a folder just before a piece is brought in: nothing is merged, reset or cleaned there)
    git(&b.repo, &["checkout", "-q", "--", "base.txt"]);
    let jid = b.new(1);
    b.plan(&jid, json!([{"id": "p1", "title": "one", "brief": "b"}]));
    std::fs::create_dir_all(b.wt(&jid, "")).unwrap();
    put(&format!("{}/keep.txt", b.wt(&jid, "")), "kept");
    put(
        &format!("{}/untracked.txt", b.repo),
        "the person's, not tracked",
    );
    b.work(&b.s.of("p1").id, &[("one.txt", "1")], true);
    b.tick();
    let j = b.job(&jid);
    assert_eq!(
        (
            s(&j, "state"),
            s(&j, "note").contains("in the way"),
            git(&b.repo, &["log", "--format=%s", "main"]),
            exists(&format!("{}/untracked.txt", b.repo)),
            exists(&format!("{}/keep.txt", b.wt(&jid, ""))),
            exists(&format!("{}/one.txt", b.repo))
        ),
        ("failed", true, "base".to_string(), true, true, false)
    );
}

#[test]
fn test_a_worktree_of_the_person_s_at_a_path_of_the_job_is_not_removed() {
    let b = Base::setup();
    let jid = b.new(1);
    let other = b.wt(&jid, "-p1");
    git(&b.repo, &["worktree", "add", "-q", "-b", "mine", &other]); // (a worktree of another branch, registered, where the piece's would be)
    put(&format!("{other}/wip.txt"), "uncommitted work");
    b.plan(&jid, json!([{"id": "p1", "title": "one", "brief": "b"}]));
    assert_eq!(s(&b.job(&jid), "state"), "failed");
    assert!(b.t.clear(&jid).unwrap());
    assert_eq!(
        (
            exists(&format!("{other}/wip.txt")),
            git(&other, &["rev-parse", "--abbrev-ref", "HEAD"])
        ),
        (true, "mine".to_string())
    );
}

#[test]
fn test_what_is_committed_is_the_tree_the_check_passed_on() {
    let mut b = Base::setup();
    for (check, files) in [
        (
            "printf 'put right by the check' > piece.txt",
            [("piece.txt", "as the piece has it")],
        ), // (passes only after changing what it checks)
        (
            "test ! -e made.txt && echo made > made.txt && git add made.txt",
            [("piece.txt", "x")],
        ), // (adds to what is staged after looking)
    ] {
        b.t = Arc::new(b.teams());
        let jid = b.new_job("add two things", 1, check);
        b.plan(&jid, json!([{"id": "p1", "title": "one", "brief": "b"}]));
        b.work(&b.s.of("p1").id, &files, true);
        b.tick();
        let (j, trunk) = (b.job(&jid), b.wt(&jid, ""));
        assert_eq!(
            (
                b.states(&jid).1,
                b.s.told_last().1.contains("changed the files it checks"),
                s(&j, "tip") == s(&j, "base"),
                git(&trunk, &["status", "--porcelain"]),
                exists(&format!("{trunk}/piece.txt"))
            ),
            (m(&[("p1", "doing")]), true, true, String::new(), false),
            "{check}"
        );
        b.t.stop(&jid).unwrap();
    }
    // (a check that leaves files of its own behind, and the tree as it was: what is committed is the tree it saw, and no more)
    let jid = b.new_job(
        "add two things",
        1,
        "echo log > check.log && test -e piece.txt",
    );
    b.one(&jid, &[("piece.txt", "x")], "one");
    let j = b.job(&jid);
    assert_eq!(
        (
            b.states(&jid).1,
            git(&b.repo, &["ls-tree", "-r", "--name-only", s(&j, "tip")]),
            git(&b.wt(&jid, ""), &["status", "--porcelain"])
        ),
        (
            m(&[("p1", "merged")]),
            "base.txt\npiece.txt".to_string(),
            String::new()
        )
    );
}

#[test]
fn test_only_what_this_module_put_on_the_team_s_branch_is_brought_in() {
    let b = Base::setup();
    let jid = b.new(1);
    b.one(&jid, &[("one.txt", "1\n")], "one");
    let (acc, j) = (b.s.of("验收"), b.job(&jid));
    b.work(
        &acc.id,
        &[("broken", "committed by the one that accepts")],
        false,
    ); // (in its own worktree: it is nobody's branch)
    b.accept(&jid, Some(json!({"ok": true, "notes": [], "pieces": []})));
    git(
        &b.wt(&jid, ""),
        &[
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "put on the team branch by something else, after it was done",
        ],
    );
    assert_eq!(
        (s(&b.job(&jid), "state"), b.t.merge(&jid).unwrap()),
        ("done", (true, String::new()))
    );
    assert_eq!(
        (
            git(&b.repo, &["rev-parse", "main"]),
            exists(&format!("{}/broken", b.repo)),
            git(&b.repo, &["log", "--format=%s", "-1", "main"]).starts_with("p1: one")
        ),
        (s(&j, "tip").to_string(), false, true)
    );
    // (moved by something else while pieces are still to come: nothing more is brought in)
    let jid = b.new(1);
    b.plan(&jid, json!([{"id": "p1", "title": "one", "brief": "b"}]));
    let j = b.job(&jid);
    let tree = git(&b.repo, &["rev-parse", "HEAD^{tree}"]);
    let other = git(
        &b.repo,
        &[
            "commit-tree",
            &tree,
            "-p",
            s(&j, "tip"),
            "-m",
            "not the team's",
        ],
    );
    git(
        &b.repo,
        &[
            "update-ref",
            &format!("refs/heads/{}", s(&j, "branch")),
            &other,
        ],
    );
    b.work(&b.s.of("p1").id, &[("more.txt", "m")], true);
    b.tick();
    assert_eq!(
        (
            s(&b.job(&jid), "state"),
            s(&b.job(&jid), "note").contains("moved by something other")
        ),
        ("failed", true)
    );
}

#[test]
fn test_the_branch_the_job_began_from_is_only_ever_moved_forward_and_only_that_one() {
    let b = Base::setup();
    let jid = b.new(1);
    let exclude = format!("{}/.git/info/exclude", b.repo);
    put(&exclude, &(read(&exclude) + "local.txt\n"));
    put(
        &format!("{}/local.txt", b.repo),
        "the person's own, ignored by git",
    );
    b.plan(&jid, json!([{"id": "p1", "title": "one", "brief": "b"}]));
    let p = b.s.of("p1");
    put(
        &format!("{}/local.txt", p.cwd),
        "a tracked file of the same name",
    );
    git(&p.cwd, &["add", "-f", "local.txt"]); // (the piece tracks a file of that name)
    b.work(&p.id, &[("one.txt", "1")], true);
    b.tick();
    b.accept(&jid, Some(json!({"ok": true, "notes": [], "pieces": []})));
    assert_eq!(s(&b.job(&jid), "state"), "done");
    assert_eq!(
        (
            b.t.merge(&jid).unwrap().0,
            read(&format!("{}/local.txt", b.repo)),
            git(&b.repo, &["log", "--format=%s", "main"])
        ),
        (
            false,
            "the person's own, ignored by git".to_string(),
            "base".to_string()
        )
    ); // (never over a file of theirs)
    std::fs::remove_file(format!("{}/local.txt", b.repo)).unwrap();
    git(&b.repo, &["checkout", "-q", "-b", "experiment"]);
    assert_eq!(
        (
            b.t.merge(&jid).unwrap(),
            git(&b.repo, &["log", "--format=%s", "experiment"])
        ),
        ((false, "branch".to_string()), "base".to_string())
    ); // (another branch is checked out: it is not that one's work)
    git(&b.repo, &["checkout", "-q", "main"]);
    let base_txt = format!("{}/base.txt", b.repo);
    put(&base_txt, &(read(&base_txt) + "being edited\n"));
    assert_eq!(b.t.merge(&jid).unwrap(), (false, "dirty".to_string())); // (something uncommitted in the main checkout)
    git(&b.repo, &["commit", "-q", "-am", "main moved on"]);
    assert_eq!(
        (
            b.t.merge(&jid).unwrap(),
            git(&b.repo, &["log", "--format=%s", "-1", "main"])
        ),
        ((false, "moved".to_string()), "main moved on".to_string())
    ); // (main has what the team's has not: no merge is made for the person)
}

#[test]
fn test_a_job_stopped_or_a_check_that_cannot_be_read_ends_there() {
    let mut b = Base::setup();
    let me: Arc<OnceLock<Weak<Teams>>> = Arc::new(OnceLock::new());
    let jid: Arc<OnceLock<String>> = Arc::new(OnceLock::new());
    let (me2, jid2) = (me.clone(), jid.clone());
    b.t = Arc::new(b.teams().with_check(move |_cwd, _cmd| {
        // (stopped by the person while the check runs, and the check then passes)
        let t = me2.get().unwrap().upgrade().unwrap();
        t.stop(jid2.get().unwrap())?;
        Ok((true, String::new()))
    }));
    me.set(Arc::downgrade(&b.t)).unwrap();
    jid.set(b.new(1)).unwrap();
    let jid = jid.get().unwrap().clone();
    b.one(&jid, &[("one.txt", "1\n")], "one");
    let j = b.job(&jid);
    assert_eq!(
        (
            s(&j, "state"),
            s(&pieces(&j)[0], "state"),
            s(&j, "tip") == s(&j, "base"),
            git(&b.repo, &["rev-parse", s(&j, "branch")]) == s(&j, "base")
        ),
        ("stopped", "checking", true, true)
    );

    b.t = Arc::new(b.teams().with_check(|_cwd, _cmd| {
        Err(raised(
            "UnicodeDecodeError",
            "'utf-8' codec can't decode byte 0xff in position 0: what the check printed could not be read",
        ))
    }));
    let jid = b.new(1);
    b.one(&jid, &[("one.txt", "1\n")], "one");
    b.tick();
    let j = b.job(&jid);
    assert_eq!(
        (
            s(&j, "state"),
            s(&pieces(&j)[0], "state"),
            s(&pieces(&j)[0], "note").contains("UnicodeDecodeError"),
            git(&b.wt(&jid, ""), &["status", "--porcelain"])
        ),
        ("failed", "failed", true, String::new())
    );
}

#[test]
fn test_a_job_s_files_are_read_from_its_own_folder_as_plain_files_of_this_step() {
    let b = Base::setup();
    let jid = b.new(1);
    let d = b.t.dir(&jid);
    let plan = json!({"pieces": [{"id": "p1", "title": "one", "brief": "b"}]});
    b.write(&jid, "PLAN.json", &plan);
    let since = num(at(&b.job(&jid), "lead_at"));
    assert_eq!(
        (
            b.t._doc(&jid, "PLAN.json", since).map(Value::Object),
            b.t._doc(&jid, "PLAN.json", Some(now() + 60.0))
        ),
        (Some(plan.clone()), None)
    ); // (written before the step began: not this step's)
    std::fs::rename(
        format!("{d}/PLAN.json"),
        format!("{}/elsewhere.json", b.dir),
    )
    .unwrap();
    std::os::unix::fs::symlink(
        format!("{}/elsewhere.json", b.dir),
        format!("{d}/PLAN.json"),
    )
    .unwrap();
    assert!(b.t._doc(&jid, "PLAN.json", since).is_none()); // (a link is not followed)
    std::fs::remove_file(format!("{d}/PLAN.json")).unwrap();
    std::fs::rename(&d, format!("{d}.real")).unwrap();
    std::os::unix::fs::symlink(&b.repo, &d).unwrap(); // (the job's folder put aside and a link to the repository in its place)
    put(&format!("{}/PLAN.json", b.repo), &plan.to_string());
    assert!(b.t._doc(&jid, "PLAN.json", since).is_none());
}

#[test]
fn test_the_check_is_ended_as_a_whole_when_it_takes_too_long_and_what_it_prints_is_always_read() {
    let b = Base::setup();
    let began = now();
    assert_eq!(
        run_check(
            &b.dir,
            &format!("(sleep 30; echo late > {}/late.txt) & sleep 30", b.dir),
            1
        ),
        (false, "no end after 1 seconds".to_string())
    );
    assert!(now() - began < 10.0);
    assert!(
        run_check(
            &b.dir,
            "printf 'not text: \\377'; true",
            sturnus_teams::CHECK_SECONDS
        )
        .0
    );
    assert!(!run_check(&b.dir, "exit 3", sturnus_teams::CHECK_SECONDS).0);
    std::thread::sleep(std::time::Duration::from_millis(1200));
    assert!(!exists(&format!("{}/late.txt", b.dir)));
}

// ---------- second: what a check runs is the pieces' own code, and a turn said to be over can be taken up again ----------

#[test]
fn test_what_the_check_runs_cannot_turn_the_team_s_worktree_onto_a_branch_of_the_person_s() {
    let mut b = Base::setup();
    git(&b.repo, &["branch", "feature"]);
    let base = git(&b.repo, &["rev-parse", "main"]);
    let jid = b.new_job("add two things", 1, "git checkout -q feature"); // (the code under check switches the worktree it is run in to another branch)
    b.one(&jid, &[("one.txt", "1\n")], "one");
    let j = b.job(&jid);
    assert_eq!(
        (
            s(&j, "state"),
            s(&j, "note").contains("no longer its own"),
            git(&b.repo, &["rev-parse", "feature"]),
            git(&b.repo, &["rev-parse", "main"]),
            s(&j, "tip").to_string()
        ),
        ("failed", true, base.clone(), base.clone(), base.clone())
    );
    // (… or turns its `.git` to the person's own repository, after an earlier piece went in: the main branch stays where it is, and what is staged there stays staged)
    assert_eq!(
        git(&b.wt(&jid, ""), &["rev-parse", "--abbrev-ref", "HEAD"]),
        "feature"
    ); // (the worktree is left as the check left it: nothing is reset there)
    b.t = Arc::new(b.teams());
    let check = format!(
        "if test -e two.txt; then printf 'gitdir: {}/.git\\n' > .git; exit 1; fi",
        b.repo
    );
    let jid = b.new_job("add two things", 1, &check);
    b.plan(
        &jid,
        json!([{"id": "p1", "title": "one", "brief": "b"}, {"id": "p2", "title": "two", "brief": "b", "deps": ["p1"]}]),
    );
    b.work(&b.s.of("p1").id, &[("one.txt", "1")], true);
    b.tick();
    put(&format!("{}/staged.txt", b.repo), "staged by the person");
    git(&b.repo, &["add", "staged.txt"]);
    b.work(&b.s.of("p2").id, &[("two.txt", "2")], true);
    b.tick();
    let j = b.job(&jid);
    assert_eq!(
        (
            s(&j, "state"),
            s(&j, "note").contains("no longer its own"),
            git(&b.repo, &["rev-parse", "main"]),
            git(&b.repo, &["status", "--porcelain", "--untracked-files=no"])
        ),
        ("failed", true, base, "A  staged.txt".to_string())
    );
}

#[test]
fn test_a_turn_said_to_be_over_and_taken_up_again_is_not_over() {
    let b = Base::setup();
    b.t.settle.store(8, Ordering::SeqCst);
    let jid = b.new(1);
    b.plan(&jid, json!([{"id": "p1", "title": "one", "brief": "b"}]));
    b.tick_at(now() + 9.0);
    let p = b.s.of("p1");
    b.work(&p.id, &[("half.txt", "half")], true); // (it says its turn is over …)
    let said = b.s.get(&p.id).1;
    b.s.set(&p.id, "working", said); // (… and is pulled back to work a moment later: seen at work again)
    b.tick();
    b.s.set(&p.id, "stopped", said); // (then its terminal is closed mid-work)
    b.tick_at(now() + 60.0);
    let j = b.job(&jid);
    assert_eq!(
        (
            s(&pieces(&j)[0], "state"),
            b.tries(&jid, 0),
            s(&j, "tip") == s(&j, "base"),
            b.s.of("p1").id != p.id
        ),
        ("doing", 1, true, true)
    ); // (not taken as handed in: a new session takes the piece up)
}

#[test]
fn test_a_session_that_is_still_coming_is_waited_for_and_one_at_rest_for_ever_is_not() {
    let b = Base::setup();
    let jid = b.new(1);
    b.plan(&jid, json!([{"id": "p1", "title": "one", "brief": "b"}]));
    let p = b.s.of("p1");
    b.s.set(&p.id, "gone", 0.0); // (a deck just started again knows nothing of it yet, a moment after its step began)
    b.tick();
    assert_eq!(
        (b.states(&jid).1, b.s.made().len()),
        (m(&[("p1", "doing")]), 2)
    );
    b.tick_at(now() + START_SECONDS + 5.0); // (still not there after a while: gone)
    assert_eq!((b.tries(&jid, 0), b.s.made().len()), (1, 3));
    let again = b.s.of("p1");
    b.s.set(&again.id, "idle", 0.0); // (at rest, and it never says its turn is over)
    b.tick_at(now() + 60.0);
    assert_eq!(b.states(&jid).1, m(&[("p1", "doing")]));
    b.tick_at(now() + IDLE_SECONDS + 5.0);
    assert_eq!(
        (
            b.s.stopped().contains(&again.id),
            b.tries(&jid, 0),
            b.s.made().len()
        ),
        (true, 2, 4)
    ); // (ended, and the piece taken up once more)
}

#[test]
fn test_a_piece_with_nothing_to_do_and_one_whose_session_cannot_be_told() {
    let b = Base::setup();
    let jid = b.new(2);
    b.plan(
        &jid,
        json!([{"id": "p1", "title": "one", "brief": "b"}, {"id": "p2", "title": "two", "brief": "b"}]),
    );
    let (a, bb) = (b.s.of("p1"), b.s.of("p2"));
    b.s.end(&a.id);
    b.tick();
    b.s.end(&a.id); // (told once that nothing was committed, and again it commits nothing: there was nothing for it to do)
    b.work(&bb.id, &[("broken", "x")], true);
    let at_b = b.s.get(&bb.id).1;
    b.s.set(&bb.id, "stopped", at_b); // (said it was done, then closed; and its work does not pass: nobody is there to tell)
    b.tick();
    let j = b.job(&jid);
    let by: std::collections::HashMap<String, serde_json::Map<String, Value>> = pieces(&j)
        .into_iter()
        .map(|p| (s(&p, "id").to_string(), p))
        .collect();
    assert_eq!(
        (
            s(&by["p1"], "state"),
            s(&by["p1"], "note").contains("nothing to do"),
            s(&by["p2"], "state"),
            int(at(&by["p2"], "tries")),
            b.s.of("p2").id != bb.id,
            b.s.of("p2").prompt.contains("An earlier session")
        ),
        ("merged", true, "doing", 1, true, true)
    );
}

#[test]
fn test_a_lock_a_killed_check_left_and_a_merge_not_written_down_are_put_right() {
    let b = Base::setup();
    let jid = b.new(1);
    b.plan(
        &jid,
        json!([{"id": "p1", "title": "one", "brief": "b"}, {"id": "p2", "title": "two", "brief": "b"}]),
    );
    b.work(&b.s.of("p1").id, &[("one.txt", "1")], true);
    b.tick();
    let j = b.job(&jid);
    put(
        &format!("{}/.git/worktrees/{}/index.lock", b.repo, s(&j, "branch")),
        "",
    ); // (git was ended in the middle of something there)
    b.book
        .tx(|c| {
            // (and the deck ended after it moved the branch, before it wrote that down)
            c.execute(
                "UPDATE pieces SET state = 'merging' WHERE job = ? AND id = 'p1'",
                [&jid],
            )?;
            c.execute("UPDATE jobs SET tip = base WHERE id = ?", [&jid])?;
            Ok(())
        })
        .unwrap();
    b.work(&b.s.of("p2").id, &[("two.txt", "2")], true);
    b.tick();
    b.tick();
    let j2 = b.job(&jid);
    assert_eq!(
        (
            b.states(&jid),
            txt_files(&b.wt(&jid, "")),
            git(&b.repo, &["rev-parse", s(&j, "branch")]) == s(&j2, "tip")
        ),
        (
            ("accepting".into(), m(&[("p1", "merged"), ("p2", "merged")])),
            vec!["base.txt".to_string(), "one.txt".into(), "two.txt".into()],
            true
        )
    );
}

#[test]
fn test_a_repository_with_submodules_is_not_given_a_team() {
    let b = Base::setup();
    put(
        &format!("{}/.gitmodules", b.repo),
        "[submodule \"lib\"]\n\tpath = lib\n\turl = ../lib\n",
    );
    git(&b.repo, &["add", ".gitmodules"]);
    git(&b.repo, &["commit", "-q", "-m", "a submodule"]);
    assert_eq!(
        b.t.new(
            &b.repo,
            &json!("g"),
            &json!(1),
            "claude",
            &json!("true"),
            "",
            "build",
            None
        )
        .unwrap(),
        (None, "submodules".to_string())
    );
}

// ---------- shipped ----------

#[test]
fn test_the_engine_and_its_files_are_installed_and_every_step_has_its_skill() {
    // (the install is still the Python's: its list of files is where the engine and its files are said to go)
    let here = here();
    let script = read(&format!("{}/sturnus", reference()));
    let files = script.lines().find(|l| l.starts_with("FILES = ")).unwrap();
    assert!(files.contains("'teams.py'") && files.contains("'teams'"));
    for e in std::fs::read_dir(format!("{here}/teams/workflows")).unwrap() {
        let e = e.unwrap();
        let name = e.file_name().to_string_lossy().into_owned();
        let w: Value = serde_json::from_str(&read(&e.path().to_string_lossy())).unwrap();
        let mut steps: Vec<&String> = w["skills"].as_object().unwrap().keys().collect();
        steps.sort();
        assert_eq!(steps, ["accept", "back", "piece", "plan"], "{name}");
        for (step, skill) in w["skills"].as_object().unwrap() {
            assert!(
                std::path::Path::new(&format!("{here}/teams/skills/{}", skill.as_str().unwrap()))
                    .is_file(),
                "{name} {step}"
            );
        }
    }
}

// ---------- added in the port: what the Python's tests do not hold by itself ----------

#[test]
fn added_a_plain_folder_in_a_checkout_on_the_job_s_branch_is_not_its_worktree() {
    // (the person's checkout itself on a branch of the job's name, and a plain folder where that branch's worktree
    // would be: git, asked there, answers for the checkout, on that very branch, of this repository. Only its top
    // tells it apart. The Python's tests pass without that look; this one does not.)
    let b = Base::setup();
    let jid = b.new(1);
    let j = b.job(&jid);
    let branch = format!("{}-p1", s(&j, "branch"));
    git(&b.repo, &["checkout", "-q", "-b", &branch]);
    let path = b.wt(&jid, "-p1");
    std::fs::create_dir_all(&path).unwrap();
    assert!(!b.t._mine(&j, &path, &branch));
    let made = b.wt(&jid, "-p2");
    git(
        &b.repo,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            &format!("{}-p2", s(&j, "branch")),
            &made,
        ],
    );
    assert!(b.t._mine(&j, &made, &format!("{}-p2", s(&j, "branch")))); // (and one the job would have made is its own)
}

#[test]
fn added_without_waiting_the_merges_and_checks_are_done_by_a_thread_of_the_job_s_own() {
    // (the deck ticks without waiting: the merge is done by a thread of the job's, one at a time, and a tick meanwhile
    // starts no second one)
    let b = Base::setup();
    let jid = b.new_job("add two things", 1, "sleep 1 && test -e base.txt");
    b.plan(&jid, json!([{"id": "p1", "title": "one", "brief": "b"}]));
    b.work(&b.s.of("p1").id, &[("one.txt", "1\n")], true);
    let began = now();
    b.t.tick(None, false).unwrap();
    assert!(now() - began < 1.0, "the tick waited for the check");
    assert_eq!(b.states(&jid).1, m(&[("p1", "checking")]));
    b.t.tick(None, false).unwrap(); // (while the first is at work)
    while b.states(&jid).1 != m(&[("p1", "merged")]) {
        assert!(now() - began < 30.0, "never merged: {:?}", b.states(&jid));
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let merges = at(&b.job(&jid), "log")
        .as_array()
        .unwrap()
        .iter()
        .filter(|x| x["what"] == "merged")
        .count();
    assert_eq!(merges, 1);
    b.t.tick(None, false).unwrap();
    assert_eq!(b.states(&jid).0, "accepting");
}

// (fixed in 0.45.1: when the deck ticks without waiting, what `_verify` raised in the job's own thread (the record
// locked, the deck's `standing` failing) was printed and lost: the job stayed as it was, tried again at every tick for
// ever, with nothing on the page to say why it did not move; a tick that waits fails the job at once. Now it is said
// on the job, as its note, the job is tried again at the next ticks, and after three in a row it has failed as a tick
// that waits would have failed it; one that goes through takes the note away)
#[test]
fn added_what_stops_the_job_s_own_thread_is_said_on_the_job_and_three_in_a_row_fail_it() {
    use std::sync::atomic::AtomicUsize;
    let mut b = Base::setup();
    // (the deck's `standing` fails, as many times as `fails` says, when asked from a thread other than the test's:
    // that is, from the job's own thread, where the merges and checks are done)
    let fails = Arc::new(AtomicUsize::new(0));
    // (and, from any thread, once after as many answers as `later` says)
    let later: Arc<Mutex<Option<usize>>> = Arc::new(Mutex::new(None));
    let main = std::thread::current().id();
    let (s1, s2, s3, s4, f, l) = (
        b.s.clone(),
        b.s.clone(),
        b.s.clone(),
        b.s.clone(),
        fails.clone(),
        later.clone(),
    );
    let t = Teams::open(
        b.book.clone(),
        move |kind, cwd, prompt, title| Ok(s1.start(kind, cwd, prompt, title)),
        move |sid, text| Ok(s2.say(sid, text)),
        move |sid| {
            if std::thread::current().id() != main
                && f.fetch_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1))
                    .is_ok()
            {
                return Err(raised("OperationalError", "database is locked"));
            }
            let mut l = l.lock().unwrap();
            match *l {
                Some(0) => {
                    *l = None;
                    return Err(raised("OperationalError", "database is locked"));
                }
                Some(n) => *l = Some(n - 1),
                None => {}
            }
            Ok(s3.standing(sid))
        },
        move |sid| {
            s4.stop(sid);
            Ok(())
        },
        &format!("{}/jobs", b.dir),
        &format!("{}/own", b.dir),
    )
    .unwrap()
    .with_here(&here());
    t.settle.store(0, Ordering::SeqCst);
    b.t = Arc::new(t);
    let note = |jid: &str| s(&b.job(jid), "note").to_string();
    let seen = |jid: &str| {
        let j = b.job(jid);
        (s(&j, "state").to_string(), s(&j, "note").to_string())
    };
    // (what the job's own thread made of it next: a tick without waiting, and the job looked at until its note
    // changes, ticking again only when nothing came of the last; so no outcome is passed over)
    let next = |jid: &str| {
        let (was, began) = (seen(jid), now());
        loop {
            b.t.tick(None, false).unwrap();
            let tick = now();
            while now() - tick < 0.3 {
                let got = seen(jid);
                if got.1 != was.1 {
                    return got;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            assert!(now() - began < 30.0, "nothing came of it: {was:?}");
        }
    };
    let failed = |n: u32| {
        format!(
            "merging and checking failed ({n} of 3 in a row; tried again at the next look): OperationalError: database is locked"
        )
    };
    let working = |n: &str| ("working".to_string(), n.to_string());

    // (twice, and then it goes through: the note said each time, and taken away after)
    let jid = b.new(1);
    b.plan(&jid, json!([{"id": "p1", "title": "one", "brief": "b"}]));
    b.work(&b.s.of("p1").id, &[("one.txt", "1\n")], true);
    fails.store(2, Ordering::SeqCst);
    assert_eq!(next(&jid), working(&failed(1)));
    assert_eq!(b.states(&jid).1, m(&[("p1", "checking")])); // (it stays as it was, to be tried again)
    assert_eq!(next(&jid), working(&failed(2)));
    assert_eq!(next(&jid).1, ""); // (and the tick that started it may have moved the job on already)
    assert_eq!(b.states(&jid).1, m(&[("p1", "merged")]));
    b.t.tick(None, false).unwrap();
    assert_eq!(seen(&jid), ("accepting".to_string(), String::new()));
    assert!(b.t.stop(&jid).unwrap()); // (one job of a repository at a time)

    // (three in a row: the job has failed, with what a tick that waits would have said)
    let jid = b.new(1);
    b.plan(&jid, json!([{"id": "p1", "title": "one", "brief": "b"}]));
    b.work(&b.s.of("p1").id, &[("one.txt", "1\n")], true);
    fails.store(3, Ordering::SeqCst);
    assert_eq!(next(&jid), working(&failed(1)));
    assert_eq!(next(&jid), working(&failed(2)));
    assert_eq!(
        next(&jid),
        (
            "failed".to_string(),
            "OperationalError: database is locked".to_string()
        )
    );
    assert_eq!(b.states(&jid).1, m(&[("p1", "checking")]));
    assert_eq!(at(&b.job(&jid), "log")[0]["what"], "failed");
    assert_eq!(fails.load(Ordering::SeqCst), 0);

    // (the same failure where the tick waits: the job fails at once, with the same note. The piece's session is asked
    // once by the tick, whether its turn is over, and then by `_verify`: the second answer fails)
    let jid = b.new(1);
    b.plan(&jid, json!([{"id": "p1", "title": "one", "brief": "b"}]));
    b.work(&b.s.of("p1").id, &[("one.txt", "1\n")], true);
    *later.lock().unwrap() = Some(1);
    b.t.tick(None, true).unwrap();
    assert_eq!(
        (b.states(&jid), note(&jid)),
        (
            ("failed".to_string(), m(&[("p1", "checking")])),
            "OperationalError: database is locked".to_string()
        )
    );
}

// ---------- what the Python raises at and the Rust carries on from (porting.md, "teams.py (brief 06), guess_check") ----

/// D's mode set to MODE for as long as the value lives; put back when it is dropped (a folder that cannot be listed
/// cannot be removed either).
struct Mode(String, u32);

impl Mode {
    fn set(d: &str, mode: u32) -> Mode {
        use std::os::unix::fs::PermissionsExt;
        let was = std::fs::metadata(d).unwrap().permissions().mode();
        std::fs::set_permissions(d, std::fs::Permissions::from_mode(mode)).unwrap();
        Mode(d.into(), was)
    }
}

impl Drop for Mode {
    fn drop(&mut self) {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&self.0, std::fs::Permissions::from_mode(self.1));
    }
}

// (the Python's `(json.load(f) or {}).get('scripts')` raises AttributeError on a package.json that is JSON but no
// object, and nothing catches it: the team's page fails for that repository. Here such a file says nothing, and the
// next file is asked)
#[test]
fn added_a_package_json_that_is_no_object_says_nothing_and_the_next_file_is_asked() {
    let b = Base::setup();
    let d = format!("{}/guess", b.dir);
    std::fs::create_dir_all(&d).unwrap();
    for text in [
        "[1]",
        "\"npm test\"",
        "5",
        "true",
        "[{\"scripts\": {\"test\": \"jest\"}}]",
    ] {
        put(&format!("{d}/package.json"), text);
        assert_eq!(sturnus_teams::guess_check(&d), "", "{text}");
        put(&format!("{d}/Cargo.toml"), "");
        assert_eq!(sturnus_teams::guess_check(&d), "cargo test", "{text}");
        std::fs::remove_file(format!("{d}/Cargo.toml")).unwrap();
    }
}

// (the Python's `os.listdir` of a `tests` folder that cannot be listed raises PermissionError, uncaught: the same page
// fails. Here it is taken as empty)
#[test]
fn added_a_tests_folder_that_cannot_be_listed_is_taken_as_empty() {
    let b = Base::setup();
    let d = format!("{}/guess", b.dir);
    std::fs::create_dir_all(format!("{d}/tests")).unwrap();
    put(&format!("{d}/tests/test_a.py"), "");
    assert_eq!(
        sturnus_teams::guess_check(&d),
        "python3 -m unittest discover -s tests"
    );
    let _closed = Mode::set(&format!("{d}/tests"), 0o000);
    if std::fs::read_dir(format!("{d}/tests")).is_ok() {
        return; // (an account that reads every folder whatever its mode, as root does: nothing to see here)
    }
    assert_eq!(sturnus_teams::guess_check(&d), "");
}

// (and the person's own `workflows` folder that cannot be listed: the Python's `workflows()` raises PermissionError,
// and the team's page fails. Here it is taken as empty: the workflows shipped are still offered)
#[test]
fn added_a_workflows_folder_that_cannot_be_listed_is_taken_as_empty() {
    let b = Base::setup();
    let shipped = b.t.workflows();
    assert!(shipped.contains_key("build"));
    let own = format!("{}/own/workflows", b.dir);
    std::fs::create_dir_all(&own).unwrap();
    put(
        &format!("{own}/mine.json"),
        r#"{"skills": {"plan": "plan.md"}, "name": "Mine"}"#,
    );
    assert_eq!(
        b.t.workflows().keys().collect::<Vec<_>>(),
        ["build", "lean", "mine"]
    );
    let _closed = Mode::set(&own, 0o000);
    if std::fs::read_dir(&own).is_ok() {
        return; // (an account that reads every folder whatever its mode: nothing to see here)
    }
    assert_eq!(b.t.workflows(), shipped);
}

// ---------- new: what git ignores, brought into every worktree of a team ----------

/// New: the planner's worktree, each piece's and the tree the check runs on get the main checkout's files that its
/// `.worktreeinclude` names and git ignores (the check's tree again before each check: putting it back takes
/// everything untracked away); none of them is ever committed. Each is said once in the job's log. A session's
/// worktree is new until a session is started in it (the deck then runs the person's setup command first); the
/// check's tree never is.
#[test]
fn test_every_worktree_of_a_team_gets_the_files_git_ignores_that_worktreeinclude_names() {
    let b = Base::setup();
    put(
        &format!("{}/.git/info/exclude", b.repo),
        ".env\n.worktreeinclude\n",
    );
    put(&format!("{}/.worktreeinclude", b.repo), ".env\n");
    put(&format!("{}/.env", b.repo), "KEY=made-up\n");
    let jid = b.new_job("add two things", 1, "test -e .env && test -e base.txt");
    assert_eq!(
        read(&format!("{}/.env", b.wt(&jid, "-plan"))),
        "KEY=made-up\n"
    );
    b.plan(
        &jid,
        json!([{"id": "p1", "title": "the first", "brief": "write one.txt"}]),
    );
    let piece = b.s.of("p1");
    assert_eq!(read(&format!("{}/.env", piece.cwd)), "KEY=made-up\n");
    assert!(sturnus_base::carry::taken(&piece.cwd));
    b.work(&piece.id, &[("one.txt", "1\n")], true);
    b.tick();
    // (the check, which needs .env, passed on the team's tree: the file was there. Put back after the merge, the
    // tree has nothing untracked again, until the next check)
    assert_eq!(b.states(&jid), ("accepting".into(), m(&[("p1", "merged")])));
    let trunk = b.wt(&jid, "");
    assert!(!exists(&format!("{trunk}/.env")));
    assert!(!sturnus_base::carry::taken(&trunk));
    let branch = s(&b.job(&jid), "branch").to_string();
    assert_eq!(
        git(&b.repo, &["ls-tree", "-r", "--name-only", &branch]),
        "base.txt\none.txt"
    );
    // (each line in both languages: the page shows the one it is in, agents read the English)
    let said: Vec<(String, String)> = at(&b.job(&jid), "log")
        .as_array()
        .unwrap()
        .iter()
        .filter(|x| x["what"] == "ignored files brought over")
        .map(|x| sturnus_teams::two_tongues(x).expect("kept in both languages"))
        .rev()
        .collect();
    let line = |name: &str| {
        (
            format!("{branch}{name}：从主工作区带过来 1 个 git 不管的文件（按 .worktreeinclude）"),
            format!(
                "{branch}{name}: 1 file git ignores brought over from the main checkout (as .worktreeinclude says)"
            ),
        )
    };
    assert_eq!(
        said,
        [line("-plan"), line("-p1"), line(""), line("-accept0")]
    );
    assert_eq!(
        sturnus_teams::two_tongues(
            &serde_json::json!({"what": "started", "text": "{\"zh\": \"x\", \"en\": \"y\"}"})
        ),
        None
    );
    // (the one that accepts works in a worktree of its own, with the same files)
    assert_eq!(
        read(&format!("{}/.env", b.s.of("验收").cwd)),
        "KEY=made-up\n"
    );
}

/// New: with no `.worktreeinclude`, a team's worktrees are as they always were, and the job's log says nothing of it.
#[test]
fn test_with_no_worktreeinclude_a_team_s_worktrees_are_as_before() {
    let b = Base::setup();
    put(&format!("{}/.git/info/exclude", b.repo), ".env\n");
    put(&format!("{}/.env", b.repo), "KEY=made-up\n");
    let jid = b.new(1);
    assert!(!exists(&format!("{}/.env", b.wt(&jid, "-plan"))));
    b.one(&jid, &[("one.txt", "1\n")], "one");
    assert_eq!(b.states(&jid), ("accepting".into(), m(&[("p1", "merged")])));
    assert!(!exists(&format!("{}/.env", b.wt(&jid, ""))));
    assert!(
        at(&b.job(&jid), "log")
            .as_array()
            .unwrap()
            .iter()
            .all(|x| x["what"] != "ignored files brought over")
    );
}
