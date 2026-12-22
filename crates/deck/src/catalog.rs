//! The models each agent has, as the agent itself keeps them on this machine: Claude Code in the list it fetches for
//! its own menu (`cache/model-catalog/*-cc.json` under its folder), Codex in `models_cache.json`. Both files are the
//! agents' own and may change shape: what is not understood is left out, and nothing is ever written there.
//!
//! A name such as `opus` stands for the newest of its family, and which that is changes when its maker brings out
//! another. So each comes with the version it stands for now, and beside them stand the versions by their own names,
//! for a choice that is to stay what it is.

use std::path::Path;

use serde_json::{Value, json};
use sturnus_base::py;

use crate::prefs::word_ok;

/// The names Claude Code takes for the newest of each family.
const FAMILIES: [(&str, &str); 4] = [
    ("fable", "Fable"),
    ("opus", "Opus"),
    ("sonnet", "Sonnet"),
    ("haiku", "Haiku"),
];
const EFFORTS: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];
/// Models read of a list at most, and characters of a name.
const MOST: usize = 60;
const NAME_MOST: usize = 40;
const EFFORTS_MOST: usize = 12;
/// Lists of Claude Code's looked at, the newest files first, and the bytes a file of an agent's own is read of.
const LISTS_MOST: usize = 8;
const SIZE_MOST: u64 = 4 << 20;

/// Where Claude Code keeps its settings, and Codex its own.
pub(crate) fn own_files() -> (String, String) {
    let dir = |var: &str, usual: &str| {
        std::env::var(var)
            .ok()
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| py::expanduser(usual))
    };
    (
        format!("{}/settings.json", dir("CLAUDE_CONFIG_DIR", "~/.claude")),
        format!("{}/config.toml", dir("CODEX_HOME", "~/.codex")),
    )
}

/// The text of a file of an agent's own: a plain file, of a size such a file has. (A page waits for it.)
pub(crate) fn own_text(file: &Path) -> Option<String> {
    let m = std::fs::metadata(file).ok()?;
    (m.is_file() && m.len() <= SIZE_MOST)
        .then(|| std::fs::read_to_string(file).ok())
        .flatten()
}

pub(crate) fn own_json(file: &Path) -> Option<Value> {
    serde_json::from_str(own_text(file)?.trim_start_matches('\u{feff}')).ok()
}

/// A file of Codex's own folder.
pub(crate) fn codex_file(name: &str) -> Option<Value> {
    let (_, conf) = own_files();
    own_json(&Path::new(&conf).parent()?.join(name))
}

/// Whether M is a model of Claude Code's by name: one of a family's newest, or one version by its own.
pub fn claude_word(m: &str) -> bool {
    FAMILIES.iter().any(|(id, _)| *id == m) || (m.starts_with("claude-") && word_ok("model", m))
}

fn name_of(m: &Value, key: &str, id: &str) -> String {
    match py::text(py::get(m, key)).trim() {
        "" => id.to_string(),
        n => n.chars().take(NAME_MOST).collect(),
    }
}

fn efforts_of(list: &Value) -> Vec<&str> {
    let mut all: Vec<&str> = vec![];
    for e in list.as_array().into_iter().flatten().take(MOST) {
        if let Some(e) = e.as_str()
            && !e.is_empty()
            && word_ok("effort", e)
            && !all.contains(&e)
        {
            all.push(e);
        }
    }
    all.truncate(EFFORTS_MOST);
    all
}

/// Claude Code's own list: the newest there is (it keeps one for each account).
fn claude_list() -> Option<Value> {
    let (conf, _) = own_files();
    let dir = Path::new(&conf).parent()?.join("cache/model-catalog");
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter(|f| f.file_name().to_string_lossy().ends_with("-cc.json"))
        .filter_map(|f| Some((std::fs::metadata(f.path()).ok()?.modified().ok()?, f.path())))
        .collect();
    files.sort_by(|a, b| b.cmp(a));
    files
        .iter()
        .take(LISTS_MOST)
        .filter_map(|(_, f)| own_json(f))
        .filter(|v| at(v, &["catalog", "config", "models"]).is_array())
        .max_by(|a, b| {
            let t = |v| py::num0(py::get(v, "fetchedAt"));
            t(a).total_cmp(&t(b))
        })
        .map(|v| at(&v, &["catalog", "config"]).clone())
}

fn at<'a>(v: &'a Value, path: &[&str]) -> &'a Value {
    path.iter().fold(v, |v, k| py::get(v, k))
}

