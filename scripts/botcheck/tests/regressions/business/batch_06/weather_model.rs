use serde_json::{json, Value};

use super::common::{percent_decode, MemoryStorage};
use super::weather_data::{encode_uri_component, map_forecast, match_label, normalize, safe_str, Call, GeoHit, WeatherData};

pub struct WeatherApp {
    pub storage: MemoryStorage,
    pub calls: Vec<Call>,
    pub current_html: String,
    pub current_text: String,
    pub forecast_html: String,
    pub meta_html: String,
    pub status_text: String,
    pub status_retry: Option<String>,
    pub status_has_retry: bool,
    pub matches_hidden: bool,
    pub matches_buttons: Vec<String>,
    pub pending_hits: Vec<GeoHit>,
    pub input_value: String,
    pub input_focused: bool,
    pub weather_fails: bool,
    pub geo_results: Vec<GeoHit>,
    pub rendered_data: Option<WeatherData>,
    pub now_ms: i64,
}

impl WeatherApp {
    pub fn boot(storage: MemoryStorage, weather_fails: bool, geo_results: Vec<GeoHit>) -> Self {
        let mut app = Self {
            storage,
            calls: Vec::new(),
            current_html: String::new(),
            current_text: String::new(),
            forecast_html: String::new(),
            meta_html: String::new(),
            status_text: String::new(),
            status_retry: None,
            status_has_retry: false,
            matches_hidden: true,
            matches_buttons: Vec::new(),
            pending_hits: Vec::new(),
            input_value: String::new(),
            input_focused: false,
            weather_fails,
            geo_results,
            rendered_data: None,
            now_ms: 1_700_000_000_000,
        };
        app.boot_inner();
        app
    }

    pub fn read_cache(&self) -> WeatherData {
        match self.storage.get("gb-weather-cache") {
            Some(raw) => match serde_json::from_str::<Value>(&raw) {
                Ok(value) => normalize(&value),
                Err(_) => normalize(&Value::Null),
            },
            None => normalize(&Value::Null),
        }
    }

    pub fn write_cache(&mut self, data: &WeatherData) -> WeatherData {
        let mut stamped = data.clone();
        stamped.updated = self.now_ms;
        let payload = json!({
            "city": &stamped.city,
            "temp": stamped.temp,
            "desc": &stamped.desc,
            "emoji": &stamped.emoji,
            "humidity": stamped.humidity,
            "wind": stamped.wind,
            "updated": stamped.updated,
            "hourlySource": Value::Null,
            "daily": stamped.daily.iter().map(|day| json!({
                "day": &day.day, "date": &day.date, "accessibleDay": &day.accessible_day,
                "emoji": &day.emoji, "min": day.min, "max": day.max
            })).collect::<Vec<_>>()
        });
        let _ = self.storage.set("gb-weather-cache", &payload.to_string());
        stamped
    }

    pub fn read_city(&self) -> String {
        self.storage.get("gb-weather-city").unwrap_or_default()
    }

    pub fn write_city(&mut self, city: &str) {
        let _ = self.storage.set("gb-weather-city", city);
    }

    pub fn has_forecast(data: &WeatherData) -> bool {
        data.temp.is_some() || !data.daily.is_empty()
    }

    pub fn same_city(a: &str, b: &str) -> bool {
        a.trim().to_lowercase() == b.trim().to_lowercase()
    }

    pub fn fetch_json(&mut self, url: &str) -> Result<Value, String> {
        self.calls.push(Call { url: url.to_string() });
        if url.starts_with("/api/weather?") {
            if self.weather_fails {
                return Err("HTTP 503".into());
            }
            let query = match url.split_once('?') {
                Some((_, query)) => query,
                None => "",
            };
            let mut city = String::new();
            for pair in query.split('&') {
                if let Some((key, value)) = pair.split_once('=') {
                    if key == "city" {
                        city = percent_decode(value);
                    }
                }
            }
            let city_label = if city.is_empty() { "Current location".to_string() } else { city };
            return Ok(json!({
                "city": city_label,
                "current": {
                    "temperature_2m": 28,
                    "relative_humidity_2m": 70,
                    "weather_code": 0,
                    "wind_speed_10m": 11
                },
                "daily": {
                    "time": ["2026-12-14"],
                    "weather_code": [0],
                    "temperature_2m_max": [30],
                    "temperature_2m_min": [24]
                }
            }));
        }
        if url.contains("geocoding-api.open-meteo.com") {
            let results: Vec<Value> = self
                .geo_results
                .iter()
                .map(|hit| {
                    json!({
                        "name": hit.name, "admin1": hit.admin1, "country": hit.country,
                        "latitude": hit.latitude, "longitude": hit.longitude
                    })
                })
                .collect();
            return Ok(json!({ "results": results }));
        }
        Ok(json!({}))
    }

    pub fn parse_geo_hits(value: &Value) -> Vec<GeoHit> {
        let rows = match value.get("results").and_then(Value::as_array) {
            Some(rows) => rows.clone(),
            None => Vec::new(),
        };
        rows.iter()
            .map(|row| GeoHit {
                name: safe_str(row.get("name")),
                admin1: safe_str(row.get("admin1")),
                country: safe_str(row.get("country")),
                latitude: row.get("latitude").and_then(Value::as_f64).unwrap_or(0.0),
                longitude: row.get("longitude").and_then(Value::as_f64).unwrap_or(0.0),
            })
            .collect()
    }

