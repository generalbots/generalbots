use axum::extract::{Extension, Path, Query, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use std::io::Write;
use std::sync::Arc;

use botsecurity_auth::auth_api::types::AuthenticatedUser;
use uuid::Uuid;

use crate::engine::{require_project, scope_for, VideoEngine};
use crate::requests::*;
use crate::responses::*;
use crate::routes::AppState;
use crate::safe_error::SafeErrorResponse;
use botsecurity_core::upload_policy::{self, UploadClass};

/// Longest caller-supplied name fragment kept in a stored key.
const MAX_STORED_NAME_CHARS: usize = 96;

/// Directory that receives preview frames. Fixed by the code: the folder is a
/// build artifact under the working directory, so a release process cannot be
/// redirected by an inherited `VIDEO_PREVIEW_DIR` (#3244).
const PREVIEW_DIR: &str = "./previews/video";

/// Unchanged `500` body of this handler (see `SafeErrorResponse`).
fn internal_error() -> (StatusCode, axum::Json<serde_json::Value>) {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        axum::Json(serde_json::json!({ "error": SafeErrorResponse::internal_error() })),
    )
}

fn bad_request(message: &str) -> (StatusCode, axum::Json<serde_json::Value>) {
    (
        StatusCode::BAD_REQUEST,
        axum::Json(serde_json::json!({ "error": message })),
    )
}

pub async fn upload_media(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(project_id): Path<Uuid>,
    headers: axum::http::HeaderMap,
    mut multipart: axum::extract::Multipart,
) -> impl IntoResponse {
    // #2132 — refuse an oversized body before it is buffered.
    if let Err(error) = upload_policy::check_declared_length(UploadClass::VideoMedia, &headers) {
        return upload_policy::rejection_json(&error, &headers);
    }

    // GHSA-rp5g-2pq5-ghh7 — the parent project is authorized before a single
    // byte is written, so an upload can never land in a foreign project.
    let scope = match scope_for(&user) {
        Ok(scope) => scope,
        Err(rejection) => return rejection,
    };
    let engine = VideoEngine::new(state.conn.clone());
    if let Err(rejection) = require_project(&engine, &scope, project_id).await {
        return rejection;
    }

    let upload_dir =
        std::env::var("VIDEO_UPLOAD_DIR").unwrap_or_else(|_| "./uploads/video".to_string());

    if let Err(e) = std::fs::create_dir_all(&upload_dir) {
        log::error!("Failed to create upload directory: {e}");
        return internal_error();
    }

    // Only the first field is served: the handler answers with that upload and
    // returns, so this was never a loop despite reading like one.
    if let Ok(Some(field)) = multipart.next_field().await {
        let file_name = field
            .file_name()
            .map(|s| s.to_string())
            .unwrap_or_else(|| format!("{}.mp4", Uuid::new_v4()));

        // A name with a separator is refused instead of repaired: the stored
        // key is derived by the server, never by the caller.
        if !is_plain_file_name(&file_name) {
            return bad_request("Invalid file name");
        }

        // No declared type is not a claim: the extension decides (an omitted
        // Content-Type must not be forced to `video/mp4`, or a poster image
        // would be refused as a mismatch).
        let content_type = field
            .content_type()
            .map(|s| s.to_string())
            .unwrap_or_else(String::new);

        let data = match field.bytes().await {
            Ok(d) => d,
            Err(e) => {
                log::error!("Failed to read upload data: {e}");
                return bad_request("Failed to read upload");
            }
        };

        // #2132 — size, filename, extension allowlist and magic bytes.
        let upload = match upload_policy::validate_upload(
            UploadClass::VideoMedia,
            &file_name,
            &content_type,
            &data,
        ) {
            Ok(upload) => upload,
            Err(error) => {
                log::warn!("video upload refused: {}", error.log_detail());
                return upload_policy::rejection_json(&error, &headers);
            }
        };

        let file_size = data.len() as u64;
        let safe_name = storage_key(project_id, Uuid::new_v4(), &upload.filename);
        let file_path = format!("{}/{}", upload_dir, safe_name);
        // Containment barrier: canonicalize the destination and prove it stays
        // inside the upload directory before writing.
        let canon_dir = match std::path::Path::new(&upload_dir).canonicalize() {
            Ok(d) => d,
            Err(e) => {
                log::error!("Upload dir unavailable: {e}");
                return internal_error();
            }
        };
        let canon_file = std::path::Path::new(&file_path)
            .canonicalize()
            .unwrap_or_else(|_| {
                // New file: parent must be the canonical upload dir.
                canon_dir.join(&safe_name)
            });
        if !canon_file.starts_with(&canon_dir) {
            return bad_request("Invalid file path");
        }
        let file_path = canon_file.display().to_string();

        // `create_new` is the airtight half of the guarantee: even a key
        // collision can never replace an existing file, so one project's media
        // is never overwritten by another upload.
        let mut file = match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&file_path)
        {
            Ok(file) => file,
            Err(e) => {
                log::error!("Failed to create uploaded file: {e}");
                return internal_error();
            }
        };
        if let Err(e) = file.write_all(&data) {
            log::error!("Failed to write uploaded file: {e}");
            drop(file);
            if let Err(remove_error) = std::fs::remove_file(&file_path) {
                log::warn!("Failed to discard partial upload {file_path}: {remove_error}");
            }
            return internal_error();
        }

        let file_url = format!("/video/uploads/{}", safe_name);

        return (
            StatusCode::OK,
            axum::Json(serde_json::json!(UploadResponse {
                file_url,
                file_name: safe_name,
                file_size,
                mime_type: upload.mime,
            })),
        );
    }

    bad_request("No file provided")
}

