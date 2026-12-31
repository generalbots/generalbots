use crate::fixture::{build_fixture, ensure_q3_sales_fixture, FIXTURE_NAME};
use crate::state::{DriveOps, SheetState};
use crate::types::Spreadsheet;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct MemoryDrive {
    objects: Mutex<HashMap<(String, String), Vec<u8>>>,
}

impl MemoryDrive {
    fn object_count(&self) -> usize {
        self.objects.lock().map(|guard| guard.len()).unwrap_or(0)
    }
}

#[async_trait::async_trait]
impl DriveOps for MemoryDrive {
    async fn put_object(
        &self,
        bucket: &str,
        key: &str,
        body: Vec<u8>,
        _content_type: &str,
    ) -> Result<(), String> {
        let mut guard = self
            .objects
            .lock()
            .map_err(|_| "memory drive poisoned".to_string())?;
        guard.insert((bucket.to_string(), key.to_string()), body);
        Ok(())
    }

    async fn get_object(&self, bucket: &str, key: &str) -> Result<Vec<u8>, String> {
        let guard = self
            .objects
            .lock()
            .map_err(|_| "memory drive poisoned".to_string())?;
        guard
            .get(&(bucket.to_string(), key.to_string()))
            .cloned()
            .ok_or_else(|| "NoSuchKey".to_string())
    }

    async fn list_objects(&self, bucket: &str, prefix: &str) -> Result<Vec<String>, String> {
        let guard = self
            .objects
            .lock()
            .map_err(|_| "memory drive poisoned".to_string())?;
        let mut keys: Vec<String> = guard
            .keys()
            .filter(|(object_bucket, key)| object_bucket == bucket && key.starts_with(prefix))
            .map(|(_, key)| key.clone())
            .collect();
        keys.sort();
        Ok(keys)
    }

    async fn delete_object(&self, bucket: &str, key: &str) -> Result<(), String> {
        let mut guard = self
            .objects
            .lock()
            .map_err(|_| "memory drive poisoned".to_string())?;
        guard.remove(&(bucket.to_string(), key.to_string()));
        Ok(())
    }
}

#[test]
fn q3_sales_fixture_is_valid_and_deterministic() -> Result<(), String> {
    let first = build_fixture("user-4774", "en")?;
    let second = build_fixture("user-4774", "en")?;
    assert_eq!(first.id, second.id, "workbook id must be deterministic");
    assert_eq!(first.name, FIXTURE_NAME);
    assert_eq!(first.owner_id, "user-4774");
    assert_eq!(first.worksheets.len(), 2);
    assert_eq!(first.worksheets[0].name, "Summary");
    assert_eq!(first.worksheets[1].name, "Details");

    let summary = &first.worksheets[0];
    assert_eq!(summary.autofilter.as_deref(), Some("A1:F5"));
    assert_eq!(summary.tables.as_ref().map(Vec::len), Some(1));
    assert_eq!(summary.filters.as_ref().map(HashMap::len), Some(1));
    assert_eq!(summary.validations.as_ref().map(HashMap::len), Some(3));
    assert_eq!(summary.charts.as_ref().map(Vec::len), Some(1));

    let cell = |sheet: &crate::types::Worksheet, key: &str| {
        sheet
            .data
            .get(key)
            .and_then(|cell| cell.value.clone())
            .unwrap_or_default()
    };
    assert_eq!(cell(summary, "4,2"), "36000", "SUM formula cached value");
    assert_eq!(
        summary.data.get("4,2").and_then(|c| c.formula.clone()),
        Some("=SUM(C2:C4)".to_string())
    );
    assert_eq!(cell(summary, "4,3"), "32000");
    assert_eq!(cell(summary, "5,3"), "10666.666666667", "AVERAGE value");
    let details = &first.worksheets[1];
    assert_eq!(cell(details, "7,4"), "21800");
    assert_eq!(cell(details, "8,4"), "3633.333333333");

    let chart = summary
        .charts
        .as_ref()
        .and_then(|charts| charts.first())
        .ok_or_else(|| "fixture chart missing".to_string())?;
    assert_eq!(chart.title, "Q3 Sales by Month");
    assert_eq!(chart.data_range, "C1:C4");
    assert_eq!(
        chart.labels.iter().map(String::as_str).collect::<Vec<_>>(),
        vec!["Jul", "Aug", "Sep"]
    );
    assert_eq!(
        chart.datasets.first().map(|dataset| dataset.data.clone()),
        Some(vec![12000.0, 15000.0, 9000.0])
    );

    let validation = summary
        .validations
        .as_ref()
        .and_then(|rules| rules.get("1,5"))
        .ok_or_else(|| "fixture validation missing".to_string())?;
    assert_eq!(
        validation.allowed_values.clone(),
        Some(vec!["Won".to_string(), "Open".to_string(), "At risk".to_string()])
    );
    assert_eq!(
        validation.error_message.clone(),
        Some("Choose Won, Open or At risk".to_string())
    );

    let first_json = serde_json::to_string(&first).map_err(|error| error.to_string())?;
    let second_json = serde_json::to_string(&second).map_err(|error| error.to_string())?;
    assert_eq!(first_json, second_json, "serialized fixture must be byte-stable");
    Ok(())
}

