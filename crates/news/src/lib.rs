//! News (`docs/design/briefs/57-news.md`): newsletters the deck makes, a page to read and rate them, what the ratings
//! change (part A of the brief), and sending an issue by email and SMS through an HTTP service a file describes (part
//! B: `send`, `message`, `sending`).
//!
//! **The things.** A **newsletter** (`letter`) is a name, the language it is written in, a clock (every day at a time,
//! every week on some days at a time, or by hand only), a size (3 to 20 items an issue), a source (Claude Code's or
//! Codex's own search, or one search service described by a file), the topics it follows (1 to 12, each with a line of
//! what is wanted of it, search words of its own or of the deck's, on or off, and a weight the person moves), the
//! person's own words to the writer (`wish`), the sites the person blocked, what the ratings taught (`learned`), and
//! where its issues are sent (`send`: one email and one SMS service, up to five recipients each, and when). An
//! **issue** is what one run made: a title, a lead and items; an **item** is one piece of news: its title, a summary,
//! why it matters, its link and its picture.
//!
//! **Who writes** (`writer`): the deck's briefing model, or a model of the plugin's own (Claude Code, Codex, or a model
//! at an address with a key of its own), asked with no tools: every prompt of the plugin that holds text from the web.
//!
//! This crate is a **built-in plugin** of the deck (`sturnus_deck::builtins`), the first that is **off until the person
//! switches it on** (`Builtin::usual_on`): its tables (`nw_`, in the sessions' record, made as it loads), its routes,
//! its action, its loop (the clock) and its page. It brings no word to `amail`.

pub mod feed;
pub mod fetch;
pub mod files;
pub mod letter;
pub mod make;
pub mod message;
pub mod rate;
pub mod routes;
pub mod search;
pub mod send;
pub mod sending;
pub mod store;
pub mod writer;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use sturnus_deck::api::Model;
use sturnus_deck::config::Config;
use sturnus_publish::secrets::Secrets;
use sturnus_store::Book;

pub use letter::{Learned, Letter, Topic, When};
pub use routes::{Parts, builtin, builtin_with, plugin};
pub use search::Service;

/// The name the plugin is loaded and provided under, its id among the built-in plugins, and its key in the settings
/// (`plugins.news`).
pub const NEWS: &str = "news";
/// Newsletters at most.
pub const LETTERS_MOST: usize = 12;

/// The deck's clock.
pub type Clock = Arc<dyn Fn() -> f64 + Send + Sync>;
/// Whether Codex's command line is on this machine, as the deck's service finds it (`codex_found`).
pub type Found = Arc<dyn Fn() -> bool + Send + Sync>;

/// Whether Codex's command line is on this machine: `codex` on the service's `PATH`, as the model layer would start it
/// (`sturnus_deck::models::codex_program`). Nothing is started.
pub fn codex_found() -> bool {
    let env: sturnus_base::run::Env = std::env::vars().collect();
    sturnus_deck::models::codex_program(&env).is_some()
}

/// Why something was not done, in Chinese and in English.
pub type Why = (String, String);

/// WHY in two languages, owned.
pub fn why(zh: impl Into<String>, en: impl Into<String>) -> Why {
    (zh.into(), en.into())
}

/// The plugin's folder under the deck's state folder: `news` beside the sessions' record.
pub fn state_folder() -> PathBuf {
    sturnus_base::paths::sessions_db()
        .parent()
        .map(|p| p.join(NEWS))
        .unwrap_or_else(|| PathBuf::from(NEWS))
}

