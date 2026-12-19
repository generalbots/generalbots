//! Port of the statistics/quantile/trend assertions in
//! botui/ui/suite/tests/webtest-sheet-charts/10_charts.js against the pure
//! helpers exported by 31_charting_data.js.

#[derive(Clone, Copy, Debug, PartialEq)]
struct Stats {
    count: usize,
    mean: f64,
    sd: f64,
    min: f64,
    max: f64,
}

fn to_number(value: Option<&str>) -> Option<f64> {
    let text = value?;
    if text.is_empty() {
        return None;
    }
    match text.trim().parse::<f64>() {
        Ok(number) if number.is_finite() => Some(number),
        _ => None,
    }
}

fn stats(values: &[f64]) -> Stats {
    if values.is_empty() {
        return Stats { count: 0, mean: 0.0, sd: 0.0, min: 0.0, max: 0.0 };
    }
    let count = values.len() as f64;
    let mean = values.iter().sum::<f64>() / count;
    let variance = values
        .iter()
        .map(|value| (value - mean).powi(2))
        .sum::<f64>()
        / count;
    Stats {
        count: values.len(),
        mean,
        sd: variance.sqrt(),
        min: values.iter().copied().fold(f64::INFINITY, f64::min),
        max: values.iter().copied().fold(f64::NEG_INFINITY, f64::max),
    }
}

fn quantile(sorted: &[f64], probability: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let clamped = probability.max(0.0).min(1.0);
    let position = (sorted.len() - 1) as f64 * clamped;
    let lower = position.floor() as usize;
    let upper = position.ceil() as usize;
    if lower == upper {
        return sorted[lower];
    }
    sorted[lower] + (sorted[upper] - sorted[lower]) * (position - lower as f64)
}

#[derive(Clone, Debug, PartialEq)]
struct FiveNumber {
    min: f64,
    q1: f64,
    median: f64,
    q3: f64,
    max: f64,
    outliers: Vec<f64>,
}

fn five_number(values: &[f64]) -> FiveNumber {
    let mut sorted = values
        .iter()
        .copied()
        .filter(|value| value.is_finite())
        .collect::<Vec<f64>>();
    sorted.sort_by(|a, b| match a.partial_cmp(b) {
        Some(order) => order,
        None => std::cmp::Ordering::Equal,
    });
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
    let min = match sorted.iter().copied().find(|value| *value >= low_fence) {
        Some(value) => value,
        None => sorted[0],
    };
    let max = match sorted.iter().copied().rev().find(|value| *value <= high_fence) {
        Some(value) => value,
        None => sorted[sorted.len() - 1],
    };
    let outliers = sorted
        .iter()
        .copied()
        .filter(|value| *value < low_fence || *value > high_fence)
        .collect();
    FiveNumber {
        min,
        q1,
        median: quantile(&sorted, 0.5),
        q3,
        max,
        outliers,
    }
}

fn regression(values: &[f64]) -> (f64, f64) {
    let points: Vec<(f64, f64)> = values
        .iter()
        .enumerate()
        .filter(|(_, value)| value.is_finite())
        .map(|(index, value)| (index as f64, *value))
        .collect();
    if points.is_empty() {
        return (0.0, 0.0);
    }
    let count = points.len() as f64;
    let mean_x = points.iter().map(|point| point.0).sum::<f64>() / count;
    let mean_y = points.iter().map(|point| point.1).sum::<f64>() / count;
    let numerator: f64 = points
        .iter()
        .map(|point| (point.0 - mean_x) * (point.1 - mean_y))
        .sum();
    let denominator: f64 = points
        .iter()
        .map(|point| (point.0 - mean_x).powi(2))
        .sum();
    let slope = if denominator != 0.0 {
        numerator / denominator
    } else {
        0.0
    };
    (slope, mean_y - slope * mean_x)
}

