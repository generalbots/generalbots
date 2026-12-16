//! Required source-contract checks for the #4223 epic audit.

use super::checks::{contract, Check};
use super::snapshot::{Snapshot, AUDIT_DOC, CONTRACT_FILES};

pub(super) fn run(snap: &Snapshot) -> Vec<Check> {
    let migration = "botserver/migrations/6.9.100-saas-providers-and-accounts/up.sql";
    let schema = "botschema/src/commercial.rs";
    let api_mod = "botserver/crates/botcloud/src/api/mod.rs";
    let doc = snap.get(AUDIT_DOC).unwrap_or("");

    let migration_tokens = [
        "saas_installations",
        "saas_providers",
        "saas_provider_domains",
        "saas_provider_grants",
        "saas_provider_offers",
        "saas_customer_accounts",
        "saas_customer_service_bindings",
        "saas_commercial_record_links",
        "saas_reconciliation_runs",
    ];
    let schema_tokens = [
        "saas_installations",
        "saas_providers",
        "saas_customer_accounts",
        "saas_customer_service_bindings",
        "saas_provider_grants",
    ];
    let route_tokens = [
        "/api/cloud/admin/saas-providers",
        "/api/cloud/provider/offers",
        "/api/cloud/quotes",
        "/api/cloud/organizations/:org_id/workspaces/:ws_id/migrations",
        "/api/cloud/ai/offers",
        "configure_provider_workspace_routes",
    ];
    let missing_modules: Vec<&str> = CONTRACT_FILES
        .iter()
        .filter(|path| **path != AUDIT_DOC)
        .copied()
        .filter(|path| !snap.has_file(path))
        .collect();
    let mut missing_doc = Vec::new();
    for number in 4224..=4244 {
        let marker = format!("#{number}");
        if !doc.contains(&marker) {
            missing_doc.push(marker);
        }
    }
    for heading in [
        "## Child issue audit",
        "## Epic acceptance evidence",
        "## Cross-execution dependencies",
    ] {
        if !doc.contains(heading) {
            missing_doc.push(heading.to_string());
        }
    }

    vec![
        contract(
            "#4224",
            "migration.provider_registry",
            "provider registry migration tables",
            snap.has_all(migration, &migration_tokens),
            "provider registry/account migration contains the core tables",
            "provider registry migration is missing required table definitions",
        ),
        contract(
            "#4224",
            "schema.commercial_tables",
            "canonical commercial schema",
            snap.has_all(schema, &schema_tokens),
            "botschema commercial tables cover installations, providers, accounts and grants",
            "botschema commercial tables are missing required definitions",
        ),
        contract(
            "#4224",
            "routes.commercial_api",
            "cloud commercial routes mounted",
            snap.has_all(api_mod, &route_tokens),
            "admin providers, provider offers, quotes, migrations and AI routes are registered",
            "api/mod.rs does not register all required commercial routes",
        ),
        contract(
            "#4224",
            "modules.domain_contracts",
            "epic domain modules present",
            missing_modules.is_empty(),
            "epic contract files exist in the working tree",
            format!("missing contract files: {}", missing_modules.join(", ")),
        ),
        contract(
            "#4223",
            "assurance.checklist",
            "assurance checklist covers children",
            missing_doc.is_empty(),
            "assurance checklist names every child and required section",
            format!("assurance checklist is missing: {}", missing_doc.join(", ")),
        ),
    ]
}
