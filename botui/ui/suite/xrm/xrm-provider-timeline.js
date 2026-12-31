"use strict";

/* #4238 — selling-organization customer timeline for XRM accounts.
   The provider workspace switcher lives in xrm-provider-panel.js and shares
   the helpers exposed on window.GBXrmTimelineUi. */
(function () {
    var versions = new WeakMap();
    var EVENT_KEYS = {
        signup: "xrm-event-signup",
        quote_requested: "xrm-event-quote-requested",
        quote_accepted: "xrm-event-quote-accepted",
        quote_declined: "xrm-event-quote-declined",
        order_created: "xrm-event-order-created",
        payment_settled: "xrm-event-payment-settled",
        payment_failed: "xrm-event-payment-failed",
        renewal_charged: "xrm-event-renewal-charged",
        refunded: "xrm-event-refunded",
        order_cancelled: "xrm-event-order-cancelled",
        provisioning_started: "xrm-event-provisioning-started",
        provisioning_failed: "xrm-event-provisioning-failed",
        subscription_ended: "xrm-event-subscription-ended"
    };
    var STATUS_KEYS = {
        pending: "xrm-provider-status-pending",
        failed: "xrm-provider-status-failed",
        review: "xrm-provider-status-review",
        processed: "xrm-provider-status-processed"
    };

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

    function element(tag, cls, text) {
        var node = document.createElement(tag);
        if (cls) node.className = cls;
        if (text != null) node.textContent = text;
        return node;
    }

    function clear(node) {
        while (node && node.firstChild) node.removeChild(node.firstChild);
    }

    function eventLabel(kind) {
        var key = EVENT_KEYS[kind];
        return key ? t(key, kind) : t("xrm-event-unknown", String(kind || "").replace(/_/g, " "));
    }

    function statusLabel(status) {
        var key = STATUS_KEYS[status];
        return key ? t(key, status) : status;
    }

    function active(panel, version, accountId) {
        return panel.isConnected && panel.classList.contains("open") &&
            panel.dataset.entity === "account" && panel.dataset.id === accountId &&
            versions.get(panel) === version;
    }

    function safeLink(entry, key, labelKey, fallback) {
        var href = entry[key];
        if (typeof href !== "string" || href.charAt(0) !== "/" || href.indexOf("//") === 0) return null;
        var link = element("a", "btn-secondary", t(labelKey, fallback));
        link.href = href;
        link.rel = "noopener";
        return link;
    }

    function timeNode(raw) {
        var time = element("time", "saas-activity-date");
        var value = String(raw || "");
        time.dateTime = value;
        var date = new Date(value);
        time.textContent = Number.isNaN(date.getTime()) ? value
            : (typeof window.gbFormatDateTime === "function" ? window.gbFormatDateTime(date) : date.toLocaleString());
        return time;
    }

    function renderEvent(raw) {
        var entry = window.GBProviderWorkspace.timelineModel(raw);
        var item = element("li", "saas-activity-item");
        item.appendChild(element("strong", "saas-activity-kind", eventLabel(entry.kind)));
        if (entry.status && entry.status !== "processed") {
            item.appendChild(element("span", "saas-activity-badge is-" + entry.status, statusLabel(entry.status)));
        }
        if (entry.customerName) item.appendChild(element("span", "saas-activity-customer", entry.customerName));
        if (entry.occurredAt) item.appendChild(timeNode(entry.occurredAt));
        if (entry.offerRevision) {
            item.appendChild(element("span", "saas-activity-offer",
                t("xrm-provider-offer-revision", "Offer revision") + ": " + entry.offerRevision));
        }
        if (entry.source) {
            item.appendChild(element("span", "saas-activity-source",
                t("xrm-provider-event-source", "Source") + ": " + entry.source));
        }
        if (entry.amount !== null) {
            item.appendChild(element("span", "saas-activity-amount", entry.amount + (entry.currency ? " " + entry.currency : "")));
        }
        var ownerText = entry.ownerEmail || entry.ownerLabel || t("xrm-provider-unassigned", "Unassigned");
        item.appendChild(element("span", "saas-activity-owner", t("xrm-provider-owner-label", "Owner") + ": " + ownerText));
        var links = element("div", "saas-activity-links");
        [
            safeLink(entry, "quoteUrl", "xrm-provider-open-quote", "Open quote"),
            safeLink(entry, "invoiceUrl", "xrm-provider-open-invoice", "Open invoice"),
            safeLink(entry, "serviceUrl", "xrm-provider-view-service", "View service")
        ].filter(Boolean).forEach(function (link) { links.appendChild(link); });
        if (links.childNodes.length) item.appendChild(links);
        return item;
    }

    function renderEntries(list, entries, emptyKey, emptyFallback) {
        clear(list);
        if (!entries.length) {
            list.appendChild(element("li", "saas-activity-empty", t(emptyKey, emptyFallback)));
            return;
        }
        entries.forEach(function (raw) { list.appendChild(renderEvent(raw)); });
    }

    function renderTimeline(section, data) {
        var frag = document.createDocumentFragment();
        frag.appendChild(element("h4", "lead-detail-subtitle", t("xrm-provider-timeline-title", "Customer timeline")));
        var list = element("ol", "saas-activity-list");
        renderEntries(list, Array.isArray(data.timeline) ? data.timeline : [], "xrm-provider-empty", "No commercial events recorded yet.");
        frag.appendChild(list);
        if (data.incomplete_sync) {
            frag.appendChild(element("p", "saas-activity-status is-error", t("xrm-provider-incomplete", "Synchronization is incomplete. Review the items below.")));
        }
        if (data.incomplete_sync && data.can_retry) {
            var retry = element("button", "btn-secondary saas-activity-retry", t("xrm-provider-retry", "Retry sync"));
            retry.type = "button";
            retry.dataset.action = "provider-sync-retry";
            frag.appendChild(retry);
        }
        section.replaceChildren(frag);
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
        section.appendChild(element("h4", "lead-detail-subtitle", t("xrm-provider-timeline-title", "Customer timeline")));
        section.appendChild(element("p", "saas-activity-status", t("xrm-provider-loading", "Loading customer timeline…")));
        var activity = body.querySelector(".record-timeline");
        body.insertBefore(section, activity || null);
        var url = "/api/xrm/provider-timeline?provider=" + encodeURIComponent(providerId) +
            "&customer=" + encodeURIComponent(customerId);
        request(url, { headers: headers(false) }).then(function (response) {
            if (response.status === 401 || response.status === 403) return { accessDenied: response.status };
            if (!response.ok) throw new Error("HTTP " + response.status);
            return response.json();
        }).then(function (data) {
            if (!data || !active(panel, version, accountId) || !section.isConnected) return;
            section.removeAttribute("aria-busy");
            if (data.accessDenied) {
                clear(section);
                section.appendChild(element("h4", "lead-detail-subtitle", t("xrm-provider-timeline-title", "Customer timeline")));
                section.appendChild(element("p", "saas-activity-status is-error",
                    data.accessDenied === 401
                        ? t("xrm-provider-signin", "Sign in to view the selling-organization timeline.")
                        : t("xrm-provider-access-denied", "You do not have access to this selling-organization timeline.")));
                return;
            }
            renderTimeline(section, data);
        }).catch(function (error) {
            if (!active(panel, version, accountId) || !section.isConnected) return;
            section.removeAttribute("aria-busy");
            clear(section);
            section.appendChild(element("h4", "lead-detail-subtitle", t("xrm-provider-timeline-title", "Customer timeline")));
            section.appendChild(element("p", "saas-activity-status is-error", t("xrm-provider-load-error", "Could not load the customer timeline. Try again.")));
            if (window.gbLogError) window.gbLogError(error, "xrm:provider-timeline");
        });
    }

    window.GBXrmTimelineUi = {
        t: t, headers: headers, request: request, element: element, clear: clear,
        timeNode: timeNode, renderEntries: renderEntries
    };

    if (!window.__xrmProviderTimelineBound) {
        window.__xrmProviderTimelineBound = true;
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
                    return request("/api/xrm/provider-timeline/retry", {
                        method: "POST",
                        headers: headers(true),
                        body: JSON.stringify({
                            provider_org_id: fields.provider_org_id || "",
                            customer_org_id: fields.customer_org_id || "",
                            reason: reason
                        })
                    });
                });
            }).then(function (response) {
                if (!response || !response.ok || !active(panel, version, accountId)) return;
                document.dispatchEvent(new CustomEvent("xrm:record-opened", {
                    detail: { entity: "account", id: accountId, panel: panel }
                }));
            }).catch(function (error) {
                if (window.gbLogError) window.gbLogError(error, "xrm:provider-retry");
            });
        });
    }

    if (!window.__xrmProviderPanelScript) {
        window.__xrmProviderPanelScript = true;
        var script = document.createElement("script");
        script.src = "/suite/xrm/xrm-provider-panel.js?v=1";
        script.async = true;
        (document.head || document.documentElement).appendChild(script);
    }
})();
