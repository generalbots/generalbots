"use strict";
window.GBNotepad = window.GBNotepad || {};
(function (app) {
  var IDX = "gb-notepad-index";
  function userScope() {
    try {
      if (window.GBAuthGuard && typeof window.GBAuthGuard.getUser === "function") {
        var u = window.GBAuthGuard.getUser();
        if (u && u.id) return String(u.id);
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
  function lastKey() { return "gb-notepad-last:" + userScope(); }
  function loadIndex() {
    try { return gbStoreGet(indexKey(), {}); } catch (e) { return {}; }
  }
  function saveIndex(i) {
    try { localStorage.setItem(indexKey(), JSON.stringify(i)); return true; }
    catch (e) { console.error("Notepad save failed:", e); return false; }
  }

  app.init = function () {
    var root = document.getElementById("gb-notepad-root") ||
      (document.currentScript ? document.currentScript.closest(".gb-notepad") : null);
    if (!root || !root.classList || root.dataset.npInit === "1") return;

    var sel = root.querySelector("#gb-notepad-files");
    var ta = root.querySelector("#gb-notepad-text");
    var status = root.querySelector("#gb-notepad-status");
    var newBtn = root.querySelector("#gb-notepad-new");
    var delBtn = root.querySelector("#gb-notepad-del");
    if (!sel || !ta || !status || !newBtn || !delBtn) return;
    root.dataset.npInit = "1";

    function names() { return Object.keys(loadIndex()).sort(); }
    function current() { return sel.value; }
    function renderList(keep) {
      sel.innerHTML = "";
      names().forEach(function (n) {
        var o = document.createElement("option");
        o.value = n; o.textContent = n;
        sel.appendChild(o);
      });
      if (keep && names().indexOf(keep) !== -1) sel.value = keep;
      if (ta.dataset.gbDelta !== "1") {
        ta.value = loadIndex()[sel.value] || "";
      } else {
        persist();
      }
    }
    function t(key, fallback) {
      return window.gbT ? window.gbT(key, fallback) : fallback;
    }
    function mark(dirty) {
      status.textContent = dirty
        ? t("notepad-editing", "Editing…")
        : t("canvas-saved", "Saved");
    }

    function persist() {
      var i = loadIndex();
      if (!current()) return;
      i[current()] = ta.value;
      var ok = saveIndex(i);
      if (!ok) {
        clearTimeout(app._t);
        status.textContent = t("notepad-save-failed", "Not saved — storage full");
        return;
      }
      mark(true);
      clearTimeout(app._t);
      app._t = setTimeout(function () { mark(false); }, 500);
    }

    ta.addEventListener("input", persist);
    ta.addEventListener("change", persist);
    sel.addEventListener("change", function () { ta.value = loadIndex()[current()] || ""; });
    newBtn.addEventListener("click", function () {
      GBModal.prompt(
        t("notepad-new-name", "Note name:"),
        "note-" + new Date().toISOString().slice(0, 10),
        function (name) {
          if (!name) return;
          var i = loadIndex();
          if (i[name] === undefined) {
            i[name] = "";
            if (!saveIndex(i)) {
              status.textContent = t("notepad-save-failed", "Not saved — storage full");
              return;
            }
          }
          renderList(name); mark(false);
        }
      );
    });
    delBtn.addEventListener("click", function () {
      if (!current()) return;
      var note = current();
      GBModal.confirm(t("notepad-delete-confirm", "Delete this note?") + " " + note, function () {
        var i = loadIndex(); delete i[note];
        if (!saveIndex(i)) {
          status.textContent = t("notepad-save-failed", "Not saved — storage full");
          return;
        }
        var next = names()[0] || "";
        renderList(next);
        try { localStorage.setItem(lastKey(), next); } catch (e) { console.error("Notepad save failed:", e); }
      });
    });

    if (!names().length) {
      var i = loadIndex(); i["welcome"] = t("notepad-welcome", "Welcome to Notepad.\nEverything is stored locally per user."); saveIndex(i);
    }
    var last = localStorage.getItem(lastKey());
    if (last && names().indexOf(last) === -1) {
      last = names()[0];
      try { localStorage.setItem(lastKey(), last); } catch (e) { console.error("Notepad save failed:", e); }
    }
    renderList(last || names()[0]);
    sel.addEventListener("change", function () { try { localStorage.setItem(lastKey(), sel.value); } catch (e) { window.gbLogError ? gbLogError(e, "persist") : console.error("persist", e); } });
  };
})(window.GBNotepad);

(function () {
  function boot() { window.GBNotepad.init(); }
  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", boot, { once: true });
  else boot();
})();
