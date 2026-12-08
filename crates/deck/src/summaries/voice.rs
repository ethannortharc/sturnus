//! Voice input: a recording to text, by the service the person chose. (`sturnus`: `STT`, `STT_MODEL` 1499,
//! `voice_cfg` 1503, `voice_key` 1509, `voice_label` 1513, `http_json` 1517, `multipart` 1933, `uuid4hex` 1941,
//! `SPEECH` 1945, `VOICE_BASE`, `NOT_THERE` 1952, `voice_bases` 1956, `voice_ask` 1962, `voice_models` 1981,
//! `transcribe` 1987, `silence` 2041.)
//!
//! What is asked of a service at an address goes through `Fetch`, which the part is made with: a test gives one of
//! its own, and no call leaves the machine.

use std::sync::{LazyLock, Mutex};

use regex::Regex;
use serde_json::{Value, json};
use sturnus_base::{py, tx};

use super::{World, lock};
use crate::api::Obj;
use crate::config::secret_at;

/// The services, by their key: what the page calls each.
pub const STT: [(&str, &str); 4] = [
    ("soniox", "Soniox"),
    ("elevenlabs", "ElevenLabs"),
    ("assemblyai", "AssemblyAI"),
    ("openai", "OpenAI 兼容接口"),
];

/// Each service's usual model.
pub const STT_MODEL: [(&str, &str); 4] = [
    ("soniox", "stt-async-v3"),
    ("elevenlabs", "scribe_v1"),
    ("assemblyai", "universal"),
    ("openai", "gpt-4o-mini-transcribe"),
];

fn name_of(p: &str) -> Option<&'static str> {
    STT.iter().find(|(k, _)| *k == p).map(|(_, n)| *n)
}

pub fn stt_model(p: &str) -> Option<&'static str> {
    STT_MODEL.iter().find(|(k, _)| *k == p).map(|(_, m)| *m)
}

/// `p in STT`
pub fn is_service(p: &Value) -> bool {
    p.as_str().is_some_and(|p| name_of(p).is_some())
}

/// (a model id that turns speech into text)
static SPEECH: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)asr|whisper|transcri|parakeet|sensevoice|paraformer|stt").unwrap()
});

/// Voice input's settings, the usual ones under the person's.
pub fn voice_cfg(cfg: &Value) -> Obj {
    let mut v = json!({"on": false, "provider": "openai", "model": "", "url": "", "lang": ""});
    if let (Some(v), Value::Object(mine)) = (v.as_object_mut(), py::get(cfg, "voice")) {
        v.extend(mine.clone());
    }
    match v {
        Value::Object(v) => v,
        _ => unreachable!(),
    }
}

/// `{STT[provider]} · {model or STT_MODEL[provider]}` (a service not known by its key is named by it).
pub fn voice_label(v: &Obj) -> String {
    let p = py::py_str(v.get("provider").unwrap_or(&Value::Null));
    let model = match v.get("model").filter(|m| py::truthy(m)) {
        Some(m) => py::py_str(m),
        None => stt_model(&p).unwrap_or("").to_string(),
    };
    format!("{} · {model}", name_of(&p).unwrap_or(&p))
}

/// A recording and its fields as a form (`multipart/form-data`): the body, and its type with the boundary.
pub fn multipart(
    fields: &[(&str, &str)],
    audio: &[u8],
    ctype: &str,
    boundary: &str,
) -> (Vec<u8>, String) {
    let b = boundary;
    let ext = if ctype.contains("mp4") {
        "mp4"
    } else if ctype.contains("ogg") {
        "ogg"
    } else if ctype.contains("wav") {
        "wav"
    } else {
        "webm"
    };
    let mut out = Vec::new();
    for (k, v) in fields {
        out.extend(
            format!("--{b}\r\nContent-Disposition: form-data; name=\"{k}\"\r\n\r\n{v}\r\n")
                .as_bytes(),
        );
    }
    out.extend(
        format!(
            "--{b}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"voice.{ext}\"\r\nContent-Type: {ctype}\r\n\r\n"
        )
        .as_bytes(),
    );
    out.extend(audio);
    out.extend(format!("\r\n--{b}--\r\n").as_bytes());
    (out, format!("multipart/form-data; boundary={b}"))
}

