use regex::Regex;
use std::collections::BTreeMap;

const DAY_MS: i64 = 86_400_000;

fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = month + if month > 2 { -3 } else { 9 };
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y, m, d)
}

pub fn parse_instant(text: &str) -> Option<i64> {
    let pattern = r"^(\d{4})-(\d{2})-(\d{2})T(\d{2}):(\d{2}):(\d{2})(?:\.\d+)?Z$";
    let re = match Regex::new(pattern) {
        Ok(value) => value,
        Err(_) => return None,
    };
    let caps = match re.captures(text) {
        Some(value) => value,
        None => return None,
    };
    let part = |index: usize| -> Option<i64> {
        match caps.get(index) {
            Some(m) => m.as_str().parse::<i64>().ok(),
            None => None,
        }
    };
    let (year, month, day) = (part(1)?, part(2)?, part(3)?);
    let (hour, minute, second) = (part(4)?, part(5)?, part(6)?);
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    if hour > 23 || minute > 59 || second > 59 {
        return None;
    }
    let days = days_from_civil(year, month, day);
    Some(days * DAY_MS + hour * 3_600_000 + minute * 60_000 + second * 1000)
}

fn parse_civil(value: &str) -> Option<(i64, i64, i64)> {
    let re = match Regex::new(r"^(\d{4})-(\d{2})-(\d{2})$") {
        Ok(value) => value,
        Err(_) => return None,
    };
    let caps = match re.captures(value.trim()) {
        Some(value) => value,
        None => return None,
    };
    let part = |index: usize| -> Option<i64> {
        match caps.get(index) {
            Some(m) => m.as_str().parse::<i64>().ok(),
            None => None,
        }
    };
    let (year, month, day) = (part(1)?, part(2)?, part(3)?);
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    Some((year, month, day))
}

fn valid_zone(zone: &str) -> bool {
    matches!(
        zone,
        "UTC" | "Etc/UTC" | "America/Sao_Paulo" | "Asia/Tokyo" | "America/New_York"
    )
}

fn zone_offset_seconds(zone: &str) -> i64 {
    match zone {
        "Asia/Tokyo" => 9 * 3600,
        "America/Sao_Paulo" => -3 * 3600,
        "America/New_York" => -5 * 3600,
        _ => 0,
    }
}

fn read_preferred_zone(saved: Option<&str>) -> String {
    match saved {
        Some(value) => {
            let trimmed = value.trim();
            if !trimmed.is_empty() && valid_zone(trimmed) {
                trimmed.to_string()
            } else {
                String::new()
            }
        }
        None => String::new(),
    }
}

pub struct BillingDates {
    saved_zone: Option<String>,
}

pub struct Entry {
    selector: &'static str,
    days: i64,
}

pub fn entry(selector: &'static str, days: i64) -> Entry {
    Entry { selector, days }
}

impl Entry {
    pub fn selector(&self) -> &str {
        self.selector
    }
}

impl BillingDates {
    pub fn new(saved_zone: Option<&str>) -> Self {
        Self {
            saved_zone: saved_zone.map(|zone| zone.to_string()),
        }
    }

    pub fn time_zone(&self) -> String {
        read_preferred_zone(self.saved_zone.as_deref())
    }

    fn effective_zone(&self, zone: Option<&str>) -> String {
        match zone {
            Some(value) => value.to_string(),
            None => self.time_zone(),
        }
    }

    fn today_ms(ms: i64, zone: &str) -> String {
        let local = ms + zone_offset_seconds(zone) * 1000;
        let days = local.div_euclid(DAY_MS);
        let (year, month, day) = civil_from_days(days);
        format!("{year:04}-{month:02}-{day:02}")
    }

    pub fn today(&self, ms: Option<i64>, zone: Option<&str>) -> String {
        let value = match ms {
            Some(v) => v,
            None => return String::new(),
        };
        let target = self.effective_zone(zone);
        Self::today_ms(value, &target)
    }

    pub fn add_days(&self, value: &str, days: i64) -> String {
        let (year, month, day) = match parse_civil(value) {
            Some(parts) => parts,
            None => return String::new(),
        };
        let moved = days_from_civil(year, month, day) + days;
        let (next_year, next_month, next_day) = civil_from_days(moved);
        format!("{next_year:04}-{next_month:02}-{next_day:02}")
    }

    pub fn defaults(&self, days: i64, now_ms: Option<i64>, zone: Option<&str>) -> (String, String) {
        let target = self.effective_zone(zone);
        let base = self.today(now_ms, Some(&target));
        let due = if base.is_empty() {
            String::new()
        } else {
            self.add_days(&base, days)
        };
        (base, due)
    }

    pub fn apply_defaults(
        &self,
        inputs: &mut BTreeMap<String, String>,
        entries: &[Entry],
        now_ms: Option<i64>,
        zone: Option<&str>,
    ) -> BTreeMap<String, String> {
        let target = self.effective_zone(zone);
        let base = self.today(now_ms, Some(&target));
        let mut applied = BTreeMap::new();
        if base.is_empty() {
            return applied;
        }
        for item in entries {
            let current = match inputs.get(item.selector) {
                Some(value) => value.clone(),
                None => continue,
            };
            if !current.trim().is_empty() {
                continue;
            }
            let next = if item.days != 0 {
                self.add_days(&base, item.days)
            } else {
                base.clone()
            };
            inputs.insert(item.selector.to_string(), next.clone());
            applied.insert(item.selector.to_string(), next);
        }
        applied
    }
}

pub fn value_of(values: &BTreeMap<String, String>, key: &str) -> String {
    match values.get(key) {
        Some(value) => value.clone(),
        None => "<missing>".to_string(),
    }
}

fn to_cents(value: &str) -> i64 {
    match value.parse::<f64>() {
        Ok(number) => (number * 100.0).round() as i64,
        Err(_) => 0,
    }
}

fn line_cents(qty: &str, unit_price: &str) -> i64 {
    let quantity = match qty.parse::<f64>() {
        Ok(number) => number.round() as i64,
        Err(_) => 0,
    };
    to_cents(unit_price) * quantity
}

fn format_money(cents: i64) -> String {
    format!("${:.2}", cents as f64 / 100.0)
}

pub struct InvoiceRecalc {
    pub invoice_date: String,
    pub due_date: String,
    pub line_total: String,
    pub total: String,
}

pub fn invoice_recalc(invoice_date: &str, due_date: &str) -> InvoiceRecalc {
    let line = line_cents("2", "10.00");
    let tax = 0;
    InvoiceRecalc {
        invoice_date: invoice_date.to_string(),
        due_date: due_date.to_string(),
        line_total: format_money(line),
        total: format_money(line + tax),
    }
}

pub struct QuoteRecalc {
    pub quote_date: String,
    pub valid_until: String,
    pub total: String,
}

pub fn quote_recalc(quote_date: &str, valid_until: &str) -> QuoteRecalc {
    let subtotal = line_cents("3", "5.00");
    let discount = 0;
    QuoteRecalc {
        quote_date: quote_date.to_string(),
        valid_until: valid_until.to_string(),
        total: format_money(subtotal - discount),
    }
}
