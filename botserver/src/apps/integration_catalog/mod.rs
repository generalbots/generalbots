mod access_keys;
mod app_scope;
mod actions;
mod auth;
mod auth_channels;
mod auth_mailjet;
mod auth_mastodon;
mod auth_reddit;
mod auth_steps;
mod auth_threads;
mod connectors_routes;
mod credentials;
mod etl_routes;
mod fixture;
#[cfg(feature = "sampledata")]
pub(crate) use fixture::seed_demo_integrations;
mod providers;
mod provider_store;
mod routes;
mod types;
mod webhooks;

pub use types::{CatalogResponse, LlmAction, LlmProviderSummary, ProviderItem};

use axum::Router;

use types::{
    ActionTemplate, BankingProfile, CatalogTotals, Category, CategorySummary, ProviderAction,
    ProviderSeed, ProviderSource, Status,
};

pub fn register<S: Clone + Send + Sync + 'static>(router: Router<S>) -> Router<S> {
    routes::register(router)
}

/// Truthful implementation flag (#950): an action is implemented only when
/// the provider seed is LLM-available AND a live adapter in the
/// botintegrations registry advertises the exact action key. The catalog can
/// therefore never advertise an action that would fail with
/// `action_not_available`.
fn action_is_implemented(seed: &ProviderSeed, action: &ActionTemplate) -> bool {
    // The registry lookup is the source of truth: it is empty when the
    // integrations feature is not compiled, and non-empty for every provider
    // that has a live adapter — generic providers included (OneDrive, Gmail,
    // Outlook, …). The old `llm_available` flag was only set for the four
    // hand-written adapters, so implemented generic providers were reported as
    // unimplemented.
    let names = registry_action_names(seed.id);
    // The catalog's templates use the short key (`messages.list`); generic
    // adapters advertise the provider-prefixed key (`gmail.messages.list`).
    // Accept both so a provider whose adapter exists is not reported as
    // unimplemented just because of the naming difference.
    let suffix = format!(".{}", action.key);
    names
        .iter()
        .any(|key| *key == action.key || key.ends_with(suffix.as_str()))
}

/// Action keys backed by a live adapter, keyed by provider id.
#[cfg(feature = "integrations")]
fn registry_action_names(provider_id: &str) -> Vec<&'static str> {
    botintegrations::providers::implemented_action_names(provider_id).to_vec()
}

/// Without the `integrations` feature no adapter is compiled in, so no
/// catalog action may advertise itself as implemented.
#[cfg(not(feature = "integrations"))]
fn registry_action_names(provider_id: &str) -> Vec<&'static str> {
    log::debug!("adapter registry unavailable in this build for {provider_id}");
    Vec::new()
}

/// #2048 — the provider badge is derived, never stored.
///
/// The catalog used to carry a hardcoded `status` per seed, which drifted in
/// both directions: providers with a live adapter rendered "unsupported" and
/// providers with no adapter rendered "built". The registry is the source of
/// truth, so:
///
/// * `planned` is an explicit product decision and is kept as declared;
/// * `built` means the registry has the provider **and** every advertised
///   action is implemented;
/// * `partial` means an adapter exists but fewer actions are implemented, or
///   the surface is a module / LLM-only integration;
/// * `unsupported` means none of the above.
fn derived_status(seed: &ProviderSeed, implemented: usize, adapter_present: bool) -> Status {
    if seed.planned {
        return Status::Planned;
    }
    let adapted = adapter_present || seed.llm_available || seed.module.is_some();
    if adapter_present && !seed.actions.is_empty() && implemented == seed.actions.len() {
        Status::Built
    } else if adapted {
        Status::Partial
    } else {
        Status::Unsupported
    }
}

/// The badge for a seed, computed from the registry alone. Every consumer
/// (payload, `status` filter, LLM summaries) goes through this so no path can
/// report a different badge than the provider payload (#2048, #2051).
fn derived_status_of(seed: &ProviderSeed) -> Status {
    let adapter_present = !registry_action_names(seed.id).is_empty();
    let implemented = seed
        .actions
        .iter()
        .filter(|action| action_is_implemented(seed, action))
        .count();
    derived_status(seed, implemented, adapter_present)
}

const WISE_ACCOUNT_TYPES: &[&str] = &["balance"];
const BUSINESS_BANK_ACCOUNT_TYPES: &[&str] = &["business_checking", "business_savings"];

/// #4385 — expose the same banking policy vocabulary the consent and feed
/// layers enforce, without copying provider metadata into the frontend.
fn banking_profile(provider_id: &str) -> Option<BankingProfile> {
    let info = botintegrations::banking_core::provider_info(provider_id)?;
    let account_types = if info.slug == "wise" {
        WISE_ACCOUNT_TYPES
    } else {
        BUSINESS_BANK_ACCOUNT_TYPES
    };
    Some(BankingProfile {
        read_only: true,
        environments: info.environments,
        regions: info.regions,
        currencies: info.currencies,
        account_types,
        read_actions: info.read_actions,
    })
}

fn expand(seed: &ProviderSeed) -> ProviderItem {
    let actions: Vec<ProviderAction> = seed
        .actions
        .iter()
        .map(|action| ProviderAction {
            name: format!("{}.{}", seed.id, action.key),
            verb: action.verb,
            label: action.label,
            summary: action.summary,
            params: action.params,
            risk: action.risk,
            requires_approval: action.requires_approval,
            surfaces: action.surfaces,
            implemented: action_is_implemented(seed, action),
        })
        .collect();
    let adapter_actions = registry_action_names(seed.id);
    let adapter_present = !adapter_actions.is_empty();
    let implemented = actions.iter().filter(|action| action.implemented).count();
    ProviderItem {
        id: seed.id,
        name: seed.name,
        category: seed.category,
        strategy: seed.strategy,
        status: derived_status(seed, implemented, adapter_present),
        priority: seed.priority,
        source: ProviderSource::SeededHardcoded,
        banking: banking_profile(seed.id),
        module: seed.module,
        official_docs: seed.official_docs,
        credentials_url: credentials::credential_page(seed.id),
        auth: *seed.auth,
        action_count: actions.len(),
        actions,
        llm_available: seed.llm_available || adapter_present,
        adapter_present,
        adapter_action_count: adapter_actions.len(),
    }
}

