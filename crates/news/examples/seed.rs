//! Fills a record and a state folder with made-up news, to look at the page with:
//!
//! ```text
//! cargo run -p sturnus-news --example seed -- RECORD STATE_DIR
//! ```
//!
//! RECORD is the sessions' record to write into (made where it is not), STATE_DIR the deck's state folder whose
//! `news/img` takes the pictures (give the folder RECORD lies in: the deck looks for the pictures beside its record).
//! Two newsletters (one in Chinese, daily, by Claude Code's own search; one in English, weekly, by a search service),
//! a dozen issues, items with pictures and without (small pictures made here), ratings, sites blocked and liked, what
//! the ratings taught, one issue that failed and one being made (in a deck run with `STURNUS_DRY`, which shows the
//! record as it finds it; another deck says it was stopped in the middle). A title of 200 unbroken characters is among
//! the items. Sending is set on both (the Chinese one by email and SMS as soon as an issue is made by the clock, the
//! link back on; the English one by email, by hand only), with what each send service sends from; the newest issues
//! were sent (one to all, one partly with a recipient refused and the SMS failed, one skipped past the hour's bound),
//! and a test went out. No key or account is set: the seed writes the record and the pictures, not the secrets.
//! Everything in it is invented: names, sites (`.example`), addresses (`mail.example`), numbers (`+1 202 555 01xx`),
//! words.
//!
//! The plugin begins off: switch it on in the trial deck's settings (`{"plugins": {"news": {"on": true}}}`).

use std::path::PathBuf;
use std::sync::Arc;

use serde_json::{Value, json};
use sturnus_news::letter::{self, Learned, Letter, Sending, Way};
use sturnus_news::make::{Cand, FeedRead, Looked};
use sturnus_news::rate::Rating;
use sturnus_news::store::{self, Issue, Item};

