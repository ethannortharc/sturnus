//! What the command line's tests give it in place of this machine: a world in a temporary folder whose terminals,
//! programs, model, tasks and tailnet are recorders that answer as a plan says (the same plan the Python's side,
//! `commands_side.py`, is given).

#![allow(dead_code)]

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use serde_json::{Map, Value, json};
use sturnus::commands::World;
use sturnus_base::run::{Env, Ran, Run};
use sturnus_deck::api::{Ask, Model};
use sturnus_deck::kept::Launched;
use sturnus_deck::summaries::TaskStore;
use sturnus_deck::tailnet::Tailnet;
use sturnus_mail::tasks::Closed;
use sturnus_terms::{Loc, Procs, Terms};

pub fn lk<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn here() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// The folder the program's own files are in, for a build in this tree (`app_dir()`: its top, where the page is).
pub fn app() -> PathBuf {
    here().join("../..").canonicalize().unwrap()
}

/// The folder of the Python program (its `sturnus`): `reference/` in this tree.
pub fn reference() -> PathBuf {
    app().join("reference")
}

/// A home of a side's own: the folders the environment names, made.
pub fn home(root: &Path) {
    for d in ["home", "conf", "state", "mail", "reg", "zj", "tm"] {
        std::fs::create_dir_all(root.join(d)).unwrap();
    }
}

/// What the world was asked, in order.
#[derive(Clone, Default)]
pub struct Recorded {
    pub ran: Arc<Mutex<Vec<Vec<String>>>>,
    pub entered: Arc<Mutex<Vec<Value>>>,
    pub launched: Arc<Mutex<Vec<Value>>>,
    pub slept: Arc<Mutex<Vec<f64>>>,
    pub asked: Arc<Mutex<Vec<Value>>>,
    pub table: Arc<Table>,
}

impl Recorded {
    /// As the Python's side writes what it was asked (`marks`: how often the terminal was looked for).
    pub fn json(&self) -> Value {
        json!({
            "ran": *lk(&self.ran), "entered": *lk(&self.entered), "launched": *lk(&self.launched),
            "marks": self.table.marks(), "slept": *lk(&self.slept), "asked": *lk(&self.asked),
        })
    }
}

/// A process of the table: what `procs()` and `env_of` read.
#[derive(Clone, Default)]
pub struct P {
    pub pid: i64,
    pub comm: String,
    pub args: Vec<String>,
    pub start: f64,
    pub env: HashMap<String, String>,
}

/// The processes of this machine, as the plan has them; and the process a launched terminal runs, which shows up at
/// the plan's look for it (`marked`): from the time the launch is recorded, every look through the processes is one
/// of `marked`'s.
#[derive(Default)]
pub struct Table {
    pub procs: Vec<P>,
    /// (the look that finds it, where it is, the mark it carries)
    pub found: Option<(usize, Loc, String)>,
    /// (looks since the launch; none before it)
    pub looks: Mutex<Option<usize>>,
}

const STARTED: i64 = 424242;

impl Table {
    pub fn arm(&self) {
        *lk(&self.looks) = Some(0);
    }

    pub fn marks(&self) -> usize {
        lk(&self.looks).unwrap_or(0)
    }

    fn shown(&self) -> bool {
        let looks = *lk(&self.looks);
        matches!((looks, &self.found), (Some(n), Some((after, _, _))) if n >= *after)
    }

    fn find(&self, pid: i64) -> Option<P> {
        if pid == STARTED && self.shown() {
            let (_, loc, mark) = self.found.clone().unwrap();
            let env = [
                ("STURNUS_NEW".to_string(), mark),
                ("ZELLIJ_PANE_ID".to_string(), loc.pane.clone()),
                ("ZELLIJ_SESSION_NAME".to_string(), loc.session.clone()),
            ];
            return Some(P {
                pid,
                comm: "agent-x".into(),
                start: 1.0,
                env: env.into_iter().collect(),
                ..P::default()
            });
        }
        self.procs.iter().find(|p| p.pid == pid).cloned()
    }
}

impl Procs for Table {
    fn pids(&self) -> Vec<i64> {
        if let Some(n) = lk(&self.looks).as_mut() {
            *n += 1;
        }
        let mut out: Vec<i64> = self.procs.iter().map(|p| p.pid).collect();
        if self.shown() {
            out.push(STARTED);
        }
        out
    }
    fn proc(&self, pid: i64) -> Option<(String, i64, f64)> {
        self.find(pid).map(|p| (p.comm, 1, p.start))
    }
    fn proc_args(&self, pid: i64) -> Option<Vec<String>> {
        self.find(pid).map(|p| p.args)
    }
    fn proc_env(&self, pid: i64) -> HashMap<String, String> {
        self.find(pid).map(|p| p.env).unwrap_or_default()
    }
    fn proc_cwd(&self, _pid: i64) -> Option<String> {
        None
    }
    fn proc_exe(&self, _pid: i64) -> String {
        String::new()
    }
    fn proc_nfiles(&self, _pid: i64) -> Option<i64> {
        None
    }
    fn proc_nofile(&self, _pid: i64) -> Option<i64> {
        None
    }
    fn ancestors(&self, _pid: Option<i64>) -> Vec<(i64, String)> {
        Vec::new()
    }
    fn mac(&self) -> bool {
        cfg!(target_os = "macos")
    }
}

