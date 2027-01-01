//! What is read: everything counted in one reading, a matter's way, the desk, the words, a matter opened.

use std::collections::{HashMap, HashSet};

use anyhow::Result;
use rusqlite::{Connection, params, params_from_iter};
use serde_json::{Map, Value, json};
use sturnus_store::py::{Arg, Row, dicts, one};

use super::{Matters, Rows, Scoped, among, at, unsaid};
use crate::py::{basename, clipv, get, int, items, lower, num0, or, pylen, sha1_hex, text, truthy};
use crate::words::Counter;
use crate::{ACTIVE, STAGES, day_start, day_starts};

/// (kept id -> matter by its last word, the sessions with words gone through, the sessions placed whole)
pub(crate) type Of = (
    Map<String, Value>,
    HashSet<String>,
    HashMap<String, (String, String)>,
);

/// Everything counted that the views are made of, in one reading (`gather`'s dict): the matters with their names and
/// workspaces, each session's matter (the project its steps touched most), and each matter's words (how many, the
/// last one's time).
#[derive(Debug, Clone)]
pub struct Gathered {
    pub rows: Rows,
    /// (kept id -> its row)
    pub kept: Map<String, Value>,
    /// (kept id -> its matter)
    pub of: Map<String, Value>,
    /// (matter -> {n, at, since, last})
    pub tally: Map<String, Value>,
    pub spaces: Vec<Row>,
    pub now: f64,
}

/// What the decision D, noted on the task T, is found by, whatever else is decided after it: an address names it by this.
fn decision_id(t: &Value, d: &Value) -> String {
    let of = [
        text(get(t, "id")),
        num0(&or(get(d, "at"), 0)).to_string(),
        text(get(d, "what")),
    ];
    sha1_hex(&of.join("\x1f"))[..10].to_string()
}

/// `max(xs)` of numbers: the first of the greatest.
fn max_of(xs: impl IntoIterator<Item = Value>) -> Value {
    let mut best: Option<Value> = None;
    for x in xs {
        best = Some(match best {
            Some(b) if num0(&x) <= num0(&b) => b,
            _ => x,
        });
    }
    best.unwrap_or(Value::Null)
}

impl Matters {
    /// (inside one read) The one matter each session is on (kept id -> matter, through merges). One session is one
    /// project's: the project its steps touched most in all (`went_sum`: a file changed counts three, a path in the
    /// person's own words three, any other step one), of two touched as much the one it came to first. A file of
    /// another project looked at, or another project named, does not move it; it moves only once more of its work is
    /// on another than on the one it had. A session whose steps touched no project (nothing but talk, or not gone
    /// through by these rules yet), or only some that do not count for it (`only_its_own`: another workspace's, that
    /// it changed nothing in): where the last of its words went, as before. With that: which sessions have words that
    /// were gone through, and the sessions placed whole.
    pub(crate) fn _of_c(&self, c: &Connection, rows: &Rows) -> Result<Of> {
        let mut of = Map::new();
        // (one MAX and no other aggregate: SQLite then takes the other columns from the row that holds it)
        for r in dicts(
            c,
            "SELECT kept, matter, MAX(seg * 1000000 + n) m FROM went WHERE matter != '' GROUP BY kept",
            [],
        )? {
            of.insert(
                text(&r["kept"]),
                json!(self.real(rows, &text(&r["matter"]))),
            );
        }
        // (kept -> what its steps touched: each project, its weight in all, the first line that touched it)
        let mut by: HashMap<String, Vec<(String, i64, i64)>> = HashMap::new();
        for r in dicts(c, "SELECT kept, matter, hits, first FROM went_sum", [])? {
            by.entry(text(&r["kept"])).or_default().push((
                text(&r["matter"]),
                int(&r["hits"]),
                int(&r["first"]),
            ));
        }
        for (kid, sums) in by {
            if let Some(m) = self.most(rows, sums.into_iter()) {
                of.insert(kid, json!(m));
            }
        }
        let spoke: HashSet<String> = dicts(c, "SELECT DISTINCT kept FROM went", [])?
            .iter()
            .map(|r| text(&r["kept"]))
            .collect();
        Ok((of, spoke, super::placed_all(c)?))
    }

    /// (after that read: folders are asked of the file system) The rest of which matter a session's work is on. Where
    /// the person put the whole session, it is that, whatever its words say. A session nothing was said in yet:
    /// what it was opened for, else the repository it was opened in, when that is a matter. Not one whose words lead
    /// nowhere, a trial in a temporary folder: it works on no matter.
    pub(crate) fn _of_rest(
        &self,
        rows: &Rows,
        kept: &Map<String, Value>,
        of: &mut Map<String, Value>,
        spoke: &HashSet<String>,
        whole: &HashMap<String, (String, String)>,
    ) {
        for (kid, k) in kept {
            if let Some((m, how)) = whole.get(kid).filter(|(m, _)| rows.contains_key(m))
                && (how == "said" || !spoke.contains(kid))
            {
                of.insert(kid.clone(), json!(self.real(rows, m)));
                continue;
            }
            let folder = text(at(k, "folder"));
            if !of.contains_key(kid)
                && !spoke.contains(kid)
                && !Self::temp(&folder)
                && let Some(root) = self.roots.project(&folder)
            {
                let mid = Self::mid("repo", &root);
                if rows.contains_key(&mid) {
                    of.insert(kid.clone(), json!(self.real(rows, &mid)));
                }
            }
        }
    }

    /// Which matter each session's work is on, for a list of the sessions: kept id -> `{id, title, kind}` (and `put`
    /// where the person put the session there), only where that is a project (a repository, or a matter the person
    /// made; a session's own matter is no project). What the desk's gathering says, read as the record stands:
    /// nothing is gone through for it.
    pub fn of_sessions(&self) -> Result<Map<String, Value>> {
        let (rows, kept, mut of, spoke, whole) = self.book.read(|c| {
            let rows = self.rows_c(c)?;
            let kept: Map<String, Value> = dicts(c, "SELECT id, folder FROM kept", [])?
                .into_iter()
                .map(|r| (text(&r["id"]), Value::Object(r)))
                .collect();
            let (of, spoke, whole) = self._of_c(c, &rows)?;
            Ok((rows, kept, of, spoke, whole))
        })?;
        self._of_rest(&rows, &kept, &mut of, &spoke, &whole);
        let mut out = Map::new();
        for (kid, mid) in of {
            let Some(m) = mid.as_str().and_then(|m| rows.get(m)) else {
                continue;
            };
            if at(m, "kind") == "talk" {
                continue;
            }
            let mut row =
                json!({"id": at(m, "id"), "title": Self::called(m), "kind": at(m, "kind")});
            if whole.get(&kid).is_some_and(|(_, how)| how == "said") {
                row["put"] = json!(true); // (the person's own word on the session: the page offers to take it back)
            }
            out.insert(kid, row);
        }
        Ok(out)
    }

