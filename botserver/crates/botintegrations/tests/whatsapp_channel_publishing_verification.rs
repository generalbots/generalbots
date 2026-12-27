//! Offline verification for #4584: WhatsApp Channel publishing is unsupported.
//!
//! Meta's official WhatsApp Business Cloud API messages contact phone numbers
//! with approved templates and media messages; no public API publishes posts to
//! WhatsApp Channels as of 2026-12-27. This contract test pins the absence of a
//! Channel destination, the existing Campaign Studio business-broadcast label
//! path and the BotBook verification record/fixture.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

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
    let raw = read("botserver/crates/botintegrations/tests/fixtures/whatsapp_channel_verification.json")?;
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

fn require(source: &str, needle: &str, label: &str) -> Result<(), Box<dyn std::error::Error>> {
    if source.contains(needle) {
        Ok(())
    } else {
        Err(format!("{label}: missing `{needle}`").into())
    }
}

#[test]
fn whatsapp_channel_fixture_records_unsupported_api_decision(
) -> Result<(), Box<dyn std::error::Error>> {
    let fixture = fixture()?;
    assert_eq!(
        str_field(&fixture, "decision")?,
        "channel_publishing_unsupported_use_business_broadcast"
    );
    assert_eq!(str_field(&fixture, "provider_id")?, "whatsapp");
    assert_eq!(str_field(&fixture, "display_name")?, "WhatsApp Business");
    assert_eq!(
        str_field(&fixture, "channel_display_name")?,
        "WhatsApp Channel"
    );
    assert_eq!(str_field(&fixture, "verified_at")?, "2026-12-27");
    for field in [
        "official_api",
        "permissions_or_scopes",
        "media_limits",
        "eligibility_or_partner_program",
        "endpoint_documented",
        "destination_registered",
        "unofficial_automation",
    ] {
        if bool_field(&fixture, "channel_publishing", field)? {
            return Err(format!("channel_publishing.{field} must be false").into());
        }
    }
    for field in [
        "cloud_api_contact_messaging",
        "message_templates_documented",
        "media_messages_documented",
    ] {
        if !bool_field(&fixture, "business_messaging", field)? {
            return Err(format!("business_messaging.{field} must be true").into());
        }
    }
    assert_eq!(
        fixture
            .get("business_messaging")
            .and_then(|group| group.get("campaign_channel"))
            .and_then(Value::as_str),
        Some("whatsapp")
    );
    if !bool_field(&fixture, "catalog", "whatsapp_business_provider_seed")? {
        return Err("catalog.whatsapp_business_provider_seed must be true".into());
    }
    for field in [
        "whatsapp_channel_provider_seed",
        "publishing_capability_row",
        "campaign_destination_picker",
    ] {
        if bool_field(&fixture, "catalog", field)? {
            return Err(format!("catalog.{field} must be false").into());
        }
    }
    let sources = fixture
        .get("sources")
        .and_then(Value::as_array)
        .ok_or("fixture missing sources")?;
    if sources.len() < 4 {
        return Err("fixture must cite at least four official sources".into());
    }
    for source in sources {
        let url = source
            .get("url")
            .and_then(Value::as_str)
            .ok_or("source missing url")?;
        if !url.starts_with("https://") {
            return Err(format!("source must use https: {url}").into());
        }
        assert_eq!(
            source.get("accessed").and_then(Value::as_str),
            Some("2026-12-27")
        );
    }
    Ok(())
}

#[test]
fn whatsapp_channel_has_no_shared_publishing_destination(
) -> Result<(), Box<dyn std::error::Error>> {
    let matrix = built_in_publishing_matrix();
    let ids = matrix.provider_ids();
    if ids.iter().any(|id| id.contains("whatsapp")) {
        return Err(format!("WhatsApp must not appear in publishing matrix: {ids:?}").into());
    }
    assert!(matrix.capability("whatsapp_channel").is_none());
    assert!(matrix.capability("whatsapp_channels").is_none());
    let response = publishing_capabilities_response();
    if response
        .providers
        .iter()
        .any(|provider| provider.provider_id.to_string().contains("whatsapp"))
    {
        return Err("capabilities response must not advertise a WhatsApp destination".into());
    }

    for destination in ["whatsapp_channel", "whatsapp_channels"] {
        let request = PublishRequest {
            source_id: Uuid::from_u128(0x4584),
            source_kind: "campaign".to_string(),
            destination: ProviderId::parse(destination)?,
            media_kind: MediaKind::Text,
            asset_url: None,
            asset_bytes: None,
            caption: Some("fixture caption".to_string()),
            link: None,
            schedule_at: None,
            target_account: None,
            target_page: None,
            target_channel: Some("channel-fixture".to_string()),
            metadata: BTreeMap::new(),
            idempotency_key: format!("{destination}-verification"),
        };
        match validate_request(&matrix, &request) {
            Err(PublishError::UnknownProvider(provider)) => {
                assert_eq!(provider, destination);
                assert_eq!(
                    PublishError::UnknownProvider(provider).code(),
                    "unknown_provider"
                );
            }
            other => {
                return Err(format!(
                    "{destination} publish request must be rejected as unknown_provider, got {other:?}"
                )
                .into());
            }
        }
    }
    Ok(())
}

