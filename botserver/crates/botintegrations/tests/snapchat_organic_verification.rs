//! Offline verification for #4586: Snapchat organic publishing is unsupported.
//!
//! The existing `botchannels::snapchat` client is the Marketing/Ads API. This
//! contract test pins the ads-only metadata, the absence of a Snapchat organic
//! publishing destination, and the BotBook verification record/fixture.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use botchannels::snapchat::SNAPCHAT_CAPABILITY;
use botintegrations::publishing::{
    built_in_publishing_matrix, publishing_capabilities_response, validate_request, MediaKind,
    ProviderId, PublishError, PublishRequest,
};
use serde_json::Value;
use uuid::Uuid;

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
    let raw = read("botserver/crates/botintegrations/tests/fixtures/snapchat_verification.json")?;
    Ok(serde_json::from_str(&raw)?)
}

fn bool_field(value: &Value, object: &str, field: &str) -> Result<bool, String> {
    value
        .get(object)
        .and_then(|group| group.get(field))
        .and_then(Value::as_bool)
        .ok_or_else(|| format!("fixture missing boolean {object}.{field}"))
}

fn str_field<'a>(value: &'a Value, field: &str) -> Result<&'a str, String> {
    value
        .get(field)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("fixture missing string {field}"))
}

#[test]
fn snapchat_metadata_is_ads_only_and_matches_the_fixture(
) -> Result<(), Box<dyn std::error::Error>> {
    assert_eq!(SNAPCHAT_CAPABILITY.display_name, "Snapchat Ads");
    assert!(SNAPCHAT_CAPABILITY.ads_only);
    assert!(!SNAPCHAT_CAPABILITY.organic_public_profiles);
    assert!(!SNAPCHAT_CAPABILITY.organic_spotlight);
    assert!(!SNAPCHAT_CAPABILITY.organic_stories);
    assert_eq!(
        SNAPCHAT_CAPABILITY.ads_api_base,
        "https://adsapi.snapchat.com/v1"
    );
    assert_eq!(SNAPCHAT_CAPABILITY.oauth_base, "https://accounts.snapchat.com");
    assert_eq!(SNAPCHAT_CAPABILITY.oauth_scope, "snapchat-marketing-api");
    assert_eq!(SNAPCHAT_CAPABILITY.creative_type, "SNAP_AD");
    assert_eq!(SNAPCHAT_CAPABILITY.headline_max_chars, 34);
    assert_eq!(SNAPCHAT_CAPABILITY.verified_at, "2026-12-27");

    let fixture = fixture()?;
    assert_eq!(str_field(&fixture, "decision")?, "ads_client_only_profile_api_allowlist_required");
    assert_eq!(str_field(&fixture, "display_name")?, SNAPCHAT_CAPABILITY.display_name);
    assert_eq!(str_field(&fixture, "verified_at")?, SNAPCHAT_CAPABILITY.verified_at);
    assert!(bool_field(&fixture, "organic", "endpoint_documented")?);
    assert!(bool_field(&fixture, "organic", "allowlist_required")?);
    assert_eq!(fixture["organic"]["oauth_scope"], "snapchat-profile-api");
    for field in ["public_profiles", "spotlight", "stories", "destination_registered"] {
        assert!(!bool_field(&fixture, "organic", field)?, "{field}");
    }
    assert!(bool_field(&fixture, "ads", "marketing_api")?);
    assert_eq!(
        fixture
            .get("ads")
            .and_then(|ads| ads.get("api_base"))
            .and_then(Value::as_str),
        Some(SNAPCHAT_CAPABILITY.ads_api_base)
    );
    assert_eq!(
        fixture
            .get("ads")
            .and_then(|ads| ads.get("oauth_scope"))
            .and_then(Value::as_str),
        Some(SNAPCHAT_CAPABILITY.oauth_scope)
    );
    assert_eq!(
        fixture
            .get("ads")
            .and_then(|ads| ads.get("creative_type"))
            .and_then(Value::as_str),
        Some(SNAPCHAT_CAPABILITY.creative_type)
    );
    assert_eq!(
        fixture
            .get("ads")
            .and_then(|ads| ads.get("headline_max_chars"))
            .and_then(Value::as_u64),
        Some(SNAPCHAT_CAPABILITY.headline_max_chars as u64)
    );
    for field in [
        "integration_catalog_seed",
        "publishing_capability_row",
        "campaign_destination_picker",
    ] {
        assert!(!bool_field(&fixture, "catalog", field)?, "{field}");
    }
    let sources = fixture
        .get("sources")
        .and_then(Value::as_array)
        .ok_or("fixture missing sources")?;
    assert!(sources.len() >= 4);
    for source in sources {
        let url = source
            .get("url")
            .and_then(Value::as_str)
            .ok_or("source missing url")?;
        assert!(url.starts_with("https://"), "source must use https: {url}");
        assert_eq!(
            source.get("accessed").and_then(Value::as_str),
            Some(if url.contains("/Public-Profile-API/") { "2026-12-28" } else { "2026-12-27" })
        );
    }
    Ok(())
}

