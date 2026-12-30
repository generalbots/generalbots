//! Insert-element toolbar forms: text, image, shape, chart and table.
//!
//! Every form carries the deck id and the 0-based slide index in `hx-vals`, so
//! an insert lands on the slide the user was editing instead of the first one.

use crate::ui_fragments::html_escape;
use axum::{response::Html, Json};
use botuifragments::ui_fragments::form_field_keyed;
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
    for (path, emoji, label_key, label) in [
        ("add-text", "📝", "slides-insert-text-label", "Text"),
        ("add-image", "🖼️", "slides-shared-image", "Image"),
        ("add-shape", "🔷", "slides-element-shape", "Shape"),
        ("add-chart", "📊", "slides-shared-chart", "Chart"),
        ("add-table", "📋", "slides-shared-table", "Table"),
    ] {
        html.push_str(&format!(
            r##"<button hx-post="/suite/slides/modals/{path}" hx-vals='{{"presentation_id":"{id}","slide_index":"{idx}"}}' hx-target="#slides-modal-container" hx-swap="innerHTML" style="padding:16px;background:#0f172a;border:1px solid #334155;border-radius:6px;color:#f8fafc;cursor:pointer;text-align:center;">{emoji} <span data-i18n="{label_key}">{label}</span></button>"##,
            path = path,
            id = html_escape(id),
            idx = idx,
            emoji = emoji,
            label_key = html_escape(label_key),
            label = html_escape(label),
        ));
    }
    html.push_str(
        r##"<span id="slides-insert-video-hint" hidden data-i18n="slides-insert-video-hint">Use the Video option from the Insert menu.</span><button type="button" onclick="var h=document.getElementById('slides-insert-video-hint');if(h)alert(h.textContent)" style="padding:16px;background:#0f172a;border:1px solid #334155;border-radius:6px;color:#f8fafc;cursor:pointer;text-align:center;">🎬 <span data-i18n="slides-insert-video">Video</span></button></div>"##,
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
        r##"<form class="sl-form" hx-post="/suite/slides/forms/insert-apply" hx-target="#slides-content" hx-swap="innerHTML" hx-vals='{{"presentation_id":"{id}","slide_index":"{idx}","element_type":"text"}}' style="padding:16px;display:flex;flex-direction:column;gap:12px;">
<label style="color:#f8fafc;font-size:13px;"><span data-i18n="slides-insert-text-label">Text</span>
<textarea name="text" rows="3" required style="width:100%;padding:8px;background:#0f172a;border:1px solid #334155;border-radius:4px;color:#f8fafc;margin-top:4px;font-family:inherit;resize:vertical;"></textarea>
</label>
<div style="display:grid;grid-template-columns:1fr 1fr;gap:8px;">
<label style="color:#f8fafc;font-size:13px;"><span data-i18n="slides-font-size">Font size</span>
<input type="number" name="font_size" value="18" min="8" max="120" style="width:100%;padding:8px;background:#0f172a;border:1px solid #334155;border-radius:4px;color:#f8fafc;margin-top:4px;" />
</label>
<label style="color:#f8fafc;font-size:13px;"><span data-i18n="slides-color-label">Colour</span>
<input type="color" name="color" value="#f8fafc" style="width:100%;height:36px;background:#0f172a;border:1px solid #334155;border-radius:4px;margin-top:4px;" />
</label>
</div>
<button type="submit" style="background:#3b82f6;color:white;border:none;padding:10px;border-radius:4px;cursor:pointer;font-weight:600;" data-i18n="slides-add-text">Add text</button>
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
    let field = form_field_keyed(
        "slides-insert-url-label",
        "Image URL",
        r#"<input type="url" name="url" data-i18n-placeholder="slides-insert-url-placeholder" placeholder="https://example.com/image.png" required style="width:100%;padding:8px;background:#0f172a;border:1px solid #334155;border-radius:4px;color:#f8fafc;margin-top:4px;" />"#,
    );
    Html(format!(
        r##"<form class="sl-form" hx-post="/suite/slides/forms/insert-apply" hx-target="#slides-content" hx-swap="innerHTML" hx-vals='{{"presentation_id":"{id}","slide_index":"{idx}","element_type":"image"}}' style="padding:16px;display:flex;flex-direction:column;gap:12px;">
{field}
<button type="submit" style="background:#3b82f6;color:white;border:none;padding:10px;border-radius:4px;cursor:pointer;font-weight:600;" data-i18n="slides-insert-image">Insert image</button>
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
        r##"<form class="sl-form" hx-post="/suite/slides/forms/insert-apply" hx-target="#slides-content" hx-swap="innerHTML" hx-vals='{{"presentation_id":"{id}","slide_index":"{idx}","element_type":"shape"}}' style="padding:16px;display:flex;flex-direction:column;gap:12px;">
<label style="color:#f8fafc;font-size:13px;"><span data-i18n="slides-element-shape">Shape</span>
<select name="shape_type" style="width:100%;padding:8px;background:#0f172a;border:1px solid #334155;border-radius:4px;color:#f8fafc;margin-top:4px;">
<option value="rectangle" data-i18n="slides-insert-shape-rectangle">Rectangle</option>
<option value="circle" data-i18n="slides-insert-shape-circle">Ellipse</option>
<option value="triangle" data-i18n="slides-insert-shape-triangle">Triangle</option>
<option value="star" data-i18n="slides-insert-shape-star">Star</option>
<option value="arrow" data-i18n="slides-insert-shape-arrow">Arrow</option>
<option value="line" data-i18n="slides-insert-shape-line">Line</option>
</select>
</label>
<label style="color:#f8fafc;font-size:13px;"><span data-i18n="slides-fill-color">Fill colour</span>
<input type="color" name="fill" value="#3b82f6" style="width:100%;height:36px;background:#0f172a;border:1px solid #334155;border-radius:4px;margin-top:4px;" />
</label>
<button type="submit" style="background:#3b82f6;color:white;border:none;padding:10px;border-radius:4px;cursor:pointer;font-weight:600;" data-i18n="slides-add-shape">Add shape</button>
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
        r##"<form class="sl-form" hx-post="/suite/slides/forms/insert-apply" hx-target="#slides-content" hx-swap="innerHTML" hx-vals='{{"presentation_id":"{id}","slide_index":"{idx}","element_type":"chart"}}' style="padding:16px;display:flex;flex-direction:column;gap:12px;">
<label style="color:#f8fafc;font-size:13px;"><span data-i18n="label-type">Type</span>
<select name="chart_type" style="width:100%;padding:8px;background:#0f172a;border:1px solid #334155;border-radius:4px;color:#f8fafc;margin-top:4px;">
<option value="bar" data-i18n="slides-charts-type-bar">Bar</option>
<option value="line" data-i18n="slides-charts-type-line">Line</option>
<option value="pie" data-i18n="slides-charts-type-pie">Pie</option>
<option value="doughnut" data-i18n="slides-charts-type-donut">Donut</option>
<option value="area" data-i18n="slides-charts-type-area">Area</option>
</select>
</label>
<label style="color:#f8fafc;font-size:13px;"><span data-i18n="label-title">Title</span>
<input type="text" name="chart_title" style="width:100%;padding:8px;background:#0f172a;border:1px solid #334155;border-radius:4px;color:#f8fafc;margin-top:4px;" />
</label>
<label style="color:#f8fafc;font-size:13px;"><span data-i18n="slides-charts-data">Data</span> (JSON: {{labels: [], datasets: [{{label, data, color}}]}})
<textarea name="data" rows="3" placeholder='{{"labels":["A","B","C"],"datasets":[{{"label":"X","data":[1,2,3],"color":"#3b82f6"}}]}}' style="width:100%;padding:8px;background:#0f172a;border:1px solid #334155;border-radius:4px;color:#cbd5e1;margin-top:4px;font-family:monospace;font-size:11px;resize:vertical;">{{}}</textarea>
</label>
<button type="submit" style="background:#3b82f6;color:white;border:none;padding:10px;border-radius:4px;cursor:pointer;font-weight:600;" data-i18n="slides-add-chart">Add chart</button>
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
        r##"<form class="sl-form" hx-post="/suite/slides/forms/insert-apply" hx-target="#slides-content" hx-swap="innerHTML" hx-vals='{{"presentation_id":"{id}","slide_index":"{idx}","element_type":"table"}}' style="padding:16px;display:flex;flex-direction:column;gap:12px;">
<div style="display:grid;grid-template-columns:1fr 1fr;gap:8px;">
<label style="color:#f8fafc;font-size:13px;"><span data-i18n="slides-insert-rows-label">Rows</span>
<input type="number" name="rows" value="3" min="1" max="20" style="width:100%;padding:8px;background:#0f172a;border:1px solid #334155;border-radius:4px;color:#f8fafc;margin-top:4px;" />
</label>
<label style="color:#f8fafc;font-size:13px;"><span data-i18n="slides-insert-cols-label">Columns</span>
<input type="number" name="cols" value="3" min="1" max="10" style="width:100%;padding:8px;background:#0f172a;border:1px solid #334155;border-radius:4px;color:#f8fafc;margin-top:4px;" />
</label>
</div>
<label style="color:#f8fafc;font-size:13px;"><span data-i18n="slides-table-headers-label">Headers (comma-separated)</span>
<input type="text" name="headers" placeholder="Col A, Col B, Col C" style="width:100%;padding:8px;background:#0f172a;border:1px solid #334155;border-radius:4px;color:#f8fafc;margin-top:4px;" />
</label>
<button type="submit" style="background:#3b82f6;color:white;border:none;padding:10px;border-radius:4px;cursor:pointer;font-weight:600;" data-i18n="slides-add-table">Add table</button>
</form>"##,
        id = html_escape(id),
        idx = idx
    ))
}
