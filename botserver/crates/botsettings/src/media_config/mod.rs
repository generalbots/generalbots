//! Settings → Media (#3238): the BotModels switch and the two generator cards.
//!
//! The surface that replaced the `config.csv` keys the media pipeline used to
//! depend on: `botmodels-enabled`, the five `image-generator-*` values and the
//! six `video-generator-*` values. Two of the listed keys are not settings at
//! all and are therefore absent here — the BotModels endpoint comes from the
//! installed stack (`botcore::config::botmodels_base_url`) and the generator
//! batch size is always one item per request.
//!
//! ```text
//! GET /api/ui/settings/media?bot_id=<uuid>   → resolved values + defaults
//! PUT /api/ui/settings/media?bot_id=<uuid>   → store the sent fields
//! ```
//!
//! Reads are tolerant (a stored value that is not a number falls back to the
//! documented default, matching the generation-time reader) and writes are
//! strict: a size, step count, fps or frame count outside the range the
//! pythonbox accepts is refused with the field name, so the card can point at
//! the input instead of silently storing a value the generator would ignore.

use axum::{
    extract::{Extension, Query, State},
    http::{HeaderMap, StatusCode},
    response::Json,
    routing::get,
    Router,
};
use botcore::shared::state::AppState;
use botsecurity::auth::AuthenticatedUser;
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;
use uuid::Uuid;

mod scope;
mod types;

use types::ENABLED_KEY;
pub use types::{ImageSettings, VideoSettings};

type ApiResult = Result<Json<Value>, (StatusCode, Json<Value>)>;

fn api_error(status: StatusCode, code: &str) -> (StatusCode, Json<Value>) {
    (status, Json(json!({ "error": code })))
}

/// Same gate as the other Settings panels: admin, super-admin, or the single
/// desktop-local owner.
fn require_admin(user: &AuthenticatedUser) -> Result<(), (StatusCode, Json<Value>)> {
    let local_owner = user.metadata.contains_key("desktop_local");
    if user.is_admin() || user.is_super_admin() || local_owner {
        return Ok(());
    }
    Err(api_error(StatusCode::FORBIDDEN, "admin_required"))
}

/// The optional `?bot_id=` of a panel request.
#[derive(Debug, Deserialize)]
struct BotQuery {
    bot_id: Option<Uuid>,
}

fn snapshot(stored: &std::collections::HashMap<String, String>) -> Value {
    let image = ImageSettings::from_lookup(|key| stored.get(key).cloned());
    let video = VideoSettings::from_lookup(|key| stored.get(key).cloned());
    // A missing switch means on: the installer provisions the service and every
    // BotModels caller defaults to enabled (#1911).
    let enabled = stored
        .get(ENABLED_KEY)
        .map(|value| value.trim().eq_ignore_ascii_case("true"))
        .unwrap_or(true);
    json!({
        "service": {
            "enabled": enabled,
            "endpoint": botcore::config::botmodels_base_url(),
        },
        "image": image,
        "video": video,
    })
}

async fn get_media(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    Query(query): Query<BotQuery>,
) -> ApiResult {
    require_admin(&user)?;
    let target = scope::resolve(&state, &headers, query.bot_id)?;
    Ok(Json(snapshot(&scope::stored(&state, &target))))
}

/// A partial update: a group that is absent keeps its stored values.
#[derive(Debug, Deserialize)]
struct MediaUpdate {
    #[serde(default)]
    enabled: Option<bool>,
    #[serde(default)]
    image: Option<ImageSettings>,
    #[serde(default)]
    video: Option<VideoSettings>,
}

async fn put_media(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    Query(query): Query<BotQuery>,
    Json(update): Json<MediaUpdate>,
) -> ApiResult {
    require_admin(&user)?;
    let target = scope::resolve(&state, &headers, query.bot_id)?;

    // Validate both cards before the first write: a form that saves five
    // fields and refuses the sixth leaves the operator with a half-applied
    // configuration.
    if let Some(image) = &update.image {
        if let Err(refused) = image.validate() {
            return Err((
                StatusCode::UNPROCESSABLE_ENTITY,
                Json(json!({ "error": refused.code, "field": refused.field })),
            ));
        }
    }
    if let Some(video) = &update.video {
        if let Err(refused) = video.validate() {
            return Err((
                StatusCode::UNPROCESSABLE_ENTITY,
                Json(json!({ "error": refused.code, "field": refused.field })),
            ));
        }
    }

    if let Some(enabled) = update.enabled {
        scope::write_rows(&state, &target, &[(ENABLED_KEY, enabled.to_string())])?;
    }
    if let Some(image) = update.image {
        scope::write_rows(&state, &target, &image.to_pairs())?;
    }
    if let Some(video) = update.video {
        scope::write_rows(&state, &target, &video.to_pairs())?;
    }

    Ok(Json(snapshot(&scope::stored(&state, &target))))
}

pub fn configure_routes() -> Router<Arc<AppState>> {
    Router::new().route("/api/ui/settings/media", get(get_media).put(put_media))
}
