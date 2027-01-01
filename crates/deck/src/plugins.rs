//! The deck's parts as plugins of the kernel: each provides one service and says which it needs.
//!
//! Services by name: `config` (`Config`), `access` (`Access`), `web` (`Web`). The others come as they are ported
//! (see `docs/design/porting.md`, "The deck as plugins").

use std::net::SocketAddr;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};
use sturnus_base::py;
use sturnus_kernel::{Context, Inject, LocalBoxFuture, Plugin, plugin_fn};

use sturnus_store::Book;

use crate::access::Access;
use crate::api;
use crate::config::Config;
use crate::tailnet::Tailnet;
use crate::web::{Web, listen};

/// The settings.
pub fn config() -> Rc<dyn Plugin> {
    plugin_fn("config", Inject::default(), |ctx, _| {
        let cfg = Arc::new(Config::load());
        if cfg.get("work_lang") == json!("en") {
            sturnus_base::lang::set_work_lang(sturnus_base::Lang::En);
        }
        ctx.provide("config", cfg)?;
        Ok(())
    })
}

/// Who may come in.
pub fn access() -> Rc<dyn Plugin> {
    plugin_fn("access", Inject::new(["config"]), |ctx, _| {
        ctx.provide("access", Arc::new(Access::new()?))?;
        Ok(())
    })
}

/// The record of the sessions that last. One that cannot be read as a database is set aside under another name (it is
/// not deleted) and a new one begun: the deck, and the phone's view with it, still come up. A record another process
/// holds for a moment is waited for (REST between the tries: two seconds). (`open_book`, 1070.)
pub fn open_book(path: &Path, rest: Duration) -> anyhow::Result<Book> {
    for i in 0..4 {
        let e = match Book::new(Some(path)) {
            Ok(book) => return Ok(book),
            Err(e) => e,
        };
        match sturnus_store::py::name_of(&e).as_str() {
            "OperationalError" => {
                if i == 3 || !py::str_of(&e).contains("locked") {
                    return Err(e);
                }
                std::thread::sleep(rest);
            }
            // (`except sqlite3.DatabaseError`: any other error of SQLite)
            "DatabaseError" | "IntegrityError" => {
                let t = py::localtime(sturnus_base::now());
                let stamp = format!(
                    "{:04}{:02}{:02}-{:02}{:02}{:02}",
                    t.year, t.mon, t.mday, t.hour, t.min, t.sec
                );
                let (was, aside) = (
                    path.to_string_lossy(),
                    format!("{}.broken-{stamp}", path.to_string_lossy()),
                );
                std::fs::rename(path, &aside)?;
                for x in ["-wal", "-shm"] {
                    let _ = std::fs::rename(format!("{was}{x}"), format!("{aside}{x}"));
                }
                eprintln!(
                    "sturnus: the record of sessions could not be read ({}): set aside as {aside}, a new one begun",
                    py::str_of(&e)
                );
            }
            _ => return Err(e),
        }
    }
    // (the Python goes on with no record at all, and fails at its first use)
    anyhow::bail!(
        "the record of sessions at {} could not be opened",
        path.display()
    )
}

/// The record of the sessions that last, and their workspaces.
pub fn store() -> Rc<dyn Plugin> {
    plugin_fn(api::STORE, Inject::default(), |ctx, _| {
        let book = open_book(&sturnus_base::paths::sessions_db(), Duration::from_secs(2))?;
        ctx.provide(api::STORE, Arc::new(book))?;
        Ok(())
    })
}

struct WebPlugin;

impl Plugin for WebPlugin {
    fn name(&self) -> &str {
        "web"
    }

    fn inject(&self) -> Inject {
        Inject::new(["config", "access"])
    }

