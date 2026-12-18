//! What is sent: an issue as an email and as an SMS, in the newsletter's language; the test messages; the link back.
//!
//! **The email** is built by the deck from escaped text only (`esc`): its styles in the tags, no script, no form, no
//! font or stylesheet from elsewhere, one column of 640 px at most, no background of its own (a mail reader in a dark
//! theme draws it on its own), readable without its pictures. The newsletter's name, the date and the issue's number;
//! the issue's title and its lead; then the items by topic, each with its picture (by the address it was fetched from,
//! only a whole `https` one: a mail reader cannot reach the deck), its title as a link (only a whole http(s) address),
//! its summary, why it is worth reading, its site and when. At the end one line that Sturnus made it on the person's
//! own machine, and the link back when it is switched on. A plain-text body of the same; a subject of the name, the
//! date and the issue's title (`SUBJECT_MOST`, one line).
//!
//! **The SMS** is one short text: the name, the date, the first three titles, and the link back when it is switched
//! on; `SMS_MOST` characters at most, cut on a character.
//!
//! **The link back** (`link_back`) leads to the issue on the deck, by this machine's name on the private network as
//! the phone reaches it (`sturnus_deck::tailnet::phone_url`): it is put in only when the person switched it on, and
//! the service sees it. No link rates by being opened, and nothing tracks an opening.

use sturnus_base::py;

use super::letter::Letter;
use super::store::{Issue, Item};

/// Characters of a subject, of an SMS.
pub const SUBJECT_MOST: usize = 200;
pub const SMS_MOST: usize = 320;
/// The first titles an SMS names.
pub const SMS_TITLES: usize = 3;

/// T escaped for HTML: as text and as a quoted attribute's value.
pub fn esc(t: &str) -> String {
    let mut out = String::with_capacity(t.len() + 8);
    for c in t.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

/// T as one line: white space run together, no control character, nothing that shows nothing.
fn line(t: &str) -> String {
    py::squash(t)
        .chars()
        .filter(|c| !c.is_control() && !sturnus_base::text::unseen(*c))
        .collect::<String>()
        .trim()
        .to_string()
}

/// The first MOST characters of T.
fn cut(t: &str, most: usize) -> String {
    t.chars().take(most).collect()
}

/// A whole http(s) address, as it may stand in a link; None for anything else.
fn link(u: &str) -> Option<String> {
    sturnus_publish::a_link(u).filter(|u| u.is_ascii())
}

/// A whole https address, as a picture of an email may be asked by; None for anything else.
fn picture(u: &str) -> Option<String> {
    link(u).filter(|u| u.starts_with("https://"))
}

/// What says it in the language LANG: ZH or EN.
fn say<'a>(lang: &str, zh: &'a str, en: &'a str) -> &'a str {
    if lang == "en" { en } else { zh }
}

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// The day D (`YYYY-MM-DD`) in words of LANG, with its year (`2026年3月10日`, `10 Mar 2026`) or without; D as it is
/// when it is no such day.
pub fn day_words(d: &str, lang: &str, year: bool) -> String {
    let parts: Vec<&str> = d.get(..10).unwrap_or("").split('-').collect();
    let num = |i: usize, len: usize| {
        parts
            .get(i)
            .filter(|p| p.len() == len && p.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|p| p.parse::<u32>().ok())
    };
    match (num(0, 4), num(1, 2), num(2, 2)) {
        (Some(y), Some(m @ 1..=12), Some(dd @ 1..=31)) => match (lang == "en", year) {
            (true, true) => format!("{dd} {} {y}", MONTHS[m as usize - 1]),
            (true, false) => format!("{dd} {}", MONTHS[m as usize - 1]),
            (false, true) => format!("{y}年{m}月{dd}日"),
            (false, false) => format!("{m}月{dd}日"),
        },
        _ => cut(&line(d), 24),
    }
}

/// The issue's number in words of LANG.
fn number(n: i64, lang: &str) -> String {
    if lang == "en" {
        format!("No. {n}")
    } else {
        format!("第 {n} 期")
    }
}

/// The address the link back leads to: PHONE_URL (the deck as the phone reaches it on the private network; '' none)
/// and the newsletter LETTER's issue ISSUE ('' for the newsletter itself). None when the deck has no such address.
pub fn link_back(phone_url: &str, letter: &str, issue: &str) -> Option<String> {
    let base = link(phone_url).filter(|u| !u.contains(['?', '#']))?;
    let base = base.trim_end_matches('/');
    let to = if issue.is_empty() {
        format!("{base}/#/news/l/{letter}")
    } else {
        format!("{base}/#/news/l/{letter}/i/{issue}")
    };
    link(&to)
}

/// The subject of an email of the issue I of L: the newsletter's name, the date, the issue's title; one line,
/// `SUBJECT_MOST` characters at most.
pub fn subject(l: &Letter, i: &Issue) -> String {
    let parts: Vec<String> = [
        line(&l.name),
        day_words(&i.until, &l.lang, true),
        line(&i.title),
    ]
    .into_iter()
    .filter(|p| !p.is_empty())
    .collect();
    cut(&parts.join(" · "), SUBJECT_MOST)
}

/// The items in groups by topic, the topics in the order their first items come.
fn by_topic(items: &[Item]) -> Vec<(String, Vec<&Item>)> {
    let mut out: Vec<(String, Vec<&Item>)> = vec![];
    for x in items {
        match out.iter_mut().find(|(t, _)| *t == x.topic_name) {
            Some((_, list)) => list.push(x),
            None => out.push((x.topic_name.clone(), vec![x])),
        }
    }
    out
}

/// An item's site and when, as one line.
fn site_when(x: &Item, lang: &str) -> String {
    let site = if x.site.trim().is_empty() {
        line(&x.host)
    } else {
        line(&x.site)
    };
    let when = if x.when.trim().is_empty() {
        String::new()
    } else {
        day_words(&x.when, lang, false)
    };
    [site, when]
        .into_iter()
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join(" · ")
}

/// The line that says who made it, in L's language.
fn made_by(lang: &str) -> &'static str {
    say(
        lang,
        "这一期由 Sturnus 在你自己的机器上生成。",
        "Made by Sturnus on your own machine.",
    )
}

