use super::recycle_model::{RecycleModel, Responder};
use super::support::{check, check_eq, regex};

#[test]
fn recycle_refresh_failure_model() -> Result<(), String> {
    let mut model = RecycleModel::boot();
    check(
        model.list_text.contains("Plan.pdf"),
        "the initial list renders Plan.pdf",
    )?;
    check_eq(
        model.empty_disabled,
        false,
        "Empty Trash is available for the loaded list",
    )?;

    model.set_responder(Responder::HttpError(
        503,
        serde_json::json!({ "error": "unavailable" }),
    ));
    model.load();
    check(
        model.list_text.contains("Could not load trash."),
        "a failed refresh shows Could not load trash.",
    )?;
    check_eq(
        model.empty_disabled,
        true,
        "Empty Trash is disabled after a failed refresh",
    )?;
    check(
        !model.status.hidden && model.status.text.contains("Could not load trash."),
        "the failure status explains what happened",
    )?;
    check_eq(
        model.status.retry_label.as_deref(),
        Some("Retry"),
        "the failure offers a safe Retry path",
    )?;

    model.confirm_calls = 0;
    model.empty();
    check_eq(
        model.confirm_calls,
        0,
        "Empty Trash does not ask to delete the stale item",
    )?;
    let nothing_to_delete = regex(r"(?i)nothing to delete")?;
    check(
        model
            .toasts
            .iter()
            .any(|toast| nothing_to_delete.is_match(&toast.message)),
        "Empty Trash reports that there is nothing to delete",
    )?;

    model.set_responder(Responder::Ok(serde_json::json!({ "not": "an array" })));
    model.load();
    check(
        model.empty_disabled
            && model.empty_is_available()
            && model.confirm_calls == 0,
        "a malformed payload also leaves no actionable stale collection",
    )?;

    model.set_responder(Responder::Ok(
        serde_json::json!([{ "id": "1", "path": "/docs/Plan.pdf" }]),
    ));
    model.retry_click();
    check(
        model.list_text.contains("Plan.pdf"),
        "Retry restores the list from the server",
    )?;
    check_eq(
        model.empty_disabled,
        false,
        "Empty Trash is available again after recovery",
    )
}
