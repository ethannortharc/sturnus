//! The commands of the Python's `main` (`sturnus` 9284) that read, show or do one small thing: help, `ls`, `open`,
//! `pair`, `addon`, `review`, `status`. Each prints what the Python prints and gives back what it exits with.
//! (`sturnus`: `__doc__` 2, `cell` 9147, `LS_FILE` 9163, `ls_rows` 9166, `ls_text` 9186, `pick_session` 9200,
//! `open_session` 9216, `review_cmd` 9244, and `main`'s branches for these.)
//!
//! Each command is a function that takes its world (`World`): the files it reads and writes, the terminals, how a
//! program is run, the model, the tailnet. `World::real()` is this machine's, and only `main` gives it; a test gives
//! one of its own, so that nothing a test does moves a terminal, launches an agent, opens a browser, asks a model or
//! asks Tailscale. What a command prints goes to the two writers it is given (the Python's `print` and
//! `print(..., file=sys.stderr)`); where the Python ends with `sys.exit(words)`, the words go to the second and the
//! command gives back 1, as the interpreter does.

mod ls;
mod review;
mod status;
mod wide;

use std::collections::HashSet;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;

use serde_json::Value;
use sturnus_base::run::{Ran, Run};
use sturnus_base::{Lang, paths, with_lang};
use sturnus_deck::api::Model;
use sturnus_deck::config::{Config, config_at, save_config_at};
use sturnus_deck::kept::{How, Launched, launch_session};
use sturnus_deck::models::{self, Models};
use sturnus_deck::summaries::{AmailTasks, TaskStore};
use sturnus_deck::tailnet::{self, NoTailnet, Tailnet, Tailscale};
use sturnus_store::Book;
use sturnus_terms::{Loc, Terms};

pub use crate::setup::{service_state, service_state_by};
pub use ls::{LS_FILE, LsRow, cell, ls_rows, ls_text, open_deck, open_session, pick_session};
pub use review::review_cmd;
pub use status::{pair, status};

/// What `sturnus help` prints (and any word that is no command, or none): the Python's `__doc__`, taken from it by
/// `tables.py`.
pub const HELP: &str = include_str!("help.txt");

/// Take this terminal to a pane (`T.enter`): (ok, words), or an error when the program it would become could not be
/// started. On this machine it may fork and become the multiplexer's client (and never return), and it reads this
/// process's own environment (TMUX, ZELLIJ_SESSION_NAME): so it is part of the world, and a test gives a recorder.
pub type EnterFn = dyn Fn(&Terms, &Loc) -> anyhow::Result<(bool, String)> + Send + Sync;

/// A terminal for a stopped session, its agent in it (`launch_session(book, cfg, kid, prefer=PREFER)`): the terminals,
/// the record, the settings, the session's id, the group it last ran in.
pub type LaunchFn = dyn Fn(&Terms, &Book, &Value, &str, &str) -> anyhow::Result<Result<Launched, String>>
    + Send
    + Sync;

/// A program run to its end (`run()`): the browser opened, the service asked how it stands.
pub type RunFn = dyn Fn(&Run) -> Ran + Send + Sync;

/// What the command line works on.
pub struct World {
    /// The settings file (`CONF`), read where the Python calls `config()`.
    pub conf: PathBuf,
    /// The sessions' record (`K.Book()`'s file).
    pub record: PathBuf,
    /// The cache folder (`CACHE`): the list `ls` printed last is kept there.
    pub cache: PathBuf,
    /// The access file (`ACCESS`): the pairing code is kept there.
    pub access: PathBuf,
    /// What Sturnus keeps of its own (`SHARE`): the add-ons live under it unless `STURNUS_ADDONS` names a folder.
    pub share: PathBuf,
    /// amail's mailbox (`A.HOME`): the add-ons' events, and the mailbox `status` names as this deck's.
    pub mail: PathBuf,
    /// Where the program is (`APP`).
    pub app: PathBuf,
    /// The service's log (`LOG`), named by `status` on macOS.
    pub log: PathBuf,
    /// `MAC`: a Mac (launchd, `open`) or not (systemd, `xdg-open`).
    pub mac: bool,
    /// The terminals.
    pub terms: Arc<Terms>,
    pub enter: Arc<EnterFn>,
    pub launch: Arc<LaunchFn>,
    pub run: Arc<RunFn>,
    /// How the service stands (`service('state')`), the line `status` prints.
    pub service: Arc<dyn Fn() -> String + Send + Sync>,
    /// The model the reports are written by.
    pub model: Arc<dyn Model>,
    /// amail's tasks (`tasks_between`).
    pub tasks: Arc<dyn TaskStore>,
    pub tailnet: Arc<dyn Tailnet>,
    /// `time.sleep`: `open` waits for a terminal it opened to show up.
    pub sleep: Arc<dyn Fn(f64) + Send + Sync>,
}

