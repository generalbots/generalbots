"use strict";


(function sandboxBackendsInit() {
  var host = document.getElementById("sandbox-backends-card");
  if (!host) return;

  var t = function (key, fallback) {
    return window.gbT ? window.gbT(key, fallback) : fallback;
  };

  var token = "";
  try {
    if (typeof window.getGBAccessToken === "function") {
      token = window.getGBAccessToken() || "";
    }
    if (!token) {
      token = window.localStorage.getItem("gb-access-token") || window.localStorage.getItem("gb_token") || "";
    }
  } catch (err) {
    token = "";
  }

  var headers = function () {
    var base = {};
    if (token) base.Authorization = "Bearer " + token;
    return base;
  };

  var sessionId = "";
  try {
    sessionId = window.localStorage.getItem("gb-sandbox-session-id") || "";
    if (!sessionId) {
      sessionId = "session-" + Date.now().toString(36);
      window.localStorage.setItem("gb-sandbox-session-id", sessionId);
    }
  } catch (err) {
    sessionId = "";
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

  function render(payload, selection) {
    host.textContent = "";
    host.setAttribute("aria-busy", "false");
    if (!payload || !payload.backends) {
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

    if (!sessionId) return;
    var overrideLabel = element("label", "gb-sandbox-label", t("settings-sandbox-session", "Backend for this session"));
    overrideLabel.setAttribute("for", "gbSandboxSessionSelect");
    var select = element("select", "gb-sandbox-select");
    select.id = "gbSandboxSessionSelect";
    select.setAttribute("aria-describedby", "sandbox-backends-status");
    var auto = element("option", "gb-sandbox-option", t("settings-sandbox-auto", "Follow the agent setting"));
    auto.value = "";
    select.append(auto);
    payload.backends.forEach(function (entry) {
      var option = element("option", "gb-sandbox-option", entry.backend || "");
      option.value = entry.backend || "";
      select.append(option);
    });
    if (selection && selection.requested && selection.requested.backend) {
      select.value = String(selection.requested.backend);
    }
    var save = element("button", "gb-sandbox-save", t("action-save", "Save"));
    save.type = "button";
    save.addEventListener("click", function () {
      var body = { session_id: sessionId, backend: select.value || null };
      save.disabled = true;
      save.setAttribute("aria-busy", "true");
      host.setAttribute("aria-busy", "true");
      say(t("settings-sandbox-saving", "Saving session backend…"));
      fetch("/api/sandbox/session", {
        method: "PUT",
        credentials: "include",
        headers: headers(),
        body: JSON.stringify(body),
      })
        .then(function (response) {
          if (!response.ok) throw new Error(String(response.status));
          say(t("settings-sandbox-saved", "Session backend saved."));
        })
        .catch(function () {
          say(t("settings-sandbox-save-error", "The session backend could not be saved."));
        })
        .finally(function () {
          save.disabled = false;
          save.removeAttribute("aria-busy");
          host.setAttribute("aria-busy", "false");
        });
    });
    host.append(overrideLabel, select, save);
  }

  Promise.all([
    fetch("/api/sandbox/backends", { credentials: "include", headers: headers() })
      .then(function (response) {
        if (!response.ok) throw new Error(String(response.status));
        return response.json();
      }),
    fetch("/api/sandbox/selection?session_id=" + encodeURIComponent(sessionId), {
      credentials: "include",
      headers: headers(),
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
      render(results[0], selection);
      if (selection && selection.resolved && selection.resolved.backend) {
        say(t("settings-sandbox-resolved", "This session runs on {backend}.").replace("{backend}", String(selection.resolved.backend)));
      }
    })
    .catch(function () {
      say(t("settings-sandbox-unavailable", "The backend list is unavailable."));
    });

  window.GBSandboxBackends = { reload: function () { location.reload(); } };
})();
