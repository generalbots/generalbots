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

    function showAccessDenied(section, statusCode) {
        clear(section);
        section.appendChild(element("h4", "lead-detail-subtitle", t("xrm-provider-timeline-title", "Customer timeline")));
        section.appendChild(element("p", "saas-activity-status is-error",
            statusCode === 401
                ? t("xrm-provider-signin", "Sign in to view the selling-organization timeline.")
                : t("xrm-provider-access-denied", "You do not have access to this selling-organization timeline.")));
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

    function safeLink(entry, key, labelKey, fallback, provider) {
        var href = entry[key];
        if (typeof href !== "string" || href.charAt(0) !== "/" || href.indexOf("//") === 0) return null;
        var path = key === "serviceUrl" ? "/suite/xrm/xrm.html" : "/suite/billing/billing.html";
        if (!provider || !href.startsWith(path + "?")) return null;
        var params = new URLSearchParams(href.slice(path.length + 1));
        if (!provider.provider_org_id || !provider.operating_branch_id ||
            params.get("org_id") !== provider.provider_org_id ||
            params.get("branch_id") !== provider.operating_branch_id) return null;
        for (var name of ["org", "org_id", "branch_id", "view", "document", "document_kind"]) {
            if (params.getAll(name).length > 1) return null;
        }
        if (key === "serviceUrl") {
            if (params.get("view") !== "accounts") return null;
        } else {
            var kind = key === "quoteUrl" ? "quote" : "invoice";
            if (params.get("document_kind") !== kind || !params.get("document") ||
                params.get("view") !== (kind === "quote" ? "quotes" : "invoices")) return null;
        }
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

    function renderEvent(raw, provider) {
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
            safeLink(entry, "quoteUrl", "xrm-provider-open-quote", "Open quote", provider),
            safeLink(entry, "invoiceUrl", "xrm-provider-open-invoice", "Open invoice", provider),
            safeLink(entry, "serviceUrl", "xrm-provider-view-service", "View service", provider)
        ].filter(Boolean).forEach(function (link) { links.appendChild(link); });
        if (links.childNodes.length) item.appendChild(links);
        return item;
    }

    function renderEntries(list, entries, emptyKey, emptyFallback, provider) {
        clear(list);
        if (!entries.length) {
            list.appendChild(element("li", "saas-activity-empty", t(emptyKey, emptyFallback)));
            return;
        }
        entries.forEach(function (raw) { list.appendChild(renderEvent(raw, provider)); });
    }

    function renderTimeline(section, data) {
        var frag = document.createDocumentFragment();
        frag.appendChild(element("h4", "lead-detail-subtitle", t("xrm-provider-timeline-title", "Customer timeline")));
        var list = element("ol", "saas-activity-list");
        renderEntries(list, Array.isArray(data.timeline) ? data.timeline : [], "xrm-provider-empty", "No commercial events recorded yet.", data.selected_provider);
        frag.appendChild(list);
        if (data.incomplete_sync) {
            frag.appendChild(element("p", "saas-activity-status is-error", t("xrm-provider-incomplete", "Synchronization is incomplete. Review the items below.")));
        }
        if (data.incomplete_sync && data.can_retry) {
            var retry = element("button", "btn-secondary saas-activity-retry", t("xrm-provider-retry", "Retry sync"));
            retry.type = "button";
            retry.dataset.action = "provider-sync-retry";
            retry.dataset.provider = data.selected_provider.provider_org_id;
            retry.dataset.customer = data.selected_customer_org_id;
            frag.appendChild(retry);
            var status = element("p", "saas-activity-status");
            status.setAttribute("role", "status");
            status.setAttribute("aria-live", "polite");
            frag.appendChild(status);
        }
        section.replaceChildren(frag);
    }

    function mount(panel, accountId, fields, version) {
        if (!fields || fields.commercial_owner !== "provider") return;
        var body = panel.querySelector(".record-detail-body");
        if (!body) return;
        var section = element("section", "saas-activity");
        section.setAttribute("aria-live", "polite");
        section.setAttribute("aria-busy", "true");
        section.appendChild(element("h4", "lead-detail-subtitle", t("xrm-provider-timeline-title", "Customer timeline")));
        section.appendChild(element("p", "saas-activity-status", t("xrm-provider-loading", "Loading customer timeline…")));
        var activity = body.querySelector(".record-timeline");
        body.insertBefore(section, activity || null);
        var url = "/api/xrm/accounts/" + encodeURIComponent(accountId) + "/saas-activity";
        request(url, { headers: headers(false) }).then(function (response) {
            if (response.status === 401 || response.status === 403) return { accessDenied: response.status };
            if (!response.ok) throw new Error("HTTP " + response.status);
            return response.json();
        }).then(function (data) {
            if (!data || !active(panel, version, accountId) || !section.isConnected) return;
            section.removeAttribute("aria-busy");
            if (data.accessDenied) {
                showAccessDenied(section, data.accessDenied);
                section.dispatchEvent(new CustomEvent("xrm:provider-access-denied", { bubbles: true }));
                return;
            }
            if (!data.selected_provider || !data.selected_provider.provider_org_id || !data.selected_customer_org_id) {
                throw new Error("Missing account relationship");
            }
            renderTimeline(section, data);
        }).catch(function (error) {
            if (!active(panel, version, accountId) || !section.isConnected) return;
            section.removeAttribute("aria-busy");
            clear(section);
            section.appendChild(element("h4", "lead-detail-subtitle", t("xrm-provider-timeline-title", "Customer timeline")));
            var status = element("p", "saas-activity-status is-error", t("xrm-provider-load-error", "Could not load the customer timeline."));
            status.setAttribute("role", "status");
            status.setAttribute("aria-live", "polite");
            section.appendChild(status);
            var retry = element("button", "btn-secondary saas-activity-retry", t("xrm-provider-refresh", "Retry"));
            retry.type = "button";
            retry.dataset.action = "provider-timeline-reload";
            section.appendChild(retry);
            if (window.gbLogError) window.gbLogError(error, "xrm:provider-timeline");
        });
    }

    window.GBXrmTimelineUi = {
        t: t, headers: headers, request: request, element: element, clear: clear,
        timeNode: timeNode, renderEntries: renderEntries, showAccessDenied: showAccessDenied
    };

    if (!window.__xrmProviderTimelineBound) {
        window.__xrmProviderTimelineBound = true;
        document.addEventListener("xrm:record-opened", function (event) {
            var detail = event.detail || {};
            if (detail.entity !== "account" || !detail.panel) return;
            var panel = detail.panel;
            var accountId = String(detail.id || "");
            var version = (versions.get(panel) || 0) + 1;
            versions.set(panel, version);
            var previous = panel.querySelector(".record-detail-body .saas-activity");
            if (previous) previous.remove();
            request("/api/xrm/accounts/" + encodeURIComponent(accountId), { headers: headers(false) })
                .then(function (response) { return response.ok ? response.json() : null; })
                .then(function (account) {
                    if (!account || !active(panel, version, accountId)) return;
                    mount(panel, accountId, account.custom_fields, version);
                })
                .catch(function (error) { if (window.gbLogError) window.gbLogError(error, "xrm:provider-account"); });
        });
        document.addEventListener("click", function (event) {
            var reload = event.target.closest("[data-action='provider-timeline-reload']");
            if (reload) {
                var reloadPanel = reload.closest(".xrm-detail-panel");
                if (reloadPanel && reloadPanel.dataset.entity === "account") {
                    document.dispatchEvent(new CustomEvent("xrm:record-opened", {
                        detail: { entity: "account", id: reloadPanel.dataset.id, panel: reloadPanel }
                    }));
                }
                return;
            }
            var button = event.target.closest("[data-action='provider-sync-retry']");
            if (!button) return;
            var section = button.closest(".saas-activity");
            var panel = button.closest(".xrm-detail-panel");
            var custom = panel && panel.querySelector(".record-detail[data-entity='account']");
            if (!section || !panel || !custom) return;
            var accountId = panel.dataset.id;
            var version = versions.get(panel);
            var status = section.querySelector('[role="status"]');
            if (button.disabled || !status || !button.dataset.provider || !button.dataset.customer) return;
            button.disabled = true;
            status.textContent = "";
            Promise.resolve().then(function () {
                return window.GBModal.prompt(t("xrm-provider-retry-reason-label", "Audit reason"), "");
            }).then(function (value) {
                if (value == null || !button.isConnected || !active(panel, version, accountId)) return null;
                var reason = String(value).trim();
                if (reason.length < 4 || Array.from(reason).length < 4) {
                    status.textContent = t("xrm-provider-retry-reason-required", "Enter a reason of at least 4 characters.");
                    return null;
                }
                return request("/api/xrm/provider-timeline/retry", {
                    method: "POST",
                    headers: headers(true),
                    body: JSON.stringify({
                        provider_org_id: button.dataset.provider,
                        customer_org_id: button.dataset.customer,
                        reason: reason
                    })
                });
            }).then(function (response) {
                if (!response || !button.isConnected || !active(panel, version, accountId)) return;
                if (response.status === 401 || response.status === 403) {
                    clear(section);
                    section.appendChild(status);
                    status.textContent = response.status === 401
                        ? t("xrm-provider-signin", "Sign in to view the selling-organization timeline.")
                        : t("xrm-provider-access-denied", "You do not have access to this selling-organization timeline.");
                    return;
                }
                if (!response.ok) throw new Error("HTTP " + response.status);
                document.dispatchEvent(new CustomEvent("xrm:record-opened", {
                    detail: { entity: "account", id: accountId, panel: panel }
                }));
            }).catch(function (error) {
                status.textContent = t("xrm-provider-retry-failed", "Retry could not be queued. Try again.");
                if (window.gbLogError) window.gbLogError(error, "xrm:provider-retry");
            }).finally(function () { button.disabled = false; });
        });
    }

    if (!window.__xrmProviderPanelScript) {
        window.__xrmProviderPanelScript = true;
        var script = document.createElement("script");
        script.src = "/suite/xrm/xrm-provider-panel.js?v=4";
        script.async = true;
        (document.head || document.documentElement).appendChild(script);
    }
})();
