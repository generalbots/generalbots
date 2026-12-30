//! Deck-level toolbar forms: share, AI prompt, new slide, speaker notes,
//! background, transition, animation, export and master slide.
//!
//! These forms act on the deck or on the slide the toolbar was opened from, so
//! they read `presentation_id` (accepting the GET bridge's `id` alias) and pass
//! it through `hx-vals` — see `crate::ui_fragments::deck_id`.

use crate::ui_fragments::html_escape;
use axum::{response::Html, Json};
pub async fn handle_share_form(Json(payload): Json<serde_json::Value>) -> Html<String> {
    let id = payload
        .get("presentation_id")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    Html(format!(
        r##"<form class="sl-form" hx-post="/api/slides/cursor" hx-vals='{{"presentation_id":"{id}","action":"share"}}' hx-swap="none" hx-on::after-request="if(event.detail.successful) afterSlideInsert(this)" style="padding:16px;display:flex;flex-direction:column;gap:12px;">
<label style="color:#f8fafc;font-size:13px;"><span data-i18n="slides-share-email">Email</span>
<input type="email" name="email" required style="width:100%;padding:8px;background:#0f172a;border:1px solid #334155;border-radius:4px;color:#f8fafc;margin-top:4px;" />
</label>
<label style="color:#f8fafc;font-size:13px;"><span data-i18n="slides-share-permission">Permission</span>
<select name="permission" style="width:100%;padding:8px;background:#0f172a;border:1px solid #334155;border-radius:4px;color:#f8fafc;margin-top:4px;">
<option value="view" data-i18n="slides-share-view">View</option>
<option value="comment" data-i18n="slides-share-comment">Comment</option>
<option value="edit" selected data-i18n="slides-share-edit">Edit</option>
<option value="present" data-i18n="slides-share-present">Present</option>
</select>
</label>
<button type="submit" style="background:#3b82f6;color:white;border:none;padding:10px;border-radius:4px;cursor:pointer;font-weight:600;" data-i18n="action-share">Share</button>
</form>"##,
        id = html_escape(id)
    ))
}

pub async fn handle_ai_form(Json(payload): Json<serde_json::Value>) -> Html<String> {
    let id = payload
        .get("presentation_id")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let prompt = payload.get("prompt").and_then(|v| v.as_str()).unwrap_or("");
    // #3842 — `POST /api/slides/ai` takes `slide_index`, not the shell's
    // `current_slide`. Bind the index the dialog was opened on so the form
    // carries the contract field even before the editor module runs its stale
    // check. The prompt stays out of `hx-vals` (#3840): the textarea is the
    // live instruction.
    let slide_index = crate::ui_fragments::slide_index(&payload);
    let mut values = serde_json::json!({ "presentation_id": id });
    if let Some(index) = slide_index {
        values["slide_index"] = serde_json::json!(index);
    }
    let values = html_escape(&values.to_string());
    let slide_attr = slide_index.map_or_else(String::new, |index| index.to_string());
    Html(format!(
        r##"<form class="sl-form" hx-post="/api/slides/ai" hx-vals='{values}' data-slide-index="{slide_attr}" hx-swap="none" style="padding:16px;display:flex;flex-direction:column;gap:12px;">
<label style="color:#f8fafc;font-size:13px;"><span data-i18n="slides-ai-prompt-label">What do you want the AI to create?</span>
<textarea name="prompt" rows="4" data-i18n-placeholder="slides-ai-prompt-placeholder" placeholder="e.g. Create 3 slides about the benefits of AI in business" required style="width:100%;padding:8px;background:#0f172a;border:1px solid #4338ca;border-radius:4px;color:#f8fafc;margin-top:4px;font-family:inherit;resize:vertical;">{prompt}</textarea>
</label>
<button type="submit" style="background:#6366f1;color:white;border:none;padding:10px;border-radius:4px;cursor:pointer;font-weight:600;min-height:44px;">✨ <span data-i18n="slides-ai-generate">Generate slides</span></button>
</form>"##,
        prompt = html_escape(prompt)
    ))
}

