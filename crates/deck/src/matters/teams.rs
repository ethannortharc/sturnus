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
        self.team_start_how(kind, cwd, prompt, title, &Obj::new())
    }

    /// `team_start`, as the job's workflow says the agent of this step is started (`sturnus_teams::flows::how`).
    pub fn team_start_how(
        &self,
        kind: &str,
        cwd: &str,
        prompt: &str,
        title: &str,
        how: &Obj,
    ) -> anyhow::Result<Option<String>> {
        let mut b = dict(&[
            ("kind", json!(kind)),
            ("cwd", json!(cwd)),
            ("prompt", json!(prompt)),
            ("title", json!(title)),
        ]);
        if py::truthy(py::at(how, "by")) {
            b.insert("by_session".into(), json!(true));
        }
        let sent_at = sturnus_base::now();
        let (ok, r) = self.kept.new_session_how(&b, &how_words(kind, how))?;
        let kid = match (ok, &r) {
            (true, crate::web::Reply::Data(r)) => py::at(r, "kept").clone(),
            _ => Value::Null,
        };
        if !py::truthy(&kid) {
            return Ok(None);
        }
        let kid = py::py_str(&kid);
        // (what the job tells its agent is Sturnus's, though the agent's conversation keeps it as the person's words)
        crate::deck_said::record(
            &self.book,
            crate::deck_said::Kind::Team,
            &kid,
            prompt,
            sent_at,
        );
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
        let mut b = dict(&[("id", live), ("text", json!(text))]);
        // (what the job tells its agent is Sturnus's, though the agent's conversation keeps it as the person's words:
        // said so, and written down where it is typed in)
        if let Some(o) =
            crate::deck_said::Offer::of(crate::deck_said::Kind::Team, text, sturnus_base::now())
        {
            b.insert(crate::sessions::SAID_KEY.into(), o.to_json());
        }
        Ok(self.sessions.say(&b)?.0)
    }

    /// How a team's session stands, and when its last turn ended: ('working' | 'prompt' | 'idle' | 'paused' |
    /// 'stopped' | 'gone', time). One just started and not yet seen in its terminal is at work (for two minutes: then
    /// it never came up); a turn has ended when the agent said so (its own end-of-turn), not when it was merely seen
    /// at rest. One whose terminal runs the person's setup command before its agent is at work for as long as that
    /// runs, and has its two minutes to come up from when it was last seen running it (new with the setup command: a
    /// piece's session preparing is not lost, nor given to a second session in the same worktree). One whose turn
    /// ended on a usage limit and that goes on once it resets (its row's stop `waits`: `sessions::go_on`) is paused:
    /// its piece waits for it, and no try is used up.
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
        } else if self.kept.preparing(kid) {
            lock(&self.team_began).insert(kid.to_string(), self.now());
            return Ok(("working".into(), 0.0));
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
        // (by its turn, whether its answer was read or not: what it left running does not take back that it has ended)
        let ended = st == "unseen" || py::truthy(py::get(&l, "back"));
        let st = if ended { "idle".into() } else { st };
        let paused = st == "idle"
            && py::get(&l, "live").as_str().is_some_and(|id| {
                self.sessions.everyone().iter().any(|s| {
                    py::at(s, "id") == id && py::get(py::at(s, "stop"), "waits") == &json!(true)
                })
            });
        let st = if paused { "paused".into() } else { st };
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
        if !self.kept.stop_kept(kid, s.as_ref(), "stopped")?
            && self.sessions.launched_kept(kid)
            && !sturnus_base::paths::dry()
        {
            // (its terminal is only being opened: ended as soon as it is seen to run. The team is over either way)
            self.session_stop_soon(kid);
        }
        Ok(())
    }

    /// The workflows a team on the matter ROW can be given (`flows::card`), the project's own among them.
    pub fn team_workflows(&self, row: &Value) -> Vec<Value> {
        let repo = if py::get(row, "kind") == "repo" {
            py::text(py::get(row, "key"))
        } else {
            String::new()
        };
        self.teams.workflows_at(&repo)
    }

    /// Every workflow of every layer, for the page of them (情报 → 「工作流」, `GET /api/flows`): what the program ships,
    /// the person's own, and each repository matter's own by its title (one merged into another is left out: a team
    /// on it is put on that one) (`flows::Files::every`). Read only, and bounded.
    pub fn flows_all(&self) -> anyhow::Result<Value> {
        let rows = self.matters.rows()?;
        let mut projects: Vec<(String, String, String)> = rows
            .iter()
            .filter(|(_, r)| py::get(r, "kind") == "repo" && !py::truthy(py::get(r, "into_")))
            .map(|(mid, r)| {
                let key = py::text(py::get(r, "key"));
                let title = if py::truthy(py::get(r, "title")) {
                    py::text(py::get(r, "title"))
                } else {
                    py::basename(&key)
                };
                (mid.clone(), title, key)
            })
            .filter(|(_, _, key)| key.starts_with('/'))
            .collect();
        projects.sort_by(|a, b| (a.1.to_lowercase(), &a.0).cmp(&(b.1.to_lowercase(), &b.0)));
        Ok(self.teams.files().every(&projects))
    }

    /// What the person does with a team: put one on a matter (a goal, a head count, an agent, the check every merge
    /// must pass, the workflow it follows and what that asks for), stop it, bring its branch into the main branch,
    /// tidy it away; and (new in 0.49) drop the team a session drafted for them. One put on from the form filled in
    /// with a session's draft (`draft`) uses that draft up: it is the person's team, and its job says who drafted it.
    pub fn team_act(&self, b: &Obj) -> anyhow::Result<Done> {
        let (what, t) = (py::at(b, "do"), &self.teams);
        if what == "team" {
            return Ok(match self.team_make(b, "")? {
                Ok(jid) => {
                    let draft = word(b, "draft");
                    if !draft.is_empty() {
                        let mid = t
                            .job(&jid)?
                            .map(|j| py::text(py::at(&j, "matter")))
                            .unwrap_or_default();
                        let d = t
                            .draft(&draft)?
                            .filter(|d| py::text(py::at(d, "matter")) == mid);
                        if let Some(d) = d
                            && t.draft_set(&draft, "started", &jid, self.now())?
                        {
                            // (what sessions may use from now on: the workflow of a draft that said it was new or
                            // changed, started as the draft has it, to the letter. The form's sum was found to be
                            // what the job keeps when it was made, and the draft's what was drafted)
                            let dw = |k: &str| py::text(py::at(&d, k));
                            let sum = dw("sum");
                            if dw("why").split(' ').any(|w| w == "unseen")
                                && dw("workflow") == word(b, "workflow")
                                && dw("from") == word(b, "from")
                                && !sum.is_empty()
                                && sum == word(b, "sum")
                            {
                                t.seen_put(&sum, self.now())?;
                            }
                        }
                    }
                    data(true, json!({"team": jid}))
                }
                Err(words) => said(false, words),
            });
        }
        if what == "team_draft_drop" {
            return Ok(
                if t.draft_set(&word(b, "draft"), "dropped", "", self.now())? {
                    said(true, "")
                } else {
                    said(
                        false,
                        tx("这份草稿已经不在等了", "This draft is not waiting any more"),
                    )
                },
            );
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

    /// A team put on the matter `id` of B (a goal, a head count, the check, the workflow, its layer and sum, what it
    /// asks for), started by the session BY ('' for the person): its job's id, or why not in words (the page's
    /// language; `team_cli` asks in English). The person's form and a session's `amail team start` both come here.
    pub(crate) fn team_make(&self, b: &Obj, by: &str) -> anyhow::Result<Result<String, String>> {
        let (m, t) = (&self.matters, &self.teams);
        let rows = m.rows()?;
        let row = rows.get(&m.real(&rows, &word(b, "id"))).cloned();
        let repo = row.as_ref().filter(|r| {
            py::truthy(r) && py::get(r, "kind") == "repo" && py::isdir(&py::text(py::get(r, "key")))
        });
        let Some(row) = repo else {
            return Ok(Err(tx(
                "这件事没有仓库，派不了队",
                "This matter has no repository: a team cannot be put on it",
            )
            .to_string()));
        };
        // (Claude Code for now: the one agent of which the deck knows for certain both when a turn of its own has
        // ended and which window is its own to end; a Codex thread is matched to a window by folder and time)
        // (the workflow by its name, "build" when none is named; what it asks for, as text by name. The layer
        // its file is in and the sum of what was shown, when the asker says them: the form does, which shows
        // both. With no layer said, a project's own file is not looked at: it is used when it is picked as the
        // project's, never because it has the name of another.)
        let workflow = Some(word(b, "workflow"))
            .filter(|w| !w.is_empty())
            .unwrap_or_else(|| "build".into());
        let (from, sum) = (word(b, "from"), word(b, "sum"));
        let inputs = py::at(b, "inputs").as_object().cloned().unwrap_or_default();
        let (jid, why) = t.make_by(
            &py::text(py::get(row, "key")),
            py::at(b, "goal"),
            py::at(b, "n"),
            "claude",
            py::at(b, "check"),
            &py::text(py::get(row, "id")),
            &workflow,
            &from,
            &sum,
            &inputs,
            by,
            Some(self.now()),
        )?;
        Ok(match jid.filter(|j| !j.is_empty()) {
            Some(jid) => Ok(jid),
            None => Err(self.team_why(&why, &workflow)),
        })
    }

    /// Why a team on the workflow WORKFLOW was not made (`Teams::make`'s word WHY), in words.
    pub(crate) fn team_why(&self, why: &str, workflow: &str) -> String {
        let (goal_max, check_max) = (py::commas(GOAL_MAX as i64), py::commas(CHECK_MAX as i64));
        let known = match why {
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
                    "workflow" => Some(
                        tx(
                            &format!("没有「{workflow}」这个流程，或者它的文件读不了"),
                            &format!("There is no workflow “{workflow}”, or its file cannot be read"),
                        )
                        .to_string(),
                    ),
                    "workflow_changed" => Some(
                        tx(
                            &format!("流程「{workflow}」的文件刚被改过，和你看到的不一样了。这里已经重新读过，看一眼再派"),
                            &format!("The file of the workflow “{workflow}” was changed just now and is not what you saw. It has been read again here: look at it, then start"),
                        )
                        .to_string(),
                    ),
                    "n_max" => Some(
                        tx(
                            "这个流程用不了这么多 agent，把人数调小",
                            "This workflow does not take that many agents: lower the head count",
                        )
                        .to_string(),
                    ),
                    _ => None,
                };
        // (what the workflow's own file gets wrong, or an input it asks for: said with its name)
        let known = known.or_else(|| {
            if let Some(fault) = why.strip_prefix("workflow_bad: ") {
                Some(
                    tx(
                        &format!("流程「{workflow}」的文件有问题：{fault}"),
                        &format!("The file of the workflow “{workflow}” is not right: {fault}"),
                    )
                    .to_string(),
                )
            } else if let Some(name) = why.strip_prefix("input:") {
                Some(
                    tx(
                        &format!("这个流程还要填「{name}」"),
                        &format!("This workflow needs “{name}” filled in"),
                    )
                    .to_string(),
                )
            } else {
                why.strip_prefix("input_long:").map(|name| {
                    let most = py::commas(sturnus_teams::flows::INPUT_MAX as i64);
                    tx(
                        &format!("「{name}」太长了（最多 {most} 字）"),
                        &format!("“{name}” is too long ({most} characters at most)"),
                    )
                    .to_string()
                })
            }
        });
        known.unwrap_or_else(|| {
            tx(
                &format!("没派成：{why}"),
                &format!("The team could not be made: {why}"),
            )
            .to_string()
        })
    }

    /// One team's job as `/api/team?id=` shows it: its pieces, its log, and what each of its sessions is at, in its
    /// own last words; None for no such job.
    pub fn team_view(&self, jid: &str) -> anyhow::Result<Option<Value>> {
        let Some(j) = self.teams.job(jid)?.filter(|j| !j.is_empty()) else {
            return Ok(None);
        };
        let live = self.matters_live();
        // (what the job was given for its workflow's inputs, and the workflow as the job has it: with what it kept
        // of it when it was made)
        let inputs = self.teams.inputs_of(jid)?;
        let flow = self.teams.flow_of(&j)?.map(|w| {
            let from = py::text(py::at(&w, "_from"));
            sturnus_teams::flows::card(&py::text(py::at(&j, "workflow")), &from, &w)
        });
        let mut out: Obj = j.into_iter().filter(|(k, _)| k != "check_").collect();
        // (the lines a job's log keeps in both languages: the page's own, as the page's words for the others are)
        if let Some(log) = out.get_mut("log").and_then(Value::as_array_mut) {
            for x in log.iter_mut() {
                if let Some((zh, en)) = sturnus_teams::two_tongues(x) {
                    x["text"] = json!(tx(&zh, &en));
                }
            }
        }
        out.insert("inputs".into(), Value::Object(inputs));
        out.insert("flow".into(), flow.unwrap_or(Value::Null));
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
        // (a team the person started from a session's draft: who drafted it, new in 0.49)
        if let Some(d) = self.teams.drafted_for(jid)? {
            out.insert(
                "drafted".into(),
                json!({"who": py::at(&d, "who"), "at": py::at(&d, "at"), "id": py::at(&d, "id")}),
            );
        }
        Ok(Some(Value::Object(out)))
    }
}

/// The words a workflow's "how" adds to an agent's command line (Claude Code's; another agent is started as it
/// always is). Each is one option with one value, so that none can take the words after it for its own: the tools go
/// as settings (`--settings` with `permissions`), not as `--allowedTools`, which takes every word that follows.
pub fn how_words(kind: &str, how: &Obj) -> Vec<String> {
    let mut out = vec![];
    if kind != "claude" {
        return out;
    }
    // (each value is what a workflow file may say, looked at here once more: nothing that would be read as another
    // option reaches a command line, whatever was kept or read)
    let word = |k: &str| how.get(k).and_then(Value::as_str).filter(|v| !v.is_empty());
    let known = |k: &str, v: &str| match k {
        "model" => sturnus_teams::flows::a_model(v),
        "effort" => sturnus_teams::flows::EFFORTS.contains(&v),
        _ => sturnus_teams::flows::MODES.contains(&v),
    };
    for (k, flag) in [
        ("model", "--model"),
        ("effort", "--effort"),
        ("mode", "--permission-mode"),
    ] {
        if let Some(v) = word(k).filter(|v| known(k, v)) {
            out.extend([flag.to_string(), v.to_string()]);
        }
    }
    let list = |k: &str| -> Vec<Value> {
        how.get(k)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter(|t| t.is_string())
            .cloned()
            .collect()
    };
    let (allow, deny) = (list("allow"), list("deny"));
    // (the folders that are the agent's to write in beside the one it works in: a team's own folder, where a step
    // writes its result. The engine's word, never a file's.)
    let dirs: Vec<Value> = list("dirs")
        .into_iter()
        .filter(|d| {
            d.as_str()
                .is_some_and(|d| d.starts_with('/') && !d.contains('\0') && py::isdir(d))
        })
        .collect();
    if !allow.is_empty() || !deny.is_empty() || !dirs.is_empty() {
        let mut permissions = Obj::new();
        if !allow.is_empty() {
            permissions.insert("allow".into(), Value::Array(allow));
        }
        if !deny.is_empty() {
            permissions.insert("deny".into(), Value::Array(deny));
        }
        if !dirs.is_empty() {
            permissions.insert("additionalDirectories".into(), Value::Array(dirs));
        }
        out.extend([
            "--settings".to_string(),
            json!({"permissions": permissions}).to_string(),
        ]);
    }
    out
}
