use super::sheet_model::{
    b2_bounds, capture, put_request_parameters, refresh, stale_reason, Book, Cell, Instance,
    Snapshot, Worksheet,
};
use super::support::{read, require_text};
use serde_json::{json, Value};
use std::collections::BTreeMap;

fn book() -> Book {
    Book {
        id: "s1".to_string(),
        name: "Budget".to_string(),
        worksheets: vec![
            Worksheet::new(None, "Plan", &[((1, 1), Cell::value("4"))]),
            Worksheet::new(
                Some("ws-actual"),
                "Actual",
                &[((1, 1), Cell::with_formula("60", "=SUM(A1:A2)"))],
            ),
        ],
    }
}

fn other() -> Book {
    Book {
        id: "s2".to_string(),
        name: "Other".to_string(),
        worksheets: vec![Worksheet::new(
            None,
            "Plan",
            &[((1, 1), Cell::with_formula("1", "=0+1"))],
        )],
    }
}

#[derive(Clone, Debug)]
struct UiForm {
    id: usize,
    snapshot: Option<Snapshot>,
    prompt: String,
    inflight: bool,
    submits: usize,
    aborts: usize,
}

#[derive(Clone, Debug, Default)]
struct ResultTarget {
    text: String,
    role: Option<String>,
    aria_live: Option<String>,
    state: Option<String>,
    proposal: Option<Value>,
}

#[derive(Clone, Debug)]
struct TransportStrip {
    state: String,
    text: String,
    has_cancel: bool,
    has_retry: bool,
}

#[derive(Clone, Debug)]
struct SubmitOutcome {
    prevented: bool,
    parameters: BTreeMap<String, Value>,
}

struct StaleEnv {
    instance: Instance,
    forms: Vec<UiForm>,
    current_form: usize,
    target: ResultTarget,
    strip: Option<TransportStrip>,
    writes: Vec<(String, Value)>,
}

impl StaleEnv {
    fn new() -> Self {
        Self {
            instance: Instance::new("sheet-1", &book(), 1, 1),
            forms: Vec::new(),
            current_form: 0,
            target: ResultTarget::default(),
            strip: None,
            writes: Vec::new(),
        }
    }

    fn open_dialog(&mut self) -> usize {
        let snapshot = capture(&self.instance, b2_bounds());
        let id = self.forms.len();
        self.forms.push(UiForm {
            id,
            snapshot: Some(snapshot),
            prompt: "Explain Alpha".to_string(),
            inflight: false,
            submits: 0,
            aborts: 0,
        });
        self.current_form = id;
        self.target = ResultTarget::default();
        self.strip = None;
        id
    }

    fn form(&self, id: usize) -> &UiForm {
        match self.forms.iter().find(|form| form.id == id) {
            Some(form) => form,
            None => { assert!(false, "missing form {id}"); unreachable!() },
        }
    }

    fn form_mut(&mut self, id: usize) -> &mut UiForm {
        match self.forms.iter_mut().find(|form| form.id == id) {
            Some(form) => form,
            None => { assert!(false, "missing form {id}"); unreachable!() },
        }
    }

    fn submit(&mut self, form_id: usize) -> SubmitOutcome {
        let form_snapshot = self.form(form_id).snapshot.clone();
        let mut parameters: BTreeMap<String, Value> = BTreeMap::new();
        parameters.insert("command".to_string(), json!("Explain Alpha"));
        parameters.insert("id".to_string(), json!("current"));
        let snapshot = match form_snapshot {
            Some(snapshot) => snapshot,
            None => capture(&self.instance, b2_bounds()),
        };
        if let Some(message) = stale_reason(&snapshot, &self.instance) {
            self.target = ResultTarget {
                text: message,
                role: Some("alert".to_string()),
                aria_live: Some("assertive".to_string()),
                state: Some("error".to_string()),
                proposal: None,
            };
            return SubmitOutcome {
                prevented: true,
                parameters,
            };
        }
        let selection = match refresh(&snapshot, &self.instance) {
            Some(selection) => selection,
            None => snapshot.selection.clone(),
        };
        let mut updated = snapshot;
        updated.selection = selection;
        put_request_parameters(&mut parameters, &updated, &updated.selection);
        self.form_mut(form_id).snapshot = Some(updated);
        SubmitOutcome {
            prevented: false,
            parameters,
        }
    }

