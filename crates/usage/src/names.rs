//! The fixed tables the plugin counts by: the views of the page (each by a name made from its address with every id
//! taken out; `web/usage.js` makes the name, `VIEWS` holds every name it can make for the page's own views, with the
//! person's words for it), the deck's actions with every `do` the page sends to them (`ACTIONS`, held whole by a test
//! that reads the page's scripts), the words of `amail` that are counted, and the kinds the bot's sentences end in (as
//! 情报 → 落实 has them). A built-in plugin's own views and actions are named by what it declares (`Builtin::views`,
//! `Builtin::dos`), and labelled on the page by the name its way in has: they are on no table here.

use sturnus_deck::builtins::Registered;

/// The page's views: (the name, Chinese, English). The desk's side first, then the sessions' side, then what opens over
/// a page.
pub const VIEWS: &[(&str, &str, &str)] = &[
    ("desk", "桌面", "Desk"),
    ("over", "总览", "Overview"),
    ("brief", "简报", "Briefings"),
    ("intel/said", "情报 · 落实", "Intel · Carried out"),
    ("intel/align", "情报 · 对齐", "Intel · Align"),
    ("intel/mem", "情报 · 记住的", "Intel · Remembered"),
    ("intel/flows", "情报 · 工作流", "Intel · Workflows"),
    ("intel/learned", "情报 · 学到的", "Intel · Learned"),
    ("intel/model", "情报 · 后台", "Intel · The back"),
    ("answer", "一句话的去向", "What became of words"),
    ("board", "所有事的看板", "The board of all matters"),
    ("matter", "项目 · 概览", "Project · overview"),
    ("matter/sessions", "项目 · 会话", "Project · sessions"),
    ("matter/board", "项目 · 任务", "Project · tasks"),
    ("matter/said", "项目 · 记录", "Project · record"),
    ("matter/talk", "项目 · 讨论", "Project · discussion"),
    ("matter/turn", "项目 · 一轮对话", "Project · a turn"),
    ("matter/part", "项目 · 一个部分", "Project · a part"),
    ("matter/commit", "项目 · 一个提交", "Project · a commit"),
    ("matter/decision", "项目 · 一个决定", "Project · a decision"),
    ("matter/team", "项目 · 派一队", "Project · a team"),
    ("matter/product", "项目 · 产品", "Project · the product"),
    ("matter/files", "项目 · 文件", "Project · files"),
    ("matter/pack", "档案 · 概览", "Package · overview"),
    ("matter/pack/arch", "档案 · 架构", "Package · architecture"),
    ("matter/pack/api", "档案 · 接口", "Package · interfaces"),
    (
        "matter/pack/run",
        "档案 · 运行与部署",
        "Package · running it",
    ),
    (
        "matter/pack/trace",
        "档案 · 需求与功能",
        "Package · needs and features",
    ),
    ("matter/pack/life", "档案 · 生命周期", "Package · life"),
    ("home", "会话 · 首页", "Sessions · home"),
    ("need", "会话 · 需要你", "Sessions · needs you"),
    ("sessions", "会话 · 全部", "Sessions · all"),
    ("plans", "定时", "By the clock"),
    ("agents", "agent 和账号", "Agents and accounts"),
    ("figures", "统计", "Figures"),
    ("rules", "agent 的规则", "Rules for agents"),
    (
        "session/chat",
        "一个会话 · 对话",
        "A session · conversation",
    ),
    (
        "session/overview",
        "一个会话 · 概览",
        "A session · overview",
    ),
    ("session/term", "一个会话 · 终端", "A session · terminal"),
    ("session/msgs", "一个会话 · 消息", "A session · messages"),
    (
        "session/sub",
        "一个会话 · 子 agent",
        "A session · sub-agent",
    ),
    ("space/projects", "工作区 · 项目", "Workspace · projects"),
    ("space/sessions", "工作区 · 会话", "Workspace · sessions"),
    ("space/dash", "工作区 · 仪表盘", "Workspace · dashboard"),
    ("space/tasks", "工作区 · 任务", "Workspace · tasks"),
    ("space/boards", "工作区 · 讨论", "Workspace · channels"),
    ("space/folders", "工作区 · 文件夹", "Workspace · folders"),
    ("space/new", "新建工作区", "New workspace"),
    ("workspaces", "所有工作区", "All workspaces"),
    (
        "ws/dash",
        "工作区 · 仪表盘（手机）",
        "Workspace · dashboard (phone)",
    ),
    (
        "ws/projects",
        "工作区 · 项目（手机）",
        "Workspace · projects (phone)",
    ),
    (
        "ws/works",
        "工作区 · 工作项（手机）",
        "Workspace · work items (phone)",
    ),
    ("project/overview", "仓库 · 概览", "Repository · overview"),
    ("project/tasks", "仓库 · 任务", "Repository · tasks"),
    ("project/board", "仓库 · 讨论", "Repository · discussion"),
    ("project/sessions", "仓库 · 会话", "Repository · sessions"),
    ("channels", "讨论", "Channels"),
    ("channel", "一个讨论区", "A channel"),
    ("term", "一组的终端", "A group's terminal"),
    ("talk", "消息", "Messages"),
    ("tasks", "任务", "Tasks"),
    ("reports", "报告", "Reports"),
    ("queue", "排队", "Queue"),
    (
        "settings/models",
        "设置 · 助手与模型",
        "Settings · assistant & models",
    ),
    (
        "settings/voice",
        "设置 · 语音输入",
        "Settings · voice input",
    ),
    ("settings/terminal", "设置 · 终端", "Settings · terminal"),
    ("settings/notify", "设置 · 通知", "Settings · notifications"),
    ("settings/look", "设置 · 显示", "Settings · display"),
    (
        "settings/addons",
        "设置 · 程序和插件",
        "Settings · program and plugins",
    ),
    ("settings/access", "设置 · 访问", "Settings · access"),
    ("settings/about", "设置 · 关于", "Settings · about"),
    ("search", "搜索", "Search"),
    ("new", "新建会话", "New session"),
    ("task", "一个任务", "A task"),
];

