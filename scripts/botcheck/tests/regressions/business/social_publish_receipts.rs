//! Offline Rust botcheck regressions for #4312 (Social publishing receipts,
//! targeted retry and the existing private Chat handoff). These read the
//! shipped sources and catalogs only; no Node, Python, Cargo sub-build or
//! browser is spawned.

use std::fs;
use std::path::PathBuf;

const LOCALES: [&str; 10] = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn read(relative: &str) -> String {
    let path = root().join(relative);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

fn contains(source: &str, needle: &str, label: &str) {
    assert!(source.contains(needle), "{label}: missing `{needle}`");
}

fn block<'a>(source: &'a str, start: &str, end: &str) -> &'a str {
    let from = source
        .find(start)
        .unwrap_or_else(|| panic!("missing block start `{start}`"));
    let rest = &source[from..];
    let to = rest
        .find(end)
        .unwrap_or_else(|| panic!("missing block end `{end}`"));
    &rest[..to]
}

#[test]
fn receipts_stay_per_destination_and_retry_targets_only_the_failed_destination() {
    let inline = read("botui/ui/suite/social/social-inline.js");

    contains(&inline, "var receipts = [];", "composer tracks a receipt per destination");
    contains(
        &inline,
        "function destinationLabel(id)",
        "receipts capture the published destination name",
    );
    contains(
        &inline,
        "receipts = receipts.filter(function (entry) { return entry.destination !== destination; });",
        "recording or clearing one destination keeps sibling receipts",
    );
    contains(
        &inline,
        "data-receipt-destination=\"' +",
        "each receipt names its destination id",
    );
    contains(
        &inline,
        "esc(entry.destination) + '\">'",
        "each receipt escapes its destination id",
    );
    contains(
        &inline,
        "t(\"social-receipt-published\", \"Published to {community}\", { community: entry.name })",
        "success receipt names the destination and outcome",
    );
    contains(
        &inline,
        "t(\"social-receipt-failed\", \"Could not publish to {community}\", { community: entry.name })",
        "failure receipt names the destination and outcome",
    );
    contains(
        &inline,
        "data-retry-destination=\"' + esc(entry.destination) + '\"",
        "retry button carries the failed destination",
    );
    contains(
        &inline,
        "function retryDestination(destination)",
        "retry has a destination-scoped handler",
    );
    contains(
        &inline,
        "var failed = receipts.find(function (entry) {",
        "retry only exists for a failed receipt",
    );
    contains(
        &inline,
        "publishDestination(destination);",
        "retry publishes the failed destination",
    );
    contains(
        &inline,
        "var saved = readDraft(destination);",
        "retry of another destination reads that destination's own draft",
    );
    contains(
        &inline,
        "if (!destinationAllowed(destination)) {",
        "retry cannot bypass removed posting permission",
    );
    contains(
        &inline,
        "if (destination) body.set(\"community_id\", destination);",
        "the retry request targets only the failed community",
    );
    contains(
        &inline,
        "publish.addEventListener(\"click\", function () {\n      publishDestination(current);",
        "the Publish button uses the same destination-scoped path",
    );

    let change = block(
        &inline,
        "communitySelect.addEventListener(\"change\"",
        "audienceSelect.addEventListener(\"change\"",
    );
    assert!(
        !change.contains("Receipt") && !change.contains("hideReceipt"),
        "switching destinations must keep sibling publish receipts visible"
    );
}

