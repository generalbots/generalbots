"use strict";
/* #2337/#3669 — one transport contract for every suite app.
 *
 * stateful     WebSocket, canvas or a local runtime owns the surface; errors
 *              and loading are reported through gbStates/GBToasts.
 * hybrid       HTMX for the primary surface, JS for a stateful subsystem.
 * htmx-first   server returns HTML fragments; no app-owned request loop.
 * unknown      no recorded contract: the caller must not guess.
 *
 * The 25 classifications below are #2337's audited contract and stay the
 * source of truth. Registry apps that audit never covered are listed in
 * `unauditedIds` with a reason, so GBAppTransport.of() never invents a
 * transport from markup or from a missing entry.
 *
 * This is machine-readable project state, not UI copy: it has no user-facing
 * strings and therefore needs no locale catalog keys.
 */
(function (window) {
  var VALUES = Object.freeze(["stateful", "hybrid", "htmx-first", "unknown"]);
  var classifications = Object.freeze({
    "chat": "stateful-exception",
    "drive": "stateful-exception",
    "browser": "stateful-exception",
    "clock": "stateful-exception",
    "jukebox": "stateful-exception",
    "player": "stateful-exception",
    "calculator": "stateful-exception",
    "notes": "stateful-exception",
    "notepad": "stateful-exception",
    "photos": "stateful-exception",
    "timer": "stateful-exception",
    "weather": "stateful-exception",
    "integrations": "stateful-exception",
    "preview": "stateful-exception",
    "docs": "hybrid",
    "sheet": "hybrid",
    "slides": "hybrid",
    "tasks": "hybrid",
    "calendar": "hybrid",
    "paper": "htmx-first",
    "xrm": "htmx-first",
    "billing": "htmx-first",
    "products": "htmx-first",
    "vault": "htmx-first",
    "mail": "htmx-first"
  });

  /* Registry surfaces outside the #2337 active-product audit. They keep the
   * window manager's existing HTMX injection path; the reason is explicit so
   * a future transport verdict is a deliberate edit, not a silent default. */
  var UNAUDITED_REASON = "Not audited by #2337; no stateful exception recorded, so the window manager keeps the HTMX injection path.";
  var ACTIVE_UNKNOWN_REASON = "Listed in botserver/.product but missing from the #2337 audit; needs a transport verdict (#3669).";
  var unauditedReasons = { "translation": ACTIVE_UNKNOWN_REASON };
  var unauditedIds = [
    "settings", "about", "vibe", "campaigns", "events", "approvals",
    "analytics", "attendant", "lists", "automations", "terminal", "memory",
    "editor", "designer", "canvas", "database", "desktop", "meet", "plan",
    "goals", "project", "research", "people", "tickets", "social", "tax",
    "video", "vision", "fraud", "plugins", "hr", "banking", "pos", "retail",
    "handoff", "kyc", "timeclock", "o365", "learn", "minutes", "store",
    "translation", "migration", "recycle", "workspace", "monitoring"
  ];
  var unaudited = Object.freeze(unauditedIds.reduce(function (map, id) {
    map[id] = Object.prototype.hasOwnProperty.call(unauditedReasons, id)
      ? unauditedReasons[id]
      : UNAUDITED_REASON;
    return map;
  }, {}));

  function has(map, key) {
    return Object.prototype.hasOwnProperty.call(map, key);
  }

  function normalize(value) {
    return value === "stateful-exception" ? "stateful" : value;
  }

  /** The one transport lookup: stateful | hybrid | htmx-first | unknown. */
  function of(appId) {
    var id = String(appId == null ? "" : appId);
    return has(classifications, id) ? normalize(classifications[id]) : "unknown";
  }

  /** Why an app is unknown; empty string for an audited classification. */
  function reason(appId) {
    var id = String(appId == null ? "" : appId);
    if (has(classifications, id)) return "";
    if (has(unaudited, id)) return unaudited[id];
    return "Not a registered app; no transport contract recorded.";
  }

  function isUnknown(appId) {
    return of(appId) === "unknown";
  }

  window.GBAppTransport = Object.freeze({
    values: VALUES,
    classifications: classifications,
    unaudited: unaudited,
    of: of,
    reason: reason,
    isUnknown: isUnknown
  });
  /* #2337 compatibility: the original global stays readable. */
  window.GB_APP_TRANSPORT = classifications;
})(window);
