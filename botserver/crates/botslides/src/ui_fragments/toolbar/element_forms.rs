//! Insert-element toolbar forms: text, image, shape, chart and table.
//!
//! Every form carries the deck id and the 0-based slide index in `hx-vals`, so
//! an insert lands on the slide the user was editing instead of the first one.

use crate::ui_fragments::html_escape;
use axum::{response::Html, Json};
use botuifragments::ui_fragments::form_field;
pub async fn handle_insert_element_form(Json(payload): Json<serde_json::Value>) -> Html<String> {
    let id = payload
        .get("presentation_id")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    // Each choice button must carry the deck and slide, otherwise the next
    // form has an empty presentation_id and the insert lands on the default
    // deck (or 404s when several decks exist).
    let idx = payload
        .get("slide_index")
        .and_then(|value| {
            value.as_u64().or_else(|| {
                value
                    .as_str()
                    .and_then(|text| text.trim().parse::<u64>().ok())
            })
        })
        .unwrap_or(0);
    let mut html = String::from(
        r##"<div class="sl-form" style="padding:16px;display:grid;grid-template-columns:1fr 1fr;gap:8px;">"##,
    );
    for (path, label) in [
        ("add-text", "📝 Texto"),
        ("add-image", "🖼️ Imagem"),
        ("add-shape", "🔷 Forma"),
        ("add-chart", "📊 Gráfico"),
        ("add-table", "📋 Tabela"),
    ] {
        html.push_str(&format!(
            r##"<button hx-post="/suite/slides/modals/{path}" hx-vals='{{"presentation_id":"{id}","slide_index":"{idx}"}}' hx-target="#slides-modal-container" hx-swap="innerHTML" style="padding:16px;background:#0f172a;border:1px solid #334155;border-radius:6px;color:#f8fafc;cursor:pointer;text-align:center;">{label}</button>"##,
            id = html_escape(id),
            idx = idx
        ));
    }
    html.push_str(
        r##"<button onclick="alert('Use a opção Vídeo do menu Inserir')" style="padding:16px;background:#0f172a;border:1px solid #334155;border-radius:6px;color:#f8fafc;cursor:pointer;text-align:center;">🎬 Vídeo</button></div>"##,
    );
    Html(html)
}

pub async fn handle_add_text_form(Json(payload): Json<serde_json::Value>) -> Html<String> {
    let id = payload
        .get("presentation_id")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let idx = payload
        .get("slide_index")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    Html(format!(
        r##"<form class="sl-form" hx-post="/api/slides/element/add" hx-vals='{{"presentation_id":"{id}","slide_index":"{idx}","element_type":"text"}}' hx-swap="none" hx-on::after-request="if(event.detail.successful) afterSlideInsert(this)" style="padding:16px;display:flex;flex-direction:column;gap:12px;">
<label style="color:#f8fafc;font-size:13px;">Texto
<textarea name="text" rows="3" required style="width:100%;padding:8px;background:#0f172a;border:1px solid #334155;border-radius:4px;color:#f8fafc;margin-top:4px;font-family:inherit;resize:vertical;"></textarea>
</label>
<div style="display:grid;grid-template-columns:1fr 1fr;gap:8px;">
<label style="color:#f8fafc;font-size:13px;">Tamanho fonte
<input type="number" name="font_size" value="18" min="8" max="120" style="width:100%;padding:8px;background:#0f172a;border:1px solid #334155;border-radius:4px;color:#f8fafc;margin-top:4px;" />
</label>
<label style="color:#f8fafc;font-size:13px;">Cor
<input type="color" name="color" value="#f8fafc" style="width:100%;height:36px;background:#0f172a;border:1px solid #334155;border-radius:4px;margin-top:4px;" />
</label>
</div>
<button type="submit" style="background:#3b82f6;color:white;border:none;padding:10px;border-radius:4px;cursor:pointer;font-weight:600;">Adicionar Texto</button>
</form>"##,
        id = html_escape(id),
        idx = idx
    ))
}

pub async fn handle_add_image_form(Json(payload): Json<serde_json::Value>) -> Html<String> {
    let id = payload
        .get("presentation_id")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let idx = payload
        .get("slide_index")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let field = form_field(
        "URL da imagem",
        r#"<input type="url" name="url" placeholder="https://exemplo.com/imagem.jpg" required style="width:100%;padding:8px;background:#0f172a;border:1px solid #334155;border-radius:4px;color:#f8fafc;margin-top:4px;" />"#,
    );
    Html(format!(
        r##"<form class="sl-form" hx-post="/api/slides/media" hx-vals='{{"presentation_id":"{id}","slide_index":"{idx}"}}' hx-swap="none" hx-on::after-request="if(event.detail.successful) afterSlideInsert(this)" style="padding:16px;display:flex;flex-direction:column;gap:12px;">
{field}
<button type="submit" style="background:#3b82f6;color:white;border:none;padding:10px;border-radius:4px;cursor:pointer;font-weight:600;">Inserir Imagem</button>
</form>"##,
        id = html_escape(id),
        idx = idx
    ))
}

