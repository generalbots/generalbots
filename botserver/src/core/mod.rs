// Thin re-exports from botcore crate
#[cfg(feature = "automation")]
pub use botcore::automation;
pub use botcore::bootstrap;
pub use botcore::bot_database;
pub use botcore::config;
pub use botcore::config_reload;
pub use botcore::dns;
pub use botcore::features;
pub use botcore::i18n;
#[cfg(any(feature = "research", feature = "llm"))]
pub use botcore::kb;
pub use botcore::large_org_optimizer;
pub use botcore::manifest;
pub use botcore::middleware;
pub use botcore::organization;
pub use botcore::organization_invitations;
pub use botcore::package_manager;
pub use botcore::performance;
pub use botcore::product;
pub use botcore::rate_limit;
pub use botcore::shared;
pub use botcore::urls;

// These remain as thin re-exports from their own crates
#[cfg(feature = "agent-vm")]
pub mod ai_accounts;
#[cfg(feature = "agent-vm")]
pub mod ai_accounts_chatgpt;
pub mod bot;
pub mod computer_use;
pub mod desktop_activity;
pub mod directory;
pub mod oauth;
pub mod home_site;
pub mod peer_home_site;
pub mod peer_network;
pub mod peer_payload;
pub mod peer_payloads;
pub mod sandbox;
pub mod secrets;
pub mod signed_home_site;
pub mod session;
pub mod state;
pub mod user_memory;
// Keep the incus module if needed
pub use botcore::incus;
