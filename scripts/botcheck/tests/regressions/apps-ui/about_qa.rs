//! Offline Rust contract checks for issue #4377 (About QA).
//!
//! Covers the four acceptance criteria without Node, Python, a browser or the
//! server:
//!   1. product/version/build/edition summary, unavailable states and Retry
//!   2. diagnostics preview, allowlisted copy payload and denied-clipboard path
//!   3. searchable bundled license records, open/close return and filter reset
//!
//! Run with:
//!   cargo test --manifest-path scripts/botcheck/Cargo.toml --test issue_4377_about_qa

use std::fs;
use std::path::{Path, PathBuf};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."))
}

fn read(relative: &str) -> String {
    let path = repo_root().join(relative);
    fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()))
}

fn section<'a>(source: &'a str, start: &str, end: &str) -> &'a str {
    let begin = source
        .find(start)
        .unwrap_or_else(|| panic!("missing section start: {start}"));
    let rest = &source[begin..];
    let finish = rest
        .find(end)
        .unwrap_or_else(|| panic!("missing section end: {end}"));
    &rest[..finish]
}

fn has(source: &str, needle: &str, label: &str) {
    assert!(source.contains(needle), "{label}: missing `{needle}`");
}

fn lacks(source: &str, needle: &str, label: &str) {
    assert!(!source.contains(needle), "{label}: unexpected `{needle}`");
}

#[test]
fn about_summary_unknown_values_retry_and_locales_contract() {
    let html = read("botui/ui/suite/about/about.html");
    let update = read("botui/ui/suite/about/about-update.js");
    let inline = read("botui/ui/suite/about/about-inline.js");

    for id in [
        "about-summary-product",
        "about-summary-version",
        "about-summary-build",
        "about-summary-edition",
        "about-summary-channel",
        "about-summary-last-check",
        "about-summary-retry",
    ] {
        has(&html, &format!("id=\"{id}\""), "About summary markup");
    }
    has(&html, "data-i18n=\"about-summary-product\"", "summary product label");
    has(&html, "data-i18n=\"about-summary-build\"", "summary build label");
    has(&html, "data-i18n=\"about-version\"", "summary version label");
    has(&html, "data-i18n=\"about-summary-edition\"", "summary edition label");
    has(&html, "id=\"about-summary-retry\"", "summary retry control");
    has(&html, "data-i18n=\"action-retry\"", "retry label uses catalog");
    let retry = section(&html, "id=\"about-summary-retry\"", "</button>");
    has(&retry, " hidden", "retry starts hidden");

    // Product, version, build and edition come from the product metadata and
    // keep unknown values visibly separate from verified values.
    has(&update, "function summaryBuild(config)", "build summary helper");
    has(&update, "function summaryEdition(config)", "edition summary helper");
    has(&update, "usable(config.build_date)", "build date filters unknown");
    has(&update, "usable(config.commit)", "commit filters unknown");
    has(&update, "usable(config.edition)", "edition filters unknown");
    has(&update, "usable(config.product)", "edition product fallback filters unknown");
    has(&update, "usable(version) ? version : t(\"about-version-unavailable-short\", \"unavailable\")",
        "version unavailable fallback");
    has(&update, "summaryBuild(config) || \"—\"", "unknown build stays a dash");
    has(&update, "summaryEdition(config) || \"—\"", "unknown edition stays a dash");
    has(&update, "text(\"about-summary-build\", build || \"—\")", "summary build renders unknown dash");
    has(&update, "text(\"about-summary-edition\", edition || \"—\")", "summary edition renders unknown dash");

    // A failed lookup explains itself and shows Retry; a later success clears
    // both the error and the Retry button instead of leaving stale state.
    has(&update, "function buildFailed(message)", "build failure state");
    has(&update, "show(retry, !!message)", "Retry visibility follows build error");
    has(&update, "about-build-unavailable", "unavailable message key");
    has(&update, "about-build-version-missing", "missing version message key");
    has(&update, "var versionError = !usable(version);", "retry uses current version instead of stale error flag");
    let loaded = section(&update, "document.addEventListener(\"gb-about-loaded\"", "window.addEventListener(\"localeChanged\"");
    has(&loaded, "if (detail.buildError)", "loaded event handles build failure");
    has(&loaded, "} else if (!usable(version)) {", "loaded event handles missing version");
    has(&loaded, "} else {\n      buildFailed(\"\");", "loaded success clears build error");
    let load_about = section(&update, "function loadAbout()", "function componentItems");
    has(&load_about, "var versionError = !usable(version);", "product load checks effective version");
    has(&load_about, "if (versionError) {", "product load surfaces missing version");
    has(&load_about, "} else {\n        buildFailed(\"\");", "product load success clears build error");
    let bind = section(&update, "function bind()", "document.addEventListener(\"gb-about-loaded\"");
    has(&bind, "if (window.GBAboutLoad) window.GBAboutLoad();", "Retry refreshes the shipped loader");
    has(&bind, "loadAbout();", "Retry also refreshes the summary loader");

    // The shipped loader resolves version metadata and clears hideable build
    // details when a refreshed product response has none.
    has(&inline, "if (config && usable(config.version))", "config version priority");
    has(&inline, "document.querySelector('meta[name=\"gb-version\"]')", "packager meta version fallback");
    has(&inline, "if (window.GBUpdate && usable(window.GBUpdate.version))", "desktop update version fallback");
    has(&inline, "GBAboutState.versionError = !version", "inline records missing version");
    has(&inline, "GBAboutState.buildError = buildError", "inline records build failure");
    has(&inline, "buildEl.textContent = '';\n        buildEl.hidden = true;", "refreshed empty build details clear stale build line");

    // Every key used by the About summary exists in all ten locale catalogs.
    let keys = [
        "about-summary-product",
        "about-summary-title",
        "about-version-unavailable-short",
        "about-summary-build",
        "about-summary-edition",
        "about-update-channel",
        "about-update-channel-stable",
        "about-update-channel-beta",
        "about-update-last-check",
        "about-update-last-verified",
        "about-update-never",
        "about-update-checking",
        "about-update-available",
        "about-update-current",
        "about-update-failed",
        "about-update-unavailable",
        "about-update-desktop-only",
        "about-build-unavailable",
        "about-build-version-missing",
        "about-copy-diagnostics",
        "about-diagnostics-title",
        "about-diagnostics-preview",
        "about-diagnostics-copied",
        "about-diagnostics-manual",
    ];
    for locale in ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"] {
        let catalog = read(&format!("botlib/locales/{locale}/about-summary.ftl"));
        for key in keys {
            has(
                &catalog,
                &format!("{key} ="),
                &format!("{locale} about-summary catalog"),
            );
        }
        let system = read(&format!("botlib/locales/{locale}/suite-system.ftl"));
        has(&system, "about-commit =", &format!("{locale} suite-system catalog"));
        has(
            &system,
            "about-version =",
            &format!("{locale} suite-system catalog"),
        );
    }
}

