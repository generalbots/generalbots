"use strict";

/*
 * Mail archive and undo (#3481).
 *
 * The archive command answers the folder and read state of every message it
 * moved, and this module keeps that snapshot until the undo window closes.
 * Nothing is removed from the list before the server confirms, so a failed,
 * denied or offline request leaves the mailbox untouched. Triage keyboard
 * handling lives in 09b, the touch gesture in 09c; both call this module so
 * every route has identical consequences.
 */
(function (window, document) {
  if (window.GBMailTriage) return;

  var UNDO_MS = 10000;
  var state = {
    lastArchive: null,
    undoUntil: 0,
    statusKind: "",
    categories: [],
    dragIds: null,
  };

  function t(key, fallback, params) {
    var text =
      typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
    if (!params) return text;
    return Object.keys(params).reduce(function (out, name) {
      return out.split("{" + name + "}").join(String(params[name]));
    }, text);
  }

  function announce(message, kind) {
    var region = document.getElementById("mail-status");
    if (region) {
      region.textContent = message || "";
      region.className = "mail-status" + (kind ? " is-" + kind : "");
    }
    state.statusKind = kind || "";
  }

  function rows() {
    return Array.prototype.slice.call(document.querySelectorAll("#mail-list .mail-item"));
  }

  function focusedRow() {
    var active = document.activeElement;
    if (active && active.closest) {
      var row = active.closest("#mail-list .mail-item");
      if (row) return row;
    }
    return document.querySelector("#mail-list .mail-item.mail-focused") || null;
  }

  function focusRow(row) {
    rows().forEach(function (candidate) {
      candidate.classList.remove("mail-focused");
      candidate.removeAttribute("aria-selected");
    });
    if (!row) return;
    row.classList.add("mail-focused");
    row.setAttribute("aria-selected", "true");
    row.focus();
    row.scrollIntoView({ block: "nearest" });
  }

  function moveFocus(delta) {
    var list = rows();
    if (!list.length) return;
    var current = focusedRow();
    var index = current ? list.indexOf(current) : -1;
    var next = list[Math.max(0, Math.min(list.length - 1, index + delta))];
    focusRow(next);
  }

  function selectedIds() {
    if (typeof window.selectedEmails !== "undefined" && window.selectedEmails.size) {
      return Array.from(window.selectedEmails);
    }
    var row = focusedRow();
    if (!row) return [];
    var id = row.getAttribute("data-thread-id") || row.getAttribute("data-message-id");
    return id ? [id] : [];
  }

  function scopeOf(row) {
    if (!row) return "thread";
    if (row.getAttribute("data-message-id") && !row.getAttribute("data-thread-id")) {
      return "message";
    }
    return "thread";
  }

  function isTyping(target) {
    if (!target) return false;
    if (target.isContentEditable) return true;
    var tag = String(target.tagName || "").toLowerCase();
    if (tag === "input" || tag === "textarea" || tag === "select") {
      var type = String(target.getAttribute("type") || "text").toLowerCase();
      return ["checkbox", "radio", "button", "submit", "reset"].indexOf(type) < 0;
    }
    return false;
  }

  function dialogOpen() {
    return document.querySelectorAll("dialog[open]").length > 0;
  }

  function threadId() {
    var view = document.querySelector("#mail-content .thread-view");
    return view ? view.getAttribute("data-thread-id") || "" : "";
  }

  function currentFolder() {
    if (typeof window.currentFolder === "string") return window.currentFolder;
    var active = document.querySelector("#mail-folders .nav-item.active");
    return active ? active.getAttribute("data-folder") || "inbox" : "inbox";
  }

  function refreshRail() {
    var rail = document.getElementById("mail-folders");
    if (rail && window.htmx) {
      var url = "/api/ui/email/folders?folder=" + encodeURIComponent(currentFolder());
      window.htmx.ajax("GET", url, { target: "#mail-folders", swap: "innerHTML" });
    }
  }

  function reloadList(keepFocusIndex) {
    var index = keepFocusIndex == null ? -1 : keepFocusIndex;
    if (!window.htmx) return;
    window.htmx.ajax(
      "GET",
      "/api/ui/email/list?folder=" + encodeURIComponent(currentFolder()),
      { target: "#mail-list", swap: "innerHTML" }
    );
    window.setTimeout(function () {
      if (index >= 0) focusRow(rows()[index] || rows()[0] || null);
    }, 120);
  }

  function postJson(url, payload) {
    var headers = { "Content-Type": "application/json" };
    if (typeof window.mailAuthHeaders === "function") {
      Object.assign(headers, window.mailAuthHeaders(
        typeof window.mailSuiteToken === "function" ? window.mailSuiteToken() : ""
      ));
    }
    return window.mailFetch
      ? window.mailFetch(url, { method: "POST", headers: headers, body: JSON.stringify(payload) })
      : window.fetch(url, {
        method: "POST",
        headers: headers,
        credentials: "same-origin",
        body: JSON.stringify(payload),
      });
  }

  function undoButton() {
    return document.getElementById("mail-undo-btn");
  }

  function clearUndo() {
    var undo = undoButton();
    if (undo) {
      undo.hidden = true;
      undo.textContent = "";
    }
  }

  function showUndo(count) {
    clearUndo();
    var undo = undoButton();
    if (!undo) {
      undo = document.createElement("button");
      undo.type = "button";
      undo.id = "mail-undo-btn";
      undo.className = "mail-undo";
      undo.addEventListener("click", function () {
        undoArchive();
      });
    var anchor = document.getElementById("bulk-actions") || document.getElementById("mail-status");
    if (anchor && anchor.parentNode) {
      // #3680 — Undo sits next to the selection/bulk status row, not at the
      // bottom of the window away from the action it reverses.
      anchor.parentNode.insertBefore(undo, anchor.nextSibling);
    }
    }
    undo.textContent = t("mail-archive-undo", "Undo") + " (" + count + ")";
    undo.hidden = false;
    window.setTimeout(function () {
      if (state.undoUntil && Date.now() >= state.undoUntil) clearUndo();
    }, UNDO_MS + 200);
  }

  function archiveIds(ids, scope) {
    if (!ids.length) {
      announce(t("mail-archive-none-selected", "Select a conversation first."), "warning");
      return Promise.resolve(false);
    }
    if (window.navigator && window.navigator.onLine === false) {
      announce(t("mail-archive-offline", "You are offline. Nothing was archived."), "error");
      return Promise.resolve(false);
    }
    var label = scope === "message"
      ? t("mail-archive-single", "Archive message")
      : t("mail-archive-thread", "Archive conversation");
    announce(label + "…", "busy");
    return postJson("/api/email/bulk/archive", { ids: ids })
      .then(function (response) {
        if (response.status === 401 || response.status === 403) {
          announce(t("mail-archive-denied", "Your session expired. Sign in again to archive mail."), "error");
          return null;
        }
        if (!response.ok) throw new Error("HTTP " + response.status);
        return response.json();
      })
      .then(function (body) {
        if (!body) return false;
        var data = (body && body.data) || {};
        var archived = Array.isArray(data.archived) ? data.archived : [];
        var skipped = Array.isArray(data.skipped) ? data.skipped : [];
        if (!body.success || !archived.length) {
          announce(t("mail-archive-nothing", "Nothing was archived: the selection is no longer in this mailbox."), "warning");
          reloadList();
          return false;
        }
        state.lastArchive = { entries: archived, at: Date.now() };
        state.undoUntil = Date.now() + UNDO_MS;
        var archivedIds = archived.map(function (entry) { return String(entry.id); });
        var index = -1;
        rows().forEach(function (row, position) {
          var id = row.getAttribute("data-thread-id") || row.getAttribute("data-message-id");
          if (id && archivedIds.indexOf(id) >= 0) {
            if (index < 0) index = position;
            if (row.parentNode) row.parentNode.removeChild(row);
          }
        });
        var remaining = rows();
        focusRow(remaining[Math.min(index < 0 ? 0 : index, remaining.length - 1)] || null);
        // A failed row keeps its tick: only the rows that moved are cleared.
        if (typeof window.selectedEmails !== "undefined") {
          window.selectedEmails.clear();
          if (skipped.length) {
            remaining.forEach(function (row) {
              var id = row.getAttribute("data-thread-id") || row.getAttribute("data-message-id");
              if (id && skipped.indexOf(id) >= 0) {
                window.selectedEmails.add(id);
                var box = row.querySelector(".mail-item-checkbox");
                if (box) box.checked = true;
              }
            });
          }
        }
        if (typeof window.updateBulkActions === "function") window.updateBulkActions();
        refreshRail();
        if (skipped.length) {
          announce(t("mail-archive-partial", "Archived {done} of {total}; {failed} were no longer available.", {
            done: archived.length,
            total: archived.length + skipped.length,
            failed: skipped.length,
          }), "warning");
        } else {
          announce(t("mail-archive-done", "Archived. {count} conversations moved.", {
            count: archived.length,
          }), "success");
        }
        showUndo(archived.length);
        return true;
      })
      .catch(function (error) {
        announce(t("mail-archive-error", "The archive could not be completed. Your messages are unchanged."), "error");
        if (window.console) console.warn("[mail] archive failed", error);
        return false;
      });
  }

  function undoArchive() {
    var snapshot = state.lastArchive;
    if (!snapshot || !snapshot.entries.length || Date.now() > state.undoUntil) {
      clearUndo();
      announce(t("mail-undo-expired", "The undo window has closed."), "warning");
      return Promise.resolve(false);
    }
    announce(t("mail-archive-undo-progress", "Restoring…"), "busy");
    return postJson("/api/email/bulk/restore", { entries: snapshot.entries })
      .then(function (response) {
        if (response.status === 401 || response.status === 403) {
          announce(t("mail-archive-denied", "Your session expired. Sign in again to archive mail."), "error");
          return null;
        }
        if (!response.ok) throw new Error("HTTP " + response.status);
        return response.json();
      })
      .then(function (body) {
        if (!body) return false;
        var data = (body && body.data) || {};
        var restored = Number(data.restored || 0);
        if (!body.success || !restored) {
          announce(t("mail-archive-error", "The archive could not be completed. Your messages are unchanged."), "error");
          return false;
        }
        state.lastArchive = null;
        clearUndo();
        reloadList();
        refreshRail();
        announce(t("mail-archive-undone", "Restored {count} messages to their folders.", {
          count: restored,
        }), "success");
        return true;
      })
      .catch(function (error) {
        announce(t("mail-archive-error", "The archive could not be completed. Your messages are unchanged."), "error");
        if (window.console) console.warn("[mail] undo failed", error);
        return false;
      });
  }

  function archiveFocused() {
    var row = focusedRow();
    if (row) {
      var id = row.getAttribute("data-thread-id") || row.getAttribute("data-message-id");
      return archiveIds(id ? [id] : [], scopeOf(row));
    }
    var thread = threadId();
    if (thread) return archiveIds([thread], "thread");
    announce(t("mail-archive-none-selected", "Select a conversation first."), "warning");
    return Promise.resolve(false);
  }

  function openFocused() {
    var row = focusedRow();
    if (row) row.click();
  }

  /* The reading toolbar and the row hover button are server hx-post commands.
   * Intercepting them runs the JSON archive, which returns the undo snapshot,
   * instead of the fragment-only action. */
  function interceptArchive() {
    document.addEventListener("click", function (event) {
      var button = event.target.closest
        ? event.target.closest('#mail-content [hx-post*="/archive"], #mail-list [hx-post*="/archive"]')
        : null;
      if (!button) return;
      var id = "";
      var view = button.closest(".thread-view");
      if (view) id = view.getAttribute("data-thread-id") || "";
      if (!id) {
        var row = button.closest(".mail-item");
        id = row ? row.getAttribute("data-thread-id") || row.getAttribute("data-message-id") || "" : "";
      }
      event.preventDefault();
      event.stopPropagation();
      archiveIds(id ? [id] : selectedIds(), "thread");
    }, true);
  }

  function init() {
    if (typeof state.onRowsBound === "function") state.onRowsBound();
    var undo = undoButton();
    if (undo && state.undoUntil && Date.now() > state.undoUntil) clearUndo();
  }

  interceptArchive();
  document.addEventListener("htmx:afterSwap", function (event) {
    var target = event.detail && event.detail.target;
    if (target && (target.id === "mail-list" || target.id === "mail-content")) init();
  });
  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", init);
  } else {
    init();
  }

  /* Bulk bar Archive (03_bulk_actions.js) delegates here so a batch archive
   * also produces an undo snapshot and reports partial success. */
  window.archiveSelected = function () {
    var row = focusedRow();
    return archiveIds(selectedIds(), row ? scopeOf(row) : "thread");
  };

  window.GBMailTriage = {
    state: state,
    t: t,
    announce: announce,
    rows: rows,
    selectedIds: selectedIds,
    scopeOf: scopeOf,
    focusedRow: focusedRow,
    focusRow: focusRow,
    moveFocus: moveFocus,
    isTyping: isTyping,
    dialogOpen: dialogOpen,
    threadId: threadId,
    currentFolder: currentFolder,
    refreshRail: refreshRail,
    reloadList: reloadList,
    postJson: postJson,
    archiveIds: archiveIds,
    undoArchive: undoArchive,
    archiveFocused: archiveFocused,
    openFocused: openFocused,
  };
})(window, document);
