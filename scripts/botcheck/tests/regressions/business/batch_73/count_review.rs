use serde_json::Value;
use super::count_model::{
    js_number, key_of, whole_number, Counts, Marker, Session, Translator, Unresolved,
    STATE_ACCEPTED, STATE_REJECTED, STATE_SUGGESTED,
};
pub fn toggle_annotations(session: &mut Session) -> bool {
    session.annotations_visible = !session.annotations_visible;
    session.revision += 1;
    session.annotations_visible
}

pub fn set_expected(session: &mut Session, value: &Value) -> bool {
    session.expected = whole_number(value);
    session.revision += 1;
    true
}

pub fn set_view(session: &mut Session, view: &Value) -> bool {
    if let Some(zoom) = view.get("zoom").and_then(js_number) {
        if zoom.is_finite() {
            session.zoom = zoom.min(4.0).max(1.0);
        }
    }
    if let Some(pan_x) = view.get("panX").and_then(js_number) {
        if pan_x.is_finite() {
            session.pan_x = pan_x;
        }
    }
    if let Some(pan_y) = view.get("panY").and_then(js_number) {
        if pan_y.is_finite() {
            session.pan_y = pan_y;
        }
    }
    if let Some(rotation) = view.get("rotation").and_then(js_number) {
        if rotation.is_finite() {
            session.rotation = rotation % 360.0;
        }
    }
    session.revision += 1;
    true
}

fn zoom_by(session: &mut Session, factor: f64) -> bool {
    let view = serde_json::json!({ "zoom": session.zoom * factor });
    set_view(session, &view)
}

pub fn zoom_in(session: &mut Session) -> bool {
    zoom_by(session, 1.25)
}

pub fn zoom_out(session: &mut Session) -> bool {
    zoom_by(session, 0.8)
}

pub fn reset_view(session: &mut Session) -> bool {
    let view = serde_json::json!({ "zoom": 1, "panX": 0, "panY": 0, "rotation": 0 });
    set_view(session, &view)
}

pub fn pan_by(session: &mut Session, dx: f64, dy: f64) -> bool {
    let view = serde_json::json!({ "panX": session.pan_x + dx, "panY": session.pan_y + dy });
    set_view(session, &view)
}

fn groups_of(markers: &[&Marker]) -> Vec<Vec<String>> {
    let mut groups: Vec<(String, Vec<String>)> = Vec::new();
    for marker in markers {
        let key = key_of(marker);
        match groups.iter_mut().find(|(existing, _)| *existing == key) {
            Some((_, ids)) => ids.push(marker.id.clone()),
            None => groups.push((key, vec![marker.id.clone()])),
        }
    }
    groups
        .into_iter()
        .filter(|(_, ids)| ids.len() > 1)
        .map(|(_, ids)| ids)
        .collect()
}

pub fn counts(session: &Session) -> Counts {
    let pending: Vec<&Marker> = session
        .markers
        .iter()
        .filter(|marker| marker.state == STATE_SUGGESTED)
        .collect();
    let accepted: Vec<&Marker> = session
        .markers
        .iter()
        .filter(|marker| marker.state == STATE_ACCEPTED)
        .collect();
    let rejected: Vec<&Marker> = session
        .markers
        .iter()
        .filter(|marker| marker.state == STATE_REJECTED)
        .collect();
    let mut unique_keys: Vec<String> = Vec::new();
    for marker in &accepted {
        let key = key_of(marker);
        if !unique_keys.contains(&key) {
            unique_keys.push(key);
        }
    }
    let duplicates = groups_of(&accepted);
    let suggested_duplicates = groups_of(&pending);
    let difference = if pending.is_empty() {
        match session.expected {
            Some(expected) => Some(unique_keys.len() as i64 - expected),
            None => None,
        }
    } else {
        None
    };
    let reconciled = pending.is_empty()
        && session.expected.is_some()
        && difference == Some(0)
        && duplicates.is_empty();
    Counts {
        detection_available: session.detection_available,
        accepted: unique_keys.len(),
        accepted_markers: accepted.len(),
        suggested: pending.len(),
        rejected: rejected.len(),
        proposed: if session.detection_available {
            Some(pending.len())
        } else {
            None
        },
        expected: session.expected,
        difference,
        duplicates,
        suggested_duplicates,
        reconciled,
    }
}

