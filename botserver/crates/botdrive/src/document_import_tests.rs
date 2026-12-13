use super::*;

#[test]
fn every_kind_uses_the_endpoint_cap() {
    for (kind, class) in [
        (DocumentImportKind::Docs, UploadClass::DocumentImport),
        (DocumentImportKind::Slides, UploadClass::PresentationImport),
        (DocumentImportKind::Sheets, UploadClass::SpreadsheetImport),
        (DocumentImportKind::Drive, UploadClass::DocumentImport),
    ] {
        assert_eq!(kind.upload_class(), class);
        assert_eq!(kind.max_bytes(), upload_policy::max_bytes(class) as u64);
    }
}

#[test]
fn the_time_cap_can_only_tighten_the_default() {
    assert_eq!(max_millis_from(None), DEFAULT_MAX_MILLIS);
    assert_eq!(max_millis_from(Some("")), DEFAULT_MAX_MILLIS);
    assert_eq!(max_millis_from(Some("0")), DEFAULT_MAX_MILLIS);
    assert_eq!(max_millis_from(Some("abc")), DEFAULT_MAX_MILLIS);
    assert_eq!(max_millis_from(Some("1500")), 1500);
    let doubled = (DEFAULT_MAX_MILLIS * 2).to_string();
    assert_eq!(max_millis_from(Some(doubled.as_str())), DEFAULT_MAX_MILLIS);
}

#[test]
fn the_clock_refuses_only_after_the_limit() {
    let limit = 10;
    let fresh = ImportClock::new(Instant::now(), limit);
    assert!(fresh.check().is_ok());
    let expired = ImportClock::new(Instant::now() - Duration::from_millis(limit + 1), limit);
    match expired.check() {
        Err(ImportLimitError::TimedOut {
            elapsed_ms,
            max_millis,
        }) => {
            assert!(elapsed_ms > limit);
            assert_eq!(max_millis, limit);
        }
        other => panic!("expected a timeout, got {other:?}"),
    }
}

#[test]
fn refusals_are_content_free_and_keep_the_http_contract() {
    const SECRET: &str = "confidential-salary-sheet.xlsx";
    let cases = [
        (
            ImportLimitError::TooLarge {
                bytes: 26,
                max_bytes: 25,
            },
            StatusCode::PAYLOAD_TOO_LARGE,
        ),
        (
            ImportLimitError::TooManyRows {
                rows: 251,
                max_rows: 250,
            },
            StatusCode::PAYLOAD_TOO_LARGE,
        ),
        (
            ImportLimitError::TooManyPages {
                pages: 6,
                max_pages: 5,
            },
            StatusCode::PAYLOAD_TOO_LARGE,
        ),
        (
            ImportLimitError::TimedOut {
                elapsed_ms: 121_000,
                max_millis: 120_000,
            },
            StatusCode::TOO_MANY_REQUESTS,
        ),
        (
            ImportLimitError::ReadTimedOut { timeout_secs: 30 },
            StatusCode::GATEWAY_TIMEOUT,
        ),
        (
            ImportLimitError::SizeUnknown { max_bytes: 25 },
            StatusCode::SERVICE_UNAVAILABLE,
        ),
    ];
    for (error, status) in cases {
        assert_eq!(error.status_code(), status);
        assert!(error.i18n_key().starts_with("office.admission."));
        let body = error.json_body().to_string();
        assert!(!body.contains(SECRET));
        assert!(!body.contains("tenant"));
        assert!(!error.to_string().contains(SECRET));
    }
}

#[test]
fn the_guard_budget_never_exceeds_the_kind_cap() {
    let guard = ImportGuard::new(DocumentImportKind::Sheets);
    assert!(guard.max_bytes() <= DocumentImportKind::Sheets.max_bytes());
    assert!(guard.max_millis() > 0);
    assert!(guard.check_bytes(1).is_ok());
    assert!(guard.check_bytes(guard.max_bytes() + 1).is_err());
}
