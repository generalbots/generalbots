//! Durable projection of commercial outbox events into the provider's
//! operating branch (#4238).
//!
//! The worker only reads/writes seller-owned XRM rows in the configured
//! operating branch. It never reads buyer Drive content, conversations or
//! credentials, and projection failures never re-run a payment.

use super::commercial_events::CommercialEventKind;
use super::commercial_rules::{
    contact_identity_key, customer_relationship_key, plan_projection, ProjectionAction,
    ProjectionContext, ProjectionEvent, ProjectionSettings,
};
use super::*;
use diesel::sql_types::{Bool, Double, Int4, Jsonb};
use diesel::{Connection, OptionalExtension};
use serde::Serialize;
use serde_json::json;

#[derive(Debug, Clone, Serialize, Default, PartialEq, Eq)]
pub struct DrainSummary {
    pub processed: i64,
    pub review: i64,
    pub failed: i64,
}

#[derive(QueryableByName, Debug)]
struct EventRow {
    #[diesel(sql_type = DieselUuid)]
    id: Uuid,
    #[diesel(sql_type = DieselUuid)]
    provider_org_id: Uuid,
    #[diesel(sql_type = Nullable<DieselUuid>)]
    provider_branch_id: Option<Uuid>,
    #[diesel(sql_type = DieselUuid)]
    customer_org_id: Uuid,
    #[diesel(sql_type = Nullable<DieselUuid>)]
    customer_branch_id: Option<Uuid>,
    #[diesel(sql_type = Text)]
    source_event_id: String,
    #[diesel(sql_type = Text)]
    event_kind: String,
    #[diesel(sql_type = Nullable<Text>)]
    purchase_intent_key: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    stable_identity: Option<String>,
    #[diesel(sql_type = Text)]
    customer_name: String,
    #[diesel(sql_type = Text)]
    customer_email: String,
    #[diesel(sql_type = Nullable<DieselUuid>)]
    quote_id: Option<Uuid>,
    #[diesel(sql_type = Nullable<DieselUuid>)]
    invoice_id: Option<Uuid>,
    #[diesel(sql_type = Nullable<DieselUuid>)]
    order_id: Option<Uuid>,
    #[diesel(sql_type = Nullable<Text>)]
    offer_revision: Option<String>,
    #[diesel(sql_type = Nullable<Numeric>)]
    amount: Option<bigdecimal::BigDecimal>,
    #[diesel(sql_type = Nullable<Text>)]
    currency: Option<String>,
    #[diesel(sql_type = Jsonb)]
    requirements: serde_json::Value,
    #[diesel(sql_type = Bool)]
    consent_email: bool,
    #[diesel(sql_type = Bool)]
    consent_whatsapp: bool,
    #[diesel(sql_type = Bool)]
    verified_email: bool,
    #[diesel(sql_type = Nullable<DieselUuid>)]
    responsible_owner_id: Option<Uuid>,
    #[diesel(sql_type = Jsonb)]
    payload: serde_json::Value,
    #[diesel(sql_type = Timestamptz)]
    occurred_at: chrono::DateTime<Utc>,
}

#[derive(QueryableByName)]
struct SettingsRow {
    #[diesel(sql_type = DieselUuid)]
    operating_branch_id: Uuid,
    #[diesel(sql_type = Text)]
    lead_policy: String,
    #[diesel(sql_type = Jsonb)]
    pipeline_mapping: serde_json::Value,
}

#[derive(QueryableByName)]
struct OpportunityRow {
    #[diesel(sql_type = Nullable<DieselUuid>)]
    owner_id: Option<Uuid>,
    #[diesel(sql_type = Nullable<Text>)]
    stage: Option<String>,
    #[diesel(sql_type = Nullable<Bool>)]
    won: Option<bool>,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    closed_at: Option<chrono::DateTime<Utc>>,
}

#[derive(QueryableByName)]
struct LinkRow {
    #[diesel(sql_type = Nullable<DieselUuid>)]
    entity_id: Option<Uuid>,
}

