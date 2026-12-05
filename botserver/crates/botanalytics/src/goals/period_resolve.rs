//! The one period resolver every goals read shares (#3250).
//!
//! The objectives list, the dashboard and the export all ask the same
//! questions — "what does `current` mean today?", "what window is `q3-2026`?",
//! "is `rolling:quarter` registered?" — so they ask this module. Resolution
//! order is deterministic:
//!
//! 1. a registered custom period whose span contains today (narrowest first),
//! 2. a registered rolling period (narrowest first; its window always contains
//!    today by construction),
//! 3. the preset quarter of today (`q3-2026`).
//!
//! A key that is not registered still resolves when it is a rolling spec
//! (`rolling:days:90`) or a preset (`q2-2026`), so dashboards and exports can
//! use a moving window before anyone defines it.

use chrono::{DateTime, Datelike, NaiveDate};

use super::period_rule::{
    custom_following, next_preset, preset_window, quarter_window, resolve_today, span_days,
    PeriodRule, DEFAULT_PERIOD_TIMEZONE,
};
use super::period_store::PeriodRow;
use super::*;

/// Alias every read understands: `?period=current`.
pub const CURRENT_PERIOD_ALIAS: &str = "current";

/// A resolved registry snapshot for one workspace and one instant.
#[derive(Debug, Clone)]
pub(crate) struct PeriodResolver {
    windows: Vec<PeriodWindow>,
    today: NaiveDate,
    timezone: String,
}

impl PeriodResolver {
    /// Load the registry and resolve the rolling windows against `now`.
    pub(crate) fn load(
        conn: &mut PgConnection,
        org_id: Uuid,
        branch_id: Uuid,
        now: DateTime<Utc>,
    ) -> Result<Self, GoalsError> {
        let rows = super::period_store::load_periods(conn, org_id, branch_id)?;
        Ok(Self::from_rows(rows, now, DEFAULT_PERIOD_TIMEZONE))
    }

    /// Build the resolver from registry rows (pure apart from the clock), so
    /// the resolution order is testable without a database.
    pub(crate) fn from_rows(rows: Vec<PeriodRow>, now: DateTime<Utc>, timezone: &str) -> Self {
        let timezone = if timezone.trim().is_empty() {
            DEFAULT_PERIOD_TIMEZONE.to_string()
        } else {
            timezone.trim().to_string()
        };
        let today = resolve_today(now, &timezone).unwrap_or_else(|_| now.date_naive());
        let mut windows: Vec<PeriodWindow> = rows
            .iter()
            .map(|row| window_from_row(row, now))
            .collect();
        windows.sort_by(|left, right| {
            left.start_date
                .cmp(&right.start_date)
                .then_with(|| left.key.cmp(&right.key))
        });
        Self {
            windows,
            today,
            timezone,
        }
    }

    /// The operative period for today.
    #[must_use]
    pub(crate) fn current(&self) -> PeriodWindow {
        let narrowest = |source: PeriodSource| {
            self.windows
                .iter()
                .filter(|window| window.source == source && window.is_current)
                .min_by(|left, right| {
                    span_days(left.start_date, left.end_date)
                        .cmp(&span_days(right.start_date, right.end_date))
                        .then_with(|| left.key.cmp(&right.key))
                })
                .cloned()
        };
        if let Some(window) = narrowest(PeriodSource::Custom) {
            return window;
        }
        if let Some(window) = narrowest(PeriodSource::Rolling) {
            return window;
        }
        let quarter = quarter_window(self.today);
        let year = self.today.year();
        let index = (self.today.month0() / 3) + 1;
        let key = format!("q{index}-{year}");
        let next = next_preset(&key)
            .map(|(_, start, end)| (start, end))
            .unwrap_or_else(|| quarter_following(quarter));
        PeriodWindow {
            label: key.clone(),
            key,
            source: PeriodSource::Preset,
            rule: None,
            start_date: quarter.0,
            end_date: quarter.1,
            timezone: self.timezone.clone(),
            is_current: true,
            next_start_date: next.0,
            next_end_date: next.1,
        }
    }

