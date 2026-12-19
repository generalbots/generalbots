//! Offline Rust botcheck regression for #4321.
//!
//! Verifies the shipped Event stream (Admin) contract without running Node, a
//! browser or a server: a confirmed replay receipt survives a failed queue
//! list refresh, the list is marked stale and retried without an automatic
//! second replay, lost acknowledgments stay uncertain, and all ten locale
//! catalogs carry the honest copy.

use std::fs;
use std::path::PathBuf;

const LOCALES: [&str; 10] = [
    "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
];

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn read(rel: &str) -> String {
    let path = root().join(rel);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

fn contains(haystack: &str, needle: &str, label: &str) {
    assert!(haystack.contains(needle), "missing {label}: {needle}");
}

fn slice_between<'a>(source: &'a str, start: &str, end: &str, label: &str) -> &'a str {
    let start_at = source
        .find(start)
        .unwrap_or_else(|| panic!("missing {label} start: {start}"));
    let rest = &source[start_at..];
    let end_at = rest
        .find(end)
        .unwrap_or_else(|| panic!("missing {label} end: {end}"));
    &rest[..end_at]
}

#[test]
fn replay_receipt_survives_a_failed_queue_refresh() {
    let api = read("botui/ui/suite/events/00_api.js");
    let admin = read("botui/ui/suite/events/02_admin.js");
    let init = read("botui/ui/suite/events/99_init.js");
    let stream = read("botui/ui/suite/events/04_stream.js");

    contains(
        &api,
        "var sharedOutcomes = {};",
        "confirmed outcomes are shared across controllers",
    );
    contains(
        &api,
        "this.lastKey = sharedLastOutcome ? sharedLastOutcome.key : \"\";",
        "new controllers keep the original replay key",
    );
    contains(
        &api,
        "sharedOutcomes[idempotencyKey] = outcome;",
        "replay outcome is recorded separately from the list read",
    );
    contains(&api, "self.listStale = true;", "failed list read marks stale");
    contains(
        &api,
        "outcome.stale = true;",
        "failed refresh marks the outcome stale without rejecting it",
    );
    contains(
        &api,
        "return self.refresh().then(function () {",
        "refresh remains a separate follow-up step",
    );
    contains(
        &api,
        "outcome.refresh_status = error && typeof error.status === \"number\" ? error.status : 0;",
        "refresh failure keeps its status for the stale notice",
    );
    let replay = slice_between(
        &api,
        "ApiDelivery.prototype.replay = function (idempotencyKey) {",
        "ApiDelivery.prototype.countFor =",
        "ApiDelivery.replay",
    );
    assert!(
        replay.contains("\"delivered\"" ) && replay.contains("\"idempotent\""),
        "replay stores the relative receipts delivered/idempotent"
    );
    assert!(
        !replay.contains("Math.max(1, current + 1)") && !replay.contains("self.counts"),
        "the browser must not invent a delivery total counter"
    );
    assert!(
        replay.contains("return outcome;") && !replay.contains(".then(function () {\n        return {"),
        "a confirmed replay resolves with its receipt even when refresh fails"
    );
    contains(
        &api,
        "self.adopt(letters);",
        "list refresh adopts rows without discarding the receipt",
    );

    contains(
        &init,
        "NS.delivery.adopt(letters || []);",
        "a new controller adopts the list while keeping shared receipts",
    );
    contains(
        &admin,
        "NS.delivery.refresh()",
        "stale retry reads the queue",
    );
    contains(
        &admin,
        "retryKey: \"events-list-retry\"",
        "stale row offers an explicit read retry",
    );
    contains(
        &admin,
        "events-list-stale-denied",
        "stale row distinguishes a denied refresh",
    );
    contains(
        &admin,
        "events-replay-uncertain",
        "lost acknowledgment is reported as uncertain",
    );
    contains(
        &admin,
        "if (status === 0) return \"uncertain\";",
        "network failure is not reported as zero deliveries",
    );
    contains(
        &admin,
        "events-delivery-receipt",
        "the receipt line is a server receipt, not a local count",
    );
    contains(
        &stream,
        "events-replay-uncertain",
        "inspector replay also reports a lost acknowledgment as uncertain",
    );
    for source in [&admin, &stream, &init] {
        assert!(
            !source.contains("Nothing was delivered"),
            "no replay error may claim zero delivery without a receipt"
        );
        assert!(
            !source.contains("Deliveries for this key:"),
            "no panel may present a browser counter as a confirmed total"
        );
    }
}