#[test]
fn delayed_response_preserves_newer_edits_and_cannot_replay_a_successful_post() {
    let inline = read("botui/ui/suite/social/social-inline.js");

    contains(&inline, "if (busy) return;", "one publish is in flight at a time");
    contains(
        &inline,
        "async function publishDestination(destination)",
        "publishing is bound to a destination",
    );
    contains(
        &inline,
        "if (readDraft(destination).revision !== sent.revision) {\n          recordReceipt(destination, destinationName, true);\n          return;\n        }",
        "a response for an older revision records the range outcome without touching newer text",
    );
    contains(
        &inline,
        "storeSet(draftKey(destination), \"\");",
        "only a matching successful revision clears that destination draft",
    );
    contains(
        &inline,
        "if (!ownsDraft()) {\n          recordReceipt(destination, destinationName, true);\n          return;\n        }",
        "a late success after navigation cannot clear the current editor",
    );
    contains(
        &inline,
        "draft && draft.revision === sent.revision && content.value === sent.text && audience === sent.audience",
        "ownership compares revision, content, audience and destination",
    );
    contains(
        &inline,
        "recordReceipt(destination, destinationName, false);",
        "failure is recorded against the destination that failed",
    );
    contains(
        &inline,
        "if (ownsDraft() && viewRevision === revision && current === destination) {\n          status.textContent = t(\"social-publish-failed\", \"Could not publish. Your text is still here.\");\n        }",
        "a late failure cannot overwrite newer edits or another destination",
    );
    contains(
        &inline,
        "status.textContent = t(\"social-published\", \"Published.\");",
        "a successful current publish reports once",
    );
    contains(
        &inline,
        "window.setTimeout(function () {\n            if (stillOnFeed()) window.scrollTo(0, scrollTop);\n          }, 0);",
        "successful publish keeps the reader scroll position",
    );
}

#[test]
fn chat_handoff_carries_one_social_reference_without_sending() {
    let inline = read("botui/ui/suite/social/social-inline.js");
    let entity_chat = read("botui/ui/suite/js/entity-chat.js");

    let assist = block(&inline, "function openAssist()", "function fillCommunities(");
    contains(
        &assist,
        "var text = selectedText();",
        "the handoff reads only the reviewed selection",
    );
    contains(
        &assist,
        "var entity = { type: \"app\", id: \"social\", name: excerpt(text, 60) || communityName() };",
        "one Social app reference names the selected item",
    );
    contains(
        &assist,
        "t(\"social-refine-context\", \"Post draft for {community} ({audience}): {excerpt}\", {",
        "context carries the destination, audience and selected excerpt",
    );
    contains(
        &assist,
        "recheck: recheckPosting",
        "resolving the reference rechecks posting permission",
    );
    contains(
        &assist,
        "GBEntityChat.attach",
        "the handoff reuses the shared entity-chat panel",
    );
    contains(
        &assist,
        "social-refine-private",
        "the panel explains the revision remains private",
    );
    for forbidden in ["fetch(", "sendMessage", "submit(", "requestSubmit"] {
        assert!(
            !assist.contains(forbidden),
            "opening the Chat handoff must not send or write (`{forbidden}`)"
        );
    }
    contains(
        &entity_chat,
        "Added to Chat as a draft. Nothing is sent from here.",
        "the shared handoff confirms an unsent draft",
    );
    contains(
        &entity_chat,
        "window.ChatState.selectedMentions = mentions.concat({",
        "the shared handoff registers the selected reference",
    );
}

#[test]
fn all_ten_locale_catalogs_carry_the_receipt_strings() {
    for locale in LOCALES {
        let catalog = read(&format!("botlib/locales/{locale}/suite-social.ftl"));
        for key in [
            "social-receipt-published =",
            "social-receipt-failed =",
            "social-retry-destination =",
        ] {
            contains(&catalog, key, &format!("{locale} receipt key"));
        }
        contains(
            &catalog,
            "social-receipt-published = ",
            &format!("{locale} published receipt"),
        );
    }
}


