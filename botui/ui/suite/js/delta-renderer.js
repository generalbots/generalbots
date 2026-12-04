"use strict";
(function () {
  var handlers = {};
  var revByFile = {};
  var pending = {};
  var PENDING_MAX = 20;

  function register(appId, handler) {
    if (!appId || typeof handler !== "function") return;
    handlers[appId] = handler;
    var queued = pending[appId];
    if (!queued || !queued.length) return;
    delete pending[appId];
    queued.forEach(function (payload) { apply(payload); });
  }

  function apply(payload) {
    if (!payload || payload.v !== 1 || !Array.isArray(payload.ops)) return;
    var file = payload.file || "";
    var rev = Number(payload.rev || 0);
    if (file && rev && revByFile[file] && rev <= revByFile[file]) return;  
    var h = handlers[payload.app];
    if (!h) {
      var q = pending[payload.app] || (pending[payload.app] = []);
      q.push(payload);
      if (q.length > PENDING_MAX) q.shift();
      return;
    }
    if (file && rev) revByFile[file] = rev;
    try { h(payload); } catch (e) { console.warn("[gb-doc-delta] handler failed", e); }
    document.dispatchEvent(new CustomEvent("gb-doc-delta:applied", { detail: payload }));
  }

  document.addEventListener("gb:deep-link", function (e) {
    var d = (e && e.detail) || {};
    var params = d.params || {};
    if (!params.delta) return;
    try { apply(typeof params.delta === "string" ? JSON.parse(params.delta) : params.delta); } catch (_) { window.gbLogError ? gbLogError(_, "apply") : console.error("apply", _); }
  });
  document.addEventListener("gb-doc-delta", function (e) {
    apply((e && e.detail) || {});
  });

  window.GBDocDelta = { register: register, apply: apply, revByFile: revByFile };
})();
