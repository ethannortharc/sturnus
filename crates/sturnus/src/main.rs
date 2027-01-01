//! The program: `sturnus …`, and `amail …` when it is started by that name.

use std::path::Path;
use std::rc::Rc;

use serde_json::Value;
use sturnus_deck::{
    VERSION, access, accounts, begin, bot, builtins, check, files, kept, know, matters, mind,
    models, package, pages, part, phone, plans, plugins, prefs, queue, sessions, spaces, summaries,
    tasks,
};
use sturnus_kernel::{Context, Fiber, Plugin};

/// The built-in plugins of this program: what comes with it and stands beside the deck's parts.
fn builtin_list() -> Vec<builtins::Builtin> {
    vec![
        sturnus_apps::builtin(),
        sturnus_publish::builtin(),
        sturnus_usage::builtin(),
        sturnus_overlap::builtin(),
        sturnus_push::builtin(),
        sturnus_news::builtin(),
        sturnus_companion::builtin(),
        sturnus_machine::builtin(),
        sturnus_tools::builtin(),
        sturnus_todo::builtin(),
    ]
}

/// What amail says beside the mailbox's own, as this program has it (`sturnus_mail::help::set_more`): at a session's
/// start the record's clause and the clauses of the teams and of the built-in plugins that are on, while a deck runs
/// here; in `amail help`, the topics of the teams, the record and the plugins the settings have on (whether a deck runs
/// now or not: help says what there is to use). Only small files of the mail home and the settings are read: no record
/// is opened, no deck waited for.
fn more() -> sturnus_mail::help::More {
    sturnus_mail::help::More {
        intro: know::start::intro,
        rules: prefs::tell::rules,
        triggers: || {
            if sturnus_mail::deck().is_none() {
                return Vec::new();
            }
            let config = sturnus_deck::config::Config::load();
            triggers_of(
                &|b| b.on_in(&config),
                sturnus_deck::config::sessions_start(&config.all()),
            )
        },
        topics: || {
            let config = sturnus_deck::config::Config::load();
            topics_of(&|b| b.on_in(&config))
        },
        all: || {
            let config = sturnus_deck::config::Config::load();
            help_all(&|b| b.on_in(&config))
        },
    }
}

/// The clauses of the start's sentence of triggers beside the mailbox's own, those of the built-in plugins ON says
/// are on: the teams', the sessions' sessions start (unless the person has switched that off: SESSIONS), then each
/// plugin's under its `amail` word.
fn triggers_of(
    on: &dyn Fn(&builtins::Builtin) -> bool,
    sessions: bool,
) -> Vec<(&'static str, &'static str)> {
    let mut out = vec![("teams", matters::team_cli::CLAUSE)];
    if sessions {
        out.push(("sessions", matters::session_cli::CLAUSE));
    }
    out.push(("pass", matters::pass_cli::CLAUSE));
    for b in builtin_list() {
        if let Some(word) = b.word().filter(|_| !b.blurb.is_empty() && on(&b)) {
            out.push((word, b.blurb));
        }
    }
    out
}

/// The topics of `amail help` beside the mailbox's own: the teams, the sessions sessions start, the record, then each
/// built-in plugin ON says is on, named by its `amail` word, its text the plugin's help as it gives it.
fn topics_of(on: &dyn Fn(&builtins::Builtin) -> bool) -> Vec<sturnus_mail::help::Topic> {
    let mut out = vec![
        matters::team_cli::topic(),
        matters::session_cli::topic(),
        matters::pass_cli::topic(),
        know::cli::topic(),
        prefs::tell::topic(),
    ];
    for b in builtin_list() {
        let Some(word) = b.word().filter(|_| on(&b)) else {
            continue;
        };
        let about = if b.blurb.is_empty() {
            let mut name = b.name.1.chars();
            name.next()
                .map(|c| c.to_lowercase().chain(name).collect())
                .unwrap_or_default()
        } else {
            b.blurb.to_string()
        };
        out.push(sturnus_mail::help::Topic {
            name: word,
            about,
            words: &[],
            text: b.help.to_string(),
            command: "",
        });
    }
    out
}

