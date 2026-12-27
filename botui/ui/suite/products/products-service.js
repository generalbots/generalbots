/* Shared service form handling for create and edit modals. Mirrors the
   create-partial hooks so both paths send one typed rate and refresh the
   filtered service table on success. */
(function () {
    "use strict";

    function t(key, fallback) {
        return typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
    }

    function findServiceForm(node) {
        if (node && node.closest) {
            var form = node.closest("form[data-service-form]");
            if (form) return form;
        }
        if (node && node.elements) return node;
        if (typeof document !== "undefined") return document.getElementById("service-form");
        return null;
    }

    function field(form, name) {
        return form ? form.querySelector('[name="' + name + '"]') : null;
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

    function showFormError(form, message, fieldName) {
        clearFormError(form);
        var errorEl = form.querySelector("[data-products-form-error]");
        if (errorEl) {
            errorEl.textContent = message;
            errorEl.hidden = false;
        }
        var target = null;
        if (fieldName) {
            target = field(form, fieldName);
            if (!target && (fieldName === "hourly_rate" || fieldName === "fixed_price" || fieldName === "price")) {
                target = form.querySelector("#service-price");
            }
        }
        if (target) {
            target.setAttribute("aria-invalid", "true");
            if (typeof target.focus === "function") target.focus({ preventScroll: true });
        } else if (errorEl && typeof errorEl.focus === "function") {
            errorEl.focus({ preventScroll: true });
        }
    }

    function refreshServices() {
        if (typeof window.refreshServicesView === "function") {
            window.refreshServicesView();
            return;
        }
        if (!window.htmx) return;
        var typeSelect = document.querySelector('#products-services-view select[name="type"]');
        var params = new URLSearchParams();
        if (typeSelect && typeSelect.value && typeSelect.value !== "all") {
            params.set("type", typeSelect.value);
        }
        var qs = params.toString();
        window.htmx.ajax("GET", "/api/ui/products/services" + (qs ? "?" + qs : ""), {
            target: "#services-table-body",
            swap: "innerHTML"
        });
        var stat = document.querySelector('[hx-get="/api/ui/products/stats/total-services"]');
        if (stat) {
            window.htmx.ajax("GET", "/api/ui/products/stats/total-services", {
                target: stat,
                swap: "innerHTML"
            });
        }
    }

    function updatePricingFields(trigger) {
        var form = findServiceForm(trigger);
        if (!form) return;
        var typeSelect = field(form, "billing_type");
        var billingType = typeof trigger === "string" ? trigger : (typeSelect ? typeSelect.value : "");
        var recurringOptions = form.querySelector("#recurring-options");
        var recurringNote = form.querySelector("#recurring-note");
        var durationRow = form.querySelector("#duration-row");
        var unitSelect = form.querySelector('select[name="unit"]');

        if (recurringOptions) recurringOptions.style.display = billingType === "recurring" ? "grid" : "none";
        if (recurringNote) recurringNote.style.display = billingType === "recurring" ? "block" : "none";
        if (durationRow) durationRow.style.display = billingType === "recurring" ? "none" : "grid";
        if (unitSelect) {
            if (billingType === "recurring") unitSelect.value = "month";
            else if (billingType === "fixed") unitSelect.value = "project";
            else if (billingType === "hourly") unitSelect.value = "hour";
        }

        var priceInput = form.querySelector("#service-price");
        if (priceInput) priceInput.name = "price";
        var staleRates = form.querySelectorAll('[name="hourly_rate"], [name="fixed_price"]');
        for (var i = 0; i < staleRates.length; i += 1) {
            staleRates[i].remove();
        }
        if (priceInput) {
            if (billingType === "hourly") {
                priceInput.name = "hourly_rate";
                priceInput.dataset.rateField = "hourly_rate";
            } else if (billingType === "fixed" || billingType === "recurring") {
                priceInput.name = "fixed_price";
                priceInput.dataset.rateField = "fixed_price";
            } else {
                priceInput.name = "price";
                delete priceInput.dataset.rateField;
            }
        }
    }
    window.updatePricingFields = updatePricingFields;

    window.productsPrepareServiceRequest = function (event) {
        var detail = event && event.detail;
        if (!detail || !detail.parameters) return;
        var form = findServiceForm(detail.elt || event.target);
        if (!form) return;
        detail.headers = detail.headers || {};
        var locale = "";
        try {
            locale = (window.i18n && typeof window.i18n.getLocale === "function" && window.i18n.getLocale())
                || localStorage.getItem("gb-locale")
                || "";
        } catch (e) {}
        if (locale && !detail.headers["X-Locale"]) detail.headers["X-Locale"] = locale;
        var params = detail.parameters;
        var typeSelect = field(form, "billing_type");
        var serviceType = String((typeSelect && typeSelect.value) || params.service_type || "").trim().toLowerCase();

        var rawPrice = params.price;
        if (rawPrice === undefined) rawPrice = params.hourly_rate;
        if (rawPrice === undefined) rawPrice = params.fixed_price;
        delete params.billing_type;
        delete params.hourly_rate;
        delete params.fixed_price;
        delete params.price;
        if (serviceType !== "hourly" && serviceType !== "fixed" && serviceType !== "recurring") {
            showFormError(form, t("error-service-invalid-type", "Choose Hourly Rate, Fixed Price, or Recurring."), "billing_type");
            if (typeof event.preventDefault === "function") event.preventDefault();
            return;
        }
        params.service_type = serviceType;

        var priceText = rawPrice === null || rawPrice === undefined ? "" : String(rawPrice).trim();
        if (priceText === "") {
            showFormError(form, t("error-service-price-required", "This service has no price; provide a value."), "price");
            if (typeof event.preventDefault === "function") event.preventDefault();
            return;
        }
        var amount = Number(priceText);
        if (!isFinite(amount) || amount < 0) {
            showFormError(form, t("error-service-invalid-rate", "Enter a valid rate of zero or more."), "price");
            if (typeof event.preventDefault === "function") event.preventDefault();
            return;
        }
        if (serviceType === "hourly") {
            params.hourly_rate = amount;
        } else {
            params.fixed_price = amount;
        }

        var unitSelect = form.querySelector('select[name="unit"]');
        if (unitSelect && unitSelect.value) params.unit = unitSelect.value;

        if (serviceType === "recurring") {
            delete params.min_hours;
            delete params.max_hours;
            if (params.billing_cycle === "") delete params.billing_cycle;
            if (params.trial_days === "" || params.trial_days === null || params.trial_days === undefined) {
                delete params.trial_days;
            } else {
                params.trial_days = Number(params.trial_days);
            }
        } else {
            delete params.billing_cycle;
            delete params.trial_days;
            ["min_hours", "max_hours"].forEach(function (name) {
                var value = params[name];
                if (value === "" || value === null || value === undefined) {
                    delete params[name];
                } else {
                    params[name] = Number(value);
                }
            });
        }
        clearFormError(form);
    };

    function parseErrorMessage(xhr) {
        var message = "";
        var fieldName = "";
        if (xhr) {
            try {
                var data = JSON.parse(xhr.responseText || "{}");
                if (data) {
                    message = data.message || data.error || data.detail || "";
                    fieldName = data.field || "";
                }
            } catch (e) {}
        }
        if (!message && xhr && typeof window.productsErrorMessage === "function") {
            message = window.productsErrorMessage(xhr);
        }
        if (!message) message = t("products-service-save-failed", "Could not save service");
        return { message: String(message), field: String(fieldName || "") };
    }

    window.productsHandleServiceResponse = function (event) {
        var detail = event && event.detail;
        var form = findServiceForm((detail && detail.elt) || (event && event.target));
        if (!form) return;
        if (detail && detail.successful) {
            clearFormError(form);
            if (typeof window.showProductsToast === "function") {
                window.showProductsToast(t("products-service-saved", "Service saved"), "success");
            }
            if (typeof window.closeProductsModal === "function") window.closeProductsModal();
            refreshServices();
            return;
        }
        var parsed = parseErrorMessage(detail && detail.xhr);
        showFormError(form, parsed.message, parsed.field);
        if (typeof window.showProductsToast === "function") {
            window.showProductsToast(parsed.message, "error");
        }
    };
})();
