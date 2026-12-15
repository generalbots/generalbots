use super::{html_escape, t, tf, Lang};
use axum::extract::Query;
use axum::http::HeaderMap;
use axum::{response::Html, Json};
use botuifragments::ui_fragments::{
    modal_body, modal_shell, modal_shell_with_content_style,
};
use std::collections::HashMap;

pub async fn handle_share_modal(
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
    body: Option<Json<serde_json::Value>>,
) -> Html<String> {
    let lang = Lang::from_headers(&headers);
    let sheet_id = body
        .as_ref()
        .and_then(|Json(v)| v.get("id"))
        .and_then(|v| v.as_str())
        .or_else(|| query.get("id").map(String::as_str))
        .unwrap_or("");
    let name = body
        .as_ref()
        .and_then(|Json(v)| v.get("name"))
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .or_else(|| query.get("name").cloned())
        .unwrap_or_else(|| t(lang, "common.spreadsheet"));
    let id = html_escape(sheet_id);
    let body = modal_body(
        "ss",
        &format!(
            r#" hx-post="/suite/sheet/forms/share" hx-vals='{{"id":"{id}"}}' hx-trigger="load" hx-swap="innerHTML""#
        ),
        "",
    );
    Html(modal_shell_with_content_style(
        "ss",
        "share-modal",
        &tf(lang, "modal.share_title", &[("name", &html_escape(&name))]),
        480,
        "max-height:80vh;overflow-y:auto;",
        &body,
    ))
}

pub async fn handle_chart_modal(
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
    body: Option<Json<serde_json::Value>>,
) -> Html<String> {
    let lang = Lang::from_headers(&headers);
    let sheet_id = body
        .as_ref()
        .and_then(|Json(v)| v.get("id"))
        .and_then(|v| v.as_str())
        .or_else(|| query.get("id").map(String::as_str))
        .unwrap_or("");
    let id = html_escape(sheet_id);
    let body = modal_body(
        "ss",
        &format!(
            r#" hx-post="/suite/sheet/forms/chart" hx-vals='{{"id":"{id}"}}' hx-trigger="load" hx-swap="innerHTML""#
        ),
        "",
    );
    Html(modal_shell(
        "ss",
        "chart-modal",
        &t(lang, "modal.chart"),
        &body,
    ))
}

pub async fn handle_find_replace_modal(
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
    body: Option<Json<serde_json::Value>>,
) -> Html<String> {
    let lang = Lang::from_headers(&headers);
    let sheet_id = body
        .as_ref()
        .and_then(|Json(v)| v.get("id"))
        .and_then(|v| v.as_str())
        .or_else(|| query.get("id").map(String::as_str))
        .unwrap_or("");
    let id = html_escape(sheet_id);
    let body = modal_body(
        "ss",
        &format!(
            r#" hx-post="/suite/sheet/forms/find-replace" hx-vals='{{"id":"{id}"}}' hx-trigger="load" hx-swap="innerHTML""#
        ),
        "",
    );
    Html(modal_shell(
        "ss",
        "find-replace-modal",
        &t(lang, "modal.find_replace"),
        &body,
    ))
}

pub async fn handle_conditional_format_modal(
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
    body: Option<Json<serde_json::Value>>,
) -> Html<String> {
    let lang = Lang::from_headers(&headers);
    let sheet_id = body
        .as_ref()
        .and_then(|Json(v)| v.get("id"))
        .and_then(|v| v.as_str())
        .or_else(|| query.get("id").map(String::as_str))
        .unwrap_or("");
    let id = html_escape(sheet_id);
    let body = modal_body(
        "ss",
        &format!(
            r#" hx-post="/suite/sheet/forms/conditional-format" hx-vals='{{"id":"{id}"}}' hx-trigger="load" hx-swap="innerHTML""#
        ),
        "",
    );
    Html(modal_shell(
        "ss",
        "conditional-format-modal",
        &t(lang, "modal.conditional_format"),
        &body,
    ))
}

