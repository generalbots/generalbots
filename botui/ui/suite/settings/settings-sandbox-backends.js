"use strict";

// #3100 — sandbox backend selector.
// The card lives in `partials/20_sandbox.html`, which the settings page pulls in
// with `hx-get … hx-trigger="load"`. That request is asynchronous, so this
// script (a plain <script> tag further down the page) runs BEFORE the card
// exists. Initialising only once at parse time left the panel permanently
// empty; every boot event therefore re-tries until the card is present.
(function sandboxBackendsInit() {
  var t = function (key, fallback) {
    return window.gbT ? window.gbT(key, fallback) : fallback;
  };

  function accessToken() {
    var token = "";
    try {
      if (typeof window.getGBAccessToken === "function") {
        token = window.getGBAccessToken() || "";
      }
      if (!token && window.localStorage) {
        token =
          window.localStorage.getItem("gb-access-token") ||
          window.sessionStorage.getItem("gb-access-token") ||
          window.localStorage.getItem("gb_token") ||
          "";
      }
    } catch (err) {
      token = "";
    }
    return token;
  }

  function sessionId() {
    try {
      var id = window.localStorage.getItem("gb-sandbox-session-id") || "";
      if (!id) {
        id = "session-" + Date.now().toString(36);
        window.localStorage.setItem("gb-sandbox-session-id", id);
      }
      return id;
    } catch (err) {
      return "";
    }
  }

  function element(tag, className, text) {
    var node = document.createElement(tag);
    if (className) node.className = className;
    if (text != null) node.textContent = text;
    return node;
  }

  function say(message) {
    var status = document.getElementById("sandbox-backends-status");
    if (status) status.textContent = message;
  }

  function authHeaders() {
    var base = {};
    var token = accessToken();
    if (token) base.Authorization = "Bearer " + token;
    return base;
  }

  function render(host, payload, selection) {
    host.textContent = "";
    host.setAttribute("aria-busy", "false");
    if (!payload || !payload.backends || !payload.backends.length) {
      say(t("settings-sandbox-unavailable", "The backend list is unavailable."));
      return;
    }
    var summary = element("p", "gb-sandbox-default");
    summary.textContent = t("settings-sandbox-default", "Default backend: {backend}")
      .replace("{backend}", String(payload.default || ""));
    host.append(summary);

    var list = element("ul", "gb-sandbox-list");
    list.setAttribute("aria-label", t("settings-sandbox-backends", "Available command backends"));
    payload.backends.forEach(function (entry) {
      var row = element("li", "gb-sandbox-row");
      row.setAttribute("aria-label", [entry.backend || "", entry.isolation || ""].filter(Boolean).join(" — "));
      var label = element("span", "gb-sandbox-name", entry.backend || "");
      var isolation = element("span", "gb-sandbox-isolation", entry.isolation || "");
      var badge = element("span", "gb-sandbox-badge");
      badge.textContent = entry.configured
        ? t("settings-sandbox-configured", "ready")
        : t("settings-sandbox-not-configured", "not configured");
      row.append(label, isolation, badge);
      list.append(row);
    });
    host.append(list);

    var id = sessionId();
    if (!id) return;
    var overrideLabel = element("label", "gb-sandbox-label", t("settings-sandbox-session", "Backend for this session"));
    overrideLabel.setAttribute("for", "gbSandboxSessionSelect");
    var select = element("select", "gb-sandbox-select");
    select.id = "gbSandboxSessionSelect";
    select.setAttribute("aria-describedby", "sandbox-backends-status");
    var auto = element("option", "gb-sandbox-option", t("settings-sandbox-auto", "Follow the agent setting"));
    auto.value = "";
    select.append(auto);
    payload.backends.forEach(function (entry) {
      if (!entry.configured) return;
      var option = element("option", "gb-sandbox-option", entry.backend || "");
      option.value = entry.backend || "";
      select.append(option);
    });
    // `GET /api/sandbox/selection` answers `{layers:{agent,session,run},resolved}`;
    // the stored override is `layers.session`, not `requested.backend`.
    var layers = selection && selection.layers ? selection.layers : {};
    if (layers.session) select.value = String(layers.session);

    var save = element("button", "gb-sandbox-save", t("action-save", "Save"));
    save.type = "button";
    save.addEventListener("click", function () {
      var body = { session_id: id, backend: select.value || null };
      save.disabled = true;
      save.setAttribute("aria-busy", "true");
      host.setAttribute("aria-busy", "true");
      say(t("settings-sandbox-saving", "Saving session backend…"));
      fetch("/api/sandbox/session", {
        method: "PUT",
        credentials: "include",
        headers: Object.assign({ "Content-Type": "application/json" }, authHeaders()),
        body: JSON.stringify(body),
      })
        .then(function (response) {
          if (response.status === 401) throw new Error("unauthorized");
          if (!response.ok) throw new Error(String(response.status));
          say(t("settings-sandbox-saved", "Session backend saved."));
        })
        .catch(function (error) {
          var refused = error && error.message === "unauthorized";
          say(
            t(
              refused ? "settings-sandbox-auth" : "settings-sandbox-save-error",
              refused
                ? "Sign in again to change the sandbox backend."
                : "The session backend could not be saved.",
            ),
          );
        })
        .finally(function () {
          save.disabled = false;
          save.removeAttribute("aria-busy");
          host.setAttribute("aria-busy", "false");
        });
    });
    host.append(overrideLabel, select, save);
  }

  function load(host) {
    host.setAttribute("aria-busy", "true");
    Promise.all([
      fetch("/api/sandbox/backends", { credentials: "include", headers: authHeaders() }).then(function (response) {
        if (!response.ok) throw new Error(String(response.status));
        return response.json();
      }),
      fetch("/api/sandbox/selection?session_id=" + encodeURIComponent(sessionId()), {
        credentials: "include",
        headers: authHeaders(),
      })
        .then(function (response) {
          if (!response.ok) return null;
          return response.json();
        })
        .catch(function () {
          return null;
        }),
    ])
      .then(function (results) {
        var selection = results[1];
        render(host, results[0], selection);
        if (selection && selection.resolved && selection.resolved.backend) {
          say(
            t("settings-sandbox-resolved", "This session runs on {backend}.").replace(
              "{backend}",
              String(selection.resolved.backend),
            ),
          );
        }
      })
      .catch(function (error) {
        host.setAttribute("aria-busy", "false");
        var refused = error && error.message === "401";
        say(
          t(
            refused ? "settings-sandbox-auth" : "settings-sandbox-unavailable",
            refused
              ? "Sign in again to change the sandbox backend."
              : "The backend list is unavailable.",
          ),
        );
      });
  }

  function init() {
    var host = document.getElementById("sandbox-backends-card");
    if (!host || host.dataset.gbSandboxInit === "1") return;
    host.dataset.gbSandboxInit = "1";
    load(host);
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", init, { once: true });
  } else {
    init();
  }
  // The partial arrives after this script ran: retry on every htmx insertion.
  var scope = document.body || document;
  scope.addEventListener("htmx:load", init);
  scope.addEventListener("htmx:afterSwap", init);

  window.GBSandboxBackends = { reload: init };
})();
