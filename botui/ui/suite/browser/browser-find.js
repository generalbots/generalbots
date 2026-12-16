(function () {
    "use strict";

    var root = document.currentScript && document.currentScript.closest('[id^="window-body-"]') || document;
    var api = root.__gbBrowserApi;
    if (!api) return;
    var panel = root.querySelector("#browser-findbar");
    var input = root.querySelector("#browser-find-input");
    var count = root.querySelector("#browser-find-count");
    if (!panel || !input || !count) return;
    var records = new WeakMap();
    var highlightedDocument = null;
    var highlightName = "gb-browser-find-" + (root.id || "standalone");

    function t(key, fallback, params) {
        return window.gbT ? window.gbT(key, fallback, params) : fallback.replace(/\{(\w+)\}/g, function (_, name) {
            return params && params[name] !== undefined ? params[name] : "";
        });
    }

    function clearHighlight() {
        if (highlightedDocument && highlightedDocument.defaultView && highlightedDocument.defaultView.CSS &&
            highlightedDocument.defaultView.CSS.highlights) {
            highlightedDocument.defaultView.CSS.highlights.delete(highlightName);
        }
        if (highlightedDocument) {
            var style = highlightedDocument.getElementById(highlightName);
            if (style) style.remove();
        }
        highlightedDocument = null;
    }

    function current() {
        return api.pageAt(api.activeTab());
    }

    function render() {
        clearHighlight();
        var page = current();
        if (!page || !page.pageEl) return;
        var record = records.get(page) || { query: "", index: 0 };
        input.value = record.query;
        if (!record.query) { count.textContent = ""; return; }
        var frame = page.pageEl.querySelector("iframe.browser-canvas");
        var doc;
        try { doc = frame && frame.contentDocument; } catch (error) { doc = null; }
        if (!doc || !doc.body || !doc.defaultView || !doc.defaultView.CSS || !doc.defaultView.CSS.highlights ||
            typeof doc.defaultView.Highlight !== "function") {
            count.textContent = t("browser-find-unavailable", "Find is unavailable for this page");
            return;
        }
        var walker = doc.createTreeWalker(doc.body, NodeFilter.SHOW_TEXT);
        var ranges = [];
        var needle = record.query.toLocaleLowerCase();
        var node;
        while ((node = walker.nextNode())) {
            if (!node.parentElement || node.parentElement.closest("script, style, noscript")) continue;
            var haystack = node.textContent.toLocaleLowerCase();
            var offset = 0;
            while ((offset = haystack.indexOf(needle, offset)) !== -1) {
                var range = doc.createRange();
                range.setStart(node, offset);
                range.setEnd(node, offset + record.query.length);
                ranges.push(range);
                offset += needle.length;
            }
        }
        if (ranges.length > 0) {
            record.index = Math.min(record.index, ranges.length - 1);
            var style = doc.createElement("style");
            style.id = highlightName;
            var palette = getComputedStyle(root);
            style.textContent = ":" + ":high" + "light(" + highlightName + ") { background: " +
                (palette.getPropertyValue("--id-accent").trim() || "Highlight") + "; color: " +
                (palette.getPropertyValue("--id-paper").trim() || "HighlightText") + "; }";
            doc.head.appendChild(style);
            doc.defaultView.CSS.highlights.set(highlightName, new doc.defaultView.Highlight(...ranges));
            ranges[record.index].startContainer.parentElement.scrollIntoView({ block: "center", behavior: "smooth" });
            highlightedDocument = doc;
        } else record.index = 0;
        record.total = ranges.length;
        records.set(page, record);
        count.textContent = t("browser-find-count", "{count} matches", { count: ranges.length });
    }

    function step(direction) {
        var page = current();
        if (!page) return;
        var record = records.get(page);
        if (!record || !record.query) return;
        var total = record.total || 0;
        if (!total) return;
        record.index = (record.index + direction + total) % total;
        render();
    }

    function open() {
        panel.hidden = false;
        render();
        input.focus();
        input.select();
    }

    function close() {
        clearHighlight();
        panel.hidden = true;
        count.textContent = "";
        api.focusAddress();
    }

    input.addEventListener("input", function () {
        var page = current();
        if (!page) return;
        records.set(page, { query: input.value, index: 0 });
        render();
    });
    input.addEventListener("keydown", function (event) {
        if (event.key !== "Enter") return;
        event.preventDefault();
        step(event.shiftKey ? -1 : 1);
    });
    root.querySelector("#browser-find-prev").addEventListener("click", function () { step(-1); });
    root.querySelector("#browser-find-next").addEventListener("click", function () { step(1); });
    root.querySelector("#browser-find-close").addEventListener("click", close);
    api.openFind = open;
    api.closeFind = close;
    api.findVisible = function () { return !panel.hidden; };
    api.syncFind = function () { if (!panel.hidden) render(); };
    api.clearFindForPage = function (page) {
        if (page === current()) clearHighlight();
        records.delete(page);
        if (page === current() && !panel.hidden) {
            input.value = "";
            count.textContent = "";
        }
    };
    api.onDispose(clearHighlight);
})();
