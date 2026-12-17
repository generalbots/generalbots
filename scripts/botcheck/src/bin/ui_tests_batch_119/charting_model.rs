use serde_json::Value;

pub fn js_number(value: &Value) -> Option<f64> {
    match value {
        Value::Null => None,
        Value::Number(number) => number.as_f64().filter(|v| v.is_finite()),
        Value::Bool(flag) => Some(if *flag { 1.0 } else { 0.0 }),
        Value::String(text) => {
            if text.is_empty() {
                None
            } else {
                text.parse::<f64>().ok().filter(|v| v.is_finite())
            }
        }
        _ => None,
    }
}

pub fn numbers(values: &[Option<f64>]) -> Vec<Option<f64>> {
    values
        .iter()
        .map(|value| match value {
            Some(v) if v.is_finite() => Some(*v),
            _ => None,
        })
        .collect()
}

pub fn js_fmt(value: f64) -> String {
    let numeric = if value.is_finite() {
        (value * 100.0).round() / 100.0
    } else {
        0.0
    };
    if numeric == 0.0 {
        return "0".to_string();
    }
    let mut text = format!("{numeric:.2}");
    while text.ends_with('0') {
        text.pop();
    }
    if text.ends_with('.') {
        text.pop();
    }
    text
}

pub fn value_text(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(text) => text.clone(),
        Value::Bool(flag) => flag.to_string(),
        Value::Number(number) => match number.as_f64() {
            Some(v) => js_fmt(v),
            None => String::new(),
        },
        _ => String::new(),
    }
}

