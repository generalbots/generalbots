//! Which model a subscription agent answers with, and which of its models
//! the person switched on for the chat menu.
//!
//! The enabled list is stored per user and provider in
//! `user_llm_accounts.metadata.enabled_models`; with nothing stored only the
//! CLI default is enabled. The rules themselves live in
//! [`botsettings::model_config::agent_models`]; this module supplies the
//! Postgres store and the botagent model lists.

use botagent::cli_models::{self, Cli, CliModel, DEFAULT_ID};
use botsettings::model_config::agent_models as am;
use diesel::prelude::*;
use diesel::sql_types::{Nullable, Text, Uuid as DieselUuid};
use serde_json::{json, Value};
use uuid::Uuid;

use botcore::shared::utils::DbPool;

use super::{normalize_provider, provider_label, ANTIGRAVITY, CLAUDE_CODE, CODEX_CLI, FREE};

/// Default model id for the browser-relayed free AI router.
pub const FREE_DEFAULT_ID: &str = "auto";

/// The catalog the browser extension announced for this person's free
/// providers. Always includes `auto` so `default_model("free")` resolves.
pub fn router_catalog(pool: &DbPool, user_id: Uuid) -> Vec<CliModel> {
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = Nullable<Text>)]
        models: Option<String>,
    }
    let mut out: Vec<CliModel> = Vec::new();
    if let Ok(mut conn) = pool.get() {
        let loaded = diesel::sql_query(
            "SELECT (metadata->'router_models')::text AS models FROM user_llm_accounts \
             WHERE user_id = $1 AND provider = $2 LIMIT 1",
        )
        .bind::<DieselUuid, _>(user_id)
        .bind::<Text, _>(FREE)
        .load::<Row>(&mut conn)
        .unwrap_or_default();
        if let Some(raw) = loaded.into_iter().next().and_then(|row| row.models) {
            if let Ok(entries) = serde_json::from_str::<Vec<Value>>(&raw) {
                for entry in entries {
                    let Some(id) = entry.get("id").and_then(Value::as_str).map(str::trim) else {
                        continue;
                    };
                    if id.is_empty() || out.iter().any(|model| model.id == id) {
                        continue;
                    }
                    let label = entry
                        .get("label")
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|label| !label.is_empty())
                        .unwrap_or(id);
                    out.push(CliModel {
                        id: id.to_string(),
                        label: label.to_string(),
                    });
                }
            }
        }
    }
    if !out.iter().any(|model| model.id == FREE_DEFAULT_ID) {
        out.insert(
            0,
            CliModel {
                id: FREE_DEFAULT_ID.to_string(),
                label: "Auto".to_string(),
            },
        );
    }
    out
}

/// The CLI behind a subscription provider; `None` for a provider that does
/// not run a CLI in the VM.
pub fn cli_for(provider: &str) -> Option<Cli> {
    match normalize_provider(provider)? {
        CLAUDE_CODE => Some(Cli::ClaudeCode),
        CODEX_CLI => Some(Cli::Codex),
        ANTIGRAVITY => Some(Cli::Antigravity),
        _ => None,
    }
}

/// The agents whose model can be chosen, in menu order.
pub const CLI_PROVIDERS: [&str; 3] = [CLAUDE_CODE, CODEX_CLI, ANTIGRAVITY];

/// Splits a chat menu value `sub:<provider>` or `sub:<provider>/<model>`.
/// An empty model after the slash means the provider alone.
pub fn parse_choice(preference: &str) -> Option<(&str, Option<&str>)> {
    let rest = preference.trim().strip_prefix("sub:")?;
    let (provider, model) = match rest.split_once('/') {
        Some((provider, model)) => (provider.trim(), Some(model.trim()).filter(|m| !m.is_empty())),
        None => (rest.trim(), None),
    };
    (!provider.is_empty()).then_some((provider, model))
}

/// The provider's list in the contract's shape.
fn options(list: &[CliModel]) -> Vec<am::ModelOption> {
    list.iter()
        .map(|m| am::ModelOption::new(m.id.clone(), m.label.clone()))
        .collect()
}

/// The enabled ids: what was stored, else only the CLI default.
#[cfg(test)]
fn effective_enabled(stored: Option<Vec<String>>) -> Vec<String> {
    am::effective(stored, DEFAULT_ID)
}

