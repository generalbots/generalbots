/* #4241 — Cloud/Login HTMX bootstrap and shared failure path.
 *
 * Loaded once on both origins. It never injects upstream error text; Retry is
 * offered only after a failed GET, 401 awaits an explicit sign-in transition,
 * 409 keeps the user's state for a refetch and 429 honours Retry-After.
 */
(function () {
  "use strict";
  if (window.__GBCloudHxInit) return;
  window.__GBCloudHxInit = true;

  var PUBLIC_KEYS = [
    "provider", "offer", "plan", "template", "locale", "embedded",
    "authRequestID", "authRequest", "redirect", "return_to", "ref",
    "campaign", "source"
  ];
  var TOKEN_KEYS = ["gb_token", "token", "email", "name", "gb_state", "gb_ts", "access_token"];

  function gbT(key, fallback, params) {
    var text = window.gbT ? window.gbT(key, fallback, params) : fallback;
    if (params) {
      Object.keys(params).forEach(function (name) {
        text = String(text).split("{" + name + "}").join(String(params[name]))
          .split("{$" + name + "}").join(String(params[name]));
      });
    }
    return text;
  }

  function safePublicValue(key, value) {
    if (!value || value.length > 512) return false;
    if (/[\u0000-\u001f\u007f\\]/.test(value)) return false;
    if (key === "redirect" || key === "return_to") {
      return value.charAt(0) === "/" && value.charAt(1) !== "/";
    }
    if (key === "embedded") return value === "1" || value === "true";
    if (key === "template" || key === "authRequestID" || key === "authRequest") {
      return /^[A-Za-z0-9._\/-]{1,160}$/.test(value);
    }
    if (key === "provider" || key === "offer" || key === "plan" || key === "locale" ||
        key === "ref" || key === "campaign" || key === "source") {
      return /^[A-Za-z0-9._:-]{1,80}$/.test(value);
    }
    return false;
  }

  // Return destinations must not carry private query data, nested redirects
  // or browser fragments into a sign-in link.
  function publicReturnPath(value) {
    if (!safePublicValue("redirect", value)) return "";
    var path = new URL(value, window.location.origin);
    if (path.origin !== window.location.origin || path.pathname.startsWith("//")) return "";
    var query = new URLSearchParams();
    ["provider", "offer", "plan", "template", "locale", "embedded", "ref", "campaign", "source"]
      .forEach(function (key) {
        var field = path.searchParams.get(key);
        if (safePublicValue(key, field)) query.set(key, field);
      });
    if (path.pathname === "/suite/desktop.html") {
      ["app", "project", "bot", "run_id", "vibe"].forEach(function (key) {
        var field = path.searchParams.get(key);
        if (field && /^[A-Za-z0-9._:-]{1,160}$/.test(field)) query.set(key, field);
      });
    }
    if (path.pathname === "/dashboard" && path.searchParams.get("new") === "bot") {
      query.set("new", "bot");
    }
    var text = query.toString();
    return path.pathname + (text ? "?" + text : "");
  }

  function publicAuthSearch(search) {
    var source = new URLSearchParams(search || "");
    var out = new URLSearchParams();
    PUBLIC_KEYS.forEach(function (key) {
      if (!source.has(key)) return;
      var value = source.get(key);
      if (key === "redirect" || key === "return_to") value = publicReturnPath(value);
      if (safePublicValue(key, value)) out.set(key, value);
    });
    TOKEN_KEYS.forEach(function (key) { out.delete(key); });
    var text = out.toString();
    return text ? "?" + text : "";
  }

  function carryPublicAuth(href, currentSearch) {
    try {
      var url = new URL(href, window.location.origin);
      if (url.origin !== window.location.origin) return href;
      var params = new URLSearchParams(publicAuthSearch(currentSearch || window.location.search).slice(1));
      params.forEach(function (value, key) {
        if (!url.searchParams.has(key)) url.searchParams.set(key, value);
      });
      return url.pathname + url.search + url.hash;
    } catch (_) {
      return href;
    }
  }

  function authLinkHref(href) {
    if (!href || /^(?:#|javascript:|mailto:|tel:)/i.test(href)) return href;
    var url;
    try { url = new URL(href, window.location.origin); }
    catch (_) { return href; }
    if (url.origin !== window.location.origin) return href;
    var path = url.pathname;
    if (path === "/dashboard" && url.searchParams.get("new") === "bot") return href;
    var authPath = path === "/signup" || path === "/signup/" || path === "/login" ||
      path === "/login/" || path === "/dashboard" || path === "/";
    if (!authPath) return href;
    if (path === "/" && (window.location.pathname === "/" || window.location.pathname === "/store")) return href;
    return carryPublicAuth(href, window.location.search);
  }

  function installAuthLinkPreservation() {
    if (window.__GBCloudAuthLinksInstalled) return;
    window.__GBCloudAuthLinksInstalled = true;
    document.addEventListener("click", function (event) {
      var anchor = event.target && event.target.closest ? event.target.closest("a[href]") : null;
      if (!anchor) return;
      if (event.defaultPrevented || event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
      var href = anchor.getAttribute("href") || "";
      var next = authLinkHref(href);
      if (next !== href && next) {
        event.preventDefault();
        window.location.assign(next);
      }
    }, true);
  }

  function announce(message) {
    var region = document.getElementById("gb-cloud-failure");
    if (region) {
      region.textContent = "";
      return;
    }
    var box = document.querySelector("[data-hx-failure]");
    if (box) box.textContent = "";
  }

  function failureRegion() {
    var region = document.getElementById("gb-cloud-failure");
    if (region) return region;
    region = document.createElement("div");
    region.id = "gb-cloud-failure";
    region.className = "cloud-failure";
    region.setAttribute("role", "alert");
    region.setAttribute("aria-live", "assertive");
    region.hidden = true;
    var host = document.querySelector("main.mgmt-main") || document.body;
    if (host) {
      var bar = host.querySelector(":scope > .mgmt-topbar");
      host.insertBefore(region, bar ? bar.nextSibling : host.firstChild);
    }
    return region;
  }

  function sessionSignInUrl() {
    var base = window.GB_LOGIN_URL || "/login";
    var url;
    try { url = new URL(base, window.location.origin); } catch (_) { return base; }
    if (!/\/login\/?$/.test(url.pathname)) url.pathname = url.pathname.replace(/\/$/, "") + "/login";
    if (window.location && window.location.href) {
      var destination = publicReturnPath(window.location.pathname + window.location.search);
      url.searchParams.set("redirect", destination || "/dashboard");
    }
    var publicSearch = publicAuthSearch(window.location ? window.location.search : "");
    if (publicSearch) {
      new URLSearchParams(publicSearch.slice(1)).forEach(function (value, key) {
        if (!url.searchParams.has(key)) url.searchParams.set(key, value);
      });
    }
    url.searchParams.delete("gb_token");
    url.searchParams.delete("token");
    url.hash = "";
    return url.href;
  }

  function redirectToSignIn() {
    if (window.self !== window.top || window.__GBCloudHxRedirecting) return;
    window.__GBCloudHxRedirecting = true;
    var target = sessionSignInUrl();
    try {
      if (window.location && typeof window.location.assign === "function") window.location.assign(target);
      else if (window.location) window.location.href = target;
    } catch (_) {}
  }

  function clearFailure() {
    var region = document.getElementById("gb-cloud-failure");
    if (region) {
      region.hidden = true;
      region.textContent = "";
    }
    Array.prototype.forEach.call(document.querySelectorAll("[data-hx-retry-for]"), function (btn) {
      btn.hidden = true;
    });
  }

  function retryButton(region, retryHref, retryTarget) {
    var retry = region.querySelector(".cloud-failure-retry");
    if (!retry) {
      retry = document.createElement("button");
      retry.type = "button";
      retry.className = "cloud-failure-retry";
      retry.textContent = gbT("cloud-retry-load", "Retry");
      retry.setAttribute("data-i18n", "cloud-retry-load");
      region.appendChild(document.createTextNode(" "));
      region.appendChild(retry);
    }
    retry.hidden = !(retryHref && retryHref.method === "GET");
    retry.onclick = function () {
      if (!retryHref || retryHref.method !== "GET") return;
      clearFailure();
      if (window.htmx && retryHref.target) {
        window.htmx.ajax("GET", retryHref.path, { target: retryHref.target, swap: "innerHTML" });
      } else if (retryHref.path) {
        window.location.assign(retryHref.path);
      }
    };
  }

  function showFailure(messageKey, fallback, retryHref) {
    var region = failureRegion();
    if (!region) return;
    region.hidden = false;
    region.textContent = gbT(messageKey, fallback);
    retryButton(region, retryHref || null);
    if (retryHref && retryHref.target && document.querySelectorAll) {
      Array.prototype.forEach.call(document.querySelectorAll("[data-hx-retry-for]"), function (btn) {
        btn.hidden = btn.getAttribute("data-hx-retry-for") !== retryHref.target;
      });
    }
  }

  function requestInfo(event) {
    var detail = event && event.detail ? event.detail : {};
    var xhr = detail.xhr || detail.ctx && detail.ctx.xhr;
    var requestConfig = detail.requestConfig || detail.ctx && detail.ctx.requestConfig || {};
    var verb = String(detail.verb || detail.ctx && detail.ctx.verb || requestConfig.verb || "GET").toUpperCase();
    var path = detail.path || requestConfig.path || "";
    var target = requestConfig.target || "";
    if (target && typeof target === "string" && target.charAt(0) !== "#") target = "";
    var retryAfter = null;
    try {
      retryAfter = xhr && xhr.getResponseHeader ? xhr.getResponseHeader("Retry-After") : null;
    } catch (_) { retryAfter = null; }
    return {
      status: xhr && xhr.status ? Number(xhr.status) : 0,
      method: verb,
      path: path,
      target: target,
      retryAfter: retryAfter
    };
  }

  function retryAfterMs(value) {
    if (!value) return null;
    var seconds = Number(value);
    if (isFinite(seconds) && seconds > 0) return seconds * 1000;
    var at = Date.parse(value);
    return isFinite(at) ? Math.max(0, at - Date.now()) : null;
  }

  function handleFailure(event) {
    var info = requestInfo(event);
    if (info.status === 401) {
      window.dispatchEvent(new CustomEvent("gb:session-expired", { detail: { retry: info } }));
      redirectToSignIn();
      return;
    }
    // Home includes an optional admin report. Members cannot retry into access.
    if (info.status === 403 && info.method === "GET" && event.target &&
        event.target.matches && event.target.matches(
          '[data-cloud-ownership-report] button[hx-get="/cloud/partials/admin/ownership-summary"]')) {
      event.target.closest("[data-cloud-ownership-report]").hidden = true;
      return;
    }
    var retry = { method: info.method, path: info.path, target: info.target };
    if (info.status === 409) {
      showFailure("cloud-conflict-retry", "This changed in another tab or window. Refresh and try again.", null);
      window.dispatchEvent(new CustomEvent("gb:cloud-conflict", { detail: retry }));
      return;
    }
    if (info.status === 429) {
      var wait = retryAfterMs(info.retryAfter);
      showFailure("cloud-rate-limited-retry", "Too many requests. Wait a moment and try again.", null);
      if (wait && wait > 0) {
        var region = document.getElementById("gb-cloud-failure");
        var btn = region && region.querySelector(".cloud-failure-retry");
        if (btn) {
          btn.hidden = true;
          window.setTimeout(function () { retryButton(region, retry); }, wait);
        }
      }
      return;
    }
    if (info.status === 422) {
      showFailure("cloud-validation-error", "Please check the highlighted fields and try again.", null);
      return;
    }
    if (info.method !== "GET") {
      /* Unknown write outcomes are never retried blindly; refetch status. */
      showFailure("cloud-refresh-status", "The request did not finish. Refresh the page to check the current state.", null);
      return;
    }
    showFailure("cloud-fragment-failed", "This section could not be loaded. Try again.", retry);
  }

  function afterSwap(event) {
    var target = event && event.detail && event.detail.target;
    try { clearFailure(); } catch (_) {}
    if (window.i18n && typeof window.i18n.translatePage === "function") {
      window.i18n.translatePage(target && target.nodeType ? target : document);
    }
    if (typeof window.gbTranslate === "function" && target && target.nodeType) {
      try { window.gbTranslate(target); } catch (_) {}
    }
    window.dispatchEvent(new CustomEvent("gb:cloud-fragment-loaded", {
      detail: { target: target && target.id ? target.id : "" }
    }));
  }

  function configureHtmx() {
    if (!window.htmx || typeof window.htmx.config !== "object") return;
    window.htmx.config.defaultSwapStyle = "innerHTML";
    window.htmx.config.historyCacheSize = 0;
    window.htmx.config.allowEval = false;
    /* Explicit safe error handling: HTMX does not swap 4xx/5xx by default. */
    if ("responseHandling" in window.htmx.config) {
      window.htmx.config.responseHandling = [
        { code: "204", swap: false },
        { code: "[23]..", swap: true },
        { code: "422", swap: false, error: true },
        { code: "[45]..", swap: false, error: true },
        { code: "...", swap: false, error: true }
      ];
    }
  }

  function init() {
    installAuthLinkPreservation();
    configureHtmx();
    if (!document || typeof document.addEventListener !== "function") return;
    document.addEventListener("htmx:configRequest", function (event) {
      if (!event || !event.detail || !event.detail.headers) return;
      event.detail.headers["X-Requested-With"] = "XMLHttpRequest";
      if (window.GBSecurity && typeof window.GBSecurity.csrfToken === "function") {
        var csrf = window.GBSecurity.csrfToken();
        if (csrf) event.detail.headers["X-CSRF-Token"] = csrf;
      }
    });
    document.addEventListener("htmx:afterSwap", afterSwap);
    document.addEventListener("htmx:afterSettle", function (event) { afterSwap(event); });
    document.addEventListener("htmx:responseError", handleFailure);
    document.addEventListener("htmx:sendError", handleFailure);
    document.addEventListener("htmx:timeout", handleFailure);
    document.addEventListener("htmx:swapError", handleFailure);
    document.addEventListener("htmx:beforeRequest", function () { clearFailure(); });
    document.addEventListener("localeChanged", function () {
      if (window.i18n && typeof window.i18n.translatePage === "function") {
        window.i18n.translatePage(document);
      }
    });
    document.addEventListener("i18n:localeChanged", function () {
      if (window.i18n && typeof window.i18n.translatePage === "function") {
        window.i18n.translatePage(document);
      }
    });
  }

  window.GBCloudHx = {
    init: init,
    publicAuthSearch: publicAuthSearch,
    publicReturnPath: publicReturnPath,
    carryPublicAuth: carryPublicAuth,
    authLinkHref: authLinkHref,
    sessionSignInUrl: sessionSignInUrl,
    redirectToSignIn: redirectToSignIn,
    installAuthLinkPreservation: installAuthLinkPreservation,
    handleFailure: handleFailure,
    retryAfterMs: retryAfterMs,
    configureHtmx: configureHtmx
  };

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", init, { once: true });
  } else {
    init();
  }
})();
