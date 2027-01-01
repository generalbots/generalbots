//! #4296. Read the latest scoped metric sync. A revision identifies the sync,
//! not a client assertion or a mutable KR current_value. Never execute a user
//! expression, refresh a remote connector or expose its configuration here.
use super::*;
use chrono::{DateTime, NaiveDate};
use diesel::sql_types::{Date, Text, Timestamptz, Uuid as SqlUuid};

#[derive(QueryableByName)]
struct Reading {
    #[diesel(sql_type = Text)]
    amount: String,
    #[diesel(sql_type = Text)]
    currency: String,
    #[diesel(sql_type = Text)]
    metric: String,
    #[diesel(sql_type = Date)]
    start_date: NaiveDate,
    #[diesel(sql_type = Date)]
    end_date: NaiveDate,
    #[diesel(sql_type = Timestamptz)]
    as_of: DateTime<Utc>,
    #[diesel(sql_type = SqlUuid)]
    revision: Uuid,
}

// Select the latest attempt *before* filtering unsuccessful attempts. A
// reconfiguration or failed refresh must never fall back to an older success.
const READING: &str = r#"
SELECT s.metadata->>'source_value' AS amount, upper(k.unit) AS currency,
       lower(k.title) AS metric, o.period_start AS start_date, o.period_end AS end_date,
       s.created_at AS as_of, s.id AS revision
FROM okr_key_results k
JOIN okr_objectives o ON o.id=k.objective_id AND o.org_id=k.org_id AND o.branch_id=k.branch_id
JOIN LATERAL (
  SELECT a.id, a.metadata, a.created_at, a.activity_type
  FROM okr_activity_log a
  WHERE a.org_id=k.org_id AND a.branch_id=k.branch_id AND a.key_result_id=k.id
    AND a.activity_type IN ('key_result_source_synced','key_result_source_configured')
  ORDER BY a.created_at DESC, a.id DESC LIMIT 1
) s ON true
WHERE k.org_id=$1 AND k.branch_id=$2 AND k.id=$3
  AND k.metric_type='currency' AND k.unit IS NOT NULL
  AND lower(k.title) IN ('net_invoiced_revenue','recognized_revenue','collected_cash')
  AND o.visibility='organization' AND o.level='company' AND o.archived_at IS NULL
  AND o.period_start IS NOT NULL AND o.period_end IS NOT NULL
  AND s.activity_type='key_result_source_synced'
  AND s.metadata->>'source_success'='true'
  AND jsonb_typeof(s.metadata->'source_value')='number'
"#;

fn latest(
    conn: &mut PgConnection,
    org: Uuid,
    branch: Uuid,
    reference: Option<&str>,
) -> Result<Option<Reading>, GrowthPlanError> {
    let Some(id) = reference.and_then(|value| Uuid::parse_str(value).ok()) else {
        return Ok(None);
    };
    diesel::sql_query(READING)
        .bind::<SqlUuid, _>(org)
        .bind::<SqlUuid, _>(branch)
        .bind::<SqlUuid, _>(id)
        .get_result::<Reading>(conn)
        .optional()
        .map_err(GrowthPlanError::database)
}

