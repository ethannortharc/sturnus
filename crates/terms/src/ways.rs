//! The ways a session gets its terminal.

use serde_json::Value;
use sturnus_base::py::{text, truthy};
use sturnus_base::{py_slice, tx as tx2};

use crate::{Loc, NAME, PANE_TERM, Terms, cut, hex, kdl, sleep, slug, sv, tx, which};

/// One way a session gets its terminal: where it is opened, and in which group. Whatever a session then needs of its
/// terminal goes by the place start() returns, through the functions above.
pub trait Way: Send + Sync {
    fn key(&self) -> &'static str;
    fn mux(&self) -> &'static str;

    fn label(&self) -> String {
        self.key().into()
    }

    fn usable(&self) -> bool {
        which(self.mux()).is_some()
    }

    /// The group a session's terminal is opened in: the one its workspace's sessions are in (PREFER), else the
    /// workspace's own, by its name.
    fn group(&self, space: Option<&Value>, kept: Option<&Value>, prefer: Option<&str>) -> String {
        let _ = kept;
        way_group(space, prefer)
    }

    /// Open a terminal running argv (with env, a list of K=V) at cwd; returns (ok, words, place). The place may be
    /// None when it is not known yet: marked(marker) finds it once the process runs. An error where the Python raises
    /// (the layout file or the socket's folder cannot be written).
    #[allow(clippy::too_many_arguments)]
    fn start(
        &self,
        t: &Terms,
        group: &str,
        tab: &str,
        cwd: &str,
        env: &[String],
        argv: &[String],
        marker: &str,
    ) -> anyhow::Result<(bool, String, Option<Loc>)>;
}

/// `Way.group`: PREFER, else the workspace's group, else a group named after the workspace.
fn way_group(space: Option<&Value>, prefer: Option<&str>) -> String {
    if let Some(p) = prefer.filter(|p| !p.is_empty()) {
        return p.into();
    }
    let space = space.unwrap_or(&Value::Null);
    let grp = space.get("grp").unwrap_or(&Value::Null);
    if truthy(grp) {
        return text(grp);
    }
    slug(&text(space.get("name").unwrap_or(&Value::Null)), "sturnus")
}

/// `'组名只能用字母、数字和 _ . -'`.
fn bad_name() -> String {
    tx2(
        "组名只能用字母、数字和 _ . -",
        "A group name can use only letters, digits and _ . -",
    )
    .into()
}

/// A tab of its own in a Zellij session (the group): the session is made in the background when it is not there.
pub struct ZellijTab;

impl Way for ZellijTab {
    fn key(&self) -> &'static str {
        "zellij-tab"
    }

    fn mux(&self) -> &'static str {
        "zellij"
    }

    fn label(&self) -> String {
        tx2(
            "Zellij：工作区那一组里的一个标签",
            "Zellij: a tab in the workspace’s group",
        )
        .into()
    }

    fn start(
        &self,
        t: &Terms,
        group: &str,
        tab: &str,
        cwd: &str,
        env: &[String],
        argv: &[String],
        marker: &str,
    ) -> anyhow::Result<(bool, String, Option<Loc>)> {
        if !NAME.is_match(group) {
            return Ok((false, bad_name(), None));
        }
        let args = PANE_TERM
            .iter()
            .map(|s| s.to_string())
            .chain(env.iter().cloned())
            .chain(argv.iter().cloned())
            .map(|a| kdl(&a))
            .collect::<Vec<_>>()
            .join(" ");
        let (tab_k, cwd_k) = (kdl(tab), kdl(cwd));
        let layout = format!(
            r#"layout {{
    tab name={tab_k} cwd={cwd_k} {{
        pane size=1 borderless=true {{
            plugin location="zellij:tab-bar"
        }}
        pane command="env" name={tab_k} cwd={cwd_k} {{
            args {args}
        }}
        pane size=1 borderless=true {{
            plugin location="zellij:status-bar"
        }}
    }}
}}
"#
        );
        std::fs::create_dir_all(t.cache.join("layouts"))?;
        let f = t.cache.join("layouts").join(format!("{marker}.kdl"));
        std::fs::write(&f, layout)?;
        let f = f.to_string_lossy().into_owned();
        let mut made = String::new();
        if !t.zellij_sessions(None).iter().any(|s| s == group) {
            t.raise_file_limit();
            let aside = t.set_aside_saved(group);
            // (made with a terminal's environment: the panes' programs are given it, see term_env)
            let r = t.run(
                &sv(&[
                    "zellij",
                    "attach",
                    "--create-background",
                    group,
                    "options",
                    "--show-startup-tips",
                    "false",
                ]),
                10,
                Some(&t.term_env(&[])),
            );
            let mut up = false;
            for _ in 0..20 {
                if t.zellij_sessions(None).iter().any(|s| s == group) {
                    up = true;
                    break;
                }
                sleep(0.25);
            }
            if !up {
                let why = cut(r.said(), 160);
                return Ok((
                    false,
                    tx(
                        format!("建不了组 {group}：{why}"),
                        format!("Could not create group {group}: {why}"),
                    ),
                    None,
                ));
            }
            made = tx(
                format!("新建了组 {group}，"),
                format!("Created group {group}. "),
            );
            if !aside.is_empty() {
                made += &tx(
                    format!("它结束前的布局没有恢复，存在 {aside}，"),
                    format!(
                        "its layout from before it ended was not brought back (kept in {aside}). "
                    ),
                );
            }
        } else {
            let room = t.zellij_room(group, "tab");
            if let Some(room) = room.filter(|r| !r.ok) {
                let (held, need) = (room.held, room.need);
                let limit = room
                    .limit
                    .map(|l| l.to_string())
                    .unwrap_or_else(|| "None".into());
                return Ok((
                    false,
                    tx(
                        format!(
                            "没有开：{group} 的 Zellij 已经开着 {held} 个文件，上限 {limit}，再开一个标签页要约 {need} 个，超过上限它会崩掉，里面的会话全部结束。先关掉一个连着它的终端，或者调高上限（见 README）。"
                        ),
                        format!(
                            "Not opened: Zellij for {group} already has {held} files open, with a limit of {limit}; another tab needs about {need} more, and past the limit it crashes and every session in it ends. Close a terminal attached to it, or raise the limit (see the README)."
                        ),
                    ),
                    None,
                ));
            }
        }
        let r = t.zj(group, &["action", "new-tab", "--layout", &f], 10);
        if r.returncode != 0 {
            let why = cut(r.said(), 200);
            return Ok((
                false,
                tx(
                    format!("开不了新标签页：{why}"),
                    format!("Could not open a new tab: {why}"),
                ),
                None,
            ));
        }
        Ok((true, made, t.zellij_marked(group, marker)))
    }
}

