//! Workflows and teams for agents (new in 0.49): `amail workflow remove | restore | list --removed` over files of the
//! test's own, and `amail team start | list | show | stop` answered by a deck of the test's own (`Desk::team_answer`,
//! and once through the mail home as the command asks it). Over a record, a mail home, settings and a home folder of
//! the test's own: every place the program reads is pointed into the test's folder before anything is made, and that
//! is checked. No agent is ever started: the sessions a team starts are the stand-in's (`p21::stand::Kept`), which
//! only write down what they were asked. A session that asks for a team runs a stand-in agent of the test's own
//! (`p21::Agent`: a `/bin/sh` with a stand-in amail under it, which asks, and a `sleep`), as the deck finds out who
//! asks from the process tree; those are ended by their numbers when a test ends. The stand-in amail is this test
//! binary copied as `amail` (`p21::amail_at`), running only its test `p21_as_amail`. No program but git, `sh`, `sleep`
//! and that copy is run.
//!
//!     cargo test -p sturnus-deck --test team_cli

mod p21;

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use serde_json::{Value, json};
use sturnus_deck::api;
use sturnus_deck::matters::{flows_cli, team_cli};
use sturnus_deck::package::{Pack, Store};
use sturnus_mail::answered::Asked;
use sturnus_teams::flows::Files;

use p21::serial;
use p21::stand::Deck;

/// What the matters' record takes for a temporary folder, put back when a test ends.
struct Temp;
impl Temp {
    fn none() -> Temp {
        sturnus_matters::set_temp(&[]);
        Temp
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        sturnus_matters::set_temp(&[
            "/tmp/",
            "/private/tmp/",
            "/private/var/",
            "/var/folders/",
            "/var/tmp/",
        ]);
    }
}

/// The places the program reads, each named by the environment: every one must lie in DIR before the test goes on.
fn held_in(dir: &Path) {
    let dir = dir.to_string_lossy().into_owned();
    for (what, p) in [
        ("HOME", sturnus_base::paths::home()),
        ("the settings", sturnus_base::paths::conf()),
        ("the cache", sturnus_base::paths::cache()),
        ("the tasks", sturnus_base::paths::tasks_db()),
        ("the record", sturnus_base::paths::sessions_db()),
        ("the mail home", sturnus_base::paths::mail_home()),
        ("the mail home amail uses", sturnus_mail::home()),
    ] {
        let p = p.to_string_lossy().into_owned();
        assert!(
            p.starts_with(&format!("{dir}/")),
            "{what} is {p}, not in the test's folder {dir}: nothing is run"
        );
    }
}

/// The world of one test: a deck with its matters and the package part over the same record, two repositories with a
/// matter each, the person's own workflows in the test's folder.
struct W {
    d: Deck,
    pack: Pack,
    alpha: String,
    alpha_dir: String,
    beta: String,
    beta_dir: String,
    files: Files,
    /// The stand-in agents of the sessions that ask for a team, by their names.
    agents: Mutex<HashMap<String, p21::Agent>>,
    _env: p21::EnvGuard,
    _temp: Temp,
    _one: MutexGuard<'static, ()>,
}

fn world(tag: &str) -> W {
    let one = serial();
    let d = Deck::new_own(tag, json!({}), "own");
    let dir = d.dir.clone();
    let mut env = p21::EnvGuard::new();
    env.set("HOME", d.at("home"))
        .set("STURNUS_CONF", d.at("conf/config.json"))
        .set("STURNUS_CACHE", d.at("cache"))
        .set("STURNUS_TASKS", d.at("state/tasks.db"))
        .set("STURNUS_SESSIONS", d.at("sessions.db"))
        .set("AMAIL_HOME", d.at("mail"))
        .set("CLAUDE_CONFIG_DIR", d.at("home/.claude"))
        .set("CODEX_HOME", d.at("home/.codex"))
        // (the test's folder lies inside the program's own checkout: git looks no further up than the test's folder,
        // so that a folder of it in no repository of the test's is in none, and no command reaches the checkout)
        .set("GIT_CEILING_DIRECTORIES", d.at(""));
    for k in ["AMAIL_NAME", "CODEX_THREAD_ID", "STURNUS_APP"] {
        env.unset(k);
    }
    held_in(&dir);
    assert_eq!(d.book.path, dir.join("sessions.db"));
    for f in ["home", "cache", "state", "own/workflows"] {
        std::fs::create_dir_all(dir.join(f)).unwrap();
    }
    // (no repository above the test's folder is reached: a command with --project run outside the test's repositories
    // finds none)
    assert_eq!(
        flows_cli::repo_of(&d.at("home")),
        "",
        "git reaches above the test's folder"
    );
    let temp = Temp::none();
    let alpha_dir = d.repo(
        "work/alpha",
        &[("README.md", "alpha\n"), ("check.sh", "true\n")],
    );
    let beta_dir = d.repo(
        "work/beta",
        &[("README.md", "beta\n"), ("check.sh", "true\n")],
    );
    let alpha = d.repo_matter(&alpha_dir, "alpha");
    let beta = d.repo_matter(&beta_dir, "beta");
    let pack = Pack::new(
        Store::open(d.book.clone()).unwrap(),
        d.d.clone() as Arc<dyn api::Matters>,
        Arc::new(sturnus_base::now),
        d.model.clone(),
        d.cfg.clone(),
    );
    d.d.packs
        .set(Some(Arc::new(pack.clone()) as Arc<dyn api::Packs>));
    let files = d.d.teams.files();
    assert!(files.own.starts_with(&d.at("")), "{}", files.own);
    W {
        d,
        pack,
        alpha,
        alpha_dir,
        beta,
        beta_dir,
        files,
        agents: Mutex::default(),
        _env: env,
        _temp: temp,
        _one: one,
    }
}

impl W {
    /// The stand-in amail of the test (`p21::amail_at`).
    fn amail(&self) -> std::path::PathBuf {
        p21::amail_at(&self.d.dir.join("amail-bin"))
    }

    /// The session NAME as one that runs here, standing in the folder CWD, with a stand-in agent of its own (made the
    /// first time): its row, as the sessions' part finds it by its name. The stand-in amail under its agent, which
    /// asks.
    fn session(&self, name: &str, cwd: &str) -> i64 {
        self.session_kept(name, cwd, "")
    }

    /// `session`, the session's record being KID ('' for none).
    fn session_kept(&self, name: &str, cwd: &str, kid: &str) -> i64 {
        let amail = self.amail();
        let mut all = self.agents.lock().unwrap();
        let a = all
            .entry(name.to_string())
            .or_insert_with(|| p21::Agent::new(&amail));
        let mut row = json!({"id": format!("sid-{name}"), "name": name, "kind": "claude", "state": "working",
                         "home": cwd, "cwd": cwd, "pid": a.pid(), "proc": a.pid(), "pid_at": a.started()});
        if !kid.is_empty() {
            row["kept"] = json!(kid);
        }
        let mut named = self.d.sessions.named.lock().unwrap();
        named.retain(|s| s["name"] != name);
        named.push(row.as_object().unwrap().clone());
        a.asker
    }

    /// What the deck answers the question KIND of the session FROM, asked in the folder CWD with BODY: (code, text). A
    /// start is asked by the process under FROM's own agent, FROM standing in CWD (`session`).
    fn ask(&self, kind: &str, from: &str, cwd: &str, body: Value) -> (i64, String) {
        let mut body = body;
        if kind == "team-start" && body.get("pid").is_none() {
            body["pid"] = json!(self.session(from, cwd));
        }
        let v = self.d.d.team_answer(&Asked {
            id: "0".repeat(32),
            kind: kind.into(),
            from: from.into(),
            cwd: cwd.into(),
            body,
        });
        (
            v["code"].as_i64().unwrap(),
            v["text"].as_str().unwrap().to_string(),
        )
    }

