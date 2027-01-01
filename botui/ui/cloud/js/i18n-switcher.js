(function () {
  "use strict";

  var NATIVE_NAMES = {
    en: "English",
    "pt-BR": "Português (Brasil)",
    es: "Español",
    fr: "Français",
    de: "Deutsch",
    it: "Italiano",
    ru: "Русский",
    ja: "日本語",
    ko: "한국어",
    "zh-CN": "中文"
  };

  var SELECT_STYLE = [
    "font:inherit",
    "font-size:.7rem",
    "padding:2px 6px",
    "border-radius:var(--id-radius-sm)",
    "border:1px solid currentColor",
    "background:transparent",
    "color:inherit",
    "cursor:pointer",
    "opacity:.75"
  ].join(";");

  function nameFor(locale) {
    return NATIVE_NAMES[locale] || locale;
  }

  function mount(container) {
    if (!container || container.getAttribute("data-i18n-switcher-ready") === "1") return;
    container.setAttribute("data-i18n-switcher-ready", "1");

    var api = window.i18n;
    var locales = api && api.getAvailableLocales ? api.getAvailableLocales() : ["en"];
    var current = api && api.getLocale ? api.getLocale() : "en";

    var select = document.createElement("select");
    select.className = "gb-locale-switcher";
    select.setAttribute("style", SELECT_STYLE);
    select.setAttribute("aria-label", window.gbT ? window.gbT("language-switcher-label", "Language") : "Language");
    select.setAttribute("data-i18n-aria-label", "language-switcher-label");

    locales.forEach(function (locale) {
      var option = document.createElement("option");
      option.value = locale;
      option.textContent = nameFor(locale);
      if (locale === current) option.selected = true;
      select.appendChild(option);
    });

    select.addEventListener("change", function () {
      if (api && api.setLocale) api.setLocale(select.value);
    });

    window.addEventListener("localeChanged", function (event) {
      var locale = event && event.detail && event.detail.locale;
      if (locale && select.value !== locale) select.value = locale;
    });

    container.textContent = "";
    container.appendChild(select);
  }

  function mountAll() {
    if (!document.querySelector("[data-i18n-switcher]")) {
      var actions = document.querySelector(".mgmt-topbar-actions");
      if (actions) {
        var slot = document.createElement("span");
        slot.setAttribute("data-i18n-switcher", "");
        actions.appendChild(slot);
      }
    }
    Array.prototype.forEach.call(
      document.querySelectorAll("[data-i18n-switcher]"),
      mount
    );
  }

  function start() {
    if (!document.body) return;
    mountAll();
    if (typeof MutationObserver !== "undefined") {
      new MutationObserver(function () {
        mountAll();
      }).observe(document.body, { childList: true, subtree: true });
    }
    window.addEventListener("localeChanged", function () {
      mountAll();
    });
  }

  window.GBLocaleSwitcher = { mount: mount, mountAll: mountAll };

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", start);
  } else {
    start();
  }
})();
