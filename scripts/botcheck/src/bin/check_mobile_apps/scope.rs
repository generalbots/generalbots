use super::support::{read, registry_apps};
use std::collections::BTreeSet;
use std::path::Path;

const REGISTRY_FILES: [&str; 2] = [
    "botserver/src/apps/registry/entries.rs",
    "botserver/src/apps/registry/entries_extra.rs",
];
pub(crate) const EXPECTED_NON_OFFICE: [&str; 42] = [
    "events", "chat", "vibe", "research", "automations", "memory", "video", "jukebox",
    "vision", "learn", "people", "campaigns", "lists", "vault", "tickets", "handoff",
    "kyc", "fraud", "tax", "social", "attendant", "editor", "database", "browser",
    "integrations", "plugins", "terminal", "workspace", "project", "analytics",
    "monitoring", "about", "settings", "drive", "desktop", "player", "store",
    "calculator", "photos", "weather", "recycle", "migration",
];
const PRIOR_REVIEWS: [&str; 7] = [
    "pos", "retail", "billing", "products", "xrm", "hr", "banking",
];
const LOCALES: [&str; 10] = [
    "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
];

pub(crate) fn check_registry(root: &Path, problems: &mut Vec<String>) {
    let apps = registry_apps(root, &REGISTRY_FILES, problems);
    let expected: BTreeSet<String> = EXPECTED_NON_OFFICE.iter().map(|id| id.to_string()).collect();
    let prior: BTreeSet<String> = PRIOR_REVIEWS.iter().map(|id| id.to_string()).collect();
    let mut in_scope = BTreeSet::new();
    for (id, (category, url)) in &apps {
        if category == "office" || prior.contains(id) {
            continue;
        }
        in_scope.insert(id.clone());
        let rel = url
            .trim_start_matches("/suite/")
            .split('?')
            .next()
            .unwrap_or("");
        if rel.is_empty() || !root.join("botui/ui/suite").join(rel).is_file() {
            problems.push(format!("app {id}: route file missing for {url:?}"));
        }
    }
    if in_scope.len() != EXPECTED_NON_OFFICE.len() {
        problems.push(format!(
            "non-Office scope has {} apps, expected {}",
            in_scope.len(),
            EXPECTED_NON_OFFICE.len()
        ));
    }
    for missing in expected.difference(&in_scope) {
        problems.push(format!("non-Office app missing from registry: {missing}"));
    }
    for extra in in_scope.difference(&expected) {
        problems.push(format!("unexpected non-Office app in registry: {extra}"));
    }
    let manifest = read(root, "issues/app-contracts/app-smoke.toml", problems);
    for id in EXPECTED_NON_OFFICE {
        let section = format!("[mobile.{id}]");
        if !manifest.contains(section.as_str()) {
            problems.push(format!("issues/app-contracts/app-smoke.toml: missing [mobile.{id}]"));
        }
    }
}

pub(crate) fn check_locales(root: &Path, problems: &mut Vec<String>) {
    for locale in LOCALES {
        for (file, key) in [
            ("desktop.ftl", "sidebar-toggle ="),
            ("common.ftl", "action-close ="),
            ("ui-admin.ftl", "workspace-title ="),
        ] {
            let rel = format!("botlib/locales/{locale}/{file}");
            let text = read(root, &rel, problems);
            if !text.contains(key) {
                problems.push(format!("{rel}: missing {key:?} used by the Workspace drawer"));
            }
        }
    }
}
