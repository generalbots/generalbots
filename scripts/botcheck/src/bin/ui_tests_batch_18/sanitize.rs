//! Rust port of #2953 mail sanitizer fixtures and source contracts.
//!
//! The shipped `00_mail_sanitize.js` is a pure filtering module. Its regular
//! expressions and DOM swap hooks are reimplemented with `regex` so the hostile
//! corpus runs without a JavaScript VM.

use regex::{Captures, Regex};

const DROP_TAGS: &[&str] = &[
    "script", "style", "link", "meta", "base", "iframe", "frame", "frameset",
    "object", "embed", "applet", "video", "audio", "source", "track", "form",
    "input", "button", "select", "textarea",
];

const URI_ATTRS: &[&str] = &[
    "href", "src", "srcset", "cite", "action", "formaction", "poster",
    "background", "data", "srcdoc", "ping", "xlink:href", "xmlns:xlink",
];

struct HostileCase {
    id: &'static str,
    html: &'static str,
    forbidden: &'static [&'static str],
}

const HOSTILE_CORPUS: &[HostileCase] = &[
    HostileCase {
        id: "tracking-pixel",
        html: r#"<p>Hello</p><img src="https://tracking.inflection.io/open?m=1" width="1" height="1">"#,
        forbidden: &["tracking.inflection.io"],
    },
    HostileCase {
        id: "remote-stylesheet",
        html: r#"<link rel="stylesheet" href="https://client-data.knak.io/assets/fonts.css">"#,
        forbidden: &["knak.io", "<link"],
    },
    HostileCase {
        id: "google-fonts",
        html: r#"<LINK HREF="https://fonts.googleapis.com/css?family=Roboto" REL="stylesheet">"#,
        forbidden: &["fonts.googleapis.com", "<link"],
    },
    HostileCase {
        id: "font-face",
        html: r#"<style>@font-face{font-family:x;src:url("https://cdn.openai.com/common/fonts/openai-sans/x.woff2")}</style><p>x</p>"#,
        forbidden: &["cdn.openai.com", "@font-face"],
    },
    HostileCase {
        id: "inline-css-url",
        html: r#"<div style="background-image:url(https://r.openai.com/pixel.gif);color:var(--id-surface-solid)">x</div>"#,
        forbidden: &["r.openai.com", "url("],
    },
    HostileCase {
        id: "srcset-and-protocol-relative",
        html: r#"<img srcset="https://email.investmentnetwork.cn/a.png 1x, //cdn.openai.com/b.png 2x" alt="x">"#,
        forbidden: &["investmentnetwork.cn", "cdn.openai.com"],
    },
    HostileCase {
        id: "protocol-relative-image",
        html: r#"<img src="//tracking.inflection.io/px.gif" alt="x">"#,
        forbidden: &["//tracking.inflection.io"],
    },
    HostileCase {
        id: "entity-obfuscated",
        html: r#"<img src="https&#58;//tracking.inflection.io/px.gif" alt="x">"#,
        forbidden: &["tracking.inflection.io"],
    },
    HostileCase {
        id: "frame-and-object",
        html: r#"<iframe src="https://cdn.openai.com/x.html"></iframe><object data="https://knak.io/x"></object>"#,
        forbidden: &["iframe", "object", "cdn.openai.com", "knak.io"],
    },
    HostileCase {
        id: "meta-refresh",
        html: r#"<meta http-equiv="refresh" content="0;url=https://tracking.inflection.io/redir">"#,
        forbidden: &["meta", "tracking.inflection.io"],
    },
    HostileCase {
        id: "anchor-href",
        html: r#"<a href="https://r.openai.com/click">Read</a>"#,
        forbidden: &["r.openai.com"],
    },
];

pub fn decode_entities(value: &str) -> String {
    let hex = Regex::new(r"(?i)&#x([0-9a-f]+);").expect("hex entity regex");
    let out = hex.replace_all(value, |caps: &Captures| {
        let parsed = u32::from_str_radix(&caps[1], 16).ok().and_then(char::from_u32);
        parsed.map(|c| c.to_string()).unwrap_or_default()
    });
    let dec = Regex::new(r"&#([0-9]+);").expect("decimal entity regex");
    let out = dec.replace_all(&out, |caps: &Captures| {
        let parsed = caps[1].parse::<u32>().ok().and_then(char::from_u32);
        parsed.map(|c| c.to_string()).unwrap_or_default()
    });
    let out = Regex::new(r"(?i)&colon;")
        .expect("colon entity")
        .replace_all(&out, ":");
    let out = Regex::new(r"(?i)&sol;")
        .expect("slash entity")
        .replace_all(&out, "/");
    out.into_owned()
}

