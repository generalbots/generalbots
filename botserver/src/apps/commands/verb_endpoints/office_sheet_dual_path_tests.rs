//! Q03 (#4720) — executable dual-path proof for Sheets: the chat/agent verb
//! (`sheet.cells.set` / `sheet.export`) and the direct editor routes share the
//! same server policy, publication, export and refusal contract.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use axum::body::{to_bytes, Body};
use axum::http::{HeaderMap, Method, Request, StatusCode};
use axum::Router;
use botsheet::auth::SheetUser;
use botsheet::handlers::create::build_spreadsheet;
use botsheet::state::{
    get_user_sheets_path, load_sheet_by_id, persist_sheet_to_drive, DriveOps, SheetState,
};
use botsheet::storage::import_spreadsheet_bytes;
use botsheet::types::{
    forget_enterprise_policy, set_enterprise_policy, EnterprisePolicy, ExportPolicy,
    ProtectionPolicy, ProtectionScope, Spreadsheet,
};
use serde_json::{json, Map, Value};
use tower::ServiceExt;

use crate::apps::commands::verb_endpoint;

const OWNER: &str = "u-alice";

#[derive(Default)]
struct MemoryDrive {
    objects: Mutex<HashMap<String, Vec<u8>>>,
}

impl MemoryDrive {
    fn bytes(&self, key: &str) -> Option<Vec<u8>> {
        match self.objects.lock() {
            Ok(objects) => objects.get(key).cloned(),
            Err(poisoned) => poisoned.into_inner().get(key).cloned(),
        }
    }

    fn snapshot(&self) -> HashMap<String, Vec<u8>> {
        match self.objects.lock() {
            Ok(objects) => objects.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        }
    }
}

#[async_trait::async_trait]
impl DriveOps for MemoryDrive {
    async fn put_object(
        &self,
        _bucket: &str,
        key: &str,
        body: Vec<u8>,
        _content_type: &str,
    ) -> Result<(), String> {
        let mut objects = match self.objects.lock() {
            Ok(objects) => objects,
            Err(poisoned) => poisoned.into_inner(),
        };
        objects.insert(key.to_string(), body);
        Ok(())
    }

    async fn get_object(&self, _bucket: &str, key: &str) -> Result<Vec<u8>, String> {
        self.bytes(key)
            .ok_or_else(|| format!("404 no such object {key}"))
    }

    async fn list_objects(&self, _bucket: &str, prefix: &str) -> Result<Vec<String>, String> {
        let snapshot = self.snapshot();
        let mut keys: Vec<String> = snapshot
            .into_keys()
            .filter(|key| key.starts_with(prefix))
            .collect();
        keys.sort();
        Ok(keys)
    }

    async fn delete_object(&self, _bucket: &str, key: &str) -> Result<(), String> {
        let mut objects = match self.objects.lock() {
            Ok(objects) => objects,
            Err(poisoned) => poisoned.into_inner(),
        };
        objects.remove(key);
        Ok(())
    }
}

fn state_with(drive: Arc<MemoryDrive>) -> Arc<SheetState> {
    let drive_ops: Arc<dyn DriveOps> = drive;
    Arc::new(SheetState::new(Some(drive_ops)))
}

fn app(state: Arc<SheetState>) -> Router {
    botsheet::routes::configure_sheet_routes().with_state(state)
}

fn request(method: &str, uri: &str, body: &Value) -> Request<Body> {
    let mut request = Request::builder()
        .method(Method::from_bytes(method.as_bytes()).expect("method"))
        .uri(uri)
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .expect("build request");
    request
        .extensions_mut()
        .insert(SheetUser::verified(OWNER, "Alice"));
    request
}

async fn response_parts(response: axum::response::Response) -> (StatusCode, HeaderMap, Vec<u8>) {
    let status = response.status();
    let headers = response.headers().clone();
    let bytes = to_bytes(response.into_body(), 16 * 1024 * 1024)
        .await
        .expect("response body")
        .to_vec();
    (status, headers, bytes)
}

