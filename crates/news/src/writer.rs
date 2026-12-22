//! Who writes (brief 58, section 3), and the plugin's settings of the models it asks.
//!
//! The writer is the plugin's setting `plugins.news.writer`, the same for every newsletter:
//!
//! - nothing (or `{}`): the deck's briefing model (the kind of work `report`), as the settings give it;
//! - `{"source": "claude", "model": "sonnet"}` (a family's newest, or one version by its own name): Claude Code, with no tools and none of the person's
//!   settings;
//! - `{"source": "codex", "model": "" | NAME}`: Codex, which the model layer runs confined (a sandbox under which it
//!   reads nothing of the person's, writes nothing and reaches no network); '' for Codex's own default model;
//! - `{"source": "api", "url": ADDRESS, "model": NAME}`: a chat completion at an address of the person's (`https`, or
//!   `http` on this machine only: `writer_url`), with a key of the plugin's own (the secret `news_writer`), sent to
//!   that address alone: the secret holds the key with where it was set for (the address's scheme, host and port),
//!   as one value, and it is given only to an address there; it is dropped when the writer is set to anything else.
//!   The deck's own key for the briefing model is never sent there: an empty key goes in its place.
//!
//! Every prompt of the plugin that holds text from the web (the search words, the writer and its one more try, what
//! was learned) is asked through `bare_ask`, with no tools. A writer this version does not read (another source, pi,
//! a field out of its bounds) is asked nothing: an issue stops before anything is searched (`writer_ready`). The
//! writer, its key, and the models of the agents' own searches (`search_model` for Claude Code's, `codex_model` for
//! Codex's) are set by actions of the settings, in a browser signed in only; the key is never given back.

use serde_json::{Map, Value, json};
use sturnus_deck::api::Ask;
use sturnus_deck::catalog::claude_word;
use sturnus_publish::secrets::Secrets;

use super::letter::{MODEL_NAME_MOST, a_model_name};
use super::{News, Why, why};

/// The secret a writer at an address is asked with.
pub const KEY_NAME: &str = "news_writer";
/// Characters of a writer's address at most.
pub const URL_MOST: usize = 300;
/// The address the page's button 「OpenRouter」 fills: its chat completions are an ordinary model at an address.
pub const OPENROUTER: &str = "https://openrouter.ai/api/v1";

/// Why a model's name was refused, in the two languages.
pub fn model_name_why() -> Why {
    why(
        format!("模型的名字只能用字母、数字和 . _ - / :（不以 - 开头），最多 {MODEL_NAME_MOST} 个"),
        format!(
            "A model's name is letters, digits and . _ - / : (not beginning with -), {MODEL_NAME_MOST} at most"
        ),
    )
}

