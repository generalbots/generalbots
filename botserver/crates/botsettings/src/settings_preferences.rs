//! Per-user appearance and regional preferences (theme, wallpaper, formats).
//!
//! Settings used to keep these choices only in `localStorage`, so a new device
//! or a cleared browser lost them and a seeded `user_preferences` row had no
//! reader. The keys live in `user_preferences` now and this module validates
//! them before writing so a bad accent, locale or wallpaper cannot reach the
//! page. Locale is also written by `/api/i18n/preference`; both paths use the
//! same `locale` key.

use std::sync::Arc;

use axum::extract::{Json, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json as AxumJson;
use serde::Deserialize;
use serde_json::{json, Map, Value};

use botcore::shared::state::AppState;

use super::settings_api::{get_conn, read_pref, resolve_user_id, try_write_pref};

/// Preference keys this endpoint reads and writes.
pub const PREF_KEYS: &[&str] = &[
    "theme",
    "locale",
    "wallpaper",
    "date_format",
    "time_format",
    "first_day",
];

/// Locales the suite ships (`botlib/locales/*`).
pub const LOCALES: &[&str] = &[
    "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
];

/// Wallpaper ids the Settings picker offers, plus the Photos app's `photo`.
pub const WALLPAPERS: &[&str] = &[
    "default", "mountains", "clean", "ocean", "forest", "sunset", "night", "aurora", "retro",
    "paper", "photo",
];

/// Accent ids accepted by `identity/theme.js`.
pub const ACCENTS: &[&str] = &[
    "default",
    "mindfulness",
    "aurora",
    "mica",
    "sonoma",
    "nord",
    "carbon",
    "high-contrast",
    "paper",
    "light",
    "minimal-organico",
    "glass-premium",
    "dark-glass",
    "neon-futurista",
    "orange",
    "cyberpunk",
    "retrowave",
    "vapordream",
    "y2kglow",
    "3dbevel",
    "arcadeflash",
    "discofever",
    "grungeera",
    "jazzage",
    "mellowgold",
    "midcenturymod",
    "polaroidmemories",
    "saturdaycartoons",
    "seasidepostcard",
    "typewriter",
    "xeroxui",
    "xtreegold",
];

const SCHEMES: &[&str] = &["light", "dark", "system"];
const DATE_FORMATS: &[&str] = &["MM/DD/YYYY", "DD/MM/YYYY", "YYYY-MM-DD"];
const TIME_FORMATS: &[&str] = &["12h", "24h"];
const FIRST_DAYS: &[&str] = &["sunday", "monday"];

/// A refused value, named by the preference key so the UI can point at it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrefRefused {
    pub key: &'static str,
}

impl PrefRefused {
    fn new(key: &'static str) -> Self {
        Self { key }
    }
}

struct Reply(StatusCode, AxumJson<Value>);

impl IntoResponse for Reply {
    fn into_response(self) -> Response {
        let mut response = (self.0, self.1).into_response();
        response.headers_mut().insert(
            header::CACHE_CONTROL,
            HeaderValue::from_static("private, no-store"),
        );
        response
    }
}

fn error(status: StatusCode, code: &str) -> Reply {
    Reply(status, AxumJson(json!({ "error": code })))
}

type Conn = diesel::r2d2::PooledConnection<diesel::r2d2::ConnectionManager<diesel::PgConnection>>;

fn person(state: &Arc<AppState>, headers: &HeaderMap) -> Result<(Conn, uuid::Uuid), Reply> {
    let user_id = resolve_user_id(state, headers)
        .map_err(|(status, _)| error(status, "session_required"))?;
    let conn = get_conn(state)
        .ok_or_else(|| error(StatusCode::INTERNAL_SERVER_ERROR, "database_unavailable"))?;
    Ok((conn, user_id))
}

fn is_hex_color(value: &str) -> bool {
    value.len() == 7
        && value.starts_with('#')
        && value[1..].chars().all(|c| c.is_ascii_hexdigit())
}

