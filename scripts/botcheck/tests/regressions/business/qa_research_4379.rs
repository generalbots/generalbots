//! Offline Rust botcheck contract for #4379 — Research search results,
//! citations and pinned sources.
//!
//! Reads the shipped source files only. No Node, Python, browser, server or
//! cargo command is spawned by this test.
//!
//! Run with the Rust botcheck package:
//!   cargo test --manifest-path scripts/botcheck/Cargo.toml --test qa_research_4379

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
    assert!(source.contains(needle), "{label}: missing `{needle}`");
}

fn absent(source: &str, needle: &str, label: &str) {
    assert!(!source.contains(needle), "{label}: unexpected `{needle}`");
}

fn section<'a>(source: &'a str, start: &str, end: &str, label: &str) -> &'a str {
    let (_, tail) = source
        .split_once(start)
        .unwrap_or_else(|| panic!("{label}: missing start `{start}`"));
    let (body, _) = tail
        .split_once(end)
        .unwrap_or_else(|| panic!("{label}: missing end `{end}`"));
    body
}

#[test]
fn research_4379_search_citations_and_missing_passage_contract() {
    let search = repo("botserver/crates/botresearch/src/handle_search.rs").replace("\\\"", "\"");
    let pins = repo("botui/ui/suite/research/research-pins.js");
    let inline = repo("botui/ui/suite/research/research-inline.js");
    let markup = repo("botui/ui/suite/research/research.html");

    // The query drives both the knowledge-base lookup and the synthesized answer.
    contains(
        &search,
        "format!(\"%{}%\", query_c.to_lowercase())",
        "search pattern uses query",
    );
    contains(
        &search,
        "WHERE LOWER(file_path) LIKE $1 OR metadata::text ILIKE $1",
        "search filters documents by query",
    );
    contains(&search, "Question: {query}", "answer prompt carries the query");
    contains(
        &search,
        "sources_oob(&results)",
        "search response renders sources from the same results",
    );

    // Citations are numbered buttons matching the out-of-band source indices.
    contains(
        &search,
        "for index in 1..=results.len().min(9)",
        "citations enumerate result sources",
    );
    contains(
        &search,
        "class=\"citation\" data-source=\"{index}\" aria-controls=\"sources-list\"",
        "citation binds its source index",
    );
    contains(
        &search,
        "format_source_item(doc, index + 1)",
        "source cards use the same one-based index",
    );
    contains(
        &search,
        "class=\"source-detail-card\" data-source=\"{index}\" data-id=\"{id}\" data-has-passage=\"{has_passage}\"",
        "source card carries index, id and passage flag",
    );
    contains(
        &search,
        "let has_passage = if snippet.is_some() { \"true\" } else { \"false\" };",
        "passage flag reflects summary presence",
    );

    // Activating a citation reveals the matching source and highlights a present passage.
    contains(
        &inline,
        "sourcesPanel.querySelector(`[data-source=\"${sourceNum}\"]`)",
        "inline citation maps marker to source",
    );
    contains(
        &pins,
        "event.target.closest?.(\"#main-results .citation\")",
        "citation click is delegated from the answer",
    );
    contains(
        &pins,
        "reveal(citation.dataset.source",
        "citation uses its data-source index",
    );
    contains(
        &pins,
        "const hasPassage = card.dataset.hasPassage === \"true\"",
        "reveal checks whether a passage exists",
    );
    contains(
        &pins,
        "passage.classList.add(\"is-highlighted\")",
        "present passage is highlighted",
    );
    contains(
        &pins,
        "t(\"research-passage-unavailable\",",
        "missing passage uses localized message",
    );
    contains(
        &pins,
        "\"No matching passage is available for this source. The source is shown without one.\"",
        "missing passage message is explicit",
    );
    contains(
        &pins,
        "node.setAttribute(\"role\", \"status\")",
        "status message is a live region",
    );
    contains(
        &pins,
        "node.setAttribute(\"aria-live\", \"polite\")",
        "live region is polite",
    );
    contains(&markup, "id=\"main-results\"", "results target exists");
    contains(&markup, "id=\"sources-list\"", "sources list exists");
}

