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
        "/api/cloud/admin/saas-providers \
         /api/cloud/admin/saas-providers/eligible-organizations \
         /api/cloud/admin/saas-providers/:provider_id/domains \
         /api/cloud/admin/saas-providers/:provider_id/grants \
         /api/cloud/admin/installations/:installation_id/ownership-summary \
         /api/cloud/admin/installations/:installation_id/feature-switch \
         /api/cloud/provider/offers /api/cloud/quotes \
         /api/cloud/storefront/providers /api/cloud/storefront/offers \
         /api/cloud/storefront/context \
         /api/cloud/organizations/:org_id/workspaces/:ws_id/migrations \
         /api/cloud/organizations/:org_id/workspaces/:ws_id/migrations/:job_id/action \
         /api/cloud/organizations/:org_id/private-cloud/quote-requests \
         /api/cloud/organizations/:org_id/private-cloud/deployments \
         /api/cloud/ai/offers configure_provider_workspace_routes"
            .to_string(),
    );
    files.insert(
        "botserver/crates/botproducts/src/list_price_lists.rs".to_string(),
        "/api/products/cloud-offers /api/products/cloud-offers/:offer_id \
         /api/products/cloud-offers/preview /api/products/cloud-offers/publish \
         /api/products/cloud-offers/retire \
         /api/products/cloud-offers/:offer_id/revisions/:revision"
            .to_string(),
    );
    files.insert(
        "issues/app-contracts/apps.toml".to_string(),
        "/api/products/cloud-offers /api/products/cloud-offers/publish \
         /api/cloud/storefront/providers /api/cloud/storefront/offers \
         /api/cloud/organizations/:org_id/private-cloud/quote-requests \
         /api/cloud/organizations/:org_id/private-cloud/deployments \
         /api/cloud/organizations/:org_id/workspaces/:ws_id/migrations \
         /api/cloud/organizations/:org_id/workspaces/:ws_id/migrations/:job_id/action \
         /api/xrm/provider-timeline /api/cloud/provider/workspaces"
            .to_string(),
    );
    let mut doc = String::from(
        "## Child issue audit\n## Epic acceptance evidence\n## Cross-execution dependencies\n\
         saas-providers.html products-cloud.js cloud_offers_db.rs private-cloud.html \
         cloud-migrations.js cloud-provider-workspace.js xrm-provider-timeline.js \
         cloud-ai-usage.js cloud-shell.js\n",
    );
    for number in 4224..=4244 {
        doc.push_str(&format!("#{number} "));
    }
    files.insert(AUDIT_DOC.to_string(), doc);
    let fixture_checks = evaluate(&Snapshot {
        files: files.clone(),
    });
    if fixture_checks
        .iter()
        .any(|c| c.kind == Kind::Contract && c.status == Status::Fail)
    {
        failures.push("complete fixture failed contract checks");
    }

    let mut missing_route = files.clone();
    let apps = missing_route
        .get_mut("issues/app-contracts/apps.toml")
        .expect("app contracts fixture");
    *apps = apps.replace("/api/cloud/storefront/providers", "/api/cloud/storefront/missing");
    let missing_route_checks = evaluate(&Snapshot { files: missing_route });
    if !missing_route_checks.iter().any(|c| {
        c.id == "contracts.cloud_surface_routes" && c.status == Status::Fail
    }) {
        failures.push("missing Cloud app-contract route was not rejected");
    }

    let mut missing_doc_token = files.clone();
    let doc = missing_doc_token
        .get_mut(AUDIT_DOC)
        .expect("audit doc fixture");
    *doc = doc.replace("cloud_offers_db.rs", "removed-doc-token");
    let stale_doc_checks = evaluate(&Snapshot {
        files: missing_doc_token,
    });
    if !stale_doc_checks
        .iter()
        .any(|c| c.id == "assurance.checklist" && c.status == Status::Fail)
    {
        failures.push("stale audit checklist token was not rejected");
    }

    let mut durable = BTreeMap::new();
    durable.insert(
        "botserver/crates/botproducts/src/cloud_offers_db.rs".to_string(),
        "products_cloud_catalogs INSERT INTO products_cloud_catalogs \
         UPDATE products_cloud_catalogs"
            .to_string(),
    );
    durable.insert(
        "botserver/migrations/7.1.0-products-cloud-catalogs/up.sql".to_string(),
        "products_cloud_catalogs".to_string(),
    );
    let durable_checks = evaluate(&Snapshot { files: durable });
    if !durable_checks
        .iter()
        .any(|c| c.id == "store.cloud_offers_durable" && c.status == Status::Pass)
    {
        failures.push("durable Products offer catalog fixture did not pass");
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
