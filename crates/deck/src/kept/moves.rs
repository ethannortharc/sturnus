//! A session's model and effort as it was given them, and sessions brought over to other ones (brief 61): one that runs
//! is ended when its turn is over and gone on with in the pane it had, one at a time; one that does not run takes them
//! up when it is gone on with. What is under way is kept in the record, so a deck started anew goes on with it.
//!
//! A conversation keeps the model of its last answer, and an agent gone on with takes that one: so what a session is
//! to change to is passed until it has answered once since, and after that nothing is, but Claude Code's effort, which
//! its conversations do not keep (`picked`).

use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Value, json};
use sturnus_base::{now, paths, py, tx};
use sturnus_store::Book;
use sturnus_terms::{Line, Loc, Stands, input_line};

use super::launch::{How, cursor_over, how_kept, not_ended, own_pid};
use super::stop::Ended;
use super::view::obj;
use super::{CURSOR, Keep, rows_at, seg_file_now};
use crate::api::{Done, Obj};
use crate::prefs::{self, Pref};
use crate::sessions::world::loc_of;
use crate::sessions::{at, has, over, text_at};
use crate::util::{at_menu, busy_back};
use crate::web::Reply;

const PICKS: &str = "CREATE TABLE IF NOT EXISTS kept_pick (kept TEXT PRIMARY KEY, kind TEXT NOT NULL, model TEXT NOT NULL, effort TEXT NOT NULL, at REAL NOT NULL)";
const MOVES: &str = "CREATE TABLE IF NOT EXISTS moves (kept TEXT PRIMARY KEY, at REAL NOT NULL, now INTEGER NOT NULL, stage TEXT NOT NULL, why TEXT NOT NULL, since REAL NOT NULL, loc TEXT NOT NULL, under TEXT NOT NULL, was TEXT NOT NULL)";

/// Seconds an agent told to end is waited for.
const ENDS_IN: f64 = 15.0;
/// Seconds a session gone on with is watched until it is up.
const UP_IN: f64 = 120.0;
/// Arrow keys pressed at most to come to the answer Claude Code's question is given.
const ARROWS: i64 = 6;
/// Seconds between two of them.
const ARROW_IN: f64 = 2.0;
/// Seconds what came of one is still told.
const TOLD_FOR: f64 = 86_400.0;

fn table(c: &rusqlite::Connection, name: &str) -> anyhow::Result<bool> {
    Ok(sturnus_store::one(
        c,
        "SELECT 1 AS there FROM sqlite_master WHERE type = 'table' AND name = ?",
        [name],
    )?
    .is_some())
}

/// The model and the effort a session is given from now on.
pub(crate) fn pick_put(
    book: &Book,
    kid: &str,
    kind: &str,
    p: &Pref,
    at: f64,
) -> anyhow::Result<()> {
    book.tx(|c| pick_in(c, kid, kind, p, at))?;
    Ok(())
}

fn pick_in(
    c: &rusqlite::Connection,
    kid: &str,
    kind: &str,
    p: &Pref,
    at: f64,
) -> anyhow::Result<()> {
    c.execute(PICKS, [])?;
    c.execute(
        "DELETE FROM kept_pick WHERE kept NOT IN (SELECT id FROM kept)",
        [],
    )?;
    c.execute(
        "INSERT OR REPLACE INTO kept_pick (kept, kind, model, effort, at) VALUES (?, ?, ?, ?, ?)",
        rusqlite::params![kid, kind, p.model, p.effort, at],
    )?;
    Ok(())
}

/// What is passed to an agent of KIND as it goes on with the session K (a row of the record): what it was to change to,
/// until it has answered since; then its effort, where it is Claude Code and was ever given one: the last its
/// conversation says, which the person may have changed in it.
pub(crate) fn picked(book: &Book, k: &Obj, kind: &str) -> anyhow::Result<Pref> {
    let row = book.read(|c| {
        if !table(c, "kept_pick")? {
            return Ok(None);
        }
        sturnus_store::one(
            c,
            "SELECT * FROM kept_pick WHERE kept = ? AND kind = ?",
            [text_at(k, "id"), kind],
        )
    })?;
    let Some(row) = row else {
        return Ok(Pref::default());
    };
    let p = Pref::of_json(&Value::Object(row.clone()));
    if py::num0(at(k, "replied")) <= py::num0(at(&row, "at")) {
        return Ok(p);
    }
    if kind != "claude" || p.effort.is_empty() {
        return Ok(Pref::default());
    }
    let last = last_effort(k);
    Ok(Pref {
        model: String::new(),
        effort: if last.is_empty() { p.effort } else { last },
    })
}

/// The effort the conversation of K (a row of the record) last ran with, as it says itself.
fn last_effort(k: &Obj) -> String {
    match at(k, "meta") {
        Value::String(m) => py::loads(m).map_or(String::new(), |m| Pref::of_json(&m).effort),
        _ => String::new(),
    }
}

/// A session being brought over. `stage`: `wait` (`why`: for what), `ending`, `starting`, `up`, `failed` (`why`).
/// `at` is when the person asked for it: a row of another `at` is another asking.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Move {
    pub kept: String,
    pub at: f64,
    pub now: bool,
    pub stage: String,
    pub why: String,
    pub since: f64,
    pub loc: Option<Loc>,
    pub under: Under,
}

/// What a deck started anew has to know of one under way: the process that is ended and what it stood on, the
/// conversation that is gone on with, and the keys pressed for it.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Under {
    pid: i64,
    born: f64,
    on: Option<Stands>,
    conv: String,
    arrows: i64,
    /// When the last of them was pressed.
    pressed: f64,
    entered: bool,
}

impl Under {
    fn text(&self) -> String {
        let on = self.on.map(|on| match on {
            Stands::Alone => "alone",
            Stands::Shell => "shell",
        });
        json!({"pid": self.pid, "born": self.born, "on": on, "conv": self.conv, "arrows": self.arrows, "pressed": self.pressed, "entered": self.entered})
            .to_string()
    }

    fn of(text: &str) -> Under {
        let v = py::loads(text).unwrap_or_default();
        Under {
            pid: py::int_of(py::get(&v, "pid")).unwrap_or(0),
            born: py::num0(py::get(&v, "born")),
            on: match py::get(&v, "on").as_str() {
                Some("alone") => Some(Stands::Alone),
                Some("shell") => Some(Stands::Shell),
                _ => None,
            },
            conv: py::text(py::get(&v, "conv")),
            arrows: py::int_of(py::get(&v, "arrows")).unwrap_or(0),
            pressed: py::num0(py::get(&v, "pressed")),
            entered: py::truthy(py::get(&v, "entered")),
        }
    }
}