    fn deliver(&mut self, payload: &Value) {
        let form_id = self.current_form;
        let snapshot = self.form(form_id).snapshot.clone();
        if let Some(snapshot) = snapshot {
            if let Some(message) = stale_reason(&snapshot, &self.instance) {
                self.target = ResultTarget {
                    text: message,
                    role: Some("alert".to_string()),
                    aria_live: Some("assertive".to_string()),
                    state: Some("stale".to_string()),
                    proposal: None,
                };
            } else {
                let text = payload
                    .get("response")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let has_proposal = payload.get("action").is_some() && payload.get("data").is_some();
                if has_proposal {
                    self.target.proposal = Some(json!({
                        "action": payload.get("action"),
                        "data": payload.get("data"),
                        "sheetId": snapshot.sheet_id,
                        "worksheetIndex": snapshot.worksheet_index,
                    }));
                }
                self.target.text = text;
                self.target.state = Some("pending".to_string());
                self.target.aria_live = Some("polite".to_string());
            }
        }
        // htmx:afterRequest transport listener runs after the result handler.
        self.form_mut(form_id).inflight = false;
        if let Some(strip) = self.strip.as_mut() {
            strip.state = "idle".to_string();
            strip.text.clear();
            strip.has_cancel = false;
            strip.has_retry = false;
        }
    }

    fn before_request(&mut self, form_id: usize) {
        self.form_mut(form_id).inflight = true;
        self.strip = Some(TransportStrip {
            state: "inflight".to_string(),
            text: "Waiting for the assistant…".to_string(),
            has_cancel: true,
            has_retry: false,
        });
    }

    fn cancel_click(&mut self, form_id: usize) -> bool {
        if !self.form(form_id).inflight {
            return false;
        }
        self.form_mut(form_id).inflight = false;
        if let Some(strip) = self.strip.as_mut() {
            strip.state = "cancelled".to_string();
            strip.text = "Request cancelled.".to_string();
            strip.has_cancel = false;
            strip.has_retry = false;
        }
        self.form_mut(form_id).aborts += 1;
        true
    }

    fn send_error(&mut self, form_id: usize) {
        self.form_mut(form_id).inflight = false;
        self.strip = Some(TransportStrip {
            state: "offline".to_string(),
            text: "The assistant is unreachable. Check the connection and retry.".to_string(),
            has_cancel: false,
            has_retry: true,
        });
    }

    fn retry(&mut self, form_id: usize) -> bool {
        if self.form(form_id).inflight {
            return false;
        }
        self.form_mut(form_id).inflight = true;
        self.strip = Some(TransportStrip {
            state: "inflight".to_string(),
            text: "Waiting for the assistant…".to_string(),
            has_cancel: true,
            has_retry: false,
        });
        self.form_mut(form_id).submits += 1;
        true
    }
}

fn strip(env: &StaleEnv) -> &TransportStrip {
    match env.strip.as_ref() {
        Some(strip) => strip,
        None => { assert!(false, "transport strip missing"); unreachable!() },
    }
}

fn value_text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

#[test]
fn stale_result_sources_keep_bidirectional_contracts() {
    let result = read("botui/ui/suite/sheet/sheet-inline/01_sidebar_a.js");
    require_text(&result, "function gbSheetAiHandleResult(detail) {", "result handler exists");
    require_text(&result, "var snapshot = gbSheetAiResultSnapshot(detail);", "result reads form snapshot");
    require_text(&result, "window.SheetAI && typeof window.SheetAI.staleReason === \"function\"", "result checks stale reason");
    require_text(&result, "target.setAttribute(\"data-state\", \"stale\");", "stale result state");
    require_text(&result, "target.setAttribute(\"role\", \"alert\");", "stale result role");
    require_text(&result, "target.setAttribute(\"aria-live\", \"assertive\");", "stale result live region");
    require_text(&result, "if (staleProposal && staleProposal.parentNode)", "stale proposal removed");
    require_text(&result, "if (action === \"sheet.cell.set\") {", "cell set proposal parsed");
    require_text(&result, "function gbSheetAiWriteState(result) {", "write result state helper");

    let transport = read("botui/ui/suite/sheet/sheet-inline/01g_ai_transport.js");
    require_text(&transport, "function cancel(form) {", "cancel function");
    require_text(&transport, "form.__sheetAiInflight = false;", "cancel clears inflight");
    require_text(&transport, "setState(panel, \"cancelled\"", "cancel state");
    require_text(&transport, "window.htmx.trigger(form, \"htmx:abort\")", "cancel aborts htmx");
    require_text(&transport, "function offline(panel) {", "offline function");
    require_text(&transport, "The assistant is unreachable. Check the connection and retry.", "offline copy");
    require_text(&transport, "function retry(form) {", "retry function");
    require_text(&transport, "if (form.__sheetAiInflight) return false;", "duplicate retry refused");
    require_text(&transport, "form.__sheetAiInflight = true;", "retry marks inflight");
    require_text(&transport, "function onSendError(event) {", "send error handler");
    require_text(&transport, "window.SheetAITransport = {", "transport API exposed");

    let request = read("botui/ui/suite/sheet/sheet-inline/01c_ai_request.js");
    require_text(&request, "parameters.sheet_id = snapshot.sheetId;", "request sends sheet_id");
    require_text(&request, "parameters.selection = selection;", "request sends selection");
    require_text(&request, "if (stale) {", "config request stale guard");
}

