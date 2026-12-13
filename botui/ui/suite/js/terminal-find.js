"use strict";
/* Terminal find bar (#3491): matches, navigation and the per-tab search state. */
(function (window) {
    if (window.GBTerminalFind) return;

    function t(key, fallback, params) {
        var text = window.gbT ? window.gbT(key, fallback, params) : fallback;
        text = text == null ? "" : String(text);
        Object.keys(params || {}).forEach(function (name) {
            text = text.split("{" + name + "}").join(String(params[name]));
        });
        return text;
    }

    function matches(app, tab, query) {
        var out = [];
        if (!query) return out;
        var buffer = tab.term.buffer.active;
        var needle = query.toLowerCase();
        for (var row = 0; row < buffer.length; row++) {
            var line = buffer.getLine(row);
            if (!line) continue;
            var text = line.translateToString(true).toLowerCase();
            var index = text.indexOf(needle);
            while (index !== -1) {
                out.push({ row: row, col: index, len: query.length });
                index = text.indexOf(needle, index + needle.length);
            }
        }
        return out;
    }

    function open(app) {
        var tab = app.activeTab();
        if (!tab || !app.findBar) return;
        app.findBar.hidden = false;
        app.findInput.value = tab.search.query || "";
        app.findInput.focus();
        app.findInput.select();
        run(app);
    }

    function close(app) {
        if (app.findBar) app.findBar.hidden = true;
        var tab = app.activeTab();
        if (tab) tab.term.focus();
    }

    function sync(app) {
        var tab = app.activeTab();
        if (!app.findBar || !tab) return;
        app.findInput.value = tab.search.query || "";
        updateCount(app);
    }

    function run(app) {
        var tab = app.activeTab();
        if (!tab || !app.findInput) return;
        tab.search.query = app.findInput.value;
        tab.search.matches = matches(app, tab, tab.search.query);
        tab.search.index = tab.search.matches.length ? 0 : -1;
        updateCount(app);
        if (tab.search.matches.length) goto(app, tab, 0);
        else tab.term.clearSelection();
    }

    function step(app, delta) {
        var tab = app.activeTab();
        if (!tab || !app.findBar || app.findBar.hidden) return;
        if (!tab.search.matches.length) {
            run(app);
            return;
        }
        var total = tab.search.matches.length;
        var next = (tab.search.index + delta + total) % total;
        tab.search.index = next;
        goto(app, tab, next);
        updateCount(app);
    }

    function goto(app, tab, index) {
        var match = tab.search.matches[index];
        if (!match) return;
        tab.term.scrollToLine(Math.max(0, match.row - Math.floor(tab.term.rows / 3)));
        tab.term.select(match.col, match.row, match.len);
        /* Keep focus where the user is: the find input after typing/Enter, or
         * the terminal after F3. closeFind() restores the terminal explicitly. */
    }

    function updateCount(app) {
        if (!app.findCount) return;
        var tab = app.activeTab();
        if (!tab || !tab.search.query) {
            app.findCount.textContent = "0 / 0";
            return;
        }
        var total = tab.search.matches.length;
        app.findCount.textContent = total
            ? (tab.search.index + 1) + " / " + total
            : t("terminal-find-none", "No matches");
    }

    window.GBTerminalFind = {
        matches: matches,
        open: open,
        close: close,
        sync: sync,
        run: run,
        step: step,
        goto: goto,
        updateCount: updateCount
    };
})(window);
