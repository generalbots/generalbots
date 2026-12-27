use botooxml::text_revision::{RevisionDecision, RevisionKind, RevisionView};

use super::*;

fn document(body: &str) -> String {
    format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" "#,
            r#"xmlns:w14="http://schemas.microsoft.com/office/word/2010/wordml">"#,
            r#"<w:body>{}</w:body></w:document>"#
        ),
        body
    )
}

fn fixture_body() -> &'static str {
    concat!(
        r#"<w:p><w:r><w:rPr><w:b/></w:rPr><w:t xml:space="preserve">Pay now</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t>Other</w:t></w:r>"#,
        r#"<w:ins w:id="7" w:author="Bob" w:date="2026-01-02T03:04:05Z">"#,
        r#"<w:r><w:t xml:space="preserve"> pending</w:t></w:r></w:ins></w:p>"#
    )
}

fn track(xml: &str, start: usize, end: usize, replacement: &str) -> Result<String, RevisionError> {
    track_replacement(
        xml,
        &TrackReplacementRequest {
            part: "word/document.xml",
            paragraph: 0,
            start,
            end,
            replacement,
            author: "Alice Author",
            date: "2026-03-04T05:06:07Z",
        },
    )
    .and_then(|staged| staged.ok_or(RevisionError::InvalidReplacement))
}

fn decide(
    xml: &str,
    id: &str,
    kind: RevisionKind,
    decision: RevisionDecision,
) -> Result<Option<String>, RevisionError> {
    decide_revision(
        xml,
        &DecideRevisionRequest {
            part: "word/document.xml",
            revision_id: id,
            kind,
            decision,
            selection_start: None,
            selection_end: None,
        },
    )
}

