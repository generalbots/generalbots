//! Static offline QA contract checks for issues #4367–#4371.
//!
//! These read the shipped app sources from the repository and assert the
//! invariants exercised by the five QA verification issues without spawning
//! node, Python, a browser or the server:
//!   * #4367 Photos selection, saved albums and original-file previews
//!   * #4368 Weather place selection, units and cached forecast recovery
//!   * #4369 Calculator arithmetic, correction and history reuse
//!   * #4370 Integrations provider discovery and connection status
//!   * #4371 Browser tab history, navigation and failed-page recovery
//!
//! Run with the Rust botcheck package:
//!   cargo test --manifest-path scripts/botcheck/Cargo.toml --test qa_apps_4367_4371

use std::fs;
use std::path::{Path, PathBuf};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn repo(relative: &str) -> String {
    let path = repo_root().join(relative);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("cannot read {relative}: {error}"))
}

fn contains(source: &str, needle: &str, label: &str) {
    assert!(
        source.contains(needle),
        "{label}: missing `{needle}`"
    );
}

fn absent(source: &str, needle: &str, label: &str) {
    assert!(
        !source.contains(needle),
        "{label}: unexpected `{needle}`"
    );
}

#[test]
fn photos_4367_selection_albums_and_originals_contract() {
    let photos = repo("botui/ui/suite/photos/photos.js");
    let selection = repo("botui/ui/suite/photos/modules/05_selection.js");
    let albums = repo("botui/ui/suite/photos/modules/06_albums.js");
    let gallery = repo("botui/ui/suite/photos/modules/07_gallery_selection.js");
    let panel = repo("botui/ui/suite/photos/modules/08_album_panel.js");
    let markup = repo("botui/ui/suite/photos/photos.html");

    // Stable identity is the Drive path, so equal filenames in different
    // folders stay distinct across gallery pages, review and saved albums.
    contains(&photos, "/api/files/search?scope=user&query=.&content=false",
        "photos discovers nested files without scanning file bodies");
    contains(&selection, "return String(file.path || file.id || \"\");", "photos selection path id");
    contains(&selection, "refs.set(ref.id, ref);", "photos selection dedupe by path");
    contains(&albums, "var id = String(ref.path || ref.id || \"\");", "album member path id");
    contains(&albums, "if (!member || seen[member.id]) return false;", "album create dedupe");
    contains(&albums, "var STORE_PREFIX = \"gb-photos-albums:\";", "albums store prefix");
    contains(&albums, "return id ? STORE_PREFIX + id : \"\";", "albums per-user key requires an owner");
    contains(&album_store_user_scope(&albums), "__GB_SESSION__.user_id", "albums session user scope");

    // Review is read-only until Save; closing it only hides the panel.
    contains(&panel, "refs = selection() ? selection().list() : [];", "review lists selection");
    contains(&panel, "row.setAttribute(\"data-member-id\", ref.id);", "review member id");
    contains(&panel, "function hideReview()", "review close hides panel");
    let hide_review = panel
        .split("function hideReview()")
        .nth(1)
        .and_then(|tail| tail.split("function saveFromReview").next())
        .unwrap_or("");
    absent(hide_review, "createAlbum", "closing review must not create an album");
    contains(&panel, "var album = panel.createAlbum(", "save is the only album creation path");
    contains(&panel, "root.gbPhotosLightbox.open({ path: member.path, name: member.name, trigger: row });",
        "album preview opens the member's original path");

    // Remove + Undo restore membership without touching Drive files.
    contains(&albums, "function removeMember(albumId, memberId)", "album remove member");
    contains(&albums, "undoStack = [{ albumId: albumId, member: removed, index: index }];", "remove records undo");
    contains(&albums, "function undo()", "album undo");
    contains(&albums, "members.splice(Math.min(record.index, members.length), 0, record.member);", "undo restores position");
    contains(&albums, "function missingMembers(album)", "album missing member detection");
    contains(&panel, "if (missing.indexOf(member.id) !== -1)", "album detail marks missing member");
    contains(&panel, "t(\"photos-album-missing\"", "album missing notice");

    // Neither selection nor album operations call a Drive write/delete API.
    let source = format!("{selection}\n{albums}\n{gallery}\n{panel}");
    for forbidden in [
        "/api/files/write",
        "/api/files/upload",
        "/api/files/delete",
        "/api/files/remove",
        "/api/files/move",
        "/api/files/copy",
    ] {
        absent(&source, forbidden, "photos must not mutate Drive files");
    }
    contains(&photos, "root.gbPhotosGallery.resetChecks();", "refresh rebuilds tile checkboxes");
    contains(&markup, "id=\"photosReviewPanel\"", "review panel markup");
    contains(&markup, "id=\"photosAlbumSave\"", "album save control");
}

