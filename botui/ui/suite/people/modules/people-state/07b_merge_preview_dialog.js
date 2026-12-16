/*
 * #4083 — the comparison sheet for two duplicate profiles. It shows both
 * originals and the survivor, requires a deliberate choice for every nonempty
 * conflict (phone, notes and any other differing field), previews joined notes
 * and the final result, and disables Merge until the review is complete.
 * A stale record reopens the comparison; a failed removal is retried without
 * repeating the already committed update. Cancel and close never write.
 */
(function () {
    "use strict";

    const scope = window.__peopleScope;
    const model = scope && scope.peopleMerge;
    if (!scope || !model) return;

    const FIELDS = model.FIELDS;
    const LABELS = model.LABELS;
    let operation = null;
    let busy = false;

    function format(text, params) {
        return String(text).replace(/\{\s*\$?(\w+)\s*\}/g, function (whole, name) {
            return params && Object.prototype.hasOwnProperty.call(params, name)
                ? String(params[name])
                : whole;
        });
    }

    function t(key, fallback, params) {
        const text = window.gbT ? window.gbT(key, fallback, params) : fallback;
        return format(text, params);
    }

    function escape(value) {
        return String(value == null ? "" : value)
            .replace(/&/g, "&amp;")
            .replace(/</g, "&lt;")
            .replace(/>/g, "&gt;")
            .replace(/"/g, "&quot;")
            .replace(/'/g, "&#39;");
    }

    function sourceHtml(contact, role, headingKey, headingFallback) {
        const rows = FIELDS.map(function (field) {
            const pair = LABELS[field];
            const value = model.fieldValue(contact, field);
            return '<div class="people-merge-source-field"><dt>' +
                escape(t(pair[0], pair[1])) + "</dt><dd>" +
                escape(value || "—") + "</dd></div>";
        }).join("");
        return '<section class="people-merge-source" data-merge-source="' + role + '">' +
            "<h3>" + escape(t(headingKey, headingFallback)) + "</h3>" +
            '<p class="people-merge-record-id">' +
            escape(t("people-merge-record-id", "Record { $id }", { id: contact.id })) + "</p>" +
            '<dl class="people-merge-source-list">' + rows + "</dl></section>";
    }

    function choiceHtml(entry) {
        const field = entry.field;
        const options = [
            { value: "kept", label: t("people-merge-choice-kept", "Keep { $value } (kept record)", { value: entry.left }) },
            { value: "deleted", label: t("people-merge-choice-deleted", "Keep { $value } (deleted record)", { value: entry.right }) },
        ];
        if (field === "notes") {
            options.push({ value: "joined", label: t("people-merge-choice-joined", "Keep both notes (joined)") });
        }
        const inputs = options.map(function (option) {
            const checked = operation.choices[field] === option.value ? " checked" : "";
            return '<label class="people-merge-choice"><input type="radio" name="' +
                escape("people-merge-" + field) + '" value="' + option.value +
                '" data-merge-choice="' + escape(field) + '"' + checked + "> <span>" +
                escape(option.label) + "</span></label>";
        }).join("");
        const joined = field === "notes"
            ? '<p class="people-merge-joined" data-merge-joined="notes"' +
                (operation.choices.notes === "joined" ? "" : " hidden") + "><strong>" +
                escape(t("people-merge-joined-preview", "Joined notes preview")) +
                "</strong><br><span>" +
                escape(model.joinNotes(entry.left, entry.right)) + "</span></p>"
            : "";
        return '<div class="people-merge-field" data-merge-field="' + escape(field) +
            '"><h4>' + escape(t(LABELS[field][0], LABELS[field][1])) + "</h4>" +
            inputs + joined + "</div>";
    }

    function shell() {
        return '<form data-merge-form novalidate><div class="modal-content">' +
            '<div class="modal-header"><h2 id="people-merge-title"></h2>' +
            '<button type="button" class="close-btn" data-merge-close></button></div>' +
            '<p class="people-merge-scope" id="people-merge-scope" role="status" aria-live="polite"></p>' +
            '<div class="form-group people-merge-pick" data-merge-pick hidden>' +
            '<label for="people-merge-duplicate" data-merge-pick-label></label>' +
            '<select id="people-merge-duplicate"></select></div>' +
            '<div class="people-merge-fields" data-merge-sources></div>' +
            '<p class="people-merge-intro" data-merge-intro></p>' +
            '<fieldset class="people-merge-conflicts" data-merge-conflicts hidden>' +
            '<legend data-merge-legend></legend><div data-merge-conflict-list></div></fieldset>' +
            '<section class="people-merge-result" aria-live="polite">' +
            '<h3 data-merge-result-title></h3>' +
            '<dl class="people-merge-result-list" data-merge-result-list></dl>' +
            '<p class="people-merge-tags" data-merge-tags></p></section>' +
            '<p class="people-merge-delete-note" data-merge-delete-note></p>' +
            '<p class="people-merge-status" id="people-merge-status" role="status" aria-live="polite"></p>' +
            '<div class="form-actions"><button type="button" class="btn btn-secondary" data-merge-cancel></button>' +
            '<button type="submit" class="btn btn-primary" id="people-merge-submit"></button></div>' +
            "</div></form>";
    }

    function ensureDialog() {
        let dialog = document.getElementById("people-merge-modal");
        if (dialog) return dialog;
        dialog = document.createElement("dialog");
        dialog.id = "people-merge-modal";
        dialog.className = "modal people-merge-modal";
        dialog.setAttribute("aria-labelledby", "people-merge-title");
        dialog.setAttribute("aria-describedby", "people-merge-scope");
        dialog.innerHTML = shell();
        const form = dialog.querySelector("[data-merge-form]");
        form.addEventListener("submit", function (event) {
            event.preventDefault();
            commitMerge();
        });
        dialog.addEventListener("click", function (event) {
            const closer = event.target.closest("[data-merge-close], [data-merge-cancel]");
            if (closer && !busy) closeDialog();
        });
        dialog.addEventListener("change", function (event) {
            const target = event.target;
            if (target && target.id === "people-merge-duplicate" && operation) {
                openMergePreview(operation.keep, operation.duplicates, { selectedId: target.value });
                return;
            }
            const choice = target && target.closest
                ? target.closest("input[data-merge-choice]")
                : null;
            if (choice) choose(choice.getAttribute("data-merge-choice"), choice.value);
        });
        const close = dialog.querySelector("[data-merge-close]");
        close.textContent = "×";
        close.setAttribute("aria-label", t("action-close", "Close"));
        document.body.appendChild(dialog);
        return dialog;
    }

    function setStatus(message) {
        if (operation) operation.status = message || "";
        const node = document.getElementById("people-merge-status");
        if (node) node.textContent = message || "";
    }

    function updateResult() {
        const host = document.querySelector("[data-merge-result-list]");
        if (!host || !operation) return;
        host.innerHTML = FIELDS.map(function (field) {
            const pair = LABELS[field];
            const value = model.previewValue(field, operation.keep, operation.duplicate, operation.choices);
            const shown = value.pending ? t("people-merge-pending", "Not chosen") : (value.text || "—");
            return '<div class="people-merge-result-field' + (value.pending ? " is-pending" : "") +
                '"><dt>' + escape(t(pair[0], pair[1])) + "</dt><dd>" + escape(shown) +
                "</dd></div>";
        }).join("");
        const tags = model.unionTags(operation.keep, operation.duplicate);
        const tagsNode = document.querySelector("[data-merge-tags]");
        if (tagsNode) {
            tagsNode.textContent = tags.length
                ? t("people-merge-tags", "Tags: { $tags }", { tags: tags.join(", ") })
                : t("people-merge-no-tags", "No tags");
        }
    }

    function updateSubmit() {
        const submit = document.getElementById("people-merge-submit");
        const cancel = document.querySelector("[data-merge-cancel]");
        if (!operation || !submit) return;
        submit.textContent = operation.stage === "delete"
            ? t("people-merge-retry", "Retry removal")
            : t("people-merge-apply", "Merge records");
        submit.disabled = busy || !model.choicesComplete(operation.keep, operation.duplicate, operation.choices);
        if (cancel) cancel.disabled = busy;
    }

    function choose(field, value) {
        if (!operation || FIELDS.indexOf(field) === -1) return;
        operation.choices[field] = value;
        const joined = document.querySelector('[data-merge-joined="notes"]');
        if (joined && field === "notes") {
            joined.hidden = value !== "joined";
            const preview = joined.querySelector("span");
            if (preview) {
                preview.textContent = model.joinNotes(
                    model.fieldValue(operation.keep, "notes"),
                    model.fieldValue(operation.duplicate, "notes"));
            }
        }
        updateResult();
        updateSubmit();
    }

    function render() {
        const dialog = ensureDialog();
        const op = operation;
        const heading = dialog.querySelector("#people-merge-title");
        if (heading) heading.textContent = t("people-merge-title", "Merge duplicate profiles");
        const scopeLine = dialog.querySelector("#people-merge-scope");
        if (scopeLine) {
            scopeLine.textContent = t("people-merge-scope",
                "These two records are in scope: { $survivor } (kept) and { $duplicate } (deleted).", {
                    survivor: model.labelWithId(op.keep),
                    duplicate: model.labelWithId(op.duplicate),
                });
        }
        const pick = dialog.querySelector("[data-merge-pick]");
        const select = dialog.querySelector("#people-merge-duplicate");
        if (pick && select) {
            pick.hidden = op.duplicates.length < 2;
            const pickLabel = dialog.querySelector("[data-merge-pick-label]");
            if (pickLabel) pickLabel.textContent = t("people-merge-pick-duplicate", "Choose the duplicate to merge");
            while (select.firstChild) select.removeChild(select.firstChild);
            op.duplicates.forEach(function (contact) {
                const option = document.createElement("option");
                option.value = String(contact.id);
                option.textContent = `${model.labelWithId(contact)} · ` +
                    (model.fieldValue(contact, "phone") || model.fieldValue(contact, "email"));
                select.appendChild(option);
            });
            select.value = String(op.duplicate.id);
        }
        const sources = dialog.querySelector("[data-merge-sources]");
        if (sources) {
            sources.innerHTML = sourceHtml(op.keep, "keep", "people-merge-kept-record", "Kept record") +
                sourceHtml(op.duplicate, "duplicate", "people-merge-deleted-record", "Deleted record");
        }
        const list = model.conflicts(op.keep, op.duplicate);
        const conflictBox = dialog.querySelector("[data-merge-conflicts]");
        const conflictList = dialog.querySelector("[data-merge-conflict-list]");
        const intro = dialog.querySelector("[data-merge-intro]");
        if (conflictBox && conflictList) {
            conflictBox.hidden = list.length === 0;
            conflictList.innerHTML = list.map(choiceHtml).join("");
        }
        if (intro) {
            intro.textContent = list.length
                ? t("people-merge-conflict-intro", "The records differ. Choose what to keep for every conflicting field.")
                : t("people-merge-no-conflict", "No field conflicts. Unique values from the deleted record are carried over.");
        }
        const legend = dialog.querySelector("[data-merge-legend]");
        if (legend) legend.textContent = list.length ? intro.textContent : "";
        const resultTitle = dialog.querySelector("[data-merge-result-title]");
        if (resultTitle) resultTitle.textContent = t("people-merge-result", "Final result");
        const deleteNote = dialog.querySelector("[data-merge-delete-note]");
        if (deleteNote) {
            deleteNote.textContent = t("people-merge-delete-note",
                "The deleted record is removed only after the kept record is saved with your choices.");
        }
        const cancel = dialog.querySelector("[data-merge-cancel]");
        if (cancel) cancel.textContent = t("action-cancel", "Cancel");
        const status = dialog.querySelector("#people-merge-status");
        if (status) status.textContent = op.status || "";
        updateResult();
        updateSubmit();
    }

    async function fetchFresh(contact) {
        const data = await scope.apiFetch("/" + encodeURIComponent(contact.id));
        const record = Array.isArray(data) ? data[0] : data;
        if (!record) throw new Error("HTTP 404");
        return scope.normalizeContact ? scope.normalizeContact(record) : record;
    }

    /// Re-read both originals before the first write; a changed revision is
    /// reconciled with the service and the comparison opens again.
    async function reconcile() {
        try {
            const freshKeep = await fetchFresh(operation.keep);
            const freshDuplicate = await fetchFresh(operation.duplicate);
            if (model.revisionOf(freshKeep) !== operation.keepRevision ||
                model.revisionOf(freshDuplicate) !== operation.duplicateRevision) {
                const message = t("people-merge-stale",
                    "One of these records changed. Review the updated comparison before merging again.");
                const duplicates = operation.duplicates.map(function (contact) {
                    return contact.id === operation.duplicate.id ? freshDuplicate : contact;
                });
                operation.outcome = "stale";
                openMergePreview(freshKeep, duplicates, {
                    selectedId: freshDuplicate.id,
                    status: message,
                });
                return false;
            }
            if (Array.isArray(operation.keep.duplicateIds) && !Array.isArray(freshKeep.duplicateIds)) {
                freshKeep.duplicateIds = operation.keep.duplicateIds.slice();
            }
            operation.keep = freshKeep;
            operation.duplicate = freshDuplicate;
            operation.keepRevision = model.revisionOf(freshKeep);
            operation.duplicateRevision = model.revisionOf(freshDuplicate);
            return true;
        } catch (error) {
            operation.outcome = "unverified";
            setStatus(t("people-merge-unverified",
                "Could not verify the records before merging ({ $reason }). No changes were made.",
                { reason: error.message }));
            return false;
        }
    }

    async function finishMerged() {
        const keep = operation.keep;
        const duplicateId = operation.duplicate.id;
        if (Array.isArray(keep.duplicateIds)) {
            const remaining = keep.duplicateIds.filter(function (id) { return id !== duplicateId; });
            if (remaining.length) keep.duplicateIds = remaining;
            else delete keep.duplicateIds;
        }
        operation.outcome = "merged";
        closeDialog();
        try {
            if (scope.loadContacts) await scope.loadContacts();
        } catch (error) {
            /* loadContacts renders its own error state */
        }
        if (typeof scope.showContact === "function") scope.showContact(keep.id);
        if (typeof scope.setPeopleStatus === "function") {
            scope.setPeopleStatus(t("people-merge-done", "Duplicate merged."));
        }
    }

    async function commitMerge() {
        if (!operation || busy) return;
        const missing = model.conflicts(operation.keep, operation.duplicate).filter(function (entry) {
            return !operation.choices[entry.field];
        });
        if (missing.length) {
            setStatus(t("people-merge-conflict-required",
                "Choose a value for every conflicting field before merging."));
            const first = document.querySelector('[data-merge-choice="' + missing[0].field + '"]');
            if (first) first.focus();
            return;
        }
        busy = true;
        updateSubmit();
        try {
            if (operation.stage === "review") {
                const current = await reconcile();
                if (!current) return;
            }
            if (operation.stage === "review" || operation.stage === "put") {
                operation.stage = "put";
                setStatus(t("people-merge-saving", "Saving the kept record…"));
                const merged = model.buildMerged(operation.keep, operation.duplicate, operation.choices);
                await scope.apiFetch("/" + encodeURIComponent(operation.keep.id), {
                    method: "PUT",
                    body: JSON.stringify(scope.toSnakeBody(merged)),
                });
                operation.stage = "delete";
                operation.outcome = "survivor-saved";
            }
            if (operation.stage === "delete") {
                setStatus(t("people-merge-removing", "Removing the duplicate…"));
                try {
                    await scope.apiFetch("/" + encodeURIComponent(operation.duplicate.id), { method: "DELETE" });
                } catch (error) {
                    // A duplicate already removed elsewhere is the intended end state.
                    if (!/HTTP 404/.test(String(error && error.message))) throw error;
                }
                operation.stage = "done";
            }
            await finishMerged();
        } catch (error) {
            if (operation.stage === "delete") {
                operation.outcome = "partial";
                setStatus(t("people-merge-partial",
                    "The kept record was saved, but the duplicate still exists. Retry removes only the duplicate."));
            } else {
                operation.outcome = "failed";
                setStatus(t("people-merge-failed", "Could not merge the duplicate ({ $reason }).",
                    { reason: error.message }));
            }
        } finally {
            busy = false;
            if (operation) updateSubmit();
        }
    }

    function closeDialog() {
        const dialog = document.getElementById("people-merge-modal");
        if (dialog && dialog.open && dialog.close) dialog.close();
        operation = null;
        busy = false;
    }

    function openMergePreview(keep, duplicates, options) {
        if (!keep) return null;
        let list = Array.isArray(duplicates) ? duplicates.filter(Boolean)
            : (duplicates ? [duplicates] : model.defaults(keep));
        list = list.filter(function (contact) { return contact && contact.id !== keep.id; });
        if (!list.length) return null;
        const wanted = options && options.selectedId;
        const selected = list.find(function (contact) { return contact.id === wanted; }) || list[0];
        operation = {
            keep: keep,
            duplicate: selected,
            duplicates: list,
            keepRevision: model.revisionOf(keep),
            duplicateRevision: model.revisionOf(selected),
            choices: Object.create(null),
            stage: "review",
            outcome: null,
            status: (options && options.status) || "",
        };
        busy = false;
        render();
        const dialog = ensureDialog();
        if (typeof dialog.showModal === "function") {
            if (!dialog.open) dialog.showModal();
        } else {
            dialog.open = true;
            dialog.setAttribute("open", "");
        }
        setStatus(operation.status);
        const first = dialog.querySelector("[data-merge-choice]") || document.getElementById("people-merge-submit");
        if (first && typeof first.focus === "function") first.focus();
        return operation;
    }

    Object.assign(scope, {
        openMergePreview: openMergePreview,
        getMergeOperation: function () { return operation; },
    });
})();