/// The deck's actions, each with the person's words: (the name, Chinese, English). Every action of the deck
/// (`POST /api/<what>`, `api::ACTIONS`) and every posted route (`api::POST`, by the word after `/api/`) by its bare name,
/// which is its name when it is sent with no `do` and the action `<what>/other` is labelled by; then every `do` the
/// page's own scripts send to an action, as `<what>/<do>`. Only these names are kept: a `do` not here is
/// `<what>/other`, since most actions never read `do` and would answer whatever word a caller chose. A test
/// (`tests/actions.rs`) reads the scripts and fails when a `do` they send is not here, or one here is sent by none.
pub const ACTIONS: &[(&str, &str, &str)] = &[
    ("say", "对会话说话", "Words to a session"),
    ("send", "发消息", "Mail sent"),
    ("task", "任务", "Tasks"),
    ("attribute", "改会话归属", "Session moved"),
    ("board_post", "在讨论区发帖", "Posted to a channel"),
    ("board_seen", "讨论区看过", "Channel read"),
    ("topic_new", "开一个讨论", "Discussion started"),
    ("topic_close", "结束一个讨论", "Discussion closed"),
    ("jump", "在终端里切过去", "Switched to in the terminal"),
    ("agents", "agent 用什么", "What agents use"),
    ("rules", "改各处写着的规则", "Written rules changed"),
    ("material", "项目的资料", "A project's material"),
    ("move", "给会话换模型", "Sessions' model"),
    ("wake", "叫醒会话", "Session woken"),
    ("rename", "改会话名字", "Session renamed"),
    ("dirs", "选文件夹", "Folders browsed"),
    ("assistant", "问助手", "Assistant asked"),
    ("recommend", "让助手挑交给谁", "Assistant picked who"),
    ("stop", "停下子 agent", "Sub-agent stopped"),
    ("unlock", "解锁", "Unlocked"),
    ("ask_done", "答完一个问题", "Question answered"),
    ("mail_read", "读信", "Mail read"),
    ("mail_reply", "回信", "Mail answered"),
    ("report", "会话报告", "Session report"),
    ("summarize", "重新总结", "Summarised again"),
    ("kept", "留下的会话", "Kept sessions"),
    ("matter", "事和桌面", "Matters and the desk"),
    ("space", "工作区", "Workspaces"),
    ("resume", "接着做", "Resumed"),
    ("handover", "交接", "Handed over"),
    ("recover", "找回会话", "Sessions recovered"),
    ("plan", "定时", "By the clock"),
    ("terminal", "打开终端", "Terminal opened"),
    ("new", "新建会话", "New session"),
    ("queue", "排队", "Queue"),
    ("type", "在终端里打字", "Typed in a terminal"),
    ("review", "简报", "Briefings"),
    ("models", "改模型", "Models set"),
    ("voice", "语音设置", "Voice set"),
    ("voice_test", "试语音", "Voice tried"),
    ("models_test", "试模型", "Model tried"),
    ("draft", "起草回复", "Reply drafted"),
    ("work_lang", "工作语言", "Working language"),
    ("addon", "自己装的插件", "Add-ons"),
    ("titles", "窗格标题", "Pane titles"),
    ("go_on", "额度重置后接着做", "Going on after a usage limit"),
    ("pack", "档案", "Packages"),
    ("plugin", "内置插件开关", "Built-in plugin switched"),
    ("know", "学到的", "What was learned"),
    ("stt", "语音转文字", "Speech to text"),
    (
        "agent",
        "agent 用 Sturnus 的工具",
        "Agents used Sturnus's tools",
    ),
    ("phone", "手机上的操作", "From the phone"),
    ("app", "手机应用配对", "Phone app paired"),
    ("access", "访问设置", "Access set"),
    ("file", "放文件", "File put in"),
    (
        "kept/archive",
        "归档或取回会话",
        "Session archived or brought back",
    ),
    ("kept/delete", "删除会话", "Session deleted"),
    (
        "kept/merge",
        "合并会话的 worktree",
        "Session's worktree merged",
    ),
    ("kept/pin", "置顶会话", "Session pinned"),
    ("kept/place", "改会话的项目", "Session's project set"),
    ("kept/seen", "会话看过了", "Session read"),
    ("kept/seen_all", "全部标为看过", "All marked read"),
    ("kept/space", "改会话的工作区", "Session's workspace set"),
    ("kept/stop", "停下会话", "Session stopped"),
    (
        "kept/take",
        "接进 Sturnus 的终端",
        "Taken into a terminal of Sturnus",
    ),
    ("kept/title", "改会话标题", "Session retitled"),
    ("agents/review", "设复查的规则", "Rule on reviews set"),
    ("agents/set", "设 agent 用的模型", "Agent's model set"),
    (
        "agents/starts",
        "开关「会话自己开会话」",
        "Sessions that start sessions switched",
    ),
    ("agents/subs", "设子 agent 的规则", "Rule on sub-agents set"),
    (
        "agents/trust",
        "开关「信任目录」",
        "Trusting folders switched",
    ),
    (
        "agents/update",
        "更新 agent 程序",
        "Agent's program updated",
    ),
    ("agents/words", "写给 agent 的话", "Words for agents"),
    ("rules/drop", "删掉一条写着的规则", "Written rule taken out"),
    (
        "rules/field",
        "改子 agent 定义里的模型",
        "Model in a sub-agent's definition set",
    ),
    ("rules/undo", "撤销改过的规则", "Change of a rule undone"),
    ("rules/write", "改一条写着的规则", "Written rule changed"),
    ("material/drop", "移除一条资料", "Material removed"),
    (
        "material/put",
        "加或改一条资料",
        "Material added or changed",
    ),
    ("move/drop", "不换模型了", "Change of model dropped"),
    ("move/now", "马上换模型", "Model changed now"),
    ("move/start", "给会话换模型", "Session's model changed"),
    ("know/aside", "搁置一条学到的", "Learned note set aside"),
    ("know/back", "恢复一条学到的", "Learned note put back"),
    ("know/free", "放开一条学到的", "Learned note let go"),
    ("know/rewrite", "改写一条学到的", "Learned note rewritten"),
    ("matter/ask", "问记录", "Asked the record"),
    ("matter/check", "对齐时回答", "Answered at aligning"),
    ("matter/file_back", "放回一个文件", "File put back"),
    ("matter/file_drive", "存一份到 Drive", "Copy saved to Drive"),
    ("matter/file_drop", "拿掉一个文件", "File taken away"),
    (
        "matter/file_move",
        "把文件移到别的事",
        "File moved to another matter",
    ),
    (
        "matter/file_name",
        "改文件名或说明",
        "File renamed or noted",
    ),
    ("matter/file_page", "加一个页面", "Page added"),
    ("matter/file_pin", "置顶一个文件", "File pinned"),
    (
        "matter/file_ref",
        "加一个本机文件",
        "File of this machine added",
    ),
    (
        "matter/forget",
        "忘掉学到的去向",
        "Learned destination forgotten",
    ),
    ("matter/idea", "记成想法", "Kept as an idea"),
    ("matter/idea_set", "处理一个想法", "Idea handled"),
    (
        "matter/move",
        "把话归到别的事",
        "Words moved to another matter",
    ),
    ("matter/next", "走下一步", "Took the next step"),
    ("matter/note", "在产品上留批注", "Remark on the product"),
    ("matter/note_send", "把批注交出去", "Remarks handed on"),
    (
        "matter/note_set",
        "放下或拿回批注",
        "Remark dropped or taken up",
    ),
    ("matter/product", "设产品页面", "Product page set"),
    (
        "matter/product_find",
        "找产品页面",
        "Product page looked for",
    ),
    (
        "matter/product_ok",
        "允许打开一个页面",
        "Page allowed to open",
    ),
    ("matter/product_take", "选定找到的页面", "Found page taken"),
    (
        "matter/relay",
        "把页面转到 tailnet",
        "Page passed to the tailnet",
    ),
    (
        "matter/rule",
        "搁置或恢复记忆文件",
        "Memory file set aside or back",
    ),
    ("matter/say", "说给一件事", "Said to a matter"),
    ("matter/set", "改一件事", "Matter changed"),
    ("matter/synced", "对齐完了", "Aligned"),
    ("matter/team", "派一队", "Team"),
    (
        "matter/team_clear",
        "清理一队的 worktree",
        "Team's worktrees tidied",
    ),
    (
        "matter/team_draft_drop",
        "丢掉一队的草稿",
        "Team draft dropped",
    ),
    (
        "matter/team_merge",
        "把一队的结果合进主分支",
        "Team's work merged",
    ),
    ("matter/team_stop", "停掉一队", "Team stopped"),
    ("matter/tell", "对 Bot 说话", "Said to the bot"),
    (
        "matter/unsay",
        "拦下没发出的话",
        "Words stopped before they went",
    ),
    ("pack/auto", "档案怎么更新", "How packages update"),
    ("pack/hold", "暂停或放开一个档案", "Package held or let go"),
    ("pack/life", "记档案的生命周期", "Package life stage set"),
    ("pack/sort", "总览排序", "Overview sorted"),
    ("pack/switch", "档案总开关", "Packages switched"),
    ("pack/update", "更新一个档案", "Package updated"),
    ("plan/add", "加一个定时", "Timed item added"),
    ("plan/delete", "删一个定时", "Timed item deleted"),
    ("plan/run", "马上跑一次定时", "Timed item run now"),
    ("plan/set", "开关一个定时", "Timed item switched"),
    ("queue/add", "排上一件事", "Queued"),
    ("queue/delete", "删掉排队的事", "Deleted from the queue"),
    ("queue/drop", "排队的不发了", "Queued words dropped"),
    ("queue/restore", "重新排上", "Queued again"),
    ("queue/send", "发出排队的事", "Sent from the queue"),
    ("recover/all", "全部找回", "All recovered"),
    ("recover/off", "不找回", "Not recovered"),
    ("space/add", "新建工作区", "Workspace made"),
    ("space/delete", "删除工作区", "Workspace deleted"),
    (
        "space/place_add",
        "给工作区加目录",
        "Folder added to a workspace",
    ),
    (
        "space/place_drop",
        "从工作区拿掉目录",
        "Folder taken out of a workspace",
    ),
    (
        "space/place_main",
        "设工作区的主目录",
        "Workspace's main folder set",
    ),
    ("space/rename", "改工作区名字", "Workspace renamed"),
    ("task/add", "新建任务", "Task added"),
    ("task/archive", "归档任务", "Task archived"),
    ("task/aside", "搁置任务", "Tasks put aside"),
    ("task/delete", "删除任务", "Task deleted"),
    ("task/give", "把任务交给会话", "Task given to a session"),
    ("task/link", "把任务连到会话", "Task linked to a session"),
    ("task/set", "改任务", "Task changed"),
    ("task/unarchive", "取回归档的任务", "Task brought back"),
    ("task/unlink", "断开任务和会话", "Task unlinked"),
];

