//! Text counted and cut as Python counts and cuts it: by code points, not bytes. And what is taken out of text before
//! it is printed for a session: what shows nothing (`unseen`), and what looks like a secret (`hide_secrets`).

use std::sync::LazyLock;

use regex::{Captures, Regex};

/// `len(s)` of a Python string.
pub fn py_len(s: &str) -> usize {
    s.chars().count()
}

/// `s[a:b]` of a Python string, for `0 <= a <= b` (ends past the string's are its end).
pub fn py_slice(s: &str, a: usize, b: usize) -> &str {
    let mut idx = s
        .char_indices()
        .map(|(i, _)| i)
        .chain(std::iter::once(s.len()));
    let start = idx.clone().nth(a).unwrap_or(s.len());
    let end = idx.nth(b.max(a)).unwrap_or(s.len());
    &s[start..end]
}

/// Whether C shows nothing and changes how what is around it reads: a mark of reading order, a joiner, a soft
/// hyphen, a separator of lines or paragraphs that is no new line, a variation selector, a tag (which a model reads
/// and a person never sees). Taken out of what an app, a session or the record holds before it is printed for a
/// session or shown to the person.
pub fn unseen(c: char) -> bool {
    matches!(c,
        '\u{00ad}' | '\u{034f}' | '\u{061c}' | '\u{115f}' | '\u{1160}' | '\u{17b4}' | '\u{17b5}' | '\u{180b}'..='\u{180f}'
        | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{3164}'
        | '\u{fe00}'..='\u{fe0f}' | '\u{feff}' | '\u{ffa0}' | '\u{fff0}'..='\u{fffb}'
        | '\u{e0000}'..='\u{e007f}' | '\u{e0100}'..='\u{e01ef}')
}

/// What a secret is shown as, where `hide_secrets` took one out.
pub const HIDDEN: &str = "[hidden: looks like a secret]";

/// A private key, from its first line to its last (to the end of the text, when the last is not there); an OpenPGP
/// key's block too.
static PEM: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?s)-----BEGIN [A-Z0-9 ]*PRIVATE KEY(?: BLOCK)?-----.*?(?:-----END [A-Z0-9 ]*PRIVATE KEY(?: BLOCK)?-----|\z)",
    )
    .expect("the private key's pattern")
});

/// Tokens of the shapes their makers give them, each begun where a word begins.
static TOKENS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"(?-u:\b)(?:",
        r"sk-[A-Za-z0-9_-]{20,}",
        r"|gh[pousr]_[A-Za-z0-9]{20,}",
        r"|github_pat_[A-Za-z0-9_]{20,}",
        r"|xox[abeoprs]-[A-Za-z0-9-]{10,}",
        r"|xapp-[0-9]+-[A-Za-z0-9-]{10,}",
        r"|(?:AKIA|ASIA)[0-9A-Z]{16}(?-u:\b)",
        r"|AIza[0-9A-Za-z_-]{30,}",
        r"|glpat-[0-9A-Za-z_-]{20,}",
        r"|eyJ[A-Za-z0-9_-]{7,}\.[A-Za-z0-9_-]{4,}(?:\.[A-Za-z0-9_-]*)?",
        r"|[sr]k_(?:live|test|prod)_[0-9A-Za-z]{6,}",
        r"|whsec_[0-9A-Za-z]{20,}",
        r"|npm_[A-Za-z0-9]{30,}",
        r"|hf_[A-Za-z0-9]{30,}",
        r"|pypi-[A-Za-z0-9_-]{30,}",
        r")"
    ))
    .expect("the tokens' pattern")
});

/// The part of a webhook's address that lets anyone post to it: Slack's (`hooks.slack.com/services/…`) and
/// Discord's (`discord.com/api/webhooks/…`).
static HOOKS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"(?i)(?P<head>https?://(?:hooks\.slack\.com/(?:services|workflows|triggers)/",
        r"|(?:[a-z]+\.)?discord(?:app)?\.com/api/webhooks/))(?P<v>[A-Za-z0-9/_-]+)",
    ))
    .expect("the webhooks' pattern")
});

/// A value given to a name that ends in one of the words secrets go by (`DB_PASSWORD=…`, `"api_key": "…"`,
/// `token: …`, `DB_PASS=…`, `STRIPE_KEY=…`, `AccountKey=…`): the name (`name`) and what joins it to its value (`head`),
/// then the value, quoted (a quote within it escaped) or not; not quoted, it runs to a space or a quote (a password
/// may hold `;`, `<` or `{`), a `)` that closes nothing of its own is not its (`balanced`), nor a `,` or `;` it ends
/// with.
static KEYED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r#"(?i)(?P<head>(?P<name>[A-Za-z0-9_.-]*(?:password|passwd|passphrase|pwd|[_-]pass|secret|token|apikey"#,
        r#"|accesskey|accountkey|secretkey|privatekey|[_-]key|secret_key_base|sharedaccesssignature))"#,
        r#"["']?[ \t]*(?P<sep>:=|[:=])[ \t]*)"#,
        r#"(?:"(?P<dq>(?:[^"\\\n]|\\.)*)"|'(?P<sq>(?:[^'\\\n]|\\.)*)'"#,
        r#"|(?P<bare>[\x21-\x7e&&[^"'`,;\[\]]][\x21-\x7e&&[^"'`]]*))"#,
    ))
    .expect("the named values' pattern")
});

/// A password said in a sentence: `the password is …`, `password was …`.
static PROSE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r#"(?i)(?P<head>(?-u:\b)(?:password|passwd|passphrase)[ \t]+(?:is|was):?[ \t]+)"#,
        r#"(?:"(?P<dq>[^"\n]*)"|'(?P<sq>[^'\n]*)'|(?P<bare>[\x21-\x7e&&[^"'`\[]][\x21-\x7e&&[^"'`]]*))"#,
    ))
    .expect("the sentences' pattern")
});

