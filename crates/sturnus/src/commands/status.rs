//! How the deck stands, and a pairing code for the phone: `main`'s `status` and `pair` (9296, 9319). How the service
//! stands (`service('state')`) is installing's (`crate::setup::service_state`).

use std::io::Write;

use sturnus_base::py;
use sturnus_deck::VERSION;
use sturnus_deck::access::{Access, PAIR_LIFE};
use sturnus_deck::sessions::world::Here;
use sturnus_deck::tailnet::{pair_link, tailnet_urls};
use sturnus_deck::util::tilde;

use super::{World, failed, say};

/// `sturnus status`: the version and where the program is, the service, the address, the tailnet's addresses, and a
/// word on a Codex service that reports to another mailbox.
pub fn status(w: &World, out: &mut dyn Write) -> i32 {
    let cfg = w.config();
    let reach = tailnet_urls(&cfg, w.tailnet.as_ref());
    let mut text = format!(
        "sturnus {VERSION} ({})\nservice: {}",
        w.app.display(),
        (w.service)()
    );
    if w.mac {
        text += &format!(" (log: {})", w.log.display());
    }
    text += &format!(
        "\nhttp://{}:{}",
        py::py_str(py::get(&cfg, "host")),
        py::py_str(py::get(&cfg, "port"))
    );
    if !reach.is_empty() {
        text += &format!("\ntailnet: {reach}");
    }
    say(out, &text);
    let stray = Here::new(w.terms.clone()).codex_elsewhere(&w.terms.procs());
    if !stray.is_empty() {
        say(
            out,
            &format!(
                "codex: its background service reports to another mailbox ({}), not this one ({}): Codex sessions do not show \
                 their state here. Put right by running, in a plain terminal: codex app-server daemon restart (interrupts Codex sessions at work)",
                tilde(&stray),
                tilde(&w.mail.to_string_lossy())
            ),
        );
    }
    0
}

/// `sturnus pair`: a pairing code for the phone app, for a machine reached only by ssh (also in Settings → Access).
pub fn pair(w: &World, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let cfg = w.config();
    let code = match Access::open(&w.access) {
        Ok(access) => match access.pair_code() {
            Some(code) => code,
            None => return failed(err, &anyhow::anyhow!(Access::unwritten())),
        },
        Err(e) => return failed(err, &e),
    };
    let (url, _) = pair_link(&cfg, w.tailnet.as_ref(), &code);
    let url = if url.is_empty() {
        "(this machine is not on Tailscale: a phone cannot reach it)"
    } else {
        url.as_str()
    };
    say(
        out,
        &format!(
            "In the Sturnus app: + → type it in\naddress: {url}\ncode:    {}-{}   (good for {} minutes, once)",
            &code[..4],
            &code[4..],
            (PAIR_LIFE / 60.0).floor() as i64
        ),
    );
    0
}
