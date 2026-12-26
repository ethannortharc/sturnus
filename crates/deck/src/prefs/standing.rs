//! The rules the person sets for how their agents work (brief 71): whether a change is reviewed, by whom, how often;
//! whether sub-agents are used, and on what. Read out of the settings of a scope, one laid over another, and said as an
//! agent is told them.
//!
//! In the settings of a scope (`prefs.all`, `prefs.spaces.<id>`, `prefs.projects.<id>`): `review: {when, rounds, by:
//! {kind, model, effort, fast}, other}`, `subs: {when, claude: {model, effort}, codex: {…}}`. What is not said there is
//! said by the next scope, each part by itself; what none says is not told.

use serde_json::{Map, Value, json};
use sturnus_base::py;

use super::{KINDS, Near, Pref};

/// When a change is reviewed: each before it is merged, only a large or risky one, none.
pub const REVIEWS: [&str; 3] = ["each", "big", "never"];
/// When an agent uses sub-agents: as it sees fit, only where one does the piece better or for less, never.
pub const SUBS: [&str; 3] = ["free", "spare", "never"];
/// Rounds of review one change may be given, at most.
pub const ROUNDS_MOST: u64 = 9;
/// The kind of a reviewer that is none: the person is asked.
pub const ASK: &str = "ask";

/// Who reviews: a kind of agent, on a model, at an effort, with Fast or without ('' and None: not said).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Who {
    pub kind: String,
    pub on: Pref,
    pub fast: Option<bool>,
}

impl Who {
    /// As the page sends it or the settings keep it; none for what names no agent (`ASK` where ASKS).
    pub fn of_json(v: &Value, asks: bool) -> Option<Who> {
        let kind = py::get(v, "kind").as_str()?;
        if asks && kind == ASK {
            return Some(Who {
                kind: ASK.into(),
                ..Who::default()
            });
        }
        let codex = kind == "codex";
        KINDS.contains(&kind).then(|| Who {
            kind: kind.into(),
            on: Pref::of_json(v),
            // (the one agent whose command line says it)
            fast: py::get(v, "fast").as_bool().filter(|_| codex),
        })
    }

    pub fn to_json(&self) -> Value {
        let mut out = Map::from_iter([("kind".to_string(), json!(self.kind))]);
        for (k, w) in [("model", &self.on.model), ("effort", &self.on.effort)] {
            if !w.is_empty() {
                out.insert(k.into(), json!(w));
            }
        }
        if let Some(on) = self.fast {
            out.insert("fast".into(), on.into());
        }
        out.into()
    }

    /// `Codex on gpt-6.2-sol, effort xhigh, without Fast (as a program: codex exec -m …)`
    fn said(&self) -> String {
        let mut out = agent(&self.kind).to_string();
        if !self.on.model.is_empty() {
            out += &format!(" on {}", self.on.model);
        }
        if !self.on.effort.is_empty() {
            out += &format!(", effort {}", self.on.effort);
        }
        match self.fast {
            Some(true) => out += ", with Fast",
            Some(false) => out += ", without Fast",
            None => {}
        }
        let mut argv = super::given(
            match self.kind.as_str() {
                "codex" => vec!["codex".into(), "exec".into()],
                kind => vec![kind.into(), "-p".into()],
            },
            &self.kind,
            &self.on,
        );
        if let Some(fast) = self.fast {
            let tier = if fast { "fast" } else { "default" };
            argv.extend(["-c".to_string(), format!("service_tier=\"{tier}\"")]);
        }
        // (started as a program it is told by options, whose names a session would else have to look up)
        if argv.len() > 2 {
            out += &format!(" (as a program: {})", argv.join(" "));
        }
        out
    }
}

/// What an agent is called.
fn agent(kind: &str) -> &'static str {
    match kind {
        "codex" => "Codex",
        _ => "Claude Code",
    }
}

/// Whether changes are reviewed, and how ('' , 0 and None: not said).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Review {
    pub when: String,
    pub rounds: u64,
    pub by: Option<Who>,
    /// Who does it when that one cannot be run.
    pub other: Option<Who>,
}

impl Review {
    pub fn of_json(v: &Value) -> Review {
        Review {
            when: one_of(v, &REVIEWS),
            rounds: (py::get(v, "rounds").as_u64())
                .filter(|n| (1..=ROUNDS_MOST).contains(n))
                .unwrap_or(0),
            by: Who::of_json(py::get(v, "by"), false),
            other: Who::of_json(py::get(v, "other"), true),
        }
    }

