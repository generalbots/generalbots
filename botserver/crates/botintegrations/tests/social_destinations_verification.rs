//! Offline verification for #4576: implemented social/broadcast destinations,
//! deterministic provider-double coverage, explicit unsupported decisions and
//! the live UAT credential blockers documented in BotBook.
//!
//! This test reads the repository fixtures/docs and the capability matrix. It
//! never performs network I/O and never reads real credentials.

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

use botintegrations::publishing::{built_in_publishing_matrix, MediaKind};
use serde_json::Value;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("..")
}

fn read(relative: &str) -> Result<String, std::io::Error> {
    fs::read_to_string(repo_root().join(relative))
}

fn fixture() -> Result<Value, Box<dyn std::error::Error>> {
    let raw = read("botserver/crates/botintegrations/tests/fixtures/social_destinations_verification.json")?;
    Ok(serde_json::from_str(&raw)?)
}

#[test]
fn implemented_destinations_match_matrix_worker_and_docs(
) -> Result<(), Box<dyn std::error::Error>> {
    let fixture = fixture()?;
    let matrix = built_in_publishing_matrix();
    let docs = read("botbook/src/07-user-interface/apps/integrations.md")?;
    let campaigns = read("botbook/src/07-user-interface/apps/campaigns.md")?;
    let social = read("botbook/src/07-user-interface/apps/social.md")?;
    let worker = read("botserver/crates/botintegrations/src/publishing_worker.rs")?;

    let implemented = fixture
        .get("implemented")
        .and_then(Value::as_array)
        .ok_or("fixture missing implemented")?;
    assert_eq!(implemented.len(), 8);
    let mut seen = BTreeSet::new();
    for entry in implemented {
        let provider = entry
            .get("provider_id")
            .and_then(Value::as_str)
            .ok_or("provider_id")?;
        let display = entry
            .get("display_name")
            .and_then(Value::as_str)
            .ok_or("display_name")?;
        assert!(seen.insert(provider.to_string()), "duplicate {provider}");
        assert!(
            matrix.capability(provider).is_some(),
            "{provider} missing from capability matrix"
        );
        assert!(
            worker.contains(&format!("\"{provider}\"")),
            "publishing worker does not dispatch {provider}"
        );
        assert!(
            entry.get("live_uat").and_then(Value::as_str)
                == Some("blocked_external_credentials"),
            "{provider} must record its live UAT credential blocker"
        );
        assert!(
            entry
                .get("credential_blocker")
                .and_then(Value::as_str)
                .is_some_and(|value| value.len() > 10),
            "{provider} must record a credential blocker"
        );
        for doc in [&docs, &campaigns, &social] {
            assert!(
                doc.contains(display),
                "BotBook doc missing destination {display}"
            );
        }
        for kind in entry
            .get("unsupported_media")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            let capability = matrix.capability(provider).ok_or("capability")?;
            let media = match kind {
                "text" => MediaKind::Text,
                "image" => MediaKind::Image,
                "video" => MediaKind::Video,
                "link" => MediaKind::Link,
                other => return Err(format!("unknown media {other}").into()),
            };
            assert!(
                !capability.supports(media),
                "{provider} fixture claims unsupported {kind}, but matrix advertises it"
            );
        }
    }

    // Unsupported decisions are documented, not silently absent.
    for needle in [
        "Video local posts are rejected explicitly",
        "Reddit publishes no official public video-upload API",
        "Video is rejected because Reddit publishes no official public video-upload API",
        "not live UAT",
        "no shared `PublishAdapter` is registered",
    ] {
        assert!(
            docs.contains(needle),
            "Integrations docs missing unsupported/UAT statement: {needle}"
        );
    }
    assert!(campaigns.contains("not live-verified")
        || campaigns.contains("must not be treated as verified destinations"));
    assert!(campaigns.contains("Live UAT"));
    assert!(social.contains("Pinterest has no shared publishing adapter"));

    // Pinterest is called out as blocked rather than advertised as verified.
    let blocked = fixture
        .get("blocked")
        .and_then(Value::as_array)
        .ok_or("fixture missing blocked")?;
    assert!(blocked.iter().any(|entry| {
        entry.get("provider_id").and_then(Value::as_str) == Some("pinterest")
    }));
    assert!(docs.contains("Pinterest"));
    assert!(docs.contains("no shared `PublishAdapter` is registered"));
    for declared in fixture
        .get("declared_without_shared_adapter")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
    {
        assert!(matrix.capability(declared).is_some(), "{declared} capability");
        assert!(
            !worker.contains(&format!("\"{declared}\" =>")),
            "declared-only destination {declared} should not be in worker dispatch list"
        );
    }
    Ok(())
}

#[test]
fn provider_double_test_files_and_browser_harnesses_exist(
) -> Result<(), Box<dyn std::error::Error>> {
    for relative in [
        "botserver/crates/botintegrations/tests/social_broadcast_destination_doubles.rs",
        "botserver/crates/botintegrations/tests/publishing_contract.rs",
        "botui/ui/suite/tests/issue_4576_social_broadcast_destinations_offline.js",
        "botui/ui/suite/tests/issue_4577_publishing_surfaces_offline.js",
        "botui/ui/suite/integrations/tests/issue_4578_linkedin_organic_integrations_offline.js",
        "botui/ui/suite/integrations/tests/issue_4583_google_business_profile_integrations_offline.js",
        "botui/ui/suite/integrations/tests/issue_4588_reddit_integrations_offline.js",
    ] {
        let path = repo_root().join(relative);
        assert!(path.is_file(), "missing deterministic coverage file {relative}");
    }
    Ok(())
}
