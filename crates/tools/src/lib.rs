//! Tools (`docs/design/briefs/67-tools.md`): what the agents of this machine can use beside what they bring with them,
//! and what they are connected to (`links`, brief 69).
//! The person's words: "I should like to see the use of such tools of the system", first of a key and a skill made
//! for uploads to TestFlight: where the key lies, how the skill is used, and how Sturnus keeps account of them.
//!
//! **What is shown of each.** What it is and how it is used (its own file says it), who used it over the last 30 days
//! (the record of the conversations says it: `uses`), which keys it needs and what it does outside the machine (the
//! tool says it in the front matter of its `SKILL.md`: `front`).
//!
//! **No key is read.** What the page has of a key is the line the tool wrote on it. The places named there are not
//! opened, nor looked for; and what looks like a secret in anything shown is hidden (`hide_secrets`).
//!
//! **What it costs.** Nothing while nobody looks: no loop, no table. Asked, the files' heads and 30 days of steps are
//! read, and what was found is given again for `FRESH` seconds. While its own page is looked at, Claude Code is asked
//! how its connections stand (`look`: a program of some seconds), at most every `ASKED` seconds. Whether a run failed is
//! looked for only for a tool that is opened, reads no more than `LOOK` bytes of conversations at a time (`ends`), and
//! is kept once it is known; it is told only where the end of the whole command says it of the tool (`Known::failed`).
//!
//! This crate is a **built-in plugin** of the deck (`sturnus_deck::builtins`): its route (`GET /api/tools`), its action
//! (`POST /api/tools`: whose a tool is, by the person's word; that the connections are looked at now), its page
//! (`web/tools.js`, `web/tools.css`).

pub mod calls;
pub mod ends;
pub mod front;
pub mod links;
pub mod list;
pub mod routes;
pub mod shell;
pub mod uses;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard};

use rusqlite::Connection;
use serde_json::{Map, Value, json};
use sturnus_base::text::hide_secrets;
use sturnus_base::tx;
use sturnus_deck::util::tilde;
use sturnus_store::Book;

use ends::{Asked, End};
use links::{Links, Stands, Told, Way};
use list::{Kind, Places, Tool};
pub use routes::{Parts, builtin, plugin};
use uses::{Known, Use};

/// The name the plugin is loaded under, its id among the built-in plugins, and its action.
pub const TOOLS: &str = "tools";

/// Days of use that are looked at.
pub const DAYS: f64 = 30.0;
/// Seconds within which what was found is given again rather than looked for anew.
pub const FRESH: f64 = 20.0;
/// Seconds after which Claude Code is asked again how its connections stand, while the page is looked at.
pub const ASKED: f64 = 600.0;
/// Sessions shown for a tool, and the last steps of each that are looked at for an error.
pub const SESSIONS: usize = 20;
pub const LOOKED: usize = 5;
/// Bytes of conversations read at most for one look at how steps ended, and of any one of them; ends that are kept, and
/// for how long (seconds) one that was not found is not looked for again.
const LOOK: u64 = 128 << 20;
const EACH: u64 = 32 << 20;
const ENDS: usize = 5000;
const AGAIN: f64 = 600.0;
/// Characters of a tool's purpose, and of its instructions.
const TEXT: usize = 1500;
const DOC: usize = 60_000;
/// Where the person's word on whose a tool is stands in the record.
const OWN: &str = "tools.own";