#[test]
fn shared_publishing_surfaces_carry_capabilities_receipts_and_retry() {
    let client = read("botui/ui/suite/js/publishing-client.js");
    let render = read("botui/ui/suite/js/publishing-render.js");
    let campaign = read("botui/ui/suite/campaigns/campaigns-publishing.js");
    let social = read("botui/ui/suite/social/social-publishing.js");
    let video = read("botui/ui/suite/video/modules/30_publishing.js");
    let video_html = read("botui/ui/suite/video/video.html");
    let video_module = read("botui/ui/suite/video/modules/10_image_to_video.js");

    contains(&client, "resolveBotIdFromPage", "client resolves scoped bot id");
    contains(&client, "if (!state.botId || state.botError)", "client blocks unscoped bot routes");
    contains(&client, "outbox/process", "client drains queued receipts");
    contains(&client, "outbox/\" + encodeURIComponent(receiptId) + \"/retry", "client retries failed receipt only");
    contains(&render, "data-publishing-destination", "shared destination selector");
    contains(&render, "data-publishing-retry", "shared retry control");
    contains(&render, "gb-publishing-status", "shared receipt status");
    contains(&render, "col-idempotency", "shared idempotency column");
    contains(&campaign, "GBPublishing.create", "campaigns uses shared client");
    contains(&social, "GBPublishing.create", "social composer uses shared client");
    contains(&social, "sourceKind: \"social_post\"", "social source kind");
    contains(&video, "GBPublishing.create", "video review uses shared client");
    contains(&video, "sourceKind: \"video_asset\"", "video source kind");
    contains(&video_html, "publishing-client.js", "video page loads shared client");
    contains(&video_html, "videoPublishingPanel", "video page carries review panel");
    contains(&video_module, "gb:video-publish-ready", "video review emits publish event");
}

#[test]
fn provider_aware_worker_processes_bluesky_discord_and_deterministic_receipts() {
    let worker = read("botserver/crates/botintegrations/src/publishing_worker.rs");
    let production = worker.split("#[cfg(test)]").next().unwrap_or(&worker);
    for needle in [
        "process_publishing_outbox",
        "\"discord\"",
        "\"bluesky\"",
        "\"deterministic\"",
        "BlueskyCredentials::from_envelope",
        "BlueskyPublishAdapter::new",
        "RestAtpTransport",
        "DiscordCredentials::from_stored",
        "DiscordPublishAdapter::with_provider",
        "DeterministicPublishAdapter::new",
        "append_receipt",
        "provider_errors",
    ] {
        contains(production, needle, "provider-aware worker");
    }
    assert!(
        !production.contains("unwrap(")
            && !production.contains("expect(")
            && !production.contains("panic!("),
        "worker production code must not use unwrap/expect/panic"
    );
    let routes = read("botserver/crates/botintegrations/src/routes.rs");
    contains(&routes, "/api/bots/:bot_id/publishing/outbox/process", "process route");
    contains(&routes, "process_publishing_outbox", "provider-aware handler mounted");
}

#[test]
fn every_locale_carries_shared_surface_publishing_strings() {
    for locale in LOCALES {
        let campaign = read(&format!("botlib/locales/{locale}/campaigns-publishing.ftl"));
        let social = read(&format!("botlib/locales/{locale}/suite-social.ftl"));
        let video = read(&format!("botlib/locales/{locale}/video.ftl"));
        for key in [
            "campaigns-publishing-destinations-title =",
            "campaigns-publishing-col-idempotency =",
            "campaigns-publishing-status-sent =",
            "campaigns-publishing-caption-too-long =",
            "campaigns-publishing-process-failed =",
        ] {
            contains(&campaign, key, &format!("{locale} campaign catalog"));
        }
        for key in [
            "social-publishing-destinations-title =",
            "social-publishing-col-idempotency =",
            "social-publishing-status-sent =",
            "social-publishing-caption-too-long =",
            "social-publishing-process-failed =",
        ] {
            contains(&social, key, &format!("{locale} social catalog"));
        }
        for key in [
            "video-publishing-destinations-title =",
            "video-publishing-col-idempotency =",
            "video-publishing-status-sent =",
            "video-publishing-review-clip =",
            "video-publishing-limits-video-duration =",
        ] {
            contains(&video, key, &format!("{locale} video catalog"));
        }
    }
}
