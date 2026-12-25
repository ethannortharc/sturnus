//! The documents the person lists for a project (brief 69), as the project's page has them: `GET /api/material?id=ID`
//! and the action `material`. Only the page writes the list: what stands on it is told to every later session of the
//! project as the person's word, so no command of a session's and no file of the mail home leads here.

use serde_json::{Map, Value, json};
use sturnus_base::tx;

use super::Keep;
use super::view::obj;
use crate::api::{Done, Obj};
use crate::material::{
    LINK_MOST, Listed, Lists, MOST, Material, On, WHAT_MOST, clean_link, clean_what, has_link,
};
use crate::prefs::{self, Projects};
use crate::sessions::text_at;
use crate::web::Reply;

/// Why a change was not made: in words; and, where the page had another list before it than there is, what there is.
struct No(String, Option<Obj>);

impl No {
    fn new(zh: &str, en: &str) -> No {
        No(tx(zh, en).to_string(), None)
    }
}

/// The list of a project as the page has it: `{id, ids, folder, most, what_most, list: [{link, what, kind, name, of, on}]}`.
/// IDS: the ids the project goes by, more than one where projects were made one, whose LISTS these are. FOLDER: whether
/// it has a folder of its own, by which its sessions are told of the list. ON: the ids of those on whose lists a link
/// stands.
fn view(now: &Projects, ids: &[String], lists: &Lists) -> Obj {
    let list: Vec<Value> = (lists.all().iter())
        .map(|l| {
            let mut v = l.line.shown();
            v["on"] = json!(l.ids());
            v
        })
        .collect();
    obj(json!({
        "id": ids[0],
        "ids": ids,
        "folder": !now.folders(ids).is_empty(),
        "most": MOST,
        "what_most": WHAT_MOST,
        "list": list,
    }))
}

impl Keep {
    /// A project's material: `{ok, …}` and what `view` says. None for no project.
    pub fn material(&self, id: &str) -> Option<Value> {
        let rec = self.matters.get()?.record();
        let now = Projects::of(&rec).ok()?;
        let ids = now.ids(id);
        if !now.has(&ids[0]) {
            return None;
        }
        let prefs = self.cfg.get("prefs");
        let none = Obj::new();
        let projects = prefs["projects"].as_object().unwrap_or(&none);
        let mut v = view(&now, &ids, &prefs::lists(projects, &ids));
        v.insert("ok".into(), true.into());
        Some(v.into())
    }

    /// The action `material`, each `do` with the project's `id`. `put`: a line, `link` and `what`; a change of one with
    /// `was`, its link; one that was taken away meanwhile, put again where it stood, with its `at` and `on`. `drop`: the
    /// line `link` taken away. Of a line that is changed or taken away the page says what it showed: `had`, its words,
    /// and `on` as `view` gave it: where that is not what there is now, or is not said, nothing is done, and it is told.
    /// `put` with `back`: what `drop` answered as `gone`, put back.
    ///
    /// Answers with the list as it is then, and `kept`: the link of what was put; or `gone`: what was taken away,
    /// `{link, what, at, on: [{id, at, row}], all, of}`: every row the link stood in, as it was written; how many lines
    /// there were, of which projects; and with `back`, `to`: what the projects are called it went to that are parted
    /// from this one since. What is looked at here is what is changed: two pages at once are one after the other
    /// (`prefs::tell`).
    pub(crate) fn material_act(&self, b: &Obj) -> anyhow::Result<Done> {
        let id = text_at(b, "id");
        let nobody = || No::new("没有这个项目", "No such project");
        let done = match self.matters.get() {
            Some(m) => prefs::tell(&self.cfg, &m.record(), |projects, now| {
                let ids = now.ids(id);
                if !now.has(&ids[0]) {
                    return Err(nobody());
                }
                // (a session's start knows its project by its folders: a list for one without would never be told)
                if now.folders(&ids).is_empty() {
                    return Err(No::new(
                        "这个项目没有自己的文件夹，它的会话读不到这些",
                        "This project has no folder of its own, so its sessions would not be told of them",
                    ));
                }
                let sound = |projects: &Map<String, Value>, ids: &[String]| {
                    prefs::read_here(&self.cfg, projects, ids, "material")
                        .map_err(|e| No(e.to_string(), None))
                };
                sound(projects, &ids)?;
                let mut lists = prefs::lists(projects, &ids);
                let more = match text_at(b, "do") {
                    "put" if b.get("back") == Some(&Value::Bool(true)) => {
                        let more = back(b, now, &ids, projects, &sound)?;
                        lists = prefs::lists(projects, &ids);
                        more
                    }
                    "put" => put(b, now, &ids, &mut lists)?,
                    "drop" => drop(b, now, &ids, &mut lists)?,
                    other => {
                        return Err(No::new(
                            &format!("不认识的操作 {other}"),
                            &format!("Unknown action {other}"),
                        ));
                    }
                };
                prefs::put_lists(projects, &lists);
                let mut v = view(now, &ids, &lists);
                v.extend(more);
                Ok(v)
            })?,
            None => Err(nobody()),
        };
        Ok(match done {
            Ok(v) => (true, Reply::Data(v)),
            Err(No(msg, None)) => (false, Reply::Msg(msg)),
            Err(No(msg, Some(mut v))) => {
                v.insert("msg".into(), msg.into());
                (false, Reply::Data(v))
            }
        })
    }
}

