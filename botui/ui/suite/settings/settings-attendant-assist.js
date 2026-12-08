"use strict";
// The Agent Mode panel also carries the five `attendant-*` switches (#3239).
// They own their own route and their own save path, so they live in their own
// module: settings-agent-runtime.js keeps the runtime card and calls
// GBSettingsAttendantAssist.load() when that panel is on screen.
(function () {
  var T = window.GBSettingsAgentRuntimeText || {};
  var t = T.t || function (key, fallback) { return fallback; };

  // #3239 — the five `attendant-*` switches: the same route the attendant panel
  // reads (GET) and the one this panel writes (PUT); the values live in
  // `bot_configuration`, so there is no second store here. The reference is the
  // host's bot on a bot platform and `default` (the default branch's bot) on the
  // shared console, matching how the panel resolves `conv.bot_id`.
  var ASSIST_BOT = encodeURIComponent(
    window.__SELECTED_BOT_NAME__ || window.__INITIAL_BOT_NAME__ || "default");
  var ASSIST_URL = "/api/attendance/llm/config/" + ASSIST_BOT;
  var ASSIST_FIELDS = ["tips_enabled", "polish_enabled", "smart_replies_enabled",
    "auto_summary_enabled", "sentiment_enabled"];
  function assistSay(panel, text) {
    var node = panel.querySelector("#attendant-assist-status");
    if (node) node.textContent = String(text || "");
  }
  function assistApply(panel, data) {
    ASSIST_FIELDS.forEach(function (field) {
      var input = panel.querySelector('[data-attendant-toggle="' + field + '"]');
      if (input && data && typeof data[field] === "boolean") input.checked = data[field];
    });
  }
  function assistLoad(panel) {
    return fetch(ASSIST_URL, { cache: "no-store", credentials: "same-origin" })
      .then(function (response) {
        if (!response.ok) throw new Error("HTTP " + response.status);
        return response.json();
      })
      .then(function (data) { assistApply(panel, data); assistSay(panel, ""); })
      .catch(function (error) {
        assistSay(panel, t("settings-attendant-unavailable",
          "The attendant settings service did not answer.") + " " +
          (error && error.message ? error.message : ""));
      });
  }
  function assistSave(panel, input) {
    var field = input.getAttribute("data-attendant-toggle");
    var enabled = !!input.checked;
    var body = {}; body[field] = enabled;
    input.disabled = true;
    assistSay(panel, t("settings-attendant-saving", "Saving…"));
    fetch(ASSIST_URL, {
      method: "PUT",
      credentials: "same-origin",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(body)
    }).then(function (response) {
      return response.json().catch(function () { return {}; }).then(function (data) {
        if (!response.ok) {
          var reason = data.field ? data.field + " · " + (data.error || "HTTP " + response.status)
            : (data.error || "HTTP " + response.status);
          throw new Error(reason);
        }
        return data;
      });
    }).then(function (data) {
      assistApply(panel, data);
      assistSay(panel, t("settings-attendant-saved", "Saved."));
    }).catch(function (error) {
      input.checked = !enabled;  // the store refused it: put the switch back
      assistSay(panel, t("settings-attendant-save-failed", "Could not save: {reason}")
        .replace("{reason}", error && error.message ? error.message : ""));
    }).then(function () { input.disabled = false; });
  }
  function assistBind(panel) {
    var rows = panel.querySelector("#attendant-assist-rows");
    if (!rows || rows.dataset.gbAssistBound === "1") return;
    rows.dataset.gbAssistBound = "1";
    rows.addEventListener("change", function (event) {
      var input = event.target && event.target.closest
        ? event.target.closest("[data-attendant-toggle]") : null;
      if (input) assistSave(panel, input);
    });
  }
  function loadAssist() {
    var panel = document.getElementById("attendant-assist-card");
    if (!panel) return;
    var section = panel.closest(".settings-section");
    if (section && !section.classList.contains("active")) return;
    assistBind(panel);
    assistLoad(panel);
  }

  window.GBSettingsAttendantAssist = { load: loadAssist };
})();
