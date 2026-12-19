use serde_json::{json, Value};

use super::common::{check, percent_decode, regex, suite_file, MemoryStorage};
use super::weather_data::{Call, GeoHit};
use super::weather_model::WeatherApp;

fn cached_storage() -> MemoryStorage {
    let mut storage = MemoryStorage::new();
    let cache = json!({
        "city": "Lisbon", "temp": 22, "desc": "Sunny", "emoji": "☀️",
        "humidity": 55, "wind": 14, "updated": 1000, "daily": []
    });
    let _ = storage.set("gb-weather-cache", &cache.to_string());
    let _ = storage.set("gb-weather-city", "Lisbon");
    storage
}

#[test]
fn issue_3548_failed_search_cache_offline_and_manual_search() {
    let mut app = WeatherApp::boot(cached_storage(), true, Vec::new());
    check(regex("Lisbon").is_match(&app.current_html), "the cached forecast starts under its own place");
    check(!regex("Porto").is_match(&app.current_html), "the cached forecast is not labelled with the new search");

    app.search("Porto");
    check(regex("Lisbon").is_match(&app.current_html), "a failed search keeps the confirmed forecast visible");
    check(!regex("Porto").is_match(&app.current_html), "the failed city never becomes the label over old figures");
    check(regex("Porto").is_match(&app.status_text), "the status names the city that failed");
    check(regex("Lisbon").is_match(&app.status_text), "the status names the city whose figures are still shown");
    check(app.status_has_retry, "the failed search offers Retry");

    let before = app.calls.len();
    app.click_status_retry();
    let retried: Vec<&Call> = app.calls[before..]
        .iter()
        .filter(|call| call.url.starts_with("/api/weather?"))
        .collect();
    check(!retried.is_empty(), "Retry performs another request");
    check(
        regex("[?&]city=Porto(&|$)").is_match(&retried[0].url),
        "Retry targets the requested city, not the cached one",
    );
    check(
        app.storage.get("gb-weather-city").as_deref() == Some("Lisbon"),
        "a failed search never overwrites the saved place",
    );

    let mut offline = WeatherApp::boot(MemoryStorage::new(), true, Vec::new());
    offline.search("Atlantis");
    check(
        offline.current_text.contains("Weather is offline and no saved data exists"),
        "an offline search without cache shows the offline state",
    );
    check(!offline.current_html.contains("weather-temp"), "no temperature block is invented");
    check(!offline.current_html.contains("weather-city"), "no place label is invented");
    check(offline.meta_html.is_empty(), "an offline state leaves no stale place header");

    let mut manual = WeatherApp::boot(MemoryStorage::new(), false, Vec::new());
    check(manual.current_text.contains("Search for a city"), "denied geolocation shows the manual search prompt");
    check(
        !manual.current_html.contains("weather-temp") && !manual.current_html.contains("weather-city"),
        "the denied prompt contains no invented conditions",
    );
    check(manual.input_focused, "the manual search field receives focus");
    manual.input_value = "Recife".into();
    manual.click_go();
    let weather_call = manual.calls.iter().filter(|call| call.url.starts_with("/api/weather?")).last();
    check(weather_call.is_some(), "a manual search reaches the weather endpoint");
    check(
        weather_call.map(|call| regex("[?&]city=Recife(&|$)").is_match(&call.url)).unwrap_or(false),
        "the manual search requests the typed city",
    );
    check(regex("Recife").is_match(&manual.current_html), "the requested place is rendered after a manual search");
    check(regex("28°C").is_match(&manual.current_html), "the requested current temperature is rendered");
    check(regex("30°C").is_match(&manual.forecast_html), "the requested daily high is rendered");
    check(
        manual.storage.get("gb-weather-city").as_deref() == Some("Recife"),
        "the successful manual search saves the place",
    );
}

