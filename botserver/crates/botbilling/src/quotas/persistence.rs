//! PostgreSQL-backed quota counters (#4645).
//!
//! Usage lives in `billing_quota_usage`, keyed by
//! `(org_id, metric, window_start)`. Daily metrics use the UTC day start,
//! `uploads_per_hour` uses the UTC hour start, and gauge metrics use the
//! epoch. Admission reads and increments the row under a transaction row lock
//! so concurrent requests and multiple replicas admit exactly the cap.

use super::plan_resolution::quota_db_error;
use super::*;

use chrono::{DateTime, Duration, Timelike, Utc};
use diesel::prelude::*;
use diesel::sql_types::{BigInt, Nullable, Text, Timestamptz, Uuid as SqlUuid};

/// Stable metric key persisted in `billing_quota_usage.metric`.
pub fn metric_key(metric: UsageMetric) -> &'static str {
    match metric {
        UsageMetric::Messages => "messages",
        UsageMetric::StorageBytes => "storage_bytes",
        UsageMetric::ApiCalls => "api_calls",
        UsageMetric::Bots => "bots",
        UsageMetric::Users => "users",
        UsageMetric::KbDocuments => "kb_documents",
        UsageMetric::Apps => "apps",
        UsageMetric::EmailsPerDay => "emails_per_day",
        UsageMetric::BuildsPerDay => "builds_per_day",
        UsageMetric::UploadsPerHour => "uploads_per_hour",
    }
}

fn metric_from_key(key: &str) -> Option<UsageMetric> {
    match key {
        "messages" => Some(UsageMetric::Messages),
        "storage_bytes" => Some(UsageMetric::StorageBytes),
        "api_calls" => Some(UsageMetric::ApiCalls),
        "bots" => Some(UsageMetric::Bots),
        "users" => Some(UsageMetric::Users),
        "kb_documents" => Some(UsageMetric::KbDocuments),
        "apps" => Some(UsageMetric::Apps),
        "emails_per_day" => Some(UsageMetric::EmailsPerDay),
        "builds_per_day" => Some(UsageMetric::BuildsPerDay),
        "uploads_per_hour" => Some(UsageMetric::UploadsPerHour),
        _ => None,
    }
}

fn gauge_epoch(now: DateTime<Utc>) -> DateTime<Utc> {
    chrono::NaiveDate::from_ymd_opt(1970, 1, 1)
        .and_then(|date| date.and_hms_opt(0, 0, 0))
        .map(|naive| DateTime::<Utc>::from_naive_utc_and_offset(naive, Utc))
        .unwrap_or_else(|| now - Duration::days(365 * 200))
}

/// Start of the persistence window for a metric at `now`.
pub fn quota_window_start(metric: UsageMetric, now: DateTime<Utc>) -> DateTime<Utc> {
    match metric {
        UsageMetric::Messages
        | UsageMetric::ApiCalls
        | UsageMetric::EmailsPerDay
        | UsageMetric::BuildsPerDay => {
            let date = now.date_naive();
            date.and_hms_opt(0, 0, 0)
                .map(|naive| DateTime::<Utc>::from_naive_utc_and_offset(naive, Utc))
                .unwrap_or(now)
        }
        UsageMetric::UploadsPerHour => now
            .date_naive()
            .and_hms_opt(now.hour(), 0, 0)
            .map(|naive| DateTime::<Utc>::from_naive_utc_and_offset(naive, Utc))
            .unwrap_or(now),
        UsageMetric::StorageBytes
        | UsageMetric::Bots
        | UsageMetric::Users
        | UsageMetric::KbDocuments
        | UsageMetric::Apps => gauge_epoch(now),
    }
}

#[derive(diesel::QueryableByName)]
struct UsageRow {
    #[diesel(sql_type = BigInt)]
    usage: i64,
}

#[derive(diesel::QueryableByName)]
struct MetricUsageRow {
    #[diesel(sql_type = Text)]
    metric: String,
    #[diesel(sql_type = BigInt)]
    usage: i64,
}

struct ReserveOutcome {
    current: u64,
    allowed: bool,
}