pub async fn handle_add_shape_form(Json(payload): Json<serde_json::Value>) -> Html<String> {
    let id = payload
        .get("presentation_id")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let idx = payload
        .get("slide_index")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    Html(format!(
        r##"<form class="sl-form" hx-post="/api/slides/element/add" hx-vals='{{"presentation_id":"{id}","slide_index":"{idx}","element_type":"shape"}}' hx-swap="none" hx-on::after-request="if(event.detail.successful) afterSlideInsert(this)" style="padding:16px;display:flex;flex-direction:column;gap:12px;">
<label style="color:#f8fafc;font-size:13px;">Forma
<select name="shape_type" style="width:100%;padding:8px;background:#0f172a;border:1px solid #334155;border-radius:4px;color:#f8fafc;margin-top:4px;">
<option value="rectangle">Retângulo</option>
<option value="circle">Círculo</option>
<option value="triangle">Triângulo</option>
<option value="star">Estrela</option>
<option value="arrow">Seta</option>
<option value="line">Linha</option>
</select>
</label>
<label style="color:#f8fafc;font-size:13px;">Cor de preenchimento
<input type="color" name="fill" value="#3b82f6" style="width:100%;height:36px;background:#0f172a;border:1px solid #334155;border-radius:4px;margin-top:4px;" />
</label>
<button type="submit" style="background:#3b82f6;color:white;border:none;padding:10px;border-radius:4px;cursor:pointer;font-weight:600;">Adicionar Forma</button>
</form>"##,
        id = html_escape(id),
        idx = idx
    ))
}

pub async fn handle_add_chart_form(Json(payload): Json<serde_json::Value>) -> Html<String> {
    let id = payload
        .get("presentation_id")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let idx = payload
        .get("slide_index")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    Html(format!(
        r##"<form class="sl-form" hx-post="/api/slides/element/add" hx-vals='{{"presentation_id":"{id}","slide_index":"{idx}","element_type":"chart"}}' hx-swap="none" hx-on::after-request="if(event.detail.successful) afterSlideInsert(this)" style="padding:16px;display:flex;flex-direction:column;gap:12px;">
<label style="color:#f8fafc;font-size:13px;">Tipo
<select name="chart_type" style="width:100%;padding:8px;background:#0f172a;border:1px solid #334155;border-radius:4px;color:#f8fafc;margin-top:4px;">
<option value="bar">Barras</option>
<option value="line">Linhas</option>
<option value="pie">Pizza</option>
<option value="doughnut">Rosca</option>
<option value="area">Área</option>
</select>
</label>
<label style="color:#f8fafc;font-size:13px;">Título
<input type="text" name="chart_title" style="width:100%;padding:8px;background:#0f172a;border:1px solid #334155;border-radius:4px;color:#f8fafc;margin-top:4px;" />
</label>
<label style="color:#f8fafc;font-size:13px;">Dados (JSON: {{labels: [], datasets: [{{label, data, color}}]}})
<textarea name="data" rows="3" placeholder='{{"labels":["A","B","C"],"datasets":[{{"label":"X","data":[1,2,3],"color":"#3b82f6"}}]}}' style="width:100%;padding:8px;background:#0f172a;border:1px solid #334155;border-radius:4px;color:#cbd5e1;margin-top:4px;font-family:monospace;font-size:11px;resize:vertical;">{{}}</textarea>
</label>
<button type="submit" style="background:#3b82f6;color:white;border:none;padding:10px;border-radius:4px;cursor:pointer;font-weight:600;">Adicionar Gráfico</button>
</form>"##,
        id = html_escape(id),
        idx = idx
    ))
}

pub async fn handle_add_table_form(Json(payload): Json<serde_json::Value>) -> Html<String> {
    let id = payload
        .get("presentation_id")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let idx = payload
        .get("slide_index")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    Html(format!(
        r##"<form class="sl-form" hx-post="/api/slides/element/add" hx-vals='{{"presentation_id":"{id}","slide_index":"{idx}","element_type":"table"}}' hx-swap="none" hx-on::after-request="if(event.detail.successful) afterSlideInsert(this)" style="padding:16px;display:flex;flex-direction:column;gap:12px;">
<div style="display:grid;grid-template-columns:1fr 1fr;gap:8px;">
<label style="color:#f8fafc;font-size:13px;">Linhas
<input type="number" name="rows" value="3" min="1" max="20" style="width:100%;padding:8px;background:#0f172a;border:1px solid #334155;border-radius:4px;color:#f8fafc;margin-top:4px;" />
</label>
<label style="color:#f8fafc;font-size:13px;">Colunas
<input type="number" name="cols" value="3" min="1" max="10" style="width:100%;padding:8px;background:#0f172a;border:1px solid #334155;border-radius:4px;color:#f8fafc;margin-top:4px;" />
</label>
</div>
<label style="color:#f8fafc;font-size:13px;">Cabeçalhos (separados por vírgula)
<input type="text" name="headers" placeholder="Col A, Col B, Col C" style="width:100%;padding:8px;background:#0f172a;border:1px solid #334155;border-radius:4px;color:#f8fafc;margin-top:4px;" />
</label>
<button type="submit" style="background:#3b82f6;color:white;border:none;padding:10px;border-radius:4px;cursor:pointer;font-weight:600;">Adicionar Tabela</button>
</form>"##,
        id = html_escape(id),
        idx = idx
    ))
}
