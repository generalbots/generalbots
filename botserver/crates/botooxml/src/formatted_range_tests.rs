use super::*;

fn run(run_id: usize, style_id: &str, text: &str) -> FormattedRun {
    FormattedRun {
        run_id,
        style_id: style_id.to_string(),
        text: text.to_string(),
        field: false,
        link: false,
        line_break_before: false,
    }
}

fn fixture() -> FormattedRangeRequest {
    FormattedRangeRequest {
        runs: vec![
            run(0, "bold", "Net "),
            run(1, "blue", "sales"),
            run(2, "plain", " 2026"),
        ],
        start_run: 0,
        end_run: 1,
        start_utf16: 2,
        end_utf16: 6,
        replacement: "w ".to_string(),
        expected_revision: Some(7),
        current_revision: Some(7),
    }
}

#[test]
fn replaces_across_two_runs_preserving_prefix_suffix_and_styles() {
    let result = match replace_formatted_range(&fixture()) {
        Ok(result) => result,
        Err(error) => panic!("fixture failed: {}", error.code()),
    };
    assert_eq!(result.combined_text, "New les 2026");
    assert_eq!(
        result.fragments,
        vec![
            FormattedFragment {
                run_id: 0,
                style_id: "bold".to_string(),
                text: "New ".to_string(),
            },
            FormattedFragment {
                run_id: 1,
                style_id: "blue".to_string(),
                text: "les".to_string(),
            },
            FormattedFragment {
                run_id: 2,
                style_id: "plain".to_string(),
                text: " 2026".to_string(),
            },
        ]
    );
}

#[test]
fn checked_utf16_boundaries_reject_a_split_surrogate_and_out_of_range() {
    assert_eq!(utf16_offset_to_byte("é", 1), Ok(2));
    assert_eq!(utf16_offset_to_byte("😀", 2), Ok(4));
    assert_eq!(utf16_offset_to_byte("😀", 1), Err(FormattedRangeError::SplitSurrogate));
    assert_eq!(
        utf16_offset_to_byte("txt", 9),
        Err(FormattedRangeError::SelectionOutOfRange)
    );
    assert_eq!(byte_to_utf16_offset("à & <β>", 9), Ok(7));
    assert_eq!(
        byte_to_utf16_offset("é", 1),
        Err(FormattedRangeError::InvalidEncoding)
    );

    let mut request = fixture();
    request.runs[0].text = "A😀B".to_string();
    request.runs[1].text = "CD".to_string();
    request.start_utf16 = 2;
    request.end_utf16 = 5;
    assert_eq!(
        replace_formatted_range(&request),
        Err(FormattedRangeError::SplitSurrogate)
    );
    request.start_utf16 = 1;
    let result = match replace_formatted_range(&request) {
        Ok(result) => result,
        Err(error) => panic!("emoji range failed: {}", error.code()),
    };
    assert_eq!(result.combined_text, "AXD");
}

#[test]
fn accented_escaped_repeated_text_keeps_whitespace() {
    let request = FormattedRangeRequest {
        runs: vec![
            run(0, "bold", "Café & "),
            run(1, "plain", "go go "),
            run(2, "plain", "go"),
        ],
        start_run: 0,
        end_run: 1,
        start_utf16: 4,
        end_utf16: 10,
        replacement: "<β> ".to_string(),
        expected_revision: None,
        current_revision: None,
    };
    let result = match replace_formatted_range(&request) {
        Ok(result) => result,
        Err(error) => panic!("accented fixture failed: {}", error.code()),
    };
    assert_eq!(result.combined_text, "Café<β> go go");
    assert_eq!(result.fragments[0].style_id, "bold");
    assert_eq!(result.fragments[0].text, "Café<β> ");
    assert_eq!(result.fragments[1].text, "go ");
    assert_eq!(result.fragments[2].text, "go");
}

#[test]
fn protected_fields_links_breaks_stale_revisions_and_anchors_are_refused() {
    let mut field = fixture();
    field.runs[1].field = true;
    assert_eq!(
        replace_formatted_range(&field),
        Err(FormattedRangeError::ProtectedField)
    );
    let mut link = fixture();
    link.runs[1].link = true;
    assert_eq!(
        replace_formatted_range(&link),
        Err(FormattedRangeError::ProtectedLink)
    );
    let mut line_break = fixture();
    line_break.runs[1].line_break_before = true;
    assert_eq!(
        replace_formatted_range(&line_break),
        Err(FormattedRangeError::ProtectedLineBreak)
    );
    let mut stale = fixture();
    stale.current_revision = Some(10);
    assert_eq!(
        replace_formatted_range(&stale),
        Err(FormattedRangeError::StaleRevision)
    );
    let mut missing = fixture();
    missing.end_run = 9;
    assert_eq!(
        replace_formatted_range(&missing),
        Err(FormattedRangeError::InvalidRunId)
    );
    let mut afar = fixture();
    afar.end_run = 2;
    assert_eq!(
        replace_formatted_range(&afar),
        Err(FormattedRangeError::NonAdjacentRuns)
    );
    let mut mismatch = fixture();
    mismatch.start_utf16 = 5;
    assert_eq!(
        replace_formatted_range(&mismatch),
        Err(FormattedRangeError::RunMismatch)
    );
}

#[test]
fn codec_matches_native_and_round_trips_refusals() {
    let encoded = encode_formatted_range_request(&fixture());
    let decoded = match decode_formatted_range_request(&encoded) {
        Ok(request) => request,
        Err(error) => panic!("decode failed: {}", error.code()),
    };
    assert_eq!(decoded, fixture());
    let native = match replace_formatted_range(&fixture()) {
        Ok(result) => result,
        Err(error) => panic!("native failed: {}", error.code()),
    };
    let text = plan_formatted_range_text(&String::from_utf8_lossy(&encoded));
    assert_eq!(text.as_bytes(), encode_formatted_range_result(&native).as_slice());
    assert_eq!(text.as_bytes(), encode_formatted_range_result(&native).as_slice());

    let mut stale = fixture();
    stale.current_revision = Some(8);
    let refused = plan_formatted_range_text(&String::from_utf8_lossy(
        &encode_formatted_range_request(&stale),
    ));
    assert!(refused.contains("status=error"));
    assert!(refused.contains("code=stale-revision"));
    assert!(plan_formatted_range_text("bad\n").contains("code=invalid-encoding"));
    let mut field = fixture();
    field.runs[0].field = true;
    let protected = plan_formatted_range_text(&String::from_utf8_lossy(
        &encode_formatted_range_request(&field),
    ));
    assert!(protected.contains("code=protected-field"));
}