/// A second of silence (16 kHz WAV): what the test sends.
pub fn silence() -> Vec<u8> {
    let n: u32 = 16000 * 2;
    let mut out = b"RIFF".to_vec();
    out.extend((36 + n).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend(16000u32.to_le_bytes());
    out.extend(32000u32.to_le_bytes());
    out.extend(2u16.to_le_bytes());
    out.extend(16u16.to_le_bytes());
    out.extend(b"data");
    out.extend(n.to_le_bytes());
    out.extend(vec![0u8; n as usize]);
    out
}

// ---------- a service asked at an address ----------

// (the asking itself is the deck's one way of it: `crate::fetch`)
pub use crate::fetch::{Call, Fetch, Fetched, fetch};

/// What voice input stands on: the calls to a service, the pauses while it works, the address an
/// OpenAI-compatible service answered at (`VOICE_BASE`), the keys.
pub struct Voice {
    world: World,
    /// An OpenAI-compatible service is given by an address, and people type it two ways: the API's own
    /// ("https://api.openai.com/v1") or just the server's ("http://localhost:8000", as omlx shows it). The API is asked
    /// at the address as typed first; when nothing is there (a plain 404, not one about the model) and the address
    /// names no version, it is asked under /v1. What answered is remembered, so the next call goes straight there.
    base: Mutex<Obj>,
}

static VERSIONED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"/v\d+\z").unwrap());

/// `NOT_THERE.match(str(e))`: `40[45]: (?!.*model)` (re.I, re.S): a plain 404 or 405, not one that speaks of a model.
fn not_there(e: &str) -> bool {
    let rest = e.strip_prefix("404: ").or_else(|| e.strip_prefix("405: "));
    rest.is_some_and(|r| !r.to_lowercase().contains("model"))
}

impl Voice {
    pub fn new(world: World) -> Voice {
        Voice {
            world,
            base: Mutex::new(Obj::new()),
        }
    }

    /// The key kept for a service; one from before kept under "voice" is its service's.
    pub fn voice_key(&self, p: &str) -> String {
        let own = secret_at(&self.world.secrets, &format!("voice:{p}"));
        if !own.is_empty() {
            return own;
        }
        let file = super::read_json(&self.world.conf);
        let was = file
            .as_ref()
            .map(|f| py::get(py::get(f, "voice"), "provider"));
        if was.and_then(Value::as_str) == Some(p) {
            secret_at(&self.world.secrets, "voice")
        } else {
            String::new()
        }
    }

    /// A service at an address asked for JSON (`http_json`), by the way of asking this part was given.
    pub fn http_json(
        &self,
        url: &str,
        data: Option<&[u8]>,
        headers: &[(String, String)],
        method: Option<&str>,
        timeout: f64,
    ) -> anyhow::Result<Value> {
        let call = Call {
            url,
            data,
            headers,
            method,
            timeout,
        };
        crate::fetch::read((self.world.fetch)(&call)?)
    }

    /// The address as typed, and the places to ask: the one that answered last first.
    pub fn voice_bases(&self, v: &Obj) -> (String, Vec<String>) {
        let url = v.get("url").filter(|u| py::truthy(u)).map(py::py_str);
        let typed = url
            .unwrap_or_else(|| "https://api.openai.com/v1".into())
            .trim_end_matches('/')
            .to_string();
        let both = if VERSIONED.is_match(&typed) {
            vec![typed.clone()]
        } else {
            vec![typed.clone(), format!("{typed}/v1")]
        };
        let last = lock(&self.base)
            .get(&typed)
            .and_then(Value::as_str)
            .map(String::from);
        let mut both = both;
        // (`sorted(both, key=lambda b: b != VOICE_BASE.get(typed))`: the one that answered first, else as they were)
        both.sort_by_key(|b| Some(b) != last.as_ref());
        (typed, both)
    }

