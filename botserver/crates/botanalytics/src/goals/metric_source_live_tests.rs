//! Offline tests for the live `sheet` and `api_command` sources (#3216).
//!
//! The provider is mocked: selectors, numeric coercion, sheet document reading,
//! the success path and the failure path are exercised without Drive, a command
//! catalog or a database.

use super::metric_source::SourceError;
use super::metric_source::SourceKind;
use super::metric_source_live::{
    resolve_live_source, resolve_with_provider, ApiCommandRequest, LiveSourceProvider,
    SheetSourceRequest,
};
use super::metric_source_selector::{
    numeric_from_json, parse_api_command_selector, parse_sheet_selector, read_sheet_selector,
    CellRange,
};
use async_trait::async_trait;
use uuid::Uuid;

fn workbook() -> serde_json::Value {
    serde_json::json!({
        "name": "KPI",
        "worksheets": [{
            "name": "Sheet1",
            "data": {
                "0,0": { "value": "Month" },
                "0,1": { "value": "MRR" },
                "1,0": { "value": "Jan" },
                "1,1": { "value": "40" },
                "2,0": { "value": "Feb" },
                "2,1": { "value": "2.5" },
                "3,1": { "value": "#N/A" },
                "4,1": { "value": "0", "typed": { "t": "number", "v": 7.5 } }
            }
        }]
    })
}

struct MockProvider {
    sheet: serde_json::Value,
    command: Result<serde_json::Value, SourceError>,
}

#[async_trait]
impl LiveSourceProvider for MockProvider {
    async fn load_sheet(
        &self,
        _request: SheetSourceRequest,
    ) -> Result<serde_json::Value, SourceError> {
        Ok(self.sheet.clone())
    }

    async fn run_command(
        &self,
        _request: ApiCommandRequest,
    ) -> Result<serde_json::Value, SourceError> {
        self.command.clone()
    }
}

fn provider(command: Result<serde_json::Value, SourceError>) -> MockProvider {
    MockProvider {
        sheet: workbook(),
        command,
    }
}

// ─── selector parsing ──────────────────────────────────────────────────────

#[test]
fn a_cell_selector_names_its_workbook() {
    let selector = parse_sheet_selector("sheet-id!B2");
    assert_eq!(
        selector.map(|selector| (selector.workbook, selector.worksheet, selector.range)),
        Ok((
            "sheet-id".to_string(),
            None,
            CellRange {
                start_row: 1,
                start_col: 1,
                end_row: 1,
                end_col: 1,
            }
        ))
    );
    let named = parse_sheet_selector("users/u/sheets/id.json#Q4!A1:B3");
    assert_eq!(
        named.map(|selector| (selector.workbook, selector.worksheet, selector.range)),
        Ok((
            "users/u/sheets/id.json".to_string(),
            Some("Q4".to_string()),
            CellRange {
                start_row: 0,
                start_col: 0,
                end_row: 2,
                end_col: 1,
            }
        ))
    );
}

#[test]
fn whole_columns_and_rows_are_bounded_ranges() {
    let column = parse_sheet_selector("id!B:B").map(|selector| selector.range);
    assert_eq!(
        column,
        Ok(CellRange {
            start_row: 0,
            start_col: 1,
            end_row: u32::MAX,
            end_col: 1,
        })
    );
    let row = parse_sheet_selector("id!2:2").map(|selector| selector.range);
    assert_eq!(
        row,
        Ok(CellRange {
            start_row: 1,
            start_col: 0,
            end_row: 1,
            end_col: u32::MAX,
        })
    );
}

#[test]
fn malformed_selectors_are_refused() {
    for raw in [
        "", "A1", "id!", "!A1", "id#!A1", "id!A0", "id!A1:2", "id!A1:B2:C3",
    ] {
        assert_eq!(
            parse_sheet_selector(raw).map(|_| ()),
            Err(SourceError::InvalidSelector),
            "selector: {raw}"
        );
    }
    assert_eq!(
        parse_sheet_selector("id!A1 token=abc").map(|_| ()),
        Err(SourceError::InlineSecret)
    );
}

#[test]
fn a_command_expression_carries_optional_json_params() {
    let bare = parse_api_command_selector("drive.list");
    assert_eq!(
        bare.map(|selector| (selector.command, selector.params)),
        Ok(("drive.list".to_string(), serde_json::json!({})))
    );
    let with_params = parse_api_command_selector("service.tax {\"value\":\"1000\"}");
    assert_eq!(
        with_params.map(|selector| (selector.command, selector.params)),
        Ok((
            "service.tax".to_string(),
            serde_json::json!({ "value": "1000" })
        ))
    );
    assert_eq!(
        parse_api_command_selector("service.tax [1,2]").map(|_| ()),
        Err(SourceError::InvalidSelector)
    );
    assert_eq!(
        parse_api_command_selector("bad name {\"a\":1}").map(|_| ()),
        Err(SourceError::InvalidSelector)
    );
}

// ─── sheet document reading ────────────────────────────────────────────────

#[test]
fn a_range_sums_its_numeric_cells_and_skips_text_and_errors() {
    let document = workbook();
    let selector = parse_sheet_selector("id!B2:B5");
    let selector = match selector {
        Ok(selector) => selector,
        Err(error) => panic!("selector must parse: {error:?}"),
    };
    assert_eq!(read_sheet_selector(&document, &selector), Ok(50.0));
}

