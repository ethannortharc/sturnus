//! A model asked by hand, as the deck asks it: to see with one's own eyes what a source does on this machine, after
//! its program changed (a new Codex names its switches or its events differently).
//!
//!     cargo run -p sturnus-deck --example ask -- SOURCE [MODEL] [--bare | --search] < prompt
//!
//! SOURCE is `claude`, `codex`, `pi`; `-` for MODEL is the source's own. `--bare`: as a prompt that holds text from
//! outside is asked; `--search`: with the web search and nothing else. This runs the real program on the person's
//! own sign-in: never from a test, and never from a deck run to try things on.
use std::io::Read;

use serde_json::{Map, json};
use sturnus_deck::api::Ask;
use sturnus_deck::models::{World, ask_model};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let named: Vec<&String> = args.iter().filter(|a| !a.starts_with("--")).collect();
    let Some(source) = named.first() else {
        eprintln!("ask SOURCE [MODEL] [--bare | --search] < prompt");
        std::process::exit(2);
    };
    let mut m = Map::new();
    m.insert("source".into(), json!(source));
    if let Some(model) = named.get(1).filter(|m| m.as_str() != "-") {
        m.insert("model".into(), json!(model));
    }
    let search = args.iter().any(|a| a == "--search");
    let how = Ask {
        m: Some(m),
        search,
        bare: search || args.iter().any(|a| a == "--bare"),
        timeout: Some(300.0),
        ..Ask::default()
    };
    let mut prompt = String::new();
    std::io::stdin().read_to_string(&mut prompt).unwrap();
    match ask_model(
        &World::real(),
        &prompt,
        &sturnus_deck::config::defaults(),
        "report",
        &how,
    ) {
        Ok(a) => println!("{a}"),
        Err(e) => {
            eprintln!("failed: {e}");
            std::process::exit(1);
        }
    }
}
