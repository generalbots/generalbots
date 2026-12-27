//! Server-side proxy for the Weather app.
//!
//! The browser used to call Open-Meteo directly. On dual-stack networks where
//! only IPv4 works, Chrome picked the unreachable IPv6 geocoding host and the
//! app showed "Weather is offline" even though the server could reach it. The
//! botserver already has the outbound connection and a timeout policy, so the
//! app talks to this endpoint instead and gets the same Open-Meteo payload.
//!
//! When the live Open-Meteo request is unavailable, the proxy serves a
//! deterministic sample fixture marked `fixture: true` / `source:
//! "sample-fixture"` so the sample tenant and offline QA remain usable; the UI
//! labels those figures as sample data instead of presenting them as live.

mod fixture;
#[cfg(test)]
mod tests;

use std::sync::Arc;
use std::time::Duration;

use axum::{
    extract::{Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use botcore::shared::state::AppState;
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Debug, Deserialize)]
pub struct WeatherQuery {
    pub city: Option<String>,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    pub hourly: Option<bool>,
    pub fixture: Option<String>,
}

type WeatherFailure = (StatusCode, Json<Value>);

fn unavailable(message: &str) -> WeatherFailure {
    log::warn!("weather proxy: {message}");
    (
        StatusCode::SERVICE_UNAVAILABLE,
        Json(json!({ "error": "weather_unavailable" })),
    )
}

async fn geocode(client: &reqwest::Client, city: &str) -> Result<(f64, f64, String), WeatherFailure> {
    let url = format!(
        "https://geocoding-api.open-meteo.com/v1/search?name={}&count=1&language=en&format=json",
        urlencoding::encode(city)
    );
    let response = client
        .get(&url)
        .send()
        .await
        .map_err(|error| unavailable(&format!("geocoding request failed: {error}")))?;
    if !response.status().is_success() {
        return Err(unavailable(&format!("geocoding returned {}", response.status())));
    }
    let payload: Value = response
        .json()
        .await
        .map_err(|error| unavailable(&format!("geocoding payload invalid: {error}")))?;
    let hit = payload
        .get("results")
        .and_then(Value::as_array)
        .and_then(|items| items.first())
        .ok_or_else(|| {
            (
                StatusCode::NOT_FOUND,
                Json(json!({ "error": "city_not_found" })),
            )
        })?;
    let latitude = hit.get("latitude").and_then(Value::as_f64).ok_or_else(|| unavailable("geocoding returned no latitude"))?;
    let longitude = hit.get("longitude").and_then(Value::as_f64).ok_or_else(|| unavailable("geocoding returned no longitude"))?;
    let name = hit
        .get("name")
        .and_then(Value::as_str)
        .filter(|value| !value.trim().is_empty())
        .unwrap_or(city)
        .to_string();
    Ok((latitude, longitude, name))
}

async fn forecast(
    client: &reqwest::Client,
    latitude: f64,
    longitude: f64,
    hourly: bool,
) -> Result<Value, WeatherFailure> {
    let fields = if hourly {
        // Fetch UTC instants with padding for the first and last local dates.
        "&hourly=temperature_2m,precipitation_probability,wind_speed_10m&timezone=GMT&timeformat=unixtime&past_days=1&forecast_days=8"
    } else {
        "&current=temperature_2m,relative_humidity_2m,weather_code,wind_speed_10m&daily=weather_code,temperature_2m_max,temperature_2m_min&timezone=auto&forecast_days=7"
    };
    let url = format!(
        "https://api.open-meteo.com/v1/forecast?latitude={latitude}&longitude={longitude}{fields}"
    );
    let response = client
        .get(&url)
        .send()
        .await
        .map_err(|error| unavailable(&format!("forecast request failed: {error}")))?;
    if !response.status().is_success() {
        return Err(unavailable(&format!("forecast returned {}", response.status())));
    }
    response
        .json()
        .await
        .map_err(|error| unavailable(&format!("forecast payload invalid: {error}")))
}

fn fixture_response(
    city: Option<&str>,
    latitude: f64,
    longitude: f64,
    hourly: bool,
    reason: Option<&str>,
) -> Response {
    let payload = if hourly {
        fixture::hourly_payload(Some(latitude), Some(longitude))
    } else {
        fixture::forecast_payload(city, Some(latitude), Some(longitude))
    };
    match payload {
        Ok(mut value) => {
            if let (Some(reason), Some(object)) = (reason, value.as_object_mut()) {
                object.insert(
                    "fixture_reason".to_string(),
                    Value::String(reason.to_string()),
                );
            }
            (StatusCode::OK, Json(value)).into_response()
        }
        Err(message) => unavailable(&message).into_response(),
    }
}

/// `GET /api/weather?city=São%20Paulo` or `?lat=..&lon=..`.
///
/// Add `fixture=1` (or set `GB_WEATHER_FIXTURE=1`) for the deterministic sample
/// payload. The route is anonymous, and sample-tenant preferences are seeded
/// idempotently when the sample branch exists; real tenants are never touched.
pub async fn weather(
    State(state): State<Arc<AppState>>,
    Query(query): Query<WeatherQuery>,
) -> impl IntoResponse {
    fixture::ensure_sample_preferences(&state);
    let force_fixture = fixture::flag(query.fixture.as_deref()) || fixture::forced();
    let hourly = query.hourly.unwrap_or(false);

    let client = match reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .build()
    {
        Ok(client) => client,
        Err(error) => return unavailable(&format!("client build failed: {error}")).into_response(),
    };

    let (latitude, longitude, label) = match (query.lat, query.lon) {
        (Some(latitude), Some(longitude))
            if (-90.0..=90.0).contains(&latitude) && (-180.0..=180.0).contains(&longitude) =>
        {
            let label = query
                .city
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| "My location".to_string());
            (latitude, longitude, label)
        }
        _ if hourly => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "error": "coordinates_required" })),
            )
                .into_response();
        }
        _ => {
            let city = query.city.as_deref().map(str::trim).map(str::to_string).unwrap_or_default();
            if city.is_empty() || city.len() > 120 {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(json!({ "error": "city_required" })),
                )
                    .into_response();
            }
            if force_fixture {
                (fixture::SAMPLE_LAT, fixture::SAMPLE_LON, city)
            } else {
                match geocode(&client, &city).await {
                    Ok(result) => result,
                    Err(error) if error.0 == StatusCode::SERVICE_UNAVAILABLE => {
                        log::warn!("weather proxy: live geocoding unavailable; serving sample fixture");
                        return fixture_response(
                            Some(&city),
                            fixture::SAMPLE_LAT,
                            fixture::SAMPLE_LON,
                            hourly,
                            Some("live_unavailable"),
                        );
                    }
                    Err(error) => return error.into_response(),
                }
            }
        }
    };

    if force_fixture {
        return fixture_response(Some(&label), latitude, longitude, hourly, None);
    }

    match forecast(&client, latitude, longitude, hourly).await {
        Ok(mut payload) => {
            if let Some(object) = payload.as_object_mut() {
                if !hourly {
                    object.insert("city".to_string(), Value::String(label));
                    object.insert("forecast_location".to_string(), json!({ "lat": latitude, "lon": longitude }));
                }
            }
            (StatusCode::OK, Json(payload)).into_response()
        }
        Err(error) if error.0 == StatusCode::SERVICE_UNAVAILABLE => {
            log::warn!("weather proxy: live forecast unavailable; serving sample fixture");
            fixture_response(
                Some(&label),
                latitude,
                longitude,
                hourly,
                Some("live_unavailable"),
            )
        }
        Err(error) => error.into_response(),
    }
}