/// What `amail help all` has after the mailbox's own help, as `amail help` printed it before it had topics: the
/// workflows and the teams, the sessions sessions start, the record, the commands of the built-in plugins ON says are
/// on.
fn help_all(on: &dyn Fn(&builtins::Builtin) -> bool) -> String {
    let lines: Vec<&str> = builtin_list()
        .iter()
        .filter(|b| !b.help.is_empty() && on(b))
        .map(|b| b.help)
        .collect();
    let mut out = format!(
        "{}{}{}{}\n{}\n{}\n",
        matters::flows_cli::HELP_MORE,
        matters::team_cli::HELP_MORE,
        matters::session_cli::HELP_MORE,
        matters::pass_cli::HELP_MORE,
        know::cli::HELP_MORE,
        prefs::tell::HELP_MORE
    );
    if !lines.is_empty() {
        out.push_str(&format!(
            "\nFrom sturnus's built-in plugins (each can be switched off in its settings):\n{}\n",
            lines.join("\n")
        ));
    }
    out
}

/// `amail …`: the mailbox's commands, those of the deck's own parts that are files a session may read and write
/// (`amail workflow …`), a team asked of the deck (`amail team …`), one more session asked of the deck (`amail session
/// …`), the questions a session asks of the record and the notes it leaves there (`amail find …`, `amail open …`,
/// `amail learn …`), the person's rules for their agents (`amail rules`), and those the built-in plugins bring (`amail
/// app …`, `amail publish …`).
fn amail(args: Vec<String>) -> i32 {
    sturnus_mail::help::set_more(more());
    sturnus_mail::guard::set_limits(|| {
        sturnus_deck::config::mail_guard(&sturnus_deck::config::config())
    });
    let (as_name, rest) = match args.as_slice() {
        [flag, name, rest @ ..] if flag == "--as" => (Some(name.as_str()), rest),
        rest => (None, rest),
    };
    // (counted where the usage plugin counts; `amail usage` its own)
    if let Some(code) = sturnus_usage::cli::amail(rest) {
        return code;
    }
    if rest.first().map(String::as_str) == Some("app") {
        return sturnus_apps::cli::program(as_name, &rest[1..]);
    }
    if rest.first().map(String::as_str) == Some("publish") {
        return sturnus_publish::cli::program(as_name, &rest[1..]);
    }
    if rest.first().map(String::as_str) == Some("todo") {
        return sturnus_todo::cli::program(as_name, &rest[1..]);
    }
    if rest.first().map(String::as_str) == Some("workflow") {
        return matters::flows_cli::program(&rest[1..]);
    }
    if rest.first().map(String::as_str) == Some("team") {
        return matters::team_cli::program(as_name, &rest[1..]);
    }
    if rest.first().map(String::as_str) == Some("session") {
        return matters::session_cli::program(as_name, &rest[1..]);
    }
    if rest.first().map(String::as_str) == Some("pass") {
        return matters::pass_cli::program(as_name, &rest[1..]);
    }
    if rest.first().map(String::as_str) == Some("rules") {
        return prefs::tell::program(as_name, &rest[1..]);
    }
    if let Some(what @ ("find" | "open" | "learn")) = rest.first().map(String::as_str) {
        return know::cli::program(as_name, what, &rest[1..]);
    }
    sturnus_mail::cli::program(args)
}

