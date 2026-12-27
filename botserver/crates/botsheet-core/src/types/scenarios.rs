//! Saved what-if scenarios (#4840).
//!
//! The persisted workbook JSON is the source of truth for saved scenarios:
//! the `scenarios` key sits next to `settings` and `policy`, so a scenario
//! created in one session is visible when the same workbook is opened in
//! another browser or server process. The hot registry only caches workbooks
//! currently open on the server so the save hook can embed the latest list
//! without changing the shape of `Spreadsheet` (whose literals live across the
//! `botsheet` crate).

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::{OnceLock, RwLock};

pub const MAX_SCENARIOS: usize = 100;
pub const MAX_SCENARIO_NAME_CHARS: usize = 120;
pub const MAX_SCENARIO_DESCRIPTION_CHARS: usize = 280;
pub const MAX_SCENARIO_VALUES: usize = 500;
pub const MAX_SCENARIO_VALUE_CHARS: usize = 32_767;

/// One saved cell override. The wire field is `ref`, matching the browser
/// scenario shape; the Rust field avoids the keyword.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScenarioValue {
    #[serde(rename = "ref")]
    pub cell_ref: String,
    pub value: String,
}

/// A named set of changing cells. Kept compatible with the browser's local
/// scenario entries so older `localStorage` data still deserializes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedScenario {
    #[serde(default)]
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub values: Vec<ScenarioValue>,
}

/// Stable refusals for scenario validation, mapped to HTTP codes by the
/// handlers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScenarioError {
    NameRequired,
    NameTooLong,
    NameDuplicate,
    DescriptionTooLong,
    NoValues,
    TooManyValues,
    InvalidRef(String),
    DuplicateRef(String),
    ValueTooLong(String),
    TooManyScenarios,
}

impl ScenarioError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::NameRequired => "sheet_scenario_name_required",
            Self::NameTooLong => "sheet_scenario_name_too_long",
            Self::NameDuplicate => "sheet_scenario_name_duplicate",
            Self::DescriptionTooLong => "sheet_scenario_description_too_long",
            Self::NoValues => "sheet_scenario_no_values",
            Self::TooManyValues => "sheet_scenario_too_many_values",
            Self::InvalidRef(_) => "sheet_scenario_invalid_ref",
            Self::DuplicateRef(_) => "sheet_scenario_duplicate_ref",
            Self::ValueTooLong(_) => "sheet_scenario_value_too_long",
            Self::TooManyScenarios => "sheet_scenario_limit_reached",
        }
    }

    pub fn message(&self) -> String {
        match self {
            Self::NameRequired => "Give the scenario a name.".to_string(),
            Self::NameTooLong => format!(
                "Keep the scenario name under {MAX_SCENARIO_NAME_CHARS} characters."
            ),
            Self::NameDuplicate => "A scenario with this name already exists.".to_string(),
            Self::DescriptionTooLong => format!(
                "Keep the scenario description under {MAX_SCENARIO_DESCRIPTION_CHARS} characters."
            ),
            Self::NoValues => "Choose at least one cell to save.".to_string(),
            Self::TooManyValues => {
                format!("Select at most {MAX_SCENARIO_VALUES} cells per scenario.")
            }
            Self::InvalidRef(cell_ref) => {
                format!("Cell “{cell_ref}” was not found. Check the reference.")
            }
            Self::DuplicateRef(cell_ref) => {
                format!("Cell “{cell_ref}” is already in this scenario.")
            }
            Self::ValueTooLong(cell_ref) => {
                format!("The value in cell “{cell_ref}” is too long to store.")
            }
            Self::TooManyScenarios => {
                format!("This workbook already has {MAX_SCENARIOS} saved scenarios.")
            }
        }
    }
}

