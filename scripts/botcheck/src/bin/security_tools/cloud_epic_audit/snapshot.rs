//! Snapshot reader for the offline #4223 epic audit.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

pub(super) const AUDIT_DOC: &str = "security/assurance/cloud-suite-epic-4223.md";

pub(super) const CONTRACT_FILES: &[&str] = &[
    "botserver/migrations/6.9.100-saas-providers-and-accounts/up.sql",
    "botschema/src/commercial.rs",
    "botserver/crates/botcloud/src/saas_provider_policy.rs",
    "botserver/crates/botcloud/src/saas_provider_policy_tests.rs",
    "botserver/crates/botcloud/src/api/saas_providers.rs",
    "botserver/crates/botcloud/src/api/mod.rs",
    "botserver/crates/botcloud/src/api/catalog.rs",
    "botserver/crates/botcloud/src/api/checkout.rs",
    "botserver/crates/botcloud/src/api/signup.rs",
    "botserver/crates/botcloud/src/api/quote_api.rs",
    "botserver/crates/botcloud/src/api/quote_checkout.rs",
    "botserver/crates/botcloud/src/api/llm_api.rs",
    "botserver/crates/botcloud/src/commercial_scope.rs",
    "botserver/crates/botbilling/src/commercial_resolver.rs",
    "botserver/crates/botbilling/src/commercial_types.rs",
    "botserver/crates/botbilling/src/commercial_policy.rs",
    "botserver/crates/botcloud/src/saas_reconciliation.rs",
    "botserver/crates/botxrm/src/commercial_isolation.rs",
    "botserver/crates/botproducts/src/list_price_lists.rs",
    "botserver/crates/botproducts/src/cloud_offers.rs",
    "botserver/crates/botproducts/src/cloud_offers_api.rs",
    "botserver/crates/botproducts/src/cloud_offers_db.rs",
    "botserver/migrations/7.1.0-products-cloud-catalogs/up.sql",
    "botserver/crates/botcloud/src/offer_projection.rs",
    "botserver/crates/botcloud/src/storefront_context.rs",
    "botserver/crates/botcloud/src/quote_service.rs",
    "botserver/crates/botcloud/src/quote_request.rs",
    "botserver/crates/botcloud/src/private_cloud_deployment.rs",
    "botserver/crates/botcloud/src/settlement.rs",
    "botserver/crates/botcloud/src/api/checkout_order_binding.rs",
    "botserver/crates/botcloud/src/webhook/reconciliation.rs",
    "botserver/crates/botcloud/src/webhook/process_invoice_paid.rs",
    "botserver/crates/botcloud/src/webhook/configure_webhook_routes.rs",
    "botserver/crates/botcloud/src/webhook/process_refund.rs",
    "botserver/crates/botbilling/src/plans/upgrade.rs",
    "botserver/crates/botbilling/src/plans/upgrade_store.rs",
    "botserver/migrations/7.2.6-billing-standard-upgrade/up.sql",
    "botserver/crates/botcloud/src/workspace_migration/mod.rs",
    "botserver/crates/botcloud/src/integration/commercial_events.rs",
    "botserver/crates/botcloud/src/integration/commercial_projection.rs",
    "botserver/crates/botcloud/src/provider_workspace/routes.rs",
    "botserver/crates/botcloud/src/ai_subscription/api.rs",
    "botserver/crates/botcloud/src/ai_subscription/hosted_inference.rs",
    "botserver/src/core/bot/pipeline/llm_budget.rs",
    "botserver/src/core/bot/pipeline/llm_subscription_budget.rs",
    "botserver/crates/botbilling/src/meters/persistent.rs",
    "botserver/crates/botcloud/src/resume/mod.rs",
    "botserver/crates/botcloud/src/resume/provision.rs",
    "botserver/crates/botcloud/src/private_cloud_deployment_store.rs",
    "botserver/crates/botcloud/src/home_first_bot.rs",
    "botserver/crates/botcloud/src/bot_create/mod.rs",
    "botui/ui/cloud/js/cloud-shell.js",
    "botui/ui/cloud/css/cloud-shell.css",
    "issues/app-contracts/apps.toml",
    AUDIT_DOC,
];

const UI_TREES: &[&str] = &[
    "botui/ui/cloud",
    "botui/ui/login",
    "botui/ui/suite/products",
    "botui/ui/suite/xrm",
];

const SKIP_DIRS: &[&str] = &["tests", "target", "node_modules", ".git"];

pub(super) struct Snapshot {
    pub(super) files: BTreeMap<String, String>,
}

fn load_tree(root: &Path, rel: &str, snap: &mut Snapshot) {
    let dir = root.join(rel);
    if !dir.is_dir() {
        return;
    }
    let mut stack = vec![dir];
    while let Some(current) = stack.pop() {
        let entries = match fs::read_dir(&current) {
            Ok(entries) => entries,
            Err(_) => continue,
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            let file_type = match entry.file_type() {
                Ok(value) => value,
                Err(_) => continue,
            };
            if file_type.is_dir() {
                if !SKIP_DIRS.iter().any(|skip| *skip == name) {
                    stack.push(path);
                }
                continue;
            }
            let extension = path
                .extension()
                .and_then(|value| value.to_str())
                .unwrap_or("");
            if !matches!(extension, "html" | "js" | "css" | "json" | "rs" | "txt") {
                continue;
            }
            let relative = match path.strip_prefix(root) {
                Ok(value) => value.to_string_lossy().replace('\\', "/"),
                Err(_) => continue,
            };
            if let Ok(text) = fs::read_to_string(&path) {
                snap.files.insert(relative, text);
            }
        }
    }
}

impl Snapshot {
    pub(super) fn from_root(root: &Path) -> Self {
        let mut snap = Self {
            files: BTreeMap::new(),
        };
        for rel in CONTRACT_FILES {
            let path = root.join(rel);
            if let Ok(text) = fs::read_to_string(&path) {
                snap.files.insert((*rel).to_string(), text);
            }
        }
        for tree in UI_TREES {
            load_tree(root, tree, &mut snap);
        }
        snap
    }

    pub(super) fn get(&self, path: &str) -> Option<&str> {
        self.files.get(path).map(String::as_str)
    }

    pub(super) fn has_file(&self, path: &str) -> bool {
        self.get(path)
            .map(|text| !text.trim().is_empty())
            .unwrap_or(false)
    }

    pub(super) fn contains(&self, path: &str, needle: &str) -> bool {
        self.get(path)
            .map(|text| text.contains(needle))
            .unwrap_or(false)
    }

    pub(super) fn has_all(&self, path: &str, needles: &[&str]) -> bool {
        match self.get(path) {
            Some(text) => needles.iter().all(|needle| text.contains(needle)),
            None => false,
        }
    }

    pub(super) fn any_contains(
        &self,
        prefix: &str,
        needle: &str,
        exclude_suffix: Option<&str>,
    ) -> bool {
        self.files.iter().any(|(path, text)| {
            if !path.starts_with(prefix) {
                return false;
            }
            if let Some(suffix) = exclude_suffix {
                if path.ends_with(suffix) {
                    return false;
                }
            }
            text.contains(needle)
        })
    }
}
