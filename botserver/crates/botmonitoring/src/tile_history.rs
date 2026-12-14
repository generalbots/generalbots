//! #3551 — timestamped reading history behind every Monitoring tile.
//!
//! The live snapshot (#3385) answers *what is true now*. This module keeps the
//! short history that makes a tile actionable: each observed reading carries
//! the moment it was observed, its source, its scope and the classification it
//! had at that moment. Metric-backed tiles also read the collector data points,
//! so CPU/memory/disk history survives a closed dashboard.
//!
//! History is bounded (180 readings, 15 min) and in memory only: the dashboard
//! must never invent a series or claim persistence it does not have.

use chrono::{DateTime, Utc};
use serde::Serialize;
use std::collections::{HashMap, VecDeque};
use std::sync::{Mutex, OnceLock};

use super::live_snapshot::{LiveSample, LiveSnapshot};
use super::real_time::Metric;

/// A status used for archived collector points. They are real readings but
/// their live/stale classification belongs to the moment they are read, so the
/// history labels them honestly instead of re-deriving freshness after the fact.
pub(super) const SAMPLED_STATUS: &str = "sampled";

pub(super) const MAX_READINGS_PER_TILE: usize = 180;
pub(super) const WINDOW_SECONDS: i64 = 900;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Reading {
    pub observed_at: String,
    pub status: String,
    pub value: Option<f64>,
    pub text: Option<String>,
    pub source: String,
    pub scope: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Transition {
    pub at: String,
    pub from: String,
    pub to: String,
}

type Store = HashMap<&'static str, VecDeque<Reading>>;

fn store() -> &'static Mutex<Store> {
    static STORE: OnceLock<Mutex<Store>> = OnceLock::new();
    STORE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Take one reading from a live sample. `fallback_at` is the snapshot time used
/// when the source could not provide its own observation timestamp.
pub(super) fn reading_from(sample: &LiveSample, fallback_at: &str) -> Reading {
    Reading {
        observed_at: sample
            .observed_at
            .clone()
            .unwrap_or_else(|| fallback_at.to_string()),
        status: sample.status.to_string(),
        value: sample.value,
        text: sample.text.clone(),
        source: sample.source.to_string(),
        scope: sample.scope.to_string(),
    }
}

/// Append a reading unless it repeats the previous observation. The cap keeps
/// memory predictable; the oldest reading leaves first.
pub(super) fn record(id: &'static str, reading: Reading) {
    match store().lock() {
        Ok(mut map) => {
            let entry = map.entry(id).or_default();
            match entry.back_mut() {
                Some(last) if last.observed_at == reading.observed_at => {
                    // Same observation re-read later: keep the newest
                    // classification instead of stacking a duplicate moment.
                    *last = reading;
                    return;
                }
                _ => {}
            }
            entry.push_back(reading);
            while entry.len() > MAX_READINGS_PER_TILE {
                entry.pop_front();
            }
        }
        Err(error) => log::warn!("tile history unavailable: {error}"),
    }
}

/// Record every sample of one snapshot: metrics and services share the store,
/// keyed by the sample id the UI already uses.
pub(super) fn record_snapshot(snapshot: &LiveSnapshot) {
    let fallback = snapshot.generated_at.clone();
    for sample in snapshot.metrics.iter().chain(snapshot.services.iter()) {
        record(sample.id, reading_from(sample, &fallback));
    }
}

pub(super) fn recent(id: &str) -> Vec<Reading> {
    match store().lock() {
        Ok(map) => match map.get(id) {
            Some(readings) => readings.iter().cloned().collect(),
            None => Vec::new(),
        },
        Err(error) => {
            log::warn!("tile history unavailable: {error}");
            Vec::new()
        }
    }
}

/// Collector points become `sampled` readings. They are timestamped by the
/// collector, not by the dashboard, so the merged series is independent of
/// whether a browser is open.
pub(super) fn sampled_readings(metric: &Metric, now: DateTime<Utc>) -> Vec<Reading> {
    let cutoff = now - chrono::Duration::seconds(WINDOW_SECONDS);
    metric
        .data_points
        .iter()
        .filter(|point| point.timestamp >= cutoff)
        .map(|point| Reading {
            observed_at: point.timestamp.to_rfc3339(),
            status: SAMPLED_STATUS.to_string(),
            value: Some(point.value),
            text: None,
            source: "MetricsCollector".to_string(),
            scope: "server".to_string(),
        })
        .collect()
}

/// Merge observed readings with archived samples into one chronological list.
/// Readings win a timestamp tie because they carry the live classification.
pub(super) fn merge(
    observed: Vec<Reading>,
    sampled: Vec<Reading>,
    now: DateTime<Utc>,
) -> Vec<Reading> {
    let mut all = observed;
    all.extend(sampled);
    all.sort_by(|left, right| parse_at(&left.observed_at).cmp(&parse_at(&right.observed_at)));

    let cutoff = now - chrono::Duration::seconds(WINDOW_SECONDS);
    let mut merged: Vec<Reading> = Vec::with_capacity(all.len());
    for reading in all {
        match parse_at(&reading.observed_at) {
            Some(at) if at < cutoff => continue,
            _ => {}
        }
        let repeated = match merged.last() {
            Some(previous) => previous.observed_at == reading.observed_at,
            None => false,
        };
        if !repeated {
            merged.push(reading);
        }
    }

    if merged.len() > MAX_READINGS_PER_TILE {
        let excess = merged.len() - MAX_READINGS_PER_TILE;
        merged.drain(0..excess);
    }
    merged
}

/// Status changes only. Archived samples have no live classification, so they
/// never fabricate a transition.
pub(super) fn transitions(readings: &[Reading]) -> Vec<Transition> {
    let mut changes = Vec::new();
    let mut previous: Option<&Reading> = None;
    for reading in readings {
        if reading.status.as_str() == SAMPLED_STATUS {
            continue;
        }
        match previous {
            Some(prev) if prev.status != reading.status => changes.push(Transition {
                at: reading.observed_at.clone(),
                from: prev.status.clone(),
                to: reading.status.clone(),
            }),
            _ => {}
        }
        previous = Some(reading);
    }
    changes
}

fn parse_at(value: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(value)
        .map(|parsed| parsed.with_timezone(&Utc))
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Duration;

    fn reading(at: DateTime<Utc>, status: &str, value: f64) -> Reading {
        Reading {
            observed_at: at.to_rfc3339(),
            status: status.to_string(),
            value: Some(value),
            text: None,
            source: "MetricsCollector".to_string(),
            scope: "server".to_string(),
        }
    }

    #[test]
    fn merge_orders_by_time_and_drops_archived_duplicates() {
        let now = Utc::now();
        let observed = vec![reading(now - Duration::seconds(10), "live", 10.0)];
        let sampled = vec![
            reading(now - Duration::seconds(30), SAMPLED_STATUS, 5.0),
            reading(now - Duration::seconds(10), SAMPLED_STATUS, 9.0),
        ];
        let merged = merge(observed, sampled, now);
        assert_eq!(merged.len(), 2);
        assert_eq!(merged[0].value, Some(5.0));
        assert_eq!(merged[1].status, "live");
    }

    #[test]
    fn merge_drops_readings_outside_the_window() {
        let now = Utc::now();
        let old = reading(now - Duration::seconds(WINDOW_SECONDS + 60), "live", 1.0);
        let merged = merge(vec![old], Vec::new(), now);
        assert!(merged.is_empty());
    }

    #[test]
    fn merge_keeps_the_newest_readings_when_the_cap_is_hit() {
        let now = Utc::now();
        let mut observed = Vec::new();
        for step in 0..(MAX_READINGS_PER_TILE + 20) {
            observed.push(reading(
                now - Duration::seconds((MAX_READINGS_PER_TILE as i64) - step as i64),
                "live",
                step as f64,
            ));
        }
        let merged = merge(observed, Vec::new(), now);
        assert_eq!(merged.len(), MAX_READINGS_PER_TILE);
        assert_eq!(
            merged.last().map(|item| item.value),
            Some(Some((MAX_READINGS_PER_TILE + 19) as f64))
        );
    }

    #[test]
    fn a_reread_moment_replaces_its_classification_instead_of_duplicating() {
        let now = Utc::now();
        let first = reading(now, "live", 10.0);
        record("test_replace", first.clone());
        let mut second = first;
        second.status = "stale".to_string();
        record("test_replace", second);
        let stored = recent("test_replace");
        assert_eq!(stored.len(), 1);
        assert_eq!(stored[0].status, "stale");
    }

    #[test]
    fn transitions_report_only_real_status_changes() {
        let now = Utc::now();
        let readings = vec![
            reading(now - Duration::seconds(30), "live", 1.0),
            reading(now - Duration::seconds(20), SAMPLED_STATUS, 2.0),
            reading(now - Duration::seconds(10), "stale", 3.0),
            reading(now, "stale", 4.0),
        ];
        let changes = transitions(&readings);
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0].from, "live");
        assert_eq!(changes[0].to, "stale");
    }

    #[test]
    fn transition_timestamps_match_the_reading_that_changed() {
        let now = Utc::now();
        let changed = now - Duration::seconds(5);
        let readings = vec![
            reading(now - Duration::seconds(30), "unknown", 0.0),
            reading(changed, "live", 1.0),
        ];
        let changes = transitions(&readings);
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0].at, changed.to_rfc3339());
    }
}