#[test]
fn research_4379_pins_stay_separate_and_toggle_once_after_reopen() {
    let markup = repo("botui/ui/suite/research/research.html");
    let pins = repo("botui/ui/suite/research/research-pins.js");
    let search = repo("botserver/crates/botresearch/src/handle_search.rs");

    let pinned_at = markup
        .find("id=\"research-pinned\"")
        .expect("pinned panel markup");
    let sources_at = markup
        .find("id=\"sources-list\"")
        .expect("sources list markup");
    assert!(
        pinned_at < sources_at,
        "pinned panel is separate from the current-result source list"
    );
    contains(&markup, "id=\"research-pinned-list\"", "pinned panel owns its list");
    contains(
        &search,
        "<div id=\"sources-list\" hx-swap-oob=\"innerHTML\">",
        "new query swaps only sources-list",
    );
    absent(
        &search,
        "research-pinned",
        "search response never overwrites pinned evidence",
    );

    contains(
        &pins,
        "if (window.__researchPinsLifecycle) window.__researchPinsLifecycle.abort();",
        "reopening aborts previous listeners",
    );
    contains(
        &pins,
        "window.__researchPinsState || (window.__researchPinsState = { pinned: new Map()",
        "pins live in shared state",
    );
    contains(
        &pins,
        "const pinned = shared.pinned;",
        "reopened view reuses the same pin map",
    );
    contains(
        &pins,
        "if (card.querySelector(\".research-pin-btn\")) return;",
        "re-decoration never adds duplicate pin buttons",
    );
    contains(
        &pins,
        "button.textContent = pinned.has(id)",
        "reopened source reflects pinned membership",
    );
    contains(
        &pins,
        "button.setAttribute(\"aria-pressed\", pinned.has(id) ? \"true\" : \"false\");",
        "reopened source exposes pressed state",
    );

    let toggle = section(
        &pins,
        "function togglePin(id, title, number) {",
        "function reveal(number) {",
        "togglePin",
    );
    contains(
        toggle,
        "if (pinned.has(id)) pinned.delete(id);",
        "toggle removes an existing pin",
    );
    contains(
        toggle,
        "else pinned.set(id, { id: id, title: title || id, number: number });",
        "toggle adds one pin",
    );
    assert_eq!(
        toggle.matches("pinned.delete(id)").count(),
        1,
        "toggle mutates membership once per removal"
    );
    assert_eq!(
        toggle.matches("pinned.set(").count(),
        1,
        "toggle mutates membership once per addition"
    );
    assert_eq!(
        toggle.matches("renderPinned();").count(),
        1,
        "toggle re-renders the pinned list once"
    );
    assert_eq!(
        pins.matches("pinned.set(").count(),
        1,
        "no second path adds pinned membership"
    );
    assert_eq!(
        pins.matches("pinned.delete(").count(),
        1,
        "no second path removes pinned membership"
    );
}

#[test]
fn research_4379_compare_requirement_and_selected_sources_handoff_contract() {
    let markup = repo("botui/ui/suite/research/research.html");
    let pins = repo("botui/ui/suite/research/research-pins.js");

    contains(&markup, "id=\"research-compare-pinned\"", "Compare control exists");
    contains(
        &markup,
        "/suite/js/entity-chat.js",
        "local comparison chat panel is loaded",
    );
    absent(
        &pins,
        "compare.disabled",
        "Compare stays operable to explain the two-pin requirement",
    );
    contains(
        &pins,
        "compare.setAttribute(\"aria-disabled\", pinned.size < 2 ? \"true\" : \"false\");",
        "Compare exposes readiness without blocking activation",
    );

    let compare = section(
        &pins,
        "function comparePinned() {",
        "document.getElementById(\"research-compare-pinned\")",
        "comparePinned",
    );
    let requirement = compare
        .find("if (pinned.size < 2)")
        .expect("fewer-than-two guard");
    let attach = compare
        .find("window.GBEntityChat.attach(host,")
        .expect("comparison handoff");
    assert!(
        requirement < attach,
        "compare explains the requirement before opening the handoff"
    );
    contains(
        compare,
        "t(\"research-pinned-need-two\", \"Pin at least two sources to compare them.\")",
        "compare explains the two-pin requirement",
    );
    contains(
        compare,
        "Array.from(pinned.values())",
        "handoff enumerates pinned sources only",
    );
    contains(
        compare,
        ".map((item) => item.title + \" [source:\" + item.id + \"]\")",
        "handoff references each chosen source",
    );
    contains(
        compare,
        "question: t(\"research-chat-question\", \"Compare the evidence for this claim.\")",
        "handoff offers a comparison question",
    );
    contains(compare, "recheck: function ()", "handoff rechecks the selection");
    contains(
        compare,
        "return { allowed: pinned.size >= 2 };",
        "handoff requires two chosen sources",
    );
    contains(compare, "textarea.focus();", "handoff focuses the question for review");
    absent(compare, "fetch(", "compare handoff needs no external inference");
    absent(compare, "XMLHttpRequest", "compare handoff needs no external inference");
    absent(&pins, "sendMessage", "comparison never sends a message automatically");
    absent(
        &pins,
        "requestSubmit(",
        "research pins never submit a search automatically",
    );

    for locale in ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"] {
        let catalog = repo(&format!("botlib/locales/{locale}/ui-productivity.ftl"));
        contains(
            &catalog,
            "research-pinned-need-two =",
            &format!("{locale} catalog carries the requirement key"),
        );
        contains(
            &catalog,
            "research-compare-pinned =",
            &format!("{locale} catalog carries the Compare key"),
        );
    }
}

