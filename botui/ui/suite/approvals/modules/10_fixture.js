"use strict";
/* #4723 — browser fixture: load the deterministic approvals sample on demand
 * (header button or `?fixture=1`). The server enforces administrator access
 * and scopes the fixture to the caller's tenant/branch; reruns are idempotent. */
(function () {
  var A = window.GBApprovals;
  if (!A) return;

  function t(key, fallback) {
    return A.t(key, fallback);
  }

  function format(key, fallback, params) {
    var text = t(key, fallback);
    Object.keys(params || {}).forEach(function (name) {
      text = text.split("{" + name + "}").join(String(params[name]));
    });
    return text;
  }

  function wantsFixture() {
    try {
      if (/[?&]fixture=1(?:[&#]|$)/.test(String(window.location.search || ""))) return true;
      var params = window.__gbAppParams__;
      return !!(params && String(params.fixture) === "1");
    } catch (error) {
      return false;
    }
  }

  var pending = false;

  function loadFixture() {
    if (pending) return Promise.resolve(null);
    pending = true;
    var trigger = document.getElementById("apprFixture");
    if (trigger) {
      trigger.disabled = true;
      trigger.setAttribute("aria-busy", "true");
    }
    return A.api.seedFixture().then(function (payload) {
      A.setStatus(t("approvals-fixture-ready", "Sample approvals are ready."), false);
      if (A.events && typeof A.events.refresh === "function") return A.events.refresh();
      return payload;
    }).catch(function (error) {
      var status = error && error.status;
      if (status === 401 || status === 403) {
        A.setStatus(t("approvals-fixture-forbidden",
          "Administrator access is required to load the sample fixture."), true);
      } else {
        A.setStatus(format("approvals-fixture-failed",
          "Could not load the sample fixture: {error}",
          { error: error && error.message ? error.message : String(error) }), true);
      }
      return null;
    }).then(function (result) {
      pending = false;
      var current = document.getElementById("apprFixture");
      if (current) {
        current.disabled = false;
        current.removeAttribute("aria-busy");
      }
      return result;
    });
  }

  function bind() {
    var button = document.getElementById("apprFixture");
    if (button && !button.dataset.approvalsFixtureBound) {
      button.dataset.approvalsFixtureBound = "1";
      button.addEventListener("click", function (event) {
        event.preventDefault();
        loadFixture();
      });
    }
    if (wantsFixture()) loadFixture();
  }

  A.fixture = { load: loadFixture };

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", bind, { once: true });
  } else {
    bind();
  }
})();