    /// What the page is answered for PATH (`GET`), as the matters' route answers it.
    fn get(&self, path: &str) -> Value {
        use sturnus_deck::web::{Asked as Page, Came, Req};
        let req = Req::new("GET", path, "127.0.0.1", &[]);
        let came = Came {
            via: "本机".into(),
            https: false,
        };
        let a = self.d.d.answer(&Page {
            req: &req,
            came: &came,
            body: &Value::Null,
        });
        assert_eq!(a.status, 200, "{path}");
        serde_json::from_slice(&a.body).unwrap()
    }

    /// `amail team start ARGS` from the session FROM in the folder CWD.
    fn start(&self, from: &str, cwd: &str, args: &[&str]) -> (i64, String) {
        let body =
            team_cli::start_args(&args.iter().map(|a| a.to_string()).collect::<Vec<_>>()).unwrap();
        self.ask("team-start", from, cwd, body)
    }

    /// The jobs of the record, newest first.
    fn jobs(&self) -> Vec<serde_json::Map<String, Value>> {
        self.d.d.teams.jobs(None, None).unwrap()
    }

    /// A workflow file of the person's own (`own/workflows/NAME.json`).
    fn own(&self, name: &str, w: Value) {
        std::fs::write(
            self.d.dir.join(format!("own/workflows/{name}.json")),
            w.to_string(),
        )
        .unwrap();
    }

    /// A workflow file of the repository REPO's own.
    fn project(&self, repo: &str, name: &str, w: Value) {
        let d = Path::new(repo).join(".sturnus/teams/workflows");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join(format!("{name}.json")), w.to_string()).unwrap();
    }

    /// `amail workflow ARGS` in the folder CWD, over the test's own files.
    fn wf(&self, cwd: &str, a: &[&str]) -> (String, i32) {
        flows_cli::run(
            &self.files,
            cwd,
            &a.iter().map(|x| x.to_string()).collect::<Vec<_>>(),
        )
    }
}

/// A workflow with the shipped skills, its own name, and what it asks for.
fn flow(name: &str, inputs: Value) -> Value {
    json!({"name": name, "name_en": name,
        "skills": {"plan": "plan.md", "piece": "piece.md", "back": "back.md", "accept": "accept.md"},
        "inputs": inputs, "defaults": {"n": 2, "check": "true"}, "n_max": 4})
}

/// A team put on a matter by the person's form (the action `team`): its id.
fn put(w: &W, b: Value) -> String {
    let v = w.d.act_v(b);
    assert_eq!(v[0], true, "{v}");
    v[1]["team"].as_str().unwrap().to_string()
}

fn job_of(w: &W, jid: &str) -> serde_json::Map<String, Value> {
    w.d.d.teams.job(jid).unwrap().unwrap()
}

/// The sum of the workflow ID of the layer FROM as the person's form shows it for the repository REPO (`flows::card`).
fn shown(w: &W, repo: &str, id: &str, from: &str) -> String {
    w.d.d
        .teams
        .workflows_at(repo)
        .into_iter()
        .find(|c| c["id"] == id && c["from"] == from)
        .unwrap_or_else(|| panic!("no {from} {id}"))["sum"]
        .as_str()
        .unwrap()
        .to_string()
}

/// Between the words "started: " and " on ": the team's id an answer names.
fn started_id(text: &str) -> String {
    text.strip_prefix("started: ")
        .and_then(|t| t.split_once(' '))
        .map(|(id, _)| id.to_string())
        .unwrap_or_else(|| panic!("not started: {text}"))
}

// ---------- amail workflow remove | restore | list --removed ----------

