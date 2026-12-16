//! Core analytics brush series math (#3477), reimplemented from
//! `analytics-brush-rate.js` and the math helpers of `analytics-brush-chart.js`.

pub const HISTORY_KEY: &str = "gbAnalytics";
pub const CSV_NO_DENOMINATOR: &str = "no_denominator";

#[derive(Clone, Debug, PartialEq)]
pub struct Bucket {
    pub label: String,
    pub value: Option<f64>,
    pub numerator: Option<f64>,
    pub denominator: Option<f64>,
}

impl Bucket {
    pub fn new(label: &str, value: Option<f64>) -> Self {
        Self {
            label: label.to_string(),
            value: value.filter(|v| v.is_finite()),
            numerator: None,
            denominator: None,
        }
    }

    pub fn with_counts(mut self, numerator: Option<f64>, denominator: Option<f64>) -> Self {
        self.numerator = numerator.filter(|v| v.is_finite());
        self.denominator = denominator.filter(|v| v.is_finite());
        self
    }

    pub fn with_denominator(mut self, denominator: Option<f64>) -> Self {
        self.denominator = denominator.filter(|v| v.is_finite());
        self
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Series {
    pub metric: String,
    pub unit: String,
    pub aggregate: String,
    pub interval: Option<String>,
    pub start: Option<String>,
    pub buckets: Vec<Bucket>,
    pub filters: Vec<String>,
    pub denominator: Option<f64>,
    pub drilldown: Option<String>,
    pub rate_scale: Option<f64>,
}

impl Series {
    pub fn new(
        metric: &str,
        unit: &str,
        aggregate: &str,
        interval: Option<&str>,
        start: Option<&str>,
        buckets: Vec<Bucket>,
    ) -> Self {
        Self {
            metric: metric.to_string(),
            unit: unit.to_string(),
            aggregate: aggregate.to_string(),
            interval: interval.map(str::to_string),
            start: start.map(str::to_string),
            buckets,
            filters: Vec::new(),
            denominator: None,
            drilldown: None,
            rate_scale: None,
        }
    }

    pub fn with_denominator(mut self, denominator: Option<f64>) -> Self {
        self.denominator = denominator.filter(|v| v.is_finite());
        self
    }

    pub fn with_drilldown(mut self, drilldown: &str) -> Self {
        self.drilldown = Some(drilldown.to_string());
        self
    }

    pub fn with_filters(mut self, filters: &[&str]) -> Self {
        self.filters = filters.iter().map(|s| s.to_string()).collect();
        self
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct BrushRange {
    pub from: i64,
    pub to: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SelectionState {
    pub metric: String,
    pub from: i64,
    pub to: i64,
}

pub fn finite(value: Option<f64>) -> Option<f64> {
    value.filter(|v| v.is_finite())
}

pub fn is_rate(series: &Series) -> bool {
    let aggregate = series.aggregate.to_lowercase();
    if matches!(aggregate.as_str(), "rate" | "ratio" | "percent") {
        return true;
    }
    let unit = series.unit.to_lowercase();
    if matches!(unit.as_str(), "%" | "percent" | "percentage") {
        return true;
    }
    let metric = series.metric.to_lowercase();
    for suffix in ["rate", "ratio", "percent", "percentage"] {
        if let Some(prefix) = metric.strip_suffix(suffix) {
            if prefix.is_empty() || prefix.ends_with('-') || prefix.ends_with('_') {
                return true;
            }
        }
    }
    false
}

pub fn rate_scale(series: &Series) -> f64 {
    if let Some(explicit) = finite(series.rate_scale) {
        return explicit;
    }
    let unit = series.unit.to_lowercase();
    if matches!(unit.as_str(), "%" | "percent" | "percentage") {
        100.0
    } else {
        1.0
    }
}

pub fn total_denominator(series: &Series, buckets: &[Bucket]) -> Option<f64> {
    if let Some(direct) = finite(series.denominator) {
        return Some(direct);
    }
    let mut total = 0.0;
    let mut seen = false;
    for bucket in buckets {
        if let Some(value) = finite(bucket.denominator) {
            seen = true;
            total += value;
        }
    }
    if seen {
        Some(total)
    } else {
        None
    }
}

pub fn no_denominator(series: &Series, buckets: &[Bucket]) -> bool {
    if !is_rate(series) {
        return false;
    }
    match total_denominator(series, buckets) {
        Some(total) => !(total > 0.0),
        None => false,
    }
}

pub fn bucket_value(series: &Series, bucket: &Bucket) -> Option<f64> {
    let value = finite(bucket.value);
    if !is_rate(series) {
        return Some(value.unwrap_or(0.0));
    }
    let denominator = finite(bucket.denominator).or_else(|| finite(series.denominator));
    if let Some(value) = denominator {
        if !(value > 0.0) {
            return None;
        }
    }
    value
}

pub fn aggregate(series: &Series, buckets: &[Bucket]) -> Option<f64> {
    if buckets.is_empty() {
        return if is_rate(series) { None } else { Some(0.0) };
    }
    if is_rate(series) {
        if no_denominator(series, buckets) {
            return None;
        }
        if let Some(weight) = total_denominator(series, buckets) {
            if weight > 0.0 {
                let mut numerator = 0.0;
                let mut complete = true;
                for bucket in buckets {
                    match finite(bucket.numerator) {
                        Some(value) => numerator += value,
                        None => complete = false,
                    }
                }
                if complete {
                    return Some((numerator / weight) * rate_scale(series));
                }
            }
        }
        let mut values = Vec::new();
        for bucket in buckets {
            if let Some(value) = bucket_value(series, bucket) {
                values.push(value);
            }
        }
        if values.is_empty() {
            return None;
        }
        let sum: f64 = values.iter().sum();
        return Some(sum / values.len() as f64);
    }
    let total: f64 = buckets
        .iter()
        .map(|bucket| bucket_value(series, bucket).unwrap_or(0.0))
        .sum();
    if series.aggregate == "avg" {
        Some(total / buckets.len() as f64)
    } else {
        Some(total)
    }
}

pub fn slice(series: &Series, from: i64, to: i64) -> Vec<Bucket> {
    let start = from.min(to).max(0) as usize;
    let end = (from.max(to) + 1)
        .min(series.buckets.len() as i64)
        .max(0) as usize;
    if start >= end {
        Vec::new()
    } else {
        series.buckets[start..end].to_vec()
    }
}

pub fn previous_buckets(series: &Series, from: i64, to: i64) -> Vec<Bucket> {
    let length = (to - from).abs() + 1;
    let start = from.min(to) - length;
    if start < 0 {
        return Vec::new();
    }
    let lo = start.max(0) as usize;
    let hi = from
        .min(to)
        .min(series.buckets.len() as i64)
        .max(0) as usize;
    if lo >= hi {
        Vec::new()
    } else {
        series.buckets[lo..hi].to_vec()
    }
}

pub fn baseline(series: &Series, from: i64, to: i64) -> Option<f64> {
    let previous = previous_buckets(series, from, to);
    if previous.is_empty() {
        return None;
    }
    aggregate(series, &previous)
}

pub fn format_js_number(value: f64) -> String {
    if value == 0.0 {
        return "0".to_string();
    }
    if value.fract() == 0.0 && value.abs() < 1e21 {
        format!("{value:.0}")
    } else {
        format!("{value}")
    }
}

pub fn unit_label(series: &Series) -> String {
    if series.unit == "messages" {
        "messages".to_string()
    } else if series.unit == "s" {
        "s".to_string()
    } else {
        series.unit.clone()
    }
}

pub fn fmt(series: &Series, value: Option<f64>) -> String {
    match finite(value) {
        None => {
            if is_rate(series) {
                "No denominator".to_string()
            } else {
                "—".to_string()
            }
        }
        Some(parsed) => {
            let number = if series.unit == "s" {
                format!("{parsed:.2}")
            } else {
                format_js_number((parsed * 100.0).round() / 100.0)
            };
            let unit = unit_label(series);
            if unit.is_empty() {
                number
            } else if unit == "%" {
                format!("{number}%")
            } else {
                format!("{number} {unit}")
            }
        }
    }
}