    pub fn request_default_city(&mut self) {
        let locating = self.text("weather-locating", "Locating…", &[]);
        self.set_status(&locating, None);
        let cached = self.read_cache();
        if Self::has_forecast(&cached) {
            let retry_city = if cached.city.is_empty() { Some(self.read_city()) } else { Some(cached.city.clone()) };
            self.render_stale(&cached, retry_city);
            return;
        }
        self.clear_status();
        let reason = "Location unavailable — the browser denied or could not find your location.";
        self.show_city_prompt(Some(reason));
    }

    pub fn sync_input(&mut self, typed: &str, confirmed: &str) {
        if self.input_value.trim() == typed {
            self.input_value = confirmed.to_string();
        }
    }

    pub fn search_failed(&mut self, label: &str) {
        let cached = self.read_cache();
        if !Self::has_forecast(&cached) {
            self.render_offline();
            return;
        }
        let confirmed = if !cached.city.is_empty() { cached.city.clone() } else { self.read_city() };
        if Self::same_city(label, &confirmed) {
            self.render_stale(&cached, Some(label.to_string()));
            return;
        }
        let first = self.text("weather-search-failed", "Couldn't find “{city}”.", &[("city", label)]);
        let tail = if !confirmed.is_empty() {
            self.text(
                "weather-keeping-last",
                "Still showing the last confirmed forecast for {city}.",
                &[("city", confirmed.as_str())],
            )
        } else {
            self.text("weather-keeping-last-plain", "Still showing the last confirmed forecast.", &[])
        };
        let message = format!("{first} {tail}");
        self.set_status(&message, Some(label.to_string()));
    }

    pub fn search_after_proxy_failure(&mut self, label: &str) {
        let geo_url = format!(
            "https://geocoding-api.open-meteo.com/v1/search?name={}&count=5&language=en&format=json",
            encode_uri_component(label),
        );
        let geo = match self.fetch_json(&geo_url) {
            Ok(value) => Self::parse_geo_hits(&value),
            Err(_) => {
                self.search_failed(label);
                return;
            }
        };
        if geo.is_empty() {
            self.search_failed(label);
            return;
        }
        if geo.len() > 1 {
            self.clear_status();
            self.pending_hits = geo.clone();
            self.matches_hidden = false;
            self.matches_buttons = geo.iter().map(match_label).collect();
            return;
        }
        self.search_failed(label);
    }

    pub fn on_search_success(&mut self, label: &str, data: WeatherData) {
        self.clear_status();
        self.matches_hidden = true;
        self.matches_buttons.clear();
        self.pending_hits.clear();
        let stamped = self.write_cache(&data);
        let confirmed = if !stamped.city.is_empty() { stamped.city.clone() } else { label.to_string() };
        self.write_city(&confirmed);
        self.sync_input(label, &confirmed);
        self.render(stamped);
    }

    pub fn search(&mut self, city: &str) {
        let label = city.trim().to_string();
        if label.is_empty() {
            return;
        }
        let searching = self.text("weather-searching", "Searching…", &[]);
        self.set_status(&searching, None);
        let url = format!("/api/weather?city={}", encode_uri_component(&label));
        match self.fetch_json(&url) {
            Ok(wx) => {
                let city_label = match wx.get("city").and_then(Value::as_str) {
                    Some(value) if !value.is_empty() => value.to_string(),
                    _ => label.clone(),
                };
                match map_forecast(&wx, &city_label) {
                    Ok(data) => self.on_search_success(&label, data),
                    Err(_) => self.search_after_proxy_failure(&label),
                }
            }
            Err(_) => self.search_after_proxy_failure(&label),
        }
    }

    pub fn click_go(&mut self) {
        let city = self.input_value.trim().to_string();
        if !city.is_empty() {
            self.search(&city);
        }
    }

    pub fn click_status_retry(&mut self) {
        if let Some(city) = self.status_retry.clone() {
            self.search(&city);
        }
    }

    pub fn click_match(&mut self, index: usize) {
        let Some(hit) = self.pending_hits.get(index).cloned() else {
            return;
        };
        let label = match_label(&hit);
        self.search(&label);
    }

    pub fn change_unit(&mut self, value: &str) {
        let stored = if value == "imperial" { "imperial" } else { "metric" };
        let _ = self.storage.set("gb-weather-units", stored);
        if let Some(data) = self.rendered_data.clone() {
            self.render(data);
        }
    }

    pub fn boot_inner(&mut self) {
        let mut cached = self.read_cache();
        let saved = self.read_city();
        if cached.city.is_empty() && !saved.is_empty() {
            cached.city = saved.clone();
        }
        if !cached.city.is_empty() {
            self.input_value = cached.city.clone();
        }
        if Self::has_forecast(&cached) {
            self.render(cached);
            return;
        }
        if !saved.is_empty() {
            self.search(&saved);
            return;
        }
        self.request_default_city();
    }
}