fn album_store_user_scope(albums: &str) -> String {
    // Keep the helper simple: the userScope function is in the same module.
    albums.to_string()
}

#[test]
fn photos_4367_standalone_albums_wait_for_reported_identity() {
    let photos = repo("botui/ui/suite/photos/photos.js");
    let albums = repo("botui/ui/suite/photos/modules/06_albums.js");
    let session = repo("botui/ui/suite/photos/photos-session.js");
    let markup = repo("botui/ui/suite/photos/photos.html");

    assert!(matches!((markup.find("photos-session.js"), markup.find("06_albums.js")),
        (Some(session_index), Some(album_index)) if session_index < album_index));
    contains(&session, "if (!window.GBSecurity && !window.GBSession)", "only standalone Photos bootstraps security");
    contains(&session, "await window.GBSession?.ready;", "cookie-only session resolves before load");
    contains(&photos, "Promise.resolve(window.GBPhotosSession?.ready).then(bootPhotos)", "gallery defers boot until the session resolves");
    contains(&albums, "window.__GB_SESSION__?.is_authenticated", "the session supplies validated account identity");
    absent(&albums, "gb-user-data", "stale storage hints cannot choose a private album scope");
    contains(&albums, "if (!loadedScope || loadedScope !== storageKey()) return false;", "writes require the same current account as the loaded albums");
    contains(&albums, "window.addEventListener(event, function () {", "scope updates follow window session events");
    contains(&session, "window.GBPhotosSelection?.clear();", "new account cannot save the old account's selection");
}