    pub fn to_json(&self) -> Value {
        let mut out = Map::new();
        if !self.when.is_empty() {
            out.insert("when".into(), json!(self.when));
        }
        if self.rounds > 0 {
            out.insert("rounds".into(), json!(self.rounds));
        }
        for (k, who) in [("by", &self.by), ("other", &self.other)] {
            if let Some(who) = who {
                out.insert(k.into(), who.to_json());
            }
        }
        out.into()
    }

    /// This, and OTHER for each part it does not say.
    fn or(self, o: Review) -> Review {
        Review {
            when: some(self.when, o.when),
            rounds: if self.rounds > 0 {
                self.rounds
            } else {
                o.rounds
            },
            by: self.by.or(o.by),
            other: self.other.or(o.other),
        }
    }

    /// As an agent is told it; '' where nothing is said.
    fn said(&self) -> String {
        if self.when == "never" {
            let by = self.by.as_ref();
            let by = by.map_or(String::new(), |w| {
                format!(" The reviewer then is {}.", w.said())
            });
            return format!(
                "Reviews: have no change reviewed by another agent, unless the person asks for it.{by}"
            );
        }
        let mut out: Vec<String> = vec![];
        match self.when.as_str() {
            "each" => out.push(
                "Have each change reviewed before it is merged, by an agent that did not write it."
                    .into(),
            ),
            "big" => out.push(
                "Have a large or a risky change (security, stored data, things that run at the same time, a release) reviewed before it is merged, by an agent that did not write it; a small one needs none."
                    .into(),
            ),
            _ => {}
        }
        if let Some(by) = &self.by {
            out.push(format!("The reviewer is {}.", by.said()));
        }
        match self.rounds {
            0 => {}
            1 => out.push("One round for a change: mend what is serious in it, then merge.".into()),
            n => out.push(format!(
                "At most {n} rounds for one change; merge as soon as a round finds nothing serious."
            )),
        }
        match self.other.as_ref().filter(|o| self.by.as_ref() != Some(o)) {
            Some(o) if o.kind == ASK => out.push(
                "When the reviewer cannot be run, stop before merging and tell the person.".into(),
            ),
            Some(o) => out.push(format!(
                "When the reviewer cannot be run, it is {} instead, and the person is told so.",
                o.said()
            )),
            None => {}
        }
        if out.is_empty() {
            return String::new();
        }
        format!("Reviews: {}", out.join(" "))
    }
}

/// Whether sub-agents are used, and what those whose definition names no model run on, for each agent that starts them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Subs {
    pub when: String,
    pub claude: Pref,
    pub codex: Pref,
}

impl Subs {
    pub fn of_json(v: &Value) -> Subs {
        Subs {
            when: one_of(v, &SUBS),
            claude: Pref::of_json(py::get(v, "claude")),
            codex: Pref::of_json(py::get(v, "codex")),
        }
    }

    pub fn to_json(&self) -> Value {
        let mut out = Map::new();
        if !self.when.is_empty() {
            out.insert("when".into(), json!(self.when));
        }
        for (k, p) in [("claude", &self.claude), ("codex", &self.codex)] {
            if !p.is_empty() {
                out.insert(k.into(), p.to_json());
            }
        }
        out.into()
    }

    /// What those run on that an agent of KIND starts.
    pub fn of(&self, kind: &str) -> &Pref {
        match kind {
            "codex" => &self.codex,
            _ => &self.claude,
        }
    }

    fn or(self, o: Subs) -> Subs {
        Subs {
            when: some(self.when, o.when),
            claude: self.claude.or(&o.claude),
            codex: self.codex.or(&o.codex),
        }
    }