/// Everything a GET paints for one agent: its label, the default id, the
/// on/total counters and one row per model — one round trip for Settings.
pub fn snapshot(provider: &str, list: &[CliModel], enabled: &[String]) -> am::Snapshot {
    let default_id = if normalize_provider(provider) == Some(FREE) {
        FREE_DEFAULT_ID
    } else {
        DEFAULT_ID
    };
    am::snapshot(
        provider,
        provider_label(provider),
        default_id,
        &options(list),
        enabled,
    )
}

/// The chat menu's models: the enabled ids with a label from `known`; an id
/// the list does not know (a live model while the VM sleeps) keeps its id.
fn menu_models(known: &[CliModel], enabled: &[String]) -> Vec<Value> {
    am::menu(&options(known), enabled)
        .into_iter()
        .map(|model| json!({ "id": model.id, "label": model.label }))
        .collect()
}

// ── store ────────────────────────────────────────────────────────────────

struct PoolStore<'a> {
    pool: &'a DbPool,
}

/// The stored enabled list, `None` when the person never saved one.
fn read_stored(
    pool: &DbPool,
    user_id: Uuid,
    provider: &str,
) -> Result<Option<Vec<String>>, String> {
    #[derive(QueryableByName)]
    struct Row {
        #[diesel(sql_type = Nullable<Text>)]
        enabled: Option<String>,
    }
    let mut conn = pool.get().map_err(|error| error.to_string())?;
    let row = diesel::sql_query(
        "SELECT (metadata->'enabled_models')::text AS enabled FROM user_llm_accounts \
         WHERE user_id = $1 AND provider = $2 LIMIT 1",
    )
    .bind::<DieselUuid, _>(user_id)
    .bind::<Text, _>(provider)
    .load::<Row>(&mut conn)
    .map_err(|error| error.to_string())?
    .into_iter()
    .next();
    let Some(raw) = row.and_then(|row| row.enabled) else {
        return Ok(None);
    };
    match serde_json::from_str::<Vec<String>>(&raw) {
        Ok(enabled) => Ok(Some(enabled)),
        Err(error) => {
            log::warn!("ai accounts: unreadable enabled_models for {provider}: {error}");
            Ok(None)
        }
    }
}

/// Stores the enabled list without touching the account's status.
fn write_stored(
    pool: &DbPool,
    user_id: Uuid,
    provider: &str,
    enabled: &[String],
) -> Result<(), String> {
    let value = serde_json::to_string(enabled).map_err(|error| error.to_string())?;
    let mut conn = pool.get().map_err(|error| error.to_string())?;
    diesel::sql_query(
        "INSERT INTO user_llm_accounts (user_id, provider, metadata, updated_at) \
         VALUES ($1, $2, jsonb_build_object('enabled_models', $3::jsonb), NOW()) \
         ON CONFLICT (user_id, provider) DO UPDATE SET \
           metadata = user_llm_accounts.metadata || jsonb_build_object('enabled_models', $3::jsonb), \
           updated_at = NOW()",
    )
    .bind::<DieselUuid, _>(user_id)
    .bind::<Text, _>(provider)
    .bind::<Text, _>(value)
    .execute(&mut conn)
    .map_err(|error| error.to_string())?;
    Ok(())
}

impl am::ToggleStore for PoolStore<'_> {
    fn load(&self, user_id: Uuid, provider: &str) -> Result<Option<Vec<String>>, String> {
        read_stored(self.pool, user_id, provider)
    }

    fn save(&self, user_id: Uuid, provider: &str, enabled: &[String]) -> Result<(), String> {
        write_stored(self.pool, user_id, provider, enabled)
    }
}

/// The stored enabled list, `None` when the person never saved one.
fn load_enabled(pool: &DbPool, user_id: Uuid, provider: &str) -> Option<Vec<String>> {
    read_stored(pool, user_id, provider).unwrap_or_else(|error| {
        log::warn!("ai accounts: cannot read model switches for {provider}: {error}");
        None
    })
}

/// The switches in effect for one person and agent.
pub fn enabled_for(pool: &DbPool, user_id: Uuid, provider: &str) -> Vec<String> {
    let default_id = if normalize_provider(provider) == Some(FREE) {
        FREE_DEFAULT_ID
    } else {
        DEFAULT_ID
    };
    am::effective(load_enabled(pool, user_id, provider), default_id)
}

