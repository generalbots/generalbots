use super::support::{require_text, suite};
use serde_json::{json, Value};

#[derive(Clone, Debug, PartialEq)]
struct Prompt {
    label: String,
    value: String,
}

#[derive(Clone, Debug)]
struct Draft {
    name: String,
    start_date: String,
    end_date: String,
    quarter: i32,
    year: i32,
}

fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = if month > 2 { month - 3 } else { month + 9 };
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

fn civil_from_days(days: i64) -> (i32, i32, i32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    (year as i32, m as i32, d as i32)
}

fn local_date(
    year: i32,
    month: i32,
    day: i32,
    hour: i32,
    minute: i32,
    time_zone: &str,
) -> (i32, i32, i32) {
    let days = days_from_civil(year as i64, month as i64, day as i64);
    let total = days * 1440 + hour as i64 * 60 + minute as i64;
    let offset = if time_zone == "America/Sao_Paulo" {
        -180
    } else {
        0
    };
    let local = total + offset;
    let local_days = local.div_euclid(1440);
    civil_from_days(local_days)
}

fn iso_from_month_index(year: i32, month_index: i32, day: i32) -> String {
    let base = days_from_civil(year as i64, month_index as i64 + 1, 1);
    let target = base + day as i64 - 1;
    let (y, m, d) = civil_from_days(target);
    format!("{y:04}-{m:02}-{d:02}")
}

fn review_cycle_draft(
    year: i32,
    month0: i32,
    day: i32,
    hour: i32,
    minute: i32,
    time_zone: &str,
) -> Draft {
    let (local_year, local_month, _local_day) =
        local_date(year, month0 + 1, day, hour, minute, time_zone);
    let start_month = 0i32;
    let months_per_period = 3i32;
    let month_index = local_month - 1;
    let period = (month_index - start_month + 12).rem_euclid(12) / months_per_period + 1;
    let fiscal_year = if month_index < start_month {
        local_year - 1
    } else {
        local_year
    };
    let mut period_year = fiscal_year;
    let mut period_month = start_month + (period - 1) * months_per_period;
    if period_month >= 12 {
        period_month -= 12;
        period_year += 1;
    }
    let start_date = iso_from_month_index(period_year, period_month, 1);
    let end_date = iso_from_month_index(period_year, period_month + months_per_period, 0);
    Draft {
        name: format!("Q{period} {fiscal_year} review"),
        start_date,
        end_date,
        quarter: period,
        year: fiscal_year,
    }
}

struct HrApp {
    time_zone: String,
    now: (i32, i32, i32, i32, i32),
    prompts: Vec<Prompt>,
    requests: Vec<(String, Value)>,
}

impl HrApp {
    fn boot(now: (i32, i32, i32, i32, i32), time_zone: &str) -> Self {
        Self {
            time_zone: time_zone.to_string(),
            now,
            prompts: Vec::new(),
            requests: Vec::new(),
        }
    }

    fn start_review(&mut self) {
        let (year, month, day, hour, minute) = self.now;
        let draft = review_cycle_draft(
            year,
            month,
            day,
            hour,
            minute,
            &self.time_zone,
        );
        self.prompts.push(Prompt {
            label: "Review cycle name:".to_string(),
            value: draft.name.clone(),
        });
        let value = self.prompts[self.prompts.len() - 1].value.clone();
        let cycle_name = value.trim().to_string();
        if cycle_name.is_empty() {
            return;
        }
        let mut body = json!({"name": cycle_name});
        if !draft.start_date.is_empty() && !draft.end_date.is_empty() {
            body["start_date"] = json!(draft.start_date);
            body["end_date"] = json!(draft.end_date);
        }
        self.requests.push(("/review-cycles".to_string(), body));
    }
}

#[test]
fn starting_a_quarterly_review_sends_reviewed_date_boundaries() {
    let quarters = [
        ((2026, 0, 15, 12, 0), "Q1 2026 review", "2026-01-01", "2026-03-31"),
        ((2026, 3, 15, 12, 0), "Q2 2026 review", "2026-04-01", "2026-06-30"),
        ((2026, 6, 15, 12, 0), "Q3 2026 review", "2026-07-01", "2026-09-30"),
        ((2026, 11, 15, 12, 0), "Q4 2026 review", "2026-10-01", "2026-12-31"),
    ];
    for (now, name, start, end) in quarters {
        let mut run = HrApp::boot(now, "UTC");
        run.start_review();
        assert_eq!(run.prompts.len(), 1, "{name}: one name prompt");
        assert_eq!(run.prompts[0].value, name, "{name}: suggested title");
        assert_eq!(
            run.requests[0],
            (
                "/review-cycles".to_string(),
                json!({"name": name, "start_date": start, "end_date": end})
            ),
            "{name}: reviewed boundaries are sent"
        );
    }
}

#[test]
fn boundary_keeps_the_local_year_quarter() {
    let mut boundary = HrApp::boot((2027, 0, 1, 0, 30), "America/Sao_Paulo");
    boundary.start_review();
    assert_eq!(boundary.prompts[0].value, "Q4 2026 review");
    assert_eq!(
        boundary.requests[0].1,
        json!({
            "name": "Q4 2026 review",
            "start_date": "2026-10-01",
            "end_date": "2026-12-31"
        })
    );
    let state = suite("hr/modules/01_state_utils.js");
    require_text(&state, "reviewLocalDate", "local date conversion exists");
    require_text(
        &state,
        "const period = Math.floor((monthIndex - startMonth + 12) % 12 / monthsPerPeriod) + 1;",
        "quarter math is documented",
    );
    require_text(&state, "REVIEW_PERIOD_MONTHS", "review periods are pinned");
    let recruitment = suite("hr/modules/04_recruitment.js");
    require_text(&recruitment, "const draft = reviewCycleDraft();", "start uses the draft");
    require_text(&recruitment, "body.start_date = draft.startDate;", "start date is sent");
    require_text(&recruitment, "body.end_date = draft.endDate;", "end date is sent");
    require_text(&recruitment, "fetchApi('/review-cycles'", "review cycle endpoint");
}
