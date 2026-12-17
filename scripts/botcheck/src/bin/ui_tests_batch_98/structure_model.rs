//! Pure structure model helpers for the docs structure port.

pub(super) fn esc(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

pub(super) fn uid(prefix: &str) -> String {
    format!("{prefix}-12345678")
}

pub(super) fn translate(
    has_translator: bool,
    translated: Option<&str>,
    key: &str,
    fallback: Option<&str>,
) -> Option<String> {
    if has_translator {
        return translated.map(|value| value.to_string());
    }
    match fallback {
        Some(value) => Some(value.to_string()),
        None => Some(key.to_string()),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct LevelConfig {
    pub(super) scheme: String,
    pub(super) continue_previous: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct StructureConfig {
    pub(super) levels: Vec<LevelConfig>,
    pub(super) restart_per_section: bool,
}

pub(super) fn default_config() -> StructureConfig {
    let mut levels = Vec::new();
    for _ in 0..6 {
        levels.push(LevelConfig {
            scheme: "decimal".to_string(),
            continue_previous: false,
        });
    }
    StructureConfig {
        levels,
        restart_per_section: true,
    }
}

pub(super) fn normalize_config(stored: Option<StructureConfig>) -> StructureConfig {
    let stored = match stored {
        Some(value) => value,
        None => return default_config(),
    };
    if stored.levels.len() != 6 {
        return default_config();
    }
    let levels = stored
        .levels
        .iter()
        .map(|row| LevelConfig {
            scheme: if row.scheme == "legal" { "legal" } else { "decimal" }.to_string(),
            continue_previous: row.continue_previous,
        })
        .collect();
    StructureConfig {
        levels,
        restart_per_section: stored.restart_per_section,
    }
}

pub(super) fn format_level(counters: &[i64; 7], level: usize, scheme: &str) -> String {
    let mut parts = Vec::new();
    for i in 1..=level {
        parts.push(counters[i].to_string());
    }
    let joined = parts.join(".");
    if scheme == "legal" {
        format!("{joined}.")
    } else {
        joined
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Record {
    pub(super) level: usize,
    pub(super) restart: bool,
}

pub(super) fn compute_numbering(records: &[Record], config: &StructureConfig) -> Vec<String> {
    let mut counters = [0i64; 7];
    let mut resume_prefix: Vec<Option<[i64; 7]>> = vec![None; 7];
    let restart_per_section = config.restart_per_section;
    let mut out = Vec::new();
    for record in records {
        let level = record.level.clamp(1, 6);
        let setting = match config.levels.get(level - 1) {
            Some(value) => value.clone(),
            None => LevelConfig {
                scheme: "decimal".to_string(),
                continue_previous: false,
            },
        };
        if record.restart {
            for idx in level..=6 {
                counters[idx] = 0;
            }
            resume_prefix[level] = None;
        }
        counters[level] += 1;
        for deeper in (level + 1)..=6 {
            let deeper_setting = match config.levels.get(deeper - 1) {
                Some(value) => value.clone(),
                None => LevelConfig {
                    scheme: "decimal".to_string(),
                    continue_previous: false,
                },
            };
            if restart_per_section && !deeper_setting.continue_previous {
                counters[deeper] = 0;
                resume_prefix[deeper] = None;
            }
        }
        let continued = restart_per_section && setting.continue_previous;
        if continued && resume_prefix[level].is_none() {
            let mut prefix = [0i64; 7];
            for p in 1..level {
                prefix[p] = counters[p];
            }
            resume_prefix[level] = Some(prefix);
        }
        let mut effective = [0i64; 7];
        for i in 1..=level {
            effective[i] = if continued && i < level {
                match resume_prefix[level] {
                    Some(prefix) => prefix[i],
                    None => counters[i],
                }
            } else {
                counters[i]
            };
        }
        effective[level] = counters[level];
        out.push(format_level(&effective, level, &setting.scheme));
    }
    out
}

pub(super) fn heading_level(tag: &str) -> usize {
    let lowered = tag.to_lowercase();
    let bytes = lowered.as_bytes();
    if bytes.len() == 2 && bytes[0] == b'h' && bytes[1] >= b'1' && bytes[1] <= b'6' {
        return (bytes[1] - b'0') as usize;
    }
    0
}

#[derive(Clone, Debug)]
pub(super) struct Target {
    pub(super) id: String,
    pub(super) kind: String,
    pub(super) number: String,
    pub(super) text: String,
    pub(super) prefix: String,
    pub(super) page: String,
}

pub(super) fn kind_label(kind: &str) -> &'static str {
    match kind {
        "bookmark" => "Bookmark",
        "figure" => "Figure",
        "table" => "Table",
        _ => "Heading",
    }
}

pub(super) fn caption_kind(value: Option<&str>) -> &'static str {
    if value == Some("table") { "table" } else { "figure" }
}

pub(super) fn caption_html(kind: &str, title: &str, number: &str, id: &str) -> String {
    let prefix = format!("{} {number}", kind_label(kind));
    format!(
        "<p class=\"gb-caption\" contenteditable=\"false\" data-gb-caption=\"1\" \
         data-gb-caption-kind=\"{kind}\" data-gb-caption-id=\"{}\" data-gb-num=\"{}\" \
         data-gb-caption-title=\"{}\"><span class=\"gb-caption-prefix\">{}:</span> \
         <span class=\"gb-caption-text\">{}</span></p>",
        esc(id),
        esc(number),
        esc(title),
        esc(&prefix),
        esc(title)
    )
}

pub(super) fn label(target: &Target, format: &str) -> String {
    if format == "page" {
        return target.page.clone();
    }
    let prefix = target.prefix.as_str();
    let number = target.number.as_str();
    let text = target.text.as_str();
    if format == "text" {
        return text.to_string();
    }
    if format == "number" {
        return if !number.is_empty() {
            if !prefix.is_empty() {
                format!("{prefix} {number}")
            } else {
                number.to_string()
            }
        } else {
            text.to_string()
        };
    }
    if !number.is_empty() && !text.is_empty() {
        if !prefix.is_empty() {
            return format!("{prefix} {number}: {text}");
        }
        return format!("{number} {text}");
    }
    if !text.is_empty() {
        text.to_string()
    } else if !number.is_empty() {
        number.to_string()
    } else {
        prefix.to_string()
    }
}

pub(super) fn field_html(target: &Target, format: &str) -> String {
    let known = ["number", "text", "full", "page"];
    let fmt = if known.contains(&format) { format } else { "full" };
    let text = label(target, fmt);
    format!(
        "<span class=\"gb-field\" contenteditable=\"false\" data-gb-field=\"xref\" \
         data-gb-field-target=\"{}\" data-gb-field-kind=\"{}\" data-gb-field-format=\"{}\">\
         <span class=\"gb-field-label\">{}</span></span>",
        esc(&target.id),
        esc(&target.kind),
        fmt,
        esc(&text)
    )
}

pub(super) fn find_target<'a>(list: &'a [Target], id: &str, kind: Option<&str>) -> Option<&'a Target> {
    list.iter().find(|item| {
        item.id == id && match kind {
            Some(value) => !value.is_empty() && item.kind.as_str() == value,
            None => true,
        }
    })
}
