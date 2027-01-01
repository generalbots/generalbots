"use strict";
/* #3328 — the XRM extended views (Ideas/Content, Programs, Intel) and the
   per-category filters are injected here so xrm.html stays within its file-size
   budget. The scripts that own those views load after this one. */
(function() {
    var VIEWS = `
    <!-- #3328 — Ideas & Content. A toggle swaps the same tab between the idea
         backlog and the published content inventory. -->
    <div id="xrm-ideas-view" class="xrm-view gb-pane gb-pane-primary">
        <div class="xrm-list-header">
            <div class="list-filters">
                <button type="button" class="btn-secondary" id="xrm-ideas-toggle" data-i18n="xrm-content">Content</button>
                <input type="search" class="grid-search" data-grid="ideas" data-i18n-placeholder="xrm-filter-ideas-placeholder">
                <button class="btn-secondary" data-create="idea" id="xrm-idea-new" data-i18n="xrm-new-idea">New Idea</button>
            </div>
        </div>
        <table class="xrm-table" id="xrm-ideas-table">
            <thead>
                <tr>
                    <th data-i18n="xrm-col-title">Title</th>
                    <th data-i18n="xrm-col-stage">Stage</th>
                    <th data-i18n="xrm-col-score">Score</th>
                    <th data-i18n="xrm-col-source">Source</th>
                    <th data-i18n="xrm-col-owner">Owner</th>
                    <th data-i18n="xrm-col-actions">Actions</th>
                </tr>
            </thead>
            <tbody id="xrm-ideas-body" role="status" aria-live="polite" aria-atomic="true">
                <tr><td colspan="6" data-i18n="xrm-loading">Loading…</td></tr>
            </tbody>
        </table>
        <div class="xrm-bulk-result" id="xrm-content-result" role="status" aria-live="polite" aria-atomic="true"></div>
        <table class="xrm-table" id="xrm-content-table" hidden>
            <thead>
                <tr>
                    <th data-i18n="xrm-col-title">Title</th>
                    <th data-i18n="xrm-content-kind">Kind</th>
                    <th data-i18n="xrm-col-status">Status</th>
                    <th data-i18n="xrm-col-url">URL</th>
                    <th data-i18n="xrm-col-actions">Actions</th>
                </tr>
            </thead>
            <tbody id="xrm-content-body" role="status" aria-live="polite" aria-atomic="true">
                <tr><td colspan="5" data-i18n="xrm-loading">Loading…</td></tr>
            </tbody>
        </table>
    </div>

    <!-- #3328 — Programmes and their applications. -->
    <div id="xrm-programs-view" class="xrm-view gb-pane gb-pane-primary">
        <div class="xrm-list-header">
            <div class="list-filters">
                <input type="search" class="grid-search" data-grid="programs" data-i18n-placeholder="xrm-filter-programs-placeholder">
                <button class="btn-secondary" data-create="programme" id="xrm-programme-new" data-i18n="xrm-new-programme">New Programme</button>
            </div>
        </div>
        <table class="xrm-table">
            <thead>
                <tr>
                    <th data-i18n="xrm-col-name">Name</th>
                    <th data-i18n="xrm-col-funder">Funder</th>
                    <th data-i18n="xrm-col-deadline">Deadline</th>
                    <th data-i18n="xrm-col-status">Status</th>
                    <th data-i18n="xrm-col-actions">Actions</th>
                </tr>
            </thead>
            <tbody id="xrm-programmes-body" role="status" aria-live="polite" aria-atomic="true">
                <tr><td colspan="5" data-i18n="xrm-loading">Loading…</td></tr>
            </tbody>
        </table>
    </div>

    <!-- #3328 — Intel: competitors, keywords, tools, signals and sources. -->
    <div id="xrm-intel-view" class="xrm-view gb-pane gb-pane-primary">
        <div class="xrm-list-header">
            <div class="list-filters">
                <div class="xrm-intel-tabs" role="tablist">
                    <button type="button" class="btn-secondary active" data-intel-tab="competitors" data-i18n="xrm-intel-competitors">Competitors</button>
                    <button type="button" class="btn-secondary" data-intel-tab="keywords" data-i18n="xrm-intel-keywords">Keywords</button>
                    <button type="button" class="btn-secondary" data-intel-tab="tools" data-i18n="xrm-intel-tools">Tools</button>
                    <button type="button" class="btn-secondary" data-intel-tab="signals" data-i18n="xrm-intel-signals">Signals</button>
                    <button type="button" class="btn-secondary" data-intel-tab="sources" data-i18n="xrm-intel-sources">Sources</button>
                </div>
                <input type="search" class="grid-search" data-grid="intel" data-i18n-placeholder="xrm-filter-intel-placeholder">
                <button class="btn-secondary" id="xrm-intel-new" data-i18n="xrm-intel-new">New entry</button>
            </div>
        </div>
        <table class="xrm-table">
            <thead id="xrm-intel-head"></thead>
            <tbody id="xrm-intel-body" role="status" aria-live="polite" aria-atomic="true">
                <tr><td colspan="5" data-i18n="xrm-loading">Loading…</td></tr>
            </tbody>
        </table>
        <div class="xrm-bulk-result" id="xrm-intel-result" role="status" aria-live="polite" aria-atomic="true"></div>
    </div>

    <!-- #4541 — Historical proposals and contracts import. -->
    <div id="xrm-historical-view" class="xrm-view gb-pane gb-pane-primary">
        <gb-xrm-archive></gb-xrm-archive>
        <div class="xrm-list-header">
            <div class="list-filters">
                <strong data-i18n="xrm-historical-heading">Historical proposals &amp; contracts</strong>
            </div>
            <div class="list-filters">
                <button type="button" class="btn-secondary" id="xrm-historical-file-btn" data-i18n="xrm-historical-choose-file">Load JSON file</button>
                <input type="file" id="xrm-historical-file" accept=".json,application/json" hidden>
            </div>
        </div>
        <p class="text-muted" data-i18n="xrm-historical-summary">Import past proposals and contracts from a Drive inventory. Preview first; re-importing the same path is idempotent.</p>
        <div class="xrm-form-group">
            <label class="xrm-form-label" for="xrm-historical-inventory" data-i18n="xrm-historical-inventory">Drive inventory (JSON)</label>
            <textarea id="xrm-historical-inventory" class="xrm-form-input" rows="8" spellcheck="false"
                      placeholder='{"files":[{"path":"Clients/Acme/Proposals/2019/proposal.pdf"}]}'
                      data-i18n-placeholder="xrm-historical-inventory-placeholder"></textarea>
        </div>
        <div class="xrm-form-group">
            <label class="xrm-form-label" for="xrm-historical-bucket" data-i18n="xrm-historical-bucket">Drive archive bucket</label>
            <input id="xrm-historical-bucket" class="xrm-form-input" type="text" autocomplete="off"
                   placeholder="gbarchive" data-i18n-placeholder="xrm-historical-bucket-placeholder">
        </div>
        <div class="list-filters">
            <button type="button" class="btn-secondary" id="xrm-historical-preview" data-i18n="xrm-historical-preview">Preview import</button>
            <button type="button" class="btn-primary" id="xrm-historical-apply" data-i18n="xrm-historical-apply">Import now</button>
        </div>
        <div class="xrm-bulk-result" id="xrm-historical-status" role="status" aria-live="polite" aria-atomic="true"></div>
        <div id="xrm-historical-report"></div>
    </div>
    `;

    var CATEGORY_OPTIONS = `
                    <option value="all" data-i18n="xrm-category-all">All categories</option>
                    <option value="investor_fund" data-i18n="xrm-cat-investor-fund">Fund / VC</option>
                    <option value="investor_angel" data-i18n="xrm-cat-investor-angel">Angel / network</option>
                    <option value="accelerator" data-i18n="xrm-cat-accelerator">Accelerator</option>
                    <option value="partner" data-i18n="xrm-cat-partner">Partner</option>
                    <option value="customer" data-i18n="xrm-cat-customer">Customer</option>
                    <option value="media" data-i18n="xrm-cat-media">Media</option>
                    <option value="program" data-i18n="xrm-cat-program">Program / grant</option>
                    <option value="platform" data-i18n="xrm-cat-platform">Platform / directory</option>
                    <option value="lead" data-i18n="xrm-cat-lead">Lead</option>
                    <option value="vendor" data-i18n="xrm-cat-vendor">Vendor</option>
                    <option value="other" data-i18n="xrm-cat-other">Other</option>`;

    function addCategoryFilter(grid) {
        if (document.querySelector('.grid-filter[data-grid="' + grid + '"][data-filter="category"]')) return;
        var input = document.querySelector('.grid-search[data-grid="' + grid + '"]');
        if (!input) return;
        input.insertAdjacentHTML(
            "afterend",
            '<select class="grid-filter" data-grid="' + grid + '" data-filter="category" aria-label="Category" data-i18n-aria-label="xrm-category">' +
                CATEGORY_OPTIONS + "</select>"
        );
    }

    function boot() {
        if (!document.getElementById("xrm-ideas-view")) {
            var campaigns = document.getElementById("xrm-campaigns-view");
            if (campaigns) campaigns.insertAdjacentHTML("beforebegin", VIEWS);
        }
        addCategoryFilter("accounts");
        addCategoryFilter("contacts");
        if (window.i18n && window.i18n.translatePage) window.i18n.translatePage();
    }

    if (document.readyState === "loading") {
        document.addEventListener("DOMContentLoaded", boot);
    } else {
        boot();
    }
})();
