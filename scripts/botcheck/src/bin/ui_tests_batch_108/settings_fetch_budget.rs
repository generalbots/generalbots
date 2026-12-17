use super::support::{
    count_matches, line_count, ordered, read, require_text, span,
};

const CARD: &str = "botui/ui/suite/settings/settings-workspace-card.js";

#[test]
fn memoized_panel_load_fetch_path_serves_identity_versions_and_plan() {
    let src = read(CARD);
    assert!(
        src.chars().count() > 4000,
        "workspace-card source must be non-trivial"
    );

    require_text(
        &src,
        "var fetchCache = Object.create(null);",
        "cache container ships",
    );
    require_text(&src, "function cacheId(key) {", "panel-load key resolver ships");
    let key_fn = span(
        &src,
        "function cacheId(key) {",
        "function retryDelayMs(response, attempt) {",
        "cacheId",
    );
    require_text(
        key_fn,
        "return key + \"|\" + token() + \"|\" + edition();",
        "cache is keyed by auth token plus active edition",
    );

    require_text(
        &src,
        "function memoFetch(key, url, options, parser) {",
        "memoized fetch ships",
    );
    let memo = span(
        &src,
        "function memoFetch(key, url, options, parser) {",
        "function clearFetchCache() {",
        "memoFetch",
    );
    require_text(memo, "var id = cacheId(key);", "cache id is derived from the panel load");
    require_text(memo, "var hit = fetchCache[id];", "cache is read first");
    require_text(
        memo,
        "if (hit) { return hit; }",
        "a cache hit returns before any network call",
    );
    require_text(
        memo,
        "return fetch(url, options).then(function (response) {",
        "the single real fetch call lives inside memoFetch",
    );
    require_text(
        memo,
        "var pending = Promise.resolve().then(run);",
        "the pending promise is created once",
    );
    require_text(
        memo,
        "fetchCache[id] = pending;",
        "the promise is memoized, not just the result",
    );
    ordered(
        memo,
        "if (hit) { return hit; }",
        "return fetch(url, options).then(function (response) {",
        "the cache guard must precede the network call",
    );
    ordered(
        memo,
        "return fetch(url, options).then(function (response) {",
        "fetchCache[id] = pending;",
        "the fetch must be stored into the cache",
    );

    assert_eq!(
        count_matches(&src, "return fetch(url, options)"),
        1,
        "there must be exactly one raw fetch() call, inside memoFetch"
    );
    assert_eq!(
        count_matches(&src, "memoFetch(\""),
        3,
        "there must be exactly three memoFetch chip call sites, got {}",
        count_matches(&src, "memoFetch(\"")
    );
    require_text(
        &src,
        "memoFetch(\"identity\", \"/api/auth/me\", { headers: headers(), cache: \"no-store\" },",
        "identity chip uses the memoized /api/auth/me read",
    );
    require_text(
        &src,
        "memoFetch(\"versions\", \"/api/system/versions\", { headers: headers(), cache: \"no-store\" },",
        "versions chip uses the memoized read",
    );
    require_text(
        &src,
        "memoFetch(\"plan\", \"/api/user/billing/plan\", { headers: headers(), cache: \"no-store\" },",
        "plan chip uses the memoized read",
    );
    assert!(
        !src.contains("fetch(\"/api/auth/me\""),
        "the old per-render /api/auth/me fetch must be gone"
    );
}

#[test]
fn one_guarded_afterswap_listener_reuses_cache_and_invalidation_is_confined() {
    let src = read(CARD);

    assert_eq!(
        count_matches(&src, "\"htmx:afterSwap\""),
        1,
        "there must be exactly ONE htmx:afterSwap listener, got {}",
        count_matches(&src, "\"htmx:afterSwap\"")
    );
    require_text(
        &src,
        "document.addEventListener(\"htmx:afterSwap\", function () {",
        "the guarded afterSwap listener ships",
    );
    let swap = span(
        &src,
        "document.addEventListener(\"htmx:afterSwap\", function () {",
        "if (document.readyState === \"loading\") {",
        "afterSwap listener",
    );
    require_text(
        swap,
        "if (!byId(\"workspace-card\")) { return; }",
        "afterSwap is guarded on the card actually being present",
    );
    require_text(
        swap,
        "render();",
        "the guard re-renders chips from cached data",
    );
    assert!(
        !swap.contains("clearFetchCache()"),
        "afterSwap must never clear the fetch cache"
    );
    assert!(
        !swap.contains("fetch("),
        "afterSwap must never start a new network read"
    );
    ordered(
        swap,
        "if (!byId(\"workspace-card\")) { return; }",
        "render();",
        "the guard must precede the render call",
    );

    require_text(
        &src,
        "document.addEventListener(\"gb-product-config\", function () {",
        "product-config listener ships",
    );
    let cfg = span(
        &src,
        "document.addEventListener(\"gb-product-config\", function () {",
        "document.addEventListener(\"htmx:load\", render);",
        "product-config listener",
    );
    require_text(
        cfg,
        "clearFetchCache();",
        "a real config change invalidates the panel cache",
    );
    require_text(cfg, "render();", "a real config change re-renders");
    ordered(
        cfg,
        "clearFetchCache();",
        "render();",
        "invalidation must precede the re-render",
    );
    assert_eq!(
        count_matches(&src, "clearFetchCache()"),
        2,
        "cache clearing must exist only as a definition plus the config call, got {}",
        count_matches(&src, "clearFetchCache()")
    );
}

