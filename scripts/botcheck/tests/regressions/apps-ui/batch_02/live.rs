use regex::Regex;
use serde_json::Value;

#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub lang: String,
    pub body: String,
    pub closed: bool,
}

const SVG_LANGS: [&str; 3] = ["svg", "svg+xml", "image/svg+xml"];
const HTML_LANGS: [&str; 5] = ["html", "htm", "xml", "html5", "xhtml"];

pub fn has_svg_root(body: &str) -> bool {
    Regex::new(r"(?is)^\s*(?:<\?xml[\s\S]*?\?>\s*)?(?:<!doctype[^>]*>\s*)?<svg[\s>]")
        .map(|re| re.is_match(body))
        .unwrap_or(false)
}

fn fence_lang(lang: &str, body: &str) -> String {
    let normalized = lang.to_lowercase();
    if SVG_LANGS.contains(&normalized.as_str()) {
        return "svg".to_string();
    }
    if HTML_LANGS.contains(&normalized.as_str()) {
        return if has_svg_root(body) {
            "svg".to_string()
        } else {
            normalized
        };
    }
    if normalized.is_empty() && has_svg_root(body) {
        return "svg".to_string();
    }
    normalized
}

fn is_artifact_lang(lang: &str) -> bool {
    lang == "svg" || HTML_LANGS.contains(&lang)
}

pub fn unescape_markup(text: &str) -> String {
    let mut out = text.to_string();
    if let Ok(re) = Regex::new(r"(?i)&lt;") {
        out = re.replace_all(&out, "<").to_string();
    }
    if let Ok(re) = Regex::new(r"(?i)&gt;") {
        out = re.replace_all(&out, ">").to_string();
    }
    if let Ok(re) = Regex::new(r"(?i)&quot;") {
        out = re.replace_all(&out, "\"").to_string();
    }
    if let Ok(re) = Regex::new(r"&#0*39;") {
        out = re.replace_all(&out, "'").to_string();
    }
    if let Ok(re) = Regex::new(r"(?i)&amp;") {
        out = re.replace_all(&out, "&").to_string();
    }
    out
}

