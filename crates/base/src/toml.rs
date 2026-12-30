//! As much of TOML as is needed of the settings of another program (Codex's): its statements told apart, whatever each
//! spans, so that one value is changed and the rest stays byte for byte; and which table each stands in. What cannot
//! be told apart is said to be so, and never guessed at.

/// A statement of the top of a TOML text (before its first table): where its line begins, where it ends (past its
/// line's end), its key, where what the key is given stands, and, when that begins with a text on one line, where that
/// stands, quotes and all.
#[derive(Debug, PartialEq)]
pub struct Line {
    pub from: usize,
    pub to: usize,
    pub key: String,
    pub whole: (usize, usize),
    pub value: Option<(usize, usize)>,
}

/// The statements before the first table of a TOML text, each once whatever it spans (a text in three quotes, a list
/// over many lines), and where they end. None: a text that is not closed, or a line that is no statement, as one that
/// is only half written.
pub fn top(t: &str) -> Option<(Vec<Line>, usize)> {
    let b = t.as_bytes();
    let (mut out, mut i) = (vec![], 0);
    while i < b.len() {
        let from = i;
        // (white space, a comment, an empty line)
        while i < b.len() && (b[i] == b' ' || b[i] == b'\t') {
            i += 1;
        }
        if i >= b.len() {
            break;
        }
        if b[i] == b'[' {
            return Some((out, from));
        }
        if matches!(b[i], b'\n' | b'\r' | b'#') {
            i = t[i..].find('\n').map_or(b.len(), |n| i + n + 1);
            continue;
        }
        let line = t[i..].find('\n').map_or(b.len(), |n| i + n);
        // (the first that is in no quotes: a name may hold one)
        let mut quote = None;
        let eq = i + t[i..line].find(|c| {
            match quote {
                Some(q) => quote = quote.filter(|_| c != q),
                None if c == '"' || c == '\'' => quote = Some(c),
                None => return c == '=',
            }
            false
        })?;
        let key = t[i..eq].trim();
        // (a name may be spelt with escapes, and be the very one that is looked for)
        if key.contains('\\') {
            return None;
        }
        // (one pair of quotes round it is no part of it; any within them are)
        let bare = ['"', '\'']
            .iter()
            .find_map(|q| key.strip_prefix(*q)?.strip_suffix(*q));
        let key = bare.unwrap_or(key).to_string();
        i = eq + 1;
        while i < b.len() && (b[i] == b' ' || b[i] == b'\t') {
            i += 1;
        }
        if key.is_empty() || matches!(b.get(i), None | Some(b'\n' | b'\r' | b'#')) {
            return None;
        }
        let (start, mut depth, mut value) = (i, 0usize, None);
        while i < b.len() {
            match b[i] {
                b'"' | b'\'' => {
                    let q = b[i];
                    let three = [q, q, q];
                    let begin = i;
                    if b[i..].starts_with(&three) {
                        let close = std::str::from_utf8(&three).ok()?;
                        i += 3;
                        loop {
                            let n = i + t[i..].find(close)?;
                            // (an escaped quote does not close one of double quotes)
                            let slashes = b[..n].iter().rev().take_while(|c| **c == b'\\').count();
                            if q == b'"' && slashes % 2 == 1 {
                                i = n + 1;
                                continue;
                            }
                            i = n + 3;
                            // (up to two more quotes belong to the text)
                            while i < b.len() && b[i] == q {
                                i += 1;
                            }
                            break;
                        }
                    } else {
                        i += 1;
                        while b.get(i).is_some_and(|c| *c != q) {
                            if b[i] == b'\n' {
                                return None;
                            }
                            i += if q == b'"' && b[i] == b'\\' { 2 } else { 1 };
                        }
                        b.get(i)?;
                        i += 1;
                        if begin == start {
                            value = Some((begin, i));
                        }
                    }
                }
                b'[' | b'{' => {
                    depth += 1;
                    i += 1;
                }
                b']' | b'}' => {
                    depth = depth.checked_sub(1)?;
                    i += 1;
                }
                b'#' => i = t[i..].find('\n').map_or(b.len(), |n| i + n),
                b'\n' if depth == 0 => break,
                _ => i += 1,
            }
        }
        if depth > 0 {
            return None;
        }
        let to = (i + 1).min(b.len());
        out.push(Line {
            from,
            to,
            key,
            whole: (start, i),
            value,
        });
        i = to;
    }
    Some((out, t.len()))
}