#[test]
fn about_diagnostics_preview_copy_and_clipboard_denial_contract() {
    let html = read("botui/ui/suite/about/about.html");
    let update = read("botui/ui/suite/about/about-update.js");

    has(&html, "id=\"about-diagnostics\" hidden", "diagnostics preview starts hidden");
    has(&html, "id=\"about-diagnostics-text\" tabindex=\"0\"", "preview text is focusable/selectable");
    has(&html, "id=\"about-diagnostics-copy\"", "preview has copy action");
    has(&html, "id=\"about-diagnostics-close\"", "preview has close action");
    let status = section(&html, "id=\"about-diagnostics-status\"", "</p>");
    has(&status, "role=\"status\" aria-live=\"polite\"", "diagnostics status is announced");

    let summary = section(&update, "function summaryText(config, version)", "function fillSummary");
    has(&summary, "lines = [t(\"about-summary-product", "support summary starts with product");
    has(&summary, "config.name", "support summary includes product name");
    has(&summary, "about-version", "support summary includes version label");
    has(&summary, "about-summary-build", "support summary includes build label");
    has(&summary, "config.commit", "support summary includes commit");
    has(&summary, "about-summary-edition", "support summary includes edition");
    has(&summary, "about-update-channel", "support summary includes update channel");
    has(&summary, "about-update-last-check", "support summary includes last verified check");
    for forbidden in [
        "config.path",
        "config.token",
        "config.email",
        "config.customer",
        "config.device",
        "localStorage",
        "userAgent",
        "navigator.platform",
        "deviceId",
        "screen.",
    ] {
        lacks(&summary, forbidden, "support summary allowlist");
    }

    let show = section(&update, "function showDiagnostics()", "function copyDiagnostics()");
    has(&show, "pre.textContent = summaryText(state.config, state.version);", "preview shows the exact summary");
    has(&show, "box.hidden = false;", "preview opens before copying");
    has(&show, "about-diagnostics-preview", "preview explains exclusions");
    has(&show, "no device identifiers or logs", "preview names excluded data");

    // The preview follows summary updates so copying stale text cannot diverge
    // from the displayed product/version/build/edition/channel values.
    has(&update, "function refreshDiagnostics()", "preview refresh helper");
    let refresh = section(&update, "function refreshDiagnostics()", "function renderUpdateMeta()");
    has(&refresh, "if (!box || !pre || box.hidden) return;", "preview refresh only runs while open");
    has(&refresh, "pre.textContent = summaryText(state.config, state.version);", "preview refresh matches summary");
    let meta = section(&update, "function renderUpdateMeta()", "function verifiedTimestamp");
    has(&meta, "refreshDiagnostics();", "summary render refreshes preview");
    has(&update, "syncUpdateMeta();", "summary fill renders update metadata");

    let copy = section(&update, "function copyDiagnostics()", "function bind()");
    has(&copy, "var payload = pre.textContent || \"\";", "copy reads the previewed text");
    has(&copy, "navigator.clipboard.writeText(payload)", "copy writes the exact preview payload");
    has(&copy, ".catch(fallback);", "rejected clipboard uses manual fallback");
    has(&copy, "try {", "sync clipboard failures use the same fallback");
    has(&copy, "about-diagnostics-manual", "denied clipboard explains manual copy");
    has(&copy, "selectNodeContents(pre)", "denied clipboard selects the summary");
    has(&copy, "pre.focus();", "denied clipboard keeps summary focusable");
    let fallback = section(&copy, "function fallback()", "if (navigator.clipboard");
    lacks(&fallback, "about-diagnostics-copied", "denied clipboard never reports success");
    let success = section(&copy, "navigator.clipboard.writeText(payload)", "} else {");
    has(&success, "about-diagnostics-copied", "success status stays inside the resolved clipboard path");
}

