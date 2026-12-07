pub mod plugin;
pub mod db_utils;
pub mod alm_setup;
pub mod cache;
pub mod checksum;
pub mod cli;
pub mod cli_audit;
pub mod cli_display;
pub mod cli_ops;
pub mod cli_secrets;
pub mod component;
pub mod container;
pub mod facade;
pub mod facade_connection;
pub mod facade_container;
pub mod facade_download;
pub mod installer;
pub mod installer_regs;
pub mod installer_vault;
pub mod infra_defaults;
pub mod stack_topology;
pub mod install_plan;
pub mod dns_config;
pub mod meet_config;
pub mod stalwart_config;
pub mod mail_health;
pub mod mail_provision;
pub mod os;
pub mod observability_config;
pub mod safe_staging;
pub mod setup;
pub mod desktop_hardening;
pub mod pg_scram;
pub mod port_guard;
pub mod protected_file;
pub mod proxy_config;
pub mod edge_ha;
pub mod secrets_engine;
pub mod openbao_config;
pub mod openbao_fetch;
pub mod openbao_migration;

// #1347/#1732 — package_manager duplication note: the module that is actually
// invoked at boot is `botcore::package_manager` (botserver main.rs CLI and
// init.rs). The files in this crate that also exist there (setup, cache,
// alm_setup, cli, facade, container, os, component, installer) are the
// drift-prone copies documented in issue #1347 section 3; only `plugin`,
// `component`, `container` and the installer registry/vault modules are shared
// from here via re-exports and direct calls. Within this crate there are no
// numeric duplicates: `installer_regs/` and `installer_vault/` are the single
// homes for every `register_*` entry and every Vault step (#1732). Do not edit a
// drifted copy expecting a behavior change at runtime — check which side the
// caller imports first.

use rand::Rng;
use serde::{Deserialize, Serialize};

pub fn generate_random_string(length: usize) -> String {
    let charset = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
    let mut rng = rand::rng();
    (0..length)
        .map(|_| {
            let idx = rng.random_range(0..charset.len());
            charset[idx] as char
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum InstallMode {
    Local,
    Container,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OsType {
    Linux,
    MacOS,
    Windows,
}

pub use installer::PackageManager;