fn stage_value(map: &serde_json::Value, key: &str) -> Option<String> {
    map.get(key)
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

fn load_event(conn: &mut PgConnection, event_id: Uuid) -> Result<Option<EventRow>, String> {
    diesel::sql_query(
        "SELECT id, provider_org_id, provider_branch_id, customer_org_id, customer_branch_id, \
                source_event_id, event_kind, purchase_intent_key, stable_identity, \
                customer_name, customer_email, quote_id, invoice_id, order_id, offer_revision, \
                amount, currency, requirements, consent_email, consent_whatsapp, verified_email, \
                responsible_owner_id, payload, occurred_at \
           FROM provider_commercial_events WHERE id = $1 AND status = 'pending' FOR UPDATE",
    )
    .bind::<DieselUuid, _>(event_id)
    .get_result::<EventRow>(conn)
    .optional()
    .map_err(|e| format!("Load commercial event: {e}"))
}

fn link_entity(
    conn: &mut PgConnection,
    event: &EventRow,
    branch_id: Uuid,
    relationship_key: &str,
    link_kind: &str,
) -> Result<Option<Uuid>, String> {
    diesel::sql_query(
        "SELECT entity_id FROM provider_commercial_links \
          WHERE provider_org_id = $1 AND relationship_key = $2 AND link_kind = $3 \
            AND customer_org_id = $4 AND provider_branch_id = $5",
    )
    .bind::<DieselUuid, _>(event.provider_org_id)
    .bind::<Text, _>(relationship_key)
    .bind::<Text, _>(link_kind)
    .bind::<DieselUuid, _>(event.customer_org_id)
    .bind::<DieselUuid, _>(branch_id)
    .get_result::<LinkRow>(conn)
    .optional()
    .map(|row| row.and_then(|r| r.entity_id))
    .map_err(|e| format!("Load commercial link: {e}"))
}

fn provider_bot_id(conn: &mut PgConnection, branch_id: Uuid) -> Result<Uuid, String> {
    #[derive(QueryableByName)]
    struct BotRow {
        #[diesel(sql_type = DieselUuid)]
        id: Uuid,
    }
    diesel::sql_query(
        "SELECT id FROM bots WHERE branch_id = $1 ORDER BY is_default_for_branch DESC LIMIT 1",
    )
    .bind::<DieselUuid, _>(branch_id)
    .get_result::<BotRow>(conn)
    .optional()
    .map(|row| row.map(|r| r.id).unwrap_or(Uuid::nil()))
    .map_err(|e| format!("Resolve provider branch bot: {e}"))
}

fn upsert_link(
    conn: &mut PgConnection,
    event: &EventRow,
    provider_branch_id: Uuid,
    relationship_key: &str,
    link_kind: &str,
    entity_id: Option<Uuid>,
    external_ref: Option<&str>,
    metadata: &serde_json::Value,
) -> Result<Option<Uuid>, String> {
    diesel::sql_query(
        "INSERT INTO provider_commercial_links \
         (id, provider_org_id, provider_branch_id, customer_org_id, customer_branch_id, \
          relationship_key, link_kind, entity_id, external_ref, metadata, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, NOW(), NOW()) \
         ON CONFLICT (provider_org_id, relationship_key, link_kind) DO UPDATE SET \
          entity_id = COALESCE(provider_commercial_links.entity_id, EXCLUDED.entity_id), \
          external_ref = COALESCE(EXCLUDED.external_ref, provider_commercial_links.external_ref), \
          metadata = provider_commercial_links.metadata || EXCLUDED.metadata, \
          updated_at = NOW() \
         WHERE provider_commercial_links.customer_org_id = EXCLUDED.customer_org_id \
           AND provider_commercial_links.provider_branch_id = EXCLUDED.provider_branch_id \
           AND (provider_commercial_links.entity_id IS NULL \
                OR provider_commercial_links.entity_id = EXCLUDED.entity_id) \
         RETURNING entity_id",
    )
    .bind::<DieselUuid, _>(Uuid::new_v4())
    .bind::<DieselUuid, _>(event.provider_org_id)
    .bind::<DieselUuid, _>(provider_branch_id)
    .bind::<DieselUuid, _>(event.customer_org_id)
    .bind::<Nullable<DieselUuid>, _>(event.customer_branch_id)
    .bind::<Text, _>(relationship_key)
    .bind::<Text, _>(link_kind)
    .bind::<Nullable<DieselUuid>, _>(entity_id)
    .bind::<Nullable<Text>, _>(external_ref)
    .bind::<Jsonb, _>(metadata)
    .get_result::<LinkRow>(conn)
    .map_err(|e| format!("Upsert commercial link: {e}"))
    .map(|row| row.entity_id)
}

fn ensure_account(
    conn: &mut PgConnection,
    event: &EventRow,
    branch_id: Uuid,
    relationship_key: &str,
) -> Result<Uuid, String> {
    if let Some(existing) = link_entity(conn, event, branch_id, relationship_key, "account")? {
        return Ok(existing);
    }
    let account_id = Uuid::new_v4();
    let name = if event.customer_name.trim().is_empty() {
        format!("Customer {}", event.customer_org_id)
    } else {
        event.customer_name.trim().to_string()
    };
    let bot_id = provider_bot_id(conn, branch_id)?;
    let custom_fields = json!({
        "commercial_owner": "provider",
        "provider_org_id": event.provider_org_id.to_string(),
        "customer_org_id": event.customer_org_id.to_string(),
    });
    diesel::sql_query(
        "INSERT INTO xrm_accounts \
         (id, org_id, bot_id, name, email, tags, custom_fields, created_at, updated_at, branch_id) \
         VALUES ($1, $2, $3, $4, $5, '{}', $6, NOW(), NOW(), $2)",
    )
    .bind::<DieselUuid, _>(account_id)
    .bind::<DieselUuid, _>(branch_id)
    .bind::<DieselUuid, _>(bot_id)
    .bind::<Text, _>(&name)
    .bind::<Nullable<Text>, _>(Some(event.customer_email.as_str()).filter(|e| !e.is_empty()))
    .bind::<Jsonb, _>(&custom_fields)
    .execute(conn)
    .map_err(|e| format!("Insert commercial XRM account: {e}"))?;
    upsert_link(
        conn,
        event,
        branch_id,
        relationship_key,
        "account",
        Some(account_id),
        None,
        &json!({
            "name": name,
            "email": event.customer_email,
            "commercial_owner": "provider",
        }),
    )?;
    Ok(account_id)
}

fn ensure_contact(
    conn: &mut PgConnection,
    event: &EventRow,
    branch_id: Uuid,
    identity_key: &str,
) -> Result<Uuid, String> {
    if let Some(existing) = link_entity(conn, event, branch_id, identity_key, "contact")? {
        return Ok(existing);
    }
    let contact_id = Uuid::new_v4();
    let bot_id = provider_bot_id(conn, branch_id)?;
    let parts: Vec<&str> = event.customer_name.splitn(2, ' ').collect();
    let first_name = parts.first().copied().filter(|value| !value.is_empty());
    let last_name = parts.get(1).copied().filter(|value| !value.is_empty());
    // Legacy login and tenant resolution use xrm_contacts.email. Keep the
    // mailbox solely on the commercial relationship and seller timeline.
    let custom_fields = json!({
        "commercial_owner": "provider",
        "provider_org_id": event.provider_org_id.to_string(),
        "customer_org_id": event.customer_org_id.to_string(),
        "stable_identity": event.stable_identity,
        "commercial_contact": true,
    });
    diesel::sql_query(
        "INSERT INTO xrm_contacts \
         (id, org_id, bot_id, branch_id, first_name, last_name, tags, source, status, \
          custom_fields, created_at, updated_at) \
         VALUES ($1, $2, $3, $2, $4, $5, '{}', 'commercial_provider', 'active', $6, NOW(), NOW())",
    )
    .bind::<DieselUuid, _>(contact_id)
    .bind::<DieselUuid, _>(branch_id)
    .bind::<DieselUuid, _>(bot_id)
    .bind::<Nullable<Text>, _>(first_name.map(str::to_string))
    .bind::<Nullable<Text>, _>(last_name.map(str::to_string))
    .bind::<Jsonb, _>(&custom_fields)
    .execute(conn)
    .map_err(|e| format!("Insert commercial XRM contact: {e}"))?;
    upsert_link(
        conn,
        event,
        branch_id,
        identity_key,
        "contact",
        Some(contact_id),
        None,
        &json!({
            "email": event.customer_email,
            "stable_identity": event.stable_identity,
            "commercial_owner": "provider",
        }),
    )?;
    Ok(contact_id)
}

fn ensure_opportunity(
    conn: &mut PgConnection,
    event: &EventRow,
    branch_id: Uuid,
    purchase_intent_key: &str,
    stage: &str,
    owner_id: Option<Uuid>,
) -> Result<Uuid, String> {
    if let Some(existing) =
        link_entity(conn, event, branch_id, purchase_intent_key, "opportunity")?
    {
        return Ok(existing);
    }
    let customer_key = customer_relationship_key(event.customer_org_id);
    let account_id = link_entity(conn, event, branch_id, &customer_key, "account")?;
    let contact_id = {
        let projection = projection_event(event)?;
        let identity_key = contact_identity_key(&projection);
        link_entity(conn, event, branch_id, &identity_key, "contact")?
    };
    let opportunity_id = Uuid::new_v4();
    let bot_id = provider_bot_id(conn, branch_id)?;
    let title = if event.customer_name.trim().is_empty() {
        format!("Commercial opportunity {}", event.customer_org_id)
    } else {
        format!("{} - {}", event.customer_name.trim(), purchase_intent_key)
    };
    let title: String = title.chars().take(100).collect();
    let value = event
        .amount
        .as_ref()
        .map(botbilling::api_models::bd_to_f64);
    let currency = event
        .currency
        .clone()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| "USD".to_string());
    let custom_fields = json!({
        "commercial_owner": "provider",
        "provider_org_id": event.provider_org_id.to_string(),
        "customer_org_id": event.customer_org_id.to_string(),
        "purchase_intent_key": purchase_intent_key,
        "offer_revision": event.offer_revision,
        "source": event.source_event_id,
        "invoice_id": event.invoice_id,
        "quote_id": event.quote_id,
        "requirements": event.requirements,
        "consent_email": event.consent_email,
        "consent_whatsapp": event.consent_whatsapp,
        "next_action": "Follow up on commercial request",
        "responsible_queue": if owner_id.is_some() { "assigned" } else { "sales_queue" },
    });
    diesel::sql_query(
        "INSERT INTO xrm_deals \
         (id, org_id, bot_id, contact_id, account_id, owner_id, title, name, value, currency, \
          stage, probability, won, tags, source, deal_date, created_at, updated_at, custom_fields, branch_id) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $7, $8, $9, $10, 10, false, '{}', \
                 'commercial_provider', $11::date, NOW(), NOW(), $12, $2)",
    )
    .bind::<DieselUuid, _>(opportunity_id)
    .bind::<DieselUuid, _>(branch_id)
    .bind::<DieselUuid, _>(bot_id)
    .bind::<Nullable<DieselUuid>, _>(contact_id)
    .bind::<Nullable<DieselUuid>, _>(account_id)
    .bind::<Nullable<DieselUuid>, _>(owner_id)
    .bind::<Text, _>(&title)
    .bind::<Nullable<Double>, _>(value)
    .bind::<Text, _>(&currency)
    .bind::<Text, _>(stage)
    .bind::<Date, _>(Utc::now().date_naive())
    .bind::<Jsonb, _>(&custom_fields)
    .execute(conn)
    .map_err(|e| format!("Insert commercial opportunity: {e}"))?;
    upsert_link(
        conn,
        event,
        branch_id,
        purchase_intent_key,
        "opportunity",
        Some(opportunity_id),
        None,
        &json!({
            "purchase_intent_key": purchase_intent_key,
            "offer_revision": event.offer_revision,
            "source": event.source_event_id,
        }),
    )?;
    Ok(opportunity_id)
}