/// Trims and validates one scenario. References are normalized to uppercase
/// A1 notation and must be unique; the id is left for the handler to allocate
/// when empty, while an existing id keeps an upsert identity stable.
pub fn normalize_scenario(
    input: SavedScenario,
    existing: &[SavedScenario],
) -> Result<SavedScenario, ScenarioError> {
    let name = input.name.trim().to_string();
    if name.is_empty() {
        return Err(ScenarioError::NameRequired);
    }
    if name.chars().count() > MAX_SCENARIO_NAME_CHARS {
        return Err(ScenarioError::NameTooLong);
    }
    let description = input.description.trim().to_string();
    if description.chars().count() > MAX_SCENARIO_DESCRIPTION_CHARS {
        return Err(ScenarioError::DescriptionTooLong);
    }
    let id = input.id.trim().to_string();
    if existing
        .iter()
        .any(|item| item.name.trim().eq_ignore_ascii_case(&name) && item.id != id)
    {
        return Err(ScenarioError::NameDuplicate);
    }
    if input.values.is_empty() {
        return Err(ScenarioError::NoValues);
    }
    if input.values.len() > MAX_SCENARIO_VALUES {
        return Err(ScenarioError::TooManyValues);
    }
    let mut seen = HashSet::new();
    let mut values = Vec::with_capacity(input.values.len());
    for item in input.values {
        let raw_ref = item.cell_ref.trim();
        let Some((row, col)) = crate::formulas::parse_cell_ref(raw_ref) else {
            return Err(ScenarioError::InvalidRef(raw_ref.to_string()));
        };
        let Some(normalized_ref) = crate::formulas::cell_to_a1(row, col) else {
            return Err(ScenarioError::InvalidRef(raw_ref.to_string()));
        };
        if !seen.insert(normalized_ref.clone()) {
            return Err(ScenarioError::DuplicateRef(normalized_ref));
        }
        if item.value.chars().count() > MAX_SCENARIO_VALUE_CHARS {
            return Err(ScenarioError::ValueTooLong(normalized_ref));
        }
        values.push(ScenarioValue {
            cell_ref: normalized_ref,
            value: item.value,
        });
    }
    Ok(SavedScenario {
        id,
        name,
        description,
        values,
    })
}

static WORKBOOK_SCENARIOS: OnceLock<RwLock<HashMap<String, Vec<SavedScenario>>>> = OnceLock::new();

fn scenario_store() -> &'static RwLock<HashMap<String, Vec<SavedScenario>>> {
    WORKBOOK_SCENARIOS.get_or_init(|| RwLock::new(HashMap::new()))
}

/// Remembers the active scenarios for an open workbook.
pub fn set_workbook_scenarios(sheet_id: &str, scenarios: Vec<SavedScenario>) {
    match scenario_store().write() {
        Ok(mut store) => {
            store.insert(sheet_id.to_string(), scenarios);
        }
        Err(poisoned) => {
            poisoned
                .into_inner()
                .insert(sheet_id.to_string(), scenarios);
        }
    }
}

/// Returns a copy of the cached scenarios, or an empty list for a workbook
/// that was never opened on this process.
pub fn workbook_scenarios(sheet_id: &str) -> Vec<SavedScenario> {
    match scenario_store().read() {
        Ok(store) => store.get(sheet_id).cloned().unwrap_or_default(),
        Err(poisoned) => poisoned
            .into_inner()
            .get(sheet_id)
            .cloned()
            .unwrap_or_default(),
    }
}

pub fn forget_workbook_scenarios(sheet_id: &str) {
    match scenario_store().write() {
        Ok(mut store) => {
            store.remove(sheet_id);
        }
        Err(poisoned) => {
            poisoned.into_inner().remove(sheet_id);
        }
    }
}

fn scenarios_from_value(value: serde_json::Value) -> Vec<SavedScenario> {
    let Some(object) = value.as_object() else {
        return Vec::new();
    };
    object
        .get("scenarios")
        .and_then(|raw| serde_json::from_value::<Vec<SavedScenario>>(raw.clone()).ok())
        .unwrap_or_default()
}

/// Reads the `scenarios` key from a persisted workbook JSON document. Older
/// documents without the key carry no scenarios.
pub fn scenarios_from_workbook_json(json: &str) -> Vec<SavedScenario> {
    match serde_json::from_str::<serde_json::Value>(json) {
        Ok(value) => scenarios_from_value(value),
        Err(error) => {
            log::warn!("workbook scenarios: unreadable document, using empty list: {error}");
            Vec::new()
        }
    }
}

