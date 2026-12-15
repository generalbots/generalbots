"use strict";
(function (window) {
  function T(key, fallback, params) {
    return window.gbT ? window.gbT(key, fallback, params) : fallback;
  }

  var CSS_ID = "gb-conflict-css";
  var POLL_MS = 15000;
  var state = { resourceType: null, resourceId: null, timer: null, currentVersion: 0 };
  var banner = null;
  var listEl = null;

  function ensureCss() {
    if (document.getElementById(CSS_ID)) return;
    var css = [
      "#gb-conflict-banner{position:fixed;top:0;left:50%;transform:translateX(-50%);",
      "width:560px;max-width:94vw;z-index:var(--z-blocker);margin-top:12px;display:none;",
      "background:var(--id-surface-solid);border:1px solid var(--id-danger-line);border-radius:var(--id-radius-control);",
      "box-shadow:var(--id-shadow-float);font-family:var(--id-font-sans);}",
      "#gb-conflict-banner.gbc-open{display:block;}",
      "#gb-conflict-banner .gbc-head{display:flex;align-items:center;gap:8px;",
      "padding:10px 14px;color:var(--id-danger-text);font-size:13px;font-weight:600;border-bottom:1px solid var(--id-danger-line);}",
      "#gb-conflict-banner .gbc-head .gbc-count{background:var(--id-danger);color:#fff;border-radius:var(--id-radius-pill);",
      "padding:1px 8px;font-size:12px;}",
      "#gb-conflict-banner .gbc-close{margin-left:auto;background:none;border:none;color:var(--id-danger-text);",
      "font-size:18px;line-height:1;cursor:pointer;padding:0 4px;}",
      "#gb-conflict-banner .gbc-list{max-height:280px;overflow-y:auto;padding:6px 10px 10px;}",
      "#gb-conflict-banner .gbc-item{background:var(--id-danger-soft);border:1px solid var(--id-danger-line);border-radius:var(--id-radius-sm);",
      "padding:10px 12px;margin-top:8px;color:var(--id-text);font-size:12.5px;}",
      "#gb-conflict-banner .gbc-who{color:var(--id-ink);font-weight:600;}",
      "#gb-conflict-banner .gbc-meta{color:var(--id-danger-text);font-size:11.5px;margin-top:2px;}",
      "#gb-conflict-banner .gbc-actions{margin-top:8px;display:flex;gap:8px;}",
      "#gb-conflict-banner .gbc-actions button{background:var(--id-danger);border:1px solid var(--id-danger);color:#fff;",
      "border-radius:var(--id-radius-sm);padding:6px 10px;font-size:12px;cursor:pointer;}",
      "#gb-conflict-banner .gbc-actions button:hover{background:color-mix(in srgb, var(--id-danger) 85%, black);}",
      "#gb-conflict-banner .gbc-actions button.gbc-keep{background:var(--id-success);border-color:var(--id-success);}",
      "#gb-conflict-banner .gbc-actions button.gbc-keep:hover{background:color-mix(in srgb, var(--id-success) 85%, black);}",
      "#gb-conflict-banner .gbc-empty{color:var(--id-danger-text);text-align:center;padding:10px;font-size:12.5px;}"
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

  function token() {
    try {
      return localStorage.getItem("gb-access-token") || sessionStorage.getItem("gb-access-token") || "";
    } catch (_) { return ""; }
  }

  // Idempotency key for one submission. The server stores it beside the op, so
  // a retried request (dropped response, reload during a rolling restart)
  // returns the committed revision instead of appending a duplicate.
  function newOpId() {
    try {
      if (window.crypto && window.crypto.randomUUID) return window.crypto.randomUUID();
    } catch (_) { /* fall through to the random id */ }
    return "op-" + Date.now().toString(36) + "-" + Math.random().toString(36).slice(2, 12);
  }

  function api(endpoint, options) {
    var headers = { "Content-Type": "application/json" };
    var t = token();
    if (t) headers["Authorization"] = "Bearer " + t;
    return fetch(endpoint, Object.assign({ headers: headers }, options || {}))
      .then(function (res) {
        return res.json().catch(function () { return { error: res.statusText }; })
          .then(function (body) {
            if (!res.ok) throw new Error(body.error ||
              T("conflict-request-failed", "Request failed (" + res.status + ")", { status: res.status }));
            return body;
          });
      });
  }

  function actorBadge(actorType) {
    return actorType === "llm" ? "🤖" : "👤";
  }

  function build() {
    ensureCss();
    if (banner && banner.parentNode) return banner;
    banner = document.createElement("div");
    banner.id = "gb-conflict-banner";
    banner.setAttribute("role", "alert");
    banner.setAttribute("aria-live", "polite");
    banner.innerHTML =
      '<div class="gbc-head">' +
      '<span>' + esc(T("conflict-title", "Conflicting edits")) + '</span>' +
      '<span class="gbc-count"></span>' +
      '<button class="gbc-close" title="' + esc(T("conflict-dismiss", "Dismiss")) + '">×</button>' +
      '</div>' +
      '<div class="gbc-list"></div>';
    document.body.appendChild(banner);
    listEl = banner.querySelector(".gbc-list");
    banner.querySelector(".gbc-close").addEventListener("click", function () {
      banner.classList.remove("gbc-open");
    });
    return banner;
  }

  function render(conflicts) {
    var b = build();
    var count = b.querySelector(".gbc-count");
    count.textContent = conflicts.length;
    if (!conflicts.length) {
      b.classList.remove("gbc-open");
      return;
    }
    listEl.innerHTML = conflicts.map(function (c) {
      var payload = c.payload && typeof c.payload === "object"
        ? JSON.stringify(c.payload) : String(c.payload || "");
      return '<div class="gbc-item" data-id="' + esc(c.id) + '">' +
        '<div><span class="gbc-who">' + actorBadge(c.actor_type) + ' ' + esc(c.actor_name || c.actor_id) + '</span>' +
        ' ' + esc(T("conflict-edited-concurrently",
          "edited concurrently (" + c.op_type + ")", { op: c.op_type })) + '</div>' +
        '<div class="gbc-meta">' + esc(payload.slice(0, 120)) + '</div>' +
        '<div class="gbc-actions">' +
        '<button class="gbc-keep" data-res="accept-server">' +
          esc(T("conflict-keep-server", "Keep server version")) + '</button>' +
        '<button data-res="accept-client">' +
          esc(T("conflict-keep-mine", "Keep my change")) + '</button>' +
        '</div>' +
        '</div>';
    }).join("");
    b.classList.add("gbc-open");
  }

  function refresh() {
    if (!state.resourceType || !state.resourceId) return Promise.resolve([]);
    return api("/api/collab/conflicts?resource_type=" +
      encodeURIComponent(state.resourceType) + "&resource_id=" +
      encodeURIComponent(state.resourceId))
      .then(function (conflicts) {
        render(conflicts || []);
        return conflicts || [];
      })
      .catch(function () { return []; });
  }

  function start(opts) {
    stop();
    state.resourceType = opts.resourceType;
    state.resourceId = opts.resourceId;
    state.pollMs = opts.pollMs || POLL_MS;
    state.timer = window.GBCollabPollScheduler.schedule(refresh, state.pollMs);
  }

  function stop() {
    if (state.timer) {
      clearInterval(state.timer);
      state.timer = null;
    }
    if (banner) banner.classList.remove("gbc-open");
  }

  // `clientOpId` lets a caller retry a failed submission without duplicating
  // it: pass the id it used the first time. Without one, a fresh id is used.
  function submitOp(opType, baseVersion, payload, actorType, clientOpId) {
    if (!state.resourceType || !state.resourceId) {
      return Promise.reject(new Error(T("conflict-not-started", "Conflict watch not started")));
    }
    return api("/api/collab/ops", {
      method: "POST",
      body: JSON.stringify({
        resource_type: state.resourceType,
        resource_id: state.resourceId,
        op_type: opType,
        base_version: baseVersion,
        actor_type: actorType || "human",
        payload: payload || {},
        client_op_id: clientOpId || newOpId()
      })
    }).then(function (r) {
      state.currentVersion = r.current_version;
      if (r.conflict && !r.replayed) refresh();
      return r;
    });
  }

  function resolve(id, resolution) {
    return api("/api/collab/conflicts/" + encodeURIComponent(id) + "/resolve", {
      method: "POST",
      body: JSON.stringify({ resolution: resolution })
    }).then(function (r) {
      refresh();
      return r;
    });
  }

  function getState() {
    return api("/api/collab/ops/state?resource_type=" +
      encodeURIComponent(state.resourceType) + "&resource_id=" +
      encodeURIComponent(state.resourceId))
      .then(function (s) {
        state.currentVersion = s.current_version;
        return s;
      });
  }

  document.addEventListener("click", function (e) {
    var btn = e.target;
    if (!btn || !btn.getAttribute || !btn.hasAttribute("data-res")) return;
    var item = btn.closest(".gbc-item");
    if (!item) return;
    resolve(item.getAttribute("data-id"), btn.getAttribute("data-res")).catch(function (err) {
      console.error("[gb-collab-conflict] Conflict resolution failed:", err);
    });
  });

  window.GBCollabConflict = {
    start: start, stop: stop, refresh: refresh,
    submitOp: submitOp, resolve: resolve, getState: getState
  };
})(window);
