//! Typed import report: what an import kept and what it dropped.
//!
//! Legacy binary workbooks (`.xls` BIFF8, `.xlsb` BIFF12) carry styles, merged
//! ranges and layout that a cell-value reader cannot expose. Instead of
//! discarding those features silently (#3194), every binary import returns this
//! report next to the worksheet model: one entry per feature that survived and
//! one per feature that did not, with the reason.
//!
//! An OOXML import attaches the pivot (#3192), chart and rich-text (#3193)
//! fidelity reports when the workbook carries those features, so a save never
//! loses one silently.
//!
//! The type is pure data (no I/O, no parser types), serializable so the import
//! response can carry it as `import_report`.

use super::chart_report::ChartReport;
use super::pivot_report::PivotReport;
use super::rich_text_report::RichTextReport;
use serde::{Deserialize, Serialize};

/// A workbook feature an import can keep or drop.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImportFeature {
    Values,
    Formulas,
    CellStyles,
    NumberFormats,
    MergedCells,
    ColumnWidths,
    RowHeights,
    HiddenRowsColumns,
    FrozenPanes,
    SheetNames,
    SheetVisibility,
    Hyperlinks,
    Comments,
    RichText,
    ConditionalFormats,
    DataValidations,
    Tables,
    Charts,
    Images,
    PrintSetup,
    ArrayFormulas,
    Protection,
    ExternalLinks,
    NamedRanges,
    PivotTables,
}

impl ImportFeature {
    /// Stable machine token, also used as the JSON enum value.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Values => "values",
            Self::Formulas => "formulas",
            Self::CellStyles => "cell_styles",
            Self::NumberFormats => "number_formats",
            Self::MergedCells => "merged_cells",
            Self::ColumnWidths => "column_widths",
            Self::RowHeights => "row_heights",
            Self::HiddenRowsColumns => "hidden_rows_columns",
            Self::FrozenPanes => "frozen_panes",
            Self::SheetNames => "sheet_names",
            Self::SheetVisibility => "sheet_visibility",
            Self::Hyperlinks => "hyperlinks",
            Self::Comments => "comments",
            Self::RichText => "rich_text",
            Self::ConditionalFormats => "conditional_formats",
            Self::DataValidations => "data_validations",
            Self::Tables => "tables",
            Self::Charts => "charts",
            Self::Images => "images",
            Self::PrintSetup => "print_setup",
            Self::ArrayFormulas => "array_formulas",
            Self::Protection => "protection",
            Self::ExternalLinks => "external_links",
            Self::NamedRanges => "named_ranges",
            Self::PivotTables => "pivot_tables",
        }
    }
}

/// Why a feature is absent from the imported model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DropReason {
    /// The reader for this container format cannot expose the feature at all.
    NotInFormat,
    /// The feature is present in the file but the workbook model has no field
    /// for it yet, so it cannot be carried forward.
    NotModelled,
    /// The feature was present and modelled, but the import limit refused it.
    OverLimit,
    /// Invalid or incomplete source metadata was omitted.
    Malformed,
}

impl DropReason {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NotInFormat => "not_in_format",
            Self::NotModelled => "not_modelled",
            Self::OverLimit => "over_limit",
            Self::Malformed => "malformed",
        }
    }
}

/// A feature that made it into the model, with how many occurrences.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeptFeature {
    pub feature: ImportFeature,
    pub count: usize,
}

/// A feature that did not make it into the model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DroppedFeature {
    pub feature: ImportFeature,
    pub reason: DropReason,
}

/// The report returned beside the worksheets of an import that has extra
/// fidelity information: binary drops (#3194) and pivot fidelity (#3192).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportReport {
    /// Container format that produced the report (`xls`, `xlsb`, …).
    pub format: String,
    /// Features that survived, with occurrence counts.
    pub kept: Vec<KeptFeature>,
    /// Features that were dropped, with the reason.
    pub dropped: Vec<DroppedFeature>,
    /// Pivot fidelity (#3192): present when the workbook carries pivot tables,
    /// naming which pivot features are modelled and which are bytes-only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pivots: Option<PivotReport>,
    /// Chart fidelity (#3193): present when the workbook carries charts,
    /// naming which chart features are modelled and which are bytes-only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub charts: Option<ChartReport>,
    /// Rich-text fidelity (#3193): present when the workbook carries
    /// run-formatted cells, naming modelled runs/spans and phonetic passthrough.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rich_text: Option<RichTextReport>,
}

impl ImportReport {
    #[must_use]
    pub fn new(format: &str) -> Self {
        Self {
            format: format.to_string(),
            kept: Vec::new(),
            dropped: Vec::new(),
            pivots: None,
            charts: None,
            rich_text: None,
        }
    }

    /// Attaches the pivot fidelity report (#3192).
    #[must_use]
    pub fn with_pivots(mut self, report: PivotReport) -> Self {
        self.pivots = Some(report);
        self
    }

