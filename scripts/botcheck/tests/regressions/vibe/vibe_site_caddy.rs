//! Offline Rust botcheck regressions for issue #4519.
//!
//! These checks inspect the shipped Rust sources for the structured website
//! site_config support: allowlisted validation, rendering into both `{slug}`
//! and `{slug}-test` blocks, publish/promote/rollback propagation and
//! `.well-known/` preservation. They do not start a browser, server, cargo
//! sub-build, Node or Python.

use std::fs;
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn read(relative: &str) -> String {
    let path = root().join(relative);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

fn contains(source: &str, needle: &str, label: &str) {
    assert!(source.contains(needle), "missing {label}: {needle}");
}

fn absent(source: &str, needle: &str, label: &str) {
    assert!(!source.contains(needle), "unexpected {label}: {needle}");
}

#[test]
fn site_config_is_structured_allowlisted_and_rejects_injection() {
    let config = read("botserver/crates/botvibe/src/proxy_sites/site_config.rs");

    contains(&config, "pub struct SiteConfig", "structured config type");
    contains(&config, "pub redirects: Vec<SiteRedirect>", "custom redirects");
    contains(&config, "pub headers: BTreeMap<String, String>", "custom headers");
    contains(&config, "pub error_page: Option<String>", "404 page path");
    contains(&config, "pub spa_fallback: bool", "SPA fallback");
    contains(&config, "pub struct SiteCacheRule", "static asset cache rules");
    assert!(
        config.matches("#[serde(deny_unknown_fields)]").count() >= 3,
        "every structured config type must reject unknown Caddy fields"
    );

    contains(&config, "fn validate_path_pattern", "path pattern validation");
    contains(&config, "contains unsupported character", "character allowlist rejection");
    contains(&config, "may not contain '..' segments", "path traversal rejection");
    contains(&config, "may only use a trailing '/*' wildcard", "wildcard restriction");
    contains(&config, "must start with '/' or http(s)://", "redirect target validation");
    contains(&config, "invalid header name", "header name validation");
    contains(&config, "matches!(ch, '\"' | '\\\\' | '{' | '}')", "header value rejects quote/backslash/brace injection");
    contains(&config, "is_ascii_graphic", "header value rejects newline/control characters");
    contains(&config, "error_page must be a clean relative path", "error page traversal guard");
    contains(&config, "invalid site_config", "deserialization errors propagate");
    contains(&config, "parse_site_config", "JSON config parser");
    contains(&config, "site_config_from_payload", "project payload reader");
    contains(&config, "validate_payload_site_config", "payload validation");
    contains(&config, "MAX_REDIRECTS", "redirect cap");
    contains(&config, "MAX_HEADERS", "header cap");
    absent(&config, "Command::new", "no shell/process execution in config validation");
}

#[test]
fn site_config_renders_managed_directives_for_existing_sites() {
    let config = read("botserver/crates/botvibe/src/proxy_sites/site_config.rs");

    contains(&config, "render_site_config_directives", "directive renderer");
    contains(&config, "@gb_redir_", "named redirect matcher");
    contains(&config, "path_regexp", "prefix-preserving locale redirect matcher");
    contains(&config, "\\tredir {matcher} {} {}", "redir directive template");
    contains(&config, "\\theader {name} \\\"{value}\\\"", "response header template");
    contains(&config, "header {matcher} Cache-Control", "immutable asset cache header");
    contains(&config, "handle_errors 404", "custom 404 handler");
    contains(&config, "rewrite * /{page}", "404 rewrite");
    contains(&config, "try_files {path} {path}/ /index.html", "SPA fallback");
    contains(&config, "redirect.status", "redirect status validation");
    contains(&config, "preserve_suffix", "nested locale suffix preservation");
}

#[test]
fn caddy_block_uses_site_config_for_publish_promote_and_rollback() {
    let config = read("botserver/crates/botvibe/src/proxy_sites/caddy_config.rs");
    let deploy = read("botserver/crates/botvibe/src/proxy_sites/caddy_deploy.rs");
    let lifecycle = read("botserver/crates/botvibe/src/proxy_sites/caddy_lifecycle.rs");
    let api = read("botserver/crates/botvibe/src/api/run_metrics.rs");

    contains(&config, "site_block_for_target_with_config", "config-aware block renderer");
    contains(&config, "render_site_config_directives(site_config, &target.dir, !python)", "both block modes render config");
    contains(&config, "validate_candidate(&tmp_pull)?", "candidate validation gate kept");
    contains(&config, "push_proxy_config(&tmp_pull)?", "config push gate kept");

    contains(&deploy, "let site_config = site_config_from_payload(&project.payload)?;", "publish loads project config");
    contains(&deploy, "site_block_for_target_with_config(", "publish renders config into the target block");

    let promote = lifecycle
        .split_once("pub async fn promote_site_test_to_prod")
        .map(|(_, tail)| tail)
        .unwrap_or("");
    contains(&promote, "site_config_from_payload(&project.payload)", "promote loads project config");
    contains(&promote, "site_block_for_target_with_config(", "promote renders config");

    let rollback = lifecycle
        .split_once("pub(crate) fn rollback_site_for_sync(")
        .map(|(_, tail)| tail)
        .unwrap_or("");
    contains(&rollback, "site_config: &SiteConfig", "rollback accepts project config");
    contains(&rollback, "site_block_for_target_with_config(", "rollback renders config");
    contains(&lifecycle, "rollback_site_with_config", "config-aware production rollback");
    contains(&lifecycle, "rollback_site_test_with_config", "config-aware test rollback");
    contains(&api, "site_config_from_payload(&project.payload)", "rollback endpoint loads project config");
    contains(&api, "rollback_site_test_with_config", "test rollback endpoint keeps config");
    contains(&api, "rollback_site_with_config", "prod rollback endpoint keeps config");
}

#[test]
fn well_known_is_preserved_across_publish_promote_and_rollback() {
    let files = read("botserver/crates/botvibe/src/proxy_sites/site_files.rs");
    let caddy = read("botserver/crates/botvibe/src/proxy_sites/caddy.rs");
    let lifecycle = read("botserver/crates/botvibe/src/proxy_sites/caddy_lifecycle.rs");

    contains(&files, "PRESERVED_SITE_DIRS: [&str; 1] = [\".well-known\"]", "preserved directory list");
    contains(&files, "preserve_well_known", "preservation helper");
    contains(&files, "\"cp\".to_string()", "copy command uses direct argv");
    contains(&files, "\"-a\".to_string()", "recursive copy keeps permissions");
    absent(&files, "\"sh\"", "no shell invocation");

    let stage = caddy
        .split_once("pub(crate) fn stage_payload(")
        .map(|(_, tail)| tail)
        .unwrap_or("");
    contains(&stage, "preserve_well_known(site_dir, &new_dir)?;", "publish preserves live .well-known");

    let promote = lifecycle
        .split_once("pub async fn promote_site_test_to_prod")
        .map(|(_, tail)| tail)
        .unwrap_or("");
    contains(&promote, "preserve_well_known(&prod.dir, &new_dir)?;", "promote preserves prod .well-known");

    let rollback = lifecycle
        .split_once("pub(crate) fn rollback_site_for_sync(")
        .map(|(_, tail)| tail)
        .unwrap_or("");
    contains(&rollback, "preserve_well_known(&site_dir, &prev)?;", "rollback preserves live .well-known");
}

#[test]
fn project_api_validates_and_persists_site_config() {
    let schema = read("botserver/crates/botvibe/src/projects/schema.rs");
    let registry = read("botserver/crates/botvibe/src/projects/registry.rs");

    contains(&schema, "pub site_config: Option<serde_json::Value>", "project API field");
    contains(&schema, "alias = \"siteConfig\"", "camelCase import alias");
    contains(&registry, "validate_payload_site_config(&payload)?", "create validates payload config");
    contains(&registry, "validate_site_config_value(cfg)?", "update validates standalone config");
    contains(&registry, "object.insert(\"site_config\".to_string(), cfg.clone())", "update merges into existing payload");
    contains(&registry, "COALESCE(payload, '{}'::jsonb)", "config patch keeps other payload fields");
    contains(&registry, "payload = {base} || ${}::jsonb", "JSONB patch merge uses one payload assignment");
    absent(&registry, "site_config = $", "no raw Caddy snippet column");
}