/// The words of the link back, in L's language.
fn link_words(lang: &str, issue: bool) -> &'static str {
    match (lang == "en", issue) {
        (true, true) => "Open this issue in Sturnus to rate it",
        (true, false) => "Open the newsletter in Sturnus",
        (false, true) => "在 Sturnus 里打开这一期、给它打分",
        (false, false) => "在 Sturnus 里打开这份资讯",
    }
}

const BODY_STYLE: &str = "max-width:640px;margin:0 auto;padding:24px 16px;font-family:-apple-system,BlinkMacSystemFont,'Segoe UI',Helvetica,Arial,sans-serif;font-size:15px;line-height:1.6;";
const RULE: &str = "border:0;border-top:1px solid rgba(128,128,128,.35);margin:28px 0 12px;";

/// The frame of an email in LANG with the title TITLE (escaped here) round BODY (HTML already made).
fn frame(lang: &str, title: &str, body: &str) -> String {
    format!(
        "<!DOCTYPE html>\n<html lang=\"{lang}\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\"><meta name=\"color-scheme\" content=\"light dark\"><meta name=\"supported-color-schemes\" content=\"light dark\"><title>{}</title></head>\n<body style=\"margin:0;padding:0;\">\n<div style=\"{BODY_STYLE}\">\n{body}</div>\n</body></html>\n",
        esc(title),
        lang = if lang == "en" { "en" } else { "zh" },
    )
}

/// The foot of an email in LANG: who made it, and LINK (the link back, already judged) when there is one.
fn foot(lang: &str, link: Option<&str>, issue: bool) -> String {
    let to = link.map_or(String::new(), |u| {
        format!(
            " <a href=\"{}\" style=\"color:inherit;\">{}</a>",
            esc(u),
            esc(link_words(lang, issue))
        )
    });
    format!(
        "<hr style=\"{RULE}\">\n<p style=\"margin:0;font-size:12px;opacity:.7;\">{}{to}</p>\n",
        esc(made_by(lang))
    )
}