    /// Resolve one key: `current`, a registered row, a rolling spec or a preset.
    #[must_use]
    pub(crate) fn resolve(&self, key: &str) -> Option<PeriodWindow> {
        let key = key.trim();
        if key.is_empty() {
            return None;
        }
        if key.eq_ignore_ascii_case(CURRENT_PERIOD_ALIAS) {
            return Some(self.current());
        }
        if let Some(window) = self
            .windows
            .iter()
            .find(|window| window.key.eq_ignore_ascii_case(key))
        {
            return Some(window.clone());
        }
        if key.starts_with(super::period_rule::ROLLING_PREFIX) {
            let rule = PeriodRule::parse(key).ok()?;
            return Some(rolling_window(rule, &self.timezone, self.today));
        }
        let (canonical, start, end) = preset_window(key)?;
        let next = next_preset(&canonical);
        let (next_start, next_end) = next
            .map(|(_, start, end)| (start, end))
            .unwrap_or((end, end));
        Some(PeriodWindow {
            key: canonical.clone(),
            label: canonical,
            source: PeriodSource::Preset,
            rule: None,
            start_date: start,
            end_date: end,
            timezone: self.timezone.clone(),
            is_current: start <= self.today && self.today <= end,
            next_start_date: next_start,
            next_end_date: next_end,
        })
    }

    /// The canonical key a query filter should match, or `None` when the value
    /// is not a known period (the legacy `Q2` spelling keeps working through
    /// the list's alias fallback).
    #[must_use]
    pub(crate) fn resolve_key(&self, key: &str) -> Option<String> {
        self.resolve(key).map(|window| window.key)
    }

    /// `GET /api/goals/periods`: the registry, with the current window first.
    #[must_use]
    pub(crate) fn list(&self) -> PeriodList {
        let current = self.current();
        let mut periods = self.windows.clone();
        if !periods
            .iter()
            .any(|window| window.key.eq_ignore_ascii_case(&current.key))
        {
            periods.insert(0, current.clone());
        }
        PeriodList {
            current: current.key,
            periods,
        }
    }
}

/// One registry row turned into a live window. A rolling row is re-resolved
/// against `now`; a corrupt legacy rule falls back to the stored snapshot.
fn window_from_row(row: &PeriodRow, now: DateTime<Utc>) -> PeriodWindow {
    let source = PeriodSource::from_db(&row.source);
    let local_today = resolve_today(now, &row.timezone).unwrap_or_else(|_| now.date_naive());
    if source == PeriodSource::Rolling {
        if let Some(spec) = row.rule.as_deref() {
            if let Ok(rule) = PeriodRule::parse(spec) {
                let mut window = rolling_window(rule, &row.timezone, local_today);
                window.label = row.label.clone();
                return window;
            }
            log::warn!(
                "okr period {} has an unknown rolling rule: {spec}",
                row.period_key
            );
        }
    }
    let (next_start, next_end) = custom_following(row.start_date, row.end_date);
    PeriodWindow {
        key: row.period_key.clone(),
        label: row.label.clone(),
        source,
        rule: row.rule.clone(),
        start_date: row.start_date,
        end_date: row.end_date,
        timezone: row.timezone.clone(),
        is_current: row.start_date <= local_today && local_today <= row.end_date,
        next_start_date: next_start,
        next_end_date: next_end,
    }
}

fn rolling_window(rule: PeriodRule, timezone: &str, today: NaiveDate) -> PeriodWindow {
    let window = rule.window(today);
    let next = rule.following_window(window);
    PeriodWindow {
        key: rule.canonical_key(),
        label: rule.default_label(),
        source: PeriodSource::Rolling,
        rule: Some(rule.canonical_key()),
        start_date: window.0,
        end_date: window.1,
        timezone: timezone.to_string(),
        is_current: window.0 <= today && today <= window.1,
        next_start_date: next.0,
        next_end_date: next.1,
    }
}

fn quarter_following(quarter: (NaiveDate, NaiveDate)) -> (NaiveDate, NaiveDate) {
    let (_, end) = quarter;
    quarter_window(super::period_rule::shift(end, 1))
}

#[cfg(test)]
#[path = "period_resolve_tests.rs"]
mod period_resolve_tests;
