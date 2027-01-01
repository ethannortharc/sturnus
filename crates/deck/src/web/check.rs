//! The access check (brief 83): how the deck is being used right now, and what in that might let its content out.
//!
//! What is known is gathered first (`Facts`), and judged by a function of nothing else (`judge`), so that every
//! sentence is tested with no Tailscale and no disk. What could not be looked at is `Level::Unknown`: never in order.
//! The page adds what only a browser knows of itself (`web/check.js`), and `there.sh` looks at what neither may see.

use std::path::Path;
use std::sync::{Arc, LazyLock, Mutex};

use regex::Regex;
use serde_json::{Value, json};
use sturnus_base::run::{Run, which};
use sturnus_base::{now, py, tx};

use super::gate::signed;
use super::req::Req;
use super::{Answer, Route};
use crate::access::{Access, DAY, Use};
use crate::config::Config;
use crate::pages::{Serve, Served};
use crate::summaries::voice;
use crate::tailnet::{Peer, Tailnet, by_https, https_url, tailnet_urls, wanted};

/// How a thing that was looked at stands, the worst first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    /// Content may be going out now.
    Bad,
    /// To be looked at.
    Warn,
    /// It could not be looked at.
    Unknown,
    /// Worth knowing, nothing wrong.
    Info,
    Ok,
}

impl Level {
    pub fn word(self) -> &'static str {
        match self {
            Level::Bad => "bad",
            Level::Warn => "warn",
            Level::Unknown => "unknown",
            Level::Info => "info",
            Level::Ok => "ok",
        }
    }
}

/// One thing that was looked at: what it is, how it stands in a line, and more of it (why, and what to do).
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub id: &'static str,
    pub level: Level,
    pub name: String,
    pub short: String,
    pub say: String,
    /// (`drop`: the sign-ins that may go, by their keys)
    pub drop: Vec<String>,
}

fn item(id: &'static str, level: Level, name: (&str, &str), short: String, say: String) -> Item {
    Item {
        id,
        level,
        name: tx(name.0, name.1).to_string(),
        short,
        say,
        drop: Vec::new(),
    }
}

/// A sentence in the language of whoever asks.
fn said(zh: impl AsRef<str>, en: impl AsRef<str>) -> String {
    tx(zh.as_ref(), en.as_ref()).to_string()
}

/// How a request came in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    Here,
    Https,
    Plain,
}

/// What this machine is to its tailnet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Net {
    /// It is to have none, or there is no Tailscale.
    Off,
    /// Tailscale is there and did not answer.
    Silent,
    On,
}

/// The certificate the deck's https address shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cert {
    pub issuer: String,
    /// Until when it holds.
    pub until: f64,
    /// Its SHA-256, as a browser shows it.
    pub print: String,
}

/// Everything the deck knows of how it is being used.
#[derive(Clone, Debug)]
pub struct Facts {
    pub now: f64,
    pub way: Way,
    pub net: Net,
    /// The device the request came from.
    pub from: Option<Peer>,
    /// What a proxy in between left on the request: the names of the headers.
    pub middle: Vec<String>,
    /// Whether the deck has an https address, and its certificate where that could be had.
    pub https: bool,
    pub cert: Option<Cert>,
    /// What `tailscale serve` hands on; none when it could not be asked.
    pub serve: Option<Value>,
    pub host: String,
    pub port: i64,
    /// This machine's own names and addresses.
    pub mine: Vec<String>,
    /// Who is signed in, this browser too.
    pub uses: Vec<Use>,
    /// Since when the use of a sign-in is written down.
    pub since: f64,
    /// Wrong tokens and codes tried in the last day.
    pub wrong: usize,
    /// Files with keys in them that another account of this machine can read; none where that could not be looked at.
    pub loose: Option<Vec<String>>,
    /// Whether this machine's disk is encrypted; none where that is not known.
    pub disk: Option<bool>,
    /// What the settings send out as text or sound: what, and the host it goes to.
    pub sends: Vec<((&'static str, &'static str), String)>,
}

/// (Tailscale renews its certificates when a third of their time is left: less than this, and it did not)
const CERT_LOW: f64 = 14.0;

/// What leads to the deck of what `tailscale serve` hands on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Leads {
    /// From the whole internet (Funnel), by the web: with the look at who it is.
    pub funnel: bool,
    /// As raw bytes, past the look at who it is.
    pub raw: bool,
    /// Both: the whole internet, past the look at who it is.
    pub raw_funnel: bool,
    /// How many other addresses of this machine are open to the internet.
    pub others: usize,
}

static TARGET: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:[a-z+]+://)?(\[[0-9a-fA-F:.]+\]|[^:/\[\]]+):([0-9]{1,5})(?:/.*)?$").unwrap()
});

/// Whether HOST is this machine alone.
fn loopback(host: &str) -> bool {
    host.starts_with("127.") || ["localhost", "::1"].contains(&host)
}

/// Whether what TARGET names (`http://127.0.0.1:7788`, `localhost:7788`) is this deck, that listens at HOST and at the
/// addresses MINE. (What another program answers at the other kind of loopback address is not the deck's.)
fn is_deck(target: &str, host: &str, port: i64, mine: &[String]) -> bool {
    let Some(m) = TARGET.captures(target.trim()) else {
        return false;
    };
    let to = m[1]
        .trim_matches(|c| c == '[' || c == ']')
        .trim_end_matches('.')
        .to_lowercase();
    let all = ["0.0.0.0", "::", ""].contains(&host);
    // (`localhost` is one of these two, and is the deck where it listens at that)
    let near = all || ["127.0.0.1", "::1"].contains(&host);
    m[2].parse::<i64>() == Ok(port)
        && (to == host
            || (to == "localhost" && near)
            || (["0.0.0.0", "::"].contains(&to.as_str()) && near)
            || (all && loopback(&to))
            || mine.contains(&to))
}

/// What of `tailscale serve`'s settings leads to the deck, that listens at HOST and PORT: in all of its layers, a `serve`
/// that runs in some terminal and the machine's services too. (A service has a name and ports of its own: what is open
/// of the machine's says nothing of it, nor the other way round.)
pub fn leads(serve: &Value, host: &str, port: i64, mine: &[String]) -> Leads {
    let mut out = Leads::default();
    let table = |v: &Value, key: &str| {
        let t = v.get(key).and_then(Value::as_object).cloned();
        t.unwrap_or_default()
    };
    let mut machine = vec![serve.clone()];
    machine.extend(table(serve, "Foreground").into_iter().map(|x| x.1));
    let mut names = vec![machine];
    names.extend(table(serve, "Services").into_iter().map(|x| vec![x.1]));
    for layers in &names {
        // (the ports that lead to the deck as raw bytes, and the addresses that do as a web server)
        let (mut raw, mut web) = (Vec::new(), Vec::new());
        for layer in layers {
            for (q, t) in table(layer, "TCP") {
                let at = t.get("TCPForward").and_then(Value::as_str).unwrap_or("");
                if is_deck(at, host, port, mine) {
                    raw.push(q);
                }
            }
            for (at, w) in table(layer, "Web") {
                if table(&w, "Handlers").values().any(|h| {
                    let to = h.get("Proxy").and_then(Value::as_str).unwrap_or("");
                    is_deck(to, host, port, mine)
                }) {
                    web.push(at.to_lowercase());
                }
            }
        }
        out.raw |= !raw.is_empty();
        let mut others = std::collections::BTreeSet::new();
        for (at, _) in layers
            .iter()
            .flat_map(|l| table(l, "AllowFunnel"))
            .filter(|(_, on)| py::truthy(on))
        {
            let at = at.to_lowercase();
            let q = at.rsplit(':').next().unwrap_or("").to_string();
            if web.contains(&at) {
                out.funnel = true;
            } else if raw.contains(&q) {
                out.raw_funnel = true;
            } else {
                others.insert(at);
            }
        }
        out.others += others.len();
    }
    out
}

/// What the headers of a request say of a proxy it went through. Tailscale's own way in puts none of these on, and what
/// it does put on (`X-Forwarded-*`) it writes itself.
pub fn middle(req: &Req) -> Vec<String> {
    let mut out = Vec::new();
    for (name, value) in &req.headers {
        let n = name.to_lowercase();
        let marks = [
            "via",
            "forwarded",
            "proxy-connection",
            "proxy-authorization",
            "x-bluecoat-via",
            "x-iwproxy-via",
            "x-authenticated-user",
        ];
        if !value.trim().is_empty()
            && (marks.contains(&n.as_str())
                || n.starts_with("x-zscaler")
                || n.starts_with("x-proxy"))
            && !out.iter().any(|o: &String| o.eq_ignore_ascii_case(name))
        {
            out.push(name.clone());
        }
    }
    out
}

