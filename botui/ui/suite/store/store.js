"use strict";

(function () {
  if (window.GBAppStore) return;

  const STORAGE_KEY = "gb-installed-apps";
  let catalog = [];
  let serverInstalls = {};
  let activeCat = "all";
  let query = "";
  let selectedId = null;
  let detailOpener = null;
  let catalogStatus = "idle";
  let installedSnapshot = null;
  let catalogLabels = {};
  const PIN_STORAGE_KEY = "gb-pinned-launcher";
  const pendingActions = {};
  const pendingPins = {};

  function writeHeaders() {
    var headers = { "Content-Type": "application/json" };
    try {
      if (window.GBSecurity && typeof window.GBSecurity.buildAuthHeaders === "function") {
        headers = window.GBSecurity.buildAuthHeaders(headers);
      }
      if (!headers["X-CSRF-Token"] && !headers["x-csrf-token"]) {
        var match = String(document.cookie || "").match(/(?:^|;\s*)csrf_token=([^;]+)/);
        if (match) headers["X-CSRF-Token"] = decodeURIComponent(match[1]);
      }
    } catch (err) { /* same-origin cookie fallback */ }
    return headers;
  }

  function t(key, fallback, params) {
    var values = params || {};
    var text = typeof window.gbT === "function"
      ? window.gbT(key, fallback, values)
      : fallback;
    text = text == null ? String(fallback) : String(text);
    Object.keys(values).forEach(function (name) {
      var escapedName = name.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
      text = text.replace(new RegExp("\\{\\s*\\$?" + escapedName + "\\s*\\}", "g"), String(values[name]));
    });
    return text;
  }

  function installedNow(id) {
    return isInstalled(id);
  }

  function actionFor(app) {
    if (!openVerdict(app).openable) {
      return { key: "unavailable", disabled: true };
    }
    if (installedNow(app.id)) return { key: "open" };
    if (app.enabled) return { key: "enable" };
    if (app.preview) return { key: "request" };
    return { key: "unavailable", disabled: true };
  }

  function actionLabel(action) {
    if (action.key === "open") return t("store-action-open", "Open");
    if (action.key === "enable") return t("store-action-install", "Install");
    if (action.key === "request") return t("store-action-request", "Request access");
    return t("store-action-unavailable", "Unavailable");
  }

  function pinLabel(pinned) {
    return pinned
      ? t("store-action-unpin", "Unpin")
      : t("store-action-pin", "Pin");
  }

  // Standalone Store shares the desktop launcher's ordered app, web and widget pins.
  function readLauncherPins() {
    const raw = window.localStorage.getItem(PIN_STORAGE_KEY);
    const pins = raw === null ? [] : JSON.parse(raw);
    if (!Array.isArray(pins)) throw new Error("Invalid launcher pins");
    return pins;
  }

  function isAppPin(item, id) {
    return item && item.kind === "app" && item.appId === id;
  }

  function isPinned(id) {
    try {
      const launcher = window.GBPinnedLauncher;
      if (launcher && typeof launcher.isPinned === "function") {
        return launcher.isPinned({ kind: "app", appId: id });
      }
      return readLauncherPins().some(item => isAppPin(item, id));
    } catch (e) {
      logStoreError(e, "readPinned");
      return false;
    }
  }

  function setPinnedLocal(id, pinned) {
    try {
      const launcher = window.GBPinnedLauncher;
      if (launcher) {
        if (pinned) return launcher.pinApp(id) !== false;
        return launcher.unpinApp(id) !== false;
      }
      const pins = readLauncherPins();
      if (pins.some(item => isAppPin(item, id)) === pinned) return true;
      const app = findCatalogApp(id);
      const next = pinned
        ? pins.concat({ kind: "app", appId: id, title: app ? app.title : id })
        : pins.filter(item => !isAppPin(item, id));
      window.localStorage.setItem(PIN_STORAGE_KEY, JSON.stringify(next));
      return true;
    } catch (e) {
      logStoreError(e, "writePinned");
      return false;
    }
  }

  function logStoreError(error, context) {
    if (window.gbLogError) {
      window.gbLogError(error, context);
      return;
    }
    if (window.console && typeof window.console.error === "function") {
      window.console.error("[gb-store] " + context, error);
    }
  }

  function sameList(a, b) {
    if (a.length !== b.length) return false;
    for (let i = 0; i < a.length; i += 1) {
      if (a[i] !== b[i]) return false;
    }
    return true;
  }

  function readInstalledState() {
    const lastKnown = installedSnapshot ? installedSnapshot.slice() : [];
    let storage;
    try {
      storage = window.localStorage;
    } catch (e) {
      logStoreError(e, "readInstalled");
      return { ok: false, list: lastKnown };
    }
    if (!storage || typeof storage.getItem !== "function") {
      return { ok: false, list: lastKnown };
    }
    let raw;
    try {
      raw = storage.getItem(STORAGE_KEY);
    } catch (e) {
      logStoreError(e, "readInstalled");
      return { ok: false, list: lastKnown };
    }
    if (raw === null || raw === "") {
      installedSnapshot = [];
      return { ok: true, list: [] };
    }
    try {
      const parsed = JSON.parse(raw);
      if (!Array.isArray(parsed)) throw new Error("Invalid installed apps list");
      const list = [];
      parsed.forEach(function (value) {
        if (typeof value === "string" && value && list.indexOf(value) === -1) list.push(value);
      });
      installedSnapshot = list.slice();
      return { ok: true, list: list };
    } catch (e) {
      logStoreError(e, "readInstalled");
      return { ok: false, list: lastKnown };
    }
  }

  function readInstalled() {
    return readInstalledState().list;
  }

  function writeInstalledState(list) {
    let storage;
    try {
      storage = window.localStorage;
    } catch (e) {
      logStoreError(e, "writeInstalled");
      return { ok: false, list: readInstalledState().list };
    }
    if (!storage || typeof storage.setItem !== "function") {
      return { ok: false, list: readInstalledState().list };
    }
    try {
      storage.setItem(STORAGE_KEY, JSON.stringify(list));
    } catch (e) {
      logStoreError(e, "writeInstalled");
      return { ok: false, list: readInstalledState().list };
    }
    const verified = readInstalledState();
    if (!verified.ok || !sameList(verified.list, list)) {
      return { ok: false, list: verified.list };
    }
    return { ok: true, list: verified.list };
  }

  function writeInstalled(list) {
    return writeInstalledState(list);
  }

  function mutateInstalled(id, shouldExist) {
    const before = readInstalledState();
    if (!before.ok) return { ok: false, changed: false };
    const exists = before.list.indexOf(id) !== -1;
    if (exists === shouldExist) return { ok: true, changed: false };
    const next = shouldExist
      ? before.list.concat(id)
      : before.list.filter(function (item) { return item !== id; });
    const written = writeInstalledState(next);
    if (!written.ok) return { ok: false, changed: false };
    const nowExists = written.list.indexOf(id) !== -1;
    if (nowExists !== shouldExist) return { ok: false, changed: false };
    return { ok: true, changed: true };
  }

  function isInstalled(id) {
    return readInstalled().indexOf(id) !== -1;
  }

  function storeMessage(key, fallback, error) {
    if (typeof window.gbT === "function") return window.gbT(key, fallback, { error: error || "" });
    return fallback;
  }

  function ack(response, expectedId) {
    return response.json().then(function (body) {
      if (!body || typeof body !== "object" || Array.isArray(body)) {
        throw new Error("Malformed store response");
      }
      if (body.ok === false) throw new Error(body.error || "HTTP " + response.status);
      if (body.ok !== true) throw new Error("Store response was not confirmed");
      if (body.app_id !== expectedId) throw new Error("Store response did not match app " + expectedId);
      return body;
    });
  }

  function findCatalogApp(id) {
    return catalog.find(function (app) { return app.id === id; }) || null;
  }

  function actionControls(id) {
    const controls = [];
    const grid = document.getElementById("storeGrid");
    if (grid && typeof grid.querySelectorAll === "function") {
      Array.from(grid.querySelectorAll("[data-action-for]")).forEach(function (btn) {
        if (btn && btn.dataset && btn.dataset.actionFor === id) controls.push(btn);
      });
    }
    if (selectedId === id) {
      const run = document.getElementById("storeDetailRun");
      if (run) controls.push(run);
    }
    return controls;
  }

  function markActionPending(id, mode) {
    const label = mode === "install"
      ? t("store-action-installing", "Installing…")
      : t("store-action-removing", "Removing…");
    actionControls(id).forEach(function (btn) {
      btn.disabled = true;
      if (typeof btn.setAttribute === "function") btn.setAttribute("aria-busy", "true");
      btn.textContent = label;
    });
  }

  function focusAction(id) {
    if (selectedId === id) {
      const panel = detailNode();
      const run = document.getElementById("storeDetailRun");
      if (panel && !panel.hidden && run && typeof run.focus === "function") {
        run.focus();
        return true;
      }
    }
    const grid = document.getElementById("storeGrid");
    if (grid && typeof grid.querySelector === "function") {
      const button = grid.querySelector('[data-action-for="' + id + '"]');
      if (button && typeof button.focus === "function") {
        button.focus();
        return true;
      }
    }
    const status = document.getElementById(selectedId === id ? "storeDetailStatus" : "storeActionStatus");
    if (status && typeof status.focus === "function") {
      status.focus();
      return true;
    }
    return false;
  }

  function setActionStatus(message) {
    const node = document.getElementById("storeActionStatus");
    if (node) node.textContent = message || "";
    if (selectedId) setDetailStatus(message);
  }

  function reportActionFailure(id, mode, error) {
    const installFailed = mode === "install";
    const message = /^HTTP (401|403)$/.test(error && error.message)
      ? t("store-permission-denied", "Permission denied.") : storeMessage(
      installFailed ? "store-enable-failed" : "store-remove-failed",
      installFailed
        ? "The store could not enable this app. Try again."
        : "The store could not remove this app. Try again.",
      error && error.message
    );
    if (installFailed) console.error("[gb-store] App install request failed:", error);
    else console.error("[gb-store] App uninstall request failed:", error);
    render();
    setActionStatus(message);
    if (window.GBToasts && window.GBToasts.show) {
      window.GBToasts.show("Store", message, "error");
    }
    focusAction(id);
  }

  function runEntryAction(id, title, mode, request) {
    if (!id) return Promise.resolve(false);
    if (pendingActions[id]) return pendingActions[id];
    const shouldExist = mode === "install";
    const initial = readInstalledState();
    if (!initial.ok) {
      reportActionFailure(id, mode, new Error("Local storage is unavailable"));
      return Promise.resolve(false);
    }
    const exists = initial.list.indexOf(id) !== -1;
    if (exists === shouldExist) {
      render();
      return Promise.resolve(false);
    }
    markActionPending(id, mode);
    const task = Promise.resolve()
      .then(function () { return request(); })
      .then(function (body) {
        if (body && typeof body.installs === "number") serverInstalls[id] = body.installs;
        const mutation = mutateInstalled(id, shouldExist);
        if (!mutation.ok) throw new Error("Installed apps could not be saved");
        if (!mutation.changed) {
          render();
          return false;
        }
        setActionStatus("");
        render();
        if (mode === "install") {
          window.dispatchEvent(new CustomEvent("gb-app-installed", { detail: { id: id, title: title } }));
          window.dispatchEvent(new CustomEvent("gb-launcher-pin-request", { detail: { kind: "app", appId: id } }));
          render();
        } else {
          if (isPinned(id)) setPinnedLocal(id, false);
          window.dispatchEvent(new CustomEvent("gb-app-uninstalled", { detail: { id: id, title: title } }));
          focusAction(id);
        }
        return true;
      })
      .catch(function (error) {
        reportActionFailure(id, mode, error);
        return false;
      });
    pendingActions[id] = task;
    return task.then(function (result) {
      delete pendingActions[id];
      return result;
    }, function (error) {
      delete pendingActions[id];
      throw error;
    });
  }

  function install(id, title) {
    return runEntryAction(id, title, "install", function () {
      return fetch("/api/apps/install", {
        method: "POST",
        headers: writeHeaders(),
        body: JSON.stringify({ app_id: id }),
      }).then(function (r) {
        if (!r.ok) throw new Error("HTTP " + r.status);
        return ack(r, id);
      });
    });
  }

  function uninstall(id, title) {
    return runEntryAction(id, title, "uninstall", function () {
      return fetch("/api/apps/uninstall", {
        method: "POST",
        headers: writeHeaders(),
        body: JSON.stringify({ app_id: id }),
      }).then(function (r) {
        if (r.status === 404 || r.status === 405) {
          // Install state is owned by this browser; an older server has no
          // uninstall route, so the local list is the acknowledgment.
          return { ok: true, localOnly: true };
        }
        if (!r.ok) throw new Error("HTTP " + r.status);
        return ack(r, id);
      });
    });
  }

  function setPinned(id, nextPinned) {
    if (!id) return Promise.resolve(false);
    if (pendingPins[id]) return pendingPins[id];
    if (isPinned(id) === nextPinned) return Promise.resolve(false);
    const task = fetch("/api/apps/pin", {
      method: "POST",
      headers: writeHeaders(),
      body: JSON.stringify({ app_id: id, pinned: nextPinned }),
    }).then(function (r) {
      if (r.status === 404 || r.status === 405) return { ok: true, localOnly: true };
      if (!r.ok) throw new Error("HTTP " + r.status);
      return ack(r, id);
    }).then(function (body) {
      if (body && typeof body.installs === "number") serverInstalls[id] = body.installs;
      if (!setPinnedLocal(id, nextPinned)) throw new Error("Pin state could not be saved");
      const message = nextPinned
        ? t("store-pinned-status", "Pinned to your launcher.")
        : t("store-unpinned-status", "Removed from your launcher.");
      render();
      setActionStatus(message);
      focusAction(id);
      return true;
    }).catch(function (error) {
      const message = /^HTTP (401|403)$/.test(error && error.message)
        ? t("store-permission-denied", "Permission denied.")
        : nextPinned ? t("store-pin-failed", "The store could not pin this app. Try again.")
        : t("store-unpin-failed", "The store could not unpin this app. Try again.");
      if (window.gbLogError) window.gbLogError(error, "storePin");
      else console.error("[gb-store] Pin request failed:", error);
      setActionStatus(message);
      if (window.GBToasts && window.GBToasts.show) window.GBToasts.show("Store", message, "error");
      return false;
    });
    pendingPins[id] = task;
    return task.then(function (result) {
      delete pendingPins[id];
      return result;
    }, function (error) {
      delete pendingPins[id];
      throw error;
    });
  }

  // #3541 — a preview answers "would this open?" from the catalog contract.
  function openVerdict(app) { return window.GBStoreOpenability.verdict(app); }
  function blockerLabel(app, verdict) { return window.GBStoreOpenability.label(app, verdict); }

  // Launch the surface itself. Installation is a launcher concern, so a
  // preview can open an app without pinning it first.
  function launch(app) {
    if (!app.url) {
      setDetailStatus(blockerLabel(app, openVerdict(app)));
      return;
    }
    if (window.WindowManager) {
      // #3555 — open through the shared deep-link resolver so an alias/removed
      // id and the auth/preview gates behave exactly as in the launcher.
      if (typeof window.WindowManager.openDeepLink === "function") {
        window.WindowManager.openDeepLink(app.id, app.deep_link_params || {});
        return;
      }
      window.WindowManager.open(app.id, app.title, "");
      const sep = app.url.indexOf("?") === -1 ? "?" : "&";
      fetch(app.url + sep + "_=" + Date.now())
        .then(function (r) {
          if (!r.ok) throw new Error('HTTP ' + r.status);
          return r.text();
        })
        .then(function (html) {
          const body = document.getElementById("window-body-" + app.id);
          if (body && window.WindowManager._injectBodyContent) {
            window.WindowManager._injectBodyContent(app.id, html);
          }
        })
        .catch(function (err) {
          console.error("[gb-store] Failed to load app content:", err);
          if (window.GBToasts && window.GBToasts.show) window.GBToasts.show('Store', 'Failed to open app: ' + (err && err.message ? err.message : 'error'), 'error');
        });
    } else {
      var w = window.GBOpen.external(app.url); if (w) { try { w.opener = null; } catch (e) { window.gbLogError ? gbLogError(e, "openApp") : console.error("openApp", e); } }
    }
  }

  function openApp(app) {
    const action = actionFor(app);
    if (action.key !== "open") {
      runAction(app);
      return;
    }
    launch(app);
  }

  function previewApp(app) {
    const verdict = openVerdict(app);
    if (!verdict.openable) { setDetailStatus(blockerLabel(app, verdict)); return; }
    setDetailStatus(t("store-preview-opening", "Opening a preview of {name}…", { name: app.title }));
    launch(app);
  }

  function restoreLayout(layout) {
    if (!layout || layout.ok !== true || !Array.isArray(layout.installed) ||
        !Array.isArray(layout.pinned)) return;
    try {
      // Restore only a fresh profile. An explicit empty list is a user choice.
      if (window.localStorage.getItem(STORAGE_KEY) !== null) return;
      const ids = catalog.filter(app => layout.installed.includes(app.id) &&
        openVerdict(app).openable).map(app => app.id);
      if (!ids.length || !writeInstalledState(ids).ok) return;
      if (window.localStorage.getItem(PIN_STORAGE_KEY) === null) {
        ids.filter(id => layout.pinned.includes(id)).forEach(id => setPinnedLocal(id, true));
      }
    } catch (error) {
      logStoreError(error, "restoreLayout");
    }
  }

  function loadCatalog() {
    const grid = document.getElementById("storeGrid");
    if (!grid) return;
    catalogStatus = "loading";
    grid.innerHTML = '<div class="store-loading" role="status" aria-live="polite">' +
      escapeHtml(t("store-loading", "Loading the store…")) + "</div>";
    Promise.all([
      fetch("/api/apps/catalog").then(function (r) {
        if (!r.ok) throw new Error("HTTP " + r.status);
        return r.json();
      }),
      fetch("/api/apps/install/stats").then(function (r) { return r.json(); }).catch(function () { return { installs: {} }; }),
      fetch("/api/apps/pin").then(r => r.ok ? r.json() : null).catch(() => null),
    ])
      .then(function (results) {
        const data = results[0];
        const stats = results[1] || {};
        serverInstalls = stats.installs || {};
        if (!data || !Array.isArray(data.apps)) throw new Error("Invalid catalog response");
        catalogLabels = data.labels && typeof data.labels === "object" ? data.labels : {};
        catalog = data.apps
          // #3555 — internal/admin stay deep-link only, never installable.
          .filter(function (a, index, all) {
            if (!a || !a.id || all.findIndex(function (b) { return b && b.id === a.id; }) !== index ||
                a.discoverable === false) return false;
            if (a.internal === true || a.launcher_visibility === "internal" ||
                a.admin === true || a.launcher_visibility === "admin") return false;
            return a.enabled !== false || a.preview === true || a.installed === true;
          })
          .map(function (a) {
            var deepLinkValues = {};
            if (a.deep_link_params && typeof a.deep_link_params === "object" &&
                !Array.isArray(a.deep_link_params)) {
              Object.keys(a.deep_link_params).forEach(function (key) {
                var value = a.deep_link_params[key];
                if (value !== undefined && value !== null && String(value).trim() !== "") {
                  deepLinkValues[key] = value;
                }
              });
            }
            return {
              id: a.id,
              title: a.title,
              category: a.category,
              color: a.color,
              url: a.url,
              description: a.description,
              keywords: a.keywords,
              icon: a.icon,
              enabled: a.enabled === true,
              installed: a.installed === true,
              preview: a.preview === true,
              hidden: a.hidden === true,
              compiled: a.compiled !== false,
              available: a.available !== false,
              // #3541 — the launch verdict travels with the catalog so the
              // preview explains why an app cannot open before install.
              openable: a.openable !== false,
              open_blocker: a.open_blocker || "",
              requires: a.requires || null,
              unavailable_reason: a.unavailable_reason || "",
              commands: Array.isArray(a.commands) ? a.commands : [],
              deep_link_params: deepLinkValues,
            };
          });
        restoreLayout(results[2]);
        renderCats();
        catalogStatus = "ready";
        render();
      })
      .catch(function (error) {
        catalogStatus = "error";
        renderCatalogError(grid, error);
      });
  }

  function renderCatalogError(grid, error) {
    if (!grid) return;
    grid.innerHTML =
      '<div class="store-empty store-error" role="alert">' +
      '<p>' + escapeHtml(t("store-catalog-error", "The store catalog could not be loaded.")) + "</p>" +
      '<button type="button" class="store-retry-btn" id="storeCatalogRetry">' +
      escapeHtml(t("action-retry", "Retry")) +
      "</button></div>";
    const retry = document.getElementById("storeCatalogRetry");
    if (retry) {
      retry.addEventListener("click", function () {
        retry.disabled = true;
        loadCatalog();
      });
      retry.focus();
    }
    if (window.gbLogError && error) window.gbLogError(error, "storeCatalog");
  }

  function renderCats() {
    const nav = document.getElementById("storeCats");
    if (nav && window.GBStoreNav) {
      window.GBStoreNav.render(nav, catalog, activeCat, function (cat) {
        activeCat = cat;
        renderCats();
        render();
      }, catalogLabels);
    }
  }

  function render() {
    const grid = document.getElementById("storeGrid");
    if (!grid) return;
    if (catalogStatus !== "ready") return;
    const q = query.toLowerCase();
    const search = window.GBStoreSearch;
    const entries = search
      ? search.filter(catalog, activeCat, query)
      : catalog.filter(function (a) {
          if (activeCat !== "all" && a.category !== activeCat) return false;
          if (!q) return true;
          return (a.title + " " + a.description + " " + a.keywords).toLowerCase().indexOf(q) !== -1;
        }).map(function (a) { return { app: a, match: null }; });
    if (!entries.length) {
      grid.innerHTML = '<div class="store-empty">' + escapeHtml(t("store-empty-search", "No apps match your search.")) + "</div>";
      if (selectedId) closeDetail();
      return;
    }
    grid.innerHTML = entries
      .map(function (entry) {
        const a = entry.app;
        const action = actionFor(a);
        const verdict = openVerdict(a);
        const count = serverInstalls[a.id] || 0;
        const iconColor = safeColor(a.color);
        const iconMarkup = safeIcon(a.icon);
        const matched = search ? search.renderMatch(a, entry.match, verdict, blockerLabel) : "";
        const installed = installedNow(a.id);
        const pinned = installed && isPinned(a.id);
        return (
          '<div class="store-card" data-detail="' + escapeHtml(a.id) + '" tabindex="0">' +
          '<div class="store-card-top">' +
          '<div class="store-app-icon" style="background:color-mix(in srgb, ' + iconColor + ' 14%, transparent);color:' + iconColor + '"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">' + iconMarkup + "</svg></div>" +
          '<div><div class="store-app-name">' + escapeHtml(a.title) + '</div><div class="store-app-cat">' + escapeHtml(a.category) + "</div>" + matched + "</div>" +
          "</div>" +
          '<div class="store-app-desc">' + escapeHtml(a.description || "") + "</div>" +
          (verdict.openable ? "" : '<div class="store-app-blocked">' + escapeHtml(blockerLabel(a, verdict)) + "</div>") +
          '<div class="store-card-actions">' +
          '<button class="store-detail-btn" type="button" data-detail="' + escapeHtml(a.id) + '">' + escapeHtml(t("store-action-details", "Details")) + '</button>' +
          '<button class="store-install-btn' + (action.disabled ? " is-disabled" : "") + '" data-action-for="' + escapeHtml(a.id) + '"' + (action.disabled ? " disabled" : "") + '>' + escapeHtml(actionLabel(action)) + '</button>' +
          (installed
            ? '<button class="store-remove-btn" type="button" data-remove-for="' + escapeHtml(a.id) + '">' + escapeHtml(t("store-action-remove", "Remove")) + '</button>' +
              '<button class="store-pin-btn" type="button" data-pin-for="' + escapeHtml(a.id) + '" aria-pressed="' + (pinned ? "true" : "false") + '">' + escapeHtml(pinLabel(pinned)) + '</button>'
            : "") +
          '<span class="store-installs">' + (count === 1 ? escapeHtml(t("store-one-install", "1 install")) :
            count ? escapeHtml(t("store-installs", "{count} installs", { count: count })) : "") + "</span>" +
          "</div>" +
          "</div>"
        );
      })
      .join("");
    Array.from(grid.querySelectorAll("[data-action-for]")).forEach(function (btn) {
      btn.addEventListener("click", function (event) {
        event.stopPropagation();
        const app = catalog.find(function (a) { return a.id === btn.dataset.actionFor; });
        if (app) runAction(app);
      });
    });
    Array.from(grid.querySelectorAll("[data-remove-for]")).forEach(function (btn) {
      btn.addEventListener("click", function (event) {
        event.stopPropagation();
        const app = catalog.find(function (a) { return a.id === btn.dataset.removeFor; });
        if (app) uninstall(app.id, app.title);
      });
    });
    Array.from(grid.querySelectorAll("[data-pin-for]")).forEach(function (btn) {
      btn.addEventListener("click", function (event) {
        event.stopPropagation();
        const id = btn.dataset.pinFor;
        if (id) setPinned(id, !isPinned(id));
      });
    });
    Array.from(grid.querySelectorAll("[data-match-open]")).forEach(function (btn) {
      btn.addEventListener("click", function (event) {
        event.stopPropagation();
        const app = catalog.find(function (a) { return a.id === btn.dataset.matchOpen; });
        if (app && openVerdict(app).openable) launch(app);
      });
    });
    Array.from(grid.querySelectorAll(".store-detail-btn")).forEach(function (node) {
      node.addEventListener("click", function (event) {
        event.stopPropagation();
        const app = catalog.find(function (a) { return a.id === node.dataset.detail; });
        if (app) {
          renderDetail(app, node);
        }
      });
    });
    Array.from(grid.querySelectorAll(".store-card")).forEach(function (node) {
      node.addEventListener("click", function (event) {
        if (event && event.target && event.target.closest && event.target.closest("button")) return;
        const id = node.dataset.detail;
        const app = catalog.find(function (a) { return a.id === id; });
        if (app) {
          renderDetail(app, node);
        }
      });
      node.addEventListener("keydown", function (event) {
        if (!event || (event.key !== "Enter" && event.key !== " " && event.key !== "Spacebar")) return;
        if (event.target && event.target !== node) return;
        event.preventDefault();
        const id = node.dataset.detail;
        const app = catalog.find(function (a) { return a.id === id; });
        if (app) {
          renderDetail(app, node);
        }
      });
    });
    if (selectedId) {
      const current = entries.map(function (entry) { return entry.app; })
        .find(function (a) { return a.id === selectedId; });
      if (current) renderDetail(current); else closeDetail();
    }
  }

  function runAction(app) {
    const action = actionFor(app);
    if (action.key === "open") openApp(app);
    else if (action.key === "enable") install(app.id, app.title);
    else if (action.key === "request") {
      if (!detailNode() || detailNode().hidden || selectedId !== app.id) renderDetail(app);
      const status = t("store-request-hint",
        "This app is available on request. Ask an administrator to enable it for this account.");
      setDetailStatus(status);
      const node = document.getElementById("storeDetailStatus");
      if (node) node.focus();
    } else {
      setDetailStatus(blockerLabel(app, openVerdict(app)));
    }
  }

  function detailNode() {
    return document.getElementById("storeDetail");
  }

  function setDetailStatus(message) {
    const node = document.getElementById("storeDetailStatus");
    if (node) node.textContent = message || "";
  }

  function renderDetail(app, opener) {
    const panel = detailNode();
    if (!panel) return;
    selectedId = app.id;
    panel.hidden = false;
    panel.setAttribute("aria-label", app.title);
    const action = actionFor(app);
    const verdict = openVerdict(app);
    const openText = verdict.openable ? t("common-yes", "Yes") : t("common-no", "No") + " — " + blockerLabel(app, verdict);
    const commands = (app.commands || []).filter(function (cmd) { return cmd && cmd.name; }).slice(0, 8);
    panel.innerHTML =
      '<div class="store-detail-head">' +
      '<h2 id="storeDetailTitle">' + escapeHtml(app.title) + "</h2>" +
      '<button type="button" class="store-detail-close" id="storeDetailClose" aria-label="' + escapeHtml(t("action-close", "Close")) + '">&times;</button>' +
      "</div>" +
      '<p class="store-detail-desc">' + escapeHtml(app.description || "") + "</p>" +
      '<dl class="store-detail-meta">' +
      "<dt>" + escapeHtml(t("store-detail-category", "Category")) + "</dt><dd>" + escapeHtml(app.category) + "</dd>" +
      "<dt>" + escapeHtml(t("store-detail-state", "State")) + "</dt><dd>" + escapeHtml(actionLabel(action)) + "</dd>" +
      "<dt>" + escapeHtml(t("store-detail-openable", "Can open")) + '</dt><dd class="store-detail-openable ' + (verdict.openable ? "is-open" : "is-blocked") + '">' + escapeHtml(openText) + "</dd>" +
      "</dl>" +
      (app.requires ? '<p class="store-detail-req">' + escapeHtml(t("store-detail-requires", "Requires: {name}", { name: typeof app.requires === "string" ? app.requires : (app.requires.id || app.requires.component || "") })) + "</p>" : "") +
      '<h3 class="store-detail-sub">' + escapeHtml(t("store-detail-commands", "Available commands")) + "</h3>" +
      (commands.length
        ? '<ul class="store-detail-commands">' + commands.map(function (cmd) {
            return "<li><strong>" + escapeHtml(cmd.label || cmd.name) + "</strong><span>" + escapeHtml(cmd.summary || cmd.name) + "</span></li>";
          }).join("") + "</ul>"
        : '<p class="store-detail-muted">' + escapeHtml(t("store-detail-no-commands", "No command is published for this app.")) + "</p>") +
      '<div class="store-detail-actions">' +
      '<button type="button" class="store-detail-btn" id="storeDetailPreview"' +
      (verdict.openable ? "" : ' disabled title="' + escapeHtml(blockerLabel(app, verdict)) + '"') + ">" +
      escapeHtml(t("store-action-preview", "Preview")) + "</button>" +
      (action.key === "open"
        ? '<button type="button" class="store-install-btn" id="storeDetailRun">' + escapeHtml(t("store-action-open", "Open")) + "</button>"
        : '<button type="button" class="store-install-btn' + (action.disabled ? " is-disabled" : "") + '" id="storeDetailRun"' + (action.disabled ? " disabled" : "") + ">" + escapeHtml(actionLabel(action)) + "</button>") +
      (installedNow(app.id)
        ? '<button type="button" class="store-remove-btn" id="storeDetailRemove">' + escapeHtml(t("store-action-remove", "Remove")) + "</button>" +
          '<button type="button" class="store-pin-btn" id="storeDetailPin" aria-pressed="' + (isPinned(app.id) ? "true" : "false") + '">' + escapeHtml(pinLabel(isPinned(app.id))) + "</button>"
        : "") +
      '<button type="button" class="store-detail-btn" id="storeDetailAsk">' + escapeHtml(t("store-detail-ask", "What can I do with this app?")) + "</button>" +
      "</div>" +
      '<p class="store-detail-status" id="storeDetailStatus" role="status" aria-live="polite" tabindex="-1"></p>';
    const close = document.getElementById("storeDetailClose");
    if (close) close.addEventListener("click", closeDetail);
    const run = document.getElementById("storeDetailRun");
    if (run) run.addEventListener("click", function () { runAction(app); });
    const remove = document.getElementById("storeDetailRemove");
    if (remove) remove.addEventListener("click", function () { uninstall(app.id, app.title); });
    const pin = document.getElementById("storeDetailPin");
    if (pin) pin.addEventListener("click", function () { setPinned(app.id, !isPinned(app.id)); });
    const preview = document.getElementById("storeDetailPreview");
    if (preview) preview.addEventListener("click", function () { previewApp(app); });
    const ask = document.getElementById("storeDetailAsk");
    if (ask) ask.addEventListener("click", function () { askAbout(app); });
    setDetailStatus("");
    if (opener) {
      detailOpener = opener;
      if (close && typeof close.focus === "function") close.focus();
    }
  }

  function closeDetail() {
    const panel = detailNode();
    const previous = selectedId;
    if (panel) {
      panel.hidden = true;
      panel.innerHTML = "";
    }
    selectedId = null;
    const grid = document.getElementById("storeGrid");
    const card = grid && previous ? grid.querySelector('[data-detail="' + previous + '"]') : null;
    if (card && typeof card.focus === "function") {
      card.focus();
      detailOpener = null;
      return;
    }
    if (detailOpener && detailOpener.isConnected) {
      detailOpener.focus();
      detailOpener = null;
      return;
    }
    if (detailOpener && typeof detailOpener.focus === "function") {
      detailOpener.focus();
    }
    detailOpener = null;
  }

  function askAbout(app) {
    if (!window.GBEntityChat || typeof window.GBEntityChat.open !== "function") {
      setDetailStatus(t("store-chat-unavailable",
        "Chat is not available here. Open Chat from the desktop to ask about this app."));
      return;
    }
    // Only the public catalog entry leaves the app. Chat never installs,
    // enables or changes access here.
    window.GBEntityChat.open({
      app: "store",
      title: t("store-detail-ask", "What can I do with this app?"),
      question: t("store-detail-ask-question", "What can I do with this app, and which commands does it provide?"),
      context: { label: t("store-detail-context", "App: {name}", { name: app.title }) },
      resolve: function () {
        return { allowed: !!detailNode() && !detailNode().hidden };
      }
    });
  }

  function escapeHtml(s) {
    return String(s).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
  }

  // Catalog presentation fields are rendered into an HTML fragment below.
  // Keep the shipped SVG glyphs working while refusing arbitrary markup or
  // CSS declarations from a malformed/third-party catalog entry.
  function safeIcon(value) {
    const source = String(value == null ? "" : value).trim();
    if (!source) return "";
    const allowedTags = {
      path: true, circle: true, line: true, rect: true,
      polyline: true, polygon: true, ellipse: true,
    };
    const allowedAttrs = {
      d: true, cx: true, cy: true, r: true, x: true, y: true,
      x1: true, y1: true, x2: true, y2: true, points: true,
      rx: true, ry: true, fill: true, stroke: true,
      "stroke-width": true, "stroke-linecap": true,
      "stroke-linejoin": true, "fill-rule": true, "clip-rule": true,
    };
    const tagPattern = /<([a-z][a-z0-9:-]*)\s*([^<>]*?)\/>/gi;
    let cursor = 0;
    let output = "";
    let tag;
    while ((tag = tagPattern.exec(source))) {
      if (tag.index !== cursor || !allowedTags[tag[1].toLowerCase()]) return "";
      const attrs = tag[2];
      const attrPattern = /([a-z][a-z0-9:-]*)\s*=\s*"([^\"]*)"/gi;
      let attrCursor = 0;
      let attr;
      while ((attr = attrPattern.exec(attrs))) {
        if (attrs.slice(attrCursor, attr.index).trim()) return "";
        if (!allowedAttrs[attr[1].toLowerCase()] || /[<>&]/.test(attr[2])) return "";
        attrCursor = attrPattern.lastIndex;
      }
      if (attrs.slice(attrCursor).trim()) return "";
      output += tag[0];
      cursor = tagPattern.lastIndex;
    }
    return output && cursor === source.length ? output : "";
  }

  function safeColor(value) {
    const color = String(value == null ? "" : value).trim();
    return /^#[0-9a-f]{3,8}$/i.test(color) ? color : "var(--id-accent)";
  }

  function safeToggleClass(el, cls, on) {
    if (!el || !el.classList) return;
    if (on) el.classList.add(cls);
    else el.classList.remove(cls);
  }

  function bootStore() {
    const search = document.getElementById("storeSearch");
    if (search && !search.dataset.gbStoreInit) {
      search.dataset.gbStoreInit = "1";
      search.addEventListener("input", function () {
        query = search.value.trim();
        render();
      });
      search.addEventListener("keydown", function (event) {
        if (event.key === "Enter") event.preventDefault();
      });
    }
    loadCatalog();
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", bootStore, { once: true });
  } else {
    bootStore();
  }

  window.GBAppStore = { loadCatalog: loadCatalog, render: render, install: install, uninstall: uninstall, isInstalled: isInstalled, openability: openVerdict };
})();
