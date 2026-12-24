//! The settings: read with what is usual laid under them, and saved a part at a time. (`sturnus`: `DEFAULTS`,
//! `config`, `save_config`, `MODEL_DEFAULT`, `ROLES`, `SOURCES`, `model_for`, `model_label`, `secret`, `put_secret`,
//! `WORK_LANG`.)

use std::path::{Path, PathBuf};
use std::sync::RwLock;

use serde_json::{Map, Value, json};
use sturnus_base::{paths, py};

use crate::access::write_private;

/// What holds when the settings file says nothing of it.
pub fn defaults() -> Value {
    json!({
        "host": "127.0.0.1", "port": 7788, "pane_titles": true,
        // (tasks nobody touches: one that waited on the person this many days with no session on it is put aside (needs), so
        // is one "under way" with no session (doing); an ended one is archived after `closed` days, one put aside after `backlog`)
        "task_days": {"needs": 7, "doing": 14, "closed": 7, "backlog": 30},
        // (a session idle this many days has its terminal closed; it goes on in a new one when taken up again. 0: never)
        "rest_days": 7,
        // (what a new session runs; add your own flags here)
        "launch": {"claude": ["claude"], "codex": ["codex"]},
        "summarizer": {"cmd": ["claude", "-p", "--model", "haiku", "--no-session-persistence", "--strict-mcp-config",
                               "--setting-sources", "project", "--disable-slash-commands", "--tools="],
                       // or {"url": "https://.../v1", "model": "...", "key_env": "MY_KEY"} (OpenAI-compatible)
                       "api": null,
                       "every_working": 90, "every_other": 20},
        // (looking back: a report of each day, week, month and year, written by itself; look: a week's report also searches
        // the web for what is new on its subjects; flows: what that looks for, the person's own list in place of the usual)
        "review": {"on": true, "look": true},
    })
}

/// The settings as they hold now: the usual ones with the file's laid over them (a part that is a table in both is
/// merged a key at a time, one level deep). A file that is not there or no JSON changes nothing. What an earlier
/// version kept there for Cursor (how it is started, the agent of a new session) is passed over, and stays in the file.
pub fn config() -> Value {
    config_at(&paths::conf())
}

pub fn config_at(file: &Path) -> Value {
    let mut c = defaults();
    if let Some(Value::Object(mine)) = sturnus_base::get(file) {
        let c = c.as_object_mut().expect("the defaults are a table");
        for (k, v) in mine {
            match (c.get_mut(&k), &v) {
                (Some(Value::Object(have)), Value::Object(more)) => have.extend(more.clone()),
                _ => {
                    c.insert(k, v);
                }
            }
        }
        if let Some(Value::Object(launch)) = c.get_mut("launch") {
            launch.shift_remove("cursor");
        }
        if c.get("new_kind").and_then(Value::as_str) == Some("cursor") {
            c.shift_remove("new_kind");
        }
    }
    c
}

/// A part of the settings saved: what the file held, with `patch` laid over it.
pub fn save_config(patch: &Map<String, Value>) -> std::io::Result<()> {
    save_config_at(&paths::conf(), patch)
}

pub fn save_config_at(file: &Path, patch: &Map<String, Value>) -> std::io::Result<()> {
    // (one save at a time in this process: what a save reads from the file and what it writes back are one step, so
    // that a save does not write over what another has just changed; they also share the file written before the
    // rename)
    static SAVING: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _one = SAVING.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut c = match sturnus_base::get(file) {
        Some(Value::Object(c)) => c,
        _ => Map::new(),
    };
    c.extend(patch.clone());
    sturnus_base::put(file, &Value::Object(c), true)
}

/// The settings a running deck holds: read once, changed in place, each change saved.
pub struct Config {
    file: PathBuf,
    value: RwLock<Value>,
}

impl Config {
    pub fn load() -> Config {
        Self::load_at(&paths::conf())
    }

    pub fn load_at(file: &Path) -> Config {
        Config {
            file: file.to_path_buf(),
            value: RwLock::new(config_at(file)),
        }
    }