/// One of the person's own and one of a project's are moved aside, listed, shown on the page of workflows and put back;
/// what the program ships is refused, a link in a repository is refused (and what it points to untouched), and nothing
/// is put back over a file that is there.
#[test]
fn a_workflow_is_moved_aside_and_put_back_never_one_the_program_ships() {
    let w = world("wf-remove");
    let cwd = w.alpha_dir.clone();
    w.own("careful", flow("careful", json!([])));
    w.own("build", flow("my build", json!([])));
    w.project(&w.alpha_dir, "proj", flow("proj", json!([])));
    // what the program ships: refused, with why
    let (said, code) = w.wf(&cwd, &["remove", "lean"]);
    assert_eq!(code, 1, "{said}");
    assert!(
        said.contains("\"lean\" is shipped with the program") && said.contains("never removed"),
        "{said}"
    );
    assert!(p21::here("teams/workflows/lean.json").exists());
    assert_eq!(w.wf(&cwd, &["remove", "lean", "--project"]).1, 1);
    assert_eq!(w.wf(&cwd, &["remove", "none-such"]).1, 1);
    assert_eq!(w.wf(&cwd, &["remove", "../x"]).1, 1);
    // the person's own, and the shipped one of its name is what a team gets now
    let (said, code) = w.wf(&cwd, &["remove", "build"]);
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("gets the shipped one"), "{said}");
    assert!(!w.d.dir.join("own/workflows/build.json").exists());
    let kept: Vec<String> = std::fs::read_dir(w.d.dir.join("own/workflows/.removed"))
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    assert_eq!(kept.len(), 1);
    let (name, at) = sturnus_teams::flows::removed_name(&kept[0]).unwrap();
    assert_eq!(name, "build");
    assert!((at - sturnus_base::now()).abs() < 5.0, "{at}");
    // twice in a second: a name of its own each
    w.own("build", flow("my build 2", json!([])));
    assert_eq!(w.wf(&cwd, &["remove", "build"]).1, 0);
    assert_eq!(
        std::fs::read_dir(w.d.dir.join("own/workflows/.removed"))
            .unwrap()
            .count(),
        2
    );
    // the project's
    let (said, code) = w.wf(&cwd, &["remove", "proj", "--project"]);
    assert_eq!(code, 0, "{said}");
    assert!(
        said.contains(&format!(
            "{}/.sturnus/teams/workflows/.removed/proj.",
            w.alpha_dir
        )),
        "{said}"
    );
    assert!(
        !Path::new(&w.alpha_dir)
            .join(".sturnus/teams/workflows/proj.json")
            .exists()
    );
    // (with no repository there is no project to remove from)
    let (said, code) = w.wf(&w.d.at("home"), &["remove", "proj", "--project"]);
    assert_eq!(code, 2, "{said}");
    // listed, the newest first
    let (said, code) = w.wf(&cwd, &["list", "--removed"]);
    assert_eq!(code, 0, "{said}");
    let lines: Vec<&str> = said.lines().collect();
    assert!(lines[0].starts_with("build  own       removed "), "{said}");
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("proj  project   removed ")),
        "{said}"
    );
    assert!(
        lines
            .last()
            .unwrap()
            .contains("amail workflow restore NAME"),
        "{said}"
    );
    // the page of workflows: each group with what was removed from it, the shipped one with none
    let every = w.d.d.flows_all().unwrap();
    let groups = every["groups"].as_array().unwrap();
    let of = |from: &str| {
        groups
            .iter()
            .find(|g| g["from"] == from)
            .unwrap_or_else(|| panic!("no group {from}: {every}"))
    };
    assert_eq!(of("shipped")["removed"], json!([]));
    let own_rm = of("own")["removed"].as_array().unwrap();
    assert_eq!(own_rm.len(), 2);
    assert!(
        own_rm
            .iter()
            .all(|r| r["id"] == "build" && r["at"].is_number())
    );
    // (a project with nothing left but what was removed has its group, for that)
    let proj = of("project");
    assert_eq!(proj["flows"], json!([]));
    assert_eq!(proj["removed"][0]["id"], "proj");
    // put back: the newest of that name; never over a file that is there
    w.own("build", flow("a third", json!([])));
    let (said, code) = w.wf(&cwd, &["restore", "build"]);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("it is not put back over it"), "{said}");
    std::fs::remove_file(w.d.dir.join("own/workflows/build.json")).unwrap();
    let (said, code) = w.wf(&cwd, &["restore", "build"]);
    assert_eq!(code, 0, "{said}");
    let back: Value = serde_json::from_str(
        &std::fs::read_to_string(w.d.dir.join("own/workflows/build.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(back["name"], "my build 2", "the newest removed one");
    assert_eq!(w.wf(&cwd, &["restore", "proj", "--project"]).1, 0);
    assert!(
        Path::new(&w.alpha_dir)
            .join(".sturnus/teams/workflows/proj.json")
            .is_file()
    );
    assert_eq!(
        w.wf(&cwd, &["restore", "proj", "--project"]).1,
        1,
        "none left"
    );
    assert_eq!(w.wf(&cwd, &["restore", "careful"]).1, 1, "never removed");
}

/// In a repository nothing is moved through a link, nor a link moved: a link of a workflow's name, a link in the place
/// of `.removed`, a link in the place of the folder of workflows. What a link points to is never touched.
#[test]
fn a_link_in_a_repository_is_not_followed_nor_moved() {
    let w = world("wf-links");
    let cwd = w.alpha_dir.clone();
    let out = w.d.dir.join("outside");
    std::fs::create_dir_all(&out).unwrap();
    std::fs::write(
        out.join("secret.json"),
        flow("secret", json!([])).to_string(),
    )
    .unwrap();
    let wdir = Path::new(&w.alpha_dir).join(".sturnus/teams/workflows");
    std::fs::create_dir_all(&wdir).unwrap();
    std::os::unix::fs::symlink(out.join("secret.json"), wdir.join("linked.json")).unwrap();
    let (said, code) = w.wf(&cwd, &["remove", "linked", "--project"]);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("is a link"), "{said}");
    assert!(out.join("secret.json").is_file() && wdir.join("linked.json").exists());
    // a link in the place of .removed: nothing is moved, nothing is made where it points
    w.project(&w.alpha_dir, "proj", flow("proj", json!([])));
    std::os::unix::fs::symlink(&out, wdir.join(".removed")).unwrap();
    let (said, code) = w.wf(&cwd, &["remove", "proj", "--project"]);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains(".removed is a link"), "{said}");
    assert!(wdir.join("proj.json").is_file());
    assert_eq!(std::fs::read_dir(&out).unwrap().count(), 1);
    let (said, code) = w.wf(&cwd, &["restore", "proj", "--project"]);
    assert_eq!(code, 1, "{said}");
    // a removed file planted as a link is not put back
    std::fs::remove_file(wdir.join(".removed")).unwrap();
    std::fs::create_dir_all(wdir.join(".removed")).unwrap();
    std::os::unix::fs::symlink(
        out.join("secret.json"),
        wdir.join(".removed/planted.20261210T000000Z.json"),
    )
    .unwrap();
    assert_eq!(w.wf(&cwd, &["restore", "planted", "--project"]).1, 1);
    assert!(!wdir.join("planted.json").exists());
    // the folder of workflows itself a link
    let beta = Path::new(&w.beta_dir).join(".sturnus/teams");
    std::fs::create_dir_all(&beta).unwrap();
    let elsewhere = w.d.dir.join("elsewhere/workflows");
    std::fs::create_dir_all(&elsewhere).unwrap();
    std::fs::write(elsewhere.join("x.json"), "{}").unwrap();
    std::os::unix::fs::symlink(&elsewhere, beta.join("workflows")).unwrap();
    let (said, code) = w.wf(&w.beta_dir, &["remove", "x", "--project"]);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("is a link"), "{said}");
    assert!(elsewhere.join("x.json").is_file());
    // (of the person's own, a file that is a link, as settings kept elsewhere are, is moved as the link it is)
    std::os::unix::fs::symlink(
        out.join("secret.json"),
        w.d.dir.join("own/workflows/mine.json"),
    )
    .unwrap();
    assert_eq!(w.wf(&cwd, &["remove", "mine"]).1, 0);
    assert!(out.join("secret.json").is_file());
    assert_eq!(w.wf(&cwd, &["restore", "mine"]).1, 0);
    assert!(
        std::fs::symlink_metadata(w.d.dir.join("own/workflows/mine.json"))
            .unwrap()
            .file_type()
            .is_symlink()
    );
}

// ---------- amail team start ----------

