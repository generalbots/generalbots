use super::insert_model::{items, CATEGORIES};
use super::support::{
    forbid_match, forbid_text, locale_catalog, require_all, require_match, require_text, suite,
    SLIDES_LOCALES,
};
use regex::Regex;
use std::collections::BTreeSet;

const MODULES: &[&str] = &[
    "slides/modules/10_insert_catalog.js",
    "slides/modules/11_insert_dialog.js",
    "slides/modules/11a_insert_reuse.js",
    "slides/modules/11b_insert_fields.js",
    "slides/modules/12_insert_actions.js",
    "slides/modules/13_insert_place.js",
];

fn module_text() -> String {
    MODULES.iter().map(|rel| suite(*rel)).collect::<Vec<String>>().join("\n")
}

#[test]
fn shipped_modules_expose_helpers_and_avoid_remote_or_legacy_posts() {
    let all = module_text();
    require_all(
        &all,
        &[
            "function siT(key, fallback, params) {",
            "function siFind(id) {",
            "function siLabel(item) { return siT(item.key, item.fallback); }",
            "function siMatches(item, query) {",
            "function siItemsFor(category, query) {",
            "function siRemember(id) {",
            "function siFavorites() {",
            "SlidesInsertHub.open = function (opener) {",
            "SlidesInsertHub.close = function (skipRestore) {",
            "SlidesInsertHub.build = function () {",
            "SlidesInsertHub.renderCategories = function () {",
            "SlidesInsertHub.renderGrid = function () {",
            "SlidesInsertHub.select = function (id) {",
            "SlidesInsertHub.doInsert = function () {",
            "SlidesInsertHub.onKeyDown = function (event) {",
            "SlidesInsertHub.onCardKey = function (event, card) {",
            "SlidesInsertHub.previewGlyph = function (item, className) {",
            "SlidesInsertHub.renderPreview = function (item) {",
            "SlidesInsertHub.renderOptions = function (item) {",
            "SlidesInsertHub.optionValues = function () {",
            "SlidesInsertHub.focusables = function () {",
            "SlidesInsertHub.adoptLegacy = function () {",
            "SlidesInsertPlace.place = function (item, options, at) {",
            "SlidesInsertPlace.payload = function (item, options, at, overrides) {",
            "SlidesInsertPlace.point = function (item, at) {",
            "SlidesInsertPlace.typeOf = function (item) {",
            "SlidesInsertPlace.post = function (path, payload) {",
            "SlidesInsertPlace.resolveDrive = function (path) {",
            "SlidesInsertPlace.reuseItems = function () {",
            "SlidesInsertPlace.reusePayload = function (item, at) {",
            "SlidesInsertPlace.applyImageExtras = function () {",
            "SlidesInsertPlace.diagram = function (item, options, at) {",
            "SlidesInsertPlace.readImages = function () {",
        ],
        "insert helper surface",
    );
    for rel in MODULES {
        let src = suite(*rel);
        forbid_text(&src, "innerHTML", &format!("{rel} innerHTML"));
        forbid_match(&src, r"(?i)<script|cdn\.|unpkg|jsdelivr|cdnjs", &format!("{rel} remote asset"));
        forbid_text(&src, "fetch(\"/suite/slides/modals/", &format!("{rel} legacy modal fetch"));
    }
}

#[test]
fn every_shipped_insert_key_exists_in_eight_catalogs() {
    let rx = match Regex::new(r"slides-insert-[a-z0-9-]+") {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad key regex: {error}");
            return;
        }
    };
    let mut used: BTreeSet<String> = BTreeSet::new();
    for rel in MODULES {
        let source = suite(*rel);
        for found in rx.find_iter(&source) {
            used.insert(found.as_str().to_string());
        }
    }
    for cat in CATEGORIES {
        used.insert(cat.key.to_string());
    }
    for item in items() {
        used.insert(item.key.clone());
        if let Some(key) = item.formula_key {
            used.insert(key);
        }
        if let Some(key) = item.value_key {
            used.insert(key);
        }
    }
    assert!(used.len() >= 120, "unexpectedly small insert key set: {}", used.len());
    for locale in SLIDES_LOCALES {
        let catalog = locale_catalog(locale, "slides-insert.ftl");
        for key in &used {
            let pattern = format!(r"(?m)^{}\s*=", regex::escape(key));
            require_match(&catalog, &pattern, &format!("{locale} missing catalog key {key}"));
        }
    }
}

