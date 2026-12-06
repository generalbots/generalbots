//! Model and report tests for the pivot types (#3192).

use super::*;
use crate::types::pivot::{
    PivotAggregation, PivotAxis, PivotField, PivotPart, PivotSource, PivotSourceStatus, PivotTable,
};
use crate::types::{CellData, Worksheet};
use std::collections::HashMap;

fn pivot() -> PivotTable {
    PivotTable {
        name: "PivotTable1".to_string(),
        worksheet_index: Some(1),
        worksheet_name: Some("Summary".to_string()),
        location: Some("A3:C10".to_string()),
        source: PivotSource {
            cache_id: Some(7),
            sheet: Some("Data".to_string()),
            range: Some("A1:D10".to_string()),
            status: PivotSourceStatus::Ok,
            cache_definition: true,
            cache_records: false,
            grouped: false,
        },
        fields: vec![
            PivotField {
                axis: PivotAxis::Row,
                index: 0,
                name: Some("Region".to_string()),
                aggregation: None,
            },
            PivotField {
                axis: PivotAxis::Column,
                index: 1,
                name: Some("Quarter".to_string()),
                aggregation: None,
            },
            PivotField {
                axis: PivotAxis::Page,
                index: 3,
                name: Some("Year".to_string()),
                aggregation: None,
            },
            PivotField {
                axis: PivotAxis::Data,
                index: 2,
                name: Some("Sum of Amount".to_string()),
                aggregation: Some(PivotAggregation::Sum),
            },
        ],
        parts: vec![PivotPart {
            path: "xl/pivotTables/pivotTable1.xml".to_string(),
            xml: r#"<pivotTableDefinition name="PivotTable1" cacheId="7"><location ref="A3:C10"/></pivotTableDefinition>"#.to_string(),
        }],
    }
}

fn worksheet(name: &str, pivots: Vec<PivotTable>) -> Worksheet {
    Worksheet {
        name: name.to_string(),
        data: HashMap::<String, CellData>::new(),
        pivots: Some(pivots),
        ..Worksheet::default()
    }
}

fn report_of(pivots: Vec<PivotTable>) -> PivotReport {
    let sheets = vec![worksheet("Data", Vec::new()), worksheet("Summary", pivots)];
    PivotReport::from_worksheets(&sheets).expect("report")
}

#[test]
fn aggregation_tokens_map_to_the_ooxml_subtotal_attribute() {
    assert_eq!(
        PivotAggregation::from_subtotal("sum"),
        PivotAggregation::Sum
    );
    assert_eq!(PivotAggregation::from_subtotal(""), PivotAggregation::Sum);
    assert_eq!(
        PivotAggregation::from_subtotal("count"),
        PivotAggregation::Count
    );
    assert_eq!(
        PivotAggregation::from_subtotal("7"),
        PivotAggregation::StandardDeviation
    );
    assert_eq!(
        PivotAggregation::from_subtotal("average"),
        PivotAggregation::Average
    );
    assert_eq!(
        PivotAggregation::from_subtotal("something-new"),
        PivotAggregation::Unknown
    );
    assert_eq!(PivotAggregation::Sum.as_str(), "sum");
}

#[test]
fn fields_are_grouped_by_axis_and_keep_their_aggregation() {
    let pivot = pivot();
    let rows: Vec<&PivotField> = pivot.fields_on(PivotAxis::Row).collect();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].name.as_deref(), Some("Region"));

    let data: Vec<&PivotField> = pivot.fields_on(PivotAxis::Data).collect();
    assert_eq!(data.len(), 1);
    assert_eq!(data[0].index, 2);
    assert_eq!(data[0].aggregation, Some(PivotAggregation::Sum));
}

#[test]
fn no_pivots_means_no_report() {
    let sheets = vec![worksheet("Data", Vec::new())];
    assert!(PivotReport::from_worksheets(&sheets).is_none());

    let mut without_field = worksheet("Data", Vec::new());
    without_field.pivots = None;
    assert!(PivotReport::from_worksheets(&[without_field]).is_none());
}

#[test]
fn the_report_separates_modelled_from_passthrough_features() {
    let report = report_of(vec![pivot()]);
    assert_eq!(report.pivots, 1);
    assert_eq!(
        report.fidelity(PivotFeature::Definition),
        Some(PivotFidelity::Modelled)
    );
    assert_eq!(
        report.fidelity(PivotFeature::SourceRange),
        Some(PivotFidelity::Modelled)
    );
    assert_eq!(
        report.fidelity(PivotFeature::RowFields),
        Some(PivotFidelity::Modelled)
    );
    assert_eq!(
        report.fidelity(PivotFeature::DataFields),
        Some(PivotFidelity::Modelled)
    );
    assert_eq!(
        report.fidelity(PivotFeature::Aggregations),
        Some(PivotFidelity::Modelled)
    );
    assert_eq!(
        report.fidelity(PivotFeature::CacheDefinition),
        Some(PivotFidelity::Passthrough)
    );
    assert!(report.fidelity(PivotFeature::CacheRecords).is_none());
    assert!(!report.is_degraded());
    assert!(report.has_passthrough());
    assert_eq!(report.badge(), "pivots:partial");
}