pub async fn handle_data_validation_modal(
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
    body: Option<Json<serde_json::Value>>,
) -> Html<String> {
    let lang = Lang::from_headers(&headers);
    let sheet_id = body
        .as_ref()
        .and_then(|Json(v)| v.get("id"))
        .and_then(|v| v.as_str())
        .or_else(|| query.get("id").map(String::as_str))
        .unwrap_or("");
    let id = html_escape(sheet_id);
    let body = modal_body(
        "ss",
        &format!(
            r#" hx-post="/suite/sheet/forms/data-validation" hx-vals='{{"id":"{id}"}}' hx-trigger="load" hx-swap="innerHTML""#
        ),
        "",
    );
    Html(modal_shell(
        "ss",
        "data-validation-modal",
        &t(lang, "modal.data_validation"),
        &body,
    ))
}

pub async fn handle_custom_format_modal(
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
    body: Option<Json<serde_json::Value>>,
) -> Html<String> {
    let lang = Lang::from_headers(&headers);
    let sheet_id = body
        .as_ref()
        .and_then(|Json(v)| v.get("id"))
        .and_then(|v| v.as_str())
        .or_else(|| query.get("id").map(String::as_str))
        .unwrap_or("");
    let id = html_escape(sheet_id);
    let body = modal_body(
        "ss",
        &format!(
            r#" hx-post="/suite/sheet/forms/custom-format" hx-vals='{{"id":"{id}"}}' hx-trigger="load" hx-swap="innerHTML""#
        ),
        "",
    );
    Html(modal_shell(
        "ss",
        "custom-format-modal",
        &t(lang, "modal.custom_format"),
        &body,
    ))
}

pub async fn handle_insert_image_modal(
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
    body: Option<Json<serde_json::Value>>,
) -> Html<String> {
    let lang = Lang::from_headers(&headers);
    let sheet_id = body
        .as_ref()
        .and_then(|Json(v)| v.get("id"))
        .and_then(|v| v.as_str())
        .or_else(|| query.get("id").map(String::as_str))
        .unwrap_or("");
    let id = html_escape(sheet_id);
    let body = modal_body(
        "ss",
        &format!(
            r#" hx-post="/suite/sheet/forms/insert-image" hx-vals='{{"id":"{id}"}}' hx-trigger="load" hx-swap="innerHTML""#
        ),
        "",
    );
    Html(modal_shell(
        "ss",
        "insert-image-modal",
        &t(lang, "modal.insert_image"),
        &body,
    ))
}

pub async fn handle_print_preview_modal(
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
    body: Option<Json<serde_json::Value>>,
) -> Html<String> {
    let lang = Lang::from_headers(&headers);
    let sheet_id = body
        .as_ref()
        .and_then(|Json(v)| v.get("id"))
        .and_then(|v| v.as_str())
        .or_else(|| query.get("id").map(String::as_str))
        .unwrap_or("");
    let id = html_escape(sheet_id);
    let body = modal_body(
        "ss",
        &format!(
            r#" hx-post="/suite/sheet/forms/print-preview" hx-vals='{{"id":"{id}"}}' hx-trigger="load" hx-swap="innerHTML""#
        ),
        "",
    );
    Html(modal_shell_with_content_style(
        "ss",
        "print-preview-modal",
        &t(lang, "modal.print_preview"),
        960,
        "max-height:88vh;overflow-y:auto;",
        &body,
    ))
}

pub async fn handle_ai_panel(
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
    body: Option<Json<serde_json::Value>>,
) -> Html<String> {
    let lang = Lang::from_headers(&headers);
    let sheet_id = body
        .as_ref()
        .and_then(|Json(v)| v.get("id"))
        .and_then(|v| v.as_str())
        .or_else(|| query.get("id").map(String::as_str))
        .unwrap_or("");
    let prompt = body
        .as_ref()
        .and_then(|Json(v)| v.get("prompt"))
        .and_then(|v| v.as_str())
        .or_else(|| query.get("prompt").map(String::as_str))
        .unwrap_or("");
    // #3863 — the panel is a named region with its own dismissal control. The
    // card styling and launcher-aware position live in 20_ai_panel.css and
    // 01d_ai_dismiss.js; only the accessible structure is rendered here.
    Html(format!(
        r##"<div class="ss-panel sheet-ai-panel" id="ai-panel" role="region" aria-label="{region}" data-i18n-aria-label="sheet-ai-panel" data-sheet-ai-panel="1">
<div class="sheet-ai-header">
<span class="sheet-ai-mark" aria-hidden="true">✨</span>
<h3 class="sheet-ai-title" id="ai-panel-title">{assistant}</h3>
<button type="button" class="sheet-ai-close" data-sheet-ai-close="1" aria-label="{close}" title="{close}" data-i18n-aria-label="sheet-ai-close" data-i18n-title="sheet-ai-close"><span aria-hidden="true">×</span></button>
</div>
<form hx-post="/api/sheet/ai" hx-vals='{{"id":"{id}"}}' hx-swap="none">
<textarea class="sheet-ai-prompt" name="command" placeholder="{placeholder}" rows="3" required>{prompt}</textarea>
<button type="submit" class="sheet-ai-submit">{submit}</button>
</form>
<div id="ai-response" class="sheet-ai-response" role="status" aria-live="polite" aria-atomic="true"></div>
</div>"##,
        region = t(lang, "modal.ai_region"),
        close = t(lang, "modal.ai_close"),
        assistant = t(lang, "modal.ai_assistant"),
        placeholder = t(lang, "modal.ai_placeholder"),
        submit = t(lang, "modal.ai_submit"),
        id = html_escape(sheet_id),
        prompt = html_escape(prompt)
    ))
}

