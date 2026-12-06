//! Typed chart fidelity report (#3193).
//!
//! [`ChartDefinition`] owns the definition, anchor, type, title, series and
//! categories of every chart. Everything else Excel writes around a chart
//! (axes and their scaling, data labels, shape/fill styling) still travels only
//! as package bytes on the Preserve save path.
//!
//! [`ChartReport`] names both sets explicitly, so a chart never loses a feature
//! silently: `modelled` means the model owns it, `passthrough` means the bytes
//! are copied verbatim, `missing` means a series points at a range the workbook
//! no longer resolves (the sheet still opens).

use super::chart::ChartDefinition;
use super::core::Worksheet;
use super::fidelity::ContentFidelity;
use serde::{Deserialize, Serialize};

/// A chart feature the fidelity report can name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChartFeature {
    Definition,
    Location,
    ChartType,
    Title,
    Series,
    Categories,
    Range,
    Legend,
    Axes,
    DataLabels,
    Style,
}

impl ChartFeature {
    /// Stable machine token (also the JSON enum value).
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Definition => "definition",
            Self::Location => "location",
            Self::ChartType => "chart_type",
            Self::Title => "title",
            Self::Series => "series",
            Self::Categories => "categories",
            Self::Range => "range",
            Self::Legend => "legend",
            Self::Axes => "axes",
            Self::DataLabels => "data_labels",
            Self::Style => "style",
        }
    }

    /// True when this feature is parsed into the model.
    #[must_use]
    pub fn is_modelled(self) -> bool {
        matches!(
            self,
            Self::Definition
                | Self::Location
                | Self::ChartType
                | Self::Title
                | Self::Series
                | Self::Categories
                | Self::Range
                | Self::Legend
        )
    }
}

/// One line of the chart fidelity report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChartFeatureEntry {
    pub feature: ChartFeature,
    pub fidelity: ContentFidelity,
    /// How many charts carry this feature at that fidelity.
    pub count: usize,
}

/// Typed report of what the chart model covers and what it does not (#3193).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChartReport {
    pub charts: usize,
    pub features: Vec<ChartFeatureEntry>,
    /// Human-readable degradations (each a chart with a dangling range).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
}

impl ChartReport {
    /// Builds the report, or `None` when the workbook has no chart definitions.
    #[must_use]
    pub fn from_worksheets(worksheets: &[Worksheet]) -> Option<Self> {
        let definitions: Vec<&ChartDefinition> = worksheets
            .iter()
            .flat_map(|worksheet| worksheet.charts.iter().flatten())
            .filter_map(|chart| chart.definition.as_ref())
            .collect();
        if definitions.is_empty() {
            return None;
        }

        let count = definitions.len();
        let mut features = vec![ChartFeatureEntry {
            feature: ChartFeature::Definition,
            fidelity: ContentFidelity::Modelled,
            count,
        }];
        push_modelled(
            &mut features,
            ChartFeature::Location,
            count_of(&definitions, |chart| {
                chart.anchor.is_some() && !chart.part.is_empty()
            }),
        );
        push_modelled(
            &mut features,
            ChartFeature::ChartType,
            count_of(&definitions, |chart| !chart.chart_type.is_empty()),
        );
        push_modelled(
            &mut features,
            ChartFeature::Title,
            count_of(&definitions, |chart| !chart.title.trim().is_empty()),
        );
        push_modelled(
            &mut features,
            ChartFeature::Series,
            count_of(&definitions, |chart| !chart.series.is_empty()),
        );
        push_modelled(
            &mut features,
            ChartFeature::Categories,
            count_of(&definitions, |chart| {
                chart
                    .series
                    .iter()
                    .any(|series| series.categories_ref.is_some() || !series.categories.is_empty())
            }),
        );
        push_modelled(
            &mut features,
            ChartFeature::Legend,
            count_of(&definitions, |chart| chart.legend_position.is_some()),
        );

        let resolved = definitions
            .iter()
            .map(|chart| {
                chart
                    .series
                    .iter()
                    .filter(|series| series.values_ref.is_some() && !series.is_dangling())
                    .count()
            })
            .sum::<usize>();
        if resolved > 0 {
            features.push(ChartFeatureEntry {
                feature: ChartFeature::Range,
                fidelity: ContentFidelity::Modelled,
                count: resolved,
            });
        }
        let dangling = definitions
            .iter()
            .map(|chart| {
                chart
                    .series
                    .iter()
                    .filter(|series| series.is_dangling())
                    .count()
            })
            .sum::<usize>();
        let mut warnings = Vec::new();
        if dangling > 0 {
            features.push(ChartFeatureEntry {
                feature: ChartFeature::Range,
                fidelity: ContentFidelity::Missing,
                count: dangling,
            });
            for chart in definitions.iter().filter(|chart| chart.is_degraded()) {
                warnings.push(format!(
                    "chart '{}' has a series range that no longer resolves (part {})",
                    chart.display_name(),
                    chart.part
                ));
            }
        }

        push_passthrough(
            &mut features,
            ChartFeature::Axes,
            count_of(&definitions, |chart| chart.passthrough.axes),
        );
        push_passthrough(
            &mut features,
            ChartFeature::DataLabels,
            count_of(&definitions, |chart| chart.passthrough.data_labels),
        );
        push_passthrough(
            &mut features,
            ChartFeature::Style,
            count_of(&definitions, |chart| chart.passthrough.style),
        );

        Some(Self {
            charts: count,
            features,
            warnings,
        })
    }

