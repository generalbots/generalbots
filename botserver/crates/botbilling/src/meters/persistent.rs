use super::*;
use diesel::prelude::*;
use diesel::sql_types::{BigInt, Text, Timestamptz, Uuid as SqlUuid};

/// Dedicated persistent meter names for AI usage. They deliberately live in
/// the existing `metering_usage` sink (#769 schema) without reusing `vm_hours`:
/// machine-hours and AI token/credit units are different quantities and are
/// never converted into each other.
pub const AI_INPUT_TOKENS_METER: &str = "ai_input_tokens";
pub const AI_OUTPUT_TOKENS_METER: &str = "ai_output_tokens";
pub const AI_UNITS_METER: &str = "ai_units";

/// Largest integer quantity representable by `metering_usage.amount`
/// (`NUMERIC(18,6)` has 12 integer digits).
pub const PERSISTENT_METER_MAX_AMOUNT: i64 = 999_999_999_999;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PersistentMeterEvent {
    pub organization_id: Uuid,
    pub meter: String,
    pub amount: i64,
    pub period_start: DateTime<Utc>,
    pub period_end: DateTime<Utc>,
}

pub fn validate_persistent_meter_event(event: &PersistentMeterEvent) -> Result<(), BillingError> {
    if event.organization_id.is_nil() {
        return Err(BillingError::InvalidOperation(
            "persistent meter event requires an organization".to_string(),
        ));
    }
    let name = &event.meter;
    if name.is_empty() || name.len() > 32 {
        return Err(BillingError::InvalidOperation(
            "persistent meter name must be 1..=32 characters".to_string(),
        ));
    }
    if !name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        return Err(BillingError::InvalidOperation(
            "persistent meter name has invalid characters".to_string(),
        ));
    }
    if !(0..=PERSISTENT_METER_MAX_AMOUNT).contains(&event.amount) {
        return Err(BillingError::InvalidOperation(
            "persistent meter amount must be non-negative and representable".to_string(),
        ));
    }
    if event.period_end < event.period_start {
        return Err(BillingError::InvalidOperation(
            "persistent meter period is inverted".to_string(),
        ));
    }
    Ok(())
}

pub fn is_ai_meter_name(meter: &str) -> bool {
    matches!(
        meter,
        AI_INPUT_TOKENS_METER | AI_OUTPUT_TOKENS_METER | AI_UNITS_METER
    )
}