/// The model: answers from the plan's table by the span its prompt names (`（…）`), 'plan' for a look's plan, 'found'
/// for a search; what it was asked kept as the Python's side keeps it.
pub struct TestModel {
    pub conf: PathBuf,
    pub plan: Value,
    pub asked: Arc<Mutex<Vec<Value>>>,
    pub count: Mutex<HashMap<String, usize>>,
}

impl Model for TestModel {
    fn ask(&self, prompt: &str, role: &str, how: &Ask) -> anyhow::Result<String> {
        lk(&self.asked).push(json!([
            role,
            how.timeout.map(|t| t as i64),
            how.search,
            prompt
        ]));
        let head = self.plan["plan_head"].as_str().unwrap_or("\0");
        let k = if how.search {
            "found".to_string()
        } else if prompt.starts_with(head) {
            "plan".to_string()
        } else if let Some((_, rest)) = prompt.split_once('（') {
            rest.split('）').next().unwrap_or("").to_string()
        } else {
            String::new()
        };
        let n = {
            let mut count = lk(&self.count);
            let n = count.entry(k.clone()).or_insert(0);
            *n += 1;
            *n
        };
        let got = self.plan["answers"].get(&k).and_then(Value::as_array);
        let x = got.map(|g| &g[n.min(g.len()) - 1]).filter(|x| !x.is_null());
        let Some(x) = x else {
            return Ok(sturnus_base::py::dumps(&self.plan["default"], false).replace("@label", &k));
        };
        if let Some(e) = x.get("raise") {
            return Err(sturnus_base::py::raise(
                "RuntimeError",
                e.as_str().unwrap_or(""),
            ));
        }
        if let Some(t) = x.get("text") {
            return Ok(t.as_str().unwrap_or("").to_string());
        }
        Ok(sturnus_base::py::dumps(&x["json"], false))
    }

    fn can_search(&self, role: &str) -> bool {
        sturnus_deck::models::can_search(&sturnus_deck::config::config_at(&self.conf), role)
    }
}

/// amail's tasks: the plan's, whatever is asked (as the Python's side answers `A.tasks_query`).
pub struct TestTasks(pub Vec<Map<String, Value>>);

impl TaskStore for TestTasks {
    fn query(
        &self,
        _closed: Closed,
        _archived: Option<bool>,
        _limit: i64,
    ) -> anyhow::Result<Vec<Map<String, Value>>> {
        Ok(self.0.clone())
    }
    fn gone(&self, _scope: &str) -> anyhow::Result<Vec<String>> {
        Ok(Vec::new())
    }
    fn task_do(&self, _op: Value) -> anyhow::Result<()> {
        Ok(())
    }
}

/// The tailnet as the plan says it (`tailnet_self`, the addresses).
pub struct TestTailnet {
    pub name: Option<String>,
    pub owner: Option<String>,
    pub ips: Vec<String>,
}

impl Tailnet for TestTailnet {
    fn this(&self) -> (Option<String>, Option<String>) {
        (self.name.clone(), self.owner.clone())
    }
    fn ips(&self) -> Vec<String> {
        self.ips.clone()
    }
    fn login(&self, _ip: &str) -> Option<(Option<String>, Option<String>)> {
        None
    }
}

/// A command line as the Python built it, from the one the Rust builds: `tmux -u` (fixed in 0.45.2: a deck with no
/// locale read `_` where tmux wrote a tab, and found no pane of any tmux session) is taken out before a call is
/// recorded and answered, so that the plans written to the Python's command lines, and the comparison with the
/// Python, go on as they were. The flag itself is tried on a real tmux in `crates/terms/tests/sessions.rs`.
pub fn as_the_python_ran_it(argv: &[String]) -> Vec<String> {
    let mut a = argv.to_vec();
    if a.len() > 1 && a[0] == "tmux" && a[1] == "-u" {
        a.remove(1);
    }
    a
}

/// What a program is answered: the panes of a tmux server the plan has (none: no server), what the plan says the
/// program said, else a failure.
pub fn answer(plan: &Value, argv: &[String]) -> Ran {
    if argv.len() > 3 && argv[0] == "tmux" && argv[1] == "-S" && argv[3] == "list-panes" {
        return match plan["panes"].get(&argv[2]).and_then(Value::as_str) {
            Some(p) => Ran::new(0, p, ""),
            None => Ran::new(1, "", "no server"),
        };
    }
    if let Some(s) = plan["said"].get(&argv[0]).and_then(Value::as_array) {
        return Ran::new(
            s[0].as_i64().unwrap_or(0) as i32,
            s[1].as_str().unwrap_or(""),
            s[2].as_str().unwrap_or(""),
        );
    }
    Ran::new(1, "", "")
}

