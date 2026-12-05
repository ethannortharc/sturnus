//! The rows of SQLite as the Python's sqlite3 gives them, how its values are bound, and which of Python's exceptions
//! an error of SQLite is (and with it the name and words of any error, as a page or a log is told of it). What else
//! the Python does without saying is `sturnus_base::py`, given on from here.

use rusqlite::types::{ToSqlOutput, Value as SqlValue, ValueRef};
use rusqlite::{Connection, Params, ToSql};
use serde_json::{Map, Number, Value};

pub use sturnus_base::py::*;

// ---------- rows of SQLite, as sqlite3 with row_factory = sqlite3.Row gives them ----------

/// A value of the record as Python's sqlite3 gives it: INTEGER an int, REAL a float, TEXT a str (UTF-8, else an
/// error, as Python's), BLOB (no table here has one) a list of its bytes.
pub fn value(v: ValueRef<'_>) -> rusqlite::Result<Value> {
    Ok(match v {
        ValueRef::Null => Value::Null,
        ValueRef::Integer(i) => i.into(),
        ValueRef::Real(f) => Number::from_f64(f).map_or(Value::Null, Value::Number),
        ValueRef::Text(t) => Value::String(std::str::from_utf8(t)?.to_string()),
        ValueRef::Blob(b) => Value::Array(b.iter().map(|x| Value::from(*x)).collect()),
    })
}

/// `dict(row)`: each column by its name, in order (of two columns of one name, the first, as `row[name]` gives).
pub fn dict(r: &rusqlite::Row<'_>) -> rusqlite::Result<Row> {
    let st: &rusqlite::Statement<'_> = r.as_ref();
    let mut m = Map::new();
    for i in 0..st.column_count() {
        let name = st.column_name(i)?.to_string();
        if !m.contains_key(&name) {
            m.insert(name, value(r.get_ref(i)?)?);
        }
    }
    Ok(m)
}

/// `[dict(r) for r in c.execute(sql, params)]`.
pub fn dicts<P: Params>(c: &Connection, sql: &str, params: P) -> anyhow::Result<Vec<Row>> {
    let mut st = c.prepare(sql)?;
    let rows = st
        .query_map(params, dict)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

/// `c.execute(sql, params).fetchone()`, as a dict.
pub fn one<P: Params>(c: &Connection, sql: &str, params: P) -> anyhow::Result<Option<Row>> {
    let mut st = c.prepare(sql)?;
    let mut rows = st.query(params)?;
    Ok(match rows.next()? {
        Some(r) => Some(dict(r)?),
        None => None,
    })
}

/// A value bound to a statement as Python's sqlite3 binds it: None NULL, a bool or an int INTEGER, a float REAL, a str
/// TEXT; a list or a dict is refused (Python: "unsupported type").
pub struct Arg<'a>(pub &'a Value);

impl ToSql for Arg<'_> {
    fn to_sql(&self) -> rusqlite::Result<ToSqlOutput<'_>> {
        Ok(match self.0 {
            Value::Null => ToSqlOutput::Owned(SqlValue::Null),
            Value::Bool(b) => ToSqlOutput::Owned(SqlValue::Integer(i64::from(*b))),
            Value::Number(n) => match (n.as_i64(), n.as_f64()) {
                (Some(i), _) => ToSqlOutput::Owned(SqlValue::Integer(i)),
                (None, Some(f)) if n.is_f64() => ToSqlOutput::Owned(SqlValue::Real(f)),
                _ => {
                    return Err(rusqlite::Error::ToSqlConversionFailure(
                        "Python int too large to convert to SQLite INTEGER".into(),
                    ));
                }
            },
            Value::String(s) => ToSqlOutput::Borrowed(ValueRef::Text(s.as_bytes())),
            _ => {
                return Err(rusqlite::Error::ToSqlConversionFailure(
                    "Error binding parameter - probably unsupported type".into(),
                ));
            }
        })
    }
}