    /// Attaches the chart fidelity report (#3193).
    #[must_use]
    pub fn with_charts(mut self, report: ChartReport) -> Self {
        self.charts = Some(report);
        self
    }

    /// Attaches the rich-text fidelity report (#3193).
    #[must_use]
    pub fn with_rich_text(mut self, report: RichTextReport) -> Self {
        self.rich_text = Some(report);
        self
    }

    /// Records that `count` occurrences of `feature` reached the model.
    /// A zero count is not a keep and is ignored.
    pub fn keep(&mut self, feature: ImportFeature, count: usize) -> &mut Self {
        if count > 0 {
            self.kept.push(KeptFeature { feature, count });
        }
        self
    }

    /// Records that `feature` was dropped for `reason`. Repeats update the
    /// existing entry, so a report never lists a feature twice.
    pub fn drop_feature(&mut self, feature: ImportFeature, reason: DropReason) -> &mut Self {
        match self
            .dropped
            .iter_mut()
            .find(|entry| entry.feature == feature)
        {
            Some(entry) => entry.reason = reason,
            None => self.dropped.push(DroppedFeature { feature, reason }),
        }
        self
    }

    /// How many occurrences of `feature` were kept (0 when absent).
    #[must_use]
    pub fn kept_count(&self, feature: ImportFeature) -> usize {
        match self.kept.iter().find(|entry| entry.feature == feature) {
            Some(entry) => entry.count,
            None => 0,
        }
    }

    /// The reason `feature` was dropped, when it was.
    #[must_use]
    pub fn drop_reason(&self, feature: ImportFeature) -> Option<DropReason> {
        self.dropped
            .iter()
            .find(|entry| entry.feature == feature)
            .map(|entry| entry.reason)
    }

    /// True when nothing was kept and nothing was dropped.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.kept.is_empty() && self.dropped.is_empty()
    }

    /// One-line, log-safe summary (no cell content, no filenames).
    #[must_use]
    pub fn summary(&self) -> String {
        let kept = self
            .kept
            .iter()
            .map(|entry| format!("{}={}", entry.feature.as_str(), entry.count))
            .collect::<Vec<_>>()
            .join(",");
        let dropped = self
            .dropped
            .iter()
            .map(|entry| format!("{}({})", entry.feature.as_str(), entry.reason.as_str()))
            .collect::<Vec<_>>()
            .join(",");
        let pivots = self
            .pivots
            .as_ref()
            .map(|report| format!(" {}", report.summary()))
            .unwrap_or_default();
        let charts = self
            .charts
            .as_ref()
            .map(|report| format!(" {}", report.summary()))
            .unwrap_or_default();
        let rich_text = self
            .rich_text
            .as_ref()
            .map(|report| format!(" {}", report.summary()))
            .unwrap_or_default();
        format!(
            "format={} kept=[{kept}] dropped=[{dropped}]{pivots}{charts}{rich_text}",
            self.format
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_zero_keep_is_not_recorded() {
        let mut report = ImportReport::new("xls");
        report.keep(ImportFeature::MergedCells, 0);
        assert!(report.is_empty(), "an empty count is not a kept feature");
        assert_eq!(report.kept_count(ImportFeature::MergedCells), 0);
    }

    #[test]
    fn a_drop_is_recorded_once_and_can_be_upgraded() {
        let mut report = ImportReport::new("xlsb");
        report.drop_feature(ImportFeature::CellStyles, DropReason::NotInFormat);
        report.drop_feature(ImportFeature::CellStyles, DropReason::NotModelled);
        assert_eq!(report.dropped.len(), 1, "a feature is listed once");
        assert_eq!(
            report.drop_reason(ImportFeature::CellStyles),
            Some(DropReason::NotModelled)
        );
    }

    #[test]
    fn the_summary_names_kept_and_dropped_features() {
        let mut report = ImportReport::new("xls");
        report.keep(ImportFeature::CellStyles, 3);
        report.drop_feature(ImportFeature::Charts, DropReason::NotModelled);
        let summary = report.summary();
        assert!(summary.contains("format=xls"));
        assert!(summary.contains("cell_styles=3"));
        assert!(summary.contains("charts(not_modelled)"));
    }

    #[test]
    fn the_report_round_trips_through_json() {
        let mut report = ImportReport::new("xls");
        report.keep(ImportFeature::MergedCells, 2);
        report.drop_feature(ImportFeature::Images, DropReason::NotInFormat);
        let encoded = serde_json::to_string(&report).unwrap_or_default();
        let decoded: ImportReport = serde_json::from_str(&encoded).unwrap_or_default();
        assert_eq!(decoded, report);
        assert!(
            encoded.contains("\"merged_cells\""),
            "machine tokens stay stable: {encoded}"
        );
    }
}
