//! Synthetic self-test for the #4223 epic audit.

use std::collections::BTreeMap;

use super::checks::{evaluate, Kind, Status};
use super::snapshot::{Snapshot, AUDIT_DOC, CONTRACT_FILES};

pub(super) fn run() -> i32 {
    let empty = Snapshot {
        files: BTreeMap::new(),
    };
    let empty_checks = evaluate(&empty);
    let empty_fails = empty_checks
        .iter()
        .filter(|c| c.kind == Kind::Contract && c.status == Status::Fail)
        .count();
    let empty_warns = empty_checks
        .iter()
        .filter(|c| c.kind == Kind::Wiring && c.status == Status::Warn)
        .count();
    let mut failures = Vec::new();
    if empty_fails == 0 {
        failures.push("empty snapshot did not fail contract checks");
    }
    if empty_warns == 0 {
        failures.push("empty snapshot did not report wiring gaps");
    }

    let mut files = BTreeMap::new();
    for rel in CONTRACT_FILES {
        files.insert((*rel).to_string(), "// fixture module\n".to_string());
    }
    files.insert(
        "botserver/migrations/6.9.100-saas-providers-and-accounts/up.sql".to_string(),
        "saas_installations saas_providers saas_provider_domains saas_provider_grants \
         saas_provider_offers saas_customer_accounts saas_customer_service_bindings \
         saas_commercial_record_links saas_reconciliation_runs"
            .to_string(),
    );
    files.insert(
        "botschema/src/commercial.rs".to_string(),
        "saas_installations saas_providers saas_customer_accounts \
         saas_customer_service_bindings saas_provider_grants"
            .to_string(),
    );
    files.insert(
        "botserver/crates/botcloud/src/api/mod.rs".to_string(),
        "/api/cloud/admin/saas-providers /api/cloud/provider/offers /api/cloud/quotes \
         /api/cloud/organizations/:org_id/workspaces/:ws_id/migrations \
         /api/cloud/ai/offers configure_provider_workspace_routes"
            .to_string(),
    );
    let mut doc = String::from(
        "## Child issue audit\n## Epic acceptance evidence\n## Cross-execution dependencies\n",
    );
    for number in 4224..=4244 {
        doc.push_str(&format!("#{number} "));
    }
    files.insert(AUDIT_DOC.to_string(), doc);
    let fixture = Snapshot { files };
    let fixture_checks = evaluate(&fixture);
    if fixture_checks
        .iter()
        .any(|c| c.kind == Kind::Contract && c.status == Status::Fail)
    {
        failures.push("complete fixture failed contract checks");
    }

    let mut ui = Snapshot {
        files: BTreeMap::new(),
    };
    ui.files.insert(
        "botui/ui/cloud/page.html".to_string(),
        "<script src=\"/cloud/js/storefront-context.js\"></script>".to_string(),
    );
    ui.files.insert(
        "botui/ui/cloud/js/storefront-context.js".to_string(),
        "// self".to_string(),
    );
    if !ui.any_contains(
        "botui/ui/cloud/",
        "storefront-context.js",
        Some("storefront-context.js"),
    ) {
        failures.push("wiring scan missed a reference in another file");
    }
    ui.files.insert(
        "botui/ui/cloud/only.html".to_string(),
        "storefront-context.js".to_string(),
    );
    if !ui.any_contains("botui/ui/cloud/only.html", "storefront-context.js", None) {
        failures.push("prefix scan missed exact file");
    }

    if failures.is_empty() {
        println!("cloud-epic-audit self-test: passed");
        0
    } else {
        for failure in failures {
            eprintln!("FAIL: {failure}");
        }
        1
    }
}