/// The facts judged: each thing that was looked at, the worst first.
pub fn judge(f: &Facts) -> Vec<Item> {
    let mut out = vec![line(f)];
    if !f.middle.is_empty() {
        // (what is said of the line holds only where nothing stands in it)
        out.retain(|i| i.level != Level::Ok);
        let names = f.middle.join(", ");
        out.push(item(
            "middle",
            Level::Bad,
            ("中间的代理", "In between"),
            said("有别的程序经手了这次访问", "Another program handles this visit"),
            said(
                format!("请求上带着代理留下的标记（{names}）。能在 https 里加上它的，也看得到页面的全部内容：那台电脑上的安全软件、抓包工具，或者一个浏览器扩展。先别在这里看要紧的内容，用下面的命令查是哪一个。"),
                format!("The request carries what a proxy leaves on it ({names}). Whatever can add that within https also sees everything on the page: security software or a capture tool on that computer, or a browser extension. Read nothing that matters here until the command below has shown which."),
            ),
        ));
    }
    out.extend(cert(f));
    out.push(open(f));
    out.extend(signed_in(f));
    if f.wrong >= 3 {
        out.push(item(
            "tries",
            Level::Warn,
            ("登录试错", "Wrong sign-ins"),
            said(
                format!("最近一天至少有 {} 次令牌或登录码不对", f.wrong),
                format!("At least {} wrong tokens or codes in the last day", f.wrong),
            ),
            said(
                "不是你自己打错的，就是你的某台设备上有别的东西在试。试错 8 次，那台设备 10 分钟内不能再试。",
                "If it was not you who mistyped, something on one of your devices is trying. After eight wrong ones a device has to wait ten minutes.",
            ),
        ));
    }
    out.push(kept_here(f));
    if !f.sends.is_empty() {
        let zh: Vec<String> = f
            .sends
            .iter()
            .map(|(w, h)| format!("{}发给 {h}", w.0))
            .collect();
        let en: Vec<String> = f
            .sends
            .iter()
            .map(|(w, h)| format!("{} to {h}", w.1))
            .collect();
        out.push(item(
            "sends",
            Level::Info,
            ("发到别处的内容", "Sent elsewhere"),
            said(
                format!("{} 项会发到外面的服务", f.sends.len()),
                match f.sends.len() {
                    1 => "One thing goes to an outside service".into(),
                    n => format!("{n} things go to outside services"),
                },
            ),
            said(
                format!("按你的设置：{}。会话本身发给 Claude、Codex 的不算在内；资讯、发布这些功能各自连哪些网站，见它们自己的设置。", zh.join("；")),
                format!(
                    "As you set it: {}. What the sessions themselves send to Claude and Codex is not counted, and which sites News or Publish go to is in their own settings.",
                    en.join("; ")
                ),
            ),
        ));
    }
    out.sort_by_key(|i| i.level);
    out
}

/// Whether the deck listens at one address of the machine's and not at its own alone.
fn by_name(f: &Facts) -> bool {
    !loopback(&f.host)
}

fn line(f: &Facts) -> Item {
    let name = ("连接", "Line");
    match f.way {
        Way::Here => item(
            "line",
            Level::Ok,
            name,
            said(
                "就在这台机器上打开，不经过网络",
                "Opened on this machine itself, over no network",
            ),
            said(
                "请求只在这台机器里走，路上没有别人。（在别的电脑上用 ssh 转发过来打开的，从这里看也是这样：那台电脑上的事要在那边查。）",
                "What is asked and answered stays within this machine: nobody is on the way. (Opened from another computer by a forward of ssh, it looks the same from here: what is on that computer has to be looked at there.)",
            ),
        ),
        Way::Https => {
            let short = match f.from.as_ref().map(|p| (p.direct, p.relay.as_str())) {
                Some((true, _)) => said(
                    "https，两台设备直连",
                    "https, straight from device to device",
                ),
                Some((false, relay)) if !relay.is_empty() => said(
                    format!("https，经 Tailscale 的中转站（{relay}）"),
                    format!("https, by a Tailscale relay ({relay})"),
                ),
                _ => said("https，走 Tailscale", "https, over Tailscale"),
            };
            let known = (f.from.as_ref()).is_some_and(|p| p.direct || !p.relay.is_empty());
            let how = if known {
                String::new()
            } else {
                said(
                    "两台设备是直连还是经过中转站，这次没查到。",
                    " Whether the two devices are linked straight or by a relay is not known this time.",
                )
            };
            item(
                "line",
                if known { Level::Ok } else { Level::Unknown },
                name,
                short,
                said(
                    "内容出了这台机器就是加密的，到那个浏览器里才解开，外面还有 Tailscale 的一层。路上的网络和中转站只看得到两台设备在通信，看不到内容，也看不到网址。例外是那台电脑自己装了会解开 https 的软件，这要用下面的命令在那边查。",
                    "What leaves this machine is encrypted until it is in that browser, with Tailscale’s layer around it. The networks on the way, and a relay, see that two devices talk, not what is said and not the address. The exception is software on that computer that opens https: the command below looks for it there.",
                ) + &how,
            )
        }
        Way::Plain => item(
            "line",
            Level::Warn,
            name,
            said("没有用 https", "Not over https"),
            // (at every address of the machine it is at 127.0.0.1 too: `tailnet::at_loopback`)
            if by_name(f) && f.host != "0.0.0.0" {
                said(
                    "Tailscale 仍然给它加密，但浏览器把它当成不安全的页面，也没有证书能证明对面就是这台机器。设置里的 host 不是 127.0.0.1，所以开不了 https：改回 127.0.0.1，再运行一次 sturnus install，这个地址就会自己转到 https。",
                    "Tailscale still encrypts it, but the browser takes it for an unsafe page, and no certificate shows that this machine is at the other end. The setting host is not 127.0.0.1, so there can be no https: put 127.0.0.1 back and run sturnus install once more, and this address leads to the https one.",
                )
            } else {
                said(
                    "Tailscale 仍然给它加密，但浏览器把它当成不安全的页面，也没有证书能证明对面就是这台机器。在 Sturnus 的设置文件里写上 \"https\": true，再运行一次 sturnus install，这个地址就会自己转到 https。",
                    "Tailscale still encrypts it, but the browser takes it for an unsafe page, and no certificate shows that this machine is at the other end. Put \"https\": true into Sturnus’s settings file and run sturnus install once more: this address then leads to the https one.",
                )
            },
        ),
    }
}

fn cert(f: &Facts) -> Option<Item> {
    if !f.https || f.net == Net::Off {
        return None;
    }
    let name = ("证书", "Certificate");
    let Some(c) = &f.cert else {
        return Some(item(
            "cert",
            Level::Unknown,
            name,
            said(
                "没查到这台机器的 https 证书",
                "This machine’s https certificate could not be had",
            ),
            said(
                "从这台机器自己打开它的 https 地址，没有得到证书。Tailscale 没在运行、刚换了名字，或者正在换证书，都会这样；过一会儿再查一次。",
                "Opened from this machine itself, its https address showed no certificate. So it is when Tailscale is not running, has a new name, or is changing certificates: look again in a while.",
            ),
        ));
    };
    let days = ((c.until - f.now) / DAY).floor() as i64;
    let print = said(
        format!(
            "在浏览器地址栏里点开证书，SHA-256 指纹应该是 {}；不一样，就是中间有东西换了证书，它看得到内容。",
            c.print
        ),
        format!(
            "Open the certificate from the browser’s address bar: its SHA-256 fingerprint should be {}. If it is another, something in between put its own there, and sees the content.",
            c.print
        ),
    );
    if (c.until - f.now) / DAY < CERT_LOW {
        let short = if c.until < f.now {
            said("证书已经过期", "The certificate has run out")
        } else {
            said(
                format!("证书还有 {days} 天到期，没有自动续上"),
                format!("The certificate runs out in {days} days and was not renewed"),
            )
        };
        return Some(item(
            "cert",
            Level::Warn,
            name,
            short,
            said(
                format!(
                    "平时 Tailscale 会提前自己续。过期以后浏览器会拦住页面；这时别点「继续访问」，那样就分不清对面是不是这台机器了。{print}"
                ),
                format!(
                    "Tailscale usually renews it in good time. Once it has run out the browser stops the page; do not press on past that, as nothing would tell you then that it is this machine. {print}"
                ),
            ),
        ));
    }
    Some(item(
        "cert",
        Level::Ok,
        name,
        said(
            format!("{} 签发，还有 {days} 天", c.issuer),
            format!("By {}, good for {days} days", c.issuer),
        ),
        print,
    ))
}