    /// As an agent of KIND is told it; '' where nothing is said.
    fn said(&self, kind: &str) -> String {
        let mut out: Vec<String> = vec![];
        match self.when.as_str() {
            "free" => out.push("Use them as you see fit.".into()),
            "spare" => out.push(
                "Start one only for a piece of work that stands by itself, and only where it does it better or for less than you would; that it is faster is no reason."
                    .into(),
            ),
            "never" => out.push(
                "Start none unless the person asks for one here, or a tool you need is reached only through one."
                    .into(),
            ),
            _ => {}
        }
        let on = self.of(kind);
        let (mut names, mut runs) = (vec![], vec![]);
        if !on.model.is_empty() {
            names.push("model");
            runs.push(format!("on {}", on.model));
        }
        if !on.effort.is_empty() {
            names.push("effort");
            runs.push(format!("at effort {}", on.effort));
        }
        if !runs.is_empty() {
            out.push(format!(
                "Run one whose definition names no {} of its own {}.",
                names.join(" or "),
                runs.join(" ")
            ));
        }
        if out.is_empty() {
            return String::new();
        }
        format!("Sub-agents: {}", out.join(" "))
    }
}

/// The word V says under `when`, where it is one of WORDS.
fn one_of(v: &Value, words: &[&str]) -> String {
    let said = py::get(v, "when").as_str().unwrap_or("");
    let said = Some(said).filter(|w| words.contains(w));
    said.unwrap_or("").to_string()
}

fn some(a: String, b: String) -> String {
    if a.is_empty() { b } else { a }
}

/// What holds of the reviews where NEAR is, each part from the nearest scope that says it.
pub fn review(near: &Near) -> Review {
    near.each().fold(Review::default(), |have, s| {
        have.or(Review::of_json(py::get(s, "review")))
    })
}

/// What holds of the sub-agents there.
pub fn subs(near: &Near) -> Subs {
    near.each().fold(Subs::default(), |have, s| {
        have.or(Subs::of_json(py::get(s, "subs")))
    })
}

/// What the program of an agent is begun with, beside its own model and effort, so that what it starts by itself keeps
/// to the rules: words for its command line, and for its environment.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Begins {
    pub argv: Vec<String>,
    pub env: Vec<String>,
}

/// That of a session of KIND where NEAR is, whose program is of VERSION: what its sub-agents run on that name nothing
/// themselves, and for Codex the model of its own `/review`, where Codex does the reviews. A program that is older than
/// what it is to be given, or whose version is not known, is given none of it: it has the rules in words.
pub fn begins(near: &Near, kind: &str, version: &str) -> Begins {
    let (subs, review) = (subs(near), review(near));
    let on = subs.of(kind);
    let mut out = Begins::default();
    if kind == "claude" {
        for (name, v, since) in [
            // (an older one took it over the model a definition names)
            ("CLAUDE_CODE_SUBAGENT_MODEL", &on.model, [2, 1, 251]),
            ("CLAUDE_CODE_SUBAGENT_EFFORT", &on.effort, [2, 1, 315]),
        ] {
            if !v.is_empty() && is_from(version, since) {
                out.env.push(format!("{name}={v}"));
            }
        }
    } else if kind == "codex" && is_from(version, [0, 173, 0]) {
        let by = review.by.filter(|w| w.kind == "codex");
        let by = by.map_or(String::new(), |w| w.on.model);
        for (key, v) in [
            ("agents.default_subagent_model", &on.model),
            ("agents.default_subagent_reasoning_effort", &on.effort),
            ("review_model", &by),
        ] {
            if !v.is_empty() {
                out.argv
                    .extend(["-c".to_string(), format!("{key}=\"{v}\"")]);
            }
        }
    }
    out
}

/// Whether VERSION (`2.1.336`) is LEAST or a later one.
fn is_from(version: &str, least: [u64; 3]) -> bool {
    let core = version.split(['-', '+', ' ']).next().unwrap_or("");
    let parts: Option<Vec<u64>> = core.split('.').map(|n| n.parse().ok()).collect();
    parts.is_some_and(|p| p.len() == 3 && p[..] >= least[..])
}

/// What stands before the rules an agent is told.
pub const HEAD: &str = "The person's standing rules for their agents, set by them on Sturnus's page. What they say in this session goes before these; these go before what files of instructions, skills and notes say of the same thing.";

