use super::{empty_fragment, html_escape, render_metadata_card};
use crate::auth::{SlidesUnauthorized, SlidesUser};
use crate::types::{Presentation, PresentationMetadata, Slide};
use crate::SlidesState;
use axum::{
    extract::{Query, State},
    response::Html,
    Json,
};
use botuifragments::ui_fragments::{sidebar_shell, sidebar_shell_plain};

pub async fn handle_presentation_list_sidebar(
    Json(items): Json<Vec<PresentationMetadata>>,
) -> Html<String> {
    if items.is_empty() {
        return Html(empty_fragment(
            "No presentations. Create a new one to get started.",
        ));
    }
    let mut body = String::new();
    for m in &items {
        body.push_str(&render_metadata_card(m));
    }
    let action = r##"<button hx-get="/suite/slides/fragments/new" hx-target="#slides-content" hx-swap="innerHTML" style="background:#10b981;color:white;border:none;padding:4px 10px;border-radius:4px;cursor:pointer;font-size:12px;">+ <span data-i18n="label-new">New</span></button>"##;
    Html(sidebar_shell(
        "sl",
        "presentation-list-sidebar",
        r#"<span data-i18n="slides-sidebar-title">Presentations</span>"#,
        action,
        &body,
    ))
}

pub async fn handle_search_sidebar(Json(items): Json<Vec<PresentationMetadata>>) -> Html<String> {
    if items.is_empty() {
        return Html(empty_fragment("No results for this search."));
    }
    let mut body = String::new();
    for m in &items {
        body.push_str(&render_metadata_card(m));
    }
    let count = items.len();
    let count_params = html_escape(&serde_json::json!({ "count": count }).to_string());
    body.push_str(&format!(
        r##"<div style="padding:8px;color:#94a3b8;font-size:12px;text-align:center;"><span data-i18n="slides-search-count" data-i18n-params='{params}'>{count} presentation(s) found</span></div>"##,
        count = count,
        params = count_params
    ));
    Html(sidebar_shell_plain(
        "sl",
        "search-sidebar",
        r#"<span data-i18n="slides-search-title">Search Results</span>"#,
        &body,
    ))
}

pub async fn handle_recent_sidebar(Json(items): Json<Vec<PresentationMetadata>>) -> Html<String> {
    let recent: Vec<&PresentationMetadata> = items.iter().take(5).collect();
    if recent.is_empty() {
        return Html(empty_fragment("No recent presentations."));
    }
    let mut body = String::new();
    for m in recent {
        body.push_str(&render_metadata_card(m));
    }
    Html(sidebar_shell_plain(
        "sl",
        "recent-sidebar",
        r#"<span data-i18n="slides-recent-title">Recent</span>"#,
        &body,
    ))
}

/// Server-rendered presentation view resolved by id (metadata cards carry
/// only the id; the full Presentation is loaded from Drive here).
pub async fn handle_presentation_view_by_id<D: crate::storage::DriveOps>(
    State(state): State<std::sync::Arc<SlidesState<D>>>,
    user: SlidesUser,
    Query(params): Query<std::collections::HashMap<String, String>>,
) -> Result<Html<String>, SlidesUnauthorized> {
    let pid = params.get("id").map_or_else(String::new, Clone::clone);
    if pid.is_empty() {
        return Ok(Html(super::err_fragment_keyed(
            "slides-error-missing-id",
            "Missing id",
        )));
    }
    let user_id = user.owner_id();
    let Some(drive) = state.drive.as_ref() else {
        return Ok(Html(super::err_fragment_keyed(
            "slides-error-drive-unavailable",
            "Drive unavailable",
        )));
    };
    let requested = params
        .get("slide_index")
        .or_else(|| params.get("slide"))
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(0);
    match crate::storage::load_presentation_by_id(drive, user_id, &pid).await {
        Ok(pres) => Ok(Html(render_presentation_view(&pres, requested))),
        Err(e) => Ok(Html(super::err_fragment(&e))),
    }
}

/// POST /suite/slides/fragments/view — the metadata cards send
/// `{id, action:"load"}` (never a full Presentation), so resolve the id
/// instead of failing JSON deserialization with 400.
pub async fn handle_presentation_view_post<D: crate::storage::DriveOps>(
    State(state): State<std::sync::Arc<SlidesState<D>>>,
    user: SlidesUser,
    Json(payload): Json<serde_json::Value>,
) -> Result<Html<String>, SlidesUnauthorized> {
    if let Ok(pres) = serde_json::from_value::<Presentation>(payload.clone()) {
        return Ok(handle_presentation_view(Json(pres)).await);
    }
    let id = payload
        .get("id")
        .and_then(|v| v.as_str())
        .map_or_else(String::new, str::to_string);
    let requested_slide = payload
        .get("slide_index")
        .or_else(|| payload.get("slide"))
        .and_then(|value| value.as_u64())
        .unwrap_or(0) as usize;
    let transient_new = payload
        .get("new")
        .and_then(|value| {
            value.as_bool().or_else(|| {
                value
                    .as_str()
                    .map(|text| text == "1" || text.eq_ignore_ascii_case("true"))
            })
        })
        .unwrap_or(false);
    match super::get_bridge::load_or_blank(&state, &user, &id, transient_new).await {
        Ok(pres) => Ok(Html(render_presentation_view(&pres, requested_slide))),
        Err(message) => Ok(Html(super::err_fragment(&message))),
    }
}

pub async fn handle_presentation_view(Json(pres): Json<Presentation>) -> Html<String> {
    Html(render_presentation_view(&pres, 0))
}

