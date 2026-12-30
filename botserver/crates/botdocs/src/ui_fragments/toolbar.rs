use super::html_escape;
use axum::{response::Html, Json};
use botuifragments::ui_fragments::form_field_keyed;

pub async fn handle_ai_form(Json(payload): Json<serde_json::Value>) -> Html<String> {
    let id = payload.get("id").and_then(|v| v.as_str()).unwrap_or("");
    let action = payload
        .get("action")
        .and_then(|v| v.as_str())
        .unwrap_or("improve");
    // #3861 — only known actions reach the form; the source passage is a
    // mounted control so changing the action never clears the user's edits.
    let action = match action {
        "summarize" | "expand" | "improve" | "simplify" => action,
        _ => "improve",
    };
    let (action_key, action_label) = match action {
        "summarize" => ("docs-ai-action-summarize", "Summarize"),
        "expand" => ("docs-ai-action-expand", "Expand"),
        "improve" => ("docs-ai-action-improve", "Improve"),
        "simplify" => ("docs-ai-action-simplify", "Simplify"),
        _ => ("docs-ai-action-improve", "Improve"),
    };
    let text = payload.get("text").and_then(|v| v.as_str()).unwrap_or("");
    // #3720 — the notice must describe the endpoint this deployment actually
    // calls. The server decides it; the browser only presents and enforces it.
    let destination = crate::handlers_api::processing_destination();
    let destination_attr = html_escape(&destination.to_string());
    let classification = payload
        .get("classification")
        .and_then(|v| v.as_str())
        .unwrap_or("internal");
    let classification = match classification {
        "public" | "internal" | "confidential" | "restricted" => classification,
        _ => "internal",
    };
    Html(format!(
        r##"<form class="dc-form" data-docs-ai-form data-docs-ai-selected="{action}" data-docs-ai-destination="{destination}" data-docs-ai-classification="{classification}" hx-post="/api/docs/ai/{action}" hx-target="#ai-result-modal" hx-swap="none" style="padding:16px;display:flex;flex-direction:column;gap:12px;">
<input type="hidden" name="document_id" value="{id}" />
<input type="hidden" name="action" value="{action}" data-docs-ai-action-field />
<input type="hidden" name="prompt" value="{action}" data-docs-ai-prompt-field />
<label class="dc-form-label"><span data-i18n="docs-ai-source-label">Text to process</span>
<textarea name="selected_text" data-docs-ai-source rows="6" style="width:100%;padding:8px;background:var(--id-paper);border:1px solid var(--id-line);border-radius:var(--id-radius-sm);color:var(--id-ink);margin-top:4px;font-family:inherit;resize:vertical;">{text}</textarea>
</label>
<div id="ai-result-modal" class="docs-ai-result" data-docs-ai-result role="status" aria-live="polite"></div>
<div class="docs-ai-status sr-only" data-docs-ai-status role="status" aria-live="polite"></div>
<button type="submit" class="dc-form-primary" data-docs-ai-submit><span data-i18n="{action_key}">{action_label}</span></button>
</form>"##,
        id = html_escape(id),
        action = html_escape(action),
        action_key = html_escape(action_key),
        action_label = action_label,
        text = html_escape(text),
        destination = destination_attr,
        classification = html_escape(classification)
    ))
}

