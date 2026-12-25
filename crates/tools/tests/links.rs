//! What the agents are connected to, by notes of the test's own in the forms the agents write them; who used a
//! connection, by steps in a record of the test's own; how Claude Code is asked how its connections stand, by a
//! stand-in for it; and that nothing of a sign-in is shown.

use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use sturnus_store::Book;
use sturnus_tools::links::{self, Stands, told};
use sturnus_tools::list::Places;
use sturnus_tools::{ASKED, FRESH, Services, Tools};

const NOW: f64 = 1_800_000_000.0;
/// What looks like a key, and is none.
const MADE_UP: &str = concat!("sk-made", "-up-0123456789abcdefghij");

fn put(p: &Path, text: &str) {
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

fn places(h: &Path) -> Places {
    Places {
        home: h.to_path_buf(),
        claude: h.join(".claude"),
        notes: h.join(".claude.json"),
        codex: h.join(".codex"),
        agents: h.join(".agents"),
    }
}

/// A tool of one of the account's apps, as Codex notes them.
fn app(name: &str, id: &str, space: &str, tool: &str, reads: bool) -> Value {
    json!({
        "server_name": "codex_apps", "connector_id": id, "connector_name": name,
        "tool_namespace": format!("codex_apps__{space}"), "tool_name": format!("_{tool}"),
        "tool": {"name": format!("{space}.{tool}"), "annotations": {"readOnlyHint": reads},
            "_meta": {"connector_description": format!("What {name} is for."), "link_id": "link_made_up"}},
    })
}

/// A home where both agents are connected to something, in every way they can be.
fn home(h: &Path) {
    put(
        &h.join(".claude.json"),
        &json!({
            "claudeAiMcpEverConnected": ["claude.ai Google Drive", "claude.ai Notion", "claude.ai Claude Docs"],
            "mcpServers": {
                "onenote": {"command": "/usr/bin/python3", "args": ["/made/up/onenote.py", "serve", MADE_UP], "env": {"KEY": MADE_UP}},
                "Our notes": {"type": "http", "url": format!("https://user:{MADE_UP}@notes.example.com/mcp?key={MADE_UP}"), "headers": {"Authorization": MADE_UP}},
            },
        })
        .to_string(),
    );
    put(
        &h.join(".claude/mcp-needs-auth-cache.json"),
        r#"{"claude.ai Figma": {"timestamp": 1}, "plugin:shop:shop": {"timestamp": 1}}"#,
    );
    // (a plugin that brings a server)
    let p = h.join(".claude/plugins/cache/market/shop/1.0");
    put(&p.join(".mcp.json"), "{}");
    put(
        &p.join(".claude-plugin/plugin.json"),
        r#"{"name": "shop", "description": "A shop."}"#,
    );
    put(
        &h.join(".claude/plugins/installed_plugins.json"),
        &json!({"plugins": {"shop@market": [{"installPath": p, "version": "1.0"}]}}).to_string(),
    );
    // (the youngest of Codex's notes is the one that holds)
    let notes = h.join(".codex/cache/codex_apps_tools");
    put(
        &notes.join("old.json"),
        &json!({"tools": [app("Gone", "connector_1", "gone", "search", true)]}).to_string(),
    );
    let an_hour_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
    std::fs::File::open(notes.join("old.json"))
        .unwrap()
        .set_modified(an_hour_ago)
        .unwrap();
    put(
        &notes.join("new.json"),
        &json!({"schema_version": 9, "tools": [
            app("Google Drive", "connector_2", "google_drive", "get_profile", true),
            app("Google Drive", "connector_2", "google_drive", "share_file", false),
            app("Gmail", "connector_3", "gmail", "search_emails", true),
            app("Team <b>chat</b>", "asdk_app_4", "team_chat", "post", false),
            app("Pets", "connector_openai_pets", "pets", "adopt", false),
            app("Sites", "connector_5", "sites", "list_sites", true),
        ]})
        .to_string(),
    );
    put(
        &h.join(".codex/config.toml"),
        &format!(
            "model = \"x\"\nurl = \"https://not.a.server\"\n\n[mcp_servers.\"Our notes\"]\nurl = \"https://notes.example.com/mcp?key={MADE_UP}\" # ours\n\n\
             [mcp_servers.\"Our notes\".env]\nurl = \"https://nor.this\"\n\n[mcp_servers.helper]\ncommand = \"/Applications/Some.app/Contents/helper\"\n\n\
             [mcp_servers.part]\ncommand = \"./Part.app/part\"\nenabled = false\n\n[mcp_servers.my-tool]\ncommand = '/usr/local/bin/my-tool'\nargs = [\"--key\", \"{MADE_UP}\"]\nenabled = false\n\n[other]\nurl = \"https://nor.that\"\n"
        ),
    );
}

fn book(h: &Path, steps: &[(&str, f64, &str)]) -> Arc<Book> {
    let book = Arc::new(Book::new(Some(&h.join("sessions.db"))).unwrap());
    book.tx(|c| {
        c.execute_batch(
            "INSERT INTO kept (id, title, made, at) VALUES ('s-1', 'First <b>', 1, 1), ('s-2', 'Second', 1, 1);",
        )?;
        for (n, (kept, ago, step)) in steps.iter().enumerate() {
            c.execute(
                "INSERT INTO said (kept, seg, n, who, text, at) VALUES (?1, 1, ?2, 'tool', ?3, ?4)",
                (kept, n as i64, step, NOW - ago),
            )?;
        }
        Ok(())
    })
    .unwrap();
    book
}

fn row<'a>(v: &'a Value, id: &str) -> Option<&'a Value> {
    let all = v["tools"].as_array().unwrap();
    all.iter().find(|t| t["id"] == id)
}