/// Renders one slide of a deck. Split out so a thumbnail click can request a
/// specific index instead of always receiving slide 0.
pub fn render_presentation_view(pres: &Presentation, requested: usize) -> String {
    let total = pres.slides.len();
    let current = requested.min(total.saturating_sub(1));
    let primary = pres.theme.colors.primary.clone();
    let current_slide = pres.slides.get(current);
    let page = current_slide
        .map(|slide| crate::layouts::page_for_slide_in(pres, slide))
        .unwrap_or_else(|| {
            crate::layouts::page_for_presentation(pres)
        });
    let page_w = page.width;
    let page_h = page.height;
    let bg_source = current_slide
        .and_then(|slide| slide.background.color.as_deref())
        .unwrap_or(pres.theme.colors.background.as_str());
    let bg = css_color(Some(bg_source), &pres.theme.colors.background);
    let bg_css = current_slide
        .map(|slide| slide_background_css(slide, &pres.theme.colors.background))
        .unwrap_or_else(|| css_color(Some(&bg), &pres.theme.colors.background));
    let slide_html = current_slide.map_or_else(String::new, render_slide);
    let slide_objects = slide_objects_attrs(current_slide);
    let current_key = current_slide
        .map(|slide| {
            if slide.id.is_empty() {
                current.to_string()
            } else {
                slide.id.clone()
            }
        })
        .unwrap_or_default();
    let slide_count_params = html_escape(&serde_json::json!({ "count": total }).to_string());
    let slide_pos_params = html_escape(
        &serde_json::json!({ "current": current + 1, "total": total }).to_string(),
    );
    format!(
        r##"<div class="sl-view" id="slides-view" data-presentation-id="{id}" data-current-slide="{cur0}" data-page-width="{pw}" data-page-height="{ph}">
<div class="sl-view-header" style="padding:12px;border-bottom:1px solid #334155;display:flex;justify-content:space-between;align-items:center;background:#0f172a;">
<div>
<h2 style="margin:0;color:#f8fafc;">{name}</h2>
<div style="font-size:12px;color:#94a3b8;margin-top:2px;"><span data-i18n="slides-slide-count" data-i18n-params='{slide_count_params}'>{total} slide(s)</span> • <span data-i18n="slides-masters-theme-select">Theme</span>: {theme}</div>
</div>
<div style="display:flex;gap:6px;">
<button hx-post="/suite/slides/modals/insert-element" hx-vals='{{"presentation_id":"{id}","slide_index":"{cur0}"}}' hx-target="#slides-modal-container" hx-swap="innerHTML" style="background:#3b82f6;color:white;border:none;padding:6px 12px;border-radius:4px;cursor:pointer;font-size:12px;">+ <span data-i18n="slides-insert-element-title">Insert element</span></button>
<button hx-post="/suite/slides/modals/ai" hx-vals='{{"presentation_id":"{id}"}}' hx-target="#slides-modal-container" hx-swap="innerHTML" style="background:#6366f1;color:white;border:none;padding:6px 12px;border-radius:4px;cursor:pointer;font-size:12px;">✨ <span data-i18n="slides-ai-button">AI</span></button>
<button hx-post="/api/slides/presenter/start" hx-vals='{{"presentation_id":"{id}"}}' hx-swap="none" hx-on::after-request="if(event.detail.successful && window.GBSlidesStartPresent) GBSlidesStartPresent()" style="background:#f59e0b;color:white;border:none;padding:6px 12px;border-radius:4px;cursor:pointer;font-size:12px;">▶ <span data-i18n="slides-view-present">Present</span></button>
</div>
</div>
<div class="sl-canvas-container sl-canvas-scroll" id="slides-canvas-container" style="background:#1e293b;padding:24px;display:flex;align-items:center;justify-content:center;min-height:60vh;overflow:auto;">
<div class="sl-canvas" id="slide-canvas" data-bg="{bg}" data-slide-id="{cur0}" data-slide-key="{slide_key}" data-page-width="{pw}" data-page-height="{ph}"{slide_objects} style="aspect-ratio:{pw}/{ph};width:{pw}px;height:{ph}px;flex:0 0 auto;background:{bg_css};border:1px solid #334155;border-radius:8px;position:relative;overflow:hidden;box-shadow:0 8px 24px rgba(0,0,0,0.4);transform-origin:top left;">{slide_html}</div>
</div>
<div class="sl-status-bar" style="padding:8px 12px;border-top:1px solid #334155;display:flex;justify-content:space-between;align-items:center;background:#0f172a;font-size:12px;color:#94a3b8;">
<span data-i18n="slides-slide-of-total" data-i18n-params='{slide_pos_params}'>Slide {cur} of {total}</span>
<span><span data-i18n="slides-primary-color-label">Primary colour</span>: <span style="color:{primary};">●</span> {primary}</span>
</div>
</div>"##,
        id = html_escape(&pres.id),
        name = html_escape(&pres.name),
        total = total,
        theme = html_escape(&pres.theme.name),
        cur = current + 1,
        cur0 = current,
        slide_key = html_escape(&current_key),
        slide_objects = slide_objects,
        pw = page_w,
        ph = page_h,
        bg = html_escape(&bg),
        bg_css = html_escape(&bg_css),
        primary = html_escape(&primary),
        slide_html = slide_html,
        slide_count_params = slide_count_params,
        slide_pos_params = slide_pos_params
    )
}

pub async fn handle_slide_thumbnails(Json(payload): Json<serde_json::Value>) -> Html<String> {
    let slide_size: Option<crate::types::SlideSize> = payload
        .get("slide_size")
        .cloned()
        .and_then(|value| serde_json::from_value(value).ok());
    let slide: Option<Slide> = serde_json::from_value(
        payload
            .get("slide")
            .cloned()
            .unwrap_or(serde_json::Value::Null),
    )
    .ok();
    let pid = payload
        .get("presentation_id")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let idx = payload.get("index").and_then(|v| v.as_u64()).unwrap_or(0);
    let slide_html = slide.as_ref().map_or_else(String::new, render_slide);
    let slide_objects = slide_objects_attrs(slide.as_ref());
    let bg = css_color(
        slide
            .as_ref()
            .and_then(|s| s.background.color.as_deref()),
        "#0f172a",
    );
    let bg_css = slide
        .as_ref()
        .map(|s| slide_background_css(s, "#0f172a"))
        .unwrap_or_else(|| "#0f172a".to_string());
    let page = slide
        .as_ref()
        .map(|s| {
            if s.layout.trim().eq_ignore_ascii_case("poster") {
                crate::layouts::page_for_slide(s)
            } else {
                slide_size
                    .map(crate::layouts::page_for_size)
                    .unwrap_or_else(|| crate::layouts::page_for_slide(s))
            }
        })
        .unwrap_or(crate::layouts::WIDE_PAGE);
    let page_w = page.width;
    let page_h = page.height;
    let slide_key = slide
        .as_ref()
        .map(|current| {
            if current.id.is_empty() {
                idx.to_string()
            } else {
                current.id.clone()
            }
        })
        .unwrap_or_else(|| idx.to_string());
    Html(format!(
        r##"<div class="sl-canvas-container sl-canvas-scroll" id="slides-canvas-container" data-current-slide="{idx}" style="background:#1e293b;padding:24px;display:flex;align-items:center;justify-content:center;min-height:60vh;overflow:auto;">
<div class="sl-canvas" id="slide-canvas" data-bg="{bg}" data-slide-id="{idx}" data-slide-key="{slide_key}" data-page-width="{pw}" data-page-height="{ph}"{slide_objects} style="aspect-ratio:{pw}/{ph};width:{pw}px;height:{ph}px;flex:0 0 auto;background:{bg_css};border:1px solid #334155;border-radius:8px;position:relative;overflow:hidden;box-shadow:0 8px 24px rgba(0,0,0,0.4);transform-origin:top left;">{slide_html}</div>
</div>
<input type="hidden" id="current-presentation" value="{pid}" />
<input type="hidden" id="current-slide-index" value="{idx}" />"##,
        idx = idx,
        pw = page_w,
        ph = page_h,
        bg = html_escape(&bg),
        bg_css = html_escape(&bg_css),
        slide_html = slide_html,
        slide_key = html_escape(&slide_key),
        slide_objects = slide_objects,
        pid = html_escape(pid)
    ))
}

/// Inline CSS for one table cell: authored fill, border, ink and type win over
/// the neutral fallback grid so imported PPTX table styles survive (#4186).
fn table_cell_inline_style(cell: &crate::types::TableCell, is_header: bool) -> String {
    let mut css =
        String::from("padding:3px 6px;text-align:left;white-space:pre-wrap;overflow-wrap:break-word;");
    let mut border = "#cbd5e1".to_string();
    let mut border_width = 1.0_f64;
    if let Some(style) = cell.style.as_ref() {
        if let Some(stroke) = style.stroke.as_deref() {
            let resolved = css_color(Some(stroke), border.as_str());
            if !resolved.is_empty() {
                border = resolved;
            }
        }
        if let Some(width) = style.stroke_width.filter(|value| value.is_finite() && *value > 0.0) {
            border_width = width.clamp(0.5, 12.0);
        }
        if let Some(fill) = style.fill.as_deref() {
            let resolved = css_color(Some(fill), "transparent");
            if !resolved.is_empty() {
                css.push_str(&format!("background:{resolved};"));
            }
        }
        if let Some(color) = style.color.as_deref() {
            let resolved = css_color(Some(color), "");
            if !resolved.is_empty() {
                css.push_str(&format!("color:{resolved};"));
            }
        }
        if let Some(size) = style.font_size.filter(|value| value.is_finite() && *value > 0.0) {
            css.push_str(&format!("font-size:{}px;", size.clamp(1.0, 400.0)));
        }
        if let Some(family) = style.font_family.as_deref() {
            if !family.trim().is_empty() {
                css.push_str(&format!(
                    "font-family:{};",
                    html_escape(&crate::identity::css_font_stack(Some(family)))
                ));
            }
        }
        if let Some(weight) = style.font_weight.as_deref() {
            if !weight.is_empty() {
                css.push_str(&format!("font-weight:{};", html_escape(weight)));
            }
        }
        if let Some(slant) = style.font_style.as_deref() {
            if matches!(slant, "normal" | "italic" | "oblique") {
                css.push_str(&format!("font-style:{slant};"));
            }
        }
        if let Some(align) = style.text_align.as_deref() {
            if matches!(align, "left" | "center" | "right" | "justify") {
                css.push_str(&format!("text-align:{align};"));
            }
        }
    }
    if is_header && cell.style.as_ref().and_then(|style| style.font_weight.as_deref()).is_none() {
        css.push_str("font-weight:600;");
    }
    format!("border:{border_width}px solid {border};{css}")
}

