(function (window) {
  "use strict";

  // #4179 — one desktop catalog shared by the launcher, packaging checks and
  // Settings -> File associations. The suite registry remains the source of
  // truth for app identity, route, icon and category; this module derives the
  // installed-app list with one explicit eligibility policy.
  var CORE_EXCLUDED = { settings: true, about: true, auth: true };
  var CONTEXTUAL_EXCLUDED = { preview: true, minutes: true };
  var ADMIN_EXCLUDED = { events: true, plugins: true };
  var PRODUCT_HIDDEN = { research: true };

  function t(key, fallback, vars) {
    if (window.gbT && typeof window.gbT === "function") {
      try {
        var value = window.gbT(key, fallback, vars);
        if (value) return value;
      } catch (e) {}
    }
    var text = fallback || key;
    if (vars) {
      Object.keys(vars).forEach(function (name) {
        text = text.split("{" + name + "}").join(String(vars[name]));
      });
    }
    return text;
  }

  function registry() {
    var wm = window.__GBWindowManager;
    if (wm && Array.isArray(wm.APPS_REGISTRY)) return wm.APPS_REGISTRY;
    if (Array.isArray(window.APPS_REGISTRY)) return window.APPS_REGISTRY;
    return [];
  }

  // Explicit per-entry override first; otherwise the shared policy. Filtering
  // out every `system` category would incorrectly drop Photos and Calculator.
  function desktopExclusionReason(app) {
    if (!app || typeof app !== "object") return "missing";
    var id = String(app.id || "");
    if (!id) return "missing-id";
    if (app.desktop_entry === false) return "explicitly-excluded";
    if (CORE_EXCLUDED[id]) return "core-surface";
    if (app.id === "auth") return "authentication";
    if (CONTEXTUAL_EXCLUDED[id] || app.internal === true ||
        app.launcher_visibility === "internal") return "contextual-internal";
    if (ADMIN_EXCLUDED[id] || app.admin === true ||
        app.launcher_visibility === "admin") return "administrative";
    if (app.toolwindow === true || app.tool === true) return "toolwindow";
    if (PRODUCT_HIDDEN[id] || app.hidden === true) return "hidden";
    if (app.compiled === false) return "not-compiled";
    if (typeof app.hxGet !== "string" || !app.hxGet.trim()) return "missing-route";
    return "";
  }

  function isDesktopEligible(app) {
    return desktopExclusionReason(app) === "";
  }

  function canonicalId(id) {
    return String(id || "");
  }

  function displayName(app) {
    if (!app) return "";
    if (app.titleKey) return t(app.titleKey, app.title || app.id);
    if (app.id && window.gbT) {
      return t("app-" + app.id + "-name", app.title || app.id);
    }
    return app.title || app.id || "";
  }

  function desktopEntry(app) {
    return {
      id: app.id,
      titleKey: "app-" + app.id + "-name",
      title: app.title || app.id,
      displayName: displayName(app),
      category: app.category || "system",
      color: app.color || "#88ccff",
      icon: app.icon || "",
      route: app.hxGet,
      launcher_default: app.launcher_default !== false,
      desktop_entry: true,
    };
  }

  function desktopApps(source, options) {
    var opts = options || {};
    var apps = Array.isArray(source) ? source : registry();
    var byId = {};
    var result = [];
    apps.forEach(function (app) {
      if (!app || !app.id) return;
      if (byId[app.id]) return;
      byId[app.id] = true;
      if (desktopExclusionReason(app)) return;
      // An installed app is not the same as account visibility. The launcher
      // and activation still recheck permissions through WM.appAccessReason.
      result.push(desktopEntry(app));
    });
    result.sort(function (a, b) { return a.id.localeCompare(b.id); });
    if (opts.includeHidden === true) return result;
    return result;
  }

  function appsById(source) {
    var map = {};
    desktopApps(source).forEach(function (app) { map[app.id] = app; });
    return map;
  }

  // File association inventory (#4179). Each row tracks extension, MIME type,
  // UTI, destination app and tested capability. Formats that are not
  // implemented are present with available=false and a reason so the UI can
  // disable them honestly instead of advertising a broken handler.
  var FAMILIES = [
    { id: "documents", nameKey: "file-assoc-family-documents", fallback: "Documents", target: "docs" },
    { id: "spreadsheets", nameKey: "file-assoc-family-spreadsheets", fallback: "Spreadsheets", target: "sheet" },
    { id: "presentations", nameKey: "file-assoc-family-presentations", fallback: "Presentations", target: "slides" },
    { id: "images", nameKey: "file-assoc-family-images", fallback: "Images", target: "photos" },
  ];

  var FORMATS = [
    // Documents — Docs
    { ext: "docx", mime: "application/vnd.openxmlformats-officedocument.wordprocessingml.document", uti: "org.openxmlformats.wordprocessingml.document", family: "documents", target: "docs", capability: "editable", available: true },
    { ext: "doc", mime: "application/msword", uti: "com.microsoft.word.doc", family: "documents", target: "docs", capability: "imported", available: true },
    { ext: "odt", mime: "application/vnd.oasis.opendocument.text", uti: "org.oasis-open.opendocument.text", family: "documents", target: "docs", capability: "imported", available: true },
    { ext: "rtf", mime: "application/rtf", uti: "public.rtf", family: "documents", target: "docs", capability: "imported", available: true },
    { ext: "txt", mime: "text/plain", uti: "public.plain-text", family: "documents", target: "docs", capability: "editable", available: true },
    { ext: "md", mime: "text/markdown", uti: "net.daringfireball.markdown", family: "documents", target: "docs", capability: "editable", available: true },
    { ext: "pdf", mime: "application/pdf", uti: "com.adobe.pdf", family: "documents", target: "docs", capability: "view-only", available: false, reason: "PDF opening is not available in Docs yet." },
    // Spreadsheets — Sheets
    { ext: "xlsx", mime: "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet", uti: "org.openxmlformats.spreadsheetml.sheet", family: "spreadsheets", target: "sheet", capability: "editable", available: true },
    { ext: "xls", mime: "application/vnd.ms-excel", uti: "com.microsoft.excel.xls", family: "spreadsheets", target: "sheet", capability: "imported", available: true },
    { ext: "ods", mime: "application/vnd.oasis.opendocument.spreadsheet", uti: "org.oasis-open.opendocument.spreadsheet", family: "spreadsheets", target: "sheet", capability: "imported", available: true },
    { ext: "csv", mime: "text/csv", uti: "public.comma-separated-values-text", family: "spreadsheets", target: "sheet", capability: "editable", available: true },
    { ext: "tsv", mime: "text/tab-separated-values", uti: "public.tab-separated-values-text", family: "spreadsheets", target: "sheet", capability: "editable", available: true },
    { ext: "xlsb", mime: "application/vnd.ms-excel.sheet.binary.macroEnabled.12", uti: "com.microsoft.excel.sheet.binary.macroenabled.12", family: "spreadsheets", target: "sheet", capability: "imported", available: false, reason: "Binary Excel workbooks (.xlsb) are not supported yet." },
    // Presentations — Slides
    { ext: "pptx", mime: "application/vnd.openxmlformats-officedocument.presentationml.presentation", uti: "org.openxmlformats.presentationml.presentation", family: "presentations", target: "slides", capability: "editable", available: true },
    { ext: "ppt", mime: "application/vnd.ms-powerpoint", uti: "com.microsoft.powerpoint.ppt", family: "presentations", target: "slides", capability: "imported", available: true },
    { ext: "odp", mime: "application/vnd.oasis.opendocument.presentation", uti: "org.oasis-open.opendocument.presentation", family: "presentations", target: "slides", capability: "imported", available: true },
    { ext: "ppsx", mime: "application/vnd.openxmlformats-officedocument.presentationml.slideshow", uti: "org.openxmlformats.presentationml.slideshow", family: "presentations", target: "slides", capability: "view-only", available: false, reason: "Slideshow files (.ppsx) are not supported yet." },
    // Images — Photos
    { ext: "jpg", mime: "image/jpeg", uti: "public.jpeg", family: "images", target: "photos", capability: "editable", available: true },
    { ext: "jpeg", mime: "image/jpeg", uti: "public.jpeg", family: "images", target: "photos", capability: "editable", available: true },
    { ext: "png", mime: "image/png", uti: "public.png", family: "images", target: "photos", capability: "editable", available: true },
    { ext: "gif", mime: "image/gif", uti: "com.compuserve.gif", family: "images", target: "photos", capability: "view-only", available: true },
    { ext: "webp", mime: "image/webp", uti: "org.webmproject.webp", family: "images", target: "photos", capability: "editable", available: true },
    { ext: "bmp", mime: "image/bmp", uti: "com.microsoft.bmp", family: "images", target: "photos", capability: "imported", available: true },
    { ext: "tiff", mime: "image/tiff", uti: "public.tiff", family: "images", target: "photos", capability: "imported", available: true },
    { ext: "tif", mime: "image/tiff", uti: "public.tiff", family: "images", target: "photos", capability: "imported", available: true },
    { ext: "svg", mime: "image/svg+xml", uti: "public.svg-image", family: "images", target: "photos", capability: "view-only", available: true },
    { ext: "heic", mime: "image/heic", uti: "public.heic", family: "images", target: "photos", capability: "imported", available: true },
    { ext: "avif", mime: "image/avif", uti: "public.avif", family: "images", target: "photos", capability: "editable", available: true },
    { ext: "raw", mime: "image/x-dcraw", uti: "public.camera-raw-image", family: "images", target: "photos", capability: "imported", available: false, reason: "Camera RAW photos are not supported yet." },
  ];

  var FALLBACK_APPS = {
    docs: { id: "docs", title: "Docs", icon: "", color: "#3b82f6" },
    sheet: { id: "sheet", title: "Sheets", icon: "", color: "#0f9d58" },
    slides: { id: "slides", title: "Slides", icon: "", color: "#f97316" },
    photos: { id: "photos", title: "Photos", icon: "", color: "#ec4899" },
  };

  function targetAppInfo(appId, appMap) {
    var map = appMap || appsById();
    var info = map[appId];
    if (info) return info;
    var fallback = FALLBACK_APPS[appId];
    if (!fallback) return null;
    return {
      id: fallback.id,
      title: fallback.title,
      displayName: t("app-" + fallback.id + "-name", fallback.title),
      icon: fallback.icon,
      color: fallback.color,
      category: "office",
    };
  }

  function formats() {
    return FORMATS.map(function (row) {
      return Object.assign({}, row);
    });
  }

  function formatKey(value) {
    var text = String(value == null ? "" : value).trim().toLowerCase();
    if (!text) return "";
    var base = text.replace(/^.*[\\/]/, "");
    var dot = base.lastIndexOf(".");
    if (dot === -1) return "";
    return base.slice(dot + 1).replace(/[^a-z0-9]+/g, "");
  }

  function formatForPath(path) {
    var ext = formatKey(path);
    if (!ext) return null;
    for (var i = 0; i < FORMATS.length; i += 1) {
      if (FORMATS[i].ext === ext) return Object.assign({}, FORMATS[i]);
    }
    return null;
  }

  function formatForExtension(ext) {
    return formatForPath("." + String(ext || ""));
  }

  function formatGroups(appMap) {
    return FAMILIES.map(function (family) {
      var items = FORMATS.filter(function (row) { return row.family === family.id; })
        .map(function (row) {
          return Object.assign({}, row, { targetApp: targetAppInfo(row.target, appMap) });
        });
      return {
        id: family.id,
        label: t(family.nameKey, family.fallback),
        nameKey: family.nameKey,
        target: targetAppInfo(family.target, appMap),
        formats: items,
        selectable: items.filter(function (row) { return row.available === true; }),
      };
    });
  }

  function mimeTypesForApp(appId) {
    var seen = {};
    var out = [];
    FORMATS.forEach(function (row) {
      if (row.target !== appId || row.available !== true) return;
      if (seen[row.mime]) return;
      seen[row.mime] = true;
      out.push(row.mime);
    });
    return out;
  }

  // Route file events through one dispatcher. Paths are opaque values: the UI
  // never interpolates them into HTML, a shell command or an eval string.
  function planFileOpen(paths) {
    var plan = [];
    (paths || []).forEach(function (path) {
      var raw = typeof path === "string" ? path : String(path == null ? "" : path);
      var format = formatForPath(raw);
      if (!format) {
        plan.push({ path: raw, ok: false, reason: "unsupported-extension", message: t("file-assoc-error-unsupported", "This file type is not supported.") });
        return;
      }
      if (format.available !== true) {
        plan.push({ path: raw, ok: false, reason: "format-unavailable", format: format, message: format.reason || t("file-assoc-error-unavailable", "This format is not available yet.") });
        return;
      }
      plan.push({ path: raw, ok: true, appId: format.target, format: format });
    });
    return plan;
  }

  function validateCatalog(apps, formatRows) {
    var errors = [];
    var list = Array.isArray(apps) ? apps : desktopApps();
    var ids = {};
    list.forEach(function (app) {
      if (!app || !app.id) { errors.push("desktop app without id"); return; }
      if (ids[app.id]) errors.push("duplicate desktop app id: " + app.id);
      ids[app.id] = true;
      if (!app.title) errors.push("desktop app " + app.id + " has no title");
      if (!app.route) errors.push("desktop app " + app.id + " has no route");
      if (!app.icon) errors.push("desktop app " + app.id + " has no icon");
      if (desktopExclusionReason(app)) errors.push("desktop app " + app.id + " is excluded: " + desktopExclusionReason(app));
    });
    var rows = Array.isArray(formatRows) ? formatRows : FORMATS;
    var exts = {};
    rows.forEach(function (row) {
      if (!row || !row.ext) { errors.push("file format without extension"); return; }
      if (!/^[a-z0-9]+$/.test(row.ext)) errors.push("invalid file extension: " + row.ext);
      if (exts[row.ext]) errors.push("duplicate file extension: " + row.ext);
      exts[row.ext] = true;
      if (!row.mime) errors.push("file format " + row.ext + " has no MIME type");
      if (!row.uti) errors.push("file format " + row.ext + " has no UTI");
      if (!row.target) errors.push("file format " + row.ext + " has no target app");
      else if (!ids[row.target] && !FALLBACK_APPS[row.target]) {
        errors.push("file format " + row.ext + " targets an ineligible app: " + row.target);
      }
      if (["editable", "view-only", "imported"].indexOf(row.capability) === -1) {
        errors.push("file format " + row.ext + " has an invalid capability: " + row.capability);
      }
      if (row.available === false && !row.reason) {
        errors.push("unavailable file format " + row.ext + " has no reason");
      }
    });
    return errors;
  }

  function notify(message) {
    if (window.GBToasts && typeof window.GBToasts.show === "function") {
      window.GBToasts.show(message, "", "info");
      return;
    }
    if (window.GBModal && typeof window.GBModal.alert === "function") {
      window.GBModal.alert(message);
    }
  }

  function openAppWithReason(appId, reason) {
    var wm = window.WindowManager;
    if (wm && typeof wm._openAccessDenied === "function") {
      wm._openAccessDenied(appId, appId, {}, reason);
      if (typeof wm._openAccessDenied === "function" && reason === "login") return;
    }
    var message = reason === "login"
      ? t("file-assoc-unavailable-login", "Sign in to open files in this app.")
      : t("file-assoc-unavailable-admin", "This app is not available for the current account.");
    notify(message);
  }

  var delivered = {};
  var hooksRef = {};
  var nativeReady = false;

  function offerFileToApp(item) {
    var hooks = hooksRef;
    var wm = window.WindowManager;
    var reason = wm && wm.appAccessReason ? wm.appAccessReason(item.appId) : "";
    if (reason) {
      openAppWithReason(item.appId, reason);
      return false;
    }
    if (typeof hooks.openFile === "function") {
      hooks.openFile(item.appId, item.path, item.format);
    }
    // Open the app without putting the path into a URL or an HTML string. The
    // app loader receives an opaque event detail and must still ask before
    // importing or uploading a local file.
    if (wm && typeof wm.openDeepLink === "function") {
      wm.openDeepLink(item.appId, {}, {});
    }
    var detail = {
      appId: item.appId,
      path: item.path,
      format: Object.assign({}, item.format),
      source: "desktop-file-association",
      uploadWithoutConsent: false,
    };
    try {
      document.dispatchEvent(new CustomEvent("gb-desktop-open-file", { detail: detail }));
      window.dispatchEvent(new CustomEvent("gb-desktop-open-file", { detail: detail }));
    } catch (e) {}
    return true;
  }

  function dispatchRequest(request, hooks) {
    hooks = hooks || hooksRef || {};
    if (!request || typeof request !== "object") return false;
    var kind = String(request.kind || "");
    function nativeInvoke(command, args) {
      var api = window.GBTAURI;
      if (!api || api.available === false || typeof api.invoke !== "function") return null;
      return api.invoke(command, args || {});
    }
    if (kind === "launcher") {
      var launcherPending = nativeInvoke("desktop_open_launcher_window", {});
      if (launcherPending) {
        launcherPending.catch(function () {
          if (typeof hooks.openLauncher === "function") hooks.openLauncher();
          else if (window.GBLauncher && typeof window.GBLauncher.open === "function") window.GBLauncher.open();
        });
        return true;
      }
      if (typeof hooks.openLauncher === "function") {
        hooks.openLauncher();
        return true;
      }
      if (window.GBLauncher && typeof window.GBLauncher.open === "function") {
        window.GBLauncher.open();
        return true;
      }
      var wm = window.WindowManager;
      if (wm && typeof wm.openStartMenu === "function") wm.openStartMenu();
      return true;
    }
    if (kind === "app") {
      var id = canonicalId(request.appId);
      var known = appsById()[id];
      if (!known) {
        notify(t("file-assoc-error-unknown-app", "This application is not installed in this Desktop Edition."));
        return false;
      }
      var wmApp = window.WindowManager;
      var reason = wmApp && typeof wmApp.appAccessReason === "function" ? wmApp.appAccessReason(id) : "";
      if (reason) {
        openAppWithReason(id, reason);
        return false;
      }
      var appPending = nativeInvoke("desktop_open_app_window", { appId: id });
      if (appPending) {
        appPending.catch(function () {
          if (wmApp && typeof wmApp.openDeepLink === "function") wmApp.openDeepLink(id, request.params || {}, {});
        });
        return true;
      }
      if (!wmApp || typeof wmApp.openDeepLink !== "function") return false;
      wmApp.openDeepLink(id, request.params || {}, {});
      return true;
    }
    if (kind === "open") {
      var plan = planFileOpen([request.path]);
      if (!plan.length) return false;
      var item = plan[0];
      if (!item.ok) {
        notify(item.message || t("file-assoc-error-unsupported", "This file type is not supported."));
        return false;
      }
      var openPending = nativeInvoke("desktop_open_app_window", { appId: item.appId, filePath: item.path });
      if (openPending) {
        openPending.then(function () {}, function () {
          if (window.GBDesktopFileOpen && typeof window.GBDesktopFileOpen.openPath === "function") {
            window.GBDesktopFileOpen.openPath(item.path, item.appId);
          } else {
            offerFileToApp(item);
          }
        });
        return true;
      }
      if (window.GBDesktopFileOpen && typeof window.GBDesktopFileOpen.openPath === "function") {
        window.GBDesktopFileOpen.openPath(item.path, item.appId);
        return true;
      }
      return offerFileToApp(item);
    }
    return false;
  }

  function deliverOnce(requests, hooks) {
    (requests || []).forEach(function (request) {
      var id = request && (request.id != null ? String(request.id) : "");
      if (id && delivered[id]) return;
      if (id) delivered[id] = true;
      try {
        dispatchRequest(request, hooks);
      } catch (e) {
        if (window.gbLogError) window.gbLogError(e, "desktop-request");
        else if (window.console && console.error) console.error("desktop-request", e);
      }
    });
  }

  function drainNativeQueue() {
    var api = window.GBTAURI;
    if (!api || api.available === false || typeof api.invoke !== "function") {
      return Promise.resolve([]);
    }
    return api.invoke("desktop_take_requests", {}).then(function (requests) {
      if (Array.isArray(requests) && requests.length) {
        deliverOnce(requests, hooksRef);
      }
      return requests || [];
    }).catch(function () { return []; });
  }

  function installNativeBridge(hooks) {
    hooksRef = hooks || hooksRef || {};
    if (nativeReady) return;
    nativeReady = true;
    function maybeDrain() {
      if (typeof hooksRef.canDeliver === "function" && !hooksRef.canDeliver()) return;
      drainNativeQueue();
    }
    var api = window.GBTAURI;
    if (api && api.event && typeof api.event.listen === "function") {
      api.event.listen("gb-desktop-request-ready", maybeDrain).catch(function () {});
      api.event.listen("gb-launcher-open", function () {
        dispatchRequest({ kind: "launcher" }, hooksRef);
      }).catch(function () {});
      api.event.listen("gb-launcher-focus-search", function () {
        if (window.GBLauncher && typeof window.GBLauncher.open === "function") {
          window.GBLauncher.open({ windowMode: true });
          if (typeof window.GBLauncher.focusSearch === "function") window.GBLauncher.focusSearch();
        }
      }).catch(function () {});
      api.event.listen("gb-settings-open-section", function () {
        var wm = window.WindowManager;
        if (wm && typeof wm.openDeepLink === "function") {
          wm.openDeepLink("settings", { section: "file-associations" }, {});
        }
      }).catch(function () {});
    }
    maybeDrain();
  }

  window.GBDesktopRequests = {
    dispatch: dispatchRequest,
    deliverOnce: deliverOnce,
    drainNativeQueue: drainNativeQueue,
    installNativeBridge: installNativeBridge,
    planFileOpen: planFileOpen,
    offerFileToApp: offerFileToApp,
  };

  var catalog = {
    EXCLUDED_CORE: CORE_EXCLUDED,
    FAMILIES: FAMILIES,
    FORMATS: FORMATS,
    desktopExclusionReason: desktopExclusionReason,
    isDesktopEligible: isDesktopEligible,
    desktopEntries: desktopApps,
    appsById: appsById,
    canonicalId: canonicalId,
    targetAppInfo: targetAppInfo,
    formats: formats,
    formatKey: formatKey,
    formatForPath: formatForPath,
    formatForExtension: formatForExtension,
    formatGroups: formatGroups,
    mimeTypesForApp: mimeTypesForApp,
    planFileOpen: planFileOpen,
    validateCatalog: validateCatalog,
    dispatchRequest: dispatchRequest,
    deliverOnce: deliverOnce,
    drainNativeQueue: drainNativeQueue,
    installNativeBridge: installNativeBridge,
    notify: notify,
  };

  window.GBDesktopCatalog = catalog;
  if (window.__GBWindowManager) {
    var WM = window.__GBWindowManager;
    WM.desktopCatalog = catalog;
    WM.desktopExclusionReason = desktopExclusionReason;
    WM.isDesktopEligible = isDesktopEligible;
    WM.desktopEntries = desktopApps;
    WM.fileAssociations = formats;
    WM.fileFormatForPath = formatForPath;
  }
})(window);