/// A PUT: validate against the agent's list, store, and read back so the
/// response is what a reload shows. The owner is the authenticated person,
/// so one person can never write another person's switches.
pub fn save_toggles(
    pool: &DbPool,
    owner_id: Uuid,
    provider: &str,
    requested: &[String],
    list: &[CliModel],
) -> Result<Vec<String>, am::ToggleError> {
    let store = PoolStore { pool };
    am::write_toggles(
        &store,
        am::Owner::from_authenticated(owner_id),
        provider,
        requested,
        &options(list),
    )
}

// ── chat ─────────────────────────────────────────────────────────────────

/// The user's VM name, when one exists (never provisions one).
pub fn vm_name(user_id: Uuid) -> Option<String> {
    let service = crate::core::bot::agent_vm_hook::service()?;
    botagent::vm::get_user_vm(service, &user_id)
        .ok()
        .flatten()
        .map(|row| row.vm_name)
}

/// The provider's list, read live from the CLI when it can print one.
pub async fn resolve_list(user_id: Uuid, cli: Cli) -> Vec<CliModel> {
    let vm = vm_name(user_id);
    match crate::core::bot::agent_vm_hook::service() {
        Some(service) => cli_models::resolve(service, vm.as_deref(), cli).await,
        None => cli_models::curated(cli),
    }
}

/// The chat menu's `subscriptions`: the linked agents with their enabled
/// models. Never runs anything in the VM: labels come from the last live
/// list, else the curated one.
pub fn chat_subscriptions(pool: &DbPool, user_id: Uuid) -> Vec<Value> {
    if user_id.is_nil() {
        return Vec::new();
    }
    let vm = vm_name(user_id);
    let mut out: Vec<Value> = CLI_PROVIDERS
        .iter()
        .filter_map(|provider| {
            super::linked_account(pool, user_id, provider)?;
            let cli = cli_for(provider)?;
            let known = cli_models::known(vm.as_deref(), cli);
            let enabled = enabled_for(pool, user_id, provider);
            Some(json!({
                "provider": provider,
                "label": provider_label(provider),
                "linked": true,
                "models": menu_models(&known, &enabled),
            }))
        })
        .collect();
    if super::linked_account(pool, user_id, FREE).is_some() {
        let known = router_catalog(pool, user_id);
        let enabled = enabled_for(pool, user_id, FREE);
        out.push(json!({
            "provider": FREE,
            "label": provider_label(FREE),
            "linked": true,
            "models": menu_models(&known, &enabled),
        }));
    }
    out
}

/// The chat turn's model check against a list already in hand: a model the
/// person switched off is refused with its own reason, never replaced by
/// another provider.
fn choose_listed(
    provider: &str,
    model: &str,
    known: &[CliModel],
    enabled: &[String],
) -> Result<String, am::ChoiceError> {
    let label = normalize_provider(provider).map_or("AI", provider_label);
    am::choose(model, label, &options(known), enabled)
}

/// The model a `sub:<provider>/<model>` turn runs with, checked against the
/// provider's list and the person's switches.
pub async fn choose_model(
    pool: &DbPool,
    user_id: Uuid,
    provider: &str,
    model: &str,
) -> Result<String, am::ChoiceError> {
    if normalize_provider(provider) == Some(FREE) {
        let known = router_catalog(pool, user_id);
        let enabled = enabled_for(pool, user_id, FREE);
        return choose_listed(FREE, model, &known, &enabled);
    }
    let Some(cli) = cli_for(provider) else {
        let label = normalize_provider(provider).map_or("AI", provider_label);
        return Err(am::ChoiceError::NoChoice {
            model: model.to_string(),
            label: label.to_string(),
        });
    };
    let enabled = enabled_for(pool, user_id, provider);
    // A model the last list (or the curated one) already offers needs no
    // round trip to the VM (about 2 s through WSL once the list is stale):
    // the turn goes on and a stale list is read again beside it.
    let vm = vm_name(user_id);
    let known = cli_models::known(vm.as_deref(), cli);
    match choose_listed(provider, model, &known, &enabled) {
        Ok(chosen) => {
            refresh_if_stale(vm, cli);
            Ok(chosen)
        }
        // Switched off is final: reading the list again cannot switch a model
        // on, and the person must be told to do it in Settings.
        Err(error) if error.is_switched_off() => Err(error),
        Err(_) => {
            let list = resolve_list(user_id, cli).await;
            choose_listed(provider, model, &list, &enabled)
        }
    }
}

