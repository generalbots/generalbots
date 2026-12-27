use serde_json::{json, Value};

/// Deterministic local audio fixture for JukeBox QA. It is opt-in through the
/// `GB_JUKEBOX_FIXTURE` environment flag or the explicit `fixture=1` query
/// parameter, and never bypasses the real BotModels/ACE-Step path by default.
pub const FIXTURE_PREFIX: &str = "/fixture/";
pub const FIXTURE_DURATION_SECONDS: u32 = 4;
const ENV_NAME: &str = "GB_JUKEBOX_FIXTURE";
const DEFAULT_TITLE: &str = "Fixture Radio";
const DEFAULT_SONG_TITLE: &str = "Fixture Song";
const DEFAULT_VARIATION_TITLE: &str = "Vocal Variation";
const MAX_TITLE_BYTES: usize = 56;
const TONE_PATHS: [&str; 3] = [
    "/fixture/tone-0.wav",
    "/fixture/tone-1.wav",
    "/fixture/tone-2.wav",
];
const TONE_BYTES: [&[u8]; 3] = [
    include_bytes!("fixtures/tone-0.wav"),
    include_bytes!("fixtures/tone-1.wav"),
    include_bytes!("fixtures/tone-2.wav"),
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum FixtureMode {
    Instrumental,
    Song,
    VocalVariation,
}

impl FixtureMode {
    fn code(self) -> char {
        match self { Self::Instrumental => 'i', Self::Song => 's', Self::VocalVariation => 'v' }
    }
    fn name(self) -> &'static str {
        match self { Self::Instrumental => "instrumental", Self::Song => "song", Self::VocalVariation => "vocal_variation" }
    }
    fn from_code(code: char) -> Option<Self> {
        match code { 'i' => Some(Self::Instrumental), 's' => Some(Self::Song), 'v' => Some(Self::VocalVariation), _ => None }
    }
    fn from_payload(payload: &Value) -> Self {
        if let Some(raw) = payload.get("mode").and_then(Value::as_str) {
            let normalized = raw.trim().to_ascii_lowercase().replace(['-', ' '], "_");
            return match normalized.as_str() {
                "song" | "vocal" | "complete" => Self::Song,
                "vocal_variation" | "variation" | "vocal_var" => Self::VocalVariation,
                _ => Self::Instrumental,
            };
        }
        let has_source = payload
            .get("variation_of")
            .or_else(|| payload.get("source_track_id"))
            .and_then(Value::as_str)
            .map(|value| !value.trim().is_empty())
            .unwrap_or(false);
        if has_source {
            return Self::VocalVariation;
        }
        match payload.get("instrumental").and_then(Value::as_bool) {
            Some(false) => Self::Song,
            _ => Self::Instrumental,
        }
    }
    fn is_instrumental(self) -> bool { self == Self::Instrumental }
    fn has_vocals(self) -> bool { self != Self::Instrumental }
}

pub fn enabled(flag: Option<&str>) -> bool {
    let from_env = std::env::var(ENV_NAME).ok();
    enabled_with(flag, from_env.as_deref())
}

fn enabled_with(flag: Option<&str>, env_value: Option<&str>) -> bool {
    truthy(flag) || truthy(env_value)
}

fn truthy(value: Option<&str>) -> bool {
    let Some(raw) = value else {
        return false;
    };
    let normalized = raw.trim().to_ascii_lowercase();
    matches!(normalized.as_str(), "1" | "true" | "yes" | "on")
}

pub fn health() -> Value {
    json!({
        "status": "ok",
        "healthy": true,
        "engine": "fixture",
        "fixture": true,
    })
}

pub fn create_job(payload: &Value) -> Value {
    let mode = FixtureMode::from_payload(payload);
    let extended = payload.get("mode").is_some()
        || payload.get("variation_of").is_some()
        || payload.get("instrumental").and_then(Value::as_bool) == Some(false)
        || payload
            .get("lyrics")
            .and_then(Value::as_str)
            .map(|lyrics| !lyrics.trim().is_empty())
            .unwrap_or(false);
    if !extended {
        let title = normalized_title(payload.get("title").and_then(Value::as_str));
        let preset = preset_for(&title);
        let encoded = hex_encode(title.as_bytes());
        return queued_payload(
            format!("fixture-{preset}-{encoded}"),
            mode,
            payload,
        );
    }

    let title = normalized_mode_title(payload, mode);
    let encoded = hex_encode(title.as_bytes());
    let signature = payload_signature(payload, mode, &title);
    let preset = ((signature >> 8) % TONE_BYTES.len() as u64) as usize;
    let digest = format!("{:08x}", signature & 0xffff_ffff);
    let has_lyrics = mode != FixtureMode::Instrumental && payload_has_lyrics(payload);
    let lyrics_flag = if has_lyrics { 'l' } else { 'x' };
    let job_id = format!(
        "fixture-{}{}{}-{}-{}",
        mode.code(),
        preset,
        lyrics_flag,
        digest,
        encoded
    );
    queued_payload(job_id, mode, payload)
}

