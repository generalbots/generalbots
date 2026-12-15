"use strict";

/* #3819 — the recipient move menu (Move a To chip to Cc/Bcc and back).
 *
 * The composer is a modal <dialog>, so it lives in the browser top layer. A
 * menu appended to <body> can never paint above it or receive the tap: the
 * press lands on whatever composer field happens to sit under the visible
 * menu. This module owns ONE menu, appends it to the chip's dialog, gives it
 * its own stacking context and pointer events, and keeps every option a 44px
 * target inside the viewport at 320/360/390px.
 *
 * Escape and an outside press dismiss only the menu and leave the chip where
 * it was. Choosing a field calls GBRecipientChips.moveChip, which renders the
 * source and destination lists and reveals the destination row before focus;
 * the outgoing payload reads the same chip model, so it cannot disagree.
 */
(function () {
    var MENU_ID = "recipient-move-menu";
    var MENU_MARGIN = 8;
    var TARGETS = [
        { field: "to", label: "mail-to", fallback: "To" },
        { field: "cc", label: "mail-cc", fallback: "Cc" },
        { field: "bcc", label: "mail-bcc", fallback: "Bcc" }
    ];
    var menu = null;
    var heading = null;
    var context = null;
    var bound = false;
    /* Escape fires keydown and then the modal dialog's native `cancel`. The
     * keydown closes the menu, leaving no context for the later cancel, which
     * would then close the composer too. Remember the Escape just long enough
     * to consume its own cancel request. */
    var escapeCancelUntil = 0;

    function mailT(key, fallback, params) {
        if (typeof window.gbT === "function") return window.gbT(key, fallback, params);
        var text = fallback == null ? key : String(fallback);
        if (params) {
            Object.keys(params).forEach(function (name) {
                text = text.split("{" + name + "}").join(String(params[name]));
            });
        }
        return text;
    }

    function labelFor(field) {
        for (var i = 0; i < TARGETS.length; i += 1) {
            if (TARGETS[i].field === field) return mailT(TARGETS[i].label, TARGETS[i].fallback);
        }
        return field;
    }

    function ownerFor(anchor) {
        if (anchor && typeof anchor.closest === "function") {
            var dialog = anchor.closest("dialog");
            if (dialog) return dialog;
        }
        return document.getElementById("compose-modal") || document.body;
    }

    function viewport() {
        var doc = document.documentElement || {};
        return {
            width: Number(window.innerWidth || doc.clientWidth || 360),
            height: Number(window.innerHeight || doc.clientHeight || 640)
        };
    }

    function clamp(value, min, max) {
        return Math.min(Math.max(value, min), Math.max(min, max));
    }

    function ensureMenu(owner) {
        if (!menu) {
            menu = document.createElement("div");
            menu.id = MENU_ID;
            menu.className = "recipient-move-menu";
            menu.setAttribute("role", "menu");
            menu.setAttribute("aria-labelledby", MENU_ID + "-heading");
            heading = document.createElement("div");
            heading.id = MENU_ID + "-heading";
            heading.className = "recipient-move-heading";
            heading.setAttribute("role", "presentation");
            heading.style.padding = "8px 8px 4px";
            heading.style.fontSize = "var(--id-text-xs)";
            heading.style.color = "var(--id-muted)";
            heading.style.whiteSpace = "normal";
            heading.style.overflowWrap = "anywhere";
            menu.appendChild(heading);
            /* Every inline declaration here compensates for the menu having
             * been positioned on <body> before; the stylesheet keeps the
             * identity colours, border and shadow. */
            menu.style.position = "fixed";
            menu.style.zIndex = "2147483000";
            menu.style.isolation = "isolate";
            menu.style.display = "flex";
            menu.style.flexDirection = "column";
            menu.style.pointerEvents = "auto";
            menu.style.touchAction = "manipulation";
            menu.style.overscrollBehavior = "contain";
            menu.style.boxSizing = "border-box";
            menu.addEventListener("keydown", onMenuKeydown);
        }
        if (menu.parentNode !== owner) owner.appendChild(menu);
        return menu;
    }

    function enabledOptions() {
        return Array.prototype.filter.call(menu ? menu.children : [], function (node) {
            return node.tagName === "BUTTON" && !node.disabled;
        });
    }

    /* role="menu" is a keyboard widget: Arrows move between enabled choices,
     * Home/End jump to the edges, and the disabled source field is skipped. */
    function onMenuKeydown(event) {
        if (!context || !menu) return;
        var items = enabledOptions();
        if (!items.length) return;
        var index = items.indexOf(event.target);
        var next = null;
        if (event.key === "ArrowDown") next = items[(index + 1) % items.length];
        else if (event.key === "ArrowUp") next = items[(index - 1 + items.length) % items.length];
        else if (event.key === "Home") next = items[0];
        else if (event.key === "End") next = items[items.length - 1];
        if (!next) return;
        event.preventDefault();
        event.stopPropagation();
        if (typeof next.focus === "function") next.focus();
    }

    function option(target) {
        var item = document.createElement("button");
        item.type = "button";
        item.setAttribute("role", "menuitem");
        item.textContent = labelFor(target.field);
        item.disabled = target.field === context.field;
        if (item.disabled) item.setAttribute("aria-disabled", "true");
        item.style.minHeight = "44px";
        item.style.minWidth = "44px";
        item.style.width = "100%";
        item.style.boxSizing = "border-box";
        item.style.padding = "8px 12px";
        item.style.textAlign = "left";
        item.style.pointerEvents = "auto";
        item.style.touchAction = "manipulation";
        item.addEventListener("pointerdown", function (event) {
            /* Keep the press on the menu; the outside-press handler runs in
             * the capture phase and must not dismiss before the click. */
            event.stopPropagation();
        });
        item.addEventListener("click", function (event) {
            event.preventDefault();
            event.stopPropagation();
            choose(target.field);
        });
        return item;
    }

    function position(anchor) {
        if (!menu || !anchor || typeof anchor.getBoundingClientRect !== "function") return;
        var rect = anchor.getBoundingClientRect();
        var view = viewport();
        var availableWidth = Math.max(44, view.width - MENU_MARGIN * 2);
        menu.style.maxWidth = availableWidth + "px";
        menu.style.maxHeight = Math.max(44, view.height - MENU_MARGIN * 2) + "px";
        menu.style.overflowY = "auto";
        var measured = typeof menu.getBoundingClientRect === "function"
            ? menu.getBoundingClientRect()
            : { width: 0, height: 0 };
        var width = clamp(Math.max(measured.width || 0, 200), 44, availableWidth);
        var height = Math.min(
            measured.height || (menu.children.length * 44 + 24),
            Math.max(44, view.height - MENU_MARGIN * 2)
        );
        var left = clamp(rect.left, MENU_MARGIN, view.width - width - MENU_MARGIN);
        var below = rect.bottom + 4;
        var above = rect.top - height - 4;
        var top = below;
        if (below + height > view.height - MENU_MARGIN && above >= MENU_MARGIN) top = above;
        top = clamp(top, MENU_MARGIN, view.height - height - MENU_MARGIN);
        menu.style.width = width + "px";
        menu.style.left = left + "px";
        menu.style.top = top + "px";
    }

    function open(field, chip, anchor) {
        if (!field || !chip || !anchor) return;
        escapeCancelUntil = 0;
        close(false);
        context = { field: field, chip: chip, anchor: anchor };
        ensureMenu(ownerFor(anchor));
        heading.textContent = mailT(
            "mail-recipient-move-heading",
            "Move {address} to…",
            { address: chip.email }
        );
        while (menu.children.length > 1) {
            menu.removeChild(menu.children[menu.children.length - 1]);
        }
        TARGETS.forEach(function (target) { menu.appendChild(option(target)); });
        menu.style.display = "flex";
        anchor.setAttribute("aria-expanded", "true");
        anchor.setAttribute("aria-controls", MENU_ID);
        bindGlobals();
        position(anchor);
        var first = menu.querySelector("button:not([disabled])");
        if (first && typeof first.focus === "function") first.focus();
    }

    function choose(target) {
        if (!context || target === context.field) return;
        var current = context;
        close(false);
        var chips = window.GBRecipientChips;
        if (chips && typeof chips.moveChip === "function") {
            chips.moveChip(current.field, target, current.chip);
        }
    }

    function close(restoreFocus) {
        var current = context;
        context = null;
        if (menu) {
            if (menu.parentNode) menu.parentNode.removeChild(menu);
            menu.style.display = "none";
        }
        if (current && current.anchor) {
            current.anchor.setAttribute("aria-expanded", "false");
            current.anchor.removeAttribute("aria-controls");
            if (restoreFocus && typeof current.anchor.focus === "function") current.anchor.focus();
        }
    }

    function onOutsidePress(event) {
        if (!context || !menu) return;
        var target = event.target;
        if (menu.contains(target)) return;
        if (context.anchor === target || context.anchor.contains(target)) return;
        close(false);
    }

    function onEscape(event) {
        if (!context || (event.key !== "Escape" && event.key !== "Esc")) return;
        event.preventDefault();
        if (event.stopImmediatePropagation) event.stopImmediatePropagation();
        event.stopPropagation();
        escapeCancelUntil = Date.now() + 1000;
        close(true);
    }

    /* Phone Back reaches a modal <dialog> as a cancel request, not a keydown.
     * While the menu is open it is the only thing Back may dismiss; the same
     * request follows an Escape that already closed the menu. */
    function onCancel(event) {
        if (Date.now() < escapeCancelUntil) {
            escapeCancelUntil = 0;
            event.preventDefault();
            if (event.stopPropagation) event.stopPropagation();
            return;
        }
        if (!context) return;
        event.preventDefault();
        if (event.stopPropagation) event.stopPropagation();
        close(true);
    }

    function onViewChange() {
        if (context) position(context.anchor);
    }

    function bindGlobals() {
        if (!bound) {
            bound = true;
            document.addEventListener("pointerdown", onOutsidePress, true);
            document.addEventListener("mousedown", onOutsidePress, true);
            document.addEventListener("keydown", onEscape, true);
            if (typeof window.addEventListener === "function") {
                window.addEventListener("scroll", onViewChange, true);
                window.addEventListener("resize", onViewChange);
            }
        }
        var modal = document.getElementById("compose-modal");
        if (modal && modal.dataset && modal.dataset.gbMoveCloseBound !== "1") {
            modal.dataset.gbMoveCloseBound = "1";
            modal.addEventListener("close", function () { close(false); });
            modal.addEventListener("cancel", onCancel);
        }
    }

    window.GBRecipientMove = {
        open: open,
        close: close
    };

    bindGlobals();
})();
