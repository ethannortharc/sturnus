//! The person uses an app's tool from its page.
//!
//! The same call a session makes with `amail app call`, with the person's column of the rules: they may use every
//! tool, and one that cannot be undone asks them once more. Where the request may go, the app's key, the limit of
//! calls under way and what is kept of a call are the same for both (`tools::call_by`). The call runs on a thread of
//! its own, one at a time for an app; the page asks how it went. What came of it is kept here alone, for the page
//! that asked: the calls kept in the record say that it was made, not what was answered.

use serde_json::{Value, json};
use sturnus_mail::answered::Asked;

use super::run::{No, no};
use super::tools::a_tool_name;
use super::{Apps, CALL_WAIT_MOST};

/// A call the person made from the app's page: under way, or what came of it.
#[derive(Clone, Debug, Default)]
pub struct Mine {
    pub n: u64,
    pub tool: String,
    pub at: f64,
    pub done: bool,
    /// 0: it ran; 1: the tool said it failed; 2: refused; 3: the app did not answer.
    pub code: i64,
    /// What the tool answered.
    pub text: String,
    /// Why there is no answer.
    pub why: Option<No>,
    /// The bytes of the answer that are not shown.
    pub cut: usize,
}

impl Apps {
    /// The person uses the tool TOOL of the app ID. SURE: they said once more that they mean it, which a tool that
    /// cannot be undone asks for. SEEN: the app as the page showed it (`agent::seen_of`): the call goes only while it
    /// is still so. The call's number, by which the page knows its answer.
    pub fn call_mine(
        &self,
        id: &str,
        tool: &str,
        args: Value,
        sure: bool,
        seen: &str,
    ) -> Result<u64, No> {
        if !super::is_id(id) {
            return Err(no("没有这个应用", "No such app"));
        }
        let app = super::store::get(&self.book, id)
            .ok()
            .flatten()
            .ok_or_else(|| no("没有这个应用", "No such app"))?;
        if !a_tool_name(tool) {
            return Err(no(
                "工具名要是 1 到 64 个字母、数字或 _ - .",
                "A tool's name is 1 to 64 letters, digits, _ - or .",
            ));
        }
        let now = self.now();
        let n = self
            .with(id, |l| {
                // (one that never ended, should that ever be, does not keep the person from the next for good)
                if l.mine
                    .as_ref()
                    .is_some_and(|m| !m.done && (now - m.at).abs() < CALL_WAIT_MOST + 60.0)
                {
                    return None;
                }
                l.mine_n += 1;
                l.mine = Some(Mine {
                    n: l.mine_n,
                    tool: tool.to_string(),
                    at: now,
                    ..Mine::default()
                });
                Some(l.mine_n)
            })
            .ok_or_else(|| {
                no(
                    "你的上一次调用还在进行",
                    "Your last call of it is still under way",
                )
            })?;
        let (me, id, tool, seen) = (
            self.clone(),
            id.to_string(),
            tool.to_string(),
            seen.to_string(),
        );
        std::thread::spawn(move || {
            let v = me.call_by(
                &Asked {
                    id: String::new(),
                    kind: "app-call".into(),
                    from: String::new(),
                    cwd: String::new(),
                    // (the app by its id: a name may pass to another app meanwhile)
                    body: json!({"app": app.name, "id": app.id, "seen": seen, "tool": tool, "args": args}),
                },
                Some(sure),
            );
            let code = v["code"].as_i64().unwrap_or(3);
            let en = v["msg"].as_str().unwrap_or("").to_string();
            let zh = v["zh"]
                .as_str()
                .filter(|z| !z.is_empty())
                .unwrap_or(&en)
                .to_string();
            me.with(&id, |l| {
                if let Some(m) = l.mine.as_mut().filter(|m| m.n == n) {
                    m.done = true;
                    m.code = code;
                    m.text = v["text"].as_str().unwrap_or("").to_string();
                    m.why = (code >= 2).then(|| no(zh, en));
                    m.cut = v["cut"].as_u64().unwrap_or(0) as usize;
                }
            });
        });
        Ok(n)
    }

    /// The person's last call of the app from its page, as the page shows it (none: null).
    pub fn mine_view(&self, id: &str) -> Value {
        self.with(id, |l| match &l.mine {
            None => Value::Null,
            Some(m) => json!({"n": m.n, "tool": m.tool, "at": m.at, "done": m.done, "code": m.code,
                              "text": m.text, "why": m.why.as_ref().map(|n| n.said()).unwrap_or_default(),
                              "cut": m.cut}),
        })
    }
}
