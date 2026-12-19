use super::common::{read_repo, regex, Checks};

fn escape_chat_link_attribute(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn decode_chat_link_entities(value: &str) -> Result<String, String> {
    let mut out = value.to_string();
    for pattern in [
        r"(?i)&lt;",
        r"(?i)&gt;",
        r"(?i)&quot;",
        r"&#0*34;",
        r"(?i)&#x0*22;",
        r"&#0*39;",
        r"(?i)&#x0*27;",
        r"(?i)&amp;",
    ] {
        let (replacement, re_pattern) = match pattern {
            r"(?i)&lt;" => ("<", pattern),
            r"(?i)&gt;" => (">", pattern),
            r"(?i)&quot;" => ("\"", pattern),
            r"&#0*34;" => ("\"", pattern),
            r"(?i)&#x0*22;" => ("\"", pattern),
            r"&#0*39;" => ("'", pattern),
            r"(?i)&#x0*27;" => ("'", pattern),
            _ => ("&", pattern),
        };
        let re = regex(re_pattern)?;
        out = re.replace_all(&out, replacement).into_owned();
    }
    Ok(out)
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
    // The JS URL parser rejects malformed authority/port shapes such as
    // "https://" without a host. Keep the same fail-closed contract.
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
        return Ok(String::new());
    }
    let link = regex(r"\[([^\]]+)\]\((https?://[^)\s]+)\)")?;
    let mut out = String::new();
    let mut last = 0usize;
    for caps in link.captures_iter(html) {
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
        out.push_str(&html[last..whole.start()]);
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
    out.push_str(&html[last..]);
    let bold = regex(r"\*\*([^*<>]+)\*\*")?;
    Ok(bold.replace_all(&out, "<strong>$1</strong>").into_owned())
}

pub fn check() -> Result<(), String> {
    let source = read_repo("botui/ui/suite/chat/chat-render.js")?;
    let mut checks = Checks::new();
    for needle in [
        "function escapeChatLinkAttribute(",
        "function decodeChatLinkEntities(",
        "function safeChatLinkUrl(",
        "function renderInlineMarkdown(",
        "safeChatLinkUrl(href)",
        "escapeChatLinkAttribute(safeHref)",
        "rel=\"noopener noreferrer\"",
    ] {
        checks.check(
            source.contains(needle),
            format!("chat-render.js lost required linkifier code: {needle}"),
        );
    }

    let hostile = [
        "[x](https://a/\"onmouseover=\"alert(1))",
        "[x](https://a/\"onmouseover=alert(1))",
        "[x](https://a/\"onfocus=\"alert(1))",
        "[x](https://a/\"><img src=x onerror=alert(1)>)",
        "[x](https://a/<script>)",
        "[x](https://a/\\evil.example)",
        "[x](https://a/&quot;onmouseover=&quot;alert(1))",
        "[x](https://a/&#34;onmouseover=alert(1))",
    ];
    for payload in hostile {
        let out = render_inline_markdown(payload)?;
        checks.check(
            out == payload,
            format!("hostile payload was rewritten: {payload} => {out}"),
        );
        checks.check(
            !out.contains("<a "),
            format!("hostile payload became a link: {payload} => {out}"),
        );
    }

    let safe = render_inline_markdown("[docs](https://example.com/a?b=1&c=2)")?;
    checks.check(
        safe == "<a href=\"https://example.com/a?b=1&amp;c=2\" target=\"_blank\" rel=\"noopener noreferrer\">docs</a>",
        format!("safe link did not render correctly: {safe}"),
    );
    let encoded = render_inline_markdown("[docs](https://example.com/a?b=1&amp;c=2)")?;
    checks.check(
        encoded == "<a href=\"https://example.com/a?b=1&amp;c=2\" target=\"_blank\" rel=\"noopener noreferrer\">docs</a>",
        format!("entity-encoded link was double-encoded: {encoded}"),
    );

    for payload in [
        "[x](javascript:alert(1))",
        "[x](data:text/html,<script>alert(1)</script>)",
    ] {
        let out = render_inline_markdown(payload)?;
        checks.check(
            !out.contains("<a "),
            format!("non-http scheme was linkified: {payload}"),
        );
    }

    checks.check(
        render_inline_markdown("**bold**")? == "<strong>bold</strong>",
        "bold markup regressed",
    );

    for url in [
        "https://a/\"x",
        "https://a/<x>",
        "https://a/ x",
        "https://a/\\x",
        "javascript:alert(1)",
    ] {
        checks.check(
            safe_chat_link_url(url)?.is_empty(),
            format!("unsafe URL accepted: {url}"),
        );
    }
    checks.check(
        safe_chat_link_url("https://example.com/a?b=1&c=2")?
            == "https://example.com/a?b=1&c=2",
        "normal URL was rejected",
    );
    checks.check(
        safe_chat_link_url("http://example.com")? == "http://example.com",
        "http URL was rejected",
    );

    checks.finish("issue_3626_linkifier")
}
