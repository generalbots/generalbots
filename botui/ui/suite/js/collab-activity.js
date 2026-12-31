"use strict";
(function (window) {
  function T(key, fallback, params) {
    return window.gbT ? window.gbT(key, fallback, params) : fallback;
  }

  var CSS_ID = "gb-collab-activity-css";
  var PAGE_SIZE = 50;
  var panel = null;
  var listEl = null;
  var moreBtn = null;
  var state = { resourceType: null, resourceId: null, title: "Activity", before: null, done: false };

  function ensureCss() {
    if (document.getElementById(CSS_ID)) return;
    var css = [
      "#gb-activity-panel{position:fixed;top:0;right:0;bottom:0;width:360px;max-width:92vw;",
      "background:var(--id-surface-solid);border-left:1px solid var(--id-line);z-index:var(--z-blocker);display:flex;flex-direction:column;",
      "box-shadow:var(--id-shadow-float);transform:translateX(100%);transition:transform .2s ease;",
      "font-family:var(--id-font-sans);}",
      "#gb-activity-panel.gba-open{transform:translateX(0);}",
      "#gb-activity-panel .gba-header{display:flex;align-items:center;gap:8px;padding:12px 14px;",
      "border-bottom:1px solid var(--id-line);background:var(--id-fill);}",
      "#gb-activity-panel .gba-title{flex:1;color:var(--id-ink);font-size:14px;font-weight:600;",
      "overflow:hidden;text-overflow:ellipsis;white-space:nowrap;}",
      "#gb-activity-panel .gba-close{background:none;border:none;color:var(--id-muted);font-size:20px;",
      "line-height:1;cursor:pointer;padding:0 4px;}",
      "#gb-activity-panel .gba-close:hover{color:var(--id-ink);}",
      "#gb-activity-panel .gba-list{flex:1;overflow-y:auto;padding:12px 14px;display:flex;",
      "flex-direction:column;gap:2px;}",
      "#gb-activity-panel .gba-empty,#gb-activity-panel .gba-loading,#gb-activity-panel .gba-error{",
      "color:var(--id-muted);font-size:13px;text-align:center;padding:24px 8px;}",
      "#gb-activity-panel .gba-error{color:var(--id-danger-text);}",
      "#gb-activity-panel .gba-row{display:flex;align-items:flex-start;gap:10px;padding:8px 6px;",
      "border-radius:var(--id-radius-sm);}",
      "#gb-activity-panel .gba-row:hover{background:var(--id-fill);}",
      "#gb-activity-panel .gba-dot{width:8px;height:8px;border-radius:50%;margin-top:5px;flex-shrink:0;}",
      "#gb-activity-panel .gba-line{color:var(--id-muted);font-size:12.5px;line-height:1.5;min-width:0;flex:1;}",
      "#gb-activity-panel .gba-who{color:var(--id-ink);font-weight:600;}",
      "#gb-activity-panel .gba-action{color:var(--id-accent-text);}",
      "#gb-activity-panel .gba-when{color:var(--id-muted);font-size:11px;display:block;margin-top:1px;}",
      "#gb-activity-panel .gba-more{width:100%;background:var(--id-fill);border:1px solid var(--id-line);",
      "color:var(--id-accent-text);border-radius:var(--id-radius-sm);padding:8px;margin:8px 0;font-size:12.5px;cursor:pointer;}",
      "#gb-activity-panel .gba-more:hover{background:var(--id-hover-bg);}"
    ].join("");
    var style = document.createElement("style");
    style.id = CSS_ID;
    style.textContent = css;
    document.head.appendChild(style);
  }

  function esc(s) {
    return String(s).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
  }

  // #3055 — standalone Slides and desktop both need the double-submit token
  // on activity writes (POST /api/activity); the shared session may lack the
  // interceptor when the page is opened directly.
  function csrfToken() {
    try {
      if (window.GBSecurity && typeof window.GBSecurity.getCsrfToken === "function") {
        var fromSecurity = window.GBSecurity.getCsrfToken();
        if (fromSecurity) return fromSecurity;
      }
    } catch (_) { /* fall back to the readable cookie */ }
    var best = null, bestIssued = -1, parts;
    try { parts = String(document.cookie || "").split(";"); } catch (_) { return ""; }
    for (var i = 0; i < parts.length; i++) {
      var item = parts[i].trim();
      if (item.indexOf("csrf_token=") !== 0) continue;
      var value = item.substring("csrf_token=".length);
      var issued = parseInt(value.split(".")[1], 10);
      if (!isFinite(issued)) issued = 0;
      if (issued >= bestIssued) { bestIssued = issued; best = value; }
    }
    if (!best) return "";
    try { return decodeURIComponent(best); } catch (_) { return best; }
  }

  function authHeaders(extra) {
    var headers = Object.assign({ "Content-Type": "application/json" }, extra || {});
    var token = csrfToken();
    if (token && !Object.keys(headers).some(function (key) {
      return key.toLowerCase() === "x-csrf-token";
    })) headers["X-CSRF-Token"] = token;
    return headers;
  }

  function api(endpoint, options) {
    var opts = Object.assign({}, options || {});
    opts.headers = authHeaders(opts.headers);
    opts.credentials = "same-origin";
    opts.mode = "same-origin";
    var request = window.GBSession && typeof window.GBSession.fetch === "function"
      ? window.GBSession.fetch(endpoint, opts)
      : fetch(endpoint, opts);
    return request
      .then(function (res) {
        return res.json().catch(function () { return { error: res.statusText }; })
          .then(function (body) {
            if (!res.ok) throw new Error(body.error ||
              T("activity-request-failed", "Request failed (" + res.status + ")", { status: res.status }));
            return body;
          });
      });
  }

  function timeFmt(iso) {
    try { return gbFormatDateTime(new Date(iso)); } catch (_) { return iso; }
  }

  var ACTION_COLORS = {
    create: "var(--id-accent)", edit: "var(--id-accent)", comment: "#8b5cf6", delete: "#ef4444",
    resolve: "#10b981", reopen: "#f59e0b", reaction: "#ec4899", share: "#06b6d4",
    restore: "#84cc16", transfer: "#f97316"
  };

  var ACTION_LABELS = {
    create: "created", edit: "edited", comment: "commented on", delete: "deleted",
    resolve: "resolved a comment on", reopen: "reopened a comment on",
    reaction: "reacted to", share: "shared", restore: "restored", transfer: "transferred"
  };

  function actionLabel(action) {
    return T("activity-action-" + action, ACTION_LABELS[action] || action);
  }

  function rowHtml(item) {
    var A = window.GBCollabAudience;
    if (A) {
      item = A.activityView(A.current(), item);
      if (!item) return "";
    }
    var color = ACTION_COLORS[item.action] || "var(--id-muted)";
    return '<div class="gba-row">' +
      '<span class="gba-dot" style="background:' + color + '"></span>' +
      '<div class="gba-line"><span class="gba-who">' + esc(item.actor_name || item.actor_id) + '</span> ' +
      '<span class="gba-action">' + esc(actionLabel(item.action)) + '</span>' +
      '<span class="gba-when">' + esc(timeFmt(item.created_at)) + '</span></div>' +
      '</div>';
  }

  function build() {
    ensureCss();
    if (panel && panel.parentNode) return panel;
    panel = document.createElement("div");
    panel.id = "gb-activity-panel";
    panel.setAttribute("role", "dialog");
    panel.setAttribute("aria-label", T("activity-title", "Activity"));
    panel.innerHTML =
      '<div class="gba-header">' +
      '<span class="gba-title">' + esc(state.title) + '</span>' +
      '<button class="gba-close" title="' + esc(T("action-close", "Close")) + '">×</button>' +
      '</div>' +
      '<div class="gba-list"></div>' +
      '<div style="padding:0 14px 14px;"><button class="gba-more" style="display:none;">' +
      esc(T("activity-load-more", "Load more")) + '</button></div>';
    document.body.appendChild(panel);
    listEl = panel.querySelector(".gba-list");
    moreBtn = panel.querySelector(".gba-more");
    panel.querySelector(".gba-close").addEventListener("click", close);
    moreBtn.addEventListener("click", function () { load(true); });
    return panel;
  }

  function aggregateHtml(summary) {
    if (!summary || typeof summary !== "object") return "";
    var status = String(summary.status || "").trim().toLowerCase();
    if (summary.disabled === true || status === "disabled") {
      return '<div class="gba-empty">' +
        esc(T("slides-analytics-verified-disabled",
          "Measurement is off for this deck. No verified views are being recorded.")) +
        '</div>';
    }
    if (summary.empty === true || status === "empty") {
      return '<div class="gba-empty">' +
        esc(T("slides-analytics-verified-empty", "No verified share-link views yet.")) +
        '</div>';
    }
    function metricRow(labelKey, labelFallback, value) {
      var shown = value === undefined || value === null ? 0 : value;
      return '<div class="gba-row"><div class="gba-line">' +
        '<span class="gba-who">' + esc(T(labelKey, labelFallback)) + '</span> ' +
        '<span class="gba-action">' + esc(shown) + '</span></div></div>';
    }
    var html = [];
    var views = summary.views !== undefined ? summary.views : summary.opens;
    var entries = summary.slideEntries !== undefined ? summary.slideEntries : summary.slide_entries;
    html.push(metricRow("slides-analytics-verified-views", "Verified share-link views", views));
    html.push(metricRow("slides-analytics-verified-sessions", "Verified sessions", summary.sessions));
    html.push(metricRow("slides-analytics-verified-slide-entries", "Slide entries", entries));
    var slides = Array.isArray(summary.slides) ? summary.slides :
      (Array.isArray(summary.perSlide) ? summary.perSlide :
        (Array.isArray(summary.rows) ? summary.rows : []));
    if (slides.length) {
      html.push('<div class="gba-row"><div class="gba-line">' +
        '<span class="gba-who">' +
        esc(T("slides-analytics-verified-per-slide", "Entries by slide")) +
        '</span></div></div>');
      slides.forEach(function (slide, index) {
        slide = slide || {};
        var label = String(slide.slide_id || slide.slideId || slide.id || ("slide-" + (index + 1)));
        var slideEntries = slide.entries === undefined || slide.entries === null ? 0 : slide.entries;
        var slideSessions = slide.sessions === undefined || slide.sessions === null ? 0 : slide.sessions;
        html.push('<div class="gba-row"><div class="gba-line">' +
          '<span class="gba-who">' + esc(label) + '</span> ' +
          '<span class="gba-action">' + esc(slideEntries + " / " + slideSessions) + '</span>' +
          '</div></div>');
      });
    }
    return html.join("");
  }

  function isAggregatePayload(body) {
    if (!body || Array.isArray(body) || typeof body !== "object") return false;
    if (body.aggregate === true || body.resource_type === "slides") return true;
    return body.status === "disabled" || body.status === "empty" ||
      body.status === "ready" || body.opens !== undefined ||
      body.sessions !== undefined || body.slides !== undefined ||
      body.perSlide !== undefined || body.slideEntries !== undefined;
  }

  function payloadItems(body) {
    if (Array.isArray(body)) return body;
    if (body && typeof body === "object" && Array.isArray(body.items)) return body.items;
    return [];
  }

  function load(append) {
    var q = "resource_type=" + encodeURIComponent(state.resourceType) +
      "&resource_id=" + encodeURIComponent(state.resourceId) +
      "&limit=" + PAGE_SIZE;
    if (state.before) q += "&before=" + encodeURIComponent(state.before);
    if (!append) {
      listEl.innerHTML = '<div class="gba-loading">' +
        esc(T("activity-loading", "Loading…")) + '</div>';
      moreBtn.style.display = "none";
    }
    api("/api/activity?" + q)
      .then(function (body) {
        var A = window.GBCollabAudience;
        var pol = A ? A.current() : null;
        if (!append) listEl.innerHTML = "";
        // #4853 — Slides activity is an aggregate-only analytics payload;
        // #3060 regression: never call .map on an object envelope.
        if (isAggregatePayload(body)) {
          state.done = true;
          listEl.insertAdjacentHTML(append ? "beforeend" : "afterbegin", aggregateHtml(body));
          moreBtn.style.display = "none";
          return;
        }
        var items = payloadItems(body);
        var rows = items.map(function (item) {
          return A ? A.activityView(pol, item) : item;
        }).filter(Boolean);
        if (!rows.length) {
          state.done = true;
          if (!append) listEl.innerHTML = '<div class="gba-empty">' +
            esc(pol && pol.activity === "none"
              ? T("activity-hidden", "Activity details are hidden by the document classification")
              : T("activity-empty", "No activity yet")) + '</div>';
          moreBtn.style.display = "none";
          return;
        }
        var html = rows.map(rowHtml).join("");
        listEl.insertAdjacentHTML(append ? "beforeend" : "afterbegin", html);
        state.before = items[items.length - 1].created_at;
        state.done = items.length < PAGE_SIZE;
        moreBtn.style.display = state.done ? "none" : "block";
      })
      .catch(function (e) {
        listEl.innerHTML = '<div class="gba-error">' + esc(e.message) + '</div>';
      });
  }

  function open(opts) {
    if (window.GBCollabAudience && typeof window.GBCollabAudience.setContext === "function" &&
        (opts.classification || opts.role)) {
      window.GBCollabAudience.setContext({
        classification: opts.classification,
        role: opts.role,
      });
    }
    state.resourceType = opts.resourceType;
    state.resourceId = opts.resourceId;
    state.title = opts.title || T("activity-title", "Activity");
    state.before = null;
    state.done = false;
    var p = build();
    p.querySelector(".gba-title").textContent = state.title;
    p.classList.add("gba-open");
    load(false);
  }

  function close() {
    if (panel) panel.classList.remove("gba-open");
  }

  function record(opts) {
    return api("/api/activity", {
      method: "POST",
      body: JSON.stringify({
        resource_type: opts.resourceType,
        resource_id: opts.resourceId,
        action: opts.action,
        payload: opts.payload || {}
      })
    });
  }

  window.GBCollabActivity = { open: open, close: close, record: record };
})(window);