/// A secret given to a command by a flag named for it, with a space (`--password X`, `--token X`; with `=` it is a
/// named value, `KEYED`): what follows the flag, unless it is another flag or a reference.
static FLAGS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r#"(?i)(?P<head>(?:^|[\s(])--(?:[a-z0-9]+-)*(?:password|passwd|passphrase|pass|token|secret|api-?key"#,
        r#"|access-key|secret-key|client-secret|cookie)[ \t]+)"#,
        r#"(?:"(?P<dq>[^"\n]*)"|'(?P<sq>[^'\n]*)'|(?P<bare>[\x21-\x7e&&[^"'`\[$-]][\x21-\x7e&&[^"'`]]*))"#,
    ))
    .expect("the flags' pattern")
});

/// A password given to a command whose `-p` (or `-a`) takes one: `mysql -pX` (with a space, mysql asks for it and
/// what follows is a database), `sshpass -p X`, `docker login -p X` and the like, `redis-cli -a X`; and the password
/// of `curl -u USER:PASSWORD`. Elsewhere `-p` is a port, a package, a parent folder, and `-u` a user: they stay.
static COMMANDS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r#"(?i)(?P<head>(?-u:\b)(?:"#,
        r#"(?:mysql|mysqldump|mysqladmin|mariadb|mariadb-dump)(?-u:\b)[^\n]*?[ \t]-p"#,
        r#"|(?:sshpass|(?:docker|podman|nerdctl|buildah|skopeo|oras)[ \t]+login"#,
        r#"|helm[ \t]+registry[ \t]+login)(?-u:\b)"#,
        r#"[^\n]*?[ \t]-p[ \t]*"#,
        r#"|redis-cli(?-u:\b)[^\n]*?[ \t]-a[ \t]+"#,
        r#"|curl(?-u:\b)[^\n]*?[ \t](?:-u|--user)(?:[ \t]+|=)["']?[^\s:"']*:"#,
        r#"))(?P<v>[\x21-\x7e&&[^"'`\[$-]][\x21-\x7e&&[^"'`]]*)"#,
    ))
    .expect("the commands' pattern")
});

/// The same in Chinese: 密码、口令、令牌、密钥, then `:`, `：`, `=`, 是 or 为, then a value in Latin letters and signs.
static KEYED_ZH: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r#"(?P<head>(?:密码|口令|令牌|密钥|秘钥)[ \t]*(?:[:：=]|是|为)[ \t]*)"#,
        r#"(?P<v>[\x21-\x7e&&[^"'`,;<>{}\[\]]][\x21-\x7e&&[^"'`,;<>{}]]*)"#,
    ))
    .expect("the Chinese named values' pattern")
});

/// What follows `Bearer` or `Basic` (as `Authorization:` gives them).
static SCHEME: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?P<head>(?-u:\b)(?:bearer|basic)[ \t]+)(?P<v>[A-Za-z0-9._~+/=-]{8,})")
        .expect("the schemes' pattern")
});

/// The password in an address (`postgres://app:PASSWORD@host/…`, `redis://:PASSWORD@host`).
static IN_ADDRESS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?P<head>(?-u:\b)[A-Za-z][A-Za-z0-9+.-]*://[^\s/:@]*:)(?P<v>[^\s/@]+)@")
        .expect("the addresses' pattern")
});

/// What a cookie is set to (`Cookie: session=…`, `Set-Cookie: id=…; Path=/`), to the end of the line or a quote.
static COOKIE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)(?P<head>(?-u:\b)(?:set-)?cookie:[ \t]*)(?P<v>[^\r\n"'=]*=[^\r\n"']*)"#)
        .expect("the cookies' pattern")
});

/// A run of base64 with `/` or `+` in it (`AWS`: one of exactly 40 standing alone is an AWS secret key), and a run of
/// 32 or more characters of base64 or hex where a path's separators (`/`, `.`, `\`) break it (`RUN`).
static AWS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[A-Za-z0-9/+]{40,}").expect("the AWS keys' pattern"));
static RUN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[A-Za-z0-9+_-]{32,}={0,2}").expect("the runs' pattern"));

/// Base64 that is no secret by what stands before it: a picture or a file given inline (`data:…;base64,`), a public
/// key (`ssh-ed25519 AAAA…`). The runs in it stay.
static SPARED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"(?:;base64,|(?-u:\b)(?:ssh-(?:rsa|ed25519|dss)|ecdsa-sha2-nistp[0-9]+|sk-ssh-ed25519@openssh\.com",
        r"|sk-ecdsa-sha2-nistp256@openssh\.com) )[A-Za-z0-9+/=]+",
    ))
    .expect("the spared runs' pattern")
});

/// Words that after `:` name a type, not a password (`password: String`, `token: str`).
const TYPE_WORDS: [&str; 21] = [
    "string",
    "str",
    "bool",
    "boolean",
    "int",
    "integer",
    "number",
    "bytes",
    "text",
    "option",
    "optional",
    "secret",
    "secretstring",
    "password",
    "any",
    "required",
    "none",
    "null",
    "char",
    "varchar",
    "object",
];

/// Whether S is a name in code: a letter or `_`, then letters, digits and `_`.
fn ident(s: &str) -> bool {
    let b = s.as_bytes();
    !b.is_empty()
        && (b[0].is_ascii_alphabetic() || b[0] == b'_')
        && b.iter().all(|c| c.is_ascii_alphanumeric() || *c == b'_')
}

/// Whether S is a dotted name of letters (`os.environ`, `env::var`).
fn dotted(s: &str) -> bool {
    let parts: Vec<&str> = s.split("::").flat_map(|p| p.split('.')).collect();
    parts.len() > 1
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.bytes().all(|c| c.is_ascii_alphabetic() || c == b'_'))
}

/// Whether S begins a call: a name, dotted or not, then `(` (`getpass()`, `secrets.token_hex(16)`).
fn a_call(s: &str) -> bool {
    s.split_once('(').is_some_and(|(head, _)| {
        !head.is_empty() && head.split("::").flat_map(|p| p.split('.')).all(ident)
    })
}

