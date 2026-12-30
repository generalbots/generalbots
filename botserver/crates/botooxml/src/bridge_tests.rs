use super::*;

fn id(seed: u8) -> OpaqueId {
    OpaqueId([seed; 16])
}

fn focus() -> HostFocus {
    HostFocus {
        node_id: 42,
        selection_start: 1,
        selection_end: 3,
        ime_composing: true,
    }
}

fn edit(start: usize, end: usize, text: &str) -> BridgeOperation {
    BridgeOperation::ApplyTextEdit {
        start_byte: start,
        end_byte: end,
        replacement: text.to_string(),
        composition_id: None,
    }
}

#[test]
fn fixture_round_trips_and_native_wasm_normalized_outcome_is_equal() {
    let input = parity_fixture_request();
    let envelope = decode_envelope(&input);
    assert!(envelope.is_ok());
    if let Ok(envelope) = &envelope {
        assert_eq!(envelope.protocol_version, BRIDGE_PROTOCOL_VERSION);
        assert_eq!(envelope.opaque_id, id(7));
        assert_eq!(envelope.document_revision, 0);
        assert_eq!(envelope.sequence, 1);
        assert_eq!(encode_envelope(envelope), input);
    }
    let expected = "GBR1|id=07070707070707070707070707070707|seq=1|rev=1|outcome=applied:true|save=not-saved|focus=9:0-5:false|text=46696e616c";
    let first = run_parity_fixture();
    let second = run_parity_fixture();
    assert_eq!(first, second);
    assert_eq!(first, Ok(expected.to_string()));
}

#[test]
fn malformed_and_oversized_messages_are_refused() {
    assert_eq!(decode_envelope(b"not-a-command"), Err(BridgeError::MalformedEncoding));
    assert_eq!(hex_decode("abc"), Err(BridgeError::MalformedEncoding));
    assert_eq!(hex_decode("zz"), Err(BridgeError::MalformedEncoding));
    let too_big = vec![b'a'; MAX_BRIDGE_MESSAGE_BYTES + 1];
    assert_eq!(decode_envelope(&too_big), Err(BridgeError::TooLarge));
    let mut engine = BridgeEngine::new("abc", 0);
    assert_eq!(
        process_bridge_request_bytes(&mut engine, &too_big, focus()),
        Err(BridgeError::TooLarge)
    );
    assert_eq!(OpaqueId::from_hex("00"), Err(BridgeError::InvalidOpaqueId));
}

#[test]
fn composition_commits_once_and_duplicate_envelope_is_idempotent() {
    let mut engine = BridgeEngine::new("Draft", 0);
    let first = BridgeEnvelope::new(
        id(1),
        0,
        1,
        BridgeOperation::ApplyTextEdit {
            start_byte: 0,
            end_byte: 5,
            replacement: "Final".to_string(),
            composition_id: Some(77),
        },
    );
    let response = engine.process(&first, focus());
    assert_eq!(response.outcome, BridgeOutcome::Applied { changed: true });
    assert_eq!(engine.text(), "Final");
    assert_eq!(engine.revision(), 1);
    assert_eq!(response.host_focus, focus());
    assert_eq!(response.save_status, SaveStatus::NotSaved);

    let second = BridgeEnvelope::new(
        id(2),
        1,
        1,
        BridgeOperation::ApplyTextEdit {
            start_byte: 0,
            end_byte: 5,
            replacement: "Other".to_string(),
            composition_id: Some(77),
        },
    );
    let duplicate_composition = engine.process(&second, focus());
    assert_eq!(
        duplicate_composition.outcome,
        BridgeOutcome::DuplicateComposition { composition_id: 77 }
    );
    assert_eq!(engine.text(), "Final");
    assert_eq!(engine.revision(), 1);

    let duplicate_envelope = engine.process(&first, focus());
    assert_eq!(
        duplicate_envelope.outcome,
        BridgeOutcome::Duplicate {
            already_applied: true
        }
    );
    assert_eq!(engine.text(), "Final");
    assert_eq!(engine.revision(), 1);
}

