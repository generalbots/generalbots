(function () {
  "use strict";

  var storedProviders = {};

  function byId(id) {
    return document.getElementById(id);
  }

  function esc(value) {
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;");
  }

  function setStatus(text) {
    var node = byId("llm-router-status");
    if (node) node.textContent = text || "";
  }

  function defaultModelText(def) {
    return (def.defaultModels || []).map(function (item) { return item.id; }).join(", ");
  }

  function renderProviders() {
    var root = byId("llm-router-providers");
    if (!root || !globalThis.FreeProviders) return;
    root.innerHTML = globalThis.FreeProviders.list.map(function (def) {
      return (
        '<div class="settings-provider-card" data-llm-provider="' + esc(def.id) + '" ' +
          'style="margin:14px 0;padding:14px;border:1px solid var(--id-line);border-radius:var(--id-radius-sm);background:var(--id-surface-solid)">' +
          '<div class="setting-row">' +
            '<div class="setting-info">' +
              '<div class="setting-label">' + esc(def.label) + '</div>' +
              '<div class="setting-hint">' + esc(def.description) + '</div>' +
            '</div>' +
            '<label class="switch">' +
              '<input type="checkbox" data-llm-enabled="' + esc(def.id) + '" />' +
              '<span class="slider"></span>' +
            '</label>' +
          '</div>' +
          '<div class="form-group" style="margin-top:12px">' +
            '<label class="form-label">' + esc(def.keyLabel || "Credentials") + '</label>' +
            (def.kind === "kiro"
              ? '<textarea class="form-textarea" data-llm-credentials="' + esc(def.id) + '" placeholder="' + esc(def.keyPlaceholder || "") + '"></textarea>'
              : '<input type="password" class="form-input" data-llm-credentials="' + esc(def.id) + '" placeholder="' + esc(def.keyPlaceholder || "") + '" />') +
          '</div>' +
          '<div class="form-group">' +
            '<label class="form-label">Base URL override (optional)</label>' +
            '<input type="text" class="form-input" data-llm-base="' + esc(def.id) + '" placeholder="' + esc(def.baseUrl || "https://.../v1") + '" />' +
          '</div>' +
          '<div class="form-group">' +
            '<label class="form-label">Models override (optional, comma separated)</label>' +
            '<input type="text" class="form-input" data-llm-models="' + esc(def.id) + '" placeholder="' + esc(defaultModelText(def)) + '" />' +
          '</div>' +
        '</div>'
      );
    }).join("");
    root.querySelectorAll("[data-llm-credentials]").forEach(function (el) {
      var id = el.getAttribute("data-llm-credentials");
      var box = root.querySelector('[data-llm-enabled="' + id + '"]');
      if (!box) return;
      var enable = function () {
        if (String(el.value || "").trim()) box.checked = true;
      };
      el.addEventListener("input", enable);
      el.addEventListener("change", enable);
    });
  }

  function describe(status) {
    if (!status) return "Free AI router is not responding.";
    if (!status.enabled) return "Free AI router is disabled. Turn it on and save.";
    if (!status.hasProviders) return "No free AI provider is enabled and configured.";
    if (status.lastError) {
      return (status.connected ? "Connected with warning: " : "Not connected: ") + status.lastError;
    }
    if (status.connected && status.linked) {
      var names = (status.activeProviders || []).join(", ");
      return "Connected" + (status.pairedEmail ? " as " + status.pairedEmail : "") +
        " — " + (names || "free AI router") +
        (status.requests ? " · " + status.requests + " request(s) served" : "") + ".";
    }
    if (status.connected) return "Connected to the server; announcing providers…";
    return "Waiting to connect to the General Bots server…";
  }

  function refreshStatus() {
    try {
      chrome.runtime.sendMessage({ action: "llmRouterStatus" }, function (status) {
        if (chrome.runtime.lastError) return;
        setStatus(describe(status));
      });
    } catch (error) {
      /* extension context closing */
    }
  }

  function fillProviders() {
    if (!globalThis.FreeProviders) return;
    var cleared = storedProviders.__cleared === true;
    globalThis.FreeProviders.list.forEach(function (def) {
      var saved = storedProviders[def.id];
      var cfg = saved && typeof saved === "object" ? saved : {};
      var fallback = !cleared && typeof globalThis.FreeProviders.defaultSelected === "function"
        ? globalThis.FreeProviders.defaultSelected(def)
        : false;
      var enabled = document.querySelector('[data-llm-enabled="' + def.id + '"]');
      if (enabled) enabled.checked = cleared ? false : (saved && typeof saved === "object" ? cfg.enabled === true : fallback);
      var creds = document.querySelector('[data-llm-credentials="' + def.id + '"]');
      if (creds) {
        if (cfg.credentials) {
          creds.placeholder = "Saved — leave blank to keep";
        } else {
          creds.placeholder = def.keyPlaceholder || "";
        }
      }
      var base = document.querySelector('[data-llm-base="' + def.id + '"]');
      if (base) base.value = cfg.baseUrl || "";
      var models = document.querySelector('[data-llm-models="' + def.id + '"]');
      if (models) {
        models.value = Array.isArray(cfg.models) ? cfg.models.join(", ") : (cfg.models || "");
      }
    });
  }

  function load() {
    chrome.storage.sync.get(
      {
        llmRouterEnabled: true,
        llmRouterServerUrl: "",
        authToken: ""
      },
      function (items) {
        var enabled = byId("llm-router-enabled");
        if (enabled) enabled.checked = items.llmRouterEnabled !== false;
        var server = byId("llm-router-server-url");
        if (server) server.value = items.llmRouterServerUrl || "";
        var token = byId("llm-router-token");
        if (token) token.placeholder = items.authToken ? "Saved — leave blank to keep" : "Paste the General Bots session token";
      }
    );
    chrome.storage.local.get(["llmRouterProviders"], function (result) {
      storedProviders = result.llmRouterProviders && typeof result.llmRouterProviders === "object"
        ? result.llmRouterProviders
        : {};
      fillProviders();
    });
    refreshStatus();
  }

  function parseModels(text) {
    return String(text || "").split(/[\n,]+/).map(function (item) {
      return item.trim();
    }).filter(Boolean);
  }

  function saveProviders() {
    if (!globalThis.FreeProviders) return;
    var providers = {};
    globalThis.FreeProviders.list.forEach(function (def) {
      var previous = storedProviders[def.id] || {};
      var enabledBox = document.querySelector('[data-llm-enabled="' + def.id + '"]');
      var credsEl = document.querySelector('[data-llm-credentials="' + def.id + '"]');
      var baseEl = document.querySelector('[data-llm-base="' + def.id + '"]');
      var modelsEl = document.querySelector('[data-llm-models="' + def.id + '"]');
      var credentialsInput = credsEl ? String(credsEl.value || "").trim() : "";
      providers[def.id] = {
        enabled: !!(enabledBox && enabledBox.checked),
        credentials: credentialsInput || previous.credentials || "",
        baseUrl: baseEl ? String(baseEl.value || "").trim() : "",
        models: parseModels(modelsEl ? modelsEl.value : "")
      };
    });

    var enabled = byId("llm-router-enabled");
    var server = byId("llm-router-server-url");
    var token = byId("llm-router-token");
    var syncSettings = {
      llmRouterEnabled: enabled ? enabled.checked : true,
      llmRouterServerUrl: server ? String(server.value || "").trim() : ""
    };
    if (token && String(token.value || "").trim()) {
      syncSettings.authToken = String(token.value).trim();
    }
    chrome.storage.sync.set(syncSettings, function () {
      if (token) token.value = "";
      chrome.runtime.sendMessage(
        { action: "llmRouterSaveProviders", providers: providers },
        function (response) {
          if (!response || !response.success) {
            setStatus("Could not save providers: " + (response && response.error ? response.error : "invalid data"));
            return;
          }
          setStatus("Providers saved. Connecting…");
          chrome.storage.local.get(["llmRouterProviders"], function (result) {
            storedProviders = result.llmRouterProviders || {};
            document.querySelectorAll("[data-llm-credentials]").forEach(function (el) {
              el.value = "";
            });
            fillProviders();
          });
          refreshStatus();
        }
      );
    });
  }

  function pairExtension() {
    var codeEl = byId("llm-router-pairing-code");
    var code = codeEl ? String(codeEl.value || "").trim() : "";
    if (!code) {
      setStatus("Paste the pairing code shown in General Bots Settings → AI accounts.");
      return;
    }
    var serverEl = byId("llm-router-server-url");
    var enabled = byId("llm-router-enabled");
    if (enabled) {
      chrome.storage.sync.set({ llmRouterEnabled: enabled.checked }, function () {});
    }
    var serverUrl = serverEl ? String(serverEl.value || "").trim() : "";
    setStatus("Pairing with General Bots…");
    chrome.runtime.sendMessage(
      { action: "llmRouterPair", code: code, serverUrl: serverUrl },
      function (response) {
        if (!response || !response.success) {
          setStatus("Pairing failed: " + (response && response.error ? response.error : "invalid code"));
          return;
        }
        if (codeEl) codeEl.value = "";
        var token = byId("llm-router-token");
        if (token) token.placeholder = "Paired — extension token saved";
        setStatus("Paired" + (response.email ? " as " + response.email : "") + ". Connecting router…");
        refreshStatus();
      }
    );
  }

  function clearProviders() {
    chrome.runtime.sendMessage({ action: "llmRouterClear" }, function () {
      storedProviders = { __cleared: true };
      if (globalThis.FreeProviders) {
        globalThis.FreeProviders.list.forEach(function (def) {
          var credsEl = document.querySelector('[data-llm-credentials="' + def.id + '"]');
          if (credsEl) {
            credsEl.value = "";
            credsEl.placeholder = def.keyPlaceholder || "";
          }
          var enabled = document.querySelector('[data-llm-enabled="' + def.id + '"]');
          if (enabled) enabled.checked = false;
        });
      }
      setStatus("Providers disconnected.");
    });
  }

  document.addEventListener("DOMContentLoaded", function () {
    renderProviders();
    var pair = byId("btn-llm-pair");
    if (pair) pair.addEventListener("click", pairExtension);
    var save = byId("btn-llm-save");
    if (save) save.addEventListener("click", saveProviders);
    var clear = byId("btn-llm-clear");
    if (clear) clear.addEventListener("click", clearProviders);
    load();
    setInterval(refreshStatus, 2000);
  });
})();
