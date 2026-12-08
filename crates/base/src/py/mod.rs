//! What the Python does without saying, kept so that what is ported from it reads and writes the same: when a value
//! counts as true and when two are equal (`values`), how a value becomes text under `str()` and `repr()` (`repr`),
//! what the methods of `str` take for white space, lines, digits and case (`text`, with the table `fold`), how
//! `json` writes and reads (`json`), paths as `os.path` cuts and resolves them (`paths`), the local clock (`time`), an
//! exception with its Python name and words (`errors`), files as `open`, `os` and `shutil` handle them (`fs`), bytes
//! as `binascii` reads them (`bytes`), shell words as `shlex` has them (`shlex`), addresses as `urllib.parse` and the
//! `idna` codec have them (`url`) and by number as `ipaddress` judges them (`ip`), and who and where the program runs
//! (`sys`). Each is as Python 3.9 has it, the one at `/usr/bin/python3` on the person's machine; the tests hold them
//! to its output, `cases` to tables written out from it by `tables.py` (which writes `printable`, `titles` and
//! `idna_tables` too).
//!
//! Values the Python takes as they come (the deck's rows, a conversation's items, a model's answer) are
//! `serde_json::Value`s here, and a dict with its keys in order is an `Obj` (a row of the record, a `Row`). Every part
//! is given on from here: `sturnus_base::py::truthy`, `sturnus_base::py::dumps`, ….
//!
//! (Gathered from the ports, each of which had written down what it needed: the record's, the conversation files',
//! amail's, the teams', the reports', the add-ons', the agents' and the matters'. What only one crate reads, as the
//! rows of SQLite, stays in that crate.)

pub mod bytes;
#[cfg(test)]
mod cases;
pub mod errors;
mod fold;
pub mod fs;
mod idna_tables;
pub mod ip;
pub mod json;
pub mod mime;
mod mime_types;
pub mod paths;
mod printable;
pub mod repr;
pub mod shlex;
pub mod sys;
pub mod text;
pub mod time;
mod titles;
pub mod url;
pub mod values;

pub use bytes::*;
pub use errors::*;
pub use fs::*;
pub use ip::*;
pub use json::{
    JSON_DEPTH, Lone, Style, dumps, loads, loads_answer, loads_as, loads_bytes, loads_first,
    sort_keys,
};
pub use paths::*;
pub use repr::*;
pub use shlex::*;
pub use sys::*;
pub use text::*;
pub use time::*;
pub use url::*;
pub use values::*;
