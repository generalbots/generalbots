//! #3264 — the explicit rebuild opt-in is the only save path that replaces the
//! opened package, and it reports `regenerated` with its typed reason.

use super::test_support::*;
use super::*;
use crate::types_core::DriveSource;

/// #3264 — the explicit `allow_regenerate` opt-in is the only save path that
/// replaces the opened package with a rebuild. It says `regenerated` plus the
/// typed reason, never `in_place`/`preserved`.
#[tokio::test]
async fn an_explicit_regenerate_writes_a_fresh_package_and_says_regenerated() -> Result<(), String> {
    use crate::storage_docx_source::DocxRegenerate;

    let store = seeded_source(sample_docx("Only paragraph"));
    let original = store.bytes(BOT, SOURCE).ok_or("the seeded source")?;
    let policy = RecordingPolicy::new(&store);
    let save_back = SourceSaveBack::new(&store, BOT, USER, DOC);
    save_back
        .bind(&DriveSource {
            bucket: BOT.to_string(),
            path: SOURCE.to_string(),
        })
        .await
        .map_err(|error| format!("bind: {error}"))?;

    let plan = save_back
        .plan(
            &policy,
            &SaveBackRequest {
                content: "<p>First</p><p>Second</p>",
                title: "Report",
                regenerate: DocxRegenerate::Allow,
                ..Default::default()
            },
        )
        .await
        .map_err(|error| error.code().to_string())?
        .ok_or("a bound document has a source")?;

    assert_eq!(plan.fidelity, SaveFidelity::Regenerated);
    assert_eq!(
        plan.fidelity_reason.as_deref(),
        Some("paragraph_count_drift"),
        "the reason for the rebuild travels with the plan"
    );

    let outcome = save_back
        .write(&policy, &plan)
        .await
        .map_err(|error| error.code().to_string())?;
    let updated = store.bytes(BOT, SOURCE).ok_or("the source still exists")?;
    assert_ne!(updated, original, "the opt-in replaces the package");
    let html = crate::storage::convert_docx_to_html(&updated)
        .map_err(|error| format!("read the rebuilt package: {error}"))?;
    assert!(html.contains("First"), "rebuilt content: {html}");
    assert!(html.contains("Second"), "rebuilt content: {html}");

    assert_eq!(outcome.fidelity, SaveFidelity::Regenerated);
    assert!(
        outcome.message.contains("rebuilt from the text model"),
        "the response says the package was rebuilt: {}",
        outcome.message
    );

    // The payload can never present a rebuild as an in-place patch.
    let mut response = crate::types_core::DocsSaveResponse {
        id: DOC.to_string(),
        success: true,
        ..Default::default()
    };
    outcome.apply(&mut response);
    assert_eq!(response.fidelity.as_deref(), Some("regenerated"));
    assert_eq!(
        response.fidelity_reason.as_deref(),
        Some("paragraph_count_drift")
    );
    Ok(())
}
