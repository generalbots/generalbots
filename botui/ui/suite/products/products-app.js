/* #4400 — Products window bindings. All listeners belong to one mounted
   Products root; a single idempotent disposer releases listeners, toasts and
   pending UI completions for the exact owning window instance. */
(function () {
    "use strict";
    var helpers = window.GBProductsWindow || {};
    var detectRoot = helpers.detectRoot;
    var rootForNode = helpers.rootForNode;
    var byId = helpers.byId;
    var rootIsLive = helpers.isLiveRoot;
    var registerDispose = helpers.registerDispose;

    function t(key, fallback, params) {
        var text = typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
        text = text || fallback;
        if (params && typeof params === "object") {
            Object.keys(params).forEach(function (name) {
                text = String(text).split("{" + name + "}").join(String(params[name]));
            });
        }
        return text;
    }

    function localRoot() {
        return detectRoot ? detectRoot() : document;
    }

    var registry = window.__gbProductsRegistry;
    if (!registry || !Array.isArray(registry.entries)) {
        registry = window.__gbProductsRegistry = { entries: [] };
    }
    registry.detectRoot = localRoot;
    registry.byId = byId || function (root, id) {
        return root && root.querySelector ? root.querySelector('[id="' + id + '"]') : null;
    };
    registry.isLiveRoot = rootIsLive || function () { return true; };
    registry.rootForNode = rootForNode || function (node) {
        if (!node || node.nodeType === 9) return null;
        var el = node.nodeType === 1 ? node : node.parentElement;
        return el && el.closest ? (el.closest(".window-element, .window-element-glass, .window") || el.closest(".gb-window-content")) : null;
    };
    registry.entryForRoot = function (root) {
        for (var i = 0; i < registry.entries.length; i += 1) {
            if (registry.entries[i].root === root) return registry.entries[i];
        }
        return null;
    };
    registry.live = function (entry) {
        if (!entry || entry.disposed) return false;
        if (rootIsLive) return rootIsLive(entry.root);
        return !(entry.root && entry.root.isConnected === false);
    };
    registry.activeEntry = function (scope) {
        var root = null;
        if (scope && scope.nodeType === 1) root = registry.rootForNode(scope);
        if (scope && scope.nodeType === 9) root = scope;
        if (root) {
            var direct = registry.entryForRoot(root);
            if (registry.live(direct)) return direct;
        }
        var wm = window.WindowManager;
        if (wm && wm.activeWindowId && document.getElementById) {
            var activeWin = document.getElementById("window-" + wm.activeWindowId);
            if (activeWin) {
                var winEntry = registry.entryForRoot(activeWin);
                if (registry.live(winEntry)) return winEntry;
            }
        }
        var active = document.activeElement;
        if (active && active !== document.body) {
            var activeEntry = registry.entryForRoot(registry.rootForNode(active));
            if (registry.live(activeEntry)) return activeEntry;
        }
        var focused = document.querySelector ? document.querySelector(".window-focused") : null;
        if (focused) {
            var focusedEntry = registry.entryForRoot(focused);
            if (registry.live(focusedEntry)) return focusedEntry;
        }
        for (var i = registry.entries.length - 1; i >= 0; i -= 1) {
            if (registry.live(registry.entries[i])) return registry.entries[i];
        }
        return null;
    };
    registry.registerDispose = function (root, dispose) {
        if (typeof registerDispose === "function") return registerDispose(root, dispose);
        return function () {};
    };

    function productsErrorMessage(xhr) {
        if (!xhr) return t("products-error-request", "Request failed");
        if (xhr.status === 0) return t("products-error-network", "Network error. Please check your connection.");
        try {
            var data = JSON.parse(xhr.responseText || "{}");
            if (data && (data.message || data.error || data.detail)) {
                return String(data.message || data.error || data.detail);
            }
        } catch (e) {}
        var text = (xhr.responseText || "").replace(/<[^>]+>/g, " ").replace(/\s+/g, " ").trim();
        if (text && text.length < 180) return text;
        return t("products-error-request-status", "Request failed ({status})", { status: xhr.status });
    }

    function showProductsToast(message, type, scope) {
        var found = registry.activeEntry(scope);
        if (found && typeof found.showToast === "function") found.showToast(message, type);
    }

    function openProductsModal(trigger) {
        var found = registry.activeEntry(trigger);
        if (found && typeof found.openModal === "function") found.openModal(trigger);
    }

    function closeProductsModal(scope) {
        var found = registry.activeEntry(scope);
        if (found && typeof found.closeModal === "function") found.closeModal();
    }

    function refreshProductsView(scope) {
        var found = registry.activeEntry(scope);
        return found && typeof found.refresh === "function" ? found.refresh() : undefined;
    }

    window.productsErrorMessage = productsErrorMessage;
    window.showProductsToast = showProductsToast;
    window.openProductsModal = openProductsModal;
    window.closeProductsModal = closeProductsModal;
    window.refreshProductsView = refreshProductsView;
    window.GBProductsApp = {
        openModal: openProductsModal,
        closeModal: closeProductsModal,
        showToast: showProductsToast,
        errorMessage: productsErrorMessage,
        refreshView: refreshProductsView,
        registry: registry,
        mount: mount
    };

    function mount() {
        var root = localRoot();
        var prior = registry.entryForRoot(root);
        if (prior && typeof prior.dispose === "function") prior.dispose();

        var disposed = false;
        var unsubscribe = null;
        var toastTimer = null;
        var productsModalTrigger = null;
        var rootListeners = [];
        var entry = {
            root: root,
            disposed: false,
            showToast: null,
            openModal: null,
            closeModal: null,
            refresh: null,
            dispose: null
        };

        function isLive() {
            return !disposed && rootIsLive(root) && registry.entryForRoot(root) === entry;
        }

        function activateTab(view) {
            if (!view) return;
            var tab = root && root.querySelector ? root.querySelector('.products-tab[data-view="' + view + '"]') : null;
            if (tab) {
                if (!tab.classList.contains("active")) tab.click();
                return;
            }
            queryAll(".products-tab").forEach(function (item) {
                item.classList.toggle("active", item.dataset.view === view);
                item.setAttribute("aria-pressed", String(item.dataset.view === view));
            });
            queryAll(".products-view").forEach(function (item) { item.classList.remove("active"); });
            var targetView = byId(root, "products-" + view + "-view");
            if (targetView) targetView.classList.add("active");
        }

        function openProductsDeepLink() {
            if (!isLive() || typeof window === "undefined" || !window.location) return;
            var params;
            try {
                params = new URLSearchParams(window.location.search || "");
            } catch (_e) {
                return;
            }
            var view = params.get("view");
            if (view) activateTab(view);
            var productId = params.get("product") || params.get("product_id");
            function loadModal(url, content) {
                if (!content || !window.htmx || typeof window.htmx.ajax !== "function") return;
                var request;
                try {
                    request = window.htmx.ajax("GET", url, { target: content, swap: "innerHTML" });
                } catch (_e) {
                    return;
                }
                if (request && typeof request.then === "function") {
                    request.then(function () {
                        if (isLive()) openModal(null);
                    }).catch(function () {});
                } else if (isLive()) {
                    openModal(null);
                }
            }
            if (productId) {
                activateTab("catalog");
                loadModal("/api/ui/products/items/" + encodeURIComponent(productId) + "/detail",
                    byId(root, "products-modal-content"));
            }
            var priceListId = params.get("price_list_id") || params.get("price_list");
            if (priceListId) {
                activateTab("pricelists");
                loadModal("/api/ui/products/pricelists/" + encodeURIComponent(priceListId) + "/edit",
                    byId(root, "products-modal-content"));
            }
        }

        function listen(target, type, handler, options) {
            if (!target || typeof target.addEventListener !== "function") return;
            target.addEventListener(type, handler, options);
            rootListeners.push({ target: target, type: type, handler: handler, options: options });
        }

        function queryAll(selector) {
            if (!root || typeof root.querySelectorAll !== "function") return [];
            return Array.prototype.slice.call(root.querySelectorAll(selector));
        }

        function ownsNode(node) {
            if (!node) return false;
            if (root && root !== document && root !== document.body && root !== document.documentElement) {
                if (node === root) return true;
                return typeof root.contains === "function" ? root.contains(node) : false;
            }
            var el = node.nodeType === 1 ? node : node.parentElement;
            if (!el || !el.closest) return false;
            var marker = el.closest(".products-container, .products-modal, #products-modal, #products-toast");
            return !!marker && root && typeof root.contains === "function" ? root.contains(marker) : !!marker;
        }

        function requestOwned(evt) {
            if (!isLive()) return false;
            var detail = (evt && evt.detail) || {};
            var requester = detail.elt || detail.target || (evt && evt.target);
            if (!requester || requester.nodeType === 9) return false;
            return ownsNode(requester);
        }

        function eventOwned(evt) {
            if (!isLive()) return false;
            var origin = evt && evt.target;
            if (!origin) return false;
            if (origin.nodeType === 9 || origin === document.body || origin === window) {
                var active = document.activeElement;
                return !!active && active !== document.body && ownsNode(active);
            }
            return ownsNode(origin);
        }

        function rememberTrigger(node) {
            if (node && node.nodeType === 1 && ownsNode(node)) productsModalTrigger = node;
        }

        function showToast(message, type) {
            if (!isLive()) return;
            var el = byId(root, "products-toast");
            if (!el) return;
            el.textContent = message || t("products-toast-generic", "Something went wrong");
            el.dataset.tone = type === "success" ? "success" : (type === "info" ? "info" : "error");
            el.style.display = "block";
            clearTimeout(toastTimer);
            toastTimer = setTimeout(function () {
                toastTimer = null;
                if (!isLive()) return;
                var current = byId(root, "products-toast");
                if (current) current.style.display = "none";
            }, 4500);
        }

        function openModal(trigger) {
            if (!isLive()) return;
            if (trigger) rememberTrigger(trigger);
            var modal = byId(root, "products-modal");
            if (!modal) return;
            var panel = modal.querySelector(".products-modal-content");
            if (!panel) return;
            var title = panel.querySelector(".product-form-title, h2, h3");
            panel.setAttribute("aria-label", title?.textContent.trim() || t("products-title", "Products"));
            modal.classList.add("open");
            panel.scrollTop = 0;
            panel.focus({ preventScroll: true });
        }

        function closeModal() {
            if (disposed) return;
            var modal = byId(root, "products-modal");
            if (modal) modal.classList.remove("open");
            var trigger = productsModalTrigger;
            productsModalTrigger = null;
            if (isLive() && trigger && trigger.isConnected !== false && ownsNode(trigger) && typeof trigger.focus === "function") {
                trigger.focus({ preventScroll: true });
            }
        }

        function loadProductFilter() {
            if (!isLive() || !window.htmx || typeof window.htmx.ajax !== "function") return;
            var catalog = byId(root, "products-catalog-view");
            var scope = catalog || root;
            var category = scope && scope.querySelector ? scope.querySelector('.list-filters select[name="category"]') : null;
            var status = scope && scope.querySelector ? scope.querySelector('.list-filters select[name="status"]') : null;
            if (!category || !status) return;
            var params = new URLSearchParams();
            if (category.value && category.value !== "all") params.set("category", category.value);
            if (status.value && status.value !== "all") params.set("status", status.value);
            var qs = params.toString();
            var grid = byId(root, "products-grid");
            window.htmx.ajax("GET", "/api/ui/products/items" + (qs ? "?" + qs : ""), {
                target: grid || "#products-grid",
                swap: "innerHTML"
            });
        }

        entry.showToast = showToast;
        entry.openModal = openModal;
        entry.closeModal = closeModal;
        entry.refresh = loadProductFilter;

        listen(root, "click", function (event) {
            if (!isLive() || !eventOwned(event)) return;
            if (event.target && event.target.closest) {
                rememberTrigger(event.target.closest("#products-new-btn, #products-new-service-btn, #products-new-pricelist-btn, #products-new-category-btn, .product-actions [hx-get], .service-actions [hx-get], .pricelist-actions [hx-get], .category-actions [hx-get], .search-result-item"));
            }
            var tab = event.target && event.target.closest ? event.target.closest(".products-tab") : null;
            if (tab && ownsNode(tab)) {
                queryAll(".products-tab").forEach(function (item) {
                    item.classList.toggle("active", item === tab);
                    item.setAttribute("aria-pressed", String(item === tab));
                });
                queryAll(".products-view").forEach(function (item) { item.classList.remove("active"); });
                var targetView = byId(root, "products-" + tab.dataset.view + "-view");
                if (targetView) targetView.classList.add("active");
                return;
            }
            var viewBtn = event.target && event.target.closest ? event.target.closest(".products-container .view-btn") : null;
            if (viewBtn && ownsNode(viewBtn)) {
                queryAll(".products-container .view-btn").forEach(function (item) {
                    item.classList.toggle("active", item === viewBtn);
                    item.setAttribute("aria-pressed", String(item === viewBtn));
                });
                var grid = byId(root, "products-grid");
                if (!grid) return;
                if (viewBtn.dataset.view === "list") grid.classList.add("list-view");
                else grid.classList.remove("list-view");
                return;
            }
            var newBtn = event.target && event.target.closest ? event.target.closest("#products-new-btn, #products-new-service-btn, #products-new-pricelist-btn, #products-new-category-btn") : null;
            if (!newBtn || !ownsNode(newBtn)) return;
            var formUrls = {
                "products-new-btn": "/suite/products/partials/product-form.html",
                "products-new-service-btn": "/suite/products/partials/service-form.html",
                "products-new-pricelist-btn": "/suite/products/partials/pricelist-form.html",
                "products-new-category-btn": "/suite/products/partials/category-form.html"
            };
            var formUrl = formUrls[newBtn.id];
            if (!formUrl) return;
            rememberTrigger(newBtn);
            if (!window.htmx || typeof window.htmx.ajax !== "function") return;
            window.htmx.ajax("GET", formUrl, {
                target: byId(root, "products-modal-content") || "#products-modal-content",
                swap: "innerHTML"
            }).then(function () {
                if (!isLive()) return;
                openModal(newBtn);
            }).catch(function () {
                if (!isLive()) return;
                showToast(t("products-form-load-failed", "Could not load product form"), "error");
            });
        });

        listen(root, "change", function (event) {
            if (!eventOwned(event)) return;
            var select = event.target;
            if (!select || !select.matches) return;
            if (!select.matches('.list-filters select[name="category"], .list-filters select[name="status"]')) return;
            loadProductFilter();
        });

        listen(root, "focusin", function (event) {
            if (!eventOwned(event)) return;
            var field = event.target;
            var panel = field.closest?.(".products-modal.open .products-modal-content");
            if (!panel || panel === field) return;
            var bounds = panel.getBoundingClientRect();
            var rect = field.getBoundingClientRect();
            if (rect.top < bounds.top + 12) panel.scrollTop -= bounds.top + 12 - rect.top;
            else if (rect.bottom > bounds.bottom - 12) panel.scrollTop += rect.bottom - bounds.bottom + 12;
        });

        listen(root, "keydown", function (event) {
            if (!event || !eventOwned(event)) return;
            if (event.key === "Tab") {
                var panel = event.target.closest?.(".products-modal.open .products-modal-content");
                if (!panel) return;
                var controls = Array.from(panel.querySelectorAll(
                    "button:enabled, input:enabled, select:enabled, textarea:enabled, a[href], [tabindex='0']"
                )).filter(node => node.tabIndex >= 0 && node.getClientRects().length);
                var first = controls[0] || panel;
                var last = controls[controls.length - 1] || panel;
                if (event.shiftKey && (event.target === first || event.target === panel)) {
                    event.preventDefault();
                    last.focus();
                } else if (!event.shiftKey && event.target === last) {
                    event.preventDefault();
                    first.focus();
                }
                return;
            }
            if (event.key !== "Escape") return;
            var modal = byId(root, "products-modal");
            if (modal && modal.classList.contains("open")) {
                event.preventDefault();
                event.stopPropagation();
                closeModal();
                return;
            }
            var search = root.querySelector(".products-search input");
            var results = byId(root, "products-search-results");
            if (!search || !results || (!results.contains(event.target) && event.target !== search)) return;
            event.preventDefault();
            search.value = "";
            results.replaceChildren();
            search.dispatchEvent(new Event("input", { bubbles: true }));
            search.focus();
        });

        listen(root, "htmx:configRequest", function (event) {
            if (!isLive()) return;
            var detail = event && event.detail;
            if (!detail || !detail.headers) return;
            try {
                var match = String(document.cookie || "").match(/(?:^|;\s*)csrf_token=([^;]+)/);
                if (match && !detail.headers["X-CSRF-Token"]) {
                    detail.headers["X-CSRF-Token"] = decodeURIComponent(match[1]);
                }
            } catch (e) { }
        });

        listen(root, "htmx:responseError", function (evt) {
            if (!requestOwned(evt)) return;
            var xhr = evt.detail && evt.detail.xhr;
            showToast(productsErrorMessage(xhr), "error");
        });
        listen(root, "htmx:sendError", function (evt) {
            if (!requestOwned(evt)) return;
            showToast(t("products-error-network-retry", "Network error. Please try again."), "error");
        });
        listen(root, "htmx:beforeSwap", function (evt) {
            if (!requestOwned(evt)) return;
            var detail = evt.detail;
            if (!detail || !detail.xhr) return;
            if (detail.xhr.status >= 400) {
                detail.shouldSwap = false;
                detail.isError = true;
            }
        });

        entry.dispose = function () {
            if (disposed) return;
            disposed = true;
            entry.disposed = true;
            clearTimeout(toastTimer);
            toastTimer = null;
            productsModalTrigger = null;
            rootListeners.splice(0).reverse().forEach(function (item) {
                try {
                    item.target.removeEventListener(item.type, item.handler, item.options);
                } catch (error) {
                    if (window.console && console.warn) console.warn("products cleanup", error);
                }
            });
            var index = registry.entries.indexOf(entry);
            if (index !== -1) registry.entries.splice(index, 1);
            if (typeof unsubscribe === "function") {
                try { unsubscribe(); } catch (error) {
                    if (window.console && console.warn) console.warn("products dispose", error);
                }
                unsubscribe = null;
            }
        };
        registry.entries.push(entry);
        if (window.GBProductsCatalogAccess) window.GBProductsCatalogAccess(root, isLive);
        unsubscribe = registry.registerDispose(root, entry.dispose);
        openProductsDeepLink();

        if (window.i18n && window.i18n.translatePage) {
            window.i18n.translatePage();
        }
    }
    // The desktop loader can execute inline bootstrap before external scripts.
    if (document.currentScript && !registry.entryForRoot(localRoot())) mount();
})();