/// Of a row, each way as (agent, how it stands).
fn stands(row: &Value) -> Vec<(String, String)> {
    let one = |w: &Value| {
        (
            w["agent"].as_str().unwrap().to_string(),
            w["stands"].as_str().unwrap().to_string(),
        )
    };
    row["ways"].as_array().unwrap().iter().map(one).collect()
}

fn two(a: &str, b: &str) -> Vec<(String, String)> {
    let of = |x: &str| {
        let (a, s) = x.split_once(' ').unwrap();
        (a.to_string(), s.to_string())
    };
    [a, b]
        .iter()
        .filter(|x| !x.is_empty())
        .map(|x| of(x))
        .collect()
}

#[test]
fn how_a_server_stands_is_told_by_the_line_claude_code_has_for_it() {
    let lines: Vec<String> = [
        "Checking MCP server health…",
        "",
        "claude.ai Google Drive: https://drive.example.com/mcp/v1 - ✔ Connected",
        "claude.ai Figma: https://figma.example.com/mcp - ! Needs authentication",
        "plugin:hub:hub: https://hub.example.com/mcp/ (HTTP) - ✘ Failed to connect — HTTP 400: a bad request - of ours",
        "plugin:look:look: npx look@latest - - Not checked (folder not trusted; run `claude` here)",
        "a - b: https://x.example.com/a - b - ✘ Connection error",
        "ours: ./serve --all - ⏸ Pending approval (run `claude` here and approve when asked)",
        "quiet: https://y.example.com - ⊘ Disabled for this project (re-enable via /mcp)",
        "kept out: https://z.example.com - ✘ Blocked by enterprise managed policy",
        "new words: https://w.example.com - ☂ Something never said before",
        "plain: Connected",
        "Use `claude mcp get NAME` to see one",
    ]
    .map(String::from)
    .to_vec();
    let got: Vec<(String, Stands, String)> = told(&lines)
        .into_iter()
        .map(|t| (t.name, t.stands, t.why))
        .collect();
    let want = [
        ("claude.ai Google Drive", Stands::On, ""),
        ("claude.ai Figma", Stands::Sign, ""),
        (
            "plugin:hub:hub",
            Stands::Bad,
            "HTTP 400: a bad request - of ours",
        ),
        ("plugin:look:look", Stands::Set, ""),
        ("a - b", Stands::Bad, ""),
        ("ours", Stands::Set, ""),
        ("quiet", Stands::Off, ""),
        ("kept out", Stands::Bad, ""),
        ("new words", Stands::Set, ""),
    ];
    assert_eq!(got.len(), want.len(), "{got:?}");
    for (g, w) in got.iter().zip(want) {
        assert_eq!((&*g.0, g.1, &*g.2), w);
    }
}