/// Renders a table element with escaped cell text and a header row.
///
/// A merged cell is stored once with its `colspan`/`rowspan`; the grid slots
/// it occupies still exist in `TableData` as continuation cells. Skip those
/// covered slots so the HTML grid does not grow an extra column per merge.
fn render_table_html(data: &crate::types::TableData) -> String {
    let mut html = String::from(
        r#"<table style="border-collapse:collapse;width:100%;height:100%;font-size:12px;color:#0f172a;background:#fff;">"#,
    );
    let row_count = data.cells.len();
    let max_cols = data
        .cols
        .max(data.cells.iter().map(Vec::len).max().unwrap_or(0));
    let mut covered = vec![vec![false; max_cols]; row_count];
    for (row_index, row) in data.cells.iter().enumerate() {
        html.push_str("<tr>");
        for (col_index, cell) in row.iter().enumerate() {
            if col_index >= max_cols {
                break;
            }
            if covered[row_index][col_index] {
                continue;
            }
            let colspan = cell
                .colspan
                .max(1)
                .min(max_cols.saturating_sub(col_index).max(1));
            let rowspan = cell
                .rowspan
                .max(1)
                .min(row_count.saturating_sub(row_index).max(1));
            for covered_row in covered.iter_mut().skip(row_index).take(rowspan) {
                for slot in covered_row.iter_mut().skip(col_index).take(colspan) {
                    *slot = true;
                }
            }
            let tag = if row_index == 0 { "th" } else { "td" };
            let span = format!(
                "{}{}",
                if colspan > 1 {
                    format!(" colspan=\"{}\"", colspan)
                } else {
                    String::new()
                },
                if rowspan > 1 {
                    format!(" rowspan=\"{}\"", rowspan)
                } else {
                    String::new()
                }
            );
            let style = table_cell_inline_style(cell, row_index == 0);
            html.push_str(&format!(
                r#"<{tag}{span} style="{style}">{}</{tag}>"#,
                html_escape(&cell.content),
                style = html_escape(&style)
            ));
        }
        html.push_str("</tr>");
    }
    html.push_str("</table>");
    html
}

fn chart_tick_label(value: f64) -> String {
    if !value.is_finite() {
        return "0".to_string();
    }
    let rounded = (value * 100.0).round() / 100.0;
    if (rounded - rounded.round()).abs() < 0.0001 {
        format!("{}", rounded.round() as i64)
    } else {
        let mut text = format!("{rounded:.2}");
        while text.ends_with('0') {
            text.pop();
        }
        if text.ends_with('.') {
            text.pop();
        }
        if text == "-0" {
            "0".to_string()
        } else {
            text
        }
    }
}

fn chart_ticks(max: f64) -> Vec<(f64, String)> {
    let max = if max.is_finite() && max > 0.0 { max } else { 1.0 };
    (0..=4)
        .map(|index| {
            let value = max * (4 - index) as f64 / 4.0;
            (value, chart_tick_label(value))
        })
        .collect()
}

fn chart_axis_column(ticks: &[(f64, String)]) -> String {
    let mut html = String::new();
    for (_, label) in ticks {
        html.push_str(&format!(
            r#"<span class="gbch-y-tick" style="display:block;">{}</span>"#,
            html_escape(label)
        ));
    }
    html
}

fn chart_gridline_html(count: usize) -> String {
    let mut html = String::new();
    for index in 0..count {
        let border = if index == 0 {
            "border-top:1px solid #cbd5e1;border-bottom:1px solid transparent;"
        } else if index + 1 == count {
            "border-top:1px solid transparent;border-bottom:1px solid #cbd5e1;"
        } else {
            "border-top:1px solid #e2e8f0;border-bottom:1px solid transparent;"
        };
        html.push_str(&format!(
            r#"<div class="gbch-gridline" data-chart-gridline="1" style="flex:1;{border}"></div>"#
        ));
    }
    html
}

