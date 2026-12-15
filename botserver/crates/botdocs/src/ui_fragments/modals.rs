use super::html_escape;
use crate::auth::DocUser;
use crate::state::DocState;
use axum::{extract::State, response::Html, Json};
use botuifragments::ui_fragments::{form_field, modal_body, modal_shell, modal_shell_width};
use std::sync::Arc;

// #4122 — the article Share button posts only the document id, so the
// intermediate dialog used to fall back to "Documento" while the toolbar and
// the final Share dialog named the renamed file. Resolve the stored title from
// the id instead of keeping a second, stale copy in the button payload.
async fn share_title(
    state: &DocState,
    user: &DocUser,
    doc_id: &str,
    requested: Option<&str>,
) -> String {
    if let Some(title) = requested.map(str::trim).filter(|title| !title.is_empty()) {
        return title.to_string();
    }
    if doc_id.is_empty() {
        return "Documento".to_string();
    }
    let own = match crate::storage_drive::load_document_from_drive(state, user.id(), doc_id).await {
        Ok(Some(doc)) => Some(doc.title),
        Ok(None) => None,
        Err(error) => {
            log::warn!("docs: share title lookup failed for {doc_id}: {error}");
            None
        }
    };
    let shared = match own {
        Some(title) => Some(title),
        None => match crate::handlers_api::export::export_acl::shared_owner_namespace(
            state, user, doc_id,
        ) {
            Some(owner_id) => {
                match crate::storage_drive::load_document_from_drive(
                    state,
                    &owner_id,
                    doc_id,
                )
                .await
                {
                    Ok(Some(doc)) => Some(doc.title),
                    _ => None,
                }
            }
            None => None,
        },
    };
    match shared {
        Some(title) if !title.trim().is_empty() => title,
        _ => "Documento".to_string(),
    }
}

pub async fn handle_share_modal(
    State(state): State<Arc<DocState>>,
    user: DocUser,
    Json(payload): Json<serde_json::Value>,
) -> Html<String> {
    let doc_id = payload.get("id").and_then(|v| v.as_str()).unwrap_or("");
    let requested = payload.get("title").and_then(|v| v.as_str());
    let title = share_title(&state, &user, doc_id, requested).await;
    let escaped = html_escape(&title);
    let body = modal_body(
        "dc",
        r#" style="padding:16px;display:flex;flex-direction:column;gap:10px;""#,
        &format!(
            r#"
<p style="margin:0;color:#cbd5e1;font-size:13px;">Share "{escaped}" with your team and choose who can view, comment or edit.</p>
<button type="button" onclick="this.closest('.dc-modal').remove(); if(window.openDocShare) openDocShare();" style="background:#3b82f6;color:white;border:none;padding:10px;border-radius:4px;cursor:pointer;font-weight:600;">Abrir compartilhamento</button>
"#
        ),
    );
    Html(modal_shell(
        "dc",
        "share-modal",
        &format!("Compartilhar \"{escaped}\""),
        &body,
    ))
}

pub async fn handle_ai_modal(Json(payload): Json<serde_json::Value>) -> Html<String> {
    // #3861 — the source passage lives in one mounted form. Action buttons
    // change that form instead of re-fetching the whole modal body.
    let id = html_escape(payload.get("id").and_then(|v| v.as_str()).unwrap_or(""));
    let body = modal_body(
        "dc",
        "",
        &format!(
            r##"
<div class="docs-ai-actions" role="group" data-i18n-aria-label="docs-ai-actions">
<button type="button" class="docs-ai-action" data-docs-ai-action="summarize" data-i18n="docs-ai-action-summarize" aria-pressed="false">Summarize</button>
<button type="button" class="docs-ai-action" data-docs-ai-action="expand" data-i18n="docs-ai-action-expand" aria-pressed="false">Expand</button>
<button type="button" class="docs-ai-action" data-docs-ai-action="improve" data-i18n="docs-ai-action-improve" aria-pressed="true">Improve</button>
<button type="button" class="docs-ai-action" data-docs-ai-action="simplify" data-i18n="docs-ai-action-simplify" aria-pressed="false">Simplify</button>
</div>
<div id="docs-ai-form-host" hx-post="/suite/docs/forms/ai" hx-vals='{{"id":"{id}"}}' hx-trigger="load" hx-target="#docs-ai-form-host" hx-swap="innerHTML"></div>
"##
        ),
    );
    Html(modal_shell_width(
        "dc",
        "ai-modal",
        "✨ Assistente IA",
        560,
        &body,
    ))
}

