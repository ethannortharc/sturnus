//! Where a session is: the project its work is on, its workspace, and the folder it was opened in. By this it is told
//! the person's rules for their agents (`hooks::on_event`), `amail rules` says them to it, and a start is told what the
//! session could not know by itself (`sturnus_deck::prefs::tell::given`). All three ask here, and so say the same.
//!
//! Three say on which project and in which workspace it is: the deck that starts it, in its environment (`started`);
//! the deck's view, once it is listed there; and its entry on the board, which keeps what was said last (`rules`: `of`,
//! `folder`, `since`). The last word holds, however long ago it was said, by a deck that has stopped since as well.
//! Where nobody said so, the folder tells.

use crate::{Fields, Obj, guard, now, py};
use serde_json::Value;
use sturnus_base::procs;

pub use procs::AT;

/// How much older than its writing what the deck's view says may be, in seconds: one made while a session was being
/// started, or put elsewhere, does not know of that yet.
const BEHIND: f64 = 10.0;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Place {
    /// The ids of its project and of its workspace, '' for none; None where nobody said so.
    pub on: Option<(String, String)>,
    /// The folder it was opened in.
    pub folder: String,
    /// When `on` was said.
    pub said: f64,
}

impl Place {
    /// That of a session of which nothing is known but that it was opened in FOLDER.
    pub fn alone(folder: &str) -> Place {
        Place {
            folder: folder.into(),
            ..Place::default()
        }
    }

    /// That of the session ME, by the last word on it: of the deck's view DECK (`row`), of its entry on the board E, and,
    /// where it begins now, of its start (BEGUN). SID is its conversation, '' where that is the one of E. CWD is the
    /// folder it stands in, for one that says nowhere where it was opened.
    pub fn of(
        deck: Option<&Obj>,
        me: &str,
        sid: &str,
        e: &Obj,
        begun: Option<Place>,
        cwd: &str,
    ) -> Place {
        let row = row(deck, me, sid, e);
        let kept = e.get("rules").and_then(Value::as_object);
        let kept = kept.cloned().unwrap_or_default();
        let text = |o: &Obj, k: &str| o.s(k).unwrap_or("").to_string();
        let had = kept.s("of").and_then(|of| of.split_once('|'));
        let had = had.map(|(matter, space)| Place {
            on: Some((matter.into(), space.into())),
            folder: text(&kept, "folder"),
            said: kept.f("since").unwrap_or(0.0),
        });
        // (one that the record of those that last does not have yet, or no more, has a row that does not say)
        let listed = row.s("space").map(|space| Place {
            on: Some((text(&row, "matter"), space.into())),
            folder: text(&row, "folder"),
            said: deck.and_then(|d| d.f("at")).unwrap_or(0.0) - BEHIND,
        });
        let words = [had, begun, listed].into_iter().flatten();
        let mut last = words
            .max_by(|a, b| a.said.total_cmp(&b.said))
            .unwrap_or_default();
        if last.folder.is_empty() {
            let folders = [text(&row, "folder"), text(&kept, "folder"), text(e, "home")];
            let opened = folders.into_iter().find(|f| !f.is_empty());
            last.folder = opened.unwrap_or_else(|| cwd.into());
        }
        last
    }

    /// That of the session ME of KIND, which begins in FOLDER, as the deck that started it says. None for one that was
    /// started otherwise, by a session the deck had started too: whatever that one starts has its environment, and is
    /// another. None for a thread of Codex's shared service as well, which has that of another window.
    pub fn begun(kind: &str, me: &str, folder: &str) -> Option<Place> {
        let at = std::env::var(AT).ok()?;
        let at: Vec<&str> = at.split(',').collect();
        let [matter, space, of, said] = at[..] else {
            return None;
        };
        // (its environment gives it a name: ME is that one only where it is its own, `who::name_ours`)
        let named = std::env::var("AMAIL_NAME").is_ok_and(|n| !n.is_empty());
        if of != whose(if named { me } else { "" }, folder) {
            return None;
        }
        let of_another = kind == "codex" && procs::codex_shared()
            || procs::agent_pid(kind)
                .is_some_and(|a| procs::headless(kind, Some(a)) || procs::under_agent(a));
        (!of_another).then_some(Place {
            on: Some((matter.into(), space.into())),
            folder: folder.into(),
            said: said.parse().ok()?,
        })
    }

    /// `on` as one word, by which it is seen that it is another now: '' where nobody said so.
    pub fn word(&self) -> String {
        let on = self.on.as_ref();
        on.map_or(String::new(), |(matter, space)| format!("{matter}|{space}"))
    }
}

