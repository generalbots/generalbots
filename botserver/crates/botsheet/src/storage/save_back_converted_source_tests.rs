//! #4690 — non-OOXML Drive sources (`ods`, `xls`, `xlsb`) must save to the
//! exact converted `.gbsheet.xlsx` sibling, report that honestly in
//! `source_update`, and leave the original source bytes untouched.

#![cfg(feature = "xlsx")]

use super::save_back::{DurableSaveBack, PublicLinks};
use crate::auth::SheetUser;
use crate::handlers::crud::handle_save_sheet;
use crate::handlers::save_status::handle_save_status;
use axum::extract::{Extension, Query, State};
use axum::Json;
use botsheet_core::engine::value::CellValue;
use botsheet_core::sessions::SessionStore;
use botsheet_core::state::{DriveOps, SaveBackPolicy, SheetSaveHook, SheetState};
use botsheet_core::types::{CellData, LoadQuery, SaveRequest, Spreadsheet, Worksheet};
use std::collections::HashMap;
use std::io::{Cursor, Write};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

const OWNER: &str = "alice";
const ID: &str = "s1";

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    match mutex.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

#[derive(Default)]
struct TestDrive {
    objects: Mutex<HashMap<String, Vec<u8>>>,
    puts: Mutex<Vec<String>>,
}

impl TestDrive {
    fn seed(&self, key: &str, bytes: &[u8]) {
        lock(&self.objects).insert(key.to_string(), bytes.to_vec());
    }

    fn bytes(&self, key: &str) -> Option<Vec<u8>> {
        lock(&self.objects).get(key).cloned()
    }

    fn puts_of(&self, key: &str) -> usize {
        lock(&self.puts).iter().filter(|seen| *seen == key).count()
    }
}

#[async_trait::async_trait]
impl DriveOps for TestDrive {
    async fn put_object(
        &self,
        _bucket: &str,
        key: &str,
        body: Vec<u8>,
        _content_type: &str,
    ) -> Result<(), String> {
        lock(&self.puts).push(key.to_string());
        lock(&self.objects).insert(key.to_string(), body);
        Ok(())
    }

    async fn get_object(&self, _bucket: &str, key: &str) -> Result<Vec<u8>, String> {
        self.bytes(key)
            .ok_or_else(|| format!("404 no such object {key}"))
    }

    async fn list_objects(&self, _bucket: &str, prefix: &str) -> Result<Vec<String>, String> {
        let mut keys: Vec<String> = lock(&self.objects)
            .keys()
            .filter(|key| key.starts_with(prefix))
            .cloned()
            .collect();
        keys.sort();
        Ok(keys)
    }

    async fn delete_object(&self, _bucket: &str, key: &str) -> Result<(), String> {
        lock(&self.objects).remove(key);
        Ok(())
    }
}

/// Public-link revocation needs the database; this path is not under test.
struct NoopLinks;

impl PublicLinks for NoopLinks {
    fn revoke(&self, _bucket: &str, _key: &str) -> Result<(), String> {
        Ok(())
    }
}

fn fast_policy() -> SaveBackPolicy {
    SaveBackPolicy {
        max_attempts: 2,
        base_delay_ms: 1,
        max_delay_ms: 2,
        attempt_timeout: Duration::from_millis(500),
    }
}

fn alice() -> SheetUser {
    SheetUser::verified(OWNER, "Alice")
}

fn worksheet(value: &str) -> Worksheet {
    let mut worksheet = Worksheet {
        name: "Sheet1".to_string(),
        ..Worksheet::default()
    };
    worksheet.data.insert(
        "0,0".to_string(),
        CellData {
            value: Some(value.to_string()),
            typed: Some(CellValue::Text(value.to_string())),
            ..CellData::default()
        },
    );
    worksheet
}

fn workbook(source_path: &str, source_bytes: &[u8]) -> Spreadsheet {
    let mut sheet = crate::storage::create_new_spreadsheet(OWNER);
    sheet.id = ID.to_string();
    sheet.name = "Budget".to_string();
    sheet.source_bucket = Some("gbo".to_string());
    sheet.source_path = Some(source_path.to_string());
    sheet.source_bytes = Some(source_bytes.to_vec());
    sheet.worksheets = vec![worksheet("before")];
    sheet
}

fn zip_with(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut buffer = Cursor::new(Vec::new());
    {
        let mut writer = zip::ZipWriter::new(&mut buffer);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        for (name, data) in entries {
            writer.start_file(*name, options).expect("entry");
            writer.write_all(data).expect("write");
        }
        writer.finish().expect("finish");
    }
    buffer.into_inner()
}