/// The words of `amail` that are counted: (the first word, the second words it has). Any other first word is not
/// counted as it is (`other`); a second word not listed is not counted at all (it may be an argument). `help`'s second
/// words are the names of the topics of `amail help` and `all`: the topic asked for is counted, by the name of the
/// topic a word leads to (`amail help send` is `help/mail`), never by the word typed. Not counted:
/// what the agents' hooks, their status line and git run (`hook`, `statusline`, `prepush`): they are not used by a
/// session's choice, and run at every turn.
pub const AMAIL: &[(&str, &[&str])] = &[
    ("send", &[]),
    ("ask", &[]),
    ("wake", &[]),
    ("wait", &[]),
    ("inbox", &[]),
    ("status", &[]),
    ("post", &[]),
    ("read", &[]),
    ("topic", &["close"]),
    ("topics", &[]),
    (
        "task",
        &[
            "all", "show", "search", "add", "start", "update", "done", "drop", "leave",
        ],
    ),
    ("show", &[]),
    ("file", &[]),
    ("pack", &["patch", "check", "format"]),
    ("lock", &[]),
    ("unlock", &[]),
    ("locks", &[]),
    ("whoami", &[]),
    ("rename", &[]),
    (
        "workflow",
        &["list", "show", "check", "new", "remove", "restore"],
    ),
    ("team", &["start", "list", "show", "stop"]),
    ("session", &["start", "list", "show", "stop"]),
    ("pass", &[]),
    ("find", &[]),
    ("open", &[]),
    ("learn", &[]),
    ("rules", &[]),
    (
        "app",
        &[
            "list", "show", "url", "log", "add", "deploy", "test", "cancel", "start", "stop",
            "restart", "remove", "tell", "tools", "call", "key", "check", "guide", "kit",
        ],
    ),
    ("publish", &[]),
    ("usage", &["spend", "active"]),
    ("todo", &["list", "show", "add", "done", "ready"]),
    (
        "help",
        &[
            "all", "mail", "channels", "tasks", "show", "pack", "locks", "setup", "teams",
            "sessions", "pass", "record", "rules", "app", "publish", "usage", "todo",
        ],
    ),
    ("install", &[]),
    ("uninstall", &[]),
    ("install-git", &[]),
    ("uninstall-git", &[]),
    ("selftest", &[]),
];