/// The address of a writer at an address as it is kept: `https://HOST[:PORT][/PATH]`, or `http://` only to this
/// machine (`127.0.0.1`, `localhost`, `[::1]`); ASCII, no `?`, no `#`, no name and password, no white space or control
/// character (`sturnus_publish::a_link`), `URL_MOST` characters at most; a host of letters, digits, `-` and `.`. None
/// for anything else.
pub fn writer_url(u: &str) -> Option<String> {
    let u = u.trim();
    if u.len() > URL_MOST || !u.is_ascii() || u.contains(['?', '#']) {
        return None;
    }
    let whole = sturnus_publish::a_link(u)?;
    let (scheme, rest) = whole.split_once("://")?;
    let auth = &rest[..rest.find('/').unwrap_or(rest.len())];
    let (host, port) = match auth.strip_prefix('[') {
        Some(r) => {
            let (h, after) = r.split_once(']')?;
            if h != "::1" {
                return None;
            }
            match after {
                "" => ("[::1]", None),
                a => ("[::1]", Some(a.strip_prefix(':')?)),
            }
        }
        None => match auth.split_once(':') {
            Some((h, p)) => (h, Some(p)),
            None => (auth, None),
        },
    };
    if let Some(p) = port
        && (p.is_empty()
            || p.len() > 5
            || !p.bytes().all(|b| b.is_ascii_digit())
            || !(1..=65535).contains(&p.parse::<u32>().unwrap_or(0)))
    {
        return None;
    }
    let host = host.to_ascii_lowercase();
    let named = host == "[::1]"
        || (!host.starts_with(['.', '-'])
            && !host.ends_with(['.', '-'])
            && !host.contains("..")
            && host
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.'));
    let here = matches!(host.as_str(), "127.0.0.1" | "localhost" | "[::1]");
    (named && !host.is_empty() && (scheme == "https" || (scheme == "http" && here)))
        .then(|| whole.to_string())
}

/// Where a writer's address is, as its key is kept for it: the scheme, host and port as the address says them
/// (`https://models.example:8443`), lower case. Another port is another program, and gets no key set for this one.
fn origin_of(url: &str) -> String {
    let (scheme, rest) = url.split_once("://").unwrap_or(("", url));
    let auth = &rest[..rest.find('/').unwrap_or(rest.len())];
    format!("{scheme}://{auth}").to_ascii_lowercase()
}

/// Who writes.
#[derive(Clone, Debug, PartialEq)]
pub enum Writer {
    /// The deck's briefing model.
    Deck,
    Claude {
        model: String,
    },
    /// '' for Codex's own default model.
    Codex {
        model: String,
    },
    Api {
        url: String,
        model: String,
    },
    /// Set to what this version does not read (its source, as set, cut short): asked nothing.
    Unread(String),
}

impl Writer {
    /// The writer the settings' value V says (`plugins.news.writer`), read with the bounds it is set with.
    pub fn of(v: Option<&Value>) -> Writer {
        let o = match v {
            None | Some(Value::Null) => return Writer::Deck,
            // (`deck` as the page names the briefing model, written by hand: the same as nothing)
            Some(Value::Object(o)) if o.is_empty() || o.get("source") == Some(&json!("deck")) => {
                return Writer::Deck;
            }
            Some(Value::Object(o)) => o,
            Some(_) => return Writer::Unread(String::new()),
        };
        let text = |k: &str| o.get(k).and_then(Value::as_str);
        let source = text("source").unwrap_or("");
        let model = text("model").unwrap_or("");
        match source {
            "claude" if claude_word(model) => Writer::Claude {
                model: model.into(),
            },
            "codex" if model.is_empty() || a_model_name(model) => Writer::Codex {
                model: model.into(),
            },
            "api" if a_model_name(model) => match text("url").and_then(writer_url) {
                Some(url) => Writer::Api {
                    url,
                    model: model.into(),
                },
                None => Writer::Unread(source.into()),
            },
            _ => Writer::Unread(source.chars().take(20).collect()),
        }
    }

    /// Its source: `deck` for the briefing model, `claude`, `codex`, `api`, or the one this version does not read.
    pub fn source(&self) -> &str {
        match self {
            Writer::Deck => "deck",
            Writer::Claude { .. } => "claude",
            Writer::Codex { .. } => "codex",
            Writer::Api { .. } => "api",
            Writer::Unread(s) => s,
        }
    }

    /// As it is kept in the settings (None for the briefing model: the setting is taken away).
    pub fn kept(&self) -> Option<Value> {
        match self {
            Writer::Deck | Writer::Unread(_) => None,
            Writer::Claude { model } => Some(json!({"source": "claude", "model": model})),
            Writer::Codex { model } => Some(json!({"source": "codex", "model": model})),
            Writer::Api { url, model } => {
                Some(json!({"source": "api", "url": url, "model": model}))
            }
        }
    }

    /// The model it names in place of the role's (`Ask::m`): None for the briefing model. Never a `key_of` or a
    /// `key_env`: the key of a writer at an address is the plugin's own, given beside it.
    pub fn m(&self) -> Option<Map<String, Value>> {
        let mut m = Map::new();
        match self {
            Writer::Deck | Writer::Unread(_) => return None,
            Writer::Claude { model } => {
                m.insert("source".into(), json!("claude"));
                m.insert("model".into(), json!(model));
            }
            Writer::Codex { model } => {
                m.insert("source".into(), json!("codex"));
                if !model.is_empty() {
                    m.insert("model".into(), json!(model));
                }
            }
            Writer::Api { url, model } => {
                m.insert("source".into(), json!("api"));
                m.insert("url".into(), json!(url));
                m.insert("model".into(), json!(model));
            }
        }
        Some(m)
    }
}

/// Why a writer this version does not read is asked nothing (Chinese, English).
pub const UNREAD: (&str, &str) = (
    "资讯的写作模型（plugins.news.writer）设成了这个版本读不懂的，或者是 pi（它的命令行带着能读本机文件的工具）：在「调整 → 模型」里重新选",
    "The news writer (plugins.news.writer) is set to one this version does not read, or to pi (whose command line keeps tools that read this machine's files): choose again under Adjust → Models",
);

impl News {
    /// Who writes (`plugins.news.writer`).
    pub fn writer(&self) -> Writer {
        Writer::of(self.settings().get("writer"))
    }

    /// The key kept for a writer at an address, and where it was set for: the secret holds both as one value
    /// (`ORIGIN KEY`), so that a key is never read apart from the address it belongs to. With PEEK only looked at (a
    /// page's view), not noted as used. None where there is none, or what is kept names no address (a value set at
    /// the command line: it is given to no one).
    fn writer_key_kept(&self, peek: bool) -> Option<(String, String)> {
        let v = if peek {
            self.secrets.peek(KEY_NAME)
        } else {
            self.secrets.get(KEY_NAME, "news: the writer", self.now())
        }?;
        let (origin, key) = v.split_once(' ')?;
        (origin.contains("://") && !key.is_empty()).then(|| (origin.to_string(), key.to_string()))
    }

    /// Whether a key is kept for the writer as it is set: one at an address, the key set for where that address is.
    pub fn writer_key_is_set(&self) -> bool {
        match self.writer() {
            Writer::Api { url, .. } => self
                .writer_key_kept(true)
                .is_some_and(|(o, _)| o == origin_of(&url)),
            _ => false,
        }
    }

    /// Whether the writer may be given text from the web, before anything is searched: the briefing model where it is
    /// one that can do nothing on this machine (`Model::can_bare`); a writer of the plugin's own of a source that can
    /// (Claude Code, Codex, a model at an address); never one this version does not read. Why not.
    pub fn writer_ready(&self) -> Result<(), Why> {
        match self.writer() {
            Writer::Deck if self.model.can_bare("report") => Ok(()),
            Writer::Deck => {
                let (zh, en) = sturnus_deck::models::NOT_BARE;
                Err(why(
                    format!("{zh}；也可以在「调整 → 模型」里给资讯另选一个写的模型"),
                    format!("{en}; or choose a writer of the news' own under Adjust → Models"),
                ))
            }
            Writer::Unread(_) => Err(why(UNREAD.0, UNREAD.1)),
            Writer::Claude { .. } | Writer::Codex { .. } | Writer::Api { .. } => Ok(()),
        }
    }

    /// How a prompt that holds text from the web is asked: with no tools (`Ask::bare`), TIMEOUT seconds, of the
    /// plugin's own writer where one is set (its model; for one at an address the plugin's own key, '' where none is
    /// kept for where that address is, so that the deck's key for the role is never sent there, nor a key set for
    /// another address: one the settings' file was turned to by hand, or another action set a moment ago).
    pub fn bare_ask(&self, timeout: f64) -> Ask {
        let w = self.writer();
        let key = match &w {
            // (looked at first: a key that is not this address's is not noted as used, since it is not)
            Writer::Api { url, .. } => Some(
                self.writer_key_kept(true)
                    .filter(|(o, _)| *o == origin_of(url))
                    .and_then(|_| self.writer_key_kept(false))
                    .filter(|(o, _)| *o == origin_of(url))
                    .map(|(_, k)| k)
                    .unwrap_or_default(),
            ),
            _ => None,
        };
        Ask {
            m: w.m(),
            key,
            timeout: Some(timeout),
            bare: true,
            ..Ask::default()
        }
    }

    /// The writer set from what the page sent (BODY: `source`, '' or `deck` for the briefing model, `claude`, `codex`
    /// or `api`; `model`; `url` for `api`), judged whole first. A key kept for a writer at an address is dropped
    /// unless the new writer is at an address in the same place (scheme, host and port). The writer as kept, or why
    /// not.
    pub fn writer_set(&self, body: &Map<String, Value>) -> anyhow::Result<Result<Writer, Why>> {
        let text = |k: &str| {
            body.get(k)
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string()
        };
        let (source, model) = (text("source"), text("model"));
        let new = match source.as_str() {
            "" | "deck" => Writer::Deck,
            "claude" if claude_word(&model) => Writer::Claude { model },
            "claude" => {
                return Ok(Err(why(
                    "这不像 Claude Code 的模型：opus、sonnet 这类，或 claude- 开头的一个版本",
                    "That is no model of Claude Code's: one such as opus or sonnet, or a version that begins with claude-",
                )));
            }
            "codex" if model.is_empty() || a_model_name(&model) => Writer::Codex { model },
            "codex" => return Ok(Err(model_name_why())),
            "api" => {
                let Some(url) = writer_url(&text("url")) else {
                    return Ok(Err(why(
                        format!(
                            "地址是 https://…（这台机器上的也可以是 http://127.0.0.1、localhost 或 [::1]），不带 ? 和 #，不带用户名密码，最多 {URL_MOST} 个字"
                        ),
                        format!(
                            "The address is https://… (or http:// on this machine: 127.0.0.1, localhost, [::1]), with no ? or #, no name and password, {URL_MOST} characters at most"
                        ),
                    )));
                };
                if model.is_empty() {
                    return Ok(Err(why(
                        "一个 API 地址的模型要写上模型的名字",
                        "A model at an address needs the model's name",
                    )));
                }
                if !a_model_name(&model) {
                    return Ok(Err(model_name_why()));
                }
                Writer::Api { url, model }
            }
            _ => {
                return Ok(Err(why(
                    "谁来写：简报模型、Claude Code、Codex，或者一个 API 地址的模型",
                    "Who writes: the briefing model, Claude Code, Codex, or a model at an address",
                )));
            }
        };
        // (a key is kept for where one address is: a writer anywhere else drops it)
        let keeps = match &new {
            Writer::Api { url, .. } => self
                .writer_key_kept(true)
                .is_some_and(|(o, _)| o == origin_of(url)),
            _ => false,
        };
        if !keeps
            && self.secrets.has(KEY_NAME)
            && let Err(e) = Secrets::drop(&self.secrets, KEY_NAME)
        {
            return Ok(Err(why(e.clone(), e)));
        }
        self.setting_put("writer", new.kept())?;
        Ok(Ok(new))
    }

    /// Whether the writer is one at an address in the place URL is in (scheme, host and port): what a key typed for
    /// URL asks before it is kept, since another window may have set the writer elsewhere meanwhile.
    pub fn writer_is_at(&self, url: &str) -> bool {
        matches!(self.writer(), Writer::Api { url: at, .. } if origin_of(&at) == origin_of(url.trim()))
    }

    /// The key of the writer at an address kept (VALUE, judged as every secret is, then kept with where the address
    /// is: `writer_key_kept`), or taken away (None). Kept only while the writer is one at an address. Why not, never
    /// with the key in it.
    pub fn writer_key_set(&self, value: Option<&str>) -> Result<(), Why> {
        let r = match value {
            Some(v) => {
                let Writer::Api { url, .. } = self.writer() else {
                    return Err(why(
                        "密钥只给一个 API 地址的模型用：先选它、存好地址",
                        "The key is for a model at an address: choose one and save its address first",
                    ));
                };
                sturnus_publish::secrets::judged(KEY_NAME, v).and_then(|v| {
                    self.secrets
                        .set(KEY_NAME, &format!("{} {v}", origin_of(&url)), self.now())
                })
            }
            None => Secrets::drop(&self.secrets, KEY_NAME).map(|_| ()),
        };
        r.map_err(|w: String| (w.clone(), w))
    }

    /// The model Codex's own search runs on kept (MODEL; '' goes back to Codex's own default). Why not.
    pub fn codex_model_set(&self, model: &str) -> anyhow::Result<Result<(), Why>> {
        let model = model.trim();
        if !model.is_empty() && !a_model_name(model) {
            return Ok(Err(model_name_why()));
        }
        self.setting_put("codex_model", (!model.is_empty()).then(|| json!(model)))?;
        Ok(Ok(()))
    }

    /// The models as the settings give them to the page: who writes (never the key: whether one is kept), the label of
    /// the briefing model, whether Codex is on this machine, the model Codex's own search runs on, the address the
    /// button 「OpenRouter」 fills. A reader not signed in (SIGNED false) is told only whose the writer is, and no
    /// model's name: the page shows such a reader none of it.
    pub fn models_view(&self, signed: bool) -> Map<String, Value> {
        let w = self.writer();
        let mut writer = match (signed, w.kept()) {
            (true, Some(Value::Object(o))) => o,
            _ => Map::new(),
        };
        writer.insert("source".into(), json!(w.source()));
        if matches!(w, Writer::Unread(_)) {
            writer.insert("unread".into(), json!(true));
        }
        let mut out = Map::new();
        out.insert("writer".into(), Value::Object(writer));
        out.insert("writer_key_set".into(), json!(self.writer_key_is_set()));
        // (which models: to a browser signed in)
        let briefing = if signed {
            sturnus_deck::config::model_label(&self.cfg.all(), "report")
        } else {
            String::new()
        };
        out.insert("briefing".into(), json!(briefing));
        out.insert("codex".into(), json!((self.codex)()));
        let codex_model = if signed {
            self.codex_model()
        } else {
            String::new()
        };
        out.insert("codex_model".into(), json!(codex_model));
        out.insert("openrouter".into(), json!(OPENROUTER));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_writer_s_address_is_https_or_this_machine_s() {
        for ok in [
            "https://openrouter.ai/api/v1",
            "https://models.example:8443/v1/",
            "http://127.0.0.1:11434/v1",
            "http://localhost:8080",
            "http://[::1]:9000/v1",
            "https://MODELS.example/v1",
        ] {
            assert_eq!(writer_url(ok).as_deref(), Some(ok), "{ok}");
        }
        for bad in [
            "http://models.example/v1",
            "http://192.168.1.5/v1",
            "https://models.example/v1?key=x",
            "https://models.example/v1#x",
            "https://user:pass@models.example/v1",
            "https://models.example/v 1",
            "https://models.example/v\n1",
            "ftp://models.example/v1",
            "https://models.example:0/v1",
            "https://models.example:99999/v1",
            "https://models.example:/v1",
            "https://[2001:db8::1]/v1",
            "https://bad_host.example/v1",
            "https://.models.example/v1",
            "https://modèles.example/v1",
            "https:///v1",
        ] {
            assert_eq!(writer_url(bad), None, "{bad}");
        }
        assert_eq!(
            writer_url(&format!("https://m.example/{}", "a".repeat(290))),
            None
        );
        assert_eq!(
            origin_of("https://Models.example:8443/v1"),
            "https://models.example:8443"
        );
        assert_eq!(
            origin_of("https://models.example"),
            "https://models.example"
        );
        assert_eq!(origin_of("http://[::1]:9000/v1"), "http://[::1]:9000");
    }

    #[test]
    fn a_writer_is_read_with_the_bounds_it_is_set_with() {
        assert_eq!(Writer::of(None), Writer::Deck);
        assert_eq!(Writer::of(Some(&json!({}))), Writer::Deck);
        assert_eq!(Writer::of(Some(&json!({"source": "deck"}))), Writer::Deck);
        assert_eq!(
            Writer::of(Some(&json!({"source": "claude", "model": "opus"}))),
            Writer::Claude {
                model: "opus".into()
            }
        );
        assert_eq!(
            Writer::of(Some(&json!({"source": "codex", "model": ""}))),
            Writer::Codex {
                model: String::new()
            }
        );
        for unread in [
            json!({"source": "pi"}),
            json!({"source": "claude", "model": "big"}),
            json!({"source": "codex", "model": "a b"}),
            json!({"source": "api", "url": "http://models.example/v1", "model": "m"}),
            json!({"source": "api", "url": "https://models.example/v1"}),
            json!("claude"),
        ] {
            assert!(
                matches!(Writer::of(Some(&unread)), Writer::Unread(_)),
                "{unread}"
            );
        }
        let api = Writer::of(Some(
            &json!({"source": "api", "url": "https://models.example/v1", "model": "vendor/m-1", "key_of": "assist"}),
        ));
        assert_eq!(
            api.m().unwrap(),
            json!({"source": "api", "url": "https://models.example/v1", "model": "vendor/m-1"})
                .as_object()
                .unwrap()
                .clone()
        );
    }
}
