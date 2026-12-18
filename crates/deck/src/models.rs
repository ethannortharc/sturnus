//! A model asked for an answer, with no tools: the service `models`, which every part that asks one is given.
//! (`sturnus`: `claude_login` 2059, `plain_dir` 2073, `can_search` 2088, `ask_model` 2094; the models themselves, by
//! kind of work, are `config::model_for`.)
//!
//! What it needs of the world (a program run, a call to an address, the environment, three folders) comes in as
//! `World`, so that a test asks no model at all.

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock};

use regex::Regex;
use serde_json::{Map, Value, json};
use sturnus_base::run::{Env, Failed, Ran, Run};
use sturnus_base::{now, paths, py, py_slice, tx};
use sturnus_kernel::{Inject, Plugin, plugin_fn};

use crate::api::{self, Ask, Model};
use crate::config::{Config, model_for, secret_at, secrets_path, work_lang};

pub type RunFn = dyn Fn(&Run) -> Result<Ran, Failed> + Send + Sync;
pub type PostFn = dyn Fn(&str, &str, &[(&str, &str)], f64) -> anyhow::Result<Vec<u8>> + Send + Sync;

/// What asking a model takes of the world.
#[derive(Clone)]
pub struct World {
    /// `subprocess.run`.
    pub run: Arc<RunFn>,
    /// `urllib.request.urlopen` of a POST: (address, body, headers, seconds) -> what came back.
    pub post: Arc<PostFn>,
    /// `os.environ`, as it is when a model is asked.
    pub environ: Arc<dyn Fn() -> Env + Send + Sync>,
    /// `CACHE`: where the agents' programs are run.
    pub cache: PathBuf,
    /// `tempfile.gettempdir()`.
    pub tmp: PathBuf,
    /// The keys kept apart from the settings.
    pub secrets: PathBuf,
}

impl World {
    /// This machine's.
    pub fn real() -> World {
        World {
            run: Arc::new(|r| r.try_go()),
            post: Arc::new(|url, body, headers, timeout| {
                sturnus_agents::post(url, body, headers, timeout)
                    .map_err(|e| py::raise(e.kind, e.text))
            }),
            environ: Arc::new(|| std::env::vars().collect()),
            cache: paths::cache(),
            tmp: std::env::temp_dir(),
            secrets: secrets_path(),
        }
    }
}

/// The person's Claude Code sign-in while it is good: the access token in Claude Code's own file. On macOS a deck run
/// by launchd would read the login keychain instead, and its copy goes stale when the person's sessions run where the
/// keychain is out of reach (inside Zellij) and keep only the file fresh. Read only: their sessions refresh it.
pub fn claude_login(env: &Env) -> Option<String> {
    let set = |k: &str| env.get(k).is_some_and(|v| !v.is_empty());
    if [
        "CLAUDE_CODE_OAUTH_TOKEN",
        "ANTHROPIC_API_KEY",
        "ANTHROPIC_AUTH_TOKEN",
    ]
    .into_iter()
    .any(set)
    {
        return None;
    }
    let conf = match env.get("CLAUDE_CONFIG_DIR").filter(|d| !d.is_empty()) {
        Some(d) => d.clone(),
        None => match env.get("HOME").filter(|h| !h.is_empty()) {
            Some(home) => format!("{home}/.claude"),
            None => py::expanduser("~/.claude"),
        },
    };
    // (a file not as Claude Code writes it: its own way)
    let file = sturnus_base::get(Path::new(&conf).join(".credentials.json"))?;
    let o = file.as_object()?.get("claudeAiOauth")?.as_object()?;
    let expires = match o.get("expiresAt").filter(|v| py::truthy(v)) {
        None => 0.0,
        Some(Value::String(s)) => py::float_of(s)?,
        Some(v) => py::num(v)?,
    };
    let left = expires / 1000.0 - now();
    // (good through a call's two minutes; else Claude Code's own way, which refreshes)
    o.get("accessToken")
        .and_then(Value::as_str)
        .filter(|_| left > 150.0)
        .map(String::from)
}