pub async fn handle_new_slide_form(Json(payload): Json<serde_json::Value>) -> Html<String> {
    let id = html_escape(&crate::ui_fragments::deck_id(&payload));
    // The position box used to ship `value="0"`, so "+ → Adicionar Slide" on
    // slide 5 inserted a slide before slide 1 and the canvas kept showing the
    // same slide: the deck looked unchanged (UAT SLIDE-02). A known current
    // slide defaults to "right after it"; without one the field is empty and
    // the handler appends, never inserting in front of the deck.
    let position = match crate::ui_fragments::slide_index(&payload) {
        Some(index) => (index + 1).to_string(),
        None => String::new(),
    };
    Html(format!(
        r##"<form class="sl-form" hx-post="/api/slides/slide/add" hx-vals='{{"presentation_id":"{id}"}}' hx-swap="none" hx-on::after-request="if(event.detail.successful) afterSlideInsert(this)" style="padding:16px;display:flex;flex-direction:column;gap:12px;">
<label style="color:#f8fafc;font-size:13px;"><span data-i18n="slides-masters-change-layout">Layout</span>
<select name="layout" style="width:100%;padding:8px;background:#0f172a;border:1px solid #334155;border-radius:4px;color:#f8fafc;margin-top:4px;">
<option value="title" data-i18n="slides-insert-layout-title">Title slide</option>
<option value="content" data-i18n="slides-insert-layout-content">Title and content</option>
<option value="two_column" data-i18n="slides-insert-layout-two-column">Two columns</option>
<option value="section" data-i18n="slides-insert-layout-section">Section header</option>
<option value="image" data-i18n="slides-insert-layout-image">Image highlight</option>
<option value="chart" data-i18n="slides-layout-chart">Chart</option>
<option value="poster" data-i18n="slides-layout-poster">Poster</option>
<option value="blank" data-i18n="slides-insert-layout-blank">Blank</option>
</select>
</label>
<label style="color:#f8fafc;font-size:13px;"><span data-i18n="slides-new-slide-position">Position (index)</span>
<input type="number" name="position" value="{position}" min="0" data-i18n-placeholder="slides-new-slide-position-placeholder" placeholder="end" style="width:100%;padding:8px;background:#0f172a;border:1px solid #334155;border-radius:4px;color:#f8fafc;margin-top:4px;" />
</label>
<button type="submit" style="background:#3b82f6;color:white;border:none;padding:10px;border-radius:4px;cursor:pointer;font-weight:600;" data-i18n="slides-add-slide">Add slide</button>
</form>"##,
        id = id,
        position = position
    ))
}

pub async fn handle_notes_form(Json(payload): Json<serde_json::Value>) -> Html<String> {
    let id = payload
        .get("presentation_id")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let idx = payload
        .get("slide_index")
        .and_then(|v| {
            v.as_u64().or_else(|| {
                v.as_str()
                    .and_then(|text| text.trim().parse::<u64>().ok())
            })
        })
        .unwrap_or(0);
    let notes = payload.get("notes").and_then(|v| v.as_str()).unwrap_or("");
    let field = format!(
        r#"<label style="color:#f8fafc;font-size:13px;" data-i18n="slides-notes-label">Presenter notes (not visible to the public)
<textarea name="notes" rows="6" data-i18n-placeholder="slides-notes-placeholder" placeholder="Write speaker notes…" style="width:100%;padding:8px;background:#0f172a;border:1px solid #334155;border-radius:4px;color:#f8fafc;margin-top:4px;font-family:inherit;resize:vertical;">{}</textarea>
</label>"#,
        html_escape(notes)
    );
    Html(format!(
        r##"<form class="sl-form" hx-post="/api/slides/slide/notes" hx-vals='{{"presentation_id":"{id}","slide_index":"{idx}"}}' hx-swap="none" hx-on::after-request="if(event.detail.successful) afterSlideInsert(this)" style="padding:16px;display:flex;flex-direction:column;gap:12px;">
{field}
<button type="submit" data-i18n="slides-notes-save" style="background:#3b82f6;color:white;border:none;padding:10px;border-radius:4px;cursor:pointer;font-weight:600;">Save Notes</button>
</form>"##,
        id = html_escape(id),
        idx = idx,
    ))
}

