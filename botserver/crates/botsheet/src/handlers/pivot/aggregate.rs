//! Pivot aggregation (#3789).
//!
//! A total is not the sum of the cells above it. Only SUM and COUNT are
//! additive: AVG, MIN and MAX must be recomputed from the source rows, because
//! subgroups have different sizes and averaging averages (or adding minima)
//! is wrong. Every numeric observation therefore feeds four accumulators —
//! its cell, its row, its column and the grand total — and the selected metric
//! is finalized once, independently, at each level.

use std::collections::{BTreeSet, HashMap};

/// The aggregations the pivot dialog offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Aggregation {
    Sum,
    Count,
    Average,
    Min,
    Max,
}

impl Aggregation {
    /// Parse a request token. Unknown tokens are rejected before the scan so
    /// the caller can return a field error instead of silently summing.
    pub(super) fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_uppercase().as_str() {
            "SUM" => Some(Self::Sum),
            "COUNT" => Some(Self::Count),
            "AVG" | "AVERAGE" | "MEAN" => Some(Self::Average),
            "MIN" => Some(Self::Min),
            "MAX" => Some(Self::Max),
            _ => None,
        }
    }

}

/// Sufficient statistics for one numeric group. Empty groups keep `count == 0`
/// and finalize to `None`, which stays distinct from a measured zero.
#[derive(Debug, Clone, Copy)]
pub(super) struct Accumulator {
    count: u64,
    sum: f64,
    min: f64,
    max: f64,
}

impl Default for Accumulator {
    fn default() -> Self {
        Self {
            count: 0,
            sum: 0.0,
            min: f64::INFINITY,
            max: f64::NEG_INFINITY,
        }
    }
}

impl Accumulator {
    pub(super) fn add(&mut self, value: f64) {
        if !value.is_finite() {
            return;
        }
        self.count += 1;
        self.sum += value;
        if value < self.min {
            self.min = value;
        }
        if value > self.max {
            self.max = value;
        }
    }

    /// Finalize the selected metric from the underlying observations.
    pub(super) fn finish(&self, aggregation: Aggregation) -> Option<f64> {
        if self.count == 0 {
            return None;
        }
        match aggregation {
            Aggregation::Sum => Some(self.sum),
            Aggregation::Count => Some(self.count as f64),
            Aggregation::Average => Some(self.sum / self.count as f64),
            Aggregation::Min => Some(self.min),
            Aggregation::Max => Some(self.max),
        }
    }
}

/// Collects the source rows once and merges sufficient statistics, never
/// finalized numbers.
#[derive(Debug, Default, Clone)]
pub(super) struct PivotAggregator {
    measures: usize,
    row_keys: BTreeSet<String>,
    col_keys: BTreeSet<String>,
    cells: HashMap<(String, String), Vec<Accumulator>>,
    row_totals: HashMap<String, Vec<Accumulator>>,
    col_totals: HashMap<String, Vec<Accumulator>>,
    grand_totals: Vec<Accumulator>,
}

impl PivotAggregator {
    pub(super) fn new(measures: usize) -> Self {
        Self {
            measures,
            grand_totals: vec![Accumulator::default(); measures],
            ..Self::default()
        }
    }

    /// Feed one source row. `values` has one entry per requested measure;
    /// `None` means the cell was not numeric and must not contribute.
    pub(super) fn observe(&mut self, row_key: String, col_key: String, values: &[Option<f64>]) {
        debug_assert_eq!(values.len(), self.measures);
        let measures = self.measures;
        self.row_keys.insert(row_key.clone());
        self.col_keys.insert(col_key.clone());

        let cell = self
            .cells
            .entry((row_key.clone(), col_key.clone()))
            .or_insert_with(|| vec![Accumulator::default(); measures]);
        let row = self
            .row_totals
            .entry(row_key)
            .or_insert_with(|| vec![Accumulator::default(); measures]);
        let col = self
            .col_totals
            .entry(col_key)
            .or_insert_with(|| vec![Accumulator::default(); measures]);
        let grand = &mut self.grand_totals;

        for (index, value) in values.iter().take(measures).enumerate() {
            let Some(value) = value else {
                continue;
            };
            if !value.is_finite() {
                continue;
            }
            cell[index].add(*value);
            row[index].add(*value);
            col[index].add(*value);
            grand[index].add(*value);
        }
    }

    /// Finalize every level with the metric selected for each measure.
    pub(super) fn finish(self, aggregations: &[Aggregation]) -> AggregatedPivot {
        debug_assert_eq!(aggregations.len(), self.measures);
        let PivotAggregator {
            row_keys,
            col_keys,
            cells,
            row_totals,
            col_totals,
            grand_totals,
            ..
        } = self;

        let finish_values = |accumulators: &[Accumulator]| -> Vec<Option<f64>> {
            accumulators
                .iter()
                .zip(aggregations)
                .map(|(accumulator, aggregation)| accumulator.finish(*aggregation))
                .collect()
        };

        AggregatedPivot {
            row_keys: row_keys.into_iter().collect(),
            col_keys: col_keys.into_iter().collect(),
            cells: cells
                .into_iter()
                .map(|(key, accumulators)| (key, finish_values(&accumulators)))
                .collect(),
            row_totals: row_totals
                .into_iter()
                .map(|(key, accumulators)| (key, finish_values(&accumulators)))
                .collect(),
            col_totals: col_totals
                .into_iter()
                .map(|(key, accumulators)| (key, finish_values(&accumulators)))
                .collect(),
            grand_totals: finish_values(&grand_totals),
        }
    }
}

/// Finalized values indexed by measure, in request order.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct AggregatedPivot {
    pub(super) row_keys: Vec<String>,
    pub(super) col_keys: Vec<String>,
    /// Only observed groups are present; a group whose values were all
    /// non-numeric still exists and finalizes to `None` for every measure.
    pub(super) cells: HashMap<(String, String), Vec<Option<f64>>>,
    pub(super) row_totals: HashMap<String, Vec<Option<f64>>>,
    pub(super) col_totals: HashMap<String, Vec<Option<f64>>>,
    pub(super) grand_totals: Vec<Option<f64>>,
}

#[cfg(test)]
#[path = "aggregate_tests.rs"]
mod tests;
