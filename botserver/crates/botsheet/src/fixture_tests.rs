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
