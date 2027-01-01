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
        snap.has_file("botui/ui/cloud/saas-providers.html")
            && snap.contains("botui/ui/cloud/js/cloud-saas-providers.js", "/api/cloud/admin/saas-providers")
            && snap.contains("botui/ui/cloud/js/cloud-saas-providers.js", "domain-verify-btn")
            && snap.contains("botui/ui/cloud/partials/sidebar.html", "saas-providers"),
        "Cloud SaaS provider page, controller, domain controls and admin navigation are wired",
        "Cloud SaaS provider admin page/controller, domain actions or navigation are not wired",
    ));
    checks.push(wiring(
        "#4225",
        "routes.reconciliation_report",
        "ownership and reconciliation routes mounted",
        snap.has_all(
            api_mod,
            &[
                "ownership-summary",
                "reconciliation/dry-run",
                "reconciliation/apply",
                "review-queue",
                "feature-switch",
            ],
        ),
        "ownership summary, reconciliation, review queue and feature-switch routes are mounted",
        "one or more ownership/reconciliation admin routes are not mounted",
    ));
    checks.push(wiring(
        "#4225",
        "ui.reconciliation_controls",
        "reconciliation admin controls wired",
        snap.any_contains("botui/ui/cloud/", "/reconciliation/dry-run", None)
            || snap.any_contains("botui/ui/cloud/", "feature-switch", None)
            || snap.any_contains("botui/ui/cloud/", "review-queue", None),
        "Cloud admin UI invokes reconciliation and feature-switch controls",
        "ownership summary is shown, but no Cloud admin page invokes reconciliation dry-run/apply, review queue or the feature switch",
    ));
    checks.push(wiring(
        "#4226",
        "ui.products_cloud_offers",
        "Products Sell in Cloud UI",
        snap.contains("botui/ui/suite/products/products.html", "products-cloud.js")
            && snap.contains(
                "botui/ui/suite/products/products-cloud.js",
                "/api/products/cloud-offers",
            )
            && snap.contains(
                "botui/ui/suite/products/products-cloud.js",
                "/api/products/cloud-offers/publish",
            ),
        "Products Suite loads the Sell in Cloud editor against the offer API",
        "Products Suite does not load the /api/products/cloud-offers editor with preview/publish controls",
    ));
    checks.push(wiring(
        "#4226",
        "store.cloud_offers_durable",
        "Products offer persistence",
        snap.has_all(
            "botserver/crates/botproducts/src/cloud_offers_db.rs",
            &[
                "products_cloud_catalogs",
                "INSERT INTO products_cloud_catalogs",
                "UPDATE products_cloud_catalogs",
            ],
        ) && snap.contains(
            "botserver/migrations/7.1.0-products-cloud-catalogs/up.sql",
            "products_cloud_catalogs",
        ),
        "Products Cloud offers persist per-seller catalogs with compare-and-swap in products_cloud_catalogs",
        "Products Cloud offers are not durably stored in products_cloud_catalogs",
    ));
    checks.push(wiring(
        "#4226",
        "offers.canonical_storefront_source",
        "storefront resolves the canonical published Products offer source",
        snap.contains(
            "botserver/crates/botcloud/src/storefront_context.rs",
            "CloudOfferStore",
        ) && !snap.contains(
            "botserver/crates/botcloud/src/storefront_context.rs",
            "FROM saas_provider_offers",
        ),
        "storefront catalog resolves published Products offers directly",
        "storefront catalog still reads saas_provider_offers instead of published Products revisions; /api/cloud/offers and storefront can disagree",
    ));
    checks.push(wiring(
        "#4227",
        "routes.storefront_context",
        "storefront context handlers mounted",
        snap.has_all(
            api_mod,
            &[
                "/api/cloud/storefront/providers",
                "/api/cloud/storefront/offers",
                "/api/cloud/storefront/context",
                "/api/cloud/storefront/handoff",
            ],
        ),
        "storefront APIs are mounted in the cloud router",
        "storefront_context handlers are not all mounted in api::configure_cloud_api_routes",
    ));
    checks.push(wiring(
        "#4227",
        "ui.storefront_context",
        "storefront context controller and signup directory loaded",
        snap.contains("botui/ui/login/signup.html", "/cloud/js/storefront-context.js")
            && snap.contains("botui/ui/login/signup.html", "/js/signup-storefront.js")
            && snap.contains("botui/ui/cloud/dashboard.html", "/cloud/js/storefront-context.js"),
        "signup loads the seller/offer directory and Cloud pages load storefront-context.js",
        "storefront-context.js or signup-storefront.js is not loaded by the intended pages",
    ));
    checks.push(wiring(
        "#4228",
        "shell.cloud_shell_files",
        "Cloud shell source",
        snap.has_file("botui/ui/cloud/css/cloud-shell.css")
            && snap.contains("botui/ui/cloud/js/cloud-shell.js", "#4228")
            && snap.any_contains(
                "botui/ui/cloud/",
                "cloud-shell.js",
                Some("cloud-shell.js"),
            ),
        "Cloud shell JS/CSS exist and Cloud pages load the shell",
        "Cloud shell JS/CSS are missing, incomplete or not loaded by Cloud pages",
    ));
    checks.push(wiring(
        "#4229",
        "ui.signup_review",
        "signup review module loaded",
        snap.contains("botui/ui/login/signup.html", "/js/signup-review.js"),
        "signup.html loads signup-review.js",
        "signup-review.js is not referenced by signup.html",
    ));
    checks.push(wiring(
        "#4230",
        "ui.signup_resume",
        "signup resume module loaded",
        snap.has_all(
            "botui/ui/login/signup.html",
            &["/js/signup-resume.js", "/js/signup-progress.js"],
        ),
        "signup.html loads signup-resume.js and signup-progress.js",
        "signup-resume.js or signup-progress.js is not referenced by signup.html",
    ));
    checks.push(wiring(
        "#4231",
        "api.list_bots_enrichment",
        "list_bots deterministic identity",
        snap.contains("botserver/crates/botcloud/src/api/catalog.rs", "enrich_list_payload")
            || snap.contains("botserver/crates/botcloud/src/api/catalog.rs", "LIST_BOTS_ORDER_SQL"),
        "list_bots applies deterministic first/newest enrichment",
        "list_bots selects created_at/default flags but still orders by b.name and never calls enrich_list_payload/LIST_BOTS_ORDER_SQL",
    ));
    checks.push(wiring(
        "#4232",
        "ui.bot_create_wired",
        "Create bot sheet wired",
        snap.has_all(
            "botui/ui/cloud/dashboard.html",
            &["cloud-bot-create.js", "cloud-bot-create-dashboard.js"],
        ) && snap.contains("botui/ui/cloud/js/cloud-bot-create.js", "/cloud/partials/bots/new"),
        "Dashboard loads the create-bot sheet and controller against /cloud/partials/bots/new",
        "Cloud UI never references /cloud/partials/bots/new or the create-bot controllers",
    ));
    checks.push(wiring(
        "#4233",
        "store.quote_snapshot_durable",
        "quote snapshot persistence",
        snap.has_all(
            "botserver/crates/botcloud/src/api/quote_api.rs",
            &["persist_quote_snapshot", "load_quote_snapshot"],
        ) && snap.has_all(
            "botserver/crates/botbilling/src/plans/upgrade_store.rs",
            &["billing_subscription_quotes", "INSERT INTO billing_subscription_quotes"],
        ) && snap.contains(
            "botserver/migrations/7.2.6-billing-standard-upgrade/up.sql",
            "billing_subscription_quotes",
        ),
        "quote snapshots persist in billing_subscription_quotes and reload after restart",
        "quote snapshots are not persisted and reloaded through billing_subscription_quotes",
    ));
    checks.push(wiring(
        "#4233",
        "store.quote_durable",
        "quote order and idempotency persistence",
        snap.contains("botserver/crates/botcloud/src/quote_service.rs", "INSERT INTO")
            || snap.contains("botserver/crates/botcloud/src/quote_service.rs", "sql_query"),
        "QuoteService persists orders, idempotency keys and payment-session bindings",
        "QuoteService still keeps orders, idempotency keys and payment-session bindings in process memory even though quote snapshots are durable",
    ));
    checks.push(wiring(
        "#4236",
        "ui.private_cloud_wired",
        "Private Cloud delivery wired",
        snap.contains("botui/ui/cloud/private-cloud.html", "/cloud/js/private-cloud-delivery.js")
            && snap.contains("botui/ui/cloud/private-cloud.html", "/cloud/js/cloud-private-cloud.js")
            && snap.contains("botui/ui/cloud/partials/sidebar.html", "/private-cloud")
            && snap.contains(
                "botui/ui/cloud/js/private-cloud-delivery.js",
                "/private-cloud/quote-requests",
            ),
        "Cloud UI exposes Private Cloud offers, quote requests and deployments",
        "private-cloud-delivery.js or Private Cloud quote/deployment routes are not wired into Cloud pages",
    ));
    checks.push(wiring(
        "#4237",
        "ui.workspace_migration_wired",
        "workspace migration UI wired",
        snap.contains("botui/ui/cloud/migrations.html", "/cloud/js/cloud-migrations.js")
            && snap.contains("botui/ui/cloud/partials/sidebar.html", "/migrations")
            && snap.has_all(
                "botui/ui/cloud/js/cloud-migrations.js",
                &["/workspaces/", "/migrations", "/action", "/audit"],
            ),
        "Cloud UI loads the workspace migration page and invokes plan/action/audit routes",
        "no Cloud UI invokes workspace migration plan/review/action routes",
    ));
    checks.push(wiring(
        "#4238",
        "outbox.producers",
        "commercial outbox producers wired",
        [
            (
                "botserver/crates/botcloud/src/resume/provision.rs",
                "record_verified_signup",
            ),
            (
                "botserver/crates/botcloud/src/api/checkout.rs",
                "record_checkout",
            ),
            (
                "botserver/crates/botcloud/src/api/quote_api.rs",
                "record_quote",
            ),
            (
                "botserver/crates/botcloud/src/api/quote_checkout.rs",
                "record_quote",
            ),
            (
                "botserver/crates/botcloud/src/webhook/process_invoice_paid.rs",
                "record_invoice_event",
            ),
            (
                "botserver/crates/botcloud/src/webhook/process_refund.rs",
                "record_invoice_event",
            ),
            (
                "botserver/crates/botcloud/src/private_cloud_deployment_store.rs",
                "record_provisioning_event",
            ),
        ]
        .iter()
        .all(|pair| snap.contains(pair.0, pair.1))
            && snap.has_all(
                "botserver/crates/botcloud/src/integration/commercial_events.rs",
                &[
                    "enqueue_event_inner",
                    "drain_on_connection",
                    "INSERT INTO provider_commercial_events",
                ],
            ),
        "signup verification, checkout, quote/confirm, invoice/refund webhooks and Private Cloud provisioning enqueue and drain provider outbox events",
        "commercial flow paths do not enqueue and drain provider outbox events",
    ));
    checks.push(wiring(
        "#4238",
        "ui.xrm_provider_timeline",
        "XRM customer timeline wired",
        snap.contains("botui/ui/suite/xrm/xrm.html", "xrm-provider-timeline.js")
            && snap.contains("botui/ui/suite/xrm/xrm-provider-timeline.js", "/api/xrm/provider-timeline")
            && snap.contains("botui/ui/suite/xrm/xrm-provider-panel.js", "/api/xrm/provider-timeline"),
        "XRM loads the selling-organization customer timeline and retry panel",
        "XRM/client provider timeline routes are not wired",
    ));
    checks.push(wiring(
        "#4239",
        "ui.provider_workspace_wired",
        "provider workspace UI wired",
        snap.contains("botui/ui/cloud/provider.html", "cloud-provider-workspace.js")
            && snap.contains("botui/ui/cloud/organizations.html", "cloud-provider-workspace.js")
            && snap.contains(
                "botui/ui/cloud/js/cloud-provider-workspace-data.js",
                "/api/cloud/provider/workspaces",
            )
            && snap.contains("botui/ui/suite/xrm/xrm.html", "xrm-provider-workspace.js"),
        "Cloud provider page, Organizations embed and XRM load the provider workspace controllers",
        "provider workspace controllers are not referenced by Cloud and XRM pages",
    ));
    checks.push(wiring(
        "#4240",
        "ui.ai_allowance",
        "AI allowance UI wired",
        snap.contains("botui/ui/cloud/llm.html", "/cloud/js/cloud-ai-usage.js")
            && snap.has_all(
                "botui/ui/cloud/llm.html",
                &["/api/cloud/ai/subscriptions"],
            ),
        "Cloud LLM page loads the AI subscription usage panel",
        "Cloud pages have no allowance, remaining-unit, overage or BYOK usage panel",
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
