//! Open UI/route/persistence wiring checks for the #4223 epic audit.

use super::checks::{wiring, Check};
use super::snapshot::Snapshot;

pub(super) fn run(snap: &Snapshot) -> Vec<Check> {
    let api_mod = "botserver/crates/botcloud/src/api/mod.rs";
    let mut checks = Vec::new();

    checks.push(wiring(
        "#4224",
        "ui.saas_provider_admin",
        "Cloud SaaS provider admin UI",
        snap.any_contains("botui/ui/cloud/", "saas-providers", None)
            || snap.any_contains("botui/ui/login/", "saas-providers", None),
        "Cloud UI references the SaaS provider admin API",
        "no Cloud/Login page references /api/cloud/admin/saas-providers; admin UI and fragment routes are not wired",
    ));
    checks.push(wiring(
        "#4225",
        "routes.reconciliation_report",
        "legacy reconciliation report route",
        snap.contains(api_mod, "saas_reconciliation")
            || snap.contains(api_mod, "ownership-summary"),
        "reconciliation or ownership summary route is mounted",
        "saas_reconciliation planner is not mounted as an HTTP/report route",
    ));
    checks.push(wiring(
        "#4226",
        "ui.products_cloud_offers",
        "Products Sell in Cloud UI",
        snap.any_contains("botui/ui/suite/products/", "/api/products/cloud-offers", None),
        "Products Suite references the Cloud offer API",
        "Products Suite has no /api/products/cloud-offers editor or preview/publish controls",
    ));
    checks.push(wiring(
        "#4226",
        "store.cloud_offers_durable",
        "Products offer persistence",
        snap.contains("botserver/crates/botproducts/src/cloud_offers.rs", "INSERT INTO")
            || snap.contains("botserver/crates/botproducts/src/cloud_offers.rs", "sql_query"),
        "Products Cloud offers use database persistence",
        "CloudOfferStore is in process memory; published offers are not durable tables",
    ));
    checks.push(wiring(
        "#4227",
        "routes.storefront_context",
        "storefront context handlers mounted",
        snap.contains(api_mod, "/api/cloud/storefront")
            || snap.contains(api_mod, "storefront_context::"),
        "storefront APIs are mounted in the cloud router",
        "storefront_context handlers are not mounted in api::configure_cloud_api_routes",
    ));
    checks.push(wiring(
        "#4227",
        "ui.storefront_context",
        "storefront context controller loaded",
        snap.any_contains(
            "botui/ui/cloud/",
            "storefront-context.js",
            Some("storefront-context.js"),
        ) || snap.any_contains(
            "botui/ui/login/",
            "storefront-context.js",
            Some("storefront-context.js"),
        ),
        "Login/Cloud UI loads storefront-context.js",
        "storefront-context.js is not referenced by Login or Cloud pages",
    ));
    checks.push(wiring(
        "#4228",
        "shell.cloud_shell_files",
        "Cloud shell source",
        snap.has_file("botui/ui/cloud/css/cloud-shell.css")
            && snap.contains("botui/ui/cloud/js/cloud-shell.js", "#4228"),
        "Cloud shell JS/CSS exist in the worktree",
        "Cloud shell JS/CSS are missing or incomplete",
    ));
    checks.push(wiring(
        "#4229",
        "ui.signup_review",
        "signup review module loaded",
        snap.any_contains(
            "botui/ui/login/",
            "signup-review.js",
            Some("signup-review.js"),
        ) || snap.any_contains(
            "botui/ui/cloud/",
            "signup-review.js",
            Some("signup-review.js"),
        ),
        "Login/Cloud page loads signup-review.js",
        "signup-review.js is not referenced by signup.html or Login server",
    ));
    checks.push(wiring(
        "#4230",
        "ui.signup_resume",
        "signup resume module loaded",
        snap.any_contains(
            "botui/ui/login/",
            "signup-resume.js",
            Some("signup-resume.js"),
        ) || snap.any_contains(
            "botui/ui/cloud/",
            "signup-resume.js",
            Some("signup-resume.js"),
        ),
        "Login/Cloud page loads signup-resume.js",
        "signup-resume.js is not referenced by the Login page",
    ));
    checks.push(wiring(
        "#4231",
        "api.list_bots_enrichment",
        "list_bots deterministic identity",
        snap.contains("botserver/crates/botcloud/src/api/catalog.rs", "enrich_list_payload")
            || snap.contains("botserver/crates/botcloud/src/api/catalog.rs", "LIST_BOTS_ORDER_SQL"),
        "list_bots applies deterministic first/newest enrichment",
        "list_bots still orders by name and never calls enrich_list_payload/LIST_BOTS_ORDER_SQL",
    ));
    checks.push(wiring(
        "#4232",
        "ui.bot_create_wired",
        "Create bot sheet wired",
        snap.any_contains("botui/ui/cloud/", "/cloud/partials/bots/new", None)
            || snap.any_contains(
                "botui/ui/cloud/",
                "cloud-bot-create.js",
                Some("cloud-bot-create.js"),
            ),
        "Cloud UI references the create-bot sheet/controller",
        "Cloud UI never references /cloud/partials/bots/new or cloud-bot-create.js",
    ));
    checks.push(wiring(
        "#4233",
        "store.quote_durable",
        "quote order persistence",
        snap.contains("botserver/crates/botcloud/src/quote_service.rs", "INSERT INTO")
            || snap.contains("botserver/crates/botcloud/src/quote_service.rs", "sql_query"),
        "quote service persists accepted quotes/orders",
        "QuoteService uses in-memory maps without durable quote/order storage",
    ));
    checks.push(wiring(
        "#4236",
        "ui.private_cloud_wired",
        "Private Cloud delivery wired",
        snap.any_contains(
            "botui/ui/cloud/",
            "private-cloud-delivery.js",
            Some("private-cloud-delivery.js"),
        ) || snap.any_contains("botui/ui/cloud/", "/private-cloud/quote-requests", None)
            || snap.any_contains("botui/ui/cloud/", "/private-cloud/deployments", None),
        "Cloud UI loads Private Cloud delivery UI",
        "private-cloud-delivery.js and quote/deployment APIs are not referenced by Cloud pages",
    ));
    checks.push(wiring(
        "#4237",
        "ui.workspace_migration_wired",
        "workspace migration UI wired",
        snap.any_contains("botui/ui/cloud/", "/migrations", None),
        "Cloud UI exposes workspace migration actions",
        "no Cloud UI invokes workspace migration plan/review/action routes",
    ));
    checks.push(wiring(
        "#4238",
        "outbox.producers",
        "commercial outbox producers wired",
        [
            "botserver/crates/botcloud/src/api/signup.rs",
            "botserver/crates/botcloud/src/api/checkout.rs",
            "botserver/crates/botcloud/src/api/quote_api.rs",
            "botserver/crates/botcloud/src/webhook/configure_webhook_routes.rs",
            "botserver/crates/botcloud/src/webhook/process_refund.rs",
        ]
        .iter()
        .any(|path| {
            snap.contains(path, "enqueue_event") || snap.contains(path, "commercial_events")
        }),
        "a commercial flow enqueues provider outbox events",
        "signup/checkout/quote/webhook paths do not call enqueue_event or commercial_events",
    ));
    checks.push(wiring(
        "#4239",
        "ui.provider_workspace_wired",
        "provider workspace UI wired",
        snap.any_contains(
            "botui/ui/suite/xrm/",
            "xrm-provider-workspace.js",
            Some("xrm-provider-workspace.js"),
        ) || snap.any_contains(
            "botui/ui/suite/xrm/",
            "/api/cloud/provider/workspaces",
            None,
        ) || snap.any_contains(
            "botui/ui/cloud/",
            "/api/cloud/provider/workspaces",
            None,
        ),
        "XRM/Cloud UI loads the provider workspace controller",
        "xrm-provider-workspace.js is not referenced by XRM/Cloud pages",
    ));
    checks.push(wiring(
        "#4240",
        "ui.ai_allowance",
        "AI allowance UI wired",
        snap.any_contains("botui/ui/cloud/", "/api/cloud/ai/subscriptions", None)
            || snap.any_contains("botui/ui/cloud/", "/api/cloud/ai/offers", None)
            || snap.any_contains("botui/ui/cloud/", "ai-budget", None),
        "Cloud UI calls the AI subscription/allowance API",
        "Cloud Home/LLM/Settings have no allowance, remaining-unit, overage or BYOK usage panel",
    ));
    checks.push(wiring(
        "#4240",
        "inference.reserve_settle",
        "hosted inference reserves, settles and releases through the AI ledger",
        snap.has_all(
            "botserver/src/core/bot/pipeline/llm_subscription_budget.rs",
            &[
                "reserve_hosted_turn",
                "settle_hosted_inference",
                "release_hosted_inference",
            ],
        ) && snap.has_all(
            "botserver/crates/botcloud/src/ai_subscription/hosted_inference.rs",
            &["reserve_usage", "settle_usage", "release_usage"],
        ) && snap.has_all(
            "botserver/src/core/bot/pipeline/llm_budget.rs",
            &["reserve_hosted_turn", "release_hosted_turn", "settle_hosted_turn"],
        ),
        "Hosted inference pipeline path invokes AI subscription reserve/settle/release",
        "Hosted inference still uses only llm_budget; AI subscription reserve/settle/release are reachable only through HTTP routes",
    ));

    checks
}
