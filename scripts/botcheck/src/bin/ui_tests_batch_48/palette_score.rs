//! Query parsing, folding, scoring and empty-reason helpers.

use super::palette_rank::Command;

#[derive(Clone, Debug)]
pub struct ParsedQuery {
    pub raw: String,
    pub assistant: bool,
    pub text: String,
    pub needle: String,
}

#[derive(Clone, Debug)]
pub struct EmptyReason {
    pub key: &'static str,
    pub text: String,
}
fn deaccent(ch: char) -> char {
    match ch {
        'á' | 'à' | 'â' | 'ã' | 'ä' | 'å' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
        'ú' | 'ù' | 'û' | 'ü' => 'u',
        'ç' => 'c',
        'ñ' => 'n',
        'ý' | 'ÿ' => 'y',
        _ => ch,
    }
}

pub fn fold(value: &str) -> String {
    let lowered: String = value.chars().flat_map(|ch| ch.to_lowercase()).collect();
    let mut out = String::new();
    for ch in lowered.chars() {
        let mapped = deaccent(ch);
        if mapped.is_whitespace() {
            if !out.is_empty() && !out.ends_with(' ') {
                out.push(' ');
            }
        } else {
            out.push(mapped);
        }
    }
    out.trim().to_string()
}

pub fn parse_query(raw: &str) -> ParsedQuery {
    let trimmed = raw.trim();
    let assistant = trimmed.starts_with('@');
    let text = if assistant {
        trimmed[1..].trim().to_string()
    } else {
        trimmed.to_string()
    };
    ParsedQuery {
        raw: raw.to_string(),
        assistant,
        needle: fold(&text),
        text,
    }
}

pub fn describe_empty(raw: &str, filtered: bool) -> EmptyReason {
    let parsed = parse_query(raw);
    if parsed.assistant && !parsed.text.is_empty() {
        return EmptyReason {
            key: "palette-empty-command",
            text: format!(
                "No command matches \"@{}\". Nothing was sent.",
                parsed.text
            ),
        };
    }
    if !raw.trim().is_empty() || filtered {
        return EmptyReason {
            key: "palette-empty",
            text: "No matching apps or commands".to_string(),
        };
    }
    EmptyReason {
        key: "palette-empty-hint",
        text: "Start typing an app or command name. Nothing runs until you press Enter."
            .to_string(),
    }
}

pub fn command_needs(command: &Command) -> Vec<String> {
    let Some(link) = command.deep_link.as_deref() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut rest = link;
    while let Some(start) = rest.find('{') {
        rest = &rest[start + 1..];
        let Some(end) = rest.find('}') else {
            break;
        };
        let token = rest[..end].trim();
        if !token.is_empty() && !token.ends_with('?') {
            out.push(token.to_string());
        }
        rest = &rest[end + 1..];
    }
    out
}

pub fn score_text(text: &str, needle: &str, allow_loose: bool) -> i32 {
    if needle.is_empty() {
        return 1;
    }
    let hay = fold(text);
    if hay.is_empty() {
        return 0;
    }
    if hay == needle {
        return 1000;
    }
    let prefix_space = format!("{needle} ");
    let prefix_dot = format!("{needle}.");
    if hay.starts_with(&prefix_space) || hay.starts_with(&prefix_dot) {
        return 760;
    }
    if hay.starts_with(needle) {
        return 700;
    }
    for word in hay
        .split(|ch: char| {
            ch.is_whitespace() || matches!(ch, '.' | '_' | '/' | '(' | ')' | '-')
        })
        .filter(|word| !word.is_empty())
    {
        if word == needle {
            return 640;
        }
        if word.starts_with(needle) {
            return 560;
        }
    }
    if hay.contains(needle) {
        return 380;
    }
    if !allow_loose {
        return 0;
    }
    let mut at = 0usize;
    for target in needle.chars() {
        let Some(offset) = hay[at..].find(target) else {
            return 0;
        };
        at += offset + target.len_utf8();
    }
    120
}

pub(crate) fn best_score(texts: &[&str], needle: &str) -> i32 {
    let mut best = 0;
    for text in texts {
        let value = score_text(text, needle, true);
        if value > best {
            best = value;
        }
    }
    best
}

pub(crate) fn command_aliases(command: &Command) -> Vec<String> {
    let mut names = Vec::new();
    if !command.name.is_empty() {
        names.push(command.name.clone());
        if let Some(last) = command.name.rsplit('.').next() {
            names.push(last.to_string());
        }
    }
    names.extend(command.aliases.iter().cloned());
    names
}
