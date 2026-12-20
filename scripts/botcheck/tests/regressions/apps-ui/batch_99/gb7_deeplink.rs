//! Deep-link portion of `botui/ui/suite/tests/webtest-gb7/40_behaviour.js`.

use super::support::{require_text, suite};
use regex::Regex;
use serde_json::Value;

fn rx(pattern: &str) -> Option<Regex> {
    match Regex::new(pattern) {
        Ok(value) => Some(value),
        Err(_) => None,
    }
}

fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out: Vec<u8> = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hi = (bytes[i + 1] as char).to_digit(16);
            let lo = (bytes[i + 2] as char).to_digit(16);
            if let (Some(h), Some(l)) = (hi, lo) {
                out.push((h * 16 + l) as u8);
                i += 3;
                continue;
            }
        }
        if bytes[i] == b'+' {
            out.push(b' ');
        } else {
            out.push(bytes[i]);
        }
        i += 1;
    }
    match String::from_utf8(out) {
        Ok(text) => text,
        Err(_) => String::new(),
    }
}

fn parse_deep_link_params(query: &str) -> Vec<(String, String)> {
    let mut params = Vec::new();
    if query.is_empty() {
        return params;
    }
    for pair in query.split('&') {
        let mut parts = pair.splitn(2, '=');
        let key = match parts.next() {
            Some(value) => value,
            None => "",
        };
        let value = match parts.next() {
            Some(item) => item,
            None => "",
        };
        if !key.is_empty() {
            params.push((percent_decode(key), percent_decode(value)));
        }
    }
    params
}

fn json_string_attr(value: &str) -> String {
    match serde_json::to_string(value) {
        Ok(text) => text.replace('"', "&quot;"),
        Err(_) => format!("&quot;{}&quot;", value.replace('"', "&quot;")),
    }
}

fn json_params_html(params: &[(String, String)]) -> String {
    let mut out = String::from("{");
    for (index, (key, value)) in params.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        out.push_str(&json_string_attr(key));
        out.push(':');
        out.push_str(&json_string_attr(value));
    }
    out.push('}');
    out
}

fn render_deep_links(html: &str) -> String {
    let pattern = match rx(r#"(?is)<a\s+[^>]*href="app://([^"]*)"[^>]*>([\s\S]*?)</a>"#) {
        Some(value) => value,
        None => return html.to_string(),
    };
    let mut out = String::new();
    let mut last = 0usize;
    for caps in pattern.captures_iter(html) {
        let whole = match caps.get(0) {
            Some(value) => value,
            None => continue,
        };
        out.push_str(&html[last..whole.start()]);
        let target = match caps.get(1) {
            Some(value) => value.as_str(),
            None => "",
        };
        let label = match caps.get(2) {
            Some(value) => value.as_str(),
            None => "",
        };
        let mut pieces = target.splitn(2, '?');
        let app_id = match pieces.next() {
            Some(value) => value,
            None => "",
        };
        let query = match pieces.next() {
            Some(value) => value,
            None => "",
        };
        let params = parse_deep_link_params(query);
        let json = json_params_html(&params);
        out.push_str(&format!(
            r#"<button type="button" class="app-deeplink-btn" title="Open {app_id}" data-gb-app="{app_id}" data-gb-params="{json}" onclick="window.openDeepLink(this.dataset.gbApp, JSON.parse(this.dataset.gbParams))">"#
        ));
        out.push_str(&label.replace('"', "&quot;"));
        out.push_str("</button>");
        last = whole.end();
    }
    out.push_str(&html[last..]);
    out
}

#[test]
fn behave_2143_drive_save_deep_link_renders_open_button() {
    let src = suite("chat/chat-render.js");
    require_text(&src, "function renderDeepLinks(html) {", "renderDeepLinks source");
    require_text(&src, "function parseDeepLinkParams(query) {", "parseDeepLinkParams source");
    require_text(&src, "function deepLinkTargetIsReal(appId, params) {", "target validation source");
    require_text(
        &src,
        "window.openDeepLink(this.dataset.gbApp, JSON.parse(this.dataset.gbParams))",
        "button onclick source",
    );
    require_text(&src, r#"href="app:\/\/[^"]*""#, "app link pattern");

    let href = "app://drive?path=beiner.gbdrive%2Fconversations%2Fq3&scope=bot";
    let input = format!("<a href=\"{href}\">report.pdf</a>");
    let html = render_deep_links(&input);
    assert!(html.contains("data-gb-app=\"drive\""), "drive link did not become a button: {html}");
    assert!(html.contains(">report.pdf<"), "the file name must stay the link text: {html}");
    require_text(
        &html,
        "window.openDeepLink(this.dataset.gbApp, JSON.parse(this.dataset.gbParams))",
        "button calls openDeepLink",
    );
    let params_re = match rx(r#"data-gb-params="([^"]+)""#) {
        Some(value) => value,
        None => {
            assert!(false, "params regex");
            return;
        }
    };
    let raw = match params_re
        .captures(&html)
        .and_then(|caps| caps.get(1))
        .map(|m| m.as_str().replace("&quot;", "\""))
    {
        Some(value) => value,
        None => {
            assert!(false, "button carries no params: {html}");
            return;
        }
    };
    let params: Value = match serde_json::from_str(&raw) {
        Ok(value) => value,
        Err(error) => {
            assert!(false, "params JSON parses: {error} in {raw}");
            return;
        }
    };
    assert_eq!(
        params.get("path"),
        Some(&Value::String("beiner.gbdrive/conversations/q3".to_string())),
        "path param was not decoded"
    );
    assert_eq!(
        params.get("scope"),
        Some(&Value::String("bot".to_string())),
        "scope param lost"
    );
}