pub async fn handle_background_form(Json(payload): Json<serde_json::Value>) -> Html<String> {
    let id = payload
        .get("presentation_id")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    Html(format!(
        r##"<form class="sl-form" hx-post="/api/slides/element/update" hx-vals='{{"presentation_id":"{id}","target":"background"}}' hx-swap="none" hx-on::after-request="if(event.detail.successful) afterSlideInsert(this)" style="padding:16px;display:flex;flex-direction:column;gap:12px;">
<label style="color:#f8fafc;font-size:13px;"><span data-i18n="slides-background-type">Background type</span>
<select name="bg_type" style="width:100%;padding:8px;background:#0f172a;border:1px solid #334155;border-radius:4px;color:#f8fafc;margin-top:4px;">
<option value="solid" data-i18n="slides-background-solid">Solid colour</option>
<option value="gradient" data-i18n="slides-background-gradient">Gradient</option>
<option value="image" data-i18n="slides-shared-image">Image</option>
</select>
</label>
<label style="color:#f8fafc;font-size:13px;"><span data-i18n="slides-background-primary-color">Primary colour</span>
<input type="color" name="color" value="#0f172a" style="width:100%;height:36px;background:#0f172a;border:1px solid #334155;border-radius:4px;margin-top:4px;" />
</label>
<label style="color:#f8fafc;font-size:13px;"><span data-i18n="slides-background-image-url">Background image (URL)</span>
<input type="url" name="image_url" placeholder="https://..." style="width:100%;padding:8px;background:#0f172a;border:1px solid #334155;border-radius:4px;color:#f8fafc;margin-top:4px;" />
</label>
<button type="submit" style="background:#3b82f6;color:white;border:none;padding:10px;border-radius:4px;cursor:pointer;font-weight:600;" data-i18n="slides-background-apply">Apply background</button>
</form>"##,
        id = html_escape(id)
    ))
}

pub async fn handle_transition_form(Json(payload): Json<serde_json::Value>) -> Html<String> {
    let id = payload
        .get("presentation_id")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let idx = payload
        .get("slide_index")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let ttype = payload
        .get("transition_type")
        .and_then(|v| v.as_str())
        .unwrap_or("none");
    Html(format!(
        r##"<form class="sl-form" hx-post="/api/slides/transition" hx-vals='{{"presentation_id":"{id}","slide_index":"{idx}","transition_type":"{ttype}"}}' hx-swap="none" hx-on::after-request="if(event.detail.successful) afterSlideInsert(this)" style="padding:16px;display:flex;flex-direction:column;gap:12px;">
<label style="color:#f8fafc;font-size:13px;"><span data-i18n="slides-transition-duration">Duration (ms)</span>
<input type="number" name="duration" value="500" min="100" max="5000" step="100" style="width:100%;padding:8px;background:#0f172a;border:1px solid #334155;border-radius:4px;color:#f8fafc;margin-top:4px;" />
</label>
<label style="color:#f8fafc;font-size:13px;"><span data-i18n="slides-anim-direction">Direction</span>
<select name="direction" style="width:100%;padding:8px;background:#0f172a;border:1px solid #334155;border-radius:4px;color:#f8fafc;margin-top:4px;">
<option value="left" data-i18n="slides-anim-dir-left">Left</option>
<option value="right" data-i18n="slides-anim-dir-right">Right</option>
<option value="up" data-i18n="slides-anim-dir-up">Up</option>
<option value="down" data-i18n="slides-anim-dir-down">Down</option>
<option value="in" data-i18n="slides-transition-dir-in">In</option>
<option value="out" data-i18n="slides-transition-dir-out">Out</option>
</select>
</label>
<button type="submit" style="background:#3b82f6;color:white;border:none;padding:10px;border-radius:4px;cursor:pointer;font-weight:600;" data-i18n="slides-transition-apply">Apply transition</button>
</form>"##,
        id = html_escape(id),
        idx = idx,
        ttype = html_escape(ttype)
    ))
}

