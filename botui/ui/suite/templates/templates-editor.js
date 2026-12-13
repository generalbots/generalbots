"use strict";

/*
 * #3376 — editor half of the shared Message Templates module (create/edit,
 * preview, variables, duplicate, delete, import/export).
 */
(function (window) {
    if (window.GBTemplatesEditor) return;

    function create(deps) {
        var t = deps.t;
        var esc = deps.esc;
        var root = deps.root;
        var state = deps.state;
        var reload = deps.reload;
        var notify = deps.notify;
        var prefix = deps.prefix;
        var modal = null;
        var previewModal = null;
        var current = null;

        function el(tag, className, text) {
            var node = document.createElement(tag);
            if (className) node.className = className;
            if (text != null) node.textContent = text;
            return node;
        }

        function field(name) {
            return modal.querySelector("#" + prefix + "-" + name);
        }

        function channel() {
            var hidden = field("channel");
            return hidden ? hidden.value : "email";
        }

        function setChannel(value) {
            var hidden = field("channel");
            if (hidden) hidden.value = value;
            modal.querySelectorAll(".tpl-channel-tab").forEach(function (tab) {
                var on = tab.getAttribute("data-channel") === value;
                tab.classList.toggle("active", on);
                tab.setAttribute("aria-selected", on ? "true" : "false");
            });
            var subjectRow = modal.querySelector('[data-role="subject"]');
            if (subjectRow) subjectRow.hidden = value !== "email";
            renderLivePreview();
        }

        function buildModal() {
            modal = el("div", "xrm-modal tpl-editor-modal");
            modal.style.display = "none";
            modal.innerHTML =
                '<div class="xrm-modal-overlay"></div>' +
                '<div class="xrm-modal-content" style="max-width:820px">' +
                '<div class="xrm-modal-header">' +
                '<h2>' + esc(t("templates-create", "Create Template")) + "</h2>" +
                '<span class="tpl-revision" data-role="revision"></span>' +
                '<button type="button" class="xrm-modal-close" aria-label="' + esc(t("action-close", "Close")) + '">' +
                '<svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true">' +
                '<line x1="18" y1="6" x2="6" y2="18"/><line x1="6" y1="6" x2="18" y2="18"/></svg></button>' +
                "</div>" +
                '<form class="tpl-form" novalidate>' +
                '<div class="tpl-form-row">' +
                '<div class="xrm-form-group"><label for="' + prefix + '-name">' + esc(t("templates-name-label", "Template Name")) + "</label>" +
                '<input type="text" id="' + prefix + '-name" required placeholder="' + esc(t("templates-name-placeholder", "e.g., Welcome Email")) + '"></div>' +
                "</div>" +
                '<div class="tpl-channel-tabs" role="tablist" aria-label="' + esc(t("templates-channel-label", "Channel")) + '">' +
                deps.channels.map(function (name) {
                    return '<button type="button" role="tab" class="tpl-channel-tab" data-channel="' + esc(name) +
                        '" aria-selected="false">' + esc(t("templates-channel-" + name, name)) + "</button>";
                }).join("") + "</div>" +
                '<input type="hidden" id="' + prefix + '-channel" value="email">' +
                '<div class="xrm-form-group" data-role="subject"><label for="' + prefix + '-subject">' + esc(t("templates-subject-label", "Subject (for email)")) + "</label>" +
                '<input type="text" id="' + prefix + '-subject" placeholder="' + esc(t("templates-subject-placeholder", "e.g., Welcome to {{company}}!")) + '"></div>' +
                '<div class="tpl-split">' +
                '<div class="tpl-edit-col">' +
                '<div class="xrm-form-group"><label for="' + prefix + '-body">' + esc(t("templates-body-label", "Body")) +
                ' <span class="tpl-hint">' + esc(t("templates-variable-hint", "Use {{variable}} for personalization")) + "</span></label>" +
                '<textarea id="' + prefix + '-body" rows="8" placeholder="' + esc(t("templates-body-placeholder", "Write your message here. Use {{contact.name}}, {{company}}, etc.")) + '"></textarea></div>' +
                '<div class="xrm-form-group"><label for="' + prefix + '-ai">' + esc(t("templates-ai-prompt-label", "AI Prompt (optional)")) + "</label>" +
                '<textarea id="' + prefix + '-ai" rows="2" placeholder="' + esc(t("templates-ai-prompt-placeholder", "Describe how AI should generate content...")) + '"></textarea></div>' +
                "</div>" +
                '<aside class="tpl-preview-col" aria-live="polite">' +
                '<div class="tpl-preview-head"><strong>' + esc(t("templates-live-preview", "Live preview")) + "</strong>" +
                '<span class="tpl-preview-note">' + esc(t("templates-sample-values", "Synthetic values — nothing is sent")) + "</span></div>" +
                '<p class="tpl-preview-subject" data-role="preview-subject"></p>' +
                '<div class="tpl-preview-content" data-role="preview-body"></div>' +
                '<p class="tpl-unresolved" data-role="unresolved" role="status"></p>' +
                "</aside>" +
                "</div>" +
                '<div class="xrm-form-group"><label>' + esc(t("templates-available-variables", "Available Variables")) + "</label>" +
                '<div class="tpl-variables" role="group" aria-label="' + esc(t("templates-available-variables", "Available Variables")) + '">' +
                deps.variables.map(function (name) {
                    return '<button type="button" class="tpl-var-tag" draggable="true" data-var="' + esc(name) +
                        '" title="' + esc(t("templates-insert-at-caret", "Insert at the cursor")) + '">{{' + esc(name) + "}}</button>";
                }).join("") + "</div></div>" +
                '<div class="tpl-form-status" role="status" aria-live="polite" hidden></div>' +
                '<div class="xrm-form-actions">' +
                '<button type="button" class="btn-secondary" data-role="ask">' + esc(t("templates-ask", "Ask why")) + "</button>" +
                '<button type="button" class="btn-secondary" data-role="cancel">' + esc(t("action-cancel", "Cancel")) + "</button>" +
                '<button type="button" class="btn-secondary" data-role="preview">' + esc(t("sources-template-preview", "Preview")) + "</button>" +
                '<button type="submit" class="btn-primary" data-role="submit">' + esc(t("templates-create", "Create Template")) + "</button>" +
                "</div></form></div>";
            root.appendChild(modal);

            modal.querySelector(".xrm-modal-overlay").addEventListener("click", close);
            modal.querySelector(".xrm-modal-close").addEventListener("click", close);
            modal.querySelector('[data-role="cancel"]').addEventListener("click", close);
            modal.querySelector('[data-role="preview"]').addEventListener("click", function () {
                showInlinePreview(field("body"));
            });
            modal.querySelector('[data-role="ask"]').addEventListener("click", askAboutTemplate);
            modal.querySelectorAll(".tpl-channel-tab").forEach(function (tab) {
                tab.addEventListener("click", function () { setChannel(tab.getAttribute("data-channel")); });
            });
            var body = field("body");
            body.addEventListener("input", renderLivePreview);
            field("subject").addEventListener("input", renderLivePreview);
            body.addEventListener("dragover", function (event) {
                event.preventDefault();
                body.classList.add("is-drop-target");
            });
            body.addEventListener("dragleave", function () { body.classList.remove("is-drop-target"); });
            body.addEventListener("drop", function (event) {
                event.preventDefault();
                body.classList.remove("is-drop-target");
                var name = event.dataTransfer && event.dataTransfer.getData("text/plain");
                if (name) insertVariable(name.replace(/[{}]/g, "").trim());
            });
            modal.querySelector("form").addEventListener("submit", function (event) {
                event.preventDefault();
                save();
            });
            modal.querySelectorAll(".tpl-var-tag").forEach(function (tag) {
                tag.addEventListener("click", function () { insertVariable(tag.dataset.var); });
                tag.addEventListener("dragstart", function (event) {
                    if (event.dataTransfer) event.dataTransfer.setData("text/plain", "{{" + tag.dataset.var + "}}");
                });
            });
            modal.addEventListener("keydown", function (event) {
                if (event.key === "Escape") {
                    event.stopPropagation();
                    close();
                }
            });
        }

        function showStatus(text, isError) {
            var node = modal.querySelector(".tpl-form-status");
            node.hidden = !text;
            node.textContent = text || "";
            node.classList.toggle("is-error", !!isError);
        }

        function renderLivePreview() {
            var api = window.GBTemplatesPreview;
            if (!modal || !api) return;
            var bodyPreview = api.render(field("body").value, deps.variables);
            var subjectPreview = api.render(field("subject").value, deps.variables);
            var bodyNode = modal.querySelector('[data-role="preview-body"]');
            var subjectNode = modal.querySelector('[data-role="preview-subject"]');
            if (bodyNode) bodyNode.innerHTML = bodyPreview.html || esc(t("templates-preview-empty", "Nothing to preview yet."));
            if (subjectNode) subjectNode.innerHTML = subjectPreview.html;
            var missing = bodyPreview.missing.concat(subjectPreview.missing).filter(function (name, index, all) {
                return all.indexOf(name) === index;
            });
            var unresolved = modal.querySelector('[data-role="unresolved"]');
            if (unresolved) {
                unresolved.textContent = missing.length
                    ? t("templates-unresolved", "Unresolved fields: {fields}", { fields: missing.join(", ") })
                    : "";
                unresolved.classList.toggle("is-error", missing.length > 0);
            }
            updateRevision(missing);
        }

        function contentHash() {
            var text = [field("name").value, field("subject").value, field("body").value, field("ai").value]
                .join("\u0000");
            var hash = 5381;
            for (var i = 0; i < text.length; i++) hash = ((hash << 5) + hash + text.charCodeAt(i)) | 0;
            return (hash >>> 0).toString(16);
        }

        function updateRevision(missing) {
            var node = modal.querySelector('[data-role="revision"]');
            if (!node) return;
            var parts = [];
            if (current) {
                var stamp = current.updated_at || current.created_at || "";
                parts.push(t("templates-revision", "Revision {revision}", {
                    revision: String(stamp).slice(0, 19) || "—",
                }));
                if (contentHash() !== state.loadedHash) parts.push(t("templates-dirty", "Unsaved changes"));
            }
            if (missing && missing.length) {
                parts.push(t("templates-missing-count", "{count} unresolved", { count: missing.length }));
            }
            node.textContent = parts.join(" · ");
        }

        function askAboutTemplate() {
            if (!window.GBEntityChat || typeof window.GBEntityChat.mount !== "function") return;
            var api = window.GBTemplatesPreview;
            var unresolved = api.tokens(field("body").value).concat(api.tokens(field("subject").value))
                .filter(function (name, index, all) { return all.indexOf(name) === index; });
            var context = [
                t("templates-context-revision", "Revision: {revision}", {
                    revision: current ? String(current.updated_at || current.created_at || "new").slice(0, 19) : "new",
                }),
                t("templates-context-unresolved", "Unresolved fields: {fields}", {
                    fields: unresolved.join(", ") || "none",
                }),
                t("templates-context-body", "Current body: {body}", { body: field("body").value.slice(0, 400) }),
            ].join("; ");
            var proceed = function () {
                window.GBEntityChat.mount({
                    title: t("templates-ask", "Ask why"),
                    entity: {
                        type: "template",
                        id: current ? (current.id || current.template_id) : "draft",
                        name: field("name").value || t("templates-unnamed", "Unnamed"),
                    },
                    context: context,
                    question: t("templates-ask-question", "Suggest a shorter version preserving all variables."),
                });
            };
            var id = current ? (current.id || current.template_id) : null;
            if (!id) { proceed(); return; }
            // Re-check access before resolving the reference into a draft.
            deps.request("/api/xrm/templates/" + encodeURIComponent(id))
                .then(proceed)
                .catch(function () {
                    showStatus(t("templates-access", "You no longer have access to this template."), true);
                });
        }

        function open(row) {
            if (!modal) buildModal();
            current = row || null;
            state.editingId = row ? (row.id || row.template_id) : null;
            field("name").value = row ? (row.name || "") : "";
            field("subject").value = row ? (row.subject || "") : "";
            field("body").value = row ? (row.body || "") : "";
            field("ai").value = row ? (row.ai_prompt || "") : "";
            modal.querySelector("h2").textContent = row
                ? t("templates-edit", "Edit Template")
                : t("templates-create", "Create Template");
            modal.querySelector('[data-role="submit"]').textContent = row
                ? t("templates-save-changes", "Save Changes")
                : t("templates-create", "Create Template");
            setChannel(row ? (row.channel || "email") : "email");
            state.loadedHash = contentHash();
            showStatus("");
            modal.style.display = "flex";
            renderLivePreview();
            field("name").focus();
        }

        function close() {
            if (modal) modal.style.display = "none";
        }

        function insertVariable(name) {
            var body = field("body");
            var start = body.selectionStart == null ? body.value.length : body.selectionStart;
            var end = body.selectionEnd == null ? start : body.selectionEnd;
            var token = "{{" + name + "}}";
            body.value = body.value.substring(0, start) + token + body.value.substring(end);
            body.focus();
            body.selectionStart = body.selectionEnd = start + token.length;
            renderLivePreview();
        }

        function showInlinePreview() {
            renderLivePreview();
            var body = field("body");
            body.focus();
            body.setSelectionRange(body.value.length, body.value.length);
        }

        function buildPreviewModal() {
            previewModal = el("div", "xrm-modal tpl-preview-modal");
            previewModal.style.display = "none";
            previewModal.innerHTML =
                '<div class="xrm-modal-overlay"></div>' +
                '<div class="xrm-modal-content" style="max-width:600px">' +
                '<div class="xrm-modal-header"><h2>' + esc(t("templates-preview-title", "Template Preview")) + "</h2>" +
                '<button type="button" class="xrm-modal-close" aria-label="' + esc(t("action-close", "Close")) + '">' +
                '<svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true">' +
                '<line x1="18" y1="6" x2="6" y2="18"/><line x1="6" y1="6" x2="18" y2="18"/></svg></button></div>' +
                '<div class="tpl-full-preview"></div></div>';
            root.appendChild(previewModal);
            previewModal.querySelector(".xrm-modal-overlay").addEventListener("click", closePreview);
            previewModal.querySelector(".xrm-modal-close").addEventListener("click", closePreview);
            previewModal.addEventListener("keydown", function (event) {
                if (event.key === "Escape") {
                    event.stopPropagation();
                    closePreview();
                }
            });
        }

        function preview(row) {
            if (!previewModal) buildPreviewModal();
            previewModal.querySelector(".tpl-full-preview").textContent = deps.renderBody(row.body, true);
            previewModal.style.display = "flex";
        }

        function closePreview() {
            if (previewModal) previewModal.style.display = "none";
        }

        function contentChanged(data) {
            if (!current) return true;
            return String(data.channel || "") !== String(current.channel || "email") ||
                String(data.subject || "") !== String(current.subject || "") ||
                String(data.body || "") !== String(current.body || "") ||
                String(data.ai_prompt || "") !== String(current.ai_prompt || "");
        }

        function commitSave(data, acknowledged) {
            var id = state.editingId;
            var submit = modal.querySelector('[data-role="submit"]');
            submit.disabled = true;
            showStatus(t("templates-saving", "Saving…"));
            var payload = Object.assign({}, data);
            if (acknowledged) payload.acknowledge_impact = true;
            deps.request("/api/xrm/templates" + (id ? "/" + encodeURIComponent(id) : ""), {
                method: id ? "PUT" : "POST",
                body: JSON.stringify(payload),
            }).then(function () {
                submit.disabled = false;
                close();
                return reload();
            }).catch(function (error) {
                submit.disabled = false;
                showStatus(t("templates-save-failed", "Could not save the template: {reason}", {
                    reason: error && error.message ? error.message : String(error),
                }), true);
            });
        }

        function save() {
            var data = {
                name: field("name").value.trim(),
                channel: field("channel").value || "email",
                subject: field("subject").value || null,
                body: field("body").value || null,
                ai_prompt: field("ai").value || null,
            };
            if (!data.name) {
                showStatus(t("templates-name-required", "Template name is required"), true);
                field("name").focus();
                return;
            }
            var id = state.editingId;
            // #3614 — a new template cannot affect anything yet; a content
            // change to an existing one must list the scheduled messages that
            // still send with it and wait for an explicit confirmation.
            if (!id || !contentChanged(data)) {
                commitSave(data, false);
                return;
            }
            var submit = modal.querySelector('[data-role="submit"]');
            submit.disabled = true;
            showStatus(t("templates-impact-checking", "Checking affected scheduled messages…"));
            deps.request("/api/xrm/templates/" + encodeURIComponent(id) + "/impact").then(function (result) {
                var affected = result && Array.isArray(result.affected) ? result.affected : [];
                if (!affected.length) {
                    commitSave(data, false);
                    return;
                }
                showStatus("");
                submit.disabled = false;
                if (!window.GBTemplatesImpact || typeof window.GBTemplatesImpact.open !== "function") {
                    showStatus(t("templates-impact-failed", "Could not check affected scheduled messages: {reason}", {
                        reason: "confirmation unavailable",
                    }), true);
                    return;
                }
                window.GBTemplatesImpact.open({
                    root: root,
                    t: t,
                    esc: esc,
                    affected: affected,
                }).then(function (confirmed) {
                    if (confirmed) commitSave(data, true);
                });
            }).catch(function (error) {
                submit.disabled = false;
                showStatus(t("templates-impact-failed", "Could not check affected scheduled messages: {reason}", {
                    reason: error && error.message ? error.message : String(error),
                }), true);
            });
        }

        function remove(row) {
            var id = row.id || row.template_id;
            if (!id) return;
            var go = function () {
                deps.request("/api/xrm/templates/" + encodeURIComponent(id), { method: "DELETE" })
                    .then(function () { return reload(); })
                    .catch(function (error) {
                        notify(t("templates-delete-failed", "Could not delete the template: {reason}", {
                            reason: error && error.message ? error.message : String(error),
                        }), true);
                    });
            };
            if (window.GBModal && typeof window.GBModal.confirm === "function") {
                window.GBModal.confirm(t("templates-delete-confirm", "Delete this template?"), go);
            } else {
                window.gbLogError ? window.gbLogError(new Error("GBModal unavailable"), "templates:delete") : null;
            }
        }

        function duplicate(row) {
            var copy = {
                name: (row.name || t("templates-unnamed", "Unnamed")) + " " + t("templates-copy-suffix", "(Copy)"),
                channel: row.channel || "email",
                subject: row.subject || null,
                body: row.body || null,
                ai_prompt: row.ai_prompt || null,
            };
            deps.request("/api/xrm/templates", { method: "POST", body: JSON.stringify(copy) })
                .then(function () { return reload(); })
                .catch(function (error) {
                    notify(t("templates-duplicate-failed", "Could not duplicate the template: {reason}", {
                        reason: error && error.message ? error.message : String(error),
                    }), true);
                });
        }

        function exportAll() {
            var blob = new Blob([JSON.stringify(state.all, null, 2)], { type: "application/json" });
            var link = document.createElement("a");
            link.href = URL.createObjectURL(blob);
            link.download = "templates-export.json";
            link.click();
            URL.revokeObjectURL(link.href);
        }

        function importFile() {
            var input = document.createElement("input");
            input.type = "file";
            input.accept = ".json";
            input.addEventListener("change", function () {
                var file = input.files && input.files[0];
                if (!file) return;
                var reader = new FileReader();
                reader.onload = function (event) {
                    var rows;
                    try {
                        rows = JSON.parse(event.target.result);
                        if (!Array.isArray(rows)) throw new Error("not an array");
                    } catch (error) {
                        if (window.GBToasts && typeof window.GBToasts.show === "function") {
                            window.GBToasts.show(t("templates-import-title", "Import"), t("templates-invalid-json", "Invalid JSON file"), "error");
                        } else {
                            window.gbLogError ? window.gbLogError(error, "templates:import") : null;
                        }
                        return;
                    }
                    Promise.all(rows.map(function (row) {
                        return deps.request("/api/xrm/templates", {
                            method: "POST",
                            body: JSON.stringify({
                                name: row.name,
                                channel: row.channel,
                                subject: row.subject,
                                body: row.body,
                                ai_prompt: row.ai_prompt,
                            }),
                        });
                    })).then(reload, function (error) {
                        notify(t("templates-import-failed", "Could not import the file: {reason}", {
                            reason: error && error.message ? error.message : String(error),
                        }), true);
                    });
                };
                reader.readAsText(file);
            });
            input.click();
        }

        return {
            open: open,
            close: close,
            preview: preview,
            remove: remove,
            duplicate: duplicate,
            exportAll: exportAll,
            importFile: importFile,
        };
    }

    window.GBTemplatesEditor = { create: create };
})(window);