/// A folder of this user's whose path says nothing of them: where the searching model runs (Claude Code tells a
/// model the folder it runs in). The cache's own when no such folder can be had.
pub fn plain_dir(tmp: &Path, cache: &Path) -> PathBuf {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    // SAFETY: getuid cannot fail.
    let uid = unsafe { libc::getuid() };
    let d = tmp.join(format!("sturnus-look-{uid}"));
    let mine = || -> std::io::Result<bool> {
        py::makedirs(&d, 0o700)?;
        let st = std::fs::symlink_metadata(&d)?;
        Ok(st.uid() == uid && !st.file_type().is_symlink() && st.permissions().mode() & 0o077 == 0)
    };
    if mine().unwrap_or(false) {
        d
    } else {
        cache.to_path_buf()
    }
}

/// Whether the model of a role can be given the web search and nothing else: Claude Code's own.
pub fn can_search(cfg: &Value, role: &str) -> bool {
    model_for(cfg, role).is_some_and(|m| m.get("source").and_then(Value::as_str) == Some("claude"))
}

/// Whether a model of SOURCE runs with no tools at all: Claude Code's own (`--tools=`) and a model at an address (a
/// chat completion). Codex's and pi's command lines keep their shell: Codex's `read-only` only bounds what its
/// commands may change, they still read any file, so a prompt that holds text from the web is not given to them.
fn bare_source(source: &str) -> bool {
    matches!(source, "claude" | "api")
}

/// Whether the model of a role can be asked with text from outside in the prompt (`Ask::bare`).
pub fn can_bare(cfg: &Value, role: &str) -> bool {
    model_for(cfg, role)
        .is_some_and(|m| bare_source(m.get("source").and_then(Value::as_str).unwrap_or("")))
}

/// Why a model that keeps tools is not asked with text from outside, as the page says it (Chinese, English).
pub const NOT_BARE: (&str, &str) = (
    "这一步要读网上来的文字，只交给不带任何工具的模型：Codex 和 pi 的命令行带着能读本机文件的工具。把简报模型换成 Claude Code 或一个 API 地址的模型",
    "This step reads text from the web and is given only to a model with no tools at all: the Codex and pi command lines keep tools that read this machine's files. Set the briefing model to Claude Code or to a model at an address",
);

static SIGN_IN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)authenticat|oauth|not logged in").unwrap());
static API_KEY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)api key").unwrap());
/// (one file for each call of Codex under way: the Python names it by its thread)
static CALL: AtomicU64 = AtomicU64::new(0);

/// `(r.stderr or r.stdout)`
fn said(r: &Ran) -> &str {
    if r.stderr.is_empty() {
        &r.stdout
    } else {
        &r.stderr
    }
}

/// What `subprocess.run` raises, as the error the Python's callers see.
fn not_run(e: Failed) -> anyhow::Error {
    match e {
        Failed::Timeout(t) => py::raise("TimeoutExpired", t),
        Failed::Start(t) if t.starts_with("[Errno 2]") => py::raise("FileNotFoundError", t),
        Failed::Start(t) if t.starts_with("[Errno 13]") => py::raise("PermissionError", t),
        Failed::Start(t) => py::raise("OSError", t),
    }
}

/// `m.get(k)` when it is true, as text.
fn of<'a>(m: &'a Map<String, Value>, k: &str) -> Option<&'a str> {
    m.get(k).filter(|v| py::truthy(v)).and_then(Value::as_str)
}

