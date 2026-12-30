pub mod get_bridge;
pub mod legacy_insert;
pub mod modals;
pub mod panels;
pub mod sidebars;
pub mod themes;
pub mod toolbar;

#[cfg(test)]
#[path = "../owner_isolation_tests.rs"]
mod owner_isolation_tests;

use axum::{
    extract::{Query, State},
    response::Html,
    routing::{get, post},
    Json, Router,
};
use serde::Deserialize;
use std::sync::Arc;

use crate::auth::{SlidesUnauthorized, SlidesUser};
use crate::storage::DriveOps;
use crate::types::PresentationMetadata;

use legacy_insert::handle_legacy_insert;
use modals::{
    handle_add_chart_modal, handle_add_image_modal, handle_add_shape_modal, handle_add_table_modal,
    handle_add_text_modal, handle_ai_modal, handle_animation_modal, handle_background_modal,
    handle_export_modal, handle_insert_element_modal, handle_master_modal, handle_new_slide_modal,
    handle_notes_modal, handle_share_modal, handle_transition_modal,
};
use panels::{handle_presenter_panel, handle_slide_sorter, handle_theme_panel};
use sidebars::{
    handle_presentation_list_sidebar, handle_presentation_view_by_id,
    handle_presentation_view_post, handle_recent_sidebar, handle_search_sidebar,
    handle_slide_thumbnails,
};
use themes::handle_theme_picker;
use toolbar::{
    handle_add_chart_form, handle_add_image_form, handle_add_shape_form, handle_add_table_form,
    handle_add_text_form, handle_ai_form, handle_animation_form, handle_background_form,
    handle_export_form, handle_insert_element_form, handle_master_form, handle_new_slide_form,
    handle_notes_form, handle_share_form, handle_transition_form,
};

pub use botuifragments::ui_fragments::htmx_escape as html_escape;

pub fn err_fragment(msg: &str) -> String {
    if msg == "Deck not found" || msg == "Presentation not found" {
        return r##"<div class="sl-error" role="alert" data-i18n="slides-deck-not-found" style="padding:12px;border:1px solid #f87171;background:#7f1d1d;color:#fecaca;border-radius:6px;margin:8px 0;">Presentation not found</div>"##.to_string();
    }
    botuifragments::ui_fragments::error_box_keyed(
        "sl-error",
        "common-error-prefix",
        "Error:",
        msg,
    )
}

pub fn err_fragment_keyed(key: &str, fallback: &str) -> String {
    botuifragments::ui_fragments::error_box_message_keyed(
        "sl-error",
        "common-error-prefix",
        "Error:",
        key,
        fallback,
    )
}

/// Deck id carried by a toolbar/modals payload. The shell buttons post
/// `presentation_id`; the GET bridge supplies `id`. Accept both. Missing ids
/// return an empty string so callers fail explicitly instead of targeting the
/// retired shared `current` sentinel.
pub(crate) fn deck_id(payload: &serde_json::Value) -> String {
    match ["presentation_id", "id"]
        .iter()
        .filter_map(|key| payload.get(*key).and_then(|value| value.as_str()))
        .map(str::trim)
        .find(|value| !value.is_empty())
    {
        Some(id) => id.to_string(),
        None => String::new(),
    }
}

/// 0-based index of the slide the action was started from. The shell sends
/// `slide_index`/`current_slide`; both may still be the literal `current` when
/// the htmx configRequest rewrite has not run (no JavaScript), and then the
/// caller has to fall back to a safe default instead of guessing slide 1.
pub(crate) fn slide_index(payload: &serde_json::Value) -> Option<usize> {
    ["slide_index", "current_slide", "slide"]
        .iter()
        .filter_map(|key| payload.get(*key))
        .find_map(|value| match value {
            serde_json::Value::Number(number) => number.as_u64().map(|index| index as usize),
            serde_json::Value::String(text) => text.trim().parse::<usize>().ok(),
            _ => None,
        })
}

