"use strict";

/*
 * #3376 — Campaigns tab state + the Message Templates host.
 *
 * The tab lives in the URL (?tab=templates), in localStorage and in the
 * window-manager deep-link params, so a reload or a saved /templates link
 * lands on the same tab (and the same template).
 */
(function (window, document) {
    var TAB_KEY = "gb-campaigns-tab";
    var DRAFT_KEY = "gb-campaigns-template-draft";
    var VIEWS = ["all", "lists", "templates"];
    var instance = null;
    var draftMemory = null;

    function t(key, fallback, params) {
        var text = typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
        if (!params) return text;
        return Object.keys(params).reduce(function (out, name) {
            return out.split("{" + name + "}").join(String(params[name]));
        }, text);
    }

    function params() {
        var search;
        try { search = new URLSearchParams(window.location.search || ""); } catch (e) { search = null; }
        var app = window.__gbAppParams__ || {};
        function pick(name) {
            return (search && search.get(name)) || app[name] || "";
        }
        return {
            tab: pick("tab") || pick("view") || String(window.location.hash || "").replace(/^#/, ""),
            template: pick("template") || pick("template_id") || pick("id"),
            mode: pick("mode"),
        };
    }

    function storedTab() {
        try { return localStorage.getItem(TAB_KEY) || ""; } catch (e) { return ""; }
    }

    function saveTab(view) {
        try { localStorage.setItem(TAB_KEY, view); } catch (e) { /* private mode */ }
    }

    /* #3614 — remember the template selection, its unsaved fields and the
       campaign that sent the person back. Session storage keeps it across a
       view/window reopen without inventing a server-side draft. */
    function storedDraft() {
        if (draftMemory) return draftMemory;
        try {
            var raw = window.sessionStorage && window.sessionStorage.getItem(DRAFT_KEY);
            if (raw) return JSON.parse(raw);
        } catch (e) { /* private mode or malformed */ }
        return null;
    }

    function rememberDraft(snapshot) {
        if (!snapshot) return null;
        draftMemory = snapshot;
        try {
            if (window.sessionStorage) window.sessionStorage.setItem(DRAFT_KEY, JSON.stringify(snapshot));
        } catch (e) { /* private mode */ }
        return snapshot;
    }

    function clearDraft() {
        draftMemory = null;
        try {
            if (window.sessionStorage) window.sessionStorage.removeItem(DRAFT_KEY);
        } catch (e) { /* private mode */ }
    }

    function syncUrl(view, templateId, mode) {
        var path = String(window.location.pathname || "");
        if (path !== "/campaigns" && path !== "/campaigns/") return;
        var query = "?tab=" + encodeURIComponent(view);
        if (templateId) query += "&template=" + encodeURIComponent(templateId);
        if (mode) query += "&mode=" + encodeURIComponent(mode);
        try { window.history.replaceState(null, "", path + query); } catch (e) { /* ignore */ }
    }

    function appRoot() {
        return document.querySelector('[data-gb-app="campaigns"]');
    }

    function viewElement(view) {
        var id = view === "all" ? "campaigns-view" : view + "-view";
        return document.getElementById(id) || null;
    }

    function tabs() {
        var root = appRoot();
        if (!root) return [];
        return Array.prototype.slice.call(root.querySelectorAll(".xrm-tab[data-view]"));
    }

    function current() {
        var active = tabs().filter(function (tab) { return tab.classList.contains("active"); })[0];
        return active ? active.dataset.view : "all";
    }

    function waitForCore(callback) {
        var attempts = 0;
        (function tick() {
            if (window.GBTemplates && typeof window.GBTemplates.mount === "function") {
                callback();
                return;
            }
            attempts += 1;
            if (attempts > 100) return;
            window.setTimeout(tick, 50);
        })();
    }

    function useTemplate(row) {
        if (!row || typeof window.showCampaignModal !== "function") return;
        window.showCampaignModal();
        var channelMap = { email: "email", whatsapp: "whatsapp", social: "instagram", bot: "multi", notification: "multi" };
        var channel = channelMap[String(row.channel || "email")] || "multi";
        var select = document.getElementById("campaign-channel");
        if (select) {
            select.value = channel;
            select.dispatchEvent(new Event("change", { bubbles: true }));
        }
        var name = document.getElementById("campaign-name");
        if (name && !name.value) name.value = row.name || "";
        var subject = document.getElementById("campaign-subject");
        if (subject) subject.value = row.subject || "";
        if (window.CampStudio && window.CampStudio.editor && typeof window.CampStudio.editor.setContent === "function") {
            window.CampStudio.editor.setContent(row.body || "");
        }
        if (window.CampStudio && window.CampStudio.state) {
            window.CampStudio.state.templateId = row.id || row.template_id || null;
        }
        if (window.CampStudio && window.CampStudio.events) {
            window.CampStudio.events.emit("content-changed", row.body || "");
        }
        if (name && !name.value) name.focus();
    }

    function mountTemplates(host) {
        if (!host) return null;
        if (instance) return instance;
        if (!window.GBTemplates || typeof window.GBTemplates.mount !== "function") return null;
        instance = window.GBTemplates.mount({
            root: host,
            context: "campaigns",
            onUse: useTemplate,
            onSuspend: rememberDraft,
            onSaved: clearDraft,
            onBackToCampaign: function (row, snapshot) {
                if (snapshot) rememberDraft(snapshot);
                var id = row && (row.campaign_id || row.id);
                activate("all", {
                    persist: true,
                    loadMonitor: true,
                    focusCampaign: id,
                    focusRevision: row && (row.pinned_version || row.pinnedVersion),
                    focusName: row && row.name,
                });
            },
        });
        return instance;
    }

    function captureTemplateDraft() {
        if (instance && typeof instance.suspend === "function") {
            var snapshot = instance.suspend();
            if (snapshot) return rememberDraft(snapshot);
        }
        return storedDraft();
    }

    function restoreTemplateDraft(mounted) {
        if (!mounted || typeof mounted.resumeDraft !== "function") return null;
        // Clicking the already-active Templates tab must not replace fields the
        // person is editing with an older snapshot.
        if (typeof mounted.isEditing === "function" && mounted.isEditing()) return null;
        var snapshot = storedDraft();
        if (!snapshot) return null;
        return mounted.resumeDraft(snapshot) ? snapshot : null;
    }

    function focusCampaignRow(id, revision, name) {
        var root = appRoot();
        var status = document.getElementById("campaigns-status");
        if (!id || !root) return;
        // A channel filter must not hide the campaign being returned to.
        if (window.CampStudio && window.CampStudio.state && window.CampStudio.state.monitorFilter !== "all") {
            window.CampStudio.state.monitorFilter = "all";
            Array.prototype.forEach.call(document.querySelectorAll("[data-monitor-filter]"), function (chip) {
                var on = chip.getAttribute("data-monitor-filter") === "all";
                chip.classList.toggle("active", on);
                chip.setAttribute("aria-pressed", on ? "true" : "false");
            });
            if (window.CampStudio.monitor && typeof window.CampStudio.monitor.render === "function") {
                window.CampStudio.monitor.render();
            }
        }
        var encoded = encodeURIComponent(String(id));
        var attempts = 0;
        (function tick() {
            var row = root.querySelector('#studio-monitor-body tr[data-id="' + encoded + '"]');
            if (row) {
                row.classList.add("is-return-target");
                row.tabIndex = -1;
                if (typeof row.focus === "function") row.focus();
                if (typeof row.scrollIntoView === "function") row.scrollIntoView({ block: "center" });
                if (status) {
                    var text = t("campaigns-template-draft-kept",
                        "Back to {campaign}. Your template draft is kept.",
                        { campaign: name || String(id) });
                    if (revision) {
                        text += " · " + t("templates-revision", "Revision {revision}", { revision: revision });
                    }
                    status.textContent = text;
                }
                return;
            }
            attempts += 1;
            if (attempts > 100) return;
            window.setTimeout(tick, 50);
        })();
    }

    function activate(view, options) {
        var opts = options || {};
        if (VIEWS.indexOf(view) === -1) view = "all";
        if (current() === "templates" && view !== "templates") captureTemplateDraft();
        tabs().forEach(function (tab) {
            var on = tab.dataset.view === view;
            tab.classList.toggle("active", on);
            tab.setAttribute("aria-selected", on ? "true" : "false");
        });
        VIEWS.forEach(function (name) {
            var node = viewElement(name);
            if (node) node.classList.toggle("active", name === view);
        });

        var monitorLoad = null;
        if (view === "templates") {
            var host = document.getElementById("campaigns-templates-host");
            waitForCore(function () {
                var mounted = mountTemplates(host);
                if (!mounted) return;
                mounted.ready.then(function () {
                    if (opts.template) {
                        mounted.openTemplate(opts.template, opts.mode || "edit");
                        return;
                    }
                    var restored = restoreTemplateDraft(mounted);
                    if (restored) {
                        var status = document.getElementById("campaigns-status");
                        if (status) {
                            status.textContent = t(
                                "campaigns-template-draft-restored",
                                "Restored your unsaved template draft for {template}.",
                                { template: (restored.template && restored.template.name) || "" }
                            );
                        }
                    }
                });
            });
        } else if (view === "all" && window.CampStudio && opts.loadMonitor) {
            monitorLoad = window.CampStudio.monitor.load();
        }

        if (opts.persist) {
            saveTab(view);
            syncUrl(view, opts.template || "", opts.mode || "");
        }

        if (view === "all" && opts.focusCampaign) {
            var focus = function () {
                focusCampaignRow(opts.focusCampaign, opts.focusRevision, opts.focusName);
            };
            // Let a monitor refresh repaint before focusing so the return does
            // not land on a row the reload is about to replace.
            if (monitorLoad && typeof monitorLoad.then === "function") monitorLoad.then(focus, focus);
            else focus();
        }
    }

    function init() {
        var fromUrl = params();
        var initial = VIEWS.indexOf(fromUrl.tab) !== -1 ? fromUrl.tab : storedTab();
        if (VIEWS.indexOf(initial) === -1) initial = "all";

        tabs().forEach(function (tab) {
            tab.setAttribute("aria-selected", tab.dataset.view === initial ? "true" : "false");
            tab.addEventListener("click", function () {
                activate(tab.dataset.view, { persist: true, loadMonitor: true });
            });
        });

        activate(initial, {
            persist: true,
            template: fromUrl.template,
            mode: fromUrl.mode,
            loadMonitor: false,
        });

        document.addEventListener("gb:deep-link", function (event) {
            var detail = event && event.detail ? event.detail : {};
            var appId = String(detail.appId || "");
            if (appId !== "campaigns" && appId.indexOf("campaigns-") !== 0) return;
            var next = detail.params || {};
            var view = next.tab || next.view;
            if (!view) return;
            activate(view, {
                persist: true,
                template: next.template || next.template_id || next.id,
                mode: next.mode,
                loadMonitor: false,
            });
        });
    }

    window.GBCampaignsTabs = {
        activate: activate,
        current: current,
        rememberDraft: rememberDraft,
        draft: storedDraft,
        clearDraft: clearDraft,
        focusCampaignRow: focusCampaignRow,
    };

    if (document.readyState === "loading") {
        document.addEventListener("DOMContentLoaded", init);
    } else {
        init();
    }
})(window, document);