/// What `amail` is never counted for: run by hooks, a status line and git, not by a session's choice.
pub const AMAIL_NOT: &[&str] = &["hook", "statusline", "prepush"];

/// How a sentence said to the bot ended, as 情报 → 落实 says it: (the kind, Chinese, English). `other`: handed to a
/// session, where the page tells how it fared from the live session, which the record does not hold.
pub const FATES: &[(&str, &str, &str)] = &[
    ("done", "落实了", "Carried out"),
    ("go", "在办", "Under way"),
    ("you", "等你定", "Yours to settle"),
    ("kept", "只记着", "Only kept"),
    ("failed", "没成", "Failed"),
    ("off", "放下了", "Dropped"),
    ("other", "交给了会话", "Handed to a session"),
];

/// Views that have another name since: (what they were counted under, their name now). What the record holds under the
/// old name, and what a page left open from before still sends, is told under the new one.
const RENAMED: &[(&str, &str)] = &[("machine", "figures")];

/// The name the view NAME, as the record has it, goes by now.
pub fn view_now(name: &str) -> &str {
    RENAMED.iter().find(|r| r.0 == name).map_or(name, |r| r.1)
}

/// The name the view NAME is kept under: itself when it is one of the page's own (`VIEWS`), or one of their kinds
/// with a tab of no name (`session/other`); else, where its first word is none of theirs, a registered built-in
/// plugin's (BUILTINS: each its id and the views of its page): its id, or its id and one of its views, and
/// `<id>/other` for any other view of it. Anything else a page may send is `other`: an id or a word that has a name's
/// shape passes as nothing the program has not declared.
pub fn view_name(name: &str, builtins: &[Registered]) -> String {
    if !crate::a_name(name) {
        return "other".into();
    }
    if name == "other" || VIEWS.iter().any(|v| v.0 == name) {
        return name.into();
    }
    let first = name.split('/').next().unwrap_or("");
    if VIEWS.iter().any(|v| v.0.split('/').next() == Some(first)) {
        let tab_unnamed = name
            .strip_suffix("/other")
            .is_some_and(|p| VIEWS.iter().any(|v| v.0.starts_with(&format!("{p}/"))));
        return if tab_unnamed {
            name.into()
        } else {
            "other".into()
        };
    }
    let Some(b) = builtins.iter().find(|b| b.id == first) else {
        return "other".into();
    };
    match name.split_once('/') {
        None => b.id.clone(),
        Some((_, view)) if b.views.iter().any(|v| v == view) => format!("{}/{view}", b.id),
        Some(_) => format!("{}/other", b.id),
    }
}