fn open(f: &Facts) -> Item {
    let name = ("谁能打开", "Open to");
    let known = f.serve.as_ref().map(|s| leads(s, &f.host, f.port, &f.mine));
    let l = known.unwrap_or_default();
    if l.raw_funnel {
        return item(
            "open",
            Level::Bad,
            name,
            said(
                "整个互联网都能来试登录（Tailscale Funnel）",
                "The whole internet can try to sign in (Tailscale Funnel)",
            ),
            said(
                "有一条转发把 Sturnus 的端口原样开到了公网，绕过了「只放行你的设备」：没有令牌进不来，但谁都能来试。在这台机器上运行 tailscale funnel status 看是哪一条，再把它关掉。",
                "A forward opens Sturnus’s port to the internet as it is, past the look at whose device it is: nobody comes in without the token, but anybody can try. On this machine, tailscale funnel status shows which it is: take it out.",
            ),
        );
    }
    if l.funnel {
        return item(
            "open",
            Level::Warn,
            name,
            said(
                "它的地址对整个互联网开着（Tailscale Funnel）",
                "Its address is open to the whole internet (Tailscale Funnel)",
            ),
            said(
                "不是你的设备，在登录之前就会被拦下，看不到内容；但只剩这一道门。你用不着从公网打开它的话，在这台机器上运行 tailscale funnel status 看是哪一条，把它关掉。",
                "Who is not on a device of yours is turned away before the sign-in and sees nothing of it, but that is the one door left. If you do not need it from the internet, tailscale funnel status on this machine shows which it is: take it out.",
            ),
        );
    }
    if l.raw {
        return item(
            "open",
            Level::Warn,
            name,
            said(
                "有一条转发绕过了「只放行你的设备」",
                "A forward leads past the look at whose device it is",
            ),
            said(
                "tailscale serve 里有一条按 TCP 直接转到 Sturnus 的端口，经它来的请求看着像这台机器自己发的。登录仍然要，但少了一道门。运行 tailscale serve status 找到它，不用的话关掉。",
                "tailscale serve has a plain TCP forward to Sturnus’s port, and what comes by it looks like this machine asking. A sign-in is still needed, but one door is missing. Find it with tailscale serve status and take it out if it is not used.",
            ),
        );
    }
    if by_name(f) && !f.mine.contains(&f.host) {
        return item(
            "open",
            Level::Warn,
            name,
            said(
                "同一个局域网里的设备也连得到它的端口",
                "Devices of the same local network reach its port too",
            ),
            said(
                format!(
                    "设置里的 host 是 {}，不是 127.0.0.1。局域网来的请求会被拒绝，但端口是露在外面的。改回 127.0.0.1，手机和别的电脑照样走 Tailscale。",
                    f.host
                ),
                format!(
                    "The setting host is {}, not 127.0.0.1. What comes from the local network is refused, but the port stands open there. Back at 127.0.0.1, phones and other computers still come by Tailscale.",
                    f.host
                ),
            ),
        );
    }
    if f.net == Net::Off {
        return item(
            "open",
            Level::Ok,
            name,
            said("只有这台机器自己", "This machine alone"),
            said(
                "没有开 Tailscale 的访问，别的设备都到不了它。",
                "Access over Tailscale is off: no other device reaches it.",
            ),
        );
    }
    if known.is_none() || f.net == Net::Silent {
        return item(
            "open",
            Level::Unknown,
            name,
            said(
                "没查到：Tailscale 没有回答",
                "Not known: Tailscale did not answer",
            ),
            said(
                "不知道现在有没有哪条转发把它开到了外面。Tailscale 恢复以后再查一次。",
                "Whether some forward opens it to the outside is not known now. Look again once Tailscale answers.",
            ),
        );
    }
    let closed = said(
        "局域网、互联网和别的 Tailscale 用户都进不来。",
        "The local network, the internet and other users of Tailscale cannot come in.",
    );
    let also = match l.others {
        0 => String::new(),
        n => said(
            format!("这台机器上另有 {n} 个地址对互联网开着（Funnel），不通到这个面板。"),
            format!(
                " Another {n} of this machine’s addresses are open to the internet (Funnel); none leads to this deck."
            ),
        ),
    };
    item(
        "open",
        Level::Ok,
        name,
        said(
            "只有你自己账号下的设备，还要登录",
            "Only devices of your own account, and they have to sign in",
        ),
        closed + &also,
    )
}

fn signed_in(f: &Facts) -> Vec<Item> {
    let name = ("别处的登录", "Other sign-ins");
    let others: Vec<&Use> = f.uses.iter().filter(|u| !u.me).collect();
    let open = others.iter().filter(|u| u.open).count();
    let stale: Vec<&&Use> = others.iter().filter(|u| u.idle(f.now, f.since)).collect();
    if !stale.is_empty() {
        let mut it = item(
            "in",
            Level::Warn,
            name,
            said(
                format!("{} 个登录很久没用了，还能进来", stale.len()),
                match stale.len() {
                    1 => "One was not used for long and still works".into(),
                    n => format!("{n} were not used for long and still work"),
                },
            ),
            said(
                "浏览器一周没用过、手机一个月没用过的算在这里。拿到那个浏览器的人不用令牌就能进来。用不到的移出去；以后要用，再登录一次就行。",
                "Browsers not used for a week and phones not used for a month. Whoever has that browser comes in without the token. Take out the ones you do not need; signing in again brings one back.",
            ),
        );
        it.drop = stale.iter().map(|u| u.key.clone()).collect();
        return vec![it];
    }
    let short = match (others.len(), open) {
        (0, _) => said("只有这个浏览器登录着", "This browser alone is signed in"),
        (n, 0) => said(
            format!("另有 {n} 个登录着，现在都没开着页面"),
            format!("{n} more signed in, none with a page open now"),
        ),
        (n, k) => said(
            format!("另有 {n} 个登录着，{k} 个正开着页面"),
            format!("{n} more signed in, {k} with a page open now"),
        ),
    };
    vec![item(
        "in",
        Level::Ok,
        name,
        short,
        if others.is_empty() {
            said(
                "别的浏览器和手机都要先输令牌或登录码。",
                "Any other browser or phone needs the token or a code first.",
            )
        } else {
            said(
                "是哪几个，见下面的「已登录的浏览器」和「手机 App」。不认识的，点「移出」。",
                "Which they are is in the lists below. Take out any you do not know.",
            )
        },
    )]
}

fn kept_here(f: &Facts) -> Item {
    let name = ("这台机器上的记录", "Kept here");
    let Some(loose) = &f.loose else {
        return item(
            "here",
            Level::Unknown,
            name,
            said(
                "登录记录和密钥的文件，权限没查到",
                "Who can read the files with the sign-ins and keys is not known",
            ),
            said(
                "这些文件在 Sturnus 的设置文件夹里（access.json、secrets.json）。用 ls -l 看，应该只有你自己能读写。",
                "They are in Sturnus’s settings folder (access.json, secrets.json). As ls -l shows them, you alone should read and write them.",
            ),
        );
    };
    if !loose.is_empty() {
        let which = loose.join("、");
        return item(
            "here",
            Level::Warn,
            name,
            said(
                "这台机器的其他用户读得到登录记录或密钥",
                "Other users of this machine can read sign-ins or keys",
            ),
            said(
                format!("权限放得太宽的：{which}。用 chmod 600 收紧。"),
                format!("Too open: {}. Close them with chmod 600.", loose.join(", ")),
            ),
        );
    }
    match f.disk {
        Some(false) => item(
            "here",
            Level::Warn,
            name,
            said("磁盘没有加密", "The disk is not encrypted"),
            said(
                "拿到这台机器的人，不用密码也能读出上面的会话记录。在「系统设置 → 隐私与安全性」里打开文件保险箱。",
                "Whoever has this machine can read the sessions on it without a password. Turn FileVault on in System Settings → Privacy & Security.",
            ),
        ),
        Some(true) => item(
            "here",
            Level::Ok,
            name,
            said(
                "只有你的账号读得到，磁盘已加密",
                "Only your account can read it, and the disk is encrypted",
            ),
            said(
                "登录记录和密钥的文件别的用户打不开；机器丢了，没有你的密码也读不出上面的内容。",
                "Other users cannot open the files with the sign-ins and keys, and whoever finds the machine cannot read it without your password.",
            ),
        ),
        None => item(
            "here",
            Level::Unknown,
            name,
            said(
                "只有你的账号读得到；磁盘有没有加密没查到",
                "Only your account can read it; whether the disk is encrypted is not known",
            ),
            said(
                "在 Linux 上可以用 lsblk -f 看有没有 crypto_LUKS。",
                "On Linux, lsblk -f shows crypto_LUKS where it is.",
            ),
        ),
    }
}

/// What the check asks of this machine. (A trait so that no test runs a program.)
pub trait Ask: Send + Sync {
    /// Whether there is a `tailscale` command to ask.
    fn tailscale(&self) -> bool;
    /// `tailscale serve status`: none when it could not be asked.
    fn serve(&self) -> Option<Value>;
    /// The certificate shown at NAME:PORT, as `openssl x509` tells it.
    fn cert(&self, name: &str, port: i64) -> Option<String>;
    /// Whether the disk is encrypted.
    fn disk(&self) -> Option<bool>;
}

/// This machine's own programs.
pub struct Machine {
    served: Served,
    /// (the last certificate and when it was had: whoever is let near may ask for it often)
    cert: Mutex<(f64, String, Option<String>)>,
}

impl Machine {
    pub fn new(serve: Arc<dyn Serve>) -> Machine {
        Machine {
            served: Served::new(serve),
            cert: Mutex::new((0.0, String::new(), None)),
        }
    }
}

impl Ask for Machine {
    fn tailscale(&self) -> bool {
        self.served.serve.tailscale().is_some()
    }

    fn serve(&self) -> Option<Value> {
        self.served.serve_config(true)
    }

    fn cert(&self, name: &str, port: i64) -> Option<String> {
        let at = format!("{name}:{port}");
        let mut last = self.cert.lock().unwrap_or_else(|e| e.into_inner());
        // (one that could not be had is not asked for again by everybody who waited for it)
        if last.1 == at && now() - last.0 < if last.2.is_some() { 60.0 } else { 5.0 } {
            return last.2.clone();
        }
        let openssl = if Path::new("/usr/bin/openssl").exists() {
            "/usr/bin/openssl".to_string()
        } else {
            which("openssl")?
        };
        // (one program after the other, and no shell: each ends with its time)
        let shown = Run::new([&openssl, "s_client", "-connect", &at, "-servername", name])
            .timeout(4.0)
            .no_stdin()
            .go()
            .stdout;
        let read = Run::new([
            &openssl,
            "x509",
            "-noout",
            "-issuer",
            "-enddate",
            "-fingerprint",
            "-sha256",
        ])
        .timeout(2.0);
        let r = read.input(&shown).go();
        let got = (r.returncode == 0).then_some(r.stdout);
        *last = (now(), at, got.clone());
        got
    }

    fn disk(&self) -> Option<bool> {
        if !cfg!(target_os = "macos") {
            return None;
        }
        let r = Run::new(["/usr/bin/fdesetup", "status"])
            .timeout(4.0)
            .no_stdin()
            .go();
        // (while it is being encrypted it says that it is on; what it says otherwise is not taken for either)
        if r.stdout.contains("FileVault is On") {
            Some(true)
        } else if r.stdout.contains("FileVault is Off") {
            Some(false)
        } else {
            None
        }
    }
}