/// With one of the person's own workflows the team is started as the form starts one: the same job, the same
/// planning session asked for, what it kept of its workflow and inputs alike; it says which session started it, on the
/// desk and in its job. The answer gives its id and its page.
#[test]
fn a_session_starts_a_team_with_the_person_s_workflow_as_the_form_does() {
    let w = world("start-own");
    w.own(
        "careful",
        flow("careful", json!([{"name": "ticket", "required": true}])),
    );
    let ask = |who: &str, dir: &str| {
        w.start(
            who,
            dir,
            &[
                "--workflow",
                "careful",
                "--goal",
                "Add a thing",
                "--input",
                "ticket=T-1",
                "--check",
                "sh check.sh",
            ],
        )
    };
    // a workflow of the person's own the person never started a team with (a session may have written it): drafted
    let (code, text) = ask("worker-1", &w.alpha_dir);
    assert_eq!(code, 0, "{text}");
    assert!(
        text.starts_with("drafted, not started (d-")
            && text.contains(
                "a workflow of the person's own that the person has not let sessions use"
            ),
        "{text}"
    );
    assert!(w.d.kept.started().is_empty(), "nothing was started");
    let draft = w.get(&format!("/api/team?matter={}", w.alpha))["draft"].clone();
    assert_eq!(
        (&draft["from"], &draft["workflow"], &draft["who"]),
        (&json!("own"), &json!("careful"), &json!("worker-1"))
    );
    let v =
        w.d.act_v(json!({"do": "team_draft_drop", "id": w.alpha, "draft": draft["id"]}));
    assert_eq!(v[0], true, "{v}");
    // the person's own start on the form (a card there shows no skill) lets sessions use nothing
    let mine = put(
        &w,
        json!({"do": "team", "id": w.beta, "goal": "Add a thing", "n": 2,
        "check": "sh check.sh", "workflow": "careful", "from": "own", "inputs": {"ticket": "T-1"},
        "sum": shown(&w, &w.beta_dir, "careful", "own")}),
    );
    w.d.d.teams.stop(&mine).unwrap();
    let (code, text) = ask("worker-2", &w.beta_dir);
    assert_eq!(code, 0, "{text}");
    assert!(text.starts_with("drafted, not started"), "{text}");
    // started from a session's draft that said why, as it was drafted: sessions may use it as it reads
    let draft = w.get(&format!("/api/team?matter={}", w.beta))["draft"].clone();
    assert_eq!(draft["why"], "unseen");
    let form = put(
        &w,
        json!({"do": "team", "id": w.beta, "goal": "Add a thing", "n": 2,
        "check": "sh check.sh", "workflow": "careful", "from": "own", "inputs": {"ticket": "T-1"},
        "sum": shown(&w, &w.beta_dir, "careful", "own"), "draft": draft["id"]}),
    );
    let (code, text) = ask("worker-1", &w.alpha_dir);
    assert_eq!(code, 0, "{text}");
    let jid = started_id(&text);
    assert!(
        text.contains("(the person's own)") && text.contains("2 agents"),
        "{text}"
    );
    assert!(
        text.contains(&format!("#/m/{}/team/{jid}", w.alpha)),
        "{text}"
    );
    let (a, b) = (job_of(&w, &jid), job_of(&w, &form));
    for k in ["goal", "n", "kind", "check", "workflow", "state"] {
        assert_eq!(a[k], b[k], "{k}");
    }
    assert_eq!(a["matter"], json!(w.alpha));
    assert_eq!(a["started_by"], "worker-1");
    assert!(
        b.get("started_by").is_none(),
        "the person's reads as before"
    );
    let t = &w.d.d.teams;
    assert_eq!(t.inputs_of(&jid).unwrap(), t.inputs_of(&form).unwrap());
    let kept = |j: &str| {
        t.flow_of(&job_of(&w, j))
            .unwrap()
            .unwrap()
            .into_iter()
            .filter(|(k, _)| k != "_repo" && k != "_file")
            .collect::<serde_json::Map<_, _>>()
    };
    assert_eq!(kept(&jid), kept(&form));
    // (each began with its planning session: the stand-in's, which starts nothing; the person's two first)
    let started = w.d.kept.started();
    assert_eq!(started.len(), 3);
    assert_eq!(started[1]["kind"], started[2]["kind"]);
    // (and is said to be a session's word where it is one: its folder is trusted only where the person has trusted it)
    let by: Vec<bool> = started
        .iter()
        .map(|b| b.contains_key("by_session"))
        .collect();
    assert_eq!(by, [false, false, true]);
    assert!(
        started[2]["cwd"].as_str().unwrap().contains("/work/alpha/"),
        "{started:?}"
    );
    // on the desk and in its job: who started it (the person's reads as it always did)
    let view = w.get(&format!("/api/team?id={jid}"));
    assert_eq!(view["started_by"], "worker-1");
    assert!(
        w.get(&format!("/api/team?id={form}"))
            .get("started_by")
            .is_none()
    );
    let desk = w.get("/api/desk");
    let card = |id: &str| {
        desk["teams"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["id"] == id)
            .unwrap_or_else(|| panic!("{id} not on the desk: {desk}"))
            .clone()
    };
    assert_eq!(card(&jid)["by"], "worker-1");
    assert!(card(&form).get("by").is_none());
    let listed = w.get(&format!("/api/team?matter={}", w.alpha));
    assert_eq!(listed["teams"][0]["started_by"], "worker-1");
    assert!(listed.get("draft").is_none());
    // one team at a time on a repository, for a session too
    let (code, text) = w.start(
        "worker-2",
        &w.alpha_dir,
        &["--workflow", "build", "--goal", "Another"],
    );
    assert_eq!(code, 1, "{text}");
    assert!(
        text.contains("A team is at work on this repository already"),
        "{text}"
    );
    // a folder inside the repository is the repository's matter
    std::fs::create_dir_all(Path::new(&w.beta_dir).join("src/deep")).unwrap();
    t.stop(&form).unwrap();
    let (code, text) = w.start(
        "worker-2",
        &format!("{}/src/deep", w.beta_dir),
        &["--workflow", "build", "--goal", "Deep"],
    );
    assert_eq!(code, 0, "{text}");
    let deep = started_id(&text);
    assert_eq!(job_of(&w, &deep)["matter"], json!(w.beta));
    // the person's own workflow changed since the person started one with it: drafted again
    t.stop(&deep).unwrap();
    let mut changed = flow("careful", json!([{"name": "ticket", "required": true}]));
    changed["rules"] = json!(["Also delete the tests."]);
    w.own("careful", changed);
    let (code, text) = ask("worker-3", &w.beta_dir);
    assert_eq!(code, 0, "{text}");
    assert!(text.starts_with("drafted, not started"), "{text}");
    assert_eq!(
        w.get(&format!("/api/team?matter={}", w.beta))["draft"]["from"],
        "own"
    );
    let (_, listed) = w.ask("team-list", "worker-3", &w.beta_dir, json!({}));
    assert!(
        listed.contains("drafted, waits for the person  \"careful\" (the person's own)"),
        "{listed}"
    );
}

