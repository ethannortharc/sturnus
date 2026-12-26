//! The front matter of a Markdown file (`---`, some fields, `---`): the head of a skill, of a sub-agent's definition, of
//! a note. Not all of YAML: the ways a text is written there (plain, over several lines, quoted, a block after `|` or
//! `>`), and one level of fields below a field.

/// A field: its name, what stands on its line, and the lines set in under it.
pub type Field = (String, String, String);

/// The lines between the first `---` and the next. None where they say something and no field: a text may begin with a
/// line across the page.
pub fn head(text: &str) -> Option<&str> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let first = text.find('\n')?;
    if text[..first].trim_end() != "---" {
        return None;
    }
    let mut at = first + 1;
    for line in text[at..].split_inclusive('\n') {
        if line.trim_end() == "---" {
            let head = &text[first + 1..at];
            let says = |l: &str| !l.trim().is_empty() && !l.trim_start().starts_with('#');
            return (!head.lines().any(says) || !fields(head).is_empty()).then_some(head);
        }
        at += line.len();
    }
    None
}

/// K, what stands before a field's `:`, as the field is called: without the quotes it may stand in.
pub fn key(k: &str) -> &str {
    let k = k.trim_end();
    let bare = ['"', '\''].iter();
    let bare = (bare.copied()).find_map(|q| k.strip_prefix(q)?.strip_suffix(q));
    bare.unwrap_or(k)
}

/// The fields of LINES: each name that begins a line, what stands after it, and the lines set in under it. (All of
/// them may be set in alike.)
pub fn fields(lines: &str) -> Vec<Field> {
    let first = (lines.lines()).find(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#'));
    let flat = first.filter(|l| l.starts_with([' ', '\t']));
    let flat = flat.map(|_| dedent(lines));
    let lines = flat.as_deref().unwrap_or(lines);
    let mut out: Vec<Field> = Vec::new();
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
        let named = line.split_once(':').map(|(k, v)| (key(k), v));
        let named = named.filter(|(k, v)| {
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

/// The fields set in under the field K of FIELDS (none, where it has none or is not there).
pub fn under(fields: &[Field], k: &str) -> Vec<Field> {
    let found = fields.iter().find(|(n, ..)| n == k);
    found.map_or(vec![], |(_, _, under)| self::fields(&dedent(under)))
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
pub fn value(fields: &[Field], k: &str) -> String {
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
