"use strict";

/*
 * #3350 — the Research Sources pane must be a real, populated column.
 *
 * These are source contracts for the pieces that make the pane work:
 *   - a search renders result cards, citations and an out-of-band
 *     `#sources-list` fragment (never an empty/hidden pane);
 *   - the category filter reads `category` (with `q` as alias) and renders an
 *     HTML fragment, not raw JSON;
 *   - "Documents" is a real non-web category, not a collection-name search;
 *   - the client asks for the current category and exports the current query.
 */

const fs = require("fs");
const path = require("path");

const ROOT = path.join(__dirname, "..", "..");
let failed = 0;

function read(file) {
    return fs.readFileSync(path.join(ROOT, file), "utf8");
}

function check(condition, label) {
    if (condition) {
        console.log("PASS " + label);
    } else {
        failed++;
        console.error("FAIL " + label);
    }
}

const search = read("botserver/crates/botresearch/src/handle_search.rs");
const sources = read("botserver/crates/botresearch/src/handle_export_citations.rs");
const html = read("botui/ui/suite/research/research.html");
const inline = read("botui/ui/suite/research/research-inline.js");

/* Server: one search fills the pane out of band and renders actionable sources. */
check(search.includes('id="sources-list"') && search.includes("hx-swap-oob"),
    "search response carries the out-of-band #sources-list fragment");
check(search.includes("sources_oob(&results)"), "both answer branches emit the sources fragment");
check(search.includes('class=\\"citation\\"') && search.includes('data-source='),
    "answer citations are clickable numbered buttons");
check(search.includes("source-detail-card") && search.includes("data-id="),
    "source cards carry an id and a stable data-source index");
check(search.includes("sources-empty") && search.includes("No sources"),
    "an empty result set renders an explicit No sources state");

/* Server: the category filter is an HMTL fragment and accepts category/q. */
check(/params\.category\.or\(params\.q\)/.test(sources),
    "handle_sources reads category and falls back to q");
check(sources.includes("sources_query(&category, &scope)"), "handle_sources applies the category SQL");
check(sources.includes("Html(html)") && !/Json\(serde_json::json!\(\{ *\"sources\"/.test(sources),
    "handle_sources responds with HTML, never a JSON sources blob");
check(sources.includes("sources-list-inner") && sources.includes("format_source_item(doc, index + 1)"),
    "category results use the same source card renderer as the pane");
check(/\"docs\" \| \"documents\"/.test(sources) && sources.includes("NOT COALESCE"),
    "the Documents category lists non-web sources instead of matching collection names");

/* Client: visible pane, working filter and current-query export. */
check(/<aside class="sources-panel" id="sources-panel">/.test(html),
    "the Sources pane is rendered visible, not hidden");
check(html.includes('id="sources-list"') && html.includes("research-sources-empty-initial"),
    "the pane has a real initial empty state");
check(inline.includes("/api/ui/research/sources?category="),
    "category buttons request the selected category");
check(inline.includes("classList.remove(\"hidden\")") && inline.includes("revealSource"),
    "a search/citation reveals the pane and highlights the matching source");
check(inline.includes("export/citations?format=json&q=${encodeURIComponent(query)}"),
    "citation export sends the current query instead of asking again");

if (failed) {
    console.error(`issue_3350_research_sources: ${failed} failed`);
    process.exit(1);
}
console.log("issue_3350_research_sources: all checks passed");
