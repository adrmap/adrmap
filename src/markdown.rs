//! Markdown → HTML for the ADR pages: GitHub-flavoured extras, syntax highlighting, Mermaid and
//! relative links to attachments.
//!
//! - Tables, task lists, strikethrough and footnotes are on.
//! - A fenced code block with a known language is highlighted at build time with `syntect`. The
//!   tokens get CSS classes (`hl-keyword`, `hl-string`, ...), no inline colours, so the colours live
//!   in `style.css` and work without JavaScript; a code block without a language stays a plain `<pre>`.
//! - A ` ```mermaid ` block becomes `<pre class="mermaid">`: the source, which `app.js` turns into a
//!   diagram in the browser (and which stays readable without JavaScript).
//! - Relative links and images (`./img/arch.png`) point into the ADR directory. Attachments are copied
//!   next to the ADR pages, so the renderer prefixes them with [`RenderCtx::link_prefix`].

use std::sync::LazyLock;

use pulldown_cmark::{CodeBlockKind, CowStr, Event, Options, Parser, Tag, TagEnd};
use syntect::html::{ClassStyle, ClassedHTMLGenerator};
use syntect::parsing::SyntaxSet;
use syntect::util::LinesWithEndings;

/// The syntax definitions bundled with `two-face` (those of `bat`: syntect's plus TypeScript, TOML,
/// Dockerfile, HCL, Kotlin, ...); loaded on the first highlighted block.
static SYNTAXES: LazyLock<SyntaxSet> = LazyLock::new(two_face::syntax::extra_newlines);

const CLASS_STYLE: ClassStyle = ClassStyle::SpacedPrefixed { prefix: "hl-" };

/// How to render one page.
#[derive(Debug, Clone, Copy)]
pub struct RenderCtx<'a> {
    /// Put in front of relative links and images: the path from the page to the copy of its
    /// ADR directory. ADR pages are at `adr/<id>/index.html` and attachments at `adr/<rel>`, so `../`.
    pub link_prefix: &'a str,
}

/// A rendered page body.
#[derive(Debug, Default)]
pub struct Html {
    pub html: String,
    /// The page has at least one Mermaid diagram, so it needs the Mermaid script.
    pub has_mermaid: bool,
}

/// The Markdown extensions of ADR bodies, for the pages and the search index alike.
pub fn options() -> Options {
    Options::ENABLE_TABLES
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
}

pub fn render(markdown: &str, ctx: &RenderCtx) -> Html {
    let mut has_mermaid = false;
    let mut code: Option<(String, String)> = None; // (language, text) of the open code block
    let events = Parser::new_ext(markdown, options()).filter_map(|event| match event {
        Event::Start(Tag::CodeBlock(kind)) => {
            let lang = match kind {
                CodeBlockKind::Fenced(info) => language(&info).to_string(),
                CodeBlockKind::Indented => String::new(),
            };
            code = Some((lang, String::new()));
            None
        }
        Event::Text(text) if code.is_some() => {
            code.as_mut().unwrap().1.push_str(&text);
            None
        }
        Event::End(TagEnd::CodeBlock) => {
            let (lang, text) = code.take().unwrap_or_default();
            has_mermaid |= lang == "mermaid";
            Some(Event::Html(code_block(&lang, &text).into()))
        }
        Event::Start(Tag::Link {
            link_type,
            dest_url,
            title,
            id,
        }) => Some(Event::Start(Tag::Link {
            link_type,
            dest_url: rewrite(dest_url, ctx),
            title,
            id,
        })),
        Event::Start(Tag::Image {
            link_type,
            dest_url,
            title,
            id,
        }) => Some(Event::Start(Tag::Image {
            link_type,
            dest_url: rewrite(dest_url, ctx),
            title,
            id,
        })),
        other => Some(other),
    });
    let mut html = String::new();
    pulldown_cmark::html::push_html(&mut html, events);
    Html { html, has_mermaid }
}

/// A relative link or image in an ADR body, for checking that its target exists.
#[derive(Debug, PartialEq, Eq)]
pub struct LocalLink {
    /// As written, e.g. `./img/arch%20v2.png#x`.
    pub url: String,
    /// The file it points to, relative to the ADR's directory: `./img/arch v2.png`.
    pub path: String,
    /// Byte offset in the Markdown.
    pub offset: usize,
    pub image: bool,
}