impl QuotaManager {
    fn pool(&self) -> Result<&DbPool, BillingError> {
        self.db_pool
            .as_ref()
            .ok_or_else(|| BillingError::InvalidOperation("quota database not configured".to_string()))
    }

    pub(super) fn db_metric_usage(
        &self,
        organization_id: Uuid,
        metric: UsageMetric,
    ) -> Result<u64, BillingError> {
        let mut conn = self
            .pool()?
            .get()
            .map_err(|error| quota_db_error("connection", error))?;
        let window = quota_window_start(metric, Utc::now());
        let row = diesel::sql_query(
            "SELECT COALESCE(SUM(usage), 0)::bigint AS usage \
             FROM billing_quota_usage \
             WHERE org_id = $1 AND metric = $2 AND window_start = $3",
        )
        .bind::<SqlUuid, _>(organization_id)
        .bind::<Text, _>(metric_key(metric))
        .bind::<Timestamptz, _>(window)
        .get_result::<UsageRow>(&mut conn)
        .map_err(|error| quota_db_error("read usage", error))?;
        Ok(row.usage.max(0) as u64)
    }

    pub(super) fn db_usage_snapshot(
        &self,
        organization_id: Uuid,
    ) -> Result<QuotaUsage, BillingError> {
        let mut conn = self
            .pool()?
            .get()
            .map_err(|error| quota_db_error("connection", error))?;
        let now = Utc::now();
        let day = quota_window_start(UsageMetric::Messages, now);
        let hour = quota_window_start(UsageMetric::UploadsPerHour, now);
        let gauge = quota_window_start(UsageMetric::StorageBytes, now);
        let rows = diesel::sql_query(
            "SELECT metric, COALESCE(SUM(usage), 0)::bigint AS usage \
             FROM billing_quota_usage \
             WHERE org_id = $1 AND ( \
                 (metric IN ('messages', 'api_calls', 'emails_per_day', 'builds_per_day') AND window_start = $2) \
                 OR (metric = 'uploads_per_hour' AND window_start = $3) \
                 OR (metric IN ('storage_bytes', 'bots', 'users', 'kb_documents', 'apps') AND window_start = $4) \
             ) \
             GROUP BY metric",
        )
        .bind::<SqlUuid, _>(organization_id)
        .bind::<Timestamptz, _>(day)
        .bind::<Timestamptz, _>(hour)
        .bind::<Timestamptz, _>(gauge)
        .load::<MetricUsageRow>(&mut conn)
        .map_err(|error| quota_db_error("read usage snapshot", error))?;

        let mut usage = QuotaUsage::default();
        for row in rows {
            let value = row.usage.max(0) as u64;
            match metric_from_key(&row.metric) {
                Some(UsageMetric::Messages) => usage.messages_today = value,
                Some(UsageMetric::StorageBytes) => usage.storage_bytes = value,
                Some(UsageMetric::ApiCalls) => usage.api_calls_today = value,
                Some(UsageMetric::Bots) => usage.bots = value,
                Some(UsageMetric::Users) => usage.users = value,
                Some(UsageMetric::KbDocuments) => usage.kb_documents = value,
                Some(UsageMetric::Apps) => usage.apps = value,
                Some(UsageMetric::EmailsPerDay) => usage.emails_today = value,
                Some(UsageMetric::BuildsPerDay) => usage.builds_today = value,
                Some(UsageMetric::UploadsPerHour) => usage.uploads_this_hour = value,
                None => {}
            }
        }
        Ok(usage)
    }

