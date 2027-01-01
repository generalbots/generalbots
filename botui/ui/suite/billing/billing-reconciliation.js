/* #4234 — seller/merchant/currency reconciliation, unmatched queue and safe
   retry with audit. Read-only reads; corrections require an explicit reason. */
(function () {
    "use strict";
    var guards = window.BillingReconciliationGuards;
    var state = {
        selectedId: null,
        selectedEvent: null,
        detailGeneration: 0,
        reportGeneration: 0,
        queueGeneration: 0,
        queueQuery: null,
        busy: false,
        loaded: false,
        keys: {}
    };
    function t(key, fallback, params) {
        var text = typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
        if (!text) text = fallback || key;
        return Object.keys(params || {}).reduce(function (out, name) {
            return out.split("{" + name + "}").join(String(params[name]));
        }, text);
    }
    function money(minor, currency) {
        try {
            return guards.formatMinor(minor, currency, undefined);
        } catch (error) {
            return (currency || "USD") + " " + String(minor || 0);
        }
    }
    function el(tag, className, text) {
        var node = document.createElement(tag);
        if (className) node.className = className;
        if (text !== undefined) node.textContent = text;
        return node;
    }
    function root() {
        return document.querySelector("[data-billing-reconciliation]");
    }
    function byId(id) {
        return document.getElementById(id);
    }
    function setOutput(nodes) {
        var output = byId("billing-recon-output");
        if (!output) return;
        output.replaceChildren.apply(output, nodes);
    }
    function statusNode(message, tone) {
        var node = el("p", "reconcile-status", message);
        node.setAttribute("data-tone", tone || "");
        return node;
    }
    function queryString() {
        var params = new URLSearchParams();
        var from = byId("billing-recon-from");
        var to = byId("billing-recon-to");
        var currency = byId("billing-recon-currency");
        if (from && from.value) params.set("from", from.value);
        if (to && to.value) params.set("to", to.value);
        if (currency && currency.value.trim()) params.set("currency", currency.value.trim().toUpperCase());
        var query = params.toString();
        return query ? "?" + query : "";
    }
    function updateExportLinks() {
        var suffix = queryString();
        var csv = byId("billing-recon-export");
        var pdf = byId("billing-recon-pdf");
        if (csv) csv.setAttribute("href", "/api/billing/reconciliation/export" + suffix);
        if (pdf) pdf.setAttribute("href", "/api/billing/reconciliation/ledger.pdf" + suffix);
    }
    async function fetchJson(url, options) {
        var response = await fetch(url, Object.assign({ credentials: "same-origin" }, options || {}));
        var raw = await response.text();
        var body = null;
        try { body = raw ? JSON.parse(raw) : null; } catch (error) { body = null; }
        if (!response.ok) {
            var detail = body && (body.message || body.error) ? (body.message || body.error) : raw;
            var failure = new Error(detail || ("HTTP " + response.status));
            failure.status = response.status;
            throw failure;
        }
        return body;
    }
    function factCard(labelKey, labelFallback, value, tone) {
        var card = el("div", "reconcile-card");
        var strong = el("strong", "", value);
        if (tone) strong.setAttribute("data-tone", tone);
        card.append(strong, el("span", "", t(labelKey, labelFallback)));
        return card;
    }
    function renderReport(data) {
        var nodes = [];
        if (!data) {
            setOutput([statusNode(t("billing-reconciliation-load-failed",
                "Reconciliation could not be loaded."), "error")]);
            return;
        }
        var currencies = Array.isArray(data.currencies) ? data.currencies : [];
        if (data.empty || currencies.length === 0) {
            nodes.push(statusNode(t("billing-reconciliation-empty",
                "No seller ledger rows or unmatched events in this period."), ""));
            var counts = data.queue_counts || {};
            nodes.push(statusNode(t("billing-reconciliation-queue-summary",
                "Queue: {needs_review} needs review, {retryable} ready to retry, {applied} applied.",
                counts), ""));
            setOutput(nodes);
            return;
        }
        var allBalanced = true;
        currencies.forEach(function (summary) {
            var balanced = Boolean(summary.balanced);
            allBalanced = allBalanced && balanced;
            var section = el("section", "reconcile-currency");
            var heading = el("h3", "", summary.currency + " · " +
                t("billing-reconciliation-seller", "Seller {branch}", { branch: String(summary.branch_id || "").slice(0, 8) }));
            var cards = el("div", "reconcile-cards");
            cards.append(
                factCard("billing-reconciliation-opening", "Opening", money(summary.opening_minor, summary.currency)),
                factCard("billing-reconciliation-invoiced", "Invoices", money(summary.invoiced_minor, summary.currency)),
                factCard("billing-reconciliation-credits", "Credits", money(summary.credits_minor, summary.currency)),
                factCard("billing-reconciliation-payments", "Payments", money(summary.payments_minor, summary.currency)),
                factCard("billing-reconciliation-returned", "Returned payments", money(summary.returned_payments_minor, summary.currency)),
                factCard("billing-reconciliation-closing", "Closing", money(summary.closing_minor, summary.currency),
                    balanced ? "success" : "error"),
                factCard("billing-reconciliation-balance-state",
                    balanced ? "Balanced" : "Not balanced",
                    balanced ? t("billing-reconciliation-balanced", "Balanced") : t("billing-reconciliation-unbalanced", "Check ledger"),
                    balanced ? "success" : "error")
            );
            var detail = el("p", "reconcile-intro", summary.sign_convention + " · " +
                t("billing-reconciliation-counts",
                    "{invoices} invoices, {credits} credits, {payments} payments, {refunds} refunds, {unmatched} unmatched.",
                    {
                        invoices: summary.invoice_count,
                        credits: summary.credit_count,
                        payments: summary.payment_count,
                        refunds: summary.refund_count,
                        unmatched: summary.unmatched_event_count
                    }));
            section.append(heading, cards, detail);
            nodes.push(section);
        });
        nodes.unshift(statusNode(
            allBalanced ? t("billing-reconciliation-all-balanced",
                "All seller currencies reconcile to the closing balance.") :
                t("billing-reconciliation-has-unbalanced", "At least one currency needs review."),
            allBalanced ? "success" : "error"));
        var qc = data.queue_counts || {};
        nodes.push(statusNode(t("billing-reconciliation-queue-summary",
            "Queue: {needs_review} needs review, {retryable} ready to retry, {applied} applied.", qc), ""));
        setOutput(nodes);
    }
    async function loadReport() {
        if (!root()) return;
        updateExportLinks();
        var generation = ++state.reportGeneration;
        var url = "/api/billing/reconciliation/summary" + queryString();
        try {
            var data = await fetchJson(url);
            if (generation !== state.reportGeneration) return;
            state.loaded = true;
            renderReport(data);
        } catch (error) {
            if (generation !== state.reportGeneration) return;
            window.console.error("billing reconciliation load failed", error);
            setOutput([statusNode(t("billing-reconciliation-load-failed",
                "Reconciliation could not be loaded.") + " " + (error.message || ""), "error")]);
        }
    }
    function testNotice() {
        return t("billing-reconciliation-test-notice",
            "Test event. Excluded from financial totals and exports.");
    }
    function queueButton(event) {
        var button = el("button", "reconcile-queue-item");
        button.type = "button";
        button.dataset.eventId = event.id;
        button.setAttribute("aria-pressed", state.selectedId === event.id ? "true" : "false");
        var title = (event.event_kind || "event") + " · " + money(event.amount_minor, event.currency);
        if (event.test_mode) button.append(el("small", "", testNotice()));
        button.append(el("strong", "", title));
        button.append(el("span", "", (event.event_id || event.id) + " · " + (event.state || "")));
        var meta = [event.processor, event.environment, event.settlement_account].filter(Boolean).join(" / ");
        button.append(el("small", "", meta + (event.reason_code ? " · " + event.reason_code : "")));
        return button;
    }
    function renderQueue(events) {
        var host = byId("billing-recon-queue");
        if (!host) return;
        host.replaceChildren();
        if (!Array.isArray(events) || events.length === 0) {
            host.append(el("p", "reconcile-intro", t("billing-reconciliation-queue-empty",
                "No unmatched provider events in this seller scope.")));
            return;
        }
        events.forEach(function (event) { host.append(queueButton(event)); });
    }
    function clearSelection() {
        guards.beginSelection(state, null, byId("billing-recon-reason"));
        renderSelected(null, []);
    }
    async function loadQueue() {
        if (!root()) return;
        var query = queryString();
        var generation = ++state.queueGeneration;
        if (state.queueQuery !== query) {
            state.queueQuery = query;
            clearSelection();
            byId("billing-recon-queue").replaceChildren();
        }
        try {
            var data = await fetchJson("/api/billing/reconciliation/queue" + query);
            if (generation !== state.queueGeneration) return;
            var events = data && Array.isArray(data.events) ? data.events : [];
            if (state.selectedId && !events.some(function (event) {
                return String(event.id) === state.selectedId;
            })) clearSelection();
            renderQueue(events);
        } catch (error) {
            if (generation !== state.queueGeneration) return;
            clearSelection();
            window.console.error("billing reconciliation queue failed", error);
            var host = byId("billing-recon-queue");
            if (host) {
                host.replaceChildren(statusNode(t("billing-reconciliation-queue-failed",
                    "The unmatched event queue could not be loaded."), "error"));
            }
        }
    }
    function renderSelected(event, audit) {
        var label = byId("billing-recon-selected");
        var auditList = byId("billing-recon-audit");
        var retryButton = byId("billing-recon-retry");
        if (!label || !auditList) return;
        var review = byId("billing-recon-review");
        if (review) {
            review.querySelectorAll("input, textarea, button").forEach(function (control) {
                control.disabled = !event || event.state === "applied";
            });
        }
        auditList.replaceChildren();
        if (!event) {
            label.textContent = t("billing-reconciliation-none-selected",
                "Select an unmatched event from the queue.");
            if (retryButton) retryButton.disabled = true;
            var emptyInvoice = byId("billing-recon-invoice");
            var emptySubscription = byId("billing-recon-subscription");
            if (emptyInvoice) emptyInvoice.value = "";
            if (emptySubscription) emptySubscription.value = "";
            return;
        }
        label.textContent = (event.test_mode ? testNotice() + " " : "") + (event.event_kind || "") + " · " + (event.event_id || event.id) +
            " · " + money(event.amount_minor, event.currency) + " · " + (event.state || "");
        var invoice = byId("billing-recon-invoice");
        var subscription = byId("billing-recon-subscription");
        var correction = event.correction || {};
        guards.applyCorrectionTargets(invoice, subscription, correction);
        if (retryButton) retryButton.disabled = !(event.state === "retryable");
        (audit || []).forEach(function (entry) {
            var item = el("li", "", (entry.action || "") + " · " + (entry.actor || "") + " · " +
                (entry.created_at || "") + (entry.reason ? " · " + entry.reason : ""));
            auditList.append(item);
        });
    }
    async function selectEvent(eventId) {
        var reasonInput = byId("billing-recon-reason");
        var generation = guards.beginSelection(state, eventId, reasonInput);
        renderSelected(null, []);
        var host = byId("billing-recon-queue");
        if (host) {
            host.querySelectorAll("button[data-event-id]").forEach(function (button) {
                button.setAttribute("aria-pressed", button.dataset.eventId === eventId ? "true" : "false");
            });
        }
        try {
            var data = await fetchJson("/api/billing/reconciliation/queue/" + encodeURIComponent(eventId));
            if (generation !== state.detailGeneration || state.selectedId !== eventId) return;
            state.selectedEvent = data && data.event ? data.event : null;
            renderSelected(state.selectedEvent, data && data.audit ? data.audit : []);
        } catch (error) {
            if (generation !== state.detailGeneration || state.selectedId !== eventId) return;
            window.console.error("billing reconciliation detail failed", error);
            renderSelected(null, []);
            var label = byId("billing-recon-selected");
            if (label) label.textContent = t("billing-reconciliation-detail-failed",
                "The selected event could not be loaded.");
        }
    }
    function newKey(prefix) {
        try {
            if (window.crypto && typeof window.crypto.randomUUID === "function") {
                return prefix + "-" + window.crypto.randomUUID();
            }
        } catch (error) { /* fall through */ }
        return prefix + "-" + Date.now().toString(36) + "-" + Math.random().toString(36).slice(2);
    }
    function actionKey(action) {
        var id = state.selectedId || "none";
        var key = action + ":" + id;
        if (!state.keys[key]) state.keys[key] = newKey(action);
        return state.keys[key];
    }
    function clearActionKeys() {
        state.keys = {};
    }
    function setActionStatus(message, tone) {
        var output = byId("billing-recon-output");
        if (output) output.prepend(statusNode(message, tone));
    }
    function guardAction() {
        var blocked = guards.actionBlockReason(state);
        if (!blocked) return true;
        setActionStatus(t(blocked === "busy" ? "billing-reconciliation-action-busy" :
            "billing-reconciliation-event-not-ready",
            blocked === "busy" ? "A reconciliation action is already in progress." :
                "Load the selected event before changing it."), "warn");
        return false;
    }
    async function postAction(action, body) {
        if (!guardAction()) throw new Error(t("billing-reconciliation-event-not-ready",
            "Load the selected event before changing it."));
        state.busy = true;
        try {
            var url = "/api/billing/reconciliation/queue/" + encodeURIComponent(state.selectedId);
            var result = null;
            if (action === "retry") {
                result = await fetchJson(url + "/retry", {
                    method: "POST",
                    headers: { "Content-Type": "application/json" },
                    body: JSON.stringify(body)
                });
            } else {
                result = await fetchJson(url + "/review", {
                    method: "POST",
                    headers: { "Content-Type": "application/json" },
                    body: JSON.stringify(Object.assign({ action: action === "dismiss" ? "needs_review" : "correct" }, body))
                });
            }
            clearActionKeys();
            await loadQueue();
            await loadReport();
            if (state.selectedId) await selectEvent(state.selectedId);
            return result;
        } finally {
            state.busy = false;
        }
    }
    function reasonValue() {
        var reason = byId("billing-recon-reason");
        return reason ? reason.value.trim() : "";
    }
    function handleActionError(error, action) {
        window.console.error("billing reconciliation action failed", error);
        if (error.status === 409) {
            setActionStatus(t("billing-reconciliation-action-stale",
                "The event changed; refresh and review again."), "warn");
        } else {
            setActionStatus(t(action === "retry" ? "billing-reconciliation-retry-failed" :
                "billing-reconciliation-action-failed",
                "The reconciliation action was not recorded.") + " " + (error.message || ""), "error");
        }
        loadQueue();
    }
    function bindReview() {
        var form = byId("billing-recon-review");
        if (!form) return;
        form.addEventListener("submit", async function (event) {
            event.preventDefault();
            if (!guardAction()) return;
            var reason = reasonValue();
            if (!reason) {
                setActionStatus(t("billing-reconciliation-reason-required",
                    "An audit reason is required."), "warn");
                return;
            }
            var invoice = byId("billing-recon-invoice");
            var subscription = byId("billing-recon-subscription");
            try {
                await postAction("correct", {
                    reason: reason,
                    target_invoice_id: invoice && invoice.value.trim() ? invoice.value.trim() : null,
                    target_subscription_id: subscription && subscription.value.trim() ? subscription.value.trim() : null,
                    idempotency_key: actionKey("correct")
                });
                setActionStatus(t("billing-reconciliation-review-saved",
                    "Correction saved. Retry now posts once with audit history."), "success");
            } catch (error) {
                handleActionError(error, "correct");
            }
        });
        var retry = byId("billing-recon-retry");
        if (retry) {
            retry.addEventListener("click", async function () {
                if (!guardAction()) return;
                var reason = reasonValue();
                if (!reason) {
                    setActionStatus(t("billing-reconciliation-reason-required",
                        "An audit reason is required."), "warn");
                    return;
                }
                try {
                    var result = await postAction("retry", {
                        reason: reason,
                        idempotency_key: actionKey("retry")
                    });
                    var outcome = result && result.outcome;
                    if (outcome === "ignored_stale") {
                        setActionStatus(t("billing-reconciliation-retry-stale",
                            "Stale failure ignored; the settled invoice was not changed."), "warn");
                    } else if (outcome === "already_applied") {
                        setActionStatus(t("billing-reconciliation-retry-existing",
                            "This event was already applied; no second posting was created."), "success");
                    } else {
                        setActionStatus(t("billing-reconciliation-retry-applied",
                            "Retry posted once with audit history."), "success");
                    }
                    if (result && result.event && result.event.test_mode) {
                        setActionStatus(testNotice(), "warn");
                    }
                } catch (error) {
                    handleActionError(error, "retry");
                }
            });
        }
        var dismiss = byId("billing-recon-dismiss");
        if (dismiss) {
            dismiss.addEventListener("click", async function () {
                if (!guardAction()) return;
                var reason = reasonValue();
                if (!reason) {
                    setActionStatus(t("billing-reconciliation-reason-required",
                        "An audit reason is required."), "warn");
                    return;
                }
                try {
                    await postAction("dismiss", { reason: reason, idempotency_key: actionKey("dismiss") });
                    setActionStatus(t("billing-reconciliation-held",
                        "Event held in the review queue."), "success");
                } catch (error) {
                    handleActionError(error, "dismiss");
                }
            });
        }
    }
    function bindQueue() {
        var host = byId("billing-recon-queue");
        if (!host) return;
        host.addEventListener("click", function (event) {
            var button = event.target.closest("button[data-event-id]");
            if (!button) return;
            selectEvent(button.dataset.eventId);
        });
    }
    async function loadAll() {
        await Promise.all([loadReport(), loadQueue()]);
    }
    function init() {
        if (!root()) return;
        var check = byId("billing-recon-check");
        if (check) check.addEventListener("click", loadAll);
        ["billing-recon-from", "billing-recon-to", "billing-recon-currency"].forEach(function (id) {
            var field = byId(id);
            if (field) field.addEventListener("change", updateExportLinks);
        });
        document.querySelectorAll('.billing-tab[data-view="reconciliation"]').forEach(function (tab) {
            tab.addEventListener("click", function () { if (!state.loaded) loadAll(); });
        });
        bindQueue();
        bindReview();
        renderSelected(null, []);
        updateExportLinks();
        window.BillingReconciliation = { loadReport: loadReport, loadQueue: loadQueue, loadAll: loadAll };
    }
    if (document.readyState === "loading") {
        document.addEventListener("DOMContentLoaded", init);
    } else {
        init();
    }
})();