    pub fn voice_ask(
        &self,
        v: &Obj,
        path: &str,
        data: Option<&[u8]>,
        headers: &[(String, String)],
        timeout: f64,
    ) -> anyhow::Result<Value> {
        let (typed, bases) = self.voice_bases(v);
        for (i, base) in bases.iter().enumerate() {
            match self.http_json(&format!("{base}{path}"), data, headers, None, timeout) {
                Ok(out) => {
                    lock(&self.base).insert(typed.clone(), json!(base));
                    return Ok(out);
                }
                Err(e) => {
                    let said = py::str_of(&e);
                    let runtime = sturnus_store::py::name_of(&e) == "RuntimeError";
                    if !runtime || !not_there(&said) {
                        // (it is there: it wants a key, another model, other audio; said as it said it)
                        if runtime {
                            lock(&self.base).insert(typed.clone(), json!(base));
                        }
                        return Err(e);
                    }
                    if bases.len() == 1 {
                        return Err(e);
                    }
                    if i + 1 == bases.len() {
                        lock(&self.base).shift_remove(&typed);
                        let mut by_len = bases.clone();
                        by_len.sort_by_key(|b| b.chars().count());
                        let tried = by_len
                            .iter()
                            .map(|b| format!("{b}{path}"))
                            .collect::<Vec<_>>()
                            .join(tx("、", ", "));
                        return Err(py::raise(
                            "RuntimeError",
                            tx(
                                &format!(
                                    "这个地址上没有这个接口（试过 {tried}）。地址通常是服务的地址加 /v1"
                                ),
                                &format!(
                                    "Nothing answers there (tried {tried}). The address is usually the server's with /v1 after it"
                                ),
                            ),
                        ));
                    }
                }
            }
        }
        Ok(Value::Null)
    }

    /// The speech-to-text models an OpenAI-compatible endpoint serves (all of them when none looks like one).
    pub fn voice_models(&self, v: &Obj, key: &str) -> anyhow::Result<Vec<String>> {
        let headers = bearer(key);
        let got = self.voice_ask(v, "/models", None, &headers, 10.0)?;
        let mut ids = Vec::new();
        for m in super::each(&rget(&got, "data", Value::Null)?)? {
            let id = super::get_of(&m, "id")?;
            if py::truthy(id) {
                ids.push(py::py_str(py::item(&m, "id")?));
            }
        }
        let speech: Vec<String> = ids.iter().filter(|m| SPEECH.is_match(m)).cloned().collect();
        Ok(if speech.is_empty() { ids } else { speech })
    }

