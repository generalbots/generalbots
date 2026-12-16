(function (window) {
  "use strict";

  var STORAGE_KEY = "gb_peer_network_mode";

  var DEFAULT_RELAY = "peer.generalbots.org";

  function renderRelay(host) {
    var resolved = host || DEFAULT_RELAY;
    window.GB_PEER_RELAY = resolved;
    var el = byId("network-relay-host");
    if (el) { el.textContent = resolved; }
  }

  function loadRelay() {
    renderRelay(DEFAULT_RELAY);
    fetch("/api/product", { cache: "no-store" })
      .then(function (response) {
        return response.ok ? response.json() : null;
      })
      .then(function (data) {
        if (data && data.peer && data.peer.relay) {
          renderRelay(String(data.peer.relay));
        }
      })
      .catch(function (err) {
        console.debug("[gb-settings] Network status fetch failed:", err);
      });
  }

  function byId(id) {
    return document.getElementById(id);
  }

  function readMode() {
    try {
      return (window.localStorage && window.localStorage.getItem(STORAGE_KEY)) || "offline";
    } catch (e) {
      return "offline";
    }
  }

  function saveMode(mode) {
    try {
      if (window.localStorage) {
        window.localStorage.setItem(STORAGE_KEY, mode);
      }
    } catch (e) { window.gbLogError ? gbLogError(e, "saveMode") : console.error("saveMode", e); }
  }

  function token() {
    try {
      if (window.GBSecurity && typeof window.GBSecurity.getToken === "function") {
        return window.GBSecurity.getToken() || "";
      }
      if (window.GBSession && typeof window.GBSession.token === "function") {
        return window.GBSession.token() || "";
      }
    } catch (e) { /* shared session unavailable */ }
    return "";
  }

  function postMode(mode) {
    var headers = { "Content-Type": "application/json" };
    var value = token();
    if (value) { headers.Authorization = "Bearer " + value; }
    return fetch("/api/peer/" + (mode === "p2p" ? "enable" : "disable"), {
      method: "POST",
      headers: headers,
      cache: "no-store"
    }).then(function (response) {
      return response.ok ? response.json() : null;
    }).then(function (data) {
      return data && typeof data.enabled === "boolean" ? data.enabled : null;
    }).catch(function () {
      return null;
    });
  }

  function applyMode(chosen) {
    var mode = chosen === "p2p" ? "p2p" : "offline";
    saveMode(mode);
    updateBadge(mode);
    document.dispatchEvent(new CustomEvent("gb-network-mode-changed", { detail: { mode: mode } }));
    return postMode(mode);
  }

  function updateBadge(mode) {
    var badge = byId("network-mode-badge");
    if (!badge) { return; }
    badge.setAttribute("role", "status");
    badge.setAttribute("aria-live", "polite");
    badge.setAttribute("aria-atomic", "true");
    if (mode === "p2p") {
      badge.className = "shared-status shared-status-ready";
      badge.innerHTML = '<span class="shared-status-dot"></span>P2P';
    } else {
      badge.className = "shared-status shared-status-off";
      badge.innerHTML = '<span class="shared-status-dot"></span>Offline';
    }
  }

  function init() {
    var section = byId("network-section");
    if (!section) { return; }

    var select = byId("network-mode-select");
    var applyBtn = byId("network-mode-apply");
    var statusEl = byId("network-mode-status");
    var checkedEl = byId("network-checked");

    if (!select || !applyBtn) { return; }
    if (applyBtn.getAttribute("data-wired") === "1") { return; }
    applyBtn.setAttribute("data-wired", "1");

    var current = readMode();
    select.value = current === "p2p" ? "p2p" : "offline";
    updateBadge(current);

    if (checkedEl) {
      checkedEl.textContent = "Loaded at " + gbFormatTime(new Date());
    }

    applyBtn.addEventListener("click", function () {
      var chosen = select.value === "p2p" ? "p2p" : "offline";
      if (statusEl) {
        statusEl.textContent = "Applying " + chosen + "…";
        statusEl.className = "note";
        statusEl.setAttribute("role", "status");
        statusEl.setAttribute("aria-live", "polite");
        statusEl.setAttribute("aria-atomic", "true");
      }
      applyMode(chosen).then(function (enabled) {
        if (statusEl) {
          if (enabled === null) {
            statusEl.textContent = "Could not reach the server: the mode is " +
              "remembered and applies on the next start.";
            statusEl.className = "note warn";
            statusEl.setAttribute("role", "alert");
            statusEl.setAttribute("aria-live", "assertive");
          } else {
            statusEl.textContent = enabled
              ? "P2P is on: this desktop is reachable and can share links."
              : "Offline: no listeners, no identity, no links — stopped now.";
            statusEl.className = "note ok";
            statusEl.setAttribute("role", "status");
            statusEl.setAttribute("aria-live", "polite");
          }
          statusEl.setAttribute("aria-atomic", "true");
        }
        if (checkedEl) {
          checkedEl.textContent = "Updated at " + gbFormatTime(new Date());
        }
      });
    });
  }

  window.loadNetworkSettings = init;
  window.GBNetworkMode = { read: readMode, apply: applyMode };
  loadRelay();

  document.addEventListener("htmx:load", function () {
    if (byId("network-section")) { init(); }
  });

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", init);
  } else {
    init();
  }
})(window);
