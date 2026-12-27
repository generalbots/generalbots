use serde_json::{json, Map, Value};

pub const DEFAULT_DURATION: u64 = 60;
pub const MIN_DURATION: u64 = 10;
pub const MAX_DURATION: u64 = 600;
pub const MAX_BRIEF_CHARS: usize = 2000;
pub const MAX_LYRICS_CHARS: usize = 4000;
pub const MAX_TITLE_CHARS: usize = 120;
pub const MAX_SOURCE_CHARS: usize = 200;
const DEFAULT_VOCAL_STYLE: &str = "expressive lead vocal";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SongMode {
    Instrumental,
    Song,
    VocalVariation,
}

impl SongMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Instrumental => "instrumental",
            Self::Song => "song",
            Self::VocalVariation => "vocal_variation",
        }
    }
}

pub fn mode_from_str(raw: &str) -> Option<SongMode> {
    let normalized = raw
        .trim()
        .to_ascii_lowercase()
        .replace('-', "_")
        .replace(' ', "_");
    match normalized.as_str() {
        "instrumental" | "inst" | "radio" | "instrumental_radio" | "music_only" => {
            Some(SongMode::Instrumental)
        }
        "song" | "full" | "vocal" | "vocals" | "complete" | "lyrics" => Some(SongMode::Song),
        "vocal_variation" | "vocalvariation" | "variation" | "vocal_variant" | "remix_vocal" => {
            Some(SongMode::VocalVariation)
        }
        _ => None,
    }
}

fn text_field(object: &Map<String, Value>, key: &str) -> Option<String> {
    object.get(key).and_then(Value::as_str).map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

fn first_text(object: &Map<String, Value>, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|key| text_field(object, key))
}

fn bool_field(object: &Map<String, Value>, key: &str) -> Option<bool> {
    match object.get(key) {
        Some(Value::Bool(value)) => Some(*value),
        Some(Value::String(raw)) => match raw.trim().to_ascii_lowercase().as_str() {
            "1" | "true" | "yes" | "on" => Some(true),
            "0" | "false" | "no" | "off" => Some(false),
            _ => None,
        },
        _ => None,
    }
}

fn truncate_chars(value: &str, max_chars: usize) -> String {
    value.chars().take(max_chars).collect()
}

fn collapse_whitespace(value: &str) -> String {
    value.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn clean_brief(raw: &str) -> String {
    truncate_chars(&collapse_whitespace(raw), MAX_BRIEF_CHARS)
}

fn clean_lyrics(raw: &str) -> String {
    truncate_chars(raw.trim(), MAX_LYRICS_CHARS)
}

fn clean_source(raw: &str) -> String {
    truncate_chars(&collapse_whitespace(raw), MAX_SOURCE_CHARS)
}

fn parse_duration(object: &Map<String, Value>) -> u64 {
    let raw = match object.get("duration") {
        Some(Value::Number(number)) => number
            .as_u64()
            .or_else(|| number.as_i64().filter(|value| *value >= 0).map(|value| value as u64))
            .or_else(|| number.as_f64().filter(|value| value.is_finite() && *value >= 0.0).map(|value| value.round() as u64))
            .unwrap_or(DEFAULT_DURATION),
        Some(Value::String(text)) => text
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|value| value.is_finite() && *value >= 0.0)
            .map(|value| value.round() as u64)
            .unwrap_or(DEFAULT_DURATION),
        _ => DEFAULT_DURATION,
    };
    raw.clamp(MIN_DURATION, MAX_DURATION)
}