/// The name `amail ARGS` is counted under (`app/deploy`, `send`, `help`), from the words before any argument: None
/// for what is not counted. `--as NAME` before the command is passed over.
pub fn amail_name(args: &[String]) -> Option<String> {
    let args = match args {
        [flag, _, rest @ ..] if flag == "--as" => rest,
        rest => rest,
    };
    let first = match args.first().map(String::as_str) {
        None | Some("-h" | "--help" | "help") => "help",
        Some(w) => w,
    };
    if AMAIL_NOT.contains(&first) {
        return None;
    }
    let Some((word, seconds)) = AMAIL.iter().find(|(w, _)| *w == first) else {
        return Some("other".into());
    };
    let second = match (*word, args.get(1)) {
        // (the topic the word leads to, as amail itself finds it)
        ("help", Some(w)) => sturnus_mail::help::topic_of(w),
        (_, w) => w.map(String::as_str),
    };
    match second {
        Some(second) if seconds.contains(&second) => Some(format!("{word}/{second}")),
        _ => Some(word.to_string()),
    }
}

/// Whether NAME is one `amail_name` can give.
pub fn an_amail_name(name: &str) -> bool {
    if name == "other" {
        return true;
    }
    let (word, second) = match name.split_once('/') {
        Some((w, s)) => (w, Some(s)),
        None => (name, None),
    };
    AMAIL
        .iter()
        .any(|(w, seconds)| *w == word && second.is_none_or(|s| seconds.contains(&s)))
}

