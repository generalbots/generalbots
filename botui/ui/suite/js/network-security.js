"use strict";
(function (window, document) {
  function t(key, fallback, params) {
    var value = window.gbT ? window.gbT(key, fallback, params) : fallback;
    if (!value || value.charAt(0) === "[") value = String(fallback);
    return String(value).replace(/\{(\w+)\}/g, function (_, k) {
      return params && params[k] != null ? String(params[k]) : "{" + k + "}";
    });
  }
  function id(x) { return document.getElementById(x); }
  function adminSurface() {
    return document.body.classList.contains("is-admin");
  }
  var revision = 0;
  function request(options) {
    var url = "/api/os/network/lan-exposure";
    var init = Object.assign({}, options, {
      credentials: "same-origin", mode: "same-origin", cache: "no-store",
      headers: { "Content-Type": "application/json", Accept: "application/json" }
    });
    var response = window.GBSession && typeof window.GBSession.fetch === "function"
      ? window.GBSession.fetch(url, init) : fetch(url, init);
    return response.then(function (r) {
      if (!r.ok) throw new Error("HTTP " + r.status);
      return r.json();
    }).then(function (data) {
      if (!data || typeof data.enabled !== "boolean") throw new Error("Invalid LAN state");
      return data;
    });
  }
  function reflect(enabled, remaining) {
    revision++;
    var warn = id("osLanExposureWarning");
    var check = id("osLanExposure");
    if (check) {
      check.indeterminate = false;
      check.checked = !!enabled;
    }
    document.body.classList.toggle("gb-lan-exposure-active", !!enabled);
    if (warn) {
      warn.hidden = !enabled;
      warn.textContent = enabled
        ? t("os-net-lan-active", "Other devices can reach this suite for {n} min", { n: Math.ceil((remaining || 900) / 60) })
        : "";
    }
    document.dispatchEvent(new CustomEvent("gb:lan-exposure", {
      detail: { enabled: !!enabled, remaining_seconds: remaining || 0 }
    }));
  }
  function refresh() {
    if (!adminSurface()) return;
    var current = ++revision;
    return request().then(function (data) {
      if (revision === current) reflect(data.enabled, data.remaining_seconds);
    }).catch(function () {
      // Keep the last confirmed warning visible when status is unknown.
      var check = id("osLanExposure");
      if (check && revision === current) check.indeterminate = true;
    });
  }
  function setLanExposure(enabled) {
    if (!adminSurface()) return;
    var current = ++revision;
    var check = id("osLanExposure");
    if (check) { check.disabled = true; check.indeterminate = true; }
    return request({
      method: "POST", body: JSON.stringify({ enabled: !!enabled })
    }).then(function (data) {
      if (revision === current) reflect(data.enabled, data.remaining_seconds);
    }).catch(function () {
      if (revision === current) return refresh();
    }).finally(function () {
      if (check) check.disabled = false;
    });
  }
  function init() {
    refresh();
    document.addEventListener("gb:lan-exposure-set", function (e) {
      reflect(!!(e.detail && e.detail.enabled), e.detail && e.detail.remaining_seconds);
    });
    window.addEventListener("gb:auth:login", function () {
      if (adminSurface()) refresh();
    });
  }
  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", init);
  } else {
    init();
  }
  window.GBNetworkSecurity = { refresh: refresh, setLanExposure: setLanExposure, reflect: reflect };
})(window, document);