#[test]
fn tracked_replacement_emits_two_pending_revisions_and_preserves_formatting()
-> Result<(), String> {
    let source = document(fixture_body());
    let staged = track(&source, 4, 7, "later").map_err(|error| error.code().to_string())?;
    assert!(
        staged.contains(r#"<w:rPr><w:b/></w:rPr><w:t xml:space="preserve">Pay </w:t>"#),
        "prefix keeps bold and whitespace: {staged}"
    );
    assert!(
        staged.contains(
            r#"<w:del w:id="8" w:author="Alice Author" w:date="2026-03-04T05:06:07Z"><w:r><w:rPr><w:b/></w:rPr><w:delText>now</w:delText></w:r></w:del>"#
        ),
        "deletion wrapper: {staged}"
    );
    assert!(
        staged.contains(
            r#"<w:ins w:id="9" w:author="Alice Author" w:date="2026-03-04T05:06:07Z"><w:r><w:rPr><w:b/></w:rPr><w:t>later</w:t></w:r></w:ins>"#
        ),
        "insertion wrapper: {staged}"
    );
    assert!(
        staged.contains(r#"<w:p><w:r><w:t>Other</w:t></w:r><w:ins w:id="7" w:author="Bob" w:date="2026-01-02T03:04:05Z">"#),
        "unrelated paragraph stays byte-identical: {staged}"
    );
    let view = list_pending_revisions(&staged, "word/document.xml")
        .map_err(|error| error.code().to_string())?;
    assert_eq!(view.paragraphs[0].original_text, "Pay now");
    assert_eq!(view.paragraphs[0].final_text, "Pay later");
    assert_eq!(view.paragraphs[0].revisions.len(), 2);
    let ids: Vec<&str> = view
        .paragraphs[0]
        .revisions
        .iter()
        .map(|item| item.revision_id.as_str())
        .collect();
    assert_eq!(ids, vec!["8", "9"]);
    let delete = &view.paragraphs[0].revisions[0];
    assert_eq!(delete.kind, RevisionKind::Delete);
    assert_eq!(delete.author, "Alice Author");
    assert_eq!(delete.date, "2026-03-04T05:06:07Z");
    assert!(delete.bold);
    assert_eq!(delete.text, "now");
    let insert = &view.paragraphs[0].revisions[1];
    assert_eq!(insert.kind, RevisionKind::Insert);
    assert_eq!(insert.text, "later");
    assert_eq!(view.pending.len(), 3);
    assert!(view.pending.iter().any(|item| item.revision_id == "7"));
    Ok(())
}

#[test]
fn four_single_decisions_and_two_combined_outcomes() -> Result<(), String> {
    let source = document(fixture_body());
    let tracked = track(&source, 4, 7, "later").map_err(|error| error.code().to_string())?;
    let accept_both = decide(&tracked, "9", RevisionKind::Insert, RevisionDecision::Accept)
        .map_err(|error| error.code().to_string())?
        .ok_or("insert accept staged")?;
    let accept_both = decide(
        &accept_both,
        "8",
        RevisionKind::Delete,
        RevisionDecision::Accept,
    )
    .map_err(|error| error.code().to_string())?
    .ok_or("delete accept staged")?;
    let accepted = list_pending_revisions(&accept_both, "word/document.xml")
        .map_err(|error| error.code().to_string())?;
    assert_eq!(accepted.paragraphs[0].markup_text, "Pay later");
    assert_eq!(accepted.pending.len(), 1);
    assert_eq!(accepted.pending[0].revision_id, "7");

    let reject_both = decide(&tracked, "9", RevisionKind::Insert, RevisionDecision::Reject)
        .map_err(|error| error.code().to_string())?
        .ok_or("insert reject staged")?;
    let reject_both = decide(
        &reject_both,
        "8",
        RevisionKind::Delete,
        RevisionDecision::Reject,
    )
    .map_err(|error| error.code().to_string())?
    .ok_or("delete reject staged")?;
    let rejected = list_pending_revisions(&reject_both, "word/document.xml")
        .map_err(|error| error.code().to_string())?;
    assert_eq!(rejected.paragraphs[0].markup_text, "Pay now");
    assert_eq!(rejected.pending.len(), 1);
    assert_eq!(rejected.pending[0].revision_id, "7");
    assert!(
        reject_both.contains(r#"<w:rPr><w:b/></w:rPr><w:t>now</w:t></w:r>"#),
        "kept deletion became ordinary text: {reject_both}"
    );

    for (id, kind, decision, expected_pending) in [
        ("9", RevisionKind::Insert, RevisionDecision::Accept, 2usize),
        ("9", RevisionKind::Insert, RevisionDecision::Reject, 2usize),
        ("8", RevisionKind::Delete, RevisionDecision::Accept, 2usize),
        ("8", RevisionKind::Delete, RevisionDecision::Reject, 2usize),
    ] {
        let staged = decide(&tracked, id, kind, decision)
            .map_err(|error| error.code().to_string())?
            .ok_or("decision staged")?;
        let view = list_pending_revisions(&staged, "word/document.xml")
            .map_err(|error| error.code().to_string())?;
        assert_eq!(view.paragraphs[0].revisions.len(), 1);
        assert_eq!(view.pending.len(), expected_pending);
        assert!(view.pending.iter().any(|item| item.revision_id == "7"));
        assert!(view.paragraphs[0].revisions.iter().any(|item| item.revision_id == "7"));
    }
    Ok(())
}

#[test]
fn unicode_and_xml_escaping_survive_tracking_and_reimport() -> Result<(), String> {
    let body = concat!(
        r#"<w:p><w:r><w:rPr><w:b/></w:rPr><w:t xml:space="preserve">à &amp; &lt;β&gt;</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t>Other</w:t></w:r></w:p>"#
    );
    let source = document(body);
    let replacement = "later & <ok>";
    let staged = track(&source, 3, 9, replacement).map_err(|error| error.code().to_string())?;
    assert!(
        staged.contains(r#"<w:delText>&amp; &lt;β&gt;</w:delText>"#),
        "old selected text is escaped: {staged}"
    );
    assert!(
        staged.contains(r#"<w:t>later &amp; &lt;ok&gt;</w:t>"#),
        "replacement is escaped: {staged}"
    );
    let view = list_pending_revisions(&staged, "word/document.xml")
        .map_err(|error| error.code().to_string())?;
    assert_eq!(view.paragraphs[0].original_text, "à & <β>");
    assert_eq!(view.paragraphs[0].final_text, "à later & <ok>");
    Ok(())
}

#[test]
fn fields_moves_and_overlapping_revisions_are_refused_without_mutation() -> Result<(), String> {
    let field_doc = document(concat!(
        r#"<w:p><w:r><w:t>Pay </w:t></w:r>"#,
        r#"<w:fldSimple w:instr=" PAGE "><w:r><w:t>now</w:t></w:r></w:fldSimple></w:p>"#
    ));
    match track_replacement(
        &field_doc,
        &TrackReplacementRequest {
            part: "word/document.xml",
            paragraph: 0,
            start: 4,
            end: 7,
            replacement: "later",
            author: "Alice",
            date: "2026-01-01T00:00:00Z",
        },
    ) {
        Err(RevisionError::ProtectedField | RevisionError::InvalidSelection) => {}
        other => return Err(format!("field selection must refuse, got {other:?}")),
    }

    let field_revision = document(concat!(
        r#"<w:p><w:ins w:id="4" w:author="A" w:date="2026-01-01T00:00:00Z">"#,
        r#"<w:r><w:fldChar w:fldCharType="begin"/></w:r>"#,
        r#"<w:r><w:t>now</w:t></w:r></w:ins></w:p>"#
    ));
    let before = field_revision.clone();
    match decide(
        &field_revision,
        "4",
        RevisionKind::Insert,
        RevisionDecision::Accept,
    ) {
        Err(RevisionError::ProtectedField) => {}
        other => return Err(format!("field revision must refuse, got {other:?}")),
    }
    assert_eq!(field_revision, before);

    let moved = document(concat!(
        r#"<w:p><w:moveFrom w:id="4" w:author="A" w:date="2026-01-01T00:00:00Z">"#,
        r#"<w:r><w:t>old</w:t></w:r></w:moveFrom></w:p>"#
    ));
    assert_eq!(
        list_pending_revisions(&moved, "word/document.xml"),
        Err(RevisionError::UnsupportedMove)
    );
    assert_eq!(
        track(&moved, 0, 0, "x").map(|_| ()),
        Err(RevisionError::UnsupportedMove)
    );

    let overlap = document(concat!(
        r#"<w:p><w:ins w:id="5" w:author="A" w:date="2026-01-01T00:00:00Z">"#,
        r#"<w:del w:id="6" w:author="B" w:date="2026-01-01T00:00:00Z">"#,
        r#"<w:r><w:delText>x</w:delText></w:r></w:del></w:ins></w:p>"#
    ));
    assert_eq!(
        list_pending_revisions(&overlap, "word/document.xml"),
        Err(RevisionError::OverlappingRevision)
    );
    Ok(())
}

#[test]
fn noop_replacement_and_unchanged_document_keep_source_intact() -> Result<(), String> {
    let source = document(fixture_body());
    let noop = track_replacement(
        &source,
        &TrackReplacementRequest {
            part: "word/document.xml",
            paragraph: 0,
            start: 4,
            end: 7,
            replacement: "now",
            author: "Alice",
            date: "2026-01-01T00:00:00Z",
        },
    )
    .map_err(|error| error.code().to_string())?;
    assert_eq!(noop, None);
    let view = document_view(&source, "word/document.xml", RevisionView::Final)
        .map_err(|error| error.code().to_string())?;
    assert_eq!(view.paragraphs[0].final_text, "Pay now");
    assert_eq!(view.paragraphs[1].final_text, "Other pending");
    Ok(())
}
