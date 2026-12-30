//! What agents write, as the page shows it: `md` of `web/md.js`, run by node on the ways they write it. Every address
//! and every path here is made up (`a.example`, `/w/…`).

mod page;

use serde_json::json;

/// A link as the page makes it.
fn a(url: &str, words: &str) -> String {
    format!("<a href=\"{url}\" target=\"_blank\" rel=\"noopener noreferrer\">{words}</a>")
}

/// An address that stands for itself.
fn own(url: &str) -> String {
    a(url, url)
}

/// TEXT, and what the page makes of it.
fn case(text: &str, html: impl Into<String>) -> (String, String) {
    (text.to_string(), html.into())
}

/// (code stands in a place of its own, which says its language: `places_hold_what_was_written` asks of that; here it is
/// the code alone)
fn hold(cases: Vec<(String, String)>) {
    let fence = regex::Regex::new(
        r#"<x-show kind="fence"(?: data-lang="[^"]*")?>(<pre>(?s:.*?)</pre>)</x-show>"#,
    )
    .unwrap();
    hold_as(cases, false, |html| {
        fence.replace_all(html, "$1").into_owned()
    });
}

fn hold_as(cases: Vec<(String, String)>, file: bool, seen: impl Fn(&str) -> String) {
    let texts: Vec<&String> = cases.iter().map(|(t, _)| t).collect();
    let dirs = ["code-comment", "codex-followup"];
    let Some(out) = page::page(
        "markdown_page.js",
        json!({"texts": texts, "slow": {}, "dirs": dirs, "file": file}),
    ) else {
        return;
    };
    for (i, (text, html)) in cases.iter().enumerate() {
        assert_eq!(
            seen(out["html"][i].as_str().unwrap()),
            format!("<div class=\"md\">{html}</div>"),
            "of {text:?}"
        );
    }
}

/// A place: its kind, what it says of itself, what was written.
fn place(kind: &str, more: &str, raw: &str) -> String {
    format!("<x-show kind=\"{kind}\"{more}><code>{raw}</code></x-show>")
}

/// A place whose WORDS are another's than the file's that it shows, PATH: that is written behind them.
fn named(more: &str, words: &str, path: &str) -> String {
    let place = place("media", more, words);
    let end = "</x-show>";
    place.replace(end, &format!("<span class=\"mf-p\"> ({path})</span>{end}"))
}

/// A link to a file, and behind it where that is, unless its words say so (in sight only where nobody can open it).
fn file(path: &str, line: &str, written: &str, words: &str) -> String {
    let l = if line.is_empty() {
        String::new()
    } else {
        format!(" data-l=\"{line}\"")
    };
    let at = if words.contains(path) {
        String::new()
    } else {
        format!("<span class=\"mf-p\"> ({written})</span>")
    };
    format!(
        "<a class=\"mf\" role=\"link\" tabindex=\"0\" data-f=\"{path}\"{l} title=\"{written}\">{words}</a>{at}"
    )
}