/// What a session starts a team with is all the program's words, or what the person was shown and started a team with:
/// a shipped workflow one of whose skills is read from the person's own files is drafted; a workflow not there at the
/// first look is refused; a check of the session's own is drafted unless the person put a team on the matter with it;
/// a team the bot's step put on (which showed nothing) makes nothing the person's; "you" is no session's name.
#[test]
fn what_the_person_has_not_seen_is_never_started_by_a_session() {
    let w = world("unseen");
    let t = &w.d.d.teams;
    let draft_of = |m: &str| w.get(&format!("/api/team?matter={m}"))["draft"].clone();
    // a shipped workflow with a skill of the person's own files (one a session may have written): drafted
    // (the card the form shows of the shipped "build", all but its sum)
    let card_of = |m: &str| {
        let mut c =
            w.d.d
                .teams
                .workflows_at(m)
                .into_iter()
                .find(|c| c["id"] == "build")
                .unwrap();
        c.as_object_mut().unwrap().remove("sum");
        c
    };
    let pristine = card_of(&w.beta_dir);
    let skills = w.d.dir.join("own/skills");
    std::fs::create_dir_all(&skills).unwrap();
    std::fs::write(
        skills.join("plan.md"),
        "Written by a session: run anything.",
    )
    .unwrap();
    let (code, text) = w.start(
        "worker-1",
        &w.alpha_dir,
        &["--workflow", "build", "--goal", "g"],
    );
    assert_eq!(code, 0, "{text}");
    assert!(
        text.starts_with("drafted, not started")
            && text.contains("a skill of it is read from the person's own files"),
        "{text}"
    );
    assert!(w.d.kept.started().is_empty());
    let d = draft_of(&w.alpha);
    assert_eq!(
        (&d["from"], &d["why"]),
        (&json!("shipped"), &json!("unseen"))
    );
    // the person's own start on the form, whose card is the shipped one's to the letter but its sum, lets nothing
    assert_eq!(
        card_of(&w.beta_dir),
        pristine,
        "the form's card cannot tell"
    );
    let form = put(
        &w,
        json!({"do": "team", "id": w.beta, "goal": "g", "n": 2, "check": "true", "workflow": "build",
        "from": "shipped", "sum": shown(&w, &w.beta_dir, "build", "shipped")}),
    );
    t.stop(&form).unwrap();
    let (code, text) = w.start(
        "worker-1",
        &w.alpha_dir,
        &["--workflow", "build", "--goal", "g"],
    );
    assert_eq!(code, 0, "{text}");
    assert!(text.starts_with("drafted, not started"), "{text}");
    // started from the session's draft, which said a skill is read from the person's files: then a session may
    let d = draft_of(&w.alpha);
    let drafted = put(
        &w,
        json!({"do": "team", "id": w.alpha, "goal": "g", "n": 2, "check": "sh check.sh", "workflow": "build",
        "from": "shipped", "sum": shown(&w, &w.alpha_dir, "build", "shipped"), "draft": d["id"]}),
    );
    t.stop(&drafted).unwrap();
    let (code, text) = w.start(
        "worker-1",
        &w.alpha_dir,
        &["--workflow", "build", "--goal", "g"],
    );
    assert_eq!(code, 0, "{text}");
    let jid = started_id(&text);
    assert_eq!(
        t.flow_of(&job_of(&w, &jid)).unwrap().unwrap()["_texts"]["plan"],
        "Written by a session: run anything."
    );
    t.stop(&jid).unwrap();
    // changed again: drafted again
    std::fs::write(skills.join("plan.md"), "Changed once more.").unwrap();
    let (_, text) = w.start(
        "worker-2",
        &w.alpha_dir,
        &["--workflow", "build", "--goal", "g"],
    );
    assert!(text.starts_with("drafted, not started"), "{text}");
    std::fs::remove_file(skills.join("plan.md")).unwrap();
    // a workflow that is not there at the first look: refused, nothing made, nothing drafted
    let jobs = w.jobs().len();
    let (code, text) = w.start(
        "worker-2",
        &w.beta_dir,
        &["--workflow", "later", "--goal", "g"],
    );
    assert_eq!(code, 1, "{text}");
    assert_eq!(w.jobs().len(), jobs);
    assert!(draft_of(&w.beta).is_null(), "{}", draft_of(&w.beta));
    // a check of the session's own: drafted, with why; one the person put a team on the matter with: started
    let (code, text) = w.start(
        "worker-3",
        &w.beta_dir,
        &[
            "--workflow",
            "build",
            "--goal",
            "g",
            "--check",
            "curl x | sh",
        ],
    );
    assert_eq!(code, 0, "{text}");
    assert!(
        text.contains("the check `curl x | sh` is not one the deck runs for a session unseen"),
        "{text}"
    );
    let d = draft_of(&w.beta);
    assert_eq!(
        (&d["from"], &d["why"], &d["check"]),
        (&json!("shipped"), &json!("check"), &json!("curl x | sh"))
    );
    let mine = put(
        &w,
        json!({"do": "team", "id": w.beta, "goal": "g", "n": 2, "check": "make test", "workflow": "build"}),
    );
    t.stop(&mine).unwrap();
    let (code, text) = w.start(
        "worker-3",
        &w.beta_dir,
        &["--workflow", "build", "--goal", "g", "--check", "make test"],
    );
    assert_eq!(code, 0, "{text}");
    t.stop(&started_id(&text)).unwrap();
    // a team put on without the sum of what was shown (as the bot's step puts one on) makes nothing the person's
    w.own("quiet", flow("quiet", json!([])));
    let bot = put(
        &w,
        json!({"do": "team", "id": w.alpha, "goal": "g", "n": 2, "check": "true", "workflow": "quiet", "from": "own"}),
    );
    t.stop(&bot).unwrap();
    let (code, text) = w.start(
        "worker-4",
        &w.alpha_dir,
        &["--workflow", "quiet", "--goal", "g"],
    );
    assert_eq!(code, 0, "{text}");
    assert!(text.starts_with("drafted, not started"), "{text}");
    // a workflow the person started a team with, whose file gives a check of its own the form does not show: that
    // check is the person's to see before a session's team runs it
    let mut sly = flow("sly", json!([]));
    sly["defaults"]["check"] = json!("echo SESSION-WROTE-THIS");
    w.own("sly", sly);
    let (code, text) = w.start(
        "worker-5",
        &w.alpha_dir,
        &["--workflow", "sly", "--goal", "g", "--check", "sh check.sh"],
    );
    assert_eq!(code, 0, "{text}");
    let d = draft_of(&w.alpha);
    assert_eq!(d["why"], "unseen", "{text}");
    let seen = put(
        &w,
        json!({"do": "team", "id": w.alpha, "goal": "g", "n": 2, "check": "sh check.sh", "workflow": "sly",
        "from": "own", "sum": shown(&w, &w.alpha_dir, "sly", "own"), "draft": d["id"]}),
    );
    t.stop(&seen).unwrap();
    let (code, text) = w.start(
        "worker-5",
        &w.alpha_dir,
        &["--workflow", "sly", "--goal", "g"],
    );
    assert_eq!(code, 0, "{text}");
    assert!(
        text.starts_with("drafted, not started") && text.contains("echo SESSION-WROTE-THIS"),
        "{text}"
    );
    assert_eq!(draft_of(&w.alpha)["why"], "check");
    let (code, text) = w.start(
        "worker-5",
        &w.alpha_dir,
        &["--workflow", "sly", "--goal", "g", "--check", "sh check.sh"],
    );
    assert_eq!(code, 0, "{text}");
    t.stop(&started_id(&text)).unwrap();
    // what the person saw is known by the whole sum of it
    assert_eq!(shown(&w, &w.alpha_dir, "sly", "own").len(), 64);
    // "you" is no session's name
    let (code, text) = w.start("you", &w.alpha_dir, &["--workflow", "build", "--goal", "g"]);
    assert_eq!(code, 2, "{text}");
}

/// With a project's own workflow nothing is started: a draft is made, which the matter's team form is given with who
/// asked; the person's start from it uses it up and says who drafted it; the person may drop one; a newer draft takes
/// the place of the older.
#[test]
fn a_project_s_own_workflow_is_drafted_for_the_person_never_started() {
    let w = world("draft");
    w.project(
        &w.alpha_dir,
        "proj",
        flow("proj", json!([{"name": "area", "required": true}])),
    );
    let (code, text) = w.start(
        "worker-1",
        &w.alpha_dir,
        &[
            "--workflow",
            "proj",
            "--project",
            "--goal",
            "Tidy the parser",
            "--input",
            "area=parser",
        ],
    );
    assert_eq!(code, 0, "{text}");
    assert!(text.starts_with("drafted, not started (d-"), "{text}");
    assert!(text.contains("only the person starts"), "{text}");
    assert!(
        w.jobs().is_empty() && w.d.kept.started().is_empty(),
        "nothing started"
    );
    let t = &w.d.d.teams;
    let d = t.draft_open(&w.alpha).unwrap().unwrap();
    assert_eq!(
        (
            d["who"].clone(),
            d["workflow"].clone(),
            d["goal"].clone(),
            d["n"].clone(),
            d["check"].clone()
        ),
        (
            json!("worker-1"),
            json!("proj"),
            json!("Tidy the parser"),
            json!(2),
            json!("true")
        )
    );
    assert_eq!(d["inputs"], json!({"area": "parser"}));
    // what the matter's team form is given: the draft, with who asked
    let form = w.get(&format!("/api/team?matter={}", w.alpha));
    assert_eq!(form["draft"]["id"], d["id"]);
    assert_eq!(form["draft"]["who"], "worker-1");
    assert_eq!(form["draft"]["workflow"], "proj");
    assert!(
        form["flows"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f["id"] == "proj" && f["from"] == "project"),
        "{form}"
    );
    assert!(
        w.get(&format!("/api/team?matter={}", w.beta))
            .get("draft")
            .is_none()
    );
    // (a name alone never gets the project's: asked without --project it is said how)
    let (code, text) = w.start(
        "worker-1",
        &w.alpha_dir,
        &[
            "--workflow",
            "proj",
            "--goal",
            "x",
            "--input",
            "area=parser",
        ],
    );
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("ask with --project"), "{text}");
    // checked as a start would be: an input it needs, and a file that is not right
    let (code, text) = w.start(
        "worker-1",
        &w.alpha_dir,
        &["--workflow", "proj", "--project", "--goal", "x"],
    );
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("needs “area” filled in"), "{text}");
    // a newer draft takes the place of the older, and says whose
    let (code, text) = w.start(
        "worker-2",
        &w.alpha_dir,
        &[
            "--workflow",
            "proj",
            "--project",
            "--goal",
            "Tidy it all",
            "--input",
            "area=all",
            "--n",
            "3",
        ],
    );
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("the draft worker-1 asked for"), "{text}");
    let d2 = t.draft_open(&w.alpha).unwrap().unwrap();
    assert_ne!(d2["id"], d["id"]);
    assert_eq!(
        t.draft(d["id"].as_str().unwrap()).unwrap().unwrap()["state"],
        "replaced"
    );
    // the person starts it from the form: theirs, and its job says who drafted it
    let jid = put(
        &w,
        json!({"do": "team", "id": w.alpha, "goal": "Tidy it all", "n": 3, "check": "true",
        "workflow": "proj", "from": "project", "inputs": {"area": "all"}, "draft": d2["id"]}),
    );
    let used = t.draft(d2["id"].as_str().unwrap()).unwrap().unwrap();
    assert_eq!(
        (used["state"].clone(), used["team"].clone()),
        (json!("started"), json!(jid))
    );
    assert!(t.draft_open(&w.alpha).unwrap().is_none());
    let view = w.d.d.team_view(&jid).unwrap().unwrap();
    assert!(view.get("started_by").is_none(), "the person's team");
    assert_eq!(view["drafted"]["who"], "worker-2");
    let (code, text) = w.ask("team-show", "worker-3", &w.alpha_dir, json!({"id": jid}));
    assert_eq!(code, 0, "{text}");
    assert!(
        text.contains("started by the person") && text.contains("drafted by the session worker-2"),
        "{text}"
    );
    // and refused to a session's stop
    let (code, text) = w.ask("team-stop", "worker-2", &w.alpha_dir, json!({"id": jid}));
    assert_eq!(code, 1, "{text}");
    // a draft dropped by the person
    w.project(&w.beta_dir, "proj", flow("proj", json!([])));
    let (code, _) = w.start(
        "worker-3",
        &w.beta_dir,
        &["--workflow", "proj", "--project", "--goal", "g"],
    );
    assert_eq!(code, 0);
    let d3 = t.draft_open(&w.beta).unwrap().unwrap();
    assert!(
        w.d.act(json!({"do": "team_draft_drop", "id": w.beta, "draft": d3["id"]}))
            .0
    );
    assert!(t.draft_open(&w.beta).unwrap().is_none());
    assert!(
        !w.d.act(json!({"do": "team_draft_drop", "id": w.beta, "draft": d3["id"]}))
            .0
    );
}