#[test]
fn undo_restores_prior_text_and_focus_survives_rerender() {
    let mut engine = BridgeEngine::new("Draft", 0);
    let edit_envelope = BridgeEnvelope::new(id(1), 0, 1, edit(0, 5, "Final"));
    let edited = engine.process(&edit_envelope, focus());
    assert_eq!(edited.outcome, BridgeOutcome::Applied { changed: true });
    assert_eq!(edited.document_revision, 1);
    assert_eq!(edited.host_focus, focus());

    let rerender_envelope = BridgeEnvelope::new(id(1), 1, 2, BridgeOperation::Rerender);
    let rendered = engine.process(&rerender_envelope, focus());
    assert!(matches!(rendered.outcome, BridgeOutcome::Rendered { glyph_count } if glyph_count > 0));
    assert_eq!(rendered.host_focus, focus());
    assert_eq!(rendered.text, "Final");
    assert_eq!(rendered.save_status, SaveStatus::NotSaved);
    assert_eq!(engine.revision(), 1);

    let undo_envelope = BridgeEnvelope::new(id(3), 1, 1, BridgeOperation::Undo);
    let undone = engine.process(&undo_envelope, focus());
    assert_eq!(undone.outcome, BridgeOutcome::Applied { changed: true });
    assert_eq!(undone.text, "Draft");
    assert_eq!(engine.text(), "Draft");
    assert_eq!(undone.host_focus, focus());
    assert_eq!(undone.document_revision, 2);

    let undo_again = BridgeEnvelope::new(id(4), 2, 1, BridgeOperation::Undo);
    let refused = engine.process(&undo_again, focus());
    assert_eq!(
        refused.outcome,
        BridgeOutcome::Rejected(BridgeError::NothingToUndo)
    );
    assert_eq!(engine.text(), "Draft");
    assert_eq!(engine.revision(), 2);
}

#[test]
fn stale_sequence_revision_and_response_cannot_mark_save_successful() {
    let mut engine = BridgeEngine::new("abc", 0);
    let accepted = BridgeEnvelope::new(id(1), 0, 10, edit(0, 3, "xyz"));
    let response = engine.process(&accepted, focus());
    assert_eq!(response.outcome, BridgeOutcome::Applied { changed: true });
    assert_eq!(response.save_status, SaveStatus::NotSaved);
    assert_eq!(server_revalidate_response("abc", &accepted, &response), Ok(()));

    let stale_sequence = BridgeEnvelope::new(id(1), 1, 5, edit(0, 3, "old"));
    let stale = engine.process(&stale_sequence, focus());
    assert_eq!(
        stale.outcome,
        BridgeOutcome::Rejected(BridgeError::StaleSequence {
            expected_at_least: 10,
            got: 5,
        })
    );
    assert_eq!(stale.save_status, SaveStatus::NotSaved);
    assert_eq!(engine.text(), "xyz");

    let stale_revision = BridgeEnvelope::new(id(2), 0, 1, edit(0, 3, "bad"));
    let stale_rev = engine.process(&stale_revision, focus());
    assert_eq!(
        stale_rev.outcome,
        BridgeOutcome::Rejected(BridgeError::StaleRevision {
            expected: 1,
            got: 0,
        })
    );
    assert_eq!(engine.text(), "xyz");

    let mut forged_save = response.clone();
    forged_save.save_status = SaveStatus::SavedVerified { revision: 1 };
    assert_eq!(
        server_revalidate_response("abc", &accepted, &forged_save),
        Err(BridgeError::RevalidationFailed)
    );
    let mut wrong_text = response.clone();
    wrong_text.text = "tampered".to_string();
    assert_eq!(
        server_revalidate_response("abc", &accepted, &wrong_text),
        Err(BridgeError::RevalidationFailed)
    );
    let mut stale_response = response.clone();
    stale_response.opaque_id = id(99);
    assert_eq!(
        server_revalidate_response("abc", &accepted, &stale_response),
        Err(BridgeError::StaleResponse)
    );
    let unavailable = worker_unavailable_response(id(3), 1, 1, focus(), "xyz");
    assert_eq!(
        unavailable.outcome,
        BridgeOutcome::Rejected(BridgeError::WorkerUnavailable)
    );
    assert_eq!(unavailable.save_status, SaveStatus::NotSaved);
    assert_eq!(
        server_revalidate_response("xyz", &BridgeEnvelope::new(id(3), 1, 1, BridgeOperation::Rerender), &unavailable),
        Ok(())
    );
}