pub fn empty_fragment(text: &str) -> String {
    botuifragments::ui_fragments::empty_state("sl-empty", text)
}

/// Decks the sidebar shows: the Drive listing for the verified owner.
/// The sidebar routes are GETs (hx-get), so they load the metadata here
/// instead of expecting a JSON request body — registering the Json-taking
/// render functions directly made every load fail with "Expected request
/// with Content-Type: application/json" (#1715/#1707).
async fn sidebar_presentations<D: DriveOps + Send + Sync + 'static>(
    state: &Arc<crate::SlidesState<D>>,
    user: &SlidesUser,
) -> Vec<PresentationMetadata> {
    crate::handlers::presentations::list_visible_presentations(state, user).await
}

#[derive(Deserialize)]
struct SidebarQuery {
    q: Option<String>,
}

async fn get_presentation_list<D: DriveOps + Send + Sync + 'static>(
    State(state): State<Arc<crate::SlidesState<D>>>,
    user: SlidesUser,
) -> Result<Html<String>, SlidesUnauthorized> {
    Ok(
        handle_presentation_list_sidebar(Json(
            sidebar_presentations(&state, &user).await,
        ))
        .await,
    )
}

async fn get_search_sidebar<D: DriveOps + Send + Sync + 'static>(
    State(state): State<Arc<crate::SlidesState<D>>>,
    user: SlidesUser,
    Query(params): Query<SidebarQuery>,
) -> Result<Html<String>, SlidesUnauthorized> {
    let needle = match params.q {
        Some(q) => q.to_lowercase(),
        None => String::new(),
    };
    let items: Vec<PresentationMetadata> = sidebar_presentations(&state, &user)
        .await
        .into_iter()
        .filter(|item| needle.is_empty() || item.name.to_lowercase().contains(&needle))
        .collect();
    Ok(handle_search_sidebar(Json(items)).await)
}

async fn get_recent_sidebar<D: DriveOps + Send + Sync + 'static>(
    State(state): State<Arc<crate::SlidesState<D>>>,
    user: SlidesUser,
) -> Result<Html<String>, SlidesUnauthorized> {
    Ok(handle_recent_sidebar(Json(sidebar_presentations(&state, &user).await)).await)
}

