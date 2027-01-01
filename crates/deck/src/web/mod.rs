//! The web side: what is asked, who may ask it, and how it is answered. (`sturnus`: the class `Handler`.)
//!
//! The parts here are plain functions over a request and an answer, so that the rules of who comes in are tested with
//! no socket. The listener that speaks HTTP, and the tables of routes and actions the other plugins put theirs on,
//! are built on them.

pub mod access_page;
pub mod answer;
pub mod check;
pub mod gate;
pub mod listen;
pub mod once;
pub mod req;
pub mod table;

pub use answer::Answer;
pub use gate::{Came, gate};
pub use req::Req;
pub use table::{Action, Asked, Beside, Counter, Reply, Route, Web};
