//! A patch: only what is different in a package (`docs/package.md`, "A patch"), laid over the package it is for; and
//! the part of a package a file of the repository belongs to. Nothing here reads or writes anything.

use std::collections::HashMap;

use serde_json::{Map, Value};

use crate::{FORMAT, LISTS};

/// The format a patch says it is in.
pub const PATCH: &str = "sturnus.package.patch/1";

/// What a list of a patch may hold.
const OPS: [&str; 3] = ["set", "drop", "order"];

/// The most entries one list's `set` or `drop` may have: each is laid over the list by a look along it, and a patch is
/// a change, not a package (the two real packages this was written with have some 50 parts and 130 links).
const ENTRIES_MAX: usize = 400;

/// The id an item is kept by in its list: its own, or a link's made-up one (`"{from}>{to}:{kind}"`).
pub fn item_id(list: &str, item: &Value) -> String {
    let s = |k: &str| item.get(k).and_then(Value::as_str).unwrap_or("");
    if list == "links" {
        format!("{}>{}:{}", s("from"), s("to"), s("kind"))
    } else {
        s("id").to_string()
    }
}

/// Whether an entry of a list's `set` names the item it is for: a text `id` (a link is named another way: `link`).
fn names(e: &Map<String, Value>) -> bool {
    e.get("id")
        .and_then(Value::as_str)
        .is_some_and(|s| !s.is_empty())
}

/// The link an entry of `links.set` is for, as its `from`, `to` and `kind`: named by the three fields, or by an `id`
/// written `from>to:kind` as `drop` and `order` write one (a model asked for a patch names a link so: the id is what it
/// was told a link is called), or by both when they say the same. Err: why it names none, as a fault's end.
fn link(e: &Map<String, Value>) -> Result<[String; 3], &'static str> {
    const NONE: &str = "names no link: it has no `from`, `to` and `kind`";
    let t = |k: &str| e.get(k).and_then(Value::as_str).filter(|s| !s.is_empty());
    // (an id: `from` up to the first `>`, `kind` after the last `:`; an id of a part holds neither sign)
    let by_id = t("id").and_then(|id| {
        let (from, rest) = id.split_once('>')?;
        let (to, kind) = rest.rsplit_once(':')?;
        (!from.is_empty() && !to.is_empty() && !kind.is_empty())
            .then(|| [from.to_string(), to.to_string(), kind.to_string()])
    });
    match by_id {
        Some(named) => {
            for (k, v) in ["from", "to", "kind"].iter().zip(&named) {
                if e.get(*k).is_some_and(|f| f.as_str() != Some(v.as_str())) {
                    return Err("names two links: its `id` is not its `from>to:kind`");
                }
            }
            Ok(named)
        }
        // (an id that is there and is no link's name is not passed over for the three fields)
        None if e.contains_key("id") => Err(NONE),
        None => match (t("from"), t("to"), t("kind")) {
            (Some(f), Some(to), Some(k)) => Ok([f.to_string(), to.to_string(), k.to_string()]),
            _ => Err(NONE),
        },
    }
}

fn texts(v: &Value) -> Option<Vec<&str>> {
    v.as_array()?.iter().map(Value::as_str).collect()
}

