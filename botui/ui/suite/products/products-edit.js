(function () {
    "use strict";

    const helpers = window.GBProductsWindow || {};
    function detectFallbackRoot() {
        const script = document.currentScript;
        if (script && script.closest) {
            const host = script.closest(".window-element, .window-element-glass, .window");
            if (host) return host;
            const content = script.closest(".gb-window-content");
            if (content) return content;
        }
        return document;
    }
    const root = (helpers.detectRoot && helpers.detectRoot()) || detectFallbackRoot();
    if (root && typeof root.__gbProductsEditDispose === "function") root.__gbProductsEditDispose();
    let disposed = false;
    let unsubscribe = null;
    const rootListeners = [];

    function t(key, fallback) {
        return typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
    }

    function isLive() {
        if (disposed) return false;
        if (helpers.isLiveRoot) return helpers.isLiveRoot(root);
        if (root && root.isConnected === false) return false;
        if (root && root !== document && root !== document.body && typeof document.contains === "function" && root.isConnected !== true && !document.contains(root)) return false;
        return true;
    }

    function listen(target, type, handler, options) {
        if (!target || typeof target.addEventListener !== "function") return;
        target.addEventListener(type, handler, options);
        rootListeners.push({ target, type, handler, options });
    }

    function belongsToRoot(node) {
        if (!node) return false;
        if (!root || root === document || root === document.body || root === document.documentElement) return true;
        if (node === root) return true;
        return typeof root.contains === "function" && root.contains(node);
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
            if (form && belongsToRoot(form)) return form;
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
        var scope = root && typeof root.querySelector === "function" ? root : document;
        var target = scope.querySelector(selector);
        if (target && window.htmx) {
            window.htmx.ajax("GET", "/api/ui/products/stats/" + name, {
                target: target,
                swap: "innerHTML"
            });
        }
    }

    function refreshCatalog() {
        var entry = window.__gbProductsRegistry && typeof window.__gbProductsRegistry.entryForRoot === "function"
            ? window.__gbProductsRegistry.entryForRoot(root)
            : null;
        if (entry && typeof entry.refresh === "function") {
            entry.refresh();
        } else if (typeof window.refreshProductsView === "function") {
            window.refreshProductsView(root);
        } else if (window.htmx) {
            window.htmx.ajax("GET", "/api/ui/products/items", {
                target: (root && typeof root.querySelector === "function" && root.querySelector('[id="products-grid"]')) || "#products-grid",
                swap: "innerHTML"
            });
        }
        refreshStat("total-products");
        refreshStat("active");
    }

    function handleEditResponse(event) {
        if (!isLive()) return;
        var form = findForm(event);
        if (!form) return;
        var detail = event && event.detail;
        var xhr = detail && detail.xhr;
        var successful = !!(detail && detail.successful && (!xhr || (xhr.status >= 200 && xhr.status < 400)));
        if (successful) {
            clearFormError(form);
            if (typeof window.showProductsToast === "function") {
                window.showProductsToast(t("products-updated-success", "Product updated"), "success", form);
            }
            if (typeof window.closeProductsModal === "function") window.closeProductsModal(form);
            refreshCatalog();
        } else {
            showFormError(form, xhr);
        }
    }

    window.productsHandleEditResponse = function (event) {
        if (!isLive()) return;
        handleEditResponse(event);
    };

    listen(root, "htmx:configRequest", function (event) {
        if (!isLive() || !findForm(event)) return;
        window.productsPrepareEditRequest(event);
    });
    listen(root, "htmx:afterRequest", function (event) {
        if (!isLive() || !findForm(event)) return;
        handleEditResponse(event);
    });

    function dispose() {
        if (disposed) return;
        disposed = true;
        rootListeners.splice(0).reverse().forEach(function (entry) {
            try {
                entry.target.removeEventListener(entry.type, entry.handler, entry.options);
            } catch (error) {
                if (window.console && console.warn) console.warn("products edit cleanup", error);
            }
        });
        if (root && root.__gbProductsEditDispose === dispose) delete root.__gbProductsEditDispose;
        if (typeof unsubscribe === "function") {
            try { unsubscribe(); } catch (error) {
                if (window.console && console.warn) console.warn("products edit dispose", error);
            }
            unsubscribe = null;
        }
    }

    if (root && root.nodeType === 1) root.__gbProductsEditDispose = dispose;
    if (helpers.registerDispose) {
        unsubscribe = helpers.registerDispose(root, dispose);
    } else if (window.GBAppLifecycle && typeof window.GBAppLifecycle.instanceId === "function" &&
        typeof window.GBAppLifecycle.onDispose === "function") {
        var instance = window.GBAppLifecycle.instanceId(root);
        if (instance) unsubscribe = window.GBAppLifecycle.onDispose(instance, dispose);
    }
})();