#[test]
fn a_service_is_one_line_whichever_agent_has_it() {
    let tmp = tempfile::tempdir().unwrap();
    let h = std::fs::canonicalize(tmp.path()).unwrap();
    home(&h);
    let t = Tools::new(book(&h, &[]), Arc::new(|| NOW), places(&h));
    let v = t.view().unwrap();
    let ids: Vec<&str> = v["tools"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|t| t["kind"] == "connector")
        .map(|t| t["id"].as_str().unwrap())
        .collect();
    assert_eq!(
        ids,
        [
            "connector:figma",
            "connector:gmail",
            "connector:google-drive",
            "connector:my-tool",
            "connector:notion",
            "connector:onenote",
            "connector:our-notes",
            "connector:team-b-chat-b",
        ],
        "no program of an app, nothing of the makers' own, and only what the youngest notes say"
    );
    let of = |id: &str| row(&v, &format!("connector:{id}")).unwrap();
    let drive = of("google-drive");
    assert_eq!(stands(drive), two("claude on", "codex on"));
    assert_eq!(
        (&drive["name"], &drive["text"], &drive["agents"]),
        (
            &json!("Google Drive"),
            &json!("云端的文件、文档和表格"),
            &json!(["claude", "codex"])
        )
    );
    assert_eq!(stands(of("figma")), two("claude sign", ""));
    assert_eq!(stands(of("notion")), two("claude on", ""));
    assert_eq!(stands(of("gmail")), two("codex on", ""));
    assert_eq!(stands(of("our-notes")), two("claude set", "codex set"));
    assert_eq!(stands(of("my-tool")), two("codex off", ""));
    assert_eq!(of("my-tool")["agents"], json!([]), "it is switched off");
    // (one that is not known by its name: as its maker says it, and its name as the agent has it)
    assert_eq!(
        (&of("team-b-chat-b")["name"], &of("team-b-chat-b")["text"]),
        (
            &json!("Team <b>chat</b>"),
            &json!("What Team <b>chat</b> is for.")
        )
    );
    // (where a server of this machine is: its host or its program, and nothing else of its settings)
    let at = |id: &str, n: usize| of(id)["ways"][n]["at"].clone();
    assert_eq!(at("our-notes", 0), json!("notes.example.com"));
    assert_eq!(at("our-notes", 1), json!("notes.example.com"));
    assert_eq!(at("onenote", 0), json!("onenote.py"));
    assert_eq!(at("my-tool", 0), json!("my-tool"));
    let one = t.one("connector:google-drive").unwrap().unwrap();
    let ways = &one["tool"]["ways"];
    assert_eq!(
        (&ways[1]["reads"], &ways[1]["changes"], &ways[0]["reads"]),
        (&json!(["get_profile"]), &json!(["share_file"]), &json!([]))
    );
    for (what, shown) in [
        ("the list", v.to_string()),
        ("one", one.to_string()),
        (
            "a server of its own",
            t.one("connector:our-notes").unwrap().unwrap().to_string(),
        ),
        (
            "a program",
            t.one("connector:onenote").unwrap().unwrap().to_string(),
        ),
    ] {
        assert!(!shown.contains(MADE_UP), "{what}: {shown}");
        assert!(!shown.contains("link_made_up"), "{what}: {shown}");
    }
    // (the plugin's server stands on the plugin's own line)
    let shop = row(&v, "plugin:shop@market").unwrap();
    assert_eq!(stands(shop), two("claude sign", ""));
    assert_eq!(
        v["links"],
        json!({"here": ["claude", "codex"], "known": ["claude", "codex"], "apart": ["Claude Docs", "Pets", "Sites"],
            "asked": {"at": null, "busy": false, "why": ""}})
    );
    // (nobody's own: the person's word is on skills alone)
    assert!(!t.own("connector:gmail", true).unwrap());
}

