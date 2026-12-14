"use strict";

/*
 * #3478 — the composer belongs to the conversation, not to the console.
 *
 *   - Unsent text stays with the thread it was typed in: selecting another
 *     conversation parks the text and restores that thread's own draft.
 *   - The draft survives the queue refreshing underneath (claim, transfer, a
 *     websocket update), because it is keyed by session id in sessionStorage
 *     and no queue render path touches it.
 *   - Clearing the composer clears only the current thread's draft.
 */

(function (window) {
    var DRAFT_PREFIX = "gb-attendant-draft:";
    var currentId = null;

    function store() {
        try {
            return window.sessionStorage || null;
        } catch (error) {
            return null;
        }
    }

    function input() {
        return document.getElementById("chatInput");
    }

    function read(id) {
        var box = store();
        if (!box || !id) return "";
        try {
            return box.getItem(DRAFT_PREFIX + id) || "";
        } catch (error) {
            return "";
        }
    }

    function write(id, text) {
        var box = store();
        if (!box || !id) return;
        try {
            if (text) box.setItem(DRAFT_PREFIX + id, text);
            else box.removeItem(DRAFT_PREFIX + id);
        } catch (error) {
            /* private mode: the draft lives for this page only */
        }
    }

    // Switching threads parks the text in the old one and restores the new one.
    function swapThread(nextId) {
        var field = input();
        if (currentId && field) write(currentId, field.value);
        currentId = nextId ? String(nextId) : null;
        if (field) {
            field.value = currentId ? read(currentId) : "";
            field.dispatchEvent(new window.CustomEvent("input", { bubbles: false }));
        }
        return currentId;
    }

    function thread() {
        return currentId;
    }

    function restore() {
        var field = input();
        if (!field || !currentId) return "";
        var draft = read(currentId);
        if (draft) field.value = draft;
        return draft;
    }

    function save() {
        var field = input();
        if (currentId && field) write(currentId, field.value);
        return currentId ? read(currentId) : "";
    }

    function clear() {
        var field = input();
        if (currentId) write(currentId, "");
        if (field) field.value = "";
        return currentId;
    }

    function bind() {
        var field = input();
        if (!field || field.getAttribute("data-draft-bound") === "1") return;
        field.setAttribute("data-draft-bound", "1");
        field.addEventListener("input", function () {
            if (currentId) write(currentId, field.value);
        });
    }

    window.GBAttendantDrafts = {
        swapThread: swapThread,
        thread: thread,
        restore: restore,
        save: save,
        clear: clear,
        draftFor: read,
        bind: bind,
    };

    bind();
})(window);