/// What is more than words stands in a place that says what it is and holds what was written: code with its language, a
/// formula, what Codex sets apart for its app, a picture.
#[test]
fn places_hold_what_was_written() {
    let math = |x: &str| place("math", "", x);
    let wide = |x: &str| place("math", " data-wide=\"1\"", x);
    let code = |lang: &str, x: &str| {
        let l = if lang.is_empty() {
            String::new()
        } else {
            format!(" data-lang=\"{lang}\"")
        };
        format!("<x-show kind=\"fence\"{l}><pre><code>{x}</code></pre></x-show>")
    };
    hold_as(
        vec![
            case("```rust,ignore\nfn a() {}\n```", code("rust", "fn a() {}")),
            case("```{.python}\nx\n```", code("python", "x")),
            case("```\nx\n```", code("", "x")),
            case(
                "~~~md\n```\na\n```\n~~~\nb",
                format!("{}<p>b</p>", code("md", "```\na\n```")),
            ),
            // (a formula within a line, and two prices, which are none)
            case(
                "$x + y$, $E=mc^2$, $n$, $O(n)$, \\(a_1\\)",
                format!(
                    "<p>{}, {}, {}, {}, {}</p>",
                    math("x + y"),
                    math("E=mc^2"),
                    math("n"),
                    math("O(n)"),
                    math("a_1")
                ),
            ),
            case(
                "from $5 to $6/h, US$5, A$ and $HOME/bin:$PATH, 价格 $5/小时，比 $6/小时 便宜 ($5/$6) `$x$`",
                "<p>from $5 to $6/h, US$5, A$ and $HOME/bin:$PATH, 价格 $5/小时，比 $6/小时 便宜 ($5/$6) <code>$x$</code></p>",
            ),
            case(
                "a\n$$\nx^2\n$$\nb",
                format!("<p>a</p>{}<p>b</p>", wide("x^2")),
            ),
            case(
                "\\[ \\begin{matrix}a\\\\[2pt]b\\end{matrix} \\]",
                wide("\\begin{matrix}a\\\\[2pt]b\\end{matrix}"),
            ),
            case("$$ never closed\nx", "<p>$$ never closed<br>x</p>"),
            case(
                "- one\n  $$\n  x^2\n  $$\n- two",
                format!("<ul><li>one{}</li><li>two</li></ul>", wide("x^2")),
            ),
            // (what Codex sets apart: a page made for the conversation, the mark of a source)
            case(
                "a\n\u{e200}visualize\u{e202}{\"path\":\"/w/a b.html\"}\u{e201}",
                format!(
                    "<p>a<br>{}</p>",
                    place(
                        "mark",
                        " data-name=\"visualize\" data-arg=\"{&quot;path&quot;:&quot;/w/a b.html&quot;}\"",
                        "visualize {&quot;path&quot;:&quot;/w/a b.html&quot;}"
                    )
                ),
            ),
            case(
                "`\u{e200}visualize\u{e202}{}\u{e201}` \u{e200}open",
                "<p><code>\u{e200}visualize\u{e202}{}\u{e201}</code> \u{e200}open</p>",
            ),
            // (directives by the names the page knows; any other word after a colon is a word)
            case(
                "::code-comment{title=\"[P2] A \\\"b\\\"\" file=/w/a.rs start=10}",
                format!(
                    "<p>{}</p>",
                    place(
                        "dir",
                        " data-name=\"code-comment\" data-arg=\"{&quot;title&quot;:&quot;[P2] A \\&quot;b\\&quot;&quot;,&quot;file&quot;:&quot;/w/a.rs&quot;,&quot;start&quot;:&quot;10&quot;}\"",
                        "::code-comment{title=&quot;[P2] A \\&quot;b\\&quot;&quot; file=/w/a.rs start=10}"
                    )
                ),
            ),
            case(
                "::code-comment{title=\"Use \\d+ and \\\\s\" file=/w/a.rs}",
                format!(
                    "<p>{}</p>",
                    place(
                        "dir",
                        " data-name=\"code-comment\" data-arg=\"{&quot;title&quot;:&quot;Use \\\\d+ and \\\\s&quot;,&quot;file&quot;:&quot;/w/a.rs&quot;}\"",
                        "::code-comment{title=&quot;Use \\d+ and \\\\s&quot; file=/w/a.rs}"
                    )
                ),
            ),
            case(
                "so :codex-followup[Do it]{prompt=\"Run it\"} :smile: a:b{c} ::unknown{x=\"1\"} ::code-comment{never closed",
                format!(
                    "<p>so {} :smile: a:b{{c}} ::unknown{{x=&quot;1&quot;}} ::code-comment{{never closed</p>",
                    place(
                        "dir",
                        " data-name=\"codex-followup\" data-label=\"Do it\" data-arg=\"{&quot;prompt&quot;:&quot;Run it&quot;}\"",
                        ":codex-followup[Do it]{prompt=&quot;Run it&quot;}"
                    )
                ),
            ),
            // (pictures and films, from a file or the net)
            case(
                "![shot](/w/shot.png) ![](clip.mp4 \"A clip\") ![r](https://a.example/x.png) ![b](javascript:1)",
                format!(
                    "<p>{} {} {} ![b](javascript:1)</p>",
                    named(
                        " data-src=\"/w/shot.png\" data-alt=\"shot\"",
                        "shot",
                        "/w/shot.png"
                    ),
                    place(
                        "media",
                        " data-src=\"clip.mp4\" data-title=\"A clip\"",
                        "clip.mp4"
                    ),
                    place(
                        "media",
                        " data-src=\"https://a.example/x.png\" data-alt=\"r\"",
                        "r"
                    ),
                ),
            ),
            case(
                "[![CI](https://a.example/b.svg)](https://a.example/ci)",
                format!("<p>{}</p>", a("https://a.example/ci", "CI")),
            ),
        ],
        false,
        str::to_string,
    );
}

/// A link to a file leads to the file, at its line; one of another kind stays the text it is.
#[test]
fn a_link_to_a_file_names_the_file_and_its_line() {
    hold(vec![
        case(
            "[app.py](/w/app.py:12) [`a b`](</w/My File.md:3>) [r](src/a.rs#L10-L20) [n](/w/a.rs:7:2)",
            format!(
                "<p>{} {} {} {}</p>",
                file("/w/app.py", "12", "/w/app.py:12", "app.py<i>:12</i>"),
                file(
                    "/w/My File.md",
                    "3",
                    "/w/My File.md:3",
                    "<code>a b</code><i>:3</i>"
                ),
                file("src/a.rs", "10", "src/a.rs#L10-L20", "r<i>:10</i>"),
                file("/w/a.rs", "7", "/w/a.rs:7:2", "n<i>:7</i>"),
            ),
        ),
        case(
            "[app.py:12](/w/app.py:12) [x](file:///w/x%20y.md) [p](/w/My File.md) [r](./a/b.md#part)",
            format!(
                "<p>{} {} {} {}</p>",
                file("/w/app.py", "12", "/w/app.py:12", "app.py:12"),
                file("/w/x%20y.md", "", "file:///w/x%20y.md", "x"),
                file("/w/My File.md", "", "/w/My File.md", "p"),
                file("./a/b.md", "", "./a/b.md#part", "r"),
            ),
        ),
        // (one whose words are where it is says it once)
        case(
            "[/w/a.rs](/w/a.rs) [src/a.rs:3](src/a.rs:3)",
            format!(
                "<p>{} {}</p>",
                file("/w/a.rs", "", "/w/a.rs", "/w/a.rs"),
                file("src/a.rs", "3", "src/a.rs:3", "src/a.rs:3"),
            ),
        ),
        case(
            "[m](mailto:a@b.example) [d](data:text/html,x) [a](docs) [s](#part) f(x)[0](1)",
            "<p>[m](mailto:a@b.example) [d](data:text/html,x) [a](docs) [s](#part) f(x)[0](1)</p>",
        ),
        case(
            "[w](https://a.example/x \"T\") [v](<https://a.example/y>) [u](https://a.example/z)",
            format!(
                "<p>{} {} {}</p>",
                a("https://a.example/x", "w"),
                a("https://a.example/y", "v"),
                a("https://a.example/z", "u")
            ),
        ),
    ]);
}