#[test]
fn q3_sales_fixture_localizes_copy_and_keeps_formulas() -> Result<(), String> {
    let english = build_fixture("user-4774", "en")?;
    let portuguese = build_fixture("user-4774", "pt-BR")?;
    assert_eq!(english.id, portuguese.id, "locale never changes the workbook id");
    assert_eq!(portuguese.name, FIXTURE_NAME);
    assert_eq!(portuguese.worksheets[0].name, "Resumo");
    assert_eq!(
        portuguese.worksheets[0]
            .data
            .get("0,2")
            .and_then(|cell| cell.value.clone()),
        Some("Receita".to_string())
    );
    assert_eq!(
        portuguese.worksheets[0]
            .data
            .get("4,2")
            .and_then(|cell| cell.formula.clone()),
        Some("=SUM(C2:C4)".to_string())
    );
    let validation = portuguese.worksheets[0]
        .validations
        .as_ref()
        .and_then(|rules| rules.get("1,5"))
        .ok_or_else(|| "localized validation missing".to_string())?;
    assert_eq!(
        validation.error_message.clone(),
        Some("Escolha Ganho, Em aberto ou Em risco".to_string())
    );
    let chart = portuguese.worksheets[0]
        .charts
        .as_ref()
        .and_then(|charts| charts.first())
        .ok_or_else(|| "localized chart missing".to_string())?;
    assert_eq!(chart.title, "Vendas do 3º trimestre por mês");
    Ok(())
}

#[cfg(feature = "xlsx")]
#[test]
fn botsampledocs_xlsx_fixture_remains_importable() -> Result<(), String> {
    // Reuse the committed XLSX fixture instead of inventing a new binary.
    const BOTSAMPLEDOCS_XLSX: &[u8] =
        include_bytes!("../../../../botsampledocs/cases/XLSX-CLOSE-01.xlsx");
    let worksheets =
        crate::storage::import::parse_xlsx_to_worksheets(BOTSAMPLEDOCS_XLSX, "xlsx")?;
    assert!(
        !worksheets.is_empty(),
        "botsampledocs XLSX fixture must import at least one worksheet"
    );
    Ok(())
}

