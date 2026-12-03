//! Wire-value validation for a deck identity (#3169).
//!
//! A snapshot arrives in a request body, so every value is checked before it
//! reaches a slide: a colour must be a hex/rgb/hsl literal, a font a plain
//! family stack, a type step a bounded number. An invalid value is replaced by
//! the documented identity default instead of rejecting the whole request.

use super::{MAX_COLOR_CHARS, MAX_FONT_CHARS, MAX_SERIES, MAX_TYPE_STEP, MIN_TYPE_STEP};

/// Reads a type step sent as a number or as a numeric string ("16").
pub(crate) fn de_f64<'de, D>(deserializer: D) -> Result<f64, D::Error>
where
    D: serde::Deserializer<'de>,
{
    // The shell sends numbers; a form or an older client may send "16".
    let value = <Option<serde_json::Value> as serde::Deserialize>::deserialize(deserializer)?;
    Ok(match value {
        Some(serde_json::Value::Number(number)) => number.as_f64().unwrap_or(0.0),
        Some(serde_json::Value::String(text)) => text.trim().parse().unwrap_or(0.0),
        _ => 0.0,
    })
}

pub(crate) fn clean_color(value: &str, fallback: &str) -> String {
    let value = value.trim();
    let looks_like_hex = value.strip_prefix('#').is_some_and(|hex| {
        matches!(hex.len(), 3 | 6 | 8) && hex.chars().all(|c| c.is_ascii_hexdigit())
    });
    let lower = value.to_ascii_lowercase();
    let looks_like_function = (lower.starts_with("rgb(")
        || lower.starts_with("rgba(")
        || lower.starts_with("hsl(")
        || lower.starts_with("hsla("))
        && value.ends_with(')')
        && value.len() <= MAX_COLOR_CHARS
        && value.chars().all(|c| {
            c.is_ascii_alphanumeric()
                || matches!(c, '(' | ')' | ',' | '.' | '%' | '/' | ' ' | '+' | '-')
        });
    if looks_like_hex || looks_like_function {
        value.to_string()
    } else {
        fallback.to_string()
    }
}

pub(crate) fn clean_font(value: &str, fallback: &str) -> String {
    let value = value.trim();
    let safe = !value.is_empty()
        && value.len() <= MAX_FONT_CHARS
        && value.chars().all(|c| {
            c.is_ascii_alphanumeric() || matches!(c, ' ' | ',' | '-' | '_' | '"' | '\'' | '.')
        });
    if safe {
        value.to_string()
    } else {
        fallback.to_string()
    }
}

pub(crate) fn clean_step(value: f64, fallback: f64) -> f64 {
    if value.is_finite() && (MIN_TYPE_STEP..=MAX_TYPE_STEP).contains(&value) {
        value
    } else {
        fallback
    }
}

pub(crate) fn clean_series(series: &[String], accent: &str, ink: &str, muted: &str) -> Vec<String> {
    let mut cleaned: Vec<String> = series
        .iter()
        .map(|value| clean_color(value, ""))
        .filter(|value| !value.is_empty())
        .take(MAX_SERIES)
        .collect();
    if cleaned.is_empty() {
        return identity_ladder(accent, ink, muted);
    }
    if cleaned.len() < MAX_SERIES {
        let ladder = identity_ladder(accent, ink, muted);
        for index in cleaned.len()..MAX_SERIES {
            match ladder.get(index) {
                Some(color) => cleaned.push(color.clone()),
                None => cleaned.push(muted.to_string()),
            }
        }
    }
    cleaned
}

/// Same ladder as `GBIdentityTokens.series()`: the accent mixed toward the ink
/// at fixed weights, then the muted neutral.
fn identity_ladder(accent: &str, ink: &str, muted: &str) -> Vec<String> {
    let base = parse_rgb(accent);
    let target = parse_rgb(ink);
    let mut ladder: Vec<String> = [0.0, 0.18, 0.34, 0.5, 0.66]
        .into_iter()
        .map(|weight| match (base, target) {
            (Some(base), Some(target)) => hex_of(mix(base, target, weight)),
            _ => accent.to_string(),
        })
        .collect();
    ladder.push(muted.to_string());
    ladder
}

pub(crate) fn parse_rgb(color: &str) -> Option<[u8; 3]> {
    let value = color.trim();
    if let Some(hex) = value.strip_prefix('#') {
        let digits: Vec<u8> = hex
            .chars()
            .filter(|c| c.is_ascii_hexdigit())
            .map(|c| c.to_digit(16).unwrap_or(0) as u8)
            .collect();
        return match digits.len() {
            3 => Some([
                digits.first()? * 17,
                digits.get(1)? * 17,
                digits.get(2)? * 17,
            ]),
            6 | 8 => Some([
                digits.first()? * 16 + digits.get(1)?,
                digits.get(2)? * 16 + digits.get(3)?,
                digits.get(4)? * 16 + digits.get(5)?,
            ]),
            _ => None,
        };
    }
    let inner = value
        .strip_prefix("rgb")?
        .split_once('(')?
        .1
        .strip_suffix(')')?;
    let mut channels = inner.split(',').filter_map(|part| {
        let part = part.trim().trim_end_matches('%');
        part.parse::<f64>()
            .ok()
            .map(|value| value.clamp(0.0, 255.0))
    });
    Some([
        channels.next()? as u8,
        channels.next()? as u8,
        channels.next()? as u8,
    ])
}

fn mix(from: [u8; 3], to: [u8; 3], weight: f64) -> [u8; 3] {
    let weight = weight.clamp(0.0, 1.0);
    let channel = |index: usize| -> u8 {
        let start = f64::from(from[index]);
        let end = f64::from(to[index]);
        (start + (end - start) * weight).round().clamp(0.0, 255.0) as u8
    };
    [channel(0), channel(1), channel(2)]
}

fn hex_of(channels: [u8; 3]) -> String {
    let [red, green, blue] = channels;
    format!("#{red:02x}{green:02x}{blue:02x}")
}
