"use strict";

/*
 * #4153 — Mail is a desktop fragment, not a page. The desktop shell injects
 * mail.html after DOMContentLoaded, so the app's first paint must be owned
 * here: await the session probe, show an explicit loading view, request the
 * inbox, and only then let the shared window status say Ready.
 *
 * The list request is the one visible outcome. It can settle as rows, an
 * empty folder, a sign-in state or a failure; a request that never settles
 * must end in a Retry instead of a blank pane. The shared status bar starts
 * at "Ready" for every window, so Mail reports its own loading/error state
 * and upgrades to Ready only after a rendered view exists.
 */
(function (window, document) {
  if (!window || !document || window.GBMailBoot) return;

  var LOAD_TIMEOUT_MS = 15000;
  var state = {
    list: null,
    phase: "idle",
    seq: 0,
    timer: null,
  };

  function t(key, fallback) {
    try {
      if (typeof window.gbT === "function") {
        var value = window.gbT(key, fallback);
        if (value !== null && value !== undefined && String(value).trim()) {
          return String(value);
        }
      }
    } catch (error) {
      if (window.console) console.debug("[mail] translator unavailable", error);
    }
    return fallback;
  }

  function log(message, error) {
    if (window.console) console.debug("[mail] " + message, error);
  }

  function listElement() {
    return document.getElementById("mail-list");
  }

  function windowId() {
    var list = listElement();
    var host = list && list.closest ? list.closest('[id^="window-body-"]') : null;
    if (host && host.id) return host.id.replace(/^window-body-/, "");
    var win = list && list.closest
      ? list.closest(".window-element, .window-element-glass")
      : null;
    if (win && win.id) return win.id.replace(/^window-/, "");
    return "mail";
  }

  function emit(patch) {
    if (typeof document.dispatchEvent !== "function") return;
    var id = windowId();
    var detail = Object.assign({ appId: id, windowId: id }, patch || {});
    try {
      document.dispatchEvent(new window.CustomEvent("gb:status", { detail: detail }));
    } catch (error) {
      log("status channel unavailable", error);
    }
  }

  function announceLoading() {
    emit({
      state: "loading",
      text: t("status-loading", "Loading..."),
      detail: t("mail-state-loading", "Loading emails..."),
      busy: true,
      progress: { indeterminate: true },
    });
  }

  function removeChildren(node) {
    while (node && node.firstChild) node.removeChild(node.firstChild);
  }

  function renderLoading(list) {
    if (!list) return;
    if (list.querySelector(".loading-state, [data-gb-states-block='loading']")) return;
    removeChildren(list);
    var wrap = document.createElement("div");
    wrap.className = "loading-state";
    wrap.setAttribute("role", "status");
    wrap.setAttribute("aria-live", "polite");
    var spinner = document.createElement("div");
    spinner.className = "spinner";
    spinner.setAttribute("aria-hidden", "true");
    var label = document.createElement("span");
    label.setAttribute("data-i18n", "mail-state-loading");
    label.textContent = t("mail-state-loading", "Loading emails...");
    wrap.appendChild(spinner);
    wrap.appendChild(label);
    list.appendChild(wrap);
  }

  function errorViewPresent(list) {
    if (!list) return false;
    return !!list.querySelector(
      "[data-mail-boot-error], .gb-states-error, [data-i18n='mail-list-error-title'], " +
      "[data-i18n='mail-thread-signin-required']"
    );
  }

  function renderError(list) {
    if (!list || errorViewPresent(list)) return;
    /* Keep rows already downloaded; only an empty/loading pane is replaced. */
    if (!list.querySelector(".mail-item, .mail-item-thread, .empty-state")) {
      removeChildren(list);
    }
    var wrap = document.createElement("div");
    wrap.className = "empty-state mail-boot-error";
    wrap.setAttribute("data-mail-boot-error", "1");
    wrap.setAttribute("role", "alert");
    wrap.setAttribute("aria-live", "assertive");
    var title = document.createElement("h3");
    title.setAttribute("data-i18n", "mail-list-error-title");
    title.textContent = t("mail-list-error-title", "Unable to load emails");
    var detail = document.createElement("p");
    detail.setAttribute("data-i18n", "mail-list-error-desc");
    detail.textContent = t(
      "mail-list-error-desc",
      "There was an error. Please try again later."
    );
    var retry = document.createElement("button");
    retry.type = "button";
    retry.className = "btn-primary mail-boot-retry";
    retry.setAttribute("data-i18n", "action-retry");
    retry.textContent = t("action-retry", "Retry");
    retry.addEventListener("click", function () {
      start({ force: true });
    });
    wrap.appendChild(title);
    wrap.appendChild(detail);
    wrap.appendChild(retry);
    list.appendChild(wrap);
  }

  function hasView(list) {
    if (!list) return false;
    if (list.querySelector(".loading-state, [data-gb-states-block='loading']")) {
      return false;
    }
    return !!list.querySelector(
      ".mail-item, .mail-item-thread, .empty-state, .mail-setup-state, " +
      ".mail-sync-error, .gb-states-error, .gb-states-empty, " +
      "[data-gb-states-block='empty'], [data-gb-states-block='error']"
    );
  }

  function viewState(list) {
    if (!hasView(list)) return "";
    if (list.querySelector(
      "[data-i18n='mail-list-error-title'], [data-i18n='mail-thread-signin-required'], " +
      ".gb-states-error, [data-mail-boot-error]"
    )) {
      return "error";
    }
    return "ready";
  }

  function clearWatchdog() {
    if (state.timer !== null) {
      window.clearTimeout(state.timer);
      state.timer = null;
    }
  }

  function fail(list) {
    clearWatchdog();
    state.phase = "error";
    renderError(list);
    emit({
      state: "error",
      text: t("mail-list-error-title", "Unable to load emails"),
      detail: t("mail-list-error-desc", "There was an error. Please try again later."),
      busy: false,
      progress: null,
    });
    return false;
  }

  function finish(list) {
    if (!list || list !== listElement()) return false;
    clearWatchdog();
    var kind = viewState(list);
    if (!kind) {
      /* The request settled but produced no rows, empty state or error:
       * that is the blank pane this issue reports, never a Ready window. */
      return fail(list);
    }
    if (kind === "error") return fail(list);
    state.phase = "ready";
    var title = document.getElementById("folder-title");
    var count = document.getElementById("folder-count");
    var detail = [title && title.textContent.trim(), count && count.textContent.trim()]
      .filter(Boolean)
      .join(" \u00b7 ");
    emit({
      state: "ready",
      text: t("status-ready", "Ready"),
      detail: detail,
      busy: false,
      progress: null,
    });
    return true;
  }

  function startWatchdog(list, seq) {
    clearWatchdog();
    state.timer = window.setTimeout(function () {
      state.timer = null;
      if (seq !== state.seq || list !== listElement()) return;
      if (state.phase === "loading") fail(list);
    }, LOAD_TIMEOUT_MS);
  }

  // The desktop already owns HTMX. Direct navigation to Mail has no shell
  // to initialize the account and folder load triggers or the reader swaps.
  var standaloneLoad = null;
  function ensureTransport() {
    if (window.htmx || window.location.pathname !== "/suite/mail/mail.html") return;
    if (standaloneLoad) return standaloneLoad;
    standaloneLoad = new Promise(function (resolve) {
      var script = document.createElement("script");
      script.src = "/suite/js/vendor/htmx.min.js";
      script.onload = script.onerror = function () {
        standaloneLoad = null;
        resolve();
      };
      document.head.appendChild(script);
    });
    return standaloneLoad;
  }

  function start(options) {
    var opts = options || {};
    var list = listElement();
    if (!list) return false;
    if (state.list === list && state.phase === "loading") return true;
    if (!opts.force && state.list === list) {
      if (state.phase === "loading" || state.phase === "ready" || state.phase === "error") {
        return true;
      }
    }
    state.list = list;
    state.seq += 1;
    var seq = state.seq;
    state.phase = "loading";
    renderLoading(list);
    announceLoading();
    startWatchdog(list, seq);

    if (window.GBMailUI && typeof window.GBMailUI.mount === "function") {
      var layout = list.closest ? list.closest(".mail-layout") : null;
      var mounted = typeof window.GBMailUI.mountedRoot === "function"
        ? window.GBMailUI.mountedRoot()
        : null;
      try {
        if (layout && mounted !== layout) window.GBMailUI.mount();
        else if (window.GBMailView && typeof window.GBMailView.init === "function") {
          window.GBMailView.init();
        }
      } catch (error) {
        log("layout mount failed", error);
      }
    }
    if (typeof window.initFolderHandlers === "function") {
      try {
        window.initFolderHandlers();
      } catch (error) {
        log("folder handlers failed", error);
      }
    }
    var body = list.closest ? list.closest('[id^="window-body-"]') : null;
    if (body && window.htmx && typeof window.htmx.process === "function") {
      try {
        window.htmx.process(body);
      } catch (error) {
        log("htmx process failed", error);
      }
    }

    var session = typeof window.mailSessionReady === "function"
      ? window.mailSessionReady()
      : Promise.resolve(true);
    Promise.resolve(session).catch(function (error) {
      log("session probe failed", error);
      return false;
    }).then(function () {
      if (seq !== state.seq || list !== listElement() || state.phase !== "loading") return;
      return ensureTransport();
    }).then(function () {
      if (seq !== state.seq || list !== listElement() || state.phase !== "loading") return;
      if (window.GBMailSearch && typeof window.GBMailSearch.restore === "function" &&
          window.GBMailSearch.restore()) {
        /* The search module owns this request; the htmx events below settle
         * the status once its swap or failure arrives. */
        return;
      }
      if (!window.htmx || typeof window.htmx.ajax !== "function") {
        fail(list);
        return;
      }
      var folder = typeof opts.folder === "string" && opts.folder ? opts.folder : "inbox";
      window.htmx.ajax("GET", "/api/ui/email/list?folder=" + encodeURIComponent(folder), {
        target: "#mail-list",
        swap: "innerHTML",
      });
    });
    return true;
  }

  function settleFromRequest(event) {
    var detail = event && event.detail;
    if (!detail || !detail.target || detail.target.id !== "mail-list") return false;
    if (state.list !== detail.target) {
      state.list = detail.target;
      state.seq += 1;
    }
    finish(detail.target);
    return true;
  }

  function isMailWindow(id) {
    var key = String(id || "");
    return key === "mail" || key.indexOf("mail-") === 0;
  }

  function scheduleStart() {
    var run = function () {
      if (!listElement()) return;
      start();
    };
    if (typeof window.setTimeout === "function") window.setTimeout(run, 0);
    else run();
  }

  document.addEventListener("htmx:beforeRequest", function (event) {
    var detail = event && event.detail;
    if (!detail || !detail.target || detail.target.id !== "mail-list") return;
    if (state.list !== detail.target) {
      state.list = detail.target;
      state.seq += 1;
    }
    state.phase = "loading";
    announceLoading();
    startWatchdog(detail.target, state.seq);
  });

  document.addEventListener("htmx:afterSwap", function (event) {
    settleFromRequest(event);
  });

  document.addEventListener("htmx:afterRequest", function (event) {
    var detail = event && event.detail;
    if (!detail || !detail.target || detail.target.id !== "mail-list") return;
    if (detail.successful === true) settleFromRequest(event);
    else if (detail.successful === false || detail.failed === true) fail(detail.target);
  });

  document.addEventListener("htmx:responseError", function (event) {
    var detail = event && event.detail;
    if (!detail || !detail.target || detail.target.id !== "mail-list") return;
    fail(detail.target);
  });

  document.addEventListener("htmx:sendError", function (event) {
    var detail = event && event.detail;
    if (!detail || !detail.target || detail.target.id !== "mail-list") return;
    fail(detail.target);
  });

  document.addEventListener("htmx:timeout", function (event) {
    var detail = event && event.detail;
    if (!detail || !detail.target || detail.target.id !== "mail-list") return;
    fail(detail.target);
  });

  document.addEventListener("gb-window-changed", function (event) {
    var detail = event && event.detail;
    if (!detail || detail.action !== "open" || !isMailWindow(detail.id)) return;
    scheduleStart();
  });

  document.addEventListener("gb-window-first-frame", function (event) {
    var detail = event && event.detail;
    if (!detail || !isMailWindow(detail.appId || detail.windowId)) return;
    scheduleStart();
  });

  document.addEventListener("gb-window-close", function (event) {
    var detail = event && event.detail;
    if (!detail || !isMailWindow(detail.id)) return;
    state.seq += 1;
    state.list = null;
    state.phase = "idle";
    clearWatchdog();
  });

  window.GBMailBoot = {
    start: start,
    settle: finish,
    fail: fail,
    timeoutMs: LOAD_TIMEOUT_MS,
  };
})(window, document);