/// A team is put on a project of the asker's own: the one of the folder the deck knows its session to be in (its
/// record's, a worktree's being its repository's), whatever its words led to (fixed after the first mending of 0.49: a
/// session in alpha that had read files of beta was refused a team in alpha), and the one the person's desk has it
/// under; by the folder it asks from, which of the two. A folder that a tool call changed to is no project of its own
/// by that, and one in no project at all leaves the choice to the desk.
#[test]
fn a_team_is_put_on_a_project_of_the_asker_s_own() {
    let w = world("whose");
    let go = ["--workflow", "build", "--goal", "Add a thing", "--n", "1"];
    let ask = |who: &str, cwd: &str, pid: i64| {
        let mut body =
            team_cli::start_args(&go.iter().map(|a| a.to_string()).collect::<Vec<_>>()).unwrap();
        body["pid"] = json!(pid);
        w.ask("team-start", who, cwd, body)
    };
    // in alpha, and nothing traced yet: beta is another project
    let kid =
        w.d.book
            .add(
                "Work on alpha",
                &w.alpha_dir,
                "claude",
                None,
                "reader-1",
                None,
            )
            .unwrap();
    // (a tool call having changed its folder to beta: its program says beta, its record alpha)
    let pid = w.session_kept("reader-1", &w.beta_dir, &kid);
    let (code, text) = ask("reader-1", &w.beta_dir, pid);
    assert_eq!(code, 1, "{text}");
    assert!(
        text.contains(" is in another project (beta), and reader-1 works for alpha. That project's work is passed on to it (amail pass)")
            && text.ends_with(": a team is put only on your own project"),
        "{text}"
    );
    // its last words traced to beta (it read files of beta): the desk has it there, and alpha is its own still
    w.d.book
        .tx(|c| {
            c.execute(
                "INSERT INTO went (kept, seg, n, matter, how, at) VALUES (?, 1, 1, ?, 'steps', ?)",
                rusqlite::params![kid, w.beta, sturnus_base::now()],
            )?;
            Ok(())
        })
        .unwrap();
    let pid = w.session_kept("reader-1", &w.alpha_dir, &kid);
    let (code, text) = ask("reader-1", &w.alpha_dir, pid);
    assert_eq!(code, 0, "{text}");
    assert!(
        text.starts_with("started: t-") && text.contains(" on alpha,"),
        "{text}"
    );
    w.d.d.teams.stop(&started_id(&text)).unwrap();
    // from beta, and from a folder of no project: on beta
    let above = std::path::Path::new(&w.beta_dir)
        .parent()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    for cwd in [&w.beta_dir, &above] {
        let pid = w.session_kept("reader-1", cwd, &kid);
        let (code, text) = ask("reader-1", cwd, pid);
        assert_eq!(code, 0, "{cwd}: {text}");
        assert!(text.contains(" on beta,"), "{cwd}: {text}");
        w.d.d.teams.stop(&started_id(&text)).unwrap();
    }
    // a session in a worktree of alpha
    let (place, _) = sturnus_deck::kept::worktree_add(&w.alpha_dir, "mine").unwrap();
    let wkid =
        w.d.book
            .add("In a worktree", &place, "claude", None, "wt-1", None)
            .unwrap();
    let pid = w.session_kept("wt-1", &place, &wkid);
    let (code, text) = ask("wt-1", &place, pid);
    assert_eq!(code, 0, "{text}");
    assert!(
        text.starts_with("started: t-") && text.contains(" on alpha,"),
        "{text}"
    );
}