/// What `openssl x509 -issuer -enddate -fingerprint -sha256` says, read; none where a part of it is missing.
pub fn cert_read(text: &str) -> Option<Cert> {
    // (`/C=US/O=Some Co., Ltd./CN=…` by one kind of openssl, `C = US, O = "Some Co., Ltd.", CN = …` by the other)
    let part = |line: &str, key: &str| {
        let ends = if line.starts_with('/') { "/" } else { "," };
        let is = format!(r#"(?:^|[/,]) ?{key} ?= ?(?:"([^"]+)"|([^{ends}"]+))"#);
        let c = Regex::new(&is).unwrap().captures(line)?;
        Some(c.get(1).or(c.get(2))?.as_str().trim().to_string())
    };
    let after = |key: &str| {
        text.lines()
            .find_map(|l| l.trim().strip_prefix(key).map(str::trim))
    };
    let issuer = after("issuer=")?;
    let by = part(issuer, "O").or_else(|| part(issuer, "CN"))?;
    let until = chrono::NaiveDateTime::parse_from_str(after("notAfter=")?, "%b %e %H:%M:%S %Y GMT")
        .ok()?
        .and_utc()
        .timestamp() as f64;
    let print = text
        .lines()
        .find_map(|l| l.split_once("Fingerprint=").map(|(_, p)| p.trim()))?;
    let hex = |p: &str| p.len() == 2 && p.bytes().all(|b| b.is_ascii_hexdigit());
    if print.split(':').count() != 32 || !print.split(':').all(hex) {
        return None;
    }
    Some(Cert {
        issuer: by,
        until,
        print: print.to_uppercase(),
    })
}

/// Whether another account of this machine can read FILE: it lets them, and so does the folder it is in. None where that
/// cannot be told.
fn read_by_others(file: &Path) -> Option<bool> {
    use std::os::unix::fs::PermissionsExt;
    let mode = |p: &Path| std::fs::metadata(p).map(|m| m.permissions().mode());
    let m = match mode(file) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Some(false),
        Err(_) => return None,
    };
    let d = mode(file.parent()?).ok()?;
    // (everybody, or those of its group: to read the file, and to go through the folder)
    Some((m & 0o004 != 0 && d & 0o001 != 0) || (m & 0o040 != 0 && d & 0o010 != 0))
}

static HOST: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^[A-Za-z][A-Za-z0-9+.-]*://(?:[^/@]*@)?(\[[^\]]+\]|[^:/?#]+)").unwrap()
});

/// The host an address names, when it is neither this machine nor on the tailnet.
fn far(url: &str) -> Option<String> {
    let h = HOST.captures(url.trim())?[1]
        .trim_matches(|c| c == '[' || c == ']')
        .to_lowercase();
    let near = match h.parse::<std::net::IpAddr>() {
        Ok(std::net::IpAddr::V4(a)) => {
            let o = a.octets();
            a.is_loopback() || (o[0] == 100 && (64..128).contains(&o[1]))
        }
        Ok(std::net::IpAddr::V6(a)) => {
            a.is_loopback() || a.segments()[..3] == [0xfd7a, 0x115c, 0xa1e0]
        }
        Err(_) => h == "localhost" || h.ends_with(".ts.net"),
    };
    (!near).then_some(h)
}

/// Where the model of a ROLE is, when that is an address outside.
fn role_to(cfg: &Value, role: &str) -> Option<String> {
    let m = crate::config::model_for(cfg, role)?;
    (m.get("source").and_then(Value::as_str) == Some("api"))
        .then(|| far(&m.get("url").map(py::text).unwrap_or_default()))
        .flatten()
}

/// The same of who writes the News, by the setting `plugins.news.writer` (`sturnus_news::writer::Writer::of`): the model of
/// the reports where none is chosen, and nobody where what is chosen cannot be used.
fn news_to(writer: Option<&Value>, cfg: &Value) -> Option<String> {
    let o = match writer {
        None | Some(Value::Null) => return role_to(cfg, "report"),
        Some(Value::Object(o)) => o,
        Some(_) => return None,
    };
    let word = |key: &str| o.get(key).and_then(Value::as_str).unwrap_or("").trim();
    match word("source") {
        _ if o.is_empty() => role_to(cfg, "report"),
        "deck" => role_to(cfg, "report"),
        "api" if !word("model").is_empty() && word("url").starts_with("https://") => {
            far(word("url"))
        }
        _ => None,
    }
}

/// Where the settings send sound or text to a model that is not an agent's own: what, and the host.
fn sends(cfg: &Value) -> Vec<((&'static str, &'static str), String)> {
    let mut out = Vec::new();
    let v = voice::voice_cfg(cfg);
    if v.get("on").is_some_and(py::truthy) {
        // (one of the services by its name; or one at an address, OpenAI's where none is given: `voice_bases`)
        let word = |key: &str| v.get(key).map(py::text).unwrap_or_default();
        let to = match (word("provider").as_str(), word("url")) {
            ("openai", url) if url.is_empty() => Some("api.openai.com".to_string()),
            ("openai", url) => far(&url),
            (named, _) => Some(
                voice::STT
                    .iter()
                    .find(|(k, _)| *k == named)
                    .map_or(named, |(_, name)| name)
                    .to_string(),
            ),
        };
        if let Some(to) = to {
            out.push((("语音输入的录音", "what you dictate"), to));
        }
    }
    for (role, what) in [
        (
            "summary",
            ("会话摘要的原文", "the words summaries are made of"),
        ),
        ("assist", ("助手读的内容", "what the assistant reads")),
        ("report", ("报告读的内容", "what reports are made of")),
        ("bot", ("Bot 读的内容", "what the bot reads")),
    ] {
        if let Some(h) = role_to(cfg, role) {
            out.push((what, h));
        }
    }
    // (what two of the plugins send, by their own settings: a notice to a phone, and what News writes from)
    let at = |v: Option<&Value>| far(v.and_then(Value::as_str).unwrap_or(""));
    let on = |id: &str, usual: bool| match cfg.pointer(&format!("/plugins/{id}/on")) {
        Some(v) => *v == json!(true),
        None => usual,
    };
    let push = cfg.get("push").unwrap_or(&Value::Null);
    // (without https nothing is sent outside: `sturnus_push::send::destination`)
    let sealed = |v: Option<&Value>| {
        let url = v.and_then(Value::as_str).unwrap_or("").trim();
        url.to_ascii_lowercase().starts_with("https://")
    };
    if on("push", true)
        && sealed(push.get("url"))
        && let Some(h) = at(push.get("url"))
    {
        let named = push.get("names").is_none_or(|v| *v == json!(true));
        let what = if named {
            ("推送里的会话名", "the sessions’ names in notices")
        } else {
            ("推送", "notices")
        };
        out.push((what, h));
    }
    let news = cfg.pointer("/plugins/news").unwrap_or(&Value::Null);
    if on("news", false)
        && let Some(h) = news_to(news.get("writer"), cfg)
    {
        out.push((("资讯的素材和你的要求", "what News writes from"), h));
    }
    out
}

/// What this machine's programs said of it.
#[derive(Clone, Debug, Default)]
struct Asked {
    peers: Vec<Peer>,
    serve: Option<Value>,
    cert: Option<Cert>,
    disk: Option<bool>,
}

/// The programs, with what they said last, when, and of which address: asked all at once, and by one request for all that
/// come meanwhile, so that ten open pages do not start ten of each, nor wait for one another's.
pub struct Gathered {
    ask: Arc<dyn Ask>,
    last: Mutex<Option<(f64, String, Asked)>>,
}

impl Gathered {
    pub fn new(ask: Arc<dyn Ask>) -> Gathered {
        Gathered {
            ask,
            last: Mutex::new(None),
        }
    }

    /// NAME and FRONT: the machine's name on the tailnet and its https port, where there is one to ask of; HAS: whether
    /// there is a Tailscale here (it may hand the deck on, whatever the deck's own settings say).
    fn now(
        &self,
        name: Option<&str>,
        front: Option<i64>,
        has: bool,
        tailnet: &dyn Tailnet,
    ) -> Asked {
        let ask = self.ask.as_ref();
        let of = format!("{} {}", name.unwrap_or(""), front.unwrap_or(0));
        let mut last = self.last.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((at, it, said)) = &*last
            && *it == of
            && (0.0..3.0).contains(&(now() - at))
        {
            return said.clone();
        }
        let said = std::thread::scope(|s| {
            let peers = s.spawn(|| name.map(|_| tailnet.peers()));
            let serve = s.spawn(|| has.then(|| ask.serve()).flatten());
            let cert = s.spawn(|| name.zip(front).and_then(|(n, q)| ask.cert(n, q)));
            let disk = s.spawn(|| ask.disk());
            Asked {
                peers: peers.join().ok().flatten().unwrap_or_default(),
                serve: serve.join().ok().flatten(),
                cert: cert.join().ok().flatten().and_then(|t| cert_read(&t)),
                disk: disk.join().ok().flatten(),
            }
        });
        *last = Some((now(), of, said.clone()));
        said
    }
}

/// The address of who signed in, as the gate named that then: `ADDRESS（LOGIN）` or `DEVICE（ADDRESS）`.
fn address_in(who: &str) -> Option<&str> {
    let (a, b) = who.split_once('（')?;
    [a, b.trim_end_matches('）')]
        .into_iter()
        .find(|x| x.parse::<std::net::IpAddr>().is_ok())
}