    /// All of them, as they hold now.
    pub fn all(&self) -> Value {
        self.value.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// One of them (`cfg.get(key)`): null when it is not set.
    pub fn get(&self, key: &str) -> Value {
        self.value
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .get(key)
            .cloned()
            .unwrap_or(Value::Null)
    }

    /// Set some of them for the running program alone: nothing is saved (`d.cfg['pane_titles'] = False` in
    /// `sturnus check`, which names no panes).
    pub fn hold(&self, patch: Map<String, Value>) {
        let mut value = self.value.write().unwrap_or_else(|e| e.into_inner());
        if let Some(c) = value.as_object_mut() {
            c.extend(patch);
        }
    }

    /// Set some of them only once they are saved: the file first, and the running deck when that held, so that a
    /// change which did not reach the file does not hold in the running deck either (for a switch that lets the deck
    /// spend: one that could not be saved is not on). Two such changes are saved in the order they hold.
    pub fn set_saved(&self, patch: Map<String, Value>) -> std::io::Result<()> {
        let mut value = self.value.write().unwrap_or_else(|e| e.into_inner());
        save_config_at(&self.file, &patch)?;
        if let Some(c) = value.as_object_mut() {
            c.extend(patch);
        }
        Ok(())
    }

    /// A plugin's settings (`plugins.ID`) changed, only once saved (as `set_saved`): CHANGE is given them as they
    /// stand, under the lock the settings are written under, so that what another change saved a moment before, of
    /// this plugin or of another, is not written over by a copy read earlier.
    pub fn plugin_saved(
        &self,
        id: &str,
        change: impl FnOnce(&mut Map<String, Value>),
    ) -> std::io::Result<()> {
        let mut value = self.value.write().unwrap_or_else(|e| e.into_inner());
        let mut plugins = match value.get("plugins") {
            Some(Value::Object(p)) => p.clone(),
            _ => Map::new(),
        };
        let mut mine = match plugins.get(id) {
            Some(Value::Object(p)) => p.clone(),
            _ => Map::new(),
        };
        change(&mut mine);
        plugins.insert(id.into(), Value::Object(mine));
        let mut patch = Map::new();
        patch.insert("plugins".into(), Value::Object(plugins));
        save_config_at(&self.file, &patch)?;
        if let Some(c) = value.as_object_mut() {
            c.extend(patch);
        }
        Ok(())
    }

    /// A setting that is a table (KEY) changed, only once saved (as `set_saved`): CHANGE is given it as it stands,
    /// under the lock the settings are written under.
    pub fn part_saved(
        &self,
        key: &str,
        change: impl FnOnce(&mut Map<String, Value>),
    ) -> std::io::Result<()> {
        let mut value = self.value.write().unwrap_or_else(|e| e.into_inner());
        let mut mine = match value.get(key) {
            Some(Value::Object(p)) => p.clone(),
            _ => Map::new(),
        };
        change(&mut mine);
        let mut patch = Map::new();
        patch.insert(key.into(), Value::Object(mine));
        save_config_at(&self.file, &patch)?;
        if let Some(c) = value.as_object_mut() {
            c.extend(patch);
        }
        Ok(())
    }

    /// Set some of them for the running deck, and save those (`self.cfg[k] = v; save_config({k: v})`).
    pub fn set(&self, patch: Map<String, Value>) -> std::io::Result<()> {
        {
            let mut value = self.value.write().unwrap_or_else(|e| e.into_inner());
            if let Some(c) = value.as_object_mut() {
                c.extend(patch.clone());
            }
        }
        save_config_at(&self.file, &patch)
    }
}

// ---------- a project's package kept current by the deck ----------

/// How the deck keeps packages current (`pack_auto`): `follow` the commits once they have stood a while (the usual),
/// once a `daily` run, or `off`.
pub const PACK_AUTO: [&str; 3] = ["follow", "daily", "off"];
/// Steps a day that ask a model, for one package, at most (`pack_per_day`), when the settings say nothing of it.
pub const PACK_PER_DAY: i64 = 6;

/// The setting `pack_auto` as it holds: one of `PACK_AUTO`, the usual (`follow`) when it is not set or is none of them.
pub fn pack_auto(cfg: &Value) -> &'static str {
    let set = py::get(cfg, "pack_auto").as_str().unwrap_or("");
    PACK_AUTO
        .iter()
        .find(|m| **m == set)
        .copied()
        .unwrap_or(PACK_AUTO[0])
}

