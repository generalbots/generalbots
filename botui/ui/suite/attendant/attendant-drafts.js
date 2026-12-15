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
 *   - #3978 — every text change bumps a per-thread revision. A confirmed reply
 *     clears only the exact submitted version (thread + revision + text), so
 *     text typed while the reply was in flight survives.
 */

(function (window) {
    var DRAFT_PREFIX = "gb-attendant-draft:";
    var currentId = null;
    var revisions = {};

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

    function revisionFor(id) {
        if (!id) return 0;
        return revisions[id] || 0;
    }

    function write(id, text) {
        var box = store();
        if (!box || !id) return;
        try {
            var next = text ? String(text) : "";
            if (read(id) === next) return;
            if (next) box.setItem(DRAFT_PREFIX + id, next);
            else box.removeItem(DRAFT_PREFIX + id);
            revisions[id] = revisionFor(id) + 1;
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

    // #3978 — what was submitted: the thread, its draft version and the text.
    function snapshot() {
        var field = input();
        return {
            id: currentId,
            revision: revisionFor(currentId),
            text: field ? field.value : currentId ? read(currentId) : "",
        };
    }

    /* #3978 — clear only the submitted version. With a snapshot from another
       thread, drop that thread's draft only when nobody touched it since the
       submit; the visible composer and any newer input are left alone. */
    function clear(expected) {
        var field = input();
        if (expected) {
            if (expected.id !== currentId) {
                if (revisionFor(expected.id) !== expected.revision) return false;
                if (read(expected.id) !== expected.text) return false;
                write(expected.id, "");
                return true;
            }
            if (revisionFor(currentId) !== expected.revision) return false;
            if (field && field.value !== expected.text) return false;
        }
        if (currentId) write(currentId, "");
        if (field) field.value = "";
        return true;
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
        snapshot: snapshot,
        revision: revisionFor,
        draftFor: read,
        bind: bind,
    };

    bind();
})(window);
