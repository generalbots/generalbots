(function () {
    "use strict";

    // #3752 — on a phone the calendar sidebar is a drawer. The button that
    // opens it must live outside the translated element, and the quick actions
    // must stay in the visible header. The sidebar's own action nodes are
    // moved, not cloned, so New Event and Find a time keep one owner and one
    // handler each.
    var app = document.getElementById("calendar-app");
    if (!app) return;

    var sidebar = document.getElementById("calendar-sidebar");
    if (!sidebar) return;

    var headerToggle = document.getElementById("calendar-menu-toggle");
    var actionSlot = document.getElementById("calendar-mobile-action-slot");
    var actions = sidebar.querySelector(".sidebar-actions");
    var insideToggle = document.getElementById("toggle-cal-sidebar");
    var media = typeof window.matchMedia === "function"
        ? window.matchMedia("(max-width: 768px)")
        : null;
    var narrow = null;
    var lastFocus = null;
    var desktopCollapsed = sidebar.classList.contains("collapsed");
    var started = false;

    function isNarrow() {
        if (media && media.matches) return true;
        if (app.closest && app.closest(".gb-window-narrow")) return true;
        return app.clientWidth > 0 && app.clientWidth <= 768;
    }

    function isOpen() {
        return narrow
            ? sidebar.classList.contains("open")
            : !sidebar.classList.contains("collapsed");
    }

    function syncState() {
        var open = isOpen();
        if (headerToggle) headerToggle.setAttribute("aria-expanded", String(open));
        if (insideToggle) insideToggle.setAttribute("aria-expanded", String(open));
        if (narrow) sidebar.inert = !open;
        else sidebar.inert = false;
    }

    function moveActions(compact) {
        if (!actions || !actionSlot) return;
        if (compact && actions.parentNode !== actionSlot) {
            actionSlot.appendChild(actions);
        } else if (!compact && actions.parentNode !== sidebar) {
            var mini = document.getElementById("mini-calendar");
            if (mini && mini.parentNode === sidebar) sidebar.insertBefore(actions, mini);
            else sidebar.insertBefore(actions, sidebar.children[0] || null);
        }
    }

    function syncLayout() {
        var next = isNarrow();
        if (next === narrow && started) {
            moveActions(next);
            syncState();
            return;
        }

        if (narrow === false && next) desktopCollapsed = sidebar.classList.contains("collapsed");
        narrow = next;
        started = true;
        app.classList.toggle("calendar-compact", narrow);
        moveActions(narrow);

        if (narrow) {
            sidebar.classList.remove("collapsed");
            sidebar.classList.remove("open");
        } else {
            sidebar.classList.remove("open");
            sidebar.classList.toggle("collapsed", desktopCollapsed);
        }
        syncState();
    }

    function focusDrawer() {
        var first = sidebar.querySelector("button, [href], input, select, textarea");
        if (first && first.focus) first.focus();
    }

    function setDrawer(open, restoreFocus) {
        if (!narrow) return false;
        var wasOpen = sidebar.classList.contains("open");
        if (open === wasOpen) {
            syncState();
            return wasOpen;
        }
        if (open) lastFocus = document.activeElement;
        sidebar.classList.toggle("open", open);
        syncState();
        if (open) focusDrawer();
        else if (restoreFocus && lastFocus && lastFocus.focus) lastFocus.focus();
        return open;
    }

    function toggle() {
        if (narrow) return setDrawer(!sidebar.classList.contains("open"), true);
        sidebar.classList.toggle("collapsed");
        syncState();
        return !sidebar.classList.contains("collapsed");
    }

    function openDrawer() {
        syncLayout();
        return setDrawer(true, false);
    }

    function closeDrawer() {
        return setDrawer(false, true);
    }

    if (headerToggle) {
        headerToggle.addEventListener("click", function (event) {
            event.preventDefault();
            toggle();
        });
    }

    if (insideToggle) {
        insideToggle.addEventListener("click", function (event) {
            // calendar-more.js delegates here when the controller is loaded;
            // this listener keeps the drawer usable when calendar-more's
            // legacy binding is the only one present.
            if (window.CalendarSidebar) return;
            event.preventDefault();
            toggle();
        });
    }

    document.addEventListener("keydown", function (event) {
        if (event.key === "Escape" && narrow && sidebar.classList.contains("open")) {
            event.preventDefault();
            closeDrawer();
        }
    });

    window.addEventListener("resize", syncLayout);
    if (media) {
        if (typeof media.addEventListener === "function") media.addEventListener("change", syncLayout);
        else if (typeof media.addListener === "function") media.addListener(syncLayout);
    }
    if (typeof window.ResizeObserver === "function") {
        new window.ResizeObserver(syncLayout).observe(app);
    }

    window.CalendarSidebar = {
        toggle: toggle,
        open: openDrawer,
        close: closeDrawer,
        sync: syncLayout,
        isNarrow: isNarrow,
        isOpen: isOpen
    };

    if (document.readyState === "loading") {
        document.addEventListener("DOMContentLoaded", syncLayout);
    } else {
        syncLayout();
    }
})();