/// Chart renderer shared with the HTML export. Draws every series of
/// multi-series charts and combination charts (per-series bar/line types),
/// with series colours and names, and shows an explicit boundary notice when
/// a chart family/combination is only previewed read-only.
pub(crate) fn render_chart_html(title: &str, data: &crate::types::ChartData) -> String {
    const PALETTE: [&str; 6] = [
        "#3b82f6", "#10b981", "#f59e0b", "#ef4444", "#8b5cf6", "#06b6d4",
    ];
    let mut html = format!(
        r#"<div class="gbch-chart" data-chart-type="{}" style="width:100%;height:100%;display:flex;flex-direction:column;gap:4px;padding:4px;box-sizing:border-box;"><div class="gbch-title" style="font-weight:600;font-size:13px;color:#0f172a;">{}</div>"#,
        html_escape(&data.chart_type),
        html_escape(title)
    );
    if let Some(boundary) = data
        .boundary
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        html.push_str(&format!(
            r#"<div style="font-size:10px;line-height:1.25;color:#92400e;background:#fef3c7;border:1px solid #fcd34d;border-radius:3px;padding:2px 4px;">{}</div>"#,
            html_escape(boundary)
        ));
    }
    let series_values: Vec<Vec<f64>> = data
        .datasets
        .iter()
        .map(|dataset| {
            dataset
                .data
                .iter()
                .map(|value| if value.is_finite() { *value } else { 0.0 })
                .collect()
        })
        .collect();
    let series_colors: Vec<String> = data
        .datasets
        .iter()
        .enumerate()
        .map(|(index, dataset)| {
            css_color(
                Some(dataset.color.as_str()),
                PALETTE[index % PALETTE.len()],
            )
        })
        .collect();
    let color_for = |index: usize| -> String {
        series_colors
            .get(index)
            .cloned()
            .unwrap_or_else(|| PALETTE[index % PALETTE.len()].to_string())
    };
    match data.chart_type.as_str() {
        "pie" | "doughnut" => {
            let values: Vec<f64> = series_values.first().cloned().unwrap_or_default();
            let color = color_for(0);
            let total: f64 = values
                .iter()
                .copied()
                .filter(|value| *value > 0.0)
                .sum();
            let mut stops = String::new();
            if total > 0.0 {
                let mut cursor = 0.0_f64;
                for (index, value) in values.iter().enumerate() {
                    let share = if *value > 0.0 {
                        *value / total * 100.0
                    } else {
                        0.0
                    };
                    if share <= 0.0 {
                        continue;
                    }
                    let next = (cursor + share).min(100.0);
                    stops.push_str(&format!(
                        "{} {:.2}% {:.2}%,",
                        PALETTE[index % PALETTE.len()],
                        cursor,
                        next
                    ));
                    cursor = next;
                }
                if stops.ends_with(',') {
                    stops.pop();
                }
            }
            if stops.is_empty() {
                stops = "#e2e8f0 0% 100%".to_string();
            }
            let hole = if data.chart_type == "doughnut" {
                "radial-gradient(circle, #fff 0 45%, transparent 46%),"
            } else {
                ""
            };
            html.push_str(&format!(
                r#"<div style="flex:1;display:flex;align-items:center;gap:10px;min-height:60px;"><div style="width:110px;height:110px;border-radius:50%;background:{hole}conic-gradient({stops});border:1px solid #cbd5e1;"></div><div class="gbch-legend" style="display:flex;flex-direction:column;gap:2px;font-size:11px;color:#334155;">"#,
                hole = hole,
                stops = stops
            ));
            for (index, value) in values.iter().enumerate() {
                let label = data
                    .labels
                    .get(index)
                    .map_or_else(String::new, Clone::clone);
                html.push_str(&format!(
                    r#"<span class="gbch-legend-item" data-legend-series="{series}"><b style="color:{color};">&#9632;</b> {label}: {value}</span>"#,
                    series = index,
                    color = color,
                    label = html_escape(&label),
                    value = value
                ));
            }
            html.push_str("</div></div>");
        }
        "line" | "area" => {
            let max = series_values
                .iter()
                .flatten()
                .copied()
                .fold(0.0_f64, f64::max)
                .max(1.0);
            let ticks = chart_ticks(max);
            let axis = chart_axis_column(&ticks);
            let mut svg = String::new();
            for index in 0..ticks.len() {
                let y = 10.0 + index as f64 * 22.5;
                svg.push_str(&format!(
                    r##"<line x1="0" y1="{y:.1}" x2="100" y2="{y:.1}" stroke="#e2e8f0" stroke-width="0.5" class="gbch-gridline" data-chart-gridline="1"/>"##
                ));
            }
            svg.push_str(
                r##"<line x1="0" y1="10" x2="0" y2="100" stroke="#94a3b8" stroke-width="0.5" class="gbch-axis-line"/><line x1="0" y1="100" x2="100" y2="100" stroke="#94a3b8" stroke-width="0.5" class="gbch-axis-line"/>"##,
            );
            for (series_index, values) in series_values.iter().enumerate() {
                let color = color_for(series_index);
                let points: Vec<String> = values
                    .iter()
                    .enumerate()
                    .map(|(index, value)| {
                        let x = if values.len() > 1 {
                            index as f64 / (values.len() - 1) as f64 * 100.0
                        } else {
                            0.0
                        };
                        let y = 100.0 - (value / max * 90.0).clamp(0.0, 100.0);
                        format!("{x:.1},{y:.1}")
                    })
                    .collect();
                if data.chart_type == "area" && !points.is_empty() {
                    svg.push_str(&format!(
                        r#"<polygon points="0,100 {points} 100,100" fill="{color}" fill-opacity="0.25" data-series="{series_index}"/>"#,
                        points = points.join(" "),
                        color = html_escape(&color)
                    ));
                }
                if !points.is_empty() {
                    svg.push_str(&format!(
                        r#"<polyline points="{points}" fill="none" stroke="{color}" stroke-width="2" data-series="{series_index}"/>"#,
                        points = points.join(" "),
                        color = html_escape(&color)
                    ));
                }
            }
            html.push_str(&format!(
                r#"<div class="gbch-plot" style="flex:1;display:flex;flex-direction:column;min-height:60px;"><div style="flex:1;display:flex;min-height:40px;"><div class="gbch-y-axis" style="display:flex;flex-direction:column;justify-content:space-between;font-size:9px;line-height:1;color:#475569;padding:0 3px 0 0;text-align:right;min-width:18px;">{axis}</div><div class="gbch-plot-area" style="flex:1;min-width:0;position:relative;"><svg viewBox="0 0 100 100" preserveAspectRatio="none" style="width:100%;height:100%;">{svg}</svg></div></div><div class="gbch-x-labels" style="display:flex;justify-content:space-between;font-size:10px;color:#475569;">"#,
                axis = axis,
                svg = svg
            ));
            for label in &data.labels {
                html.push_str(&format!(
                    r#"<span class="gbch-x-tick">{}</span>"#,
                    html_escape(label)
                ));
            }
            html.push_str("</div></div>");
        }
        "combo" => {
            let max = series_values
                .iter()
                .flatten()
                .copied()
                .fold(0.0_f64, f64::max)
                .max(1.0);
            let ticks = chart_ticks(max);
            let axis = chart_axis_column(&ticks);
            let category_count = data
                .labels
                .len()
                .max(series_values.iter().map(Vec::len).max().unwrap_or(0))
                .max(1);
            let slot_width = 100.0 / category_count as f64;
            let line_series: Vec<bool> = data
                .datasets
                .iter()
                .map(|dataset| {
                    let kind = dataset
                        .series_type
                        .as_deref()
                        .unwrap_or("")
                        .to_ascii_lowercase();
                    match kind.as_str() {
                        "line" | "area" => true,
                        "bar" | "column" | "horizontal" => false,
                        _ => dataset
                            .axis
                            .as_deref()
                            .is_some_and(|axis| axis.eq_ignore_ascii_case("secondary")),
                    }
                })
                .collect();
            let bar_count = line_series
                .iter()
                .filter(|is_line| !**is_line)
                .count()
                .max(1);
            let mut bar_slot = 0usize;
            let mut svg = String::new();
            for index in 0..ticks.len() {
                let y = 12.0 + index as f64 * 22.0;
                svg.push_str(&format!(
                    r##"<line x1="0" y1="{y:.1}" x2="100" y2="{y:.1}" stroke="#e2e8f0" stroke-width="0.5" class="gbch-gridline" data-chart-gridline="1"/>"##
                ));
            }
            svg.push_str(
                r##"<line x1="0" y1="12" x2="0" y2="100" stroke="#94a3b8" stroke-width="0.5" class="gbch-axis-line"/><line x1="0" y1="100" x2="100" y2="100" stroke="#94a3b8" stroke-width="0.5" class="gbch-axis-line"/>"##,
            );
            for (series_index, values) in series_values.iter().enumerate() {
                let color = color_for(series_index);
                let is_line = line_series.get(series_index).copied().unwrap_or(false);
                if is_line {
                    let points: Vec<String> = values
                        .iter()
                        .enumerate()
                        .map(|(index, value)| {
                            let x = (index as f64 + 0.5) * slot_width;
                            let y = 100.0 - (value / max * 88.0).clamp(0.0, 88.0);
                            format!("{x:.1},{y:.1}")
                        })
                        .collect();
                    if !points.is_empty() {
                        svg.push_str(&format!(
                            r#"<polyline points="{points}" fill="none" stroke="{color}" stroke-width="2" class="gbch-combo-line" data-series="{series_index}"/>"#,
                            points = points.join(" "),
                            color = html_escape(&color)
                        ));
                    }
                    for (index, value) in values.iter().enumerate() {
                        let x = (index as f64 + 0.5) * slot_width;
                        let y = 100.0 - (value / max * 88.0).clamp(0.0, 88.0);
                        svg.push_str(&format!(
                            r#"<circle cx="{x:.1}" cy="{y:.1}" r="1.6" fill="{color}" class="gbch-combo-point" data-series="{series_index}"/>"#,
                            x = x,
                            y = y,
                            color = html_escape(&color)
                        ));
                    }
                } else {
                    let bar_width = (slot_width * 0.7) / bar_count as f64;
                    for (index, value) in values.iter().enumerate() {
                        let x = index as f64 * slot_width + slot_width * 0.5
                            - slot_width * 0.35
                            + bar_slot as f64 * bar_width;
                        let y = 100.0 - (value / max * 88.0).clamp(0.0, 88.0);
                        let height = (100.0 - y).max(0.5);
                        svg.push_str(&format!(
                            r#"<rect x="{x:.1}" y="{y:.1}" width="{width:.1}" height="{height:.1}" fill="{color}" class="gbch-combo-bar" data-series="{series_index}"/>"#,
                            x = x,
                            y = y,
                            width = bar_width.max(0.5),
                            height = height,
                            color = html_escape(&color)
                        ));
                    }
                    bar_slot += 1;
                }
            }
            html.push_str(&format!(
                r#"<div class="gbch-plot" style="flex:1;display:flex;flex-direction:column;min-height:60px;"><div style="flex:1;display:flex;min-height:40px;"><div class="gbch-y-axis" style="display:flex;flex-direction:column;justify-content:space-between;font-size:9px;line-height:1;color:#475569;padding:0 3px 0 0;text-align:right;min-width:18px;">{axis}</div><div class="gbch-plot-area" style="flex:1;min-width:0;position:relative;"><svg viewBox="0 0 100 100" preserveAspectRatio="none" style="width:100%;height:100%;">{svg}</svg></div></div><div class="gbch-x-labels" style="display:flex;justify-content:space-between;font-size:10px;color:#475569;">"#,
                axis = axis,
                svg = svg
            ));
            for label in &data.labels {
                html.push_str(&format!(
                    r#"<span class="gbch-x-tick">{}</span>"#,
                    html_escape(label)
                ));
            }
            html.push_str("</div></div>");
        }
        _ => {
            let max = series_values
                .iter()
                .flatten()
                .copied()
                .fold(0.0_f64, f64::max)
                .max(1.0);
            let ticks = chart_ticks(max);
            let axis = chart_axis_column(&ticks);
            let gridlines = chart_gridline_html(ticks.len());
            let count = data
                .labels
                .len()
                .max(series_values.iter().map(Vec::len).max().unwrap_or(0));
            html.push_str(&format!(
                r#"<div class="gbch-plot" style="flex:1;display:flex;min-height:40px;position:relative;"><div class="gbch-y-axis" style="display:flex;flex-direction:column;justify-content:space-between;font-size:9px;line-height:1;color:#475569;padding:0 3px 0 0;text-align:right;min-width:18px;">{axis}</div><div class="gbch-plot-area" style="flex:1;min-width:0;position:relative;display:flex;flex-direction:column;"><div class="gbch-gridlines" aria-hidden="true" style="position:absolute;inset:0;display:flex;flex-direction:column;justify-content:space-between;pointer-events:none;">{gridlines}</div><div class="gbch-bars" style="flex:1;display:flex;align-items:flex-end;gap:6px;min-height:40px;position:relative;z-index:1;">"#,
                axis = axis,
                gridlines = gridlines
            ));
            for index in 0..count {
                let label = data
                    .labels
                    .get(index)
                    .map_or_else(String::new, Clone::clone);
                html.push_str(
                    r#"<div style="flex:1;display:flex;flex-direction:column;justify-content:flex-end;align-items:center;height:100%;">"#,
                );
                html.push_str(
                    r#"<div style="display:flex;align-items:flex-end;justify-content:center;gap:2px;width:100%;flex:1;">"#,
                );
                for (series_index, values) in series_values.iter().enumerate() {
                    let value = *values.get(index).unwrap_or(&0.0);
                    let height = if value > 0.0 {
                        (value / max * 100.0).clamp(2.0, 100.0)
                    } else {
                        0.0
                    };
                    let height = if height.is_finite() { height } else { 0.0 };
                    let color = color_for(series_index);
                    html.push_str(&format!(
                        r#"<div style="flex:1;max-width:22px;display:flex;flex-direction:column;justify-content:flex-end;align-items:flex-end;height:100%;"><div style="width:100%;height:{height:.0}%;background:{color};border-radius:2px 2px 0 0;" data-series="{series}"></div></div>"#,
                        height = height,
                        color = html_escape(&color),
                        series = series_index
                    ));
                }
                html.push_str("</div>");
                html.push_str(&format!(
                    r#"<span class="gbch-x-tick" style="font-size:10px;color:#475569;">{label}</span></div>"#,
                    label = html_escape(&label)
                ));
            }
            html.push_str("</div></div></div>");
        }
    }
    if !data.datasets.is_empty()
        && !matches!(data.chart_type.as_str(), "pie" | "doughnut")
    {
        html.push_str(
            r#"<div class="gbch-legend" style="display:flex;flex-wrap:wrap;gap:6px;font-size:10px;color:#334155;">"#,
        );
        for (index, dataset) in data.datasets.iter().enumerate() {
            let label = if dataset.label.trim().is_empty() {
                format!("Series {}", index + 1)
            } else {
                dataset.label.clone()
            };
            let color = color_for(index);
            html.push_str(&format!(
                r#"<span class="gbch-legend-item" data-legend-series="{series}"><b style="color:{color};">&#9632;</b> {label}</span>"#,
                series = index,
                color = html_escape(&color),
                label = html_escape(&label)
            ));
        }
        html.push_str("</div>");
    }
    html.push_str("</div>");
    html
}

