//! OOXML chart model (#3193).
//!
//! Charts used to live only as a UI projection ([`super::core::ChartConfig`])
//! rebuilt from the raw package on every import: the definition itself (part
//! location, anchor, raw chart type, series references, categories, title) had
//! no home in the model, so nothing could re-emit it on the Regenerate path.
//!
//! [`ChartDefinition`] is that home. It is pure data: the resolution of the
//! series references against the worksheet values happens at import, and the
//! resolved labels/values are stored beside the references, so a later read
//! never has to open the package again. The fidelity report that names which
//! features are modelled and which travel only as bytes lives in
//! [`super::chart_report`].

use super::core::ChartPosition;
use serde::{Deserialize, Serialize};

/// Anchor of the chart on its sheet, in 0-based cells (`<xdr:from>/<xdr:to>`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChartAnchor {
    pub from_row: u32,
    pub from_col: u32,
    /// Absent for a one-cell anchor (the chart is sized in EMUs instead).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to_row: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to_col: Option<u32>,
}

/// One chart series: its name, category reference and value reference, plus the
/// values resolved against the worksheet model at import time.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChartSeries {
    /// Display name (literal `<c:v>` or resolved from `name_ref`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Range the series name is read from (`<c:tx><c:strRef><c:f>`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name_ref: Option<String>,
    /// Category range (`<c:cat>`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub categories_ref: Option<String>,
    /// Value range (`<c:val>`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub values_ref: Option<String>,
    /// Category labels resolved against the worksheet model.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub categories: Vec<String>,
    /// Numeric values resolved against the worksheet model.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub values: Vec<f64>,
    /// The reference names a sheet/range this workbook no longer resolves.
    /// The chart is kept and reported; it is never a load error.
    #[serde(default)]
    pub dangling: bool,
}

impl ChartSeries {
    /// True when the series has a reference but nothing resolved behind it.
    #[must_use]
    pub fn is_dangling(&self) -> bool {
        self.dangling
    }
}

/// Chart features that are not parsed into the model. Their bytes survive the
/// Preserve save path verbatim; the model only records that they are present so
/// the fidelity report can name them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChartPassthrough {
    /// Axis parts (`<c:catAx>`, `<c:valAx>`) including their titles/scaling.
    #[serde(default)]
    pub axes: bool,
    /// Data labels (`<c:dLbls>`).
    #[serde(default)]
    pub data_labels: bool,
    /// Shape/fill/line styling (`<c:spPr>`, `<c:txPr>`).
    #[serde(default)]
    pub style: bool,
}

/// A chart definition parsed from `xl/charts/chartN.xml` (plus its anchor in
/// the owning drawing part), retained in the worksheet model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChartDefinition {
    /// Chart part path, e.g. `xl/charts/chart1.xml`.
    pub part: String,
    /// Drawing part that anchors the chart, e.g. `xl/drawings/drawing1.xml`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub drawing_part: Option<String>,
    /// Anchored location on the sheet.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub anchor: Option<ChartAnchor>,
    /// UI position/size derived from the anchor (0-based row/col, pixels).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub position: Option<ChartPosition>,
    /// OOXML chart element as written (`barChart`, `lineChart`, `pieChart`, …).
    pub raw_type: String,
    /// Model family the UI renders (`bar`, `line`, `pie`).
    pub chart_type: String,
    /// Chart title as written (empty when the chart has none).
    #[serde(default)]
    pub title: String,
    /// `legendPos` value, when the chart has a legend.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub legend_position: Option<String>,
    /// Series in document order.
    #[serde(default)]
    pub series: Vec<ChartSeries>,
    /// Features kept only as package bytes.
    #[serde(default)]
    pub passthrough: ChartPassthrough,
}

impl ChartDefinition {
    /// True when at least one series points at a range the model cannot resolve.
    #[must_use]
    pub fn is_degraded(&self) -> bool {
        self.series.iter().any(ChartSeries::is_dangling)
    }

    /// Value range of the first series, the range the renderer plots.
    #[must_use]
    pub fn data_range(&self) -> Option<&str> {
        self.series
            .iter()
            .find_map(|series| series.values_ref.as_deref())
    }

    /// Category range of the first series that carries one.
    #[must_use]
    pub fn label_range(&self) -> Option<&str> {
        self.series
            .iter()
            .find_map(|series| series.categories_ref.as_deref())
    }

    /// Display title, falling back to the part name so a report always has a
    /// stable, log-safe way to name the chart.
    #[must_use]
    pub fn display_name(&self) -> &str {
        let title = self.title.trim();
        if !title.is_empty() {
            return title;
        }
        self.part.rsplit('/').next().unwrap_or(&self.part)
    }
}
