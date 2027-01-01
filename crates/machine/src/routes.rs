//! What the plugin answers (`GET /api/machine`: the machine as it stands; `?who=1` with who uses it, `?line=1` with the
//! lines over the last day), and the part as a built-in plugin.

use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use serde_json::Value;
use sturnus_base::procs;
use sturnus_deck::api::{self, Late};
use sturnus_deck::part;
use sturnus_deck::web::{Answer, Web};
use sturnus_kernel::{Inject, Plugin, plugin_fn};

use super::{Clock, MACHINE, Machine, Sessions};

/// Where the part's route stands among the routes (after the companion's, 221).
const ORDER: u32 = 222;

/// What the part is made with beside what the kernel gives it: the deck's clock, the folder whose disk is shown, and
/// the machine (None: this one, with the deck's sessions).
#[derive(Clone)]
pub struct Parts {
    pub clock: Clock,
    pub home: PathBuf,
    pub machine: Option<Machine>,
}

impl Parts {
    /// On this machine.
    pub fn real() -> Parts {
        Parts {
            clock: Arc::new(sturnus_base::now),
            home: sturnus_base::paths::home(),
            machine: None,
        }
    }
}

/// The plugin as the deck's built-in plugins are described (`sturnus_deck::builtins`).
pub fn builtin() -> sturnus_deck::builtins::Builtin {
    sturnus_deck::builtins::Builtin {
        id: MACHINE,
        name: ("本机统计", "This machine"),
        about: (
            "「统计」和「总览」里的「这台机器」：内存、处理器、磁盘现在怎么样、过去一天怎么变，哪条会话、哪个程序占得多；桌面\
             左下角的表也由它画。平时每 30 秒读一次总数，只有看着「谁占得多」时才去数进程；不扫文件夹，不往磁盘写东西。",
            "“This machine”, in Figures and in Overview: how memory, the processor and the disk stand and went over the \
             last day, and which session or program uses the most; the watch on the desk shows the same. A total is \
             read every 30 seconds, the processes only while who uses the machine is looked at; no folder is scanned, \
             nothing is written to disk.",
        ),
        routes: &[("GET", "/api/machine")],
        actions: &[],
        views: &[],
        dos: &[],
        files: &[
            ("machine.css", include_str!("../web/machine.css")),
            ("machine.js", include_str!("../web/machine.js")),
        ],
        blurb: "",
        help: "",
        usual_on: true,
        plugin: Box::new(|| plugin(Parts::real())),
        off: None,
    }
}

/// Whether a process called NAME can be an agent's of KIND: it has the agent's name; or a version's, as Claude Code's
/// program lies in a file named by it; or it is a JavaScript runtime at work on a program from the agent's folder
/// (installed by npm), which LINE, its command line, tells.
pub fn runs(kind: &str, name: &str, line: impl FnOnce() -> Option<Vec<String>>) -> bool {
    let version = |n: &str| n.contains('.') && n.chars().all(|c| c.is_ascii_digit() || c == '.');
    let folder = |part: &str| {
        part.strip_prefix(kind)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('-'))
    };
    procs::starts_things(name)
        || (kind == "claude" && version(name))
        || (matches!(name, "node" | "bun")
            && line().is_some_and(|l| l.iter().take(3).any(|a| a.split('/').any(folder))))
}

/// The processes a row of the deck's sessions says are its own: its window's, and the one its agent runs in. None of one
/// that is over, nor of a sub-agent, which runs in its session's. A row can be left with a number that is another
/// process's by now (its agent killed without a word, the machine started anew): RUNS says whether the process with a
/// number is one of the row's kind of agent (`runs`).
pub fn own(row: &api::Obj, runs: &dyn Fn(&str, i64) -> bool) -> Vec<(String, i64)> {
    let word = |k: &str| row.get(k).and_then(Value::as_str).unwrap_or("");
    let sub = row
        .get("sub")
        .is_some_and(|s| !matches!(s, Value::Null | Value::Bool(false)) && s.as_str() != Some(""));
    if word("id").is_empty() || matches!(word("state"), "gone" | "ended") || sub {
        return Vec::new();
    }
    let mut pids: Vec<i64> = ["window_pid", "pid"]
        .iter()
        .filter_map(|k| row.get(*k).and_then(Value::as_i64))
        .filter(|p| *p > 1)
        .collect();
    pids.dedup();
    if matches!(word("kind"), "claude" | "codex") {
        pids.retain(|p| runs(word("kind"), *p));
    }
    pids.into_iter()
        .map(|p| (word("id").to_string(), p))
        .collect()
}

/// The part, with its route and its loop. The sessions' part is taken late.
pub fn plugin(parts: Parts) -> Rc<dyn Plugin> {
    plugin_fn(MACHINE, Inject::new([api::WEB]), move |ctx, _| {
        let web = ctx.get::<Web>(api::WEB)?;
        let machine = match &parts.machine {
            Some(m) => m.clone(),
            None => {
                let late: Arc<Late<dyn api::Sessions>> = Late::new();
                api::late(ctx, api::SESSIONS, &late)?;
                let sessions: Sessions = Arc::new(move || {
                    let Some(s) = late.get() else {
                        return Vec::new();
                    };
                    let runs = |kind: &str, pid| {
                        procs::proc(pid)
                            .is_some_and(|(name, ..)| runs(kind, &name, || procs::proc_args(pid)))
                    };
                    s.everyone().iter().flat_map(|r| own(r, &runs)).collect()
                });
                Machine::real(parts.home.clone(), parts.clock.clone(), sessions)
            }
        };
        let m = machine.clone();
        part::route_exact(
            ctx,
            &web,
            ORDER,
            "GET",
            "/api/machine",
            Arc::new(move |a| {
                let on = |k: &str| a.req.query(k).as_deref() == Some("1");
                Answer::json(a.req, &m.view(on("who"), on("line")), 200)
            }),
        )?;
        part::looping(ctx, MACHINE, move || machine.pass())?;
        Ok(())
    })
}
