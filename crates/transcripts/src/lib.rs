//! The agents' conversation files read: what Claude Code and Codex write of their conversations (JSON lines), as the
//! deck reads them. A port of the transcript functions of `sturnus` (the Python, lines 251 to 1070 and 1234 to 1292),
//! names unchanged.
//!
//! These read files other programs are writing at that moment, and files of any size: the Python's limits (bytes
//! read, lines kept, longest line), its tolerance (a half-written last line, a line that is no JSON, a file that
//! vanished) and its order of results are kept.
//!
//! What the Python keeps in its module's dicts (which file a session's conversation is in, where one began, a
//! sub-agent's last reading, …) is kept here, behind locks, for the life of the process; `forget` empties it. What it
//! asks of amail (`codex_sub_thread`, `proc_files`, `own_entry`) is given as a closure; amail's `get` is
//! `sturnus_base::get`. A session, a process, a line of a conversation is a JSON object (`Obj`), as it is a dict in
//! the Python.

mod back;
pub mod calls;
mod changes;
mod codex;
mod convs;
mod files;
mod items;
mod model;
mod pics;
mod py;
mod read;
pub mod shell;
mod step;
mod stop;

pub use back::{ENDED_KEPT, Ended, FURTHEST_BACK, Kind, Left, Run, ends_noted, left_running};
pub use changes::{made, made_in};
pub use codex::{
    CODEX_NOT_TUI, CODEX_VALUED, CodexSub, codex_asked, codex_family, codex_fileless,
    codex_launch_thread, codex_meta, codex_run_elsewhere, codex_sub,
};
pub use convs::{
    CLAUDE_OWN, TITLE_LINES, claude_convs, claude_head, claude_run, codex_convs, conv_title,
    first_ask, stamp, unsaid,
};
pub use files::{
    agent_model, began_in, codex_others_file, first_time, sub_end, subagents_all, subagents_of,
    subs_shown, transcript_cwd, transcript_of,
};
pub use items::{
    CODEX_NOT_SAID, KEPT, answers_of, items_of, kept_words, line_items, opening, pics_of, recent,
    text_of, transcript_items,
};
pub use model::{conv_meta, conv_model};
pub use pics::{Keep, Spot, pic_kind, pic_seen, pics_out, said_of};
pub use py::{Obj, dumps, float_repr, loads, loads_bytes, py_repr, py_str, truthy, with_home};
pub use read::{FURTHEST, LONGEST, PIC_MOST, PIC_TYPES, last_said, lines_of, tail_lines};
pub use step::{Came, Step, holds, step_at};
pub use stop::{ERROR_TAIL, codex_error};

/// The caches emptied (the Python's tests empty its module's dicts so).
pub fn forget() {
    files::forget();
    codex::forget();
    read::forget();
    back::forget();
}