pub async fn handle_find_replace_modal(Json(payload): Json<serde_json::Value>) -> Html<String> {
    let id = html_escape(payload.get("id").and_then(|v| v.as_str()).unwrap_or(""));
    let body = modal_body(
        "dc",
        &format!(
            r#" hx-post="/suite/docs/forms/find-replace" hx-vals='{{"id":"{id}"}}' hx-trigger="load" hx-swap="innerHTML""#
        ),
        "",
    );
    Html(modal_shell(
        "dc",
        "find-replace-modal",
        "Localizar e Substituir",
        &body,
    ))
}

pub async fn handle_footnote_modal(Json(payload): Json<serde_json::Value>) -> Html<String> {
    let id = html_escape(payload.get("id").and_then(|v| v.as_str()).unwrap_or(""));
    let position = payload
        .get("position")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let body = modal_body(
        "dc",
        &format!(
            r#" hx-post="/suite/docs/forms/footnote" hx-vals='{{"id":"{id}","position":"{position}"}}' hx-trigger="load" hx-swap="innerHTML""#
        ),
        "",
    );
    Html(modal_shell(
        "dc",
        "footnote-modal",
        "Inserir Nota de Rodapé",
        &body,
    ))
}

pub async fn handle_endnote_modal(Json(payload): Json<serde_json::Value>) -> Html<String> {
    let id = html_escape(payload.get("id").and_then(|v| v.as_str()).unwrap_or(""));
    let body = modal_body(
        "dc",
        &format!(
            r#" hx-post="/suite/docs/forms/endnote" hx-vals='{{"id":"{id}"}}' hx-trigger="load" hx-swap="innerHTML""#
        ),
        "",
    );
    Html(modal_shell(
        "dc",
        "endnote-modal",
        "Inserir Nota Final",
        &body,
    ))
}

pub async fn handle_track_changes_modal(Json(payload): Json<serde_json::Value>) -> Html<String> {
    let id = html_escape(payload.get("id").and_then(|v| v.as_str()).unwrap_or(""));
    let enabled = payload
        .get("enabled")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let body = modal_body(
        "dc",
        &format!(
            r#" hx-post="/suite/docs/forms/track-changes" hx-vals='{{"id":"{id}","enabled":"{enabled}"}}' hx-trigger="load" hx-swap="innerHTML""#
        ),
        "",
    );
    Html(modal_shell(
        "dc",
        "track-changes-modal",
        "Controle de Alterações",
        &body,
    ))
}

pub async fn handle_compare_modal(Json(payload): Json<serde_json::Value>) -> Html<String> {
    let id = html_escape(payload.get("id").and_then(|v| v.as_str()).unwrap_or(""));
    let body = modal_body(
        "dc",
        &format!(
            r#" hx-post="/suite/docs/forms/compare" hx-vals='{{"id":"{id}"}}' hx-trigger="load" hx-swap="innerHTML""#
        ),
        "",
    );
    Html(modal_shell(
        "dc",
        "compare-modal",
        "Comparar Documentos",
        &body,
    ))
}