pub(super) fn bind(
    conn: &mut PgConnection,
    org: Uuid,
    branch: Uuid,
    input: &mut RevenueInput,
    target: Option<&str>,
) -> Result<(), GrowthPlanError> {
    if input.baseline.as_ref().is_some_and(|base| {
        base.branch_filter.is_some_and(|id| id != branch)
            || base.source_kind.as_deref().is_some_and(|kind| kind.trim().eq_ignore_ascii_case("key_result"))
    }) {
        return Err(GrowthPlanError::validation("source_definition_mismatch", "baseline"));
    }
    if let Some(kind) = &mut input.source_kind {
        *kind = kind.trim().to_ascii_lowercase();
    }
    if input.period.as_deref().zip(target).is_some_and(|(a,b)| a != b) {
        return Err(GrowthPlanError::validation("inconsistent_period", "period"));
    }
    let resolver = super::super::period_resolve::PeriodResolver::load(conn, org, branch, Utc::now())?;
    for (key, start, end) in [
        (target.or(input.period.as_deref()), &mut input.target_period_start, &mut input.target_period_end),
        (input.comparison_period.as_deref(), &mut input.baseline_period_start, &mut input.baseline_period_end),
    ] {
        if let Some(window) = key.and_then(|value| resolver.resolve(value)) {
            if start.is_some_and(|date| date != window.start_date)
                || end.is_some_and(|date| date != window.end_date)
            {
                return Err(GrowthPlanError::validation("inconsistent_period", "period"));
            }
            *start = Some(window.start_date);
            *end = Some(window.end_date);
        }
    }
    if input.source_kind.as_deref() != Some("key_result") {
        return Ok(());
    }
    let reading = latest(conn, org, branch, input.source_ref.as_deref())?
        .ok_or_else(|| GrowthPlanError::validation("source_unavailable", "source_ref"))?;
    if input.baseline.is_some() || input.baseline_amount.is_some() || !input.events.is_empty()
        || input.metric.as_ref().is_some_and(|metric| metric != &reading.metric)
        || input.baseline_period_start != Some(reading.start_date)
        || input.baseline_period_end != Some(reading.end_date)
    {
        return Err(GrowthPlanError::validation("source_definition_mismatch", "source_ref"));
    }
    input.metric = Some(reading.metric.clone());
    input.as_of = Some(reading.as_of);
    input.source_revision = Some(reading.revision.to_string());
    input.stale_after_hours = None;
    input.baseline = Some(RevenueBaselineInput {
        metric: Some(reading.metric),
        amount: Some(reading.amount),
        currency: Some(reading.currency),
        branch_filter: Some(branch),
        as_of_period_start: Some(reading.start_date),
        as_of_period_end: Some(reading.end_date),
        ..Default::default()
    });
    Ok(())
}

fn matches_reading(r: &RevenueResolution, reading: &Reading) -> bool {
    r.source_revision.as_deref().and_then(|s| Uuid::parse_str(s).ok()) == Some(reading.revision)
        && r.as_of == Some(reading.as_of)
        && r.currency == reading.currency
        && r.metric == reading.metric
        && r.baseline_window_start == Some(reading.start_date)
        && r.baseline_window_end == Some(reading.end_date)
        && r.baseline.as_ref().is_some_and(|base| {
            money::parse_money_minor(&reading.amount, &r.currency) == Ok(base.minor_units)
        })
}

/// Inspect a copy on reads. Keep the approved calculation intact until a new
/// revision is explicitly reviewed. A missing or no-longer-visible source is
/// redacted, including the copy in the review.
pub(super) fn inspect(
    conn: &mut PgConnection,
    draft: &mut GrowthPlanDraft,
) -> Result<(), GrowthPlanError> {
    let r = &mut draft.revenue;
    if r.source_kind == "key_result" {
        let current = latest(conn, draft.org_id, draft.branch_id, r.source_ref.as_deref())?;
        if !current.as_ref().is_some_and(|reading| matches_reading(r, reading)) {
            r.provisional = true;
            r.finance_detail_restricted |= current.is_none();
            r.baseline_changed_from_approved = true;
            r.historical_change_note = Some("Source changed. Review the baseline before replacing the commitment.".into());
            r.source_warnings.push("source_revision_changed".into());
        }
    }
    if !money::source_freshness(r.as_of, Utc::now(), None).0 && !r.stale_source {
        r.stale_source = true;
        r.provisional = true;
        r.source_warnings.push("source_stale".into());
    }
    draft.review.revenue = r.clone();
    Ok(())
}

pub(super) fn require_current(
    conn: &mut PgConnection,
    draft: &mut GrowthPlanDraft,
) -> Result<(), GrowthPlanError> {
    inspect(conn, draft)?;
    let r = &draft.revenue;
    if !matches!(r.source_kind.as_str(), "manual" | "key_result")
        || !matches!(r.metric.as_str(), "net_invoiced_revenue" | "recognized_revenue" | "collected_cash")
        || r.branch_filter.is_some_and(|branch| branch != draft.branch_id)
        || r.currency != draft.currency || r.target_period.as_ref() != Some(&draft.period)
        || r.provisional || r.stale_source || r.finance_detail_restricted
        || r.baseline.is_none() || r.absolute_target.is_none() || r.incremental_delta.is_none()
        || r.baseline_provenance.as_deref().is_none_or(|v| v.trim().is_empty())
        || r.source_revision.as_deref().is_none_or(|v| v.trim().is_empty())
        || r.unresolved.iter().any(|item| item.material)
    {
        return Err(GrowthPlanError::conflict("baseline_review_required", draft.draft_id));
    }
    Ok(())
}