/// Whether S is a plain word: letters only, small but for the first (`string`, `String`, `unlock`).
fn plain_word(s: &str) -> bool {
    let b = s.as_bytes();
    !b.is_empty()
        && b.iter().all(u8::is_ascii_alphabetic)
        && b[1..].iter().all(u8::is_ascii_lowercase)
}

/// Whether NAME is a password's (`password`, `DB_PASS`, `pwd`), not a token's or a key's.
fn a_password_s(name: &str) -> bool {
    let low = name.to_ascii_lowercase();
    ["password", "passwd", "passphrase", "pwd", "_pass", "-pass"]
        .iter()
        .any(|w| low.ends_with(w))
}

/// Whether NAME ends in the word LOW (in small letters), whole: what code gives a name of its own (`self.token =
/// token`, `api_key = key`). Not `POSTGRES_PASSWORD: postgres`, whose name only begins with it.
fn named_after(name: &str, low: &str) -> bool {
    let name = name.to_ascii_lowercase();
    name == low
        || name
            .strip_suffix(low)
            .is_some_and(|before| before.ends_with(['.', '_', '-', ':']))
}

/// V split where a `)` closes nothing of its own: (the value, what follows it). `getpass()` stays whole; the last `)`
/// of `f(token=abc)` is the call's, not the value's.
/// Where V, a value not quoted, ends when a `;` in it begins another part of the kind `Name=` (`AccountKey=…;
/// EndpointSuffix=…`): the index of that `;`, or V's length.
fn next_part(v: &str) -> usize {
    for (i, _) in v.match_indices(';') {
        let rest = &v[i + 1..];
        let name = rest.find('=').map(|e| &rest[..e]).filter(|n| {
            n.chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
                && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        });
        if name.is_some() {
            return i;
        }
    }
    v.len()
}

fn balanced(v: &str) -> (&str, &str) {
    let mut depth = 0u32;
    for (i, ch) in v.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' if depth == 0 => return (&v[..i], &v[i..]),
            ')' => depth -= 1,
            _ => {}
        }
    }
    (v, "")
}

/// Whether what follows in REST (the text after a value) is the end of its line, a closing sign or a comment: the
/// value stands alone there (`password: postgres`), not at the start of a sentence (`the password: see the vault`).
fn alone_before(rest: &str) -> bool {
    match rest.trim_start_matches([' ', '\t']).chars().next() {
        None => true,
        Some(c) => matches!(
            c,
            '\n' | '\r' | ',' | ';' | ')' | '}' | ']' | '"' | '\'' | '#'
        ),
    }
}

/// Whether V, the whole of a value, stands for a secret rather than being one: `$NAME` or `%NAME%` with NAME in one
/// case (an environment's or a shell's name: `$TOKEN`, `$token`; `$uperS3cretZ9x` is a password), `${…}`, `$(…)`,
/// `{{ … }}`, `<…>`. Only the whole value: a password may begin with any of these signs.
fn a_reference(v: &str) -> bool {
    let one_case = |n: &str| {
        n.chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
            && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
            && (!n.chars().any(|c| c.is_ascii_lowercase())
                || !n.chars().any(|c| c.is_ascii_uppercase()))
    };
    if let Some(n) = v.strip_prefix('$') {
        // (`${…}` and `$(…)` begin a reference or a command, whatever follows: `$(cat /run/secrets/db)`)
        return n.starts_with('{') || n.starts_with('(') || one_case(n);
    }
    if let Some(n) = v.strip_prefix('%').and_then(|n| n.strip_suffix('%')) {
        return one_case(n);
    }
    // (`{{ secrets.X }}` and `<your password>` hold spaces: what is taken of them is their beginning. A value that
    // begins with `=` is the second half of `==`, a comparison)
    v.starts_with("{{") || v.starts_with('<') || v.starts_with('=')
}

/// Whether V, after a `:`, is a type in code rather than a value: a borrow (`&str`, `&'a str`, of which only `&` is
/// taken) or a name with its parameters (`Option<String>`, `Vec<u8>`, `HashMap<String, Token>`).
fn a_type(v: &str) -> bool {
    if v.starts_with('&') {
        return true;
    }
    let Some((head, rest)) = v.split_once('<') else {
        return false;
    };
    head.chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && head
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == ':')
        && rest.ends_with('>')
        && rest
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "_:<>, &'".contains(c))
}

/// Whether V, a value given to a secret's name NAME after SEP, reads as no secret: a reference to one (`$TOKEN`,
/// `%TOKEN%`), a mark that stands in for one (`<TOKEN>`, `{{ secrets.X }}`), and, not quoted: a number, a path, `None`
/// and its like, a call (`getpass()`), a name in code (`os.environ`, `env::var`, `token` given to `self.token`:
/// `named_after`), and after `:` a plain word (`token: string` is a type, `the secret: unlock …` prose). But a plain
/// word after the name of a password, standing alone (`password: postgres`, ALONE), is one, unless it names a type
/// (`password: String`).
fn no_secret(v: &str, sep: &str, quoted: bool, name: &str, alone: bool) -> bool {
    if v.is_empty() || v == HIDDEN || a_reference(v) || (sep == ":" && !quoted && a_type(v)) {
        return true;
    }
    if quoted {
        return false;
    }
    if v.bytes().all(|b| b.is_ascii_digit())
        || v.starts_with('/')
        || v.starts_with("~/")
        || v.starts_with("./")
        || v.starts_with("../")
    {
        return true;
    }
    let low = v.to_ascii_lowercase();
    if matches!(
        low.as_str(),
        "none" | "null" | "nil" | "true" | "false" | "undefined"
    ) || a_call(v)
        || dotted(v)
        || (ident(v) && named_after(name, &low))
    {
        return true;
    }
    if sep == ":" && plain_word(v) {
        return !(a_password_s(name) && alone && !TYPE_WORDS.contains(&low.as_str()));
    }
    false
}

