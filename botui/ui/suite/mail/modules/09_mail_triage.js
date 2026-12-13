"use strict";

/*
 * Mail triage (#3481, #3466).
 *
 * One-click archive with a real undo: the archive command answers the folder
 * and read state of every message it moved, and this module keeps that
 * snapshot until the undo window closes. Nothing is optimistically removed
 * before the server confirms, so a failed or denied request leaves the inbox
 * untouched. Keyboard triage is deliberately list-first (j/k/e/u/r/a/f) and
 * pauses whenever the focus is in a field or a dialog is open (#3502).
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
    var dialogs = Array.prototype.slice.call(document.querySelectorAll("dialog[open]"));
    return dialogs.length > 0;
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
      var region = document.getElementById("mail-status");
      if (region && region.parentNode) region.parentNode.insertBefore(undo, region.nextSibling);
    }
    undo.textContent = t("mail-archive-undo", "Undo") + " (" + count + ")";
    undo.hidden = false;
    window.setTimeout(function () {
      if (state.undoUntil && Date.now() >= state.undoUntil) clearUndo();
    }, UNDO_MS + 200);
  }

  function clearUndo() {
    var undo = undoButton();
    if (undo) {
      undo.hidden = true;
      undo.textContent = "";
    }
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
        var list = rows();
        var index = -1;
        list.forEach(function (row, position) {
          var id = row.getAttribute("data-thread-id") || row.getAttribute("data-message-id");
          if (id && archivedIds.indexOf(id) >= 0) {
            if (index < 0) index = position;
            if (row.parentNode) row.parentNode.removeChild(row);
          }
        });
        var remaining = rows();
        focusRow(remaining[Math.min(index < 0 ? 0 : index, remaining.length - 1)] || null);
        // #3481 — a failed row keeps its tick: the selection is only cleared
        // for the rows that actually moved.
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

  function clickAction(selector) {
    var button = document.querySelector("#mail-content " + selector);
    if (!button) return false;
    button.click();
    return true;
  }

  function openGuide() {
    var modal = document.getElementById("mail-shortcuts-modal");
    if (modal && modal.showModal) modal.showModal();
  }

  function handleKey(event) {
    if (event.metaKey || event.ctrlKey || event.altKey) return;
    if (isTyping(event.target) || dialogOpen()) return;
    var key = event.key;
    if (key === "j" || key === "ArrowDown") {
      event.preventDefault();
      moveFocus(1);
      return;
    }
    if (key === "k" || key === "ArrowUp") {
      event.preventDefault();
      moveFocus(-1);
      return;
    }
    if (key === "Enter") {
      if (focusedRow()) {
        event.preventDefault();
        openFocused();
      }
      return;
    }
    if (key === "e") {
      event.preventDefault();
      archiveFocused();
      return;
    }
    if (key === "u") {
      event.preventDefault();
      undoArchive();
      return;
    }
    if (key === "r") {
      if (clickAction(".thread-message[open] .thread-msg-action[data-reply-from], .thread-reply-primary")) {
        event.preventDefault();
      }
      return;
    }
    if (key === "a") {
      if (clickAction('.thread-message[open] .thread-msg-action[data-reply-to], .thread-reply [data-reply-to]')) {
        event.preventDefault();
      }
      return;
    }
    if (key === "f") {
      if (clickAction(".thread-message[open] .thread-msg-action[data-forward-from]")) {
        event.preventDefault();
      }
      return;
    }
    if (key === "c") {
      event.preventDefault();
      if (typeof window.openCompose === "function") window.openCompose();
      return;
    }
    if (key === "/") {
      event.preventDefault();
      var search = document.getElementById("email-search");
      if (search) search.focus();
      return;
    }
    if (key === "?") {
      event.preventDefault();
      openGuide();
    }
  }

  /* Swipe: a left drag on a row arms and then runs the same archive path as
   * the keyboard, so the touch action has identical consequences. */
  function bindSwipe(row) {
    var startX = 0;
    var startY = 0;
    var armed = false;
    row.addEventListener("pointerdown", function (event) {
      if (event.pointerType === "mouse") return;
      startX = event.clientX;
      startY = event.clientY;
      armed = false;
    });
    row.addEventListener("pointermove", function (event) {
      if (!startX) return;
      var dx = event.clientX - startX;
      var dy = Math.abs(event.clientY - startY);
      if (dy > 40) return;
      armed = dx < -60;
      row.classList.toggle("mail-swipe-armed", armed);
      row.setAttribute("data-i18n-aria-label", armed ? "mail-swipe-hint" : "");
    });
    row.addEventListener("pointerup", function () {
      if (armed) {
        var id = row.getAttribute("data-thread-id") || row.getAttribute("data-message-id");
        archiveIds(id ? [id] : [], scopeOf(row));
      }
      row.classList.remove("mail-swipe-armed");
      startX = 0;
      startY = 0;
    });
    row.addEventListener("pointercancel", function () {
      row.classList.remove("mail-swipe-armed");
      startX = 0;
      startY = 0;
    });
  }

  function bindRows() {
    rows().forEach(function (row) {
      if (row.dataset.mailTriageBound) return;
      row.dataset.mailTriageBound = "1";
      row.addEventListener("focus", function () {
        rows().forEach(function (other) {
          if (other !== row) other.classList.remove("mail-focused");
        });
        row.classList.add("mail-focused");
      });
      bindSwipe(row);
    });
  }

  /* The reading toolbar and the row hover button are rendered as server
   * hx-post commands. Intercepting them runs the same JSON archive (which
   * returns the undo snapshot) instead of the fragment-only action. */
  function interceptArchive() {
    document.addEventListener("click", function (event) {
      var button = event.target.closest
        ? event.target.closest('#mail-content [hx-post*="/archive"], #mail-list [hx-post*="/archive"]')
        : null;
      if (!button) return;
      var scope = "thread";
      var id = "";
      var view = button.closest(".thread-view");
      if (view) id = view.getAttribute("data-thread-id") || "";
      if (!id) {
        var row = button.closest(".mail-item");
        id = row ? row.getAttribute("data-thread-id") || row.getAttribute("data-message-id") || "" : "";
        if (row) scope = scopeOf(row);
      }
      event.preventDefault();
      event.stopPropagation();
      archiveIds(id ? [id] : selectedIds(), scope);
    }, true);
  }

  function init() {
    bindRows();
    var undo = undoButton();
    if (undo && state.undoUntil && Date.now() > state.undoUntil) clearUndo();
  }

  document.addEventListener("keydown", handleKey);
  interceptArchive();
  document.addEventListener("htmx:afterSwap", function (event) {
    var target = event.detail && event.detail.target;
    if (target && (target.id === "mail-list" || target.id === "mail-content")) init();
    if (target && target.id === "mail-list") bindRows();
  });
  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", init);
  } else {
    init();
  }

  /* Bulk bar Archive (03_bulk_actions.js) delegates here so a batch archive
   * also produces an undo snapshot and reports partial success. */
  window.archiveSelected = function () {
    var ids = selectedIds();
    var row = focusedRow();
    return archiveIds(ids, row ? scopeOf(row) : "thread");
  };

  window.GBMailTriage = {
    state: state,
    archiveIds: archiveIds,
    undoArchive: undoArchive,
    archiveFocused: archiveFocused,
    focusRow: focusRow,
    moveFocus: moveFocus,
    selectedIds: selectedIds,
    rows: rows,
    announce: announce,
    refreshRail: refreshRail,
    reloadList: reloadList,
    currentFolder: currentFolder,
    postJson: postJson,
    t: t,
  };
})(window, document);
