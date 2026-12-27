//! Verified Snapchat capability metadata (#4586).
//!
//! Snapchat's official developer surface is the Marketing/Ads API. No general
//! organic publishing API for Public Profiles, Spotlight or Stories could be
//! verified as of 2026-12-27, so this provider stays ads-only.

/// Machine-readable boundary between Snapchat Ads and organic publishing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SnapchatCapability {
    /// Label any Integrations/Campaign surface must use: Ads, never organic.
    pub display_name: &'static str,
    pub ads_only: bool,
    pub organic_public_profiles: bool,
    pub organic_spotlight: bool,
    pub organic_stories: bool,
    pub ads_api_base: &'static str,
    pub oauth_base: &'static str,
    pub oauth_scope: &'static str,
    pub creative_type: &'static str,
    pub headline_max_chars: usize,
    pub verified_at: &'static str,
}

/// Snapchat capability snapshot pinned by offline verification tests.
pub const SNAPCHAT_CAPABILITY: SnapchatCapability = SnapchatCapability {
    display_name: "Snapchat Ads",
    ads_only: true,
    organic_public_profiles: false,
    organic_spotlight: false,
    organic_stories: false,
    ads_api_base: super::SnapchatProvider::API_BASE,
    oauth_base: super::SnapchatProvider::OAUTH_BASE,
    oauth_scope: "snapchat-marketing-api",
    creative_type: "SNAP_AD",
    headline_max_chars: 34,
    verified_at: "2026-12-27",
};
