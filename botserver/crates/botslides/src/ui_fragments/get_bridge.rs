//! GET bridge for the slides shell (#1707).
//!
//! `slides.html` and its modules load every form/modal/panel fragment with
//! `hx-get` (hx-vals become query parameters), while the handlers were
//! registered as POST with a JSON body — each of those calls answered
//! 404/405 and the app rendered as an empty shell. This bridge accepts GET
//! with query parameters, converts them to the `Json` payload the existing
//! handlers expect and dispatches by path. POST callers keep working: the
//! original routes stay registered unchanged.

use std::collections::HashMap;
use std::sync::Arc;

use axum::extract::{Extension, Path, Query, State};
use axum::http::{header, HeaderMap};
use axum::response::{Html, IntoResponse, Response};
use axum::Json;

use super::html_escape;
use botsecurity_core::artifact_classification::Classification;
use crate::auth::{SlidesUnauthorized, SlidesUser};
use crate::storage::{DriveOps, PRESENTATION_NOT_FOUND};
use crate::types::Presentation;
use crate::SlidesState;

type Params = HashMap<String, String>;

/// Resolves the suite UI root the same way the server does: `BOTUI_PATH`
/// first, then the checkout-relative locations. The bridge used to read only
/// `BOTUI_PATH`, so a dev server without that variable answered the app shell
/// and every asset with "route not found" instead of the file (#2151).
fn ui_root() -> Option<std::path::PathBuf> {
    if let Ok(configured) = std::env::var("BOTUI_PATH") {
        let path = std::path::PathBuf::from(configured);
        if path.exists() {
            return Some(path);
        }
    }
    ["./botui/ui/suite", "../botui/ui/suite"]
        .iter()
        .map(std::path::PathBuf::from)
        .find(|path| path.exists())
}

/// Serves the Slides shell and its assets when the `/suite/slides/*path`
/// wildcard shadows the `/suite` static mount. Only files inside
/// `BOTUI_PATH/slides` are eligible; any path with `.`/`..`/empty segments or
/// a non-asset extension is rejected so a crafted path can never read outside
/// the UI directory (#1715).
async fn serve_ui_asset(path: &str) -> Option<Response> {
    let last = path.rsplit('/').next().unwrap_or(path);
    let (_, ext) = last.rsplit_once('.')?;
    let ext = ext.to_ascii_lowercase();
    if !matches!(
        ext.as_str(),
        "html"
            | "css"
            | "js"
            | "mjs"
            | "json"
            | "svg"
            | "png"
            | "jpg"
            | "jpeg"
            | "gif"
            | "webp"
            | "ico"
            | "woff"
            | "woff2"
            | "ttf"
            | "map"
            | "txt"
    ) {
        return None;
    }
    if path.contains('\\')
        || path
            .split('/')
            .any(|part| part.is_empty() || part == "." || part == ".." || part.contains('\0'))
    {
        return None;
    }
    let full = ui_root()?.join("slides").join(path);
    let canonical_root = tokio::fs::canonicalize(ui_root()?.join("slides")).await.ok()?;
    let canonical_full = tokio::fs::canonicalize(&full).await.ok()?;
    if !canonical_full.starts_with(&canonical_root) {
        return None;
    }
    let bytes = tokio::fs::read(&canonical_full).await.ok()?;
    let mime = match ext.as_str() {
        "html" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" => "application/javascript; charset=utf-8",
        "json" | "map" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        _ => "text/plain; charset=utf-8",
    };
    Some(([(header::CONTENT_TYPE, mime)], bytes).into_response())
}

fn to_json(mut params: Params) -> Json<serde_json::Value> {
    // The shell toolbar and modals predate the typed API: they address the
    // deck as `id` and the slide as `slide`, while the fragment handlers read
    // `presentation_id` and `slide_index`. Alias both here so a toolbar action
    // targets the open deck instead of an empty id.
    if let Some(value) = params.get("id").cloned() {
        params.entry("presentation_id".to_string()).or_insert(value);
    }
    if let Some(value) = params.get("slide").cloned() {
        if value.chars().all(|character| character.is_ascii_digit()) {
            params.entry("slide_index".to_string()).or_insert(value);
        }
    }
    Json(serde_json::Value::Object(
        params
            .into_iter()
            .map(|(key, value)| (key, serde_json::Value::String(value)))
            .collect(),
    ))
}

fn request_locale(headers: &HeaderMap) -> botlib::i18n::Locale {
    botlib::i18n::locale_from_request(
        headers
            .get(botlib::i18n::LOCALE_HEADER)
            .and_then(|value| value.to_str().ok()),
        headers
            .get(header::ACCEPT_LANGUAGE)
            .and_then(|value| value.to_str().ok()),
    )
}