/// The facts for a request that was let in.
pub fn facts(
    req: &Req,
    https: bool,
    mine: &str,
    cfg: &Value,
    access: &Access,
    tailnet: &dyn Tailnet,
    programs: &Gathered,
) -> Facts {
    let way = match (https, req.peer.as_str()) {
        (true, _) => Way::Https,
        (_, "127.0.0.1" | "::1") => Way::Here,
        _ => Way::Plain,
    };
    let name = tailnet.this().0.filter(|n| !n.is_empty());
    let ip = match way {
        Way::Https => req.header("X-Forwarded-For").unwrap_or("").trim(),
        _ => req.peer.as_str(),
    };
    let port = py::int(py::get(cfg, "port"));
    let front = cfg.get("https_port").map_or(7443, py::int);
    let secure = by_https(cfg);
    let has = programs.ask.tailscale();
    let said = programs.now(name.as_deref(), secure.then_some(front), has, tailnet);
    let net = match &name {
        Some(_) => Net::On,
        None if has && (wanted(cfg) || secure || said.serve.is_none()) => Net::Silent,
        None => Net::Off,
    };
    let peers = said.peers;
    let mut own = tailnet.ips();
    if let Some(n) = &name {
        own.push(n.clone());
        own.push(n.split('.').next().unwrap_or("").to_string());
    }
    let (mut uses, since) = access.uses(mine);
    for u in &mut uses {
        // (by its address: the name of the device it is now)
        if let Some(at) = address_in(&u.who)
            && let Some(p) = peers.iter().find(|p| p.ips.iter().any(|ip| ip == at))
        {
            u.device = p.name.clone();
        }
    }
    // (the two lie side by side: `access_path`, `secrets_path`)
    let file = access.path().to_path_buf();
    let loose = [file.with_file_name("secrets.json"), file]
        .iter()
        .map(|p| read_by_others(p).map(|yes| yes.then(|| p.to_string_lossy().into_owned())))
        .collect::<Option<Vec<_>>>()
        .map(|all| all.into_iter().flatten().collect());
    Facts {
        now: now(),
        way,
        net,
        from: peers
            .iter()
            .find(|p| p.ips.iter().any(|x| x == ip))
            .cloned(),
        middle: middle(req),
        https: secure,
        cert: said.cert,
        serve: said.serve,
        // (`[::1]`, as an address with a port has it)
        host: py::py_str(py::get(cfg, "host"))
            .trim_matches(|c| c == '[' || c == ']')
            .to_string(),
        port,
        mine: own,
        uses,
        since,
        wrong: access.wrong_lately(),
        loose,
        disk: said.disk,
        sends: sends(cfg),
    }
}

/// The check as the page is told it. BRIEF: whether that browser is here for this time only; THERE: the deck's address as it
/// has it.
fn told(f: &Facts, brief: bool, there: &str) -> Value {
    let items: Vec<Value> = judge(f)
        .iter()
        .map(|i| {
            json!({"id": i.id, "level": i.level.word(), "name": i.name, "short": i.short, "say": i.say,
                   "drop": i.drop})
        })
        .collect();
    let uses: Vec<Value> = f
        .uses
        .iter()
        .map(|u| {
            json!({"key": u.key, "seen": u.seen, "device": u.device,
                   "open": u.open})
        })
        .collect();
    json!({
        "ok": true,
        "at": f.now,
        "way": match f.way { Way::Here => "here", Way::Https => "https", Way::Plain => "plain" },
        "from": f.from.as_ref().map(|p| json!({"name": p.name, "os": p.os, "direct": p.direct, "relay": p.relay})),
        "machine": f.mine.last().cloned().unwrap_or_default(),
        "brief": brief,
        "items": items,
        "uses": uses,
        "there": there,
    })
}

/// `GET /api/check`: the check, for a browser that is signed in.
pub fn route(
    cfg: Arc<Config>,
    access: Arc<Access>,
    tailnet: Arc<dyn Tailnet>,
    ask: Arc<dyn Ask>,
) -> Route {
    let programs = Gathered::new(ask);
    Arc::new(move |asked| {
        let req = asked.req;
        let Some(sid) = signed(req, &access) else {
            return Answer::json(req, &json!({"ok": false, "msg": "forbidden"}), 403);
        };
        let (mine, cfg) = (Access::key(&sid), cfg.all());
        let f = facts(
            req,
            asked.came.https,
            &mine,
            &cfg,
            &access,
            tailnet.as_ref(),
            &programs,
        );
        let there = base(&cfg, f.way, tailnet.as_ref());
        Answer::json(req, &told(&f, access.brief(&sid), &there), 200)
    })
}

/// The deck's address as the computer that asked has it; '' where none is known.
fn base(cfg: &Value, way: Way, tailnet: &dyn Tailnet) -> String {
    match way {
        Way::Here => format!("http://127.0.0.1:{}", py::py_str(py::get(cfg, "port"))),
        Way::Https => https_url(cfg, tailnet).unwrap_or_default(),
        Way::Plain => tailnet_urls(cfg, tailnet)
            .split(' ')
            .next()
            .unwrap_or("")
            .to_string(),
    }
}

static ADDRESS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^https?://[A-Za-z0-9.-]+:[0-9]{1,5}$").unwrap());