/// The text a TOML string stands for, when it is a plain one (no escape).
pub fn plain(v: &str) -> Option<&str> {
    let q = v.chars().next()?;
    let inner = v.strip_prefix(q)?.strip_suffix(q)?;
    (q == '\'' || !inner.contains('\\')).then_some(inner)
}

/// The text of KEY at the top of the TOML text T.
pub fn get(t: &str, key: &str) -> Option<String> {
    let (lines, _) = top(t)?;
    let l = lines.iter().find(|l| l.key == key)?;
    l.value
        .and_then(|(a, z)| plain(&t[a..z]))
        .map(str::to_string)
}

/// T with KEY = "V" at its top, all else as it is, byte for byte. None: it cannot be (T is not understood, KEY is
/// there twice, or is no plain text on one line).
pub fn set(t: &str, key: &str, v: &str) -> Option<String> {
    let (lines, _) = top(t)?;
    let mine: Vec<&Line> = lines.iter().filter(|l| l.key == key).collect();
    let out = match mine[..] {
        [] => {
            // (after the last of the top's own, so that comments over a table stay with it)
            let at = lines.last().map_or(0, |l| l.to);
            let end = if t.contains("\r\n") { "\r\n" } else { "\n" };
            let nl = if at > 0 && !t[..at].ends_with('\n') {
                end
            } else {
                ""
            };
            format!("{}{nl}{key} = \"{v}\"{end}{}", &t[..at], &t[at..])
        }
        [one] => {
            let (a, z) = one.value?;
            plain(&t[a..z])?;
            format!("{}\"{v}\"{}", &t[..a], &t[z..])
        }
        _ => return None,
    };
    (get(&out, key).as_deref() == Some(v)).then_some(out)
}

/// T without KEY at its top, all else as it is. None: T is not understood.
pub fn without(t: &str, key: &str) -> Option<String> {
    let (lines, _) = top(t)?;
    let mut out = String::new();
    let mut at = 0;
    for l in lines.iter().filter(|l| l.key == key) {
        out += &t[at..l.from];
        at = l.to;
    }
    Some(out + &t[at..])
}

/// A table of a TOML text: its name, part by part (none: what stands before the first), whether it is one of a list of
/// them (`[[…]]`), and its statements.
#[derive(Debug, PartialEq)]
pub struct Table {
    pub name: Vec<String>,
    pub one_of: bool,
    pub lines: Vec<Line>,
}

/// The tables of a TOML text, each as it is written there. None: they cannot be told apart to its end.
pub fn tables(t: &str) -> Option<Vec<Table>> {
    let (mut out, mut i) = (vec![], 0);
    let (mut head, mut one_of) = (vec![], false);
    loop {
        let (mut lines, end) = top(&t[i..])?;
        for l in &mut lines {
            (l.from, l.to) = (l.from + i, l.to + i);
            l.whole = (l.whole.0 + i, l.whole.1 + i);
            l.value = l.value.map(|(a, z)| (a + i, z + i));
        }
        out.push(Table {
            name: head,
            one_of,
            lines,
        });
        i += end;
        if i >= t.len() {
            return Some(out);
        }
        let line = t[i..].trim_start_matches([' ', '\t']);
        one_of = line.starts_with("[[");
        let ends = if one_of { "]]" } else { "]" };
        let (parts, rest) = name(&line[ends.len()..])?;
        let rest = rest.strip_prefix(ends)?;
        let (rest, after) = rest.split_once('\n').unwrap_or((rest, ""));
        if !(rest.trim().is_empty() || rest.trim_start().starts_with('#')) {
            return None;
        }
        (head, i) = (parts, t.len() - after.len());
    }
}

