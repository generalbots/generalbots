//! #3264 — the explicit rebuild opt-in is the only save path that replaces the
//! opened package, and it reports `regenerated` with its typed reason.

use super::test_support::*;
use super::*;
use crate::types_core::DriveSource;

/// #3264/#4255 — the explicit `allow_regenerate` opt-in is the only save path
/// allowed to produce a rebuild. It writes a distinct lower-fidelity copy,
/// leaves the opened package byte-identical, and says `regenerated` with the
/// typed reason — never `in_place`/`preserved`.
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
    assert_eq!(
        store.bytes(BOT, SOURCE),
        Some(original.clone()),
        "the opened package must stay byte-identical"
    );
    let copy_key = "users/alice/.gbdrive/report.regenerated.docx";
    let copy = store.bytes(BOT, copy_key).ok_or("the lower-fidelity copy must exist")?;
    let html = crate::storage::convert_docx_to_html(&copy)
        .map_err(|error| format!("read the rebuilt copy: {error}"))?;
    assert!(html.contains("First"), "rebuilt content: {html}");
    assert!(html.contains("Second"), "rebuilt content: {html}");

    assert_eq!(outcome.fidelity, SaveFidelity::Regenerated);
    assert_eq!(outcome.target.path, copy_key);
    assert!(!outcome.target.in_place, "a lower-fidelity copy has a distinct target");
    assert!(outcome.message.contains("lower-fidelity copy"), "{}", outcome.message);
    assert!(outcome.message.contains("left untouched"), "{}", outcome.message);
    let binding = save_back.binding().await.ok_or("the binding remains")?;
    assert_eq!(binding.key, SOURCE, "the binding still points at the opened file");
    assert_eq!(binding.version, etag(&original), "the opened version is unchanged");
    let events = store.log();
    assert!(
        !events.iter().any(|event| event == &format!("write:{BOT}/{SOURCE}")
            || event == &format!("revoke:{BOT}/{SOURCE}")),
        "the opened package must not be written or revoked: {events:?}"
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
    assert_eq!(
        response.target.as_ref().map(|target| target.path.as_str()),
        Some(copy_key)
    );
    assert_eq!(
        response.target.as_ref().map(|target| target.in_place),
        Some(false)
    );
    Ok(())
}