pub(crate) fn localized_default_title(locale: &botlib::i18n::Locale) -> String {
    let title = botlib::i18n::get(locale, "slides-default-title");
    if title.trim().is_empty() || title == "slides-default-title" || title.starts_with('[') {
        botlib::i18n::get(&botlib::i18n::Locale::default(), "slides-default-title")
    } else {
        title
    }
}

/// The deck an empty session starts from. `id` must be a real, unique deck
/// id (never the literal `current`) so an unsaved blank deck cannot be
/// persisted under a shared sentinel and overwrite another deck.
pub(crate) fn blank_presentation(
    owner_id: &str,
    id: &str,
    locale: &botlib::i18n::Locale,
) -> Presentation {
    let theme = crate::utils::create_default_theme();
    Presentation {
        id: id.to_string(),
        name: localized_default_title(locale),
        owner_id: owner_id.to_string(),
        slides: vec![crate::utils::create_blank_slide(&theme)],
        theme,
        created_at: chrono::Utc::now(),
        updated_at: chrono::Utc::now(),
        source_bucket: None,
        source_path: None,
        slide_size: None,
        // A collaboration guest gets the same persisted named sections.
        sections: Vec::new(),
        classification: Some(serde_json::json!({
            "level": "internal",
            "label": "Internal",
            "exportAuthorized": true,
            "shareable": false
        })),
    }
}

/// Resolves the deck for a fragment load.
///
/// - empty / `new`: no id was asked for → a fresh blank deck with a new id.
/// - `current`: legacy sentinel, never a real stored deck → treat as "no id".
/// - `transient_new && id`: a client-minted id for an unsaved blank deck →
///   render a blank deck with that exact id (not persisted) so parallel
///   fragment loads share one identity.
/// - otherwise: a requested id must exist; a miss is `Err("deck not found")`
///   so a missing/deleted/foreign id never silently becomes a blank deck.
pub(super) async fn load_or_blank<D: DriveOps>(
    state: &Arc<SlidesState<D>>,
    user: &SlidesUser,
    id: &str,
    transient_new: bool,
) -> Result<Presentation, String> {
    load_or_blank_for_locale(
        state,
        user,
        id,
        transient_new,
        &botlib::i18n::Locale::default(),
    )
    .await
}

pub(crate) async fn load_or_blank_for_locale<D: DriveOps>(
    state: &Arc<SlidesState<D>>,
    user: &SlidesUser,
    id: &str,
    transient_new: bool,
    locale: &botlib::i18n::Locale,
) -> Result<Presentation, String> {
    let requested = id.trim();
    if requested.is_empty() || requested == "new" || requested == "current" {
        return Ok(blank_presentation(
            user.owner_id(),
            &uuid::Uuid::new_v4().to_string(),
            locale,
        ));
    }
    // Ownership is authoritative: a deck stored under the caller's own prefix
    // is theirs even when the grant row was written with a different identity
    // shape (email vs UUID vs desktop-local). Only a miss falls through to the
    // collaborator grants (#3353).
    if let Some(drive) = state.drive.as_ref() {
        if let Ok(presentation) =
            crate::storage::load_presentation_by_id(drive, user.owner_id(), requested).await
        {
            return Ok(presentation);
        }
    }
    let scope = crate::access::resolve_deck_scope(state, requested, user).await;
    if !scope.can_read() {
        return Err("Deck not found".to_string());
    }
    match state.drive.as_ref() {
        Some(drive) => {
            match crate::storage::load_presentation_by_id(drive, &scope.storage_owner, requested)
                .await
            {
                Ok(presentation) => Ok(presentation),
                // #3734 — a transient read failure must not become a blank
                // deck, even for a `new=1` fragment load.
                Err(error) if transient_new && error == PRESENTATION_NOT_FOUND => {
                    Ok(blank_presentation(user.owner_id(), requested, locale))
                }
                Err(_) => Err("Deck not found".to_string()),
            }
        }
        None if transient_new => Ok(blank_presentation(user.owner_id(), requested, locale)),
        None => Err("Deck not found".to_string()),
    }
}

