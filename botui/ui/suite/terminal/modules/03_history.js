/* Terminal history drawer: reconnectable live sessions, persisted saved
 * sessions and the durable command audit (list + read one entry). */
(function (window) {
    "use strict";
    if (window.GBTerminalHistory) return;

    function t(key, fallback, params) {
        return window.GBTerminalAuth
            ? window.GBTerminalAuth.t(key, fallback, params)
            : (window.gbT ? window.gbT(key, fallback, params) : fallback);
    }

    function auth() {
        return window.GBTerminalAuth || {
            getJson: function (path) {
                return fetch(path, { credentials: "same-origin" }).then(function (r) {
                    return r.json().catch(function () { return {}; }).then(function (data) {
                        return { ok: r.ok, status: r.status, data: data || {} };
                    });
                });
            }
        };
    }

    function node(tag, className, text) {
        var element = document.createElement(tag);
        if (className) element.className = className;
        if (text != null) element.textContent = String(text);
        return element;
    }

    function surface(style) {
        style.background = "var(--id-surface-solid, var(--id-paper))";
        style.color = "var(--id-ink)";
        style.border = "1px solid var(--id-line)";
        style.borderRadius = "var(--id-radius-control)";
        style.fontFamily = "var(--id-font-sans)";
    }

    function section(title) {
        var wrap = node("section");
        wrap.style.marginTop = "16px";
        var heading = node("h3", null, title);
        heading.style.fontSize = "var(--id-text-sm, 13px)";
        heading.style.margin = "0 0 8px";
        wrap.appendChild(heading);
        return wrap;
    }

    function renderSessions(body, terminals, saved) {
        if (!terminals.length && !saved.length) return;
        var wrap = section(t("terminal-history-saved-sessions", "Saved sessions"));
        var list = node("ul");
        list.style.cssText = "list-style:none;margin:0;padding:0;display:grid;gap:6px;";
        terminals.forEach(function (item) {
            var row = node("li");
            row.textContent = (item.container || t("terminal-vm-label", "VM:")) + " · " +
                (item.id || "") + (item.running ? " · " + t("terminal-history-live", "active") : " · " +
                t("terminal-state-disconnected", "Disconnected"));
            list.appendChild(row);
        });
        saved.forEach(function (item) {
            var row = node("li");
            row.textContent = (item.session_id || t("terminal-history-session-column", "Session")) +
                " · " + String(item.commands || 0) + " · " +
                (item.last_command || "") + " · " + (item.last_activity || "");
            list.appendChild(row);
        });
        wrap.appendChild(list);
        body.appendChild(wrap);
    }

    function renderEntries(body, entries) {
        var wrap = section(t("terminal-history-commands", "Command audit"));
        var table = node("table");
        table.style.cssText = "width:100%;border-collapse:collapse;font-size:var(--id-text-xs, 12px);";
        var head = node("thead");
        var headRow = node("tr");
        [
            t("terminal-history-when-column", "When"),
            t("terminal-history-command-column", "Command"),
            t("terminal-history-decision-column", "Decision"),
            t("terminal-history-exit-column", "Exit")
        ].forEach(function (label) {
            var th = node("th", null, label);
            th.style.cssText = "text-align:left;padding:6px;color:var(--id-muted);";
            headRow.appendChild(th);
        });
        head.appendChild(headRow);
        table.appendChild(head);
        var tbody = node("tbody");
        var output = node("pre");
        output.style.cssText = "display:none;white-space:pre-wrap;word-break:break-word;background:var(--id-paper);padding:10px;border-radius:var(--id-radius-sm);margin-top:8px;";
        entries.forEach(function (entry) {
            var row = node("tr");
            row.style.cursor = "pointer";
            row.style.borderTop = "1px solid var(--id-line)";
            [
                entry.created_at || "",
                entry.command || "",
                entry.decision || "",
                entry.exit_code == null ? "—" : String(entry.exit_code)
            ].forEach(function (value, index) {
                var cell = node(index === 1 ? "code" : "td", null, value);
                cell.style.cssText = "padding:6px;vertical-align:top;";
                if (index === 1) {
                    var td = node("td");
                    td.style.cssText = "padding:6px;vertical-align:top;";
                    td.appendChild(cell);
                    row.appendChild(td);
                } else {
                    row.appendChild(cell);
                }
            });
            row.addEventListener("click", function () {
                output.style.display = "block";
                output.textContent = t("terminal-history-loading", "Loading history…") || "";
                auth().getJson("/api/terminal/audit/" + encodeURIComponent(entry.id || "")).then(function (result) {
                    if (!result.ok || !result.data) {
                        output.textContent = t("terminal-history-read-failed", "Could not load the command details.");
                        return;
                    }
                    var data = result.data;
                    output.textContent = [data.command || entry.command || "", data.output_excerpt || ""].join("\n\n");
                }).catch(function () {
                    output.textContent = t("terminal-history-read-failed", "Could not load the command details.");
                });
            });
            tbody.appendChild(row);
        });
        table.appendChild(tbody);
        wrap.appendChild(table);
        wrap.appendChild(output);
        body.appendChild(wrap);
    }

    function loadInto(body) {
        body.textContent = t("terminal-history-loading", "Loading history…");
        var client = auth();
        Promise.all([
            client.getJson("/api/terminal/list").catch(function () { return { ok: false, data: {} }; }),
            client.getJson("/api/terminal/audit?limit=50").catch(function () { return { ok: false, data: {} }; })
        ]).then(function (results) {
            var list = results[0];
            var audit = results[1];
            body.textContent = "";
            if (!list.ok && !audit.ok) {
                body.appendChild(node("p", null, t("terminal-history-unavailable", "Terminal history is temporarily unavailable.")));
                return;
            }
            var listData = list.data || {};
            var terminals = Array.isArray(listData.terminals) ? listData.terminals : [];
            var saved = Array.isArray(listData.saved_sessions) ? listData.saved_sessions : [];
            var entries = audit.ok && Array.isArray(audit.data && audit.data.entries) ? audit.data.entries : [];
            if (!terminals.length && !saved.length && !entries.length) {
                body.appendChild(node("p", null, t("terminal-history-empty", "No saved sessions or command audit entries yet.")));
                return;
            }
            renderSessions(body, terminals, saved);
            renderEntries(body, entries);
        }).catch(function () {
            body.textContent = t("terminal-history-unavailable", "Terminal history is temporarily unavailable.");
        });
    }

    function open(button) {
        var existing = document.getElementById("gb-terminal-history");
        if (existing) { existing.remove(); return; }
        var overlay = node("div");
        overlay.id = "gb-terminal-history";
        overlay.style.cssText = "position:fixed;inset:0;background:color-mix(in srgb, var(--id-paper) 80%, transparent);z-index:var(--z-system);display:flex;align-items:center;justify-content:center;";
        var panel = node("div");
        surface(panel.style);
        panel.style.cssText += "width:90%;max-width:760px;max-height:80vh;overflow:auto;padding:20px;font-size:var(--id-text-sm, 13px);";
        var header = node("div");
        header.style.cssText = "display:flex;justify-content:space-between;align-items:center;gap:8px;margin-bottom:10px;";
        header.appendChild(node("strong", null, t("terminal-history-title", "Sessions and command audit")));
        var controls = node("div");
        controls.style.display = "flex";
        controls.style.gap = "8px";
        var refresh = node("button", null, t("terminal-history-retry", "Refresh"));
        refresh.type = "button";
        var close = node("button", null, t("terminal-history-close", "Close"));
        close.type = "button";
        controls.appendChild(refresh);
        controls.appendChild(close);
        header.appendChild(controls);
        panel.appendChild(header);
        var body = node("div");
        panel.appendChild(body);
        overlay.appendChild(panel);
        overlay.addEventListener("click", function (event) {
            if (event.target === overlay) overlay.remove();
        });
        close.addEventListener("click", function () { overlay.remove(); });
        var reload = function () { loadInto(body); };
        refresh.addEventListener("click", reload);
        document.body.appendChild(overlay);
        if (button) button.setAttribute("aria-expanded", "true");
        reload();
    }

    window.GBTerminalHistory = { open: open, reload: loadInto };
})(window);