fn string_choice(value: &Value, allowed: &[&str], key: &'static str) -> Result<Value, PrefRefused> {
    let Some(raw) = value.as_str() else {
        return Err(PrefRefused::new(key));
    };
    let trimmed = raw.trim();
    if allowed.iter().any(|entry| *entry == trimmed) {
        Ok(Value::String(trimmed.to_string()))
    } else {
        Err(PrefRefused::new(key))
    }
}

/// Validate and normalize a theme object (`{scheme, accent, custom}`). A legacy
/// string (`dark`, `system`, or an accent id) is accepted so old local values
/// can still be moved to the server.
pub fn normalize_theme(value: &Value) -> Result<Value, PrefRefused> {
    if let Value::Object(map) = value {
        let scheme_raw = map
            .get("scheme")
            .and_then(Value::as_str)
            .unwrap_or("light")
            .trim()
            .to_ascii_lowercase();
        if !SCHEMES.contains(&scheme_raw.as_str()) {
            return Err(PrefRefused::new("theme"));
        }
        let accent_raw = map
            .get("accent")
            .and_then(Value::as_str)
            .unwrap_or("default")
            .trim()
            .to_ascii_lowercase();
        let custom = match map.get("custom").and_then(Value::as_str).map(str::trim) {
            None => None,
            Some("") => None,
            Some(text) if is_hex_color(text) => Some(text.to_ascii_uppercase()),
            Some(_) => return Err(PrefRefused::new("theme")),
        };
        if accent_raw == "custom" {
            let Some(custom) = custom else {
                return Err(PrefRefused::new("theme"));
            };
            return Ok(json!({
                "scheme": scheme_raw,
                "accent": "custom",
                "custom": custom,
            }));
        }
        if !ACCENTS.contains(&accent_raw.as_str()) {
            return Err(PrefRefused::new("theme"));
        }
        return Ok(json!({
            "scheme": scheme_raw,
            "accent": accent_raw,
            "custom": Value::Null,
        }));
    }
    if let Some(text) = value.as_str() {
        let lower = text.trim().to_ascii_lowercase();
        if SCHEMES.contains(&lower.as_str()) {
            return Ok(json!({
                "scheme": lower,
                "accent": "default",
                "custom": Value::Null,
            }));
        }
        if ACCENTS.contains(&lower.as_str()) {
            return Ok(json!({
                "scheme": "light",
                "accent": lower,
                "custom": Value::Null,
            }));
        }
    }
    Err(PrefRefused::new("theme"))
}

fn validate_field(key: &'static str, value: &Value) -> Result<Value, PrefRefused> {
    match key {
        "theme" => normalize_theme(value),
        "locale" => string_choice(value, LOCALES, "locale"),
        "wallpaper" => string_choice(value, WALLPAPERS, "wallpaper"),
        "date_format" => string_choice(value, DATE_FORMATS, "date_format"),
        "time_format" => string_choice(value, TIME_FORMATS, "time_format"),
        "first_day" => string_choice(value, FIRST_DAYS, "first_day"),
        _ => Err(PrefRefused::new("preferences")),
    }
}

#[derive(Debug, Default, Deserialize)]
pub struct PreferencesUpdate {
    #[serde(default)]
    pub theme: Option<Value>,
    #[serde(default)]
    pub locale: Option<Value>,
    #[serde(default)]
    pub wallpaper: Option<Value>,
    #[serde(default)]
    pub date_format: Option<Value>,
    #[serde(default)]
    pub time_format: Option<Value>,
    #[serde(default)]
    pub first_day: Option<Value>,
}

impl PreferencesUpdate {
    fn fields(&self) -> Vec<(&'static str, &Value)> {
        let mut fields = Vec::new();
        if let Some(value) = &self.theme {
            fields.push(("theme", value));
        }
        if let Some(value) = &self.locale {
            fields.push(("locale", value));
        }
        if let Some(value) = &self.wallpaper {
            fields.push(("wallpaper", value));
        }
        if let Some(value) = &self.date_format {
            fields.push(("date_format", value));
        }
        if let Some(value) = &self.time_format {
            fields.push(("time_format", value));
        }
        if let Some(value) = &self.first_day {
            fields.push(("first_day", value));
        }
        fields
    }
}

