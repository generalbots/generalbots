use super::html_escape;
use axum::{response::Html, Json};
use botuifragments::ui_fragments::{modal_body, modal_shell, modal_shell_width};

pub async fn handle_share_modal(Json(payload): Json<serde_json::Value>) -> Html<String> {
    let id = html_escape(
        payload
            .get("presentation_id")
            .and_then(|v| v.as_str())
            .unwrap_or(""),
    );
    let name = payload
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("Apresentação");
    let body = modal_body(
        "sl",
        &format!(
            r#" hx-post="/suite/slides/forms/share" hx-vals='{{"presentation_id":"{id}"}}' hx-trigger="load" hx-swap="innerHTML""#
        ),
        "",
    );
    Html(modal_shell(
        "sl",
        "share-modal",
        &format!("Compartilhar \"{}\"", html_escape(name)),
        &body,
    ))
}

pub async fn handle_ai_modal(Json(payload): Json<serde_json::Value>) -> Html<String> {
    let id = payload
        .get("presentation_id")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    // #3842 — bind the slide that was open when the dialog appeared. The AI
    // request expects `slide_index`; the shell's `current_slide` alias is
    // rewritten by the editor bridge but is not part of the endpoint.
    let mut values = serde_json::json!({ "presentation_id": id });
    let slide_index = super::slide_index(&payload);
    if let Some(index) = slide_index {
        values["slide_index"] = serde_json::json!(index);
    }
    let values = html_escape(&values.to_string());
    let deck_attr = html_escape(id);
    let slide_attr = slide_index.map_or_else(String::new, |i| i.to_string());
    // #3862 — the body keeps the request values and the user-facing retry
    // strings so `04b_ai_dialog.js` can repeat the load after a transport
    // failure without rebuilding the form. The loading label lives inside the
    // swap target, so htmx replaces it with the form on success.
    Html(format!(
        r##"<div class="sl-modal" id="ai-modal" role="dialog" aria-modal="true" aria-labelledby="ai-modal-title" tabindex="-1" data-gb-keyboard-overlay="ai" style="position:fixed;top:0;left:0;right:0;bottom:0;background:rgba(0,0,0,0.7);z-index:1000;display:flex;align-items:center;justify-content:center;">
<div class="sl-modal-content" style="background:#1e293b;border:1px solid #4338ca;border-radius:8px;max-width:560px;width:90%;">
<div class="sl-modal-header" style="padding:16px;border-bottom:1px solid #4338ca;display:flex;justify-content:space-between;align-items:center;">
<h3 id="ai-modal-title" style="margin:0;color:#c7d2fe;">✨ Criar com IA</h3>
<button type="button" data-slides-ai-close="1" aria-label="Fechar assistente" title="Fechar assistente" style="background:none;border:none;color:#94a3b8;cursor:pointer;font-size:20px;min-width:44px;min-height:44px;display:flex;align-items:center;justify-content:center;border-radius:4px;">×</button>
</div>
<div class="sl-modal-body" id="ai-modal-body" hx-post="/suite/slides/forms/ai" hx-vals='{values}' hx-trigger="load" hx-swap="innerHTML" data-ai-form-url="/suite/slides/forms/ai" data-ai-presentation-id="{deck_attr}" data-ai-slide-index="{slide_attr}" data-ai-error="Não foi possível abrir o assistente" data-ai-retry="Tentar novamente"><p id="ai-modal-loading" role="status" aria-live="polite" style="margin:0;padding:16px;color:#cbd5e1;font-size:13px;">Carregando formulário…</p></div>
<div id="ai-result" role="status" aria-live="polite" style="margin:0 16px 16px;padding:8px;background:#0f172a;border-radius:4px;min-height:80px;color:#cbd5e1;font-size:13px;"></div>
</div>
</div>"##
    ))
}

pub async fn handle_new_slide_modal(Json(payload): Json<serde_json::Value>) -> Html<String> {
    let id = html_escape(&super::deck_id(&payload));
    // The dialog's position box defaults to "right after the slide on screen"
    // (UAT SLIDE-02). The request already carries that index, so the modal
    // forwards it to the form instead of relying on a JavaScript rewrite that
    // never runs when the app is opened without the slides modules.
    let mut values = serde_json::json!({ "presentation_id": id });
    if let Some(index) = super::slide_index(&payload) {
        values["slide_index"] = serde_json::json!(index);
    }
    let values = html_escape(&values.to_string());
    let body = modal_body(
        "sl",
        &format!(
            r#" hx-post="/suite/slides/forms/new-slide" hx-vals='{values}' hx-trigger="load" hx-swap="innerHTML""#
        ),
        "",
    );
    Html(modal_shell_width(
        "sl",
        "new-slide-modal",
        "Adicionar Slide",
        560,
        &body,
    ))
}