/// The HTML of an email of the issue I of L with its ITEMS, LINK the link back (None: left out).
pub fn html(l: &Letter, i: &Issue, items: &[Item], link_back: Option<&str>) -> String {
    let lang = l.lang.as_str();
    let mut b = String::new();
    let mast: Vec<String> = [
        line(&l.name),
        day_words(&i.until, lang, true),
        number(i.n, lang),
    ]
    .into_iter()
    .filter(|p| !p.is_empty())
    .collect();
    b.push_str(&format!(
        "<p style=\"margin:0;font-size:12px;letter-spacing:.04em;text-transform:uppercase;opacity:.7;\">{}</p>\n",
        esc(&mast.join(" · "))
    ));
    b.push_str(&format!(
        "<h1 style=\"margin:6px 0 12px;font-size:24px;line-height:1.3;\">{}</h1>\n",
        esc(&line(&i.title))
    ));
    if !i.lead.trim().is_empty() {
        b.push_str(&format!(
            "<p style=\"margin:0 0 8px;font-family:Georgia,'Times New Roman',serif;font-size:16px;line-height:1.7;\">{}</p>\n",
            esc(&line(&i.lead))
        ));
    }
    for (topic, list) in by_topic(items) {
        let topic = line(&topic);
        b.push_str(&format!(
            "<h2 style=\"margin:28px 0 12px;padding-bottom:6px;border-bottom:1px solid rgba(128,128,128,.35);font-size:13px;letter-spacing:.04em;text-transform:uppercase;opacity:.75;\">{}</h2>\n",
            esc(if topic.is_empty() {
                say(lang, "其他", "Other")
            } else {
                &topic
            })
        ));
        for x in list {
            b.push_str("<div style=\"margin:0 0 24px;\">\n");
            if let Some(p) = picture(&x.image_url) {
                b.push_str(&format!(
                    "<img src=\"{}\" alt=\"\" width=\"608\" style=\"display:block;width:100%;max-width:608px;height:auto;border:0;border-radius:6px;margin:0 0 10px;\">\n",
                    esc(&p)
                ));
            }
            let title = esc(&line(&x.title));
            let title = match link(&x.url) {
                Some(u) => format!(
                    "<a href=\"{}\" style=\"color:inherit;text-decoration:underline;\">{title}</a>",
                    esc(&u)
                ),
                None => title,
            };
            b.push_str(&format!(
                "<h3 style=\"margin:0 0 6px;font-size:17px;line-height:1.4;\">{title}</h3>\n"
            ));
            if !x.summary.trim().is_empty() {
                b.push_str(&format!(
                    "<p style=\"margin:0 0 6px;\">{}</p>\n",
                    esc(&line(&x.summary))
                ));
            }
            if !x.why.trim().is_empty() {
                b.push_str(&format!(
                    "<p style=\"margin:0 0 6px;font-size:14px;opacity:.85;\"><b>{}</b> {}</p>\n",
                    esc(say(lang, "为什么值得看", "Why it matters")),
                    esc(&line(&x.why))
                ));
            }
            let sw = site_when(x, lang);
            if !sw.is_empty() {
                b.push_str(&format!(
                    "<p style=\"margin:0;font-size:12px;opacity:.7;\">{}</p>\n",
                    esc(&sw)
                ));
            }
            b.push_str("</div>\n");
        }
    }
    b.push_str(&foot(lang, link_back, true));
    frame(lang, &subject(l, i), &b)
}

/// The plain text of an email of the issue I of L with its ITEMS, LINK the link back (None: left out): the same as
/// the HTML says.
pub fn text(l: &Letter, i: &Issue, items: &[Item], link_back: Option<&str>) -> String {
    let lang = l.lang.as_str();
    let mut t: Vec<String> = vec![];
    let mast: Vec<String> = [
        line(&l.name),
        day_words(&i.until, lang, true),
        number(i.n, lang),
    ]
    .into_iter()
    .filter(|p| !p.is_empty())
    .collect();
    t.push(mast.join(" · "));
    t.push(line(&i.title));
    if !i.lead.trim().is_empty() {
        t.push(String::new());
        t.push(line(&i.lead));
    }
    for (topic, list) in by_topic(items) {
        let topic = line(&topic);
        t.push(String::new());
        t.push(format!(
            "== {} ==",
            if topic.is_empty() {
                say(lang, "其他", "Other").to_string()
            } else {
                topic
            }
        ));
        for x in list {
            t.push(String::new());
            t.push(line(&x.title));
            if let Some(u) = link(&x.url) {
                t.push(u);
            }
            if !x.summary.trim().is_empty() {
                t.push(line(&x.summary));
            }
            if !x.why.trim().is_empty() {
                t.push(format!(
                    "{}{}",
                    say(lang, "为什么值得看：", "Why it matters: "),
                    line(&x.why)
                ));
            }
            let sw = site_when(x, lang);
            if !sw.is_empty() {
                t.push(sw);
            }
        }
    }
    t.push(String::new());
    t.push("--".into());
    t.push(made_by(lang).into());
    if let Some(u) = link_back {
        t.push(format!(
            "{}{}{u}",
            link_words(lang, true),
            say(lang, "：", ": ")
        ));
    }
    t.join("\n") + "\n"
}