#[test]
fn what_no_note_says_is_not_known_rather_than_not_connected() {
    let tmp = tempfile::tempdir().unwrap();
    let h = std::fs::canonicalize(tmp.path()).unwrap();
    std::fs::create_dir_all(h.join(".claude")).unwrap();
    std::fs::create_dir_all(h.join(".codex/cache/codex_apps_tools")).unwrap();
    put(
        &h.join(".codex/config.toml"),
        "[mcp_servers.\n[mcp_servers.]\nurl = \"x\n",
    );
    put(&h.join(".claude.json"), "{\"claudeAiMcpEverConnected\": ");
    let l = links::links(&places(&h), None, &[("onenote", 2)]);
    assert_eq!((l.here.len(), l.known.len()), (2, 0));
    assert_eq!(l.stands("claude", "onenote"), None);
    assert_eq!(l.stands("codex", "notion"), None);
    // (one that a project's material needs has a line though nobody has it: how to connect it stands there)
    assert_eq!(l.tools.len(), 1);
    assert_eq!((&*l.tools[0].name, l.tools[0].needs), ("OneNote", 2));
    // (notes that are read, without the service in them: not connected)
    put(
        &h.join(".claude.json"),
        r#"{"claudeAiMcpEverConnected": []}"#,
    );
    put(
        &h.join(".codex/cache/codex_apps_tools/a.json"),
        r#"{"tools": []}"#,
    );
    let l = links::links(&places(&h), None, &[]);
    assert_eq!(l.stands("claude", "onenote"), Some(Stands::None));
    assert_eq!(
        l.stands("codex", "notion"),
        None,
        "its settings are no whole text yet"
    );
    put(&h.join(".codex/config.toml"), "model = \"x\"\n");
    let l = links::links(&places(&h), None, &[]);
    assert_eq!(l.stands("codex", "notion"), Some(Stands::None));
    // (notes in another form, all of them or a part: what is understood is there, and what is not in it is not known)
    for (ever, has) in [
        (json!({"claude.ai Google Drive": true}), None),
        (json!([{"name": "claude.ai Google Drive"}]), None),
        (json!(["Google Drive"]), None),
        (json!(["claude.ai Google Drive", 7]), Some(Stands::On)),
    ] {
        put(
            &h.join(".claude.json"),
            &json!({"claudeAiMcpEverConnected": ever}).to_string(),
        );
        let l = links::links(&places(&h), None, &[]);
        let both = (
            l.stands("claude", "google drive"),
            l.stands("claude", "onenote"),
        );
        assert_eq!((both, l.known), ((has, None), vec!["codex"]), "{ever}");
    }
    put(
        &h.join(".claude.json"),
        r#"{"claudeAiMcpEverConnected": [], "mcpServers": [{"name": "onenote"}]}"#,
    );
    let l = links::links(&places(&h), None, &[]);
    assert_eq!(l.stands("claude", "onenote"), None);
    for one in [
        json!(null),
        json!({}),
        json!("onenote.py"),
        json!({"url": ""}),
        json!({"command": ["python3", "onenote.py"]}),
    ] {
        put(
            &h.join(".claude.json"),
            &json!({"claudeAiMcpEverConnected": [], "mcpServers": {"onenote": one, "mine": {"command": "/bin/mine"}}})
                .to_string(),
        );
        let l = links::links(&places(&h), None, &[("onenote", 1)]);
        let both = (l.stands("claude", "onenote"), l.stands("claude", "mine"));
        assert_eq!(
            (both, &*l.known),
            ((None, Some(Stands::Set)), &["codex"][..]),
            "{one}"
        );
        // (what Claude Code itself says of it holds)
        let told = told(&["onenote: python3 onenote.py - ✔ Connected".to_string()]);
        let l = links::links(&places(&h), Some(&told), &[]);
        assert_eq!(l.stands("claude", "onenote"), Some(Stands::On), "{one}");
    }
    put(
        &h.join(".claude.json"),
        r#"{"claudeAiMcpEverConnected": [], "mcpServers": null}"#,
    );
    let drive = app("Google Drive", "connector_2", "google_drive", "open", true);
    for (tools, has) in [
        (json!({"google_drive": drive}), None),
        (
            json!([{"connectorName": "Google Drive", "toolName": "open"}]),
            None,
        ),
        (json!([drive, null]), Some(Stands::On)),
        (json!([drive, {"connector_name": 7}]), Some(Stands::On)),
    ] {
        put(
            &h.join(".codex/cache/codex_apps_tools/a.json"),
            &json!({"tools": tools}).to_string(),
        );
        let l = links::links(&places(&h), None, &[]);
        let both = (
            l.stands("codex", "google drive"),
            l.stands("codex", "gmail"),
        );
        assert_eq!((both, l.known), ((has, None), vec!["claude"]), "{tools}");
    }
    put(
        &h.join(".codex/cache/codex_apps_tools/a.json"),
        r#"{"tools": []}"#,
    );
    // (TOML has more ways to say the same than the one Codex writes: what is not understood is not called missing)
    let known = "[mcp_servers.mine]\ncommand = \"/bin/mine\"\n";
    for (settings, has) in [
        ("", Some(Stands::None)),
        ("[mcp_servers]\n", Some(Stands::None)),
        (
            "[mcp_servers.onenote]\nurl = \"https://notes.example.com\"",
            Some(Stands::Set),
        ),
        (
            "  [ mcp_servers . 'onenote' ] # it\ncommand=\"\"\"onenote\"\"\"\n[mcp_servers.onenote.env]\nA = \"1\"",
            None,
        ),
        (
            "[mcp_servers.\"onenote\"]\nargs = [\n  # one\n  \"-m\", ]\ncommand = 'onenote'\nenabled = false",
            Some(Stands::Off),
        ),
        ("[mcp_servers]\nonenote = {command = \"onenote\"}\n", None),
        ("[mcp_servers]\nonenote.command = \"onenote\"\n", None),
        ("mcp_servers = {onenote = {command = \"onenote\"}}\n", None),
        ("mcp_servers.onenote.command = \"onenote\"\n", None),
        ("[[mcp_servers.onenote]]\ncommand = \"onenote\"\n", None),
        ("[mcp_servers.onenote]\ncommand = \"one\\u006eote\"\n", None),
        ("[mcp_servers.onenote]\nenabled = true\n", None),
        // (only a part of what is written, or half of it)
        ("[mcp_servers.onenote.env]\nMODE = \"read\"\n", None),
        ("model\n[mcp_servers.onenote]\ncommand = 'onenote'\n", None),
        (
            "[mcp_servers.onenote]\ncommand = 'onenote'\nenabled =\n",
            None,
        ),
        // (a program beside its settings is one of the person's own)
        (
            "[mcp_servers.onenote]\ncommand = './bin/onenote'\n",
            Some(Stands::Set),
        ),
        (
            "[other]\nmcp_servers = \"[mcp_servers.onenote]\"\n",
            Some(Stands::None),
        ),
        ("[other]\nx = [\n", None),
    ] {
        // (whatever else stands there, the one that is understood is listed, but where the text is not told apart)
        let whole = !["[\n", "enabled =\n"].iter().any(|e| settings.ends_with(e));
        let text = if whole && !settings.starts_with('m') {
            format!("{known}{settings}")
        } else {
            settings.to_string()
        };
        put(&h.join(".codex/config.toml"), &text);
        let l = links::links(&places(&h), None, &[("onenote", 1)]);
        assert_eq!(l.stands("codex", "onenote"), has, "{settings}");
        assert_eq!(l.known.contains(&"codex"), has.is_some(), "{settings}");
        if text.starts_with(known) {
            assert_eq!(l.stands("codex", "mine"), Some(Stands::Set), "{settings}");
        }
    }
    // (settings that are not there, or cannot be read)
    std::fs::remove_file(h.join(".codex/config.toml")).unwrap();
    let l = links::links(&places(&h), None, &[]);
    assert_eq!(l.stands("codex", "gmail"), None);
    std::fs::create_dir(h.join(".codex/config.toml")).unwrap();
    let l = links::links(&places(&h), None, &[]);
    assert_eq!(l.stands("codex", "gmail"), None);
    // (an agent that is not on this machine is not spoken of)
    std::fs::remove_dir_all(h.join(".codex")).unwrap();
    let l = links::links(&places(&h), None, &[]);
    assert_eq!((l.here, l.known), (vec!["claude"], vec!["claude"]));
}