/// A PNG of W by H, each pixel as F gives it: no compression (stored blocks), so that no library is needed.
fn png(w: u32, h: u32, f: impl Fn(u32, u32) -> [u8; 3]) -> Vec<u8> {
    fn crc(bytes: &[u8]) -> u32 {
        let mut c = 0xffff_ffffu32;
        for b in bytes {
            c ^= *b as u32;
            for _ in 0..8 {
                c = if c & 1 != 0 {
                    0xedb8_8320 ^ (c >> 1)
                } else {
                    c >> 1
                };
            }
        }
        !c
    }
    let chunk = |kind: &[u8], data: &[u8]| -> Vec<u8> {
        let mut out = (data.len() as u32).to_be_bytes().to_vec();
        let mut body = kind.to_vec();
        body.extend_from_slice(data);
        out.extend_from_slice(&body);
        out.extend_from_slice(&crc(&body).to_be_bytes());
        out
    };
    let mut raw = vec![];
    for y in 0..h {
        raw.push(0);
        for x in 0..w {
            raw.extend_from_slice(&f(x, y));
        }
    }
    let mut z = vec![0x78, 0x01];
    let blocks: Vec<&[u8]> = raw.chunks(65535).collect();
    for (i, b) in blocks.iter().enumerate() {
        z.push(if i + 1 == blocks.len() { 1 } else { 0 });
        z.extend_from_slice(&(b.len() as u16).to_le_bytes());
        z.extend_from_slice(&(!(b.len() as u16)).to_le_bytes());
        z.extend_from_slice(b);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for x in &raw {
        a = (a + *x as u32) % 65521;
        b = (b + a) % 65521;
    }
    z.extend_from_slice(&((b << 16) | a).to_be_bytes());
    let mut ihdr = w.to_be_bytes().to_vec();
    ihdr.extend_from_slice(&h.to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    out.extend(chunk(b"IHDR", &ihdr));
    out.extend(chunk(b"IDAT", &z));
    out.extend(chunk(b"IEND", &[]));
    out
}

/// A quiet picture of two tints, by K: a soft diagonal and a few bands.
fn picture(k: usize) -> Vec<u8> {
    let tints = [
        ([92, 112, 140], [196, 206, 222]),
        ([120, 100, 86], [222, 208, 194]),
        ([86, 120, 104], [196, 220, 208]),
        ([110, 96, 132], [214, 204, 226]),
        ([128, 118, 84], [226, 220, 196]),
        ([84, 110, 126], [194, 214, 226]),
    ];
    let (a, b) = tints[k % tints.len()];
    let (w, h) = (320u32, 180u32);
    png(w, h, move |x, y| {
        let t = (x as f32 / w as f32 * 0.7 + y as f32 / h as f32 * 0.3).min(1.0);
        let band = if ((x + y * 2 + k as u32 * 37) / 40).is_multiple_of(5) {
            0.92
        } else {
            1.0
        };
        let mix = |i: usize| ((a[i] as f32 * (1.0 - t) + b[i] as f32 * t) * band) as u8;
        [mix(0), mix(1), mix(2)]
    })
}

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [record, state] = args.as_slice() else {
        eprintln!("usage: cargo run -p sturnus-news --example seed -- RECORD STATE_DIR");
        std::process::exit(2);
    };
    let record = PathBuf::from(record);
    let state = PathBuf::from(state);
    let book = Arc::new(sturnus_store::Book::new(Some(&record))?);
    store::make_tables(&book)?;
    let img = sturnus_news::fetch::img_dir(&state.join(sturnus_news::NEWS));
    let now = sturnus_base::now();
    let day = 86400.0;
    let topic = |id: &str, name: &str, want: &str, weight: i64| letter::Topic {
        id: id.into(),
        name: name.into(),
        want: want.into(),
        words: vec![],
        deck_words: vec![],
        deck_for: String::new(),
        feeds: vec![],
        on: true,
        weight,
    };
    let source = |url: &str, name: &str| letter::FeedAt {
        url: url.into(),
        name: name.into(),
    };
    // ---------- the newsletters ----------
    let zh = Letter {
        id: "l-5eed0001".into(),
        name: "每日 AI 与开发工具".into(),
        lang: "zh".into(),
        when: letter::When::Day { at: 7 * 60 + 30 },
        paused: false,
        size: 8,
        source: "claude".into(),
        topics: vec![
            topic("t-5eed0011", "大模型", "新模型、评测和用法，少一点营销", 1),
            topic("t-5eed0012", "开发工具", "编辑器、终端、代码助手的新版本和新功能", 0),
            letter::Topic {
                feeds: vec![
                    source("https://launches.example/feed.xml", "新品发布"),
                    source("https://makers.example/rss", "独立开发者论坛"),
                    source("https://quiet.example/atom.xml", "一个最近没回答的网站"),
                ],
                ..topic("t-5eed0013", "开源项目", "值得试一试的新项目", 0)
            },
            topic("t-5eed0014", "芯片与硬件", "", -1),
        ],
        wish: "讲清楚原理，别炒作；融资新闻不要；论文一天最多一篇。".into(),
        blocked: vec!["clickbait.example".into()],
        learned: Learned {
            since: 0.0,
            text: "你喜欢讲清楚怎么做出来的长文和一手来源（项目主页、作者博客），不喜欢转载汇总和只有标题的快讯。开发工具类给得再多一点，硬件类保持少量。摘要里多写具体数字和版本号。".into(),
            at: now - 2.0 * day,
            from: 23,
        },
        learned_before: Some(Learned {
            since: 0.0,
            text: "多一些开发工具，少一些泛泛的行业评论。".into(),
            at: now - 9.0 * day,
            from: 9,
        }),
        made: now - 20.0 * day,
        send: Sending {
            email: Way {
                service: "resend".into(),
                to: vec![
                    "reader.one@mail.example".into(),
                    "reader.two@mail.example".into(),
                ],
            },
            sms: Way {
                service: "twilio".into(),
                to: vec!["+12025550142".into()],
            },
            when: "clock".into(),
            link: true,
            at: now - 12.0 * day,
        },
        rest: Default::default(),
    };
    let en = Letter {
        id: "l-5eed0002".into(),
        name: "Rust & Systems Weekly".into(),
        lang: "en".into(),
        when: letter::When::Week {
            days: vec![1, 4],
            at: 8 * 60,
        },
        paused: false,
        size: 6,
        source: "brave".into(),
        topics: vec![
            letter::Topic {
                words: vec!["rust release notes".into(), "rustc compiler changes".into()],
                ..topic(
                    "t-5eed0021",
                    "Rust releases",
                    "what changed and what breaks",
                    1,
                )
            },
            letter::Topic {
                deck_words: vec!["new database engine benchmark".into()],
                deck_for: letter::words_key("Databases", "storage engines and query planners"),
                ..topic(
                    "t-5eed0022",
                    "Databases",
                    "storage engines and query planners",
                    0,
                )
            },
            topic("t-5eed0023", "Compilers", "", 0),
        ],
        wish: "Explain the mechanism; skip the hype.".into(),
        blocked: vec![],
        learned: Learned::default(),
        learned_before: None,
        made: now - 16.0 * day,
        send: Sending {
            email: Way {
                service: "postmark".into(),
                to: vec!["reader.three@mail.example".into()],
            },
            when: "hand".into(),
            ..Sending::default()
        },
        rest: Default::default(),
    };
    for l in [&zh, &en] {
        store::letter_drop(&book, &l.id)?;
        store::letter_put(&book, l)?;
    }
    // ---------- the issues ----------
    let sites = [
        ("lab.example", "Lab Notes"),
        ("devtools.example", "DevTools Daily"),
        ("opensource.example", "Open Source Weekly"),
        ("chips.example", "Chips & Boards"),
        ("research.example", "Research Digest"),
        ("blog.example", "A Maker's Blog"),
    ];
    let zh_items = [
        (
            "Quokka 编辑器 3.0 发布：补全改由本地小模型完成",
            "新版把补全从云端换成了在本机跑的小模型，延迟从 300 毫秒降到 40 毫秒左右；作者在博客里讲了怎样把模型压到 1.2 GB。",
            "对每天在编辑器里写代码的人，补全不再依赖网络，也不把代码发出去。",
        ),
        (
            "一个评测集说明：长上下文模型在 20 万字之后开始漏信息",
            "研究者在 50 份长文档里埋入问题，发现多数模型在 20 万字以后准确率明显下降，并给出了一个简单的复现脚本。",
            "选模型时，长上下文的标称长度不等于可用长度。",
        ),
        (
            "Larkspur 终端加入分屏录制，可以把一次会话回放成文字",
            "终端新增录制功能，回放时按命令分段，并能导出成 Markdown，方便写复盘。",
            "适合要记录调试过程、写复盘的人。",
        ),
        (
            "开源项目 Tern：用 2000 行代码讲清楚一个向量数据库",
            "作者把索引、写入和查询拆成三个小模块，每个模块附测试和讲解，适合读源码学习。",
            "想弄懂向量检索怎么工作的，可以从这里读起。",
        ),
        (
            "某开源 Agent 框架把工具调用改成显式授权",
            "每次调用文件和网络工具前都要用户确认一次，可以按目录和域名放行。",
            "让 agent 动手之前先问一句，减少误操作。",
        ),
        (
            "一块 40 美元的开发板跑起了 7B 模型（很慢）",
            "作者用量化和内存映射在小板子上跑通了推理，每秒约 1 个词，适合做离线实验。",
            "说明边缘设备跑模型的下限在哪里。",
        ),
        (
            "代码助手的新指标：改动被保留下来的比例",
            "一篇文章提出用「一周后仍保留的改动比例」衡量代码助手，而不是只看接受率。",
            "比接受率更接近真实价值。",
        ),
        (
            "Hedgehog CI 支持按改动文件只跑相关测试",
            "CI 会根据依赖图挑出受影响的测试，平均省下 60% 的时间。",
            "大仓库里等测试的时间能少一大半。",
        ),
    ];
    let en_items = [
        (
            "Rust 1.98 stabilises async closures in traits",
            "The release lets traits declare async closures directly; the post walks through what changed in the trait solver to make it sound.",
            "Removes a common workaround in async libraries.",
        ),
        (
            "A storage engine that keeps its index in the log",
            "The authors merge the write-ahead log and the index into one structure and show where it wins and loses against an LSM tree.",
            "A clear look at a design trade-off most engines make silently.",
        ),
        (
            "Why our compiler's incremental builds got 3x faster",
            "A team describes caching the results of name resolution per module, with the cases where the cache goes stale.",
            "Concrete numbers and the failure cases, not just the headline.",
        ),
        (
            "Query planners and the cost of a wrong estimate",
            "A long read on how a single bad cardinality estimate cascades, with three real plans.",
            "Helps read EXPLAIN output with a sharper eye.",
        ),
        (
            "rustc's new borrow checker passes the full test suite",
            "The new checker now accepts every program the old one did, and some it rejected; it is not on by default yet.",
            "Fewer lifetime workarounds once it ships.",
        ),
        (
            "A tiny SQL engine written as a teaching tool",
            "Under 3,000 lines, each stage of the pipeline in a file of its own, with exercises.",
            "Good weekend reading for anyone curious about databases.",
        ),
    ];
    let mut k_pic = 0;
    let mut item_n = 0;
    let mut add_issue = |l: &Letter,
                         n: i64,
                         begun: f64,
                         state: &str,
                         list: &[(&str, &str, &str)],
                         take: usize|
     -> anyhow::Result<Vec<Item>> {
        let id = format!("i-5eed{}{:05}", &l.id[9..], n);
        let until = sturnus_news::make::day_text(begun);
        let i = Issue {
            id: id.clone(),
            letter: l.id.clone(),
            by: if n % 4 == 0 {
                "hand".into()
            } else {
                "clock".into()
            },
            slot: until.clone(),
            state: "making".into(),
            begun,
            since: sturnus_news::make::day_text(
                begun - if l.lang == "zh" { 0.0 } else { 3.0 * day },
            ),
            until: until.clone(),
            steps: json!({"step": "begin", "counts": {}}),
            ..Issue::default()
        };
        book.tx(|c| {
            c.execute("DELETE FROM nw_items WHERE issue = ?", [&id])?;
            c.execute("DELETE FROM nw_issues WHERE id = ?", [&id])?;
            Ok(())
        })?;
        store::issue_begin(&book, &i)?;
        let mut items = vec![];
        if state == "done" {
            for (pos, (title, summary, why)) in
                list.iter().cycle().skip(n as usize).take(take).enumerate()
            {
                let t = &l.topics[pos % l.topics.len()];
                let (host, site) = sites[(pos + n as usize) % sites.len()];
                let image = if pos % 3 == 2 {
                    String::new()
                } else {
                    k_pic += 1;
                    sturnus_news::fetch::keep(&img, "png", &picture(k_pic))?
                };
                item_n += 1;
                items.push(Item {
                    id: format!("m-5eed{item_n:08}"),
                    issue: id.clone(),
                    letter: l.id.clone(),
                    pos: pos as i64,
                    topic: t.id.clone(),
                    topic_name: t.name.clone(),
                    title: title.to_string(),
                    summary: summary.to_string(),
                    why: why.to_string(),
                    url: format!("https://{host}/{n}/{pos}"),
                    host: host.into(),
                    site: site.into(),
                    when: sturnus_news::make::day_text(begun - day * (pos % 2) as f64),
                    image_url: if image.is_empty() {
                        String::new()
                    } else {
                        format!("https://img.{host}/{n}/{pos}.png")
                    },
                    image,
                    checked: pos % 5 != 4,
                    at: begun + 60.0,
                });
            }
            let lead = if l.lang == "zh" {
                "今天最值得看的是编辑器把补全搬到本机这件事：快、离线、不外发代码。另外一个长上下文评测提醒我们，标称长度和可用长度差得不少。"
            } else {
                "The release this week removes a long-standing async workaround, and two pieces on storage engines are worth the time: one on a merged log and index, one on what a wrong estimate costs a planner."
            };
            let title = if l.lang == "zh" {
                format!("补全搬回本机 · 第 {n} 期")
            } else {
                format!("Async closures land · No. {n}")
            };
            // (what the issue looked through: the Chinese newsletter has three fixed sources, one of which did not answer)
            let feeds: Vec<FeedRead> = l
                .topics
                .iter()
                .flat_map(|t| t.feeds.iter().map(move |f| (t, f)))
                .enumerate()
                .map(|(k, (t, f))| FeedRead {
                    topic: t.name.clone(),
                    site: k,
                    name: f.name.clone(),
                    read: 50,
                    fresh: 21 - 9 * k,
                    wide: false,
                    used: 8 - 3 * k,
                    taken: 2 - k,
                    fault: (k == 2).then(|| {
                        (
                            "网站太久没有回答".to_string(),
                            "the site took too long to answer".to_string(),
                        )
                    }),
                })
                .map(|f| {
                    if f.fault.is_some() {
                        FeedRead {
                            topic: f.topic,
                            name: f.name,
                            fault: f.fault,
                            ..FeedRead::default()
                        }
                    } else {
                        f
                    }
                })
                .collect();
            let others = (0..12)
                .map(|k| {
                    let (host, _) = sites[k % sites.len()];
                    let (t, _, _) = list[(k + 3) % list.len()];
                    Cand {
                        find: sturnus_news::search::Find {
                            title: format!("{t} ({})", k + 1),
                            url: format!("https://{host}/left/{n}/{k}"),
                            text: String::new(),
                            when: sturnus_news::make::day_text(begun),
                            image: String::new(),
                            site: String::new(),
                        },
                        host: host.into(),
                        via: if k < 5 && l.lang == "zh" {
                            "新品发布".into()
                        } else {
                            String::new()
                        },
                        ..Cand::default()
                    }
                })
                .collect();
            let looked = Looked {
                feeds,
                search: 24,
                again: vec![],
                size: l.size,
                given: items.len() + 12,
                taken: items.len(),
                left: if l.lang == "zh" {
                    "其余的多是同一件事的转载，或者只有标题、没有说清楚做了什么。".into()
                } else {
                    "The rest repeat the same release or say too little of what changed.".into()
                },
                others,
            };
            let done = Issue {
                state: "done".into(),
                ended: begun + 95.0,
                title,
                lead: lead.into(),
                took: json!({"searches": 4 + n % 3, "calls": 2, "pages": 24 + n, "pictures": items.iter().filter(|x| !x.image.is_empty()).count(),
                             "secs": 80.0 + n as f64, "ratings": (n * 3).min(23), "learned_at": l.learned.at, "candidates": items.len() + 12,
                             "looked": looked.json()}),
                ..i.clone()
            };
            store::issue_done(&book, &done, &items, &[])?;
        } else if state == "failed" {
            store::issue_end(
                &book,
                &id,
                "failed",
                begun + 40.0,
                &(
                    "Claude Code 的搜索没有回答：Claude Code 的登录过期了，在终端里开一次 claude 就会刷新".into(),
                    "Claude Code's search gave no answer: its sign-in has expired; start claude once in a terminal to refresh it".into(),
                ),
                &json!({"searches": 1, "searches_failed": 1, "calls": 1, "secs": 40.0}),
            )?;
        } else {
            store::issue_steps(
                &book,
                &id,
                &json!({"step": "links", "counts": {"topics": [4, 4], "candidates": 31, "links": [12, 31]}}),
            )?;
        }
        Ok(items)
    };
    let mut rated: Vec<Item> = vec![];
    // (the Chinese one: eight issues made, one failed, one being made today)
    for n in 1..=8 {
        let begun = now - (10 - n) as f64 * day - 3600.0;
        rated.extend(add_issue(&zh, n, begun, "done", &zh_items, 8)?);
    }
    add_issue(&zh, 9, now - day - 1800.0, "failed", &[], 0)?;
    add_issue(&zh, 10, now - 120.0, "making", &[], 0)?;
    // (the English one: four issues; the newest with a title of 200 unbroken characters)
    let mut last_en = vec![];
    for n in 1..=4 {
        let begun = now - (14 - 3 * n) as f64 * day - 7200.0;
        last_en = add_issue(&en, n, begun, "done", &en_items, 6)?;
    }
    if let Some(x) = last_en.get(1) {
        book.tx(|c| {
            c.execute(
                "UPDATE nw_items SET title = ? WHERE id = ?",
                rusqlite::params![format!("Unbroken{}", "W".repeat(192)), x.id],
            )?;
            Ok(())
        })?;
    }
    // ---------- ratings: 赞 and 踩, scores, lines of why ----------
    let whys = [
        "讲得清楚",
        "",
        "只是转载",
        "数字很具体",
        "标题党",
        "",
        "正好需要",
    ];
    for (k, x) in rated
        .iter()
        .enumerate()
        .filter(|(k, _)| k % 2 == 0)
        .take(26)
    {
        let (thumb, score) = match k % 7 {
            0 | 3 | 6 => (1, if k % 3 == 0 { 5 } else { 0 }),
            2 | 4 => (-1, if k % 4 == 0 { 2 } else { 0 }),
            _ => (0, 3 + (k % 2) as i64),
        };
        store::rating_put(
            &book,
            &Rating {
                item: x.id.clone(),
                letter: x.letter.clone(),
                topic: x.topic.clone(),
                host: x.host.clone(),
                thumb,
                score,
                why: whys[k % whys.len()].to_string(),
                at: x.at + 3600.0,
                ..Rating::default()
            },
        )?;
    }
    // ---------- sending: what each service sends from, and what became of the newest issues' sendings ----------
    for (id, from) in [
        ("resend", "每日资讯 <news@mail.example>"),
        ("postmark", "news@mail.example"),
        ("twilio", "+12025550123"),
    ] {
        store::meta_set(&book, &format!("send_from:{id}"), &json!(from))?;
    }
    let issue_id = |l: &Letter, n: i64| format!("i-5eed{}{:05}", &l.id[9..], n);
    let ok = |to: &str| json!({"to": to, "ok": true, "status": 200, "tries": 1, "why": null});
    let no = |to: &str, status: u16, zh: &str, en: &str, tries: u8| json!({"to": to, "ok": false, "status": status, "tries": tries, "why": [zh, en]});
    let (r1, r2, n1) = (
        "reader.one@mail.example",
        "reader.two@mail.example",
        "+12025550142",
    );
    let row = |id: &str,
               l: &Letter,
               n: i64,
               kind: &str,
               (service, name): (&str, &str),
               by: &str,
               state: &str,
               begun: f64,
               results: Value,
               why: Option<(&str, &str)>| store::Sent {
        id: id.into(),
        letter: l.id.clone(),
        issue: if n > 0 { issue_id(l, n) } else { String::new() },
        kind: kind.into(),
        service: service.into(),
        name: name.into(),
        by: by.into(),
        state: state.into(),
        begun,
        ended: begun + 3.0,
        count: results.as_array().map_or(0, |a| a.len() as i64),
        results,
        why: why.map(|(zh, en)| (zh.to_string(), en.to_string())),
    };
    let at = |n: i64| now - (10 - n) as f64 * day - 3600.0 + 100.0;
    let resend = ("resend", "Resend");
    let twilio = ("twilio", "Twilio");
    let rows = vec![
        // (the newest issue made: sent to all, by the clock)
        row(
            "s-5eed00000001",
            &zh,
            8,
            "email",
            resend,
            "clock",
            "sent",
            at(8),
            json!([ok(r1), ok(r2)]),
            None,
        ),
        row(
            "s-5eed00000002",
            &zh,
            8,
            "sms",
            twilio,
            "clock",
            "sent",
            at(8),
            json!([ok(n1)]),
            None,
        ),
        // (the one before: one reader refused by the service, and the SMS not taken; then sent again by hand)
        row(
            "s-5eed00000003",
            &zh,
            7,
            "email",
            resend,
            "clock",
            "partly",
            at(7),
            json!([
                ok(r1),
                no(
                    r2,
                    422,
                    "Resend 回答 422：收件地址不对",
                    "Resend answered 422: the recipient's address is not right",
                    1
                )
            ]),
            Some((
                "2 个里交出去 1 个；没交出去的：Resend 回答 422：收件地址不对",
                "1 of 2 handed over; of the rest: Resend answered 422: the recipient's address is not right",
            )),
        ),
        row(
            "s-5eed00000004",
            &zh,
            7,
            "sms",
            twilio,
            "clock",
            "failed",
            at(7),
            json!([no(
                n1,
                401,
                "Twilio 拒绝了（401），看看密钥和账号对不对",
                "Twilio refused (401): are the key and the account right?",
                1
            )]),
            Some((
                "Twilio 拒绝了（401），看看密钥和账号对不对",
                "Twilio refused (401): are the key and the account right?",
            )),
        ),
        row(
            "s-5eed00000005",
            &zh,
            7,
            "email",
            resend,
            "hand",
            "sent",
            at(7) + 3.0 * 3600.0,
            json!([ok(r1), ok(r2)]),
            None,
        ),
        // (one past the hour's bound: kept as skipped, with why)
        row(
            "s-5eed00000006",
            &zh,
            6,
            "email",
            resend,
            "clock",
            "skipped",
            at(6),
            json!([]),
            Some((
                "这一小时已经发了 4 次（最多 4 次）：这一期没有按时发，可以点「发送这一期」",
                "4 sendings this hour already (4 at most): this issue was not sent by the clock; “Send this issue” sends it",
            )),
        ),
        // (a test, a while ago)
        row(
            "s-5eed00000007",
            &zh,
            0,
            "email",
            resend,
            "test",
            "sent",
            now - 12.0 * day,
            json!([ok(r1), ok(r2)]),
            None,
        ),
        row(
            "s-5eed00000008",
            &en,
            4,
            "email",
            ("postmark", "Postmark"),
            "hand",
            "maybe",
            now - 2.0 * day - 7000.0,
            // (a connection was made and no answer came: it may have been taken, and the page says so)
            json!([{"to": "reader.three@mail.example", "ok": false, "status": 0, "tries": 1, "maybe": true,
                    "why": ["Postmark：20 秒里没有回答。它可能已经收下了；不会再发",
                            "Postmark: no answer in 20 seconds; it may have taken the message; it is not sent again"]}]),
            Some((
                "Postmark：20 秒里没有回答。它可能已经收下了；不会再发",
                "Postmark: no answer in 20 seconds; it may have taken the message; it is not sent again",
            )),
        ),
    ];
    // (the one skipped was for two recipients, as the others)
    let mut rows = rows;
    rows[5].count = 2;
    book.tx(|c| {
        c.execute("DELETE FROM nw_sent WHERE id LIKE 's-5eed%'", [])?;
        Ok(())
    })?;
    store::sent_begin(&book, &rows, false)?;
    let v: Value = json!({"record": record, "pictures": img, "letters": [zh.id, en.id]});
    println!("{v}");
    eprintln!(
        "made: 2 newsletters, 14 issues, 8 sendings, pictures in {}. Switch the plugin on in the trial deck's settings: {{\"plugins\": {{\"news\": {{\"on\": true}}}}}}; run that deck with STURNUS_DRY=1 to see the issue being made (and so that nothing is sent).",
        img.display()
    );
    Ok(())
}