pub async fn handle_animation_form(Json(payload): Json<serde_json::Value>) -> Html<String> {
    let id = payload
        .get("presentation_id")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let atype = payload
        .get("type")
        .and_then(|v| v.as_str())
        .unwrap_or("fade_in");
    let element_id = payload
        .get("element_id")
        .and_then(|v| v.as_str())
        .unwrap_or("");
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
    Html(format!(
        r##"<form class="sl-form" hx-post="/api/slides/element/update" hx-vals='{{"presentation_id":"{id}","slide_index":"{idx}","element_id":"{eid}","action":"add_animation","animation_type":"{atype}"}}' hx-swap="none" hx-on::after-request="if(event.detail.successful) afterSlideInsert(this)" style="padding:16px;display:flex;flex-direction:column;gap:12px;">
<div style="display:grid;grid-template-columns:1fr 1fr;gap:8px;">
<label style="color:#f8fafc;font-size:13px;"><span data-i18n="slides-animation-duration">Duration (s)</span>
<input type="number" name="duration" value="0.5" min="0.1" max="10" step="0.1" style="width:100%;padding:8px;background:#0f172a;border:1px solid #334155;border-radius:4px;color:#f8fafc;margin-top:4px;" />
</label>
<label style="color:#f8fafc;font-size:13px;"><span data-i18n="slides-animation-delay">Delay (s)</span>
<input type="number" name="delay" value="0" min="0" max="10" step="0.1" style="width:100%;padding:8px;background:#0f172a;border:1px solid #334155;border-radius:4px;color:#f8fafc;margin-top:4px;" />
</label>
</div>
<label style="color:#f8fafc;font-size:13px;"><span data-i18n="slides-animation-trigger">Trigger</span>
<select name="trigger" style="width:100%;padding:8px;background:#0f172a;border:1px solid #334155;border-radius:4px;color:#f8fafc;margin-top:4px;">
<option value="on_click" data-i18n="slides-anim-start-click">On click</option>
<option value="on_load" data-i18n="slides-animation-trigger-on-load">On appear</option>
<option value="with_previous" data-i18n="slides-anim-start-with">With previous</option>
<option value="after_previous" data-i18n="slides-anim-start-after">After previous</option>
</select>
</label>
<button type="submit" style="background:#3b82f6;color:white;border:none;padding:10px;border-radius:4px;cursor:pointer;font-weight:600;" data-i18n="slides-animation-apply">Apply animation</button>
</form>"##,
        id = html_escape(id),
        atype = html_escape(atype),
        eid = html_escape(element_id),
        idx = idx
    ))
}

