use serde_json::Value;

#[derive(Clone, Debug, Default)]
pub struct Daily {
    pub day: String,
    pub date: String,
    pub accessible_day: String,
    pub emoji: String,
    pub min: Option<i64>,
    pub max: Option<i64>,
}

#[derive(Clone, Debug, Default)]
pub struct WeatherData {
    pub city: String,
    pub temp: Option<i64>,
    pub desc: String,
    pub emoji: String,
    pub humidity: Option<i64>,
    pub wind: Option<i64>,
    pub updated: i64,
    pub daily: Vec<Daily>,
}

#[derive(Clone, Debug)]
pub struct GeoHit {
    pub name: String,
    pub admin1: String,
    pub country: String,
    pub latitude: f64,
    pub longitude: f64,
}

#[derive(Clone, Debug)]
pub struct Call {
    pub url: String,
}

pub fn safe_str(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(text)) if !text.is_empty() => text.clone(),
        _ => String::new(),
    }
}

pub fn safe_num(value: Option<&Value>) -> Option<i64> {
    match value {
        None | Some(Value::Null) => None,
        Some(Value::Number(number)) => number.as_f64().map(|n| n.round() as i64),
        Some(Value::String(text)) => {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                None
            } else {
                trimmed.parse::<f64>().ok().map(|n| n.round() as i64)
            }
        }
        _ => None,
    }
}

pub fn normalize(value: &Value) -> WeatherData {
    let city = safe_str(value.get("city"));
    let temp = safe_num(value.get("temp"));
    let desc = safe_str(value.get("desc"));
    let emoji_text = safe_str(value.get("emoji"));
    let emoji = if emoji_text.is_empty() { "🌡".to_string() } else { emoji_text };
    let humidity = safe_num(value.get("humidity"));
    let wind = safe_num(value.get("wind"));
    let updated = safe_num(value.get("updated")).unwrap_or(0);
    let daily = match value.get("daily").and_then(Value::as_array) {
        Some(rows) => rows
            .iter()
            .map(|row| {
                let row_emoji_text = safe_str(row.get("emoji"));
                let row_emoji =
                    if row_emoji_text.is_empty() { "🌡".to_string() } else { row_emoji_text };
                Daily {
                    day: safe_str(row.get("day")),
                    date: safe_str(row.get("date")),
                    accessible_day: safe_str(row.get("accessibleDay")),
                    emoji: row_emoji,
                    min: safe_num(row.get("min")),
                    max: safe_num(row.get("max")),
                }
            })
            .collect(),
        None => Vec::new(),
    };
    WeatherData { city, temp, desc, emoji, humidity, wind, updated, daily }
}

pub fn emoji_for(code: Option<i64>) -> String {
    match code {
        Some(0) => "☀️".into(),
        Some(1) | Some(2) => "🌤".into(),
        Some(3) => "☁️".into(),
        Some(45..=48) => "🌫".into(),
        Some(51..=67) => "🌧".into(),
        Some(71..=77) => "🌨".into(),
        Some(80..=82) => "🌦".into(),
        Some(95..) => "⛈".into(),
        _ => "🌡".into(),
    }
}

pub fn map_forecast(wx: &Value, city_label: &str) -> Result<WeatherData, String> {
    let current = wx.get("current").ok_or_else(|| "no data".to_string())?;
    let daily_block = wx.get("daily");
    let times = daily_block
        .and_then(|block| block.get("time"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let codes = daily_block
        .and_then(|block| block.get("weather_code"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let maxes = daily_block
        .and_then(|block| block.get("temperature_2m_max"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mins = daily_block
        .and_then(|block| block.get("temperature_2m_min"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let daily = times
        .iter()
        .enumerate()
        .map(|(index, day_value)| {
            let day = day_value.as_str().unwrap_or("").to_string();
            Daily {
                day: day.clone(),
                date: day.clone(),
                accessible_day: day,
                emoji: emoji_for(safe_num(codes.get(index))),
                max: safe_num(maxes.get(index)),
                min: safe_num(mins.get(index)),
            }
        })
        .collect();
    Ok(WeatherData {
        city: city_label.to_string(),
        temp: safe_num(current.get("temperature_2m")),
        desc: "Current conditions".into(),
        emoji: emoji_for(safe_num(current.get("weather_code"))),
        humidity: safe_num(current.get("relative_humidity_2m")),
        wind: safe_num(current.get("wind_speed_10m")),
        updated: 0,
        daily,
    })
}

pub fn encode_uri_component(input: &str) -> String {
    let mut out = String::new();
    for byte in input.bytes() {
        let ch = byte as char;
        if byte.is_ascii_alphanumeric()
            || matches!(byte, b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')')
        {
            out.push(ch);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

pub fn escape_html(input: &str) -> String {
    input.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

pub fn match_label(hit: &GeoHit) -> String {
    let mut parts = Vec::new();
    if !hit.name.is_empty() {
        parts.push(hit.name.clone());
    }
    if !hit.admin1.is_empty() {
        parts.push(hit.admin1.clone());
    }
    if !hit.country.is_empty() {
        parts.push(hit.country.clone());
    }
    parts.join(", ")
}

