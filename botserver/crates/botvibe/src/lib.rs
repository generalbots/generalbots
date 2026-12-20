//! Vibe project automation.
//!
//! The crate exposes its modules, not a flattened item list (#1500): callers
//! spell the namespace they use (`botvibe::permissions::PermissionEngine`,
//! `botvibe::sessions::SessionRoutes`) so a rename inside a module stays
//! visible at the call site.

pub mod agent_loop;
pub mod agents;
pub mod agents_api;
pub mod api;
pub mod backups;
pub mod bootstrap;
pub mod bootstrap_backfill;
pub mod browser;
pub mod browser_driver;
pub mod browser_driver_api;
pub mod browser_memory;
pub mod browser_memory_api;
pub mod caddy;
pub mod canvases;
pub mod capability_registry;
pub mod catalog_persistence;
pub mod change_trace;
pub mod daily_briefing;
pub mod deploy_source;
pub mod doctor;
pub mod domain_auth;
pub mod domains;
pub mod domains_api;
pub mod domains_tool;
pub mod eviction;
pub mod git_mode;
pub mod gitflow;
pub mod grounding;
pub mod harness;
pub mod issues;
pub mod kiro_bridge;
pub mod knowledge_graph;
pub mod llm_client;
pub mod mcp_bridge;
mod mcp_bridge_support;
pub mod members_api;
pub mod metering;
pub mod metering_api;
pub mod metering_schema;
mod metering_vm_hours;
pub mod moa;
pub mod moa_api;
pub mod ops;
pub mod ops_api;
pub mod ops_tools;
pub mod permissions;
pub mod permissions_api;
pub mod pipeline;
pub mod planner;
pub mod planner_api;
pub mod policy;
pub mod proactivity;
pub mod proactivity_api;
pub mod project_db;
pub mod project_locks;
pub mod projects;
pub mod projects_api;
pub mod prompt_manager;
pub mod proxy_sites;
pub mod publish;
pub mod rbac;
pub mod retention;
pub mod run_store;
#[cfg(test)]
mod run_store_test_memory;
pub mod scaffold;
pub mod scaffold_locks;
pub mod schema;
pub mod sessions;
pub mod settings;
pub mod site_env;
pub mod skill_loader;
pub mod skills;
pub mod skills_marketplace;
pub mod skills_store;
pub mod teams;
pub mod telemetry;
pub mod templates;
pub mod tool_executor;
pub mod types;
pub(crate) mod placement_sync;
pub(crate) mod vm_incus;
pub mod vm_host_ops;
pub mod vm_lifecycle;
pub mod vms_api;
pub mod websearch;
pub mod wired_tools;
pub mod workspace_run;

mod re_cache;
