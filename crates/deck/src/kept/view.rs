//! The sessions that last as the page lists them, the ones a restart ended, where something was said, and the
//! records that are no sessions of the person's. (`kept_view` 6049, `kept_refresh`, `kept_live`, `kept_page`,
//! `recover_view` 6267, `recover`, `search` 6286, `kept_words` 6369, `subs_out` 6649, `index_loop` 6688.)

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use serde_json::{Value, json};
use sturnus_base::{now, py, py_slice, tx};
use sturnus_store::No;
use sturnus_terms::{attach_words, loc_of};
use sturnus_transcripts::{claude_convs, claude_run, codex_convs, codex_meta, codex_sub, unsaid};

use super::{CURSOR, Keep, rows_at, seg_away, seg_file};
use crate::api::{Done, Obj};
use crate::sessions::{at, has, over, text_at};
use crate::util::{boot_time, needs_person, tilde};
use crate::web::Reply;

/// What a row of the record gives the page's list as it is.
const FIELDS: [&str; 16] = [
    "id", "title", "space", "spaced", "folder", "kind", "name", "branch", "made", "at", "pinned",
    "archived", "state", "note", "nsegs", "nterms",
];

/// `{k: v, …}` as a dict.
pub(crate) fn obj(v: Value) -> Obj {
    match v {
        Value::Object(o) => o,
        _ => Obj::new(),
    }
}

/// Whether the row K of the page's list is in it: not put away, and something was said in it.
pub(crate) fn listed(k: &Obj) -> bool {
    !has(k, "archived") && !has(k, "unsaid")
}

/// Why something asked of the record cannot be, in the person's language. ARGS: the refusal's, its code first.
pub fn kept_words(args: &[String]) -> String {
    let a = args.get(1..).unwrap_or(&[]);
    match args.first().map_or("", String::as_str) {
        "name" => tx("先起个名字", "Give it a name first").into(),
        "there" => tx("已经有这个工作区了", "That workspace is already there").into(),
        "folder" => tx(
            "这个目录不能当工作区的目录",
            "That folder cannot be a workspace’s",
        )
        .into(),
        "taken" if a.len() == 2 => tx(
            &format!("{} 已经在工作区「{}」里了", tilde(&a[0]), a[1]),
            &format!("{} is already in workspace “{}”", tilde(&a[0]), a[1]),
        )
        .into(),
        "taken" => String::new(),
        "space" => tx("没有这个工作区", "No such workspace").into(),
        "place" => tx(
            "这个目录不在这个工作区里",
            "That folder is not in this workspace",
        )
        .into(),
        "session" => tx("找不到这条会话", "Session not found").into(),
        "archive" => tx("先归档，才能删除", "Archive it first, then delete").into(),
        _ => No::new(args.iter().cloned()).to_string(),
    }
}

impl Keep {
    /// On each of PROJECTS, a repository or a folder, the project the record has of it (`api::Kept::projects_view`); and
    /// `was`, the other keys what was noted there may have: the one its folder has while it is no repository, and those of
    /// the path it had when the record first had it (the case of its letters may have been changed since).
    pub fn projects_view(&self, projects: &mut Obj) {
        let record = self.matters.get();
        for p in projects.values_mut().filter_map(Value::as_object_mut) {
            let (key, path) = (text_at(p, "key").to_string(), text_at(p, "path"));
            let mut was = vec![sturnus_mail::key_of("d", path)];
            if let Some(m) = &record {
                was.extend(m.record().scopes_known(path));
            }
            was.sort();
            was.dedup();
            was.retain(|k| *k != key);
            p.insert("was".into(), json!(was));
        }
        let Some(m) = record else { return };
        let roots: Vec<String> = (projects.values())
            .map(|p| py::py_str(py::get(p, "path")))
            .collect();
        let roots: Vec<&str> = roots.iter().map(String::as_str).collect();
        let Ok(of) = m.record().of_roots(&roots) else {
            return;
        };
        for p in projects.values_mut().filter_map(Value::as_object_mut) {
            if let Some(m) = of.get(text_at(p, "path")) {
                p.extend(m.clone());
            }
        }
    }

