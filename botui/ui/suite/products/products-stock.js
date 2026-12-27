/* Stock adjustment modal: sends the typed movement payload, surfaces the
   localized error inline and refreshes the catalog when stock changes. */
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
    if (root && typeof root.__gbProductsStockDispose === "function") root.__gbProductsStockDispose();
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

    function findForm(event) {
        const candidates = [];
        if (event && event.target && event.target.closest) candidates.push(event.target);
        if (event && event.detail && event.detail.elt && event.detail.elt.closest) {
            candidates.push(event.detail.elt);
        }
        for (let i = 0; i < candidates.length; i += 1) {
            const form = candidates[i].closest("form[data-stock-form]");
            if (form) return form;
        }
        return null;
    }

    function prepareStockRequest(event) {
        const form = findForm(event);
        const detail = event && event.detail;
        if (!form || !detail || !detail.parameters) return;
        const params = detail.parameters;
        const raw = params.quantity === null || params.quantity === undefined ? "" : String(params.quantity).trim();
        const quantity = raw === "" ? NaN : Number(raw);
        const errorEl = form.querySelector("[data-products-stock-error]");
        if (!isFinite(quantity) || Math.floor(quantity) !== quantity) {
            if (errorEl) {
                errorEl.textContent = t("error-product-invalid-quantity", "Enter a stock quantity of zero or more.");
                errorEl.hidden = false;
            }
            if (typeof event.preventDefault === "function") event.preventDefault();
            return;
        }
        params.quantity = quantity;
        params.movement_type = String(params.movement_type || "in");
        const notes = params.notes === null || params.notes === undefined ? "" : String(params.notes).trim();
        params.notes = notes === "" ? null : notes;
        if (errorEl) {
            errorEl.textContent = "";
            errorEl.hidden = true;
        }
    }

    function parseError(xhr) {
        let message = "";
        if (xhr) {
            try {
                const data = JSON.parse(xhr.responseText || "{}");
                if (data) message = data.message || data.error || data.detail || "";
            } catch (error) {}
        }
        if (!message) message = t("products-stock-save-failed", "Could not update stock");
        return message;
    }

    function refreshStat(name) {
        if (!window.htmx || typeof window.htmx.ajax !== "function") return;
        const scope = root && typeof root.querySelector === "function" ? root : document;
        const selector = '[hx-get="/api/ui/products/stats/' + name + '"]';
        const target = scope.querySelector(selector);
        if (!target) return;
        window.htmx.ajax("GET", "/api/ui/products/stats/" + name, { target: target, swap: "innerHTML" });
    }

    function refreshCatalog() {
        const entry = window.__gbProductsRegistry && typeof window.__gbProductsRegistry.entryForRoot === "function"
            ? window.__gbProductsRegistry.entryForRoot(root)
            : null;
        if (entry && typeof entry.refresh === "function") {
            entry.refresh();
        } else if (typeof window.refreshProductsView === "function") {
            window.refreshProductsView(root);
        } else if (window.htmx && typeof window.htmx.ajax === "function") {
            const scope = root && typeof root.querySelector === "function" ? root : document;
            window.htmx.ajax("GET", "/api/ui/products/items", {
                target: scope.querySelector('[id="products-grid"]') || "#products-grid",
                swap: "innerHTML"
            });
        }
        refreshStat("total-products");
        refreshStat("active");
    }

    function handleStockResponse(event) {
        if (!isLive()) return;
        const form = findForm(event);
        if (!form) return;
        const detail = event && event.detail;
        const xhr = detail && detail.xhr;
        const successful = !!(detail && detail.successful && (!xhr || (xhr.status >= 200 && xhr.status < 400)));
        if (successful) {
            const errorEl = form.querySelector("[data-products-stock-error]");
            if (errorEl) {
                errorEl.textContent = "";
                errorEl.hidden = true;
            }
            if (typeof window.showProductsToast === "function") {
                window.showProductsToast(t("products-stock-saved", "Stock updated"), "success", form);
            }
            if (typeof window.closeProductsModal === "function") window.closeProductsModal(form);
            refreshCatalog();
            return;
        }
        const message = parseError(xhr);
        const errorEl = form.querySelector("[data-products-stock-error]");
        if (errorEl) {
            errorEl.textContent = message;
            errorEl.hidden = false;
        }
        if (typeof window.showProductsToast === "function") {
            window.showProductsToast(message, "error", form);
        }
    }

    listen(root, "htmx:configRequest", function (event) {
        if (!isLive() || !findForm(event)) return;
        prepareStockRequest(event);
    });
    listen(root, "htmx:afterRequest", function (event) {
        if (!isLive() || !findForm(event)) return;
        handleStockResponse(event);
    });

    function dispose() {
        if (disposed) return;
        disposed = true;
        rootListeners.splice(0).reverse().forEach(function (entry) {
            try {
                entry.target.removeEventListener(entry.type, entry.handler, entry.options);
            } catch (error) {
                if (window.console && console.warn) console.warn("products stock cleanup", error);
            }
        });
        if (root && root.__gbProductsStockDispose === dispose) delete root.__gbProductsStockDispose;
        if (typeof unsubscribe === "function") {
            try { unsubscribe(); } catch (error) {
                if (window.console && console.warn) console.warn("products stock dispose", error);
            }
            unsubscribe = null;
        }
    }

    if (root && root.nodeType === 1) root.__gbProductsStockDispose = dispose;
    if (helpers.registerDispose) {
        unsubscribe = helpers.registerDispose(root, dispose);
    } else if (window.GBAppLifecycle && typeof window.GBAppLifecycle.instanceId === "function" &&
        typeof window.GBAppLifecycle.onDispose === "function") {
        const instance = window.GBAppLifecycle.instanceId(root);
        if (instance) unsubscribe = window.GBAppLifecycle.onDispose(instance, dispose);
    }
})();