fn main() {
    // (whoever started this program may have had the ends of its own programs ignored (SIGCHLD), and a program started
    // from it would be the same: a program this one starts could then not be waited for, and its number would be
    // given up the moment it ended. The system's usual way is put back first)
    // SAFETY: sets how this process is told of its children's ends, before any thread or child is started.
    unsafe {
        libc::signal(libc::SIGCHLD, libc::SIG_DFL);
    }
    let args: Vec<String> = std::env::args().collect();
    let name = args
        .first()
        .and_then(|a| Path::new(a).file_name())
        .and_then(|n| n.to_str())
        .unwrap_or("sturnus");
    if name == "amail" {
        std::process::exit(amail(args[1..].to_vec()));
    }
    let code = match args.get(1).map(String::as_str) {
        Some("serve") => {
            hand_over(&args);
            // (it serves every repository, and opens terminals in them: one it was started from is not in its environment,
            // nor in theirs)
            for name in sturnus_base::run::GIT_NAMES {
                // SAFETY: no thread is started yet.
                unsafe { std::env::remove_var(name) };
            }
            serve()
        }
        // (the deck made and looked at, not run: what a new version is asked before it becomes the current one)
        Some("check") => checked(),
        Some("version") => {
            println!("{VERSION}");
            0
        }
        // (a code for one sign-in on another computer, which then never sees the token)
        Some("token") if args.iter().any(|a| a == "--once") => match access::Access::new() {
            Ok(a) => {
                if let Some(code) = a.once_code() {
                    let minutes = (access::PAIR_LIFE / 60.0) as i64;
                    println!("{}-{}", &code[..4], &code[4..]);
                    eprintln!("(good for {minutes} minutes, once)");
                    0
                } else {
                    eprintln!("{}", access::Access::unwritten());
                    1
                }
            }
            Err(e) => {
                eprintln!("{e}");
                1
            }
        },
        // (the sign-in token, for the person at this terminal; --rotate signs every browser out)
        Some("token") => {
            let rotate = args.iter().any(|a| a == "--rotate");
            match access::access_data(&access::access_path(), rotate) {
                Ok(d) => {
                    if rotate {
                        println!("new token; every browser and paired phone signed out");
                    }
                    println!("{}", d.get("token").and_then(Value::as_str).unwrap_or(""));
                    0
                }
                Err(e) => {
                    eprintln!("{e}");
                    1
                }
            }
        }
        Some("amail") => amail(args[2..].to_vec()),
        // (the small credential layer: a named secret the deck's own code uses, set and taken away by the person at
        // this machine; `sturnus_publish::secrets`)
        Some("secret") => sturnus_publish::secrets::cli(&args[2..]),
        // (the tools of a job, to the agent that does it: started by that agent's command line, not by a person)
        Some("agent-mcp") => sturnus_agents::mcp_main(),
        // (the person's setup command for a repository's new worktrees, then the agent: started in a new session's
        // terminal by the deck, not by a person)
        Some(kept::setup::WORD) => kept::setup::setup_main(&args[2..]),
        // (installing, upgrading, taking out again; the service with them)
        Some("install" | "upgrade" | "uninstall") => sturnus::setup::cli(&args[1..]),
        // (ls, open, pair, addon, review, status; any other word, or none: the help)
        _ => sturnus::commands::cli(&args[1..]),
    };
    std::process::exit(code);
}

/// The deck's parts, in the order they load (`api::PARTS`), as they are on this machine.
fn parts() -> Vec<Rc<dyn Plugin>> {
    // (the terminals: one knowledge of them for the sessions' part and for the sessions that last)
    let own = sessions::Parts::real();
    let terms = own.terms.clone();
    vec![
        plugins::config(),
        models::plugin(),
        plugins::store(),
        plugins::access(),
        plugins::web(),
        accounts::plugin(),
        pages::plugin(),
        sessions::plugin(own),
        summaries::plugin(),
        tasks::plugin(),
        kept::plugin(kept::Parts::real(terms.clone())),
        queue::plugin(),
        spaces::plugin(spaces::Parts::real(terms.clone())),
        matters::plugin(matters::Parts::real()),
        package::plugin(package::Parts::real()),
        files::plugin(files::Parts::real()),
        know::plugin(know::Parts::real()),
        // (the bot: the matters take it late, when it has loaded)
        bot::plugin(bot::Parts::real()),
        mind::plugin(mind::Parts::real(terms)),
        plans::plugin(plans::Parts::real()),
        phone::plugin(phone::Parts::real()),
        // (what comes with the program and stands beside the parts: each a crate of its own, on or off by the
        // person's switch)
        builtins::plugin(builtin_list()),
    ]
}

/// The parts loaded, each given CONFIG (`begin::held()`: to run, once the deck is whole; `part::quietly()`: to be
/// asked, with no listener and no loop), and waited for until every one has started. What went wrong is said, and
/// nothing is given back.
async fn loaded(ctx: &Context, config: Value) -> Option<Vec<Fiber>> {
    let mut fibers = Vec::new();
    for plugin in parts() {
        match ctx.plugin(&plugin, config.clone()) {
            Ok(fiber) => fibers.push(fiber),
            Err(e) => {
                eprintln!("sturnus: {e}");
                return None;
            }
        }
    }
    for fiber in &fibers {
        if let Err(e) = fiber.settled().await {
            eprintln!("sturnus: {} could not start: {e:#}", fiber.name());
            return None;
        }
    }
    Some(fibers)
}

fn runtime() -> Option<tokio::runtime::Runtime> {
    match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => Some(runtime),
        Err(e) => {
            eprintln!("sturnus: {e}");
            None
        }
    }
}

