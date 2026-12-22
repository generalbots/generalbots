"use strict";
/*
 * #3537 — decisions and follow-ups are captured inside the meeting itself.
 *
 * The same .min-meeting fragment renders in the Minutes app and in Meet, so
 * one delegated handler owns both inline forms. It saves through the existing
 * minutes forms API and reloads only that meeting, leaving the surrounding
 * window (and the open call) untouched.
 */
(function (window) {
    var doc = window.document;
    var SELECTOR = "[data-minutes-inline-form]";

    // Meet and Minutes can load this module into the same desktop document.
    if (typeof window.minutesInlineSubmit === "function") {
        scanNotes(doc);
        return;
    }

    function tr(key, fallback) {
        return window.gbT ? window.gbT(key, fallback) : fallback;
    }

    function csrfToken() {
        var match = String(doc.cookie || "").match(/(?:^|;\s*)csrf_token=([^;]+)/);
        return match ? decodeURIComponent(match[1]) : "";
    }

    function accessToken() {
        var candidates = [];
        try {
            if (window.GBSession && typeof window.GBSession.token === "function") {
                candidates.push(window.GBSession.token());
            }
            if (typeof window.getGBAccessToken === "function") {
                candidates.push(window.getGBAccessToken());
            }
            candidates.push(window.localStorage.getItem("gb-ws-token"));
            candidates.push(window.localStorage.getItem("gb-access-token"));
        } catch (_) { /* storage can be blocked; the cookie still authenticates */ }
        for (var i = 0; i < candidates.length; i += 1) {
            if (candidates[i]) return candidates[i];
        }
        return "";
    }

    function collect(form) {
        var data = {};
        Array.prototype.forEach.call(form.elements || [], function (field) {
            if (!field.name || field.disabled) return;
            if (field.type === "checkbox" || field.type === "radio") {
                if (field.checked) data[field.name] = field.value;
            } else if (field.type === "number" && field.value !== "") {
                data[field.name] = Number(field.value);
            } else {
                data[field.name] = field.value;
            }
        });
        return data;
    }

    function setStatus(form, text, ok) {
        var status = form.querySelector(".min-inline-status");
        if (!status) return;
        status.textContent = text;
        status.setAttribute("data-state", ok ? "ok" : "err");
    }

    function endpoint(form) {
        return form.getAttribute("data-minutes-endpoint") || "";
    }

    function refresh(form) {
        var root = form.closest(".min-meeting");
        if (!root) return;
        var id = root.getAttribute("data-meeting-id") || "";
        if (!id) return;
        if (window.htmx && typeof window.htmx.ajax === "function") {
            window.htmx.ajax("GET", "/suite/minutes/fragments/meeting/" + encodeURIComponent(id), {
                target: root,
                swap: "outerHTML",
            });
            return;
        }
        if (typeof window.loadMeetMinutes === "function") window.loadMeetMinutes();
    }

    function submit(event) {
        var form = event && event.target && event.target.closest
            ? event.target.closest(SELECTOR)
            : null;
        if (!form) return;
        if (event.preventDefault) event.preventDefault();
        var url = endpoint(form);
        if (!url) return;
        var button = form.querySelector('button[type="submit"]');
        if (button && button.disabled) return;
        if (button) button.disabled = true;
        setStatus(form, tr("minutes-inline-saving", "Saving…"), true);
        var headers = { "Content-Type": "application/json" };
        var token = accessToken();
        if (token) headers.Authorization = "Bearer " + token;
        var csrf = csrfToken();
        if (csrf) headers["X-CSRF-Token"] = csrf;
        window.fetch(url, {
            method: "POST",
            credentials: "same-origin",
            headers: headers,
            body: JSON.stringify(collect(form)),
        })
            .then(function (response) {
                return response.text().then(function (text) {
                    var body = null;
                    try { body = JSON.parse(text); } catch (_) { body = null; }
                    if (!response.ok || !body || body.ok !== true) {
                        throw new Error((body && (body.error || body.message))
                            || (text && text.trim().slice(0, 160))
                            || ("HTTP " + response.status));
                    }
                    return body;
                });
            })
            .then(function () {
                setStatus(form, tr("minutes-inline-saved", "Saved."), true);
                if (typeof form.reset === "function") form.reset();
                refresh(form);
            })
            .catch(function (error) {
                setStatus(form, tr("minutes-inline-error", "Could not save. Try again."), false);
                if (window.console && window.console.error) window.console.error(error);
            })
            .finally(function () {
                if (button) button.disabled = false;
            });
    }

    window.minutesInlineSubmit = submit;
    doc.addEventListener("submit", submit);

    // ---- #3537 live notes, selection conversion and private Chat handoff ----
    function notesKey(id) {
        var user = "";
        try {
            if (window.__GB_SESSION__ && window.__GB_SESSION__.user_id) user = String(window.__GB_SESSION__.user_id);
            else if (window.GBSession && typeof window.GBSession.token === "function") user = String(window.GBSession.token()).slice(-12);
        } catch (_) { user = ""; }
        return "gb-minutes-draft:" + (user || "anon") + ":" + id;
    }

    function notesStatus(root, text) {
        var node = root ? root.querySelector("[data-minutes-notes-status]") : null;
        if (node) node.textContent = text || "";
    }

    function restoreNotes(box) {
        if (!box || box.dataset.minutesNotesInit === "1") return;
        box.dataset.minutesNotesInit = "1";
        var id = box.getAttribute("data-meeting-id") || "";
        var text = box.querySelector("[data-minutes-notes-text]");
        if (!text) return;
        try {
            text.value = window.localStorage.getItem(notesKey(id)) || "";
        } catch (_) { /* storage disabled */ }
        text.addEventListener("input", function () {
            try {
                window.localStorage.setItem(notesKey(id), text.value);
                notesStatus(box, tr("minutes-notes-saved", "Draft saved on this device."));
            } catch (_) {
                notesStatus(box, tr("minutes-notes-storage",
                    "Could not save the draft on this device."));
            }
        });
    }

    function scanNotes(root) {
        var scope = root || doc;
        var boxes = scope.querySelectorAll ? scope.querySelectorAll("[data-minutes-notes]") : [];
        Array.prototype.forEach.call(boxes, restoreNotes);
    }

    function selectedLine(box) {
        var text = box ? box.querySelector("[data-minutes-notes-text]") : null;
        if (!text) return "";
        var start = typeof text.selectionStart === "number" ? text.selectionStart : 0;
        var end = typeof text.selectionEnd === "number" ? text.selectionEnd : 0;
        if (end > start) return text.value.slice(start, end).trim();
        var value = text.value || "";
        var at = typeof text.selectionStart === "number" ? text.selectionStart : value.length;
        var lineStart = value.lastIndexOf("\n", Math.max(0, at - 1)) + 1;
        var lineEnd = value.indexOf("\n", at);
        if (lineEnd === -1) lineEnd = value.length;
        return value.slice(lineStart, lineEnd).trim();
    }

    // ---- #4050 a conversion is one guarded draft transition ----
    function fieldValue(form, selector) {
        var field = form && form.querySelector ? form.querySelector(selector) : null;
        if (!field) return "";
        return String(field.value == null ? "" : field.value);
    }

    function defaultPriority(form) {
        var select = form && form.querySelector
            ? form.querySelector('select[name="priority"]')
            : null;
        var option = select && select.querySelector
            ? select.querySelector("option[selected]")
            : null;
        if (option && option.value) return String(option.value);
        return "medium";
    }

    function readDraft(form, kind) {
        var draft = { title: fieldValue(form, 'input[name="title"]') };
        if (kind === "followup") {
            draft.owner = fieldValue(form, 'input[name="owner"]');
            draft.due = fieldValue(form, 'input[name="due"]');
            draft.priority = fieldValue(form, 'select[name="priority"]');
        } else {
            draft.content = fieldValue(form, 'textarea[name="content"]');
        }
        return draft;
    }

    function hasMeaningfulEdits(form, draft, kind) {
        if (String(draft.title || "").trim()) return true;
        if (kind === "followup") {
            if (String(draft.owner || "").trim()) return true;
            if (String(draft.due || "").trim()) return true;
            return Boolean(draft.priority) && draft.priority !== defaultPriority(form);
        }
        return String(draft.content || "").trim() !== "";
    }

    function writeField(form, selector, value) {
        var field = form && form.querySelector ? form.querySelector(selector) : null;
        if (!field) return;
        field.value = value;
        field.dispatchEvent(new window.Event("input", { bubbles: true }));
    }

    function focusTitle(form) {
        var title = form && form.querySelector ? form.querySelector('input[name="title"]') : null;
        if (title && title.focus) title.focus();
    }

    function applyDraft(form, kind, line) {
        writeField(form, 'input[name="title"]', line);
        if (kind === "followup") {
            writeField(form, 'input[name="owner"]', "");
            writeField(form, 'input[name="due"]', "");
            writeField(form, 'select[name="priority"]', defaultPriority(form));
        } else {
            writeField(form, 'textarea[name="content"]', "");
        }
        focusTitle(form);
    }

    function restoreDraft(form, kind, draft) {
        writeField(form, 'input[name="title"]', draft.title || "");
        if (kind === "followup") {
            writeField(form, 'input[name="owner"]', draft.owner || "");
            writeField(form, 'input[name="due"]', draft.due || "");
            writeField(form, 'select[name="priority"]', draft.priority || defaultPriority(form));
        } else {
            writeField(form, 'textarea[name="content"]', draft.content || "");
        }
        focusTitle(form);
    }

    function renderUndo(box, kind) {
        var status = box ? box.querySelector("[data-minutes-notes-status]") : null;
        if (!status || typeof doc.createElement !== "function") return;
        var previous = status.querySelector ? status.querySelector("[data-minutes-undo]") : null;
        if (previous && previous.parentNode) previous.parentNode.removeChild(previous);
        var button = doc.createElement("button");
        button.type = "button";
        button.className = "gb-btn gb-btn-link";
        button.setAttribute("data-minutes-undo", kind);
        button.setAttribute("data-i18n", "minutes-convert-undo");
        button.textContent = tr("minutes-convert-undo", "Undo");
        status.appendChild(button);
    }

    function undoConversion(box) {
        var pending = box ? box.__minutesUndo : null;
        if (!pending) return;
        if (pending.form && pending.form.isConnected !== false) {
            restoreDraft(pending.form, pending.kind, pending.draft);
        }
        delete box.__minutesUndo;
        var button = box.querySelector ? box.querySelector("[data-minutes-undo]") : null;
        if (button && button.parentNode) button.parentNode.removeChild(button);
        notesStatus(box, tr("minutes-convert-undone", "Previous draft restored."));
    }

    function applyConversion(box, kind, form, line, replaced) {
        applyDraft(form, kind, line);
        if (replaced) {
            notesStatus(box, tr("minutes-convert-replaced",
                "Draft replaced with the selection. Undo restores the previous values."));
            renderUndo(box, kind);
            return;
        }
        notesStatus(box, kind === "followup"
            ? tr("minutes-converted-followup", "Selection copied into the follow-up draft. Review owner and due date before assigning.")
            : tr("minutes-converted-decision", "Selection copied into the decision draft. Review it before recording."));
    }

    function convert(box, kind) {
        var line = selectedLine(box);
        if (!line) {
            notesStatus(box, tr("minutes-select-line",
                "Select a line in the live notes first."));
            return;
        }
        var meeting = box.closest(".min-meeting");
        var form = meeting
            ? meeting.querySelector(kind === "followup"
                ? 'form[data-minutes-endpoint="/api/minutes/forms/action"]'
                : 'form[data-minutes-endpoint="/api/minutes/forms/document"]')
            : null;
        if (!form) {
            notesStatus(box, tr("minutes-convert-unavailable",
                "The decision form is not available here."));
            return;
        }
        var meetingId = box.getAttribute ? box.getAttribute("data-meeting-id") || "" : "";
        var formId = fieldValue(form, 'input[name="meeting_id"]');
        if (meetingId && formId && meetingId !== formId) {
            notesStatus(box, tr("minutes-convert-unavailable",
                "The decision form is not available here."));
            return;
        }
        var before = readDraft(form, kind);
        if (!hasMeaningfulEdits(form, before, kind)) {
            delete box.__minutesUndo;
            applyConversion(box, kind, form, line, false);
            return;
        }
        var question = tr("minutes-convert-replace-confirm",
            "This form already has a draft. Replace it with the selected text? Choose Cancel to keep editing the current draft.");
        var keep = function () {
            notesStatus(box, tr("minutes-convert-kept",
                "Draft kept. The selection was not applied."));
        };
        var replaceDraft = function () {
            box.__minutesUndo = { form: form, kind: kind, draft: before };
            applyConversion(box, kind, form, line, true);
        };
        if (window.GBModal && typeof window.GBModal.confirm === "function") {
            try { window.GBModal.confirm(question, replaceDraft, keep); }
            catch (_) { keep(); }
            return;
        }
        keep();
    }

    function askChat(box) {
        var line = selectedLine(box);
        if (!line) {
            notesStatus(box, tr("minutes-select-line", "Select a line in the live notes first."));
            return;
        }
        if (!window.GBEntityChat || typeof window.GBEntityChat.open !== "function") {
            notesStatus(box, tr("minutes-chat-unavailable",
                "Chat is not available here. Open Chat from the desktop to draft follow-ups."));
            return;
        }
        var excerpt = line.length > 400 ? line.slice(0, 400) + "…" : line;
        window.GBEntityChat.open({
            app: "minutes",
            title: tr("minutes-draft-followups", "Draft follow-ups in Chat"),
            question: tr("minutes-draft-followups-question",
                "Draft follow-up actions from this selected portion of the minutes. Require my approval before creating any task or sending anything."),
            context: { label: tr("minutes-followups-context", "Minutes selection: {text}", { text: excerpt }) },
            resolve: function () {
                return { allowed: Boolean(box.isConnected && selectedLine(box) === line) };
            }
        });
    }

    function onClick(event) {
        var box = event.target.closest ? event.target.closest("[data-minutes-notes]") : null;
        if (!box) return;
        if (event.target.closest("[data-minutes-undo]")) {
            event.preventDefault();
            undoConversion(box);
        } else if (event.target.closest("[data-minutes-to-decision]")) {
            event.preventDefault();
            convert(box, "decision");
        } else if (event.target.closest("[data-minutes-to-followup]")) {
            event.preventDefault();
            convert(box, "followup");
        } else if (event.target.closest("[data-minutes-ask]")) {
            event.preventDefault();
            askChat(box);
        }
    }

    doc.addEventListener("click", onClick);
    doc.addEventListener("htmx:afterSwap", function () { scanNotes(doc); });
    if (doc.readyState === "loading") {
        doc.addEventListener("DOMContentLoaded", function () { scanNotes(doc); }, { once: true });
    } else {
        scanNotes(doc);
    }
})(window);