/// What Claude Code itself says of a server holds where its notes cannot be read at that moment (they are being
/// written), or do not have it; and what is in neither is not known then.
#[test]
fn a_server_that_answered_is_there_whatever_the_notes_say() {
    let tmp = tempfile::tempdir().unwrap();
    let h = std::fs::canonicalize(tmp.path()).unwrap();
    std::fs::create_dir_all(h.join(".claude")).unwrap();
    let say = |more: &str| {
        let lines = [
            "claude.ai Google Drive: https://drive.example.com/mcp - ✔ Connected",
            "onenote: python3 onenote.py - ✔ Connected",
            "away: https://away.example.com - ✘ Failed to connect",
            "plugin:shop:shop: npx shop - ✔ Connected",
            more,
        ];
        told(&lines.map(String::from))
    };
    let seen = |notes: Option<&str>, more: &str| {
        match notes {
            Some(text) => put(&h.join(".claude.json"), text),
            None => std::fs::remove_file(h.join(".claude.json")).unwrap(),
        }
        let l = links::links(
            &places(&h),
            Some(&say(more)),
            &[("onenote", 1), ("notion", 1)],
        );
        let of = |s: &str| l.stands("claude", s);
        assert_eq!(l.plugins.len(), 1);
        assert!(l.tools.iter().all(|t| !t.name.contains("shop")));
        assert_eq!(
            (of("google drive"), of("away")),
            (Some(Stands::On), Some(Stands::Bad))
        );
        (of("onenote"), of("notion"))
    };
    let both = (Some(Stands::On), Some(Stands::None));
    let one = (Some(Stands::On), None);
    for (notes, more, want) in [
        (Some("{\"mcpServers\":"), "", one),
        (Some(""), "", one),
        (Some("[]"), "", one),
        (Some("{}"), "", both),
        (Some("{}"), "Mind: this - Something never said before", one),
        (None, "", one),
    ] {
        assert_eq!(seen(notes, more), want, "{notes:?} {more}");
    }
}