/// Steps a day that ask a model, for all packages together, at most (`pack_all_per_day`), when the settings say
/// nothing of it: with many projects followed, six a project is more than a person means to spend in a day.
pub const PACK_ALL_PER_DAY: i64 = 12;

/// A setting that is a whole number from 0 up, USUAL when it is not set or is none.
fn whole(cfg: &Value, key: &str, usual: i64) -> i64 {
    match py::get(cfg, key) {
        Value::Number(n) => n
            .as_i64()
            .or_else(|| n.as_f64().map(|f| f as i64))
            .unwrap_or(usual)
            .max(0),
        _ => usual,
    }
}

/// The setting `pack_per_day` as it holds: a whole number from 0 up, `PACK_PER_DAY` when it is not set or is none.
pub fn pack_per_day(cfg: &Value) -> i64 {
    whole(cfg, "pack_per_day", PACK_PER_DAY)
}

/// The setting `pack_all_per_day` as it holds: a whole number from 0 up, `PACK_ALL_PER_DAY` when it is not set or is
/// none.
pub fn pack_all_per_day(cfg: &Value) -> i64 {
    whole(cfg, "pack_all_per_day", PACK_ALL_PER_DAY)
}

/// The setting `pack_on` as it holds: whether the deck keeps packages at all (reads git for them, brings them up to
/// date, shows their pages). On unless it is set to `false`: anything else there is not a word to turn it off by.
pub fn pack_on(cfg: &Value) -> bool {
    !matches!(py::get(cfg, "pack_on"), Value::Bool(false))
}

/// The setting `sessions_start` as it holds: whether a session may have the deck start another (`amail session start`,
/// `amail pass` where none is open on the project, `amail team start`). On unless it is set to `false`.
pub fn sessions_start(cfg: &Value) -> bool {
    !matches!(py::get(cfg, "sessions_start"), Value::Bool(false))
}

// ---------- going on after a usage limit ----------

/// The words typed into a session whose usage limit started anew, to have it go on, when the settings name none.
pub const GO_ON_WORDS: &str = "continue";
/// The most characters those words may have.
pub const GO_ON_WORDS_MOST: usize = 200;

/// Whether a session whose turn ended on a usage limit is had to go on by the deck once the limit starts anew (the
/// settings' `go_on`; on unless it says otherwise, as the agents' own is). Switched off, the deck types nothing and
/// presses no key for it; what an agent does by itself is its own.
pub fn go_on(cfg: &Value) -> bool {
    !matches!(py::get(cfg, "go_on"), Value::Bool(false))
}

/// Whether WORDS may be typed to have a session go on: some text, `GO_ON_WORDS_MOST` characters at most, and no
/// control character (a line break, a tab, an escape: each would be a key of its own in the terminal).
pub fn go_on_words_ok(words: &str) -> bool {
    !py::strip(words).is_empty()
        && !words.chars().any(char::is_control)
        && sturnus_base::py_len(words) <= GO_ON_WORDS_MOST
}

/// The words typed for it (the settings' `go_on_words`, when `go_on_words_ok`; anything else is `GO_ON_WORDS`). Read
/// again at each typing, so words set by hand in the file are held to the same.
pub fn go_on_words(cfg: &Value) -> String {
    match py::get(cfg, "go_on_words") {
        Value::String(s) if go_on_words_ok(s) => py::strip(s).to_string(),
        _ => GO_ON_WORDS.into(),
    }
}

// ---------- the mail's guards ----------

/// The numbers of the guards against mail that runs on between sessions (`mail_guard`: `{"same": 600, "burst": [30,
/// 60], "fast": [12, 300], "long": 24}`, seconds and counts, 0 switching that guard off), as they hold: what the
/// settings say laid over the usual ones (`sturnus_mail::guard::Limits::of`). The program hands this to amail.
pub fn mail_guard(cfg: &Value) -> sturnus_mail::guard::Limits {
    sturnus_mail::guard::Limits::of(py::get(cfg, "mail_guard"))
}

// ---------- the models each kind of work is given to ----------

