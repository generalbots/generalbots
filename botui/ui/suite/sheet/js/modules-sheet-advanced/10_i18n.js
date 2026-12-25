"use strict";

(function () {
  function paramsOf(fallbackOrParams, maybeParams) {
    if (fallbackOrParams && typeof fallbackOrParams === "object") return fallbackOrParams;
    if (maybeParams && typeof maybeParams === "object") return maybeParams;
    return null;
  }

  function interpolate(text, params) {
    let out = text === null || text === undefined ? "" : String(text);
    if (!params || typeof params !== "object") return out;
    Object.keys(params).forEach(function (name) {
      const escaped = String(name).replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
      const value = params[name] === null || params[name] === undefined ? "" : String(params[name]);
      out = out.replace(new RegExp("\\{\\s*\\$?\\s*" + escaped + "\\s*\\}", "g"), function () { return value; });
    });
    return out;
  }

  function t(key, fallbackOrParams, maybeParams) {
    const fallback = typeof fallbackOrParams === "string" ? fallbackOrParams : key;
    const params = paramsOf(fallbackOrParams, maybeParams);
    if (window.i18n && window.i18n.tOr) {
      return interpolate(window.i18n.tOr(key, fallback, params), params);
    }
    if (typeof window.gbT === "function") {
      return interpolate(window.gbT(key, fallback, params) || fallback, params);
    }
    return interpolate(fallback, params);
  }

  function localize(root) {
    if (window.i18n && window.i18n.translatePage) {
      window.i18n.translatePage(root || document);
    }
  }

  function getLocale() {
    if (window.i18n && window.i18n.getLocale) return window.i18n.getLocale();
    return document.documentElement.getAttribute("lang") || "en";
  }

  function load(locale) {
    if (!window.i18n || !window.i18n.setLocale) {
      localize();
      return Promise.resolve();
    }
    return Promise.resolve(window.i18n.setLocale(locale)).then(function () {
      localize();
      applyDynamic();
      window.dispatchEvent(
        new CustomEvent("gb-sheet-locale", { detail: { locale: getLocale() } }),
      );
    });
  }

  function applyDynamic() {
    const nameInput = document.getElementById("sheetName");
    if (nameInput && (!nameInput.value || nameInput.value === "Untitled Spreadsheet")) {
      nameInput.value = t("sheet-untitled", "Untitled Spreadsheet");
    }
    const empty = document.querySelector("#sidebar-files .ss-empty-hint");
    if (empty) {
      empty.textContent = t(
        "sheet-none",
        "No spreadsheets yet. Create one to start.",
      );
    }
  }

  function boot() {
    localize();
    applyDynamic();
  }

  window.SheetI18n = {
    t: t,
    localize: localize,
    load: load,
    getLocale: getLocale,
    applyDynamic: applyDynamic,
  };

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", boot);
  } else {
    boot();
  }
})();