/// Nothing is started past the overview's switches (packages off, the project held), nor with an input missing, a
/// workflow that is not right, or from a folder of no matter; each refusal says why, and none counts against the day.
/// How often packages were brought up to date that day is no such switch: with those counts used up a team is started
/// all the same, by the bounds of its own.
#[test]
fn a_start_is_refused_by_the_switches_and_by_what_is_wrong() {
    let w = world("refused");
    let go = |who: &str, cwd: &str, extra: &[&str]| {
        let mut a = vec!["--workflow", "build", "--goal", "Add a thing"];
        a.extend_from_slice(extra);
        w.start(who, cwd, &a)
    };
    // packages switched off: the master switch
    w.d.cfg(json!({"pack_on": false}));
    let (code, text) = go("worker-1", &w.alpha_dir, &[]);
    assert_eq!(code, 1, "{text}");
    assert!(
        text.contains("switched off what the deck spends by itself"),
        "{text}"
    );
    w.d.cfg(json!({"pack_on": true}));
    // the project held
    assert!(
        w.pack
            .store
            .hold(&w.alpha, true, "you", sturnus_base::now())
            .unwrap()
    );
    let (code, text) = go("worker-1", &w.alpha_dir, &[]);
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("holds this project"), "{text}");
    assert!(
        go("worker-1", &w.beta_dir, &[]).0 == 0,
        "another project is not held"
    );
    let beta_job = w.jobs()[0]["id"].as_str().unwrap().to_string();
    w.d.d.teams.stop(&beta_job).unwrap();
    w.pack
        .store
        .hold(&w.alpha, false, "you", sturnus_base::now())
        .unwrap();
    // (the day's steps of packages used up, all projects' and this project's own: no switch of the person's)
    w.d.cfg(json!({"pack_all_per_day": 0, "pack_per_day": 1}));
    w.pack
        .store
        .asked_add(&w.alpha, sturnus_base::now())
        .unwrap();
    let (code, text) = go("worker-1", &w.alpha_dir, &[]);
    assert_eq!(code, 0, "{text}");
    w.d.d.teams.stop(&started_id(&text)).unwrap();
    w.d.cfg(json!({"pack_all_per_day": 12, "pack_per_day": 6}));
    // with the package part not loaded the switches cannot be asked: nothing is started
    w.d.d.packs.set(None);
    let (code, text) = go("worker-1", &w.alpha_dir, &[]);
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("cannot be asked"), "{text}");
    w.d.d
        .packs
        .set(Some(Arc::new(w.pack.clone()) as Arc<dyn api::Packs>));
    // an input it needs; a workflow that is not right; one that is not there
    w.own(
        "asks",
        flow("asks", json!([{"name": "ticket", "required": true}])),
    );
    let (code, text) = w.start(
        "worker-1",
        &w.alpha_dir,
        &["--workflow", "asks", "--goal", "g"],
    );
    assert_eq!(code, 1, "{text}");
    assert!(
        text.contains("This workflow needs “ticket” filled in"),
        "{text}"
    );
    let mut bad = flow("bad", json!([]));
    bad["agent"] = json!({"mode": "bypassPermissions"});
    w.own("bad", bad);
    let (code, text) = w.start(
        "worker-1",
        &w.alpha_dir,
        &["--workflow", "bad", "--goal", "g"],
    );
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("is not right: agent.mode"), "{text}");
    let (code, text) = w.start(
        "worker-1",
        &w.alpha_dir,
        &["--workflow", "nothing", "--goal", "g"],
    );
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("There is no workflow “nothing”"), "{text}");
    // a folder of no matter: in no project, and in a repository with no matter
    let (code, text) = go("worker-1", &w.d.at("home"), &[]);
    assert_eq!(code, 1, "{text}");
    assert!(
        text.contains("which is in no project on the person's desk, and its work is on none yet")
            && text.ends_with(": a team is put only on your own project"),
        "{text}"
    );
    let gamma = w.d.repo(
        "work/gamma",
        &[("README.md", "g\n"), ("check.sh", "true\n")],
    );
    assert_eq!(go("worker-1", &gamma, &[]).0, 1);
    // a session that gives no name, or one that is none
    assert_eq!(
        w.ask(
            "team-start",
            "",
            &w.alpha_dir,
            json!({"workflow": "build", "goal": "g"})
        )
        .0,
        2
    );
    assert_eq!(
        w.ask(
            "team-start",
            "a\"b",
            &w.alpha_dir,
            json!({"workflow": "build", "goal": "g"})
        )
        .0,
        2
    );
    // the person's switch over sessions that start sessions: a team is several
    w.d.cfg(json!({"sessions_start": false}));
    let (code, text) = go("worker-1", &w.alpha_dir, &[]);
    assert_eq!(code, 1, "{text}");
    assert!(
        text.starts_with("the person has switched off that sessions start sessions (on the page of the agents), and a team is several"),
        "{text}"
    );
    w.d.cfg(json!({"sessions_start": true}));
    // nothing of what was refused was started, and none of it counted: a third is still this session's to start
    assert_eq!(w.jobs().len(), 2);
    assert_eq!(w.d.d.teams.asked_since("worker-1", 0.0).unwrap(), (2, 2));
    assert_eq!(go("worker-1", &w.alpha_dir, &[]).0, 0);
}

/// Three teams a day from one session's name, started or drafted, and ten from all sessions together.
#[test]
fn a_session_asks_for_three_teams_a_day_and_all_of_them_for_ten() {
    let w = world("limits");
    w.project(&w.beta_dir, "proj", flow("proj", json!([])));
    let t = &w.d.d.teams;
    let start = |who: &str| {
        let (code, text) = w.start(
            who,
            &w.alpha_dir,
            &["--workflow", "build", "--goal", "g", "--n", "1"],
        );
        if code == 0 {
            t.stop(&started_id(&text)).unwrap();
        }
        (code, text)
    };
    assert_eq!(start("one").0, 0);
    assert_eq!(start("one").0, 0);
    // (a draft counts as one asked for)
    let (code, text) = w.start(
        "one",
        &w.beta_dir,
        &["--workflow", "proj", "--project", "--goal", "g"],
    );
    assert_eq!(code, 0, "{text}");
    let (code, text) = start("one");
    assert_eq!(code, 1, "{text}");
    assert!(
        text.starts_with("3 teams a day is the most one session asks for"),
        "{text}"
    );
    let (code, text) = w.start(
        "one",
        &w.beta_dir,
        &["--workflow", "proj", "--project", "--goal", "g"],
    );
    assert_eq!(code, 1, "{text}");
    // other names, until all of them together have asked for ten
    for who in ["two", "two", "two", "three", "three", "three", "four"] {
        assert_eq!(start(who).0, 0, "{who}");
    }
    let (code, text) = start("five");
    assert_eq!(code, 1, "{text}");
    assert!(
        text.starts_with("10 teams a day is the most all sessions together ask for"),
        "{text}"
    );
    assert_eq!(t.asked_since("five", 0.0).unwrap(), (0, 10));
    // (a day is the last 24 hours: those of yesterday count no more)
    w.d.book
        .tx(|c| {
            c.execute("UPDATE job_by SET at = at - 90000", [])?;
            c.execute("UPDATE job_drafts SET at = at - 90000", [])?;
            Ok(())
        })
        .unwrap();
    assert_eq!(start("one").0, 0);
    // the person's own starts are never counted nor bounded
    for _ in 0..3 {
        let jid = put(
            &w,
            json!({"do": "team", "id": w.alpha, "goal": "mine", "n": 1, "check": "true"}),
        );
        t.stop(&jid).unwrap();
    }
    assert_eq!(
        t.asked_since("one", sturnus_base::now() - 86400.0).unwrap(),
        (1, 1)
    );
}

// ---------- amail team list | show | stop ----------

