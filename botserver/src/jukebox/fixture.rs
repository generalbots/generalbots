use serde_json::{json, Value};

/// Deterministic local audio fixture for JukeBox QA. It is opt-in through the
/// `GB_JUKEBOX_FIXTURE` environment flag or the explicit `fixture=1` query
/// parameter, and never bypasses the real BotModels/ACE-Step path by default.
pub const FIXTURE_PREFIX: &str = "/fixture/";
pub const FIXTURE_DURATION_SECONDS: u32 = 4;
const ENV_NAME: &str = "GB_JUKEBOX_FIXTURE";
const DEFAULT_TITLE: &str = "Fixture Radio";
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
    let title = normalized_title(payload.get("title").and_then(Value::as_str));
    let preset = preset_for(&title);
    let encoded = hex_encode(title.as_bytes());
    json!({
        "job_id": format!("fixture-{preset}-{encoded}"),
        "status": "queued",
        "fixture": true,
    })
}

pub fn job_status(job_id: &str) -> Option<Value> {
    let rest = job_id.strip_prefix("fixture-")?;
    let (preset_text, encoded) = rest.split_once('-')?;
    let preset = preset_text.parse::<usize>().ok()?;
    if preset >= TONE_BYTES.len() || encoded.is_empty() || encoded.len() > MAX_TITLE_BYTES * 2 {
        return None;
    }
    if encoded.len() % 2 != 0 {
        return None;
    }
    let bytes = decode_hex(encoded)?;
    let title = String::from_utf8(bytes).ok()?;
    let title = if title.trim().is_empty() {
        DEFAULT_TITLE.to_string()
    } else {
        title
    };
    Some(json!({
        "job_id": job_id,
        "status": "succeeded",
        "fixture": true,
        "tracks": [{
            "track_id": format!("fixture-track-{preset}-{encoded}"),
            "audio_path": TONE_PATHS[preset],
            "title": title,
            "duration": FIXTURE_DURATION_SECONDS,
            "bpm": 96 + preset * 8,
            "key_scale": "C Major",
            "time_signature": 4,
            "fixture": true,
        }]
    }))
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