/// The deck's clock (a test gives its own).
pub type Clock = Arc<dyn Fn() -> f64 + Send + Sync>;
/// Asks Claude Code how its connections stand: the lines it answers (`links::ask`; a test gives its own).
pub type Ask = Arc<dyn Fn() -> anyhow::Result<Vec<String>> + Send + Sync>;
/// The services the projects' material lies with, each with the number of those projects (`prefs::services`).
pub type Services = Vec<(&'static str, usize)>;
pub type Wanted = Arc<dyn Fn() -> Services + Send + Sync>;

/// The connections as they were read: when, what was wanted then, and what there was.
type Linked = (f64, Services, Arc<Links>);

struct Found {
    at: f64,
    /// what was wanted then: with another word on that it is looked for anew
    wanted: Services,
    tools: Vec<Tool>,
    links: Arc<Links>,
    known: Known,
    uses: HashMap<usize, Vec<Use>>,
}

/// Whether tools failed in steps, by the conversation's file, the second, the step, which of those alike it is, and the
/// tool: up to when that holds, and what was found (None: the step's end does not say it).
type Ends = HashMap<(String, u64, String, usize, String), (f64, Option<bool>)>;

/// What Claude Code answered when it was asked how its connections stand.
#[derive(Default)]
struct Answer {
    /// it is being asked now
    busy: bool,
    /// when it was asked last, and when it last answered with what is `told`
    asked: Option<f64>,
    at: Option<f64>,
    told: Option<Arc<Vec<Told>>>,
    /// why it did not answer the last time
    why: String,
}

/// The part.
#[derive(Clone)]
pub struct Tools {
    pub book: Arc<Book>,
    pub clock: Clock,
    pub places: Places,
    ask: Ask,
    wanted: Wanted,
    // (each may be taken while one before it is held, never the other way)
    found: Arc<Mutex<Option<Arc<Found>>>>,
    links: Arc<Mutex<Option<Linked>>>,
    answer: Arc<Mutex<Answer>>,
    ends: Arc<Mutex<Ends>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The person's words on whose the tools are, as C has them.
fn words(c: &Connection) -> anyhow::Result<BTreeMap<String, bool>> {
    let mut st = c.prepare("SELECT value FROM meta WHERE key = ?1")?;
    let mut rows = st.query([OWN])?;
    let said: String = match rows.next()? {
        Some(r) => r.get(0)?,
        None => String::new(),
    };
    Ok(serde_json::from_str::<Map<String, Value>>(&said)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|(k, v)| Some((k, v.as_bool()?)))
        .collect())
}

/// TEXT as it is shown: no more than MOST characters, and nothing in it that looks like a secret.
fn shown(text: &str, most: usize) -> String {
    let cut = text
        .char_indices()
        .nth(most)
        .map_or(text, |(i, _)| &text[..i]);
    hide_secrets(cut)
}

/// How the agents have the tool T, as the page draws it; WHOLE: with the names of a service's tools.
fn ways(t: &Tool, whole: bool) -> Value {
    let one = |w: &Way| {
        let mut v = json!({"agent": w.agent, "stands": w.stands.word(), "named": shown(&w.named, 200),
            "account": w.account, "at": shown(&w.at, 200), "why": shown(&w.why, 300)});
        if whole {
            v["reads"] = json!(w.reads);
            v["changes"] = json!(w.changes);
        }
        v
    };
    t.ways.iter().map(one).collect()
}

impl Tools {
    /// The part, with nobody to ask how the connections stand, and no project's material (`asking`).
    pub fn new(book: Arc<Book>, clock: Clock, places: Places) -> Tools {
        Tools {
            book,
            clock,
            places,
            ask: Arc::new(|| anyhow::bail!("nobody is asked")),
            wanted: Arc::new(Vec::new),
            found: Arc::default(),
            links: Arc::default(),
            answer: Arc::default(),
            ends: Arc::default(),
        }
    }

    pub fn asking(self, ask: Ask, wanted: Wanted) -> Tools {
        Tools {
            ask,
            wanted,
            ..self
        }
    }

    /// What the agents are connected to, with the services WANTED: looked for anew when what is held is older than
    /// `FRESH`, or others were wanted then.
    fn links(&self, wanted: &Services) -> Arc<Links> {
        let mut held = lock(&self.links);
        let now = (self.clock)();
        if let Some((at, then, l)) = held.as_ref()
            && (now - at).abs() < FRESH
            && then == wanted
        {
            return l.clone();
        }
        let told = lock(&self.answer).told.clone();
        let told = told.as_deref().map(|t| &t[..]);
        let l = Arc::new(links::links(&self.places, told, wanted));
        *held = Some((now, wanted.clone(), l.clone()));
        l
    }

    /// Claude Code asked how its connections stand, beside what goes on here: not while it is being asked, and unless
    /// the person PRESSED for it no sooner than `ASKED` seconds after the last time.
    pub fn look(&self, pressed: bool) {
        let now = (self.clock)();
        {
            let mut a = lock(&self.answer);
            let soon = |at: f64| (now - at).abs() < ASKED;
            if a.busy || (!pressed && a.asked.is_some_and(soon)) {
                return;
            }
            (a.busy, a.asked) = (true, Some(now));
        }
        let me = self.clone();
        std::thread::spawn(move || {
            let got = (me.ask)().map(|lines| links::told(&lines));
            let now = (me.clock)();
            {
                let mut a = lock(&me.answer);
                a.why = String::new();
                match got {
                    // (nothing in it that is understood: what was known stays)
                    Ok(told) if told.is_empty() => {
                        a.why = tx(
                            "它的回答里没有认出连接",
                            "no connection was told in its answer",
                        )
                        .into();
                    }
                    Ok(told) => (a.told, a.at) = (Some(Arc::new(told)), Some(now)),
                    Err(e) => a.why = shown(&format!("{e:#}"), 200),
                }
            }
            *lock(&me.links) = None;
            *lock(&me.found) = None;
            // (it is over once what was found before is let go: who reads that it is reads what it brought)
            lock(&me.answer).busy = false;
        });
    }

    /// How the agents have the services that the projects' material lies with, by the name its kinds have them under:
    /// what a project's page says beside a link.
    pub fn reach(&self) -> Value {
        let wanted = (self.wanted)();
        let l = self.links(&wanted);
        let mut out = Map::new();
        for (of, _) in wanted {
            let t = l.tools.iter().find(|t| links::key(&t.name) == of);
            let mut v = json!({"id": t.map(Tool::id), "name": t.map(|t| &t.name)});
            for agent in &l.here {
                v[*agent] = l.stands(agent, of).map_or("", Stands::word).into();
            }
            out.insert(of.into(), v);
        }
        json!({"ok": true, "links": out})
    }

    /// What there is, looked for anew when what is held is older than `FRESH` (one asks at a time: the others wait
    /// for what it finds).
    fn found(&self) -> anyhow::Result<Arc<Found>> {
        let wanted = (self.wanted)();
        let mut held = lock(&self.found);
        let now = (self.clock)();
        if let Some(f) = held.as_ref()
            && (now - f.at).abs() < FRESH
            && f.wanted == wanted
        {
            return Ok(f.clone());
        }
        let links = self.links(&wanted);
        let mut tools = list::tools(&self.places);
        for t in tools.iter_mut().filter(|t| t.kind == Kind::Plugin) {
            // (a plugin's server is `plugin:` with the plugin's name and its own)
            let name = t.name.split('@').next().unwrap_or_default();
            let its = |w: &&Way| w.named.split(':').nth(1) == Some(name);
            t.ways = links.plugins.iter().filter(its).cloned().collect();
        }
        tools.extend(links.tools.iter().cloned());
        let known = Known::of(&tools, &self.places.home.to_string_lossy());
        let uses = uses::uses(&self.book, &known, now - DAYS * 86400.0)?;
        let f = Arc::new(Found {
            at: now,
            wanted,
            tools,
            links,
            known,
            uses,
        });
        *held = Some(f.clone());
        Ok(f)
    }

    /// The person's word on whose a tool is, by its id.
    fn words(&self) -> anyhow::Result<BTreeMap<String, bool>> {
        self.book.read(words)
    }

    /// That the tool ID is the person's own, or is not. Answers false where there is no such tool, or it is a
    /// plugin.
    pub fn own(&self, id: &str, own: bool) -> anyhow::Result<bool> {
        let f = self.found()?;
        let Some(t) = f
            .tools
            .iter()
            .find(|t| t.id() == id && t.kind == Kind::Skill)
        else {
            return Ok(false);
        };
        // (read and written in one step: two windows may each say a word at once. A word on a tool that is not there
        // now is kept: the disk it lies on may come back)
        self.book.tx(|c| {
            let mut words = words(c)?;
            // (what the files say anyway needs no word)
            if t.own == own {
                words.remove(id);
            } else {
                words.insert(id.to_string(), own);
            }
            c.execute(
                "INSERT INTO meta (key, value) VALUES (?1, ?2) ON CONFLICT (key) DO UPDATE SET value = excluded.value",
                (OWN, json!(words).to_string()),
            )?;
            Ok(())
        })?;
        Ok(true)
    }

    /// A tool as a row of the list.
    fn row(t: &Tool, uses: &[Use], words: &BTreeMap<String, bool>, now: f64) -> Map<String, Value> {
        let id = t.id();
        let sessions: HashSet<&str> = uses.iter().map(|u| u.kept.as_str()).collect();
        let own = words.get(&id).copied().unwrap_or(t.own);
        let text = t.about.map_or(&*t.text, |(zh, en)| tx(zh, en));
        let v = json!({
            "id": id, "kind": t.kind.word(), "name": t.name, "text": shown(text, TEXT), "unread": t.unread, "own": own,
            "from": shown(&t.from, 200), "version": shown(&t.version, 60), "off": t.off, "agents": t.agents(),
            "keys": t.keys.iter().map(|k| json!({"name": shown(&k.name, 200), "at": shown(&k.at, 300),
                "backup": shown(&k.backup, 300), "can": shown(&k.can, 300)})).collect::<Vec<_>>(),
            "acts": t.acts.iter().map(|a| json!({"what": shown(&a.what, 300), "ask": shown(&a.ask, 200)})).collect::<Vec<_>>(),
            "uses": {"n": uses.len(), "sessions": sessions.len(), "day": uses.iter().filter(|u| now - u.at < 86400.0).count(),
                "last": uses.last().map(|u| u.at), "by": uses.last().map(|u| u.kept.clone())},
            "count": t.count.map(|(n, at)| json!({"n": n, "last": at})),
            "ways": ways(t, false), "needs": t.needs,
        });
        match v {
            Value::Object(o) => o,
            _ => Map::new(),
        }
    }

    /// The names of the sessions KEPT, by their ids, as the record has them.
    fn names(&self, kept: &HashSet<&str>) -> anyhow::Result<Map<String, Value>> {
        self.book.read(|c| {
            let mut st = c.prepare("SELECT id, title FROM kept")?;
            let mut rows = st.query([])?;
            let mut out = Map::new();
            while let Some(r) = rows.next()? {
                let (id, title): (String, String) = (r.get(0)?, r.get(1)?);
                if kept.contains(id.as_str()) {
                    out.insert(id, title.into());
                }
            }
            Ok(out)
        })
    }

    /// The list, as the page draws it.
    pub fn view(&self) -> anyhow::Result<Value> {
        // (first whether Claude Code is being asked, then what there is: see `look`)
        let asked = {
            let a = lock(&self.answer);
            json!({"at": a.at, "busy": a.busy, "why": a.why})
        };
        let (f, words, now) = (self.found()?, self.words()?, (self.clock)());
        let none = Vec::new();
        let of = |i: usize| f.uses.get(&i).unwrap_or(&none);
        // (a service no agent has any more, that nobody used and no project's material needs, is none to speak of)
        let there = |i: usize, t: &Tool| {
            let had = t.ways.iter().any(|w| w.stands != Stands::None);
            t.kind != Kind::Connector || had || t.needs > 0 || !of(i).is_empty()
        };
        let rows: Vec<Value> = f
            .tools
            .iter()
            .enumerate()
            .filter(|(i, t)| there(*i, t))
            .map(|(i, t)| Value::Object(Tools::row(t, of(i), &words, now)))
            .collect();
        let by: HashSet<&str> = f
            .uses
            .values()
            .filter_map(|u| u.last())
            .map(|u| u.kept.as_str())
            .collect();
        let l = &f.links;
        let links = json!({"here": l.here, "known": l.known, "apart": l.apart, "asked": asked});
        Ok(
            json!({"ok": true, "days": DAYS, "tools": rows, "links": links, "names": self.names(&by)?}),
        )
    }

    /// The tool ID, with all there is to say of it; None where there is none.
    pub fn one(&self, id: &str) -> anyhow::Result<Option<Value>> {
        let (f, words, now) = (self.found()?, self.words()?, (self.clock)());
        let Some((i, t)) = f.tools.iter().enumerate().find(|(_, t)| t.id() == id) else {
            return Ok(None);
        };
        let none = Vec::new();
        let uses = f.uses.get(&i).unwrap_or(&none);
        let mut v = Tools::row(&list::read(t), uses, &words, now);
        let places = t.places.iter().map(|p| {
            json!({"agent": p.agent, "path": tilde(&p.path), "leads": if p.leads.is_empty() { String::new() } else { tilde(&p.leads) }})
        });
        v.insert("places".into(), places.collect());
        v.insert("ways".into(), ways(t, true));
        v.insert("files".into(), json!(t.files));
        v.insert("mcp".into(), t.mcp.into());
        let inside = t
            .inside
            .iter()
            .map(|x| json!({"command": x.command, "name": x.name, "text": shown(&x.text, 300)}));
        v.insert("inside".into(), inside.collect());
        let doc = t
            .doc
            .as_ref()
            .and_then(|d| list::head(d, 4 * DOC as u64))
            .unwrap_or_default();
        let body = front::body(&doc);
        v.insert("doc".into(), shown(body, DOC).into());
        // (whether there is more of it than is shown: for the page to say)
        v.insert(
            "cut".into(),
            (doc.len() >= 4 * DOC || body.chars().nth(DOC).is_some()).into(),
        );
        let who = self.who(&f.known, (i, id), uses)?;
        let kept: HashSet<&str> = who
            .iter()
            .filter_map(|w| w.get("kept").and_then(Value::as_str))
            .collect();
        let names = self.names(&kept)?;
        v.insert("who".into(), json!(who));
        Ok(Some(
            json!({"ok": true, "days": DAYS, "tool": v, "names": names}),
        ))
    }

    /// The sessions of USES, uses of the TOOL (its place among those KNOWN, its id), the last to use it first: how often,
    /// what of it, when last, and in how many of the last steps it failed, of how many where that could be told.
    fn who(&self, known: &Known, tool: (usize, &str), uses: &[Use]) -> anyhow::Result<Vec<Value>> {
        let mut by: Vec<(&str, Vec<&Use>)> = Vec::new();
        for u in uses.iter().rev() {
            match by.iter_mut().find(|(k, _)| *k == u.kept) {
                Some((_, l)) => l.push(u),
                None => by.push((&u.kept, vec![u])),
            }
        }
        by.truncate(SESSIONS);
        let last: Vec<&Use> = by
            .iter()
            .flat_map(|(_, l)| l.iter().take(LOOKED).copied())
            .collect();
        let mut ends = self.failed(known, tool, &last)?.into_iter();
        Ok(by
            .into_iter()
            .map(|(kept, l)| {
                let mut what: Vec<(&str, usize)> = Vec::new();
                for x in l.iter().flat_map(|u| &u.what) {
                    match what.iter_mut().find(|(w, _)| w == x) {
                        Some((_, n)) => *n += 1,
                        None => what.push((x, 1)),
                    }
                }
                what.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
                what.truncate(6);
                let told: Vec<bool> = ends.by_ref().take(l.len().min(LOOKED)).flatten().collect();
                json!({"kept": kept, "n": l.len(), "last": l[0].at, "what": what,
                    "bad": told.iter().filter(|b| **b).count(), "looked": told.len()})
            })
            .collect())
    }

    /// Whether the TOOL failed in each of USES, as far as that can be told: what was found before is not looked for
    /// again, and the rest is read file by file, those of the first of USES first.
    fn failed(
        &self,
        known: &Known,
        tool: (usize, &str),
        uses: &[&Use],
    ) -> anyhow::Result<Vec<Option<bool>>> {
        let now = (self.clock)();
        let paths = self.paths(uses)?;
        let key = |i: usize| {
            let u = uses[i];
            let step = (u.at.to_bits(), u.step.clone(), u.nth.0);
            (paths[i].clone(), step.0, step.1, step.2, tool.1.to_string())
        };
        let mut out = vec![None; uses.len()];
        let mut files: Vec<(&str, Vec<usize>)> = Vec::new();
        {
            let held = lock(&self.ends);
            for i in 0..uses.len() {
                match held.get(&key(i)) {
                    Some((until, bad)) if now < *until => out[i] = *bad,
                    _ => match files.iter_mut().find(|(p, _)| *p == paths[i]) {
                        Some((_, l)) => l.push(i),
                        None => files.push((&paths[i], vec![i])),
                    },
                }
            }
        }
        let mut left = LOOK;
        for (path, l) in files {
            let asked: Vec<Asked> = l
                .iter()
                .map(|i| Asked {
                    at: uses[*i].at,
                    step: &uses[*i].step,
                    nth: uses[*i].nth,
                })
                .collect();
            let most = left.min(EACH);
            let mut mine = most;
            let ends = ends::ends(path, &asked, &mut mine);
            left -= most - mine;
            let mut held = lock(&self.ends);
            if held.len() > ENDS {
                held.clear();
            }
            for (i, told) in l.into_iter().zip(ends) {
                let by = uses[i].step.split('(').next().unwrap_or_default();
                let of = |bad| known.failed(tool.0, by, &told.given, bad);
                let (until, bad) = match told.end {
                    End::Badly => (f64::INFINITY, of(true)),
                    End::Well => (f64::INFINITY, of(false)),
                    End::Silent => (f64::INFINITY, None),
                    End::Lost => (now + AGAIN, None),
                    // (it may end yet, or be read the next time)
                    End::Open | End::Unread => continue,
                };
                out[i] = bad;
                held.insert(key(i), (until, bad));
            }
        }
        Ok(out)
    }

    /// The conversation file each of USES stands in ('' where the record names none).
    fn paths(&self, uses: &[&Use]) -> anyhow::Result<Vec<String>> {
        self.book.read(|c| {
            let mut st = c.prepare("SELECT path FROM segs WHERE kept = ?1 AND n = ?2")?;
            uses.iter()
                .map(|u| {
                    let mut rows = st.query((&u.kept, u.seg))?;
                    Ok(match rows.next()? {
                        Some(r) => r.get(0)?,
                        None => String::new(),
                    })
                })
                .collect()
        })
    }
}