#[test]
fn cancellation_and_memory_budget_bound_the_bridge() {
    let mut engine = BridgeEngine::new("abc", 0);
    let cancelled_id = id(5);
    engine.request_cancel(cancelled_id);
    let cancelled_envelope = BridgeEnvelope::new(cancelled_id, 0, 1, edit(0, 3, "xyz"));
    let response = engine.process(&cancelled_envelope, focus());
    assert_eq!(response.outcome, BridgeOutcome::Cancelled);
    assert_eq!(response.save_status, SaveStatus::NotSaved);
    assert_eq!(engine.text(), "abc");
    assert_eq!(response.host_focus, focus());

    let mut low_budget = BridgeEnvelope::new(id(6), 0, 1, edit(0, 3, "xyz"));
    low_budget.max_memory_bytes = 100;
    let limited = engine.process(&low_budget, focus());
    assert!(matches!(
        limited.outcome,
        BridgeOutcome::Rejected(BridgeError::MemoryLimit { budget: 100, .. })
    ));
    assert_eq!(engine.text(), "abc");
    let mut zero_budget = BridgeEnvelope::new(id(7), 0, 1, edit(0, 3, "xyz"));
    zero_budget.max_memory_bytes = 0;
    let refused = engine.process(&zero_budget, focus());
    assert_eq!(
        refused.outcome,
        BridgeOutcome::Rejected(BridgeError::InvalidMemoryBudget)
    );
    let bad_protocol = BridgeEnvelope {
        protocol_version: 99,
        ..BridgeEnvelope::new(id(8), 0, 1, BridgeOperation::Undo)
    };
    let protocol = engine.process(&bad_protocol, focus());
    assert_eq!(
        protocol.outcome,
        BridgeOutcome::Rejected(BridgeError::UnsupportedProtocol(99))
    );
}

#[test]
fn utf8_ranges_are_revalidated_and_untrusted_ranges_refused() {
    let mut engine = BridgeEngine::new("é", 0);
    let inside_char = BridgeEnvelope::new(id(1), 0, 1, edit(1, 2, "x"));
    let boundary = engine.process(&inside_char, focus());
    assert_eq!(
        boundary.outcome,
        BridgeOutcome::Rejected(BridgeError::NotACharBoundary { offset: 1 })
    );
    assert_eq!(engine.text(), "é");
    let out_of_range = BridgeEnvelope::new(id(2), 0, 1, edit(0, 99, "x"));
    let range = engine.process(&out_of_range, focus());
    assert_eq!(
        range.outcome,
        BridgeOutcome::Rejected(BridgeError::InvalidTextRange { start: 0, end: 99 })
    );
    let reversed = BridgeEnvelope::new(id(3), 0, 1, edit(2, 1, "x"));
    let reversed_response = engine.process(&reversed, focus());
    assert_eq!(
        reversed_response.outcome,
        BridgeOutcome::Rejected(BridgeError::InvalidTextRange { start: 2, end: 1 })
    );
    assert_eq!(apply_text_edit_to_text("é", 0, 2, "x"), Ok("x".to_string()));
    let valid = BridgeEnvelope::new(id(4), 0, 1, edit(0, 2, "x"));
    let response = engine.process(&valid, focus());
    assert_eq!(response.outcome, BridgeOutcome::Applied { changed: true });
    assert_eq!(engine.text(), "x");
    assert_eq!(server_revalidate_response("é", &valid, &response), Ok(()));
}

fn shape_op(
    font_family: &str,
    font_size_milli_css_px: u32,
    selection: Option<(usize, usize)>,
) -> BridgeOperation {
    BridgeOperation::Shape {
        font_family: font_family.to_string(),
        font_size_milli_css_px,
        bold: false,
        italic: false,
        selection,
    }
}

#[test]
fn shape_query_round_trips_and_reports_warnings_maps_selection_and_breaks() {
    let text = "abc مرحبا x-y";
    let envelope = BridgeEnvelope::new(
        id(21),
        0,
        1,
        shape_op("Helvetica", 12_000, Some((4, 14))),
    );
    let encoded = encode_envelope(&envelope);
    assert_eq!(decode_envelope(&encoded), Ok(envelope.clone()));
    let mut engine = BridgeEngine::new(text, 0);
    let response = engine.process(&envelope, focus());
    assert_eq!(response.host_focus, focus());
    assert_eq!(response.save_status, SaveStatus::NotSaved);
    assert!(matches!(
        response.outcome,
        BridgeOutcome::Shaped { glyph_count, warning_count }
            if glyph_count > 0 && warning_count >= 2
    ));
    let report = response.shaping.clone().expect("shape query returns a report");
    assert_eq!(report.metrics_version, "gb-pinned-metrics-1");
    assert_eq!(report.font_family, "Helvetica");
    assert_eq!(report.direction, "ltr");
    assert_eq!(report.glyph_map.len(), report.glyph_count);
    assert_eq!(report.cursor_stops.len(), report.cluster_count + 1);
    assert!(report
        .break_opportunities
        .iter()
        .any(|offset| *offset == 4));
    assert!(report
        .warnings
        .iter()
        .any(|warning| warning.starts_with("unsupported-shaping:arabic:")));
    assert!(report
        .warnings
        .iter()
        .any(|warning| warning.starts_with("directional-approximation:")));
    let selection = report.selection.expect("selection is echoed");
    assert_eq!((selection.start_byte, selection.end_byte), (4, 14));
    assert!(selection.width_milli_css_px > 0);
    assert!(selection.is_rtl);
    let normalized = normalize_response(&response);
    assert!(normalized.contains(
        "|outcome=shaped:metrics_version=gb-pinned-metrics-1;font=48656c766574696361"
    ));
    assert_eq!(normalized.split('|').count(), 8);
    assert_eq!(server_revalidate_response(text, &envelope, &response), Ok(()));
    let mut replay = BridgeEngine::new(text, 0);
    let repeated = replay.process(&envelope, focus());
    assert_eq!(normalize_response(&repeated), normalized);
}