/// A window of its own in a tmux session (the group, "tmux:<name>" as a place): made when it is not there.
pub struct TmuxWindow;

fn tmux_start(
    t: &Terms,
    group: &str,
    tab: &str,
    cwd: &str,
    env: &[String],
    argv: &[String],
) -> anyhow::Result<(bool, String, Option<Loc>)> {
    let group = group.strip_prefix("tmux:").unwrap_or(group);
    if !NAME.is_match(group) {
        return Ok((false, bad_name(), None));
    }
    let (ok, made, loc) = t.tmux().new(group, tab, cwd, env, argv)?;
    Ok(if ok {
        (true, made, loc)
    } else {
        (
            false,
            tx(
                format!("tmux 开不了：{made}"),
                format!("tmux could not start: {made}"),
            ),
            None,
        )
    })
}

impl Way for TmuxWindow {
    fn key(&self) -> &'static str {
        "tmux-window"
    }

    fn mux(&self) -> &'static str {
        "tmux"
    }

    fn label(&self) -> String {
        tx2(
            "tmux：工作区那一组里的一个窗口",
            "tmux: a window in the workspace’s group",
        )
        .into()
    }

    fn group(&self, space: Option<&Value>, _kept: Option<&Value>, prefer: Option<&str>) -> String {
        let p = prefer.unwrap_or("");
        let p = p.strip_prefix("tmux:").unwrap_or(p);
        if p.is_empty() {
            way_group(space, None)
        } else {
            p.into()
        }
    }

    fn start(
        &self,
        t: &Terms,
        group: &str,
        tab: &str,
        cwd: &str,
        env: &[String],
        argv: &[String],
        _marker: &str,
    ) -> anyhow::Result<(bool, String, Option<Loc>)> {
        tmux_start(t, group, tab, cwd, env, argv)
    }
}

/// A tmux session of its own for each session, named after it: `tmux attach -t st-…` is that session and nothing else.
pub struct TmuxOwn;

impl Way for TmuxOwn {
    fn key(&self) -> &'static str {
        "tmux-own"
    }

    fn mux(&self) -> &'static str {
        "tmux"
    }

    fn label(&self) -> String {
        tx2(
            "tmux：每条会话一个自己的 tmux 会话",
            "tmux: a tmux session of its own for each session",
        )
        .into()
    }

    fn group(&self, _space: Option<&Value>, kept: Option<&Value>, _prefer: Option<&str>) -> String {
        let id = kept.and_then(|k| k.get("id")).unwrap_or(&Value::Null);
        let id = if truthy(id) {
            sturnus_base::py::py_str(id)
        } else {
            hex(3)
        };
        let id = id.strip_prefix("s-").unwrap_or(&id);
        format!("st-{}", py_slice(id, 0, 8))
    }

    fn start(
        &self,
        t: &Terms,
        group: &str,
        tab: &str,
        cwd: &str,
        env: &[String],
        argv: &[String],
        _marker: &str,
    ) -> anyhow::Result<(bool, String, Option<Loc>)> {
        tmux_start(t, group, tab, cwd, env, argv)
    }
}

/// `WAYS`: the ways by their keys, in their order.
pub static WAYS: &[&dyn Way] = &[&ZellijTab, &TmuxWindow, &TmuxOwn];

/// `WAYS.get(key)`.
pub fn way_named(key: &str) -> Option<&'static dyn Way> {
    WAYS.iter().copied().find(|w| w.key() == key)
}

/// The way new terminals are opened: the one set (config "terminal"), when its multiplexer is installed; else the
/// first that is. A group named outright ("tmux:<name>") is opened as what it is.
pub fn way(cfg: &Value, group: &str) -> &'static dyn Way {
    if group.starts_with("tmux:") {
        return &TmuxWindow;
    }
    let set = text(cfg.get("terminal").unwrap_or(&Value::Null));
    if let Some(w) = way_named(&set).filter(|w| w.usable()) {
        return w;
    }
    WAYS.iter()
        .copied()
        .find(|w| w.usable())
        .unwrap_or(&ZellijTab)
}
