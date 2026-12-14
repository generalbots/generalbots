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
    var VIEWS = ["all", "lists", "templates"];
    var instance = null;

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
        });
        return instance;
    }

    function activate(view, options) {
        var opts = options || {};
        if (VIEWS.indexOf(view) === -1) view = "all";
        tabs().forEach(function (tab) {
            var on = tab.dataset.view === view;
            tab.classList.toggle("active", on);
            tab.setAttribute("aria-selected", on ? "true" : "false");
        });
        VIEWS.forEach(function (name) {
            var node = viewElement(name);
            if (node) node.classList.toggle("active", name === view);
        });

        if (view === "templates") {
            var host = document.getElementById("campaigns-templates-host");
            waitForCore(function () {
                var mounted = mountTemplates(host);
                if (mounted && opts.template) {
                    mounted.ready.then(function () {
                        mounted.openTemplate(opts.template, opts.mode || "edit");
                    });
                }
            });
        } else if (view === "all" && window.CampStudio && opts.loadMonitor) {
            window.CampStudio.monitor.load();
        }

        if (opts.persist) {
            saveTab(view);
            syncUrl(view, opts.template || "", opts.mode || "");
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
        current: function () {
            var active = tabs().filter(function (tab) { return tab.classList.contains("active"); })[0];
            return active ? active.dataset.view : "all";
        },
    };

    if (document.readyState === "loading") {
        document.addEventListener("DOMContentLoaded", init);
    } else {
        init();
    }
})(window, document);
