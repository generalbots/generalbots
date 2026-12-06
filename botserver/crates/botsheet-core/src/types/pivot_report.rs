//! Typed pivot fidelity report (#3192).
//!
//! The model in [`super::pivot`] covers a pivot's definition, source range and
//! field placement. Everything else Excel writes around a pivot (cache records,
//! calculated fields, grouping, label filters, sort state, subtotals, layout
//! styles) still travels only as package bytes on the Preserve save path.
//!
//! [`PivotReport`] names both sets explicitly, so a workbook never loses a
//! pivot feature silently: `modelled` means the model owns it, `passthrough`
//! means the bytes are copied verbatim, `missing` means the pivot points at a
//! source that is no longer in the workbook (the sheet still opens).

use super::core::Worksheet;
use super::pivot::{PivotAxis, PivotSourceStatus, PivotTable};
use serde::{Deserialize, Serialize};

/// How a pivot feature is carried: modelled, bytes-only, or gone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PivotFidelity {
    /// Parsed into the model and inspectable.
    Modelled,
    /// Present in the package only; the Preserve path copies the bytes, the
    /// model cannot inspect or re-emit it.
    Passthrough,
    /// Referenced but no longer resolvable (e.g. a source sheet that is gone).
    Missing,
}

impl PivotFidelity {
    /// Stable machine token (also the JSON enum value).
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Modelled => "modelled",
            Self::Passthrough => "passthrough",
            Self::Missing => "missing",
        }
    }
}

/// A pivot feature the fidelity report can name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PivotFeature {
    Definition,
    SourceRange,
    Location,
    RowFields,
    ColumnFields,
    PageFields,
    DataFields,
    Aggregations,
    CacheDefinition,
    CacheRecords,
    CalculatedFields,
    Grouping,
    LabelFilters,
    SortState,
    Subtotals,
    LayoutStyles,
}

impl PivotFeature {
    /// Stable machine token (also the JSON enum value).
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Definition => "definition",
            Self::SourceRange => "source_range",
            Self::Location => "location",
            Self::RowFields => "row_fields",
            Self::ColumnFields => "column_fields",
            Self::PageFields => "page_fields",
            Self::DataFields => "data_fields",
            Self::Aggregations => "aggregations",
            Self::CacheDefinition => "cache_definition",
            Self::CacheRecords => "cache_records",
            Self::CalculatedFields => "calculated_fields",
            Self::Grouping => "grouping",
            Self::LabelFilters => "label_filters",
            Self::SortState => "sort_state",
            Self::Subtotals => "subtotals",
            Self::LayoutStyles => "layout_styles",
        }
    }

    /// True when this feature is parsed into the model rather than only kept
    /// as passthrough bytes.
    #[must_use]
    pub fn is_modelled(self) -> bool {
        matches!(
            self,
            Self::Definition
                | Self::SourceRange
                | Self::Location
                | Self::RowFields
                | Self::ColumnFields
                | Self::PageFields
                | Self::DataFields
                | Self::Aggregations
        )
    }

    /// XML markers that prove a passthrough feature is present in a definition.
    fn xml_markers(self) -> &'static [&'static str] {
        match self {
            Self::CalculatedFields => &["calculatedField", "calculatedItem"],
            Self::LabelFilters => &["<filters"],
            Self::SortState => &["sortType", "autoSortScope"],
            Self::Subtotals => &["defaultSubtotal"],
            Self::LayoutStyles => &["pivotTableStyleInfo"],
            _ => &[],
        }
    }
}

/// One line of the fidelity report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PivotFeatureEntry {
    pub feature: PivotFeature,
    pub fidelity: PivotFidelity,
    /// How many pivots carry this feature at that fidelity.
    pub count: usize,
}

/// Typed report of what the pivot model covers and what it does not (#3192).
///
/// Built from the worksheets themselves, so it is always in sync with the
/// model: a feature is listed as `modelled` only when a parsed pivot carries
/// it, and as `passthrough` only when the package proves it is there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PivotReport {
    pub pivots: usize,
    pub features: Vec<PivotFeatureEntry>,
    /// Human-readable degradations (each a pivot whose source is gone).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
}