    /// Speech to text by the chosen service: Soniox, ElevenLabs, AssemblyAI, or any OpenAI-compatible endpoint. (What
    /// the service gave as its text, as it gave it: the callers make it a line.)
    pub fn transcribe(
        &self,
        audio: &[u8],
        ctype: &str,
        v: &Obj,
        key: &str,
    ) -> anyhow::Result<Value> {
        let p = py::py_str(v.get("provider").unwrap_or(&Value::Null));
        let lang = py::text(v.get("lang").unwrap_or(&Value::Null));
        let model = match v.get("model").filter(|m| py::truthy(m)) {
            Some(m) => py::py_str(m),
            None => match stt_model(&p) {
                Some(m) => m.to_string(),
                None => return Err(py::raise("KeyError", py::repr_str(&p))),
            },
        };
        // (a server of one's own, such as omlx, may want none)
        if key.is_empty() && !(p == "openai" && py::truthy(v.get("url").unwrap_or(&Value::Null))) {
            return Err(py::raise(
                "RuntimeError",
                tx("还没填 API key", "No API key yet"),
            ));
        }
        let boundary = || (self.world.token)(12);
        let h = |pairs: &[(&str, &str)]| -> Vec<(String, String)> {
            pairs
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect()
        };
        // (a service that heard nothing and says `"text": null` gives an empty text, as one that says "" does. Fixed in
        // 0.45.1: the Python gave back None, and /api/stt said "'NoneType' object has no attribute 'strip'")
        let text_of =
            |r: &Value| rget(r, "text", json!("")).map(|t| if t.is_null() { json!("") } else { t });
        if p == "openai" {
            let mut fields = vec![("model", model.as_str())];
            if !lang.is_empty() {
                fields.push(("language", lang.as_str()));
            }
            let (body, ct) = multipart(&fields, audio, ctype, &boundary());
            let mut headers = bearer(key);
            headers.push(("Content-Type".into(), ct));
            let r = self.voice_ask(v, "/audio/transcriptions", Some(&body), &headers, 90.0)?;
            return text_of(&r);
        }
        if p == "elevenlabs" {
            let mut fields = vec![("model_id", model.as_str())];
            if !lang.is_empty() {
                fields.push(("language_code", lang.as_str()));
            }
            let (body, ct) = multipart(&fields, audio, ctype, &boundary());
            let r = self.http_json(
                "https://api.elevenlabs.io/v1/speech-to-text",
                Some(&body),
                &h(&[("xi-api-key", key), ("Content-Type", &ct)]),
                None,
                90.0,
            )?;
            return text_of(&r);
        }
        if p == "assemblyai" {
            let base = "https://api.assemblyai.com/v2";
            let auth = h(&[("authorization", key)]);
            let with = |k: &str, v: &str| {
                let mut x = auth.clone();
                x.push((k.into(), v.into()));
                x
            };
            let up = self.http_json(
                &format!("{base}/upload"),
                Some(audio),
                &with("Content-Type", "application/octet-stream"),
                None,
                90.0,
            )?;
            let up = py::item(&up, "upload_url")?.clone();
            let mut req = json!({"audio_url": up, "speech_model": model});
            let o = req.as_object_mut().expect("a dict");
            if lang.is_empty() {
                o.insert("language_detection".into(), json!(true));
            } else {
                o.insert("language_code".into(), json!(lang));
            }
            let t = self.http_json(
                &format!("{base}/transcript"),
                Some(py::dumps(&req, true).as_bytes()),
                &with("Content-Type", "application/json"),
                None,
                90.0,
            )?;
            let id = py::py_str(py::item(&t, "id")?);
            for _ in 0..150 {
                (self.world.sleep)(0.6);
                let r =
                    self.http_json(&format!("{base}/transcript/{id}"), None, &auth, None, 90.0)?;
                let status = rget(&r, "status", Value::Null)?;
                if status == "completed" {
                    return Ok(py::or(&rget(&r, "text", Value::Null)?, ""));
                }
                if status == "error" {
                    let e = &rget(&r, "error", Value::Null)?;
                    return Err(py::raise(
                        "RuntimeError",
                        if py::truthy(e) {
                            py::py_str(e)
                        } else {
                            tx("AssemblyAI 出错", "AssemblyAI failed").into()
                        },
                    ));
                }
            }
            return Err(py::raise(
                "RuntimeError",
                tx("AssemblyAI 太久没转完", "AssemblyAI took too long"),
            ));
        }
        if p == "soniox" {
            let base = "https://api.soniox.com/v1";
            let auth = bearer(key);
            let with = |k: &str, v: &str| {
                let mut x = auth.clone();
                x.push((k.into(), v.into()));
                x
            };
            let (body, ct) = multipart(&[], audio, ctype, &boundary());
            let f = self.http_json(
                &format!("{base}/files"),
                Some(&body),
                &with("Content-Type", &ct),
                None,
                90.0,
            )?;
            let went = (|| -> anyhow::Result<Value> {
                let hints = if lang.is_empty() {
                    json!(["zh", "en"])
                } else {
                    json!([lang])
                };
                let req = json!({"file_id": py::item(&f, "id")?, "model": model, "language_hints": hints});
                let t = self.http_json(
                    &format!("{base}/transcriptions"),
                    Some(py::dumps(&req, true).as_bytes()),
                    &with("Content-Type", "application/json"),
                    None,
                    90.0,
                )?;
                let went = (|| -> anyhow::Result<Value> {
                    let id = py::py_str(py::item(&t, "id")?);
                    for _ in 0..150 {
                        (self.world.sleep)(0.6);
                        let r = self.http_json(
                            &format!("{base}/transcriptions/{id}"),
                            None,
                            &auth,
                            None,
                            90.0,
                        )?;
                        let status = rget(&r, "status", Value::Null)?;
                        if status == "completed" {
                            let r = self.http_json(
                                &format!("{base}/transcriptions/{id}/transcript"),
                                None,
                                &auth,
                                None,
                                90.0,
                            )?;
                            return text_of(&r);
                        }
                        if status == "error" {
                            let e = &rget(&r, "error_message", Value::Null)?;
                            return Err(py::raise(
                                "RuntimeError",
                                if py::truthy(e) {
                                    py::py_str(e)
                                } else {
                                    tx("Soniox 出错", "Soniox failed").into()
                                },
                            ));
                        }
                    }
                    Err(py::raise(
                        "RuntimeError",
                        tx("Soniox 太久没转完", "Soniox took too long"),
                    ))
                })();
                if let Ok(id) = py::item(&t, "id") {
                    let _ = self.http_json(
                        &format!("{base}/transcriptions/{}", py::py_str(id)),
                        None,
                        &auth,
                        Some("DELETE"),
                        90.0,
                    );
                }
                went
            })();
            // (nothing of the person's voice stays there)
            if let Ok(id) = py::item(&f, "id") {
                let _ = self.http_json(
                    &format!("{base}/files/{}", py::py_str(id)),
                    None,
                    &auth,
                    Some("DELETE"),
                    90.0,
                );
            }
            return went;
        }
        Err(py::raise(
            "RuntimeError",
            tx("选一个语音服务", "Pick a voice service"),
        ))
    }

