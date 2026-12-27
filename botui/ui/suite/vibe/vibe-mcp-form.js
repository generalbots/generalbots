"use strict";

/*
 * Vibe MCP server editor form and request shape (#4338). Kept separate from
 * the mutation lifecycle so each module stays focused and reviewable.
 */
(function (window) {
    if (!window || window.vibeMcpForm) return;

    function option(editor, value, label, selected) {
        return '<option value="' + editor._esc(value) + '"' + (selected ? " selected" : "") + ">" +
            editor._esc(label) + "</option>";
    }

    function inputStyle() {
        return "width:100%;box-sizing:border-box;padding:6px 8px;border:1px solid var(--border);" +
            "border-radius:var(--id-radius-sm);background:var(--surface);color:var(--text);font:inherit";
    }

    function labelStyle() {
        return "display:flex;flex-direction:column;gap:4px;font-size:var(--text-2xs);color:var(--text-muted)";
    }

    function readValue(editor, id) {
        var node = editor._el(id);
        if (!node) return "";
        return node.value == null ? "" : String(node.value);
    }

    function readChecked(editor, id) {
        var node = editor._el(id);
        return !!(node && node.checked);
    }

    function parseArgs(editor, text) {
        var raw = String(text || "");
        var result = [];
        var current = "";
        var quote = "";
        for (var i = 0; i < raw.length; i += 1) {
            var ch = raw.charAt(i);
            if (quote) {
                if (ch === quote) quote = "";
                else if (ch === "\\" && quote === '"' && i + 1 < raw.length) {
                    i += 1;
                    current += raw.charAt(i);
                } else current += ch;
            } else if (ch === '"' || ch === "'") quote = ch;
            else if (/\s/.test(ch)) {
                if (current) {
                    result.push(current);
                    current = "";
                }
            } else current += ch;
        }
        if (quote) throw new Error(editor._t("vibe-mcp-args-invalid", "Arguments contain an unclosed quote."));
        if (current) result.push(current);
        return result;
    }

    var form = {
        render: function (editor, data, missingConnection) {
            var host = editor._host();
            if (!host) return;
            var title = editor._mode === "edit"
                ? editor._t("vibe-mcp-edit-title", "Edit MCP server")
                : editor._t("vibe-mcp-add-title", "Add MCP server");
            var style = inputStyle();
            var label = labelStyle();
            var warning = missingConnection
                ? '<div class="mcp-no-tools" style="color:var(--id-warn-text)">' +
                    editor._esc(editor._t("vibe-mcp-connection-required",
                        "Connection details are not exposed by the list; re-enter them to save.")) + "</div>"
                : "";
            var html = '<form id="vibeMcpEditorForm" onsubmit="vibeMcpEditor.submit(event)" ' +
                'style="display:flex;flex-direction:column;gap:8px;border:1px solid var(--border);' +
                'border-radius:var(--id-radius-sm);padding:12px;background:var(--surface);color:var(--text)">' +
                '<h4 style="margin:0;font-size:var(--text-sm)">' + editor._esc(title) + "</h4>" + warning +
                '<label style="' + label + '">' + editor._esc(editor._t("vibe-mcp-name", "Name")) +
                    '<input id="vibeMcpServerName" value="' + editor._esc(data.name) + '" style="' + style + '"></label>' +
                '<label style="' + label + '">' + editor._esc(editor._t("vibe-mcp-description", "Description")) +
                    '<input id="vibeMcpServerDescription" value="' + editor._esc(data.description) + '" style="' + style + '"></label>' +
                '<label style="' + label + '">' + editor._esc(editor._t("vibe-mcp-connection", "Connection")) +
                    '<select id="vibeMcpServerType" style="' + style + '">' +
                        option(editor, "stdio", editor._t("vibe-mcp-type-stdio", "Stdio (local command)"), data.connection_type === "stdio") +
                        option(editor, "http", editor._t("vibe-mcp-type-http", "HTTP"), data.connection_type === "http") +
                        option(editor, "websocket", editor._t("vibe-mcp-type-websocket", "WebSocket"), data.connection_type === "websocket") +
                    "</select></label>" +
                '<label style="' + label + '">' + editor._esc(editor._t("vibe-mcp-command", "Command or URL")) +
                    '<input id="vibeMcpServerCommand" value="' + editor._esc(data.command) + '" style="' + style + '"></label>' +
                '<label style="' + label + '">' + editor._esc(editor._t("vibe-mcp-args", "Arguments")) +
                    '<input id="vibeMcpServerArgs" value="' + editor._esc(data.args) + '" placeholder="' +
                    editor._esc(editor._t("vibe-mcp-args-placeholder", "Space-separated; quote values with spaces")) +
                    '" style="' + style + '"></label>' +
                '<label style="' + label + '">' + editor._esc(editor._t("vibe-mcp-auth", "Authentication")) +
                    '<select id="vibeMcpServerAuthType" style="' + style + '">' +
                        option(editor, "none", editor._t("vibe-mcp-auth-none", "None"), data.auth_type === "none") +
                        option(editor, "api_key", editor._t("vibe-mcp-auth-api-key", "API key"), data.auth_type === "api_key") +
                        option(editor, "bearer", editor._t("vibe-mcp-auth-bearer", "Bearer token"), data.auth_type === "bearer") +
                    "</select></label>" +
                '<label style="' + label + '">' + editor._esc(editor._t("vibe-mcp-auth-header", "Header name")) +
                    '<input id="vibeMcpServerAuthHeader" value="' + editor._esc(data.auth_header) + '" style="' + style + '"></label>' +
                '<label style="' + label + '">' + editor._esc(editor._t("vibe-mcp-auth-env", "Environment variable name")) +
                    '<input id="vibeMcpServerAuthEnv" value="' + editor._esc(data.auth_env) + '" style="' + style + '"></label>' +
                '<label style="display:flex;align-items:center;gap:6px;font-size:var(--text-2xs)">' +
                    '<input id="vibeMcpServerEnabled" type="checkbox"' + (data.enabled ? " checked" : "") + "> " +
                    editor._esc(editor._t("vibe-mcp-enabled", "Enabled")) + "</label>" +
                '<label style="display:flex;align-items:center;gap:6px;font-size:var(--text-2xs)">' +
                    '<input id="vibeMcpServerApproval" type="checkbox"' + (data.requires_approval ? " checked" : "") + "> " +
                    editor._esc(editor._t("vibe-mcp-requires-approval", "Requires approval")) + "</label>" +
                '<div id="vibeMcpEditorStatus" class="mcp-panel-status" role="status" aria-live="polite"></div>' +
                '<div style="display:flex;justify-content:flex-end;gap:8px">' +
                    '<button type="button" id="vibeMcpEditorCancel" class="mcp-btn" onclick="vibeMcpEditor.close()">' +
                        editor._esc(editor._t("vibe-mcp-cancel", "Cancel")) + "</button>" +
                    '<button type="submit" id="vibeMcpEditorSave" class="mcp-btn">' +
                        editor._esc(editor._t("vibe-mcp-save", "Save")) + "</button>" +
                "</div></form>";
            host.innerHTML = html;
            host.hidden = false;
        },

        collect: function (editor) {
            return {
                name: readValue(editor, "vibeMcpServerName").trim(),
                description: readValue(editor, "vibeMcpServerDescription").trim(),
                connection_type: (readValue(editor, "vibeMcpServerType") || "stdio").trim().toLowerCase(),
                command: readValue(editor, "vibeMcpServerCommand").trim(),
                args: readValue(editor, "vibeMcpServerArgs").trim(),
                auth_type: (readValue(editor, "vibeMcpServerAuthType") || "none").trim().toLowerCase(),
                auth_header: readValue(editor, "vibeMcpServerAuthHeader").trim(),
                auth_env: readValue(editor, "vibeMcpServerAuthEnv").trim(),
                enabled: readChecked(editor, "vibeMcpServerEnabled"),
                requires_approval: readChecked(editor, "vibeMcpServerApproval")
            };
        },

        parseArgs: parseArgs,

        validate: function (editor, data) {
            if (!data.name) throw new Error(editor._t("vibe-mcp-name-required", "Server name is required."));
            if (data.name.length > 128 || /[\/\\\r\n\0]/.test(data.name)) {
                throw new Error(editor._t("vibe-mcp-name-invalid", "Server name contains an unsupported character."));
            }
            if (!data.command || /[\r\n\0]/.test(data.command)) {
                throw new Error(editor._t("vibe-mcp-command-required", "Command or URL is required."));
            }
            if (data.connection_type !== "stdio" && data.connection_type !== "http" &&
                data.connection_type !== "websocket") {
                throw new Error(editor._t("vibe-mcp-command-required", "Command or URL is required."));
            }
            if ((data.auth_type === "api_key" || data.auth_type === "bearer") && !data.auth_env) {
                throw new Error(editor._t("vibe-mcp-auth-env-required",
                    "Environment variable name is required for this authentication."));
            }
            parseArgs(editor, data.connection_type === "stdio" ? data.args : "");
            var mcp = editor._mcp();
            var servers = (mcp && mcp._state && Array.isArray(mcp._state.servers)) ? mcp._state.servers : [];
            var duplicate = servers.some(function (server) {
                if (!server || server.name !== data.name) return false;
                return editor._mode !== "edit" || data.name !== editor._originalName;
            }, this);
            if (duplicate) {
                throw new Error(editor._t("vibe-mcp-duplicate-name",
                    'An MCP server named "{name}" already exists for the selected bot.')
                    .replace(/\{\s*name\s*\}/g, data.name));
            }
        },

        buildPayload: function (editor, data) {
            var connection;
            if (data.connection_type === "http") {
                connection = { type: "http", url: data.command, timeout: 30 };
            } else if (data.connection_type === "websocket") {
                connection = { type: "websocket", url: data.command };
            } else {
                connection = { type: "stdio", command: data.command, args: parseArgs(editor, data.args) };
            }
            var auth = { type: "none" };
            if (data.auth_type === "api_key") {
                auth = { type: "api_key", header: data.auth_header || "X-API-Key", key_env: data.auth_env };
            } else if (data.auth_type === "bearer") {
                auth = { type: "bearer", token_env: data.auth_env };
            }
            return {
                name: data.name,
                description: data.description,
                server_type: data.connection_type,
                connection: connection,
                auth: auth,
                enabled: data.enabled,
                tags: [],
                requires_approval: data.requires_approval
            };
        }
    };

    window.vibeMcpForm = form;
})(window);