/// That a line the page had is on the list no more, with the list as it is.
fn away(now: &Projects, ids: &[String], lists: &Lists) -> No {
    let No(msg, _) = No::new("这一条已经不在了", "This line is no longer there");
    No(msg, Some(view(now, ids, lists)))
}

/// That the link is on the list.
fn there() -> No {
    No::new("这个链接已经在列表里了", "This link is on the list already")
}

/// That there is no room for one more.
fn full() -> No {
    No::new(
        &format!("一个项目最多 {MOST} 条：先移除一条"),
        &format!("A project has {MOST} at most: remove one first"),
    )
}

/// That projects were made one or parted since the page had the list, with the list as it is.
fn regrouped(now: &Projects, ids: &[String], lists: &Lists) -> No {
    let No(msg, _) = No::new(
        "合在一起的项目刚在别处变了：看一眼再点一次",
        "The projects made one with this were just changed elsewhere: look again, then press once more",
    );
    No(msg, Some(view(now, ids, lists)))
}

/// The ids the page says a line stands on the lists of (`on`), as it had it. Never taken for some where it does not say.
fn on_of(b: &Obj) -> Option<Vec<&str>> {
    let on = b.get("on")?.as_array()?;
    on.iter().map(Value::as_str).collect()
}

/// Whether the line L is still what the page showed as the person pressed (`had`, `on`). Another page may have written
/// other words there meanwhile, or projects been made one or parted: neither is changed or taken away unseen.
fn as_shown(b: &Obj, now: &Projects, ids: &[String], lists: &Lists, l: &Listed) -> Result<(), No> {
    let what = &l.line.what;
    if b.get("had").and_then(Value::as_str) != Some(what) {
        let No(msg, _) = No::new(
            &format!("这一条刚在别处改成了「{what}」"),
            &format!("This line was just changed elsewhere: it now says “{what}”"),
        );
        return Err(No(msg, Some(view(now, ids, lists))));
    }
    let (on, is) = (on_of(b).unwrap_or_default(), l.ids());
    if on.len() != is.len() || !is.iter().all(|id| on.contains(id)) {
        return Err(regrouped(now, ids, lists));
    }
    Ok(())
}

fn put(b: &Obj, now: &Projects, ids: &[String], lists: &mut Lists) -> Result<Obj, No> {
    let all = lists.all();
    let of = |link: &str| all.iter().find(|l| l.line.link == link);
    let was = text_at(b, "was");
    let old = of(was);
    if !was.is_empty() && old.is_none() {
        return Err(away(now, ids, lists));
    }
    let Some(link) = clean_link(text_at(b, "link")) else {
        return Err(No::new(
            &format!(
                "要一个完整的网址，以 http:// 或 https:// 开头，不带用户名和密码，最多 {LINK_MOST} 个字符"
            ),
            &format!(
                "A whole address is wanted, beginning with http:// or https://, with no name and password in it, {LINK_MOST} characters at most"
            ),
        ));
    };
    let Some(what) = clean_what(text_at(b, "what")) else {
        return Err(No::new(
            &format!("写一句它是什么，最多 {WHAT_MOST} 个字"),
            &format!("Say in one line what it is, {WHAT_MOST} characters at most"),
        ));
    };
    if link != was && of(&link).is_some() {
        return Err(there());
    }
    let new = Material { link, what };
    let kept = obj(json!({"kept": new.link}));
    let Some(old) = old else {
        if all.len() >= MOST {
            return Err(full());
        }
        // (one that was taken away elsewhere while it was being changed goes where it stood, on the lists it stood on,
        // and on no other's where one of them is parted from this one by now; a new one is the project's own)
        let on: Vec<String> = match on_of(b) {
            Some(on) if !on.is_empty() => {
                if !on.iter().all(|x| ids.iter().any(|id| id == x)) {
                    return Err(regrouped(now, ids, lists));
                }
                on.into_iter().map(String::from).collect()
            }
            _ => vec![now.own(ids)],
        };
        let at = b.get("at").and_then(Value::as_u64);
        lists.put(&new, &on, at.map_or(usize::MAX, |i| i as usize));
        return Ok(kept);
    };
    // (what it says already: nothing to do, whoever wrote it)
    if old.line == new && b.contains_key("had") {
        return Ok(kept);
    }
    as_shown(b, now, ids, lists, old)?;
    lists.change(&old.line, &new);
    Ok(kept)
}