#[test]
fn research_4379_search_failure_retry_and_clear_pins_contract() {
    let markup = repo("botui/ui/suite/research/research.html");
    let pins = repo("botui/ui/suite/research/research-pins.js");
    let inline = repo("botui/ui/suite/research/research-inline.js");

    contains(
        &markup,
        "id=\"research-search-failure\"",
        "failure notice exists",
    );
    contains(&markup, "role=\"alert\"", "failure notice is announced");
    contains(&markup, "id=\"research-retry\"", "Retry control exists");
    contains(
        &markup,
        "data-retry-search=\"true\"",
        "Retry is wired to the failed query",
    );

    contains(
        &pins,
        "[\"htmx:responseError\", \"htmx:sendError\"].forEach",
        "search failures show recovery UI",
    );
    let show = section(
        &pins,
        "function showSearchFailure() {",
        "function clearSearchFailure() {",
        "showSearchFailure",
    );
    contains(show, ".hidden = false;", "failure shows the notice");
    absent(show, "innerHTML", "failure keeps the previous citations");
    absent(show, "replaceChildren", "failure keeps the previous source list");
    absent(show, "main-results", "failure never clears the results target");

    let retry = section(
        &pins,
        "function retryFailedSearch() {",
        "[\"htmx:responseError\"",
        "retryFailedSearch",
    );
    contains(
        retry,
        "window.GBResearchRetrySearch(failedQuery);",
        "Retry resubmits the query that failed",
    );
    contains(
        &pins,
        "const query = detail.requestConfig?.parameters?.query;",
        "Retry restores the submitted query even if the input changed while it was pending",
    );
    contains(
        &pins,
        "if (target.id === \"main-results\") clearSearchFailure();",
        "recovered results clear the failure notice",
    );
    contains(
        &inline,
        "window.GBResearchRetrySearch = function (query) {",
        "form owner restores the failed query",
    );
    contains(&inline, "searchInput.value = query;", "Retry restores the query text");
    contains(&inline, "form.requestSubmit();", "Retry submits the search form");

    let clear = section(
        &pins,
        "document.getElementById(\"research-clear-pinned\")?.addEventListener(\"click\", function () {",
        "function comparePinned()",
        "clear pins handler",
    );
    contains(clear, "pinned.clear();", "Clear removes pinned references");
    contains(clear, "renderPinned();", "Clear refreshes the pinned panel");
    absent(clear, "#main-results", "Clear does not touch search results");
    absent(clear, "innerHTML", "Clear does not replace result markup");
    absent(clear, "replaceChildren", "Clear does not remove result nodes");
    absent(clear, "searchInput", "Clear does not resubmit or edit the query");
    absent(clear, "citation", "Clear does not alter citations");
}

#[test]
fn research_4379_stays_hidden_in_default_product_profile() {
    let ownership = repo("botserver/src/apps/registry/ownership.rs");
    let product = repo("botserver/.product");
    let desktop = repo("botserver/.product.desktop-local");

    contains(
        &ownership,
        "(\"research\", \"chat-ai\", AppStatus::Hidden)",
        "Research remains a hidden registry app",
    );
    contains(
        &product,
        "hidden_apps=research",
        "default product profile hides Research",
    );
    contains(
        &desktop,
        "hidden_apps=research,sources",
        "desktop profile keeps Research hidden",
    );
}
