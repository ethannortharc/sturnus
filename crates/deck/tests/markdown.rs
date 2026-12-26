//! What agents write, as the page shows it: `md` of `web/app.js`, run by node on the ways they write it. Every address
//! here is made up (`a.example`).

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

fn hold(cases: Vec<(String, String)>) {
    let texts: Vec<&String> = cases.iter().map(|(t, _)| t).collect();
    let Some(out) = page::page("markdown_page.js", json!({"texts": texts, "slow": {}})) else {
        return;
    };
    for (i, (text, html)) in cases.iter().enumerate() {
        assert_eq!(
            out["html"][i].as_str().unwrap(),
            format!("<div class=\"md\">{html}</div>"),
            "of {text:?}"
        );
    }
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
            format!("<p>{b}<b>说明</b> <i>见 {b}</i> <s>{b}</s> _{b}_</p>"),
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
    });
    let Some(out) = page::page("markdown_page.js", json!({"texts": [], "slow": slow})) else {
        return;
    };
    for (name, ms) in out["slow"].as_object().unwrap() {
        assert!(ms.as_f64().unwrap() < 3000.0, "{name}: {ms} ms");
    }
}