pub async fn handle_insert_element_modal(Json(payload): Json<serde_json::Value>) -> Html<String> {
    let id = html_escape(
        payload
            .get("presentation_id")
            .and_then(|v| v.as_str())
            .unwrap_or(""),
    );
    let idx = payload
        .get("slide_index")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let body = modal_body(
        "sl",
        &format!(
            r#" hx-post="/suite/slides/forms/insert-element" hx-vals='{{"presentation_id":"{id}","slide_index":"{idx}"}}' hx-trigger="load" hx-swap="innerHTML""#
        ),
        "",
    );
    Html(modal_shell_width(
        "sl",
        "insert-element-modal",
        "Inserir Elemento",
        560,
        &body,
    ))
}

pub async fn handle_add_text_modal(Json(payload): Json<serde_json::Value>) -> Html<String> {
    let id = html_escape(
        payload
            .get("presentation_id")
            .and_then(|v| v.as_str())
            .unwrap_or(""),
    );
    let idx = payload
        .get("slide_index")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let body = modal_body(
        "sl",
        &format!(
            r#" hx-post="/suite/slides/forms/add-text" hx-vals='{{"presentation_id":"{id}","slide_index":"{idx}"}}' hx-trigger="load" hx-swap="innerHTML""#
        ),
        "",
    );
    Html(modal_shell(
        "sl",
        "add-text-modal",
        "Adicionar Texto",
        &body,
    ))
}

pub async fn handle_add_image_modal(Json(payload): Json<serde_json::Value>) -> Html<String> {
    let id = html_escape(
        payload
            .get("presentation_id")
            .and_then(|v| v.as_str())
            .unwrap_or(""),
    );
    let body = modal_body(
        "sl",
        &format!(
            r#" hx-post="/suite/slides/forms/add-image" hx-vals='{{"presentation_id":"{id}"}}' hx-trigger="load" hx-swap="innerHTML""#
        ),
        "",
    );
    Html(modal_shell(
        "sl",
        "add-image-modal",
        "Adicionar Imagem",
        &body,
    ))
}

pub async fn handle_add_shape_modal(Json(payload): Json<serde_json::Value>) -> Html<String> {
    let id = html_escape(
        payload
            .get("presentation_id")
            .and_then(|v| v.as_str())
            .unwrap_or(""),
    );
    let idx = payload
        .get("slide_index")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let body = modal_body(
        "sl",
        &format!(
            r#" hx-post="/suite/slides/forms/add-shape" hx-vals='{{"presentation_id":"{id}","slide_index":"{idx}"}}' hx-trigger="load" hx-swap="innerHTML""#
        ),
        "",
    );
    Html(modal_shell(
        "sl",
        "add-shape-modal",
        "Adicionar Forma",
        &body,
    ))
}

pub async fn handle_add_chart_modal(Json(payload): Json<serde_json::Value>) -> Html<String> {
    let id = html_escape(
        payload
            .get("presentation_id")
            .and_then(|v| v.as_str())
            .unwrap_or(""),
    );
    let idx = payload
        .get("slide_index")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let body = modal_body(
        "sl",
        &format!(
            r#" hx-post="/suite/slides/forms/add-chart" hx-vals='{{"presentation_id":"{id}","slide_index":"{idx}"}}' hx-trigger="load" hx-swap="innerHTML""#
        ),
        "",
    );
    Html(modal_shell(
        "sl",
        "add-chart-modal",
        "Adicionar Gráfico",
        &body,
    ))
}

pub async fn handle_add_table_modal(Json(payload): Json<serde_json::Value>) -> Html<String> {
    let id = html_escape(
        payload
            .get("presentation_id")
            .and_then(|v| v.as_str())
            .unwrap_or(""),
    );
    let idx = payload
        .get("slide_index")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let body = modal_body(
        "sl",
        &format!(
            r#" hx-post="/suite/slides/forms/add-table" hx-vals='{{"presentation_id":"{id}","slide_index":"{idx}"}}' hx-trigger="load" hx-swap="innerHTML""#
        ),
        "",
    );
    Html(modal_shell(
        "sl",
        "add-table-modal",
        "Adicionar Tabela",
        &body,
    ))
}