fn header<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers.get(name).and_then(|value| value.to_str().ok())
}

fn fixture_sheet(id: &str) -> Spreadsheet {
    let mut sheet = build_spreadsheet(
        OWNER,
        Some("Q3 Plan"),
        Some(&json!([
            ["Item", "Qty", "Total"],
            ["Widget", "2", "=B2*2"]
        ])),
    )
    .expect("build workbook fixture");
    sheet.id = id.to_string();
    sheet
}

fn cell_at(sheet: &Spreadsheet, row: u32, col: u32) -> (Option<String>, Option<String>) {
    let Some(cell) = sheet
        .worksheets
        .first()
        .and_then(|worksheet| worksheet.data.get(&format!("{row},{col}")))
    else {
        return (None, None);
    };
    (cell.value.clone(), cell.formula.clone())
}

async fn seed_with_policy(id: &str, policy: EnterprisePolicy) -> (Arc<SheetState>, Arc<MemoryDrive>) {
    let drive = Arc::new(MemoryDrive::default());
    let state = state_with(Arc::clone(&drive));
    let sheet = fixture_sheet(id);
    set_enterprise_policy(id, policy);
    persist_sheet_to_drive(state.as_ref(), OWNER, &sheet)
        .await
        .expect("seed workbook with enterprise policy");
    forget_enterprise_policy(id);
    (state, drive)
}

fn mapped_params(
    binding: &crate::apps::commands::VerbEndpoint,
    params: Map<String, Value>,
) -> Value {
    Value::Object(binding.map_params(&params))
}

fn workbook_key(id: &str) -> String {
    format!("{}/{}.json", get_user_sheets_path(OWNER), id)
}