pub async fn handle_advanced_ranges_panel(
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
    body: Option<Json<serde_json::Value>>,
) -> Html<String> {
    let lang = Lang::from_headers(&headers);
    let sheet_id = body
        .as_ref()
        .and_then(|Json(v)| v.get("id"))
        .and_then(|v| v.as_str())
        .or_else(|| query.get("id").map(String::as_str))
        .unwrap_or("");
    Html(format!(
        r##"<div class="ss-panel ss-advanced-actions" id="advanced-ranges-panel" data-sheet-id="{id}" style="padding:16px;">
<h3 style="color:var(--sheet-fg, #f8fafc);margin-top:0;">{title}</h3>
<p class="ss-action-status" data-sheet-action-status role="status" aria-live="polite" aria-atomic="true"></p>
<div class="ss-action-grid">
<button type="button" class="ss-action-btn ss-action-card" data-sheet-action="conditional-format" data-sheet-action-label="{cf_title}">
<strong>{cf_title}</strong>
<div class="ss-action-desc">{cf_desc}</div>
</button>
<button type="button" class="ss-action-btn ss-action-card" data-sheet-action="data-validation" data-sheet-action-label="{dv_title}">
<strong>{dv_title}</strong>
<div class="ss-action-desc">{dv_desc}</div>
</button>
<button type="button" class="ss-action-btn ss-action-card" data-sheet-action="chart" data-sheet-action-label="{charts_title}">
<strong>{charts_title}</strong>
<div class="ss-action-desc">{charts_desc}</div>
</button>
<button type="button" class="ss-action-btn ss-action-card" data-sheet-action="print-preview" data-sheet-action-label="{print_title}">
<strong>{print_title}</strong>
<div class="ss-action-desc">{print_desc}</div>
</button>
<button type="button" class="ss-action-btn ss-action-card" data-sheet-action="ai" data-sheet-action-label="{ai_title}">
<strong>{ai_title}</strong>
<div class="ss-action-desc">{ai_desc}</div>
</button>
<button type="button" class="ss-action-btn ss-action-card" data-sheet-action="find-replace" data-sheet-action-label="{find_title}">
<strong>{find_title}</strong>
<div class="ss-action-desc">{find_desc}</div>
</button>
</div>
</div>"##,
        title = t(lang, "panel.advanced.title"),
        cf_title = t(lang, "modal.conditional_format"),
        cf_desc = t(lang, "panel.advanced.cf_desc"),
        dv_title = t(lang, "modal.data_validation"),
        dv_desc = t(lang, "panel.advanced.dv_desc"),
        charts_title = t(lang, "modal.chart"),
        charts_desc = t(lang, "panel.advanced.charts_desc"),
        print_title = t(lang, "modal.print_preview"),
        print_desc = t(lang, "panel.advanced.print_desc"),
        ai_title = t(lang, "modal.ai_assistant"),
        ai_desc = t(lang, "panel.advanced.ai_desc"),
        find_title = t(lang, "modal.find_replace"),
        find_desc = t(lang, "panel.advanced.find_desc"),
        id = html_escape(sheet_id)
    ))
}