/// The plugin: its record, the deck's clock, the settings, the model it asks, the secrets, where the person's own
/// search files are and how a search is sent, and whether it was switched off.
#[derive(Clone)]
pub struct News {
    pub book: Arc<Book>,
    pub clock: Clock,
    pub cfg: Arc<Config>,
    pub model: Arc<dyn Model>,
    pub secrets: Arc<Secrets>,
    /// The person's own search files (`news/search` beside the deck's settings).
    pub own: PathBuf,
    /// How a search's request is sent (`search::send`; a test's own in its tests), and how long it is given.
    pub send: search::Send,
    pub search_wait: Duration,
    /// The person's own send files (`news/send` beside the deck's settings).
    pub send_own: PathBuf,
    /// How a message's request is sent to a send service (`send::post`; a test's own in its tests), how long it is
    /// given, and the pause before its one more try (`sending::AGAIN_AFTER`).
    pub post: send::Post,
    pub post_wait: Duration,
    pub post_again: Duration,
    /// This machine on its tailnet: the address of the link back an issue sent may carry (`NoTailnet` until the
    /// plugin is loaded on the deck's web side).
    pub tailnet: Arc<dyn sturnus_deck::tailnet::Tailnet>,
    /// How pages and pictures are fetched (`fetch::Pages::real`; a test's own resolver and door in its tests).
    pub pages: fetch::Pages,
    /// The plugin's folder under the deck's state folder (`news`, beside the record): the pictures it keeps.
    pub state: PathBuf,
    /// Seconds a model with no tools is given for one answer.
    pub model_wait: f64,
    /// A deck run to try things on (`STURNUS_DRY`): nothing is searched, fetched or asked.
    pub dry: bool,
    /// Whether Codex is on this machine (`codex_found`; a test's own in its tests): the page offers Codex's own search
    /// and Codex as the writer only where it is, or where it is already chosen.
    pub codex: Found,
    /// What is known now and kept nowhere: the issues in line, the run under way (`make::Live`).
    pub live: Arc<Mutex<make::Live>>,
    /// Set when the person switches the plugin off: nothing more is begun, and a run under way stops at its next step.
    pub off: Arc<AtomicBool>,
}

impl News {
    /// The plugin over its record (its tables made where they are not yet).
    pub fn new(
        book: Arc<Book>,
        clock: Clock,
        cfg: Arc<Config>,
        model: Arc<dyn Model>,
    ) -> anyhow::Result<News> {
        store::make_tables(&book)?;
        Ok(News {
            book,
            clock,
            cfg,
            model,
            secrets: Arc::new(Secrets::files(sturnus_publish::secrets::folder())),
            own: search::own_folder(),
            send: Arc::new(search::send),
            search_wait: search::WAIT,
            send_own: send::own_folder(),
            post: Arc::new(send::post),
            post_wait: send::WAIT,
            post_again: sending::AGAIN_AFTER,
            tailnet: Arc::new(sturnus_deck::tailnet::NoTailnet),
            pages: fetch::Pages::real(),
            state: state_folder(),
            model_wait: make::MODEL_WAIT,
            dry: sturnus_base::paths::dry(),
            codex: Arc::new(codex_found),
            live: Arc::default(),
            off: Arc::default(),
        })
    }

    pub fn now(&self) -> f64 {
        (self.clock)()
    }

    pub fn is_off(&self) -> bool {
        self.off.load(Ordering::SeqCst)
    }

    /// The plugin's own settings (`plugins.news`).
    pub fn settings(&self) -> serde_json::Value {
        self.cfg
            .get("plugins")
            .get(NEWS)
            .cloned()
            .unwrap_or_default()
    }

    /// The plugin's setting KEY kept (`plugins.news.KEY`) as VALUE, or taken away (None): saved to the settings' file
    /// first, and holding in the running deck once that held.
    pub fn setting_put(&self, key: &str, value: Option<serde_json::Value>) -> std::io::Result<()> {
        self.cfg.plugin_saved(NEWS, |mine| {
            match &value {
                Some(v) => mine.insert(key.into(), v.clone()),
                None => mine.remove(key),
            };
        })
    }

    /// Every newsletter, in the order they were made.
    pub fn letters(&self) -> anyhow::Result<Vec<Letter>> {
        store::letters(&self.book)
    }

    pub fn letter(&self, id: &str) -> anyhow::Result<Option<Letter>> {
        store::letter(&self.book, id)
    }

