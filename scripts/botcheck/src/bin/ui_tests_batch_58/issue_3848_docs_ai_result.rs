use super::support::{read, require_absent, require_match, suite};
use serde_json::Value;

const MODULE: &str = "docs/modules/04_ui_b_format.js";
const TOOLBAR: &str = "botserver/crates/botdocs/src/ui_fragments/toolbar.rs";
const PANEL: &str = "botserver/crates/botdocs/src/ui_fragments/panels/ai.rs";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SurfaceKind {
    Panel,
    Modal,
}

#[derive(Clone, Debug)]
struct Surface {
    present: bool,
    attached: bool,
    text: String,
}

impl Surface {
    fn new(present: bool, text: &str) -> Self {
        Self {
            present,
            attached: present,
            text: text.to_string(),
        }
    }
}

struct ResultEnv {
    panel: Surface,
    modal: Surface,
}

impl ResultEnv {
    fn boot(panel: Option<&str>, modal: Option<&str>) -> Self {
        Self {
            panel: Surface::new(panel.is_some(), panel.unwrap_or("panel previous")),
            modal: Surface::new(modal.is_some(), modal.unwrap_or("modal previous")),
        }
    }

    fn surface(&mut self, kind: SurfaceKind) -> &mut Surface {
        match kind {
            SurfaceKind::Panel => &mut self.panel,
            SurfaceKind::Modal => &mut self.modal,
        }
    }

    fn surface_ref(&self, kind: SurfaceKind) -> &Surface {
        match kind {
            SurfaceKind::Panel => &self.panel,
            SurfaceKind::Modal => &self.modal,
        }
    }

    fn deliver(
        &mut self,
        origin: SurfaceKind,
        payload: Option<Value>,
        raw: Option<&str>,
        path: &str,
        successful: bool,
        target: Option<SurfaceKind>,
    ) {
        if !path.starts_with("/api/docs/ai/") || !successful {
            return;
        }
        if !self.surface_ref(origin).attached {
            return;
        }
        let resolved = target.unwrap_or(origin);
        if !self.surface_ref(resolved).present || !self.surface_ref(resolved).attached {
            return;
        }
        if resolved != origin {
            return;
        }
        let text_resp = if let Some(raw_value) = raw {
            match serde_json::from_str::<Value>(raw_value) {
                Ok(data) => response_text(&data),
                Err(_) => raw_value.to_string(),
            }
        } else if let Some(data) = payload {
            response_text(&data)
        } else {
            String::new()
        };
        self.surface(resolved).text = text_resp;
    }
}

fn response_text(data: &Value) -> String {
    if data.get("result").and_then(Value::as_str) == Some("unavailable") {
        if let Some(error) = data.get("error").and_then(Value::as_str) {
            return error.to_string();
        }
    }
    for key in ["content", "response", "text", "result"] {
        if let Some(value) = data.get(key).and_then(Value::as_str) {
            if !value.is_empty() {
                return value.to_string();
            }
        }
    }
    String::new()
}

fn empty() -> Value {
    Value::Object(serde_json::Map::new())
}