#[test]
fn shape_query_surfaces_missing_font_and_refuses_bad_ranges_and_sizes() {
    let missing = BridgeEnvelope::new(
        id(22),
        0,
        1,
        shape_op("Definitely Missing Font", 12_000, None),
    );
    let mut engine = BridgeEngine::new("abc", 0);
    let response = engine.process(&missing, focus());
    assert!(matches!(
        response.outcome,
        BridgeOutcome::Shaped { warning_count: 1, .. }
    ));
    let report = response.shaping.expect("missing font report");
    assert!(report
        .warnings
        .iter()
        .any(|warning| warning.starts_with("missing-font:")));

    let combining = "e\u{0301}";
    let mut combining_engine = BridgeEngine::new(combining, 0);
    let split_range = BridgeEnvelope::new(
        id(23),
        0,
        1,
        shape_op("Helvetica", 12_000, Some((0, 1))),
    );
    assert_eq!(
        combining_engine.process(&split_range, focus()).outcome,
        BridgeOutcome::Rejected(BridgeError::InvalidShaping)
    );
    let zero_size = BridgeEnvelope::new(
        id(24),
        0,
        1,
        shape_op("Helvetica", 0, None),
    );
    assert_eq!(
        combining_engine.process(&zero_size, focus()).outcome,
        BridgeOutcome::Rejected(BridgeError::InvalidShaping)
    );
    let long_font = "f".repeat(super::shape::MAX_SHAPE_FONT_FAMILY_BYTES + 1);
    let oversized_font = BridgeEnvelope::new(
        id(25),
        0,
        1,
        shape_op(&long_font, 12_000, None),
    );
    assert_eq!(
        decode_envelope(&encode_envelope(&oversized_font)),
        Err(BridgeError::TooLarge)
    );
    let huge = "a".repeat(super::shape::MAX_SHAPE_ENTRIES + 1);
    let mut huge_engine = BridgeEngine::new(&huge, 0);
    let huge_query = BridgeEnvelope::new(
        id(26),
        0,
        1,
        shape_op("Helvetica", 12_000, None),
    );
    assert_eq!(
        huge_engine.process(&huge_query, focus()).outcome,
        BridgeOutcome::Rejected(BridgeError::TooLarge)
    );
}

#[test]
fn rerender_keeps_legacy_wire_outcome_and_carries_rust_shaping_report() {
    let envelope = BridgeEnvelope::new(id(27), 0, 1, BridgeOperation::Rerender);
    let mut engine = BridgeEngine::new("مرحبا", 0);
    let response = engine.process(&envelope, focus());
    let glyph_count = match &response.outcome {
        BridgeOutcome::Rendered { glyph_count } => *glyph_count,
        other => panic!("unexpected outcome {other:?}"),
    };
    let report = response.shaping.clone().expect("rerender carries shaping report");
    assert_eq!(report.glyph_count, glyph_count);
    assert!(!report.warnings.is_empty());
    let normalized = normalize_response(&response);
    assert_eq!(normalized.split('|').count(), 8);
    assert!(normalized.contains(&format!("|outcome=rendered:{glyph_count}|")));
    assert_eq!(server_revalidate_response("مرحبا", &envelope, &response), Ok(()));
    assert_eq!(response.host_focus, focus());
    let mut forged = response.clone();
    if let Some(report) = forged.shaping.as_mut() {
        report.glyph_count += 1;
    }
    assert_eq!(
        server_revalidate_response("مرحبا", &envelope, &forged),
        Err(BridgeError::RevalidationFailed)
    );
}
