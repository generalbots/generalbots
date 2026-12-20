use super::*;

pub(crate) const DAY_MS: i64 = 86_400_000;

// ── repository helpers ──────────────────────────────────────────────────────

pub(crate) fn find_root() -> PathBuf {
    if let Ok(root) = env::var("GB_ROOT") {
        if !root.is_empty() {
            return PathBuf::from(root);
        }
    }
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(cwd) = env::current_dir() {
        candidates.push(cwd);
    }
    if let Ok(exe) = env::current_exe() {
        let mut parent = exe.parent().map(Path::to_path_buf);
        while let Some(path) = parent {
            candidates.push(path.clone());
            parent = path.parent().map(Path::to_path_buf);
        }
    }
    for candidate in candidates {
        let mut cursor: Option<&Path> = Some(candidate.as_path());
        while let Some(dir) = cursor {
            if dir.join("botui/ui/suite/calendar/calendar.html").is_file() {
                return dir.to_path_buf();
            }
            cursor = dir.parent();
        }
    }
    let cwd = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    // Tests are commonly launched from scripts/botcheck or its parent.
    if cwd.ends_with("scripts/botcheck") {
        if let Some(parent) = cwd.parent().and_then(Path::parent) {
            return parent.to_path_buf();
        }
    }
    cwd
}

pub(crate) fn read_repo(rel: &str) -> String {
    let path = find_root().join(rel);
    match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => {
            assert!(false, "could not read {}: {error}", path.display());
            String::new()
        }
    }
}

pub(crate) fn escape_regex(value: &str) -> String {
    let mut out = String::new();
    for ch in value.chars() {
        if ".*+?^${}()|[]\\".contains(ch) {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}

pub(crate) fn regex_match(pattern: &str, text: &str) -> bool {
    match Regex::new(pattern) {
        Ok(regex) => regex.is_match(text),
        Err(error) => {
            assert!(false, "invalid regex {pattern}: {error}");
            false
        }
    }
}

pub(crate) fn assert_css_has(css: &str, selector: &str, pattern: &str, label: &str) {
    let pat = format!("{}\\s*\\{{([^}}]*)\\}}", escape_regex(selector));
    let re = match Regex::new(&pat) {
        Ok(valid) => valid,
        Err(error) => {
            assert!(false, "valid block regex: {error}");
            return;
        }
    };
    let captures = match re.captures(css) {
        Some(value) => value,
        None => {
            assert!(false, "{label}: rule not found: {selector}");
            return;
        }
    };
    let Some(block_match) = captures.get(1) else {
        assert!(false, "captured block");
        return;
    };
    let block = block_match.as_str();
    assert!(
        regex_match(pattern, block),
        "{label}: block was {}",
        block.split_whitespace().collect::<Vec<_>>().join(" ")
    );
}

pub(crate) fn media_block(css: &str) -> String {
    let media_at = match css.find("@media (max-width: 768px)") {
        Some(index) => index,
        None => return String::new(),
    };
    let rest = &css[media_at..];
    let end = rest.find("\n}\n").unwrap_or(rest.len());
    rest[..end].to_string()
}

// ── JS-like date/time helpers (UTC-backed; fixtures use no zone or Z) ──────

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DateParts {
    pub(crate) year: i64,
    pub(crate) month: i64, // 1-based
    pub(crate) day: i64,
    pub(crate) hour: i64,
    pub(crate) minute: i64,
    pub(crate) second: i64,
    pub(crate) millis: i64,
}

pub(crate) fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = year - if month <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = month + if month > 2 { -3 } else { 9 };
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

pub(crate) fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = mp + if mp < 10 { 3 } else { -9 };
    (
        year + if month <= 2 { 1 } else { 0 },
        month,
        day,
    )
}

pub(crate) fn js_date_ms(
    year: i64,
    month_zero: i64,
    day: i64,
    hour: i64,
    minute: i64,
    second: i64,
    millis: i64,
) -> i64 {
    let y = year + month_zero.div_euclid(12);
    let m0 = month_zero.rem_euclid(12);
    let days = days_from_civil(y, m0 + 1, 1) + (day - 1);
    days * DAY_MS
        + (((hour * 60 + minute) * 60 + second) * 1000 + millis)
}

pub(crate) fn civil_parts(ms: i64) -> DateParts {
    let days = ms.div_euclid(DAY_MS);
    let rem = ms.rem_euclid(DAY_MS);
    let (year, month, day) = civil_from_days(days);
    let hour = rem / 3_600_000;
    let minute = (rem % 3_600_000) / 60_000;
    let second = (rem % 60_000) / 1_000;
    let millis = rem % 1_000;
    DateParts {
        year,
        month,
        day,
        hour,
        minute,
        second,
        millis,
    }
}

pub(crate) fn parse_iso(raw: &str) -> Option<i64> {
    let text = raw.trim();
    let (date, time_zone) = text.split_once('T')?;
    let mut date_parts = date.split('-');
    let year: i64 = date_parts.next()?.parse().ok()?;
    let month: i64 = date_parts.next()?.parse().ok()?;
    let day: i64 = date_parts.next()?.parse().ok()?;
    if date_parts.next().is_some() {
        return None;
    }
    let time = time_zone.trim_end_matches('Z');
    let (clock, millis) = match time.split_once('.') {
        Some((clock, fraction)) => {
            let mut digits: String = fraction.chars().take(3).collect();
            while digits.len() < 3 {
                digits.push('0');
            }
            (clock, digits.parse::<i64>().ok()?)
        }
        None => (time, 0),
    };
    let mut clock_parts = clock.split(':');
    let hour: i64 = clock_parts.next()?.parse().ok()?;
    let minute: i64 = clock_parts.next()?.parse().ok()?;
    let second: i64 = match clock_parts.next() {
        Some(value) => value.parse().ok()?,
        None => 0,
    };
    if clock_parts.next().is_some() {
        return None;
    }
    if !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || !(0..=23).contains(&hour)
        || !(0..=59).contains(&minute)
        || !(0..=59).contains(&second)
    {
        return None;
    }
    Some(
        days_from_civil(year, month, day) * DAY_MS
            + hour * 3_600_000
            + minute * 60_000
            + second * 1_000
            + millis,
    )
}

pub(crate) fn to_iso(ms: i64) -> String {
    let p = civil_parts(ms);
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z",
        p.year, p.month, p.day, p.hour, p.minute, p.second, p.millis
    )
}

pub(crate) fn parse_civil_date_prefix(value: &str) -> Option<i64> {
    let day: String = value.chars().take(10).collect();
    let mut parts = day.split('-');
    let year: i64 = parts.next()?.parse().ok()?;
    let month: i64 = parts.next()?.parse().ok()?;
    let day_num: i64 = parts.next()?.parse().ok()?;
    if parts.next().is_some() || !(1..=12).contains(&month) || !(1..=31).contains(&day_num) {
        return None;
    }
    Some(days_from_civil(year, month, day_num) * DAY_MS)
}

pub(crate) fn encode_uri_component(value: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric()
            || matches!(byte, b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')')
        {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

pub(crate) fn gb_t(fallback: &str, params: &[(&str, &str)]) -> String {
    let re = match Regex::new(r"\{\$?(\w+)\}") {
        Ok(valid) => valid,
        Err(error) => {
            assert!(false, "valid translation placeholder regex: {error}");
            return fallback.to_string();
        }
    };
    re.replace_all(fallback, |caps: &regex::Captures| {
        let name = &caps[1];
        params
            .iter()
            .find(|(key, _)| *key == name)
            .map(|(_, value)| (*value).to_string())
            .unwrap_or_default()
    })
    .to_string()
}