pub fn is_numeric_value(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(_) => false,
        Value::String(text) if text.is_empty() => false,
        Value::String(text) => text.parse::<f64>().map(|v| v.is_finite()).unwrap_or(false),
        Value::Number(number) => number.as_f64().map(|v| v.is_finite()).unwrap_or(false),
        _ => false,
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stats {
    pub count: usize,
    pub mean: f64,
    pub sd: f64,
    pub min: f64,
    pub max: f64,
}

pub fn stats(values: &[Option<f64>]) -> Stats {
    let clean: Vec<f64> = values.iter().filter_map(|v| *v).collect();
    if clean.is_empty() {
        return Stats { count: 0, mean: 0.0, sd: 0.0, min: 0.0, max: 0.0 };
    }
    let sum: f64 = clean.iter().sum();
    let mean = sum / clean.len() as f64;
    let variance = clean
        .iter()
        .map(|value| (value - mean) * (value - mean))
        .sum::<f64>()
        / clean.len() as f64;
    let mut min = clean[0];
    let mut max = clean[0];
    for value in &clean {
        if *value < min {
            min = *value;
        }
        if *value > max {
            max = *value;
        }
    }
    Stats {
        count: clean.len(),
        mean,
        sd: variance.sqrt(),
        min,
        max,
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct FiveNumber {
    pub min: f64,
    pub q1: f64,
    pub median: f64,
    pub q3: f64,
    pub max: f64,
    pub outliers: Vec<f64>,
}

fn quantile(sorted: &[f64], probability: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let clamped = probability.max(0.0).min(1.0);
    let position = (sorted.len() as f64 - 1.0) * clamped;
    let lower = position.floor() as usize;
    let upper = position.ceil() as usize;
    if lower == upper {
        return sorted[lower];
    }
    sorted[lower] + (sorted[upper] - sorted[lower]) * (position - lower as f64)
}

pub fn five_number(values: &[Option<f64>]) -> FiveNumber {
    let mut sorted: Vec<f64> = values.iter().filter_map(|v| *v).collect();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    if sorted.is_empty() {
        return FiveNumber {
            min: 0.0,
            q1: 0.0,
            median: 0.0,
            q3: 0.0,
            max: 0.0,
            outliers: Vec::new(),
        };
    }
    let q1 = quantile(&sorted, 0.25);
    let q3 = quantile(&sorted, 0.75);
    let iqr = q3 - q1;
    let low_fence = q1 - 1.5 * iqr;
    let high_fence = q3 + 1.5 * iqr;
    let low = sorted.iter().copied().find(|v| *v >= low_fence).unwrap_or(sorted[0]);
    let high = sorted
        .iter()
        .copied()
        .rev()
        .find(|v| *v <= high_fence)
        .unwrap_or(sorted[sorted.len() - 1]);
    let outliers = sorted
        .iter()
        .copied()
        .filter(|v| *v < low_fence || *v > high_fence)
        .collect();
    FiveNumber {
        min: low,
        q1,
        median: quantile(&sorted, 0.5),
        q3,
        max: high,
        outliers,
    }
}

pub fn regression(values: &[Option<f64>]) -> (f64, f64) {
    let points: Vec<(f64, f64)> = values
        .iter()
        .enumerate()
        .filter_map(|(index, value)| (*value).map(|y| (index as f64, y)))
        .collect();
    if points.is_empty() {
        return (0.0, 0.0);
    }
    let count = points.len() as f64;
    let mean_x = points.iter().map(|p| p.0).sum::<f64>() / count;
    let mean_y = points.iter().map(|p| p.1).sum::<f64>() / count;
    let mut numerator = 0.0;
    let mut denominator = 0.0;
    for (x, y) in &points {
        numerator += (x - mean_x) * (y - mean_y);
        denominator += (x - mean_x) * (x - mean_x);
    }
    let slope = if denominator != 0.0 { numerator / denominator } else { 0.0 };
    (slope, mean_y - slope * mean_x)
}

pub fn exponential_predict(values: &[Option<f64>], x: f64) -> f64 {
    let points: Vec<(f64, f64)> = values
        .iter()
        .enumerate()
        .filter_map(|(index, value)| match value {
            Some(y) if *y > 0.0 => Some((index as f64, y.ln())),
            _ => None,
        })
        .collect();
    if points.is_empty() {
        return 0.0;
    }
    let count = points.len() as f64;
    let mean_x = points.iter().map(|p| p.0).sum::<f64>() / count;
    let mean_y = points.iter().map(|p| p.1).sum::<f64>() / count;
    let mut numerator = 0.0;
    let mut denominator = 0.0;
    for (px, py) in &points {
        numerator += (px - mean_x) * (py - mean_y);
        denominator += (px - mean_x) * (px - mean_x);
    }
    let slope = if denominator != 0.0 { numerator / denominator } else { 0.0 };
    let intercept = mean_y - slope * mean_x;
    (intercept + slope * x).exp()
}

pub fn moving_average(values: &[Option<f64>], period: f64) -> Vec<Option<f64>> {
    let len = values.len();
    let requested = if period.is_finite() && period != 0.0 {
        period.floor() as i64
    } else {
        3
    };
    let upper = if len == 0 { 2 } else { len as i64 };
    let width = 2i64.max(upper.min(requested)) as usize;
    let mut out = Vec::with_capacity(len);
    for index in 0..len {
        let from = (index + 1).saturating_sub(width);
        let window: Vec<f64> = values[from..=index].iter().filter_map(|v| *v).collect();
        if window.is_empty() {
            out.push(None);
        } else {
            out.push(Some(window.iter().sum::<f64>() / window.len() as f64));
        }
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Geometry {
    pub pad_l: f64,
    pub pad_t: f64,
    pub plot_w: f64,
    pub plot_h: f64,
}

impl Geometry {
    pub fn new(width: f64, height: f64) -> Self {
        let pad_l = 44.0;
        let pad_r = 14.0;
        let pad_t = 26.0;
        let pad_b = 32.0;
        Geometry {
            pad_l,
            pad_t,
            plot_w: 10.0f64.max(width - pad_l - pad_r),
            plot_h: 10.0f64.max(height - pad_t - pad_b),
        }
    }
    pub fn band_x(&self, index: usize, count: usize) -> f64 {
        let band = self.plot_w / 1.0f64.max(count as f64);
        self.pad_l + index as f64 * band + band / 2.0
    }
    pub fn vertical_y(&self, low: f64, high: f64, value: f64) -> f64 {
        let span = if high - low != 0.0 { high - low } else { 1.0 };
        self.pad_t + self.plot_h - ((value - low) / span) * self.plot_h
    }
}