/// The faults of a patch's form, each one English sentence (for the agent or the model that wrote it).
fn faults(patch: &Value) -> Vec<String> {
    let Some(p) = patch.as_object() else {
        return vec!["the patch is no object".into()];
    };
    let mut bad = vec![];
    if p.get("format").and_then(Value::as_str) != Some(PATCH) {
        bad.push(format!("`format` is not \"{PATCH}\""));
    }
    for k in p.keys() {
        let k = k.as_str();
        if !["format", "rev", "about", "unsure", "note"].contains(&k) && !LISTS.contains(&k) {
            bad.push(format!("`{k}` is not a part of a patch"));
        }
    }
    if p.get("rev").is_some_and(|r| !r.is_string()) {
        bad.push("`rev` is no text".into());
    }
    if p.get("about").is_some_and(|a| !a.is_object()) {
        bad.push("`about` is no object".into());
    }
    for list in LISTS {
        let Some(l) = p.get(list) else { continue };
        let Some(l) = l.as_object() else {
            bad.push(format!("`{list}` is no object of `set`, `drop`, `order`"));
            continue;
        };
        for k in l.keys() {
            if !OPS.contains(&k.as_str()) {
                bad.push(format!("`{list}.{k}` is none of `set`, `drop`, `order`"));
            }
        }
        for k in ["set", "drop"] {
            if let Some(n) = l.get(k).and_then(Value::as_array).map(Vec::len)
                && n > ENTRIES_MAX
            {
                bad.push(format!(
                    "`{list}.{k}` has {n} entries (at most {ENTRIES_MAX})"
                ));
            }
        }
        if let Some(set) = l.get("set") {
            match set.as_array() {
                None => bad.push(format!("`{list}.set` is no list")),
                Some(set) => {
                    for (i, e) in set.iter().enumerate() {
                        match e.as_object() {
                            None => bad.push(format!("`{list}.set[{i}]` is no object")),
                            Some(e) if list == "links" => {
                                if let Err(why) = link(e) {
                                    bad.push(format!("`links.set[{i}]` {why}"));
                                }
                            }
                            Some(e) if !names(e) => {
                                bad.push(format!("`{list}.set[{i}]` names no item: it has no `id`"))
                            }
                            Some(_) => {}
                        }
                    }
                }
            }
        }
        for k in ["drop", "order"] {
            if l.get(k).is_some_and(|v| texts(v).is_none()) {
                bad.push(format!("`{list}.{k}` is no list of texts"));
            }
        }
    }
    bad
}

/// The id of the item an entry of LIST's `set` is for (a link's: `from>to:kind`, however the entry names it); none for
/// an entry that names no item.
pub fn entry_id(list: &str, entry: &Value) -> Option<String> {
    let e = entry.as_object()?;
    if list == "links" {
        link(e).ok().map(|[f, t, k]| format!("{f}>{t}:{k}"))
    } else {
        names(e).then(|| item_id(list, entry))
    }
}

/// FIELDS laid over the object TO, one by one: a field given as null is taken off, any other replaces what was there
/// whole (a list inside it too).
fn overlay(to: &mut Map<String, Value>, fields: &Map<String, Value>) {
    for (k, v) in fields {
        if v.is_null() {
            to.shift_remove(k);
        } else {
            to.insert(k.clone(), v.clone());
        }
    }
}