#[test]
fn dialog_markup_and_focus_source_contracts() {
    let dialog = suite("slides/modules/11_insert_dialog.js");
    require_all(
        &dialog,
        &[
            "SlidesInsertHub.open = function (opener) {",
            "this.category = \"recent\";",
            "this.query = \"\";",
            "this.selectedId = null;",
            "this.dialog = this.build();",
            "host.appendChild(this.dialog);",
            "this.search.focus();",
            "this.setStatus(siT(\"slides-insert-status-ready\", \"Choose an item to preview\"));",
            "dialog.setAttribute(\"role\", \"dialog\");",
            "dialog.setAttribute(\"aria-modal\", \"true\");",
            "dialog.setAttribute(\"aria-labelledby\", \"sl-insert-title\");",
            "this.status.setAttribute(\"role\", \"status\");",
            "this.status.setAttribute(\"aria-live\", \"polite\");",
            "this.insertBtn.disabled = true;",
            "this.cats.setAttribute(\"role\", \"tablist\");",
            "this.grid.setAttribute(\"role\", \"listbox\");",
            "card.setAttribute(\"role\", \"option\");",
            "card.setAttribute(\"aria-selected\", \"false\");",
            "card.tabIndex = -1;",
            "card.dataset.itemId = item.id;",
            "card.draggable = true;",
            "if (this.dialog) this.dialog.remove();",
            "this.dialog = null;",
            "if (!skipRestore && this.opener && this.opener.focus) {",
            "this.opener.focus();",
            "btn.setAttribute(\"role\", \"tab\");",
            "btn.dataset.category = category.id;",
            "btn.setAttribute(\"aria-selected\", category.id === self.category ? \"true\" : \"false\");",
            "btn.tabIndex = category.id === self.category ? 0 : -1;",
            "event.key === \"ArrowRight\" ? 1 : SI_CATEGORIES.length - 1",
            "var target = self.cats.querySelector('[data-category=\"' + next.id + '\"]');",
            "var changed = id !== this.category;",
            "var active = btn.dataset.category === id;",
            "btn.setAttribute(\"aria-selected\", active ? \"true\" : \"false\");",
            "btn.tabIndex = active ? 0 : -1;",
            "this.clearSelection();",
            "this.renderGrid();",
            "self.query = self.search.value || \"\";",
            "if (event.key === \"ArrowDown\" || event.key === \"Enter\") {",
            "var first = self.grid.querySelector(\".sl-insert-card\");",
            "if (first) { event.preventDefault(); first.focus(); }",
            "dialog.addEventListener(\"keydown\", function (event) { self.onKeyDown(event); });",
            "backdrop.addEventListener(\"pointerdown\", function (event) {",
            "if (event.target === backdrop) self.close();",
            "card.addEventListener(\"keydown\", function (event) { self.onCardKey(event, card); });",
            "var label = item.kind === \"reuse\"",
            "this.reconcileSelection(items);",
            "this.clearPendingApply();",
            "self.grid.appendChild(card);",
        ],
        "dialog source contract",
    );
    let actions = suite("slides/modules/12_insert_actions.js");
    require_all(
        &actions,
        &[
            "SlidesInsertHub.select = function (id) {",
            "this.resetMedia();",
            "this.selectedId = id;",
            "this.mediaSourceChoice = item.mediaSource || \"\";",
            "this.markSelected(id);",
            "this.renderOptions(item);",
            "this.renderPreview(item);",
            "var ready = this.syncInsertState(item);",
            "this.revealOptions();",
            "if (ready) this.setStatus(this.selectedStatus(item));",
            "SlidesInsertHub.onCardKey = function (event, card) {",
            "if (event.key === \"ArrowDown\" || event.key === \"ArrowRight\") {",
            "if (event.key === \"ArrowUp\" || event.key === \"ArrowLeft\") {",
            "else if (event.key === \"Home\") {",
            "else if (event.key === \"End\") {",
            "else if (event.key === \"Enter\" || event.key === \" \") {",
            "this.select(card.dataset.itemId);",
            "SlidesInsertHub.onKeyDown = function (event) {",
            "if (event.key === \"Escape\") {",
            "if (event.key !== \"Tab\") return;",
            "if (event.shiftKey && document.activeElement === first) {",
            "} else if (!event.shiftKey && document.activeElement === last) {",
            "button:not([disabled]), input, textarea, select, [tabindex]:not([tabindex='-1'])",
            "first.focus();",
            "last.focus();",
        ],
        "keyboard source contract",
    );
}

