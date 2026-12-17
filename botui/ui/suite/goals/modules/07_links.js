(function (app) {
  "use strict";

  // #4269 — Goals deep links are consumed once when the authorized target is
  // ready. No timer retries: a newer link, a user selection or closing the
  // window invalidates older work and stale responses.
  let navSeq = 0;
  let pendingKey = "";
  let appliedKey = "";
  let applyingSelection = false;
  let closed = false;
  const hostId = hostWindowId();

  function t(key, fallback, params) {
    if (typeof app.t === "function") return app.t(key, fallback, params);
    return typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
  }

  function hostWindowId() {
    var root = document.querySelector ? document.querySelector(".goals-app") : null;
    var win = root && root.closest ? root.closest(".window-element, .window-element-glass, .window") : null;
    return win && win.id ? win.id.replace(/^window-/, "") : "";
  }

  function notify(key, fallback) {
    var message = t(key, fallback);
    if (typeof app.showNotification === "function") app.showNotification(message, "error");
    else if (window.GBToasts && typeof window.GBToasts.show === "function") {
      window.GBToasts.show(t("app-goals-name", "Goals"), message, "warning");
    } else if (window.console && console.warn) console.warn("[goals] " + message);
  }

  function archived(entity) {
    return !!(entity && (entity.archived_at || entity.archived === true || entity.archived === "true"));
  }

  function findObjective(objectiveId) {
    var list = (app.state && Array.isArray(app.state.objectives)) ? app.state.objectives : [];
    for (var i = 0; i < list.length; i += 1) {
      if (list[i] && String(list[i].id) === String(objectiveId)) return list[i];
    }
    return null;
  }

  function hasKeyResult(objective, krId) {
    var list = (objective && Array.isArray(objective.key_results)) ? objective.key_results : [];
    for (var i = 0; i < list.length; i += 1) {
      if (list[i] && String(list[i].id) === String(krId)) return list[i];
    }
    return null;
  }

  function krRow(krId) {
    if (!document.querySelector) return null;
    var escaped = window.CSS && typeof window.CSS.escape === "function"
      ? window.CSS.escape(String(krId)) : String(krId);
    return document.querySelector('.key-result-item[data-kr-id="' + escaped + '"]');
  }

  function focusKeyResult(krId) {
    var row = krRow(krId);
    if (window.GBGoalsKeyResultPanel && typeof window.GBGoalsKeyResultPanel.select === "function") {
      window.GBGoalsKeyResultPanel.select(krId);
    }
    if (row) {
      if (typeof row.scrollIntoView === "function") {
        try { row.scrollIntoView({ block: "nearest" }); } catch (error) { /* older engines */ }
      }
      if (typeof row.focus === "function") row.focus();
    }
    return !!row;
  }

  function focusObjective(objectiveId) {
    if (!document.querySelector) return;
    var escaped = window.CSS && typeof window.CSS.escape === "function"
      ? window.CSS.escape(String(objectiveId)) : String(objectiveId);
    var card = document.querySelector('.objective-card.selected[data-id="' + escaped + '"]') ||
      document.querySelector('.objective-card[data-id="' + escaped + '"]') ||
      document.querySelector('.table-row[data-id="' + escaped + '"]');
    if (!card) return;
    if (typeof card.scrollIntoView === "function") {
      try { card.scrollIntoView({ block: "nearest" }); } catch (error) { /* older engines */ }
    }
    if (typeof card.focus === "function") card.focus();
  }

  function deepLinkParams(useGlobal) {
    var global = useGlobal && window.__gbAppParams__ ? window.__gbAppParams__ : {};
    var out = {
      okr_id: global.okr_id ? String(global.okr_id) : "",
      kr_id: global.kr_id ? String(global.kr_id)
        : (global.key_result_id ? String(global.key_result_id) : ""),
      tab: global.tab ? String(global.tab) : (global.view ? String(global.view) : ""),
    };
    try {
      var query = new URLSearchParams(window.location.search);
      out.okr_id = out.okr_id || query.get("okr_id") || "";
      out.kr_id = out.kr_id || query.get("kr_id") || query.get("key_result_id") || "";
      out.tab = out.tab || query.get("tab") || query.get("view") || "";
    } catch (_) {
    }
    return out;
  }

  function eventParams(raw) {
    var base = deepLinkParams(false);
    var params = raw || {};
    var out = {
      okr_id: params.okr_id ? String(params.okr_id) : base.okr_id,
      kr_id: params.kr_id ? String(params.kr_id)
        : (params.key_result_id ? String(params.key_result_id) : base.kr_id),
      tab: params.tab ? String(params.tab) : (params.view ? String(params.view) : base.tab),
    };
    return out;
  }

  function requestKey(params) {
    return [params.okr_id, params.kr_id, params.tab].join("|");
  }

  function currentTargetMatches(params) {
    var selected = app.state && app.state.selectedObjective;
    if (!selected || String(selected.id) !== String(params.okr_id)) return false;
    if (params.kr_id) {
      var row = krRow(params.kr_id);
      if (row && !row.classList.contains("is-selected")) return false;
    }
    if (params.tab === "runs") {
      return !!(app.state && app.state.currentView === "runs");
    }
    return true;
  }

  function waitForObjectives() {
    if (app.state && app.state.objectivesLoaded) return Promise.resolve();
    if (typeof app.whenObjectivesReady === "function") return app.whenObjectivesReady();
    if (!document.addEventListener) return Promise.resolve();
    return new Promise(function (resolve) {
      function done() {
        document.removeEventListener("goals:objectives-settled", done);
        document.removeEventListener("goals:objectives-loaded", done);
        resolve();
      }
      document.addEventListener("goals:objectives-settled", done);
      document.addEventListener("goals:objectives-loaded", done);
      if (app.state && app.state.objectivesLoaded) done();
    });
  }

  async function lookupKeyResult(krId) {
    try {
      var response = await fetch("/api/goals/key-results/" + encodeURIComponent(krId), {
        headers: { Accept: "application/json" },
        credentials: "same-origin",
      });
      if (!response.ok) {
        return {
          ok: false,
          status: response.status,
          reason: response.status === 404 ? "removed" : "inaccessible",
        };
      }
      var payload = await response.json().catch(function () { return null; });
      var entity = payload && (payload.entity || payload.key_result || payload);
      if (!entity) return { ok: false, status: response.status, reason: "removed" };
      if (archived(entity)) return { ok: false, status: response.status, reason: "archived" };
      if (!entity.objective_id) return { ok: false, status: response.status, reason: "removed" };
      return { ok: true, entity: entity, objectiveId: String(entity.objective_id) };
    } catch (error) {
      return { ok: false, status: 0, reason: "unavailable" };
    }
  }

  async function lookupObjective(objectiveId) {
    try {
      var response = await fetch("/api/goals/objectives/" + encodeURIComponent(objectiveId), {
        headers: { Accept: "application/json" },
        credentials: "same-origin",
      });
      if (!response.ok) {
        return {
          ok: false,
          status: response.status,
          reason: response.status === 404 ? "removed" : "inaccessible",
        };
      }
      var payload = await response.json().catch(function () { return null; });
      var objective = payload && (payload.entity || payload.objective || payload);
      if (!objective) return { ok: false, status: response.status, reason: "removed" };
      if (archived(objective)) return { ok: false, status: response.status, reason: "archived" };
      return { ok: true, objective: objective };
    } catch (error) {
      return { ok: false, status: 0, reason: "unavailable" };
    }
  }

  function explain(reason) {
    if (reason === "filtered") {
      notify("goals-link-filtered", "That result is hidden by the current filters.");
    } else if (reason === "archived") {
      notify("goals-link-archived", "That objective or key result is archived.");
    } else if (reason === "inaccessible") {
      notify("goals-link-inaccessible", "You cannot open that objective or key result.");
    } else if (reason === "removed") {
      notify("goals-link-removed", "That objective or key result is no longer available.");
    } else {
      notify("goals-link-unavailable", "That result could not be opened right now.");
    }
  }

  function waitForKeyResults(objective, krId, hydration) {
    if (hasKeyResult(objective, krId)) return Promise.resolve(true);
    if (!hydration || typeof hydration.then !== "function") return Promise.resolve(false);
    return hydration.then(function () {
      return !!hasKeyResult(objective, krId);
    });
  }

  async function openTarget(params, token) {
    var objectiveId = params.okr_id ? String(params.okr_id) : "";
    var krId = params.kr_id ? String(params.kr_id) : "";
    var tab = params.tab ? String(params.tab) : "";
    if (!objectiveId && !krId) return false;

    if (!objectiveId && krId) {
      var krLookup = await lookupKeyResult(krId);
      if (token !== navSeq || closed) return false;
      if (!krLookup.ok) { explain(krLookup.reason); return false; }
      objectiveId = krLookup.objectiveId;
    }
    if (!objectiveId) return false;

    var objective = findObjective(objectiveId);
    if (!objective) {
      await waitForObjectives();
      if (token !== navSeq || closed) return false;
      objective = findObjective(objectiveId);
    }
    if (!objective) {
      var objLookup = await lookupObjective(objectiveId);
      if (token !== navSeq || closed) return false;
      if (!objLookup.ok) { explain(objLookup.reason); return false; }
      // The record is readable but the active filters excluded it from the
      // list: explain without painting its contents outside the list.
      explain("filtered");
      return false;
    }
    if (archived(objective)) { explain("archived"); return false; }

    var foundKr = krId ? hasKeyResult(objective, krId) : null;
    var hydration = null;
    var previousApply = applyingSelection;
    applyingSelection = true;
    try {
      hydration = app.selectObjective(objectiveId);
    } finally {
      applyingSelection = previousApply;
    }
    if (tab && typeof app.switchGoalsView === "function") {
      app.switchGoalsView(String(params.tab), { keepFilter: true });
    }
    if (krId) {
      var present = !!foundKr || !!hasKeyResult(objective, krId);
      if (!present) {
        var loaded = await waitForKeyResults(objective, krId, hydration);
        if (token !== navSeq || closed) return false;
        present = !!loaded && !!hasKeyResult(objective, krId);
      }
      if (!present) {
        var detail = await lookupKeyResult(krId);
        if (token !== navSeq || closed) return false;
        if (!detail.ok) { explain(detail.reason); return false; }
        if (String(detail.objectiveId) !== String(objectiveId)) {
          explain("removed");
          return false;
        }
        explain("removed");
        return false;
      }
      if (tab === "runs") {
        if (typeof app.openRunsForKeyResult === "function") app.openRunsForKeyResult(krId);
        else if (typeof window.openGoalRunsForKr === "function") window.openGoalRunsForKr(krId);
      } else {
        focusKeyResult(krId);
      }
    } else if (!tab) {
      focusObjective(objectiveId);
    }
    return true;
  }

  function cancelNavigation() {
    navSeq += 1;
    pendingKey = "";
  }

  function startNavigation(params, source) {
    if (closed) return;
    var key = requestKey(params);
    if (key === pendingKey) return;
    if (key === appliedKey && currentTargetMatches(params)) return;
    var token = ++navSeq;
    pendingKey = key;
    Promise.resolve(openTarget(params, token)).then(function (applied) {
      if (token !== navSeq) return;
      pendingKey = "";
      if (applied) appliedKey = key;
    }).catch(function (error) {
      if (token !== navSeq) return;
      pendingKey = "";
      if (window.gbLogError) window.gbLogError(error, "GoalsLinks." + source);
    });
  }

  function onSelectionChanged(event) {
    if (applyingSelection) return;
    var detail = event && event.detail ? event.detail : {};
    if (detail.source === "reset") return;
    cancelNavigation();
  }

  function onWindowClose(event) {
    var id = event && event.detail ? String(event.detail.id || "") : "";
    if (hostId) {
      if (String(id) !== hostId) return;
    } else if (id) {
      return;
    }
    closed = true;
    cancelNavigation();
    dispose();
  }

  function onDeepLink(event) {
    var raw = event && event.detail ? event.detail.params : null;
    if (!raw) return;
    var params = eventParams(raw);
    if (!params.okr_id && !params.kr_id) return;
    startNavigation(params, "event");
  }

  function dispose() {
    document.removeEventListener("gb:deep-link", onDeepLink);
    document.removeEventListener("goals:selection-changed", onSelectionChanged);
    document.removeEventListener("gb-window-close", onWindowClose);
  }

  function boot() {
    var params = deepLinkParams(true);
    if (params.okr_id || params.kr_id) startNavigation(params, "boot");
  }

  if (window.__gbGoalsLinks && typeof window.__gbGoalsLinks.dispose === "function") {
    window.__gbGoalsLinks.dispose();
  }
  window.__gbGoalsLinks = { dispose: dispose };

  document.addEventListener("gb:deep-link", onDeepLink);
  document.addEventListener("goals:selection-changed", onSelectionChanged);
  document.addEventListener("gb-window-close", onWindowClose);

  Object.assign(app, { openObjective: function (id) { startNavigation({ okr_id: String(id || ""), kr_id: "", tab: "" }, "objective"); }, openTarget: function (params, options) { startNavigation(eventParams(params || {}), "call"); } });

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", boot);
  } else {
    boot();
  }
})(window.__gbGoals = window.__gbGoals || {});
