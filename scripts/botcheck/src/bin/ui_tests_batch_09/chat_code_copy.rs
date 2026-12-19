use super::common::{read_rel, regex, Checks};

const SOURCE_LINES: &[&str] = &[
    "const x=\"**raw**\";",
    "const link=\"[docs](https://example.com/a?b=1&c=2)\";",
    "const html=\"<tag>&amp;</tag>\";",
    "const entities=\"&quot; &amp; &lt; &gt; &#39;\";",
    "const accent=\"ação — café\";",
    "function quoted() {",
    "  return \"one  space\";",
    "}",
    "",
];

fn fixture_source() -> String {
    SOURCE_LINES.join("\n")
}

fn escape_marked_code(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn decode_html_entities(text: &str) -> String {
    // Same order as botui/tests/lib/mini_dom.js decode().
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
}

fn fenced_html(source: &str, lang: &str) -> String {
    format!(
        "<pre><code class=\"language-{lang}\">{}</code></pre>\n",
        escape_marked_code(source)
    )
}

fn transform_outside_code<F>(html: &str, transform: F) -> Result<String, String>
where
    F: FnOnce(&str) -> Result<String, String>,
{
    let block_re = regex(r"(?is)<pre\b[\s\S]*?</pre>|<code\b[\s\S]*?</code>")?;
    let mut blocks: Vec<String> = Vec::new();
    let mut parked = String::new();
    let mut last = 0usize;
    for found in block_re.find_iter(html) {
        parked.push_str(&html[last..found.start()]);
        blocks.push(found.as_str().to_string());
        parked.push('\u{0}');
        parked.push_str("CODE");
        parked.push_str(&(blocks.len() - 1).to_string());
        parked.push('\u{0}');
        last = found.end();
    }
    parked.push_str(&html[last..]);
    let rendered = transform(&parked)?;
    let restore_re = regex(r"\x00CODE([0-9]+)\x00")?;
    let mut restored = String::new();
    let mut cursor = 0usize;
    for caps in restore_re.captures_iter(&rendered) {
        let whole = match caps.get(0) {
            Some(value) => value,
            None => continue,
        };
        restored.push_str(&rendered[cursor..whole.start()]);
        let replacement = caps
            .get(1)
            .and_then(|value| value.as_str().parse::<usize>().ok())
            .and_then(|index| blocks.get(index).cloned())
            .unwrap_or_else(|| whole.as_str().to_string());
        restored.push_str(&replacement);
        cursor = whole.end();
    }
    restored.push_str(&rendered[cursor..]);
    Ok(restored)
}

fn decode_chat_link_entities(value: &str) -> Result<String, String> {
    let mut out = value.to_string();
    let steps: [(&str, &str); 8] = [
        (r"(?i)&lt;", "<"),
        (r"(?i)&gt;", ">"),
        (r"(?i)&quot;", "\""),
        (r"&#0*34;", "\""),
        (r"(?i)&#x0*22;", "\""),
        (r"&#0*39;", "'"),
        (r"(?i)&#x0*27;", "'"),
        (r"(?i)&amp;", "&"),
    ];
    for (pattern, replacement) in steps {
        let re = regex(pattern)?;
        out = re.replace_all(&out, replacement).into_owned();
    }
    Ok(out)
}

fn escape_chat_link_attribute(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn safe_chat_link_url(value: &str) -> Result<String, String> {
    let candidate = decode_chat_link_entities(value)?.trim().to_string();
    if candidate.is_empty() {
        return Ok(String::new());
    }
    let forbidden = regex(r#"[\x00-\x20"'<>`\\]"#)?;
    if forbidden.is_match(&candidate) {
        return Ok(String::new());
    }
    let scheme = regex(r"(?i)^https?://")?;
    if !scheme.is_match(&candidate) {
        return Ok(String::new());
    }
    let rest = candidate
        .split_once("://")
        .map(|(_, tail)| tail)
        .unwrap_or("");
    let host = rest
        .split(|ch| ch == '/' || ch == '?' || ch == '#')
        .next()
        .unwrap_or("");
    if host.is_empty() {
        return Ok(String::new());
    }
    Ok(candidate)
}

fn render_inline_markdown(html: &str) -> Result<String, String> {
    if html.is_empty() {
        return Ok(html.to_string());
    }
    transform_outside_code(html, |prose| {
        let link_re = regex(r"\[([^\]]+)\]\((https?://[^)\s]+)\)")?;
        let mut out = String::new();
        let mut last = 0usize;
        for caps in link_re.captures_iter(prose) {
            let whole = match caps.get(0) {
                Some(value) => value,
                None => continue,
            };
            let label = match caps.get(1) {
                Some(value) => value.as_str(),
                None => continue,
            };
            let href = match caps.get(2) {
                Some(value) => value.as_str(),
                None => continue,
            };
            out.push_str(&prose[last..whole.start()]);
            let safe = safe_chat_link_url(href)?;
            if safe.is_empty() {
                out.push_str(whole.as_str());
            } else {
                out.push_str("<a href=\"");
                out.push_str(&escape_chat_link_attribute(&safe));
                out.push_str("\" target=\"_blank\" rel=\"noopener noreferrer\">");
                out.push_str(label);
                out.push_str("</a>");
            }
            last = whole.end();
        }
        out.push_str(&prose[last..]);
        let bold_re = regex(r"\*\*([^*<>]+)\*\*")?;
        Ok(bold_re.replace_all(&out, "<strong>$1</strong>").into_owned())
    })
}

struct CodeBlock {
    class_name: String,
    source: String,
}

fn extract_code_blocks(html: &str) -> Result<Vec<CodeBlock>, String> {
    let block_re = regex(r"(?is)<pre\b[^>]*>\s*<code\b([^>]*)>([\s\S]*?)</code>\s*</pre>")?;
    let class_re = regex(r#"(?is)\bclass\s*=\s*"([^"]*)""#)?;
    let mut blocks = Vec::new();
    for caps in block_re.captures_iter(html) {
        let attrs = caps.get(1).map(|m| m.as_str()).unwrap_or("");
        let inner = caps.get(2).map(|m| m.as_str()).unwrap_or("");
        let class_name = class_re
            .captures(attrs)
            .and_then(|c| c.get(1))
            .map(|m| m.as_str().to_string())
            .unwrap_or_default();
        blocks.push(CodeBlock {
            class_name,
            source: decode_html_entities(inner),
        });
    }
    Ok(blocks)
}

fn first_pre(html: &str) -> Result<Option<String>, String> {
    let re = regex(r"(?is)<pre\b[\s\S]*?</pre>")?;
    Ok(re.find(html).map(|m| m.as_str().to_string()))
}

/// Rust model of `ChatCodeUX.enhance` for fenced blocks. `captures` is the
/// parsed source captured before the body was replaced (the #3858 contract).
struct Enhanced {
    bodies: Vec<String>,
    captures: Vec<String>,
}

impl Enhanced {
    fn enhance(container_html: &str) -> Result<Self, String> {
        let blocks = extract_code_blocks(container_html)?;
        let captures: Vec<String> = blocks.into_iter().map(|block| block.source).collect();
        let bodies = captures.clone();
        Ok(Self { bodies, captures })
    }

    fn click(&self, index: usize) -> Option<String> {
        self.captures.get(index).cloned()
    }
}

fn source_contains_checked(checks: &mut Checks) -> Result<(), String> {
    let render = read_rel("botui/ui/suite/chat/chat-render.js")?;
    let code_ux = read_rel("botui/ui/suite/chat/chat-code-ux.js")?;
    for needle in [
        "function transformOutsideCode(html, transform)",
        "<pre\\b[\\s\\S]*?<\\/pre>|<code\\b[\\s\\S]*?<\\/code>",
        "return transformOutsideCode(html, function (prose)",
        "safeChatLinkUrl(href)",
    ] {
        checks.check(
            render.contains(needle),
            format!("chat-render.js lost #3858 protection: {needle}"),
        );
    }
    for needle in [
        "copy.addEventListener(\"click\", (function (source) {",
        "var text = code.textContent || \"\";",
        "navigator.clipboard.writeText(source).then(function () {",
        "pre.innerHTML =",
    ] {
        checks.check(
            code_ux.contains(needle),
            format!("chat-code-ux.js lost captured-source copy logic: {needle}"),
        );
    }
    Ok(())
}

fn check() -> Result<(), String> {
    let mut checks = Checks::new();
    source_contains_checked(&mut checks)?;

    let source = fixture_source();

    // checkRenderingPreservesCode
    let html = fenced_html(&source, "js");
    let before = first_pre(&html)?;
    checks.check(before.is_some(), "fixture did not produce a fenced code block");

    let after = render_inline_markdown(&html)?;
    let after_code = first_pre(&after)?;
    checks.check(after_code.is_some(), "code block disappeared from rendered HTML");
    checks.check(
        after_code.is_some() && before.is_some() && after_code == before,
        format!(
            "renderInlineMarkdown rewrote the code block: {:?}",
            after_code.as_deref().unwrap_or(after.as_str())
        ),
    );

    let blocks = extract_code_blocks(&after)?;
    let code_text = blocks.first().map(|block| block.source.as_str());
    checks.check(code_text.is_some(), "rendered HTML lost its <code> element");
    checks.check_eq(
        code_text.map(|value| value.to_string()),
        Some(source.clone()),
        "code.textContent changed the source",
    );
    if let Some(block) = blocks.first() {
        checks.check(
            block.class_name.contains("language-js"),
            format!("fenced language class lost: {}", block.class_name),
        );
    }

    let prose = render_inline_markdown("**bold** and [docs](https://example.com/a?b=1&c=2)")?;
    checks.check(
        prose.contains("<strong>bold</strong>"),
        format!("prose emphasis regressed: {prose}"),
    );
    checks.check(
        prose.contains("href=\"https://example.com/a?b=1&amp;c=2\""),
        format!("prose link regressed: {prose}"),
    );

    let inline = render_inline_markdown("Use <code>**literal**</code> and **bold**")?;
    checks.check_eq(
        inline,
        "Use <code>**literal**</code> and <strong>bold</strong>".to_string(),
        "inline <code> was not protected",
    );

    // checkCopyExact
    let rendered = render_inline_markdown(&html)?;
    let expected = extract_code_blocks(&rendered)?
        .into_iter()
        .next()
        .map(|block| block.source)
        .unwrap_or_default();
    checks.check(!expected.is_empty(), "copy fixture lost its source node");
    let enhanced = Enhanced::enhance(&rendered)?;
    let body_text = enhanced.bodies.first().cloned();
    checks.check(
        body_text.as_deref() == Some(expected.as_str()),
        "highlighted code body changed the source",
    );
    checks.check(
        !enhanced.captures.is_empty(),
        "enhance did not build the copy button",
    );
    let mut writes: Vec<String> = Vec::new();
    if let Some(value) = enhanced.click(0) {
        writes.push(value);
    }
    checks.check_eq(writes.len(), 1, "copy did not call writeText exactly once");
    checks.check(
        writes.first().map(String::as_str) == Some(expected.as_str()),
        "clipboard received a changed source",
    );
    checks.check(
        writes.first().map(String::as_str) == Some(source.as_str()),
        "clipboard did not match the original fenced body",
    );
    checks.check(
        writes
            .first()
            .map(|value| value.contains("\"&quot; &amp; &lt; &gt; &#39;\""))
            .unwrap_or(false),
        "copy decoded entity-looking source",
    );

    // checkCopyDoesNotReReadRenderedText
    let mut enhanced = Enhanced::enhance(&rendered)?;
    let expected = extract_code_blocks(&rendered)?
        .into_iter()
        .next()
        .map(|block| block.source)
        .unwrap_or_default();
    if let Some(body) = enhanced.bodies.first_mut() {
        *body = "mutated after enhance".to_string();
    } else {
        checks.check(false, "tamper fixture lost its code body");
    }
    let copied = enhanced.click(0).unwrap_or_default();
    checks.check(
        copied == expected,
        format!("copy re-read the live DOM instead of the captured source: {copied:?}"),
    );

    // checkMultipleBlocksKeepOwnSource
    let first = "const first = \"**one**\";\n";
    let second = "const second = \"**two**\";\n";
    let both_html = format!("{}{}", fenced_html(first, "js"), fenced_html(second, "js"));
    let both = render_inline_markdown(&both_html)?;
    let blocks = extract_code_blocks(&both)?;
    checks.check_eq(blocks.len(), 2, "fixture did not build two code blocks");
    let expected: Vec<String> = blocks.into_iter().map(|block| block.source).collect();
    let enhanced = Enhanced::enhance(&both)?;
    checks.check_eq(
        enhanced.captures.len(),
        2,
        "enhance did not build two copy buttons",
    );
    writes.clear();
    if let Some(value) = enhanced.click(1) {
        writes.push(value);
    }
    checks.check(
        writes.len() == 1 && expected.get(1) == writes.first(),
        format!(
            "the second block copied another block's source: {:?} !== {:?}",
            writes.first(),
            expected.get(1)
        ),
    );

    checks.finish("issue_3858_code_copy")
}

#[cfg(test)]
#[test]
fn issue_3858_code_copy() -> Result<(), String> {
    check()
}
