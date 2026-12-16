"use strict";
window.GBNotepad = window.GBNotepad || {};
(function (app) {
  var IDX = "gb-notepad-index";
  var LAST = "gb-notepad-last";
  var CARET = "gb-notepad-caret";
  var TRASH = "gb-notepad-trash";
  var TRANSACTION = "gb-notepad-transaction";
  var LAST_DELETED = "gb-notepad-last-deleted";
  var RECOVERY_DAYS = 30;
  var RECOVERY_LIMIT = 50;
  var pending = { index: null, carets: null, scope: null };

  // #3460 — a failed write keeps the newest index in `pending`. That buffer is
  // memory, not storage, so it must never answer for a different signed-in
  // account. Every read checks the scope and drops the buffer on a switch.
  function scopeGuard() {
    var scope = userScope();
    if (pending.scope === null) {
      pending.scope = scope;
      return false;
    }
    if (pending.scope === scope) return false;
    pending.index = null;
    pending.carets = null;
    pending.scope = scope;
    return true;
  }

  function logError(error, where) {
    if (window.gbLogError) window.gbLogError(error, where);
    else if (window.console && console.error) console.error(where, error);
  }

  function userScope() {
    try {
      if (window.GBAuthGuard && typeof window.GBAuthGuard.getUser === "function") {
        var u = window.GBAuthGuard.getUser();
        if (u && u.id) return String(u.id);
      }
      if (window.__GB_SESSION__ && window.__GB_SESSION__.user_id) {
        return String(window.__GB_SESSION__.user_id);
      }
      var raw = localStorage.getItem("gb-user-data");
      if (raw) {
        var data = JSON.parse(raw);
        var id = data && (data.id || data.sub || data.user_id);
        if (id) return String(id);
      }
    } catch (e) {   }
    return "anonymous";
  }

  function indexKey() { return IDX + ":" + userScope(); }
  function lastKey() { return LAST + ":" + userScope(); }
  function caretKey() { return CARET + ":" + userScope(); }
  function recoveryKey(prefix) { return prefix + ":" + userScope(); }

  function readJSON(key, fallback) {
    try {
      if (typeof gbStoreGet === "function") return gbStoreGet(key, fallback);
      var raw = localStorage.getItem(key);
      return raw ? JSON.parse(raw) : fallback;
    } catch (e) { return fallback; }
  }
  function writeJSON(key, value) {
    try { localStorage.setItem(key, JSON.stringify(value)); return true; }
    catch (e) { logError(e, "notepad-save"); return false; }
  }
  function loadIndex() {
    scopeGuard();
    if (pending.index !== null) return pending.index;
    return readJSON(indexKey(), {});
  }
  function saveIndex(i) {
    scopeGuard();
    if (writeJSON(indexKey(), i)) { pending.index = null; return true; }
    pending.index = i;
    return false;
  }
  function loadCarets() {
    scopeGuard();
    if (pending.carets !== null) return pending.carets;
    return readJSON(caretKey(), {});
  }
  function saveCarets(map) {
    scopeGuard();
    if (writeJSON(caretKey(), map)) { pending.carets = null; return true; }
    pending.carets = map;
    return false;
  }

  function now() { return Date.now ? Date.now() : new Date().getTime(); }
  function same(a, b) {
    try { return JSON.stringify(a) === JSON.stringify(b); } catch (e) { return false; }
  }
  function loadTrash() { return readJSON(recoveryKey(TRASH), []); }
  function saveTrash(value) { return writeJSON(recoveryKey(TRASH), value); }
  function removeJSON(key) {
    try { localStorage.removeItem(key); } catch (e) { logError(e, "notepad-remove"); }
  }
  function cleanTrash(value, timestamp) {
    return (Array.isArray(value) ? value : [])
      .filter(function (item) {
        return item && item.id && item.name && typeof item.text === "string" &&
          Number(item.expiresAt || 0) > timestamp;
      })
      .sort(function (a, b) { return Number(b.deletedAt || 0) - Number(a.deletedAt || 0); })
      .filter(function (item) {
        return Number(item.deletedAt || 0) >= timestamp - RECOVERY_DAYS * 24 * 60 * 60 * 1000;
      })
      .slice(0, RECOVERY_LIMIT);
  }
  function recoveryId() { return String(now()) + "-" + Math.random().toString(36).slice(2, 8); }
  function lastDeletedKey() { return recoveryKey(LAST_DELETED); }
  function commitState(nextIndex, nextTrash) {
    var before = { index: loadIndex(), trash: cleanTrash(loadTrash(), now()) };
    var transaction = { version: 1, before: before, after: { index: nextIndex, trash: nextTrash } };
    if (!writeJSON(recoveryKey(TRANSACTION), transaction)) return false;
    if (!writeJSON(indexKey(), nextIndex) || !saveTrash(nextTrash)) {
      var rolledBack = writeJSON(indexKey(), before.index) && saveTrash(before.trash);
      if (rolledBack) removeJSON(recoveryKey(TRANSACTION));
      return false;
    }
    removeJSON(recoveryKey(TRANSACTION));
    return true;
  }
  function recoverTransaction() {
    var transaction = readJSON(recoveryKey(TRANSACTION), null);
    if (!transaction || !transaction.before || !transaction.after ||
        !transaction.after.index || !transaction.after.trash) return;
    var current = loadIndex();
    var target = same(current, transaction.after.index) ? transaction.after : transaction.before;
    if (!writeJSON(indexKey(), target.index) || !saveTrash(target.trash)) return;
    removeJSON(recoveryKey(TRANSACTION));
  }

  /* Notes used to live in one browser-global index. Move that index to the
   * signed-in account once, then remove it so the next account cannot read it. */
  function migrateLegacy(scope) {
    if (!scope || scope === "anonymous") return;
    try {
      if (localStorage.getItem(indexKey()) !== null) return;
      var legacy = localStorage.getItem(IDX);
      if (legacy === null) return;
      localStorage.setItem(indexKey(), legacy);
      localStorage.removeItem(IDX);
      localStorage.removeItem(LAST);
    } catch (e) { logError(e, "notepad-migrate"); }
  }

  function windowIdFor(root) {
    var win = root && root.closest ? root.closest(".window-element, .window-element-glass") : null;
    return win && win.id ? String(win.id).replace(/^window-/, "") : "";
  }

  function appIsActive(root) {
    try {
      if (document.hasFocus && !document.hasFocus()) return false;
    } catch (e) { return false; }
    var wid = windowIdFor(root);
    if (!wid) return true;
    var win = document.getElementById("window-" + wid);
    if (win && win.classList && win.classList.contains("window-focused")) return true;
    var manager = window.WindowManager || (window.__GBWindowManager && window.__GBWindowManager.WindowManager);
    var active = manager && manager.activeWindowId;
    return !!(active && active === wid);
  }

  app.init = function () {
    var root = document.getElementById("gb-notepad-root") ||
      (document.currentScript ? document.currentScript.closest(".gb-notepad") : null);
    if (!root || !root.classList || root.dataset.npInit === "1") return;

    var sel = root.querySelector("#gb-notepad-files");
    var ta = root.querySelector("#gb-notepad-text");
    var status = root.querySelector("#gb-notepad-status");
    var retryBtn = root.querySelector("#gb-notepad-retry");
    var newBtn = root.querySelector("#gb-notepad-new");
    var renameBtn = root.querySelector("#gb-notepad-rename");
    var duplicateBtn = root.querySelector("#gb-notepad-duplicate");
    var delBtn = root.querySelector("#gb-notepad-del");
    if (!sel || !ta || !status || !newBtn || !delBtn) return;
    root.dataset.npInit = "1";
    var saveRevision = 0;
    var saveFailed = false;

    migrateLegacy(userScope());
    recoverTransaction();
    if (pending.scope === null) pending.scope = userScope();
    if (pending.index === null) loadIndex();
    if (pending.carets === null) loadCarets();

    function names() { return Object.keys(loadIndex()).sort(); }
    function current() { return sel.value; }
    function t(key, fallback) {
      return window.gbT ? window.gbT(key, fallback) : fallback;
    }
    function showFailure() {
      saveFailed = true;
      saveRevision += 1;
      clearTimeout(app._t);
      status.textContent = t("notepad-save-failed", "Not saved — storage full");
      if (retryBtn) retryBtn.hidden = false;
    }
    function mark(dirty, revision) {
      if (!dirty && revision !== undefined && (saveFailed || revision !== saveRevision)) return;
      status.textContent = dirty
        ? t("notepad-editing", "Editing…")
        : t("canvas-saved", "Saved");
      if (!dirty && retryBtn) retryBtn.hidden = true;
    }

    function recoveryItems() {
      var raw = loadTrash();
      var clean = cleanTrash(raw, now());
      if (!same(raw, clean)) saveTrash(clean);
      return clean;
    }

    function recoveryRecord(id) {
      return recoveryItems().filter(function (item) { return item.id === id; })[0] || null;
    }

    function rememberDeleted(id) {
      try { localStorage.setItem(lastDeletedKey(), id); } catch (e) { logError(e, "notepad-last-deleted"); }
    }

    function forgetDeleted() {
      try { localStorage.removeItem(lastDeletedKey()); } catch (e) { logError(e, "notepad-last-deleted"); }
    }

    function noteCaret(note) {
      var saved = loadCarets()[note];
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

    function restoreDeleted(id) {
      var record = recoveryRecord(id);
      if (!record) return { ok: false, message: t("notepad-recovery-missing", "That recovery item has expired.") };
      var index = loadIndex();
      var target = Object.prototype.hasOwnProperty.call(index, record.name)
        ? restoredName(record.name, index) : record.name;
      var nextIndex = Object.assign({}, index);
      nextIndex[target] = record.text;
      var nextTrash = recoveryItems().filter(function (item) { return item.id !== id; });
      if (!commitState(nextIndex, nextTrash)) {
        showFailure();
        return { ok: false, message: t("notepad-recovery-save-failed", "The note could not be restored. Try again.") };
      }
      var carets = loadCarets();
      carets[target] = record.caret || { start: 0, end: 0, scrollTop: 0 };
      saveCarets(carets);
      forgetDeleted();
      try { localStorage.setItem(lastKey(), target); } catch (e) { logError(e, "notepad-last"); }
      renderList(target);
      mark(false);
      setTimeout(focusEditor, 0);
      return { ok: true, message: target === record.name
        ? t("notepad-recovery-restored", "Note restored.")
        : t("notepad-recovery-restored-copy", "The original name was in use, so the note was restored as a copy.") };
    }

    function purgeDeleted(id) {
      if (!recoveryRecord(id)) return { ok: false, message: t("notepad-recovery-missing", "That recovery item has expired.") };
      var nextTrash = recoveryItems().filter(function (item) { return item.id !== id; });
      if (!commitState(loadIndex(), nextTrash)) {
        showFailure();
        return { ok: false, message: t("notepad-recovery-save-failed", "The note could not be removed. Try again.") };
      }
      forgetDeleted();
      return { ok: true };
    }

    function deleteNote() {
      var note = current();
      if (!note) return;
      var index = loadIndex();
      if (!Object.prototype.hasOwnProperty.call(index, note)) return;
      var timestamp = now();
      var trash = recoveryItems();
      if (trash.length >= RECOVERY_LIMIT) {
        status.textContent = t("notepad-recovery-full", "Recently deleted is full. Permanently delete an item before deleting another note.");
        return;
      }
      var record = {
        id: recoveryId(), name: note, text: index[note], caret: noteCaret(note),
        deletedAt: timestamp, expiresAt: timestamp + RECOVERY_DAYS * 24 * 60 * 60 * 1000,
      };
      var nextIndex = Object.assign({}, index);
      delete nextIndex[note];
      if (!commitState(nextIndex, trash.concat([record]))) { showFailure(); return; }
      rememberDeleted(record.id);
      renderList("");
      try { localStorage.setItem(lastKey(), ""); } catch (e) { logError(e, "notepad-last"); }
      mark(false);
      if (recovery) recovery.setUndoCandidate(record.id);
      setTimeout(focusEditor, 0);
    }

    // ---- #3540 inline find / replace -----------------------------------
    var finder = window.GBNotepadFind
      ? window.GBNotepadFind.init({
        root: root, ta: ta, status: status, persist: persist, mark: mark, t: t,
        logError: logError, scope: userScope, note: current,
      })
      : null;
    var rewriter = window.GBNotepadRewrite
      ? window.GBNotepadRewrite.init({
        root: root, ta: ta, status: status, t: t, logError: logError,
        scope: userScope, note: current,
      })
      : null;
    var exporter = window.GBNotepadExport
      ? window.GBNotepadExport.init({
        root: root, ta: ta, status: status, t: t, logError: logError,
        scope: userScope, note: current,
      })
      : null;
    var recovery = window.GBNotepadRecovery
      ? window.GBNotepadRecovery.init({
        root: root,
        scope: userScope,
        t: t,
        getItems: recoveryItems,
        formatDate: function (value) {
          try { return new Date(value).toLocaleString(); } catch (e) { return String(value); }
        },
        onRestore: restoreDeleted,
        onPurge: purgeDeleted,
      })
      : null;

    function resetFinder() {
      if (finder) finder.reset();
      if (rewriter) rewriter.reset();
    }

    var displayedNote = "";
    function persistCaret() {
      if (scopeGuard()) return;
      var note = displayedNote;
      if (!note) return;
      var map = loadCarets();
      try {
        map[note] = {
          start: typeof ta.selectionStart === "number" ? ta.selectionStart : 0,
          end: typeof ta.selectionEnd === "number" ? ta.selectionEnd : 0,
          direction: ta.selectionDirection || "none",
          scrollTop: typeof ta.scrollTop === "number" ? ta.scrollTop : 0,
        };
        saveCarets(map);
      } catch (e) { logError(e, "notepad-caret"); }
    }

    function restoreCaret(note) {
      var map = loadCarets();
      var saved = map[note];
      var length = ta.value ? ta.value.length : 0;
      var start = saved && typeof saved.start === "number" ? saved.start : (length ? length : 0);
      var end = saved && typeof saved.end === "number" ? saved.end : start;
      start = Math.max(0, Math.min(length, start));
      end = Math.max(0, Math.min(length, end));
      try {
        if (typeof ta.setSelectionRange === "function") ta.setSelectionRange(start, end, saved && saved.direction || "none");
      } catch (e) { logError(e, "notepad-caret"); }
      if (saved && typeof saved.scrollTop === "number") ta.scrollTop = saved.scrollTop;
    }

    function focusEditor() {
      if (!appIsActive(root)) return;
      try {
        if (typeof ta.focus === "function") ta.focus({ preventScroll: false });
        restoreCaret(current());
      } catch (e) { logError(e, "notepad-focus"); }
    }

    function renderList(keep) {
      var list = loadIndex();
      // Delta application already persisted against its source note. Rebuilding
      // the options must never persist the textarea under a newly selected name.
      var deltaApplied = ta.dataset.gbDelta === "1";
      if (deltaApplied) delete ta.dataset.gbDelta;
      sel.innerHTML = "";
      Object.keys(list).sort().forEach(function (n) {
        var o = document.createElement("option");
        o.value = n; o.textContent = n;
        sel.appendChild(o);
      });
      if (keep && Object.prototype.hasOwnProperty.call(list, keep)) sel.value = keep;
      displayedNote = sel.value;
      ta.value = list[displayedNote] || "";
      restoreCaret(sel.value);
    }

    function persist() {
      if (scopeGuard()) {
        resetFinder();
        renderList(null);
        focusEditor();
        return;
      }
      var i = loadIndex();
      var note = current();
      if (!note) return;
      var revision = ++saveRevision;
      i[note] = ta.value;
      if (!saveIndex(i)) { showFailure(); return; }
      saveFailed = false;
      if (retryBtn) retryBtn.hidden = true;
      persistCaret();
      mark(true);
      clearTimeout(app._t);
      app._t = setTimeout(function () { mark(false, revision); }, 500);
    }

    function retry() {
      if (scopeGuard()) {
        resetFinder();
        renderList(null);
        focusEditor();
        return;
      }
      var revision = ++saveRevision;
      var ok = saveIndex(loadIndex());
      if (ok) {
        saveFailed = false;
        saveCarets(loadCarets());
        try { localStorage.setItem(lastKey(), current()); } catch (e) { logError(e, "notepad-last"); }
        mark(false, revision);
      } else {
        showFailure();
      }
    }

    ta.addEventListener("input", persist);
    ta.addEventListener("change", persist);
    ta.addEventListener("keyup", persistCaret);
    ta.addEventListener("mouseup", persistCaret);
    ta.addEventListener("select", persistCaret);
    ta.addEventListener("blur", persistCaret);

    sel.addEventListener("change", function () {
      persistCaret();
      resetFinder();
      delete ta.dataset.gbDelta;
      displayedNote = current();
      ta.value = loadIndex()[displayedNote] || "";
      restoreCaret(current());
      try { localStorage.setItem(lastKey(), sel.value); } catch (e) { logError(e, "notepad-last"); }
      focusEditor();
      if (rewriter) rewriter.updateSelection();
    });

    newBtn.addEventListener("click", function () {
      if (!window.GBModal || typeof window.GBModal.prompt !== "function") {
        showFailure();
        return;
      }
      window.GBModal.prompt(
        t("notepad-new-name", "Note name:"),
        "note-" + new Date().toISOString().slice(0, 10),
        function (name) {
          if (!name) return;
          var i = loadIndex();
          if (Object.prototype.hasOwnProperty.call(i, name)) {
            status.textContent = t("notepad-name-exists", "A note with this name already exists.");
            if (retryBtn) retryBtn.hidden = true;
            return;
          }
          i[name] = "";
          if (!saveIndex(i)) { showFailure(); renderList(name); setTimeout(focusEditor, 0); return; }
          renderList(name);
          mark(false);
          setTimeout(focusEditor, 0);
        }
      );
    });

    function unusedName(base, index) {
      var candidate = String(base || "").trim() || "note";
      var original = candidate;
      var count = 2;
      while (Object.prototype.hasOwnProperty.call(index, candidate)) {
        candidate = original + " (" + count + ")";
        count += 1;
      }
      return candidate;
    }

    function renameNote() {
      var source = current();
      if (!source || !window.GBModal || typeof window.GBModal.prompt !== "function") return;
      window.GBModal.prompt(t("notepad-rename-name", "New note name:"), source, function (value) {
        if (current() !== source) return;
        var target = String(value || "").trim();
        if (!target || target === source) return;
        var index = loadIndex();
        if (!Object.prototype.hasOwnProperty.call(index, source)) return;
        if (Object.prototype.hasOwnProperty.call(index, target)) {
          status.textContent = t("notepad-name-exists", "A note with this name already exists.");
          return;
        }
        var next = Object.assign({}, index);
        next[target] = ta.value;
        delete next[source];
        if (!saveIndex(next)) { showFailure(); return; }
        var carets = loadCarets();
        if (carets[source]) { carets[target] = carets[source]; delete carets[source]; saveCarets(carets); }
        try { localStorage.setItem(lastKey(), target); } catch (e) { logError(e, "notepad-last"); }
        renderList(target);
        mark(false);
        setTimeout(focusEditor, 0);
      });
    }

    function duplicateNote() {
      var source = current();
      if (!source || !window.GBModal || typeof window.GBModal.prompt !== "function") return;
      var sourceText = ta.value;
      window.GBModal.prompt(t("notepad-duplicate-name", "Copy name:"), unusedName(source, loadIndex()), function (value) {
        if (current() !== source) return;
        var index = loadIndex();
        var target = String(value || "").trim();
        if (!target) return;
        if (Object.prototype.hasOwnProperty.call(index, target)) {
          status.textContent = t("notepad-name-exists", "A note with this name already exists.");
          return;
        }
        index[target] = sourceText;
        if (!saveIndex(index)) { showFailure(); return; }
        var carets = loadCarets();
        if (carets[source]) carets[target] = Object.assign({}, carets[source]);
        saveCarets(carets);
        try { localStorage.setItem(lastKey(), target); } catch (e) { logError(e, "notepad-last"); }
        renderList(target);
        mark(false);
        setTimeout(focusEditor, 0);
      });
    }

    if (renameBtn) renameBtn.addEventListener("click", renameNote);
    if (duplicateBtn) duplicateBtn.addEventListener("click", duplicateNote);

    delBtn.addEventListener("click", function () {
      if (!current()) return;
      if (!window.GBModal || typeof window.GBModal.confirm !== "function") {
        showFailure();
        return;
      }
      var note = current();
      window.GBModal.confirm(t("notepad-delete-confirm", "Delete this note?") + " " + note, deleteNote);
    });

    if (retryBtn) {
      retryBtn.addEventListener("click", retry);
      retryBtn.hidden = pending.index === null;
    }

    if (!names().length) {
      var i = loadIndex();
      i["welcome"] = t("notepad-welcome", "Welcome to Notepad.\nEverything is stored locally per user.");
      if (!saveIndex(i)) showFailure();
    }
    var last = null;
    try { last = localStorage.getItem(lastKey()); } catch (e) { logError(e, "notepad-last"); }
    if (!last || names().indexOf(last) === -1) {
      last = names()[0] || "";
      try { localStorage.setItem(lastKey(), last); } catch (e) { logError(e, "notepad-last"); }
    }
    renderList(last);
    focusEditor();
    setTimeout(focusEditor, 0);
    var lastDeleted = null;
    try { lastDeleted = localStorage.getItem(lastDeletedKey()); } catch (e) { logError(e, "notepad-last-deleted"); }
    if (recovery && lastDeleted && recoveryRecord(lastDeleted)) recovery.setUndoCandidate(lastDeleted);

    app._focus = function (id) {
      var wid = windowIdFor(root);
      if (id && wid && id !== wid) return;
      focusEditor();
    };
    if (!app._focusHooked) {
      app._focusHooked = true;
      document.addEventListener("gb-window-focus", function (e) {
        var detail = (e && e.detail) || {};
        if (typeof app._focus === "function") setTimeout(function () { app._focus(detail.id || ""); }, 0);
      });
      // Another tab can sign in as a different account while this window stays
      // open. Re-read the scope before the user types over the old draft.
      if (typeof window.addEventListener === "function") {
        window.addEventListener("storage", function (e) {
          var key = e && e.key;
          if (key !== "gb-user-data" && key !== "gb-local-identity") return;
          if (scopeGuard()) {
            resetFinder();
            if (exporter) exporter.reset();
            renderList(null);
            if (recovery) recovery.clearUndo();
            focusEditor();
          }
        });
      }
    }
  };
})(window.GBNotepad);

(function () {
  function boot() { window.GBNotepad.init(); }
  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", boot, { once: true });
  else boot();
})();