fn category_matches(seed: &ProviderSeed, filter: &str) -> bool {
    seed.category.as_str().eq_ignore_ascii_case(filter)
        || seed.category.label().eq_ignore_ascii_case(filter)
}

fn query_matches(seed: &ProviderSeed, query: &str) -> bool {
    let normalized = query.trim().to_lowercase();
    if normalized.is_empty() {
        return true;
    }
    let provider_haystack = format!(
        "{} {} {} {}",
        seed.id,
        seed.name.to_lowercase(),
        seed.category.as_str(),
        seed.category.label().to_lowercase()
    );
    provider_haystack.contains(&normalized)
        || seed.actions.iter().any(|action| {
            let action_haystack = format!(
                "{}.{} {} {} {}",
                seed.id,
                action.key,
                action.verb,
                action.label.to_lowercase(),
                action.summary.to_lowercase()
            );
            action_haystack.contains(&normalized)
        })
}

/// #2048 — the stored status literal is gone, so this filter must ask the
/// derived badge: filtering on a stale literal used to list an adapter-backed
/// provider under "unsupported" and an empty one under "built".
fn matching_seeds(
    query: Option<&str>,
    category: Option<&str>,
    status: Option<&str>,
) -> Vec<&'static ProviderSeed> {
    providers::all()
        .into_iter()
        .filter(|seed| query.is_none_or(|value| query_matches(seed, value)))
        .filter(|seed| category.is_none_or(|value| category_matches(seed, value)))
        .filter(|seed| {
            status.is_none_or(|value| derived_status_of(seed).as_str().eq_ignore_ascii_case(value))
        })
        .collect()
}

/// Unique providers in the visible catalog, in declaration order. Operator
/// overrides add rows with a stable id; every count and category strip iterates
/// this list so one provider can never be counted or rendered twice.
fn unique_seeds(seeds: Vec<&'static ProviderSeed>) -> Vec<&'static ProviderSeed> {
    let mut seen = std::collections::HashSet::new();
    seeds
        .into_iter()
        .filter(|seed| seen.insert(seed.id.to_ascii_lowercase()))
        .collect()
}

pub fn search(
    query: Option<&str>,
    category: Option<&str>,
    status: Option<&str>,
) -> CatalogResponse {
    let visible = unique_seeds(providers::all());
    let providers: Vec<ProviderItem> = unique_seeds(matching_seeds(query, category, status))
        .into_iter()
        .map(expand)
        .collect();
    let provider_count = providers.len();
    let action_count = providers.iter().map(|provider| provider.action_count).sum();
    let implemented_actions = providers
        .iter()
        .flat_map(|provider| provider.actions.iter())
        .filter(|action| action.implemented)
        .count();
    let categories = Category::ALL
        .into_iter()
        .filter_map(|catalog_category| {
            let count = visible
                .iter()
                .filter(|seed| seed.category == catalog_category)
                .count();
            (count > 0).then_some(CategorySummary {
                id: catalog_category.as_str(),
                label: catalog_category.label(),
                count,
            })
        })
        .collect();
    CatalogResponse {
        categories,
        totals: CatalogTotals {
            providers: provider_count,
            actions: action_count,
            implemented_actions,
        },
        provider_count,
        action_count,
        providers,
    }
}

/// Canonical, stable provider-id vocabulary used by the `provider_not_found`
/// diagnostic (#2346). Sorted and de-duplicated so a 404 body is reproducible
/// and a client can branch on the exact same list the catalog serves.
pub fn provider_ids() -> Vec<&'static str> {
    let mut ids: Vec<&'static str> = providers::all().into_iter().map(|seed| seed.id).collect();
    ids.sort_unstable();
    ids.dedup();
    ids
}

pub fn provider_by_id(id: &str) -> Option<ProviderItem> {
    providers::all()
        .into_iter()
        .find(|seed| seed.id.eq_ignore_ascii_case(id.trim()))
        .map(expand)
}

pub fn llm_search(
    query: Option<&str>,
    category: Option<&str>,
    status: Option<&str>,
) -> Vec<LlmProviderSummary> {
    matching_seeds(query, category, status)
        .into_iter()
        .map(|seed| LlmProviderSummary {
            id: seed.id,
            name: seed.name,
            category: seed.category,
            status: derived_status_of(seed),
            action_count: seed.actions.len(),
            llm_available: seed.llm_available || !registry_action_names(seed.id).is_empty(),
        })
        .collect()
}

pub fn llm_actions(provider_id: &str) -> Option<Vec<LlmAction>> {
    providers::all()
        .into_iter()
        .find(|seed| seed.id.eq_ignore_ascii_case(provider_id.trim()))
        .map(|seed| {
            seed.actions
                .iter()
                .map(|action| LlmAction {
                    name: format!("{}.{}", seed.id, action.key),
                    summary: action.summary,
                    params: action.params,
                    risk: action.risk,
                    requires_approval: action.requires_approval,
                    implemented: action_is_implemented(seed, action),
                })
                .collect()
        })
}

#[cfg(test)]
mod connect_form_fixture;
#[cfg(test)]
mod status_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_brevo;