/// The name T begins with, part by part (`a."b c".d`), and what stands behind it. None: there is none, or it is spelt
/// with escapes.
pub fn name(t: &str) -> Option<(Vec<String>, &str)> {
    let blank = |t| str::trim_start_matches(t, [' ', '\t']);
    let (mut out, mut rest) = (vec![], blank(t));
    loop {
        let (part, after) = match rest.chars().next()? {
            q @ ('"' | '\'') => {
                let (part, after) = rest[1..].split_once(q)?;
                let odd = part.contains('\n') || (q == '"' && part.contains('\\'));
                (Some(part).filter(|_| !odd)?, after)
            }
            _ => {
                let bare = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
                let end = rest.find(|c| !bare(c)).unwrap_or(rest.len());
                rest.split_at(end)
            }
        };
        if part.is_empty() {
            return None;
        }
        out.push(part.to_string());
        rest = blank(after);
        match rest.strip_prefix('.') {
            Some(more) => rest = blank(more),
            None => return Some((out, rest)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_statement_is_told_with_its_table() {
        let t = "a = 1 # one\n\n[ b . \"c d\" ] # two\nx = \"\"\"\n[not.one]\ny = 2\n\"\"\"\nz = [\n  \"[nor.this]\", # ]\n]\n\t[[e]]\nf = 'g'\n[last]";
        let all: Vec<(String, bool, String)> = (tables(t).unwrap().iter())
            .map(|x| {
                let keys: Vec<&str> = x.lines.iter().map(|l| l.key.as_str()).collect();
                (x.name.join("/"), x.one_of, keys.join(" "))
            })
            .collect();
        let want = [
            ("", false, "a"),
            ("b/c d", false, "x z"),
            ("e", true, "f"),
            ("last", false, ""),
        ];
        assert_eq!(all, want.map(|(n, o, k)| (n.to_string(), o, k.to_string())));
        // (a name in quotes may hold what else would begin its value)
        let odd = "\"a='''\" = 1\n'b=\"' = 2\n[t.\"c='''\"]\nd = 3\n";
        let names = |t: &Table| (t.lines.iter()).map(|l| l.key.clone()).collect::<Vec<_>>();
        let all = tables(odd).unwrap();
        assert_eq!(
            (all.len(), names(&all[0])),
            (2, vec!["a='''".into(), "b=\"".into()])
        );
        assert_eq!(
            (all[1].name[1].as_str(), names(&all[1])),
            ("c='''", vec!["d".into()])
        );
        let tables = tables(t).unwrap();
        let said = |n: usize, k: usize| {
            let l = &tables[n].lines[k];
            (&t[l.whole.0..l.whole.1], l.value.map(|(a, z)| &t[a..z]))
        };
        assert_eq!(said(0, 0).0.trim_end(), "1 # one");
        assert_eq!(said(2, 0), ("'g'", Some("'g'")));
        assert_eq!(said(1, 0).1, None);
        assert_eq!(super::tables("").unwrap().len(), 1);
        for odd in [
            "[a",
            "[a]b = 1",
            "[a.]",
            "[\"a\\u0062\"]",
            "[]",
            "[[a]",
            "[a]\nx = [",
            "[a]\nx",
            "x\n[a]\ny = 1\n",
            "[a]\nx =\n[b]\ny = 1\n",
            "x = # 1\n",
            "x =",
            "= 1\n",
        ] {
            assert_eq!(super::tables(odd), None, "{odd}");
        }
    }

    #[test]
    fn a_name_is_told_part_by_part() {
        let parts = |t| name(t).map(|(p, rest)| (p.join("|"), rest));
        assert_eq!(parts("a = 1"), Some(("a".into(), "= 1")));
        assert_eq!(
            parts(" a-1 . \"b.c\".'d\\' ]"),
            Some(("a-1|b.c|d\\".into(), "]"))
        );
        for odd in ["", "= 1", "a.", "a..b", "\"a", "\"a\\n\"", "é = 1"] {
            assert_eq!(parts(odd), None, "{odd}");
        }
    }
}