#[test]
fn weather_4368_places_units_and_cache_contract() {
    let weather = repo("botui/ui/suite/weather/weather.js");
    let render = repo("botui/ui/suite/weather/weather-render.js");
    let markup = repo("botui/ui/suite/weather/weather.html");
    let server = repo("botserver/src/weather.rs");

    // Place selection: ambiguous results keep their chosen coordinates and
    // update the visible input, including Saved places and later Save place.
    contains(&weather, "const request = { city: label };", "weather search request");
    contains(&weather, "request.lat = Number(options.coords.lat);", "chosen match carries latitude");
    contains(&weather, "request.lon = Number(options.coords.lon);", "chosen match carries longitude");
    contains(&weather, "syncInput(label, confirmed, !!(options && options.syncInput));", "search syncs input");
    contains(&weather, "if (force || input.value.trim() === typed) input.value = confirmed || typed;",
        "syncInput can force the confirmed place");
    contains(&weather, "syncInput: true,\n              coords: { lat: hit.latitude, lon: hit.longitude }",
        "ambiguous match selection uses hit coordinates");
    contains(&weather, "search(savedPlaces.value, { syncInput: true });", "saved place selection syncs input");
    contains(&weather, "const label = byCoords\n          ? (safeStr(params.city) || t(\"weather-current-location\", \"Current location\"))",
        "coordinate request keeps selected city label");
    contains(&server, "let label = query", "weather server coordinate label");
    contains(&server, "unwrap_or_else(|| \"My location\".to_string())", "weather server location fallback");
    contains(&weather, "const generation = ++discoverGeneration;", "search generation guard");
    contains(&weather, "if (generation !== discoverGeneration) return;", "late search ignored");

    // Units and unavailable readings.
    contains(&render, "Math.round(n * 9 / 5 + 32) + \"\\u00b0F\"", "fahrenheit conversion");
    contains(&render, "Math.round(n * 0.621371) + \" mph\"", "mph conversion");
    contains(&render, "if (value === null || value === undefined) return \"\\u2013\";", "missing readings stay unavailable");
    contains(&render, "d.humidity === null ? \"\\u2013\" : d.humidity + \"%\"", "missing humidity stays unavailable");
    contains(&weather, "function setUnits(value)", "unit preference setter");
    contains(&weather, "GBWeatherRender.refreshUnits();", "unit switch preserves rendered place/data");
    contains(&render, "var data = current && renderedData.get(current);", "units reuse rendered data");
    contains(&render, "render(data);", "units re-render same data");

    // Cache/stale/offline/recovery states.
    contains(&weather, "function writeCache(data)", "weather cache write");
    contains(&weather, "record.updated = Date.now();", "cache observation time stamped");
    contains(&weather, "function searchFailed(city, retry)", "failed search handling");
    contains(&weather, "if (sameCity(city, confirmed)) {", "current-place failure uses stale state");
    contains(&weather, "GBWeatherRender.renderStale(cached, retry);", "stale cached reading shown");
    contains(&weather, "GBWeatherRender.renderOffline(retry);", "offline without cache offers retry");
    contains(&render, "\"weather-stale-notice\", \"As of {time} — couldn't refresh.\"", "stale notice names age");
    contains(&render, "box.className = \"weather-empty weather-offline\";", "offline state class");
    contains(&render, "var button = retryButton(retry);", "offline/stale retry button");
    contains(&weather, "GBWeatherRender.clearStatus();", "successful refresh clears prior status");
    contains(&weather, "render(stamped || data);", "successful refresh replaces stale render");
    contains(&markup, "id=\"weatherUnit\"", "units control");
    contains(&markup, "id=\"weatherSavedPlaces\"", "saved places control");
    contains(&markup, "id=\"weatherMatches\"", "ambiguous match chooser");
}