impl PivotReport {
    /// Builds the report, or `None` when the workbook has no pivot tables.
    #[must_use]
    pub fn from_worksheets(worksheets: &[Worksheet]) -> Option<Self> {
        let pivots: Vec<&PivotTable> = worksheets
            .iter()
            .flat_map(|worksheet| worksheet.pivots.iter().flatten())
            .collect();
        if pivots.is_empty() {
            return None;
        }

        let count = pivots.len();
        let mut features = Vec::new();
        let mut warnings = Vec::new();

        features.push(PivotFeatureEntry {
            feature: PivotFeature::Definition,
            fidelity: PivotFidelity::Modelled,
            count,
        });
        push_modelled(
            &mut features,
            PivotFeature::Location,
            count_of(&pivots, |pivot| pivot.location.is_some()),
        );

        push_modelled(
            &mut features,
            PivotFeature::SourceRange,
            count_of(&pivots, |pivot| {
                pivot.source.status == PivotSourceStatus::Ok
            }),
        );
        push_passthrough(
            &mut features,
            PivotFeature::SourceRange,
            count_of(&pivots, |pivot| {
                pivot.source.status == PivotSourceStatus::External
            }),
        );
        let missing = count_of(&pivots, PivotTable::is_degraded);
        if missing > 0 {
            features.push(PivotFeatureEntry {
                feature: PivotFeature::SourceRange,
                fidelity: PivotFidelity::Missing,
                count: missing,
            });
            for pivot in pivots.iter().filter(|pivot| pivot.is_degraded()) {
                let sheet = pivot.source.sheet.as_deref().unwrap_or("(unknown)");
                warnings.push(format!(
                    "pivot '{}' has no resolvable data source ({}): sheet '{}'",
                    pivot.name,
                    pivot.source.status.as_str(),
                    sheet
                ));
            }
        }

        let axes = [
            (PivotAxis::Row, PivotFeature::RowFields),
            (PivotAxis::Column, PivotFeature::ColumnFields),
            (PivotAxis::Page, PivotFeature::PageFields),
            (PivotAxis::Data, PivotFeature::DataFields),
        ];
        for (axis, feature) in axes {
            push_modelled(
                &mut features,
                feature,
                count_of(&pivots, |pivot| pivot.fields_on(axis).next().is_some()),
            );
        }
        push_modelled(
            &mut features,
            PivotFeature::Aggregations,
            count_of(&pivots, |pivot| {
                pivot
                    .fields_on(PivotAxis::Data)
                    .any(|field| field.aggregation.is_some())
            }),
        );

        push_passthrough(
            &mut features,
            PivotFeature::CacheDefinition,
            count_of(&pivots, |pivot| pivot.source.cache_definition),
        );
        push_passthrough(
            &mut features,
            PivotFeature::CacheRecords,
            count_of(&pivots, |pivot| pivot.source.cache_records),
        );
        push_passthrough(
            &mut features,
            PivotFeature::Grouping,
            count_of(&pivots, |pivot| pivot.source.grouped),
        );
        for feature in [
            PivotFeature::CalculatedFields,
            PivotFeature::LabelFilters,
            PivotFeature::SortState,
            PivotFeature::Subtotals,
            PivotFeature::LayoutStyles,
        ] {
            let markers = feature.xml_markers();
            push_passthrough(
                &mut features,
                feature,
                count_of(&pivots, |pivot| {
                    pivot
                        .parts
                        .iter()
                        .any(|part| markers.iter().any(|marker| part.xml.contains(marker)))
                }),
            );
        }

        Some(Self {
            pivots: count,
            features,
            warnings,
        })
    }

    /// Fidelity of `feature` (the first entry when listed more than once).
    #[must_use]
    pub fn fidelity(&self, feature: PivotFeature) -> Option<PivotFidelity> {
        self.features
            .iter()
            .find(|entry| entry.feature == feature)
            .map(|entry| entry.fidelity)
    }

    /// True when at least one pivot lost its data source.
    #[must_use]
    pub fn is_degraded(&self) -> bool {
        self.features
            .iter()
            .any(|entry| entry.fidelity == PivotFidelity::Missing)
    }

    /// True when some pivot feature survives only as passthrough bytes.
    #[must_use]
    pub fn has_passthrough(&self) -> bool {
        self.features
            .iter()
            .any(|entry| entry.fidelity == PivotFidelity::Passthrough)
    }

    /// One-word badge for the UI: `degraded` beats `partial` beats `modelled`.
    #[must_use]
    pub fn badge(&self) -> &'static str {
        if self.is_degraded() {
            "pivots:degraded"
        } else if self.has_passthrough() {
            "pivots:partial"
        } else {
            "pivots:modelled"
        }
    }

    /// Compact, log-safe summary naming modelled and passthrough features.
    #[must_use]
    pub fn summary(&self) -> String {
        let list = |fidelity: PivotFidelity| {
            self.features
                .iter()
                .filter(|entry| entry.fidelity == fidelity)
                .map(|entry| format!("{}={}", entry.feature.as_str(), entry.count))
                .collect::<Vec<_>>()
                .join(",")
        };
        let modelled = list(PivotFidelity::Modelled);
        let passthrough = list(PivotFidelity::Passthrough);
        let missing = list(PivotFidelity::Missing);
        format!(
            "pivots={} badge={} modelled=[{modelled}] passthrough=[{passthrough}] missing=[{missing}]",
            self.pivots,
            self.badge()
        )
    }
}

fn count_of(pivots: &[&PivotTable], predicate: impl Fn(&PivotTable) -> bool) -> usize {
    pivots.iter().filter(|pivot| predicate(**pivot)).count()
}

fn push_modelled(features: &mut Vec<PivotFeatureEntry>, feature: PivotFeature, count: usize) {
    if count > 0 {
        features.push(PivotFeatureEntry {
            feature,
            fidelity: PivotFidelity::Modelled,
            count,
        });
    }
}

fn push_passthrough(features: &mut Vec<PivotFeatureEntry>, feature: PivotFeature, count: usize) {
    if count > 0 {
        features.push(PivotFeatureEntry {
            feature,
            fidelity: PivotFidelity::Passthrough,
            count,
        });
    }
}

#[cfg(test)]
#[path = "pivot_tests.rs"]
mod pivot_tests;
