//! Cursor's chats: the store a window holds open, and its messages; its transcript file's lines made the same.

use std::sync::LazyLock;

use regex::Regex;
use rusqlite::types::Value as Sql;
use rusqlite::{Connection, OpenFlags};
use serde_json::Value;

use crate::items::text_of;
use crate::py::{Obj, S, at, dumps, loads, loads_bytes};

/// The chat a Cursor window shows: the store it holds open. PROC_FILES is amail's `proc_files` (the paths of the
/// files a process holds open).
pub fn cursor_chat(pid: i64, proc_files: &dyn Fn(i64) -> Vec<String>) -> Option<String> {
    proc_files(pid)
        .into_iter()
        .find(|p| p.ends_with("/store.db") && p.contains("/.cursor/chats/"))
}

static USER_QUERY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(r"(?s)<user_query>[{S}]*(.*?)[{S}]*</user_query>")).unwrap()
});

/// A Cursor message, from its chat store or its transcript file, as {role, content}: a person's words without the
/// wrappers Cursor puts around them, and what Cursor itself tells the agent left out.
pub fn cursor_message(d: &Obj) -> Obj {
    // (the transcript file nests it: {role, message: {content}})
    let content = match at(d, "message") {
        Value::Object(m) => at(m, "content").clone(),
        _ => at(d, "content").clone(),
    };
    let mut out = Obj::new();
    out.insert("role".into(), at(d, "role").clone());
    out.insert("content".into(), content);
    if at(&out, "role").as_str() == Some("user") {
        let (t, _) = text_of(at(&out, "content"));
        let q = USER_QUERY
            .captures(&t)
            .map(|q| q[1].to_owned())
            .unwrap_or_default();
        out.insert("content".into(), q.into());
    }
    out
}

/// A Cursor transcript file's lines (the transcript_path its hooks give) as its chat store's messages.
pub fn cursor_lines(lines: &[String]) -> Vec<String> {
    let mut out = vec![];
    for line in lines {
        let Some(Value::Object(d)) = loads(line) else {
            continue;
        };
        // (not its {"type": "turn_ended"} marks)
        if crate::py::truthy(at(&d, "role")) {
            out.push(dumps(&Value::Object(cursor_message(&d))));
        }
    }
    out
}

/// A JSON value bound as Python's sqlite3 binds it; None for what it cannot bind (a list, a dict).
fn bind(v: &Value) -> Option<Sql> {
    Some(match v {
        Value::Null => Sql::Null,
        Value::Bool(b) => Sql::Integer(*b as i64),
        Value::Number(n) => match n.as_i64() {
            Some(i) => Sql::Integer(i),
            None if n.is_u64() => return None, // (too large for SQLite's integer: Python raises)
            None => Sql::Real(n.as_f64()?),
        },
        Value::String(s) => Sql::Text(s.clone()),
        _ => return None,
    })
}

/// One value of one row: None when there is no row; Err for anything that went wrong (text that is no UTF-8 among
/// it: Python's sqlite3 raises on that too).
fn one(db: &Connection, sql: &str, arg: Option<Sql>) -> Result<Option<Sql>, ()> {
    let cell = |r: &rusqlite::Row| -> rusqlite::Result<Option<Sql>> {
        use rusqlite::types::ValueRef;
        Ok(match r.get_ref(0)? {
            ValueRef::Null => Some(Sql::Null),
            ValueRef::Integer(i) => Some(Sql::Integer(i)),
            ValueRef::Real(f) => Some(Sql::Real(f)),
            ValueRef::Text(t) => std::str::from_utf8(t).ok().map(|t| Sql::Text(t.to_owned())),
            ValueRef::Blob(b) => Some(Sql::Blob(b.to_vec())),
        })
    };
    let r = match arg {
        Some(a) => db.query_row(sql, [a], cell),
        None => db.query_row(sql, [], cell),
    };
    match r {
        Ok(Some(v)) => Ok(Some(v)),
        Ok(None) => Err(()),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(_) => Err(()),
    }
}

fn lower_hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// A Cursor chat's messages {role, content}, in order (its latest root lists them by id).
pub fn cursor_messages(path: &str) -> Vec<Obj> {
    let read = || -> Option<Vec<Obj>> {
        let flags = OpenFlags::SQLITE_OPEN_READ_ONLY
            | OpenFlags::SQLITE_OPEN_URI
            | OpenFlags::SQLITE_OPEN_NO_MUTEX;
        let db = Connection::open_with_flags(format!("file:{path}?mode=ro"), flags).ok()?;
        let Some(Sql::Text(hex)) = one(&db, "select value from meta where key='0'", None).ok()?
        else {
            return None;
        };
        let meta = loads_bytes(&crate::py::fromhex(&hex)?)?;
        let id = bind(meta.as_object()?.get("latestRootBlobId")?)?;
        let Some(Sql::Blob(root)) = one(&db, "select data from blobs where id=?", Some(id)).ok()?
        else {
            return None;
        };
        let mut out = vec![];
        let mut at = 0;
        // ponytail: ids read as 32-byte fields, not a protobuf parse
        while let Some(i) = root[at..].windows(2).position(|w| w == b"\x0a\x20") {
            let end = at + i + 2;
            let id = lower_hex(&root[end..(end + 32).min(root.len())]);
            match one(
                &db,
                "select data from blobs where id=?",
                Some(Sql::Text(id)),
            )
            .ok()?
            {
                None | Some(Sql::Text(_)) => {}
                Some(Sql::Blob(b)) if b.first() == Some(&b'{') => {
                    out.push(loads_bytes(&b)?.as_object()?.clone())
                }
                Some(Sql::Blob(_)) => {}
                Some(_) => return None, // (a value that cannot be cut: the Python raises, and has no messages)
            }
            at = end;
        }
        Some(out)
    };
    read().map_or(vec![], |out| out.iter().map(cursor_message).collect())
}
