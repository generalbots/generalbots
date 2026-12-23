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

    // Deep-link/view param support for chat side-by-side flows.
    try {
        var params = new URLSearchParams(window.location.search || "");
        var initialView = params.get("view");
        if (initialView) {
            activateBillingView(initialView);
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
