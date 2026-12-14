"use strict";
/*
 * #3758 — the New-record menu must stay usable inside a narrow XRM window.
 *
 * The menu lives in an app-level host, so its anchored/flipped placement is
 * measured against the XRM window content (intersected with the visual
 * viewport), never the full browser height. When neither side of the trigger
 * fits two full 44px actions, the menu becomes a sheet with one vertical
 * scroller. Geometry is exported on window.XrmNewMenu for the offline test.
 */
(function () {
    var ITEM_MIN = 44;
    var GAP = 4;
    var PAD = 8;
    var MENU_WIDTH = 240;

    function clamp(value, min, max) {
        if (max < min) return min;
        return Math.min(Math.max(value, min), max);
    }

    function intersect(a, b) {
        var left = Math.max(a.left, b.left);
        var top = Math.max(a.top, b.top);
        var right = Math.min(a.right, b.right);
        var bottom = Math.min(a.bottom, b.bottom);
        return {
            left: left,
            top: top,
            right: right,
            bottom: bottom,
            width: Math.max(0, right - left),
            height: Math.max(0, bottom - top)
        };
    }

    /*
     * Pure placement contract. `trigger` and `bounds` are rectangles in the
     * same coordinate space (client/viewport pixels). Returns the menu's
     * outer rectangle plus the room it may occupy before it must scroll.
     */
    function computeLayout(trigger, bounds, options) {
        var opts = options || {};
        var itemHeight = opts.itemHeight || ITEM_MIN;
        var itemCount = Math.max(1, opts.itemCount || 1);
        var pad = opts.pad == null ? PAD : opts.pad;
        var gap = opts.gap == null ? GAP : opts.gap;
        var maxWidth = opts.maxWidth || MENU_WIDTH;

        var above = trigger.top - bounds.top - gap;
        var below = bounds.bottom - trigger.bottom - gap;
        var sheet = Math.max(above, below) < 2 * itemHeight;
        var room = Math.max(0, sheet ? bounds.height - pad * 2 : Math.max(above, below));
        var width = Math.max(0, sheet
            ? bounds.width - pad * 2
            : Math.min(maxWidth, bounds.width - pad * 2));
        var mode = sheet ? "sheet" : (above > below ? "above" : "below");
        var left = sheet
            ? bounds.left + pad
            : clamp(trigger.left, bounds.left + pad, bounds.right - pad - width);
        var top;
        if (sheet) {
            top = bounds.top + pad;
        } else if (mode === "above") {
            top = trigger.top - gap - Math.min(itemCount * itemHeight, room);
        } else {
            top = trigger.bottom + gap;
        }

        return {
            mode: mode,
            left: left,
            top: top,
            width: width,
            room: room,
            maxHeight: room,
            gap: gap,
            pad: pad,
            itemHeight: itemHeight,
            itemCount: itemCount
        };
    }

    var win = typeof window !== "undefined" ? window : null;
    var doc = typeof document !== "undefined" ? document : null;
    var viewport = win && win.visualViewport ? win.visualViewport : null;
    var frame = 0;
    var teardown = [];

    function isOpen() {
        return !!menu && !menu.hidden;
    }

    function schedulePlace() {
        if (frame) return;
        if (win && win.requestAnimationFrame) {
            frame = win.requestAnimationFrame(function () {
                frame = 0;
                place();
            });
            return;
        }
        frame = (win && win.setTimeout ? win.setTimeout : setTimeout)(function () {
            frame = 0;
            place();
        }, 0);
    }

    function viewportBounds() {
        var view = {
            left: 0,
            top: 0,
            right: (win && win.innerWidth) || 0,
            bottom: (win && win.innerHeight) || 0
        };
        if (viewport) {
            view.left = viewport.offsetLeft || 0;
            view.top = viewport.offsetTop || 0;
            view.right = view.left + (viewport.width || view.right);
            view.bottom = view.top + (viewport.height || view.bottom);
        }
        return intersect(host.getBoundingClientRect(), view);
    }

    function place() {
        if (!isOpen()) return;
        var hostRect = host.getBoundingClientRect();
        var trigger = newBtn.getBoundingClientRect();
        var layout = computeLayout(trigger, viewportBounds(), {
            itemCount: items.length,
            itemHeight: ITEM_MIN
        });

        menu.classList.toggle("xrm-new-dropdown--sheet", layout.mode === "sheet");
        menu.style.setProperty("--xrm-menu-room", layout.room + "px");
        menu.style.left = Math.round(layout.left - hostRect.left) + "px";
        menu.style.right = "auto";
        menu.style.width = Math.round(layout.width) + "px";
        menu.style.maxHeight = Math.round(layout.maxHeight) + "px";
        menu.style.top = Math.round(layout.top - hostRect.top) + "px";

        // An "above" menu needs its measured height to finish the flip.
        if (layout.mode === "above") {
            var height = Math.min(menu.offsetHeight || layout.room, layout.room);
            var flipped = trigger.top - layout.gap - height;
            menu.style.top = Math.round(flipped - hostRect.top) + "px";
        }
    }

    function reveal(item) {
        var top = item.offsetTop;
        var bottom = top + item.offsetHeight;
        if (top < menu.scrollTop) menu.scrollTop = top;
        else if (bottom > menu.scrollTop + menu.clientHeight) {
            menu.scrollTop = bottom - menu.clientHeight;
        }
    }

    function focusItem(item) {
        if (!item) return;
        item.focus();
        reveal(item);
    }

    function openMenu(focusFirst) {
        if (!isOpen()) {
            menu.hidden = false;
            newBtn.setAttribute("aria-expanded", "true");
        }
        place();
        if (focusFirst) focusItem(items[0]);
    }

    function closeMenu(options) {
        if (!isOpen()) return;
        menu.hidden = true;
        menu.classList.remove("xrm-new-dropdown--sheet");
        newBtn.setAttribute("aria-expanded", "false");
        if (options && options.restoreFocus && newBtn.isConnected !== false) {
            newBtn.focus();
        }
    }

    // Handlers are named so destroy() can detach every listener when the XRM
    // window closes (the app fragment may be swapped by the desktop shell).
    function onToggle(event) {
        event.stopPropagation();
        if (isOpen()) closeMenu({ restoreFocus: false });
        else openMenu(event.detail === 0);
    }

    function onTriggerKey(event) {
        if (event.key !== "ArrowDown" && event.key !== "ArrowUp") return;
        event.preventDefault();
        if (!isOpen()) openMenu(false);
        focusItem(event.key === "ArrowDown" ? items[0] : items[items.length - 1]);
    }

    function onMenuKey(event) {
        var current = items.indexOf(doc.activeElement);
        if (event.key === "Escape") {
            event.preventDefault();
            event.stopPropagation();
            closeMenu({ restoreFocus: true });
            return;
        }
        if (event.key === "ArrowDown") {
            event.preventDefault();
            focusItem(items[Math.min(items.length - 1, current + 1)]);
        } else if (event.key === "ArrowUp") {
            event.preventDefault();
            focusItem(items[Math.max(0, current - 1)]);
        } else if (event.key === "Home") {
            event.preventDefault();
            focusItem(items[0]);
        } else if (event.key === "End") {
            event.preventDefault();
            focusItem(items[items.length - 1]);
        }
    }

    function onMenuFocus(event) {
        if (event.target && event.target.tagName === "BUTTON") reveal(event.target);
    }

    function onMenuBlur(event) {
        if (!event.relatedTarget) return;
        if (!menu.contains(event.relatedTarget) && event.relatedTarget !== newBtn) {
            closeMenu({ restoreFocus: false });
        }
    }

    function onItemClick() {
        if (win) win.__xrmNewMenuReturnFocus = newBtn;
        closeMenu({ restoreFocus: false });
    }

    // A vertical pan must not turn into an accidental record form. Suppress
    // the click that follows a drag inside the scrolling menu.
    var panStart = null;
    var panned = false;

    function onPanStart(event) {
        panStart = { x: event.clientX || 0, y: event.clientY || 0 };
        panned = false;
    }

    function onPanMove(event) {
        if (!panStart) return;
        var dx = Math.abs((event.clientX || 0) - panStart.x);
        var dy = Math.abs((event.clientY || 0) - panStart.y);
        if (dx > 8 || dy > 8) panned = true;
    }

    function onPanEnd() {
        (win && win.setTimeout ? win.setTimeout : setTimeout)(function () {
            panStart = null;
            panned = false;
        }, 0);
    }

    function onPanClick(event) {
        // Keyboard/programmatic activation has detail 0 and is never a pan.
        if (!panned || event.detail === 0) return;
        event.preventDefault();
        event.stopPropagation();
    }

    function onDocumentClick(event) {
        if (!isOpen()) return;
        if (menu.contains(event.target) || newBtn.contains(event.target)) return;
        closeMenu({ restoreFocus: false });
    }

    function onDocumentKey(event) {
        if (event.key === "Escape" && isOpen()) closeMenu({ restoreFocus: true });
    }

    function onOrientation() {
        schedulePlace();
        (win && win.setTimeout ? win.setTimeout : setTimeout)(place, 180);
    }

    function onWindowClose(event) {
        var id = event && event.detail && event.detail.id;
        var owner = root.closest(".window-element, .window-element-glass, .window");
        var ownerId = owner && owner.id ? owner.id.replace(/^window-/, "") : "";
        if (id && ownerId && id === ownerId) destroy();
    }

    function listen(target, type, handler, options) {
        if (!target || !target.addEventListener) return;
        target.addEventListener(type, handler, options);
        teardown.push(function () {
            target.removeEventListener(type, handler, options);
        });
    }

    function destroy() {
        closeMenu({ restoreFocus: false });
        while (teardown.length) teardown.pop()();
        if (frame && win && win.cancelAnimationFrame) win.cancelAnimationFrame(frame);
        frame = 0;
    }

    var root = doc ? doc.querySelector(".xrm-container") : null;
    var newBtn = doc ? doc.getElementById("xrm-new-btn") : null;
    var menu = doc ? doc.getElementById("xrm-new-dropdown") : null;
    var host = doc ? doc.getElementById("xrm-new-host") : null;
    var items = menu ? Array.prototype.slice.call(menu.querySelectorAll("button")) : [];

    if (win) {
        win.XrmNewMenu = {
            computeLayout: computeLayout,
            open: openMenu,
            close: closeMenu,
            fit: place,
            isOpen: isOpen,
            destroy: destroy
        };
    }

    if (!doc || !root || !newBtn || !menu || !host) return;

    listen(newBtn, "click", onToggle);
    listen(newBtn, "keydown", onTriggerKey);
    listen(menu, "keydown", onMenuKey);
    listen(menu, "focusin", onMenuFocus);
    listen(menu, "focusout", onMenuBlur);
    listen(menu, "pointerdown", onPanStart);
    listen(menu, "pointermove", onPanMove);
    listen(menu, "pointerup", onPanEnd);
    listen(menu, "pointercancel", onPanEnd);
    listen(menu, "click", onPanClick, true);
    items.forEach(function (item) {
        listen(item, "click", onItemClick);
    });
    listen(doc, "click", onDocumentClick);
    listen(doc, "keydown", onDocumentKey);
    listen(win, "resize", schedulePlace);
    listen(win, "orientationchange", onOrientation);
    listen(doc, "gb-window-close", onWindowClose);
    if (viewport) {
        listen(viewport, "resize", schedulePlace);
        listen(viewport, "scroll", schedulePlace);
    }
    // The desktop resize grip changes the window element, not the browser
    // viewport, so re-fit whenever the app host itself changes size.
    if (typeof ResizeObserver === "function") {
        var observer = new ResizeObserver(schedulePlace);
        observer.observe(host);
        teardown.push(function () { observer.disconnect(); });
    }
})();
