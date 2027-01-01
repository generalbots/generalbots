//! AI OS routers (agent VM, conversation autotasks, automations, marketplace,
//! consent, memory, connectors, browser policy, channel bindings).

use axum::Router;
use botcore::shared::state::AppState;
use std::sync::Arc;

pub(super) async fn merge_office_ai_os(
    app_state: &Arc<AppState>,
    api_router: &mut Router<Arc<AppState>>,
) {
    std::hint::black_box(&app_state);
    // ===== AI OS routers (issues #1167-#1179) =====
    #[cfg(feature = "agent-vm")]
    {
        botagent::api::set_external_token_verifier(|token: &str| {
            crate::main_module::routes::anonymous_auth::resolve_token_user(token)
                .map(|(id, _roles)| crate::security::user_role::derive_stable_user_uuid(&id))
        });
        let agent_state = Arc::new(botagent::AgentService::new(app_state.conn.clone()));
        crate::core::bot::agent_vm_hook::init_with(agent_state.clone());
        crate::core::bot::engine_precheck::after_start(app_state.conn.clone());
        *api_router = api_router
            .clone()
            .merge(botagent::configure_routes().with_state(agent_state));
    }

    // #1613 — conversation-scoped autotasks are part of chat, not of the
    // automations dashboard: they must be present in the desktop edition too.
    // They run in the conversation's workspace, so they need the agent VM.
    #[cfg(all(feature = "chat", feature = "agent-vm"))]
    {
        crate::main_module::routes::conversation_autotasks::reconcile_on_boot(app_state);
        *api_router = api_router
            .clone()
            .merge(crate::main_module::routes::conversation_autotasks::router());
    }
    #[cfg(feature = "chat")]
    {
        *api_router = api_router
            .clone()
            .merge(crate::main_module::routes::computer_use_routes::router())
            // #3101 — the sandbox settings surface: what this node can run and
            // which backend a conversation picked.
            .merge(crate::main_module::routes::sandbox_routes::router());
    }

    #[cfg(feature = "automations")]
    {
        let automation_state = Arc::new(automation_service(app_state));
        botautomation::scheduler::spawn_scheduler(automation_state.clone());
        *api_router = api_router
            .clone()
            .merge(botautomation::configure_routes().with_state(automation_state));
    }

    #[cfg(feature = "marketplace")]
    {
        let marketplace_state = Arc::new(botmarketplace::MarketplaceService::new(
            app_state.conn.clone(),
        ));
        let seed_state = marketplace_state.clone();
        tokio::spawn(async move {
            match botmarketplace::seed_if_empty(&seed_state).await {
                Ok(count) if count > 0 => log::info!("marketplace seeded {count} starter skills"),
                Ok(_) => {}
                Err(e) => log::error!("marketplace seed failed: {e}"),
            }
        });
        *api_router = api_router
            .clone()
            .merge(botmarketplace::configure_routes().with_state(marketplace_state));
    }

    #[cfg(feature = "consent")]
    {
        crate::core::bot::consent_gate::init(app_state.conn.clone());
        // Mount the SAME service the gate writes pending requests into; a
        // fresh instance here made every resolve fail with 404 (#2194).
        let consent_state = match crate::core::bot::consent_gate::shared_service() {
            Some(service) => service,
            None => {
                log::error!(
                    "consent gate service unavailable after init; mounting a standalone instance"
                );
                let fallback = Arc::new(botconsent::ConsentService::new(app_state.conn.clone()));
                fallback.ensure_sweeper();
                fallback
            }
        };
        *api_router = api_router
            .clone()
            .merge(botconsent::configure_routes().with_state(consent_state));
    }

    #[cfg(feature = "memory-os")]
    {
        let memory_state = crate::core::bot::memory_hook::init_from_state(app_state);
        *api_router = api_router
            .clone()
            .merge(botmemory::configure_routes().with_state(memory_state));
    }

    #[cfg(feature = "connectors")]
    {
        *api_router = api_router.clone().merge(botconnectors::configure());
    }

    #[cfg(feature = "browser-policy")]
    {
        let browser_policy_state = Arc::new(botbrowserpolicy::BrowserPolicyService::new(
            app_state.conn.clone(),
        ));
        *api_router = api_router
            .clone()
            .merge(botbrowserpolicy::configure_routes().with_state(browser_policy_state));
    }

    #[cfg(feature = "channel-bindings")]
    {
        let bindings_state = Arc::new(botchannelbindings::ChannelBindingsService::new(
            app_state.conn.clone(),
        ));
        *api_router = api_router
            .clone()
            .merge(botchannelbindings::configure_routes().with_state(bindings_state));
    }
}