pub fn unresolved(session: &Session) -> Unresolved {
    let summary = counts(session);
    let missing = match summary.expected {
        Some(expected) => (expected - summary.accepted as i64).max(0) as usize,
        None => 0,
    };
    Unresolved {
        pending: summary.suggested,
        duplicates: summary.duplicates.len(),
        missing,
        total: summary.suggested + summary.duplicates.len() + missing,
    }
}

pub fn resolution_line(summary: &Counts, translator: &Translator) -> String {
    if summary.suggested > 0 {
        return translator.t(
            "vision-count-receipt-pending",
            "Pending review: {count} unreviewed",
            &[("count", summary.suggested.to_string())],
        );
    }
    if summary.reconciled {
        return translator.t(
            "vision-count-receipt-reconciled",
            "Reconciled: {accepted} reviewed of {expected} expected",
            &[
                ("accepted", summary.accepted.to_string()),
                ("expected", summary.expected.unwrap_or(0).to_string()),
            ],
        );
    }
    match summary.expected {
        None => translator.t(
            "vision-count-receipt-no-expected",
            "Expected quantity is not set; the count is not reconciled.",
            &[],
        ),
        Some(expected) => translator.t(
            "vision-count-receipt-mismatch",
            "Not reconciled: {accepted} reviewed of {expected} expected",
            &[
                ("accepted", summary.accepted.to_string()),
                ("expected", expected.to_string()),
            ],
        ),
    }
}

pub fn summary_text(session: &Session, translator: &Translator) -> String {
    if !session.detection_available {
        return translator.t(
            "vision-count-manual-mode",
            "Manual marking — automatic detection is unavailable.",
            &[],
        );
    }
    resolution_line(&counts(session), translator)
}

pub fn receipt(session: &Session, translator: &Translator) -> String {
    let summary = counts(session);
    let not_set = translator.t("vision-count-not-set", "Not set", &[]);
    let expected_text = match summary.expected {
        Some(value) => value.to_string(),
        None => not_set.clone(),
    };
    let source = if session.source_id.is_empty() {
        not_set
    } else {
        session.source_id.clone()
    };
    let mut lines = vec![
        translator.t("vision-count-receipt-title", "Delivery count receipt", &[]),
        format!("{}: {}", translator.t("vision-count-source", "Source", &[]), source),
        format!(
            "{}: {}",
            translator.t("vision-count-expected", "Expected quantity", &[]),
            expected_text
        ),
        format!(
            "{}: {}",
            translator.t("vision-count-accepted", "Reviewed markers", &[]),
            summary.accepted
        ),
        if summary.detection_available {
            format!(
                "{}: {}",
                translator.t("vision-count-proposed", "Unreviewed suggestions", &[]),
                summary.suggested
            )
        } else {
            translator.t(
                "vision-count-detection-unavailable",
                "Automatic detection is unavailable — mark items manually.",
                &[],
            )
        },
        format!(
            "{}: {}",
            translator.t("vision-count-duplicates", "Duplicate markers", &[]),
            summary.duplicates.len()
        ),
        resolution_line(&summary, translator),
    ];
    if summary.suggested > 0 && !summary.suggested_duplicates.is_empty() {
        lines.push(translator.t(
            "vision-count-receipt-pending-duplicates",
            "Possible duplicate suggestions: {count}",
            &[("count", summary.suggested_duplicates.len().to_string())],
        ));
    }
    if !summary.duplicates.is_empty() {
        lines.push(translator.t(
            "vision-count-receipt-duplicates",
            "Duplicate accepted markers: {count}",
            &[("count", summary.duplicates.len().to_string())],
        ));
    }
    let missing = match summary.expected {
        Some(expected) => (expected - summary.accepted as i64).max(0),
        None => 0,
    };
    if missing != 0 {
        lines.push(translator.t(
            "vision-count-receipt-missing",
            "Expected but unmarked: {count}",
            &[("count", missing.to_string())],
        ));
    }
    lines.push(translator.t(
        "vision-count-receipt-no-stock",
        "No stock or order was changed.",
        &[],
    ));
    lines.join("\n")
}