#[test]
fn who_used_a_connection_is_told_by_the_calls_of_its_tools() {
    let tmp = tempfile::tempdir().unwrap();
    let h = std::fs::canonicalize(tmp.path()).unwrap();
    home(&h);
    let long = format!(
        "exec(const r=await tools.mcp__codex_apps__gmail_search_emails({{query:\"{}",
        "x".repeat(200)
    );
    let cut = "exec(const list = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20]; const all = [1, 2, 3]; await tools.mcp__codex_apps__google_drive_get_profi";
    assert!(cut.len() - "exec(".len() >= 160);
    let steps = [
        (
            "s-1",
            9000.0,
            "mcp__claude_ai_Google_Drive__search_files(query)",
        ),
        (
            "s-1",
            8000.0,
            "mcp__claude_ai_Google_Drive__search_files(query)",
        ),
        ("s-1", 7000.0, "mcp__onenote__search_pages(words)"),
        ("s-1", 6500.0, "mcp__plugin_shop_shop__buy(it)"),
        (
            "s-2",
            6000.0,
            "exec(const r = await tools.mcp__codex_apps__google_drive_get_profile({}); text(r))",
        ),
        // (within a function of the script's, and more than one in a step)
        (
            "s-2",
            5000.0,
            "exec(const all = await Promise.all(ids.map(id => tools.mcp__codex_apps__gmail_read_email({id}))); await tools.mcp__codex_apps__team_chat_post({all}))",
        ),
        ("s-2", 4000.0, "mcp__codex_apps__gmail_search_emails({})"),
        ("s-2", 3000.0, &long[..165]),
        ("s-2", 2900.0, "exec(await tools.mcp__my_tool__run({}))"),
        // (spoken of, not called; cut off within the name; none of theirs; another's)
        (
            "s-2",
            2000.0,
            "exec(text(\"tools.mcp__codex_apps__gmail_search_emails({})\"))",
        ),
        ("s-2", 1900.0, cut),
        (
            "s-2",
            1800.0,
            "exec(await tools.mcp__codex_apps__pets_adopt({}))",
        ),
        (
            "s-1",
            1700.0,
            "mcp__playwright__browser_navigate(https://example.com)",
        ),
        (
            "s-1",
            1600.0,
            "Bash(grep -rn mcp__claude_ai_Google_Drive__search_files src)",
        ),
        // (written, and never come to)
        (
            "s-1",
            1500.0,
            "exec(const search = q => tools.mcp__codex_apps__gmail_search_emails({q}); text(42))",
        ),
        (
            "s-1",
            1400.0,
            "exec(if (false) { await tools.mcp__codex_apps__gmail_search_emails({}) })",
        ),
        (
            "s-1",
            1300.0,
            "exec(async function search(q) { return tools.mcp__codex_apps__gmail_search_emails({q}) }\ntext(42))",
        ),
        (
            "s-1",
            1200.0,
            "exec(if (true) { text(1) } else if (await tools.mcp__codex_apps__gmail_search_emails({})) { text(2) })",
        ),
    ];
    let t = Tools::new(book(&h, &steps), Arc::new(|| NOW), places(&h));
    let v = t.view().unwrap();
    let uses = |id: &str| {
        let u = &row(&v, id).unwrap()["uses"];
        (u["n"].as_u64().unwrap(), u["by"].clone())
    };
    assert_eq!(uses("connector:google-drive"), (3, json!("s-2")));
    assert_eq!(uses("connector:gmail"), (3, json!("s-2")));
    assert_eq!(uses("connector:onenote"), (1, json!("s-1")));
    assert_eq!(uses("connector:team-b-chat-b"), (1, json!("s-2")));
    assert_eq!(uses("connector:my-tool"), (1, json!("s-2")));
    assert_eq!(uses("connector:notion"), (0, Value::Null));
    assert_eq!(uses("plugin:shop@market"), (1, json!("s-1")));
    let one = t.one("connector:google-drive").unwrap().unwrap();
    let who = one["tool"]["who"].as_array().unwrap();
    assert_eq!(
        (&who[0]["kept"], &who[0]["what"]),
        (&json!("s-2"), &json!([["get_profile", 1]]))
    );
    assert_eq!(
        (&who[1]["kept"], &who[1]["what"]),
        (&json!("s-1"), &json!([["search_files", 2]]))
    );
    assert_eq!(one["names"]["s-1"], json!("First <b>"));
}