pub async fn handle_find_replace_form(Json(_payload): Json<serde_json::Value>) -> Html<String> {
    Html(
        r##"<form class="dc-form" onsubmit="return GBDocsFindReplace(event)" onkeydown="return GBDocsFindCancel(event)" style="padding:16px;display:flex;flex-direction:column;gap:12px;">
<label style="color:#f8fafc;font-size:13px;"><span data-i18n="docs-find">Find</span>
<input type="text" name="find" required style="width:100%;padding:8px;background:#0f172a;border:1px solid #334155;border-radius:4px;color:#f8fafc;margin-top:4px;" />
</label>
<label style="color:#f8fafc;font-size:13px;"><span data-i18n="docs-replace">Replace</span>
<input type="text" name="replace" style="width:100%;padding:8px;background:#0f172a;border:1px solid #334155;border-radius:4px;color:#f8fafc;margin-top:4px;" />
</label>
<div id="find-replace-results"></div>
<button type="submit" style="background:#3b82f6;color:white;border:none;padding:10px;border-radius:4px;cursor:pointer;font-weight:600;" data-i18n="action-apply">Apply</button>
</form>"##.to_string())
}

pub async fn handle_print_form(Json(payload): Json<serde_json::Value>) -> Html<String> {
    let id = payload.get("id").and_then(|v| v.as_str()).unwrap_or("");
    Html(format!(
        r##"<div class="dc-form" style="padding:16px;display:flex;flex-direction:column;gap:12px;">
<div style="background:#0f172a;border:1px solid #334155;border-radius:4px;padding:24px;min-height:160px;text-align:center;color:#94a3b8;">
<p data-i18n="docs-print-preview-title">Document print preview</p>
<p style="font-size:11px;" data-i18n="docs-print-a4-note">The PDF is generated in A4 format with 2 cm margins.</p>
</div>
<div style="font-size:13px;color:#f8fafc;" data-i18n="docs-print-output-format">Output format</div>
<div style="display:grid;grid-template-columns:1fr 1fr;gap:8px;">
<button type="button" onclick="GBDocsExport('pdf','{id}')" style="display:block;text-align:center;background:#3b82f6;color:white;padding:10px;border-radius:4px;font-weight:600;border:none;cursor:pointer;">PDF</button>
<button type="button" onclick="GBDocsExport('docx','{id}')" style="display:block;text-align:center;background:#1e293b;color:#f8fafc;border:1px solid #334155;padding:10px;border-radius:4px;cursor:pointer;">DOCX</button>
<button type="button" onclick="GBDocsExport('odt','{id}')" style="display:block;text-align:center;background:#1e293b;color:#f8fafc;border:1px solid #334155;padding:10px;border-radius:4px;cursor:pointer;">ODT</button>
<button type="button" onclick="GBDocsExport('md','{id}')" style="display:block;text-align:center;background:#1e293b;color:#f8fafc;border:1px solid #334155;padding:10px;border-radius:4px;cursor:pointer;">Markdown</button>
<button type="button" onclick="GBDocsExport('html','{id}')" style="display:block;text-align:center;background:#1e293b;color:#f8fafc;border:1px solid #334155;padding:10px;border-radius:4px;cursor:pointer;">HTML</button>
<button type="button" onclick="GBDocsExport('txt','{id}')" style="display:block;text-align:center;background:#1e293b;color:#f8fafc;border:1px solid #334155;padding:10px;border-radius:4px;cursor:pointer;" data-i18n="docs-export-format-text">Text</button>
</div>
<button type="button" onclick="GBDocsCloseModal(this)" style="background:#0f172a;color:#94a3b8;border:1px solid #334155;padding:8px;border-radius:4px;cursor:pointer;" data-i18n="action-close">Close</button>
</div>"##,
        id = html_escape(id)
    ))
}

pub async fn handle_footnote_form(Json(payload): Json<serde_json::Value>) -> Html<String> {
    let id = payload.get("id").and_then(|v| v.as_str()).unwrap_or("");
    let content = payload
        .get("content")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let position = payload
        .get("position")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let field = form_field_keyed(
        "docs-footnote-content",
        "Note content",
        &format!(
            r#"<textarea name="content" rows="4" required style="width:100%;padding:8px;background:#0f172a;border:1px solid #334155;border-radius:4px;color:#f8fafc;margin-top:4px;font-family:inherit;resize:vertical;">{}</textarea>"#,
            html_escape(content)
        ),
    );
    Html(format!(
        r##"<form class="dc-form" hx-post="/api/docs/footnote" hx-vals='{{"doc_id":"{id}","position":{pos}}}' hx-swap="none" hx-on::after-request="if(event.detail.successful) GBDocsCloseModal(this)" style="padding:16px;display:flex;flex-direction:column;gap:12px;">
{field}
<button type="submit" style="background:#3b82f6;color:white;border:none;padding:10px;border-radius:4px;cursor:pointer;font-weight:600;" data-i18n="docs-command-insert-footnote">Insert footnote</button>
</form>"##,
        id = html_escape(id),
        pos = position,
    ))
}

pub async fn handle_endnote_form(Json(payload): Json<serde_json::Value>) -> Html<String> {
    let id = payload.get("id").and_then(|v| v.as_str()).unwrap_or("");
    let content = payload
        .get("content")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let field = form_field_keyed(
        "docs-endnote-content",
        "Endnote content",
        &format!(
            r#"<textarea name="content" rows="4" required style="width:100%;padding:8px;background:#0f172a;border:1px solid #334155;border-radius:4px;color:#f8fafc;margin-top:4px;font-family:inherit;resize:vertical;">{}</textarea>"#,
            html_escape(content)
        ),
    );
    Html(format!(
        r##"<form class="dc-form" hx-post="/api/docs/endnote" hx-vals='{{"doc_id":"{id}","position":0}}' hx-swap="none" hx-on::after-request="if(event.detail.successful) GBDocsCloseModal(this)" style="padding:16px;display:flex;flex-direction:column;gap:12px;">
{field}
<button type="submit" style="background:#3b82f6;color:white;border:none;padding:10px;border-radius:4px;cursor:pointer;font-weight:600;" data-i18n="docs-command-insert-endnote">Insert endnote</button>
</form>"##,
        id = html_escape(id),
    ))
}

pub async fn handle_track_changes_form(Json(payload): Json<serde_json::Value>) -> Html<String> {
    let id = payload.get("id").and_then(|v| v.as_str()).unwrap_or("");
    let enabled = payload
        .get("enabled")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let (body_key, body_fallback, submit_key, submit_fallback) = if enabled {
        (
            "docs-track-disable-description",
            "Disable track changes for this document.",
            "docs-track-disable-submit",
            "Disable Track Changes",
        )
    } else {
        (
            "docs-track-enable-description",
            "Enable track changes to record every edit made to the document.",
            "docs-track-enable-submit",
            "Enable Track Changes",
        )
    };
    Html(format!(
        r##"<form class="dc-form" hx-post="/api/docs/track-changes/enable" hx-vals='{{"doc_id":"{id}","enabled":{enabled}}}' hx-swap="none" hx-on::after-request="if(event.detail.successful) GBDocsCloseModal(this)" style="padding:16px;display:flex;flex-direction:column;gap:12px;">
<p style="color:#cbd5e1;font-size:13px;" data-i18n="{body_key}">{body_fallback}</p>
<button type="submit" style="background:#3b82f6;color:white;border:none;padding:10px;border-radius:4px;cursor:pointer;font-weight:600;" data-i18n="{submit_key}">{submit_fallback}</button>
</form>"##,
        id = html_escape(id),
        enabled = !enabled,
        body_key = html_escape(body_key),
        body_fallback = body_fallback,
        submit_key = html_escape(submit_key),
        submit_fallback = submit_fallback
    ))
}

pub async fn handle_compare_form(Json(payload): Json<serde_json::Value>) -> Html<String> {
    let id = payload.get("id").and_then(|v| v.as_str()).unwrap_or("");
    Html(format!(
        r##"<form class="dc-form" data-original-doc-id="{id}" onsubmit="return GBDocsCompare(event)" style="padding:16px;display:flex;flex-direction:column;gap:12px;">
<label style="color:#f8fafc;font-size:13px;"><span data-i18n="docs-compare-document-id">Document to compare (ID)</span>
<input type="text" name="modified_doc_id" required style="width:100%;padding:8px;background:#0f172a;border:1px solid #334155;border-radius:4px;color:#f8fafc;margin-top:4px;" data-i18n-placeholder="docs-compare-document-placeholder" placeholder="UUID of the second document" />
</label>
<button type="submit" style="background:#3b82f6;color:white;border:none;padding:10px;border-radius:4px;cursor:pointer;font-weight:600;" data-i18n="docs-review-compare">Compare documents</button>
<div id="compare-result" style="margin-top:8px;color:#cbd5e1;font-size:13px;"></div>
</form>"##,
        id = html_escape(id)
    ))
}

pub async fn handle_template_form(Json(payload): Json<serde_json::Value>) -> Html<String> {
    let template = payload
        .get("template")
        .and_then(|v| v.as_str())
        .unwrap_or("blank");
    // #3019 — localized labels and the shared token palette, not pt-BR hex.
    Html(format!(
        r##"<form class="dc-form" data-template="{template}" onsubmit="return GBDocsApplyTemplate(event)">
<label class="dc-form-label" data-i18n="docs-template-label">Template
<select name="template" class="dc-form-select">
<option value="blank" data-i18n="docs-forms-template-blank">Blank document</option>
<option value="meeting" data-i18n="docs-forms-template-meeting">Meeting notes</option>
<option value="report" data-i18n="docs-forms-template-report">Project report</option>
<option value="letter" data-i18n="docs-forms-template-letter">Formal letter</option>
</select>
</label>
<button type="submit" class="dc-form-primary" data-i18n="docs-forms-template-apply">Apply template</button>
</form>"##,
        template = html_escape(template)
    ))
}
