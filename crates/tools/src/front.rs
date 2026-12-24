//! The front matter of a `SKILL.md`: its name, its description, and what the tool says of its keys and of what it
//! does outside the machine, under `metadata`. Not all of YAML: the ways a description is written (plain, over
//! several lines, quoted, a block after `|` or `>`), and one level of fields below a field.

/// A key a tool needs, as the tool says it: never the key.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Key {
    pub name: String,
    pub at: String,
    pub backup: String,
    pub can: String,
}

/// Something a tool does outside the machine; ASK: when the person is asked first ('' where it is not said).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Act {
    pub what: String,
    pub ask: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Front {
    pub name: String,
    pub description: String,
    pub keys: Vec<Key>,
    pub acts: Vec<Act>,
}

/// Lines of keys, or of acts, taken at most.
pub const LINES: usize = 20;

/// The front matter of TEXT (a file's beginning), or an empty one where it has none.
pub fn front(text: &str) -> Front {
    let fields = head(text).map(fields).unwrap_or_default();
    let of = |k: &str| value(&fields, k);
    let meta = fields
        .iter()
        .find(|(k, ..)| k == "metadata")
        .map(|(_, _, under)| self::fields(&dedent(under)))
        .unwrap_or_default();
    Front {
        name: of("name"),
        description: of("description"),
        keys: items(&value(&meta, "keys"))
            .map(|(name, more)| Key {
                name,
                at: said(&more, "at"),
                backup: said(&more, "backup"),
                can: said(&more, "can"),
            })
            .collect(),
        acts: items(&value(&meta, "acts"))
            .map(|(what, more)| Act {
                what,
                ask: said(&more, "ask"),
            })
            .collect(),
    }
}

/// What follows the front matter of TEXT (all of it, where it has none).
pub fn body(text: &str) -> &str {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    match head(text) {
        Some(h) => {
            let end = h.as_ptr() as usize - text.as_ptr() as usize + h.len();
            text[end..]
                .split_once('\n')
                .map_or("", |(_, rest)| rest)
                .trim_start_matches(['\r', '\n'])
        }
        None => text,
    }
}

/// The lines between the first `---` and the next.
fn head(text: &str) -> Option<&str> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let first = text.find('\n')?;
    if text[..first].trim_end() != "---" {
        return None;
    }
    let mut at = first + 1;
    for line in text[at..].split_inclusive('\n') {
        if line.trim_end() == "---" {
            return Some(&text[first + 1..at]);
        }
        at += line.len();
    }
    None
}

/// The fields of LINES: each name that begins a line, what stands after it, and the lines set in under it.
fn fields(lines: &str) -> Vec<(String, String, String)> {
    let mut out: Vec<(String, String, String)> = Vec::new();
    for line in lines.lines() {
        let line = line.trim_end();
        if line.starts_with([' ', '\t']) || line.is_empty() {
            if let Some((.., under)) = out.last_mut() {
                under.push_str(line);
                under.push('\n');
            }
            continue;
        }
        if line.starts_with('#') {
            continue;
        }
        let named = line.split_once(':').filter(|(k, v)| {
            !k.is_empty()
                && k.chars()
                    .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-'))
                && (v.is_empty() || v.starts_with([' ', '\t']))
        });
        if let Some((k, v)) = named {
            out.push((k.to_string(), v.trim().to_string(), String::new()));
        } else if let Some((.., under)) = out.last_mut() {
            // (a list may stand at the depth of its field)
            under.push_str(line);
            under.push('\n');
        }
    }
    out
}

/// LINES without what they are all set in by.
fn dedent(lines: &str) -> String {
    let deep = lines
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.len() - l.trim_start_matches([' ', '\t']).len())
        .min()
        .unwrap_or(0);
    lines
        .lines()
        .map(|l| l.get(deep..).unwrap_or("").to_string() + "\n")
        .collect()
}

/// The text field K of FIELDS has ('' none; the first, where it is there twice).
fn value(fields: &[(String, String, String)], k: &str) -> String {
    let Some((_, v, under)) = fields.iter().find(|(n, ..)| n == k) else {
        return String::new();
    };
    let block = v
        .strip_prefix(['|', '>'])
        .is_some_and(|rest| rest.chars().all(|c| matches!(c, '-' | '+' | '1'..='9')));
    if block {
        let text = dedent(under);
        return if v.starts_with('|') {
            text.trim_matches('\n').to_string()
        } else {
            joined(text.lines())
        };
    }
    if v.is_empty() {
        return dedent(under).trim_matches('\n').to_string();
    }
    let whole = joined(std::iter::once(v.as_str()).chain(under.lines()));
    unquoted(&whole)
}