#[test]
fn passthrough_features_are_named_only_when_the_xml_proves_them() {
    let mut rich = pivot();
    rich.source.grouped = true;
    rich.parts[0].xml = concat!(
        r#"<pivotTableDefinition name="PivotTable1" cacheId="7">"#,
        r#"<location ref="A3:C10"/>"#,
        r#"<pivotField axis="axisRow" defaultSubtotal="0" sortType="ascending"/>"#,
        r#"<calculatedField name="Margin" formula="Amount*0.3"/>"#,
        r#"<pivotTableStyleInfo name="PivotStyleLight16"/>"#,
        r#"</pivotTableDefinition>"#
    )
    .to_string();
    let report = report_of(vec![rich]);
    for feature in [
        PivotFeature::CalculatedFields,
        PivotFeature::Grouping,
        PivotFeature::SortState,
        PivotFeature::Subtotals,
        PivotFeature::LayoutStyles,
    ] {
        assert_eq!(
            report.fidelity(feature),
            Some(PivotFidelity::Passthrough),
            "{} must be named as passthrough",
            feature.as_str()
        );
    }
    // No marker, no claim.
    assert!(report.fidelity(PivotFeature::LabelFilters).is_none());
    let plain = report_of(vec![pivot()]);
    assert!(plain.fidelity(PivotFeature::Grouping).is_none());
    assert_eq!(report.badge(), "pivots:partial");
    assert!(report
        .summary()
        .contains("passthrough=[cache_definition=1,grouping=1"));
}

#[test]
fn a_dangling_source_is_reported_not_dropped() {
    let mut dangling = pivot();
    dangling.source.sheet = Some("Gone".to_string());
    dangling.source.range = None;
    dangling.source.status = PivotSourceStatus::MissingSheet;

    let report = report_of(vec![dangling]);
    assert!(report.is_degraded());
    assert_eq!(
        report.fidelity(PivotFeature::SourceRange),
        Some(PivotFidelity::Missing)
    );
    assert_eq!(report.badge(), "pivots:degraded");
    assert_eq!(report.warnings.len(), 1);
    assert!(
        report.warnings[0].contains("PivotTable1"),
        "{:?}",
        report.warnings
    );
    assert!(
        report.warnings[0].contains("missing_sheet"),
        "{:?}",
        report.warnings
    );
}

#[test]
fn an_external_source_is_passthrough_not_missing() {
    let mut external = pivot();
    external.source.status = PivotSourceStatus::External;
    external.source.sheet = None;
    external.source.range = None;
    let report = report_of(vec![external]);
    assert!(!report.is_degraded());
    assert_eq!(
        report.fidelity(PivotFeature::SourceRange),
        Some(PivotFidelity::Passthrough)
    );
}

#[test]
fn the_feature_catalogue_marks_what_the_model_owns() {
    for feature in [
        PivotFeature::Definition,
        PivotFeature::SourceRange,
        PivotFeature::Location,
        PivotFeature::RowFields,
        PivotFeature::ColumnFields,
        PivotFeature::PageFields,
        PivotFeature::DataFields,
        PivotFeature::Aggregations,
    ] {
        assert!(feature.is_modelled(), "{} is modelled", feature.as_str());
    }
    for feature in [
        PivotFeature::CacheDefinition,
        PivotFeature::CacheRecords,
        PivotFeature::CalculatedFields,
        PivotFeature::Grouping,
        PivotFeature::LabelFilters,
        PivotFeature::SortState,
        PivotFeature::Subtotals,
        PivotFeature::LayoutStyles,
    ] {
        assert!(!feature.is_modelled(), "{} is bytes-only", feature.as_str());
    }
    assert_eq!(PivotAxis::Row.as_str(), "row");
    assert_eq!(PivotFidelity::Passthrough.as_str(), "passthrough");
}

#[test]
fn the_report_round_trips_through_json() {
    let report = report_of(vec![pivot()]);
    let encoded = serde_json::to_string(&report).expect("serialize");
    let decoded: PivotReport = serde_json::from_str(&encoded).expect("deserialize");
    assert_eq!(decoded, report);
    assert!(encoded.contains("\"source_range\""));
    assert!(encoded.contains("\"aggregations\""));
}

#[test]
fn a_plain_modelled_workbook_gets_the_modelled_badge() {
    let mut simple = pivot();
    simple.source.cache_definition = false;
    simple.parts[0].xml =
        r#"<pivotTableDefinition name="PivotTable1"><location ref="A3:C10"/></pivotTableDefinition>"#
            .to_string();
    let report = report_of(vec![simple]);
    assert_eq!(report.badge(), "pivots:modelled");
    assert!(!report.has_passthrough());
    assert!(!report.is_degraded());
}
