//! The Rust side of `crates/store/tests/real.py` (the example `record_probe`): the record's readings on a record file. Reads {db, calls: [{f, a}]}
//! as JSON on stdin, opens the record as a deck starting on it does, and answers each call on a line of its own, as
//! the JSON the Python writes of the same answer (compared as text).

use std::io::{Read, Write};
use std::path::Path;

use serde_json::{Value, json};
use sturnus_store::py::{dumps, name_of};
use sturnus_store::{Book, nearest, norm};

fn one(b: &Book, f: &str, a: &Value) -> anyhow::Result<Value> {
    let s = |k: &str| a[k].as_str().unwrap_or("");
    let i = |k: &str| a[k].as_i64().unwrap_or(0);
    let x = |k: &str| a[k].as_f64().unwrap_or(0.0);
    let path = |p: Option<std::path::PathBuf>| json!(p.map(|p| p.to_string_lossy().into_owned()));
    Ok(match f {
        "fts" => json!(b.fts),
        "spaces" => json!(b.spaces()?),
        "all" => json!(b.all()?),
        "get" => json!(b.get(s("k"))?),
        "said" => json!(b.said(s("k"), i("limit"), a["talk"].as_bool().unwrap_or(false))?),
        "find" => json!(b.find(s("q"), i("limit"))?),
        "reading" => json!(b.reading(s("path"))?),
        "readings" => Value::Object(b.readings()?),
        "stale" => json!(b.stale()?),
        "said_n" => {
            let (n, paths) = b.said_n(s("k"))?;
            json!([n, paths])
        }
        "said_in" => json!(b.said_in(s("k"), i("seg"))?),
        "asks" => json!(b.asks(s("k"))?),
        "plans" => json!(b.plans()?),
        "reviews" => json!(b.reviews()?),
        "review" => json!(b.review(s("span"), s("key"))?),
        "meta" => json!(b.meta(s("key"), None)?),
        "said_between" => json!(b.said_between(x("since"), x("until"))?),
        "said_tally" => Value::Object(b.said_tally(x("since"), x("until"))?),
        "said_last" => json!(b.said_last(x("since"), x("until"))?),
        "said_quarters" => {
            let mut q = b.said_quarters()?;
            q.sort();
            json!(q)
        }
        "plan_kept" => {
            let mut k: Vec<String> = b.plan_kept(x("since"))?.into_iter().collect();
            k.sort();
            json!(k)
        }
        "pic" => json!(b.pic(s("k"), i("seg"), i("n"), i("i"))?),
        "pic_dir" => path(b.pic_dir(s("k"))),
        "nearest" => json!(nearest(&b.spaces()?, s("folder"))),
        "norm" => json!(norm(s("p"))),
        _ => anyhow::bail!("no such call: {f}"),
    })
}

fn main() -> anyhow::Result<()> {
    let mut input = String::new();
    std::io::stdin().read_to_string(&mut input)?;
    let req: Value = serde_json::from_str(&input)?;
    let b = Book::new(Some(Path::new(req["db"].as_str().unwrap_or(""))))?;
    let out = std::io::stdout();
    let mut out = std::io::BufWriter::new(out.lock());
    for c in req["calls"].as_array().into_iter().flatten() {
        let got = match one(&b, c["f"].as_str().unwrap_or(""), &c["a"]) {
            Ok(v) => v,
            Err(e) => json!({"raised": name_of(&e)}),
        };
        out.write_all(dumps(&got, false).as_bytes())?;
        out.write_all(b"\n")?;
    }
    out.flush()?;
    Ok(())
}
