//! Shell words as `shlex` has them: `shlex.quote` and `shlex.split` (POSIX rules).

/// `shlex.quote`.
pub fn quote(s: &str) -> String {
    if s.is_empty() {
        return "''".into();
    }
    if s.chars()
        .all(|c| c.is_ascii_alphanumeric() || "_@%+=:,./-".contains(c))
    {
        return s.to_string();
    }
    format!("'{}'", s.replace('\'', "'\"'\"'"))
}

/// `shlex.split` (POSIX rules: quotes, backslashes; an unclosed quote or a last backslash is an error).
pub fn shlex_split(s: &str) -> Result<Vec<String>, &'static str> {
    const WS: &[char] = &[' ', '\t', '\r', '\n'];
    let mut out = Vec::new();
    let mut chars = s.chars();
    loop {
        // (one token)
        let mut token = String::new();
        let mut quoted = false;
        let mut state = ' ';
        let mut escaped = ' ';
        let mut end = false;
        loop {
            let next = chars.next();
            match state {
                ' ' => match next {
                    None => {
                        end = true;
                        break;
                    }
                    Some(c) if WS.contains(&c) => {
                        if !token.is_empty() || quoted {
                            break;
                        }
                    }
                    Some('\\') => {
                        escaped = 'a';
                        state = '\\';
                    }
                    Some(c @ ('\'' | '"')) => state = c,
                    Some(c) => {
                        token.push(c);
                        state = 'a';
                    }
                },
                '\'' | '"' => {
                    quoted = true;
                    match next {
                        None => return Err("No closing quotation"),
                        Some(c) if c == state => state = 'a',
                        Some('\\') if state == '"' => {
                            escaped = state;
                            state = '\\';
                        }
                        Some(c) => token.push(c),
                    }
                }
                '\\' => {
                    let Some(c) = next else {
                        return Err("No escaped character");
                    };
                    // (in posix shells, only the quote itself or the escape character may be escaped within quotes)
                    if (escaped == '\'' || escaped == '"') && c != '\\' && c != escaped {
                        token.push('\\');
                    }
                    token.push(c);
                    state = escaped;
                }
                _ => match next {
                    None => {
                        end = true;
                        break;
                    }
                    Some(c) if WS.contains(&c) => {
                        state = ' ';
                        if !token.is_empty() || quoted {
                            break;
                        }
                    }
                    Some(c @ ('\'' | '"')) => state = c,
                    Some('\\') => {
                        escaped = 'a';
                        state = '\\';
                    }
                    Some(c) => token.push(c),
                },
            }
        }
        if !token.is_empty() || quoted {
            out.push(token);
        }
        if end {
            return Ok(out);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shell_words_are_quoted_and_split_as_shlex_does() {
        assert_eq!(quote(""), "''");
        assert_eq!(quote("a/b-c.d"), "a/b-c.d");
        assert_eq!(quote("it's me"), "'it'\"'\"'s me'");
        let mine = "/usr/bin/python3 $HOME/.claude/statusline.py --wide 'a b'";
        assert_eq!(
            shlex_split(&format!("/x/amail statusline {}", quote(mine))).unwrap(),
            ["/x/amail", "statusline", mine]
        );
        assert_eq!(
            shlex_split(r#"a "b \" \x c" 'd\' e''f "#).unwrap(),
            ["a", r#"b " \x c"#, r"d\", "ef"]
        );
        assert_eq!(shlex_split(r"a\ b '' c\\").unwrap(), ["a b", "", r"c\"]);
        assert_eq!(shlex_split("   ").unwrap(), Vec::<String>::new());
        assert_eq!(shlex_split("'a"), Err("No closing quotation"));
        assert_eq!(shlex_split("a\\"), Err("No escaped character"));
    }
}
