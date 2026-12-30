use super::html_escape;
use crate::utils::theme_from_name;
use axum::{response::Html, Json};

pub async fn handle_theme_picker(Json(payload): Json<serde_json::Value>) -> Html<String> {
    let presentation_id = payload
        .get("presentation_id")
        .and_then(|value| value.as_str())
        .unwrap_or("");
    // Swatches come from the same resolver the picker applies, so the preview
    // never shows a palette the deck would not get — the "default" preset is
    // the active identity (#3169).
    let themes = vec![
        ("default", "slides-theme-default", "Default"),
        ("corporate", "slides-theme-corporate", "Corporate"),
        ("creative", "slides-theme-creative", "Creative"),
        ("minimal", "slides-theme-minimal", "Minimalist"),
        ("dark", "slides-theme-dark", "Dark"),
        ("warm", "slides-theme-warm", "Warm"),
        ("nature", "slides-theme-nature", "Nature"),
        ("ocean", "slides-theme-ocean", "Ocean"),
        ("sunset", "slides-theme-sunset", "Sunset"),
        ("midnight", "slides-theme-midnight", "Midnight"),
    ];
    let mut html = String::from(
        r##"<div class="sl-panel" id="themes-picker" style="padding:16px;">
<h3 style="margin:0 0 12px 0;color:#f8fafc;font-size:16px;" data-i18n="slides-theme-picker-title">Choose theme</h3>
<div style="display:grid;grid-template-columns:repeat(auto-fill,minmax(180px,1fr));gap:12px;">"##,
    );
    for (id, name_key, name) in themes {
        let theme = theme_from_name(id);
        let preview = format!(
            "background:linear-gradient(135deg,{} 0%,{} 100%);color:{};",
            theme.colors.primary, theme.colors.secondary, theme.colors.text
        );
        html.push_str(&format!(
            r##"<button hx-post="/api/slides/theme" hx-vals='{{"presentation_id":"{pid}","theme_name":"{id}"}}' hx-swap="none" hx-on::after-request="if(event.detail.successful && window.refreshSlideView) refreshSlideView()" style="padding:0;background:#0f172a;border:1px solid #334155;border-radius:8px;cursor:pointer;overflow:hidden;text-align:left;">
<div style="{preview}padding:24px;text-align:center;font-weight:600;font-size:14px;"><span data-i18n="{name_key}">{name}</span></div>
<div style="padding:8px;font-size:11px;color:#94a3b8;"><span data-i18n="{name_key}">{name}</span></div>
</button>"##,
            id = id,
            pid = html_escape(presentation_id),
            name_key = html_escape(name_key),
            name = html_escape(name),
            preview = preview
        ));
    }
    html.push_str("</div></div>");
    Html(html)
}
