"use strict";
(function (global) {
  if (global.GBAppKit) return;

  function escapeHtml(value) {
    if (global.GBShared && global.GBShared.html && typeof global.GBShared.html.escape === "function") {
      return global.GBShared.html.escape(value);
    }
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;")
      .replace(/'/g, "&#39;");
  }

  function t(key, fallback) {
    if (typeof global.gbT === "function") return global.gbT(key, fallback);
    return fallback;
  }

  // #3668 — app feedback now lands on the shared GBToasts stack: identical
  // messages are coalesced and errors stay on screen instead of fading.
  function feedbackTitle(appId) {
    var id = String(appId || "app");
    return id.charAt(0).toUpperCase() + id.slice(1);
  }

  function showFeedback(appId, msg, type) {
    var kind = (type === "error" || type === "danger") ? "error" : (type || "success");
    if (global.GBToasts && typeof global.GBToasts.show === "function") {
      global.GBToasts.show(feedbackTitle(appId), String(msg), kind);
      return;
    }
    if (typeof global.gbLogError === "function") {
      global.gbLogError(new Error(String(msg)), "app-kit feedback");
    } else if (global.console && typeof global.console.error === "function") {
      global.console.error("app-kit feedback: " + msg);
    }
  }

  // #3670 — delegate to the suite resolver. GBSecurity.getToken() owns the
  // legacy key fallbacks (gb-ws-token, management_token, token, id_token,
  // gb_token, management_token cookie); reading them here again would resurrect
  // an independent credential path.
  function getAuthToken() {
    try {
      if (global.GBSecurity && typeof global.GBSecurity.getToken === "function") {
        var token = global.GBSecurity.getToken();
        if (token) return token;
      }
      if (global.GBSession && typeof global.GBSession.token === "function") {
        var sessionToken = global.GBSession.token();
        if (sessionToken) return sessionToken;
      }
      if (typeof global.getGBAccessToken === "function") {
        return global.getGBAccessToken() || null;
      }
    } catch (e) { window.gbLogError ? gbLogError(e, "getAuthToken") : console.error("getAuthToken", e); }
    return null;
  }

  async function apiRaw(url, options) {
    var opts = options ? Object.assign({}, options) : {};
    var headers = Object.assign({}, (options && options.headers) || {});
    var hasAuth = Object.keys(headers).some(function (k) {
      return String(k).toLowerCase() === "authorization";
    });
    var target = new URL(url, global.location.href);
    var local = target.origin === global.location.origin;
    if (local && !hasAuth) {
      var token = getAuthToken();
      if (token) headers.Authorization = "Bearer " + token;
    }
    var write = !/^(GET|HEAD|OPTIONS)$/i.test(opts.method || "GET");
    if (local && write && opts.credentials !== "omit" &&
        !Object.keys(headers).some(function (key) { return key.toLowerCase() === "x-csrf-token"; })) {
      var cookie = document.cookie.match(/(?:^|;\s*)csrf_token=([^;]+)/);
      if (cookie) {
        headers["X-CSRF-Token"] = decodeURIComponent(cookie[1]);
        // Never forward a session-bound header to a redirect destination.
        opts.redirect = "error";
      }
    }
    opts.headers = headers;
    var r = await fetch(url, opts);
    if (!r.ok) {
      var failure = new Error("HTTP " + r.status);
      failure.status = r.status;
      throw failure;
    }
    return r;
  }

  async function download(appId, url, fileName) {
    try {
      var r = await apiRaw(url);
      var blob = await r.blob();
      var href = URL.createObjectURL(blob);
      var a = document.createElement("a");
      a.href = href;
      a.download = fileName || "download";
      document.body.appendChild(a);
      a.click();
      a.remove();
      setTimeout(function () { URL.revokeObjectURL(href); }, 2000);
      showFeedback(appId, t("app-kit-download-complete", "Download complete"), "success");
    } catch (e) {
      showFeedback(appId, t("app-kit-download-failed", "Download failed") + ": " + e.message, "error");
    }
  }

  async function apiCallDetailed(appId, url, options) {
    try {
      var response = await apiRaw(url, options);
      var body = await response.text();
      return { ok: true, status: response.status, data: body ? JSON.parse(body) : null };
    } catch (error) {
      showFeedback(appId, t("app-kit-api-error", "API error") + ": " + error.message, "error");
      return {
        ok: false,
        status: error && error.status ? error.status : 0,
        error: error && error.message ? error.message : String(error),
        data: null
      };
    }
  }

  async function apiCall(appId, url, options) {
    var result = await apiCallDetailed(appId, url, options);
    return result.ok ? result.data : null;
  }

  function mountSignaturePad(canvas, state, opts) {
    if (!canvas) return;
    opts = opts || {};
    var bg = opts.bg || "#0f172a";
    var stroke = opts.stroke || "#f8fafc";
    var lineWidth = opts.lineWidth || 2;
    var parent = canvas.parentElement;
    if (parent) {
      var w = Math.min(parent.clientWidth || 500, 800);
      canvas.width = Math.max(300, w);
      canvas.height = 200;
    }
    var ctx = canvas.getContext("2d");
    ctx.fillStyle = bg;
    ctx.fillRect(0, 0, canvas.width, canvas.height);
    ctx.strokeStyle = stroke;
    ctx.lineWidth = lineWidth;
    ctx.lineCap = "round";
    if (state) {
      state.hasDrawn = false;
      state.drawing = false;
    } else canvas.hasDrawn = false;

    function setDrawn() {
      if (state) state.hasDrawn = true;
      else canvas.hasDrawn = true;
    }
    function getPos(e) {
      var rect = canvas.getBoundingClientRect();
      var clientX, clientY;
      if (e.touches && e.touches.length) { clientX = e.touches[0].clientX; clientY = e.touches[0].clientY; }
      else if (e.changedTouches && e.changedTouches.length) { clientX = e.changedTouches[0].clientX; clientY = e.changedTouches[0].clientY; }
      else { clientX = e.clientX; clientY = e.clientY; }
      // The CSS box may be smaller than the bitmap, especially after rotation.
      return {
        x: (clientX - rect.left) * canvas.width / (rect.width || canvas.width),
        y: (clientY - rect.top) * canvas.height / (rect.height || canvas.height)
      };
    }
    var drawing = false, lastX = 0, lastY = 0;
    function setDrawing(v) {
      drawing = v;
      if (state && "drawing" in state) state.drawing = v;
    }
    function getDrawing() {
      return state && "drawing" in state ? !!state.drawing : drawing;
    }
    function setLast(x, y) {
      lastX = x; lastY = y;
      if (state) { if ("lastX" in state) state.lastX = x; if ("lastY" in state) state.lastY = y; }
    }
    function getLast() {
      if (state && "lastX" in state && "lastY" in state) return { x: state.lastX, y: state.lastY };
      return { x: lastX, y: lastY };
    }

    function startStroke(e) {
      if (e.touches ? e.touches.length !== 1 : e.button !== 0) {
        setDrawing(false);
        return;
      }
      var p = getPos(e);
      setLast(p.x, p.y);
      setDrawing(true);
      e.preventDefault();
    }
    function drawStroke(e) {
      if (!getDrawing()) return;
      e.preventDefault();
      var p = getPos(e);
      var last = getLast();
      if (p.x === last.x && p.y === last.y) return;
      ctx.beginPath();
      ctx.moveTo(last.x, last.y);
      ctx.lineTo(p.x, p.y);
      ctx.stroke();
      setDrawn();
      setLast(p.x, p.y);
    }
    canvas.onmousedown = canvas.ontouchstart = startStroke;
    canvas.onmousemove = canvas.ontouchmove = drawStroke;
    canvas.onmouseup = canvas.onmouseleave = function () { setDrawing(false); };
    canvas.ontouchend = function (e) { setDrawing(false); e.preventDefault(); };
    canvas.ontouchcancel = function () { setDrawing(false); };
  }

  function clearSignatureCanvas(canvas, state, opts) {
    if (!canvas) return;
    opts = opts || {};
    var bg = opts.bg || "#0f172a";
    var ctx = canvas.getContext("2d");
    ctx.fillStyle = bg;
    ctx.fillRect(0, 0, canvas.width, canvas.height);
    if (state) {
      state.hasDrawn = false;
      state.drawing = false;
    } else canvas.hasDrawn = false;
  }

  function showModal(id, opts) {
    var el = typeof id === "string" ? document.getElementById(id) : id;
    if (!el) return;
    opts = opts || {};
    if (opts.className) {
      el.classList.add(opts.className);
    } else {
      el.style.display = opts.display || "flex";
    }
  }

  function hideModal(id, opts) {
    var el = typeof id === "string" ? document.getElementById(id) : id;
    if (!el) return;
    opts = opts || {};
    if (opts.className) {
      el.classList.remove(opts.className);
    } else {
      el.style.display = opts.hideDisplay || "none";
    }
  }

  function switchTab(tab, btn, opts) {
    opts = opts || {};
    var tabSelector = opts.tabSelector || '[role="tab"]';
    var panelSelector = opts.panelSelector || '[role="tabpanel"]';
    var activeClass = opts.activeClass || "active";
    var panelId = typeof opts.panelId === "function"
      ? opts.panelId(tab)
      : (opts.panelPrefix || "panel-") + tab;

    var tabs = Array.prototype.slice.call(document.querySelectorAll(tabSelector));
    tabs.forEach(function (t) {
      var active = t === btn;
      t.classList.toggle(activeClass, active);
      t.setAttribute("aria-selected", active ? "true" : "false");
      if ("tabIndex" in t) t.tabIndex = active ? 0 : -1;
    });

    document.querySelectorAll(panelSelector).forEach(function (p) {
      p.classList.remove(activeClass);
      if ("hidden" in p) p.hidden = true;
    });

    var panel = document.getElementById(panelId);
    if (panel) {
      panel.classList.add(activeClass);
      if ("hidden" in panel) panel.hidden = false;
      if (btn && btn.id) panel.setAttribute("aria-labelledby", btn.id);
    }
    return panel || null;
  }

  function setStatValues(map) {
    if (!map) return;
    Object.keys(map).forEach(function (id) {
      var el = document.getElementById(id);
      if (el) el.textContent = String(map[id] == null ? "" : map[id]);
    });
  }

  global.GBAppKit = {
    escapeHtml: escapeHtml,
    showFeedback: showFeedback,
    getAuthToken: getAuthToken,
    apiRaw: apiRaw,
    download: download,
    apiCall: apiCall,
    apiCallDetailed: apiCallDetailed,
    mountSignaturePad: mountSignaturePad,
    clearSignatureCanvas: clearSignatureCanvas,
    showModal: showModal,
    hideModal: hideModal,
    switchTab: switchTab,
    setStatValues: setStatValues
  };
})(window);