impl Move {
    fn done(&self) -> bool {
        matches!(self.stage.as_str(), "up" | "failed")
    }
}

pub(crate) fn moves(book: &Book) -> anyhow::Result<Vec<Move>> {
    let rows = book.read(|c| {
        if !table(c, "moves")? {
            return Ok(vec![]);
        }
        sturnus_store::dicts(c, "SELECT * FROM moves ORDER BY at, rowid", [])
    })?;
    Ok(rows
        .iter()
        .map(|r| Move {
            kept: text_at(r, "kept").into(),
            at: py::num0(at(r, "at")),
            now: py::truthy(at(r, "now")),
            stage: text_at(r, "stage").into(),
            why: text_at(r, "why").into(),
            since: py::num0(at(r, "since")),
            loc: py::loads(text_at(r, "loc"))
                .ok()
                .and_then(|v| Loc::from_value(&v)),
            under: Under::of(text_at(r, "under")),
        })
        .collect())
}

/// The session KID (of the agent KIND) put in the line, asked for at AT, with what it is to change to (P: with nothing
/// said it stays on what it answers with, whatever it was given once); false, and nothing is changed: it is under way
/// already. What it was still to change to from before is kept with it, for one that is taken back.
fn move_put(
    book: &Book,
    kid: &str,
    kind: &str,
    p: &Pref,
    at_: f64,
    now: bool,
) -> anyhow::Result<bool> {
    let mut put = false;
    book.tx(|c| {
        c.execute(MOVES, [])?;
        c.execute(PICKS, [])?;
        let open = sturnus_store::one(
            c,
            "SELECT p.model, p.effort, p.at FROM kept_pick p JOIN kept k ON k.id = p.kept
             WHERE p.kept = ? AND p.kind = ? AND COALESCE(k.replied, 0) <= p.at",
            [kid, kind],
        )?;
        let was = open.map_or(String::new(), |r| Value::Object(r).to_string());
        // (put in anew it goes to the end of the line; asked for twice, what was there before the first counts)
        put = c.execute(
            "INSERT INTO moves (kept, at, now, stage, why, since, loc, under, was) VALUES (?1, ?2, ?3, 'wait', 'turn', ?2, '', '', ?4)
             ON CONFLICT(kept) DO UPDATE SET at = ?2, now = ?3, why = 'turn', since = ?2, loc = '', under = '',
                 was = CASE stage WHEN 'wait' THEN was ELSE ?4 END, stage = 'wait'
             WHERE stage IN ('wait', 'up', 'failed')",
            rusqlite::params![kid, at_, now, was],
        )? > 0;
        if put && p.is_empty() {
            c.execute("DELETE FROM kept_pick WHERE kept = ?", [kid])?;
        } else if put {
            pick_in(c, kid, kind, p, at_)?;
        }
        Ok(())
    })?;
    Ok(put)
}

/// M as it stands now, where it still stands at FROM: false, and nothing is changed, when the person took it back or
/// asked for it anew since it was read.
fn move_set(book: &Book, m: &Move, from: &str) -> anyhow::Result<bool> {
    let loc = m
        .loc
        .as_ref()
        .map_or(String::new(), |l| l.to_value().to_string());
    let mut set = false;
    book.tx(|c| {
        set = c.execute(
            "UPDATE moves SET stage = ?1, why = ?2, since = ?3, loc = ?4, under = ?5 WHERE kept = ?6 AND at = ?7 AND stage = ?8",
            rusqlite::params![m.stage, m.why, m.since, loc, m.under.text(), m.kept, m.at, from],
        )? > 0;
        Ok(())
    })?;
    Ok(set)
}

/// The session KID, which does not run, given P for its next start (nothing said: it stays on what it answers with), and
/// nothing left of one that waited or is over; false, and nothing is changed: it does not run because it is being
/// brought over at this moment.
fn next_put(book: &Book, kid: &str, kind: &str, p: &Pref, at: f64) -> anyhow::Result<bool> {
    let mut put = false;
    book.tx(|c| {
        c.execute(MOVES, [])?;
        c.execute(PICKS, [])?;
        c.execute(
            "DELETE FROM moves WHERE kept = ? AND stage IN ('wait', 'up', 'failed')",
            [kid],
        )?;
        put = sturnus_store::one(c, "SELECT kept FROM moves WHERE kept = ?", [kid])?.is_none();
        if put {
            c.execute("DELETE FROM kept_pick WHERE kept = ?", [kid])?;
        }
        if put && !p.is_empty() {
            pick_in(c, kid, kind, p, at)?;
        }
        Ok(())
    })?;
    Ok(put)
}

/// The person's word on the one asked for at ASKED, and on no other: `drop` for one that waits or is over, `now` for
/// one that waits. (A page that is behind may still offer it for one that is up and has work of its own again, or for
/// one that was taken back and asked for anew.) The stage it stood at and what it was to change to before (`was`);
/// None when there is none such.
fn move_word(
    book: &Book,
    kid: &str,
    asked: f64,
    drop: bool,
) -> anyhow::Result<Option<(String, String)>> {
    let mut stood = None;
    book.tx(|c| {
        if !table(c, "moves")? {
            return Ok(());
        }
        let row = sturnus_store::one(
            c,
            "SELECT stage, was FROM moves WHERE kept = ?1 AND at = ?2 AND (stage = 'wait' OR ?3 AND stage IN ('up', 'failed'))",
            rusqlite::params![kid, asked, drop],
        )?;
        let Some(row) = row else { return Ok(()) };
        stood = Some((text_at(&row, "stage").into(), text_at(&row, "was").into()));
        c.execute(
            if drop {
                "DELETE FROM moves WHERE kept = ?"
            } else {
                "UPDATE moves SET now = 1 WHERE kept = ?"
            },
            [kid],
        )?;
        Ok(())
    })?;
    Ok(stood)
}

fn move_drop(book: &Book, m: &Move) -> anyhow::Result<()> {
    book.tx(|c| {
        c.execute(
            "DELETE FROM moves WHERE kept = ? AND at = ?",
            rusqlite::params![m.kept, m.at],
        )?;
        Ok(())
    })?;
    Ok(())
}

