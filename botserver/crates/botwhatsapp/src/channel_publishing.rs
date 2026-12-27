//! Verified WhatsApp Channel publishing boundary (#4584).
//!
//! As of 2026-12-27 Meta's official WhatsApp developer documentation exposes
//! WhatsApp Business Cloud API messaging to contact phone numbers (including
//! approved templates and media messages) and the Business Management API, but
//! no public API for publishing posts to WhatsApp Channels. No OAuth scope,
//! permission, eligibility/partner program or Channel-post media/rate limit is
//! documented. This module records that decision so a connector or publishing
//! capability row cannot be added without revisiting the official docs.

/// Machine-readable boundary between WhatsApp Business messaging and Channel
/// publishing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WhatsAppChannelCapability {
    pub display_name: &'static str,
    pub channel_display_name: &'static str,
    pub channel_posting_api: bool,
    pub channel_posting_permissions_or_scopes: bool,
    pub channel_posting_media_limits: bool,
    pub channel_posting_eligibility_program: bool,
    pub cloud_api_contact_messaging: bool,
    pub cloud_api_message_templates: bool,
    pub cloud_api_media_messages: bool,
    pub destination_registered: bool,
    pub unofficial_automation: bool,
    pub existing_campaign_channel: &'static str,
    pub cloud_api_docs: &'static str,
    pub messages_reference: &'static str,
    pub business_management_reference: &'static str,
    pub channels_overview: &'static str,
    pub business_platform: &'static str,
    pub verified_at: &'static str,
}

/// Capability snapshot pinned by offline verification tests.
pub const WHATSAPP_CHANNEL_CAPABILITY: WhatsAppChannelCapability = WhatsAppChannelCapability {
    display_name: "WhatsApp Business",
    channel_display_name: "WhatsApp Channel",
    channel_posting_api: false,
    channel_posting_permissions_or_scopes: false,
    channel_posting_media_limits: false,
    channel_posting_eligibility_program: false,
    cloud_api_contact_messaging: true,
    cloud_api_message_templates: true,
    cloud_api_media_messages: true,
    destination_registered: false,
    unofficial_automation: false,
    existing_campaign_channel: "whatsapp",
    cloud_api_docs: "https://developers.facebook.com/docs/whatsapp/cloud-api",
    messages_reference: "https://developers.facebook.com/docs/whatsapp/cloud-api/reference/messages",
    business_management_reference: "https://developers.facebook.com/docs/whatsapp/business-management-api",
    channels_overview: "https://www.whatsapp.com/channels",
    business_platform: "https://business.whatsapp.com/",
    verified_at: "2026-12-27",
};

#[cfg(test)]
mod tests {
    use super::WHATSAPP_CHANNEL_CAPABILITY;
    use serde_json::Value;
    use std::fs;
    use std::path::PathBuf;

    fn repo_root() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("..")
    }

    fn read(relative: &str) -> Result<String, std::io::Error> {
        fs::read_to_string(repo_root().join(relative))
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
    fn whatsapp_channel_metadata_matches_the_fixture(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let capability = WHATSAPP_CHANNEL_CAPABILITY;
        assert_eq!(capability.display_name, "WhatsApp Business");
        assert_eq!(capability.channel_display_name, "WhatsApp Channel");
        assert!(!capability.channel_posting_api);
        assert!(!capability.channel_posting_permissions_or_scopes);
        assert!(!capability.channel_posting_media_limits);
        assert!(!capability.channel_posting_eligibility_program);
        assert!(capability.cloud_api_contact_messaging);
        assert!(capability.cloud_api_message_templates);
        assert!(capability.cloud_api_media_messages);
        assert!(!capability.destination_registered);
        assert!(!capability.unofficial_automation);
        assert_eq!(capability.existing_campaign_channel, "whatsapp");
        assert_eq!(capability.verified_at, "2026-12-27");

        let raw = read(
            "botserver/crates/botintegrations/tests/fixtures/whatsapp_channel_verification.json",
        )?;
        let fixture: Value = serde_json::from_str(&raw)?;
        assert_eq!(
            str_field(&fixture, "decision")?,
            "channel_publishing_unsupported_use_business_broadcast"
        );
        assert_eq!(str_field(&fixture, "display_name")?, capability.display_name);
        assert_eq!(
            str_field(&fixture, "channel_display_name")?,
            capability.channel_display_name
        );
        assert_eq!(str_field(&fixture, "verified_at")?, capability.verified_at);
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
            Some(capability.existing_campaign_channel)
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
}