/// Whether `name` is a single, plain file name.
///
/// Rejects empty names, the `.`/`..` segments and every path separator, so the
/// caller can never steer the stored path.
pub(crate) fn is_plain_file_name(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && !name.contains('/')
        && !name.contains('\\')
        && !name.contains('\0')
}

/// Server-derived storage key of an upload (GHSA-rp5g-2pq5-ghh7).
///
/// The key is built from the project id, a fresh nonce and the sanitized name,
/// so two projects can never resolve to the same file and a re-upload cannot
/// overwrite another project's media. The name is only a readable suffix: the
/// path is decided here, not by the caller.
pub(crate) fn storage_key(project_id: Uuid, nonce: Uuid, original_name: &str) -> String {
    let sanitized = sanitize_filename(original_name);
    let kept: String = sanitized.chars().take(MAX_STORED_NAME_CHARS).collect();
    format!("{project_id}_{nonce}_{kept}")
}

pub(crate) fn sanitize_filename(name: &str) -> String {
    // Path-injection guard: map every non-safe char to '_', then collapse any
    // separator/dot sequences so the stored name can never contain path
    // components (`..`, `/`, `\`) or sneak out of the upload dir.
    let flattened: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '.' || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let collapsed = flattened.replace("..", "_").replace(['/', '\\'], "_");
    if collapsed.is_empty() {
        "upload.bin".to_string()
    } else {
        collapsed
    }
}

pub async fn get_preview_frame(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(project_id): Path<Uuid>,
    Query(params): Query<PreviewFrameRequest>,
) -> impl IntoResponse {
    // The preview is a child object of the project: ownership is checked
    // before any frame is rendered (GHSA-rp5g-2pq5-ghh7).
    let scope = match scope_for(&user) {
        Ok(scope) => scope,
        Err(rejection) => return rejection,
    };
    let engine = VideoEngine::new(state.conn.clone());
    if let Err(rejection) = require_project(&engine, &scope, project_id).await {
        return rejection;
    }

    let at_ms = params.at_ms.unwrap_or(0);
    let width = params.width.unwrap_or(640);
    let height = params.height.unwrap_or(360);

    let output_dir = PREVIEW_DIR.to_string();

    if let Err(e) = std::fs::create_dir_all(&output_dir) {
        log::error!("Failed to create preview directory: {e}");
        return internal_error();
    }

    match engine
        .generate_preview_frame(project_id, at_ms, width, height, &output_dir)
        .await
    {
        Ok(url) => (
            StatusCode::OK,
            axum::Json(serde_json::json!({ "preview_url": url, "at_ms": at_ms })),
        ),
        Err(e) => {
            log::error!("Failed to generate preview: {e}");
            internal_error()
        }
    }
}

#[cfg(test)]
#[path = "media_tests.rs"]
mod media_tests;

#[cfg(test)]
mod storage_key_tests {
    use super::*;

    #[test]
    fn separators_and_dot_segments_are_refused() {
        for hostile in ["../evil.mp4", "a/b.mp4", "a\\b.mp4", ".", "..", ""] {
            assert!(!is_plain_file_name(hostile), "{hostile:?} must be refused");
        }
        for plain in ["clip.mp4", "my clip.mp4", "vídeo.mp4"] {
            assert!(is_plain_file_name(plain), "{plain:?} must be accepted");
        }
    }

    #[test]
    fn keys_are_project_scoped_and_never_repeat() {
        let first = Uuid::new_v4();
        let second = Uuid::new_v4();
        let key_a = storage_key(first, Uuid::new_v4(), "clip.mp4");
        let key_b = storage_key(second, Uuid::new_v4(), "clip.mp4");
        assert_ne!(key_a, key_b);
        assert!(key_a.starts_with(&first.to_string()));
        assert!(key_b.starts_with(&second.to_string()));
        assert!(key_a.ends_with("clip.mp4"));
    }

    #[test]
    fn a_reupload_never_reuses_a_key() {
        let project = Uuid::new_v4();
        let nonce = Uuid::new_v4();
        let a = storage_key(project, nonce, "clip.mp4");
        let b = storage_key(project, Uuid::new_v4(), "clip.mp4");
        assert_ne!(a, b, "a second upload must not overwrite the first");
    }

    #[test]
    fn keys_stay_a_single_flat_component() {
        let key = storage_key(Uuid::new_v4(), Uuid::new_v4(), "../../etc/passwd");
        assert!(!key.contains('/'));
        assert!(!key.contains('\\'));
        assert!(!key.contains(".."));
        assert!(key.len() < 255);
    }
}