#[test]
fn whatsapp_channel_verification_doc_and_catalog_are_explicit(
) -> Result<(), Box<dyn std::error::Error>> {
    let integrations = read("botbook/src/07-user-interface/apps/integrations.md")?;
    for needle in [
        "WhatsApp Channel publishing",
        "explicitly unsupported as of 2026-12-27",
        "no connector seed",
        "[WhatsApp Channel verification record](../../06-channels/whatsapp-channel.md)",
    ] {
        require(&integrations, needle, "Integrations BotBook")?;
    }
    let channel_doc = read("botbook/src/06-channels/whatsapp-channel.md")?;
    for needle in [
        "Channel publishing — unsupported (verified 2026-12-27)",
        "WhatsApp Business\nCloud API",
        "no public endpoint, OAuth scope, system-user permission",
        "Business/Partner eligibility program",
        "no Channel-post text limit, media type/size limit or publishing\nrate limit",
        "https://developers.facebook.com/docs/whatsapp/cloud-api",
        "https://developers.facebook.com/docs/whatsapp/cloud-api/reference/messages",
        "https://developers.facebook.com/docs/whatsapp/business-management-api",
        "https://www.whatsapp.com/channels",
        "https://business.whatsapp.com/",
        "botserver/src/whatsapp/mod.rs",
        "botserver/crates/botmarketing/src/whatsapp.rs",
        "botserver/crates/botmarketing/src/publish.rs",
        "botserver/crates/botintegrations/src/publishing/capability.rs",
        "WHATSAPP_CHANNEL_CAPABILITY",
        "data-publish-channel=\"whatsapp\"",
        "Do not add a WhatsApp Channel connector seed",
        "unofficial automation",
    ] {
        require(&channel_doc, needle, "WhatsApp Channel BotBook")?;
    }
    let campaigns_doc = read("botbook/src/07-user-interface/apps/campaigns.md")?;
    for needle in [
        "WhatsApp Business",
        "not WhatsApp Channel posts",
        "../../06-channels/whatsapp-channel.md",
    ] {
        require(&campaigns_doc, needle, "Campaigns BotBook")?;
    }
    let fixture_value = fixture()?;
    let sources = fixture_value
        .get("sources")
        .and_then(Value::as_array)
        .ok_or("fixture missing sources")?;
    for source in sources {
        let url = source
            .get("url")
            .and_then(Value::as_str)
            .ok_or("source missing url")?;
        require(&channel_doc, url, "WhatsApp Channel BotBook source")?;
    }
    Ok(())
}

#[test]
fn whatsapp_catalog_and_campaign_studio_have_no_dead_channel_control(
) -> Result<(), Box<dyn std::error::Error>> {
    let catalog = read("botserver/src/apps/integration_catalog/providers/social_messaging.rs")?;
    require(&catalog, "\"whatsapp\"", "Integrations catalog")?;
    require(&catalog, "\"WhatsApp Business\"", "Integrations catalog")?;
    if catalog.to_lowercase().contains("whatsapp_channel")
        || catalog.to_lowercase().contains("whatsapp channel")
    {
        return Err("Integrations catalog must not add a WhatsApp Channel seed".into());
    }
    let auth = read("botserver/src/apps/integration_catalog/auth_channels.rs")?;
    require(
        &auth,
        "WhatsApp Channels publishing is unsupported (verified 2026-12-27)",
        "WhatsApp catalog instructions",
    )?;
    let steps = read("botserver/src/apps/integration_catalog/auth_steps.rs")?;
    require(
        &steps,
        "never Channel posts",
        "WhatsApp catalog setup steps",
    )?;
    let campaigns_html = read("botui/ui/suite/campaigns/campaigns.html")?;
    require(
        &campaigns_html,
        "data-publish-channel=\"whatsapp\"",
        "Campaign Studio broadcast checkbox",
    )?;
    if campaigns_html.contains("data-publish-channel=\"whatsapp_channel\"")
        || campaigns_html.contains("WhatsApp Channel")
    {
        return Err("Campaign Studio must not render a WhatsApp Channel control".into());
    }
    let whatsapp_api = read("botbook/src/08-rest-api-tools/whatsapp-api.md")?;
    require(
        &whatsapp_api,
        "not a WhatsApp Channel post",
        "WhatsApp API BotBook",
    )?;
    Ok(())
}
