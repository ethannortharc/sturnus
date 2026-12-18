//! What the plugin answers (`GET /api/overlap`: every repository's pairs, for the project's page), where it looks in the
//! deck (`Deck`: the sessions' part, taken late), and the part as a built-in plugin.

use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use serde_json::Value;
use sturnus_base::py;
use sturnus_deck::api::{self, Late, Obj};
use sturnus_deck::part;
use sturnus_deck::web::{Answer, Web};
use sturnus_kernel::{Inject, Plugin, plugin_fn};
use sturnus_matters::Matters;
use sturnus_store::Book;

use super::{EVERY, Look, OVERLAP, Overlap, PASS};

/// Where the part's route stands among the routes.
const ORDER: u32 = 217;

/// The deck's sessions and projects, while the sessions' part is loaded; and, while the matters' part and the
/// packages' are, whether the person holds a project.
pub struct Deck {
    pub sessions: Arc<Late<dyn api::Sessions>>,
    pub matters: Arc<Late<dyn api::Matters>>,
    pub packs: Arc<Late<dyn api::Packs>>,
}

impl Look for Deck {
    fn sessions(&self) -> Arc<Vec<Obj>> {
        self.sessions
            .get()
            .map(|s| s.everyone())
            .unwrap_or_default()
    }

    fn project(&self, key: &str) -> Option<(String, String)> {
        let p = self.sessions.get()?.projects().known_of(key)?;
        if !py::truthy(p.get("git").unwrap_or(&Value::Null)) {
            return None;
        }
        let path = p.get("path").and_then(Value::as_str)?.to_string();
        let name = p
            .get("name")
            .and_then(Value::as_str)
            .map(String::from)
            .unwrap_or_else(|| py::basename(&path).to_string());
        Some((path, name))
    }

    /// The project's matter (the one its repository's was merged into, in the end) is held, as the overview's switch
    /// says (`api::Packs::spend_why`). Not held where either part is not loaded, or the repository has no matter.
    fn held(&self, key: &str) -> bool {
        let (Some(matters), Some(packs)) = (self.matters.get(), self.packs.get()) else {
            return false;
        };
        let Some((path, _)) = self.project(key) else {
            return false;
        };
        let rec = matters.record();
        let Some(root) = rec.roots.of(&path).filter(|r| !r.is_empty()) else {
            return false;
        };
        let Ok(rows) = rec.rows() else {
            return false;
        };
        let mid = rec.real(&rows, &Matters::mid("repo", &root));
        matches!(packs.spend_why(&mid), Ok(Some("held")))
    }
}

/// What the part is made with beside what the kernel gives it: the deck's clock, the seconds between the loop's
/// passes and between two readings of a repository, the git program, where it looks (None: the deck's sessions'
/// part), and a count of its passes.
#[derive(Clone)]
pub struct Parts {
    pub clock: Arc<dyn Fn() -> f64 + Send + Sync>,
    pub rest: f64,
    pub every: f64,
    pub git: String,
    pub look: Option<Arc<dyn Look>>,
    pub passes: Arc<AtomicUsize>,
}

impl Parts {
    /// On this machine.
    pub fn real() -> Parts {
        Parts {
            clock: Arc::new(sturnus_base::now),
            rest: PASS,
            every: EVERY,
            git: "git".into(),
            look: None,
            passes: Arc::default(),
        }
    }
}

/// The plugin as the deck's built-in plugins are described (`sturnus_deck::builtins`).
pub fn builtin() -> sturnus_deck::builtins::Builtin {
    builtin_with(Parts::real)
}

/// `builtin`, made each time it loads with the parts PARTS gives (a test gives its own).
pub fn builtin_with(parts: impl Fn() -> Parts + 'static) -> sturnus_deck::builtins::Builtin {
    sturnus_deck::builtins::Builtin {
        id: OVERLAP,
        name: ("改到同样文件的会话", "Sessions changing the same files"),
        about: (
            "同一个仓库里，两个会话各在自己的工作区和分支上改到同样的文件时，各给它们留一句话，请它们先商量好谁先合并、谁 rebase；\
             项目页的工作项上方也会有一行。只读 git，不取远端，不往仓库里写任何东西。",
            "When two sessions change the same files of one repository, each in a checkout and on a branch of its own, \
             each is left one note asking them to agree who merges first and who rebases; the project's page shows a \
             line above its work items. Git is only read: nothing is fetched and nothing is written into the repository.",
        ),
        routes: &[("GET", "/api/overlap")],
        actions: &[],
        views: &[],
        dos: &[],
        files: &[
            ("overlap.css", include_str!("../web/overlap.css")),
            ("overlap.js", include_str!("../web/overlap.js")),
        ],
        blurb: "",
        help: "",
        usual_on: true,
        plugin: Box::new(move || plugin(parts())),
        off: None,
    }
}

/// The part, with its route and its loop. Its table is made in the record as it loads; the sessions' part, the
/// matters' and the packages' are taken late (they are loaded before the built-in plugins, so they are there at once).
pub fn plugin(parts: Parts) -> Rc<dyn Plugin> {
    plugin_fn(
        OVERLAP,
        Inject::new([api::STORE, api::WEB]),
        move |ctx, _| {
            let book = ctx.get::<Book>(api::STORE)?;
            let web = ctx.get::<Web>(api::WEB)?;
            let look: Arc<dyn Look> = match &parts.look {
                Some(l) => l.clone(),
                None => {
                    let deck = Deck {
                        sessions: Late::new(),
                        matters: Late::new(),
                        packs: Late::new(),
                    };
                    api::late(ctx, api::SESSIONS, &deck.sessions)?;
                    api::late(ctx, api::MATTERS, &deck.matters)?;
                    api::late(ctx, api::PACKAGE, &deck.packs)?;
                    Arc::new(deck)
                }
            };
            let mut part = Overlap::new(book, parts.clock.clone(), look)?;
            part.git = parts.git.clone();
            part.every = parts.every;
            part.passes = parts.passes.clone();
            let p = part.clone();
            part::route_exact(
                ctx,
                &web,
                ORDER,
                "GET",
                "/api/overlap",
                Arc::new(move |a| Answer::json(a.req, &p.view(), 200)),
            )?;
            let (p, rest) = (part.clone(), parts.rest);
            part::looping(ctx, "overlap", move || p.pass(rest))?;
            // (switched off, or the deck ending: a pass under way asks git nothing more and tells nobody)
            let p = part.clone();
            ctx.defer(move || p.off.store(true, Ordering::SeqCst))?;
            Ok(())
        },
    )
}