fn projection_event(event: &EventRow) -> Result<ProjectionEvent, String> {
    let kind = CommercialEventKind::parse(&event.event_kind)
        .ok_or_else(|| format!("Unknown commercial event kind {}", event.event_kind))?;
    Ok(ProjectionEvent {
        event_id: event.id,
        source_event_id: event.source_event_id.clone(),
        provider_org_id: event.provider_org_id,
        customer_org_id: event.customer_org_id,
        customer_branch_id: event.customer_branch_id,
        kind,
        payload: event.payload.clone(),
        purchase_intent_key: event.purchase_intent_key.clone(),
        stable_identity: event.stable_identity.clone(),
        customer_name: event.customer_name.clone(),
        customer_email: event.customer_email.clone(),
        quote_id: event.quote_id,
        invoice_id: event.invoice_id,
        order_id: event.order_id,
        offer_revision: event.offer_revision.clone(),
        amount: event
            .amount
            .as_ref()
            .map(botbilling::api_models::bd_to_f64),
        currency: event.currency.clone(),
        requirements: event.requirements.clone(),
        consent_email: event.consent_email,
        consent_whatsapp: event.consent_whatsapp,
        verified_email: event.verified_email,
        responsible_owner_id: event.responsible_owner_id.filter(|id| !id.is_nil()),
        occurred_at: event.occurred_at,
    })
}