    pub(super) fn db_reserve_metric(
        &self,
        organization_id: Uuid,
        branch_id: Option<Uuid>,
        metric: UsageMetric,
        amount: u64,
        limit: LimitValue,
    ) -> Result<QuotaCheckResult, BillingError> {
        let mut conn = self
            .pool()?
            .get()
            .map_err(|error| quota_db_error("connection", error))?;
        let window = quota_window_start(metric, Utc::now());
        let metric_name = metric_key(metric);

        // Ensure the window row exists exactly once across replicas.
        diesel::sql_query(
            "INSERT INTO billing_quota_usage (org_id, branch_id, metric, window_start, usage) \
             VALUES ($1, $2, $3, $4, 0) \
             ON CONFLICT (org_id, metric, window_start) DO UPDATE \
             SET branch_id = COALESCE(EXCLUDED.branch_id, billing_quota_usage.branch_id)",
        )
        .bind::<SqlUuid, _>(organization_id)
        .bind::<Nullable<SqlUuid>, _>(branch_id)
        .bind::<Text, _>(metric_name)
        .bind::<Timestamptz, _>(window)
        .execute(&mut conn)
        .map_err(|error| quota_db_error("ensure usage row", error))?;

        let outcome = conn
            .transaction::<ReserveOutcome, diesel::result::Error, _>(|conn| {
                let row = diesel::sql_query(
                    "SELECT usage FROM billing_quota_usage \
                     WHERE org_id = $1 AND metric = $2 AND window_start = $3 \
                     FOR UPDATE",
                )
                .bind::<SqlUuid, _>(organization_id)
                .bind::<Text, _>(metric_name)
                .bind::<Timestamptz, _>(window)
                .get_result::<UsageRow>(conn)?;
                let current = row.usage.max(0) as u64;
                let allowed = match limit {
                    LimitValue::Unlimited => true,
                    LimitValue::Limited(max) => current.saturating_add(amount) <= max,
                };
                if allowed {
                    let next = current.saturating_add(amount).min(i64::MAX as u64) as i64;
                    diesel::sql_query(
                        "UPDATE billing_quota_usage SET usage = $4, updated_at = NOW() \
                         WHERE org_id = $1 AND metric = $2 AND window_start = $3",
                    )
                    .bind::<SqlUuid, _>(organization_id)
                    .bind::<Text, _>(metric_name)
                    .bind::<Timestamptz, _>(window)
                    .bind::<BigInt, _>(next)
                    .execute(conn)?;
                }
                Ok(ReserveOutcome { current, allowed })
            })
            .map_err(|error| quota_db_error("reserve usage", error))?;

        // `build_check_result` computes the same allow/deny decision against
        // the locked pre-increment value; use the transaction's outcome as the
        // authoritative answer for this reservation. On denial report the
        // committed current value, not the rejected would-be increment.
        let mut result = if outcome.allowed {
            self.build_check_result(metric, amount, outcome.current, limit)
        } else {
            let mut denied = self.build_check_result(metric, 0, outcome.current, limit);
            denied.allowed = false;
            denied
        };
        result.allowed = outcome.allowed;
        Ok(result)
    }

    pub(super) fn db_decrement_metric(
        &self,
        organization_id: Uuid,
        metric: UsageMetric,
        amount: u64,
    ) -> Result<(), BillingError> {
        let mut conn = self
            .pool()?
            .get()
            .map_err(|error| quota_db_error("connection", error))?;
        let window = quota_window_start(metric, Utc::now());
        let amount = amount.min(i64::MAX as u64) as i64;
        diesel::sql_query(
            "UPDATE billing_quota_usage \
             SET usage = GREATEST(usage - $4, 0), updated_at = NOW() \
             WHERE org_id = $1 AND metric = $2 AND window_start = $3",
        )
        .bind::<SqlUuid, _>(organization_id)
        .bind::<Text, _>(metric_key(metric))
        .bind::<Timestamptz, _>(window)
        .bind::<BigInt, _>(amount)
        .execute(&mut conn)
        .map_err(|error| quota_db_error("release usage", error))?;
        Ok(())
    }

    pub(super) fn db_set_metric(
        &self,
        organization_id: Uuid,
        branch_id: Option<Uuid>,
        metric: UsageMetric,
        value: u64,
    ) -> Result<(), BillingError> {
        let mut conn = self
            .pool()?
            .get()
            .map_err(|error| quota_db_error("connection", error))?;
        let window = quota_window_start(metric, Utc::now());
        let value = value.min(i64::MAX as u64) as i64;
        diesel::sql_query(
            "INSERT INTO billing_quota_usage (org_id, branch_id, metric, window_start, usage) \
             VALUES ($1, $2, $3, $4, $5) \
             ON CONFLICT (org_id, metric, window_start) DO UPDATE \
             SET usage = EXCLUDED.usage, \
                 branch_id = COALESCE(EXCLUDED.branch_id, billing_quota_usage.branch_id), \
                 updated_at = NOW()",
        )
        .bind::<SqlUuid, _>(organization_id)
        .bind::<Nullable<SqlUuid>, _>(branch_id)
        .bind::<Text, _>(metric_key(metric))
        .bind::<Timestamptz, _>(window)
        .bind::<BigInt, _>(value)
        .execute(&mut conn)
        .map_err(|error| quota_db_error("set usage", error))?;
        Ok(())
    }