#[test]
fn snapchat_has_no_organic_publishing_destination() -> Result<(), Box<dyn std::error::Error>> {
    let matrix = built_in_publishing_matrix();
    let ids = matrix.provider_ids();
    assert!(
        !ids.iter().any(|id| id.contains("snapchat")),
        "Snapchat must not appear as an organic publishing destination: {ids:?}"
    );
    assert!(matrix.capability("snapchat").is_none());
    assert!(matrix.capability("snapchat_ads").is_none());
    let response = publishing_capabilities_response();
    assert!(
        !response
            .providers
            .iter()
            .any(|provider| provider.provider_id.to_string().contains("snapchat")),
        "capabilities response must not advertise a Snapchat destination"
    );

    let request = PublishRequest {
        source_id: Uuid::from_u128(0x4586),
        source_kind: "social_post".to_string(),
        destination: ProviderId::parse("snapchat")?,
        media_kind: MediaKind::Image,
        asset_url: Some("https://assets.invalid/snap.png".to_string()),
        asset_bytes: None,
        caption: Some("fixture caption".to_string()),
        link: None,
        schedule_at: None,
        target_account: Some("acct-1".to_string()),
        target_page: None,
        target_channel: None,
        metadata: BTreeMap::new(),
        idempotency_key: "snapchat-verification".to_string(),
    };
    match validate_request(&matrix, &request) {
        Err(PublishError::UnknownProvider(destination)) => {
            assert_eq!(destination, "snapchat");
            assert_eq!(
                PublishError::UnknownProvider(destination).code(),
                "unknown_provider"
            );
        }
        other => {
            return Err(format!(
                "Snapchat organic publish request must be rejected as unknown_provider, got {other:?}"
            )
            .into());
        }
    }
    Ok(())
}

#[test]
fn snapchat_verification_doc_records_official_ads_only_evidence(
) -> Result<(), Box<dyn std::error::Error>> {
    let doc = read("botbook/src/07-user-interface/apps/snapchat.md")?;
    for needle in [
        "snapchat-profile-api",
        "allowlist",
        "2026-12-28",
        "https://developers.snap.com/api/marketing-api/",
        "https://forbusiness.snapchat.com/",
        "https://businesshelp.snapchat.com/",
        "https://developers.snap.com/snap-kit",
        "https://adsapi.snapchat.com/v1",
        "snapchat-marketing-api",
        "SNAP_AD",
        "Public Profiles",
        "Spotlight",
        "Stories",
        "**Snapchat Ads**",
    ] {
        assert!(doc.contains(needle), "BotBook verification missing `{needle}`");
    }
    let fixture = fixture()?;
    let sources = fixture
        .get("sources")
        .and_then(Value::as_array)
        .ok_or("fixture missing sources")?;
    for source in sources {
        if let Some(url) = source.get("url").and_then(Value::as_str) {
            assert!(doc.contains(url), "BotBook verification missing source {url}");
        }
    }
    Ok(())
}

#[test]
fn existing_snapchat_client_and_catalog_stay_ads_only(
) -> Result<(), Box<dyn std::error::Error>> {
    let provider = read("botserver/crates/botchannels/src/snapchat/snapchat_provider.rs")?;
    for needle in [
        "Snapchat Marketing/Ads API provider",
        "not an organic",
        "https://adsapi.snapchat.com/v1",
        "https://accounts.snapchat.com",
    ] {
        assert!(provider.contains(needle), "Snapchat provider missing `{needle}`");
    }
    let post = read("botserver/crates/botchannels/src/snapchat/campaign_create_request.rs")?;
    for needle in [
        "\"SNAP_AD\"",
        "ad_account_id required in settings",
        "campaign_id required in settings",
        "ad_squad_id required in settings",
        "media_id required for Snapchat ads",
        "34",
    ] {
        assert!(post.contains(needle), "Snapchat post path missing `{needle}`");
    }
    let module = read("botserver/crates/botchannels/src/snapchat/mod.rs")?;
    assert!(module.contains("does not publish organic Public Profile"));
    let metadata = read("botserver/crates/botchannels/src/snapchat/capability.rs")?;
    for needle in [
        "ads_only: true",
        "organic_public_profiles: false",
        "organic_spotlight: false",
        "organic_stories: false",
        "display_name: \"Snapchat Ads\"",
    ] {
        assert!(metadata.contains(needle), "Snapchat metadata missing `{needle}`");
    }
    let catalog = read("botserver/src/apps/integration_catalog/providers/social_messaging.rs")?;
    assert!(
        !catalog.to_lowercase().contains("snapchat"),
        "the Integrations catalog must not expose an unlabeled Snapchat organic entry"
    );
    Ok(())
}

#[test]
fn snapchat_is_not_a_hard_coded_organic_destination_on_publishing_surfaces(
) -> Result<(), Box<dyn std::error::Error>> {
    // The shared picker renders provider capabilities dynamically, but guard
    // the surface adapters too: a future hard-coded Snapchat option must not
    // bypass the ads-only publishing matrix.
    for relative in [
        "botui/ui/suite/campaigns/campaigns-publishing.js",
        "botui/ui/suite/social/social-publishing.js",
        "botui/ui/suite/video/modules/30_publishing.js",
        "botui/ui/suite/js/publishing-client.js",
        "botui/ui/suite/js/publishing-render.js",
    ] {
        let source = read(relative)?;
        assert!(
            !source.to_lowercase().contains("snapchat"),
            "{relative} must use the shared capability contract and must not hard-code Snapchat"
        );
    }
    Ok(())
}