fn add_activity(
    conn: &mut PgConnection,
    event: &EventRow,
    branch_id: Uuid,
    activity_type: &str,
    subject: &str,
) -> Result<(), String> {
    let activity_key = format!("event:{}", event.source_event_id);
    if link_entity(conn, event, branch_id, &activity_key, "activity")?.is_some() {
        return Ok(());
    }
    let customer_key = customer_relationship_key(event.customer_org_id);
    let account_id = link_entity(conn, event, branch_id, &customer_key, "account")?;
    let contact_id = {
        let projection = projection_event(event)?;
        let identity_key = contact_identity_key(&projection);
        link_entity(conn, event, branch_id, &identity_key, "contact")?
    };
    let opportunity_id = match &event.purchase_intent_key {
        Some(key) => link_entity(conn, event, branch_id, key, "opportunity")?,
        None => None,
    };
    let activity_id = Uuid::new_v4();
    let bot_id = provider_bot_id(conn, branch_id)?;
    let detail = json!({
        "source_event_id": event.source_event_id,
        "event_kind": event.event_kind,
        "amount": event.amount.as_ref().map(botbilling::api_models::bd_to_f64),
        "currency": event.currency,
        "offer_revision": event.offer_revision,
        "invoice_id": event.invoice_id,
        "quote_id": event.quote_id,
        "occurred_at": event.occurred_at,
    })
    .to_string();
    let now = event.occurred_at;
    diesel::sql_query(
        "INSERT INTO xrm_activities \
         (id, org_id, bot_id, contact_id, lead_id, opportunity_id, account_id, activity_type, \
          subject, description, due_date, completed_at, outcome, owner_id, created_at, branch_id) \
         VALUES ($1, $2, $3, $4, NULL, $5, $6, $7, $8, $9, NULL, $10, NULL, $11, $10, $12)",
    )
    .bind::<DieselUuid, _>(activity_id)
    .bind::<DieselUuid, _>(event.provider_org_id)
    .bind::<DieselUuid, _>(bot_id)
    .bind::<Nullable<DieselUuid>, _>(contact_id)
    .bind::<Nullable<DieselUuid>, _>(opportunity_id)
    .bind::<Nullable<DieselUuid>, _>(account_id)
    .bind::<Text, _>(activity_type)
    .bind::<Text, _>(subject)
    .bind::<Text, _>(&detail)
    .bind::<Timestamptz, _>(now)
    .bind::<Nullable<DieselUuid>, _>(event.responsible_owner_id)
    .bind::<DieselUuid, _>(branch_id)
    .execute(conn)
    .map_err(|e| format!("Insert commercial activity: {e}"))?;
    upsert_link(
        conn,
        event,
        branch_id,
        &activity_key,
        "activity",
        Some(activity_id),
        None,
        &json!({ "event_kind": event.event_kind, "source_event_id": event.source_event_id }),
    )?;
    Ok(())
}

