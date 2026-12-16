//! Pivot aggregation (#3789, #4213).
//!
//! A total is not the sum of the cells above it. Only SUM and COUNT are
//! additive: AVG, MIN and MAX must be recomputed from the source rows, because
//! subgroups have different sizes and averaging averages (or adding minima)
//! is wrong. Every observation therefore feeds four accumulators — its cell,
//! its row, its column and the grand total — and the selected metric is
//! finalized once, independently, at each level.
//!
//! COUNT and COUNT_NUMBERS are different measures (#4213). COUNT counts
//! populated values of every scalar type, including text IDs, zeroes, booleans
//! and date serials; it ignores blank cells, empty strings and error values.
//! COUNT_NUMBERS counts only finite numeric values, so it reports zero for an
//! all-text group. Aggregations that need a number (SUM, AVG, MIN, MAX) still
//! return no value for a group with no numeric observations.

use std::collections::{BTreeSet, HashMap};

/// The aggregations the pivot dialog offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Aggregation {
    Sum,
    Count,
    CountNumbers,
    Average,
    Min,
    Max,
}

impl Aggregation {
    /// Canonical request/display token for this metric. Aliases and extra
    /// whitespace normalize to this spelling so response metadata, materialized
    /// headers and the dialog all describe the same measure (#4213).
    pub(super) const fn token(self) -> &'static str {
        match self {
            Self::Sum => "SUM",
            Self::Count => "COUNT",
            Self::CountNumbers => "COUNT_NUMBERS",
            Self::Average => "AVG",
            Self::Min => "MIN",
            Self::Max => "MAX",
        }
    }

    /// Parse a request token. Unknown tokens are rejected before the scan so
    /// the caller can return a field error instead of silently summing.
    pub(super) fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_uppercase().as_str() {
            "SUM" => Some(Self::Sum),
            "COUNT" => Some(Self::Count),
            "COUNT_NUMBERS" | "COUNT_NUMS" | "COUNTNUMS" | "COUNTNUMBERS" | "COUNT NUMBERS" => {
                Some(Self::CountNumbers)
            }
            "AVG" | "AVERAGE" | "MEAN" => Some(Self::Average),
            "MIN" => Some(Self::Min),
            "MAX" => Some(Self::Max),
            _ => None,
        }
    }
}

/// One source cell seen by a measure. `populated` is true for any non-empty
/// scalar value (text, number, boolean, date); `numeric` is present only when
/// the cell is a finite number the numeric aggregations may consume.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct ObservedValue {
    pub populated: bool,
    pub numeric: Option<f64>,
}

impl ObservedValue {
    pub(super) const fn empty() -> Self {
        Self {
            populated: false,
            numeric: None,
        }
    }

    pub(super) fn number(value: f64) -> Self {
        let finite = value.is_finite();
        Self {
            populated: finite,
            numeric: finite.then_some(value),
        }
    }

    pub(super) const fn text() -> Self {
        Self {
            populated: true,
            numeric: None,
        }
    }
}

/// Sufficient statistics for one group. Numeric observations feed the sum,
/// min, max and numeric count; every populated cell feeds the populated count
/// so COUNT never drops text or all-text groups.
#[derive(Debug, Clone, Copy)]
pub(super) struct Accumulator {
    populated: u64,
    count: u64,
    sum: f64,
    min: f64,
    max: f64,
}

impl Default for Accumulator {
    fn default() -> Self {
        Self {
            populated: 0,
            count: 0,
            sum: 0.0,
            min: f64::INFINITY,
            max: f64::NEG_INFINITY,
        }
    }
}

impl Accumulator {
    pub(super) fn add(&mut self, value: f64) {
        self.add_observation(ObservedValue::number(value));
    }

    pub(super) fn add_observation(&mut self, observation: ObservedValue) {
        if observation.populated {
            self.populated += 1;
        }
        let Some(value) = observation.numeric else {
            return;
        };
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
        match aggregation {
            Aggregation::Count => Some(self.populated as f64),
            Aggregation::CountNumbers => Some(self.count as f64),
            Aggregation::Sum if self.count == 0 => None,
            Aggregation::Sum => Some(self.sum),
            Aggregation::Average if self.count == 0 => None,
            Aggregation::Average => Some(self.sum / self.count as f64),
            Aggregation::Min if self.count == 0 => None,
            Aggregation::Min => Some(self.min),
            Aggregation::Max if self.count == 0 => None,
            Aggregation::Max => Some(self.max),
        }
    }
}