    pub(super) fn db_reset_daily(
        &self,
        organization_id: Option<Uuid>,
    ) -> Result<(), BillingError> {
        let mut conn = self
            .pool()?
            .get()
            .map_err(|error| quota_db_error("connection", error))?;
        diesel::sql_query(
            "DELETE FROM billing_quota_usage \
             WHERE metric IN ('messages', 'api_calls', 'emails_per_day', 'builds_per_day', 'uploads_per_hour') \
               AND ($1::uuid IS NULL OR org_id = $1)",
        )
        .bind::<Nullable<SqlUuid>, _>(organization_id)
        .execute(&mut conn)
        .map_err(|error| quota_db_error("reset usage", error))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn at(year: i32, month: u32, day: u32, hour: u32, minute: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(year, month, day, hour, minute, 0)
            .single()
            .expect("valid test datetime")
    }

    #[test]
    fn metric_keys_are_stable_and_distinct() {
        let keys: Vec<&str> = [
            UsageMetric::Messages,
            UsageMetric::StorageBytes,
            UsageMetric::ApiCalls,
            UsageMetric::Bots,
            UsageMetric::Users,
            UsageMetric::KbDocuments,
            UsageMetric::Apps,
            UsageMetric::EmailsPerDay,
            UsageMetric::BuildsPerDay,
            UsageMetric::UploadsPerHour,
        ]
        .into_iter()
        .map(metric_key)
        .collect();
        let unique: std::collections::HashSet<&str> = keys.iter().copied().collect();
        assert_eq!(keys.len(), unique.len());
        assert_eq!(metric_key(UsageMetric::Messages), "messages");
        assert_eq!(metric_key(UsageMetric::ApiCalls), "api_calls");
        assert_eq!(metric_key(UsageMetric::UploadsPerHour), "uploads_per_hour");
    }

    #[test]
    fn daily_windows_roll_over_at_utc_midnight() {
        let before = at(2026, 12, 23, 23, 59);
        let after = at(2026, 12, 24, 0, 1);
        let before_start = quota_window_start(UsageMetric::Messages, before);
        let after_start = quota_window_start(UsageMetric::Messages, after);
        assert_eq!(before_start, at(2026, 12, 23, 0, 0));
        assert_eq!(after_start, at(2026, 12, 24, 0, 0));
        assert_ne!(before_start, after_start);
        assert_eq!(
            quota_window_start(UsageMetric::ApiCalls, before),
            before_start
        );
        assert_eq!(
            quota_window_start(UsageMetric::EmailsPerDay, before),
            before_start
        );
        assert_eq!(
            quota_window_start(UsageMetric::BuildsPerDay, before),
            before_start
        );
    }

    #[test]
    fn hourly_uploads_roll_over_and_gauges_use_the_epoch() {
        let first_hour = at(2026, 12, 23, 10, 15);
        let second_hour = at(2026, 12, 23, 11, 0);
        assert_eq!(
            quota_window_start(UsageMetric::UploadsPerHour, first_hour),
            at(2026, 12, 23, 10, 0)
        );
        assert_ne!(
            quota_window_start(UsageMetric::UploadsPerHour, first_hour),
            quota_window_start(UsageMetric::UploadsPerHour, second_hour)
        );
        let gauge_a = quota_window_start(UsageMetric::Bots, first_hour);
        let gauge_b = quota_window_start(UsageMetric::StorageBytes, second_hour);
        assert_eq!(gauge_a, gauge_b);
        assert_eq!(gauge_a, at(1970, 1, 1, 0, 0));
    }
}
