/* Categories management: list/create/edit/delete and synchronize the catalog
   filter/product form options with the managed categories. */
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
    if (root && typeof root.__gbProductsCategoriesDispose === "function") root.__gbProductsCategoriesDispose();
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

    function scopeQuery(selector) {
        if (root && typeof root.querySelector === "function") return root.querySelector(selector);
        return document.querySelector(selector);
    }

    function csrfToken() {
        try {
            const match = String(document.cookie || "").match(/(?:^|;\s*)csrf_token=([^;]+)/);
            return match ? decodeURIComponent(match[1]) : "";
        } catch (error) {
            return "";
        }
    }

    function findForm(event) {
        const candidates = [];
        if (event && event.target && event.target.closest) candidates.push(event.target);
        if (event && event.detail && event.detail.elt && event.detail.elt.closest) {
            candidates.push(event.detail.elt);
        }
        for (let i = 0; i < candidates.length; i += 1) {
            const form = candidates[i].closest("form[data-products-category-form]");
            if (form) return form;
        }
        return null;
    }

    function prepareRequest(event) {
        const form = findForm(event);
        const detail = event && event.detail;
        if (!form || !detail || !detail.parameters) return;
        const params = detail.parameters;
        params.name = String(params.name === null || params.name === undefined ? "" : params.name).trim();
        if (params.description !== undefined) {
            const description = String(params.description || "").trim();
            params.description = description === "" ? null : description;
        }
        if (params.status !== undefined) {
            params.is_active = params.status === "active";
            delete params.status;
        }
        delete params.image_url;
        delete params.sort_order;
    }

    function parseMessage(xhr, fallbackKey, fallbackText) {
        let message = "";
        let field = "";
        if (xhr) {
            try {
                const data = JSON.parse(xhr.responseText || "{}");
                if (data) {
                    message = data.message || data.error || data.detail || "";
                    field = data.field || "";
                }
            } catch (error) {}
        }
        if (!message) message = t(fallbackKey, fallbackText);
        return { message: String(message), field: String(field || "") };
    }

    function clearFormError(form) {
        const errorEl = form.querySelector("[data-products-category-form-error]");
        if (errorEl) {
            errorEl.textContent = "";
            errorEl.hidden = true;
        }
    }

    function showFormError(form, message, fieldName) {
        clearFormError(form);
        const errorEl = form.querySelector("[data-products-category-form-error]");
        if (errorEl) {
            errorEl.textContent = message;
            errorEl.hidden = false;
        }
        let target = null;
        if (fieldName) {
            try {
                target = form.querySelector('[name="' + fieldName.replace(/["\\]/g, "") + '"]');
            } catch (error) {}
        }
        if (target) target.setAttribute("aria-invalid", "true");
        if (target && typeof target.focus === "function") target.focus({ preventScroll: true });
        else if (errorEl && typeof errorEl.focus === "function") errorEl.focus({ preventScroll: true });
    }

    function refreshTable() {
        if (!isLive() || !window.htmx || typeof window.htmx.ajax !== "function") return;
        const target = scopeQuery('[id="categories-table-body"]');
        window.htmx.ajax("GET", "/api/ui/products/categories", {
            target: target || "#categories-table-body",
            swap: "innerHTML"
        });
    }

    function replaceSelectOptions(select, allLabel, includeAll, blankLabel) {
        if (!select) return;
        const current = select.value;
        select.replaceChildren();
        if (includeAll) {
            const all = document.createElement("option");
            all.value = "all";
            all.textContent = allLabel || t("products-cat-all", "All Categories");
            select.appendChild(all);
        } else if (blankLabel) {
            const blank = document.createElement("option");
            blank.value = "";
            blank.textContent = blankLabel;
            blank.setAttribute("data-i18n", "products-select-category");
            select.appendChild(blank);
        }
    }

    function applyCategories(categories) {
        if (!Array.isArray(categories) || categories.length === 0) return;
        const filter = scopeQuery('#products-catalog-view .list-filters select[name="category"]');
        if (filter) {
            const current = filter.value;
            replaceSelectOptions(filter, t("products-cat-all", "All Categories"), true, "");
            categories.forEach(function (category) {
                const option = document.createElement("option");
                option.value = String(category.id);
                option.textContent = category.name || String(category.id);
                filter.appendChild(option);
            });
            filter.value = Array.prototype.some.call(filter.options, function (option) {
                return option.value === current;
            }) ? current : "all";
        }
        ["#products-modal-content #product-category", "#products-modal-content #product-edit-category"].forEach(function (selector) {
            const productSelect = scopeQuery(selector);
            if (!productSelect) return;
            const current = productSelect.value;
            replaceSelectOptions(productSelect, "", false, t("products-select-category", "Select category..."));
            categories.forEach(function (category) {
                const option = document.createElement("option");
                option.value = String(category.id);
                option.textContent = category.name || String(category.id);
                productSelect.appendChild(option);
            });
            productSelect.value = Array.prototype.some.call(productSelect.options, function (option) {
                return option.value === current;
            }) ? current : "";
        });
    }

    function loadCategories() {
        if (!isLive() || typeof fetch !== "function") return Promise.resolve();
        return fetch("/api/products/categories", { credentials: "same-origin" }).then(function (response) {
            if (!response.ok || !isLive()) return null;
            return response.json();
        }).then(function (categories) {
            if (!isLive() || !categories) return;
            applyCategories(categories);
        }).catch(function () {});
    }

    function handleResponse(event) {
        if (!isLive()) return;
        const form = findForm(event);
        if (!form) return;
        const detail = event && event.detail;
        const xhr = detail && detail.xhr;
        const successful = !!(detail && detail.successful && (!xhr || (xhr.status >= 200 && xhr.status < 400)));
        if (successful) {
            clearFormError(form);
            if (typeof window.showProductsToast === "function") {
                window.showProductsToast(t("products-category-saved", "Category saved"), "success", form);
            }
            if (typeof window.closeProductsModal === "function") window.closeProductsModal(form);
            refreshTable();
            loadCategories();
            return;
        }
        const parsed = parseMessage(xhr, "products-category-save-failed", "Could not save category");
        showFormError(form, parsed.message, parsed.field);
        if (typeof window.showProductsToast === "function") {
            window.showProductsToast(parsed.message, "error", form);
        }
    }

    function deleteCategory(id, trigger) {
        if (!isLive() || !id) return;
        if (!window.confirm(t("products-category-delete-confirm", "Delete this category?"))) return;
        if (trigger) trigger.disabled = true;
        const headers = {};
        const csrf = csrfToken();
        if (csrf) headers["X-CSRF-Token"] = csrf;
        fetch("/api/products/categories/" + encodeURIComponent(id), {
            method: "DELETE",
            credentials: "same-origin",
            headers: headers
        }).then(function (response) {
            if (!isLive()) return;
            if (!response.ok) {
                return response.text().then(function (text) { throw { responseText: text }; });
            }
            if (typeof window.showProductsToast === "function") {
                window.showProductsToast(t("products-category-deleted", "Category deleted"), "success", trigger);
            }
            refreshTable();
            loadCategories();
        }).catch(function (error) {
            if (!isLive()) return;
            if (trigger) trigger.disabled = false;
            const parsed = parseMessage(error && error.responseText ? error : null, "products-category-delete-failed", "Could not delete category");
            if (typeof window.showProductsToast === "function") {
                window.showProductsToast(parsed.message, "error", trigger);
            }
        });
    }

    listen(root, "htmx:configRequest", function (event) {
        if (!isLive() || !findForm(event)) return;
        prepareRequest(event);
    });
    listen(root, "htmx:afterRequest", function (event) {
        if (!isLive() || !findForm(event)) return;
        handleResponse(event);
    });
    listen(root, "htmx:afterSwap", function (event) {
        if (!isLive()) return;
        const modal = scopeQuery("#products-modal-content");
        if (modal && modal.querySelector && modal.querySelector("form")) loadCategories();
    });
    listen(root, "click", function (event) {
        if (!isLive()) return;
        const trigger = event.target && event.target.closest ? event.target.closest("[data-delete-category]") : null;
        if (!trigger) return;
        event.preventDefault();
        deleteCategory(trigger.getAttribute("data-delete-category"), trigger);
    });

    function dispose() {
        if (disposed) return;
        disposed = true;
        rootListeners.splice(0).reverse().forEach(function (entry) {
            try {
                entry.target.removeEventListener(entry.type, entry.handler, entry.options);
            } catch (error) {
                if (window.console && console.warn) console.warn("products categories cleanup", error);
            }
        });
        if (root && root.__gbProductsCategoriesDispose === dispose) delete root.__gbProductsCategoriesDispose;
        if (typeof unsubscribe === "function") {
            try { unsubscribe(); } catch (error) {
                if (window.console && console.warn) console.warn("products categories dispose", error);
            }
            unsubscribe = null;
        }
    }

    if (root && root.nodeType === 1) root.__gbProductsCategoriesDispose = dispose;
    if (helpers.registerDispose) {
        unsubscribe = helpers.registerDispose(root, dispose);
    } else if (window.GBAppLifecycle && typeof window.GBAppLifecycle.instanceId === "function" &&
        typeof window.GBAppLifecycle.onDispose === "function") {
        const instance = window.GBAppLifecycle.instanceId(root);
        if (instance) unsubscribe = window.GBAppLifecycle.onDispose(instance, dispose);
    }
    loadCategories();
})();
