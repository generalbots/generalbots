/* #4447 — comparison scroll, focus reveal, Escape and catalog restore inside the catalog container. */
(function () {
    "use strict";

    const OPEN_CLASS = "products-comparing";
    let session = null;

    function rectOf(node) {
        if (!node || typeof node.getBoundingClientRect !== "function") return null;
        const rect = node.getBoundingClientRect();
        if (!rect || !Number.isFinite(rect.top) || !Number.isFinite(rect.bottom)) return null;
        return rect;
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

    function findCompareButton(productId) {
        const buttons = document.querySelectorAll("[data-compare-product]");
        for (let index = 0; index < buttons.length; index += 1) {
            const button = buttons[index];
            if (String(button.dataset.compareProduct || "") === String(productId)) return button;
        }
        return null;
    }

    function returnTarget(trigger, productId) {
        if (trigger && trigger.isConnected !== false && !trigger.disabled) return trigger;
        if (productId) {
            const replacement = findCompareButton(productId);
            if (replacement) return replacement;
        }
        return document.querySelector(".products-tab.active") ||
            document.querySelector(".products-view.active button") ||
            document.getElementById("products-new-btn");
    }

    function capture(panel, productId) {
        const container = panel && typeof panel.closest === "function"
            ? panel.closest(".products-container")
            : null;
        const view = document.querySelector(".products-view.active") || document.querySelector(".products-view");
        session = {
            container,
            view,
            productId: productId ? String(productId) : "",
            scrollTop: view ? view.scrollTop : 0,
            scrollX: typeof window.scrollX === "number" ? window.scrollX : 0,
            scrollY: typeof window.scrollY === "number" ? window.scrollY : 0
        };
        if (container) container.classList.add(OPEN_CLASS);
        return session;
    }

    function enter(panel, closeControl) {
        if (!panel) return;
        panel.scrollTop = 0;
        focusIn(panel, closeControl);
    }

    function restore(panel, trigger, productId) {
        const saved = session;
        session = null;
        let container = saved && saved.container;
        if (!container && panel && typeof panel.closest === "function") {
            container = panel.closest(".products-container");
        }
        if (container) container.classList.remove(OPEN_CLASS);
        const view = saved && saved.view && saved.view.isConnected !== false
            ? saved.view
            : (document.querySelector(".products-view.active") || document.querySelector(".products-view"));
        if (view && saved) view.scrollTop = saved.scrollTop;
        if (saved && typeof window.scrollTo === "function") {
            window.scrollTo(saved.scrollX, saved.scrollY);
        }
        const id = productId || (saved ? saved.productId : "");
        const target = returnTarget(trigger, id);
        focusIn(view || panel, target);
        return target;
    }

    function watch(panel, onEscape) {
        if (!panel) return;
        const isOpen = function () { return panel.hidden !== true && panel.isConnected !== false; };
        const keepFocus = function () {
            if (!isOpen()) return;
            const active = document.activeElement;
            if (active && typeof panel.contains === "function" && panel.contains(active)) {
                reveal(panel, active);
            }
        };
        if (typeof panel.addEventListener === "function") {
            panel.addEventListener("focusin", function (event) {
                if (event && event.target && panel.contains(event.target)) reveal(panel, event.target);
            });
        }
        if (typeof window.addEventListener === "function") {
            window.addEventListener("resize", keepFocus);
        }
        const viewport = window.visualViewport;
        if (viewport && typeof viewport.addEventListener === "function") {
            viewport.addEventListener("resize", keepFocus);
            viewport.addEventListener("scroll", keepFocus);
        }
        if (typeof document.addEventListener === "function") {
            document.addEventListener("keydown", function (event) {
                if (!event || event.key !== "Escape" || !isOpen()) return;
                const modal = document.getElementById("products-modal");
                if (modal && modal.classList.contains("open")) return;
                if (typeof event.preventDefault === "function") event.preventDefault();
                if (typeof event.stopPropagation === "function") event.stopPropagation();
                if (typeof onEscape === "function") onEscape();
            });
        }
    }

    window.GBProductsCompareLayout = { capture, enter, restore, reveal, watch };
})();