/// The world of a side whose folders are under ROOT, its recorders answering as PLAN says.
pub fn world(root: &Path, plan: &Value) -> (World, Recorded) {
    let mut rec = Recorded::default();
    let found = plan["marked"].as_object().map(|m| {
        (
            m["after"].as_u64().unwrap() as usize,
            Loc::from_value(&m["loc"]).unwrap(),
            plan["launch"]["marker"].as_str().unwrap_or("").to_string(),
        )
    });
    let procs = plan["procs"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|p| P {
            pid: p["pid"].as_i64().unwrap(),
            comm: p["comm"].as_str().unwrap().into(),
            args: serde_json::from_value(p["args"].clone()).unwrap(),
            start: p["start"].as_f64().unwrap(),
            env: serde_json::from_value(p["env"].clone()).unwrap_or_default(),
        })
        .collect();
    let table = Arc::new(Table {
        procs,
        found,
        looks: Mutex::new(None),
    });
    rec.table = table.clone();
    let (ran, p) = (rec.ran.clone(), plan.clone());
    let runner = move |argv: &[String], _timeout: u64, _env: Option<&Env>| {
        let argv = &as_the_python_ran_it(argv)[..];
        lk(&ran).push(argv.to_vec());
        answer(&p, argv)
    };
    let terms = Arc::new(
        sturnus_terms::setup(
            Arc::new(|| json!({})),
            root.join("cache"),
            root.join("none.wasm"),
            "0.0.0",
        )
        .with_procs(table.clone())
        .with_run(Arc::new(runner)),
    );
    let (ran, p) = (rec.ran.clone(), plan.clone());
    let run = Arc::new(move |r: &Run| {
        lk(&ran).push(r.argv().to_vec());
        answer(&p, r.argv())
    });
    let (entered, p) = (rec.entered.clone(), plan.clone());
    let enter = Arc::new(move |_: &Terms, loc: &Loc| {
        lk(&entered).push(loc.to_value());
        let e = p.get("enter").cloned().unwrap_or(json!([true, ""]));
        Ok((
            e[0].as_bool().unwrap(),
            e[1].as_str().unwrap_or("").to_string(),
        ))
    });
    let (launched, p, t) = (rec.launched.clone(), plan.clone(), table.clone());
    let launch = Arc::new(
        move |_: &Terms, _: &sturnus_store::Book, cfg: &Value, kid: &str, prefer: &str| {
            lk(&launched).push(json!([
                kid,
                prefer,
                cfg.get("work_lang").cloned().unwrap_or(Value::Null)
            ]));
            t.arm();
            let got = &p["launch"];
            if got["ok"].as_bool() != Some(true) {
                return Ok(Err(got["why"].as_str().unwrap_or("").to_string()));
            }
            Ok(Ok(Launched {
                msg: got["msg"].as_str().unwrap().into(),
                marker: got["marker"].as_str().unwrap().into(),
                loc: Loc::from_value(&got["loc"]),
                group: String::new(),
                kind: String::new(),
                cwd: String::new(),
                tab: String::new(),
                kept: kid.into(),
            }))
        },
    );
    let ts = &plan["tailnet"];
    let tailnet = Arc::new(TestTailnet {
        name: ts["name"].as_str().map(String::from),
        owner: ts["owner"].as_str().map(String::from),
        ips: serde_json::from_value(ts["ips"].clone()).unwrap_or_default(),
    });
    let mac = plan["mac"].as_bool().unwrap_or(cfg!(target_os = "macos"));
    let service_run = run.clone();
    let model = Arc::new(TestModel {
        conf: root.join("conf/config.json"),
        plan: plan.clone(),
        asked: rec.asked.clone(),
        count: Mutex::new(HashMap::new()),
    });
    let tasks: Vec<Map<String, Value>> =
        serde_json::from_value(plan["tasks"].clone()).unwrap_or_default();
    let slept = rec.slept.clone();
    let w = World {
        conf: root.join("conf/config.json"),
        record: root.join("state/sessions.db"),
        cache: root.join("cache"),
        access: root.join("conf/access.json"),
        share: root.join("home/.local/share/sturnus"),
        mail: root.join("mail"),
        app: app(),
        log: root.join("home/Library/Logs/sturnus.log"),
        mac,
        terms,
        enter,
        launch,
        run,
        service: Arc::new(move || sturnus::commands::service_state_by(&*service_run, mac)),
        model,
        tasks: Arc::new(TestTasks(tasks)),
        tailnet,
        sleep: Arc::new(move |s| lk(&slept).push(s)),
    };
    (w, rec)
}
