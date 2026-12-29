//! Bounded text protocol for the shared report-schedule time preview (#4841).
//!
//! Native tests, the wasm32 leaf crate and the browser worker exchange the
//! same `gb-sheet-report-time-v1` request and response bytes. The format is
//! deliberately flat (tab-separated lines) so the wasm build pulls no
//! serializer.

use super::report_schedule::{
    preview_report_occurrence, validate_report_time_policy, ReportScheduleTimePolicy,
    DEFAULT_REPEATED_POLICY, DEFAULT_SKIPPED_POLICY,
};

pub const REQUEST_HEADER: &str = "gb-sheet-report-time-v1";
pub const RESPONSE_HEADER: &str = "gb-sheet-report-time-response-v1";
pub const MAX_INPUT_BYTES: usize = 16 * 1024;
pub const MAX_OUTPUT_BYTES: usize = 8 * 1024;

pub fn preview_report_occurrence_text(input: &str) -> Result<String, String> {
    if input.len() > MAX_INPUT_BYTES {
        return Err("too-large".to_string());
    }
    let request = decode_request(input)?;
    let response = match preview_report_occurrence(&request.policy, request.now_ms) {
        Ok(preview) => {
            let mut out = String::new();
            out.push_str(RESPONSE_HEADER);
            out.push('\n');
            out.push_str("STATUS\tok\n");
            out.push_str(&format!("NEXT_MS\t{}\n", preview.next_ms));
            out.push_str(&format!("NEXT_LOCAL\t{}\n", preview.next_local));
            out.push_str(&format!("TIMEZONE\t{}\n", preview.timezone));
            out.push_str(&format!("SKIPPED\t{}\n", preview.skipped));
            out.push_str(&format!("REPEATED\t{}\n", preview.repeated));
            out.push_str(&format!("SKIPPED_POLICY\t{}\n", preview.skipped_policy));
            out.push_str(&format!("REPEATED_POLICY\t{}\n", preview.repeated_policy));
            out
        }
        Err(code) => {
            let mut out = String::new();
            out.push_str(RESPONSE_HEADER);
            out.push('\n');
            out.push_str("STATUS\tinvalid\n");
            out.push_str(&format!("ERROR\t{}\n", clean(&code)));
            out
        }
    };
    if response.len() > MAX_OUTPUT_BYTES {
        return Err("too-large".to_string());
    }
    Ok(response)
}

pub struct DecodedReportRequest {
    pub policy: ReportScheduleTimePolicy,
    pub now_ms: i64,
}

pub fn encode_request(policy: &ReportScheduleTimePolicy, now_ms: i64) -> Result<String, String> {
    validate_report_time_policy(policy)?;
    let mut out = String::new();
    out.push_str(REQUEST_HEADER);
    out.push('\n');
    out.push_str(&format!("FREQUENCY\t{}\n", clean(&policy.frequency)));
    out.push_str(&format!("TIME\t{}\n", clean(&policy.time_of_day)));
    out.push_str(&format!("DAY_OF_WEEK\t{}\n", policy.day_of_week.unwrap_or(1)));
    out.push_str(&format!("DAY_OF_MONTH\t{}\n", policy.day_of_month.unwrap_or(1)));
    out.push_str(&format!("TIMEZONE\t{}\n", clean(&policy.timezone)));
    out.push_str(&format!("NOW_MS\t{}\n", now_ms));
    let skipped = if policy.skipped_policy.is_empty() {
        DEFAULT_SKIPPED_POLICY
    } else {
        policy.skipped_policy.as_str()
    };
    let repeated = if policy.repeated_policy.is_empty() {
        DEFAULT_REPEATED_POLICY
    } else {
        policy.repeated_policy.as_str()
    };
    out.push_str(&format!("SKIPPED_POLICY\t{}\n", clean(skipped)));
    out.push_str(&format!("REPEATED_POLICY\t{}\n", clean(repeated)));
    Ok(out)
}

pub fn decode_request(input: &str) -> Result<DecodedReportRequest, String> {
    let mut lines = input.lines();
    let header = lines.next().ok_or_else(|| "malformed-encoding".to_string())?;
    if header.trim_end() != REQUEST_HEADER {
        return Err("malformed-encoding".to_string());
    }
    let mut frequency = String::new();
    let mut time_of_day = String::new();
    let mut day_of_week = 1_i32;
    let mut day_of_month = 1_i32;
    let mut timezone = "UTC".to_string();
    let mut now_ms: Option<i64> = None;
    let mut skipped_policy = DEFAULT_SKIPPED_POLICY.to_string();
    let mut repeated_policy = DEFAULT_REPEATED_POLICY.to_string();
    for line in lines {
        if line.is_empty() {
            continue;
        }
        let (key, value) = line
            .split_once('\t')
            .ok_or_else(|| "malformed-encoding".to_string())?;
        match key {
            "FREQUENCY" => frequency = value.trim().to_string(),
            "TIME" => time_of_day = value.trim().to_string(),
            "DAY_OF_WEEK" => {
                day_of_week = value
                    .trim()
                    .parse()
                    .map_err(|_| "malformed-encoding".to_string())?;
            }
            "DAY_OF_MONTH" => {
                day_of_month = value
                    .trim()
                    .parse()
                    .map_err(|_| "malformed-encoding".to_string())?;
            }
            "TIMEZONE" => timezone = value.trim().to_string(),
            "NOW_MS" => {
                now_ms = Some(
                    value
                        .trim()
                        .parse()
                        .map_err(|_| "malformed-encoding".to_string())?,
                );
            }
            "SKIPPED_POLICY" => skipped_policy = value.trim().to_string(),
            "REPEATED_POLICY" => repeated_policy = value.trim().to_string(),
            _ => return Err("malformed-encoding".to_string()),
        }
    }
    let now_ms = now_ms.ok_or_else(|| "malformed-encoding".to_string())?;
    if frequency.is_empty() || time_of_day.is_empty() {
        return Err("malformed-encoding".to_string());
    }
    Ok(DecodedReportRequest {
        policy: ReportScheduleTimePolicy {
            frequency,
            time_of_day,
            day_of_week: Some(day_of_week),
            day_of_month: Some(day_of_month),
            timezone,
            skipped_policy,
            repeated_policy,
        },
        now_ms,
    })
}

fn clean(value: &str) -> String {
    value
        .chars()
        .filter(|ch| *ch != '\t' && *ch != '\n' && *ch != '\r')
        .take(128)
        .collect()
}
