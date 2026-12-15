use super::{get_user_presentations_path, DriveOps, PRESENTATION_NOT_FOUND};
use crate::types::Presentation;

pub async fn load_presentation_from_drive<D: DriveOps>(
    drive: &D,
    user_id: &str,
    presentation_id: &Option<String>,
) -> Result<Presentation, String> {
    let presentation_id = presentation_id
        .as_ref()
        .ok_or_else(|| "Presentation ID is required".to_string())?;

    load_presentation_by_id(drive, user_id, presentation_id).await
}

pub async fn load_presentation_by_id<D: DriveOps>(
    drive: &D,
    user_id: &str,
    presentation_id: &str,
) -> Result<Presentation, String> {
    let path = presentation_json_path(user_id, presentation_id)?;
    let bytes = drive
        .get_object("gbo", &path)
        .await
        .map_err(presentation_read_error)?;
    parse_owned_presentation(&bytes, user_id, presentation_id)
}

pub(crate) fn presentation_json_path(user_id: &str, presentation_id: &str) -> Result<String, String> {
    // Empty ids turn into a degenerate S3 GET (`presentations/.json`) whose raw
    // storage error would leak to the client — validate first.
    if presentation_id.trim().is_empty() {
        return Err("Presentation ID is required".to_string());
    }
    Ok(format!(
        "{}/{}.json",
        get_user_presentations_path(user_id),
        presentation_id,
    ))
}

pub(crate) fn presentation_read_error(error: String) -> String {
    if error.contains("404") {
        PRESENTATION_NOT_FOUND.to_string()
    } else {
        log::error!("presentation load failed: {error}");
        "Failed to load presentation".to_string()
    }
}

pub(crate) fn parse_owned_presentation(
    bytes: &[u8],
    user_id: &str,
    presentation_id: &str,
) -> Result<Presentation, String> {
    let presentation: Presentation =
        serde_json::from_slice(bytes).map_err(|e| format!("Failed to parse presentation: {e}"))?;

    // The path already scopes the read to `user_id`; the stored owner is a
    // second, independent check so a deck copied (or forged) into the wrong
    // prefix is still never served (#2137).
    if presentation.owner_id != user_id {
        log::warn!(
            "slides: deck {presentation_id} is owned by '{}', refusing read for '{user_id}'",
            presentation.owner_id
        );
        return Err(PRESENTATION_NOT_FOUND.to_string());
    }

    Ok(presentation)
}