fn payload_has_lyrics(payload: &Value) -> bool {
    payload
        .get("lyrics")
        .and_then(Value::as_str)
        .map(|lyrics| !lyrics.trim().is_empty())
        .unwrap_or(false)
}

fn queued_payload(job_id: String, mode: FixtureMode, payload: &Value) -> Value {
    let mut body = json!({
        "job_id": job_id, "status": "queued", "fixture": true, "mode": mode.name(),
        "instrumental": mode.is_instrumental(), "vocals": mode.has_vocals(),
        "vocal_variation": mode == FixtureMode::VocalVariation,
        "has_lyrics": mode != FixtureMode::Instrumental && payload_has_lyrics(payload),
    });
    if mode == FixtureMode::VocalVariation {
        if let Some(source) = payload.get("variation_of").or_else(|| payload.get("source_track_id"))
            .and_then(Value::as_str).map(str::trim).filter(|value| !value.is_empty())
        {
            if let Value::Object(map) = &mut body {
                map.insert("variation_of".to_string(), json!(source));
            }
        }
    }
    body
}

pub fn job_status(job_id: &str) -> Option<Value> {
    let rest = job_id.strip_prefix("fixture-")?;
    if let Some((preset_text, encoded)) = rest.split_once('-') {
        if let Ok(preset) = preset_text.parse::<usize>() {
            if preset >= TONE_BYTES.len() {
                return None;
            }
            let title = decode_title(encoded)?;
            return Some(status_payload(
                job_id,
                FixtureMode::Instrumental,
                preset,
                encoded,
                &title,
                None,
                false,
            ));
        }
    }
    parse_extended_status(job_id, rest)
}

fn parse_extended_status(job_id: &str, rest: &str) -> Option<Value> {
    let mut parts = rest.splitn(3, '-');
    let head = parts.next()?;
    let digest = parts.next()?;
    let encoded = parts.next()?;
    let mut chars = head.chars();
    let mode = FixtureMode::from_code(chars.next()?)?;
    let preset_text: String = chars.collect();
    if preset_text.len() != 2 {
        return None;
    }
    let mut preset_chars = preset_text.chars();
    let preset = preset_chars.next()?.to_digit(10)? as usize;
    let has_lyrics = match preset_chars.next()? {
        'l' => true,
        'x' => false,
        _ => return None,
    };
    if preset >= TONE_BYTES.len() {
        return None;
    }
    if digest.len() != 8 || !digest.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let title = decode_title(encoded)?;
    Some(status_payload(
        job_id,
        mode,
        preset,
        encoded,
        &title,
        Some(digest),
        has_lyrics,
    ))
}

fn status_payload(
    job_id: &str,
    mode: FixtureMode,
    preset: usize,
    encoded: &str,
    title: &str,
    digest: Option<&str>,
    has_lyrics: bool,
) -> Value {
    let lyrics_present = mode != FixtureMode::Instrumental && has_lyrics;
    let track_id = match digest {
        Some(segment) => format!(
            "fixture-track-{}{}{}-{}-{}",
            mode.code(),
            preset,
            if lyrics_present { 'l' } else { 'x' },
            segment,
            encoded
        ),
        None => format!("fixture-track-{preset}-{encoded}"),
    };
    let mut track = json!({
        "track_id": track_id, "audio_path": TONE_PATHS[preset], "title": title,
        "duration": FIXTURE_DURATION_SECONDS, "bpm": 96 + preset * 8,
        "key_scale": "C Major", "time_signature": 4, "fixture": true,
        "mode": mode.name(), "instrumental": mode.is_instrumental(),
        "vocals": mode.has_vocals(), "vocal_variation": mode == FixtureMode::VocalVariation,
        "has_lyrics": lyrics_present,
    });
    if mode == FixtureMode::VocalVariation {
        if let Some(segment) = digest {
            if let Value::Object(map) = &mut track {
                map.insert("variation_of".to_string(), json!(format!("variation-{segment}")));
            }
        }
    }
    json!({
        "job_id": job_id, "status": "succeeded", "fixture": true, "mode": mode.name(),
        "instrumental": mode.is_instrumental(), "vocals": mode.has_vocals(),
        "vocal_variation": mode == FixtureMode::VocalVariation, "tracks": [track]
    })
}