/// Normalize a `/api/jukebox/generate` payload into the engine contract.
///
/// The function is idempotent: normalizing an already normalized payload
/// returns the same JSON object. Instrumental requests keep empty lyrics and
/// `instrumental=true`; song requests accept lyrics; vocal variations keep
/// the source reference and mark both `variation_of` and `vocal_variation`.
pub fn normalize_payload(payload: &Value) -> Result<Value, String> {
    let object = match payload.as_object() {
        Some(object) => object,
        None => return Err("Invalid music generation request".to_string()),
    };
    let mut out = object.clone();
    let raw_brief = first_text(object, &["brief", "description", "prompt", "idea", "text"])
        .unwrap_or_default();
    let mut brief = clean_brief(&raw_brief);
    let lyrics = clean_lyrics(object.get("lyrics").and_then(Value::as_str).unwrap_or(""));
    let variation_flag = bool_field(object, "vocal_variation") == Some(true)
        || first_text(object, &[
            "variation_of",
            "source_track_id",
            "source_job_id",
            "parent_track_id",
            "base_track_id",
            "source_audio_path",
        ])
        .is_some();
    let explicit_mode = ["mode", "kind", "song_type", "generation_mode", "type"]
        .iter()
        .find_map(|key| text_field(object, key))
        .and_then(|raw| mode_from_str(&raw));
    let instrumental_flag = bool_field(object, "instrumental");
    let mode = match explicit_mode {
        Some(mode) => mode,
        None if variation_flag => SongMode::VocalVariation,
        None if instrumental_flag == Some(true) => SongMode::Instrumental,
        None if instrumental_flag == Some(false) => SongMode::Song,
        None if !lyrics.is_empty() => SongMode::Song,
        None if !brief.is_empty() => SongMode::Song,
        None => SongMode::Instrumental,
    };
    let source = first_text(object, &[
        "variation_of",
        "source_track_id",
        "source_job_id",
        "parent_track_id",
        "base_track_id",
        "source_audio_path",
    ])
    .map(|raw| clean_source(&raw))
    .filter(|value| !value.is_empty());
    if mode == SongMode::VocalVariation && brief.is_empty() {
        if let Some(reference) = source.as_ref() {
            brief = clean_brief(&format!("Vocal variation of {reference}"));
        }
    }
    let (lyrics, vocals) = match mode {
        SongMode::Instrumental => (String::new(), false),
        SongMode::Song | SongMode::VocalVariation => (lyrics, true),
    };
    let vocal_style = match mode {
        SongMode::Instrumental => None,
        SongMode::VocalVariation => Some(
            first_text(object, &["vocal_style", "voice", "vocal_type", "vocal"])
                .map(|raw| truncate_chars(&collapse_whitespace(&raw), 120))
                .filter(|value| !value.is_empty())
                .unwrap_or_else(|| DEFAULT_VOCAL_STYLE.to_string()),
        ),
        SongMode::Song => first_text(object, &["vocal_style", "voice", "vocal_type", "vocal"])
            .map(|raw| truncate_chars(&collapse_whitespace(&raw), 120))
            .filter(|value| !value.is_empty()),
    };
    out.insert("mode".to_string(), json!(mode.as_str()));
    out.insert("instrumental".to_string(), json!(mode == SongMode::Instrumental));
    out.insert("vocals".to_string(), json!(vocals));
    out.insert("vocal_variation".to_string(), json!(mode == SongMode::VocalVariation));
    out.insert("lyrics".to_string(), json!(lyrics));
    out.insert("brief".to_string(), json!(brief));
    out.insert("description".to_string(), json!(brief));
    if !brief.is_empty() {
        let prompt = if mode == SongMode::VocalVariation {
            let style = vocal_style.as_deref().unwrap_or(DEFAULT_VOCAL_STYLE);
            format!("{brief}. Vocal variation with {style}")
        } else {
            brief.clone()
        };
        out.insert("prompt".to_string(), json!(prompt));
    }
    if let Some(style) = vocal_style {
        out.insert("vocal_style".to_string(), json!(style));
    }
    if mode == SongMode::VocalVariation {
        match source {
            Some(reference) => {
                out.insert("variation_of".to_string(), json!(reference));
                out.insert("source_track_id".to_string(), json!(reference));
            }
            None => {
                out.remove("variation_of");
                out.remove("source_track_id");
            }
        }
    } else {
        out.remove("variation_of");
        out.remove("source_track_id");
    }
    if mode == SongMode::Instrumental {
        for key in ["vocal_style", "voice", "vocal_type", "vocal"] {
            out.remove(key);
        }
    }
    if let Some(title) = text_field(object, "title") {
        let title = truncate_chars(&collapse_whitespace(&title), MAX_TITLE_CHARS);
        out.insert("title".to_string(), json!(title));
    } else if !brief.is_empty() && !out.contains_key("title") {
        out.insert("title".to_string(), json!(truncate_chars(&brief, 60)));
    }
    out.insert("duration".to_string(), json!(parse_duration(object)));
    Ok(Value::Object(out))
}

#[cfg(test)]
#[path = "payload_tests.rs"]
mod tests;