    /// The sessions that last as the page lists them, each with the row that runs it now: the pinned and the running
    /// ones, and the latest 120 of the rest (all of them, the archived too, are at /api/kept). And the workspaces,
    /// each with its folders, how many sessions it has, and the group most of its running ones are in. A window with
    /// nothing said in it yet (`nothing_said`) is in neither, until something is.
    pub fn kept_view(&self, sessions: &mut [Obj]) -> anyhow::Result<(Vec<Obj>, Vec<Obj>)> {
        let now = now();
        // (a session that lasts -> which of the rows runs it)
        let mut live: HashMap<String, usize> = HashMap::new();
        for (i, s) in sessions.iter().enumerate() {
            let kid = text_at(s, "kept");
            if has(s, "kept")
                && !has(s, "parent_id")
                && !has(s, "hidden")
                && live.get(kid).is_none_or(|j| has(&sessions[*j], "unknown"))
            {
                live.insert(kid.to_string(), i);
            }
        }
        // (which session asked for each one a session had started: said on its row. A record that cannot be read for
        // it just now says nothing of it, and the list is shown all the same)
        let by: HashMap<String, super::StartedBy> = super::by_all(&self.book)
            .unwrap_or_default()
            .into_iter()
            .map(|b| (b.kept.clone(), b))
            .collect();
        // (which matter each one's work is on, as the desk has it, and which session each one goes on from. A record
        // that cannot say just now leaves the rows without it)
        let of = self
            .matters
            .get()
            .and_then(|m| m.record().of_sessions().ok())
            .unwrap_or_default();
        let after = super::after_all(&self.book).unwrap_or_default();
        let moving = self.moving();
        let picks = self.picks();
        let rows = self.book.view_rows()?;
        let titles: HashMap<&str, &str> = rows
            .iter()
            .map(|k| (text_at(k, "id"), text_at(k, "title")))
            .collect();
        let mut out: Vec<Obj> = vec![];
        for k in &rows {
            let k = k.clone();
            let (t, lt) = (at(&k, "term"), at(&k, "last_term"));
            let mut l = live.get(text_at(&k, "id")).copied();
            if l.is_some_and(|i| !py::truthy(t) && !has(&sessions[i], "starting")) {
                l = None; // (stopped a moment ago: what is still seen of it is on its way out)
            }
            let mut v = Obj::new();
            for f in FIELDS {
                v.insert(f.into(), at(&k, f).clone());
            }
            // (a turn of its own ended after the person last had it in front of them: words not read yet. Not while
            // it works on, when the next ones are on their way, nor at a prompt, which says more)
            v.insert("replied".into(), at(&k, "replied").clone());
            v.insert("seen".into(), at(&k, "seen").clone());
            let busy = l.is_some_and(|i| {
                text_at(&sessions[i], "state") == "working" || needs_person(&sessions[i])
            });
            let unseen = py::num0(at(&k, "replied")) > py::num0(at(&k, "seen")) && !busy;
            v.insert("unseen".into(), unseen.into());
            if let Some(i) = l {
                sessions[i].insert("unseen".into(), unseen.into());
            }
            // (one at work, at a prompt, just started, or to go on with another model, is there to be seen)
            let rests = l
                .map(|i| &sessions[i])
                .is_none_or(|l| text_at(l, "state") == "idle" && !busy && !has(l, "starting"));
            let unsaid =
                rests && !moving.contains_key(text_at(&k, "id")) && self.nothing_said(&k)?;
            if unsaid {
                v.insert("unsaid".into(), true.into());
            }
            // (on the row that runs it too: a phone's page lists those)
            if let Some(i) = l
                && (unsaid || has(&sessions[i], "unsaid"))
            {
                sessions[i].insert("unsaid".into(), unsaid.into());
            }
            let l = l.map(|i| &sessions[i]);
            let kind = text_at(&k, "kind");
            let acct = match l.map(|l| at(l, "acct")).filter(|a| py::truthy(a)) {
                Some(a) => a.clone(),
                None if matches!(kind, "claude" | "codex") => kind.into(),
                None => "".into(),
            };
            let term = match t.as_object().filter(|_| py::truthy(t)) {
                Some(t) => {
                    let mut o = Obj::new();
                    for x in ["n", "mux", "grp", "pane", "origin", "began"] {
                        o.insert(x.into(), at(t, x).clone());
                    }
                    Value::Object(o)
                }
                None => t.clone(),
            };
            let ended = match lt.as_object().filter(|_| !py::truthy(t) && py::truthy(lt)) {
                Some(lt) => json!({"at": at(lt, "ended"), "why": at(lt, "why")}),
                None => Value::Null,
            };
            v.insert(
                "live".into(),
                l.map_or(Value::Null, |l| at(l, "id").clone()),
            );
            v.insert(
                "conv".into(),
                at(&k, "seg").get("conv").cloned().unwrap_or(Value::Null),
            );
            v.insert("show".into(), tilde(text_at(&k, "folder")).into());
            v.insert("wt".into(), py::or(at(&k, "wt"), ""));
            v.insert("model".into(), self.accounts.meta_of(&k, l, now));
            v.insert("acct".into(), acct);
            v.insert("term".into(), term);
            v.insert("ended".into(), ended);
            // (only on the row of one a session started: the others' rows are as they always were)
            if let Some(b) = by.get(text_at(&k, "id")) {
                v.insert(
                    "by".into(),
                    json!({"name": b.by, "kept": b.by_kept, "at": b.at, "how": b.how()}),
                );
            }
            // (only on the row of one whose work is on a project, and of one that goes on from another)
            if let Some(m) = of.get(text_at(&k, "id")) {
                v.insert("matter".into(), m.clone());
            }
            // (what it goes on from, while that session is in the record)
            if let Some(a) = after.get(text_at(&k, "id"))
                && let Some(title) = titles.get(a.as_str())
            {
                v.insert("after".into(), json!({"kept": a, "title": title}));
            }
            // (only on the row of one being brought over to another model, or that was a moment ago)
            if let Some(m) = moving.get(text_at(&k, "id")) {
                v.insert("moving".into(), m.clone());
            }
            // (only on the row of one given another model or effort that it has not answered with yet)
            if let Some((kind, p, at_)) = picks.get(text_at(&k, "id"))
                && kind == text_at(&k, "kind")
                && !p.is_empty()
                && py::num0(at(&k, "replied")) <= *at_
            {
                v.insert("next".into(), json!({"model": p.model, "effort": p.effort}));
            }
            out.push(v);
        }
        let mut members: HashMap<&str, Vec<&Obj>> = HashMap::new();
        for row in out.iter().filter(|k| listed(k)) {
            if let Some(space) = at(row, "space").as_str() {
                members.entry(space).or_default().push(row);
            }
        }
        let mut spaces = vec![];
        for sp in self.book.spaces()? {
            let mine = members.remove(text_at(&sp, "id")).unwrap_or_default();
            // (`Counter(…).most_common(1)`: the group most of them are in; of two as often, the one met first)
            let mut groups: Vec<(String, usize)> = vec![];
            for k in &mine {
                let Some(i) = live.get(text_at(k, "id")) else {
                    continue;
                };
                let g = at(&sessions[*i], "loc")
                    .get("session")
                    .filter(|g| py::truthy(g))
                    .map(py::py_str);
                if let Some(g) = g {
                    match groups.iter_mut().find(|(x, _)| *x == g) {
                        Some(e) => e.1 += 1,
                        None => groups.push((g, 1)),
                    }
                }
            }
            let most = groups.iter().map(|(_, n)| *n).max();
            let group = groups
                .iter()
                .find(|(_, n)| Some(*n) == most)
                .map_or("", |(g, _)| g.as_str());
            let places: Vec<Value> = rows_at(&sp, "places")
                .map(|p| {
                    let path = text_at(p, "path");
                    json!({"path": at(p, "path"), "show": tilde(path), "main": at(p, "main"), "there": !sturnus_base::paths::is_shut_real(path) && py::isdir(path)})
                })
                .collect();
            spaces.push(obj(json!({
                "id": at(&sp, "id"), "name": at(&sp, "name"), "grp": at(&sp, "grp"), "archived": at(&sp, "archived"),
                "made": at(&sp, "made"), "group": group, "n": mine.len(),
                "live": mine.iter().filter(|k| has(k, "live")).count(), "places": places,
            })));
        }
        let front = |k: &&Obj| has(k, "pinned") || has(k, "live");
        let shown: Vec<&Obj> = out.iter().filter(|k| listed(k)).collect();
        let list = shown
            .iter()
            .filter(|k| front(k))
            .chain(shown.iter().filter(|k| !front(k)).take(120))
            .map(|k| (*k).clone())
            .collect();
        let by_id = out
            .into_iter()
            .map(|k| (text_at(&k, "id").to_string(), Value::Object(k)))
            .collect();
        *self.kept.write().unwrap_or_else(|e| e.into_inner()) = Arc::new(by_id);
        Ok((list, spaces))
    }