/// What a session that waits waits for, or why it did not come, in words. (What is no word of these is told as it is.)
pub(crate) fn why_words(why: &str) -> String {
    match why {
        "" => String::new(),
        "turn" => tx("等前一条换完", "waits for the one before it").into(),
        "starting" => tx("它刚启动，等它起来", "it has only just started").into(),
        "busy" => tx("等它这一轮做完", "waits until its turn is over").into(),
        "background" => tx(
            "它启动的命令或子 agent 还在后台跑",
            "something it started still runs in the background",
        )
        .into(),
        "prompt" => tx(
            "它停在一个提示上，等你回答",
            "it is at a prompt that waits for your answer",
        )
        .into(),
        "draft" => tx(
            "输入框里有没发出的字，先发出或删掉",
            "words not sent stand on its input line: send or delete them",
        )
        .into(),
        "noline" => tx(
            "看不到它的输入框（可能开着菜单）",
            "its input line is not to be seen (a menu may be open)",
        )
        .into(),
        "pane" => tx("找不到它的终端窗格", "its pane is not to be found").into(),
        "behind" => tx(
            "它在终端里被放到了后台（Ctrl+Z），先用 fg 叫回来",
            "it was put aside in its terminal (Ctrl+Z): bring it back with fg",
        )
        .into(),
        "ends" => tx(
            "让它退出，15 秒里没有退出，所以没换",
            "it was told to end and did not within 15 seconds: not changed",
        )
        .into(),
        "noconv" => tx(
            "它还没有可以接着做的对话",
            "it has no conversation to go on with yet",
        )
        .into(),
        "newconv" => tx(
            "它刚换了一条对话，等记下来",
            "it has only just begun another conversation",
        )
        .into(),
        "other" => tx(
            "它起来了，但接的不是原来那条对话，去它的终端看看",
            "it is up, but not on the conversation it had: look at its terminal",
        )
        .into(),
        "dry" => not_ended().into(),
        "slow" => tx(
            "两分钟了还没起来，去它的终端看看",
            "not up after two minutes: look at its terminal",
        )
        .into(),
        "asks" => tx(
            "Claude Code 在问怎么接着做，去它的终端选一下",
            "Claude Code asks how to go on: choose in its terminal",
        )
        .into(),
        other => other.into(),
    }
}

/// Where, in Claude Code's question how to go on with an old or a long conversation, the answer stands that goes on
/// with all of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Asks {
    /// It is the marked one.
    Here,
    Above,
    Under,
    /// It is asked, or something like it, and no key is to be pressed: no such answer is seen, or the question does
    /// not stand as the last thing on the screen.
    Unseen,
}

/// The answers of that question as Claude Code words them, a line each, in small letters: one that goes on with all of
/// the conversation, and the others. (From the program itself, 2.1.354, and its documentation. An answer in other words
/// is not one that is known, and then no key is pressed at all.)
static WHOLE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\Aresume(?: (?:the )?full session(?: as-is)?|: keep working in the saved conversation)?\z")
        .unwrap()
});
static OTHER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"\A(?:resume from (?:a )?summary(?: \([^()]*\))?|start (?:a )?new(?: conversation)?|don['’]t ask(?: me)? again)\z",
    )
    .unwrap()
});
/// What stands over them.
static HEAD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"resume this conversation\?|resuming the full session uses").unwrap()
});
/// What the keys do, the one line that may stand under them.
static KEYS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\A(?:↑/↓ to \w+ · )?enter to (?:confirm|select|continue)(?: · esc to (?:cancel|exit|go back))?\z")
        .unwrap()
});

/// What SCREEN, Claude Code's, shows of that question; None when it does not ask it: nothing speaks of it, or its input
/// line stands there, and what is above it is only told. It is only answered where it is the last thing on the screen,
/// word for word: its answers from the last line up, each one that is known, one of them marked, and under a line of
/// the question's own. Whatever else stands there may take the key for something else.
pub(crate) fn asks_to_resume(screen: &str) -> Option<Asks> {
    let lines: Vec<String> = sturnus_terms::echo::lines(screen)
        .iter()
        .map(|l| l.trim().trim_matches('│').trim().to_lowercase())
        .collect();
    let speaks = |l: &String| {
        HEAD.is_match(l)
            || ["resume from summary", "resume full"]
                .iter()
                .any(|w| l.contains(w))
    };
    if !lines.iter().any(speaks) || input_line(screen, "claude") != Line::None {
        return None;
    }
    let rule = |l: &str| !l.is_empty() && l.chars().all(|c| ('\u{2500}'..='\u{259f}').contains(&c));
    let mut left = &lines[..];
    let skip = |left: &mut &[String]| {
        while let [rest @ .., last] = *left
            && (last.is_empty() || rule(last))
        {
            *left = rest;
        }
    };
    skip(&mut left);
    if let [rest @ .., last] = left
        && KEYS.is_match(last)
    {
        left = rest;
        skip(&mut left);
    }
    // (its answers, the last one first: whether it is the marked one, and its words. One may be broken into two lines:
    // the second begins with no mark and no number)
    let mut answers: Vec<(bool, String)> = vec![];
    let mut broken = String::new();
    while let [rest @ .., l] = left {
        let bare = l.strip_prefix('❯').map_or(l.as_str(), str::trim);
        let digits = bare.trim_start_matches(|c: char| c.is_ascii_digit());
        let (first, bare) = match digits.strip_prefix(". ") {
            Some(words) if digits.len() < bare.len() => (true, words.trim()),
            _ => (l.starts_with('❯'), bare),
        };
        let words = format!("{bare} {broken}").trim().to_string();
        if !bare.is_empty() && (WHOLE.is_match(&words) || OTHER.is_match(&words)) {
            answers.push((l.starts_with('❯'), words));
            broken.clear();
        } else if first || rule(l) || !broken.is_empty() || HEAD.is_match(l) {
            break;
        } else {
            broken = words;
        }
        left = rest;
    }
    // (what was read above the first answer is the question's own)
    let head = left
        .iter()
        .rev()
        .take_while(|l| !rule(l) && !l.starts_with(['❯', '›', '>']))
        .take(8)
        .any(|l| HEAD.is_match(l))
        || HEAD.is_match(&broken);
    let marked: Vec<usize> = (0..answers.len()).filter(|n| answers[*n].0).collect();
    let whole: Vec<usize> = (0..answers.len())
        .filter(|n| WHOLE.is_match(&answers[*n].1))
        .collect();
    Some(match (&marked[..], &whole[..]) {
        ([on], [n]) if head && answers.len() > 1 => match n.cmp(on) {
            std::cmp::Ordering::Equal => Asks::Here,
            std::cmp::Ordering::Greater => Asks::Above,
            std::cmp::Ordering::Less => Asks::Under,
        },
        _ => Asks::Unseen,
    })
}