/// An address named once, below, is led to from wherever its name stands, alone in its brackets too. One that nothing
/// points to stays where it is, a name that nothing is said of stays a word, and what stands in code is neither.
#[test]
fn an_address_named_below_is_led_to_and_none_is_lost() {
    let d = "https://a.example/d";
    hold(vec![
        case(
            "Prices: [1] and [2].\n\n[1]: https://a.example/cost\n[2]: https://a.example/more",
            format!(
                "<p>Prices: {} and {}.</p>",
                a("https://a.example/cost", "[1]"),
                a("https://a.example/more", "[2]")
            ),
        ),
        case(
            &format!("See [docs] and [nope][q], a[0].\n\n[docs]: {d}"),
            format!("<p>See {} and [nope][q], a[0].</p>", a(d, "docs")),
        ),
        case(
            &format!("[nope]\n\n[left]: {d} \"Left\""),
            format!("<p>[nope]</p><p>[left]: {} &quot;Left&quot;</p>", own(d)),
        ),
        case(
            &format!("- a\n  ```\n  [docs]: {d}\n  ```\n- b"),
            format!("<ul><li>a<pre><code>[docs]: {d}</code></pre></li><li>b</li></ul>"),
        ),
        case(
            &format!("```\n[docs]: {d}\n```\n[docs]"),
            format!("<pre><code>[docs]: {d}</code></pre><p>[docs]</p>"),
        ),
        // (nor is it pointed to by a link that has its own address, by the box of a task, or by the same words in code)
        case(
            &format!("[docs]({d}/2)\n\n[docs]: {d}"),
            format!(
                "<p>{}</p><p>[docs]: {}</p>",
                a(&format!("{d}/2"), "docs"),
                own(d)
            ),
        ),
        case(
            &format!("- [x] done\n\n[x]: {d}"),
            format!(
                "<ul><li class=\"tk\"><span class=\"tkb\">☑</span>done</li></ul><p>[x]: {}</p>",
                own(d)
            ),
        ),
        case(
            &format!("> ```\n> [docs]\n> ```\n\n[docs]: {d}\n[more]: {d}/3\n\n[more]"),
            format!(
                "<blockquote><pre><code>[docs]</code></pre></blockquote><p>[docs]: {}</p><p>{}</p>",
                own(d),
                a(&format!("{d}/3"), "more")
            ),
        ),
        // (one that only a note names, and the note is met)
        case(
            &format!("a[^1]\n\n[^1]: see [docs]\n\n[docs]: {d}"),
            format!(
                "<p>a<sup class=\"md-n\" title=\"see [docs]\">1</sup></p><ol class=\"md-notes\"><li>see {}</li></ol>",
                a(d, "docs")
            ),
        ),
        // (and one that is named only by a note that nothing names, whose words stay where they are)
        case(
            &format!("[docs]\n\n[^a]: only [docs] and [site]\n\n[docs]: {d}\n[site]: {d}/4"),
            format!(
                "<p>{}</p><p>[^a]: only {} and {}</p>",
                a(d, "docs"),
                a(d, "docs"),
                a(&format!("{d}/4"), "site")
            ),
        ),
        // (code that begins with an item and is never closed ends with it: what comes after is no code)
        case(
            &format!("- ```sh\n  echo a\n- b\n\n[docs]\n\n[docs]: {d}"),
            format!(
                "<ul><li><pre><code>echo a</code></pre></li><li>b</li></ul><p>{}</p>",
                a(d, "docs")
            ),
        ),
    ]);
}

/// What is taken out of a text before its blocks are made is looked for outside of code: which lines these are is known
/// there as the blocks will have it.
#[test]
fn which_lines_are_code_is_the_same_before_the_blocks_are_made() {
    let input = json!({"texts": [], "slow": {}, "lists": 20_000});
    let Some(out) = page::page("markdown_page.js", input) else {
        return;
    };
    let other = out["lists"].as_array().unwrap();
    assert!(other.is_empty(), "{} of them, {}", other.len(), other[0]);
}

