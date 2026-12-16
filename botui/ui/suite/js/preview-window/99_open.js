(function (window, document) {
  "use strict";
  var N = document.__gb_mod_preview_window;
  if (!N) return;
  var state = N.state;
  var byId = N.byId;
  var MAX_POLLS = N.MAX_POLLS;
  var status = N.status;
  var authHeaders = N.authHeaders;
  var fetchPreviewFile = N.fetchPreviewFile;
  var fileUrl = N.fileUrl;
  var mimeOf = N.mimeOf;
  var signatureOf = N.signatureOf;
  var STABLE_CYCLES = N.STABLE_CYCLES;
  var render = N.render;
  var POLL_MS = N.POLL_MS;
  var siblingPaths = N.siblingPaths;
  var discoverSiblings = N.discoverSiblings;
  var focusAttachment = N.focusAttachment;
  var focusPreview = N.focusPreview;
  var previewOwnsFocus = N.previewOwnsFocus;
  var setZoom = N.setZoom;
  var assistRef = null;
  var closeObserver = null;

  function t(key, fallback, params) {
    var text = window.gbT ? window.gbT(key, fallback, params) : fallback;
    text = text == null ? "" : String(text);
    Object.keys(params || {}).forEach(function (name) {
      text = text.split("{" + name + "}").join(String(params[name]));
    });
    return text;
  }

  function stop() {
    if (state.timer) {
      clearInterval(state.timer);
      state.timer = null;
    }
  }

  function release() {
    stop();
    N.revoke();
    state.closed = true;
    if (closeObserver) {
      closeObserver.disconnect();
      closeObserver = null;
    }
  }

  function currentName() {
    return String(state.path || "").split("/").pop() || "file";
  }

  function poll(generation) {
    if (!byId("gbPreview")) { stop(); return; }
    if (!state.conversation || !state.path) return;
    if (generation !== state.generation) return;
    state.polls += 1;
    if (state.polls > MAX_POLLS) {
      stop();
      status(t("preview-stopped-watching", "Stopped watching"), "warn");
      return;
    }
    var path = state.path;
    fetchPreviewFile(state.conversation, path)
      .then(function (bytes) {
        return { bytes: bytes, mime: mimeOf(path) };
      })
      .catch(function (err) {
        if (err && /HTTP 404/.test(String(err.message || ""))) return null;
        throw err;
      })
      .then(function (data) {
        if (!data || generation !== state.generation || path !== state.path) return;
        var signature = signatureOf(data.bytes);
        if (signature === state.signature) {
          state.stable += 1;
          if (state.stable === STABLE_CYCLES) {
            status(t("preview-up-to-date", "Up to date"), "ok");
            stop();
          }
          return;
        }
        state.signature = signature;
        state.stable = 0;
        render(data.bytes, data.mime);
        status(t("preview-updated-watching", "Updated · watching for changes"), "busy");
      })
      .catch(function (err) {
        if (generation !== state.generation) return;
        status(t("preview-failed", "Preview failed: {error}", { error: err.message }), "error");
      });
  }

  function bytesToBase64(bytes) {
    var binary = "";
    var chunk = 0x8000;
    for (var i = 0; i < bytes.length; i += chunk) {
      binary += String.fromCharCode.apply(null, bytes.subarray(i, i + chunk));
    }
    return btoa(binary);
  }

  function saveToDrive() {
    if (!state.conversation || !state.path) return;
    var source = {
      conversation: state.conversation,
      path: state.path,
      name: currentName(),
      generation: state.generation,
    };
    status(t("preview-saving", "Saving to Drive…"), "busy");
    var headers = authHeaders ? authHeaders() : {};
    fetchPreviewFile(source.conversation, source.path)
      .then(function (bytes) {
        var writeHeaders = authHeaders({ "Content-Type": "application/json" });
        return fetch("/api/files/buckets", { headers: headers, credentials: "same-origin" })
          .then(function (r) { return r.ok ? r.json() : []; })
          .catch(function () { return []; })
          .then(function (list) {
            var items = Array.isArray(list) ? list : (list && list.buckets) || [];
            var names = items.map(function (b) { return b && (b.name || b.bucket || b); })
              .filter(function (n) { return typeof n === "string" && n; });
            var bucket = names.filter(function (n) { return /\.gbai$/.test(n); })[0] || names[0];
            var body = { path: source.name, content: bytesToBase64(bytes), scope: "user" };
            if (bucket) body.bucket = bucket;
            return fetch("/api/files/write", {
              method: "POST", headers: writeHeaders, credentials: "same-origin",
              body: JSON.stringify(body)
            });
          });
      })
      .then(function (res) {
        if (!res.ok) throw new Error("HTTP " + res.status);
        if (source.generation === state.generation && source.path === state.path) {
          status(t("preview-saved", "Saved to Drive") + ": " + source.name, "ok");
        } else if (window.GBToasts) {
          window.GBToasts.show(t("preview-saved", "Saved to Drive"), source.name, "success");
        }
      })
      .catch(function (err) {
        status(t("preview-save-failed", "Save failed: {error}", { error: err.message }), "error");
      });
  }

  function shareFile() {
    if (!state.conversation || !state.path) return;
    status(t("preview-creating-link", "Creating share link…"), "busy");
    var headers = authHeaders({ "Content-Type": "application/json" });
    var path = String(state.path || "");
    var file = path.indexOf("output/") === 0 ? path : "output/" + path.replace(/^\/+/, "");
    fetch("/api/agent/drive/share", {
      method: "POST", headers: headers, credentials: "same-origin",
      body: JSON.stringify({ conversation_id: state.conversation, file: file })
    })
      .then(function (res) {
        if (!res.ok) throw new Error("HTTP " + res.status);
        return res.json();
      })
      .then(function (data) {
        var url = (data && data.url) || "";
        if (!url) throw new Error(t("preview-no-link", "no link"));
        var absolute = url.indexOf("http") === 0 ? url : window.location.origin + url;
        var copy = window.gbCopyText ? window.gbCopyText(absolute) : Promise.reject(new Error("copy"));
        return Promise.resolve(copy).then(function () {
          status(t("preview-link-copied", "Share link copied"), "ok");
        }).catch(function () {
          status(t("preview-link-manual", "Link ready — copy it manually"), "ok");
          if (window.GBToasts) window.GBToasts.show(t("preview-link-ready", "Link ready"), absolute, "warning");
        });
      })
      .catch(function (err) {
        status(t("preview-share-failed", "Share failed: {error}", { error: err.message }), "error");
      });
  }

  function renderNav() {
    var position = byId("gbPreviewPosition");
    var prev = byId("gbPreviewPrevious");
    var next = byId("gbPreviewNext");
    var count = state.files.length;
    if (position) {
      position.textContent = count > 1
        ? t("preview-position", "{index} of {total}", { index: state.index + 1, total: count })
        : (state.path ? t("preview-single-file", "1 file") : "");
    }
    if (prev) prev.disabled = state.index <= 0;
    if (next) next.disabled = state.index < 0 || state.index >= count - 1;
  }

  function setName() {
    var name = byId("gbPreviewName");
    if (name) name.textContent = currentName();
    var download = byId("gbPreviewDownload");
    var open = byId("gbPreviewOpen");
    var url = state.conversation && state.path ? fileUrl(state.conversation, state.path) : "";
    var save = byId("gbPreviewSave");
    if (save) { save.disabled = !url; save.onclick = saveToDrive; }
    var share = byId("gbPreviewShare");
    if (share) { share.disabled = !url; share.onclick = shareFile; }
    if (download) {
      download.disabled = !url;
      download.onclick = function () {
        if (!url) return;
        var downloadName = currentName();
        if (window.GBShared && typeof window.GBShared.download === "function") {
          window.GBShared.download(url, downloadName);
          return;
        }
        fetchPreviewFile(state.conversation, state.path).then(function (bytes) {
          var blob = new Blob([bytes], { type: mimeOf(state.path) });
          var blobUrl = URL.createObjectURL(blob);
          var link = document.createElement("a");
          link.href = blobUrl;
          link.download = downloadName;
          document.body.appendChild(link);
          link.click();
          link.remove();
          setTimeout(function () { URL.revokeObjectURL(blobUrl); }, 15000);
        }).catch(function (err) {
          status(t("preview-download-failed", "Download failed: {error}", { error: err.message }), "error");
        });
      };
    }
    if (open) { open.disabled = !url; open.onclick = openInApp; }
    var openApp = byId("gbPreviewOpenApp");
    if (openApp) openApp.disabled = !url;
    renderNav();
  }

  function openInApp() {
    if (!state.conversation || !state.path) return;
    if (typeof window.vmOpenAttachment === "function") {
      try {
        Promise.resolve(window.vmOpenAttachment(state.conversation, state.path)).catch(function (err) {
          status((err && err.message) || t("preview-open-app-failed", "Could not open in an app."), "error");
        });
        return;
      } catch (e) {
        status(t("preview-open-app-failed", "Could not open in an app."), "error");
        return;
      }
    }
    status(t("preview-open-app-unavailable", "No app can open this file; download it instead."), "warn");
  }

  function refreshAssist() {
    if (!assistRef) return;
    assistRef.setContext(state.path
      ? t("preview-context-file", "File: {name}", { name: currentName() })
      : "");
  }

  function open(conversation, path, files, options) {
    var opts = N.recents ? N.recents.prepareOpen(options) : (options || {});
    if (N.recents) N.recents.captureView(state, byId("gbPreviewBody"));
    var supplied = files ? siblingPaths(files) : [];
    var list = supplied.length ? supplied : discoverSiblings(path, conversation);
    if (path && list.indexOf(path) === -1) list.unshift(path);
    if (!path && list.length) path = list[0];
    state.conversation = conversation || "";
    state.path = path || "";
    state.files = list;
    state.index = list.indexOf(state.path);
    state.polls = 0;
    state.signature = "";
    state.stable = 0;
    state.closed = false;
    state.generation += 1;
    state.zoom = opts.zoom || 1;
    state.fit = opts.fit === undefined ? true : opts.fit !== false;
    state.restoreScroll = opts.scrollTop || 0;
    stop();
    setName();
    setZoom(state.zoom, state.fit);
    refreshAssist();
    focusPreview(byId("gbPreview"));
    var body = byId("gbPreviewBody");
    if (!state.conversation || !state.path) {
      status("", "");
      if (body) body.innerHTML = '<div class="gb-preview-empty">' +
        t("preview-no-file-selected", "No file selected. Open a file from chat.") + "</div>";
      return;
    }
    var generation = state.generation;
    status(t("preview-loading", "Loading…"), "busy");
    if (body) body.innerHTML = '<div class="gb-preview-empty" role="status" aria-live="polite">' +
      t("preview-loading", "Loading…") + "</div>";
    fetchPreviewFile(state.conversation, state.path)
      .then(function (bytes) {
        if (generation !== state.generation) return;
        state.signature = signatureOf(bytes);
        render(bytes, mimeOf(state.path));
        if (N.recents) {
          N.recents.restoreView(state, body);
          N.recents.record(state, state.signature, body);
        }
        status(t("preview-updated-watching", "Updated · watching for changes"), "busy");
      })
      .catch(function (err) {
        if (generation !== state.generation) return;
        var missingRecent = !!(N.recents && N.recents.markMissing(state, err));
        var failKey = missingRecent ? "preview-recent-unavailable" : "preview-failed";
        var failText = missingRecent
          ? t("preview-recent-unavailable", "This recent file is no longer available. Remove it from Recent previews or choose another item.")
          : t("preview-failed", "Preview failed: {error}", { error: err.message });
        status(failText, "error");
        if (body) body.innerHTML = '<div class="gb-preview-empty" role="alert">' +
          t(missingRecent ? "preview-recent-unavailable" : "preview-load-failed",
            missingRecent ? "This recent file is no longer available. Remove it from Recent previews or choose another item."
              : "Could not load this file. Nothing from the previous file is shown.") + "</div>";
      });
    state.timer = setInterval(function () { poll(generation); }, POLL_MS);
  }

  function navigate(delta) {
    if (!state.files.length) return;
    var next = state.index + delta;
    if (next < 0 || next >= state.files.length) return;
    open(state.conversation, state.files[next], state.files);
  }

  function closePreview() {
    var root = byId("gbPreview");
    var body = root && root.closest('[id^="window-body-"]');
    if (body && body.id && window.WindowManager && typeof window.WindowManager.close === "function") {
      window.WindowManager.close(body.id.replace("window-body-", ""));
    }
    if (state.path) focusAttachment(state.path, state.conversation);
    release();
  }

  function readParams() {
    var params = (window.__gbAppParams__ || {});
    var last = window.__gbLastArtifact || {};
    var session = (window.ChatState && (window.ChatState.sessionId || window.ChatState.conversationId)) || "";
    return {
      conversation: params.conversation || params.conversation_id || last.conversation || session,
      path: params.path || params.file || last.path || "",
      files: params.files || params.siblings || null
    };
  }

  function mountAssistant() {
    if (!window.GBAppAssist) return null;
    var root = byId("gbPreview");
    var button = byId("gbPreviewAsk");
    if (!root || !button) return null;
    return window.GBAppAssist.mount(root, {
      app: "preview",
      appName: t("app-preview-name", "Preview"),
      button: button,
      context: state.path ? t("preview-context-file", "File: {name}", { name: currentName() }) : "",
      question: t("preview-ask-question", "What can I do with this file?"),
      optIn: false,
      recheck: function () {
        if (!state.conversation || !state.path) return Promise.resolve(false);
        return fetch(fileUrl(state.conversation, state.path), {
          headers: authHeaders ? authHeaders() : {},
          credentials: "same-origin"
        }).then(function (res) { return res.ok; }).catch(function () { return false; });
      }
    });
  }

  function bind() {
    if (state.bound) return;
    var root = byId("gbPreview");
    if (!root) return;
    state.bound = true;
    var prev = byId("gbPreviewPrevious");
    var next = byId("gbPreviewNext");
    var fit = byId("gbPreviewFit");
    var zoomIn = byId("gbPreviewZoomIn");
    var zoomOut = byId("gbPreviewZoomOut");
    var openApp = byId("gbPreviewOpenApp");
    var assist = mountAssistant();
    assistRef = assist;
    if (prev) prev.addEventListener("click", function () { navigate(-1); });
    if (next) next.addEventListener("click", function () { navigate(1); });
    if (fit) fit.addEventListener("click", function () { setZoom(1, true); });
    if (zoomIn) zoomIn.addEventListener("click", function () { setZoom(state.fit ? 1.25 : state.zoom + 0.25, false); });
    if (zoomOut) zoomOut.addEventListener("click", function () { setZoom(state.fit ? 0.75 : state.zoom - 0.25, false); });
    if (openApp) openApp.addEventListener("click", openInApp);
    document.addEventListener("keydown", function (event) {
      var owned = previewOwnsFocus(byId("gbPreview"), document.activeElement);
      if (event.key === "Escape") {
        if (!owned) return;
        event.preventDefault();
        if (N.recents && N.recents.isPanelOpen()) { N.recents.closePanel(true); return; }
        closePreview();
      } else if (event.altKey && event.key === "ArrowLeft") {
        if (!owned) return;
        event.preventDefault();
        navigate(-1);
      } else if (event.altKey && event.key === "ArrowRight") {
        if (!owned) return;
        event.preventDefault();
        navigate(1);
      }
    });
    document.addEventListener("gb:deep-link", function (event) {
      var detail = event.detail || {};
      if (detail.appId && detail.appId !== "preview") return;
      var params = detail.params || {};
      open(params.conversation || params.conversation_id || "",
        params.path || params.file || "", params.files || params.siblings || null);
      if (assist && params.path) {
        assist.setContext(t("preview-context-file", "File: {name}", {
          name: String(params.path).split("/").pop()
        }));
      }
    });
    var observer = new MutationObserver(function () {
      var root = byId("gbPreview");
      if (!root || !root.isConnected || state.closed) release();
    });
    closeObserver = observer;
    observer.observe(document.body, { childList: true, subtree: true });
    window.addEventListener("pagehide", release);
    var initial = readParams();
    open(initial.conversation, initial.path, initial.files);
  }

  window.GBPreview = {
    open: open,
    next: function () { navigate(1); },
    previous: function () { navigate(-1); },
    setZoom: setZoom,
    openInApp: openInApp,
    close: closePreview
  };
  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", bind);
  else bind();

  N.stop = stop;
  N.release = release;
  N.poll = poll;
  N.bytesToBase64 = bytesToBase64;
  N.saveToDrive = saveToDrive;
  N.shareFile = shareFile;
  N.setName = setName;
  N.renderNav = renderNav;
  N.openInApp = openInApp;
  N.navigate = navigate;
  N.closePreview = closePreview;
  N.open = open;
  N.readParams = readParams;
  N.bind = bind;
  delete document.__gb_mod_preview_window;
})(window, document);
