"use strict";

/*
 * Vibe MCP server editor (#4338).
 *
 * Adds/edits/removes MCP servers on the selected project's resolved bot only.
 * Every mutation carries the explicit bot_id already shown in the panel, never
 * a default or project slug, and verifies the persisted list after success.
 */
(function (window) {
    if (!window || (window.vibeMcpEditor && typeof window.vibeMcpEditor.openAdd === "function")) return;

    var editor = {
        _mode: "",
        _originalName: "",
        _projectId: "",
        _expectedBotId: "",
        _busy: false,

        _mcp: function () {
            return window.vibeMcp || null;
        },

        _form: function () {
            return window.vibeMcpForm || null;
        },

        _t: function (key, fallback) {
            var mcp = this._mcp();
            if (mcp && typeof mcp.t === "function") return mcp.t(key, fallback);
            return typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
        },

        _esc: function (value) {
            var mcp = this._mcp();
            if (mcp && typeof mcp._esc === "function") return mcp._esc(value);
            return String(value == null ? "" : value)
                .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
                .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
        },

        _el: function (id) {
            return window.document && typeof window.document.getElementById === "function"
                ? window.document.getElementById(id)
                : null;
        },

        _host: function () {
            var host = this._el("vibeMcpEditor");
            if (host) return host;
            if (!window.document || typeof window.document.createElement !== "function") return null;
            host = window.document.createElement("div");
            host.id = "vibeMcpEditor";
            var panel = this._el("vibeMcpPanel");
            if (panel && typeof panel.appendChild === "function") panel.appendChild(host);
            else if (window.document.body && typeof window.document.body.appendChild === "function") {
                window.document.body.appendChild(host);
            }
            return host;
        },

        _contextError: function () {
            var mcp = this._mcp();
            if (!mcp) return this._t("vibe-mcp-load-failed", "MCP servers unavailable");
            var projectId = mcp._projectId();
            if (!projectId) return this._t("vibe-mcp-select-project", "Select a project to manage MCP servers.");
            if (String(mcp._state.projectId || "") !== String(projectId) ||
                !mcp._isUsableBotId(mcp._state.botId)) {
                return this._t("vibe-mcp-no-bot-mapping", "No bot is linked to this project.");
            }
            return "";
        },

        _setMessage: function (message, isError) {
            var safe = message || "";
            var node = this._el("vibeMcpEditorStatus");
            if (node) {
                node.textContent = safe;
                node.className = "mcp-panel-status" + (isError ? " is-error" : "");
                if (typeof node.setAttribute === "function") {
                    node.setAttribute("role", isError ? "alert" : "status");
                    node.setAttribute("aria-live", isError ? "assertive" : "polite");
                }
            }
            var mcp = this._mcp();
            if (mcp && typeof mcp._setStatus === "function" && safe) mcp._setStatus(safe, !!isError);
        },

        _showFormError: function (message) {
            this._setMessage(message, true);
        },

        _setBusy: function (busy) {
            this._busy = !!busy;
            var save = this._el("vibeMcpEditorSave");
            if (save) save.disabled = !!busy;
            var cancel = this._el("vibeMcpEditorCancel");
            if (cancel) cancel.disabled = !!busy;
        },

        _renderForm: function (data, missingConnection) {
            var form = this._form();
            if (form) form.render(this, data, missingConnection);
        },

        _collect: function () {
            var form = this._form();
            return form ? form.collect(this) : {};
        },

        _validate: function (data) {
            var form = this._form();
            if (form) form.validate(this, data);
        },

        _buildPayload: function (data) {
            var form = this._form();
            return form ? form.buildPayload(this, data) : {};
        },

        openAdd: function () {
            var mcp = this._mcp();
            if (!mcp || this._busy) return false;
            var error = this._contextError();
            if (error) {
                if (typeof mcp._notifyError === "function") mcp._notifyError(error);
                return false;
            }
            this._mode = "add";
            this._originalName = "";
            this._projectId = String(mcp._projectId() || "");
            this._expectedBotId = String(mcp._state.botId || "");
            this._setBusy(false);
            this._renderForm({
                name: "", description: "", connection_type: "stdio", command: "", args: "",
                auth_type: "none", auth_header: "", auth_env: "",
                enabled: true, requires_approval: false
            }, false);
            return true;
        },

        openEdit: function (name) {
            var mcp = this._mcp();
            if (!mcp || this._busy) return false;
            var error = this._contextError();
            if (error) {
                if (typeof mcp._notifyError === "function") mcp._notifyError(error);
                return false;
            }
            var server = (mcp._state.servers || []).find(function (item) { return item && item.name === name; });
            if (!server) return false;
            var raw = server._raw && typeof server._raw === "object" ? server._raw : {};
            var connection = String(raw.connection_type || (raw.connection && raw.connection.type) || "").toLowerCase();
            if (connection === "ws") connection = "websocket";
            if (connection !== "stdio" && connection !== "http" && connection !== "websocket") connection = "stdio";
            var command = "";
            var argsText = "";
            if (connection === "stdio") {
                command = raw.command || (raw.connection && raw.connection.command) || "";
                var rawArgs = raw.args != null ? raw.args : (raw.connection && raw.connection.args);
                if (Array.isArray(rawArgs)) argsText = rawArgs.join(" ");
                else if (typeof rawArgs === "string") argsText = rawArgs;
            } else {
                command = raw.url || raw.command ||
                    (raw.connection && (raw.connection.url || raw.connection.command)) || "";
            }
            var authType = String(raw.auth_type || (raw.auth && raw.auth.type) || "none").toLowerCase();
            if (authType !== "api_key" && authType !== "bearer") authType = "none";
            var authHeader = raw.auth_header || (raw.auth && raw.auth.header) || "";
            var authEnv = raw.auth_env || raw.auth_ref ||
                (raw.auth && (raw.auth.key_env || raw.auth.token_env)) || "";
            var missingConnection = !String(command || "").trim();
            this._mode = "edit";
            this._originalName = server.name;
            this._projectId = String(mcp._projectId() || "");
            this._expectedBotId = String(mcp._state.botId || "");
            this._setBusy(false);
            this._renderForm({
                name: server.name,
                description: raw.description != null ? String(raw.description) : String(server.description || ""),
                connection_type: connection,
                command: String(command || ""),
                args: String(argsText || ""),
                auth_type: authType,
                auth_header: authType === "api_key" ? String(authHeader || "X-API-Key") : String(authHeader || ""),
                auth_env: String(authEnv || ""),
                enabled: server.enabled !== false,
                requires_approval: raw.requires_approval === true
            }, missingConnection);
            return true;
        },

        close: function () {
            var host = this._el("vibeMcpEditor");
            if (host) {
                host.innerHTML = "";
                host.hidden = true;
            }
            this._mode = "";
            this._originalName = "";
            this._projectId = "";
            this._expectedBotId = "";
            this._busy = false;
        },

        _resolveTarget: function (wantedProjectId, expectedBotId) {
            var self = this;
            var mcp = this._mcp();
            if (!mcp) return Promise.reject(new Error(self._t("vibe-mcp-load-failed", "MCP servers unavailable")));
            var wanted = String(wantedProjectId != null ? wantedProjectId : (self._projectId || mcp._projectId()) || "");
            var currentProject = String(mcp._projectId() || "");
            if (!wanted || !currentProject) {
                return Promise.reject(new Error(self._t("vibe-mcp-select-project",
                    "Select a project to manage MCP servers.")));
            }
            if (wanted !== currentProject) {
                return Promise.reject(new Error(self._t("vibe-mcp-project-changed",
                    "The selected project changed; reload the MCP panel before making changes.")));
            }
            var expected = String(expectedBotId != null ? expectedBotId : (self._expectedBotId || ""));
            var stateProject = String(mcp._state.projectId || "");
            var stateBot = String(mcp._state.botId || "");
            if (stateProject !== currentProject || !mcp._isUsableBotId(stateBot)) {
                return Promise.reject(new Error(self._t("vibe-mcp-no-bot-mapping",
                    "No bot is linked to this project.")));
            }
            if (expected && expected !== stateBot) {
                return Promise.reject(new Error(self._t("vibe-mcp-bot-changed",
                    "The selected bot changed; reload the MCP panel before making changes.")));
            }
            return mcp._selectedBotId(currentProject).then(function (botId) {
                if (!mcp._stillOnProject(wanted)) {
                    throw new Error(self._t("vibe-mcp-project-changed",
                        "The selected project changed; reload the MCP panel before making changes."));
                }
                if (!mcp._isUsableBotId(botId)) {
                    throw new Error(self._t("vibe-mcp-no-bot-mapping",
                        "No bot is linked to this project."));
                }
                if (String(botId) !== stateBot) {
                    throw new Error(self._t("vibe-mcp-bot-changed",
                        "The selected bot changed; reload the MCP panel before making changes."));
                }
                return { projectId: wanted, botId: String(botId).trim() };
            });
        },

        _errorMessage: function (err, fallbackKey, fallback) {
            var mcp = this._mcp();
            var raw = (err && err.message) || this._t(fallbackKey, fallback);
            return mcp && typeof mcp._safeError === "function" ? mcp._safeError(raw) : String(raw);
        },

        _verifyPersisted: function (mcp, mode, originalName, data, target) {
            if (!mcp._stillOnProject(target.projectId)) return false;
            var servers = mcp._state.servers || [];
            var found = servers.find(function (item) { return item && item.name === data.name; });
            if (!found || found.enabled !== data.enabled) {
                throw new Error(this._t("vibe-mcp-readback-failed",
                    "The server accepted the change, but it was not found when reading back the selected bot's configuration."));
            }
            if (mode === "edit" && originalName && originalName !== data.name &&
                servers.some(function (item) { return item && item.name === originalName; })) {
                throw new Error(this._t("vibe-mcp-readback-failed",
                    "The server accepted the change, but it was not found when reading back the selected bot's configuration."));
            }
            return true;
        },

        save: function (formOverride) {
            var self = this;
            var mcp = this._mcp();
            if (!mcp || this._busy) return Promise.resolve(false);
            var data;
            try {
                data = formOverride && typeof formOverride === "object" ? formOverride : this._collect();
                this._validate(data);
            } catch (err) {
                this._showFormError(this._errorMessage(err, "vibe-mcp-save-failed", "Could not save MCP server"));
                return Promise.resolve(false);
            }
            var mode = this._mode === "edit" ? "edit" : "add";
            var originalName = this._originalName;
            var wantedProject = this._projectId || mcp._projectId();
            var expectedBot = this._expectedBotId ||
                (String(mcp._state.projectId || "") === String(mcp._projectId()) ? mcp._state.botId : "");
            return this._resolveTarget(wantedProject, expectedBot).then(function (target) {
                if (!mcp._stillOnProject(target.projectId)) return false;
                self._setBusy(true);
                self._setMessage(self._t("vibe-mcp-saving", "Saving MCP server…"), false);
                var path = mode === "edit"
                    ? "/api/sources/mcp/" + encodeURIComponent(originalName) + "?bot_id=" +
                        encodeURIComponent(target.botId)
                    : "/api/sources/mcp?bot_id=" + encodeURIComponent(target.botId);
                var options = {
                    method: mode === "edit" ? "PUT" : "POST",
                    headers: { "Content-Type": "application/json", "Accept": "application/json" },
                    body: JSON.stringify(self._buildPayload(data))
                };
                return mcp.request(path, options).then(function (response) {
                    return mcp._readJson(response, self._t("vibe-mcp-save-failed", "Could not save MCP server"));
                }).then(function (result) {
                    if (!mcp._stillOnProject(target.projectId)) {
                        self.close();
                        return false;
                    }
                    if (!result || result.success !== true) {
                        throw new Error((result && result.error) ||
                            self._t("vibe-mcp-save-failed", "Could not save MCP server"));
                    }
                    return Promise.resolve(mcp._asyncRefresh(target.projectId)).then(function () {
                        if (!mcp._stillOnProject(target.projectId)) {
                            self.close();
                            return false;
                        }
                        self._verifyPersisted(mcp, mode, originalName, data, target);
                        self.close();
                        mcp._setStatus(self._t("vibe-mcp-saved", "MCP server saved."), false);
                        return true;
                    });
                }).catch(function (err) {
                    if (!mcp._stillOnProject(target.projectId)) {
                        self.close();
                        return false;
                    }
                    var message = self._errorMessage(err, "vibe-mcp-save-failed", "Could not save MCP server");
                    self._showFormError(message);
                    if (typeof mcp._notifyError === "function") mcp._notifyError(message);
                    return Promise.resolve(mcp._asyncRefresh(target.projectId)).then(function () {
                        if (!mcp._stillOnProject(target.projectId)) return false;
                        self._showFormError(message);
                        return false;
                    });
                }).then(function (result) {
                    self._setBusy(false);
                    return result;
                }, function (err) {
                    self._setBusy(false);
                    throw err;
                });
            }, function (err) {
                if (!mcp._stillOnProject(wantedProject)) {
                    self.close();
                    return false;
                }
                var message = self._errorMessage(err, "vibe-mcp-save-failed", "Could not save MCP server");
                self._showFormError(message);
                return false;
            });
        },

        submit: function (event) {
            if (event && typeof event.preventDefault === "function") event.preventDefault();
            return this.save();
        },

        removeServer: function (name) {
            var self = this;
            var mcp = this._mcp();
            if (!mcp || this._busy || !name) return Promise.resolve(false);
            var projectId = mcp._projectId();
            var stateProject = String(mcp._state.projectId || "");
            var expectedBot = stateProject === String(projectId) && mcp._isUsableBotId(mcp._state.botId)
                ? String(mcp._state.botId) : "";
            return this._resolveTarget(projectId, expectedBot).then(function (target) {
                if (!mcp._stillOnProject(target.projectId)) return false;
                self._setBusy(true);
                self._setMessage(self._t("vibe-mcp-removing", "Removing MCP server…"), false);
                var path = "/api/sources/mcp/" + encodeURIComponent(name) + "?bot_id=" +
                    encodeURIComponent(target.botId);
                return mcp.request(path, {
                    method: "DELETE",
                    headers: { "Accept": "application/json" }
                }).then(function (response) {
                    return mcp._readJson(response, self._t("vibe-mcp-remove-failed", "Could not remove MCP server"));
                }).then(function (result) {
                    if (!mcp._stillOnProject(target.projectId)) return false;
                    if (!result || result.success !== true) {
                        throw new Error((result && result.error) ||
                            self._t("vibe-mcp-remove-failed", "Could not remove MCP server"));
                    }
                    return Promise.resolve(mcp._asyncRefresh(target.projectId)).then(function () {
                        if (!mcp._stillOnProject(target.projectId)) return false;
                        var stillThere = (mcp._state.servers || []).some(function (item) {
                            return item && item.name === name;
                        });
                        if (stillThere) {
                            throw new Error(self._t("vibe-mcp-readback-remove-failed",
                                "The server accepted the removal, but the MCP server is still present after reading back."));
                        }
                        if (self._mode === "edit" && self._originalName === name) self.close();
                        mcp._setStatus(self._t("vibe-mcp-removed", "MCP server removed."), false);
                        return true;
                    });
                }).catch(function (err) {
                    if (!mcp._stillOnProject(target.projectId)) return false;
                    var message = self._errorMessage(err, "vibe-mcp-remove-failed", "Could not remove MCP server");
                    self._showFormError(message);
                    if (typeof mcp._notifyError === "function") mcp._notifyError(message);
                    return Promise.resolve(mcp._asyncRefresh(target.projectId)).then(function () {
                        if (!mcp._stillOnProject(target.projectId)) return false;
                        self._showFormError(message);
                        if (typeof mcp._showErrorBanner === "function") mcp._showErrorBanner(message);
                        return false;
                    });
                }).then(function (result) {
                    self._setBusy(false);
                    return result;
                }, function (err) {
                    self._setBusy(false);
                    throw err;
                });
            }, function (err) {
                if (!mcp._stillOnProject(projectId)) return false;
                var message = self._errorMessage(err, "vibe-mcp-remove-failed", "Could not remove MCP server");
                if (typeof mcp._notifyError === "function") mcp._notifyError(message);
                return false;
            });
        }
    };

    window.vibeMcpEditor = editor;
})(window);
