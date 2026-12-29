use super::*;

/// Shell forms send hidden/number inputs as strings ("0"), while the API
/// declares usize/f64. Accept both shapes instead of rejecting the request.
fn deserialize_usize<'de, D>(deserializer: D) -> Result<usize, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = <Option<serde_json::Value> as serde::Deserialize>::deserialize(deserializer)?;
    Ok(match value {
        Some(serde_json::Value::Number(number)) => number.as_u64().unwrap_or(0) as usize,
        Some(serde_json::Value::String(text)) => text.trim().parse().unwrap_or(0),
        _ => 0,
    })
}

fn deserialize_opt_usize<'de, D>(deserializer: D) -> Result<Option<usize>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = <Option<serde_json::Value> as serde::Deserialize>::deserialize(deserializer)?;
    Ok(match value {
        Some(serde_json::Value::Number(number)) => number.as_u64().map(|value| value as usize),
        Some(serde_json::Value::String(text)) => text.trim().parse().ok(),
        _ => None,
    })
}

fn deserialize_opt_f64<'de, D>(deserializer: D) -> Result<Option<f64>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = <Option<serde_json::Value> as serde::Deserialize>::deserialize(deserializer)?;
    Ok(match value {
        Some(serde_json::Value::Number(number)) => number.as_f64(),
        Some(serde_json::Value::String(text)) => text.trim().parse().ok(),
        _ => None,
    })
}

/// #3712 - the deck revision is an epoch millisecond, so it stays `u64` even
/// on a 32-bit build; a form may still post it as a string.
fn deserialize_opt_u64<'de, D>(deserializer: D) -> Result<Option<u64>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = <Option<serde_json::Value> as serde::Deserialize>::deserialize(deserializer)?;
    Ok(match value {
        Some(serde_json::Value::Number(number)) => number.as_u64(),
        Some(serde_json::Value::String(text)) => text.trim().parse().ok(),
        _ => None,
    })
}

/// One slide of a `slides.create` request: a heading and an optional body.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DeckSlideInput {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub body: Option<String>,
}

