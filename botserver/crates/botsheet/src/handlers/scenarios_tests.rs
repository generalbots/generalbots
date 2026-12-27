//! Unit coverage for the saved-scenario handler helpers (#4840).

use super::*;

#[test]
fn query_accepts_sheet_id_and_alias() {
    let first: ScenariosQuery = match serde_json::from_str(r#"{"sheet_id":"s1"}"#) {
        Ok(value) => value,
        Err(error) => {
            log::warn!("query parse failed: {error}");
            ScenariosQuery {
                sheet_id: String::new(),
            }
        }
    };
    assert_eq!(first.sheet_id, "s1");
    let aliased: ScenariosQuery = match serde_json::from_str(r#"{"id":"s2"}"#) {
        Ok(value) => value,
        Err(error) => {
            log::warn!("query alias parse failed: {error}");
            ScenariosQuery {
                sheet_id: String::new(),
            }
        }
    };
    assert_eq!(aliased.sheet_id, "s2");
}

#[test]
fn save_request_reads_nested_scenario() {
    let raw = r#"{
        "sheet_id":"s1",
        "scenario":{"name":"Low","values":[{"ref":"A1","value":"10"}]}
    }"#;
    let request: ScenarioSaveRequest = match serde_json::from_str(raw) {
        Ok(value) => value,
        Err(error) => {
            log::warn!("save request parse failed: {error}");
            ScenarioSaveRequest {
                sheet_id: String::new(),
                scenario: SavedScenario {
                    id: String::new(),
                    name: String::new(),
                    description: String::new(),
                    values: Vec::new(),
                },
            }
        }
    };
    assert_eq!(request.sheet_id, "s1");
    assert_eq!(request.scenario.values.len(), 1);
    assert_eq!(request.scenario.values[0].cell_ref, "A1");
}

#[test]
fn scenario_refusal_carries_stable_code() {
    let (status, Json(body)) = scenario_refusal(ScenarioError::NameRequired);
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["code"], "sheet_scenario_name_required");
    assert_eq!(body["success"], serde_json::json!(false));
}