    /// Whether nothing was ever said in the session K (a row of the record): a window of Claude Code's the person
    /// opened by hand, in which they typed nothing but commands it answers alone, if anything. Claude Code names its
    /// conversation as it starts, so the record has a session for it from that moment. One the person started from the
    /// page, named, pinned or put in a workspace is theirs to see from the start; one whose file has gone since left
    /// its title, a line of what it did, or its words here.
    fn nothing_said(&self, k: &Obj) -> anyhow::Result<bool> {
        if text_at(k, "kind") != "claude"
            || ["title", "note", "replied", "pinned", "spaced", "archived"]
                .iter()
                .any(|w| has(k, w))
        {
            return Ok(false);
        }
        let kid = text_at(k, "id");
        let Some(full) = self.book.get(kid)? else {
            return Ok(false);
        };
        let segs: Vec<&Obj> = rows_at(&full, "segs").collect();
        // (the files last: what was copied here says it without them. The only conversation's not there: not written
        // yet; one of several not there held something, for the session to have gone on after it)
        Ok(!segs.is_empty()
            && self.book.said_n(kid)?.0 == 0
            && segs.iter().all(|x| {
                text_at(x, "kind") == "claude"
                    && matches!(text_at(x, "how"), "found" | "clear")
                    && seg_file(x).map_or_else(|| segs.len() == 1 && !seg_away(x), |f| unsaid(&f))
            }))
    }

