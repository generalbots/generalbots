use super::common::translate;
use super::weather_data::{escape_html, Daily, WeatherData};
use super::weather_model::WeatherApp;

impl WeatherApp {
    pub fn text(&self, key: &str, fallback: &str, params: &[(&str, &str)]) -> String {
        translate(key, fallback, params)
    }

    pub fn units(&self) -> String {
        if self.storage.get("gb-weather-units").as_deref() == Some("imperial") {
            "imperial".into()
        } else {
            "metric".into()
        }
    }

    pub fn unit_label(&self) -> String {
        if self.units() == "imperial" {
            self.text("weather-units-imperial", "°F, mph", &[])
        } else {
            self.text("weather-units-metric", "°C, km/h", &[])
        }
    }

    pub fn temp_text(&self, value: Option<i64>) -> String {
        match value {
            None => "–".into(),
            Some(n) => {
                if self.units() == "imperial" {
                    format!("{}°F", ((n as f64) * 9.0 / 5.0 + 32.0).round() as i64)
                } else {
                    format!("{n}°C")
                }
            }
        }
    }

    pub fn speed_text(&self, value: Option<i64>) -> String {
        match value {
            None => "–".into(),
            Some(n) => {
                if self.units() == "imperial" {
                    format!("{} mph", ((n as f64) * 0.621371).round() as i64)
                } else {
                    format!("{n} km/h")
                }
            }
        }
    }

    pub fn age(&self, updated: i64) -> String {
        if updated == 0 {
            return self.text("weather-age-unknown", "unknown", &[]);
        }
        let minutes = (((self.now_ms - updated) as f64) / 60000.0).round().max(0.0) as i64;
        if minutes < 1 {
            return self.text("weather-age-now", "just now", &[]);
        }
        if minutes < 60 {
            let count = minutes.to_string();
            return self.text("weather-age-minutes", "{n} min", &[("n", count.as_str())]);
        }
        let hours = ((minutes as f64) / 60.0).round() as i64;
        if hours < 24 {
            let count = hours.to_string();
            return self.text("weather-age-hours", "{n} h", &[("n", count.as_str())]);
        }
        let count = ((hours as f64) / 24.0).round().to_string();
        self.text("weather-age-days", "{n} d", &[("n", count.as_str())])
    }

    pub fn current_block(&self, data: &WeatherData) -> String {
        let city = if data.city.is_empty() { "Current location".to_string() } else { data.city.clone() };
        let desc = if data.desc.is_empty() { "Current conditions".to_string() } else { data.desc.clone() };
        let humidity = match data.humidity {
            Some(value) => format!("{value}%"),
            None => "–".into(),
        };
        format!(
            "<div class=\"weather-emoji\" aria-hidden=\"true\">{}</div>\
             <div class=\"weather-temp\">{}</div>\
             <div class=\"weather-desc\">{}</div>\
             <div class=\"weather-city\">{}</div>\
             <div class=\"weather-meta\"><span>{}</span><span>{}</span></div>",
            escape_html(&data.emoji),
            self.temp_text(data.temp),
            escape_html(&desc),
            escape_html(&city),
            escape_html(&humidity),
            escape_html(&self.speed_text(data.wind)),
        )
    }

    pub fn week_rows(&self, daily: &[Daily]) -> String {
        if daily.is_empty() {
            return format!(
                "<div class=\"weather-empty\">{}</div>",
                escape_html(&self.text("weather-week-empty", "No week forecast available.", &[])),
            );
        }
        let mut out = String::from("<div class=\"weather-week\">");
        for day in daily {
            out.push_str(&format!(
                "<div class=\"weather-week-row\"><span class=\"ww-min\">{}</span><span class=\"ww-max\">{}</span></div>",
                self.temp_text(day.min),
                self.temp_text(day.max),
            ));
        }
        out.push_str("</div>");
        out
    }

    pub fn render_meta(&mut self, data: &WeatherData) {
        let city = if data.city.is_empty() { "Current location".to_string() } else { data.city.clone() };
        let observed = self.text("weather-observed-at", "Observed {time}", &[("time", "10:00")]);
        let units = self.unit_label();
        let age = self.age(data.updated);
        let updated = self.text("weather-updated-ago", "Updated {age} ago", &[("age", age.as_str())]);
        self.meta_html = [
            format!("<span class=\"wm-place\">{}</span>", escape_html(&city)),
            format!("<span>{}</span>", escape_html(&observed)),
            format!("<span>{}</span>", escape_html(&units)),
            format!("<span>{}</span>", escape_html(&updated)),
        ]
        .join("<span class=\"wm-sep\" aria-hidden=\"true\">·</span>");
    }

    pub fn render(&mut self, data: WeatherData) {
        self.rendered_data = Some(data.clone());
        let current = self.current_block(&data);
        let forecast = self.week_rows(&data.daily);
        self.current_html = current;
        self.forecast_html = forecast;
        self.render_meta(&data);
    }

    pub fn clear_status(&mut self) {
        self.status_text.clear();
        self.status_retry = None;
        self.status_has_retry = false;
    }

    pub fn set_status(&mut self, message: &str, retry_city: Option<String>) {
        if message.is_empty() {
            self.clear_status();
            return;
        }
        self.status_text = message.to_string();
        self.status_has_retry = retry_city.is_some();
        self.status_retry = retry_city;
    }

    pub fn show_city_prompt(&mut self, reason: Option<&str>) {
        let prompt = self.text("weather-search-prompt", "Search for a city to see current conditions.", &[]);
        let mut html = String::new();
        let mut text = String::new();
        if let Some(reason) = reason {
            html.push_str(&format!("<div class=\"weather-empty weather-reason\">{}</div>", escape_html(reason)));
            text.push_str(reason);
            text.push(' ');
        }
        html.push_str(&format!("<div class=\"weather-empty\">{}</div>", escape_html(&prompt)));
        text.push_str(&prompt);
        self.current_html = html;
        self.current_text = text;
        self.input_focused = true;
    }

    pub fn render_offline(&mut self) {
        self.clear_status();
        self.rendered_data = None;
        self.current_html.clear();
        let first = self.text("weather-offline-empty", "Weather is offline and no saved data exists.", &[]);
        let hint = self.text("weather-offline-hint", "Try again later or search another city.", &[]);
        self.current_text = format!("{first} {hint}");
        self.forecast_html.clear();
        self.meta_html.clear();
    }

    pub fn render_stale(&mut self, data: &WeatherData, retry_city: Option<String>) {
        self.clear_status();
        self.render(data.clone());
        let notice = self.text(
            "weather-stale-notice",
            "As of {time} — couldn't refresh.",
            &[("time", "10:00")],
        );
        self.current_html.push_str(&format!("<div class=\"weather-stale\">{}</div>", escape_html(&notice)));
        self.status_has_retry = retry_city.is_some();
        self.status_retry = retry_city;
    }

}
