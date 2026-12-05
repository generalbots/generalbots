//! OOXML pivot-table model (#3192).
//!
//! The workbook model used to carry pivot tables only as package bytes: the
//! Preserve save path copied `xl/pivotTables/*` verbatim, and any Regenerate
//! save dropped them without saying so. This module gives pivots a typed home —
//! definition, source range, row/column/page/data fields and their
//! aggregations. The fidelity report that names modelled vs bytes-only
//! features lives in [`super::pivot_report`].
//!
//! The package parts themselves are kept verbatim in [`PivotPart`] (the
//! definition) and in the workbook snapshot (`source_bytes`), so an unmodified
//! save still writes them back byte-identical.

use serde::{Deserialize, Serialize};

/// Axis a pivot field is placed on (OOXML `axisRow`/`axisCol`/`axisPage`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PivotAxis {
    Row,
    Column,
    Page,
    /// A value field: the aggregation shown in the pivot's data area.
    Data,
}

impl PivotAxis {
    /// Stable machine token (also the JSON enum value).
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Row => "row",
            Self::Column => "column",
            Self::Page => "page",
            Self::Data => "data",
        }
    }
}

/// Aggregation applied to a pivot data field (`<dataField subtotal="...">`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PivotAggregation {
    Sum,
    Count,
    Average,
    Maximum,
    Minimum,
    Product,
    CountNumbers,
    StandardDeviation,
    StandardDeviationP,
    Variance,
    VarianceP,
    /// A subtotal token this model does not know (kept visible, never guessed).
    Unknown,
}

impl PivotAggregation {
    /// Stable machine token (also the JSON enum value).
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Sum => "sum",
            Self::Count => "count",
            Self::Average => "average",
            Self::Maximum => "maximum",
            Self::Minimum => "minimum",
            Self::Product => "product",
            Self::CountNumbers => "count_numbers",
            Self::StandardDeviation => "standard_deviation",
            Self::StandardDeviationP => "standard_deviation_p",
            Self::Variance => "variance",
            Self::VarianceP => "variance_p",
            Self::Unknown => "unknown",
        }
    }

    /// Maps the OOXML `subtotal` attribute (name or numeric index) onto the
    /// enum. Excel writes `sum` for the default, so an empty token is `Sum`.
    #[must_use]
    pub fn from_subtotal(raw: &str) -> Self {
        match raw.trim() {
            "" | "sum" | "0" => Self::Sum,
            "count" | "1" => Self::Count,
            "average" | "2" => Self::Average,
            "max" | "3" => Self::Maximum,
            "min" | "4" => Self::Minimum,
            "product" | "5" => Self::Product,
            "countNums" | "6" => Self::CountNumbers,
            "stdDev" | "7" => Self::StandardDeviation,
            "stdDevp" | "8" => Self::StandardDeviationP,
            "var" | "9" => Self::Variance,
            "varp" | "10" => Self::VarianceP,
            _ => Self::Unknown,
        }
    }
}

/// One field of a pivot table, with the axis and aggregation the workbook uses.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PivotField {
    pub axis: PivotAxis,
    /// Index into the pivot cache's `cacheFields` (shared with the source range).
    pub index: u32,
    /// Header name taken from the cache field, when the cache part is present.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Aggregation for a data field (the caption may differ, e.g. "Sum of Amount").
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aggregation: Option<PivotAggregation>,
}

/// Where the pivot's data came from, and whether it can still be resolved.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PivotSourceStatus {
    /// A worksheet range inside this workbook, resolved to a real sheet.
    Ok,
    /// The cache source carries no range (`ref` missing or malformed).
    MissingRange,
    /// The cache points at a worksheet this workbook no longer contains.
    MissingSheet,
    /// The workbook references a cache part that is not in the package.
    MissingCache,
    /// The cache source is external (OLAP/another workbook); not in the package.
    External,
}

impl PivotSourceStatus {
    /// Stable machine token (also the JSON enum value).
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::MissingRange => "missing_range",
            Self::MissingSheet => "missing_sheet",
            Self::MissingCache => "missing_cache",
            Self::External => "external",
        }
    }

    /// True when the pivot cannot be refreshed from this workbook (#3192).
    #[must_use]
    pub fn is_degraded(self) -> bool {
        matches!(
            self,
            Self::MissingRange | Self::MissingSheet | Self::MissingCache
        )
    }
}

/// The pivot's data source as read from `xl/pivotCache/pivotCacheDefinition*.xml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PivotSource {
    /// `cacheId` on the pivot definition, the key into the workbook cache list.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cache_id: Option<u32>,
    /// Worksheet name of the source range.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sheet: Option<String>,
    /// A1 range of the source data (e.g. `A1:D10`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub range: Option<String>,
    pub status: PivotSourceStatus,
    /// The cache definition part exists in the package (passthrough bytes).
    #[serde(default)]
    pub cache_definition: bool,
    /// Cached records exist (`pivotCacheRecords*.xml`, passthrough bytes).
    #[serde(default)]
    pub cache_records: bool,
    /// A cache field is grouped (`<fieldGroup>`, passthrough bytes).
    #[serde(default)]
    pub grouped: bool,
}

/// A pivot package part kept verbatim so an unmodified save can re-emit it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PivotPart {
    /// Zip entry path, e.g. `xl/pivotTables/pivotTable1.xml`.
    pub path: String,
    /// The part's XML, byte-faithful to the package.
    pub xml: String,
}

/// A pivot table definition parsed from `xl/pivotTables/*.xml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PivotTable {
    pub name: String,
    /// Sheet the pivot is anchored to (document order of `xl/workbook.xml`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub worksheet_index: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub worksheet_name: Option<String>,
    /// Output range of the pivot, e.g. `A3:C10`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub location: Option<String>,
    pub source: PivotSource,
    /// Row, column, page and data fields, in document order.
    #[serde(default)]
    pub fields: Vec<PivotField>,
    /// Definition XML retained verbatim (not re-parsed on save).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<PivotPart>,
}

impl PivotTable {
    /// Fields placed on `axis`, in document order.
    pub fn fields_on(&self, axis: PivotAxis) -> impl Iterator<Item = &PivotField> {
        self.fields.iter().filter(move |field| field.axis == axis)
    }

    /// True when the pivot cannot be refreshed from this workbook anymore.
    #[must_use]
    pub fn is_degraded(&self) -> bool {
        self.source.status.is_degraded()
    }
}