#[test]
fn a_typed_number_wins_over_its_display_string() {
    let document = workbook();
    let selector = parse_sheet_selector("id!B5");
    let selector = match selector {
        Ok(selector) => selector,
        Err(error) => panic!("selector must parse: {error:?}"),
    };
    assert_eq!(read_sheet_selector(&document, &selector), Ok(7.5));
}

#[test]
fn a_single_cell_must_be_numeric() {
    let document = workbook();
    let numeric = parse_sheet_selector("id!B2");
    let numeric = match numeric {
        Ok(selector) => selector,
        Err(error) => panic!("selector must parse: {error:?}"),
    };
    assert_eq!(read_sheet_selector(&document, &numeric), Ok(40.0));

    let header = parse_sheet_selector("id!A1");
    let header = match header {
        Ok(selector) => selector,
        Err(error) => panic!("selector must parse: {error:?}"),
    };
    assert_eq!(
        read_sheet_selector(&document, &header),
        Err(SourceError::NotNumeric)
    );

    let missing = parse_sheet_selector("id!Z99");
    let missing = match missing {
        Ok(selector) => selector,
        Err(error) => panic!("selector must parse: {error:?}"),
    };
    assert_eq!(
        read_sheet_selector(&document, &missing),
        Err(SourceError::NoRows)
    );
}

#[test]
fn an_unreadable_document_is_refused() {
    let selector = parse_sheet_selector("id!A1");
    let selector = match selector {
        Ok(selector) => selector,
        Err(error) => panic!("selector must parse: {error:?}"),
    };
    assert_eq!(
        read_sheet_selector(&serde_json::json!({}), &selector),
        Err(SourceError::SheetUnreadable)
    );
}

// ─── command answers ───────────────────────────────────────────────────────

#[test]
fn the_command_number_is_taken_from_the_answer() {
    assert_eq!(numeric_from_json(&serde_json::json!(42)), Ok(42.0));
    assert_eq!(numeric_from_json(&serde_json::json!("42.5")), Ok(42.5));
    assert_eq!(numeric_from_json(&serde_json::json!(true)), Ok(1.0));
    assert_eq!(
        numeric_from_json(&serde_json::json!({ "count": 7 })),
        Ok(7.0)
    );
    assert_eq!(
        numeric_from_json(&serde_json::json!({
            "breakdown": { "total_taxes": "163.30" },
            "rate_source": "default"
        })),
        Ok(163.3)
    );
    assert_eq!(
        numeric_from_json(&serde_json::json!({ "only": 3 })),
        Ok(3.0)
    );
    assert_eq!(
        numeric_from_json(&serde_json::json!({ "a": 1, "b": 2 })),
        Err(SourceError::NotNumeric)
    );
    assert_eq!(
        numeric_from_json(&serde_json::json!(null)),
        Err(SourceError::NoRows)
    );
}

// ─── end-to-end resolution (mocked host) ───────────────────────────────────

#[tokio::test]
async fn a_sheet_source_resolves_through_the_provider() {
    let provider = provider(Ok(serde_json::json!(0)));
    let result = resolve_with_provider(
        &provider,
        SourceKind::Sheet,
        Some("sheet-id!B2"),
        Uuid::nil(),
        Uuid::nil(),
        Uuid::nil(),
    )
    .await;
    assert_eq!(result, Ok(40.0));
}

#[tokio::test]
async fn a_sheet_failure_is_a_typed_error_not_a_panic() {
    struct Failing;
    #[async_trait]
    impl LiveSourceProvider for Failing {
        async fn load_sheet(
            &self,
            _request: SheetSourceRequest,
        ) -> Result<serde_json::Value, SourceError> {
            Err(SourceError::SheetUnreadable)
        }
        async fn run_command(
            &self,
            _request: ApiCommandRequest,
        ) -> Result<serde_json::Value, SourceError> {
            Err(SourceError::CommandFailed)
        }
    }
    let result = resolve_with_provider(
        &Failing,
        SourceKind::Sheet,
        Some("sheet-id!B2"),
        Uuid::nil(),
        Uuid::nil(),
        Uuid::nil(),
    )
    .await;
    assert_eq!(result, Err(SourceError::SheetUnreadable));
}

#[tokio::test]
async fn an_api_command_source_takes_the_numeric_result() {
    let provider = provider(Ok(serde_json::json!({
        "breakdown": { "total_taxes": "163.30" }
    })));
    let result = resolve_with_provider(
        &provider,
        SourceKind::ApiCommand,
        Some("service.tax {\"value\":\"1000\"}"),
        Uuid::nil(),
        Uuid::nil(),
        Uuid::nil(),
    )
    .await;
    assert_eq!(result, Ok(163.3));
}

#[tokio::test]
async fn an_api_command_failure_is_a_typed_error() {
    let provider = provider(Err(SourceError::CommandFailed));
    let result = resolve_with_provider(
        &provider,
        SourceKind::ApiCommand,
        Some("service.tax {\"value\":\"1000\"}"),
        Uuid::nil(),
        Uuid::nil(),
        Uuid::nil(),
    )
    .await;
    assert_eq!(result, Err(SourceError::CommandFailed));
}

#[tokio::test]
async fn a_source_without_an_installed_provider_fails_cleanly() {
    let result = resolve_live_source(
        SourceKind::Sheet,
        Some("sheet-id!B2"),
        Uuid::nil(),
        Uuid::nil(),
        Uuid::nil(),
    )
    .await;
    assert_eq!(result, Err(SourceError::ProviderUnavailable));
}