    /// A newsletter made or changed from what the page sent (BODY: its fields, `id` for one that is there): judged
    /// whole first (`letter::judged`), then kept. The newsletter as kept, or why not.
    pub fn letter_set(
        &self,
        body: &serde_json::Map<String, serde_json::Value>,
    ) -> anyhow::Result<Result<Letter, Why>> {
        let id = body.get("id").and_then(|v| v.as_str()).unwrap_or("");
        let was = if id.is_empty() {
            None
        } else {
            match self.letter(id)? {
                Some(l) => Some(l),
                None => {
                    return Ok(Err(why(
                        "没有这份资讯（可能刚被删掉）",
                        "No such newsletter (it may have just been removed)",
                    )));
                }
            }
        };
        if was.is_none() && self.letters()?.len() >= LETTERS_MOST {
            return Ok(Err(why(
                format!("最多 {LETTERS_MOST} 份资讯：先删掉一份不要的"),
                format!("{LETTERS_MOST} newsletters at most: remove one you no longer want first"),
            )));
        }
        let lang = sturnus_base::lang::lang_now();
        let letter = match letter::judged(body, was.as_ref(), self.now(), lang) {
            Ok(l) => l,
            Err(w) => return Ok(Err(w)),
        };
        // (the topics whose fixed sources were not sent: they stay as they are kept when this is)
        let unsaid: Vec<String> = body
            .get("topics")
            .and_then(|v| v.as_array())
            .into_iter()
            .flatten()
            .filter(|t| t.get("feeds").is_none())
            .filter_map(|t| Some(t.get("id")?.as_str()?.to_string()))
            .collect();
        // (a new one is put in; one that was there is kept over itself, and stays removed if it was removed since)
        // (and what the form never sets is taken from what is kept at that moment, not from the copy it was judged
        // against: a sending, a blocked site or a learned text another action kept meanwhile stays)
        if was.is_none() {
            store::letter_put(&self.book, &letter)?;
        } else if !store::letter_change(&self.book, &letter.id, |kept| {
            let mut new = Letter {
                send: kept.send.clone(),
                blocked: kept.blocked.clone(),
                learned: kept.learned.clone(),
                learned_before: kept.learned_before.clone(),
                ..letter.clone()
            };
            // (and the topics themselves, where none were sent)
            if body.get("topics").is_none() {
                new.topics = kept.topics.clone();
            }
            // (and the search words the deck wrote for a topic, as they are kept now for the topic's name and line
            // as the form has them: a making may have kept them since the form was judged)
            for t in &mut new.topics {
                let k = kept.topics.iter().find(|k| k.id == t.id);
                if let Some(k) = k.filter(|_| unsaid.contains(&t.id)) {
                    t.feeds = k.feeds.clone();
                }
                if let Some(k) = k.filter(|k| {
                    !k.deck_for.is_empty() && k.deck_for == letter::words_key(&t.name, &t.want)
                }) {
                    t.deck_words = k.deck_words.clone();
                    t.deck_for = k.deck_for.clone();
                }
            }
            *kept = new;
        })? {
            return Ok(Err(why(
                "没有这份资讯（可能刚被删掉）",
                "No such newsletter (it may have just been removed)",
            )));
        }
        Ok(Ok(letter))
    }

    /// The newsletter ID removed, with its issues, items, ratings and what it has seen. Whether there was one.
    pub fn letter_drop(&self, id: &str) -> anyhow::Result<bool> {
        store::letter_drop(&self.book, id)
    }

    // ---------- the search services ----------

    /// Every search service (`search::all`), with the names of the person's files left out.
    pub fn services(&self) -> (Vec<Service>, Vec<String>) {
        search::all(&self.own)
    }

    /// Whether the person's switch KEY (`nw_trust`) is on for the bytes whose SHA-256 is SHA.
    fn switched(&self, key: &str, sha: &str) -> bool {
        store::trust(&self.book, key)
            .ok()
            .flatten()
            .is_some_and(|kept| kept == sha)
    }

    /// The person's switch KEY of an own file of theirs: FILE is that file as it is now (whether it has faults, and
    /// the SHA-256 of its bytes; None when there is no such own file), SHA the bytes they were shown. On for those
    /// bytes (refused when the file is no longer those bytes, or has faults), or off. WHAT says which kind of file, in
    /// the two languages. Why not.
    fn switch_set(
        &self,
        key: &str,
        file: Option<(bool, &str)>,
        sha: &str,
        on: bool,
        what: (&str, &str),
    ) -> anyhow::Result<Result<(), Why>> {
        let Some((usable, now)) = file else {
            return Ok(Err(why(
                format!("只有你自己的{}文件要打开；随程序带的不用", what.0),
                format!(
                    "Only your own {} files are switched on; a shipped one needs no switch",
                    what.1
                ),
            )));
        };
        if !on {
            store::trust_drop(&self.book, key)?;
            return Ok(Ok(()));
        }
        if !usable {
            return Ok(Err(why(
                "这个文件有错，修好之前打不开",
                "The file has faults and cannot be switched on until mended",
            )));
        }
        if now != sha {
            return Ok(Err(why(
                "文件在你看过之后又改了：看一遍现在的再打开",
                "The file changed after you looked at it: look at it as it is now, then switch it on",
            )));
        }
        store::trust_put(&self.book, key, sha, self.now())?;
        Ok(Ok(()))
    }