fn source_fixture(ext: &str) -> Vec<u8> {
    match ext {
        "ods" => zip_with(&[
            (
                "mimetype",
                b"application/vnd.oasis.opendocument.spreadsheet",
            ),
            ("content.xml", b"<office:document-content/>"),
        ]),
        "xls" => include_bytes!("import_binary/fixtures/styles.xls").to_vec(),
        "xlsb" => zip_with(&[
            ("[Content_Types].xml", b"<Types/>"),
            ("xl/workbook.bin", b"binary workbook"),
        ]),
        _ => unreachable!("unsupported fixture extension {ext}"),
    }
}

#[tokio::test(flavor = "current_thread")]
async fn non_ooxml_sources_report_the_exact_converted_sibling_and_keep_source_bytes() {
    for ext in ["ods", "xls", "xlsb"] {
        let source_bytes = source_fixture(ext);
        let source_path = format!("users/{OWNER}/drive/budget.{ext}");
        let sibling = format!("users/{OWNER}/drive/budget.gbsheet.xlsx");
        let working_copy = format!("users/{OWNER}/sheets/{ID}.json");
        let drive = Arc::new(TestDrive::default());
        let sheet = workbook(&source_path, &source_bytes);
        drive.seed(&source_path, &source_bytes);
        drive.seed(
            &working_copy,
            &serde_json::to_vec(&sheet).expect("workbook json"),
        );
        let drive_ops: Arc<dyn DriveOps> = drive.clone();
        let writer = Arc::new(DurableSaveBack::with_parts(
            drive_ops,
            fast_policy(),
            Arc::new(NoopLinks),
        ));
        let hook: SheetSaveHook = writer.clone();
        let state = Arc::new(SheetState {
            drive: Some(drive.clone()),
            on_save: Some(hook),
            sessions: SessionStore::default(),
            metrics_collector: Arc::new(botcore::shared::analytics::MetricsCollector::new()),
        });

        let reply = handle_save_sheet(
            State(state.clone()),
            Some(Extension(alice())),
            Json(SaveRequest {
                id: Some(ID.to_string()),
                name: Some("Budget".to_string()),
                worksheets: vec![worksheet("after")],
                action: None,
            }),
        )
        .await
        .unwrap_or_else(|(status, body)| panic!("{ext} save failed: {status} {body:?}"))
        .0;

        assert_eq!(reply["success"], true, "{ext}");
        assert_eq!(reply["source_update"]["state"], "saved_sibling", "{ext}");
        assert_eq!(reply["source_update"]["source_updated"], false, "{ext}");
        assert_eq!(
            reply["source_update"]["converted_sibling"], sibling,
            "{ext}: must name the exact converted sibling"
        );
        assert_eq!(reply["source_update"]["destination"], sibling, "{ext}");
        assert_eq!(reply["source_update"]["retry"], serde_json::Value::Null, "{ext}");
        let message = reply["message"].as_str().expect("save message");
        assert!(
            message.contains(&format!("Saved as {sibling}")),
            "{ext}: {message}"
        );
        assert!(message.contains("left untouched"), "{ext}: {message}");
        assert_eq!(reply["write_back"]["state"], "ok", "{ext}");
        assert_eq!(reply["write_back"]["in_place"], false, "{ext}");

        assert_eq!(
            drive.bytes(&source_path).as_deref(),
            Some(source_bytes.as_slice()),
            "{ext}: original source bytes must stay untouched"
        );
        assert_eq!(
            drive.puts_of(&source_path),
            0,
            "{ext}: the source file must never be written"
        );
        assert_eq!(
            drive.puts_of(&sibling),
            1,
            "{ext}: the sibling is written exactly once"
        );
        let written = drive.bytes(&sibling).expect("converted sibling bytes");
        assert!(
            crate::storage::xlsx_source::is_ooxml_package(&written),
            "{ext}: sibling must be an OOXML workbook"
        );

        let status = handle_save_status(
            State(state.clone()),
            Some(Extension(alice())),
            Query(LoadQuery {
                id: Some(ID.to_string()),
            }),
        )
        .await
        .expect("save-status succeeds")
        .0;
        assert_eq!(
            status["source_update"]["state"], "saved_sibling",
            "{ext} status"
        );
        assert_eq!(
            status["source_update"]["source_updated"], false,
            "{ext} status"
        );
        assert_eq!(
            status["source_update"]["converted_sibling"], sibling,
            "{ext} status"
        );
    }
}