    /// The project each of ROOTS is (repositories, and folders that are none), for a list of them: root -> `matter`, its
    /// id, and `title`, as `of_sessions` has them. Of one that was made one with another, the other's, and `merged`, the
    /// id it has by itself: what was begun under that one is found by it. Only of those the record has one of: where no
    /// session has worked yet there is none.
    pub fn of_roots(&self, roots: &[&str]) -> Result<HashMap<String, Map<String, Value>>> {
        let rows = self.rows()?;
        let mut out = HashMap::new();
        for root in roots {
            let own = Self::mid("repo", &self.roots.as_known(root.to_string()));
            if !rows.contains_key(&own) {
                continue;
            }
            let mid = self.real(&rows, &own);
            let Some(m) = rows.get(&mid) else { continue };
            let mut of = Map::new();
            of.insert("matter".into(), json!(mid));
            of.insert("title".into(), Self::called(m));
            if mid != own {
                of.insert("merged".into(), json!(own));
            }
            out.insert(root.to_string(), of);
        }
        Ok(out)
    }

    /// What the matter of the row M is called: as the person named it, else as its folder is.
    fn called(m: &Value) -> Value {
        if truthy(at(m, "title")) {
            at(m, "title").clone()
        } else {
            json!(basename(&text(at(m, "key"))))
        }
    }

    /// The matter the work of the session called NAME is on, as `of_sessions` has it (a project only): of the
    /// sessions of that name, the one with a terminal open, else the one last active. None when no session is
    /// called so, or its work is on no project. (A session in a folder that holds many repositories asks for "this
    /// project" by it: `amail find --here`, `amail learn`, `amail pack`.) What was said in that session since the
    /// record was last gone through is gone through first (`index_one`): the answer files a note and puts a package,
    /// and must not be the project the session worked on before.
    pub fn of_named(&self, name: &str) -> Result<Option<String>> {
        if name.is_empty() {
            return Ok(None);
        }
        let kid = self.book.read(|c| {
            Ok(one(
                c,
                "SELECT k.id FROM kept k WHERE k.name = ? ORDER BY EXISTS (SELECT 1 FROM terms t WHERE t.kept = k.id AND t.ended IS NULL) DESC, k.at DESC LIMIT 1",
                [name],
            )?
            .map(|r| text(&r["id"])))
        })?;
        let Some(kid) = kid else {
            return Ok(None);
        };
        self.index_one(&kid, None)?;
        Ok(self.of_sessions()?.get(&kid).map(|m| text(&m["id"])))
    }

    /// Each matter's name: the person's, else its repository's folder, else its session's title.
    pub(crate) fn _titles(&self, c: &Connection, mut rows: Rows) -> Result<Rows> {
        let kept: Map<String, Value> = dicts(c, "SELECT id, title FROM kept", [])?
            .into_iter()
            .map(|r| (text(&r["id"]), r["title"].clone()))
            .collect();
        for m in rows.values_mut() {
            if !truthy(at(m, "title")) && at(m, "kind") == "talk" {
                let t = crate::py::or(kept.get(&text(at(m, "key"))).unwrap_or(&Value::Null), "");
                m["title"] = t;
            }
        }
        Ok(rows)
    }

    pub fn _titles_now(&self) -> Result<Vec<Value>> {
        let rows = self.book.read(|c| self._titles(c, self.rows_c(c)?))?;
        let mut v: Vec<Value> = rows.into_iter().map(|(_, m)| m).collect();
        v.sort_by(|a, b| num0(at(a, "pos")).total_cmp(&num0(at(b, "pos"))));
        Ok(v)
    }

    /// How many of the person's words went to each matter on each of the last N days (the machine's days, the last
    /// entry today): `{matter: [n, …]}`, a matter merged into another counted as that one. Only the matters with a
    /// word in those days are there, and only the words said up to NOW: one that comes in while this is read is of
    /// the next answer, and not counted into a day that had ended before it was said.
    pub fn days(&self, now: f64, n: usize) -> Result<HashMap<String, Vec<i64>>> {
        let n = n.max(1);
        // (each day's own beginning, 04:00 by the clock on the wall)
        let starts = day_starts(now, n);
        let first = starts[0];
        self.book.read(|c| {
            let rows = self.rows_c(c)?;
            let mut out: HashMap<String, Vec<i64>> = HashMap::new();
            for r in dicts(
                c,
                "SELECT matter, at FROM went WHERE matter != '' AND at >= ? AND at <= ?",
                [first, now],
            )? {
                let said = num0(&r["at"]);
                let day = starts.partition_point(|s| *s <= said).saturating_sub(1);
                out.entry(self.real(&rows, &text(&r["matter"])))
                    .or_insert_with(|| vec![0; n])[day.min(n - 1)] += 1;
            }
            Ok(out)
        })
    }

    /// The folder whose repositories are a workspace's, by its folder P: that one, and for a workspace kept in
    /// …/game/workspace what …/game is for (a repository beside it is its too).
    pub(crate) fn base_of(&self, p: &Value) -> String {
        let base = text(get(p, "path")).trim_end_matches('/').to_string();
        let up = crate::py::dirname(&base);
        if lower(&basename(&base)) == "workspace" && up != "/" && up != self.roots.home {
            up
        } else {
            base
        }
    }

    /// The workspace a matter is in: the one whose folder holds its repository, or its session's.
    pub(crate) fn _scope(&self, spaces: &[Row], m: &Value, kept: &Map<String, Value>) -> Value {
        if at(m, "kind") == "repo" {
            let key = text(at(m, "key"));
            let mut best: (String, Value) = (String::new(), Value::Null);
            for sp in spaces {
                for p in crate::py::at(sp, "places").as_array().into_iter().flatten() {
                    let base = self.base_of(p);
                    if format!("{key}/").starts_with(&format!("{base}/"))
                        && base.chars().count() > best.0.chars().count()
                    {
                        best = (base, crate::py::at(sp, "id").clone());
                    }
                }
            }
            return best.1;
        }
        if at(m, "kind") == "talk" {
            return get(
                kept.get(&text(at(m, "key"))).unwrap_or(&Value::Null),
                "space",
            )
            .clone();
        }
        Value::Null
    }

