"use strict";

/*
 * Sticky Notes sync feedback (#4660).
 * Server rejections (conflicts, permissions, offline) are reported honestly in
 * the toolbar status region instead of looking like a successful local save.
 */
(function () {
  if (!window.GBNotes) return;

  var timer = null;

  function t(key, fallback, params) {
    var text = typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
    Object.keys(params || {}).forEach(function (name) {
      text = text.split("{" + name + "}").join(String(params[name]));
    });
    return text;
  }

  function node() {
    var host = document.getElementById("notesSyncStatus");
    if (host) return host;
    var toolbar = document.querySelector(".notes-toolbar");
    if (!toolbar || !toolbar.appendChild) return null;
    host = document.createElement("span");
    host.id = "notesSyncStatus";
    host.className = "notes-add-status";
    host.setAttribute("role", "status");
    host.setAttribute("aria-live", "polite");
    host.setAttribute("aria-atomic", "true");
    host.hidden = true;
    toolbar.appendChild(host);
    return host;
  }

  function announce(key, fallback, params) {
    var host = node();
    if (!host) return;
    host.textContent = t(key, fallback, params);
    host.hidden = false;
    clearTimeout(timer);
    timer = setTimeout(function () { host.hidden = true; }, 8000);
  }

  function reportError(err, fallbackKey) {
    if (!err) return;
    if (err.status === 401) {
      announce("notes-sync-auth", "Sign in again to save notes.");
    } else if (err.status === 403) {
      announce("notes-sync-forbidden", "You do not have permission to change this note.");
    } else if (err.status === 404) {
      announce("notes-sync-missing", "This note no longer exists on the server.");
    } else if (err.status === 409) {
      announce("notes-sync-conflict", "This note changed in another window.");
    } else if (err.status === undefined || err.status === 0 || err.status >= 500) {
      announce("notes-sync-offline", "The server could not be reached. Your change is kept and can be retried.");
    } else if (fallbackKey) {
      announce(fallbackKey, "Could not save the change.");
    }
  }

  window.GBNotesSync = {
    announce: announce,
    reportError: reportError,
  };
})();
