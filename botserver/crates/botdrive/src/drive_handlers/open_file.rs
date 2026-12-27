//! `POST /api/files/open` — which app opens a Drive object, and at which URL.
//!
//! Split out of `delete_bot` because it is a read path, not a bot mutation.
//! The target is resolved with the shared owner-aware resolver, so opening a
//! file shared through `drive_shares` works for the recipient and a request
//! without a grant is refused before an app window ever opens (#3207).

use super::*;

pub async fn open_file(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Json(req): Json<OpenFileBody>,
) -> Result<Json<OpenFileResponse>, (StatusCode, Json<serde_json::Value>)> {
    // #3207 — the editor the caller lands in reads the file back through
    // `/api/files/read`, which now honours `drive_shares`. Resolve the same
    // owner-aware target here so a stranger is refused up front and a
    // recipient is handed the owner's canonical bucket and key.
    let target = resolve_read_source(
        &state,
        &user,
        req.bucket.as_deref(),
        &req.path,
        req.scope.as_ref(),
        req.user_id.as_deref(),
    )?;
    let path = &target.key;
    let ext = path.rsplit('.').next().unwrap_or("");
    let bucket = target.bucket.as_str();
    let (app, url) = match ext {
        "bas" => (
            "designer".to_string(),
            format!("/suite/designer.html?file={path}&bucket={bucket}"),
        ),
        "txt" | "md" | "json" | "xml" | "html" | "css" | "js" => (
            "editor".to_string(),
            format!("/suite/editor.html?file={path}&bucket={bucket}"),
        ),
        // #2254 — a PDF opens in Docs as an editable document: the importer
        // reads its text back into paragraphs. The Drive preview modal (context
        // menu → Preview) still renders the original pages.
        "pdf" => (
            "docs".to_string(),
            format!("/suite/docs/docs.html?file={path}&bucket={bucket}"),
        ),
        ext if matches!(ext, "csv" | "xls" | "xlsx" | "ods") || ext.eq_ignore_ascii_case("xlsb") => (
            "sheets".to_string(),
            format!("/suite/sheet/sheet.html?bucket={bucket}&path={path}"),
        ),
        "docx" | "doc" | "odt" | "rtf" => (
            "docs".to_string(),
            format!("/suite/docs/docs.html?file={path}&bucket={bucket}"),
        ),
        // Presentations open in the Slides app (the app imports the file
        // from Drive through the existing /api/slides/import handler).
        "pptx" | "ppt" => (
            "slides".to_string(),
            format!("/suite/slides/slides.html?bucket={bucket}&path={path}"),
        ),
        "draw" => (
            "canvas".to_string(),
            format!("/suite/canvas/canvas.html?bucket={bucket}&path={path}"),
        ),
        // An SVG opened from Drive lands in the Canvas app, which imports it
        // as editable elements (or keeps it as background when it uses
        // constructs the canvas cannot model — #1708).
        "svg" => (
            "canvas".to_string(),
            format!("/suite/canvas/canvas.html?bucket={bucket}&path={path}"),
        ),
        // #4267 — a native Microsoft Project plan opens Project's shared
        // preview-before-commit flow through the same MPP14 capability check.
        "mpp" => (
            "project".to_string(),
            format!(
                "/suite/project/project.html?drive_bucket={bucket}&drive_path={path}"
            ),
        ),
        // #1306 — images open the Photo Editor APP WINDOW (never a raw tab).
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "avif" => (
            "photo-editor".to_string(),
            format!("/suite/photos/photos-editor.html?bucket={bucket}&path={path}"),
        ),
        _ => (
            "preview".to_string(),
            format!("/suite/docs/docs.html?file={path}&bucket={bucket}"),
        ),
    };
    Ok(Json(OpenFileResponse { app, url }))
}