#[test]
fn calculator_4369_arithmetic_correction_and_history_contract() {
    let state = repo("botui/ui/suite/calculator/modules/01_state.js");
    let render = repo("botui/ui/suite/calculator/modules/02_render.js");
    let events = repo("botui/ui/suite/calculator/modules/03_events.js");
    let engine = repo("botui/ui/suite/js/calculator-engine.js");
    let markup = repo("botui/ui/suite/calculator/calculator.html");

    // Arithmetic engine and sign toggle preserve operators/precision.
    contains(&engine, "\"+\": 1, \"-\": 1, \"*\": 2, \"/\": 2, \"u-\": 3, \"^\": 4, \"!\": 5, \"%\": 5",
        "engine precedence table");
    contains(&events, "function toggleSignExpression(expression)", "sign toggle helper");
    contains(&events, "if (before.endsWith(\"-\")) {", "sign toggle preserves subtraction operator");
    contains(&events, "return before + \"(-\" + number[0] + \")\";", "sign toggle wraps operand");
    contains(&events, "if (isContinuationOperator(value) && app.state.justEvaluated && typeof app.state.lastResult === \"number\" && isFinite(app.state.lastResult)) {",
        "continuing after equals keeps full result");
    contains(&events, "expr = String(app.state.lastResult) + value;", "operator continuation uses raw value");
    let evaluated_preview = render
        .split_once("if (app.state.justEvaluated) {")
        .and_then(|(_, branch)| branch.split_once('}'))
        .map(|(branch, _)| branch)
        .unwrap_or("");
    contains(evaluated_preview, "preview.textContent = \"= \" + app.state.expr;\n      return;",
        "rendering the rounded Equals result does not overwrite the raw value");
    contains(&events, "input.selectionStart === input.value.length && input.selectionEnd === input.value.length) {\n        e.preventDefault();\n        pressKey(e.key);",
        "keyboard operators at the end continue via the keypad handler without replacing selected input");

    // History keeps raw precision, handles legacy entries and stays per user.
    contains(&state, "value: entry && typeof entry.value === \"number\" && isFinite(entry.value) ? entry.value : null,",
        "history stores raw value");
    contains(&events, "if (typeof item.value === \"number\" && isFinite(item.value)) {", "history reuses raw value");
    contains(&events, "return String(item.value);", "history insert uses numeric value");
    contains(&events, "var raw = engine.evaluate(normalizeDecimal(item.expr), { angle: angle });",
        "legacy history replay uses original angle");
    contains(&events, "function editHistory(index)", "edit saved expression");
    contains(&events, "if (item.mode === \"standard\" || item.mode === \"scientific\") {", "edit restores original mode");
    contains(&events, "if (item.angle === \"deg\" || item.angle === \"rad\") {", "edit restores original angle");
    contains(&events, "var start = input.selectionStart;", "history insert happens at caret");
    contains(&events, "app.state.justEvaluated = false;\n    app.renderAngle();", "edit history resets continuation state");
    contains(&events, "app.state.justEvaluated = false;\n    insertAtCaret(historyValue(item));", "insert result resets continuation state");
    contains(&state, "return STORAGE_KEYS[name] + \":\" + userScope();", "history storage per user");
    contains(&state, "__GB_SESSION__.user_id", "calculator signed-in session scope");

    // Incomplete expressions show an error without a history entry; correcting
    // and evaluating adds one entry and clears the error.
    contains(&events, "app.pushHistory({ expr: expr, result: result, value: raw,", "successful evaluation records history");
    contains(&events, "app.renderStatus(t(\"calculator-invalid\", \"That expression cannot be evaluated. Edit it and try again.\"), true);",
        "incomplete expression shows editable error");
    let error_branch = events
        .split("app.renderStatus(t(\"calculator-invalid\"")
        .nth(1)
        .and_then(|tail| tail.split("} else if (value === \"±\")").next())
        .unwrap_or("");
    absent(error_branch, "pushHistory", "failed evaluation must not add history");
    contains(&events, "app.renderStatus(\"\");", "successful correction clears error");
    contains(&markup, "id=\"gb-calc-history-list\"", "history list markup");
    contains(&render, "data-history-insert", "history insert control");
    contains(&render, "data-history-edit", "history edit control");
}