    /// Everything counted that the views are made of, in one reading: the matters with their names and workspaces,
    /// each session's matter (the project its steps touched most), and each matter's words (how many, the last one's time).
    /// FRESH: with everything said up to now gone through first, whatever that takes.
    pub fn gather(&self, now: Option<f64>, fresh: bool) -> Result<Gathered> {
        let now = super::or_now(now);
        self.index(false, Some(now), fresh, fresh)?;
        let spaces = self.book.spaces()?;
        let (mut rows, kept, mut of, spoke, whole, tally) = self.book.read(|c| {
            let rows = self._titles(c, self.rows_c(c)?)?;
            let kept: Map<String, Value> =
                dicts(c, "SELECT id, title, space, folder, kind, name, made, at, archived, state FROM kept", [])?
                    .into_iter()
                    .map(|r| (text(&r["id"]), Value::Object(r)))
                    .collect();
            let (of, spoke, whole) = self._of_c(c, &rows)?;
            let mut tally = Map::new();
            for r in dicts(c, "SELECT matter, COUNT(*) n, MAX(at) at, MIN(at) since FROM went WHERE matter != '' GROUP BY matter", [])? {
                let (rat, rsince) = (crate::py::or(&r["at"], 0), crate::py::or(&r["since"], 0));
                let t = crate::py::obj(&mut tally, &self.real(&rows, &text(&r["matter"])));
                if t.is_empty() {
                    t.insert("n".into(), json!(0));
                    t.insert("at".into(), json!(0));
                    t.insert("since".into(), rsince.clone());
                }
                let n = int(&t["n"]) + int(&r["n"]);
                let newat = crate::py::max(&t["at"], &rat);
                let since = crate::py::min(&crate::py::or(&crate::py::or(&t["since"], rsince.clone()), 0), &rsince);
                t.insert("n".into(), json!(n));
                t.insert("at".into(), newat);
                t.insert("since".into(), since);
            }
            // (the last thing the person said in each: in the order said, so that of two in one second the later one is it)
            for r in dicts(c, "SELECT w.matter, s.text FROM went w JOIN said s ON s.kept = w.kept AND s.seg = w.seg AND s.n = w.n WHERE w.matter != '' ORDER BY w.at, w.kept, w.seg, w.n", [])? {
                if let Some(Value::Object(t)) = tally.get_mut(&self.real(&rows, &text(&r["matter"]))) {
                    t.insert("last".into(), r["text"].clone());
                }
            }
            Ok((rows, kept, of, spoke, whole, tally))
        })?;
        self._of_rest(&rows, &kept, &mut of, &spoke, &whole);
        let ids: Vec<String> = rows.keys().cloned().collect();
        for id in ids {
            let space = self._scope(&spaces, &rows[&id], &kept);
            rows[&id]["space"] = space;
        }
        Ok(Gathered {
            rows,
            kept,
            of,
            tally,
            spaces,
            now,
        })
    }