/// `sturnus check`: the deck made, not run, and looked at twice (`sturnus_deck::check`). 0 with its one line when
/// this version can read this machine; 1 with why it cannot.
///
/// It looks into none of the folders macOS asks the person about (`paths::asked`, shut before anything is loaded):
/// what works there is listed from the record and the board, and placed nowhere. An install runs the check as a
/// program at a place macOS has not seen, and a question put on the screen holds the check for as long as nobody
/// answers it.
///
/// And it changes nothing it looks at: the record, the tasks, the cache and the mailbox it works on are copies
/// (`check::aside`).
fn checked() -> i32 {
    sturnus_base::paths::shut(&sturnus_base::paths::asked());
    let _aside = match check::aside() {
        Ok(aside) => aside,
        Err(e) => {
            eprintln!("sturnus: the check could not copy what it looks at: {e:#}");
            return 1;
        }
    };
    let Some(runtime) = runtime() else {
        return 1;
    };
    runtime.block_on(sturnus_kernel::run(|ctx| async move {
        let Some(_parts) = loaded(&ctx, part::quietly()).await else {
            return 1;
        };
        let looked = match ctx.plugin(&check::plugin(), Value::Null) {
            Ok(fiber) => fiber,
            Err(e) => {
                eprintln!("sturnus: {e}");
                return 1;
            }
        };
        match looked.settled().await {
            Ok(()) => 0,
            Err(e) => {
                eprintln!("sturnus: the check failed: {e:#}");
                1
            }
        }
    }))
}

/// What `current` names is the program the person installed, and the service runs that one. On macOS the service's
/// program is a copy that stands above the versions (`setup::service_program`), there so that macOS knows one
/// program at one place, and put there by the install that switches `current`. Where the two are not the same
/// program (an older installer put `current` back and knows nothing of the copy; an install was ended between its
/// steps), the copy becomes what `current` names, as the job that ran `current/sturnus` started it. The same by
/// what they are, byte for byte, and not by the version they say: two builds may say one.
/// Returns where this program is no such copy, or is what `current` names, or has nothing to become.
#[cfg(target_os = "macos")]
fn hand_over(args: &[String]) {
    use std::os::unix::process::CommandExt;
    let Some(other) = std::env::current_exe()
        .ok()
        .and_then(|p| p.canonicalize().ok())
        .and_then(|exe| becomes(&exe))
    else {
        return;
    };
    let e = std::process::Command::new(&other).args(&args[1..]).exec();
    eprintln!(
        "sturnus: {} could not be started ({e}): this copy ({VERSION}) runs in its place",
        other.display()
    );
}

/// What the program at EXE (as it really lies) is to become when it is started as the service: the program
/// `current` names, where EXE is the copy above the versions and that program is another one. None where EXE is no
/// such copy, where `current` names nothing that is there, and where it names this copy or its like.
#[cfg(any(target_os = "macos", test))]
fn becomes(exe: &Path) -> Option<std::path::PathBuf> {
    let here = exe.parent()?;
    if exe.file_name().and_then(|n| n.to_str()) != Some("sturnus")
        || !here.join("versions").is_dir()
    {
        return None;
    }
    // (as it really lies: a link that leads back to this copy is this copy)
    let other = here.join("current").join("sturnus").canonicalize().ok()?;
    (other != exe && other.is_file() && !same(exe, &other)).then_some(other)
}

/// Linux's unit runs `current/sturnus` itself: there is no copy, and nothing to hand over.
#[cfg(not(target_os = "macos"))]
fn hand_over(_args: &[String]) {}

/// Whether two files hold the same bytes. One that cannot be read is the same as nothing.
#[cfg(any(target_os = "macos", test))]
fn same(a: &Path, b: &Path) -> bool {
    use std::io::Read;
    let (Ok(la), Ok(lb)) = (std::fs::metadata(a), std::fs::metadata(b)) else {
        return false;
    };
    let (Ok(fa), Ok(fb)) = (std::fs::File::open(a), std::fs::File::open(b)) else {
        return false;
    };
    if la.len() != lb.len() {
        return false;
    }
    let (mut ra, mut rb) = (
        std::io::BufReader::with_capacity(1 << 16, fa).bytes(),
        std::io::BufReader::with_capacity(1 << 16, fb).bytes(),
    );
    loop {
        match (ra.next(), rb.next()) {
            (None, None) => return true,
            (Some(Ok(x)), Some(Ok(y))) if x == y => {}
            _ => return false,
        }
    }
}