impl Keep {
    /// Why the session K cannot be brought over at all, in words; None when it can.
    fn cannot(&self, k: &Obj, s: Option<&Obj>) -> anyhow::Result<Option<&'static str>> {
        let kind = text_at(k, "kind");
        if kind == CURSOR {
            return Ok(Some(cursor_over()));
        }
        if !matches!(kind, "claude" | "codex") {
            return Ok(Some(tx(
                "这种 agent 还不能从这里换",
                "This kind of agent cannot be changed from here yet",
            )));
        }
        if !matches!(how_kept(&self.book, text_at(k, "id"), kind)?, Ok(w) if w.is_empty()) {
            return Ok(Some(tx(
                "它是按一个流程开的，模型由流程定",
                "A workflow started it and says its model",
            )));
        }
        let Some(s) = s else { return Ok(None) };
        if has(s, "parent_id") {
            return Ok(Some(tx(
                "它是别的会话的子会话",
                "It is a sub-session of another",
            )));
        }
        if has(s, "starting") {
            return Ok(None); // (it is waited for: `not_yet`)
        }
        if own_pid(s).is_none() {
            return Ok(Some(tx(
                "它开在 Codex 桌面应用里，要在那边换",
                "It is open in the Codex app: change it there",
            )));
        }
        if !has(s, "loc") {
            return Ok(Some(tx(
                "不在 Zellij 或 tmux 里",
                "Outside Zellij and tmux",
            )));
        }
        Ok(None)
    }

    /// Why each session that lasts cannot be brought over: only those that cannot, `{kept: words}`.
    pub(crate) fn cannot_all(&self) -> Obj {
        let mut out = Obj::new();
        for (kid, k) in self.kept_now().iter() {
            let Some(k) = k.as_object().filter(|k| !has(k, "archived")) else {
                continue;
            };
            if let Ok(Some(why)) = self.cannot(k, self.kept_live(kid).as_ref()) {
                out.insert(kid.clone(), why.into());
            }
        }
        out
    }

    /// The person's word on bringing sessions over (`move`): `do: start` with `ids`, `model`, `effort` ('' leaves
    /// that as it is; with both left, a session that runs goes on with the program now installed), `now` (its turn and
    /// what it left running are not waited for); `now` or `drop` with `id` and `asked` (which asking of it is meant:
    /// `moving` says it).
    pub(crate) fn move_act(&self, b: &Obj) -> anyhow::Result<Done> {
        let say = |ok, t: String| Ok((ok, Reply::Msg(t)));
        match text_at(b, "do") {
            "start" => {
                let p = Pref::of_json(&Value::Object(b.clone()));
                for w in ["model", "effort"] {
                    if !prefs::word_ok(w, text_at(b, w)) {
                        return say(
                            false,
                            tx(
                                "这不像一个模型或强度的名字",
                                "That is no name of a model or an effort",
                            )
                            .into(),
                        );
                    }
                }
                let ids: Vec<&str> = at(b, "ids")
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .collect();
                let (mut on, mut later, mut not, t) = (0, 0, vec![], now());
                let under_way: Vec<String> = moves(&self.book)?
                    .into_iter()
                    .filter(|m| !m.done() && m.stage != "wait")
                    .map(|m| m.kept)
                    .collect();
                let already = || tx("它已经在换了", "It is being changed already");
                for kid in ids {
                    let Some(k) = self.kept_row(kid) else {
                        continue;
                    };
                    let s = self.kept_live(kid);
                    let why = if under_way.iter().any(|x| x == kid) {
                        Some(already())
                    } else {
                        self.cannot(&k, s.as_ref())?
                    };
                    if let Some(why) = why {
                        not.push(json!({"id": kid, "why": why}));
                        continue;
                    }
                    let kind = text_at(&k, "kind");
                    let p = match self.book.get(kid)? {
                        Some(row) => self.kept_as_is(&row, kind, &p)?,
                        None => p.clone(),
                    };
                    if s.is_none() {
                        if next_put(&self.book, kid, kind, &p, t)? {
                            later += 1;
                        } else {
                            not.push(json!({"id": kid, "why": already()}));
                        }
                    } else if move_put(&self.book, kid, kind, &p, t, has(b, "now"))? {
                        on += 1;
                    } else {
                        not.push(json!({"id": kid, "why": already()}));
                    }
                }
                self.kept_refresh()?;
                let mut words = vec![];
                if on > 0 {
                    words.push(
                        tx(
                            &format!("{on} 条开始换"),
                            &format!("{on} are being changed"),
                        )
                        .to_string(),
                    );
                }
                if later > 0 {
                    words.push(
                        tx(
                            &format!("{later} 条没在跑，下次继续时用新的"),
                            &format!("{later} do not run and take it up when gone on with"),
                        )
                        .to_string(),
                    );
                }
                if !not.is_empty() {
                    let n = not.len();
                    words.push(
                        tx(&format!("{n} 条换不了"), &format!("{n} cannot be changed")).to_string(),
                    );
                }
                Ok((
                    on + later > 0,
                    Reply::Data(obj(json!({"msg": words.join(tx("，", ", ")), "not": not}))),
                ))
            }
            what @ ("now" | "drop") => {
                let kid = text_at(b, "id");
                let asked = py::num0(at(b, "asked"));
                let Some((stood, was)) = move_word(&self.book, kid, asked, what == "drop")? else {
                    return say(
                        false,
                        tx(
                            "它已经在换了，或者刚变过：看一眼现在怎样再点",
                            "It is being changed already, or has just changed: see how it stands now",
                        )
                        .into(),
                    );
                };
                if what == "drop" && stood == "wait" {
                    // (left on the model it is on: what it was to change to is not passed later either)
                    self.pick_back(kid, &was)?;
                }
                self.kept_refresh()?;
                Ok((true, Reply::Data(Obj::new())))
            }
            other => say(
                false,
                tx(
                    &format!("不认识的操作 {other}"),
                    &format!("Unknown action {other}"),
                )
                .into(),
            ),
        }
    }

    /// The session KID stays on what it is on: on what it had still been to change to (WAS, `move_put`), when there was
    /// something. (Claude Code's effort goes with it as before: it is not kept when the session is gone on with.)
    fn pick_back(&self, kid: &str, was: &str) -> anyhow::Result<()> {
        if let Ok(v) = py::loads(was)
            && let Some(k) = self.book.get(kid)?
        {
            let p = Pref::of_json(&v);
            return pick_put(
                &self.book,
                kid,
                text_at(&k, "kind"),
                &p,
                py::num0(py::get(&v, "at")),
            );
        }
        if let Some(k) = self
            .book
            .get(kid)?
            .filter(|k| text_at(k, "kind") == "claude")
        {
            let effort = last_effort(&k);
            if !effort.is_empty() {
                let p = Pref {
                    model: String::new(),
                    effort,
                };
                return pick_put(&self.book, kid, "claude", &p, now());
            }
        }
        self.book.tx(|c| {
            if table(c, "kept_pick")? {
                c.execute("DELETE FROM kept_pick WHERE kept = ?", [kid])?;
            }
            Ok(())
        })?;
        Ok(())
    }

    /// Whether the session KID is being ended or started again: nothing else is to start it now.
    pub(super) fn under_way(&self, kid: &str) -> anyhow::Result<bool> {
        Ok(moves(&self.book)?
            .iter()
            .any(|m| m.kept == kid && !m.done() && m.stage != "wait"))
    }

    /// The session KID is not brought over any more, where that was under way or still waited (it would begin while the
    /// session is ended): it is being stopped, and is started again by the person alone. What it was to change to it
    /// takes up then.
    pub(super) fn called_off(&self, kid: &str) -> anyhow::Result<()> {
        let mine = |m: &Move| m.kept == kid && !m.done();
        let Some(m) = moves(&self.book)?.into_iter().find(mine) else {
            return Ok(());
        };
        if m.stage != "starting" {
            self.pick_now(kid)?;
        }
        move_drop(&self.book, &m)?;
        if let (Some(loc), Some(Stands::Alone)) = (&m.loc, m.under.on) {
            self.terms.hold(loc, false);
        }
        Ok(())
    }

    /// What the page is told of the sessions being brought over, by session: `{stage, why, model, effort}`, and which
    /// asking it is (`asked`).
    pub(crate) fn moving(&self) -> Obj {
        let mut out = Obj::new();
        for m in moves(&self.book).unwrap_or_default() {
            let p = self
                .book
                .read(|c| {
                    sturnus_store::one(c, "SELECT * FROM kept_pick WHERE kept = ?", [&m.kept])
                })
                .ok()
                .flatten()
                .map_or(Pref::default(), |r| Pref::of_json(&Value::Object(r)));
            out.insert(
                m.kept.clone(),
                json!({"stage": m.stage, "why": why_words(&m.why), "model": p.model, "effort": p.effort, "now": m.now, "at": m.since, "asked": m.at}),
            );
        }
        out
    }

    /// What each session was given to change to and has not answered with yet, by session: (the agent, the pick, since
    /// when).
    pub(crate) fn picks(&self) -> std::collections::HashMap<String, (String, Pref, f64)> {
        self.book
            .read(|c| {
                if !table(c, "kept_pick")? {
                    return Ok(vec![]);
                }
                sturnus_store::dicts(c, "SELECT * FROM kept_pick", [])
            })
            .unwrap_or_default()
            .into_iter()
            .map(|r| {
                let at = py::num0(at(&r, "at"));
                let (kept, kind) = (text_at(&r, "kept").into(), text_at(&r, "kind").into());
                (kept, (kind, Pref::of_json(&Value::Object(r)), at))
            })
            .collect()
    }

    /// One step with the sessions being brought over: the one under way looked at, else the first of those that wait
    /// that is ready, ended and begun anew. Returns the seconds until the next look.
    pub(crate) fn moves_pass(&self) -> f64 {
        match self.moves_step() {
            Ok(rest) => rest,
            Err(e) => {
                self.sessions
                    .note(&format!("moves: {}", crate::util::repr_of(&e)), false);
                10.0
            }
        }
    }

    pub fn moves_step(&self) -> anyhow::Result<f64> {
        let (all, t) = (moves(&self.book)?, now());
        for m in all.iter().filter(|m| m.done() && t - m.since > TOLD_FOR) {
            move_drop(&self.book, m)?;
        }
        if let Some(m) = all.iter().find(|m| !m.done() && m.stage != "wait") {
            // (a deck to try things on may have been given a copy of the record: it presses no key and starts nothing)
            if paths::dry() {
                self.move_to(m.clone(), "failed", "dry")?;
            } else {
                self.move_watch(m.clone(), t)?;
            }
            return Ok(1.0);
        }
        let mut waiting = false;
        for m in all.iter().filter(|m| m.stage == "wait") {
            if self.book.get(&m.kept)?.is_none_or(|k| k.is_empty()) {
                move_drop(&self.book, m)?; // (deleted, or made one with another)
                continue;
            }
            let Some(s) = self.kept_live(&m.kept) else {
                // (it ended meanwhile: it takes the new model up when it is gone on with)
                if let Some(k) = self.kept_row(&m.kept)
                    && !self.sessions.launched_kept(&m.kept)
                {
                    self.pick_now(&m.kept)?;
                    move_drop(&self.book, m)?;
                    self.kept_refresh()?;
                    let title = py::text(at(&k, "title"));
                    self.sessions.note(
                        tx(
                            &format!("「{title}」已经结束了，没有接着开；下次继续时用新的"),
                            &format!("“{title}” has ended and was not started again: it takes the new one up when gone on with"),
                        ),
                        true,
                    );
                }
                continue;
            };
            let ready = self
                .not_yet(&s, m.now)
                .and_then(|pid| self.goes_on(&m.kept, &s).map(|conv| (pid, conv)));
            match ready {
                Err("noconv") => {
                    self.move_to(m.clone(), "failed", "noconv")?;
                }
                Err(why) => {
                    waiting = true;
                    if m.why != why {
                        self.move_to(m.clone(), "wait", why)?;
                    }
                }
                Ok((pid, conv)) => {
                    self.bring(m.clone(), &s, pid, conv)?;
                    return Ok(1.0);
                }
            }
        }
        Ok(if waiting { 2.0 } else { 4.0 })
    }

    /// P with what it leaves as it is filled in for the session K: what it was given before and has not answered with
    /// yet, and Claude Code's effort, which it does not keep when it is gone on with.
    fn kept_as_is(&self, k: &Obj, kind: &str, p: &Pref) -> anyhow::Result<Pref> {
        let (mut p, was) = (p.clone(), picked(&self.book, k, kind)?);
        if p.model.is_empty() {
            p.model = was.model;
        }
        if p.effort.is_empty() {
            p.effort = was.effort;
        }
        if p.effort.is_empty() && kind == "claude" {
            p.effort = last_effort(k);
        }
        Ok(p)
    }

    /// The model KID was to change to counts from now: what it answered up to now was with the old one.
    fn pick_now(&self, kid: &str) -> anyhow::Result<()> {
        let t = now();
        self.book.tx(|c| {
            if table(c, "kept_pick")? {
                c.execute(
                    "UPDATE kept_pick SET at = ? WHERE kept = ?",
                    rusqlite::params![t, kid],
                )?;
            }
            Ok(())
        })?;
        Ok(())
    }

    /// Ok: the process of the session S, which may be ended. Err: why it is not to be yet (a word of `why_words`).
    /// NOW: its turn and what it left running are not waited for. The deck's last look first, then its agent and its
    /// screen as they are now.
    fn not_yet(&self, s: &Obj, now: bool) -> Result<i64, &'static str> {
        if has(s, "starting") || has(s, "unknown") {
            return Err("starting");
        }
        if text_at(s, "state") == "waiting" && has(s, "prompting") || at_menu(s) {
            return Err("prompt");
        }
        let rest = matches!(text_at(s, "state"), "idle" | "waiting");
        if !rest && !now {
            return Err("busy");
        }
        // (its turn is over, and what it started would end with it. A session it started and waits for does not, and the
        // answer finds it where it goes on: it may be brought over when it only waits)
        if !now && (has(s, "jobs") || (busy_back(s) && !has(s, "awaits_only"))) {
            return Err("background");
        }
        let Some(loc) = loc_of(s) else {
            return Err("pane");
        };
        let Some(pid) = own_pid(s) else {
            return Err("pane");
        };
        self.at_rest(s, &loc, pid, now)?;
        self.line_of(&loc, text_at(s, "kind"))?;
        Ok(pid)
    }

    /// How the agent of the session S, the process PID in the pane at LOC, stands at this moment, by its own word and
    /// not by the deck's last look: at rest (NOW: that is not waited for), in the front of its pane, and on the
    /// conversation it was seen on. Err: why not (a word of `why_words`).
    fn at_rest(&self, s: &Obj, loc: &Loc, pid: i64, now: bool) -> Result<(), &'static str> {
        let id = text_at(s, "session");
        if !now && self.runs_now(s) {
            return Err("background");
        }
        if text_at(s, "kind") == "claude" {
            let all = sturnus_mail::claude_sessions();
            let Some(c) = all.iter().find(|c| py::int_of(at(c, "pid")) == Some(pid)) else {
                // (the person started it again since the deck last looked: what was looked at here is not what would
                // be ended)
                let again = all
                    .iter()
                    .any(|c| !id.is_empty() && at(c, "sessionId") == id);
                return Err(if again { "starting" } else { "pane" });
            };
            if !sturnus_mail::claude_own(c) {
                return Err("pane");
            }
            self.fronts(loc, pid)?;
            if at(c, "sessionId") != id {
                return Err("newconv");
            }
            return match text_at(c, "status") {
                "idle" => Ok(()),
                "waiting" | "permission" => Err("prompt"),
                "shell" if !now => Err("background"),
                "shell" => Ok(()),
                _ if !now => Err("busy"),
                _ => Ok(()),
            };
        }
        self.fronts(loc, pid)?;
        let e = sturnus_mail::board_file(&py::py_str(at(s, "name")))
            .ok()
            .and_then(|f| sturnus_mail::get_obj(&f))
            .unwrap_or_default();
        if has(&e, "session") && at(&e, "session") != id {
            return Err("newconv");
        }
        if text_at(&e, "state") == "waiting" || has(&e, "asking") {
            return Err("prompt");
        }
        if text_at(&e, "state") == "working" && !now {
            return Err("busy");
        }
        Ok(())
    }

    /// The agent PID runs in the pane at LOC, and what is typed there goes to it.
    fn fronts(&self, loc: &Loc, pid: i64) -> Result<(), &'static str> {
        if pid <= 1 || self.terms.place_of(pid).as_ref() != Some(loc) {
            return Err("pane");
        }
        match self.terms.a.in_front(pid) {
            Some(false) => Err("behind"),
            _ => Ok(()),
        }
    }

    /// The input line of the agent of KIND in the pane at LOC stands empty. Err: why not (a word of `why_words`).
    fn line_of(&self, loc: &Loc, kind: &str) -> Result<(), &'static str> {
        match self.terms.pane_screen(loc) {
            (false, ..) => Err("pane"),
            (_, screen, _) => match input_line(&screen, kind) {
                Line::Empty => Ok(()),
                Line::Draft => Err("draft"),
                Line::None => Err("noline"),
            },
        }
    }

    /// Why nothing is to be typed and sent for the person in S's pane now: its agent is not the one that would read it,
    /// words of theirs stand there unsent, or its input line is not seen. (None in a trial's deck, which types nothing.)
    pub(super) fn not_clear(&self, s: &Obj) -> Option<String> {
        let loc = loc_of(s).filter(|_| !paths::dry())?;
        let clear = self
            .line_of(&loc, text_at(s, "kind"))
            .and_then(|()| self.fronts(&loc, own_pid(s).unwrap_or(0)));
        clear.err().map(why_words)
    }

    /// The conversation the session KID, which runs as S, is on now and is gone on with: not always its last, for the
    /// person may have gone back to an earlier one. Err: why not (a word of `why_words`): the record does not have it
    /// yet, or it is not on disk.
    fn goes_on(&self, kid: &str, s: &Obj) -> Result<String, &'static str> {
        let conv = text_at(s, "session");
        let full = self.book.get(kid).ok().flatten().unwrap_or_default();
        let seg = rows_at(&full, "segs")
            .filter(|x| text_at(x, "conv") == conv && at(x, "kind") == at(s, "kind"))
            .last();
        match seg {
            _ if conv.is_empty() => Err("noconv"),
            None => Err("newconv"),
            Some(seg) if seg_file_now(seg).is_none() => Err("noconv"),
            Some(_) => Ok(conv.into()),
        }
    }

    /// The session S, whose process PID was looked at just now, ended and gone on with in its pane, on with CONV.
    fn bring(&self, mut m: Move, s: &Obj, pid: i64, conv: String) -> anyhow::Result<()> {
        if paths::dry() {
            return self.move_to(m, "failed", "dry").map(drop);
        }
        let Some(loc) = loc_of(s) else {
            return self.move_to(m, "failed", "pane").map(drop);
        };
        let on = self.terms.stands(pid).unwrap_or(Stands::Shell);
        let hold = |yes: bool| on == Stands::Alone && self.terms.hold(&loc, yes);
        m.loc = Some(loc.clone());
        m.under = Under {
            pid,
            born: self.terms.a.proc(pid).map_or(0.0, |p| p.2),
            on: Some(on),
            conv,
            ..Under::default()
        };
        m.since = now();
        // (the person may have taken it back while it was looked at: then nothing is ended)
        m.why = String::new();
        let from = std::mem::replace(&mut m.stage, "ending".into());
        if !move_set(&self.book, &m, &from)? {
            return Ok(());
        }
        hold(true);
        // (the last look, with nothing between it and the end but its reading: words begun, a turn, another
        // conversation since the first one)
        let last = self
            .line_of(&loc, text_at(s, "kind"))
            .and_then(|()| self.at_rest(s, &loc, pid, m.now));
        if let Err(why) = last {
            hold(false);
            return self.move_to(m, "wait", why).map(drop);
        }
        let told = self.end(s);
        if told == Ended::Gone {
            // (it ended by itself, or the person ended it: the next look says what became of it)
            hold(false);
            return self.move_to(m, "wait", "turn").map(drop);
        }
        let gone = told == Ended::Told
            && (0..(ENDS_IN / 0.2) as usize).any(|_| {
                let gone = self.terms.a.proc(pid).is_none();
                if !gone {
                    std::thread::sleep(std::time::Duration::from_millis(200));
                }
                gone
            });
        if !gone {
            hold(false);
            return self.move_to(m, "failed", "ends").map(drop);
        }
        self.book.close(&m.kept, "moved", None)?;
        self.kept_refresh()?;
        self.begin(m)
    }

    /// M put at STAGE for WHY, kept and told; false when it no longer stands where it did (`move_set`).
    fn move_to(&self, mut m: Move, stage: &str, why: &str) -> anyhow::Result<bool> {
        let from = std::mem::replace(&mut m.stage, stage.into());
        m.why = why.into();
        if matches!(stage, "failed" | "up") {
            m.since = now();
        }
        let set = move_set(&self.book, &m, &from)?;
        self.kept_refresh()?;
        Ok(set)
    }

    /// A session that has ended (M, at `ending`) gone on with, in the pane it had where that can be. Kept as begun
    /// before it is: a deck that ends in between looks for it and begins it no second time.
    fn begin(&self, mut m: Move) -> anyhow::Result<()> {
        self.pick_now(&m.kept)?;
        let how = How {
            into: m.loc.clone().zip(m.under.on),
            conv: Some(m.under.conv.clone()),
            ..How::default()
        };
        m.since = now();
        if !self.move_to(m.clone(), "starting", "")? {
            return Ok(());
        }
        m.stage = "starting".into();
        match self.launch_how(&m.kept, "", "", "", true, &how)? {
            Ok(l) => {
                m.loc = l.loc;
                self.move_to(m, "starting", "").map(drop)
            }
            Err(why) => self.move_to(m, "failed", &why).map(drop),
        }
    }

    /// The one under way looked at: up, asked something, or not coming.
    fn move_watch(&self, m: Move, t: f64) -> anyhow::Result<()> {
        let live = self.kept_live(&m.kept);
        if m.stage == "ending" {
            // (the deck was started anew in between)
            if t - m.since > ENDS_IN + 5.0 {
                let u = &m.under;
                let runs = self
                    .terms
                    .a
                    .proc(u.pid)
                    .is_some_and(|p| (p.2 - u.born).abs() <= 2.0);
                // (its pane may have another program in it by now: then it goes on in one of its own, `begin_in`)
                // (nor is a second agent begun on a conversation the person went on with by hand meanwhile)
                let at_it = |p: &sturnus_terms::Proc| p.args.contains(&u.conv);
                if live.is_none() && !runs && !self.terms.procs().iter().any(at_it) {
                    return self.begin(m);
                }
                // (it runs yet, or was gone on with by hand: looked at anew, as any that waits)
                if let (Some(loc), Some(Stands::Alone)) = (&m.loc, u.on) {
                    self.terms.hold(loc, false);
                }
                return self.move_to(m, "wait", "turn").map(drop);
            }
            return Ok(());
        }
        let k = self.kept_row(&m.kept).unwrap_or_default();
        let title = py::text(at(&k, "title"));
        let end = |stage: &str, why: &str, words: &str| {
            if self.move_to(m.clone(), stage, why)? && !words.is_empty() {
                self.sessions.note(words, true);
            }
            Ok(())
        };
        // (the deck's last look may still be the agent that was ended)
        let new = live.filter(|s| {
            own_pid(s)
                .and_then(|p| self.terms.a.proc(p))
                .is_some_and(|p| p.2 >= m.since - 3.0)
        });
        // (where it says itself that it is: the place kept may be the one it had before)
        let place = new.as_ref().and_then(loc_of).or(m.loc.clone());
        let screen = place
            .as_ref()
            .map(|l| self.terms.pane_screen(l))
            .filter(|(ok, ..)| *ok)
            .map(|(_, s, _)| s);
        // (Claude Code's own question: another agent's screen may show it in what it was told)
        let kind = text_at(&k, "kind");
        let asked = screen
            .as_deref()
            .filter(|_| kind == "claude")
            .and_then(asks_to_resume);
        let is_up = new
            .as_ref()
            .filter(|s| !over(s) && !has(s, "starting") && has(s, "session"));
        let up = is_up.is_some_and(|s| text_at(s, "session") == m.under.conv);
        // (a screen that cannot be read does not say that it asks nothing: its own word counts when the time is up)
        let late = t - m.since > UP_IN;
        let ready = match &screen {
            Some(s) => input_line(s, kind) != Line::None,
            None => late,
        };
        if asked.is_none() && up && ready {
            return end(
                "up",
                "",
                tx(
                    &format!("「{title}」已经换好，接着原来的对话"),
                    &format!("“{title}” is changed, on with its conversation"),
                ),
            );
        }
        if late {
            let why = match (asked, is_up) {
                (Some(_), _) => "asks",
                (None, Some(_)) if !up => "other",
                _ => "slow",
            };
            return end(
                "failed",
                why,
                &format!("{title}{}{}", tx("：", ": "), why_words(why)),
            );
        }
        // (only the agent that was started for it, told so and to go on with this conversation, in the front of that
        // pane, with nothing under way in it yet: an earlier screen may stand there still, or a shell, or an agent of
        // the person's)
        let ours = |(pid, born): &(i64, f64), l: &Loc| {
            let args = self.terms.a.proc_args(*pid).unwrap_or_default();
            *born >= m.since - 3.0
                && args.contains(&m.under.conv)
                && self.terms.env_of(*pid, "STURNUS_SESSION").as_deref() == Some(m.kept.as_str())
                && self.fronts(l, *pid).is_ok()
        };
        let at_work = new
            .as_ref()
            .is_some_and(|s| text_at(s, "state") == "working" || has(s, "prompting"));
        if let (Some(asked), Some(l), false) = (asked, &place, at_work)
            && self.terms.agents_in(l).iter().any(|a| ours(a, l))
        {
            self.answer(m.clone(), asked, l)?;
        }
        Ok(())
    }

    /// Claude Code's question in the pane at LOC answered with all of the conversation, one key a look: the mark
    /// brought to that answer, then Enter, once. (What was asked for is the same conversation on another model; a
    /// summary would lose what the person did not say to lose.) What it does not come to is the person's to answer.
    /// Each key is kept before it is pressed: a deck started anew presses none of them again.
    fn answer(&self, mut m: Move, asked: Asks, loc: &Loc) -> anyhow::Result<()> {
        let (u, move_to) = (&mut m.under, matches!(asked, Asks::Above | Asks::Under));
        let t = now();
        // (a mark that has not moved yet is given its time: the key may be on its way)
        let soon = t - u.pressed < ARROW_IN;
        if u.entered || asked == Asks::Unseen || move_to && (u.arrows >= ARROWS || soon) {
            return Ok(());
        }
        if move_to {
            (u.arrows, u.pressed) = (u.arrows + 1, t);
        } else {
            u.entered = true;
        }
        if move_set(&self.book, &m, "starting")? {
            if move_to {
                self.terms.press_arrow(loc, asked == Asks::Under);
            } else {
                self.terms.press_enter(loc);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_that_does_not_run_because_it_is_brought_over_is_left_at_it() {
        let dir = std::env::temp_dir().join(format!("sturnus-next-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let book = Book::new(Some(&dir.join("sessions.db"))).unwrap();
        let (haiku, opus) = (
            Pref::of_json(&json!({"model": "haiku"})),
            Pref::of_json(&json!({"model": "opus"})),
        );
        let k = crate::kept::view::obj(json!({"id": "s-1"}));
        let given = || picked(&book, &k, "claude").unwrap().model;
        assert!(move_put(&book, "s-1", "claude", &haiku, 1.0, false).unwrap());
        for (stage, put, model) in [
            ("ending", false, "haiku"),
            ("starting", false, "haiku"),
            ("wait", true, "opus"),
        ] {
            let set = format!("UPDATE moves SET stage = '{stage}'");
            book.tx(|c| Ok(c.execute(&set, [])?)).unwrap();
            let done = next_put(&book, "s-1", "claude", &opus, 2.0).unwrap();
            assert_eq!(
                (done, moves(&book).unwrap().is_empty()),
                (put, put),
                "{stage}"
            );
            assert_eq!(given(), model, "{stage}");
        }
        assert!(next_put(&book, "s-1", "claude", &Pref::default(), 3.0).unwrap());
        assert_eq!(given(), "");
        drop(book);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_question_of_a_long_conversation_says_where_the_whole_of_it_stands() {
        let rule = "─".repeat(40);
        let ask = |a: &str, b: &str| {
            format!(
                "{rule}\n Resume this conversation?\n\n {a}\n {b}\n\n Enter to confirm · Esc to cancel"
            )
        };
        let (keep, new) = (
            "Resume: keep working in the saved conversation",
            "Start a new conversation",
        );
        let (part, whole) = (
            "Resume from summary (recommended)",
            "Resume full session as-is",
        );
        for (screen, want) in [
            (
                ask(&format!("❯ 1. {keep}"), &format!("  2. {new}")),
                Some(Asks::Here),
            ),
            (
                ask(&format!("  1. {keep}"), &format!("❯ 2. {new}")),
                Some(Asks::Above),
            ),
            (
                ask(&format!("❯ 1. {part}"), &format!("  2. {whole}")),
                Some(Asks::Under),
            ),
            (
                ask(&format!("  1. {part}"), &format!("❯ 2. {whole}")),
                Some(Asks::Here),
            ),
            // (an empty line between the answers, no numbers, a box around it)
            (
                ask(&format!("❯ 1. {part}\n"), &format!("  2. {whole}")),
                Some(Asks::Under),
            ),
            (
                ask(&format!("❯ {part}"), &format!("  {whole}")),
                Some(Asks::Under),
            ),
            (
                format!(
                    "╭────╮\n│ Resume this conversation? │\n│ ❯ 1. {part} │\n│   2. {whole} │\n╰────╯"
                ),
                Some(Asks::Under),
            ),
            // (as 2.1.354 words it, with a third answer)
            (
                format!(
                    "{rule}\n Resuming the full session uses a lot of your usage limits. Resuming from a summary\n uses less.\n\n ❯ 1. Resume from summary (instant, recommended)\n   2. {whole}\n   3. Don't ask me again\n\n Enter to confirm · Esc to cancel"
                ),
                Some(Asks::Under),
            ),
            // (an answer that is not known, words with none, a key said to do something else)
            (
                ask(&format!("❯ 1. {whole}"), "  2. Delete it"),
                Some(Asks::Unseen),
            ),
            (
                format!("{rule}\n Resume from summary?\n ❯ 1. {part}\n   2. {whole}"),
                Some(Asks::Unseen),
            ),
            (
                format!(
                    "{}\n$ esc",
                    ask(&format!("❯ 1. {whole}"), &format!("  2. {new}"))
                ),
                Some(Asks::Unseen),
            ),
            (
                format!(
                    "{}\n❯ rm it",
                    ask(&format!("❯ 1. {whole}"), &format!("  2. {new}"))
                ),
                Some(Asks::Unseen),
            ),
            (
                ask(&format!("❯ 1. {part}"), &format!("  2. {new}")),
                Some(Asks::Unseen),
            ),
            ("❯ \n────".into(), None),
            // (an answer broken into two lines is one)
            (
                ask(
                    "❯ 1. Resume from\n      summary (recommended)",
                    &format!("  2. {whole}"),
                ),
                Some(Asks::Under),
            ),
            (
                ask(
                    &format!("❯ 1. {part}"),
                    "  2. Resume the full\n      session as-is",
                ),
                Some(Asks::Under),
            ),
            // (shown by a text, over a shell's prompt or over another question: no key is pressed)
            (
                format!(
                    "From the docs:\n{rule}\nResume this conversation?\n❯ 1. {whole}\n  2. {new}\n{rule}\n$ echo pending"
                ),
                Some(Asks::Unseen),
            ),
            (
                format!(
                    "Resume this conversation?\n  1. {whole}\n  2. {new}\n\nAllow this command?\n  1. Yes\n❯ 2. No\nEnter to confirm"
                ),
                Some(Asks::Unseen),
            ),
            (
                format!("{rule}\n❯ 1. {whole}\n  2. {new}\n{rule}\n  footer"),
                None, // (it stands on the input line)
            ),
        ] {
            assert_eq!(asks_to_resume(&screen), want, "{screen}");
        }
        // (a conversation that speaks of it, or shows it: the agent's own input line is the marked one)
        let told = ask(&format!("❯ 1. {part}"), &format!("  2. {whole}"));
        for line in [
            "",
            "Try \"fix lint errors\"",
            "resume the work",
            "two lines\n  of a draft",
        ] {
            let screen = format!(
                "> what does it ask?\n{told}\n{rule}\n❯\u{a0}{line}\n{rule}\n  ? for shortcuts"
            );
            assert_eq!(asks_to_resume(&screen), None, "{screen}");
        }
    }
}
