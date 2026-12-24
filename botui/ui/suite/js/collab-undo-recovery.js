"use strict";

/* Recovery-copy export and short-value formatting extracted from collab-undo-preview.js. */
(function (window) {
  var COMPARE_CHARS = 160;

  function normalize(value) {
    if (value === null || value === undefined) return "";
    return String(value);
  }

  function shortValue(value) {
    var text = normalize(value);
    if (text.length <= COMPARE_CHARS) return text;
    return text.slice(0, COMPARE_CHARS - 1) + "…";
  }

  function saveRecovery(plan, app) {
    var payload = {
      app: app || "",
      direction: plan && plan.direction ? plan.direction : "undo",
      action: plan && plan.action ? plan.action : null,
      createdAt: new Date().toISOString(),
      items: (plan && plan.items ? plan.items : []).map(function (item) {
        return {
          key: item.key,
          target: item.target,
          destination: item.destination,
          state: item.state,
          actor: item.actor,
          expected: item.expected,
          next: item.next,
          current: item.current,
        };
      }),
    };
    var text = JSON.stringify(payload, null, 2);
    var filename = "undo-recovery-" + Date.now() + ".json";
    try {
      if (window.Blob && window.URL && typeof window.URL.createObjectURL === "function" &&
        document && typeof document.createElement === "function") {
        var blob = new window.Blob([text], { type: "application/json" });
        var url = window.URL.createObjectURL(blob);
        var link = document.createElement("a");
        link.href = url;
        link.download = filename;
        link.click();
        setTimeout(function () {
          if (window.URL && typeof window.URL.revokeObjectURL === "function") {
            window.URL.revokeObjectURL(url);
          }
        }, 0);
        return { ok: true, filename: filename, json: text, stored: "download" };
      }
    } catch (_) {
      // fall through to the durable local copy
    }
    try {
      window.localStorage.setItem("gb-undo-recovery:" + Date.now(), text);
      return { ok: true, filename: filename, json: text, stored: "localStorage" };
    } catch (error) {
      if (window.gbLogError) window.gbLogError(error, "collab-undo-preview:recovery");
      return { ok: false, filename: filename, json: text };
    }
  }


  window.GBUndoRecovery = {
    shortValue: shortValue,
    saveRecovery: saveRecovery,
  };
})(typeof window !== "undefined" ? window : globalThis);
