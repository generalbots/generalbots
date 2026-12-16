"use strict";
window.GBNotepadRecovery = window.GBNotepadRecovery || {};
(function (api) {
  api.init = function (options) {
    options = options || {};
    var root = options.root;
    if (!root || !root.querySelector) return null;
    var panel = root.querySelector("#gb-notepad-recovery-panel");
    var list = root.querySelector("#gb-notepad-recovery-list");
    var open = root.querySelector("#gb-notepad-recovery-open");
    var close = root.querySelector("#gb-notepad-recovery-close");
    var undo = root.querySelector("#gb-notepad-undo");
    var status = root.querySelector("#gb-notepad-recovery-status");
    if (!panel || !list || !open || !close || !undo || !status) return null;

    var lastFocus = null;
    var undoId = null;
    var t = options.t || function (key, fallback) { return fallback || key; };
    var RECOVERY_DAYS = 30;
    var RECOVERY_LIMIT = 50;

    function scope() { return typeof options.scope === "function" ? options.scope() : "anonymous"; }
    function key(prefix) { return prefix + ":" + scope(); }
    function readJSON(storageKey, fallback) {
      try {
        var raw = localStorage.getItem(storageKey);
        return raw ? JSON.parse(raw) : fallback;
      } catch (e) { return fallback; }
    }
    function writeJSON(storageKey, value) {
      try { localStorage.setItem(storageKey, JSON.stringify(value)); return true; }
      catch (e) {
        if (typeof options.logError === "function") options.logError(e, "notepad-recovery-save");
        return false;
      }
    }
    function removeKey(storageKey) {
      try { localStorage.removeItem(storageKey); } catch (e) {
        if (typeof options.logError === "function") options.logError(e, "notepad-recovery-remove");
      }
    }
    function now() { return Date.now ? Date.now() : new Date().getTime(); }
    function same(a, b) {
      try { return JSON.stringify(a) === JSON.stringify(b); } catch (e) { return false; }
    }
    function clean(value, timestamp) {
      return (Array.isArray(value) ? value : [])
        .filter(function (item) {
          return item && item.id && item.name && typeof item.text === "string" &&
            Number(item.expiresAt || 0) > timestamp;
        })
        .sort(function (a, b) { return Number(b.deletedAt || 0) - Number(a.deletedAt || 0); })
        .filter(function (item) {
          return Number(item.deletedAt || 0) >= timestamp - RECOVERY_DAYS * 24 * 60 * 60 * 1000;
        });
    }
    function recoveryItems() {
      var raw = readJSON(key("gb-notepad-trash"), []);
      var value = clean(raw, now());
      if (!same(raw, value)) writeJSON(key("gb-notepad-trash"), value);
      return value;
    }
    function clearTransaction() { removeKey(key("gb-notepad-transaction")); }
    function recoverTransaction() {
      var tx = readJSON(key("gb-notepad-transaction"), null);
      if (!tx || !tx.before || !tx.after || !tx.after.index || !tx.after.trash) return;
      var currentIndex = options.getIndex();
      var target = same(currentIndex, tx.after.index) ? tx.after : tx.before;
      if (!writeJSON(key("gb-notepad-index"), target.index)) return;
      if (!writeJSON(key("gb-notepad-trash"), target.trash)) return;
      clearTransaction();
    }
    function commitState(nextIndex, nextTrash) {
      var before = { index: options.getIndex(), trash: recoveryItems() };
      var tx = { version: 1, before: before, after: { index: nextIndex, trash: nextTrash } };
      if (!writeJSON(key("gb-notepad-transaction"), tx)) return false;
      if (!writeJSON(key("gb-notepad-index"), nextIndex) || !writeJSON(key("gb-notepad-trash"), nextTrash)) {
        var rolledBack = writeJSON(key("gb-notepad-index"), before.index) &&
          writeJSON(key("gb-notepad-trash"), before.trash);
        if (rolledBack) clearTransaction();
        return false;
      }
      clearTransaction();
      return true;
    }
    var idCounter = 0;
    function newId() {
      idCounter += 1;
      return String(now()) + "-" + String(idCounter);
    }
    function noteCaret(note) {
      var map = options.getCarets();
      var saved = map && map[note];
      return saved ? {
        start: Number(saved.start) || 0,
        end: Number(saved.end) || 0,
        scrollTop: Number(saved.scrollTop) || 0,
      } : { start: 0, end: 0, scrollTop: 0 };
    }
    function restoredName(name, index) {
      var suffix = t("notepad-recovery-restored-suffix", " (restored)");
      var candidate = name + suffix;
      var count = 2;
      while (Object.prototype.hasOwnProperty.call(index, candidate)) {
        candidate = name + suffix + " " + count;
        count += 1;
      }
      return candidate;
    }
    function rememberDeleted(id) { writeJSON(key("gb-notepad-last-deleted"), id); }
    function forgetDeleted() { removeKey(key("gb-notepad-last-deleted")); }
    function fail(message) {
      if (typeof options.showFailure === "function") options.showFailure();
      return { ok: false, message: message };
    }
    function restoreRecord(id) {
      var record = recoveryItems().filter(function (item) { return item.id === id; })[0];
      if (!record) return fail(t("notepad-recovery-missing", "That recovery item has expired."));
      var index = options.getIndex();
      var target = Object.prototype.hasOwnProperty.call(index, record.name)
        ? restoredName(record.name, index) : record.name;
      var nextIndex = Object.assign({}, index);
      nextIndex[target] = record.text;
      var nextTrash = recoveryItems().filter(function (item) { return item.id !== id; });
      if (!commitState(nextIndex, nextTrash)) {
        return fail(t("notepad-recovery-save-failed", "The note could not be restored. Try again."));
      }
      var carets = options.getCarets();
      carets[target] = record.caret || { start: 0, end: 0, scrollTop: 0 };
      options.saveCarets(carets);
      forgetDeleted();
      if (typeof options.saveLast === "function") options.saveLast(target);
      if (typeof options.renderList === "function") options.renderList(target);
      if (typeof options.mark === "function") options.mark(false);
      if (typeof options.focusEditor === "function") setTimeout(options.focusEditor, 0);
      return { ok: true, message: target === record.name
        ? t("notepad-recovery-restored", "Note restored.")
        : t("notepad-recovery-restored-copy", "The original name was in use, so the note was restored as a copy.") };
    }
    function purgeRecord(id) {
      if (!recoveryItems().some(function (item) { return item.id === id; })) {
        return fail(t("notepad-recovery-missing", "That recovery item has expired."));
      }
      var nextTrash = recoveryItems().filter(function (item) { return item.id !== id; });
      if (!commitState(options.getIndex(), nextTrash)) {
        return fail(t("notepad-recovery-save-failed", "The note could not be removed. Try again."));
      }
      forgetDeleted();
      return { ok: true };
    }
    function removeActive(note) {
      var index = options.getIndex();
      if (!note || !Object.prototype.hasOwnProperty.call(index, note)) return { ok: false };
      var trash = recoveryItems();
      if (trash.length >= RECOVERY_LIMIT) {
        return fail(t("notepad-recovery-full", "Recently deleted is full. Permanently delete an item before deleting another note."));
      }
      var timestamp = now();
      var record = {
        id: newId(), name: note, text: index[note], caret: noteCaret(note),
        deletedAt: timestamp, expiresAt: timestamp + RECOVERY_DAYS * 24 * 60 * 60 * 1000,
      };
      var nextIndex = Object.assign({}, index);
      delete nextIndex[note];
      if (!commitState(nextIndex, trash.concat([record]))) {
        return fail(t("notepad-recovery-save-failed", "The note could not be removed. Try again."));
      }
      rememberDeleted(record.id);
      if (typeof options.renderList === "function") options.renderList("");
      if (typeof options.saveLast === "function") options.saveLast("");
      if (typeof options.mark === "function") options.mark(false);
      undoId = record.id;
      if (typeof options.focusEditor === "function") setTimeout(options.focusEditor, 0);
      render();
      return { ok: true };
    }

    function announce(message) {
      status.textContent = message || "";
    }

    function items() {
      return recoveryItems();
    }

    function formatDate(value) {
      if (typeof options.formatDate === "function") return options.formatDate(value);
      try { return new Date(value).toLocaleString(); } catch (e) { return String(value); }
    }

    function recordById(id) {
      return items().filter(function (item) { return item && item.id === id; })[0] || null;
    }

    function button(label, action, id, disabled) {
      var result = document.createElement("button");
      result.type = "button";
      result.className = "gb-notepad-btn";
      result.textContent = label;
      result.dataset.recoveryAction = action;
      result.dataset.recoveryId = id;
      if (disabled) result.disabled = true;
      return result;
    }

    function render() {
      var entries = items().slice().sort(function (a, b) {
        return Number(b.deletedAt || 0) - Number(a.deletedAt || 0);
      });
      list.innerHTML = "";
      if (!entries.length) {
        var empty = document.createElement("li");
        empty.className = "gb-notepad-recovery-empty";
        empty.textContent = t("notepad-recovery-empty", "No recently deleted notes.");
        list.appendChild(empty);
      }
      entries.forEach(function (item) {
        var row = document.createElement("li");
        row.className = "gb-notepad-recovery-item";
        var heading = document.createElement("div");
        heading.className = "gb-notepad-recovery-item-head";
        var name = document.createElement("strong");
        name.className = "gb-notepad-recovery-name";
        name.textContent = item.name;
        heading.appendChild(name);
        var meta = document.createElement("span");
        meta.className = "gb-notepad-recovery-meta";
        meta.textContent = t("notepad-recovery-deleted", "Deleted") + " " + formatDate(item.deletedAt) +
          " · " + t("notepad-recovery-expires", "Expires") + " " + formatDate(item.expiresAt);
        heading.appendChild(meta);
        row.appendChild(heading);
        var actions = document.createElement("div");
        actions.className = "gb-notepad-recovery-actions";
        actions.appendChild(button(t("notepad-recovery-restore", "Restore"), "restore", item.id));
        actions.appendChild(button(t("notepad-recovery-delete-forever", "Delete forever"), "purge", item.id));
        row.appendChild(actions);
        list.appendChild(row);
      });
      if (undoId && recordById(undoId)) {
        undo.hidden = false;
        undo.dataset.recoveryId = undoId;
      } else {
        undoId = null;
        undo.hidden = true;
        delete undo.dataset.recoveryId;
      }
    }

    function openPanel() {
      lastFocus = document.activeElement;
      panel.hidden = false;
      render();
      close.focus();
    }

    function closePanel() {
      panel.hidden = true;
      if (lastFocus && typeof lastFocus.focus === "function") lastFocus.focus();
      lastFocus = null;
    }

    function resultMessage(result, fallback) {
      if (result && result.message) return result.message;
      return fallback;
    }

    function run(action, id) {
      var callback = action === "restore" ? options.onRestore : options.onPurge;
      if (typeof callback !== "function") return;
      var result = callback(id);
      if (result && result.ok === false) {
        announce(resultMessage(result, t("notepad-recovery-failed", "Recovery could not be completed.")));
        return;
      }
      if (action === "restore" || action === "purge") {
        if (id === undoId) undoId = null;
        announce(resultMessage(result, action === "restore"
          ? t("notepad-recovery-restored", "Note restored.")
          : t("notepad-recovery-purged", "Note permanently deleted.")));
        render();
      }
    }

    recoverTransaction();
    open.addEventListener("click", openPanel);
    close.addEventListener("click", closePanel);
    undo.addEventListener("click", function () {
      if (undoId) run("restore", undoId);
    });
    list.addEventListener("click", function (event) {
      var target = event && event.target;
      if (!target || !target.dataset) return;
      var action = target.dataset.recoveryAction;
      var id = target.dataset.recoveryId;
      if (!action || !id) return;
      if (action === "purge" && window.GBModal && typeof window.GBModal.confirm === "function") {
        window.GBModal.confirm(t("notepad-recovery-delete-confirm", "Delete this note permanently?"), function () {
          run(action, id);
        });
        return;
      }
      run(action, id);
    });
    panel.addEventListener("keydown", function (event) {
      if (event && event.key === "Escape") {
        event.preventDefault();
        closePanel();
      }
    });

    return {
      render: render,
      open: openPanel,
      setUndoCandidate: function (id) {
        undoId = id || null;
        render();
      },
      remove: removeActive,
      refresh: function () {
        recoverTransaction();
        render();
      },
      lastDeleted: function () {
        var id = readJSON(key("gb-notepad-last-deleted"), null);
        return id && recordById(id) ? id : null;
      },
      clearUndo: function () {
        undoId = null;
        render();
      },
      announce: announce,
    };
  };
})(window.GBNotepadRecovery);
