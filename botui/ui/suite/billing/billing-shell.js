(function () {
    function activateBillingView(view) {
        if (!view) return;
        var tab = document.querySelector('.billing-tab[data-view="' + view + '"]');
        var panel = document.getElementById("billing-" + view + "-view");
        if (!tab || !panel) return;
        document.querySelectorAll(".billing-tabs .billing-tab").forEach(function (t) {
            t.classList.remove("active");
        });
        document.querySelectorAll(".billing-view").forEach(function (v) {
            v.classList.remove("active");
        });
        tab.classList.add("active");
        panel.classList.add("active");
    }

    // Tab switching
    document.querySelectorAll(".billing-tabs .billing-tab").forEach(function (tab) {
        tab.addEventListener("click", function () {
            activateBillingView(this.dataset.view);
        });
    });

    var results = document.getElementById("billing-search-results");
    var search = document.getElementById("billing-search");
    search.addEventListener("input", function () {
        results.replaceChildren();
        document.getElementById("billing-review-status").textContent = "";
    });
    search.addEventListener("htmx:beforeRequest", function (event) {
        if (!search.value.trim()) event.preventDefault();
    });
    results.addEventListener("htmx:beforeSwap", function (event) {
        var params = event.detail.requestConfig?.parameters;
        var sent = params?.get ? params.get("q") : params?.q;
        if (!search.value.trim() || (sent != null && sent !== search.value)) event.detail.shouldSwap = false;
    });
    results.addEventListener("click", function (event) {
        var result = event.target.closest("[data-billing-review-id]");
        if (!result || !window.BillingBalance) return;
        activateBillingView("invoices");
        results.replaceChildren();
        search.value = "";
        window.BillingBalance.openReview(result.dataset.billingReviewId, search);
    });
    search.addEventListener("keydown", function (event) {
        if (event.key === "Escape") {
            results.replaceChildren();
            search.value = "";
        }
    });

    function billingLabel(key, fallback) {
        return (window.gbT && window.gbT(key, fallback)) || fallback;
    }

    function openInvoiceDeepLink(id) {
        activateBillingView("invoices");
        var attempts = 0;
        function attempt() {
            if (window.BillingBalance && typeof window.BillingBalance.openReview === "function") {
                window.BillingBalance.openReview(id);
                return;
            }
            if (attempts++ < 40) setTimeout(attempt, 100);
        }
        attempt();
    }

    function markDeepLinkedQuote(id) {
        try {
            var rows = document.querySelectorAll("#quotes-table-body tr[data-id]");
            for (var i = 0; i < rows.length; i += 1) {
                if (rows[i].getAttribute("data-id") === String(id)) {
                    rows[i].classList.add("selected");
                    if (rows[i].scrollIntoView) rows[i].scrollIntoView({ block: "nearest" });
                }
            }
        } catch (_e) { /* ignore DOM edge cases */ }
    }

    function openQuoteDeepLink(id) {
        activateBillingView("quotes");
        markDeepLinkedQuote(id);
        var host = document.getElementById("quote-detail");
        if (!host) return;
        host.replaceChildren();
        fetch("/api/billing/quotes/" + encodeURIComponent(id), { credentials: "same-origin" })
            .then(function (response) {
                if (!response.ok) throw new Error("quote " + response.status);
                return response.json();
            })
            .then(function (body) {
                var quote = (body && body.quote) || body || {};
                var title = document.createElement("h3");
                title.textContent = billingLabel("billing-quote-details", "Quote Details") +
                    (quote.quote_number ? " · " + quote.quote_number : "");
                host.appendChild(title);
                [
                    [billingLabel("billing-customer", "Customer"), quote.customer_name || quote.customer_email || "—"],
                    [billingLabel("billing-col-status", "Status"), quote.status || "—"],
                    [billingLabel("billing-col-amount", "Amount"), (quote.total == null ? "—" : quote.total) + " " + (quote.currency || "")],
                    [billingLabel("billing-col-valid-until", "Valid Until"), quote.valid_until || "—"]
                ].forEach(function (pair) {
                    var line = document.createElement("p");
                    var label = document.createElement("strong");
                    label.textContent = pair[0] + ": ";
                    line.appendChild(label);
                    line.appendChild(document.createTextNode(String(pair[1])));
                    host.appendChild(line);
                });
                markDeepLinkedQuote(id);
            })
            .catch(function () {
                var message = document.createElement("p");
                message.setAttribute("role", "status");
                message.textContent = billingLabel("billing-quote-detail-unavailable", "Quote unavailable for this account.");
                host.appendChild(message);
            });
    }

    // Deep-link/view param support for chat and provider workspace handoffs.
    try {
        var params = new URLSearchParams(window.location.search || "");
        var initialView = params.get("view");
        if (initialView) {
            activateBillingView(initialView);
        }
        var documentId = params.get("document") || params.get("invoice_id") || params.get("quote_id");
        var documentKind = String(params.get("document_kind") || "").toLowerCase();
        if (!documentKind) {
            if (params.get("quote_id") || initialView === "quotes") documentKind = "quote";
            else documentKind = "invoice";
        }
        if (documentId) {
            if (documentKind === "quote") openQuoteDeepLink(documentId);
            else openInvoiceDeepLink(documentId);
        }
    } catch (_e) {
        // Ignore URL parsing issues in restricted environments.
    }

    // Open modal when form content is loaded into the billing modal.
    function openBillingModalOnLoad(e) {
        if (!e.detail || !e.detail.target) return;
        if (e.detail.target.id === "billing-modal-content") {
            openBillingModal();
        }
    }
    document.body.addEventListener("htmx:afterSwap", openBillingModalOnLoad);
    document.body.addEventListener("htmx:afterSettle", openBillingModalOnLoad);

    // Modal functions
    window.openBillingModal = function () {
        document.getElementById("billing-modal").classList.add("open");
    };

    window.closeBillingModal = function () {
        document.getElementById("billing-modal").classList.remove("open");
    };

    window.loadGlView = function (view, btn) {
        document.querySelectorAll(".gl-sub").forEach(function (t) {
            t.classList.remove("active");
        });
        if (btn) btn.classList.add("active");
        htmx.ajax(
            "GET",
            "/api/ui/billing/gl/" + view,
            "#gl-content"
        );
    };

    // Keyboard shortcut: Escape to close modal
    document.addEventListener("keydown", function (e) {
        if (e.key === "Escape") {
            closeBillingModal();
        }
    });

    // Initialize i18n if available
    if (window.i18n && window.i18n.translatePage) {
        window.i18n.translatePage();
    }
})();