/// #4245 XLSX-CLOSE-01 — the pinned combined fixture imports ROUND/defined-name/
/// VLOOKUP formulas, saves no-edit byte-identically, and a B7 +1 edit reconciles
/// shared formula, cross-sheet total, chart cache and shared pivot cache records.
#[cfg(feature = "xlsx")]
#[test]
fn xlsx_close_01_formula_and_pivot_round_trip_uses_the_preserve_path() -> Result<(), String> {
    use botsheet_core::engine::value::CellValue;
    const SOURCE: &[u8] = include_bytes!("../../../../botsampledocs/cases/XLSX-CLOSE-01.xlsx");
    let mut sheet = crate::storage::import_spreadsheet_bytes(SOURCE, "XLSX-CLOSE-01.xlsx", "owner")?;

    let sheet_cell = |sheet: &crate::types::Spreadsheet, name: &str, key: &str| {
        sheet
            .worksheets
            .iter()
            .find(|worksheet| worksheet.name == name)
            .and_then(|worksheet| worksheet.data.get(key))
            .cloned()
            .unwrap_or_else(|| panic!("missing {name}!{key}"))
    };
    let c7 = sheet_cell(&sheet, "Transactions", "6,2");
    assert_eq!(c7.formula.as_deref(), Some("=ROUND(B7*4,0)"));
    assert_eq!(c7.value.as_deref(), Some("480"), "C7 must evaluate ROUND(B7*4,0)");
    assert_eq!(c7.typed, Some(CellValue::Number(480.0)));
    assert_eq!(
        sheet_cell(&sheet, "Transactions", "7,2").value.as_deref(),
        Some("520"),
        "shared-formula follower C8 must evaluate its translated ROUND"
    );
    assert_eq!(sheet_cell(&sheet, "Summary", "4,1").value.as_deref(), Some("10"));
    assert_eq!(
        sheet_cell(&sheet, "Summary", "2,1").value.as_deref(),
        Some("0.15"),
        "an authored cache for an unsupported defined-name formula must survive import"
    );

    let no_edit = crate::storage::produce_xlsx(&sheet)?;
    assert_eq!(no_edit.plan, crate::storage::XlsxPlan::Preserve);
    assert_eq!(no_edit.bytes, SOURCE, "no-edit save must stay byte-identical");

    let tx_index = sheet
        .worksheets
        .iter()
        .position(|worksheet| worksheet.name == "Transactions")
        .ok_or("missing Transactions sheet")?;
    let b7 = sheet.worksheets[tx_index]
        .data
        .get_mut("6,1")
        .ok_or("missing Transactions!B7")?;
    b7.value = Some("121".to_string());
    b7.typed = Some(CellValue::Number(121.0));
    b7.formula = None;
    botsheet_core::recalc::recalculate_workbook(&mut sheet.worksheets);
    assert_eq!(
        sheet_cell(&sheet, "Transactions", "6,2").value.as_deref(),
        Some("484")
    );
    assert_eq!(sheet_cell(&sheet, "Summary", "3,1").value.as_deref(), Some("121"));

    let produced = crate::storage::produce_xlsx(&sheet)?;
    assert_eq!(produced.plan, crate::storage::XlsxPlan::Preserve);
    let parts = crate::storage::xlsx_zip_preserve::read_entries(&produced.bytes)?;
    let part = |name: &str| -> Result<String, String> {
        parts
            .iter()
            .find(|(entry, _)| entry == name)
            .map(|(_, data)| String::from_utf8_lossy(data).into_owned())
            .ok_or_else(|| format!("missing part {name}"))
    };
    let sheet1 = part("xl/worksheets/sheet1.xml")?;
    assert!(sheet1.contains(r#"<c r="B7"><v>121</v></c>"#), "{sheet1}");
    assert!(
        sheet1.contains(r#"<f t="shared" ref="C7:C10" si="0">ROUND(B7*4,0)</f><v>484</v>"#),
        "{sheet1}"
    );
    let sheet3 = part("xl/worksheets/sheet3.xml")?;
    assert!(sheet3.contains(r#"<c r="B4"><f>Transactions!B7</f><v>121</v></c>"#), "{sheet3}");
    assert!(sheet3.contains(r#"<c r="B3"><f>TaxRate*1</f><v>0.15</v></c>"#), "{sheet3}");
    let records = part("xl/pivotCache/pivotCacheRecords1.xml")?;
    assert!(
        records.contains(r#"<r><x v="5"/><n v="121"/><n v="484"/><n v="2024"/><x v="0"/></r>"#),
        "{records}"
    );
    let chart = part("xl/charts/chart1.xml")?;
    assert!(chart.contains(r#"<c:f>Transactions!$B$7:$B$8</c:f>"#), "{chart}");
    assert!(chart.contains(r#"<c:pt idx="0"><c:v>121</c:v></c:pt>"#), "{chart}");
    assert!(parts.iter().any(|(name, _)| name == "xl/embeddings/Microsoft_Excel_Worksheet1.xlsx"));
    assert!(parts.iter().any(|(name, _)| name == "xl/chartsheets/sheet1.xml"));
    assert!(parts.iter().any(|(name, _)| name == "xl/pivotTables/pivotTable2.xml"));
    Ok(())
}

#[tokio::test]
async fn ensure_fixture_is_idempotent_and_user_scoped() -> Result<(), String> {
    let drive = Arc::new(MemoryDrive::default());
    let state = SheetState::new(Some(drive.clone()));

    let first = ensure_q3_sales_fixture(&state, "alice", "en").await?;
    assert!(first.created);
    assert_eq!(first.worksheets, 2);
    assert_eq!(first.charts, 1);
    assert_eq!(first.validations, 3);
    assert_eq!(first.tables, 1);
    assert_eq!(drive.object_count(), 2, "workbook JSON + listing sidecar");

    let second = ensure_q3_sales_fixture(&state, "alice", "en").await?;
    assert!(!second.created, "rerun must not recreate or duplicate");
    assert_eq!(second.id, first.id);
    assert_eq!(drive.object_count(), 2);

    let other = ensure_q3_sales_fixture(&state, "bob", "en").await?;
    assert!(other.created);
    assert_ne!(other.id, first.id, "branch/user scoping keeps ids distinct");
    assert_eq!(drive.object_count(), 4);

    let stored = drive
        .get_object("gbo", &format!("users/alice/sheets/{}.json", first.id))
        .await?;
    let parsed: Spreadsheet = serde_json::from_slice(&stored).map_err(|error| error.to_string())?;
    assert_eq!(parsed.owner_id, "alice");
    assert_eq!(parsed.name, FIXTURE_NAME);
    assert_eq!(parsed.worksheets.len(), 2);
    Ok(())
}