fn create_review_item(
    conn: &mut PgConnection,
    event: &EventRow,
    branch_id: Option<Uuid>,
    kind: &str,
    summary: &str,
) -> Result<(), String> {
    if let Some(branch) = branch_id {
        diesel::sql_query(
            "UPDATE provider_review_items SET provider_branch_id = $4, updated_at = NOW() \
              WHERE provider_org_id = $1 AND event_id = $2 AND kind = $3 \
                AND status = 'open' AND provider_branch_id IS NULL",
        )
        .bind::<DieselUuid, _>(event.provider_org_id)
        .bind::<Nullable<DieselUuid>, _>(Some(event.id))
        .bind::<Text, _>(kind)
        .bind::<DieselUuid, _>(branch)
        .execute(conn)
        .map_err(|e| format!("Adopt provider review item branch: {e}"))?;
    }
    diesel::sql_query(
        "INSERT INTO provider_review_items \
         (id, provider_org_id, provider_branch_id, customer_org_id, event_id, kind, summary, \
          status, created_at, updated_at) \
         SELECT $1, $2, $3, $4, $5, $6, $7, 'open', NOW(), NOW() \
          WHERE NOT EXISTS ( \
            SELECT 1 FROM provider_review_items \
             WHERE provider_org_id = $2 AND event_id = $5 AND kind = $6 AND status = 'open')",
    )
    .bind::<DieselUuid, _>(Uuid::new_v4())
    .bind::<DieselUuid, _>(event.provider_org_id)
    .bind::<Nullable<DieselUuid>, _>(branch_id)
    .bind::<Nullable<DieselUuid>, _>(Some(event.customer_org_id))
    .bind::<Nullable<DieselUuid>, _>(Some(event.id))
    .bind::<Text, _>(kind)
    .bind::<Text, _>(summary)
    .execute(conn)
    .map_err(|e| format!("Insert provider review item: {e}"))?;
    Ok(())
}