/// Every name `amail_name` can give but `other`: each first word, and each with its second words.
pub fn amail_names() -> Vec<String> {
    let mut out = vec![];
    for (w, seconds) in AMAIL {
        out.push(w.to_string());
        out.extend(seconds.iter().map(|s| format!("{w}/{s}")));
    }
    out
}

/// The person's words for the view NAME, when it is one of the page's own.
pub fn view_label(name: &str) -> Option<(&'static str, &'static str)> {
    VIEWS
        .iter()
        .find(|(n, _, _)| *n == name)
        .map(|(_, zh, en)| (*zh, *en))
}

/// The name the action NAME is kept under, as the web's tables tell it (`<what>` or `<what>/<do>`, the `do` the
/// caller's own word): itself when it is on `ACTIONS`, or when `<what>` is a registered built-in plugin's action
/// (BUILTINS) and `<do>` one of the words it declares (`Builtin::dos`); `<what>/other` for any other `do` of an action
/// known so; `other` for an action known nowhere.
pub fn action_name(name: &str, builtins: &[Registered]) -> String {
    if !crate::a_name(name) || name == "other" {
        return "other".into();
    }
    if ACTIONS.iter().any(|a| a.0 == name) {
        return name.into();
    }
    let (what, did) = match name.split_once('/') {
        Some((w, d)) => (w, Some(d)),
        None => (name, None),
    };
    if ACTIONS.iter().any(|a| a.0 == what) {
        return format!("{what}/other");
    }
    let Some(b) = builtins
        .iter()
        .find(|b| b.actions.iter().any(|a| a == what))
    else {
        return "other".into();
    };
    match did {
        None => what.into(),
        Some(d) if b.dos.iter().any(|x| x == d) => format!("{what}/{d}"),
        Some(_) => format!("{what}/other"),
    }
}