/// Persist accepted usage into the shared durable `metering_usage` table.
/// The caller must have already committed/deduplicated the usage ledger row in
/// the same transaction so retries never write a second meter row.
pub fn record_persistent_meter(
    conn: &mut diesel::PgConnection,
    event: &PersistentMeterEvent,
) -> Result<(), BillingError> {
    validate_persistent_meter_event(event)?;
    if event.meter == "vm_hours" {
        return Err(BillingError::InvalidOperation(
            "AI usage cannot be posted to the vm_hours meter".to_string(),
        ));
    }
    if !is_ai_meter_name(&event.meter) {
        return Err(BillingError::InvalidOperation(
            "persistent meter events must use an AI meter name".to_string(),
        ));
    }
    diesel::sql_query(
        "INSERT INTO metering_usage \
         (org_id, project_id, env, meter, amount, period_start, period_end) \
         VALUES ($1, NULL, 'production', $2, $3::numeric, $4, $5)",
    )
    .bind::<SqlUuid, _>(event.organization_id)
    .bind::<Text, _>(&event.meter)
    .bind::<BigInt, _>(event.amount)
    .bind::<Timestamptz, _>(event.period_start)
    .bind::<Timestamptz, _>(event.period_end)
    .execute(conn)
    .map_err(|e| {
        BillingError::InvalidOperation(format!("persistent meter insert failed: {e}"))
    })?;
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PersistentMeterTotal {
    pub meter: String,
    pub amount: i64,
}

#[derive(QueryableByName)]
struct MeterTotalRow {
    #[diesel(sql_type = BigInt)]
    amount: i64,
}

/// Read a durable meter total for a period. This is the cross-replica source
/// of truth for accepted AI meter quantities; it never reads an in-process
/// aggregation cache.
pub fn persistent_meter_total(
    conn: &mut diesel::PgConnection,
    organization_id: Uuid,
    meter: &str,
    period_start: DateTime<Utc>,
    period_end: DateTime<Utc>,
) -> Result<PersistentMeterTotal, BillingError> {
    if !is_ai_meter_name(meter) {
        return Err(BillingError::InvalidOperation(
            "expected an AI persistent meter name".to_string(),
        ));
    }
    let row = diesel::sql_query(
        "SELECT COALESCE(SUM(amount), 0)::bigint AS amount \
         FROM metering_usage \
         WHERE org_id = $1 AND meter = $2 \
           AND period_start >= $3 AND period_start < $4",
    )
    .bind::<SqlUuid, _>(organization_id)
    .bind::<Text, _>(meter)
    .bind::<Timestamptz, _>(period_start)
    .bind::<Timestamptz, _>(period_end)
    .get_result::<MeterTotalRow>(conn)
    .map_err(|e| BillingError::InvalidOperation(format!("persistent meter read failed: {e}")))?;
    Ok(PersistentMeterTotal {
        meter: meter.to_string(),
        amount: row.amount,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(meter: &str, amount: i64) -> PersistentMeterEvent {
        let now = Utc::now();
        PersistentMeterEvent {
            organization_id: Uuid::new_v4(),
            meter: meter.to_string(),
            amount,
            period_start: now,
            period_end: now + chrono::Duration::days(30),
        }
    }

    #[test]
    fn ai_meter_names_are_distinct_from_vm_hours() {
        for meter in [AI_INPUT_TOKENS_METER, AI_OUTPUT_TOKENS_METER, AI_UNITS_METER] {
            assert!(is_ai_meter_name(meter));
            assert_ne!(meter, "vm_hours");
            assert!(validate_persistent_meter_event(&event(meter, 10)).is_ok());
        }
        assert!(!is_ai_meter_name("vm_hours"));
    }

    #[test]
    fn invalid_meter_events_are_rejected() {
        assert!(validate_persistent_meter_event(&event("", 1)).is_err());
        assert!(validate_persistent_meter_event(&event("has space", 1)).is_err());
        assert!(validate_persistent_meter_event(&event(" ai_units", 1)).is_err());
        assert!(validate_persistent_meter_event(&event("ai_units ", 1)).is_err());
        assert!(validate_persistent_meter_event(&event(AI_UNITS_METER, -1)).is_err());
        assert!(validate_persistent_meter_event(&event(
            AI_UNITS_METER,
            PERSISTENT_METER_MAX_AMOUNT
        ))
        .is_ok());
        assert!(validate_persistent_meter_event(&event(
            AI_UNITS_METER,
            PERSISTENT_METER_MAX_AMOUNT + 1
        ))
        .is_err());
        let mut nil_org = event(AI_UNITS_METER, 1);
        nil_org.organization_id = Uuid::nil();
        assert!(validate_persistent_meter_event(&nil_org).is_err());
        let mut inverted = event(AI_UNITS_METER, 1);
        inverted.period_end = inverted.period_start - chrono::Duration::seconds(1);
        assert!(validate_persistent_meter_event(&inverted).is_err());
    }

    #[test]
    fn ai_meter_write_policy_rejects_non_ai_meter_names() {
        for forbidden in ["vm_hours", "cpu_hours", "requests", "AI_UNITS"] {
            assert!(!is_ai_meter_name(forbidden));
        }
        for allowed in [AI_INPUT_TOKENS_METER, AI_OUTPUT_TOKENS_METER, AI_UNITS_METER] {
            assert!(is_ai_meter_name(allowed));
        }
    }
}