/// What the deck's view DECK has of the session ME, whose conversation is SID, or was that of its entry E until now:
/// nothing, where it speaks of another one, that went by the name before.
pub fn row(deck: Option<&Obj>, me: &str, sid: &str, e: &Obj) -> Obj {
    let row = crate::deck_session(deck, me);
    let its = [sid, e.s("session").unwrap_or("")];
    let of = row.s("session").unwrap_or("");
    if of.is_empty() || its == [""; 2] || its.contains(&of) {
        row
    } else {
        Obj::new()
    }
}

/// `STURNUS_AT` for a session called NAME ('': it is given no name) that is started now in FOLDER, on the project
/// MATTER ('': its folder's) and in the workspace SPACE ('': in none).
pub fn started(matter: &str, space: &str, name: &str, folder: &str) -> String {
    format!("{AT}={matter},{space},{},{:.0}", whose(name, folder), now())
}

/// The session a start is for.
fn whose(name: &str, folder: &str) -> String {
    guard::digest(&format!("{name}\0{}", py::realpath(folder)))[..12].to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn obj(v: Value) -> Obj {
        v.as_object().cloned().unwrap()
    }

    #[test]
    fn the_last_word_on_where_a_session_is_holds() {
        let on = |m: &str, s: &str| Some((m.to_string(), s.to_string()));
        let view = |at: f64, row: Value| obj(json!({"at": at, "sessions": {"me": row}}));
        let entry = |of: &str, since: f64| {
            obj(
                json!({"home": "/h", "rules": {"told": "", "file": 1, "of": of, "folder": "/f", "since": since}}),
            )
        };
        let start = |said: f64| Place {
            on: on("m-s", "w-s"),
            folder: "/s".into(),
            said,
        };
        let row = json!({"matter": "m-d", "space": "w-d", "folder": "/d"});
        let of = |deck: Option<&Obj>, e: &Obj, begun: Option<Place>| {
            let p = Place::of(deck, "me", "c-1", e, begun, "/cwd");
            (p.on.clone(), p.folder.clone(), p.word())
        };
        let (deck, old) = (view(1000.0, row.clone()), entry("m-e|w-e", 900.0));
        // nobody says so: the folder it was opened in, else the one it stands in
        let none = Obj::new();
        assert_eq!(of(None, &none, None), (None, "/cwd".into(), "".into()));
        let home = obj(json!({"home": "/h"}));
        assert_eq!(of(None, &home, None), (None, "/h".into(), "".into()));
        // (a row that does not say so: what is not in the record of those that last)
        let bare = view(1000.0, json!({"state": "working"}));
        assert_eq!(of(Some(&bare), &home, None).1, "/h");
        // the view, the entry, the start, each where the others do not say
        let d = (on("m-d", "w-d"), "/d".to_string(), "m-d|w-d".to_string());
        assert_eq!(of(Some(&deck), &none, None), d);
        assert_eq!(of(Some(&bare), &old, None).0, on("m-e", "w-e"));
        assert_eq!(of(None, &old, None).1, "/f");
        assert_eq!(of(None, &none, Some(start(1.0))).2, "m-s|w-s");
        // of several the last: the view may be from before a start, and is newer than what it said before
        assert_eq!(of(Some(&deck), &old, None), d);
        assert_eq!(
            of(Some(&deck), &old, Some(start(995.0))).0,
            on("m-s", "w-s")
        );
        assert_eq!(of(Some(&deck), &old, Some(start(989.0))), d);
        assert_eq!(
            of(Some(&deck), &entry("m-s|w-s", 995.0), None).0,
            on("m-s", "w-s")
        );
        // (however old it is)
        assert_eq!(of(Some(&view(20.0, row.clone())), &none, None), d);
        // of another conversation, that went by the name before: not a word of this one. Of the one it was itself until
        // now (its entry says so), or of one the deck does not name: its own
        let whose = |sid: &str| {
            let mut row = row.clone();
            row["session"] = sid.into();
            view(1000.0, row)
        };
        assert_eq!(of(Some(&whose("c-1")), &none, None), d);
        assert_eq!(of(Some(&whose("c-0")), &home, None).1, "/h");
        assert_eq!(of(Some(&whose("c-0")), &old, None).0, on("m-e", "w-e"));
        let was = |sid: &str| {
            let mut e = old.clone();
            e.insert("session".into(), sid.into());
            e
        };
        assert_eq!(of(Some(&whose("c-0")), &was("c-0"), None), d);
        assert_eq!(
            of(Some(&whose("c-0")), &was("c-2"), None).0,
            on("m-e", "w-e")
        );
        let asked = |e: &Obj| Place::of(Some(&whose("c-0")), "me", "", e, None, "/cwd").on;
        assert_eq!([asked(&none), asked(&was("c-0"))], [d.0.clone(), d.0]);
        assert_eq!(asked(&was("c-2")), on("m-e", "w-e"));
        // (in no workspace is a word too)
        let out = view(1000.0, json!({"space": "", "folder": "/d"}));
        assert_eq!(of(Some(&out), &old, None).0, on("", ""));
    }
}