/// `GET /there.sh`: what the computer one sits at is looked over with (`web/there.sh`), the deck's address and the
/// certificate it holds written in. It has nothing of the deck's content in it and needs no sign-in: whoever the deck
/// lets near (this machine, the owner's devices) may have it.
pub fn there(
    cfg: Arc<Config>,
    tailnet: Arc<dyn Tailnet>,
    ask: Arc<dyn Ask>,
    web: std::path::PathBuf,
) -> Route {
    Arc::new(move |asked| {
        let (req, cfg) = (asked.req, cfg.all());
        let way = match (asked.came.https, req.peer.as_str()) {
            (true, _) => Way::Https,
            (_, "127.0.0.1" | "::1") => Way::Here,
            _ => Way::Plain,
        };
        let at = base(&cfg, way, tailnet.as_ref());
        let Ok(text) = std::fs::read_to_string(web.join("there.sh")) else {
            return Answer::empty(404);
        };
        // (into a script somebody runs: an address and a row of digits of these shapes, or nothing)
        let at = if ADDRESS.is_match(&at) {
            at
        } else {
            String::new()
        };
        let print = if way == Way::Https {
            let front = cfg.get("https_port").map_or(7443, py::int);
            tailnet
                .this()
                .0
                .and_then(|n| ask.cert(&n, front))
                .and_then(|t| cert_read(&t))
                .map(|c| c.print)
                .unwrap_or_default()
        } else {
            String::new()
        };
        let en = req.path.split_once('?').is_some_and(|(_, q)| q == "en");
        let text = text
            .replacen("@@AT@@", &at, 1)
            .replacen("@@PRINT@@", &print, 1)
            .replacen("@@LANG@@", if en { "en" } else { "zh" }, 1);
        Answer::text(&text)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::web::{Req, Web};
    use sturnus_base::{Lang, with_lang};

    const PRINT: &str = "0A:1B:2C:3D:4E:5F:60:71:82:93:A4:B5:C6:D7:E8:F9:0A:1B:2C:3D:4E:5F:60:71:82:93:A4:B5:C6:D7:E8:F9";
    const NOW: f64 = 1_800_000_000.0;

    fn peer(relay: &str) -> Peer {
        Peer {
            ips: vec!["100.64.0.7".into()],
            name: "their-laptop".into(),
            os: "macOS".into(),
            direct: relay.is_empty(),
            relay: relay.into(),
        }
    }

    /// Everything in order: opened on another computer over https.
    fn fine() -> Facts {
        Facts {
            now: NOW,
            way: Way::Https,
            net: Net::On,
            from: Some(peer("")),
            middle: vec![],
            https: true,
            cert: Some(Cert {
                issuer: "Let's Encrypt".into(),
                until: NOW + 50.0 * DAY,
                print: PRINT.into(),
            }),
            serve: Some(json!({
                "TCP": {"7443": {"HTTPS": true}},
                "Web": {"box.example-net.ts.net:7443": {"Handlers": {"/": {"Proxy": "http://127.0.0.1:7788"}}}},
            })),
            host: "127.0.0.1".into(),
            port: 7788,
            mine: vec![
                "100.64.0.9".into(),
                "box.example-net.ts.net".into(),
                "box".into(),
            ],
            uses: vec![Use {
                key: "me".into(),
                at: NOW - DAY,
                seen: Some(NOW),
                me: true,
                ..Use::default()
            }],
            since: NOW - 20.0 * DAY,
            wrong: 0,
            loose: Some(vec![]),
            disk: Some(true),
            sends: vec![],
        }
    }

    fn of(f: &Facts, id: &str) -> Item {
        judge(f)
            .into_iter()
            .find(|i| i.id == id)
            .unwrap_or_else(|| panic!("nothing is said of {id}"))
    }

    fn level(f: &Facts, id: &str) -> Level {
        of(f, id).level
    }

    #[test]
    fn what_is_in_order_is_said_to_be_and_nothing_more() {
        let all = judge(&fine());
        assert!(all.iter().all(|i| i.level == Level::Ok), "{all:#?}");
        // (each says more when it is opened)
        assert!(all.iter().all(|i| !i.say.is_empty()), "{all:#?}");
        let ids: Vec<&str> = all.iter().map(|i| i.id).collect();
        assert_eq!(ids, ["line", "cert", "open", "in", "here"]);
        assert!(of(&fine(), "line").short.contains("直连"));
        let f = Facts {
            from: Some(peer("sfo")),
            ..fine()
        };
        assert!(of(&f, "line").short.contains("中转站（sfo）"));
        // (that it is linked is known, and not how)
        let f = Facts {
            from: Some(Peer {
                direct: false,
                ..peer("")
            }),
            ..fine()
        };
        assert_eq!(level(&f, "line"), Level::Unknown);
        // (whose device it is could not be had: nothing is said of how the line runs)
        let f = Facts {
            from: None,
            ..fine()
        };
        assert_eq!(of(&f, "line").short, "https，走 Tailscale");
        assert_eq!(level(&f, "line"), Level::Unknown);
        assert!(
            of(&f, "line").say.contains("没查到") && !of(&fine(), "line").say.contains("没查到")
        );
        with_lang(Some(Lang::En), || {
            for i in judge(&fine()) {
                assert!(
                    !format!("{}{}{}", i.name, i.short, i.say)
                        .chars()
                        .any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c)),
                    "{i:?}"
                );
            }
        });
    }

    #[test]
    fn what_could_not_be_looked_at_is_never_in_order() {
        let f = Facts {
            cert: None,
            serve: None,
            disk: None,
            ..fine()
        };
        for id in ["cert", "open", "here"] {
            assert_eq!(level(&f, id), Level::Unknown, "{id}");
        }
        // (Tailscale does not answer: who can reach the deck is not known, whatever was read of it before)
        let f = Facts {
            net: Net::Silent,
            ..fine()
        };
        assert_eq!(level(&f, "open"), Level::Unknown);
        // (no tailnet at all: nobody else can)
        let f = Facts {
            net: Net::Off,
            way: Way::Here,
            serve: None,
            cert: None,
            ..fine()
        };
        assert_eq!(level(&f, "open"), Level::Ok);
        assert!(judge(&f).iter().all(|i| i.id != "cert"));
    }

    #[test]
    fn a_deck_open_to_the_internet_is_the_first_thing_said() {
        let serve = |more: Value| {
            let mut s = fine().serve.unwrap();
            for (k, v) in more.as_object().unwrap() {
                s[k] = v.clone();
            }
            Some(s)
        };
        let f = Facts {
            serve: serve(json!({"AllowFunnel": {"box.example-net.ts.net:7443": true}})),
            ..fine()
        };
        // (its own look at who it is stands before the sign-in: to be looked at, not a leak)
        assert_eq!(judge(&f)[0].id, "open");
        assert_eq!(judge(&f)[0].level, Level::Warn);
        // (switched off again, it stays in the settings as false)
        let f = Facts {
            serve: serve(json!({"AllowFunnel": {"box.example-net.ts.net:7443": false}})),
            ..fine()
        };
        assert_eq!(level(&f, "open"), Level::Ok);
        // (another address of the machine is: said, and not of the deck)
        let f = Facts {
            serve: serve(json!({"AllowFunnel": {"box.example-net.ts.net:443": true},
                "Web": {"box.example-net.ts.net:443": {"Handlers": {"/": {"Proxy": "http://127.0.0.1:3000"}}}}})),
            ..fine()
        };
        assert_eq!(level(&f, "open"), Level::Ok);
        assert!(of(&f, "open").say.contains("1 个地址"));
        // (run in some terminal, or as a service of the machine's; by another path than the whole; by its other names)
        for (at, target) in [
            ("Foreground", "http://127.0.0.1:7788"),
            ("Foreground", "http://localhost:7788/x"),
            ("Foreground", "https+insecure://box.example-net.ts.net:7788"),
            ("Foreground", "http://100.64.0.9:7788"),
        ] {
            let layer = json!({"one": {
                "Web": {"box.example-net.ts.net:8443": {"Handlers": {"/some": {"Proxy": target}}}},
                "AllowFunnel": {"box.example-net.ts.net:8443": true},
            }});
            let f = Facts {
                serve: serve(json!({at: layer})),
                ..fine()
            };
            assert_eq!(level(&f, "open"), Level::Warn, "{at} {target}");
        }
        // (the internet let onto one name says nothing of a service with another name and the same port; and what another
        // program answers at the other loopback address is not the deck)
        let with = |target: &str| Facts {
            serve: serve(json!({
                "AllowFunnel": {"box.example-net.ts.net:443": true},
                "Web": {"box.example-net.ts.net:443": {"Handlers": {"/": {"Proxy": target}}}},
                "Services": {"svc:own": {"Web": {"own.example-net.ts.net:443":
                    {"Handlers": {"/": {"Proxy": "http://127.0.0.1:7788"}}}}}},
            })),
            ..fine()
        };
        for target in ["http://127.0.0.1:3000", "http://[::1]:7788"] {
            assert_eq!(level(&with(target), "open"), Level::Ok, "{target}");
        }
        let f = Facts {
            host: "::1".into(),
            ..with("http://[::1]:7788")
        };
        assert_eq!(level(&f, "open"), Level::Warn);
        // (the deck at the machine's address on the tailnet alone: `localhost` is another program's)
        for (host, lets) in [("100.64.0.9", false), ("0.0.0.0", true), ("::1", true)] {
            let leads = leads(
                with("http://localhost:7788").serve.as_ref().unwrap(),
                host,
                7788,
                &[],
            );
            assert_eq!(leads.funnel, lets, "{host}");
        }
    }

    /// How the settings write the address the deck listens at, and what is said of it.
    #[test]
    fn the_address_of_the_settings_is_read_as_the_deck_reads_it() {
        let dir = tempfile::tempdir().unwrap();
        let access = Access::open(&dir.path().join("access.json")).unwrap();
        let of_host = |host: &str| {
            let req = Req::new("GET", "/api/check", "100.64.0.1", &[]);
            let programs = Gathered::new(Arc::new(Slow::default()));
            let cfg = json!({"port": 7788, "host": host});
            facts(&req, false, "", &cfg, &access, &Two, &programs)
        };
        let f = Facts {
            serve: Some(json!({"TCP": {"9000": {"TCPForward": "[::1]:7788"}},
                "AllowFunnel": {"box.example-net.ts.net:9000": true}})),
            ..of_host("[::1]")
        };
        assert_eq!(level(&f, "open"), Level::Bad);
        // (https is to be had at every address of the machine, 127.0.0.1 among them; not at one other alone)
        for (host, back) in [
            ("0.0.0.0", false),
            ("127.0.0.1", false),
            ("100.64.0.9", true),
        ] {
            let say = of(&of_host(host), "line").say;
            assert_eq!(say.contains("host"), back, "{host}: {say}");
        }
    }

    #[test]
    fn a_raw_forward_and_an_open_port_are_to_be_looked_at() {
        let f = Facts {
            serve: Some(json!({"TCP": {"9000": {"TCPForward": "127.0.0.1:7788"}}})),
            ..fine()
        };
        assert_eq!(level(&f, "open"), Level::Warn);
        // (and with the internet let onto it)
        let f = Facts {
            serve: Some(json!({"TCP": {"9000": {"TCPForward": "localhost:7788"}},
                "AllowFunnel": {"box.example-net.ts.net:9000": true}})),
            ..fine()
        };
        assert_eq!(level(&f, "open"), Level::Bad);
        // (one to another port, or to another machine, is not the deck's)
        for to in ["127.0.0.1:22", "192.0.2.5:7788"] {
            let f = Facts {
                serve: Some(json!({"TCP": {"9000": {"TCPForward": to}}})),
                ..fine()
            };
            assert_eq!(level(&f, "open"), Level::Ok, "{to}");
        }
        for host in ["0.0.0.0", "192.168.0.5", "::"] {
            let f = Facts {
                host: host.into(),
                ..fine()
            };
            assert_eq!(level(&f, "open"), Level::Warn, "{host}");
        }
        // (one that listens at its tailnet address alone is not reached from the local network, and can have no https)
        let f = Facts {
            host: "100.64.0.9".into(),
            way: Way::Plain,
            ..fine()
        };
        assert_eq!(level(&f, "open"), Level::Ok);
        assert!(of(&f, "line").say.contains("改回 127.0.0.1"));
        // (its own access over the tailnet off, and some forward hands it on all the same)
        let f = Facts {
            net: Net::Off,
            serve: Some(json!({"TCP": {"9000": {"TCPForward": "127.0.0.1:7788"}}})),
            ..fine()
        };
        assert_eq!(level(&f, "open"), Level::Warn);
    }

    #[test]
    fn a_certificate_is_judged_by_the_days_it_has() {
        let with = |days: f64| Facts {
            cert: Some(Cert {
                until: NOW + days * DAY,
                ..fine().cert.unwrap()
            }),
            ..fine()
        };
        assert_eq!(level(&with(15.0), "cert"), Level::Ok);
        assert_eq!(level(&with(13.0), "cert"), Level::Warn);
        assert!(of(&with(-1.0), "cert").short.contains("过期"));
        assert!(of(&with(50.0), "cert").say.contains(PRINT));
    }

    #[test]
    fn a_sign_in_nobody_used_for_a_week_may_go() {
        let one = |key: &str, at: f64, seen: Option<f64>, phone: bool| Use {
            key: key.into(),
            at: NOW - at * DAY,
            seen: seen.map(|d| NOW - d * DAY),
            open: seen == Some(0.0),
            phone,
            ..Use::default()
        };
        let mut f = fine();
        f.uses.extend([
            one("used", 20.0, Some(0.0), false),
            one("lately", 20.0, Some(6.0), false),
            one("new", 2.0, None, false),
            one("phone", 60.0, Some(20.0), true),
        ]);
        let it = of(&f, "in");
        assert_eq!(it.level, Level::Ok);
        assert!(
            it.short.contains("4 个") && it.short.contains("1 个正开着"),
            "{it:?}"
        );
        f.uses.extend([
            one("old", 20.0, Some(8.0), false),
            one("never", 19.0, None, false),
            one("old-phone", 60.0, Some(31.0), true),
        ]);
        let it = of(&f, "in");
        assert_eq!((it.level, it.drop.len()), (Level::Warn, 3));
        assert_eq!(it.drop, ["old", "never", "old-phone"]);
        // (its use is written down since yesterday only: that it was not seen says nothing yet)
        f.uses.retain(|u| u.me || u.key == "never");
        assert_eq!(level(&f, "in"), Level::Warn);
        f.since = NOW - DAY;
        assert_eq!(level(&f, "in"), Level::Ok);
        // (the browser that asks is never among them)
        let mut f = fine();
        f.uses[0].at = NOW - 29.0 * DAY;
        f.uses[0].seen = None;
        assert_eq!(level(&f, "in"), Level::Ok);
    }

    #[test]
    fn the_rest_of_what_may_be_wrong() {
        let f = Facts {
            way: Way::Plain,
            ..fine()
        };
        assert_eq!(level(&f, "line"), Level::Warn);
        let f = Facts {
            middle: vec!["via".into()],
            ..fine()
        };
        assert_eq!(judge(&f)[0].id, "middle");
        assert_eq!(judge(&f)[0].level, Level::Bad);
        // (and then the line is not said to be in order)
        assert!(judge(&f).iter().all(|i| i.id != "line"));
        assert!(
            judge(&Facts { wrong: 2, ..fine() })
                .iter()
                .all(|i| i.id != "tries")
        );
        assert_eq!(level(&Facts { wrong: 3, ..fine() }, "tries"), Level::Warn);
        let f = Facts {
            loose: Some(vec!["/home/someone/.config/sturnus/secrets.json".into()]),
            ..fine()
        };
        assert_eq!(level(&f, "here"), Level::Warn);
        let f = Facts {
            loose: None,
            ..fine()
        };
        assert_eq!(level(&f, "here"), Level::Unknown);
        let f = Facts {
            disk: Some(false),
            ..fine()
        };
        assert_eq!(level(&f, "here"), Level::Warn);
        let f = Facts {
            sends: sends(&json!({"voice": {"on": true, "url": "https://asr.example.com/v1"}})),
            ..fine()
        };
        assert_eq!(level(&f, "sends"), Level::Info);
        assert!(of(&f, "sends").say.contains("asr.example.com"));
    }

    #[test]
    fn what_the_settings_send_out_is_named_by_where_it_goes() {
        let to = |cfg: Value| -> Vec<String> { sends(&cfg).into_iter().map(|x| x.1).collect() };
        assert!(to(json!({})).is_empty());
        assert!(
            to(json!({"voice": {"on": false, "url": "https://asr.example.com/v1"}})).is_empty()
        );
        assert_eq!(to(json!({"voice": {"on": true}})), ["api.openai.com"]);
        assert_eq!(
            to(json!({"voice": {"on": true, "provider": "soniox"}})),
            ["Soniox"]
        );
        // (a service on this machine, or on the tailnet, is not outside)
        for near in [
            "http://localhost:8000/v1",
            "http://127.0.0.1:8000",
            "http://[::1]:8000",
            "https://nas.example-net.ts.net/v1",
            "http://100.64.0.10:8000",
            "http://[fd7a:115c:a1e0::1]:8000",
        ] {
            assert!(
                to(json!({"voice": {"on": true, "url": near}})).is_empty(),
                "{near}"
            );
        }
        let api = json!({"models": {"assist": {"source": "api", "model": "m", "url": "https://user:pw@llm.example.com:8443/v1"}}});
        // (the reports go by the assistant's choice where they have none of their own)
        assert_eq!(to(api), ["llm.example.com", "llm.example.com"]);
        // (a name that begins like this machine's address is a name; the address next to the tailnet's is outside)
        for (url, host) in [
            (
                "https://127.models.example.org/v1",
                "127.models.example.org",
            ),
            ("http://100.128.0.1/v1", "100.128.0.1"),
        ] {
            assert_eq!(to(json!({"voice": {"on": true, "url": url}})), [host]);
        }
        // (two of the plugins, by their own settings: only while they are on)
        let more = |push: Value, news: Value| {
            to(json!({"push": {"url": "https://ntfy.example.com/zq"},
                "plugins": {"push": push, "news": news}}))
        };
        let writer = json!({"on": true,
            "writer": {"source": "api", "model": "zq-1", "url": "https://words.example.com/v1"}});
        assert_eq!(more(json!({}), json!({})), ["ntfy.example.com"]);
        assert_eq!(
            more(json!({}), writer.clone()),
            ["ntfy.example.com", "words.example.com"]
        );
        let mut off = writer;
        off["on"] = json!(false);
        assert!(more(json!({"on": false}), off).is_empty());
        // (plain http to somewhere outside is an address nothing is sent to)
        assert!(to(json!({"push": {"url": "http://ntfy.example.com/zq"}})).is_empty());
        // (none chosen for the News: the model of the reports writes it, the assistant's where that has none of its own;
        // and one that is not whole is asked nothing)
        let news = |role: &str, writer: Value| {
            to(json!({"plugins": {"news": {"on": true, "writer": writer}},
                "models": {role: {"source": "api", "model": "m", "url": "https://llm.example.com/v1"}}}))
            .len()
        };
        for deck in [Value::Null, json!({}), json!({"source": "deck"})] {
            assert_eq!(news("report", deck.clone()), 2, "{deck}");
            assert_eq!(news("assist", deck.clone()), 3, "{deck}");
            assert_eq!(news("bot", deck.clone()), 1, "{deck}");
        }
        for own in [
            json!({"source": "claude", "model": "sonnet"}),
            json!({"source": "api", "url": "https://words.example.com/v1"}),
            json!({"source": "api", "model": "zq-1", "url": "http://words.example.com/v1"}),
            json!("words"),
        ] {
            assert_eq!(news("report", own.clone()), 1, "{own}");
        }
    }

    /// A tailnet of the test's own, with two devices whose addresses begin alike.
    struct Two;

    impl Tailnet for Two {
        fn this(&self) -> (Option<String>, Option<String>) {
            (
                Some("box.example-net.ts.net".into()),
                Some("me@example.invalid".into()),
            )
        }
        fn ips(&self) -> Vec<String> {
            vec!["100.64.0.9".into()]
        }
        fn login(&self, _ip: &str) -> Option<(Option<String>, Option<String>)> {
            None
        }
        fn peers(&self) -> Vec<Peer> {
            [("100.64.0.1", "tablet"), ("100.64.0.10", "laptop")]
                .map(|(ip, name)| Peer {
                    ips: vec![ip.into()],
                    name: name.into(),
                    ..Peer::default()
                })
                .into()
        }
    }

    /// Programs that take their time: how often they were asked, and how many at once at the most.
    #[derive(Default)]
    struct Slow {
        asked: std::sync::atomic::AtomicUsize,
        now: Mutex<(usize, usize)>,
        more: std::sync::Condvar,
    }

    impl Slow {
        /// (each waits for the two others, and goes on by itself where they do not come)
        fn wait(&self) {
            self.asked.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            let mut n = self.now.lock().unwrap();
            *n = (n.0 + 1, n.1.max(n.0 + 1));
            self.more.notify_all();
            let long = std::time::Duration::from_millis(1500);
            let (mut n, _) = (self.more.wait_timeout_while(n, long, |n| n.1 < 3)).unwrap();
            n.0 -= 1;
        }
    }

    impl Ask for Slow {
        fn tailscale(&self) -> bool {
            true
        }
        fn serve(&self) -> Option<Value> {
            self.wait();
            None
        }
        fn cert(&self, _name: &str, _port: i64) -> Option<String> {
            self.wait();
            None
        }
        fn disk(&self) -> Option<bool> {
            self.wait();
            None
        }
    }

    #[test]
    fn a_device_is_named_by_its_whole_address() {
        for (who, at) in [
            ("100.64.0.10（me@example.invalid）", Some("100.64.0.10")),
            ("their-laptop（100.64.0.10）", Some("100.64.0.10")),
            ("tailnet（me@example.invalid）", None),
            ("本机", None),
        ] {
            assert_eq!(address_in(who), at, "{who}");
        }
        let dir = tempfile::tempdir().unwrap();
        let access = Access::open(&dir.path().join("access.json")).unwrap();
        for who in ["100.64.0.10（me@example.invalid）", "somebody 100.64.0.10"] {
            access.login(&access.token(), who).0.unwrap();
        }
        let req = Req::new("GET", "/api/check", "127.0.0.1", &[]);
        let programs = Gathered::new(Arc::new(Slow::default()));
        let cfg = json!({"port": 7788});
        let f = facts(&req, true, "", &cfg, &access, &Two, &programs);
        let mut names: Vec<&str> = f.uses.iter().map(|u| u.device.as_str()).collect();
        names.sort_unstable();
        // (one whose address cannot be told keeps the name it signed in with)
        assert_eq!(names, ["", "laptop"]);
    }

    #[test]
    fn pages_that_ask_at_once_are_answered_by_one_look() {
        let ask = Arc::new(Slow::default());
        let programs = Gathered::new(ask.clone());
        std::thread::scope(|s| {
            for _ in 0..6 {
                s.spawn(|| {
                    let got = programs.now(Some("box.example-net.ts.net"), Some(7443), true, &Two);
                    // (what failed is not asked for again by each that waited, and what was had is there)
                    assert!(got.serve.is_none() && got.peers.len() == 2);
                });
            }
        });
        // (three programs, for six that ask, and all three at once)
        let asked = || ask.asked.load(std::sync::atomic::Ordering::SeqCst);
        assert_eq!((asked(), ask.now.lock().unwrap().1), (3, 3));
        programs.now(None, None, false, &Two);
        // (of another machine's name: looked at anew, and only what there is to ask)
        assert_eq!(asked(), 4);
    }

    #[test]
    fn a_file_others_can_read_is_known_by_the_folder_too() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("secrets.json");
        assert_eq!(read_by_others(&file), Some(false));
        std::fs::write(&file, "{}").unwrap();
        let is = |folder: u32, mode: u32| {
            let may = |p: &Path, m| std::fs::set_permissions(p, std::fs::Permissions::from_mode(m));
            may(&file, mode).unwrap();
            may(dir.path(), folder).unwrap();
            let got = read_by_others(&file);
            may(dir.path(), 0o700).unwrap();
            got
        };
        assert_eq!(is(0o755, 0o644), Some(true));
        assert_eq!(is(0o750, 0o640), Some(true));
        // (shut by the file, by the folder, or open to the one kind here and to the other there)
        for (folder, mode) in [
            (0o755, 0o600),
            (0o700, 0o644),
            (0o744, 0o604),
            (0o710, 0o604),
        ] {
            assert_eq!(is(folder, mode), Some(false), "{folder:o} {mode:o}");
        }
        // SAFETY: geteuid cannot fail. (root looks where nobody may)
        if unsafe { libc::geteuid() } != 0 {
            assert_eq!(is(0o000, 0o644), None);
        }
    }

    #[test]
    fn a_proxy_is_known_by_what_it_leaves_on_a_request() {
        let ask = |headers: &[(&str, &str)]| middle(&Req::new("GET", "/", "127.0.0.1", headers));
        assert!(
            ask(&[
                ("Host", "box.example-net.ts.net:7443"),
                ("X-Forwarded-For", "100.64.0.7"),
                ("X-Forwarded-Host", "box.example-net.ts.net:7443"),
                ("X-Forwarded-Proto", "https"),
                ("Tailscale-User-Login", "me@example.invalid"),
                ("Via", " "),
            ])
            .is_empty()
        );
        assert_eq!(
            ask(&[("Via", "1.1 inspect"), ("X-Zscaler-Thing", "1")]).len(),
            2
        );
    }

    #[test]
    fn a_certificate_is_read_as_both_openssls_write_it() {
        let print = format!("SHA256 Fingerprint={PRINT}");
        let old = format!(
            "issuer= /C=US/O=Let's Encrypt/CN=YE1\nnotAfter=Feb 18 08:06:33 2027 GMT\n{print}\n"
        );
        let new = format!(
            "issuer=C = US, O = Let's Encrypt, CN = YE1\nnotAfter=Feb  8 08:06:33 2027 GMT\nsha256 Fingerprint={}\n",
            PRINT.to_lowercase()
        );
        // (a name with a comma in it, as each writes that)
        for text in [
            old.replace("Let's Encrypt", "Some Telecom Co., Ltd."),
            new.replace("Let's Encrypt", "\"Some Telecom Co., Ltd.\""),
        ] {
            assert_eq!(cert_read(&text).unwrap().issuer, "Some Telecom Co., Ltd.");
        }
        let (a, b) = (cert_read(&old).unwrap(), cert_read(&new).unwrap());
        assert_eq!(
            (a.issuer.as_str(), a.print.as_str()),
            ("Let's Encrypt", PRINT)
        );
        assert_eq!(a.until, 1_802_937_993.0);
        assert_eq!(
            (b.issuer, b.print, a.until - b.until),
            (a.issuer, a.print, 10.0 * DAY)
        );
        for broken in [
            "",
            "issuer= /CN=x\n",
            &old.replace("0A:", "0Z:"),
            &old.replace("2027", ""),
        ] {
            assert_eq!(cert_read(broken), None, "{broken}");
        }
    }

    /// A machine of the test's own: no program is run.
    struct Said {
        serve: Option<Value>,
        cert: Option<String>,
    }

    impl Ask for Said {
        fn tailscale(&self) -> bool {
            true
        }
        fn serve(&self) -> Option<Value> {
            self.serve.clone()
        }
        fn cert(&self, _name: &str, _port: i64) -> Option<String> {
            self.cert.clone()
        }
        fn disk(&self) -> Option<bool> {
            Some(true)
        }
    }

    struct Tail;

    impl Tailnet for Tail {
        fn this(&self) -> (Option<String>, Option<String>) {
            (
                Some("box.example-net.ts.net".into()),
                Some("me@example.invalid".into()),
            )
        }
        fn ips(&self) -> Vec<String> {
            vec!["100.64.0.9".into()]
        }
        fn login(&self, ip: &str) -> Option<(Option<String>, Option<String>)> {
            (ip == "100.64.0.7").then(|| {
                (
                    Some("me@example.invalid".into()),
                    Some("their-laptop".into()),
                )
            })
        }
        fn peers(&self) -> Vec<Peer> {
            vec![peer("sfo")]
        }
    }

    const FAR: [(&str, &str); 5] = [
        ("Host", "127.0.0.1:7788"),
        ("X-Forwarded-Host", "box.example-net.ts.net:7443"),
        ("X-Forwarded-For", "100.64.0.7"),
        ("X-Forwarded-Proto", "https"),
        ("Tailscale-User-Login", "me@example.invalid"),
    ];

    fn web(cfg: Value) -> (tempfile::TempDir, Web, Arc<Access>) {
        let dir = tempfile::tempdir().unwrap();
        let conf = dir.path().join("config.json");
        std::fs::write(&conf, cfg.to_string()).unwrap();
        let files = dir.path().join("web");
        std::fs::create_dir(&files).unwrap();
        std::fs::write(
            files.join("there.sh"),
            "AT='@@AT@@' P='@@PRINT@@' L='@@LANG@@'",
        )
        .unwrap();
        let access = Arc::new(Access::open(&dir.path().join("access.json")).unwrap());
        let tailnet: Arc<dyn Tailnet> = Arc::new(Tail);
        let ask: Arc<dyn Ask> = Arc::new(Said {
            serve: fine().serve,
            cert: Some(format!(
                "issuer= /C=US/O=Let's Encrypt/CN=YE1\nnotAfter=Feb 18 08:06:33 2099 GMT\nSHA256 Fingerprint={PRINT}\n"
            )),
        });
        let web = Web::new(access.clone(), tailnet.clone(), files.clone());
        let cfg = Arc::new(Config::load_at(&conf));
        let (r, t) = (
            route(cfg.clone(), access.clone(), tailnet.clone(), ask.clone()),
            there(cfg, tailnet, ask, files),
        );
        web.route_exact(250, "GET", "/api/check", r);
        web.route_exact(251, "GET", "/there.sh", t);
        (dir, web, access)
    }

    #[test]
    fn a_browser_that_is_signed_in_is_told_how_it_stands() {
        let (_dir, web, access) = web(json!({"port": 7788, "https": true}));
        let get = |headers: &[(&str, &str)]| {
            let a = web.handle(&Req::new("GET", "/api/check", "127.0.0.1", headers));
            let j: Value = serde_json::from_slice(&a.body).unwrap_or(Value::Null);
            (a.status, j, a.header("Cache-Control").map(str::to_string))
        };
        // (nobody else is told anything)
        assert_eq!(get(&FAR).0, 401);
        let sid = access
            .login(&access.token(), "100.64.0.7（me@example.invalid）")
            .0
            .unwrap();
        let cookie = format!("deck={sid}");
        let mut signed = FAR.to_vec();
        signed.push(("Cookie", &cookie));
        let (status, j, cache) = get(&signed);
        assert_eq!((status, cache.as_deref()), (200, Some("no-store")));
        assert_eq!(
            (j["way"].as_str(), j["machine"].as_str()),
            (Some("https"), Some("box"))
        );
        assert_eq!(
            j["from"],
            json!({"name": "their-laptop", "os": "macOS", "direct": false, "relay": "sfo"})
        );
        assert_eq!(j["there"], "https://box.example-net.ts.net:7443");
        assert!(
            j["items"]
                .as_array()
                .unwrap()
                .iter()
                .all(|i| i["level"] == "ok"),
            "{j:#}"
        );
        // (its own use is known at once, with the name of the device by its address; the key opens nothing)
        assert_eq!(
            (
                j["uses"][0]["device"].as_str(),
                j["uses"][0]["open"].as_bool()
            ),
            (Some("their-laptop"), Some(true))
        );
        assert!(!j.to_string().contains(&sid) && !j.to_string().contains(&access.token()));
        // (a proxy that opened the line shows by what it left)
        signed.push(("Via", "1.1 inspect"));
        let j = get(&signed).1;
        assert_eq!(
            (
                j["items"][0]["id"].as_str(),
                j["items"][0]["level"].as_str()
            ),
            (Some("middle"), Some("bad"))
        );
    }

    #[test]
    fn the_command_has_the_deck_s_own_address_in_it_and_nothing_somebody_says() {
        let (_dir, web, _access) = web(json!({"port": 7788, "https": true}));
        let get = |path: &str, peer: &str, headers: &[(&str, &str)]| {
            let a = web.handle(&Req::new("GET", path, peer, headers));
            (a.status, String::from_utf8_lossy(&a.body).into_owned())
        };
        // (with no sign-in: it is asked for in a terminal)
        let far = get("/there.sh", "127.0.0.1", &FAR);
        assert_eq!(far.0, 200);
        assert_eq!(
            far.1,
            format!("AT='https://box.example-net.ts.net:7443' P='{PRINT}' L='zh'")
        );
        let here = get("/there.sh?en", "127.0.0.1", &[("Host", "127.0.0.1:7788")]);
        assert_eq!(here.1, "AT='http://127.0.0.1:7788' P='' L='en'");
        assert!(
            get("/there.sh?';id;'", "127.0.0.1", &FAR)
                .1
                .ends_with("L='zh'")
        );
        // (whom the deck does not let near does not have it)
        assert_eq!(
            get("/there.sh", "192.0.2.1", &[("Host", "127.0.0.1:7788")]).0,
            403
        );
        let (_dir, web, _access) = super::tests::web(json!({"port": "7788';id;'", "https": false}));
        let a = web.handle(&Req::new(
            "GET",
            "/there.sh",
            "127.0.0.1",
            &[("Host", "127.0.0.1:7788")],
        ));
        assert_eq!(String::from_utf8_lossy(&a.body), "AT='' P='' L='zh'");
    }
}
