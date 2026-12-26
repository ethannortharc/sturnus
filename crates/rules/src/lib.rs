//! The rules agents work by, as files hold them (`docs/design/briefs/71-rules.md`): what the person, or an agent for
//! them, wrote into the files both agents read by themselves. Found a piece at a time (`found`, `heads`), told by its
//! words what it is about and which models it names (`speak`), and changed where it stands (`edit`).
//!
//! The rules Sturnus keeps itself are the deck's (`sturnus_deck::prefs`); which of what is written says otherwise than
//! they do is told there. Nothing here asks a model, a network or another program.

pub mod edit;
pub mod found;
pub mod heads;
pub mod speak;

pub use found::{Found, Homes, Index, Piece, What};
pub use speak::Named;