/// What a test has Claude Code answer: its lines, or why there are none.
type Says = Arc<Mutex<Result<Vec<String>, String>>>;

/// A part whose Claude Code answers what ANSWER holds, by a clock that is set; and how often it was asked.
fn asked(h: &Path) -> (Tools, Says, Arc<Mutex<f64>>, Arc<AtomicUsize>) {
    let answer = Arc::new(Mutex::new(Ok(Vec::new())));
    let clock = Arc::new(Mutex::new(NOW));
    let times = Arc::new(AtomicUsize::new(0));
    let (a, c, n) = (answer.clone(), clock.clone(), times.clone());
    let steps = [("s-1", 100.0, "mcp__claude_ai_Notion__notion-fetch(x)")];
    let t = Tools::new(
        book(h, &steps),
        Arc::new(move || *c.lock().unwrap()),
        places(h),
    )
    .asking(
        Arc::new(move || {
            n.fetch_add(1, Ordering::SeqCst);
            a.lock().unwrap().clone().map_err(anyhow::Error::msg)
        }),
        Arc::new(|| vec![("onenote", 1), ("google drive", 2)]),
    );
    (t, answer, clock, times)
}

/// The list once Claude Code has answered.
fn settled(t: &Tools) -> Value {
    for _ in 0..500 {
        let v = t.view().unwrap();
        if v["links"]["asked"]["busy"] == false {
            return v;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("it is asked still");
}

#[test]
fn claude_code_is_asked_how_its_connections_stand_and_seldom() {
    let tmp = tempfile::tempdir().unwrap();
    let h = std::fs::canonicalize(tmp.path()).unwrap();
    home(&h);
    let (t, answer, clock, times) = asked(&h);
    *answer.lock().unwrap() = Ok([
        "claude.ai Google Drive: https://drive.example.com - ! Needs authentication",
        "claude.ai Figma: https://figma.example.com - ✔ Connected",
        "claude.ai Claude Docs: https://docs.example.com - ✔ Connected",
        &format!(
            "Our notes: https://notes.example.com - ✘ Failed to connect — HTTP 401: {MADE_UP}"
        ),
        "plugin:shop:shop: https://shop.example.com (HTTP) - ✘ Failed to connect — HTTP 400",
    ]
    .map(String::from)
    .to_vec());
    // (looking at the list alone asks nobody)
    t.view().unwrap();
    assert_eq!(times.load(Ordering::SeqCst), 0);
    t.look(false);
    let v = settled(&t);
    let of = |v: &Value, id: &str| stands(row(v, &format!("connector:{id}")).unwrap());
    assert_eq!(of(&v, "google-drive"), two("claude sign", "codex on"));
    assert_eq!(of(&v, "figma"), two("claude on", ""));
    assert_eq!(of(&v, "our-notes"), two("claude bad", "codex set"));
    assert_eq!(of(&v, "onenote"), two("claude set", ""));
    // (not among the account's any more; it was used, and stays for that)
    assert_eq!(of(&v, "notion"), two("claude none", ""));
    let shop = row(&v, "plugin:shop@market").unwrap();
    assert_eq!(
        (&shop["ways"][0]["stands"], &shop["ways"][0]["why"]),
        (&json!("bad"), &json!("HTTP 400"))
    );
    assert_eq!(
        v["links"]["asked"],
        json!({"at": NOW, "busy": false, "why": ""})
    );
    assert!(!v.to_string().contains(MADE_UP));
    // (not again within ten minutes, unless the person asks for it)
    *clock.lock().unwrap() += ASKED - 1.0;
    t.look(false);
    assert_eq!(times.load(Ordering::SeqCst), 1);
    *answer.lock().unwrap() = Err("no network".into());
    t.look(true);
    let v = settled(&t);
    assert_eq!(times.load(Ordering::SeqCst), 2);
    // (what it said before stands, with when that was)
    assert_eq!(
        v["links"]["asked"],
        json!({"at": NOW, "busy": false, "why": "no network"})
    );
    assert_eq!(of(&v, "figma"), two("claude on", ""));
    // (an answer with none of the account's in it, as without a sign-in, does not say that they are gone)
    *clock.lock().unwrap() += ASKED + 1.0;
    *answer.lock().unwrap() = Ok(vec![
        "Our notes: https://notes.example.com - ✔ Connected".into(),
    ]);
    t.look(false);
    let v = settled(&t);
    assert_eq!(times.load(Ordering::SeqCst), 3);
    assert_eq!(of(&v, "our-notes"), two("claude on", "codex set"));
    assert_eq!(of(&v, "notion"), two("claude on", ""));
    assert_eq!(of(&v, "figma"), two("claude sign", ""));
    // (nor does one that is not understood)
    *answer.lock().unwrap() = Ok(vec!["Every server is well.".into()]);
    t.look(true);
    let v = settled(&t);
    assert_eq!(of(&v, "our-notes"), two("claude on", "codex set"));
    assert!(
        v["links"]["asked"]["why"]
            .as_str()
            .unwrap()
            .contains("没有认出连接")
    );
}

#[test]
fn it_is_not_asked_twice_at_once() {
    let tmp = tempfile::tempdir().unwrap();
    let h = std::fs::canonicalize(tmp.path()).unwrap();
    home(&h);
    let (go, wait) = std::sync::mpsc::channel::<()>();
    let wait = Mutex::new(wait);
    let times = Arc::new(AtomicUsize::new(0));
    let n = times.clone();
    let t = Tools::new(book(&h, &[]), Arc::new(|| NOW), places(&h)).asking(
        Arc::new(move || {
            n.fetch_add(1, Ordering::SeqCst);
            wait.lock().unwrap().recv().unwrap();
            Ok(vec![
                "claude.ai Notion: https://x.example.com - ✔ Connected".into(),
            ])
        }),
        Arc::new(Vec::new),
    );
    t.look(true);
    t.look(true);
    t.look(false);
    let v = t.view().unwrap();
    assert_eq!(v["links"]["asked"]["busy"], json!(true));
    assert!(
        row(&v, "connector:figma").is_some(),
        "what was known is there meanwhile"
    );
    go.send(()).unwrap();
    let v = settled(&t);
    assert_eq!(times.load(Ordering::SeqCst), 1);
    assert!(
        row(&v, "connector:figma").is_none(),
        "it is gone, and nobody used it"
    );
}

#[test]
fn a_project_s_page_is_told_how_the_agents_have_what_its_material_needs() {
    let tmp = tempfile::tempdir().unwrap();
    let h = std::fs::canonicalize(tmp.path()).unwrap();
    home(&h);
    let (t, answer, clock, times) = asked(&h);
    assert_eq!(
        t.reach(),
        json!({"ok": true, "links": {
            "onenote": {"id": "connector:onenote", "name": "OneNote", "claude": "set", "codex": "none"},
            "google drive": {"id": "connector:google-drive", "name": "Google Drive", "claude": "on", "codex": "on"},
        }})
    );
    assert_eq!(times.load(Ordering::SeqCst), 0);
    *answer.lock().unwrap() = Ok(vec![
        "claude.ai Google Drive: x - ! Needs authentication".into(),
    ]);
    t.look(true);
    settled(&t);
    *clock.lock().unwrap() += FRESH + 1.0;
    assert_eq!(t.reach()["links"]["google drive"]["claude"], json!("sign"));
    // (a link that was just added to a material: it is there at once, not after what was found is old)
    let wanted: Arc<Mutex<Services>> = Arc::default();
    let w = wanted.clone();
    let beside = h.join("beside");
    std::fs::create_dir(&beside).unwrap();
    let other = Tools::new(book(&beside, &[]), Arc::new(|| NOW), places(&h)).asking(
        Arc::new(|| Ok(vec![])),
        Arc::new(move || w.lock().unwrap().clone()),
    );
    assert_eq!(other.reach()["links"], json!({}));
    assert!(row(&other.view().unwrap(), "connector:slack").is_none());
    wanted.lock().unwrap().push(("slack", 1));
    assert_eq!(
        other.reach()["links"]["slack"]["id"],
        json!("connector:slack")
    );
    assert!(row(&other.view().unwrap(), "connector:slack").is_some());
    // (how many projects' material lies with it)
    let v = t.view().unwrap();
    assert_eq!(
        row(&v, "connector:google-drive").unwrap()["needs"],
        json!(2)
    );
}
