(function () {
    "use strict";

    function isNarrow(root) {
        if (root.closest && root.closest(".gb-window-narrow")) return true;
        if (window.matchMedia && window.matchMedia("(max-width: 768px)").matches) return true;
        var rect = typeof root.getBoundingClientRect === "function" ? root.getBoundingClientRect() : null;
        var width = (rect && rect.width) || root.clientWidth || 0;
        return width > 0 && width <= 768;
    }

    function partsFor(root) {
        return {
            root: root,
            sidebar: root.querySelector("#workspace-sidebar, .workspace-sidebar"),
            toggle: root.querySelector("#workspace-sidebar-toggle, .workspace-sidebar-toggle"),
            close: root.querySelector("#workspace-sidebar-close, .workspace-sidebar-close"),
            backdrop: root.querySelector("#workspace-sidebar-backdrop, .workspace-sidebar-backdrop"),
        };
    }

    function isOpen(parts) {
        return !!(parts.sidebar && parts.sidebar.classList.contains("open"));
    }

    function syncAccessibility(parts) {
        var narrow = isNarrow(parts.root);
        if (!parts.sidebar) return;
        var closedOnNarrow = narrow && !isOpen(parts);
        parts.sidebar.classList.toggle("workspace-sidebar-narrow", narrow);
        if (closedOnNarrow) {
            parts.sidebar.setAttribute("aria-hidden", "true");
            parts.sidebar.setAttribute("inert", "");
        } else {
            parts.sidebar.removeAttribute("aria-hidden");
            parts.sidebar.removeAttribute("inert");
        }
        if (parts.toggle) parts.toggle.setAttribute("aria-expanded", isOpen(parts) ? "true" : "false");
        if (parts.backdrop) parts.backdrop.hidden = !(narrow && isOpen(parts));
    }

    function setOpen(parts, open, options) {
        var opts = options || {};
        if (!parts.sidebar) return;
        parts.sidebar.classList.toggle("open", open);
        syncAccessibility(parts);
        if (open) {
            var target = parts.close || parts.sidebar.querySelector("a, button, input");
            if (target && typeof target.focus === "function") target.focus();
        } else if (opts.returnFocus && parts.toggle && typeof parts.toggle.focus === "function") {
            parts.toggle.focus();
        }
    }

    function bind(root) {
        if (!root || root.__workspaceMobileReady) return;
        var parts = partsFor(root);
        if (!parts.sidebar || !parts.toggle) return;
        root.__workspaceMobileReady = true;
        parts.toggle.addEventListener("click", function () {
            setOpen(parts, !isOpen(parts), { returnFocus: false });
        });
        if (parts.close) {
            parts.close.addEventListener("click", function () {
                setOpen(parts, false, { returnFocus: true });
            });
        }
        if (parts.backdrop) {
            parts.backdrop.addEventListener("click", function () {
                setOpen(parts, false, { returnFocus: true });
            });
        }
        root.addEventListener("click", function (event) {
            if (!isNarrow(root) || !isOpen(parts)) return;
            var target = event.target;
            if (target && target.closest && target.closest(".page-title[data-page-id]")) {
                setOpen(parts, false, { returnFocus: false });
            }
        });
        root.addEventListener("keydown", function (event) {
            if (event.key !== "Escape" || !isOpen(parts)) return;
            event.preventDefault();
            event.stopPropagation();
            setOpen(parts, false, { returnFocus: true });
        });
        if (window.matchMedia) {
            var query = window.matchMedia("(max-width: 768px)");
            if (query && typeof query.addEventListener === "function") {
                query.addEventListener("change", function () {
                    if (!isNarrow(root)) setOpen(parts, false, { returnFocus: false });
                    else syncAccessibility(parts);
                });
            }
        }
        if (typeof window.ResizeObserver === "function") {
            var observer = new window.ResizeObserver(function () {
                if (!isNarrow(root)) setOpen(parts, false, { returnFocus: false });
                else syncAccessibility(parts);
            });
            observer.observe(root);
        }
        syncAccessibility(parts);
    }

    function initAll() {
        document.querySelectorAll(".workspace-app").forEach(bind);
    }

    if (document.readyState === "loading") {
        document.addEventListener("DOMContentLoaded", initAll);
    } else {
        initAll();
    }

    if (document.body) {
        document.body.addEventListener("htmx:afterSwap", function (event) {
            if (event.target && event.target.querySelector && event.target.querySelector(".workspace-app")) {
                initAll();
            }
        });
    }

    window.workspaceMobile = {
        openSidebar: function (root) {
            var parts = partsFor(root || document.querySelector(".workspace-app") || document);
            setOpen(parts, true, { returnFocus: false });
        },
        closeSidebar: function (root) {
            var parts = partsFor(root || document.querySelector(".workspace-app") || document);
            setOpen(parts, false, { returnFocus: true });
        },
    };
})();