#[test]
fn issue_3548_units_header_and_ambiguous_place_chooser() {
    let mut app = WeatherApp::boot(MemoryStorage::new(), false, Vec::new());
    app.input_value = "Recife".into();
    app.click_go();
    check(regex("28°C").is_match(&app.current_html), "metric is the default unit");
    check(regex("11 km/h").is_match(&app.current_html), "wind is shown in km/h by default");
    check(
        regex("24°C").is_match(&app.forecast_html) && regex("30°C").is_match(&app.forecast_html),
        "daily readings use the same unit",
    );
    check(app.meta_html.contains("°C, km/h"), "the header names the active unit");

    app.change_unit("imperial");
    check(regex("82°F").is_match(&app.current_html), "switching units converts the current temperature");
    check(regex("7 mph").is_match(&app.current_html), "switching units converts the wind speed");
    check(
        regex("75°F").is_match(&app.forecast_html) && regex("86°F").is_match(&app.forecast_html),
        "switching units converts every daily reading",
    );
    check(app.meta_html.contains("°F, mph"), "the header follows the unit switch");
    check(
        app.storage.get("gb-weather-units").as_deref() == Some("imperial"),
        "the unit preference is stored",
    );
    let cached_raw = app.storage.get("gb-weather-cache").unwrap_or_default();
    let cached: Value = serde_json::from_str(&cached_raw).unwrap_or(Value::Null);
    check(cached["temp"].as_i64() == Some(28), "the cached record keeps its metric value");
    check(cached["wind"].as_i64() == Some(11), "the cached wind keeps its metric value");

    let mut header_app = WeatherApp::boot(MemoryStorage::new(), false, Vec::new());
    header_app.input_value = "Recife".into();
    header_app.click_go();
    let header = &header_app.meta_html;
    check(regex("Recife").is_match(header), "the header names the selected place");
    check(regex("Observed 10:00").is_match(header), "the header names the observation time");
    check(regex("°C, km/h").is_match(header), "the header names the units");
    check(
        regex("Updated just now ago|Updated just now|just now").is_match(header),
        "the header names the freshness",
    );

    let geo = vec![
        GeoHit {
            name: "Springfield".into(),
            admin1: "Illinois".into(),
            country: "United States".into(),
            latitude: 39.8,
            longitude: -89.6,
        },
        GeoHit {
            name: "Springfield".into(),
            admin1: "Missouri".into(),
            country: "United States".into(),
            latitude: 37.2,
            longitude: -93.3,
        },
    ];
    let mut ambiguous = WeatherApp::boot(cached_storage(), true, geo);
    ambiguous.search("Springfield");
    check(!ambiguous.matches_hidden, "an ambiguous search reveals the chooser");
    check(ambiguous.matches_buttons.len() == 2, "every candidate place is offered");
    check(
        ambiguous.matches_buttons[0].contains("Illinois")
            && ambiguous.matches_buttons[1].contains("Missouri"),
        "each candidate is distinguished by region",
    );
    check(
        regex("Lisbon").is_match(&ambiguous.current_html) && !regex("Springfield").is_match(&ambiguous.current_html),
        "the cached place keeps its own label while the user chooses",
    );
    check(
        ambiguous.storage.get("gb-weather-city").as_deref() == Some("Lisbon"),
        "an ambiguous search does not overwrite the saved place",
    );
    let before = ambiguous.calls.len();
    ambiguous.click_match(1);
    let retried: Vec<&Call> = ambiguous.calls[before..]
        .iter()
        .filter(|call| call.url.starts_with("/api/weather?"))
        .collect();
    check(!retried.is_empty(), "choosing a candidate retries the search");
    check(
        percent_decode(&retried[0].url).contains("city=Springfield, Missouri, United States"),
        "the retry targets the chosen place, including its region",
    );
}

#[test]
fn issue_3548_source_contract() {
    let render = suite_file("weather/weather-render.js");
    let html = suite_file("weather/weather.html");
    let js = suite_file("weather/weather.js");
    let chat = suite_file("weather/weather-chat.js");

    check(
        render.contains("Math.round(n * 9 / 5 + 32)"),
        "the renderer converts Celsius to Fahrenheit",
    );
    check(render.contains("n * 0.621371"), "the renderer converts km/h to mph");
    check(render.contains("weather-updated-ago"), "the header is translated");
    check(render.contains("renderMatches"), "the renderer owns the chooser");
    check(html.contains("id=\"weatherUnit\""), "markup exposes the unit switch");
    check(html.contains("id=\"weatherMeta\""), "markup exposes the place header");
    check(html.contains("id=\"weatherMatches\""), "markup exposes the ambiguous-match list");
    check(html.contains("/suite/js/entity-chat.js"), "the app loads the shared Chat panel");
    check(js.contains("count=5"), "geocoding asks for several matches");
    check(
        js.contains("UNITS_KEY") && js.contains("setUnits"),
        "the unit preference is part of the module",
    );
    check(chat.contains("window.GBEntityChat.attach"), "the Chat handoff uses the shared panel");
    let scrubbed = chat.replace("weather-chat-question", "");
    check(
        !regex("(?i)latitude|longitude|city").is_match(&scrubbed),
        "the Chat context carries no place or coordinates",
    );
}