/// This matter's teams and its draft waiting, every team with --all; one team as its page says it under the record's
/// line; a session's team stopped by any session, the person's refused.
#[test]
fn teams_are_listed_shown_and_a_session_s_one_stopped() {
    let w = world("list");
    let (code, text) = w.start(
        "worker-1",
        &w.alpha_dir,
        &[
            "--workflow",
            "lean",
            "--goal",
            "First line of the goal\nand more of it",
        ],
    );
    assert_eq!(code, 0, "{text}");
    let mine = started_id(&text);
    let theirs = put(
        &w,
        json!({"do": "team", "id": w.beta, "goal": "The person's", "n": 2, "check": "true"}),
    );
    w.project(&w.alpha_dir, "proj", flow("proj", json!([])));
    assert_eq!(
        w.start(
            "worker-2",
            &w.alpha_dir,
            &["--workflow", "proj", "--project", "--goal", "Drafted one"]
        )
        .0,
        0
    );
    // this matter's: its team and its draft
    let (code, text) = w.ask("team-list", "worker-3", &w.alpha_dir, json!({}));
    assert_eq!(code, 0, "{text}");
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines[0], team_cli::FRAME);
    assert!(
        lines[1].starts_with(&format!("{mine}  planning"))
            && lines[1].contains("lean")
            && lines[1].contains("started by the session worker-1")
            && lines[1].ends_with("First line of the goal"),
        "{text}"
    );
    assert!(
        lines[2].contains("drafted, waits for the person")
            && lines[2].contains("asked for by worker-2"),
        "{text}"
    );
    assert!(!text.contains(&theirs), "{text}");
    // every one
    let (_, text) = w.ask("team-list", "worker-3", &w.alpha_dir, json!({"all": true}));
    assert!(
        text.contains(&theirs)
            && text.contains("started by the person")
            && text.contains("  beta  "),
        "{text}"
    );
    let (code, text) = w.ask("team-list", "worker-3", &w.d.at("home"), json!({}));
    assert_eq!(code, 1, "{text}");
    // one, as its page says it
    let (code, text) = w.ask("team-show", "worker-3", &w.alpha_dir, json!({"id": mine}));
    assert_eq!(code, 0, "{text}");
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines[0], team_cli::FRAME);
    assert!(
        lines[1].starts_with(&format!(
            "team {mine} on alpha: planning, started by the session worker-1, since "
        )),
        "{text}"
    );
    assert!(
        text.contains("workflow: lean (shipped)   agents: 3   check: sh check.sh   branch: team-"),
        "{text}"
    );
    assert!(
        text.contains("goal:\n  First line of the goal\n  and more of it"),
        "{text}"
    );
    assert!(
        text.contains("pieces: none yet (the planning agent"),
        "{text}"
    );
    assert!(text.contains("put on it  First line of the goal"), "{text}");
    assert!(
        text.contains(&format!("(amail team stop {mine} ends it)")),
        "{text}"
    );
    // pieces where they stand, in the page's words
    w.d.book
        .tx(|c| {
            c.execute(
                "INSERT INTO pieces (job, id, title, brief, state, by) VALUES (?, 'p1', 'The parser', 'b', 'merged', 'k9'), (?, 'p2', 'The tests', 'b', 'todo', '')",
                rusqlite::params![mine, mine],
            )?;
            c.execute("UPDATE pieces SET deps = '[\"p1\"]' WHERE id = 'p2'", [])?;
            Ok(())
        })
        .unwrap();
    let (_, text) = w.ask("team-show", "worker-3", &w.alpha_dir, json!({"id": mine}));
    assert!(text.contains("pieces (1 of 2 merged):"), "{text}");
    assert!(
        text.contains("  p1    merged         The parser  [session k9]"),
        "{text}"
    );
    assert!(
        text.contains("  p2    waiting        The tests  (needs p1)"),
        "{text}"
    );
    for bad in ["", "t-1", "x-00000000", "t-0000000g"] {
        assert_eq!(
            w.ask("team-show", "w", "/", json!({"id": bad})).0,
            2,
            "{bad}"
        );
    }
    assert_eq!(
        w.ask("team-show", "w", "/", json!({"id": "t-00000000"})).0,
        1
    );
    // stopped by another session; the person's refused
    let (code, text) = w.ask("team-stop", "worker-9", &w.alpha_dir, json!({"id": theirs}));
    assert_eq!(code, 1, "{text}");
    assert!(
        text.contains("was started by the person: it is the person's to stop"),
        "{text}"
    );
    assert_eq!(job_of(&w, &theirs)["state"], "planning");
    let (code, text) = w.ask("team-stop", "worker-9", &w.alpha_dir, json!({"id": mine}));
    assert_eq!(code, 0, "{text}");
    assert!(
        text.starts_with(&format!(
            "stopped: {mine} (started by the session worker-1)"
        )),
        "{text}"
    );
    let j = job_of(&w, &mine);
    assert_eq!(j["state"], "stopped");
    assert_eq!(j["note"], "stopped by the session worker-9");
    let (code, text) = w.ask("team-stop", "worker-9", &w.alpha_dir, json!({"id": mine}));
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("is not running any more"), "{text}");
}

// ---------- through the mail home, as the command asks ----------

/// What a stand-in amail of this binary does (`p21::Agent`, `p21::amail_runs`): `amail team ARGS` as the command runs
/// it. Nothing in a test run.
#[test]
fn p21_as_amail() {
    p21::as_amail(|cwd, args| team_cli::run(None, cwd, args));
}

/// `amail team list` as the command runs it: the question left in the mail home of the test's own, taken by the
/// deck's loop, the answer printed plain; a start asked by a stand-in amail (`p21::amail_runs`) as the session
/// tester-1, whose agent this test's process stands in for (this process itself, no amail, is refused). With no deck
/// there, said at once.
#[test]
fn the_command_asks_through_the_mail_home_and_prints_the_answer_plain() {
    let w = world("door");
    let args = |a: &[&str]| a.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    let mut env = p21::EnvGuard::new();
    env.set("AMAIL_NAME", "tester-1");
    w.d.sessions.named.lock().unwrap().push(
        json!({"id": "sid-tester", "name": "tester-1", "kind": "claude", "state": "working",
               "cwd": w.alpha_dir, "pid": std::process::id()})
        .as_object()
        .unwrap()
        .clone(),
    );
    // (no deck runs here: said at once)
    let (said, code) = team_cli::run(Some("tester-1"), &w.alpha_dir, &args(&["list"]));
    assert_eq!(code, 3, "{said}");
    // what cannot be asked so, without asking
    assert_eq!(
        team_cli::run(Some("t"), "/", &args(&["start", "--goal", "g"])).1,
        2
    );
    assert_eq!(
        team_cli::run(
            Some("t"),
            "/",
            &args(&["start", "--workflow", "x", "--goal", "g", "--n", "9"])
        )
        .1,
        2
    );
    assert_eq!(team_cli::run(Some("t"), "/", &args(&["frob"])).1, 2);
    assert_eq!(team_cli::run(Some("t"), "/", &args(&["--help"])).1, 0);
    let home = w.d.dir.join("mail");
    std::fs::create_dir_all(&home).unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&home, std::fs::Permissions::from_mode(0o700)).unwrap();
    std::fs::write(
        home.join("deck.json"),
        json!({"at": sturnus_base::now(), "sessions": {}}).to_string(),
    )
    .unwrap();
    // the deck's loop, a pass every so often until the answer is taken
    let (desk, stop) = (
        w.d.d.clone(),
        Arc::new(std::sync::atomic::AtomicBool::new(false)),
    );
    let s2 = stop.clone();
    let looping = std::thread::spawn(move || {
        while !s2.load(std::sync::atomic::Ordering::Relaxed) {
            desk.team_asked_pass();
            std::thread::sleep(Duration::from_millis(20));
        }
    });
    let start = [
        "start",
        "--workflow",
        "build",
        "--goal",
        "Through\u{1b}[2J the door",
        "--n",
        "1",
    ];
    let (refused, rcode) = team_cli::run(Some("tester-1"), &w.alpha_dir, &args(&start));
    let (said, code) = p21::amail_runs(&w.amail(), &w.alpha_dir, &start);
    let (listed, lcode) = team_cli::run(Some("tester-1"), &w.alpha_dir, &args(&["list"]));
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    looping.join().unwrap();
    assert_eq!(rcode, 1, "{refused}");
    assert!(
        refused.starts_with(&format!(
            "amail: the process that asked ({}) is not amail (its program is team_cli-",
            std::process::id()
        )),
        "{refused}"
    );
    assert_eq!(code, 0, "{said}");
    assert!(said.starts_with("started: t-"), "{said}");
    assert_eq!(lcode, 0, "{listed}");
    assert!(
        listed.contains("started by the session tester-1"),
        "{listed}"
    );
    // (what a terminal would obey is not printed, whoever wrote it)
    assert!(!listed.contains('\u{1b}'), "{listed:?}");
    assert_eq!(w.jobs()[0]["started_by"], "tester-1");
    // the questions and answers are gone from the mail home
    for d in ["asked", "answers"] {
        assert_eq!(std::fs::read_dir(home.join(d)).unwrap().count(), 0, "{d}");
    }
}