fn joined<'a>(lines: impl Iterator<Item = &'a str>) -> String {
    lines
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

fn unquoted(v: &str) -> String {
    if let Some(v) = v.strip_prefix('\'').and_then(|v| v.strip_suffix('\'')) {
        return v.replace("''", "'");
    }
    let Some(v) = v.strip_prefix('"').and_then(|v| v.strip_suffix('"')) else {
        return v.to_string();
    };
    let (mut out, mut esc) = (String::new(), false);
    for c in v.chars() {
        match (esc, c) {
            (false, '\\') => esc = true,
            (true, 'n' | 't') => {
                out.push(' ');
                esc = false;
            }
            (_, c) => {
                out.push(c);
                esc = false;
            }
        }
    }
    out
}

/// The items of TEXT, one to a line (a `- ` before it, as a list has, is let go): what stands before the first `|`,
/// and the parts after it.
fn items(text: &str) -> impl Iterator<Item = (String, Vec<String>)> {
    text.lines()
        .map(|l| l.trim())
        .map(|l| l.strip_prefix("- ").unwrap_or(l))
        .filter_map(|l| {
            let mut parts = l.split('|').map(|p| p.trim().to_string());
            let name = parts.next().filter(|n| !n.is_empty())?;
            Some((name, parts.collect()))
        })
        .take(LINES)
        .collect::<Vec<_>>()
        .into_iter()
}

/// What the part named K says, of PARTS written `name: words`.
fn said(parts: &[String], k: &str) -> String {
    parts
        .iter()
        .filter_map(|p| p.split_once([':', '：']))
        .find(|(n, _)| n.trim().eq_ignore_ascii_case(k))
        .map(|(_, v)| v.trim().to_string())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_description_is_read_however_it_is_written() {
        for (written, read) in [
            (
                "description: Sends a letter: by post.",
                "Sends a letter: by post.",
            ),
            (
                "description: \"Says \\\"hello\\\" # and more\"",
                "Says \"hello\" # and more",
            ),
            ("description: 'It''s here'", "It's here"),
            ("description: >-\n  Over\n  two lines", "Over two lines"),
            ("description: |\n  Over\n  two lines", "Over\ntwo lines"),
            ("description: Over\n  two lines", "Over two lines"),
            ("description:\n  Below", "Below"),
        ] {
            let text = format!("---\nname: post\n{written}\nlicense: MIT\n---\n\n# Post\n\nBody\n");
            let f = front(&text);
            assert_eq!(
                (f.name.as_str(), f.description.as_str()),
                ("post", read),
                "{written}"
            );
            assert_eq!(body(&text), "# Post\n\nBody\n");
        }
        // (none, one never ended, one that begins later)
        for text in [
            "# Post\n",
            "---\nname: post\n",
            "\n---\nname: post\n---\n",
            "",
        ] {
            assert_eq!((front(text), body(text)), (Front::default(), text));
        }
        assert_eq!(
            front("\u{feff}---\r\nname: post\r\n---\r\nBody").name,
            "post"
        );
        assert_eq!(body("---\nname: post\n---"), "");
    }

    #[test]
    fn what_a_tool_says_of_its_keys_and_of_what_it_does_outside() {
        let f = front(concat!(
            "---\nname: ship\ndescription: Ships\nmetadata:\n  short-description: Ship\n  keys: |\n",
            "    Upload key | at: ~/.ship/key | backup: the vault | can: every app: all\n",
            "    A second one\n  acts: |\n    Uploads a build | ask: every time\n    Looks at builds\nother: x\n---\n"
        ));
        assert_eq!(
            f.keys,
            [
                Key {
                    name: "Upload key".into(),
                    at: "~/.ship/key".into(),
                    backup: "the vault".into(),
                    can: "every app: all".into()
                },
                Key {
                    name: "A second one".into(),
                    ..Key::default()
                }
            ]
        );
        assert_eq!(
            f.acts,
            [
                Act {
                    what: "Uploads a build".into(),
                    ask: "every time".into()
                },
                Act {
                    what: "Looks at builds".into(),
                    ask: String::new()
                }
            ]
        );
        // (a list, a Chinese colon, one item on the line itself)
        let f = front(
            "---\nmetadata:\n  keys:\n  - 上传密钥 | at：家里\n  acts: 上传 | ASK: 每次\n---\n",
        );
        assert_eq!(
            (f.keys[0].name.as_str(), f.keys[0].at.as_str()),
            ("上传密钥", "家里")
        );
        assert_eq!(
            (f.acts[0].what.as_str(), f.acts[0].ask.as_str()),
            ("上传", "每次")
        );
        // (fields of the file itself are not the tool's word on its keys; and no more than so many)
        assert!(front("---\nkeys: |\n  A key\n---\n").keys.is_empty());
        let many = format!(
            "---\nmetadata:\n  keys: |\n{}---\n",
            "    k | at: x\n".repeat(50)
        );
        assert_eq!(front(&many).keys.len(), LINES);
    }
}