    /// Whether the person switched S on for its bytes as they are: a shipped one is the program's and needs no switch.
    pub fn trusted(&self, s: &Service) -> bool {
        !s.own() || self.switched(&s.id, &s.sha)
    }

    /// The service ID ready to be called, with its key (read from the secrets only then): it is there, its file has
    /// no fault, one of the person's own is switched on for its bytes as they are, and one that takes a key has one.
    /// Why not.
    pub fn service_ready(&self, id: &str) -> Result<(Service, Option<String>), Why> {
        let Some(s) = search::one(&self.own, id) else {
            return Err(why(
                format!("没有搜索服务 {id}：换一个来源"),
                format!("There is no search service {id}: choose another source"),
            ));
        };
        if !s.usable() {
            return Err(why(
                format!("搜索服务 {id} 的文件有错，修好之前用不了"),
                format!(
                    "The search service {id}'s file has faults and is used for nothing until mended"
                ),
            ));
        }
        if !self.trusted(&s) {
            return Err(why(
                format!(
                    "你自己的搜索文件 {id} 还没打开，或打开后改过：在 设置 → 程序和插件 → 资讯 里看过它发到哪里再打开"
                ),
                format!(
                    "Your own search file {id} is not switched on, or changed since it was: see where it sends in Settings → Program & plugins → News, then switch it on"
                ),
            ));
        }
        let key = match &s.key {
            None => None,
            Some(_) => {
                let by = format!("news: the search service {id}");
                match self.secrets.get(&search::secret_name(id), &by, self.now()) {
                    Some(k) => Some(k),
                    None => {
                        return Err(why(
                            format!("搜索服务 {} 还没有设密钥", s.name),
                            format!("No key is set for the search service {}", s.name),
                        ));
                    }
                }
            }
        };
        Ok((s, key))
    }

    /// The person's switch of their own search file ID: on for the bytes whose SHA-256 is SHA, the bytes they were
    /// shown (refused when the file is no longer those bytes, or has faults), or off. Why not.
    pub fn trust_set(&self, id: &str, sha: &str, on: bool) -> anyhow::Result<Result<(), Why>> {
        let file = search::one(&self.own, id).filter(Service::own);
        self.switch_set(
            id,
            file.as_ref().map(|s| (s.usable(), s.sha.as_str())),
            sha,
            on,
            ("搜索", "search"),
        )
    }

    /// The key of the service ID kept (VALUE, judged as every secret is), or taken away (None). Why not, never with the
    /// key in it.
    pub fn key_set(&self, id: &str, value: Option<&str>) -> Result<(), Why> {
        if search::one(&self.own, id).is_none_or(|s| s.key.is_none()) {
            return Err(why(
                "这个搜索服务不用密钥",
                "This search service takes no key",
            ));
        }
        let name = search::secret_name(id);
        let r = match value {
            Some(v) => self.secrets.set(&name, v, self.now()),
            None => Secrets::drop(&self.secrets, &name).map(|_| ()),
        };
        r.map_err(|w: String| (w.clone(), w))
    }

    /// Whether a key is kept for the service ID.
    pub fn key_is_set(&self, id: &str) -> bool {
        self.secrets.has(&search::secret_name(id))
    }

    /// The model the person chose for the service ID, a model given a search tool (`plugins.news.search_models.ID`):
    /// '' where none is chosen, or what is kept is no model's name.
    pub fn service_model_chosen(&self, id: &str) -> String {
        self.settings()
            .get("search_models")
            .and_then(|m| m.get(id))
            .and_then(serde_json::Value::as_str)
            .filter(|m| letter::a_model_name(m))
            .unwrap_or("")
            .to_string()
    }