fn decode_title(encoded: &str) -> Option<String> {
    if encoded.is_empty() || encoded.len() > MAX_TITLE_BYTES * 2 {
        return None;
    }
    if encoded.len() % 2 != 0 {
        return None;
    }
    let bytes = decode_hex(encoded)?;
    let title = String::from_utf8(bytes).ok()?;
    if title.trim().is_empty() {
        return Some(DEFAULT_TITLE.to_string());
    }
    Some(title)
}

pub fn is_fixture_audio_path(path: &str) -> bool {
    path.starts_with(FIXTURE_PREFIX)
}

pub fn audio(path: &str) -> Option<&'static [u8]> {
    TONE_PATHS
        .iter()
        .position(|candidate| *candidate == path)
        .map(|index| TONE_BYTES[index])
}

fn normalized_title(raw: Option<&str>) -> String {
    let trimmed = raw.map(str::trim).unwrap_or("");
    if trimmed.is_empty() {
        return DEFAULT_TITLE.to_string();
    }
    truncate_title(trimmed)
}

fn normalized_mode_title(payload: &Value, mode: FixtureMode) -> String {
    if let Some(title) = payload
        .get("title")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        return truncate_title(title);
    }
    let source_title = payload
        .get("source_title")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty());
    match mode {
        FixtureMode::Song => DEFAULT_SONG_TITLE.to_string(),
        FixtureMode::Instrumental => DEFAULT_TITLE.to_string(),
        FixtureMode::VocalVariation => match source_title {
            Some(source) => truncate_title(&format!("{source} (Vocal Variation)")),
            None => DEFAULT_VARIATION_TITLE.to_string(),
        },
    }
}

fn truncate_title(trimmed: &str) -> String {
    let mut title = String::new();
    for ch in trimmed.chars() {
        if title.len() + ch.len_utf8() > MAX_TITLE_BYTES {
            break;
        }
        title.push(ch);
    }
    title
}

fn preset_for(title: &str) -> usize {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in title.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    (hash % TONE_BYTES.len() as u64) as usize
}

fn payload_signature(payload: &Value, mode: FixtureMode, title: &str) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    hash_text(&mut hash, mode.name());
    hash_text(&mut hash, title);
    hash_value(&mut hash, payload);
    hash
}

fn hash_text(hash: &mut u64, value: &str) {
    hash_byte(hash, 1);
    hash_byte(hash, (value.len() & 0xff) as u8);
    for byte in value.as_bytes() {
        hash_byte(hash, *byte);
    }
}

fn hash_byte(hash: &mut u64, byte: u8) {
    *hash ^= u64::from(byte);
    *hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
}

fn hash_value(hash: &mut u64, value: &Value) {
    match value {
        Value::Null => hash_text(hash, "null"),
        Value::Bool(flag) => hash_text(hash, if *flag { "true" } else { "false" }),
        Value::Number(number) => hash_text(hash, &number.to_string()),
        Value::String(text) => hash_text(hash, text),
        Value::Array(items) => {
            hash_text(hash, "array");
            for item in items {
                hash_value(hash, item);
            }
        }
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            for key in keys {
                hash_text(hash, key);
                if let Some(item) = map.get(key) {
                    hash_value(hash, item);
                }
            }
        }
    }
}

fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0x0f) as usize] as char);
    }
    out
}

fn decode_hex(encoded: &str) -> Option<Vec<u8>> {
    let bytes = encoded.as_bytes();
    if bytes.len() % 2 != 0 {
        return None;
    }
    let mut out = Vec::with_capacity(bytes.len() / 2);
    for pair in bytes.chunks_exact(2) {
        let high = hex_value(pair[0])?;
        let low = hex_value(pair[1])?;
        out.push((high << 4) | low);
    }
    Some(out)
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
#[path = "fixture_tests.rs"]
mod tests;
