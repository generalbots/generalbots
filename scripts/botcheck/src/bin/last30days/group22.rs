//! Rust port (group 22) of 18 Python modules from
//! `botskills/research/last30days/scripts/lib/`.
//!
//! Modules included: threads, tiktok, topic_shape, transcribe, trustpilot,
//! truthsocial, ui, usage, web_fetch_keyless, web_search_keyless, x_api,
//! x_envelope, x_judge, xai_x, xiaohongshu_api, xquik, xurl_x, youtube_yt.
//!
//! Self-contained port using std + regex + serde_json (+ toml/url when a
//! caller enables them). There is no Python runtime and no panic path:
//! all failures are returned as structured errors/values.

pub use support::{HealthState, HttpError, HttpResponse, SourceHealth};

// ---------------------------------------------------------------------------
// support: shared helpers used by the ported modules
// ---------------------------------------------------------------------------
mod support {
    use regex::Regex;
    use serde_json::Value;
    use std::collections::HashSet;
    use std::io::Write;
    use std::process::{Command, Stdio};
    use std::sync::OnceLock;
    use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

    pub const OK: &str = "ok";
    pub const DEGRADED: &str = "degraded";
    pub const MISSING: &str = "missing";
    pub const BROKEN: &str = "broken";
    pub const TIMEOUT: &str = "timeout";
    pub const ERROR: &str = "error";
    pub const NO_RESULTS: &str = "no-results";
    pub const PARTIAL: &str = "partial";
    pub const RATE_LIMITED: &str = "rate-limited";
    pub const AUTH_FAILED: &str = "auth-failed";
    pub const PAYMENT_REQUIRED: &str = "payment-required";
    pub const UNREACHABLE: &str = "unreachable";
    pub const SCHEMA_DRIFT: &str = "schema-drift";
    pub const SKIPPED_UNCONFIGURED: &str = "skipped-unconfigured";

    pub const USER_AGENT: &str = "last30days-skill/3.0 (Assistant Skill)";
    pub const BROWSER_USER_AGENT: &str = concat!(
        "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) ",
        "AppleWebKit/537.36 (KHTML, like Gecko) ",
        "Chrome/124.0.0.0 Safari/537.36"
    );

    pub const SOCIAL_NOISE: &[&str] = &[
        "best", "top", "good", "great", "awesome", "latest", "new", "news", "update",
        "updates", "trending", "hottest", "popular", "viral", "practices", "features",
        "recommendations", "advice", "or", "and",
    ];

    pub const VIRAL_NOISE: &[&str] = &[
        "best", "top", "good", "great", "awesome", "latest", "new", "news", "update",
        "updates", "trending", "hottest", "popular", "viral", "practices", "features",
        "recommendations", "advice", "or", "and", "killer", "prompt", "prompts",
        "prompting", "methods", "strategies", "approaches",
    ];

    const NOISE_WORDS: &[&str] = &[
        "a", "an", "the", "is", "are", "was", "were", "and", "or", "of", "in", "on",
        "for", "with", "about", "to", "how", "what", "which", "who", "why", "when",
        "where", "does", "should", "could", "would", "best", "top", "good", "great",
        "awesome", "killer", "latest", "new", "news", "update", "updates", "trendiest",
        "trending", "hottest", "hot", "popular", "viral", "practices", "features",
        "guide", "tutorial", "recommendations", "advice", "review", "reviews",
        "usecases", "examples", "comparison", "versus", "vs", "plugin", "plugins",
        "skill", "skills", "tool", "tools", "prompt", "prompts", "prompting",
        "techniques", "tips", "tricks", "methods", "strategies", "approaches",
        "using", "uses", "use", "people", "saying", "think", "said", "lately",
    ];

    const PREFIXES: &[&str] = &[
        "what are the best", "what is the best", "what are the latest",
        "what are people saying about", "what do people think about", "how do i use",
        "how to use", "how to", "what are", "what is", "tips for",
        "best practices for", "מה יש חדש ב", "מה יש חדש על", "מה אנשים אומרים על",
        "מה חדש ב", "מה חדש על", "איך להשתמש ב", "מהם המוצרים של", "מה הם", "מהם",
    ];

    const SUFFIXES: &[&str] = &[
        "best practices", "use cases", "prompt techniques", "prompting techniques",
        "prompting tips",
    ];

    const STOPWORDS: &[&str] = &[
        "the", "a", "an", "to", "for", "how", "is", "in", "of", "on", "and", "with",
        "from", "by", "at", "this", "that", "it", "my", "your", "i", "me", "we",
        "you", "what", "are", "do", "can", "its", "be", "or", "not", "no", "so",
        "if", "but", "about", "all", "just", "get", "has", "have", "was", "will",
    ];

    const LOW_SIGNAL: &[&str] = &[
        "advice", "animation", "animations", "best", "chance", "chances", "code",
        "compare", "comparison", "differences", "explain", "guide", "guides", "how",
        "latest", "news", "odds", "opinion", "opinions", "prediction", "predictions",
        "probability", "probabilities", "prompt", "prompting", "prompts", "rate",
        "review", "reviews", "thoughts", "tip", "tips", "tutorial", "tutorials",
        "update", "updates", "use", "using", "versus", "vs", "worth", "30", "current",
        "days", "describing", "especially", "evidence", "exist", "follow", "hands",
        "last", "matter", "most", "new", "people", "real", "recent", "relevant",
        "running", "up", "world",
    ];

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct SourceHealth {
        pub name: String,
        pub state: String,
        pub reason: String,
    }

    impl SourceHealth {
        pub fn new(name: &str, state: &str) -> Self {
            Self { name: name.to_string(), state: state.to_string(), reason: String::new() }
        }
        pub fn with_reason(name: &str, state: &str, reason: &str) -> Self {
            Self { name: name.to_string(), state: state.to_string(), reason: reason.to_string() }
        }
        pub fn ok(&self) -> bool {
            self.state == OK
        }
        pub fn usable(&self) -> bool {
            self.state == OK || self.state == DEGRADED
        }
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum HealthState {
        Ok,
        Degraded,
        Missing,
        Broken,
        Timeout,
        Error,
    }

    #[derive(Debug, Clone)]
    pub struct HttpError {
        pub status_code: Option<u16>,
        pub body: String,
        pub message: String,
        pub outcome_state: Option<&'static str>,
        pub kind: String,
    }

    impl HttpError {
        pub fn new(kind: &str, message: &str) -> Self {
            Self {
                status_code: None,
                body: String::new(),
                message: message.to_string(),
                outcome_state: None,
                kind: kind.to_string(),
            }
        }
    }

    impl std::fmt::Display for HttpError {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            write!(f, "{}: {}", self.kind, self.message)
        }
    }

    #[derive(Debug, Clone)]
    pub struct HttpResponse {
        pub status: Option<u16>,
        pub body: String,
    }

    pub fn log_source(source: &str, msg: &str) {
        eprintln!("[{source}] {msg}");
    }

    pub fn log_debug(msg: &str) {
        if is_debug() {
            eprintln!("[debug] {msg}");
        }
    }

    pub fn is_debug() -> bool {
        std::env::var("LAST30DAYS_DEBUG").map(|v| !v.is_empty()).unwrap_or(false)
    }

    pub fn truncate_chars(text: &str, max_chars: usize) -> String {
        text.chars().take(max_chars).collect()
    }

    pub fn round2(v: f64) -> f64 {
        (v * 100.0).round() / 100.0
    }

    pub fn round3(v: f64) -> f64 {
        (v * 1000.0).round() / 1000.0
    }

    pub fn value_to_plain_string(v: &Value) -> String {
        match v {
            Value::Null => String::new(),
            Value::Bool(b) => b.to_string(),
            Value::Number(n) => n.to_string(),
            Value::String(s) => s.clone(),
            other => other.to_string(),
        }
    }

    pub fn map_first_string(
        map: &serde_json::Map<String, Value>,
        keys: &[&str],
    ) -> Option<String> {
        for key in keys {
            if let Some(v) = map.get(*key) {
                if v.is_null() {
                    continue;
                }
                let s = value_to_plain_string(v);
                if !s.is_empty() {
                    return Some(s);
                }
            }
        }
        None
    }

    pub fn first_nonempty_string(value: &Value, keys: &[&str]) -> Option<String> {
        for key in keys {
            if let Some(v) = value.get(*key) {
                if v.is_null() {
                    continue;
                }
                let s = value_to_plain_string(v).trim().to_string();
                if !s.is_empty() {
                    return Some(s);
                }
            }
        }
        None
    }

    pub fn val_str(value: &Value, key: &str) -> String {
        value
            .get(key)
            .filter(|v| !v.is_null())
            .map(value_to_plain_string)
            .unwrap_or_default()
    }

    pub fn val_i64(value: &Value, key: &str) -> i64 {
        match value.get(key) {
            Some(Value::Number(n)) => n
                .as_i64()
                .or_else(|| n.as_f64().map(|f| f as i64))
                .unwrap_or(0),
            Some(Value::String(s)) => s.trim().parse::<i64>().unwrap_or(0),
            Some(Value::Bool(b)) => i64::from(*b),
            _ => 0,
        }
    }

    pub fn val_f64(value: &Value, key: &str) -> Option<f64> {
        match value.get(key) {
            Some(Value::Number(n)) => n.as_f64(),
            Some(Value::String(s)) => s.trim().parse::<f64>().ok(),
            _ => None,
        }
    }

    pub fn json_truthy(value: Option<&Value>) -> bool {
        match value {
            None | Some(Value::Null) => false,
            Some(Value::Bool(b)) => *b,
            Some(Value::Number(n)) => n.as_f64().map(|f| f != 0.0).unwrap_or(false),
            Some(Value::String(s)) => !s.is_empty(),
            Some(Value::Array(a)) => !a.is_empty(),
            Some(Value::Object(o)) => !o.is_empty(),
        }
    }

    pub fn json_boolish(value: Option<&Value>) -> bool {
        match value {
            Some(Value::Bool(b)) => *b,
            Some(Value::String(s)) => {
                let t = s.trim().to_ascii_lowercase();
                matches!(t.as_str(), "1" | "true" | "yes" | "on")
            }
            Some(Value::Number(n)) => n.as_f64().map(|f| f != 0.0).unwrap_or(false),
            _ => false,
        }
    }

    pub fn truncate_bytes_prefix(text: &str, max_bytes: usize) -> String {
        if text.len() <= max_bytes {
            return text.to_string();
        }
        let mut end = max_bytes;
        while end > 0 && !text.is_char_boundary(end) {
            end -= 1;
        }
        text[..end].to_string()
    }

    // --- dates ------------------------------------------------------------

    pub fn days_from_civil(y: i32, m: u32, d: u32) -> i64 {
        let y = if m <= 2 { y - 1 } else { y };
        let era = if y >= 0 { y } else { y - 399 } / 400;
        let yoe = (y - era * 400) as i64;
        let mp = ((m + 9) % 12) as i64;
        let doy = (153 * mp + 2) / 5 + d as i64 - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        era as i64 * 146097 + doe - 719468
    }

    pub fn civil_from_days(z: i64) -> (i32, u32, u32) {
        let z = z + 719468;
        let era = if z >= 0 { z } else { z - 146096 } / 146097;
        let doe = z - era * 146097;
        let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
        let y = (yoe as i32) + (era as i32) * 400;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
        let m = (if mp < 10 { mp + 3 } else { mp - 9 }) as u32;
        (if m <= 2 { y + 1 } else { y }, m, d)
    }

    pub fn is_valid_ymd(y: i32, m: u32, d: u32) -> bool {
        if !(1..=12).contains(&m) || d == 0 || d > 31 {
            return false;
        }
        let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
        let md = [31, if leap { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
        d <= md[(m - 1) as usize]
    }

    pub fn parse_ymd(text: &str) -> Option<(i32, u32, u32)> {
        let s = text.trim();
        let chars: Vec<char> = s.chars().collect();
        if chars.len() < 10 {
            return None;
        }
        let head: String = chars[..10].iter().collect();
        let mut parts = head.split('-');
        let y = parts.next()?.parse::<i32>().ok()?;
        let m = parts.next()?.parse::<u32>().ok()?;
        let d = parts.next()?.parse::<u32>().ok()?;
        if !is_valid_ymd(y, m, d) {
            return None;
        }
        Some((y, m, d))
    }

    pub fn now_epoch_secs() -> i64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0)
    }

    pub fn monotonic_secs() -> f64 {
        static START: OnceLock<Instant> = OnceLock::new();
        START.get_or_init(Instant::now).elapsed().as_secs_f64()
    }

    pub fn timestamp_to_date(ts: f64) -> Option<String> {
        if !ts.is_finite() {
            return None;
        }
        let secs = ts.floor() as i64;
        let days = secs.div_euclid(86400);
        if days < -100000 || days > 10000000 {
            return None;
        }
        let (y, m, d) = civil_from_days(days);
        if !is_valid_ymd(y, m, d) {
            return None;
        }
        Some(format!("{y:04}-{m:02}-{d:02}"))
    }

    pub fn format_ymd_from_epoch(secs: i64) -> String {
        let days = secs.div_euclid(86400);
        let (y, m, d) = civil_from_days(days);
        format!("{y:04}-{m:02}-{d:02}")
    }

    pub fn format_iso_utc(secs: i64) -> String {
        let days = secs.div_euclid(86400);
        let sod = secs.rem_euclid(86400);
        let (y, m, d) = civil_from_days(days);
        let hh = sod / 3600;
        let mm = (sod % 3600) / 60;
        let ss = sod % 60;
        format!("{y:04}-{m:02}-{d:02}T{hh:02}:{mm:02}:{ss:02}Z")
    }

    pub fn parse_iso_to_epoch(text: &str) -> Option<i64> {
        let s = text.trim();
        let chars: Vec<char> = s.chars().collect();
        if chars.len() < 10 {
            return None;
        }
        let head: String = chars[..10].iter().collect();
        let (y, m, d) = parse_ymd(&head)?;
        let mut secs = days_from_civil(y, m, d) * 86400;
        if chars.len() == 10 {
            return Some(secs);
        }
        if chars[10] != 'T' && chars[10] != 't' && chars[10] != ' ' {
            return None;
        }
        let rest: String = chars[11..].iter().collect();
        let time_part = rest.split(|c| c == 'Z' || c == 'z' || c == '+' || c == '-').next().unwrap_or("");
        let mut tp = time_part.split(':');
        let hh: i64 = tp.next()?.parse().ok()?;
        let mm: i64 = tp.next().unwrap_or("0").parse().ok()?;
        let ss_raw = tp.next().unwrap_or("0");
        let ss: i64 = ss_raw.split('.').next().unwrap_or("0").parse().ok()?;
        if hh > 23 || mm > 59 || ss > 60 {
            return None;
        }
        secs += hh * 3600 + mm * 60 + ss;
        if let Some(zpos) = rest.find('Z').or_else(|| rest.find('z')) {
            let _ = zpos;
            return Some(secs);
        }
        let sign_pos = rest.find('+').or_else(|| rest.find('-'));
        if let Some(pos) = sign_pos {
            let sign = if rest.as_bytes()[pos] == b'+' { 1 } else { -1 };
            let tz = &rest[pos + 1..];
            let mut tzp = tz.split(':');
            let th: i64 = tzp.next()?.parse().ok()?;
            let tm: i64 = tzp.next().unwrap_or("0").parse().ok()?;
            secs -= sign * (th * 3600 + tm * 60);
        }
        Some(secs)
    }

    pub fn parse_date_to_ymd(text: &str) -> Option<String> {
        let s = text.trim();
        if s.is_empty() {
            return None;
        }
        if s.parse::<f64>().is_ok() {
            if let Ok(ts) = s.parse::<f64>() {
                return timestamp_to_date(ts);
            }
        }
        if let Some(ymd) = parse_ymd(s) {
            let (y, m, d) = ymd;
            return Some(format!("{y:04}-{m:02}-{d:02}"));
        }
        None
    }

    pub fn get_date_range(days: i64, as_of_date: Option<&str>) -> (String, String) {
        let to_days = match as_of_date {
            Some(a) if !a.trim().is_empty() => parse_ymd(a).map(|(y, m, d)| days_from_civil(y, m, d)),
            _ => Some(now_epoch_secs().div_euclid(86400)),
        }
        .unwrap_or_else(|| now_epoch_secs().div_euclid(86400));
        let from_days = to_days - days;
        let (fy, fm, fd) = civil_from_days(from_days);
        let (ty, tm, td) = civil_from_days(to_days);
        (
            format!("{fy:04}-{fm:02}-{fd:02}"),
            format!("{ty:04}-{tm:02}-{td:02}"),
        )
    }

    pub fn recency_score(date_str: Option<&str>, max_days: i64, reference_date: Option<&str>) -> i64 {
        let date_str = match date_str {
            Some(d) if !d.is_empty() => d,
            _ => return 0,
        };
        let (y, m, d) = match parse_ymd(date_str) {
            Some(v) => v,
            None => return 0,
        };
        let date_days = days_from_civil(y, m, d);
        let ref_days = match reference_date.and_then(parse_ymd) {
            Some((ry, rm, rd)) => days_from_civil(ry, rm, rd),
            None => now_epoch_secs().div_euclid(86400),
        };
        let age = ref_days - date_days;
        if age < 0 {
            return 100;
        }
        if age >= max_days {
            return 0;
        }
        (100.0 * (1.0 - age as f64 / max_days as f64)) as i64
    }

    pub fn sum_sha256(data: &[u8]) -> String {
        // Compact SHA-256 for envelope digests (no external crypto crate).
        const K: [u32; 64] = [
            0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1,
            0x923f82a4, 0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3,
            0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786,
            0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
            0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147,
            0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13,
            0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
            0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
            0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a,
            0x5b9cca4f, 0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208,
            0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
        ];
        let mut h: [u32; 8] = [
            0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c,
            0x1f83d9ab, 0x5be0cd19,
        ];
        let bit_len = (data.len() as u64).wrapping_mul(8);
        let mut msg = data.to_vec();
        msg.push(0x80);
        while msg.len() % 64 != 56 {
            msg.push(0);
        }
        msg.extend_from_slice(&bit_len.to_be_bytes());
        for chunk in msg.chunks(64) {
            let mut w = [0u32; 64];
            for i in 0..16 {
                let b = chunk.get(i * 4..i * 4 + 4).unwrap_or(&[0u8, 0, 0, 0][..]);
                w[i] = u32::from_be_bytes([b[0], b[1], b[2], b[3]]);
            }
            for i in 16..64 {
                let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
                let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
                w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
            }
            let (mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh) =
                (h[0], h[1], h[2], h[3], h[4], h[5], h[6], h[7]);
            for i in 0..64 {
                let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
                let ch = (e & f) ^ ((!e) & g);
                let t1 = hh.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
                let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
                let maj = (a & b) ^ (a & c) ^ (b & c);
                let t2 = s0.wrapping_add(maj);
                hh = g; g = f; f = e; e = d.wrapping_add(t1);
                d = c; c = b; b = a; a = t1.wrapping_add(t2);
            }
            h[0] = h[0].wrapping_add(a);
            h[1] = h[1].wrapping_add(b);
            h[2] = h[2].wrapping_add(c);
            h[3] = h[3].wrapping_add(d);
            h[4] = h[4].wrapping_add(e);
            h[5] = h[5].wrapping_add(f);
            h[6] = h[6].wrapping_add(g);
            h[7] = h[7].wrapping_add(hh);
        }
        let mut out = String::with_capacity(64);
        for word in h {
            out.push_str(&format!("{word:08x}"));
        }
        out
    }

    // --- query helpers ----------------------------------------------------

    pub fn extract_core_subject_noise(
        topic: &str,
        noise: Option<&[&str]>,
        max_words: Option<usize>,
        strip_suffixes: bool,
    ) -> String {
        let mut text = topic.to_lowercase().trim().to_string();
        if text.is_empty() {
            return text;
        }
        for p in PREFIXES {
            let with_space = format!("{p} ");
            if text.starts_with(with_space.as_str()) {
                text = text[p.len()..].trim().to_string();
                break;
            }
        }
        if strip_suffixes {
            for s in SUFFIXES {
                let with_space = format!(" {s}");
                if text.ends_with(with_space.as_str()) {
                    text = text[..text.len() - s.len()].trim().to_string();
                    break;
                }
            }
        }
        let noise_list: Vec<&str> = match noise {
            Some(n) => n.to_vec(),
            None => NOISE_WORDS.to_vec(),
        };
        let mut filtered: Vec<String> = text
            .split_whitespace()
            .filter(|w| !noise_list.contains(w))
            .map(str::to_string)
            .collect();
        if let Some(cap) = max_words {
            if !filtered.is_empty() {
                filtered.truncate(cap);
            }
        }
        let result = if filtered.is_empty() {
            text
        } else {
            filtered.join(" ")
        };
        if max_words.is_some() {
            if result.is_empty() { topic.to_lowercase().trim().to_string() } else { result }
        } else {
            result.trim_end_matches(|c| c == '?' || c == '!' || c == '.').to_string()
        }
    }

    pub fn infer_query_intent(topic: &str) -> &'static str {
        let text = topic.to_lowercase();
        let has = |pat: &str| Regex::new(pat).map(|r| r.is_match(&text)).unwrap_or(false);
        if has(r"\b(vs|versus|compare|difference between)\b") {
            return "comparison";
        }
        if has(r"\b(how to|tutorial|guide|setup|step by step|deploy|install|configuration|configure|troubleshoot|troubleshooting|error|errors|fix|debug)\b") {
            return "how_to";
        }
        if has(r"\b(thoughts on|worth it|should i|opinion|review)\b") {
            return "opinion";
        }
        if has(r"\b(pricing|feature|features|best .* for)\b") {
            return "product";
        }
        if has(r"\b(predict|prediction|odds|forecast|chance)\b") {
            return "prediction";
        }
        "breaking_news"
    }

    pub fn extract_compound_terms(topic: &str) -> Vec<String> {
        let mut terms = Vec::new();
        if let Ok(re) = Regex::new(r"\b\w+-\w+(?:-\w+)*\b") {
            for m in re.find_iter(topic) {
                terms.push(m.as_str().to_string());
            }
        }
        if let Ok(re) = Regex::new(r"(?:[A-Z][a-z]+\s+){1,}[A-Z][a-z]+") {
            for m in re.find_iter(topic) {
                terms.push(m.as_str().to_string());
            }
        }
        terms
    }

    pub fn leading_mentions(text: &str) -> Vec<String> {
        let mut out = Vec::new();
        for token in text.split_whitespace() {
            let tok = token.trim_matches(|c| matches!(c, ',' | '.' | ':' | ';' | '!' | '?'));
            if tok.starts_with('@') && tok.len() > 1 {
                out.push(tok[1..].to_lowercase());
            } else {
                break;
            }
        }
        out
    }

    pub fn tokenize(text: &str) -> HashSet<String> {
        let mut tokens: HashSet<String> = HashSet::new();
        let mut cur = String::new();
        for ch in text.chars() {
            if ch.is_alphanumeric() || ch == '_' {
                for lc in ch.to_lowercase() {
                    cur.push(lc);
                }
            } else if !cur.is_empty() {
                if cur.len() > 1 && !STOPWORDS.contains(&cur.as_str()) {
                    tokens.insert(cur.clone());
                }
                cur.clear();
            }
        }
        if !cur.is_empty() && cur.len() > 1 && !STOPWORDS.contains(&cur.as_str()) {
            tokens.insert(cur);
        }
        let mut expanded = tokens.clone();
        for t in &tokens {
            match t.as_str() {
                "hip" | "hop" | "rap" => {
                    expanded.insert("rap".to_string());
                    expanded.insert("hip".to_string());
                    expanded.insert("hop".to_string());
                    expanded.insert("hiphop".to_string());
                }
                "hiphop" => {
                    expanded.insert("rap".to_string());
                    expanded.insert("hip".to_string());
                    expanded.insert("hop".to_string());
                }
                "js" => { expanded.insert("javascript".to_string()); }
                "javascript" => { expanded.insert("js".to_string()); }
                "ts" => { expanded.insert("typescript".to_string()); }
                "typescript" => { expanded.insert("ts".to_string()); }
                "ai" => { expanded.insert("artificial".to_string()); expanded.insert("intelligence".to_string()); }
                "ml" => { expanded.insert("machine".to_string()); expanded.insert("learning".to_string()); }
                "react" => { expanded.insert("reactjs".to_string()); }
                "reactjs" => { expanded.insert("react".to_string()); }
                "svelte" => { expanded.insert("sveltejs".to_string()); }
                "sveltejs" => { expanded.insert("svelte".to_string()); }
                "vue" => { expanded.insert("vuejs".to_string()); }
                "vuejs" => { expanded.insert("vue".to_string()); }
                _ => {}
            }
        }
        expanded
    }

    pub fn normalize_phrase(text: &str) -> String {
        let cleaned: String = text
            .to_lowercase()
            .chars()
            .map(|c| if c.is_alphanumeric() || c.is_whitespace() || c == '_' { c } else { ' ' })
            .collect();
        cleaned.split_whitespace().collect::<Vec<_>>().join(" ")
    }

    pub fn token_overlap_relevance(query: &str, text: &str, hashtags: &[String]) -> f64 {
        let q_tokens = tokenize(query);
        let combined = if hashtags.is_empty() {
            text.to_string()
        } else {
            format!("{text} {}", hashtags.join(" "))
        };
        let mut t_tokens = tokenize(&combined);
        for tag in hashtags {
            let tag_lower = tag.to_lowercase();
            for qt in &q_tokens {
                if tag_lower.contains(qt.as_str()) && qt != &tag_lower {
                    t_tokens.insert(qt.clone());
                }
            }
        }
        if q_tokens.is_empty() {
            return 0.5;
        }
        let overlap_tokens: Vec<&String> = q_tokens.intersection(&t_tokens).collect();
        let overlap = overlap_tokens.len();
        if overlap == 0 {
            return 0.0;
        }
        let informative_q: HashSet<String> = {
            let inf: HashSet<String> = q_tokens
                .iter()
                .filter(|t| !LOW_SIGNAL.contains(&t.as_str()))
                .cloned()
                .collect();
            if inf.is_empty() { q_tokens.clone() } else { inf }
        };
        let coverage = overlap as f64 / q_tokens.len() as f64;
        let informative_overlap = informative_q.intersection(&t_tokens).count() as f64
            / informative_q.len().max(1) as f64;
        let precision_denominator = t_tokens.len().min(q_tokens.len() + 4).max(1) as f64;
        let precision = overlap as f64 / precision_denominator;
        let normalized_query = normalize_phrase(query);
        let normalized_text = normalize_phrase(&combined);
        let phrase_bonus = if !normalized_query.is_empty() && normalized_text.contains(normalized_query.as_str()) {
            let words = normalized_query.split_whitespace().count();
            if words > 1 { 0.12 } else { 0.16 }
        } else {
            0.0
        };
        let base = 0.55 * coverage.powf(1.35) + 0.25 * informative_overlap + 0.20 * precision;
        if !informative_q.is_empty() && informative_q.intersection(&t_tokens).count() == 0 {
            return round2(base.min(0.24));
        }
        round2((base + phrase_bonus).min(1.0))
    }

    pub fn classify_failure(status_code: Option<u16>, message: &str) -> &'static str {
        let text = message.to_lowercase();
        let any = |markers: &[&str]| markers.iter().any(|m| text.contains(*m));
        if status_code == Some(429)
            || any(&["http 429", "status 429", "rate limit", "too many requests"])
        {
            return RATE_LIMITED;
        }
        if status_code == Some(402)
            || any(&[
                "http 402", "status 402", "payment required", "insufficient credits",
                "does not have any credits", "out of credits",
            ])
        {
            return PAYMENT_REQUIRED;
        }
        if matches!(status_code, Some(401) | Some(403))
            || any(&[
                "http 401", "http 403", "status 401", "status 403", "unauthorized",
                "forbidden", "authentication failed", "expired token", "not signed in",
                "not logged in", "invalid_grant", "refresh token", "session expired",
                "grok session expired",
            ])
        {
            return AUTH_FAILED;
        }
        if status_code == Some(408) || any(&["timed out", "timeout"]) {
            return TIMEOUT;
        }
        if any(&["invalid json", "json decode", "schema", "interstitial", "non-json"]) {
            return SCHEMA_DRIFT;
        }
        if any(&[
            "connection refused", "connection reset", "temporary failure in name resolution",
            "name or service not known", "network is unreachable", "unreachable",
            "could not resolve",
        ]) {
            return UNREACHABLE;
        }
        ERROR
    }

    // --- HTTP transport (curl-backed, no extra crates) --------------------

    pub fn url_encode(text: &str) -> String {
        let mut out = String::new();
        for byte in text.as_bytes() {
            let b = *byte;
            if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
                out.push(b as char);
            } else {
                out.push_str(&format!("%{b:02X}"));
            }
        }
        out
    }

    pub fn url_decode(text: &str) -> String {
        let bytes = text.as_bytes();
        let mut out: Vec<u8> = Vec::new();
        let mut i = 0;
        while i < bytes.len() {
            match bytes[i] {
                b'%' if i + 2 < bytes.len() => {
                    let hi = (bytes[i + 1] as char).to_digit(16);
                    let lo = (bytes[i + 2] as char).to_digit(16);
                    if let (Some(h), Some(l)) = (hi, lo) {
                        out.push((h * 16 + l) as u8);
                        i += 3;
                    } else {
                        out.push(bytes[i]);
                        i += 1;
                    }
                }
                b'+' => {
                    out.push(b' ');
                    i += 1;
                }
                b => {
                    out.push(b);
                    i += 1;
                }
            }
        }
        String::from_utf8_lossy(&out).to_string()
    }

    pub fn parse_hostname(url: &str) -> String {
        let after_scheme = url.split("://").nth(1).unwrap_or(url);
        let host_port = after_scheme.split('/').next().unwrap_or("");
        let host = host_port.split('@').last().unwrap_or(host_port);
        let host = host.split(':').next().unwrap_or(host);
        host.to_lowercase()
    }

    pub fn scrapecreators_headers(token: &str) -> Vec<(String, String)> {
        vec![
            ("x-api-key".to_string(), token.to_string()),
            ("Content-Type".to_string(), "application/json".to_string()),
        ]
    }

    fn curl_request_raw(
        method: &str,
        url: &str,
        params: &[(String, String)],
        headers: &[(String, String)],
        body: Option<&str>,
        timeout: u64,
        retries: u32,
    ) -> Result<HttpResponse, HttpError> {
        let mut full_url = url.to_string();
        if !params.is_empty() {
            let query = params
                .iter()
                .map(|(k, v)| format!("{}={}", url_encode(k), url_encode(v)))
                .collect::<Vec<_>>()
                .join("&");
            if full_url.contains('?') {
                full_url.push('&');
            } else {
                full_url.push('?');
            }
            full_url.push_str(&query);
        }
        let marker = "\n__GBHTTP_STATUS__:";
        let max_attempts = retries.saturating_add(1).max(1);
        let mut last_err = HttpError::new("HTTPError", "request failed");
        for _attempt in 0..max_attempts {
            let mut cmd = Command::new("curl");
            cmd.arg("-sS").arg("-L").arg("--max-time").arg(timeout.to_string());
            cmd.arg("-X").arg(method);
            if method == "GET" && body.is_none() {
                cmd.arg("-H").arg(format!("User-Agent: {USER_AGENT}"));
            } else {
                cmd.arg("-H").arg(format!("User-Agent: {USER_AGENT}"));
            }
            for (k, v) in headers {
                cmd.arg("-H").arg(format!("{k}: {v}"));
            }
            if let Some(b) = body {
                cmd.arg("--data-binary").arg(b);
            }
            cmd.arg("-w").arg(format!("{marker}%{{http_code}}"));
            cmd.arg(&full_url);
            cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
            let output = match cmd.output() {
                Ok(o) => o,
                Err(e) => {
                    let msg = format!("curl spawn failed: {e}");
                    last_err = HttpError {
                        status_code: None,
                        body: String::new(),
                        message: msg.clone(),
                        outcome_state: Some(UNREACHABLE),
                        kind: "OSError".to_string(),
                    };
                    continue;
                }
            };
            let stdout = String::from_utf8_lossy(&output.stdout).to_string();
            let stderr = String::from_utf8_lossy(&output.stderr).to_string();
            if !output.status.success() && stdout.trim().is_empty() {
                let lower = stderr.to_lowercase();
                let state = if lower.contains("timed out") || lower.contains("timeout") {
                    TIMEOUT
                } else {
                    UNREACHABLE
                };
                last_err = HttpError {
                    status_code: None,
                    body: String::new(),
                    message: stderr.trim().to_string(),
                    outcome_state: Some(state),
                    kind: "URLError".to_string(),
                };
                continue;
            }
            let (body_text, status_code) = match stdout.rsplit_once(marker) {
                Some((b, code)) => (b.to_string(), code.trim().parse::<u16>().ok()),
                None => (stdout.clone(), None),
            };
            if let Some(code) = status_code {
                if code >= 400 {
                    let state = classify_failure(Some(code), &format!("http {code} {body_text}"));
                    return Err(HttpError {
                        status_code: Some(code),
                        body: body_text.clone(),
                        message: format!("HTTP {code}"),
                        outcome_state: Some(state),
                        kind: "HTTPError".to_string(),
                    });
                }
            }
            return Ok(HttpResponse { status: status_code, body: body_text });
        }
        Err(last_err)
    }

    pub fn request(
        method: &str,
        url: &str,
        params: &[(String, String)],
        headers: &[(String, String)],
        body: Option<&str>,
        timeout: u64,
        retries: u32,
    ) -> Result<HttpResponse, HttpError> {
        curl_request_raw(method, url, params, headers, body, timeout, retries)
    }

    pub fn http_get_json(
        url: &str,
        params: &[(String, String)],
        headers: &[(String, String)],
        timeout: u64,
        retries: u32,
    ) -> Result<Value, HttpError> {
        let resp = request("GET", url, params, headers, None, timeout, retries)?;
        serde_json::from_str(&resp.body).map_err(|e| HttpError {
            status_code: resp.status,
            body: resp.body.clone(),
            message: format!("invalid JSON: {e}"),
            outcome_state: Some(SCHEMA_DRIFT),
            kind: "JSONDecodeError".to_string(),
        })
    }

    pub fn http_get_text(
        url: &str,
        timeout: u64,
        retries: u32,
        accept: &str,
    ) -> Option<String> {
        let headers = vec![
            ("User-Agent".to_string(), BROWSER_USER_AGENT.to_string()),
            ("Accept".to_string(), accept.to_string()),
            ("Accept-Language".to_string(), "en-US,en;q=0.9".to_string()),
        ];
        match request("GET", url, &[], &headers, None, timeout, retries) {
            Ok(resp) => Some(resp.body),
            Err(_) => None,
        }
    }

    pub fn http_post_json(
        url: &str,
        payload: &Value,
        headers: &[(String, String)],
        timeout: u64,
        retries: u32,
    ) -> Result<Value, HttpError> {
        let body = payload.to_string();
        let resp = request("POST", url, &[], headers, Some(&body), timeout, retries)?;
        serde_json::from_str(&resp.body).map_err(|e| HttpError {
            status_code: resp.status,
            body: resp.body.clone(),
            message: format!("invalid JSON: {e}"),
            outcome_state: Some(SCHEMA_DRIFT),
            kind: "JSONDecodeError".to_string(),
        })
    }

    pub fn http_post_multipart(
        url: &str,
        fields: &[(String, String)],
        file_path: &str,
        file_field: &str,
        api_key: &str,
        timeout: u64,
    ) -> Result<Value, HttpError> {
        let mut cmd = Command::new("curl");
        cmd.arg("-sS").arg("--max-time").arg(timeout.to_string());
        cmd.arg("-H").arg(format!("Authorization: Bearer {api_key}"));
        cmd.arg("-H").arg(format!("User-Agent: {USER_AGENT}"));
        for (k, v) in fields {
            cmd.arg("-F").arg(format!("{k}={v}"));
        }
        cmd.arg("-F").arg(format!("{file_field}=@{file_path};type=audio/mpeg"));
        cmd.arg(url);
        let output = cmd.output().map_err(|e| HttpError {
            status_code: None,
            body: String::new(),
            message: format!("curl spawn failed: {e}"),
            outcome_state: Some(UNREACHABLE),
            kind: "OSError".to_string(),
        })?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr).to_string();
            return Err(HttpError {
                status_code: None,
                body: String::new(),
                message: stderr,
                outcome_state: Some(UNREACHABLE),
                kind: "URLError".to_string(),
            });
        }
        let stdout = String::from_utf8_lossy(&output.stdout).to_string();
        serde_json::from_str(&stdout).map_err(|e| HttpError {
            status_code: None,
            body: stdout.clone(),
            message: format!("invalid JSON: {e}"),
            outcome_state: Some(SCHEMA_DRIFT),
            kind: "JSONDecodeError".to_string(),
        })
    }

    // --- subprocess helpers ----------------------------------------------

    #[derive(Debug, Clone)]
    pub struct SubprocResult {
        pub returncode: i32,
        pub stdout: String,
        pub stderr: String,
    }

    pub fn run_with_timeout(
        command: &[String],
        timeout_secs: f64,
    ) -> Result<SubprocResult, HttpError> {
        if command.is_empty() {
            return Err(HttpError::new("ValueError", "empty command"));
        }
        let mut cmd = Command::new(&command[0]);
        for arg in &command[1..] {
            cmd.arg(arg);
        }
        let tmp_base = std::env::temp_dir();
        let token = now_uuid_hex();
        let out_path = tmp_base.join(format!("l30d-out-{token}"));
        let err_path = tmp_base.join(format!("l30d-err-{token}"));
        let out_file = match std::fs::File::create(&out_path) {
            Ok(f) => f,
            Err(e) => return Err(HttpError::new("OSError", &e.to_string())),
        };
        let err_file = match std::fs::File::create(&err_path) {
            Ok(f) => f,
            Err(e) => {
                let _ = std::fs::remove_file(&out_path);
                return Err(HttpError::new("OSError", &e.to_string()));
            }
        };
        cmd.stdout(Stdio::from(out_file)).stderr(Stdio::from(err_file));
        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => {
                let _ = std::fs::remove_file(&out_path);
                let _ = std::fs::remove_file(&err_path);
                return Err(HttpError {
                    status_code: None,
                    body: String::new(),
                    message: e.to_string(),
                    outcome_state: None,
                    kind: if e.kind() == std::io::ErrorKind::NotFound {
                        "FileNotFoundError".to_string()
                    } else {
                        "OSError".to_string()
                    },
                });
            }
        };
        let deadline = Instant::now() + Duration::from_secs_f64(timeout_secs.max(0.01));
        loop {
            match child.try_wait() {
                Ok(Some(status)) => {
                    let stdout = std::fs::read(&out_path)
                        .map(|b| String::from_utf8_lossy(&b).to_string())
                        .unwrap_or_default();
                    let stderr = std::fs::read(&err_path)
                        .map(|b| String::from_utf8_lossy(&b).to_string())
                        .unwrap_or_default();
                    let _ = std::fs::remove_file(&out_path);
                    let _ = std::fs::remove_file(&err_path);
                    let code = status.code().unwrap_or(-1);
                    return Ok(SubprocResult {
                        returncode: code,
                        stdout,
                        stderr,
                    });
                }
                Ok(None) => {
                    if Instant::now() >= deadline {
                        let _ = child.kill();
                        let _ = child.wait();
                        let _ = std::fs::remove_file(&out_path);
                        let _ = std::fs::remove_file(&err_path);
                        return Err(HttpError {
                            status_code: None,
                            body: String::new(),
                            message: "SubprocessTimeout".to_string(),
                            outcome_state: Some(TIMEOUT),
                            kind: "SubprocTimeout".to_string(),
                        });
                    }
                    std::thread::sleep(Duration::from_millis(25));
                }
                Err(e) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = std::fs::remove_file(&out_path);
                    let _ = std::fs::remove_file(&err_path);
                    return Err(HttpError {
                        status_code: None,
                        body: String::new(),
                        message: e.to_string(),
                        outcome_state: None,
                        kind: "OSError".to_string(),
                    });
                }
            }
        }
    }

    pub fn which(binary: &str) -> bool {
        let path_var = std::env::var_os("PATH").unwrap_or_default();
        for dir in std::env::split_paths(&path_var) {
            let candidate = dir.join(binary);
            if candidate.is_file() {
                return true;
            }
        }
        false
    }

    pub fn shell_quote(arg: &str) -> String {
        if arg.is_empty() {
            return "''".to_string();
        }
        if arg
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '/' | ':' | '=' | ',' | '@' | '%' | '+'))
        {
            return arg.to_string();
        }
        format!("'{}'", arg.replace('\'', "'\"'\"'"))
    }

    pub fn html_unescape(input: &str) -> String {
        let named = [
            ("&amp;", "&"), ("&lt;", "<"), ("&gt;", ">"), ("&quot;", "\""),
            ("&#39;", "'"), ("&apos;", "'"), ("&nbsp;", " "), ("&mdash;", "—"),
            ("&ndash;", "–"), ("&hellip;", "…"),
        ];
        let mut out = input.to_string();
        for (from, to) in named {
            out = out.replace(from, to);
        }
        if let Ok(re) = Regex::new(r"&#(x?[0-9A-Fa-f]+);") {
            let mut result = String::with_capacity(out.len());
            let mut last = 0usize;
            for caps in re.captures_iter(&out) {
                if let (Some(m), Some(ent)) = (caps.get(0), caps.get(1)) {
                    result.push_str(&out[last..m.start()]);
                    let raw = ent.as_str();
                    let code = if let Some(hex) = raw.strip_prefix('x').or_else(|| raw.strip_prefix('X')) {
                        u32::from_str_radix(hex, 16).ok()
                    } else {
                        raw.parse::<u32>().ok()
                    };
                    if let Some(c) = code.and_then(char::from_u32) {
                        result.push(c);
                    }
                    last = m.end();
                }
            }
            result.push_str(&out[last..]);
            out = result;
        }
        out
    }

    pub fn now_uuid_hex() -> String {
        static COUNTER: OnceLock<std::sync::atomic::AtomicU64> = OnceLock::new();
        let c = COUNTER.get_or_init(|| std::sync::atomic::AtomicU64::new(1));
        let n = c.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0);
        let pid = std::process::id() as u64;
        let a = (nanos ^ (pid << 17) ^ n.wrapping_mul(0x9e3779b97f4a7c15)) as u128;
        let b = a.wrapping_mul(0xbf58476d1ce4e5b9) ^ a.rotate_left(31);
        format!("{a:032x}{b:032x}")
    }

    pub fn write_json_line(path: &str, value: &Value) -> Result<(), String> {
        let line = value.to_string();
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .map_err(|e| e.to_string())?;
        f.write_all(line.as_bytes()).map_err(|e| e.to_string())?;
        f.write_all(b"\n").map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn read_json_lines(path: &str) -> Vec<Value> {
        let content = std::fs::read_to_string(path).unwrap_or_default();
        content
            .lines()
            .filter(|l| !l.trim().is_empty())
            .filter_map(|l| serde_json::from_str::<Value>(l).ok())
            .collect()
    }

    pub fn write_json_lines(path: &str, records: &[Value]) -> Result<(), String> {
        let content = records
            .iter()
            .map(Value::to_string)
            .collect::<Vec<_>>()
            .join("\n");
        std::fs::write(path, content + "\n").map_err(|e| e.to_string())
    }
}

// ---------------------------------------------------------------------------
// threads.py
// ---------------------------------------------------------------------------
pub mod threads {
    use super::support::*;
    use serde_json::{json, Value};

    pub const SCRAPECREATORS_BASE: &str = "https://api.scrapecreators.com/v1/threads";

    fn depth_results(depth: &str) -> usize {
        match depth {
            "quick" => 10,
            "deep" => 40,
            _ => 20,
        }
    }

    fn log(msg: &str) {
        log_source("Threads", msg);
    }

    fn extract_core_subject(topic: &str) -> String {
        let core = extract_core_subject_noise(topic, Some(SOCIAL_NOISE), Some(2), false);
        let trimmed = core.trim_end_matches(|c| c == '?' || c == '!' || c == '.');
        trimmed.split_whitespace().take(2).collect::<Vec<_>>().join(" ")
    }

    fn parse_item_date(item: &Value) -> Option<String> {
        for key in ["taken_at", "create_time", "created_at", "published_at", "date"] {
            if let Some(val) = item.get(key) {
                if val.is_null() {
                    continue;
                }
                let text = value_to_plain_string(val);
                if let Some(dt) = parse_date_to_ymd(&text) {
                    return Some(dt);
                }
            }
        }
        None
    }

    pub fn parse_items(raw_items: &[Value], core_topic: &str) -> Vec<Value> {
        let mut items = Vec::new();
        for (i, raw) in raw_items.iter().enumerate() {
            let post_id = first_nonempty_string(raw, &["id", "pk", "code"])
                .unwrap_or_else(|| format!("TH{}", i + 1));
            let mut text = first_nonempty_string(raw, &["text", "caption", "content"])
                .unwrap_or_default();
            if let Some(Value::Object(map)) = raw.get("text") {
                if let Some(Value::String(s)) = map.get("text") {
                    text = s.clone();
                }
            }

            let (handle, display_name) = match raw.get("user").or_else(|| raw.get("author")) {
                Some(Value::Object(user)) => {
                    let handle = map_first_string(user, &["username", "handle"]).unwrap_or_default();
                    let dn = map_first_string(user, &["full_name", "displayName"])
                        .unwrap_or_else(|| handle.clone());
                    (handle, dn)
                }
                Some(Value::String(s)) => (s.clone(), s.clone()),
                _ => (String::new(), String::new()),
            };

            let likes = raw.get("like_count").and_then(Value::as_i64)
                .or_else(|| raw.get("likes").and_then(Value::as_i64)).unwrap_or(0);
            let replies = raw.get("reply_count").and_then(Value::as_i64)
                .or_else(|| raw.get("replies").and_then(Value::as_i64)).unwrap_or(0);
            let reposts = raw.get("repost_count").and_then(Value::as_i64)
                .or_else(|| raw.get("reposts").and_then(Value::as_i64)).unwrap_or(0);
            let quotes = raw.get("quote_count").and_then(Value::as_i64)
                .or_else(|| raw.get("quotes").and_then(Value::as_i64)).unwrap_or(0);

            let date_str = parse_item_date(raw);
            let code = first_nonempty_string(raw, &["code", "shortcode"]).unwrap_or_default();
            let mut url = first_nonempty_string(raw, &["url", "share_url"]).unwrap_or_default();
            if url.is_empty() && !code.is_empty() {
                url = format!("https://www.threads.net/post/{code}");
            } else if url.is_empty() && !handle.is_empty() && !post_id.is_empty() {
                url = format!("https://www.threads.net/@{handle}/post/{post_id}");
            }

            let rank_score = (1.0 - (i as f64) * 0.02).max(0.3);
            let engagement_boost = (((likes + reposts) as f64 + 1.0).ln() / 40.0).min(0.2);
            let text_relevance = token_overlap_relevance(core_topic, &text, &[]);
            let relevance = (text_relevance * 0.5 + rank_score * 0.3 + engagement_boost + 0.1).min(1.0);
            let why = if !text.is_empty() {
                format!("Threads: @{handle}: {}", truncate_chars(&text, 60))
            } else {
                format!("Threads: {handle}")
            };
            items.push(json!({
                "id": post_id,
                "handle": handle,
                "display_name": display_name,
                "text": text,
                "url": url,
                "date": date_str,
                "engagement": {"likes": likes, "replies": replies, "reposts": reposts, "quotes": quotes},
                "relevance": round2(relevance),
                "why_relevant": why,
            }));
        }
        items
    }

    pub fn search_threads(
        topic: &str,
        from_date: &str,
        to_date: &str,
        depth: &str,
        token: Option<&str>,
    ) -> Value {
        let token = match token {
            Some(t) if !t.is_empty() => t,
            _ => return json!({"items": [], "error": "No SCRAPECREATORS_API_KEY configured"}),
        };
        let limit = depth_results(depth);
        let core_topic = extract_core_subject(topic);
        log(&format!("Searching for '{core_topic}' (depth={depth}, limit={limit})"));
        let params = vec![("query".to_string(), core_topic.clone())];
        let headers = scrapecreators_headers(token);
        let data = match http_get_json(
            &format!("{SCRAPECREATORS_BASE}/search"),
            &params,
            &headers,
            30,
            2,
        ) {
            Ok(d) => d,
            Err(e) => {
                log(&format!("ScrapeCreators error: {}", e.message));
                return json!({"items": [], "error": format!("{}: {}", e.kind, e.message)});
            }
        };
        let mut raw_items = data
            .get("items")
            .or_else(|| data.get("data"))
            .or_else(|| data.get("threads"))
            .or_else(|| data.get("posts"))
            .or_else(|| data.get("search_results"))
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        raw_items.truncate(limit);
        let mut items = parse_items(&raw_items, &core_topic);
        let in_range: Vec<Value> = items
            .iter()
            .filter(|it| {
                it.get("date")
                    .and_then(Value::as_str)
                    .map(|d| d >= from_date && d <= to_date)
                    .unwrap_or(false)
            })
            .cloned()
            .collect();
        if !in_range.is_empty() {
            let out_of_range = items.len() - in_range.len();
            items = in_range;
            if out_of_range > 0 {
                log(&format!("Filtered {out_of_range} posts outside date range"));
            }
        } else {
            log(&format!("No posts within date range, keeping all {}", items.len()));
        }
        items.sort_by(|a, b| {
            let al = a.pointer("/engagement/likes").and_then(Value::as_i64).unwrap_or(0);
            let bl = b.pointer("/engagement/likes").and_then(Value::as_i64).unwrap_or(0);
            bl.cmp(&al)
        });
        log(&format!("Found {} Threads posts", items.len()));
        json!({"items": items})
    }

    pub fn parse_threads_response(response: &Value) -> Vec<Value> {
        response.get("items").and_then(Value::as_array).cloned().unwrap_or_default()
    }
}

// ---------------------------------------------------------------------------
// tiktok.py
// ---------------------------------------------------------------------------
pub mod tiktok {
    use super::support::*;
    use regex::Regex;
    use serde_json::{json, Value};
    use std::collections::{BTreeMap, HashSet};

    pub const SCRAPECREATORS_BASE: &str = "https://api.scrapecreators.com/v1/tiktok";
    pub const CAPTION_MAX_WORDS: usize = 500;

    fn log(msg: &str) {
        log_source("TikTok", msg);
    }

    #[derive(Debug, Clone)]
    pub struct DepthConfig {
        pub results_per_page: usize,
        pub max_captions: usize,
    }

    pub fn depth_config(depth: &str) -> DepthConfig {
        match depth {
            "quick" => DepthConfig { results_per_page: 10, max_captions: 3 },
            "deep" => DepthConfig { results_per_page: 40, max_captions: 8 },
            _ => DepthConfig { results_per_page: 20, max_captions: 5 },
        }
    }

    fn extract_core_subject(topic: &str) -> String {
        extract_core_subject_noise(topic, Some(VIRAL_NOISE), None, false)
    }

    pub fn expand_tiktok_queries(topic: &str, depth: &str) -> Vec<String> {
        let core = extract_core_subject(topic);
        let mut queries = vec![core.clone()];
        let original_clean = topic
            .trim()
            .trim_end_matches(|c| c == '?' || c == '!' || c == '.')
            .to_string();
        if core.to_lowercase() != original_clean.to_lowercase()
            && original_clean.split_whitespace().count() <= 8
        {
            queries.push(original_clean);
        }
        let qtype = infer_query_intent(topic);
        let variant = match qtype {
            "product" => format!("{core} review OR haul OR unboxing"),
            "comparison" => format!("{core} vs OR compared OR which is better"),
            "how_to" => format!("{core} tutorial OR hack OR tip"),
            _ => format!("{core} edit OR reaction OR trend"),
        };
        queries.push(variant);
        if depth == "deep" {
            queries.push(format!("{core} viral OR fyp OR trending"));
        }
        let cap = match depth {
            "quick" => 1,
            "deep" => 3,
            _ => 2,
        };
        queries.truncate(cap);
        queries
    }

    fn parse_item_date(item: &Value) -> Option<String> {
        let ts = item.get("create_time")?;
        if ts.is_null() {
            return None;
        }
        let secs = match ts {
            Value::Number(n) => n.as_f64(),
            Value::String(s) => s.trim().parse::<f64>().ok(),
            _ => None,
        }?;
        timestamp_to_date(secs)
    }

    pub fn clean_webvtt(text: &str) -> String {
        if text.is_empty() {
            return String::new();
        }
        let mut cleaned = Vec::new();
        let ts_re = Regex::new(r"^\d{2}:\d{2}").ok();
        for raw_line in text.split('\n') {
            let line = raw_line.trim();
            if line.is_empty() || line.starts_with("WEBVTT") || line.contains("-->") {
                continue;
            }
            if ts_re.as_ref().map(|r| r.is_match(line)).unwrap_or(false) {
                continue;
            }
            cleaned.push(line.to_string());
        }
        cleaned.join(" ")
    }

    pub fn parse_items(raw_items: &[Value], core_topic: &str) -> Vec<Value> {
        let mut items = Vec::new();
        for raw in raw_items {
            let video_id = val_str(raw, "aweme_id");
            let text = val_str(raw, "desc");
            let empty_map = serde_json::Map::new();
            let stats = raw.get("statistics").and_then(Value::as_object).unwrap_or(&empty_map);
            let play_count = stats.get("play_count").and_then(Value::as_i64).unwrap_or(0);
            let digg_count = stats.get("digg_count").and_then(Value::as_i64).unwrap_or(0);
            let comment_count = stats.get("comment_count").and_then(Value::as_i64).unwrap_or(0);
            let share_count = stats.get("share_count").and_then(Value::as_i64).unwrap_or(0);

            let author_name = match raw.get("author") {
                Some(Value::Object(a)) => val_str(&Value::Object(a.clone()), "unique_id"),
                Some(Value::String(s)) => s.clone(),
                _ => String::new(),
            };
            let share_url = val_str(raw, "share_url");
            let hashtag_names: Vec<String> = raw
                .get("text_extra")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(|t| t.get("hashtag_name").and_then(Value::as_str))
                        .filter(|s| !s.is_empty())
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default();
            let duration = raw
                .get("video")
                .and_then(Value::as_object)
                .and_then(|v| v.get("duration"))
                .cloned()
                .unwrap_or(Value::Null);
            let date_str = parse_item_date(raw);
            let relevance = token_overlap_relevance(core_topic, &text, &hashtag_names);
            let mut url = share_url.split('?').next().unwrap_or("").to_string();
            if url.is_empty() && !author_name.is_empty() && !video_id.is_empty() {
                url = format!("https://www.tiktok.com/@{author_name}/video/{video_id}");
            }
            let why = if !text.is_empty() {
                format!("TikTok: {}", truncate_chars(&text, 60))
            } else {
                format!("TikTok: {core_topic}")
            };
            items.push(json!({
                "video_id": video_id,
                "text": text,
                "url": url,
                "author_name": author_name,
                "date": date_str,
                "engagement": {
                    "views": play_count,
                    "likes": digg_count,
                    "comments": comment_count,
                    "shares": share_count
                },
                "hashtags": hashtag_names,
                "duration": duration,
                "relevance": relevance,
                "why_relevant": why,
                "caption_snippet": ""
            }));
        }
        items
    }

    fn hashtag_search(hashtag: &str, token: &str) -> Vec<Value> {
        log(&format!("Hashtag search: #{hashtag}"));
        let params = vec![("hashtag".to_string(), hashtag.to_string())];
        let headers = scrapecreators_headers(token);
        let data = match http_get_json(
            &format!("{SCRAPECREATORS_BASE}/search/hashtag"),
            &params,
            &headers,
            30,
            2,
        ) {
            Ok(d) => d,
            Err(e) => {
                log(&format!("Hashtag search error for #{hashtag}: {}", e.message));
                return Vec::new();
            }
        };
        let raw_items = data
            .get("aweme_list")
            .or_else(|| data.get("data"))
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        log(&format!("  -> {} results for #{hashtag}", raw_items.len()));
        raw_items
    }

    fn profile_videos(handle: &str, token: &str, count: usize) -> Vec<Value> {
        log(&format!("Profile videos: @{handle}"));
        let profile_url = "https://api.scrapecreators.com/v3/tiktok/profile/videos";
        let params = vec![
            ("handle".to_string(), handle.to_string()),
            ("sort_by".to_string(), "latest".to_string()),
        ];
        let headers = scrapecreators_headers(token);
        let data = match http_get_json(profile_url, &params, &headers, 30, 2) {
            Ok(d) => d,
            Err(e) => {
                log(&format!("Profile videos error for @{handle}: {}", e.message));
                return Vec::new();
            }
        };
        let mut raw_items = data
            .get("aweme_list")
            .or_else(|| data.get("data"))
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        log(&format!("  -> {} videos from @{handle}", raw_items.len()));
        raw_items.truncate(count);
        raw_items
    }

    pub fn search_tiktok(
        topic: &str,
        from_date: &str,
        to_date: &str,
        depth: &str,
        token: Option<&str>,
    ) -> Value {
        let token = match token {
            Some(t) if !t.is_empty() => t,
            _ => return json!({"items": [], "error": "No SCRAPECREATORS_API_KEY configured"}),
        };
        let config = depth_config(depth);
        let core_topic = extract_core_subject(topic);
        log(&format!(
            "Searching TikTok for '{core_topic}' (depth={depth}, count={})",
            config.results_per_page
        ));
        let params = vec![
            ("query".to_string(), core_topic.clone()),
            ("sort_by".to_string(), "relevance".to_string()),
        ];
        let headers = scrapecreators_headers(token);
        let data = match http_get_json(
            &format!("{SCRAPECREATORS_BASE}/search/keyword"),
            &params,
            &headers,
            30,
            2,
        ) {
            Ok(d) => d,
            Err(e) => {
                log(&format!("ScrapeCreators error: {}", e.message));
                return json!({"items": [], "error": format!("{}: {}", e.kind, e.message)});
            }
        };
        let entries = data
            .get("search_item_list")
            .or_else(|| data.get("data"))
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let mut raw_items: Vec<Value> = Vec::new();
        for entry in entries {
            if let Value::Object(_) = entry {
                if let Some(info) = entry.get("aweme_info") {
                    raw_items.push(info.clone());
                } else {
                    raw_items.push(entry);
                }
            }
        }
        raw_items.truncate(config.results_per_page);
        let mut items = parse_items(&raw_items, &core_topic);
        let in_range: Vec<Value> = items
            .iter()
            .filter(|i| {
                i.get("date")
                    .and_then(Value::as_str)
                    .map(|d| d >= from_date && d <= to_date)
                    .unwrap_or(false)
            })
            .cloned()
            .collect();
        if !in_range.is_empty() {
            let out_of_range = items.len() - in_range.len();
            items = in_range;
            if out_of_range > 0 {
                log(&format!("Filtered {out_of_range} videos outside date range"));
            }
        } else {
            log(&format!("No videos within date range, keeping all {}", items.len()));
        }
        items.sort_by(|a, b| {
            let av = a.pointer("/engagement/views").and_then(Value::as_i64).unwrap_or(0);
            let bv = b.pointer("/engagement/views").and_then(Value::as_i64).unwrap_or(0);
            bv.cmp(&av)
        });
        log(&format!("Found {} TikTok videos", items.len()));
        json!({"items": items})
    }

    pub fn fetch_captions(
        video_items: &[Value],
        token: Option<&str>,
        depth: &str,
    ) -> BTreeMap<String, String> {
        let config = depth_config(depth);
        let max_captions = config.max_captions;
        let mut captions = BTreeMap::new();
        let token = match token {
            Some(t) if !t.is_empty() => t,
            _ => return captions,
        };
        if video_items.is_empty() {
            return captions;
        }
        let top_items: Vec<&Value> = video_items.iter().take(max_captions).collect();
        log(&format!("Enriching captions for {} videos", top_items.len()));
        for item in &top_items {
            let vid = val_str(item, "video_id");
            let text = val_str(item, "text");
            if !text.is_empty() {
                let words: Vec<&str> = text.split_whitespace().collect();
                let caption = if words.len() > CAPTION_MAX_WORDS {
                    format!("{}...", words[..CAPTION_MAX_WORDS].join(" "))
                } else {
                    text
                };
                captions.insert(vid, caption);
            }
        }
        for item in &top_items {
            let vid = val_str(item, "video_id");
            let url = val_str(item, "url");
            if url.is_empty() {
                continue;
            }
            let params = vec![("url".to_string(), url.clone())];
            let headers = scrapecreators_headers(token);
            match http_get_json(
                &format!("{SCRAPECREATORS_BASE}/video/transcript"),
                &params,
                &headers,
                15,
                1,
            ) {
                Ok(data) => {
                    let transcript_val = data.get("transcript").cloned().unwrap_or(Value::Null);
                    let mut transcript = match transcript_val {
                        Value::String(s) => s,
                        Value::Array(arr) => arr
                            .iter()
                            .map(value_to_plain_string)
                            .collect::<Vec<_>>()
                            .join(" "),
                        _ => String::new(),
                    };
                    if !transcript.is_empty() {
                        transcript = clean_webvtt(&transcript);
                        if !transcript.is_empty() {
                            let words: Vec<&str> = transcript.split_whitespace().collect();
                            let caption = if words.len() > CAPTION_MAX_WORDS {
                                format!("{}...", words[..CAPTION_MAX_WORDS].join(" "))
                            } else {
                                transcript
                            };
                            captions.insert(vid, caption);
                        }
                    }
                }
                Err(e) => log(&format!("Transcript fetch failed for {vid}: {}", e.message)),
            }
        }
        let got = captions.values().filter(|v| !v.is_empty()).count();
        log(&format!("Got captions for {got}/{} videos", top_items.len()));
        captions
    }

    pub fn search_and_enrich(
        topic: &str,
        from_date: &str,
        to_date: &str,
        depth: &str,
        token: Option<&str>,
        hashtags: Option<&[String]>,
        creators: Option<&[String]>,
    ) -> Value {
        let core_topic = extract_core_subject(topic);
        let mut seen_ids: HashSet<String> = HashSet::new();
        let mut items: Vec<Value> = Vec::new();
        let mut last_error: Option<String> = None;
        let token_ref = token.filter(|t| !t.is_empty());
        if let (Some(hs), Some(tok)) = (hashtags, token_ref) {
            for hashtag in hs {
                let raw_items = hashtag_search(hashtag, tok);
                for item in parse_items(&raw_items, &core_topic) {
                    let vid = val_str(&item, "video_id");
                    if !vid.is_empty() && seen_ids.insert(vid) {
                        items.push(item);
                    }
                }
            }
        }
        if let (Some(cs), Some(tok)) = (creators, token_ref) {
            for creator in cs {
                let raw_items = profile_videos(creator, tok, 10);
                for item in parse_items(&raw_items, &core_topic) {
                    let vid = val_str(&item, "video_id");
                    if !vid.is_empty() && seen_ids.insert(vid) {
                        items.push(item);
                    }
                }
            }
        }
        let queries = expand_tiktok_queries(topic, depth);
        for q in queries {
            let search_result = search_tiktok(&q, from_date, to_date, depth, token_ref);
            if let Some(err) = search_result.get("error").and_then(Value::as_str) {
                if !err.is_empty() {
                    last_error = Some(err.to_string());
                }
            }
            if let Some(arr) = search_result.get("items").and_then(Value::as_array) {
                for item in arr {
                    let vid = val_str(item, "video_id");
                    if !vid.is_empty() && seen_ids.insert(vid.clone()) {
                        items.push(item.clone());
                    }
                }
            }
        }
        items.sort_by(|a, b| {
            let av = a.pointer("/engagement/views").and_then(Value::as_i64).unwrap_or(0);
            let bv = b.pointer("/engagement/views").and_then(Value::as_i64).unwrap_or(0);
            bv.cmp(&av)
        });
        if items.is_empty() {
            return json!({"items": [], "error": last_error});
        }
        let captions = fetch_captions(&items, token_ref, depth);
        for item in &mut items {
            let vid = val_str(item, "video_id");
            if let Some(caption) = captions.get(&vid) {
                if !caption.is_empty() {
                    if let Value::Object(map) = item {
                        map.insert("caption_snippet".to_string(), Value::String(caption.clone()));
                    }
                }
            }
        }
        json!({"items": items, "error": last_error})
    }

    pub fn parse_tiktok_response(response: &Value) -> Vec<Value> {
        response.get("items").and_then(Value::as_array).cloned().unwrap_or_default()
    }

    pub fn tiktok_total_engagement(item: &Value) -> i64 {
        let eng = item.get("engagement");
        let views = eng.and_then(|e| e.get("views")).and_then(Value::as_i64).unwrap_or(0);
        let likes = eng.and_then(|e| e.get("likes")).and_then(Value::as_i64).unwrap_or(0);
        let comments = eng.and_then(|e| e.get("comments")).and_then(Value::as_i64).unwrap_or(0);
        views + likes + comments
    }

    pub fn enrich_with_comments(
        items: &mut [Value],
        token: Option<&str>,
        max_posts: usize,
        max_comments: usize,
    ) {
        let token = match token {
            Some(t) if !t.is_empty() => t,
            _ => return,
        };
        if items.is_empty() || max_posts == 0 {
            return;
        }
        let mut indices: Vec<usize> = (0..items.len()).collect();
        indices.sort_by(|&a, &b| {
            tiktok_total_engagement(&items[b]).cmp(&tiktok_total_engagement(&items[a]))
        });
        let top_indices: Vec<usize> = indices.into_iter().take(max_posts).collect();
        log(&format!("Enriching comments for {} TikTok posts", top_indices.len()));
        let mut enriched_count = 0usize;
        for idx in top_indices {
            let post_url = items
                .get(idx)
                .map(|it| val_str(it, "url"))
                .unwrap_or_default();
            if post_url.is_empty() {
                continue;
            }
            let comments = fetch_post_comments(&post_url, token, max_comments);
            if !comments.is_empty() {
                if let Some(Value::Object(map)) = items.get_mut(idx) {
                    map.insert("top_comments".to_string(), Value::Array(comments));
                    enriched_count += 1;
                }
            }
        }
        log(&format!("Enriched {enriched_count}/{} posts with comments", max_posts.min(items.len())));
    }

    pub fn fetch_post_comments(
        post_url: &str,
        token: &str,
        max_comments: usize,
    ) -> Vec<Value> {
        let params = vec![
            ("url".to_string(), post_url.to_string()),
            ("trim".to_string(), "true".to_string()),
        ];
        let headers = scrapecreators_headers(token);
        let data = match http_get_json(
            &format!("{SCRAPECREATORS_BASE}/video/comments"),
            &params,
            &headers,
            30,
            2,
        ) {
            Ok(d) => d,
            Err(exc) => {
                log(&format!("Comment fetch error for {post_url}: {}", exc.message));
                return Vec::new();
            }
        };
        let mut raw_comments = data
            .get("comments")
            .or_else(|| data.get("data"))
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        raw_comments.sort_by(|a, b| {
            let av = a.get("digg_count").and_then(Value::as_i64).unwrap_or(0);
            let bv = b.get("digg_count").and_then(Value::as_i64).unwrap_or(0);
            bv.cmp(&av)
        });
        let mut out = Vec::new();
        for c in raw_comments.iter().take(max_comments) {
            let text = val_str(c, "text");
            if text.is_empty() {
                continue;
            }
            let user = c.get("user").and_then(Value::as_object);
            let author = user
                .and_then(|u| map_first_string(u, &["unique_id", "nickname"]))
                .unwrap_or_default();
            let create_time = c.get("create_time").and_then(Value::as_f64);
            let date_str = create_time
                .and_then(timestamp_to_date)
                .unwrap_or_default();
            out.push(json!({
                "author": author,
                "text": truncate_chars(&text, 400),
                "digg_count": c.get("digg_count").and_then(Value::as_i64).unwrap_or(0),
                "date": date_str
            }));
        }
        out
    }

    pub fn parse_tiktok_depth(depth: &str) -> (usize, usize) {
        let c = depth_config(depth);
        (c.results_per_page, c.max_captions)
    }

    pub fn stable_sort_tiktok_items(items: &mut [Value]) {
        items.sort_by(|a, b| {
            let av = a.pointer("/engagement/views").and_then(Value::as_i64).unwrap_or(0);
            let bv = b.pointer("/engagement/views").and_then(Value::as_i64).unwrap_or(0);
            bv.cmp(&av)
        });
    }
}

// ---------------------------------------------------------------------------
// topic_shape.py
// ---------------------------------------------------------------------------
pub mod topic_shape {
    use regex::Regex;

    const MAX_NAME_WORDS: usize = 6;
    const MAX_NAME_CHARS: usize = 80;
    const EDGE_CHARS: &str = "!\"#$%&'()*+,-./:;<=>?@[\\]^_`{|}~–—…";
    const TRAILING_JUNK: &str = ".,;:!?…'\"`- ";

    const ENTITY_STOPWORDS: &[&str] = &[
        "the", "a", "an", "to", "for", "how", "is", "in", "of", "on", "and",
        "with", "from", "by", "at", "this", "that", "it", "what", "are", "do",
        "can", "his", "her", "he", "she", "its", "was", "has", "new", "just",
        "says", "said", "will", "about", "after", "now", "all", "been", "here",
        "not", "out", "up", "more", "also", "but", "who", "year", "first",
        "make", "being", "making", "over", "into", "than", "they", "their",
        "would", "could", "get", "got", "some", "like", "back", "going",
        "breaking", "https", "http", "www", "com",
    ];

    const ANCHOR_EXTRA: &[&str] = &[
        "i", "i'm", "i've", "i'd", "i'll", "me", "my", "mine", "myself",
        "we", "we're", "we've", "our", "ours", "us", "you", "you're", "your",
        "yours", "am", "were", "be", "why", "when", "where", "which", "whom",
        "whose", "does", "did", "doing", "done", "should", "shall", "may",
        "might", "must", "if", "or", "so", "as", "any", "anyone", "anybody",
        "someone", "somebody", "everyone", "everybody", "nobody", "none", "no",
        "yes", "please", "thanks", "thank", "really", "actually", "very", "well",
        "while", "during", "still", "even", "ever", "never", "always", "don't",
        "dont", "can't", "cant", "won't", "wont", "isn't", "isnt", "aren't",
        "arent", "doesn't", "doesnt", "didn't", "didnt", "it's", "that's",
        "there's", "here's", "let's", "what's", "who's", "how's", "mean", "means",
        "meant", "same", "thing", "things", "stuff", "way", "ways", "lot", "lots",
        "kind", "sort", "today", "yesterday", "tomorrow",
    ];

    const SCAFFOLD_PATTERNS: &[&str] = &[
        r"^(show hn|ask hn|tell hn|launch hn|psa|eli5|tifu|til|discussion|question|help|advice|update|rant|vent|meta)\s*[:\-–—]\s*",
        r"^(how|what|when|where|which|why|who)\s+(do|does|did|is|are|was|were|am|can|could|should|would|will|to|i|we|you|your|my|one)\s+",
        r"^(is|are|does|do|did|can|could|should|would|will|has|have|am)\s+(there|it|this|anyone|anybody|someone|somebody|we|you|i|they|my|your)\s+",
        r"^(i|we)\s+(think|believe|feel|guess|wonder|noticed|realized|have run|have been|have|had|am|was|were|just|finally|recently|need|want|would like|tried|keep|built|made|created|wrote|spent)\s+",
        r"^(i'm|i've|i'd|we're|we've)\s+",
        r"^my\s+(coworker|co-worker|colleague|boss|friend|manager|team|company|startup|wife|husband|partner|mom|dad|mother|father|brother|sister|son|daughter|kid|kids|roommate|neighbor)\s+\w+\s+",
        r"^(hey|hi|hello|guys|folks|please|okay|ok|so|honestly|serious question)[,!\s]\s*",
        r"^(a|an|the)\s+",
    ];

    #[derive(Debug, Clone)]
    struct Token {
        display: String,
        lower: String,
        is_anchor: bool,
        breaks_after: bool,
    }

    fn is_stopword(word: &str) -> bool {
        ENTITY_STOPWORDS.contains(&word) || ANCHOR_EXTRA.contains(&word)
    }

    fn is_word_char(c: char) -> bool {
        c.is_alphanumeric() || c == '_'
    }

    fn fold_possessives(text: &str) -> String {
        let chars: Vec<char> = text.chars().collect();
        let mut out = String::with_capacity(text.len());
        let mut i = 0;
        while i < chars.len() {
            if i + 2 < chars.len()
                && chars[i] == '\''
                && (chars[i + 1] == 's' || chars[i + 1] == 'S')
                && i > 0
                && is_word_char(chars[i - 1])
                && (i + 2 == chars.len() || !is_word_char(chars[i + 2]))
            {
                i += 2;
                continue;
            }
            out.push(chars[i]);
            i += 1;
        }
        out
    }

    fn strip_lone_apostrophes(text: &str) -> String {
        let chars: Vec<char> = text.chars().collect();
        let mut out = String::with_capacity(text.len());
        for (i, &c) in chars.iter().enumerate() {
            if c == '\'' {
                let prev_word = i > 0 && is_word_char(chars[i - 1]);
                let next_word = i + 1 < chars.len() && is_word_char(chars[i + 1]);
                if !prev_word || !next_word {
                    out.push(' ');
                    continue;
                }
            }
            out.push(c);
        }
        out
    }

    fn normalize(text: &str) -> String {
        if text.is_empty() {
            return String::new();
        }
        let replaced = text
            .replace('’', "'")
            .replace('‘', "'")
            .replace('`', "'")
            .replace('´', "'");
        let folded = fold_possessives(&replaced);
        let no_double_quotes = if let Ok(re) = Regex::new("[\"“”„«»]") {
            re.replace_all(&folded, " ").to_string()
        } else {
            folded
        };
        let no_lone = strip_lone_apostrophes(&no_double_quotes);
        no_lone.split_whitespace().collect::<Vec<_>>().join(" ")
    }

    fn strip_scaffolding(text: &str) -> String {
        let patterns: Vec<Regex> = SCAFFOLD_PATTERNS
            .iter()
            .filter_map(|p| Regex::new(&format!("(?i){p}")).ok())
            .collect();
        let mut current = text.to_string();
        for _ in 0..6 {
            let before = current.clone();
            for re in &patterns {
                let replaced = re.replacen(&current, 1, "").to_string();
                current = replaced.trim_start_matches(|c| c == ' ' || c == ',' || c == '-').to_string();
            }
            if current == before {
                break;
            }
        }
        current.trim().to_string()
    }

    fn is_anchor(display: &str) -> bool {
        if display.is_empty() {
            return false;
        }
        let lower = display.to_lowercase();
        if is_stopword(&lower) {
            return false;
        }
        if display.chars().any(|c| c.is_ascii_digit()) {
            return true;
        }
        let chars: Vec<char> = display.chars().collect();
        if chars.len() < 2 {
            return false;
        }
        if chars[0].is_uppercase() {
            return true;
        }
        chars[1..].iter().any(|c| c.is_uppercase())
    }

    fn tokenize(text: &str) -> Vec<Token> {
        let sentence_end = Regex::new(r"[.!?;:,]$").ok();
        let mut tokens: Vec<Token> = Vec::new();
        for raw in text.split_whitespace() {
            let display = raw.trim_matches(|c| EDGE_CHARS.contains(c)).to_string();
            if display.is_empty() {
                if let Some(last) = tokens.last_mut() {
                    last.breaks_after = true;
                }
                continue;
            }
            let breaks_after = sentence_end
                .as_ref()
                .map(|re| re.is_match(raw))
                .unwrap_or(false);
            let lower = display.to_lowercase();
            let anchor = is_anchor(&display);
            tokens.push(Token { display, lower, is_anchor: anchor, breaks_after });
        }
        tokens
    }

    fn entity_phrase(tokens: &[Token]) -> Option<Vec<String>> {
        let mut runs: Vec<(usize, usize)> = Vec::new();
        let mut i = 0usize;
        while i < tokens.len() {
            if tokens[i].is_anchor {
                let mut j = i;
                while j + 1 < tokens.len()
                    && tokens[j + 1].is_anchor
                    && !tokens[j].breaks_after
                {
                    j += 1;
                }
                runs.push((i, j));
                i = j + 1;
            } else {
                i += 1;
            }
        }
        if runs.is_empty() {
            return None;
        }
        let mut merged: Vec<(usize, usize)> = vec![runs[0]];
        for &(start, end) in runs.iter().skip(1) {
            let (prev_start, prev_end) = match merged.last() {
                Some(&r) => r,
                None => (start, end),
            };
            let gap: &[Token] = if prev_end + 1 <= start { &tokens[prev_end + 1..start] } else { &[] };
            let merge = !gap.is_empty()
                && gap.len() <= 2
                && !tokens[prev_end].breaks_after
                && gap.iter().all(|g| !is_stopword(&g.lower) && !g.breaks_after);
            if merge {
                if let Some(last) = merged.last_mut() {
                    *last = (prev_start, end);
                }
            } else {
                merged.push((start, end));
            }
        }
        let mut words: Vec<String> = Vec::new();
        let mut last_index: Option<usize> = None;
        for &(start, mut end) in &merged {
            let mut span: Vec<String> = tokens[start..=end]
                .iter()
                .map(|t| t.display.clone())
                .collect();
            if words.is_empty() && span.len() > MAX_NAME_WORDS {
                span.truncate(MAX_NAME_WORDS);
                end = start + MAX_NAME_WORDS - 1;
            }
            if words.len() + span.len() > MAX_NAME_WORDS {
                break;
            }
            words.extend(span);
            last_index = Some(end);
        }
        if let Some(li) = last_index {
            if !words.is_empty() && words.len() < MAX_NAME_WORDS && li + 1 < tokens.len() {
                let nxt = &tokens[li + 1];
                if !tokens[li].breaks_after
                    && !nxt.is_anchor
                    && nxt.display.chars().all(|c| !c.is_uppercase())
                    && nxt.display.ends_with('s')
                    && !is_stopword(&nxt.lower)
                {
                    words.push(nxt.display.clone());
                }
            }
        }
        if words.is_empty() { None } else { Some(words) }
    }

    fn finalize(words: &[String]) -> String {
        let joined: Vec<&str> = words.iter().map(String::as_str).filter(|w| !w.is_empty()).collect();
        let mut name = joined.join(" ").trim().to_string();
        if name.chars().count() > MAX_NAME_CHARS {
            name = name.chars().take(MAX_NAME_CHARS).collect::<String>().trim_end().to_string();
        }
        let name = name.trim_matches(|c| TRAILING_JUNK.contains(c)).to_string();
        name.split_whitespace().collect::<Vec<_>>().join(" ")
    }

    pub fn distill_topic_name(title: &str, snippet: &str) -> String {
        let base = if normalize(title).is_empty() { normalize(snippet) } else { normalize(title) };
        if base.is_empty() {
            return String::new();
        }
        let stripped = strip_scaffolding(&base);
        let mut tokens = tokenize(&stripped);
        if tokens.is_empty() {
            tokens = tokenize(&base);
            if tokens.is_empty() {
                return String::new();
            }
        }
        let words: Vec<String> = tokens.iter().map(|t| t.display.clone()).collect();
        if words.len() <= MAX_NAME_WORDS
            && (tokens[0].is_anchor || !tokens.iter().any(|t| t.is_anchor))
        {
            return finalize(&words);
        }
        if let Some(phrase) = entity_phrase(&tokens) {
            return finalize(&phrase);
        }
        if !snippet.is_empty() {
            let snippet_tokens = tokenize(&strip_scaffolding(&normalize(snippet)));
            if let Some(phrase) = entity_phrase(&snippet_tokens) {
                return finalize(&phrase);
            }
        }
        finalize(&words[..words.len().min(MAX_NAME_WORDS)])
    }

    pub fn is_junk_shape(title: &str, snippet: &str) -> bool {
        let mut cleaned = normalize(title);
        if cleaned.is_empty() {
            cleaned = normalize(snippet);
            if cleaned.is_empty() {
                return true;
            }
        }
        let lower = cleaned.to_lowercase();
        let launch = Regex::new(r"^(show hn|launch hn)\b").ok();
        if launch.as_ref().map(|r| r.is_match(&lower)).unwrap_or(false) {
            return false;
        }
        let wh = Regex::new(r"^(how|what|why|when|where|which|who)\s+(do|does|did|is|are|was|were|am|can|could|should|would|will|to|i|we|you|your|my|one)\b").ok();
        let aux = Regex::new(r"^(is|are|does|do|did|can|could|should|would|will|has|have|am)\s+(there|it|this|anyone|anybody|someone|somebody|we|you|i|they|my|your)\b").ok();
        if wh.as_ref().map(|r| r.is_match(&lower)).unwrap_or(false)
            || aux.as_ref().map(|r| r.is_match(&lower)).unwrap_or(false)
        {
            return true;
        }
        let help = Regex::new(r"\bneed (some |a little )?(help|advice)\b|\bplease help\b|\bhelp me\b|^help\b|\bany (advice|recommendation|recommendations|suggestions|recs|tips)\b|\blooking for (advice|recommendations|suggestions|help|tips)\b|\bwhere (do|should|would) (i|we) (even )?(start|begin)\b|\bwhere to start\b|\bbeginner (question|here)\b|\bnoob (question|here)\b|\btotal beginner\b|\bcomplete beginner\b|\bam i missing something\b|\brecommend me\b").ok();
        let musing = Regex::new(r"^(i think|i feel|i believe|i guess|i wonder|i have been|i've been|i keep|my thoughts|thoughts on|unpopular opinion|hot take|am i the only one|is it just me|anyone else|does anyone else|rant|vent|change my mind|cmv)\b").ok();
        let everyone = Regex::new(r"\beveryone (is|does|says|seems|keeps|wants)\b.{0,80}\bbut (do|are|can|should|will|did) we\b").ok();
        if help.as_ref().map(|r| r.is_match(&lower)).unwrap_or(false)
            || musing.as_ref().map(|r| r.is_match(&lower)).unwrap_or(false)
            || everyone.as_ref().map(|r| r.is_match(&lower)).unwrap_or(false)
        {
            return true;
        }
        let has_entity = tokenize(&cleaned).iter().any(|t| t.is_anchor);
        if (lower.ends_with('?') || lower.ends_with('？')) && !has_entity {
            return true;
        }
        if !has_entity && !snippet.is_empty() {
            let snippet_lower = normalize(snippet).to_lowercase();
            if help.as_ref().map(|r| r.is_match(&snippet_lower)).unwrap_or(false)
                || musing.as_ref().map(|r| r.is_match(&snippet_lower)).unwrap_or(false)
                || aux.as_ref().map(|r| r.is_match(&snippet_lower)).unwrap_or(false)
                || everyone.as_ref().map(|r| r.is_match(&snippet_lower)).unwrap_or(false)
            {
                return true;
            }
        }
        false
    }
}

// ---------------------------------------------------------------------------
// usage.py (provider-reported charges for watchlist subprocess)
// ---------------------------------------------------------------------------
pub mod usage {
    use super::support::*;
    use serde_json::{json, Value};
    use std::collections::HashMap;
    use std::path::Path;

    pub const JOURNAL_ENV: &str = "LAST30DAYS_USAGE_JOURNAL";

    pub type Attempt = (String, String, String);

    fn paid_hosts() -> HashMap<&'static str, &'static str> {
        let mut m = HashMap::new();
        for (host, provider) in [
            ("openrouter.ai", "openrouter"),
            ("api.perplexity.ai", "perplexity"),
            ("api.openai.com", "openai"),
            ("api.x.ai", "xai"),
            ("generativelanguage.googleapis.com", "gemini"),
            ("api.scrapecreators.com", "scrapecreators"),
            ("api.search.brave.com", "brave"),
            ("api.tavily.com", "tavily"),
            ("api.exa.ai", "exa"),
            ("google.serper.dev", "serper"),
            ("api.parallel.ai", "parallel"),
            ("api.x.com", "x"),
            ("api.twitter.com", "x"),
            ("xquik.com", "xquik"),
            ("api.groq.com", "groq"),
        ] {
            m.insert(host, provider);
        }
        m
    }

    fn journal_path() -> Option<String> {
        std::env::var(JOURNAL_ENV).ok().filter(|s| !s.is_empty())
    }

    pub fn create_journal(path: &Path) -> Result<(), String> {
        match std::fs::OpenOptions::new().create_new(true).write(true).open(path) {
            Ok(_) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                Err(format!("journal exists: {e}"))
            }
            Err(e) => Err(format!("journal create failed: {e}")),
        }
    }

    pub fn begin(provider: &str) -> Option<Attempt> {
        let path = journal_path()?;
        let attempt_id = now_uuid_hex();
        let record = json!({
            "id": attempt_id.clone(),
            "provider": provider,
            "cost": Value::Null,
            "unknown": 1,
            "prompt_tokens": 0,
            "completion_tokens": 0
        });
        if write_json_line(&path, &record).is_err() {
            return None;
        }
        Some((path, attempt_id, provider.to_string()))
    }

    pub fn begin_http(url: &str, method: &str) -> Option<Attempt> {
        if journal_path().is_none() {
            return None;
        }
        let host = parse_hostname(url);
        let hosts = paid_hosts();
        let mut provider = hosts.get(host.as_str()).copied();
        if provider == Some("perplexity") && method.eq_ignore_ascii_case("GET") {
            return None;
        }
        if provider.is_none() {
            for name in ["OPENAI", "XAI", "OPENROUTER"] {
                let key = format!("{name}_BASE_URL");
                if let Ok(override_url) = std::env::var(&key) {
                    if !override_url.is_empty() {
                        let ov_host = parse_hostname(&override_url);
                        let url_host_port = url
                            .split("://")
                            .nth(1)
                            .unwrap_or("")
                            .split('/')
                            .next()
                            .unwrap_or("")
                            .to_lowercase();
                        let ov_port = override_url
                            .split("://")
                            .nth(1)
                            .unwrap_or("")
                            .split('/')
                            .next()
                            .unwrap_or("")
                            .to_lowercase();
                        if ov_port == url_host_port {
                            provider = Some(match name {
                                "OPENAI" => "openai",
                                "XAI" => "xai",
                                _ => "openrouter",
                            });
                            break;
                        }
                        let _ = ov_host;
                    }
                }
            }
        }
        provider.and_then(begin)
    }

    pub fn cancel(attempt: Option<&Attempt>) {
        let attempt = match attempt {
            Some(a) => a,
            None => return,
        };
        let (path, attempt_id, _) = attempt;
        let records = read_json_lines(path);
        let kept: Vec<Value> = records
            .into_iter()
            .filter(|r| val_str(r, "id") != *attempt_id)
            .collect();
        let _ = write_json_lines(path, &kept);
    }

    pub fn finish(attempt: Option<&Attempt>, payload: &Value) {
        let attempt = match attempt {
            Some(a) => a,
            None => return,
        };
        if !payload.is_object() {
            return;
        }
        let (path, attempt_id, provider) = attempt;
        let usage_obj = match payload.get("usage").and_then(Value::as_object) {
            Some(u) => u,
            None => return,
        };
        let cost_value = match usage_obj.get("cost") {
            Some(v) => v,
            None => return,
        };
        let cost = if provider == "perplexity" {
            let obj = match cost_value.as_object() {
                Some(o) => o,
                None => return,
            };
            if obj.get("currency").and_then(Value::as_str) != Some("USD") {
                return;
            }
            match obj.get("total_cost").and_then(Value::as_f64) {
                Some(v) => v,
                None => return,
            }
        } else if provider == "openrouter" {
            match cost_value {
                Value::Bool(_) => return,
                Value::Number(n) => match n.as_f64() {
                    Some(v) => v,
                    None => return,
                },
                _ => return,
            }
        } else {
            return;
        };
        if !cost.is_finite() || cost < 0.0 {
            return;
        }
        let status = payload.get("status").and_then(Value::as_str).unwrap_or("");
        let unknown = i64::from(status == "queued" || status == "in_progress");
        let prompt = usage_obj
            .get("prompt_tokens")
            .or_else(|| usage_obj.get("input_tokens"))
            .and_then(Value::as_i64)
            .filter(|v| *v >= 0)
            .unwrap_or(0);
        let completion = usage_obj
            .get("completion_tokens")
            .or_else(|| usage_obj.get("output_tokens"))
            .and_then(Value::as_i64)
            .filter(|v| *v >= 0)
            .unwrap_or(0);
        let mut records = read_json_lines(path);
        for rec in &mut records {
            if val_str(rec, "id") == *attempt_id {
                if let Value::Object(map) = rec {
                    map.insert("cost".to_string(), json!(cost));
                    map.insert("unknown".to_string(), json!(unknown));
                    map.insert("prompt_tokens".to_string(), json!(prompt));
                    map.insert("completion_tokens".to_string(), json!(completion));
                }
            }
        }
        let _ = write_json_lines(path, &records);
    }

    pub fn read_journal(path: &Path) -> Value {
        let path_str = path.to_string_lossy().to_string();
        if !path.exists() {
            return json!({
                "token_cost": 0.0,
                "cost_unknown": 1,
                "prompt_tokens": 0,
                "completion_tokens": 0
            });
        }
        let records = read_json_lines(&path_str);
        let mut total_cost = 0.0f64;
        let mut unknown_sum = 0i64;
        let mut prompt = 0i64;
        let mut completion = 0i64;
        for rec in &records {
            if let Some(c) = rec.get("cost").and_then(Value::as_f64) {
                total_cost += c;
            }
            unknown_sum += val_i64(rec, "unknown");
            prompt += val_i64(rec, "prompt_tokens");
            completion += val_i64(rec, "completion_tokens");
        }
        json!({
            "token_cost": total_cost,
            "cost_unknown": i64::from(unknown_sum > 0),
            "prompt_tokens": prompt,
            "completion_tokens": completion
        })
    }
}

// ---------------------------------------------------------------------------
// transcribe.py
// ---------------------------------------------------------------------------
pub mod transcribe {
    use super::support::*;
    use serde_json::Value;
    use std::path::Path;

    pub const MAX_UPLOAD_BYTES: u64 = 25 * 1024 * 1024;
    pub const CHUNK_SECONDS: u32 = 600;

    fn provider_endpoint(provider: &str) -> Option<&'static str> {
        match provider {
            "groq" => Some("https://api.groq.com/openai/v1/audio/transcriptions"),
            "openai" => Some("https://api.openai.com/v1/audio/transcriptions"),
            _ => None,
        }
    }

    fn provider_model(provider: &str) -> Option<&'static str> {
        match provider {
            "groq" => Some("whisper-large-v3"),
            "openai" => Some("whisper-1"),
            _ => None,
        }
    }

    #[derive(Debug, Clone)]
    pub struct TranscriptResult {
        pub text: String,
        pub ok: bool,
        pub reason: String,
        pub provider: String,
        pub chunks: usize,
        pub health: Option<SourceHealth>,
    }

    impl Default for TranscriptResult {
        fn default() -> Self {
            Self {
                text: String::new(),
                ok: false,
                reason: String::new(),
                provider: String::new(),
                chunks: 0,
                health: None,
            }
        }
    }

    fn transcription_providers(config: &Value) -> Vec<(String, String)> {
        let mut providers = Vec::new();
        for (name, key_name) in [("groq", "GROQ_API_KEY"), ("openai", "OPENAI_API_KEY")] {
            if let Some(key) = config
                .get(key_name)
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .or_else(|| std::env::var(key_name).ok().filter(|s| !s.is_empty()))
            {
                providers.push((name.to_string(), key));
            }
        }
        providers
    }

    pub fn is_available(config: &Value) -> bool {
        which("ffmpeg") && !transcription_providers(config).is_empty()
    }

    fn degraded(reason: &str, state: &str) -> TranscriptResult {
        TranscriptResult {
            text: String::new(),
            ok: false,
            reason: reason.to_string(),
            provider: String::new(),
            chunks: 0,
            health: Some(SourceHealth::with_reason("transcribe", state, reason)),
        }
    }

    fn make_workdir() -> Option<std::path::PathBuf> {
        let base = std::env::temp_dir();
        let dir = base.join(format!("l30d-transcribe-{}", now_uuid_hex()));
        match std::fs::create_dir_all(&dir) {
            Ok(_) => Some(dir),
            Err(_) => None,
        }
    }

    fn run_command(command: &[String], timeout: f64) -> bool {
        match run_with_timeout(command, timeout) {
            Ok(res) => res.returncode == 0,
            Err(_) => false,
        }
    }

    fn acquire_audio(source: &str, workdir: &Path, timeout: f64) -> Option<String> {
        let raw: String;
        if source.starts_with("http") {
            let raw_path = workdir.join("raw.m4a");
            raw = raw_path.to_string_lossy().to_string();
            let cmd = vec![
                "yt-dlp".to_string(),
                "-f".to_string(),
                "bestaudio".to_string(),
                "-o".to_string(),
                raw.clone(),
                "--no-playlist".to_string(),
                source.to_string(),
            ];
            if !run_command(&cmd, timeout) {
                return None;
            }
            if !raw_path.exists() {
                return None;
            }
        } else {
            if !Path::new(source).exists() {
                return None;
            }
            raw = source.to_string();
        }
        let out = workdir.join("audio.mp3").to_string_lossy().to_string();
        let cmd = vec![
            "ffmpeg".to_string(),
            "-y".to_string(),
            "-i".to_string(),
            raw,
            "-ac".to_string(),
            "1".to_string(),
            "-ar".to_string(),
            "16000".to_string(),
            "-b:a".to_string(),
            "32k".to_string(),
            out.clone(),
        ];
        if !run_command(&cmd, timeout) {
            return None;
        }
        if Path::new(&out).exists() { Some(out) } else { None }
    }

    fn chunk_audio(audio_path: &str, workdir: &Path) -> Vec<String> {
        let size = match std::fs::metadata(audio_path) {
            Ok(m) => m.len(),
            Err(_) => return Vec::new(),
        };
        if size <= MAX_UPLOAD_BYTES {
            return vec![audio_path.to_string()];
        }
        let pattern = workdir.join("chunk_%03d.mp3").to_string_lossy().to_string();
        let cmd = vec![
            "ffmpeg".to_string(),
            "-y".to_string(),
            "-i".to_string(),
            audio_path.to_string(),
            "-f".to_string(),
            "segment".to_string(),
            "-segment_time".to_string(),
            CHUNK_SECONDS.to_string(),
            "-c".to_string(),
            "copy".to_string(),
            pattern,
        ];
        if !run_command(&cmd, 120.0) {
            return vec![audio_path.to_string()];
        }
        let mut chunks: Vec<String> = Vec::new();
        if let Ok(entries) = std::fs::read_dir(workdir) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                if name.starts_with("chunk_") {
                    chunks.push(entry.path().to_string_lossy().to_string());
                }
            }
        }
        chunks.sort();
        if chunks.is_empty() { vec![audio_path.to_string()] } else { chunks }
    }

    fn post_audio(provider: &str, path: &str, api_key: &str, timeout: f64) -> Option<String> {
        let endpoint = provider_endpoint(provider)?;
        let model = provider_model(provider)?;
        let fields = vec![("model".to_string(), model.to_string())];
        let data = http_post_multipart(
            endpoint,
            &fields,
            path,
            "file",
            api_key,
            timeout.max(1.0) as u64,
        )
        .ok()?;
        data.get("text").and_then(Value::as_str).map(str::to_string)
    }

    fn transcribe_chunk(
        path: &str,
        providers: &[(String, String)],
        timeout: f64,
    ) -> (Option<String>, String) {
        for (name, key) in providers {
            let attempt = super::usage::begin(name);
            let result = post_audio(name, path, key, timeout);
            if let Some(text) = result {
                return (Some(text), name.clone());
            }
            super::usage::cancel(attempt.as_ref());
            log_debug(&format!("transcribe: provider {name} failed on a chunk"));
        }
        (None, String::new())
    }

    pub fn transcribe_media(source: &str, config: &Value, timeout: f64) -> TranscriptResult {
        if !which("ffmpeg") {
            return degraded("ffmpeg not installed", MISSING);
        }
        let providers = transcription_providers(config);
        if providers.is_empty() {
            return degraded(
                "no transcription provider key (set GROQ_API_KEY or OPENAI_API_KEY)",
                MISSING,
            );
        }
        let workdir = match make_workdir() {
            Some(d) => d,
            None => return degraded("could not create work directory", ERROR),
        };
        let result = (|| {
            let audio_path = match acquire_audio(source, &workdir, timeout) {
                Some(p) => p,
                None => return degraded("could not acquire/compress audio", ERROR),
            };
            let chunk_paths = chunk_audio(&audio_path, &workdir);
            if chunk_paths.is_empty() {
                return degraded("audio chunking produced no segments", ERROR);
            }
            let mut texts: Vec<String> = Vec::new();
            let mut used_provider = String::new();
            for chunk in &chunk_paths {
                let (chunk_text, provider) = transcribe_chunk(chunk, &providers, timeout);
                let chunk_text = match chunk_text {
                    Some(t) => t,
                    None => {
                        return degraded(
                            &format!(
                                "all providers failed on a chunk ({}/{} done)",
                                texts.len(),
                                chunk_paths.len()
                            ),
                            ERROR,
                        );
                    }
                };
                texts.push(chunk_text);
                if !provider.is_empty() {
                    used_provider = provider;
                }
            }
            let joined = texts
                .iter()
                .map(|t| t.trim())
                .filter(|t| !t.is_empty())
                .collect::<Vec<_>>()
                .join("\n");
            if joined.is_empty() {
                return degraded("transcription produced empty text", DEGRADED);
            }
            TranscriptResult {
                text: joined,
                ok: true,
                reason: String::new(),
                provider: used_provider,
                chunks: chunk_paths.len(),
                health: Some(SourceHealth::new("transcribe", OK)),
            }
        })();
        let _ = std::fs::remove_dir_all(&workdir);
        result
    }

    pub fn run_cli_command(command: &[String], timeout: f64) -> bool {
        run_command(command, timeout)
    }
}

// ---------------------------------------------------------------------------
// trustpilot.py
// ---------------------------------------------------------------------------
pub mod trustpilot {
    use super::support::*;
    use regex::Regex;
    use serde_json::{json, Value};
    use std::collections::BTreeMap;
    use std::sync::{Mutex, OnceLock};
    use std::time::Instant;

    pub const CLI_BIN: &str = "trustpilot-pp-cli";
    pub const SEARCH_TIMEOUT: u64 = 75;
    pub const AUTH_STATUS_TIMEOUT: u64 = 20;
    pub const NO_BROWSER_ENV: &str = "LAST30DAYS_TRUSTPILOT_NO_BROWSER";
    pub const DOMAIN_DOMINANCE_FACTOR: i64 = 50;
    pub const WARMUP_TTL_SECONDS: f64 = 240.0;

    const GENERIC_TOKENS: &[&str] = &[
        "ai", "best", "top", "vs", "review", "reviews", "guide", "tutorial", "how",
        "what", "why", "agents", "agent", "memory", "tips", "news",
    ];

    const TECH_TOKENS: &[&str] = &[
        "python", "javascript", "typescript", "java", "rust", "ruby", "php",
        "kotlin", "scala", "golang", "swift", "elixir", "erlang", "haskell",
        "react", "vue", "angular", "svelte", "django", "flask", "rails", "spring",
        "node", "nodejs", "deno", "bun", "express", "nextjs", "nuxt", "linux",
        "ubuntu", "debian", "fedora", "windows", "macos", "android", "docker",
        "kubernetes", "k8s", "terraform", "ansible", "nginx", "redis", "postgres",
        "postgresql", "mysql", "sqlite", "mongodb", "kafka", "graphql", "webpack",
        "vite", "wasm",
    ];

    fn log(msg: &str) {
        log_source("Trustpilot", msg);
    }

    fn domain_re() -> Option<Regex> {
        Regex::new(r"\b[a-z0-9][a-z0-9-]*\.(com|io|co|net|org|app|ai|dev|gg|tech|shop|store)\b").ok()
    }

    fn domain_cache() -> &'static Mutex<BTreeMap<String, Option<String>>> {
        static CACHE: OnceLock<Mutex<BTreeMap<String, Option<String>>>> = OnceLock::new();
        CACHE.get_or_init(|| Mutex::new(BTreeMap::new()))
    }

    fn warmup_at() -> &'static Mutex<Option<Instant>> {
        static WARMUP: OnceLock<Mutex<Option<Instant>>> = OnceLock::new();
        WARMUP.get_or_init(|| Mutex::new(None))
    }

    pub fn is_available() -> bool {
        which(CLI_BIN)
    }

    fn truthy_value(value: Option<&Value>) -> bool {
        let text = match value {
            Some(v) if !v.is_null() => value_to_plain_string(v).trim().to_lowercase(),
            _ => String::new(),
        };
        matches!(text.as_str(), "1" | "true" | "yes" | "on")
    }

    fn harvest_allowed(config: Option<&Value>) -> bool {
        if let Some(cfg) = config {
            if truthy_value(cfg.get(NO_BROWSER_ENV)) {
                return false;
            }
        }
        let env_val = std::env::var(NO_BROWSER_ENV).ok();
        let env_truthy = env_val
            .map(|v| matches!(v.trim().to_lowercase().as_str(), "1" | "true" | "yes" | "on"))
            .unwrap_or(false);
        !env_truthy
    }

    pub fn is_brand_shaped(topic: &str) -> bool {
        let text = topic.trim();
        if text.is_empty() {
            return false;
        }
        if domain_re().map(|r| r.is_match(&text.to_lowercase())).unwrap_or(false) {
            return true;
        }
        let words: Vec<&str> = text.split_whitespace().collect();
        if words.len() > 2 {
            return false;
        }
        if words.iter().any(|w| {
            let l = w.to_lowercase();
            GENERIC_TOKENS.contains(&l.as_str()) || TECH_TOKENS.contains(&l.as_str())
        }) {
            return false;
        }
        words.iter().any(|w| w.chars().next().map(|c| c.is_uppercase()).unwrap_or(false))
    }

    fn company_identifier(topic: &str) -> String {
        if let Ok(re) = Regex::new(r"\b[a-z0-9][a-z0-9-]*\.(com|io|co|net|org|app|ai|dev|gg|tech|shop|store)\b") {
            if let Some(m) = re.find(topic.to_lowercase().as_str()) {
                return m.as_str().to_string();
            }
        }
        topic.trim().to_string()
    }

    fn build_info_args(identifier: &str) -> Vec<String> {
        vec![CLI_BIN.to_string(), "info".to_string(), identifier.to_string(), "--agent".to_string()]
    }

    fn normalize_name(text: &str) -> String {
        text.to_lowercase().chars().filter(|c| c.is_ascii_alphanumeric()).collect()
    }

    fn warmup_fresh() -> bool {
        match warmup_at().lock() {
            Ok(guard) => match *guard {
                Some(at) => at.elapsed().as_secs_f64() < WARMUP_TTL_SECONDS,
                None => false,
            },
            Err(_) => false,
        }
    }

    pub fn reset_state_for_tests() {
        if let Ok(mut cache) = domain_cache().lock() {
            cache.clear();
        }
        if let Ok(mut w) = warmup_at().lock() {
            *w = None;
        }
    }

    fn select_search_hit(topic: &str, hits: &[Value]) -> Option<String> {
        let want = normalize_name(topic);
        if want.is_empty() {
            return None;
        }
        let mut matching: Vec<(i64, String)> = Vec::new();
        for hit in hits {
            let obj = match hit.as_object() {
                Some(o) => o,
                None => continue,
            };
            let domain = map_first_string(obj, &["domain", "identifyingName"])
                .unwrap_or_default()
                .trim()
                .to_string();
            let name = map_first_string(obj, &["displayName", "name"])
                .unwrap_or_default()
                .trim()
                .to_string();
            if domain.is_empty() || normalize_name(&name) != want {
                continue;
            }
            let count = hit
                .get("numberOfReviews")
                .and_then(Value::as_i64)
                .or_else(|| {
                    hit.get("numberOfReviews")
                        .and_then(Value::as_str)
                        .and_then(|s| s.parse::<i64>().ok())
                })
                .unwrap_or(0);
            matching.push((count, domain));
        }
        if matching.is_empty() {
            let top = hits
                .iter()
                .find_map(|h| h.get("domain").and_then(Value::as_str))
                .map(|s| s.trim().to_string())
                .unwrap_or_default();
            if !top.is_empty() {
                log(&format!(
                    "no name-matching search hit; top candidate was '{top}' - pass --trustpilot-domain to target it"
                ));
            }
            return None;
        }
        matching.sort_by(|a, b| b.cmp(a));
        if matching.len() == 1 {
            return Some(matching[0].1.clone());
        }
        let (top_count, top_domain) = &matching[0];
        let (runner_count, runner_domain) = &matching[1];
        if *top_count >= (*runner_count).max(1) * DOMAIN_DOMINANCE_FACTOR {
            return Some(top_domain.clone());
        }
        log(&format!(
            "ambiguous search hits ('{top_domain}' vs '{runner_domain}'); falling back - pass --trustpilot-domain to disambiguate"
        ));
        None
    }

    fn search_domain(topic: &str) -> Option<String> {
        let key = normalize_name(topic);
        if key.is_empty() {
            return None;
        }
        if let Ok(cache) = domain_cache().lock() {
            if let Some(cached) = cache.get(&key) {
                return cached.clone();
            }
        }
        let cmd = vec![
            CLI_BIN.to_string(),
            "search".to_string(),
            topic.trim().to_string(),
            "--limit".to_string(),
            "5".to_string(),
            "--agent".to_string(),
        ];
        let data = run_cli(&cmd, SEARCH_TIMEOUT);
        if data.get("error").is_some() {
            return None;
        }
        let hits = match data.get("hits").and_then(Value::as_array) {
            Some(h) => h.clone(),
            None => return None,
        };
        let domain = select_search_hit(topic, &hits);
        if let Some(ref d) = domain {
            log(&format!("resolved '{topic}' -> '{d}' via search"));
        }
        if let Ok(mut cache) = domain_cache().lock() {
            cache.insert(key, domain.clone());
        }
        domain
    }

    fn is_session_fresh(status: &Value) -> bool {
        if !status.is_object() || status.get("error").is_some() {
            return false;
        }
        let mut containers: Vec<&Value> = vec![status];
        if let Some(session) = status.get("session") {
            if session.is_object() {
                containers.push(session);
            }
        }
        for container in containers {
            for key in ["isFresh", "fresh"] {
                if let Some(v) = container.get(key) {
                    return json_truthy(Some(v));
                }
            }
        }
        false
    }

    pub fn ensure_session_ready(topic: &str, config: Option<&Value>, has_domain: bool) {
        if warmup_fresh() {
            return;
        }
        if !is_available() || !harvest_allowed(config) {
            return;
        }
        if !has_domain && !is_brand_shaped(topic) {
            return;
        }
        // Serialized via the warmup lock.
        let start = match warmup_at().lock() {
            Ok(guard) => {
                if let Some(at) = *guard {
                    if at.elapsed().as_secs_f64() < WARMUP_TTL_SECONDS {
                        return;
                    }
                }
                drop(guard);
                true
            }
            Err(_) => true,
        };
        let _ = start;
        let status = run_cli(
            &[
                CLI_BIN.to_string(),
                "auth".to_string(),
                "status".to_string(),
                "--agent".to_string(),
            ],
            AUTH_STATUS_TIMEOUT,
        );
        if is_session_fresh(&status) {
            log("warm-up: fresh");
        } else {
            let login = run_cli(
                &[
                    CLI_BIN.to_string(),
                    "auth".to_string(),
                    "login".to_string(),
                    "--agent".to_string(),
                ],
                SEARCH_TIMEOUT,
            );
            if login.get("error").is_some() {
                log("warm-up failed: auth login did not complete");
            } else {
                log("warm-up: harvested");
            }
        }
        if let Ok(mut w) = warmup_at().lock() {
            *w = Some(Instant::now());
        }
    }

    fn run_cli(cmd: &[String], timeout: u64) -> Value {
        if !is_available() {
            return json!({"error": format!("{CLI_BIN} not on PATH")});
        }
        let result = match run_with_timeout(cmd, timeout as f64) {
            Ok(r) => r,
            Err(e) => {
                if e.kind == "SubprocTimeout" {
                    log(&format!("Timeout: {}", e.message));
                } else if e.kind == "FileNotFoundError" {
                    log(&format!("Binary missing: {}", e.message));
                } else {
                    log(&format!("Spawn failed: {}", e.message));
                }
                return json!({"error": e.message});
            }
        };
        if result.returncode != 0 {
            let first = result
                .stderr
                .trim()
                .lines()
                .next()
                .map(str::to_string)
                .unwrap_or_else(|| format!("exit {}", result.returncode));
            log(&format!("CLI exit {}: {first}", result.returncode));
            return json!({"error": first});
        }
        let stdout = result.stdout;
        if stdout.trim().is_empty() {
            return json!({});
        }
        match serde_json::from_str::<Value>(&stdout) {
            Ok(v) if v.is_object() => v,
            Ok(_) => json!({}),
            Err(e) => {
                log(&format!("JSON decode failed: {e}"));
                json!({"error": format!("json decode: {e}")})
            }
        }
    }

    pub fn search_trustpilot(
        topic: &str,
        from_date: &str,
        to_date: &str,
        depth: &str,
        config: Option<&Value>,
        explicit_domain: Option<&str>,
        domain_is_hint: bool,
    ) -> Value {
        let _ = (from_date, to_date, depth);
        let explicit = explicit_domain.map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
        let user_domain = explicit.is_some() && !domain_is_hint;
        if !user_domain && !is_brand_shaped(topic) {
            return json!({"results": []});
        }
        if !is_available() {
            return json!({"results": [], "error": format!("{CLI_BIN} not on PATH")});
        }
        if !harvest_allowed(config) {
            log("skipped: browser opt-out set");
            return json!({"results": []});
        }
        ensure_session_ready(topic, config, explicit.is_some());
        let started = Instant::now();
        let mut identifier = match &explicit {
            Some(d) => d.clone(),
            None => {
                let mut id = company_identifier(topic);
                let has_domain = domain_re().map(|r| r.is_match(&topic.to_lowercase())).unwrap_or(false);
                if !has_domain {
                    if let Some(resolved) = search_domain(topic) {
                        id = resolved;
                    }
                }
                id
            }
        };
        log(&format!("info '{identifier}'"));
        let mut data = run_cli(&build_info_args(&identifier), SEARCH_TIMEOUT);
        let failed = data.get("error").is_some() || !json_truthy(Some(&data));
        if failed && explicit.is_some() && domain_is_hint {
            if started.elapsed().as_secs_f64() < SEARCH_TIMEOUT as f64 {
                if let Some(resolved) = search_domain(topic) {
                    if resolved != identifier {
                        log(&format!(
                            "hint '{identifier}' missed; retrying via search as '{resolved}'"
                        ));
                        identifier = resolved;
                        data = run_cli(&build_info_args(&identifier), SEARCH_TIMEOUT);
                    }
                }
            }
        }
        if data.get("error").is_some() || !json_truthy(Some(&data)) {
            return json!({"results": []});
        }
        json!({"results": [data]})
    }

    fn coerce_float(value: Option<&Value>) -> Option<f64> {
        match value? {
            Value::Number(n) => n.as_f64(),
            Value::String(s) => s.trim().parse::<f64>().ok(),
            Value::Bool(_) => None,
            _ => None,
        }
    }

    fn coerce_int(value: Option<&Value>) -> Option<i64> {
        match value? {
            Value::Number(n) => n.as_i64().or_else(|| n.as_f64().map(|f| f as i64)),
            Value::String(s) => s.trim().parse::<i64>().ok(),
            Value::Bool(_) => None,
            _ => None,
        }
    }

    fn first_of<'a>(info: &'a Value, keys: &[&str]) -> Option<&'a Value> {
        for key in keys {
            if let Some(v) = info.get(*key) {
                if json_truthy(Some(v)) {
                    return Some(v);
                }
            }
        }
        None
    }

    pub fn parse_trustpilot_response(response: &Value, query: &str) -> Vec<Value> {
        let raw = match response.get("results").and_then(Value::as_array) {
            Some(r) if !r.is_empty() => r,
            _ => return Vec::new(),
        };
        let info = match raw.first().and_then(Value::as_object) {
            Some(i) => i,
            None => return Vec::new(),
        };
        let info_val = Value::Object(info.clone());
        let resolved_name = first_of(&info_val, &["name", "displayName"])
            .map(|v| value_to_plain_string(v).trim().to_string())
            .unwrap_or_default();
        let ai_summary = first_of(&info_val, &["aiSummary", "summary"])
            .map(|v| value_to_plain_string(v).trim().to_string())
            .unwrap_or_default();
        let trust_score = coerce_float(first_of(&info_val, &["trustScore", "score"]));
        let review_count = coerce_int(first_of(
            &info_val,
            &["reviewCount", "numberOfReviews", "total"],
        ));
        let mut url = first_of(&info_val, &["url"])
            .map(|v| value_to_plain_string(v).trim().to_string())
            .unwrap_or_default();
        let domain = first_of(&info_val, &["domain", "identifyingName"])
            .map(|v| value_to_plain_string(v).trim().to_string())
            .unwrap_or_default();
        if url.is_empty() && !domain.is_empty() {
            url = format!("https://www.trustpilot.com/review/{domain}");
        }
        if resolved_name.is_empty()
            && ai_summary.is_empty()
            && trust_score.is_none()
            && review_count.is_none()
        {
            return Vec::new();
        }
        let name = if resolved_name.is_empty() {
            query.trim().to_string()
        } else {
            resolved_name
        };
        let mut title = if !name.is_empty() {
            format!("{name} on Trustpilot")
        } else {
            "Trustpilot reviews".to_string()
        };
        if let Some(ts) = trust_score {
            if !name.is_empty() {
                title = format!("{name}: TrustScore {ts}");
            }
        }
        let mut engagement = serde_json::Map::new();
        if let Some(rc) = review_count {
            engagement.insert("reviews".to_string(), json!(rc));
        }
        if let Some(ts) = trust_score {
            engagement.insert("trustScore".to_string(), json!(ts));
        }
        let relevance = if !query.is_empty() && !name.is_empty() {
            token_overlap_relevance(query, &name, &[])
        } else {
            0.7
        };
        let why = match (trust_score, review_count) {
            (Some(ts), Some(rc)) => format!("Trustpilot: TrustScore {ts} across {rc} reviews"),
            (Some(ts), None) => format!("Trustpilot: TrustScore {ts}"),
            _ => "Trustpilot brand sentiment".to_string(),
        };
        let id = if !domain.is_empty() {
            domain
        } else if !name.is_empty() {
            name.clone()
        } else {
            "trustpilot".to_string()
        };
        let date = get_date_range(1, None).0;
        vec![json!({
            "id": id,
            "title": title,
            "url": url,
            "summary": ai_summary,
            "name": name,
            "trustScore": trust_score,
            "reviewCount": review_count,
            "date": date,
            "engagement": engagement,
            "relevance": round2(relevance.min(1.0).max(0.4)),
            "why_relevant": why,
        })]
    }
}

// ---------------------------------------------------------------------------
// truthsocial.py
// ---------------------------------------------------------------------------
pub mod truthsocial {
    use super::support::*;
    use regex::Regex;
    use serde_json::{json, Value};

    pub const TRUTHSOCIAL_SEARCH_URL: &str = "https://truthsocial.com/api/v2/search";

    fn depth_count(depth: &str) -> usize {
        match depth {
            "quick" => 15,
            "deep" => 60,
            _ => 30,
        }
    }

    fn log(msg: &str) {
        log_source("TruthSocial", msg);
    }

    pub fn strip_html(html: &str) -> String {
        let with_breaks = Regex::new(r"(?i)<br\s*/?>")
            .map(|r| r.replace_all(html, "\n").to_string())
            .unwrap_or_else(|_| html.to_string());
        let stripped = Regex::new(r"<[^>]+>")
            .map(|r| r.replace_all(&with_breaks, "").to_string())
            .unwrap_or(with_breaks);
        stripped.trim().to_string()
    }

    fn extract_core_subject(topic: &str) -> String {
        extract_core_subject_noise(topic, Some(SOCIAL_NOISE), None, false)
    }

    fn parse_date(status: &Value) -> Option<String> {
        let val = status.get("created_at").and_then(Value::as_str)?;
        if val.chars().count() >= 10 {
            Some(val.chars().take(10).collect())
        } else {
            None
        }
    }

    pub fn search_truthsocial(
        topic: &str,
        from_date: &str,
        to_date: &str,
        depth: &str,
        config: Option<&Value>,
    ) -> Value {
        let _ = (from_date, to_date);
        let token = config
            .and_then(|c| c.get("TRUTHSOCIAL_TOKEN"))
            .and_then(Value::as_str)
            .unwrap_or("");
        if token.is_empty() {
            return json!({"statuses": [], "error": "Truth Social token not configured"});
        }
        let count = depth_count(depth);
        let core_topic = extract_core_subject(topic);
        log(&format!("Searching for '{core_topic}' (depth={depth}, limit={count})"));
        let params = vec![
            ("q".to_string(), core_topic),
            ("type".to_string(), "statuses".to_string()),
            ("limit".to_string(), count.min(40).to_string()),
        ];
        let headers = vec![
            ("Authorization".to_string(), format!("Bearer {token}")),
            ("User-Agent".to_string(), BROWSER_USER_AGENT.to_string()),
            (
                "Accept".to_string(),
                "application/json, text/plain, */*".to_string(),
            ),
            ("Accept-Language".to_string(), "en-US,en;q=0.9".to_string()),
            ("Referer".to_string(), "https://truthsocial.com/".to_string()),
        ];
        match http_get_json(TRUTHSOCIAL_SEARCH_URL, &params, &headers, 30, 0) {
            Ok(response) => {
                let statuses_len = response
                    .get("statuses")
                    .and_then(Value::as_array)
                    .map(|a| a.len())
                    .unwrap_or(0);
                log(&format!("Found {statuses_len} posts"));
                response
            }
            Err(e) => {
                let code = e.status_code.unwrap_or(0);
                let err = match code {
                    401 => {
                        log("Token expired");
                        "Truth Social token expired".to_string()
                    }
                    403 => {
                        log("Access denied (Cloudflare)");
                        "Truth Social access denied (Cloudflare)".to_string()
                    }
                    429 => {
                        log("Rate limited");
                        "Truth Social rate limited".to_string()
                    }
                    _ => {
                        log(&format!("Search failed: {}", e.message));
                        format!("Truth Social search failed: {code}")
                    }
                };
                json!({"statuses": [], "error": err})
            }
        }
    }

    pub fn parse_truthsocial_response(response: &Value) -> Vec<Value> {
        let statuses = response
            .get("statuses")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let mut items = Vec::new();
        for (i, status) in statuses.iter().enumerate() {
            let content_html = val_str(status, "content");
            let text = strip_html(&content_html);
            let empty = serde_json::Map::new();
            let account = status
                .get("account")
                .and_then(Value::as_object)
                .unwrap_or(&empty);
            let handle = map_first_string(account, &["acct", "username"]).unwrap_or_default();
            let display_name =
                map_first_string(account, &["display_name"]).unwrap_or_else(|| handle.clone());
            let url = val_str(status, "url");
            let likes = val_i64(status, "favourites_count");
            let reposts = val_i64(status, "reblogs_count");
            let replies = val_i64(status, "replies_count");
            let date_str = parse_date(status);
            let rank_score = (1.0 - (i as f64) * 0.02).max(0.3);
            let engagement_boost = (((likes + reposts) as f64 + 1.0).ln() / 40.0).min(0.2);
            let relevance = (rank_score * 0.7 + engagement_boost + 0.1).min(1.0);
            let why = if !text.is_empty() {
                format!("Truth Social: @{handle}: {}", truncate_chars(&text, 60))
            } else {
                format!("Truth Social: {handle}")
            };
            items.push(json!({
                "handle": handle,
                "display_name": display_name,
                "text": text,
                "url": url,
                "date": date_str,
                "engagement": {"likes": likes, "reposts": reposts, "replies": replies},
                "relevance": round2(relevance),
                "why_relevant": why,
            }));
        }
        items
    }
}

// ---------------------------------------------------------------------------
// ui.py
// ---------------------------------------------------------------------------
pub mod ui {
    use super::support::{json_truthy, val_str};
    use serde_json::Value;
    use std::io::{IsTerminal, Write};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use std::thread;
    use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

    pub struct Colors;

    impl Colors {
        pub const PURPLE: &'static str = "\x1b[95m";
        pub const BLUE: &'static str = "\x1b[94m";
        pub const CYAN: &'static str = "\x1b[96m";
        pub const GREEN: &'static str = "\x1b[92m";
        pub const YELLOW: &'static str = "\x1b[93m";
        pub const RED: &'static str = "\x1b[91m";
        pub const BOLD: &'static str = "\x1b[1m";
        pub const DIM: &'static str = "\x1b[2m";
        pub const RESET: &'static str = "\x1b[0m";
    }

    pub const MINI_BANNER: &str = "\x1b[95m\x1b[1m/last30days\x1b[0m \x1b[2m· researching...\x1b[0m";

    pub const REDDIT_MESSAGES: &[&str] = &[
        "Diving into Reddit threads...",
        "Scanning subreddits for gold...",
        "Reading what Redditors are saying...",
        "Exploring the front page of the internet...",
        "Finding the good discussions...",
        "Upvoting mentally...",
        "Scrolling through comments...",
    ];
    pub const X_MESSAGES: &[&str] = &[
        "Checking what X is buzzing about...",
        "Reading the timeline...",
        "Finding the hot takes...",
        "Scanning tweets and threads...",
        "Discovering trending insights...",
        "Following the conversation...",
        "Reading between the posts...",
    ];
    pub const ENRICHING_MESSAGES: &[&str] = &[
        "Getting the juicy details...",
        "Fetching engagement metrics...",
        "Reading top comments...",
        "Extracting insights...",
        "Analyzing discussions...",
    ];
    pub const YOUTUBE_MESSAGES: &[&str] = &[
        "Searching YouTube for videos...",
        "Finding relevant video content...",
        "Scanning YouTube channels...",
        "Discovering video discussions...",
        "Fetching transcripts...",
    ];
    pub const TIKTOK_MESSAGES: &[&str] = &[
        "Searching TikTok for trending videos...",
        "Finding what's viral on TikTok...",
        "Scanning TikTok for relevant content...",
    ];
    pub const INSTAGRAM_MESSAGES: &[&str] = &[
        "Searching Instagram Reels...",
        "Finding what's trending on Instagram...",
        "Scanning Instagram for relevant reels...",
    ];
    pub const HN_MESSAGES: &[&str] = &[
        "Searching Hacker News...",
        "Scanning HN front page stories...",
        "Finding technical discussions...",
        "Discovering developer conversations...",
    ];
    pub const POLYMARKET_MESSAGES: &[&str] = &[
        "Checking prediction markets...",
        "Finding what people are betting on...",
        "Scanning Polymarket for odds...",
        "Discovering prediction markets...",
    ];
    pub const PROCESSING_MESSAGES: &[&str] = &[
        "Crunching the data...",
        "Scoring and ranking...",
        "Finding patterns...",
        "Removing duplicates...",
        "Organizing findings...",
    ];
    pub const WEB_ONLY_MESSAGES: &[&str] = &[
        "Searching the web...",
        "Finding blogs and docs...",
        "Crawling news sites...",
        "Discovering tutorials...",
    ];

    pub const SOURCE_COMPLETION_ORDER: &[&str] = &[
        "reddit", "x", "youtube", "tiktok", "instagram", "hackernews", "bluesky",
        "truthsocial", "polymarket", "grounding", "xiaohongshu", "digg", "arxiv",
        "techmeme", "trustpilot", "amazon", "meta_ads",
    ];

    pub const BIRD_AUTH_HELP_PLAIN: &str = "\nBird authentication failed.\n\nTo fix this:\n1. Add AUTH_TOKEN and CT0 to ~/.config/last30days/.env, or to trusted .claude/last30days.env with LAST30DAYS_TRUST_PROJECT_CONFIG=1\n2. Or set XAI_API_KEY for the xAI fallback backend\n";

    pub const SPINNER_FRAMES: &[&str] = &["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
    pub const DOTS_FRAMES: &[&str] = &["   ", ".  ", ".. ", "..."];

    pub fn is_tty() -> bool {
        std::io::stderr().is_terminal()
    }

    fn pick<'a>(messages: &'a [&'a str]) -> &'a str {
        if messages.is_empty() {
            return "";
        }
        let idx = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.subsec_nanos() as usize)
            .unwrap_or(0)
            % messages.len();
        messages[idx]
    }

    pub fn skill_version() -> String {
        option_env!("CARGO_PKG_VERSION").unwrap_or("3.0").to_string()
    }

    pub fn source_completion_meta(source: &str) -> (String, &'static str, &'static str, &'static str) {
        match source {
            "reddit" => ("Reddit".to_string(), "thread", "threads", Colors::YELLOW),
            "x" => ("X".to_string(), "post", "posts", Colors::CYAN),
            "youtube" => ("YouTube".to_string(), "video", "videos", Colors::RED),
            "tiktok" => ("TikTok".to_string(), "video", "videos", Colors::PURPLE),
            "instagram" => ("Instagram".to_string(), "reel", "reels", Colors::PURPLE),
            "hackernews" => ("HN".to_string(), "story", "stories", Colors::YELLOW),
            "bluesky" => ("Bluesky".to_string(), "post", "posts", Colors::BLUE),
            "truthsocial" => ("Truth Social".to_string(), "post", "posts", Colors::CYAN),
            "polymarket" => ("Polymarket".to_string(), "market", "markets", Colors::GREEN),
            "grounding" => ("Web".to_string(), "result", "results", Colors::GREEN),
            "xiaohongshu" => ("Xiaohongshu".to_string(), "post", "posts", Colors::RED),
            "digg" => ("Digg".to_string(), "cluster", "clusters", Colors::YELLOW),
            "arxiv" => ("arXiv".to_string(), "paper", "papers", Colors::RED),
            "techmeme" => ("Techmeme".to_string(), "headline", "headlines", Colors::CYAN),
            "trustpilot" => ("Trustpilot".to_string(), "review", "reviews", Colors::GREEN),
            "amazon" => ("Amazon".to_string(), "product", "products", Colors::YELLOW),
            "meta_ads" => ("Meta Ads".to_string(), "creative", "creatives", Colors::BLUE),
            other => (
                other.replace('_', " ").split_whitespace()
                    .map(|w| {
                        let mut chars = w.chars();
                        match chars.next() {
                            Some(c) => format!("{}{}", c.to_uppercase(), chars.as_str()),
                            None => String::new(),
                        }
                    })
                    .collect::<Vec<_>>()
                    .join(" "),
                "result",
                "results",
                Colors::RESET,
            ),
        }
    }

    pub fn completion_sources<'a>(
        source_counts: &'a serde_json::Map<String, Value>,
        display_sources: Option<&[String]>,
    ) -> Vec<String> {
        let mut requested: Vec<String> = Vec::new();
        if let Some(ds) = display_sources {
            for s in ds {
                if !requested.contains(s) {
                    requested.push(s.clone());
                }
            }
        }
        if requested.is_empty() {
            for (source, count) in source_counts {
                if count.as_i64().unwrap_or(0) != 0 {
                    requested.push(source.clone());
                }
            }
        }
        if requested.is_empty() && !source_counts.is_empty() {
            requested = source_counts.keys().cloned().collect();
        }
        let mut candidate = requested.clone();
        for source in source_counts.keys() {
            if !candidate.contains(source) {
                candidate.push(source.clone());
            }
        }
        let mut ordered: Vec<String> = SOURCE_COMPLETION_ORDER
            .iter()
            .filter(|s| candidate.iter().any(|c| c == *s))
            .map(|s| (*s).to_string())
            .collect();
        for source in requested.iter().chain(source_counts.keys()) {
            if candidate.contains(source) && !ordered.contains(source) {
                ordered.push(source.clone());
            }
        }
        ordered
    }

    pub fn format_completion_part(source: &str, count: i64, tty: bool) -> String {
        let (label, singular, plural, color) = source_completion_meta(source);
        let unit = if count == 1 { singular } else { plural };
        if tty {
            format!("{color}{label}:{}\x1b[0m {count} {unit}", Colors::RESET)
        } else {
            format!("{label}: {count} {unit}")
        }
    }

    pub fn build_nux_message(diag: Option<&Value>) -> String {
        let available: Vec<String> = diag
            .and_then(|d| d.get("available_sources"))
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        let status_line = if diag.is_some() {
            let mark = |name: &str| if available.iter().any(|s| s == name) { "✓" } else { "✗" };
            format!(
                "Reddit {}, X {}, YouTube {}, Web {}",
                mark("reddit"), mark("x"), mark("youtube"), mark("grounding")
            )
        } else {
            "YouTube ✓, Web ✓, Reddit ✗, X ✗".to_string()
        };
        format!(
            "\nI just researched that for you. Here's what I've got right now:\n\n{status_line}\n\nMore sources means better research, but it works fine as-is. You can unlock more for free - log into x.com in your browser for X, and run `brew install yt-dlp` for YouTube transcripts. That gives you Reddit (with comments), X, YouTube, HN, and Polymarket - all free.\n\nSome examples of what you can do:\n- \"last30 what are people saying about Figma\"\n- \"last30 watch my biggest competitor every week\"\n- \"last30 watch AI video tools monthly\"\n- \"last30 what have you found about AI video?\"\n\nJust start with \"last30\" and talk to me like normal.\n"
        )
    }

    pub fn promo_single_key(key: &str) -> Option<&'static str> {
        match key {
            "reddit" => Some("\n💡 Unlock TikTok and Instagram with SCRAPECREATORS_API_KEY - 10,000 free calls, no CC - scrapecreators.com\n"),
            "x" => Some("\n💡 Unlock X: log into x.com in your browser, then re-run. Firefox works on all platforms. Safari works on macOS (detected automatically). Chrome, Brave, Edge, Arc, Vivaldi, Opera, or Chromium on macOS require FROM_BROWSER=auto in .env (Keychain dialog). On Windows only Firefox is supported. Or add AUTH_TOKEN/CT0 or XAI_API_KEY.\n"),
            "web" => Some("\n💡 You can unlock native grounded web search with BRAVE_API_KEY or SERPER_API_KEY.\n"),
            _ => None,
        }
    }

    pub struct Spinner {
        pub message: String,
        pub color: String,
        pub running: bool,
        pub frame_idx: usize,
        pub shown_static: bool,
        pub quiet: bool,
        stop: Arc<AtomicBool>,
        handle: Option<thread::JoinHandle<()>>,
    }

    impl Spinner {
        pub fn new(message: &str, color: &str, quiet: bool) -> Self {
            Self {
                message: message.to_string(),
                color: color.to_string(),
                running: false,
                frame_idx: 0,
                shown_static: false,
                quiet,
                stop: Arc::new(AtomicBool::new(false)),
                handle: None,
            }
        }

        pub fn start(&mut self) {
            self.running = true;
            self.stop.store(false, Ordering::SeqCst);
            if is_tty() {
                let message = self.message.clone();
                let color = self.color.clone();
                let stop = self.stop.clone();
                let handle = thread::spawn(move || {
                    let mut idx = 0usize;
                    while !stop.load(Ordering::SeqCst) {
                        let frame = SPINNER_FRAMES.get(idx % SPINNER_FRAMES.len()).copied().unwrap_or("");
                        let mut err = std::io::stderr();
                        let _ = write!(err, "\r{color}{frame}\x1b[0m {message}  ");
                        let _ = err.flush();
                        idx += 1;
                        thread::sleep(Duration::from_millis(80));
                    }
                });
                self.handle = Some(handle);
            } else if !self.shown_static && !self.quiet {
                let mut err = std::io::stderr();
                let _ = writeln!(err, "⏳ {}", self.message);
                let _ = err.flush();
                self.shown_static = true;
            }
        }

        pub fn update(&mut self, message: &str) {
            self.message = message.to_string();
            if !is_tty() && !self.shown_static {
                let mut err = std::io::stderr();
                let _ = writeln!(err, "⏳ {message}");
                let _ = err.flush();
            }
        }

        pub fn stop(&mut self, final_message: &str) {
            self.running = false;
            self.stop.store(true, Ordering::SeqCst);
            if let Some(handle) = self.handle.take() {
                let _ = handle.join();
            }
            if is_tty() {
                let mut err = std::io::stderr();
                let _ = write!(err, "\r{}\r", " ".repeat(80));
            }
            if !final_message.is_empty() {
                let mut err = std::io::stderr();
                let _ = writeln!(err, "✓ {final_message}");
            }
            let mut err = std::io::stderr();
            let _ = err.flush();
        }
    }

    pub struct ProgressDisplay {
        pub topic: String,
        pub spinner: Option<Spinner>,
        pub start_time: Instant,
    }

    impl ProgressDisplay {
        pub fn new(topic: &str, show_banner: bool) -> Self {
            let mut display = Self {
                topic: topic.to_string(),
                spinner: None,
                start_time: Instant::now(),
            };
            if show_banner {
                display.show_banner();
            }
            display
        }

        fn show_banner(&self) {
            let mut err = std::io::stderr();
            if is_tty() {
                let _ = writeln!(err, "{MINI_BANNER}");
                let _ = writeln!(
                    err,
                    "{}Topic: {}{}{}{}",
                    Colors::DIM, Colors::RESET, Colors::BOLD, self.topic, Colors::RESET
                );
                let _ = writeln!(err);
            } else {
                let _ = writeln!(err, "/last30days · researching: {}", self.topic);
            }
            let _ = err.flush();
        }

        pub fn start_spinner(&mut self, label: &str, msg: &str, color: &str, quiet: bool) {
            self.spinner = Some(Spinner::new(
                &format!("{}{label}{} {msg}", color, Colors::RESET),
                color,
                quiet,
            ));
            if let Some(spinner) = self.spinner.as_mut() {
                spinner.start();
            }
        }

        pub fn stop_spinner(&mut self, final_message: &str) {
            if let Some(mut spinner) = self.spinner.take() {
                spinner.stop(final_message);
            }
        }

        pub fn start_reddit(&mut self) {
            let msg = pick(REDDIT_MESSAGES);
            self.start_spinner("Reddit", msg, Colors::YELLOW, false);
        }
        pub fn end_reddit(&mut self, count: i64) {
            self.stop_spinner(&format!("{}Reddit{} Found {count} threads", Colors::YELLOW, Colors::RESET));
        }
        pub fn start_reddit_enrich(&mut self, current: i64, total: i64) {
            self.stop_spinner("");
            let msg = pick(ENRICHING_MESSAGES);
            self.start_spinner(
                "Reddit",
                &format!("[{current}/{total}] {msg}"),
                Colors::YELLOW,
                false,
            );
        }
        pub fn update_reddit_enrich(&mut self, current: i64, total: i64) {
            let msg = pick(ENRICHING_MESSAGES);
            if let Some(spinner) = self.spinner.as_mut() {
                spinner.update(&format!(
                    "{}Reddit{} [{current}/{total}] {msg}",
                    Colors::YELLOW,
                    Colors::RESET
                ));
            }
        }
        pub fn end_reddit_enrich(&mut self) {
            self.stop_spinner(&format!(
                "{}Reddit{} Enriched with engagement data",
                Colors::YELLOW,
                Colors::RESET
            ));
        }
        pub fn start_x(&mut self) {
            let msg = pick(X_MESSAGES);
            self.start_spinner("X", msg, Colors::CYAN, false);
        }
        pub fn end_x(&mut self, count: i64) {
            self.stop_spinner(&format!("{}X{} Found {count} posts", Colors::CYAN, Colors::RESET));
        }
        pub fn start_youtube(&mut self) {
            let msg = pick(YOUTUBE_MESSAGES);
            self.start_spinner("YouTube", msg, Colors::RED, false);
        }
        pub fn end_youtube(&mut self, count: i64) {
            self.stop_spinner(&format!("{}YouTube{} Found {count} videos", Colors::RED, Colors::RESET));
        }
        pub fn start_tiktok(&mut self) {
            let msg = pick(TIKTOK_MESSAGES);
            self.start_spinner("TikTok", msg, Colors::PURPLE, false);
        }
        pub fn end_tiktok(&mut self, count: i64) {
            self.stop_spinner(&format!("{}TikTok{} Found {count} videos", Colors::PURPLE, Colors::RESET));
        }
        pub fn start_instagram(&mut self) {
            let msg = pick(INSTAGRAM_MESSAGES);
            self.start_spinner("Instagram", msg, Colors::PURPLE, false);
        }
        pub fn end_instagram(&mut self, count: i64) {
            self.stop_spinner(&format!("{}Instagram{} Found {count} reels", Colors::PURPLE, Colors::RESET));
        }
        pub fn start_hackernews(&mut self) {
            let msg = pick(HN_MESSAGES);
            self.start_spinner("HN", msg, Colors::YELLOW, true);
        }
        pub fn end_hackernews(&mut self, count: i64) {
            self.stop_spinner(&format!("{}HN{} Found {count} stories", Colors::YELLOW, Colors::RESET));
        }
        pub fn start_polymarket(&mut self) {
            let msg = pick(POLYMARKET_MESSAGES);
            self.start_spinner("Polymarket", msg, Colors::GREEN, true);
        }
        pub fn end_polymarket(&mut self, count: i64) {
            self.stop_spinner(&format!("{}Polymarket{} Found {count} markets", Colors::GREEN, Colors::RESET));
        }
        pub fn start_processing(&mut self) {
            let msg = pick(PROCESSING_MESSAGES);
            self.start_spinner("Processing", msg, Colors::PURPLE, false);
        }
        pub fn end_processing(&mut self) {
            self.stop_spinner("");
        }
        pub fn start_web_only(&mut self) {
            let msg = pick(WEB_ONLY_MESSAGES);
            self.start_spinner("Web", msg, Colors::GREEN, false);
        }
        pub fn end_web_only(&mut self) {
            self.stop_spinner(&format!("{}Web{} assistant will search the web", Colors::GREEN, Colors::RESET));
        }

        pub fn show_complete(
            &self,
            reddit_count: i64,
            x_count: i64,
            youtube_count: i64,
            hn_count: i64,
            pm_count: i64,
            tiktok_count: i64,
            ig_count: i64,
            source_counts: Option<&serde_json::Map<String, Value>>,
            display_sources: Option<&[String]>,
        ) {
            let mut counts = serde_json::Map::new();
            if let Some(sc) = source_counts {
                counts = sc.clone();
            } else {
                counts.insert("reddit".to_string(), serde_json::json!(reddit_count));
                counts.insert("x".to_string(), serde_json::json!(x_count));
                counts.insert("youtube".to_string(), serde_json::json!(youtube_count));
                counts.insert("tiktok".to_string(), serde_json::json!(tiktok_count));
                counts.insert("instagram".to_string(), serde_json::json!(ig_count));
                counts.insert("hackernews".to_string(), serde_json::json!(hn_count));
                counts.insert("polymarket".to_string(), serde_json::json!(pm_count));
            }
            let inferred_display: Option<Vec<String>> = if source_counts.is_some() || display_sources.is_some() {
                None
            } else {
                let mut ds: Vec<String> = counts
                    .iter()
                    .filter(|(_, v)| v.as_i64().unwrap_or(0) != 0)
                    .map(|(k, _)| k.clone())
                    .collect();
                if ds.is_empty() {
                    ds = vec!["reddit".to_string(), "x".to_string()];
                }
                Some(ds)
            };
            let display_ref = display_sources.or(inferred_display.as_deref());
            let ordered = completion_sources(&counts, display_ref);
            let tty = is_tty();
            let parts: Vec<String> = ordered
                .iter()
                .map(|s| {
                    let c = counts.get(s).and_then(Value::as_i64).unwrap_or(0);
                    format_completion_part(s, c, tty)
                })
                .collect();
            let elapsed = self.start_time.elapsed().as_secs_f64();
            let mut err = std::io::stderr();
            if tty {
                let _ = writeln!(
                    err,
                    "\n{}✓ Research complete{} {} ({elapsed:.1}s){}",
                    Colors::GREEN, Colors::RESET, Colors::BOLD, Colors::RESET
                );
                let _ = writeln!(err, "  {}", parts.join("  "));
                let _ = writeln!(err);
            } else {
                let _ = writeln!(err, "✓ Research complete ({elapsed:.1}s) - {}", parts.join(", "));
            }
            let _ = err.flush();
        }

        pub fn show_cached(&self, age_hours: Option<f64>) {
            let age_str = age_hours.map(|h| format!(" ({h:.1}h old)")).unwrap_or_default();
            let mut err = std::io::stderr();
            let _ = writeln!(
                err,
                "{}⚡{} {}{}Using cached results{age_str} - use --refresh for fresh data{}\n",
                Colors::GREEN, Colors::RESET, Colors::DIM, "", Colors::RESET
            );
            let _ = err.flush();
        }

        pub fn show_error(&self, message: &str) {
            let mut err = std::io::stderr();
            let _ = writeln!(err, "{}✗ Error:{} {message}", Colors::RED, Colors::RESET);
            let _ = err.flush();
        }

        pub fn show_web_only_complete(&self) {
            let elapsed = self.start_time.elapsed().as_secs_f64();
            let mut err = std::io::stderr();
            if is_tty() {
                let _ = writeln!(
                    err,
                    "\n{}✓ Ready for web search{} {} ({elapsed:.1}s){}",
                    Colors::GREEN, Colors::RESET, Colors::BOLD, Colors::RESET
                );
                let _ = writeln!(
                    err,
                    "  {}Web:{} assistant will search blogs, docs & news",
                    Colors::GREEN, Colors::RESET
                );
                let _ = writeln!(err);
            } else {
                let _ = writeln!(err, "✓ Ready for web search ({elapsed:.1}s)");
            }
            let _ = err.flush();
        }

        pub fn show_promo(&self, missing: &str, diag: Option<&Value>) {
            let mut err = std::io::stderr();
            if missing == "both" || missing == "all" {
                let _ = write!(err, "{}", build_nux_message(diag));
            } else if let Some(text) = promo_single_key(missing) {
                let _ = write!(err, "{text}");
            }
            let _ = err.flush();
        }

        pub fn show_bird_auth_help(&self) {
            let mut err = std::io::stderr();
            if is_tty() {
                let _ = write!(
                    err,
                    "\n{}Bird authentication failed.{}\n\nTo fix this:\n1. Add AUTH_TOKEN and CT0 to ~/.config/last30days/.env, or to trusted .claude/last30days.env with LAST30DAYS_TRUST_PROJECT_CONFIG=1\n2. Or set XAI_API_KEY for the xAI fallback backend\n",
                    Colors::YELLOW, Colors::RESET
                );
            } else {
                let _ = write!(err, "{BIRD_AUTH_HELP_PLAIN}");
            }
            let _ = err.flush();
        }
    }

    pub fn show_diagnostic_banner(diag: &Value) {
        let available: Vec<String> = diag
            .get("available_sources")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect())
            .unwrap_or_default();
        let has = |name: &str| available.iter().any(|s| s == name);
        let has_reddit = has("reddit");
        let has_x = has("x");
        let has_youtube = has("youtube");
        let has_web = has("grounding");
        if has_reddit && has_x && has_youtube && has_web {
            return;
        }
        let has_scrapecreators = json_truthy(diag.get("has_scrapecreators"));
        let has_xiaohongshu = has("xiaohongshu");
        let x_backend = val_str(diag, "x_backend");
        let native_web_backend = val_str(diag, "native_web_backend");
        let tty = is_tty();
        let mut lines: Vec<String> = Vec::new();
        let header = format!("/last30days v{} - Source Status", skill_version());
        if tty {
            let dim = Colors::DIM;
            let reset = Colors::RESET;
            let bold = Colors::BOLD;
            let g = Colors::GREEN;
            let r = Colors::RED;
            let y = Colors::YELLOW;
            lines.push(format!("{dim}┌─────────────────────────────────────────────────────┐{reset}"));
            let pad = if header.chars().count() < 52 { 52 - header.chars().count() } else { 0 };
            lines.push(format!("{dim}│{reset} {bold}{header}{reset}{}{dim}│{reset}", " ".repeat(pad)));
            lines.push(format!("{dim}│{reset}                                                     {dim}│{reset}"));
            if has_reddit && has_scrapecreators {
                lines.push(format!("{dim}│{reset}  {g}✅ Reddit{reset}    — full threads with comments          {dim}│{reset}"));
            } else if has_reddit {
                lines.push(format!("{dim}│{reset}  {g}✅ Reddit{reset}    — public threads (titles + scores)   {dim}│{reset}"));
            } else {
                lines.push(format!("{dim}│{reset}  {r}❌ Reddit{reset}    — unavailable                         {dim}│{reset}"));
            }
            if has_x {
                let username = val_str(diag, "bird_username");
                let label = if x_backend == "bird" && !username.is_empty() {
                    format!("Bird ({username})")
                } else if x_backend.is_empty() {
                    "XAI".to_string()
                } else {
                    x_backend.to_uppercase()
                };
                lines.push(format!("{dim}│{reset}  {g}✅ X/Twitter{reset} — {label}                          {dim}│{reset}"));
            } else {
                lines.push(format!("{dim}│{reset}  {r}❌ X/Twitter{reset} — No X auth or fallback key        {dim}│{reset}"));
                if json_truthy(diag.get("bird_installed")) {
                    lines.push(format!("{dim}│{reset}     └─ Add AUTH_TOKEN/CT0 or XAI_API_KEY      {dim}│{reset}"));
                } else {
                    lines.push(format!("{dim}│{reset}     └─ Needs Node.js 22+ (Bird is bundled)           {dim}│{reset}"));
                }
            }
            if has_youtube {
                lines.push(format!("{dim}│{reset}  {g}✅ YouTube{reset}   — yt-dlp found                      {dim}│{reset}"));
            } else {
                lines.push(format!("{dim}│{reset}  {r}❌ YouTube{reset}   — yt-dlp not installed                {dim}│{reset}"));
                lines.push(format!("{dim}│{reset}     └─ Fix: brew install yt-dlp (free)                {dim}│{reset}"));
            }
            if has_xiaohongshu {
                lines.push(format!("{dim}│{reset}  {g}✅ Xiaohongshu{reset} — API connected + logged in         {dim}│{reset}"));
            }
            if has_web {
                let backend = if native_web_backend.is_empty() { "native" } else { native_web_backend.as_str() };
                lines.push(format!("{dim}│{reset}  {g}✅ Web{reset}       — {backend} API                       {dim}│{reset}"));
            } else {
                lines.push(format!("{dim}│{reset}  {y}⚡ Web{reset}       — Add BRAVE_API_KEY or SERPER_API_KEY {dim}│{reset}"));
            }
            lines.push(format!("{dim}│{reset}                                                     {dim}│{reset}"));
            lines.push(format!("{dim}│{reset}  Config: {bold}~/.config/last30days/.env{reset}                  {dim}│{reset}"));
            lines.push(format!("{dim}└─────────────────────────────────────────────────────┘{reset}"));
        } else {
            lines.push("┌─────────────────────────────────────────────────────┐".to_string());
            let pad = if header.chars().count() < 52 { 52 - header.chars().count() } else { 0 };
            lines.push(format!("│ {header}{}│", " ".repeat(pad)));
            lines.push("│                                                     │".to_string());
            if has_reddit && has_scrapecreators {
                lines.push("│  ✅ Reddit    — full threads with comments          │".to_string());
            } else if has_reddit {
                lines.push("│  ✅ Reddit    — public threads (titles + scores)   │".to_string());
            } else {
                lines.push("│  ❌ Reddit    — unavailable                         │".to_string());
            }
            if has_x {
                lines.push("│  ✅ X/Twitter — available                            │".to_string());
            } else {
                lines.push("│  ❌ X/Twitter — No X auth or fallback key          │".to_string());
                if json_truthy(diag.get("bird_installed")) {
                    lines.push("│     └─ Add AUTH_TOKEN/CT0 or XAI_API_KEY           │".to_string());
                } else {
                    lines.push("│     └─ Needs Node.js 22+ (Bird is bundled)           │".to_string());
                }
            }
            if has_youtube {
                lines.push("│  ✅ YouTube   — yt-dlp found                        │".to_string());
            } else {
                lines.push("│  ❌ YouTube   — yt-dlp not installed                │".to_string());
                lines.push("│     └─ Fix: brew install yt-dlp (free)                │".to_string());
            }
            if has_xiaohongshu {
                lines.push("│  ✅ Xiaohongshu — API connected + logged in         │".to_string());
            }
            if has_web {
                let backend = if native_web_backend.is_empty() { "native" } else { native_web_backend.as_str() };
                let pad = 13usize.saturating_sub(backend.chars().count());
                lines.push(format!("│  ✅ Web       — {backend} API available{}│", " ".repeat(pad)));
            } else {
                lines.push("│  ⚡ Web       — Add BRAVE_API_KEY or SERPER_API_KEY │".to_string());
            }
            lines.push("│                                                     │".to_string());
            lines.push("│  Config: ~/.config/last30days/.env                  │".to_string());
            lines.push("└─────────────────────────────────────────────────────┘".to_string());
        }
        let mut err = std::io::stderr();
        let _ = writeln!(err, "{}\n", lines.join("\n"));
        let _ = err.flush();
    }

    pub fn print_phase(phase: &str, message: &str) {
        let color = match phase {
            "reddit" => Colors::YELLOW,
            "x" => Colors::CYAN,
            "process" => Colors::PURPLE,
            "done" => Colors::GREEN,
            "error" => Colors::RED,
            _ => Colors::RESET,
        };
        let mut err = std::io::stderr();
        let _ = writeln!(err, "{color}▸{}\x1b[0m {message}", Colors::RESET);
        let _ = err.flush();
    }
}

// ---------------------------------------------------------------------------
// web_fetch_keyless.py
// ---------------------------------------------------------------------------
pub mod web_fetch_keyless {
    use super::support::*;

    pub const JINA_READER_PREFIX: &str = "https://r.jina.ai/";
    pub const DEFAULT_FETCH_TIMEOUT: u64 = 30;

    #[derive(Debug, Clone, Default)]
    pub struct KeylessFetchResult {
        pub url: String,
        pub ok: bool,
        pub markdown: String,
        pub reason: String,
        pub cached_snapshot: bool,
    }

    pub fn looks_like_http_url(url: &str) -> bool {
        let lower = url.to_lowercase();
        let rest = if let Some(r) = lower.strip_prefix("https://") {
            r
        } else if let Some(r) = lower.strip_prefix("http://") {
            r
        } else {
            return false;
        };
        let netloc = rest.split(|c| c == '/' || c == '?' || c == '#').next().unwrap_or("");
        !netloc.is_empty()
    }

    pub fn detect_cached_snapshot(markdown: &str) -> bool {
        let head = truncate_chars(markdown, 600).to_lowercase();
        head.contains("cached") && head.contains("snapshot")
    }

    pub fn fetch_markdown(url: &str, timeout: u64, retries: u32) -> KeylessFetchResult {
        if url.is_empty() || !looks_like_http_url(url) {
            return KeylessFetchResult {
                url: url.to_string(),
                ok: false,
                reason: "invalid-url".to_string(),
                ..Default::default()
            };
        }
        let reader_url = format!("{JINA_READER_PREFIX}{url}");
        let text = match http_get_text(&reader_url, timeout, retries, "text/plain") {
            Some(t) => t,
            None => {
                return KeylessFetchResult {
                    url: url.to_string(),
                    ok: false,
                    reason: "fetch-failed".to_string(),
                    ..Default::default()
                };
            }
        };
        if text.trim().is_empty() {
            return KeylessFetchResult {
                url: url.to_string(),
                ok: false,
                reason: "empty-body".to_string(),
                ..Default::default()
            };
        }
        let cached = detect_cached_snapshot(&text);
        KeylessFetchResult {
            url: url.to_string(),
            ok: true,
            markdown: text,
            reason: String::new(),
            cached_snapshot: cached,
        }
    }
}

// ---------------------------------------------------------------------------
// web_search_keyless.py
// ---------------------------------------------------------------------------
pub mod web_search_keyless {
    use super::support::*;
    use regex::Regex;
    use serde_json::{json, Value};

    pub const KEYLESS_BACKEND: &str = "keyless";
    const DDG_HTML_URL: &str = "https://html.duckduckgo.com/html/";
    const KEYLESS_RELEVANCE: f64 = 0.6;
    const STARTPAGE_HTML_URL: &str = "https://www.startpage.com/sp/search";

    pub fn domain(url: &str) -> String {
        parse_hostname(url)
    }

    pub fn strip_html(fragment: &str) -> String {
        let without_blocks = Regex::new(r"(?is)<(style|script)\b[^>]*>.*?</(?:style|script)>")
            .map(|r| r.replace_all(fragment, "").to_string())
            .unwrap_or_else(|_| fragment.to_string());
        let tags = Regex::new(r"<[^>]+>")
            .map(|r| r.replace_all(&without_blocks, "").to_string())
            .unwrap_or(without_blocks);
        html_unescape(&tags).trim().to_string()
    }

    pub fn unwrap_ddg_redirect(href: &str) -> String {
        if !href.contains("uddg=") {
            if href.starts_with("http") {
                return href.to_string();
            }
            if href.starts_with("//") {
                return format!("https:{href}");
            }
            return href.to_string();
        }
        let full = if href.starts_with("http") {
            href.to_string()
        } else {
            format!("https:{href}")
        };
        let query = full.split('?').nth(1).unwrap_or("");
        for part in query.split('&') {
            if let Some(rest) = part.strip_prefix("uddg=") {
                let decoded = url_decode(rest);
                if !decoded.is_empty() {
                    return decoded;
                }
            }
        }
        href.to_string()
    }

    pub fn to_item(index: usize, title: &str, url: &str, snippet: &str) -> Value {
        json!({
            "id": format!("WK{}", index + 1),
            "title": title,
            "url": url,
            "source_domain": domain(url),
            "snippet": truncate_chars(snippet, 500),
            "date": Value::Null,
            "relevance": KEYLESS_RELEVANCE,
            "why_relevant": "Keyless web search"
        })
    }

    fn search_ddg(query: &str, count: usize) -> Vec<Value> {
        let url = format!("{DDG_HTML_URL}?q={}", url_encode(query));
        let text = match http_get_text(&url, 15, 2, "text/html") {
            Some(t) if !t.is_empty() => t,
            _ => return Vec::new(),
        };
        let mut items: Vec<Value> = Vec::new();
        let result_re = match Regex::new(r#"(?is)class="result__a"[^>]*href="(?P<href>[^"]+)"[^>]*>(?P<title>.*?)</a>"#) {
            Ok(r) => r,
            Err(_) => return items,
        };
        let snippet_re = Regex::new(r#"(?is)class="result__snippet"[^>]*>(?P<snippet>.*?)</a>"#).ok();
        let matches: Vec<regex::Captures<'_>> = result_re.captures_iter(&text).collect();
        for (idx, caps) in matches.iter().enumerate() {
            if items.len() >= count {
                break;
            }
            let href = caps.name("href").map(|m| m.as_str()).unwrap_or("");
            let title_raw = caps.name("title").map(|m| m.as_str()).unwrap_or("");
            let target = unwrap_ddg_redirect(href);
            if !target.starts_with("http") {
                continue;
            }
            let m0 = match caps.get(0) {
                Some(m) => m,
                None => continue,
            };
            let next_start = matches
                .get(idx + 1)
                .and_then(|c| c.get(0))
                .map(|m| m.start())
                .unwrap_or(text.len());
            let window = if m0.end() <= next_start && next_start <= text.len() {
                &text[m0.end()..next_start]
            } else {
                ""
            };
            let snippet = snippet_re
                .as_ref()
                .and_then(|r| r.captures(window))
                .and_then(|c| c.name("snippet"))
                .map(|m| strip_html(m.as_str()))
                .unwrap_or_default();
            let title = strip_html(title_raw);
            items.push(to_item(items.len(), &title, &target, &snippet));
        }
        items
    }

    fn search_startpage(query: &str, count: usize) -> Vec<Value> {
        let url = format!("{STARTPAGE_HTML_URL}?query={}", url_encode(query));
        let text = match http_get_text(&url, 15, 2, "text/html") {
            Some(t) if !t.is_empty() => t,
            _ => return Vec::new(),
        };
        let mut items: Vec<Value> = Vec::new();
        let result_re = match Regex::new(
            r#"(?is)<a\b[^>]*class="[^"]*result-title[^"]*"[^>]*href="(?P<href>https?://[^"]+)"[^>]*>(?P<inner>.*?)</a>"#,
        ) {
            Ok(r) => r,
            Err(_) => return items,
        };
        let h2_re = Regex::new(r#"(?is)<h2\b[^>]*>(?P<title>.*?)</h2>"#).ok();
        let desc_re = Regex::new(r#"(?is)<p\b[^>]*class="[^"]*description[^"]*"[^>]*>(?P<snippet>.*?)</p>"#).ok();
        let result_matches: Vec<regex::Captures<'_>> = result_re.captures_iter(&text).collect();
        let desc_matches: Vec<regex::Match<'_>> = desc_re
            .as_ref()
            .map(|r| r.find_iter(&text).collect())
            .unwrap_or_default();
        for caps in &result_matches {
            if items.len() >= count {
                break;
            }
            let href = html_unescape(caps.name("href").map(|m| m.as_str()).unwrap_or(""));
            if !href.starts_with("http") {
                continue;
            }
            let inner = caps.name("inner").map(|m| m.as_str()).unwrap_or("");
            let title_raw = h2_re
                .as_ref()
                .and_then(|r| r.captures(inner))
                .and_then(|c| c.name("title"))
                .map(|m| m.as_str())
                .unwrap_or(inner);
            let title = strip_html(title_raw);
            if title.is_empty() {
                continue;
            }
            let m0_end = caps.get(0).map(|m| m.end()).unwrap_or(0);
            let mut snippet = String::new();
            for d in &desc_matches {
                if d.start() > m0_end {
                    let raw = &text[d.start()..d.end()];
                    if let Some(c) = desc_re.as_ref().and_then(|r| r.captures(raw)) {
                        if let Some(sm) = c.name("snippet") {
                            snippet = strip_html(sm.as_str());
                        }
                    }
                    break;
                }
            }
            items.push(to_item(items.len(), &title, &href, &snippet));
        }
        items
    }

    fn search_searxng(query: &str, count: usize, instance_url: &str) -> Vec<Value> {
        let base = instance_url.trim_end_matches('/');
        let url = format!("{base}/search?q={}&format=json", url_encode(query));
        let headers = vec![("Accept".to_string(), "application/json".to_string())];
        let data = match http_get_json(&url, &[], &headers, 15, 2) {
            Ok(d) => d,
            Err(_) => return Vec::new(),
        };
        let mut items: Vec<Value> = Vec::new();
        let results = data.get("results").and_then(Value::as_array).cloned().unwrap_or_default();
        for (i, r) in results.iter().enumerate() {
            if items.len() >= count {
                break;
            }
            if !r.is_object() {
                continue;
            }
            let target = val_str(r, "url");
            if !target.starts_with("http") {
                continue;
            }
            items.push(to_item(
                i,
                &val_str(r, "title"),
                &target,
                &val_str(r, "content"),
            ));
        }
        items
    }

    pub fn keyless_search(
        query: &str,
        date_range: (&str, &str),
        config: &Value,
        count: usize,
    ) -> (Vec<Value>, Value) {
        let _ = date_range;
        let mut items = search_ddg(query, count);
        let mut used = "ddg";
        if items.is_empty() {
            items = search_startpage(query, count);
            used = "startpage";
        }
        if items.is_empty() {
            let searxng_url = config
                .get("LAST30DAYS_SEARXNG_URL")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            if !searxng_url.is_empty() {
                items = search_searxng(query, count, &searxng_url);
                used = "searxng";
            }
        }
        let mut artifact = json!({
            "label": "keyless",
            "webSearchQueries": [query],
            "resultCount": items.len(),
            "keyless_backend": used
        });
        if items.is_empty() {
            if let Value::Object(map) = &mut artifact {
                map.insert(
                    "reason".to_string(),
                    Value::String("keyless-search-unavailable".to_string()),
                );
            }
        }
        (items, artifact)
    }
}

// ---------------------------------------------------------------------------
// x_judge.py
// ---------------------------------------------------------------------------
pub mod x_judge {
    use super::support::*;
    use regex::Regex;
    use serde_json::{json, Value};
    use std::collections::{BTreeMap, HashSet};

    pub const CORPUS_ON_TOPIC_FLOOR: f64 = 0.4;
    pub const HANDLE_ON_TOPIC_FLOOR: f64 = 0.5;
    pub const MIN_ON_TOPIC_HITS: usize = 2;
    pub const RELEVANCE_FLOOR: f64 = 0.1;

    pub fn compute_relevance(query: &str, text: &str) -> f64 {
        if query.is_empty() || text.is_empty() {
            return 0.0;
        }
        let q_tokens = tokenize(query);
        if q_tokens.is_empty() {
            return 0.0;
        }
        let mut t_tokens = tokenize(text);
        let mut filtered_q: HashSet<String> = q_tokens.iter().cloned().collect();
        if q_tokens.contains("us") {
            let upper = Regex::new(r"\bUS\b").map(|r| r.is_match(text)).unwrap_or(false);
            let lower = Regex::new(r"\bus\b").map(|r| r.is_match(text)).unwrap_or(false);
            if lower && !upper {
                t_tokens.remove("us");
                filtered_q.remove("us");
            }
        }
        if filtered_q.is_empty() {
            return 0.0;
        }
        let overlap = filtered_q.intersection(&t_tokens).count();
        if overlap == 0 {
            return 0.0;
        }
        overlap as f64 / filtered_q.len() as f64
    }

    pub fn judge_x_corpus(items: &[Value], topic: &str, ranking_query: &str) -> Value {
        if items.is_empty() {
            return json!({
                "on_topic_ratio": 1.0,
                "is_off_topic_flood": false,
                "on_topic_items": [],
                "off_topic_items": [],
                "handle_stats": {}
            });
        }
        let query = if ranking_query.is_empty() { topic } else { ranking_query };
        let mut on_topic_items = Vec::new();
        let mut off_topic_items = Vec::new();
        let mut handle_stats: BTreeMap<String, (usize, usize)> = BTreeMap::new();
        for item in items {
            let handle = val_str(item, "author_handle").to_lowercase();
            let text = val_str(item, "text");
            let score = compute_relevance(query, &text);
            let is_on_topic = score >= RELEVANCE_FLOOR;
            if is_on_topic {
                on_topic_items.push(item.clone());
            } else {
                off_topic_items.push(item.clone());
            }
            if !handle.is_empty() {
                let entry = handle_stats.entry(handle).or_insert((0, 0));
                entry.1 += 1;
                if is_on_topic {
                    entry.0 += 1;
                }
            }
        }
        let on_topic_ratio = on_topic_items.len() as f64 / items.len() as f64;
        let mut stats_vec: Vec<(String, usize, usize)> = handle_stats
            .iter()
            .map(|(h, (on, total))| (h.clone(), *on, *total))
            .collect();
        stats_vec.sort_by(|a, b| b.2.cmp(&a.2));
        let top_count = stats_vec.len().min(3);
        let top_handles = &stats_vec[..top_count];
        let top_authors_off_topic = !top_handles.is_empty()
            && top_handles.iter().all(|(_, on, total)| {
                *total == 0 || (*on as f64 / *total as f64) < HANDLE_ON_TOPIC_FLOOR
            });
        let is_off_topic_flood = on_topic_ratio < CORPUS_ON_TOPIC_FLOOR
            || (top_authors_off_topic && on_topic_items.len() < MIN_ON_TOPIC_HITS);
        let handle_stats_json: serde_json::Map<String, Value> = handle_stats
            .into_iter()
            .map(|(h, (on, total))| {
                (h, json!({"on_topic": on, "total": total}))
            })
            .collect();
        json!({
            "on_topic_ratio": on_topic_ratio,
            "is_off_topic_flood": is_off_topic_flood,
            "on_topic_items": on_topic_items,
            "off_topic_items": off_topic_items,
            "handle_stats": handle_stats_json
        })
    }

    pub fn promotable_handles(
        items: &[Value],
        topic: &str,
        extracted_handles: &[String],
        explicit_handles: Option<&[String]>,
        ranking_query: &str,
    ) -> (Vec<String>, Vec<String>) {
        let explicit_list: Vec<String> = explicit_handles
            .map(|h| h.iter().map(|s| s.to_lowercase().trim_start_matches('@').to_string()).collect())
            .unwrap_or_default();
        let explicit_set: HashSet<String> = explicit_list.iter().cloned().collect();
        let judgment = judge_x_corpus(items, topic, ranking_query);
        let handle_stats = judgment
            .get("handle_stats")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        let mut explicit_promotable: Vec<String> = Vec::new();
        let mut extracted_promotable: Vec<String> = Vec::new();
        for handle in extracted_handles {
            let handle_lower = handle.to_lowercase().trim_start_matches('@').to_string();
            if explicit_set.contains(&handle_lower) {
                explicit_promotable.push(handle.clone());
                continue;
            }
            let stats = handle_stats.get(&handle_lower);
            let on_topic = stats.and_then(|s| s.get("on_topic")).and_then(Value::as_u64).unwrap_or(0) as usize;
            let total = stats.and_then(|s| s.get("total")).and_then(Value::as_u64).unwrap_or(0) as usize;
            if on_topic < MIN_ON_TOPIC_HITS {
                continue;
            }
            if total > 0 && (on_topic as f64 / total as f64) >= HANDLE_ON_TOPIC_FLOOR {
                extracted_promotable.push(handle.clone());
            }
        }
        if let Some(explicit) = explicit_handles {
            let lower_extracted: Vec<String> = extracted_handles
                .iter()
                .map(|h| h.to_lowercase())
                .collect();
            let lower_promoted: Vec<String> = explicit_promotable
                .iter()
                .map(|h| h.to_lowercase())
                .collect();
            for handle in explicit {
                let lower = handle.to_lowercase().trim_start_matches('@').to_string();
                if !lower_promoted.contains(&lower) && !lower_extracted.contains(&lower) {
                    explicit_promotable.push(handle.clone());
                }
            }
        }
        (explicit_promotable, extracted_promotable)
    }

    pub fn should_retry_x_search(
        items: &[Value],
        topic: &str,
        ranking_query: &str,
        depth: &str,
    ) -> bool {
        if depth == "quick" {
            return false;
        }
        if items.is_empty() {
            return false;
        }
        let judgment = judge_x_corpus(items, topic, ranking_query);
        judgment
            .get("is_off_topic_flood")
            .and_then(Value::as_bool)
            .unwrap_or(false)
    }

    pub fn prune_off_topic_items(items: &[Value], topic: &str, ranking_query: &str) -> Vec<Value> {
        let judgment = judge_x_corpus(items, topic, ranking_query);
        judgment
            .get("on_topic_items")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    }
}

// ---------------------------------------------------------------------------
// xiaohongshu_api.py
// ---------------------------------------------------------------------------
pub mod xiaohongshu_api {
    use super::support::*;
    use serde_json::{json, Value};

    pub fn to_int(value: Option<&Value>) -> i64 {
        match value {
            None | Some(Value::Null) => 0,
            Some(Value::Number(n)) => n.as_i64().or_else(|| n.as_f64().map(|f| f as i64)).unwrap_or(0),
            Some(Value::Bool(b)) => i64::from(*b),
            Some(other) => {
                let text = value_to_plain_string(other).trim().to_lowercase().replace(',', "");
                if text.is_empty() {
                    return 0;
                }
                if let Some(prefix) = text.strip_suffix('万') {
                    return prefix.parse::<f64>().map(|v| (v * 10000.0) as i64).unwrap_or(0);
                }
                if let Some(prefix) = text.strip_suffix('亿') {
                    return prefix.parse::<f64>().map(|v| (v * 100000000.0) as i64).unwrap_or(0);
                }
                text.parse::<f64>().map(|v| v as i64).unwrap_or(0)
            }
        }
    }

    pub fn timestamp_to_date_ms(ts: Option<&Value>) -> Option<String> {
        let value = ts?;
        let iv = match value {
            Value::Number(n) => n.as_i64().or_else(|| n.as_f64().map(|f| f as i64)),
            Value::String(s) => s.trim().parse::<i64>().ok(),
            _ => None,
        }?;
        if iv <= 0 {
            return None;
        }
        timestamp_to_date(iv as f64 / 1000.0)
    }

    pub fn relevance_from_interactions(likes: i64, comments: i64, favorites: i64) -> f64 {
        let weighted = likes as f64 + comments as f64 * 2.5 + favorites as f64 * 1.5;
        round3((weighted / 5000.0).clamp(0.05, 1.0))
    }

    pub fn build_note_url(feed_id: &str, xsec_token: &str) -> String {
        if xsec_token.is_empty() {
            format!("https://www.xiaohongshu.com/explore/{feed_id}")
        } else {
            format!("https://www.xiaohongshu.com/explore/{feed_id}?xsec_token={xsec_token}")
        }
    }

    pub fn search_feeds(
        topic: &str,
        from_date: &str,
        to_date: &str,
        base_url: &str,
        depth: &str,
    ) -> Result<Vec<Value>, String> {
        let _ = (from_date, to_date);
        let base = base_url.trim_end_matches('/');
        if base.is_empty() {
            return Err("Missing Xiaohongshu API base URL".to_string());
        }
        let login = http_get_json(
            &format!("{base}/api/v1/login/status"),
            &[],
            &[],
            8,
            1,
        )
        .map_err(|e| e.message)?;
        let is_logged_in = login
            .get("data")
            .and_then(|d| d.get("is_logged_in"))
            .and_then(Value::as_bool)
            .unwrap_or(false);
        if !is_logged_in {
            return Err("Xiaohongshu API reachable but not logged in".to_string());
        }
        let publish_time = match depth {
            "quick" => "一天内",
            "default" => "一周内",
            _ => "半年内",
        };
        let payload = json!({
            "keyword": topic,
            "filters": {
                "sort_by": "综合",
                "note_type": "不限",
                "publish_time": publish_time,
                "search_scope": "不限",
                "location": "不限"
            }
        });
        let resp = http_post_json(
            &format!("{base}/api/v1/feeds/search"),
            &payload,
            &[],
            20,
            1,
        )
        .map_err(|e| e.message)?;
        let feeds = resp
            .get("data")
            .and_then(|d| d.get("feeds"))
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let limit = match depth {
            "quick" => 8,
            "deep" => 25,
            _ => 15,
        };
        let mut items = Vec::new();
        for feed in feeds.iter().take(limit) {
            if !feed.is_object() {
                continue;
            }
            let empty = serde_json::Map::new();
            let note = feed
                .get("noteCard")
                .and_then(Value::as_object)
                .unwrap_or(&empty);
            let note_val = Value::Object(note.clone());
            let interact_map = note
                .get("interactInfo")
                .and_then(Value::as_object)
                .cloned()
                .unwrap_or_default();
            let interact = Value::Object(interact_map);
            let feed_id = first_nonempty_string(feed, &["id"])
                .or_else(|| first_nonempty_string(&note_val, &["noteId"]))
                .unwrap_or_default()
                .trim()
                .to_string();
            if feed_id.is_empty() {
                continue;
            }
            let xsec_token = first_nonempty_string(feed, &["xsecToken"])
                .or_else(|| first_nonempty_string(&note_val, &["xsecToken"]))
                .unwrap_or_default()
                .trim()
                .to_string();
            let title = first_nonempty_string(&note_val, &["displayTitle", "title"])
                .unwrap_or_default()
                .trim()
                .to_string();
            let snippet = first_nonempty_string(&note_val, &["desc", "displayDesc"])
                .unwrap_or_else(|| title.clone())
                .trim()
                .to_string();
            let likes = to_int(interact.get("likedCount"));
            let comments = to_int(interact.get("commentCount"));
            let favorites = to_int(interact.get("collectedCount"));
            let date_value = timestamp_to_date_ms(note_val.get("time"));
            let why = format!(
                "Xiaohongshu engagement: likes={likes}, comments={comments}, favorites={favorites}"
            );
            let title_final = if !title.is_empty() {
                truncate_chars(&title, 200)
            } else {
                format!("Xiaohongshu note {feed_id}")
            };
            let date_confidence = if date_value.is_some() { "high" } else { "low" };
            items.push(json!({
                "id": format!("XHS{}", items.len() + 1),
                "title": title_final,
                "url": build_note_url(&feed_id, &xsec_token),
                "source_domain": "xiaohongshu.com",
                "snippet": truncate_chars(&snippet, 500),
                "date": date_value,
                "date_confidence": date_confidence,
                "relevance": relevance_from_interactions(likes, comments, favorites),
                "why_relevant": why,
                "engagement": {"likes": likes, "comments": comments, "favorites": favorites}
            }));
        }
        Ok(items)
    }
}

// ---------------------------------------------------------------------------
// xai_x.py
// ---------------------------------------------------------------------------
pub mod xai_x {
    use super::support::*;
    use regex::Regex;
    use serde_json::{json, Value};

    pub const XAI_RESPONSES_URL: &str = "https://api.x.ai/v1/responses";

    pub fn depth_config(depth: &str) -> (i64, i64) {
        match depth {
            "quick" => (8, 12),
            "deep" => (40, 60),
            _ => (20, 30),
        }
    }

    pub fn x_search_prompt(
        topic: &str,
        from_date: &str,
        to_date: &str,
        min_items: i64,
        max_items: i64,
    ) -> String {
        format!(
            "You have access to real-time X (Twitter) data. Search for posts about: {topic}\n\nFocus on posts from {from_date} to {to_date}. Find {min_items}-{max_items} high-quality, relevant posts.\n\nIMPORTANT: Return ONLY valid JSON in this exact format, no other text:\n{{\n  \"items\": [\n    {{\n      \"text\": \"Post text content (truncated if long)\",\n      \"url\": \"https://x.com/user/status/...\",\n      \"author_handle\": \"username\",\n      \"date\": \"YYYY-MM-DD or null if unknown\",\n      \"engagement\": {{\n        \"likes\": 100,\n        \"reposts\": 25,\n        \"replies\": 15,\n        \"quotes\": 5\n      }},\n      \"why_relevant\": \"Brief explanation of relevance\",\n      \"relevance\": 0.85\n    }}\n  ]\n}}\n\nRules:\n- relevance is 0.0 to 1.0 (1.0 = highly relevant)\n- date must be YYYY-MM-DD format or null\n- engagement can be null if unknown\n- Include diverse voices/accounts if applicable\n- Prefer posts with substantive content, not just links"
        )
    }

    fn safe_text(value: Option<&Value>) -> String {
        match value {
            Some(Value::String(s)) => s.clone(),
            Some(Value::Object(map)) => {
                if let Some(text) = map.get("text") {
                    value_to_plain_string(text)
                } else if let Some(en) = map.get("en") {
                    value_to_plain_string(en)
                } else {
                    String::new()
                }
            }
            Some(v) if !v.is_null() => value_to_plain_string(v),
            _ => String::new(),
        }
    }

    fn log(msg: &str) {
        log_source("xAI", msg);
    }

    fn log_error(msg: &str) {
        log_source("xAI ERROR", msg);
    }

    pub fn search_x(
        api_key: &str,
        model: &str,
        topic: &str,
        from_date: &str,
        to_date: &str,
        depth: &str,
        mock_response: Option<&Value>,
        deadline_monotonic: Option<f64>,
        cancel: Option<&std::sync::atomic::AtomicBool>,
    ) -> Value {
        if let Some(mock) = mock_response {
            return mock.clone();
        }
        if cancel.map(|c| c.load(std::sync::atomic::Ordering::SeqCst)).unwrap_or(false) {
            return json!({"error": "xAI research cancelled"});
        }
        if let Some(dl) = deadline_monotonic {
            if monotonic_secs() >= dl {
                return json!({"error": "xAI research deadline reached"});
            }
        }
        let (min_items, max_items) = depth_config(depth);
        let headers = vec![
            ("Authorization".to_string(), format!("Bearer {api_key}")),
            ("Content-Type".to_string(), "application/json".to_string()),
        ];
        let timeout = match depth {
            "quick" => 90u64,
            "default" => 120,
            _ => 180,
        };
        let payload = json!({
            "model": model,
            "tools": [{"type": "x_search", "from_date": from_date, "to_date": to_date}],
            "input": [{
                "role": "user",
                "content": x_search_prompt(topic, from_date, to_date, min_items, max_items)
            }]
        });
        let env_base = std::env::var("XAI_BASE_URL").ok().filter(|s| !s.is_empty());
        let url = match env_base {
            Some(base) => {
                let trimmed = base.trim_end_matches('/');
                if trimmed.ends_with("/responses") {
                    trimmed.to_string()
                } else {
                    format!("{trimmed}/v1/responses")
                }
            }
            None => XAI_RESPONSES_URL.to_string(),
        };
        match http_post_json(&url, &payload, &headers, timeout, 1) {
            Ok(v) => v,
            Err(e) => {
                log(&format!("request failed: {}", e.message));
                json!({"error": e.message})
            }
        }
    }

    pub fn parse_x_response(response: &Value) -> Result<Vec<Value>, String> {
        let mut items_out = Vec::new();
        if let Some(err) = response.get("error") {
            if json_truthy(Some(err)) {
                let err_msg = if let Some(obj) = err.as_object() {
                    obj.get("message").map(value_to_plain_string).unwrap_or_else(|| err.to_string())
                } else {
                    value_to_plain_string(err)
                };
                log_error(&format!("xAI API error: {err_msg}"));
                if is_debug() {
                    let dumped = serde_json::to_string_pretty(response)
                        .unwrap_or_else(|_| response.to_string());
                    log_error(&format!("Full error response: {}", truncate_chars(&dumped, 1000)));
                }
                return Ok(items_out);
            }
        }
        let mut output_text = String::new();
        if let Some(output) = response.get("output") {
            match output {
                Value::String(s) => output_text = s.clone(),
                Value::Array(arr) => {
                    for item in arr {
                        match item {
                            Value::Object(obj) => {
                                if obj.get("type").and_then(Value::as_str) == Some("message") {
                                    if let Some(content) = obj.get("content").and_then(Value::as_array) {
                                        for c in content {
                                            if c.get("type").and_then(Value::as_str) == Some("output_text") {
                                                output_text = val_str(c, "text");
                                                break;
                                            }
                                        }
                                    }
                                } else if let Some(t) = obj.get("text") {
                                    output_text = value_to_plain_string(t);
                                }
                            }
                            Value::String(s) => output_text = s.clone(),
                            _ => {}
                        }
                        if !output_text.is_empty() {
                            break;
                        }
                    }
                }
                _ => {}
            }
        }
        if output_text.is_empty() {
            if let Some(choices) = response.get("choices").and_then(Value::as_array) {
                for choice in choices {
                    if let Some(msg) = choice.get("message") {
                        output_text = val_str(msg, "content");
                        break;
                    }
                }
            }
        }
        if output_text.is_empty() {
            let preview = truncate_chars(&response.to_string(), 200);
            return Err(format!(
                "xAI API returned empty response (no output text found; response preview: {preview})"
            ));
        }
        let json_re = Regex::new(r#"(?s)\{.*"items".*\}"#).map_err(|e| e.to_string())?;
        let matched = json_re
            .find(output_text.as_str())
            .map(|m| m.as_str().to_string())
            .ok_or_else(|| {
                format!(
                    "xAI API returned output without valid JSON items structure (output: {})",
                    truncate_chars(&output_text, 200)
                )
            })?;
        let data: Value = serde_json::from_str(&matched).map_err(|_| {
            format!(
                "xAI API returned valid output but invalid JSON structure (output: {})",
                truncate_chars(&output_text, 200)
            )
        })?;
        let items = data.get("items").and_then(Value::as_array).cloned().unwrap_or_default();
        for (i, item) in items.iter().enumerate() {
            if !item.is_object() {
                continue;
            }
            let url = val_str(item, "url");
            if url.is_empty() {
                continue;
            }
            let engagement = item.get("engagement").and_then(Value::as_object).map(|eng| {
                let get_i = |key: &str| -> Value {
                    match eng.get(key) {
                        Some(Value::Null) | None => Value::Null,
                        Some(Value::Number(n)) => json!(n.as_i64().unwrap_or(0)),
                        Some(Value::String(s)) => json!(s.trim().parse::<i64>().unwrap_or(0)),
                        Some(_) => Value::Null,
                    }
                };
                json!({
                    "likes": get_i("likes"),
                    "reposts": get_i("reposts"),
                    "replies": get_i("replies"),
                    "quotes": get_i("quotes")
                })
            });
            let raw_relevance = match item.get("relevance") {
                Some(Value::Number(n)) => n.as_f64().unwrap_or(0.5),
                Some(Value::String(s)) => s.trim().parse::<f64>().unwrap_or(0.5),
                _ => 0.5,
            };
            let date_val = match item.get("date") {
                Some(Value::String(d))
                    if Regex::new(r"^\d{4}-\d{2}-\d{2}$")
                        .map(|r| r.is_match(d))
                        .unwrap_or(false) =>
                {
                    Value::String(d.clone())
                }
                _ => Value::Null,
            };
            let handle = safe_text(item.get("author_handle"))
                .trim()
                .trim_start_matches('@')
                .to_string();
            items_out.push(json!({
                "id": format!("X{}", i + 1),
                "text": truncate_chars(safe_text(item.get("text")).trim(), 500),
                "url": url,
                "author_handle": handle,
                "date": date_val,
                "engagement": engagement,
                "why_relevant": safe_text(item.get("why_relevant")).trim(),
                "relevance": raw_relevance.clamp(0.0, 1.0)
            }));
        }
        Ok(items_out)
    }
}

// ---------------------------------------------------------------------------
// x_api.py
// ---------------------------------------------------------------------------
pub mod x_api {
    use super::support::*;
    use regex::Regex;
    use serde_json::{json, Value};
    use std::collections::{BTreeMap, HashSet};
    use std::sync::atomic::{AtomicBool, Ordering};

    const API_BASE: &str = "https://api.x.com/2";
    const SEARCH_ALL_URL: &str = "https://api.x.com/2/tweets/search/all";
    const SEARCH_RECENT_URL: &str = "https://api.x.com/2/tweets/search/recent";
    pub const MAX_QUERY_CHARS: usize = 512;
    pub const MIN_PAGE_RESULTS: usize = 10;
    pub const MAX_PAGE_RESULTS: usize = 100;
    pub const RECENT_WINDOW_DAYS: i64 = 7;
    pub const END_TIME_SAFETY_SECONDS: i64 = 30;
    pub const TIMEOUT_SECONDS: u64 = 30;
    pub const RETRIES: u32 = 2;
    pub const DEADLINE_SECONDS: f64 = 90.0;
    pub const LANE_BUDGET_SECONDS: f64 = 150.0;

    pub const TRUNCATION_DETAIL: &str = "window truncated to 7 days";
    pub const DEADLINE_DETAIL: &str =
        "search stopped at the lane deadline; results may be incomplete";
    pub const BEARER_COVERAGE_NOTE: &str = "recent posts, about the last week, unless your X developer project has full-archive access";
    pub const ERR_PAYMENT_REQUIRED: &str = "xapi: payment required (X API credits exhausted)";
    pub const ERR_UNAUTHORIZED: &str = "xapi: unauthorized (bearer token rejected)";
    pub const ERR_FORBIDDEN: &str = "xapi: forbidden (bearer token lacks access)";
    pub const ERR_RATE_LIMITED: &str = "xapi: rate limit exceeded (X API)";
    pub const ERR_TIMED_OUT: &str = "xapi: timed out";
    pub const ERR_UNREACHABLE: &str = "xapi: connection error (X API unreachable)";
    pub const ERR_NO_TOKEN: &str = "No X_BEARER_TOKEN configured";
    pub const ERR_EMPTY_QUERY: &str = "xapi: empty query after sanitizing";

    const ENROLLMENT_MARKERS: &[&str] = &[
        "client-not-enrolled", "not enrolled", "enrolled", "access level", "subset of",
    ];
    const X_CREDIT_MARKERS: &[&str] = &["creditsdepleted", "credits depleted"];
    const SNOWFLAKE_EPOCH_MS: i64 = 1288834974657;
    const MAX_LANE_WORKERS: usize = 5;

    fn depth_count(depth: &str) -> usize {
        match depth {
            "quick" => 10,
            "deep" => 60,
            _ => 30,
        }
    }

    fn log(msg: &str) {
        log_source("xapi", msg);
    }

    pub fn utcnow_secs() -> i64 {
        now_epoch_secs()
    }

    pub fn decode_snowflake_ms(post_id: &str) -> Option<i64> {
        let value = post_id.trim().parse::<i64>().ok()?;
        if value <= 0 {
            return None;
        }
        let ms = (value >> 22).checked_add(SNOWFLAKE_EPOCH_MS)?;
        Some(ms)
    }

    pub fn decode_snowflake(post_id: &str) -> Option<String> {
        decode_snowflake_ms(post_id).map(|ms| format_iso_utc(ms.div_euclid(1000)))
    }

    pub fn looks_generated(ids: &[String]) -> bool {
        let mut numeric: Vec<i64> = Vec::new();
        for pid in ids {
            match pid.parse::<i64>() {
                Ok(v) => numeric.push(v),
                Err(_) => return false,
            }
        }
        if numeric.len() < 4 {
            return false;
        }
        numeric.sort();
        let mut gaps: Vec<i64> = Vec::new();
        for pair in numeric.windows(2) {
            gaps.push(pair[1] - pair[0]);
        }
        if gaps.iter().any(|g| *g <= 0) {
            return false;
        }
        let mean = gaps.iter().sum::<i64>() as f64 / gaps.len() as f64;
        if mean <= 0.0 {
            return false;
        }
        gaps.iter()
            .all(|g| ((*g as f64 - mean).abs() / mean) < 0.05)
    }

    pub fn clean_handle(value: &str) -> String {
        let candidate = value.trim().trim_start_matches('@');
        if Regex::new(r"^[A-Za-z0-9_]{1,15}$")
            .map(|r| r.is_match(candidate))
            .unwrap_or(false)
        {
            candidate.to_string()
        } else {
            String::new()
        }
    }

    fn safe_int(value: Option<&Value>) -> Option<i64> {
        match value? {
            Value::Null => None,
            Value::Number(n) => n.as_i64().or_else(|| n.as_f64().map(|f| f as i64)),
            Value::String(s) => s.trim().parse::<i64>().ok(),
            Value::Bool(_) => None,
            _ => None,
        }
    }

    pub fn parse_v2_response(
        response: &Value,
        topic: &str,
        window: Option<(&str, &str)>,
        id_prefix: &str,
        index_offset: usize,
        seen_ids: &mut HashSet<String>,
    ) -> Vec<Value> {
        let mut items = Vec::new();
        if !response.is_object() {
            return items;
        }
        if response.get("error").is_some() {
            log("error in response; no items parsed");
            return items;
        }
        let data = match response.get("data").and_then(Value::as_array) {
            Some(d) if !d.is_empty() => d,
            _ => return items,
        };
        let mut authors: BTreeMap<String, String> = BTreeMap::new();
        if let Some(users) = response
            .get("includes")
            .and_then(|i| i.get("users"))
            .and_then(Value::as_array)
        {
            for user in users {
                if let Some(obj) = user.as_object() {
                    if let Some(id) = obj.get("id").filter(|v| !v.is_null()) {
                        authors.insert(
                            value_to_plain_string(id),
                            clean_handle(obj.get("username").and_then(Value::as_str).unwrap_or("")),
                        );
                    }
                }
            }
        }
        let (window_from, window_to) = window.unwrap_or(("", ""));
        for tweet in data {
            let obj = match tweet.as_object() {
                Some(o) => o,
                None => continue,
            };
            let tweet_id = obj
                .get("id")
                .map(value_to_plain_string)
                .unwrap_or_default()
                .trim()
                .to_string();
            if tweet_id.is_empty() || !tweet_id.chars().all(|c| c.is_ascii_digit()) {
                continue;
            }
            if seen_ids.contains(&tweet_id) {
                continue;
            }
            let author_id = obj
                .get("author_id")
                .map(value_to_plain_string)
                .unwrap_or_default();
            let username = authors.get(&author_id).cloned().unwrap_or_default();
            let url = if username.is_empty() {
                format!("https://x.com/i/status/{tweet_id}")
            } else {
                format!("https://x.com/{username}/status/{tweet_id}")
            };
            let mut text = if let Some(note) = obj.get("note_tweet").and_then(Value::as_object) {
                note.get("text")
                    .filter(|v| json_truthy(Some(*v)))
                    .map(value_to_plain_string)
                    .unwrap_or_default()
            } else {
                String::new()
            };
            if text.is_empty() {
                text = obj.get("text").map(value_to_plain_string).unwrap_or_default();
            }
            let text = text.trim().to_string();
            let engagement = if let Some(metrics) = obj.get("public_metrics").and_then(Value::as_object) {
                if metrics.is_empty() {
                    Value::Null
                } else {
                    let mut eng = serde_json::Map::new();
                    eng.insert("likes".to_string(), metrics.get("like_count").cloned().unwrap_or(json!(0)));
                    eng.insert("reposts".to_string(), metrics.get("retweet_count").cloned().unwrap_or(json!(0)));
                    eng.insert("replies".to_string(), metrics.get("reply_count").cloned().unwrap_or(json!(0)));
                    eng.insert("quotes".to_string(), metrics.get("quote_count").cloned().unwrap_or(json!(0)));
                    if let Some(bookmarks) = safe_int(metrics.get("bookmark_count")) {
                        eng.insert("bookmarks".to_string(), json!(bookmarks));
                    }
                    if let Some(views) = safe_int(metrics.get("impression_count")) {
                        eng.insert("views".to_string(), json!(views));
                    }
                    Value::Object(eng)
                }
            } else {
                Value::Null
            };
            let created = obj.get("created_at").map(value_to_plain_string).unwrap_or_default();
            let date = Regex::new(r"^(\d{4}-\d{2}-\d{2})")
                .ok()
                .and_then(|r| {
                    r.captures(&created)
                        .and_then(|c| c.get(1))
                        .map(|m| m.as_str().to_string())
                });
            if let Some(ref d) = date {
                if !window_from.is_empty() && d.as_str() < window_from {
                    continue;
                }
                if !window_to.is_empty() && d.as_str() > window_to {
                    continue;
                }
            }
            seen_ids.insert(tweet_id.clone());
            let relevance = if topic.is_empty() {
                0.5
            } else {
                token_overlap_relevance(topic, &text, &[])
            };
            let mentions = leading_mentions(&text);
            items.push(json!({
                "id": format!("{id_prefix}{}", index_offset + items.len() + 1),
                "text": truncate_chars(&text, 500),
                "url": url,
                "author_handle": username,
                "date": date,
                "engagement": engagement,
                "mentioned_handles": mentions,
                "why_relevant": "",
                "relevance": relevance,
                "post_id": tweet_id
            }));
        }
        items
    }

    pub fn parse_v2_response_default(response: &Value, topic: &str) -> Vec<Value> {
        let mut seen = HashSet::new();
        parse_v2_response(response, topic, None, "XAPI", 0, &mut seen)
    }

    fn topic_tokens(topic: &str) -> Vec<String> {
        let cleaned: String = topic
            .chars()
            .map(|c| {
                if "“”()[]{}".contains(c) || "\"„‟".contains(c) {
                    ' '
                } else {
                    c
                }
            })
            .collect();
        let mut tokens = Vec::new();
        for token in cleaned.split_whitespace() {
            let clean = token.trim_matches(|c| "'‘’".contains(c));
            if clean.is_empty() {
                continue;
            }
            if clean.contains(':') || clean.starts_with('-') {
                continue;
            }
            if clean.eq_ignore_ascii_case("OR") || clean.eq_ignore_ascii_case("AND") {
                continue;
            }
            tokens.push(clean.to_string());
        }
        tokens
    }

    fn compile_tokens(tokens: &[String]) -> String {
        format!("\"{}\" -is:retweet", tokens.join(" "))
    }

    pub fn build_query(topic: &str) -> String {
        let mut tokens = topic_tokens(topic);
        if tokens.is_empty() {
            return String::new();
        }
        let mut compiled = compile_tokens(&tokens);
        while compiled.chars().count() > MAX_QUERY_CHARS && tokens.len() > 1 {
            tokens.pop();
            compiled = compile_tokens(&tokens);
        }
        if compiled.chars().count() > MAX_QUERY_CHARS {
            let overhead = compile_tokens(&["".to_string()]).chars().count();
            let allowed = MAX_QUERY_CHARS.saturating_sub(overhead);
            if let Some(first) = tokens.first() {
                tokens = vec![first.chars().take(allowed).collect()];
                compiled = compile_tokens(&tokens);
            }
        }
        compiled
    }

    fn parse_day(value: &str) -> Option<(i32, u32, u32)> {
        parse_ymd(&value.chars().take(10).collect::<String>())
    }

    fn day_epoch(y: i32, m: u32, d: u32) -> i64 {
        days_from_civil(y, m, d) * 86400
    }

    pub fn window(from_date: &str, to_date: &str) -> (String, String) {
        let now = utcnow_secs();
        let start = parse_day(from_date)
            .map(|(y, m, d)| day_epoch(y, m, d))
            .unwrap_or(now - 30 * 86400);
        let latest = now - END_TIME_SAFETY_SECONDS;
        let mut end = match parse_day(to_date) {
            Some((y, m, d)) => (day_epoch(y, m, d) + 23 * 3600 + 59 * 60 + 59).min(latest),
            None => latest,
        };
        let mut start = start;
        if start >= end {
            start = end - 86400;
            if start > end {
                end = start;
            }
        }
        (format_iso_utc(start), format_iso_utc(end))
    }

    pub fn recent_floor() -> String {
        format_iso_utc(utcnow_secs() - RECENT_WINDOW_DAYS * 86400 + END_TIME_SAFETY_SECONDS)
    }

    #[derive(Debug, Clone)]
    struct XApiFailure {
        message: String,
        enrollment: bool,
    }

    impl XApiFailure {
        fn new(message: &str) -> Self {
            Self { message: message.to_string(), enrollment: false }
        }
        fn enrollment(message: &str, enrollment: bool) -> Self {
            Self { message: message.to_string(), enrollment }
        }
    }

    fn failure_for(exc: &HttpError) -> XApiFailure {
        let status = exc.status_code;
        let body = exc.body.to_lowercase();
        let class = classify_failure(status, &body);
        if status == Some(402)
            || class == PAYMENT_REQUIRED
            || X_CREDIT_MARKERS.iter().any(|m| body.contains(*m))
        {
            return XApiFailure::new(ERR_PAYMENT_REQUIRED);
        }
        if status == Some(401) {
            return XApiFailure::new(ERR_UNAUTHORIZED);
        }
        if status == Some(403) {
            let enrolled = ENROLLMENT_MARKERS.iter().any(|m| body.contains(*m));
            return XApiFailure::enrollment(ERR_FORBIDDEN, enrolled);
        }
        if status == Some(429) {
            return XApiFailure::new(ERR_RATE_LIMITED);
        }
        if status == Some(408) || exc.outcome_state == Some(TIMEOUT) {
            return XApiFailure::new(ERR_TIMED_OUT);
        }
        if let Some(code) = status {
            return XApiFailure::new(&format!("xapi: http {code}"));
        }
        if exc.outcome_state == Some(UNREACHABLE) {
            return XApiFailure::new(ERR_UNREACHABLE);
        }
        XApiFailure::new(&format!("xapi: request failed ({})", exc.kind))
    }

    fn get(
        token: &str,
        url: &str,
        params: &[(String, String)],
        deadline: Option<f64>,
        cancel: Option<&AtomicBool>,
    ) -> Result<Value, XApiFailure> {
        if cancel.map(|c| c.load(Ordering::SeqCst)).unwrap_or(false) {
            return Err(XApiFailure::new(ERR_TIMED_OUT));
        }
        let mut timeout_left = TIMEOUT_SECONDS;
        if let Some(dl) = deadline {
            let remaining = dl - monotonic_secs();
            if remaining <= 0.0 {
                return Err(XApiFailure::new(ERR_TIMED_OUT));
            }
            timeout_left = timeout_left.min(remaining.max(1.0) as u64);
        }
        let headers = vec![("Authorization".to_string(), format!("Bearer {token}"))];
        match http_get_json(url, params, &headers, timeout_left.max(1), RETRIES) {
            Ok(v) => Ok(v),
            Err(e) => Err(failure_for(&e)),
        }
    }

    fn page_size(count: usize) -> usize {
        count.max(MIN_PAGE_RESULTS).min(MAX_PAGE_RESULTS)
    }

    fn search_pages(
        token: &str,
        url: &str,
        params: &[(String, String)],
        count: usize,
        deadline: Option<f64>,
        cancel: Option<&AtomicBool>,
    ) -> Result<Value, XApiFailure> {
        let mut data: Vec<Value> = Vec::new();
        let mut users: BTreeMap<String, Value> = BTreeMap::new();
        let mut truncated = false;
        let mut page_params: Vec<(String, String)> = params.to_vec();
        page_params.push(("max_results".to_string(), page_size(count).to_string()));
        let max_pages = ((count + MIN_PAGE_RESULTS - 1) / MIN_PAGE_RESULTS).max(1);
        for page_index in 0..max_pages {
            if cancel.map(|c| c.load(Ordering::SeqCst)).unwrap_or(false) {
                if data.is_empty() {
                    return Err(XApiFailure::new(ERR_TIMED_OUT));
                }
                truncated = true;
                break;
            }
            if page_index > 0 {
                if let Some(dl) = deadline {
                    if monotonic_secs() >= dl {
                        log(&format!(
                            "search deadline ({DEADLINE_SECONDS}s) reached; keeping {} posts",
                            data.len()
                        ));
                        truncated = true;
                        break;
                    }
                }
            }
            let response = match get(token, url, &page_params, deadline, cancel) {
                Ok(r) => r,
                Err(exc) => {
                    if !data.is_empty() && exc.message == ERR_TIMED_OUT {
                        log(&format!(
                            "search deadline reached mid-walk; keeping {} posts",
                            data.len()
                        ));
                        truncated = true;
                        break;
                    }
                    return Err(exc);
                }
            };
            if let Some(page) = response.get("data").and_then(Value::as_array) {
                for t in page {
                    if t.is_object() {
                        data.push(t.clone());
                    }
                }
            }
            if let Some(includes_users) = response
                .get("includes")
                .and_then(|i| i.get("users"))
                .and_then(Value::as_array)
            {
                for user in includes_users {
                    if let Some(obj) = user.as_object() {
                        if let Some(id) = obj.get("id").filter(|v| !v.is_null()) {
                            users.insert(value_to_plain_string(id), user.clone());
                        }
                    }
                }
            }
            let next_token = response
                .get("meta")
                .and_then(|m| m.get("next_token"))
                .and_then(Value::as_str)
                .map(str::to_string);
            let next_token = match next_token {
                Some(t) if !t.is_empty() => t,
                _ => break,
            };
            if data.len() >= count {
                break;
            }
            page_params.retain(|(k, _)| k != "next_token");
            page_params.push(("next_token".to_string(), next_token));
        }
        let mut truncated_data = data;
        truncated_data.truncate(count);
        Ok(json!({
            "data": truncated_data,
            "includes": {"users": users.into_values().collect::<Vec<_>>()},
            "truncated": truncated
        }))
    }

    fn run_search(
        token: &str,
        query: &str,
        from_date: &str,
        to_date: &str,
        count: usize,
        topic: &str,
        id_prefix: &str,
        label: &str,
        deadline: Option<f64>,
        cancel: Option<&AtomicBool>,
    ) -> Value {
        let (start, end) = window(from_date, to_date);
        let mut params = vec![
            ("query".to_string(), query.to_string()),
            ("start_time".to_string(), start.clone()),
            ("end_time".to_string(), end.clone()),
            ("sort_order".to_string(), "recency".to_string()),
            ("expansions".to_string(), "author_id".to_string()),
            (
                "tweet.fields".to_string(),
                "created_at,public_metrics,note_tweet,entities".to_string(),
            ),
            ("user.fields".to_string(), "username".to_string()),
        ];
        let cancelled = cancel.map(|c| c.load(Ordering::SeqCst)).unwrap_or(false);
        if cancelled || deadline.map(|dl| monotonic_secs() >= dl).unwrap_or(false) {
            log(&format!(
                "{label}: lane budget ({LANE_BUDGET_SECONDS:.0}s) exhausted before the search started"
            ));
            return json!({"items": [], "warning": DEADLINE_DETAIL});
        }
        log(&format!("Searching: {label}"));
        let mut warnings: Vec<String> = Vec::new();
        let deadline = deadline.unwrap_or_else(|| monotonic_secs() + DEADLINE_SECONDS);
        let response = match search_pages(token, SEARCH_ALL_URL, &params, count, Some(deadline), cancel) {
            Ok(r) => r,
            Err(exc) => {
                if !exc.enrollment {
                    log(&format!("{label}: {}", exc.message));
                    return json!({"items": [], "error": exc.message});
                }
                log(&format!(
                    "{label}: full-archive search not enrolled; retrying recent search ({TRUNCATION_DETAIL})"
                ));
                let floor = recent_floor();
                if floor >= end {
                    log(&format!(
                        "{label}: window ends before the recent-search floor; nothing to fetch"
                    ));
                    return json!({"items": [], "warning": TRUNCATION_DETAIL});
                }
                let new_start = if start > floor { start.clone() } else { floor };
                for entry in &mut params {
                    if entry.0 == "start_time" {
                        entry.1 = new_start.clone();
                    }
                }
                match search_pages(token, SEARCH_RECENT_URL, &params, count, Some(deadline), cancel) {
                    Ok(r) => {
                        warnings.push(TRUNCATION_DETAIL.to_string());
                        r
                    }
                    Err(exc2) => {
                        log(&format!("{label}: {}", exc2.message));
                        return json!({"items": [], "error": exc2.message});
                    }
                }
            }
        };
        if response.get("truncated").and_then(Value::as_bool).unwrap_or(false) {
            warnings.push(DEADLINE_DETAIL.to_string());
        }
        let mut seen = HashSet::new();
        let items = parse_v2_response(
            &response,
            topic,
            Some((from_date, to_date)),
            id_prefix,
            0,
            &mut seen,
        );
        if warnings.is_empty() {
            json!({"items": items})
        } else {
            json!({"items": items, "warning": warnings.join("; ")})
        }
    }

    pub fn search_x(
        token: &str,
        query: &str,
        from_date: &str,
        to_date: &str,
        depth: &str,
        deadline: Option<f64>,
        cancel: Option<&AtomicBool>,
    ) -> Value {
        if token.is_empty() {
            return json!({"items": [], "error": ERR_NO_TOKEN});
        }
        let count = depth_count(depth);
        let compiled = build_query(query);
        if compiled.is_empty() {
            log("topic compiled to an empty query after sanitizing");
            return json!({"items": [], "error": ERR_EMPTY_QUERY});
        }
        run_search(
            token,
            &compiled,
            from_date,
            to_date,
            count,
            query,
            "XAPI",
            "topic",
            deadline,
            cancel,
        )
    }

    pub fn is_own_post(url: &str, handle: &str) -> bool {
        let u = url.to_lowercase();
        let h = handle.to_lowercase().trim_start_matches('@').trim().to_string();
        if h.is_empty() {
            return false;
        }
        let x_url = format!("x.com/{h}/status");
        let tw_url = format!("twitter.com/{h}/status");
        u.contains(x_url.as_str()) || u.contains(tw_url.as_str())
    }

    fn lane_handle(raw: &str, lane: &str) -> String {
        let handle = clean_handle(raw);
        if handle.is_empty() {
            log(&format!("skipping {lane} lane for a handle outside the X handle grammar"));
        }
        handle
    }

    fn run_handle_lanes(
        handles: &[String],
        mut search_one: impl FnMut(&str) -> Value,
        id_prefix: &str,
        keep: Option<&dyn Fn(&Value, &str) -> bool>,
        mut warnings: Option<&mut Vec<String>>,
    ) -> Vec<Value> {
        let max_workers = MAX_LANE_WORKERS.min(handles.len().max(1));
        let _ = max_workers;
        let mut results: Vec<Option<Value>> = vec![None; handles.len()];
        let mut fatal = false;
        for (i, handle) in handles.iter().enumerate() {
            if fatal {
                break;
            }
            let result = search_one(handle);
            if let Some(err) = result.get("error").and_then(Value::as_str) {
                if [ERR_PAYMENT_REQUIRED, ERR_UNAUTHORIZED, ERR_FORBIDDEN].contains(&err) {
                    fatal = true;
                }
            }
            results[i] = Some(result);
        }
        let mut items: Vec<Value> = Vec::new();
        let mut seen_ids: HashSet<String> = HashSet::new();
        for (handle, result) in handles.iter().zip(results) {
            let result_val = result.unwrap_or_else(|| json!({}));
            if let Some(note) = result_val.get("warning").and_then(Value::as_str) {
                if let Some(w) = warnings.as_deref_mut() {
                    if !w.iter().any(|existing| existing == note) {
                        w.push(note.to_string());
                    }
                }
            }
            if let Some(arr) = result_val.get("items").and_then(Value::as_array) {
                for item in arr {
                    let post_id = val_str(item, "post_id");
                    if seen_ids.contains(&post_id) {
                        continue;
                    }
                    seen_ids.insert(post_id);
                    if let Some(keep_fn) = keep {
                        if !keep_fn(item, handle) {
                            continue;
                        }
                    }
                    let mut cloned = item.clone();
                    if let Value::Object(map) = &mut cloned {
                        map.insert(
                            "id".to_string(),
                            Value::String(format!("{id_prefix}{}", items.len() + 1)),
                        );
                    }
                    items.push(cloned);
                }
            }
        }
        items
    }

    pub fn search_handles(
        handles: &[String],
        topic: &str,
        from_date: &str,
        to_date: &str,
        count_per: usize,
        token: &str,
        deadline: Option<f64>,
        warnings: Option<&mut Vec<String>>,
        cancel: Option<&AtomicBool>,
    ) -> Vec<Value> {
        if token.is_empty() || handles.is_empty() {
            return Vec::new();
        }
        let clean: Vec<String> = handles
            .iter()
            .map(|raw| lane_handle(raw, "from:"))
            .filter(|h| !h.is_empty())
            .collect();
        let mut search_one = |handle: &str| {
            run_search(
                token,
                &format!("from:{handle} -is:retweet"),
                from_date,
                to_date,
                count_per,
                topic,
                "XF",
                &format!("from:{handle}"),
                deadline,
                cancel,
            )
        };
        run_handle_lanes(&clean, &mut search_one, "XF", None, warnings)
    }

    pub fn search_mentions(
        handles: &[String],
        from_date: &str,
        to_date: &str,
        topic: &str,
        count_per: usize,
        token: &str,
        deadline: Option<f64>,
        warnings: Option<&mut Vec<String>>,
        cancel: Option<&AtomicBool>,
    ) -> Vec<Value> {
        if token.is_empty() || handles.is_empty() {
            return Vec::new();
        }
        let clean: Vec<String> = handles
            .iter()
            .map(|raw| lane_handle(raw, "mention"))
            .filter(|h| !h.is_empty())
            .collect();
        let mut search_one = |handle: &str| {
            run_search(
                token,
                &format!("@{handle} -from:{handle} -is:retweet"),
                from_date,
                to_date,
                count_per,
                topic,
                "XA",
                &format!("@{handle}"),
                deadline,
                cancel,
            )
        };
        let keep = |item: &Value, handle: &str| !is_own_post(&val_str(item, "url"), handle);
        let keep_dyn: &dyn Fn(&Value, &str) -> bool = &keep;
        run_handle_lanes(&clean, &mut search_one, "XA", Some(keep_dyn), warnings)
    }

    pub fn bearer_coverage_note() -> &'static str {
        BEARER_COVERAGE_NOTE
    }

    pub fn api_base() -> &'static str {
        API_BASE
    }
}

// ---------------------------------------------------------------------------
// x_envelope.py
// ---------------------------------------------------------------------------
pub mod x_envelope {
    use super::support::*;
    use super::x_api::{clean_handle, decode_snowflake_ms, is_own_post, looks_generated};
    use regex::Regex;
    use serde_json::{json, Map, Value};
    use std::collections::{BTreeMap, HashSet};
    use std::path::{Path, PathBuf};
    use std::sync::Mutex;

    pub const SCHEMA: &str = "last30days-x-posts/1";
    pub const ID_PREFIX: &str = "XHOST";
    pub const MAX_BYTES: u64 = 8 * 1024 * 1024;
    pub const MAX_CALLS: usize = 20;
    pub const MAX_ROWS_PER_CALL: usize = 500;
    pub const MAX_ROWS_TOTAL: usize = 1000;
    pub const MAX_TEXT_CHARS: usize = 10_000;
    pub const MAX_AGE_SECONDS: i64 = 6 * 60 * 60;
    pub const MAX_ID_DIGITS: usize = 20;
    pub const FUTURE_SKEW_SECONDS: i64 = 5 * 60;

    pub const LANES: &[&str] = &["topic", "from", "mention", "related"];
    pub const STATUSES: &[&str] = &["ok", "partial", "error"];
    const ROW_FIELDS: &[&str] = &[
        "id", "author_handle", "created_at", "text", "likes", "reposts", "replies", "quotes",
    ];
    pub const COUNTERS: &[&str] = &[
        "out-of-window", "missing-id-text", "uncitable", "date-mismatch", "handle-mismatch",
        "duplicate", "lane-mismatch", "truncated", "extra-fields",
    ];

    pub const DETAIL_CREDITS: &str = "X connector reported no credits";
    pub const DETAIL_NOT_CONNECTED: &str = "X connector not connected";
    pub const DETAIL_UNAVAILABLE: &str = "X connector unavailable";
    pub const DETAIL_ERROR: &str = "X connector error";
    pub const DETAIL_GENERATED: &str = "X connector rows rejected (id sequence looks generated)";
    pub const DETAIL_PARTIAL: &str = "X connector returned partial results";
    pub const DETAIL_NOT_PASSED: &str = "connector result not passed";

    pub const CATEGORY_CREDITS: &str = "credits";
    pub const CATEGORY_NOT_CONNECTED: &str = "not-connected";
    pub const CATEGORY_UNAVAILABLE: &str = "unavailable";
    pub const CATEGORY_WINDOW_UNSUPPORTED: &str = "window-unsupported";
    const CATEGORY_GENERATED: &str = "generated";
    const REMEDY: &str =
        "Rewrite the file to the last30days-x-posts/1 shape, or re-run without --x-posts.";

    const CREDENTIAL_STORES: &[&str] = &[
        "~/.xurl", "~/.grok", "~/.config/last30days", "~/.config/gh", "~/.aws", "~/.ssh",
        "~/.netrc",
    ];

    const PLACEHOLDER_HANDLES: &[&str] = &[
        "unknown", "n/a", "na", "none", "null", "user", "anonymous", "placeholder", "handle",
    ];

    #[derive(Debug, Clone)]
    pub struct EnvelopeContractError {
        pub message: String,
    }

    impl std::fmt::Display for EnvelopeContractError {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            write!(f, "{}", self.message)
        }
    }

    impl std::error::Error for EnvelopeContractError {}

    #[derive(Debug, Clone)]
    pub struct EnvelopeCall {
        pub index: usize,
        pub lane: String,
        pub handles: Vec<String>,
        pub posts: Vec<Value>,
    }

    #[derive(Debug)]
    pub struct Envelope {
        pub path: String,
        pub sha256: String,
        pub status: String,
        pub error_category: String,
        pub provider: String,
        pub window: (String, String),
        pub topic_items: Vec<Value>,
        pub lane_calls: Vec<EnvelopeCall>,
        pub counters: BTreeMap<String, usize>,
        pub accepted: usize,
        pub total: usize,
        pub lane_counts: BTreeMap<String, usize>,
        pub call_lanes: Vec<String>,
        pub warnings: Vec<String>,
        pub notes: Vec<String>,
        topic_served: Mutex<bool>,
        lanes_served: Mutex<bool>,
    }

    impl Envelope {
        pub fn take_topic(&self) -> Option<Vec<Value>> {
            let mut served = match self.topic_served.lock() {
                Ok(g) => g,
                Err(p) => p.into_inner(),
            };
            if *served {
                return None;
            }
            *served = true;
            Some(self.topic_items.clone())
        }

        pub fn take_lanes(&self) -> Option<Vec<EnvelopeCall>> {
            let mut served = match self.lanes_served.lock() {
                Ok(g) => g,
                Err(p) => p.into_inner(),
            };
            if *served {
                return None;
            }
            *served = true;
            Some(self.lane_calls.clone())
        }

        pub fn outcome(&self) -> Option<(String, String)> {
            if self.status == "error" {
                return Some(error_outcome(&self.error_category));
            }
            if self.status == "partial" {
                let mut detail = DETAIL_PARTIAL.to_string();
                if !self.error_category.is_empty() {
                    detail.push_str(&format!(": {}", self.error_category));
                }
                if !self.call_lanes.is_empty() {
                    detail.push_str(&format!(" (calls: {})", self.call_lanes.join(", ")));
                }
                return Some((PARTIAL.to_string(), detail));
            }
            None
        }

        pub fn receipt(&self) -> String {
            let dropped = self
                .counters
                .iter()
                .filter(|(_, count)| **count > 0)
                .map(|(name, count)| format!("{name} {count}"))
                .collect::<Vec<_>>();
            let dropped_text = if dropped.is_empty() { "none".to_string() } else { dropped.join(", ") };
            let lanes = LANES
                .iter()
                .map(|lane| {
                    format!(
                        "{lane} {}",
                        self.lane_counts.get(*lane).copied().unwrap_or(0)
                    )
                })
                .collect::<Vec<_>>()
                .join(", ");
            let mut line = format!(
                "host-fetched X: accepted {} of {} (dropped: {dropped_text}); lanes: {lanes}",
                self.accepted, self.total
            );
            if self.status != "ok" {
                line.push_str(&format!("; status {}", self.status));
                if !self.error_category.is_empty() {
                    line.push_str(&format!(" ({})", self.error_category));
                }
            }
            if !self.notes.is_empty() {
                line.push_str("; notes: ");
                line.push_str(&self.notes.join("; "));
            }
            line
        }
    }

    fn error_outcome(category: &str) -> (String, String) {
        match category {
            CATEGORY_CREDITS => (PAYMENT_REQUIRED.to_string(), DETAIL_CREDITS.to_string()),
            CATEGORY_NOT_CONNECTED => (ERROR.to_string(), DETAIL_NOT_CONNECTED.to_string()),
            CATEGORY_UNAVAILABLE => (ERROR.to_string(), DETAIL_UNAVAILABLE.to_string()),
            CATEGORY_GENERATED => (ERROR.to_string(), DETAIL_GENERATED.to_string()),
            _ => (ERROR.to_string(), DETAIL_ERROR.to_string()),
        }
    }

    fn log(msg: &str) {
        log_source("x", msg);
    }

    fn expand_home(path: &str) -> PathBuf {
        if let Some(rest) = path.strip_prefix("~/") {
            if let Ok(home) = std::env::var("HOME") {
                return PathBuf::from(home).join(rest);
            }
        }
        PathBuf::from(path)
    }

    fn real_path(path: &Path) -> PathBuf {
        std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
    }

    fn protected_roots() -> Vec<PathBuf> {
        let mut roots: Vec<PathBuf> = Vec::new();
        for var in ["LAST30DAYS_CONFIG_DIR", "CONFIG_DIR"] {
            if let Ok(v) = std::env::var(var) {
                if !v.is_empty() {
                    roots.push(PathBuf::from(v));
                }
            }
        }
        for store in CREDENTIAL_STORES {
            roots.push(expand_home(store));
        }
        roots.into_iter().map(|p| real_path(&p)).collect()
    }

    fn inside_protected(real: &Path) -> bool {
        for root in protected_roots() {
            if real == root || real.starts_with(&root) {
                return true;
            }
        }
        false
    }

    fn normalize_topic(value: &str) -> String {
        let cleaned = Regex::new(r"[\x00-\x1f\x7f-\x9f]")
            .map(|r| r.replace_all(value, "").to_string())
            .unwrap_or_else(|_| value.to_string());
        let trimmed = cleaned.trim_matches(|c| "\"'“”‘’ \t".contains(c)).to_lowercase();
        trimmed.split_whitespace().collect::<Vec<_>>().join(" ")
    }

    fn parse_day_str(value: Option<&Value>) -> Option<(i32, u32, u32)> {
        let s = value?.as_str()?.trim();
        let head: String = s.chars().take(10).collect();
        parse_ymd(&head)
    }

    fn category(raw: &str) -> String {
        let cleaned = Regex::new(r"[\x00-\x1f\x7f-\x9f]")
            .map(|r| r.replace_all(raw, "").to_string())
            .unwrap_or_else(|_| raw.to_string())
            .trim()
            .to_lowercase();
        if cleaned.is_empty() {
            return String::new();
        }
        let token = cleaned.split_whitespace().next().unwrap_or("");
        let filtered: String = token
            .chars()
            .filter(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == '-')
            .collect();
        filtered.chars().take(40).collect()
    }

    fn clean_text(value: &str) -> String {
        let text = value.replace("\r\n", "\n").replace('\r', "\n");
        let controls = Regex::new(r"[\x00-\x08\x0b-\x1f\x7f-\x9f]")
            .map(|r| r.replace_all(&text, "").to_string())
            .unwrap_or(text);
        controls.replace("](", "]\\(").replace("<!--", "<! --")
    }

    fn to_int(value: Option<&Value>) -> i64 {
        match value {
            None | Some(Value::Null) | Some(Value::Bool(_)) => 0,
            Some(Value::Number(n)) => n.as_i64().unwrap_or(0).max(0),
            Some(Value::String(s)) => s.trim().parse::<i64>().unwrap_or(0).max(0),
            _ => 0,
        }
    }

    fn post_id(value: Option<&Value>) -> String {
        let candidate = match value {
            None | Some(Value::Null) | Some(Value::Bool(_)) => return String::new(),
            Some(Value::Number(n)) => n
                .as_i64()
                .map(|v| v.to_string())
                .or_else(|| n.as_u64().map(|v| v.to_string()))
                .unwrap_or_default(),
            Some(Value::String(s)) => s.trim().to_string(),
            _ => return String::new(),
        };
        if candidate.is_empty()
            || candidate.len() > MAX_ID_DIGITS
            || !candidate.chars().all(|c| c.is_ascii_digit())
        {
            return String::new();
        }
        candidate
    }

    fn handle(value: Option<&Value>) -> String {
        let s = match value {
            Some(Value::String(s)) => s,
            _ => return String::new(),
        };
        if Regex::new(r"[\x00-\x1f\x7f-\x9f]").map(|r| r.is_match(s)).unwrap_or(false) {
            return String::new();
        }
        let h = clean_handle(s);
        if h.is_empty() || PLACEHOLDER_HANDLES.contains(&h.to_lowercase().as_str()) {
            return String::new();
        }
        h
    }

    fn clean_handles(value: Option<&Value>) -> Option<Vec<String>> {
        let arr = value?.as_array()?;
        let mut cleaned: Vec<String> = Vec::new();
        for raw in arr {
            let h = handle(Some(raw));
            if h.is_empty() {
                return None;
            }
            let lower = h.to_lowercase();
            if !cleaned.contains(&lower) {
                cleaned.push(lower);
            }
        }
        Some(cleaned)
    }

    fn generated_in_future(value: Option<&Value>) -> bool {
        let s = match value.and_then(Value::as_str) {
            Some(s) => s,
            None => return false,
        };
        match parse_iso_to_epoch(s) {
            Some(stamp) => stamp - now_epoch_secs() > FUTURE_SKEW_SECONDS,
            None => false,
        }
    }

    fn snowflake_floor_days() -> i64 {
        days_from_civil(2010, 11, 4)
    }

    pub fn read(
        path: &str,
        window: (&str, &str),
        topic: &str,
        handles: Option<&[String]>,
        related: Option<&[String]>,
    ) -> Result<Envelope, EnvelopeContractError> {
        let raw_path = path.to_string();
        let fail_path = raw_path.clone();
        let fail = |what: &str| EnvelopeContractError {
            message: format!("--x-posts file {fail_path} {what}. {REMEDY}"),
        };
        let real = real_path(Path::new(path));
        let meta = std::fs::metadata(&real).map_err(|e| {
            fail(&format!("cannot be read ({})", error_kind_name(&e)))
        })?;
        if !meta.is_file() {
            return Err(fail("is not a regular file"));
        }
        let suffix = real
            .extension()
            .and_then(|e| e.to_str())
            .map(|s| format!(".{}", s.to_lowercase()))
            .unwrap_or_default();
        if suffix != ".json" {
            return Err(fail("must be a .json file"));
        }
        if inside_protected(&real) {
            return Err(fail("is inside a configuration or credential directory"));
        }
        if meta.len() > MAX_BYTES {
            return Err(fail(&format!("exceeds the {} MiB limit", MAX_BYTES / (1024 * 1024))));
        }
        let data = std::fs::read(&real).map_err(|e| {
            fail(&format!("cannot be read ({})", error_kind_name(&e)))
        })?;
        let digest = sum_sha256(&data);
        let text = std::str::from_utf8(&data)
            .map_err(|_| fail("is not valid UTF-8"))?
            .to_string();
        let payload: Value = serde_json::from_str(&text).map_err(|_| fail("is not valid JSON"))?;
        let payload_obj = payload
            .as_object()
            .ok_or_else(|| fail("must be a JSON object"))?;
        if payload_obj.get("schema").and_then(Value::as_str) != Some(SCHEMA) {
            return Err(fail("has a missing or unsupported \"schema\" field"));
        }
        let mut status = match payload_obj.get("status").and_then(Value::as_str) {
            Some(s) if STATUSES.contains(&s) => s.to_string(),
            _ => return Err(fail("has a \"status\" field that is not ok, partial, or error")),
        };
        let generated_at = payload_obj.get("generated_at").and_then(Value::as_str);
        let generated_ok = match generated_at.and_then(parse_iso_to_epoch) {
            Some(ts) => (now_epoch_secs() - ts).abs() <= MAX_AGE_SECONDS,
            None => false,
        };
        if !generated_ok {
            return Err(fail(&format!(
                "has a \"generated_at\" field that is missing, malformed, or older than {} hours",
                MAX_AGE_SECONDS / 3600
            )));
        }
        if generated_in_future(payload_obj.get("generated_at")) {
            return Err(fail("has a \"generated_at\" field in the future"));
        }
        let payload_topic = payload_obj
            .get("topic")
            .and_then(Value::as_str)
            .unwrap_or("");
        if normalize_topic(payload_topic) != normalize_topic(topic)
            || normalize_topic(topic).is_empty()
        {
            return Err(fail("has a \"topic\" field that does not match this run's topic"));
        }
        let (from_date, to_date) = window;
        let window_raw = payload_obj
            .get("window")
            .and_then(Value::as_object)
            .ok_or_else(|| fail("has a missing or malformed \"window\" field"))?;
        let window_from = parse_day_str(window_raw.get("from"))
            .ok_or_else(|| fail("has a \"window\" field without valid from/to dates"))?;
        let window_to = parse_day_str(window_raw.get("to"))
            .ok_or_else(|| fail("has a \"window\" field without valid from/to dates"))?;
        let engine_from = parse_day_str(Some(&Value::String(from_date.to_string())))
            .unwrap_or((1, 1, 1));
        let engine_to = parse_day_str(Some(&Value::String(to_date.to_string())))
            .unwrap_or((9999, 12, 31));
        let wf = days_from_civil(window_from.0, window_from.1, window_from.2);
        let wt = days_from_civil(window_to.0, window_to.1, window_to.2);
        let ef = days_from_civil(engine_from.0, engine_from.1, engine_from.2);
        let et = days_from_civil(engine_to.0, engine_to.1, engine_to.2);
        if wt < ef {
            return Err(fail("has a \"window\" that ends before the research window starts"));
        }
        let mut warnings: Vec<String> = Vec::new();
        if wf > ef || wt < et {
            warnings.push(format!(
                "host-fetched X window {}-{:02}-{:02}..{}-{:02}-{:02} is narrower than the research window {from_date}..{to_date}; the research window is authoritative",
                window_from.0, window_from.1, window_from.2, window_to.0, window_to.1, window_to.2
            ));
        }
        let provider_raw = payload_obj
            .get("provider")
            .map(value_to_plain_string)
            .unwrap_or_default();
        let provider_clean = Regex::new(r"[\x00-\x1f\x7f-\x9f]")
            .map(|r| r.replace_all(&provider_raw, "").to_string())
            .unwrap_or(provider_raw);
        let provider: String = provider_clean.chars().take(64).collect::<String>().trim().to_string();
        let error_raw_opt = payload_obj.get("error");
        if let Some(v) = error_raw_opt {
            if !v.is_null() && !v.is_string() {
                return Err(fail("has an \"error\" field that is not a string"));
            }
        }
        let error_raw = error_raw_opt.and_then(Value::as_str).unwrap_or("");
        if error_raw.contains('\n') || error_raw.contains('\r') {
            return Err(fail("has an \"error\" field that is not a single line"));
        }
        let error_category = category(error_raw);
        if !error_raw.is_empty() && is_debug() {
            let clean_err: String = Regex::new(r"[\x00-\x1f\x7f-\x9f]")
                .map(|r| r.replace_all(error_raw, "").to_string())
                .unwrap_or_else(|_| error_raw.to_string());
            log(&format!(
                "envelope error text (debug only): {}",
                truncate_chars(&clean_err, 500)
            ));
        }
        let calls_raw = payload_obj
            .get("calls")
            .and_then(Value::as_array)
            .ok_or_else(|| fail("has a \"calls\" field that is not a list"))?;
        if calls_raw.len() > MAX_CALLS {
            return Err(fail(&format!(
                "has more than {MAX_CALLS} entries in \"calls\""
            )));
        }
        if calls_raw.is_empty() && status == "ok" {
            return Err(fail("has an empty \"calls\" list with status ok"));
        }
        let handles_vec: Vec<Value> = handles
            .map(|hs| -> Vec<Value> {
                hs.iter().cloned().map(Value::String).collect()
            })
            .unwrap_or_default();
        let related_vec: Vec<Value> = related
            .map(|hs| -> Vec<Value> {
                hs.iter().cloned().map(Value::String).collect()
            })
            .unwrap_or_default();
        let allowed_base: HashSet<String> = clean_handles(Some(&Value::Array(handles_vec)))
            .unwrap_or_default()
            .into_iter()
            .collect();
        let related_set: HashSet<String> = clean_handles(Some(&Value::Array(related_vec)))
            .unwrap_or_default()
            .into_iter()
            .collect();
        let mut allowed = allowed_base;
        for h in &related_set {
            allowed.insert(h.clone());
        }
        let mut counters: BTreeMap<String, usize> =
            COUNTERS.iter().map(|c| ((*c).to_string(), 0usize)).collect();
        let mut lane_counts: BTreeMap<String, usize> =
            LANES.iter().map(|l| ((*l).to_string(), 0usize)).collect();
        let mut notes: Vec<String> = Vec::new();
        let mut call_lanes: Vec<String> = Vec::new();
        let mut topic_items: Vec<Value> = Vec::new();
        let mut lane_calls: Vec<EnvelopeCall> = Vec::new();
        let mut seen_ids: HashSet<String> = HashSet::new();
        let mut kept_ids: Vec<String> = Vec::new();
        let mut total = 0usize;
        let now_plus_ms = (now_epoch_secs() + 86400) * 1000;
        for (index, call) in calls_raw.iter().enumerate() {
            let call_obj = call
                .as_object()
                .ok_or_else(|| fail(&format!("has a call {} that is not an object", index + 1)))?;
            let posts = call_obj
                .get("posts")
                .and_then(Value::as_array)
                .ok_or_else(|| fail(&format!(
                    "has a call {} whose \"posts\" is not a list of objects",
                    index + 1
                )))?;
            if posts.iter().any(|row| !row.is_object()) {
                return Err(fail(&format!(
                    "has a call {} whose \"posts\" is not a list of objects",
                    index + 1
                )));
            }
            if posts.len() > MAX_ROWS_PER_CALL {
                return Err(fail(&format!(
                    "has a call {} with more than {MAX_ROWS_PER_CALL} rows",
                    index + 1
                )));
            }
            total += posts.len();
            if total > MAX_ROWS_TOTAL {
                return Err(fail(&format!(
                    "has more than {MAX_ROWS_TOTAL} rows in total"
                )));
            }
            let lane_raw = call_obj.get("lane").and_then(Value::as_str);
            let mut lane = lane_raw.unwrap_or("").trim().to_lowercase();
            let mut call_handles: Vec<String> = Vec::new();
            let lane_id = call_obj.get("lane");
            if !LANES.contains(&lane.as_str()) {
                if lane_id.is_some() && !lane_id.map(|v| v.is_null()).unwrap_or(true) {
                    increment(&mut counters, "lane-mismatch");
                    notes.push(format!("call {}: unknown lane served as topic", index + 1));
                }
                lane = "topic".to_string();
            } else if lane != "topic" {
                let cleaned = clean_handles(call_obj.get("handles"));
                let mut valid = match &cleaned {
                    Some(ch) => !ch.is_empty() && ch.iter().all(|h| allowed.contains(h)),
                    None => false,
                };
                if valid && lane == "related" {
                    if let Some(ch) = &cleaned {
                        valid = ch.iter().all(|h| related_set.contains(h));
                    }
                }
                if !valid {
                    increment(&mut counters, "lane-mismatch");
                    notes.push(format!(
                        "call {}: {} lane served as topic (handles are not in --x-handle/--x-related)",
                        index + 1,
                        lane
                    ));
                    lane = "topic".to_string();
                } else {
                    call_handles = cleaned.unwrap_or_default();
                }
            }
            call_lanes.push(lane.clone());
            let mut kept: Vec<Value> = Vec::new();
            for row in posts {
                let item = ingest_row(
                    row,
                    topic,
                    from_date,
                    to_date,
                    now_plus_ms,
                    &mut seen_ids,
                    &mut counters,
                );
                let item = match item {
                    Some(it) => it,
                    None => continue,
                };
                let author = val_str(&item, "author_handle").to_lowercase();
                if lane == "from" || lane == "related" {
                    if !call_handles.contains(&author) {
                        increment(&mut counters, "lane-mismatch");
                        seen_ids.remove(&val_str(&item, "post_id"));
                        continue;
                    }
                } else if lane == "mention" {
                    let own = call_handles.iter().any(|h| {
                        is_own_post(&val_str(&item, "url"), h)
                    });
                    if call_handles.contains(&author) || own {
                        increment(&mut counters, "lane-mismatch");
                        seen_ids.remove(&val_str(&item, "post_id"));
                        continue;
                    }
                }
                kept_ids.push(val_str(&item, "post_id"));
                kept.push(item);
            }
            if let Some(slot) = lane_counts.get_mut(&lane) {
                *slot += kept.len();
            }
            if lane == "topic" {
                topic_items.extend(kept);
            } else {
                lane_calls.push(EnvelopeCall {
                    index: index + 1,
                    lane,
                    handles: call_handles,
                    posts: kept,
                });
            }
        }
        let mut accepted = kept_ids.len();
        if status == "error" {
            topic_items.clear();
            lane_calls.clear();
            for slot in lane_counts.values_mut() {
                *slot = 0;
            }
            accepted = 0;
        } else if !kept_ids.is_empty() && looks_generated(&kept_ids) {
            status = "error".to_string();
            let error_category = CATEGORY_GENERATED.to_string();
            topic_items.clear();
            lane_calls.clear();
            for slot in lane_counts.values_mut() {
                *slot = 0;
            }
            accepted = 0;
            notes.push("id sequence looks generated; envelope rejected".to_string());
            let window_tuple = (
                format!("{}-{:02}-{:02}", window_from.0, window_from.1, window_from.2),
                format!("{}-{:02}-{:02}", window_to.0, window_to.1, window_to.2),
            );
            let envelope = Envelope {
                path: raw_path,
                sha256: digest,
                status,
                error_category,
                provider,
                window: window_tuple,
                topic_items,
                lane_calls,
                counters,
                accepted,
                total,
                lane_counts,
                call_lanes,
                warnings,
                notes,
                topic_served: Mutex::new(false),
                lanes_served: Mutex::new(false),
            };
            log(&envelope.receipt());
            for warning in &envelope.warnings {
                log(warning);
            }
            return Ok(envelope);
        }
        let mut position = 1usize;
        for item in topic_items.iter_mut() {
            if let Value::Object(map) = item {
                map.insert(
                    "id".to_string(),
                    Value::String(format!("{ID_PREFIX}{position}")),
                );
            }
            position += 1;
        }
        for call in lane_calls.iter_mut() {
            for item in call.posts.iter_mut() {
                if let Value::Object(map) = item {
                    map.insert(
                        "id".to_string(),
                        Value::String(format!("{ID_PREFIX}{position}")),
                    );
                }
                position += 1;
            }
        }
        let window_tuple = (
            format!("{}-{:02}-{:02}", window_from.0, window_from.1, window_from.2),
            format!("{}-{:02}-{:02}", window_to.0, window_to.1, window_to.2),
        );
        let envelope = Envelope {
            path: raw_path,
            sha256: digest,
            status,
            error_category,
            provider,
            window: window_tuple,
            topic_items,
            lane_calls,
            counters,
            accepted,
            total,
            lane_counts,
            call_lanes,
            warnings,
            notes,
            topic_served: Mutex::new(false),
            lanes_served: Mutex::new(false),
        };
        log(&envelope.receipt());
        for warning in &envelope.warnings {
            log(warning);
        }
        Ok(envelope)
    }

    fn increment(counters: &mut BTreeMap<String, usize>, key: &str) {
        if let Some(slot) = counters.get_mut(key) {
            *slot += 1;
        }
    }

    fn error_kind_name(e: &std::io::Error) -> &'static str {
        if e.kind() == std::io::ErrorKind::NotFound {
            "FileNotFoundError"
        } else if e.kind() == std::io::ErrorKind::PermissionDenied {
            "PermissionError"
        } else {
            "OSError"
        }
    }

    fn ingest_row(
        row: &Value,
        topic: &str,
        from_date: &str,
        to_date: &str,
        now_plus_ms: i64,
        seen_ids: &mut HashSet<String>,
        counters: &mut BTreeMap<String, usize>,
    ) -> Option<Value> {
        let row_obj = row.as_object()?;
        if row_obj.keys().any(|k| !ROW_FIELDS.contains(&k.as_str())) {
            increment(counters, "extra-fields");
        }
        let pid = post_id(row_obj.get("id"));
        let text_raw = row_obj.get("text").and_then(Value::as_str);
        let clean = text_raw.map(clean_text).unwrap_or_default();
        if pid.is_empty() || clean.trim().is_empty() {
            increment(counters, "missing-id-text");
            return None;
        }
        let mut text = clean.trim().to_string();
        if text.chars().count() > MAX_TEXT_CHARS {
            text = text.chars().take(MAX_TEXT_CHARS).collect();
            increment(counters, "truncated");
        }
        let decoded_ms = decode_snowflake_ms(&pid);
        let floor_ms = snowflake_floor_days() * 86400 * 1000;
        let decoded_ms = match decoded_ms {
            Some(ms) if ms >= floor_ms && ms <= now_plus_ms => ms,
            _ => {
                increment(counters, "out-of-window");
                return None;
            }
        };
        let snowflake_day = format_ymd_from_epoch(decoded_ms.div_euclid(1000));
        if let Some(created_raw) = row_obj.get("created_at").and_then(Value::as_str) {
            if !created_raw.trim().is_empty() {
                if let Some(created_epoch) = parse_iso_to_epoch(created_raw) {
                    let created_day = format_ymd_from_epoch(created_epoch);
                    let diff = (days_from_ymd_str(&created_day) - days_from_ymd_str(&snowflake_day)).abs();
                    if diff > 1 {
                        increment(counters, "date-mismatch");
                        return None;
                    }
                }
            }
        }
        let day = snowflake_day;
        if (!from_date.is_empty() && day.as_str() < from_date)
            || (!to_date.is_empty() && day.as_str() > to_date)
        {
            increment(counters, "out-of-window");
            return None;
        }
        if seen_ids.contains(&pid) {
            increment(counters, "duplicate");
            return None;
        }
        seen_ids.insert(pid.clone());
        let mut handle_val = handle(row_obj.get("author_handle"));
        if let Some(url_raw) = row_obj.get("url").and_then(Value::as_str) {
            if !url_raw.trim().is_empty() {
                let status_re = Regex::new(
                    r"(?i)^https?://(?:www\.|mobile\.)?(?:x\.com|twitter\.com)/(?P<handle>[A-Za-z0-9_]{1,15})/status(?:es)?/(?P<id>\d+)",
                );
                let mut consistent = false;
                if let Ok(re) = status_re {
                    if let Some(caps) = re.captures(url_raw.trim()) {
                        let url_handle = caps
                            .name("handle")
                            .map(|m| m.as_str().to_lowercase())
                            .unwrap_or_default();
                        let url_id = caps.name("id").map(|m| m.as_str()).unwrap_or("");
                        consistent = url_id == pid
                            && (url_handle == "i"
                                || handle_val.is_empty()
                                || url_handle == handle_val.to_lowercase());
                    }
                }
                if !consistent {
                    increment(counters, "handle-mismatch");
                    handle_val = String::new();
                }
            }
        }
        let url = if !handle_val.is_empty() {
            format!("https://x.com/{handle_val}/status/{pid}")
        } else {
            increment(counters, "uncitable");
            format!("https://x.com/i/status/{pid}")
        };
        let relevance = if topic.is_empty() {
            0.5
        } else {
            token_overlap_relevance(topic, &text, &[])
        };
        let mentions = leading_mentions(&text);
        Some(json!({
            "id": "",
            "text": text,
            "url": url,
            "author_handle": handle_val,
            "date": day,
            "engagement": {
                "likes": to_int(row_obj.get("likes")),
                "reposts": to_int(row_obj.get("reposts")),
                "replies": to_int(row_obj.get("replies")),
                "quotes": to_int(row_obj.get("quotes"))
            },
            "mentioned_handles": mentions,
            "why_relevant": "",
            "relevance": relevance,
            "post_id": pid
        }))
    }

    fn days_from_ymd_str(s: &str) -> i64 {
        parse_ymd(s)
            .map(|(y, m, d)| days_from_civil(y, m, d))
            .unwrap_or(0)
    }

    pub fn schema_version() -> &'static str {
        SCHEMA
    }

    pub fn empty_counters() -> Map<String, Value> {
        COUNTERS
            .iter()
            .map(|c| ((*c).to_string(), json!(0usize)))
            .collect()
    }
}

// ---------------------------------------------------------------------------
// xquik.py
// ---------------------------------------------------------------------------
pub mod xquik {
    use super::support::*;
    use super::x_api::is_own_post;
    use regex::Regex;
    use serde_json::{json, Value};
    use std::collections::HashSet;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Mutex, OnceLock};

    const BASE_URL: &str = "https://xquik.com/api/v1";

    struct ProbeCache {
        set: bool,
        value: Option<bool>,
        reason: String,
    }

    fn probe_cache() -> &'static Mutex<ProbeCache> {
        static CACHE: OnceLock<Mutex<ProbeCache>> = OnceLock::new();
        CACHE.get_or_init(|| {
            Mutex::new(ProbeCache { set: false, value: None, reason: String::new() })
        })
    }

    fn log(msg: &str) {
        log_source("Xquik", msg);
    }

    pub fn depth_config(depth: &str) -> (usize, usize) {
        match depth {
            "quick" => (10, 1),
            "deep" => (40, 3),
            _ => (20, 2),
        }
    }

    fn extract_core_subject(topic: &str) -> String {
        extract_core_subject_noise(topic, None, Some(5), true)
    }

    pub fn expand_xquik_queries(topic: &str, depth: &str) -> Vec<String> {
        let mut core = extract_core_subject(topic);
        let topic_clean = topic.trim().to_string();
        if core.split_whitespace().count() <= 1
            && topic_clean.split_whitespace().count() > 1
            && core.to_lowercase() != topic_clean.to_lowercase()
        {
            core = topic_clean.clone();
        }
        let mut queries = vec![core.clone()];
        if topic.trim().to_lowercase() != core.trim().to_lowercase() {
            queries.push(topic.trim().to_string());
        }
        if queries.len() < 3 {
            let compounds = extract_compound_terms(topic);
            if !compounds.is_empty() {
                let or_parts = compounds
                    .iter()
                    .take(3)
                    .map(|t| format!("\"{t}\""))
                    .collect::<Vec<_>>()
                    .join(" OR ");
                queries.push(format!("({or_parts})"));
            }
        }
        let (_, cap) = depth_config(depth);
        queries.truncate(cap);
        queries
    }

    pub fn search_xquik(
        topic: &str,
        from_date: &str,
        to_date: &str,
        depth: &str,
        token: &str,
        deadline: Option<f64>,
        cancel: Option<&AtomicBool>,
    ) -> Value {
        if token.is_empty() {
            return json!({"items": [], "error": "No XQUIK_API_KEY configured"});
        }
        let (limit, _) = depth_config(depth);
        let queries = expand_xquik_queries(topic, depth);
        let mut all_items: Vec<Value> = Vec::new();
        let mut seen_ids: HashSet<String> = HashSet::new();
        for query_text in &queries {
            let cancelled = cancel.map(|c| c.load(Ordering::SeqCst)).unwrap_or(false);
            if cancelled || deadline.map(|dl| monotonic_secs() >= dl).unwrap_or(false) {
                log("chain deadline reached; skipping remaining queries");
                return json!({
                    "items": all_items,
                    "error": "Xquik research cancelled or timed out"
                });
            }
            let q = format!("{query_text} since:{from_date} until:{to_date}");
            let (items, auth_error) = execute_search(
                &q,
                limit,
                token,
                query_text,
                "XQ",
                &mut seen_ids,
                query_text,
                all_items.len(),
                deadline,
                None,
                cancel,
            );
            if let Some(err) = auth_error {
                return json!({"items": [], "error": err});
            }
            all_items.extend(items);
        }
        let cancelled = cancel.map(|c| c.load(Ordering::SeqCst)).unwrap_or(false);
        if cancelled || deadline.map(|dl| monotonic_secs() >= dl).unwrap_or(false) {
            return json!({
                "items": all_items,
                "error": "Xquik research cancelled or timed out"
            });
        }
        json!({"items": all_items})
    }

    fn execute_search(
        q: &str,
        limit: usize,
        token: &str,
        label: &str,
        id_prefix: &str,
        seen_ids: &mut HashSet<String>,
        relevance_query: &str,
        index_offset: usize,
        deadline_monotonic: Option<f64>,
        mut failure_out: Option<&mut Vec<String>>,
        cancel: Option<&AtomicBool>,
    ) -> (Vec<Value>, Option<String>) {
        let full_url = format!(
            "{BASE_URL}/x/tweets/search?q={}&queryType=Top&limit={limit}",
            url_encode(q)
        );
        log(&format!("Searching: {label}"));
        if cancel.map(|c| c.load(Ordering::SeqCst)).unwrap_or(false) {
            return (Vec::new(), Some("Xquik research cancelled or timed out".to_string()));
        }
        let mut timeout = 30u64;
        if let Some(dl) = deadline_monotonic {
            let rem = dl - monotonic_secs();
            if rem <= 0.0 {
                return (Vec::new(), Some("Xquik research cancelled or timed out".to_string()));
            }
            timeout = timeout.min(rem.max(1.0) as u64);
        }
        let headers = vec![("X-Api-Key".to_string(), token.to_string())];
        let response = match http_get_json(&full_url, &[], &headers, timeout.max(1), 2) {
            Ok(r) => r,
            Err(exc) => {
                let status = exc.status_code;
                if status == Some(402) {
                    return (Vec::new(), Some("Xquik key unpaid: payment required (402)".to_string()));
                }
                if status == Some(401) || status == Some(403) {
                    return (
                        Vec::new(),
                        Some(format!("Xquik auth failed ({})", status.unwrap_or(401))),
                    );
                }
                log(&format!("HTTP error for '{label}': {}", exc.message));
                if let Some(f) = failure_out.as_deref_mut() {
                    f.push(format!("Xquik HTTP error for '{label}': {}", exc.message));
                }
                return (Vec::new(), None);
            }
        };
        let tweets_value = response.get("tweets").cloned().unwrap_or(Value::Null);
        let tweets_array = tweets_value.as_array().cloned();
        let tweets = match tweets_array {
            Some(t) => t,
            None => {
                if let Some(f) = failure_out.as_deref_mut() {
                    f.push(format!(
                        "Xquik returned no tweets array for '{label}' (got {})",
                        value_type_name(&tweets_value)
                    ));
                }
                return (Vec::new(), None);
            }
        };
        let mut items: Vec<Value> = Vec::new();
        for tweet in &tweets {
            if !tweet.is_object() {
                continue;
            }
            let tweet_id = val_str(tweet, "id");
            if seen_ids.contains(&tweet_id) {
                continue;
            }
            seen_ids.insert(tweet_id);
            if let Some(item) = parse_tweet(
                tweet,
                index_offset + items.len(),
                relevance_query,
                id_prefix,
            ) {
                items.push(item);
            }
        }
        (items, None)
    }

    fn value_type_name(value: &Value) -> &'static str {
        match value {
            Value::Null => "NoneType",
            Value::Bool(_) => "bool",
            Value::Number(_) => "int",
            Value::String(_) => "str",
            Value::Array(_) => "list",
            Value::Object(_) => "dict",
        }
    }

    pub fn search_handles(
        handles: &[String],
        topic: &str,
        from_date: &str,
        to_date: &str,
        count_per: usize,
        token: &str,
        failure_out: Option<&mut Vec<String>>,
        deadline: Option<f64>,
        cancel: Option<&AtomicBool>,
    ) -> Vec<Value> {
        if token.is_empty() || handles.is_empty() {
            return Vec::new();
        }
        let mut items: Vec<Value> = Vec::new();
        let mut seen_ids: HashSet<String> = HashSet::new();
        let mut failure_out = failure_out;
        for raw in handles {
            let cancelled = cancel.map(|c| c.load(Ordering::SeqCst)).unwrap_or(false);
            if cancelled || deadline.map(|dl| monotonic_secs() >= dl).unwrap_or(false) {
                if let Some(f) = failure_out.as_deref_mut() {
                    f.push("Xquik research cancelled or timed out".to_string());
                }
                break;
            }
            let handle = raw.trim_start_matches('@').trim().to_string();
            if handle.is_empty() {
                continue;
            }
            let q = format!("from:{handle} since:{from_date} until:{to_date}");
            let (got, auth_error) = execute_search(
                &q,
                count_per,
                token,
                &format!("from:{handle}"),
                "XF",
                &mut seen_ids,
                topic,
                items.len(),
                deadline,
                failure_out.as_deref_mut(),
                cancel,
            );
            if let Some(err) = auth_error {
                if let Some(f) = failure_out.as_deref_mut() {
                    f.push(err);
                }
                break;
            }
            items.extend(got);
        }
        items
    }

    pub fn search_mentions(
        handles: &[String],
        from_date: &str,
        to_date: &str,
        topic: &str,
        count_per: usize,
        token: &str,
        failure_out: Option<&mut Vec<String>>,
        deadline: Option<f64>,
        cancel: Option<&AtomicBool>,
    ) -> Vec<Value> {
        if token.is_empty() || handles.is_empty() {
            return Vec::new();
        }
        let mut items: Vec<Value> = Vec::new();
        let mut seen_ids: HashSet<String> = HashSet::new();
        let mut failure_out = failure_out;
        for raw in handles {
            let cancelled = cancel.map(|c| c.load(Ordering::SeqCst)).unwrap_or(false);
            if cancelled || deadline.map(|dl| monotonic_secs() >= dl).unwrap_or(false) {
                if let Some(f) = failure_out.as_deref_mut() {
                    f.push("Xquik research cancelled or timed out".to_string());
                }
                break;
            }
            let handle = raw.trim_start_matches('@').trim().to_string();
            if handle.is_empty() {
                continue;
            }
            let q = format!("@{handle} since:{from_date} until:{to_date}");
            let (got, auth_error) = execute_search(
                &q,
                count_per,
                token,
                &format!("@{handle}"),
                "XA",
                &mut seen_ids,
                topic,
                items.len(),
                deadline,
                failure_out.as_deref_mut(),
                cancel,
            );
            if let Some(err) = auth_error {
                if let Some(f) = failure_out.as_deref_mut() {
                    f.push(err);
                }
                break;
            }
            for it in got {
                if !is_own_post(&val_str(&it, "url"), &handle) {
                    items.push(it);
                }
            }
        }
        items
    }

    fn set_probe(set: bool, value: Option<bool>, reason: &str) {
        if let Ok(mut cache) = probe_cache().lock() {
            cache.set = set;
            cache.value = value;
            cache.reason = reason.to_string();
        }
    }

    pub fn probe_works(token: &str, timeout: u64) -> Option<bool> {
        if let Ok(cache) = probe_cache().lock() {
            if cache.set {
                return cache.value;
            }
        }
        if token.is_empty() {
            set_probe(true, Some(false), "no XQUIK_API_KEY configured");
            return Some(false);
        }
        let since = format_ymd_from_epoch(now_epoch_secs() - 30 * 86400);
        let q = format!("from:x since:{since}");
        let full_url = format!(
            "{BASE_URL}/x/tweets/search?q={}&queryType=Top&limit=1",
            url_encode(&q)
        );
        let headers = vec![("X-Api-Key".to_string(), token.to_string())];
        match http_get_json(&full_url, &[], &headers, timeout.max(1), 0) {
            Ok(_) => {
                set_probe(true, Some(true), "ok");
                Some(true)
            }
            Err(exc) => {
                let status = exc.status_code;
                match status {
                    Some(402) => {
                        set_probe(true, Some(false), "xquik key unpaid: payment required (402)");
                        Some(false)
                    }
                    Some(401) | Some(403) => {
                        set_probe(
                            true,
                            Some(false),
                            &format!("xquik auth failed ({})", status.unwrap_or(401)),
                        );
                        Some(false)
                    }
                    _ => {
                        let reason = match status {
                            Some(s) => format!("xquik probe inconclusive ({s})"),
                            None => format!("xquik probe inconclusive ({})", exc.kind),
                        };
                        set_probe(true, None, &reason);
                        None
                    }
                }
            }
        }
    }

    pub fn probe_reason() -> String {
        match probe_cache().lock() {
            Ok(cache) => cache.reason.clone(),
            Err(_) => String::new(),
        }
    }

    pub fn search_and_enrich(
        topic: &str,
        from_date: &str,
        to_date: &str,
        depth: &str,
        token: &str,
    ) -> Value {
        search_xquik(topic, from_date, to_date, depth, token, None, None)
    }

    pub fn parse_xquik_response(response: &Value) -> Vec<Value> {
        response.get("items").and_then(Value::as_array).cloned().unwrap_or_default()
    }

    pub fn parse_tweet(tweet: &Value, index: usize, query: &str, id_prefix: &str) -> Option<Value> {
        let author = tweet.get("author").and_then(Value::as_object);
        let username = author
            .and_then(|a| a.get("username"))
            .map(value_to_plain_string)
            .unwrap_or_default()
            .trim_start_matches('@')
            .to_string();
        let tweet_id = val_str(tweet, "id");
        let url = if !username.is_empty() && !tweet_id.is_empty() {
            format!("https://x.com/{username}/status/{tweet_id}")
        } else {
            return None;
        };
        let created_at = val_str(tweet, "createdAt");
        let date = parse_xquik_date(&created_at);
        let raw_text = val_str(tweet, "text");
        let text: String = raw_text.trim().chars().take(500).collect();
        let mentioned_handles = leading_mentions(&text);
        let engagement = json!({
            "likes": safe_int_value(tweet.get("likeCount")),
            "reposts": safe_int_value(tweet.get("retweetCount")),
            "replies": safe_int_value(tweet.get("replyCount")),
            "quotes": safe_int_value(tweet.get("quoteCount")),
            "views": safe_int_value(tweet.get("viewCount")),
            "bookmarks": safe_int_value(tweet.get("bookmarkCount"))
        });
        let relevance = if query.is_empty() {
            0.7
        } else {
            token_overlap_relevance(query, &text, &[])
        };
        Some(json!({
            "id": format!("{id_prefix}{}", index + 1),
            "text": text,
            "url": url,
            "author_handle": username,
            "date": date,
            "engagement": engagement,
            "mentioned_handles": mentioned_handles,
            "relevance": relevance,
            "why_relevant": ""
        }))
    }

    fn parse_xquik_date(created_at: &str) -> Option<String> {
        if created_at.is_empty() {
            return None;
        }
        if created_at.len() > 10 && created_at.as_bytes().get(10) == Some(&b'T') {
            return parse_iso_to_epoch(created_at).map(format_ymd_from_epoch);
        }
        let re = Regex::new(r"([A-Z][a-z]{2})\s+(\d{1,2})\s+\d{2}:\d{2}:\d{2}\s+[+-]?\d{3,4}\s+(\d{4})").ok()?;
        let caps = re.captures(created_at)?;
        let mon_str = caps.get(1)?.as_str();
        let day: u32 = caps.get(2)?.as_str().parse().ok()?;
        let year: i32 = caps.get(3)?.as_str().parse().ok()?;
        let month = match mon_str {
            "Jan" => 1, "Feb" => 2, "Mar" => 3, "Apr" => 4, "May" => 5, "Jun" => 6,
            "Jul" => 7, "Aug" => 8, "Sep" => 9, "Oct" => 10, "Nov" => 11, "Dec" => 12,
            _ => return None,
        };
        if !is_valid_ymd(year, month, day) {
            return None;
        }
        Some(format!("{year:04}-{month:02}-{day:02}"))
    }

    fn safe_int_value(value: Option<&Value>) -> Value {
        match value {
            None | Some(Value::Null) => Value::Null,
            Some(Value::Number(n)) => json!(n.as_i64().unwrap_or(0)),
            Some(Value::String(s)) => s
                .trim()
                .parse::<i64>()
                .ok()
                .map(|v| json!(v))
                .unwrap_or(Value::Null),
            _ => Value::Null,
        }
    }
}

// ---------------------------------------------------------------------------
// xurl_x.py
// ---------------------------------------------------------------------------
pub mod xurl_x {
    use super::support::*;
    use super::x_api;
    use regex::Regex;
    use serde_json::{json, Value};
    use std::collections::HashSet;
    use std::path::{Path, PathBuf};
    use std::sync::Mutex;

    const BEARER_CONFIGURED_PATTERN: &str = r"bearer:\s*✓";
    const TOKEN_STORE_MARKERS: &[&str] = &[
        "access_token", "bearer_token", "oauth2_tokens", "oauth1_tokens",
    ];

    pub const AUTH_OK: &str = "ok";
    pub const AUTH_MISSING: &str = "missing";
    pub const AUTH_ERROR: &str = "error";

    pub const ERR_PAYMENT_REQUIRED: &str = "xurl: payment required (X API credits exhausted)";
    pub const ERR_UNAUTHORIZED: &str = "xurl: unauthorized (bearer token rejected)";
    pub const ERR_FORBIDDEN: &str = "xurl: forbidden (bearer token lacks access)";
    pub const ERR_RATE_LIMITED: &str = "xurl: rate limit exceeded (X API)";
    pub const ERR_FAILED: &str = "xurl: search failed";
    pub const ERR_INVALID_JSON: &str = "xurl: invalid JSON from xurl";
    pub const ERR_NOT_FOUND: &str = "xurl not found in PATH";
    pub const ERR_TIMED_OUT: &str = "xurl search timed out (30s)";

    fn availability_cache() -> &'static Mutex<Option<bool>> {
        static CACHE: Mutex<Option<bool>> = Mutex::new(None);
        &CACHE
    }

    fn log(msg: &str) {
        log_source("xurl", msg);
    }

    pub fn clear_availability_cache() {
        if let Ok(mut c) = availability_cache().lock() {
            *c = None;
        }
    }

    pub fn is_available() -> bool {
        if let Ok(cache) = availability_cache().lock() {
            if let Some(v) = *cache {
                return v;
            }
        }
        let value = is_available_uncached();
        if let Ok(mut cache) = availability_cache().lock() {
            *cache = Some(value);
        }
        value
    }

    fn is_available_uncached() -> bool {
        let cmd = vec![
            "xurl".to_string(),
            "auth".to_string(),
            "status".to_string(),
        ];
        match run_with_timeout(&cmd, 10.0) {
            Ok(result) => {
                result.returncode == 0
                    && Regex::new(BEARER_CONFIGURED_PATTERN)
                        .map(|r| r.is_match(&result.stdout))
                        .unwrap_or(false)
            }
            Err(_) => false,
        }
    }


    pub fn token_store_path() -> PathBuf {
        let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_string());
        PathBuf::from(home).join(".xurl").join("auth.yml")
    }

    fn path_is_file(path: &Path) -> Result<bool, std::io::Error> {
        match std::fs::metadata(path) {
            Ok(m) => Ok(m.is_file()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(e),
        }
    }

    fn path_is_dir(path: &Path) -> Result<bool, std::io::Error> {
        match std::fs::metadata(path) {
            Ok(m) => Ok(m.is_dir()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(e),
        }
    }

    pub fn stored_auth_status() -> (String, String) {
        let canonical = token_store_path();
        let base = if canonical.file_name().and_then(|n| n.to_str()) == Some("auth.yml") {
            canonical
                .parent()
                .map(|p| p.to_path_buf())
                .unwrap_or_else(|| canonical.clone())
        } else {
            canonical.clone()
        };
        let is_dir = match path_is_dir(&base) {
            Ok(v) => v,
            Err(e) => {
                return (
                    AUTH_ERROR.to_string(),
                    format!("token store {} unreadable: OSError: {e}", base.display()),
                );
            }
        };
        let candidates: Vec<PathBuf> = if is_dir {
            vec![base.join("auth.yml"), base.clone()]
        } else {
            vec![base.clone(), base.join("auth.yml")]
        };
        let mut found: Option<PathBuf> = None;
        for candidate in candidates {
            match path_is_file(&candidate) {
                Ok(true) => {
                    found = Some(candidate);
                    break;
                }
                Ok(false) => {}
                Err(e) => {
                    return (
                        AUTH_ERROR.to_string(),
                        format!("token store {} unreadable: OSError: {e}", base.display()),
                    );
                }
            }
        }
        let path = match found {
            Some(p) => p,
            None => {
                return (
                    AUTH_MISSING.to_string(),
                    format!("no token store at {}", token_store_path().display()),
                );
            }
        };
        let bytes = match std::fs::read(&path) {
            Ok(b) => b,
            Err(e) => {
                return (
                    AUTH_ERROR.to_string(),
                    format!("token store {} unreadable: OSError: {e}", path.display()),
                );
            }
        };
        let content = String::from_utf8_lossy(&bytes).to_string();
        if TOKEN_STORE_MARKERS.iter().any(|m| content.contains(*m)) {
            (
                AUTH_OK.to_string(),
                format!("stored OAuth credentials found in {}", path.display()),
            )
        } else {
            (
                AUTH_MISSING.to_string(),
                format!("token store {} has no stored credentials", path.display()),
            )
        }
    }

    pub fn has_stored_auth() -> bool {
        which("xurl") && stored_auth_status().0 == AUTH_OK
    }

    fn classify_cli_failure(output: &str) -> &'static str {
        let text = output;
        let state = classify_failure(None, text);
        if state == PAYMENT_REQUIRED {
            return ERR_PAYMENT_REQUIRED;
        }
        if state == AUTH_FAILED {
            let lowered = text.to_lowercase();
            if lowered.contains("401") || lowered.contains("unauthorized") {
                return ERR_UNAUTHORIZED;
            }
            return ERR_FORBIDDEN;
        }
        if state == RATE_LIMITED {
            return ERR_RATE_LIMITED;
        }
        ERR_FAILED
    }

    pub fn search_x(query: &str, depth: &str, deadline: Option<f64>) -> Value {
        let mut max_results = match depth {
            "quick" => 10usize,
            "deep" => 60,
            _ => 30,
        };
        max_results = max_results.max(10).min(100);
        let mut timeout = 30u64;
        if let Some(dl) = deadline {
            let remaining = dl - monotonic_secs();
            if remaining < 1.0 {
                return json!({"error": "xurl: chain budget exhausted"});
            }
            timeout = timeout.min(remaining as u64).max(1);
        }
        let charge = super::usage::begin("x");
        let cmd = vec![
            "xurl".to_string(),
            "search".to_string(),
            query.to_string(),
            "-n".to_string(),
            max_results.to_string(),
            "--auth".to_string(),
            "app".to_string(),
        ];
        match run_with_timeout(&cmd, timeout as f64) {
            Ok(result) => {
                if result.returncode != 0 {
                    let error_text = if !result.stderr.trim().is_empty() {
                        result.stderr.trim().to_string()
                    } else {
                        result.stdout.trim().to_string()
                    };
                    let classified = classify_cli_failure(&error_text);
                    log_debug(&format!(
                        "xurl exit {}: {} ({} chars)",
                        result.returncode,
                        classified,
                        error_text.chars().count()
                    ));
                    return json!({"error": classified});
                }
                match serde_json::from_str::<Value>(&result.stdout) {
                    Ok(v) => v,
                    Err(_) => json!({"error": ERR_INVALID_JSON}),
                }
            }
            Err(e) => {
                if e.kind == "FileNotFoundError" {
                    super::usage::cancel(charge.as_ref());
                    return json!({"error": ERR_NOT_FOUND});
                }
                if e.kind == "SubprocTimeout" {
                    return json!({"error": ERR_TIMED_OUT});
                }
                json!({"error": format!("xurl: {}", e.kind)})
            }
        }
    }

    pub fn parse_x_response(response: &Value, topic: &str) -> Vec<Value> {
        if response.get("error").is_some() {
            let err = response.get("error").map(value_to_plain_string).unwrap_or_default();
            log(&format!("Error in response: {err}"));
            return Vec::new();
        }
        let mut seen = HashSet::new();
        x_api::parse_v2_response(response, topic, None, "XURL", 0, &mut seen)
    }

    pub fn auth_constants() -> (&'static str, &'static str, &'static str) {
        (AUTH_OK, AUTH_MISSING, AUTH_ERROR)
    }
}

// ---------------------------------------------------------------------------
// youtube_yt.py
// ---------------------------------------------------------------------------
pub mod youtube_yt {
    use super::support::*;
    use regex::Regex;
    use serde_json::{json, Value};
    use std::collections::{BTreeMap, HashMap, HashSet};
    use std::path::PathBuf;
    use std::sync::Mutex;
    use std::time::Duration;

    pub const SCRAPECREATORS_YT_BASE: &str = "https://api.scrapecreators.com/v1/youtube";
    pub const TRANSCRIPT_MAX_WORDS: usize = 5000;
    const TRANSCRIPT_MAX_RETRIES: usize = 2;
    const TRANSCRIPT_BACKOFF_BASE: f64 = 2.0;
    const TRANSCRIPT_TIMEOUT: f64 = 30.0;
    const TRANSCRIPT_FAST_TIMEOUT: f64 = 12.0;
    const SEARCH_TIMEOUT: f64 = 120.0;
    const COMMENT_TIMEOUT: f64 = 20.0;
    const SC_LOW_CREDIT_THRESHOLD: f64 = 50.0;
    const YT_USER_AGENT: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
    const SSH_HOST_ALIAS_RE: &str = r"^[a-zA-Z0-9._-]+$";
    const PLAYER_CLIENT_RE: &str = r"^[A-Za-z0-9_-]+$";

    fn stats() -> &'static Mutex<(usize, usize)> {
        static STATS: Mutex<(usize, usize)> = Mutex::new((0, 0));
        &STATS
    }

    fn search_cache() -> &'static Mutex<HashMap<(String, usize, String), Value>> {
        static INNER: std::sync::OnceLock<Mutex<HashMap<(String, usize, String), Value>>> =
            std::sync::OnceLock::new();
        INNER.get_or_init(|| Mutex::new(HashMap::new()))
    }

    fn ytdlp_gate() -> &'static Mutex<()> {
        static GATE: Mutex<()> = Mutex::new(());
        &GATE
    }

    fn log(msg: &str) {
        log_source("YouTube", msg);
    }

    pub fn depth_config(depth: &str) -> usize {
        match depth {
            "quick" => 6,
            "deep" => 40,
            _ => 8,
        }
    }

    pub fn transcript_limit(depth: &str) -> usize {
        match depth {
            "quick" => 0,
            "deep" => 8,
            _ => 2,
        }
    }

    pub fn get_transcript_fetch_stats() -> Value {
        match stats().lock() {
            Ok(s) => json!({"attempts": s.0, "failures": s.1}),
            Err(_) => json!({"attempts": 0, "failures": 0}),
        }
    }

    pub fn reset_transcript_fetch_stats() {
        if let Ok(mut s) = stats().lock() {
            s.0 = 0;
            s.1 = 0;
        }
    }

    fn split_sentences(transcript: &str) -> Vec<String> {
        let chars: Vec<char> = transcript.chars().collect();
        let mut sentences: Vec<String> = Vec::new();
        let mut current = String::new();
        let mut i = 0usize;
        while i < chars.len() {
            let c = chars[i];
            current.push(c);
            if matches!(c, '.' | '!' | '?') {
                let mut j = i + 1;
                while j < chars.len() && chars[j].is_whitespace() {
                    j += 1;
                }
                if j > i + 1 && j < chars.len() {
                    sentences.push(current.trim().to_string());
                    current.clear();
                    i = j;
                    continue;
                }
            }
            i += 1;
        }
        if !current.trim().is_empty() {
            sentences.push(current.trim().to_string());
        }
        sentences
    }

    pub fn extract_transcript_highlights(transcript: &str, topic: &str, limit: usize) -> Vec<String> {
        if transcript.is_empty() {
            return Vec::new();
        }
        let mut sentences = split_sentences(transcript);
        let total_words = transcript.split_whitespace().count();
        if sentences.len() <= 1 && total_words > 50 {
            let words: Vec<&str> = transcript.split_whitespace().collect();
            sentences = words.chunks(20).map(|c| c.join(" ")).collect();
        }
        let filler_patterns = [
            r"(?i)^(hey |hi |what's up|welcome back|in today's video|don't forget to)",
            r"(?i)(subscribe|like and comment|hit the bell|check out the link|down below)",
            r"(?i)^(so |and |but |okay |alright |um |uh )",
            r"(?i)(thanks for watching|see you (next|in the)|bye)",
        ];
        let filler: Vec<Regex> = filler_patterns
            .iter()
            .filter_map(|p| Regex::new(p).ok())
            .collect();
        let topic_words: Vec<String> = topic
            .to_lowercase()
            .split_whitespace()
            .filter(|w| w.chars().count() > 2)
            .map(str::to_string)
            .collect();
        let digit_re = Regex::new(r"\d").ok();
        let proper_re = Regex::new(r"[A-Z][a-z]+").ok();
        let mut candidates: Vec<(i32, String)> = Vec::new();
        for sent in sentences {
            let sent = sent.trim().to_string();
            if sent.is_empty() {
                continue;
            }
            let words: Vec<&str> = sent.split_whitespace().collect();
            if words.len() < 8 || words.len() > 50 {
                continue;
            }
            if filler.iter().any(|re| re.is_match(&sent)) {
                continue;
            }
            let mut score = 0i32;
            if digit_re.as_ref().map(|r| r.is_match(&sent)).unwrap_or(false) {
                score += 2;
            }
            if proper_re.as_ref().map(|r| r.is_match(&sent)).unwrap_or(false) {
                score += 1;
            }
            if sent.contains('?') {
                score += 1;
            }
            let lower = sent.to_lowercase();
            if topic_words.iter().any(|w| lower.contains(w.as_str())) {
                score += 2;
            }
            candidates.push((score, sent));
        }
        candidates.sort_by(|a, b| b.0.cmp(&a.0));
        candidates.into_iter().take(limit).map(|(_, s)| s).collect()
    }

    pub fn reset_search_cache() {
        if let Ok(mut cache) = search_cache().lock() {
            cache.clear();
        }
    }

    fn env_positive_float(name: &str, default: f64) -> f64 {
        let raw = std::env::var(name).unwrap_or_default();
        let raw = raw.trim();
        let value = if raw.is_empty() {
            default
        } else {
            raw.parse::<f64>().unwrap_or(default)
        };
        if !value.is_finite() || value <= 0.0 {
            default
        } else {
            value
        }
    }

    fn search_timeout() -> f64 {
        env_positive_float("LAST30DAYS_YT_SEARCH_TIMEOUT", SEARCH_TIMEOUT)
    }

    fn run_ytdlp(cmd: &[String], timeout: f64) -> Result<SubprocResult, HttpError> {
        let _guard = match ytdlp_gate().lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        };
        run_with_timeout(cmd, timeout)
    }

    pub fn classify_run_failure(detail: &str) -> &'static str {
        let text = detail.to_lowercase();
        let any = |markers: &[&str]| markers.iter().any(|m| text.contains(*m));
        if any(&["yt-dlp not installed", "yt-dlp not found"]) {
            return SKIPPED_UNCONFIGURED;
        }
        if any(&["timed out", "timeout"]) {
            return TIMEOUT;
        }
        if any(&[
            "http error 429", "confirm you're not a bot", "confirm you’re not a bot", "bot-gate",
        ]) {
            return RATE_LIMITED;
        }
        if any(&["sign in", "login required", "cookies are no longer valid"]) {
            return AUTH_FAILED;
        }
        classify_failure(None, detail)
    }

    fn ytdlp_ssh_host() -> Option<String> {
        let host = std::env::var("LAST30DAYS_YOUTUBE_SSH_HOST")
            .unwrap_or_default()
            .trim()
            .to_string();
        if host.is_empty() {
            return None;
        }
        let ok = !host.starts_with('-')
            && Regex::new(SSH_HOST_ALIAS_RE)
                .map(|r| r.is_match(&host))
                .unwrap_or(false);
        if !ok {
            eprintln!(
                "[youtube_yt] WARNING: LAST30DAYS_YOUTUBE_SSH_HOST={host:?} does not look like a plain hostname/alias; ignoring. Expected pattern: letters, digits, dot, underscore, hyphen."
            );
            return None;
        }
        Some(host)
    }

    pub fn is_ytdlp_installed() -> bool {
        if ytdlp_ssh_host().is_some() {
            return true;
        }
        which("yt-dlp")
    }

    fn ytdlp_player_client() -> Option<String> {
        let raw = if let Ok(val) = std::env::var("LAST30DAYS_YT_PLAYER_CLIENT") {
            let trimmed = val.trim().to_string();
            if trimmed.is_empty() {
                return None;
            }
            trimmed
        } else {
            "android".to_string()
        };
        if !Regex::new(PLAYER_CLIENT_RE)
            .map(|r| r.is_match(&raw))
            .unwrap_or(false)
        {
            eprintln!(
                "[youtube_yt] WARNING: LAST30DAYS_YT_PLAYER_CLIENT={raw:?} is not a plain player-client token; ignoring."
            );
            return None;
        }
        Some(raw)
    }

    fn ytdlp_cmd_needs_player_client(cmd: &[String]) -> bool {
        let blob = cmd.join(" ");
        ["ytsearch", "youtube.com", "--write-comments", "--write-auto-subs"]
            .iter()
            .any(|m| blob.contains(*m))
    }

    fn inject_youtube_player_client(cmd: &[String]) -> Vec<String> {
        let client = match ytdlp_player_client() {
            Some(c) if ytdlp_cmd_needs_player_client(cmd) => c,
            _ => return cmd.to_vec(),
        };
        let mut out = cmd.to_vec();
        let needle = format!("player_client={client}");
        let mut i = 0usize;
        while i < out.len() {
            if out[i] == "--extractor-args" && i + 1 < out.len() {
                let spec = out[i + 1].clone();
                if spec.starts_with("youtube:") {
                    if spec.contains("player_client=") {
                        return out;
                    }
                    out[i + 1] = format!("{spec};{needle}");
                    return out;
                }
            }
            i += 1;
        }
        out.push("--extractor-args".to_string());
        out.push(format!("youtube:{needle}"));
        out
    }

    fn wrap_ytdlp_cmd(cmd: &[String]) -> Vec<String> {
        let injected = inject_youtube_player_client(cmd);
        let host = match ytdlp_ssh_host() {
            Some(h) => h,
            None => return injected,
        };
        let remote_cmd = injected
            .iter()
            .map(|a| shell_quote(a))
            .collect::<Vec<_>>()
            .join(" ");
        vec![
            "ssh".to_string(),
            "-o".to_string(),
            "BatchMode=yes".to_string(),
            "--".to_string(),
            host,
            remote_cmd,
        ]
    }

    fn extract_core_subject(topic: &str) -> String {
        const YT_EXTRA: &[&str] = &[
            "last", "days", "recent", "recently", "month", "week", "january", "february",
            "march", "april", "may", "june", "july", "august", "september", "october",
            "november", "december", "2025", "2026", "2027", "music", "public", "appearances",
            "developments", "discussions", "coverage",
        ];
        let mut noise: Vec<&str> = VIRAL_NOISE.to_vec();
        noise.extend_from_slice(YT_EXTRA);
        let noise_ref: &[&str] = &noise;
        extract_core_subject_noise(topic, Some(noise_ref), None, false)
    }

    pub fn expand_youtube_queries(topic: &str, depth: &str) -> Vec<String> {
        let core = extract_core_subject(topic);
        let mut queries = vec![core.clone()];
        let original_clean = topic
            .trim()
            .trim_end_matches(|c| c == '?' || c == '!' || c == '.')
            .to_string();
        if core.to_lowercase() != original_clean.to_lowercase()
            && original_clean.split_whitespace().count() <= 8
        {
            queries.push(original_clean);
        }
        let qtype = infer_query_intent(topic);
        let variant = match qtype {
            "opinion" => format!("{core} review OR reaction OR breakdown"),
            "product" => format!("{core} review OR comparison OR unboxing"),
            "comparison" => format!("{core} vs OR compared OR head to head"),
            "how_to" => format!("{core} tutorial OR guide OR explained"),
            _ => format!("{core} review OR reaction OR breakdown"),
        };
        queries.push(variant);
        if depth == "deep" {
            queries.push(format!("{core} full OR complete OR official"));
        }
        let cap = match depth {
            "quick" => 1,
            "deep" => 3,
            _ => 2,
        };
        queries.truncate(cap);
        queries
    }

    pub fn search_youtube(topic: &str, from_date: &str, to_date: &str, depth: &str) -> Value {
        let _ = to_date;
        if !is_ytdlp_installed() {
            return json!({"items": [], "error": "yt-dlp not installed"});
        }
        let count = depth_config(depth);
        let core_topic = extract_core_subject(topic);
        let cache_key = (core_topic.clone(), count, from_date.to_string());
        if let Ok(cache) = search_cache().lock() {
            if let Some(cached) = cache.get(&cache_key) {
                log(&format!("YouTube search cache hit for '{core_topic}' (count={count})"));
                return cached.clone();
            }
        }
        let timeout = search_timeout();
        log(&format!(
            "Searching YouTube for '{core_topic}' (since {from_date}, count={count})"
        ));
        let base_cmd = vec![
            "yt-dlp".to_string(),
            "--ignore-config".to_string(),
            "--no-cookies-from-browser".to_string(),
            format!("ytsearch{count}:{core_topic}"),
            "--dump-json".to_string(),
            "--no-warnings".to_string(),
            "--no-download".to_string(),
        ];
        let cmd = wrap_ytdlp_cmd(&base_cmd);
        let ssh_host = ytdlp_ssh_host();
        let result = match run_ytdlp(&cmd, timeout) {
            Ok(r) => r,
            Err(e) => {
                let payload = if e.kind == "SubprocTimeout" {
                    log(&format!("YouTube search timed out ({timeout}s)"));
                    json!({"items": [], "error": format!("Search timed out after {timeout}s")})
                } else if e.kind == "FileNotFoundError" {
                    json!({"items": [], "error": "yt-dlp not found"})
                } else {
                    json!({"items": [], "error": e.message})
                };
                return payload;
            }
        };
        let stdout = result.stdout;
        if let Some(host) = ssh_host {
            if result.returncode != 0 && stdout.trim().is_empty() {
                let stderr_first = result.stderr.trim().lines().next().unwrap_or("(no stderr)").to_string();
                log(&format!(
                    "YouTube search via SSH host {host:?} failed (rc={}): {stderr_first}",
                    result.returncode
                ));
                return json!({
                    "items": [],
                    "error": format!("SSH routing to {host:?} failed: {stderr_first}")
                });
            }
        }
        if stdout.trim().is_empty() {
            log("YouTube search returned 0 results");
            let payload = json!({"items": []});
            if let Ok(mut cache) = search_cache().lock() {
                cache.insert(cache_key, payload.clone());
            }
            return payload;
        }
        let mut items: Vec<Value> = Vec::new();
        for line in stdout.trim().split('\n') {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            let video: Value = match serde_json::from_str(line) {
                Ok(v) => v,
                Err(_) => continue,
            };
            if !video.is_object() {
                continue;
            }
            let video_id = val_str(&video, "id");
            let view_count = video.get("view_count").and_then(Value::as_i64).unwrap_or(0);
            let like_count = video.get("like_count").and_then(Value::as_i64).unwrap_or(0);
            let comment_count = video.get("comment_count").and_then(Value::as_i64).unwrap_or(0);
            let upload_date = val_str(&video, "upload_date");
            let date_str = if upload_date.len() == 8 && upload_date.chars().all(|c| c.is_ascii_digit()) {
                Some(format!(
                    "{}-{}-{}",
                    &upload_date[0..4],
                    &upload_date[4..6],
                    &upload_date[6..8]
                ))
            } else {
                None
            };
            let description = truncate_chars(&val_str(&video, "description"), 500);
            let title = val_str(&video, "title");
            let channel = first_nonempty_string(&video, &["channel", "uploader"]).unwrap_or_default();
            let duration = video.get("duration").cloned().unwrap_or(Value::Null);
            let relevance = token_overlap_relevance(&core_topic, &format!("{title} {description}"), &[]);
            let why_title = if title.is_empty() { core_topic.clone() } else { title.clone() };
            let url = format!("https://www.youtube.com/watch?v={video_id}");
            items.push(json!({
                "video_id": video_id,
                "title": title,
                "url": url,
                "channel_name": channel,
                "date": date_str,
                "engagement": {
                    "views": view_count,
                    "likes": like_count,
                    "comments": comment_count
                },
                "duration": duration,
                "relevance": relevance,
                "why_relevant": format!("YouTube: {}", truncate_chars(&why_title, 60)),
                "description": description
            }));
        }
        let recent: Vec<Value> = items
            .iter()
            .filter(|i| {
                i.get("date")
                    .and_then(Value::as_str)
                    .map(|d| d >= from_date)
                    .unwrap_or(false)
            })
            .cloned()
            .collect();
        if recent.len() >= 3 {
            items = recent;
            log(&format!("Found {} videos within date range", items.len()));
        } else {
            log(&format!(
                "Found {} videos ({} within date range, keeping all)",
                items.len(),
                recent.len()
            ));
        }
        items.sort_by(|a, b| {
            let av = a.pointer("/engagement/views").and_then(Value::as_i64).unwrap_or(0);
            let bv = b.pointer("/engagement/views").and_then(Value::as_i64).unwrap_or(0);
            bv.cmp(&av)
        });
        let payload = json!({"items": items});
        if let Ok(mut cache) = search_cache().lock() {
            cache.insert(cache_key, payload.clone());
        }
        payload
    }

    pub fn clean_vtt(vtt_text: &str) -> String {
        let mut text = vtt_text.to_string();
        if let Ok(re) = Regex::new(r"(?s)^WEBVTT.*?\n\n") {
            text = re.replace(&text, "").to_string();
        }
        if let Ok(re) = Regex::new(r"\d{2}:\d{2}:\d{2}\.\d{3}\s*-->\s*\d{2}:\d{2}:\d{2}\.\d{3}.*\n") {
            text = re.replace_all(&text, "").to_string();
        }
        if let Ok(re) = Regex::new(r"<[^>]+>") {
            text = re.replace_all(&text, "").to_string();
        }
        if let Ok(re) = Regex::new(r"(?m)^\d+\s*$") {
            text = re.replace_all(&text, "").to_string();
        }
        let mut seen: HashSet<String> = HashSet::new();
        let mut unique: Vec<String> = Vec::new();
        for line in text.trim().split('\n') {
            let stripped = line.trim();
            if !stripped.is_empty() && seen.insert(stripped.to_string()) {
                unique.push(stripped.to_string());
            }
        }
        let joined = unique.join(" ");
        Regex::new(r"\s+")
            .map(|r| r.replace_all(&joined, " ").trim().to_string())
            .unwrap_or_else(|_| joined.trim().to_string())
    }

    fn fetch_transcript_via_http(url: &str, timeout: u64) -> Option<String> {
        let headers = vec![
            ("User-Agent".to_string(), YT_USER_AGENT.to_string()),
            ("Accept-Language".to_string(), "en-US,en;q=0.9".to_string()),
        ];
        match request("GET", url, &[], &headers, None, timeout, 0) {
            Ok(resp) => Some(resp.body),
            Err(_) => None,
        }
    }

    pub fn fetch_transcript_direct(
        video_id: &str,
        timeout: u64,
        status: Option<&mut BTreeMap<String, Value>>,
    ) -> Option<String> {
        let watch_url = format!("https://www.youtube.com/watch?v={video_id}");
        let html = match fetch_transcript_via_http(&watch_url, timeout) {
            Some(h) => h,
            None => {
                log(&format!(
                    "Direct transcript: failed to fetch watch page for {video_id}"
                ));
                return None;
            }
        };
        let primary = Regex::new(
            r"ytInitialPlayerResponse\s*=\s*(\{.+?\})\s*;(?:\s*var\s|\s*</script>)",
        );
        let fallback = Regex::new(r"var\s+ytInitialPlayerResponse\s*=\s*(\{.+?\})\s*;");
        let group = primary
            .ok()
            .and_then(|r| r.captures(&html))
            .and_then(|c| c.get(1).map(|m| m.as_str().to_string()))
            .or_else(|| {
                fallback
                    .ok()
                    .and_then(|r| r.captures(&html))
                    .and_then(|c| c.get(1).map(|m| m.as_str().to_string()))
            });
        let group = match group {
            Some(g) => g,
            None => {
                log(&format!(
                    "Direct transcript: no ytInitialPlayerResponse found for {video_id}"
                ));
                return None;
            }
        };
        let player_response: Value = match serde_json::from_str(&group) {
            Ok(v) => v,
            Err(_) => {
                log(&format!(
                    "Direct transcript: failed to parse ytInitialPlayerResponse for {video_id}"
                ));
                return None;
            }
        };
        let tracks = player_response
            .get("captions")
            .and_then(|c| c.get("playerCaptionsTracklistRenderer"))
            .and_then(|r| r.get("captionTracks"))
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        if tracks.is_empty() {
            log(&format!("Direct transcript: no caption tracks for {video_id}"));
            if let Some(st) = status {
                st.insert("no_caption_tracks".to_string(), Value::Bool(true));
            }
            return None;
        }
        let find_base = |pred: &dyn Fn(&str) -> bool| -> Option<String> {
            for track in &tracks {
                let lang = val_str(track, "languageCode");
                if pred(&lang) {
                    if let Some(base) = track.get("baseUrl").and_then(Value::as_str) {
                        if !base.is_empty() {
                            return Some(base.to_string());
                        }
                    }
                }
            }
            None
        };
        let base_url = find_base(&|l: &str| l == "en")
            .or_else(|| find_base(&|l: &str| l.starts_with("en")))
            .or_else(|| {
                tracks
                    .first()
                    .and_then(|t| t.get("baseUrl"))
                    .and_then(Value::as_str)
                    .filter(|b| !b.is_empty())
                    .map(str::to_string)
            });
        let base_url = match base_url {
            Some(b) => b,
            None => {
                log(&format!(
                    "Direct transcript: no baseUrl in caption tracks for {video_id}"
                ));
                return None;
            }
        };
        let sep = if base_url.contains('?') { "&" } else { "?" };
        let vtt_url = format!("{base_url}{sep}fmt=vtt");
        let vtt_text = match fetch_transcript_via_http(&vtt_url, timeout) {
            Some(t) => t,
            None => {
                log(&format!("Direct transcript: failed to fetch VTT for {video_id}"));
                return None;
            }
        };
        if vtt_text.trim().is_empty() { None } else { Some(vtt_text) }
    }

    fn ytdlp_sub_langs() -> String {
        let raw = std::env::var("LAST30DAYS_YT_SUB_LANGS").unwrap_or_default();
        let raw = raw.trim();
        if raw.is_empty() {
            return "en,es,pt".to_string();
        }
        let joined = raw
            .split(',')
            .map(|c| c.trim().to_lowercase())
            .filter(|c| !c.is_empty())
            .collect::<Vec<_>>()
            .join(",");
        if joined.is_empty() { "en,es,pt".to_string() } else { joined }
    }

    fn transcript_fast_timeout() -> f64 {
        env_positive_float("LAST30DAYS_YT_TRANSCRIPT_FAST_TIMEOUT", TRANSCRIPT_FAST_TIMEOUT)
    }

    fn fetch_transcript_ytdlp_via_ssh(video_id: &str, ssh_host: &str) -> Option<String> {
        if ssh_host.starts_with('-')
            || !Regex::new(SSH_HOST_ALIAS_RE)
                .map(|r| r.is_match(ssh_host))
                .unwrap_or(false)
        {
            return None;
        }
        let url = format!("https://www.youtube.com/watch?v={video_id}");
        let quoted_url = shell_quote(&url);
        let sub_langs = shell_quote(&ytdlp_sub_langs());
        let extractor = match ytdlp_player_client() {
            Some(client) => format!(
                "--extractor-args {} ",
                shell_quote(&format!("youtube:player_client={client}"))
            ),
            None => String::new(),
        };
        let remote_script = format!(
            "set -e; TMPD=$(mktemp -d); yt-dlp --ignore-config --no-cookies-from-browser {extractor}--write-auto-subs --sub-lang {sub_langs} --sub-format vtt --skip-download --no-warnings -o \"$TMPD/%(id)s\" {quoted_url} >/dev/null 2>&1 || true; VTT=$(find \"$TMPD\" -maxdepth 1 -name \"*.vtt\" 2>/dev/null | head -1); [ -n \"$VTT\" ] && cat \"$VTT\"; rm -rf \"$TMPD\""
        );
        let cmd = vec![
            "ssh".to_string(),
            "-o".to_string(),
            "BatchMode=yes".to_string(),
            "--".to_string(),
            ssh_host.to_string(),
            remote_script,
        ];
        let result = match run_ytdlp(&cmd, 45.0) {
            Ok(r) => r,
            Err(e) => {
                if e.kind == "SubprocTimeout" {
                    log(&format!(
                        "SSH yt-dlp transcript timed out for {video_id} via {ssh_host:?}"
                    ));
                } else if e.kind == "FileNotFoundError" {
                    log("ssh executable not found; cannot route transcript fetch");
                }
                return None;
            }
        };
        let out = result.stdout;
        if !out.trim().starts_with("WEBVTT") {
            if result.returncode != 0 && !result.stderr.trim().is_empty() {
                let first = result.stderr.trim().lines().next().unwrap_or("");
                log(&format!(
                    "SSH yt-dlp transcript via {ssh_host:?} failed for {video_id} (rc={}): {first}",
                    result.returncode
                ));
            }
            return None;
        }
        Some(out)
    }

    fn pick_ytdlp_vtt(video_id: &str, temp_dir: &str, priority: &[String]) -> Option<PathBuf> {
        let entries = std::fs::read_dir(temp_dir).ok()?;
        let mut matches: Vec<PathBuf> = Vec::new();
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with(video_id) && name.ends_with(".vtt") {
                matches.push(entry.path());
            }
        }
        if matches.is_empty() {
            return None;
        }
        let rank = |p: &PathBuf| -> usize {
            let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("");
            let prefix = format!("{video_id}.");
            let suffix = if stem.starts_with(prefix.as_str()) { &stem[prefix.len()..] } else { "" };
            let code = suffix.split('-').next().unwrap_or("").split('.').next().unwrap_or("");
            priority
                .iter()
                .position(|c| c == code)
                .unwrap_or(priority.len())
        };
        matches.sort_by_key(rank);
        matches.into_iter().next()
    }

    fn transcript_backoff(video_id: &str, attempt: usize) -> f64 {
        let sum: u64 = video_id.chars().map(|c| c as u64).sum();
        let offset = (sum % 1000) as f64 / 1000.0;
        TRANSCRIPT_BACKOFF_BASE * (attempt + 1) as f64 + offset
    }

    fn read_vtt(video_id: &str, temp_dir: &str) -> Option<String> {
        let langs: Vec<String> = ytdlp_sub_langs().split(',').map(str::to_string).collect();
        let path = pick_ytdlp_vtt(video_id, temp_dir, &langs)?;
        let bytes = std::fs::read(path).ok()?;
        Some(String::from_utf8_lossy(&bytes).to_string())
    }

    fn fetch_transcript_ytdlp(
        video_id: &str,
        temp_dir: &str,
        mut status: Option<&mut BTreeMap<String, Value>>,
        fast_fail: bool,
    ) -> Option<String> {
        let cmd = vec![
            "yt-dlp".to_string(),
            "--ignore-config".to_string(),
            "--no-cookies-from-browser".to_string(),
            "--write-auto-subs".to_string(),
            "--sub-lang".to_string(),
            ytdlp_sub_langs(),
            "--sub-format".to_string(),
            "vtt".to_string(),
            "--skip-download".to_string(),
            "--no-warnings".to_string(),
            "-o".to_string(),
            format!("{temp_dir}/%(id)s"),
            format!("https://www.youtube.com/watch?v={video_id}"),
        ];
        let cmd = inject_youtube_player_client(&cmd);
        let timeout = if fast_fail { transcript_fast_timeout() } else { TRANSCRIPT_TIMEOUT };
        let attempts = if fast_fail { 1 } else { TRANSCRIPT_MAX_RETRIES + 1 };
        let mut last_reason: Option<String> = None;
        let transient_re = Regex::new(r"(?i)429|too many requests|sign in to confirm|not a bot|rate.?limit|temporarily|try again|timed out|timeout|connection|unable to (extract|download)|failed to (extract|download)|got error|read error").ok();
        let no_caption_re = Regex::new(r"(?i)no subtitles|requested (format|language)|there'?s no .*subtitles").ok();
        for attempt in 0..attempts {
            let result = match run_ytdlp(&cmd, timeout) {
                Ok(r) => r,
                Err(e) => {
                    if e.kind == "SubprocTimeout" {
                        last_reason = Some(format!("timed out after {timeout}s"));
                        log(&format!(
                            "yt-dlp transcript timed out after {timeout}s for {video_id} (attempt {}/{attempts})",
                            attempt + 1
                        ));
                        if let Some(vtt) = read_vtt(video_id, temp_dir) {
                            return Some(vtt);
                        }
                        if attempt < attempts - 1 {
                            std::thread::sleep(Duration::from_secs_f64(transcript_backoff(
                                video_id, attempt,
                            )));
                            continue;
                        }
                        break;
                    }
                    if e.kind == "FileNotFoundError" {
                        if let Some(st) = status.as_deref_mut() {
                            st.insert(
                                "ytdlp_error".to_string(),
                                Value::String("yt-dlp not found".to_string()),
                            );
                        }
                        return None;
                    }
                    last_reason = Some(e.message);
                    break;
                }
            };
            if result.returncode == 0 {
                return read_vtt(video_id, temp_dir);
            }
            if let Some(vtt) = read_vtt(video_id, temp_dir) {
                return Some(vtt);
            }
            let stderr = result.stderr.trim().to_string();
            let snippet = if !stderr.is_empty() {
                truncate_chars(
                    stderr.lines().last().unwrap_or(""),
                    200,
                )
            } else {
                format!("exit {}", result.returncode)
            };
            if no_caption_re.as_ref().map(|r| r.is_match(&stderr)).unwrap_or(false) {
                return None;
            }
            last_reason = Some(snippet.clone());
            if transient_re.as_ref().map(|r| r.is_match(&stderr)).unwrap_or(false)
                && attempt < attempts - 1
            {
                log(&format!(
                    "yt-dlp transcript transient failure for {video_id} (attempt {}/{attempts}): {snippet}",
                    attempt + 1
                ));
                std::thread::sleep(Duration::from_secs_f64(transcript_backoff(video_id, attempt)));
                continue;
            }
            log(&format!(
                "yt-dlp transcript failed for {video_id} (exit {}): {snippet}",
                result.returncode
            ));
            break;
        }
        if let Some(st) = status.as_deref_mut() {
            if let Some(reason) = last_reason {
                st.insert("ytdlp_error".to_string(), Value::String(reason));
            }
        }
        None
    }

    fn should_try_sc_transcript(status: Option<&BTreeMap<String, Value>>) -> bool {
        let st = match status {
            Some(s) => s,
            None => return true,
        };
        !json_truthy(st.get("no_caption_tracks"))
    }

    pub fn fetch_transcript(
        video_id: &str,
        temp_dir: &str,
        mut status: Option<&mut BTreeMap<String, Value>>,
        token: Option<&str>,
    ) -> Option<String> {
        let mut raw_vtt: Option<String> = None;
        let ssh_host = ytdlp_ssh_host();
        if ssh_host.is_some() && is_ytdlp_installed() {
            if let Some(host) = &ssh_host {
                raw_vtt = fetch_transcript_ytdlp_via_ssh(video_id, host);
            }
            if raw_vtt.is_none() {
                log(&format!(
                    "SSH yt-dlp transcript failed for {video_id}, trying direct HTTP fallback"
                ));
                raw_vtt = fetch_transcript_direct(video_id, 30, status.as_deref_mut());
            }
        } else if is_ytdlp_installed() {
            raw_vtt = fetch_transcript_ytdlp(
                video_id,
                temp_dir,
                status.as_deref_mut(),
                token.filter(|t| !t.is_empty()).is_some(),
            );
            if raw_vtt.is_none() {
                let ytdlp_error = status
                    .as_deref()
                    .and_then(|s| s.get("ytdlp_error"))
                    .and_then(Value::as_str)
                    .map(str::to_string);
                if let Some(err) = ytdlp_error {
                    log(&format!("Transcript fetch failed for {video_id}: {err}"));
                } else {
                    log(&format!(
                        "yt-dlp found no captions for {video_id}, trying direct HTTP fallback"
                    ));
                    raw_vtt = fetch_transcript_direct(video_id, 30, status.as_deref_mut());
                }
            }
        } else {
            log("yt-dlp not installed, using direct HTTP transcript fetch");
            raw_vtt = fetch_transcript_direct(video_id, 30, status.as_deref_mut());
        }
        if let Some(raw) = raw_vtt {
            let mut transcript = clean_vtt(&raw);
            let word_count = transcript.split_whitespace().count();
            if word_count > TRANSCRIPT_MAX_WORDS {
                let words: Vec<String> = transcript
                    .split_whitespace()
                    .take(TRANSCRIPT_MAX_WORDS)
                    .map(str::to_string)
                    .collect();
                transcript = format!("{}...", words.join(" "));
            }
            if !transcript.is_empty() {
                return Some(transcript);
            }
        }
        if let Some(tok) = token.filter(|t| !t.is_empty()) {
            if should_try_sc_transcript(status.as_deref()) {
                if let Some(sc_transcript) = sc_fetch_transcript(video_id, tok) {
                    log(&format!(
                        "ScrapeCreators transcript fallback rescued {video_id} after the keyless fetch cascade failed"
                    ));
                    if let Some(st) = status.as_deref_mut() {
                        st.insert("sc_rescued".to_string(), Value::Bool(true));
                    }
                    return Some(sc_transcript);
                }
            }
        }
        log(&format!("No transcript available for {video_id}"));
        None
    }

    pub fn fetch_transcripts_parallel(
        video_ids: &[String],
        max_workers: usize,
        out_captions_disabled: Option<&mut HashSet<String>>,
        token: Option<&str>,
    ) -> BTreeMap<String, Option<String>> {
        let _ = max_workers;
        let mut results: BTreeMap<String, Option<String>> = BTreeMap::new();
        if video_ids.is_empty() {
            return results;
        }
        log(&format!("Fetching transcripts for {} videos", video_ids.len()));
        let mut statuses: BTreeMap<String, BTreeMap<String, Value>> = video_ids
            .iter()
            .map(|vid| (vid.clone(), BTreeMap::new()))
            .collect();
        let temp_dir = std::env::temp_dir().join(format!("l30d-yt-{}", now_uuid_hex()));
        let _ = std::fs::create_dir_all(&temp_dir);
        let temp_str = temp_dir.to_string_lossy().to_string();
        for vid in video_ids {
            let result = fetch_transcript(
                vid,
                &temp_str,
                statuses.get_mut(vid),
                token,
            );
            results.insert(vid.clone(), result);
        }
        let _ = std::fs::remove_dir_all(&temp_dir);
        if let Some(out) = out_captions_disabled {
            for (vid, st) in &statuses {
                if st.get("no_caption_tracks").map(json_truthy).unwrap_or(false) {
                    out.insert(vid.clone());
                }
            }
        }
        let got = results.values().filter(|v| v.is_some()).count();
        let errors = results.values().filter(|v| v.is_none()).count();
        let sc_rescued = statuses
            .values()
            .filter(|st| st.get("sc_rescued").map(json_truthy).unwrap_or(false))
            .count();
        if sc_rescued > 0 {
            log(&format!(
                "Got transcripts for {got}/{} videos ({errors} failed, {sc_rescued} rescued via ScrapeCreators fallback)",
                video_ids.len()
            ));
        } else {
            log(&format!(
                "Got transcripts for {got}/{} videos ({errors} failed)",
                video_ids.len()
            ));
        }
        results
    }

    fn set_metadata_key(value: &mut Value, key: &str, val: Value) {
        if let Value::Object(map) = value {
            let meta = map.entry("metadata".to_string()).or_insert_with(|| json!({}));
            if !meta.is_object() {
                *meta = json!({});
            }
            if let Value::Object(meta_map) = meta {
                meta_map.insert(key.to_string(), val);
            }
        }
    }

    pub fn backfill_transcripts(
        items: &mut [Value],
        topic: &str,
        depth: &str,
        token: Option<&str>,
    ) {
        let limit = transcript_limit(depth);
        if limit == 0 || items.is_empty() || !is_ytdlp_installed() {
            return;
        }
        let has_transcript = |it: &Value| -> bool {
            let meta = it.get("metadata");
            let highlights = meta
                .and_then(|m| m.get("transcript_highlights"))
                .map(|v| json_truthy(Some(v)))
                .unwrap_or(false);
            let snippet = meta
                .and_then(|m| m.get("transcript_snippet"))
                .map(|v| json_truthy(Some(v)))
                .unwrap_or(false);
            highlights || snippet
        };
        let have = items.iter().filter(|it| has_transcript(*it)).count();
        if have >= limit {
            return;
        }
        let need = limit - have;
        let missing_indices: Vec<usize> = items
            .iter()
            .enumerate()
            .filter(|(_, it)| {
                let item_id = first_nonempty_string(*it, &["item_id", "video_id", "id"]).unwrap_or_default();
                let meta = it.get("metadata");
                let disabled = meta
                    .and_then(|m| m.get("captions_disabled"))
                    .map(|v| json_truthy(Some(v)))
                    .unwrap_or(false);
                !item_id.is_empty() && !has_transcript(*it) && !disabled
            })
            .map(|(i, _)| i)
            .take(need * 3)
            .collect();
        if missing_indices.is_empty() {
            return;
        }
        log(&format!(
            "Backfilling transcripts for {} finalized videos (target: {need})",
            missing_indices.len()
        ));
        let ids: Vec<String> = missing_indices
            .iter()
            .map(|&i| {
                first_nonempty_string(&items[i], &["item_id", "video_id", "id"]).unwrap_or_default()
            })
            .collect();
        let mut captions_disabled: HashSet<String> = HashSet::new();
        let transcripts = fetch_transcripts_parallel(
            &ids,
            usize::MAX,
            Some(&mut captions_disabled),
            token,
        );
        for &idx in &missing_indices {
            let item = &mut items[idx];
            let item_id = first_nonempty_string(item, &["item_id", "video_id", "id"]).unwrap_or_default();
            if captions_disabled.contains(&item_id) {
                set_metadata_key(item, "captions_disabled", Value::Bool(true));
                continue;
            }
            let transcript = transcripts.get(&item_id).cloned().flatten();
            let transcript = match transcript {
                Some(t) if !t.is_empty() => t,
                _ => continue,
            };
            let highlights = extract_transcript_highlights(&transcript, topic, 5);
            let snippet_words: Vec<&str> = transcript.split_whitespace().take(80).collect();
            let snippet_new = snippet_words.join(" ");
            let snippet_empty = item
                .get("snippet")
                .and_then(Value::as_str)
                .map(|s| s.is_empty())
                .unwrap_or(true);
            set_metadata_key(item, "transcript_snippet", Value::String(transcript));
            if !highlights.is_empty() {
                set_metadata_key(
                    item,
                    "transcript_highlights",
                    Value::Array(highlights.into_iter().map(Value::String).collect()),
                );
            }
            if snippet_empty {
                if let Value::Object(map) = item {
                    map.insert("snippet".to_string(), Value::String(snippet_new));
                }
            }
        }
    }

    fn transcript_candidate_sort_key(item: &Value) -> (i64, i64) {
        let views = item
            .pointer("/engagement/views")
            .and_then(Value::as_i64)
            .unwrap_or(0);
        let date = item.get("date").and_then(Value::as_str);
        let recency = recency_score(date, 30, None);
        (views, recency)
    }

    fn prefer_search_error(current: Option<String>, new: String) -> String {
        let current = match current {
            Some(c) => c,
            None => return new,
        };
        let priority = ["timed out", "timeout", "429", "bot"];
        let rank = |text: &str| -> usize {
            let lower = text.to_lowercase();
            for (i, marker) in priority.iter().enumerate() {
                if lower.contains(marker) {
                    return i;
                }
            }
            priority.len()
        };
        if rank(&new) < rank(&current) { new } else { current }
    }

    pub fn search_and_transcribe(
        topic: &str,
        from_date: &str,
        to_date: &str,
        depth: &str,
        token: Option<&str>,
    ) -> Value {
        let queries = expand_youtube_queries(topic, depth);
        let mut seen_ids: HashSet<String> = HashSet::new();
        let mut items: Vec<Value> = Vec::new();
        let mut search_error: Option<String> = None;
        for q in queries {
            let search_result = search_youtube(&q, from_date, to_date, depth);
            if let Some(err) = search_result.get("error").and_then(Value::as_str) {
                if !err.is_empty() {
                    search_error = Some(prefer_search_error(search_error, err.to_string()));
                }
            }
            if let Some(arr) = search_result.get("items").and_then(Value::as_array) {
                for item in arr {
                    let vid = val_str(item, "video_id");
                    if !vid.is_empty() && seen_ids.insert(vid) {
                        items.push(item.clone());
                    }
                }
            }
        }
        items.sort_by(|a, b| {
            let av = a.pointer("/engagement/views").and_then(Value::as_i64).unwrap_or(0);
            let bv = b.pointer("/engagement/views").and_then(Value::as_i64).unwrap_or(0);
            bv.cmp(&av)
        });
        if items.is_empty() {
            return match search_error {
                Some(err) => json!({"items": [], "error": err}),
                None => json!({"items": []}),
            };
        }
        let limit = transcript_limit(depth);
        let mut transcripts: BTreeMap<String, Option<String>> = BTreeMap::new();
        let mut captions_disabled_ids: HashSet<String> = HashSet::new();
        if limit > 0 {
            let attempt_count = items.len().min(limit * 3);
            let mut candidates: Vec<Value> = items.clone();
            candidates.sort_by(|a, b| {
                transcript_candidate_sort_key(b).cmp(&transcript_candidate_sort_key(a))
            });
            let candidate_ids: Vec<String> = candidates
                .iter()
                .take(attempt_count)
                .map(|it| val_str(it, "video_id"))
                .collect();
            log(&format!(
                "Fetching transcripts for up to {attempt_count} videos (target: {limit}): {candidate_ids:?}"
            ));
            transcripts = fetch_transcripts_parallel(
                &candidate_ids,
                usize::MAX,
                Some(&mut captions_disabled_ids),
                token,
            );
            let failures = candidate_ids
                .iter()
                .filter(|vid| {
                    transcripts.get(*vid).and_then(|v| v.as_ref()).map(|s| s.is_empty()).unwrap_or(true)
                        && !captions_disabled_ids.contains(*vid)
                })
                .count();
            if let Ok(mut s) = stats().lock() {
                s.0 += candidate_ids.len();
                s.1 += failures;
            }
        } else {
            log(&format!("Transcript limit is 0 for depth={depth}, skipping transcript fetch"));
        }
        let core_topic = extract_core_subject(topic);
        for item in &mut items {
            let vid = val_str(item, "video_id");
            let transcript = transcripts.get(&vid).cloned().flatten().unwrap_or_default();
            let highlights = extract_transcript_highlights(&transcript, &core_topic, 5);
            let disabled = captions_disabled_ids.contains(&vid);
            if let Value::Object(map) = item {
                map.insert("transcript_snippet".to_string(), Value::String(transcript));
                map.insert(
                    "transcript_highlights".to_string(),
                    Value::Array(highlights.into_iter().map(Value::String).collect()),
                );
                map.insert("captions_disabled".to_string(), Value::Bool(disabled));
            }
        }
        match search_error {
            Some(err) => json!({"items": items, "error": err}),
            None => json!({"items": items}),
        }
    }

    pub fn parse_youtube_response(response: &Value) -> Vec<Value> {
        response.get("items").and_then(Value::as_array).cloned().unwrap_or_default()
    }

    pub fn total_engagement(item: &Value) -> i64 {
        let eng = item.get("engagement");
        let views = eng.and_then(|e| e.get("views")).and_then(Value::as_i64).unwrap_or(0);
        let likes = eng.and_then(|e| e.get("likes")).and_then(Value::as_i64).unwrap_or(0);
        let comments = eng.and_then(|e| e.get("comments")).and_then(Value::as_i64).unwrap_or(0);
        views + likes + comments
    }

    pub fn enrich_with_comments(
        items: &mut [Value],
        token: &str,
        max_videos: usize,
        max_comments: usize,
    ) {
        if items.is_empty() || max_videos == 0 {
            return;
        }
        if token.is_empty() && !is_ytdlp_installed() {
            return;
        }
        let mut order: Vec<usize> = (0..items.len()).collect();
        order.sort_by(|&a, &b| total_engagement(&items[b]).cmp(&total_engagement(&items[a])));
        let top_indices: Vec<usize> = order.into_iter().take(max_videos).collect();
        log(&format!("Enriching comments for {} YouTube videos", top_indices.len()));
        let mut enriched = 0usize;
        for idx in top_indices {
            let video_id = items.get(idx).map(|it| val_str(it, "video_id")).unwrap_or_default();
            if video_id.is_empty() {
                continue;
            }
            let comments = fetch_video_comments(&video_id, token, max_comments);
            if !comments.is_empty() {
                if let Some(Value::Object(map)) = items.get_mut(idx) {
                    map.insert("top_comments".to_string(), Value::Array(comments));
                    enriched += 1;
                }
            }
        }
        log(&format!("Enriched {enriched}/{} videos with comments", max_videos.min(items.len())));
    }

    pub fn ytdlp_comments_result(video_id: &str, max_comments: usize) -> (Vec<Value>, bool) {
        if !is_ytdlp_installed() {
            return (Vec::new(), false);
        }
        let cmd = wrap_ytdlp_cmd(&[
            "yt-dlp".to_string(),
            "--write-comments".to_string(),
            "--skip-download".to_string(),
            "--dump-single-json".to_string(),
            "--no-warnings".to_string(),
            "--ignore-config".to_string(),
            "--extractor-args".to_string(),
            format!("youtube:comment_sort=top;max_comments={max_comments},all,{max_comments}"),
            format!("https://www.youtube.com/watch?v={video_id}"),
        ]);
        let result = match run_ytdlp(&cmd, COMMENT_TIMEOUT) {
            Ok(r) => r,
            Err(e) => {
                log(&format!("yt-dlp comment fetch failed for {video_id}: {}", e.message));
                return (Vec::new(), false);
            }
        };
        if result.returncode != 0 || result.stdout.is_empty() {
            log(&format!(
                "yt-dlp comment fetch failed for {video_id} (exit {})",
                result.returncode
            ));
            return (Vec::new(), false);
        }
        let payload: Value = match serde_json::from_str(&result.stdout) {
            Ok(v) => v,
            Err(e) => {
                log(&format!("yt-dlp comment JSON parse failed for {video_id}: {e}"));
                return (Vec::new(), false);
            }
        };
        let raw_comments = payload.get("comments").and_then(Value::as_array).cloned().unwrap_or_default();
        let mut comments: Vec<Value> = Vec::new();
        for c in raw_comments.iter().take(max_comments) {
            let text = val_str(c, "text");
            if text.is_empty() {
                continue;
            }
            comments.push(json!({
                "author": val_str(c, "author"),
                "text": truncate_chars(&text, 400),
                "likes": c.get("like_count").and_then(Value::as_i64).unwrap_or(0),
                "date": val_str(c, "_time_text")
            }));
        }
        (comments, true)
    }

    pub fn fetch_video_comments_ytdlp(video_id: &str, max_comments: usize) -> Vec<Value> {
        ytdlp_comments_result(video_id, max_comments).0
    }

    pub fn fetch_video_comments(video_id: &str, token: &str, max_comments: usize) -> Vec<Value> {
        let (ytdlp_comments, ran_cleanly) = ytdlp_comments_result(video_id, max_comments);
        if !ytdlp_comments.is_empty() {
            return ytdlp_comments;
        }
        if ran_cleanly || token.is_empty() {
            return Vec::new();
        }
        let video_url = format!("https://www.youtube.com/watch?v={video_id}");
        let params = vec![("url".to_string(), video_url)];
        let headers = scrapecreators_headers(token);
        let data = match http_get_json(
            &format!("{SCRAPECREATORS_YT_BASE}/video/comments"),
            &params,
            &headers,
            30,
            2,
        ) {
            Ok(d) => d,
            Err(e) => {
                log(&format!("Comment fetch error for {video_id}: {}", e.message));
                return Vec::new();
            }
        };
        let raw_comments = data
            .get("comments")
            .or_else(|| data.get("data"))
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let mut comments = Vec::new();
        for c in raw_comments.iter().take(max_comments) {
            let text = first_nonempty_string(c, &["text", "body", "content"]).unwrap_or_default();
            if text.is_empty() {
                continue;
            }
            let author = match c.get("author").or_else(|| c.get("author_name")) {
                Some(Value::Object(a)) => {
                    first_nonempty_string(&Value::Object(a.clone()), &["name", "handle"])
                        .unwrap_or_default()
                }
                Some(v) => value_to_plain_string(v),
                None => String::new(),
            };
            let engagement = c.get("engagement").and_then(Value::as_object);
            let likes_val = c
                .get("likes")
                .cloned()
                .filter(|v| !v.is_null())
                .or_else(|| {
                    engagement.and_then(|e| e.get("likes")).cloned()
                })
                .unwrap_or(json!(0));
            let likes = if json_truthy(Some(&likes_val)) {
                likes_val
            } else {
                c.get("vote_count").cloned().unwrap_or(json!(0))
            };
            let date = first_nonempty_string(
                c,
                &["date", "published_at", "publishedTime", "publishedTimeText"],
            )
            .map(Value::String)
            .unwrap_or_else(|| Value::String(String::new()));
            comments.push(json!({
                "author": author,
                "text": truncate_chars(&text, 400),
                "likes": likes,
                "date": date
            }));
        }
        comments
    }

    pub fn search_youtube_sc(
        topic: &str,
        from_date: &str,
        to_date: &str,
        depth: &str,
        token: Option<&str>,
    ) -> Value {
        let _ = to_date;
        let token = match token {
            Some(t) if !t.is_empty() => t,
            _ => return json!({"items": [], "error": "No SCRAPECREATORS_API_KEY configured"}),
        };
        let count = depth_config(depth);
        let core_topic = extract_core_subject(topic);
        log(&format!(
            "Searching YouTube via ScrapeCreators for '{core_topic}' (depth={depth})"
        ));
        let raw_items = sc_youtube_search(&core_topic, token);
        if raw_items.is_empty() {
            log("SC YouTube search returned 0 results");
            return json!({"items": []});
        }
        let mut items: Vec<Value> = Vec::new();
        for raw in raw_items.iter().take(count) {
            let video_id = first_nonempty_string(raw, &["id", "video_id", "videoId"]).unwrap_or_default();
            let title = val_str(raw, "title");
            let channel = first_nonempty_string(raw, &["channel", "channel_name", "uploader"])
                .unwrap_or_default();
            let description = truncate_chars(&val_str(raw, "description"), 500);
            let view_count = raw
                .get("view_count")
                .filter(|v| json_truthy(Some(*v)))
                .or_else(|| raw.get("views"))
                .and_then(Value::as_i64)
                .unwrap_or(0);
            let like_count = raw
                .get("like_count")
                .filter(|v| json_truthy(Some(*v)))
                .or_else(|| raw.get("likes"))
                .and_then(Value::as_i64)
                .unwrap_or(0);
            let comment_count = raw
                .get("comment_count")
                .filter(|v| json_truthy(Some(*v)))
                .or_else(|| raw.get("comments"))
                .and_then(Value::as_i64)
                .unwrap_or(0);
            let mut date_str = first_nonempty_string(raw, &["upload_date", "date", "published_at"])
                .unwrap_or_default();
            if date_str.len() == 8 && date_str.chars().all(|c| c.is_ascii_digit()) {
                date_str = format!(
                    "{}-{}-{}",
                    &date_str[0..4],
                    &date_str[4..6],
                    &date_str[6..8]
                );
            } else if date_str.contains('T') && date_str.chars().count() >= 10 {
                date_str = date_str.chars().take(10).collect();
            }
            let mut url = val_str(raw, "url");
            if url.is_empty() && !video_id.is_empty() {
                url = format!("https://www.youtube.com/watch?v={video_id}");
            }
            let relevance = token_overlap_relevance(&core_topic, &format!("{title} {description}"), &[]);
            let why = if title.is_empty() {
                format!("YouTube: {core_topic}")
            } else {
                format!("YouTube: {}", truncate_chars(&title, 60))
            };
            items.push(json!({
                "video_id": video_id,
                "title": title,
                "url": url,
                "channel_name": channel,
                "date": if date_str.is_empty() { Value::Null } else { Value::String(date_str) },
                "engagement": {
                    "views": view_count,
                    "likes": like_count,
                    "comments": comment_count
                },
                "duration": raw.get("duration").cloned().unwrap_or(Value::Null),
                "relevance": relevance,
                "why_relevant": why,
                "description": description
            }));
        }
        let recent: Vec<Value> = items
            .iter()
            .filter(|i| {
                i.get("date")
                    .and_then(Value::as_str)
                    .map(|d| d >= from_date)
                    .unwrap_or(false)
            })
            .cloned()
            .collect();
        if recent.len() >= 3 {
            items = recent;
            log(&format!("Found {} videos within date range", items.len()));
        } else {
            log(&format!(
                "Found {} videos ({} within date range, keeping all)",
                items.len(),
                recent.len()
            ));
        }
        items.sort_by(|a, b| {
            let av = a.pointer("/engagement/views").and_then(Value::as_i64).unwrap_or(0);
            let bv = b.pointer("/engagement/views").and_then(Value::as_i64).unwrap_or(0);
            bv.cmp(&av)
        });
        let limit = transcript_limit(depth);
        if limit > 0 && !items.is_empty() {
            let attempt_count = items.len().min(limit * 3);
            let in_window: Vec<Value> = items
                .iter()
                .filter(|i| {
                    i.get("date")
                        .and_then(Value::as_str)
                        .map(|d| d >= from_date)
                        .unwrap_or(false)
                })
                .cloned()
                .collect();
            let out_of_window: Vec<Value> = items
                .iter()
                .filter(|i| {
                    !i.get("date")
                        .and_then(Value::as_str)
                        .map(|d| d >= from_date)
                        .unwrap_or(false)
                })
                .cloned()
                .collect();
            log(&format!(
                "Fetching SC transcripts for up to {attempt_count} videos (target: {limit})"
            ));
            let ordered: Vec<Value> = in_window.into_iter().chain(out_of_window).take(attempt_count).collect();
            for target in ordered {
                let vid = val_str(&target, "video_id");
                if vid.is_empty() {
                    continue;
                }
                let transcript = sc_fetch_transcript(&vid, token).unwrap_or_default();
                let highlights = extract_transcript_highlights(&transcript, &core_topic, 5);
                for item in &mut items {
                    if val_str(item, "video_id") == vid {
                        if let Value::Object(map) = item {
                            map.insert("transcript_snippet".to_string(), Value::String(transcript.clone()));
                            map.insert(
                                "transcript_highlights".to_string(),
                                Value::Array(highlights.iter().cloned().map(Value::String).collect()),
                            );
                        }
                        break;
                    }
                }
            }
        } else {
            for item in &mut items {
                if let Value::Object(map) = item {
                    map.insert("transcript_snippet".to_string(), Value::String(String::new()));
                    map.insert("transcript_highlights".to_string(), Value::Array(Vec::new()));
                }
            }
        }
        log(&format!("SC YouTube: {} videos returned", items.len()));
        json!({"items": items})
    }

    pub fn sc_youtube_search(keyword: &str, token: &str) -> Vec<Value> {
        let params = vec![("query".to_string(), keyword.to_string())];
        let headers = scrapecreators_headers(token);
        match http_get_json(
            &format!("{SCRAPECREATORS_YT_BASE}/search"),
            &params,
            &headers,
            30,
            2,
        ) {
            Ok(data) => data
                .get("videos")
                .or_else(|| data.get("data"))
                .or_else(|| data.get("items"))
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default(),
            Err(e) => {
                log(&format!("SC YouTube search error: {}", e.message));
                Vec::new()
            }
        }
    }

    pub fn sc_segment_text(seg: &Value) -> String {
        match seg {
            Value::Object(obj) => obj.get("text").map(value_to_plain_string).unwrap_or_default(),
            other => value_to_plain_string(other),
        }
    }

    pub fn warn_low_sc_credits(data: &Value) {
        if let Some(credits) = data.get("credits_remaining").and_then(Value::as_f64) {
            if credits < SC_LOW_CREDIT_THRESHOLD {
                log(&format!(
                    "ScrapeCreators credits low: {} remaining (below {})",
                    credits as i64, SC_LOW_CREDIT_THRESHOLD as i64
                ));
            }
        }
    }

    pub fn sc_fetch_transcript(video_id: &str, token: &str) -> Option<String> {
        let video_url = format!("https://www.youtube.com/watch?v={video_id}");
        let params = vec![("url".to_string(), video_url)];
        let headers = scrapecreators_headers(token);
        let data = match http_get_json(
            &format!("{SCRAPECREATORS_YT_BASE}/video/transcript"),
            &params,
            &headers,
            30,
            1,
        ) {
            Ok(d) => d,
            Err(e) => {
                log(&format!("SC transcript error for {video_id}: {}", e.message));
                return None;
            }
        };
        warn_low_sc_credits(&data);
        let transcript_val = data.get("transcript").cloned().unwrap_or(Value::Null);
        if !json_truthy(Some(&transcript_val)) {
            return None;
        }
        let raw = match transcript_val {
            Value::String(s) => s,
            Value::Array(arr) => arr
                .iter()
                .map(sc_segment_text)
                .collect::<Vec<_>>()
                .join(" ")
                .trim()
                .to_string(),
            other => value_to_plain_string(&other),
        };
        let mut transcript = clean_vtt(&raw);
        let word_count = transcript.split_whitespace().count();
        if word_count > TRANSCRIPT_MAX_WORDS {
            let words: Vec<String> = transcript
                .split_whitespace()
                .take(TRANSCRIPT_MAX_WORDS)
                .map(str::to_string)
                .collect();
            transcript = format!("{}...", words.join(" "));
        }
        if transcript.is_empty() { None } else { Some(transcript) }
    }
}
