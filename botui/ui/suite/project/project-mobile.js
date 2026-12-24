"use strict";

/*
 * #3749 — touch-reachable project picker, task details, Import and Export.
 *
 * On a phone (<=768px) the desktop multi-pane layout has no room: the sidebar
 * is an overlay drawer, the details panel is a bottom sheet and Open/Export
 * live in a More menu. Everything is a plain tap — no hover, no drag.
 * Desktop keeps the original columns and header buttons untouched.
 */
(function (window, document) {
    var MOBILE_QUERY = "(max-width: 768px)";
    var DEFAULT_MOBILE_VIEW = "list";

    function byId(id) {
        return document.getElementById(id);
    }

    function isMobile() {
        try {
            return !!(window.matchMedia && window.matchMedia(MOBILE_QUERY).matches);
        } catch (error) {
            return false;
        }
    }

    function closest(node, selector) {
        var current = node;
        while (current && current.nodeType === 1) {
            if (typeof current.matches === "function" && current.matches(selector)) return current;
            current = current.parentNode;
        }
        return null;
    }

    function setExpanded(id, open) {
        var element = byId(id);
        if (element) element.setAttribute("aria-expanded", open ? "true" : "false");
    }

    function setHidden(id, hidden) {
        var element = byId(id);
        if (!element) return;
        if (hidden) element.setAttribute("hidden", "");
        else element.removeAttribute("hidden");
    }

    /* ---- Project picker (drawer) ---------------------------------------- */

    function sidebarIsOpen() {
        var sidebar = byId("project-sidebar");
        return !!(sidebar && sidebar.classList.contains("open"));
    }

    function syncDrawerAccessibility() {
        var sidebar = byId("project-sidebar");
        if (!sidebar) return;
        var closedOnPhone = isMobile() && !sidebarIsOpen();
        if (closedOnPhone) {
            sidebar.setAttribute("aria-hidden", "true");
            sidebar.setAttribute("inert", "");
        } else {
            sidebar.removeAttribute("aria-hidden");
            sidebar.removeAttribute("inert");
        }
    }

    function openProjectSidebar() {
        var sidebar = byId("project-sidebar");
        if (!sidebar) return;
        sidebar.classList.add("open");
        setHidden("project-sidebar-backdrop", false);
        setExpanded("project-sidebar-toggle", true);
        var root = document.querySelector(".project-app");
        if (root) root.classList.add("project-drawer-open");
        syncDrawerAccessibility();
        /* Focus the close control so the keyboard path enters the drawer
         * without popping the soft keyboard on a phone. */
        var close = byId("project-sidebar-close");
        if (close && typeof close.focus === "function") close.focus();
    }

    function closeProjectSidebar(focusToggle) {
        var sidebar = byId("project-sidebar");
        if (!sidebar) return;
        sidebar.classList.remove("open");
        setHidden("project-sidebar-backdrop", true);
        setExpanded("project-sidebar-toggle", false);
        var root = document.querySelector(".project-app");
        if (root) root.classList.remove("project-drawer-open");
        syncDrawerAccessibility();
        if (focusToggle) {
            var toggle = byId("project-sidebar-toggle");
            if (toggle && typeof toggle.focus === "function") toggle.focus();
        }
    }

    function toggleProjectSidebar() {
        if (sidebarIsOpen()) closeProjectSidebar(true);
        else openProjectSidebar();
    }

    /* ---- Task details (bottom sheet) ------------------------------------ */

    function detailsIsOpen() {
        var panel = byId("details-panel");
        return !!(panel && !panel.classList.contains("collapsed"));
    }

    function syncProjectDetails() {
        var open = detailsIsOpen();
        setExpanded("project-details-toggle", open);
        setExpanded("project-details-close", open);
        setHidden("project-details-backdrop", !open);
        /* The same control opens the collapsed desktop rail and closes the
         * open sheet, so its name must follow the current state. */
        var close = byId("project-details-close");
        if (close) {
            var openLabel = typeof window.gbT === "function"
                ? window.gbT("project-action-details", "Details") : "Details";
            var closeLabel = typeof window.gbT === "function"
                ? window.gbT("action-close", "Close") : "Close";
            var label = open ? closeLabel : openLabel;
            close.setAttribute("aria-label", label);
            close.setAttribute("title", label);
        }
    }

    function openProjectDetails() {
        var panel = byId("details-panel");
        if (!panel) return;
        panel.classList.remove("collapsed");
        syncProjectDetails();
    }

    function closeProjectDetails(focusToggle) {
        var panel = byId("details-panel");
        if (!panel) return;
        panel.classList.add("collapsed");
        syncProjectDetails();
        if (focusToggle) {
            var toggle = byId("project-details-toggle");
            if (toggle && typeof toggle.focus === "function") toggle.focus();
        }
    }

    function toggleProjectDetailsSheet() {
        if (detailsIsOpen()) closeProjectDetails(true);
        else openProjectDetails();
    }

    /* ---- More menu (Open / Export) -------------------------------------- */

    function moreMenuIsOpen() {
        var menu = byId("project-more-menu");
        return !!(menu && !menu.hasAttribute("hidden"));
    }

    function syncMoreMenuDisabled() {
        var source = byId("project-export-btn");
        var target = byId("project-export-menu-btn");
        if (source && target) target.disabled = !!source.disabled;
        var mppTarget = byId("project-export-mpp-menu-btn");
        if (mppTarget && source && source.disabled) mppTarget.disabled = true;
        var originalTarget = byId("project-export-original-menu-btn");
        if (originalTarget && source && source.disabled) originalTarget.disabled = true;
        var preservedTarget = byId("project-export-preserved-menu-btn");
        if (preservedTarget && source && source.disabled) preservedTarget.disabled = true;
    }

    function toggleProjectMoreMenu(forceOpen) {
        var menu = byId("project-more-menu");
        if (!menu) return;
        var open = typeof forceOpen === "boolean" ? forceOpen : !moreMenuIsOpen();
        if (open) {
            syncMoreMenuDisabled();
            if (typeof window.refreshProjectExportMppAction === "function") {
                window.refreshProjectExportMppAction();
            }
        }
        setHidden("project-more-menu", !open);
        setExpanded("project-more-toggle", open);
        var toggle = byId("project-more-toggle");
        if (!open && toggle && typeof toggle.focus === "function" && forceOpen === false) toggle.focus();
    }

    function closeProjectMoreMenu(focusToggle) {
        var menu = byId("project-more-menu");
        if (!menu) return;
        setHidden("project-more-menu", true);
        setExpanded("project-more-toggle", false);
        if (focusToggle) {
            var toggle = byId("project-more-toggle");
            if (toggle && typeof toggle.focus === "function") toggle.focus();
        }
    }

    /* ---- View picker ---------------------------------------------------- */

    function syncProjectViewSelect(view) {
        var select = byId("project-view-select");
        if (select && view) select.value = view;
    }

    function defaultMobileView() {
        if (!isMobile()) return;
        if (typeof window.switchView === "function") window.switchView(DEFAULT_MOBILE_VIEW);
        syncProjectViewSelect(DEFAULT_MOBILE_VIEW);
    }

    /* ---- Wiring --------------------------------------------------------- */

    function onClick(id, handler) {
        var element = byId(id);
        if (!element || typeof element.addEventListener !== "function") return;
        element.addEventListener("click", function (event) {
            if (event && typeof event.preventDefault === "function") event.preventDefault();
            handler(event);
        });
    }

    function onDocumentClick(event) {
        var target = event && event.target;
        if (!target || !moreMenuIsOpen()) return;
        if (closest(target, "#project-more-menu") || closest(target, "#project-more-toggle")) return;
        closeProjectMoreMenu(false);
    }

    function onKeydown(event) {
        if (!event || event.key !== "Escape") return;
        if (moreMenuIsOpen()) {
            closeProjectMoreMenu(true);
            return;
        }
        if (detailsIsOpen()) {
            closeProjectDetails(true);
            return;
        }
        if (sidebarIsOpen()) closeProjectSidebar(true);
    }

    function closeAll(focusToggle) {
        closeProjectMoreMenu(false);
        closeProjectDetails(false);
        closeProjectSidebar(focusToggle);
    }

    function bind() {
        var bar = document.querySelector(".project-mobile-bar");
        if (!bar || bar.getAttribute("data-project-mobile-bound") === "1") return;
        bar.setAttribute("data-project-mobile-bound", "1");

        onClick("project-sidebar-toggle", toggleProjectSidebar);
        onClick("project-sidebar-close", function () { closeProjectSidebar(true); });
        onClick("project-sidebar-backdrop", function () { closeProjectSidebar(false); });

        onClick("project-details-toggle", toggleProjectDetailsSheet);
        onClick("project-details-close", function () {
            /* The shipped desktop helper owns the class toggle and aria sync;
             * the fallback keeps the sheet closable standalone. */
            if (typeof window.toggleDetailsPanel === "function") window.toggleDetailsPanel();
            else closeProjectDetails(false);
        });
        onClick("project-details-backdrop", function () { closeProjectDetails(false); });

        onClick("project-more-toggle", function () { toggleProjectMoreMenu(); });
        onClick("project-import-menu-btn", function () {
            closeProjectMoreMenu(false);
            if (typeof window.triggerImportPicker === "function") window.triggerImportPicker();
        });
        onClick("project-import-mpp-menu-btn", function () {
            closeProjectMoreMenu(false);
            if (typeof window.triggerMppImportPicker === "function") window.triggerMppImportPicker();
        });
        onClick("project-export-menu-btn", function () {
            closeProjectMoreMenu(false);
            if (typeof window.exportProject === "function") window.exportProject("xml");
        });
        onClick("project-export-original-menu-btn", function () {
            closeProjectMoreMenu(false);
            if (typeof window.exportProject === "function") window.exportProject("original");
        });
        onClick("project-export-preserved-menu-btn", function () {
            closeProjectMoreMenu(false);
            if (typeof window.exportProject === "function") window.exportProject("preserved");
        });
        onClick("project-export-mpp-menu-btn", function () {
            closeProjectMoreMenu(false);
            if (typeof window.exportProject === "function") window.exportProject("mpp");
        });

        var select = byId("project-view-select");
        if (select && typeof select.addEventListener === "function") {
            select.addEventListener("change", function () {
                if (typeof window.switchView === "function") window.switchView(this.value);
            });
        }

        var list = byId("project-list");
        if (list && typeof list.addEventListener === "function") {
            list.addEventListener("click", function (event) {
                if (closest(event.target, ".project-list-item") && isMobile()) closeProjectSidebar(false);
            });
        }

        if (!window.__projectMobileDocumentBound) {
            window.__projectMobileDocumentBound = true;
            if (typeof document.addEventListener === "function") {
                /* Late-bound to window.ProjectMobile so a re-injected app uses
                 * the current closures without stacking duplicate listeners. */
                document.addEventListener("keydown", function (event) {
                    if (window.ProjectMobile) window.ProjectMobile.handleKeydown(event);
                });
                document.addEventListener("click", function (event) {
                    if (window.ProjectMobile) window.ProjectMobile.handleDocumentClick(event);
                });
            }
            if (window.matchMedia) {
                var query = window.matchMedia(MOBILE_QUERY);
                if (query && typeof query.addEventListener === "function") {
                    query.addEventListener("change", function (event) {
                        if (event && event.matches) syncDrawerAccessibility();
                        else closeAll(false);
                    });
                }
            }
            if (typeof window.MutationObserver === "function") {
                var panel = byId("details-panel");
                if (panel) new window.MutationObserver(syncProjectDetails).observe(panel, {
                    attributes: true,
                    attributeFilter: ["class"]
                });
            }
        }
    }

    function init() {
        bind();
        defaultMobileView();
        syncProjectDetails();
        syncDrawerAccessibility();
        syncProjectViewSelect(typeof window.currentView === "string" ? window.currentView : null);
        if (sidebarIsOpen()) setExpanded("project-sidebar-toggle", true);
    }

    window.ProjectMobile = {
        init: init,
        isMobile: isMobile,
        openSidebar: openProjectSidebar,
        closeSidebar: closeProjectSidebar,
        toggleSidebar: toggleProjectSidebar,
        openDetails: openProjectDetails,
        closeDetails: closeProjectDetails,
        toggleDetails: toggleProjectDetailsSheet,
        syncDetails: syncProjectDetails,
        toggleMoreMenu: toggleProjectMoreMenu,
        closeMoreMenu: closeProjectMoreMenu,
        syncView: syncProjectViewSelect,
        handleKeydown: onKeydown,
        handleDocumentClick: onDocumentClick,
        closeAll: closeAll
    };

    if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", init);
    else init();
})(window, document);