/// Colour for the HTML boundary (#4187): the model stores OOXML hex without a
/// leading `#`, while CSS requires one. Invalid values fall back to a legible
/// colour for the current surface (#4198).
pub(crate) fn css_color(value: Option<&str>, fallback: &str) -> String {
    let raw = value.unwrap_or("").trim();
    if raw.is_empty() {
        return fallback.to_string();
    }
    if raw.eq_ignore_ascii_case("transparent") {
        return "transparent".to_string();
    }
    if raw.starts_with("var(") && raw.ends_with(')') {
        let valid = raw.chars().all(|character| {
            character.is_ascii_alphanumeric()
                || matches!(character, '(' | ')' | '-' | '_' | ',' | ' ' | '#' | '.')
        });
        if valid {
            return raw.to_string();
        }
        return fallback.to_string();
    }
    if (raw.starts_with("rgb(") || raw.starts_with("rgba(")) && raw.ends_with(')') {
        let valid = raw.chars().all(|character| {
            character.is_ascii_alphanumeric()
                || matches!(character, '(' | ')' | ',' | '.' | '%' | ' ' | '/' | '+')
        });
        if valid {
            return raw.to_string();
        }
        return fallback.to_string();
    }
    let hex = raw.trim_start_matches('#');
    if hex.len() == 6 && hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return format!("#{}", hex.to_ascii_lowercase());
    }
    if hex.len() == 3 && hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return format!("#{}", hex.to_ascii_lowercase());
    }
    fallback.to_string()
}