    /// The model S runs on where it is a model given a search tool (`{{model}}`): the person's choice, else the one its
    /// file names ('' for a service that is none).
    pub fn service_model(&self, s: &Service) -> String {
        let Some((_, default)) = &s.model else {
            return String::new();
        };
        let chosen = self.service_model_chosen(&s.id);
        if chosen.is_empty() {
            default.clone()
        } else {
            chosen
        }
    }

    /// The model of the service ID kept as the person's choice (MODEL; '' goes back to the one its file names). Why
    /// not.
    pub fn service_model_set(&self, id: &str, model: &str) -> anyhow::Result<Result<(), Why>> {
        if search::one(&self.own, id).is_none_or(|s| s.model.is_none()) {
            return Ok(Err(why(
                "这个搜索服务不用选模型",
                "This search service takes no model",
            )));
        }
        let model = model.trim();
        if !model.is_empty() && !letter::a_model_name(model) {
            return Ok(Err(writer::model_name_why()));
        }
        // (the choices as they stand when this one is saved: another service's, saved a moment before, stays)
        self.cfg.plugin_saved(NEWS, |mine| {
            let mut all = match mine.get("search_models") {
                Some(serde_json::Value::Object(m)) => m.clone(),
                _ => serde_json::Map::new(),
            };
            if model.is_empty() {
                all.remove(id);
            } else {
                all.insert(id.to_string(), serde_json::json!(model));
            }
            if all.is_empty() {
                mine.remove("search_models");
            } else {
                mine.insert("search_models".into(), serde_json::Value::Object(all));
            }
        })?;
        Ok(Ok(()))
    }

    // ---------- the send services ----------

    /// Every send service (`send::all`), with the names of the person's files left out.
    pub fn send_services(&self) -> (Vec<send::Service>, Vec<String>) {
        send::all(&self.send_own)
    }

    /// Whether the person switched the send service S on for its bytes as they are (a shipped one needs no switch).
    pub fn send_trusted(&self, s: &send::Service) -> bool {
        !s.own() || self.switched(&send::switch_key(&s.id), &s.sha)
    }

    /// The person's switch of their own send file ID (`trust_set`, for a send file).
    pub fn send_trust_set(&self, id: &str, sha: &str, on: bool) -> anyhow::Result<Result<(), Why>> {
        let file = send::one(&self.send_own, id).filter(send::Service::own);
        self.switch_set(
            &send::switch_key(id),
            file.as_ref().map(|s| (s.usable(), s.sha.as_str())),
            sha,
            on,
            ("发送", "send"),
        )
    }

    /// What messages through the send service ID are sent from, as the person set it ('' none).
    pub fn send_from(&self, id: &str) -> String {
        store::meta(&self.book, &format!("send_from:{id}"))
            .ok()
            .flatten()
            .and_then(|v| v.as_str().and_then(send::a_from))
            .unwrap_or_default()
    }

    /// What messages through the send service ID are sent from, kept ('' takes it away). Why not.
    pub fn send_from_set(&self, id: &str, from: &str) -> anyhow::Result<Result<(), Why>> {
        if send::one(&self.send_own, id).is_none_or(|s| s.from.is_none()) {
            return Ok(Err(why(
                "这个发送服务不用填发件人",
                "This send service takes no sender",
            )));
        }
        let Some(f) = send::a_from(from) else {
            return Ok(Err(why(
                format!("发件人是一行字，最多 {} 个字", send::FROM_MOST),
                format!(
                    "The sender is one line of {} characters at most",
                    send::FROM_MOST
                ),
            )));
        };
        store::meta_set(
            &self.book,
            &format!("send_from:{id}"),
            &serde_json::json!(f),
        )?;
        Ok(Ok(()))
    }

