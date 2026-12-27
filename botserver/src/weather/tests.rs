//! Offline checks for the Weather sample fixture and MVP UI contract (#4789).

use serde_json::Value;
use uuid::Uuid;

use super::fixture;

fn fixture_text(locale: &str) -> String {
    let path = format!(
        "{}/../botlib/locales/{locale}/weather.ftl",
        env!("CARGO_MANIFEST_DIR")
    );
    match std::fs::read_to_string(&path) {
        Ok(content) => content,
        Err(error) => {
            assert!(false, "cannot read {path}: {error}");
            String::new()
        }
    }
}

fn array_len(value: &Value, key: &str) -> usize {
    match value.get(key).and_then(Value::as_array) {
        Some(items) => items.len(),
        None => {
            assert!(false, "missing array {key}");
            0
        }
    }
}

#[test]
fn forecast_fixture_is_seven_days_and_carries_the_requested_city() {
    let payload = match fixture::forecast_payload(Some("Recife"), None, None) {
        Ok(value) => value,
        Err(error) => {
            assert!(false, "forecast fixture failed: {error}");
            Value::Null
        }
    };
    assert_eq!(payload.get("fixture").and_then(Value::as_bool), Some(true));
    assert_eq!(
        payload.get("source").and_then(Value::as_str),
        Some("sample-fixture")
    );
    assert_eq!(payload.get("city").and_then(Value::as_str), Some("Recife"));
    assert!(payload.get("current").and_then(Value::as_object).is_some());
    let daily = match payload.get("daily") {
        Some(value) => value,
        None => {
            assert!(false, "daily block missing");
            return;
        }
    };
    for key in [
        "time",
        "weather_code",
        "temperature_2m_max",
        "temperature_2m_min",
    ] {
        assert_eq!(array_len(daily, key), 7, "daily {key} must have seven days");
    }
    assert_eq!(
        payload.get("forecast_location"),
        Some(&serde_json::json!({ "lat": fixture::SAMPLE_LAT, "lon": fixture::SAMPLE_LON }))
    );
}

#[test]
fn hourly_fixture_is_a_strictly_increasing_series_for_the_seven_days() {
    let payload = match fixture::hourly_payload(None, None) {
        Ok(value) => value,
        Err(error) => {
            assert!(false, "hourly fixture failed: {error}");
            Value::Null
        }
    };
    assert_eq!(payload.get("fixture").and_then(Value::as_bool), Some(true));
    let hourly = match payload.get("hourly") {
        Some(value) => value,
        None => {
            assert!(false, "hourly block missing");
            return;
        }
    };
    let times = match hourly.get("time").and_then(Value::as_array) {
        Some(items) => items,
        None => {
            assert!(false, "hourly time missing");
            return;
        }
    };
    assert_eq!(times.len(), 24 * 9, "fixture covers nine local days");
    for pair in times.windows(2) {
        let previous = pair[0].as_i64().unwrap_or(0);
        let next = pair[1].as_i64().unwrap_or(0);
        assert!(next > previous, "hourly timestamps must increase");
    }
    for key in [
        "temperature_2m",
        "precipitation_probability",
        "wind_speed_10m",
    ] {
        assert_eq!(array_len(hourly, key), times.len(), "hourly {key} length");
    }
}

#[test]
fn geolocation_fixture_is_deterministic_and_sample_scoped() {
    let payload = match fixture::geolocation_payload() {
        Ok(value) => value,
        Err(error) => {
            assert!(false, "geolocation fixture failed: {error}");
            Value::Null
        }
    };
    assert_eq!(
        payload.get("city").and_then(Value::as_str),
        Some(fixture::SAMPLE_CITY)
    );
    assert_eq!(
        payload.get("latitude").and_then(Value::as_f64),
        Some(fixture::SAMPLE_LAT)
    );
    assert_eq!(
        payload.get("longitude").and_then(Value::as_f64),
        Some(fixture::SAMPLE_LON)
    );
    assert_eq!(
        payload.get("source").and_then(Value::as_str),
        Some("sample-fixture")
    );
}