/// Reads the live list in the background when the cached one has expired.
fn refresh_if_stale(vm: Option<String>, cli: Cli) {
    let (Some(vm), Some(service)) = (vm, crate::core::bot::agent_vm_hook::service()) else {
        return;
    };
    if cli_models::cached(&vm, cli).is_some() {
        return;
    }
    tokio::spawn(async move {
        cli_models::live(service, &vm, cli).await;
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list() -> Vec<CliModel> {
        cli_models::curated(Cli::ClaudeCode)
    }

    fn all(list: &[CliModel]) -> Vec<String> {
        list.iter().map(|m| m.id.clone()).collect()
    }

    #[test]
    fn a_listed_and_enabled_model_is_chosen_without_reading_the_list_again() {
        let models = cli_models::curated(Cli::Codex);
        assert_eq!(
            choose_listed(CODEX_CLI, DEFAULT_ID, &models, &all(&models)),
            Ok(DEFAULT_ID.to_string())
        );
        assert_eq!(
            choose_listed(CLAUDE_CODE, "opus", &list(), &all(&list())),
            Ok("opus".to_string())
        );
        assert!(choose_listed(CODEX_CLI, "not-a-model", &models, &all(&models)).is_err());
    }

    #[test]
    fn a_switched_off_model_is_refused_with_its_own_reason() {
        let enabled = vec![DEFAULT_ID.to_string()];
        let error = choose_listed(CLAUDE_CODE, "opus", &list(), &enabled)
            .expect_err("opus is off");
        assert!(error.is_switched_off(), "{error}");
        assert_eq!(error.model(), "opus");
        assert_eq!(error.label(), "Claude Code");
    }

    #[test]
    fn a_menu_value_names_the_provider_and_maybe_a_model() {
        assert_eq!(parse_choice("sub:codex-cli"), Some(("codex-cli", None)));
        assert_eq!(parse_choice(" sub:claude-code/opus "), Some(("claude-code", Some("opus"))));
        assert_eq!(parse_choice("sub:codex-cli/gpt-6.2-sol"), Some(("codex-cli", Some("gpt-6.2-sol"))));
        assert_eq!(parse_choice("sub:antigravity/"), Some(("antigravity", None)));
        assert_eq!(
            parse_choice("sub:free/nvidia/z-ai/glm-5.3-flash"),
            Some(("free", Some("nvidia/z-ai/glm-5.3-flash")))
        );
        assert_eq!(parse_choice("sub:"), None);
        assert_eq!(parse_choice("acct:x/y"), None);
    }

    #[test]
    fn only_the_cli_default_is_enabled_until_the_person_saves() {
        assert_eq!(effective_enabled(None), vec![DEFAULT_ID.to_string()]);
        assert_eq!(effective_enabled(Some(Vec::new())), Vec::<String>::new());
        let view = snapshot(CLAUDE_CODE, &list(), &effective_enabled(None));
        assert_eq!(view.models[0].id, "default");
        assert!(view.models[0].enabled && view.models[0].default);
        assert!(view.models[1..].iter().all(|r| !r.enabled && !r.default));
    }

    #[test]
    fn the_snapshot_paints_the_whole_panel_in_one_body() {
        let enabled = vec![DEFAULT_ID.to_string(), "opus".to_string()];
        let view = snapshot(CLAUDE_CODE, &list(), &enabled);
        assert_eq!(view.provider, CLAUDE_CODE);
        assert_eq!(view.label, "Claude Code");
        assert_eq!(view.default_id, DEFAULT_ID);
        assert_eq!((view.enabled_count, view.total), (2, list().len()));
        assert_eq!(view.models[0].id, DEFAULT_ID);
        assert!(view.models[0].enabled && view.models[0].default);
    }

    #[test]
    fn the_menu_lists_enabled_models_and_keeps_unknown_ids() {
        let enabled = vec!["live-only".to_string(), "sonnet".to_string()];
        let menu = menu_models(&list(), &enabled);
        assert_eq!(menu[0], json!({ "id": "sonnet", "label": "Sonnet (latest)" }));
        assert_eq!(menu[1], json!({ "id": "live-only", "label": "live-only" }));
    }

    #[test]
    fn only_cli_agents_have_a_model_list() {
        assert_eq!(cli_for("claude"), Some(Cli::ClaudeCode));
        assert_eq!(cli_for("codex"), Some(Cli::Codex));
        assert_eq!(cli_for("antigravity"), Some(Cli::Antigravity));
        assert_eq!(cli_for("chatgpt-plan"), None);
    }
}