    /// The address an OpenAI-compatible service answered at, by the address typed (`VOICE_BASE`).
    pub fn base_of(&self, typed: &str) -> Option<String> {
        lock(&self.base)
            .get(typed)
            .and_then(Value::as_str)
            .map(String::from)
    }

    /// What is remembered of where services answered is forgotten, or set (the Python's tests clear and set
    /// `VOICE_BASE`).
    pub fn base_set(&self, typed: &str, base: Option<&str>) {
        let mut b = lock(&self.base);
        match base {
            Some(x) => {
                b.insert(typed.into(), json!(x));
            }
            None => {
                b.shift_remove(typed);
            }
        }
    }

    /// Every address remembered, by the address typed.
    pub fn base_all(&self) -> Obj {
        lock(&self.base).clone()
    }

    pub fn base_clear(&self) {
        lock(&self.base).clear();
    }
}

/// `r.get(k, default)` of what a service answered: Python's AttributeError when it is no dict.
fn rget(r: &Value, k: &str, default: Value) -> anyhow::Result<Value> {
    match r {
        Value::Object(o) => Ok(o.get(k).cloned().unwrap_or(default)),
        v => Err(py::raise(
            "AttributeError",
            format!("'{}' object has no attribute 'get'", py::py_type(v)),
        )),
    }
}

/// `{'Authorization': f'Bearer {key}'} if key else {}`
fn bearer(key: &str) -> Vec<(String, String)> {
    if key.is_empty() {
        vec![]
    } else {
        vec![("Authorization".into(), format!("Bearer {key}"))]
    }
}
