"use strict";

/*
 * #4443 — phone and narrow-window helpers: keep the selected Retail tab in
 * view after a drill-down and restore focus plus the panel scroll position
 * when a modal closes.
 */
(function (global) {
    var returnFocus = null;
    var modalScroll = null;

    function revealTab(tab) {
        if (!tab || typeof tab.getBoundingClientRect !== "function" || !tab.closest) return;
        var strip = tab.closest(".retail-tabs");
        if (!strip || typeof strip.getBoundingClientRect !== "function") return;
        var stripRect = strip.getBoundingClientRect();
        var tabRect = tab.getBoundingClientRect();
        if (tabRect.left < stripRect.left) {
            strip.scrollLeft -= (stripRect.left - tabRect.left) + 12;
        } else if (tabRect.right > stripRect.right) {
            strip.scrollLeft += (tabRect.right - stripRect.right) + 12;
        }
    }

    function contentScroller() {
        return global.document ? global.document.querySelector(".retail-content") : null;
    }

    function beforeModal() {
        returnFocus = global.document ? global.document.activeElement : null;
        var box = contentScroller();
        modalScroll = box ? box.scrollTop : null;
    }

    function afterModal() {
        var box = contentScroller();
        if (box && modalScroll !== null && modalScroll !== undefined) {
            box.scrollTop = modalScroll;
        }
        modalScroll = null;
        if (returnFocus && typeof returnFocus.focus === "function" &&
            global.document && typeof global.document.contains === "function" &&
            global.document.contains(returnFocus)) {
            try {
                returnFocus.focus({ preventScroll: true });
            } catch (error) {
                returnFocus.focus();
            }
        }
        returnFocus = null;
    }

    global.GBRetailLayout = {
        revealTab: revealTab,
        beforeModal: beforeModal,
        afterModal: afterModal
    };
})(typeof window !== "undefined" ? window : this);