#[test]
fn stale_refresh_retry_never_replays_automatically() {
    let api = read("botui/ui/suite/events/00_api.js");
    let admin = read("botui/ui/suite/events/02_admin.js");
    let retry = slice_between(
        &admin,
        "function retryRead() {",
        "function render() {",
        "retryRead",
    );
    contains(&retry, "NS.delivery.refresh()", "retry only reads the queue");
    assert!(
        !retry.contains(".replay("),
        "retrying a stale list must not send a second replay request"
    );
    contains(
        &api,
        "if (!this.lastKey && this.cache.length) this.lastKey = this.cache[0].idempotency_key;",
        "refresh keeps the original key once a replay has happened"
    );
    contains(
        &admin,
        "if (letters.length) return letters[0].idempotency_key;",
        "explicit dead-letter rows still select their own key",
    );
    contains(
        &admin,
        "if (NS.delivery && NS.delivery.lastKey) return NS.delivery.lastKey;",
        "an empty stale queue keeps the original key for duplicate acknowledgment",
    );
}

#[test]
fn scoped_replay_and_duplicate_ack_stay_exactly_once() {
    let runtime = read("botserver/crates/botevents/src/office/runtime.rs");
    let routes = read("botserver/src/main_module/routes/feature_merge_platform/commerce.rs");
    let dispatcher = read("botserver/crates/botevents/src/office/dispatcher.rs");

    contains(&runtime, "replay_guard: Mutex<()>", "replays serialize per tenant");
    contains(
        &runtime,
        "if !scope_owns(&tenant.scope, scope) {",
        "replay stays bound to the verified scope",
    );
    contains(
        &runtime,
        "let deduped = tenant.dispatcher.ledger().contains(idempotency_key);",
        "duplicate acknowledgment reads the scoped ledger",
    );
    contains(
        &runtime,
        "let receipt = tenant.dispatcher.replay(idempotency_key)?;",
        "receipt comes from the scoped dispatcher",
    );
    contains(
        &runtime,
        "let _guard = tenant\n            .replay_guard\n            .lock()",
        "ledger check and delivery are serialized",
    );
    contains(
        &routes,
        ".route(\"/api/events/replay\", post(replay_dead_letter))",
        "replay route present",
    );
    contains(
        &routes,
        "runtime().replay_scoped(&scope, &request.idempotency_key)",
        "route uses verified scope",
    );
    contains(&routes, ".layer(require_admin)", "replay stays admin-only");
    contains(&routes, ".layer(require_auth.clone())", "replay stays authenticated");
    contains(
        &routes,
        "\"idempotency_key\": request.idempotency_key,",
        "receipt echoes the original key",
    );
    contains(&routes, "\"deduped\": result.deduped,", "receipt reports duplicate ack");
    contains(
        &dispatcher,
        "if let Some(receipt) = self.ledger.get(idempotency_key) {\n            return Ok(receipt);",
        "duplicate replay returns the stored receipt without redelivery",
    );
    contains(
        &dispatcher,
        "self.dlq.remove(idempotency_key);",
        "first successful replay drains only its queue entry",
    );
}

#[test]
fn all_locales_explain_receipt_stale_and_uncertain_states() {
    for locale in LOCALES {
        let ftl = read(&format!("botlib/locales/{locale}/ui-events.ftl"));
        for key in [
            "events-replay-delivered",
            "events-replay-idempotent",
            "events-delivery-receipt",
            "events-replay-uncertain",
            "events-list-stale",
            "events-list-stale-denied",
            "events-list-retry",
            "events-replay-unavailable",
        ] {
            contains(&ftl, &format!("{key} ="), &format!("{locale} {key}"));
        }
        let delivered = ftl
            .lines()
            .find(|line| line.starts_with("events-replay-delivered ="))
            .unwrap_or_default();
        let idempotent = ftl
            .lines()
            .find(|line| line.starts_with("events-replay-idempotent ="))
            .unwrap_or_default();
        assert!(
            delivered.contains("{key}") && !delivered.contains("{count}"),
            "{locale} delivered copy must not report a local total"
        );
        assert!(
            idempotent.contains("{key}") && !idempotent.contains("{count}"),
            "{locale} idempotent copy must not report a local total"
        );
        assert!(
            !ftl.contains("events-delivery-count ="),
            "{locale} no longer exposes a browser delivery counter"
        );
    }
    let en = read("botlib/locales/en/ui-events.ftl");
    let unavailable = en
        .lines()
        .find(|line| line.starts_with("events-replay-unavailable ="))
        .unwrap_or_default();
    assert!(
        !unavailable.contains("Nothing was delivered"),
        "unavailable copy must not claim zero delivery after a failed refresh"
    );
}