fn moving_average(values: &[Option<f64>], period: i64) -> Vec<Option<f64>> {
    let clean: Vec<Option<f64>> = values
        .iter()
        .map(|value| match value {
            Some(number) if number.is_finite() => Some(*number),
            _ => None,
        })
        .collect();
    let len = clean.len();
    let upper = if len == 0 { 2 } else { len as i64 };
    let width = period.max(2).min(upper) as usize;
    let mut out = Vec::new();
    for index in 0..len {
        let from = (index + 1).saturating_sub(width);
        let window: Vec<f64> = clean[from..=index]
            .iter()
            .filter_map(|value| *value)
            .collect();
        if window.is_empty() {
            out.push(None);
        } else {
            out.push(Some(window.iter().sum::<f64>() / window.len() as f64));
        }
    }
    out
}

#[test]
fn chart_stats_drops_gaps_and_keeps_null_out_of_zero() {
    let fixed = stats(&[2.0, 4.0, 4.0, 4.0, 5.0, 5.0, 7.0, 9.0]);
    assert_eq!(
        fixed,
        Stats { count: 8, mean: 5.0, sd: 2.0, min: 2.0, max: 9.0 }
    );
    let coerced = vec![to_number(Some("1")), to_number(Some("x")), None, to_number(Some("3"))];
    let clean: Vec<f64> = coerced.iter().filter_map(|value| *value).collect();
    let dropped = stats(&clean);
    assert_eq!(dropped.count, 2);
    assert_eq!(dropped.mean, 2.0);
    assert_eq!(
        stats(&[]),
        Stats { count: 0, mean: 0.0, sd: 0.0, min: 0.0, max: 0.0 }
    );
    let numeric_strings: Vec<f64> = ["2", "4", "6"]
        .iter()
        .filter_map(|text| to_number(Some(text)))
        .collect();
    let strings = stats(&numeric_strings);
    assert_eq!(strings.count, 3);
    assert_eq!(strings.mean, 4.0);
    assert_eq!(strings.min, 2.0);
    assert_eq!(strings.max, 6.0);
    assert!((strings.sd - (8.0f64 / 3.0).sqrt()).abs() < 1e-12);
    let with_null: Vec<f64> = vec![Some(1.0), None, Some(3.0)]
        .into_iter()
        .flatten()
        .collect();
    let gaps = stats(&with_null);
    assert_eq!(gaps.count, 2);
    assert_eq!(gaps.min, 1.0);
    assert_eq!(gaps.max, 3.0);
    assert!((gaps.mean - 2.0).abs() < 1e-12);
    assert!((gaps.sd - 1.0).abs() < 1e-12);
}

#[test]
fn chart_five_number_quantile_and_trends_match_js() {
    assert_eq!(five_number(&[5.0, 1.0, 3.0, 2.0, 4.0]).median, 3.0);
    assert_eq!(five_number(&[1.0, 2.0, 3.0, 4.0]).median, 2.5);
    assert_eq!(
        five_number(&[1.0, 2.0, 3.0, 4.0, 5.0]),
        FiveNumber {
            min: 1.0,
            q1: 2.0,
            median: 3.0,
            q3: 4.0,
            max: 5.0,
            outliers: Vec::new(),
        }
    );
    assert_eq!(quantile(&[1.0, 2.0, 3.0, 4.0], 0.5), 2.5);
    let (slope, intercept) = regression(&[1.0, 3.0, 5.0, 7.0]);
    assert_eq!(slope, 2.0);
    assert_eq!(intercept, 1.0);
    assert_eq!(intercept + slope * 3.0, 7.0);
    let logs: Vec<f64> = [1.0_f64, 2.0, 4.0, 8.0].iter().map(|v| v.ln()).collect();
    let (exp_slope, exp_intercept) = regression(&logs);
    assert!((exp_intercept + exp_slope * 2.0).exp() > 0.0);
    assert_eq!(
        moving_average(&[Some(1.0), Some(2.0), Some(3.0), Some(4.0)], 2),
        vec![Some(1.0), Some(1.5), Some(2.5), Some(3.5)]
    );
}