/// The plain marks of HTML count where each is closed; a part to be opened; notes at the end; addresses named once.
#[test]
fn plain_marks_parts_and_notes() {
    hold(vec![
        case(
            "<kbd>K</kbd>, H<sub>2</sub>O, <b>open, <script>x</script> a<br>b &nbsp; &amp;copy; `&nbsp;` <ruby>漢<rt>kan</rt></ruby>",
            "<p><kbd>K</kbd>, H<sub>2</sub>O, &lt;b&gt;open, &lt;script&gt;x&lt;/script&gt; a<br>b &nbsp; &amp;copy; <code>&amp;nbsp;</code> <ruby>漢<rt>kan</rt></ruby></p>",
        ),
        case(
            "<kbd onclick=x>K</kbd> </sub>",
            "<p>&lt;kbd onclick=x&gt;K&lt;/kbd&gt; &lt;/sub&gt;</p>",
        ),
        case(
            "<details>\n<summary>More **here**</summary>\n\n- a\n</details>\nb",
            "<details class=\"md-more\"><summary>More <b>here</b></summary><ul><li>a</li></ul></details><p>b</p>",
        ),
        case(
            "<details>\nnever closed",
            "<p>&lt;details&gt;<br>never closed</p>",
        ),
        case(
            "a[^1] b[^n] c[^1] [^z]\n\n[^1]: the first\n  goes on\n[^n]: other",
            "<p>a<sup class=\"md-n\" title=\"the first goes on\">1</sup> b<sup class=\"md-n\" title=\"other\">2</sup> c<sup class=\"md-n\" title=\"the first goes on\">1</sup> [^z]</p><ol class=\"md-notes\"><li>the first goes on</li><li>other</li></ol>",
        ),
        // (two of them set in by two are two)
        case(
            "a[^1] b[^n]\n\n  [^1]: the first\n  [^n]: other\n  goes on",
            "<p>a<sup class=\"md-n\" title=\"the first\">1</sup> b<sup class=\"md-n\" title=\"other goes on\">2</sup></p><ol class=\"md-notes\"><li>the first</li><li>other goes on</li></ol>",
        ),
        case(
            "see [the docs][d], [d][] and [z][q]\n\n[d]: https://a.example/docs \"Docs\"",
            format!(
                "<p>see {}, {} and [z][q]</p>",
                a("https://a.example/docs", "the docs"),
                a("https://a.example/docs", "d")
            ),
        ),
        case(
            "_it_ and __bold__, (_a b_) snake_case_name /_build_/x __init__.py",
            "<p><i>it</i> and <b>bold</b>, (<i>a b</i>) snake_case_name /_build_/x __init__.py</p>",
        ),
        case(
            "| a | b | c |\n|:-|:-:|-:|\n| 1 | 2 | 3 |",
            "<table><thead><tr><th class=\"nw\">a</th><th class=\"nw mid\">b</th><th class=\"nw num\">c</th></tr></thead><tbody><tr><td class=\"nw\">1</td><td class=\"nw mid\">2</td><td class=\"nw num\">3</td></tr></tbody></table>",
        ),
        case(
            "a | b\n--- | ---\n1 | 2\nafter",
            "<table><thead><tr><th class=\"nw\">a</th><th class=\"nw\">b</th></tr></thead><tbody><tr><td class=\"nw\">1</td><td class=\"nw\">2</td></tr></tbody></table><p>after</p>",
        ),
    ]);
}