pub const ROLES: [(&str, &str, &str); 4] = [
    ("summary", "总结模型", "summary"),
    ("assist", "辅助模型", "assistant"),
    ("report", "简报模型", "briefing"),
    ("bot", "bot", "bot"),
];
pub const SOURCES: [(&str, &str); 4] = [
    ("claude", "Claude Code"),
    ("codex", "Codex"),
    ("pi", "pi"),
    ("api", "OpenAI 兼容接口"),
];
/// (the agents a job with tools may run on: those whose own tools can all be taken away. pi's cannot)
pub const TOOL_SOURCES: [&str; 3] = ["claude", "codex", "api"];
/// (the roles whose work is done with tools)
pub const TOOL_ROLES: [&str; 1] = ["bot"];

fn model_default(role: &str) -> Option<Value> {
    // (report: the days', weeks', months' and years' reports — few, long, and read closely)
    Some(match role {
        "summary" => json!({"source": "claude", "model": "haiku"}),
        "assist" | "report" | "bot" => json!({"source": "claude", "model": "sonnet"}),
        _ => return None,
    })
}

pub fn source_name(source: &str) -> &str {
    SOURCES
        .iter()
        .find(|(k, _)| *k == source)
        .map_or(source, |(_, name)| name)
}

/// The model a kind of work is given to: the usual one with the person's choice laid over it. `cfg` is the settings;
/// `role` must be one of `ROLES` (else none).
pub fn model_for(cfg: &Value, role: &str) -> Option<Map<String, Value>> {
    let mut m = model_default(role)?.as_object().cloned()?;
    let chosen = |r: &str| py::get(py::get(cfg, "models"), r).clone();
    if role == "report" && !py::truthy(&chosen(role)) && py::truthy(&chosen("assist")) {
        // (none chosen for the reports: the one chosen for the assistant, with its key)
        m = model_for(cfg, "assist")?;
        m.insert("key_of".into(), json!("assist"));
    }
    if let Value::Object(mine) = chosen(role) {
        m.extend(mine);
    }
    let old = py::get(py::get(cfg, "summarizer"), "api").clone();
    if role == "summary" && py::truthy(&old) && !py::truthy(&chosen("summary")) {
        // (a setting from before the models page)
        m = Map::new();
        m.insert("source".into(), json!("api"));
        for k in ["model", "url", "key_env"] {
            m.insert(k.into(), py::get(&old, k).clone());
        }
    }
    Some(m)
}

pub fn model_label(cfg: &Value, role: &str) -> String {
    let m = model_for(cfg, role).unwrap_or_default();
    let model = m
        .get("model")
        .filter(|v| py::truthy(v))
        .map(py::text)
        .unwrap_or_else(|| "默认模型".to_string());
    let source = m.get("source").map(py::text).unwrap_or_default();
    format!("{model} · {}", source_name(&source))
}

/// (the agents' working language: what the models write for the person — summaries, reports, answers, drafts)
pub fn work_lang(lang: &str) -> &'static str {
    match lang {
        "en" => {
            "\n\n（工作语言：English。上面要求里说「中文」「汉字」的地方一律改成英文：给人看的文字都用英文写，长度按英文算，14 个汉字约 6 个英文单词，40 个汉字约 18 个单词；JSON 的键名，以及 status、by、verdict 这类约定的取值照旧。）"
        }
        _ => "",
    }
}

// ---------- keys kept apart from the settings (0600) ----------

pub fn secrets_path() -> PathBuf {
    paths::conf()
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_default()
        .join("secrets.json")
}

pub fn secret(role: &str) -> String {
    secret_at(&secrets_path(), role)
}

pub fn secret_at(file: &Path, role: &str) -> String {
    match sturnus_base::get(file) {
        Some(Value::Object(data)) => data.get(role).map(py::text).unwrap_or_default(),
        _ => String::new(),
    }
}

pub fn put_secret(role: &str, key: &str) -> std::io::Result<()> {
    put_secret_at(&secrets_path(), role, key)
}

