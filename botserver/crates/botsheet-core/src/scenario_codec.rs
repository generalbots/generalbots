//! Text protocol for the shared scenario planner (#4840).
//!
//! The native server and the browser WASM Web Worker exchange the same
//! deterministic `gb-sheet-scenario-v1` request and
//! `gb-sheet-scenario-response-v1` response. Fields are tab-separated with
//! backslash escaping so sheet IDs, A1 addresses and cell values survive
//! without pulling a serializer into the dependency-free leaf WASM build.

use std::collections::{HashMap, HashSet};

use super::scenario::{
    stage_scenario, ScenarioChange, ScenarioEdit, ScenarioPlan, ScenarioPlanError,
    ScenarioSnapshot,
};

pub const REQUEST_HEADER: &str = "gb-sheet-scenario-v1";
pub const RESPONSE_HEADER: &str = "gb-sheet-scenario-response-v1";
pub const MAX_EDITS: usize = 500;
pub const MAX_CELLS: usize = 20_000;
pub const MAX_PROTECTED: usize = 20_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScenarioPlanRequest {
    pub base_revision: String,
    pub snapshot: ScenarioSnapshot,
    pub edits: Vec<ScenarioEdit>,
    pub protected: HashSet<(String, String)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ScenarioPlanOutcome {
    Plan(ScenarioPlan),
    Refused { code: String, detail: String },
}

pub fn plan_scenario_text(input: &str) -> Result<String, String> {
    let request = decode_scenario_request(input)?;
    let encoded = match stage_scenario(
        &request.snapshot,
        &request.base_revision,
        &request.edits,
        &request.protected,
    ) {
        Ok(plan) => encode_scenario_response(Ok(&plan)),
        Err(error) => encode_scenario_response(Err(&error)),
    };
    Ok(encoded)
}

pub fn encode_scenario_request(request: &ScenarioPlanRequest) -> String {
    let mut out = String::new();
    out.push_str(REQUEST_HEADER);
    out.push('\n');
    out.push_str("BASE\t");
    out.push_str(&escape_field(&request.base_revision));
    out.push('\n');
    out.push_str("SNAPSHOT\t");
    out.push_str(&escape_field(&request.snapshot.revision));
    out.push('\n');
    let mut cells: Vec<(&(String, String), &String)> =
        request.snapshot.cells.iter().collect();
    cells.sort_by(|left, right| left.0.cmp(right.0));
    for ((sheet, address), value) in cells {
        out.push_str("CELL\t");
        out.push_str(&escape_field(sheet));
        out.push('\t');
        out.push_str(&escape_field(address));
        out.push('\t');
        out.push_str(&escape_field(value));
        out.push('\n');
    }
    for edit in &request.edits {
        out.push_str("EDIT\t");
        out.push_str(&escape_field(&edit.sheet_id));
        out.push('\t');
        out.push_str(&escape_field(&edit.address));
        out.push('\t');
        out.push_str(&escape_field(&edit.value));
        out.push('\n');
    }
    let mut protected: Vec<(&String, &String)> = request
        .protected
        .iter()
        .map(|(sheet, address)| (sheet, address))
        .collect();
    protected.sort();
    for (sheet, address) in protected {
        out.push_str("PROTECTED\t");
        out.push_str(&escape_field(sheet));
        out.push('\t');
        out.push_str(&escape_field(address));
        out.push('\n');
    }
    out
}

pub fn decode_scenario_request(input: &str) -> Result<ScenarioPlanRequest, String> {
    let mut lines = input.lines();
    let header = lines.next().ok_or_else(|| "malformed-encoding".to_string())?;
    if header != REQUEST_HEADER {
        return Err("malformed-encoding".to_string());
    }
    let mut base: Option<String> = None;
    let mut revision: Option<String> = None;
    let mut cells: HashMap<(String, String), String> = HashMap::new();
    let mut edits: Vec<ScenarioEdit> = Vec::new();
    let mut protected: HashSet<(String, String)> = HashSet::new();
    for line in lines {
        if line.is_empty() {
            continue;
        }
        let fields: Vec<&str> = line.split('\t').collect();
        match fields.first().copied() {
            Some("BASE") => {
                if fields.len() != 2 || base.is_some() {
                    return Err("malformed-encoding".to_string());
                }
                base = Some(unescape_field(fields[1])?);
            }
            Some("SNAPSHOT") => {
                if fields.len() != 2 || revision.is_some() {
                    return Err("malformed-encoding".to_string());
                }
                revision = Some(unescape_field(fields[1])?);
            }
            Some("CELL") => {
                if fields.len() != 4 || cells.len() >= MAX_CELLS {
                    return Err("malformed-encoding".to_string());
                }
                let key = (unescape_field(fields[1])?, unescape_field(fields[2])?);
                if cells.contains_key(&key) {
                    return Err("malformed-encoding".to_string());
                }
                cells.insert(key, unescape_field(fields[3])?);
            }
            Some("EDIT") => {
                if fields.len() != 4 || edits.len() >= MAX_EDITS {
                    return Err("malformed-encoding".to_string());
                }
                edits.push(ScenarioEdit {
                    sheet_id: unescape_field(fields[1])?,
                    address: unescape_field(fields[2])?,
                    value: unescape_field(fields[3])?,
                });
            }
            Some("PROTECTED") => {
                if fields.len() != 3 || protected.len() >= MAX_PROTECTED {
                    return Err("malformed-encoding".to_string());
                }
                protected.insert((unescape_field(fields[1])?, unescape_field(fields[2])?));
            }
            _ => return Err("malformed-encoding".to_string()),
        }
    }
    let base_revision = base.ok_or_else(|| "malformed-encoding".to_string())?;
    let snapshot_revision = revision.ok_or_else(|| "malformed-encoding".to_string())?;
    Ok(ScenarioPlanRequest {
        base_revision,
        snapshot: ScenarioSnapshot { revision: snapshot_revision, cells },
        edits,
        protected,
    })
}

pub fn encode_scenario_response(result: Result<&ScenarioPlan, &ScenarioPlanError>) -> String {
    let mut out = String::new();
    out.push_str(RESPONSE_HEADER);
    out.push('\n');
    match result {
        Ok(plan) => {
            out.push_str("STATUS\tok\n");
            out.push_str("PLAN\t");
            out.push_str(&escape_field(&plan.base_revision));
            out.push('\n');
            for change in &plan.changes {
                encode_change(&mut out, change);
            }
        }
        Err(error) => {
            out.push_str("STATUS\trefused\t");
            out.push_str(error.code());
            out.push('\t');
            out.push_str(&escape_field(&error.detail()));
            out.push('\n');
        }
    }
    out
}

fn encode_change(out: &mut String, change: &ScenarioChange) {
    out.push_str("CHANGE\t");
    out.push_str(&escape_field(&change.sheet_id));
    out.push('\t');
    out.push_str(&escape_field(&change.address));
    out.push('\t');
    out.push_str(&escape_field(&change.before));
    out.push('\t');
    out.push_str(&escape_field(&change.after));
    out.push('\n');
}

pub fn decode_scenario_response(input: &str) -> Result<ScenarioPlanOutcome, String> {
    let mut lines = input.lines();
    let header = lines.next().ok_or_else(|| "malformed-encoding".to_string())?;
    if header != RESPONSE_HEADER {
        return Err("malformed-encoding".to_string());
    }
    let mut outcome: Option<ScenarioPlanOutcome> = None;
    let mut base_revision: Option<String> = None;
    let mut changes: Vec<ScenarioChange> = Vec::new();
    for line in lines {
        if line.is_empty() {
            continue;
        }
        let fields: Vec<&str> = line.split('\t').collect();
        match fields.first().copied() {
            Some("STATUS") => {
                if outcome.is_some() {
                    return Err("malformed-encoding".to_string());
                }
                match fields.get(1).copied() {
                    Some("ok") if fields.len() == 2 => {
                        outcome = Some(ScenarioPlanOutcome::Plan(ScenarioPlan {
                            base_revision: String::new(),
                            changes: Vec::new(),
                        }));
                    }
                    Some("refused") if fields.len() == 4 => {
                        outcome = Some(ScenarioPlanOutcome::Refused {
                            code: fields[2].to_string(),
                            detail: unescape_field(fields[3])?,
                        });
                    }
                    _ => return Err("malformed-encoding".to_string()),
                }
            }
            Some("PLAN") => {
                if fields.len() != 2 || base_revision.is_some() {
                    return Err("malformed-encoding".to_string());
                }
                base_revision = Some(unescape_field(fields[1])?);
            }
            Some("CHANGE") => {
                if fields.len() != 5 {
                    return Err("malformed-encoding".to_string());
                }
                changes.push(ScenarioChange {
                    sheet_id: unescape_field(fields[1])?,
                    address: unescape_field(fields[2])?,
                    before: unescape_field(fields[3])?,
                    after: unescape_field(fields[4])?,
                });
            }
            _ => return Err("malformed-encoding".to_string()),
        }
    }
    match outcome {
        Some(ScenarioPlanOutcome::Plan(_)) => {
            let revision = base_revision.ok_or_else(|| "malformed-encoding".to_string())?;
            Ok(ScenarioPlanOutcome::Plan(ScenarioPlan {
                base_revision: revision,
                changes,
            }))
        }
        Some(refused @ ScenarioPlanOutcome::Refused { .. }) => {
            if base_revision.is_some() || !changes.is_empty() {
                return Err("malformed-encoding".to_string());
            }
            Ok(refused)
        }
        None => Err("malformed-encoding".to_string()),
    }
}

pub fn escape_field(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            other => out.push(other),
        }
    }
    out
}