/// The deck, running until it is told to stop (SIGTERM, or Ctrl-C).
fn serve() -> i32 {
    let Some(runtime) = runtime() else {
        return 1;
    };
    sturnus_base::paths::close_to_others();
    // (said where the service's log is read: the mail is then in another place than a session in a sandbox can
    // write to, and somebody on this machine made the usual one)
    let mail_at = sturnus_base::paths::mail_home();
    if sturnus_base::paths::mail_home_taken() {
        eprintln!(
            "sturnus: the mail home {} is not a folder of this user's (another user of this machine made it, or it \
             is a link or a file): it is not used. The mail is in {} instead",
            sturnus_base::paths::usual_mail_home().display(),
            sturnus_base::paths::mail_home().display()
        );
    }
    runtime.block_on(sturnus_kernel::run(|ctx| async move {
        let Some(_parts) = loaded(&ctx, begin::held()).await else {
            return 1;
        };
        // (the deck is whole: the sessions looked at once, then the loops begin and requests are let in, in the
        // order the Python's `serve` has it)
        let first = match ctx.plugin(&begin::first_look(), Value::Null) {
            Ok(fiber) => fiber,
            Err(e) => {
                eprintln!("sturnus: {e}");
                return 1;
            }
        };
        if let Err(e) = first.settled().await {
            eprintln!("sturnus: the first look at the sessions: {e:#}");
            return 1;
        }
        if let Err(e) = ctx.emit(&begin::Begin) {
            eprintln!("sturnus: {e}");
            return 1;
        }
        let mut term =
            match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
                Ok(term) => term,
                Err(e) => {
                    eprintln!("sturnus: {e}");
                    return 1;
                }
            };
        tokio::select! {
            _ = term.recv() => {}
            _ = tokio::signal::ctrl_c() => {}
            to = mail_moved(mail_at) => {
                // (parts of the deck keep the place they were given as they began: it ends as a failure, and
                // whatever keeps the service running starts it anew, in the place every program now comes to)
                eprintln!(
                    "sturnus: the mail home is now {} (the usual place was another user's, or is no longer): \
                     starting anew",
                    to.display()
                );
                return 75;
            }
        }
        0
    }))
}

