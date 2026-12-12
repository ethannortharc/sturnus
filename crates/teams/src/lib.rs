//! A team on a matter: a goal split into pieces, each done by a session in a worktree of its own, merged into the
//! team's branch only when the check passes on the merged tree, accepted, and brought into the branch the job began
//! from at the person's word. A port of `teams.py` (in `teams`), with what the Python does without saying that the
//! port needs beyond `sturnus_base::py` (in `py`).
//!
//! The jobs are kept in the sessions' record (`sturnus_store::Book`): tables `jobs`, `pieces`, `job_log`, the same as
//! the Python's, so either program goes on with a job the other began. The sessions themselves are the deck's: they
//! are started, told, asked how they stand and stopped through the functions given to `Teams::open`.

pub mod flows;
pub mod inrepo;
pub mod py;
pub mod teams;

pub use teams::{
    CARRIED, CHECK_MAX, CHECK_SECONDS, CTRL, CheckFn, Fill, GOAL_MAX, GitFn, HERE, ID,
    IDLE_SECONDS, Judged, LIVE, NAME, Planned, SCHEMA, SCHEMA_MORE, SETTLE, SHA, START_SECONDS,
    SayFn, StandingFn, StartFn, StartHowFn, StopFn, Teams, WHO, clip, clip_v, git, git_timeout,
    guess_check, run_check, two_tongues,
};
