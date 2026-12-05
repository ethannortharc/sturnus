//! A team's sessions: started, told, looked at and ended through the deck; and what the person does with a team.
//! (`team_start` 3856, `team_say` 3864, `team_standing` 3868, `team_stop` 3883, `team_act` 3889: "a team on a matter:
//! its agents are sessions of the deck's own, started, told and ended as any other is")

use serde_json::{Value, json};
use sturnus_base::{py, tx};
use sturnus_matters::clip;
use sturnus_teams::{CHECK_MAX, GOAL_MAX};

use super::{Desk, data, dict, lock, said, word};
use crate::api::{Done, Obj};

impl Desk {
    /// A session for a step of a team's job, in the folder given: its id, or None.
    pub fn team_start(
        &self,
        kind: &str,
        cwd: &str,
        prompt: &str,
        title: &str,
    ) -> anyhow::Result<Option<String>> {
        let b = dict(&[
            ("kind", json!(kind)),
            ("cwd", json!(cwd)),
            ("prompt", json!(prompt)),
            ("title", json!(title)),
        ]);
        let (ok, r) = self.kept.new_session(&b)?;
        let kid = match (ok, &r) {
            (true, crate::web::Reply::Data(r)) => py::at(r, "kept").clone(),
            _ => Value::Null,
        };
        if !py::truthy(&kid) {
            return Ok(None);
        }
        let kid = py::py_str(&kid);
        lock(&self.team_began).insert(kid.clone(), self.now());
        Ok(Some(kid))
    }

    pub fn team_say(&self, kid: &str, text: &str) -> anyhow::Result<bool> {
        let live = self
            .matters_live()
            .get(kid)
            .map(|l| py::get(l, "live").clone())
            .unwrap_or(Value::Null);
        if !py::truthy(&live) {
            return Ok(false);
        }
        let b = dict(&[("id", live), ("text", json!(text))]);
        Ok(self.sessions.say(&b)?.0)
    }

    /// How a team's session stands, and when its last turn ended: ('working' | 'prompt' | 'idle' | 'stopped' |
    /// 'gone', time). One just started and not yet seen in its terminal is at work (for two minutes: then it never
    /// came up); a turn has ended when the agent said so (its own end-of-turn), not when it was merely seen at rest.
    pub fn team_standing(&self, kid: &str) -> anyhow::Result<(String, f64)> {
        if !self.kept.kept().contains_key(kid) {
            return Ok(("gone".into(), 0.0));
        }
        let l = self
            .matters_live()
            .get(kid)
            .filter(|l| py::truthy(l))
            .cloned()
            .unwrap_or_else(|| json!({}));
        let live = py::truthy(py::get(&l, "live"));
        if live {
            lock(&self.team_seen).insert(kid.to_string());
        } else if !lock(&self.team_seen).contains(kid) {
            let began = lock(&self.team_began).get(kid).copied().unwrap_or(0.0);
            if self.now() - began < 120.0 {
                return Ok(("working".into(), 0.0));
            }
        }
        // (with no window of its own it is stopped, whatever else is known of it: a reply nobody read does not make
        // it rest)
        let st = if live {
            py::text(&py::or(py::get(&l, "st"), "stopped"))
        } else {
            "stopped".into()
        };
        let st = if st == "unseen" { "idle".into() } else { st };
        Ok((st, py::num0(&py::or(py::get(&l, "replied"), 0))))
    }

    pub fn team_stop(&self, kid: &str) -> anyhow::Result<()> {
        let k = self.kept.kept_of(kid).unwrap_or_default();
        let live = py::at(&k, "live");
        let s = if py::truthy(live) {
            self.sessions.find(&py::py_str(live))
        } else {
            None
        };
        if let Some(s) = s {
            self.kept.stop(&s, Some(kid), "stopped")?;
        }
        Ok(())
    }