pub async fn handle_notes_modal(Json(payload): Json<serde_json::Value>) -> Html<String> {
    let id = html_escape(
        payload
            .get("presentation_id")
            .and_then(|v| v.as_str())
            .unwrap_or(""),
    );
    let idx = payload
        .get("slide_index")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let notes = html_escape(payload.get("notes").and_then(|v| v.as_str()).unwrap_or(""));
    let body = modal_body(
        "sl",
        &format!(
            r#" hx-post="/suite/slides/forms/notes" hx-vals='{{"presentation_id":"{id}","slide_index":"{idx}","notes":"{notes}"}}' hx-trigger="load" hx-swap="innerHTML""#
        ),
        "",
    );
    Html(modal_shell_width(
        "sl",
        "notes-modal",
        "<span data-i18n=\"slides-notes-modal-title\">Presenter notes</span>",
        560,
        &body,
    ))
}

pub async fn handle_background_modal(Json(payload): Json<serde_json::Value>) -> Html<String> {
    let id = html_escape(
        payload
            .get("presentation_id")
            .and_then(|v| v.as_str())
            .unwrap_or(""),
    );
    let body = modal_body(
        "sl",
        &format!(
            r#" hx-post="/suite/slides/forms/background" hx-vals='{{"presentation_id":"{id}"}}' hx-trigger="load" hx-swap="innerHTML""#
        ),
        "",
    );
    Html(modal_shell(
        "sl",
        "background-modal",
        "🎨 Fundo do Slide",
        &body,
    ))
}

pub async fn handle_transition_modal(Json(payload): Json<serde_json::Value>) -> Html<String> {
    let id = html_escape(
        payload
            .get("presentation_id")
            .and_then(|v| v.as_str())
            .unwrap_or(""),
    );
    let idx = payload
        .get("slide_index")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let ttype = html_escape(
        payload
            .get("transition_type")
            .and_then(|v| v.as_str())
            .unwrap_or("fade"),
    );
    let body = modal_body(
        "sl",
        &format!(
            r#" hx-post="/suite/slides/forms/transition" hx-vals='{{"presentation_id":"{id}","slide_index":"{idx}","transition_type":"{ttype}"}}' hx-trigger="load" hx-swap="innerHTML""#
        ),
        "",
    );
    Html(modal_shell(
        "sl",
        "transition-modal",
        &format!("✨ Transição: {ttype}"),
        &body,
    ))
}

pub async fn handle_animation_modal(Json(payload): Json<serde_json::Value>) -> Html<String> {
    let id = html_escape(
        payload
            .get("presentation_id")
            .and_then(|v| v.as_str())
            .unwrap_or(""),
    );
    let atype = html_escape(
        payload
            .get("type")
            .and_then(|v| v.as_str())
            .unwrap_or("fade_in"),
    );
    let body = modal_body(
        "sl",
        &format!(
            r#" hx-post="/suite/slides/forms/animation" hx-vals='{{"presentation_id":"{id}","type":"{atype}"}}' hx-trigger="load" hx-swap="innerHTML""#
        ),
        "",
    );
    Html(modal_shell(
        "sl",
        "animation-modal",
        &format!("🎬 Animação: {atype}"),
        &body,
    ))
}

pub async fn handle_export_modal(Json(payload): Json<serde_json::Value>) -> Html<String> {
    let id = html_escape(
        payload
            .get("presentation_id")
            .and_then(|v| v.as_str())
            .unwrap_or(""),
    );
    let body = modal_body(
        "sl",
        &format!(
            r#" hx-post="/suite/slides/forms/export" hx-vals='{{"presentation_id":"{id}"}}' hx-trigger="load" hx-swap="innerHTML""#
        ),
        "",
    );
    Html(modal_shell(
        "sl",
        "export-modal",
        "📥 Exportar Apresentação",
        &body,
    ))
}

pub async fn handle_master_modal(Json(payload): Json<serde_json::Value>) -> Html<String> {
    let id = html_escape(
        payload
            .get("presentation_id")
            .and_then(|v| v.as_str())
            .unwrap_or(""),
    );
    let body = modal_body(
        "sl",
        &format!(
            r#" hx-post="/suite/slides/forms/master" hx-vals='{{"presentation_id":"{id}"}}' hx-trigger="load" hx-swap="innerHTML""#
        ),
        "",
    );
    Html(modal_shell("sl", "master-modal", "📐 Slide Mestre", &body))
}
