/* #4447 — comparison scroll, focus reveal, Escape and catalog restore inside the catalog container.
   #4400 — scoped to the owning Products window and removable on disposal. */
(function () {
    "use strict";

    const OPEN_CLASS = "products-comparing";
    const sessions = new WeakMap();

    function rectOf(node) {
        if (!node || typeof node.getBoundingClientRect !== "function") return null;
        const rect = node.getBoundingClientRect();
        if (!rect || !Number.isFinite(rect.top) || !Number.isFinite(rect.bottom)) return null;
        return rect;
    }

    function rootOf(panel) {
        if (panel && typeof panel.closest === "function") {
            const host = panel.closest(".window-element, .window-element-glass, .window");
            if (host) return host;
            const content = panel.closest(".gb-window-content");
            if (content) return content;
        }
        return (panel && panel.parentElement) || document;
    }

    function byId(scope, id) {
        if (scope && typeof scope.querySelector === "function") {
            const found = scope.querySelector('[id="' + id + '"]');
            if (found) return found;
        }
        return document.getElementById(id);
    }

    function reveal(panel, target) {
        if (!panel || !target || panel.hidden) return;
        const panelRect = rectOf(panel);
        const targetRect = rectOf(target);
        if (!panelRect || !targetRect) return;
        const viewport = window.visualViewport;
        const offsetTop = viewport && Number.isFinite(viewport.offsetTop) ? viewport.offsetTop : 0;
        const viewportHeight = viewport && Number.isFinite(viewport.height)
            ? viewport.height
            : (typeof window.innerHeight === "number" ? window.innerHeight : 0);
        const visibleTop = Math.max(panelRect.top, offsetTop) + 8;
        const visibleBottom = Math.min(
            panelRect.bottom,
            viewportHeight ? offsetTop + viewportHeight : panelRect.bottom
        ) - 8;
        if (visibleBottom <= visibleTop) return;
        if (targetRect.top < visibleTop) {
            panel.scrollTop -= visibleTop - targetRect.top;
        } else if (targetRect.bottom > visibleBottom) {
            panel.scrollTop += targetRect.bottom - visibleBottom;
        }
    }

    function focusIn(panel, target) {
        if (!target || typeof target.focus !== "function") return;
        target.focus({ preventScroll: true });
        reveal(panel, target);
    }

    function findCompareButton(productId, root) {
        const scope = root && typeof root.querySelectorAll === "function" ? root : document;
        const buttons = scope.querySelectorAll("[data-compare-product]");
        for (let index = 0; index < buttons.length; index += 1) {
            const button = buttons[index];
            if (String(button.dataset.compareProduct || "") === String(productId)) return button;
        }
        return null;
    }

    function returnTarget(trigger, productId, root) {
        if (trigger && trigger.isConnected !== false && !trigger.disabled &&
            (!root || root === document || typeof root.contains !== "function" || root.contains(trigger))) {
            return trigger;
        }
        if (productId) {
            const replacement = findCompareButton(productId, root);
            if (replacement) return replacement;
        }
        const scope = root && typeof root.querySelector === "function" ? root : document;
        const tab = typeof scope.querySelector === "function" ? scope.querySelector(".products-tab.active") : null;
        if (tab) return tab;
        const viewButton = typeof scope.querySelector === "function" ? scope.querySelector(".products-view.active button") : null;
        if (viewButton) return viewButton;
        return scope === document
            ? document.getElementById("products-new-btn")
            : byId(scope, "products-new-btn");
    }

    function capture(panel, productId) {
        const root = rootOf(panel);
        const container = panel && typeof panel.closest === "function"
            ? panel.closest(".products-container")
            : null;
        const scope = root && typeof root.querySelector === "function" ? root : document;
        const view = container || scope.querySelector(".products-view.active") || scope.querySelector(".products-view");
        const saved = {
            root,
            container,
            view,
            productId: productId ? String(productId) : "",
            scrollTop: view ? view.scrollTop : 0,
            scrollX: typeof window.scrollX === "number" ? window.scrollX : 0,
            scrollY: typeof window.scrollY === "number" ? window.scrollY : 0
        };
        if (panel && typeof panel === "object") sessions.set(panel, saved);
        if (container) container.classList.add(OPEN_CLASS);
        return saved;
    }

    function enter(panel, closeControl) {
        if (!panel) return;
        panel.scrollTop = 0;
        focusIn(panel, closeControl);
    }

    function restore(panel, trigger, productId) {
        const saved = panel && typeof panel === "object" ? sessions.get(panel) : null;
        if (panel && typeof panel === "object") sessions.delete(panel);
        const root = (saved && saved.root) || rootOf(panel);
        let container = saved && saved.container;
        if (!container && panel && typeof panel.closest === "function") {
            container = panel.closest(".products-container");
        }
        if (container) container.classList.remove(OPEN_CLASS);
        const scope = root && typeof root.querySelector === "function" ? root : document;
        const view = saved && saved.view && saved.view.isConnected !== false
            ? saved.view
            : (container || scope.querySelector(".products-view.active") || scope.querySelector(".products-view"));
        if (view && saved) view.scrollTop = saved.scrollTop;
        if (saved && typeof window.scrollTo === "function") {
            window.scrollTo(saved.scrollX, saved.scrollY);
        }
        const id = productId || (saved ? saved.productId : "");
        const target = returnTarget(trigger, id, root);
        focusIn(view || panel, target);
        return target;
    }

    function watch(panel, onEscape) {
        if (!panel) return function () {};
        const root = rootOf(panel);
        let disposed = false;
        const cleanups = [];
        const isOpen = function () {
            return !disposed && panel.hidden !== true && panel.isConnected !== false &&
                (!root || root.isConnected !== false);
        };
        const keepFocus = function () {
            if (!isOpen()) return;
            const active = document.activeElement;
            if (active && typeof panel.contains === "function" && panel.contains(active)) {
                reveal(panel, active);
            }
        };
        const panelFocus = function (event) {
            if (event && event.target && panel.contains && panel.contains(event.target)) reveal(panel, event.target);
        };
        if (typeof panel.addEventListener === "function") {
            panel.addEventListener("focusin", panelFocus);
            cleanups.push(function () { panel.removeEventListener("focusin", panelFocus); });
        }
        if (typeof window.addEventListener === "function") {
            window.addEventListener("resize", keepFocus);
            cleanups.push(function () { window.removeEventListener("resize", keepFocus); });
        }
        const viewport = window.visualViewport;
        if (viewport && typeof viewport.addEventListener === "function") {
            viewport.addEventListener("resize", keepFocus);
            viewport.addEventListener("scroll", keepFocus);
            cleanups.push(function () {
                viewport.removeEventListener("resize", keepFocus);
                viewport.removeEventListener("scroll", keepFocus);
            });
        }
        const ownsEvent = function (event) {
            if (!isOpen()) return false;
            const target = event && event.target;
            if (root && root !== document && root !== document.body && root !== document.documentElement) {
                if (target && target.nodeType === 1) {
                    return target === root || (typeof root.contains === "function" && root.contains(target));
                }
                const active = document.activeElement;
                if (active && active.nodeType === 1) {
                    return active === root || (typeof root.contains === "function" && root.contains(active));
                }
                const focusedWindow = document.querySelector ? document.querySelector(".window-focused") : null;
                return !!focusedWindow && (focusedWindow === root || (typeof root.contains === "function" && root.contains(focusedWindow)));
            }
            const panelWindow = typeof panel.closest === "function"
                ? panel.closest(".window-element, .window-element-glass, .window")
                : null;
            if (target && target.nodeType === 1 && target.closest) {
                const owner = target.closest(".window-element, .window-element-glass, .window");
                if (owner) return !panelWindow || owner === panelWindow;
            }
            const activeWindow = document.querySelector ? document.querySelector(".window-focused") : null;
            if (activeWindow && panelWindow) return activeWindow === panelWindow;
            return true;
        };
        const onKeyDown = function (event) {
            if (!event || event.key !== "Escape" || !ownsEvent(event)) return;
            const scope = root && typeof root.querySelector === "function" ? root : document;
            const modal = byId(scope, "products-modal");
            if (modal && modal.classList.contains("open")) return;
            if (typeof event.preventDefault === "function") event.preventDefault();
            if (typeof event.stopPropagation === "function") event.stopPropagation();
            if (typeof onEscape === "function") onEscape();
        };
        if (root && typeof root.addEventListener === "function") {
            root.addEventListener("keydown", onKeyDown);
            cleanups.push(function () { root.removeEventListener("keydown", onKeyDown); });
        } else if (typeof document.addEventListener === "function") {
            document.addEventListener("keydown", onKeyDown);
            cleanups.push(function () { document.removeEventListener("keydown", onKeyDown); });
        }
        return function cleanup() {
            if (disposed) return;
            disposed = true;
            cleanups.splice(0).reverse().forEach(function (fn) {
                try { fn(); } catch (error) {
                    if (window.console && console.warn) console.warn("products compare layout cleanup", error);
                }
            });
        };
    }

    window.GBProductsCompareLayout = { capture, enter, restore, reveal, watch };
})();
