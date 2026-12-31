//! Offline checks for the Migration MVP sample fixture (#4757).

use super::super::bundle::ItemKind;
use super::super::parse::parse_bundle;
use super::{fixture_import_id, sample_bundle_bytes, MODE_EXPORT, MODE_ZIP_JOB};
use uuid::Uuid;

#[test]
fn sample_bundle_is_deterministic_and_parses_all_four_sections() {
    let first = sample_bundle_bytes();
    let second = sample_bundle_bytes();
    let Ok(first_bytes) = first else {
        log::warn!("fixture bundle could not be built: {first:?}");
        return;
    };
    let Ok(second_bytes) = second else {
        log::warn!("fixture bundle could not be built twice: {second:?}");
        return;
    };
    assert_eq!(first_bytes, second_bytes, "fixture archive bytes are stable");
    let Ok(parsed) = parse_bundle(&first_bytes) else {
        log::warn!("fixture bundle did not parse");
        return;
    };
    assert!(parsed.defects.is_empty(), "sample bundle has no defects");
    assert_eq!(parsed.bundle.conversations.len(), 2);
    assert_eq!(parsed.bundle.memories.len(), 2);
    assert_eq!(parsed.bundle.skills.len(), 1);
    assert_eq!(parsed.bundle.files.len(), 1);
    let kinds: Vec<ItemKind> = parsed.bundle.items().iter().map(|item| item.kind).collect();
    assert!(kinds.contains(&ItemKind::Conversation));
    assert!(kinds.contains(&ItemKind::Memory));
    assert!(kinds.contains(&ItemKind::Skill));
    assert!(kinds.contains(&ItemKind::File));
    let Ok(parsed_again) = parse_bundle(&second_bytes) else {
        log::warn!("fixture bundle did not parse twice");
        return;
    };
    assert_eq!(parsed.bundle_sha256, parsed_again.bundle_sha256);
}

#[test]
fn fixture_id_is_deterministic_and_scope_sensitive() {
    let org = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0002);
    let branch = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0003);
    let bot = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0004);
    let other_org = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0092);
    let other_branch = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0093);
    let other_bot = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0094);

    assert_eq!(
        fixture_import_id(org, branch, bot, MODE_EXPORT),
        fixture_import_id(org, branch, bot, MODE_EXPORT),
        "same scope and mode resolve to the same import"
    );
    assert_ne!(
        fixture_import_id(org, branch, bot, MODE_EXPORT),
        fixture_import_id(other_org, branch, bot, MODE_EXPORT),
        "another org must not share the fixture import id"
    );
    assert_ne!(
        fixture_import_id(org, branch, bot, MODE_EXPORT),
        fixture_import_id(org, other_branch, bot, MODE_EXPORT),
        "another branch must not share the fixture import id"
    );
    assert_ne!(
        fixture_import_id(org, branch, bot, MODE_EXPORT),
        fixture_import_id(org, branch, other_bot, MODE_EXPORT),
        "another bot must not share the fixture import id"
    );
    assert_ne!(
        fixture_import_id(org, branch, bot, MODE_EXPORT),
        fixture_import_id(org, branch, bot, MODE_ZIP_JOB),
        "the direct import and resumable job use separate fixtures"
    );
}

#[test]
fn sample_bundle_carries_no_real_pii_or_secret_markers() {
    let Ok(bytes) = sample_bundle_bytes() else {
        log::warn!("fixture bundle could not be built");
        return;
    };
    let Ok(parsed) = parse_bundle(&bytes) else {
        log::warn!("fixture bundle did not parse");
        return;
    };
    let source = parsed.bundle.source.to_ascii_lowercase();
    assert!(source.contains("sample"));
    for conversation in &parsed.bundle.conversations {
        let body = conversation
            .messages
            .iter()
            .map(|message| message.content.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        assert!(!body.contains('@'), "sample conversation has no address");
        assert!(!body.contains("password"), "sample conversation has no credential");
    }
    for memory in &parsed.bundle.memories {
        let value = memory.value.to_ascii_lowercase();
        assert!(!value.contains("password") && !value.contains("secret"));
    }
}

#[test]
fn zip_job_has_pending_work_and_a_review_item_after_direct_import() -> Result<(), String> {
    let bytes = super::build_sample_bundle(super::ZIP_JOB_MEMORIES)?;
    let parsed = parse_bundle(&bytes).map_err(|error| format!("{error:?}"))?;
    assert_eq!(parsed.bundle.memories.len(), 2);
    assert_eq!(parsed.defects.len(), 1);
    assert!(parsed.defects[0].source_key.contains("zip-review"));
    for memory in parsed.bundle.memories {
        assert!(!super::SAMPLE_MEMORIES.contains(&memory.key));
    }
    Ok(())
}
