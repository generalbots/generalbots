(function () {
  "use strict";

  var FORM_ID = "pending-fill-form";
  var VALUE_ID = "pending-fill-value";
  var ID_FIELD = "pending-fill-id";

  function pendingForm(node) {
    if (!node) return null;
    if (node.id === FORM_ID) return node;
    return typeof node.closest === "function" ? node.closest("#" + FORM_ID) : null;
  }

  function requestHeaders(extra) {
    var base = Object.assign({ "Content-Type": "application/json" }, extra || {});
    if (typeof authHeaders === "function") return authHeaders(base);
    if (window.GBShared && window.GBShared.auth && typeof window.GBShared.auth.headers === "function") {
      return window.GBShared.auth.headers(base);
    }
    return base;
  }

  function fillSucceeded() {
    if (typeof htmx !== "undefined" && htmx.trigger) htmx.trigger(document.body, "taskCreated");
    var valueEl = document.getElementById(VALUE_ID);
    if (valueEl) valueEl.value = "";
    if (typeof addAgentLog === "function") addAgentLog("success", "[OK] Pending info filled successfully");
  }

  function fillFailed(err) {
    var valueEl = document.getElementById(VALUE_ID);
    if (valueEl) valueEl.focus();
    if (typeof addAgentLog === "function") {
      addAgentLog("error", "[ERROR] Pending info was not saved: " + (err && err.message ? err.message : "request failed"));
    }
    console.warn("Pending fill failed:", err);
  }

  window.submitPendingFill = function (evt) {
    if (evt) {
      if (typeof evt.preventDefault === "function") evt.preventDefault();
      if (typeof evt.stopPropagation === "function") evt.stopPropagation();
    }
    var idEl = document.getElementById(ID_FIELD);
    var valueEl = document.getElementById(VALUE_ID);
    var pendingId = idEl ? String(idEl.value || "").trim() : "";
    var value = valueEl ? String(valueEl.value || "").trim() : "";
    if (!pendingId) return false;
    if (!value) {
      if (valueEl) valueEl.focus();
      return false;
    }
    fetch("/api/pending-info/" + encodeURIComponent(pendingId), {
      method: "POST",
      headers: requestHeaders(),
      body: JSON.stringify({ id: pendingId, value: value }),
    })
      .then(function (response) {
        if (!response.ok) throw new Error("HTTP " + response.status);
        return response;
      })
      .then(fillSucceeded)
      .catch(fillFailed);
    return false;
  };

  document.addEventListener("keydown", function (evt) {
    if (!evt || evt.key !== "Enter" || evt.isComposing) return;
    if (!pendingForm(evt.target)) return;
    window.submitPendingFill(evt);
  }, true);

  document.addEventListener("submit", function (evt) {
    if (!evt || !pendingForm(evt.target)) return;
    window.submitPendingFill(evt);
  }, true);
})();