/// Collects the source rows once and merges sufficient statistics, never
/// finalized numbers.
#[derive(Debug, Default, Clone)]
pub(super) struct PivotAggregator {
    measures: usize,
    row_axis: bool,
    col_axis: bool,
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

    /// Feed one source row with numeric-only observations. `Some` contributes
    /// to both COUNT and numeric metrics; `None` is an empty observation.
    pub(super) fn observe_numeric(
        &mut self,
        row_key: String,
        col_key: String,
        values: &[Option<f64>],
    ) {
        let observed: Vec<ObservedValue> = values
            .iter()
            .map(|value| match value {
                Some(value) => ObservedValue::number(*value),
                None => ObservedValue::empty(),
            })
            .collect();
        self.observe(Some(row_key), Some(col_key), &observed);
    }

    /// Feed one source row. `None` for a key means that axis was not assigned
    /// to the pivot, so no placeholder `(blank)` member is invented. `Some("")`
    /// is an actual blank key of an assigned dimension (#4213).
    pub(super) fn observe(
        &mut self,
        row_key: Option<String>,
        col_key: Option<String>,
        values: &[ObservedValue],
    ) {
        debug_assert_eq!(values.len(), self.measures);
        let measures = self.measures;
        if let Some(key) = &row_key {
            self.row_axis = true;
            self.row_keys.insert(key.clone());
        }
        if let Some(key) = &col_key {
            self.col_axis = true;
            self.col_keys.insert(key.clone());
        }
        let row_key = row_key.unwrap_or_default();
        let col_key = col_key.unwrap_or_default();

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

        for (index, observation) in values.iter().take(measures).enumerate() {
            cell[index].add_observation(*observation);
            row[index].add_observation(*observation);
            col[index].add_observation(*observation);
            grand[index].add_observation(*observation);
        }
    }

    /// Finalize every level with the metric selected for each measure.
    pub(super) fn finish(self, aggregations: &[Aggregation]) -> AggregatedPivot {
        debug_assert_eq!(aggregations.len(), self.measures);
        let PivotAggregator {
            row_axis,
            col_axis,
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

        let mut row_totals: HashMap<String, Vec<Option<f64>>> = row_totals
            .into_iter()
            .map(|(key, accumulators)| (key, finish_values(&accumulators)))
            .collect();
        if !row_axis {
            row_totals.clear();
        }
        let mut col_totals: HashMap<String, Vec<Option<f64>>> = col_totals
            .into_iter()
            .map(|(key, accumulators)| (key, finish_values(&accumulators)))
            .collect();
        if !col_axis {
            col_totals.clear();
        }

        AggregatedPivot {
            row_axis,
            col_axis,
            row_keys: row_keys.into_iter().collect(),
            col_keys: col_keys.into_iter().collect(),
            cells: cells
                .into_iter()
                .map(|(key, accumulators)| (key, finish_values(&accumulators)))
                .collect(),
            row_totals,
            col_totals,
            grand_totals: finish_values(&grand_totals),
        }
    }
}

/// Finalized values indexed by measure, in request order.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct AggregatedPivot {
    /// True when a row dimension was assigned; false means no row axis.
    pub(super) row_axis: bool,
    /// True when a column dimension was assigned; false means no column axis.
    pub(super) col_axis: bool,
    pub(super) row_keys: Vec<String>,
    pub(super) col_keys: Vec<String>,
    /// Only observed groups are present. A group with only text values still
    /// exists: COUNT has a value while numeric metrics finalize to `None`.
    pub(super) cells: HashMap<(String, String), Vec<Option<f64>>>,
    pub(super) row_totals: HashMap<String, Vec<Option<f64>>>,
    pub(super) col_totals: HashMap<String, Vec<Option<f64>>>,
    pub(super) grand_totals: Vec<Option<f64>>,
}

#[cfg(test)]
#[path = "aggregate_tests.rs"]
mod tests;
