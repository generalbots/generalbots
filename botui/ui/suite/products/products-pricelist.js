/* Price-list form: typed JSON for the hyphenated API, localized feedback and
   refresh of the filtered table, summary count and comparison list cache. */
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
    if (root && typeof root.__gbProductsPricelistDispose === "function") root.__gbProductsPricelistDispose();
    let disposed = false;
    let unsubscribe = null;
    const rootListeners = [];

    function isLive() {
        if (disposed) return false;
        if (helpers.isLiveRoot) return helpers.isLiveRoot(root);
        if (root && root.isConnected === false) return false;
        if (root && root !== document && root !== document.body && typeof document.contains === "function" && root.isConnected !== true && !document.contains(root)) return false;
        return true;
    }

    function belongsToRoot(node) {
        if (!node) return false;
        if (!root || root === document || root === document.body || root === document.documentElement) return true;
        if (node === root) return true;
        return typeof root.contains === "function" && root.contains(node);
    }

    function listen(target, type, handler, options) {
        if (!target || typeof target.addEventListener !== "function") return;
        target.addEventListener(type, handler, options);
        rootListeners.push({ target, type, handler, options });
    }

    function t(key, fallback) {
        return typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
    }

    function findForm(event) {
        var candidates = [];
        if (event && event.target && event.target.closest) candidates.push(event.target);
        if (event && event.detail && event.detail.elt && event.detail.elt.closest) {
            candidates.push(event.detail.elt);
        }
        for (var i = 0; i < candidates.length; i += 1) {
            var form = candidates[i].closest("form[data-products-pricelist-form]");
            if (form && belongsToRoot(form)) return form;
        }
        return null;
    }

    function prepareRequest(event) {
        var form = findForm(event);
        if (!form || !event || !event.detail || !event.detail.parameters) return;
        var params = event.detail.parameters;
        params.name = String(params.name === null || params.name === undefined ? "" : params.name).trim();
        var isEdit = !!form.getAttribute("hx-put");
        if (params.description !== undefined) {
            var description = String(params.description || "").trim();
            if (description === "") delete params.description;
            else params.description = description;
            if (isEdit && description === "") params.description = null;
        }
        if (params.currency !== undefined) {
            params.currency = String(params.currency || "USD").trim().toUpperCase();
        }
        ["valid_from", "valid_until"].forEach(function (field) {
            if (params[field] === undefined) return;
            var value = String(params[field] || "").trim();
            if (value === "") delete params[field];
            else params[field] = value;
            if (isEdit && value === "") params[field] = null;
        });
        if (params.discount_percent !== undefined) {
            var raw = String(params.discount_percent || "").trim();
            if (raw === "") {
                delete params.discount_percent;
            } else {
                var number = Number(raw);
                params.discount_percent = Number.isFinite(number) ? number : raw;
            }
        }
        if (params.customer_group !== undefined) {
            var group = String(params.customer_group || "").trim();
            params.customer_group = group === "" ? null : group;
        }
        ["is_default", "is_active"].forEach(function (name) {
            var box = form.querySelector('input[type="checkbox"][name="' + name + '"]');
            if (box) params[name] = !!box.checked;
        });
        delete params.price_list_type;
        delete params.default_markup;
    }

    function responseMessage(xhr) {
        if (xhr) {
            try {
                var data = JSON.parse(xhr.responseText || "{}");
                if (data && (data.message || data.error || data.detail)) {
                    return String(data.message || data.error || data.detail);
                }
            } catch (error) {
                window.console.warn("price list error response", error);
            }
        }
        return t("products-pricelist-save-failed", "Could not save price list");
    }

    function clearFormError(form) {
        var errorNode = form.querySelector("[data-products-pricelist-error]");
        if (!errorNode) return;
        errorNode.textContent = "";
        errorNode.hidden = true;
    }

    function showFormError(form, message, xhr) {
        clearFormError(form);
        var errorNode = form.querySelector("[data-products-pricelist-error]");
        if (errorNode) {
            errorNode.textContent = message;
            errorNode.hidden = false;
        }
        var field = "";
        if (xhr) {
            try {
                var data = JSON.parse(xhr.responseText || "{}");
                if (data && data.field) field = String(data.field);
            } catch (error) {
                window.console.warn("price list field error", error);
            }
        }
        var target = field
            ? form.querySelector('[name="' + field.replace(/["\\]/g, "") + '"]')
            : errorNode;
        if (target && typeof target.focus === "function") target.focus({ preventScroll: true });
    }

    function refreshTable() {
        if (!isLive() || !window.htmx || typeof window.htmx.ajax !== "function") return;
        var scope = root && typeof root.querySelector === "function" ? root : document;
        var select = scope.querySelector('#products-pricelists-view select[name="currency"]');
        var currency = select ? String(select.value || "") : "";
        var url = "/api/ui/products/pricelists";
        if (currency && currency.toLowerCase() !== "all") {
            url += "?currency=" + encodeURIComponent(currency);
        }
        var body = scope.querySelector('[id="pricelists-table-body"]');
        window.htmx.ajax("GET", url, { target: body || "#pricelists-table-body", swap: "innerHTML" });
        var stat = scope.querySelector('[hx-get="/api/ui/products/stats/pricelists"]');
        window.htmx.ajax("GET", "/api/ui/products/stats/pricelists", {
            target: stat || '[hx-get="/api/ui/products/stats/pricelists"]',
            swap: "innerHTML"
        });
    }

    function handleResponse(event) {
        if (!isLive()) return;
        var form = findForm(event);
        if (!form) return;
        var detail = event && event.detail;
        var xhr = detail && detail.xhr;
        if (detail && detail.successful && xhr && (xhr.status < 200 || xhr.status >= 400)) {
            detail.successful = false;
        }
        if (detail && detail.successful) {
            clearFormError(form);
            if (typeof window.showProductsToast === "function") {
                window.showProductsToast(t("products-pricelist-saved", "Price list saved"), "success");
            }
            if (typeof window.closeProductsModal === "function") window.closeProductsModal();
            refreshTable();
            if (typeof window.productsPriceListsChanged === "function") {
                window.productsPriceListsChanged();
            }
        } else {
            var message = responseMessage(xhr);
            showFormError(form, message, xhr);
            if (typeof window.showProductsToast === "function") {
                window.showProductsToast(message, "error", form);
            }
        }
    }

    // #4400 — document.addEventListener("htmx:configRequest", ...) is root-scoped below.
    listen(root, "htmx:configRequest", function (event) {
        if (!isLive() || !findForm(event)) return;
        prepareRequest(event);
    });
    listen(root, "htmx:afterRequest", function (event) {
        if (!isLive() || !findForm(event)) return;
        handleResponse(event);
    });

    function csrfToken() {
        try {
            var match = String(document.cookie || "").match(/(?:^|;\s*)csrf_token=([^;]+)/);
            return match ? decodeURIComponent(match[1]) : "";
        } catch (error) {
            return "";
        }
    }

    function deleteError(xhr) {
        if (xhr) {
            try {
                var data = JSON.parse(xhr.responseText || "{}");
                if (data && (data.message || data.error || data.detail)) {
                    return String(data.message || data.error || data.detail);
                }
            } catch (error) {}
        }
        return t("products-pricelist-delete-failed", "Could not delete price list");
    }

    function deletePriceList(id, trigger) {
        if (!isLive() || !id) return;
        if (!window.confirm(t("products-pricelist-delete-confirm", "Delete this price list?"))) return;
        if (trigger) trigger.disabled = true;
        var headers = {};
        var csrf = csrfToken();
        if (csrf) headers["X-CSRF-Token"] = csrf;
        fetch("/api/products/price-lists/" + encodeURIComponent(id), {
            method: "DELETE",
            credentials: "same-origin",
            headers: headers
        }).then(function (response) {
            if (!isLive()) return;
            if (!response.ok) {
                return response.text().then(function (text) {
                    throw { responseText: text };
                });
            }
            if (typeof window.showProductsToast === "function") {
                window.showProductsToast(t("products-pricelist-deleted", "Price list deleted"), "success", trigger);
            }
            refreshTable();
            if (typeof window.productsPriceListsChanged === "function") {
                window.productsPriceListsChanged();
            }
        }).catch(function (error) {
            if (!isLive()) return;
            if (trigger) trigger.disabled = false;
            var message = deleteError(error && error.responseText ? error : null);
            if (typeof window.showProductsToast === "function") {
                window.showProductsToast(message, "error", trigger);
            }
        });
    }

    listen(root, "click", function (event) {
        if (!isLive()) return;
        var trigger = event.target && event.target.closest ? event.target.closest("[data-delete-pricelist]") : null;
        if (!trigger) return;
        event.preventDefault();
        deletePriceList(trigger.getAttribute("data-delete-pricelist"), trigger);
    });

    function dispose() {
        if (disposed) return;
        disposed = true;
        rootListeners.splice(0).reverse().forEach(function (entry) {
            try {
                entry.target.removeEventListener(entry.type, entry.handler, entry.options);
            } catch (error) {
                if (window.console && console.warn) console.warn("products pricelist cleanup", error);
            }
        });
        if (root && root.__gbProductsPricelistDispose === dispose) delete root.__gbProductsPricelistDispose;
        if (typeof unsubscribe === "function") {
            try { unsubscribe(); } catch (error) {
                if (window.console && console.warn) console.warn("products pricelist dispose", error);
            }
            unsubscribe = null;
        }
    }

    if (root && root.nodeType === 1) root.__gbProductsPricelistDispose = dispose;
    if (helpers.registerDispose) {
        unsubscribe = helpers.registerDispose(root, dispose);
    } else if (window.GBAppLifecycle && typeof window.GBAppLifecycle.instanceId === "function" &&
        typeof window.GBAppLifecycle.onDispose === "function") {
        var instance = window.GBAppLifecycle.instanceId(root);
        if (instance) unsubscribe = window.GBAppLifecycle.onDispose(instance, dispose);
    }
})();
