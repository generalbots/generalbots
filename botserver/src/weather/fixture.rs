//! Deterministic, idempotent Weather sample fixture (#4789).
//!
//! The fixture is static JSON (no PII, secrets, outbound calls or paid model
//! usage) stored under `botui/ui/suite/weather/fixtures/`. It provides the
//! seven-day Open-Meteo forecast, the hourly series (9 local days in
//! `America/Sao_Paulo`) and the sample browser geolocation. The server uses it
//! only when the app explicitly requests `fixture=1` / `GB_WEATHER_FIXTURE`, or
//! as a labelled fallback when the live Open-Meteo upstream is unavailable.
//!
//! Sample-tenant preferences (`location`, cached forecast and geolocation) are
//! written only for the deterministic sample branch/user and guarded by an
//! existence check plus deterministic row id, so reruns never duplicate rows or
//! overwrite a real user's preference.

use botcore::shared::state::AppState;
use diesel::prelude::*;
use diesel::sql_query;
use diesel::sql_types::{BigInt, Text, Uuid as SqlUuid};
use serde_json::{json, Value};
use uuid::Uuid;

/// Dedicated sample branch (mirrors `botsampledata::sample::SAMPLE_BRANCH_ID`).
pub(crate) const SAMPLE_BRANCH_ID: Uuid =
    Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0003);
/// Primary demo user bound to the sample tenant/branch.
pub(crate) const SAMPLE_USER_ID: Uuid =
    Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0010);
/// Deterministic sample place used for the default city/location preference.
pub(crate) const SAMPLE_CITY: &str = "São Paulo";
pub(crate) const SAMPLE_LAT: f64 = -23.5505;
pub(crate) const SAMPLE_LON: f64 = -46.6333;

pub(crate) const FORECAST_FIXTURE: &str =
    include_str!("../../../botui/ui/suite/weather/fixtures/sample-forecast.json");
pub(crate) const HOURLY_FIXTURE: &str =
    include_str!("../../../botui/ui/suite/weather/fixtures/sample-hourly.json");
pub(crate) const GEOLOCATION_FIXTURE: &str =
    include_str!("../../../botui/ui/suite/weather/fixtures/sample-geolocation.json");

const ENV_NAME: &str = "GB_WEATHER_FIXTURE";

/// Deterministic fixture row id in the shared `gb-sample` namespace.
pub(crate) fn preference_id(branch: Uuid, key: &str) -> Uuid {
    Uuid::new_v5(
        &Uuid::NAMESPACE_OID,
        format!("gb-sample:{branch}:weather:{key}").as_bytes(),
    )
}

fn parse_fixture(raw: &str, name: &str) -> Result<Value, String> {
    serde_json::from_str::<Value>(raw).map_err(|error| format!("{name} fixture invalid: {error}"))
}

/// Whether the server must serve the deterministic fixture even when the live
/// upstream is reachable (`GB_WEATHER_FIXTURE=1|true|yes|on`).
pub(crate) fn forced() -> bool {
    flag(std::env::var(ENV_NAME).ok().as_deref())
}

/// Shared truthy parser for the env flag and the `fixture=1` query parameter.
pub(crate) fn flag(value: Option<&str>) -> bool {
    matches!(
        value.map(|raw| raw.trim().to_ascii_lowercase()).as_deref(),
        Some("1" | "true" | "yes" | "on")
    )
}

/// Current-conditions + seven-day forecast in the Open-Meteo payload shape.
pub(crate) fn forecast_payload(
    city: Option<&str>,
    latitude: Option<f64>,
    longitude: Option<f64>,
) -> Result<Value, String> {
    let mut value = parse_fixture(FORECAST_FIXTURE, "forecast")?;
    let label = city
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or(SAMPLE_CITY);
    let lat = latitude.unwrap_or(SAMPLE_LAT);
    let lon = longitude.unwrap_or(SAMPLE_LON);
    if let Some(object) = value.as_object_mut() {
        object.insert("fixture".to_string(), Value::Bool(true));
        object.insert(
            "source".to_string(),
            Value::String("sample-fixture".to_string()),
        );
        object.insert("city".to_string(), Value::String(label.to_string()));
        object.insert("latitude".to_string(), json!(lat));
        object.insert("longitude".to_string(), json!(lon));
        object.insert(
            "forecast_location".to_string(),
            json!({ "lat": lat, "lon": lon }),
        );
    }
    Ok(value)
}

