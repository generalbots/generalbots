"use strict";

(function () {
  function T(key, fallback, params) {
    return window.gbT ? window.gbT(key, fallback, params) : fallback;
  }

  function esc(s) {
    return String(s).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
  }

  function collectLocalStorageData() {
    var data = {};
    for (var i = 0; i < localStorage.length; i++) {
      var key = localStorage.key(i);
      if (key && key.indexOf("gb_") === 0 && !isDeniedKey(key)) {
        try { data[key] = localStorage.getItem(key); } catch (e) { window.gbLogError ? gbLogError(e, "collectLocalStorageData") : console.error("collectLocalStorageData", e); }
      }
    }
    return data;
  }

  function collectChatHistory() {
    var sessions = [];
    for (var i = 0; i < localStorage.length; i++) {
      var key = localStorage.key(i);
      if (key && key.indexOf("gb_chat_history_") === 0) {
        try {
          var messages = gbStoreGet(key, null);
          sessions.push({ session_key: key, messages: messages });
        } catch (e) { window.gbLogError ? gbLogError(e, "collectChatHistory") : console.error("collectChatHistory", e); }
      }
    }
    return sessions;
  }

  function collectMemory() {
    if (window.ChatMemory && typeof ChatMemory.loadMemory === "function") {
      return ChatMemory.loadMemory();
    }
    return {};
  }

  function collectSettings() {
    var settings = {};
    var keys = ["gb_theme", "gb_sync_folder", "gb_setup_complete", "gb_setup_user_name", "gb_privacy_settings"];
    keys.forEach(function (k) {
      var val = localStorage.getItem(k);
      if (val !== null) settings[k] = val;
    });
    return settings;
  }

  function exportAllData() {
    var bundle = {
      export_version: 1,
      exported_at: new Date().toISOString(),
      app_version: (window.GBUpdate && GBUpdate.version) || "unknown",
      settings: collectSettings(),
      chat_history: collectChatHistory(),
      chat_memory: collectMemory(),
      local_storage: collectLocalStorageData(),
    };

    var json = JSON.stringify(bundle, null, 2);
    var blob = new Blob([json], { type: "application/json" });
    var url = URL.createObjectURL(blob);
    var a = document.createElement("a");
    a.href = url;
    a.download = "gb-backup-" + new Date().toISOString().split("T")[0] + ".json";
    document.body.appendChild(a);
    a.click();
    document.body.removeChild(a);
    URL.revokeObjectURL(url);

    if (typeof showNotification === "function") {
      showNotification(T("dataexport-exported", "Backup exported successfully"), "success");
    }
  }

  var BUNDLE_VERSION = 1;
  var TOP_LEVEL_KEYS = ["export_version", "exported_at", "app_version", "settings", "chat_history", "chat_memory", "local_storage"];
  var STORAGE_KEY_PATTERN = /^gb[_.-][a-z0-9_.:-]+$/i;
  var DENIED_KEYS = ["gb-access-token", "gb-desktop-local", "gb-auth-token", "management_token"];
  var MAX_VALUE_BYTES = 256 * 1024;
  var MAX_TOTAL_BYTES = 4 * 1024 * 1024;
  var MAX_KEY_LENGTH = 128;

  function isDeniedKey(key) {
    var lower = String(key).toLowerCase();
    if (lower === "__proto__" || lower === "constructor" || lower === "prototype") return true;
    if (DENIED_KEYS.indexOf(lower) !== -1) return true;
    var normalized = lower.replace(/[.:-]/g, "_");
    if (/^(?:gb_user|gb_user_data|gb_local_identity|gb_desktop_local|gb_remember_me|gb_persistent)$/.test(normalized)) return true;
    if (/^gb_(?:chat|user)_memory(?:_|$)/.test(normalized)) return true;
    if (/^gb_(?:minutes_draft|offline_draft|tabs|multichat)(?:_|$)/.test(normalized)) return true;
    return /(?:^|_)(?:token|session|oauth|auth|authorization|credentials?|csrf|password|secret|api_?key)(?:_|$)/.test(normalized);
  }

  function sanitizeBackup(bundle) {
    if (!bundle || typeof bundle !== "object" || Array.isArray(bundle)) {
      throw new Error(T("dataexport-error-not-object", "the file is not a backup object"));
    }
    var version = Number(bundle.export_version);
    if (!Number.isInteger(version) || version < 1 || version > BUNDLE_VERSION) {
      throw new Error(T("dataexport-error-version", "unsupported backup version"));
    }
    var exportedAt = Date.parse(bundle.exported_at);
    if (!Number.isFinite(exportedAt)) {
      throw new Error(T("dataexport-error-date", "the backup has no valid export date"));
    }
    Object.keys(bundle).forEach(function (key) {
      if (TOP_LEVEL_KEYS.indexOf(key) === -1) {
        throw new Error(T("dataexport-error-section", "unexpected section: " + key, { section: key }));
      }
    });

    var accepted = {};
    var rejected = 0;
    var totalBytes = 0;

    function accept(source) {
      if (!source || typeof source !== "object" || Array.isArray(source)) return;
      Object.keys(source).forEach(function (key) {
        var value = source[key];
        if (typeof key !== "string" || key.length > MAX_KEY_LENGTH) { rejected++; return; }
        if (isDeniedKey(key) || !STORAGE_KEY_PATTERN.test(key)) { rejected++; return; }
        if (typeof value !== "string") { rejected++; return; }
        var bytes = key.length + value.length;
        if (bytes > MAX_VALUE_BYTES) { rejected++; return; }
        if (totalBytes + bytes > MAX_TOTAL_BYTES) { rejected++; return; }
        totalBytes += bytes;
        accepted[key] = value;
      });
    }

    accept(bundle.settings);
    accept(bundle.local_storage);
    return { exported_at: bundle.exported_at, values: accepted, rejected: rejected };
  }

  function importBackup() {
    var input = document.createElement("input");
    input.type = "file";
    input.accept = ".json";
    input.style.display = "none";
    input.addEventListener("change", function () {
      var file = input.files && input.files[0];
      if (!file) return;
      if (file.size > MAX_TOTAL_BYTES) {
        if (typeof showNotification === "function") {
          showNotification(T("dataexport-too-large",
            "Backup rejected: the file is larger than 4 MB"), "error");
        }
        return;
      }
      var reader = new FileReader();
      reader.onload = function () {
        try {
          var bundle = JSON.parse(reader.result);
          var clean = sanitizeBackup(bundle);
          applyBackup(clean);
        } catch (e) {
          if (typeof showNotification === "function") {
            showNotification(T("dataexport-invalid", "Invalid backup file: " + e.message,
              { error: e.message }), "error");
          }
        }
      };
      reader.readAsText(file);
      document.body.removeChild(input);
    });
    document.body.appendChild(input);
    input.click();
  }

  function applyBackup(clean) {
    var keys = Object.keys(clean.values);
    if (!keys.length) {
      if (typeof showNotification === "function") {
        showNotification(T("dataexport-nothing",
          "This backup contains no restorable settings"), "error");
      }
      return;
    }
    var when = clean.exported_at || T("dataexport-unknown-date", "unknown date");
    GBModal.confirm(T("dataexport-restore-confirm",
      "This will restore " + keys.length + " setting(s) from the backup of " + when +
      ". Credentials and session tokens are never imported. Continue?",
      { count: keys.length, date: when }), function () {
    var count = 0;
    keys.forEach(function (key) {
      try {
        localStorage.setItem(key, clean.values[key]);
        count++;
      } catch (e) {
      }
    });

    var message = T("dataexport-restored", "Backup restored (" + count + " items).", { count: count });
    if (clean.rejected > 0) {
      message += " " + T("dataexport-rejected", clean.rejected + " entry(ies) rejected by the allowlist.",
        { count: clean.rejected });
    }
    if (typeof showNotification === "function") {
      showNotification(message + " " + T("dataexport-reloading", "Reloading..."), "success");
    }
    setTimeout(function () { window.location.reload(); }, 2000);
    });
  }

  function showExportDialog() {
    var modal = document.getElementById("export-modal");
    if (modal) modal.remove();
    modal = document.createElement("div");
    modal.id = "export-modal";
    modal.style.cssText = "position:fixed;top:0;left:0;width:100%;height:100%;background:var(--id-overlay-heavy);display:flex;align-items:center;justify-content:center;z-index:var(--z-blocker);backdrop-filter:blur(8px);";
    modal.innerHTML = '<div style="background:var(--id-surface-solid);border:1px solid var(--id-line);border-radius:12px;width:90%;max-width:440px;padding:24px;">'
      + '<h3 style="margin:0 0 16px;color:var(--id-ink);">' +
        esc(T("dataexport-title", "Data Export & Backup")) + '</h3>'
      + '<p style="color:var(--id-muted);font-size:14px;margin-bottom:20px;">' +
        esc(T("dataexport-desc", "Export all your data including chat history, memory, drive metadata, and settings as a JSON backup file.")) + '</p>'
      + '<div style="display:flex;flex-direction:column;gap:10px;">'
      + '<button onclick="GBDataExport.exportAll();document.getElementById(\'export-modal\').remove()" style="background:var(--id-accent);border:none;border-radius:8px;color:#fff;padding:12px;cursor:pointer;font-weight:500;font-size:14px;">' +
        esc(T("dataexport-export-all", "Export All Data")) + '</button>'
      + '<button onclick="GBDataExport.importBackup();document.getElementById(\'export-modal\').remove()" style="background:var(--id-fill);border:none;border-radius:8px;color:var(--id-ink);padding:12px;cursor:pointer;font-size:14px;">' +
        esc(T("dataexport-import", "Import Backup")) + '</button>'
      + '<button onclick="document.getElementById(\'export-modal\').remove()" style="background:transparent;border:1px solid var(--id-line);border-radius:8px;color:var(--id-muted);padding:12px;cursor:pointer;font-size:14px;">' +
        esc(T("action-cancel", "Cancel")) + '</button>'
      + '</div></div>';
    modal.addEventListener("click", function (e) { if (e.target === modal) modal.remove(); });
    document.body.appendChild(modal);
  }

  window.GBDataExport = {
    exportAll: exportAllData,
    importBackup: importBackup,
    showDialog: showExportDialog,
    validateBackup: sanitizeBackup,
  };
})();
