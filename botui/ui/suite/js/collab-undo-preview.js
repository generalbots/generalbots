"use strict";
/*
 * Undo/redo preview and conflict recovery for the office apps (#3607).
 *
 * `collab-undo.js` decides what an undo may change; this module answers the
 * question the user needs *before* pressing the button: which action is next,
 * where it lands, which keys still belong to the caller and which ones a
 * collaborator changed since. The result is a plain plan:
 *
 *   { direction, action:{label,author}, items:[...], restorable:[...],
 *     conflicts:[...], gone:[...], foreign:[...], needsReview }
 *
 * Every item carries `target`, `destination`, `expected`, `next`, `current`,
 * `state` and the peer's `actor`. Apps supply `describe(key, change)` so a
 * cell reads "B2 on Worksheet 1" and a slide element reads "el1 on Slide 3".
 * A plan is read-only: nothing is popped, applied or written while previewing.
 */
(function (window) {
  var Engine = window.GBUndoEngine && window.GBUndoEngine.Engine;
  var ACTIVE = null;
  var COMPARE_CHARS = 160;

  function T(key, fallback, params) {
    if (typeof window.gbT === "function") return window.gbT(key, fallback, params);
    if (window.i18n && typeof window.i18n.tOr === "function") {
      return window.i18n.tOr(key, fallback, params);
    }
    return fallback || key;
  }

  function normalize(value) {
    if (value === null || value === undefined) return "";
    return String(value);
  }

  function emptyPlan(direction) {
    return {
      ok: false,
      direction: direction === "redo" ? "redo" : "undo",
      reason: "empty",
      action: null,
      items: [],
      restorable: [],
      conflicts: [],
      gone: [],
      foreign: [],
      total: 0,
      needsReview: false,
    };
  }

  function classify(engine, change, direction, describe, actor, probe) {
    var undo = direction !== "redo";
    var expected = undo ? change.after : change.before;
    var next = undo ? change.before : change.after;
    var info = {};
    try {
      info = describe ? (describe(change.key, change) || {}) : {};
    } catch (_) {
      info = {};
    }
    var status = info.status ? String(info.status) : "live";
    var winner = engine && engine.known ? engine.known[change.key] : null;
    var current = expected;
    var probed = null;
    if (typeof probe === "function") {
      try {
        probed = probe(change, direction, expected, next) || {};
      } catch (_) {
        probed = {};
      }
      if (probed.current !== undefined) current = probed.current;
      if (probed.state) status = String(probed.state);
    } else if (engine && engine.opts && typeof engine.opts.read === "function") {
      try {
        current = engine.opts.read(change.key);
      } catch (_) {
        current = expected;
      }
    }

    var state = "restorable";
    if (status === "gone" || status === "orphaned" || status === "missing") {
      state = "gone";
    } else if (status === "other" || status === "foreign") {
      state = "foreign";
    } else {
      var conflict = false;
      if (winner && winner.actor !== actor) conflict = true;
      if (normalize(current) !== normalize(expected)) conflict = true;
      if (probed && (probed.conflict === true || probed.state === "conflict")) conflict = true;
      if (conflict) state = "conflict";
    }

    return {
      key: change.key,
      target: info.label || String(change.key),
      destination: info.destination || "",
      expected: expected,
      next: next,
      current: current,
      actor: winner && winner.actor ? String(winner.actor) : (probed && probed.actor ? String(probed.actor) : ""),
      state: state,
    };
  }

  function bucketFor(state) {
    if (state === "restorable") return "restorable";
    if (state === "conflict") return "conflicts";
    return state;
  }

  function buildPlan(engine, record, direction, describe, actor, probe) {
    var dir = direction === "redo" ? "redo" : "undo";
    if (!record || !record.changes || !record.changes.length) return emptyPlan(dir);
    var who = actor || (engine && typeof engine.actor === "function" ? engine.actor() : "local");
    var items = [];
    for (var i = 0; i < record.changes.length; i++) {
      items.push(classify(engine, record.changes[i], dir, describe, who, probe));
    }
    var plan = {
      ok: false,
      direction: dir,
      reason: "ready",
      action: {
        label: record.label || T("collab-undo-edit", "Edit"),
        author: record.author ? String(record.author) : who,
        timestamp: record.timestamp || 0,
      },
      items: items,
      restorable: [],
      conflicts: [],
      gone: [],
      foreign: [],
      total: items.length,
    };
    for (var j = 0; j < items.length; j++) {
      plan[bucketFor(items[j].state)].push(items[j]);
    }
    plan.needsReview = plan.conflicts.length > 0 || plan.gone.length > 0 || plan.foreign.length > 0;
    plan.ok = plan.restorable.length > 0;
    if (!items.length) plan.reason = "empty";
    else if (!plan.restorable.length) plan.reason = "blocked";
    else if (plan.needsReview) plan.reason = "partial";
    return plan;
  }

  function recount(plan) {
    plan.restorable = [];
    plan.conflicts = [];
    plan.gone = [];
    plan.foreign = [];
    for (var i = 0; i < (plan.items || []).length; i++) {
      var item = plan.items[i];
      plan[bucketFor(item.state)].push(item);
    }
    plan.total = plan.items.length;
    plan.needsReview = plan.conflicts.length > 0 || plan.gone.length > 0 || plan.foreign.length > 0;
    plan.ok = plan.restorable.length > 0;
    plan.reason = !plan.total ? "empty" : (!plan.ok ? "blocked" : (plan.needsReview ? "partial" : "ready"));
    return plan;
  }

  function actionText(plan, direction) {
    var fallback = direction === "redo" ? T("action-redo", "Redo") : T("action-undo", "Undo");
    if (!plan || plan.reason === "empty" || !plan.action) return fallback;
    return plan.action.label || fallback;
  }

  function destinationText(plan) {
    if (!plan || !plan.items || !plan.items.length) return T("collab-undo-this-change", "this change");
    var first = plan.items[0];
    var label = first.target || first.key || "";
    var text = first.destination
      ? T("collab-undo-target-place", "{ $target } on { $place }", {
        target: label,
        place: first.destination,
      })
      : String(label);
    if (plan.items.length > 1) {
      text += " " + T("collab-undo-more-targets", "+{ $count } more", {
        count: plan.items.length - 1,
      });
    }
    return text;
  }

  function buttonLabel(plan, direction) {
    var undo = direction !== "redo";
    var fallback = undo ? T("action-undo", "Undo") : T("action-redo", "Redo");
    if (!plan || plan.reason === "empty" || !plan.action) return fallback;
    if (plan.reason === "blocked") {
      return undo
        ? T("collab-undo-blocked-label", "Undo blocked — review the change")
        : T("collab-undo-redo-blocked-label", "Redo blocked — review the change");
    }
    return undo
      ? T("collab-undo-label", "Undo { $action } — { $destination }", {
        action: actionText(plan, direction),
        destination: destinationText(plan),
      })
      : T("collab-undo-redo-label", "Redo { $action } — { $destination }", {
        action: actionText(plan, direction),
        destination: destinationText(plan),
      });
  }

  function stateLine(item, direction) {
    var target = item.target || item.key || "";
    if (item.state === "conflict") {
      return T("collab-undo-preview-conflict",
        "{ $target } was changed by { $actor } after your edit.",
        { target: target, actor: item.actor || T("collab-undo-someone", "a collaborator") });
    }
    if (item.state === "gone") {
      return T("collab-undo-preview-gone", "{ $target } no longer exists.", { target: target });
    }
    if (item.state === "foreign") {
      return T("collab-undo-preview-foreign",
        "{ $target } is not on this view — open its view to undo there.",
        { target: target });
    }
    return T("collab-undo-preview-restorable", "{ $target } can be restored.", { target: target });
  }

  function shortValue(value) {
    var text = normalize(value);
    if (text.length <= COMPARE_CHARS) return text;
    return text.slice(0, COMPARE_CHARS - 1) + "…";
  }

  function saveRecovery(plan, app) {
    var payload = {
      app: app || "",
      direction: plan && plan.direction ? plan.direction : "undo",
      action: plan && plan.action ? plan.action : null,
      createdAt: new Date().toISOString(),
      items: (plan && plan.items ? plan.items : []).map(function (item) {
        return {
          key: item.key,
          target: item.target,
          destination: item.destination,
          state: item.state,
          actor: item.actor,
          expected: item.expected,
          next: item.next,
          current: item.current,
        };
      }),
    };
    var text = JSON.stringify(payload, null, 2);
    var filename = "undo-recovery-" + Date.now() + ".json";
    try {
      if (window.Blob && window.URL && typeof window.URL.createObjectURL === "function" &&
        document && typeof document.createElement === "function") {
        var blob = new window.Blob([text], { type: "application/json" });
        var url = window.URL.createObjectURL(blob);
        var link = document.createElement("a");
        link.href = url;
        link.download = filename;
        link.click();
        setTimeout(function () {
          if (window.URL && typeof window.URL.revokeObjectURL === "function") {
            window.URL.revokeObjectURL(url);
          }
        }, 0);
        return { ok: true, filename: filename, json: text, stored: "download" };
      }
    } catch (_) {
      // fall through to the durable local copy
    }
    try {
      window.localStorage.setItem("gb-undo-recovery:" + Date.now(), text);
      return { ok: true, filename: filename, json: text, stored: "localStorage" };
    } catch (error) {
      if (window.gbLogError) window.gbLogError(error, "collab-undo-preview:recovery");
      return { ok: false, filename: filename, json: text };
    }
  }

  function button(label, cls, onClick) {
    var node = document.createElement("button");
    node.type = "button";
    node.className = "gb-undo-preview-action " + (cls || "");
    node.textContent = label;
    node.addEventListener("click", onClick);
    return node;
  }

  function close() {
    if (!ACTIVE) return;
    var current = ACTIVE;
    ACTIVE = null;
    if (current.overlay && current.overlay.parentNode) {
      current.overlay.parentNode.removeChild(current.overlay);
    }
    if (current.opener && typeof current.opener.focus === "function") {
      current.opener.focus();
    }
  }

  function review(plan, options) {
    options = options || {};
    if (!document || typeof document.createElement !== "function") return false;
    close();
    var opener = document.activeElement || null;
    var overlay = document.createElement("div");
    overlay.className = "gb-undo-preview-overlay";
    overlay.addEventListener("click", function (event) {
      if (event && event.target === overlay) close();
    });
    var panel = document.createElement("div");
    panel.className = "gb-undo-preview";
    panel.setAttribute("role", "dialog");
    panel.setAttribute("aria-modal", "true");
    panel.setAttribute("aria-labelledby", "gb-undo-preview-title");
    overlay.appendChild(panel);

    var title = document.createElement("h2");
    title.id = "gb-undo-preview-title";
    title.className = "gb-undo-preview-title";
    title.textContent = plan.direction === "redo"
      ? T("collab-undo-preview-redo-title", "Review this redo")
      : T("collab-undo-preview-title", "Review this undo");
    panel.appendChild(title);

    var summary = document.createElement("p");
    summary.className = "gb-undo-preview-summary";
    summary.textContent = T("collab-undo-preview-action", "Action: { $action }", {
      action: actionText(plan, plan.direction),
    }) + " · " + T("collab-undo-preview-destination", "Destination: { $destination }", {
      destination: destinationText(plan),
    });
    panel.appendChild(summary);

    var counts = document.createElement("p");
    counts.className = "gb-undo-preview-counts";
    counts.textContent = T("collab-undo-preview-restorable-count",
      "{ $count } change(s) can be restored.", { count: plan.restorable.length });
    if (!plan.restorable.length) {
      counts.textContent = T("collab-undo-preview-nothing",
        "Nothing can be undone because a collaborator changed the target.");
    }
    panel.appendChild(counts);

    var list = document.createElement("ul");
    list.className = "gb-undo-preview-items";
    for (var i = 0; i < plan.items.length; i++) {
      var item = plan.items[i];
      var row = document.createElement("li");
      row.className = "gb-undo-preview-item is-" + item.state;
      row.textContent = stateLine(item, plan.direction);
      list.appendChild(row);
    }
    panel.appendChild(list);

    var comparison = document.createElement("div");
    comparison.className = "gb-undo-preview-compare";
    comparison.hidden = true;
    var comparisonHead = document.createElement("div");
    comparisonHead.className = "gb-undo-preview-compare-head";
    comparisonHead.textContent = T("collab-undo-preview-compare-head",
      "Current value / value this undo would restore");
    comparison.appendChild(comparisonHead);
    for (var j = 0; j < plan.items.length; j++) {
      var entry = plan.items[j];
      var line = document.createElement("div");
      line.className = "gb-undo-preview-compare-row";
      line.textContent = (entry.target || entry.key) + ": " +
        shortValue(entry.current) + " → " + shortValue(entry.next);
      comparison.appendChild(line);
    }
    panel.appendChild(comparison);

    var status = document.createElement("p");
    status.className = "gb-undo-preview-status";
    status.setAttribute("role", "status");
    status.setAttribute("aria-live", "polite");
    panel.appendChild(status);

    var actions = document.createElement("div");
    actions.className = "gb-undo-preview-actions";
    var compare = button(T("collab-undo-preview-compare", "Compare current and undo values"),
      "gb-undo-preview-secondary", function () {
        comparison.hidden = !comparison.hidden;
        compare.setAttribute("aria-expanded", comparison.hidden ? "false" : "true");
      });
    compare.setAttribute("aria-expanded", "false");
    actions.appendChild(compare);
    actions.appendChild(button(T("collab-undo-preview-recovery", "Save recovery copy"),
      "gb-undo-preview-secondary", function () {
        var saved = saveRecovery(plan, options.app);
        status.textContent = saved.ok
          ? T("collab-undo-recovery-saved", "A recovery copy of your change was saved.")
          : T("collab-undo-recovery-failed", "Could not save the recovery copy.");
      }));
    if (plan.restorable.length) {
      actions.appendChild(button(T("collab-undo-preview-undo-mine", "Undo my changes only"),
        "gb-undo-preview-primary", function () {
          close();
          if (options.onConfirm) options.onConfirm("partial");
        }));
    }
    actions.appendChild(button(T("collab-undo-preview-cancel", "Cancel"),
      "gb-undo-preview-secondary", close));
    panel.appendChild(actions);

    overlay.addEventListener("keydown", function (event) {
      if (event && (event.key === "Escape" || event.key === "Esc")) {
        event.preventDefault();
        close();
      }
    });

    if (document.body) document.body.appendChild(overlay);
    ACTIVE = { overlay: overlay, opener: opener };
    if (typeof panel.focus === "function") {
      panel.tabIndex = -1;
      panel.focus();
    }
    return false;
  }

  function decorate(buttonNode, plan, direction) {
    if (!buttonNode) return;
    var label = buttonLabel(plan, direction);
    buttonNode.setAttribute("title", label);
    buttonNode.setAttribute("aria-label", label);
    buttonNode.setAttribute("data-undo-state", plan && plan.reason ? plan.reason : "empty");
  }

  if (Engine) {
    var proto = Engine.prototype;
    proto.peek = function (direction, actor) {
      var stacks = this.stacksFor(actor || this.actorId);
      var list = direction === "redo" ? stacks.redo : stacks.undo;
      return list.length ? list[list.length - 1] : null;
    };
    proto.plan = function (direction, actor, describe) {
      return buildPlan(this, this.peek(direction, actor), direction, describe, actor);
    };
  }

  window.GBUndoPreview = {
    emptyPlan: emptyPlan,
    buildPlan: buildPlan,
    recount: recount,
    classify: classify,
    buttonLabel: buttonLabel,
    destinationText: destinationText,
    actionText: actionText,
    stateLine: stateLine,
    saveRecovery: saveRecovery,
    review: review,
    close: close,
    decorate: decorate,
  };
})(typeof window !== "undefined" ? window : globalThis);