/// Rich text markup for one text/shape element (#4187).
///
/// Paragraphs become real `<p>` blocks, soft line breaks become `<br>` and each
/// authored run becomes its own `<span>` carrying the run's own weight, slant,
/// colour, highlight and size. When the model has no rich paragraphs (a fresh
/// text element, a legacy deck JSON) the plain text is split into paragraphs so
/// multiline content still renders as `<p>` nodes instead of one pre-wrap span.
///
/// Numeric tokens are emitted in `.sl-nowrap` spans: page numbers such as
/// `04`/`05` and values like `15 g` or `64%` must never split inside a narrow
/// authored text box (#4186). Whitespace is preserved between tokens so the
/// authored line breaks and spacing survive.
fn render_text_tokens(text: &str) -> String {
    fn push_token(out: &mut String, token: &str) {
        if token.is_empty() {
            return;
        }
        let escaped = html_escape(token);
        if token.chars().any(|ch| ch.is_ascii_digit()) {
            out.push_str(r#"<span class="sl-nowrap">"#);
            out.push_str(&escaped);
            out.push_str("</span>");
        } else {
            out.push_str(&escaped);
        }
    }
    let mut out = String::new();
    let mut token_start = 0usize;
    for (index, ch) in text.char_indices() {
        if ch.is_whitespace() {
            push_token(&mut out, &text[token_start..index]);
            out.push_str(&html_escape(&ch.to_string()));
            token_start = index + ch.len_utf8();
        }
    }
    push_token(&mut out, &text[token_start..]);
    out
}

pub(crate) fn render_text_html(e: &crate::types::SlideElement) -> String {
    let paragraphs: Vec<crate::types::TextParagraph> = if !e.content.paragraphs.is_empty() {
        e.content.paragraphs.clone()
    } else {
        let text = e.content.text.as_deref().unwrap_or("");
        text.split('\n')
            .map(|line| crate::types::TextParagraph {
                runs: vec![crate::types::TextRun {
                    text: line.to_string(),
                    ..Default::default()
                }],
                ..Default::default()
            })
            .collect()
    };
    if paragraphs.is_empty() {
        return String::new();
    }
    let base_align = e.style.text_align.as_deref().unwrap_or("left");
    let base_rtl = e.style.rtl.unwrap_or(false);
    let base_bullet = e.style.bullet.as_deref();
    let base_line_height = e.style.line_height;
    let mut html = String::new();
    for paragraph in &paragraphs {
        let align = paragraph.align.as_deref().unwrap_or(base_align);
        let safe_align = match align {
            "center" | "centre" | "middle" => "center",
            "right" | "end" => "right",
            "justify" | "just" => "justify",
            _ => "left",
        };
        let rtl = paragraph.rtl.unwrap_or(base_rtl);
        let line_height = paragraph.line_height.or(base_line_height);
        let bullet = paragraph.bullet.as_deref().or(base_bullet);
        let mut style = format!(
            "margin:0;padding:0;width:100%;text-align:{safe_align};overflow-wrap:break-word;word-break:normal;line-break:auto;hyphens:none;white-space:pre-wrap;"
        );
        if rtl {
            style.push_str("direction:rtl;unicode-bidi:isolate;");
        }
        if let Some(value) = line_height.filter(|value| value.is_finite() && *value > 0.0) {
            style.push_str(&format!("line-height:{value};"));
        }
        let mut marker = String::new();
        let mut attrs = String::new();
        if let Some(bullet) = bullet {
            if !bullet.is_empty() {
                let glyph = if bullet == "auto" { "•" } else { bullet };
                style.push_str("position:relative;padding-left:1.2em;");
                if rtl {
                    style.push_str("padding-left:0;padding-right:1.2em;");
                }
                marker = format!(
                    "<span class=\"sl-bullet\" aria-hidden=\"true\" style=\"position:absolute;{}:0;\">{}</span>",
                    if rtl { "right" } else { "left" },
                    html_escape(glyph)
                );
                attrs.push_str(&format!(" data-bullet=\"{}\"", html_escape(glyph)));
                if bullet == "auto" {
                    attrs.push_str(" data-list=\"numbered\"");
                } else {
                    attrs.push_str(" data-list=\"bullet\"");
                }
            }
        }
        if rtl {
            attrs.push_str(" dir=\"rtl\"");
        }
        let runs_html = if paragraph.runs.is_empty() {
            String::new()
        } else {
            let mut out = String::new();
            for run in &paragraph.runs {
                let mut run_style = String::new();
                if let Some(bold) = run.bold {
                    run_style.push_str(if bold {
                        "font-weight:700;"
                    } else {
                        "font-weight:400;"
                    });
                }
                if let Some(italic) = run.italic {
                    run_style.push_str(if italic {
                        "font-style:italic;"
                    } else {
                        "font-style:normal;"
                    });
                }
                if run.underline == Some(true) {
                    run_style.push_str("text-decoration:underline;");
                }
                if let Some(color) = run.color.as_deref() {
                    let resolved = css_color(Some(color), "");
                    if !resolved.is_empty() {
                        run_style.push_str(&format!("color:{};", html_escape(&resolved)));
                    }
                }
                if let Some(highlight) = run.highlight.as_deref() {
                    let resolved = css_color(Some(highlight), "");
                    if !resolved.is_empty() {
                        run_style.push_str(&format!(
                            "background-color:{};",
                            html_escape(&resolved)
                        ));
                    }
                }
                if let Some(size) = run.font_size.filter(|value| value.is_finite() && *value > 0.0) {
                    let scale = run
                        .font_scale
                        .filter(|value| value.is_finite() && *value > 0.0)
                        .unwrap_or(1.0);
                    run_style.push_str(&format!("font-size:{}px;", size * scale));
                }
                if let Some(family) = run.font_family.as_deref() {
                    if !family.trim().is_empty() {
                        run_style.push_str(&format!(
                            "font-family:{};",
                            html_escape(&crate::identity::css_font_stack(Some(family)))
                        ));
                    }
                }
                let data_bold = match run.bold {
                    Some(true) => " data-bold=\"true\"",
                    Some(false) => " data-bold=\"false\"",
                    None => "",
                };
                let data_italic = match run.italic {
                    Some(true) => " data-italic=\"true\"",
                    Some(false) => " data-italic=\"false\"",
                    None => "",
                };
                let mut first = true;
                for segment in run.text.split('\n') {
                    if !first {
                        out.push_str("<br>");
                    }
                    first = false;
                    if segment.is_empty() {
                        continue;
                    }
                    out.push_str(&format!(
                        "<span class=\"sl-run\"{db}{di} style=\"{style}\">{text}</span>",
                        db = data_bold,
                        di = data_italic,
                        style = run_style,
                        text = render_text_tokens(segment)
                    ));
                }
            }
            out
        };
        html.push_str(&format!(
            "<p class=\"sl-paragraph\"{attrs} style=\"{style}\">{marker}{runs}</p>",
            attrs = attrs,
            style = style,
            marker = marker,
            runs = runs_html
        ));
    }
    if html.is_empty() {
        return html;
    }
    format!("<div class=\"sl-text\">{html}</div>")
}

/// OOXML `a:srcRect` fractions use 1/100000 units; render the data attribute
/// at that precision instead of the 4-decimal CSS percentage rounding.
fn crop_fraction(value: f64) -> String {
    let rounded = (value * 100_000.0).round() / 100_000.0;
    let mut text = format!("{rounded:.5}");
    while text.ends_with('0') {
        text.pop();
    }
    if text.ends_with('.') {
        text.pop();
    }
    if text == "-0" {
        "0".to_string()
    } else {
        text
    }
}

/// A compact CSS percentage without noisy trailing zeros.
fn css_percent(value: f64) -> String {
    let rounded = (value * 10_000.0).round() / 10_000.0;
    let mut text = format!("{rounded:.4}");
    while text.ends_with('0') {
        text.pop();
    }
    if text.ends_with('.') {
        text.pop();
    }
    if text == "-0" {
        "0".to_string()
    } else {
        text
    }
}

/// Shared picture markup for the canvas preview and the print/HTML export
/// (#4193). A PPTX picture crop (`a:srcRect`) scales the full source inside an
/// overflow-hidden frame so the visible crop fills the authored extent; a
/// plain picture keeps `object-fit:contain`.
pub(crate) fn render_picture_html(
    src: &str,
    crop: Option<&crate::types::ImageCrop>,
    inert: bool,
    alt: Option<&str>,
) -> String {
    let source = html_escape(src);
    let alt = html_escape(alt.unwrap_or_default());
    let inert_css = if inert { "pointer-events:none;" } else { "" };
    let draggable = if inert { " draggable=\"false\"" } else { "" };
    if let Some(crop) = crop.filter(|crop| crop.is_visible() && !crop.is_identity()) {
        let visible_width = crop.visible_width();
        let visible_height = crop.visible_height();
        let width = 100.0 / visible_width;
        let height = 100.0 / visible_height;
        let left = -crop.left / visible_width * 100.0;
        let top = -crop.top / visible_height * 100.0;
        let crop_attr = format!(
            "l={} t={} r={} b={}",
            crop_fraction(crop.left),
            crop_fraction(crop.top),
            crop_fraction(crop.right),
            crop_fraction(crop.bottom)
        );
        return format!(
            r#"<div class="picture-crop" data-crop="{crop_attr}" style="position:relative;width:100%;height:100%;overflow:hidden;{inert_css}"><img src="{source}" alt="{alt}"{draggable} style="position:absolute;display:block;left:{}%;top:{}%;width:{}%;height:{}%;max-width:none;object-fit:fill;{inert_css}"/></div>"#,
            css_percent(left),
            css_percent(top),
            css_percent(width),
            css_percent(height)
        );
    }
    format!(
        r#"<img src="{source}" alt="{alt}"{draggable} style="width:100%;height:100%;object-fit:contain;display:block;{inert_css}"/>"#
    )
}

fn shape_css(e: &crate::types::SlideElement, fill: &str) -> String {
    let shape_type = e.content.shape_type.as_deref().unwrap_or("rectangle");
    let mut css = format!(
        "background:{};",
        html_escape(&css_color(Some(fill), "transparent"))
    );
    match shape_type {
        "circle" | "ellipse" | "oval" => css.push_str("border-radius:50%;"),
        "rounded" | "roundrect" | "roundRect" => {
            let radius = e.style.border_radius.unwrap_or(12.0);
            css.push_str(&format!("border-radius:{radius}px;"));
        }
        "triangle" => css.push_str("clip-path:polygon(50% 0%, 0% 100%, 100% 100%);"),
        "diamond" => css.push_str("clip-path:polygon(50% 0%, 100% 50%, 50% 100%, 0% 50%);"),
        "line" => css.push_str("background:transparent;border-top:1px solid currentColor;"),
        _ => {
            if let Some(radius) = e.style.border_radius {
                css.push_str(&format!("border-radius:{radius}px;"));
            }
        }
    }
    if let Some(stroke) = e.style.stroke.as_deref() {
        let width = e
            .style
            .stroke_width
            .filter(|value| value.is_finite() && *value > 0.0)
            .unwrap_or(1.0)
            .min(1000.0);
        let stroke_color = html_escape(&css_color(Some(stroke), "transparent"));
        if shape_type == "line" {
            css.push_str(&format!("border-top:{width}px solid {stroke_color};"));
        } else {
            css.push_str(&format!("border:{width}px solid {stroke_color};"));
        }
    }
    if let Some(opacity) = e.style.opacity.filter(|value| value.is_finite()) {
        css.push_str(&format!("opacity:{};", opacity.clamp(0.0, 1.0)));
    }
    css
}

/// CSS background value for an authored slide background (#4198): solid,
/// gradient or image. Invalid colours fall back to the deck theme.
pub(crate) fn slide_background_css(slide: &Slide, fallback: &str) -> String {
    let bg = &slide.background;
    match bg.bg_type.as_str() {
        "gradient" => {
            if let Some(gradient) = &bg.gradient {
                let stops: Vec<String> = gradient
                    .stops
                    .iter()
                    .map(|stop| {
                        let position = if stop.position.is_finite() {
                            stop.position
                        } else {
                            0.0
                        };
                        format!(
                            "{} {:.1}%",
                            css_color(Some(&stop.color), fallback),
                            (position * 100.0).clamp(0.0, 100.0)
                        )
                    })
                    .collect();
                if !stops.is_empty() {
                    let angle = if gradient.angle.is_finite() {
                        gradient.angle
                    } else {
                        180.0
                    };
                    return format!(
                        "linear-gradient({}deg, {})",
                        angle,
                        stops.join(", ")
                    );
                }
            }
            css_color(bg.color.as_deref(), fallback)
        }
        "image" => {
            if let Some(url) = bg.image_url.as_deref().filter(|url| !url.trim().is_empty()) {
                let fit = match bg.image_fit.as_deref() {
                    Some("contain") => "contain",
                    Some("stretch") => "100% 100%",
                    _ => "cover",
                };
                let url = url
                    .trim()
                    .replace('\\', "%5C")
                    .replace('"', "%22")
                    .replace('\n', "")
                    .replace('\r', "");
                return format!(
                    "url(\"{}\") center / {} no-repeat, {}",
                    url,
                    fit,
                    css_color(bg.color.as_deref(), fallback)
                );
            }
            css_color(bg.color.as_deref(), fallback)
        }
        _ => css_color(bg.color.as_deref(), fallback),
    }
}

pub(crate) fn render_slide_scene(slide: &Slide) -> String {
    render_slide_mode(slide, true)
}

/// Inert preview of a slide: no editor element IDs, no pointer interaction.
pub(crate) fn render_slide_preview(slide: &Slide) -> String {
    render_slide_mode(slide, false)
}

fn luminance_is_dark(color: &str) -> bool {
    let raw = color.trim().trim_start_matches('#');
    let hex = if raw.len() == 3 && raw.chars().all(|c| c.is_ascii_hexdigit()) {
        raw.chars().flat_map(|c| [c, c]).collect::<String>()
    } else {
        raw.to_string()
    };
    if hex.len() != 6 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return false;
    }
    let channel = |range: std::ops::Range<usize>| {
        u8::from_str_radix(&hex[range], 16).unwrap_or(255) as f64 / 255.0
    };
    let linear = |value: f64| {
        if value <= 0.03928 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(channel(0..2)) + 0.7152 * linear(channel(2..4)) + 0.0722 * linear(channel(4..6)) < 0.35
}

/// #4847 — server-side imported group/connector metadata for the canvas
/// object-model layer. Empty decks keep the exact legacy markup.
fn slide_objects_attrs(slide: Option<&Slide>) -> String {
    let Some(slide) = slide else {
        return String::new();
    };
    let mut attrs = String::new();
    if !slide.groups.is_empty() {
        if let Ok(json) = serde_json::to_string(&slide.groups) {
            attrs.push_str(&format!(" data-slide-groups=\"{}\"", html_escape(&json)));
        }
    }
    if !slide.connectors.is_empty() {
        if let Ok(json) = serde_json::to_string(&slide.connectors) {
            attrs.push_str(&format!(" data-slide-connectors=\"{}\"", html_escape(&json)));
        }
    }
    attrs
}

fn render_slide_mode(slide: &Slide, interactive: bool) -> String {
    let mut html = String::new();
    let background_sample = slide
        .background
        .color
        .as_deref()
        .or_else(|| {
            slide
                .background
                .gradient
                .as_ref()
                .and_then(|gradient| gradient.stops.first())
                .map(|stop| stop.color.as_str())
        })
        .unwrap_or("#ffffff");
    let fallback_ink = if luminance_is_dark(background_sample) {
        "#f8fafc"
    } else {
        "#0f172a"
    };
    for (index, inherited) in slide.background.inherited_elements.iter().enumerate() {
        let frame = inherited.frame;
        let fill = inherited.fill.as_deref().unwrap_or("transparent");
        let color = css_color(inherited.style.color.as_deref(), fallback_ink);
        let mut style = format!(
            "position:absolute;left:{}px;top:{}px;width:{}px;height:{}px;transform:rotate({}deg);transform-origin:center center;z-index:{};pointer-events:none;user-select:none;color:{};",
            frame.x, frame.y, frame.width, frame.height, inherited.rotation, index, color
        );
        if let Some(opacity) = inherited.opacity.filter(|value| value.is_finite()) {
            style.push_str(&format!("opacity:{};", opacity.clamp(0.0, 1.0)));
        }
        if let Some(stroke) = inherited.stroke.as_deref() {
            style.push_str(&format!("border:1px solid {};", css_color(Some(stroke), "transparent")));
        }
        let (kind, inner) = match inherited.kind {
            crate::pptx::InheritedElementKind::Picture => (
                "picture",
                inherited.image_src.as_deref().map_or_else(String::new, |src| {
                    render_picture_html(src, None, true, None)
                }),
            ),
            crate::pptx::InheritedElementKind::Shape => {
                let mut paint = format!("background:{};", css_color(Some(fill), "transparent"));
                if inherited.preset.as_deref().is_some_and(|preset| {
                    matches!(preset, "ellipse" | "round" | "roundRect")
                }) {
                    paint.push_str("border-radius:50%;");
                }
                style.push_str(&paint);
                if let Some(size) = inherited.style.font_size.filter(|value| value.is_finite()) {
                    style.push_str(&format!("font-size:{}px;", size.clamp(1.0, 1000.0)));
                }
                if let Some(family) = inherited.style.font_family.as_deref() {
                    style.push_str(&format!(
                        "font-family:{};",
                        html_escape(&crate::identity::css_font_stack(Some(family)))
                    ));
                }
                if inherited.style.bold == Some(true) {
                    style.push_str("font-weight:700;");
                }
                if inherited.style.italic == Some(true) {
                    style.push_str("font-style:italic;");
                }
                if let Some(align) = inherited.style.align.as_deref() {
                    let safe_align = match align { "center" => "center", "right" | "end" => "right", _ => "left" };
                    style.push_str(&format!("text-align:{};", safe_align));
                }
                ("shape", html_escape(inherited.text.as_deref().unwrap_or("")))
            }
        };
        html.push_str(&format!(
            "<div class=\"sl-inherited-element\" data-origin=\"{}\" data-source-part=\"{}\" data-source-id=\"{}\" data-type=\"{}\" aria-hidden=\"true\" style=\"{}\">{}</div>",
            inherited.origin.as_str(),
            html_escape(&inherited.part),
            html_escape(inherited.id.as_deref().unwrap_or("")),
            kind,
            style,
            inner
        ));
    }
    for e in &slide.elements {
        let editable_z = e.z_index.saturating_add(
            (slide
                .background
                .inherited_elements
                .len()
                .min(i32::MAX as usize) as i32)
                .saturating_add(1),
        );
        let style = format!(
            "position:absolute;left:{x}px;top:{y}px;width:{w}px;height:{h}px;transform:rotate({r}deg);transform-origin:center center;z-index:{z};",
            x = e.x, y = e.y, w = e.width, h = e.height,
            r = e.rotation, z = editable_z
        );
        let fill = e
            .style
            .fill
            .clone()
            .unwrap_or_else(|| "transparent".to_string());
        // #4187/#4198 — a shape with an authored fill paints it; text without
        // a resolved colour uses a legible ink against the effective page.
        let color = css_color(e.style.color.as_deref(), fallback_ink);
        let font_size = e.style.font_size.unwrap_or(16.0);
        let font_family = crate::identity::css_font_stack(e.style.font_family.as_deref());
        let font_weight = e
            .style
            .font_weight
            .as_deref()
            .filter(|value| !value.is_empty())
            .map_or_else(String::new, |value| format!("font-weight:{value};"));
        let font_style = e
            .style
            .font_style
            .as_deref()
            .filter(|value| !value.is_empty())
            .map_or_else(String::new, |value| format!("font-style:{value};"));
        let line_height = e
            .style
            .line_height
            .map(|value| format!("line-height:{value};"))
            .unwrap_or_default();
        let text = e
            .content
            .text
            .as_ref()
            .map_or_else(String::new, Clone::clone);
        let text_align = e
            .style
            .text_align
            .clone()
            .unwrap_or_else(|| "left".to_string());
        let justify = match text_align.as_str() {
            "center" => "center",
            "right" | "end" => "flex-end",
            _ => "flex-start",
        };
        let vertical_align = match e.style.vertical_align.as_deref() {
            Some("middle" | "center") => "center",
            Some("bottom" | "end") => "flex-end",
            _ => "center",
        };
        let kind = e.element_type.as_str();
        let (inner, paint) = match kind {
            "table" => (
                e.content
                    .table_data
                    .as_ref()
                    .map(render_table_html)
                    .unwrap_or_else(|| html_escape(&text)),
                "background:transparent;padding:0;".to_string(),
            ),
            "chart" => (
                e.content
                    .chart_data
                    .as_ref()
                    .map(|data| render_chart_html(&text, data))
                    .unwrap_or_else(|| html_escape(&text)),
                "background:transparent;padding:0;".to_string(),
            ),
            "image" => {
                let src = e
                    .content
                    .src
                    .as_ref()
                    .map_or_else(String::new, Clone::clone);
                let inner = if src.is_empty() {
                    String::new()
                } else {
                    render_picture_html(&src, e.content.crop.as_ref(), true, e.content.alt.as_deref())
                };
                (inner, "background:transparent;padding:0;".to_string())
            }
            "shape" => {
                if e.content.paragraphs.is_empty() && text.is_empty() {
                    (String::new(), shape_css(e, &fill))
                } else {
                    (render_text_html(e), shape_css(e, &fill))
                }
            }
            _ => (render_text_html(e), "background:transparent;".to_string()),
        };
        let id_attr = if interactive {
            format!("data-id=\"{}\"", html_escape(&e.id))
        } else {
            format!("data-preview-id=\"{}\"", html_escape(&e.id))
        };
        let class = if interactive {
            "sl-element"
        } else {
            "sl-element sl-preview-element"
        };
        let inert = if interactive && !e.locked {
            ""
        } else {
            "pointer-events:none;"
        };
        let inert_attr = if interactive {
            ""
        } else {
            " aria-hidden=\"true\""
        };
        // Shapes carry their fill/paint; a text-bearing shape (the blue rounded
        // callout) paints the authored preset/radius too (#4187), while plain
        // text boxes stay transparent so the deck page shows through.
        let text_has_shape_paint = (kind == "text" || kind == "title")
            && e.style.fill.is_some()
            && (e.content.shape_type.is_some() || e.style.border_radius.is_some());
        let background = if kind == "shape" {
            paint
        } else if text_has_shape_paint {
            shape_css(e, &fill)
        } else {
            let mut base = paint;
            if let Some(fill_value) = e.style.fill.as_deref() {
                if kind != "table" && kind != "chart" && kind != "image" {
                    base.push_str(&format!(
                        "background:{};",
                        html_escape(&css_color(Some(fill_value), "transparent"))
                    ));
                }
            }
            base
        };
        let opacity = if kind == "shape" {
            String::new()
        } else {
            e.style
                .opacity
                .filter(|value| value.is_finite())
                .map(|value| format!("opacity:{};", value.clamp(0.0, 1.0)))
                .unwrap_or_default()
        };
        let padding = if kind == "shape" || kind == "image" || kind == "table" || kind == "chart" {
            "padding:0;"
        } else {
            "padding:4px;"
        };
        html.push_str(&format!(
            r##"<div class="{class}" {id_attr} data-type="{kind_attr}" data-rotation="{r}"{inert_attr} style="{style}{inert}{fw}{fst}{lh}color:{color};font-size:{fs}px;font-family:{ff};text-align:{ta};display:flex;align-items:{va};justify-content:{jc};{background}{opacity}{padding}overflow:{overflow};">{inner}</div>"##,
            class = class,
            id_attr = id_attr,
            kind_attr = html_escape(kind),
            r = e.rotation,
            inert_attr = inert_attr,
            style = style,
            inert = inert,
            fw = font_weight,
            fst = font_style,
            lh = line_height,
            color = html_escape(&color),
            fs = font_size,
            ff = html_escape(&font_family),
            ta = html_escape(&text_align),
            va = vertical_align,
            jc = justify,
            background = background,
            opacity = opacity,
            padding = padding,
            overflow = if kind == "shape" && e.content.shape_type.as_deref() != Some("line") { "hidden" } else if kind == "image" || kind == "table" || kind == "chart" { "hidden" } else { "visible" },
            inner = inner
        ));
    }
    if let Some(media) = &slide.media {
        for item in media {
            if item.media_type != "image" {
                continue;
            }
            html.push_str(&format!(
                r#"<img class="sl-media" src="{}" alt="" draggable="false" style="position:absolute;left:{}px;top:{}px;width:{}px;height:{}px;object-fit:contain;z-index:1;pointer-events:none;">"#,
                html_escape(&item.src),
                item.x,
                item.y,
                item.width,
                item.height
            ));
        }
    }
    html
}

pub(super) fn render_slide(slide: &Slide) -> String {
    render_slide_scene(slide)
}