/// Claude Code's: first the names that stand for the newest of a family (`alias`, with `now` and `now_name`: the
/// version that is today), then the versions, in the order of its own menu. `{id, name, efforts}`, with `needs` (the
/// program it wants at least; for a name, for it to stand for `now`) and `gone` (no longer to be had).
pub fn claude() -> Vec<Value> {
    let list = claude_list().unwrap_or(Value::Null);
    let models: Vec<Value> = py::get(&list, "models")
        .as_array()
        .into_iter()
        .flatten()
        .take(MOST)
        .filter_map(|m| {
            let id = py::get(m, "id").as_str().filter(|id| claude_word(id))?;
            let mut v = json!({"id": id, "name": name_of(m, "name", id), "efforts": efforts_of(at(m, &["runtime", "effort_levels"]))});
            let needs = py::get(m, "min_claude_code_version").as_str().unwrap_or("");
            if !needs.is_empty() && needs.chars().all(|c| c.is_ascii_digit() || c == '.') {
                v["needs"] = needs.into();
            }
            if py::truthy(py::get(m, "disabled")) {
                v["gone"] = true.into();
            }
            Some(v)
        })
        .collect();
    let newest = FAMILIES.iter().map(|(id, name)| {
        let to = at(&list, &["provider_alias_targets", id, "default"]);
        match models
            .iter()
            .find(|m| m["id"] == *to && m.get("gone").is_none())
        {
            Some(m) => {
                let mut v = json!({"id": id, "name": name, "alias": true, "now": m["id"], "now_name": m["name"], "efforts": m["efforts"]});
                // (an older program takes the name for the newest that it knows itself)
                if let Some(needs) = m.get("needs") {
                    v["needs"] = needs.clone();
                }
                v
            }
            None => json!({"id": id, "name": name, "alias": true, "efforts": EFFORTS}),
        }
    });
    newest.chain(models.iter().cloned()).collect()
}

/// Codex's, each one version, the first choice first: `{id, name, efforts}`.
pub fn codex() -> Vec<Value> {
    let Some(list) = codex_file("models_cache.json") else {
        return vec![];
    };
    let mut all: Vec<(f64, Value)> = py::get(&list, "models")
        .as_array()
        .into_iter()
        .flatten()
        .take(MOST)
        .filter(|m| py::get(m, "visibility") == "list")
        .filter_map(|m| {
            let id = py::get(m, "slug")
                .as_str()
                .filter(|s| !s.is_empty() && word_ok("model", s))?;
            let levels: Value = py::get(m, "supported_reasoning_levels")
                .as_array()
                .into_iter()
                .flatten()
                .map(|l| py::get(l, "effort").clone())
                .collect();
            let v = json!({"id": id, "name": name_of(m, "display_name", id), "efforts": efforts_of(&levels)});
            Some((py::num0(py::get(m, "priority")), v))
        })
        .collect();
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    all.into_iter().map(|(_, m)| m).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_model_is_a_family_s_newest_or_one_version_by_its_own_name() {
        for yes in [
            "opus",
            "haiku",
            "claude-opus-5-5",
            "claude-haiku-4-5-20251001",
        ] {
            assert!(claude_word(yes), "{yes}");
        }
        for no in ["", "gpt-6", "--model", "claude", "claude-x y", "opus;rm"] {
            assert!(!claude_word(no), "{no}");
        }
    }

    #[test]
    fn only_a_plain_file_of_a_fitting_size_is_read() {
        let dir = tempfile::tempdir().unwrap();
        let at = |n: &str| dir.path().join(n);
        std::fs::write(at("a"), "{\"a\": 1}").unwrap();
        assert_eq!(own_json(&at("a")), Some(json!({"a": 1})));
        std::fs::File::create(at("big"))
            .unwrap()
            .set_len(SIZE_MOST + 1)
            .unwrap();
        // (a pipe with nobody at its other end: opened, it would be waited for)
        let made = std::process::Command::new("/usr/bin/mkfifo")
            .arg(at("pipe"))
            .status();
        assert!(made.is_ok_and(|s| s.success()));
        std::os::unix::fs::symlink(at("pipe"), at("link")).unwrap();
        for no in ["big", "pipe", "link", "none", ""] {
            assert_eq!(own_text(&at(no)), None, "{no}");
        }
        assert_eq!(
            efforts_of(&json!(["low", "low", 7, "HIGH", "max"])),
            ["low", "max"]
        );
    }
}
