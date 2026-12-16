"use strict";

/*
 * #3376 — shared Message Templates UI.
 *
 * Campaigns hosts this module in its existing Templates tab and the
 * standalone /templates route only forwards to that tab, so there is one
 * editor for the `marketing_templates` catalog (the same /api/xrm/templates
 * rows the old app used): id, name, channel, subject, body and ai_prompt.
 */
(function (window, document) {
    if (window.GBTemplates) return;

    var instances = 0;
    var CHANNELS = ["email", "whatsapp", "social", "bot", "notification"];
    var VARIABLES = ["contact.name", "contact.email", "company", "date", "bot.name", "user.name"];
    var FILTERS = ["all"].concat(CHANNELS);

    function t(key, fallback, params) {
        var text = typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
        if (!params) return text;
        return Object.keys(params).reduce(function (out, name) {
            return out.split("{" + name + "}").join(String(params[name]));
        }, text);
    }

    function esc(value) {
        var node = document.createElement("div");
        node.textContent = value == null ? "" : String(value);
        return node.innerHTML;
    }

    function request(path, options) {
        if (typeof window.apiFetch === "function") return window.apiFetch(path, options);
        var init = Object.assign({ credentials: "same-origin" }, options || {});
        init.headers = Object.assign({ "Content-Type": "application/json" }, init.headers || {});
        return fetch(path, init).then(function (response) {
            if (!response.ok) throw new Error("HTTP " + response.status);
            return response.status === 204 ? null : response.json();
        });
    }

    function renderBody(body, sample) {
        var rendered = String(body || "");
        if (sample) {
            rendered = rendered
                .replace(/\{\{contact\.name\}\}/g, "John Doe")
                .replace(/\{\{contact\.email\}\}/g, "john@example.com")
                .replace(/\{\{company\}\}/g, "Acme Corp")
                .replace(/\{\{date\}\}/g, new Date().toLocaleDateString())
                .replace(/\{\{bot\.name\}\}/g, "Support Bot")
                .replace(/\{\{user\.name\}\}/g, "Admin User");
        }
        return rendered.replace(/\{\{[^}]+\}\}/g, t("templates-unknown-variable", "[variable]"));
    }

    function mount(options) {
        var opts = options || {};
        var root = opts.root;
        if (!root) return null;
        if (root.__gbTemplatesInstance) return root.__gbTemplatesInstance;

        instances += 1;
        var prefix = "gb-tpl-" + instances;
        var state = { all: [], filter: "all", query: "", loaded: false, editingId: null };
        var listEl = null;
        var searchEl = null;
        var editor = null;

        function el(tag, className, text) {
            var node = document.createElement(tag);
            if (className) node.className = className;
            if (text != null) node.textContent = text;
            return node;
        }

        function notice(text, withRetry) {
            var box = el("div", "templates-notice");
            box.setAttribute("role", "status");
            box.setAttribute("aria-live", "polite");
            box.appendChild(el("p", null, text));
            if (withRetry) {
                var retry = el("button", "btn-secondary", t("action-retry", "Retry"));
                retry.type = "button";
                retry.addEventListener("click", function () { load(); });
                box.appendChild(retry);
            }
            listEl.textContent = "";
            listEl.appendChild(box);
        }

        function buildToolbar() {
            var bar = el("div", "tpl-toolbar");
            bar.setAttribute("role", "toolbar");
            bar.setAttribute("aria-label", t("templates-title", "Message Templates"));

            var filters = el("div", "tpl-filters");
            filters.setAttribute("role", "tablist");
            FILTERS.forEach(function (channel) {
                var chip = el("button", "tpl-tab" + (channel === state.filter ? " active" : ""));
                chip.type = "button";
                chip.dataset.channel = channel;
                chip.textContent = channel === "all"
                    ? t("label-all", "All")
                    : t("templates-channel-" + channel, channel);
                chip.setAttribute("role", "tab");
                chip.setAttribute("aria-selected", channel === state.filter ? "true" : "false");
                chip.addEventListener("click", function () {
                    state.filter = channel;
                    bar.querySelectorAll(".tpl-tab").forEach(function (tab) {
                        var on = tab.dataset.channel === channel;
                        tab.classList.toggle("active", on);
                        tab.setAttribute("aria-selected", on ? "true" : "false");
                    });
                    renderList();
                });
                filters.appendChild(chip);
            });
            bar.appendChild(filters);

            var actions = el("div", "tpl-actions");
            var searchWrap = el("label", "tpl-search");
            var search = el("input");
            search.type = "search";
            search.placeholder = t("templates-search-placeholder", "Search templates...");
            search.setAttribute("aria-label", t("templates-search-placeholder", "Search templates..."));
            search.addEventListener("input", function () {
                state.query = this.value.toLowerCase();
                renderList();
            });
            searchEl = search;
            searchWrap.appendChild(search);
            actions.appendChild(searchWrap);

            var exportBtn = el("button", "btn-secondary", t("action-export", "Export"));
            exportBtn.type = "button";
            exportBtn.addEventListener("click", function () { if (editor) editor.exportAll(); });
            actions.appendChild(exportBtn);

            var importBtn = el("button", "btn-secondary", t("action-import", "Import"));
            importBtn.type = "button";
            importBtn.addEventListener("click", function () { if (editor) editor.importFile(); });
            actions.appendChild(importBtn);

            var newBtn = el("button", "btn-primary", t("templates-new", "New Template"));
            newBtn.type = "button";
            newBtn.addEventListener("click", function () { if (editor) editor.open(null); });
            actions.appendChild(newBtn);
            bar.appendChild(actions);
            return bar;
        }

        function filtered() {
            var rows = state.all;
            if (state.filter !== "all") {
                rows = rows.filter(function (row) { return String(row.channel || "email") === state.filter; });
            }
            if (state.query) {
                rows = rows.filter(function (row) {
                    return String(row.name || "").toLowerCase().indexOf(state.query) >= 0 ||
                        String(row.body || "").toLowerCase().indexOf(state.query) >= 0;
                });
            }
            return rows;
        }

        function card(row) {
            var node = el("div", "template-card");
            node.tabIndex = 0;
            node.setAttribute("role", "button");
            node.setAttribute("aria-label", t("sources-template-preview", "Preview"));
            node.addEventListener("click", function () { if (editor) editor.preview(row); });
            node.addEventListener("keydown", function (event) {
                if (event.key === "Enter" || event.key === " ") {
                    event.preventDefault();
                    if (editor) editor.preview(row);
                }
            });

            var head = el("div", "template-card-header");
            head.appendChild(el("h3", "template-card-title", row.name || t("templates-unnamed", "Unnamed")));
            head.appendChild(el("span", "template-channel " + (row.channel || "email"), row.channel || "email"));
            node.appendChild(head);
            node.appendChild(el("div", "template-preview", String(row.body || "").substring(0, 120)));

            var actions = el("div", "template-card-actions");
            actions.addEventListener("click", function (event) { event.stopPropagation(); });
            [
                [t("action-edit", "Edit"), function () { if (editor) editor.open(row); }],
                [t("action-duplicate", "Duplicate"), function () { if (editor) editor.duplicate(row); }],
                [t("sources-template-preview", "Preview"), function () { if (editor) editor.preview(row); }],
                [t("action-delete", "Delete"), function () { if (editor) editor.remove(row); }, "tpl-danger"],
            ].forEach(function (pair) {
                var button = el("button", pair[2] || null, pair[0]);
                button.type = "button";
                button.addEventListener("click", pair[1]);
                actions.appendChild(button);
            });
            if (typeof opts.onUse === "function") {
                var use = el("button", "tpl-use", t("templates-use-in-campaign", "Use in campaign"));
                use.type = "button";
                use.addEventListener("click", function () { opts.onUse(row); });
                actions.appendChild(use);
            }
            node.appendChild(actions);
            return node;
        }

        function renderList() {
            if (!listEl || !state.loaded) return;
            var rows = filtered();
            if (!rows.length) {
                notice(state.all.length
                    ? t("templates-no-match", "No templates match this filter or search.") +
                      " " + t("templates-clear-search-hint", "Clear the search or pick another channel.")
                    : t("templates-empty-catalog", "No message templates yet — create your first one."),
                    false);
                return;
            }
            listEl.textContent = "";
            rows.forEach(function (row) { listEl.appendChild(card(row)); });
        }

        function load() {
            if (!state.loaded) {
                notice(t("templates-loading", "Loading templates…"), false);
            }
            return request("/api/xrm/templates").then(function (rows) {
                if (!Array.isArray(rows)) throw new Error("malformed response");
                state.all = rows;
                state.loaded = true;
                renderList();
                return rows;
            }).catch(function (error) {
                state.loaded = false;
                notice(t("templates-load-failed", "Could not load message templates. Check your connection and try again.") +
                    (error && error.message ? " (" + error.message + ")" : ""), true);
                return [];
            });
        }

        root.textContent = "";
        root.appendChild(buildToolbar());
        listEl = el("div", "templates-grid");
        root.appendChild(listEl);

        var editorDeps = null;
        function buildEditor() {
            if (editor) return editor;
            editorDeps = {
                t: t,
                esc: esc,
                root: root,
                prefix: prefix,
                channels: CHANNELS,
                variables: VARIABLES,
                state: state,
                renderBody: renderBody,
                request: request,
                reload: load,
                notify: notice,
                onSuspend: opts.onSuspend,
                onSaved: opts.onSaved,
                onBackToCampaign: opts.onBackToCampaign,
            };
            editor = window.GBTemplatesEditor.create(editorDeps);
            return editor;
        }
        if (window.GBTemplatesEditor) buildEditor();
        else {
            var attempts = 0;
            (function waitEditor() {
                if (window.GBTemplatesEditor) { buildEditor(); load(); return; }
                attempts += 1;
                if (attempts > 100) return;
                window.setTimeout(waitEditor, 50);
            })();
        }

        var ready = window.GBTemplatesEditor ? load() : Promise.resolve([]);
        var instance = {
            root: root,
            ready: ready,
            reload: load,
            openTemplate: function (id, mode) {
                if (!id || !editor) return null;
                var row = state.all.filter(function (item) {
                    return String(item.id || item.template_id) === String(id);
                })[0];
                if (!row) return null;
                if (mode === "preview") editor.preview(row);
                else editor.open(row);
                return row;
            },
            focusSearch: function () { if (searchEl) searchEl.focus(); },
            resumeDraft: function (snapshot) {
                return editor && typeof editor.resume === "function" ? editor.resume(snapshot) : false;
            },
            suspend: function () {
                return editor && typeof editor.suspend === "function" ? editor.suspend() : null;
            },
            isEditing: function () {
                return editor && typeof editor.isOpen === "function" ? editor.isOpen() : false;
            },
            editor: function () { return editor; },
        };
        root.__gbTemplatesInstance = instance;
        return instance;
    }

    window.GBTemplates = { mount: mount, renderBody: renderBody, channels: CHANNELS.slice() };
})(window, document);