impl World {
    /// This machine's. (The tailnet is asked only where the settings let it in: the Python asks `tailscale` and then
    /// throws the answer away when they do not.)
    pub fn real() -> World {
        let conf = paths::conf();
        let cfg = config_at(&conf);
        let mac = cfg!(target_os = "macos");
        let tailnet: Arc<dyn Tailnet> = if tailnet::wanted(&cfg) {
            Arc::new(Tailscale::default())
        } else {
            Arc::new(NoTailnet)
        };
        World {
            record: paths::sessions_db(),
            cache: paths::cache(),
            access: sturnus_deck::access::access_path(),
            share: paths::user(".local/share/sturnus"),
            mail: sturnus_mail::home(),
            app: sturnus_deck::app_dir(),
            log: paths::user("Library/Logs/sturnus.log"),
            mac,
            terms: sturnus_deck::sessions::Parts::real().terms,
            enter: Arc::new(|t: &Terms, loc: &Loc| t.enter(loc)),
            launch: Arc::new(
                |t: &Terms, book: &Book, cfg: &Value, kid: &str, prefer: &str| {
                    launch_session(
                        t,
                        book,
                        cfg,
                        kid,
                        "",
                        "",
                        prefer,
                        &HashSet::new(),
                        "",
                        &How::default(),
                    )
                },
            ),
            run: Arc::new(|r: &Run| r.go()),
            service: Arc::new(service_state),
            model: Arc::new(Models {
                cfg: Arc::new(Config::load_at(&conf)),
                world: models::World::real(),
            }),
            tasks: Arc::new(AmailTasks),
            tailnet,
            sleep: Arc::new(|s| std::thread::sleep(std::time::Duration::from_secs_f64(s.max(0.0)))),
            conf,
        }
    }

    /// The settings as they are now (`config()`).
    pub fn config(&self) -> Value {
        config_at(&self.conf)
    }

    /// The record (`K.Book()`).
    pub fn book(&self) -> anyhow::Result<Book> {
        Book::new(Some(&self.record))
    }
}

/// The command line's language: the working language of the settings (`'en' if config().get('work_lang') == 'en'
/// else 'zh'`).
pub fn lang_of(cfg: &Value) -> Lang {
    if cfg.get("work_lang").and_then(Value::as_str) == Some("en") {
        Lang::En
    } else {
        Lang::Zh
    }
}

/// `print(text)`. (What cannot be written, a closed pipe, is let go: there is no one to tell.)
pub(crate) fn say(out: &mut dyn Write, text: &str) {
    let _ = writeln!(out, "{text}");
    let _ = out.flush();
}

/// What the Python would end with a traceback, said in a line; the exit code it would have.
pub(crate) fn failed(err: &mut dyn Write, e: &anyhow::Error) -> i32 {
    say(err, &format!("sturnus: {e:#}"));
    1
}

/// `print(__doc__)`: any word that is no command, or none.
pub fn help(out: &mut dyn Write) -> i32 {
    say(out, HELP);
    0
}

/// `sturnus addon [add DIR | remove ID | on ID | off ID]`: `AD.command(argv[1:], lang=lang_now)` in the working
/// language, the add-ons given the deck's things as the deck gives them (`AD.setup(A, tx, config, save_config,
/// SHARE)`).
pub fn addon(w: &World, argv: &[String], out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let lang = lang_of(&w.config());
    let (read, write) = (w.conf.clone(), w.conf.clone());
    let ad = sturnus_addons::setup(
        w.mail.clone(),
        Arc::new(move |zh: &str, en: &str| if lang == Lang::En { en } else { zh }.to_string()),
        Arc::new(move || config_at(&read)),
        Arc::new(move |patch| save_config_at(&write, &patch).map_err(anyhow::Error::from)),
        &w.share,
    );
    with_lang(Some(lang), || {
        match sturnus_addons::command(
            &ad,
            argv,
            &mut |s: &str| say(out, s),
            Some(Arc::new(move || lang)),
        ) {
            Ok(code) => code,
            Err(e) => failed(err, &e),
        }
    })
}

/// `main`'s word for each command, as a person types it: what it prints, and what it exits with. ARGV is what follows
/// the program's name.
pub fn main(w: &World, argv: &[String], out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let c = argv.first().map_or("help", String::as_str);
    let rest = argv.get(1..).unwrap_or_default();
    match c {
        "status" => status(w, out),
        "ls" => ls::ls(w, rest.iter().any(|a| a == "--all"), out, err),
        "open" if !rest.is_empty() => ls::open(w, &rest.join(" "), out, err),
        "open" => open_deck(w, out),
        "pair" => pair(w, out, err),
        "addon" => addon(w, rest, out, err),
        "review" => review_cmd(w, rest, out, err),
        _ => help(out),
    }
}

/// `main` for these commands, on this machine: its world, the program's own output and errors.
pub fn cli(argv: &[String]) -> i32 {
    main(
        &World::real(),
        argv,
        &mut std::io::stdout(),
        &mut std::io::stderr(),
    )
}
