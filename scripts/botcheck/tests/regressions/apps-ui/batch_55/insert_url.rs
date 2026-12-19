use crate::apps_ui::batch_55::folder_root::support::regex;

pub fn normalize_url(raw: &str, kind: &str) -> Option<String> {
    let mut value = raw.trim().to_string();
    if value.is_empty() || value.chars().count() > 2048 {
        return None;
    }
    if value.chars().any(|ch| {
        (ch as u32) <= 0x20
            || ch as u32 == 0x7f
            || matches!(ch, '<' | '>' | '"' | '\'' | '`')
    }) {
        return None;
    }
    if value.starts_with("//") {
        value = format!("https:{value}");
    }
    let scheme_re = regex(r"(?i)^([a-z][a-z0-9+.-]*):");
    let capture = scheme_re.captures(&value)?;
    let whole = capture.get(0)?.as_str().to_string();
    let scheme = capture.get(1)?.as_str().to_ascii_lowercase();
    let allowed: &[&str] = if kind == "image" {
        &["http", "https"]
    } else {
        &["http", "https", "mailto", "tel"]
    };
    if !allowed.contains(&scheme.as_str()) {
        return None;
    }
    let rest = &value[whole.len()..];
    if (scheme == "http" || scheme == "https") && !rest.starts_with("//") {
        return None;
    }
    if scheme == "http" || scheme == "https" {
        let host = rest[2..]
            .split(|ch| matches!(ch, '/' | '?' | '#'))
            .next()
            .unwrap_or("");
        if host.is_empty() || !host.contains('.') {
            return None;
        }
    } else if rest.is_empty() {
        return None;
    }
    Some(value)
}