pub async fn handle_template_modal(Json(payload): Json<serde_json::Value>) -> Html<String> {
    let id = html_escape(payload.get("id").and_then(|v| v.as_str()).unwrap_or(""));
    // #3019 — the picker is server-rendered, so every visible string carries a
    // data-i18n key (the shell's i18n pass re-runs on htmx:afterSwap) and the
    // styling lives in docs-forms.css instead of inline pt-BR hex colours.
    let cards = [
        ("blank", "docs-forms-template-blank", "Blank document",
         "docs-template-blank-desc", "An empty page ready to write."),
        ("meeting", "docs-forms-template-meeting", "Meeting notes",
         "docs-template-meeting-desc", "Agenda, decisions and action items."),
        ("report", "docs-forms-template-report", "Project report",
         "docs-template-report-desc", "Cover, executive summary, metrics, conclusion."),
        ("letter", "docs-forms-template-letter", "Formal letter",
         "docs-template-letter-desc", "Business letter with header and signature."),
    ];
    let mut buttons = String::new();
    for (slug, name_key, name_fallback, desc_key, desc_fallback) in cards {
        buttons.push_str(&format!(
            r#"<button type="button" class="dc-template-card" onclick="GBDocsApplyTemplateByName('{slug}')"><span class="dc-template-card-title" data-i18n="{name_key}">{name_fallback}</span><span class="dc-template-card-desc" data-i18n="{desc_key}">{desc_fallback}</span></button>"#
        ));
    }
    let body = modal_body("dc", "", &format!(r#"<div class="dc-template-grid">{buttons}</div>"#));
    Html(modal_shell_width(
        "dc",
        "template-modal",
        r#"<span data-i18n="docs-template-pick">Choose Template</span>"#,
        640,
        &body,
    ))
}

pub async fn handle_comment_reply_modal(Json(payload): Json<serde_json::Value>) -> Html<String> {
    let id = html_escape(payload.get("id").and_then(|v| v.as_str()).unwrap_or(""));
    let comment_id = html_escape(
        payload
            .get("comment_id")
            .and_then(|v| v.as_str())
            .unwrap_or(""),
    );
    let body = modal_body(
        "dc",
        r#" style="padding:16px;""#,
        &format!(
            r#"
<form hx-post="/api/docs/comment/reply" hx-vals='{{"doc_id":"{id}","comment_id":"{comment_id}"}}' hx-swap="none" hx-on::after-request="if(event.detail.successful) GBDocsCloseModal(this)" style="display:flex;flex-direction:column;gap:12px;">
<textarea name="content" required rows="4" placeholder="Sua resposta" style="width:100%;padding:8px;background:#0f172a;border:1px solid #334155;border-radius:4px;color:#f8fafc;font-family:inherit;resize:vertical;"></textarea>
<button type="submit" style="background:#3b82f6;color:white;border:none;padding:10px;border-radius:4px;cursor:pointer;font-weight:600;">Responder</button>
</form>
"#
        ),
    );
    Html(modal_shell(
        "dc",
        "comment-reply-modal",
        "Responder Comentário",
        &body,
    ))
}

pub async fn handle_style_modal(Json(payload): Json<serde_json::Value>) -> Html<String> {
    let id = html_escape(payload.get("id").and_then(|v| v.as_str()).unwrap_or(""));
    let name = form_field(
        "Nome do estilo",
        r#"<input type="text" name="name" required style="width:100%;padding:8px;background:#0f172a;border:1px solid #334155;border-radius:4px;color:#f8fafc;margin-top:4px;" />"#,
    );
    let kind = form_field(
        "Tipo",
        r#"<select name="style_type" style="width:100%;padding:8px;background:#0f172a;border:1px solid #334155;border-radius:4px;color:#f8fafc;margin-top:4px;">
<option value="paragraph">Parágrafo</option>
<option value="character">Caractere</option>
<option value="heading">Cabeçalho</option>
<option value="list">Lista</option>
</select>"#,
    );
    let based_on = form_field(
        "Baseado em",
        r#"<input type="text" name="based_on" value="Normal" style="width:100%;padding:8px;background:#0f172a;border:1px solid #334155;border-radius:4px;color:#f8fafc;margin-top:4px;" />"#,
    );
    let size = form_field(
        "Tamanho da fonte (pt)",
        r#"<input type="number" name="font_size" value="12" min="6" max="72" style="width:100%;padding:8px;background:#0f172a;border:1px solid #334155;border-radius:4px;color:#f8fafc;margin-top:4px;" />"#,
    );
    let body = modal_body(
        "dc",
        r#" style="padding:16px;""#,
        &format!(
            r#"
<form hx-post="/api/docs/style" hx-vals='{{"doc_id":"{id}"}}' hx-swap="none" hx-on::after-request="if(event.detail.successful) GBDocsCloseModal(this)" style="display:flex;flex-direction:column;gap:12px;">
{name}
{kind}
{based_on}
{size}
<button type="submit" style="background:#3b82f6;color:white;border:none;padding:10px;border-radius:4px;cursor:pointer;font-weight:600;">Criar Estilo</button>
</form>
"#
        ),
    );
    Html(modal_shell("dc", "style-modal", "Criar Estilo", &body))
}