    /// Fidelity of `feature` (the first entry when listed more than once).
    #[must_use]
    pub fn fidelity(&self, feature: ChartFeature) -> Option<ContentFidelity> {
        self.features
            .iter()
            .find(|entry| entry.feature == feature)
            .map(|entry| entry.fidelity)
    }

    /// True when at least one chart lost a range it references.
    #[must_use]
    pub fn is_degraded(&self) -> bool {
        self.features
            .iter()
            .any(|entry| entry.fidelity == ContentFidelity::Missing)
    }

    /// True when some chart feature survives only as passthrough bytes.
    #[must_use]
    pub fn has_passthrough(&self) -> bool {
        self.features
            .iter()
            .any(|entry| entry.fidelity == ContentFidelity::Passthrough)
    }

    /// One-word badge for the UI: `degraded` beats `partial` beats `modelled`.
    #[must_use]
    pub fn badge(&self) -> &'static str {
        if self.is_degraded() {
            "charts:degraded"
        } else if self.has_passthrough() {
            "charts:partial"
        } else {
            "charts:modelled"
        }
    }

    /// Compact, log-safe summary naming modelled and passthrough features.
    #[must_use]
    pub fn summary(&self) -> String {
        format!(
            "charts={} badge={} modelled=[{}] passthrough=[{}] missing=[{}]",
            self.charts,
            self.badge(),
            feature_list(&self.features, ContentFidelity::Modelled),
            feature_list(&self.features, ContentFidelity::Passthrough),
            feature_list(&self.features, ContentFidelity::Missing)
        )
    }
}

fn count_of(charts: &[&ChartDefinition], predicate: impl Fn(&&ChartDefinition) -> bool) -> usize {
    charts.iter().filter(|chart| predicate(chart)).count()
}

fn push_modelled(features: &mut Vec<ChartFeatureEntry>, feature: ChartFeature, count: usize) {
    if count > 0 {
        features.push(ChartFeatureEntry {
            feature,
            fidelity: ContentFidelity::Modelled,
            count,
        });
    }
}

fn push_passthrough(features: &mut Vec<ChartFeatureEntry>, feature: ChartFeature, count: usize) {
    if count > 0 {
        features.push(ChartFeatureEntry {
            feature,
            fidelity: ContentFidelity::Passthrough,
            count,
        });
    }
}

fn feature_list(features: &[ChartFeatureEntry], fidelity: ContentFidelity) -> String {
    features
        .iter()
        .filter(|entry| entry.fidelity == fidelity)
        .map(|entry| format!("{}={}", entry.feature.as_str(), entry.count))
        .collect::<Vec<_>>()
        .join(",")
}

#[cfg(test)]
#[path = "chart_report_tests.rs"]
mod chart_report_tests;