/// A file of Markdown is laid out with HTML too: its pictures, links and headings are read, the boxes around them left
/// out, but not in code. What someone says is not read so.
#[test]
fn a_file_of_markdown_is_read_with_its_html() {
    let text = "<p align=\"center\"><img src=\"docs/a.png\" alt=\"A [b]\" width=400></p>\n<h2 align=\"center\">Title</h2>\n<!-- not\nshown -->\n`<div>` <a href=\"x.md\">go</a>\n```\n<div>\n```";
    hold_as(
        vec![case(
            text,
            format!(
                "<p>{}</p><h6 class=\"h2\">Title</h6><p><code>&lt;div&gt;</code> {}</p><x-show kind=\"fence\"><pre><code>&lt;div&gt;</code></pre></x-show>",
                named(
                    " data-src=\"docs/a.png\" data-alt=\"A b\"",
                    "A b",
                    "docs/a.png"
                ),
                file("x.md", "", "x.md", "go"),
            ),
        )],
        true,
        str::to_string,
    );
    // (a film or a sound, by itself or with the files it is there in, of which one is shown)
    let film = |src: &str| place("media", &format!(" data-src=\"{src}\""), src);
    hold_as(
        vec![case(
            "<video src=\"a.mp4\" controls></video> <audio controls src='b.mp3'></audio>\n\n<video controls>\n<source src=\"c.mp4\" type=\"video/mp4\">\n<source src=\"c.webm\">\n</video>\n\n<picture><source srcset=\"d.png\"><img src=\"e.png\"></picture>",
            format!(
                "<p>{} {}</p><p>{}</p><p>{}</p>",
                film("a.mp4"),
                film("b.mp3"),
                film("c.mp4"),
                film("e.png")
            ),
        )],
        true,
        str::to_string,
    );
    // (a mark of a note that stands in code begins none: what follows is there)
    hold_as(
        vec![case(
            "a `<!--` b\n\n## More\n\nc `<!-- x -->` d <!-- gone -->e",
            "<p>a <code>&lt;!--</code> b</p><h6 class=\"h2\">More</h6><p>c <code>&lt;!-- x --&gt;</code> d e</p>",
        )],
        true,
        str::to_string,
    );
    // (a remark and code: the marks of the one within the other are none, whichever begins first)
    hold_as(
        vec![
            case(
                "<!-- a ` begins it --> b `c` d.\n\n## More\n\n<!-- end -->\n\ne",
                "<p> b <code>c</code> d.</p><h6 class=\"h2\">More</h6><p>e</p>",
            ),
            case(
                "a `<!-- b` c --> d <!-- e `f\ng` --> `h`",
                "<p>a <code>&lt;!-- b</code> c --&gt; d <br> <code>h</code></p>",
            ),
        ],
        true,
        str::to_string,
    );
    // (code that begins with an item and is never closed ends with it, here too)
    hold_as(
        vec![case(
            "- ```sh\n  a <b>\n- b\n\n<img src=\"e.png\">",
            format!(
                "<ul><li><x-show kind=\"fence\" data-lang=\"sh\"><pre><code>a &lt;b&gt;</code></pre></x-show></li><li>b</li></ul><p>{}</p>",
                film("e.png")
            ),
        )],
        true,
        str::to_string,
    );
    hold(vec![case("a <div> in it", "<p>a &lt;div&gt; in it</p>")]);
}

/// Lines of code within an item of a list are lines, as they were written: they are not joined as a sentence that was
/// wrapped, and nothing of them is taken away but how far in the item stands.
#[test]
fn code_in_a_list_keeps_its_lines() {
    hold(vec![
        case(
            "1. one\n   ```sh\n   cd a\n   make\n   ```\n2. two",
            "<ol><li>one<pre><code>cd a\nmake</code></pre></li><li>two</li></ol>",
        ),
        // (empty lines, a tab, and what is further in)
        case(
            "- one\n  ```\n  a:\n    b\n\n\n  x\ty\n  ```\n- two",
            "<ul><li>one<pre><code>a:\n  b\n\n\nx\ty</code></pre></li><li>two</li></ul>",
        ),
        // (after an empty line; and words after the code, which go on as a sentence again)
        case(
            "- one\n\n  ```sh\n  cd a\n  make\n  ```\n  then\n  more",
            "<ul><li><p>one</p><pre><code>cd a\nmake</code></pre><p>then more</p></li></ul>",
        ),
        // (an item that is nothing but code; code in a list within a list)
        case(
            "- ```\n  cd a\n  make\n  ```\n- b",
            "<ul><li><pre><code>cd a\nmake</code></pre></li><li>b</li></ul>",
        ),
        case(
            "- a\n  - b\n    ```sh\n    cd a\n    make\n    ```\n  - ```\n    x\n    y\n    ```\n- c",
            "<ul><li>a<ul><li>b<pre><code>cd a\nmake</code></pre></li><li><pre><code>x\ny</code></pre></li></ul></li><li>c</li></ul>",
        ),
        // (lines at the margin, as in a file written from a command, up to the line that closes the code)
        case(
            "1. one\n   ```sh\n   cat > x <<E\nline\nE\n   ```\n2. two",
            "<ol><li>one<pre><code>cat &gt; x &lt;&lt;E\nline\nE</code></pre></li><li>two</li></ol>",
        ),
        // (an item whose marks of code stand further in, a task's too: its lines begin where the marks do, or where the
        // least far in of them does)
        case(
            "-   ```py\n    def a():\n        b\n    ```\n-   two",
            "<ul><li><pre><code>def a():\n    b</code></pre></li><li>two</li></ul>",
        ),
        case(
            "-   ```py\n  def a():\n    b\n  ```",
            "<ul><li><pre><code>def a():\n  b</code></pre></li></ul>",
        ),
        case(
            "- - ```\n    a\n      b\n    ```\n- c",
            "<ul><li><ul><li><pre><code>a\n  b</code></pre></li></ul></li><li>c</li></ul>",
        ),
        case(
            "- [ ] ```sh\n  cd a\n  make\n  ```\n- [x] ```sh\n      cd b\n        make\n      ```\n\nafter",
            "<ul><li class=\"tk\"><span class=\"tkb\">☐</span><pre><code>cd a\nmake</code></pre></li><li class=\"tk\"><span class=\"tkb\">☑</span><pre><code>cd b\n  make</code></pre></li></ul><p>after</p>",
        ),
        case(
            "- [ ] one\n  ```sh\n  cd a\n  make\n  ```\n- [x] two",
            "<ul><li class=\"tk\"><span class=\"tkb\">☐</span>one<pre><code>cd a\nmake</code></pre></li><li class=\"tk\"><span class=\"tkb\">☑</span>two</li></ul>",
        ),
        // (never closed: up to the next item, or to the end; what stands at the margin after an empty line is no code)
        case(
            "- a\n  ```sh\n  x\n\n## b\nc",
            "<ul><li>a<pre><code>x</code></pre></li></ul><h6 class=\"h2\">b</h6><p>c</p>",
        ),
        case(
            "1. a\n   ```\n   x\n   y\n2. b",
            "<ol><li>a<pre><code>x\ny</code></pre></li><li>b</li></ol>",
        ),
        case(
            "1. a\n   ```\n   x\n   y",
            "<ol><li>a<pre><code>x\ny</code></pre></li></ol>",
        ),
        // (a sentence that was wrapped is one still)
        case(
            "- a long\n  sentence\n  goes on\n\n  a new one\n  goes on",
            "<ul><li><p>a long sentence goes on</p><p>a new one goes on</p></li></ul>",
        ),
    ]);
}

