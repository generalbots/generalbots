use super::*;
use super::super::support::{require_match, require_text, suite};
use serde_json::json;

#[test]
fn frequency_preview_policy_counts_and_lifecycle() {
    let frequency = suite("js/campaigns/13_frequency.js");
    let audience = suite("js/campaigns/08_audience.js");
    let actions = suite("js/campaigns/05_actions.js");
    require_text(&frequency, "rolling:\" + limit + \"/\" + days + \"d\"", "policy id names bounds");
    require_text(&frequency, "delivery_types: [\"sent\", \"delivered\"]", "delivery types");
    require_text(&frequency, "Frequency counts could not be calculated", "unavailable text");
    require_text(&audience, "if (current !== self.requestId) return;", "stale response guard");
    require_text(&actions, "payload.metrics.frequency = window.CampStudio.frequency.policy();", "save keeps policy");
    require_match(&actions, r"eligible: frequencyPreview \? frequencyPreview\.eligible_count", "save uses eligible summary");

    let mut model = CampaignPreviewModel::boot();
    model.selected = "list-1".to_string();
    model.refresh();
    model.set_enabled(true);
    let mut body = model.previews[model.previews.len() - 1]["body"].clone();
    assert_eq!(body["frequency"]["limit"], json!(2), "request: the cap is sent");
    assert_eq!(body["frequency"]["window_days"], json!(7), "request: the rolling window is sent");
    assert_eq!(body["frequency"]["channels"], json!(["email"]), "request: channel scopes the counter");
    assert_eq!(
        body["frequency"]["delivery_types"],
        json!(["sent", "delivered"]),
        "request: qualifying delivery types consume a slot"
    );
    assert_eq!(body["frequency"]["policy_id"], json!("rolling:2/7d"), "request: policy id names bounds");
    assert_eq!(body["scheduled_at"], json!(AT), "request: proposed send time anchors the window");
    assert!(model.network.is_empty(), "preview: no network call other than preview");
    assert_eq!(model.previews.len(), 2, "preview: enabling the limit recalculates once");

    assert_eq!(model.count_text, "2", "counts: eligible excludes held and suppressed");
    assert_eq!(model.excluded_text, "1", "counts: suppressed stays separate");
    assert_eq!(model.frequency_state, "ready", "state: preview ready");
    let status = &model.audience_status;
    assert!(
        status.contains("2 eligible, 1 held by the frequency limit, 1 suppressed"),
        "status: audience line names all counts, got {status}"
    );
    let held = model.held_text();
    assert!(held.contains("Ana"), "held list: contact name");
    assert!(held.contains("2 of 2"), "held list: exposure against cap");
    let held_next = match model
        .frequency_preview
        .as_ref()
        .and_then(|item| item.held.first())
    {
        Some(item) => item.next_eligible_at.as_str(),
        None => "",
    };
    assert_eq!(held_next, NEXT, "held list: server instant for next eligibility");
    assert!(model.validate(), "validation: current preview allows scheduling");

    model.change_channel("multi");
    body = model.previews[model.previews.len() - 1]["body"].clone();
    assert_eq!(body["frequency"]["channels"], json!([]), "channel: multi shares every channel");
    model.change_schedule("2026-12-18T14:30");
    body = model.previews[model.previews.len() - 1]["body"].clone();
    assert_eq!(
        body["scheduled_at"],
        json!("2026-12-18T14:30:00.000Z"),
        "date: moving send date re-anchors window"
    );
    model.change_channel("email");
    assert_eq!(model.previews[model.previews.len() - 1]["body"]["frequency"]["channels"], json!(["email"]));

    model.mode = PreviewMode::Roster;
    model.refresh();
    assert_eq!(model.frequency_state, "stale", "stale: response without frequency counts");
    assert!(
        model.frequency_status.contains("Frequency counts could not be calculated"),
        "stale: panel explains missing count"
    );
    assert!(
        model.validation_text.contains("Frequency eligibility is out of date"),
        "stale: scheduling blocked with frequency reason"
    );
    assert!(!model.validate(), "stale: validation refuses to schedule");

    model.mode = PreviewMode::Failed;
    model.refresh();
    assert_eq!(model.preview_state, "unavailable", "error: audience unavailable");
    assert_eq!(model.count_text, "—", "error: no guessed eligible count");
    assert!(
        model
            .frequency_preview
            .is_none(),
        "error: no guessed held count"
    );
    assert!(
        model.frequency_status.contains("could not be calculated"),
        "error: frequency reports failure"
    );
    assert!(!model.validate(), "error: scheduling stays blocked");

    model.mode = PreviewMode::Applied;
    model.selected = "list-1".to_string();
    model.set_enabled(true);
    assert_eq!(model.count_text, "2", "disable: limited count shown first");
    model.set_enabled(false);
    body = model.previews[model.previews.len() - 1]["body"].clone();
    assert!(body.get("frequency").is_none(), "disable: request drops the limit");
    assert_eq!(model.count_text, "4", "disable: roster matched count returns");
    assert!(
        model.frequency_preview.is_none(),
        "disable: held counter cleared"
    );
    assert!(model.fields_disabled, "disable: policy inputs are disabled");

    let mut restored = CampaignPreviewModel::boot();
    restored.open_from_campaign("list-1", Some(3), Some(14));
    body = restored.previews[restored.previews.len() - 1]["body"].clone();
    assert!(restored.frequency_enabled, "restore: saved policy turns limit on");
    assert_eq!(body["frequency"]["limit"], json!(3), "restore: saved cap is sent");
    assert_eq!(body["frequency"]["window_days"], json!(14), "restore: saved window is sent");
    assert_eq!(restored.frequency_limit, 3, "restore: cap input matches saved policy");

    let mut late = CampaignPreviewModel::boot();
    late.selected = "list-1".to_string();
    late.mode = PreviewMode::Applied;
    late.set_enabled(true);
    late.mode = PreviewMode::Deferred;
    late.frequency_limit = 1;
    late.refresh();
    let stale_request = late.request_id;
    late.mode = PreviewMode::Second;
    late.refresh();
    late.resolve_pending(stale_request, PreviewMode::Applied);
    assert_eq!(
        late.frequency_preview.as_ref().map(|item| item.eligible_count),
        Some(1),
        "concurrency: newest plan's eligible count wins"
    );
    assert_eq!(
        late.frequency_preview.as_ref().map(|item| item.held_count),
        Some(2),
        "concurrency: late response cannot restore old held count"
    );

    let mut saved = CampaignPreviewModel::boot();
    saved.selected = "list-1".to_string();
    saved.refresh();
    saved.set_enabled(true);
    let payload = saved.save_payload();
    assert_eq!(payload["metrics"]["frequency"]["limit"], json!(2), "save: cap travels with plan");
    assert_eq!(payload["metrics"]["frequency"]["window_days"], json!(7), "save: window travels with plan");
    assert_eq!(payload["metrics"]["audience"]["eligible"], json!(2), "save: eligible summary stored");
    assert_eq!(payload["metrics"]["audience"]["held"], json!(1), "save: held count kept");
    assert_eq!(payload["metrics"]["audience"]["excluded"], json!(1), "save: consent exclusions separate");
    assert!(saved.network.is_empty(), "save: editing plan sends no message");

    let first = saved.frequency_preview.as_ref().map(|item| item.held_count);
    saved.refresh();
    assert_eq!(
        saved.frequency_preview.as_ref().map(|item| item.held_count),
        first,
        "retry: refreshing keeps one held contact, not two"
    );
    assert_eq!(saved.previews.len(), 3, "retry: preview itself issues no delivery");
    assert!(saved.network.is_empty(), "retry: nothing sent while previewing");
    assert!(model.network.is_empty() && late.network.is_empty());
}
