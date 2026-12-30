//! The world of one test of the person's tasks (`W`): the list over a record of the test's own, with a clock that is set
//! by hand and a stand-in for what it needs of the deck (`Stand`: the projects, the sessions, what is said to them, the
//! tasks agents noted). Nothing of the machine is read: the record is a file in the test's folder.
#![allow(dead_code)]

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use serde_json::{Map, Value, json};
use sturnus_deck::web::{Asked, Came, Reply, Req};
use sturnus_store::Book;
use sturnus_todo::store::Task;
use sturnus_todo::{Around, No, Noted, Place, Seen, Todo};

/// A mark put into every text that comes from outside: it must reach the page as text.
pub const MARK: &str = "<xss a=\"1\">&'";

/// The project of most tests, one more, and one that was made one with the first.
pub const DEMO: &str = "m-demo";
pub const OTHER: &str = "m-other";
pub const OLD: &str = "m-old";

/// What the list needs of the deck, as the test says it.
#[derive(Default)]
pub struct Stand {
    /// (id, name, folder)
    pub places: Mutex<Vec<(String, String, String)>>,
    /// The sessions that run: (their name, their kept id).
    pub names: Mutex<Vec<(String, String)>>,
    /// What was said to sessions: (kept id, the words, whether they were the deck's).
    pub said: Mutex<Vec<(String, String, bool)>>,
    /// While this is set, no words get to a session, and this is why.
    pub deaf: Mutex<Option<String>>,
    /// So many milliseconds words take to get there.
    pub slow: Mutex<u64>,
    pub noted: Mutex<Vec<(String, Noted)>>,
}

impl Around for Stand {
    fn places(&self) -> Vec<Place> {
        let all = self.places.lock().unwrap();
        all.iter()
            .map(|(id, name, folder)| Place {
                id: id.clone(),
                name: name.clone(),
                folder: folder.clone(),
            })
            .collect()
    }
    fn place(&self, id: &str) -> Option<Place> {
        let id = if id == OLD { DEMO } else { id };
        self.places().into_iter().find(|p| p.id == id)
    }
    fn place_of_folder(&self, folder: &str) -> Option<Place> {
        self.places()
            .into_iter()
            .find(|p| folder == p.folder || folder.starts_with(&format!("{}/", p.folder)))
    }
    fn kept_of(&self, name: &str) -> Option<String> {
        let all = self.names.lock().unwrap();
        all.iter().find(|(n, _)| n == name).map(|x| x.1.clone())
    }
    fn say(&self, kept: &str, text: &str, by_deck: bool) -> Result<(), String> {
        if let Some(why) = self.deaf.lock().unwrap().clone() {
            return Err(why);
        }
        let slow = *self.slow.lock().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(slow));
        let mut said = self.said.lock().unwrap();
        said.push((kept.into(), text.into(), by_deck));
        Ok(())
    }
    fn noted(&self, id: &str) -> Option<Noted> {
        let all = self.noted.lock().unwrap();
        all.iter().find(|(n, _)| n == id).map(|x| x.1.clone())
    }
}

pub struct W {
    pub dir: PathBuf,
    pub book: Arc<Book>,
    pub clock: Arc<Mutex<f64>>,
    pub stand: Arc<Stand>,
    pub t: Todo,
    pub _tmp: tempfile::TempDir,
}

/// A moment by the clock on the wall.
pub fn at(y: i32, m: i32, d: i32, hour: i32, min: i32) -> f64 {
    sturnus_base::py::mktime(y, m, d, hour, min, 0).unwrap()
}

/// Nothing said of what was shown of a task.
pub fn any() -> Seen<'static> {
    Seen::default()
}

/// The web's own way to the list T: what `GET /api/todo…` answers, or the action.
pub fn by_web(t: &Todo, path: &str, body: Option<&Value>) -> Value {
    let req = Req::new(
        if body.is_some() { "POST" } else { "GET" },
        path,
        "127.0.0.1",
        &[],
    );
    let came = Came {
        via: "本机".into(),
        https: false,
    };
    let asked = Asked {
        req: &req,
        came: &came,
        body: body.unwrap_or(&Value::Null),
    };
    if body.is_none() {
        return serde_json::from_slice(&t.answer(&asked).body).unwrap();
    }
    let (ok, mut v) = match t.act(&asked).unwrap() {
        (ok, Reply::Data(d)) => (ok, Value::Object(d)),
        (ok, Reply::Msg(m)) => (ok, json!({"msg": m})),
    };
    v["ok"] = json!(ok);
    v
}

/// OBJECT as the fields of an action.
pub fn f(object: Value) -> Map<String, Value> {
    object.as_object().unwrap().clone()
}

impl W {
    /// A list with nothing on it, at noon of Wednesday, 2026-12-23.
    pub fn new() -> W {
        let tmp = tempfile::tempdir().unwrap();
        let dir = std::fs::canonicalize(tmp.path()).unwrap();
        let book = Arc::new(Book::new(Some(&dir.join("sessions.db"))).unwrap());
        let clock = Arc::new(Mutex::new(at(2026, 12, 23, 12, 0)));
        let stand = Arc::new(Stand::default());
        *stand.places.lock().unwrap() = [
            (DEMO, format!("Demo {MARK}"), "/w/demo"),
            (OTHER, "Other".to_string(), "/w/other"),
        ]
        .map(|(a, b, c)| (a.to_string(), b, c.to_string()))
        .to_vec();
        let c = clock.clone();
        let t = Todo::new(
            book.clone(),
            Arc::new(move || *c.lock().unwrap()),
            stand.clone(),
        )
        .unwrap();
        W {
            dir,
            book,
            clock,
            stand,
            t,
            _tmp: tmp,
        }
    }

    pub fn set_now(&self, t: f64) {
        *self.clock.lock().unwrap() = t;
    }

    pub fn later(&self, s: f64) {
        *self.clock.lock().unwrap() += s;
    }

    /// Another day of December 2026 (past the 31st: of January), at noon.
    pub fn on_day(&self, d: i32) {
        self.set_now(at(2026, 12, d, 12, 0));
    }

    /// The person puts one down; a second goes by, so that the order of two is known.
    pub fn add(&self, object: Value) -> Task {
        let t = self.t.add(&f(object), "").unwrap();
        self.later(1.0);
        t
    }

    pub fn set(&self, id: &str, object: Value) -> Result<Task, No> {
        self.t.set(id, &f(object))
    }

    pub fn view(&self) -> Value {
        self.t.view().unwrap()
    }

    /// The open one ID as the page is given it.
    pub fn row(&self, id: &str) -> Value {
        let v = self.view();
        let rows = v["rows"].as_array().unwrap();
        rows.iter()
            .find(|r| r["id"] == json!(id))
            .cloned()
            .unwrap_or(Value::Null)
    }

    /// The titles on the list AT, in their order.
    pub fn on(&self, at: &str) -> Vec<String> {
        let v = self.view();
        let rows = v["rows"].as_array().unwrap();
        rows.iter()
            .filter(|r| r["at"] == json!(at))
            .map(|r| r["title"].as_str().unwrap().to_string())
            .collect()
    }

    /// The titles of what was done lately, the latest first.
    pub fn done(&self) -> Vec<String> {
        let v = self.view();
        let rows = v["done"].as_array().unwrap();
        rows.iter()
            .map(|r| r["title"].as_str().unwrap().to_string())
            .collect()
    }
}