#[tokio::test]
async fn sheet_edit_verb_and_direct_route_publish_and_export_the_same_edit() {
    let id = format!("q03-sheet-{}", uuid::Uuid::new_v4());
    let (chat_state, chat_drive) = seed_with_policy(&id, EnterprisePolicy::default()).await;
    let (direct_state, direct_drive) = seed_with_policy(&id, EnterprisePolicy::default()).await;

    let binding = verb_endpoint("sheet.cells.set").expect("sheet.cells.set is bound");
    assert_eq!(binding.method, "POST");
    assert_eq!(binding.path, "/api/sheet/cells");
    let mut params = Map::new();
    params.insert("file_id".to_string(), json!(id.clone()));
    params.insert("range".to_string(), json!("B2"));
    params.insert("values".to_string(), json!([[5]]));
    let chat = app(chat_state)
        .oneshot(request(
            binding.method,
            binding.path,
            &mapped_params(binding, params),
        ))
        .await
        .expect("chat edit response");
    let direct = app(direct_state)
        .oneshot(request(
            "POST",
            "/api/sheet/cells",
            &json!({"sheet_id": id.clone(), "range": "B2", "values": [[5]]}),
        ))
        .await
        .expect("direct edit response");
    let (chat_status, _, chat_bytes) = response_parts(chat).await;
    let (direct_status, _, direct_bytes) = response_parts(direct).await;
    assert_eq!(chat_status, StatusCode::OK, "chat edit must be allowed");
    assert_eq!(direct_status, chat_status);
    let chat_body: Value = serde_json::from_slice(&chat_bytes).expect("chat JSON");
    let direct_body: Value = serde_json::from_slice(&direct_bytes).expect("direct JSON");
    assert_eq!(
        chat_body, direct_body,
        "chat and direct edit responses must match"
    );
    assert_eq!(chat_body["success"], Value::Bool(true));
    assert_eq!(chat_body["id"], json!(id.clone()));

    let key = workbook_key(&id);
    for (label, drive) in [("chat", &chat_drive), ("direct", &direct_drive)] {
        let bytes = drive
            .bytes(&key)
            .unwrap_or_else(|| panic!("{label} published workbook missing"));
        let published: Spreadsheet =
            serde_json::from_slice(&bytes).expect("published workbook JSON");
        assert_eq!(
            cell_at(&published, 1, 1),
            (Some("5".to_string()), None),
            "{label} published edit"
        );
        assert_eq!(
            cell_at(&published, 1, 2),
            (Some("10".to_string()), Some("=B2*2".to_string())),
            "{label} published recalculated formula"
        );
        let cold_state = state_with(Arc::clone(drive));
        let reopened = load_sheet_by_id(cold_state.as_ref(), OWNER, &id)
            .await
            .expect("cold reopen after chat/direct publication");
        assert_eq!(
            cell_at(&reopened, 1, 1),
            (Some("5".to_string()), None),
            "{label} cold reopen"
        );
        assert_eq!(
            cell_at(&reopened, 1, 2),
            (Some("10".to_string()), Some("=B2*2".to_string())),
            "{label} cold reopen formula"
        );
    }

    let export_binding = verb_endpoint("sheet.export").expect("sheet.export is bound");
    assert_eq!(export_binding.method, "POST");
    assert_eq!(export_binding.path, "/api/sheet/export");
    let mut export_params = Map::new();
    export_params.insert("file_id".to_string(), json!(id.clone()));
    export_params.insert("format".to_string(), json!("xlsx"));
    let chat_cold = state_with(Arc::clone(&chat_drive));
    let direct_cold = state_with(Arc::clone(&direct_drive));
    let chat_export = app(chat_cold)
        .oneshot(request(
            export_binding.method,
            export_binding.path,
            &mapped_params(export_binding, export_params),
        ))
        .await
        .expect("chat export response");
    let direct_export = app(direct_cold)
        .oneshot(request(
            "POST",
            "/api/sheet/export",
            &json!({"id": id.clone(), "format": "xlsx"}),
        ))
        .await
        .expect("direct export response");
    let (chat_status, chat_headers, chat_xlsx) = response_parts(chat_export).await;
    let (direct_status, direct_headers, direct_xlsx) = response_parts(direct_export).await;
    assert_eq!(chat_status, StatusCode::OK, "chat export must be allowed");
    assert_eq!(direct_status, chat_status);
    for name in [
        "content-type",
        "x-gb-xlsx-fidelity",
        "x-gb-xlsx-fidelity-reason",
        "x-gb-artifact-class",
        "x-gb-classification-level",
    ] {
        assert_eq!(
            header(&chat_headers, name),
            header(&direct_headers, name),
            "export header {name} differs"
        );
    }
    assert_eq!(
        header(&chat_headers, "content-type"),
        Some("application/vnd.openxmlformats-officedocument.spreadsheetml.sheet")
    );
    assert_eq!(
        header(&chat_headers, "x-gb-xlsx-fidelity"),
        Some("regenerated")
    );
    for (label, bytes) in [("chat", &chat_xlsx), ("direct", &direct_xlsx)] {
        let exported = import_spreadsheet_bytes(bytes, "export.xlsx", OWNER)
            .unwrap_or_else(|error| panic!("{label} fresh xlsx parser: {error}"));
        assert_eq!(
            cell_at(&exported, 1, 1),
            (Some("5".to_string()), None),
            "{label} exported edit"
        );
        assert_eq!(
            cell_at(&exported, 1, 2),
            (Some("10".to_string()), Some("=B2*2".to_string())),
            "{label} exported formula"
        );
    }
    forget_enterprise_policy(&id);
}