#[test]
fn retry_after_seconds_and_date_parsing_with_bounded_backoff_and_cap() {
    let src = read(CARD);

    require_text(&src, "var MAX_RETRIES = 2;", "retry cap is two");
    require_text(&src, "var BACKOFF_CAP_MS = 8000;", "backoff ceiling is bounded");
    require_text(&src, "var RETRY_AFTER_CAP_S = 30;", "Retry-After ceiling is bounded");

    let delay = span(
        &src,
        "function retryDelayMs(response, attempt) {",
        "function isRetryable(response) {",
        "retryDelayMs",
    );
    require_text(
        delay,
        "response.headers.get(\"Retry-After\")",
        "Retry-After header is read",
    );
    require_text(
        delay,
        "var seconds = Number(String(header).trim());",
        "numeric seconds are parsed",
    );
    require_text(
        delay,
        "if (isFinite(seconds) && seconds >= 0) {",
        "numeric seconds are validated",
    );
    require_text(
        delay,
        "return Math.min(seconds, RETRY_AFTER_CAP_S) * 1000;",
        "numeric Retry-After is honored and capped",
    );
    require_text(
        delay,
        "var at = Date.parse(String(header));",
        "HTTP-date Retry-After is parsed",
    );
    require_text(delay, "if (isFinite(at)) {", "HTTP-date is validated");
    require_text(
        delay,
        "return Math.max(0, Math.min(at - Date.now(), RETRY_AFTER_CAP_S * 1000));",
        "HTTP-date Retry-After is honored and capped",
    );
    require_text(
        delay,
        "return Math.min(1000 * Math.pow(2, attempt), BACKOFF_CAP_MS);",
        "fallback is bounded exponential backoff",
    );
    ordered(
        delay,
        "response.headers.get(\"Retry-After\")",
        "return Math.min(1000 * Math.pow(2, attempt), BACKOFF_CAP_MS);",
        "Retry-After must be preferred over the computed backoff",
    );

    let retryable = span(
        &src,
        "function isRetryable(response) {",
        "function memoFetch(key, url, options, parser) {",
        "isRetryable",
    );
    require_text(
        retryable,
        "var status = response ? response.status : 0;",
        "status is read defensively",
    );
    require_text(
        retryable,
        "return status === 429 || (status >= 500 && status < 600);",
        "only 429 and 5xx are retried",
    );

    let memo = span(
        &src,
        "function memoFetch(key, url, options, parser) {",
        "function clearFetchCache() {",
        "memoFetch retry",
    );
    require_text(
        memo,
        "if (isRetryable(response) && attempt < MAX_RETRIES) {",
        "retry is gated by the hard cap",
    );
    require_text(
        memo,
        "var wait = retryDelayMs(response, attempt);",
        "the delay comes from the parser",
    );
    require_text(memo, "attempt += 1;", "each retry increments the attempt counter");
    require_text(
        memo,
        "return new Promise(function (resolve) { setTimeout(resolve, wait); }).then(run);",
        "a retry waits for the computed delay before re-running",
    );
    require_text(
        memo,
        "return parser(response);",
        "exhausted or non-retryable responses are parsed once and cached",
    );
    ordered(
        memo,
        "if (isRetryable(response) && attempt < MAX_RETRIES) {",
        "attempt += 1;",
        "the cap check must precede the counter increment",
    );
    ordered(
        memo,
        "attempt += 1;",
        "return new Promise(function (resolve) { setTimeout(resolve, wait); }).then(run);",
        "the increment must precede the delayed retry",
    );
    assert!(!memo.contains("while ("), "no unbounded retry loop");
}

#[test]
fn workspace_card_preserves_chip_strings_endpoints_and_stays_under_450_lines() {
    let src = read(CARD);
    let lines = line_count(&src);
    assert!(
        lines < 450,
        "workspace-card must stay under 450 lines, got {lines}"
    );

    for needle in [
        "\"Identity unavailable\"",
        "\"Versions: unavailable\"",
        "\"Plan: unavailable\"",
        "\"Plan: n/a on this edition\"",
        "\"Cloud workspace\"",
        "\"This device\"",
        "\"Version: \"",
        "\"Preview: \"",
        "\"/api/auth/me\"",
        "\"/api/system/versions\"",
        "\"/api/user/billing/plan\"",
    ] {
        require_text(
            &src,
            needle,
            &format!("preserved chip string/endpoint must remain: {needle}"),
        );
    }

    assert!(
        !src.contains("gbT("),
        "no new gbT key/user-facing literal was introduced"
    );
    assert!(
        !src.contains("setAttribute(\"data-i18n\""),
        "no new data-i18n key was introduced"
    );
    require_text(
        &src,
        "return parser(response);",
        "memo caches the parsed payload, not a single-use Response",
    );
    require_text(
        &src,
        "removeAttribute(\"data-i18n\")",
        "the loading placeholder is removed once real identity renders",
    );
    require_text(
        &src,
        "setText(\"workspace-identity\", name + \" · \" + where);",
        "the visible identity chip is still rendered from the fetched user",
    );
    require_text(&src, "renderIdentity();", "identity chip still renders");
    require_text(&src, "renderVersions();", "versions chip still renders");
    require_text(&src, "renderPlan();", "plan chip still renders");
}