/// Byte-oriented counterpart used by the Drive load path.
pub fn scenarios_from_workbook_bytes(bytes: &[u8]) -> Vec<SavedScenario> {
    match serde_json::from_slice::<serde_json::Value>(bytes) {
        Ok(value) => scenarios_from_value(value),
        Err(error) => {
            log::warn!("workbook scenarios: unreadable document, using empty list: {error}");
            Vec::new()
        }
    }
}

/// Writes the scenario list into a workbook JSON document without changing
/// the shape of `Spreadsheet`.
pub fn embed_scenarios_in_workbook_json(
    json: &str,
    scenarios: &[SavedScenario],
) -> Result<String, String> {
    let mut value: serde_json::Value =
        serde_json::from_str(json).map_err(|error| format!("invalid workbook JSON: {error}"))?;
    let object = value
        .as_object_mut()
        .ok_or_else(|| "workbook JSON must be an object".to_string())?;
    let encoded = serde_json::to_value(scenarios)
        .map_err(|error| format!("scenario serialization failed: {error}"))?;
    object.insert("scenarios".to_string(), encoded);
    serde_json::to_string(&value).map_err(|error| format!("workbook serialization failed: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scenario(name: &str, values: Vec<(&str, &str)>) -> SavedScenario {
        SavedScenario {
            id: String::new(),
            name: name.to_string(),
            description: String::new(),
            values: values
                .into_iter()
                .map(|(cell_ref, value)| ScenarioValue {
                    cell_ref: cell_ref.to_string(),
                    value: value.to_string(),
                })
                .collect(),
        }
    }

    #[test]
    fn normalization_trims_names_and_uppercases_refs() {
        let input = scenario("  Low   ", vec![("a1", "1"), ("$c$2", "=B1*2")]);
        let normalized = match normalize_scenario(input, &[]) {
            Ok(value) => value,
            Err(error) => {
                log::warn!("unexpected refusal: {}", error.code());
                SavedScenario {
                    id: String::new(),
                    name: String::new(),
                    description: String::new(),
                    values: Vec::new(),
                }
            }
        };
        assert_eq!(normalized.name, "Low");
        assert_eq!(normalized.values[0].cell_ref, "A1");
        assert_eq!(normalized.values[1].cell_ref, "C2");
        assert_eq!(normalized.values[1].value, "=B1*2");
    }

    #[test]
    fn duplicate_names_and_refs_are_refused() {
        let existing = vec![SavedScenario {
            id: "one".to_string(),
            name: "Base".to_string(),
            description: String::new(),
            values: vec![ScenarioValue {
                cell_ref: "A1".to_string(),
                value: "1".to_string(),
            }],
        }];
        assert_eq!(
            normalize_scenario(scenario(" base ", vec![("A1", "2")]), &existing),
            Err(ScenarioError::NameDuplicate)
        );
        assert_eq!(
            normalize_scenario(scenario("Other", vec![("A1", "1"), ("a1", "2")]), &existing),
            Err(ScenarioError::DuplicateRef("A1".to_string()))
        );
        assert_eq!(
            normalize_scenario(scenario("Other", vec![("not-a-cell", "1")]), &existing),
            Err(ScenarioError::InvalidRef("not-a-cell".to_string()))
        );
        assert_eq!(
            normalize_scenario(scenario("Other", Vec::new()), &existing),
            Err(ScenarioError::NoValues)
        );
    }

    #[test]
    fn workbook_json_round_trip_and_store_are_per_workbook() {
        let id = "scenario-store-test";
        forget_workbook_scenarios(id);
        let saved = scenario("Best case", vec![("A1", "42")]);
        let embedded = match embed_scenarios_in_workbook_json(r#"{"id":"s1","name":"Book"}"#, &[saved.clone()]) {
            Ok(json) => json,
            Err(error) => {
                log::warn!("embedding scenarios failed: {error}");
                String::new()
            }
        };
        let restored = scenarios_from_workbook_bytes(embedded.as_bytes());
        assert_eq!(restored, vec![saved.clone()]);
        set_workbook_scenarios(id, vec![saved.clone()]);
        assert_eq!(workbook_scenarios(id), vec![saved]);
        assert!(workbook_scenarios("another-sheet").is_empty());
        forget_workbook_scenarios(id);
        assert!(workbook_scenarios(id).is_empty());
    }
}
