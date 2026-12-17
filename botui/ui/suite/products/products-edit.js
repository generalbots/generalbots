(function () {
    "use strict";

    function t(key, fallback) {
        return typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
    }

    function textOrNull(value) {
        if (value === null || value === undefined) return null;
        var text = String(value).trim();
        return text === "" ? null : text;
    }

    function numberOrNull(value, integer) {
        if (value === null || value === undefined) return null;
        var text = String(value).trim();
        if (text === "") return null;
        var number = Number(text);
        if (!isFinite(number)) return null;
        if (integer && !Number.isInteger(number)) return null;
        return number;
    }

    // Convert the HTML form values into typed JSON before htmx's json-enc
    // serializes them. Explicit zero stays 0; a blank cost clears the value.
    window.productsPrepareEditRequest = function (event) {
        var detail = event && event.detail;
        if (!detail || !detail.parameters) return;
        detail.headers = detail.headers || {};
        var locale = "";
        try {
            locale = (window.i18n && typeof window.i18n.getLocale === "function" && window.i18n.getLocale())
                || localStorage.getItem("gb-locale")
                || "";
        } catch (e) {}
        if (locale && !detail.headers["X-Locale"]) detail.headers["X-Locale"] = locale;
        var params = detail.parameters;
        params.name = String(params.name === null || params.name === undefined ? "" : params.name).trim();
        params.sku = textOrNull(params.sku);
        params.description = params.description === null || params.description === undefined
            ? ""
            : String(params.description);
        params.category = textOrNull(params.category);
        params.unit = textOrNull(params.unit);
        params.status = String(params.status || "active");
        params.barcode = textOrNull(params.barcode);
        params.price = numberOrNull(params.price, false);
        params.cost = numberOrNull(params.cost, false);
        params.tax_rate = numberOrNull(params.tax_rate, false);
        params.stock_quantity = numberOrNull(params.stock_quantity, true);
        params.low_stock_threshold = numberOrNull(params.low_stock_threshold, true);
    };

    function findForm(event) {
        var candidates = [];
        if (event && event.target && event.target.closest) candidates.push(event.target);
        if (event && event.detail && event.detail.elt && event.detail.elt.closest) {
            candidates.push(event.detail.elt);
        }
        for (var i = 0; i < candidates.length; i += 1) {
            var form = candidates[i].closest("form[data-products-edit-form]");
            if (form) return form;
        }
        return null;
    }

    function parseError(xhr) {
        var message = "";
        var field = "";
        if (xhr) {
            try {
                var data = JSON.parse(xhr.responseText || "{}");
                if (data) {
                    message = data.message || data.error || data.detail || "";
                    field = data.field || "";
                }
            } catch (e) {}
        }
        if (!message) message = t("products-update-failed", "Could not update product");
        return { message: String(message), field: String(field || "") };
    }

    function clearFormError(form) {
        var errorEl = form.querySelector("[data-products-form-error]");
        if (errorEl) {
            errorEl.textContent = "";
            errorEl.hidden = true;
        }
        var invalid = form.querySelectorAll("[aria-invalid='true']");
        for (var i = 0; i < invalid.length; i += 1) {
            invalid[i].removeAttribute("aria-invalid");
        }
    }

    function showFormError(form, xhr) {
        clearFormError(form);
        var parsed = parseError(xhr);
        var errorEl = form.querySelector("[data-products-form-error]");
        if (errorEl) {
            errorEl.textContent = parsed.message;
            errorEl.hidden = false;
        }
        var target = null;
        if (parsed.field) {
            try {
                target = form.querySelector('[name="' + parsed.field.replace(/["\\]/g, "") + '"]');
            } catch (e) {}
        }
        if (target) {
            target.setAttribute("aria-invalid", "true");
            if (typeof target.focus === "function") target.focus({ preventScroll: true });
        } else if (errorEl && typeof errorEl.focus === "function") {
            errorEl.focus({ preventScroll: true });
        }
    }

    function refreshStat(name) {
        var selector = '[hx-get="/api/ui/products/stats/' + name + '"]';
        var target = document.querySelector(selector);
        if (target && window.htmx) {
            window.htmx.ajax("GET", "/api/ui/products/stats/" + name, {
                target: selector,
                swap: "innerHTML"
            });
        }
    }

    function refreshCatalog() {
        if (typeof window.refreshProductsView === "function") {
            window.refreshProductsView();
        } else if (window.htmx) {
            window.htmx.ajax("GET", "/api/ui/products/items", {
                target: "#products-grid",
                swap: "innerHTML"
            });
        }
        refreshStat("total-products");
        refreshStat("active");
    }

    window.productsHandleEditResponse = function (event) {
        var form = findForm(event);
        if (!form) return;
        var detail = event && event.detail;
        var xhr = detail && detail.xhr;
        if (detail && detail.successful) {
            clearFormError(form);
            if (typeof window.showProductsToast === "function") {
                window.showProductsToast(t("products-updated-success", "Product updated"), "success");
            }
            if (typeof window.closeProductsModal === "function") window.closeProductsModal();
            refreshCatalog();
        } else {
            showFormError(form, xhr);
        }
    };

    document.addEventListener("htmx:configRequest", function (event) {
        if (!findForm(event)) return;
        window.productsPrepareEditRequest(event);
    });
    document.addEventListener("htmx:afterRequest", function (event) {
        if (!findForm(event)) return;
        window.productsHandleEditResponse(event);
    });
})();
