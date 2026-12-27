"use strict";
(function (window) {
  "use strict";
  var NS = window.GBEvents;
  if (!NS || !NS.contract) return;
  var contract = NS.contract;

  function tr(key, fallback, params) {
    return contract.tr(key, fallback, params);
  }

  function renderCatalog() {
    var list = document.getElementById("events-catalog");
    if (!list) return;
    list.textContent = "";
    var examplePayload = tr("events-catalog-example-payload",
      "evt_01J8Z3KQ2M · doc_456 · metadata only (no body)");
    contract.EVENT_NAMES.forEach(function (name) {
      var item = document.createElement("li");
      var label = document.createElement("code");
      label.textContent = name;
      var example = document.createElement("span");
      example.textContent = tr("events-catalog-example",
        "Example: {example}", { example: examplePayload });
      item.appendChild(label);
      item.appendChild(example);
      list.appendChild(item);
    });
  }

  function renderVersion() {
    var el = document.getElementById("events-schema-version");
    if (el) {
      el.textContent = tr("events-schema-version", "schema v{version}",
        { version: contract.SCHEMA_VERSION });
    }
  }

  function markSource(source) {
    var app = document.getElementById("events-app");
    if (app) app.dataset.source = source;
  }

  function renderCounts() {
    var receipt = document.getElementById("events-delivery-count");
    if (receipt && NS.delivery) {
      if (NS.admin && typeof NS.admin.updateReceipt === "function") {
        NS.admin.updateReceipt();
      } else {
        var outcome = NS.delivery.lastOutcome;
        receipt.textContent = outcome
          ? tr("events-delivery-receipt", "Server receipt recorded for {key}", { key: outcome.key })
          : "";
      }
    }
    var poll = document.getElementById("events-poll-count");
    if (poll && NS.queue) {
      poll.textContent = tr("events-poll-label", "Polls: {count} (event-driven)",
        { count: NS.queue.pollCount });
    }
  }

  function bindApp() {
    if (NS.admin) { NS.admin.bind(); }
    if (NS.automation) NS.automation.init();
    if (NS.stream) NS.stream.init();
    renderCatalog();
    renderVersion();
    renderCounts();
  }

  // #3363 — role resolution used to call window.GBAuth.isAdmin() unguarded.
  // That helper is absent on most surfaces, so the whole app aborted with a
  // TypeError before binding anything. Resolve the role defensively and treat
  // a missing helper as "not an administrator" (denied, not simulated).
  function isAdmin() {
    try {
      if (window.AuthService && typeof window.AuthService.isAdmin === "function") {
        return !!window.AuthService.isAdmin();
      }
      if (window.GBAuth && typeof window.GBAuth.isAdmin === "function") {
        return !!window.GBAuth.isAdmin();
      }
    } catch (error) {
      console.warn("Events: role lookup failed", error);
    }
    return document.body.classList.contains("is-admin");
  }

  function resolveAdmin(onResult) {
    if (isAdmin()) {
      onResult(true, null);
      return;
    }
    if (typeof fetch !== "function") {
      onResult(false, 0);
      return;
    }
    fetch("/api/auth/me", { credentials: "same-origin", cache: "no-store" }).then(function (response) {
      if (!response.ok) {
        onResult(false, response.status);
        return null;
      }
      return response.json().then(function (user) {
        var roles = user && Array.isArray(user.roles) ? user.roles : [];
        var admin = roles.some(function (role) {
          return typeof role === "string" && /^(admin|super_admin|superadmin)$/i.test(role);
        });
        if (admin) document.body.classList.add("is-admin");
        onResult(admin, admin ? null : 403);
      });
    }).catch(function () {
      onResult(false, 0);
    });
  }

  function deniedReason(error) {
    var status = error && error.status;
    if (status === 401 || status === 403) return "denied";
    return "unavailable";
  }

  function setReplayState(state, message) {
    markSource(state);
    NS.admin.setState(state, message, init);
    if (NS.automation && typeof NS.automation.setMode === "function") {
      NS.automation.setMode(state === "ready" ? "loading" : state);
    }
  }

  function useLive(letters) {
    NS.delivery = new NS.api.ApiDelivery();
    if (typeof NS.delivery.adopt === "function") {
      NS.delivery.adopt(letters || []);
    } else {
      NS.delivery.cache = letters || [];
      if (NS.delivery.cache.length) {
        NS.delivery.lastKey = NS.delivery.cache[0].idempotency_key;
      }
    }
    if (NS.queue && typeof NS.queue.close === "function") NS.queue.close();
    NS.queue = new NS.api.ApiQueue();
    NS.queue.onStatus = function (status) {
      if (NS.automation && typeof NS.automation.setQueueStatus === "function") {
        NS.automation.setQueueStatus(status);
      }
    };
    setReplayState("ready", "");
    if (NS.automation && typeof NS.automation.resubscribe === "function") {
      NS.automation.resubscribe();
    }
    renderCounts();
    if (NS.stream) NS.stream.render();
  }

  function loadLetters() {
    setReplayState("loading", "");
    NS.api.list().then(function (letters) {
      useLive(letters);
    }).catch(function (error) {
      var state = deniedReason(error);
      setReplayState(state, state === "denied"
        ? tr("events-state-denied", "Replay requires an administrator account. Nothing can be delivered from here.")
        : tr("events-state-unavailable", "The events service is unavailable. Replay stays disabled until it returns."));
    });
  }

  function init() {
    if (!document.getElementById("events-app")) return;
    // The automation panel needs a queue before it binds; the live API replaces
    // it later (useLive). The replay table never borrows data from it.
    if (!NS.delivery) {
      NS.delivery = NS.api && typeof NS.api.ApiDelivery === "function"
        ? new NS.api.ApiDelivery()
        : new contract.DeliveryEngine();
    }
    if (!NS.queue) NS.queue = new contract.NativeQueue();
    if (NS.automation && typeof NS.automation.setMode === "function") {
      NS.automation.setMode("loading");
    }
    bindApp();
    if (!NS.api || typeof NS.api.list !== "function") {
      setReplayState("unavailable", tr("events-state-unavailable",
        "The events service is unavailable. Replay stays disabled until it returns."));
      return;
    }
    resolveAdmin(function (admin, status) {
      if (!admin) {
        if (status === 401 || status === 403) {
          setReplayState("denied", tr("events-state-denied",
            "Replay requires an administrator account. Nothing can be delivered from here."));
        } else {
          setReplayState("unavailable", tr("events-state-unavailable",
            "The events service is unavailable. Replay stays disabled until it returns."));
        }
        return;
      }
      // #3475 — the unfiltered stream is the administrator inspector. Open it
      // only after the role check; the service enforces the same rule.
      if (NS.stream && typeof NS.stream.start === "function") NS.stream.start();
      loadLetters();
    });
  }

  window.addEventListener("gb:auth:login", function () {
    if (!document.getElementById("events-app")) return;
    if (NS.stream && typeof NS.stream.stop === "function") NS.stream.stop();
    init();
  });

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", init, { once: true });
  } else {
    init();
  }
})(window);
