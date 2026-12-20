/* #4179 — Desktop local-file open dispatcher and quit/session lifecycle.
 *
 * File events enter through one opaque dispatcher (CLI --open, file manager,
 * Finder, Open With) and are consumed here: the native host returns only the
 * explicitly selected file's bytes, the UI shows the filename, a content
 * preview and the save destination, and asks before any import, conversion or
 * overwrite. Paths never enter HTML markup, a shell command or an eval string.
 */
"use strict";
(function (window, document) {
  var loaders = {};
  var delivered = {};
  var recentOpen = {};
  var previewNode = null;
  var booted = false;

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

  function invoke(command, args) {
    var api = window.GBTAURI;
    if (!api || api.available === false || typeof api.invoke !== "function") {
      return Promise.reject(new Error("host-unavailable"));
    }
    return api.invoke(command, args || {});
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

  function base64ToBytes(value) {
    var binary = window.atob(String(value || ""));
    var bytes = new Uint8Array(binary.length);
    for (var i = 0; i < binary.length; i += 1) bytes[i] = binary.charCodeAt(i);
    return bytes;
  }

  function textPreview(payload, bytes) {
    var ext = String(payload.extension || "");
    var textExts = { txt: 1, md: 1, csv: 1, tsv: 1, rtf: 1, svg: 1, json: 1 };
    if (!textExts[ext]) return "";
    try {
      var slice = bytes.slice(0, 4096);
      return new window.TextDecoder("utf-8", { fatal: false }).decode(slice);
    } catch (e) {
      return "";
    }
  }

  var ERROR_KEYS = {
    "unsupported-format": "desktop-file-error-unsupported-format",
    "format-unavailable": "desktop-file-error-format-unavailable",
    "inaccessible": "desktop-file-error-inaccessible",
    "corrupt": "desktop-file-error-corrupt",
    "too-large": "desktop-file-error-too-large",
    "not-approved": "desktop-file-error-not-approved",
    "unknown": "desktop-file-error-unknown",
  };

  function errorMessage(code) {
    var key = ERROR_KEYS[String(code || "unknown")] || "desktop-file-error-unknown";
    return t(key, t("desktop-file-error-unknown", "Could not open this file."));
  }

  function appInfo(appId) {
    var catalog = window.GBDesktopCatalog;
    var info = catalog && typeof catalog.targetAppInfo === "function" ? catalog.targetAppInfo(appId) : null;
    return info || { id: appId, displayName: appId, title: appId };
  }

  function accessReason(appId) {
    var wm = window.WindowManager;
    return wm && typeof wm.appAccessReason === "function" ? wm.appAccessReason(appId) : "";
  }

  function hasUnsavedWork() {
    var wm = window.WindowManager;
    var dirty = [];
    if (wm && typeof wm.isWindowDirty === "function") {
      var open = Array.isArray(wm.openWindows) ? wm.openWindows : [];
      open.forEach(function (entry) {
        if (entry && entry.id && wm.isWindowDirty(entry.id)) dirty.push(entry.title || entry.id);
      });
    }
    if (!dirty.length && document.querySelector(
      '[data-gb-dirty="true"], [data-unsaved="true"], [data-dirty="true"]'
    )) {
      dirty.push(document.title || "General Bots");
    }
    return dirty;
  }

  function confirmDialog(message, options) {
    if (window.GBModal && typeof window.GBModal.confirm === "function") {
      return Promise.resolve(window.GBModal.confirm(message, options || {})).then(function (value) {
        return value === true;
      }, function () { return false; });
    }
    return Promise.resolve(window.confirm(message));
  }

  function closePreview() {
    if (previewNode && previewNode.parentNode) previewNode.parentNode.removeChild(previewNode);
    previewNode = null;
  }

  function showPreview(payload, bytes, onOpen, onCancel) {
    closePreview();
    var info = appInfo(payload.target_app);
    var node = document.createElement("div");
    node.id = "gbDesktopFilePreview";
    node.className = "gb-file-open-dialog";
    node.setAttribute("role", "dialog");
    node.setAttribute("aria-modal", "true");
    node.setAttribute("aria-labelledby", "gbDesktopFilePreviewTitle");
    node.style.cssText = "position:fixed;inset:0;z-index:2147483000;display:flex;align-items:center;justify-content:center;background:rgba(0,0,0,.45);";

    var card = document.createElement("div");
    card.style.cssText = "width:min(560px,92vw);max-height:82vh;overflow:auto;padding:20px;border-radius:12px;background:var(--id-surface-solid,#111827);color:var(--id-text,#f8fafc);box-shadow:0 12px 40px rgba(0,0,0,.4);";

    var title = document.createElement("h2");
    title.id = "gbDesktopFilePreviewTitle";
    title.textContent = t("desktop-file-open-confirm-title", "Open {filename}?", { filename: payload.name });
    card.appendChild(title);

    var summary = document.createElement("p");
    summary.textContent = t(
      "desktop-file-open-confirm-summary",
      "Open “{filename}” in {app}. Review the file details below. Nothing is uploaded until you confirm.",
      { filename: payload.name, app: info.displayName || info.title || payload.target_app }
    );
    card.appendChild(summary);

    var details = document.createElement("dl");
    details.style.cssText = "display:grid;grid-template-columns:auto 1fr;gap:6px 12px;font-size:13px;";
    [
      ["desktop-file-open-filename", "File", payload.name],
      ["desktop-file-open-size", "Size", String(payload.size) + " bytes"],
      ["desktop-file-open-type", "Type", payload.mime],
      ["desktop-file-open-capability", "Capability", t("file-assoc-capability-" + payload.capability, payload.capability)],
      ["desktop-file-open-save-destination", "Save destination: {destination}", payload.save_destination],
    ].forEach(function (row) {
      var dt = document.createElement("dt");
      dt.textContent = t(row[0], row[1], { destination: payload.save_destination });
      var dd = document.createElement("dd");
      dd.textContent = row[2];
      dd.style.margin = "0";
      dd.style.wordBreak = "break-word";
      details.appendChild(dt);
      details.appendChild(dd);
    });
    card.appendChild(details);

    if (payload.requires_import_confirmation || payload.lossy_conversion) {
      var note = document.createElement("p");
      note.setAttribute("role", "status");
      note.textContent = t(
        "desktop-file-open-import-note",
        "{filename} will be imported and converted to the {app} format. A copy is saved to your Drive; the original file is not changed.",
        { filename: payload.name, app: info.displayName || info.title || payload.target_app }
      );
      card.appendChild(note);
    }

    var previewText = textPreview(payload, bytes);
    var preview = document.createElement("pre");
    preview.style.cssText = "max-height:180px;overflow:auto;white-space:pre-wrap;padding:10px;border-radius:8px;background:rgba(255,255,255,.05);font-size:12px;";
    preview.setAttribute("aria-label", t("desktop-file-open-content-preview", "Content preview"));
    preview.textContent = previewText || t(
      "desktop-file-open-binary-preview",
      "Binary preview: {filename} ({size} bytes)",
      { filename: payload.name, size: String(payload.size) }
    );
    card.appendChild(preview);

    var actions = document.createElement("div");
    actions.style.cssText = "display:flex;gap:10px;justify-content:flex-end;margin-top:16px;";
    var cancel = document.createElement("button");
    cancel.type = "button";
    cancel.className = "btn-secondary btn-sm";
    cancel.id = "gbDesktopFileCancel";
    cancel.textContent = t("desktop-file-open-cancel", "Cancel");
    function cancelPreview() {
      closePreview();
      if (typeof onCancel === "function") onCancel();
    }
    cancel.addEventListener("click", cancelPreview);
    node._cancelPreview = cancelPreview;
    var open = document.createElement("button");
    open.type = "button";
    open.className = "btn-primary btn-sm";
    open.id = "gbDesktopFileConfirm";
    open.textContent = t("desktop-file-open-open", "Open file");
    open.addEventListener("click", function () { closePreview(); onOpen(); });
    actions.appendChild(cancel);
    actions.appendChild(open);
    card.appendChild(actions);
    node.appendChild(card);
    node.addEventListener("mousedown", function (event) {
      if (event.target === node) cancelPreview();
    });
    node.addEventListener("keydown", function (event) {
      if (event.key === "Escape") cancelPreview();
    });
    document.body.appendChild(node);
    previewNode = node;
    if (typeof open.focus === "function") open.focus();
  }

  function defaultLoader(appId) {
    if (appId === "docs") {
      return function (file) {
        if (typeof window.gbDocsImportLocalFile === "function") return window.gbDocsImportLocalFile(file);
        var form = new FormData();
        form.append("file", file, file.name);
        return fetch("/api/docs/import", { method: "POST", body: form, credentials: "same-origin" })
          .then(function (response) {
            if (!response.ok) throw new Error("import-failed");
            return response.json();
          })
          .then(function (doc) {
            if (typeof window.gbDocsReload === "function") return window.gbDocsReload(doc && doc.id);
            return doc;
          });
      };
    }
    if (appId === "sheet") {
      return function (file) {
        if (typeof window.GBSheetImportFile === "function") return window.GBSheetImportFile(file);
        throw new Error("sheet-loader-unavailable");
      };
    }
    if (appId === "slides") {
      return function (file) {
        if (typeof window.gbSlidesOpenFromDevice === "function") return window.gbSlidesOpenFromDevice(file);
        throw new Error("slides-loader-unavailable");
      };
    }
    if (appId === "photos") {
      return function (file) {
        if (typeof window.gbPhotosOpenLocalFile === "function") return window.gbPhotosOpenLocalFile(file);
        throw new Error("photos-loader-unavailable");
      };
    }
    return null;
  }

  function registerLoader(appId, fn) {
    if (appId && typeof fn === "function") loaders[appId] = fn;
  }

  function openPayload(payload) {
    var appId = payload.target_app;
    var reason = accessReason(appId);
    if (reason) {
      notify(reason === "login"
        ? t("file-assoc-unavailable-login", "Sign in to open files in this app.")
        : t("file-assoc-unavailable-admin", "This app is not available for the current account."));
      return Promise.resolve(false);
    }
    var bytes;
    try {
      bytes = base64ToBytes(payload.content);
    } catch (e) {
      notify(errorMessage("corrupt"));
      return Promise.resolve(false);
    }
    return new Promise(function (resolve) {
      showPreview(payload, bytes, function () {
        var proceed = function () {
          var loader = loaders[appId] || defaultLoader(appId);
          if (!loader) {
            notify(errorMessage("unsupported-format"));
            resolve(false);
            return;
          }
          var file;
          try {
            file = new File([bytes], payload.name, { type: payload.mime || "application/octet-stream" });
          } catch (e) {
            file = new Blob([bytes], { type: payload.mime || "application/octet-stream" });
            file.name = payload.name;
          }
          Promise.resolve()
            .then(function () { return loader(file, payload); })
            .then(function () {
              notify(t("desktop-file-open-success", "Opened {filename} in {app}.", {
                filename: payload.name,
                app: appInfo(appId).displayName || appId,
              }));
              resolve(true);
            })
            .catch(function (error) {
              var message = error && error.message ? error.message : "";
              if (/^desktop-file-error-|^[a-z0-9-]+$/.test(message)) {
                notify(errorMessage(message));
              } else {
                notify(t("desktop-file-open-failed", "Could not open {filename}. Check that the file is readable and try again.", { filename: payload.name }));
              }
              resolve(false);
            });
        };
        var dirty = hasUnsavedWork();
        var asks = [];
        if (payload.lossy_conversion) {
          asks.push(confirmDialog(t("desktop-file-open-lossy-confirm",
            "Converting {filename} may change some formatting. Continue?", { filename: payload.name }), {
            title: t("desktop-file-open-confirm-title", "Open {filename}?", { filename: payload.name }),
            confirmLabel: t("desktop-file-open-open", "Open file"),
            cancelLabel: t("desktop-file-open-cancel", "Cancel"),
          }));
        } else if (payload.requires_import_confirmation) {
          asks.push(confirmDialog(t("desktop-file-open-upload-confirm",
            "Import {filename} into {app}? This copies the selected file into your local workspace.",
            { filename: payload.name, app: appInfo(appId).displayName || appId }), {
            title: t("desktop-file-open-confirm-title", "Open {filename}?", { filename: payload.name }),
            confirmLabel: t("desktop-file-open-import", "Import file"),
            cancelLabel: t("desktop-file-open-cancel", "Cancel"),
          }));
        }
        if (dirty.length) {
          asks.push(confirmDialog(t("desktop-file-open-overwrite-confirm",
            "Replace the current unsaved content in {app} with {filename}?", {
            app: appInfo(appId).displayName || appId, filename: payload.name }), {
            title: t("quit-unsaved-title", "Unsaved changes"),
            confirmLabel: t("desktop-file-open-open", "Open file"),
            cancelLabel: t("quit-keep-open", "Keep working"),
            destructive: true,
          }));
        }
        Promise.all(asks).then(function (answers) {
          if (answers.some(function (value) { return value !== true; })) {
            resolve(false);
            return;
          }
          proceed();
        });
      }, function () { resolve(false); });
    });
  }

  function openPath(path, appId) {
    return invoke("desktop_read_local_file", { path: path }).then(function (payload) {
      if (appId && payload && payload.target_app !== appId) {
        payload.target_app = appId;
      }
      return openPayload(payload);
    }).catch(function (error) {
      var code = error && error.message ? String(error.message) : "unknown";
      notify(errorMessage(code));
      return false;
    });
  }

  function pickAndOpen(appId) {
    return invoke("desktop_pick_local_file", {}).then(function (path) {
      if (!path) return false;
      return openPath(path, appId || "");
    }).catch(function (error) {
      var message = error && error.message ? String(error.message) : "unknown";
      if (message !== "host-unavailable" && message !== "cancelled") notify(errorMessage(message));
      return false;
    });
  }

  function handleOpenEvent(event) {
    var detail = event && event.detail || {};
    var path = detail.path || "";
    if (!path) return;
    var now = Date.now();
    if (recentOpen[path] && now - recentOpen[path] < 800) return;
    recentOpen[path] = now;
    var appId = detail.appId || "";
    if (window.GBTAURI && window.GBTAURI.available) {
      openPath(path, appId);
      return;
    }
    notify(errorMessage("not-approved"));
  }

  function drainWindowInbox() {
    var api = window.GBTAURI;
    if (!api || api.available === false || typeof api.invoke !== "function") return;
    invoke("desktop_take_window_requests", {}).then(function (requests) {
      (Array.isArray(requests) ? requests : []).forEach(function (request) {
        if (!request || typeof request !== "object") return;
        var id = request.id != null ? String(request.id) : "";
        var key = id || (request.kind + ":" + (request.path || request.appId || ""));
        if (delivered[key]) return;
        delivered[key] = true;
        if (request.kind === "open" && request.path) {
          openPath(request.path, request.appId || "");
        } else if (window.GBDesktopRequests && typeof window.GBDesktopRequests.dispatch === "function") {
          window.GBDesktopRequests.dispatch(request);
        }
      });
    }).catch(function () {});
  }

  function respondQuit(requestId, allow) {
    return invoke("desktop_quit_response", { requestId: requestId, allow: allow }).catch(function () {});
  }

  function handleQuitRequest(event) {
    var requestId = event && event.detail && event.detail.requestId;
    if (requestId == null) return;
    var dirty = hasUnsavedWork();
    if (!dirty.length) {
      respondQuit(requestId, true);
      return;
    }
    confirmDialog(t("quit-unsaved-message",
      "These windows have unsaved changes: {windows}. Quit without saving?", { windows: dirty.join(", ") }), {
      title: t("quit-unsaved-title", "Quit General Bots?"),
      confirmLabel: t("quit-accept", "Quit without saving"),
      cancelLabel: t("quit-keep-open", "Keep working"),
      destructive: true,
    }).then(function (allowed) { respondQuit(requestId, allowed === true); });
  }

  function clearProtectedContent(fromHost) {
    document.querySelectorAll(".gb-app[data-gb-app]").forEach(function (node) {
      if (node && node.parentNode) {
        node.textContent = "";
        node.setAttribute("data-gb-state", "signed-out");
      }
    });
    if (!fromHost) {
      document.dispatchEvent(new CustomEvent("gb:desktop:session-cleared", {
        detail: { fromHost: true },
      }));
    }
    notify(t("desktop-signout-cleared", "Signed out. Protected content was cleared in all windows."));
  }

  function boot() {
    if (booted) return;
    booted = true;
    document.addEventListener("gb-desktop-open-file", handleOpenEvent);
    window.addEventListener("gb-desktop-open-file", handleOpenEvent);
    document.addEventListener("gb:desktop:session-cleared", function (event) {
      if (event && event.detail && event.detail.fromHost) return;
      clearProtectedContent(false);
    });
    document.addEventListener("gb-quit-request", handleQuitRequest);
    window.addEventListener("gb-quit-request", handleQuitRequest);
    window.addEventListener("gb-quit-cancelled", function () {
      notify(t("quit-cancelled", "Quit cancelled; unsaved work stays open."));
    });
    window.addEventListener("gb:auth:logout", function () {
      if (window.GBTAURI && window.GBTAURI.available) {
        invoke("desktop_broadcast_session_cleared", {}).catch(function () {});
      }
      clearProtectedContent(false);
    });
    var api = window.GBTAURI;
    if (api && api.event && typeof api.event.listen === "function") {
      api.event.listen("gb-desktop-request-ready", drainWindowInbox).catch(function () {});
      api.event.listen("gb:desktop:session-cleared", function () {
        clearProtectedContent(true);
      }).catch(function () {});
      api.event.listen("gb-quit-request", function (event) {
        handleQuitRequest({ detail: (event && event.payload) || {} });
      }).catch(function () {});
      api.event.listen("gb-quit-cancelled", function () {
        notify(t("quit-cancelled", "Quit cancelled; unsaved work stays open."));
      }).catch(function () {});
    }
    document.addEventListener("gb:session:ready", drainWindowInbox);
    window.setTimeout(drainWindowInbox, 800);
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", boot, { once: true });
  } else {
    boot();
  }

  window.GBDesktopFileOpen = {
    openPath: openPath,
    openPayload: openPayload,
    pickAndOpen: pickAndOpen,
    registerLoader: registerLoader,
    hasUnsavedWork: hasUnsavedWork,
    drainWindowInbox: drainWindowInbox,
    handleQuitRequest: handleQuitRequest,
    clearProtectedContent: clearProtectedContent,
    errorMessage: errorMessage,
    _base64ToBytes: base64ToBytes,
  };
})(window, document);