/// The person's words for the action NAME: its own, else its action's with the `do` after it; none when the action
/// is on no table.
pub fn action_label(name: &str) -> Option<(String, String)> {
    let find = |n: &str| ACTIONS.iter().find(|(x, _, _)| *x == n);
    if let Some((_, zh, en)) = find(name) {
        return Some((zh.to_string(), en.to_string()));
    }
    let (what, did) = name.split_once('/')?;
    let (_, zh, en) = find(what)?;
    Some((format!("{zh} · {did}"), format!("{en} · {did}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a(words: &[&str]) -> Option<String> {
        amail_name(&words.iter().map(|w| w.to_string()).collect::<Vec<_>>())
    }

    #[test]
    fn an_amail_command_is_counted_by_its_words_never_by_an_argument() {
        assert_eq!(
            a(&["send", "proj-a", "hello there"]).as_deref(),
            Some("send")
        );
        assert_eq!(
            a(&["app", "deploy", "monitor"]).as_deref(),
            Some("app/deploy")
        );
        assert_eq!(
            a(&["--as", "s-1", "team", "list"]).as_deref(),
            Some("team/list")
        );
        assert_eq!(
            a(&["session", "start", "--agent", "codex", "review it"]).as_deref(),
            Some("session/start")
        );
        assert_eq!(a(&["session", "codex-1"]).as_deref(), Some("session"));
        // (the project and the words passed on are no part of what is counted)
        assert_eq!(
            a(&["pass", "a-project", "what is asked"]).as_deref(),
            Some("pass")
        );
        assert_eq!(a(&["task", "12"]).as_deref(), Some("task"));
        assert_eq!(a(&["task", "add", "a title"]).as_deref(), Some("task/add"));
        assert_eq!(
            a(&["pack", "./my-secret-file.json"]).as_deref(),
            Some("pack")
        );
        assert_eq!(a(&[]).as_deref(), Some("help"));
        assert_eq!(a(&["--help"]).as_deref(), Some("help"));
        // (a topic of help by the topic's name, whatever word led to it; a word that leads to none is not kept)
        assert_eq!(a(&["help", "mail"]).as_deref(), Some("help/mail"));
        assert_eq!(a(&["help", "send"]).as_deref(), Some("help/mail"));
        assert_eq!(a(&["-h", "install-git"]).as_deref(), Some("help/locks"));
        assert_eq!(a(&["help", "all"]).as_deref(), Some("help/all"));
        assert_eq!(a(&["help", "./my-secret-file"]).as_deref(), Some("help"));
        assert_eq!(a(&["send", "--help"]).as_deref(), Some("send"));
        assert_eq!(a(&["/etc/passwd"]).as_deref(), Some("other"));
        assert_eq!(a(&["hook", "claude"]), None);
        assert_eq!(a(&["statusline"]), None);
        for n in amail_names() {
            assert!(an_amail_name(&n), "{n}");
            assert!(crate::a_name(&n), "{n}");
        }
        assert!(an_amail_name("other") && !an_amail_name("send/x") && !an_amail_name("nothing"));
    }

    #[test]
    fn every_name_is_of_the_shape_names_have_and_labelled_in_both_languages() {
        for (was, now) in RENAMED {
            assert!(VIEWS.iter().any(|v| v.0 == *now), "{now} is no view");
            assert!(!VIEWS.iter().any(|v| v.0 == *was), "{was} is one still");
            assert_eq!(view_now(was), *now);
        }
        assert_eq!(view_now("desk"), "desk");
        for (n, zh, en) in VIEWS.iter().chain(ACTIONS).chain(FATES) {
            assert!(crate::a_name(n), "{n}");
            assert!(!zh.is_empty() && !en.is_empty(), "{n}");
        }
        let mut seen = std::collections::HashSet::new();
        for (n, _, _) in VIEWS {
            assert!(seen.insert(*n), "{n} twice");
        }
        assert_eq!(view_label("desk"), Some(("桌面", "Desk")));
        assert_eq!(
            action_label("matter/relay"),
            Some((
                "把页面转到 tailnet".into(),
                "Page passed to the tailnet".into()
            ))
        );
        assert_eq!(
            action_label("matter/other"),
            Some((
                "事和桌面 · other".into(),
                "Matters and the desk · other".into()
            ))
        );
        assert_eq!(action_label("nothing"), None);
        let builtins = vec![
            Registered {
                id: "apps".into(),
                views: vec!["app".into()],
                ..Default::default()
            },
            Registered {
                id: "toy".into(),
                ..Default::default()
            },
        ];
        for ok in [
            "desk",
            "matter/pack/api",
            "session/other",
            "settings/other",
            "other",
            "apps",
            "apps/app",
            "apps/other",
            "toy",
        ] {
            assert_eq!(view_name(ok, &builtins), ok);
        }
        for (sent, kept) in [
            ("matter/zq-1", "other"),
            ("desk/1", "other"),
            ("intel/said/x", "other"),
            ("toy/a/b", "toy/other"),
            ("toy/zq_hers", "toy/other"),
            ("apps/zq-app-1", "apps/other"),
            ("1abc", "other"),
            ("zq_project/alice", "other"),
            ("acme", "other"),
            ("Apps", "other"),
        ] {
            assert_eq!(view_name(sent, &builtins), kept, "{sent}");
        }
        assert_eq!(
            view_name("apps/app", &[]),
            "other",
            "no built-in registered"
        );
    }

    /// An action's name is kept only as the tables have it: the deck's own pairs and bare names, and a built-in
    /// plugin's action with a `do` it declares; any other `do` is `<what>/other`, an action known nowhere `other`.
    #[test]
    fn an_action_is_named_by_the_tables_alone() {
        let apps = Registered {
            id: "apps".into(),
            actions: vec!["apps".into()],
            dos: vec!["deploy".into()],
            ..Default::default()
        };
        for (told, kept) in [
            ("matter/tell", "matter/tell"),
            ("matter", "matter"),
            ("dirs", "dirs"),
            ("dirs/acme_merger_with_bigco_q3", "dirs/other"),
            ("say/add", "say/other"),
            ("matter/zq_hers", "matter/other"),
            ("matter/other", "matter/other"),
            ("stt", "stt"),
            ("apps", "apps"),
            ("apps/deploy", "apps/deploy"),
            ("apps/zq_word", "apps/other"),
            ("zq_unknown", "other"),
            ("zq_unknown/add", "other"),
            ("other", "other"),
            ("Matter/tell", "other"),
        ] {
            assert_eq!(
                action_name(told, std::slice::from_ref(&apps)),
                kept,
                "{told}"
            );
        }
        assert_eq!(
            action_name("apps/deploy", &[]),
            "other",
            "no built-in registered"
        );
    }
}
