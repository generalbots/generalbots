"use strict";

(function () {
    if (window.__xrmProviderTimelineBound) return;
    window.__xrmProviderTimelineBound = true;
    var versions = new WeakMap();

    function t(key, fallback) {
        return typeof window.gbT === "function" ? (window.gbT(key, fallback) || fallback) : fallback;
    }

    function headers(json) {
        return typeof window.authHeaders === "function"
            ? window.authHeaders(json ? { "Content-Type": "application/json" } : {})
            : (json ? { "Content-Type": "application/json" } : {});
    }

    function request(url, options) {
        var fetcher = window.GBSession && window.GBSession.fetch
            ? window.GBSession.fetch.bind(window.GBSession)
            : window.fetch.bind(window);
        return fetcher(url, options || {});
    }

    function active(panel, version, accountId) {
        return panel.isConnected && panel.classList.contains("open") &&
            panel.dataset.entity === "account" && panel.dataset.id === accountId &&
            versions.get(panel) === version;
    }

    function element(tag, cls, text) {
        var node = document.createElement(tag);
        if (cls) node.className = cls;
        if (text != null) node.textContent = text;
        return node;
    }

    function linkFor(entry, key, labelKey, fallback) {
        var href = entry[key];
        if (typeof href !== "string" || href.charAt(0) !== "/" || href.indexOf("//") === 0) return null;
        var link = element("a", "btn-secondary", t(labelKey, fallback));
        link.href = href;
        link.rel = "noopener";
        return link;
    }

    function renderTimeline(section, data) {
        var list = element("ol", "saas-activity-list");
        var entries = Array.isArray(data.timeline) ? data.timeline : [];
        if (!entries.length) list.appendChild(element("li", "saas-activity-empty", t("xrm-activity-empty", "No activities recorded yet")));
        entries.forEach(function (raw) {
            var entry = window.GBProviderWorkspace.timelineModel(raw);
            var item = element("li", "saas-activity-item");
            var heading = element("strong", "saas-activity-kind", entry.kind);
            item.appendChild(heading);
            if (entry.occurredAt) {
                var date = new Date(entry.occurredAt);
                var label = Number.isNaN(date.getTime()) ? entry.occurredAt
                    : (typeof window.gbFormatDateTime === "function" ? window.gbFormatDateTime(date) : date.toLocaleString());
                item.appendChild(element("time", "saas-activity-date", label));
            }
            if (entry.amount !== null) {
                item.appendChild(element("span", "saas-activity-amount", entry.amount + (entry.currency ? " " + entry.currency : "")));
            }
            var links = element("div", "saas-activity-links");
            [
                linkFor(entry, "quoteUrl", "billing-quote", "Quote"),
                linkFor(entry, "invoiceUrl", "billing-invoice", "Invoice"),
                linkFor(entry, "serviceUrl", "action-view", "View")
            ].filter(Boolean).forEach(function (link) { links.appendChild(link); });
            if (links.childNodes.length) item.appendChild(links);
            list.appendChild(item);
        });
        section.replaceChildren(list);
        if (data.incomplete_sync && data.can_retry) {
            var retry = element("button", "btn-secondary saas-activity-retry", t("xrm-rel-retry", "Retry"));
            retry.type = "button";
            retry.dataset.action = "provider-sync-retry";
            section.appendChild(retry);
        }
    }

    function mount(panel, accountId, custom) {
        var fields = custom && typeof custom === "object" ? custom : {};
        if (fields.commercial_owner !== "provider" || !fields.provider_org_id || !fields.customer_org_id) return;
        var providerId = String(fields.provider_org_id);
        var customerId = String(fields.customer_org_id);
        var uuid = /^[0-9a-f]{8}-[0-9a-f]{4}-[1-8][0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/i;
        if (!uuid.test(providerId) || !uuid.test(customerId)) return;
        var version = (versions.get(panel) || 0) + 1;
        versions.set(panel, version);
        var body = panel.querySelector(".record-detail-body");
        if (!body) return;
        var old = body.querySelector(".saas-activity");
        if (old) old.remove();
        var section = element("section", "saas-activity");
        section.setAttribute("aria-live", "polite");
        section.setAttribute("aria-busy", "true");
        section.appendChild(element("h4", "lead-detail-subtitle", t("xrm-activity-timeline", "Activity timeline")));
        section.appendChild(element("p", "saas-activity-status", t("xrm-loading", "Loading…")));
        var activity = body.querySelector(".record-timeline");
        body.insertBefore(section, activity || null);
        var url = "/api/cloud/provider/workspaces/" + encodeURIComponent(providerId) +
            "/customers/" + encodeURIComponent(customerId) + "/timeline";
        request(url, { headers: headers(false) }).then(function (response) {
            if (response.status === 401 || response.status === 403) return null;
            if (!response.ok) throw new Error("HTTP " + response.status);
            return response.json();
        }).then(function (data) {
            if (!data || !active(panel, version, accountId) || !section.isConnected) return;
            section.removeAttribute("aria-busy");
            renderTimeline(section, data);
        }).catch(function (error) {
            if (!active(panel, version, accountId) || !section.isConnected) return;
            section.removeAttribute("aria-busy");
            section.replaceChildren(element("h4", "lead-detail-subtitle", t("xrm-activity-timeline", "Activity timeline")));
            section.appendChild(element("p", "saas-activity-status is-error", t("xrm-stage-request-failed", "The request did not reach the server. Check your connection and try again.")));
            if (window.gbLogError) window.gbLogError(error, "xrm:provider-timeline");
        });
    }

    document.addEventListener("xrm:record-opened", function (event) {
        var detail = event.detail || {};
        if (detail.entity !== "account" || !detail.panel) return;
        var panel = detail.panel;
        var accountId = String(detail.id || "");
        request("/api/xrm/accounts/" + encodeURIComponent(accountId), { headers: headers(false) })
            .then(function (response) { return response.ok ? response.json() : null; })
            .then(function (account) {
                if (!account || !active(panel, versions.get(panel), accountId)) return;
                mount(panel, accountId, account.custom_fields);
            })
            .catch(function (error) { if (window.gbLogError) window.gbLogError(error, "xrm:provider-account"); });
    });

    document.addEventListener("click", function (event) {
        var button = event.target.closest("[data-action='provider-sync-retry']");
        if (!button) return;
        var section = button.closest(".saas-activity");
        var panel = button.closest(".xrm-detail-panel");
        var custom = panel && panel.querySelector(".record-detail[data-entity='account']");
        if (!section || !panel || !custom) return;
        var accountId = panel.dataset.id;
        var version = versions.get(panel);
        var fieldsRequest = request("/api/xrm/accounts/" + encodeURIComponent(accountId), { headers: headers(false) });
        var reasonRequest = window.GBModal && typeof window.GBModal.prompt === "function"
            ? window.GBModal.prompt(t("xrm-activity-placeholder", "What happened?"), "")
            : Promise.resolve("");
        Promise.all([fieldsRequest, reasonRequest]).then(function (values) {
            var response = values[0];
            var reason = String(values[1] || "").trim();
            if (!response.ok || reason.length < 4 || !active(panel, version, accountId)) return null;
            return response.json().then(function (account) {
                var fields = account && account.custom_fields || {};
                var url = "/api/cloud/provider/workspaces/" + encodeURIComponent(fields.provider_org_id || "") +
                    "/customers/" + encodeURIComponent(fields.customer_org_id || "") + "/retry";
                return request(url, { method: "POST", headers: headers(true), body: JSON.stringify({ reason: reason }) });
            });
        }).then(function (response) {
            if (!response || !response.ok || !active(panel, version, accountId)) return;
            var detail = { entity: "account", id: accountId, panel: panel };
            document.dispatchEvent(new CustomEvent("xrm:record-opened", { detail: detail }));
        }).catch(function (error) {
            if (window.gbLogError) window.gbLogError(error, "xrm:provider-retry");
        });
    });
})();
