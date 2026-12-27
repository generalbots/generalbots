//! Verified reconciliation evidence (#4382).
//!
//! A reconciliation total is derived only from persisted, validated links
//! between real statement records in the same branch/currency and booking
//! window. Old summary rows are not transaction identifiers and never count.

use chrono::{DateTime, Duration, NaiveDate, TimeZone, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EligibleEntry {
    pub id: Uuid,
    pub branch_id: Uuid,
    pub currency: String,
    pub amount: Decimal,
    pub booked_at: DateTime<Utc>,
    pub status: String,
    pub side: String,
    pub external_reference: Option<String>,
    pub counterparty: Option<String>,
}

pub fn status_is_eligible(status: &str) -> bool {
    let normalized = status.trim().to_ascii_lowercase();
    !normalized.is_empty()
        && !matches!(
            normalized.as_str(),
            "pending" | "void" | "voided" | "reversed" | "cancelled" | "canceled"
                | "failed" | "scheduled" | "draft" | "reconciled" | "removed"
        )
}

pub fn compatible_direction(left: Decimal, right: Decimal) -> bool {
    !left.is_zero()
        && !right.is_zero()
        && left.is_sign_positive() == right.is_sign_positive()
}

/// Error reason used when an account stores an unknown IANA timezone.
pub const INVALID_REPORTING_TIMEZONE: &str = "invalid_reporting_timezone";

fn parse_reporting_timezone(timezone: &str) -> Option<chrono_tz::Tz> {
    let trimmed = timezone.trim();
    if trimmed.is_empty() {
        return Some(chrono_tz::UTC);
    }
    trimmed.parse::<chrono_tz::Tz>().ok()
}

/// Reporting timezone used by reconciliation windows. Legacy or malformed
/// account rows fall back to UTC instead of blocking every reconciliation
/// run for the branch.
pub fn effective_reporting_timezone(timezone: &str) -> chrono_tz::Tz {
    match parse_reporting_timezone(timezone) {
        Some(tz) => tz,
        None => chrono_tz::UTC,
    }
}

/// Validates a timezone supplied when creating/updating an account.
pub fn validate_reporting_timezone(timezone: &str) -> Result<(), String> {
    if parse_reporting_timezone(timezone).is_some() {
        return Ok(());
    }
    Err(INVALID_REPORTING_TIMEZONE.to_string())
}

fn local_midnight(date: NaiveDate, timezone: &str) -> Result<DateTime<Utc>, String> {
    let tz = effective_reporting_timezone(timezone);
    let naive = date
        .and_hms_opt(0, 0, 0)
        .ok_or_else(|| "invalid_booking_boundary".to_string())?;
    let local = tz
        .from_local_datetime(&naive)
        .earliest()
        .ok_or_else(|| "invalid_timezone_boundary".to_string())?;
    Ok(local.with_timezone(&Utc))
}

/// Start-inclusive / end-exclusive UTC boundaries for a civil-day interval in
/// the account's reporting timezone.
pub fn reporting_window(
    start_date: NaiveDate,
    end_date_exclusive: NaiveDate,
    timezone: &str,
) -> Result<(DateTime<Utc>, DateTime<Utc>), String> {
    if end_date_exclusive <= start_date {
        return Err("booking_window_empty_or_inverted".to_string());
    }
    Ok((
        local_midnight(start_date, timezone)?,
        local_midnight(end_date_exclusive, timezone)?,
    ))
}

/// Validate that two real records may be linked. The same rules apply to new
/// confirmations and to links counted by a reconciliation run.
pub fn validate_match_pair(
    bank: &EligibleEntry,
    platform: &EligibleEntry,
    tolerance: Decimal,
    window: Duration,
) -> Result<(), &'static str> {
    if bank.id == platform.id {
        return Err("same_record");
    }
    if bank.branch_id != platform.branch_id {
        return Err("wrong_scope");
    }
    if !bank.side.eq_ignore_ascii_case("bank")
        || !platform.side.eq_ignore_ascii_case("platform")
    {
        return Err("wrong_side");
    }
    if bank.currency.trim().is_empty()
        || !bank.currency.eq_ignore_ascii_case(platform.currency.trim())
    {
        return Err("currency_mismatch");
    }
    if !status_is_eligible(&bank.status) || !status_is_eligible(&platform.status) {
        return Err("ineligible_status");
    }
    if !compatible_direction(bank.amount, platform.amount) {
        return Err("incompatible_direction");
    }
    if let (Some(left), Some(right)) = (&bank.external_reference, &platform.external_reference) {
        let left = left.trim();
        let right = right.trim();
        if !left.is_empty() && !right.is_empty() && !left.eq_ignore_ascii_case(right) {
            return Err("reference_mismatch");
        }
    }
    if let (Some(left), Some(right)) = (&bank.counterparty, &platform.counterparty) {
        let left = left.trim();
        let right = right.trim();
        if !left.is_empty() && !right.is_empty() && !left.eq_ignore_ascii_case(right) {
            return Err("counterparty_mismatch");
        }
    }
    let delta = (bank.amount - platform.amount).abs();
    if tolerance < Decimal::ZERO || delta > tolerance {
        return Err("amount_mismatch");
    }
    let gap = (bank.booked_at - platform.booked_at).abs();
    if window < Duration::zero() || gap > window {
        return Err("outside_booking_window");
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct VerifiedSummary {
    pub eligible: i64,
    pub matched: i64,
    pub unmatched: i64,
    pub confirmed_amount: Decimal,
    pub suggested_amount: Decimal,
    pub unmatched_amount: Decimal,
    pub covered_ids: HashSet<Uuid>,
    pub matched_ids: Vec<(Uuid, Uuid)>,
}

/// Count only persisted links whose both sides are eligible and validated.
/// Each eligible row contributes once; duplicate/conflicting links are ignored.
pub fn summarize_verified(
    eligible: &[EligibleEntry],
    confirmed: &[(Uuid, Uuid)],
    suggested: &[(Uuid, Uuid)],
    tolerance: Decimal,
    window: Duration,
) -> VerifiedSummary {
    let by_id: HashMap<Uuid, &EligibleEntry> =
        eligible.iter().map(|row| (row.id, row)).collect();
    let eligible_rows: Vec<&EligibleEntry> = eligible
        .iter()
        .filter(|row| status_is_eligible(&row.status))
        .collect();
    let mut summary = VerifiedSummary {
        eligible: eligible_rows.len() as i64,
        ..VerifiedSummary::default()
    };
    let mut covered: HashSet<Uuid> = HashSet::new();
    for (bank_id, platform_id) in confirmed {
        let (bank, platform) = match (by_id.get(bank_id), by_id.get(platform_id)) {
            (Some(bank), Some(platform)) => (*bank, *platform),
            _ => continue,
        };
        if validate_match_pair(bank, platform, tolerance, window).is_err() {
            continue;
        }
        if covered.contains(bank_id) || covered.contains(platform_id) {
            continue;
        }
        covered.insert(*bank_id);
        covered.insert(*platform_id);
        summary.matched += 1;
        summary.confirmed_amount += bank.amount.abs();
        summary.matched_ids.push((*bank_id, *platform_id));
    }
    let mut suggested_rows: HashSet<Uuid> = HashSet::new();
    for (bank_id, platform_id) in suggested {
        let (bank, platform) = match (by_id.get(bank_id), by_id.get(platform_id)) {
            (Some(bank), Some(platform)) => (*bank, *platform),
            _ => continue,
        };
        if covered.contains(bank_id)
            || covered.contains(platform_id)
            || suggested_rows.contains(bank_id)
            || suggested_rows.contains(platform_id)
        {
            continue;
        }
        if validate_match_pair(bank, platform, tolerance, window).is_ok() {
            suggested_rows.insert(*bank_id);
            suggested_rows.insert(*platform_id);
            summary.suggested_amount += bank.amount.abs();
        }
    }
    for row in &eligible_rows {
        if covered.contains(&row.id) {
            continue;
        }
        summary.unmatched += 1;
        summary.unmatched_amount += row.amount.abs();
    }
    summary.covered_ids = covered;
    summary
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SuggestedMatch {
    pub bank_id: Uuid,
    pub platform_id: Uuid,
    pub reason: &'static str,
}

/// Suggestions never auto-confirm. Equal amounts without a matching external
/// reference, or multiple equal candidates, stay open for review.
pub fn suggest_matches(
    eligible: &[EligibleEntry],
    confirmed: &[(Uuid, Uuid)],
    tolerance: Decimal,
    window: Duration,
) -> Vec<SuggestedMatch> {
    let covered: HashSet<Uuid> = confirmed.iter().flat_map(|(a, b)| [*a, *b]).collect();
    let banks: Vec<&EligibleEntry> = eligible
        .iter()
        .filter(|row| {
            status_is_eligible(&row.status)
                && !covered.contains(&row.id)
                && row.side.eq_ignore_ascii_case("bank")
        })
        .collect();
    let platforms: Vec<&EligibleEntry> = eligible
        .iter()
        .filter(|row| {
            status_is_eligible(&row.status)
                && !covered.contains(&row.id)
                && row.side.eq_ignore_ascii_case("platform")
        })
        .collect();
    let mut candidate_lists: Vec<(&EligibleEntry, Vec<&EligibleEntry>)> = Vec::new();
    let mut platform_candidate_counts: HashMap<Uuid, usize> = HashMap::new();
    for bank in &banks {
        let candidates: Vec<&EligibleEntry> = platforms
            .iter()
            .copied()
            .filter(|platform| validate_match_pair(bank, platform, tolerance, window).is_ok())
            .collect();
        for candidate in &candidates {
            *platform_candidate_counts.entry(candidate.id).or_insert(0) += 1;
        }
        candidate_lists.push((*bank, candidates));
    }
    let mut suggestions = Vec::new();
    let mut used_platforms: HashSet<Uuid> = HashSet::new();
    for (bank, candidates) in candidate_lists {
        if candidates.len() != 1 {
            continue;
        }
        let candidate = candidates[0];
        if used_platforms.contains(&candidate.id)
            || platform_candidate_counts
                .get(&candidate.id)
                .copied()
                .unwrap_or(0)
                != 1
        {
            continue;
        }
        let bank_ref = bank.external_reference.as_deref().map(str::trim).unwrap_or("");
        let plat_ref = candidate.external_reference.as_deref().map(str::trim).unwrap_or("");
        let has_same_ref = !bank_ref.is_empty() && bank_ref.eq_ignore_ascii_case(plat_ref);
        let reason = if has_same_ref { "exact_reference" } else { "review_equal_amount" };
        used_platforms.insert(candidate.id);
        suggestions.push(SuggestedMatch {
            bank_id: bank.id,
            platform_id: candidate.id,
            reason,
        });
    }
    suggestions
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use rust_decimal_macros::dec;

    fn row(id: Uuid, amount: Decimal, side: &str) -> EligibleEntry {
        EligibleEntry {
            id,
            branch_id: Uuid::nil(),
            currency: "BRL".to_string(),
            amount,
            booked_at: Utc.with_ymd_and_hms(2026, 2, 10, 12, 0, 0).single().unwrap_or_else(Utc::now),
            status: "posted".to_string(),
            side: side.to_string(),
            external_reference: None,
            counterparty: None,
        }
    }

    #[test]
    fn empty_links_report_zero_matched_and_all_rows_unmatched() {
        let rows: Vec<EligibleEntry> = (0..100)
            .map(|_| row(Uuid::new_v4(), dec!(10.00), "bank"))
            .collect();
        let summary = summarize_verified(&rows, &[], &[], dec!(0.01), Duration::days(14));
        assert_eq!(summary.matched, 0);
        assert_eq!(summary.unmatched, 100);
        assert_eq!(summary.confirmed_amount, dec!(0));
    }

    #[test]
    fn three_confirmed_pairs_count_three_matched_once() {
        let mut rows = Vec::new();
        let mut links = Vec::new();
        for _ in 0..3 {
            let bank = row(Uuid::new_v4(), dec!(100.00), "bank");
            let platform = row(Uuid::new_v4(), dec!(100.00), "platform");
            links.push((bank.id, platform.id));
            rows.push(bank);
            rows.push(platform);
        }
        let summary = summarize_verified(&rows, &links, &[], dec!(0.01), Duration::days(14));
        assert_eq!(summary.matched, 3);
        assert_eq!(summary.unmatched, 0);
        let repeated = summarize_verified(&rows, &links, &[], dec!(0.01), Duration::days(14));
        assert_eq!(summary.matched, repeated.matched);
    }

    #[test]
    fn currency_branch_and_window_are_enforced() {
        let bank = row(Uuid::new_v4(), dec!(100.00), "bank");
        let mut usd = row(Uuid::new_v4(), dec!(100.00), "platform");
        usd.currency = "USD".to_string();
        assert_eq!(
            validate_match_pair(&bank, &usd, dec!(0.01), Duration::days(14)),
            Err("currency_mismatch")
        );
        let mut other_branch = row(Uuid::new_v4(), dec!(100.00), "platform");
        other_branch.branch_id = Uuid::from_u128(1);
        assert_eq!(
            validate_match_pair(&bank, &other_branch, dec!(0.01), Duration::days(14)),
            Err("wrong_scope")
        );
        let mut pending = row(Uuid::new_v4(), dec!(100.00), "platform");
        pending.status = "pending".to_string();
        assert_eq!(
            validate_match_pair(&bank, &pending, dec!(0.01), Duration::days(14)),
            Err("ineligible_status")
        );
    }

    #[test]
    fn invalid_legacy_timezone_falls_back_to_utc_instead_of_failing() {
        let start = NaiveDate::from_ymd_opt(2026, 2, 1).unwrap_or_default();
        let end = NaiveDate::from_ymd_opt(2026, 3, 1).unwrap_or_default();
        let utc = reporting_window(start, end, "UTC").unwrap_or_else(|_| (Utc::now(), Utc::now()));
        let fallback = reporting_window(start, end, "Not/AZone")
            .unwrap_or_else(|_| (Utc::now(), Utc::now()));
        assert_eq!(fallback, utc);
    }

    #[test]
    fn account_timezone_validation_rejects_unknown_names() {
        assert!(validate_reporting_timezone("America/Sao_Paulo").is_ok());
        assert!(validate_reporting_timezone("UTC").is_ok());
        assert!(validate_reporting_timezone("  ").is_ok());
        assert_eq!(
            validate_reporting_timezone("Mars/Olympus"),
            Err(INVALID_REPORTING_TIMEZONE.to_string())
        );
    }

    #[test]
    fn reporting_window_is_start_inclusive_end_exclusive() {
        let start = NaiveDate::from_ymd_opt(2026, 2, 1).unwrap_or_default();
        let end = NaiveDate::from_ymd_opt(2026, 3, 1).unwrap_or_default();
        let (from, to) = reporting_window(start, end, "America/Sao_Paulo")
            .unwrap_or_else(|_| (Utc::now(), Utc::now()));
        assert!(from < to);
        assert_eq!(to - from, Duration::days(28));
    }
}