pub fn put_secret_at(file: &Path, role: &str, key: &str) -> std::io::Result<()> {
    let mut data = match sturnus_base::get(file) {
        Some(Value::Object(data)) => data,
        _ => Map::new(),
    };
    data.insert(role.to_string(), json!(key));
    write_private(file, &Value::Object(data))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_is_laid_over_what_is_usual_one_level_deep() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("conf/config.json");
        assert_eq!(config_at(&file)["port"], 7788);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(
            &file,
            r#"{"port": 7801, "review": {"on": false}, "launch": {"claude": ["x"]}, "mine": 1, "new_kind": "codex"}"#,
        )
        .unwrap();
        let c = config_at(&file);
        assert_eq!(
            (&c["port"], &c["review"], &c["mine"]),
            (&json!(7801), &json!({"on": false, "look": true}), &json!(1))
        );
        assert_eq!(c["launch"], json!({"claude": ["x"], "codex": ["codex"]}));
        assert_eq!(c["new_kind"], "codex");
        std::fs::write(&file, "{not json").unwrap();
        assert_eq!(config_at(&file), defaults());
    }

    /// What an earlier version kept for Cursor: nothing holds of it, and a save leaves it where it is.
    #[test]
    fn what_is_set_for_cursor_is_passed_over_and_stays_in_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("config.json");
        let was = json!({"launch": {"cursor": ["cursor-agent", "--x"], "codex": ["codex", "-m", "a"]}, "new_kind": "cursor",
                         "prefs": {"all": {"cursor": {"model": "z"}}}});
        std::fs::write(&file, was.to_string()).unwrap();
        let cfg = Config::load_at(&file);
        assert_eq!(
            cfg.get("launch"),
            json!({"claude": ["claude"], "codex": ["codex", "-m", "a"]})
        );
        assert_eq!(cfg.get("new_kind"), Value::Null);
        cfg.part_saved("prefs", |p| {
            p.insert("projects".into(), json!({}));
        })
        .unwrap();
        cfg.set(json!({"port": 7802}).as_object().unwrap().clone())
            .unwrap();
        let mut want = was;
        want["port"] = json!(7802);
        want["prefs"]["projects"] = json!({});
        assert_eq!(sturnus_base::get(&file).unwrap(), want);
    }

    #[test]
    fn a_part_saved_leaves_the_rest_of_the_file_as_it_was() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("conf/config.json");
        let cfg = Config::load_at(&file);
        cfg.set(json!({"work_lang": "en"}).as_object().unwrap().clone())
            .unwrap();
        cfg.set(json!({"port": 7802}).as_object().unwrap().clone())
            .unwrap();
        assert_eq!(
            sturnus_base::get(&file).unwrap(),
            json!({"work_lang": "en", "port": 7802})
        );
        assert_eq!(
            (cfg.get("work_lang"), cfg.get("port"), cfg.get("nothing")),
            (json!("en"), json!(7802), Value::Null)
        );
        assert!(
            std::fs::read_to_string(&file)
                .unwrap()
                .contains("\n  \"port\": 7802")
        ); // (indented, as the Python writes it)
    }

    #[test]
    fn the_package_settings_are_the_usual_ones_unless_set_as_they_may_be() {
        assert_eq!(
            (pack_auto(&json!({})), pack_per_day(&json!({}))),
            ("follow", 6)
        );
        for (set, want) in [
            ("daily", "daily"),
            ("off", "off"),
            ("follow", "follow"),
            ("never", "follow"),
        ] {
            assert_eq!(pack_auto(&json!({"pack_auto": set})), want);
        }
        assert_eq!(pack_auto(&json!({"pack_auto": 1})), "follow");
        for (set, want) in [
            (json!(2), 2),
            (json!(0), 0),
            (json!(-3), 0),
            (json!(3.7), 3),
            (json!("9"), 6),
        ] {
            assert_eq!(pack_per_day(&json!({"pack_per_day": set})), want);
        }
    }

    #[test]
    fn the_model_of_a_kind_of_work_is_the_usual_one_unless_chosen() {
        let m = |cfg: Value, role: &str| Value::Object(model_for(&cfg, role).unwrap());
        assert_eq!(
            m(json!({}), "summary"),
            json!({"source": "claude", "model": "haiku"})
        );
        assert_eq!(
            m(json!({}), "report"),
            json!({"source": "claude", "model": "sonnet"})
        );
        // (none chosen for the reports: the one chosen for the assistant, with its key)
        let mine =
            json!({"models": {"assist": {"source": "api", "url": "http://x/v1", "model": "m"}}});
        assert_eq!(
            m(mine.clone(), "report"),
            json!({"source": "api", "model": "m", "url": "http://x/v1", "key_of": "assist"})
        );
        assert_eq!(
            m(json!({"models": {"report": {"model": "opus"}}}), "report"),
            json!({"source": "claude", "model": "opus"})
        );
        // (a setting from before the models page)
        let old =
            json!({"summarizer": {"api": {"url": "http://y/v1", "model": "s", "key_env": "K"}}});
        assert_eq!(
            m(old, "summary"),
            json!({"source": "api", "model": "s", "url": "http://y/v1", "key_env": "K"})
        );
        assert!(model_for(&json!({}), "nothing").is_none());
        assert_eq!(model_label(&json!({}), "summary"), "haiku · Claude Code");
        assert_eq!(
            model_label(
                &json!({"models": {"assist": {"source": "codex", "model": ""}}}),
                "assist"
            ),
            "默认模型 · Codex"
        );
    }

    #[test]
    fn a_plugin_s_settings_change_from_what_they_are_when_saved() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("conf/config.json");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(
            &file,
            r#"{"plugins": {"apps": {"on": true}}, "port": 7801}"#,
        )
        .unwrap();
        let c = Config::load_at(&file);
        c.plugin_saved("news", |m| {
            assert!(m.is_empty());
            m.insert("on".into(), json!(true));
        })
        .unwrap();
        // (each change is made from what stands when it is saved: the one before it is there, another plugin's too)
        c.plugin_saved("news", |m| {
            assert_eq!(m.get("on"), Some(&json!(true)));
            m.insert("writer".into(), json!({"source": "codex"}));
        })
        .unwrap();
        c.plugin_saved("apps", |m| {
            m.insert("x".into(), json!(1));
        })
        .unwrap();
        c.plugin_saved("news", |m| {
            m.remove("on");
        })
        .unwrap();
        let want = json!({"apps": {"on": true, "x": 1}, "news": {"writer": {"source": "codex"}}});
        assert_eq!(c.get("plugins"), want);
        let kept: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(
            (kept["plugins"].clone(), kept["port"].clone()),
            (want.clone(), json!(7801))
        );
        // (many at once, each its own key of its own plugin or of a shared one: none is written over by another's
        // copy read a moment earlier)
        let c = std::sync::Arc::new(c);
        let hands: Vec<_> = (0..8)
            .map(|t| {
                let c = c.clone();
                std::thread::spawn(move || {
                    for k in 0..12 {
                        let id = if k % 2 == 0 {
                            "shared".to_string()
                        } else {
                            format!("p{t}")
                        };
                        c.plugin_saved(&id, |m| {
                            m.insert(format!("k{t}_{k}"), json!(k));
                        })
                        .unwrap();
                    }
                })
            })
            .collect();
        for h in hands {
            h.join().unwrap();
        }
        let all = c.get("plugins");
        let kept: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(kept["plugins"], all);
        assert_eq!(all["shared"].as_object().unwrap().len(), 8 * 6);
        for t in 0..8 {
            assert_eq!(all[format!("p{t}")].as_object().unwrap().len(), 6, "{t}");
        }
        assert_eq!(all["news"], want["news"]);
        let want = all;
        // (a change that could not be saved does not hold in the running deck either)
        std::fs::remove_file(&file).unwrap();
        std::fs::create_dir_all(&file).unwrap();
        assert!(
            c.plugin_saved("news", |m| {
                m.insert("on".into(), json!(true));
            })
            .is_err()
        );
        assert_eq!(c.get("plugins"), want);
    }

    #[test]
    fn a_key_is_kept_apart_and_private() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("conf/secrets.json");
        assert_eq!(secret_at(&file, "assist"), "");
        put_secret_at(&file, "assist", "k-1").unwrap();
        put_secret_at(&file, "voice", "k-2").unwrap();
        assert_eq!(
            (secret_at(&file, "assist"), secret_at(&file, "voice")),
            ("k-1".to_string(), "k-2".to_string())
        );
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(&file).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
}
