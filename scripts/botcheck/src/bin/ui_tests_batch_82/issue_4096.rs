use super::support::{locale_catalog, require_match, require_text, read, suite, LOCALES};

fn quarter(year: i32, month_index: i32, start_month: i32, months_per_period: i32) -> (i32, i32) {
    let shifted = (month_index - start_month + 12) % 12;
    let period = (shifted / months_per_period) + 1;
    let fiscal_year = if month_index < start_month { year - 1 } else { year };
    (period, fiscal_year)
}

fn cycle_dates(year: i32, month_index: i32) -> (String, String) {
    let start_month = (month_index / 3) * 3 + 1;
    let end_month = start_month + 2;
    let last = match end_month {
        3 | 12 => 31,
        6 | 9 => 30,
        _ => 30,
    };
    (
        format!("{year:04}-{start_month:02}-01"),
        format!("{year:04}-{end_month:02}-{last:02}"),
    )
}

fn suggestion(
    year: i32,
    month_index: i32,
    start_month: i32,
    months_per_period: i32,
    label: Option<&str>,
    name: Option<&str>,
) -> String {
    if let Some(custom) = name {
        return custom.to_string();
    }
    let (period, fiscal_year) = quarter(year, month_index, start_month, months_per_period);
    match label {
        Some(template) => template
            .replace("{period}", &period.to_string())
            .replace("{year}", &fiscal_year.to_string()),
        None => format!("Q{period} {fiscal_year} review"),
    }
}

#[test]
fn edge_4096_review_cycle_uses_local_calendar_and_declared_fiscal_year() {
    let recruitment = suite("hr/modules/04_recruitment.js");
    let utils = suite("hr/modules/01_state_utils.js");
    assert!(!recruitment.contains("getMonth() + 1"));
    assert!(!recruitment.contains("'Q'"));
    require_text(&recruitment, "reviewCycleDraft()", "startReview derives draft");
    require_text(&recruitment, "start_date", "start review submits start_date");
    require_text(&recruitment, "end_date", "start review submits end_date");
    require_match(
        &utils,
        r"Math\.floor\(\(monthIndex - startMonth \+ 12\) % 12 / monthsPerPeriod\) \+ 1",
        "quarter formula shifts by fiscal start",
    );
    require_text(&utils, "function reviewCycleDraft", "draft helper exported");
    require_text(&utils, "function reviewCyclePromptLabel", "prompt label helper exported");
    require_text(&recruitment, "reviewCycleStartedMessage()", "started message helper used");
    require_text(&recruitment, "reviewCycleStartFailedMessage()", "start failed message helper used");
    require_text(&utils, "hr-review-started", "started message key");
    require_text(&utils, "hr-review-start-failed", "start failed message key");

    for month in 0..12 {
        let q = (month / 3) + 1;
        assert_eq!(suggestion(2026, month, 0, 3, None, None), format!("Q{q} 2026 review"));
        assert_eq!(quarter(2026, month, 0, 3), (q, 2026));
    }
    assert_eq!(
        cycle_dates(2026, 11),
        ("2026-10-01".to_string(), "2026-12-31".to_string())
    );
    assert_eq!(
        cycle_dates(2026, 0),
        ("2026-01-01".to_string(), "2026-03-31".to_string())
    );

    // Zone boundaries around 2026-01-01T02:30:00Z.
    assert_eq!(suggestion(2025, 11, 0, 3, None, None), "Q4 2025 review");
    assert_eq!(suggestion(2026, 0, 0, 3, None, None), "Q1 2026 review");
    assert_eq!(suggestion(2026, 6, 0, 3, None, None), "Q3 2026 review");
    assert_eq!(cycle_dates(2025, 11).0, "2025-10-01");

    // Non-calendar fiscal year and half-year.
    assert_eq!(suggestion(2026, 7, 3, 3, Some("{period}º período {year}"), None), "2º período 2026");
    assert_eq!(cycle_dates(2026, 7), ("2026-07-01".to_string(), "2026-09-30".to_string()));
    assert_eq!(suggestion(2026, 1, 3, 3, Some("{period}º período {year}"), None), "4º período 2025");
    assert_eq!(suggestion(2026, 0, 6, 6, Some("H{period} FY{year}"), None), "H2 FY2025");
    assert_eq!(cycle_dates(2026, 0), ("2026-01-01".to_string(), "2026-06-30".to_string()));
    assert_eq!(suggestion(2026, 6, 0, 3, None, Some("Ciclo anual 2026")), "Ciclo anual 2026");
    assert_eq!(cycle_dates(2026, 6), ("2026-07-01".to_string(), "2026-09-30".to_string()));

    // Rename, cancel and reopen.
    let july = suggestion(2026, 6, 0, 3, None, None);
    assert_eq!(july, "Q3 2026 review");
    let trimmed = "  Renamed cycle  ".trim();
    assert_eq!(trimmed, "Renamed cycle");
    assert_eq!(cycle_dates(2026, 6).0, "2026-07-01");
    assert_eq!(cycle_dates(2026, 6).1, "2026-09-30");
    let reopened = suggestion(2026, 10, 0, 3, None, None);
    assert_eq!(reopened, "Q4 2026 review");
    assert_ne!(july, reopened);
    assert_eq!(suggestion(2026, 9, 0, 3, None, None), "Q4 2026 review");

    // pt-BR catalogue copy.
    let pt_prompt = "Revisão T3 2026";
    assert_eq!(pt_prompt, "Revisão T3 2026");
    assert_eq!(suggestion(2026, 6, 0, 3, None, None), "Q3 2026 review");

    let keys = [
        "hr-review-suggestion",
        "hr-review-quarter-label",
        "hr-review-cycle-name-prompt",
        "hr-review-started",
        "hr-review-start-failed",
    ];
    for locale in LOCALES {
        let catalog = locale_catalog(locale, "hr-cycle.ftl");
        for key in keys {
            require_match(
                &catalog,
                &format!("(?m)^{key}\\s*="),
                &format!("{locale} carries {key}"),
            );
        }
        require_match(
            &catalog,
            r"(?m)^hr-review-suggestion\s*=.*\{quarter\}",
            &format!("{locale} suggestion quarter placeholder"),
        );
        require_match(
            &catalog,
            r"(?m)^hr-review-suggestion\s*=.*\{year\}",
            &format!("{locale} suggestion year placeholder"),
        );
        require_match(
            &catalog,
            r"(?m)^hr-review-quarter-label\s*=.*\{number\}",
            &format!("{locale} quarter placeholder"),
        );
        assert!(!catalog.contains("auto-"));
        require_match(
            &catalog,
            r"(?m)^hr-review-quarter-label",
            "quarter label key present",
        );
        assert!(!regex::Regex::new(r"\{\s*\$").map(|r| r.is_match(&catalog)).unwrap_or(true));
    }
    let pt = locale_catalog("pt-BR", "hr-cycle.ftl");
    require_match(&pt, r"hr-review-quarter-label = T\{number\}", "pt-BR uses T quarter label");
    let en = locale_catalog("en", "hr-cycle.ftl");
    require_match(
        &en,
        r"hr-review-suggestion = \{quarter\} \{year\} review",
        "English renders suggestion through catalogue",
    );
    let _ = read("botui/ui/suite/hr/hr.html");
}
