
(function (window) {
    "use strict";

    function labelText(key, fallback) {
        return typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
    }

    function normalizeColor(value) {
        if (value == null) return "";
        const text = String(value).trim().toLowerCase();
        if (/^#[0-9a-f]{6}$/.test(text)) return text;
        if (/^#[0-9a-f]{3}$/.test(text)) {
            return "#" + text[1] + text[1] + text[2] + text[2] + text[3] + text[3];
        }
        const match = text.match(/^rgba?\(\s*([0-9.]+)(?:\s*,\s*|\s+)([0-9.]+)(?:\s*,\s*|\s+)([0-9.]+)/);
        if (!match) return "";
        const channels = match.slice(1, 4).map(function (part) {
            let n = Math.round(parseFloat(part));
            if (typeof n !== "number" || n !== n) return null;
            n = Math.max(0, Math.min(255, n));
            const hex = n.toString(16);
            return hex.length === 1 ? "0" + hex : hex;
        });
        if (channels.indexOf(null) >= 0) return "";
        return "#" + channels.join("");
    }

    function computedColor(el) {
        if (!el) return "";
        try {
            if (typeof window.getComputedStyle === "function") {
                const style = window.getComputedStyle(el);
                const color = normalizeColor(style && style.color);
                if (color) return color;
            }
        } catch (error) {
            // Fall back to the inline style when computed styles are unavailable.
        }
        return el.style ? normalizeColor(el.style.color) : "";
    }

    function rangeInside(editor, range) {
        if (!editor || !range) return false;
        const node = range.commonAncestorContainer || range.startContainer;
        if (!node) return false;
        if (node === editor) return true;
        return typeof editor.contains === "function" ? editor.contains(node) : false;
    }

    function rangeCollapsed(range) {
        if (!range) return true;
        if (typeof range.collapsed === "boolean") return range.collapsed;
        return range.startContainer === range.endContainer && range.startOffset === range.endOffset;
    }

    function rangeIntersectsNode(range, node) {
        if (typeof range.intersectsNode === "function") {
            try { return range.intersectsNode(node); } catch (error) { /* fall through */ }
        }
        const root = range.commonAncestorContainer;
        if (!root) return false;
        if (root.nodeType === 3) return node === root;
        return root === node || (typeof root.contains === "function" && root.contains(node));
    }

    function bindTextColor(editor, textColor) {
        if (!editor || !textColor || textColor.__gbPaperColorBound) return;
        textColor.__gbPaperColorBound = true;

        function currentEditor() {
            if (window.__gbPaper && typeof window.__gbPaper.getEditor === "function") {
                const live = window.__gbPaper.getEditor();
                if (live) return live;
            }
            if (editor && (typeof editor.isConnected !== "boolean" || editor.isConnected)) return editor;
            return null;
        }

        const initial = normalizeColor(textColor.value) || "#2c2c2c";
        textColor.setAttribute("data-color-state", initial);
        textColor.setAttribute("aria-valuetext", initial);

        let savedRange = null;

        function selectionInEditor() {
            const selection = typeof window.getSelection === "function" ? window.getSelection() : null;
            if (!selection || !selection.rangeCount) return null;
            const range = selection.getRangeAt(0);
            return rangeInside(currentEditor(), range) ? range : null;
        }

        function cloneRange(range) {
            if (!range) return null;
            try { return typeof range.cloneRange === "function" ? range.cloneRange() : range; } catch (error) { return range; }
        }

        function rememberSelection() {
            const range = selectionInEditor();
            if (!range) return false;
            savedRange = cloneRange(range);
            return true;
        }

        function chooseCommitRange() {
            const current = selectionInEditor();
            const currentRange = cloneRange(current);
            const previous = savedRange && rangeInside(currentEditor(), savedRange) ? savedRange : null;
            if (currentRange && !rangeCollapsed(currentRange)) return currentRange;
            if (previous && !rangeCollapsed(previous)) return previous;
            return currentRange || previous;
        }

        function restoreRange(range) {
            const live = currentEditor();
            if (!range || !rangeInside(live, range)) return false;
            try {
                if (live && typeof live.focus === "function") live.focus({ preventScroll: true });
            } catch (error) {
                // Focus may not accept options in older engines.
            }
            try {
                const selection = typeof window.getSelection === "function" ? window.getSelection() : null;
                if (!selection) return false;
                selection.removeAllRanges();
                selection.addRange(range);
                return true;
            } catch (error) {
                return false;
            }
        }

        function setPickerState(color, mixed) {
            if (mixed) {
                const description = labelText("paper-text-color-mixed", "Mixed colors");
                textColor.setAttribute("data-color-state", "mixed");
                textColor.setAttribute("aria-valuetext", description);
                textColor.setAttribute("aria-description", description);
                return;
            }
            if (!color) return;
            textColor.value = color;
            textColor.setAttribute("data-color-state", color);
            textColor.setAttribute("aria-valuetext", color);
            textColor.removeAttribute("aria-description");
        }

        function syncColorState() {
            const range = selectionInEditor();
            if (!range) return;
            const colors = [];
            if (rangeCollapsed(range)) {
                const start = range.startContainer;
                const element = start && start.nodeType === 1
                    ? start
                    : (start ? start.parentElement || start.parentNode : null);
                const color = computedColor(element);
                if (color) colors.push(color);
            } else if (range.startContainer === range.endContainer && range.startContainer.nodeType === 3) {
                const color = computedColor(range.startContainer.parentElement || range.startContainer.parentNode);
                if (color) colors.push(color);
            } else {
                const live = currentEditor();
                if (!live) return;
                const doc = live.ownerDocument || document;
                if (doc && typeof doc.createTreeWalker === "function") {
                    const walker = doc.createTreeWalker(live, 4, null, false);
                    let node = walker.nextNode();
                    while (node) {
                        if (String(node.nodeValue || "").trim() && rangeIntersectsNode(range, node)) {
                            const color = computedColor(node.parentElement || node.parentNode);
                            if (color && colors.indexOf(color) < 0) colors.push(color);
                        }
                        node = walker.nextNode();
                    }
                }
                if (!colors.length) {
                    const ancestor = range.commonAncestorContainer;
                    const element = ancestor && ancestor.nodeType === 1
                        ? ancestor
                        : (ancestor ? ancestor.parentElement || ancestor.parentNode : null);
                    const color = computedColor(element);
                    if (color) colors.push(color);
                }
            }
            if (colors.length > 1) {
                setPickerState("", true);
                return;
            }
            if (colors.length === 1) {
                setPickerState(colors[0], false);
                return;
            }
            try {
                const live = currentEditor();
                const doc = live && live.ownerDocument ? live.ownerDocument : document;
                if (doc && typeof doc.queryCommandValue === "function") {
                    const commandColor = normalizeColor(doc.queryCommandValue("foreColor"));
                    if (commandColor) setPickerState(commandColor, false);
                }
            } catch (error) {
                // No selection color available; keep the current control state.
            }
        }

        function applyTextColor() {
            const hex = normalizeColor(textColor.value);
            if (!hex) {
                syncColorState();
                return;
            }
            const range = chooseCommitRange();
            if (!range || !restoreRange(range)) {
                syncColorState();
                return;
            }
            if (typeof window.gbFormat !== "function") {
                syncColorState();
                return;
            }
            try {
                window.gbFormat("styleWithCSS", true);
                const applied = window.gbFormat("foreColor", hex) !== false;
                if (!applied) {
                    syncColorState();
                    return;
                }
            } catch (error) {
                syncColorState();
                return;
            }
            setPickerState(hex, false);
            try {
                let event = null;
                if (typeof window.Event === "function") {
                    event = new window.Event("input", { bubbles: true });
                } else if (typeof document.createEvent === "function") {
                    event = document.createEvent("Event");
                    event.initEvent("input", true, false);
                }
                const live = currentEditor();
                if (event && live && typeof live.dispatchEvent === "function") live.dispatchEvent(event);
            } catch (error) {
                // The currentEditor() still holds the formatted DOM without the notification.
            }
            try {
                const selection = typeof window.getSelection === "function" ? window.getSelection() : null;
                if (selection && selection.rangeCount) savedRange = cloneRange(selection.getRangeAt(0));
            } catch (error) {
                // Keep the previous range snapshot.
            }
        }

        ["pointerdown", "mousedown", "touchstart", "focus"].forEach(function (type) {
            textColor.addEventListener(type, function () {
                rememberSelection();
                syncColorState();
            }, true);
        });
        textColor.addEventListener("change", applyTextColor);
        const activeBinder = {
            isTarget(event) {
                const live = currentEditor();
                if (!live) return false;
                return !event || !event.target || event.target === live ||
                    !!(live.contains && live.contains(event.target));
            },
            remember(event) {
                if (!this.isTarget(event)) return;
                rememberSelection();
            },
            input(event) {
                if (!this.isTarget(event)) return;
                rememberSelection();
                syncColorState();
            },
            selection() {
                if (selectionInEditor()) {
                    rememberSelection();
                    syncColorState();
                }
            },
        };
        const events = window.__gbPaperTextColorEvents || {};
        events.active = activeBinder;
        if (!window.__gbPaperTextColorEvents) {
            window.__gbPaperTextColorEvents = events;
            const callActive = function (method) {
                return function (event) {
                    const current = window.__gbPaperTextColorEvents && window.__gbPaperTextColorEvents.active;
                    if (current && typeof current[method] === "function") current[method](event);
                };
            };
            document.addEventListener("mouseup", callActive("remember"), true);
            document.addEventListener("keyup", callActive("remember"), true);
            document.addEventListener("focusout", callActive("remember"), true);
            document.addEventListener("input", callActive("input"), true);
            document.addEventListener("selectionchange", callActive("selection"));
        }
        syncColorState();
    }

    window.__gbPaperTextColor = {
        bind: bindTextColor,
        normalizeColor: normalizeColor
    };
})(window);