#[test]
fn media_options_preview_and_option_values_source_contracts() {
    let catalog = suite("slides/modules/10_insert_catalog.js");
    require_all(
        &catalog,
        &[
            "name: \"url\"",
            "name: \"drivePath\"",
            "name: \"file\"",
            "name: \"alt\"",
            "name: \"fit\"",
            "value: \"contain\", choices: [",
            "[\"contain\", \"slides-insert-fit-contain\", \"Fit\"],",
            "[\"cover\", \"slides-insert-fit-cover\", \"Fill\"],",
            "[\"crop\", \"slides-insert-fit-crop\", \"Crop\"],",
        ],
        "media field catalog",
    );
    let fields = suite("slides/modules/11b_insert_fields.js");
    require_all(
        &fields,
        &[
            "SlidesInsertHub.renderOptions = function (item) {",
            "field.dataset.siName = option.name;",
            "if (option.type === \"textarea\") {",
            "} else if (option.type === \"select\") {",
            "option.choices.forEach(function (choice) {",
            "var resolve = self.el(\"button\", \"sl-insert-resolve\", siT(\"slides-insert-resolve-drive\", \"Attach Drive file\"));",
            "field.addEventListener(\"input\", function () {",
            "if (option.type === \"drive\") {",
            "self.stageSource(\"drive\", \"\");",
            "if (option.name === \"url\" || option.name === \"src\") {",
            "self.stageSource(\"url\", field.value);",
            "self.renderPreview(item);",
            "self.syncInsertState(item);",
            "\"sl-insert-layout-note\"",
            "item.kind === \"layout\"",
            "return siT(\"slides-insert-status-selected\", \"{name} selected\", {",
            "var root = this.el(\"div\", \"sl-insert-mini-layout sl-insert-mini-\" + item.layout + (className ? \" \" + className : \"\"));",
            "if (index === 0) cls += \" sl-insert-mini-a\";",
            "SlidesInsertHub.selectedStatus = function (item) {",
        ],
        "media options render contract",
    );
    let dialog = suite("slides/modules/11_insert_dialog.js");
    require_all(
        &dialog,
        &[
            "var img = this.el(\"img\", \"sl-insert-preview-image\");",
            "img.src = src;",
            "legacy: \"sl-insert-mini-a sl-insert-mini-b sl-insert-mini-c\",",
            "if (mini.className.indexOf(\"sl-insert-mini-layout\") < 0)",
        ],
        "preview source contract",
    );
    let actions = suite("slides/modules/12_insert_actions.js");
    require_all(
        &actions,
        &[
            "SlidesInsertHub.optionValues = function () {",
            "if (this.optionValue(\"url\").trim()) values.src = this.optionValue(\"url\");",
            "if (source === \"drive\" && this.optionValue(\"drivePath\").trim()) {",
            "values.drivePath = this.optionValue(\"drivePath\");",
            "SlidesInsertHub.stagedSrc = function (item) {",
            "if (source === \"url\") return this.optionValue(\"url\");",
            "return cache && cache.source === source ? cache.src || \"\" : \"\";",
        ],
        "option values source contract",
    );
}

#[test]
fn legacy_adoption_and_scope_gap_contracts() {
    let actions = suite("slides/modules/12_insert_actions.js");
    require_all(
        &actions,
        &[
            "SlidesInsertHub.adoptLegacy = function () {",
            "document.querySelectorAll('#slides-content [hx-post=\"/suite/slides/modals/insert-element\"]')",
            "button.removeAttribute(\"hx-post\");",
            "button.removeAttribute(\"hx-vals\");",
            "button.textContent = siT(\"slides-insert-open\", \"Insert\");",
            "button.addEventListener(\"click\", function (event) {",
            "event.preventDefault();",
            "event.stopPropagation();",
            "SlidesInsertHub.open(button);",
            "if (!(event.ctrlKey || event.metaKey) || !event.altKey) return;",
            "if (event.key !== \"i\" && event.key !== \"I\") return;",
            "if (SlidesInsertHub.dialog) SlidesInsertHub.close();",
            "else SlidesInsertHub.open(document.getElementById(\"slidesInsertBtn\"));",
            "if (document.readyState === \"loading\") document.addEventListener(\"DOMContentLoaded\", init);",
            "document.addEventListener(\"htmx:afterSwap\", function (event) {",
            "SlidesInsertHub.adoptLegacy();",
            "SlidesInsertPlace.applyImageExtras();",
        ],
        "legacy adoption contract",
    );
    require_text(
        &actions,
        "SlidesInsertHub.adoptLegacy = function",
        "legacy adoption helper absent",
    );
    require_text(&actions, "/suite/slides/modals/insert-element", "legacy selector absent");
    forbid_text(
        &actions,
        "fetch(\"/suite/slides/modals/",
        "shipped JS must never call legacy modal endpoint",
    );

    let place = suite("slides/modules/13_insert_place.js");
    require_text(&place, "imageStoreKey: \"slides_insert_image_extras\"", "image cache key missing");
    forbid_text(&place, "/api/slides/element/update", "insert path must not use EditStyle");
    require_text(&place, "payload.fit = options.fit || \"contain\"", "default fit changed");

    let dialog = suite("slides/modules/11_insert_dialog.js");
    require_text(&dialog, "sl-insert-mini-layout", "miniature markup missing");
    require_text(&dialog, "sl-insert-mini-a", "legacy miniature class missing");
    forbid_text(&dialog, "<iframe", "rendered-slide engine is not shipped");
    forbid_text(&dialog, "<canvas", "rendered-slide engine is not shipped");

    let catalog = suite("slides/modules/10_insert_catalog.js");
    require_text(&actions, "siRemember(item.id)", "insert no longer records recents");
    require_text(&catalog, "siRecentIds().map(siFind)", "recent resolution changed");
}