/// A model's answer to a prompt. It is given no tools; with `search`, the web search alone (no page fetched by an
/// address, no files, no commands: what it reads out there cannot be sent anywhere), and none of the person's
/// settings.
pub fn ask_model(
    w: &World,
    prompt: &str,
    cfg: &Value,
    role: &str,
    how: &Ask,
) -> anyhow::Result<String> {
    let lang = py::or(py::get(cfg, "work_lang"), "zh");
    let prompt = format!("{prompt}{}", work_lang(lang.as_str().unwrap_or("")));
    let m = match how.m.clone().filter(|m| !m.is_empty()) {
        Some(m) => m,
        None => model_for(cfg, role).ok_or_else(|| py::raise("KeyError", py::repr_str(role)))?,
    };
    let source = m.get("source").and_then(Value::as_str).unwrap_or("");
    if how.search && source != "claude" {
        return Err(py::raise(
            "RuntimeError",
            tx(
                "这个来源的模型不能只带搜索工具运行：把简报模型换成 Claude Code 才有「外面的新东西」",
                "A model from this source cannot be run with the web search alone: the look outside needs Claude Code as the briefing model",
            ),
        ));
    }
    if how.bare && !bare_source(source) {
        return Err(py::raise("RuntimeError", tx(NOT_BARE.0, NOT_BARE.1)));
    }
    let mut env = (w.environ)();
    env.insert("AMAIL_SKIP".into(), "1".into());
    py::makedirs(&w.cache, 0o777)?;
    let cache = w.cache.to_string_lossy().into_owned();
    let run = |r: Run| (w.run)(&r).map_err(not_run);
    let exit = |r: &Ran| format!("exit {}", r.returncode);
    if source == "api" {
        let key = match &how.key {
            Some(k) => k.clone(),
            None => {
                let kept = secret_at(&w.secrets, of(&m, "key_of").unwrap_or(role));
                if kept.is_empty() {
                    of(&m, "key_env")
                        .and_then(|k| env.get(k))
                        .cloned()
                        .unwrap_or_default()
                } else {
                    kept
                }
            }
        };
        let url = format!(
            "{}/chat/completions",
            py::text(m.get("url").unwrap_or(&Value::Null)).trim_end_matches('/')
        );
        let body = json!({
            "model": m.get("model"), "messages": [{"role": "user", "content": prompt}], "temperature": 0.2,
        });
        let auth = format!("Bearer {key}");
        let mut headers = vec![("Content-Type", "application/json")];
        if !key.is_empty() {
            headers.push(("Authorization", auth.as_str()));
        }
        let back = (w.post)(
            &url,
            &py::dumps(&body, true),
            &headers,
            how.timeout.unwrap_or(90.0),
        )?;
        // (`json.loads(r.read())['choices'][0]['message']['content']`)
        let v = py::loads_bytes(&back)?;
        let choices = v
            .get("choices")
            .ok_or_else(|| py::raise("KeyError", "'choices'"))?;
        let first = choices
            .get(0)
            .ok_or_else(|| py::raise("IndexError", "list index out of range"))?;
        let message = first
            .get("message")
            .ok_or_else(|| py::raise("KeyError", "'message'"))?;
        let content = message
            .get("content")
            .ok_or_else(|| py::raise("KeyError", "'content'"))?;
        return Ok(py::py_str(content));
    }
    if source == "codex" {
        let n = CALL.fetch_add(1, Ordering::Relaxed);
        let out = w
            .cache
            .join(format!("codex-{}-{n}.txt", std::process::id()));
        let out_s = out.to_string_lossy().into_owned();
        let mut argv: Vec<String> = [
            "codex",
            "exec",
            "--ephemeral",
            "--skip-git-repo-check",
            "-s",
            "read-only",
            "--color",
            "never",
            "-o",
            &out_s,
        ]
        .map(String::from)
        .to_vec();
        if let Some(model) = of(&m, "model") {
            argv.extend(["-m".to_string(), model.to_string()]);
        }
        argv.push(prompt);
        let r = run(Run::new(argv)
            .timeout(how.timeout.unwrap_or(180.0))
            .cwd(&cache)
            .env(env)
            .no_stdin());
        let text = std::fs::read_to_string(&out).unwrap_or_default();
        let _ = std::fs::remove_file(&out);
        let r = r?;
        if py::strip(&text).is_empty() {
            let err = py::tail(py::strip(said(&r)), 200);
            return Err(py::raise(
                "RuntimeError",
                if err.is_empty() {
                    exit(&r)
                } else {
                    err.to_string()
                },
            ));
        }
        return Ok(text);
    }
    if source == "pi" {
        let mut argv: Vec<String> = ["pi", "-p", "--no-session"].map(String::from).to_vec();
        if let Some(model) = of(&m, "model") {
            argv.extend(["--model".to_string(), model.to_string()]);
        }
        argv.push(prompt);
        let r = run(Run::new(argv)
            .timeout(how.timeout.unwrap_or(180.0))
            .cwd(&cache)
            .env(env)
            .no_stdin())?;
        if r.returncode != 0 || py::strip(&r.stdout).is_empty() {
            let line = py::split(said(&r)).join(" ");
            let err = py_slice(&line, 0, 240);
            return Err(py::raise(
                "RuntimeError",
                if err.is_empty() {
                    exit(&r)
                } else {
                    err.to_string()
                },
            ));
        }
        return Ok(r.stdout);
    }
    let model = of(&m, "model").unwrap_or("haiku");
    let mut argv: Vec<&str> = vec![
        "claude",
        "-p",
        "--model",
        model,
        "--no-session-persistence",
        "--strict-mcp-config",
    ];
    if how.search {
        argv.extend([
            "--setting-sources",
            "",
            "--disable-slash-commands",
            "--tools",
            "WebSearch",
            "--allowedTools",
            "WebSearch",
        ]);
    } else if how.bare {
        // (text from outside: no tools, and none of the person's settings either, in a folder that is no project)
        argv.extend([
            "--setting-sources",
            "",
            "--disable-slash-commands",
            "--tools=",
        ]);
    } else {
        argv.extend([
            "--setting-sources",
            "project",
            "--disable-slash-commands",
            "--tools=",
        ]);
    }
    if let Some(tok) = claude_login(&env) {
        env.insert("CLAUDE_CODE_OAUTH_TOKEN".into(), tok);
    }
    let cwd = if how.search || how.bare {
        plain_dir(&w.tmp, &w.cache).to_string_lossy().into_owned()
    } else {
        cache
    };
    let r = run(Run::new(argv)
        .input(&prompt)
        .timeout(how.timeout.unwrap_or(120.0))
        .cwd(&cwd)
        .env(env))?;
    if r.returncode != 0 {
        let err = py_slice(py::strip(said(&r)), 0, 200);
        let err = if err.is_empty() {
            exit(&r)
        } else {
            err.to_string()
        };
        if SIGN_IN.is_match(&err) && !API_KEY.is_match(&err) {
            return Err(py::raise(
                "RuntimeError",
                tx(
                    &format!(
                        "Claude Code 的登录过期了：在终端里开一次 claude 就会刷新（需要的话再 /login）。{err}"
                    ),
                    &format!(
                        "Claude Code’s sign-in has expired: start claude once in a terminal to refresh it (/login if it asks). {err}"
                    ),
                ),
            ));
        }
        return Err(py::raise("RuntimeError", err));
    }
    Ok(r.stdout)
}