    fn apply(&self, ctx: Context, _config: Value) -> LocalBoxFuture<anyhow::Result<()>> {
        Box::pin(async move {
            let (cfg, access) = (ctx.get::<Config>("config")?, ctx.get::<Access>("access")?);
            // (loaded quietly: the tables are there for the parts to put their routes on, nothing is listened on and
            // no Tailscale is asked)
            let quiet = crate::part::quiet(&ctx);
            let on_tailnet = !quiet && crate::tailnet::wanted(&cfg.all());
            // (what the door, and every part handed the web side's tailnet, knows of it: chosen once, as the deck
            // starts; a change of the settings after that is not seen until the deck starts again. With the setting
            // `tailnet` off and `https` on, in a deck that is not one to try things on, this machine's name and owner
            // are asked of Tailscale, by the door, to let in what `tailscale serve` hands on, and by whoever reads the
            // name; no address or device of the tailnet)
            let tailnet: Arc<dyn Tailnet> =
                crate::tailnet::for_deck(&cfg.all(), quiet, sturnus_base::paths::dry());
            let web = Arc::new(Web::new(
                access.clone(),
                tailnet.clone(),
                crate::app_dir().join("web"),
            ));
            let (settings, net) = (cfg.clone(), tailnet.clone());
            web.https_by(Arc::new(move || {
                crate::tailnet::https_url(&settings.all(), net.as_ref())
            }));
            web.route_exact(
                50,
                "POST",
                "/api/access",
                crate::web::access_page::route(cfg.clone(), access.clone(), tailnet.clone()),
            );
            // (the access check, and what the computer the person sits at is looked over with: web/check.rs)
            let ask: Arc<dyn crate::web::check::Ask> = Arc::new(crate::web::check::Machine::new(
                Arc::new(crate::pages::RealServe),
            ));
            web.route_exact(
                250,
                "GET",
                "/api/check",
                crate::web::check::route(cfg.clone(), access, tailnet.clone(), ask.clone()),
            );
            web.route_exact(
                251,
                "GET",
                "/there.sh",
                crate::web::check::there(cfg.clone(), tailnet, ask, crate::app_dir().join("web")),
            );
            if quiet {
                ctx.provide("web", web)?;
                return Ok(());
            }
            let (host, port) = (py::text(&cfg.get("host")), py::int(&cfg.get("port")));
            let addr: SocketAddr = format!("{host}:{port}").parse().map_err(|e| {
                anyhow::anyhow!("the address {host}:{port} cannot be listened on: {e}")
            })?;
            let listener = listen::bind(addr)
                .await
                .map_err(|e| anyhow::anyhow!("{addr} cannot be listened on: {e}"))?;
            ctx.provide("web", web.clone())?;
            // (the port is this deck's from here on, but no request is let in before the deck is whole: the parts
            // above this one put their routes and actions on the tables as they load. See `begin`)
            let (begun, also) = (crate::begin::begun(&ctx)?, web.clone());
            ctx.spawn(async move {
                if !begun.wait().await {
                    return;
                }
                println!("sturnus {} on http://{host}:{port}", crate::VERSION);
                if let Err(e) = listen::serve(web, listener).await {
                    tracing::error!("the listener ended: {e}");
                }
            })?;
            // (the tailnet's address too, where there is a Tailscale to have one from)
            if on_tailnet && crate::tailnet::tailscale().is_some() {
                let begun = crate::begin::begun(&ctx)?;
                ctx.spawn(async move {
                    if begun.wait().await {
                        listen::bind_tailnet(also, addr.port(), Duration::from_secs(30)).await;
                    }
                })?;
            }
            Ok(())
        })
    }
}

/// The web side: the gate, the page's files, the tables the others put their routes and actions on, the listener.
pub fn web() -> Rc<dyn Plugin> {
    Rc::new(WebPlugin)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_record_that_is_no_database_is_set_aside_and_a_new_one_begun() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sessions.db");
        // (none yet: made)
        let book = open_book(&path, Duration::ZERO).unwrap();
        assert!(book.plans().unwrap().is_empty());
        drop(book);
        // (not a database: kept under another name)
        std::fs::write(
            &path,
            "this is no database, and long enough to be read as one's first page ".repeat(40),
        )
        .unwrap();
        let book = open_book(&path, Duration::ZERO).unwrap();
        assert!(book.plans().unwrap().is_empty());
        let names: Vec<String> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        let aside: Vec<&String> = names.iter().filter(|n| n.contains(".broken-")).collect();
        assert_eq!(aside.len(), 1, "{names:?}");
        assert!(aside[0].starts_with("sessions.db.broken-20"), "{names:?}");
        let kept = std::fs::read_to_string(dir.path().join(aside[0])).unwrap();
        assert!(kept.starts_with("this is no database"));
        // (a folder where the file should be: no error of SQLite's to set aside, said as it is)
        let d = dir.path().join("a-folder.db");
        std::fs::create_dir(&d).unwrap();
        assert!(open_book(&d, Duration::ZERO).is_err());
        assert!(d.is_dir());
    }
}