    /// What the person does with a team: put one on a matter (a goal, a head count, an agent, the check every merge
    /// must pass), stop it, bring its branch into the main branch, tidy it away.
    pub fn team_act(&self, b: &Obj) -> anyhow::Result<Done> {
        let (what, t) = (py::at(b, "do"), &self.teams);
        if what == "team" {
            let m = &self.matters;
            let rows = m.rows()?;
            let row = rows.get(&m.real(&rows, &word(b, "id"))).cloned();
            let repo = row.as_ref().filter(|r| {
                py::truthy(r)
                    && py::get(r, "kind") == "repo"
                    && py::isdir(&py::text(py::get(r, "key")))
            });
            let Some(row) = repo else {
                return Ok(said(
                    false,
                    tx(
                        "这件事没有仓库，派不了队",
                        "This matter has no repository: a team cannot be put on it",
                    ),
                ));
            };
            // (Claude Code for now: the one agent of which the deck knows for certain both when a turn of its own has
            // ended and which window is its own to end; a Codex thread is matched to a window by folder and time)
            let (jid, why) = t.new(
                &py::text(py::get(row, "key")),
                py::at(b, "goal"),
                py::at(b, "n"),
                "claude",
                py::at(b, "check"),
                &py::text(py::get(row, "id")),
                "build",
                Some(self.now()),
            )?;
            let Some(jid) = jid.filter(|j| !j.is_empty()) else {
                let (goal_max, check_max) =
                    (py::commas(GOAL_MAX as i64), py::commas(CHECK_MAX as i64));
                let known = match why.as_str() {
                    "goal" => Some(tx("先写清楚要做成什么", "Say what is to be done first").to_string()),
                    "check" => Some(
                        tx(
                            "要给一条检查命令：每次合并前都在合并后的代码上跑它",
                            "A check command is needed: it is run on the merged tree before each merge",
                        )
                        .to_string(),
                    ),
                    "n" => Some(tx("人数是 1 到 8", "The head count is 1 to 8").to_string()),
                    "busy" => Some(
                        tx(
                            "这个仓库已经有一队在做了，先等它完或停掉它",
                            "A team is at work on this repository already: wait for it, or stop it",
                        )
                        .to_string(),
                    ),
                    "repo" => Some(
                        tx("这个仓库还没有提交", "This repository has no commit yet").to_string(),
                    ),
                    "detached" => Some(
                        tx(
                            "主工作区没有检出任何分支（游离的 HEAD）：先检出一个分支",
                            "The main checkout is on no branch (a detached HEAD): check a branch out first",
                        )
                        .to_string(),
                    ),
                    "goal_long" => Some(
                        tx(
                            &format!("目标太长了（最多 {goal_max} 字）"),
                            &format!("The goal is too long ({goal_max} characters at most)"),
                        )
                        .to_string(),
                    ),
                    "check_long" => Some(
                        tx(
                            &format!("检查命令太长了（最多 {check_max} 字）：放进一个脚本里"),
                            &format!(
                                "The check is too long ({check_max} characters at most): put it in a script"
                            ),
                        )
                        .to_string(),
                    ),
                    "branch" => Some(
                        tx(
                            "队伍的分支或文件夹已经被占了，再试一次",
                            "The team’s branch or folder is taken: try again",
                        )
                        .to_string(),
                    ),
                    "submodules" => Some(
                        tx(
                            "这个仓库有子模块：队伍的检查看不到子模块里的内容，现在还不支持",
                            "This repository has submodules: a team’s check would not see what is in them. Not supported yet",
                        )
                        .to_string(),
                    ),
                    _ => None,
                };
                let words = known.unwrap_or_else(|| {
                    tx(
                        &format!("没派成：{why}"),
                        &format!("The team could not be made: {why}"),
                    )
                    .to_string()
                });
                return Ok(said(false, words));
            };
            return Ok(data(true, json!({"team": jid})));
        }
        let jid = word(b, "team");
        if what == "team_stop" {
            return Ok(if t.stop(&jid)? {
                said(true, "")
            } else {
                said(false, tx("它已经不在跑了", "It is not running any more"))
            });
        }
        if what == "team_merge" {
            let (ok, why) = t.merge(&jid)?;
            if ok {
                return Ok(said(true, ""));
            }
            let words = match why.as_str() {
                "state" => tx(
                    "做完、还没合过的队才能合",
                    "Only a team that is done and not yet brought in can be",
                ),
                "branch" => tx(
                    "主工作区现在不在这一队出发的那个分支上：先切回去",
                    "The main checkout is not on the branch this team began from: switch back to it first",
                ),
                "dirty" => tx(
                    "主工作区里有没提交的改动，先处理掉",
                    "The main checkout has uncommitted changes: deal with them first",
                ),
                "moved" => tx(
                    "主分支在这期间往前走了：这里不替你做合并，在仓库里自己合",
                    "The main branch has moved meanwhile: no merge is made for you here; merge it in the repository",
                ),
                other => other,
            };
            return Ok(said(false, words));
        }
        if what == "team_clear" {
            return Ok(if t.clear(&jid)? {
                said(true, "")
            } else {
                said(
                    false,
                    tx(
                        "还在跑的队清不了",
                        "A team still at work cannot be tidied away",
                    ),
                )
            });
        }
        Ok(said(false, tx("未知操作", "Unknown action")))
    }

    /// One team's job as `/api/team?id=` shows it: its pieces, its log, and what each of its sessions is at, in its
    /// own last words; None for no such job.
    pub fn team_view(&self, jid: &str) -> anyhow::Result<Option<Value>> {
        let Some(j) = self.teams.job(jid)?.filter(|j| !j.is_empty()) else {
            return Ok(None);
        };
        let live = self.matters_live();
        let mut out: Obj = j.into_iter().filter(|(k, _)| k != "check_").collect();
        let mut sessions = Obj::new();
        for (sid, what) in self.teams.sessions(jid)? {
            let l = live.get(&sid).cloned().unwrap_or_else(|| json!({}));
            let l = if py::truthy(&l) { l } else { json!({}) };
            sessions.insert(
                sid,
                Value::Object(dict(&[
                    ("for", what),
                    ("st", py::or(py::get(&l, "st"), "stopped")),
                    ("line", json!(clip(&py::text(py::get(&l, "line")), 160))),
                    ("at", py::or(py::get(&l, "at"), 0)),
                ])),
            );
        }
        out.insert("sessions".into(), Value::Object(sessions));
        Ok(Some(Value::Object(out)))
    }
}