/// Whether an error of SQLite is what Python's sqlite3 raises as OperationalError (SQLITE_ERROR, BUSY, LOCKED, …).
pub fn operational(e: &rusqlite::Error) -> bool {
    use rusqlite::ErrorCode::*;
    matches!(
        e.sqlite_error_code(),
        Some(
            Unknown
                | PermissionDenied
                | OperationAborted
                | DatabaseBusy
                | DatabaseLocked
                | ReadOnly
                | OperationInterrupted
                | SystemIoFailure
                | DiskFull
                | CannotOpen
                | FileLockingProtocolFailed
                | SchemaChanged
        )
    )
}

// ---------- an error, as the page is told of it ----------

/// The exception Python's sqlite3 raises for an error of SQLite: OperationalError (busy, locked, read only, …),
/// IntegrityError (a constraint), else DatabaseError.
pub fn sqlite_name(e: &rusqlite::Error) -> &'static str {
    if operational(e) {
        "OperationalError"
    } else if e.sqlite_error_code() == Some(rusqlite::ErrorCode::ConstraintViolation) {
        "IntegrityError"
    } else {
        "DatabaseError"
    }
}

/// `f'{type(e).__name__}: {e}'`. An error that says which exception the Python would have raised (a `Raised`, from
/// here or from a closure given to a crate) is named by it; one of SQLite by what Python's sqlite3 raises for it;
/// any other is named RuntimeError, as the deck's `ask_model` raises when a model fails.
pub fn shown(e: &anyhow::Error) -> String {
    if let Some(r) = e.chain().find_map(|c| c.downcast_ref::<Raised>()) {
        return format!("{}: {}", r.kind, r.text);
    }
    if let Some(q) = e.chain().find_map(|c| c.downcast_ref::<rusqlite::Error>()) {
        return format!("{}: {q}", sqlite_name(q));
    }
    format!("RuntimeError: {e}")
}

/// `type(e).__name__` of an error: the class the Python would have raised it as, as far as it can be told (an error
/// of the system the OSError its number makes it: FileNotFoundError, PermissionError, …; JSON that could not be read
/// a JSONDecodeError, anything else Exception).
pub fn name_of(e: &anyhow::Error) -> String {
    if let Some(r) = e.downcast_ref::<Raised>() {
        return r.kind.clone();
    }
    if let Some(e) = e.downcast_ref::<rusqlite::Error>() {
        return sqlite_name(e).into();
    }
    if let Some(io) = e.downcast_ref::<std::io::Error>() {
        return os_error_kind(io).into();
    }
    if e.downcast_ref::<serde_json::Error>().is_some() {
        return "JSONDecodeError".into();
    }
    "Exception".into()
}

/// `f'{type(e).__name__}: {e}'`, by `name_of` and `str_of`.
pub fn described(e: &anyhow::Error) -> String {
    format!("{}: {}", name_of(e), str_of(e))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_error_is_named_as_python_names_it() {
        let busy = rusqlite::Error::SqliteFailure(
            rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_BUSY),
            Some("database is locked".into()),
        );
        let unique = rusqlite::Error::SqliteFailure(
            rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_CONSTRAINT_UNIQUE),
            Some("UNIQUE constraint failed: t.id".into()),
        );
        let corrupt = rusqlite::Error::SqliteFailure(
            rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_CORRUPT),
            Some("database disk image is malformed".into()),
        );
        assert_eq!(shown(&busy.into()), "OperationalError: database is locked");
        assert_eq!(name_of(&unique.into()), "IntegrityError");
        assert_eq!(
            described(&corrupt.into()),
            "DatabaseError: database disk image is malformed"
        );
        assert_eq!(shown(&raise("KeyError", "'x'")), "KeyError: 'x'");
        assert_eq!(shown(&anyhow::anyhow!("exit 1")), "RuntimeError: exit 1");
        let io = anyhow::Error::from(std::io::Error::from_raw_os_error(2));
        assert_eq!(
            described(&io),
            "FileNotFoundError: [Errno 2] No such file or directory"
        );
        let io = anyhow::Error::from(std::io::Error::from_raw_os_error(5));
        assert_eq!(described(&io), "OSError: [Errno 5] Input/output error");
        assert_eq!(described(&anyhow::anyhow!("x")), "Exception: x");
    }
}