/// TEXT and then, where it fits, LINK on a line of its own, `SMS_MOST` characters at most, cut on a character.
fn sms_with(text: &str, link_back: Option<&str>) -> String {
    match link_back.filter(|u| u.chars().count() < SMS_MOST - 20) {
        Some(u) => {
            let room = SMS_MOST - u.chars().count() - 1;
            format!("{}\n{u}", cut(text.trim_end(), room))
        }
        None => cut(text.trim_end(), SMS_MOST),
    }
}

/// The SMS of the issue I of L with its ITEMS: the name, the date, the first three titles, LINK the link back (None:
/// left out); `SMS_MOST` characters at most, cut on a character.
pub fn sms(l: &Letter, i: &Issue, items: &[Item], link_back: Option<&str>) -> String {
    let lang = l.lang.as_str();
    let mut t = format!("{} {}", line(&l.name), day_words(&i.until, lang, false));
    for (k, x) in items.iter().take(SMS_TITLES).enumerate() {
        t.push_str(&format!("\n{}. {}", k + 1, line(&x.title)));
    }
    sms_with(&t, link_back)
}

/// A message that says it is a test, for the newsletter L, of KIND (`email`, `sms`): the subject, the HTML and the
/// plain text (an SMS: the text alone). LINK the link back to the newsletter (None: left out).
pub fn test(l: &Letter, kind: &str, link_back: Option<&str>) -> (String, String, String) {
    let lang = l.lang.as_str();
    let name = line(&l.name);
    if kind == "sms" {
        let t = if lang == "en" {
            format!(
                "Sturnus News, a test for “{name}”: if this reached you, sending by SMS is set up right."
            )
        } else {
            format!("Sturnus 资讯「{name}」的测试短信：收到它，说明短信发送设置对了。")
        };
        return (String::new(), String::new(), sms_with(&t, link_back));
    }
    let (subject, said) = if lang == "en" {
        (
            format!("Sturnus News: a test message for “{name}”"),
            format!(
                "This is a test message of the newsletter “{name}”. If it reached you, sending by email is set up right: its issues will go out the same way."
            ),
        )
    } else {
        (
            format!("Sturnus 资讯：「{name}」的测试邮件"),
            format!(
                "这是资讯「{name}」的一封测试邮件。收到它，说明邮件发送设置对了：以后的每一期会照这样发出。"
            ),
        )
    };
    let subject = cut(&subject, SUBJECT_MOST);
    let body = format!(
        "<p style=\"margin:0 0 12px;font-size:16px;\">{}</p>\n{}",
        esc(&said),
        foot(lang, link_back, false)
    );
    let mut text = format!("{said}\n\n--\n{}\n", made_by(lang));
    if let Some(u) = link_back {
        text.push_str(&format!(
            "{}{}{u}\n",
            link_words(lang, false),
            say(lang, "：", ": ")
        ));
    }
    (subject.clone(), frame(lang, &subject, &body), text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_day_is_said_in_the_newsletter_s_language() {
        assert_eq!(day_words("2026-03-10", "zh", true), "2026年3月10日");
        assert_eq!(day_words("2026-03-10", "en", true), "10 Mar 2026");
        assert_eq!(day_words("2026-03-09T08:00:00Z", "en", false), "9 Mar");
        assert_eq!(day_words("yesterday\nnoon", "en", false), "yesterday noon");
        assert_eq!(day_words("2026-13-10", "en", true), "2026-13-10");
    }

    #[test]
    fn the_link_back_is_a_whole_address_or_none() {
        assert_eq!(
            link_back(
                "https://deck.tail.example:7443/",
                "l-0123abcd",
                "i-0123456789"
            )
            .as_deref(),
            Some("https://deck.tail.example:7443/#/news/l/l-0123abcd/i/i-0123456789")
        );
        assert_eq!(link_back("", "l-0123abcd", ""), None);
        assert_eq!(link_back("https://x.example/?a", "l-0123abcd", ""), None);
        assert_eq!(link_back("javascript:x", "l-0123abcd", ""), None);
    }
}
