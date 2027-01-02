"use strict";

/* #4238 — selling-organization switcher and customer timeline mounted in XRM.
   Shared safe DOM helpers come from xrm-provider-timeline.js. */
(function () {
    if (window.__xrmProviderPanelLoaded || !window.GBXrmTimelineUi) return;
    window.__xrmProviderPanelLoaded = true;
    var ui = window.GBXrmTimelineUi;
    var t = ui.t;
    var element = ui.element;
    var clear = ui.clear;
    var uidCounter = 0;

    function setPanelVisible(panel, visible) {
        panel.hidden = !visible;
        var root = panel.parentNode;
        if (root && root.classList) root.classList.toggle("xrm-has-provider-panel", Boolean(visible));
    }

    function setStatus(panel, text, isError) {
        var status = panel.__state.status;
        status.textContent = text || "";
        status.hidden = !text;
        status.classList.toggle("is-error", Boolean(isError));
    }

    function fillSelect(select, options, selected) {
        clear(select);
        var found = false;
        options.forEach(function (option) {
            var node = document.createElement("option");
            node.value = option.value;
            node.textContent = option.label;
            if (option.value === selected) found = true;
            select.appendChild(node);
        });
        select.disabled = options.length === 0;
        select.value = found ? selected : (options.length ? options[0].value : "");
    }

    function renderCounts(container, counts) {
        clear(container);
        var values = counts || {};
        [
            ["total", "xrm-provider-count-total", "Total events"],
            ["signup", "xrm-provider-count-signup", "Signups"],
            ["quote", "xrm-provider-count-quote", "Quotes"],
            ["invoice", "xrm-provider-count-invoice", "Invoices paid"],
            ["renewal", "xrm-provider-count-renewal", "Renewals"],
            ["refund", "xrm-provider-count-refund", "Refunds"]
        ].forEach(function (item) {
            var card = element("div", "xrm-provider-count");
            card.setAttribute("role", "listitem");
            card.appendChild(element("span", "xrm-provider-count-label", t(item[1], item[2])));
            var value = values[item[0]];
            card.appendChild(element("strong", "xrm-provider-count-value", value == null ? "0" : String(value)));
            container.appendChild(card);
        });
    }

    function renderReview(review, data, root, panel) {
        clear(review);
        var items = Array.isArray(data.review_items) ? data.review_items : [];
        if (!items.length && !data.incomplete_sync) { review.hidden = true; return; }
        review.hidden = false;
        review.appendChild(element("h3", "xrm-provider-review-title", t("xrm-provider-review-title", "Needs review")));
        if (data.incomplete_sync) {
            review.appendChild(element("p", "xrm-provider-review-summary", t("xrm-provider-incomplete", "Synchronization is incomplete. Review the items below.")));
        }
        if (items.length) {
            var list = element("ul", "xrm-provider-review-list");
            items.forEach(function (item) {
                var row = element("li", "xrm-provider-review-item");
                row.appendChild(element("strong", "", String(item.kind || "")));
                row.appendChild(element("span", "xrm-provider-review-summary", String(item.summary || "")));
                if (item.created_at) row.appendChild(ui.timeNode(item.created_at));
                list.appendChild(row);
            });
            review.appendChild(list);
        }
        if (data.incomplete_sync && data.can_retry) {
            var form = element("form", "xrm-provider-retry-form");
            var label = element("label", "", t("xrm-provider-retry-reason-label", "Audit reason"));
            var inputId = "xrm-provider-retry-reason-" + panel.__state.uid;
            label.htmlFor = inputId;
            var input = element("input", "xrm-form-input");
            input.id = inputId;
            input.name = "reason";
            input.type = "text";
            input.autocomplete = "off";
            input.placeholder = t("xrm-provider-audit-reason-placeholder", "Reason for retry");
            input.setAttribute("aria-label", t("xrm-provider-audit-reason-placeholder", "Reason for retry"));
            var button = element("button", "btn-secondary", t("xrm-provider-retry", "Retry sync"));
            button.type = "submit";
            form.appendChild(label);
            form.appendChild(input);
            form.appendChild(button);
            form.addEventListener("submit", function (event) {
                event.preventDefault();
                if (button.disabled || !form.isConnected) return;
                var generation = panel.__state.generation;
                var reason = String(input.value || "").trim();
                if (reason.length < 4 || Array.from(reason).length < 4) {
                    setStatus(panel, t("xrm-provider-retry-reason-required", "Enter a reason of at least 4 characters."), true);
                    input.focus();
                    return;
                }
                var provider = data.selected_provider && data.selected_provider.provider_org_id;
                var customer = data.selected_customer_org_id || panel.__state.customerId || null;
                button.disabled = true;
                ui.request("/api/xrm/provider-timeline/retry", {
                    method: "POST",
                    headers: ui.headers(true),
                    body: JSON.stringify({ provider_org_id: provider, customer_org_id: customer, reason: reason })
                }).then(function (response) {
                    if (!form.isConnected || generation !== panel.__state.generation) return;
                    if (response.status === 401 || response.status === 403) {
                        panel.__state.data = null;
                        showPanelError(panel, response.status === 401 ? "signin" : "forbidden");
                        return;
                    }
                    if (!response.ok) throw new Error("HTTP " + response.status);
                    setStatus(panel, t("xrm-provider-retry-sent", "Retry queued for the authorized sync worker."), false);
                    loadPanel(root, panel, panel.__state.providerId, panel.__state.customerId);
                }).catch(function (error) {
                    if (!form.isConnected || generation !== panel.__state.generation) return;
                    button.disabled = false;
                    setStatus(panel, t("xrm-provider-retry-failed", "Retry could not be queued. Try again."), true);
                    if (window.gbLogError) window.gbLogError(error, "xrm:provider-retry");
                });
            });
            review.appendChild(form);
        }
    }

    function renderPanel(root, panel, data) {
        var state = panel.__state;
        state.data = data;
        var providers = Array.isArray(data.providers) ? data.providers : [];
        setPanelVisible(panel, providers.length > 0);
        var selected = data.selected_provider || providers[0] || null;
        fillSelect(state.providerSelect, providers.map(function (provider) {
            return { value: String(provider.provider_org_id), label: String(provider.provider_name || provider.provider_org_id) };
        }), selected ? String(selected.provider_org_id) : "");
        state.providerId = selected ? selected.provider_org_id : "";
        var selectedCustomer = data.selected_customer_org_id ? String(data.selected_customer_org_id) : "";
        state.customerId = selectedCustomer;
        var customerOptions = [{ value: "", label: t("xrm-provider-all-customers", "All customers") }];
        (Array.isArray(data.customers) ? data.customers : []).forEach(function (customer) {
            customerOptions.push({ value: String(customer.customer_org_id), label: String(customer.name || customer.customer_org_id) });
        });
        fillSelect(state.customerSelect, customerOptions, selectedCustomer);
        if (!providers.length) {
            state.providerSelect.disabled = true;
            state.customerSelect.disabled = true;
            clear(state.counts);
            clear(state.review);
            state.review.hidden = true;
            clear(state.list);
            setStatus(panel, t("xrm-provider-no-access", "No selling-organization workspace is assigned to your role."), false);
            panel.removeAttribute("aria-busy");
            return;
        }
        renderCounts(state.counts, data.counts);
        renderReview(state.review, data, root, panel);
        ui.renderEntries(state.list, Array.isArray(data.timeline) ? data.timeline : [], "xrm-provider-empty", "No commercial events recorded yet.", selected);
        setStatus(panel, "", false);
        panel.removeAttribute("aria-busy");
    }

    function showPanelError(panel, kind) {
        fillSelect(panel.__state.providerSelect, [], "");
        fillSelect(panel.__state.customerSelect, [], "");
        setPanelVisible(panel, kind !== "no-access");
        clear(panel.__state.counts);
        clear(panel.__state.review);
        panel.__state.review.hidden = true;
        clear(panel.__state.list);
        var text = t("xrm-provider-load-error", "Could not load the customer timeline. Try again.");
        if (kind === "signin") text = t("xrm-provider-signin", "Sign in to view the selling-organization timeline.");
        else if (kind === "forbidden") text = t("xrm-provider-forbidden", "Your role does not include access to this selling-organization workspace.");
        else if (kind === "no-access") text = t("xrm-provider-no-access", "No selling-organization workspace is assigned to your role.");
        setStatus(panel, text, kind !== "no-access");
        panel.removeAttribute("aria-busy");
    }

    function loadPanel(root, panel, providerId, customerId) {
        var state = panel.__state;
        var generation = ++state.generation;
        state.data = null;
        clear(state.counts);
        clear(state.review);
        state.review.hidden = true;
        clear(state.list);
        fillSelect(state.customerSelect, [], "");
        state.providerId = providerId || "";
        state.customerId = customerId || "";
        var params = new URLSearchParams();
        if (state.providerId) params.set("provider", state.providerId);
        if (state.customerId) params.set("customer", state.customerId);
        var url = "/api/xrm/provider-timeline" + (params.toString() ? "?" + params.toString() : "");
        panel.setAttribute("aria-busy", "true");
        setStatus(panel, t("xrm-provider-loading", "Loading customer timeline…"), false);
        ui.request(url, { headers: ui.headers(false) }).then(function (response) {
            if (response.status === 401) return { __error: "signin" };
            if (response.status === 403) return { __error: "forbidden" };
            if (!response.ok) throw new Error("HTTP " + response.status);
            return response.json();
        }).then(function (data) {
            if (generation !== state.generation || !panel.isConnected) return;
            if (data && data.__error) { showPanelError(panel, data.__error); return; }
            renderPanel(root, panel, data);
        }).catch(function (error) {
            if (generation !== state.generation || !panel.isConnected) return;
            showPanelError(panel, "error");
            if (window.gbLogError) window.gbLogError(error, "xrm:provider-timeline-panel");
        });
    }

    function ensurePanel(root) {
        if (!root || root.__xrmProviderPanel) return;
        var nav = root.querySelector(".xrm-tabs");
        if (!nav || !nav.parentNode) return;
        root.__xrmProviderPanel = true;
        var uid = ++uidCounter;
        var panel = element("section", "saas-activity xrm-provider-panel");
        panel.hidden = true;
        var titleId = "xrm-provider-title-" + uid;
        panel.setAttribute("aria-labelledby", titleId);
        var head = element("div", "xrm-provider-panel-head");
        var title = element("h2", "xrm-provider-panel-title", t("xrm-provider-timeline-title", "Customer timeline"));
        title.id = titleId;
        head.appendChild(title);
        var providerId = "xrm-provider-switcher-" + uid;
        var providerLabel = element("label", "", t("xrm-provider-switcher-label", "Selling organization"));
        providerLabel.htmlFor = providerId;
        var providerSelect = element("select", "xrm-provider-select");
        providerSelect.id = providerId;
        providerSelect.setAttribute("aria-label", t("xrm-provider-switcher-label", "Selling organization"));
        var customerId = "xrm-provider-customer-" + uid;
        var customerLabel = element("label", "", t("xrm-provider-customer-label", "Customer"));
        customerLabel.htmlFor = customerId;
        var customerSelect = element("select", "xrm-provider-select");
        customerSelect.id = customerId;
        customerSelect.setAttribute("aria-label", t("xrm-provider-customer-label", "Customer"));
        var refresh = element("button", "btn-secondary", t("xrm-provider-refresh", "Refresh"));
        refresh.type = "button";
        refresh.dataset.action = "xrm-provider-refresh";
        head.appendChild(providerLabel);
        head.appendChild(providerSelect);
        head.appendChild(customerLabel);
        head.appendChild(customerSelect);
        head.appendChild(refresh);
        panel.appendChild(head);
        var status = element("p", "saas-activity-status", t("xrm-provider-loading", "Loading customer timeline…"));
        status.setAttribute("role", "status");
        status.setAttribute("aria-live", "polite");
        status.setAttribute("aria-atomic", "true");
        panel.appendChild(status);
        var counts = element("div", "xrm-provider-counts");
        counts.setAttribute("role", "list");
        counts.setAttribute("aria-label", t("xrm-provider-counts-label", "Event counts"));
        panel.appendChild(counts);
        var review = element("div", "xrm-provider-review");
        review.hidden = true;
        panel.appendChild(review);
        var list = element("ol", "saas-activity-list xrm-provider-events");
        list.id = "xrm-provider-events-" + uid;
        list.setAttribute("aria-live", "polite");
        panel.appendChild(list);
        panel.__state = {
            uid: uid, providerId: "", customerId: "", providerSelect: providerSelect,
            customerSelect: customerSelect, status: status, counts: counts,
            review: review, list: list, refresh: refresh, generation: 0, data: null
        };
        panel.addEventListener("change", function (event) {
            if (event.target === providerSelect) loadPanel(root, panel, providerSelect.value, "");
            else if (event.target === customerSelect) loadPanel(root, panel, providerSelect.value, customerSelect.value);
        });
        refresh.addEventListener("click", function () {
            loadPanel(root, panel, panel.__state.providerId, panel.__state.customerId);
        });
        root.addEventListener("xrm:provider-access-denied", function () {
            // A detail denial can follow revocation while the overview is still open.
            // Drop the old rows and re-check which sellers are still available.
            fillSelect(providerSelect, [], "");
            loadPanel(root, panel, "", "");
        });
        nav.parentNode.insertBefore(panel, nav.nextSibling);
        loadPanel(root, panel, "", "");
    }

    function bootPanels() {
        Array.prototype.slice.call(document.querySelectorAll(".xrm-container.gb-panes")).forEach(ensurePanel);
    }

    document.addEventListener("htmx:afterSettle", bootPanels);
    document.addEventListener("htmx:afterSwap", bootPanels);
    if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", bootPanels, { once: true });
    else bootPanels();
    if (typeof MutationObserver === "function" && document.body) {
        var scheduled = false;
        new MutationObserver(function () {
            if (scheduled) return;
            scheduled = true;
            setTimeout(function () { scheduled = false; bootPanels(); }, 0);
        }).observe(document.body, { childList: true, subtree: true });
    }
})();