#[test]
fn fixture_ids_are_deterministic_and_branch_scoped() {
    let first = fixture::preference_id(fixture::SAMPLE_BRANCH_ID, "location");
    let again = fixture::preference_id(fixture::SAMPLE_BRANCH_ID, "location");
    assert_eq!(first, again);
    assert_ne!(
        first,
        fixture::preference_id(fixture::SAMPLE_BRANCH_ID, "weather_geolocation")
    );
    assert_ne!(
        first,
        fixture::preference_id(Uuid::from_u128(1), "location"),
        "another branch gets a distinct row id"
    );
    assert_eq!(
        fixture::SAMPLE_BRANCH_ID,
        Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0003)
    );
}

#[test]
fn sample_preferences_are_idempotent_and_only_touch_the_sample_scope() {
    let source = include_str!("fixture.rs");
    assert!(source.contains("WHERE NOT EXISTS ("));
    assert!(source.contains("ON CONFLICT (id) DO NOTHING"));
    assert!(source.contains("SAMPLE_BRANCH_ID"));
    assert!(source.contains("SAMPLE_USER_ID"));
    assert!(source.contains("\"location\""));
    assert!(source.contains("\"weather_cached_forecast\""));
    assert!(source.contains("\"weather_geolocation\""));
    assert!(source.contains("FROM branches WHERE id = $1"));
    assert!(source.contains("FROM users WHERE id = $1"));
}

#[test]
fn fixture_flag_parser_accepts_only_explicit_truthy_values() {
    for value in ["1", "true", "TRUE", " yes ", "on"] {
        assert!(fixture::flag(Some(value)), "{value:?} should enable fixture");
    }
    for value in ["", "0", "false", "no", "off", "fixture"] {
        assert!(!fixture::flag(Some(value)), "{value:?} should not enable fixture");
    }
    assert!(!fixture::flag(None));
}

#[test]
fn fixture_files_contain_no_secrets_urls_or_outbound_side_effects() {
    for (name, raw) in [
        ("forecast", fixture::FORECAST_FIXTURE),
        ("hourly", fixture::HOURLY_FIXTURE),
        ("geolocation", fixture::GEOLOCATION_FIXTURE),
    ] {
        let lower = raw.to_ascii_lowercase();
        for forbidden in [
            "http://", "https://", "password", "secret", "token", "@", "smtp",
        ] {
            assert!(
                !lower.contains(forbidden),
                "{name} fixture must not contain {forbidden}"
            );
        }
    }
}

#[test]
fn ui_exposes_locate_and_labels_sample_data() {
    let html = include_str!("../../../botui/ui/suite/weather/weather.html");
    assert!(html.contains("id=\"weatherLocate\""));
    assert!(html.contains("data-i18n=\"weather-use-location\""));
    assert!(html.contains("/suite/weather/modules/02_location.js"));
    assert!(html.contains("/suite/weather/modules/01_hourly.js"));

    let js = include_str!("../../../botui/ui/suite/weather/weather.js");
    assert!(js.contains("fixtureRequested"));
    assert!(js.contains("function useMyLocation()"));
    assert!(js.contains("useFixtureLocation"));
    assert!(js.contains("searchByCoords(pos.coords.latitude, pos.coords.longitude)"));

    let location = include_str!("../../../botui/ui/suite/weather/modules/02_location.js");
    assert!(location.contains("/suite/weather/fixtures/sample-geolocation.json"));
    assert!(location.contains("fixture=1"));

    let hourly = include_str!("../../../botui/ui/suite/weather/modules/01_hourly.js");
    assert!(hourly.contains("/suite/weather/fixtures/sample-hourly.json"));
    assert!(hourly.contains("&fixture=1"));

    let render = include_str!("../../../botui/ui/suite/weather/weather-render.js");
    assert!(render.contains("weather-fixture-notice"));
    assert!(render.contains("d.fixture"));
}

#[test]
fn all_ten_locales_have_the_new_weather_keys() {
    for locale in [
        "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
    ] {
        let catalog = fixture_text(locale);
        for key in [
            "weather-use-location =",
            "weather-fixture-notice =",
            "weather-fixture-location =",
        ] {
            assert!(catalog.contains(key), "{locale} missing {key}");
        }
    }
}