pub async fn handle_export_form(Json(payload): Json<serde_json::Value>) -> Html<String> {
    let id = crate::ui_fragments::deck_id(&payload);
    let previous_format = match payload
        .get("format")
        .and_then(|value| value.as_str())
        .unwrap_or("pptx")
        .trim()
        .to_ascii_lowercase()
        .as_str()
    {
        "markdown" => "md".to_string(),
        other => other.to_string(),
    };
    let previous_filename = payload
        .get("filename")
        .and_then(|value| value.as_str())
        .unwrap_or("");
    let formats = [
        ("pptx", "PPTX (PowerPoint)"),
        ("pdf", "PDF (one slide per page)"),
        ("odp", "ODP (OpenDocument)"),
        ("html", "HTML"),
        ("svg", "SVG (first slide)"),
        ("png", "PNG (current slide)"),
        ("md", "Markdown"),
        ("json", "JSON (deck model)"),
    ];
    let options = formats
        .iter()
        .map(|(value, label)| {
            format!(
                r##"<option value="{value}"{selected}>{label}</option>"##,
                value = html_escape(*value),
                selected = if *value == previous_format {
                    " selected"
                } else {
                    ""
                },
                label = html_escape(*label),
            )
        })
        .collect::<String>();
    Html(format!(
        r##"<div class="sl-export-dialog" data-slides-export-dialog="1" style="display:flex;flex-direction:column;gap:10px;">
<div class="sl-export-heading" style="display:flex;align-items:center;justify-content:space-between;gap:8px;">
<h3 id="slides-export-title" data-i18n="slides-export-title" style="margin:0;font-size:16px;font-weight:600;">Export presentation</h3>
<button type="button" data-slides-export-close="1" data-i18n="action-close" aria-label="Close" title="Close" style="min-height:44px;min-width:44px;border:1px solid var(--id-line);border-radius:var(--id-radius-sm);background:transparent;color:inherit;cursor:pointer;">Close</button>
</div>
<form class="sl-form sl-export-form" data-slides-export-form="1" data-presentation-id="{id}" aria-labelledby="slides-export-title" onsubmit="return GBSlidesExport(event)" style="display:flex;flex-direction:column;gap:12px;">
<label style="display:flex;flex-direction:column;gap:4px;font-size:13px;">
<span data-i18n="slides-export-filename">File name</span>
<input type="text" name="filename" value="{filename}" data-i18n-placeholder="slides-export-filename-placeholder" placeholder="Presentation name" autocomplete="off" style="width:100%;padding:8px;border:1px solid var(--id-line);border-radius:var(--id-radius-sm);background:var(--id-surface-solid);color:inherit;" />
</label>
<label style="display:flex;flex-direction:column;gap:4px;font-size:13px;">
<span data-i18n="slides-export-format">Format</span>
<select name="format" style="width:100%;padding:8px;border:1px solid var(--id-line);border-radius:var(--id-radius-sm);background:var(--id-surface-solid);color:inherit;">{options}</select>
</label>
<div data-slides-export-progress="1" role="status" aria-live="polite" aria-atomic="true" data-state="idle" style="min-height:20px;font-size:12px;"></div>
<progress data-slides-export-bar="1" max="100" value="0" aria-hidden="true" style="width:100%;height:6px;"></progress>
<div style="display:flex;gap:8px;justify-content:flex-end;">
<button type="button" data-slides-export-close="1" data-i18n="action-close" style="min-height:44px;padding:8px 12px;border:1px solid var(--id-line);border-radius:var(--id-radius-sm);background:transparent;color:inherit;cursor:pointer;">Close</button>
<button type="submit" data-slides-export-submit="1" data-i18n="slides-export-download" style="min-height:44px;padding:8px 14px;border:none;border-radius:var(--id-radius-sm);background:var(--id-accent);color:var(--id-on-accent);cursor:pointer;font-weight:600;">Download</button>
</div>
</form>
</div>"##,
        id = html_escape(&id),
        filename = html_escape(previous_filename),
        options = options,
    ))
}

pub async fn handle_master_form(Json(payload): Json<serde_json::Value>) -> Html<String> {
    let id = payload
        .get("presentation_id")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    Html(format!(
        r##"<form class="sl-form" hx-post="/api/slides/theme" hx-vals='{{"presentation_id":"{id}","action":"set_master"}}' hx-swap="none" hx-on::after-request="if(event.detail.successful) afterSlideInsert(this)" style="padding:16px;display:flex;flex-direction:column;gap:12px;">
<label style="color:#f8fafc;font-size:13px;"><span data-i18n="slides-master-title">Slide master</span>
<select name="master_id" style="width:100%;padding:8px;background:#0f172a;border:1px solid #334155;border-radius:4px;color:#f8fafc;margin-top:4px;">
<option value="default" data-i18n="slides-theme-default">Default</option>
<option value="title_only" data-i18n="slides-master-layout-title-only">Title only</option>
<option value="blank" data-i18n="slides-insert-layout-blank">Blank</option>
<option value="section" data-i18n="slides-insert-layout-section">Section header</option>
<option value="comparison" data-i18n="slides-master-comparison">Comparison</option>
</select>
</label>
<button type="submit" style="background:#3b82f6;color:white;border:none;padding:10px;border-radius:4px;cursor:pointer;font-weight:600;" data-i18n="slides-master-apply">Apply master</button>
</form>"##,
        id = html_escape(id)
    ))
}