/// A value as a pattern took it (`dq`, `sq` or `bare`), and the quote it stood in.
fn value_of<'h>(c: &Captures<'h>) -> (&'h str, &'static str) {
    match (c.name("dq"), c.name("sq"), c.name("bare")) {
        (Some(v), _, _) => (v.as_str(), "\""),
        (_, Some(v), _) => (v.as_str(), "'"),
        (_, _, Some(v)) => (v.as_str(), ""),
        _ => ("", ""),
    }
}

/// Whether a run of base64 or hex (`RUN`) looks like a key rather than a name: only one with small letters, capitals
/// and digits, and a part (between `-`, `_` and `+`) of more than ten characters that mixes letters and digits and
/// does not read as words run together (`words_run_together`). So a UUID, hex (a commit's hash, a sha256), words
/// joined by `_` (`test_take_v2_by_time_2026`) and a long name in code (`getUserProfileByIdentifierVersion2Async`)
/// stay.
fn looks_like_a_key(run: &str) -> bool {
    let core = run.trim_end_matches('=');
    let b = core.as_bytes();
    let uuid = b.len() == 36
        && b.iter().enumerate().all(|(i, c)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                *c == b'-'
            } else {
                c.is_ascii_hexdigit()
            }
        });
    let all_three = b.iter().any(u8::is_ascii_lowercase)
        && b.iter().any(u8::is_ascii_uppercase)
        && b.iter().any(u8::is_ascii_digit);
    if uuid || !all_three {
        return false;
    }
    core.split(['-', '_', '+']).any(|p| {
        p.len() > 10
            && p.bytes().any(|c| c.is_ascii_alphabetic())
            && p.bytes().any(|c| c.is_ascii_digit())
            && !words_run_together(p)
    })
}

/// Whether P (letters and digits) reads as words run together: cut where a capital begins a word and where letters and
/// digits meet, its pieces are three characters long or more on the average (`get|User|Profile|Version|2|Async`). A
/// key's letters and digits change so often that its pieces are one or two characters long.
fn words_run_together(p: &str) -> bool {
    let b = p.as_bytes();
    let mut pieces = 0;
    for i in 0..b.len() {
        let begins = i == 0 || {
            let (x, y) = (b[i - 1], b[i]);
            (y.is_ascii_uppercase()
                && (!x.is_ascii_uppercase() || b.get(i + 1).is_some_and(u8::is_ascii_lowercase)))
                || (x.is_ascii_digit() != y.is_ascii_digit())
        };
        if begins {
            pieces += 1;
        }
    }
    pieces > 0 && b.len() >= 3 * pieces
}

/// The spans of T that are `SPARED`, in their order.
fn spared(t: &str) -> Vec<(usize, usize)> {
    SPARED.find_iter(t).map(|m| (m.start(), m.end())).collect()
}

/// Whether the place AT lies in one of SPANS (in their order), the spans before it passed over for good: the places
/// asked come in their order too.
fn in_spans(spans: &[(usize, usize)], next: &mut usize, at: usize) -> bool {
    while *next < spans.len() && spans[*next].1 <= at {
        *next += 1;
    }
    *next < spans.len() && spans[*next].0 <= at
}