/// Ends when the mail home is no longer AT (`paths::mail_home`: the usual place has become another user's, or has
/// stopped being it), with where it is now. Looked at every few seconds.
async fn mail_moved(at: std::path::PathBuf) -> std::path::PathBuf {
    loop {
        tokio::time::sleep(std::time::Duration::from_secs(5)).await;
        let now = sturnus_base::paths::mail_home();
        if now != at {
            return now;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;

    /// The settings' list of what the program is made of (`builtins::PROGRAM`) is held to what the deck is really
    /// made of: every part `parts()` loads has its row there, in the order they load, and nothing else has one. (The
    /// parts are made, not loaded: nothing is read or started.)
    #[test]
    fn every_part_the_deck_is_made_of_has_its_row_in_the_settings() {
        let made: Vec<String> = super::parts()
            .iter()
            .map(|p| p.name().to_string())
            .collect();
        let listed: Vec<&str> = super::builtins::PROGRAM.iter().map(|p| p.id).collect();
        assert!(made.iter().all(|n| !n.is_empty()), "{made:?}");
        assert_eq!(
            made, listed,
            "a part of the deck with no row in builtins::PROGRAM, or a row of none"
        );
    }

    /// What a session is told at its start beside the mailbox's own (brief 50): a clause for each part that has one,
    /// at most 160 characters and no sentence, under a name `amail help` takes; each built-in plugin's under the word
    /// it brings to `amail`. Every topic is counted by its name where the usage plugin counts `amail help`, and no
    /// word leads to two topics.
    #[test]
    fn each_clause_is_short_and_each_topic_is_counted_by_its_name() {
        // (those that bring a word to amail; a plugin may bring none, as push does)
        let words: Vec<&str> = super::builtin_list()
            .iter()
            .filter_map(|b| b.word())
            .collect();
        assert_eq!(words, ["app", "publish", "usage", "todo"]);
        let on = |_: &super::builtins::Builtin| true;
        let named = |sessions| -> Vec<_> {
            let ours = super::triggers_of(&on, sessions);
            ours.iter().map(|(n, _)| *n).collect()
        };
        assert_eq!(named(false), ["teams", "pass", "app", "publish", "todo"]);
        assert_eq!(
            named(true),
            ["teams", "sessions", "pass", "app", "publish", "todo"]
        );
        let ours = super::triggers_of(&on, true);
        let topics = super::topics_of(&on);
        for (name, clause) in sturnus_mail::help::TRIGGERS_FIRST
            .iter()
            .chain(&ours)
            .chain(sturnus_mail::help::TRIGGERS_LAST)
        {
            let n = clause.chars().count();
            assert!(n > 0 && n <= 160, "{name}: {n} characters");
            assert!(
                !clause.ends_with(['.', '!', '?']) && !clause.contains(". "),
                "{name}: a clause, not a sentence: {clause}"
            );
            assert!(
                sturnus_mail::help::topic_of(name).is_some()
                    || topics.iter().any(|t| t.name == *name),
                "{name} leads to no topic"
            );
        }
        let counted = sturnus_usage::names::AMAIL
            .iter()
            .find(|(w, _)| *w == "help")
            .map(|(_, s)| *s)
            .unwrap();
        let mut seen = std::collections::HashSet::new();
        for t in sturnus_mail::help::topics().iter().chain(&topics) {
            assert!(counted.contains(&t.name), "{} is not counted", t.name);
            assert!(seen.insert(t.name), "{} twice", t.name);
            for w in t.words {
                assert!(seen.insert(w), "{w} leads to two topics");
            }
            assert!(!t.text.is_empty() && !t.about.is_empty(), "{}", t.name);
            assert!(!t.about.contains('\n'), "{}", t.name);
        }
        assert!(counted.contains(&"all"));
        // (and help all is what help printed before topics: the mailbox's, the teams', the record's, the plugins')
        let all = super::help_all(&on);
        for t in &topics {
            assert!(all.contains(&t.text), "{}", t.name);
        }
    }

    /// The news and the companion begin off: with settings that say nothing of the plugins, those two are off and the
    /// others are on, as they were.
    #[test]
    fn news_and_companion_begin_off_and_every_other_plugin_on() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("config.json");
        std::fs::write(&file, "{}").unwrap();
        let cfg = sturnus_deck::config::Config::load_at(&file);
        let on: Vec<(&str, bool)> = super::builtin_list()
            .iter()
            .map(|b| (b.id, b.on_in(&cfg)))
            .collect();
        assert_eq!(
            on,
            [
                ("apps", true),
                ("publish", true),
                ("usage", true),
                ("overlap", true),
                ("push", true),
                ("news", false),
                ("companion", false),
                ("machine", true),
                ("tools", true),
                ("todo", true)
            ]
        );
    }

    /// `becomes`: the copy above the versions becomes what `current` names when that is another program, be it of
    /// another version or another build that says the same one; it stays what it is when `current` names its like
    /// (so every install leaves it: the service then runs at the one place macOS knows), names the copy itself,
    /// or names nothing; and a program that is no such copy becomes nothing.
    #[test]
    fn the_copy_becomes_what_current_names_only_when_that_is_another_program() {
        let dir = tempfile::tempdir().unwrap();
        let share = dir.path().canonicalize().unwrap();
        let (copy, v) = (share.join("sturnus"), share.join("versions/1.0.0"));
        std::fs::create_dir_all(&v).unwrap();
        std::fs::write(&copy, b"the program, as it was built").unwrap();
        // (nothing named)
        assert_eq!(super::becomes(&copy), None);
        symlink(&v, share.join("current")).unwrap();
        assert_eq!(super::becomes(&copy), None);
        // (its like: the same bytes)
        std::fs::write(v.join("sturnus"), b"the program, as it was built").unwrap();
        assert_eq!(super::becomes(&copy), None);
        // (another build, of the same length and of another; the version it says is not asked)
        std::fs::write(v.join("VERSION"), "1.0.0\n").unwrap();
        for other in [&b"the program, as it was buil7"[..], b"another"] {
            std::fs::write(v.join("sturnus"), other).unwrap();
            assert_eq!(super::becomes(&copy), Some(v.join("sturnus")));
        }
        // (a link back to the copy is the copy: nothing to become, and no ring)
        std::fs::remove_file(v.join("sturnus")).unwrap();
        symlink(&copy, v.join("sturnus")).unwrap();
        assert_eq!(super::becomes(&copy), None);
        // (a folder where the program should be)
        std::fs::remove_file(v.join("sturnus")).unwrap();
        std::fs::create_dir(v.join("sturnus")).unwrap();
        assert_eq!(super::becomes(&copy), None);
        // (a program in its version's folder, as Linux's unit and the link on the PATH run it, is no copy; nor is
        // one of another name above the versions)
        std::fs::remove_dir(v.join("sturnus")).unwrap();
        std::fs::write(v.join("sturnus"), b"another").unwrap();
        assert_eq!(super::becomes(&v.join("sturnus")), None);
        std::fs::write(share.join("amail"), b"the program, as it was built").unwrap();
        assert_eq!(super::becomes(&share.join("amail")), None);
    }
}
