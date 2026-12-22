//! A project's package (`docs/package.md`): what the project is, how it is built, what was asked of it, where it runs
//! and where it stands in its life. The document is written by agents and kept by the deck item by item, beside the
//! matter it belongs to (`store`). What git says of the repository is not in the document: it is read live (`facts`).
//!
//! The part (`api::PACKAGE`) answers the page (`GET /api/pack`, `GET /api/packs`) and takes the action `pack` (put a
//! document or a patch, set the stage of its life, drop it, bring it up to date, say how it is kept current). To `mind`
//! it provides the taking in of a package or a patch a session hands in (`api::Packs`: `amail pack FILE`, `amail pack
//! patch FILE`, found by mind's look at the mail home). How far a package is behind its repository is said live
//! (`behind`); its loop brings packages up to date from the commits by itself (`auto`). Everything under way in one
//! panel, software or not, is `overview` (`GET /api/overview`); the person may switch packages off altogether
//! (`pack_on`) and hold a single project (`pk_hold`): then no git is asked and no model.

pub mod auto;
pub mod behind;
pub mod facts;
pub mod overview;
pub mod routes;
pub mod store;

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use serde_json::Value;
use sturnus_base::py;
use sturnus_matters::Matters;

use crate::api;
use crate::config::Config;

pub use routes::{Parts, plugin};
pub use store::{Kept, Put, Said, StepAsked, Store};

/// Events of a package a page is given.
pub const EVENTS: usize = 40;

/// The package part: its record, the matters it hangs on, the deck's clock, the model its steps ask, the settings; the
/// matters a step is under way for, the day each `daily` run of steps began on, the matters whose last step could not
/// be written to the record (each until when it is held, and why), and the gate (`gate`): held while a step is let
/// through to its model and while the person's switch, hold or mode is written, so that the two never cross (a word
/// of the person's acknowledged before a step was let through stops it; one after it finds the request gone out),
/// and the matters for which a request is out to a model just now (`out`).
#[derive(Clone)]
pub struct Pack {
    pub store: Store,
    pub matters: Arc<dyn api::Matters>,
    pub clock: Arc<dyn Fn() -> f64 + Send + Sync>,
    pub model: Arc<dyn api::Model>,
    pub cfg: Arc<Config>,
    pub running: Arc<Mutex<HashSet<String>>>,
    pub runs: Arc<Mutex<HashMap<String, f64>>>,
    pub stopped: Arc<Mutex<HashMap<String, (f64, String)>>>,
    pub gate: Arc<Mutex<()>>,
    pub out: Arc<Mutex<HashSet<String>>>,
}

/// A matter as the package part names it: `{id, title, kind, key}` (the title the person gave it, else its folder's
/// name, else its session's), whether it is put away, and whether it was merged into another.
#[derive(Debug, Clone)]
pub struct Shown {
    pub id: String,
    pub title: String,
    pub kind: String,
    pub key: String,
    pub hidden: bool,
    pub merged: bool,
}

impl Pack {
    /// The part over its record, the matters, the deck's clock, a model and the settings, with no step under way.
    pub fn new(
        store: Store,
        matters: Arc<dyn api::Matters>,
        clock: Arc<dyn Fn() -> f64 + Send + Sync>,
        model: Arc<dyn api::Model>,
        cfg: Arc<Config>,
    ) -> Pack {
        Pack {
            store,
            matters,
            clock,
            model,
            cfg,
            running: Arc::default(),
            runs: Arc::default(),
            stopped: Arc::default(),
            gate: Arc::default(),
            out: Arc::default(),
        }
    }

    pub fn now(&self) -> f64 {
        (self.clock)()
    }

    fn record(&self) -> Arc<Matters> {
        self.matters.record()
    }

    /// Every matter, in the matters' own order (their places on the desk).
    pub fn shown(&self) -> anyhow::Result<Vec<Shown>> {
        Ok(self
            .record()
            ._titles_now()?
            .iter()
            .map(|m| {
                let key = py::text(py::get(m, "key"));
                let title = py::text(&py::or(py::get(m, "title"), py::basename(&key)));
                Shown {
                    id: py::text(py::get(m, "id")),
                    title,
                    kind: py::text(py::get(m, "kind")),
                    key,
                    hidden: py::truthy(py::get(m, "hidden")),
                    merged: py::truthy(py::get(m, "into_")),
                }
            })
            .collect())
    }

    /// The matter an id names, as the matters' routes take one: the one it was merged into, in the end. None when there
    /// is none.
    pub fn matter(&self, id: &str) -> anyhow::Result<Option<Shown>> {
        let rec = self.record();
        let mid = rec.real(&rec.rows()?, id);
        Ok(self.shown()?.into_iter().find(|m| m.id == mid))
    }

    /// The matter of kind `repo` whose key is the root of the repository FOLDER is in, as the matters' record finds a
    /// repository; None when the folder is in none, or no matter has been made for it yet.
    pub fn matter_of_folder(&self, folder: &str) -> anyhow::Result<Option<Shown>> {
        let rec = self.record();
        let Some(root) = rec.roots.project(folder).filter(|r| !r.is_empty()) else {
            return Ok(None);
        };
        self.matter(&Matters::mid("repo", &root))
    }
}

/// `v` as a text, "" for anything else.
fn text_of(v: Option<&Value>) -> String {
    v.and_then(Value::as_str).unwrap_or("").to_string()
}