/// Code ends at a line with as many marks as began it, or more, and nothing else.
#[test]
fn code_ends_where_it_is_closed() {
    hold(vec![
        case(
            "````md\na\n```sh\nb\n```\nc\n````\nafter",
            "<pre><code>a\n```sh\nb\n```\nc</code></pre><p>after</p>",
        ),
        case(
            "  ```\n    a\n  b\n c\n  ```",
            "<pre><code>  a\nb\nc</code></pre>",
        ),
        // (three marks in the middle of a line, or closed on the same line, begin nothing)
        case(
            "```code``` is how\nmore",
            "<p><code>code</code> is how<br>more</p>",
        ),
        case(
            "> ```\n> a\n> b\n> ```",
            "<blockquote><pre><code>a\nb</code></pre></blockquote>",
        ),
    ]);
}

/// A quote with a name, as GitHub has it: the name alone on its first line, and only one of the five.
#[test]
fn a_quote_may_bear_a_name() {
    hold(vec![
        case(
            "> [!NOTE]\n> a\n>\n> - b",
            "<blockquote data-q=\"note\"><p>a</p><ul><li>b</li></ul></blockquote>",
        ),
        case(
            ">[!Warning]\n>a",
            "<blockquote data-q=\"warning\"><p>a</p></blockquote>",
        ),
        case("> [!NOTE] a", "<blockquote><p>[!NOTE] a</p></blockquote>"),
        case(
            "> [!\"onx=1]\n> a",
            "<blockquote><p>[!&quot;onx=1]<br>a</p></blockquote>",
        ),
        case(
            "> a\n> [!NOTE]",
            "<blockquote><p>a<br>[!NOTE]</p></blockquote>",
        ),
    ]);
}

