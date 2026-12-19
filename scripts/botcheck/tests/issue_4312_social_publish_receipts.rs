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