/// The package DOC with the patch PATCH laid over it, as "A patch" in the format says: `rev` sets `about.rev`; `about`'s
/// fields are laid over the package's; in each list, an entry of `set` whose id the list has is laid over that item
/// field by field (null takes a field off; a list in it is replaced whole), one with a new id is put at the list's end
/// (a link's entry names it by `from`, `to` and `kind`, or by an `id` written `from>to:kind`, which is not kept);
/// `drop` takes items away by id (a link's id is `from>to:kind`); `order` puts the ids it names first, in its order, and
/// the rest after them in theirs. An id `drop` or `order` names that the list has not is passed over. `unsure` and
/// `note` are no part of a package and are left out. The result says the format written now (`FORMAT`); whether it
/// is a good package is the checker's to say.
///
/// Err: the patch is not as its form says, every fault one English sentence; nothing is applied.
pub fn apply(doc: &Value, patch: &Value) -> Result<Value, Vec<String>> {
    let bad = faults(patch);
    if !bad.is_empty() {
        return Err(bad);
    }
    let p = patch.as_object().cloned().unwrap_or_default();
    let mut d = doc.as_object().cloned().unwrap_or_default();
    d.insert("format".into(), Value::from(FORMAT));
    let rev = p.get("rev").and_then(Value::as_str);
    if rev.is_some() || p.contains_key("about") {
        let mut about = d
            .get("about")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        if let Some(fields) = p.get("about").and_then(Value::as_object) {
            overlay(&mut about, fields);
        }
        if let Some(rev) = rev {
            about.insert("rev".into(), Value::from(rev));
        }
        d.insert("about".into(), Value::Object(about));
    }
    for list in LISTS {
        let Some(ops) = p.get(list).and_then(Value::as_object) else {
            continue;
        };
        let mut items: Vec<Value> = d
            .get(list)
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        for e in ops
            .get("set")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let Some(fields) = e.as_object() else {
                continue;
            };
            // (a link: its three fields written out, however the entry named it; a link keeps no `id`)
            let named;
            let (fields, id) = match list {
                "links" => {
                    let Ok(ends) = link(fields) else {
                        continue;
                    };
                    let mut f = fields.clone();
                    f.shift_remove("id");
                    for (k, v) in ["from", "to", "kind"].iter().zip(&ends) {
                        f.insert((*k).into(), Value::from(v.as_str()));
                    }
                    named = f;
                    (&named, ends[0].clone() + ">" + &ends[1] + ":" + &ends[2])
                }
                _ => (fields, item_id(list, e)),
            };
            match items.iter_mut().find(|x| item_id(list, x) == id) {
                Some(Value::Object(item)) => overlay(item, fields),
                Some(other) => {
                    let mut item = Map::new();
                    overlay(&mut item, fields);
                    *other = Value::Object(item);
                }
                None => {
                    let mut item = Map::new();
                    overlay(&mut item, fields);
                    items.push(Value::Object(item));
                }
            }
        }
        if let Some(drop) = ops.get("drop").and_then(texts) {
            items.retain(|x| !drop.contains(&item_id(list, x).as_str()));
        }
        if let Some(order) = ops.get("order").and_then(texts) {
            // (each id's first place in `order`, found once: a long `order` over a long list is no look along the one
            // for every item of the other)
            let mut first: HashMap<&str, usize> = HashMap::with_capacity(order.len());
            for (i, o) in order.iter().enumerate() {
                first.entry(*o).or_insert(i);
            }
            let place = |x: &Value| {
                first
                    .get(item_id(list, x).as_str())
                    .copied()
                    .unwrap_or(order.len())
            };
            // (a stable sort: the ones not named keep their order, after the named; each item's place asked once)
            items.sort_by_cached_key(place);
        }
        d.insert(list.into(), Value::Array(items));
    }
    Ok(Value::Object(d))
}

/// A place in the repository a part names (its `code`, an entry of its `also`), as a path from the repository's top
/// with no `./` before it and no `/` after it; none for one that is no place in the repository (one that begins with
/// `~` or `/`, or is empty).
fn spot(c: &str) -> Option<&str> {
    let c = c.trim();
    if c.starts_with('~') || c.starts_with('/') {
        return None;
    }
    let mut c = c;
    while let Some(rest) = c.strip_prefix("./") {
        c = rest;
    }
    let c = c.trim_end_matches('/');
    (!c.is_empty() && c != ".").then_some(c)
}

/// The id of the part a file of the repository belongs to: the part whose `code`, or one of whose `also`, is the
/// longest that PATH (a path from the repository's top, as git names it) equals or begins with as a folder
/// (`crates/deck` holds `crates/deck/src/x.rs`, not `crates/deckhand/y.rs`). The same length twice: the part that comes
/// later in `parts` (a nested part is written after the one it is in). None: no part's.
pub fn place(doc: &Value, path: &str) -> Option<String> {
    let mut path = path;
    while let Some(rest) = path.strip_prefix("./") {
        path = rest;
    }
    let mut best: Option<(usize, &str)> = None;
    for p in doc
        .get("parts")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let Some(id) = p.get("id").and_then(Value::as_str) else {
            continue;
        };
        let code = p.get("code").and_then(Value::as_str);
        let also = p
            .get("also")
            .and_then(Value::as_array)
            .into_iter()
            .flatten();
        for c in code.into_iter().chain(also.filter_map(Value::as_str)) {
            let Some(c) = spot(c) else { continue };
            let holds = path == c
                || path
                    .strip_prefix(c)
                    .is_some_and(|rest| rest.starts_with('/'));
            if holds && best.is_none_or(|(n, _)| c.len() >= n) {
                best = Some((c.len(), id));
            }
        }
    }
    best.map(|(_, id)| id.to_string())
}