pub fn configure<D: crate::storage::DriveOps + Send + Sync + 'static>(
) -> Router<std::sync::Arc<crate::SlidesState<D>>> {
    Router::new()
        .route(
            "/suite/slides/fragments/presentation-list",
            get(get_presentation_list::<D>),
        )
        .route(
            "/suite/slides/fragments/search",
            get(get_search_sidebar::<D>),
        )
        .route(
            "/suite/slides/fragments/recent",
            get(get_recent_sidebar::<D>),
        )
        .route(
            "/suite/slides/fragments/view",
            post(handle_presentation_view_post::<D>),
        )
        .route(
            "/suite/slides/fragments/view-by-id",
            get(handle_presentation_view_by_id::<D>),
        )
        .route(
            "/suite/slides/fragments/thumbnails",
            post(handle_slide_thumbnails),
        )
        .route("/suite/slides/fragments/theme", post(handle_theme_panel))
        .route(
            "/suite/slides/fragments/themes-picker",
            post(handle_theme_picker),
        )
        .route(
            "/suite/slides/fragments/presenter",
            post(handle_presenter_panel),
        )
        .route(
            "/suite/slides/fragments/sorter",
            post(handle_slide_sorter::<D>),
        )
        .route("/suite/slides/forms/share", post(handle_share_form))
        .route("/suite/slides/forms/ai", post(handle_ai_form))
        .route("/suite/slides/forms/new-slide", post(handle_new_slide_form))
        .route(
            "/suite/slides/forms/insert-element",
            post(handle_insert_element_form),
        )
        .route(
            "/suite/slides/forms/insert-apply",
            post(handle_legacy_insert::<D>),
        )
        .route("/suite/slides/forms/add-text", post(handle_add_text_form))
        .route("/suite/slides/forms/add-image", post(handle_add_image_form))
        .route("/suite/slides/forms/add-shape", post(handle_add_shape_form))
        .route("/suite/slides/forms/add-chart", post(handle_add_chart_form))
        .route("/suite/slides/forms/add-table", post(handle_add_table_form))
        .route("/suite/slides/forms/notes", post(handle_notes_form))
        .route(
            "/suite/slides/forms/background",
            post(handle_background_form),
        )
        .route(
            "/suite/slides/forms/transition",
            post(handle_transition_form),
        )
        .route("/suite/slides/forms/animation", post(handle_animation_form))
        .route("/suite/slides/forms/export", post(handle_export_form))
        .route("/suite/slides/forms/master", post(handle_master_form))
        .route("/suite/slides/modals/share", post(handle_share_modal))
        .route("/suite/slides/modals/ai", post(handle_ai_modal))
        .route(
            "/suite/slides/modals/new-slide",
            post(handle_new_slide_modal),
        )
        .route(
            "/suite/slides/modals/insert-element",
            post(handle_insert_element_modal),
        )
        .route("/suite/slides/modals/add-text", post(handle_add_text_modal))
        .route(
            "/suite/slides/modals/add-image",
            post(handle_add_image_modal),
        )
        .route(
            "/suite/slides/modals/add-shape",
            post(handle_add_shape_modal),
        )
        .route(
            "/suite/slides/modals/add-chart",
            post(handle_add_chart_modal),
        )
        .route(
            "/suite/slides/modals/add-table",
            post(handle_add_table_modal),
        )
        .route("/suite/slides/modals/notes", post(handle_notes_modal))
        .route(
            "/suite/slides/modals/background",
            post(handle_background_modal),
        )
        .route(
            "/suite/slides/modals/transition",
            post(handle_transition_modal),
        )
        .route(
            "/suite/slides/modals/animation",
            post(handle_animation_modal),
        )
        .route("/suite/slides/modals/export", post(handle_export_modal))
        .route("/suite/slides/modals/master", post(handle_master_modal))
        .route("/suite/slides/health", get(health))
        // GET bridge for the hx-get shell: forms/modals/fragments are
        // invoked with hx-get + hx-vals (query params) but the handlers
        // take a JSON body — see get_bridge module docs.
        .route("/suite/slides/*path", get(get_bridge::get_bridge::<D>))
}

async fn health() -> &'static str {
    "ok"
}

pub fn render_metadata_card(m: &crate::types::PresentationMetadata) -> String {
    let count_params = html_escape(&serde_json::json!({ "count": m.slide_count }).to_string());
    format!(
        r##"<div class="sl-metadata-card" role="button" tabindex="0" data-slides-deck-id="{id}" hx-post="/suite/slides/fragments/view" hx-trigger="click[!window.gbSlidesOpenDeck]" hx-vals='{{"id":"{id}","action":"load"}}' hx-target="#slides-content" hx-swap="innerHTML" style="padding:12px;border:1px solid #334155;border-radius:6px;background:#1e293b;cursor:pointer;">
<div style="font-weight:600;color:#f8fafc;">{name}</div>
<div style="font-size:12px;color:#94a3b8;margin-top:4px;"><span data-i18n="slides-slide-count" data-i18n-params='{count_params}'>{slides} slide(s)</span> • <span data-i18n="label-updated">Updated</span> {updated}</div>
<button type="button" onclick="event.stopPropagation(); deletePresentation('{id}')" title="Delete presentation" style="margin-top:6px;background:#7f1d1d;color:#fecaca;border:1px solid #991b1b;border-radius:4px;padding:3px 8px;font-size:11px;cursor:pointer;">🗑 Delete</button>
</div>"##,
        id = html_escape(&m.id),
        name = html_escape(&m.name),
        slides = m.slide_count,
        updated = m.updated_at.format("%d/%m/%Y %H:%M"),
        count_params = count_params
    )
}