fn parse_license_entries(record: &str) -> Vec<(String, String)> {
    let mut entries: Vec<(String, String)> = Vec::new();
    let mut current: Option<(String, Vec<String>)> = None;
    for line in record.lines() {
        let trimmed = line.trim_start();
        let heading = if trimmed.starts_with("#### ") {
            Some(&trimmed[5..])
        } else if trimmed.starts_with("### ") {
            Some(&trimmed[4..])
        } else if trimmed.starts_with("## ") {
            Some(&trimmed[3..])
        } else {
            None
        };
        if let Some(title) = heading {
            if let Some((name, body)) = current.take() {
                entries.push((name, body.join("\n").trim().to_string()));
            }
            current = Some((title.trim().to_string(), Vec::new()));
        } else if let Some((_, body)) = current.as_mut() {
            body.push(line.to_string());
        }
    }
    if let Some((name, body)) = current {
        entries.push((name, body.join("\n").trim().to_string()));
    }
    entries
}

#[test]
fn about_licenses_lookup_record_return_and_filter_contract() {
    let html = read("botui/ui/suite/about/about.html");
    let search = read("botui/ui/suite/about/about-licenses-search.js");
    let raw = read("botui/ui/suite/about/licenses/licenses.js");
    let record = read("botui/ui/suite/about/licenses/LICENSES-desktop.md");
    let notice = read("botui/ui/suite/about/licenses/NOTICE");

    has(&html, "id=\"gb-licenses-panel\"", "license panel");
    has(&html, "id=\"gb-licenses-search\"", "license search input");
    has(&html, "id=\"gb-licenses-list\"", "license list container");
    has(&html, "id=\"gb-licenses-empty\"", "empty search state");
    has(&html, "id=\"gb-licenses-retry\"", "license retry control");
    has(&html, "id=\"gb-licenses-notice\"", "raw notice");
    has(&html, "id=\"gb-licenses-record\"", "raw component record");
    has(&html, "data-i18n=\"about-licenses-empty\"", "empty state label uses catalog");

    has(&search, "fetch(\"/suite/about/licenses/NOTICE\"", "loads shipped NOTICE");
    has(&search, "fetch(\"/suite/about/licenses/LICENSES-desktop.md\"", "loads shipped component record");
    has(&search, "function parseLicenses(record)", "parses component records");
    has(&search, "line.match(/^#{2,4}\\s+(.+?)\\s*$/)", "records follow markdown headings");
    has(&search, "haystack: (entry.title + \" \" + entry.body.join(\" \")).toLowerCase()", "search indexes title and body");

    let render = section(&search, "function render(query)", "function open(query)");
    has(&render, "var q = String(query || \"\").trim().toLowerCase();", "search trims the filter");
    has(&render, "state.licenses.filter(function (entry) {", "search filters parsed records");
    has(&render, "return !q || entry.haystack.indexOf(q) !== -1;", "empty filter keeps every bundled record");
    has(&render, "show(empty, matches.length === 0 && (!!q || state.licenses.length === 0));",
        "empty search is a separate state");
    has(&render, "var details = document.createElement(\"details\");", "each record is expandable");
    has(&render, "body.textContent = entry.body;", "record body is rendered as text");
    lacks(&render, "state.licenses =", "filtering never replaces the bundled records");
    has(&search, "search.addEventListener(\"input\", function () { render(search.value); });",
        "clearing the input rerenders all bundled records");

    let open = section(&search, "function open(query)", "function close()");
    has(&open, "if (panel.hidden) state.trigger = state.trigger || document.activeElement;",
        "opener is remembered when the panel opens");
    has(&open, "if (search) search.value = query || \"\";", "component lookup seeds and clears the filter");
    let close = section(&search, "function close()", "function refresh()");
    has(&close, "panel.hidden = true;", "panel closes");
    has(&close, "var details = target.closest ? target.closest(\"details\") : null;", "finds the originating component entry");
    has(&close, "if (details) details.open = true;", "reopens the same component entry");
    has(&close, "target.focus({ preventScroll: false });", "restores focus to the same entry");

    // Opening from the Resources button clears any stale filter, and a deep
    // link (?tab=licenses) that opened the panel before the search module
    // loaded still parses and renders the bundled records.
    has(&raw, "tab.toLowerCase() === \"licenses\"", "licenses deep link");
    has(&raw, "window.gbOpenLicenses();", "deep link opens the panel");
    has(&search, "if (search) search.value = \"\";", "reopening from support links clears stale filter");
    let init = section(&search, "function init()", "if (document.readyState === \"loading\")");
    has(&init, "var panel = $(\"gb-licenses-panel\");", "init sees an already-open panel");
    has(&init, "if (panel && !panel.hidden) {", "init handles deep-linked panel");
    has(&init, "ensureData().then(function () {", "deep-linked panel loads bundled records");
    has(&init, "if (!panel.hidden) refresh();", "deep-linked panel renders the list");

    // The shipped record actually contains bundled components and survives an
    // empty search plus filter clear.
    assert!(!notice.trim().is_empty(), "NOTICE must not be empty");
    let entries = parse_license_entries(&record);
    assert!(entries.len() > 3, "expected parsed license sections, got {}", entries.len());
    let bundled = entries
        .iter()
        .filter(|entry| entry.1.contains("OpenBao") || entry.1.contains("OtterIO"))
        .count();
    assert!(bundled > 0, "bundled component records must be searchable");
    assert_eq!(
        license_matches(&entries, "").len(),
        entries.len(),
        "empty filter keeps every bundled record"
    );
    assert!(
        license_matches(&entries, "no-such-component-4377").is_empty(),
        "empty search result is separate"
    );
    assert!(
        !license_matches(&entries, "OpenBao").is_empty(),
        "find a bundled component by name"
    );
    assert_eq!(
        license_matches(&entries, "").len(),
        entries.len(),
        "clearing the filter restores every bundled record"
    );
}

fn license_matches<'a>(entries: &'a [(String, String)], query: &str) -> Vec<&'a (String, String)> {
    let needle = query.trim().to_lowercase();
    entries
        .iter()
        .filter(|entry| {
            let haystack = format!("{} {}", entry.0, entry.1).to_lowercase();
            needle.is_empty() || haystack.contains(&needle)
        })
        .collect()
}
