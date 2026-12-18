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

/// Whether a model of SOURCE can be asked with text from outside in the prompt: one that can do nothing on this
/// machine. Claude Code's own runs with no tools at all (`--tools=`); a model at an address is a chat completion;
/// Codex's command line keeps tools whatever is switched off, and is run confined instead (`codex_confined`: under
/// a permission profile of its own sandbox that lets it read nothing of the person's, write nothing and reach no
/// network). pi's command line keeps a shell and has no such wall: a prompt that holds text from the web is not
/// given to it.
fn bare_source(source: &str) -> bool {
    matches!(source, "claude" | "api" | "codex")
}

/// Whether the model of a role can be asked with text from outside in the prompt (`Ask::bare`).
pub fn can_bare(cfg: &Value, role: &str) -> bool {
    model_for(cfg, role)
        .is_some_and(|m| bare_source(m.get("source").and_then(Value::as_str).unwrap_or("")))
}

/// Why a model that keeps tools is not asked with text from outside, as the page says it (Chinese, English).
pub const NOT_BARE: (&str, &str) = (
    "这一步要读网上来的文字，只交给碰不到这台机器的模型：pi 的命令行带着能读本机文件的工具。换成 Claude Code、Codex 或一个 API 地址的模型",
    "This step reads text from the web and is given only to a model that can do nothing on this machine: pi's command line keeps tools that read this machine's files. Use Claude Code, Codex or a model at an address",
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

// ---------- Codex, confined ----------

/// The parts of Codex switched off for a confined run (`--disable`), by the names Codex knows them (0.173): every one
/// that offers the model a tool or loads something of the person's. A belt: the wall is the permission profile. A
/// Codex that does not know one of the names ends at once ("Unknown feature flag"), so a run has them all or does
/// not start.
pub const CODEX_OFF: [&str; 17] = [
    "shell_tool",
    "unified_exec",
    "view_image",
    "multi_agent",
    "apps",
    "plugins",
    "remote_plugin",
    "hooks",
    "browser_use",
    "browser_use_external",
    "computer_use",
    "skill_search",
    "image_generation",
    "memories",
    "goals",
    "sleep_tool",
    "tool_suggest",
];
/// The permission profile a confined Codex runs under, as it is named in the arguments.
pub const CODEX_PROFILE: &str = "sturnus_confined";
/// The program of Codex's that runs what its web search writes (its code-mode host): it lies beside Codex's own.
pub const CODEX_HOST: &str = "codex-code-mode-host";
/// The events a confined Codex may print (`codex exec --json`), by their `type`, as 0.173 names them. One of any
/// other name is of a Codex this version does not know, and its answer is not used.
const CODEX_EVENTS: [&str; 8] = [
    "thread.started",
    "turn.started",
    "turn.completed",
    "turn.failed",
    "error",
    "item.started",
    "item.updated",
    "item.completed",
];
/// The kinds of item a confined Codex may report; a search's own beside them.
const CODEX_ITEMS: [&str; 3] = ["agent_message", "reasoning", "error"];
const CODEX_SEARCH_ITEM: &str = "web_search";

/// Whether P may stand in the arguments as it is: inside a TOML string (no `"`, no `\`, no control character), and
/// naming one file however the wall's table is read (none of the marks a pattern is written with).
fn plain_path(p: &str) -> bool {
    !p.is_empty()
        && !p
            .chars()
            .any(|c| c.is_control() || "\"\\*?[]{}".contains(c))
}

/// Codex's program as ENV's `PATH` finds it, made a real path (links followed: Codex starts itself again for its
/// file reads, by the path it was started with), and its code-mode host where one lies beside it (as it is named
/// there, and its real path where that is another). These files are all the wall lets Codex read beside the system's
/// own: never a folder, so that wherever Codex is installed (a release folder of its own, `~/bin`, `~/.local/bin`)
/// nothing else of the person's stands inside the wall. None where there is no such program, or its path cannot
/// stand in the arguments.
pub fn codex_program(env: &Env) -> Option<(String, Vec<String>)> {
    let path = env.get("PATH").filter(|p| !p.is_empty())?;
    let found = path.split(':').filter(|d| !d.is_empty()).find_map(|d| {
        let f = Path::new(d).join("codex");
        let c = std::ffi::CString::new(f.to_string_lossy().as_bytes()).ok()?;
        // SAFETY: access only reads the path given.
        let may = unsafe { libc::access(c.as_ptr(), libc::F_OK | libc::X_OK) } == 0;
        (may && f.is_file()).then_some(f)
    })?;
    let real = std::fs::canonicalize(found).ok()?;
    let mut host: Vec<String> = vec![];
    let beside = real.parent()?.join(CODEX_HOST);
    if beside.is_file() {
        host.push(beside.to_string_lossy().into_owned());
        // (where it is a link: what it leads to as well, unless that is Codex's own program, named already)
        if let Ok(to) = std::fs::canonicalize(&beside)
            && to != real
        {
            let to = to.to_string_lossy().into_owned();
            if !host.contains(&to) {
                host.push(to);
            }
        }
    }
    let real = real.to_string_lossy().into_owned();
    (plain_path(&real) && host.iter().all(|h| plain_path(h))).then_some((real, host))
}

/// The arguments of a confined Codex: PROGRAM (its real path) asked without the person's settings and rules, under
/// a permission profile that denies reading every file but the system's own and OPENED (Codex's own program
/// files), writing anything and the network; its tools switched off by name; the web search on (`search`, which
/// runs through the code-mode host) or off; its events printed, its last message written to OUT, the prompt read
/// from stdin.
pub fn codex_confined_argv(
    program: &str,
    opened: &[String],
    search: bool,
    model: Option<&str>,
    out: &str,
) -> Vec<String> {
    let p = CODEX_PROFILE;
    let mut argv: Vec<String> = [
        program,
        "exec",
        "--ephemeral",
        "--skip-git-repo-check",
        "--ignore-user-config",
        "--ignore-rules",
        "-c",
        "approval_policy=\"never\"",
    ]
    .map(String::from)
    .to_vec();
    let files: String = opened
        .iter()
        .map(|f| format!(", \"{f}\"=\"read\""))
        .collect();
    for set in [
        format!("default_permissions=\"{p}\""),
        format!("permissions.{p}.extends=\":read-only\""),
        format!(
            "permissions.{p}.filesystem={{\":root\"=\"deny\", \":minimal\"=\"read\", \":tmpdir\"=\"deny\", \":slash_tmp\"=\"deny\"{files}}}"
        ),
        "agents.enabled=false".to_string(),
        format!(
            "web_search=\"{}\"",
            if search { "live" } else { "disabled" }
        ),
    ] {
        argv.extend(["-c".to_string(), set]);
    }
    for off in CODEX_OFF {
        argv.extend(["--disable".to_string(), off.to_string()]);
    }
    argv.extend([
        if search { "--enable" } else { "--disable" }.to_string(),
        "code_mode_host".to_string(),
    ]);
    argv.extend(
        ["--color", "never", "--json", "-o", out]
            .map(String::from)
            .to_vec(),
    );
    if let Some(model) = model {
        argv.extend(["-m".to_string(), model.to_string()]);
    }
    argv.push("-".to_string());
    argv
}

/// What a confined Codex's events said beside its answer (`codex_events`).
#[derive(Debug, Default, PartialEq)]
pub struct CodexSaid {
    /// The first kind of item it was not to have (a command run, a file changed, a tool of a server called).
    pub tool: Option<String>,
    /// The first event of a name this version does not know.
    pub unknown: Option<String>,
    /// What it said went wrong (`turn.failed`, `error`).
    pub fault: String,
    /// Whether it said the turn was completed.
    pub done: bool,
    /// Whether it searched the web (an item of its web search).
    pub searched: bool,
}

/// A confined Codex's events (STDOUT of `codex exec --json`, a JSON object a line), read: any item but its message,
/// its reasoning, a notice, and for SEARCH its web search, is a tool it was not to have; an event of a name not
/// known (`CODEX_EVENTS`) is of another Codex than this was written for; what it said went wrong; whether the turn
/// was completed. A line that is no JSON object is passed over (a run that printed no event at all is then one whose
/// turn was never completed). This reads what Codex reports of itself: what holds Codex is the wall, and what its
/// code-mode host ran for a search is reported as no item of its own.
pub fn codex_events(stdout: &str, search: bool) -> CodexSaid {
    let mut said = CodexSaid::default();
    for line in stdout.lines() {
        let Ok(Value::Object(e)) = serde_json::from_str::<Value>(line.trim()) else {
            continue;
        };
        let kind = e.get("type").and_then(Value::as_str).unwrap_or("");
        if !CODEX_EVENTS.contains(&kind) {
            if said.unknown.is_none() {
                let kind = if kind.is_empty() { "?" } else { kind };
                said.unknown = Some(py_slice(kind, 0, 60).to_string());
            }
        } else if kind.starts_with("item.") {
            let item = e
                .get("item")
                .and_then(|i| i.get("type"))
                .and_then(Value::as_str)
                .unwrap_or("?");
            let may = CODEX_ITEMS.contains(&item) || (search && item == CODEX_SEARCH_ITEM);
            if !may && said.tool.is_none() {
                said.tool = Some(py_slice(item, 0, 60).to_string());
            }
            said.searched |= item == CODEX_SEARCH_ITEM;
        } else if matches!(kind, "turn.failed" | "error") {
            let fault = e
                .get("error")
                .and_then(|x| x.get("message"))
                .or_else(|| e.get("message"))
                .and_then(Value::as_str)
                .unwrap_or("");
            if !fault.is_empty() {
                said.fault = fault.to_string();
            }
        } else if kind == "turn.completed" {
            said.done = true;
        }
    }
    said
}

/// A model of Codex's asked with text from outside in the prompt, or with the web search: run confined
/// (`codex_confined_argv`), in a new empty folder, and its answer taken only when it ended well, said its turn was
/// completed, reported nothing it was not to have (`codex_events`), and, asked to search, did search.
fn codex_confined(
    w: &World,
    prompt: &str,
    m: &Map<String, Value>,
    how: &Ask,
    env: Env,
) -> anyhow::Result<String> {
    let Some((program, host)) = codex_program(&env) else {
        return Err(py::raise(
            "RuntimeError",
            tx(
                "没有找到 Codex 的程序（codex），或者它的路径里有不能用的字符",
                "Codex's program (codex) was not found, or its path holds a character that cannot be used",
            ),
        ));
    };
    let model = of(m, "model");
    if model.is_some_and(|m| m.starts_with('-')) {
        return Err(py::raise(
            "RuntimeError",
            tx(
                "Codex 的模型名不能以 - 开头",
                "A model's name for Codex does not begin with -",
            ),
        ));
    }
    // (the program itself, and for a search the host that runs what the search writes: nothing else)
    let mut opened = vec![program.clone()];
    if how.search {
        opened.extend(host);
    }
    let n = CALL.fetch_add(1, Ordering::Relaxed);
    let name = format!("codex-{}-{n}", std::process::id());
    let (dir, out) = (w.cache.join(&name), w.cache.join(format!("{name}.txt")));
    // (nothing an earlier deck of this process number left is this run's: not its folder, not its answer)
    let _ = std::fs::remove_file(&out);
    let _ = std::fs::remove_dir_all(&dir);
    py::makedirs(&dir, 0o700)?;
    let argv = codex_confined_argv(&program, &opened, how.search, model, &out.to_string_lossy());
    let r = (w.run)(
        &Run::new(argv)
            .timeout(how.timeout.unwrap_or(180.0))
            .cwd(&dir.to_string_lossy())
            .env(env)
            .input(prompt),
    )
    .map_err(not_run);
    let text = std::fs::read_to_string(&out).unwrap_or_default();
    let _ = std::fs::remove_file(&out);
    let _ = std::fs::remove_dir_all(&dir);
    let r = r?;
    let said = codex_events(&r.stdout, how.search);
    if let Some(kind) = said.tool {
        return Err(py::raise(
            "RuntimeError",
            tx(
                &format!("Codex 用了不该有的工具（{kind}），这次的回答不用"),
                &format!("Codex used a tool it was not to have ({kind}); this answer is not used"),
            ),
        ));
    }
    if let Some(kind) = said.unknown {
        return Err(py::raise(
            "RuntimeError",
            tx(
                &format!("Codex 输出了这个版本不认识的事件（{kind}），这次的回答不用"),
                &format!(
                    "Codex printed an event this version does not know ({kind}); this answer is not used"
                ),
            ),
        ));
    }
    if r.returncode != 0 || py::strip(&text).is_empty() {
        let fault = if said.fault.is_empty() {
            py::tail(py::strip(&r.stderr), 300).to_string()
        } else {
            py_slice(&said.fault, 0, 300).to_string()
        };
        return Err(py::raise(
            "RuntimeError",
            if fault.is_empty() {
                format!("exit {}", r.returncode)
            } else {
                fault
            },
        ));
    }
    if !said.done {
        return Err(py::raise(
            "RuntimeError",
            tx(
                "Codex 没有说这一轮做完了，这次的回答不用",
                "Codex did not say its turn was completed; this answer is not used",
            ),
        ));
    }
    // (asked to search and answered without one, as where its search could not start: what it then says of the
    // world is from memory, not from the web)
    if how.search && !said.searched {
        return Err(py::raise(
            "RuntimeError",
            tx(
                "Codex 没有搜索就回答了，这次的回答不用",
                "Codex answered without searching; this answer is not used",
            ),
        ));
    }
    Ok(text)
}

/// A model's answer to a prompt. It is given no tools; with `search`, the web search alone (no files, no commands),
/// and none of the person's settings. Claude Code's search takes search words and fetches no page by an address:
/// what it reads out there cannot be sent anywhere. Codex's is the search its maker hosts, which may also open a
/// page it found by its address: nothing of this machine can reach it (the wall), but what the prompt itself holds
/// could be carried to an address a page names.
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
    if how.search && !matches!(source, "claude" | "codex") {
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
        if how.bare || how.search {
            // (text from outside, or the web search: confined, not as the deck's own prompts are asked below)
            return codex_confined(w, &prompt, &m, how, env);
        }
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
        // (an answer an earlier deck of this process number left there is not this call's)
        let _ = std::fs::remove_file(&out);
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
    /// address. Codex is run confined (the tests below). pi, whose command line keeps a shell, is refused before
    /// anything is run.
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
        // (pi, and a source nobody knows: nothing is run, and the person is told which model to choose)
        let m = made(|_| unreachable!("no program is run for it"), "");
        for source in ["pi", "", "other"] {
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
        // (Codex's command line is run confined for it: `codex_is_run_confined_…` below)
        assert!(can_bare(&set("codex"), "report") && !can_bare(&set("pi"), "report"));
        // (none chosen for the reports: the assistant's, and so its source)
        assert!(!can_bare(
            &json!({"models": {"assist": {"source": "pi"}}}),
            "report"
        ));
    }

    /// A stand-in for an installed Codex in M's folder (files that may be run and never are: `run` is the test's),
    /// found by a link on the `PATH`, as the standalone install lays it out, its code-mode host and another program
    /// of the release beside it. Gives the program's real path and the host's.
    fn with_codex(m: &mut Made) -> (String, String) {
        let root = m.dir.path().canonicalize().unwrap();
        let bin = root.join("pkg/releases/1.0/bin");
        for name in ["codex", CODEX_HOST, "codex-exec-server"] {
            program_at(&bin.join(name), 0o755);
        }
        std::fs::write(root.join("pkg/releases/1.0/codex-package.json"), "{}").unwrap();
        let links = root.join("links");
        std::fs::create_dir_all(&links).unwrap();
        std::os::unix::fs::symlink(bin.join("codex"), links.join("codex")).unwrap();
        on_path(m, &format!("/nowhere:{}", links.to_string_lossy()));
        (
            bin.join("codex").to_string_lossy().into_owned(),
            bin.join(CODEX_HOST).to_string_lossy().into_owned(),
        )
    }

    /// A file at AT that may be run (MODE), its folders made.
    fn program_at(at: &Path, mode: u32) {
        use std::os::unix::fs::PermissionsExt;
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(at, "#!/bin/sh\n").unwrap();
        std::fs::set_permissions(at, std::fs::Permissions::from_mode(mode)).unwrap();
    }

    /// M's world given PATH, and nothing else, as its environment.
    fn on_path(m: &mut Made, path: &str) {
        let path = path.to_string();
        m.world.environ = Arc::new(move || Env::from([("PATH".to_string(), path.clone())]));
    }

    /// The wall as the arguments say it: the system's own files, and FILES.
    fn wall(files: &[&str]) -> String {
        let files: String = files
            .iter()
            .map(|f| format!(", \"{f}\"=\"read\""))
            .collect();
        format!(
            "permissions.sturnus_confined.filesystem={{\":root\"=\"deny\", \":minimal\"=\"read\", \":tmpdir\"=\"deny\", \":slash_tmp\"=\"deny\"{files}}}"
        )
    }

    fn asked(source: &str, model: Option<&str>, search: bool) -> Ask {
        let mut m = Map::new();
        m.insert("source".into(), json!(source));
        if let Some(model) = model {
            m.insert("model".into(), json!(model));
        }
        Ask {
            m: Some(m),
            search,
            bare: true,
            ..Ask::default()
        }
    }

    /// What a stand-in Codex does: writes ANSWER where it was told (`-o`) and prints EVENTS.
    fn codex_says(
        answer: &'static str,
        events: &'static str,
        code: i32,
        stderr: &'static str,
    ) -> impl Fn(&Run) -> Result<Ran, Failed> + Send + Sync + 'static {
        move |r| {
            // (the folder it runs in is there, empty, and its own; no answer lies where its own is to go)
            let dir = Path::new(r.cwd_dir().unwrap());
            assert!(dir.is_dir() && std::fs::read_dir(dir).unwrap().next().is_none());
            let out = &r.argv()[r.argv().iter().position(|a| a == "-o").unwrap() + 1];
            assert!(!Path::new(out).exists());
            if !answer.is_empty() {
                std::fs::write(out, answer).unwrap();
            }
            Ok(Ran::new(code, events, stderr))
        }
    }

    /// The events of a turn that searched once and ended well.
    const SEARCHED: &str = concat!(
        r#"{"type":"item.completed","item":{"id":"s","type":"web_search","query":"q","action":{"type":"search"}}}"#,
        "\n",
        r#"{"type":"item.completed","item":{"id":"i","type":"agent_message","text":"x"}}"#,
        "\n",
        r#"{"type":"turn.completed","usage":{"input_tokens":1}}"#,
        "\n"
    );

    /// The events of a turn that ended well with nothing but a message.
    const DONE: &str = concat!(
        r#"{"type":"item.completed","item":{"id":"i","type":"agent_message","text":"x"}}"#,
        "\n",
        r#"{"type":"turn.completed","usage":{"input_tokens":1}}"#,
        "\n"
    );

    #[test]
    fn codex_is_run_confined_for_text_from_outside_and_for_a_search() {
        let cfg = crate::config::defaults();
        let quiet = concat!(
            r#"{"type":"thread.started","thread_id":"t"}"#,
            "\n",
            r#"{"type":"turn.started"}"#,
            "\n",
            r#"{"type":"item.completed","item":{"id":"i0","type":"error","message":"Code Mode is unavailable"}}"#,
            "\nnot json at all\n",
            r#"{"type":"item.updated","item":{"id":"i1","type":"reasoning","text":"…"}}"#,
            "\n",
            r#"{"type":"item.completed","item":{"id":"i2","type":"agent_message","text":"from codex"}}"#,
            "\n",
            r#"{"type":"turn.completed","usage":{"input_tokens":9621}}"#,
            "\n"
        );
        let mut m = made(codex_says("from codex", quiet, 0, ""), "");
        let (real, _) = with_codex(&mut m);
        assert_eq!(
            ask_model(
                &m.world,
                "写",
                &cfg,
                "report",
                &asked("codex", Some("gpt-x"), false)
            )
            .unwrap(),
            "from codex"
        );
        {
            let ran = m.ran.lock().unwrap();
            let argv = ran[0].argv();
            // (the wall opens the program itself and nothing else: not its folder, not the host a search needs)
            let wall = wall(&[&real]);
            assert!(!argv.iter().any(|a| a.contains(CODEX_HOST)));
            assert_eq!(
                &argv[..18],
                [
                    real.as_str(),
                    "exec",
                    "--ephemeral",
                    "--skip-git-repo-check",
                    "--ignore-user-config",
                    "--ignore-rules",
                    "-c",
                    "approval_policy=\"never\"",
                    "-c",
                    "default_permissions=\"sturnus_confined\"",
                    "-c",
                    "permissions.sturnus_confined.extends=\":read-only\"",
                    "-c",
                    wall.as_str(),
                    "-c",
                    "agents.enabled=false",
                    "-c",
                    "web_search=\"disabled\"",
                ]
            );
            // (every part that offers a tool, by name, and the code-mode host with them)
            let off: Vec<&str> = argv[18..18 + 2 * CODEX_OFF.len() + 2]
                .chunks(2)
                .map(|p| {
                    assert_eq!(p[0], "--disable");
                    p[1].as_str()
                })
                .collect();
            assert_eq!(&off[..CODEX_OFF.len()], &CODEX_OFF[..]);
            assert_eq!(off[CODEX_OFF.len()], "code_mode_host");
            for name in ["shell_tool", "unified_exec", "apps", "plugins", "hooks"] {
                assert!(CODEX_OFF.contains(&name), "{name}");
            }
            let rest = &argv[18 + 2 * CODEX_OFF.len() + 2..];
            assert_eq!(&rest[..4], ["--color", "never", "--json", "-o"]);
            assert_eq!(&rest[5..], ["-m", "gpt-x", "-"]);
            // (the older sandbox switch does not compose with a profile; the prompt is no argument)
            assert!(
                !argv
                    .iter()
                    .any(|a| a == "-s" || a == "read-only" || a == "写")
            );
            assert_eq!(
                (ran[0].timeout_secs(), ran[0].input_text()),
                (180.0, Some("写"))
            );
            assert_eq!(
                ran[0]
                    .env_given()
                    .unwrap()
                    .get("AMAIL_SKIP")
                    .map(String::as_str),
                Some("1")
            );
            // (the folder it ran in, and the file of its answer, are taken away)
            let dir = Path::new(ran[0].cwd_dir().unwrap());
            assert!(dir.starts_with(&m.world.cache) && !dir.exists());
            assert!(!Path::new(&rest[4]).exists());
        }

        // (a search: the web search on, through the code-mode host, which the wall then opens too; Codex's own
        // model where none is named)
        let found = concat!(
            r#"{"type":"item.started","item":{"id":"e1","type":"web_search","query":"","action":{"type":"other"}}}"#,
            "\n",
            r#"{"type":"item.completed","item":{"id":"e1","type":"web_search","query":"q","results":[{"type":"text_result","url":"https://news.example/a","title":"A"}]}}"#,
            "\n",
            r#"{"type":"item.completed","item":{"id":"i2","type":"agent_message","text":"{}"}}"#,
            "\n",
            r#"{"type":"turn.completed","usage":{"input_tokens":50000}}"#,
            "\n"
        );
        let mut m = made(codex_says("{\"finds\": []}", found, 0, ""), "");
        let (real, host) = with_codex(&mut m);
        let search = Ask {
            timeout: Some(300.0),
            ..asked("codex", None, true)
        };
        assert_eq!(
            ask_model(&m.world, "找", &cfg, "report", &search).unwrap(),
            "{\"finds\": []}"
        );
        {
            let ran = m.ran.lock().unwrap();
            let argv = ran[0].argv();
            let at = |a: &str| argv.iter().position(|x| x == a);
            assert_eq!(argv[13], wall(&[&real, &host]));
            assert!(at("web_search=\"live\"").is_some() && at("web_search=\"disabled\"").is_none());
            let on = at("code_mode_host").unwrap();
            assert_eq!(argv[on - 1], "--enable");
            assert!(at("-m").is_none() && argv.last().unwrap() == "-");
            assert_eq!(ran[0].timeout_secs(), 300.0);
            // (the release's other program and its other files are named nowhere)
            assert!(!argv.iter().any(|a| a.contains("codex-exec-server")
                || a.contains("codex-package")
                || a.contains("releases/1.0\"")
                || a.contains("bin\"")));
        }
        // (the same events without the search asked for: a search is a tool it was not to have)
        let mut m = made(codex_says("{\"finds\": []}", found, 0, ""), "");
        with_codex(&mut m);
        let e = err(ask_model(
            &m.world,
            "写",
            &cfg,
            "report",
            &asked("codex", None, false),
        ));
        assert!(
            e.contains("web_search") && e.contains("这次的回答不用"),
            "{e}"
        );
    }

    #[test]
    fn a_confined_codex_that_used_a_tool_is_not_believed() {
        let cfg = crate::config::defaults();
        for (events, kind) in [
            (
                concat!(
                    r#"{"type":"item.completed","item":{"id":"c","type":"command_execution","command":"cat /etc/hosts","exit_code":0}}"#,
                    "\n",
                    r#"{"type":"item.completed","item":{"id":"m","type":"agent_message","text":"x"}}"#,
                    "\n",
                    r#"{"type":"turn.completed"}"#,
                    "\n"
                ),
                "command_execution",
            ),
            (
                concat!(
                    r#"{"type":"item.started","item":{"id":"t","type":"mcp_tool_call","server":"codex","tool":"read_mcp_resource"}}"#,
                    "\n",
                    r#"{"type":"turn.completed"}"#,
                    "\n"
                ),
                "mcp_tool_call",
            ),
            (
                concat!(
                    r#"{"type":"item.updated","item":{"id":"f","type":"file_change"}}"#,
                    "\n",
                    r#"{"type":"turn.completed"}"#,
                    "\n"
                ),
                "file_change",
            ),
            // (an item that names no kind is not one it may have)
            (
                concat!(
                    r#"{"type":"item.completed","item":{"id":"z"}}"#,
                    "\n",
                    r#"{"type":"turn.completed"}"#,
                    "\n"
                ),
                "?",
            ),
        ] {
            for search in [false, true] {
                let mut m = made(codex_says("what the tool read", events, 0, ""), "");
                with_codex(&mut m);
                let e = err(ask_model(
                    &m.world,
                    "写",
                    &cfg,
                    "report",
                    &asked("codex", None, search),
                ));
                assert_eq!(
                    e,
                    format!("RuntimeError('Codex 用了不该有的工具（{kind}），这次的回答不用')"),
                    "{kind} {search}"
                );
                assert!(!e.contains("what the tool read"));
            }
        }
        assert_eq!(
            codex_events(
                "{\"type\":\"item.completed\",\"item\":{\"type\":\"reasoning\"}}\n[1]\n\n",
                false
            ),
            CodexSaid::default()
        );
        assert!(codex_events(DONE, false).done && !codex_events(DONE, true).searched);
        assert!(codex_events(SEARCHED, true).searched);
        // (asked to search, and answered with no search made: from memory, not from the web)
        let mut m = made(codex_says("{\"finds\": []}", DONE, 0, ""), "");
        with_codex(&mut m);
        assert_eq!(
            err(ask_model(
                &m.world,
                "找",
                &cfg,
                "report",
                &asked("codex", None, true)
            )),
            "RuntimeError('Codex 没有搜索就回答了，这次的回答不用')"
        );
    }

    /// The check of the events holds only for a Codex that prints them as this version knows them: an event of
    /// another name, or no word that the turn was completed, and the answer is not used. (The rest of the run fails
    /// the same way before a Codex that changed: a switch it does not know ends it.)
    #[test]
    fn a_confined_codex_whose_events_are_not_known_is_not_believed() {
        let cfg = crate::config::defaults();
        let ask = asked("codex", None, false);
        for (events, kind) in [
            // (the same command run, said in another protocol's words, and in an older shape)
            (
                concat!(
                    r#"{"type":"item/completed","item":{"type":"command_execution"}}"#,
                    "\n",
                    r#"{"type":"turn.completed"}"#,
                    "\n"
                ),
                "item/completed",
            ),
            (
                concat!(
                    r#"{"msg":{"type":"exec_command_begin","command":["cat","x"]}}"#,
                    "\n",
                    r#"{"type":"turn.completed"}"#,
                    "\n"
                ),
                "?",
            ),
            (
                concat!(
                    r#"{"type":"tool.called","name":"shell"}"#,
                    "\n",
                    r#"{"type":"turn.completed"}"#,
                    "\n"
                ),
                "tool.called",
            ),
        ] {
            let mut m = made(codex_says("an answer", events, 0, ""), "");
            with_codex(&mut m);
            assert_eq!(
                err(ask_model(&m.world, "写", &cfg, "report", &ask)),
                format!(
                    "RuntimeError('Codex 输出了这个版本不认识的事件（{kind}），这次的回答不用')"
                ),
                "{kind}"
            );
        }
        // (no event at all, as when they went elsewhere; and events that never say the turn was completed)
        for events in [
            "",
            "some words that are no JSON\n",
            concat!(
                r#"{"type":"item.completed","item":{"id":"i","type":"agent_message","text":"x"}}"#,
                "\n"
            ),
        ] {
            let mut m = made(codex_says("an answer", events, 0, ""), "");
            with_codex(&mut m);
            assert_eq!(
                err(ask_model(&m.world, "写", &cfg, "report", &ask)),
                "RuntimeError('Codex 没有说这一轮做完了，这次的回答不用')",
                "{events:?}"
            );
        }
        // (with them: taken)
        let mut m = made(codex_says("an answer", DONE, 0, ""), "");
        with_codex(&mut m);
        assert_eq!(
            ask_model(&m.world, "写", &cfg, "report", &ask).unwrap(),
            "an answer"
        );
    }

    #[test]
    fn a_confined_codex_that_fails_says_why() {
        let cfg = crate::config::defaults();
        let ask = asked("codex", None, false);
        // (a Codex that does not know a switch ends at once: its own words)
        let mut m = made(
            codex_says("", "", 1, "Error: Unknown feature flag: sleep_tool\n"),
            "",
        );
        with_codex(&mut m);
        assert_eq!(
            err(ask_model(&m.world, "写", &cfg, "report", &ask)),
            "RuntimeError('Error: Unknown feature flag: sleep_tool')"
        );
        // (what the turn said went wrong, before what it printed beside)
        let failed = concat!(
            r#"{"type":"turn.failed","error":{"message":"usage limit reached"}}"#,
            "\n"
        );
        let mut m = made(codex_says("", failed, 1, "noise"), "");
        with_codex(&mut m);
        assert_eq!(
            err(ask_model(&m.world, "写", &cfg, "report", &ask)),
            "RuntimeError('usage limit reached')"
        );
        // (no answer and nothing said)
        let mut m = made(codex_says("", DONE, 0, ""), "");
        with_codex(&mut m);
        assert_eq!(
            err(ask_model(&m.world, "写", &cfg, "report", &ask)),
            "RuntimeError('exit 0')"
        );
        // (an answer left behind by a run that failed is not taken)
        let mut m = made(codex_says("half an answer", DONE, 1, ""), "");
        with_codex(&mut m);
        assert_eq!(
            err(ask_model(&m.world, "写", &cfg, "report", &ask)),
            "RuntimeError('exit 1')"
        );
        // (it took too long: as any program's)
        let mut m = made(|_| Err(Failed::Timeout("300 seconds".into())), "");
        with_codex(&mut m);
        assert!(
            err(ask_model(&m.world, "写", &cfg, "report", &ask)).starts_with("TimeoutExpired(")
        );
        // (a model's name that the command line would read as a switch: nothing is run)
        let mut m = made(|_| unreachable!("no program is run"), "");
        with_codex(&mut m);
        let e = err(ask_model(
            &m.world,
            "写",
            &cfg,
            "report",
            &asked(
                "codex",
                Some("--dangerously-bypass-approvals-and-sandbox"),
                false,
            ),
        ));
        assert_eq!(e, "RuntimeError('Codex 的模型名不能以 - 开头')");
        assert!(m.ran.lock().unwrap().is_empty());
    }

    /// What an earlier deck of the same process number left in the cache (a run cut short) is never this run's: its
    /// answer file is not read as this run's answer, its folder is not what this run stands in.
    #[test]
    fn an_answer_left_by_an_earlier_run_is_not_this_run_s() {
        let cfg = crate::config::defaults();
        let ask = asked("codex", None, false);
        let leave = |m: &Made| {
            std::fs::create_dir_all(&m.world.cache).unwrap();
            // (the calls are numbered across the whole program, other tests' among them: the next two hundred)
            let from = CALL.load(Ordering::Relaxed);
            for n in from..from + 200 {
                let name = format!("codex-{}-{n}", std::process::id());
                std::fs::write(m.world.cache.join(format!("{name}.txt")), "an old answer").unwrap();
                std::fs::create_dir_all(m.world.cache.join(&name)).unwrap();
                std::fs::write(m.world.cache.join(&name).join("AGENTS.md"), "old").unwrap();
            }
        };
        // (a Codex that ends well and writes no answer: the old one is not taken for it)
        let mut m = made(codex_says("", DONE, 0, ""), "");
        with_codex(&mut m);
        leave(&m);
        assert_eq!(
            err(ask_model(&m.world, "写", &cfg, "report", &ask)),
            "RuntimeError('exit 0')"
        );
        // (and one that answers stands in an empty folder, with no file where its answer goes: `codex_says` looks)
        let mut m = made(codex_says("a new answer", DONE, 0, ""), "");
        with_codex(&mut m);
        leave(&m);
        assert_eq!(
            ask_model(&m.world, "写", &cfg, "report", &ask).unwrap(),
            "a new answer"
        );
    }

    #[test]
    fn codex_is_found_by_its_real_path_or_not_run_at_all() {
        let cfg = crate::config::defaults();
        let ask = asked("codex", None, false);
        // (no PATH, and a PATH with no codex on it: nothing is run)
        let m = made(|_| unreachable!("no program is run"), "");
        let e = err(ask_model(&m.world, "写", &cfg, "report", &ask));
        assert!(e.starts_with("RuntimeError('没有找到 Codex 的程序"), "{e}");
        let dir = m.dir.path().canonicalize().unwrap();
        let env = |path: String| Env::from([("PATH".to_string(), path)]);
        let s = |p: &Path| p.to_string_lossy().into_owned();
        assert_eq!(codex_program(&env(s(&dir))), None);
        assert_eq!(codex_program(&Env::new()), None);
        // (alone in its folder: the program, and no host)
        let own = dir.join("opt/codex-home");
        program_at(&own.join("codex"), 0o755);
        assert_eq!(
            codex_program(&env(format!(":{}", s(&own)))),
            Some((s(&own.join("codex")), vec![]))
        );
        // (a file that may not be run, and a folder of that name, are no program; the next one on the PATH is)
        let (dead, folder) = (dir.join("dead"), dir.join("folder"));
        program_at(&dead.join("codex"), 0o644);
        std::fs::create_dir_all(folder.join("codex")).unwrap();
        let path = format!("{}:{}:{}", s(&dead), s(&folder), s(&own));
        assert_eq!(
            codex_program(&env(path)).map(|p| p.0),
            Some(s(&own.join("codex")))
        );
        // (its host a link to where it really lies: both names, since Codex starts it by the one beside it)
        let linked = dir.join("linked/bin");
        program_at(&linked.join("codex"), 0o755);
        program_at(&dir.join("linked/libexec/host"), 0o755);
        std::os::unix::fs::symlink(dir.join("linked/libexec/host"), linked.join(CODEX_HOST))
            .unwrap();
        assert_eq!(
            codex_program(&env(s(&linked))),
            Some((
                s(&linked.join("codex")),
                vec![
                    s(&linked.join(CODEX_HOST)),
                    s(&dir.join("linked/libexec/host"))
                ]
            ))
        );
        // (its host a link to Codex's own program, as one program under several names: named once)
        let multi = dir.join("multi/bin");
        program_at(&multi.join("codex"), 0o755);
        std::os::unix::fs::symlink("codex", multi.join(CODEX_HOST)).unwrap();
        assert_eq!(
            codex_program(&env(s(&multi))),
            Some((s(&multi.join("codex")), vec![s(&multi.join(CODEX_HOST))]))
        );
        // (a path with a mark a pattern is written with names more than one file to some readers: refused)
        for mark in ["g[1]", "st*r", "q?", "b{a,c}"] {
            let odd = dir.join(mark).join("bin");
            program_at(&odd.join("codex"), 0o755);
            assert_eq!(codex_program(&env(s(&odd))), None, "{mark}");
        }
        // (a path that cannot stand in a TOML string of the arguments: refused, not escaped; the host's too)
        let odd = dir.join("a\"b/bin");
        program_at(&odd.join("codex"), 0o755);
        assert_eq!(codex_program(&env(s(&odd))), None);
        let odd_host = dir.join("oddhost/bin");
        program_at(&odd_host.join("codex"), 0o755);
        program_at(&dir.join("oddhost/a\\b"), 0o755);
        std::os::unix::fs::symlink(dir.join("oddhost/a\\b"), odd_host.join(CODEX_HOST)).unwrap();
        assert_eq!(codex_program(&env(s(&odd_host))), None);
        let mut m = made(|_| unreachable!("no program is run"), "");
        on_path(&mut m, &s(&odd));
        assert!(
            err(ask_model(&m.world, "写", &cfg, "report", &ask))
                .starts_with("RuntimeError('没有找到 Codex 的程序")
        );
        assert!(m.ran.lock().unwrap().is_empty());
    }

    /// Wherever Codex's program lies, the wall opens that file (and for a search its host) and never the folder it
    /// is in: a Codex kept as a plain file in the person's own `bin` or `.local/bin` does not put the home folder, or
    /// the deck's own folders under `.local`, inside the wall.
    #[test]
    fn the_wall_opens_codex_s_own_files_and_never_a_folder() {
        let cfg = crate::config::defaults();
        for place in ["bin", ".local/bin", ".cargo/bin", ""] {
            let mut m = made(
                |r: &Run| {
                    let out = &r.argv()[r.argv().iter().position(|a| a == "-o").unwrap() + 1];
                    std::fs::write(out, "ok").unwrap();
                    let live = r.argv().iter().any(|a| a == "web_search=\"live\"");
                    Ok(Ran::new(0, if live { SEARCHED } else { DONE }, ""))
                },
                "",
            );
            let home = m.dir.path().canonicalize().unwrap().join("home/name");
            let bin = home.join(place);
            program_at(&bin.join("codex"), 0o755);
            program_at(&bin.join(CODEX_HOST), 0o755);
            // (what a person keeps there)
            std::fs::write(bin.join("my-own-script"), "a secret").unwrap();
            on_path(&mut m, &bin.to_string_lossy());
            let real = bin.join("codex").to_string_lossy().into_owned();
            let host = bin.join(CODEX_HOST).to_string_lossy().into_owned();
            for search in [false, true] {
                ask_model(
                    &m.world,
                    "写",
                    &cfg,
                    "report",
                    &asked("codex", None, search),
                )
                .unwrap();
            }
            let ran = m.ran.lock().unwrap();
            assert_eq!(ran[0].argv()[13], wall(&[&real]), "{place}");
            assert_eq!(ran[1].argv()[13], wall(&[&real, &host]), "{place}");
            // (nothing else of the home is named anywhere: only the program, and the wall as it was just read)
            let home = home.to_string_lossy().into_owned();
            for r in ran.iter() {
                for (i, a) in r.argv().iter().enumerate() {
                    assert!(i == 0 || i == 13 || !a.contains(&home), "{place}: {a}");
                }
            }
        }
    }
}