fn drop(b: &Obj, now: &Projects, ids: &[String], lists: &mut Lists) -> Result<Obj, No> {
    let (link, all) = (text_at(b, "link"), lists.all());
    let Some(at) = all.iter().position(|l| l.line.link == link) else {
        return Err(away(now, ids, lists));
    };
    let l = &all[at];
    as_shown(b, now, ids, lists, l)?;
    lists.drop(link);
    let on: Vec<Value> = (l.on.iter())
        .map(|o| json!({"id": o.id, "at": o.at, "row": o.row}))
        .collect();
    let gone = json!({"link": l.line.link, "what": l.line.what, "at": at, "on": on, "all": all.len(), "of": ids});
    Ok(obj(json!({"gone": gone})))
}

/// What `drop` took away put back on each list it was taken from, as it was there: also on that of a project that was
/// parted from this one since, and never on another's in its place. All of it, or nothing: where one of these lists has
/// the link again, in whatever words, that is told, and there is still all of it to put back. (Another's list may have
/// it: each says its own.) SOUND: `prefs::read_here`.
fn back(
    b: &Obj,
    now: &Projects,
    ids: &[String],
    projects: &mut Map<String, Value>,
    sound: &impl Fn(&Map<String, Value>, &[String]) -> Result<(), No>,
) -> Result<Obj, No> {
    let link = clean_link(text_at(b, "link"));
    let on: Option<Vec<On>> = b.get("on").and_then(Value::as_array).and_then(|on| {
        let on = on.iter().map(|o| {
            Some(On {
                id: o.get("id")?.as_str()?.to_string(),
                at: o.get("at")?.as_u64()? as usize,
                row: o.get("row")?.clone(),
            })
        });
        on.collect()
    });
    let rows_of =
        |link: &str, on: &[On]| !on.is_empty() && on.iter().all(|o| has_link(&o.row, link));
    let (link, on) = match (link, on) {
        (Some(link), Some(on)) if rows_of(&link, &on) => (link, on),
        _ => return Err(No::new("没有可以放回去的", "There is nothing to put back")),
    };
    if on.iter().any(|o| !now.has(&o.id)) {
        return Err(No::new(
            "它原来所在的项目已经没有了，放不回去",
            "The project it was listed for is no longer there, so it cannot be put back",
        ));
    }
    let mut ones: Vec<Vec<String>> = vec![];
    for o in &on {
        if !ones.iter().any(|ids| ids.contains(&o.id)) {
            ones.push(now.ids(&o.id));
        }
    }
    let mut to = vec![];
    for one in ones {
        sound(projects, &one)?;
        let mut lists = prefs::lists(projects, &one);
        let mut there_again = (lists.0.iter()).filter(|(id, _)| on.iter().any(|o| o.id == *id));
        if there_again.any(|(_, rows)| rows.iter().any(|row| has_link(row, &link))) {
            if one[0] == ids[0] {
                return Err(there());
            }
            let title = now.title(&one[0]);
            return Err(No::new(
                &format!("项目「{title}」的资料里又有这个链接了，所以没有放回去"),
                &format!(
                    "The material of the project {title} has this link again, so nothing was put back"
                ),
            ));
        }
        lists.back(&on);
        // (projects made one may have more lines than one may: as many as there were there may be again, but not the
        // more for those that came meanwhile)
        let before = match b.get("of") {
            Some(of) if *of == json!(one) => b.get("all").and_then(Value::as_u64).unwrap_or(0),
            _ => 0,
        };
        if lists.all().len() > MOST.max(before as usize) {
            return Err(full());
        }
        prefs::put_lists(projects, &lists);
        if one[0] != ids[0] {
            to.push(now.title(&one[0]));
        }
    }
    Ok(obj(json!({"kept": link, "to": to})))
}