    /// How a matter stands, from how its sessions stand: stopped at the person, moving, just done, still.
    pub fn stand(sts: &[Value]) -> &'static str {
        let has = |s: &str| sts.iter().any(|x| x == s);
        if has("prompt") {
            "you"
        } else if has("working") {
            "go"
        } else if has("unseen") {
            "done"
        } else {
            "idle"
        }
    }

    /// A matter's way: its parts, each in one of five stages. Counted: the tasks kept for its repository (their status),
    /// its releases (tags) and what is done and not released (commits since the last tag). A task done before the
    /// last release went out with it; so did one done after it while no commit has been made since (it was closed
    /// once the release was out). A repository that never had a release only has what is done.
    pub fn parts(
        &self,
        m: &Value,
        tasks: &[Value],
        now: Option<f64>,
        fresh: bool,
    ) -> (Vec<Value>, Option<Value>) {
        let scoped = self.scoped(&Rows::from_iter([(text(at(m, "id")), m.clone())]));
        let mine: Vec<&Value> = (tasks.iter())
            .filter(|t| (get(t, "scope").as_str()).is_some_and(|s| scoped.contains_key(s)))
            .collect();
        self.parts_of(m, &mine, &scoped, now, fresh)
    }

    /// The way of the matter M, with the tasks that are its own: MINE, those noted for the ones made one with it among
    /// them (`noted`), each done or out by the releases of the repository it was noted for: one that never released
    /// anything has nothing out by being made one with another that has, nor by its folder's leading to another by now.
    pub(crate) fn parts_of(
        &self,
        m: &Value,
        mine: &[&Value],
        scoped: &Scoped,
        now: Option<f64>,
        fresh: bool,
    ) -> (Vec<Value>, Option<Value>) {
        let mut out = Vec::new();
        let own = text(at(m, "key"));
        let left = (scoped.values()).any(|s| s.folder == own && s.elsewhere);
        let repo = (at(m, "kind") == "repo" && !left).then(|| self.repo.of(&own, now, fresh));
        // (when a repository last released, 0 for never; and whether it has commits since: only while it has is what is
        // done not released)
        let released = |r: &Value| {
            let last = if truthy(&r["tags"]) {
                num0(&crate::py::or(&r["since_at"], r["tags"][0]["at"].clone()))
            } else {
                0.0
            };
            (last, truthy(&r["since"]) && truthy(&r["ahead"]))
        };
        let mut by: HashMap<&str, (f64, bool)> = HashMap::new();
        if let Some(r) = &repo {
            by.insert(&own, released(r));
        }
        for t in mine {
            let st = get(t, "status");
            if st == "dropped" || (truthy(get(t, "archived")) && st != "done") {
                continue;
            }
            let stage = match st.as_str() {
                Some("backlog") => "idea",
                Some("todo" | "waiting") => "wait",
                Some("doing") => "doing",
                _ => {
                    let whose = get(t, "scope").as_str().and_then(|s| scoped.get(s));
                    let folder = whose.map_or(own.as_str(), |s| &s.folder);
                    let (last, unreleased) = *(by.entry(folder)).or_insert_with(|| {
                        if whose.is_some_and(|s| s.elsewhere) {
                            return (0.0, false);
                        }
                        released(&self.repo.of(folder, now, fresh))
                    });
                    if last == 0.0 || (unreleased && num0(get(t, "closed")) > last) {
                        "done"
                    } else {
                        "out"
                    }
                }
            };
            out.push(json!({"id": format!("t:{}", text(get(t, "id"))), "kind": "task", "stage": stage, "title": get(t, "title"),
                "now": or(get(t, "now"), ""), "next": or(get(t, "next"), ""), "at": get(t, "at"), "made": get(t, "made"),
                "closed": get(t, "closed"), "nd": pylen(&or(get(t, "decisions"), json!([]))), "nr": pylen(&or(get(t, "results"), json!([]))),
                "sessions": items(get(t, "sessions")).iter().map(|x| get(x, "name").clone()).collect::<Vec<_>>()}));
        }
        if let Some(r) = &repo {
            for g in r["tags"].as_array().into_iter().flatten().take(3) {
                out.push(json!({"id": format!("g:{}", text(&g["name"])), "kind": "tag", "stage": "out", "title": g["name"], "now": g["text"], "at": g["at"]}));
            }
            if truthy(&r["ahead"]) && truthy(&r["since"]) {
                out.push(json!({"id": format!("a:{}", text(&r["since"])), "kind": "ahead", "stage": "done", "title": "", "n": r["ahead_n"],
                    "since": r["since"], "now": r["ahead"][0]["text"], "at": r["ahead"][0]["at"]}));
            }
        }
        (out, repo)
    }

    /// Whether what is done here goes out in releases: its own repository, REPO, has some, or one of those made one with it,
    /// by which some of its parts PS are out.
    fn ships(repo: Option<&Value>, ps: &[Value]) -> bool {
        repo.is_some_and(|r| truthy(&r["tags"])) || ps.iter().any(|p| p["stage"] == "out")
    }

    /// The desk: how things stand now, every matter at its place, and what the person said today with what became
    /// of each word. LIVE: {kept id: {st: working | prompt | unseen | idle | stopped, line, at, ask}} as the deck sees
    /// the sessions; TASKS: the tasks as amail keeps them.
    pub fn desk(&self, live: &Value, tasks: &[Value], now: Option<f64>) -> Result<Value> {
        self.desk_of(live, tasks, now, true)
    }

    /// The same with no way on its cards (as `cards_said`), so that no repository is asked: for the page of the deck's
    /// overview, which has the desk's line and its news and not its cards.
    pub fn desk_said(&self, live: &Value, tasks: &[Value], now: Option<f64>) -> Result<Value> {
        self.desk_of(live, tasks, now, false)
    }

    fn desk_of(
        &self,
        live: &Value,
        tasks: &[Value],
        now: Option<f64>,
        ways: bool,
    ) -> Result<Value> {
        let now = super::or_now(now);
        let g = self.gather(Some(now), false)?;
        let (rows, kept, of) = (&g.rows, &g.kept, &g.of);
        let scoped = self.scoped(rows);
        let of_task = |t: &Value| Some(&scoped.get(get(t, "scope").as_str()?)?.of);
        let cards = self.cards(&g, live, ways.then_some((tasks, &scoped)), now)?;
        let since = day_start(now);
        let mut words = self.words(since, None, None, 80, Some(&g), Some(live))?;
        let ideas: Vec<Value> = self
            .ideas(None, 60)?
            .into_iter()
            .filter(|i| num0(&i["at"]) >= since)
            .collect();
        let real_of = |mid: &Value| {
            if truthy(mid) {
                json!(self.real(rows, &text(mid)))
            } else {
                json!("")
            }
        };
        let looked = |a: &Value, o: &mut Map<String, Value>| {
            if truthy(get(a, "looked")) {
                o.insert("looked".into(), a["looked"].clone());
            }
        };
        // (a question the record had nothing on stands as the step offered for it stands)
        let mut asked: Vec<Value> = Vec::new();
        for a in self.asks(since, Some("ask"), 100)? {
            let st = if truthy(&a["next"]) && a["state"] != "answering" {
                Self::work_st(&a, None, None).to_string()
            } else {
                match a["state"].as_str() {
                    Some("answering") => "asking",
                    Some("answered") => "asked",
                    Some("failed") => "failed",
                    _ => "asked",
                }
                .to_string()
            };
            asked.push(json!({"ask": a["id"], "text": clipv(&a["text"], 300), "at": a["at"], "matter": real_of(&a["matter"]), "how": "judged", "st": st}));
        }
        for a in self.asks(since, Some("show"), 100)? {
            let mut o = json!({"show": a["id"], "text": clipv(&a["text"], 300), "at": a["at"], "matter": real_of(&a["matter"]), "how": "judged", "card": a["why"], "st": "shown"});
            looked(&a, o.as_object_mut().expect("an object"));
            asked.push(o);
        }
        // (words read as being for a matter and not sent yet: a page closed meanwhile must not be where they end)
        for a in self
            .asks(0.0, Some("say"), 100)?
            .into_iter()
            .filter(|a| a["state"] == "judged")
        {
            let mut o = json!({"held": a["id"], "text": a["text"], "at": a["at"], "matter": real_of(&a["matter"]), "how": "judged", "why": a["why"], "st": "held"});
            looked(&a, o.as_object_mut().expect("an object"));
            asked.push(o);
        }
        // (words that fit no matter, being worked out or with their step named: one line each, and not a second one for the thought they were kept as)
        // (… nor a second one for the words they became in the session they were handed to: the sentence stands as those stand)
        let work = self.asks(since, Some("work"), 100)?;
        let by_idea: Map<String, Value> = self
            .ideas(None, 400)?
            .into_iter()
            .map(|i| (text(&i["id"]), i))
            .collect();
        let gone: Vec<Option<usize>> = work
            .iter()
            .map(|a| Self::became(&a["next"], &words))
            .collect();
        let became: Vec<Option<Value>> = gone.iter().map(|i| i.map(|i| words[i].clone())).collect();
        let drop: HashSet<usize> = gone.iter().flatten().copied().collect();
        words = words
            .into_iter()
            .enumerate()
            .filter(|(i, _)| !drop.contains(i))
            .map(|(_, w)| w)
            .collect();
        for (a, word) in work.iter().zip(&became) {
            let nx_matter = or(get(&a["next"], "matter"), a["matter"].clone());
            let idea = by_idea.get(&text(get(&a["next"], "idea")));
            asked.push(json!({"work": a["id"], "text": clipv(&a["text"], 300), "at": a["at"], "matter": real_of(&nx_matter), "how": "judged",
                "st": Self::work_st(a, word.as_ref(), idea)}));
        }
        let mine: HashSet<String> = work
            .iter()
            .map(|a| get(&a["next"], "idea"))
            .filter(|x| truthy(x))
            .map(text)
            .collect();
        let mut today: Vec<Value> = words;
        today.extend(asked);
        for i in ideas.iter().filter(|i| !mine.contains(&text(&i["id"]))) {
            today.push(json!({"idea": i["id"], "text": clipv(&i["text"], 300), "at": i["at"], "matter": real_of(&i["matter"]), "how": i["how"],
                "st": if i["state"] == "open" { json!("idea") } else { i["state"].clone() }, "used": i["used"]}));
        }
        today.sort_by(|a, b| num0(&or(get(b, "at"), 0)).total_cmp(&num0(&or(get(a, "at"), 0))));
        // (decided without the person since yesterday: the tasks' own notes of decisions, by an agent)
        let mut decided: Vec<Value> = Vec::new();
        for t in tasks {
            for d in items(get(t, "decisions")) {
                if get(&d, "by") != "user"
                    && num0(&or(get(&d, "at"), 0)) >= now - 86400.0
                    && truthy(get(&d, "what"))
                {
                    decided.push(json!({"id": decision_id(t, &d), "what": clipv(&d["what"], 200), "topic": clipv(get(&d, "topic"), 40), "why": clipv(get(&d, "why"), 200),
                        "at": get(&d, "at"), "task": get(t, "id"), "matter": of_task(t).map_or("", String::as_str),
                        "in": or(get(t, "title"), "")}));
                }
            }
        }
        decided.sort_by(|a, b| num0(&or(&b["at"], 0)).total_cmp(&num0(&or(&a["at"], 0))));
        let lv = |kid: &str| crate::py::or(get(live, kid), json!({}));
        let name_of = |k: &Value| or(at(k, "title"), at(k, "name").clone());
        let asks: Vec<Value> = kept
            .iter()
            .filter(|(kid, k)| get(&lv(kid), "st") == "prompt" && !truthy(at(k, "archived")))
            .map(|(kid, k)| json!({"kept": kid, "matter": of.get(kid).cloned().unwrap_or(json!("")), "title": name_of(k), "ask": clipv(get(&lv(kid), "ask"), 240)}))
            .collect();
        let mut fresh: Vec<Value> = kept
            .iter()
            .filter(|(kid, k)| get(&lv(kid), "st") == "unseen" && !truthy(at(k, "archived")))
            .map(|(kid, k)| json!({"kept": kid, "matter": of.get(kid).cloned().unwrap_or(json!("")), "title": name_of(k),
                "at": or(get(&lv(kid), "replied"), 0), "line": clipv(get(&lv(kid), "line"), 200)}))
            .collect();
        fresh.sort_by(|a, b| num0(&b["at"]).total_cmp(&num0(&a["at"])));
        let spoke =
            self.book.read(|c| {
                Ok(or(
                    &one(c, "SELECT MAX(at) m FROM said WHERE who = 'user'", [])?
                        .unwrap_or_default()["m"],
                    0,
                ))
            })?;
        let mut repos: Vec<Value> = self
            .rows()?
            .values()
            .filter(|m| at(m, "kind") == "repo" && !truthy(at(m, "hidden")) && !truthy(at(m, "into_")))
            .map(|m| json!({"id": at(m, "id"), "title": or(at(m, "title"), basename(&text(at(m, "key"))))}))
            .collect();
        repos.sort_by_key(|x| lower(&text(&x["title"])));
        let n_decided = decided.len();
        let n_fresh = fresh.len();
        decided.truncate(8);
        fresh.truncate(12);
        Ok(
            json!({"now": now, "spoke": spoke, "cards": cards, "today": today, "decided": decided, "decided_n": n_decided, "asks": asks,
            "fresh": fresh, "fresh_n": n_fresh,
            "spaces": g.spaces.iter().filter(|sp| !truthy(crate::py::at(sp, "archived"))).map(|sp| json!({"id": sp["id"], "name": sp["name"]})).collect::<Vec<_>>(),
            "ideas": self.ideas(Some("open"), 500)?.len(),
            // (every matter with a repository, quiet ones too: where a team can be put)
            "repos": repos}),
        )
    }

    /// The desk's cards by what the record and the sessions say alone (LIVE, NOW: as `desk` takes them): no repository
    /// is asked anything, so a card's way (`bar`, `ships`, `ahead`) is empty. (Which matter a session with nothing said
    /// in it is of goes by its folder, as everywhere: `Roots`.)
    pub fn cards_said(&self, live: &Value, now: Option<f64>) -> Result<Vec<Value>> {
        let now = super::or_now(now);
        self.cards(&self.gather(Some(now), false)?, live, None, now)
    }

    /// A card for every matter on the desk, in its order. TASKS: those whose way the cards show, by the releases of
    /// their repositories, and whose each of their folders is (`scoped`); None: no way is shown, and no repository is
    /// asked.
    fn cards(
        &self,
        g: &Gathered,
        live: &Value,
        tasks: Option<(&[Value], &Scoped)>,
        now: f64,
    ) -> Result<Vec<Value>> {
        let (rows, kept, of) = (&g.rows, &g.kept, &g.of);
        let mut by: Vec<(String, Vec<String>)> = Vec::new();
        for (kid, mid) in of {
            if kept.get(kid).is_some_and(|k| !truthy(at(k, "archived"))) && !unsaid(live, kid) {
                let mid = text(mid);
                match by.iter_mut().find(|(m, _)| *m == mid) {
                    Some(e) => e.1.push(kid.clone()),
                    None => by.push((mid, vec![kid.clone()])),
                }
            }
        }
        // (when each matter was last gone through with the person)
        let syncs: Map<String, Value> = self.book.read(|c| {
            Ok(
                dicts(c, "SELECT key, value FROM meta WHERE key LIKE 'sync:%'", [])?
                    .into_iter()
                    .map(|r| {
                        let k = text(&r["key"]);
                        (
                            k.chars().skip(5).collect::<String>(),
                            json!(text(&r["value"]).parse::<f64>().unwrap_or(0.0)),
                        )
                    })
                    .collect(),
            )
        })?;
        let mut noted: HashMap<&str, Vec<&Value>> = HashMap::new();
        if let Some((tasks, scoped)) = tasks {
            for t in tasks {
                if let Some(whose) = get(t, "scope").as_str().and_then(|s| scoped.get(s)) {
                    noted.entry(&whose.of).or_default().push(t);
                }
            }
        }
        let mut cards = Vec::new();
        let mut ordered: Vec<&Value> = rows.values().collect();
        ordered.sort_by(|a, b| num0(at(a, "pos")).total_cmp(&num0(at(b, "pos"))));
        for m in ordered {
            if truthy(at(m, "into_")) || truthy(at(m, "hidden")) {
                continue;
            }
            let id = text(at(m, "id"));
            let ks: Vec<String> = by
                .iter()
                .find(|(x, _)| *x == id)
                .map(|(_, v)| v.clone())
                .unwrap_or_default();
            let t = g
                .tally
                .get(&id)
                .filter(|t| truthy(t))
                .cloned()
                .unwrap_or_else(|| json!({"n": 0, "at": 0}));
            if ks.is_empty() && !truthy(&t["n"]) && at(m, "kind") != "hand" {
                continue;
            }
            let lv: Vec<(String, Value)> = ks
                .iter()
                .map(|k| (k.clone(), crate::py::or(get(live, k), json!({}))))
                .collect();
            let st = Self::stand(
                &lv.iter()
                    .map(|(_, x)| get(x, "st").clone())
                    .collect::<Vec<_>>(),
            );
            let mut ats = vec![t["at"].clone()];
            ats.extend(lv.iter().map(|(_, x)| or(get(x, "at"), 0)));
            ats.push(if at(m, "kind") == "hand" {
                at(m, "made").clone()
            } else {
                json!(0)
            });
            let when = max_of(ats);
            let key = |p: &(String, Value)| {
                (
                    among(get(&p.1, "st"), &["prompt", "working", "unseen"]),
                    num0(&or(get(&p.1, "at"), 0)),
                )
            };
            let mut lead: (Value, Value) = (Value::Null, json!({}));
            let mut best: Option<(bool, f64)> = None;
            for p in &lv {
                let k = key(p);
                if best.is_none_or(|b| (k.0 && !b.0) || (k.0 == b.0 && k.1 > b.1)) {
                    best = Some(k);
                    lead = (json!(p.0), p.1.clone());
                }
            }
            let active = st != "idle" || now - num0(&when) < ACTIVE;
            let (ps, repo) = match tasks {
                Some((_, scoped)) if active => {
                    let mine = noted.get(id.as_str()).map_or(&[][..], Vec::as_slice);
                    self.parts_of(m, mine, scoped, Some(now), false)
                }
                _ => (Vec::new(), None),
            };
            let mut bar = Counter::default();
            for p in ps.iter().filter(|p| p["kind"] != "tag") {
                bar.add(&text(&p["stage"]), 1);
            }
            let title = if truthy(at(m, "title")) {
                at(m, "title").clone()
            } else {
                json!(basename(&text(at(m, "key"))))
            };
            cards.push(json!({"id": id, "kind": at(m, "kind"), "title": title, "space": at(m, "space"), "st": st, "at": when,
                "active": active, "text": clipv(&or(get(&lead.1, "line"), ""), 160), "last": clipv(get(&t, "last"), 160), "lead": lead.0,
                "words": t["n"], "sessions": ks.len(), "bar": STAGES.iter().filter(|s| bar.get(s) > 0).map(|s| json!([s, bar.get(s)])).collect::<Vec<_>>(),
                "synced": syncs.get(&id).cloned().unwrap_or(json!(0)), "said_at": t["at"], "since": or(get(&t, "since"), 0),
                "ships": Self::ships(repo.as_ref(), &ps), "ahead": repo.as_ref().map_or(json!(0), |r| r["ahead_n"].clone())}));
        }
        Ok(cards)
    }

    /// The person's words, the newest first, each with where it went and what became of it: st 'go' (being worked on
    /// now), 'done' (its turn ended on an answer; steps: with how many steps), 'on' (work was under way on it when the
    /// next word came), 'cut' (the last word of its session, work began and no answer ended it: broken off), 'with'
    /// (another word followed before anything came: taken together with the next), 'none' (nothing came).
    pub fn words(
        &self,
        since: f64,
        until: Option<f64>,
        matter: Option<&str>,
        limit: i64,
        g: Option<&Gathered>,
        live: Option<&Value>,
    ) -> Result<Vec<Value>> {
        let own;
        let g = match g {
            Some(g) => g,
            None => {
                own = self.gather(None, false)?;
                &own
            }
        };
        let empty = json!({});
        let live = live.unwrap_or(&empty);
        let (rows, kept) = (&g.rows, &g.kept);
        let mine: Option<Vec<String>> = matter.filter(|m| !m.is_empty()).map(|m| {
            rows.keys()
                .filter(|mid| self.real(rows, mid) == m)
                .cloned()
                .collect()
        });
        let mut q = String::from(
            "SELECT w.kept, w.seg, w.n, w.matter, w.how, w.why, s.text, w.at FROM went w JOIN said s ON s.kept = w.kept AND s.seg = w.seg AND s.n = w.n WHERE w.matter != ''",
        );
        let mut args: Vec<Value> = Vec::new();
        if since != 0.0 {
            q.push_str(" AND w.at >= ?");
            args.push(json!(since));
        }
        if let Some(u) = until.filter(|u| *u != 0.0) {
            q.push_str(" AND w.at < ?");
            args.push(json!(u));
        }
        if let Some(mine) = &mine {
            q.push_str(&format!(
                " AND w.matter IN ({})",
                vec!["?"; mine.len()].join(",")
            ));
            args.extend(mine.iter().map(|m| json!(m)));
        }
        q.push_str(" ORDER BY w.at DESC, w.kept, w.seg DESC, w.n DESC LIMIT ?");
        args.push(json!(limit));
        self.book.read(|c| {
            let mut out = Vec::new();
            for r in dicts(c, &q, params_from_iter(args.iter().map(Arg)))? {
                let r = Value::Object(r);
                let (kid, seg, n) = (text(&r["kept"]), int(&r["seg"]), int(&r["n"]));
                // (what came after it in its session, up to the next word of the person)
                let nxt = one(c, "SELECT seg, n FROM said WHERE kept = ? AND who = 'user' AND (seg > ? OR (seg = ? AND n > ?)) ORDER BY seg, n LIMIT 1", params![kid, seg, seg, n])?;
                let end = nxt.as_ref().map_or((1_000_000_000, 0), |x| (int(&x["seg"]), int(&x["n"])));
                let span = "kept = ? AND (seg > ? OR (seg = ? AND n > ?)) AND (seg < ? OR (seg = ? AND n < ?))";
                let p = params![kid, seg, seg, n, end.0, end.0, end.1];
                let t = one(c, &format!("SELECT SUM(who = 'assistant') a, SUM(who = 'tool') t FROM said WHERE {span}"), p)?.unwrap_or_default();
                let tail = one(c, &format!("SELECT who FROM said WHERE {span} AND who IN ('assistant', 'tool') ORDER BY seg DESC, n DESC LIMIT 1"), p)?;
                let lv = get(live, &kid);
                // (its turn ended on an answer: done. It ended on a step: with another word after it, the work went on
                // under that word or was stopped by it, which the record does not tell apart ('on'); as the last word of
                // its session and nobody at work, it was broken off)
                let st = if nxt.is_none() && among(get(lv, "st"), &["working", "prompt"]) {
                    "go"
                } else if let Some(tail) = &tail {
                    if tail["who"] == "assistant" {
                        "done"
                    } else if nxt.is_some() {
                        "on"
                    } else {
                        "cut"
                    }
                } else if nxt.is_some() {
                    "with"
                } else {
                    "none"
                };
                let k = kept.get(&kid).cloned().unwrap_or(json!({}));
                out.push(json!({"kept": kid, "seg": r["seg"], "n": r["n"], "text": clipv(&r["text"], 300), "at": r["at"],
                    "matter": self.real(rows, &text(&r["matter"])), "how": r["how"], "why": if r["how"] == "steps" { r["why"].clone() } else { json!("") },
                    "st": st, "steps": or(&t["t"], 0), "says": or(&t["a"], 0), "session": or(get(&k, "title"), or(get(&k, "name"), "")),
                    "last": nxt.is_none()}));
            }
            Ok(out)
        })
    }

    /// The original of a turn: the person's word and everything up to their next one, as it is in the record.
    pub fn turn(&self, kept: &str, seg: i64, n: i64, limit: usize) -> Result<Option<Value>> {
        self.book.read(|c| {
            let Some(w) = one(c, "SELECT * FROM said WHERE kept = ? AND seg = ? AND n = ? AND who = 'user'", params![kept, seg, n])? else {
                return Ok(None);
            };
            let nxt = one(c, "SELECT seg, n FROM said WHERE kept = ? AND who = 'user' AND (seg > ? OR (seg = ? AND n > ?)) ORDER BY seg, n LIMIT 1", params![kept, seg, seg, n])?;
            let end = nxt.as_ref().map_or((1_000_000_000, 0), |x| (int(&x["seg"]), int(&x["n"])));
            let rows = dicts(c, "SELECT who, text, at, seg, n FROM said WHERE kept = ? AND (seg > ? OR (seg = ? AND n > ?)) AND (seg < ? OR (seg = ? AND n < ?)) ORDER BY seg, n LIMIT ?",
                params![kept, seg, seg, n, end.0, end.0, end.1, limit as i64 + 1])?;
            let k = one(c, "SELECT title, name, kind FROM kept WHERE id = ?", [kept])?;
            let went = one(c, "SELECT matter, how, why FROM went WHERE kept = ? AND seg = ? AND n = ?", params![kept, seg, n])?;
            let items: Vec<Value> = rows
                .iter()
                .take(limit)
                .map(|r| json!({"who": r["who"], "text": if r["who"] != "tool" { r["text"].clone() } else { json!(clipv(&r["text"], 400)) }, "at": r["at"]}))
                .collect();
            Ok(Some(json!({"kept": kept, "seg": seg, "n": n, "text": w["text"], "at": w["at"],
                "session": k.as_ref().map_or(json!(""), |k| or(&k["title"], k["name"].clone())), "agent": k.as_ref().map_or(json!(""), |k| k["kind"].clone()),
                "went": went.as_ref().map_or(Value::Null, |w| json!({"matter": w["matter"], "how": w["how"], "why": if w["how"] == "steps" { w["why"].clone() } else { json!("") }})),
                "more": rows.len() > limit, "items": items})))
        })
    }

    /// Those of TASKS that were noted for the project MID, or for one that was made one with it (`scoped`).
    pub(crate) fn noted<'t>(scoped: &Scoped, mid: &str, tasks: &'t [Value]) -> Vec<&'t Value> {
        tasks
            .iter()
            .filter(|t| {
                (get(t, "scope").as_str())
                    .is_some_and(|s| scoped.get(s).is_some_and(|x| x.of == mid))
            })
            .collect()
    }

    /// A matter opened: what it is, its way by stage, what is settled and what is open, the person's words in it and
    /// the sessions that work on it. Every row is a thread end the page can pull further (turn, part, commit).
    pub fn view(
        &self,
        mid: &str,
        live: &Value,
        tasks: &[Value],
        now: Option<f64>,
        fresh: bool,
    ) -> Result<Option<Value>> {
        let now = super::or_now(now);
        let g = self.gather(Some(now), fresh)?;
        let rows = &g.rows;
        let mid = self.real(rows, mid);
        let Some(m) = rows.get(&mid) else {
            return Ok(None);
        };
        let lv = |kid: &str| get(live, kid).clone();
        let ks: Vec<String> =
            g.of.iter()
                .filter(|(kid, x)| **x == mid && g.kept.contains_key(*kid) && !unsaid(live, kid))
                .map(|(k, _)| k.clone())
                .collect();
        let scoped = self.scoped(rows);
        let mine = Self::noted(&scoped, &mid, tasks);
        let (ps, repo) = self.parts_of(m, &mine, &scoped, Some(now), false);
        let mut settled: Vec<Value> = Vec::new();
        for t in &mine {
            for d in items(get(t, "decisions")) {
                if truthy(get(&d, "what")) {
                    settled.push(json!({"id": decision_id(t, &d), "what": clipv(&d["what"], 300), "topic": clipv(get(&d, "topic"), 40), "why": clipv(get(&d, "why"), 300),
                        "by": if get(&d, "by") == "user" { "you" } else { "agent" }, "at": get(&d, "at"), "task": get(t, "id"), "in": or(get(t, "title"), "")}));
                }
            }
        }
        settled.sort_by(|a, b| num0(&or(&b["at"], 0)).total_cmp(&num0(&or(&a["at"], 0))));
        settled.truncate(80);
        let t = g
            .tally
            .get(&mid)
            .cloned()
            .unwrap_or_else(|| json!({"n": 0, "at": 0, "since": 0}));
        let mut sessions: Vec<Value> = ks
            .iter()
            .map(|kid| {
                let k = &g.kept[kid];
                let l = lv(kid);
                json!({"kept": kid, "title": or(at(k, "title"), at(k, "name").clone()), "agent": at(k, "kind"), "st": or(get(&l, "st"), "stopped"),
                    "at": crate::py::max(&or(at(k, "at"), 0), &or(get(&l, "at"), 0)), "archived": truthy(at(k, "archived")),
                    "line": clipv(get(&l, "line"), 200), "ask": clipv(get(&l, "ask"), 240)})
            })
            .collect();
        sessions.sort_by(|a, b| num0(&b["at"]).total_cmp(&num0(&a["at"])));
        let st = Self::stand(
            &sessions
                .iter()
                .filter(|s| !truthy(&s["archived"]))
                .map(|s| s["st"].clone())
                .collect::<Vec<_>>(),
        );
        let merged: Vec<Value> = rows
            .values()
            .filter(|x| truthy(at(x, "into_")) && self.real(rows, &text(at(x, "id"))) == mid)
            .map(|x| json!({"id": at(x, "id"), "title": or(at(x, "title"), basename(&text(at(x, "key"))))}))
            .collect();
        let mut ats = vec![t["at"].clone()];
        ats.extend(sessions.iter().map(|s| s["at"].clone()));
        let mut parts = ps.clone();
        parts.sort_by(|a, b| num0(&or(get(b, "at"), 0)).total_cmp(&num0(&or(get(a, "at"), 0))));
        let synced = self
            .book
            .meta(&format!("sync:{mid}"), None)?
            .map_or(0.0, |v| v.parse().unwrap_or(0.0));
        let ideas: Vec<Value> = self
            .ideas(Some("open"), 200)?
            .into_iter()
            .filter(|i| truthy(&i["matter"]) && self.real(rows, &text(&i["matter"])) == mid)
            .collect();
        Ok(Some(
            json!({"id": mid, "kind": at(m, "kind"), "title": or(at(m, "title"), basename(&text(at(m, "key")))), "titled": truthy(at(m, "titled")),
            "space": at(m, "space"), "folder": if at(m, "kind") == "repo" { at(m, "key").clone() } else { json!("") },
            "st": st, "words": t["n"], "since": t["since"], "at": max_of(ats), "hidden": truthy(at(m, "hidden")), "merged": merged,
            "synced": synced,
            "parts": parts, "ships": Self::ships(repo.as_ref(), &ps), "branch": repo.as_ref().map_or(json!(""), |r| r["branch"].clone()),
            "ahead": repo.as_ref().map_or(json!([]), |r| r["ahead"].clone()), "since_tag": repo.as_ref().map_or(json!(""), |r| or(&r["since"], "")),
            "settled": settled, "open": ps.iter().filter(|p| p["kind"] == "task" && among(&p["stage"], &["wait", "doing"])).cloned().collect::<Vec<_>>(),
            "said": self.words(0.0, None, Some(&mid), 40, Some(&g), Some(live))?, "sessions": sessions,
            "ideas": ideas}),
        ))
    }

    /// A part pulled open: the words that led to it, what was made, and who worked on it. For a task: its sessions
    /// (those it names), the person's words in them while it was open, its results and decisions. For a release: the
    /// commits it added. For what is not released: the commits since the last release.
    pub fn part(
        &self,
        mid: &str,
        pid: &str,
        tasks: &[Value],
        now: Option<f64>,
    ) -> Result<Option<Value>> {
        let g = self.gather(now, false)?;
        let rows = &g.rows;
        let Some(m) = rows.get(&self.real(rows, mid)) else {
            return Ok(None);
        };
        let (kind, key) = pid.split_once(':').unwrap_or((pid, ""));
        if kind == "t" {
            let Some(t) = tasks.iter().find(|t| get(t, "id") == key) else {
                return Ok(None);
            };
            let (by_conv, by_name) = self.book.read(|c| {
                let by_conv: Map<String, Value> = dicts(c, "SELECT kept, conv FROM segs", [])?
                    .into_iter()
                    .map(|r| (text(&r["conv"]), r["kept"].clone()))
                    .collect();
                let by_name: Map<String, Value> =
                    dicts(c, "SELECT id, name FROM kept ORDER BY at", [])?
                        .into_iter()
                        .map(|r| (text(&r["name"]), r["id"].clone()))
                        .collect();
                Ok((by_conv, by_name))
            })?;
            let mut ks: Vec<String> = Vec::new();
            for x in items(get(t, "sessions")) {
                // (a task names a session by its conversation, as 'claude:<id>'; by its name only when it knows no
                // conversation of it: a name is handed on to another session, a conversation is not)
                let sid = crate::py::text(get(&x, "sid"));
                let conv = sid
                    .split_once(':')
                    .map_or(sid.as_str(), |(_, c)| c)
                    .to_string();
                let kid = if !conv.is_empty() {
                    by_conv.get(&conv)
                } else {
                    by_name.get(&text(get(&x, "name")))
                };
                if let Some(kid) = kid.filter(|k| truthy(k)) {
                    let kid = text(kid);
                    if !ks.contains(&kid) {
                        ks.push(kid);
                    }
                }
            }
            let lo = num0(&or(get(t, "made"), 0)) - 3600.0;
            let hi = num0(&or(get(t, "closed"), json!(g.now))) + 600.0;
            let said: Vec<Value> = self
                .words(lo, Some(hi), None, 400, Some(&g), None)?
                .into_iter()
                .filter(|w| ks.contains(&text(&w["kept"])))
                .take(60)
                .collect();
            // (one that is no dict is passed over, as everywhere else: fixed in 0.45.1, it was shown as an empty one)
            let decisions: Vec<Value> = items(get(t, "decisions"))
                .iter()
                .filter(|d| d.is_object())
                .map(|d| json!({"what": clipv(get(d, "what"), 300), "topic": clipv(get(d, "topic"), 40), "by": if get(d, "by") == "user" { "you" } else { "agent" }, "at": get(d, "at")}))
                .collect();
            return Ok(Some(
                json!({"id": pid, "kind": "task", "title": get(t, "title"), "status": get(t, "status"), "now": or(get(t, "now"), ""), "next": or(get(t, "next"), ""),
                "made": get(t, "made"), "closed": get(t, "closed"), "said": said, "results": items(get(t, "results")).iter().map(|r| clipv(r, 300)).collect::<Vec<_>>(),
                "decisions": decisions,
                "sessions": ks.iter().filter(|k| g.kept.contains_key(*k)).map(|k| json!({"kept": k, "title": or(at(&g.kept[k], "title"), at(&g.kept[k], "name").clone()), "agent": at(&g.kept[k], "kind")})).collect::<Vec<_>>()}),
            ));
        }
        if at(m, "kind") != "repo" {
            return Ok(None);
        }
        let root = text(at(m, "key"));
        let repo = self.repo.of(&root, now, false);
        if kind == "a" {
            return Ok(Some(
                json!({"id": pid, "kind": "ahead", "since": or(&repo["since"], ""), "commits": repo["ahead"]}),
            ));
        }
        if kind == "g" {
            if !repo["tags"]
                .as_array()
                .into_iter()
                .flatten()
                .any(|t| t["name"] == key)
            {
                // (only a tag the repository was found to have, by a plain name)
                return Ok(None);
            }
            let (prev, commits) = self.repo.release(&root, key);
            return Ok(Some(
                json!({"id": pid, "kind": "tag", "title": key, "since": prev, "commits": commits}),
            ));
        }
        Ok(None)
    }

    pub fn commit(&self, mid: &str, h: &str) -> Result<Option<Value>> {
        let rows = self.rows()?;
        Ok(match rows.get(&self.real(&rows, mid)) {
            Some(m) if at(m, "kind") == "repo" => self.repo.show(&text(at(m, "key")), h),
            _ => None,
        })
    }
}