    /// The page's list, now: after the person's word, not at the next collect.
    pub fn kept_refresh(&self) -> anyhow::Result<()> {
        let everyone = self.sessions.everyone();
        let rows: Vec<Value> = everyone.iter().cloned().map(Value::Object).collect();
        let terms = self.terms.clone();
        let there = move |t: &Obj| terms.there(loc_of(&Value::Object(t.clone())).as_ref());
        self.book.bind(&rows, None, boot_time(), Some(&there))?;
        let mut sessions: Vec<Obj> = everyone.to_vec();
        let (kept, spaces) = self.kept_view(&mut sessions)?;
        // (`l['unseen'] = …` on the rows themselves, as the Python's view sets it)
        for (was, is) in everyone.iter().zip(&sessions) {
            for f in ["unseen", "unsaid"] {
                if at(was, f) != at(is, f) {
                    self.sessions
                        .everyone_update(text_at(is, "id"), obj(json!({f: at(is, f)})));
                }
            }
        }
        self.sessions
            .state_put(obj(json!({"kept": kept, "spaces": spaces})));
        Ok(())
    }

    /// The row that runs a session now, or None.
    pub fn kept_live(&self, kid: &str) -> Option<Obj> {
        let lid = self
            .kept_row(kid)
            .map(|k| at(&k, "live").clone())
            .filter(py::truthy)?;
        self.sessions
            .everyone()
            .iter()
            .find(|s| *at(s, "id") == lid && !over(s))
            .cloned()
    }

    pub fn kept_page(&self, kid: &str) -> anyhow::Result<Option<Obj>> {
        let Some(mut k) = self.book.get(kid)?.filter(|k| !k.is_empty()) else {
            return Ok(None);
        };
        let s = self.kept_live(kid);
        if let Some(terms) = k.get_mut("terms").and_then(Value::as_array_mut) {
            for t in terms {
                let loc = loc_of(t).filter(|_| t.get("ended").is_none_or(Value::is_null));
                let words = loc.map_or(String::new(), |loc| attach_words(&loc));
                if let Some(t) = t.as_object_mut() {
                    t.insert("words".into(), words.into());
                }
            }
        }
        k.insert(
            "live".into(),
            s.map_or(Value::Null, |s| at(&s, "id").clone()),
        );
        k.insert("show".into(), tilde(text_at(&k, "folder")).into());
        // (which project it works for: its page says so, and the list beside it has no row of one that is archived)
        if let Some(m) = self
            .kept_row(kid)
            .map(|row| at(&row, "matter").clone())
            .filter(py::truthy)
        {
            k.insert("matter".into(), m);
        }
        if let Some(failed) = super::setup::said(&self.book, kid)? {
            // (the setup command run before its agent ended with a failure: {cmd, code})
            k.insert("setup".into(), failed);
        }
        Ok(Some(obj(json!({"ok": true, "kept": k}))))
    }