/// Every relative link and image of `markdown` (see [`is_relative`]).
pub fn local_links(markdown: &str) -> Vec<LocalLink> {
    let mut links = Vec::new();
    for (event, range) in Parser::new_ext(markdown, options()).into_offset_iter() {
        let (url, image) = match event {
            Event::Start(Tag::Link { dest_url, .. }) => (dest_url, false),
            Event::Start(Tag::Image { dest_url, .. }) => (dest_url, true),
            _ => continue,
        };
        if !is_relative(&url) {
            continue;
        }
        let path = url.split(['#', '?']).next().unwrap_or_default();
        if path.is_empty() {
            continue;
        }
        links.push(LocalLink {
            path: percent_decode(path),
            url: url.to_string(),
            offset: range.start,
            image,
        });
    }
    links
}

/// A link into the ADR directory: not absolute (`/x`), not a URL with a scheme (`https:`,
/// `mailto:`), not protocol-relative (`//host`) and not only a fragment or query (`#x`, `?x`).
pub fn is_relative(url: &str) -> bool {
    if url.is_empty() || url.starts_with(['/', '\\', '#', '?']) {
        return false;
    }
    // A scheme is letters, digits, `+`, `-` or `.` before the first `:`, and before any `/`.
    match url.find([':', '/', '?', '#']) {
        Some(i) if url.as_bytes()[i] == b':' => {
            let scheme = &url[..i];
            !(scheme.starts_with(|c: char| c.is_ascii_alphabetic())
                && scheme
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.')))
        }
        _ => true,
    }
}

fn rewrite<'a>(url: CowStr<'a>, ctx: &RenderCtx) -> CowStr<'a> {
    if !is_relative(&url) {
        return url;
    }
    let rest = url.strip_prefix("./").unwrap_or(&url);
    format!("{}{rest}", ctx.link_prefix).into()
}

/// The language of a fence's info string: `rust` for ```` ```rust ignore ```` or ```` ```rust,ignore ````.
fn language(info: &str) -> &str {
    info.split(|c: char| c.is_whitespace() || c == ',' || c == '{')
        .next()
        .unwrap_or_default()
}

fn code_block(lang: &str, code: &str) -> String {
    if lang == "mermaid" {
        return format!("<pre class=\"mermaid\">{}</pre>\n", escape(code));
    }
    if lang.is_empty() {
        return format!("<pre><code>{}</code></pre>\n", escape(code));
    }
    let class = format!("language-{}", escape(lang));
    match highlight(lang, code) {
        Some(html) => {
            format!("<pre class=\"highlight\"><code class=\"{class}\">{html}</code></pre>\n")
        }
        None => format!(
            "<pre><code class=\"{class}\">{}</code></pre>\n",
            escape(code)
        ),
    }
}

/// `code` as HTML with `hl-*` classes, or `None` for a language syntect does not know.
fn highlight(lang: &str, code: &str) -> Option<String> {
    let syntaxes = &*SYNTAXES;
    let lang = lang.to_ascii_lowercase();
    // Fence names in common use that are not a syntax's name or file extension.
    let token = match lang.as_str() {
        "shell" | "console" | "shell-session" | "zsh" => "bash",
        "csharp" | "c#" => "cs",
        other => other,
    };
    let syntax = syntaxes.find_syntax_by_token(token)?;
    let mut html = ClassedHTMLGenerator::new_with_class_style(syntax, syntaxes, CLASS_STYLE);
    for line in LinesWithEndings::from(code) {
        html.parse_html_for_line_which_includes_newline(line).ok()?;
    }
    Some(html.finalize())
}

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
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