    /// The key (ACCOUNT false) or the account (true) of the send service ID kept (VALUE, judged as every secret is,
    /// an account also by its shape), or taken away (None). Why not, never with the value in it.
    pub fn send_secret_set(&self, id: &str, account: bool, value: Option<&str>) -> Result<(), Why> {
        let s = send::one(&self.send_own, id);
        if !account && s.as_ref().is_none_or(|s| s.key.is_none()) {
            return Err(why(
                "这个发送服务不用密钥",
                "This send service takes no key",
            ));
        }
        if account && s.as_ref().is_none_or(|s| s.account.is_none()) {
            return Err(why(
                "这个发送服务不用账号",
                "This send service takes no account",
            ));
        }
        if account && value.is_some_and(|v| !send::an_account(v.trim())) {
            return Err(why(
                format!(
                    "账号只能用字母、数字、- 和 _，最多 {} 个",
                    send::ACCOUNT_MOST
                ),
                format!(
                    "An account is letters, digits, - and _, {} at most",
                    send::ACCOUNT_MOST
                ),
            ));
        }
        let name = if account {
            send::account_name(id)
        } else {
            send::key_name(id)
        };
        let r = match value {
            Some(v) => self.secrets.set(&name, v.trim(), self.now()),
            None => Secrets::drop(&self.secrets, &name).map(|_| ()),
        };
        r.map_err(|w: String| (w.clone(), w))
    }

    /// Whether a key (ACCOUNT false) or an account (true) is kept for the send service ID.
    pub fn send_secret_is_set(&self, id: &str, account: bool) -> bool {
        self.secrets.has(&if account {
            send::account_name(id)
        } else {
            send::key_name(id)
        })
    }

    /// The send service ID ready to send a message of KIND: it is there and of that kind, its file has no fault, one of
    /// the person's own is switched on for its bytes as they are, and what it asks for is set: its key and its account
    /// (read from the secrets only then), what it sends from. The service, the key, the account and the sender; why
    /// not.
    pub fn send_ready(&self, id: &str, kind: &str) -> Result<send::Ready, Why> {
        let Some(s) = send::one(&self.send_own, id) else {
            return Err(why(
                format!("没有发送服务 {id}：换一个"),
                format!("There is no send service {id}: choose another"),
            ));
        };
        if !s.usable() {
            return Err(why(
                format!("发送服务 {id} 的文件有错，修好之前用不了"),
                format!(
                    "The send service {id}'s file has faults and is used for nothing until mended"
                ),
            ));
        }
        if s.kind != kind {
            return Err(why(
                format!(
                    "发送服务 {} 不是发{}的",
                    s.name,
                    if kind == "sms" { "短信" } else { "邮件" }
                ),
                format!(
                    "The send service {} does not send {}",
                    s.name,
                    if kind == "sms" { "SMS" } else { "email" }
                ),
            ));
        }
        if !self.send_trusted(&s) {
            return Err(why(
                format!(
                    "你自己的发送文件 {id} 还没打开，或打开后改过：在 设置 → 程序和插件 → 资讯 里看过它发到哪里再打开"
                ),
                format!(
                    "Your own send file {id} is not switched on, or changed since it was: see where it sends in Settings → Program & plugins → News, then switch it on"
                ),
            ));
        }
        let from = self.send_from(id);
        if s.from.is_some() && from.is_empty() {
            return Err(why(
                format!("发送服务 {} 还没填发件人", s.name),
                format!("No sender is set for the send service {}", s.name),
            ));
        }
        let by = format!("news: the send service {id}");
        let read = |name: String, what: (&str, &str)| -> Result<String, Why> {
            self.secrets.get(&name, &by, self.now()).ok_or_else(|| {
                why(
                    format!("发送服务 {} 还没设{}", s.name, what.0),
                    format!("No {} is set for the send service {}", what.1, s.name),
                )
            })
        };
        let account = match &s.account {
            None => None,
            Some(_) => {
                let a = read(send::account_name(id), ("账号", "account"))?;
                if !send::an_account(&a) {
                    return Err(why(
                        format!("发送服务 {} 的账号不对：只能用字母、数字、- 和 _", s.name),
                        format!(
                            "The account of the send service {} is not one: letters, digits, - and _ only",
                            s.name
                        ),
                    ));
                }
                Some(a)
            }
        };
        let key = match &s.key {
            None => None,
            Some(_) => Some(read(send::key_name(id), ("密钥", "key"))?),
        };
        Ok(send::Ready {
            service: s,
            key,
            account,
            from,
        })
    }
}