fn project_event_conn(conn: &mut PgConnection, event: EventRow) -> Result<&'static str, String> {
    let settings_row = diesel::sql_query(
        "SELECT operating_branch_id, lead_policy, pipeline_mapping \
           FROM provider_workspace_settings WHERE provider_org_id = $1 FOR UPDATE",
    )
    .bind::<DieselUuid, _>(event.provider_org_id)
    .get_result::<SettingsRow>(conn)
    .optional()
    .map_err(|e| format!("Load provider settings: {e}"))?;

    let settings = match &settings_row {
        Some(row) => {
            let mapping_configured = row
                .pipeline_mapping
                .as_object()
                .is_some_and(|map| !map.is_empty());
            ProjectionSettings {
                operating_branch_id: Some(row.operating_branch_id),
                lead_policy_creates_lead: row.lead_policy == "lead",
                pipeline_mapping_configured: mapping_configured,
                stage_quote: stage_value(&row.pipeline_mapping, "quote")
                    .or_else(|| stage_value(&row.pipeline_mapping, "qualification")),
                stage_won: stage_value(&row.pipeline_mapping, "won"),
                stage_lost: stage_value(&row.pipeline_mapping, "lost"),
                consent_required: true,
            }
        }
        None => ProjectionSettings {
            operating_branch_id: None,
            lead_policy_creates_lead: false,
            pipeline_mapping_configured: false,
            stage_quote: None,
            stage_won: None,
            stage_lost: None,
            consent_required: true,
        },
    };
    let branch_id = settings
        .operating_branch_id
        .unwrap_or(Uuid::nil());

    if event.provider_branch_id.is_some() && event.provider_branch_id != settings.operating_branch_id
        && settings.operating_branch_id.is_some()
    {
        return Err("Seller operating branch changed since enqueue".to_string());
    }
    let projection = projection_event(&event)?;
    let customer_key = customer_relationship_key(event.customer_org_id);
    let identity_key = contact_identity_key(&projection);
    let purchase_key = projection.purchase_intent_key.as_deref();
    let account_id = if branch_id.is_nil() {
        None
    } else {
        link_entity(conn, &event, branch_id, &customer_key, "account")?
    };
    let contact_id = if branch_id.is_nil() {
        None
    } else {
        link_entity(conn, &event, branch_id, &identity_key, "contact")?
    };
    // Editable deal fields, titles and mailbox matches cannot establish ownership.
    let opportunity_id = match purchase_key {
        Some(key) if !branch_id.is_nil() => {
            link_entity(conn, &event, branch_id, key, "opportunity")?
        }
        _ => None,
    };
    let opportunity = match opportunity_id {
        Some(id) if !branch_id.is_nil() => diesel::sql_query(
            "SELECT owner_id, stage, won, closed_at FROM xrm_deals \
              WHERE id = $1 AND branch_id = $2 AND account_id = $3 FOR UPDATE",
        )
        .bind::<DieselUuid, _>(id)
        .bind::<DieselUuid, _>(branch_id)
        .bind::<Nullable<DieselUuid>, _>(account_id)
        .get_result::<OpportunityRow>(conn)
        .optional()
        .map_err(|e| format!("Load commercial opportunity: {e}"))?,
        _ => None,
    };
    if opportunity_id.is_some() && opportunity.is_none() {
        return Err("Opportunity is outside the linked seller account".to_string());
    }
    let existing_activity_for_event = if branch_id.is_nil() {
        false
    } else {
        link_entity(
            conn,
            &event,
            branch_id,
            &format!("event:{}", event.source_event_id),
            "activity",
        )?
        .is_some()
    };
    let preexisting_lead_contact_id = if branch_id.is_nil()
        || !event.verified_email
        || contact_id.is_some()
        || event.customer_email.trim().is_empty()
    {
        None
    } else {
        let row = diesel::sql_query(
            "SELECT id AS entity_id FROM xrm_contacts \
              WHERE branch_id = $1 AND lower(email) = lower($2) \
                AND source IS DISTINCT FROM 'commercial_provider' \
              ORDER BY created_at ASC LIMIT 1",
        )
        .bind::<DieselUuid, _>(branch_id)
        .bind::<Text, _>(&event.customer_email)
        .get_result::<LinkRow>(conn)
        .optional()
        .map_err(|e| format!("Find matching lead contact: {e}"))?;
        row.and_then(|r| r.entity_id)
    };
    let ctx = ProjectionContext {
        account_id,
        contact_id,
        purchase_opportunity_id: opportunity_id,
        opportunity_owner_id: opportunity
            .as_ref()
            .and_then(|row| row.owner_id)
            .filter(|id| !id.is_nil()),
        opportunity_stage: opportunity.as_ref().and_then(|row| row.stage.clone()),
        opportunity_won: opportunity.as_ref().and_then(|row| row.won),
        opportunity_closed: opportunity
            .as_ref()
            .is_some_and(|row| row.closed_at.is_some()),
        existing_activity_for_event,
        preexisting_lead_contact_id,
    };
    let actions = plan_projection(&projection, &ctx, &settings);
    let mut needs_review = false;
    for action in actions {
        match action {
            ProjectionAction::EnsureAccount { relationship_key } => {
                if !branch_id.is_nil() {
                    ensure_account(conn, &event, branch_id, &relationship_key)?;
                }
            }
            ProjectionAction::EnsureContact { identity_key } => {
                if !branch_id.is_nil() {
                    ensure_contact(conn, &event, branch_id, &identity_key)?;
                }
            }
            ProjectionAction::CreateOpportunity {
                purchase_intent_key,
                stage,
                owner_id,
            } => {
                if !branch_id.is_nil() {
                    ensure_opportunity(
                        conn,
                        &event,
                        branch_id,
                        &purchase_intent_key,
                        &stage,
                        owner_id,
                    )?;
                }
            }
            ProjectionAction::WinExactOpportunity {
                opportunity_id,
                purchase_intent_key,
            } => {
                let now = event.occurred_at;
                let won_rows = diesel::sql_query(
                    "UPDATE xrm_deals SET stage = $4, won = true, probability = 100, \
                        actual_close_date = $3::date, closed_at = $3, updated_at = $3 \
                      WHERE id = $1 AND branch_id = $2 AND COALESCE(won, false) = false \
                        AND COALESCE(stage, '') NOT IN ('lost', 'closed', 'won') \
                        AND closed_at IS NULL",
                )
                .bind::<DieselUuid, _>(opportunity_id)
                .bind::<DieselUuid, _>(branch_id)
                .bind::<Timestamptz, _>(now)
                .bind::<Nullable<Text>, _>(settings.stage_won.as_deref())
                .execute(conn)
                .map_err(|e| format!("Win exact commercial opportunity: {e}"))?;
                if won_rows == 0 {
                    needs_review = true;
                    create_review_item(
                        conn,
                        &event,
                        Some(branch_id),
                        "opportunity_not_won",
                        &format!(
                            "Settled purchase could not win opportunity {opportunity_id} for {purchase_intent_key}; check closed/manual state"
                        ),
                    )?;
                }
            }
            ProjectionAction::UpdateOpportunityStage {
                opportunity_id,
                stage,
            } => {
                diesel::sql_query(
                    "UPDATE xrm_deals SET stage = $3, updated_at = NOW() \
                      WHERE id = $1 AND branch_id = $2 \
                        AND COALESCE(won, false) = false \
                        AND COALESCE(stage, '') NOT IN ('lost', 'closed', 'won') \
                        AND closed_at IS NULL",
                )
                .bind::<DieselUuid, _>(opportunity_id)
                .bind::<DieselUuid, _>(branch_id)
                .bind::<Text, _>(&stage)
                .execute(conn)
                .map_err(|e| format!("Update commercial opportunity stage: {e}"))?;
            }
            ProjectionAction::AddActivity {
                activity_type,
                subject,
                ..
            } => {
                if !branch_id.is_nil() {
                    add_activity(conn, &event, branch_id, &activity_type, &subject)?;
                }
            }
            ProjectionAction::LinkRecord {
                link_kind,
                relationship_key,
                entity_id,
                external_ref,
            } => {
                if !branch_id.is_nil() {
                    let metadata = json!({
                        "customer_org_id": event.customer_org_id,
                        "customer_name": event.customer_name,
                        "customer_email": event.customer_email,
                        "source_event_id": event.source_event_id,
                    });
                    upsert_link(
                        conn,
                        &event,
                        branch_id,
                        &relationship_key,
                        &link_kind,
                        entity_id,
                        external_ref.as_deref(),
                        &metadata,
                    )?;
                }
            }
            ProjectionAction::CreateReviewItem { kind, summary } => {
                needs_review = true;
                let branch = (!branch_id.is_nil()).then_some(branch_id);
                create_review_item(conn, &event, branch, &kind, &summary)?;
            }
            ProjectionAction::ProtectManualState {
                opportunity_id,
                reason,
            } => {
                needs_review = true;
                if !branch_id.is_nil() {
                    create_review_item(
                        conn,
                        &event,
                        Some(branch_id),
                        "manual_state_protected",
                        &format!("Protected opportunity {opportunity_id}: {reason}"),
                    )?;
                }
            }
        }
    }
    let status = if needs_review { "review" } else { "processed" };
    let last_error = needs_review.then_some("Provider mapping or link review required");
    let branch = (!branch_id.is_nil()).then_some(branch_id);
    diesel::sql_query(
        "UPDATE provider_commercial_events SET status = $2, last_error = $3, \
            provider_branch_id = COALESCE(provider_branch_id, $4), \
            attempts = attempts + 1, \
            processed_at = CASE WHEN $2 = 'processed' THEN NOW() ELSE processed_at END, \
            updated_at = NOW() \
          WHERE id = $1",
    )
    .bind::<DieselUuid, _>(event.id)
    .bind::<Text, _>(status)
    .bind::<Nullable<Text>, _>(last_error)
    .bind::<Nullable<DieselUuid>, _>(branch)
    .execute(conn)
    .map_err(|e| format!("Update commercial event status: {e}"))?;
    Ok(status)
}