pub fn escape_markup(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn detection_text(text: &str) -> String {
    let matches = Regex::new(r"(?i)&lt;\s*/?\s*(svg|html|htm|xml|!doctype)")
        .map(|re| re.is_match(text))
        .unwrap_or(false);
    if matches {
        unescape_markup(text)
    } else {
        text.to_string()
    }
}

fn find_svg_string(value: &Value, depth: usize) -> Option<String> {
    if depth > 4 {
        return None;
    }
    match value {
        Value::String(text) => {
            let has = Regex::new(r"(?i)<svg[\s>]")
                .map(|re| re.is_match(text))
                .unwrap_or(false);
            if has {
                Some(text.clone())
            } else {
                None
            }
        }
        Value::Array(items) => {
            for item in items.iter().rev() {
                if let Some(found) = find_svg_string(item, depth + 1) {
                    return Some(found);
                }
            }
            None
        }
        Value::Object(map) => {
            let preferred = [
                "svg", "content", "html", "markup", "artifact", "result", "text", "output",
            ];
            for key in preferred {
                if let Some(found) = map.get(key).and_then(|item| find_svg_string(item, depth + 1))
                {
                    return Some(found);
                }
            }
            for (key, item) in map {
                if preferred.contains(&key.as_str()) {
                    continue;
                }
                if let Some(found) = find_svg_string(item, depth + 1) {
                    return Some(found);
                }
            }
            None
        }
        _ => None,
    }
}

pub fn unwrap_json_envelope(text: &str) -> Option<String> {
    let trimmed = text.trim();
    if !(trimmed.starts_with('[') || trimmed.starts_with('{')) {
        return None;
    }
    let parsed: Value = serde_json::from_str(trimmed).ok()?;
    find_svg_string(&parsed, 0)
}

fn unfenced_text(text: &str) -> String {
    let mut out = text.to_string();
    for marker in ["```", "~~~"] {
        let escaped = regex::escape(marker);
        let complete = format!(r"(?s){escaped}[^\n]*\r?\n[\s\S]*?{escaped}");
        if let Ok(re) = Regex::new(&complete) {
            out = re.replace_all(&out, "").to_string();
        }
        let trailing = format!(r"(?s){escaped}[^\n]*\r?\n[\s\S]*\z");
        if let Ok(re) = Regex::new(&trailing) {
            out = re.replace_all(&out, "").to_string();
        }
    }
    out
}

fn dominant_svg(text: &str) -> Option<Block> {
    let open_re = Regex::new(r"(?i)<svg[\s>]").ok()?;
    let start = open_re.find(text)?.start();
    let lower = text.to_ascii_lowercase();
    let close = lower.rfind("</svg")?;
    if close < start {
        return None;
    }
    let end_offset = text[close..].find('>')?;
    let end = close + end_offset;
    let svg = text[start..=end].trim();
    if svg.chars().count() < 12 {
        return None;
    }
    let outside = format!("{}{}", &text[..start], &text[end + 1..])
        .chars()
        .filter(|ch| !ch.is_whitespace())
        .collect::<String>();
    if outside.chars().count() > svg.chars().count() {
        return None;
    }
    Some(Block {
        lang: "svg".to_string(),
        body: svg.to_string(),
        closed: true,
    })
}

fn last_fence_block(text: &str) -> Option<Block> {
    let re = Regex::new(r"(?is)(```|~~~)\s*([a-z0-9+._-]*)\s*\r?\n([\s\S]*)\z").ok()?;
    let caps = re.captures(text)?;
    let fence = caps.get(1)?.as_str();
    let raw_lang = caps.get(2).map(|m| m.as_str()).unwrap_or("");
    let rest = caps.get(3).map(|m| m.as_str()).unwrap_or("");
    let end = rest.find(fence);
    let closed = end.is_some();
    let raw_body = match end {
        Some(at) => &rest[..at],
        None => rest,
    };
    let body = raw_body.trim();
    let lang = fence_lang(raw_lang, body);
    if body.chars().count() >= 12 && is_artifact_lang(&lang) {
        Some(Block {
            lang: if lang.is_empty() { "html".to_string() } else { lang },
            body: body.to_string(),
            closed,
        })
    } else {
        None
    }
}

pub fn last_block(content: &str) -> Option<Block> {
    let mut text = detection_text(content);
    if let Some(unwrapped) = unwrap_json_envelope(&text) {
        text = detection_text(&unwrapped);
    }
    if let Some(block) = last_fence_block(&text) {
        return Some(block);
    }
    if let Ok(re) = Regex::new(
        r"(?is)^\s*((?:<\?xml[\s\S]*?\?>\s*)?(?:<!doctype[^>]*>\s*)?<svg[\s>][\s\S]*</svg\s*>)\s*\z",
    ) {
        if let Some(caps) = re.captures(&text) {
            if let Some(body) = caps.get(1) {
                let trimmed = body.as_str().trim();
                if trimmed.chars().count() >= 12 {
                    return Some(Block {
                        lang: "svg".to_string(),
                        body: trimmed.to_string(),
                        closed: true,
                    });
                }
            }
        }
    }
    if !text.contains("```") && !text.contains("~~~") {
        if let Ok(re) = Regex::new(
            r"(?is)^\s*((?:<\?xml[\s\S]*?\?>\s*)?(?:<!doctype[^>]*>\s*)?<svg[\s>][\s\S]*)\z",
        ) {
            if let Some(caps) = re.captures(&text) {
                if let Some(body) = caps.get(1) {
                    let partial = body.as_str().trim();
                    if partial.chars().count() >= 12 {
                        let closed = Regex::new(r"(?i)</svg\s*>\s*\z")
                            .map(|r| r.is_match(partial))
                            .unwrap_or(false);
                        return Some(Block {
                            lang: "svg".to_string(),
                            body: partial.to_string(),
                            closed,
                        });
                    }
                }
            }
        }
    }
    dominant_svg(&unfenced_text(&text))
}

fn remove_svg_fences(text: &str, unfinished: bool) -> String {
    let mut out = text.to_string();
    for marker in ["```", "~~~"] {
        let escaped = regex::escape(marker);
        let pattern = if unfinished {
            format!(r"(?s){escaped}[^\n]*\n([\s\S]*)\z")
        } else {
            format!(r"(?s){escaped}[^\n]*\n([\s\S]*?){escaped}")
        };
        if let Ok(re) = Regex::new(&pattern) {
            out = re
                .replace_all(&out, |caps: &regex::Captures| {
                    let body = caps.get(1).map(|m| m.as_str()).unwrap_or("");
                    let decoded = unescape_markup(body);
                    let decoded = decoded.trim();
                    if has_svg_root(decoded) || fence_lang("", decoded) == "svg" {
                        String::new()
                    } else {
                        caps.get(0).map(|m| m.as_str()).unwrap_or("").to_string()
                    }
                })
                .to_string();
        }
    }
    out
}

fn remove_empty_fences(text: &str) -> String {
    let mut out = text.to_string();
    for marker in ["```", "~~~"] {
        let escaped = regex::escape(marker);
        let pattern = format!(r"(?s){escaped}[^\n]*\n\s*{escaped}");
        if let Ok(re) = Regex::new(&pattern) {
            out = re.replace_all(&out, "").to_string();
        }
        let trailing = format!(r"(?i){escaped}\s*[a-z0-9+._-]*\s*\z");
        if let Ok(re) = Regex::new(&trailing) {
            out = re.replace_all(&out, "").to_string();
        }
    }
    out
}

pub fn strip(content: &str) -> String {
    let text = content.to_string();
    let block = match last_block(&text) {
        Some(block) => block,
        None => return text,
    };
    if unwrap_json_envelope(&text).is_some() {
        return String::new();
    }
    let mut out = text.clone();
    for variant in [block.body.clone(), escape_markup(&block.body)] {
        if let Some(at) = out.find(&variant) {
            out = format!("{}{}", &out[..at], &out[at + variant.len()..]);
            break;
        }
    }
    out = remove_svg_fences(&out, false);
    out = remove_svg_fences(&out, true);
    if block.lang == "svg" {
        for pattern in [
            r"(?is)&lt;\s*svg[\s>][\s\S]*?&lt;\s*/\s*svg\s*&gt;",
            r"(?is)<svg[\s>][\s\S]*?</svg\s*>",
            r"(?is)&lt;\s*svg[\s>][\s\S]*\z",
            r"(?is)<svg[\s>][\s\S]*\z",
            r"(?i)<\?xml[\s\S]*?\?>",
            r"(?i)<!doctype[^>]*>",
        ] {
            if let Ok(re) = Regex::new(pattern) {
                out = re.replace_all(&out, "").to_string();
            }
        }
        out = remove_empty_fences(&out);
    }
    out.trim().to_string()
}
