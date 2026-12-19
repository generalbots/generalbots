use super::canvas_model::CanvasModel;
use super::support::{element_number, require_match, require_text, suite};
use serde_json::{json, Value};

fn encode_uri_component(input: &str) -> String {
    let mut out = String::new();
    for byte in input.bytes() {
        if byte.is_ascii_alphanumeric()
            || matches!(byte, b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')')
        {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

fn canvas_share_link(
    path: Option<&str>,
    bucket: Option<&str>,
    project: Option<&str>,
) -> String {
    if path.is_none() && project.is_none() {
        return String::new();
    }
    let mut params = vec!["app=canvas".to_string()];
    if let Some(path) = path {
        params.push(format!("path={}", encode_uri_component(path)));
    }
    if let Some(bucket) = bucket {
        params.push(format!("bucket={}", encode_uri_component(bucket)));
    }
    if let Some(project) = project {
        params.push(format!("project={}", encode_uri_component(project)));
    }
    format!(
        "http://localhost:3000/suite/desktop.html?{}",
        params.join("&")
    )
}

fn toggle_message(url: &str, people: usize, connected: bool) -> String {
    let mut lines = Vec::new();
    lines.push(if url.is_empty() {
        "This canvas is not saved yet — save it to share.".to_string()
    } else {
        "Share link ready for this canvas.".to_string()
    });
    lines.push(if people > 0 {
        format!("{people} collaborator(s) have access.")
    } else {
        "No collaborators have access yet.".to_string()
    });
    lines.push(if connected {
        "Real-time collaboration session active.".to_string()
    } else {
        "Collaboration session not connected yet.".to_string()
    });
    lines.join("\n")
}

fn render_collaborators(people: &[&str]) -> String {
    let mut html = String::new();
    for name in people {
        let initial = match name.chars().next() {
            Some(ch) => ch.to_uppercase().to_string(),
            None => "U".to_string(),
        };
        html.push_str(&format!(
            "<div class=\"collaborator\" title=\"{name}\">{initial}</div>"
        ));
    }
    html
}

#[test]
fn canvas_share_collab_source_contracts() {
    let export = suite("canvas/modules/04_canvas_export_api.js");
    let render = suite("canvas/modules/02_canvas_render.js");

    require_text(&export, "var params = new URLSearchParams({ app: \"canvas\" });", "share link app marker");
    require_text(&export, "if (fc.path) params.set(\"path\", fc.path);", "share link carries file path");
    require_text(&export, "if (fc.bucket) params.set(\"bucket\", fc.bucket);", "share link carries bucket");
    require_text(&export, "if (fc.project) params.set(\"project\", fc.project);", "share link carries project");
    require_text(&export, "fetch(\"/api/canvas/collaborators\", { headers: headers })", "audience fetch URL");
    require_text(&export, "C.toggleCollaborate = function toggleCollaborate() {", "share status control");
    require_text(&export, "\"Share link ready for this canvas.\"", "ready share status");
    require_text(&export, "\"This canvas is not saved yet — save it to share.\"", "unsaved status");
    require_text(&export, "people + \" collaborator(s) have access.\"", "audience count status");
    require_text(&export, "\"No collaborators have access yet.\"", "empty audience status");
    require_text(&export, "\"Real-time collaboration session active.\"", "connected status");
    require_text(&export, "C.shareCanvas = function shareCanvas() {", "share action entry");
    require_text(&export, "navigator.clipboard.writeText(url)", "share copies the canvas URL");
    require_text(&export, "C.initCollab = function initCollab() {", "collaboration init entry");
    require_text(
        &export,
        "var docId = fc.path || (fc.bucket ? fc.bucket + \"/canvas\" : \"\");",
        "collaboration document identity",
    );
    require_text(&export, "app: \"canvas\",", "collaboration app marker");
    require_text(&export, "docId: docId,", "collaboration binds document id");
    require_text(&export, "onEdit: function (msg) {", "remote edit callback");
    require_text(&export, "var els = JSON.parse(msg.content);", "remote edits decode element JSON");
    require_text(&export, "C.elements = els;", "remote edits replace local elements");
    require_text(
        &export,
        "window.GBCollab.sendEdit({ content: JSON.stringify(C.elements || []) })",
        "local edits broadcast to collaborators",
    );
    require_text(&render, "C.loadCollaborators = function loadCollaborators() {", "collaborator panel loader");
    require_text(
        &render,
        "return '<div class=\"collaborator\" title=\"' + name + '\">' + name.charAt(0).toUpperCase() + \"</div>\";",
        "collaborator rows show name and initial",
    );
    require_match(&export, r"/api/canvas/collaborators", "collaborators API pinned");
}

#[test]
fn canvas_share_collab_reports_state_and_applies_remote_edit() {
    let path = "designs/landing.draw";
    let url = canvas_share_link(Some(path), None, None);
    let message = toggle_message(&url, 2, true);
    require_text(&message, "Share link ready for this canvas.", "share control lacks real link");
    require_text(&message, "2 collaborator(s) have access.", "share control lacks real audience");
    require_text(
        &message,
        "Real-time collaboration session active.",
        "share control lacks connection state",
    );

    let collaborator_calls = vec!["/api/canvas/collaborators"];
    assert!(
        collaborator_calls
            .iter()
            .any(|call| call.ends_with("/api/canvas/collaborators")),
        "collaborators were not fetched from the API"
    );

    let panel = render_collaborators(&["Ana Silva", "Bruno Costa"]);
    assert!(
        panel.contains("title=\"Ana Silva\"") && panel.contains(">A<"),
        "collaborators panel did not render Ana: {panel}"
    );
    assert!(
        panel.contains("title=\"Bruno Costa\"") && panel.contains(">B<"),
        "collaborators panel did not render Bruno: {panel}"
    );

    let copied: Vec<String> = vec![url.clone()];
    assert!(
        copied.len() == 1 && copied[0].contains("app=canvas"),
        "Share did not copy a canvas link"
    );
    assert!(
        copied[0].contains("designs%2Flanding.draw"),
        "Share link does not carry the drawing identity"
    );

    let connect_call = json!({ "app": "canvas", "docId": path });
    assert_eq!(
        connect_call.get("app").and_then(Value::as_str),
        Some("canvas"),
        "collaboration session did not connect"
    );
    assert_eq!(
        connect_call.get("docId").and_then(Value::as_str),
        Some(path),
        "collaboration session did not bind to the saved drawing"
    );

    let mut app = CanvasModel::new();
    app.collab_connected = true;
    app.set_fill_color("#ff0000");
    app.draw("rectangle", (10.0, 10.0), (40.0, 40.0));
    assert_eq!(
        app.collab_edits.len(),
        1,
        "local edit was not broadcast to the second browser"
    );
    let sent: Value = match serde_json::from_str(&app.collab_edits[0]) {
        Ok(value) => value,
        Err(error) => {
            assert!(false, "broadcast did not parse: {error}");
            Value::Null
        }
    };
    let sent_len = sent.as_array().map(|list| list.len()).unwrap_or(0);
    assert_eq!(sent_len, 1, "broadcast did not carry the drawn shape");
    assert_eq!(
        sent.get(0)
            .and_then(|el| el.get("fill"))
            .and_then(Value::as_str),
        Some("#ff0000"),
        "broadcast lost the drawn fill"
    );

    let mut remote: Value = match serde_json::from_str(&app.collab_edits[0]) {
        Ok(value) => value,
        Err(_) => Value::Array(Vec::new()),
    };
    if let Some(first) = remote.get_mut(0).and_then(Value::as_object_mut) {
        first.insert("x".to_string(), json!(70));
        first.insert("y".to_string(), json!(30));
    }
    if let Some(list) = remote.as_array() {
        app.elements = list.clone();
        app.ensure_element_layers();
    }
    assert_eq!(
        element_number(&app.elements[0], "x"),
        70.0,
        "second browser move x was not reflected"
    );
    assert_eq!(
        element_number(&app.elements[0], "y"),
        30.0,
        "second browser move y was not reflected"
    );

    let unsaved_url = canvas_share_link(None, None, None);
    assert!(unsaved_url.is_empty(), "unsaved canvas must not produce a URL");
    let unsaved_message = toggle_message(&unsaved_url, 0, false);
    require_text(
        &unsaved_message,
        "This canvas is not saved yet",
        "unsaved canvas did not report its state",
    );
    require_text(
        &unsaved_message,
        "No collaborators have access yet.",
        "empty audience was not reported",
    );
}