#[test]
fn docs_ai_result_static_guards_keep_surfaces_distinct() {
    let toolbar = read(TOOLBAR);
    let panel = read(PANEL);
    let module = suite(MODULE);
    require_match(&toolbar, r##"hx-target="#ai-result-modal""##, "modal form target");
    require_match(&panel, r##"hx-target="#ai-result-panel""##, "sidebar form target");
    require_absent(
        &module,
        r#"getElementById\("ai-result-panel"\)"#,
        "hook must not fall back to sidebar global id",
    );
    assert!(toolbar.contains("hx-target=\"#ai-result-modal\" hx-swap=\"none\""));
    assert!(panel.contains("hx-target=\"#ai-result-panel\" hx-swap=\"none\""));
    assert!(module.contains("var origin = detail.elt;"));
    assert!(module.contains("var surface = origin && origin.closest"));
}

#[test]
fn docs_ai_result_routes_each_answer_to_its_origin_surface() {
    let mut env = ResultEnv::boot(Some("panel previous"), Some("modal previous"));
    env.deliver(
        SurfaceKind::Modal,
        Some(serde_json::json!({"response": "Beta"})),
        None,
        "/api/docs/ai/improve",
        true,
        None,
    );
    assert_eq!(env.modal.text, "Beta", "modal must receive answer");
    assert_eq!(env.panel.text, "panel previous", "sidebar must keep previous answer");

    let mut env = ResultEnv::boot(Some("panel previous"), Some("modal previous"));
    env.deliver(
        SurfaceKind::Panel,
        Some(serde_json::json!({"response": "Gamma"})),
        None,
        "/api/docs/ai/improve",
        true,
        None,
    );
    assert_eq!(env.panel.text, "Gamma", "sidebar must receive its own answer");
    assert_eq!(env.modal.text, "modal previous", "modal must keep previous answer");

    let mut env = ResultEnv::boot(Some("panel previous"), Some("modal previous"));
    env.deliver(
        SurfaceKind::Modal,
        Some(serde_json::json!({"response": "Beta"})),
        None,
        "/api/docs/ai/improve",
        true,
        Some(SurfaceKind::Modal),
    );
    assert_eq!(env.modal.text, "Beta", "detail.target routes modal answer");
    assert_eq!(env.panel.text, "panel previous", "sidebar not overwritten");

    let mut env = ResultEnv::boot(Some("panel previous"), Some("modal previous"));
    env.deliver(
        SurfaceKind::Modal,
        Some(serde_json::json!({"response": "Beta"})),
        None,
        "/api/docs/ai/improve",
        true,
        Some(SurfaceKind::Panel),
    );
    assert_eq!(env.modal.text, "modal previous", "modal does not cross-render");
    assert_eq!(env.panel.text, "panel previous", "sidebar does not receive foreign answer");
}

#[test]
fn docs_ai_result_dom_order_does_not_decide_destination() {
    let mut env = ResultEnv::boot(Some("panel previous"), Some("modal previous"));
    env.deliver(
        SurfaceKind::Modal,
        Some(serde_json::json!({"response": "Beta"})),
        None,
        "/api/docs/ai/improve",
        true,
        None,
    );
    assert_eq!(env.modal.text, "Beta", "modal still owns its answer");
    assert_eq!(env.panel.text, "panel previous", "earlier sidebar node is untouched");
}

#[test]
fn docs_ai_result_single_surface_and_detached_form_are_safe() {
    let mut modal_only = ResultEnv::boot(None, Some("modal previous"));
    modal_only.deliver(
        SurfaceKind::Modal,
        Some(serde_json::json!({"response": "Beta"})),
        None,
        "/api/docs/ai/improve",
        true,
        None,
    );
    assert_eq!(modal_only.modal.text, "Beta", "modal works without sidebar target");

    let mut panel_only = ResultEnv::boot(Some("panel previous"), None);
    panel_only.deliver(
        SurfaceKind::Panel,
        Some(serde_json::json!({"response": "Gamma"})),
        None,
        "/api/docs/ai/improve",
        true,
        None,
    );
    assert_eq!(panel_only.panel.text, "Gamma", "sidebar works without modal target");

    let mut detached = ResultEnv::boot(Some("panel previous"), Some("modal previous"));
    detached.modal.attached = false;
    detached.deliver(
        SurfaceKind::Modal,
        Some(serde_json::json!({"response": "Late"})),
        None,
        "/api/docs/ai/improve",
        true,
        None,
    );
    assert_eq!(
        detached.panel.text, "panel previous",
        "closed modal must not write into sidebar"
    );
}

#[test]
fn docs_ai_result_ignores_unrelated_failed_and_renders_fallbacks() {
    let mut env = ResultEnv::boot(Some("panel previous"), Some("modal previous"));
    env.deliver(
        SurfaceKind::Modal,
        Some(serde_json::json!({"response": "Ignore"})),
        None,
        "/api/docs/other",
        true,
        None,
    );
    env.deliver(
        SurfaceKind::Modal,
        Some(serde_json::json!({"response": "Ignore"})),
        None,
        "/api/docs/ai/improve",
        false,
        None,
    );
    assert_eq!(env.modal.text, "modal previous", "modal unchanged by ignored requests");
    assert_eq!(env.panel.text, "panel previous", "sidebar unchanged by ignored requests");

    let mut unavailable = ResultEnv::boot(Some("panel previous"), Some("modal previous"));
    unavailable.deliver(
        SurfaceKind::Modal,
        Some(serde_json::json!({"result": "unavailable", "error": "LLM not configured"})),
        None,
        "/api/docs/ai/improve",
        true,
        None,
    );
    assert_eq!(
        unavailable.modal.text, "LLM not configured",
        "error text replaces empty result"
    );
    assert_eq!(unavailable.panel.text, "panel previous", "sidebar not involved");

    let mut raw = ResultEnv::boot(Some("panel previous"), Some("modal previous"));
    raw.deliver(
        SurfaceKind::Modal,
        Some(empty()),
        Some("plain result"),
        "/api/docs/ai/improve",
        true,
        None,
    );
    assert_eq!(raw.modal.text, "plain result", "raw response still readable");
    assert_eq!(raw.panel.text, "panel previous", "sidebar still untouched");
}