    /// The sessions the last restart of the machine ended, not gone on with since: offered once, to go on together
    /// (not one of Cursor's, which does not go on as one, nor a window in which nothing was said).
    pub fn recover_view(&self, kept: &[Obj]) -> Vec<String> {
        let boot = boot_time();
        if self
            .recovered
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_deref()
            == Some(&(boot as i64).to_string())
        {
            return vec![];
        }
        kept.iter()
            .filter(|k| {
                let ended = at(k, "ended");
                text_at(k, "kind") != CURSOR
                    && !has(k, "archived")
                    && !has(k, "unsaid")
                    && !has(k, "live")
                    && ended.get("why").and_then(Value::as_str) == Some("restart")
                    && py::num0(ended.get("at").unwrap_or(&Value::Null)) > boot - 14.0 * 86400.0
            })
            .map(|k| text_at(k, "id").to_string())
            .collect()
    }

    pub fn recover(&self, b: &Obj) -> anyhow::Result<Done> {
        let kept: Vec<Obj> = self
            .kept_now()
            .values()
            .filter_map(Value::as_object)
            .cloned()
            .collect();
        let ids = self.recover_view(&kept);
        let said = self
            .book
            .meta("recover", Some(&(boot_time() as i64).to_string()))?;
        *self.recovered.lock().unwrap_or_else(|e| e.into_inner()) = said;
        if at(b, "do").as_str() != Some("all") {
            self.kept_refresh()?;
            return Ok((true, Reply::Data(Obj::new())));
        }
        let mut done = 0;
        for kid in &ids {
            if self.launch(kid, "", "", "", false)?.0 {
                done += 1;
            }
        }
        self.kept_refresh()?;
        let left = ids.len() - done;
        let (zh, en) = if left > 0 {
            (
                format!("，{left} 条没开起来"),
                format!(", {left} could not be started"),
            )
        } else {
            (String::new(), String::new())
        };
        let words = tx(
            &format!("继续了 {done} 条会话{zh}"),
            &format!("{done} session(s) going on{en}"),
        )
        .to_string();
        Ok((true, Reply::Msg(words)))
    }

    /// Where something was said, for the page: each hit with its session's title and a line around the words.
    pub fn search(&self, q: &str) -> anyhow::Result<Vec<Value>> {
        let (kept, mut out) = (self.kept_now(), vec![]);
        for h in self.book.find(q, 40)? {
            let Some(k) = kept
                .get(text_at(&h, "kept"))
                .and_then(Value::as_object)
                .filter(|k| !k.is_empty())
            else {
                continue;
            };
            let text = py::split(text_at(&h, "text")).join(" ");
            // (`text.lower().find(q.lower())`: counted in characters, of the text made small)
            let low = py::lower(&text);
            let found = low.find(&py::lower(q)).map(|i| low[..i].chars().count());
            let i = found.map_or(0, |i| i.saturating_sub(40));
            let line = format!(
                "{}{}",
                if i > 0 { "…" } else { "" },
                py_slice(&text, i, i + 160)
            );
            out.push(json!({
                "kept": at(&h, "kept"), "title": py::or(at(k, "title"), at(k, "name").clone()), "who": at(&h, "who"),
                "at": at(&h, "at"), "archived": has(k, "archived"), "line": line,
            }));
        }
        Ok(out)
    }