/// TEXT with what looks like a secret taken out, each replaced by `HIDDEN`:
///
/// - a private key, from its first line to its last (an OpenPGP key's block too);
/// - a token of a known shape (`sk-…`, `ghp_…`/`gho_…`/`ghs_…`/`github_pat_…`, `xoxb-…`/`xapp-…`, `AKIA…`, `AIza…`,
///   `glpat-…`, a JWT, `sk_live_…`/`rk_prod_…`, `whsec_…`, and a few more), and what lets anyone post to a Slack or
///   Discord webhook;
/// - the value given to a name that ends in `password`, `passwd`, `pwd`, `_PASS`, `secret`, `token`, `api_key`,
///   `_KEY` (`AccountKey` too), `SECRET_KEY_BASE` (with `=`, `:=` or `:`, quoted or not; the name stays), or to 密码,
///   口令, 令牌, 密钥: to the value's end (`password=abc&def(ghi)` whole, a quote within quotes escaped). It stays
///   when it is a reference or a mark that stands in for one, a number, a path, a name or a call in code
///   (`self.token = token;`, `password = getpass()`, `token = None`), or after `:` a plain word (a type, prose): but
///   one standing alone after a password's name is a password (`POSTGRES_PASSWORD: postgres`), unless it names a type;
/// - a password said in a sentence (`the password is …`, `password was …`; a plain word in small letters stays: `the
///   password is wrong`), given by a flag (`--password X`, `--token X`), to `mysql -pX`, `sshpass -p X`, `docker
///   login -p X`, `redis-cli -a X`, `curl -u USER:PASSWORD`;
/// - what follows `Bearer` or `Basic`; the password in an address (`scheme://user:PASSWORD@host`, the user may be
///   none); what a cookie is set to (`Cookie:`, `Set-Cookie:`);
/// - 40 characters of base64 with `/` or `+` standing alone (an AWS secret key), and a run of 32 or more characters of
///   base64 or hex with small letters, capitals and digits that does not read as words run together
///   (`looks_like_a_key`).
///
/// What is not taken out: a secret of another shape (a password given without its name, a short one, a key of hex or
/// of one case only standing alone), words, paths, UUIDs, a commit's hash and a sha256 (hidden only after a secret's
/// name), base64 given inline as data or as a public key. Each pattern is matched in time that grows with the text
/// and no faster. Used on what a session is shown of Sturnus's record (`amail find`, `amail open`).
pub fn hide_secrets(text: &str) -> String {
    let t = PEM.replace_all(text, HIDDEN);
    let t = TOKENS.replace_all(&t, HIDDEN);
    let t = HOOKS.replace_all(&t, |c: &Captures<'_>| format!("{}{HIDDEN}", &c["head"]));
    let hay: &str = &t;
    let t = KEYED.replace_all(hay, |c: &Captures<'_>| {
        let (raw, q) = value_of(c);
        let (v, tail) = if q.is_empty() {
            // (a `,` or `;` at its end parts it from what follows, as in code, and so does a `;` before another
            // `Name=` (a connection string's parts); within it otherwise, it is the password's)
            let v = balanced(raw).0;
            let v = &v[..next_part(v)];
            let core = v.trim_end_matches([',', ';']);
            (core, &raw[core.len()..])
        } else {
            (raw, "")
        };
        let end = c.get(0).expect("the whole match").end() - tail.len();
        let alone = alone_before(&hay[end..]);
        if no_secret(v, &c["sep"], !q.is_empty(), &c["name"], alone) {
            c[0].to_string()
        } else {
            format!("{}{q}{HIDDEN}{q}{tail}", &c["head"])
        }
    });
    let t = PROSE.replace_all(&t, |c: &Captures<'_>| {
        let (raw, q) = value_of(c);
        // (the sentence's own end is not the password's)
        let v = if q.is_empty() {
            raw.trim_end_matches(['.', ',', ';', ':', '!', '?', ')'])
        } else {
            raw
        };
        let tail = if q.is_empty() { &raw[v.len()..] } else { "" };
        let word = !v.is_empty() && v.bytes().all(|b| b.is_ascii_lowercase());
        if v.is_empty() || v == HIDDEN || v.starts_with('$') || (q.is_empty() && word) {
            c[0].to_string()
        } else {
            format!("{}{q}{HIDDEN}{q}{tail}", &c["head"])
        }
    });
    let t = FLAGS.replace_all(&t, |c: &Captures<'_>| {
        let (v, q) = value_of(c);
        let stands_for = v.starts_with(['$', '<', '{', '/', '~', '.']);
        if v.is_empty() || v == HIDDEN || stands_for {
            c[0].to_string()
        } else {
            format!("{}{q}{HIDDEN}{q}", &c["head"])
        }
    });
    let t = COMMANDS.replace_all(&t, |c: &Captures<'_>| {
        if c["v"].starts_with(['<', '{']) {
            c[0].to_string()
        } else {
            format!("{}{HIDDEN}", &c["head"])
        }
    });
    let t = KEYED_ZH.replace_all(&t, |c: &Captures<'_>| {
        if c["v"].starts_with('$') {
            c[0].to_string()
        } else {
            format!("{}{HIDDEN}", &c["head"])
        }
    });
    let t = SCHEME.replace_all(&t, |c: &Captures<'_>| {
        if c["v"].bytes().all(|b| b.is_ascii_lowercase()) {
            c[0].to_string()
        } else {
            format!("{}{HIDDEN}", &c["head"])
        }
    });
    let t = IN_ADDRESS.replace_all(&t, |c: &Captures<'_>| {
        if c["v"].starts_with('$') {
            c[0].to_string()
        } else {
            format!("{}{HIDDEN}@", &c["head"])
        }
    });
    let t = COOKIE.replace_all(&t, |c: &Captures<'_>| format!("{}{HIDDEN}", &c["head"]));
    let hay: &str = &t;
    let spans = spared(hay);
    let mut next = 0;
    let t = AWS.replace_all(hay, |c: &Captures<'_>| {
        let m = c.get(0).expect("the whole match");
        let run = m.as_str();
        let b = run.as_bytes();
        let near = |at: Option<char>| at.is_some_and(|ch| matches!(ch, '.' | '_' | '-' | '='));
        let key = b.len() == 40
            && run.contains(['/', '+'])
            && !run.starts_with('/')
            && !run.ends_with('/')
            && b.iter().any(u8::is_ascii_lowercase)
            && b.iter().any(u8::is_ascii_uppercase)
            && b.iter().any(u8::is_ascii_digit)
            && !near(hay[..m.start()].chars().next_back())
            && !near(hay[m.end()..].chars().next())
            && !in_spans(&spans, &mut next, m.start());
        if key {
            HIDDEN.to_string()
        } else {
            run.to_string()
        }
    });
    let hay: &str = &t;
    let spans = spared(hay);
    let mut next = 0;
    RUN.replace_all(hay, |c: &Captures<'_>| {
        let m = c.get(0).expect("the whole match");
        if looks_like_a_key(m.as_str()) && !in_spans(&spans, &mut next, m.start()) {
            HIDDEN.to_string()
        } else {
            m.as_str().to_string()
        }
    })
    .into_owned()
}

