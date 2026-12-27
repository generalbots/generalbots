use super::*;

fn fixture() -> ResolveRevisionRequest {
    ResolveRevisionRequest {
        runs: vec![
            MarkedRun {
                text: "Pay ".to_string(),
                bold: true,
                italic: false,
                underline: false,
                protected: false,
                mark: None,
            },
            MarkedRun {
                text: "now".to_string(),
                bold: true,
                italic: false,
                underline: false,
                protected: false,
                mark: Some(RevisionMark {
                    kind: RevisionKind::Delete,
                    id: "10".to_string(),
                }),
            },
            MarkedRun {
                text: "later".to_string(),
                bold: true,
                italic: false,
                underline: false,
                protected: false,
                mark: Some(RevisionMark {
                    kind: RevisionKind::Insert,
                    id: "11".to_string(),
                }),
            },
        ],
        selection_start: 4,
        selection_end: 7,
        action: ResolveAction::View(RevisionView::Markup),
    }
}

#[test]
fn fixture_views_have_original_final_and_two_pending_ids() {
    let mut request = fixture();
    request.action = ResolveAction::View(RevisionView::Original);
    let original = match resolve_text_revision(&request) {
        Ok(result) => result,
        Err(error) => panic!("original failed: {}", error.code()),
    };
    assert_eq!(original.text(), "Pay now");
    assert_eq!(original.original_text, "Pay now");
    assert_eq!(original.final_text, "Pay later");
    assert!(original.pending_revisions.contains(&"10".to_string()));
    assert!(original.pending_revisions.contains(&"11".to_string()));
    assert!(original.runs.iter().all(|run| run.bold));

    request.action = ResolveAction::View(RevisionView::Final);
    let final_view = match resolve_text_revision(&request) {
        Ok(result) => result,
        Err(error) => panic!("final failed: {}", error.code()),
    };
    assert_eq!(final_view.text(), "Pay later");
    assert_eq!(final_view.runs.len(), 2);
}

#[test]
fn four_single_decisions_retain_or_drop_the_right_text() {
    let cases = [
        (RevisionKind::Insert, RevisionDecision::Accept, "Pay nowlater"),
        (RevisionKind::Insert, RevisionDecision::Reject, "Pay now"),
        (RevisionKind::Delete, RevisionDecision::Accept, "Pay later"),
        (RevisionKind::Delete, RevisionDecision::Reject, "Pay nowlater"),
    ];
    for (kind, decision, expected) in cases {
        let mut request = fixture();
        let target = if kind == RevisionKind::Insert { "11" } else { "10" };
        let other = if kind == RevisionKind::Insert { "10" } else { "11" };
        request.action = ResolveAction::Decide {
            kind,
            revision_id: target.to_string(),
            decision,
        };
        let result = match resolve_text_revision(&request) {
            Ok(result) => result,
            Err(error) => panic!("decision failed: {}", error.code()),
        };
        assert_eq!(result.text(), expected);
        assert_eq!(result.dropped_revisions, vec![target.to_string()]);
        assert_eq!(result.pending_revisions, vec![other.to_string()]);
        assert!(
            result.runs.iter().any(|run| run.text == "Pay ")
                && result.runs.iter().all(|run| run.mark.is_none() || run.mark.as_ref().map(|m| m.id.as_str()) == Some(other))
        );
    }
}

#[test]
fn selection_crossing_protected_field_is_refused_in_both_builds() {
    let mut request = fixture();
    request.runs.push(MarkedRun {
        text: "12".to_string(),
        bold: false,
        italic: false,
        underline: false,
        protected: true,
        mark: None,
    });
    request.selection_start = 4;
    request.selection_end = 12;
    assert_eq!(
        resolve_text_revision(&request),
        Err(RevisionError::SelectionProtectedField)
    );
    request.action = ResolveAction::View(RevisionView::Original);
    request.selection_start = 12;
    request.selection_end = 12;
    assert_eq!(
        resolve_text_revision(&request),
        Err(RevisionError::SelectionProtectedField)
    );
}

#[test]
fn line_codec_round_trips_unicode_protected_and_errors() {
    let mut request = fixture();
    request.runs[0].text = "à & <β> ".to_string();
    request.runs[0].protected = true;
    request.action = ResolveAction::Decide {
        kind: RevisionKind::Delete,
        revision_id: "10".to_string(),
        decision: RevisionDecision::Reject,
    };
    request.selection_start = 0;
    request.selection_end = 0;
    let encoded = encode_resolve_request(&request);
    let decoded = decode_resolve_request(&encoded);
    assert_eq!(decoded, Ok(request));
    let result = match decode_resolve_request(&encoded).and_then(|req| resolve_text_revision(&req)) {
        Ok(result) => result,
        Err(error) => panic!("resolve failed: {}", error.code()),
    };
    let encoded_result = encode_resolve_result(&result);
    let decoded_result = decode_resolve_result(&encoded_result);
    assert_eq!(decoded_result, Ok(result));
    let error = encode_resolve_error(RevisionError::SelectionProtectedField);
    assert_eq!(
        std::str::from_utf8(&error),
        Ok("GBRV1\nstatus=error\ncode=selection-protected-field\n")
    );
}

#[test]
fn missing_revision_and_bad_selection_are_typed_refusals() {
    let mut request = fixture();
    request.action = ResolveAction::Decide {
        kind: RevisionKind::Insert,
        revision_id: "99".to_string(),
        decision: RevisionDecision::Accept,
    };
    assert_eq!(
        resolve_text_revision(&request),
        Err(RevisionError::RevisionNotFound)
    );
    request.action = ResolveAction::View(RevisionView::Final);
    request.selection_end = 99;
    assert_eq!(
        resolve_text_revision(&request),
        Err(RevisionError::SelectionOutOfRange)
    );
    assert_eq!(
        decode_resolve_request(b"GBRV1\nselection=0:0\naction=view\nview=bogus\n"),
        Err(RevisionError::InvalidView)
    );
}