fn thumbnail_html(pres: &Presentation, index: usize, total: usize) -> String {
    let slide = &pres.slides[index];
    let delete_button = if total > 1 {
        format!(
            r##"<button type="button" title="Delete slide" onclick="event.stopPropagation()" hx-post="/api/slides/slide/delete" hx-vals='{{"presentation_id":"{id}","slide_index":{index}}}' hx-swap="none" hx-on::after-request="if(event.detail.successful) refreshSlideView()" style="background:#7f1d1d;color:#fecaca;border:1px solid #991b1b;border-radius:3px;cursor:pointer;font-size:11px;line-height:1;padding:2px 4px;">×</button>"##,
            id = html_escape(&pres.id),
            index = index
        )
    } else {
        String::new()
    };
    // #3711 — a stable key survives reorder, so the windowed rail can keep an
    // unchanged preview instead of re-rendering the whole deck.
    let key = if slide.id.is_empty() {
        index.to_string()
    } else {
        slide.id.clone()
    };
    // #4192 — the rail is a miniature of the authored page, scaled once as a
    // scene instead of letting full-size nodes spill through the rail.
    let page = crate::layouts::page_for_slide_in(pres, slide);
    let page_w = page.width.max(1.0);
    let page_h = page.height.max(1.0);
    let thumb_w = 160.0_f64;
    let scale = thumb_w / page_w;
    let bg = super::sidebars::slide_background_css(slide, &pres.theme.colors.background);
    let bg_css = html_escape(&bg);
    format!(
        r#"<div class="sl-thumb" data-index="{index}" data-slide="{index}" data-thumb-key="{key}" data-thumb-total="{total}" data-page-width="{pw}" data-page-height="{ph}"{classification} style="position:relative;background:#0f172a;border:1px solid #334155;border-radius:6px;padding:6px;cursor:pointer;">
<div style="position:absolute;top:4px;right:4px;display:flex;gap:2px;z-index:2;">
<button type="button" title="Duplicate slide" onclick="event.stopPropagation()" hx-post="/api/slides/slide/duplicate" hx-vals='{{"presentation_id":"{id}","slide_index":{index}}}' hx-swap="none" hx-on::after-request="if(event.detail.successful) refreshSlideView()" style="background:#1e3a8a;color:#bfdbfe;border:1px solid #1d4ed8;border-radius:3px;cursor:pointer;font-size:11px;line-height:1;padding:2px 4px;">⧉</button>
{delete}
</div>
<div style="font-size:10px;color:#94a3b8;margin-bottom:4px;">Slide {n}</div>
<div class="sl-thumb-preview" style="position:relative;background:{bg_css};border-radius:4px;overflow:hidden;aspect-ratio:{pw}/{ph};width:100%;"><div class="sl-scene sl-preview-scene" aria-hidden="true" style="position:absolute;top:0;left:0;width:{pw}px;height:{ph}px;transform:scale({scale});transform-origin:top left;pointer-events:none;">{preview}</div></div>
</div>"#,
        index = index,
        n = index + 1,
        total = total,
        pw = page_w,
        ph = page_h,
        scale = scale,
        bg_css = bg_css,
        preview = super::sidebars::render_slide_preview(slide),
        id = html_escape(&pres.id),
        key = html_escape(&key),
        classification = classification_attrs(pres),
        delete = delete_button
    )
}

/// #3718 — the rail carries the source label so the client can render the same
/// banner as a preview/export. An unclassified deck gets no attribute; the
/// server never substitutes an implicit Internal label.
fn classification_attrs(pres: &Presentation) -> String {
    let Some(value) = pres.classification.as_ref() else {
        return String::new();
    };
    let Ok(classification) = Classification::from_metadata(value) else {
        return " data-classification=\"unknown\"".to_string();
    };
    format!(
        " data-classification=\"{}\" data-classification-label=\"{}\"",
        classification.level.as_str(),
        html_escape(classification.visible_label())
    )
}

fn thumbnails_html(pres: &Presentation) -> Html<String> {
    // #3756 — the rail carries the deck identity it was rendered for, so a
    // late blank-deck response can be rejected instead of replacing the
    // selected deck's thumbnails.
    let total = pres.slides.len();
    let mut html = format!(
        r#"<div class="sl-thumb-rail" data-deck-id="{}" data-thumb-total="{}" style="display:flex;flex-direction:column;gap:8px;padding:8px;">"#,
        html_escape(&pres.id),
        total
    );
    if pres.slides.is_empty() {
        html.push_str(&super::empty_fragment(
            "No slides. Add a slide to get started.",
        ));
    }
    for index in 0..total {
        html.push_str(&thumbnail_html(pres, index, total));
    }
    html.push_str("</div>");
    Html(html)
}

