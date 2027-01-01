// Core (Always available)
pub mod core;
pub use self::core::*;
// #3328 — XRM categories / content / programmes / Intel tables.
pub mod xrm_catalog;
pub use self::xrm_catalog::*;
pub mod xrm_content_tables;
pub use self::xrm_content_tables::*;
pub mod xrm_intel;
pub use self::xrm_intel::*;
pub mod xrm_programme_tables;
pub use self::xrm_programme_tables::*;
// #3330 / #3331 — form tricks, fill runs, XRM tasks, discovered forms,
// profile facts and versioned prompts.
pub mod xrm_forms;
pub use self::xrm_forms::*;
#[cfg(feature = "tasks")]
pub mod tasks;
#[cfg(feature = "mail")]
pub mod mail;
#[cfg(feature = "mail")]
pub use self::mail::*;
#[cfg(feature = "people")]
pub mod people;
#[cfg(feature = "people")]
pub use self::people::*;
#[cfg(feature = "tickets")]
pub mod tickets;
#[cfg(feature = "tickets")]
pub use self::tickets::*;
#[cfg(feature = "billing")]
pub mod billing;
#[cfg(feature = "billing")]
pub use self::billing::*;
#[cfg(feature = "attendant")]
pub mod attendant;
#[cfg(feature = "attendant")]
pub use self::attendant::*;
#[cfg(feature = "calendar")]
pub mod calendar;
#[cfg(feature = "calendar")]
pub use self::calendar::*;
#[cfg(feature = "goals")]
pub mod goals;
#[cfg(feature = "goals")]
pub use self::goals::*;
#[cfg(feature = "goals")]
pub mod business_plan_tables;
#[cfg(feature = "goals")]
pub use self::business_plan_tables::*;
#[cfg(feature = "canvas")]
pub mod canvas;
#[cfg(feature = "canvas")]
pub use self::canvas::*;
#[cfg(feature = "workspaces")]
pub mod workspaces;
#[cfg(feature = "workspaces")]
pub use self::workspaces::*;
#[cfg(feature = "social")]
pub mod social;
#[cfg(feature = "social")]
pub use self::social::*;
#[cfg(feature = "analytics")]
pub mod analytics;
#[cfg(feature = "compliance")]
pub mod compliance;
#[cfg(feature = "compliance")]
pub use self::compliance::*;
#[cfg(feature = "meet")]
pub mod meet;
#[cfg(feature = "meet")]
pub use self::meet::*;
#[cfg(feature = "research")]
pub mod research;
#[cfg(feature = "research")]
pub use self::research::*;

#[cfg(feature = "learn")]
pub mod learn;
#[cfg(feature = "learn")]
pub use self::learn::*;
#[cfg(feature = "project")]
pub mod project;
#[cfg(feature = "project")]
pub use self::project::*;
#[cfg(feature = "dashboards")]
pub mod dashboards;
#[cfg(feature = "dashboards")]
pub use self::dashboards::*;
#[cfg(feature = "video")]
pub mod video;
#[cfg(feature = "video")]
pub use self::video::*;
#[cfg(feature = "security")]
pub mod security;
#[cfg(feature = "security")]
pub use self::security::*;
#[cfg(feature = "agents")]
pub mod agents;
#[cfg(feature = "agents")]
pub use self::agents::*;
pub mod runs;
pub use self::runs::*;
#[cfg(feature = "browse")]
pub mod browse;
#[cfg(feature = "browse")]
pub use self::browse::*;
#[cfg(feature = "consent")]
pub mod consent;
#[cfg(feature = "consent")]
pub use self::consent::*;
#[cfg(feature = "marketplace")]
pub mod marketplace;
#[cfg(feature = "marketplace")]
pub use self::marketplace::*;
#[cfg(feature = "integrations")]
pub mod integrations;
#[cfg(feature = "integrations")]
pub use self::integrations::*;
#[cfg(feature = "autotask")]
pub mod autotask;
#[cfg(feature = "autotask")]
pub use self::autotask::*;
#[cfg(feature = "memory")]
pub mod memory;
#[cfg(feature = "memory")]
pub use self::memory::*;
#[cfg(feature = "channels")]
pub mod channels;
#[cfg(feature = "channels")]
pub use self::channels::*;
#[cfg(feature = "cloud")]
pub mod cloud;
#[cfg(feature = "cloud")]
pub use self::cloud::*;
#[cfg(feature = "cloud")]
pub mod commercial;
#[cfg(feature = "cloud")]
pub use self::commercial::*;
pub mod drive;
pub use self::drive::*;
pub mod email_integration;
pub use self::email_integration::*;
pub mod desktop;
pub use self::desktop::*;
pub mod database_manager;
pub use self::database_manager::*;
pub mod banking;
pub use self::banking::*;
pub mod weba;
pub use self::weba::*;

// #3321 — Vault metadata, shares, audit events and step-up grants.
pub mod vault;
pub use self::vault::*;

// #4638 — canonical durable device pairing requests and paired-device grants.
pub mod device_pairing_tables;
pub use self::device_pairing_tables::*;

#[cfg(test)]
mod tests;
#[cfg(test)]
#[path = "schema_invariants_tests.rs"]
mod schema_invariants_tests;
#[cfg(test)]
#[path = "struct_contract_tests.rs"]
mod struct_contract_tests;