#[tokio::test]
async fn sheet_edit_verb_and_direct_route_refuse_protected_range_identically() {
    let id = format!("q03-sheet-protected-{}", uuid::Uuid::new_v4());
    let mut policy = EnterprisePolicy::default();
    policy.protection = ProtectionPolicy {
        scope: ProtectionScope::Range,
        target: "A1:B2".to_string(),
        locked: true,
        ..ProtectionPolicy::default()
    };
    let (chat_state, chat_drive) = seed_with_policy(&id, policy.clone()).await;
    let (direct_state, direct_drive) = seed_with_policy(&id, policy).await;
    let before_chat = chat_drive.snapshot();
    let before_direct = direct_drive.snapshot();

    let binding = verb_endpoint("sheet.cells.set").expect("sheet.cells.set is bound");
    let mut params = Map::new();
    params.insert("file_id".to_string(), json!(id.clone()));
    params.insert("range".to_string(), json!("A1:B2"));
    params.insert("values".to_string(), json!([["x", "y"], ["z", "w"]]));
    let chat = app(chat_state)
        .oneshot(request(
            binding.method,
            binding.path,
            &mapped_params(binding, params),
        ))
        .await
        .expect("chat refusal response");
    let direct = app(direct_state)
        .oneshot(request(
            "POST",
            "/api/sheet/cells",
            &json!({
                "sheet_id": id.clone(),
                "range": "A1:B2",
                "values": [["x", "y"], ["z", "w"]]
            }),
        ))
        .await
        .expect("direct refusal response");
    let (chat_status, _, chat_bytes) = response_parts(chat).await;
    let (direct_status, _, direct_bytes) = response_parts(direct).await;
    let chat_body: Value = serde_json::from_slice(&chat_bytes).expect("chat JSON");
    let direct_body: Value = serde_json::from_slice(&direct_bytes).expect("direct JSON");
    assert_eq!(chat_status, StatusCode::FORBIDDEN);
    assert_eq!(direct_status, chat_status);
    assert_eq!(chat_body["code"], json!("policy_range_protected"));
    assert_eq!(
        chat_body, direct_body,
        "chat and direct policy refusals must match"
    );
    assert_eq!(
        chat_drive.snapshot(),
        before_chat,
        "refused chat edit must not write"
    );
    assert_eq!(
        direct_drive.snapshot(),
        before_direct,
        "refused direct edit must not write"
    );
    forget_enterprise_policy(&id);
}

#[tokio::test]
async fn sheet_export_verb_and_direct_route_refuse_denied_classification_identically() {
    let id = format!("q03-sheet-export-{}", uuid::Uuid::new_v4());
    let mut policy = EnterprisePolicy::default();
    policy.classification.export_policy = ExportPolicy::Deny;
    let (chat_state, chat_drive) = seed_with_policy(&id, policy.clone()).await;
    let (direct_state, direct_drive) = seed_with_policy(&id, policy).await;
    let before_chat = chat_drive.snapshot();
    let before_direct = direct_drive.snapshot();

    let binding = verb_endpoint("sheet.export").expect("sheet.export is bound");
    let mut params = Map::new();
    params.insert("file_id".to_string(), json!(id.clone()));
    params.insert("format".to_string(), json!("csv"));
    let chat = app(chat_state)
        .oneshot(request(
            binding.method,
            binding.path,
            &mapped_params(binding, params),
        ))
        .await
        .expect("chat export refusal response");
    let direct = app(direct_state)
        .oneshot(request(
            "POST",
            "/api/sheet/export",
            &json!({"id": id.clone(), "format": "csv"}),
        ))
        .await
        .expect("direct export refusal response");
    let (chat_status, _, chat_bytes) = response_parts(chat).await;
    let (direct_status, _, direct_bytes) = response_parts(direct).await;
    let chat_body: Value = serde_json::from_slice(&chat_bytes).expect("chat JSON");
    let direct_body: Value = serde_json::from_slice(&direct_bytes).expect("direct JSON");
    assert_eq!(chat_status, StatusCode::FORBIDDEN);
    assert_eq!(direct_status, chat_status);
    assert_eq!(chat_body["code"], json!("policy_export_denied"));
    assert_eq!(
        chat_body, direct_body,
        "chat and direct export refusals must match"
    );
    assert_eq!(
        chat_drive.snapshot(),
        before_chat,
        "refused chat export must not write"
    );
    assert_eq!(
        direct_drive.snapshot(),
        before_direct,
        "refused direct export must not write"
    );
    forget_enterprise_policy(&id);
}