/// GET `/api/user/preferences` -> `{ preferences: { key: value } }`.
pub async fn get_preferences(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let (mut conn, user_id) = match person(&state, &headers) {
        Ok(found) => found,
        Err(reply) => return reply,
    };
    let mut preferences = Map::new();
    for &key in PREF_KEYS {
        let value = read_pref(&mut conn, user_id, key);
        if value.is_null() {
            continue;
        }
        let checked = if key == "theme" {
            normalize_theme(&value)
        } else {
            validate_field(key, &value)
        };
        if let Ok(clean) = checked {
            preferences.insert(key.to_string(), clean);
        }
    }
    Reply(StatusCode::OK, AxumJson(json!({ "preferences": preferences })))
}

/// PUT `/api/user/preferences` with any subset of [`PREF_KEYS`]. Every field is
/// validated before anything is written; the answer carries the stored map.
pub async fn put_preferences(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(update): Json<PreferencesUpdate>,
) -> impl IntoResponse {
    let (mut conn, user_id) = match person(&state, &headers) {
        Ok(found) => found,
        Err(reply) => return reply,
    };
    let fields = update.fields();
    if fields.is_empty() {
        return error(StatusCode::BAD_REQUEST, "no_preferences");
    }
    let mut validated = Vec::with_capacity(fields.len());
    for (key, value) in fields {
        match validate_field(key, value) {
            Ok(clean) => validated.push((key, clean)),
            Err(refused) => {
                return Reply(
                    StatusCode::BAD_REQUEST,
                    AxumJson(json!({ "error": "invalid_preference", "field": refused.key })),
                );
            }
        }
    }
    let mut stored = Map::new();
    for (key, value) in validated {
        if let Err(failure) = try_write_pref(&mut conn, user_id, key, &value) {
            log::warn!("preference {key} could not be saved: {failure}");
            return error(StatusCode::INTERNAL_SERVER_ERROR, "preferences_save_failed");
        }
        stored.insert(key.to_string(), value);
    }
    Reply(
        StatusCode::OK,
        AxumJson(json!({ "success": true, "preferences": stored })),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_objects_round_trip_and_legacy_strings_convert() {
        let choice = json!({"scheme": "dark", "accent": "aurora", "custom": null});
        assert_eq!(normalize_theme(&choice), Ok(choice.clone()));
        assert_eq!(
            normalize_theme(&json!("dark")),
            Ok(json!({"scheme": "dark", "accent": "default", "custom": null}))
        );
        let custom = json!({"scheme": "light", "accent": "custom", "custom": "#aabbcc"});
        assert_eq!(
            normalize_theme(&custom),
            Ok(json!({"scheme": "light", "accent": "custom", "custom": "#AABBCC"}))
        );
    }

    #[test]
    fn invalid_preference_values_are_refused_by_name() {
        let cases = [
            ("theme", json!({"scheme": "neon", "accent": "default"})),
            ("theme", json!({"scheme": "light", "accent": "../../evil"})),
            ("theme", json!({"scheme": "light", "accent": "custom", "custom": "red"})),
            ("locale", json!("xx")),
            ("wallpaper", json!("../wall")),
            ("date_format", json!("DD-MM-YYYY")),
            ("time_format", json!("36h")),
            ("first_day", json!("friday")),
        ];
        for (key, value) in cases {
            let refused = validate_field(key, &value);
            assert!(refused.is_err(), "{key} should refuse {value}");
        }
    }

    #[test]
    fn stored_keys_and_choices_are_non_empty() {
        assert_eq!(PREF_KEYS.len(), 6);
        assert!(LOCALES.contains(&"pt-BR"));
        assert!(WALLPAPERS.contains(&"mountains"));
        assert!(ACCENTS.contains(&"default"));
    }
}