/// The Python's `clip(s, n)`: white space run together into single spaces, and no more than `n` characters, the last
/// of them `…` when something was cut.
pub fn clip(s: &str, n: usize) -> String {
    // (white space as Python's `str.split()` takes it: the separators 0x1c to 0x1f too, which Rust's
    // `split_whitespace` does not)
    let s = s
        .split(crate::py::isspace)
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let len = py_len(&s);
    if len <= n {
        s
    } else {
        // (s[:n - 1]: with n 0, all but the last character)
        format!("{}…", py_slice(&s, 0, if n == 0 { len - 1 } else { n - 1 }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A made-up Slack webhook's address, written in parts: GitHub's push protection reads a whole one in a file as a
    /// real secret and refuses the push (it did, at 0.47.0's release). The other made-up secrets below of the shapes
    /// it scans (Slack's tokens, an AWS key with its secret, private key blocks) are written so too: none stands
    /// whole on any line of this file.
    macro_rules! slack_hook {
        () => {
            concat!(
                "https://hooks.slack.com/services/",
                "T0ABCDEF1/B0ABCDEF2/",
                "AbCdEfGhIjKlMnOpQrStUvWx"
            )
        };
    }

    /// The made-up webhook written in parts is a webhook's address all the same, is hidden as one, and stands whole
    /// on no line of this file; nor do the other made-up secrets of the shapes GitHub scans.
    #[test]
    fn a_made_up_secret_written_in_parts_is_still_one() {
        let hook = slack_hook!();
        let shape = Regex::new(
            r"\Ahttps://hooks\.slack\.com/services/T[A-Z0-9]{8}/B[A-Z0-9]{8}/[A-Za-z0-9]{24}\z",
        )
        .unwrap();
        assert!(shape.is_match(hook), "{hook}");
        assert_eq!(
            hide_secrets(&format!("post to {hook} now")),
            format!("post to https://hooks.slack.com/services/{HIDDEN} now")
        );
        let source = include_str!("text.rs");
        for whole in [
            hook,
            concat!("xoxb-", "1234567890-0987654321-AbCdEfGhIjKl"),
            concat!("xapp-", "1-A0123456789-0123456789012-abcdefabcdef"),
            concat!("AKIA", "IOSFODNN7EXAMPLE"),
            concat!("wJalrXUtnFEMI/", "K7MDENG/bPxRfiCYEXAMPLEKEY"),
            concat!("BEGIN OPENSSH ", "PRIVATE KEY"),
            concat!("BEGIN RSA ", "PRIVATE KEY"),
            concat!("BEGIN PGP ", "PRIVATE KEY"),
            concat!("BEGIN A ", "PRIVATE KEY"),
            concat!("END OPENSSH ", "PRIVATE KEY"),
            concat!("END PGP ", "PRIVATE KEY"),
        ] {
            assert!(
                !source.lines().any(|l| l.contains(whole)),
                "{whole} stands whole on a line of this file"
            );
        }
    }

    #[test]
    fn text_is_cut_by_characters() {
        assert_eq!(py_len("一壶 a"), 4);
        assert_eq!(py_slice("一二三四", 1, 3), "二三");
        assert_eq!(py_slice("ab", 1, 9), "b");
        assert_eq!(py_slice("ab", 5, 9), "");
        assert_eq!(clip("  一  二\n三  ", 10), "一 二 三");
        assert_eq!(clip("一二三四五", 4), "一二三…");
        assert_eq!(clip("abc", 3), "abc");
        assert_eq!(clip("", 3), "");
        assert_eq!(clip("a\u{1c}b\u{1f}\u{85}c\u{a0}d", 9), "a b c d");
        assert_eq!(
            (clip("abc", 0), clip("abc", 1), clip("", 0)),
            ("ab…".into(), "…".into(), "".into())
        );
    }

    /// Secrets of the shapes taken out, each with what stands around it kept; and what must stay as it is. Every value
    /// here is made up.
    #[test]
    fn a_password_that_begins_with_a_sign_or_holds_one_is_hidden_whole() {
        let h = HIDDEN;
        for (given, shown) in [
            (
                r#"DB_PASSWORD="$uperS3cretZ9x""#,
                format!(r#"DB_PASSWORD="{h}""#),
            ),
            ("password='%x9Lq2vB7'", format!("password='{h}'")),
            (r#"token: "{Zr8w2qLpX0}""#, format!(r#"token: "{h}""#)),
            (
                "POSTGRES_PASSWORD=Xk9;vB2<q7Lm",
                format!("POSTGRES_PASSWORD={h}"),
            ),
            (
                "API_TOKEN=Zr8{w2}qLpX0 # the old one",
                format!("API_TOKEN={h} # the old one"),
            ),
        ] {
            assert_eq!(hide_secrets(given), shown, "{given}");
        }
        // (what stands for one stays: a reference, a mark; and a value of code ends at its `;` or `,`)
        for kept in [
            "DB_PASSWORD=$DB_PASSWORD",
            "token=$token",
            "password=${DB_PASS}",
            "password=$(cat /run/secrets/db)",
            "TOKEN=%GITHUB_TOKEN%",
            "api_key: {{ secrets.API_KEY }}",
            "password=<your password>",
            "token = getToken();",
            "f(password=None, x=1)",
            "fn login(user: &str, password: &str)",
            "pub api_key: &'a str,",
            "password: Option<String>,",
        ] {
            assert_eq!(hide_secrets(kept), kept, "{kept}");
        }
    }

    #[test]
    fn what_looks_like_a_secret_is_hidden() {
        let h = HIDDEN;
        for (given, shown) in [
            (
                "key sk-ant-api03-AbCdEfGhIjKlMnOpQrStUvWxYz0123456789 here",
                format!("key {h} here"),
            ),
            (
                "OPENAI=sk-proj-abcdefghijklmnopqrstuvwxyz012345",
                format!("OPENAI={h}"),
            ),
            ("ghp_0123456789abcdefghijABCDEFGHIJ012345.", format!("{h}.")),
            ("gho_0123456789abcdefghijKLMNOP", h.to_string()),
            ("ghs_0123456789abcdefghijKLMNOP", h.to_string()),
            (
                "github_pat_11ABCDEFG0123456789_abcdefghijklmnopqrstuvwxyz",
                h.to_string(),
            ),
            (
                concat!("slack xoxb-", "1234567890-0987654321-AbCdEfGhIjKl ok"),
                format!("slack {h} ok"),
            ),
            (
                concat!("xapp-", "1-A0123456789-0123456789012-abcdefabcdef"),
                h.to_string(),
            ),
            (
                concat!("aws AKIA", "IOSFODNN7EXAMPLE then"),
                format!("aws {h} then"),
            ),
            ("AIzaSyA-1234567890abcdefghijklmnopqrstu", h.to_string()),
            ("glpat-AbCdEfGhIjKlMnOpQrSt", h.to_string()),
            (
                "jwt eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.dozjgNryP4J3jVmNHl0w5N_XgL0n3I9PlFUP0THsR8U end",
                format!("jwt {h} end"),
            ),
            ("pay rk_prod_abcdef now", format!("pay {h} now")),
            ("STRIPE_KEY=rk_prod_abcdef", format!("STRIPE_KEY={h}")),
            ("whsec_0123456789abcdefABCDEF0123", h.to_string()),
            (
                concat!(
                    "a\n-----BEGIN OPENSSH ",
                    "PRIVATE KEY-----\nb3BlbnNzaC1rZXktdjEAAAAA\nAAAA\n-----END OPENSSH ",
                    "PRIVATE KEY-----\nz"
                ),
                format!("a\n{h}\nz"),
            ),
            (
                concat!(
                    "-----BEGIN RSA ",
                    "PRIVATE KEY-----\nMIIEowIBAAKCAQEA\n(cut off)"
                ),
                h.to_string(),
            ),
            (
                concat!(
                    "a\n-----BEGIN PGP ",
                    "PRIVATE KEY BLOCK-----\nlQOYBF0123\n-----END PGP ",
                    "PRIVATE KEY BLOCK-----\nz"
                ),
                format!("a\n{h}\nz"),
            ),
            (
                concat!("post to ", slack_hook!(), " now"),
                format!("post to https://hooks.slack.com/services/{h} now"),
            ),
            (
                "https://discord.com/api/webhooks/123456789012345678/AbC-dEf_0123456789",
                format!("https://discord.com/api/webhooks/{h}"),
            ),
            // (a value given to a secret's name)
            ("password=hunter2 next", format!("password={h} next")),
            (
                "export DB_PASSWORD: s3cr3t!",
                format!("export DB_PASSWORD: {h}"),
            ),
            (r#"{"api_key": "abc"}"#, format!(r#"{{"api_key": "{h}"}}"#)),
            ("token = 'xyz'", format!("token = '{h}'")),
            ("passwd=letmein", format!("passwd={h}")),
            ("pwd=S3cr3tPw", format!("pwd={h}")),
            ("DB_PASS=S3cr3tPw", format!("DB_PASS={h}")),
            ("smtp-pass: S3cr3tPw", format!("smtp-pass: {h}")),
            ("SECRET_KEY_BASE=abc123", format!("SECRET_KEY_BASE={h}")),
            ("APP_SECRET=abc123", format!("APP_SECRET={h}")),
            ("SSH_KEY=AAAAB3Nza", format!("SSH_KEY={h}")),
            (
                "export GITHUB_TOKEN=whatever",
                format!("export GITHUB_TOKEN={h}"),
            ),
            (
                concat!(
                    "aws_secret_access_key = wJalrXUtnFEMI/",
                    "K7MDENG/bPxRfiCYEXAMPLEKEY"
                ),
                format!("aws_secret_access_key = {h}"),
            ),
            ("client_secret := Zq9x", format!("client_secret := {h}")),
            ("x-api-key: 9f8e7d6c", format!("x-api-key: {h}")),
            ("password=abc&def(ghi)", format!("password={h}")),
            ("call(token=abc) then", format!("call(token={h}) then")),
            (
                r#""password": "pa\"ss2word", "user": "x""#,
                format!(r#""password": "{h}", "user": "x""#),
            ),
            (
                "AZURE_STORAGE_CONNECTION_STRING=DefaultEndpointsProtocol=https;AccountName=acct;AccountKey=Zm9v/YmFy+YmF6cXV4MTIzNDU2Nzg5MGFi/Y2RlZmdoaWprbG1ub3BxcnN0dXZ3eHl6MDEyMzQ1Njc4OQ==;EndpointSuffix=core.windows.net",
                format!(
                    "AZURE_STORAGE_CONNECTION_STRING=DefaultEndpointsProtocol=https;AccountName=acct;AccountKey={h};EndpointSuffix=core.windows.net"
                ),
            ),
            (
                "Server=db;Password=hunter2;",
                format!("Server=db;Password={h};"),
            ),
            ("?token=abc123&user=x", format!("?token={h}")),
            // (after `:`, a password's plain word standing alone; a hash after a secret's name)
            ("password: Correcthorse", format!("password: {h}")),
            (
                "POSTGRES_PASSWORD: postgres",
                format!("POSTGRES_PASSWORD: {h}"),
            ),
            (
                "  password: changeme  # for the tests\n  user: app",
                format!("  password: {h}  # for the tests\n  user: app"),
            ),
            (
                "deploy_token=3f8a9c1d4e5b6a7c8d9e0f1a2b3c4d5e6f7a8b9c",
                format!("deploy_token={h}"),
            ),
            // (in a sentence, by a flag, to a command that takes one)
            ("the password is hunter2x", format!("the password is {h}")),
            (
                "my root password is S3cretPass!",
                format!("my root password is {h}!"),
            ),
            (
                "The password was 'open sesame'.",
                format!("The password was '{h}'."),
            ),
            ("psql --password S3cr3tPw", format!("psql --password {h}")),
            ("deploy --token abcd1234efgh", format!("deploy --token {h}")),
            (
                "gh --client-secret \"s3 cr3t\" x",
                format!("gh --client-secret \"{h}\" x"),
            ),
            (
                "mysql -u root -pS3cr3tPw db",
                format!("mysql -u root -p{h} db"),
            ),
            (
                "sshpass -p S3cr3tPw ssh host",
                format!("sshpass -p {h} ssh host"),
            ),
            (
                "docker login -u me -p S3cr3tPw registry.example",
                format!("docker login -u me -p {h} registry.example"),
            ),
            (
                "redis-cli -h x -a S3cr3tPw ping",
                format!("redis-cli -h x -a {h} ping"),
            ),
            (
                "curl -u admin:S3cr3tPw https://api.example/x",
                format!("curl -u admin:{h} https://api.example/x"),
            ),
            (
                "curl --user 'admin:S3cr3tPw' https://api.example/x",
                format!("curl --user 'admin:{h}' https://api.example/x"),
            ),
            // (a scheme, an address, a cookie)
            (
                "curl -H 'Authorization: Bearer abcdef123456' x",
                format!("curl -H 'Authorization: Bearer {h}' x"),
            ),
            (
                "Authorization: Basic dXNlcjpwYXNz",
                format!("Authorization: Basic {h}"),
            ),
            (
                "DATABASE_URL postgres://app:s3cret@db.example:5432/x",
                format!("DATABASE_URL postgres://app:{h}@db.example:5432/x"),
            ),
            (
                "REDIS_URL=redis://:S3cr3tPw@localhost:6379/0",
                format!("REDIS_URL=redis://:{h}@localhost:6379/0"),
            ),
            (
                "Cookie: session=0123456789abcdefABCDEF",
                format!("Cookie: {h}"),
            ),
            (
                "curl -H 'Set-Cookie: id=a3fWa; Path=/; HttpOnly' x",
                format!("curl -H 'Set-Cookie: {h}' x"),
            ),
            // (in Chinese)
            ("密码是 hunter2，记住", format!("密码是 {h}，记住")),
            ("密码: abc123", format!("密码: {h}")),
            ("令牌：abc123", format!("令牌：{h}")),
            // (runs: a key of base64 with both cases and digits; an AWS secret key standing alone)
            ("Zm9vYmFyYmF6cXV4MTIzNDU2Nzg5MGFiY2RlZmdo==", h.to_string()),
            (
                concat!("aws s3 ls # wJalrXUtnFEMI/", "K7MDENG/bPxRfiCYEXAMPLEKEY"),
                format!("aws s3 ls # {h}"),
            ),
        ] {
            assert_eq!(hide_secrets(given), shown, "{given}");
        }
        for kept in [
            "/Users/someone/code/sturnus/crates/deck/src/know/find.rs",
            "a_question_goes_through_the_door_and_comes_back",
            "test_take_v2_order_by_time_then_name_2026_12_09",
            "commit 15d1e16 and 5f28b63a9c1d",
            "550e8400-e29b-41d4-a716-446655440000",
            "x86_64-apple-darwin, aarch64-unknown-linux-gnu",
            "token: String, password: Option<String>",
            "password: String",
            "struct Login { password: String, token: str }",
            "max_tokens=4096 tokenize='trigram' token_count: 12",
            "the secret: unlock the screen first",
            "the password: see the vault",
            "token=$GITHUB_TOKEN api_key = os.environ password: env::var",
            "export OPENAI_API_KEY=\"$(cat ~/.k)\"",
            "password = \"<your password>\" token: <TOKEN>",
            "if token == other",
            "scikit sk-learn desk-0123456789012345678901",
            "a basic understanding; bearer of news",
            "Bearer of tokens: Basic Auth explained",
            "发布 前先确认屏幕已解锁，密码是什么",
            "deadbeefdeadbeefdeadbeefdeadbeefdeadbeef",
            "http://127.0.0.1:8115/ and git@github.example:org/repo.git",
            // (a name, a call, None, a path given to a secret's name: code, not a secret)
            "self.token = token;",
            "token = None",
            "password = getpass()",
            "let api_key = key;",
            "secret = secrets.token_hex(16)",
            "primary_key=True and OLDPWD=/Users/x/src",
            // (in a sentence, a plain word)
            "the password is wrong, and the token is old",
            // (-p and -u elsewhere: a package, a parent folder, a port, a user)
            "cargo test -p sturnus-deck; mkdir -p dir; ssh -p 2222 host; mysql -u root -p mydb",
            "docker run -u 1000:1000 img; ps -u root",
            "Cookie: a small file the site keeps",
            // (hashes standing alone, a long name in code, data given inline, a public key)
            "git show 3f8a9c1d4e5b6a7c8d9e0f1a2b3c4d5e6f7a8b9c",
            "sha256:9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08",
            "getUserProfileByIdentifierVersion2Async",
            "img data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==",
            "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl me@host",
            "ssh-rsa AAAAB3NzaC1yc2EAAAADAQABAAABAQC7/x8Kz+pQ3vY0aB1cD2eF3gH4iJ5kL6mN7oP8qR9sT0uV1wX2yZ3aB4cD5eF6gH7iJ8kL9m me@host",
        ] {
            assert_eq!(hide_secrets(kept), kept);
        }
        // (what was hidden once is hidden again the same)
        for once in [
            "password=hunter2 ghp_0123456789abcdefghijABCDEFGHIJ012345",
            "the password is hunter2x; --token abc123; mysql -pS3cr3t; Cookie: a=b",
            "postgres://app:s3cret@db; password: postgres",
        ] {
            let once = hide_secrets(once);
            assert_eq!(hide_secrets(&once), once);
        }
    }

    /// Hiding takes time that grows with the text and no faster, whatever the text: four times the text takes about
    /// four times as long (well under eight), on the shapes that would cost most if it did not.
    #[test]
    fn hiding_takes_time_in_step_with_the_text() {
        use std::time::{Duration, Instant};
        let piece = "Run cargo test -p sturnus-deck; the path /Users/x/src/main.rs:120 password=abc token: String ghp_0123456789abcdefghijABCDEFGHIJ012345 then 3f8a9c1d4e5b6a7c8d9e0f1a2b3c4d5e6f7a8b9c and 部署 发布. ";
        let took = |s: &str| {
            (0..3)
                .map(|_| {
                    let t = Instant::now();
                    std::hint::black_box(hide_secrets(s));
                    t.elapsed()
                })
                .min()
                .unwrap_or(Duration::ZERO)
        };
        for unit in [
            piece,
            "a",
            "password",
            "a1",
            "Bearer ",
            "x://u:",
            concat!("-----BEGIN A ", "PRIVATE KEY----- "),
            "mysql -u x ",
            "curl -u a",
            "password: x\n",
            "token=(((",
            "Cookie: a",
            "Ab1/",
        ] {
            let small = unit.repeat(64_000 / unit.len() + 1);
            let big = unit.repeat(256_000 / unit.len() + 1);
            let (a, b) = (took(&small), took(&big));
            assert!(
                b < a * 8 + Duration::from_millis(20),
                "{unit:?}: {a:?} for 64 KB, {b:?} for 256 KB"
            );
        }
    }
}