/// An address in a sentence is a link: all of it, and nothing of the sentence.
#[test]
fn an_address_is_a_link_and_the_sentence_is_not() {
    let b = own("https://a.example/b");
    let w = own("https://a.example/w/Foo_(bar)");
    hold(vec![
        // (Chinese right before and right after it, its marks and its brackets)
        case("见https://a.example/b了解", format!("<p>见{b}了解</p>")),
        case(
            "地址：https://a.example/b，然后（https://a.example/b）。「https://a.example/b」、https://a.example/b；",
            format!("<p>地址：{b}，然后（{b}）。「{b}」、{b}；</p>"),
        ),
        case(
            "https://a.example/b。https://a.example/b",
            format!("<p>{b}。{b}</p>"),
        ),
        // (the end of a sentence, a list, quotes, what is bold)
        case(
            "See https://a.example/b. Or https://a.example/b, https://a.example/b; (https://a.example/b).",
            format!("<p>See {b}. Or {b}, {b}; ({b}).</p>"),
        ),
        case(
            "\"https://a.example/b\" 'https://a.example/b' <https://a.example/b> [https://a.example/b]?!",
            format!("<p>&quot;{b}&quot; &#39;{b}&#39; &lt;{b}&gt; [{b}]?!</p>"),
        ),
        case(
            "**https://a.example/b** *https://a.example/b* **见 https://a.example/b。**",
            format!("<p><b>{b}</b> <i>{b}</i> <b>见 {b}。</b></p>"),
        ),
        // (a bracket of its own stays, one of the sentence does not)
        case(
            "https://a.example/w/Foo_(bar) (see https://a.example/w/Foo_(bar)) [w](https://a.example/w/Foo_(bar))",
            format!(
                "<p>{w} (see {w}) {}</p>",
                a("https://a.example/w/Foo_(bar)", "w")
            ),
        ),
        // (all that an address may hold)
        case(
            "https://a.example:8080/~x/{id}/y-1.html?a=1&b=[2]&c=%E4+z#s,t",
            format!(
                "<p>{}</p>",
                own("https://a.example:8080/~x/{id}/y-1.html?a=1&amp;b=[2]&amp;c=%E4+z#s,t")
            ),
        ),
        case(
            "https://a.example/x*.js and https://a.example/y*.css",
            format!(
                "<p>{} and {}</p>",
                own("https://a.example/x*.js"),
                own("https://a.example/y*.css")
            ),
        ),
        // (what is not ASCII in it: folders and files, a query, a page with its kind in brackets, the machine's own name;
        // what only joins the sentence is the sentence's)
        case(
            "下载 https://a.example/资料/2026年报/说明-1.pdf 。看 https://a.example/s?kw=蓝牙耳机&p=1 和https://a.example/资料/甲·乙.pdf，",
            format!(
                "<p>下载 {} 。看 {} 和{}，</p>",
                own("https://a.example/资料/2026年报/说明-1.pdf"),
                own("https://a.example/s?kw=蓝牙耳机&amp;p=1"),
                own("https://a.example/资料/甲·乙.pdf")
            ),
        ),
        case(
            "https://a.example/wiki/苹果_(公司) https://a.example/wiki/Apple_(公司)。https://例子.中国/路径 打开https://例子.example。",
            format!(
                "<p>{} {}。{} 打开{}。</p>",
                own("https://a.example/wiki/苹果_(公司)"),
                own("https://a.example/wiki/Apple_(公司)"),
                own("https://例子.中国/路径"),
                own("https://例子.example")
            ),
        ),
        case(
            "https://www.例子.测试/路径 https://例子.example:8080/b，https://shop.中国。https://a.example/7月更新 https://a.example/b/12已合并",
            format!(
                "<p>{} {}，{}。{} {}已合并</p>",
                own("https://www.例子.测试/路径"),
                own("https://例子.example:8080/b"),
                own("https://shop.中国"),
                own("https://a.example/7月更新"),
                own("https://a.example/b/12")
            ),
        ),
        // (two of them with only a word of the sentence between; one that is part of another is no second one)
        case(
            "https://a.example/7月更新和https://b.example/公告。https://www.例子.测试以及https://a.example/b 从https://a.example/资料搬到https://b.example/资料",
            format!(
                "<p>{}和{}。{}以及{b} 从{}搬到{}</p>",
                own("https://a.example/7月更新"),
                own("https://b.example/公告"),
                own("https://www.例子.测试"),
                own("https://a.example/资料"),
                own("https://b.example/资料")
            ),
        ),
        case(
            "https://a.example/资料/https://b.example/x https://a.example/go?a=1&u=https://b.example/x",
            format!(
                "<p>{} {}</p>",
                own("https://a.example/资料/https://b.example/x"),
                own("https://a.example/go?a=1&amp;u=https://b.example/x")
            ),
        ),
        case(
            "https://a.example/b的说明，https://a.example了解",
            format!("<p>{b}的说明，{}了解</p>", own("https://a.example")),
        ),
        // (a word in brackets right after it is the sentence's, an ampersand at its end too, one within it is its own)
        case(
            "https://a.example/b(详见附录) https://a.example/b(see there) https://a.example/b&c=1&",
            format!(
                "<p>{b}(详见附录) {b}(see there) {}&amp;</p>",
                own("https://a.example/b&amp;c=1")
            ),
        ),
        // (marks at its end: its own, unless they are a pair's; an apostrophe within it)
        case(
            "https://a.example/v1/* https://a.example/user_name_ https://a.example/~~ https://a.example/O'Brien's",
            format!(
                "<p>{} {} {} {}</p>",
                own("https://a.example/v1/*"),
                own("https://a.example/user_name_"),
                own("https://a.example/~~"),
                own("https://a.example/O&#39;Brien&#39;s")
            ),
        ),
        case(
            "https://a.example/b**说明** *见 https://a.example/b* ~~https://a.example/b~~ _https://a.example/b_",
            format!("<p>{b}<b>说明</b> <i>见 {b}</i> <s>{b}</s> <i>{b}</i></p>"),
        ),
        case(
            "https://a.example/b,https://a.example/b",
            format!("<p>{b},{b}</p>"),
        ),
        // (brackets within brackets, where the address is named)
        case(
            "[doc](https://a.example/a_(b_(c))) [x](https://a.example/(",
            format!(
                "<p>{} [x]({}(</p>",
                a("https://a.example/a_(b_(c))", "doc"),
                own("https://a.example/")
            ),
        ),
        // (one that is another's words is linked once; code and what is bold within a link's words)
        case(
            "[https://a.example](https://a.example/b) [`x`](https://a.example/b) [**x** y](https://a.example/b)",
            format!(
                "<p>{} {} {}</p>",
                a("https://a.example/b", "https://a.example"),
                a("https://a.example/b", "<code>x</code>"),
                a("https://a.example/b", "<b>x</b> y")
            ),
        ),
        // (code is code)
        case(
            "`https://a.example/b` `[x](https://a.example/b)`",
            "<p><code>https://a.example/b</code> <code>[x](https://a.example/b)</code></p>",
        ),
        // (what only looks like one)
        case(
            "https:// https://... xhttps://a.example ftp://a.example [x](javascript:alert(1)) 「https://」",
            "<p>https:// https://... xhttps://a.example ftp://a.example [x](javascript:alert(1)) 「https://」</p>",
        ),
    ]);
}