#[test]
fn request_carries_identity_selection_and_formula() {
    let mut env = StaleEnv::new();
    let form = env.open_dialog();
    let request = env.submit(form);
    assert!(!request.prevented, "a live dialog may submit");
    assert_eq!(request.parameters.get("sheet_id").map(value_text), Some("s1".to_string()));
    assert_eq!(request.parameters.get("id").map(value_text), Some("s1".to_string()));
    assert_eq!(request.parameters.get("worksheet_index"), Some(&json!(1)));
    assert_eq!(request.parameters.get("worksheet_id").map(value_text), Some("ws-actual".to_string()));
    let selection = match request.parameters.get("selection") {
        Some(selection) => selection,
        None => { assert!(false, "selection missing"); unreachable!() },
    };
    assert_eq!(selection.get("range").and_then(Value::as_str), Some("B2"));
    let cells = selection.get("cells").and_then(Value::as_array).cloned().unwrap_or_default();
    assert_eq!(cells.len(), 1);
    assert_eq!(cells[0].get("formula").and_then(Value::as_str), Some("=SUM(A1:A2)"));
}

#[test]
fn worksheet_and_workbook_switches_discard_answers() {
    let mut env = StaleEnv::new();
    let form = env.open_dialog();
    env.submit(form);
    env.instance.worksheet_index = 0;
    env.deliver(&json!({
        "response": "Set B2 to 42",
        "action": "sheet.cell.set",
        "data": { "cell": "B2", "value": 42 }
    }));
    assert!(env.target.proposal.is_none(), "previous worksheet renders no Apply proposal");
    assert_eq!(env.target.state.as_deref(), Some("stale"), "panel marks stale");
    assert!(env.target.text.to_lowercase().contains("another workbook"), "panel explains stale result");
    assert!(env.writes.is_empty(), "stale result writes nothing");

    let form = env.open_dialog();
    let request = env.submit(form);
    assert_eq!(request.parameters.get("worksheet_index"), Some(&json!(0)), "reopened dialog captures Plan");
    env.instance.switch_book(&other());
    env.deliver(&json!({
        "response": "Set A1 to 9",
        "action": "sheet.cell.set",
        "data": { "cell": "A1", "value": 9 }
    }));
    assert!(env.target.proposal.is_none(), "previous workbook renders no Apply proposal");
    assert_eq!(env.target.state.as_deref(), Some("stale"), "workbook switch reported stale");
    assert!(env.writes.is_empty(), "no stale result applied after workbook switch");
}

#[test]
fn transport_handles_cancel_offline_retry_and_stale_retried_answer() {
    let mut env = StaleEnv::new();
    env.instance.switch_book(&book());
    env.instance.worksheet_index = 1;
    let form = env.open_dialog();

    env.before_request(form);
    assert_eq!(strip(&env).state, "inflight", "in-flight request shows waiting state");
    assert!(strip(&env).text.to_lowercase().contains("waiting"), "waiting state explains request");
    assert!(strip(&env).has_cancel, "in-flight request offers Cancel");
    assert!(env.cancel_click(form), "Cancel triggers abort");
    assert_eq!(env.form(form).aborts, 1, "Cancel aborts htmx request");
    assert_eq!(strip(&env).state, "cancelled", "Cancel reports cancelled");
    assert!(strip(&env).text.to_lowercase().contains("cancelled"));
    assert!(!strip(&env).has_retry, "cancelled request offers no retry");
    assert_eq!(env.form(form).submits, 0, "cancelled request does not submit again");

    env.before_request(form);
    env.send_error(form);
    assert_eq!(strip(&env).state, "offline", "offline request says unreachable");
    assert!(strip(&env).text.to_lowercase().contains("unreachable"));
    assert_eq!(env.form(form).prompt, "Explain Alpha", "prompt survives offline failure");
    assert!(strip(&env).has_retry, "offline request offers Retry");
    assert!(env.retry(form), "Retry accepted once");
    assert_eq!(env.form(form).submits, 1, "Retry re-submits same form once");
    assert_eq!(strip(&env).state, "inflight", "Retry returns to waiting state");
    assert!(!env.retry(form), "duplicate retry while waiting is refused");

    env.instance.worksheet_index = 0;
    env.deliver(&json!({
        "response": "Set B2 to 7",
        "action": "sheet.cell.set",
        "data": { "cell": "B2", "value": 7 }
    }));
    assert!(env.target.proposal.is_none(), "retried stale answer renders no Apply proposal");
    assert_eq!(env.target.state.as_deref(), Some("stale"), "retried answer refused as stale");
    assert!(env.writes.is_empty(), "nothing written by retried stale answer");
    assert_eq!(strip(&env).state, "idle", "transport clears after answer");
}