/// Decodes `%XX` escapes (`arch%20v2.png` → `arch v2.png`); invalid ones stay as they are.
fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = &bytes[i + 1..i + 3];
            if hex.iter().all(u8::is_ascii_hexdigit) {
                let hex = std::str::from_utf8(hex).unwrap();
                out.push(u8::from_str_radix(hex, 16).unwrap());
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    const ADR_PAGE: RenderCtx = RenderCtx { link_prefix: "../" };

    fn html(markdown: &str) -> String {
        render(markdown, &ADR_PAGE).html
    }

    #[test]
    fn highlights_code_with_css_classes() {
        let out = render("```rust\nfn main() {}\n```\n", &ADR_PAGE);
        assert!(!out.has_mermaid);
        let html = out.html;
        assert!(
            html.contains("<pre class=\"highlight\"><code class=\"language-rust\">"),
            "{html}"
        );
        assert!(
            html.contains("<span class=\"hl-source hl-rust\">"),
            "{html}"
        );
        assert!(
            html.contains("hl-storage"),
            "keyword `fn` is classed: {html}"
        );
        assert!(!html.contains("style="), "no inline colours: {html}");
    }

    #[test]
    fn info_string_extras_are_ignored() {
        assert!(html("```rust,ignore\nfn x() {}\n```\n").contains("language-rust"));
        assert!(html("```Rust\nfn x() {}\n```\n").contains("hl-rust"));
    }

    #[test]
    fn highlights_common_adr_languages() {
        for lang in [
            "typescript",
            "toml",
            "dockerfile",
            "hcl",
            "yaml",
            "sql",
            "shell",
            "csharp",
        ] {
            let out = html(&format!("```{lang}\nx = 1\n```\n"));
            assert!(
                out.starts_with("<pre class=\"highlight\">"),
                "{lang}: {out}"
            );
        }
    }

    #[test]
    fn code_without_language_is_plain() {
        assert_eq!(
            html("```\n<a> & b\n```\n"),
            "<pre><code>&lt;a&gt; &amp; b\n</code></pre>\n"
        );
        assert_eq!(
            html("    indented\n"),
            "<pre><code>indented\n</code></pre>\n"
        );
    }

    #[test]
    fn unknown_language_is_plain_but_labelled() {
        assert_eq!(
            html("```nosuchlang\nx < y\n```\n"),
            "<pre><code class=\"language-nosuchlang\">x &lt; y\n</code></pre>\n"
        );
    }

    #[test]
    fn mermaid_block_is_left_for_the_browser() {
        let out = render("```mermaid\ngraph TD; A-->B\n```\n", &ADR_PAGE);
        assert!(out.has_mermaid);
        assert_eq!(
            out.html,
            "<pre class=\"mermaid\">graph TD; A--&gt;B\n</pre>\n"
        );
    }

    #[test]
    fn rewrites_relative_links_and_images() {
        let out = html("![arch](./img/arch.png) [pdf](files/x.pdf) [up](../shared/y.png)");
        assert!(out.contains("src=\"../img/arch.png\""), "{out}");
        assert!(out.contains("href=\"../files/x.pdf\""), "{out}");
        assert!(out.contains("href=\"../../shared/y.png\""), "{out}");
    }

    #[test]
    fn keeps_absolute_links() {
        let out = html("[a](https://x.org/a) [b](/b) [c](#c) [d](mailto:d@x.org) [e](//cdn/e)");
        for href in ["https://x.org/a", "/b", "#c", "mailto:d@x.org", "//cdn/e"] {
            assert!(out.contains(&format!("href=\"{href}\"")), "{href}: {out}");
        }
    }

    #[test]
    fn renders_gfm_extras() {
        let out = html(
            "| a | b |\n|---|---|\n| 1 | 2 |\n\n- [x] done\n- [ ] todo\n\n~~old~~ new[^1]\n\n[^1]: note\n",
        );
        assert!(out.contains("<table>"), "{out}");
        assert!(
            out.contains("<input disabled=\"\" type=\"checkbox\" checked=\"\"/>"),
            "{out}"
        );
        assert!(out.contains("<del>old</del>"), "{out}");
        assert!(out.contains("class=\"footnote-reference\""), "{out}");
        assert!(out.contains("class=\"footnote-definition\""), "{out}");
    }

    #[test]
    fn relative_urls() {
        for url in ["./a.png", "a.png", "../a.png", "img/a b.png", "img/a:b.png"] {
            assert!(is_relative(url), "{url}");
        }
        for url in [
            "",
            "/a",
            "#a",
            "?a",
            "//a",
            "https://a",
            "mailto:a@b",
            "data:x",
            "C:\\a",
        ] {
            assert!(!is_relative(url), "{url}");
        }
    }

    #[test]
    fn finds_local_links_with_their_offsets() {
        let md = "Text\n\n![arch](./img/arch%20v2.png) [web](https://x.org) [pdf](x.pdf#page=2) [top](#top)\n";
        let links = local_links(md);
        assert_eq!(
            links,
            [
                LocalLink {
                    url: "./img/arch%20v2.png".into(),
                    path: "./img/arch v2.png".into(),
                    offset: 6,
                    image: true,
                },
                LocalLink {
                    url: "x.pdf#page=2".into(),
                    path: "x.pdf".into(),
                    offset: md.find("[pdf]").unwrap(),
                    image: false,
                },
            ]
        );
    }

    #[test]
    fn percent_decoding() {
        assert_eq!(percent_decode("a%20b%C3%A1"), "a bá");
        assert_eq!(percent_decode("100%"), "100%");
        assert_eq!(percent_decode("%zz%2"), "%zz%2");
    }
}