/// Hourly Open-Meteo payload shape (`time` as Unix seconds, GMT timezone).
pub(crate) fn hourly_payload(
    latitude: Option<f64>,
    longitude: Option<f64>,
) -> Result<Value, String> {
    let mut value = parse_fixture(HOURLY_FIXTURE, "hourly")?;
    let lat = latitude.unwrap_or(SAMPLE_LAT);
    let lon = longitude.unwrap_or(SAMPLE_LON);
    if let Some(object) = value.as_object_mut() {
        object.insert("fixture".to_string(), Value::Bool(true));
        object.insert(
            "source".to_string(),
            Value::String("sample-fixture".to_string()),
        );
        object.insert("latitude".to_string(), json!(lat));
        object.insert("longitude".to_string(), json!(lon));
    }
    Ok(value)
}

/// Deterministic browser geolocation fixture.
pub(crate) fn geolocation_payload() -> Result<Value, String> {
    parse_fixture(GEOLOCATION_FIXTURE, "geolocation")
}

#[derive(diesel::QueryableByName)]
struct CountRow {
    #[diesel(sql_type = BigInt)]
    n: i64,
}

fn row_count(conn: &mut PgConnection, sql: &str, id: Uuid) -> Result<i64, String> {
    sql_query(sql)
        .bind::<SqlUuid, _>(id)
        .get_result::<CountRow>(conn)
        .map(|row| row.n)
        .map_err(|error| error.to_string())
}

/// Seeds the sample tenant's default city/location preference, cached
/// Open-Meteo fixture and geolocation fixture. Idempotent and only runs for
/// the dedicated sample tenant/branch; real tenants are never touched.
pub(crate) fn ensure_sample_preferences(state: &AppState) {
    let mut conn = match state.conn.get() {
        Ok(conn) => conn,
        Err(error) => {
            log::debug!("weather fixture: database unavailable: {error}");
            return;
        }
    };
    if let Err(error) = seed_sample_preferences(&mut conn) {
        log::debug!("weather fixture: sample preferences skipped: {error}");
    }
}

fn seed_sample_preferences(conn: &mut PgConnection) -> Result<(), String> {
    let branch_exists = row_count(
        conn,
        "SELECT COUNT(*) AS n FROM branches WHERE id = $1",
        SAMPLE_BRANCH_ID,
    )?;
    if branch_exists == 0 {
        return Ok(());
    }
    let user_exists = row_count(
        conn,
        "SELECT COUNT(*) AS n FROM users WHERE id = $1",
        SAMPLE_USER_ID,
    )?;
    if user_exists == 0 {
        return Ok(());
    }
    let preferences = [
        ("location", json!(SAMPLE_CITY)),
        (
            "weather_cached_forecast",
            forecast_payload(Some(SAMPLE_CITY), None, None)?,
        ),
        ("weather_geolocation", geolocation_payload()?),
    ];
    for (key, value) in preferences {
        let encoded = serde_json::to_string(&value)
            .map_err(|error| format!("serialize {key}: {error}"))?;
        let id = preference_id(SAMPLE_BRANCH_ID, key);
        sql_query(
            "INSERT INTO user_preferences \
             (id, user_id, preference_key, preference_value, created_at, updated_at) \
             SELECT $1, $2, $3, $4::jsonb, NOW(), NOW() \
             WHERE NOT EXISTS ( \
               SELECT 1 FROM user_preferences WHERE user_id = $2 AND preference_key = $3) \
             ON CONFLICT (id) DO NOTHING",
        )
        .bind::<SqlUuid, _>(id)
        .bind::<SqlUuid, _>(SAMPLE_USER_ID)
        .bind::<Text, _>(key)
        .bind::<Text, _>(&encoded)
        .execute(conn)
        .map_err(|error| format!("preference {key}: {error}"))?;
    }
    Ok(())
}