/// `POST /api/slides/new` body: a deck title and optional slides (#2143).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CreatePresentationRequest {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub slides: Option<Vec<DeckSlideInput>>,
    /// #4853 — optional explicit measurement consent/enablement for the deck.
    #[serde(default)]
    pub measurement: Option<serde_json::Value>,
    #[serde(default)]
    pub analytics: Option<serde_json::Value>,
    #[serde(default)]
    pub measurement_enabled: Option<bool>,
    #[serde(default)]
    pub workspace_enabled: Option<bool>,
    #[serde(default)]
    pub retention_days: Option<i64>,
    /// Forward-compatible measurement/consent/privacy keys from newer clients.
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavePresentationRequest {
    /// True on the first save of the blank canvas. False means the caller
    /// opened an existing deck, which must never be recreated on a miss.
    /// Older clients omit it and retain their create-or-update behavior.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new_blank: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Optional so partial payloads work: the title field posts
    /// `{id, action}` only and must not wipe the stored deck.
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub slides: Option<Vec<Slide>>,
    #[serde(default)]
    pub theme: Option<PresentationTheme>,
    /// #4201 — optional model revision the client edited. When present and the
    /// stored deck advanced underneath it, the save is refused with
    /// `409 stale_revision` instead of overwriting the other editor's work.
    #[serde(default, deserialize_with = "deserialize_opt_u64")]
    pub revision: Option<u64>,
    /// #4850 — atomic diagram updates for existing slides, using the same save
    /// route and model as full slide saves.
    #[serde(default, alias = "diagrams")]
    pub diagram_updates: Option<Vec<SlideDiagramsUpdate>>,
    /// #4851 — named sections on the shared model. When present the whole list
    /// is validated against the final slide order before anything is written.
    #[serde(default, alias = "section_list")]
    pub sections: Option<Vec<PresentationSection>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoadQuery {
    #[serde(default)]
    pub id: Option<String>,
    /// Additive R05 read options: request slide scene geometry on the read.
    #[serde(default, alias = "sceneGeometry")]
    pub scene_geometry: Option<String>,
    #[serde(default, alias = "includeSceneGeometry")]
    pub include_scene_geometry: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchQuery {
    pub q: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AddSlideRequest {
    pub presentation_id: String,
    pub layout: String,
    #[serde(default, deserialize_with = "deserialize_opt_usize")]
    pub position: Option<usize>,
    /// Optional heading/body for a generated slide. They are written into the
    /// layout's title and content elements, so a caller does not have to post
    /// a second element request per text run (#3712).
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub body: Option<String>,
    /// Stable identifier supplied by a generated insert when a reply may be lost.
    #[serde(default)]
    pub operation_id: Option<String>,
    /// #3712 - one id per AI generation, so every queued insert of the same
    /// batch is correlated and the deck switch is visible in the request.
    #[serde(default)]
    pub batch_id: Option<String>,
    /// #3712 - the deck revision the operation was frozen against (the
    /// `updated_at` epoch millisecond returned in `AddSlideResponse`). A
    /// request from a stale snapshot is refused with `409 stale_revision`
    /// instead of appending to a deck that changed underneath it. Absent means
    /// no precondition, which is what the HTMX forms post.
    #[serde(default, deserialize_with = "deserialize_opt_u64")]
    pub revision: Option<u64>,
}

/// Reply to `POST /api/slides/slide/add` (#3712). `revision` is the deck's new
/// revision, so the editor can chain the next insert of the same generation
/// against the deck it just wrote. `replayed` marks a request whose operation
/// id had already committed and therefore wrote nothing.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AddSlideResponse {
    pub id: String,
    pub success: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revision: Option<u64>,
    #[serde(default)]
    pub replayed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeleteSlideRequest {
    pub presentation_id: String,
    pub slide_index: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DuplicateSlideRequest {
    pub presentation_id: String,
    pub slide_index: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReorderSlidesRequest {
    pub presentation_id: String,
    pub slide_order: Vec<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AddElementRequest {
    pub presentation_id: String,
    pub slide_index: usize,
    pub element: SlideElement,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateElementRequest {
    pub presentation_id: String,
    pub slide_index: usize,
    pub element: SlideElement,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeleteElementRequest {
    pub presentation_id: String,
    pub slide_index: usize,
    pub element_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApplyThemeRequest {
    pub presentation_id: String,
    #[serde(default)]
    pub theme: Option<PresentationTheme>,
    /// The picker sends the preset name only; the handler resolves it to a
    /// theme rather than rejecting the payload.
    #[serde(default)]
    pub theme_name: Option<String>,
    /// The master form posts action=set_master; applying a master must not
    /// reset the deck theme (unknown fields used to fall through to the
    /// default theme).
    #[serde(default)]
    pub action: Option<String>,
    #[serde(default)]
    pub master_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateSlideNotesRequest {
    pub presentation_id: String,
    #[serde(default, deserialize_with = "deserialize_usize")]
    pub slide_index: usize,
    /// #4202 — stable slide identity carried alongside the index. When the
    /// slide moved since the editor loaded it, resolving by id rejects the
    /// stale index instead of writing notes into another slide.
    #[serde(default)]
    pub slide_id: Option<String>,
    pub notes: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportRequest {
    // The toolbar posts `presentation_id`; JSON API callers use `id`.
    #[serde(alias = "presentation_id")]
    pub id: String,
    pub format: String,
    /// The slide a single-image export (PNG) renders; defaults to the first.
    #[serde(default, deserialize_with = "deserialize_opt_usize")]
    pub slide_index: Option<usize>,
    /// The raster width in pixels; the height follows the 16:9 ratio.
    #[serde(default, deserialize_with = "deserialize_opt_usize")]
    pub width: Option<usize>,
    /// #4700 — optional model revision the client selected. When present and
    /// the stored deck advanced underneath it, the export is refused with
    /// `409 stale_revision` instead of exporting another revision or a
    /// regenerated recovery copy.
    #[serde(default, deserialize_with = "deserialize_opt_u64")]
    pub revision: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SaveResponse {
    pub id: String,
    pub success: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct SlidesAiRequest {
    // The AI modal posts `prompt`; the compact API uses `command`.
    #[serde(alias = "prompt")]
    pub command: String,
    #[serde(default, deserialize_with = "deserialize_opt_usize")]
    pub slide_index: Option<usize>,
    #[serde(default)]
    pub presentation_id: Option<String>,
    // The active slide's rendered text: title, bullets, table cells and chart
    // labels. Speaker notes are deliberately not part of this snapshot until
    // the presenter opts in (#3842).
    #[serde(default)]
    pub slide_title: Option<String>,
    #[serde(default)]
    pub slide_content: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct SlidesAiResponse {
    pub response: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoadFromDriveRequest {
    pub bucket: String,
    pub path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateCursorRequest {
    pub presentation_id: String,
    pub slide_index: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub element_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub x: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub y: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateSelectionRequest {
    pub presentation_id: String,
    pub slide_index: usize,
    pub element_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ListCursorsResponse {
    pub cursors: Vec<CollaborationCursor>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ListSelectionsResponse {
    pub selections: Vec<CollaborationSelection>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SetTransitionRequest {
    pub presentation_id: String,
    #[serde(default, deserialize_with = "deserialize_usize")]
    pub slide_index: usize,
    #[serde(default)]
    pub transition: Option<TransitionConfig>,
    // The toolbar modal posts flat transition fields.
    #[serde(default)]
    pub transition_type: Option<String>,
    #[serde(default, deserialize_with = "deserialize_opt_f64")]
    pub duration: Option<f64>,
    #[serde(default)]
    pub direction: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApplyTransitionToAllRequest {
    pub presentation_id: String,
    pub transition: TransitionConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemoveTransitionRequest {
    pub presentation_id: String,
    pub slide_index: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AddMediaRequest {
    pub presentation_id: String,
    #[serde(default)]
    pub slide_index: usize,
    #[serde(default)]
    pub media: Option<MediaElement>,
    /// The image modal offers an external URL; accept it as a flat field and
    /// build the MediaElement server-side (file upload has no storage yet).
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub src: Option<String>,
    #[serde(default)]
    pub media_type: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateMediaRequest {
    pub presentation_id: String,
    pub slide_index: usize,
    pub media_id: String,
    #[serde(default)]
    pub captions: Option<super::CaptionTrack>,
    #[serde(default)]
    pub expected_updated_at: Option<String>,
    #[serde(default)]
    pub slide_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub autoplay: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub loop_playback: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub muted: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub volume: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start_time: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end_time: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeleteMediaRequest {
    pub presentation_id: String,
    pub slide_index: usize,
    pub media_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ListMediaResponse {
    pub media: Vec<MediaElement>,
    pub updated_at: String,
    pub slide_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StartPresenterRequest {
    pub presentation_id: String,
    // The "Apresentar" button posts only the presentation id; the viewer
    // settings are optional defaults, not a requirement to start.
    #[serde(default)]
    pub settings: PresenterViewSettings,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdatePresenterRequest {
    #[serde(default)]
    pub session_id: String,
    /// The shell panel knows the deck, not the ephemeral session id.
    #[serde(default)]
    pub presentation_id: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_opt_usize"
    )]
    pub current_slide: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_paused: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub settings: Option<PresenterViewSettings>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EndPresenterRequest {
    #[serde(default)]
    pub session_id: String,
    /// Fallback when the caller only knows the deck id.
    #[serde(default)]
    pub presentation_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PresenterSessionResponse {
    pub session: PresenterSession,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PresenterNotesResponse {
    pub slide_index: usize,
    pub notes: Option<String>,
    pub next_slide_notes: Option<String>,
    pub next_slide_thumbnail: Option<String>,
}

#[cfg(test)]
#[path = "requests_tests.rs"]
mod requests_tests;