pub fn unescape_field(value: &str) -> Result<String, String> {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            out.push(ch);
            continue;
        }
        match chars.next() {
            Some('\\') => out.push('\\'),
            Some('t') => out.push('\t'),
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            _ => return Err("malformed-encoding".to_string()),
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request() -> ScenarioPlanRequest {
        ScenarioPlanRequest {
            base_revision: "7".into(),
            snapshot: ScenarioSnapshot {
                revision: "7".into(),
                cells: [
                    (("sheet-1".to_string(), "B2".to_string()), "2".to_string()),
                    (("sheet-1".to_string(), "B3".to_string()), "5".to_string()),
                ]
                .into_iter()
                .collect(),
            },
            edits: vec![
                ScenarioEdit { sheet_id: "sheet-1".into(), address: "B3".into(), value: "6".into() },
                ScenarioEdit { sheet_id: "sheet-1".into(), address: "B2".into(), value: "4".into() },
            ],
            protected: HashSet::new(),
        }
    }

    #[test]
    fn text_protocol_round_trips_and_stages_ordered_changes() {
        let encoded = encode_scenario_request(&request());
        let decoded = decode_scenario_request(&encoded).expect("valid request");
        assert_eq!(decoded, request());
        let output = plan_scenario_text(&encoded).expect("plan text");
        assert_eq!(
            output,
            "gb-sheet-scenario-response-v1\nSTATUS\tok\nPLAN\t7\nCHANGE\tsheet-1\tB2\t2\t4\nCHANGE\tsheet-1\tB3\t5\t6\n"
        );
        let outcome = decode_scenario_response(&output).expect("valid response");
        match outcome {
            ScenarioPlanOutcome::Plan(plan) => {
                assert_eq!(plan.changes.len(), 2);
                assert_eq!(plan.changes[0].address, "B2");
                assert_eq!(plan.changes[1].after, "6");
            }
            _ => panic!("expected plan"),
        }
    }

    #[test]
    fn refusals_match_native_codes_and_escape_values() {
        let mut stale = request();
        stale.base_revision = "6".into();
        let output = plan_scenario_text(&encode_scenario_request(&stale)).expect("refusal text");
        assert!(output.contains("STATUS\trefused\tstale-revision\t"));

        let mut blocked = request();
        blocked.protected.insert(("sheet-1".into(), "B3".into()));
        let output = plan_scenario_text(&encode_scenario_request(&blocked)).expect("refusal text");
        assert!(output.contains("STATUS\trefused\tprotected-cell\t"));
        match decode_scenario_response(&output).expect("valid refusal") {
            ScenarioPlanOutcome::Refused { code, .. } => assert_eq!(code, "protected-cell"),
            _ => panic!("expected refusal"),
        }

        let mut escaped = request();
        escaped.edits[0].value = "line1\nline2\t\\x".into();
        let encoded = encode_scenario_request(&escaped);
        let decoded = decode_scenario_request(&encoded).expect("escaped request");
        assert_eq!(decoded.edits[0].value, "line1\nline2\t\\x");
    }

    #[test]
    fn malformed_protocol_is_refused() {
        assert!(decode_scenario_request("gb-sheet-scenario-v1\n").is_err());
        assert!(decode_scenario_request("bogus\n").is_err());
        assert!(decode_scenario_response("gb-sheet-scenario-response-v1\nSTATUS\tmaybe\n").is_err());
    }
}