/// The service: the settings as they are when a model is asked, and the world.
pub struct Models {
    pub cfg: Arc<Config>,
    pub world: World,
}

impl Model for Models {
    fn ask(&self, prompt: &str, role: &str, how: &Ask) -> anyhow::Result<String> {
        ask_model(&self.world, prompt, &self.cfg.all(), role, how)
    }

    fn can_search(&self, role: &str) -> bool {
        can_search(&self.cfg.all(), role)
    }

    fn can_bare(&self, role: &str) -> bool {
        can_bare(&self.cfg.all(), role)
    }
}

/// The models, provided as `models` (`Arc<dyn api::Model>`).
pub fn plugin() -> Rc<dyn Plugin> {
    plugin_fn(
        api::MODELS,
        Inject::new(api::needs(api::MODELS).iter().copied()),
        |ctx, _| {
            let cfg = ctx.get::<Config>(api::CONFIG)?;
            let models: Arc<dyn Model> = Arc::new(Models {
                cfg,
                world: World::real(),
            });
            ctx.provide(api::MODELS, Arc::new(models))?;
            Ok(())
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    type Posted = (String, Value, Vec<(String, String)>, f64);

    /// A world in a folder of the test's, with a `run` that answers as told and keeps what it was asked.
    struct Made {
        dir: tempfile::TempDir,
        world: World,
        ran: Arc<Mutex<Vec<Run>>>,
        posted: Arc<Mutex<Vec<Posted>>>,
    }

    fn made(
        answer: impl Fn(&Run) -> Result<Ran, Failed> + Send + Sync + 'static,
        back: &'static str,
    ) -> Made {
        let dir = tempfile::tempdir().unwrap();
        let ran: Arc<Mutex<Vec<Run>>> = Arc::default();
        let posted: Arc<Mutex<Vec<Posted>>> = Arc::default();
        let (ran_, posted_) = (ran.clone(), posted.clone());
        let home = dir.path().join("home").to_string_lossy().into_owned();
        let world = World {
            run: Arc::new(move |r| {
                ran_.lock().unwrap().push(r.clone());
                answer(r)
            }),
            post: Arc::new(move |url, body, headers, timeout| {
                let headers = headers
                    .iter()
                    .map(|(k, v)| (k.to_string(), v.to_string()))
                    .collect();
                posted_.lock().unwrap().push((
                    url.into(),
                    serde_json::from_str(body).unwrap(),
                    headers,
                    timeout,
                ));
                Ok(back.as_bytes().to_vec())
            }),
            environ: Arc::new(move || {
                Env::from([
                    ("HOME".to_string(), home.clone()),
                    ("MY_KEY".to_string(), "from-env".to_string()),
                ])
            }),
            cache: dir.path().join("cache"),
            tmp: dir.path().join("tmp"),
            secrets: dir.path().join("secrets.json"),
        };
        std::fs::create_dir_all(dir.path().join("tmp")).unwrap();
        Made {
            dir,
            world,
            ran,
            posted,
        }
    }

    fn how() -> Ask {
        Ask::default()
    }

    fn err(r: anyhow::Result<String>) -> String {
        crate::util::repr_of(&r.unwrap_err())
    }

    #[test]
    fn claude_code_is_asked_with_no_tools_and_with_the_search_alone_when_it_is_to_look() {
        let m = made(|_| Ok(Ran::new(0, "好的\n", "")), "");
        let cfg = crate::config::defaults();
        assert_eq!(
            ask_model(&m.world, "问", &cfg, "summary", &how()).unwrap(),
            "好的\n"
        );
        let search = Ask {
            search: true,
            timeout: Some(900.0),
            ..Ask::default()
        };
        assert_eq!(
            ask_model(&m.world, "找", &cfg, "report", &search).unwrap(),
            "好的\n"
        );
        let ran = m.ran.lock().unwrap();
        assert_eq!(
            ran[0].argv(),
            [
                "claude",
                "-p",
                "--model",
                "haiku",
                "--no-session-persistence",
                "--strict-mcp-config",
                "--setting-sources",
                "project",
                "--disable-slash-commands",
                "--tools="
            ]
        );
        assert_eq!(
            (ran[0].input_text(), ran[0].timeout_secs()),
            (Some("问"), 120.0)
        );
        assert_eq!(
            ran[0].cwd_dir(),
            Some(m.world.cache.to_string_lossy().as_ref())
        );
        let env = ran[0].env_given().unwrap();
        assert_eq!(
            (
                env.get("AMAIL_SKIP").map(String::as_str),
                env.contains_key("CLAUDE_CODE_OAUTH_TOKEN")
            ),
            (Some("1"), false)
        );
        // (the search alone, none of the person's settings, in a folder whose path says nothing of them)
        assert_eq!(
            &ran[1].argv()[4..],
            [
                "--no-session-persistence",
                "--strict-mcp-config",
                "--setting-sources",
                "",
                "--disable-slash-commands",
                "--tools",
                "WebSearch",
                "--allowedTools",
                "WebSearch"
            ]
        );
        assert_eq!(ran[1].timeout_secs(), 900.0);
        let look = ran[1].cwd_dir().unwrap().to_string();
        assert!(
            look.starts_with(m.world.tmp.to_string_lossy().as_ref())
                && look.contains("/sturnus-look-"),
            "{look}"
        );
        assert!(m.world.cache.is_dir());
    }

    #[test]
    fn the_working_language_is_said_after_the_prompt_and_a_sign_in_still_good_is_passed_on() {
        let m = made(|_| Ok(Ran::new(0, "ok", "")), "");
        let conf = m.dir.path().join("home/.claude");
        std::fs::create_dir_all(&conf).unwrap();
        let good = json!({"claudeAiOauth": {"accessToken": "tok-1", "expiresAt": (now() + 3600.0) * 1000.0}});
        std::fs::write(conf.join(".credentials.json"), good.to_string()).unwrap();
        let mut cfg = crate::config::defaults();
        cfg["work_lang"] = json!("en");
        ask_model(&m.world, "问", &cfg, "summary", &how()).unwrap();
        // (about to run out: Claude Code's own way, which refreshes)
        let stale = json!({"claudeAiOauth": {"accessToken": "tok-2", "expiresAt": (now() + 100.0) * 1000.0}});
        std::fs::write(conf.join(".credentials.json"), stale.to_string()).unwrap();
        ask_model(&m.world, "问", &cfg, "summary", &how()).unwrap();
        let ran = m.ran.lock().unwrap();
        assert!(
            ran[0]
                .input_text()
                .unwrap()
                .starts_with("问\n\n（工作语言：English。")
        );
        assert_eq!(
            ran[0]
                .env_given()
                .unwrap()
                .get("CLAUDE_CODE_OAUTH_TOKEN")
                .map(String::as_str),
            Some("tok-1")
        );
        assert!(
            !ran[1]
                .env_given()
                .unwrap()
                .contains_key("CLAUDE_CODE_OAUTH_TOKEN")
        );
        // (a key of the person's own in the environment: nothing is read)
        let env = Env::from([("ANTHROPIC_API_KEY".to_string(), "k".to_string())]);
        assert_eq!(claude_login(&env), None);
    }

    #[test]
    fn a_claude_code_that_fails_says_why_and_a_sign_in_run_out_says_what_to_do() {
        let cfg = crate::config::defaults();
        let m = made(
            |_| Ok(Ran::new(1, "", "  Error: OAuth token has expired  \n")),
            "",
        );
        assert_eq!(
            err(ask_model(&m.world, "问", &cfg, "summary", &how())),
            "RuntimeError('Claude Code 的登录过期了：在终端里开一次 claude 就会刷新（需要的话再 /login）。Error: OAuth token has expired')"
        );
        let m = made(
            |_| Ok(Ran::new(1, "Invalid API key · authentication failed", "")),
            "",
        );
        assert_eq!(
            err(ask_model(&m.world, "问", &cfg, "summary", &how())),
            "RuntimeError('Invalid API key · authentication failed')"
        );
        let m = made(|_| Ok(Ran::new(3, "", "")), "");
        assert_eq!(
            err(ask_model(&m.world, "问", &cfg, "summary", &how())),
            "RuntimeError('exit 3')"
        );
        let m = made(
            |_| {
                Err(Failed::Start(
                    "[Errno 2] No such file or directory: 'claude'".into(),
                ))
            },
            "",
        );
        // (as Python says `repr()` of it: its number and words, not the file)
        assert_eq!(
            err(ask_model(&m.world, "问", &cfg, "summary", &how())),
            "FileNotFoundError(2, 'No such file or directory')"
        );
        // (a source that is not Claude Code's cannot be given the search alone)
        let pi = Ask {
            m: Some(json!({"source": "pi"}).as_object().cloned().unwrap()),
            search: true,
            ..Ask::default()
        };
        let m = made(|_| Ok(Ran::new(0, "x", "")), "");
        assert!(
            err(ask_model(&m.world, "找", &cfg, "report", &pi))
                .starts_with("RuntimeError('这个来源的模型不能只带搜索工具运行")
        );
        assert!(m.ran.lock().unwrap().is_empty());
    }

    #[test]
    fn codex_and_pi_are_run_read_only_and_their_answers_taken_as_they_give_them() {
        let cfg = crate::config::defaults();
        // (Codex writes its last message to the file it is given)
        let m = made(
            |r| {
                let out = &r.argv()[r.argv().iter().position(|a| a == "-o").unwrap() + 1];
                std::fs::write(out, "from codex").unwrap();
                Ok(Ran::new(0, "noise", ""))
            },
            "",
        );
        let codex = Ask {
            m: Some(
                json!({"source": "codex", "model": "gpt-x"})
                    .as_object()
                    .cloned()
                    .unwrap(),
            ),
            ..Ask::default()
        };
        assert_eq!(
            ask_model(&m.world, "问", &cfg, "assist", &codex).unwrap(),
            "from codex"
        );
        {
            let ran = m.ran.lock().unwrap();
            let argv = ran[0].argv();
            assert_eq!(
                &argv[..9],
                [
                    "codex",
                    "exec",
                    "--ephemeral",
                    "--skip-git-repo-check",
                    "-s",
                    "read-only",
                    "--color",
                    "never",
                    "-o"
                ]
            );
            assert_eq!(&argv[10..], ["-m", "gpt-x", "问"]);
            assert_eq!(
                (
                    ran[0].timeout_secs(),
                    ran[0].input_text(),
                    ran[0].reads_nothing()
                ),
                (180.0, None, true)
            );
            assert!(!Path::new(&argv[9]).exists()); // (the file is taken away)
        }
        let m = made(|_| Ok(Ran::new(1, "", "x".repeat(300).as_str())), "");
        let e = err(ask_model(&m.world, "问", &cfg, "assist", &codex));
        assert_eq!(e, format!("RuntimeError('{}')", "x".repeat(200)));
        let m = made(|_| Ok(Ran::new(0, "", "")), "");
        assert_eq!(
            err(ask_model(&m.world, "问", &cfg, "assist", &codex)),
            "RuntimeError('exit 0')"
        );

        let pi = Ask {
            m: Some(
                json!({"source": "pi", "model": "m1"})
                    .as_object()
                    .cloned()
                    .unwrap(),
            ),
            ..Ask::default()
        };
        let m = made(|_| Ok(Ran::new(0, "from pi\n", "")), "");
        assert_eq!(
            ask_model(&m.world, "问", &cfg, "assist", &pi).unwrap(),
            "from pi\n"
        );
        assert_eq!(
            m.ran.lock().unwrap()[0].argv(),
            ["pi", "-p", "--no-session", "--model", "m1", "问"]
        );
        let m = made(|_| Ok(Ran::new(0, "  ", "no  model\n here")), "");
        assert_eq!(
            err(ask_model(&m.world, "问", &cfg, "assist", &pi)),
            "RuntimeError('no model here')"
        );
    }

    #[test]
    fn a_model_at_an_address_is_asked_with_its_key_from_the_page_the_kept_ones_or_the_environment()
    {
        let cfg = crate::config::defaults();
        let back = r#"{"choices": [{"message": {"content": "from the api"}}]}"#;
        let api = |more: Value| {
            let mut m =
                json!({"source": "api", "model": "m-1", "url": "http://models.example/v1/"})
                    .as_object()
                    .cloned()
                    .unwrap();
            m.extend(more.as_object().cloned().unwrap());
            m
        };
        let m = made(|_| unreachable!("no program is run for it"), back);
        let ask = |how: Ask| ask_model(&m.world, "问", &cfg, "assist", &how).unwrap();
        // (a key typed on the page; none; the environment's by the name the model gives; the one kept for the role)
        assert_eq!(
            ask(Ask {
                m: Some(api(json!({}))),
                key: Some("typed".into()),
                ..Ask::default()
            }),
            "from the api"
        );
        ask(Ask {
            m: Some(api(json!({}))),
            ..Ask::default()
        });
        ask(Ask {
            m: Some(api(json!({"key_env": "MY_KEY"}))),
            timeout: Some(30.0),
            ..Ask::default()
        });
        crate::config::put_secret_at(&m.world.secrets, "assist", "kept").unwrap();
        ask(Ask {
            m: Some(api(json!({"key_env": "MY_KEY"}))),
            ..Ask::default()
        });
        crate::config::put_secret_at(&m.world.secrets, "other", "kept-for-other").unwrap();
        ask(Ask {
            m: Some(api(json!({"key_of": "other"}))),
            ..Ask::default()
        });
        let posted = m.posted.lock().unwrap();
        let auth = |i: usize| {
            posted[i]
                .2
                .iter()
                .find(|(k, _)| k == "Authorization")
                .map(|(_, v)| v.as_str())
        };
        assert_eq!(posted[0].0, "http://models.example/v1/chat/completions");
        assert_eq!(
            posted[0].1,
            json!({"model": "m-1", "messages": [{"role": "user", "content": "问"}], "temperature": 0.2})
        );
        assert_eq!(
            (auth(0), auth(1), auth(2), auth(3), auth(4)),
            (
                Some("Bearer typed"),
                None,
                Some("Bearer from-env"),
                Some("Bearer kept"),
                Some("Bearer kept-for-other")
            )
        );
        assert_eq!((posted[0].3, posted[2].3), (90.0, 30.0));
        drop(posted);
        let m = made(|_| unreachable!(), r#"{"error": "no"}"#);
        assert_eq!(
            err(ask_model(
                &m.world,
                "问",
                &cfg,
                "assist",
                &Ask {
                    m: Some(api(json!({}))),
                    ..Ask::default()
                }
            )),
            "KeyError('choices')"
        );
        assert!(
            can_search(&cfg, "report")
                && !can_search(&json!({"models": {"report": {"source": "api"}}}), "report")
        );
    }

    /// A prompt that holds text from the web (`Ask::bare`) is given only to a model that runs with no tools at all:
    /// Claude Code's own, then with none of the person's settings and in a folder that is no project; a model at an
    /// address. Codex and pi, whose command lines keep a shell, are refused before anything is run.
    #[test]
    fn text_from_outside_is_given_only_to_a_model_with_no_tools_at_all() {
        let cfg = crate::config::defaults();
        let bare = |m: Option<Value>| Ask {
            m: m.map(|m| m.as_object().cloned().unwrap()),
            bare: true,
            ..Ask::default()
        };
        let m = made(|_| Ok(Ran::new(0, "好的\n", "")), "");
        assert_eq!(
            ask_model(&m.world, "写", &cfg, "report", &bare(None)).unwrap(),
            "好的\n"
        );
        {
            let ran = m.ran.lock().unwrap();
            assert_eq!(
                ran[0].argv(),
                [
                    "claude",
                    "-p",
                    "--model",
                    "sonnet",
                    "--no-session-persistence",
                    "--strict-mcp-config",
                    "--setting-sources",
                    "",
                    "--disable-slash-commands",
                    "--tools="
                ]
            );
            assert_ne!(
                ran[0].cwd_dir(),
                Some(m.world.cache.to_string_lossy().as_ref())
            );
        }
        // (Codex and pi: nothing is run, and the person is told which model to choose)
        let m = made(|_| unreachable!("no program is run for it"), "");
        for source in ["codex", "pi", "", "other"] {
            let e = err(ask_model(
                &m.world,
                "写",
                &cfg,
                "report",
                &bare(Some(json!({"source": source, "model": "x"}))),
            ));
            assert!(
                e.starts_with("RuntimeError(") && e.contains("Claude Code"),
                "{source}: {e}"
            );
        }
        assert!(m.ran.lock().unwrap().is_empty());
        // (a model at an address has no tools to begin with)
        let m = made(
            |_| unreachable!("no program is run for it"),
            r#"{"choices": [{"message": {"content": "from the api"}}]}"#,
        );
        assert_eq!(
            ask_model(
                &m.world,
                "写",
                &cfg,
                "report",
                &bare(Some(
                    json!({"source": "api", "model": "m-1", "url": "http://models.example/v1/"})
                )),
            )
            .unwrap(),
            "from the api"
        );
        let set = |source: &str| json!({"models": {"report": {"source": source}}});
        assert!(can_bare(&cfg, "report") && can_bare(&set("api"), "report"));
        assert!(!can_bare(&set("codex"), "report") && !can_bare(&set("pi"), "report"));
        // (none chosen for the reports: the assistant's, and so its source)
        assert!(!can_bare(
            &json!({"models": {"assist": {"source": "codex"}}}),
            "report"
        ));
    }
}