pub fn is_external_url(value: &str) -> bool {
    let decoded = decode_entities(value);
    let val: String = decoded
        .chars()
        .filter(|ch| {
            let code = *ch as u32;
            code > 0x20 && code != 0xA0
        })
        .flat_map(char::to_lowercase)
        .collect();
    if val.is_empty() {
        return false;
    }
    if val.starts_with("http://") || val.starts_with("https://") || val.starts_with("//") {
        return true;
    }
    let first_two: Vec<char> = val.chars().take(2).collect();
    if first_two.len() == 2 && first_two.iter().all(|ch| *ch == '/' || *ch == '\\') {
        return true;
    }
    for scheme in [
        "blob:", "filesystem:", "about:", "chrome:", "resource:",
        "view-source:", "javascript:", "vbscript:",
    ] {
        if val.starts_with(scheme) {
            return true;
        }
    }
    if val.starts_with("data:") {
        let allowed = Regex::new(r"^data:image/(png|jpe?g|gif|webp|bmp)[;,]")
            .expect("data image regex");
        return !allowed.is_match(&val);
    }
    false
}

pub fn strip_css(value: &str) -> String {
    let out = Regex::new(r"(?i)@import\b[^;]*;?")
        .expect("import regex")
        .replace_all(value, "")
        .into_owned();
    let out = Regex::new(r"(?i)@font-face\b[^}]*}")
        .expect("font-face regex")
        .replace_all(&out, "")
        .into_owned();
    let url_re = Regex::new(r#"(?i)url\(\s*(['"]?)([^'")]*)(['"]?)\s*\)"#)
        .expect("css url regex");
    let out = url_re
        .replace_all(&out, |caps: &Captures| {
            if is_external_url(&caps[2]) {
                String::new()
            } else {
                caps[0].to_string()
            }
        })
        .into_owned();
    let urls = Regex::new(r#"(?i)(?:https?:)?//[^\s'")]+"#).expect("css external regex");
    for matched in urls.find_iter(&out) {
        if is_external_url(matched.as_str()) {
            return String::new();
        }
    }
    out.trim().to_string()
}

fn strip_tag(tag_text: &str) -> String {
    let name_re = Regex::new(r"(?i)^<\s*/?\s*([a-z][\w:-]*)").expect("tag name regex");
    let name_match = match name_re.captures(tag_text) {
        Some(capture) => capture,
        None => return String::new(),
    };
    let tag = name_match[1].to_lowercase();
    if DROP_TAGS.contains(&tag.as_str()) {
        return String::new();
    }
    let attr_re = Regex::new(r#"([:\w-]+)\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+))"#)
        .expect("attribute regex");
    let out = attr_re
        .replace_all(tag_text, |caps: &Captures| {
            let attr = &caps[1];
            let name = attr.to_lowercase();
            let value = caps
                .get(2)
                .or_else(|| caps.get(3))
                .or_else(|| caps.get(4))
                .map(|matched| matched.as_str())
                .unwrap_or("");
            if name == "style" {
                let css = strip_css(value);
                if css.is_empty() {
                    String::new()
                } else {
                    format!("{attr}=\"{}\"", css.replace('"', "&quot;"))
                }
            } else if name.starts_with("on") {
                String::new()
            } else if URI_ATTRS.contains(&name.as_str()) && is_external_url(value) {
                String::new()
            } else {
                caps[0].to_string()
            }
        })
        .into_owned();
    if tag == "img" {
        let src_re = Regex::new(r"(?i)\bsrc\s*=").expect("img src regex");
        if !src_re.is_match(&out) {
            return String::new();
        }
    }
    out
}

pub fn strip_remote(input: &str) -> String {
    let out = Regex::new(r"(?is)<style\b[^>]*>.*?</style\s*>")
        .expect("style element")
        .replace_all(input, "")
        .into_owned();
    let out = Regex::new(r"(?is)<script\b[^>]*>.*?</script\s*>")
        .expect("script element")
        .replace_all(&out, "")
        .into_owned();
    let out = Regex::new(r"(?s)<!--.*?-->")
        .expect("comment")
        .replace_all(&out, "")
        .into_owned();
    let out = Regex::new(r"(?s)<\?.*?\?>")
        .expect("processing instruction")
        .replace_all(&out, "")
        .into_owned();
    let tags = Regex::new(r#"<(?:[^>"']|"[^"]*"|'[^']*')*>"#).expect("tag regex");
    tags.replace_all(&out, |caps: &Captures| strip_tag(&caps[0]))
        .into_owned()
}

pub fn escape_text(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

pub fn html(input: &str) -> String {
    let scrubbed = strip_remote(input);
    escape_text(&scrubbed)
}

pub fn escape_js_attr(input: &str) -> String {
    let value = escape_text(input).replace("&#39;", "'");
    value.replace('\\', "\\\\").replace('\'', "\\'")
}

fn find_mail_body_open(html: &str, from: usize) -> Option<(usize, usize)> {
    let lower = html.to_ascii_lowercase();
    let mut search = from;
    while let Some(offset) = lower[search..].find("<div") {
        let start = search + offset;
        let after = start + 4;
        let boundary = lower[after..]
            .chars()
            .next()
            .map(|ch| !ch.is_ascii_alphanumeric() && ch != '_')
            .unwrap_or(true);
        if !boundary {
            search = after;
            continue;
        }
        let mut j = after;
        let mut quote: Option<char> = None;
        while j < html.len() {
            let ch = html[j..].chars().next().unwrap_or(' ');
            if let Some(active) = quote {
                if ch == active {
                    quote = None;
                }
            } else if ch == '"' || ch == '\'' {
                quote = Some(ch);
            } else if ch == '>' {
                break;
            }
            j += ch.len_utf8();
        }
        if j >= html.len() {
            return None;
        }
        let end = j + 1;
        let tag_text = &html[start..end];
        let class_re = Regex::new(r#"(?i)\bclass\s*=\s*"([^"]*)""#).expect("class regex");
        let is_body = class_re
            .captures(tag_text)
            .map(|capture| {
                capture[1]
                    .split_whitespace()
                    .any(|name| name.eq_ignore_ascii_case("mail-body"))
            })
            .unwrap_or(false);
        if is_body {
            return Some((start, end));
        }
        search = end;
    }
    None
}

fn find_body_close(html: &str, start: usize) -> Option<usize> {
    let tag_re = Regex::new(r"(?i)</?div\b[^>]*>").expect("div tag regex");
    let mut depth = 1i32;
    for matched in tag_re.find_iter(&html[start..]) {
        let text = matched.as_str();
        let absolute = start + matched.start();
        if text.len() >= 5 && text[..5].eq_ignore_ascii_case("</div") {
            depth -= 1;
        } else {
            let self_closing = Regex::new(r"/\s*>$")
                .map(|regex| regex.is_match(text))
                .unwrap_or(false);
            if !self_closing {
                depth += 1;
            }
        }
        if depth == 0 {
            return Some(absolute);
        }
    }
    None
}

pub fn clean_fragment(fragment: &str) -> String {
    let mut pieces: Vec<String> = Vec::new();
    let mut cursor = 0usize;
    let mut search = 0usize;
    while let Some((open_start, open_end)) = find_mail_body_open(fragment, search) {
        let Some(close_start) = find_body_close(fragment, open_end) else {
            search = open_end;
            continue;
        };
        pieces.push(fragment[cursor..open_end].to_string());
        pieces.push(strip_remote(&fragment[open_end..close_start]));
        cursor = close_start;
        search = close_start;
    }
    if pieces.is_empty() {
        return fragment.to_string();
    }
    pieces.push(fragment[cursor..].to_string());
    pieces.join("")
}

pub fn has_token(output: &str, token: &str) -> bool {
    output.to_lowercase().contains(&token.to_lowercase())
}

#[cfg(test)]
mod tests;
