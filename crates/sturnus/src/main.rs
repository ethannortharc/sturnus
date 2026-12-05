//! The program: `sturnus …`, and `amail …` when it is started by that name.

use std::path::Path;
use std::rc::Rc;

use serde_json::Value;
use sturnus_deck::{
    VERSION, access, accounts, begin, bot, check, kept, matters, mind, models, pages, part, phone,
    plans, plugins, queue, sessions, spaces, summaries, tasks,
};
use sturnus_kernel::{Context, Fiber, Plugin};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let name = args
        .first()
        .and_then(|a| Path::new(a).file_name())
        .and_then(|n| n.to_str())
        .unwrap_or("sturnus");
    if name == "amail" {
        std::process::exit(sturnus_mail::cli::program(args[1..].to_vec()));
    }
    let code = match args.get(1).map(String::as_str) {
        Some("serve") => serve(),
        // (the deck made and looked at, not run: what a new version is asked before it becomes the current one)
        Some("check") => checked(),
        Some("version") => {
            println!("{VERSION}");
            0
        }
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
        Some("amail") => sturnus_mail::cli::program(args[2..].to_vec()),
        // (the tools of a job, to the agent that does it: started by that agent's command line, not by a person)
        Some("agent-mcp") => sturnus_agents::mcp_main(),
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
        // (the bot: the matters take it late, when it has loaded)
        bot::plugin(bot::Parts::real()),
        mind::plugin(mind::Parts::real(terms)),
        plans::plugin(plans::Parts::real()),
        phone::plugin(phone::Parts::real()),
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
fn checked() -> i32 {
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

/// The deck, running until it is told to stop (SIGTERM, or Ctrl-C).
fn serve() -> i32 {
    let Some(runtime) = runtime() else {
        return 1;
    };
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
        }
        0
    }))
}