/// Builds the automations service with the platform's real capabilities:
/// the schedule's own bot LLM configuration, the owner's notification mailbox
/// and the platform notification e-mail sender (other channels stay explicit
/// unavailable errors until their transports are wired).
#[cfg(feature = "automations")]
fn automation_service(app_state: &Arc<AppState>) -> botautomation::AutomationService {
    let llm_state = app_state.clone();
    let owner_state = app_state.clone();
    botautomation::AutomationService::new(app_state.conn.clone())
        .with_llm(Arc::new(move |system: &str, user: &str, params: &str| {
            let bot_id = serde_json::from_str::<serde_json::Value>(params)
                .ok()
                .and_then(|value| {
                    value
                        .get("bot_id")
                        .and_then(|id| id.as_str())
                        .and_then(|id| uuid::Uuid::parse_str(id).ok())
                });
            let prompt = if system.trim().is_empty() {
                user.to_string()
            } else {
                format!("{system}\n\n{user}")
            };
            crate::basic::runtime_llm::generate_for_bot(&llm_state, bot_id, &prompt, "", "")
        }))
        .with_owner_email_resolver(Arc::new(move |owner_user_id| {
            resolve_owner_email(&owner_state, owner_user_id)
        }))
        .with_delivery(Arc::new(
            |channel: &str, to: &str, subject: &str, body: &str| {
                deliver_notification(channel, to, subject, body)
            },
        ))
}

#[cfg(feature = "automations")]
fn database_conn(
    state: &AppState,
) -> Option<diesel::r2d2::PooledConnection<diesel::r2d2::ConnectionManager<diesel::PgConnection>>> {
    match state.conn.get() {
        Ok(conn) => Some(conn),
        Err(error) => {
            log::warn!("automation owner e-mail: database pool unavailable: {error}");
            None
        }
    }
}

#[cfg(all(feature = "automations", any(feature = "mail", feature = "digest")))]
fn resolve_owner_email(state: &AppState, user_id: uuid::Uuid) -> Option<String> {
    let mut conn = database_conn(state)?;
    crate::main_module::routes::collab_routes::notification_email::notification_recipient(
        &mut conn,
        &user_id.to_string(),
    )
}

#[cfg(all(
    feature = "automations",
    not(any(feature = "mail", feature = "digest"))
))]
fn resolve_owner_email(state: &AppState, user_id: uuid::Uuid) -> Option<String> {
    use diesel::prelude::*;
    use diesel::sql_types::Text;
    #[derive(QueryableByName)]
    struct OwnerEmailRow {
        #[diesel(sql_type = Text)]
        email: String,
    }
    let mut conn = database_conn(state)?;
    let row = diesel::sql_query(
        "SELECT email FROM users WHERE id::text = $1 \
         AND (is_active IS NULL OR is_active) LIMIT 1",
    )
    .bind::<Text, _>(user_id.to_string())
    .get_result::<OwnerEmailRow>(&mut conn)
    .ok()?;
    let email = row.email.trim().to_string();
    (!email.is_empty() && email.contains('@')).then_some(email)
}

#[cfg(all(feature = "automations", any(feature = "mail", feature = "digest")))]
fn deliver_notification(
    channel: &str,
    to: &str,
    subject: &str,
    body: &str,
) -> Result<(), String> {
    if channel.eq_ignore_ascii_case("email") {
        let sender = crate::main_module::routes::collab_routes::notification_email::NotificationSender::configured()
            .ok_or_else(|| "notification e-mail sender is not configured".to_string())?;
        return sender.send(to, subject, body);
    }
    Err(format!("delivery transport unavailable for channel '{channel}'"))
}

#[cfg(all(
    feature = "automations",
    not(any(feature = "mail", feature = "digest"))
))]
fn deliver_notification(
    channel: &str,
    _to: &str,
    _subject: &str,
    _body: &str,
) -> Result<(), String> {
    Err(format!("delivery transport unavailable for channel '{channel}'"))
}