#[test]
fn integrations_4370_discovery_and_connection_status_contract() {
    let state = repo("botui/ui/suite/integrations/modules/01_state.js");
    let render = repo("botui/ui/suite/integrations/modules/02_render.js");
    let connected_render = repo("botui/ui/suite/integrations/modules/02_render_connected.js");
    let fields = repo("botui/ui/suite/integrations/modules/03_details_fields.js");
    let panel = repo("botui/ui/suite/integrations/modules/03_details_panel.js");
    let events_a = repo("botui/ui/suite/integrations/modules/04_events_a.js");
    let diagnostics = repo("botui/ui/suite/integrations/modules/09_diagnostics.js");
    let controls = repo("botui/ui/suite/integrations/modules/09_connected_controls.js");
    let markup = repo("botui/ui/suite/integrations/integrations.html");

    // Provider discovery by name and supported action, with catalog/detail and
    // failure/empty states kept distinct.
    contains(&render, "var actionText = provider.actions.map(function (action) {", "search indexes actions");
    contains(&render, "[action.name, action.label, action.verb, action.summary].join(\" \");",
        "search action fields");
    contains(&render, "var haystack = [provider.name, provider.id, provider.category,\n            namespace.categoryLabel(provider.category, provider.category),\n            provider.module, provider.strategy, actionText]",
        "search provider and action text");
    contains(&render, "\"The provider service answered but returned no providers. Refresh to try again;",
        "empty catalog distinguished from failure");
    contains(&render, "\"The Integrations app could not reach \" + namespace.catalogUrl",
        "unavailable catalog distinguished from empty");
    contains(&connected_render, "namespace.renderConnectedError = function (root, reason)",
        "failed refresh uses the connected-services renderer");
    contains(&connected_render, "tr(\"integrations-connected-refresh-failed\",",
        "failed refresh message is localized");
    contains(&connected_render,
        "The connection service did not answer this request, so the list cannot be shown. This is a status check failure, not a disconnected account.",
        "failed refresh stays distinct from an empty or disconnected account");
    contains(&connected_render, "tr(\"integrations-connected-refresh-cause\",",
        "reported failure cause is localized");
    for locale in ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"] {
        let catalog = repo(&format!("botlib/locales/{locale}/integrations.ftl"));
        let failure = catalog.lines()
            .find_map(|line| line.strip_prefix("integrations-connected-refresh-failed = "))
            .unwrap_or("");
        assert!(!failure.trim().is_empty(), "{locale} connected failure message is present");
        let cause = catalog.lines()
            .find_map(|line| line.strip_prefix("integrations-connected-refresh-cause = "))
            .unwrap_or("");
        assert!(cause.contains("{ $cause }"), "{locale} connected failure cause interpolates its detail");
    }
    contains(&state, "namespace.providerConnection = function (provider, state) {", "one active connection per provider");
    contains(&panel, "namespace.openDetails = function (root, providerId)", "provider detail keeps selected provider");
    contains(&panel, "if (requestId !== state.detailRequest || state.selectedProviderId !== providerId) {",
        "late detail ignored after provider switch");

    // Connect form validation, cancel and single-submit behavior.
    contains(&fields, "function validateConnectForm(provider, form)", "connect form validation");
    contains(&fields, "missing.push(field.key);", "missing required field tracked");
    contains(&panel, "form.__gbConnectSubmitting = true;", "submit lock set");
    contains(&panel, "|| form.__gbConnectSubmitting", "duplicate submit rejected");
    contains(&panel, "form.__gbConnectSubmitting = false;", "submit lock cleared");
    contains(&panel, "if (form.__gbConnectSubmitting) return;", "cancel waits for in-flight submit");
    contains(&panel, "state.rotateTarget = null;", "cancel clears pending rotation");
    contains(&panel, "if (typeof clearFieldErrors === \"function\") clearFieldErrors(form);",
        "cancel clears field errors");
    contains(&panel, "namespace.announce(root, \"Connection setup cancelled; no connection was created.\");",
        "cancel leaves connections untouched");

    // Connection test results belong only to the initiating connection id.
    contains(&events_a, "namespace.testConnection = async function (root, connectionId, button)",
        "test connection action");
    contains(&events_a, "if (row.id !== connectionId) return row;", "test updates only initiating connection");
    contains(&diagnostics, "namespace.saveTestDiagnostic = function (connectionId, detail)",
        "diagnostics stored per connection");
    contains(&diagnostics, "store[connectionId] = Object.assign({}, detail, { at: Date.now() });",
        "diagnostic keyed by connection id");
    contains(&diagnostics, "last_test_status: detail.outcome || row.last_test_status,",
        "diagnostic outcome overlays only its connection");
    contains(&connected_render, "([\"revoked\", \"failed\", \"error\", \"unhealthy\", \"expired\"].indexOf(key) !== -1 ? \"is-error\" : \"is-warning\")",
        "failed test is never healthy");
    // A failed connected refresh must not erase the known connection rows.
    let load_catch = events_a
        .split("namespace.loadConnected = async function")
        .nth(1)
        .and_then(|tail| tail.split("namespace.testConnection").next())
        .and_then(|body| body.split("} catch (error) {").nth(1))
        .unwrap_or("");
    assert!(!load_catch.contains("state.connectors = [];"),
        "failed refresh must preserve known connection rows");
    contains(&controls, "namespace.visibleConnections = function (state)", "connected list filtering");
    contains(&markup, "data-connected-search", "connected search control");
    contains(&connected_render, "data-action=\"revoke-connection\" data-connection-id=", "revoke control");
}