/// The rules that hold where NEAR is, as an agent of KIND is told them; '' where there are none.
pub fn told(near: &Near, kind: &str) -> String {
    let mut lines: Vec<String> = [review(near).said(), subs(near).said(kind)]
        .into_iter()
        .filter(|l| !l.is_empty())
        .map(|l| format!("- {l}"))
        .collect();
    let words = near.words();
    for (what, text) in [
        ("", &words.all),
        ("For this workspace: ", &words.space),
        ("For this project: ", &words.project),
    ] {
        if !text.is_empty() {
            lines.push(format!("{what}{text}"));
        }
    }
    if lines.is_empty() {
        return String::new();
    }
    format!("{HEAD}\n{}", lines.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(cfg: &Value) -> Near<'_> {
        Near::by_ids(cfg, &["m-1".to_string()], "w-1")
    }

    #[test]
    fn each_part_is_the_nearest_s_that_says_it() {
        let cfg = json!({"prefs": {
            "all": {
                "review": {"when": "each", "rounds": 3, "by": {"kind": "codex", "model": "gpt-6.2-sol", "effort": "xhigh", "fast": false},
                    "other": {"kind": "ask"}},
                "subs": {"when": "spare", "claude": {"model": "opus", "effort": "high"}},
                "words": "Say less.",
            },
            "spaces": {"w-1": {"review": {"rounds": 1}, "subs": {"claude": {"effort": "max"}, "codex": {"model": "gpt-6.2-sol"}}, "words": "In English."}},
            "projects": {"m-1": {"review": {"by": {"kind": "claude", "model": "opus"}}, "subs": {"when": "never"}, "words": "Test first."}},
        }});
        let r = review(&near(&cfg));
        assert_eq!(
            r.to_json(),
            json!({"when": "each", "rounds": 1, "by": {"kind": "claude", "model": "opus"}, "other": {"kind": "ask"}})
        );
        let s = subs(&near(&cfg));
        assert_eq!(
            s.to_json(),
            json!({"when": "never", "claude": {"model": "opus", "effort": "max"}, "codex": {"model": "gpt-6.2-sol", "effort": ""}})
        );
        assert_eq!(
            told(&near(&cfg), "claude"),
            format!(
                "{HEAD}\n- Reviews: Have each change reviewed before it is merged, by an agent that did not write it. The reviewer is Claude Code on opus (as a program: claude -p --model opus). One round for a change: mend what is serious in it, then merge. When the reviewer cannot be run, stop before merging and tell the person.\n- Sub-agents: Start none unless the person asks for one here, or a tool you need is reached only through one. Run one whose definition names no model or effort of its own on opus at effort max.\nSay less.\nFor this workspace: In English.\nFor this project: Test first."
            )
        );
        assert_eq!(told(&near(&json!({})), "claude"), "");
    }

    #[test]
    fn a_program_is_begun_with_what_its_version_knows() {
        let cfg = json!({"prefs": {"all": {
            "review": {"by": {"kind": "codex", "model": "gpt-6.2-sol"}},
            "subs": {"claude": {"model": "opus", "effort": "high"}, "codex": {"effort": "low"}},
        }}});
        let of = |kind: &str, version: &str| {
            let b = begins(&near(&cfg), kind, version);
            (b.argv.join(" "), b.env.join(" "))
        };
        let model = "CLAUDE_CODE_SUBAGENT_MODEL=opus";
        for (kind, version, argv, env) in [
            (
                "claude",
                "2.1.357",
                "",
                format!("{model} CLAUDE_CODE_SUBAGENT_EFFORT=high"),
            ),
            ("claude", "2.1.314", "", model.to_string()),
            ("claude", "2.1.250", "", String::new()),
            ("claude", "", "", String::new()),
            ("codex", "0.172.9", "", String::new()),
            (
                "codex",
                "0.173.0",
                "-c agents.default_subagent_reasoning_effort=\"low\" -c review_model=\"gpt-6.2-sol\"",
                String::new(),
            ),
            (
                "codex",
                "1.0.0",
                of("codex", "0.173.0").0.leak(),
                String::new(),
            ),
        ] {
            assert_eq!(
                of(kind, version),
                (argv.to_string(), env),
                "{kind} {version}"
            );
        }
        assert_eq!(
            begins(&near(&json!({})), "claude", "2.1.357"),
            Begins::default()
        );
    }

    #[test]
    fn what_is_no_rule_is_not_taken_for_one() {
        let r = Review::of_json(&json!({
            "when": "sometimes", "rounds": 12, "by": {"kind": "ask"}, "other": {"kind": "claude", "model": "--x", "effort": "Hi there", "fast": true},
        }));
        assert_eq!(r.to_json(), json!({"other": {"kind": "claude"}}));
        assert_eq!(Review::of_json(&json!("each")), Review::default());
        assert_eq!(
            Subs::of_json(&json!({"when": "each", "claude": "opus"})),
            Subs::default()
        );
    }
}