fn mark_failed(conn: &mut PgConnection, event_id: Uuid) {
    let short = "Seller projection failed. Check the event links and pipeline settings.";
    if let Err(e) = diesel::sql_query(
        "UPDATE provider_commercial_events SET status = 'failed', attempts = attempts + 1, \
            last_error = $2, updated_at = NOW() WHERE id = $1 AND status = 'pending'",
    )
    .bind::<DieselUuid, _>(event_id)
    .bind::<Text, _>(short)
    .execute(conn)
    {
        tracing::warn!(event_id = %event_id, "mark commercial event failed: {e}");
    }
}

/// Drains pending events for one provider, updating each row independently.
pub fn drain_pending_events(
    pool: &DbPool,
    provider_org_id: Uuid,
    limit: i64,
) -> Result<DrainSummary, String> {
    let mut conn = pool.get().map_err(|e| format!("DB pool: {e}"))?;
    drain_on_connection(&mut conn, provider_org_id, limit)
}

pub(super) fn drain_on_connection(
    conn: &mut PgConnection,
    provider_org_id: Uuid,
    limit: i64,
) -> Result<DrainSummary, String> {
    let limit = limit.clamp(1, 100);
    let ids: Vec<Uuid> = {
        #[derive(QueryableByName)]
        struct IdRow {
            #[diesel(sql_type = DieselUuid)]
            id: Uuid,
        }
        diesel::sql_query(
            "SELECT id FROM provider_commercial_events \
              WHERE provider_org_id = $1 AND status = 'pending' \
              ORDER BY occurred_at, created_at, id LIMIT $2",
        )
        .bind::<DieselUuid, _>(provider_org_id)
        .bind::<Int4, _>(limit as i32)
        .load::<IdRow>(conn)
        .map_err(|e| format!("Load pending commercial events: {e}"))?
        .into_iter()
        .map(|row| row.id)
        .collect()
    };
    let mut summary = DrainSummary::default();
    for event_id in ids {
        let outcome = (|| -> Result<&'static str, String> {
            // Lock the pending row and serialize relationship creation on the
            // seller settings row. Roll back every XRM write on partial failure.
            conn.transaction::<_, Box<dyn std::error::Error>, _>(|tx| {
                let Some(event) = load_event(tx, event_id)? else {
                    return Ok("skipped");
                };
                Ok(project_event_conn(tx, event)?)
            })
            .map_err(|error| error.to_string())
        })();
        match outcome {
            Ok("processed") => summary.processed += 1,
            Ok("review") => summary.review += 1,
            Ok(_) => continue,
            Err(error) => {
                summary.failed += 1;
                tracing::warn!(event_id = %event_id, "commercial projection failed: {error}");
                mark_failed(conn, event_id);
            }
        }
    }
    Ok(summary)
}

/// Operator retry: resets failed/review events (optionally one customer and
/// operating branch) back to pending and attempts projection. It never touches
/// payment tables.
pub fn retry_provider_events(
    pool: &DbPool,
    provider_org_id: Uuid,
    customer_org_id: Option<Uuid>,
    branch_id: Option<Uuid>,
) -> Result<DrainSummary, String> {
    {
        let mut conn = pool.get().map_err(|e| format!("DB pool: {e}"))?;
        diesel::sql_query(
            "UPDATE provider_commercial_events SET status = 'pending', last_error = NULL, \
                updated_at = NOW() \
              WHERE provider_org_id = $1 AND status IN ('failed', 'review') \
                AND ($2::uuid IS NULL OR customer_org_id = $2) \
                AND ($3::uuid IS NULL OR provider_branch_id IS NOT DISTINCT FROM $3)",
        )
        .bind::<DieselUuid, _>(provider_org_id)
        .bind::<Nullable<DieselUuid>, _>(customer_org_id)
        .bind::<Nullable<DieselUuid>, _>(branch_id)
        .execute(&mut conn)
        .map_err(|e| format!("Reset commercial events for retry: {e}"))?;
    }
    drain_pending_events(pool, provider_org_id, 100)
}
