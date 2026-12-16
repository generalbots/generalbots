"use strict";

(function () {
  var PRIVACY_KEY = "gb_privacy_settings";
  var LEGACY_TELEMETRY_KEY = "gb_telemetry_opted_in";
  var LEGACY_TELEMETRY_LOG = "gb_telemetry_log";

  var defaults = {
    telemetry_enabled: false,
    save_chat_history: true,
    save_memory: true,
    share_usage_stats: false,
    crash_reports: false,
  };

  function loadSettings() {
    var settings;
    try {
      var saved = gbStoreGet(PRIVACY_KEY, {});
      settings = Object.assign({}, defaults, saved);
    } catch (e) {
      settings = Object.assign({}, defaults);
    }
    settings.telemetry_enabled = false;
    settings.share_usage_stats = false;
    settings.crash_reports = false;
    return settings;
  }

  function saveSettings(settings) {
    var safe = Object.assign({}, settings, {
      telemetry_enabled: false,
      share_usage_stats: false,
      crash_reports: false,
    });
    try { localStorage.setItem(PRIVACY_KEY, JSON.stringify(safe)); } catch (e) { window.gbLogError ? gbLogError(e, "saveSettings") : console.error("saveSettings", e); }
    try {
      localStorage.removeItem(LEGACY_TELEMETRY_KEY);
      localStorage.removeItem(LEGACY_TELEMETRY_LOG);
    } catch (e) { window.gbLogError ? gbLogError(e, "saveSettings") : console.error("saveSettings", e); }
  }

  function isTelemetryEnabled() {
    return false;
  }

  function clearAllUserData() {
    GBModal.confirm(
      "This will permanently delete ALL your local data including chat history, memory, settings, and cached files. This cannot be undone. Continue?",
      clearUserDataNow
    );
  }

  function clearUserDataNow() {
    var keys = [];
    for (var i = 0; i < localStorage.length; i++) {
      var key = localStorage.key(i);
      if (key && key.indexOf("gb_") === 0) keys.push(key);
    }
    keys.forEach(function (k) { localStorage.removeItem(k); });

    try {
      indexedDB.deleteDatabase("gb_drive_offline");
    } catch (e) { window.gbLogError ? gbLogError(e, "clearUserDataNow") : console.error("clearUserDataNow", e); }

    if (typeof showNotification === "function") {
      showNotification("All data cleared. Reloading...", "success");
    }
    setTimeout(function () { window.location.reload(); }, 1500);
  }

  function showPrivacyPanel() {
    var settings = loadSettings();
    var modal = document.getElementById("privacy-modal");
    if (modal) modal.remove();
    modal = document.createElement("div");
    modal.id = "privacy-modal";
    modal.style.cssText = "position:fixed;top:0;left:0;width:100%;height:100%;background:var(--id-overlay-heavy);display:flex;align-items:center;justify-content:center;z-index:var(--z-blocker);backdrop-filter:blur(8px);";

    function toggle(id, label, description, checked) {
      return '<div style="display:flex;justify-content:space-between;align-items:center;padding:12px 0;border-bottom:1px solid var(--id-line-soft);">'
        + '<div><div style="color:var(--id-ink);font-size:14px;">' + label + '</div><div style="color:var(--id-muted);font-size:12px;">' + description + '</div></div>'
        + '<label style="position:relative;display:inline-flex;align-items:center;justify-content:center;flex-shrink:0;width:44px;height:44px;cursor:pointer;">'
        + '<input type="checkbox" id="' + id + '" ' + (checked ? 'checked' : '') + ' style="position:absolute;inset:0;opacity:0;width:44px;height:44px;margin:0;cursor:pointer;">'
        + '<span style="display:block;width:44px;height:24px;background:' + (checked ? 'var(--id-accent)' : 'var(--id-fill)') + ';border-radius:12px;transition:background 0.3s;pointer-events:none;"></span>'
        + '<span style="position:absolute;top:13px;left:' + (checked ? '23px' : '3px') + ';width:18px;height:18px;background:#fff;border-radius:50%;transition:left 0.3s;pointer-events:none;"></span></label>'
        + '</div>';
    }

    modal.innerHTML = '<div style="background:var(--id-surface-solid);border:1px solid var(--id-line);border-radius:12px;width:90%;max-width:500px;max-height:85vh;overflow-y:auto;padding:24px;">'
      + '<div style="display:flex;justify-content:space-between;align-items:center;margin-bottom:20px;"><h3 style="margin:0;color:var(--id-ink);">Privacy &amp; Data</h3><button type="button" onclick="document.getElementById(\'privacy-modal\').remove()" style="background:none;border:none;color:var(--id-muted);font-size:24px;cursor:pointer;min-width:44px;min-height:44px;display:inline-flex;align-items:center;justify-content:center;">×</button></div>'
      + '<div style="background:var(--id-fill);border-radius:8px;padding:16px;margin-bottom:20px;">'
      + '<div style="color:var(--id-ink);font-size:13px;font-weight:600;margin-bottom:8px;">Your data stays local</div>'
      + '<div style="color:var(--id-muted);font-size:12px;line-height:1.5;">Chat history, memory, and settings are stored on your device. This build has no outbound telemetry, analytics, or crash reporting.</div>'
      + '</div>'
      + toggle("priv-history", "Save Chat History", "Keep conversation history locally", settings.save_chat_history)
      + toggle("priv-memory", "Chat Memory", "Remember preferences across conversations", settings.save_memory)
      + '<div style="color:var(--id-muted);font-size:12px;line-height:1.5;padding:12px 0;">Telemetry, usage statistics, and crash reports are permanently disabled and never leave this device.</div>'
      + '<div style="display:flex;gap:10px;margin-top:20px;">'
      + '<button type="button" onclick="GBPrivacy.save()" style="flex:1;min-height:44px;background:var(--id-accent);border:none;border-radius:6px;color:#fff;padding:10px;cursor:pointer;font-weight:500;">Save</button>'
      + '<button type="button" onclick="GBPrivacy.clearAll()" style="min-height:44px;background:var(--id-danger);border:none;border-radius:6px;color:#fff;padding:10px;cursor:pointer;font-size:12px;">Delete All Data</button>'
      + '</div></div>';
    modal.addEventListener("click", function (e) { if (e.target === modal) modal.remove(); });
    document.body.appendChild(modal);

    modal.querySelectorAll("input[type=checkbox]").forEach(function (cb) {
      cb.addEventListener("change", function () {
        var span = this.parentElement.querySelectorAll("span");
        if (span[0]) span[0].style.background = this.checked ? "var(--id-accent)" : "var(--id-fill)";
        if (span[1]) span[1].style.left = this.checked ? "23px" : "3px";
      });
    });
  }

  function saveFromPanel() {
    var settings = {
      telemetry_enabled: false,
      save_chat_history: !!document.getElementById("priv-history") && document.getElementById("priv-history").checked,
      save_memory: !!document.getElementById("priv-memory") && document.getElementById("priv-memory").checked,
      share_usage_stats: false,
      crash_reports: false,
    };
    saveSettings(settings);
    var modal = document.getElementById("privacy-modal");
    if (modal) modal.remove();
    if (typeof showNotification === "function") showNotification("Privacy settings saved", "success");
  }

  window.GBPrivacy = {
    getSettings: loadSettings,
    isTelemetryEnabled: isTelemetryEnabled,
    showPanel: showPrivacyPanel,
    save: saveFromPanel,
    clearAll: clearAllUserData,
  };
})();