/// What is bold may go around code and links; nothing in a text is markup, or stands for something put by.
#[test]
fn stress_goes_around_code_and_no_text_is_markup() {
    hold(vec![
        case(
            "use **`web/app.js`** and **the `x` one**, *`y`* ~~`z`~~",
            "<p>use <b><code>web/app.js</code></b> and <b>the <code>x</code> one</b>, <i><code>y</code></i> <s><code>z</code></s></p>",
        ),
        case(
            "`a ** b` ** c `*d*` 2*3*4",
            "<p><code>a ** b</code> ** c <code>*d*</code> 2*3*4</p>",
        ),
        case(
            "<img src=x onerror=alert(1)> `<b>` [<i>](https://a.example/\"x) **<s>**",
            format!(
                "<p>&lt;img src=x onerror=alert(1)&gt; <code>&lt;b&gt;</code> {} <b>&lt;s&gt;</b></p>",
                a("https://a.example/&quot;x", "&lt;i&gt;")
            ),
        ),
        case(
            "\u{1}0\u{2} `a` \u{1}1\u{2}\u{1}",
            "<p>0 <code>a</code> 1</p>",
        ),
    ]);
}

/// A heading keeps the marks that are a word's; a bar with a backslash before it does not part two cells; whatever ends
/// a line ends it.
#[test]
fn headings_tables_and_the_ends_of_lines() {
    let table = |cell: &str| {
        format!(
            "<table><thead><tr><th class=\"nw\">a</th><th class=\"nw\">b</th></tr></thead><tbody><tr><td class=\"nw\">{cell}</td><td class=\"nw\">x</td></tr></tbody></table>"
        )
    };
    hold(vec![
        case(
            "# C#\n## one ##\n### #\n#none",
            "<h6 class=\"h1\">C#</h6><h6 class=\"h2\">one</h6><h6 class=\"h3\"></h6><p>#none</p>",
        ),
        case(
            "# one\u{2028}two\u{2029}three\r\nfour",
            "<h6 class=\"h1\">one</h6><p>two<br>three<br>four</p>",
        ),
        case("|a|b|\n|---|---|\n|c \\| d|x|", table("c | d")),
        case("|a|b|\n|---|---|\n|`c | d`|x|", table("<code>c | d</code>")),
        case(
            "|a|b|\n|---|---|\n|`c \\| d`|x|",
            table("<code>c | d</code>"),
        ),
    ]);
}

/// A row of marks as long as a file is read in no time, and does not break the page.
#[test]
fn a_long_row_of_marks_is_read_in_no_time() {
    let n = 200_000;
    let slow = json!({
        "brackets": ["[", n, ""],
        "links": ["[a](https://b", n / 13, ""],
        "code": ["`a\n", n / 3, ""],
        "marks": ["`", n, "x`"],
        "stars": ["*a ", n / 3, ""],
        "dots": [".", n, "x"],
        "address": ["https://a.example/)))...&&&", n / 27, ""],
        "closing": [")", n, ""],
        "quotes": [">", n, " a"],
        "items": ["* - + ", n / 6, "a"],
        "spaces": [" ", n, "x"],
        // (a heading with a wide space in it; one of many marks; code whose marks stand far in; code in items never closed)
        "heading": ["# a", 1, format!("{}b", " ".repeat(2000))],
        "heading marks": ["# a", 1, " #".repeat(n / 2)],
        "far in": [format!("{}```\n", "\t".repeat(2000)), 1, "x\n".repeat(n / 2)],
        "items of code": ["- ```\n  x\n", n / 10, ""],
        "names": ["https://a.example/苹果_(公", n / 25, ""],
        "hosts": ["https://例子.", n / 11, ""],
        // (what a place could begin with, over and over, and none ever closed)
        "prices": ["$5 ", n / 3, ""],
        "formulas": ["\\(a", n / 3, ""],
        "wide formulas": ["\\[a", n / 3, ""],
        "formula lines": ["$$\na\n", n / 5, ""],
        "marks of an app": ["\u{e200}a\u{e202}", n / 3, ""],
        "directives": ["::code-comment{a=\"", n / 18, ""],
        "tags": ["<kbd>", n / 5, ""],
        "tags in tags": ["<b><i>", n / 6, "</b>"],
        "parts": ["<details>\n", n / 10, ""],
        "pictures": ["![a](", n / 5, ""],
        "files": ["[a](/b", n / 6, ""],
        "lines under": ["_a ", n / 3, ""],
        "notes": ["[^a]: b\n", n / 8, "[^a]"],
        "names nobody uses": ["[a]: https://a.example/\n", n / 23, ""],
        "remarks": ["<!-- `", n / 6, ""],
        "remarks closed at the end": ["<!-- `", n / 6, "\n-->"],
        "bars": ["|", n, "\n|-|"],
        "dashes": ["|", 1, format!("\n{}", "-|".repeat(n / 2))],
    });
    let Some(out) = page::page("markdown_page.js", json!({"texts": [], "slow": slow})) else {
        return;
    };
    for (name, ms) in out["slow"].as_object().unwrap() {
        assert!(ms.as_f64().unwrap() < 3000.0, "{name}: {ms} ms");
    }
}