    /// Sessions in the record that are no sessions of the person's, kept as such before the deck could tell them
    /// apart: taken out of the record (the agents' own files are not touched). A Codex sub-agent's thread: one whose
    /// every conversation is such a thread. A run of Claude Code's with no window (`claude -p`: another program's
    /// call, which Claude Code lists among its live sessions like a person's): one whose every conversation's file
    /// says so, with no title the person gave it and no workspace they put it in.
    /// A thread or a run that kept no conversation (the Codex desktop app's own short runs; a `claude -p` told to
    /// keep none): one the deck came upon by itself (not one started for a session the person made, or handed over
    /// to), with no file ever named for it and none on disk, nothing of it copied here, no title the person gave it
    /// and no workspace they put it in.
    /// A window opened and shut with nothing said in it: Claude Code names its conversation's file as it starts and
    /// writes it at the first word, so such a one has a file named and none on disk. It is told from a conversation
    /// whose file has gone since by having left nothing at all: no title (the person's or a summary's), no line of
    /// what it did or said, nothing copied here. A window whose file holds nothing said is one too (`nothing_said`):
    /// `/model` typed in it is enough for the file to be written.
    /// Only one that is not running and not pinned. Returns how many.
    pub fn subs_out(&self) -> anyhow::Result<usize> {
        let own_entry = |e: &str| sturnus_mail::own_entry(Some(&Value::String(e.into())));
        let mut n = 0;
        for k in self.book.all()? {
            let (kind, kid) = (text_at(&k, "kind"), text_at(&k, "id"));
            if !matches!(kind, "codex" | "claude") || has(&k, "pinned") || has(&k, "term") {
                continue;
            }
            let segs: Vec<Obj> = if at(&k, "nsegs").as_i64() == Some(1) {
                at(&k, "seg").as_object().cloned().into_iter().collect()
            } else {
                self.book
                    .get(kid)?
                    .map(|full| rows_at(&full, "segs").cloned().collect())
                    .unwrap_or_default()
            };
            if segs.is_empty() || segs.iter().any(|x| text_at(x, "kind") != kind) {
                continue;
            }
            let files: Vec<String> = segs
                .iter()
                .map(|x| seg_file(x).unwrap_or_default())
                .collect();
            // (the person's own word on it: its workspace, its title)
            let word =
                has(&k, "spaced") || (has(&k, "titled") && at(&k, "title") != at(&k, "name"));
            let subs = if kind == "codex" {
                files.iter().all(|f| codex_sub(&codex_meta(f)).is_some())
            } else {
                !word && files.iter().all(|f| claude_run(f, &own_entry))
            };
            // (it left no title and no line, and went on after no other conversation: nothing was said in it)
            let silent = !has(&k, "title") && !has(&k, "note") && segs.len() == 1;
            let bare = !has(&k, "replied")
                && !files.iter().any(|f| !f.is_empty())
                && !segs.iter().any(seg_away)
                && (silent || !segs.iter().any(|x| has(x, "path")))
                && segs
                    .iter()
                    .all(|x| matches!(text_at(x, "how"), "found" | "clear"))
                && !word
                && self.book.said_n(kid)?.0 == 0;
            if subs || bare || self.nothing_said(&k)? {
                // (`with contextlib.suppress(K.No)`: a refusal of the record's leaves that one as it is. One taken out
                // for having nothing said in it is not marked: found to hold words later, it is listed again)
                let gone =
                    self.book
                        .set(kid, &json!({"archived": true}))
                        .and_then(|()| match subs {
                            true => sturnus_store::Book::drop(&self.book, kid),
                            false => self.book.let_go(kid),
                        });
                match gone {
                    Ok(()) => n += 1,
                    Err(e) if e.downcast_ref::<No>().is_some() => {}
                    Err(e) => return Err(e),
                }
            }
        }
        if n > 0 {
            self.sessions.note(
                tx(
                    &format!("{n} 条记录不是你的会话（别的程序在后台调用 Claude Code 的运行、Codex 的子 agent 线程、不留对话的临时线程，或开了又关、一句话没说的窗口），已从会话列表里拿掉"),
                    &format!("{n} record(s) that were no sessions of yours (other programs' runs of Claude Code with no window, Codex sub-agent threads, short-lived threads that keep no conversation, or windows shut with nothing said) were taken out of the sessions"),
                ),
                true,
            );
            self.kept_refresh()?;
        }
        Ok(n)
    }

    /// One pass of `index_loop`: "The conversations on disk, looked through now and then: one no session has yet
    /// becomes a stopped session." What fails is said on the page; the next pass is ten minutes on.
    pub fn index_pass(&self) -> f64 {
        let pass = || -> anyhow::Result<()> {
            let known: HashSet<(String, String)> = self.book.read(|c| {
                let mut st =
                    c.prepare("SELECT kind, conv FROM segs UNION SELECT kind, conv FROM dropped")?;
                let rows =
                    st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
                Ok(rows.collect::<rusqlite::Result<HashSet<_>>>()?)
            })?;
            let mut convs = claude_convs(&known);
            convs.extend(codex_convs(&known)?);
            let convs: Vec<Value> = convs.into_iter().map(Value::Object).collect();
            self.book.learn(&convs, None)?;
            self.subs_out()?;
            Ok(())
        };
        if let Err(e) = pass() {
            let e = crate::util::repr_of(&e);
            self.sessions.note(
                tx(
                    &format!("读磁盘上的旧对话出错：{e}"),
                    &format!("Reading the conversations on disk failed: {e}"),
                ),
                false,
            );
        }
        600.0
    }
}