#[test]
fn browser_4371_tabs_history_and_failure_recovery_contract() {
    let core = repo("botui/ui/suite/browser/browser-core.js");
    let nav = repo("botui/ui/suite/browser/browser-nav.js");
    let tabs = repo("botui/ui/suite/browser/browser-tabs.js");
    let inline = repo("botui/ui/suite/browser/browser-inline.js");
    let markup = repo("botui/ui/suite/browser/browser.html");

    // Per-tab history and active-tab-only navigation.
    contains(&nav, "function historyIndex(page)", "history index handles entry zero");
    contains(&nav, "page.history = page.history.slice(0, historyIndex(page) + 1);", "new navigation truncates forward history");
    contains(&nav, "function navigateTo(url, skipHistory, targetPage)", "navigation accepts target tab");
    contains(&nav, "navigateTo(page.history[page.historyIndex], true, page);", "Back/Forward target the active page");
    contains(&nav, "navigateTo(page.url, true, page);", "Refresh keeps active page history");
    contains(&tabs, "state.activePage = index;", "tab switch tracks active page");
    contains(&tabs, "ctx.cancelPage(page);", "closing tab cancels its load");
    contains(&inline, "history: [], historyIndex: -1", "each tab owns its history");

    // Late responses update only the originating page and never leak into the
    // active tab's context or address.
    contains(&nav, "if (page.loadToken !== token) return;", "late load token rejected");
    contains(&nav, "if (state.pages.indexOf(page) === -1) return;", "closed page response rejected");
    contains(&nav, "if (page === activePage()) core.defaultContext();", "background success keeps active context");
    contains(&core, "if (page === activePage()) setErrorContext(page.embedKind);",
        "background failure keeps active context");
    contains(&core, "if (!page || page === activePage()) defaultContext();",
        "background dismiss keeps active context");

    // Failed/blocked pages stop loading, do not auto-open, and Try again
    // retries without adding a history entry.
    contains(&core, "function showEmbedFailure(host, kind, message, url, page)", "embed failure renderer");
    contains(&core, "setPageLoading(page, false);", "failure stops loading");
    contains(&core, "Choose an action below. Nothing opens unless you choose it.",
        "failure requires explicit action");
    contains(&core, "nav.navigateTo(page.url, true, page);", "Try again skips duplicate history");
    contains(&core, "window.GBOpen.external(targetUrl);", "external open is explicit only");
    contains(&core, "addAction(t(\"browser-open-external\"", "external button present");
    contains(&nav, "cancelPage(page);", "timeout cancels the timed-out load");
    let normalize = nav
        .split("function navigateSameOrigin")
        .nth(1)
        .and_then(|tail| tail.split("async function navigateTo").next())
        .unwrap_or("");
    contains(normalize, "iframe.onload = null;", "timeout clears pending onload");
    contains(normalize, "iframe.onerror = null;", "timeout clears pending onerror");
    contains(normalize, "page.timer = null;", "timeout clears timer handle");
    let proxy = nav
        .split("async function fetchViaProxy")
        .nth(1)
        .and_then(|tail| tail.split("function goBack").next())
        .unwrap_or("");
    contains(proxy, "page.timer = setTimeout(function () {", "proxy fetch has a timeout");
    contains(proxy, "if (page.timer) { clearTimeout(page.timer); page.timer = null; }",
        "proxy timeout cleared on completion");
    contains(&markup, "id=\"btn-back\"", "back control");
    contains(&markup, "id=\"btn-forward\"", "forward control");
    contains(&markup, "id=\"btn-refresh\"", "refresh/stop control");
}