/// GET /suite/slides/*path — see module docs.
pub async fn get_bridge<D: DriveOps + Send + Sync + 'static>(
    State(state): State<Arc<SlidesState<D>>>,
    user: Option<Extension<SlidesUser>>,
    headers: HeaderMap,
    Path(path): Path<String>,
    Query(params): Query<Params>,
) -> Result<Response, SlidesUnauthorized> {
    // The wildcard route takes precedence over the /suite static mount, so the
    // app shell and its assets must be answered with the file here (#1715).
    // Assets are public exactly like every other /suite file, so this runs
    // before the owner check: extracting SlidesUser first answered the shell,
    // CSS and JS with 401 and the app never booted (#2151).
    if let Some(asset) = serve_ui_asset(&path).await {
        return Ok(asset);
    }
    let user = user.map(|Extension(user)| user).ok_or(SlidesUnauthorized)?;
    let user_id = user.owner_id();
    let query = params.clone();
    let json = to_json(params);
    let transient_new = query
        .get("new")
        .map(|value| value == "1" || value.eq_ignore_ascii_case("true"))
        .unwrap_or(false);
    let locale = request_locale(&headers);
    let html = match path.as_str() {
        "fragments/presentation-view" => {
            // A missing id means "new blank deck" to `load_or_blank`; no warning.
            let id = match query.get("id") {
                Some(id) => id.clone(),
                None => String::new(),
            };
            let requested_slide = query
                .get("slide_index")
                .or_else(|| query.get("slide"))
                .and_then(|value| value.parse::<usize>().ok())
                .unwrap_or(0);
            match load_or_blank_for_locale(&state, &user, &id, transient_new, &locale).await {
                Ok(pres) => Html(super::sidebars::render_presentation_view(
                    &pres,
                    requested_slide,
                )),
                Err(message) => Html(super::err_fragment(&message)),
            }
        }
        "fragments/slide-thumbnails" => {
            let id = match query.get("id") {
                Some(id) => id.clone(),
                None => String::new(),
            };
            match load_or_blank_for_locale(&state, &user, &id, transient_new, &locale).await {
                Ok(pres) => {
                    // #3711 — an edit asks for the touched preview only; the
                    // rail keeps the other thumbnails it already mounted.
                    let single = query
                        .get("index")
                        .and_then(|value| value.parse::<usize>().ok());
                    match single {
                        Some(index) if index < pres.slides.len() => Html(thumbnail_html(
                            &pres,
                            index,
                            pres.slides.len(),
                        )),
                        _ => thumbnails_html(&pres),
                    }
                }
                Err(message) => Html(super::err_fragment(&message)),
            }
        }
        "fragments/presentation-list" => {
            let items =
                crate::handlers::presentations::list_visible_presentations(&state, &user).await;
            super::sidebars::handle_presentation_list_sidebar(Json(items)).await
        }
        // "+ Nova": mint a fresh unsaved deck with a unique id.
        "fragments/new" => {
            let deck = blank_presentation(user_id, &uuid::Uuid::new_v4().to_string(), &locale);
            super::sidebars::handle_presentation_view(Json(deck)).await
        }
        "fragments/themes" => super::themes::handle_theme_picker(json).await,
        "fragments/sorter" => {
            // The sorter renders the deck's slides, so it needs the same
            // verified owner as the rest of the bridge.
            super::panels::handle_slide_sorter::<D>(State(state.clone()), user.clone(), json)
                .await?
        }
        "fragments/presenter" => super::panels::handle_presenter_panel(json).await,
        "modals/new-slide" => super::modals::handle_new_slide_modal(json).await,
        "forms/add-text" => super::toolbar::handle_add_text_form(json).await,
        "forms/add-image" => super::toolbar::handle_add_image_form(json).await,
        "forms/add-shape" => super::toolbar::handle_add_shape_form(json).await,
        "forms/add-chart" => super::toolbar::handle_add_chart_form(json).await,
        "forms/add-table" => super::toolbar::handle_add_table_form(json).await,
        "forms/notes" => {
            let Json(mut payload) = json;
            let id = super::deck_id(&payload);
            let has_notes = payload
                .get("notes")
                .and_then(|value| value.as_str())
                .is_some_and(|notes| !notes.trim().is_empty());
            if !has_notes && !id.is_empty() {
                let index = super::slide_index(&payload).unwrap_or(0);
                if let Ok(presentation) =
                    load_or_blank_for_locale(&state, &user, &id, false, &locale).await
                {
                    if let Some(notes) = presentation
                        .slides
                        .get(index)
                        .and_then(|slide| slide.notes.as_deref())
                    {
                        payload["notes"] = serde_json::Value::String(notes.to_string());
                    }
                }
            }
            super::toolbar::handle_notes_form(Json(payload)).await
        }
        "forms/background" => super::toolbar::handle_background_form(json).await,
        "forms/transition" => super::toolbar::handle_transition_form(json).await,
        "forms/animation" => super::toolbar::handle_animation_form(json).await,
        "forms/master" => super::toolbar::handle_master_form(json).await,
        "forms/export" => super::toolbar::handle_export_form(json).await,
        _ => Html(super::err_fragment(&format!("route not found: {path}"))),
    };
    Ok(html.into_response())
}

#[cfg(test)]
#[path = "get_bridge_tests.rs"]
mod get_bridge_tests;
