"use strict";
(function (window, document) {
    if (window.GBEditorShared) return;
    var edits = window.GBEditorSharedMerge;
    var POLL_MS = 2200;
    var EDIT_MS = 450;

    function t(key, fallback) { return window.gbT ? window.gbT(key, fallback) : fallback; }

    function element(tag, parent, className) {
        var el = document.createElement(tag);
        if (className) el.className = className;
        parent.appendChild(el);
        return el;
    }

    function text(node, value) {
        if (node.textContent !== value) node.textContent = value;
    }

    function button(parent, action) {
        var el = element("button", parent, "btn btn-small");
        el.type = "button";
        el.addEventListener("click", action);
        return el;
    }

    function Session(editor, buffer) {
        this.editor = editor;
        this.buffer = buffer;
        this.mode = "idle";
        this.last = buffer.value;
        this.undo = [];
        this.redo = [];
        this.participants = [];
        this.canWrite = false;
        this.ack = 0;
        this.build();
        this.render();
    }

    Session.prototype.build = function () {
        var self = this;
        var box = document.createElement("section");
        box.className = "editor-shared";
        this.buffer.pane.classList.add("editor-shared-pane");
        this.buffer.pane.prepend(box);
        this.box = box;
        var tools = element("div", box, "editor-shared-tools");
        this.toggle = button(tools, function () { if (self.engaged()) self.leave(); else self.join(); });
        this.undoButton = button(tools, function () { self.history(false); });
        this.redoButton = button(tools, function () { self.history(true); });
        this.undoButton.setAttribute("aria-keyshortcuts", "Control+Z Meta+Z");
        this.redoButton.setAttribute("aria-keyshortcuts", "Control+Shift+Z Meta+Shift+Z Control+Y");
        this.status = element("span", tools, "editor-shared-status");
        this.status.setAttribute("role", "status");
        this.status.setAttribute("aria-live", "polite");
        this.pendingLabel = element("span", tools, "editor-shared-status");
        this.pendingLabel.setAttribute("role", "status");
        this.pendingLabel.setAttribute("aria-live", "polite");
        this.people = element("details", box, "editor-shared-people");
        this.peopleLabel = element("summary", this.people);
        this.peopleList = element("ul", this.people);
        this.review = element("section", box, "editor-shared-review");
        this.revisionTitle = element("h4", this.review);
        this.remoteText = element("pre", this.review);
        this.remoteText.tabIndex = 0;
        this.remoteText.setAttribute("role", "region");
        var actions = element("div", this.review, "editor-shared-tools");
        this.takeRemote = button(actions, function () { self.resolve(true); });
        this.publishLocal = button(actions, function () { self.resolve(false); });

        var area = this.buffer.textarea;
        area.addEventListener("input", function () { self.input(); });
        area.addEventListener("compositionstart", function () { self.composing = true; });
        area.addEventListener("compositionend", function () { self.composing = false; self.input(); });
        area.addEventListener("keydown", function (event) {
            if (!self.engaged() || self.composing || event.altKey || (!event.ctrlKey && !event.metaKey)) return;
            var key = event.key.toLowerCase();
            if (key !== "z" && key !== "y") return;
            event.preventDefault();
            self.history(key === "y" || event.shiftKey);
        });
        area.addEventListener("beforeinput", function (event) {
            if (!self.engaged() || (event.inputType !== "historyUndo" && event.inputType !== "historyRedo")) return;
            event.preventDefault();
            self.history(event.inputType === "historyRedo");
        });
    };

    Session.prototype.engaged = function () { return this.mode !== "idle"; };

    Session.prototype.render = function () {
        var engaged = this.engaged();
        var editable = this.mode === "shared" && this.canWrite;
        this.box.dataset.active = String(engaged);
        this.toggle.disabled = this.sending;
        this.undoButton.hidden = this.redoButton.hidden = !engaged;
        this.undoButton.disabled = !editable || !this.undo.length;
        this.redoButton.disabled = !editable || !this.redo.length;
        this.buffer.textarea.readOnly = engaged && !editable;
        text(this.toggle, engaged ? t("editor-shared-leave", "Leave shared editing") : t("editor-shared-start", "Edit together"));
        text(this.undoButton, t("editor-undo", "Undo"));
        text(this.redoButton, t("editor-redo", "Redo"));
        var state = this.notice || "";
        if (!state && this.mode === "joining") state = t("editor-shared-connecting", "Connecting to shared editing…");
        if (!state && this.conflict) state = t("editor-shared-review", "Review your edit alongside the shared version.");
        if (!state && this.offline) state = t("editor-shared-offline", "Offline. Reconnecting…");
        if (!state && this.mode === "shared") state = this.canWrite
            ? t("editor-shared-synced", "Connected") : t("editor-shared-read-only", "Shared editing is read-only.");
        text(this.status, state);
        var pending = engaged && this.buffer.value !== this.buffer.saved;
        var pendingText = t("editor-shared-pending", "Local edits awaiting sync");
        if (this.recoveryUnavailable) pendingText += " · " + t("editor-shared-recovery-unavailable", "Local recovery is unavailable. Keep this tab open.");
        text(this.pendingLabel, pending ? pendingText : "");
        this.people.hidden = !engaged || !this.participants.length;
        text(this.peopleLabel, t("editor-shared-people", "Participants"));
        var names = JSON.stringify(this.participants);
        if (this.peopleList.dataset.names !== names) {
            this.peopleList.dataset.names = names;
            this.peopleList.replaceChildren();
            this.participants.forEach(function (name) {
                text(element("li", this.peopleList), name);
            }, this);
        }
        this.review.hidden = !engaged || !this.conflict;
        if (!this.review.hidden) {
            var sharedTitle = t("editor-shared-remote", "Shared version");
            text(this.revisionTitle, sharedTitle);
            this.remoteText.setAttribute("aria-label", sharedTitle);
            text(this.remoteText, this.base);
            text(this.takeRemote, t("editor-shared-use-remote", "Use the shared version"));
            text(this.publishLocal, t("editor-shared-apply", "Sync my reviewed version"));
            this.publishLocal.disabled = !editable;
        }
    };

    Session.prototype.join = function () {
        if (this.engaged()) return;
        if (this.buffer.value !== this.buffer.saved || this.buffer.savePromise) {
            this.notice = t("editor-shared-save-first", "Save or set aside your draft before joining.");
            this.render();
            return;
        }
        if (!window.crypto || typeof window.crypto.randomUUID !== "function") {
            this.notice = t("editor-shared-unsupported", "This file does not support shared editing.");
            this.render();
            return;
        }
        this.clientId = window.crypto.randomUUID();
        this.buffer.project = this.buffer.project || this.editor.projectId();
        this.url = "/api/vibe/projects/" + encodeURIComponent(this.buffer.project) + "/files/shared";
        this.mode = "joining";
        this.notice = "";
        this.base = this.buffer.saved;
        this.editor.hideConflict(this.buffer);
        this.render();
        this.schedule(0);
    };

    Session.prototype.leave = function () {
        var fileId = this.fileId;
        var body = JSON.stringify({ path: this.buffer.path, client_id: this.clientId, file_id: fileId, leave: true });
        this.editor.persistDraft(this.buffer, true);
        window.clearTimeout(this.timer);
        if (this.controller) this.controller.abort();
        this.clientId = null;
        this.fileId = null;
        this.revision = null;
        this.inFlight = null;
        this.sending = false;
        this.pending = null;
        this.ack = 0;
        this.mode = "idle";
        this.notice = "";
        this.participants = [];
        this.undo = [];
        this.redo = [];
        this.blockedValue = null;
        this.recoveryUnavailable = false;
        this.canWrite = this.conflict = this.offline = false;
        this.render();
        if (fileId) this.editor.api(this.url, { method: "POST", body: body, keepalive: true }).catch(function () {});
    };

    Session.prototype.input = function () {
        if (this.mode !== "shared" || !this.canWrite || this.composing || this.last === this.buffer.value) return;
        this.undo.push({ before: this.last, after: this.buffer.value });
        if (this.undo.length > 30) this.undo.shift();
        this.redo = [];
        this.last = this.buffer.value;
        this.notice = "";
        this.render();
        this.schedule(EDIT_MS);
    };

    Session.prototype.replace = function (value) {
        var area = this.buffer.textarea;
        var before = this.buffer.value;
        if (value === before) return;
        var start = edits.mapOffset(before, value, area.selectionStart);
        var end = edits.mapOffset(before, value, area.selectionEnd);
        var direction = area.selectionDirection;
        var scrollTop = area.scrollTop;
        var scrollLeft = area.scrollLeft;
        this.last = this.buffer.value = area.value = value;
        this.buffer.editRevision += 1;
        area.setSelectionRange(start, end, direction);
        area.scrollTop = scrollTop;
        area.scrollLeft = scrollLeft;
    };

    Session.prototype.history = function (redo) {
        if (!this.canWrite || this.mode !== "shared") return;
        var from = redo ? this.redo : this.undo;
        var into = redo ? this.undo : this.redo;
        var current = from[from.length - 1];
        if (!current) return;
        var base = redo ? current.before : current.after;
        var target = redo ? current.after : current.before;
        var value = edits.merge(base, target, this.buffer.value);
        if (value === null) {
            this.notice = t("editor-shared-undo-conflict", "This edit overlaps newer work. Review the text before changing it.");
            this.render();
            return;
        }
        from.pop();
        into.push(current);
        this.notice = "";
        var wasDirty = this.buffer.value !== this.buffer.saved;
        this.replace(value);
        this.refresh(wasDirty);
        this.schedule(0);
    };

    Session.prototype.resolve = function (remote) {
        if (!this.conflict || (!remote && !this.canWrite)) return;
        var wasDirty = this.buffer.value !== this.buffer.saved;
        if (remote) {
            this.replace(this.base);
            this.undo = [];
            this.redo = [];
        }
        this.notice = "";
        this.conflict = false;
        this.refresh(wasDirty);
        this.schedule(0);
    };

    Session.prototype.refresh = function (wasDirty) {
        this.recoveryUnavailable = false;
        if (this.buffer.value !== this.buffer.saved) this.keepDraft();
        else if (wasDirty) this.editor.clearDraft(this.buffer);
        this.editor.redraw(this.buffer);
        this.render();
    };

    Session.prototype.stop = function (message) {
        this.mode = this.fileId ? "stopped" : "idle";
        this.notice = message;
        this.participants = [];
        this.canWrite = false;
        this.keepDraft();
        this.render();
    };

    Session.prototype.keepDraft = function () {
        this.recoveryUnavailable = this.buffer.value !== this.buffer.saved &&
            !this.editor.persistDraft(this.buffer, true);
    };

    Session.prototype.schedule = function (delay) {
        if (this.mode !== "joining" && this.mode !== "shared") return;
        window.clearTimeout(this.timer);
        var self = this;
        this.timer = window.setTimeout(function () { self.sync(); }, delay);
    };

    Session.prototype.nextEdit = function () {
        if (!this.canWrite || this.conflict || this.composing || this.buffer.value === this.blockedValue) return null;
        if (this.pending) return this.pending;
        if (this.buffer.value === this.base) return null;
        var operation = edits.splice(this.base, this.buffer.value);
        operation.sequence = this.ack + 1;
        this.pending = { operation: operation, revision: this.revision, base: this.base, submitted: this.buffer.value };
        return this.pending;
    };

    Session.prototype.sync = async function () {
        if (!this.buffer.pane.isConnected || this.buffer.project !== this.editor.projectId()) { this.leave(); return; }
        if (this.inFlight || !this.engaged() || this.mode === "stopped") return;
        if (this.composing) { this.schedule(EDIT_MS); return; }
        var clientId = this.clientId;
        var sent = this.nextEdit();
        var controller = new AbortController();
        this.controller = this.inFlight = controller;
        this.sending = !!sent;
        var timeout = window.setTimeout(function () { controller.abort(); }, 8000);
        this.render();
        try {
            var response = await this.editor.api(this.url, {
                method: "POST",
                signal: controller.signal,
                body: JSON.stringify({
                    path: this.buffer.path, client_id: clientId, file_id: this.fileId,
                    revision: sent ? sent.revision : this.revision, edit: sent && sent.operation
                })
            });
            if (this.clientId !== clientId) return;
            if (!response.ok) {
                this.rejected(response.status, sent);
                return;
            }
            var data = await response.json();
            if (this.clientId !== clientId || this.composing) return;
            this.receive(data, sent);
        } catch (_) {
            if (this.clientId === clientId) {
                this.offline = true;
                this.keepDraft();
            }
        } finally {
            window.clearTimeout(timeout);
            if (this.inFlight === controller) {
                this.controller = this.inFlight = null;
                this.sending = false;
                this.render();
                var changed = this.canWrite && !this.conflict && !this.offline &&
                    this.buffer.value !== this.base && this.buffer.value !== this.blockedValue;
                this.schedule(changed ? EDIT_MS : POLL_MS);
            }
        }
    };

    Session.prototype.rejected = function (status, sent) {
        if (status === 401 || status === 403) {
            this.stop(t("editor-shared-access-lost", "Shared editing access ended."));
        } else if (status === 404 || status === 410) {
            this.stop(t("editor-shared-file-moved", "The file moved, was replaced, or the session expired. Review your local edits before reopening it."));
        } else if (status === 400 || status === 415) {
            this.stop(t("editor-shared-unsupported", "This file does not support shared editing."));
        } else if (status === 422 && sent) {
            this.blockedValue = sent.submitted;
            this.pending = null;
            this.notice = t("editor-shared-invalid", "This edit is too large or contains unsupported characters.");
            this.keepDraft();
        } else if (status === 409) {
            this.pending = null;
        } else {
            this.offline = true;
        }
    };

    Session.prototype.receive = function (data, sent) {
        if (!data || typeof data.file_id !== "string" || typeof data.revision !== "string" ||
            typeof data.acknowledged !== "number" || !Array.isArray(data.participants)) throw new Error("invalid shared snapshot");
        var remote = data.content === null ? (sent ? sent.base : this.base) : data.content;
        if (typeof remote !== "string") throw new Error("missing shared content");
        var acknowledged = this.pending && data.acknowledged === this.pending.operation.sequence;
        if (data.acknowledged !== this.ack && !acknowledged) {
            this.stop(t("editor-shared-file-moved", "The file moved, was replaced, or the session expired. Review your local edits before reopening it."));
            return;
        }
        var previousBase = this.base;
        var wasWritable = this.canWrite;
        var mergeBase = acknowledged ? this.pending.submitted : previousBase;
        this.ack = data.acknowledged;
        this.pending = null;
        this.fileId = data.file_id;
        this.base = remote;
        this.revision = data.revision;
        this.canWrite = data.can_write === true;
        this.mode = "shared";
        this.participants = data.participants;
        this.offline = false;
        var wasDirty = this.buffer.value !== this.buffer.saved;
        var local = this.buffer.value;
        var merged = this.conflict && local !== remote ? null : edits.merge(mergeBase, local, remote);
        this.conflict = merged === null;
        this.buffer.saved = this.buffer.server = remote;
        this.buffer.serverRevision = data.revision;
        if (merged !== null) this.replace(merged);
        if (previousBase !== remote || local !== this.buffer.value || acknowledged || wasWritable !== this.canWrite) this.refresh(wasDirty);
        else this.render();
    };

    window.GBEditorShared = {
        attach: function (editor, buffer) { return new Session(editor, buffer); }
    };
})(window, document);
